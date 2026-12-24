use super::*;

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
fn the_root_module_runs_in_the_root_itself() {
    let root = Path::new("repo");
    assert_eq!(module_dir(root, Path::new(".")), Path::new("repo"));
    assert_eq!(module_dir(root, Path::new("./a/")), Path::new("repo/a"));
    assert_eq!(module_dir(Path::new("."), Path::new(".")), Path::new("."));
}
