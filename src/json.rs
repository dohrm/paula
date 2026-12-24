//! `--json`: a [`Report`] or a rule as one JSON document. The adapter of a wire format:
//! no other module sees `serde_json`, and nothing here decides anything.
//!
//! Field names and values are a contract, described in the README. [`VERSION`] moves
//! when one is removed or changes meaning.

use clap::ValueEnum;
use serde::Serialize;

use crate::report::{Finding, Level, Report, exit};
use crate::rules::Rule;

pub const VERSION: u32 = 1;

#[derive(Serialize)]
struct Run<'a> {
    version: u32,
    exit: u8,
    findings: Vec<Problem<'a>>,
    checks: Vec<Check<'a>>,
}

#[derive(Serialize)]
struct Check<'a> {
    name: &'a str,
    status: &'static str,
    reason: Option<&'a str>,
    findings: Vec<Problem<'a>>,
}

#[derive(Serialize)]
struct Problem<'a> {
    rule: Option<String>,
    level: &'static str,
    message: &'a str,
}

#[derive(Serialize)]
struct Rules {
    version: u32,
    rules: Vec<Explained>,
}

#[derive(Serialize)]
struct Explained {
    rule: String,
    title: &'static str,
    why: String,
    example: String,
    fix: String,
}

/// The report of `paula check`, with its exit code.
pub fn check(report: &Report) -> Report {
    let run = Run {
        version: VERSION,
        exit: report.exit,
        findings: problems(&report.findings),
        checks: report
            .checks
            .iter()
            .map(|(name, report)| Check {
                name,
                status: status(report),
                reason: report.idle.as_deref(),
                findings: problems(&report.findings),
            })
            .collect(),
    };
    document(&run, report.exit)
}

/// One rule, or all of them.
pub fn explain(rule: Option<Rule>) -> Report {
    let rules = rule.map_or_else(|| Rule::value_variants().to_vec(), |rule| vec![rule]);
    let rules = rules
        .into_iter()
        .map(|rule| {
            let [why, example, fix] = rule.parts();
            Explained {
                rule: rule.id(),
                title: rule.title(),
                why,
                example,
                fix,
            }
        })
        .collect();
    document(
        &Rules {
            version: VERSION,
            rules,
        },
        exit::CLEAN,
    )
}

fn status(report: &Report) -> &'static str {
    match (report.exit, &report.idle) {
        (exit::CLEAN, None) => "passed",
        (exit::CLEAN, Some(_)) => "nothing-to-verify",
        (exit::VIOLATION, _) => "failed",
        (_, _) => "cannot-answer",
    }
}

fn problems(findings: &[Finding]) -> Vec<Problem<'_>> {
    findings
        .iter()
        .map(|f| Problem {
            rule: f.rule.map(Rule::id),
            level: match f.level {
                Level::Error => "error",
                Level::Warning => "warning",
            },
            message: &f.message,
        })
        .collect()
}

fn document(value: &impl Serialize, exit: u8) -> Report {
    match serde_json::to_string_pretty(value) {
        Ok(text) => {
            let mut report = Report {
                exit,
                ..Report::default()
            };
            report.say(&text);
            report
        }
        Err(e) => Report::stopped(exit::CANNOT_ANSWER, format!("--json: {e}")),
    }
}
