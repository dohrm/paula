use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use paula::config::{self, ConfigError};
use paula::{arch, exit};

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
    /// The hexagonal dependency rule: the core reaches no infrastructure, no adapter.
    #[command(subcommand)]
    Arch(ArchCommand),
}

#[derive(Subcommand)]
enum ArchCommand {
    /// Resolve each declared core package with `cargo tree` and walk its dependencies.
    Rust,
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
        Command::Arch(ArchCommand::Rust) => arch_rust(&cli.root),
    }
}

fn arch_rust(root: &Path) -> ExitCode {
    match arch::rust::check(root) {
        Ok(report) => {
            let (out, err) = report.render();
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(report.exit_code())
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(e.exit_code())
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
