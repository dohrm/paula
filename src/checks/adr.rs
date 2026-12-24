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
use crate::report::{Report, exit, see};
use crate::rules::Rule;
use crate::support::git::{self, Discovered, GitError};

use budget::report_budget;
use corpus::{Corpus, Record, locate, read_record};
use guard::Guard;

mod budget;
mod contract;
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
        /// Require the full ADR structure, including nonempty sections.
        #[arg(long)]
        format: bool,
    },
    /// Describe the effective ADR contract.
    Schema,
    /// Print a Markdown proposal skeleton.
    Template,
    /// Create a numbered proposal in the configured directory.
    New { title: String },
    /// List the records deleted from the corpus, or print one's last version.
    Retired {
        /// A record number: NNNN or ADR-NNNN.
        id: Option<String>,
    },
}

/// The command names, first word of every top-level line each writes.
const CHECK: &str = "adr check";
const RETIRED: &str = "adr retired";

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Check { .. } => CHECK,
            Self::Schema => "adr schema",
            Self::Template => "adr template",
            Self::New { .. } => "adr new",
            Self::Retired { .. } => RETIRED,
        }
    }
}

pub fn run(root: &Path, command: &Command) -> Report {
    let result = match command {
        Command::Check { strict, format } => check(root, *strict, *format),
        Command::Schema => Corpus::load(root).map(|c| contract::schema(&c)),
        Command::Template => Corpus::load(root).map(|c| contract::template(&c)),
        Command::New { title } => contract::create(root, title),
        Command::Retired { id } => retired::retired(root, id.as_deref()),
    };
    let name = command.name();
    result.unwrap_or_else(|e| Report::stopped(e.exit_code(), format!("{name}: {e}")))
}

#[allow(
    clippy::expect_used,
    reason = "literal patterns only; every one is exercised by the tests"
)]
fn pattern(re: &str) -> Regex {
    Regex::new(re).expect("a literal pattern compiles")
}

/// Every way `paula adr` stops before a verdict.
#[derive(Debug, thiserror::Error)]
pub enum AdrError {
    #[error(transparent)]
    Write(#[from] crate::support::write::WriteError),
    #[error("{dir}: duplicate ADR number {id}, resolve it first")]
    Duplicate { dir: String, id: String },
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
    #[error("expected a record number (NNNN or ADR-NNNN); got \"{got}\"")]
    RetiredId { got: String },
    #[error("{dir} is not a directory inside this repository")]
    NotACorpusDir { dir: String },
}

impl AdrError {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Duplicate { .. } => exit::VIOLATION,
            Self::Write(e) => e.code(),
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
fn check(root: &Path, strict: bool, format: bool) -> Result<Report, AdrError> {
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
    let mut format_check = format.then(contract::Validation::default);
    for name in &names {
        records.push(read_record(&corpus, &guard, name, format_check.as_mut())?);
    }
    guard.explain(&mut report);
    let budget = report_budget(&corpus, &names, &records, strict, &mut report);
    let dangling = references::scan(&corpus, &git, &names, &mut report)?;
    if !dangling.is_empty() {
        references::report(&corpus, &dangling, strict, &mut report);
    }
    let words: usize = records.iter().map(|r| r.words).sum();
    report.say(&format!(
        "{CHECK}: corpus — {} record(s), {words} words, ≈{} tokens.",
        names.len(),
        (words * 135 + 50) / 100
    ));
    let warnings = budget + dangling.len();
    if let Some(check) = format_check
        && !check.errors.is_empty()
    {
        for error in &check.errors {
            report.violation(Rule::AdrFormat, error);
        }
        for problem in records.iter().filter_map(|r| r.problem.as_deref()) {
            report.violation(Rule::AdrLifecycle, problem);
        }
        report.warn(&format!(
            "{CHECK}: {} format problem(s) — {}",
            check.errors.len(),
            see(Rule::AdrFormat)
        ));
        report.exit = exit::VIOLATION;
        return Ok(report);
    }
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
    if problems.is_empty() {
        let clean = format!("{} decision record(s) in order", records.len());
        return close(report, &clean, warnings, strict, &corpus.budget_note());
    }
    for problem in &problems {
        report.violation(Rule::AdrLifecycle, problem);
    }
    report.warn(&format!(
        "\n{CHECK}: {} status problem(s) — an agent proposes, a human accepts: {}",
        problems.len(),
        see(Rule::AdrLifecycle)
    ));
    report.exit = exit::VIOLATION;
    report
}

/// The verdict once no status problem stands: `clean`, with the advisory count, or a
/// failure when `--strict` promotes the warnings.
fn close(mut report: Report, clean: &str, warnings: usize, strict: bool, note: &str) -> Report {
    if strict && warnings > 0 {
        report.warn(&format!(
            "{CHECK}: {warnings} warning(s), failing under --strict."
        ));
        report.exit = exit::VIOLATION;
        return report;
    }
    let advisory = if warnings > 0 {
        format!(" ({warnings} advisory warning(s) above)")
    } else {
        String::new()
    };
    report.say(&format!("{CHECK}: {clean}.{advisory}{note}"));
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
    }
    let where_ = if corpus.path.is_dir() {
        format!("no decision records in {}/", corpus.shown)
    } else {
        format!("no {}/ directory", corpus.shown)
    };
    let clean = if dangling.is_empty() {
        report.idle = Some(where_.clone());
        format!("{where_} — nothing to check")
    } else {
        where_
    };
    Ok(close(report, &clean, dangling.len(), strict, ""))
}
