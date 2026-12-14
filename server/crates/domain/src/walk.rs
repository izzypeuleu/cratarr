//! What a walk of a library folder says of each file it knew (the owner 2026-11-29: after the NAS's TOS 7 update production could read
//! 761 of Music's 27,886 files for two and a half hours, and its library showed 12,861 songs). A file the walk found is there; a file
//! under a folder the walk could not read, or that it could not read itself, is unread: kept as it was, never gone, and not counted
//! as missing; any other file it knew and did not find is missing (the walk's guard, R19a, judges those).

/// A known file as one walk saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// Found where it was.
    Found,
    /// Under what the walk could not read (a folder, or the file itself): nothing is known of it, so nothing of it changes.
    Unread,
    /// Not found, though everything above it was read.
    Missing,
}

/// How a walk saw the known file at `rel` (relative to the folder, with "/"): `found` whether the walk listed it, `unread` the places
/// (folders and files, relative the same way) the walk could not read. A place covers itself and what lies under it, by whole names:
/// "A" covers "A/01.flac", not "AB/01.flac"; "", the folder itself (an entry of it that could not be read), covers everything.
pub fn seen(rel: &str, found: bool, unread: &[String]) -> Seen {
    if found {
        return Seen::Found;
    }
    let covered = |place: &String| place.is_empty() || rel == place || rel.strip_prefix(place.as_str()).is_some_and(|rest| rest.starts_with('/'));
    if unread.iter().any(covered) { Seen::Unread } else { Seen::Missing }
}

#[cfg(test)]
mod tests {
    use super::{Seen, seen};

    /// The table: found wins; an unreadable folder covers what lies under it by whole names; an unreadable file covers itself.
    #[test]
    fn a_file_under_what_could_not_be_read_is_unread() {
        let unread = |places: &[&str]| places.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        for (rel, found, places, want) in [
            ("A/01.flac", true, unread(&[]), Seen::Found),
            ("A/01.flac", false, unread(&[]), Seen::Missing),
            ("A/01.flac", false, unread(&["A"]), Seen::Unread),
            ("A/B/01.flac", false, unread(&["A"]), Seen::Unread),
            ("A/B/01.flac", false, unread(&["A/B"]), Seen::Unread),
            ("A/C/01.flac", false, unread(&["A/B"]), Seen::Missing),
            ("AB/01.flac", false, unread(&["A"]), Seen::Missing),
            ("A/01.flac", false, unread(&["A/01.flac"]), Seen::Unread),
            ("A/02.flac", false, unread(&["A/01.flac"]), Seen::Missing),
            ("A/01.flac", true, unread(&["A"]), Seen::Found),
            ("Z/01.flac", false, unread(&["A", "Y", "Z"]), Seen::Unread),
            ("A/01.flac", false, unread(&[""]), Seen::Unread),
        ] {
            assert_eq!(seen(rel, found, &places), want, "{rel} found={found} unread={places:?}");
        }
    }
}
