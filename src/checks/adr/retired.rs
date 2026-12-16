//! `paula adr retired [NNNN]`: a read-only lookup, never a gate. A record deleted from
//! the corpus dir lives in git history, the triage's archive; this reads it back so a
//! skill asks one command, not a chain of git invocations.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::{AdrError, Corpus, locate, pattern};
use crate::report::Report;
use crate::report::exit;
use crate::support::git;

static RETIRED_ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:ADR-)?([0-9]{1,4})$"));
static RECORD_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([0-9]{4})-[^/]*\.md$"));
static TITLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^#\s+(.+)$"));
static TITLE_ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"^ADR-[0-9]{4}\s*[:—-]\s*"));
static STATUS: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^-\s*\*\*Status\*\*:\s*(.+)$"));
const WHAT: &str = "reading retired records";
/// Deletions only, one block per commit. `--no-renames`: a renamed record reads as
/// deleted, then the number filter keeps it out, whatever the caller's diff.renames.
const LOG: [&str; 9] = [
    "-c",
    "core.quotePath=false",
    "log",
    "--no-renames",
    "--diff-filter=D",
    "--name-only",
    "--date=short",
    "--format=%x01%h%x09%ad%x09%s",
    "--",
];

/// A record's last version, read from the commit that deleted it.
struct Retired {
    file: String,
    commit: String,
    date: String,
    subject: String,
    text: String,
}

/// `id`: `NNNN`, `ADR-NNNN` or a shorter number; empty means "list them all".
pub(super) fn retired(root: &Path, id: Option<&str>) -> Result<Report, AdrError> {
    let only = parse_id(id)?;
    let corpus = Corpus::load(root)?;
    let mut report = Report::default();
    if git::outside_repository(root, WHAT)? {
        report.say("not a git repository — no history to read retired records from.");
        return Ok(report);
    }
    // git log prints repo-root-relative paths: resolve the dir the same way.
    let located = locate(&corpus, WHAT)?;
    let corpus_dir = match located.corpus {
        Some(dir) if !dir.is_empty() && !(corpus.path.exists() && !corpus.path.is_dir()) => dir,
        Some(_) | None => {
            return Err(AdrError::NotACorpusDir {
                dir: corpus.shown.clone(),
            });
        }
    };
    // Through `read`: a git that cannot run is an error here too, never "no commit yet".
    if git::read(
        root,
        &["rev-parse", "--quiet", "--verify", "HEAD"],
        &[0, 1],
        WHAT,
    )?
    .is_empty()
    {
        report.say("no commit yet — no record has been retired.");
        return Ok(report);
    }
    if git::probe(root, &["rev-parse", "--is-shallow-repository"])
        .is_some_and(|s| s.trim() == "true")
    {
        report.warn("shallow clone — history is cut, an older retirement may be missing.");
    }
    let names = corpus.records()?;
    let found = retired_records(root, &corpus_dir, &names, only.as_deref())?;
    match only {
        Some(id) => show_one(&corpus, &corpus_dir, &names, &id, &found, report),
        None => Ok(list(&corpus_dir, &found, report)),
    }
}

/// The record number, padded to four digits. An empty argument (`just adr-retired`
/// passes `''`) is no argument; anything else that is not a number is a typo.
fn parse_id(id: Option<&str>) -> Result<Option<String>, AdrError> {
    let Some(raw) = id.filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let digits = RETIRED_ID
        .captures(raw)
        .and_then(|c| c.get(1))
        .ok_or_else(|| AdrError::RetiredId {
            got: raw.to_owned(),
        })?;
    Ok(Some(format!("{:0>4}", digits.as_str())))
}

/// Deleted records whose number is gone from the corpus, newest deletion per number.
fn retired_records(
    root: &Path,
    corpus_dir: &str,
    names: &[String],
    only: Option<&str>,
) -> Result<BTreeMap<String, Retired>, AdrError> {
    let on_disk: Vec<String> = names.iter().filter_map(|n| number(n)).collect();
    let pathspec = format!(":(top,literal){corpus_dir}");
    let mut args = LOG.to_vec();
    args.push(&pathspec);
    let log = git::read(root, &args, &[0], WHAT)?;
    let mut by_id = BTreeMap::new();
    for block in log.split('\u{1}').skip(1) {
        let mut lines = block.split('\n');
        let mut head = lines.next().unwrap_or_default().split('\t');
        let commit = head.next().unwrap_or_default().to_owned();
        let date = head.next().unwrap_or_default().to_owned();
        let subject = head.collect::<Vec<_>>().join("\t");
        for file in lines.filter(|f| !f.is_empty()) {
            let (dir, base) = file.rsplit_once('/').unwrap_or((".", file));
            let Some(id) = number(base) else { continue };
            let wanted = only.is_none_or(|o| o == id);
            if dir != corpus_dir || on_disk.contains(&id) || by_id.contains_key(&id) || !wanted {
                continue;
            }
            // The version the deleting commit removed: the record's last words.
            let text = git::read(root, &["show", &format!("{commit}^:{file}")], &[0], WHAT)?;
            let record = Retired {
                file: file.to_owned(),
                commit: commit.clone(),
                date: date.clone(),
                subject: subject.clone(),
                text,
            };
            by_id.insert(id, record);
        }
    }
    Ok(by_id)
}

/// `0007` from a record file name.
fn number(name: &str) -> Option<String> {
    RECORD_NAME
        .captures(name)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_owned())
}

fn show_one(
    corpus: &Corpus,
    corpus_dir: &str,
    names: &[String],
    id: &str,
    found: &BTreeMap<String, Retired>,
    mut report: Report,
) -> Result<Report, AdrError> {
    if let Some(r) = found.get(id) {
        report.say(&format!(
            "{} — deleted in {} on {} ({}). Its last version:\n",
            r.file, r.commit, r.date, r.subject
        ));
        report.out.push_str(&r.text);
        return Ok(report);
    }
    if let Some(live) = names.iter().find(|n| n.starts_with(&format!("{id}-"))) {
        report.say(&format!(
            "ADR-{id} is not retired — read {}.",
            corpus.shown(live)
        ));
        return Ok(report);
    }
    report.warn(&format!(
        "no record ADR-{id} was ever deleted from {corpus_dir}/."
    ));
    report.exit = exit::VIOLATION;
    Ok(report)
}

fn list(corpus_dir: &str, found: &BTreeMap<String, Retired>, mut report: Report) -> Report {
    if found.is_empty() {
        report.say(&format!("no record has been retired from {corpus_dir}/."));
        return report;
    }
    report.say(&format!(
        "{} retired record(s) — deleted from {corpus_dir}/, kept in git history:",
        found.len()
    ));
    for (id, r) in found {
        let base = r.file.rsplit_once('/').map_or(r.file.as_str(), |(_, b)| b);
        let heading = TITLE
            .captures(&r.text)
            .and_then(|c| c.get(1))
            .map_or(base, |m| m.as_str().trim());
        let title = TITLE_ID.replace(heading, "");
        let status = STATUS
            .captures(&r.text)
            .and_then(|c| c.get(1))
            .map_or("(no status line)", |m| m.as_str().trim());
        report.say(&format!("  ADR-{id}  {title}"));
        report.say(&format!("    status: {status}"));
        report.say(&format!(
            "    deleted: {} {} — {}",
            r.commit, r.date, r.subject
        ));
    }
    report.say("  Its last version: paula adr retired NNNN.");
    report
}
