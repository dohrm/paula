//! The corpus: where `paula.toml` puts the records, how to find that dir in the work
//! tree, and each record read into its verdicts.

use std::fs;
use std::path::{Path, PathBuf};

use super::AdrError;
use super::budget::odd_sections;
use super::guard::{Guard, status_problem};
use crate::config::{self, Adr, AdrDefaults, UnitCeiling};
use crate::support::{git, markdown, paths};

/// The `[adr]` settings and where they put the corpus.
pub(super) struct Corpus {
    pub(super) settings: Adr,
    /// The built-in lists and budget `paula.toml` does not override.
    pub(super) builtin: &'static AdrDefaults,
    /// The dir as `paula.toml` spells it, for messages.
    pub(super) shown: String,
    /// The dir from the process working directory, for the filesystem.
    pub(super) path: PathBuf,
}

impl Corpus {
    pub(super) fn load(root: &Path) -> Result<Self, AdrError> {
        let settings = config::load(root)?.map(|c| c.adr).unwrap_or_default();
        let corpus = Self {
            builtin: &config::builtin()?.adr,
            shown: slashed(&settings.dir),
            path: root.join(&settings.dir),
            settings,
        };
        tracing::debug!(
            dir = %corpus.shown,
            ceiling = ?corpus.ceiling(),
            ceiling_overridden = corpus.settings.unit_ceiling.is_some(),
            external_prefixes = ?corpus.settings.external_prefixes,
            reference_exclude = ?corpus.settings.reference_exclude,
            "corpus settings"
        );
        Ok(corpus)
    }

    /// The records' file names, sorted: every `.md` but a README.
    pub(super) fn records(&self) -> Result<Vec<String>, AdrError> {
        let read_dir = |source| AdrError::ReadDir {
            path: self.path.clone(),
            source,
        };
        if !paths::is_dir(&self.path).map_err(read_dir)? {
            return Ok(Vec::new());
        }
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.path).map_err(read_dir)? {
            let entry = entry.map_err(read_dir)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_file = entry.file_type().map_err(read_dir)?.is_file();
            if is_file && markdown::is_content_file(&name) {
                names.push(name);
            }
        }
        names.sort();
        tracing::debug!(dir = %self.shown, records = names.len(), "records listed");
        Ok(names)
    }

    /// A record's path relative to the root, the way messages and git name it.
    pub(super) fn shown(&self, name: &str) -> String {
        slashed(&self.settings.dir.join(name))
    }

    pub(super) fn ceiling(&self) -> Option<u32> {
        match self
            .settings
            .unit_ceiling
            .unwrap_or(self.builtin.unit_ceiling)
        {
            UnitCeiling::Words(n) => Some(n),
            UnitCeiling::Unlimited => None,
        }
    }

    /// Appended to the budget lines when the repository moved the ceiling.
    pub(super) fn budget_note(&self) -> String {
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

/// The corpus dir relative to the work tree's root, as git prints paths: `None` when
/// the dir is not below the root; `""` when it is the root.
pub(super) type Located = Option<String>;

/// Locates the corpus whatever spelling (`../docs/adr`, an absolute path) reaches it.
/// Both sides are real paths, the dir up to its nearest existing ancestor: the dir is
/// gone once its last record is.
pub(super) fn locate(corpus: &Corpus, repo: &git::Repo) -> Result<Located, AdrError> {
    let absolute = std::path::absolute(&corpus.path).map_err(|source| AdrError::Resolve {
        path: corpus.path.clone(),
        source,
    })?;
    let mut head = paths::normalize(&absolute);
    let mut tail = Vec::new();
    while !head.exists() {
        let (Some(name), Some(parent)) = (head.file_name(), head.parent()) else {
            break;
        };
        tail.push(name.to_os_string());
        head = parent.to_path_buf();
    }
    let mut real = fs::canonicalize(&head).map_err(|source| AdrError::Resolve {
        path: head.clone(),
        source,
    })?;
    real.extend(tail.iter().rev());
    Ok(real.strip_prefix(repo.top()).ok().map(slashed))
}

/// One record's verdicts.
pub(super) struct Record {
    pub(super) words: usize,
    pub(super) oversized: bool,
    pub(super) invented: Vec<String>,
    pub(super) problem: Option<String>,
}

pub(super) fn read_record(
    corpus: &Corpus,
    guard: &Guard<'_>,
    name: &str,
    format: Option<&mut super::contract::Validation>,
) -> Result<Record, AdrError> {
    let path = corpus.path.join(name);
    let text = fs::read_to_string(&path).map_err(|source| AdrError::ReadRecord { path, source })?;
    let words = text.split_whitespace().count();
    let shown = corpus.shown(name);
    let visible;
    let headings = if let Some(check) = format {
        visible = check.record(corpus, name, &text);
        &visible
    } else {
        &text
    };
    let record = Record {
        words,
        oversized: corpus.ceiling().is_some_and(|c| words > c as usize),
        invented: odd_sections(headings, &corpus.builtin.section_keywords),
        problem: status_problem(corpus, guard, (&shown, name), &text, headings)?,
    };
    tracing::trace!(record = %shown, words, oversized = record.oversized, status_problem = record.problem.is_some(), "record read");
    Ok(record)
}
