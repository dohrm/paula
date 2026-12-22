# ADR and PRD document contracts — implementation plan

**Status** — Implemented locally for ADRs and PRDs. The JSON adapter remains
a follow-up. See the [command reference](../README.md#commands) for current syntax.

**Goal** — Deliver two built-in contracts in this release. Authors can
discover, generate and validate an ADR or a PRD, including its capability
units. The ADR work goes first. A release with ADRs alone is incomplete.

**Settled** — Paula owns both formats. Keep the existing `[adr]`, `[docs]`
and `[docs.prd]` settings in `paula.toml`, including directories, budgets
and reference settings. Repositories cannot redefine metadata, sections
or lifecycle. No configuration version bump, custom schema language,
automatic migration or generated business content.

## CLI scope

| Command | Result |
|---|---|
| `paula adr schema` | Describe the effective contract and overrides for this root. |
| `paula adr schema --json` | Deferred. Export a versioned description for tools. |
| `paula adr template` | Export reusable Markdown with title, number and date placeholders. |
| `paula adr new "Use PostgreSQL"` | Create one numbered proposal and report its path. |
| `paula adr check --format` | Run existing checks plus the structural checks below. |

| PRD command | Result |
|---|---|
| `paula prd schema` | Describe the index, inline and separate capabilities, story IDs and effective budgets. |
| `paula prd template [index\|capability]` | Export the index by default or a standalone capability. |
| `paula prd new "Reservations"` | Create the initial PRD with an empty capability table. |
| `paula prd new --capability "Registration"` | Add a numbered draft, its first story and its index row. |
| `paula prd check --format` | Check PRD links, budgets, sections, stories and index consistency. |

All commands honor `--root`. Only `new` writes to the repository. Keep
`adr check`, `adr check --strict`, `adr retired` and `docs check` compatible, including
their output and exit codes. A format violation exits 1 even without
`--strict`. Strict mode still promotes budget and reference warnings.

## Implementation decisions

1. **Compatibility.** Opt in with `--format`. Existing strict consumers
   include records that only satisfy the original claude-rules checks.
   Enable the new flag in Paula's own ADR check once the corpus passes. Apply
   PRD format checks to a dedicated fixture. Paula has no product PRD.
2. **Raw exports.** Use an explicit exception to the one-verdict rule
   for successful template exports. Their
   stdout must be usable as-is. Errors keep a prefixed verdict on stderr
   and empty stdout. Keep
   human-readable `schema` and `new` on the existing Report convention.
3. **JSON boundary.** Paula declares its only package as core and forbids
   `serde_json` there. Ship human-readable schema and Markdown first.
   Schedule JSON separately unless a compliant adapter boundary is agreed.
   Do not add a ban exception, hand-roll JSON or restructure the workspace
   just to deliver the first slice.
4. **Draft completeness.** Let `new` create an unfinished proposal. It passes
   the legacy status guard but fails `--format` until the author supplies
   the required content. Likewise, an empty PRD or a new capability with
   an unfinished story fails format validation. Never invent content.

## Phase 1 — Define both contracts and pin compatibility

- Add ordered ADR section descriptors to `src/config/defaults.toml` and
  `defaults.rs`. Keep the legacy matching keywords alongside the canonical
  headings so the original check retains its substring behavior.
- Resolve a small ADR-specific data structure in `src/checks/adr/contract.rs`
  using `Corpus::load` and `Corpus::ceiling`. Carry the contract version,
  filename and title conventions, metadata, allowed statuses, ordered
  sections and effective budget. Keep parsing patterns in Rust.
- Pin the shape from the claude-rules architect template and decision-records
  rule. One record has a four-digit ID, a lowercase hyphenated slug, a matching
  H1 of the form `# ADR-NNNN: <title>`, one Status line and one ISO calendar
  Date line, in that order. Preserve existing status qualifiers.
- Require Context, Decision, Consequences and Alternatives considered in
  that order. Implemented is optional and last. A human judges whether the
  alternatives are meaningful and whether implementation evidence belongs.

- Pin the PRD index and capability headings from the claude-rules PRD
  template in the embedded defaults. Extract the existing PRD budget
  resolution from `src/checks/docs.rs` for both commands. Test directory
  overrides and precedence of document, global and built-in limits.
  Defaults are 500 words for a split index, 750 per capability, 400 lines
  and 8 capabilities for splitting. Preserve `none`. Use the executable
  index limit despite the older writing guidance suggesting 1,000 words.
- Keep the two contracts typed separately. Share helpers only where both
  formats have the same behavior. No generic document registry.

**Exit criteria** — Unit tests cover unique headings, order, required flags,
default 600 words, an overridden ceiling and `none`. Existing fixture verdicts
are unchanged. Use the original Node check as the oracle for legacy behavior
only. Document deliberate extensions separately.

## Phase 2 — Expose the ADR schema and render Markdown

- Extend the existing subcommand enum, name and dispatch in
  `src/checks/adr.rs`. Use the existing top-level ADR route.
- Render the effective schema for humans. Show the difference between
  required and optional sections, the configured directory and budget.
- Share a single Markdown renderer between `template` and `new`. Emit
  `Proposed`, omit Implemented, and leave the four body sections empty.
  Template output is deterministic and never reserves a number.
- Test stdout and stderr separately, including tracing, invalid configuration,
  missing root, custom paths and repeated calls. Assert no filesystem changes.
- For the deferred JSON export, freeze field names, types, version and the
  unlimited-budget representation before release. Test deserialization,
  special characters in paths and parity with the same effective contract.

**Exit criteria** — A captured template is valid standalone Markdown. An
override is visible in the schema. No output leaks file content into tracing.
Track JSON independently until the output and dependency decisions are settled.

## Phase 3 — Validate completed ADRs

- Add a format validator under `src/checks/adr/` and integrate it with the
  current corpus walk. Reuse existing reads, status checks and line-ending
  support. Keep the legacy budget and reference diagnostics intact.
- Check filename, unique ID across the corpus, title agreement, metadata
  cardinality, calendar date, exact H2 names, order and nonempty bodies.
  Ignore fenced examples when interpreting headings. Treat whitespace and
  comment-only bodies as empty. Do not count an H3 as a new ADR section.
- Report the path, line when available, expected form and a link to the
  new section of `docs/checks.md`. Preserve the single final verdict.
- Add binary tests in `tests/it/adr_format.rs` using the shared fixture.
  Cover a status-only file, duplicate IDs, wrong order, extra and missing
  sections, invalid leap day, CRLF, fenced examples, qualifiers and optional
  Implemented. Prove the same incomplete input retains its legacy verdict.

**Exit criteria** — The three current Paula ADRs pass the new check. A filled
template passes. Removing each required part in turn fails for the intended
reason. Existing checks still pass unchanged.

## Phase 4 — Create ADR proposals without losing data

- Validate the title before writing. Reject blank, multiline and control
  characters. Preserve the display title, derive a safe lowercase slug and
  test punctuation, accents and input without usable characters. Propose
  UTC for the date and inject a fixed date into renderer tests.
- Scope writes to the selected root. Refuse escaping paths and symlink
  components for creation, even where legacy read-only checks permit them.
  Create missing parent directories only after validation.
- Start at 0001. Allocate one above the highest number in the working tree,
  index and Git trees reachable from HEAD under the configured ADR directory.
  Include untracked records and staged or unstaged deletions. Reuse gix,
  repository trust checks and directory tree caching. Inspect distinct
  directory trees without loading record bodies. The deletion walk used by
  `retired` skips merge commits and cannot by itself prove a number is unused.
- Outside Git or before the first commit, use available local names and
  disclose the limited scope. Refuse shallow or unreadable history with exit 2.
  Do not claim uniqueness across unrelated clones or other branches.
- Serialize allocation and creation per corpus across cooperating processes.
  Rescan under the lock. Use exclusive creation, never overwrite, and clean
  up a failed write only when this invocation owns the partial file. Never
  stage, commit or edit another record.
- Distinguish invalid inputs, duplicate IDs and exhausted numbering (exit 1)
  from unavailable history and filesystem failures (exit 2). Explain recovery.

**Exit criteria** — Real temporary repositories cover first use, custom
directories, deletion of the highest ID, merge history, shallow clones,
9999, collisions and two simultaneous requests with different titles.
Verify no overwritten files, duplicate successful allocations or Git index
changes. A generated proposal passes after its required sections are filled.

## Phase 5 — Deliver the PRD workflow

### Read and export

- Register `prd` in `src/cli.rs` and `src/main.rs`. Put its commands in
  `src/checks/prd.rs`. Reuse the PRD-only portion of the existing docs
  walk. Leave PLAN and experience diagnostics with `docs check`.
- Expose the effective contract and both Markdown templates using the
  export conventions from phase 2. Use the same renderers for creation.
- Support a single PRD with inline capabilities and a split index with
  one file per capability. Generate split units by default so adding a
  capability never requires rewriting existing prose.

### Check the structure

- Require a product title and the ordered sections Problem, Solution,
  Target User, Capabilities, Success Criteria, Out of Scope and Additional
  Notes. Check that the capability table identifies the number, name,
  actor and purpose, status and story references. Accept the
  `Purpose` heading. Allow `Not started`, `In progress` and `Shipped`
  with a calendar date. Never infer or set delivery from Git history.
- Match each numbered table row to one inline `### NN — Name` block or
  one linked `prd/NN-slug.md` file with a matching H1. Require an actor
  and purpose introduction, User Stories, Behavior decisions and Out of
  scope for this capability. Use H4 sections inside inline blocks and H2
  in files. Check presence and content. Leave prose quality to review.
- Parse numeric story IDs globally, treating US-1 and US-01 as the same
  ID. Expand the documented list and range forms, including
  `US-01–02`. Compare each row to its own stories. Reject duplicate IDs,
  wrong ownership, missing links and orphan units with file and line.
- Keep existing `docs check` behavior. In format mode count inline
  capabilities, ignoring fenced examples. Warn above either configured
  split threshold and promote warnings under `--strict`. A missing PRD
  fails an explicit `prd check --format` with guidance to run `prd new`.

### Write without damaging the index

- Resolve all paths under `[docs].dir`. Apply phase 4 write protections.
  Create `PRD.md` exclusively. For a new capability, lock the corpus,
  allocate the next free number above the maximum and the next global
  story ID, then render the draft and a linked `Not started` row.
- Prepare and validate the edit before publication. Preserve unrelated
  text, line endings and existing statuses. Refuse ambiguous tables,
  mixed layouts, inline migrations and concurrent index edits. Report
  collisions or invalid inputs as exit 1 and filesystem failures as 2.
- Publish the new unit exclusively, then atomically replace the index.
  On ordinary failure remove only the unit created by this invocation.
  A crash between writes may leave an orphan. Detect it on the next run
  and explain recovery without overwriting user work.

### Acceptance

- Add binary tests in `tests/it/prd.rs` for both layouts, output streams,
  numbering gaps, duplicate stories, invalid statuses, stale ranges,
  threshold boundaries, overrides, failed updates and concurrent creation.
- Replay a small local reservation example.
  Its missing per-capability scope must pass legacy checks and fail format
  checks. Complete the fixture and require both checks to pass.

**Exit criteria** — Create a PRD, add two capabilities, complete them and
pass strict format validation. Move a story into the wrong capability and
assert a targeted failure. Verify unchanged index bytes on refused edits.

## Phase 6 — Demonstrate and release both formats

- Extend the temporary parking demo with creation, failed draft validation,
  completion and successful strict validation. Never mutate the source demo.
- Add the PRD workflow to a temporary demo project. Show a stale story
  range, its correction and a successful `prd check --format --strict`.
- Document command examples, compatibility, numbering scope and diagnostics
  in README.md and docs/checks.md. Add `--format` to the ADR invocation in
  `just self` while keeping `--strict`. Keep write tests in temporary roots.
- Run `just demo`, `just bench` and a fresh `just check`. Verify nonzero test
  counts. Compare history-walk cost on a long history with few ADR changes.
  Explain any new dependency in the introducing commit.

**Done** — Consumers can discover both contracts, export all three templates,
create and complete an ADR and a multi-capability PRD, then validate both
offline. No dependency on an installed claude-rules kit, a Git executable at runtime or a model.
The JSON export remains a separately tracked follow-up if deferred.
