//! git, read in process with gix (gitoxide): no `git` binary, no output to parse.
//! "Not a repository" and "no commit yet" are answers ([`Discovered`], [`Head`]);
//! everything else that fails is a [`GitError`], so a check that cannot read
//! history never reads as clean. Each error names the git command it stands for.

use std::collections::HashMap;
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
    #[error("{what} failed (git show): cannot read {path}, the version {commit} deleted: {why}")]
    Deleted {
        what: &'static str,
        path: String,
        commit: String,
        why: String,
    },
    #[error("{what} failed (git log): {why}")]
    Log { what: &'static str, why: String },
    #[error(
        "{what} failed (git rev-parse): detected dubious ownership in repository at '{path}'\n  \
         To trust it, run: git config --global --add safe.directory {path}"
    )]
    Untrusted { what: &'static str, path: String },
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

const OBJECT_CACHE_BYTES: usize = 4 * 1024 * 1024;

/// Discovers the repository holding `cwd`, honouring `GIT_DIR`, `GIT_CEILING_DIRECTORIES`
/// and the filesystem boundary as git does. Only "found nothing" is
/// [`Discovered::NotARepository`]: a broken `.git` is an error.
///
/// A repository someone else owns, and no `safe.directory` covers, is refused as git
/// refuses it ("dubious ownership"). gix would open it at reduced trust, ignoring the
/// repository's own config, `core.worktree` included: the check could read the wrong
/// tree and call it clean.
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
            tracing::debug!(what, cwd = %cwd.display(), "no repository at or above");
            return match broken_dot_git(cwd, fs_boundary(&e)) {
                Some(dot_git) => Err(failed(format!(
                    "{}: not a git repository",
                    dot_git.display()
                ))),
                None => Ok(Discovered::NotARepository),
            };
        }
        Err(e) => return Err(failed(e.to_string())),
    };
    let mut repo: gix::Repository = repo.into();
    // gix's final trust: ownership of the git dir and work tree, then `safe.directory`.
    let shown = repo.workdir().unwrap_or(repo.git_dir());
    tracing::debug!(what, git_dir = %repo.git_dir().display(), trust = ?repo.git_dir_trust(), "repository found");
    require_full_trust(repo.git_dir_trust(), shown, what)?;
    // The history walk reads the same trees again and again.
    repo.object_cache_size_if_unset(OBJECT_CACHE_BYTES);
    let workdir = repo
        .workdir()
        .ok_or_else(|| failed("a bare repository has no work tree".to_owned()))?;
    let top =
        fs::canonicalize(workdir).map_err(|e| failed(format!("{}: {e}", workdir.display())))?;
    Ok(Discovered::Found(Box::new(Repo { repo, top })))
}

/// git's rule: only a repository it fully trusts is read.
fn require_full_trust(
    trust: gix::sec::Trust,
    shown: &Path,
    what: &'static str,
) -> Result<(), GitError> {
    match trust {
        gix::sec::Trust::Full => Ok(()),
        gix::sec::Trust::Reduced => Err(GitError::Untrusted {
            what,
            path: shown.display().to_string(),
        }),
    }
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

/// Where discovery stopped at a filesystem boundary: the first directory on another
/// device, which neither gix nor git probes. gix applies `GIT_DISCOVERY_ACROSS_FILESYSTEM`
/// before it gets there, so its verdict is the one to reuse.
fn fs_boundary(e: &gix::Error) -> Option<&Path> {
    // The enum is `#[non_exhaustive]`: only this variant carries a boundary.
    let upwards::Error::NoGitRepositoryWithinFs { limit, .. } =
        e.downcast_any_ref::<upwards::Error>()?
    else {
        return None;
    };
    Some(limit)
}

/// A `.git` between `start` and the ceiling or the filesystem boundary that discovery
/// skipped: gix searches on past one that does not open, where git stops and fails.
/// Such a directory is not "outside a repository", it is a repository that cannot be read.
fn broken_dot_git(start: &Path, fs_boundary: Option<&Path>) -> Option<PathBuf> {
    let start = fs::canonicalize(start).ok()?;
    let boundary = fs_boundary.map(|b| fs::canonicalize(b).unwrap_or_else(|_| b.to_owned()));
    let ceilings: Vec<PathBuf> = env::var_os("GIT_CEILING_DIRECTORIES")
        .map(|v| {
            env::split_paths(&v)
                .filter_map(|p| fs::canonicalize(p).ok())
                .collect()
        })
        .unwrap_or_default();
    start
        .ancestors()
        .take_while(|dir| !ceilings.iter().any(|c| c == dir) && boundary.as_deref() != Some(dir))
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
            tracing::debug!(what, "HEAD unborn: no commit yet");
            return Ok(Head::Unborn);
        }
        let id = head.into_peeled_id().map_err(failed)?.detach();
        tracing::debug!(what, head = %id, "HEAD born");
        Ok(Head::Born(id))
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
        tracing::debug!(
            what,
            entries = index.entries().len(),
            paths = out.len(),
            "index read"
        );
        Ok(out)
    }

    /// `true` when the index tracks `path` (repo-root-relative), as
    /// `git ls-files --error-unmatch` answers it: an entry at any stage, so a conflicted
    /// path with no "ours" version (deleted by us) is tracked. No index yet: nothing is.
    pub fn is_tracked(&self, path: &str, what: &'static str) -> Result<bool, GitError> {
        let index = self.repo.index_or_empty().map_err(|e| GitError::Index {
            what,
            why: e.to_string(),
        })?;
        Ok(index.entry_index_by_path(path.as_bytes().as_bstr()).is_ok())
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
        let entry = tree.lookup_entry_by_path(path).map_err(failed)?;
        tracing::trace!(what, path, found = entry.is_some(), "read at HEAD");
        let Some(entry) = entry else {
            return Ok(None);
        };
        if !entry.mode().is_blob() {
            return Ok(None);
        }
        Ok(Some(entry.object().map_err(failed)?.detach().data))
    }

    /// The version of a file a commit deleted, as `git show <commit>^:<file>` prints it.
    pub fn deleted_text(
        &self,
        deleted: &Deletion,
        what: &'static str,
    ) -> Result<Vec<u8>, GitError> {
        self.repo
            .find_object(deleted.blob)
            .map(|o| o.detach().data)
            .map_err(|e| GitError::Deleted {
                what,
                path: deleted.file.clone(),
                commit: deleted.commit.clone(),
                why: e.to_string(),
            })
    }

    /// Files deleted from `dir` (repo-root-relative, its direct children), newest commit
    /// first, from `head`. Like `git log --no-renames --diff-filter=D`: a rename reads
    /// as a deletion, a merge shows none of its own. Every ancestor is walked, where
    /// `git log -- <dir>` would simplify history; a deletion on a branch a merge undid
    /// stays listed, and its file is back on disk, which callers check. As git prunes,
    /// a commit whose `dir` tree is its parent's is not read further.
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
        // A commit is looked up once as a child and once as a parent.
        let mut dir_trees = HashMap::new();
        let mut out = Vec::new();
        let (mut visited, mut pruned) = (0_usize, 0_usize);
        for info in walk {
            let info = info.map_err(failed)?;
            visited += 1;
            let parents: Vec<gix::ObjectId> = info.parent_ids().map(|p| p.detach()).collect();
            let [parent] = parents.as_slice() else {
                continue;
            };
            let after = self
                .dir_tree(info.id, dir, &mut dir_trees)
                .map_err(failed)?;
            let before = self
                .dir_tree(*parent, dir, &mut dir_trees)
                .map_err(failed)?;
            if before == after {
                pruned += 1;
                continue;
            }
            let after = self.files_of(after).map_err(failed)?;
            for (name, blob) in self.files_of(before).map_err(failed)? {
                if !after.iter().any(|(n, _)| *n == name) {
                    let commit = info.object().map_err(failed)?;
                    out.push(deletion(&commit, dir, &name, blob).map_err(failed)?);
                }
            }
        }
        let found = out.len();
        tracing::debug!(what, dir, visited, pruned, found, "history walked");
        Ok(out)
    }

    /// All file names ever present under this path at HEAD, including merge trees.
    /// Allocation cannot rely on deletions alone: a merge can drop a branch's file.
    #[tracing::instrument(level = "debug", skip_all)]
    pub(crate) fn historical_names(
        &self,
        head: gix::ObjectId,
        dir: &str,
        what: &'static str,
    ) -> Result<std::collections::BTreeSet<String>, GitError> {
        let failed = |e: gix::Error| GitError::Log {
            what,
            why: e.to_string(),
        };
        if self.repo.is_shallow().map_err(failed)? {
            return Err(GitError::Log {
                what,
                why: "shallow clone, fetch the full history before allocating an ADR".into(),
            });
        }
        let mut names = std::collections::BTreeSet::new();
        let mut seen = std::collections::HashSet::new();
        for commit in self.repo.rev_walk([head]).all().map_err(failed)? {
            let commit = commit.map_err(failed)?;
            let id = self.tree_id(commit.id, dir).map_err(failed)?;
            if let Some(id) = id
                && seen.insert(id)
            {
                names.extend(
                    self.files_of(Some(id))
                        .map_err(failed)?
                        .into_iter()
                        .map(|(name, _)| name),
                );
            }
        }
        tracing::debug!(
            trees = seen.len(),
            names = names.len(),
            "reserved historical names"
        );
        Ok(names)
    }

    /// The id of the tree at `dir` in `commit`; `None` when there is no such directory.
    fn dir_tree(
        &self,
        commit: gix::ObjectId,
        dir: &str,
        known: &mut HashMap<gix::ObjectId, Option<gix::ObjectId>>,
    ) -> Result<Option<gix::ObjectId>, gix::Error> {
        if let Some(id) = known.get(&commit) {
            return Ok(*id);
        }
        let id = self.tree_id(commit, dir)?;
        known.insert(commit, id);
        Ok(id)
    }

    fn tree_id(
        &self,
        commit: gix::ObjectId,
        dir: &str,
    ) -> Result<Option<gix::ObjectId>, gix::Error> {
        let tree = self.repo.find_commit(commit)?.tree()?;
        if dir.is_empty() {
            return Ok(Some(tree.id().detach()));
        }
        Ok(tree
            .lookup_entry_by_path(dir)?
            .filter(|entry| entry.mode().is_tree())
            .map(|entry| entry.object_id()))
    }

    /// The blobs directly in a tree, by name, in tree order.
    fn files_of(
        &self,
        tree: Option<gix::ObjectId>,
    ) -> Result<Vec<(String, gix::ObjectId)>, gix::Error> {
        let Some(tree) = tree else {
            return Ok(Vec::new());
        };
        let tree = self.repo.find_tree(tree)?;
        let decoded = tree.decode()?;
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
        date: short_date(commit.author()?.time()),
        subject: commit.message()?.summary().to_str_lossy().into_owned(),
        blob,
    })
}

/// `--date=short`; a date that does not parse is shown as unknown, the listing goes
/// on. (git prints 1970-01-01 for one past any date.)
fn short_date(time: Result<gix::date::Time, gix::Error>) -> String {
    time.map_or_else(
        |_| "unknown date".to_owned(),
        |t| t.format_or_unix(gix::date::time::format::SHORT),
    )
}

#[cfg(test)]
mod tests;
