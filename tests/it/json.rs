//! `--json`: one document on stdout, the exit code of the text, frozen field names.

use serde_json::{Value, json};

use crate::fixture::Fixture;

const RECORD: &str = "# ADR-0001: One\n\n- **Status**: Proposed\n- **Date**: 2026-01-01\n\n## Context\n\nx\n\n## Decision\n\nx\n\n## Consequences\n\nx\n\n## Alternatives considered\n\nx\n";

/// The document of a run, whose exit code is the one of the text and nothing is on stderr.
fn document(repo: &Fixture, args: &[&str]) -> Value {
    let text = repo.paula(args);
    let run = repo.paula(&[args, &["--json"]].concat());
    assert_eq!(run.code, text.code, "{}", run.out);
    assert!(run.stderr.is_empty(), "{}", run.stderr);
    serde_json::from_str(&run.stdout).unwrap()
}

fn findings<'a>(document: &'a Value, check: &str) -> &'a Vec<Value> {
    let checks = document["checks"].as_array().unwrap();
    let check = checks.iter().find(|c| c["name"] == check).unwrap();
    check["findings"].as_array().unwrap()
}

#[test]
fn a_run_has_this_exact_shape() {
    let repo = Fixture::new();
    // A quote and a backslash: the text of a finding is not under paula's control.
    repo.write(
        "docs/adr/0001-one.md",
        &format!("{RECORD}\n## A \"b\\c\"\n"),
    );
    repo.git(&["init", "-q"]);
    let idle = |name: &str, reason: &str| json!({"name": name, "status": "nothing-to-verify", "reason": reason, "findings": []});
    let budget = "docs/adr/0001-one.md: section(s) outside the canonical set: \"A \"b\\c\"\".";
    let document = document(&repo, &["check"]);
    let findings = findings(&document, "adr check").clone();
    assert!(
        findings.contains(&json!({"rule": "adr-budget", "level": "warning", "message": budget})),
        "{document:#}"
    );
    assert_eq!(
        document,
        json!({
            "version": 1,
            "exit": 1,
            "findings": [],
            "checks": [
                idle("config check", "no paula.toml"),
                {"name": "adr check", "status": "failed", "reason": null, "findings": findings},
                idle("docs check", "no document in docs/"),
                idle("prd check", "no docs/PRD.md"),
                idle("arch rust", "no Rust module declares a core"),
                idle("arch typescript", "no TypeScript module declares a layout"),
                idle("rust check", "no Rust module"),
            ],
        })
    );
}

#[test]
fn strict_turns_a_warning_into_an_error() {
    let repo = Fixture::new();
    repo.write("docs/adr/0001-one.md", RECORD);
    repo.write("docs/PLAN.md", "# P\n\n## Phase 1 (continued)\n");
    repo.git(&["init", "-q"]);
    for (args, exit, level) in [
        (&["check"][..], 0, "warning"),
        (&["check", "--strict"], 1, "error"),
    ] {
        let document = document(&repo, args);
        assert_eq!(document["exit"], exit);
        let findings = findings(&document, "docs check");
        assert_eq!(findings.len(), 1, "{document:#}");
        assert_eq!(findings[0]["rule"], "document-budgets");
        assert_eq!(findings[0]["level"], level);
    }
}

#[test]
fn every_failed_check_says_what_failed() {
    let repo = Fixture::new();
    repo.write(
        "paula.toml",
        "version = 1\n[[module]]\npath = \".\"\nlang = \"rust\"\n[module.hexagonal]\ncore = [\"gone\"]\n",
    );
    let package = "version = \"0.1.0\"\nedition = \"2021\"\n";
    repo.write(
        "Cargo.toml",
        &format!("[package]\nname = \"app\"\n{package}"),
    );
    repo.write("src/lib.rs", "");
    repo.write(
        "docs/adr/0001-one.md",
        &RECORD.replace("Proposed", "Accepted"),
    );
    repo.write("docs/PRD.md", "# P\n");
    repo.write("docs/prd/a.md", "# A\n");
    repo.commit_base();
    repo.write("docs/adr/0002-two.md", "- **Status**: Accepted\n");
    let document = document(&repo, &["check"]);
    for check in document["checks"].as_array().unwrap() {
        let errors = check["findings"].as_array().unwrap().iter();
        let errors = errors.filter(|f| f["level"] == "error").count();
        assert_eq!(check["status"] == "failed", errors > 0, "{document:#}");
    }
    let rules: Vec<&Value> = findings(&document, "adr check")
        .iter()
        .map(|f| &f["rule"])
        .collect();
    assert!(rules.contains(&&json!("adr-lifecycle")), "{document:#}");
    // The declaration names no such package: a stop, not a broken rule.
    assert_eq!(findings(&document, "arch rust")[0]["rule"], Value::Null);
}

#[test]
fn what_stops_the_run_is_a_document_too() {
    let repo = Fixture::new();
    repo.write("paula.toml", "version = 1\n[adr]\ndirr = 1\n");
    let broken = document(&repo, &["check"]);
    let missing = document(&repo, &["check", "--root", "absent"]);
    for (document, exit, part) in [(broken, 1, "dirr"), (missing, 2, "not a directory")] {
        assert_eq!(document["exit"], exit);
        assert_eq!(document["checks"], json!([]));
        let message = document["findings"][0]["message"].as_str().unwrap();
        assert!(message.contains(part), "{message}");
    }
}

#[test]
fn a_rule_is_explained_in_parts() {
    let repo = Fixture::new();
    let one = document(&repo, &["explain", "adr-budget"]);
    let all = document(&repo, &["explain"]);
    assert_eq!(one["version"], 1);
    let rule = one["rules"][0].as_object().unwrap();
    let mut keys: Vec<&String> = rule.keys().collect();
    keys.sort();
    assert_eq!(keys, ["example", "fix", "rule", "title", "why"]);
    assert!(all["rules"].as_array().unwrap().contains(&one["rules"][0]));
    assert_eq!(
        all["rules"].as_array().unwrap().len(),
        repo.paula(&["explain"]).stdout.lines().count()
    );
}
