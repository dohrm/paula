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

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::config::{self, Adr, ConfigError, UnitCeiling};
use crate::exit;

mod git;
mod references;
mod retired;

pub use retired::retired;

const KNOWN_STATUSES: [&str; 5] = [
    "Proposed",
    "Accepted",
    "Rejected",
    "Superseded",
    "Deprecated",
];

/// A heading is canonical when it names one of these. Anything else is an overflow valve.
const SECTION_KEYWORDS: [&str; 5] = [
    "context",
    "decision",
    "consequence",
    "alternative",
    "implement",
];

static STATUS_LINE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?m)^-\s*\*\*Status\*\*:\s*(\S+)"));
/// A status line in a unified diff, added or removed.
static STATUS_IN_DIFF: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^[+-]-\s*\*\*Status\*\*:"));
static HEADING: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^##[^#].*$"));

#[allow(
    clippy::expect_used,
    reason = "literal patterns only; every one is exercised by the tests"
)]
fn pattern(re: &str) -> Regex {
    Regex::new(re).expect("a literal pattern compiles")
}

/// What a command prints and the exit code it ends with. `main` writes it out.
#[derive(Debug, Default)]
pub struct Report {
    pub out: String,
    pub err: String,
    pub exit: u8,
}

impl Report {
    fn say(&mut self, line: &str) {
        self.out.push_str(line);
        self.out.push('\n');
    }

    fn warn(&mut self, line: &str) {
        self.err.push_str(line);
        self.err.push('\n');
    }
}

/// Every way `paula adr` stops before a verdict. An invalid `paula.toml` is a
/// violation (see [`ConfigError::exit_code`]); everything else cannot answer.
#[derive(Debug, thiserror::Error)]
pub enum AdrError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("{what} failed (git {subcommand}): {why}")]
    Git {
        what: &'static str,
        subcommand: String,
        why: String,
    },
    #[error("{path}: cannot list the decision records: {source}")]
    ReadDir { path: PathBuf, source: io::Error },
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
            Self::Git { .. }
            | Self::ReadDir { .. }
            | Self::ReadRecord { .. }
            | Self::Resolve { .. }
            | Self::RetiredId { .. }
            | Self::NotACorpusDir { .. } => exit::CANNOT_ANSWER,
        }
    }
}

/// The `[adr]` settings and where they put the corpus.
struct Corpus {
    root: PathBuf,
    settings: Adr,
    /// The dir as `paula.toml` spells it, for messages.
    shown: String,
    /// The dir from the process working directory, for the filesystem.
    path: PathBuf,
}

impl Corpus {
    fn load(root: &Path) -> Result<Self, AdrError> {
        let settings = config::load(root)?.map(|c| c.adr).unwrap_or_default();
        Ok(Self {
            root: root.to_path_buf(),
            shown: slashed(&settings.dir),
            path: root.join(&settings.dir),
            settings,
        })
    }

    /// The records' file names, sorted: every `.md` but a README.
    fn records(&self) -> Result<Vec<String>, AdrError> {
        if !self.path.is_dir() {
            return Ok(Vec::new());
        }
        let read_dir = |source| AdrError::ReadDir {
            path: self.path.clone(),
            source,
        };
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.path).map_err(read_dir)? {
            let entry = entry.map_err(read_dir)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_file = entry.file_type().map_err(read_dir)?.is_file();
            if is_file && name.ends_with(".md") && name.to_lowercase() != "readme.md" {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    /// A record's path relative to the root, the way messages and git name it.
    fn shown(&self, name: &str) -> String {
        slashed(&self.settings.dir.join(name))
    }

    fn ceiling(&self) -> Option<u32> {
        match self.settings.unit_ceiling {
            None => Some(Adr::DEFAULT_UNIT_CEILING),
            Some(UnitCeiling::Words(n)) => Some(n),
            Some(UnitCeiling::Unlimited) => None,
        }
    }

    /// Appended to the budget lines when the repository moved the ceiling.
    fn budget_note(&self) -> String {
        self.settings.unit_ceiling.map_or_else(String::new, |c| {
            format!(
                " Overridden in {}: adr.unit-ceiling={c}.",
                config::FILE_NAME
            )
        })
    }
}

/// Forward slashes, as git prints paths.
fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The repository root and the corpus dir relative to it, as git prints paths.
struct Located {
    top: PathBuf,
    /// `None` when the dir is not below the root; `""` when it is the root.
    corpus: Option<String>,
}

/// Locates the corpus whatever spelling (`../docs/adr`, an absolute path) reaches it.
/// Both sides are real paths, the dir up to its nearest existing ancestor: the dir is
/// gone once its last record is.
fn locate(corpus: &Corpus, what: &'static str) -> Result<Located, AdrError> {
    let top = git::read(&corpus.root, &["rev-parse", "--show-toplevel"], &[0], what)?;
    let top = PathBuf::from(top.trim());
    let resolve = |path: &Path| {
        fs::canonicalize(path).map_err(|source| AdrError::Resolve {
            path: path.to_path_buf(),
            source,
        })
    };
    let top_real = resolve(&top)?;
    let absolute = std::path::absolute(&corpus.path).map_err(|source| AdrError::Resolve {
        path: corpus.path.clone(),
        source,
    })?;
    let mut head = lexical(&absolute);
    let mut tail = Vec::new();
    while !head.exists() {
        let (Some(name), Some(parent)) = (head.file_name(), head.parent()) else {
            break;
        };
        tail.push(name.to_os_string());
        head = parent.to_path_buf();
    }
    let mut real = resolve(&head)?;
    real.extend(tail.iter().rev());
    let corpus = real.strip_prefix(&top_real).ok().map(slashed);
    Ok(Located { top, corpus })
}

/// `..` and `.` resolved on the text, as Node's `path.resolve` does.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                out.push(component);
            }
        }
    }
    out
}

/// One record's verdicts.
struct Record {
    words: usize,
    oversized: bool,
    invented: Vec<String>,
    problem: Option<String>,
}

/// `paula adr check`.
pub fn check(root: &Path, strict: bool) -> Result<Report, AdrError> {
    let corpus = Corpus::load(root)?;
    let names = corpus.records()?;
    let mut report = Report::default();
    if names.is_empty() {
        return no_records(&corpus, strict, report);
    }
    let has_head = git::probe(root, &["rev-parse", "--verify", "HEAD"]).is_some();
    let mut records = Vec::new();
    for name in &names {
        records.push(read_record(&corpus, name, has_head)?);
    }
    if !has_head {
        report.say("no commit yet, so there is nothing to compare against.");
        report.say("  The guard becomes real with the repository's first commit.");
    }
    let budget = report_budget(&corpus, &names, &records, strict, &mut report);
    let dangling = references::scan(&corpus, &names, &mut report)?;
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
fn no_records(corpus: &Corpus, strict: bool, mut report: Report) -> Result<Report, AdrError> {
    let dangling = references::scan(corpus, &[], &mut report)?;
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

fn read_record(corpus: &Corpus, name: &str, has_head: bool) -> Result<Record, AdrError> {
    let path = corpus.path.join(name);
    let text = fs::read_to_string(&path).map_err(|source| AdrError::ReadRecord { path, source })?;
    let words = text.split_whitespace().count();
    let shown = corpus.shown(name);
    Ok(Record {
        words,
        oversized: corpus.ceiling().is_some_and(|c| words > c as usize),
        invented: odd_sections(&text),
        problem: status_problem(corpus, &shown, &text, has_head)?,
    })
}

/// The status-line verdict for one record, `None` when it is in order.
fn status_problem(
    corpus: &Corpus,
    shown: &str,
    text: &str,
    has_head: bool,
) -> Result<Option<String>, AdrError> {
    let Some(status) = status_of(text) else {
        return Ok(Some(format!("{shown}: no '- **Status**:' line.")));
    };
    if !KNOWN_STATUSES.contains(&status) {
        return Ok(Some(format!(
            "{shown}: unknown status '{status}' — expected one of {}.",
            KNOWN_STATUSES.join(", ")
        )));
    }
    // Anything an agent is allowed to write needs no further proof.
    if status == "Proposed" || !has_head {
        return Ok(None);
    }
    let tracked = git::probe(&corpus.root, &["ls-files", "--error-unmatch", shown]).is_some();
    if !tracked {
        return Ok(Some(format!(
            "{shown}: a new ADR must be 'Proposed' — accepting it is the human's call."
        )));
    }
    let diff = git::read(
        &corpus.root,
        &["diff", "--no-color", "HEAD", "--", shown],
        &[0],
        "comparing the status line with HEAD",
    )?;
    Ok(STATUS_IN_DIFF.is_match(&diff).then(|| {
        format!(
            "{shown}: the status line changed to '{status}' without a commit.\n  \
             An agent may amend an ADR's prose; moving its status is the human's act."
        )
    }))
}

/// The first word of the record's status line.
fn status_of(text: &str) -> Option<&str> {
    STATUS_LINE
        .captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
}

/// Second-level headings that name none of the canonical sections.
fn odd_sections(text: &str) -> Vec<String> {
    HEADING
        .find_iter(text)
        .map(|m| m.as_str().trim_start_matches('#').trim().to_owned())
        .filter(|h| {
            let lower = h.to_lowercase();
            !SECTION_KEYWORDS.iter().any(|k| lower.contains(k))
        })
        .collect()
}

/// Prints the advisory block once (a warning about verbosity should not be verbose)
/// and returns how many budget warnings it holds.
fn report_budget(
    corpus: &Corpus,
    names: &[String],
    records: &[Record],
    strict: bool,
    report: &mut Report,
) -> usize {
    let label = if strict { "error" } else { "warning" };
    let oversized: Vec<_> = names
        .iter()
        .zip(records)
        .filter(|(_, r)| r.oversized)
        .collect();
    let invented: Vec<_> = names
        .iter()
        .zip(records)
        .filter(|(_, r)| !r.invented.is_empty())
        .collect();
    if !oversized.is_empty() {
        report_oversized(corpus, &oversized, label, report);
    }
    if !invented.is_empty() {
        report.warn(&format!("{label}: section(s) outside the canonical set:"));
        for (name, record) in &invented {
            let headings: Vec<String> =
                record.invented.iter().map(|h| format!("\"{h}\"")).collect();
            report.warn(&format!("  {name} — {}", headings.join(", ")));
        }
        report.warn(INVENTED_ADVICE);
    }
    let count = oversized.len() + invented.len();
    if count > 0 {
        let advisory = if strict {
            ""
        } else {
            " (advisory here — pass --strict to enforce the budget)."
        };
        report.warn(&format!(
            "\nSize and sections: rules/agent/decisions.md{advisory}{}",
            corpus.budget_note()
        ));
    }
    count
}

fn report_oversized(
    corpus: &Corpus,
    oversized: &[(&String, &Record)],
    label: &str,
    report: &mut Report,
) {
    let ceiling = corpus.ceiling().unwrap_or_default();
    report.warn(&format!(
        "{label}: {} record(s) over the {ceiling}-word ceiling:",
        oversized.len()
    ));
    for (name, record) in oversized {
        report.warn(&format!("  {name} — {}w", record.words));
    }
    report.warn(OVERSIZED_ADVICE);
}

const OVERSIZED_ADVICE: &str = "  Past the ceiling a record decides more than one thing, \
describes what the thing looks like instead of why it was chosen, or argues with an objection \
nobody raised. Split it, or move the description out (schema → DATA-MODEL, behavior → \
EXPERIENCE, sequencing → PLAN). Never compress the reasoning — it is the only part that had to \
be written there.";

const INVENTED_ADVICE: &str = "  Canonical: Context, Decision, Consequences, Alternatives \
considered, Implemented. An invented heading is an overflow valve; an amendment is a dated \
note of five lines or fewer under the section it corrects.";

#[cfg(test)]
mod tests;
