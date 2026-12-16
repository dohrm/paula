//! What a command prints and the exit code it ends with. Every check returns one;
//! `main` writes it out.

use std::fmt::Display;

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

/// Lines for stdout (verdicts) and stderr (problems, warnings), and the exit code.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub out: String,
    pub err: String,
    pub exit: u8,
}

impl Report {
    /// A line on stdout.
    pub fn say(&mut self, line: &str) {
        self.out.push_str(line);
        self.out.push('\n');
    }

    /// A line on stderr.
    pub fn warn(&mut self, line: &str) {
        self.err.push_str(line);
        self.err.push('\n');
    }

    /// A command that stopped before a verdict: why, on stderr, and its exit code.
    pub fn stopped(exit: u8, why: impl Display) -> Self {
        let mut report = Self {
            exit,
            ..Self::default()
        };
        report.warn(&why.to_string());
        report
    }
}
