# paula

Deterministic architecture checks for a repository: decision records, living
documents, hexagonal boundaries. A check either passes, finds a violation, or says it
cannot answer — it never guesses.

Named after Paula Myo, who never lets a lead go. The acronym is the joke:
*Policy & Agent Unified Linting Architecture*.

## Contract

The stable surface is the command names, the exit codes and `paula.toml`.

| Exit | Meaning |
|---|---|
| 0 | clean |
| 1 | at least one violation |
| 2 | cannot answer (unreadable input, a tool that failed) |

## `paula.toml`

Optional, at the repository root. Without it, conventions apply (`docs/adr`).
Parsing is strict: an unknown key fails.

```toml
version = 1

[adr]
dir = "docs/adr"

[[module]]
path = "apps/api"
lang = "rust"

[module.hexagonal]
core = ["domain"]                 # workspace packages
wire-features = ["openapi"]
forbid = { extend = ["redis"] }   # extends the built-in list, never replaces it

[[module.hexagonal.exception]]
from = "domain"
to = "uuid"
reason = "IDs serialize at the edge; tracked in #142"   # refused without a reason

[docs]                            # `paula docs check`; every budget is optional
dir = "docs"
index-ceiling = 500               # words; fallback for a document without its own
plan = { unit-ceiling = 600, split-lines = 400, split-at = 6 }
prd = { index-ceiling = 1500 }    # a budget is a positive integer, or "none"
```

A declared budget is reported as overridden in the check's output.

## Commands

| Command | Status |
|---|---|
| `paula config check` | available |
| `paula adr check` | V0, ported from claude-rules `adr-check.mjs` |
| `paula docs check [--strict]` | available, ported from `docs-check.mjs` + `experience-check.mjs` |
| `paula arch rust` | V0, ported from `hexagonal-check.mjs` |

Each V0 port uses the claude-rules script as its oracle: same fixtures, same verdict.

## Develop

```bash
just check   # fmt, clippy, tests, cargo-deny, cargo-machete
```
