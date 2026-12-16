//! `paula.toml`: the repository's architecture declaration.
//!
//! Conventions apply without the file; it declares only what a convention cannot
//! guess. Parsing is strict (unknown keys fail) so a typo can never turn a check
//! into a silent no-op.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use std::fmt;

use serde::Deserialize;
use serde::de::{self, Deserializer, Unexpected, Visitor};

/// The only format version this build reads.
pub const VERSION: i64 = 1;

/// The file name looked up at the repository root.
pub const FILE_NAME: &str = "paula.toml";

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Config {
    pub version: i64,
    #[serde(default)]
    pub adr: Adr,
    #[serde(default, rename = "module")]
    pub modules: Vec<Module>,
    #[serde(default)]
    pub docs: Docs,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Adr {
    #[serde(default = "Adr::default_dir")]
    pub dir: PathBuf,
    /// Words per record before the budget warns. Absent: [`Adr::DEFAULT_UNIT_CEILING`].
    #[serde(default)]
    pub unit_ceiling: Option<UnitCeiling>,
    /// Words that qualify `ADR-NNNN` as another repository's record (`shared ADR-0042`).
    /// Replaces the defaults; it does not extend them.
    #[serde(default = "Adr::default_external_prefixes")]
    pub external_prefixes: Vec<String>,
    /// Repo-relative path prefixes the dangling-reference scan skips.
    #[serde(default)]
    pub reference_exclude: Vec<String>,
}

impl Adr {
    /// One decision, one screen.
    pub const DEFAULT_UNIT_CEILING: u32 = 600;

    fn default_dir() -> PathBuf {
        PathBuf::from("docs/adr")
    }

    fn default_external_prefixes() -> Vec<String> {
        vec!["shared".to_owned(), "enterprise".to_owned()]
    }

    /// The `reference-exclude` entries as git pathspecs. Entries that fail
    /// [`normalize_prefix`] are refused by [`parse`], so none is dropped here
    /// from a parsed declaration.
    pub fn reference_prefixes(&self) -> Vec<String> {
        self.reference_exclude
            .iter()
            .filter_map(|p| normalize_prefix(p))
            .collect()
    }
}

impl Default for Adr {
    fn default() -> Self {
        Self {
            dir: Self::default_dir(),
            unit_ceiling: None,
            external_prefixes: Self::default_external_prefixes(),
            reference_exclude: Vec::new(),
        }
    }
}

/// `unit-ceiling = 900`, or `unit-ceiling = "none"` for no ceiling at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "toml::Value")]
pub enum UnitCeiling {
    Words(u32),
    Unlimited,
}

impl TryFrom<toml::Value> for UnitCeiling {
    type Error = String;

    fn try_from(value: toml::Value) -> Result<Self, Self::Error> {
        match &value {
            toml::Value::Integer(n) if *n > 0 => u32::try_from(*n)
                .map(Self::Words)
                .map_err(|_| format!("`unit-ceiling` is too large: {n}")),
            toml::Value::String(s) if s == "none" => Ok(Self::Unlimited),
            _ => Err(format!(
                "`unit-ceiling` must be a positive integer, or \"none\" for no ceiling; got {value}"
            )),
        }
    }
}

impl std::fmt::Display for UnitCeiling {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Words(n) => write!(f, "{n}"),
            Self::Unlimited => write!(f, "\"none\""),
        }
    }
}

/// A repo-relative path prefix, normalised the POSIX way (`./fixtures/` → `fixtures`).
/// `None` when it is absolute, empty after normalisation (`.` would exclude the whole
/// repository: the scan off, without a word) or climbs above the root.
pub fn normalize_prefix(raw: &str) -> Option<String> {
    let slashed = raw.replace('\\', "/");
    let drive = raw.as_bytes().get(1) == Some(&b':');
    if slashed.starts_with('/') || drive {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in slashed.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Module {
    pub path: PathBuf,
    pub lang: Lang,
    /// Present when the module follows the hexagonal dependency rule.
    pub hexagonal: Option<Hexagonal>,
}

/// Languages `paula` can check. A new variant arrives with its first check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Rust,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Hexagonal {
    /// Packages that form the core: they never depend on infrastructure or adapters.
    pub core: Vec<String>,
    /// Core features only an adapter turns on (e.g. an OpenAPI derive).
    #[serde(default)]
    pub wire_features: Vec<String>,
    #[serde(default)]
    pub forbid: Forbid,
    #[serde(default, rename = "exception")]
    pub exceptions: Vec<Exception>,
}

/// Additions to the built-in forbidden list. It extends, never replaces: a repository
/// can tighten the rule, not quietly loosen it.
#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Forbid {
    #[serde(default)]
    pub extend: Vec<String>,
}

/// A tolerated edge from a core package to a forbidden one. Refused without a reason.
#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Exception {
    pub from: String,
    pub to: String,
    pub reason: String,
}

/// The living documents `paula docs check` reads. Every budget is optional: an absent
/// one takes the built-in default, and a declared one is reported as overridden.
#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Docs {
    #[serde(default = "Docs::default_dir")]
    pub dir: PathBuf,
    /// Words; the fallback for a document that declares no index ceiling of its own.
    pub index_ceiling: Option<Budget>,
    #[serde(default)]
    pub plan: DocBudgets,
    #[serde(default)]
    pub prd: DocBudgets,
}

impl Docs {
    fn default_dir() -> PathBuf {
        PathBuf::from("docs")
    }
}

impl Default for Docs {
    fn default() -> Self {
        Self {
            dir: Self::default_dir(),
            index_ceiling: None,
            plan: DocBudgets::default(),
            prd: DocBudgets::default(),
        }
    }
}

/// One living document's budgets. Numbers only: the shape — units plus a compacted
/// index — is doctrine, not configuration.
#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct DocBudgets {
    /// Words in the index.
    pub index_ceiling: Option<Budget>,
    /// Words in one unit.
    pub unit_ceiling: Option<Budget>,
    /// Lines past which a single-file document is told to split.
    pub split_lines: Option<Budget>,
    /// Units past which a single-file document is told to split.
    pub split_at: Option<Budget>,
}

/// A ceiling: a positive integer, or `"none"` for no ceiling. Zero is refused, so a
/// typo can never silently disable a budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Budget {
    Ceiling(u64),
    Unlimited,
}

impl Budget {
    pub fn exceeded_by(self, count: usize) -> bool {
        match self {
            Self::Ceiling(ceiling) => u64::try_from(count).map_or(true, |n| n > ceiling),
            Self::Unlimited => false,
        }
    }
}

impl fmt::Display for Budget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ceiling(n) => write!(f, "{n}"),
            Self::Unlimited => f.write_str("none"),
        }
    }
}

impl<'de> Deserialize<'de> for Budget {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(BudgetVisitor)
    }
}

struct BudgetVisitor;

impl Visitor<'_> for BudgetVisitor {
    type Value = Budget;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a positive integer, or \"none\" for no ceiling")
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Budget, E> {
        match u64::try_from(v) {
            Ok(n) if n > 0 => Ok(Budget::Ceiling(n)),
            Ok(_) | Err(_) => Err(E::invalid_value(Unexpected::Signed(v), &self)),
        }
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Budget, E> {
        if v > 0 {
            Ok(Budget::Ceiling(v))
        } else {
            Err(E::invalid_value(Unexpected::Unsigned(v), &self))
        }
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Budget, E> {
        if v == "none" {
            Ok(Budget::Unlimited)
        } else {
            Err(E::invalid_value(Unexpected::Str(v), &self))
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{path}: cannot read: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("{path}: {source}")]
    Syntax {
        path: PathBuf,
        source: toml::de::Error,
    },
    #[error("{path}: `version` is missing; this paula reads version {VERSION}")]
    MissingVersion { path: PathBuf },
    #[error("{path}: version {found} is not supported; this paula reads version {VERSION}")]
    UnsupportedVersion { path: PathBuf, found: String },
    #[error("{path}: `adr.{key}` holds an empty entry; remove it")]
    EmptyAdrEntry { path: PathBuf, key: &'static str },
    #[error(
        "{path}: `adr.reference-exclude` entries are repo-relative path prefixes below the root; got \"{entry}\""
    )]
    ReferenceExcludeOutsideRepo { path: PathBuf, entry: String },
    #[error("{path}: module `{module}`: `hexagonal.core` is empty; name the core package(s)")]
    EmptyCore { path: PathBuf, module: PathBuf },
    #[error("{path}: module `{module}`: exception `{from}` -> `{to}` has no reason")]
    ExceptionWithoutReason {
        path: PathBuf,
        module: PathBuf,
        from: String,
        to: String,
    },
}

impl ConfigError {
    /// One rule for every command: a declaration to fix is a violation; a file that
    /// cannot be read leaves the command unable to answer.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Read { .. } => crate::exit::CANNOT_ANSWER,
            Self::Syntax { .. }
            | Self::MissingVersion { .. }
            | Self::UnsupportedVersion { .. }
            | Self::EmptyAdrEntry { .. }
            | Self::ReferenceExcludeOutsideRepo { .. }
            | Self::EmptyCore { .. }
            | Self::ExceptionWithoutReason { .. } => crate::exit::VIOLATION,
        }
    }
}

/// Loads `paula.toml` from `root`. `Ok(None)`: no file, conventions apply.
pub fn load(root: &Path) -> Result<Option<Config>, ConfigError> {
    let path = root.join(FILE_NAME);
    match fs::read_to_string(&path) {
        Ok(text) => parse(&text, &path).map(Some),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(ConfigError::Read { path, source }),
    }
}

/// Parses and validates a declaration. `path` only labels the errors.
pub fn parse(text: &str, path: &Path) -> Result<Config, ConfigError> {
    let syntax = |source| ConfigError::Syntax {
        path: path.to_path_buf(),
        source,
    };
    // The version is read before the schema: a newer file must be refused for its
    // version, not for the keys this build does not know yet.
    let table: toml::Table = toml::from_str(text).map_err(syntax)?;
    match table.get("version") {
        None => {
            return Err(ConfigError::MissingVersion {
                path: path.to_path_buf(),
            });
        }
        Some(toml::Value::Integer(VERSION)) => {}
        Some(other) => {
            return Err(ConfigError::UnsupportedVersion {
                path: path.to_path_buf(),
                found: other.to_string(),
            });
        }
    }
    let config: Config = toml::from_str(text).map_err(syntax)?;
    validate(&config, path)?;
    Ok(config)
}

fn validate(config: &Config, path: &Path) -> Result<(), ConfigError> {
    validate_adr(&config.adr, path)?;
    for module in &config.modules {
        let Some(hex) = &module.hexagonal else {
            continue;
        };
        if hex.core.is_empty() {
            return Err(ConfigError::EmptyCore {
                path: path.to_path_buf(),
                module: module.path.clone(),
            });
        }
        if let Some(e) = hex.exceptions.iter().find(|e| e.reason.trim().is_empty()) {
            return Err(ConfigError::ExceptionWithoutReason {
                path: path.to_path_buf(),
                module: module.path.clone(),
                from: e.from.clone(),
                to: e.to.clone(),
            });
        }
    }
    Ok(())
}

fn validate_adr(adr: &Adr, path: &Path) -> Result<(), ConfigError> {
    let empty = |key| ConfigError::EmptyAdrEntry {
        path: path.to_path_buf(),
        key,
    };
    if adr.external_prefixes.iter().any(|p| p.trim().is_empty()) {
        return Err(empty("external-prefixes"));
    }
    if adr.reference_exclude.iter().any(|p| p.trim().is_empty()) {
        return Err(empty("reference-exclude"));
    }
    match adr
        .reference_exclude
        .iter()
        .find(|p| normalize_prefix(p).is_none())
    {
        Some(entry) => Err(ConfigError::ReferenceExcludeOutsideRepo {
            path: path.to_path_buf(),
            entry: entry.clone(),
        }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
