//! The built-in defaults, `defaults.toml`: embedded in the binary, parsed once, typed.
//! Data only — what a check bans, exempts or budgets when `paula.toml` is silent.
//! A file that does not parse is a broken build: every command reports it and exits
//! [`CANNOT_ANSWER`](crate::report::exit::CANNOT_ANSWER), never panics.

use std::path::PathBuf;
use std::sync::LazyLock;

use serde::Deserialize;

use super::schema::{Budget, UnitCeiling};

const EMBEDDED: &str = include_str!("defaults.toml");

static PARSED: LazyLock<Result<Defaults, DefaultsError>> = LazyLock::new(|| parse(EMBEDDED));

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Defaults {
    pub adr: AdrDefaults,
    pub docs: DocsDefaults,
    pub rust: RustDefaults,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct AdrDefaults {
    pub required_sections: Vec<String>,
    pub optional_section: String,
    pub dir: PathBuf,
    pub unit_ceiling: UnitCeiling,
    pub external_prefixes: Vec<String>,
    pub statuses: Vec<String>,
    pub section_keywords: Vec<String>,
    pub never_scanned: Vec<NeverScanned>,
}

/// A path prefix the dangling-reference scan always skips.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct NeverScanned {
    pub path: String,
    #[allow(
        dead_code,
        reason = "required so the file says why; read by the tests, not printed"
    )]
    pub reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct DocsDefaults {
    pub dir: PathBuf,
    pub index_ceiling: Budget,
    pub plan: DocDefaults,
    pub prd: DocDefaults,
    pub product: ProductDefaults,
    pub experience: ExperienceDefaults,
}

/// One living document's default budgets.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct DocDefaults {
    pub unit_ceiling: Budget,
    pub split_lines: Budget,
    pub split_at: Budget,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct ExperienceDefaults {
    pub required_fields: Vec<String>,
    pub required_sections: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct RustDefaults {
    pub forbidden: Vec<Forbidden>,
}

/// An infrastructure crate the core never reaches, and why.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Forbidden {
    #[serde(rename = "crate")]
    pub krate: String,
    pub reason: String,
    /// Set on the crates one package never declares from both sides.
    pub side: Option<Side>,
}

/// Which end of a request a crate sits at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Web,
    Database,
}

#[derive(Debug, Clone, thiserror::Error)]
#[error(
    "the built-in defaults (src/config/defaults.toml) do not parse — this paula build \
     is broken; report it: {reason}"
)]
pub struct DefaultsError {
    reason: String,
}

/// The embedded defaults, parsed on first use.
pub fn embedded() -> Result<&'static Defaults, DefaultsError> {
    PARSED.as_ref().map_err(Clone::clone)
}

fn parse(text: &str) -> Result<Defaults, DefaultsError> {
    toml::from_str(text).map_err(|e: toml::de::Error| DefaultsError {
        reason: e.to_string(),
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct ProductDefaults {
    pub index_sections: Vec<String>,
    pub unit_sections: Vec<String>,
    pub statuses: Vec<String>,
}

#[cfg(test)]
mod tests;
