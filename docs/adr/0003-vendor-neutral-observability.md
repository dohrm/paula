# ADR-0003: Observability stays vendor-neutral

- **Status**: Proposed
- **Date**: 2026-12-16

## Context

paula runs in developer terminals, git hooks and CI runners it does not control.
Its output is read by humans and coding agents; a vendor SDK would tie every
consuming repository to one backend and add network calls to a local check.

## Decision

We will instrument paula only through vendor-neutral interfaces.

- Results go to stdout, diagnostics to stderr, the verdict to the exit code; a
  machine-readable `--json` output comes with the first check that needs it.
- Internal instrumentation, when added, uses the `tracing` facade, silent by default
  and enabled by an environment filter.
- Any export goes through OpenTelemetry, opt-in, never a vendor SDK.
- paula sends nothing over the network on its own.

## Consequences

- No usage telemetry: what paula learns about adoption comes from people, not data.
- Debugging a CI-only failure relies on the `tracing` filter and the exit code.

## Alternatives considered

- A vendor SDK (Datadog, Sentry) — locks every consumer to one backend.
- No instrumentation contract — each check would invent its own output.
