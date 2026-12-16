//! Path arithmetic on the text: link targets and corpus dirs may not exist, so the
//! filesystem is never asked.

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
