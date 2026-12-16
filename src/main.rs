use std::path::Path;
use std::process::ExitCode;

use clap::Parser;
use paula::checks::{self, adr, arch, config, docs};
use paula::report::Report;

mod cli;

use cli::{Cli, Command};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let report = checks::preflight(&cli.root).unwrap_or_else(|| dispatch(&cli.root, &cli.command));
    // Warnings first: a verdict that points at "warning(s) above" must follow them.
    eprint!("{}", report.err);
    print!("{}", report.out);
    ExitCode::from(report.exit)
}

fn dispatch(root: &Path, command: &Command) -> Report {
    match command {
        Command::Config(c) => config::run(root, c),
        Command::Adr(c) => adr::run(root, c),
        Command::Arch(c) => arch::run(root, c),
        Command::Docs(c) => docs::run(root, c),
    }
}
