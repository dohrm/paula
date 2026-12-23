use super::*;

fn toml_table(text: &str) -> toml::Table {
    toml::from_str(text).unwrap()
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn tree_line_gives_depth_and_package_identity() {
    assert_eq!(
        parse_tree_line("2serde_json v1.0.1|std (*)"),
        Some((2, "serde_json v1.0.1|std"))
    );
    assert_eq!(
        parse_tree_line("0domain v0.1.0 (/ws/domain)"),
        Some((0, "domain v0.1.0 (/ws/domain)"))
    );
    assert_eq!(package_name("domain v0.1.0 (/ws/domain)|x"), "domain");
    assert_eq!(
        package("domain v0.1.0 (/ws/domain)|x"),
        "domain v0.1.0 (/ws/domain)"
    );
    assert_eq!(parse_tree_line("[build-dependencies]"), None);
    assert_eq!(parse_tree_line("1[build-dependencies]"), None);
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

fn paths(tree: &str, known: &[&str]) -> Vec<String> {
    let known: Vec<Graph> = known.iter().map(|t| Graph::parse(t)).collect();
    walk(&Graph::parse(tree), &known, |dep| match dep {
        "bson" | "sqlx" | "hyper" => Some(Kind::Infrastructure),
        "adapter" => Some(Kind::Adapter),
        _ => None,
    })
    .iter()
    .map(|h| h.path.join(" "))
    .collect()
}

#[test]
fn walk_gives_every_forbidden_edge_and_nothing_below_one() {
    let tree = "0domain v0.1.0|\n1orm v0.1.0|\n2sqlx v0.1.0|\n3hyper v1.0.0|\n1sqlx v0.1.0| (*)\n1adapter v0.1.0|\n1clean v0.1.0|\n";
    assert_eq!(
        paths(tree, &[]),
        ["domain sqlx", "domain adapter", "domain orm sqlx"]
    );
}

#[test]
fn walk_follows_a_subtree_cargo_printed_under_a_forbidden_crate() {
    let tree =
        "0domain v0.1.0|\n1bson v0.1.0|\n2lib v0.1.0|db\n3sqlx v0.1.0|\n1lib v0.1.0|db (*)\n";
    assert_eq!(paths(tree, &[]), ["domain bson", "domain lib sqlx"]);
}

#[test]
fn walk_keeps_one_version_built_twice_with_different_features_apart() {
    let tree = "0domain v0.1.0|\n1bson v0.1.0|\n2lib v0.1.0|db\n3sqlx v0.1.0|\n1lib v0.1.0|\n";
    assert_eq!(paths(tree, &[]), ["domain bson"]);
}

#[test]
fn walk_counts_only_a_path_no_known_graph_has_whole() {
    let wire = "0domain v0.1.0|\n1utoipa v0.1.0|\n2helper v0.1.0|\n3sqlx v0.1.0|\n";
    let all = format!("{wire}1helper v0.1.0| (*)\n");
    assert!(paths(wire, &[wire]).is_empty());
    assert_eq!(paths(&all, &[wire]), ["domain helper sqlx"]);
    // A crate the wire feature allows still gains nothing forbidden.
    let wire = "0domain v0.1.0|\n1bson v0.1.0|\n";
    let all = "0domain v0.1.0|\n1bson v0.1.0|db\n2sqlx v0.1.0|\n";
    assert_eq!(paths(all, &[wire]), ["domain bson sqlx"]);
    // Each edge is known, the path is not: `lib` had no `db` where the domain names it.
    let checked = "0domain v0.1.0|\n1lib v0.1.0|\n";
    let wire = "0domain v0.1.0|\n1tool v0.1.0|\n2lib v0.1.0|db\n3sqlx v0.1.0|\n1lib v0.1.0|\n";
    let all = "0domain v0.1.0|\n1tool v0.1.0|\n2lib v0.1.0|db\n3sqlx v0.1.0|\n1lib v0.1.0|db (*)\n";
    assert_eq!(paths(all, &[checked, wire]), ["domain lib sqlx"]);
}

#[test]
fn the_root_module_runs_in_the_root_itself() {
    let root = Path::new("repo");
    assert_eq!(module_dir(root, Path::new(".")), Path::new("repo"));
    assert_eq!(module_dir(root, Path::new("./a/")), Path::new("repo/a"));
    assert_eq!(module_dir(Path::new("."), Path::new(".")), Path::new("."));
}
