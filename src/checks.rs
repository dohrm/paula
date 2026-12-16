//! One module per command. Each exposes its clap `Command` and
//! `run(root, &Command) -> Report`; adding a command is a module here, a variant in
//! the CLI's `Command` and one match arm in `main`.

use std::path::Path;

use crate::report::{Report, exit};

pub mod adr;
pub mod arch;
pub mod config;
pub mod docs;

/// `Some` when `--root` names no directory. Read as an empty repository, a missing
/// root would let a check report clean having checked nothing.
pub fn missing_root(root: &Path) -> Option<Report> {
    (!root.is_dir()).then(|| {
        Report::stopped(
            exit::CANNOT_ANSWER,
            format!(
                "{}: not a directory — pass the repository root with --root.",
                root.display()
            ),
        )
    })
}
