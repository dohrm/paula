# Gates — the same commands locally, in hooks and in CI.

check: lint secret-scan
    cargo test --all-targets
    cargo deny check bans licenses sources
    cargo machete --skip-target-dir
    just self

# paula checks paula: every ported check runs on this repository.
self:
    cargo run -q -- config check
    cargo run -q -- arch rust
    cargo run -q -- adr check --strict --format
    cargo run -q -- docs check --strict

# ADR-0002: refuse a tracked env file by name, then scan the history with gitleaks.
secret-scan:
    #!/usr/bin/env sh
    set -eu
    tracked=$(git ls-files -- '.env' '.env.*' '**/.env' '**/.env.*' | grep -v '\.env\.example$' || true)
    if [ -n "$tracked" ]; then echo "secret-scan: tracked env file(s): $tracked" >&2; exit 1; fi
    gitleaks git --no-banner --redact .

# Clippy restriction lints mirror claude-rules' rust-lint: everywhere, then production only.
lint:
    cargo fmt --all --check
    cargo clippy --all-targets -- -D warnings -D clippy::dbg_macro -D clippy::todo -D clippy::unimplemented -D clippy::undocumented_unsafe_blocks -D clippy::allow_attributes_without_reason
    cargo clippy --lib --bins -- -D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -D clippy::string_slice

audit:
    cargo deny check advisories

# Run the same scenarios as CI, with Paula's output or release timings.
demo:
    cargo test --test it demo:: -- --nocapture --test-threads=1

bench:
    PAULA_DEMO_BENCH=1 cargo test --release --test it demo:: -- --nocapture --test-threads=1
