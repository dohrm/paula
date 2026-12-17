# Policy & Agent Unified Linting Architecture (paula)

Deterministic architecture checks for a repository: decision records, living
documents, hexagonal boundaries. A check either passes, finds a violation, or says it
cannot answer — it never guesses.

Named after Paula Myo, who never lets a lead go.

## Contract

The stable surface is the command names, the exit codes and `paula.toml`.

| Exit | Meaning |
|---|---|
| 0 | clean |
| 1 | at least one violation |
| 2 | cannot answer (unreadable input, a tool that failed) |

Every command ends with one verdict line starting with its name (`adr check: …`).
Why each rule exists: [docs/checks.md](docs/checks.md).

A repository someone else owns, and no `safe.directory` covers, is refused with exit 2,
as git refuses it ("dubious ownership").

## `paula.toml`

Optional, at the repository root. Without it, conventions apply (`docs/adr`).
Parsing is strict: an unknown key fails.

```toml
version = 1

[adr]
dir = "docs/adr"
unit-ceiling = 600                       # words per record before a warning; "none" lifts it
external-prefixes = ["shared", "enterprise"]   # `shared ADR-0042` names another repo's record
reference-exclude = []                   # repo-relative paths the dangling scan skips

[[module]]
path = "apps/api"
lang = "rust"

[module.hexagonal]
core = ["domain"]                 # workspace packages
wire-features = ["openapi"]
forbid = { extend = ["redis"] }   # extends the built-in list, never replaces it

[[module.hexagonal.exception]]
from = "domain"
to = "serde_json"
reason = "legacy JSON column; tracked in #142"   # refused without a reason

[docs]                            # `paula docs check`; every budget is optional
dir = "docs"
index-ceiling = 500               # words; fallback for a document without its own
plan = { unit-ceiling = 600, split-lines = 400, split-at = 6 }
prd = { index-ceiling = 1500 }    # a budget is a positive integer, or "none"
```

A declared budget is reported as overridden in the check's output. Every default —
dirs, budgets, ADR statuses, forbidden crates — lives in
[`src/config/defaults.toml`](src/config/defaults.toml), embedded in the binary.

## Commands

| Command | Status |
|---|---|
| `paula config check` | available |
| `paula adr check [--strict]` | available, ported from claude-rules `adr-check.mjs` |
| `paula adr retired [NNNN]` | available: records deleted from the corpus, read from git history |
| `paula docs check [--strict]` | available, ported from `docs-check.mjs` + `experience-check.mjs` |
| `paula arch rust` | available, ported from `hexagonal-check.mjs` |

`paula arch rust` resolves each `core` package of a `lang = "rust"` module with a
`[module.hexagonal]` table alone (`cargo tree -p`, run in the module `path`), every
feature on except `wire-features`, over normal and build edges (dev-dependencies are
out), and fails when it reaches a forbidden crate (the built-in list in
[`src/config/defaults.toml`](src/config/defaults.toml), each with its reason, plus
`forbid.extend`) or a non-core workspace member. An `exception` tolerates one
`from` core package → `to` forbidden crate edge and is printed with its reason; an
exception that matches nothing fails, so a hole never outlives its cause. No such
module declared fails too: a green that checked nothing is a lie.

Each V0 port uses the claude-rules script as its oracle: same fixtures, same verdict.

## Demos and benchmarks

`demo/` holds small projects that break one rule each; `just demo` plays them against
the real binary and `just bench` times them. See [demo/README.md](demo/README.md).

## Debugging

`PAULA_LOG` turns on tracing, written to stderr only; stdout and the exit code do
not change. It takes an `EnvFilter` directive:

```bash
PAULA_LOG=debug paula adr check                    # decisions: config, git, scans, cargo
PAULA_LOG=paula::support::git=trace paula adr retired   # one module, per-file detail
```

Unset, paula traces nothing. Nothing is sent over the network or written to a file:
it is a local debugging aid, not usage telemetry.

## Develop

```bash
just check   # fmt, clippy, tests, cargo-deny, cargo-machete
```
