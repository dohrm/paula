//! `paula check`: which checks run, what the verdict names, and its exit code.

use std::process::Command;

use crate::fixture::Fixture;

const RECORD: &str = "# ADR-0001: One\n\n- **Status**: Proposed\n- **Date**: 2026-01-01\n\n## Context\n\nx\n\n## Decision\n\nx\n\n## Consequences\n\nx\n\n## Alternatives considered\n\nx\n";

fn check(repo: &Fixture, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_paula"))
        .args(["check", "--root"])
        .arg(&repo.dir)
        .args(args)
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn last(text: &str) -> &str {
    text.lines().next_back().unwrap_or_default()
}

fn crate_with(repo: &Fixture, deps: &str) {
    repo.write(
        "paula.toml",
        "version = 1\n\n[[module]]\npath = \".\"\nlang = \"rust\"\n\n[module.hexagonal]\ncore = [\"app\"]\n",
    );
    let package = "version = \"0.1.0\"\nedition = \"2021\"\n";
    repo.write(
        "Cargo.toml",
        &format!("[package]\nname = \"app\"\n{package}\n[dependencies]\n{deps}"),
    );
    repo.write("src/lib.rs", "");
    repo.write(
        "vendor/sqlx/Cargo.toml",
        &format!("[package]\nname = \"sqlx\"\n{package}"),
    );
    repo.write("vendor/sqlx/src/lib.rs", "");
}

#[test]
fn a_clean_repository_passes_and_names_what_had_nothing_to_verify() {
    let repo = Fixture::new();
    repo.write("docs/adr/0001-one.md", RECORD);
    repo.git(&["init", "-q"]);
    let (code, out, err) = check(&repo, &[]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(
        last(&out),
        "check: 1 passed; nothing to verify: config check (no paula.toml), \
         docs check (no document in docs/), prd check (no docs/PRD.md), arch rust (no Rust module declares a core), \
         arch typescript (no TypeScript module declares a layout), \
         rust check (no Rust module)."
    );
}

#[test]
fn every_check_runs_and_the_failed_ones_are_named() {
    let repo = Fixture::new();
    crate_with(&repo, "sqlx = { path = \"vendor/sqlx\" }\n");
    repo.write(
        "docs/adr/0001-one.md",
        &RECORD.replace("## Context\n\nx\n\n", ""),
    );
    repo.write("docs/PRD.md", "# P\n");
    repo.git(&["init", "-q"]);
    let (code, out, err) = check(&repo, &[]);
    assert_eq!(code, Some(1), "{out}{err}");
    // An early failure does not hide a later one.
    assert!(err.contains("app reaches sqlx"), "{err}");
    assert_eq!(
        last(&err),
        "check: 3 passed; failed: adr check, prd check, arch rust; \
         nothing to verify: arch typescript (no TypeScript module declares a layout)."
    );
}

#[test]
fn strict_fails_on_a_warning() {
    let repo = Fixture::new();
    repo.write(
        "docs/adr/0001-one.md",
        &RECORD.replace(
            "## Context\n\nx",
            &format!("## Context\n\n{}", "word ".repeat(900)),
        ),
    );
    repo.git(&["init", "-q"]);
    assert_eq!(check(&repo, &[]).0, Some(0));
    let (code, _, err) = check(&repo, &["--strict"]);
    assert_eq!(code, Some(1), "{err}");
    assert!(last(&err).contains("failed: adr check"), "{err}");
}

#[test]
fn a_check_that_cannot_answer_outweighs_a_failed_one() {
    let repo = Fixture::new();
    crate_with(&repo, "sqlx = { path = \"vendor/absent\" }\n");
    repo.write("docs/PRD.md", "# P\n");
    let (code, _, err) = check(&repo, &[]);
    assert_eq!(code, Some(2), "{err}");
    assert_eq!(
        last(&err),
        "check: 2 passed; failed: prd check; could not answer: arch rust, rust check; \
         nothing to verify: adr check (no docs/adr/ directory), \
         arch typescript (no TypeScript module declares a layout)."
    );
}

#[test]
fn deleting_every_record_does_not_hide_the_references_left() {
    let repo = Fixture::new();
    repo.write("README.md", "See ADR-0099.\n");
    repo.git(&["init", "-q"]);
    repo.git(&["add", "-A"]);
    let (code, _, err) = check(&repo, &["--strict"]);
    assert_eq!(code, Some(1), "{err}");
    assert!(last(&err).contains("failed: adr check"), "{err}");
}

#[cfg(unix)]
#[test]
fn a_directory_it_may_not_read_is_not_an_absent_one() {
    use std::fs::{Permissions, set_permissions};
    use std::os::unix::fs::PermissionsExt;

    let repo = Fixture::new();
    repo.write(
        "paula.toml",
        "version = 1\n[adr]\ndir = \"private/adr\"\n[docs]\ndir = \"private/docs\"\n",
    );
    repo.write("private/adr/0001-one.md", RECORD);
    repo.write("private/docs/PRD.md", "# P\n");
    set_permissions(repo.path("private"), Permissions::from_mode(0o000)).unwrap();
    let (code, _, err) = check(&repo, &[]);
    set_permissions(repo.path("private"), Permissions::from_mode(0o755)).unwrap();
    assert_eq!(code, Some(2), "{err}");
    assert!(
        last(&err).contains("could not answer: adr check, docs check, prd check"),
        "{err}"
    );
}

#[test]
fn a_repository_with_nothing_to_verify_cannot_answer() {
    let empty = Fixture::new();
    std::fs::create_dir_all(empty.path("docs/adr")).unwrap();
    assert_eq!(check(&empty, &[]).0, Some(2));
    let (code, out, err) = check(&Fixture::new(), &[]);
    assert_eq!(code, Some(2), "{out}{err}");
    assert!(
        last(&err).starts_with("check: 0 passed; nothing to verify: "),
        "{err}"
    );
}

#[test]
fn a_broken_declaration_stops_everything_once() {
    let repo = Fixture::new();
    repo.write("paula.toml", "version = 1\n[adr]\ndirr = 1\n");
    repo.write("docs/adr/0001-one.md", RECORD);
    let (code, out, err) = check(&repo, &[]);
    assert_eq!(code, Some(1), "{err}");
    assert_eq!(err.matches("check: ").count(), 1, "{err}");
    assert!(err.starts_with("check: ") && out.is_empty(), "{out}{err}");
}
