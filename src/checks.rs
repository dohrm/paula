//! One module per command. Each exposes its clap `Command` and
//! `run(root, &Command) -> Report`; adding a command is a module here, a variant in
//! the CLI's `Command` and one match arm in `main`.

use std::path::Path;

use crate::report::{Report, exit};

pub mod adr;
pub mod all;
pub mod arch;
pub mod config;
pub mod docs;
pub mod explain;
pub mod prd;
pub mod rust;

/// `Some` when no check can answer: the built-in defaults do not parse (a broken
/// build), or `--root` names no directory — read as an empty repository, a missing
/// root would let a check report clean having checked nothing.
/// `name` prefixes the message, as it prefixes every command's verdict.
pub fn preflight(root: &Path, name: &str) -> Option<Report> {
    if let Err(e) = crate::config::builtin() {
        return Some(Report::stopped(exit::CANNOT_ANSWER, format!("{name}: {e}")));
    }
    (!root.is_dir()).then(|| {
        Report::stopped(
            exit::CANNOT_ANSWER,
            format!(
                "{name}: {}: not a directory — pass the repository root with --root.",
                root.display()
            ),
        )
    })
}
