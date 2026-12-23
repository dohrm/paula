# ADR-0004: Paula is the only rules engine

- **Status**: Proposed
- **Date**: 2026-12-23

## Context

claude-rules states its rules in prose that coding agents load into their context, and
enforces some of them with Node scripts copied into each repository. paula ports those
scripts, so the same rule now has two implementations and two declarations: the
hexagonal core lives in `Cargo.toml` for one and in `paula.toml` for the other. An
agent also pays for every rule it reads, including those a command could verify.

## Decision

We will make paula the single place where a verifiable rule is declared and run.

- `paula.toml` holds every declaration a check needs, the hexagonal core included.
- paula drives the tools that already do the job (clippy, dependency-cruiser, depguard,
  import-linter) and reports their findings. It reimplements none of them.
- A failure carries the rule's why and its fix, so the prose can leave the context.
- A claude-rules script is removed once paula gives the same verdicts on its test cases.
- claude-rules keeps judgment, procedures and the installation of paula.

## Consequences

- Consuming repositories need the paula binary, and move their core declaration.
- A driven tool that is missing makes the check exit 2; paula never downloads it.
- Prose is removed only when its check exists and agent results do not get worse.
- paula's release cadence now gates changes to verifiable rules.

## Alternatives considered

- Each ecosystem declares its core in its own config — familiar to each stack, but
  there is no single view of what is enforced, and every script parses its own format.
- Keep the Node scripts as the engine — untyped, and copied files miss fixes.
- Reimplement the linters in paula — full control, for years of duplicated work.
