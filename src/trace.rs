//! Debug tracing for whoever runs paula: silent unless `PAULA_LOG` holds an
//! `EnvFilter` directive (`debug`, `paula::support::git=trace`), then written to
//! stderr only — stdout holds results and must read the same with or without it.
//! Nothing is sent anywhere and no file is written (ADR-0003: a local check makes no
//! network call and ties no consumer to a backend).
//!
//! `debug` records decisions (what was found, used, skipped, and why), `trace` the
//! per-file detail. Never a file's content, never the environment.

use std::path::Path;
use std::time::Instant;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::format::FmtSpan;

use crate::report::Report;

/// The variable holding the filter.
pub const ENV: &str = "PAULA_LOG";

/// Installs the stderr subscriber when `PAULA_LOG` is set and not blank. A filter that
/// does not parse is said once and leaves tracing off: a debugging aid never changes
/// a verdict or an exit code.
pub fn init() {
    let Some(value) = std::env::var_os(ENV) else {
        return;
    };
    let value = value.to_string_lossy();
    if value.trim().is_empty() {
        return;
    }
    let filter = match EnvFilter::builder().parse(value.as_ref()) {
        Ok(filter) => filter,
        Err(e) => {
            eprintln!("paula: {ENV}={value}: not a filter ({e}); tracing stays off.");
            return;
        }
    };
    let installed = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        // A span's close event carries its duration: one per check, per scan, per cargo call.
        .with_span_events(FmtSpan::CLOSE)
        .try_init();
    if let Err(e) = installed {
        eprintln!("paula: {ENV}: {e}; tracing stays off.");
    }
}

/// Runs one command inside the run-level span and records its outcome — the first
/// thing a bug report needs: which paula, which command, where, how long, which exit.
pub fn run(command: &str, root: &Path, check: impl FnOnce() -> Report) -> Report {
    let started = Instant::now();
    let span = tracing::info_span!("run", command).entered();
    let report = check();
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        command,
        root = %root.display(),
        exit = report.exit,
        elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        "run finished"
    );
    drop(span);
    report
}
