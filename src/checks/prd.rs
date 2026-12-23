//! Product requirements. Structural checks are opt-in, like ADR formatting.
use super::docs::{self, DocsError};
use crate::config::{self, Docs, ProductDefaults};
use crate::report::Report;
use crate::support::write::WriteError;
use clap::{Subcommand, ValueEnum};
use std::path::Path;

mod create;
mod table;
mod validate;

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Shape {
    Index,
    Capability,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Describe the effective index and capability contract.
    Schema,
    /// Print a Markdown skeleton.
    Template {
        #[arg(value_enum, default_value = "index")]
        shape: Shape,
    },
    /// Create a PRD, or append one capability to a split PRD.
    New {
        #[arg(long)]
        capability: bool,
        title: String,
    },
    /// Check only the PRD and its capability documents.
    Check {
        /// Check required sections, statuses, ownership and numbering.
        #[arg(long)]
        format: bool,
        /// Promote budget warnings to failures.
        #[arg(long)]
        strict: bool,
    },
}

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Schema => "prd schema",
            Self::Template { .. } => "prd template",
            Self::New { .. } => "prd new",
            Self::Check { .. } => "prd check",
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error(transparent)]
    Config(#[from] config::ConfigError),
    #[error(transparent)]
    Read(#[from] DocsError),
    #[error(transparent)]
    Write(#[from] WriteError),
}

impl Error {
    fn code(&self) -> u8 {
        match self {
            Self::Config(e) => e.exit_code(),
            Self::Read(e) => e.exit_code(),
            Self::Write(e) => e.code(),
        }
    }
}

pub fn run(root: &Path, command: &Command) -> Report {
    execute(root, command)
        .unwrap_or_else(|e| Report::stopped(e.code(), format!("{}: {e}", command.name())))
}

fn execute(root: &Path, command: &Command) -> Result<Report, Error> {
    let docs = config::load(root)?.map(|c| c.docs).unwrap_or_default();
    let builtin = &config::builtin()?.docs;
    let spec = &builtin.product;
    match command {
        Command::Schema => Ok(schema(&docs, spec, docs::prd_budgets(&docs, builtin))),
        Command::Template { shape } => {
            let out = match shape {
                Shape::Index => index(spec, "<Product>"),
                Shape::Capability => unit(spec, "NN", "<Capability>", "NN"),
            };
            Ok(Report {
                out,
                ..Report::default()
            })
        }
        Command::New { title, capability } => create::new(root, &docs, spec, title, *capability),
        Command::Check { strict, format } => {
            let (problems, inline) = if *format {
                validate::check(root, &docs, spec)?
            } else {
                (vec![], 0)
            };
            Ok(docs::prd_report(root, &docs, *strict, problems, inline)?)
        }
    }
}

fn schema(docs: &Docs, spec: &ProductDefaults, b: docs::Budgets) -> Report {
    let mut r = Report::default();
    r.say(&format!("PRD v1 — {}/PRD.md", docs.dir.display()));
    r.say(&format!("Required H2s: {}", spec.index_sections.join(", ")));
    r.say(TABLE);
    r.say(&format!(
        "Status: {} (Shipped requires YYYY-MM-DD)",
        spec.statuses.join(" | ")
    ));
    r.say("Capabilities: ### NN — Name (inline) or prd/NN-slug.md with # NN — Name.");
    r.say("Provide an actor and purpose, then headings at H4 (inline) or H2 (file):");
    r.say(&spec.unit_sections.join(", "));
    r.say("Unique positive US-n IDs across all capabilities. List IDs or ranges (US-01–03).");
    let overrides = docs::overrides(docs)
        .into_iter()
        .filter(|o| !o.starts_with("plan."))
        .collect::<Vec<_>>();
    if !overrides.is_empty() {
        r.say(&format!(
            "Overridden in paula.toml: {}.",
            overrides.join(", ")
        ));
    }
    r.say(&format!(
        "prd schema: index-ceiling={}, unit-ceiling={}, split-lines={}, split-at={}.",
        b.index_ceiling, b.unit_ceiling, b.split_lines, b.split_at
    ));
    r
}

const TABLE: &str = "| # | Capability | Purpose | Status | Stories |\n|---|---|---|---|---|";
fn index(spec: &ProductDefaults, title: &str) -> String {
    let mut out = format!("# {title} — Product requirements\n");
    for heading in &spec.index_sections {
        out.push_str(&format!("\n## {heading}\n"));
        if heading == "Capabilities" {
            out.push_str(&format!("\n{TABLE}\n"));
        }
    }
    out
}

fn unit(spec: &ProductDefaults, id: &str, title: &str, story: &str) -> String {
    let mut out = format!("# {id} — {title}\n\n<!-- For whom, and to what end? -->\n");
    for heading in &spec.unit_sections {
        out.push_str(&format!("\n## {heading}\n"));
        if heading == "User Stories" {
            out.push_str(&format!(
                "\n- **US-{story}** — <!-- As a …, I want … so that … -->\n"
            ));
        }
    }
    out
}
