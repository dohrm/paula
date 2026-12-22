//! Draft publication on Linux and macOS. Pin each directory by descriptor,
//! including during cleanup. Never follow a symlink supplied by a repository.
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Component, Path};

use rustix::fs::{AtFlags, Mode, OFlags, linkat, mkdirat, openat, renameat, unlinkat};
use rustix::io::Errno;

use super::document::slug;
use crate::report::exit;

#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    #[error("supply a single-line title containing letters or digits")]
    Title,
    #[error("{0}: choose a relative directory below --root without '..', .git or symlinks")]
    Directory(String),
    #[error("{0}: already exists, choose another name or inspect the existing file")]
    Exists(String),
    #[error("{path}: cannot {action}: {source}")]
    Io {
        path: String,
        action: &'static str,
        source: io::Error,
    },
    #[error("{0}: changed during generation, inspect the index and retry")]
    Changed(String),
    #[error("{0}: repair the document before adding a capability: {1}")]
    Invalid(String, String),
    #[error("{0}: no document numbers left")]
    Exhausted(String),
}

impl WriteError {
    pub fn code(&self) -> u8 {
        match self {
            Self::Io { .. } => exit::CANNOT_ANSWER,
            Self::Title
            | Self::Directory(_)
            | Self::Exists(_)
            | Self::Changed(_)
            | Self::Invalid(..)
            | Self::Exhausted(_) => exit::VIOLATION,
        }
    }
}

fn failure(path: &Path, action: &'static str, source: impl Into<io::Error>) -> WriteError {
    WriteError::Io {
        path: path.display().to_string(),
        action,
        source: source.into(),
    }
}

pub(crate) fn title(input: &str) -> Result<&str, WriteError> {
    if input.chars().any(char::is_control) || slug(input).is_empty() || input.contains("<!--") {
        return Err(WriteError::Title);
    }
    Ok(input.trim())
}

pub(crate) struct Directory {
    file: File,
    path: std::path::PathBuf,
}

impl Directory {
    /// Cooperating creators lock the same directory inode, without a lock file.
    pub fn lock(root: &Path, dir: &Path, create: bool) -> Result<Self, WriteError> {
        if dir
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(WriteError::Directory(dir.display().to_string()));
        }
        let mut current = Self {
            file: File::open(root).map_err(|e| failure(root, "open root", e))?,
            path: root.into(),
        };
        for part in dir.components() {
            if let Component::Normal(name) = part {
                if name.eq_ignore_ascii_case(".git") {
                    return Err(WriteError::Directory(dir.display().to_string()));
                }
                current = current.child(Path::new(name), create)?;
            }
        }
        current
            .file
            .lock()
            .map_err(|e| failure(&current.path, "lock directory", e))?;
        Ok(current)
    }

    pub fn child(&self, name: &Path, create: bool) -> Result<Self, WriteError> {
        let path = self.path.join(name);
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let open = || openat(&self.file, name, flags, Mode::empty());
        let mut result = open();
        if create && matches!(result, Err(Errno::NOENT)) {
            match mkdirat(&self.file, name, Mode::from_raw_mode(0o777)) {
                Ok(()) | Err(Errno::EXIST) => result = open(),
                Err(e) => return Err(failure(&path, "create directory", e)),
            }
        }
        match result {
            Ok(fd) => Ok(Self {
                file: fd.into(),
                path,
            }),
            Err(Errno::LOOP | Errno::NOTDIR) => {
                Err(WriteError::Directory(path.display().to_string()))
            }
            Err(e) => Err(failure(&path, "open directory", e)),
        }
    }

    pub fn read(&self, name: &str) -> Result<(File, String), WriteError> {
        let path = self.path.join(name);
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let mut file = File::from(
            openat(&self.file, name, flags, Mode::empty())
                .map_err(|e| failure(&path, "open regular file without following symlinks", e))?,
        );
        if !file
            .metadata()
            .map_err(|e| failure(&path, "inspect", e))?
            .is_file()
        {
            return Err(WriteError::Invalid(
                path.display().to_string(),
                "expected a regular file".into(),
            ));
        }
        let mut text = String::new();
        file.read_to_string(&mut text)
            .map_err(|e| failure(&path, "read", e))?;
        Ok((file, text))
    }

    fn stage(&self, text: &str) -> Result<Staged<'_>, WriteError> {
        let name = format!(".paula-{}.tmp", std::process::id());
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let file = File::from(
            openat(&self.file, name.as_str(), flags, Mode::from_raw_mode(0o600))
                .map_err(|e| failure(&self.path.join(&name), "create temporary file", e))?,
        );
        let mut temp = Staged {
            dir: self,
            name,
            file,
        };
        temp.file
            .write_all(text.as_bytes())
            .map_err(|e| failure(&self.path, "write draft", e))?;
        Ok(temp)
    }

    pub fn create(&self, name: &str, text: &str) -> Result<File, WriteError> {
        let staged = self.stage(text)?;
        let fd = staged
            .file
            .try_clone()
            .map_err(|e| failure(&self.path, "duplicate file handle", e))?;
        let path = self.path.join(name);
        linkat(
            &self.file,
            staged.name.as_str(),
            &self.file,
            name,
            AtFlags::empty(),
        )
        .map_err(|e| {
            if e == Errno::EXIST {
                WriteError::Exists(path.display().to_string())
            } else {
                failure(&path, "publish draft", e)
            }
        })?;
        tracing::debug!(path=%path.display(),"published draft");
        Ok(fd)
    }

    pub fn replace_index(&self, original: &File, old: &str, new: &str) -> Result<(), WriteError> {
        let path = self.path.join("PRD.md");
        let mut temp = self.stage(new)?;
        let meta = original
            .metadata()
            .map_err(|e| failure(&path, "inspect permissions", e))?;
        temp.file
            .set_permissions(meta.permissions())
            .map_err(|e| failure(&path, "preserve permissions", e))?;
        let (current, text) = self.read("PRD.md")?;
        if text != old || !same_file(original, &current) {
            return Err(WriteError::Changed(path.display().to_string()));
        }
        renameat(&self.file, temp.name.as_str(), &self.file, "PRD.md")
            .map_err(|e| failure(&path, "publish index", e))?;
        temp.name.clear();
        Ok(())
    }

    pub fn rollback(&self, name: &str, created: &File, contents: &str) {
        if let Ok((file, text)) = self.read(name)
            && same_file(created, &file)
            && text == contents
        {
            let _ = unlinkat(&self.file, name, AtFlags::empty());
        }
    }
}

fn same_file(a: &File, b: &File) -> bool {
    use std::os::unix::fs::MetadataExt;
    matches!((a.metadata(),b.metadata()),(Ok(x),Ok(y)) if (x.dev(),x.ino())==(y.dev(),y.ino()))
}

struct Staged<'a> {
    dir: &'a Directory,
    name: String,
    file: File,
}

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        if !self.name.is_empty() {
            let _ = unlinkat(&self.dir.file, self.name.as_str(), AtFlags::empty());
        }
    }
}

#[cfg(test)]
mod tests;
