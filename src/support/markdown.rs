//! The little Markdown the checks need, read line by line as the oracle's regular
//! expressions do. No parser: a document is judged on the text a reader sees.

/// Targets of `](target` — the index-to-unit links. Stops at `)`, whitespace or `#`.
pub fn link_targets(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        let after = rest.get(at + 2..).unwrap_or("");
        let len = after
            .find(|c: char| c == ')' || c == '#' || c.is_whitespace())
            .unwrap_or(after.len());
        if let Some(target) = after.get(..len).filter(|t| !t.is_empty()) {
            out.push(target);
        }
        rest = after.get(len..).unwrap_or("");
    }
    out
}

/// Destinations of inline links `[text](dest)` or `[text](<dest> "title")`, angle
/// brackets removed.
pub fn links(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(offset) = text.get(from..).and_then(|t| t.find('[')) {
        let open = from + offset;
        match link_at(text, open) {
            Some((dest, end)) => {
                let dest = dest.strip_prefix('<').unwrap_or(dest);
                out.push(dest.strip_suffix('>').unwrap_or(dest).to_string());
                from = end;
            }
            None => from = open + 1,
        }
    }
    out
}

/// The link opening at byte `open` (a `[`): its raw destination and the byte after `)`.
fn link_at(text: &str, open: usize) -> Option<(&str, usize)> {
    let rest = text.get(open + 1..)?;
    let close = rest.find(']')?;
    let after = rest.get(close + 1..)?.strip_prefix('(')?;
    let end = |tail: &str| text.len() - tail.len();
    if after.starts_with('<') {
        let gt = after.get(1..)?.find('>').map(|i| i + 1);
        if let Some(gt) = gt.filter(|&gt| gt > 1)
            && let Some((dest, tail)) = after.split_at_checked(gt + 1)
            && let Some(tail) = closing(tail)
        {
            return Some((dest, end(tail)));
        }
    }
    let len = after
        .find(|c: char| c == ')' || c.is_whitespace())
        .unwrap_or(after.len());
    if len == 0 {
        return None;
    }
    let (dest, tail) = after.split_at_checked(len)?;
    closing(tail).map(|tail| (dest, end(tail)))
}

/// An optional ` "title"`, then `)`: what follows it.
fn closing(tail: &str) -> Option<&str> {
    if let Some(rest) = tail.strip_prefix(')') {
        return Some(rest);
    }
    let titled = tail.trim_start();
    if titled.len() == tail.len() {
        return None;
    }
    let title = titled.strip_prefix('"')?;
    let quote = title.find('"')?;
    title.get(quote + 1..)?.strip_prefix(')')
}

/// The text with fenced code blocks (``` or ~~~, closed by the same fence) blanked: a
/// quoted template is not the document's own content.
pub fn without_code(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<&str> = Vec::with_capacity(lines.len());
    let mut i = 0;
    while let Some(&line) = lines.get(i) {
        // An opening fence needs a line after it.
        let fence = fence_run(line).filter(|_| i + 1 < lines.len());
        match fence.and_then(|(ch, n)| fence_close(&lines, i, ch, n)) {
            Some(close) => {
                out.push("");
                i = close + 1;
            }
            None => {
                out.push(line);
                i += 1;
            }
        }
    }
    out.join("\n")
}

/// The fence character and the length of its run, when `line` opens with 3 or more.
fn fence_run(line: &str) -> Option<(char, usize)> {
    let ch = line.chars().next().filter(|&c| c == '`' || c == '~')?;
    let n = line.chars().take_while(|&c| c == ch).count();
    (n >= 3).then_some((ch, n))
}

/// The line closing a fence opened at `open`: the longest fence first, then shorter
/// ones, each closed by the first line holding exactly that fence.
fn fence_close(lines: &[&str], open: usize, ch: char, run: usize) -> Option<usize> {
    (3..=run).rev().find_map(|len| {
        let fence: String = std::iter::repeat_n(ch, len).collect();
        lines
            .iter()
            .enumerate()
            .skip(open + 1)
            .find(|(_, l)| {
                l.strip_prefix(fence.as_str())
                    .is_some_and(|rest| rest.chars().all(char::is_whitespace))
            })
            .map(|(j, _)| j)
    })
}

/// The text before the first `## ` heading: where metadata fields live.
pub fn header(text: &str) -> String {
    text.split('\n')
        .take_while(|l| !l.starts_with("## "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The trimmed body of the first `## <heading>` section; empty when absent.
pub fn section(text: &str, heading: &str) -> String {
    let mut body: Option<Vec<&str>> = None;
    for line in text.split('\n') {
        if let Some(title) = line.strip_prefix("## ") {
            if body.is_some() {
                break;
            }
            if title.trim() == heading {
                body = Some(Vec::new());
            }
        } else if let Some(lines) = body.as_mut() {
            lines.push(line);
        }
    }
    body.map(|lines| lines.join("\n").trim().to_string())
        .unwrap_or_default()
}

/// `- **Key**: value` lines, in order, values trimmed.
pub fn fields(header: &str) -> Vec<(&str, &str)> {
    header
        .split('\n')
        .filter_map(|line| {
            let rest = line.strip_prefix("- **")?;
            let star = rest.find('*')?;
            let (key, tail) = rest.split_at(star);
            let value = tail.strip_prefix("**:")?;
            let value = value.split('\r').next().unwrap_or("");
            (!key.is_empty()).then_some((key, value.trim()))
        })
        .collect()
}

/// `## Phase` headings: the legacy single-file plan's unit marker.
pub fn phase_headings(text: &str) -> usize {
    let lines: Vec<&str> = text.split('\n').collect();
    let last = lines.len().saturating_sub(1);
    lines
        .iter()
        .enumerate()
        .filter(|(i, line)| {
            let Some(rest) = line.strip_prefix("##") else {
                return false;
            };
            let Some(after) = rest.trim_start().strip_prefix("Phase") else {
                return false;
            };
            // `Phase` ends the line: the newline after it is the whitespace.
            after.chars().next().map_or(*i < last, char::is_whitespace)
        })
        .count()
}

/// Headings (`#` to `######`) that say `(continued)`, case-insensitive, trimmed.
pub fn continued_headings(text: &str) -> Vec<&str> {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .filter(|line| {
            let hashes = line.chars().take_while(|&c| c == '#').count();
            let Some(after) = line.get(hashes..) else {
                return false;
            };
            (1..=6).contains(&hashes)
                && after.starts_with(char::is_whitespace)
                && after.to_ascii_lowercase().contains("(continued)")
        })
        .map(str::trim)
        .collect()
}

/// `^[a-z]+:` — a scheme of letters (the index-link filter).
pub fn has_letter_scheme(href: &str) -> bool {
    href.find(':').is_some_and(|colon| {
        colon > 0
            && href
                .get(..colon)
                .is_some_and(|s| s.chars().all(|c| c.is_ascii_alphabetic()))
    })
}

/// `^[a-z][a-z0-9+.-]*:` — any URI scheme.
pub fn has_scheme(href: &str) -> bool {
    let Some(colon) = href.find(':') else {
        return false;
    };
    let Some(scheme) = href.get(..colon) else {
        return false;
    };
    scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

/// `decodeURIComponent`: `None` on a malformed escape or bytes that are not UTF-8.
pub fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let hi = hex(*bytes.get(i + 1)?)?;
            let lo = hex(*bytes.get(i + 2)?)?;
            out.push(hi * 16 + lo);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex(b: u8) -> Option<u8> {
    char::from(b)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

/// An `http(s)://` URL with a host and, if any, a numeric port. The oracle asks a full
/// WHATWG parser; this keeps the part that catches a mistyped reference.
pub fn is_valid_http_url(href: &str) -> bool {
    let lower = href.to_ascii_lowercase();
    let scheme_len = if lower.starts_with("https://") {
        8
    } else if lower.starts_with("http://") {
        7
    } else {
        return false;
    };
    let rest = href.get(scheme_len..).unwrap_or("");
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let (host, port) = match host_port.rfind(':') {
        Some(colon) if !host_port.ends_with(']') => (
            host_port.get(..colon).unwrap_or(""),
            host_port.get(colon + 1..).unwrap_or(""),
        ),
        Some(_) | None => (host_port, ""),
    };
    !host.is_empty()
        && !host.contains(|c: char| c.is_whitespace() || "<>^|".contains(c))
        && port.chars().all(|c| c.is_ascii_digit())
        && port.parse::<u32>().map_or(port.is_empty(), |p| p <= 65_535)
}

/// `^https?://`, case-insensitive.
pub fn is_http(href: &str) -> bool {
    let lower = href.get(..8).unwrap_or(href).to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// A Markdown file that holds content: every `.md` but a README, which describes its
/// directory instead of being one of its records, units or contracts.
pub fn is_content_file(name: &str) -> bool {
    name.ends_with(".md") && name.to_lowercase() != "readme.md"
}

#[cfg(test)]
mod tests;
