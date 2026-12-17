//! `paula arch <lang>`: the hexagonal dependency rule — the core never depends on
//! infrastructure, nor on an adapter.

use std::path::Path;

use clap::Subcommand;

use crate::report::Report;

pub mod rust;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Resolve each declared core package with `cargo tree` and walk its dependencies.
    Rust,
}

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Rust => rust::PREFIX,
        }
    }
}

pub fn run(root: &Path, command: &Command) -> Report {
    match command {
        Command::Rust => rust::run(root),
    }
}
