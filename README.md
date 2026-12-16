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
to = "uuid"
reason = "IDs serialize at the edge; tracked in #142"   # refused without a reason
```

## Commands

| Command | Status |
|---|---|
| `paula config check` | available |
| `paula adr check [--strict]` | available, ported from claude-rules `adr-check.mjs` |
| `paula adr retired [NNNN]` | available: records deleted from the corpus, read from git history |
| `paula docs check` | V0, ported from `docs-check.mjs` + `experience-check.mjs` |
| `paula arch rust` | V0, ported from `hexagonal-check.mjs` |

Each V0 port uses the claude-rules script as its oracle: same fixtures, same verdict.

## Develop

```bash
just check   # fmt, clippy, tests, cargo-deny, cargo-machete
```
