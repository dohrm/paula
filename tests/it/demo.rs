//! Play the checked-in projects against the real CLI, including Git and Cargo.
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use super::fixture::Fixture;

fn copy_project(source: &Path, dest: &Path) {
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "target" || name == ".git" {
            continue;
        }
        let to = dest.join(name);
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            fs::create_dir(&to).unwrap();
            copy_project(&entry.path(), &to);
        } else if kind.is_file() {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

fn project(name: &str) -> Fixture {
    println!("\n== {name} ==");
    let repo = Fixture::new();
    copy_project(&Path::new("demo").join(name), &repo.dir);
    repo.commit_base();
    repo
}

fn application(repo: &Fixture, expected: &str) {
    let output = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--frozen"])
        .current_dir(&repo.dir)
        .env("CARGO_TARGET_DIR", repo.path("target"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.trim_end(), expected);
    println!("$ cargo run --frozen\n{stdout}");
}

fn check(repo: &Fixture, command: &str, code: i32, stdout: &str, stderr: &str) {
    let args: Vec<_> = command.split_whitespace().collect();
    let bench = std::env::var_os("PAULA_DEMO_BENCH").is_some();
    let mut samples = Vec::new();
    println!("$ paula {command}  [expected exit {code}]");
    for i in 0..if bench { 12 } else { 1 } {
        let start = Instant::now();
        let run = repo.paula(&args);
        let elapsed = start.elapsed();
        assert_eq!(run.code, Some(code), "{}", run.out);
        for (stream, expected) in [(&run.stdout, stdout), (&run.stderr, stderr)] {
            if expected.is_empty() {
                assert!(stream.is_empty(), "unexpected output: {stream}");
            } else {
                assert!(
                    stream.contains(expected),
                    "missing {expected:?} in {stream}"
                );
            }
        }
        if !bench {
            print!("{}", run.out);
        } else if i > 0 {
            samples.push(elapsed);
        }
    }
    if bench {
        samples.sort_unstable();
        println!("median of 11 runs: {:.2?}", samples[5]);
    }
}

#[test]
fn config_typo() {
    let typo = project("config-typo");
    check(&typo, "config check", 1, "", "unknown field `unit-cieling`");
}

#[test]
fn parking() {
    let parking = project("rust/parking");
    application(
        &parking,
        "15 min = 0 cents\n75 min = 200 cents\n76 min = 400 cents",
    );
    check(&parking, "config check", 0, "valid, 1 module(s)", "");
    check(
        &parking,
        "arch rust",
        0,
        "core tariff — no infrastructure crate",
        "",
    );
    check(&parking, "docs check --strict", 0, "docs/ in order", "");
    check(
        &parking,
        "adr check --strict",
        0,
        "1 decision record(s) in order",
        "",
    );
    history(&parking);
}

#[test]
fn stock() {
    let stock = project("rust/stock");
    application(&stock, "Available stock = 7");
    check(&stock, "arch rust", 1, "", "stock → storage");
    println!("\nRemove the storage manifest");
    fs::remove_file(stock.path("storage/Cargo.toml")).unwrap();
    check(&stock, "arch rust", 2, "", "`cargo tree` failed");
}

#[test]
fn editorial() {
    let editorial = project("editorial");
    check(
        &editorial,
        "docs check",
        0,
        "advisory warning",
        "24 words (ceiling 20)",
    );
    check(
        &editorial,
        "docs check --strict",
        1,
        "",
        "24 words (ceiling 20)",
    );
    println!("\nRemove the linked phase");
    fs::remove_file(editorial.path("docs/plan/01-review.md")).unwrap();
    check(
        &editorial,
        "docs check",
        1,
        "",
        "links to docs/plan/01-review.md, which does not exist",
    );
}

fn history(repo: &Fixture) {
    let file = "docs/adr/0001-billing.md";
    println!("\nChange the status without committing");
    let text = fs::read_to_string(repo.path(file)).unwrap();
    repo.write(file, &text.replace("Proposed", "Accepted"));
    check(
        repo,
        "adr check",
        1,
        "1 record(s)",
        "changed to 'Accepted' without a commit",
    );
    println!("\nRetire the decision and leave the plan unchanged");
    repo.write(file, &text);
    repo.retire(file, "Retire hourly billing");
    check(repo, "adr check --strict", 1, "", "1 dangling reference");
    check(repo, "adr retired", 0, "1 retired record(s)", "");
    check(
        repo,
        "adr retired 0001",
        0,
        "The fee doubles between minutes 75 and 76.",
        "",
    );
}
