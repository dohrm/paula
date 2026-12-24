//! paula — deterministic architecture checks for a repository.
//!
//! The binary only parses arguments; every behaviour lives here so `tests/it`
//! exercises the same code through the public API or the built binary.
//!
//! - `checks`: one module per command, each exposing its clap `Command` and `run`;
//! - `config`: `paula.toml`, shared by every check;
//! - `json`: `--json`, the adapter behind the feature of the same name;
//! - `report`: what a command prints and its exit code;
//! - `rules`: the rules a failure names, and their text for `paula explain`;
//! - `support`: Markdown, paths, git (read in process with gix) and the cargo subprocess;
//! - `trace`: debug tracing on stderr, off unless `PAULA_LOG` is set.

pub mod checks;
pub mod config;
#[cfg(feature = "json")]
pub mod json;
pub mod report;
pub mod rules;
pub mod support;
pub mod trace;

pub use report::exit;
