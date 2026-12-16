//! paula — deterministic architecture checks for a repository.
//!
//! The binary only parses arguments; every behaviour lives here so `tests/it`
//! exercises the same code through the public API or the built binary.

pub mod adr;
pub mod arch;
pub mod config;
pub mod docs;

/// Exit codes are part of the stable contract, shared by every command.
pub mod exit {
    /// The check ran and found nothing.
    pub const CLEAN: u8 = 0;
    /// The check ran and found at least one violation.
    pub const VIOLATION: u8 = 1;
    /// The check could not answer: unreadable input, a tool that failed.
    /// Never reported as clean — a green that checked nothing is a lie.
    pub const CANNOT_ANSWER: u8 = 2;
}
