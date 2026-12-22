use super::fixture::Fixture;
use std::fs;

const INDEX: &str = "# Reservations
## Problem
Double bookings.
## Solution
A shared calendar.
## Target User
Organizers.
## Capabilities

| # | Capability | Purpose | Status | Stories |
|---|---|---|---|---|
| [01](./prd/01-seats.md) | Seats | Players claim seats | Not started | US-01–02 |

## Success Criteria
No double bookings.
## Out of Scope
Payments.
## Additional Notes
Nothing to report.
";

const UNIT: &str = "# 01 — Seats
Players claim the available seats.
## User Stories
- **US-01** — Register.
- **US-02** — Withdraw.
## Behavior decisions
Offer a vacant seat to the queue.
## Out of scope for this capability
Payments.
";
const FILE: &str = "docs/prd/01-seats.md";

fn fixture() -> Fixture {
    let r = Fixture::new();
    r.write("docs/PRD.md", INDEX);
    r.write(FILE, UNIT);
    r
}

fn verify(r: &Fixture, code: i32, needle: &str) {
    let out = r.paula(&["prd", "check", "--format", "--strict"]);
    assert_eq!(out.code, Some(code), "{}", out.out);
    assert!(out.out.contains(needle), "expected {needle} in {}", out.out);
}

#[test]
fn split_prd_and_legacy_compatibility() {
    let r = fixture();
    verify(&r, 0, "prd check:");
    r.write(FILE, UNIT.split("## Out of scope").next().unwrap());
    assert_eq!(r.paula(&["docs", "check", "--strict"]).code, Some(0));
    verify(&r, 1, "missing section 'Out of scope for this capability'");
    r.write(FILE, UNIT);
    r.write("docs/plan/01-orphan.md", "x");
    assert_eq!(r.paula(&["docs", "check"]).code, Some(1));
    verify(&r, 0, "in order");
}

#[test]
fn invalid_index_and_story_ownership() {
    let r = fixture();
    for (from, to, why) in [
        ("Not started", "Shipped 2026-02-29", "invalid status"),
        ("Not started", "Done", "invalid status"),
        ("US-01–02", "US-01, US-1", "duplicate story ID"),
        ("US-01–02", "US-01–03", "story IDs differ"),
        ("01-seats", "02-seats", "number disagree"),
        ("01-seats", "01-gone", "does not exist"),
        ("## Solution", "## Strategy", "missing section 'Solution'"),
    ] {
        r.write("docs/PRD.md", &INDEX.replace(from, to));
        verify(&r, 1, why);
    }
    r.write(
        "docs/PRD.md",
        &INDEX.replace("Not started", "Shipped 2024-02-29"),
    );
    verify(&r, 0, "in order");
    r.write(FILE, &UNIT.replace("US-02", "US-1"));
    verify(&r, 1, "duplicate US-1");
    r.write(FILE, &UNIT.replace("Seats", "Other"));
    verify(&r, 1, "expected '# 01");
}

#[test]
fn inline_threshold_and_no_implicit_migration() {
    let r = Fixture::new();
    let unit = UNIT.replace("## ", "#### ").replacen("# 01", "### 01", 1);
    let row = "| 02 | Reserve | Players reserve | In progress | US-03, US-04 |";
    let second = unit
        .replace("01 — Seats", "02 — Reserve")
        .replace("US-01", "US-03")
        .replace("US-02", "US-04");
    let text = INDEX.replace("[01](./prd/01-seats.md)", "01").replace(
        "\n\n## Success",
        &format!("\n{row}\n\n{unit}\n{second}\n## Success"),
    );
    r.write("docs/PRD.md", &text);
    r.write("paula.toml", "version=1\n[docs.prd]\nsplit-at=2");
    verify(&r, 0, "in order");
    r.write("paula.toml", "version=1\n[docs.prd]\nsplit-at=1");
    verify(&r, 1, "2 capabilities");
    let warn = r.paula(&["prd", "check", "--format"]);
    assert_eq!(warn.code, Some(0));
    assert!(warn.stderr.contains("advisory"));
    assert_eq!(
        r.paula(&["prd", "new", "--capability", "Third"]).code,
        Some(1)
    );
    assert_eq!(fs::read_to_string(r.path("docs/PRD.md")).unwrap(), text);
    assert!(!r.path("docs/prd").exists());
    r.write("docs/PRD.md", &text.replace("US-03", "US-01"));
    verify(&r, 1, "duplicate US-1");
}

#[test]
fn schema_and_templates_use_effective_settings() {
    let r = Fixture::new();
    verify(&r, 1, "missing PRD");
    r.write("paula.toml","version=1\n[docs]\ndir='manual'\nindex-ceiling=1\n[docs.prd]\nunit-ceiling='none'\nindex-ceiling=800\n");
    let schema = r.paula(&["prd", "schema"]);
    assert!(schema.stdout.contains("manual/PRD.md"));
    assert!(
        schema
            .stdout
            .contains("index-ceiling=800, unit-ceiling=none")
    );
    let template = r.paula(&["prd", "template", "capability"]);
    assert!(template.stdout.starts_with("# NN — <Capability>"));
    assert!(
        template
            .stdout
            .ends_with("## Out of scope for this capability\n")
    );
    let index = r.paula(&["prd", "template"]);
    assert!(index.stdout.starts_with("# <Product>"));
    assert!(index.stderr.is_empty());
    assert!(!r.path("manual").exists());
    assert_eq!(r.paula(&["prd", "new", "Demo"]).code, Some(0));
    assert_eq!(r.paula(&["prd", "new", "Demo"]).code, Some(1));
    assert_eq!(
        fs::read_to_string(r.path("manual/PRD.md")).unwrap(),
        index.stdout.replace("<Product>", "Demo")
    );
    verify(&r, 1, "empty section");
}

#[test]
fn append_uses_maxima_and_preserves_line_endings() {
    let r = Fixture::new();
    let text = INDEX
        .replace("01", "08")
        .replace("–02", "–09")
        .replace('\n', "\r\n");
    r.write("docs/PRD.md", &text);
    r.write(
        "docs/prd/08-seats.md",
        &UNIT.replace("01", "08").replace("02", "09"),
    );
    let out = r.paula(&["prd", "new", "--capability", "Audit & review"]);
    assert_eq!(out.code, Some(0), "{}", out.out);
    let row = "| [09](./prd/09-audit-review.md) | Audit & review | | Not started | US-10 |\r\n";
    let actual = fs::read_to_string(r.path("docs/PRD.md")).unwrap();
    assert!(actual.contains(row), "{actual}");
    assert_eq!(actual.replace(row, ""), text);
    assert!(
        fs::read_to_string(r.path("docs/prd/09-audit-review.md"))
            .unwrap()
            .contains("**US-10**")
    );
}

#[test]
fn refused_updates_preserve_the_index() {
    let r = fixture();
    for text in [
        INDEX.replace("US-01–02", "US-05"),
        INDEX.replace("## Success", "## Capabilities\n## Success"),
        INDEX.replace("Purpose", "Unknown"),
    ] {
        r.write("docs/PRD.md", &text);
        let out = r.paula(&["prd", "new", "--capability", "More"]);
        assert_eq!(out.code, Some(1), "{}", out.out);
        assert_eq!(fs::read_to_string(r.path("docs/PRD.md")).unwrap(), text);
        assert!(!r.path("docs/prd/02-more.md").exists());
    }
    r.write("docs/PRD.md", INDEX);
    r.write("docs/prd/02-more.md", "Existing");
    let out = r.paula(&["prd", "new", "--capability", "More"]);
    assert!(out.stderr.contains("orphan"));
    assert_eq!(
        fs::read_to_string(r.path("docs/prd/02-more.md")).unwrap(),
        "Existing"
    );
    assert_eq!(fs::read_to_string(r.path("docs/PRD.md")).unwrap(), INDEX);
}

#[test]
fn simultaneous_appends_preserve_both_rows() {
    let r = fixture();
    std::thread::scope(|s| {
        for title in ["Audit", "Schedule"] {
            let repo = &r;
            s.spawn(move || {
                let out = repo.paula(&["prd", "new", "--capability", title]);
                assert_eq!(out.code, Some(0), "{}", out.out);
            });
        }
    });
    let text = fs::read_to_string(r.path("docs/PRD.md")).unwrap();
    for needle in ["Audit", "Schedule", "US-03", "US-04", "[02]", "[03]"] {
        assert!(text.contains(needle), "{text}");
    }
}

#[test]
fn symlinked_index_is_never_replaced() {
    let r = Fixture::new();
    r.write("docs/other.md", INDEX);
    std::os::unix::fs::symlink("other.md", r.path("docs/PRD.md")).unwrap();
    let out = r.paula(&["prd", "new", "--capability", "More"]);
    assert_ne!(out.code, Some(0));
    assert!(r.path("docs/PRD.md").is_symlink());
    assert!(!r.path("docs/prd").exists());
}

#[test]
fn failed_index_publication_removes_only_the_new_capability() {
    let r = fixture();
    // Reserve the staging path in the parent directory after the child has
    // started but before it acquires the directory lock.
    let lock = fs::File::open(r.path("docs")).unwrap();
    lock.lock().unwrap();
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_paula"))
        .current_dir(&r.dir)
        .args(["prd", "new", "--capability", "More"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let reserved = format!("docs/.paula-{}.tmp", child.id());
    r.write(&reserved, "reserved");
    lock.unlock().unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("create temporary file"));
    assert_eq!(fs::read_to_string(r.path(&reserved)).unwrap(), "reserved");
    assert_eq!(fs::read_to_string(r.path("docs/PRD.md")).unwrap(), INDEX);
    assert!(!r.path("docs/prd/02-more.md").exists());
}
