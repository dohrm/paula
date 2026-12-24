use std::path::Path;
use std::process::ExitCode;

use clap::Parser;
use paula::checks::{self, adr, all, arch, config, docs, explain, prd, rust};
use paula::report::Report;

mod cli;

use cli::{Cli, Command};

fn main() -> ExitCode {
    paula::trace::init();
    let cli = Cli::parse();
    let name = cli.command.name();
    let report = paula::trace::run(name, &cli.root, || {
        checks::preflight(&cli.root, name).unwrap_or_else(|| dispatch(&cli.root, &cli.command))
    });
    #[cfg(feature = "json")]
    let report = as_json(&cli.command, report);
    report.emit();
    ExitCode::from(report.exit)
}

#[cfg(feature = "json")]
fn as_json(command: &Command, report: Report) -> Report {
    match command {
        Command::Check { json: true, .. } => paula::json::check(&report),
        // Without a root to answer from, the error stays as it is.
        Command::Explain { json: true, rule } if report.exit == paula::exit::CLEAN => {
            paula::json::explain(*rule)
        }
        Command::Check { .. }
        | Command::Explain { .. }
        | Command::Config(_)
        | Command::Adr(_)
        | Command::Arch(_)
        | Command::Rust(_)
        | Command::Docs(_)
        | Command::Prd(_) => report,
    }
}

fn dispatch(root: &Path, command: &Command) -> Report {
    match command {
        Command::Check { strict, .. } => all::run(root, *strict),
        Command::Explain { rule, .. } => explain::run(*rule),
        Command::Config(c) => config::run(root, c),
        Command::Adr(c) => adr::run(root, c),
        Command::Arch(c) => arch::run(root, c),
        Command::Rust(c) => rust::run(root, c),
        Command::Docs(c) => docs::run(root, c),
        Command::Prd(c) => prd::run(root, c),
    }
}
