//! Path arithmetic on the text: link targets and corpus dirs may not exist, so only
//! [`is_dir`] asks the filesystem.

use std::io;
use std::path::{Component, Path, PathBuf};

/// The directory holding `file`; empty for a bare name.
pub fn parent(file: &Path) -> &Path {
    file.parent().unwrap_or(Path::new(""))
}

/// Lexical normalization (`.` dropped, `a/..` folded), like Node's `path.normalize`.
/// A relative path keeps the `..` that climb above its start; an absolute one stops at
/// the root, like `path.resolve`.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                None | Some(Component::ParentDir | Component::CurDir) => out.push(".."),
            },
            Component::Normal(_) | Component::RootDir | Component::Prefix(_) => {
                out.push(component);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;

/// Whether `path` is a directory. A path that cannot be looked up is an error: read as
/// absent, it would let a check report clean on what it could not see.
pub fn is_dir(path: &Path) -> io::Result<bool> {
    match std::fs::metadata(path) {
        Ok(meta) => Ok(meta.is_dir()),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(false)
        }
        Err(e) => Err(e),
    }
}
