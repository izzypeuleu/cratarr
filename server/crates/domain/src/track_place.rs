//! A track's place, its disc and its number, one rule per shown fact (FINDINGS-SF, 0.19's changes): the album's page and an app's
//! album show the one answer. Pure: the library's build hands what it read (its track's place in its record, the file's tags, the
//! file's name) and stores the answer; every door reads what was stored.

/// A disc and a number; either may be unknown. A disc unsaid is read as the first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrackPlace {
    pub disc: Option<u32>,
    pub number: Option<u32>,
}

/// The place shown: its track's place in its record where that has a number (COU.5, T-COU-11); else, part by part, the file's
/// tags, then its name's (WM.25). The same rule names a song's key (COU.9), so the key never moves with it.
pub fn shown_place(record: Option<TrackPlace>, tags: TrackPlace, name: TrackPlace) -> TrackPlace {
    match record {
        Some(place) if place.number.is_some() => place,
        _ => TrackPlace { disc: tags.disc.or(name.disc), number: tags.number.or(name.number) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(disc: Option<u32>, number: Option<u32>) -> TrackPlace {
        TrackPlace { disc, number }
    }

    /// The rule's vectors: (what, record's place, tags', name's) → shown.
    #[test]
    fn a_tracks_place_is_its_records_else_its_tags_else_its_name() {
        let none = at(None, None);
        let cases: [(&str, Option<TrackPlace>, TrackPlace, TrackPlace, TrackPlace); 8] = [
            ("its record's place, whole, over the tags and the name", Some(at(Some(2), Some(7))), at(Some(1), Some(3)), at(None, Some(5)), at(Some(2), Some(7))),
            ("its record's place with no disc: none said", Some(at(None, Some(4))), at(Some(1), Some(3)), none, at(None, Some(4))),
            ("a file with no track tag: its record's place still", Some(at(Some(1), Some(1))), none, none, at(Some(1), Some(1))),
            ("its record's place with no number: the tags', each part", Some(at(Some(2), None)), at(Some(1), Some(3)), none, at(Some(1), Some(3))),
            ("no record: the tags'", None, at(Some(1), Some(9)), at(Some(2), Some(1)), at(Some(1), Some(9))),
            ("no record, no tags: the name's", None, none, at(Some(2), Some(3)), at(Some(2), Some(3))),
            ("the tags' disc, the name's number", None, at(Some(2), None), at(None, Some(6)), at(Some(2), Some(6))),
            ("nothing known", None, none, none, none),
        ];
        for (what, record, tags, name, shown) in cases {
            assert_eq!(shown_place(record, tags, name), shown, "{what}");
        }
    }
}

/// Whether a folder's name is one disc's of a release (X3, MTC-8): "CD1", "CD 2", "Disc 1", "Disk 2 - …". Soulseek's search
/// reads a candidate's disc folders by it, and the library gathers an untagged record's disc folders by their parent. Pure.
pub fn is_disc_folder(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    ["cd", "disc", "disk"].iter().any(|p| n.strip_prefix(p).is_some_and(|rest| rest.trim_start().starts_with(|c: char| c.is_ascii_digit())))
}

/// The folder a record's files gather by when they name no album or no artist (MTC-8): the file's own folder, or, where that is
/// named for a disc, its parent, so one record's disc folders are one. `rel`: the file's path in its library. Pure.
pub fn record_folder(rel: &str) -> &str {
    let dir = rel.rsplit_once('/').map_or("", |(d, _)| d);
    match dir.rsplit_once('/') {
        Some((parent, last)) if is_disc_folder(last) => parent,
        None if is_disc_folder(dir) => "",
        _ => dir,
    }
}

#[cfg(test)]
mod folder_tests {
    use super::*;

    #[test]
    fn a_disc_folder_gathers_by_its_parent() {
        assert!(is_disc_folder("Disc 1") && is_disc_folder("cd2") && is_disc_folder("Disk 3 - Live") && !is_disc_folder("CDs and more"));
        assert_eq!(record_folder("Zimerman/Préludes/CD 2/01 Brouillards.flac"), "Zimerman/Préludes");
        assert_eq!(record_folder("Burgundy Grapes/Lagero (2009)/01 - Intro.mp3"), "Burgundy Grapes/Lagero (2009)");
        assert_eq!(record_folder("CD 1/01.flac"), "");
        assert_eq!(record_folder("01.flac"), "");
    }
}
