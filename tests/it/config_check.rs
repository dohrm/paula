//! `paula config check` through the built binary: output and exit code are the contract.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn repo(name: &str, paula_toml: Option<&str>) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("paula-it-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    if let Some(text) = paula_toml {
        fs::write(dir.join("paula.toml"), text).unwrap();
    }
    dir
}

fn config_check(root: &PathBuf) -> Output {
    Command::new(env!("CARGO_BIN_EXE_paula"))
        .args(["config", "check", "--root"])
        .arg(root)
        .output()
        .unwrap()
}

#[test]
fn absent_file_is_clean() {
    let root = repo("absent", None);
    let out = config_check(&root);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("conventions apply"));
}

#[test]
fn valid_file_is_clean() {
    let root = repo(
        "valid",
        Some("version = 1\n[[module]]\npath = \".\"\nlang = \"rust\"\n"),
    );
    let out = config_check(&root);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("1 module(s)"));
}

#[test]
fn invalid_file_is_a_violation_named_on_stderr() {
    let root = repo("invalid", Some("version = 1\nunknown = true\n"));
    let out = config_check(&root);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown"));
}
