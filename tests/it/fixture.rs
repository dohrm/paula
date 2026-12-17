//! Temporary Git repositories shared by ADR tests and demos.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A throwaway directory, removed on drop.
pub(super) struct Fixture {
    pub(super) dir: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// What a run printed, both streams together, and how it exited.
pub(super) struct Run {
    pub(super) code: Option<i32>,
    pub(super) out: String,
    pub(super) stdout: String,
    pub(super) stderr: String,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("paula-fixture-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    pub(super) fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    pub(super) fn write(&self, rel: &str, body: &str) {
        let path = self.path(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    /// git with an identity and none of this machine's config, hooks or signing.
    pub(super) fn git(&self, args: &[&str]) {
        let out = self.git_output(args);
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }

    pub(super) fn git_output(&self, args: &[&str]) -> std::process::Output {
        hermetic(Command::new("git"), &self.dir)
            .args(["-c", "init.defaultBranch=main", "-c", "user.name=t"])
            .args([
                "-c",
                "user.email=t@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(&self.dir)
            .output()
            .unwrap()
    }

    pub(super) fn commit_base(&self) {
        self.git(&["init", "-q"]);
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "base"]);
    }

    /// git's trimmed stdout, under the same hermetic setup as [`Self::git`].
    pub(super) fn git_stdout(&self, args: &[&str]) -> String {
        let out = hermetic(Command::new("git"), &self.dir)
            .args(args)
            .current_dir(&self.dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    pub(super) fn retire(&self, file: &str, message: &str) {
        self.git(&["rm", "-q", file]);
        self.git(&["commit", "-q", "-m", message]);
    }

    pub(super) fn paula(&self, args: &[&str]) -> Run {
        self.paula_in(&self.dir, args, None)
    }

    /// Runs paula from `cwd`, with `path_dir` first on PATH when given.
    pub(super) fn paula_in(&self, cwd: &Path, args: &[&str], path_dir: Option<&Path>) -> Run {
        let mut cmd = hermetic(Command::new(env!("CARGO_BIN_EXE_paula")), &self.dir);
        if let Some(dir) = path_dir {
            let path = std::env::var("PATH").unwrap_or_default();
            cmd.env("PATH", format!("{}:{path}", dir.display()));
        }
        let out = cmd
            .env("CARGO_NET_OFFLINE", "true")
            .args(args)
            .current_dir(cwd)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        Run {
            code: out.status.code(),
            out: format!("{stdout}{stderr}"),
            stdout,
            stderr,
        }
    }
}

/// No enclosing repository, no GIT_DIR from the caller, no global or system config.
fn hermetic(mut cmd: Command, dir: &Path) -> Command {
    cmd.env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE");
    cmd
}
