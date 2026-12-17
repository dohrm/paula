//! `paula adr check` and `paula adr retired` through the built binary, on fixture git
//! repositories. Ported from claude-rules `test/gates.test.mjs` (the `adr-check` cases);
//! the status-line cases have no oracle test and were cross-checked by hand against
//! `kit/common/adr-check.mjs`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const RECORD: &str = "# ADR-0001: x\n\n- **Status**: Proposed\n\n## Context\n\nshort.\n";

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A throwaway directory, removed on drop.
struct Fixture {
    dir: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// What a run printed, both streams together, and how it exited.
struct Run {
    code: Option<i32>,
    out: String,
    stdout: String,
    stderr: String,
}

impl Fixture {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("paula-adr-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    fn write(&self, rel: &str, body: &str) {
        let path = self.path(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    /// git with an identity and none of this machine's config, hooks or signing.
    fn git(&self, args: &[&str]) {
        let out = self.git_output(args);
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }

    fn git_output(&self, args: &[&str]) -> std::process::Output {
        hermetic(Command::new("git"), &self.dir)
            .args(["-c", "init.defaultBranch=main", "-c", "user.name=t"])
            .args([
                "-c",
                "user.email=t@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(&self.dir)
            .output()
            .unwrap()
    }

    fn commit_base(&self) {
        self.git(&["init", "-q"]);
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "base"]);
    }

    /// git's trimmed stdout, under the same hermetic setup as [`Self::git`].
    fn git_stdout(&self, args: &[&str]) -> String {
        let out = hermetic(Command::new("git"), &self.dir)
            .args(args)
            .current_dir(&self.dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    fn retire(&self, file: &str, message: &str) {
        self.git(&["rm", "-q", file]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn paula(&self, args: &[&str]) -> Run {
        self.paula_in(&self.dir, args, None)
    }

    /// Runs paula from `cwd`, with `path_dir` first on PATH when given.
    fn paula_in(&self, cwd: &Path, args: &[&str], path_dir: Option<&Path>) -> Run {
        let mut cmd = hermetic(Command::new(env!("CARGO_BIN_EXE_paula")), &self.dir);
        if let Some(dir) = path_dir {
            let path = std::env::var("PATH").unwrap_or_default();
            cmd.env("PATH", format!("{}:{path}", dir.display()));
        }
        let out = cmd.args(args).current_dir(cwd).output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        Run {
            code: out.status.code(),
            out: format!("{stdout}{stderr}"),
            stdout,
            stderr,
        }
    }

    fn check(&self, strict: bool) -> Run {
        if strict {
            self.paula(&["adr", "check", "--strict"])
        } else {
            self.paula(&["adr", "check"])
        }
    }

    fn adr_toml(&self, body: &str) {
        self.write("paula.toml", &format!("version = 1\n[adr]\n{body}\n"));
    }
}

/// No enclosing repository, no GIT_DIR from the caller, no global or system config.
fn hermetic(mut cmd: Command, dir: &Path) -> Command {
    cmd.env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE");
    cmd
}

fn filler(n: usize) -> String {
    "word ".repeat(n)
}

fn assert_has(run: &Run, needle: &str) {
    assert!(
        run.out.contains(needle),
        "missing {needle:?} in:\n{}",
        run.out
    );
}

fn assert_lacks(run: &Run, needle: &str) {
    assert!(
        !run.out.contains(needle),
        "unexpected {needle:?} in:\n{}",
        run.out
    );
}

// ------------------------------------------------------------------ budget

#[test]
fn over_the_ceiling_warns_and_strict_promotes_it() {
    let f = Fixture::new();
    let body = format!(
        "# ADR-0001: x\n\n- **Status**: Proposed\n\n## Context\n\n{}",
        filler(700)
    );
    f.write("docs/adr/0001-x.md", &body);
    let warn = f.check(false);
    assert_eq!(warn.code, Some(0), "{}", warn.out);
    assert_has(&warn, "over the 600-word ceiling");
    assert_eq!(f.check(true).code, Some(1));

    f.adr_toml("unit-ceiling = 900");
    let raised = f.check(true);
    assert_eq!(raised.code, Some(0), "{}", raised.out);
    assert_has(&raised, "Overridden in paula.toml: adr.unit-ceiling=900");

    f.adr_toml("unit-ceiling = \"none\"");
    assert_eq!(f.check(true).code, Some(0));

    for bad in [
        "word-ceiling = 900",
        "unit-ceiling = 0",
        "unit-ceiling = \"big\"",
    ] {
        f.adr_toml(bad);
        let r = f.check(false);
        // An invalid declaration is a violation, as for every command.
        assert_eq!(r.code, Some(1), "{bad}: {}", r.out);
    }
}

#[test]
fn a_section_outside_the_canonical_set_is_named() {
    let f = Fixture::new();
    f.write(
        "docs/adr/0001-x.md",
        "# ADR-0001: x\n\n- **Status**: Proposed\n\n## Context\n\nshort.\n\n## Amendment — later\n\nnote.\n",
    );
    let r = f.check(false);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_has(&r, "outside the canonical set");
    assert_has(&r, "\"Amendment — later\"");
}

#[test]
fn a_conforming_record_is_silent() {
    let f = Fixture::new();
    f.write(
        "docs/adr/0001-x.md",
        "# ADR-0001: x\n\n- **Status**: Proposed\n- **Date**: 2026-07-30\n\n\
         ## Context\n\nshort.\n\n## Decision\n\nWe will.\n\n## Consequences\n\nfine.\n\n\
         ## Alternatives considered\n\n- **a** — no.\n\n## Implemented\n\nproved by a test.\n",
    );
    let r = f.check(true);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_lacks(&r, "warning");
    assert_lacks(&r, "error");
}

// ------------------------------------------------------------- status line

#[test]
fn a_record_without_a_status_line_fails() {
    let f = Fixture::new();
    f.write(
        "docs/adr/0001-x.md",
        "# ADR-0001: x\n\n## Context\n\nshort.\n",
    );
    let r = f.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert_has(&r, "docs/adr/0001-x.md: no '- **Status**:' line.");
}

#[test]
fn an_unknown_status_fails() {
    let f = Fixture::new();
    f.write(
        "docs/adr/0001-x.md",
        &RECORD.replace("Proposed", "Approved"),
    );
    let r = f.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert_has(&r, "docs/adr/0001-x.md: unknown status 'Approved'");
}

#[test]
fn a_new_record_must_be_proposed() {
    let f = Fixture::new();
    f.write("README.md", "x\n");
    f.commit_base();
    f.write(
        "docs/adr/0001-x.md",
        &RECORD.replace("Proposed", "Accepted"),
    );
    let r = f.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert_has(&r, "docs/adr/0001-x.md: a new ADR must be 'Proposed'");

    f.write("docs/adr/0001-x.md", RECORD);
    assert_eq!(f.check(true).code, Some(0));
}

#[test]
fn a_record_deleted_by_us_in_a_merge_conflict_is_tracked_not_new() {
    // "Deleted by us": the index holds stages 1 and 3 only, no stage 0 or 2. As
    // `git ls-files --error-unmatch` the record is tracked; HEAD lacks it, so like
    // `git diff HEAD` every line, the status line included, reads as added.
    let f = Fixture::new();
    f.write("README.md", "x\n");
    f.write(
        "docs/adr/0001-x.md",
        &RECORD.replace("Proposed", "Accepted"),
    );
    f.commit_base();
    f.git(&["checkout", "-q", "-b", "theirs"]);
    f.write(
        "docs/adr/0001-x.md",
        &format!("{}more.\n", RECORD.replace("Proposed", "Accepted")),
    );
    f.git(&["commit", "-q", "-am", "edit"]);
    f.git(&["checkout", "-q", "main"]);
    f.retire("docs/adr/0001-x.md", "delete");
    let merge = f.git_output(&["merge", "-q", "theirs"]);
    assert_eq!(merge.status.code(), Some(1), "{merge:?}");
    assert_eq!(
        f.git_stdout(&["ls-files", "--stage", "docs/adr/0001-x.md"])
            .lines()
            .count(),
        2
    );
    let r = f.check(false);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert_has(
        &r,
        "docs/adr/0001-x.md: the status line changed to 'Accepted' without a commit.",
    );
    assert_lacks(&r, "a new ADR must be 'Proposed'");
}

#[test]
fn without_a_commit_there_is_nothing_to_compare_against() {
    let f = Fixture::new();
    f.git(&["init", "-q"]);
    f.write(
        "docs/adr/0001-x.md",
        &RECORD.replace("Proposed", "Accepted"),
    );
    let r = f.check(false);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_has(&r, "no commit yet, so there is nothing to compare against.");
}

#[test]
fn outside_a_git_repository_the_status_guard_says_why_it_is_skipped() {
    let f = Fixture::new();
    f.write(
        "docs/adr/0001-x.md",
        &RECORD.replace("Proposed", "Accepted"),
    );
    let r = f.check(false);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_has(
        &r,
        "not a git repository, so there is no history to compare against.",
    );
    assert_lacks(&r, "no commit yet");
}

#[test]
fn an_index_that_cannot_be_read_stops_the_status_guard() {
    let f = Fixture::new();
    f.write(
        "docs/adr/0001-x.md",
        &RECORD.replace("Proposed", "Accepted"),
    );
    f.commit_base();
    fs::write(f.path(".git/index"), "not an index").unwrap();
    let r = f.check(false);
    assert_eq!(r.code, Some(2), "{}", r.out);
    // The guard's own read fails, before the reference scan gets to it.
    assert_has(&r, "the status guard failed (git ls-files)");
    assert_lacks(&r, "a new ADR must be 'Proposed'");
}

#[test]
fn a_status_moved_without_a_commit_fails_and_prose_or_a_withdrawal_does_not() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    f.write(
        "docs/adr/0002-y.md",
        &RECORD.replace("Proposed", "Accepted"),
    );
    f.commit_base();
    assert_eq!(
        f.check(true).code,
        Some(0),
        "a committed Accepted status passes"
    );

    f.write(
        "docs/adr/0001-x.md",
        &RECORD.replace("Proposed", "Accepted"),
    );
    let moved = f.check(false);
    assert_eq!(moved.code, Some(1), "{}", moved.out);
    assert_has(
        &moved,
        "docs/adr/0001-x.md: the status line changed to 'Accepted' without a commit.",
    );
    f.write("docs/adr/0001-x.md", RECORD);

    // Amending an accepted record's prose: only the status line is compared.
    f.write(
        "docs/adr/0002-y.md",
        &RECORD
            .replace("Proposed", "Accepted")
            .replace("short.", "learnt."),
    );
    assert_eq!(f.check(true).code, Some(0));

    // Withdrawing a claim is not making one.
    f.write("docs/adr/0002-y.md", RECORD);
    assert_eq!(f.check(true).code, Some(0));

    f.write(
        "docs/adr/0002-y.md",
        &RECORD.replace("Proposed", "Deprecated"),
    );
    assert_eq!(f.check(false).code, Some(1));
}

#[test]
fn a_crlf_work_tree_copy_of_a_committed_record_is_not_a_status_change() {
    let f = Fixture::new();
    let accepted = RECORD.replace("Proposed", "Accepted");
    f.write("docs/adr/0001-x.md", &accepted);
    f.commit_base();
    // Same content, CRLF line endings: what a Windows checkout or editor leaves.
    f.write("docs/adr/0001-x.md", &accepted.replace('\n', "\r\n"));
    let r = f.check(true);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_lacks(&r, "the status line changed");
}

#[test]
fn no_record_and_no_reference_is_clean() {
    let f = Fixture::new();
    f.write("docs/adr/README.md", "Records go here.\n");
    f.commit_base();
    let r = f.check(true);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_has(&r, "no decision records in docs/adr/ — nothing to check.");
}

// ------------------------------------------------------ dangling references

#[test]
fn a_reference_to_a_missing_record_dangles_and_strict_fails_on_it() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    f.write(
        "src/main.rs",
        "// keep writes owned (ADR-0009)\nfn main() {}\n",
    );
    f.write("docs/guide.md", "See [the record](adr/0003-gone.md).\n");
    // A record links its sibling by bare file name; elsewhere the same text is not a link.
    let sibling = format!(
        "{}Replaces [the old one](0004-gone.md).\n",
        RECORD.replace("ADR-0001: x", "y")
    );
    f.write("docs/adr/0002-y.md", &sibling);
    f.write("docs/other.md", "[a note](0004-gone.md)\n");
    f.commit_base();
    let warn = f.check(false);
    assert_eq!(warn.code, Some(0), "{}", warn.out);
    assert_has(&warn, "3 dangling reference");
    assert_has(&warn, "docs/adr/0002-y.md:8 — 0004-gone.md");
    assert_lacks(&warn, "docs/other.md");
    assert_has(&warn, "src/main.rs:1 — ADR-0009");
    assert_has(&warn, "docs/guide.md:1 — adr/0003-gone.md");
    assert_has(&warn, "in order. (3 advisory warning(s) above)");
    let strict = f.check(true);
    assert_eq!(strict.code, Some(1), "{}", strict.out);
    assert_has(&strict, "error: 3 dangling");
}

#[test]
fn from_a_subdirectory_the_scan_still_covers_the_whole_repository() {
    let f = Fixture::new();
    f.write(
        "docs/adr/0001-x.md",
        &format!("{RECORD}Replaces [the old one](0004-gone.md).\n"),
    );
    f.write("docs/guide.md", "Keep writes owned (ADR-0009).\n");
    f.write("src/main.rs", "fn main() {}\n");
    f.commit_base();
    let strict = f.paula_in(
        &f.path("src"),
        &["--root", "..", "adr", "check", "--strict"],
        None,
    );
    assert_eq!(strict.code, Some(1), "{}", strict.out);
    assert_has(&strict, "error: 2 dangling");
    assert_has(&strict, "docs/guide.md:1 — ADR-0009");
    assert_has(&strict, "docs/adr/0001-x.md:8 — 0004-gone.md");
}

#[test]
fn once_the_last_record_is_deleted_every_reference_left_dangles() {
    let f = Fixture::new();
    f.write("src/x.rs", "// owned writes (ADR-0001)\n");
    f.commit_base();
    let strict = f.check(true);
    assert_eq!(strict.code, Some(1), "{}", strict.out);
    assert_has(&strict, "src/x.rs:1 — ADR-0001");
    assert_eq!(f.check(false).code, Some(0));

    f.write("src/x.rs", "// owned writes\n");
    let clean = f.check(true);
    assert_eq!(clean.code, Some(0), "{}", clean.out);
    assert_has(&clean, "no docs/adr/ directory — nothing to check");
}

#[test]
fn a_colour_forcing_git_config_does_not_hide_a_reference() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    f.write("src/main.rs", "// ADR-0002\n");
    f.commit_base();
    f.git(&["config", "color.ui", "always"]);
    let r = f.check(true);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert_has(&r, "src/main.rs:1 — ADR-0002");
}

#[test]
fn outside_a_git_repository_the_skipped_scan_says_so() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    let r = f.check(true);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_has(&r, "not a git repository — reference scan skipped");

    // A repository git cannot open is not "outside a repository".
    f.write(".git", "gitdir: /nonexistent/paula-test\n");
    let broken = f.check(true);
    assert_eq!(broken.code, Some(2), "{}", broken.out);
    assert_has(&broken, "reference scan failed (git rev-parse)");
}

#[test]
fn a_long_list_of_dangling_references_is_cut_never_the_count() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    let many: Vec<String> = (100..151).map(|i| format!("ADR-{i:04}")).collect();
    f.write("src/many.md", &many.join("\n"));
    f.commit_base();
    let r = f.check(false);
    assert_has(&r, "51 dangling reference");
    assert_has(&r, "src/many.md:50 — ADR-0149");
    assert_lacks(&r, "src/many.md:51 —");
    assert_has(&r, "… and 1 more");
}

#[cfg(unix)]
#[test]
fn a_tracked_file_that_cannot_be_read_is_named_never_a_clean_scan() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    f.write("src/locked.md", "ADR-0009\n");
    f.commit_base();
    fs::set_permissions(f.path("src/locked.md"), fs::Permissions::from_mode(0o000)).unwrap();
    let r = f.check(true);
    fs::set_permissions(f.path("src/locked.md"), fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(r.code, Some(2), "{}", r.out);
    assert!(
        r.stderr
            .contains("src/locked.md: cannot read a tracked file for the reference scan"),
        "{}",
        r.stderr
    );
}

/// A tracked file whose name is not UTF-8 is still scanned. Linux filesystems accept
/// such a name; macOS APFS refuses it, so there the test has nothing to set up and
/// returns early — it runs for real in CI (ubuntu).
#[cfg(unix)]
#[test]
fn a_tracked_file_with_a_non_utf8_name_is_scanned() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    let name = OsStr::from_bytes(b"f\xff.md");
    if fs::write(f.dir.join(name), "ADR-0099\n").is_err() {
        eprintln!("this filesystem refuses non-UTF-8 file names: nothing to test here");
        return;
    }
    f.commit_base();
    let r = f.check(true);
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert_has(&r, "1 dangling reference");
    assert_has(&r, ":1 — ADR-0099");
}

#[test]
fn an_existing_record_a_shared_one_and_an_unscanned_path_are_not_dangling() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    f.write(
        "src/a.ts",
        "// ADR-0001 holds; see docs/adr/0001-x.md\n\
         // per shared ADR-0042, enterprise: ADR-0043, shared [ADR-0044](https://example.invalid)\n",
    );
    f.write(
        "docs/b.md",
        "[upstream](https://example.invalid/org/d/blob/main/docs/adr/0009-y.md)\n",
    );
    f.write("CHANGELOG.md", "- ADR-0005 deleted.\n");
    f.write(
        ".claude/skills/architect/SKILL.md",
        "Template: ADR-0001, ADR-0009.\n",
    );
    f.write("vendor/snap/docs/adr/0007-own.md", RECORD);
    f.write("vendor/snap/notes.md", "ADR-0007 is theirs.\n");
    f.write("fixtures/case.md", "ADR-0099\n");
    f.adr_toml("reference-exclude = [\"./fixtures/\"]");
    f.commit_base();
    let r = f.check(true);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_lacks(&r, "dangling");
    assert_has(&r, "corpus — 1 record(s), 9 words, ≈12 tokens");

    // The prefix list is the repo's: replacing it drops the defaults.
    f.adr_toml("reference-exclude = [\"fixtures\"]\nexternal-prefixes = [\"org\"]");
    let replaced = f.check(false);
    assert_has(&replaced, "3 dangling reference");
    assert_has(&replaced, "src/a.ts:2 — ADR-0042");

    // A prefix is literal text, not a pattern.
    f.write("src/a.ts", "// org.x ADR-0042, orgYx ADR-0043\n");
    f.adr_toml("reference-exclude = [\"fixtures\"]\nexternal-prefixes = [\"org.x\"]");
    let literal = f.check(false);
    assert_has(&literal, "1 dangling reference");
    assert_has(&literal, "src/a.ts:1 — ADR-0043");
}

#[test]
fn a_malformed_adr_table_is_a_violation() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    for bad in [
        "external-prefixes = \"shared\"",
        "external-prefixes = [\" \"]",
        "reference-exclude = [\"\"]",
    ] {
        f.adr_toml(bad);
        assert_eq!(f.check(false).code, Some(1), "{bad}");
    }
    for outside in [
        "../elsewhere",
        "..\\\\elsewhere",
        "fixtures/..",
        ".",
        "./",
        "/abs",
    ] {
        f.adr_toml(&format!("reference-exclude = [\"{outside}\"]"));
        let r = f.check(false);
        assert_eq!(r.code, Some(1), "{outside}: {}", r.out);
        assert_has(&r, "repo-relative path prefixes");
    }
}

#[test]
fn a_scan_that_cannot_run_is_an_error_never_a_clean_result() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    f.commit_base();
    fs::write(f.path(".git/index"), "not an index").unwrap();
    let broken = f.check(true);
    assert_eq!(broken.code, Some(2), "{}", broken.out);
    assert_has(&broken, "reference scan failed (git ls-files)");
}

// ------------------------------------------------------------ retired records

#[test]
fn retired_lists_a_deleted_record_with_its_last_status_and_prints_it_by_number() {
    let f = Fixture::new();
    f.write(
        "docs/adr/0001-old.md",
        "# ADR-0001: Old way\n\n- **Status**: Superseded by ADR-0002\n\n## Context\n\nthe refusal.\n",
    );
    f.write(
        "docs/adr/0002-new.md",
        &RECORD.replace("ADR-0001: x", "ADR-0002: New way"),
    );
    f.write(
        "docs/adr/0003-moved.md",
        &RECORD.replace("ADR-0001: x", "ADR-0003: Moved"),
    );
    f.commit_base();
    f.retire("docs/adr/0001-old.md", "retire the old way");
    // A renamed record keeps its number: not retired.
    f.git(&["mv", "docs/adr/0003-moved.md", "docs/adr/0003-renamed.md"]);
    // Deleted, then restored: a deletion in history, on disk again — not retired.
    f.retire("docs/adr/0002-new.md", "scratch");
    f.git(&["checkout", "-q", "HEAD~1", "--", "docs/adr/0002-new.md"]);
    f.git(&["commit", "-q", "-m", "restore 0002"]);

    let list = f.paula(&["adr", "retired"]);
    assert_eq!(list.code, Some(0), "{}", list.out);
    // `just adr-retired` with no id passes an empty, quoted argument.
    assert_eq!(f.paula(&["adr", "retired", ""]).out, list.out);
    assert_has(&list, "1 retired record(s)");
    assert_has(
        &list,
        "  ADR-0001  Old way\n    status: Superseded by ADR-0002\n    deleted: ",
    );
    assert_has(&list, " — retire the old way");
    assert_lacks(&list, "ADR-0002 ");
    assert_lacks(&list, "ADR-0003");

    let one = f.paula(&["adr", "retired", "1"]);
    assert_eq!(one.code, Some(0), "{}", one.out);
    assert_has(&one, "docs/adr/0001-old.md — deleted in ");
    assert!(
        one.stdout
            .ends_with("- **Status**: Superseded by ADR-0002\n\n## Context\n\nthe refusal.\n"),
        "{}",
        one.out
    );
    assert_eq!(f.paula(&["adr", "retired", "ADR-0001"]).out, one.out);

    let live = f.paula(&["adr", "retired", "0002"]);
    assert_eq!(live.code, Some(0), "{}", live.out);
    assert_has(&live, "ADR-0002 is not retired — read docs/adr/0002-new.md");
    let unknown = f.paula(&["adr", "retired", "0042"]);
    assert_eq!(unknown.code, Some(1), "{}", unknown.out);
    assert_has(&unknown, "no record ADR-0042 was ever deleted");
    let typo = f.paula(&["adr", "retired", "id=0001"]);
    assert_eq!(typo.code, Some(2), "{}", typo.out);
    assert_has(&typo, "adr retired: expected a record number");
}

#[test]
fn retired_reads_the_corpus_dir_however_it_is_spelled() {
    let f = Fixture::new();
    f.write("docs/adr/0001-old.md", RECORD);
    f.write(
        "docs/adr/0002-new.md",
        &RECORD.replace("ADR-0001: x", "ADR-0002: y"),
    );
    f.write("src/main.rs", "fn main() {}\n");
    f.commit_base();
    f.retire("docs/adr/0001-old.md", "retire");

    // From a subdirectory, the root as the caller spells it.
    let nested = f.paula_in(&f.path("src"), &["--root", "..", "adr", "retired"], None);
    assert_eq!(nested.code, Some(0), "{}", nested.out);
    assert_has(&nested, "1 retired record(s) — deleted from docs/adr/");
    // An absolute dir, spelled through any symlink in the temp path (macOS: /var → /private/var).
    let absolute = f.path("docs/adr");
    f.adr_toml(&format!("dir = \"{}\"", absolute.display()));
    let r = f.paula_in(&f.path("src"), &["--root", "..", "adr", "retired"], None);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_has(&r, "1 retired record(s) — deleted from docs/adr/");

    f.adr_toml("dir = \"docs\"");
    assert_eq!(
        f.paula(&["adr", "retired"]).stdout,
        "adr retired: no record has been retired from docs/.\n"
    );
    for not_a_corpus in ["..", "docs/adr/0002-new.md"] {
        f.adr_toml(&format!("dir = \"{not_a_corpus}\""));
        let r = f.paula(&["adr", "retired"]);
        assert_eq!(r.code, Some(2), "{not_a_corpus}: {}", r.out);
    }
}

#[test]
fn retired_still_reads_the_archive_once_the_last_record_and_its_dir_are_gone() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    f.commit_base();
    f.retire("docs/adr/0001-x.md", "retire the last one");
    assert!(!f.path("docs/adr").exists());
    for spelling in [
        "docs/adr".to_owned(),
        f.path("docs/adr").display().to_string(),
    ] {
        f.adr_toml(&format!("dir = \"{spelling}\""));
        let r = f.paula(&["adr", "retired"]);
        assert_eq!(r.code, Some(0), "{spelling}: {}", r.out);
        assert_has(&r, "  ADR-0001  x\n");
        assert!(
            r.stdout
                .ends_with("adr retired: 1 retired record(s) — deleted from docs/adr/, kept in git history; its last version: paula adr retired NNNN.\n"),
            "{spelling}: {}",
            r.out
        );
    }
}

#[test]
fn retired_counts_only_records_deleted_directly_from_the_corpus_dir() {
    // As the oracle: `git log -- <dir>` sees the nested deletion, then the dirname
    // filter keeps it out. A subdirectory holds no records of this corpus.
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    f.write("docs/adr/sub/0005-nested.md", RECORD);
    f.commit_base();
    f.retire("docs/adr/sub/0005-nested.md", "drop the nested one");
    let r = f.paula(&["adr", "retired"]);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_has(&r, "no record has been retired from docs/adr/.");
}

#[test]
fn retired_names_git_show_when_a_deleted_version_cannot_be_read() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    f.write("docs/adr/0002-y.md", RECORD);
    f.commit_base();
    let blob = f.git_stdout(&["rev-parse", "HEAD:docs/adr/0001-x.md"]);
    f.retire("docs/adr/0001-x.md", "retire");
    let (dir, file) = blob.split_at(2);
    fs::remove_file(f.path(&format!(".git/objects/{dir}/{file}"))).unwrap();
    let r = f.paula(&["adr", "retired"]);
    assert_eq!(r.code, Some(2), "{}", r.out);
    assert_has(&r, "reading retired records failed (git show)");
}

#[test]
fn retired_lists_a_deletion_whose_author_date_is_malformed() {
    // A timestamp past any date: git prints 1970-01-01; paula says it does not know.
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    f.write("docs/adr/0002-y.md", RECORD);
    f.commit_base();
    f.git(&["rm", "-q", "docs/adr/0001-x.md"]);
    let tree = f.git_stdout(&["write-tree"]);
    let parent = f.git_stdout(&["rev-parse", "HEAD"]);
    f.write(
        "broken-commit",
        &format!(
            "tree {tree}\nparent {parent}\nauthor t <t@example.invalid> 99999999999999999999 +0000\n\
             committer t <t@example.invalid> 1600000000 +0000\n\nretire with a broken date\n"
        ),
    );
    let commit = f.git_stdout(&[
        "hash-object",
        "-t",
        "commit",
        "-w",
        "--literally",
        "broken-commit",
    ]);
    f.git(&["update-ref", "HEAD", &commit]);
    let r = f.paula(&["adr", "retired"]);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_has(&r, "1 retired record(s)");
    assert_has(&r, "unknown date — retire with a broken date");
}

#[test]
fn retired_with_nothing_retired_says_so_and_exits_0() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    f.git(&["init", "-q"]);
    let unborn = f.paula(&["adr", "retired"]);
    assert_eq!(unborn.code, Some(0), "{}", unborn.out);
    assert_has(&unborn, "no commit yet — no record has been retired");
    f.commit_base();
    let r = f.paula(&["adr", "retired"]);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_has(&r, "no record has been retired from docs/adr/");
}

#[test]
fn retired_outside_a_git_repository_says_so() {
    let f = Fixture::new();
    f.write("docs/adr/0001-x.md", RECORD);
    let r = f.paula(&["adr", "retired"]);
    assert_eq!(r.code, Some(0), "{}", r.out);
    assert_has(
        &r,
        "not a git repository — no history to read retired records from",
    );
}
