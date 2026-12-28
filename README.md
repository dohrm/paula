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

Checks end with a verdict starting with the command name (`adr check: …`).
Successful template exports and `paula explain` write only their text to stdout.
A failure names its rule; `paula explain <rule>` prints why it exists, an example and
the fix. All of them: [docs/checks.md](docs/checks.md).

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

[module.known-violations]         # `paula rust check`: debt held when the rule was adopted
unit-tests-in-their-own-file = 12

[[module]]
path = "apps/web"
lang = "typescript"
layout = "portal-flat"            # src/{ui,layouts,core,features,pages}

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
| `paula check [--strict] [--json]` | every check below the repository gives something to verify, ADR and PRD formats included, with one verdict |
| `paula explain [<rule>] [--json]` | why a rule exists, an example and the fix; the list of rules without one |
| `paula adr check [--strict] [--format]` | available, ported from claude-rules `adr-check.mjs` |
| `paula adr schema`, `paula prd schema` | show the effective document contracts |
| `paula adr template`, `paula prd template [index\|capability]` | export a Markdown skeleton |
| `paula adr new <title>` | create a numbered proposal |
| `paula prd new [--capability] <title>` | create a PRD or append a new capability |
| `paula prd check [--strict] [--format]` | check just the PRD |
| `paula adr retired [NNNN]` | available: records deleted from the corpus, read from git history |
| `paula docs check [--strict]` | available, ported from `docs-check.mjs` + `experience-check.mjs` |
| `paula arch rust` | available, ported from `hexagonal-check.mjs` |
| `paula rust check` | what clippy does not check in a Rust module's source: test layout, `skip_all`, no catch-all error |
| `paula arch typescript` | available, ported from `dependency-cruiser.cjs` and `local-bin.sh` |

`paula arch rust` resolves each `core` package of a `lang = "rust"` module with a
`[module.hexagonal]` table alone (`cargo tree -p`, run in the module `path`), every
feature on except `wire-features`, over normal and build edges (dev-dependencies are
out), and fails when it reaches a forbidden crate (the built-in list in
[`src/config/defaults.toml`](src/config/defaults.toml), each with its reason, plus
`forbid.extend`) or a non-core workspace member. It also fails when a package outside
the core declares both a web framework and a database driver. An `exception` tolerates one
`from` core package → `to` forbidden crate edge and is printed with its reason; an
exception that matches nothing fails, so a hole never outlives its cause. No such
module declared fails too: a green that checked nothing is a lie.

`paula rust check` parses the source of every package of each `lang = "rust"` module,
nothing to declare. Hidden directories, `target`, `node_modules` and nested packages
that are not members are left out. A file that does not parse exits 2.

An existing repository rarely starts clean. `[module.known-violations]` declares how many
violations of a source rule a module already holds: `unit-tests-in-their-own-file`,
`one-integration-test-crate`, `instrument-skips-all`, `no-catch-all-error`. The count is
exact. One more fails and lists them all. One fewer fails too, with the number to write:
left too high, it would let the debt come back. Two branches that each fix one from the
same number merge without conflict and leave it one too high; the next run says so.

`paula arch typescript` checks the imports of each `lang = "typescript"` module that
declares `layout = "portal-flat"`. It runs the project's own dependency-cruiser, found in
the `node_modules` of the module or of a parent up to the repository root; paula never
downloads it, and a missing one exits 2. The module needs a `tsconfig.json` and a
TypeScript version dependency-cruiser supports. Paula reads the report, not the exit code:
a run that read no source, or that warns it may have missed some, exits 2.

Each V0 port uses the claude-rules script as its oracle: same fixtures, same verdict.

## JSON output

`paula check --json` and `paula explain --json` write one JSON document to stdout, with
the same exit code as the text. `version` changes when a field is removed or changes
meaning; a new field does not change it, so ignore the ones you do not know.

```json
{
  "version": 1,
  "exit": 1,
  "findings": [],
  "checks": [
    {
      "name": "arch rust",
      "status": "failed",
      "reason": null,
      "findings": [
        {
          "rule": "hexagonal-boundaries",
          "level": "error",
          "message": ".: app reaches sqlx, an infrastructure crate: app → sqlx (a database driver)"
        }
      ]
    }
  ]
}
```

- `status`: `passed`, `failed`, `cannot-answer` or `nothing-to-verify`, whose `reason`
  says why.
- `level`: `error` or `warning`; `--strict` turns every warning into an error.
- `rule`: what `paula explain` takes, or `null` when the check stopped before a rule.
- The top-level `findings` hold what stopped the whole run, an invalid `paula.toml` for
  example; `checks` is then empty.

`paula explain [<rule>] --json` writes `{ "version": 1, "rules": [..] }`, each rule with
its `rule`, `title`, `why`, `example` and `fix`. A mistyped argument is still reported as
text on stderr, with exit 2. `cargo install --no-default-features` builds paula without
`--json` and without `serde_json`.

## Authoring decisions and requirements

Use `schema` to see effective limits and section order. Use `template` to
preview the Markdown without reserving an ID. Only `new` writes documents.
Run these examples from a project root or pass `--root <dir>`.

```bash
paula adr schema
paula adr template
paula adr new "Store fees in cents"
# Fill in the four sections in the new proposal.
paula adr check --format --strict

paula prd schema
paula prd template capability
paula prd new "Parking"
paula prd new --capability "Price a stay"
# Fill in PRD.md, including the Purpose cell, and the linked capability.
paula prd check --format --strict
```

Drafts are deliberately incomplete. `--format` checks structure and content
presence. `--strict` separately promotes warnings. Existing `docs check`
and `adr check` calls retain their behavior. See the [ADR rules](docs/checks.md#adr-format)
and [PRD rules](docs/checks.md#prd-format) for supported Markdown.

Creation requires a directory relative to the selected root, without parent
traversal or symlinks. Paula never stages or commits files. Concurrent Paula
writers share a directory lock. Avoid editing the index during generation.
Paula checks for intervening edits before replacing the index, but other
editors do not participate in its lock. A crash between publishing the unit
and replacing the index can leave an orphan. Recover its row before retrying.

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
