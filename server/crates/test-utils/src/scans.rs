//! Which functions of a file read Cratarr's code as text (SCENARIOS-S3 K7, its slice 1: the no-new-scan ratchet). Every check
//! reads the sources through [`crate::code`] (`tests/guard.rs` holds that), so a scan is a call of one of its readers
//! ([`READERS`]); the function it stands in is the scan, named by the nearest `fn` above it that encloses it (a line indented
//! less than the call, or the call's own line). A call in a comment is none. Pure. `rustfmt`'s indentation is what tells an
//! enclosing function from one that ended above the call.

/// [`crate::code`]'s functions that read files of code; its pure ones (`declared`, `included`, `blank`, `test_only`) read nothing.
pub const READERS: [&str; 8] = ["production", "file", "module", "files", "walk", "whole", "rust_files", "server_sources"];

/// The functions of `text` (a Rust file, whole) that call one of [`READERS`] as `code::<reader>(`, each once, in the order they
/// first do; `<item>` for a call outside any function (a `const` or `static`'s value).
pub fn readers(text: &str) -> Vec<String> {
    let calls: Vec<String> = READERS.iter().map(|r| format!("code::{r}(")).collect();
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("//") || !calls.iter().any(|c| line.contains(c.as_str())) {
            continue;
        }
        let indent = indent_of(line);
        let name = (0..=i).rev().find_map(|j| fn_name(lines[j]).filter(|_| j == i || indent_of(lines[j]) < indent)).unwrap_or("<item>");
        if !out.iter().any(|o| o == name) {
            out.push(name.to_string());
        }
    }
    out
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The function a line declares (`fn x`, `pub(crate) async fn x`, `const fn x`), if it declares one.
fn fn_name(line: &str) -> Option<&str> {
    let mut rest = line.trim_start();
    if let Some(r) = rest.strip_prefix("pub") {
        if r.starts_with('(') {
            rest = r.split_once(')').map_or(r, |(_, after)| after).trim_start();
        } else if r.starts_with(char::is_whitespace) {
            rest = r.trim_start();
        }
    }
    for kw in ["const ", "async ", "unsafe "] {
        if let Some(r) = rest.strip_prefix(kw) {
            rest = r.trim_start();
        }
    }
    let r = rest.strip_prefix("fn ")?.trim_start();
    let end = r.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(r.len());
    (end > 0).then(|| &r[..end])
}

#[cfg(test)]
mod tests;
