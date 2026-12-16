//! The one way paula runs another program: captured output, never a shell.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus};

/// A program that ran to its end (or was killed): its status and both streams.
pub struct Finished {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Finished {
    /// stdout as text, invalid UTF-8 replaced.
    pub fn stdout_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// stderr as text, trimmed, invalid UTF-8 replaced.
    pub fn stderr_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stderr).trim().to_owned()
    }

    /// Why it failed: its stderr, or its status when it said nothing — a killed
    /// program writes no stderr, its status names the signal.
    pub fn failure(&self) -> String {
        let stderr = self.stderr_lossy();
        if stderr.is_empty() {
            self.status.to_string()
        } else {
            stderr
        }
    }
}

/// Runs `program` in `cwd` with `env` added to the inherited environment. `Err` only
/// when it could not start (not installed, `cwd` unreadable).
pub fn run<S: AsRef<OsStr>>(
    program: &str,
    args: &[S],
    cwd: &Path,
    env: &[(&str, &str)],
) -> io::Result<Finished> {
    let out = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .envs(env.iter().copied())
        .output()?;
    Ok(Finished {
        status: out.status,
        stdout: out.stdout,
        stderr: out.stderr,
    })
}
