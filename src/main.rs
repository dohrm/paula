use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use paula::adr::{self, AdrError, Report};
use paula::config::{self, ConfigError};
use paula::exit;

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
    /// Architecture decision records: status lines, budget, dangling references.
    #[command(subcommand)]
    Adr(AdrCommand),
}

#[derive(Subcommand)]
enum ConfigCommand {
    /// Validate `paula.toml`; without the file, report that conventions apply.
    Check,
}

#[derive(Subcommand)]
enum AdrCommand {
    /// Fail on a status an agent cannot set; warn on budget and dangling references.
    Check {
        /// Fail on the warnings too.
        #[arg(long)]
        strict: bool,
    },
    /// List the records deleted from the corpus, or print one's last version.
    Retired {
        /// A record number: NNNN or ADR-NNNN.
        id: Option<String>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Config(ConfigCommand::Check) => config_check(&cli.root),
        Command::Adr(AdrCommand::Check { strict }) => print(adr::check(&cli.root, strict)),
        Command::Adr(AdrCommand::Retired { id }) => print(adr::retired(&cli.root, id.as_deref())),
    }
}

fn print(result: Result<Report, AdrError>) -> ExitCode {
    match result {
        Ok(report) => {
            print!("{}", report.out);
            eprint!("{}", report.err);
            ExitCode::from(report.exit)
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(exit::CANNOT_ANSWER)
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
