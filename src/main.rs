use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use paula::adr::{self, AdrError, Report};
use paula::config;
use paula::{arch, docs, exit};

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
    /// The hexagonal dependency rule: the core reaches no infrastructure, no adapter.
    #[command(subcommand)]
    Arch(ArchCommand),
    /// The living documents: PRD, PLAN, experience contracts.
    #[command(subcommand)]
    Docs(DocsCommand),
}

#[derive(Subcommand)]
enum ArchCommand {
    /// Resolve each declared core package with `cargo tree` and walk its dependencies.
    Rust,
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
        Command::Adr(AdrCommand::Check { strict }) => adr_report(adr::check(&cli.root, strict)),
        Command::Adr(AdrCommand::Retired { id }) => {
            adr_report(adr::retired(&cli.root, id.as_deref()))
        }
        Command::Arch(ArchCommand::Rust) => arch_rust(&cli.root),
        Command::Docs(DocsCommand::Check { strict }) => {
            let report = docs::check(&cli.root, strict);
            eprint!("{}", report.stderr);
            print!("{}", report.stdout);
            ExitCode::from(report.code)
        }
    }
}

fn adr_report(result: Result<Report, AdrError>) -> ExitCode {
    match result {
        Ok(report) => {
            print!("{}", report.out);
            eprint!("{}", report.err);
            ExitCode::from(report.exit)
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(e.exit_code())
        }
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
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(e.exit_code())
        }
    }
}
