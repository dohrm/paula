# Demos

Small, self-contained projects played against the real `paula` binary, Cargo and a
throwaway Git repository (`tests/it/demo.rs`). Offline: path dependencies only,
plus the npm packages of `portal`, installed once by `just portal-tools`.

| Project | Shows |
|---|---|
| `rust/parking` | A clean Rust app: every check green, then the ADR lifecycle (status moved without a commit, a retired record leaving a dangling reference, `adr retired`). |
| `rust/stock` | A working app whose core depends on its storage adapter: `arch rust` exits 1; with a broken manifest, 2. |
| `rust/ledger` | Source conventions: inline tests, two integration crates and a catch-all error, then the same code in order. |
| `portal` | A React portal's module map: clean, then a feature importing another one; `arch typescript` drives the project's own dependency-cruiser. |
| `editorial` | Document budgets: advisory by default, failing under `--strict`; a broken index link. |
| `config-typo` | A mistyped `paula.toml` key and the diagnostic it gets. |

- `just demo` prints each scenario with paula's real output.
- `just bench` runs them in release and prints the median of 11 runs after a warm-up.
- They also run in `just check`, so an exit code or a diagnostic that drifts fails CI.

The parking demo also creates a proposal, checks its incomplete sections and
fills them. The editorial demo builds a PRD with two capabilities, breaks a
story range and repairs it. Setup writes run once per temporary repository.
Only the read-only checks repeat during timing.

A new rule ships with a scenario here: the smallest project that breaks it, the exit
code, and the line of the diagnostic a human or an agent acts on.
