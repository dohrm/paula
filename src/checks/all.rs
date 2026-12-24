//! `paula check`: every check the repository gives something to verify, one verdict.
//!
//! What has nothing to verify is named in the verdict, never counted as a pass, and a
//! run that verified nothing cannot answer.

use std::path::Path;

use crate::config::{self, Config, Lang, Module};
use crate::report::{Report, exit};

use super::{adr, arch, config as declaration, docs, prd, rust as source};

pub const NAME: &str = "check";

/// ADR and PRD formats are always checked here; `strict` fails on warnings too.
pub fn run(root: &Path, strict: bool) -> Report {
    let config = match config::load(root) {
        Ok(config) => config.unwrap_or_default(),
        Err(e) => return Report::stopped(e.exit_code(), format!("{NAME}: {e}")),
    };
    merge(reports(root, &config, strict))
}

/// Each check's report, under its command name. A check says itself that it had nothing
/// to verify; guessing it here would skip what only the check can see.
fn reports(root: &Path, config: &Config, strict: bool) -> Vec<(&'static str, Report)> {
    let declaration = declaration::Command::Check;
    let adr = adr::Command::Check {
        strict,
        format: true,
    };
    let docs = docs::Command::Check { strict };
    let prd = prd::Command::Check {
        strict,
        format: true,
    };
    let (rust, typescript) = (arch::Command::Rust, arch::Command::TypeScript);
    let sources = source::Command::Check;
    vec![
        (declaration.name(), declaration::run(root, &declaration)),
        (adr.name(), adr::run(root, &adr)),
        (docs.name(), docs::run(root, &docs)),
        // Asked for by name, these fail when their subject is missing.
        (
            prd.name(),
            absent_prd(root, &config.docs.dir).map_or_else(|| prd::run(root, &prd), idle),
        ),
        (
            rust.name(),
            none(
                config,
                |m| m.hexagonal.is_some(),
                "no Rust module declares a core",
            )
            .map_or_else(|| arch::run(root, &rust), idle),
        ),
        (
            typescript.name(),
            none(
                config,
                arch::typescript::declares,
                "no TypeScript module declares a layout",
            )
            .map_or_else(|| arch::run(root, &typescript), idle),
        ),
        (
            sources.name(),
            none(config, |m| m.lang == Lang::Rust, "no Rust module")
                .map_or_else(|| source::run(root, &sources), idle),
        ),
    ]
}

fn idle(why: String) -> Report {
    Report {
        idle: Some(why),
        ..Report::default()
    }
}

/// `Some` when neither the index nor the unit directory exists. One that cannot be
/// looked up is not absent: the check runs and says so.
fn absent_prd(root: &Path, docs: &Path) -> Option<String> {
    let absent = |name: &str| matches!(root.join(docs).join(name).try_exists(), Ok(false));
    (absent("PRD.md") && absent("prd")).then(|| format!("no {}/PRD.md", docs.display()))
}

/// `why` when no module gives the check something to verify.
fn none(config: &Config, declares: impl Fn(&Module) -> bool, why: &str) -> Option<String> {
    (!config.modules.iter().any(declares)).then(|| why.to_owned())
}

/// The reports one after the other, then the verdict on all of them.
fn merge(reports: Vec<(&'static str, Report)>) -> Report {
    let mut merged = Report::default();
    let (mut passed, mut failed, mut silent, mut idle) = (0_usize, vec![], vec![], vec![]);
    for (name, report) in &reports {
        let name = *name;
        merged.out.push_str(&report.out);
        merged.err.push_str(&report.err);
        match (report.exit, &report.idle) {
            (exit::CLEAN, Some(why)) => idle.push(format!("{name} ({why})")),
            (exit::CLEAN, None) => passed += 1,
            (exit::VIOLATION, _) => failed.push(name),
            (_, _) => silent.push(name),
        }
    }
    let mut parts = vec![format!("{passed} passed")];
    for (label, names) in [
        ("failed", failed.join(", ")),
        ("could not answer", silent.join(", ")),
        ("nothing to verify", idle.join(", ")),
    ] {
        if !names.is_empty() {
            parts.push(format!("{label}: {names}"));
        }
    }
    let verdict = format!("{NAME}: {}.", parts.join("; "));
    // Unanswered wins over failed: fixing the violations alone would not make it clean.
    merged.exit = if !silent.is_empty() || (passed == 0 && failed.is_empty()) {
        exit::CANNOT_ANSWER
    } else if !failed.is_empty() {
        exit::VIOLATION
    } else {
        exit::CLEAN
    };
    if merged.exit == exit::CLEAN {
        merged.say(&verdict);
    } else {
        merged.warn(&verdict);
    }
    merged.checks = reports;
    merged
}
