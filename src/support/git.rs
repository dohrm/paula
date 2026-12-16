//! git, read in process with gix (gitoxide): no `git` binary, no output to parse.
//! "Not a repository" and "no commit yet" are answers ([`Discovered`], [`Head`]);
//! everything else that fails is a [`GitError`], so a check that cannot read
//! history never reads as clean. Each error names the git command it stands for.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use gix::bstr::ByteSlice;
use gix::discover::upwards;
use gix::revision::walk::Sorting;
use gix::traverse::commit::simple::CommitTimeOrder;

/// A git read that could not run. `what` names the caller's purpose
/// (`the reference scan`), the variant the git command it replaces.
#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("{what} failed (git rev-parse): {why}")]
    Open { what: &'static str, why: String },
    #[error("{what} failed (git rev-parse): cannot resolve HEAD: {why}")]
    Head { what: &'static str, why: String },
    #[error("{what} failed (git ls-files): cannot read the index: {why}")]
    Index { what: &'static str, why: String },
    #[error("{what} failed (git ls-files): {path}: a tracked path this platform cannot represent")]
    UnrepresentablePath { what: &'static str, path: String },
    #[error("{what} failed (git show): cannot read {path} at HEAD: {why}")]
    Show {
        what: &'static str,
        path: String,
        why: String,
    },
    #[error("{what} failed (git log): {why}")]
    Log { what: &'static str, why: String },
}

/// What discovery found from a directory.
pub enum Discovered {
    /// No repository at or above the directory: nothing is tracked, there is no history.
    NotARepository,
    Found(Box<Repo>),
}

/// Where `HEAD` stands.
pub enum Head {
    /// A repository with no commit yet.
    Unborn,
    Born(gix::ObjectId),
}

/// A path the index tracks, repo-root-relative with forward slashes.
pub struct Tracked {
    /// For messages and prefix matching: invalid UTF-8 shows as U+FFFD.
    pub path: String,
    /// For the filesystem: the exact bytes git stores, as a native path.
    pub native: PathBuf,
    /// A regular file (executable or not): not a symlink, nor a submodule.
    pub is_file: bool,
}

/// A file deleted from a directory by a commit, with that commit's identity.
pub struct Deletion {
    pub file: String,
    /// The abbreviated commit id, as `%h` prints it.
    pub commit: String,
    /// The author date, `YYYY-MM-DD`, as `--date=short` prints it.
    pub date: String,
    pub subject: String,
    /// The deleted version, in the parent commit.
    pub blob: gix::ObjectId,
}

/// An opened repository with a work tree.
pub struct Repo {
    repo: gix::Repository,
    top: PathBuf,
}

/// Discovers the repository holding `cwd`, honouring `GIT_DIR` and
/// `GIT_CEILING_DIRECTORIES` as git does. Only "found nothing" is
/// [`Discovered::NotARepository`]: a broken `.git` or an untrusted repository is an error.
pub fn open(cwd: &Path, what: &'static str) -> Result<Discovered, GitError> {
    let failed = |why: String| GitError::Open { what, why };
    let options = upwards::Options {
        // As git: a ceiling that does not contain the directory is ignored, not an error.
        match_ceiling_dir_or_error: false,
        ..Default::default()
    };
    let repo = match gix::ThreadSafeRepository::discover_with_environment_overrides_opts(
        cwd,
        options,
        |o, _| o,
    ) {
        Ok(repo) => repo,
        Err(e) if not_a_repository(&e) => {
            return match broken_dot_git(cwd) {
                Some(dot_git) => Err(failed(format!(
                    "{}: not a git repository",
                    dot_git.display()
                ))),
                None => Ok(Discovered::NotARepository),
            };
        }
        Err(e) => return Err(failed(e.to_string())),
    };
    let repo: gix::Repository = repo.into();
    let workdir = repo
        .workdir()
        .ok_or_else(|| failed("a bare repository has no work tree".to_owned()))?;
    let top =
        fs::canonicalize(workdir).map_err(|e| failed(format!("{}: {e}", workdir.display())))?;
    Ok(Discovered::Found(Box::new(Repo { repo, top })))
}

fn not_a_repository(e: &gix::Error) -> bool {
    e.downcast_any_ref::<upwards::Error>().is_some_and(|e| {
        matches!(
            e,
            upwards::Error::NoGitRepository { .. }
                | upwards::Error::NoGitRepositoryWithinCeiling { .. }
                | upwards::Error::NoGitRepositoryWithinFs { .. }
        )
    })
}

/// A `.git` between `start` and the ceiling that discovery skipped: gix searches on past
/// one that does not open, where git stops and fails. Such a directory is not "outside
/// a repository", it is a repository that cannot be read.
fn broken_dot_git(start: &Path) -> Option<PathBuf> {
    let start = fs::canonicalize(start).ok()?;
    let ceilings: Vec<PathBuf> = env::var_os("GIT_CEILING_DIRECTORIES")
        .map(|v| {
            env::split_paths(&v)
                .filter_map(|p| fs::canonicalize(p).ok())
                .collect()
        })
        .unwrap_or_default();
    start
        .ancestors()
        .take_while(|dir| !ceilings.iter().any(|c| c == dir))
        .map(|dir| dir.join(".git"))
        .find(|dot_git| dot_git.symlink_metadata().is_ok())
}

impl Repo {
    /// The work tree's root, a real path.
    pub fn top(&self) -> &Path {
        &self.top
    }

    pub fn head(&self, what: &'static str) -> Result<Head, GitError> {
        let failed = |e: gix::Error| GitError::Head {
            what,
            why: e.to_string(),
        };
        let head = self.repo.head().map_err(failed)?;
        if head.is_unborn() {
            return Ok(Head::Unborn);
        }
        Ok(Head::Born(head.into_peeled_id().map_err(failed)?.detach()))
    }

    /// `true` for a shallow clone, whose history is cut. A probe: an unreadable
    /// shallow file reads as "not shallow", as `git rev-parse` failing did.
    pub fn is_shallow(&self) -> bool {
        self.repo.is_shallow().unwrap_or(false)
    }

    /// Every path the index tracks, once, in index order. No index yet: none.
    pub fn tracked(&self, what: &'static str) -> Result<Vec<Tracked>, GitError> {
        let index = self.repo.index_or_empty().map_err(|e| GitError::Index {
            what,
            why: e.to_string(),
        })?;
        let mut out: Vec<Tracked> = Vec::with_capacity(index.entries().len());
        for entry in index.entries() {
            let raw = entry.path(&index);
            let path = raw.to_str_lossy().into_owned();
            // Never read through the lossy spelling: that file does not exist, and a
            // skipped read is a false clean.
            let native = gix::path::from_bstr(raw)
                .map_err(|_| GitError::UnrepresentablePath {
                    what,
                    path: path.clone(),
                })?
                .into_owned();
            // A conflicted path has one entry per stage.
            if out.last().is_some_and(|t| t.native == native) {
                continue;
            }
            let is_file = matches!(
                entry.mode,
                gix::index::entry::Mode::FILE | gix::index::entry::Mode::FILE_EXECUTABLE
            );
            out.push(Tracked {
                path,
                native,
                is_file,
            });
        }
        Ok(out)
    }

    /// `true` when the index tracks `path` (repo-root-relative), as
    /// `git ls-files --error-unmatch` answers it. No index yet: nothing is tracked.
    pub fn is_tracked(&self, path: &str, what: &'static str) -> Result<bool, GitError> {
        let index = self.repo.index_or_empty().map_err(|e| GitError::Index {
            what,
            why: e.to_string(),
        })?;
        Ok(index.entry_by_path(path.as_bytes().as_bstr()).is_some())
    }

    /// `path`'s content at `HEAD`; `None` when `HEAD` has no such file.
    pub fn at_head(&self, path: &str, what: &'static str) -> Result<Option<Vec<u8>>, GitError> {
        let failed = |e: gix::Error| GitError::Show {
            what,
            path: path.to_owned(),
            why: e.to_string(),
        };
        let tree = self
            .repo
            .head_commit()
            .and_then(|c| c.tree())
            .map_err(failed)?;
        let Some(entry) = tree.lookup_entry_by_path(path).map_err(failed)? else {
            return Ok(None);
        };
        if !entry.mode().is_blob() {
            return Ok(None);
        }
        Ok(Some(entry.object().map_err(failed)?.detach().data))
    }

    /// A blob's bytes, as `git show` prints them.
    pub fn blob(&self, id: gix::ObjectId, what: &'static str) -> Result<Vec<u8>, GitError> {
        self.repo
            .find_object(id)
            .map(|o| o.detach().data)
            .map_err(|e| GitError::Log {
                what,
                why: e.to_string(),
            })
    }

    /// Files deleted from `dir` (repo-root-relative, its direct children), newest commit
    /// first, from `head`. Like `git log --no-renames --diff-filter=D`: a rename reads
    /// as a deletion, a merge shows none of its own. Every ancestor is walked, where
    /// `git log -- <dir>` would simplify history; a deletion on a branch a merge undid
    /// stays listed, and its file is back on disk, which callers check.
    pub fn deletions(
        &self,
        head: gix::ObjectId,
        dir: &str,
        what: &'static str,
    ) -> Result<Vec<Deletion>, GitError> {
        let failed = |e: gix::Error| GitError::Log {
            what,
            why: e.to_string(),
        };
        let walk = self
            .repo
            .rev_walk([head])
            .sorting(Sorting::ByCommitTime(CommitTimeOrder::NewestFirst))
            .all()
            .map_err(failed)?;
        let mut out = Vec::new();
        for info in walk {
            let info = info.map_err(failed)?;
            let parents: Vec<gix::ObjectId> = info.parent_ids().map(|p| p.detach()).collect();
            let [parent] = parents.as_slice() else {
                continue;
            };
            let after = self.files_in(info.id, dir).map_err(failed)?;
            for (name, blob) in self.files_in(*parent, dir).map_err(failed)? {
                if !after.iter().any(|(n, _)| *n == name) {
                    let commit = info.object().map_err(failed)?;
                    out.push(deletion(&commit, dir, &name, blob).map_err(failed)?);
                }
            }
        }
        Ok(out)
    }

    /// The blobs directly in `dir` at `commit`, by name, in tree order.
    fn files_in(
        &self,
        commit: gix::ObjectId,
        dir: &str,
    ) -> Result<Vec<(String, gix::ObjectId)>, gix::Error> {
        let tree = self.repo.find_commit(commit)?.tree()?;
        let Some(entry) = tree.lookup_entry_by_path(dir)? else {
            return Ok(Vec::new());
        };
        if !entry.mode().is_tree() {
            return Ok(Vec::new());
        }
        let subtree = entry.object()?.into_tree();
        let decoded = subtree.decode()?;
        Ok(decoded
            .entries
            .iter()
            .filter(|e| e.mode.is_blob())
            .map(|e| (e.filename.to_str_lossy().into_owned(), e.oid.to_owned()))
            .collect())
    }
}

fn deletion(
    commit: &gix::Commit<'_>,
    dir: &str,
    name: &str,
    blob: gix::ObjectId,
) -> Result<Deletion, gix::Error> {
    Ok(Deletion {
        file: format!("{dir}/{name}"),
        commit: commit.id().shorten_or_id().to_string(),
        date: commit
            .author()?
            .time()?
            .format_or_unix(gix::date::time::format::SHORT),
        subject: commit.message()?.summary().to_str_lossy().into_owned(),
        blob,
    })
}
