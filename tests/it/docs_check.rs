//! `paula docs check` through the built binary. Each case ports one of the oracle's
//! (claude-rules `test/gates.test.mjs`, `docs-check:`), on the same fixtures.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Repo {
    root: PathBuf,
}

struct Run {
    code: Option<i32>,
    stdout: String,
    /// stdout then stderr, as the oracle's tests read them.
    out: String,
}

fn repo(name: &str) -> Repo {
    let root = std::env::temp_dir().join(format!("paula-it-docs-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    Repo { root }
}

impl Repo {
    fn write(&self, rel: &str, body: &str) {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn budgets(&self, docs_table: &str) {
        self.write("paula.toml", &format!("version = 1\n{docs_table}\n"));
    }

    fn check(&self, strict: bool) -> Run {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_paula"));
        cmd.args(["docs", "check", "--root"]).arg(&self.root);
        if strict {
            cmd.arg("--strict");
        }
        let output = cmd.output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let out = format!("{stdout}{}", String::from_utf8_lossy(&output.stderr));
        Run {
            code: output.status.code(),
            stdout,
            out,
        }
    }
}

fn filler(n: usize) -> String {
    "word ".repeat(n)
}

const PLAN_INDEX: &str = "# Plan: X

## Phases

| # | Phase | Status |
|---|---|---|
| [01](./plan/01-a.md) | A | Shipped 2026-01-01 |
";

const PHASE: &str = "# Phase 01: A

- **Status**: Shipped 2026-01-01

## What we ship

A thing.
";

#[test]
fn no_docs_dir_is_not_a_failure() {
    let r = repo("none").check(false);
    assert_eq!(r.code, Some(0));
    assert!(r.stdout.contains("nothing to check"), "{}", r.out);
}

#[test]
fn coherent_index_and_units_pass_even_strict() {
    let repo = repo("coherent");
    repo.write("docs/PLAN.md", PLAN_INDEX);
    repo.write("docs/plan/01-a.md", PHASE);
    let r = repo.check(true);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert!(r.stdout.contains("docs/ in order."), "{}", r.out);
}

#[test]
fn index_unit_disagreement_fails_without_strict() {
    let repo = repo("disagree");
    repo.write(
        "docs/PLAN.md",
        &format!("{PLAN_INDEX}| [09](./plan/09-ghost.md) | Ghost | Planned |\n"),
    );
    repo.write("docs/plan/01-a.md", PHASE);
    repo.write(
        "docs/plan/03-orphan.md",
        "# Phase 03\n\n- **Status**: Planned\n",
    );
    let r = repo.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert!(
        r.out
            .contains("docs/PLAN.md: links to docs/plan/09-ghost.md, which does not exist."),
        "{}",
        r.out
    );
    assert!(
        r.out
            .contains("docs/plan/03-orphan.md: no link from docs/PLAN.md"),
        "{}",
        r.out
    );
}

#[test]
fn units_without_an_index_fail() {
    let repo = repo("no-index");
    repo.write("docs/prd/01-a.md", "# Capability 01\n");
    let r = repo.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert!(
        r.out
            .contains("docs/prd/: 1 unit(s) with no docs/PRD.md to index them."),
        "{}",
        r.out
    );
}

#[test]
fn budgets_warn_by_default_and_fail_under_strict() {
    let repo = repo("budgets");
    repo.write("docs/PLAN.md", PLAN_INDEX);
    repo.write("docs/plan/01-a.md", &format!("{PHASE}{}", filler(700)));
    let warn = repo.check(false);
    assert_eq!(
        warn.code,
        Some(0),
        "a size judgment must not block by default"
    );
    assert!(
        warn.out
            .contains("docs check warning: 1 × unit over its ceiling"),
        "{}",
        warn.out
    );
    assert!(
        warn.out
            .contains("docs/plan/01-a.md — 714 words (ceiling 600)"),
        "{}",
        warn.out
    );
    assert!(warn.out.contains("advisory here"), "{}", warn.out);
    assert!(
        warn.out.contains("(1 advisory warning(s) above)"),
        "{}",
        warn.out
    );

    let strict = repo.check(true);
    assert_eq!(strict.code, Some(1));
    assert!(
        strict.out.contains("docs check error: 1 × unit"),
        "{}",
        strict.out
    );
}

#[test]
fn single_file_prd_and_plan_past_the_threshold_are_told_to_split() {
    let repo = repo("split");
    repo.write(
        "docs/PLAN.md",
        &format!("# Plan\n\n{}", "## Phase N: x\n\nbody\n\n".repeat(9)),
    );
    repo.write(
        "docs/PRD.md",
        "# PRD\n\n## Problem\n\n### Coach — x (continued)\n\nbody\n",
    );
    let r = repo.check(false);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert!(r.out.contains("9 units (threshold 6)"), "{}", r.out);
    assert!(r.out.contains("split into docs/plan/"), "{}", r.out);
    assert!(r.out.contains("`(continued)` heading"), "{}", r.out);
    assert!(
        r.out.contains("docs/PRD.md — ### Coach — x (continued)"),
        "{}",
        r.out
    );
}

#[test]
fn single_file_past_its_line_threshold() {
    let repo = repo("lines");
    repo.write("docs/PRD.md", &"line\n".repeat(400));
    let r = repo.check(false);
    assert!(
        r.out.contains("docs/PRD.md — 401 lines (threshold 400)"),
        "{}",
        r.out
    );
}

#[test]
fn adr_dir_is_left_to_adr_check() {
    let repo = repo("adr");
    repo.write(
        "docs/adr/0001-x.md",
        &format!("# ADR-0001\n\n### Something (continued)\n\n{}", filler(900)),
    );
    let r = repo.check(true);
    assert_eq!(r.code, Some(0), "{}", r.out);
}

#[test]
fn per_document_index_ceiling_from_paula_toml_wins() {
    let repo = repo("override");
    repo.write(
        "docs/PRD.md",
        &format!("# PRD\n\n{}\n\n[a](./prd/01-a.md)\n", filler(600)),
    );
    repo.write("docs/prd/01-a.md", "# Capability 01\n\nA thing.\n");
    let before = repo.check(false);
    assert!(
        before.out.contains("docs/PRD.md — 603 words (ceiling 500)"),
        "{}",
        before.out
    );
    assert_eq!(repo.check(true).code, Some(1));

    repo.budgets("# 12 capabilities\n[docs.prd]\nindex-ceiling = 1500");
    let after = repo.check(true);
    assert_eq!(after.code, Some(0), "{}", after.out);
    assert!(
        after
            .out
            .contains("Overridden in paula.toml: prd.index-ceiling=1500."),
        "{}",
        after.out
    );

    // …and only for the document that declared it: PLAN.md keeps the global default.
    repo.write(
        "docs/PLAN.md",
        &format!("# Plan\n\n{}\n\n[a](./plan/01-a.md)\n", filler(600)),
    );
    repo.write("docs/plan/01-a.md", PHASE);
    let plan = repo.check(false);
    assert!(
        plan.out.contains("docs/PLAN.md — 603 words (ceiling 500)"),
        "{}",
        plan.out
    );
}

#[test]
fn global_index_ceiling_and_docs_dir_are_declared_in_paula_toml() {
    let repo = repo("global");
    repo.write(
        "documentation/PRD.md",
        &format!("{}[a](./prd/01-a.md)\n", filler(120)),
    );
    repo.write("documentation/prd/01-a.md", "# Capability 01\n");
    repo.budgets("[docs]\ndir = \"documentation\"\nindex-ceiling = 100");
    let r = repo.check(false);
    assert!(
        r.out
            .contains("documentation/PRD.md — 121 words (ceiling 100)"),
        "{}",
        r.out
    );
    assert!(
        r.out
            .contains("Overridden in paula.toml: index-ceiling=100."),
        "{}",
        r.out
    );
}

#[test]
fn none_is_no_ceiling_and_a_typo_is_a_violation() {
    let repo = repo("none-typo");
    repo.write("docs/PLAN.md", PLAN_INDEX);
    repo.write("docs/plan/01-a.md", &format!("{PHASE}{}", filler(700)));

    repo.budgets("[docs.plan]\nunit-ceiling = \"none\"");
    let none = repo.check(true);
    assert_eq!(none.code, Some(0), "{}", none.out);
    assert!(none.out.contains("plan.unit-ceiling=none"), "{}", none.out);

    repo.budgets("[docs.plan]\nunit-cieling = 900");
    let typo = repo.check(false);
    assert_eq!(typo.code, Some(1), "{}", typo.out);
    assert!(typo.out.contains("unit-cieling"), "{}", typo.out);

    repo.budgets("[docs.plan]\nunit-ceiling = 0");
    let zero = repo.check(false);
    assert_eq!(zero.code, Some(1), "{}", zero.out);
    assert!(zero.out.contains("positive integer"), "{}", zero.out);

    repo.write("paula.toml", "version = 1\n[docs\n");
    let broken = repo.check(false);
    assert_eq!(broken.code, Some(1), "{}", broken.out);
    assert!(broken.out.contains("paula.toml"), "{}", broken.out);
}

#[test]
fn adr_budget_keys_are_not_docs_keys() {
    let repo = repo("adr-keys");
    repo.write("docs/PLAN.md", PLAN_INDEX);
    repo.write("docs/plan/01-a.md", PHASE);
    repo.budgets("[docs.adr]\nunit-ceiling = 900");
    assert_eq!(repo.check(false).code, Some(1));
}

// ------------------------------------------------------------ experience contracts
// Two actor journeys can share a service without sharing a sequence. The document gate
// validates evidence declarations, never the UI itself.

const EXPERIENCE: &str = "# Edit order — expert

- **ID**: edit-order-expert
- **Actor**: expert operator
- **Scope**: edit an existing order from opening it through save or cancellation
- **Status**: stable
- **Visual policy**: toolkit
- **Validation source**: 2026-09-13 developer selected the inline editor after a walkthrough

## Outcome
Change the order and see the persisted value.

## Flow
Open → edit inline → save → confirmation.

## Invariants
A failed save preserves the draft; a pending save cannot be submitted again.

## Recovery
Keep the draft on error and offer retry. Cancellation restores the saved values.

## Freedom
Layout and component composition may change inside the shared toolkit.

## Evidence
Retry: unverified; needs an integration test. Usability: developer walkthrough.

## Visual references
None — toolkit only.
";

fn experience_repo(name: &str, contract: &str) -> Repo {
    let repo = repo(name);
    write_contract(&repo, contract);
    repo
}

fn write_contract(repo: &Repo, contract: &str) {
    repo.write(
        "docs/EXPERIENCE.md",
        "# Experience\n\n[Expert edit](experience/edit-expert.md)\n",
    );
    repo.write("docs/experience/edit-expert.md", contract);
}

#[test]
fn distinct_actor_journeys_and_explicit_unverified_evidence_are_valid() {
    let repo = experience_repo("xp-valid", EXPERIENCE);
    repo.write(
        "docs/experience/edit-assisted.md",
        &EXPERIENCE
            .replace("edit-order-expert", "edit-order-assisted")
            .replace("expert operator", "occasional operator")
            .replace(
                "Open → edit inline → save → confirmation.",
                "Open → guided steps → review → save → confirmation.",
            ),
    );
    repo.write(
        "docs/EXPERIENCE.md",
        "# Experience\n[Expert](experience/edit-expert.md)\n[Assisted](experience/edit-assisted.md)\n",
    );
    let r = repo.check(true);
    assert_eq!(r.code, Some(0), "{}", r.out);
}

#[test]
fn legacy_experience_prose_is_preserved_but_dangling_contract_links_fail() {
    let repo = repo("xp-legacy");
    repo.write(
        "docs/EXPERIENCE.md",
        "# Existing UX\n## Flows\nA guided editor.\n",
    );
    assert_eq!(repo.check(false).code, Some(0));
    repo.write(
        "docs/EXPERIENCE.md",
        "# Experience\n[Missing](experience/missing.md)\n",
    );
    let r = repo.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert!(
        r.out
            .contains("docs/EXPERIENCE.md: invalid or missing reference experience/missing.md."),
        "{}",
        r.out
    );
}

#[test]
fn contracts_must_be_indexed_and_ids_unique() {
    let repo = experience_repo("xp-unique", EXPERIENCE);
    repo.write("docs/experience/duplicate.md", EXPERIENCE);
    let r = repo.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert!(
        r.out
            .contains("docs/experience/duplicate.md: no link from docs/EXPERIENCE.md."),
        "{}",
        r.out
    );
    assert!(
        r.out.contains(
            "docs/experience/edit-expert.md: duplicate ID edit-order-expert (also docs/experience/duplicate.md)."
        ),
        "{}",
        r.out
    );
}

#[test]
fn contracts_require_the_index() {
    let repo = repo("xp-no-index");
    repo.write("docs/experience/edit-expert.md", EXPERIENCE);
    let r = repo.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert!(
        r.out
            .contains("docs/experience: contracts require docs/EXPERIENCE.md."),
        "{}",
        r.out
    );
}

#[test]
fn invalid_metadata_duplicate_fields_and_empty_behavior_sections_fail() {
    let validation = "- **Validation source**: 2026-09-13 developer selected the inline editor after a walkthrough\n";
    let broken: [(String, &str); 9] = [
        (EXPERIENCE.replace("- **Actor**: expert operator\n", ""), "missing Actor."),
        (EXPERIENCE.replace("**Status**: stable", "**Status**: accepted"), "Status must be exploring or stable."),
        (EXPERIENCE.replace("**Visual policy**: toolkit", "**Visual policy**: loose"), "Visual policy must be toolkit or specified."),
        (EXPERIENCE.replace("## Outcome", "- **Status**: exploring\n\n## Outcome"), "duplicate field Status."),
        (EXPERIENCE.replace(validation, ""), "stable requires Validation source"),
        (
            EXPERIENCE.replace(
                "## Recovery\nKeep the draft on error and offer retry. Cancellation restores the saved values.",
                "## Recovery\n",
            ),
            "missing or empty Recovery section.",
        ),
        (
            EXPERIENCE.replace(
                "## Evidence\nRetry: unverified; needs an integration test. Usability: developer walkthrough.",
                "## Evidence\n",
            ),
            "missing or empty Evidence section.",
        ),
        (EXPERIENCE.replace("edit-order-expert", "Edit_Order"), "ID must be a lowercase slug."),
        (EXPERIENCE.replace("None — toolkit only.", "[mail](mailto:a@b.c)"), "invalid or missing reference mailto:a@b.c."),
    ];
    for (i, (contract, message)) in broken.iter().enumerate() {
        assert_ne!(contract, EXPERIENCE, "case {i} damaged nothing");
        let repo = experience_repo(&format!("xp-broken-{i}"), contract);
        let r = repo.check(false);
        assert_eq!(r.code, Some(1), "case {i}: {}", r.out);
        assert!(r.out.contains(message), "case {i}: {}", r.out);
    }
}

#[test]
fn a_quoted_contract_does_not_substitute_for_actual_metadata() {
    let repo = experience_repo("xp-quoted", &format!("```markdown\n{EXPERIENCE}```\n"));
    let r = repo.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert!(r.out.contains("missing ID."), "{}", r.out);
}

#[test]
fn exploring_may_carry_required_visual_specs_without_claiming_validation() {
    let contract = EXPERIENCE
        .replace("**Status**: stable", "**Status**: exploring")
        .replace(
            "- **Validation source**: 2026-09-13 developer selected the inline editor after a walkthrough\n",
            "",
        )
        .replace("**Visual policy**: toolkit", "**Visual policy**: specified");
    let repo = experience_repo("xp-specified", &contract);
    let first = repo.check(false);
    assert!(
        first
            .out
            .contains("specified requires links under Visual references."),
        "{}",
        first.out
    );
    repo.write(
        "docs/specs/UX reference.svg",
        "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    );
    write_contract(
        &repo,
        &contract.replace(
            "None — toolkit only.",
            "[Edit, revision 2](<../specs/UX reference.svg>)",
        ),
    );
    let r = repo.check(true);
    assert_eq!(r.code, Some(0), "{}", r.out);
}

#[test]
fn visual_references_and_evidence_links_resolve_relative_to_the_contract() {
    let repo = experience_repo(
        "xp-relative",
        &EXPERIENCE
            .replace("**Visual policy**: toolkit", "**Visual policy**: specified")
            .replace("None — toolkit only.", "[Design](../missing.svg)"),
    );
    let r = repo.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert!(
        r.out.contains("missing reference ../missing.svg"),
        "{}",
        r.out
    );

    write_contract(
        &repo,
        &EXPERIENCE
            .replace(
                "None — toolkit only.",
                "[Source](https://example.com/spec/v2)",
            )
            .replace(
                "Retry: unverified;",
                "Retry: [test](../../tests/retry.test.ts);",
            ),
    );
    let missing = repo.check(false);
    assert!(
        missing
            .out
            .contains("missing reference ../../tests/retry.test.ts"),
        "{}",
        missing.out
    );
    repo.write(
        "tests/retry.test.ts",
        "// Evidence target exists; docs check does not claim it passed.\n",
    );
    let r = repo.check(false);
    assert_eq!(r.code, Some(0), "{}", r.out);
}

#[test]
fn nested_contracts_cannot_hide_a_duplicate_id() {
    let repo = experience_repo("xp-nested", EXPERIENCE);
    repo.write("docs/experience/assisted/edit.md", EXPERIENCE);
    repo.write(
        "docs/EXPERIENCE.md",
        "# Experience\n[Expert](experience/edit-expert.md)\n[Assisted](experience/assisted/edit.md)\n",
    );
    let r = repo.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert!(
        r.out.contains("duplicate ID edit-order-expert"),
        "{}",
        r.out
    );
}

#[test]
fn an_unreadable_docs_tree_cannot_answer() {
    let repo = repo("unreadable");
    fs::create_dir_all(repo.root.join("docs/PLAN.md")).unwrap();
    let r = repo.check(false);
    assert_eq!(r.code, Some(2), "{}", r.out);
    assert!(r.out.contains("docs/PLAN.md: cannot read"), "{}", r.out);
}
