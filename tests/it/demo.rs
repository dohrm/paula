//! Play the checked-in projects against the real CLI, including Git and Cargo.
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use super::fixture::Fixture;

fn copy_project(source: &Path, dest: &Path) {
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "target" || name == "node_modules" || name == ".git" {
            continue;
        }
        let to = dest.join(name);
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            fs::create_dir(&to).unwrap();
            copy_project(&entry.path(), &to);
        } else if kind.is_file() {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

fn project(name: &str) -> Fixture {
    println!("\n== {name} ==");
    let repo = Fixture::new();
    copy_project(&Path::new("demo").join(name), &repo.dir);
    repo.commit_base();
    repo
}

fn application(repo: &Fixture, expected: &str) {
    let output = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--frozen"])
        .current_dir(&repo.dir)
        .env("CARGO_TARGET_DIR", repo.path("target"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.trim_end(), expected);
    println!("$ cargo run --frozen\n{stdout}");
}

fn check(repo: &Fixture, command: &str, code: i32, stdout: &str, stderr: &str) {
    let args: Vec<_> = command.split_whitespace().collect();
    let bench = std::env::var_os("PAULA_DEMO_BENCH").is_some();
    let mut samples = Vec::new();
    println!("$ paula {command}  [expected exit {code}]");
    for i in 0..if bench { 12 } else { 1 } {
        let start = Instant::now();
        let run = repo.paula(&args);
        let elapsed = start.elapsed();
        assert_eq!(run.code, Some(code), "{}", run.out);
        for (stream, expected) in [(&run.stdout, stdout), (&run.stderr, stderr)] {
            if expected.is_empty() {
                assert!(stream.is_empty(), "unexpected output: {stream}");
            } else {
                assert!(
                    stream.contains(expected),
                    "missing {expected:?} in {stream}"
                );
            }
        }
        if !bench {
            print!("{}", run.out);
        } else if i > 0 {
            samples.push(elapsed);
        }
    }
    if bench {
        samples.sort_unstable();
        println!("median of 11 runs: {:.2?}", samples[5]);
    }
}

#[test]
fn config_typo() {
    let typo = project("config-typo");
    check(&typo, "config check", 1, "", "unknown field `unit-cieling`");
}

#[test]
fn parking() {
    let parking = project("rust/parking");
    application(
        &parking,
        "15 min = 0 cents\n75 min = 200 cents\n76 min = 400 cents",
    );
    check(&parking, "config check", 0, "valid, 1 module(s)", "");
    check(
        &parking,
        "arch rust",
        0,
        "core tariff — no infrastructure crate",
        "",
    );
    check(&parking, "docs check --strict", 0, "docs/ in order", "");
    check(
        &parking,
        "adr check --strict",
        0,
        "1 decision record(s) in order",
        "",
    );
    history(&parking);
}

#[test]
fn stock() {
    let stock = project("rust/stock");
    application(&stock, "Available stock = 7");
    check(&stock, "arch rust", 1, "", "stock → storage");
    println!("\nRemove the storage manifest");
    fs::remove_file(stock.path("storage/Cargo.toml")).unwrap();
    check(&stock, "arch rust", 2, "", "`cargo tree` failed");
}

#[test]
fn ledger() {
    let ledger = project("rust/ledger");
    application(&ledger, "Balance = 30");
    check(
        &ledger,
        "rust check",
        1,
        "",
        "src/lib.rs:12: `LedgerError::Other`",
    );
    println!("\nName the failure, and move the tests where they belong");
    let lib = fs::read_to_string(ledger.path("src/lib.rs")).unwrap();
    let (code, tests) = lib.split_once("mod tests {\n").unwrap();
    let code = code
        .replace("Other(String)", "Overdrawn { missing: u64 }")
        .replace(
            "Other(format!(\"{} short\", amount - balance))",
            "Overdrawn { missing: amount - balance }",
        );
    ledger.write("src/lib.rs", &format!("{code}mod tests;\n"));
    ledger.write("src/tests.rs", tests.trim_end().trim_end_matches('}'));
    for name in ["deposit", "withdraw"] {
        let from = ledger.path(&format!("tests/{name}.rs"));
        let body = fs::read_to_string(&from).unwrap();
        ledger.write(&format!("tests/it/{name}.rs"), &body);
        fs::remove_file(from).unwrap();
    }
    ledger.write("tests/it/main.rs", "mod deposit;\nmod withdraw;\n");
    application(&ledger, "Balance = 30");
    check(&ledger, "rust check", 0, "1 module(s) in order", "");
}

#[test]
fn portal() {
    let portal = project("portal");
    portal.link_portal_tools(".");
    let clean = "9 source file(s) follow the module map";
    check(&portal, "arch typescript", 0, clean, "");
    println!("\nLet billing read the users feature");
    portal.write(
        "src/features/billing/logic/who.ts",
        "import { currentUser } from '../../users/api'\n\nexport const who = currentUser()\n",
    );
    let import = "src/features/billing/logic/who.ts → src/features/users/api/index.ts";
    check(&portal, "arch typescript", 1, "", import);
}

#[test]
fn editorial() {
    let editorial = project("editorial");
    check(
        &editorial,
        "docs check",
        0,
        "advisory warning",
        "24 words (ceiling 20)",
    );
    check(
        &editorial,
        "docs check --strict",
        1,
        "",
        "24 words (ceiling 20)",
    );
    println!("\nRemove the linked phase");
    fs::remove_file(editorial.path("docs/plan/01-review.md")).unwrap();
    check(
        &editorial,
        "docs check",
        1,
        "",
        "links to docs/plan/01-review.md, which does not exist",
    );
}

fn history(repo: &Fixture) {
    let file = "docs/adr/0001-billing.md";
    println!("\nChange the status without committing");
    let text = fs::read_to_string(repo.path(file)).unwrap();
    repo.write(file, &text.replace("Proposed", "Accepted"));
    check(
        repo,
        "adr check",
        1,
        "1 record(s)",
        "changed to 'Accepted' without a commit",
    );
    println!("\nRetire the decision and leave the plan unchanged");
    repo.write(file, &text);
    repo.retire(file, "Retire hourly billing");
    check(repo, "adr check --strict", 1, "", "1 dangling reference");
    check(repo, "adr retired", 0, "1 retired record(s)", "");
    check(
        repo,
        "adr retired 0001",
        0,
        "The fee doubles between minutes 75 and 76.",
        "",
    );
}

/// Only the read-only validations repeat under just bench.
fn generate(repo: &Fixture, args: &[&str]) {
    let run = repo.paula(args);
    assert_eq!(run.code, Some(0), "{}", run.out);
    println!("$ paula {}\n{}", args.join(" "), run.out);
}

#[test]
fn proposals() {
    let repo = project("rust/parking");
    generate(&repo, &["adr", "new", "Use integer cents"]);
    let command = "adr check --format --strict";
    check(&repo, command, 1, "2 record(s)", "empty section 'Context'");
    let path = "docs/adr/0002-use-integer-cents.md";
    let draft = fs::read_to_string(repo.path(path)).unwrap();
    let filled = draft
        .replace(
            "## Context",
            "## Context\nMachines must agree on exact fees.",
        )
        .replace(
            "## Decision",
            "## Decision\nCalculate prices in whole cents.",
        )
        .replace(
            "## Consequences",
            "## Consequences\nThe display converts cents to euros.",
        )
        .replace(
            "## Alternatives considered",
            "## Alternatives considered\nFractional euros would require rounding.",
        );
    repo.write(path, &filled);
    check(&repo, command, 0, "2 decision record(s) in order", "");
}

#[test]
fn requirements() {
    let repo = project("editorial");
    generate(&repo, &["prd", "new", "Newsletter"]);
    for (name, file, story) in [
        ("Review", "01-review", "Editors preview the issue."),
        ("Publication", "02-publication", "Editors publish issues."),
    ] {
        generate(&repo, &["prd", "new", "--capability", name]);
        let path = format!("docs/prd/{file}.md");
        let draft = fs::read_to_string(repo.path(&path)).unwrap();
        let filled = draft
            .replace("<!-- For whom, and to what end? -->", story)
            .replace("<!-- As a …, I want … so that … -->", story)
            .replace(
                "## Behavior decisions",
                "## Behavior decisions\nRequire editorial approval.",
            )
            .replace(
                "## Out of scope for this capability",
                "## Out of scope for this capability\nMailing list management.",
            );
        repo.write(&path, &filled);
    }
    let path = "docs/PRD.md";
    let index = fs::read_to_string(repo.path(path))
        .unwrap()
        .replace("| | Not started", "| Editors prepare issues | Not started")
        .replace(
            "## Problem",
            "## Problem\nUnreviewed copy reaches subscribers.",
        )
        .replace("## Solution", "## Solution\nReview before publication.")
        .replace("## Target User", "## Target User\nEditors.")
        .replace(
            "## Success Criteria",
            "## Success Criteria\nEvery published issue has an approval.",
        )
        .replace("## Out of Scope", "## Out of Scope\nPayments.")
        .replace(
            "## Additional Notes",
            "## Additional Notes\nNo external delivery service.",
        );
    let command = "prd check --format --strict";
    repo.write(path, &index.replace("US-02", "US-02–03"));
    check(&repo, command, 1, "", "story IDs differ");
    repo.write(path, &index);
    check(&repo, command, 0, "prd check: docs/ in order", "");
}
