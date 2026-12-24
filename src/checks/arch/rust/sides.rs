//! No package declares both a web framework and a database driver, so a query cannot
//! sit in a request handler: it has to cross a port of the core.
//!
//! Only direct dependencies the package's own code can call count, so neither build nor
//! dev ones. A composition root reaches both sides through the
//! adapters it wires, and that is its job. The core is left out: it may declare neither.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::config::{Forbidden, Side};
use crate::support::cargo;

use super::{ArchError, package_name, parse_tree_line, rooted_at};

/// A package that declares crates of both sides.
#[derive(Debug, PartialEq, Eq)]
pub struct Merged {
    pub package: String,
    pub web: Vec<String>,
    pub database: Vec<String>,
}

#[tracing::instrument(level = "debug", skip_all)]
pub fn check(
    members: &BTreeMap<String, PathBuf>,
    core: &[String],
    builtin: &[Forbidden],
) -> Result<Vec<Merged>, ArchError> {
    let mut merged = Vec::new();
    for (name, manifest) in members.iter().filter(|(m, _)| !core.contains(m)) {
        // Run from the package itself: `-p <name>` is ambiguous when a dependency has
        // the same name, as a `postgres` adapter and the published crate do.
        let dir = manifest.parent().unwrap_or(manifest);
        let tree = cargo::run(dir, &args())?;
        rooted_at(dir, name, &tree)?;
        merged.extend(merge(name, &direct(&tree), builtin));
    }
    Ok(merged)
}

/// Every feature on: an optional driver is still one the package can call.
fn args() -> Vec<String> {
    [
        "tree",
        "-e",
        "normal",
        "--depth",
        "1",
        "--target",
        "all",
        "--all-features",
        "--prefix",
        "depth",
        "--format",
        "{p}|{f}",
        "--color",
        "never",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect()
}

fn direct(tree: &str) -> BTreeSet<&str> {
    tree.lines()
        .filter_map(parse_tree_line)
        .filter(|(depth, _)| *depth == 1)
        .map(|(_, node)| package_name(node))
        .collect()
}

fn merge(package: &str, direct: &BTreeSet<&str>, builtin: &[Forbidden]) -> Option<Merged> {
    let of = |side: Side| -> Vec<String> {
        builtin
            .iter()
            .filter(|f| f.side == Some(side) && direct.contains(f.krate.as_str()))
            .map(|f| f.krate.clone())
            .collect()
    };
    let (web, database) = (of(Side::Web), of(Side::Database));
    tracing::debug!(package, ?web, ?database, "sides read");
    (!web.is_empty() && !database.is_empty()).then(|| Merged {
        package: package.to_owned(),
        web,
        database,
    })
}
