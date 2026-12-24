//! `paula adr retired [NNNN]`: a read-only lookup, never a gate. A record deleted from
//! the corpus dir lives in git history, the triage's archive; this reads it back so a
//! skill asks one command, not a chain of git invocations.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::{AdrError, Corpus, RETIRED, locate, pattern};
use crate::report::Report;
use crate::report::exit;
use crate::support::git::{self, Discovered, Head};

static RETIRED_ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:ADR-)?([0-9]{1,4})$"));
static RECORD_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([0-9]{4})-[^/]*\.md$"));
static TITLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^#\s+(.+)$"));
static TITLE_ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"^ADR-[0-9]{4}\s*[:—-]\s*"));
static STATUS: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^-\s*\*\*Status\*\*:\s*(.+)$"));
const WHAT: &str = "reading retired records";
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
    let Discovered::Found(repo) = git::open(root, WHAT)? else {
        report.say(&format!(
            "{RETIRED}: not a git repository — no history to read retired records from."
        ));
        return Ok(report);
    };
    // History holds repo-root-relative paths: resolve the dir the same way.
    let corpus_dir = match locate(&corpus, &repo)? {
        Some(dir) if !dir.is_empty() && !(corpus.path.exists() && !corpus.path.is_dir()) => dir,
        Some(_) | None => {
            return Err(AdrError::NotACorpusDir {
                dir: corpus.shown.clone(),
            });
        }
    };
    // A HEAD that cannot be read is an error, never "no commit yet".
    let Head::Born(head) = repo.head(WHAT)? else {
        report.say(&format!(
            "{RETIRED}: no commit yet — no record has been retired."
        ));
        return Ok(report);
    };
    if repo.is_shallow() {
        report.warn(&format!(
            "{RETIRED} warning: shallow clone — history is cut, an older retirement may be missing."
        ));
    }
    let names = corpus.records()?;
    let found = retired_records(&repo, head, &corpus_dir, &names, only.as_deref())?;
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
#[tracing::instrument(level = "debug", skip_all, fields(dir = corpus_dir, only))]
fn retired_records(
    repo: &git::Repo,
    head: gix::ObjectId,
    corpus_dir: &str,
    names: &[String],
    only: Option<&str>,
) -> Result<BTreeMap<String, Retired>, AdrError> {
    let on_disk: Vec<String> = names.iter().filter_map(|n| number(n)).collect();
    let mut by_id = BTreeMap::new();
    for deleted in repo.deletions(head, corpus_dir, WHAT)? {
        let base = deleted.file.rsplit('/').next().unwrap_or_default();
        let Some(id) = number(base) else { continue };
        let wanted = only.is_none_or(|o| o == id);
        if on_disk.contains(&id) || by_id.contains_key(&id) || !wanted {
            continue;
        }
        // The version the deleting commit removed: the record's last words.
        let text = String::from_utf8_lossy(&repo.deleted_text(&deleted, WHAT)?).into_owned();
        let record = Retired {
            file: deleted.file,
            commit: deleted.commit,
            date: deleted.date,
            subject: deleted.subject,
            text,
        };
        by_id.insert(id, record);
    }
    Ok(by_id)
}

/// `0007` from a record file name.
pub(super) fn number(name: &str) -> Option<String> {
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
            "{RETIRED}: {} — deleted in {} on {} ({}). Its last version:\n",
            r.file, r.commit, r.date, r.subject
        ));
        report.out.push_str(&r.text);
        return Ok(report);
    }
    if let Some(live) = names.iter().find(|n| n.starts_with(&format!("{id}-"))) {
        report.say(&format!(
            "{RETIRED}: ADR-{id} is not retired — read {}.",
            corpus.shown(live)
        ));
        return Ok(report);
    }
    report.warn(&format!(
        "{RETIRED}: no record ADR-{id} was ever deleted from {corpus_dir}/."
    ));
    report.exit = exit::VIOLATION;
    Ok(report)
}

fn list(corpus_dir: &str, found: &BTreeMap<String, Retired>, mut report: Report) -> Report {
    if found.is_empty() {
        report.say(&format!(
            "{RETIRED}: no record has been retired from {corpus_dir}/."
        ));
        return report;
    }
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
    report.say(&format!(
        "{RETIRED}: {} retired record(s) — deleted from {corpus_dir}/, kept in git history; \
         its last version: paula adr retired NNNN.",
        found.len()
    ));
    report
}
