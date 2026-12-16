# Gates — the same commands locally, in hooks and in CI.

check: lint
    cargo test --all-targets
    cargo deny check bans licenses sources
    cargo machete --skip-target-dir

# Clippy restriction lints mirror claude-rules' rust-lint: everywhere, then production only.
lint:
    cargo fmt --all --check
    cargo clippy --all-targets -- -D warnings -D clippy::dbg_macro -D clippy::todo -D clippy::unimplemented -D clippy::undocumented_unsafe_blocks -D clippy::allow_attributes_without_reason
    cargo clippy --lib --bins -- -D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -D clippy::string_slice

audit:
    cargo deny check advisories
