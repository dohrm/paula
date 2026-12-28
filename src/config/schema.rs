//! The shape of `paula.toml`: what each table declares and its defaults.

use std::fmt;
use std::num::NonZeroUsize;
use std::path::PathBuf;

use serde::Deserialize;
use serde::de::{self, Deserializer, Unexpected, Visitor};

use super::defaults;
use crate::rules::Rule;

#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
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
    /// Words per record before the budget warns. Absent: the built-in default.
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

// The serde defaults below read the embedded defaults. `load` and `parse` refuse a
// broken defaults file before any of them runs, so their empty fallback is never what
// a check sees.
impl Adr {
    fn default_dir() -> PathBuf {
        defaults::embedded()
            .map(|d| d.adr.dir.clone())
            .unwrap_or_default()
    }

    fn default_external_prefixes() -> Vec<String> {
        defaults::embedded()
            .map(|d| d.adr.external_prefixes.clone())
            .unwrap_or_default()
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
    /// Present when the module's directories follow a known map.
    pub layout: Option<Layout>,
    /// Violations the module had when it adopted the source rules.
    pub known_violations: Option<KnownViolations>,
}

/// How many violations of each source rule a module already holds. The count is exact:
/// one more fails, and so does one fewer until the number follows. It only goes down.
#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct KnownViolations {
    unit_tests_in_their_own_file: Option<NonZeroUsize>,
    one_integration_test_crate: Option<NonZeroUsize>,
    instrument_skips_all: Option<NonZeroUsize>,
    no_catch_all_error: Option<NonZeroUsize>,
}

impl KnownViolations {
    /// The declared counts, by rule.
    pub fn declared(&self) -> impl Iterator<Item = (Rule, usize)> {
        [
            (
                Rule::UnitTestsInTheirOwnFile,
                self.unit_tests_in_their_own_file,
            ),
            (
                Rule::OneIntegrationTestCrate,
                self.one_integration_test_crate,
            ),
            (Rule::InstrumentSkipsAll, self.instrument_skips_all),
            (Rule::NoCatchAllError, self.no_catch_all_error),
        ]
        .into_iter()
        .filter_map(|(rule, count)| Some((rule, count?.get())))
    }
}

/// Languages `paula` can check. A new variant arrives with its first check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Rust,
    TypeScript,
}

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Rust => "rust",
            Self::TypeScript => "typescript",
        })
    }
}

/// A module map `paula` knows the import rules of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    /// `src/{ui,layouts,core,features,pages}`, one directory per feature.
    PortalFlat,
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
        defaults::embedded()
            .map(|d| d.docs.dir.clone())
            .unwrap_or_default()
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
