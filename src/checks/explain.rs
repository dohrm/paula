//! `paula explain [rule]`: the why of a rule, an example and the fix, or the list of
//! rules. Like a template export, it writes only its text: there is no verdict.

use clap::ValueEnum;

use crate::report::Report;
use crate::rules::Rule;

pub const NAME: &str = "explain";

pub fn run(rule: Option<Rule>) -> Report {
    let mut report = Report::default();
    match rule {
        Some(rule) => report.say(&format!("# {}\n\n{}", rule.title(), rule.text())),
        None => {
            for rule in Rule::value_variants() {
                report.say(&rule.id());
            }
        }
    }
    report
}
