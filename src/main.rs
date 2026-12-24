use std::path::Path;
use std::process::ExitCode;

use clap::Parser;
use paula::checks::{self, adr, all, arch, config, docs, explain, prd};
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
    report.emit();
    ExitCode::from(report.exit)
}

fn dispatch(root: &Path, command: &Command) -> Report {
    match command {
        Command::Check { strict } => all::run(root, *strict),
        Command::Explain { rule } => explain::run(*rule),
        Command::Config(c) => config::run(root, c),
        Command::Adr(c) => adr::run(root, c),
        Command::Arch(c) => arch::run(root, c),
        Command::Docs(c) => docs::run(root, c),
        Command::Prd(c) => prd::run(root, c),
    }
}
