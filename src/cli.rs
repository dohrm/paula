//! The command line: `paula [--root <dir>] <command> <subcommand>`. Each command's own
//! arguments live with its check, in `paula::checks`.

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use paula::checks::{adr, all, arch, config, docs, explain, prd, rust};
use paula::rules::Rule;

/// Deterministic architecture checks: ADRs, living docs, hexagonal boundaries.
#[derive(Parser)]
#[command(version, about)]
pub struct Cli {
    /// Repository root, where `paula.toml` is looked up.
    #[arg(long, global = true, default_value = ".")]
    pub root: PathBuf,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Every check this repository gives something to verify, with one verdict.
    Check {
        /// Fail on the warnings too.
        #[arg(long)]
        strict: bool,
        /// One JSON document on stdout instead of the text.
        #[cfg(feature = "json")]
        #[arg(long)]
        json: bool,
    },
    /// Why a rule exists, an example and the fix; without a rule, the list of rules.
    Explain {
        #[arg(value_enum, hide_possible_values = true)]
        rule: Option<Rule>,
        /// One JSON document on stdout instead of the text.
        #[cfg(feature = "json")]
        #[arg(long)]
        json: bool,
    },
    /// The `paula.toml` declaration itself.
    #[command(subcommand)]
    Config(config::Command),
    /// Architecture decision records: status lines, budget, dangling references.
    #[command(subcommand)]
    Adr(adr::Command),
    /// Which way dependencies point: a hexagonal Rust core, a portal's module map.
    #[command(subcommand)]
    Arch(arch::Command),
    /// Rust source conventions clippy does not check: test layout, tracing, errors.
    #[command(subcommand)]
    Rust(rust::Command),
    /// The living documents: PRD, PLAN, experience contracts.
    #[command(subcommand)]
    Docs(docs::Command),
    /// Product requirements and capability documents.
    #[command(subcommand)]
    Prd(prd::Command),
}

impl Command {
    /// The name every line of the command's verdict starts with.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Check { .. } => all::NAME,
            Self::Explain { .. } => explain::NAME,
            Self::Config(c) => c.name(),
            Self::Adr(c) => c.name(),
            Self::Arch(c) => c.name(),
            Self::Rust(c) => c.name(),
            Self::Docs(c) => c.name(),
            Self::Prd(c) => c.name(),
        }
    }
}
