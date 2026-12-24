# Rules engine — implementation plan

**Status** — In progress. Phase 1 is done: the old harness passes all three tasks, three
times each (guildhall, branch `bench/first-slice`). The ADR and PRD contracts of the previous plan are delivered
([command reference](../README.md#commands)). Phase 2 is done: `paula check`,
`paula explain` and `--json` on both. An export of the document schemas waits for a user.
The checks of phase 3 are done: `paula arch typescript`, `paula rust check`, and every Node
check in Guildhall's `just check` has its port. The scripts themselves remain to be removed.

**Goal** — A coding agent stops reading the rules a command can verify. It meets a rule
when paula fails, with the why and the fix. Guildhall, a real product built by an
agent under this harness, is the test bench.

**Constrained by** — [ADR-0004](./adr/0004-paula-is-the-only-rules-engine.md). Exit codes
and existing commands stay compatible. A check is added only when Guildhall needs it or
when it lets prose go.

## Phase 1 — Measure the current harness

- Pin the claude-rules revision that serves as the baseline.
- Freeze three Guildhall tasks with their acceptance tests: create a convention, publish
  a session, book the last seat under concurrent requests.
- Run each task three times with the baseline. Record tokens, violations, rework, outcome.

**Exit criteria** — Results are stored with the model, the harness revision and the
starting commit, and a second person can replay a run.

## Phase 2 — One command, rules on demand

- `paula check` runs every check the repository declares and ends with one verdict. A
  check that had nothing to verify says so, instead of reading as a pass.
- `paula explain <rule>` prints the why, an example and the fix.
- `--json` on both, behind an adapter: the core stays free of `serde_json`.

**Exit criteria** — Paula's own `just self` is one `paula check`. Every rule named in a
failure can be explained.

## Phase 3 — Architecture checks for Guildhall's stacks

- `paula arch` covers React by driving dependency-cruiser, then the Rust rules clippy
  cannot see, by value in the claude-rules inventory.
- Port the remaining Node scripts Guildhall uses, with their test cases as the oracle.

**Exit criteria** — Same verdicts as each script on its cases, then the script is gone.

## Phase 4 — Remove the prose and compare

- Drop covered prose from the Rust, React and hexagonal rules first.
- Replay the three tasks with the same model. Fewer tokens without a worse outcome keeps
  the change. Otherwise the prose returns.

**Exit criteria** — A published comparison, and a decision on the next capabilities.

## Out of scope

Go, Python and Godot checks. Guildhall's remaining capabilities.
