//! The corpus budget: a record over the word ceiling, a section outside the canonical
//! set. Advisory unless `--strict`: "too long" is a human's judgment.

use std::sync::LazyLock;

use regex::Regex;

use super::corpus::{Corpus, Record};
use super::{CHECK, pattern};
use crate::report::{Level, Report, see};
use crate::rules::Rule;

static HEADING: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^##[^#].*$"));

/// Second-level headings that name none of the canonical sections.
pub(super) fn odd_sections(text: &str, keywords: &[String]) -> Vec<String> {
    HEADING
        .find_iter(text)
        .map(|m| m.as_str().trim_start_matches('#').trim().to_owned())
        .filter(|h| {
            let lower = h.to_lowercase();
            !keywords.iter().any(|k| lower.contains(k.as_str()))
        })
        .collect()
}

/// Prints the advisory block once (a warning about verbosity should not be verbose)
/// and returns how many budget warnings it holds.
pub(super) fn report_budget(
    corpus: &Corpus,
    names: &[String],
    records: &[Record],
    strict: bool,
    report: &mut Report,
) -> usize {
    let level = Level::advisory(strict);
    let label = if strict { "error" } else { "warning" };
    let label = format!("{CHECK} {label}");
    let oversized: Vec<_> = names
        .iter()
        .zip(records)
        .filter(|(_, r)| r.oversized)
        .collect();
    let invented: Vec<_> = names
        .iter()
        .zip(records)
        .filter(|(_, r)| !r.invented.is_empty())
        .collect();
    if !oversized.is_empty() {
        report_oversized(corpus, &oversized, &label, report);
        let ceiling = corpus.ceiling().unwrap_or_default();
        for (name, record) in &oversized {
            let message = format!(
                "{}: {} words, over the {ceiling}-word ceiling.",
                corpus.shown(name),
                record.words
            );
            report.find(Rule::AdrBudget, level, message);
        }
    }
    if !invented.is_empty() {
        report.warn(&format!("{label}: section(s) outside the canonical set:"));
        for (name, record) in &invented {
            let headings: Vec<String> =
                record.invented.iter().map(|h| format!("\"{h}\"")).collect();
            report.warn(&format!("  {name} — {}", headings.join(", ")));
            let message = format!(
                "{}: section(s) outside the canonical set: {}.",
                corpus.shown(name),
                headings.join(", ")
            );
            report.find(Rule::AdrBudget, level, message);
        }
        report.warn(INVENTED_ADVICE);
    }
    let count = oversized.len() + invented.len();
    if count > 0 {
        let advisory = if strict {
            ""
        } else {
            " (advisory here — pass --strict to enforce the budget)."
        };
        report.warn(&format!(
            "\nSize and sections: {}{advisory}{}",
            see(Rule::AdrBudget),
            corpus.budget_note()
        ));
    }
    count
}

fn report_oversized(
    corpus: &Corpus,
    oversized: &[(&String, &Record)],
    label: &str,
    report: &mut Report,
) {
    let ceiling = corpus.ceiling().unwrap_or_default();
    report.warn(&format!(
        "{label}: {} record(s) over the {ceiling}-word ceiling:",
        oversized.len()
    ));
    for (name, record) in oversized {
        report.warn(&format!("  {name} — {}w", record.words));
    }
    report.warn(OVERSIZED_ADVICE);
}

const OVERSIZED_ADVICE: &str = "  Past the ceiling a record decides more than one thing, \
describes what the thing looks like instead of why it was chosen, or argues with an objection \
nobody raised. Split it, or move the description out (schema → DATA-MODEL, behavior → \
EXPERIENCE, sequencing → PLAN). Never compress the reasoning — it is the only part that had to \
be written there.";

const INVENTED_ADVICE: &str = "  Canonical: Context, Decision, Consequences, Alternatives \
considered, Implemented. An invented heading is an overflow valve; an amendment is a dated \
note of five lines or fewer under the section it corrects.";

#[cfg(test)]
mod tests;
