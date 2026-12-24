//! `paula explain`: every rule a failure names prints its why, an example and the fix.

use crate::fixture::Fixture;

const NO_CONTEXT: &str = "# ADR-0001: One\n\n- **Status**: Approved\n- **Date**: 2026-01-01\n\n## Decision\n\nx\n\n## Notes\n\nx\n";

/// The rules a run's output sends its reader to.
fn named(text: &str) -> Vec<String> {
    text.split("`paula explain ")
        .skip(1)
        .filter_map(|rest| Some(rest.split_once('`')?.0.to_owned()))
        .collect()
}

#[test]
fn every_rule_named_in_a_failure_is_explained() {
    let repo = Fixture::new();
    repo.write(
        "paula.toml",
        "version = 1\n[[module]]\npath = \".\"\nlang = \"rust\"\n[module.hexagonal]\ncore = [\"app\"]\n\
         [[module]]\npath = \"web\"\nlang = \"typescript\"\nlayout = \"portal-flat\"\n",
    );
    let package = "version = \"0.1.0\"\nedition = \"2021\"\n";
    repo.write(
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [\"api\"]\n[package]\nname = \"app\"\n{package}\n\
             [dependencies]\nsqlx = {{ path = \"vendor/sqlx\" }}\n"
        ),
    );
    repo.write(
        "src/lib.rs",
        "#[instrument]\nfn f() {}\nenum AppError { Other(String) }\n#[cfg(test)]\nmod tests {}\n",
    );
    repo.write("tests/api.rs", "");
    repo.write(
        "api/Cargo.toml",
        &format!(
            "[package]\nname = \"api\"\n{package}\n[dependencies]\n\
             sqlx = {{ path = \"../vendor/sqlx\" }}\naxum = {{ path = \"../vendor/axum\" }}\n"
        ),
    );
    repo.write("api/src/lib.rs", "");
    for name in ["sqlx", "axum"] {
        repo.write(
            &format!("vendor/{name}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\n{package}"),
        );
        repo.write(&format!("vendor/{name}/src/lib.rs"), "");
    }
    repo.portal("web");
    repo.link_portal_tools("web");
    let generated = "import { listInvoices } from '../api/generated/sdk.gen'\n";
    for (file, import) in [
        ("features/billing/logic/a.ts", "import '../../users/api'\n"),
        ("ui/a.ts", "import '../features/users/api'\n"),
        ("core/a.ts", "import '../features/users/api'\n"),
        ("pages/a.ts", generated),
        ("pages/b.ts", "import './absent'\n"),
    ] {
        repo.write(&format!("web/src/{file}"), import);
    }
    repo.write("docs/adr/0001-one.md", NO_CONTEXT);
    repo.write("docs/PRD.md", "# P\n");
    repo.write("docs/plan/a.md", "# A\n\n## B (continued)\n");
    repo.write("README.md", "See ADR-0099.\n");
    repo.git(&["init", "-q"]);
    repo.git(&["add", "-A"]);

    let mut rules = named(&repo.paula(&["check"]).out);
    // The format verdict hides the lifecycle one; the legacy command states it.
    rules.extend(named(&repo.paula(&["adr", "check"]).out));
    rules.sort();
    rules.dedup();
    let listed = repo.paula(&["explain"]);
    let mut all: Vec<&str> = listed.stdout.lines().collect();
    all.sort_unstable();
    assert_eq!(rules, all, "a rule no failure names, or the reverse");
    for rule in &rules {
        let run = repo.paula(&["explain", rule]);
        assert_eq!(run.code, Some(0), "{rule}: {}", run.out);
        assert!(run.stderr.is_empty(), "{rule}: {}", run.stderr);
        for part in ["# ", "\n### Example\n", "\n### Fix\n"] {
            assert!(run.stdout.contains(part), "{rule}: {}", run.stdout);
        }
    }
}

#[test]
fn an_unknown_rule_cannot_answer_and_lists_the_known_ones() {
    let run = Fixture::new().paula(&["explain", "nope"]);
    assert_eq!(run.code, Some(2), "{}", run.out);
    assert!(run.stderr.contains("hexagonal-boundaries"), "{}", run.out);
    assert!(run.stdout.is_empty(), "{}", run.out);
}
