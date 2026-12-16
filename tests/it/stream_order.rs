//! A summary that says "warning(s) above" must come after those warnings when both
//! streams share a terminal: stderr (warnings) is written before stdout (verdict).

use std::process::Command;

#[test]
fn warnings_precede_the_summary_that_points_above_them() {
    let root = std::env::temp_dir().join(format!("paula-it-stream-order-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("docs/adr")).unwrap();
    let record = format!(
        "# ADR-0001: One\n\n- **Status**: Proposed\n- **Date**: 2026-01-01\n\n## Context\n\n{}\n\n## Decision\n\nx\n\n## Consequences\n\nx\n",
        "word ".repeat(700)
    );
    std::fs::write(root.join("docs/adr/0001-one.md"), record).unwrap();
    let out = Command::new("sh")
        .args(["-c", "\"$0\" --root \"$1\" adr check 2>&1"])
        .arg(env!("CARGO_BIN_EXE_paula"))
        .arg(&root)
        .output()
        .unwrap();
    let merged = String::from_utf8_lossy(&out.stdout);
    let warning = merged.find("warning").expect(&merged);
    let summary = merged.find("advisory warning(s) above").expect(&merged);
    assert!(warning < summary, "{merged}");
}
