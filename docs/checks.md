# Why each check exists

paula's messages point here. Each section is the reason behind one rule, so a
red check can be fixed — or argued with — without reading the code.

## ADR lifecycle

`paula adr check` fails when a record has no known status, when a new record is
anything other than `Proposed`, or when an existing record's status line moved
away from `Proposed` without being committed by itself first.

An ADR is where a decision stops being an opinion. An agent can research,
argue and write one, but declaring it settled is a human's act, and a commit is
the one signal an agent does not produce on its own. Amending an accepted
record's prose stays green; so does moving a status back to `Proposed`, since
withdrawing a claim is not making one.

## ADR format

A reader should find the decision and its cost in predictable places.
`paula adr check --format` requires a unique four-digit filename prefix,
a lowercase hyphenated slug and a matching `# ADR-NNNN: <title>`. Put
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

## ADR budget

A record over the word ceiling (`adr.unit-ceiling`, 600 by default) or with a
second-level section outside Context, Decision, Consequences, Alternatives
considered and Implemented gets a warning, an error under `--strict`.

A decision log nobody reads decides nothing. Past the ceiling a record usually
holds two decisions or describes the thing instead of why it was chosen; an
invented section is an overflow valve. Split the record or move the
description out — never compress the reasoning.

## Dangling references

A reference to a record that is not in the corpus — `ADR-NNNN`, or a link to
`adr/NNNN-*.md` — in a tracked file is a warning, an error under `--strict`.

A deleted record lives in git history (`paula adr retired`), not in the tree. A
comment that points at a missing file explains nothing: state the invariant it
protects instead. Another repository's record is qualified
(`shared ADR-NNNN`); a path that is not a reference goes in
`adr.reference-exclude`.

## Document structure

`paula docs check` fails on facts: an index link to a unit that does not exist,
a unit no index links to, an experience contract missing its metadata or a
behavior section, a contract reference that does not resolve.

A document that must grow is a directory of units plus a compacted index. The
index is the only way in: a unit it does not carry is invisible, and a link it
carries to nothing is a promise the repository does not keep.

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

## Document budgets

An index over one screen, a unit over its ceiling, a single-file PRD or PLAN
past its split threshold and a `(continued)`-style heading are warnings, errors
under `--strict`. The thresholds are defaults that `[docs]` in `paula.toml`
moves, and every moved one is printed.

Growth should add a file, never lengthen an existing one. An index past a
screen is storing facts that belong in a unit; an oversized unit is two units,
or carries a description that belongs to another document.

## Hexagonal boundaries

`paula arch rust` fails when a declared core package reaches a forbidden
infrastructure crate or a non-core workspace member, when an exception matches
nothing, and when one package outside the core declares both a web framework and a
database driver.

Dependencies point inward, so the domain survives a change of database,
framework or transport. Each core package is resolved alone, so a feature an
adapter enables cannot hide behind a clean core. A stale exception fails so a
tolerated hole never outlives its cause.

A wire feature may bring in a crate the core could not otherwise reach. A mix may
not: with `full = ["openapi", "dep:sqlx"]`, a default build compiles sqlx although
neither the core nor `openapi` alone does. The check resolves the package without
its wire features, with them alone, then with everything on, and fails on what
only the last one reaches.

A package that has both can write its SQL inside a request handler while the core
stays clean. Once split, the query has to cross a port of the core. Only what the
package's own code can call counts: its direct dependencies, optional ones included,
but neither build nor dev ones. The package that wires the adapters reaches both sides
through them, so it passes. This rule has no exception, and it does not judge the
shape of the port.

Known limit ([#4](https://github.com/dohrm/paula/issues/4)): under Cargo's resolver 2,
when a mix of features changes a package used both by the core and by a build script,
the check can miss a crate added to the build script only, or report a path that does
not exist.
