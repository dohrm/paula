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
use std::path::{Component, Path, PathBuf};

use crate::config::{self, Budget, ConfigError, DocBudgets, Docs};
use crate::exit;

mod experience;
mod markdown;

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

/// What the command prints and how it exits; `main` only relays it.
#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    pub stdout: String,
    pub stderr: String,
    pub code: u8,
}

/// Runs the check on the repository at `root`.
pub fn check(root: &Path, strict: bool) -> Report {
    match run(root, strict) {
        Ok(report) => report,
        Err(e) => Report {
            stdout: String::new(),
            stderr: format!("docs check: {e}\n"),
            code: e.exit_code(),
        },
    }
}

fn run(root: &Path, strict: bool) -> Result<Report, DocsError> {
    let docs = config::load(root)?.map(|c| c.docs).unwrap_or_default();
    let repo = Repo { root };
    // A repository with no docs is not a failing one: the gate can be wired before the
    // first document exists.
    if !repo.is_dir(&docs.dir) {
        return Ok(Report {
            stdout: format!(
                "docs check: no {}/ directory — nothing to check.\n",
                docs.dir.display()
            ),
            stderr: String::new(),
            code: exit::CLEAN,
        });
    }
    let dir = normalize(&docs.dir);
    let mut found = Findings::default();
    for doc in living(&docs) {
        check_living(&repo, &dir, &doc, &mut found)?;
    }
    experience::check(&repo, &dir, &mut found.problems)?;
    check_continued(&repo, &dir, &mut found.warnings)?;
    Ok(render(&docs, &found, strict))
}

/// File access relative to the repository root; displayed paths stay relative.
struct Repo<'a> {
    root: &'a Path,
}

impl Repo<'_> {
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
// Targets come from claude-rules `rules/product/documents.md`; ceilings are 1.5× the
// target, so a gate fires on a real overshoot and not on a well-written unit.

const INDEX_CEILING: u64 = 500; // words — "one screen", generously

#[derive(Debug, Clone, Copy)]
struct Budgets {
    index_ceiling: Budget,
    unit_ceiling: Budget,
    split_lines: Budget,
    split_at: Budget,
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

fn living(docs: &Docs) -> [Living; 2] {
    let global = docs.index_ceiling.unwrap_or(Budget::Ceiling(INDEX_CEILING));
    [
        Living {
            index: "PLAN.md",
            units: "plan",
            counts_phases: true,
            budgets: budgets(global, &docs.plan, [600, 400, 6]),
        },
        Living {
            index: "PRD.md",
            units: "prd",
            counts_phases: false,
            budgets: budgets(global, &docs.prd, [750, 400, 8]),
        },
    ]
}

/// `defaults`: unit ceiling, split lines, split units. An index ceiling is per document
/// and falls back to the global one.
fn budgets(global: Budget, declared: &DocBudgets, defaults: [u64; 3]) -> Budgets {
    let [unit, lines, at] = defaults;
    Budgets {
        index_ceiling: declared.index_ceiling.unwrap_or(global),
        unit_ceiling: declared.unit_ceiling.unwrap_or(Budget::Ceiling(unit)),
        split_lines: declared.split_lines.unwrap_or(Budget::Ceiling(lines)),
        split_at: declared.split_at.unwrap_or(Budget::Ceiling(at)),
    }
}

/// Every budget the repository declared, in `paula.toml` key spelling.
fn overrides(docs: &Docs) -> Vec<String> {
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
    repo: &Repo<'_>,
    dir: &Path,
    doc: &Living,
    found: &mut Findings,
) -> Result<(), DocsError> {
    let index = dir.join(doc.index);
    let units = dir.join(doc.units);
    if repo.is_dir(&units) {
        check_units(repo, &index, &units, doc, found)
    } else if repo.exists(&index) {
        check_single(repo, dir, &index, doc, found)
    } else {
        Ok(())
    }
}

fn check_units(
    repo: &Repo<'_>,
    index: &Path,
    units_dir: &Path,
    doc: &Living,
    found: &mut Findings,
) -> Result<(), DocsError> {
    let units = md_files(repo, units_dir)?;
    if !repo.exists(index) {
        found.problems.push(format!(
            "{}/: {} unit(s) with no {} to index them.",
            units_dir.display(),
            units.len(),
            index.display()
        ));
        return Ok(());
    }
    let text = repo.read(index)?;
    let count = words(&text);
    if doc.budgets.index_ceiling.exceeded_by(count) {
        let ceiling = doc.budgets.index_ceiling;
        found
            .warnings
            .push(Warning::words(Kind::Index, index, count, ceiling));
    }
    let linked = linked_paths(index, &text);
    dangling_links(repo, index, units_dir, &linked, &mut found.problems);
    let linked: HashSet<PathBuf> = linked.into_iter().collect();
    for unit in units {
        if !linked.contains(&unit) {
            found.problems.push(format!(
                "{}: no link from {} — a unit the index does not carry is invisible.",
                unit.display(),
                index.display()
            ));
        }
        let count = words(&repo.read(&unit)?);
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
    repo: &Repo<'_>,
    index: &Path,
    units_dir: &Path,
    linked: &[PathBuf],
    problems: &mut Vec<String>,
) {
    for target in linked {
        if target.starts_with(units_dir) && !repo.exists(target) {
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
    repo: &Repo<'_>,
    dir: &Path,
    index: &Path,
    doc: &Living,
    found: &mut Findings,
) -> Result<(), DocsError> {
    let text = repo.read(index)?;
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
fn check_continued(
    repo: &Repo<'_>,
    dir: &Path,
    warnings: &mut Vec<Warning>,
) -> Result<(), DocsError> {
    for (name, _) in repo.entries(dir)? {
        let path = dir.join(&name);
        if repo.is_dir(&path) {
            if name != "adr" {
                check_continued(repo, &path, warnings)?;
            }
        } else if name.ends_with(".md") {
            for heading in markdown::continued_headings(&repo.read(&path)?) {
                warnings.push(Warning {
                    kind: Kind::Continued,
                    file: path.clone(),
                    detail: heading.chars().take(70).collect(),
                });
            }
        }
    }
    Ok(())
}

/// The unit files of a directory: `*.md` except a README, in name order.
fn md_files(repo: &Repo<'_>, dir: &Path) -> Result<Vec<PathBuf>, DocsError> {
    Ok(repo
        .entries(dir)?
        .into_iter()
        .filter(|(name, _)| name.ends_with(".md") && name.to_lowercase() != "readme.md")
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

fn render(docs: &Docs, found: &Findings, strict: bool) -> Report {
    // A budget this repository moved is stated, not applied silently — a gate nobody
    // can see the thresholds of is a gate nobody trusts.
    let overridden = overrides(docs);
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
        stderr.push_str(&warnings_text(&found.warnings, strict, &note));
    }
    if !found.problems.is_empty() {
        for problem in &found.problems {
            stderr.push_str(problem);
            stderr.push('\n');
        }
        stderr.push_str("\nSee rules/product/documents.md — an index and its units must agree.\n");
        return failed(stderr);
    }
    if strict && !found.warnings.is_empty() {
        return failed(stderr);
    }
    let advisory = if found.warnings.is_empty() {
        String::new()
    } else {
        format!(" ({} advisory warning(s) above)", found.warnings.len())
    };
    Report {
        stdout: format!(
            "docs check: {}/ in order.{advisory}{note}\n",
            docs.dir.display()
        ),
        stderr,
        code: exit::CLEAN,
    }
}

fn failed(stderr: String) -> Report {
    Report {
        stdout: String::new(),
        stderr,
        code: exit::VIOLATION,
    }
}

fn warnings_text(warnings: &[Warning], strict: bool, note: &str) -> String {
    let label = if strict { "error" } else { "warning" };
    let mut out = String::new();
    for kind in Kind::ALL {
        let group: Vec<&Warning> = warnings.iter().filter(|w| w.kind == kind).collect();
        if group.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "docs check {label}: {} × {}:\n",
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
        "\nBudgets and shapes: rules/product/documents.md{advisory}{note}\n"
    ));
    out
}

// ------------------------------------------------------------------- paths

/// The directory holding `file`; empty for a bare name.
fn parent(file: &Path) -> &Path {
    file.parent().unwrap_or(Path::new(""))
}

/// Lexical normalization (`.` dropped, `a/..` folded), like Node's `path.normalize`:
/// link targets may not exist, so the filesystem is never asked.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                None | Some(Component::ParentDir | Component::CurDir) => out.push(".."),
            },
            Component::Normal(_) | Component::RootDir | Component::Prefix(_) => {
                out.push(component);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
