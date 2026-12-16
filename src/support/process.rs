//! The one way paula runs another program (today: cargo): captured output, never a
//! shell.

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

/// Runs `program` in `cwd`. `Err` only when it could not start (not installed, `cwd`
/// unreadable).
pub fn run<S: AsRef<OsStr>>(program: &str, args: &[S], cwd: &Path) -> io::Result<Finished> {
    let out = Command::new(program).args(args).current_dir(cwd).output()?;
    Ok(Finished {
        status: out.status,
        stdout: out.stdout,
        stderr: out.stderr,
    })
}
