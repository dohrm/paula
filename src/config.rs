//! `paula.toml`: the repository's architecture declaration.
//!
//! Conventions apply without the file; it declares only what a convention cannot
//! guess. Parsing is strict (unknown keys fail) so a typo can never turn a check
//! into a silent no-op.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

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
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Adr {
    #[serde(default = "Adr::default_dir")]
    pub dir: PathBuf,
}

impl Adr {
    fn default_dir() -> PathBuf {
        PathBuf::from("docs/adr")
    }
}

impl Default for Adr {
    fn default() -> Self {
        Self {
            dir: Self::default_dir(),
        }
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

#[cfg(test)]
mod tests;
