use super::fixture::Fixture;
use std::fs;

const FILE: &str = "docs/adr/0001-choice.md";
const VALID: &str = "# ADR-0001: Choice

- **Status**: Proposed — pending review
- **Date**: 2024-02-29

## Context
One constraint.

## Decision
Choose the local option.

## Consequences
Maintain it.

## Alternatives considered
- Vendor service costs more.
";

fn validate(repo: &Fixture, code: i32, needle: &str) {
    let out = repo.paula(&["adr", "check", "--strict", "--format"]);
    assert_eq!(out.code, Some(code), "{}", out.out);
    assert!(out.out.contains(needle), "expected {needle} in {}", out.out);
}

#[test]
fn format_is_opt_in_and_checks_each_field() {
    let r = Fixture::new();
    r.write(FILE, "- **Status**: Proposed\n");
    r.commit_base();
    assert_eq!(r.paula(&["adr", "check", "--strict"]).code, Some(0));
    validate(&r, 1, "missing section 'Decision'");
    for (from, to, reason) in [
        ("0001", "0002", "expected one"),
        ("2024", "2023", "calendar Date"),
        ("## Context", "## Other", "unexpected section"),
        ("## Context", "## Decision", "expected Context"),
        (
            "## Decision",
            "## Decision drivers",
            "missing section 'Decision'",
        ),
        (
            "Maintain it.",
            "<!-- TODO -->",
            "empty section 'Consequences'",
        ),
        (
            "## Decision",
            "- **Status**: Proposed\n## Decision",
            "one Status",
        ),
        (
            "## Decision",
            "- **Date**: 2020-12-01\n## Decision",
            "calendar Date",
        ),
    ] {
        r.write(FILE, &VALID.replace(from, to));
        validate(&r, 1, reason);
    }
    for section in [
        "Context",
        "Decision",
        "Consequences",
        "Alternatives considered",
    ] {
        r.write(FILE, &VALID.replace(&format!("## {section}"), ""));
        validate(&r, 1, &format!("missing section '{section}'"));
    }
}

#[test]
fn crlf_qualifiers_optional_and_fenced_headings() {
    let r = Fixture::new();
    let body = format!(
        "{VALID}\n## Implemented\n### Evidence\nThe test passes.\n```md\n## Example\n```\n"
    );
    r.write(FILE, &body.replace('\n', "\r\n"));
    validate(&r, 0, "in order");
    r.write("docs/adr/0001-second.md", VALID);
    validate(&r, 1, "duplicate ADR number");
    assert_eq!(r.paula(&["adr", "new", "Next"]).code, Some(1));
}

#[test]
fn exports_are_read_only_and_respect_root() {
    let r = Fixture::new();
    r.write(
        "sub/paula.toml",
        "version=1\n[adr]\ndir='decisions'\nunit-ceiling='none'\n",
    );
    let schema = r.paula(&["--root", "sub", "adr", "schema"]);
    assert!(schema.stdout.contains("decisions/NNNN"));
    assert!(schema.stdout.contains("word ceiling none"));
    let template = r.paula(&["adr", "template", "--root", "sub"]);
    assert!(template.stdout.starts_with("# ADR-NNNN: <title>"));
    assert!(template.stdout.ends_with("## Alternatives considered\n"));
    assert!(template.stderr.is_empty());
    assert!(!r.path("sub/decisions").exists());
    r.write("paula.toml", "version=1\nunknown=true");
    let bad = r.paula(&["adr", "template"]);
    assert_eq!(bad.code, Some(1));
    assert!(bad.stdout.is_empty());
    assert!(bad.stderr.starts_with("adr template:"));
}

#[test]
fn generated_record_uses_custom_dir_and_preserves_index() {
    let r = Fixture::new();
    r.write("paula.toml", "version=1\n[adr]\ndir='design/decisions'");
    r.commit_base();
    let created = r.paula(&["adr", "new", "Use PostgreSQL!"]);
    assert_eq!(created.code, Some(0), "{}", created.out);
    let path = "design/decisions/0001-use-postgresql.md";
    let text = fs::read_to_string(r.path(path)).unwrap();
    assert!(text.starts_with("# ADR-0001: Use PostgreSQL!\n\n- **Status**: Proposed\n"));
    assert!(
        r.git_stdout(&["diff", "--cached", "--name-only"])
            .is_empty()
    );
    assert_eq!(r.paula(&["adr", "check"]).code, Some(0));
    validate(&r, 1, "empty section");
    r.write(
        path,
        &text
            .lines()
            .map(|l| {
                if l.starts_with("## ") {
                    format!("{l}\nProse.")
                } else {
                    l.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
    );
    validate(&r, 0, "in order");
}

#[test]
fn numbers_survive_merge_deletions_index_and_worktree_changes() {
    let r = Fixture::new();
    r.write("readme", "base");
    r.commit_base();
    r.git(&["checkout", "-qb", "side"]);
    r.write("docs/adr/0042-side.md", "side");
    r.git(&["add", "."]);
    r.git(&["commit", "-qm", "add side record"]);
    r.git(&["checkout", "-q", "main"]);
    r.git(&[
        "merge",
        "--no-ff",
        "-s",
        "ours",
        "side",
        "-m",
        "drop side record",
    ]);
    let created = r.paula(&["adr", "new", "Next"]);
    assert!(created.stdout.contains("0043-next.md"), "{}", created.out);
    r.write("docs/adr/0050-index.md", "index");
    r.git(&["add", "."]);
    fs::remove_file(r.path("docs/adr/0050-index.md")).unwrap();
    assert!(
        r.paula(&["adr", "new", "After"])
            .stdout
            .contains("0051-after.md")
    );
    r.write("docs/adr/9999-end.md", "x");
    assert_eq!(r.paula(&["adr", "new", "Overflow"]).code, Some(1));
}

#[test]
fn retired_numbers_and_shallow_history() {
    let r = Fixture::new();
    r.write(FILE, VALID);
    r.commit_base();
    r.retire(FILE, " retire ");
    assert!(
        r.paula(&["adr", "new", "Next"])
            .stdout
            .contains("0002-next.md")
    );
    r.write(
        ".git/shallow",
        &format!("{}\n", r.git_stdout(&["rev-parse", "HEAD"])),
    );
    let out = r.paula(&["adr", "new", "No"]);
    assert_eq!(out.code, Some(2), "{}", out.out);
    assert!(out.stderr.contains("shallow"));
    assert!(!r.path("docs/adr/0003-no.md").exists());
}

#[test]
fn refuses_escapes_collisions_and_invalid_titles() {
    use std::os::unix::fs::symlink;
    let r = Fixture::new();
    for title in ["", "..", "two\nlines"] {
        assert_eq!(r.paula(&["adr", "new", title]).code, Some(1));
    }
    assert!(!r.path("docs").exists());
    let other = Fixture::new();
    symlink(&other.dir, r.path("docs")).unwrap();
    assert_eq!(r.paula(&["adr", "new", "Escape"]).code, Some(1));
    assert!(!other.path("adr").exists());
    r.write("paula.toml", "version=1\n[adr]\ndir='../outside'");
    assert_eq!(r.paula(&["adr", "new", "Escape"]).code, Some(1));
    let local = Fixture::new();
    local.write("docs/adr/safe.txt", "original");
    symlink("safe.txt", local.path(FILE)).unwrap();
    assert_eq!(local.paula(&["adr", "new", "Choice"]).code, Some(1));
    assert_eq!(fs::read_to_string(local.path(FILE)).unwrap(), "original");
}

#[test]
fn cooperating_creators_allocate_unique_numbers() {
    let r = Fixture::new();
    std::thread::scope(|s| {
        for title in ["First", "Second"] {
            let repo = &r;
            s.spawn(move || {
                let out = repo.paula(&["adr", "new", title]);
                assert_eq!(out.code, Some(0), "{}", out.out);
            });
        }
    });
    let mut names: Vec<_> = fs::read_dir(r.path("docs/adr"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names.len(), 2);
    assert!(names[0].starts_with("0001-") && names[1].starts_with("0002-"));
}

#[test]
fn fenced_metadata_cannot_mask_an_uncommitted_status_change() {
    let r = Fixture::new();
    r.write(FILE, VALID);
    r.commit_base();
    r.write(
        FILE,
        &format!(
            "```md\n- **Status**: Proposed\n```\n{}",
            VALID.replace("Proposed", "Accepted")
        ),
    );
    validate(&r, 1, "without a commit");
}

#[test]
fn a_title_takes_a_colon_or_a_long_dash() {
    let r = Fixture::new();
    r.write(FILE, VALID);
    r.commit_base();
    for (separator, code) in [(": ", 0), (" — ", 0), (" - ", 1), (" ", 1), (" —", 1)] {
        let from = "# ADR-0001: ";
        assert!(VALID.starts_with(from));
        r.write(
            FILE,
            &VALID.replace(from, &format!("# ADR-0001{separator}")),
        );
        validate(
            &r,
            code,
            if code == 0 {
                "in order"
            } else {
                "expected one"
            },
        );
    }
}
