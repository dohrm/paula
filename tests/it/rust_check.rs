//! `paula rust check`: which files and test targets it reads, and what it answers.

use crate::fixture::{Fixture, Run};

const PACKAGE: &str = "version = \"0.1.0\"\nedition = \"2024\"\n";
const INLINE: &str = "#[cfg(test)]\nmod tests {}\n";

/// A workspace in `ws/` with one member, `app`, in order.
fn workspace() -> Fixture {
    let repo = Fixture::new();
    repo.write(
        "paula.toml",
        "version = 1\n[[module]]\npath = \"ws\"\nlang = \"rust\"\n",
    );
    repo.write("ws/Cargo.toml", "[workspace]\nmembers = [\"app\"]\n");
    manifest(&repo, "");
    repo.write("ws/app/src/lib.rs", "#[cfg(test)]\nmod tests;\n");
    repo.write("ws/app/src/tests.rs", "");
    repo.write("ws/app/tests/it/main.rs", "mod api;\n");
    repo.write("ws/app/tests/it/api.rs", "");
    repo
}

fn manifest(repo: &Fixture, more: &str) {
    let text = format!("[package]\nname = \"app\"\n{PACKAGE}{more}");
    repo.write("ws/app/Cargo.toml", &text);
}

fn run(repo: &Fixture) -> Run {
    repo.paula(&["rust", "check"])
}

#[test]
fn a_workspace_in_order_passes_and_counts_its_files() {
    let run = run(&workspace());
    assert_eq!(run.code, Some(0), "{}", run.out);
    assert!(
        run.stdout.contains("ws: 4 source file(s) in order"),
        "{}",
        run.out
    );
}

#[test]
fn a_violation_names_the_file_the_line_and_the_rule() {
    let repo = workspace();
    repo.write("ws/app/src/deep/fare.rs", &format!("fn a() {{}}\n{INLINE}"));
    let run = run(&repo);
    assert_eq!(run.code, Some(1), "{}", run.out);
    let line = "  - unit-tests-in-their-own-file: ws/app/src/deep/fare.rs:3: `mod tests`";
    assert!(run.stderr.contains(line), "{}", run.out);
    let explain = "`paula explain unit-tests-in-their-own-file`";
    assert!(run.stderr.contains(explain), "{}", run.out);
}

#[test]
fn every_test_target_but_tests_it_fails() {
    let cases = [
        ("", "tests/api.rs", Some("ws/app/tests/api.rs")),
        ("", "tests/e2e/main.rs", Some("ws/app/tests/e2e/main.rs")),
        // Not a target: a module nobody declares.
        ("", "tests/e2e/common.rs", None),
        ("autotests = false\n", "tests/api.rs", None),
        (
            "autotests = false\n[[test]]\nname = \"api\"\n",
            "tests/api.rs",
            Some("ws/app/tests/api.rs"),
        ),
        (
            "[[test]]\nname = \"slow\"\npath = \"./slow/run.rs\"\n",
            "slow/run.rs",
            Some("ws/app/slow/run.rs"),
        ),
        (
            "[[test]]\nname = \"it\"\npath = \"tests/it/main.rs\"\n",
            "x.rs",
            None,
        ),
    ];
    for (more, file, expected) in cases {
        let repo = workspace();
        manifest(&repo, more);
        repo.write(&format!("ws/app/{file}"), "");
        let run = run(&repo);
        assert_eq!(
            run.code,
            Some(i32::from(expected.is_some())),
            "{more}{file}: {}",
            run.out
        );
        if let Some(path) = expected {
            let line = format!("  - one-integration-test-crate: {path}: ");
            assert!(run.stderr.contains(&line), "{more}{file}: {}", run.out);
        }
    }
}

#[test]
fn code_that_is_not_the_workspace_s_is_left_out() {
    let repo = workspace();
    for dir in ["target/debug", "node_modules/x", ".cache"] {
        repo.write(&format!("ws/app/{dir}/a.rs"), INLINE);
    }
    repo.write(
        "ws/app/vendored/Cargo.toml",
        &format!("[package]\nname = \"v\"\n{PACKAGE}"),
    );
    repo.write("ws/app/vendored/src/lib.rs", INLINE);
    let run = run(&repo);
    assert_eq!(run.code, Some(0), "{}", run.out);
}

#[test]
fn a_file_that_does_not_parse_cannot_answer() {
    let repo = workspace();
    repo.write("ws/app/src/broken.rs", "fn a() {}\nfn {\n");
    let run = run(&repo);
    assert_eq!(run.code, Some(2), "{}", run.out);
    assert!(
        run.stderr.contains("ws/app/src/broken.rs:2: cannot parse"),
        "{}",
        run.out
    );
}

#[test]
fn without_a_rust_module_it_fails() {
    let repo = workspace();
    repo.write("paula.toml", "version = 1\n");
    let run = run(&repo);
    assert_eq!(run.code, Some(1), "{}", run.out);
    assert!(
        run.stderr.contains("no Rust module declared"),
        "{}",
        run.out
    );
}

#[test]
fn known_violations_hold_the_exact_count() {
    let repo = workspace();
    repo.write(
        "paula.toml",
        "version = 1\n[[module]]\npath = \"ws\"\nlang = \"rust\"\n\
         [module.known-violations]\nunit-tests-in-their-own-file = 2\n",
    );
    repo.write("ws/app/src/a.rs", INLINE);
    let cases = [
        (
            None,
            1,
            "1 found, 2 known in paula.toml: lower the number to 1",
        ),
        (Some("b"), 0, "2 known, unit-tests-in-their-own-file"),
        (Some("c"), 1, "3 found, 2 known in paula.toml: fix what is"),
    ];
    for (file, code, expected) in cases {
        if let Some(name) = file {
            repo.write(&format!("ws/app/src/{name}.rs"), INLINE);
        }
        let run = run(&repo);
        assert_eq!(run.code, Some(code), "{file:?}: {}", run.out);
        assert!(run.out.contains(expected), "{file:?}: {}", run.out);
        let listed = run.out.contains("ws/app/src/a.rs:2");
        assert_eq!(listed, file == Some("c"), "{file:?}: {}", run.out);
    }
}

#[test]
fn a_paid_off_count_is_removed_and_other_rules_still_fail() {
    let repo = workspace();
    repo.write(
        "paula.toml",
        "version = 1\n[[module]]\npath = \"ws\"\nlang = \"rust\"\n\
         [module.known-violations]\ninstrument-skips-all = 1\n",
    );
    repo.write("ws/app/src/a.rs", INLINE);
    let run = run(&repo);
    assert_eq!(run.code, Some(1), "{}", run.out);
    for expected in [
        "instrument-skips-all: 0 found, 1 known in paula.toml: remove the line",
        "unit-tests-in-their-own-file: ws/app/src/a.rs:2",
    ] {
        assert!(run.stderr.contains(expected), "{}", run.out);
    }
}
