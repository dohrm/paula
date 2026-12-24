//! `paula arch <lang>`: dependencies point one way — a Rust core never reaches
//! infrastructure nor an adapter, a portal's features never reach each other.

use std::path::Path;

use clap::Subcommand;

use crate::report::Report;

pub mod rust;
pub mod typescript;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Resolve each declared core package with `cargo tree` and walk its dependencies.
    Rust,
    /// Check each declared portal's imports with its own dependency-cruiser.
    #[command(name = "typescript")]
    TypeScript,
}

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Rust => rust::PREFIX,
            Self::TypeScript => typescript::PREFIX,
        }
    }
}

pub fn run(root: &Path, command: &Command) -> Report {
    match command {
        Command::Rust => rust::run(root),
        Command::TypeScript => typescript::run(root),
    }
}
