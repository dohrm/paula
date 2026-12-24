//! Dangling references: `ADR-NNNN`, or a link to `adr/NNNN-*.md`, in a tracked file
//! when no such record exists. That is what a deleted record leaves behind: git is the
//! archive, and a comment pointing at a missing file is not.
//!
//! Scanned: tracked text files, as `git grep` reads them, minus `CHANGELOG.md` (release history names
//! the records of its day), installed agent assets, any directory holding its own
//! `docs/adr/` (a vendored corpus numbers its own records) and `adr.reference-exclude`.
//! A reference qualified by one of `adr.external-prefixes` (`shared ADR-NNNN`) names
//! another repository's record.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

use std::fs;
use std::io;

use super::{AdrError, CHECK, Corpus, locate, pattern};
use crate::config;
use crate::report::{Level, Report, see};
use crate::rules::Rule;
use crate::support::git::{self, Discovered};

static ADR_ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b)ADR-([0-9]{4})(?-u:\b)"));
/// A link to a record's file: `docs/adr/NNNN-slug.md`, `../adr/NNNN-slug.md`.
static ADR_LINK: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?-u:\b)adr/([0-9]{4}-[A-Za-z0-9_.-]*\.md)(?-u:\b)"));
/// Inside the corpus, a record links its sibling by bare file name: `[x](0003-y.md)`.
static SIBLING_LINK: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\]\((?:\./)?([0-9]{4}-[A-Za-z0-9_.-]*\.md)(?-u:\b)"));
/// A line that can hold any of the three forms above: what the scan reads further.
static REFERENCE_LINE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"ADR-[0-9]{4}|adr/[0-9]{4}-|\]\((\./)?[0-9]{4}-"));
/// Bytes read for a NUL before a file counts as binary, as `git grep -I` does.
const BINARY_PROBE: usize = 8000;
const SHOWN: usize = 50;
pub(super) const WHAT: &str = "the reference scan";

/// One candidate line: a repo-root-relative file, a line number, the line.
struct Hit {
    file: String,
    line: String,
    text: String,
}

/// Every reference to a record absent from `names`, as `path:line — what`. The records
/// themselves are scanned: a successor's "Supersedes ADR-NNNN" dangles once that
/// record is deleted.
#[tracing::instrument(level = "debug", skip_all, fields(records = names.len()))]
pub(super) fn scan(
    corpus: &Corpus,
    git: &Discovered,
    names: &[String],
    report: &mut Report,
) -> Result<Vec<String>, AdrError> {
    let Discovered::Found(repo) = git else {
        report.say(&format!(
            "{CHECK}: not a git repository — reference scan skipped."
        ));
        return Ok(Vec::new());
    };
    let located = locate(corpus, repo)?;
    let hits = candidate_lines(corpus, repo, located.as_deref())?;
    let known = Known::new(names, &corpus.settings.external_prefixes);
    let mut found = Vec::new();
    for hit in &hits {
        let in_corpus = located.as_deref() == Some(parent(&hit.file));
        found.extend(
            dangling_in(&hit.text, in_corpus, &known)
                .into_iter()
                .map(|what| format!("{}:{} — {what}", hit.file, hit.line)),
        );
    }
    Ok(found)
}

/// The records that exist, and the words that send a reference elsewhere.
pub(super) struct Known {
    names: HashSet<String>,
    ids: HashSet<String>,
    prefixes: Vec<String>,
}

impl Known {
    pub(super) fn new(names: &[String], prefixes: &[String]) -> Self {
        Self {
            names: names.iter().cloned().collect(),
            ids: names.iter().filter_map(|n| record_id(n)).collect(),
            prefixes: prefixes.iter().map(|p| p.to_lowercase()).collect(),
        }
    }
}

/// `0007` from `0007-slug.md`.
fn record_id(name: &str) -> Option<String> {
    let (id, _) = name.split_once('-')?;
    (id.len() == 4 && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.to_owned())
}

/// The dangling references on one line, as the text a reader searches for.
pub(super) fn dangling_in(text: &str, in_corpus: bool, known: &Known) -> Vec<String> {
    let mut found = Vec::new();
    for c in ADR_ID.captures_iter(text) {
        let (Some(all), Some(id)) = (c.get(0), c.get(1)) else {
            continue;
        };
        let before = text.get(..all.start()).unwrap_or_default();
        if !known.ids.contains(id.as_str()) && !is_external(before, &known.prefixes) {
            found.push(format!("ADR-{}", id.as_str()));
        }
    }
    for c in ADR_LINK.captures_iter(text) {
        let (Some(all), Some(name)) = (c.get(0), c.get(1)) else {
            continue;
        };
        let before = text.get(..all.start()).unwrap_or_default();
        // A URL points at another repository's corpus.
        if !known.names.contains(name.as_str()) && !last_token(before).contains("://") {
            found.push(format!("adr/{}", name.as_str()));
        }
    }
    if in_corpus {
        for c in SIBLING_LINK.captures_iter(text) {
            if let Some(name) = c.get(1).filter(|n| !known.names.contains(n.as_str())) {
                found.push(name.as_str().to_owned());
            }
        }
    }
    found
}

/// The token a link starts in: what follows the last space, quote or bracket.
fn last_token(before: &str) -> &str {
    before
        .rsplit(|c: char| c.is_whitespace() || "(<\"'`[".contains(c))
        .next()
        .unwrap_or_default()
}

/// True when the text before a match ends with an external prefix, then only spaces
/// and `:([-`: `shared ADR-0042`, `enterprise: ADR-0043`. A prefix is literal text.
pub(super) fn is_external(before: &str, prefixes: &[String]) -> bool {
    let before = before.to_lowercase();
    prefixes.iter().any(|p| qualified_by(&before, p))
}

fn qualified_by(before: &str, prefix: &str) -> bool {
    let mut rest = before;
    loop {
        if let Some(head) = rest.strip_suffix(prefix)
            && !head.chars().next_back().is_some_and(is_word)
        {
            return true;
        }
        let Some(last) = rest.chars().next_back() else {
            return false;
        };
        if !(last.is_whitespace() || ":([-".contains(last)) {
            return false;
        }
        let Some(shorter) = rest.strip_suffix(last) else {
            return false;
        };
        rest = shorter;
    }
}

/// A regex `\w` character, ASCII as in the oracle.
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The POSIX dirname of a repo-relative path, `.` at the root.
fn parent(file: &str) -> &str {
    file.rsplit_once('/').map_or(".", |(dir, _)| dir)
}

/// `true` when `file` is `prefix` or below it.
fn under(file: &str, prefix: &str) -> bool {
    file == prefix
        || file
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Tracked, non-binary lines that can mention a record, in the work tree as `git grep`
/// reads it: the whole repository, whatever directory paula runs from. A tracked file
/// missing from the work tree has nothing to say; one that cannot be read stops the scan.
fn candidate_lines(
    corpus: &Corpus,
    repo: &git::Repo,
    corpus_dir: Option<&str>,
) -> Result<Vec<Hit>, AdrError> {
    let tracked = repo.tracked(WHAT)?;
    let skipped = unscanned_prefixes(corpus, &tracked, corpus_dir);
    tracing::debug!(?skipped, "unscanned prefixes");
    let mut tally = Tally::default();
    let mut hits = Vec::new();
    for file in &tracked {
        if let Some(count) = tally.skip(file, &skipped) {
            *count += 1;
            continue;
        }
        let path = repo.top().join(&file.native);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                tally.missing += 1;
                continue;
            }
            Err(source) => return Err(AdrError::ReadTracked { path, source }),
        };
        if bytes.iter().take(BINARY_PROBE).any(|b| *b == 0) {
            tally.binary += 1;
            continue;
        }
        tally.read += 1;
        tracing::trace!(file = %file.path, "scanned");
        let text = String::from_utf8_lossy(&bytes);
        hits.extend(
            text.split('\n')
                .enumerate()
                .filter(|(_, line)| REFERENCE_LINE.is_match(line))
                .map(|(n, line)| Hit {
                    file: file.path.clone(),
                    line: (n + 1).to_string(),
                    text: line.to_owned(),
                }),
        );
    }
    tracing::debug!(
        ?tally,
        candidate_lines = hits.len(),
        "tracked files scanned"
    );
    Ok(hits)
}

/// What the scan did with each tracked path: read, or skipped and why.
#[derive(Debug, Default)]
struct Tally {
    read: usize,
    not_a_file: usize,
    changelog: usize,
    excluded: usize,
    missing: usize,
    binary: usize,
}

impl Tally {
    /// The counter of the reason `file` is not read, `None` when it is read.
    fn skip(&mut self, file: &git::Tracked, skipped: &[String]) -> Option<&mut usize> {
        if !file.is_file {
            Some(&mut self.not_a_file)
        } else if file.path.rsplit('/').next() == Some("CHANGELOG.md") {
            // Release history names the records of its day.
            Some(&mut self.changelog)
        } else if skipped.iter().any(|p| under(&file.path, p)) {
            Some(&mut self.excluded)
        } else {
            None
        }
    }
}

/// Path prefixes whose ADR numbers are not references to this corpus.
fn unscanned_prefixes(
    corpus: &Corpus,
    tracked: &[git::Tracked],
    corpus_dir: Option<&str>,
) -> Vec<String> {
    let mut prefixes: Vec<String> = corpus
        .builtin
        .never_scanned
        .iter()
        .map(|n| n.path.clone())
        .collect();
    for file in tracked.iter().map(|t| t.path.as_str()) {
        // A directory holding its own docs/adr/ is a vendored corpus with its own numbering.
        let Some((owner, _)) = file.split_once("/docs/adr/") else {
            continue;
        };
        let ours = corpus_dir.is_some_and(|dir| under(file, dir));
        if !owner.is_empty() && !ours && !prefixes.iter().any(|p| p == owner) {
            prefixes.push(owner.to_owned());
        }
    }
    prefixes.extend(corpus.settings.reference_prefixes());
    prefixes
}

pub(super) fn report(corpus: &Corpus, found: &[String], strict: bool, report: &mut Report) {
    let label = if strict { "error" } else { "warning" };
    report.warn(&format!(
        "{CHECK} {label}: {} dangling reference(s) to a record not in {}/:",
        found.len(),
        corpus.shown
    ));
    for reference in found {
        let message = format!("{reference}: no such record in {}/.", corpus.shown);
        report.find(Rule::DanglingReferences, Level::advisory(strict), message);
    }
    for reference in found.iter().take(SHOWN) {
        report.warn(&format!("  {reference}"));
    }
    if found.len() > SHOWN {
        report.warn(&format!("  … and {} more", found.len() - SHOWN));
    }
    let qualified: Vec<String> = corpus
        .settings
        .external_prefixes
        .iter()
        .map(|p| format!("\"{p} ADR-NNNN\""))
        .collect();
    let advisory = if strict {
        ""
    } else {
        " Advisory here — pass --strict to enforce."
    };
    report.warn(&format!(
        "  A deleted record lives in git history, not in the tree. State the invariant the \
         reference protects, or point to the record's new home. Another repository's record: \
         qualify it ({}). Not a reference: add the path to adr.reference-exclude in {}. Why: {}.{advisory}",
        qualified.join(", "),
        config::FILE_NAME,
        see(Rule::DanglingReferences)
    ));
}

#[cfg(test)]
mod tests;
