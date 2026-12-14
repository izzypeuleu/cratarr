//! What's New, the server's half (UC02; the page's is UC03, `web/src/lib/whatsNewRule.ts`): the running release's notes, read from
//! its What's New page (`docs/whats-new-<minor>.md`, RELEASING.md step 1) into parts, each a heading and its lines, and whether an
//! account has seen them (UC-Q2 (a), UC-Q3 (a)). Pure: the page's text and what the account saw come in, the answer goes out.
//!
//! A newer release's notes, from its release, would be an outside lookup, and every lookup is a job: 0.19 adds no feature, so
//! `newer` is never said here (UC-Q2 (a)'s second half waits for a release check of its own).

use serde::Serialize;

/// One part of a version's notes: its heading (none for the opening lines) and its lines, as plain text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Part {
    pub heading: Option<String>,
    pub lines: Vec<String>,
}

/// One version's notes; `newer`: a release newer than the one running (never said yet, see the module).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    pub version: String,
    pub newer: bool,
    pub parts: Vec<Part>,
}

/// What `GET /api/whats-new` answers: whether this account has something it has not seen, and the notes, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WhatsNew {
    pub unread: bool,
    pub notes: Vec<Note>,
}

/// The release's minor, as its What's New page is named: "0.18" of "0.18.9"; none for what is no version.
pub fn minor(version: &str) -> Option<&str> {
    let mut dots = version.match_indices('.');
    let (_, second) = (dots.next()?, dots.next());
    let end = second.map_or(version.len(), |(i, _)| i);
    let head = &version[..end];
    head.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some(head).filter(|h| h.contains('.'))
}

/// `running`'s notes from its What's New page, and whether an account that last saw `seen` has seen them: unread while what it saw
/// is not the running version, a fresh account (none seen) too. No parts, no notes: nothing to show, nothing unread.
pub fn answer(running: &str, page: &str, seen: Option<&str>) -> WhatsNew {
    let parts = parts(page);
    if parts.is_empty() {
        return WhatsNew { unread: false, notes: Vec::new() };
    }
    WhatsNew { unread: seen != Some(running), notes: vec![Note { version: running.to_string(), newer: false, parts }] }
}

/// A What's New page as parts: its title ("# ") left out; the lines before the first "## " a part with no heading; each "## " a part
/// with that heading; a bullet ("- ") a line, its indented continuation joined to it; a paragraph's lines one line. Links read as their
/// text, and `**` and backticks go. A part with no lines is left out.
pub fn parts(page: &str) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    let mut part = Part { heading: None, lines: Vec::new() };
    let mut line: Option<String> = None;
    let end_line = |part: &mut Part, line: &mut Option<String>| {
        if let Some(l) = line.take() {
            let l = plain(l.trim());
            if !l.is_empty() {
                part.lines.push(l);
            }
        }
    };
    for raw in page.lines() {
        let text = raw.trim_end();
        let trimmed = text.trim_start();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            end_line(&mut part, &mut line);
            let done = std::mem::replace(&mut part, Part { heading: Some(plain(heading.trim())), lines: Vec::new() });
            if !done.lines.is_empty() {
                out.push(done);
            }
        } else if trimmed.starts_with("# ") && trimmed[2..].trim_start().chars().next().is_some() && text == trimmed {
            // The page's title: its version is said by the note.
            end_line(&mut part, &mut line);
        } else if trimmed.is_empty() {
            end_line(&mut part, &mut line);
        } else if let Some(bullet) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            end_line(&mut part, &mut line);
            line = Some(bullet.to_string());
        } else {
            match line.as_mut() {
                Some(l) => {
                    l.push(' ');
                    l.push_str(trimmed);
                }
                None => line = Some(trimmed.to_string()),
            }
        }
    }
    end_line(&mut part, &mut line);
    if !part.lines.is_empty() {
        out.push(part);
    }
    out
}

/// Markdown's inline marks read as plain text: `[text](link)` as its text, `**` and backticks gone.
fn plain(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        if c[i] == '[' {
            // A link: its text, where a "](" and its ")" follow.
            if let Some(close) = (i + 1..c.len()).find(|&j| c[j] == ']') {
                if c.get(close + 1) == Some(&'(') {
                    if let Some(end) = (close + 2..c.len()).find(|&j| c[j] == ')') {
                        out.extend(&c[i + 1..close]);
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        if c[i] == '*' && c.get(i + 1) == Some(&'*') {
            i += 2;
            continue;
        }
        if c[i] == '`' {
            i += 1;
            continue;
        }
        out.push(c[i]);
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UC-Q2 (a): a What's New page as parts. Hand vectors: the title left out, the opening lines a part with no heading, each "## "
    /// a part, a bullet's continuation joined, a paragraph one line, links as their text, `**` and backticks gone.
    #[test]
    fn a_whats_new_page_is_read_into_parts() {
        let page = "# What's new in 0.18\n\
                    \n\
                    Since 0.17.0-p1. The data model\n\
                    ([0106](decisions/0106-the-server-crate-split.md)), in small crates.\n\
                    \n\
                    **At the first start** the step moves `signals.sqlite`.\n\
                    \n\
                    ## Records\n\
                    \n\
                    - **One id each,** and its menu\n  offers only what you may do.\n\
                    - A second line.\n\
                    \n\
                    ## Empty\n\
                    \n\
                    ## 0.18.9\n\
                    \n\
                    - **A comma** takes no space: \"Rowan Fell, Oda Brenn\".\n";
        let p = parts(page);
        assert_eq!(
            p,
            vec![
                Part {
                    heading: None,
                    lines: vec!["Since 0.17.0-p1. The data model (0106), in small crates.".into(), "At the first start the step moves signals.sqlite.".into()],
                },
                Part { heading: Some("Records".into()), lines: vec!["One id each, and its menu offers only what you may do.".into(), "A second line.".into()] },
                Part { heading: Some("0.18.9".into()), lines: vec!["A comma takes no space: \"Rowan Fell, Oda Brenn\".".into()] },
            ]
        );
    }

    /// A bracket that is no link stays as written; a page of nothing but its title has no parts.
    #[test]
    fn what_is_no_link_stays_and_a_bare_title_has_no_parts() {
        assert_eq!(plain("a [b] c (d) and [e](f)"), "a [b] c (d) and e");
        assert!(parts("# What's new in 0.19\n\n").is_empty());
    }

    /// The release's minor names its page.
    #[test]
    fn a_versions_minor() {
        assert_eq!(minor("0.18.9"), Some("0.18"));
        assert_eq!(minor("0.18"), Some("0.18"));
        assert_eq!(minor("1.2.3-rc1"), Some("1.2"));
        assert_eq!(minor("0"), None);
        assert_eq!(minor("x.y.z"), None);
        assert_eq!(minor(""), None);
    }

    /// UC-Q3 (a): unread while what the account saw is not the running version, a fresh account too; seen, not unread; one note,
    /// the running version's, never said newer; a page with no parts, nothing to show and nothing unread.
    #[test]
    fn who_has_not_seen_the_running_releases_notes() {
        let page = "# What's new\n\n## A\n\n- one\n";
        let fresh = answer("0.18.9", page, None);
        assert!(fresh.unread, "a fresh account: unread");
        assert_eq!(fresh.notes.iter().map(|n| (n.version.as_str(), n.newer)).collect::<Vec<_>>(), [("0.18.9", false)]);
        assert!(answer("0.18.9", page, Some("0.18.8")).unread, "seen an older release's: unread");
        assert!(!answer("0.18.9", page, Some("0.18.9")).unread, "seen this one's: read");
        assert_eq!(answer("0.18.9", "# What's new\n", None), WhatsNew { unread: false, notes: Vec::new() });
    }
}
