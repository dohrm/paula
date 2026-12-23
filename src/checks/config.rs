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

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Check => "config check",
        }
    }
}

pub fn run(root: &Path, command: &Command) -> Report {
    match command {
        Command::Check => check(root, command.name()),
    }
}

fn check(root: &Path, name: &str) -> Report {
    let mut report = Report::default();
    match config::load(root) {
        Ok(Some(c)) => report.say(&format!(
            "{name}: {}: valid, {} module(s).",
            config::FILE_NAME,
            c.modules.len()
        )),
        Ok(None) => {
            report.idle = Some(format!("no {}", config::FILE_NAME));
            report.say(&format!(
                "{name}: no {} — conventions apply.",
                config::FILE_NAME
            ));
        }
        Err(e) => return Report::stopped(e.exit_code(), format!("{name}: {e}")),
    }
    report
}
