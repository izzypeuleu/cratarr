//! A label put out everywhere (SCENARIOS-DC3 LBL.7, T-DC3-23; decision 0083's way, as an artist's): kept by the label's id for life
//! (`la-<n>`) in the account's own list, never by a name or a crate's label word. Every record tied to it, by any of its labels, is out
//! for the account where 0083 puts an artist out: its crates, Radio and Autoplay, Discover and Home's picks. The server and a device
//! read this one rule over the same ids: the catalogue's ties on the server, the index's records' label ids on a device.
//!
//! And a crate's "Label is" (UPG.10): a value kept by id matches the records tied to that label; a name no label here has stays by
//! name, matched as before the step (T-NAMES-8's way), until a label of the name exists.

use std::collections::HashSet;

/// What a label's id begins with.
pub const LABEL: &str = "la-";

/// Whether an entry is a label's id for life (`la-<n>`).
pub fn by_id(entry: &str) -> bool {
    entry.strip_prefix(LABEL).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether a record tied to these labels (`labels`: their ids) is out for an account whose everywhere list is `out` (its artists'
/// entries and its labels' ids together: an id says what it is): one of its labels is on it. Never by a name.
pub fn out_of<S: AsRef<str>>(labels: &[S], out: &HashSet<String>) -> bool {
    !out.is_empty() && labels.iter().any(|l| by_id(l.as_ref()) && out.contains(l.as_ref()))
}

/// Whether a file's record is what a "Label is" value names (UPG.10): a label by id among its record's labels (`ids`); else, a name
/// no label here has, one of its label words (`names`) in any case. Never a name matched against an id or an id against a name.
pub fn label_is<S: AsRef<str>, N: AsRef<str>>(ids: &[S], names: &[N], value: &str) -> bool {
    if by_id(value) {
        ids.iter().any(|l| l.as_ref() == value)
    } else {
        names.iter().any(|n| n.as_ref().eq_ignore_ascii_case(value))
    }
}
