//! `--root` naming no directory: every command says so and cannot answer. A missing
//! root read as "no paula.toml, no docs" would report a clean that checked nothing.

use std::process::Command;

const COMMANDS: [&[&str]; 8] = [
    &["check"],
    &["config", "check"],
    &["adr", "check"],
    &["adr", "retired"],
    &["arch", "rust"],
    &["arch", "typescript"],
    &["docs", "check"],
    &["rust", "check"],
];

#[test]
fn every_command_cannot_answer_on_a_missing_root() {
    let root = std::env::temp_dir().join(format!("paula-it-no-root-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for args in COMMANDS {
        let out = Command::new(env!("CARGO_BIN_EXE_paula"))
            .args(args)
            .arg("--root")
            .arg(&root)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {stderr}");
        assert!(
            stderr.contains(&format!("{}: not a directory", root.display())),
            "{args:?}: {stderr}"
        );
    }
}
