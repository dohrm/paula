//! `paula docs check`: the living documents stay readable as the project grows.
//!
//! Port of claude-rules `kit/common/docs-check.mjs` (its oracle). A document that must
//! grow is a directory of append-only units plus a compacted index, never one file that
//! gets longer.
//!
//! It fails on broken structure — facts, not judgments: an index link to a unit that
//! does not exist, a unit no index links to, a broken experience contract.
//! It warns on budgets (`--strict` promotes them to failures): an index over one
//! screen, a unit over its ceiling, a single-file PRD/PLAN past the split threshold, a
//! `(continued)` heading. Budgets are defaults; a repository moves them in the `[docs]`
//! table of `paula.toml`. A directory named `adr` is left to `paula adr check`.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use clap::Subcommand;

use crate::config::{self, Budget, ConfigError, DocBudgets, DocDefaults, Docs, DocsDefaults};
use crate::report::{Finding, Level, Report, exit, see};
use crate::rules::Rule;
use crate::support::markdown;
use crate::support::paths::{is_dir, normalize, parent};

mod experience;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Indexes and units agree, contracts are well-formed; budgets warn.
    Check {
        /// Promote budget warnings to failures.
        #[arg(long)]
        strict: bool,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum DocsError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("{path}: cannot read: {source}")]
    Read { path: PathBuf, source: io::Error },
}

impl DocsError {
    /// An invalid `paula.toml` is a violation, as for every command; an unreadable
    /// file cannot answer.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Config(e) => e.exit_code(),
            Self::Read { .. } => exit::CANNOT_ANSWER,
        }
    }
}

const NAME: &str = "docs check";

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Check { .. } => NAME,
        }
    }
}

pub fn run(root: &Path, command: &Command) -> Report {
    match command {
        Command::Check { strict } => check(root, *strict)
            .unwrap_or_else(|e| Report::stopped(e.exit_code(), format!("{NAME}: {e}"))),
    }
}

/// Runs the check on the repository at `root`.
fn check(root: &Path, strict: bool) -> Result<Report, DocsError> {
    let docs = config::load(root)?.map(|c| c.docs).unwrap_or_default();
    let builtin = &config::builtin()?.docs;
    let root_dir = RootDir { root };
    // A repository with no docs is not a failing one: the gate can be wired before the
    // first document exists.
    let exists = is_dir(&root.join(&docs.dir)).map_err(|source| DocsError::Read {
        path: docs.dir.clone(),
        source,
    })?;
    if !exists {
        let mut report = Report {
            idle: Some(format!("no {}/", docs.dir.display())),
            ..Report::default()
        };
        report.say(&format!(
            "{NAME}: no {}/ directory — nothing to check.",
            docs.dir.display()
        ));
        return Ok(report);
    }
    let dir = normalize(&docs.dir);
    tracing::debug!(dir = %dir.display(), overridden = ?overrides(&docs), "docs settings");
    let mut found = Findings::default();
    for doc in living(&docs, builtin) {
        check_living(&root_dir, &dir, &doc, &mut found)?;
    }
    experience::check(&root_dir, &dir, &builtin.experience, &mut found.problems)?;
    let read = check_continued(&root_dir, &dir, &mut found.warnings)?;
    let mut report = render(&docs, found, strict, NAME);
    if read == 0 && report.exit == exit::CLEAN {
        report.idle = Some(format!("no document in {}/", docs.dir.display()));
    }
    Ok(report)
}

/// File access relative to the repository root; displayed paths stay relative.
struct RootDir<'a> {
    root: &'a Path,
}

impl RootDir<'_> {
    fn abs(&self, path: &Path) -> PathBuf {
        self.root.join(path)
    }

    fn exists(&self, path: &Path) -> bool {
        self.abs(path).exists()
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.abs(path).is_dir()
    }

    fn is_file(&self, path: &Path) -> bool {
        self.abs(path).is_file()
    }

    /// Invalid UTF-8 is replaced, not refused: a size or link check still answers.
    fn read(&self, path: &Path) -> Result<String, DocsError> {
        fs::read(self.abs(path))
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .map_err(|source| DocsError::Read {
                path: path.to_path_buf(),
                source,
            })
    }

    /// Entry names of `dir` in byte order, each with whether it is a directory
    /// (symbolic links not followed).
    fn entries(&self, dir: &Path) -> Result<Vec<(String, bool)>, DocsError> {
        let read_err = |source| DocsError::Read {
            path: dir.to_path_buf(),
            source,
        };
        let mut out = Vec::new();
        for entry in fs::read_dir(self.abs(dir)).map_err(read_err)? {
            let entry = entry.map_err(read_err)?;
            let is_dir = entry.file_type().map_err(read_err)?.is_dir();
            out.push((entry.file_name().to_string_lossy().into_owned(), is_dir));
        }
        out.sort();
        Ok(out)
    }
}

#[derive(Debug, Default)]
struct Findings {
    problems: Vec<String>,
    warnings: Vec<Warning>,
}

#[derive(Debug)]
struct Warning {
    kind: Kind,
    file: PathBuf,
    detail: String,
}

impl Warning {
    fn words(kind: Kind, file: &Path, count: usize, ceiling: Budget) -> Self {
        Self {
            kind,
            file: file.to_path_buf(),
            detail: format!("{count} words (ceiling {ceiling})"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Index,
    Unit,
    Split,
    Continued,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Index, Self::Unit, Self::Split, Self::Continued];

    fn title(self) -> &'static str {
        match self {
            Self::Index => "index over one screen",
            Self::Unit => "unit over its ceiling",
            Self::Split => "past the split threshold",
            Self::Continued => "`(continued)` heading",
        }
    }

    fn explain(self) -> &'static str {
        match self {
            Self::Index => {
                "An index is the compaction, not a table of contents: one line per unit, and \
                 enough to answer where-are-we / what-next / what-is-out. Past a screen it is \
                 being used to store facts that belong in a unit."
            }
            Self::Unit => {
                "A unit is one thing. Over the ceiling it is two units, or it carries a \
                 description that belongs elsewhere (fields → DATA-MODEL, screen behavior → \
                 EXPERIENCE, why-this-choice → an ADR). Split it; do not compress the reasoning."
            }
            Self::Split => {
                "A document meant to grow becomes a directory of units plus an index — growth \
                 adds a file, it never lengthens an existing section. /prd does the migration; \
                 split a plan by hand."
            }
            Self::Continued => {
                "A `(continued)` heading is growth by inflation: the new scope was appended to \
                 an existing section instead of arriving as its own unit."
            }
        }
    }
}

// ------------------------------------------------------------------- budgets
// The defaults live in `config/defaults.toml`; `paula.toml` overrides them per key.

#[derive(Debug, Clone, Copy)]
pub(super) struct Budgets {
    pub(super) index_ceiling: Budget,
    pub(super) unit_ceiling: Budget,
    pub(super) split_lines: Budget,
    pub(super) split_at: Budget,
}

/// A living document: an index file, and the directory of units it indexes once split.
#[derive(Debug)]
struct Living {
    index: &'static str,
    units: &'static str,
    /// Counts `## Phase` headings: the legacy single-file plan shape. Capabilities have
    /// no stable single-file marker, so a PRD is judged on size only.
    counts_phases: bool,
    budgets: Budgets,
}

fn living(docs: &Docs, builtin: &DocsDefaults) -> [Living; 2] {
    let global = docs.index_ceiling.unwrap_or(builtin.index_ceiling);
    [
        Living {
            index: "PLAN.md",
            units: "plan",
            counts_phases: true,
            budgets: budgets(global, &docs.plan, builtin.plan),
        },
        Living {
            index: "PRD.md",
            units: "prd",
            counts_phases: false,
            budgets: prd_budgets(docs, builtin),
        },
    ]
}

/// Each declared budget, else its default. An index ceiling is per document and falls
/// back to the global one.
fn budgets(global: Budget, declared: &DocBudgets, builtin: DocDefaults) -> Budgets {
    Budgets {
        index_ceiling: declared.index_ceiling.unwrap_or(global),
        unit_ceiling: declared.unit_ceiling.unwrap_or(builtin.unit_ceiling),
        split_lines: declared.split_lines.unwrap_or(builtin.split_lines),
        split_at: declared.split_at.unwrap_or(builtin.split_at),
    }
}

pub(super) fn prd_budgets(docs: &Docs, builtin: &DocsDefaults) -> Budgets {
    budgets(
        docs.index_ceiling.unwrap_or(builtin.index_ceiling),
        &docs.prd,
        builtin.prd,
    )
}

/// Reuse the index, links and budget checks without scanning unrelated documents.
pub(super) fn prd_report(
    root: &Path,
    docs: &Docs,
    strict: bool,
    problems: Vec<String>,
    inline: usize,
) -> Result<Report, DocsError> {
    let dir = normalize(&docs.dir);
    let [_, prd] = living(docs, &config::builtin()?.docs);
    let mut found = Findings {
        problems,
        ..Default::default()
    };
    if !root.join(&dir).join(prd.index).exists()
        && !root.join(&dir).join(prd.units).is_dir()
        && found.problems.is_empty()
    {
        let mut r = Report::default();
        r.say(&format!(
            "prd check: no {}/PRD.md — nothing to check.",
            dir.display()
        ));
        return Ok(r);
    }
    check_living(&RootDir { root }, &dir, &prd, &mut found)?;
    if prd.budgets.split_at.exceeded_by(inline) {
        found.warnings.push(Warning {
            kind: Kind::Split,
            file: dir.join(prd.index),
            detail: format!(
                "{inline} capabilities (threshold {}) — split into prd/ + an index",
                prd.budgets.split_at
            ),
        });
    }
    Ok(render(docs, found, strict, "prd check"))
}

/// Every budget the repository declared, in `paula.toml` key spelling.
pub(super) fn overrides(docs: &Docs) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(b) = docs.index_ceiling {
        out.push(format!("index-ceiling={b}"));
    }
    for (name, doc) in [("plan", &docs.plan), ("prd", &docs.prd)] {
        let keys = [
            ("index-ceiling", doc.index_ceiling),
            ("unit-ceiling", doc.unit_ceiling),
            ("split-lines", doc.split_lines),
            ("split-at", doc.split_at),
        ];
        for (key, value) in keys {
            if let Some(b) = value {
                out.push(format!("{name}.{key}={b}"));
            }
        }
    }
    out
}

// ------------------------------------------------------------------- checks

fn check_living(
    root_dir: &RootDir<'_>,
    dir: &Path,
    doc: &Living,
    found: &mut Findings,
) -> Result<(), DocsError> {
    let index = dir.join(doc.index);
    let units = dir.join(doc.units);
    if root_dir.is_dir(&units) {
        tracing::debug!(doc = doc.index, budgets = ?doc.budgets, "split into units");
        check_units(root_dir, &index, &units, doc, found)
    } else if root_dir.exists(&index) {
        tracing::debug!(doc = doc.index, budgets = ?doc.budgets, "single file");
        check_single(root_dir, dir, &index, doc, found)
    } else {
        tracing::debug!(doc = doc.index, "absent: skipped");
        Ok(())
    }
}

fn check_units(
    root_dir: &RootDir<'_>,
    index: &Path,
    units_dir: &Path,
    doc: &Living,
    found: &mut Findings,
) -> Result<(), DocsError> {
    let units = md_files(root_dir, units_dir)?;
    tracing::debug!(dir = %units_dir.display(), units = units.len(), "units listed");
    if !root_dir.exists(index) {
        found.problems.push(format!(
            "{}/: {} unit(s) with no {} to index them.",
            units_dir.display(),
            units.len(),
            index.display()
        ));
        return Ok(());
    }
    let text = root_dir.read(index)?;
    let count = words(&text);
    if doc.budgets.index_ceiling.exceeded_by(count) {
        let ceiling = doc.budgets.index_ceiling;
        found
            .warnings
            .push(Warning::words(Kind::Index, index, count, ceiling));
    }
    let linked = linked_paths(index, &text);
    dangling_links(root_dir, index, units_dir, &linked, &mut found.problems);
    let linked: HashSet<PathBuf> = linked.into_iter().collect();
    for unit in units {
        if !linked.contains(&unit) {
            found.problems.push(format!(
                "{}: no link from {} — a unit the index does not carry is invisible.",
                unit.display(),
                index.display()
            ));
        }
        let count = words(&root_dir.read(&unit)?);
        if doc.budgets.unit_ceiling.exceeded_by(count) {
            let ceiling = doc.budgets.unit_ceiling;
            found
                .warnings
                .push(Warning::words(Kind::Unit, &unit, count, ceiling));
        }
    }
    Ok(())
}

/// Index links into the units directory that lead nowhere.
fn dangling_links(
    root_dir: &RootDir<'_>,
    index: &Path,
    units_dir: &Path,
    linked: &[PathBuf],
    problems: &mut Vec<String>,
) {
    for target in linked {
        if target.starts_with(units_dir) && !root_dir.exists(target) {
            problems.push(format!(
                "{}: links to {}, which does not exist.",
                index.display(),
                target.display()
            ));
        }
    }
}

/// A single-file document: is it time to split?
fn check_single(
    root_dir: &RootDir<'_>,
    dir: &Path,
    index: &Path,
    doc: &Living,
    found: &mut Findings,
) -> Result<(), DocsError> {
    let text = root_dir.read(index)?;
    let lines = text.matches('\n').count() + 1;
    let units = if doc.counts_phases {
        markdown::phase_headings(&text)
    } else {
        0
    };
    let mut why = Vec::new();
    if doc.budgets.split_lines.exceeded_by(lines) {
        why.push(format!(
            "{lines} lines (threshold {})",
            doc.budgets.split_lines
        ));
    }
    if doc.budgets.split_at.exceeded_by(units) {
        why.push(format!(
            "{units} units (threshold {})",
            doc.budgets.split_at
        ));
    }
    if !why.is_empty() {
        found.warnings.push(Warning {
            kind: Kind::Split,
            file: index.to_path_buf(),
            detail: format!(
                "{} — split into {} + an index",
                why.join(", "),
                dir.join(doc.units).join("").display()
            ),
        });
    }
    Ok(())
}

/// The documented symptom of growth-by-inflation, anywhere under the docs directory.
/// Warns on `(continued)` headings and counts the documents it read.
fn check_continued(
    root_dir: &RootDir<'_>,
    dir: &Path,
    warnings: &mut Vec<Warning>,
) -> Result<usize, DocsError> {
    let mut read = 0;
    for (name, _) in root_dir.entries(dir)? {
        let path = dir.join(&name);
        if root_dir.is_dir(&path) {
            if name == "adr" {
                tracing::debug!(dir = %path.display(), "skipped: left to adr check");
            } else {
                read += check_continued(root_dir, &path, warnings)?;
            }
        } else if name.ends_with(".md") {
            tracing::trace!(file = %path.display(), "read for continued headings");
            read += 1;
            for heading in markdown::continued_headings(&root_dir.read(&path)?) {
                warnings.push(Warning {
                    kind: Kind::Continued,
                    file: path.clone(),
                    detail: heading.chars().take(70).collect(),
                });
            }
        }
    }
    Ok(read)
}

/// The unit files of a directory: `*.md` except a README, in name order.
fn md_files(root_dir: &RootDir<'_>, dir: &Path) -> Result<Vec<PathBuf>, DocsError> {
    Ok(root_dir
        .entries(dir)?
        .into_iter()
        .filter(|(name, _)| markdown::is_content_file(name))
        .map(|(name, _)| dir.join(name))
        .collect())
}

/// Local `.md` link targets of an index, resolved against its directory, deduplicated
/// in order of appearance.
fn linked_paths(file: &Path, text: &str) -> Vec<PathBuf> {
    let base = parent(file);
    let mut seen = HashSet::new();
    markdown::link_targets(text)
        .into_iter()
        .filter(|href| !markdown::has_letter_scheme(href) && href.ends_with(".md"))
        .map(|href| normalize(&base.join(href.trim_start_matches('/'))))
        .filter(|path| seen.insert(path.clone()))
        .collect()
}

fn words(text: &str) -> usize {
    text.split_whitespace().count()
}

// ------------------------------------------------------------------- report

fn render(docs: &Docs, found: Findings, strict: bool, name: &str) -> Report {
    Report {
        findings: findings(&found, strict, name),
        ..text(docs, &found, strict, name)
    }
}

/// The rule a structural problem breaks: `prd check` has its own.
fn structure(name: &str) -> Rule {
    if name == NAME {
        Rule::DocumentStructure
    } else {
        Rule::PrdFormat
    }
}

fn findings(found: &Findings, strict: bool, name: &str) -> Vec<Finding> {
    let problems = found.problems.iter().map(|message| Finding {
        rule: Some(structure(name)),
        level: Level::Error,
        message: message.clone(),
    });
    let warnings = found.warnings.iter().map(|w| Finding {
        rule: Some(Rule::DocumentBudgets),
        level: Level::advisory(strict),
        message: format!("{}: {}: {}", w.file.display(), w.kind.title(), w.detail),
    });
    problems.chain(warnings).collect()
}

fn text(docs: &Docs, found: &Findings, strict: bool, name: &str) -> Report {
    // A budget this repository moved is stated, not applied silently — a gate nobody
    // can see the thresholds of is a gate nobody trusts.
    let mut overridden = overrides(docs);
    if name != NAME {
        overridden.retain(|v| !v.starts_with("plan."));
    }
    let note = if overridden.is_empty() {
        String::new()
    } else {
        format!(
            " Overridden in {}: {}.",
            config::FILE_NAME,
            overridden.join(", ")
        )
    };
    let mut stderr = String::new();
    if !found.warnings.is_empty() {
        stderr.push_str(&warnings_text(&found.warnings, strict, &note, name));
    }
    if !found.problems.is_empty() {
        stderr.push_str(&problems_text(&found.problems, name));
        return failed(stderr);
    }
    if strict && !found.warnings.is_empty() {
        stderr.push_str(&format!(
            "{name}: {} budget warning(s), failing under --strict.\n",
            found.warnings.len()
        ));
        return failed(stderr);
    }
    let advisory = if found.warnings.is_empty() {
        String::new()
    } else {
        format!(" ({} advisory warning(s) above)", found.warnings.len())
    };
    let mut report = Report {
        err: stderr,
        ..Report::default()
    };
    report.say(&format!(
        "{name}: {}/ in order.{advisory}{note}",
        docs.dir.display()
    ));
    report
}

/// The structural problems, then the verdict that counts them.
fn problems_text(problems: &[String], name: &str) -> String {
    let mut out = String::new();
    for problem in problems {
        out.push_str(problem);
        out.push('\n');
    }
    out.push_str(&format!(
        "\n{name}: {} structural problem(s) — {}\n",
        problems.len(),
        see(structure(name))
    ));
    out
}

fn failed(stderr: String) -> Report {
    Report {
        err: stderr,
        exit: exit::VIOLATION,
        ..Report::default()
    }
}

fn warnings_text(warnings: &[Warning], strict: bool, note: &str, name: &str) -> String {
    let label = if strict { "error" } else { "warning" };
    let mut out = String::new();
    for kind in Kind::ALL {
        let group: Vec<&Warning> = warnings.iter().filter(|w| w.kind == kind).collect();
        if group.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "{name} {label}: {} × {}:\n",
            group.len(),
            kind.title()
        ));
        for w in group {
            out.push_str(&format!("  {} — {}\n", w.file.display(), w.detail));
        }
        out.push_str(&format!("  {}\n", kind.explain()));
    }
    let advisory = if strict {
        ""
    } else {
        " (advisory here — pass --strict to enforce them)."
    };
    out.push_str(&format!(
        "\nBudgets and shapes: {}{advisory}{note}\n",
        see(Rule::DocumentBudgets)
    ));
    out
}

#[cfg(test)]
mod tests;
