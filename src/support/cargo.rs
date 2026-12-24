//! What checks ask cargo: a command's text output, and the members of a workspace.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::paths::normalize;
use super::process;

#[derive(Debug, thiserror::Error)]
#[error("`cargo {command}` failed in {}:\n{detail}", .dir.display())]
pub struct CargoError {
    dir: PathBuf,
    command: String,
    detail: String,
}

/// Where cargo runs: the module path under the root, the root itself for `.`, so a
/// message names `a`, not `a/.`.
pub fn module_dir(root: &Path, path: &Path) -> PathBuf {
    let path = normalize(path);
    if path.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        root.join(path)
    }
}

/// The output of a cargo command that succeeded.
pub fn run(dir: &Path, args: &[String]) -> Result<String, CargoError> {
    let failed = |detail: String| CargoError {
        dir: dir.to_path_buf(),
        command: args.first().cloned().unwrap_or_default(),
        detail,
    };
    let out = process::run("cargo", args, dir).map_err(|e| failed(e.to_string()))?;
    if !out.status.success() {
        return Err(failed(String::from_utf8_lossy(&out.stderr).into_owned()));
    }
    String::from_utf8(out.stdout).map_err(|e| failed(format!("output is not UTF-8: {e}")))
}

/// Workspace members by package name, to their manifest path.
pub fn members(dir: &Path) -> Result<BTreeMap<String, PathBuf>, CargoError> {
    let args = [
        "tree",
        "--workspace",
        "--depth",
        "0",
        "--prefix",
        "none",
        "--color",
        "never",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .chain(["--format".to_owned(), "{p}".to_owned()])
    .collect::<Vec<_>>();
    let text = run(dir, &args)?;
    Ok(text.lines().filter_map(parse_member).collect())
}

/// `name v0.1.0 (/abs/dir)` → (`name`, `/abs/dir/Cargo.toml`).
fn parse_member(line: &str) -> Option<(String, PathBuf)> {
    let line = line.trim_end();
    let line = line.strip_suffix(" (proc-macro)").unwrap_or(line);
    let (name, rest) = line.split_once(" v")?;
    let (_, dir) = rest.split_once(" (")?;
    let dir = dir.strip_suffix(')')?;
    Some((name.to_owned(), Path::new(dir).join("Cargo.toml")))
}

#[cfg(test)]
mod tests;
