//! A file's multi-value ARTISTS holding the others joined (SCENARIOS-JA, 0.19.x): "Susumu Yokota & Rothko" beside Susumu Yokota and
//! Rothko is a join, and the record is by the two, unless a source backs the joined value (an id in the files names it, a source's
//! artist of that name is tied, or it has records of its own). Pure: every reader of ARTISTS hands its values and what backs each.

/// What backs one ARTISTS value as an artist of its own (JA.2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Backed {
    /// An id in the files names it (its MusicBrainz artist id beside the others').
    pub id_in_files: bool,
    /// A source's artist (MusicBrainz or Discogs) of that name is tied.
    pub source_tied: bool,
    /// It has records of its own.
    pub own_records: bool,
}

impl Backed {
    pub fn any(self) -> bool {
        self.id_in_files || self.source_tied || self.own_records
    }
}

/// Whether `value` is made only of two or more of `others` (not necessarily all) joined, in any order, each once, by "&", "and", "x", "feat." or a comma
/// (JA.3); compared without case or extra spaces.
pub fn is_join(value: &str, others: &[&str]) -> bool {
    let others: Vec<String> = others.iter().map(|o| plain(o)).collect();
    let mut used = vec![false; others.len()];
    joined(&plain(value), &others, &mut used, 0)
}

/// The ARTISTS values kept, in their order: each but a join no source backs (JA.1, JA.2, JA.4).
pub fn artists_kept<'a>(values: &[(&'a str, Backed)]) -> Vec<&'a str> {
    values
        .iter()
        .enumerate()
        .filter(|(i, (v, backed))| {
            let others: Vec<&str> = values.iter().enumerate().filter(|(j, _)| j != i).map(|(_, (o, _))| *o).collect();
            backed.any() || !is_join(v, &others)
        })
        .map(|(_, (v, _))| *v)
        .collect()
}

/// A value as compared: its case folded, its spaces one.
fn plain(v: &str) -> String {
    v.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The joiners between two names: signs, which need no space ("," and "&"), and words, which need a space on each side.
const SIGNS: [&str; 2] = [",", "&"];
const WORDS: [&str; 3] = ["and", "x", "feat."];

/// Whether `rest` is unused names of `others` joined, `count` already read: a name, then the end (two names or more) or a joiner and
/// the rest. Tried name by name, so a name holding a joiner itself ("Malcolm X") still reads whole.
fn joined(rest: &str, others: &[String], used: &mut [bool], count: usize) -> bool {
    for k in 0..others.len() {
        let name = others[k].as_str();
        if used[k] || name.is_empty() || !rest.starts_with(name) {
            continue;
        }
        let after = &rest[name.len()..];
        used[k] = true;
        if after.is_empty() {
            if count + 1 >= 2 {
                return true;
            }
        } else if let Some(next) = after_joiner(after) {
            if joined(next, others, used, count + 1) {
                return true;
            }
        }
        used[k] = false;
    }
    false
}

/// What follows a joiner at the start of `after` (a name just read), none where none starts it.
fn after_joiner(after: &str) -> Option<&str> {
    let trimmed = after.trim_start();
    for sign in SIGNS {
        if let Some(next) = trimmed.strip_prefix(sign) {
            return Some(next.trim_start());
        }
    }
    if trimmed.len() == after.len() {
        return None;
    }
    for word in WORDS {
        if let Some(next) = trimmed.strip_prefix(word) {
            if next.starts_with(' ') {
                return Some(next.trim_start());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests;
