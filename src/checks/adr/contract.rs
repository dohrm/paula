use std::collections::HashSet;
use std::path::Path;

use super::{AdrError, Corpus, locate, retired};
use crate::report::Report;
use crate::support::{
    document,
    git::{self, Discovered, Head},
    write::{self, Directory, WriteError},
};

pub(super) fn schema(c: &Corpus) -> Report {
    let mut report = Report::default();
    report.say(&format!("ADR v1 — {}/NNNN-lowercase-slug.md", c.shown));
    report.say("# ADR-NNNN: <title>");
    report.say("Match the unique four-digit filename ID. Fill each section with prose.");
    report.say(&format!(
        "- **Status**: {} (new: Proposed)",
        c.builtin.statuses.join(" | ")
    ));
    report.say("- **Date**: YYYY-MM-DD");
    report.say(&format!(
        "Required H2s in order: {}. Optional last: {}.",
        c.builtin.required_sections.join(", "),
        c.builtin.optional_section
    ));
    report.say(&format!(
        "adr schema: word ceiling {}.{}",
        c.ceiling().map_or_else(|| "none".into(), |x| x.to_string()),
        c.budget_note()
    ));
    report
}

fn render(c: &Corpus, id: &str, title: &str, date: &str) -> String {
    format!(
        "# ADR-{id}: {title}\n\n- **Status**: Proposed\n- **Date**: {date}\n{}",
        document::skeleton(&c.builtin.required_sections)
    )
}

pub(super) fn template(c: &Corpus) -> Report {
    Report {
        out: render(c, "NNNN", "<title>", "YYYY-MM-DD"),
        ..Report::default()
    }
}

#[derive(Default)]
pub(super) struct Validation {
    pub errors: Vec<String>,
    ids: HashSet<String>,
}

impl Validation {
    pub fn record(&mut self, c: &Corpus, name: &str, text: &str) -> String {
        let path = c.shown(name);
        let lines = document::lines(text);
        let id = document::numbered(name, 4);
        if id.is_none() {
            self.errors
                .push(format!("{path}: expected NNNN-lowercase-slug.md."));
        }
        if let Some(id) = retired::number(name)
            && !self.ids.insert(id.clone())
        {
            self.errors
                .push(format!("{path}: duplicate ADR number {id}."));
        }
        let heading = format!("# ADR-{}", id.unwrap_or("NNNN"));
        if lines
            .first()
            .and_then(|l| l.text.strip_prefix(&heading))
            .and_then(|t| t.strip_prefix(": ").or_else(|| t.strip_prefix(" — ")))
            .is_none_or(|t| t.trim().is_empty())
            || lines.iter().skip(1).any(|l| l.text.starts_with("# "))
        {
            self.errors
                .push(format!("{path}:1: expected one '{heading}: <title>'."));
        }
        metadata(&lines, &path, &mut self.errors);
        document::sections(
            &lines,
            "## ",
            &c.builtin.required_sections,
            Some(&c.builtin.optional_section),
            &path,
            &mut self.errors,
        );
        lines.iter().map(|l| l.text).collect::<Vec<_>>().join("\n")
    }
}

fn metadata(lines: &[document::Line<'_>], path: &str, errors: &mut Vec<String>) {
    let unique = |label: &str| lines.iter().filter(|l| l.text.starts_with(label)).count() == 1;
    if lines
        .get(1)
        .is_none_or(|l| !l.text.starts_with("- **Status**: "))
        || !unique("- **Status**:")
    {
        errors.push(format!("{path}: expected one Status line after the title."));
    }
    if !lines
        .get(2)
        .and_then(|l| l.text.strip_prefix("- **Date**: "))
        .is_some_and(document::date)
        || !unique("- **Date**:")
    {
        errors.push(format!(
            "{path}: expected one calendar Date (YYYY-MM-DD) after Status."
        ));
    }
}

const PURPOSE: &str = "allocating an ADR number";

fn reserved(c: &Corpus, git: &Discovered, report: &mut Report) -> Result<u32, AdrError> {
    let Discovered::Found(repo) = git else {
        report.say("adr new: outside Git, numbering from local files only.");
        return Ok(0);
    };
    let dir = locate(c, repo)?.ok_or_else(|| AdrError::NotACorpusDir {
        dir: c.shown.clone(),
    })?;
    let mut max = 0;
    for entry in repo.tracked(PURPOSE)? {
        if entry.native.parent() == Some(Path::new(&dir)) {
            max = max.max(number(
                entry
                    .native
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(""),
            ));
        }
    }
    match repo.head(PURPOSE)? {
        Head::Unborn => {
            report.say("adr new: unborn HEAD, numbering from local files and index only.")
        }
        Head::Born(head) => {
            for name in repo.historical_names(head, &dir, PURPOSE)? {
                max = max.max(number(&name));
            }
        }
    }
    Ok(max)
}

fn number(name: &str) -> u32 {
    retired::number(name)
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

pub(super) fn create(root: &Path, title: &str) -> Result<Report, AdrError> {
    let c = Corpus::load(root)?;
    let title = write::title(title)?;
    let git = git::open(root, PURPOSE)?;
    let mut report = Report::default();
    let mut max = reserved(&c, &git, &mut report)?;
    let dir = Directory::lock(root, &c.settings.dir, true)?;
    let mut seen = HashSet::new();
    for file in c.records()? {
        if let Some(id) = retired::number(&file)
            && !seen.insert(id.clone())
        {
            return Err(AdrError::Duplicate { dir: c.shown, id });
        }
        max = max.max(number(&file));
    }
    if max >= 9999 {
        return Err(WriteError::Exhausted(c.shown).into());
    }
    let id = format!("{:04}", max + 1);
    let name = format!("{id}-{}.md", document::slug(title));
    let date = jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::UTC)
        .date();
    dir.create(&name, &render(&c, &id, title, &date.to_string()))?;
    report.say(&format!("adr new: created {} (Proposed).", c.shown(&name)));
    Ok(report)
}
