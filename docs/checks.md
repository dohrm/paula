# Why each check exists

Each section is one rule: why it exists, an example, the fix. A red check can then be
fixed, or argued with, without reading the code. paula's messages name the rule, and
`paula explain <rule>` prints its section from the binary; the rule is the section's
heading, lowercase and hyphenated.

A repository that adopts the Rust source rules with violations already in place declares
their number under `[module.known-violations]`. One more fails; one fewer fails too, until
the number is lowered. Never raise it: fix what is new.

## ADR lifecycle

`paula adr check` fails when a record has no known status, when a new record is
anything other than `Proposed`, or when an existing record's status line moved
away from `Proposed` without being committed by itself first.

An ADR is where a decision stops being an opinion. An agent can research,
argue and write one, but declaring it settled is a human's act, and a commit is
the one signal an agent does not produce on its own. Amending an accepted
record's prose stays green; so does moving a status back to `Proposed`, since
withdrawing a claim is not making one.

### Example

An agent writes `docs/adr/0007-queue.md` with `- **Status**: Accepted`, and nobody has
committed it: red. The same file with `- **Status**: Proposed` is green.

### Fix

Put the status back to `Proposed` and leave the decision to a human, who accepts the
record by changing its status line and committing it. An unknown status becomes one the
message lists. Never commit an acceptance on the human's behalf to turn the check green.

## ADR format

A reader should find the decision and its cost in predictable places.
`paula adr check --format` requires a unique four-digit filename prefix,
a lowercase hyphenated slug and a matching `# ADR-NNNN: <title>`
(`# ADR-NNNN — <title>` passes too). Put
`- **Status**: Proposed` and `- **Date**: YYYY-MM-DD` after the title.
Existing status qualifiers remain valid. Supply nonempty H2 sections in
the order shown by `paula adr schema`. Add Implemented last, if relevant.
The check does not judge the quality of an argument.

`paula adr new` uses today's UTC date and allocates above the highest
number on disk, in the index or in the configured directory anywhere in
the ancestry of HEAD. Deleted IDs remain reserved. A shallow clone cannot
establish this maximum. Fetch full history first. Without a commit only
local names are available. Other branches, clones and former directory
names are outside this guarantee.

### Example

```markdown
# ADR-0007: Queue outgoing mail

- **Status**: Proposed
- **Date**: 2026-01-31
```

This header is green in `docs/adr/0007-queue-outgoing-mail.md`, followed by the four
sections. The title `# Queue outgoing mail` is red.

### Fix

Start from `paula adr new <title>`, or compare the record with `paula adr template`, then
fill each section with prose. For a duplicate number, renumber the newer record, its
title included.

## ADR budget

A record over the word ceiling (`adr.unit-ceiling`, 600 by default) or with a
second-level section outside Context, Decision, Consequences, Alternatives
considered and Implemented gets a warning, an error under `--strict`.

A decision log nobody reads decides nothing. Past the ceiling a record usually
holds two decisions or describes the thing instead of why it was chosen; an
invented section is an overflow valve. Split the record or move the
description out — never compress the reasoning.

### Example

An 850-word record that chooses a database, then lists every column of its schema: the
choice belongs there, the columns do not. `## Rollout plan` is an invented section.

### Fix

Two decisions become two records. A schema goes to the data model, screen behavior to the
experience contract, sequencing to the plan. An amendment is a dated note under the
section it corrects.

## Dangling references

A reference to a record that is not in the corpus — `ADR-NNNN`, or a link to
`adr/NNNN-*.md` — in a tracked file is a warning, an error under `--strict`.

A deleted record lives in git history (`paula adr retired`), not in the tree. A
comment that points at a missing file explains nothing: state the invariant it
protects instead. Another repository's record is qualified
(`shared ADR-NNNN`); a path that is not a reference goes in
`adr.reference-exclude`.

### Example

`// see ADR-0012` in a source file, after `0012-*.md` was deleted.

### Fix

Read the old record with `paula adr retired 0012`, then replace the reference with the
invariant it protected (`// one writer at a time: the file has no lock`), or point to the
record that took over.

## Document structure

`paula docs check` fails on facts: an index link to a unit that does not exist,
a unit no index links to, an experience contract missing its metadata or a
behavior section, a contract reference that does not resolve.

A document that must grow is a directory of units plus a compacted index. The
index is the only way in: a unit it does not carry is invisible, and a link it
carries to nothing is a promise the repository does not keep.

### Example

`docs/plan/02-search.md` exists and `docs/PLAN.md` never links to it: red.

### Fix

Add the missing unit's line to the index, or remove the link whose unit is gone. For an
experience contract, supply the field or the section the message names, and correct a
reference that does not resolve.

## PRD format

`paula prd check --format` requires a product title, the ordered H2s in
`paula prd schema` and at least one capability. Each capability has a
two-digit ID, name, purpose, status and story list in a five-column pipe
table. Use Not started, In progress or Shipped with a calendar date.
The check verifies the date format, not a human's approval.

Use either linked files or inline blocks. A linked row starts with
`[01](./prd/01-seats.md)` and its file starts with `# 01 — Seats`. For
inline capabilities use a plain `01` and a matching `### 01 — Seats`
under Capabilities after the table. Include an introduction explaining
who benefits. Follow it with the sections in `paula prd template capability`,
using H4 instead of H2 inside an inline block. Fenced examples and comments
alone do not fill a required section.

Start each story with its ID, for example `- **US-01** — Reserve a seat.`.
The index lists IDs such as `US-01, US-03` or ranges such as `US-01–03`.
Each ID belongs to exactly one capability and must agree with the index.
Leading zeros do not make a new ID.

`paula prd new --capability` appends a linked row and reserves the next
story number across the current PRD. It leaves the purpose blank for the
author. Resolve stale references and split inline units before appending.
The inline capability count participates in split warnings under
`prd check --format`. The legacy `docs check` uses the line threshold only.

### Example

```markdown
| [01](./prd/01-seats.md) | Seats | Book a place | In progress | US-01–03 |
```

This row is red when `prd/01-seats.md` defines only US-01 and US-02.

### Fix

Make the index and the capability agree: same ID, same name, same stories. See the
expected shape with `paula prd schema` and `paula prd template capability`.

## Document budgets

An index over one screen, a unit over its ceiling, a single-file PRD or PLAN
past its split threshold and a `(continued)`-style heading are warnings, errors
under `--strict`. The thresholds are defaults that `[docs]` in `paula.toml`
moves, and every moved one is printed.

Growth should add a file, never lengthen an existing one. An index past a
screen is storing facts that belong in a unit; an oversized unit is two units,
or carries a description that belongs to another document.

### Example

`docs/PLAN.md` holds seven `## Phase` headings in one file: past the split threshold.

### Fix

Move each phase or capability to its own file and keep one line for it in the index. Merge
a `(continued)` section into a unit of its own. Raise a budget in `paula.toml` only when
the document is right and the default is wrong for this repository.

## Hexagonal boundaries

`paula arch rust` fails when a declared core package reaches a forbidden
infrastructure crate or a non-core workspace member, and when an exception matches
nothing.

Dependencies point inward, so the domain survives a change of database,
framework or transport. Each core package is resolved alone, so a feature an
adapter enables cannot hide behind a clean core. A stale exception fails so a
tolerated hole never outlives its cause.

A wire feature may bring in a crate the core could not otherwise reach. A mix may
not: with `full = ["openapi", "dep:sqlx"]`, a default build compiles sqlx although
neither the core nor `openapi` alone does. The check resolves the package without
its wire features, with them alone, then with everything on, and fails on what
only the last one reaches.

Known limit ([#4](https://github.com/dohrm/paula/issues/4)): under Cargo's resolver 2,
when a mix of features changes a package used both by the core and by a build script,
the check can miss a crate added to the build script only, or report a path that does
not exist.

### Example

`domain` depends on `sqlx` to derive `FromRow` on an entity: `domain reaches sqlx`.

### Fix

Declare a trait in the core that says what it needs, implement it in an adapter package
that depends on the crate, and map between the row and the entity there. Read the path in
the message: the crate may come in through a dependency's default features. A stale
exception is deleted from `paula.toml`. An exception for a real hole needs a `reason`, and
is a human's call.

## Web and database apart

`paula arch rust` fails when one package outside the core declares both a web framework
and a database driver.

A package that has both can write its SQL inside a request handler while the core
stays clean. Once split, the query has to cross a port of the core. Only what the
package's own code can call counts: its direct dependencies, optional ones included,
but neither build nor dev ones. The package that wires the adapters reaches both sides
through them, so it passes. This rule has no exception, and it does not judge the
shape of the port.

### Example

`api` declares `axum` and `sqlx`, and a handler runs `sqlx::query(..)` itself.

### Fix

Move the queries to a package of their own that implements a port of the core, and drop the
driver from the web package. A small binary package depends on both and wires them.

## No cross feature

`paula arch typescript` reads the imports of a portal laid out as
`src/{ui,layouts,core,features,pages}`, type-only ones included. It fails when a file
under `features/<a>/` imports one under `features/<b>/`.

Deleting a feature is deleting its directory. An import between two features ends that,
and the first one is followed by the one that closes the cycle.

### Example

`src/features/billing/logic/who.ts` imports `../../users/api` to show who is signed in.

### Fix

Let each feature fetch what it shows: the query cache already shares the response. Move
what is not business knowledge down, to `ui/` or `core/`. A screen that shows both
features is a page, which may import both.

## UI imports no feature

`paula arch typescript` fails when a file under `src/ui/` imports a feature or a page.

`ui/` is the design system: visual, with no business knowledge. A button that knows about
invoices can only be used where invoices are.

### Example

`src/ui/invoice-count.tsx` calls `listInvoices` from `features/billing/api`.

### Fix

Pass the data in as props, or move the component to the `components/` of the feature it
knows about.

## Core imports no feature

`paula arch typescript` fails when a file under `src/core/` imports a feature or a page.

`core/` is what every feature consumes: session, locale, transport. When it imports one
feature, all the others depend on that feature through it.

### Example

`src/core/user.ts` reads the current user from `features/users/api`.

### Fix

If every feature needs it, it belongs to `core/`: move it there and let the feature import
it. If one feature needs it, it stays in that feature.

## Generated client in feature api

`paula arch typescript` fails when a file imports `src/api/generated/` from outside a
feature's `api/`, `core/` or `config/`. A type-only import counts.

A feature's `api/` is its one boundary with the backend. When components import the
generated client directly, a change of contract reaches every screen.

### Example

`src/features/billing/components/total.ts` has
`import type { Invoice } from '@/api/generated/types.gen'`.

### Fix

Re-export what the feature uses from its `api/`, types included, and import it from there:
`export type { Invoice } from '@/api/generated/types.gen'`.

## Local import resolves

`paula arch typescript` fails on an import starting with `.`, `@/` or `~/` that leads to
no file.

An import the check cannot resolve is one it cannot judge: a green over it would have
checked nothing.

### Example

`import { Button } from '@/ui/button'`, with no `@/*` alias in `tsconfig.json`.

### Fix

Declare the alias under `compilerOptions.paths` in the module's `tsconfig.json`, where
Vite's own alias is not visible. For a generated file, generate it before the check.

## Unit tests in their own file

`paula rust check` reads the source of every package of a `lang = "rust"` module. It fails
on a module with a body under `#[cfg(test)]`, whatever its name, `cfg(any(test, ..))`
included.

An agent editing `foo.rs` then reads the logic without paying for its tests, finds them at
a predictable path, and a diff keeps the two apart.

### Example

`src/fare.rs` ends with `#[cfg(test)] mod tests { .. }`.

### Fix

Leave `#[cfg(test)] mod tests;` as the last item of `src/fare.rs` and move the body to
`src/fare/tests.rs`. `use super::*;` keeps working, private items included. For
`src/lib.rs` the file is `src/tests.rs`.

## One integration test crate

`paula rust check` fails on an integration test target other than `tests/it/main.rs`,
found on disk or declared as `[[test]]`.

Cargo links every file directly under `tests/` as a separate crate. Many files multiply
link time, and share helpers badly.

### Example

`tests/api.rs` and `tests/login.rs`: two crates.

### Fix

Move them to `tests/it/api.rs` and `tests/it/login.rs`, and declare both in
`tests/it/main.rs`: `mod api;`, `mod login;`. Shared helpers become one more module.

## Instrument skips all

`paula rust check` fails on `#[instrument]` or `#[tracing::instrument]` without `skip_all`,
behind `cfg_attr` too.

By default the attribute records every argument with `Debug`. A password added to a
signature later ends up in the logs with no change to the logging code. `skip(..)` has the
same flaw: it lists what is known today.

### Example

`#[instrument(skip(pool))] async fn login(pool: &Pool, form: LoginForm)` logs the form.

### Fix

`#[instrument(skip_all, fields(user_id = %form.user_id))]`: name what is worth logging.

## No catch-all error

`paula rust check` fails on a variant `Other` holding only text, in an enum that derives
`Error` or whose name ends with `Error`.

A caller cannot match on a sentence. Once the variant exists every new failure goes there,
and the type stops saying what can go wrong.

### Example

`enum StoreError { NotFound(Id), Other(String) }`, built with
`StoreError::Other(format!("timeout after {n}s"))`.

### Fix

Name what failed: `Timeout { seconds: u64 }`, with the sentence in its `#[error("..")]`.
For the error of a library, wrap the error itself with `#[from]` or `#[source]`, not its
text.

Known limit of the source rules: code produced by a macro is not seen.
