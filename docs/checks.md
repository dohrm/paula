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
infrastructure crate or a non-core workspace member, and when an exception
matches nothing.

Dependencies point inward, so the domain survives a change of database,
framework or transport. Each core package is resolved alone, so a feature an
adapter enables cannot hide behind a clean core. A stale exception fails so a
tolerated hole never outlives its cause.
