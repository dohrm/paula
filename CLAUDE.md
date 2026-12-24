# paula — agent instructions

paula is a Rust CLI of deterministic architecture checks. Its stable contract is the
command names, the exit codes (`paula::exit`: 0 clean, 1 violation, 2 cannot answer)
and `paula.toml`. Decisions in force: `docs/adr/`. Artifacts are written in English.

## Done means

`just check` green after a fresh run: fmt, clippy (restriction lints), tests,
cargo-deny, cargo-machete, secret-scan, and **paula checking itself** (`just self`).
Never bypass a gate: no `#[ignore]`, no weakened assertion, no bare `#[allow]` (a
real invariant keeps `#[allow(..., reason = "...")]`).

## Rust discipline

- No `unwrap` / `expect` / `panic!` / `&s[i..j]` outside tests (clippy enforces).
  Text is processed with `find`, `split`, `char_indices`, `get(..)`.
- Errors: one `thiserror` enum per module boundary, variants named after what failed,
  no `Other(String)`. Messages name the file and say what to do.
- Functions ≤ 50 lines (hard 100). Exhaustive `match`, no `_` on meaningful variants.
- Plain data and functions; no trait with a single implementation.
- A new dependency needs a reason in the commit message.

## Code layout

- `src/checks/<command>`: one module per command, exposing its clap `Command` and
  `run(root, &Command) -> Report`. A new command is a module there, a variant in
  `src/cli.rs` and one arm in `main`'s match — no trait, no registry.
- `src/report.rs`: the `Report` every check returns, and the exit codes. Every
  command ends with one verdict line prefixed by its name (`adr check:`): stdout
  when clean, stderr otherwise, and that stream is written last. A message names
  its rule (`report::see`), never a claude-rules path a consuming repository does not
  have.
- `src/rules.rs`: the `Rule` enum. Each rule is a section of `docs/checks.md`, embedded
  in the binary for `paula explain`: a why, `### Example`, `### Fix`. No `## ` line
  inside a section, not even in a fenced example.
- `src/json.rs`: `--json`, the only module that uses `serde_json`, behind the `json`
  feature. A check never knows about it: it records each problem as a `Finding` next to
  its text line. The field names are a versioned contract.
- `src/config/`: `paula.toml` (schema, load) and `defaults.toml`, the built-in
  defaults — dirs, budgets, ADR statuses and sections, never-scanned paths, forbidden
  crates. Data goes there (every ban or exemption with its `reason`), embedded with
  `include_str!` and typed in `defaults.rs`; patterns, advice and messages stay in code.
- `src/trace.rs`: `PAULA_LOG` tracing (stderr only, off by default) and the run-level
  event. Instrument with `tracing` where a decision is made: `debug!` for what was
  found, used or skipped and why, `trace!` for per-file detail, a
  `#[tracing::instrument(level = "debug", skip_all)]` span on a scan or walk whose
  duration matters. Never a file's content or the environment; never `println!`
  for diagnostics.
- `src/support/`: what checks share — Markdown, paths, `text.rs` (lines, with the
  recognised line endings in one const), `git.rs` (git read in process
  with the `gix` crate; no `git` binary at run time; a repository git would refuse
  as dubiously owned is refused, exit 2) and `cargo.rs` (the workspace members) and `process.rs` (the
  cargo and dependency-cruiser subprocesses).

## Test layout

- Unit tests: `src/foo/tests.rs`, declared by `#[cfg(test)] mod tests;` as the last
  item of `src/foo.rs`. No inline `mod tests { }`, no `#[path]`.
- Integration tests: one crate, `tests/it/main.rs`, one module per subject. They drive
  the built binary (`env!("CARGO_BIN_EXE_paula")`) on fixture repositories created in
  a temp dir: exit code and output are the contract.
- `main.rs` only parses arguments and calls the library.

## Porting a check from claude-rules

Each V0 check ports a `kit/` script of `github.com/dohrm/claude-rules`. The script is
the **oracle**: port its test cases as integration tests, run both on the same fixtures
while porting, and keep its verdicts and the substance of its messages. A divergence
is either a bug in the port or a deliberate change written in the commit message.
