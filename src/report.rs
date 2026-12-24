//! What a command prints and the exit code it ends with. Every check returns one;
//! `main` writes it out.

use std::fmt::Display;

use clap::ValueEnum;

use crate::rules::Rule;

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

/// Where a message sends its reader for a rule's why, an example and the fix.
pub fn see(rule: Rule) -> String {
    format!("run `paula explain {}`", rule.id())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    /// Does not fail the check; `--strict` makes it an [`Level::Error`].
    Warning,
}

impl Level {
    /// The level of what only `--strict` fails on.
    pub fn advisory(strict: bool) -> Self {
        if strict { Self::Error } else { Self::Warning }
    }
}

/// One thing to fix, for a reader that does not parse text.
#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    /// `None` when the check stopped before it could apply a rule.
    pub rule: Option<Rule>,
    pub level: Level,
    pub message: String,
}

/// Lines for stdout (results) and stderr (problems, warnings), and the exit code.
/// Every command ends with one verdict line, prefixed by its name: on stdout when
/// clean, on stderr otherwise — the stream holding it is written last.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub out: String,
    pub err: String,
    pub exit: u8,
    /// Why the check had nothing to verify. Its exit stays clean, so a gate can be wired
    /// early, but `paula check` does not count it as a pass.
    pub idle: Option<String>,
    /// What the text says is wrong, one entry per problem.
    pub findings: Vec<Finding>,
    /// The checks a `paula check` ran, by command name.
    pub checks: Vec<(&'static str, Report)>,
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

    pub fn find(&mut self, rule: Rule, level: Level, message: impl Into<String>) {
        self.findings.push(Finding {
            rule: Some(rule),
            level,
            message: message.into(),
        });
    }

    /// A violation: its line on stderr and its finding.
    pub fn violation(&mut self, rule: Rule, line: &str) {
        self.warn(line);
        self.find(rule, Level::Error, line);
    }

    /// A block of violations under `heading`: one line each, then where to read about each
    /// rule once.
    pub fn broken(&mut self, heading: &str, violations: &[(Rule, String)]) {
        self.warn(heading);
        for (rule, what) in violations {
            let what = format!("{}: {what}", rule.id());
            self.warn(&format!("  - {what}"));
            self.find(*rule, Level::Error, what);
        }
        for rule in Rule::value_variants() {
            if violations.iter().any(|(r, _)| r == rule) {
                self.warn(&format!("  Why and how to fix it: {}", see(*rule)));
            }
        }
    }

    /// A command that stopped before a verdict: why, on stderr, and its exit code.
    pub fn stopped(exit: u8, why: impl Display) -> Self {
        let mut report = Self {
            exit,
            ..Self::default()
        };
        let message = why.to_string();
        report.warn(&message);
        report.findings.push(Finding {
            rule: None,
            level: Level::Error,
            message,
        });
        report
    }

    /// Writes both streams, the one holding the verdict last, so the verdict is the
    /// last line of a shared terminal and a "warning(s) above" follows its warnings.
    pub fn emit(&self) {
        if self.exit == exit::CLEAN {
            eprint!("{}", self.err);
            print!("{}", self.out);
        } else {
            print!("{}", self.out);
            eprint!("{}", self.err);
        }
    }
}
