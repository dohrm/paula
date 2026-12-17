# ADR-0002: Secrets never enter the repository

- **Status**: Accepted
- **Date**: 2026-12-16

## Context

paula is public-facing code under AGPL, with a history anyone can clone. A secret
committed once stays in git history even after the file is fixed. paula itself needs
no credential to run; a release pipeline will need registry tokens later.

## Decision

We will keep every secret out of the repository, by construction and by check.

- Env files (`.env`, `.env.*`) are ignored by `.gitignore`; only `.env.example`, without
  values, may be tracked.
- `just secret-scan` refuses a tracked env file by name, then runs gitleaks over the
  history; `just check` and CI run it.
- Tokens a pipeline needs live in the forge's secret store, never in a file.

## Consequences

- An allowlist entry in `.gitleaksignore` is a traced bypass, reviewed like code.
- gitleaks becomes a required contributor tool.

## Alternatives considered

- Review only — a reviewer misses a token in a large diff; the scan does not tire.
- Encrypted secrets in the repository (sops) — nothing in paula needs one yet.
