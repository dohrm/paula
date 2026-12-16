//! `paula adr`: an agent proposes a decision, a human accepts it.
//!
//! Accepting an ADR has to go through a commit, the one signal an agent does not
//! produce on its own. `check` fails when:
//!
//! - a record has no `- **Status**:` line, or one whose first word is not a known status;
//! - a NEW record (untracked) carries anything other than `Proposed`;
//! - an existing record reads as non-`Proposed` and its status line differs from HEAD.
//!
//! Two things stay green on purpose: amending an accepted record's prose (only the
//! status line is compared), and moving a status back down to `Proposed` (withdrawing a
//! claim is not making one).
//!
//! It warns on what makes a decision log go unread (an over-long record, a section
//! invented as an overflow valve) and on a dangling reference to a deleted record.
//! "Too long" is a judgment a human makes, so these stay warnings unless `--strict`.
//!
//! `retired` is a read-only lookup of the records deleted from the corpus dir.
//! Ported from claude-rules `kit/common/adr-check.mjs`, its oracle.

use std::io;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use regex::Regex;

use crate::config::ConfigError;
use crate::report::{Report, exit};
use crate::support::git::{self, Discovered, GitError};

use budget::report_budget;
use corpus::{Corpus, Record, locate, read_record};
use guard::Guard;

mod budget;
mod corpus;
mod guard;
mod references;
mod retired;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Fail on a status an agent cannot set; warn on budget and dangling references.
    Check {
        /// Fail on the warnings too.
        #[arg(long)]
        strict: bool,
    },
    /// List the records deleted from the corpus, or print one's last version.
    Retired {
        /// A record number: NNNN or ADR-NNNN.
        id: Option<String>,
    },
}

pub fn run(root: &Path, command: &Command) -> Report {
    let result = match command {
        Command::Check { strict } => check(root, *strict),
        Command::Retired { id } => retired::retired(root, id.as_deref()),
    };
    result.unwrap_or_else(|e| Report::stopped(e.exit_code(), e))
}

#[allow(
    clippy::expect_used,
    reason = "literal patterns only; every one is exercised by the tests"
)]
fn pattern(re: &str) -> Regex {
    Regex::new(re).expect("a literal pattern compiles")
}

/// Every way `paula adr` stops before a verdict. An invalid `paula.toml` is a
/// violation (see [`ConfigError::exit_code`]); everything else cannot answer.
#[derive(Debug, thiserror::Error)]
pub enum AdrError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Git(#[from] GitError),
    #[error("{path}: cannot list the decision records: {source}")]
    ReadDir { path: PathBuf, source: io::Error },
    #[error("{path}: cannot read a tracked file for the reference scan: {source}")]
    ReadTracked { path: PathBuf, source: io::Error },
    #[error("{path}: cannot read the record: {source}")]
    ReadRecord { path: PathBuf, source: io::Error },
    #[error("{path}: cannot resolve the path: {source}")]
    Resolve { path: PathBuf, source: io::Error },
    #[error("`retired` takes a record number (NNNN or ADR-NNNN); got \"{got}\"")]
    RetiredId { got: String },
    #[error("retired: {dir} is not a directory inside this repository")]
    NotACorpusDir { dir: String },
}

impl AdrError {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Config(e) => e.exit_code(),
            Self::Git(_)
            | Self::ReadDir { .. }
            | Self::ReadRecord { .. }
            | Self::ReadTracked { .. }
            | Self::Resolve { .. }
            | Self::RetiredId { .. }
            | Self::NotACorpusDir { .. } => exit::CANNOT_ANSWER,
        }
    }
}

/// `paula adr check`.
fn check(root: &Path, strict: bool) -> Result<Report, AdrError> {
    let corpus = Corpus::load(root)?;
    let names = corpus.records()?;
    // Opened once for the guard and the scan; a repository that cannot be opened stops
    // the reference scan first of all, so its error says so.
    let git = git::open(root, references::WHAT)?;
    let mut report = Report::default();
    if names.is_empty() {
        return no_records(&corpus, &git, strict, report);
    }
    let guard = Guard::new(&corpus, &git)?;
    let mut records = Vec::new();
    for name in &names {
        records.push(read_record(&corpus, &guard, name)?);
    }
    guard.explain(&mut report);
    let budget = report_budget(&corpus, &names, &records, strict, &mut report);
    let dangling = references::scan(&corpus, &git, &names, &mut report)?;
    if !dangling.is_empty() {
        references::report(&corpus, &dangling, strict, &mut report);
    }
    let words: usize = records.iter().map(|r| r.words).sum();
    report.say(&format!(
        "corpus — {} record(s), {words} words, ≈{} tokens.",
        names.len(),
        (words * 135 + 50) / 100
    ));
    let warnings = budget + dangling.len();
    Ok(verdict(&corpus, &records, warnings, strict, report))
}

/// The exit code: a status problem fails; a warning fails only under `--strict`.
fn verdict(
    corpus: &Corpus,
    records: &[Record],
    warnings: usize,
    strict: bool,
    mut report: Report,
) -> Report {
    let problems: Vec<&String> = records.iter().filter_map(|r| r.problem.as_ref()).collect();
    if !problems.is_empty() {
        for problem in problems {
            report.warn(problem);
        }
        report.warn("\nSee rules/agent/decisions.md (claude-rules) for the lifecycle.");
        report.exit = exit::VIOLATION;
        return report;
    }
    if strict && warnings > 0 {
        report.exit = exit::VIOLATION;
        return report;
    }
    let note = if warnings > 0 {
        format!(" ({warnings} advisory warning(s) above)")
    } else {
        String::new()
    };
    report.say(&format!(
        "{} decision record(s) in order.{note}{}",
        records.len(),
        corpus.budget_note()
    ));
    report
}

/// A repo with no decision records is not a failing repo: the gate can be wired before
/// the first record exists and stay wired after the last one is removed. Then every
/// reference left in the tree dangles, so the scan still runs.
fn no_records(
    corpus: &Corpus,
    git: &Discovered,
    strict: bool,
    mut report: Report,
) -> Result<Report, AdrError> {
    let dangling = references::scan(corpus, git, &[], &mut report)?;
    if !dangling.is_empty() {
        references::report(corpus, &dangling, strict, &mut report);
        report.exit = if strict { exit::VIOLATION } else { exit::CLEAN };
        return Ok(report);
    }
    let where_ = if corpus.path.is_dir() {
        format!("no decision records in {}/", corpus.shown)
    } else {
        format!("no {}/ directory", corpus.shown)
    };
    report.say(&format!("{where_} — nothing to check."));
    Ok(report)
}
