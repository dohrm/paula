//! The status guard: an agent may write `Proposed`; any other status needs a commit,
//! so a record's status line is compared with HEAD.

use std::sync::LazyLock;

use regex::Regex;

use super::corpus::{Corpus, Located, locate};
use super::{AdrError, CHECK, pattern};
use crate::report::Report;
use crate::support::git::{self, Discovered, Head};
use crate::support::text;

static STATUS_LINE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?m)^-\s*\*\*Status\*\*:\s*(\S+)"));

/// What the status guard can compare a record against.
pub(super) enum Guard<'a> {
    /// Outside a repository there is no history: only the status words are checked.
    NoRepository,
    /// A repository with no commit yet: nothing to compare against either.
    NoCommit,
    Head {
        repo: &'a git::Repo,
        /// The corpus dir, repo-root-relative ([`Located`]).
        dir: Located,
    },
}

impl<'a> Guard<'a> {
    pub(super) fn new(corpus: &Corpus, git: &'a Discovered) -> Result<Self, AdrError> {
        let Discovered::Found(repo) = git else {
            return Ok(Self::NoRepository);
        };
        Ok(match repo.head(GUARD)? {
            Head::Unborn => Self::NoCommit,
            Head::Born(_) => Self::Head {
                repo,
                dir: locate(corpus, repo)?,
            },
        })
    }

    /// Says why the guard compared nothing, when it did not.
    pub(super) fn explain(&self, report: &mut Report) {
        match self {
            Self::NoRepository => {
                report.say(&format!(
                    "{CHECK}: not a git repository, so there is no history to compare against."
                ));
                report.say(
                    "  The guard becomes real once the directory is a repository with a commit.",
                );
            }
            Self::NoCommit => {
                report.say(&format!(
                    "{CHECK}: no commit yet, so there is nothing to compare against."
                ));
                report.say("  The guard becomes real with the repository's first commit.");
            }
            Self::Head { .. } => {}
        }
    }
}

const GUARD: &str = "the status guard";

/// The status-line verdict for one record, `None` when it is in order. `record` is
/// its path as messages show it, and its file name.
pub(super) fn status_problem(
    corpus: &Corpus,
    guard: &Guard<'_>,
    (shown, name): (&str, &str),
    text: &str,
    visible: &str,
) -> Result<Option<String>, AdrError> {
    let Some(status) = status_of(visible) else {
        return Ok(Some(format!("{shown}: no '- **Status**:' line.")));
    };
    let known = &corpus.builtin.statuses;
    if !known.iter().any(|k| k == status) {
        return Ok(Some(format!(
            "{shown}: unknown status '{status}' — expected one of {}.",
            known.join(", ")
        )));
    }
    // Anything an agent is allowed to write needs no further proof.
    let Guard::Head { repo, dir } = guard else {
        return Ok(None);
    };
    if status == "Proposed" {
        return Ok(None);
    }
    // A corpus outside the work tree tracks nothing.
    let path = dir.as_deref().map(|d| {
        if d.is_empty() {
            name.to_owned()
        } else {
            format!("{d}/{name}")
        }
    });
    let tracked = match &path {
        Some(p) => repo.is_tracked(p, GUARD)?,
        None => false,
    };
    let (Some(path), true) = (path, tracked) else {
        return Ok(Some(format!(
            "{shown}: a new ADR must be 'Proposed' — accepting it is the human's call."
        )));
    };
    let committed = repo.at_head(&path, GUARD)?.unwrap_or_default();
    let moved = status_lines(&String::from_utf8_lossy(&committed)) != status_lines(text);
    Ok(moved.then(|| {
        format!(
            "{shown}: the status line changed to '{status}' without a commit.\n  \
             An agent may amend an ADR's prose; moving its status is the human's act."
        )
    }))
}

/// Every status line, in order: what a diff against HEAD would show as added or
/// removed when it differs. Only the status line is compared, so amending the prose
/// of an accepted record stays green; so does a copy whose only change is its line
/// endings ([`text::LINE_ENDINGS`]), on either side.
fn status_lines(text: &str) -> Vec<&str> {
    text::lines(text)
        .filter(|line| {
            line.strip_prefix('-')
                .is_some_and(|rest| rest.trim_start().starts_with("**Status**:"))
        })
        .collect()
}

/// The first word of the record's status line.
fn status_of(text: &str) -> Option<&str> {
    STATUS_LINE
        .captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
}

#[cfg(test)]
mod tests;
