//! `paula rust check`: conventions of Rust source that clippy does not check, on every
//! package of each `lang = "rust"` module. What each rule looks for is in `source`; this
//! module finds the files, and the integration test targets cargo would build.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use clap::Subcommand;

use crate::config::{self, ConfigError, Lang, Module};
use crate::report::{Report, exit};
use crate::rules::Rule;
use crate::support::cargo::{self, CargoError};

mod source;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Test layout, `#[instrument]` without `skip_all`, catch-all error variants.
    Check,
}

const NAME: &str = "rust check";

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Check => NAME,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RustError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Cargo(#[from] CargoError),
    #[error(
        "no Rust module declared — the check would pass having checked nothing; declare it in \
         {}:\n\n    [[module]]\n    path = \"<cargo workspace dir>\"\n    lang = \"rust\"\n",
        config::FILE_NAME
    )]
    NoDeclaration,
    #[error("{}: cannot read: {source}", .path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("{}:{line}: cannot parse this Rust source: {source}", .path.display())]
    Parse {
        path: PathBuf,
        line: usize,
        source: syn::Error,
    },
    #[error("{}: {source}", .path.display())]
    Manifest {
        path: PathBuf,
        source: toml::de::Error,
    },
}

impl RustError {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Config(e) => e.exit_code(),
            Self::NoDeclaration => exit::VIOLATION,
            Self::Cargo(_) | Self::Read { .. } | Self::Parse { .. } | Self::Manifest { .. } => {
                exit::CANNOT_ANSWER
            }
        }
    }
}

pub fn run(root: &Path, command: &Command) -> Report {
    match command {
        Command::Check => {
            check(root).unwrap_or_else(|e| Report::stopped(e.exit_code(), format!("{NAME}: {e}")))
        }
    }
}

fn check(root: &Path) -> Result<Report, RustError> {
    let config = config::load(root)?.ok_or(RustError::NoDeclaration)?;
    let mut report = Report::default();
    let (mut checked, mut failed) = (0_usize, 0_usize);
    for module in config.modules.iter().filter(|m| m.lang == Lang::Rust) {
        let (files, mut violations) = check_module(root, module)?;
        checked += 1;
        let shown = module.path.display();
        for (rule, known) in module.known_violations.iter().flat_map(|k| k.declared()) {
            if settle(&mut violations, rule, known) {
                report.say(&format!("{NAME}: {shown}: {known} known, {}", rule.id()));
            }
        }
        if violations.is_empty() {
            report.say(&format!("{NAME}: {shown}: {files} source file(s) in order"));
        } else {
            failed += 1;
            let heading = format!("{NAME}: {shown}: conventions broken:");
            report.broken(&heading, &violations);
        }
    }
    if checked == 0 {
        return Err(RustError::NoDeclaration);
    }
    if failed == 0 {
        report.say(&format!("{NAME}: {checked} module(s) in order."));
    } else {
        report.exit = exit::VIOLATION;
        report.warn(&format!(
            "{NAME}: {failed} of {checked} module(s) break a source convention."
        ));
    }
    Ok(report)
}

/// Holds the violations of `rule` against the declared count. True when they match: they
/// are then dropped. Otherwise the list says which way the count is off.
fn settle(violations: &mut Vec<(Rule, String)>, rule: Rule, known: usize) -> bool {
    let found = violations.iter().filter(|(r, _)| *r == rule).count();
    tracing::debug!(rule = rule.id(), found, known, "known violations compared");
    if found > known {
        let what = format!(
            "{found} found, {known} known in {}: fix what is new, the number only goes down",
            config::FILE_NAME
        );
        violations.insert(0, (rule, what));
        return false;
    }
    violations.retain(|(r, _)| *r != rule);
    if found < known {
        let fix = match found {
            0 => "remove the line".to_owned(),
            n => format!("lower the number to {n}"),
        };
        let what = format!(
            "{found} found, {known} known in {}: {fix}, so the debt cannot come back",
            config::FILE_NAME
        );
        violations.push((rule, what));
    }
    found == known
}

/// How many files were read, and each violation with where it is.
#[tracing::instrument(level = "debug", skip_all, fields(module = %module.path.display()))]
fn check_module(root: &Path, module: &Module) -> Result<(usize, Vec<(Rule, String)>), RustError> {
    // cargo prints real paths, so messages are cut from the real root.
    let real = read(root, |p| fs::canonicalize(p))?;
    let mut files = BTreeSet::new();
    let mut violations = Vec::new();
    for manifest in cargo::members(&cargo::module_dir(root, &module.path))?.values() {
        let package = manifest.parent().unwrap_or(manifest);
        for target in test_targets(manifest, package)? {
            let shown = target.strip_prefix(&real).unwrap_or(&target).display();
            violations.push((
                Rule::OneIntegrationTestCrate,
                format!("{shown}: a test crate of its own; make it a module of tests/it/main.rs"),
            ));
        }
        sources(package, &mut files)?;
    }
    for file in &files {
        let shown = file.strip_prefix(&real).unwrap_or(file);
        let text = read(file, |p| fs::read_to_string(p))?;
        let found = source::check(&text).map_err(|source| RustError::Parse {
            path: shown.to_path_buf(),
            line: source.span().start().line,
            source,
        })?;
        tracing::trace!(file = %shown.display(), found = found.len(), "file parsed");
        for f in found {
            violations.push((
                f.rule,
                format!("{}:{}: {}", shown.display(), f.line, f.what),
            ));
        }
    }
    tracing::debug!(
        files = files.len(),
        violations = violations.len(),
        "sources read"
    );
    Ok((files.len(), violations))
}

fn read<T>(path: &Path, with: impl Fn(&Path) -> io::Result<T>) -> Result<T, RustError> {
    with(path).map_err(|source| RustError::Read {
        path: path.to_path_buf(),
        source,
    })
}

/// The entries of a directory, sorted; none when it does not exist.
fn entries(dir: &Path) -> Result<Vec<PathBuf>, RustError> {
    if !read(dir, |d| d.try_exists())? {
        return Ok(Vec::new());
    }
    let mut paths = read(dir, |d| {
        fs::read_dir(d)?
            .map(|e| Ok(e?.path()))
            .collect::<io::Result<Vec<_>>>()
    })?;
    paths.sort();
    Ok(paths)
}

fn is_rust(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "rs") && path.is_file()
}

/// Every `.rs` file of the package. A directory with its own manifest is another package:
/// a member is read on its own, anything else is not this workspace's code.
fn sources(dir: &Path, files: &mut BTreeSet<PathBuf>) -> Result<(), RustError> {
    for path in entries(dir)? {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if is_rust(&path) {
            files.insert(path);
        } else if path.is_dir()
            && !path.is_symlink()
            && !name.starts_with('.')
            && !["target", "node_modules"].contains(&name.as_ref())
            && !path.join("Cargo.toml").is_file()
        {
            sources(&path, files)?;
        }
    }
    Ok(())
}

/// The integration test targets that are not `tests/it/main.rs`: what cargo discovers in
/// `tests/` unless `autotests = false`, and what the manifest declares.
fn test_targets(manifest: &Path, package: &Path) -> Result<BTreeSet<PathBuf>, RustError> {
    let text = read(manifest, |p| fs::read_to_string(p))?;
    let table: toml::Table = toml::from_str(&text).map_err(|source| RustError::Manifest {
        path: manifest.to_path_buf(),
        source,
    })?;
    let tests = package.join("tests");
    let mut targets = BTreeSet::new();
    let auto = table
        .get("package")
        .and_then(|p| p.get("autotests"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(true);
    if auto {
        for path in entries(&tests)? {
            let main = path.join("main.rs");
            if is_rust(&path) {
                targets.insert(path);
            } else if main.is_file() {
                targets.insert(main);
            }
        }
    }
    let declared = table.get("test").and_then(toml::Value::as_array);
    for test in declared.into_iter().flatten() {
        let field = |key| test.get(key).and_then(toml::Value::as_str);
        if let Some(path) = field("path") {
            targets.insert(package.join(crate::support::paths::normalize(Path::new(path))));
        } else if let Some(name) = field("name") {
            let file = tests.join(format!("{name}.rs"));
            let dir = tests.join(name).join("main.rs");
            targets.insert(if file.is_file() { file } else { dir });
        }
    }
    targets.remove(&tests.join("it/main.rs"));
    Ok(targets)
}
