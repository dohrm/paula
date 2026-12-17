//! The structural half of experience contracts (port of claude-rules
//! `kit/common/experience-check.mjs`). No browser, network or authorship inference: a
//! valid document is not a verified experience.
//!
//! `EXPERIENCE.md` indexes the contracts under `experience/`. Every contract is linked
//! from it, carries its metadata before the first section, fills its behavior sections,
//! and every reference it makes resolves. A legacy single-file `EXPERIENCE.md` keeps
//! working, but a link from it to a missing contract fails even before the directory
//! exists.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::{DocsError, RootDir};
use crate::config::ExperienceDefaults;
use crate::support::markdown;
use crate::support::paths::{normalize, parent};

#[tracing::instrument(level = "debug", skip_all)]
pub(super) fn check(
    root_dir: &RootDir<'_>,
    docs_dir: &Path,
    required: &ExperienceDefaults,
    problems: &mut Vec<String>,
) -> Result<(), DocsError> {
    let dir = docs_dir.join("experience");
    let index = docs_dir.join("EXPERIENCE.md");
    let indexed = indexed_contracts(root_dir, &dir, &index, problems)?;
    if !root_dir.exists(&dir) {
        return Ok(());
    }
    if !root_dir.is_dir(&dir) {
        problems.push(format!(
            "{}: expected a directory of experience contracts.",
            dir.display()
        ));
        return Ok(());
    }
    let files = contract_files(root_dir, &dir)?;
    if !root_dir.is_file(&index) {
        problems.push(format!(
            "{}: contracts require {}.",
            dir.display(),
            index.display()
        ));
    }
    let mut ids = HashMap::new();
    for file in &files {
        if !root_dir.is_file(file) {
            problems.push(format!("{}: expected a contract file.", file.display()));
            continue;
        }
        if !indexed.contains(file) {
            problems.push(format!(
                "{}: no link from {}.",
                file.display(),
                index.display()
            ));
        }
        let text = markdown::without_code(&root_dir.read(file)?);
        let specified = check_metadata(file, &text, required, &mut ids, problems);
        check_body(root_dir, file, &text, specified, required, problems);
    }
    Ok(())
}

/// The contracts `EXPERIENCE.md` links to, resolved; a dangling one is a problem.
fn indexed_contracts(
    root_dir: &RootDir<'_>,
    dir: &Path,
    index: &Path,
    problems: &mut Vec<String>,
) -> Result<HashSet<PathBuf>, DocsError> {
    let mut indexed = HashSet::new();
    if !root_dir.is_file(index) {
        return Ok(indexed);
    }
    let text = markdown::without_code(&root_dir.read(index)?);
    for href in markdown::links(&text) {
        if markdown::has_scheme(&href) {
            continue;
        }
        let Some(local) = markdown::percent_decode(before_anchor(&href)) else {
            problems.push(format!("{}: invalid reference {href}.", index.display()));
            continue;
        };
        let resolved = normalize(&parent(index).join(local));
        if resolved != dir
            && resolved.starts_with(dir)
            && let Some(found) = target(root_dir, index, &href, problems)
        {
            indexed.insert(found);
        }
    }
    Ok(indexed)
}

/// Contract files under `dir`, recursively, in name order; a README is not one.
fn contract_files(root_dir: &RootDir<'_>, dir: &Path) -> Result<Vec<PathBuf>, DocsError> {
    let mut out = Vec::new();
    for (name, is_dir) in root_dir.entries(dir)? {
        let path = dir.join(&name);
        if is_dir {
            out.extend(contract_files(root_dir, &path)?);
        } else if markdown::is_content_file(&name) {
            out.push(path);
        }
    }
    Ok(out)
}

/// The fields before the first section. A quoted template or example is not metadata:
/// code blocks are gone from `text` already. Returns whether visuals are `specified`.
fn check_metadata(
    file: &Path,
    text: &str,
    required: &ExperienceDefaults,
    ids: &mut HashMap<String, PathBuf>,
    problems: &mut Vec<String>,
) -> bool {
    let file_name = file.display();
    let header = markdown::header(text);
    let mut fields: HashMap<&str, &str> = HashMap::new();
    for (key, value) in markdown::fields(&header) {
        if fields.insert(key, value).is_some() {
            problems.push(format!("{file_name}: duplicate field {key}."));
        }
    }
    let field = |key: &str| fields.get(key).copied().filter(|v| !v.is_empty());
    for key in &required.required_fields {
        if field(key).is_none() {
            problems.push(format!("{file_name}: missing {key}."));
        }
    }
    if let Some(id) = field("ID") {
        if !is_slug(id) {
            problems.push(format!("{file_name}: ID must be a lowercase slug."));
        }
        if let Some(first) = ids.insert(id.to_string(), file.to_path_buf()) {
            problems.push(format!(
                "{file_name}: duplicate ID {id} (also {}).",
                first.display()
            ));
        }
    }
    let status = field("Status");
    if status.is_some_and(|s| !matches!(s, "exploring" | "stable")) {
        problems.push(format!("{file_name}: Status must be exploring or stable."));
    }
    let visual = field("Visual policy");
    if visual.is_some_and(|v| !matches!(v, "toolkit" | "specified")) {
        problems.push(format!(
            "{file_name}: Visual policy must be toolkit or specified."
        ));
    }
    if status == Some("stable") && field("Validation source").is_none() {
        problems.push(format!(
            "{file_name}: stable requires Validation source (developer instruction, not \
             inferred approval)."
        ));
    }
    visual == Some("specified")
}

/// Behavior sections filled, visual references present when specified, every
/// reference resolving relative to the contract.
fn check_body(
    root_dir: &RootDir<'_>,
    file: &Path,
    text: &str,
    specified: bool,
    required: &ExperienceDefaults,
    problems: &mut Vec<String>,
) {
    for heading in &required.required_sections {
        if markdown::section(text, heading).is_empty() {
            problems.push(format!(
                "{}: missing or empty {heading} section.",
                file.display()
            ));
        }
    }
    if specified && markdown::links(&markdown::section(text, "Visual references")).is_empty() {
        problems.push(format!(
            "{}: specified requires links under Visual references.",
            file.display()
        ));
    }
    for href in markdown::links(text) {
        target(root_dir, file, &href, problems);
    }
}

/// Where a reference leads: `None` for a well-formed web URL (not fetched) or a problem.
/// An in-document anchor resolves to the file itself; its content is not checked.
fn target(
    root_dir: &RootDir<'_>,
    file: &Path,
    href: &str,
    problems: &mut Vec<String>,
) -> Option<PathBuf> {
    if markdown::is_http(href) {
        if markdown::is_valid_http_url(href) {
            return None;
        }
    } else if !markdown::has_scheme(href)
        && let Some(local) = markdown::percent_decode(before_anchor(href))
    {
        if local.is_empty() {
            return Some(file.to_path_buf());
        }
        let resolved = normalize(&parent(file).join(local));
        if root_dir.is_file(&resolved) {
            return Some(resolved);
        }
    }
    problems.push(format!(
        "{}: invalid or missing reference {href}.",
        file.display()
    ));
    None
}

fn before_anchor(href: &str) -> &str {
    href.split('#').next().unwrap_or(href)
}

/// `^[a-z0-9]+(-[a-z0-9]+)*$`
fn is_slug(id: &str) -> bool {
    id.split('-').all(|part| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    })
}
