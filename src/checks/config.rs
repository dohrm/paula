//! `paula config check`: the `paula.toml` declaration itself.

use std::path::Path;

use clap::Subcommand;

use crate::config;
use crate::report::Report;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Validate `paula.toml`; without the file, report that conventions apply.
    Check,
}

pub fn run(root: &Path, command: &Command) -> Report {
    match command {
        Command::Check => check(root),
    }
}

fn check(root: &Path) -> Report {
    let mut report = Report::default();
    match config::load(root) {
        Ok(Some(c)) => report.say(&format!(
            "{}: valid, {} module(s)",
            config::FILE_NAME,
            c.modules.len()
        )),
        Ok(None) => report.say(&format!("no {}: conventions apply", config::FILE_NAME)),
        Err(e) => return Report::stopped(e.exit_code(), e),
    }
    report
}
