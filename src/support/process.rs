//! The one way paula runs another program (cargo, dependency-cruiser): captured output, never a
//! shell.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::time::Instant;

/// A program that ran to its end (or was killed): its status and both streams.
pub struct Finished {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Runs `program` in `cwd`. `Err` only when it could not start (not installed, `cwd`
/// unreadable).
pub fn run<S: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    args: &[S],
    cwd: &Path,
) -> io::Result<Finished> {
    let args: Vec<&OsStr> = args.iter().map(AsRef::as_ref).collect();
    let program = program.as_ref();
    tracing::debug!(?program, ?args, cwd = %cwd.display(), "starting");
    let started = Instant::now();
    let out = Command::new(program)
        .args(&args)
        .current_dir(cwd)
        // The output is read, not shown: a CI that forces color would hide it in escapes.
        .env("NO_COLOR", "1")
        .env_remove("FORCE_COLOR")
        .output()?;
    tracing::debug!(
        ?program,
        status = %out.status,
        elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        "finished"
    );
    Ok(Finished {
        status: out.status,
        stdout: out.stdout,
        stderr: out.stderr,
    })
}
