use super::{
    Docs, Error, ProductDefaults, Report,
    table::{self, Table},
    validate,
};
use crate::support::{
    document,
    write::{self, Directory, WriteError},
};
use std::collections::HashSet;
use std::path::Path;

pub(super) fn new(
    root: &Path,
    docs: &Docs,
    spec: &ProductDefaults,
    title: &str,
    capability: bool,
) -> Result<Report, Error> {
    let title = write::title(title)?;
    if capability && title.contains('|') {
        return Err(WriteError::Invalid(
            "PRD.md".into(),
            "remove '|' from the capability title".into(),
        )
        .into());
    }
    let dir = Directory::lock(root, &docs.dir, !capability)?;
    let relative = if capability {
        append(root, docs, spec, &dir, title)?
    } else {
        dir.create("PRD.md", &super::index(spec, title))?;
        "PRD.md".into()
    };
    let mut r = Report::default();
    r.say(&format!(
        "prd new: created {}.",
        docs.dir.join(relative).display()
    ));
    Ok(r)
}

fn editable(text: &str, docs: &Docs, spec: &ProductDefaults) -> Result<(Table, u32), Error> {
    let lines = document::lines(text);
    let invalid =
        |why: String| WriteError::Invalid(docs.dir.join("PRD.md").display().to_string(), why);
    let table = table::parse(text, &lines, spec, true).map_err(invalid)?;
    if !validate::inline_blocks(&lines).is_empty() || table.rows.iter().any(|r| r.file.is_none()) {
        return Err(invalid("split inline capabilities into prd/ first".into()).into());
    }
    if lines.iter().filter(|l| l.text == "## Capabilities").count() != 1 {
        return Err(invalid("ambiguous Capabilities section".into()).into());
    }
    let id = table
        .rows
        .iter()
        .filter_map(|r| r.id.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    if id > 99 {
        return Err(WriteError::Exhausted("PRD.md".into()).into());
    }
    Ok((table, id))
}

fn append(
    root: &Path,
    docs: &Docs,
    spec: &ProductDefaults,
    dir: &Directory,
    title: &str,
) -> Result<String, Error> {
    let (original, text) = dir.read("PRD.md")?;
    let (table, id) = editable(&text, docs, spec)?;
    let units = dir.child(Path::new("prd"), table.rows.is_empty())?;
    let story = next_story(&root.join(&docs.dir).join("prd"), &units, &table)?;
    let name = format!("{id:02}-{}.md", document::slug(title));
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let row = format!("| [{id:02}](./prd/{name}) | {title} | | Not started | US-{story:02} |{end}");
    let mut updated = text.clone();
    if table.insert == text.len() && !text.ends_with('\n') {
        updated.push_str(end);
        updated.push_str(&row);
    } else {
        updated.insert_str(table.insert, &row);
    }
    let draft =
        super::unit(spec, &format!("{id:02}"), title, &format!("{story:02}")).replace('\n', end);
    let created = units.create(&name, &draft)?;
    if let Err(e) = dir.replace_index(&original, &text, &updated) {
        units.rollback(&name, &created, &draft);
        return Err(e.into());
    }
    Ok(format!("prd/{name}"))
}

fn next_story(path: &Path, units: &Directory, table: &Table) -> Result<u32, Error> {
    let invalid = |why: String| WriteError::Invalid(path.display().to_string(), why);
    for file in validate::filenames(path)? {
        if !table.rows.iter().any(|r| r.file.as_ref() == Some(&file)) {
            return Err(invalid(format!("orphan {file}, restore its index row first")).into());
        }
    }
    let mut seen = HashSet::new();
    for row in &table.rows {
        let Some(file) = &row.file else {
            return Err(invalid("missing link".into()).into());
        };
        let (_, contents) = units.read(file)?;
        let lines = document::lines(&contents);
        if !validate::matches_title(&lines, row) {
            return Err(invalid(format!("{file}: title disagrees with PRD.md")).into());
        }
        let mut errors = vec![];
        validate::stories(row, &lines, "## ", file, &mut seen, true, &mut errors);
        if !errors.is_empty() {
            return Err(invalid(errors.join("\n")).into());
        }
    }
    Ok(seen
        .into_iter()
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| WriteError::Exhausted("US IDs".into()))?)
}
