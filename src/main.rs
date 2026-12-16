use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use paula::config::{self, ConfigError};
use paula::{docs, exit};

/// Deterministic architecture checks: ADRs, living docs, hexagonal boundaries.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Repository root, where `paula.toml` is looked up.
    #[arg(long, global = true, default_value = ".")]
    root: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// The `paula.toml` declaration itself.
    #[command(subcommand)]
    Config(ConfigCommand),
    /// The living documents: PRD, PLAN, experience contracts.
    #[command(subcommand)]
    Docs(DocsCommand),
}

#[derive(Subcommand)]
enum DocsCommand {
    /// Indexes and units agree, contracts are well-formed; budgets warn.
    Check {
        /// Promote budget warnings to failures.
        #[arg(long)]
        strict: bool,
    },
}

#[derive(Subcommand)]
enum ConfigCommand {
    /// Validate `paula.toml`; without the file, report that conventions apply.
    Check,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Config(ConfigCommand::Check) => config_check(&cli.root),
        Command::Docs(DocsCommand::Check { strict }) => {
            let report = docs::check(&cli.root, strict);
            eprint!("{}", report.stderr);
            print!("{}", report.stdout);
            ExitCode::from(report.code)
        }
    }
}

fn config_check(root: &Path) -> ExitCode {
    match config::load(root) {
        Ok(Some(c)) => {
            println!(
                "{}: valid, {} module(s)",
                config::FILE_NAME,
                c.modules.len()
            );
            ExitCode::from(exit::CLEAN)
        }
        Ok(None) => {
            println!("no {}: conventions apply", config::FILE_NAME);
            ExitCode::from(exit::CLEAN)
        }
        Err(e @ ConfigError::Read { .. }) => {
            eprintln!("{e}");
            ExitCode::from(exit::CANNOT_ANSWER)
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(exit::VIOLATION)
        }
    }
}
