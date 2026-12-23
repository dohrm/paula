use super::{
    Docs, DocsError, ProductDefaults,
    table::{self, Row, Table},
};
use crate::support::{
    document::{self, Line},
    markdown,
};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;

fn read(path: &Path) -> Result<String, DocsError> {
    fs::read_to_string(path).map_err(|source| DocsError::Read {
        path: path.to_owned(),
        source,
    })
}

pub(super) fn check(
    root: &Path,
    docs: &Docs,
    spec: &ProductDefaults,
) -> Result<(Vec<String>, usize), DocsError> {
    let index = docs.dir.join("PRD.md");
    let path = index.display().to_string();
    let text = match read(&root.join(&index)) {
        Err(DocsError::Read { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
            return Ok((vec![format!("{path}: missing PRD, run paula prd new.")], 0));
        }
        result => result?,
    };
    let lines = document::lines(&text);
    let mut errors = Vec::new();
    headings(&lines, spec, &path, &mut errors);
    let table = match table::parse(&text, &lines, spec, false) {
        Ok(t) => t,
        Err(e) => {
            errors.push(format!("{path}: {e}"));
            return Ok((errors, 0));
        }
    };
    if table.rows.is_empty() {
        errors.push(format!("{path}: no capabilities."));
    }
    let blocks = inline_blocks(&lines);
    let units = root.join(&docs.dir).join("prd");
    if units.is_dir() {
        if !blocks.is_empty() {
            errors.push(format!("{path}: mixed inline and split capabilities."));
        }
        split(&units, &docs.dir, &table, spec, &mut errors)?;
    } else {
        inline(&blocks, &table, &path, spec, &mut errors);
    }
    Ok((errors, blocks.len()))
}

fn headings(lines: &[Line<'_>], spec: &ProductDefaults, path: &str, errors: &mut Vec<String>) {
    if lines.first().is_none_or(|l| !l.text.starts_with("# "))
        || lines.iter().skip(1).any(|l| l.text.starts_with("# "))
    {
        errors.push(format!("{path}:1: expected one product title."));
    }
    document::sections(lines, "## ", &spec.index_sections, None, path, errors);
}

pub(super) fn inline_blocks<'a>(lines: &'a [Line<'a>]) -> Vec<&'a [Line<'a>]> {
    let area = document::body(lines, "## ", "Capabilities").unwrap_or_default();
    let mut out = Vec::new();
    let mut start = None;
    for (i, line) in area.iter().enumerate() {
        if line.text.starts_with("### ")
            && let Some(prev) = start.replace(i)
        {
            out.push(area.get(prev..i).unwrap_or_default());
        }
    }
    if let Some(i) = start {
        out.push(area.get(i..).unwrap_or_default());
    }
    out
}

fn inline(
    blocks: &[&[Line<'_>]],
    table: &Table,
    path: &str,
    spec: &ProductDefaults,
    errors: &mut Vec<String>,
) {
    let mut seen = HashSet::new();
    if blocks.len() != table.rows.len() {
        errors.push(format!(
            "{path}: inline capability count differs from index."
        ));
    }
    for row in &table.rows {
        let heading = format!("### {} — {}", row.id, row.title);
        let Some(block) = blocks
            .iter()
            .find(|b| b.first().is_some_and(|l| l.text == heading))
        else {
            errors.push(format!(
                "{path}:{}: expected inline '{heading}' or a file under prd/.",
                row.line
            ));
            continue;
        };
        if row.file.is_some() {
            errors.push(format!(
                "{path}:{}: inline capability must use a plain number.",
                row.line
            ));
        }
        unit(block, "#### ", path, spec, errors);
        stories(row, block, "#### ", path, &mut seen, false, errors);
    }
}

fn split(
    dir: &Path,
    docs: &Path,
    table: &Table,
    spec: &ProductDefaults,
    errors: &mut Vec<String>,
) -> Result<(), DocsError> {
    let mut seen = HashSet::new();
    for row in &table.rows {
        let Some(file) = &row.file else {
            errors.push(format!(
                "{}/PRD.md:{}: expected a link to prd/NN-slug.md.",
                docs.display(),
                row.line
            ));
            continue;
        };
        let path = docs.join("prd").join(file).display().to_string();
        let text = match read(&dir.join(file)) {
            Err(DocsError::Read { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound =>
            {
                continue;
            }
            result => result?,
        };
        let lines = document::lines(&text);
        if !matches_title(&lines, row) {
            errors.push(format!(
                "{path}:1: expected '# {} — {}'.",
                row.id, row.title
            ));
        }
        unit(&lines, "## ", &path, spec, errors);
        stories(row, &lines, "## ", &path, &mut seen, false, errors);
    }
    for file in filenames(dir)? {
        if !table.rows.iter().any(|r| r.file.as_ref() == Some(&file)) {
            errors.push(format!(
                "{}/prd/{file}: missing capability table row.",
                docs.display()
            ));
        }
    }
    Ok(())
}

pub(super) fn filenames(dir: &Path) -> Result<Vec<String>, DocsError> {
    let err = |source| DocsError::Read {
        path: dir.to_owned(),
        source,
    };
    let mut names = Vec::new();
    for file in fs::read_dir(dir).map_err(err)? {
        let name = file
            .map_err(err)?
            .file_name()
            .to_string_lossy()
            .into_owned();
        if markdown::is_content_file(&name) {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

pub(super) fn matches_title(lines: &[Line<'_>], row: &Row) -> bool {
    lines
        .first()
        .is_some_and(|l| l.text == format!("# {} — {}", row.id, row.title))
        && !lines.iter().skip(1).any(|l| l.text.starts_with("# "))
}

fn unit(
    lines: &[Line<'_>],
    prefix: &str,
    path: &str,
    spec: &ProductDefaults,
    errors: &mut Vec<String>,
) {
    if lines.get(1).is_none_or(|l| l.text.starts_with('#')) {
        errors.push(format!(
            "{path}: supply an introduction describing actor and purpose."
        ));
    }
    document::sections(lines, prefix, &spec.unit_sections, None, path, errors);
}

fn story(line: &str) -> Option<(&str, &str)> {
    let text = line.strip_prefix("- ").unwrap_or(line);
    let digits = text
        .strip_prefix("**")
        .unwrap_or(text)
        .strip_prefix("US-")?;
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    let (id, rest) = digits.split_at_checked(end)?;
    if rest.starts_with(char::is_alphanumeric) {
        return Some(("", ""));
    }
    Some((id, rest.trim_start_matches(['*', ' ', '—', '–', '-', ':'])))
}

pub(super) fn stories(
    row: &Row,
    lines: &[Line<'_>],
    prefix: &str,
    path: &str,
    seen: &mut HashSet<u32>,
    draft: bool,
    errors: &mut Vec<String>,
) {
    let mut found = BTreeSet::new();
    for line in document::body(lines, prefix, "User Stories").unwrap_or_default() {
        let Some((id, body)) = story(line.text) else {
            continue;
        };
        let Some(id) = table::number(id) else {
            errors.push(format!("{path}:{}: invalid story ID.", line.number));
            continue;
        };
        if !seen.insert(id) {
            errors.push(format!("{path}:{}: duplicate US-{id}.", line.number));
        }
        if !draft && (body.is_empty() || body.starts_with("<!--")) {
            errors.push(format!("{path}:{}: unfinished US-{id}.", line.number));
        }
        found.insert(id);
    }
    if !row.stories.iter().cloned().flatten().eq(found) {
        errors.push(format!(
            "{path}: story IDs differ from PRD.md line {} for capability {}.",
            row.line, row.id
        ));
    }
}
