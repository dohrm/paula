//! Text as the checks read it, line by line.

/// The line endings every reader recognises: Unix's `\n` and Windows' `\r\n`. Both on
/// every platform: a repository moves between machines, and a file checked out or
/// edited on one keeps its endings on the other. Every ending ends with `\n`.
pub const LINE_ENDINGS: [&str; 2] = ["\n", "\r\n"];

/// The lines of `text`, each without its ending, whichever of [`LINE_ENDINGS`] it is.
pub fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(without_ending)
}

/// `line` (already split at `\n`) without what precedes `\n` in its ending.
fn without_ending(line: &str) -> &str {
    LINE_ENDINGS
        .iter()
        .filter_map(|ending| ending.strip_suffix('\n'))
        .filter(|rest| !rest.is_empty())
        .find_map(|rest| line.strip_suffix(rest))
        .unwrap_or(line)
}

#[cfg(test)]
mod tests;
