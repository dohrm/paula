//! Parse only the five-column capability table, never arbitrary Markdown tables.
use crate::config::ProductDefaults;
use crate::support::document::{self, Line};
use std::ops::RangeInclusive;

pub(super) struct Row {
    pub line: usize,
    pub id: String,
    pub title: String,
    pub file: Option<String>,
    pub stories: Vec<RangeInclusive<u32>>,
}

#[derive(Default)]
pub(super) struct Table {
    pub rows: Vec<Row>,
    pub insert: usize,
}

fn cells(text: &str) -> Option<[&str; 5]> {
    text.strip_prefix('|')?
        .strip_suffix('|')?
        .split('|')
        .map(str::trim)
        .collect::<Vec<_>>()
        .try_into()
        .ok()
}

fn header(line: &Line<'_>) -> bool {
    matches!(
        cells(line.text),
        Some([
            "#",
            "Capability",
            "Purpose" | "For whom, and the job it does",
            "Status",
            "Stories"
        ])
    )
}

fn separator(line: &Line<'_>) -> bool {
    cells(line.text).is_some_and(|cols| {
        cols.iter().all(|c| {
            let dash = c.trim_matches(':');
            dash.len() >= 3 && dash.chars().all(|c| c == '-')
        })
    })
}

pub(super) fn parse(
    text: &str,
    lines: &[Line<'_>],
    spec: &ProductDefaults,
    draft: bool,
) -> Result<Table, String> {
    let part = document::body(lines, "## ", "Capabilities").ok_or("missing Capabilities")?;
    let [head, sep, rest @ ..] = part else {
        return Err("missing capability table".into());
    };
    if !header(head) || !separator(sep) || head.number + 1 != sep.number {
        return Err(format!(
            "line {}: expected #, Capability, Purpose, Status, Stories table",
            head.number
        ));
    }
    let mut table = Table::default();
    let mut last = sep;
    for line in rest {
        if line.text.starts_with("### ") {
            break;
        }
        if line.number != last.number + 1 {
            return Err(format!("line {}: ambiguous capability table", line.number));
        }
        let row = row(line, spec, draft).map_err(|why| format!("line {}: {why}", line.number))?;
        if table.rows.iter().any(|r| r.id == row.id) {
            return Err(format!(
                "line {}: duplicate capability {}",
                line.number, row.id
            ));
        }
        table.rows.push(row);
        last = line;
    }
    table.insert = last.offset
        + text
            .get(last.offset..)
            .and_then(|s| s.find('\n'))
            .map_or(text.len() - last.offset, |n| n + 1);
    Ok(table)
}

fn row(line: &Line<'_>, spec: &ProductDefaults, draft: bool) -> Result<Row, &'static str> {
    let [key, title, purpose, status, ids] = cells(line.text).ok_or("expected five table cells")?;
    let (id, file) = if let Some((id, href)) = key
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(')'))
        .and_then(|s| s.split_once("]("))
    {
        let name = href
            .strip_prefix("./")
            .unwrap_or(href)
            .strip_prefix("prd/")
            .ok_or("link must target prd/NN-slug.md")?;
        if document::numbered(name, 2) != Some(id) {
            return Err("capability link and number disagree");
        }
        (id, Some(name.to_string()))
    } else {
        (key, None)
    };
    if id.len() != 2 || id == "00" || !id.bytes().all(|c| c.is_ascii_digit()) || title.is_empty() {
        return Err("expected NN and a capability name");
    }
    if !draft && (purpose.is_empty() || purpose.starts_with("<!--")) {
        return Err("missing capability purpose");
    }
    if !spec.statuses.iter().any(|s| {
        if s == "Shipped" {
            status.strip_prefix("Shipped ").is_some_and(document::date)
        } else {
            s == status
        }
    }) {
        return Err("invalid status or Shipped date");
    }
    Ok(Row {
        line: line.number,
        id: id.into(),
        title: title.into(),
        file,
        stories: story_ids(ids)?,
    })
}

pub(super) fn number(s: &str) -> Option<u32> {
    if !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|n| *n > 0)
}

/// Keep ranges compressed. A typo such as US-1–4294967295 must be cheap.
fn story_ids(list: &str) -> Result<Vec<RangeInclusive<u32>>, &'static str> {
    let mut ranges = Vec::new();
    for token in list.split(',') {
        let value = token.trim().strip_prefix("US-").ok_or("expected US-n")?;
        let (a, b) = value.split_once(['–', '…', '-']).unwrap_or((value, value));
        let start = number(a).ok_or("invalid story ID")?;
        let end = number(b.strip_prefix("US-").unwrap_or(b)).ok_or("invalid story ID")?;
        if end < start {
            return Err("invalid story range");
        }
        ranges.push(start..=end);
    }
    ranges.sort_unstable_by_key(|r| *r.start());
    for adjacent in ranges.windows(2) {
        if let [a, b] = adjacent
            && a.end() >= b.start()
        {
            return Err("duplicate story ID in row");
        }
    }
    Ok(ranges)
}
