# ADR-0005: One repository for the validator and the agent rules

- **Status**: Accepted
- **Date**: 2026-12-28

## Context

ADR-0004 made paula the only rules engine and left judgment, procedures and the
installation to claude-rules. A rule now moves from one repository to the other when a
check replaces its prose, and the two halves ship separately.

That gap has already cost us. The claude-rules kit pins a paula older than the known
violations an existing repository needs. Updating such a repository too early would have
removed the ban on inline test modules before any check enforced it. Keeping them aligned
takes two pull requests, in the right order, and a pin nobody verifies.

## Decision

We will hold the validator and the agent rules in this repository, ship them as one
revision, and retire claude-rules.

- Rules, skills and agent definitions are embedded in the binary, as `docs/checks.md` is.
  One paula revision names both the checks and the prose that goes with them.
- `paula init` and `paula update` install them for each supported agent. They work
  offline, record what they wrote, and stop on a file someone edited.
- The kit's recipes, CI templates and hooks are carried as files. None is rewritten in
  Rust only to live here.
- A check and the removal of the prose it replaces land in the same pull request. Prose
  stays for what a command cannot verify.
- The context loaded in every session has a ceiling that only goes down.
- claude-rules takes fixes only once its rules are copied here, and is archived when no
  active repository installs from it.

This replaces the last point of ADR-0004's decision. The rest of ADR-0004 holds.

## Consequences

- An improvement is one change to review: what the agent reads and what the gate refuses.
- paula grows from a checker into a tool that also writes files in a repository. The
  installer must stay apart from the checks, which remain read-only.
- A wording fix in a rule needs a new paula revision in each repository that wants it.
- Installs migrate one at a time. Until the last one, two sources exist, and claude-rules
  must not gain new rules.
- Extra rule sources, which claude-rules supports, are dropped. No known install uses one.
- The goal is reliability. The replay of three tasks showed no regression and no saving
  in tokens, so cost does not justify this work.

## Alternatives considered

- Keep claude-rules as the installer only — less to write now, but its version and
  paula's must still be matched by hand, which is the problem to solve.
- Keep both repositories and pin each to the other — no migration, but every rule that
  becomes a check still takes two ordered changes.
- Move paula into claude-rules — the same single source, but the checks would join a Node
  package that is being emptied, and paula's installs would change address.
- Rewrite claude-rules in Rust at once — a clean end state, reached only after a long
  period with nothing usable to install.
