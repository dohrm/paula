//! `paula arch typescript` against the real dependency-cruiser: the cases of claude-rules
//! `test/ts-gates.test.mjs`, then the greens its exit code would let through.

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;

use crate::fixture::{Fixture, Run};

const TOML: &str =
    "version = 1\n[[module]]\npath = \"api\"\nlang = \"typescript\"\nlayout = \"portal-flat\"\n";

/// The clean portal in `api/`, without its tools.
fn bare() -> Fixture {
    let repo = Fixture::new();
    repo.write("paula.toml", TOML);
    repo.portal("api");
    repo
}

fn portal() -> Fixture {
    let repo = bare();
    repo.link_portal_tools("api");
    repo
}

fn run(repo: &Fixture) -> Run {
    repo.paula(&["arch", "typescript"])
}

/// A `depcruise` that prints `body` and succeeds, as a placeholder or a global one would.
fn decoy(repo: &Fixture, bin: &str, body: &str) {
    let path = format!("{bin}/depcruise");
    repo.write(&path, &format!("#!/bin/sh\ncat <<'END'\n{body}\nEND\n"));
    fs::set_permissions(repo.path(&path), Permissions::from_mode(0o755)).unwrap();
}

const GREEN: &str = "✔ no dependency violations found (9 modules, 9 dependencies cruised)";

#[test]
fn the_clean_map_passes() {
    let run = run(&portal());
    assert_eq!(run.code, Some(0), "{}", run.out);
    assert!(
        run.stdout.contains("api: 9 source file(s) follow"),
        "{}",
        run.out
    );
}

#[test]
fn each_rule_fails_on_its_witness() {
    let user =
        "import { currentUser } from '../features/users/api'\n\nexport const u = currentUser()\n";
    let page = "import { listInvoices } from '@/api/generated/sdk.gen'\n\nexport const n = listInvoices().length\n";
    let cases = [
        (
            "features/billing/logic/who.ts",
            "import { currentUser } from '../../users/api'\n\nexport const who = currentUser()\n",
            "no-cross-feature: src/features/billing/logic/who.ts → src/features/users/api/index.ts",
        ),
        (
            "ui/user.ts",
            user,
            "ui-imports-no-feature: src/ui/user.ts → src/features/users/api/index.ts",
        ),
        (
            "core/user.ts",
            user,
            "core-imports-no-feature: src/core/user.ts → src/features/users/api/index.ts",
        ),
        // Type-only: it couples the component to the contract as much as a value.
        (
            "features/billing/components/total.ts",
            "import type { Invoice } from '../../../api/generated/types.gen'\n\nexport const total = (i: Invoice): number => i.total\n",
            "generated-client-in-feature-api: src/features/billing/components/total.ts → src/api/generated/types.gen.ts",
        ),
        // Through the alias of tsconfig.json.
        (
            "pages/raw-page.ts",
            page,
            "generated-client-in-feature-api: src/pages/raw-page.ts → src/api/generated/sdk.gen.ts",
        ),
    ];
    for (file, body, expected) in cases {
        let repo = portal();
        repo.write(&format!("api/src/{file}"), body);
        let run = run(&repo);
        assert_eq!(run.code, Some(1), "{file}: {}", run.out);
        assert!(run.stderr.contains(expected), "{file}: {}", run.out);
        let rule = expected.split(':').next().unwrap();
        assert!(
            run.stderr.contains(&format!("`paula explain {rule}`")),
            "{}",
            run.out
        );
        assert_eq!(run.stderr.matches("  - ").count(), 1, "{}", run.out);
    }
}

#[test]
fn an_import_that_does_not_resolve_fails() {
    let repo = portal();
    repo.write("api/tsconfig.json", "{ \"include\": [\"src\"] }\n");
    repo.write(
        "api/src/pages/raw-page.ts",
        "import { baseUrl } from '@/config/hey-api'\n\nexport const url = baseUrl\n",
    );
    let run = run(&repo);
    assert_eq!(run.code, Some(1), "{}", run.out);
    let expected = "local-import-resolves: src/pages/raw-page.ts → @/config/hey-api";
    assert!(run.stderr.contains(expected), "{}", run.out);
}

#[test]
fn a_module_without_the_map_fails() {
    let repo = portal();
    fs::remove_dir_all(repo.path("api/src/features")).unwrap();
    fs::remove_dir_all(repo.path("api/src/ui")).unwrap();
    let run = run(&repo);
    assert_eq!(run.code, Some(1), "{}", run.out);
    assert!(run.stderr.contains("api: no module map"), "{}", run.out);
}

#[test]
fn a_hoisted_install_is_found() {
    let repo = bare();
    repo.link_portal_tools(".");
    // TypeScript is resolved from dependency-cruiser's own directory.
    assert_eq!(run(&repo).code, Some(0), "{}", run(&repo).out);
}

#[test]
fn a_missing_tool_cannot_answer_whatever_is_installed_elsewhere() {
    let outer = bare();
    decoy(&outer, "bin", GREEN);
    decoy(&outer, "node_modules/.bin", GREEN);
    fs::rename(outer.path("api"), outer.path("moved")).unwrap();
    outer.write("repo/paula.toml", TOML);
    fs::rename(outer.path("moved"), outer.path("repo/api")).unwrap();
    // One on PATH, one in the node_modules above the repository.
    let run = outer.paula_in(
        &outer.path("repo"),
        &["arch", "typescript"],
        Some(&outer.path("bin")),
    );
    assert_eq!(run.code, Some(2), "{}", run.out);
    assert!(run.stderr.contains("not in node_modules"), "{}", run.out);
}

#[test]
fn a_module_outside_the_repository_is_refused() {
    let outer = bare();
    decoy(&outer, "api/node_modules/.bin", GREEN);
    outer.write("repo/paula.toml", &TOML.replace("\"api\"", "\"../api\""));
    let run = outer.paula_in(&outer.path("repo"), &["arch", "typescript"], None);
    assert_eq!(run.code, Some(1), "{}", run.out);
    assert!(run.stderr.contains("outside the repository"), "{}", run.out);
}

#[test]
fn a_green_exit_that_checked_nothing_cannot_answer() {
    let missed = "✔ no dependency violations found (3 modules, 0 dependencies cruised)\n\n\
                  ‼ missing-tsc-transpiler: it's likely to have missed TypeScript sources";
    let nothing = "✔ no dependency violations found (0 modules, 0 dependencies cruised)";
    for body in ["", "DECOY", nothing, missed] {
        let repo = bare();
        decoy(&repo, "api/node_modules/.bin", body);
        let run = run(&repo);
        assert_eq!(run.code, Some(2), "{body}: {}", run.out);
        assert!(run.stderr.contains("no usable answer"), "{}", run.out);
    }
}

/// dependency-cruiser exits with its number of errors, which the system cuts to 8 bits.
#[test]
fn two_hundred_and_fifty_six_violations_are_not_a_pass() {
    let repo = portal();
    for i in 0..256 {
        repo.write(
            &format!("api/src/features/billing/logic/w{i}.ts"),
            "import '../../users/api'\n",
        );
    }
    let run = run(&repo);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert_eq!(run.stderr.matches("  - no-cross-feature: ").count(), 256);
}

#[test]
fn forced_color_does_not_hide_a_violation() {
    let repo = portal();
    repo.write("api/src/core/a.ts", "import '../features/users/api'\n");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_paula"))
        .args(["arch", "typescript", "--root"])
        .arg(&repo.dir)
        .env("FORCE_COLOR", "1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}

#[test]
fn a_declaration_that_checks_nothing_fails() {
    let repo = bare();
    repo.write("paula.toml", "version = 1\n");
    assert_eq!(run(&repo).code, Some(1));
    for (from, to, key) in [
        ("typescript", "rust", "layout"),
        (
            "layout = \"portal-flat\"",
            "[module.hexagonal]\ncore = [\"a\"]",
            "hexagonal",
        ),
    ] {
        repo.write("paula.toml", &TOML.replace(from, to));
        let run = repo.paula(&["config", "check"]);
        assert_eq!(run.code, Some(1), "{}", run.out);
        let expected = format!("`{key}` does not apply to lang");
        assert!(run.stderr.contains(&expected), "{}", run.out);
    }
}
