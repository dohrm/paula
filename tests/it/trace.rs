//! `PAULA_LOG`: debug tracing on stderr, never on stdout, and nothing without it.

use std::path::PathBuf;
use std::process::{Command, Output};

const RECORD: &str = "# ADR-0001: One\n\n- **Status**: Proposed\n- **Date**: 2026-01-01\n\n## Context\n\nx\n\n## Decision\n\nx\n\n## Consequences\n\nx\n";

fn fixture(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("paula-it-trace-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("docs/adr")).unwrap();
    std::fs::write(root.join("docs/adr/0001-one.md"), RECORD).unwrap();
    root
}

/// `paula adr check` on the fixture, `PAULA_LOG` set to `log` or removed.
fn adr_check(root: &PathBuf, log: Option<&str>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_paula"));
    cmd.env_remove("PAULA_LOG");
    if let Some(filter) = log {
        cmd.env("PAULA_LOG", filter);
    }
    cmd.arg("--root").arg(root).args(["adr", "check"]);
    cmd.output().unwrap()
}

#[test]
fn a_debug_filter_traces_the_run_on_stderr_and_leaves_stdout_alone() {
    let root = fixture("debug");
    let plain = adr_check(&root, None);
    let traced = adr_check(&root, Some("debug"));
    assert_eq!(traced.status.code(), plain.status.code());
    assert_eq!(traced.stdout, plain.stdout);
    let stderr = String::from_utf8_lossy(&traced.stderr);
    assert!(stderr.contains("run finished"), "{stderr}");
    assert!(stderr.contains("command=\"adr check\""), "{stderr}");
    assert!(stderr.contains("version=\""), "{stderr}");
    assert!(stderr.contains("exit=0"), "{stderr}");
    assert!(stderr.contains("records listed"), "{stderr}");
}

#[test]
fn without_a_filter_nothing_is_traced() {
    let root = fixture("off");
    for log in [None, Some(""), Some("  ")] {
        let out = adr_check(&root, log);
        assert_eq!(out.status.code(), Some(0), "{log:?}");
        assert!(
            out.stderr.is_empty(),
            "{log:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn a_filter_that_does_not_parse_is_said_once_and_changes_no_verdict() {
    let root = fixture("invalid");
    let plain = adr_check(&root, None);
    let out = adr_check(&root, Some("=["));
    assert_eq!(out.status.code(), plain.status.code());
    assert_eq!(out.stdout, plain.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.contains("PAULA_LOG"), "{stderr}");
}
