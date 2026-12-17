//! Every command ends with one verdict line, prefixed by its name, when both streams
//! share a terminal: the stream holding the verdict (stdout when clean, stderr
//! otherwise) is written last, so a summary that says "warning(s) above" follows them.
//! A command that stops before a verdict prints one error, its first line prefixed;
//! a detail block (a TOML excerpt, the declaration to add) may follow it.

use std::path::{Path, PathBuf};
use std::process::Command;

const RECORD: &str = "# ADR-0001: One\n\n- **Status**: Proposed\n- **Date**: 2026-01-01\n\n## Context\n\nx\n\n## Decision\n\nx\n\n## Consequences\n\nx\n";

fn fixture(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("paula-it-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("docs/adr")).unwrap();
    root
}

/// stdout and stderr merged as a terminal shows them, and the exit code.
fn merged(root: &Path, args: &[&str]) -> (String, Option<i32>) {
    let out = Command::new("sh")
        .args(["-c", "\"$0\" --root \"$@\" 2>&1"])
        .arg(env!("CARGO_BIN_EXE_paula"))
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.code(),
    )
}

#[test]
fn warnings_precede_the_summary_that_points_above_them() {
    let root = fixture("stream-order");
    let record = RECORD.replace(
        "\nx\n\n## Decision",
        &format!("\n{}\n\n## Decision", "word ".repeat(700)),
    );
    std::fs::write(root.join("docs/adr/0001-one.md"), record).unwrap();
    let (merged, _) = merged(&root, &["adr", "check"]);
    let warning = merged.find("warning").expect(&merged);
    let summary = merged.find("advisory warning(s) above").expect(&merged);
    assert!(warning < summary, "{merged}");
}

#[test]
fn every_outcome_ends_with_the_command_verdict() {
    let root = fixture("verdict-last");
    std::fs::write(root.join("docs/adr/0001-one.md"), RECORD).unwrap();
    let bad = root.join("bad");
    std::fs::create_dir_all(bad.join("docs/adr")).unwrap();
    std::fs::write(
        bad.join("docs/adr/0001-one.md"),
        RECORD.replace("Proposed", "Approved"),
    )
    .unwrap();
    std::fs::create_dir_all(bad.join("docs/prd")).unwrap();
    std::fs::write(bad.join("docs/PRD.md"), "# PRD\n").unwrap();
    std::fs::write(bad.join("docs/prd/u.md"), "# u\n").unwrap();
    let missing = root.join("missing");
    let typo = root.join("typo");
    std::fs::create_dir_all(&typo).unwrap();
    std::fs::write(typo.join("paula.toml"), "version = 1\n[adr]\ndirr = 1\n").unwrap();
    // (root, args, exit, prefix, stopped before a verdict)
    let cases: [(&Path, &[&str], i32, &str, bool); 9] = [
        (&root, &["adr", "check"], 0, "adr check: ", false),
        (&bad, &["adr", "check"], 1, "adr check: ", false),
        (&root, &["adr", "retired"], 0, "adr retired: ", false),
        (&root, &["docs", "check"], 0, "docs check: ", false),
        (&bad, &["docs", "check"], 1, "docs check: ", false),
        (&root, &["config", "check"], 0, "config check: ", false),
        (&typo, &["config", "check"], 1, "config check: ", true),
        (&root, &["arch", "rust"], 1, "arch rust: ", true),
        (&missing, &["config", "check"], 2, "config check: ", true),
    ];
    for (dir, args, code, prefix, stopped) in cases {
        let (out, exit) = merged(dir, args);
        assert_eq!(exit, Some(code), "{args:?}: {out}");
        let mut lines = out.lines().filter(|l| !l.is_empty());
        let verdict = if stopped {
            lines.next()
        } else {
            lines.next_back()
        };
        let verdict = verdict.unwrap_or_default();
        assert!(
            verdict.starts_with(prefix),
            "{args:?}: verdict {verdict:?} in:\n{out}"
        );
        if stopped {
            assert_eq!(out.matches(prefix).count(), 1, "{args:?}: {out}");
        }
    }
}
