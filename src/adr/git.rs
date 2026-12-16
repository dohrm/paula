//! `git` as a subprocess. Two regimes, as in the oracle: a read that must run fails
//! loudly ([`read`]), a probe whose failure is itself the answer stays quiet ([`probe`]).

use std::path::Path;
use std::process::Command;

use super::AdrError;

/// git's stdout, or an error naming what could not be read and why. `ok` lists the
/// exit codes that are answers (`git grep` exits 1 on "no match").
pub fn read(cwd: &Path, args: &[&str], ok: &[i32], what: &'static str) -> Result<String, AdrError> {
    let failed = |why: String| AdrError::Git {
        what,
        subcommand: subcommand(args),
        why,
    };
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|e| failed(e.to_string()))?;
    match out.status.code() {
        Some(code) if ok.contains(&code) => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        _ => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            // A killed git says nothing on stderr: the status names the signal.
            Err(failed(if stderr.is_empty() {
                out.status.to_string()
            } else {
                stderr
            }))
        }
    }
}

/// git's stdout when it exits 0; `None` on any failure, which the caller reads as "no".
pub fn probe(cwd: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// True outside a git repository, where nothing is tracked. Only git's own "not a
/// repository" counts: dubious ownership or a broken `.git` is a read that cannot run.
/// A missing git binary is not "outside a repository" either.
pub fn outside_repository(cwd: &Path, what: &'static str) -> Result<bool, AdrError> {
    let failed = |why: String| AdrError::Git {
        what,
        subcommand: "rev-parse".to_owned(),
        why,
    };
    let out = Command::new("git")
        .args(["rev-parse", "--git-dir"])
        .current_dir(cwd)
        // The message below is matched.
        .env("LC_ALL", "C")
        .env("LANGUAGE", "")
        .output()
        .map_err(|e| failed(e.to_string()))?;
    if out.status.success() {
        return Ok(false);
    }
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    if stderr
        .to_lowercase()
        .contains("not a git repository (or any")
    {
        return Ok(true);
    }
    Err(failed(if stderr.is_empty() {
        out.status.to_string()
    } else {
        stderr
    }))
}

/// The first argument that is neither an option nor a `-c` value: what a reader
/// recognises (`grep`, `ls-files`).
fn subcommand(args: &[&str]) -> String {
    args.iter()
        .find(|a| !a.starts_with('-') && !a.contains('='))
        .map_or_else(String::new, |a| (*a).to_owned())
}
