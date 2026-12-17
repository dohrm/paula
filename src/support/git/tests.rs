use super::*;

/// A throwaway `<tmp>/<name>/outer/inner` with a broken `outer/.git`, removed on drop.
struct Tree {
    root: PathBuf,
}

impl Tree {
    fn new(name: &str) -> Self {
        let root = env::temp_dir().join(format!("paula-git-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("outer/inner")).unwrap();
        fs::write(root.join("outer/.git"), "gitdir: /nonexistent\n").unwrap();
        Self { root }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_broken_dot_git_within_the_filesystem_is_found() {
    let t = Tree::new("within");
    let found = broken_dot_git(&t.root.join("outer/inner"), None).unwrap();
    assert_eq!(
        found,
        fs::canonicalize(t.root.join("outer")).unwrap().join(".git")
    );
}

#[test]
fn a_broken_dot_git_past_the_filesystem_boundary_is_not_looked_at() {
    // As gix and git: the first directory on another device is never probed, so a
    // `.git` there is not this directory's repository. A real mount cannot be made in
    // a unit test; the boundary is the one gix's discovery reports.
    let t = Tree::new("boundary");
    let inner = t.root.join("outer/inner");
    assert!(broken_dot_git(&inner, Some(&t.root.join("outer"))).is_none());
    // A boundary further up leaves the `.git` below it in reach.
    assert!(broken_dot_git(&inner, Some(&t.root)).is_some());
}
