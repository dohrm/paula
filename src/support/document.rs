//! Shared Markdown conventions for opt-in structural validation.
//! Keep physical line numbers and byte offsets for diagnostics and table edits.
use crate::support::text;

pub(crate) struct Line<'a> {
    pub number: usize,
    pub offset: usize,
    pub text: &'a str,
}

pub(crate) fn lines(input: &str) -> Vec<Line<'_>> {
    let mut fence = None;
    let mut comment = false;
    let mut offset = 0;
    let mut out = Vec::new();
    for (i, raw) in text::lines(input).enumerate() {
        let start = offset;
        offset += input
            .get(offset..)
            .and_then(|s| s.find('\n'))
            .map_or(raw.len(), |n| n + 1);
        let mut line = raw.trim();
        if let Some((marker, width)) = fence {
            if line.len() >= width && line.chars().all(|c| c == marker) {
                fence = None;
            }
            continue;
        }
        while comment || line.starts_with("<!--") {
            match line.split_once("-->") {
                Some((_, rest)) => {
                    comment = false;
                    line = rest.trim_start();
                }
                None => {
                    comment = true;
                    break;
                }
            }
        }
        if comment || line.is_empty() {
            continue;
        }
        if let Some(marker @ ('`' | '~')) = line.chars().next() {
            let width = line.chars().take_while(|c| *c == marker).count();
            if width >= 3 {
                fence = Some((marker, width));
                continue;
            }
        }
        out.push(Line {
            number: i + 1,
            offset: start,
            text: line,
        });
    }
    out
}

/// Return the body of a section, excluding the next heading at the same level.
pub(crate) fn body<'a>(lines: &'a [Line<'a>], prefix: &str, title: &str) -> Option<&'a [Line<'a>]> {
    let i = lines
        .iter()
        .position(|l| l.text.strip_prefix(prefix) == Some(title))?;
    let tail = lines.get(i + 1..)?;
    let len = tail
        .iter()
        .take_while(|l| !l.text.starts_with(prefix))
        .count();
    tail.get(..len)
}

pub(crate) fn sections(
    lines: &[Line<'_>],
    prefix: &str,
    required: &[String],
    optional: Option<&str>,
    path: &str,
    errors: &mut Vec<String>,
) {
    let mut expected = required.iter().map(String::as_str).chain(optional);
    let mut headings = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| l.text.strip_prefix(prefix).map(|name| (i, l, name)))
        .peekable();
    while let Some((i, line, name)) = headings.next() {
        let wanted = expected.next();
        if wanted != Some(name) {
            errors.push(format!(
                "{path}:{}: unexpected section '{name}', expected {}.",
                line.number,
                wanted.unwrap_or("end of document")
            ));
        }
        let end = headings.peek().map_or(lines.len(), |(j, _, _)| *j);
        if lines
            .get(i + 1..end)
            .is_none_or(|part| part.iter().all(|l| l.text.starts_with('#')))
        {
            errors.push(format!("{path}:{}: empty section '{name}'.", line.number));
        }
    }
    for name in required {
        if !lines
            .iter()
            .any(|l| l.text.strip_prefix(prefix) == Some(name))
        {
            errors.push(format!("{path}: missing section '{name}'."));
        }
    }
}

pub(crate) fn date(value: &str) -> bool {
    value
        .parse::<jiff::civil::Date>()
        .is_ok_and(|d| d.to_string() == value && value.len() == 10)
}

pub(crate) fn slug(title: &str) -> String {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

pub(crate) fn numbered(name: &str, width: usize) -> Option<&str> {
    let (id, tail) = name.strip_suffix(".md")?.split_once('-')?;
    (id.len() == width
        && id.bytes().all(|c| c.is_ascii_digit())
        && !tail.is_empty()
        && slug(tail) == tail)
        .then_some(id)
}

pub(crate) fn skeleton(sections: &[String]) -> String {
    sections
        .iter()
        .map(|name| format!("\n## {name}\n"))
        .collect()
}

#[cfg(test)]
mod tests;
