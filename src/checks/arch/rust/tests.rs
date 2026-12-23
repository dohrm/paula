use super::*;

fn toml_table(text: &str) -> toml::Table {
    toml::from_str(text).unwrap()
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn tree_line_gives_depth_and_package_name() {
    assert_eq!(
        parse_tree_line("2serde_json v1.0.1 (*)"),
        Some((2, "serde_json"))
    );
    assert_eq!(
        parse_tree_line("0domain v0.1.0 (/ws/domain)"),
        Some((0, "domain"))
    );
    assert_eq!(parse_tree_line("[build-dependencies]"), None);
    assert_eq!(parse_tree_line(""), None);
}

#[test]
fn member_line_gives_name_and_manifest() {
    assert_eq!(
        parse_member("domain v0.1.0 (/ws/my dir/domain)"),
        Some((
            "domain".to_owned(),
            PathBuf::from("/ws/my dir/domain/Cargo.toml")
        ))
    );
    assert_eq!(
        parse_member("macros v0.1.0 (/ws/macros) (proc-macro)"),
        Some(("macros".to_owned(), PathBuf::from("/ws/macros/Cargo.toml")))
    );
    assert_eq!(parse_member(""), None);
}

#[test]
fn optional_dependency_gets_an_implicit_feature_unless_named_with_dep() {
    let features = features_of(&toml_table(
        r#"
[dependencies]
db = { package = "sqlx", path = "x", optional = true }
u = { path = "u", optional = true }
plain = "1"
[target.'cfg(unix)'.build-dependencies]
lib = { path = "l", optional = true }
[features]
x = ["dep:u"]
"#,
    ));
    assert_eq!(
        features.keys().collect::<Vec<_>>(),
        ["db", "lib", "x"].iter().collect::<Vec<_>>()
    );
    assert_eq!(features.get("db"), Some(&names(&["dep:db"])));
}

#[test]
fn a_feature_that_includes_a_wire_one_stays_off() {
    let features = features_of(&toml_table(
        r#"
[features]
default = ["full"]
full = ["openapi", "dep:x"]
openapi = ["dep:utoipa"]
other = ["utoipa/derive"]
cycle = ["cycle2"]
cycle2 = ["cycle"]
"#,
    ));
    let on = enabled_features(&features, &names(&["openapi"]));
    assert_eq!(on, names(&["cycle", "cycle2", "other"]));
}

#[test]
fn a_dependency_only_a_switched_off_feature_names_is_mixed() {
    let mixed = |features: &str| {
        let table = features_of(&toml_table(&format!(
            "[dependencies]\nlib = \"1\"\n[dev-dependencies]\nhelpers = \"1\"\n[features]\n{features}"
        )));
        mixed_feature(&table, &names(&["openapi"]))
    };
    let hidden = |entry: &str| Some(("full".to_owned(), names(&[entry])));
    let wire = "openapi = [\"dep:utoipa\"]\n";
    assert_eq!(
        mixed(&format!(
            "{wire}full = [\"openapi\", \"dep:sqlx\"]\ndefault = [\"full\"]"
        )),
        hidden("dep:sqlx")
    );
    assert_eq!(
        mixed(&format!("{wire}full = [\"openapi\", \"lib/db\"]")),
        hidden("lib/db")
    );
    assert_eq!(
        mixed(&format!(
            "{wire}full = [\"openapi\", \"dep:lib\"]\nstore = [\"lib?/db\"]"
        )),
        hidden("dep:lib")
    );
    // Named by a feature that is on, or by the wire feature itself: nothing is hidden.
    for full in [
        "full = [\"openapi\", \"store\"]\nstore = [\"dep:sqlx\"]",
        "full = [\"openapi\", \"dep:sqlx\"]\nstore = [\"dep:sqlx\"]",
        "full = [\"openapi\", \"dep:utoipa\"]",
        "full = [\"openapi\"]",
        "full = [\"openapi\", \"dep:lib\"]\nstore = [\"lib/db\"]",
        "full = [\"openapi\", \"helpers/db\"]",
    ] {
        assert_eq!(mixed(&format!("{wire}{full}")), None, "{full}");
    }
}

#[test]
fn walk_reports_the_path_once_and_nothing_below_a_hit() {
    let tree = "0domain v0.1.0\n1orm v0.1.0\n2sqlx v0.1.0\n3hyper v1.0.0\n1sqlx v0.1.0\n1adapter v0.1.0\n1clean v0.1.0\n";
    let members = BTreeMap::from([
        ("domain".to_owned(), PathBuf::new()),
        ("adapter".to_owned(), PathBuf::new()),
    ]);
    let forbidden = BTreeSet::from(["sqlx", "hyper"]);
    let hits = walk("domain", tree, &members, &names(&["domain"]), &forbidden);
    assert_eq!(
        hits,
        vec![
            Hit {
                core: "domain".to_owned(),
                dep: "sqlx".to_owned(),
                kind: Kind::Infrastructure,
                path: names(&["domain", "orm", "sqlx"]),
            },
            Hit {
                core: "domain".to_owned(),
                dep: "adapter".to_owned(),
                kind: Kind::Adapter,
                path: names(&["domain", "adapter"]),
            },
        ]
    );
}

#[test]
fn the_root_module_runs_in_the_root_itself() {
    let root = Path::new("repo");
    assert_eq!(module_dir(root, Path::new(".")), Path::new("repo"));
    assert_eq!(module_dir(root, Path::new("./a/")), Path::new("repo/a"));
    assert_eq!(module_dir(Path::new("."), Path::new(".")), Path::new("."));
}
