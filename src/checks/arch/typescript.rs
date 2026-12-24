//! `paula arch typescript`: the imports of each module declared `layout = "portal-flat"`
//! follow the module map `src/{ui,layouts,core,features,pages}`.
//!
//! The project's own dependency-cruiser resolves the imports; the rules it applies are
//! `portal-flat.json`, named after paula's. Ported from claude-rules
//! `kit/ts-web/dependency-cruiser.cjs` and `local-bin.sh`, their oracle.
//!
//! Its exit code is not read: it is the NUMBER of errors, so 256 of them exit 0, and a
//! run without a TypeScript compiler sees no source and exits 0 too. The text report
//! states what it cruised; anything in it paula does not know means no answer.

use std::fs::{self, DirBuilder};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::ValueEnum;

use crate::config::{self, ConfigError, Lang, Layout, Module};
use crate::report::{Level, Report, exit, see};
use crate::rules::Rule;
use crate::support::paths::is_dir;
use crate::support::process;

/// The command name, first word of every line this check writes.
pub const PREFIX: &str = "arch typescript";

const TOOL: &str = "depcruise";
const RULES: &str = include_str!("portal-flat.json");

#[derive(Debug, thiserror::Error)]
pub enum PortalError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(
        "no layout declared — the check would pass having checked nothing; declare it in \
         {}:\n\n    [[module]]\n    path = \"<package dir>\"\n    lang = \"typescript\"\n    \
         layout = \"portal-flat\"\n",
        config::FILE_NAME
    )]
    NoDeclaration,
    #[error("{}: cannot read: {source}", .path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("{}: the module is outside the repository", .module.display())]
    Outside { module: PathBuf },
    #[error(
        "{}: no module map — neither src/features nor src/ui exists. Lay the portal out as \
         src/{{ui,layouts,core,features,pages}}, or point the module's path at the portal",
        .module.display()
    )]
    NoMap { module: PathBuf },
    #[error(
        "{}: {TOOL} is not in node_modules, from the module up to the repository root — add \
         dependency-cruiser to the devDependencies and install them",
        .module.display()
    )]
    NoTool { module: PathBuf },
    #[error("{}: cannot write the rules for {TOOL}: {source}", .path.display())]
    Rules { path: PathBuf, source: io::Error },
    #[error("{}: {TOOL} did not start: {source}", .module.display())]
    Start { module: PathBuf, source: io::Error },
    #[error("{}: {TOOL} gave no usable answer ({why}):\n{output}", .module.display())]
    Answer {
        module: PathBuf,
        why: Unusable,
        output: String,
    },
}

/// Why a report of dependency-cruiser says nothing about the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Unusable {
    #[error("a line paula does not know")]
    UnknownLine,
    #[error("no summary")]
    NoSummary,
    #[error("it read no source file")]
    NothingRead,
    #[error("its summary counts other violations than it lists")]
    Miscounted,
}

impl PortalError {
    /// A declaration or a layout to fix is a violation; a tool that is missing or does not
    /// answer is not.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Config(e) => e.exit_code(),
            Self::NoDeclaration | Self::Outside { .. } | Self::NoMap { .. } => exit::VIOLATION,
            Self::Read { .. }
            | Self::NoTool { .. }
            | Self::Rules { .. }
            | Self::Start { .. }
            | Self::Answer { .. } => exit::CANNOT_ANSWER,
        }
    }
}

/// What dependency-cruiser found in one module.
#[derive(Debug, PartialEq, Eq)]
struct Cruise {
    modules: usize,
    /// The rule broken, and the import as `from → to`.
    violations: Vec<(Rule, String)>,
}

pub fn run(root: &Path) -> Report {
    check(root).unwrap_or_else(|e| Report::stopped(e.exit_code(), format!("{PREFIX}: {e}")))
}

fn check(root: &Path) -> Result<Report, PortalError> {
    let config = config::load(root)?.ok_or(PortalError::NoDeclaration)?;
    let mut report = Report::default();
    let (mut checked, mut failed) = (0_usize, 0_usize);
    for module in config.modules.iter().filter(|m| declares(m)) {
        let cruise = check_module(root, module)?;
        checked += 1;
        failed += usize::from(!cruise.violations.is_empty());
        render(&module.path, &cruise, &mut report);
    }
    if checked == 0 {
        return Err(PortalError::NoDeclaration);
    }
    if failed == 0 {
        report.say(&format!("{PREFIX}: {checked} module(s) in order."));
    } else {
        report.exit = exit::VIOLATION;
        report.warn(&format!(
            "{PREFIX}: {failed} of {checked} module(s) break the module map."
        ));
    }
    Ok(report)
}

/// Whether this check has something to verify in the module.
pub fn declares(module: &Module) -> bool {
    match (module.lang, module.layout) {
        (Lang::TypeScript, Some(Layout::PortalFlat)) => true,
        (Lang::TypeScript, None) | (Lang::Rust, _) => false,
    }
}

fn render(module: &Path, cruise: &Cruise, report: &mut Report) {
    let module = module.display();
    if cruise.violations.is_empty() {
        report.say(&format!(
            "{PREFIX}: {module}: {} source file(s) follow the module map",
            cruise.modules
        ));
        return;
    }
    report.warn(&format!(
        "{PREFIX}: {module}: imports the module map forbids:"
    ));
    for (rule, import) in &cruise.violations {
        let what = format!("{}: {import}", rule.id());
        report.warn(&format!("  - {what}"));
        report.find(*rule, Level::Error, format!("{module}: {what}"));
    }
    for rule in Rule::value_variants() {
        if cruise.violations.iter().any(|(r, _)| r == rule) {
            report.warn(&format!("  Why and how to fix it: {}", see(*rule)));
        }
    }
}

#[tracing::instrument(level = "debug", skip_all, fields(module = %module.path.display()))]
fn check_module(root: &Path, module: &Module) -> Result<Cruise, PortalError> {
    let name = &module.path;
    let real = |path: PathBuf| {
        fs::canonicalize(&path).map_err(|source| PortalError::Read { path, source })
    };
    let (root, package) = (real(root.to_path_buf())?, real(root.join(name))?);
    if !package.starts_with(&root) {
        return Err(PortalError::Outside {
            module: name.clone(),
        });
    }
    let mut mapped = false;
    for dir in ["src/features", "src/ui"] {
        let path = package.join(dir);
        mapped |= is_dir(&path).map_err(|source| PortalError::Read { path, source })?;
    }
    if !mapped {
        return Err(PortalError::NoMap {
            module: name.clone(),
        });
    }
    let tool = local_tool(&root, &package).ok_or_else(|| PortalError::NoTool {
        module: name.clone(),
    })?;
    tracing::debug!(tool = %tool.display(), "tool found");
    let rules = RulesFile::write()?;
    let config = rules.path().display().to_string();
    let args = ["src", "--config", &config, "--output-type", "err"];
    let done = process::run(&tool, &args, &package).map_err(|source| PortalError::Start {
        module: name.clone(),
        source,
    })?;
    let out = String::from_utf8_lossy(&done.stdout);
    read_report(&out).map_err(|why| PortalError::Answer {
        module: name.clone(),
        why,
        output: format!("{out}{}", String::from_utf8_lossy(&done.stderr)),
    })
}

/// The tool in the nearest `node_modules`, from the package up to the repository root (a
/// hoisted workspace). Never a global one, never above the root, never `npm exec`, which
/// can fetch a placeholder that always succeeds.
fn local_tool(root: &Path, package: &Path) -> Option<PathBuf> {
    package
        .ancestors()
        .take_while(|dir| dir.starts_with(root))
        .map(|dir| dir.join("node_modules/.bin").join(TOOL))
        .find(|tool| tool.is_file())
}

/// Reads the `err` report: one `error <rule>: <from> → <to>` line per violation, then a
/// summary. A line after it is a warning that sources may have been missed.
fn read_report(text: &str) -> Result<Cruise, Unusable> {
    let mut violations = Vec::new();
    let mut summary = None;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if summary.is_some() {
            return Err(Unusable::UnknownLine);
        }
        if let Some(violation) = violation(line) {
            violations.push(violation);
        } else {
            summary = Some(summary_of(line).ok_or(Unusable::UnknownLine)?);
        }
    }
    let (counted, modules) = summary.ok_or(Unusable::NoSummary)?;
    if modules == 0 {
        return Err(Unusable::NothingRead);
    }
    if counted != violations.len() {
        return Err(Unusable::Miscounted);
    }
    tracing::debug!(modules, violations = counted, "report read");
    Ok(Cruise {
        modules,
        violations,
    })
}

fn violation(line: &str) -> Option<(Rule, String)> {
    let (rule, import) = line.strip_prefix("error ")?.split_once(": ")?;
    let rule = Rule::from_str(rule, false).ok()?;
    Some((rule, import.to_owned()))
}

/// `✔ no dependency violations found (9 modules, …)` or
/// `x 2 dependency violations (…). 12 modules, …`: the violations, then the modules.
fn summary_of(line: &str) -> Option<(usize, usize)> {
    let (violations, rest) = match line.split_once("no dependency violations found (") {
        Some((_, rest)) => (0, rest),
        None => {
            let (count, rest) = line
                .strip_prefix("x ")?
                .split_once(" dependency violations (")?;
            (count.parse().ok()?, rest.split_once("). ")?.1)
        }
    };
    let (modules, _) = rest.split_once(" modules, ")?;
    Some((violations, modules.parse().ok()?))
}

/// The rules, in a private temporary directory removed on drop: dependency-cruiser only
/// reads them from a file, and the repository is not paula's to write to.
struct RulesFile {
    dir: PathBuf,
}

impl RulesFile {
    fn write() -> Result<Self, PortalError> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("paula-{}-{nanos}", std::process::id()));
        let failed = |source| PortalError::Rules {
            path: dir.clone(),
            source,
        };
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        // Fails on a directory that exists, so nobody else can have prepared this one.
        builder.create(&dir).map_err(failed)?;
        let file = Self { dir: dir.clone() };
        fs::write(file.path(), RULES).map_err(failed)?;
        Ok(file)
    }

    fn path(&self) -> PathBuf {
        self.dir.join("portal-flat.json")
    }
}

impl Drop for RulesFile {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.dir) {
            tracing::debug!(dir = %self.dir.display(), error = %e, "rules not removed");
        }
    }
}

#[cfg(test)]
mod tests;
