//! `paula arch rust` through the built binary, on fixture cargo workspaces.
//!
//! Path crates only — `sqlx` and `serde_json` under `ws/vendor/` are local stand-ins,
//! matched by package name — so `cargo tree` runs offline. Cases ported from
//! claude-rules `test/rust-gates.test.mjs` (`rust-arch`), the oracle.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT_TOML: &str = r#"[workspace]
resolver = "2"
members = ["domain", "adapter"]
exclude = ["vendor"]
"#;

const DOMAIN_TOML: &str = r#"[package]
name = "domain"
version = "0.1.0"
edition = "2021"
publish = false

[dependencies]
"#;

const ADAPTER_TOML: &str = r#"[package]
name = "adapter"
version = "0.1.0"
edition = "2021"
publish = false

[dependencies]
domain = { path = "../domain" }
"#;

/// `sqlx` and `serde_json` stand in for the real crates, `orm` is a wrapper that pulls
/// sqlx in, `lib` has sqlx behind its `db` feature, `utoipa` pulls serde_json in.
const VENDOR: [(&str, &str); 6] = [
    ("axum", ""),
    ("sqlx", ""),
    ("serde_json", ""),
    ("orm", "sqlx = { path = \"../sqlx\" }\n"),
    (
        "lib",
        "sqlx = { path = \"../sqlx\", optional = true }\n\n[features]\ndb = [\"dep:sqlx\"]\n",
    ),
    ("utoipa", "serde_json = { path = \"../serde_json\" }\n"),
];

const CORE: &str = "core = [\"domain\"]\n";

struct Repo {
    dir: PathBuf,
}

impl Repo {
    /// A repository with the cargo workspace under `ws/`, declared with `hexagonal`.
    fn new(name: &str, hexagonal: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("paula-it-arch-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let repo = Self { dir };
        repo.write("ws/Cargo.toml", ROOT_TOML);
        repo.write("ws/domain/Cargo.toml", DOMAIN_TOML);
        repo.write("ws/domain/src/lib.rs", "");
        repo.write("ws/adapter/Cargo.toml", ADAPTER_TOML);
        repo.write("ws/adapter/src/lib.rs", "");
        for (krate, deps) in VENDOR {
            let manifest = format!(
                "[package]\nname = \"{krate}\"\nversion = \"0.1.0\"\nedition = \"2021\"\npublish = false\n\n[dependencies]\n{deps}"
            );
            repo.write(&format!("ws/vendor/{krate}/Cargo.toml"), &manifest);
            repo.write(&format!("ws/vendor/{krate}/src/lib.rs"), "");
        }
        repo.hexagonal(hexagonal);
        repo
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// `paula.toml` with the `ws` module and `body` as its `[module.hexagonal]` table;
    /// an empty body declares the module without a core.
    fn hexagonal(&self, body: &str) {
        let table = if body.is_empty() {
            String::new()
        } else {
            format!("\n[module.hexagonal]\n{body}")
        };
        self.write(
            "paula.toml",
            &format!("version = 1\n\n[[module]]\npath = \"ws\"\nlang = \"rust\"\n{table}"),
        );
    }

    /// `deps` lands under the domain's `[dependencies]`; `tail` is raw TOML after it.
    fn domain_deps(&self, deps: &str, tail: &str) {
        self.write(
            "ws/domain/Cargo.toml",
            &format!("{DOMAIN_TOML}{deps}{tail}"),
        );
    }

    fn run(&self) -> (Option<i32>, String, String) {
        self.run_with_path(None)
    }

    /// Runs paula with `path_dir` first on PATH when given.
    fn run_with_path(&self, path_dir: Option<&Path>) -> (Option<i32>, String, String) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_paula"));
        if let Some(dir) = path_dir {
            let path = std::env::var("PATH").unwrap_or_default();
            cmd.env("PATH", format!("{}:{path}", dir.display()));
        }
        let out = cmd
            .args(["arch", "rust", "--root"])
            .arg(&self.dir)
            .env("CARGO_NET_OFFLINE", "true")
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }
}

fn assert_contains(text: &str, needle: &str) {
    assert!(text.contains(needle), "expected `{needle}` in:\n{text}");
}

#[test]
fn fails_without_a_declared_core() {
    let repo = Repo::new("undeclared", "");
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(&err, "no core declared");
    assert_contains(
        &err,
        &format!("{}:", Path::new(&repo.dir).join("paula.toml").display()),
    );
    assert_contains(&err, "[module.hexagonal]");

    fs::remove_file(repo.dir.join("paula.toml")).unwrap();
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(&err, "no core declared");
}

#[test]
fn fails_on_a_forbidden_crate_behind_an_optional_renamed_dependency() {
    let repo = Repo::new("optional", CORE);
    repo.domain_deps(
        "db = { package = \"sqlx\", path = \"../vendor/sqlx\", optional = true }\n",
        "",
    );
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(
        &err,
        "domain reaches sqlx, an infrastructure crate: domain → sqlx",
    );
    // The built-in list says why each crate is forbidden.
    assert_contains(&err, "domain → sqlx (a database driver)\n");
    // Transitive: the wrapper is not forbidden, what it pulls in is.
    repo.domain_deps(
        "store = { package = \"orm\", path = \"../vendor/orm\", optional = true }\n",
        "",
    );
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(
        &err,
        "domain reaches sqlx, an infrastructure crate: domain → orm → sqlx",
    );
}

#[test]
fn fails_when_core_depends_on_an_adapter_member() {
    let repo = Repo::new("adapter", CORE);
    // The adapter stops depending on the domain, else cargo refuses the cycle.
    repo.write(
        "ws/adapter/Cargo.toml",
        &ADAPTER_TOML.replace("domain = { path = \"../domain\" }\n", ""),
    );
    repo.domain_deps("adapter = { path = \"../adapter\" }\n", "");
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(&err, "domain reaches adapter, a non-core workspace member");
}

/// The adapter with `deps` under its `[dependencies]`, then `tail`.
fn adapter_with(name: &str, deps: &str, tail: &str) -> Repo {
    let repo = Repo::new(name, CORE);
    repo.write(
        "ws/adapter/Cargo.toml",
        &format!("{ADAPTER_TOML}{deps}{tail}"),
    );
    repo
}

const AXUM: &str = "axum = { path = \"../vendor/axum\" }\n";
const SQLX: &str = "sqlx = { path = \"../vendor/sqlx\" }\n";

#[test]
fn fails_when_one_package_declares_a_web_framework_and_a_database_driver() {
    let optional = "db = { package = \"sqlx\", path = \"../vendor/sqlx\", optional = true }\n";
    for (name, driver) in [("both", SQLX), ("both-optional", optional)] {
        let repo = adapter_with(name, &format!("{AXUM}{driver}"), "");
        let (code, out, err) = repo.run();
        assert_eq!(code, Some(1), "{name}: {err}");
        assert_contains(
            &err,
            "ws: adapter depends on both axum (web) and sqlx (database)",
        );
        assert_contains(&err, "paula explain web-and-database-apart");
        assert!(!out.contains("no infrastructure crate"), "{name}: {out}");
    }
}

#[test]
fn a_dependency_with_the_name_of_a_member_does_not_hide_the_member() {
    let old = "old = { package = \"adapter\", path = \"../vendor/adapter\" }\n";
    let vendored = "[package]\nname = \"adapter\"\nversion = \"2.0.0\"\nedition = \"2021\"\n";
    for (name, deps, exit) in [
        ("homonym", format!("{AXUM}{old}"), 0),
        ("homonym-both", format!("{AXUM}{SQLX}{old}"), 1),
    ] {
        let repo = adapter_with(name, &deps, "");
        repo.write("ws/vendor/adapter/Cargo.toml", vendored);
        repo.write("ws/vendor/adapter/src/lib.rs", "");
        let (code, _, err) = repo.run();
        assert_eq!(code, Some(exit), "{name}: {err}");
    }
}

#[test]
fn passes_a_package_that_declares_one_side() {
    let dev = format!("\n[dev-dependencies]\n{SQLX}");
    let build = format!("\n[build-dependencies]\n{SQLX}");
    let through = "orm = { path = \"../vendor/orm\" }\n";
    for (name, deps, tail) in [
        ("web", AXUM.to_owned(), ""),
        ("database", SQLX.to_owned(), ""),
        ("web-dev-driver", AXUM.to_owned(), dev.as_str()),
        ("web-build-driver", AXUM.to_owned(), build.as_str()),
        // A composition root reaches the driver through the adapter it wires.
        ("root", format!("{AXUM}{through}"), ""),
    ] {
        let (code, _, err) = adapter_with(name, &deps, tail).run();
        assert_eq!(code, Some(0), "{name}: {err}");
    }
}

#[test]
fn passes_a_clean_core_with_a_dev_dependency_on_an_adapter() {
    let repo = Repo::new("dev", CORE);
    repo.domain_deps(
        "",
        "\n[dev-dependencies]\nadapter = { path = \"../adapter\" }\n",
    );
    let (code, out, err) = repo.run();
    assert_eq!(code, Some(0), "{err}");
    assert_contains(
        &out,
        "arch rust: ws: core domain — no infrastructure crate, no adapter member",
    );
}

#[test]
fn passes_a_clean_core_when_an_adapter_enables_a_feature_that_pulls_a_forbidden_crate() {
    let repo = Repo::new("unify", CORE);
    // One workspace graph would unify `lib/db` into the domain's view of lib.
    repo.domain_deps("lib = { path = \"../vendor/lib\" }\n", "");
    repo.write(
        "ws/adapter/Cargo.toml",
        &format!("{ADAPTER_TOML}lib = {{ path = \"../vendor/lib\", features = [\"db\"] }}\n"),
    );
    let (code, out, err) = repo.run();
    assert_eq!(code, Some(0), "{err}");
    assert_contains(&out, "core domain — no infrastructure crate");
}

#[test]
fn passes_a_declared_wire_feature_that_pulls_serde_json() {
    let repo = Repo::new("wire", CORE);
    let utoipa = "utoipa = { path = \"../vendor/utoipa\", optional = true }\n";
    repo.domain_deps(utoipa, "\n[features]\nopenapi = [\"dep:utoipa\"]\n");
    // Undeclared, the feature is on like any other, and its serde_json is caught.
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(
        &err,
        "domain reaches serde_json, an infrastructure crate: domain → utoipa → serde_json",
    );
    repo.hexagonal("core = [\"domain\"]\nwire-features = [\"openapi\"]\n");
    let (code, out, err) = repo.run();
    assert_eq!(code, Some(0), "{err}");
    assert_contains(&out, "wire features openapi off");
    // Neither `default` nor an umbrella feature turns it back on.
    repo.domain_deps(
        utoipa,
        "\n[features]\ndefault = [\"full\"]\nfull = [\"openapi\"]\nopenapi = [\"dep:utoipa\"]\n",
    );
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(0), "{err}");
}

const MIXED: &str = "only when a wire feature and another one are both on";
const UTOIPA: &str = "utoipa = { path = \"../vendor/utoipa\", optional = true }\n";
const LIB: &str = "lib = { path = \"../vendor/lib\", optional = true }\n";

/// The domain with `openapi` as its wire feature.
fn wired(name: &str) -> Repo {
    Repo::new(name, "core = [\"domain\"]\nwire-features = [\"openapi\"]\n")
}

#[test]
fn fails_on_a_crate_only_a_mix_with_a_wire_feature_brings_in() {
    let repo = wired("mixed");
    let sqlx = "sqlx = { path = \"../vendor/sqlx\", optional = true }\n";
    let serde = "serde_json = { path = \"../vendor/serde_json\", optional = true }\n";
    let manifest = |name: &str, version: &str, rest: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2021\"\n\n[dependencies]\n{rest}"
        )
    };
    let db = "sqlx = { path = \"../sqlx\", optional = true }\n\n[features]\ndb = [\"dep:sqlx\"]\n";
    repo.write("ws/vendor/lib2/Cargo.toml", &manifest("lib", "0.2.0", db));
    repo.write("ws/vendor/lib2/src/lib.rs", "");
    let bson = manifest("bson", "0.1.0", "lib = { path = \"../lib\" }\n");
    repo.write("ws/vendor/bson/Cargo.toml", &bson);
    repo.write("ws/vendor/bson/src/lib.rs", "");
    let utoipa = manifest(
        "utoipa",
        "0.1.0",
        "serde_json = { path = \"../serde_json\" }\nhelper = { path = \"../helper\" }\n",
    );
    repo.write("ws/vendor/utoipa/Cargo.toml", &utoipa);
    let helper = manifest(
        "helper",
        "0.1.0",
        "serde_json = { path = \"../serde_json\" }\n",
    );
    repo.write("ws/vendor/helper/Cargo.toml", &helper);
    repo.write("ws/vendor/helper/src/lib.rs", "");
    // Each default build compiles the crate; the first case once passed.
    for (deps, features, path) in [
        (
            format!("{UTOIPA}{sqlx}"),
            "openapi = [\"dep:utoipa\"]\nfull = [\"openapi\", \"dep:sqlx\"]",
            "domain reaches sqlx, an infrastructure crate: domain → sqlx",
        ),
        (
            LIB.to_owned(),
            "openapi = [\"dep:lib\"]\nstore = [\"lib?/db\"]\nfull = [\"openapi\", \"store\"]",
            "domain reaches sqlx, an infrastructure crate: domain → lib → sqlx",
        ),
        // The wire feature brings serde_json in too, but not from the domain itself.
        (
            format!("{UTOIPA}{serde}"),
            "openapi = [\"dep:utoipa\"]\nfull = [\"openapi\", \"dep:serde_json\"]",
            "domain reaches serde_json, an infrastructure crate: domain → serde_json",
        ),
        // Two versions of lib: the wire one is allowed, the other is not.
        (
            format!(
                "{LIB}lib2 = {{ package = \"lib\", path = \"../vendor/lib2\", optional = true }}\n"
            ),
            "openapi = [\"lib/db\"]\nfull = [\"openapi\", \"lib2/db\"]",
            "domain reaches sqlx, an infrastructure crate: domain → lib → sqlx",
        ),
        // Cargo prints lib's subtree under bson, which the wire feature allows.
        (
            format!("bson = {{ path = \"../vendor/bson\", optional = true }}\n{LIB}"),
            "openapi = [\"dep:bson\"]\nfull = [\"openapi\", \"lib/db\"]",
            "domain reaches sqlx, an infrastructure crate: domain → lib → sqlx",
        ),
        // utoipa already reaches serde_json through helper; the domain now does itself.
        (
            format!("{UTOIPA}helper = {{ path = \"../vendor/helper\", optional = true }}\n"),
            "openapi = [\"dep:utoipa\"]\nfull = [\"openapi\", \"dep:helper\"]",
            "domain reaches serde_json, an infrastructure crate: domain → helper → serde_json",
        ),
    ] {
        repo.domain_deps(
            &deps,
            &format!("\n[features]\ndefault = [\"full\"]\n{features}\n"),
        );
        let (code, _, err) = repo.run();
        assert_eq!(code, Some(1), "{features}\n{err}");
        assert_contains(&err, path);
        assert_contains(&err, MIXED);
        // GitHub's Rust action forces color.
        let colored = Command::new(env!("CARGO_BIN_EXE_paula"))
            .args(["arch", "rust", "--root"])
            .arg(&repo.dir)
            .env("CARGO_TERM_COLOR", "always")
            .output()
            .unwrap();
        assert_eq!(colored.status.code(), Some(1), "colored: {features}");
    }
}

#[test]
fn passes_a_mixed_feature_that_reaches_nothing_forbidden() {
    let repo = wired("mixed-clean");
    let lib = "[package]\nname = \"lib\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
               [dependencies]\nsqlx = { path = \"../sqlx\", optional = true }\n\n\
               [features]\ndb = [\"dep:sqlx\"]\nextra = []\n";
    repo.write("ws/vendor/lib/Cargo.toml", lib);
    let dev = "\n[dev-dependencies]\nlib = { path = \"../vendor/lib\" }\n";
    // Resolver 2 builds lib twice: with `db` for bson's build script, without for us.
    repo.write(
        "ws/vendor/bson/Cargo.toml",
        "[package]\nname = \"bson\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [build-dependencies]\nlib = { path = \"../lib\", features = [\"db\"] }\n",
    );
    repo.write("ws/vendor/bson/src/lib.rs", "");
    repo.write("ws/vendor/bson/build.rs", "fn main() {}\n");
    let twice = "bson = { path = \"../vendor/bson\", optional = true }\n\
                 lib = { path = \"../vendor/lib\" }\n";
    let declared = "lib = { path = \"../vendor/lib\", features = [\"extra\"] }\n";
    for (deps, tail, features) in [
        (LIB, "", "full = [\"openapi\", \"dep:lib\"]"),
        (
            LIB,
            "",
            "store = [\"lib/extra\"]\nfull = [\"openapi\", \"lib?/extra\"]",
        ),
        (twice, "", "full = [\"openapi\"]"),
        (declared, "", "full = [\"openapi\", \"lib/extra\"]"),
        ("", dev, "full = [\"openapi\", \"lib/db\"]"),
    ] {
        repo.domain_deps(
            &format!("{UTOIPA}{deps}"),
            &format!(
                "{tail}\n[features]\nopenapi = [\"dep:utoipa\"{}]\n{features}\n",
                if deps == twice { ", \"dep:bson\"" } else { "" }
            ),
        );
        let (code, _, err) = repo.run();
        assert_eq!(code, Some(0), "{features}\n{err}");
    }
    // The same two builds of lib, but a mix turns `db` on in ours.
    repo.domain_deps(
        twice,
        "\n[features]\nopenapi = [\"dep:bson\"]\nfull = [\"openapi\", \"lib/db\"]\n",
    );
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(&err, "domain → lib → sqlx");
    // One package path twice: `openapi` builds lib with `db` for our build script only.
    repo.domain_deps(
        LIB,
        "\n[build-dependencies]\n\
         lib = { path = \"../vendor/lib\", features = [\"db\"], optional = true }\n\n\
         [features]\nopenapi = [\"dep:lib\"]\nfull = [\"openapi\"]\n",
    );
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(0), "{err}");
    repo.domain_deps(
        LIB,
        "\n[build-dependencies]\n\
         lib = { path = \"../vendor/lib\", features = [\"db\"], optional = true }\n\n\
         [features]\nopenapi = [\"dep:lib\"]\nfull = [\"openapi\", \"lib/db\"]\n",
    );
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(&err, "domain → lib → sqlx");
}

#[test]
fn fails_on_a_forbidden_crate_behind_a_build_dependency() {
    let repo = Repo::new("build", CORE);
    repo.domain_deps(
        "",
        "\n[build-dependencies]\nstore = { package = \"orm\", path = \"../vendor/orm\" }\n",
    );
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(
        &err,
        "domain reaches sqlx, an infrastructure crate: domain → orm → sqlx",
    );
}

#[test]
fn fails_when_the_core_or_a_wire_feature_names_nothing() {
    let repo = Repo::new("typo", "core = [\"domian\"]\n");
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(
        &err,
        "core names domian, not a workspace member (members: adapter, domain)",
    );
    repo.hexagonal("core = [\"domain\"]\nwire-features = [\"opnapi\"]\n");
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(
        &err,
        "wire-features names opnapi, a feature of no core member",
    );
}

#[test]
fn cannot_answer_when_cargo_fails() {
    let repo = Repo::new("broken", CORE);
    repo.write("ws/Cargo.toml", "[workspace\n");
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(2), "{err}");
    assert_contains(&err, "`cargo tree` failed in");
}

#[test]
fn forbid_extend_adds_to_the_built_in_list() {
    let repo = Repo::new(
        "extend",
        "core = [\"domain\"]\nforbid = { extend = [\"lib\"] }\n",
    );
    repo.domain_deps("lib = { path = \"../vendor/lib\" }\n", "");
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(
        &err,
        "domain reaches lib, an infrastructure crate: domain → lib",
    );
    assert_contains(&err, "domain → lib (forbid.extend in paula.toml)\n");
    // It extends, never replaces: the built-in sqlx is still caught.
    repo.domain_deps(
        "store = { package = \"orm\", path = \"../vendor/orm\" }\n",
        "",
    );
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(
        &err,
        "domain reaches sqlx, an infrastructure crate: domain → orm → sqlx",
    );
}

#[test]
fn an_exception_tolerates_a_forbidden_edge_and_shows_it() {
    let repo = Repo::new(
        "exception",
        "core = [\"domain\"]\n\n[[module.hexagonal.exception]]\nfrom = \"domain\"\nto = \"serde_json\"\nreason = \"tracked in #1\"\n",
    );
    repo.domain_deps("utoipa = { path = \"../vendor/utoipa\" }\n", "");
    let (code, out, err) = repo.run();
    assert_eq!(code, Some(0), "{err}");
    assert_contains(
        &out,
        "tolerated: domain reaches serde_json: domain → utoipa → serde_json (reason: tracked in #1)",
    );
    assert_contains(
        &out,
        "core domain — no infrastructure crate, no adapter member",
    );
}

#[test]
fn a_stale_exception_fails() {
    let repo = Repo::new(
        "stale",
        "core = [\"domain\"]\n\n[[module.hexagonal.exception]]\nfrom = \"domain\"\nto = \"serde_json\"\nreason = \"gone since #2\"\n",
    );
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(&err, "stale exception domain -> serde_json");
}

#[test]
fn an_exception_never_tolerates_an_adapter_member() {
    let repo = Repo::new(
        "adapter-exception",
        "core = [\"domain\"]\n\n[[module.hexagonal.exception]]\nfrom = \"domain\"\nto = \"adapter\"\nreason = \"shortcut\"\n",
    );
    repo.write(
        "ws/adapter/Cargo.toml",
        &ADAPTER_TOML.replace("domain = { path = \"../domain\" }\n", ""),
    );
    repo.domain_deps("adapter = { path = \"../adapter\" }\n", "");
    let (code, _, err) = repo.run();
    assert_eq!(code, Some(1), "{err}");
    assert_contains(&err, "domain reaches adapter, a non-core workspace member");
    assert_contains(&err, "stale exception domain -> adapter");
}

/// A `cargo` first on PATH that lists the members with the real cargo, then answers the
/// per-member `cargo tree` with `tree`.
fn fake_cargo(repo: &Repo, tree: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let script = format!(
        "#!/bin/sh\ncase \" $* \" in *\" --workspace \"*) exec '{}' \"$@\";; esac\nprintf '{tree}'\n",
        env!("CARGO")
    );
    repo.write("bin/cargo", &script);
    let shim = repo.dir.join("bin/cargo");
    fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
    repo.dir.join("bin")
}

#[test]
fn a_tree_not_rooted_at_the_core_member_cannot_answer() {
    let repo = Repo::new("bad-tree", CORE);
    for tree in [
        "",
        "garbage\\n",
        "0adapter v0.1.0\\n1sqlx v0.1.0\\n",
        "1sqlx v0.1.0\\n",
    ] {
        let bin = fake_cargo(&repo, tree);
        let (code, out, err) = repo.run_with_path(Some(&bin));
        assert_eq!(code, Some(2), "{tree:?}: {out}{err}");
        assert_contains(&err, "cargo tree");
        assert_contains(&err, "domain");
    }
}
