//! `git` as a subprocess. Two regimes, as in the oracle: a read that must run fails
//! loudly ([`read`]), a probe whose failure is itself the answer stays quiet ([`probe`]).

use std::path::Path;

use super::process;

/// A git read that could not run or did not answer.
#[derive(Debug, thiserror::Error)]
#[error("{what} failed (git {subcommand}): {why}")]
pub struct GitError {
    what: &'static str,
    subcommand: String,
    why: String,
}

/// git's stdout, or an error naming what could not be read and why. `ok` lists the
/// exit codes that are answers (`git grep` exits 1 on "no match").
pub fn read(cwd: &Path, args: &[&str], ok: &[i32], what: &'static str) -> Result<String, GitError> {
    let failed = |why: String| GitError {
        what,
        subcommand: subcommand(args),
        why,
    };
    let out = process::run("git", args, cwd, &[]).map_err(|e| failed(e.to_string()))?;
    match out.status.code() {
        Some(code) if ok.contains(&code) => Ok(out.stdout_lossy()),
        Some(_) | None => Err(failed(out.failure())),
    }
}

/// git's stdout when it exits 0; `None` on any failure, which the caller reads as "no".
pub fn probe(cwd: &Path, args: &[&str]) -> Option<String> {
    let out = process::run("git", args, cwd, &[]).ok()?;
    out.status.success().then(|| out.stdout_lossy())
}

/// True outside a git repository, where nothing is tracked. Only git's own "not a
/// repository" counts: dubious ownership or a broken `.git` is a read that cannot run.
/// A missing git binary is not "outside a repository" either.
pub fn outside_repository(cwd: &Path, what: &'static str) -> Result<bool, GitError> {
    let failed = |why: String| GitError {
        what,
        subcommand: "rev-parse".to_owned(),
        why,
    };
    // The message below is matched.
    let env = [("LC_ALL", "C"), ("LANGUAGE", "")];
    let out = process::run("git", &["rev-parse", "--git-dir"], cwd, &env)
        .map_err(|e| failed(e.to_string()))?;
    if out.status.success() {
        return Ok(false);
    }
    if out
        .stderr_lossy()
        .to_lowercase()
        .contains("not a git repository (or any")
    {
        return Ok(true);
    }
    Err(failed(out.failure()))
}

/// The first argument that is neither an option nor a `-c` value: what a reader
/// recognises (`grep`, `ls-files`).
fn subcommand(args: &[&str]) -> String {
    args.iter()
        .find(|a| !a.starts_with('-') && !a.contains('='))
        .map_or_else(String::new, |a| (*a).to_owned())
}
