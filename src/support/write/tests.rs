use super::*;
use std::fs;

#[test]
fn detect_an_edited_index_and_only_roll_back_our_own_unchanged_file() {
    let path = std::env::temp_dir().join(format!("paula-write-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let dir = Directory::lock(&path, Path::new("."), false).unwrap();
    dir.create("PRD.md", "before").unwrap();
    let (file, before) = dir.read("PRD.md").unwrap();
    fs::write(path.join("PRD.md"), "outside edit").unwrap();
    assert!(matches!(
        dir.replace_index(&file, &before, "after"),
        Err(WriteError::Changed(_))
    ));
    assert_eq!(dir.read("PRD.md").unwrap().1, "outside edit");
    let draft = dir.create("draft.md", "draft").unwrap();
    dir.rollback("draft.md", &draft, "draft");
    assert!(!path.join("draft.md").exists());
    let other = dir.create("draft.md", "draft").unwrap();
    dir.rollback("draft.md", &draft, "draft");
    assert_eq!(dir.read("draft.md").unwrap().1, "draft");
    fs::write(path.join("draft.md"), "edited").unwrap();
    dir.rollback("draft.md", &other, "draft");
    assert_eq!(dir.read("draft.md").unwrap().1, "edited");
    assert_eq!(fs::read_dir(&path).unwrap().count(), 2);
    fs::remove_dir_all(path).unwrap();
}
