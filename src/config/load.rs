//! Reading `paula.toml`: the version first, then the strict schema, then the rules a
//! schema cannot say (an exception needs a reason, a core is never empty).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::defaults::{self, Defaults, DefaultsError};
use super::schema::{Adr, Config, Lang, Module, normalize_prefix};
use crate::report::exit;

/// The only format version this build reads.
pub const VERSION: i64 = 1;

/// The file name looked up at the repository root.
pub const FILE_NAME: &str = "paula.toml";

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error(transparent)]
    Defaults(#[from] DefaultsError),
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
    #[error("{path}: module `{module}`: `{key}` does not apply to lang \"{lang}\"; remove it")]
    NotForLang {
        path: PathBuf,
        module: PathBuf,
        key: &'static str,
        lang: Lang,
    },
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
            Self::Defaults(_) | Self::Read { .. } => exit::CANNOT_ANSWER,
            Self::Syntax { .. }
            | Self::MissingVersion { .. }
            | Self::UnsupportedVersion { .. }
            | Self::EmptyAdrEntry { .. }
            | Self::ReferenceExcludeOutsideRepo { .. }
            | Self::EmptyCore { .. }
            | Self::NotForLang { .. }
            | Self::ExceptionWithoutReason { .. } => exit::VIOLATION,
        }
    }
}

/// Loads `paula.toml` from `root`. `Ok(None)`: no file, conventions apply.
pub fn load(root: &Path) -> Result<Option<Config>, ConfigError> {
    // Checked even without a file: the caller then applies the defaults.
    builtin()?;
    let path = root.join(FILE_NAME);
    match fs::read_to_string(&path) {
        Ok(text) => {
            let config = parse(&text, &path)?;
            tracing::debug!(path = %path.display(), version = VERSION, modules = config.modules.len(), "declaration read");
            Ok(Some(config))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            tracing::debug!(path = %path.display(), "no declaration: built-in defaults apply");
            Ok(None)
        }
        Err(source) => Err(ConfigError::Read { path, source }),
    }
}

/// Parses and validates a declaration. `path` only labels the errors.
pub fn parse(text: &str, path: &Path) -> Result<Config, ConfigError> {
    builtin()?;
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
        if let Some(key) = misplaced(module) {
            return Err(ConfigError::NotForLang {
                path: path.to_path_buf(),
                module: module.path.clone(),
                key,
                lang: module.lang,
            });
        }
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

/// The key of a check the module's language does not have: ignored, it would read as
/// enforced.
fn misplaced(module: &Module) -> Option<&'static str> {
    match module.lang {
        Lang::Rust => module.layout.map(|_| "layout"),
        Lang::TypeScript => module
            .hexagonal
            .as_ref()
            .map(|_| "hexagonal")
            .or(module.known_violations.as_ref().map(|_| "known-violations")),
    }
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

/// The built-in defaults, or why this build cannot read them.
pub fn builtin() -> Result<&'static Defaults, ConfigError> {
    Ok(defaults::embedded()?)
}
