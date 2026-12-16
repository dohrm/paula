use super::*;

#[test]
fn normalize_folds_dots_lexically() {
    assert_eq!(
        normalize(Path::new("docs/./plan/../prd/a.md")),
        PathBuf::from("docs/prd/a.md")
    );
    assert_eq!(
        normalize(Path::new("docs/../../x.md")),
        PathBuf::from("../x.md")
    );
    assert_eq!(normalize(Path::new("/../x")), PathBuf::from("/x"));
}

#[test]
fn a_spelling_with_parent_dirs_resolves_on_the_text() {
    assert_eq!(
        normalize(Path::new("/a/src/../docs/./adr")),
        PathBuf::from("/a/docs/adr")
    );
}
