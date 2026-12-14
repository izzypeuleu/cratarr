//! Ids the OpenSubsonic API hands out (decision 0030). Songs are Cratarr's own track ids, which survive moves
//! (decision 0011). Albums are records (0100): `al-<record>`, the catalogue's number for life, whatever copies it has
//! and wherever they lie. Artists too: `ar-<id>`, one name one artist until references split them. Each song also has a
//! persistent id from its tags, by which user data finds it again when the catalogue is rebuilt and its track ids
//! renumbered.
//!
//! An album's hash (`album`) is no id any more: it gathers one folder's files of an album, what its tags say, and it is
//! what the first start reads the old ids by.
//!
//! The hashes and persistent ids are translated from Navidrome (`model/id/id.go`, `model/metadata/persistent_ids.go`,
//! `utils/str/str.go`, `consts/consts.go`), Copyright the Navidrome authors, GPL-3.0-or-later
//! (https://github.com/navidrome/navidrome). Changes: Rust; the default specs only (Navidrome makes them configurable);
//! no library id prefix, so an album keeps its hash when it moves from Incoming into Music; Cratarr's tag names
//! (Navidrome's `musicbrainz_trackid` is the release track id, `musicbrainz_releasetrackid` here); ids carry a type
//! prefix (`al-`, `ar-`), as gonic's do, so a bare id says what it is.

use md5::{Digest, Md5};

use cratarr_domain::{identity::artist_key, identity::clear, ids::AlbumGroup, ids::FolderKey};
use cratarr_rules::{ids::ALBUM, ids::ARTIST};

/// Navidrome's `NewHash`: md5 over each part followed by a zero-width space, as 22 base62 characters.
pub fn hash(parts: &[&str]) -> String {
    let mut h = Md5::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update("\u{200b}".as_bytes());
    }
    base62(u128::from_be_bytes(h.finalize().into()))
}

/// Navidrome's `Encode`: a 128-bit value in base 62 (0-9, a-z, A-Z, Go's digit order), zero-padded to 22 characters.
fn base62(mut v: u128) -> String {
    const DIGITS: &[u8; 62] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut out = [b'0'; 22];
    for slot in out.iter_mut().rev() {
        *slot = DIGITS[(v % 62) as usize];
        v /= 62;
    }
    String::from_utf8(out.to_vec()).unwrap_or_default()
}

/// An artist's id as it is served: their number in the catalogue, for life.
pub fn artist(id: i64) -> String {
    format!("{ARTIST}{id}")
}

/// The artist a served id names, where it is one of the catalogue's (`ar-<digits>`).
pub fn artist_number(id: &str) -> Option<i64> {
    id.strip_prefix(ARTIST).filter(|_| for_life(id)).and_then(|n| n.parse().ok())
}

/// What a label's id starts with (0100): a number for life, as an artist's. Only the server knows labels yet, so the prefix
/// is its own, not the rules crate's.
pub const LABEL: &str = "la-";

/// A label's id as it is served: its number in the catalogue, for life.
pub fn label(id: i64) -> String {
    format!("{LABEL}{id}")
}

/// The label a served id names (C56), where it is one of the catalogue's (`la-<digits>`).
pub fn label_number(id: &str) -> Option<i64> {
    id.strip_prefix(LABEL).filter(|n| (1..=15).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse().ok())
}

/// The name's hash, which was an artist's id until 0.16: what a persistent id is made of.
fn artist_hash(name: &str) -> String {
    hash(&[&artist_key(name)])
}

/// The id an artist went by until 0.16, from their key: what the migration moves from.
pub fn old_artist(key: &str) -> String {
    format!("{ARTIST}{}", hash(&[key]))
}

/// Whether an album's or an artist's id is one for life, a number: a hash from before 0.16 is 22 letters and digits.
pub fn for_life(id: &str) -> bool {
    let number = id.strip_prefix(ALBUM).or_else(|| id.strip_prefix(ARTIST));
    number.is_some_and(|n| (1..=15).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The first field group of a spec with any value, its values joined by `\` (Navidrome's `computePID`).
fn first_group(groups: &[Vec<String>]) -> String {
    groups.iter().find(|g| g.iter().any(|v| !v.is_empty())).map(|g| g.join("\\")).unwrap_or_default()
}

/// The album's persistent id, Navidrome's default `musicbrainz_albumid|albumartistid,album,albumversion,releasedate`. `first`: a
/// file's first value of a tag (the store's `ServedRow::first`).
pub fn album_pid<'r>(first: impl Fn(&str) -> Option<&'r str>, album_artist: &str) -> String {
    let release_date = first("releasedate").or(first("date")).unwrap_or("");
    first_group(&[
        vec![first("musicbrainz_albumid").unwrap_or("").to_string()],
        vec![
            artist_hash(album_artist),
            clear(&first("album").unwrap_or("").to_lowercase()),
            // Album version: no tag Cratarr reads holds it.
            String::new(),
            release_date.to_string(),
        ],
    ])
}

/// A record's id as it is served: its number in the catalogue, for life.
pub fn record(record: i64) -> String {
    format!("{ALBUM}{record}")
}

/// The record a served id names, where it is one of the catalogue's (`al-<digits>`); a hash from before 0.16 is none.
pub fn record_number(id: &str) -> Option<i64> {
    id.strip_prefix(ALBUM).filter(|_| for_life(id)).and_then(|n| n.parse().ok())
}

/// The highest number named in `text` as a record's, an artist's or a label's id for life, `al-`, `ar-` or `la-<digits>`, 0 for
/// none: in a column, a key (`like:al-12`, `album:cratarr/al-12`) or a whole JSON store. A hash is no number: it runs on
/// in letters, and 22 digits of one, if it ever came to that, are no id anyone was given.
pub fn highest_named(text: &str) -> i64 {
    [ALBUM, ARTIST, LABEL].into_iter().flat_map(|prefix| numbers_named(text, prefix)).max().unwrap_or(0)
}

/// The artists `text` names by their ids for life (`ar-<digits>`), read as `highest_named` reads an id (RT01b: what names an
/// artist keeps them).
pub fn artists_named(text: &str) -> impl Iterator<Item = i64> + '_ {
    numbers_named(text, ARTIST)
}

/// The labels `text` names by their ids for life (`la-<digits>`), read as `highest_named` reads an id (LBL.9: what names a label
/// keeps it).
pub fn labels_named(text: &str) -> impl Iterator<Item = i64> + '_ {
    numbers_named(text, LABEL)
}

/// The records `text` names by their ids for life (`al-<digits>`), read as `highest_named` reads an id (Z5: what names a record
/// not had keeps it).
pub fn records_named(text: &str) -> impl Iterator<Item = i64> + '_ {
    numbers_named(text, ALBUM)
}

/// The numbers `text` names as ids for life of `prefix`, wherever they are written: not a word that only ends in it, nor one
/// that runs on, nor a hash.
fn numbers_named<'t>(text: &'t str, prefix: &'static str) -> impl Iterator<Item = i64> + 't {
    let word = |c: u8| c.is_ascii_alphanumeric();
    let bytes = text.as_bytes();
    text.match_indices(prefix).filter_map(move |(at, _)| {
        if at > 0 && word(bytes[at - 1]) {
            return None;
        }
        let start = at + prefix.len();
        let digits = bytes[start..].iter().take_while(|b| b.is_ascii_digit()).count();
        let cut_short = bytes.get(start + digits).is_some_and(|b| word(*b));
        if (1..=15).contains(&digits) && !cut_short { text[start..start + digits].parse().ok() } else { None }
    })
}

/// What gathers one folder's files of an album, never an id: the hash of its persistent id. `album_artist` is the album
/// artist as shown (the song's artist when the file names none). `folder` is where the files' rows lie (a parked folder's
/// rows keep their own, SCENARIOS-S3 I4). Outside folder 0 the folder goes in front, as Navidrome's
/// library id, so two folders' files stay two copies. It keeps the form of the ids albums had until 0.16, as the first start
/// finds what was kept under those by it.
pub fn album<'r>(first: impl Fn(&str) -> Option<&'r str>, album_artist: &str, folder: FolderKey) -> AlbumGroup {
    album_at(&album_pid(first, album_artist), folder)
}

/// `album`, from its persistent id: what it was known by, or would have been, in `folder`.
pub fn album_at(pid: &str, folder: FolderKey) -> AlbumGroup {
    let folder = folder.number();
    let at = if folder == 0 { hash(&[pid]) } else { hash(&[&format!("{folder}\\{pid}")]) };
    AlbumGroup::from_raw(format!("{ALBUM}{at}"))
}

/// A song's persistent key (COU.9, T-COU-18): its record's album key, the album its copy settled on (its folder's album and album
/// artist, never a placed file's own tags), and its paired track, its place and title as the record knows them (its track's place,
/// else its file's numbers, else its name's leading number; its title, else its name's). No tag Cratarr may have written decides it,
/// and a file with no tags has one of its own. Worked out the same way at a fresh start, so what is keyed to a song finds it again.
pub fn song_key(album_artist: &str, album: &str, (disc, number): (Option<u32>, Option<u32>), title: &str) -> String {
    let n = |v: Option<u32>| v.map(|v| v.to_string()).unwrap_or_default();
    hash(&[&artist_hash(album_artist), &clear(&album.to_lowercase()), &n(disc.or(number.map(|_| 1))), &n(number), &clear(&title.to_lowercase())])
}

#[cfg(test)]
mod tests {
    use super::*;
            use cratarr_domain::identity::artist_key;
            use cratarr_rules::{ids::ALBUM, ids::ARTIST, ids::song, ids::track_of};

    /// A file's tags, read as the store's `ServedRow` reads them.
    #[derive(Default)]
    struct Row {
        tags: Vec<(String, String)>,
    }

    impl Row {
        fn first(&self, name: &str) -> Option<&str> {
            self.tags.iter().filter(|(n, _)| n == name).map(|(_, v)| v.trim()).find(|v| !v.is_empty())
        }

        fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
            self.tags.iter().filter(move |(n, _)| n == name).map(|(_, v)| v.as_str())
        }
    }

    fn row(tags: &[(&str, &str)]) -> Row {
        Row { tags: tags.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect() }
    }

    /// `album` of a row's tags.
    fn of(row: &Row, album_artist: &str, folder: i64) -> AlbumGroup {
        album(|t| row.first(t), album_artist, FolderKey::of_row(folder))
    }

    #[test]
    fn hashes_are_navidromes() {
        // Expected values computed separately (Python: md5 with the same separator, Go's base-62 digit order).
        assert_eq!(hash(&[""]), "6l2eDCFmY72hS7z8186KZd");
        assert_eq!(hash(&["björk"]), "5vcUvYmuWJAgyxLXEUmaPz");
        assert_eq!(base62(0), "0000000000000000000000");
        assert_eq!(base62(61), "000000000000000000000Z");
        assert_eq!(base62(62), "0000000000000000000010");
        assert_eq!(base62(u128::MAX), "7N42dgm5tFLK9N8MT7fHC7");
    }

    #[test]
    fn an_artists_old_id_is_the_hash_of_their_key() {
        assert_eq!(old_artist(&artist_key("Björk")), "ar-5vcUvYmuWJAgyxLXEUmaPz");
        assert_eq!(old_artist(&artist_key("BJÖRK")), format!("{ARTIST}{}", artist_hash("björk")));
    }

    #[test]
    fn an_id_for_life_is_a_number_and_a_hash_is_not() {
        assert!(for_life("ar-12") && for_life("al-3000001"));
        assert!(!for_life("ar-5vcUvYmuWJAgyxLXEUmaPz") && !for_life("al-1234567890123456789012") && !for_life("ar-") && !for_life("tr-12"));
    }

    #[test]
    fn the_same_artist_whatever_the_case_or_quotes() {
        assert_eq!(artist_key("Guns N’ Roses"), artist_key("guns n' roses"));
        assert_ne!(artist_key("Björk"), artist_key("Bjork"));
    }

    #[test]
    fn a_folders_files_gather_by_their_release_else_their_artist_title_and_date() {
        let tagged = row(&[("album", "Homogenic"), ("musicbrainz_albumid", "b8a7c51f-362c-4dcb-a259-bc6e0095f0a6"), ("date", "1997")]);
        let retitled = row(&[("album", "Homogenic (Remaster)"), ("musicbrainz_albumid", "b8a7c51f-362c-4dcb-a259-bc6e0095f0a6")]);
        assert_eq!(of(&tagged, "Björk", 0), of(&retitled, "Björk", 0), "the release id decides");
        assert_ne!(of(&tagged, "Björk", 0), of(&tagged, "Björk", 1), "each folder gathers its own");
        let plain = row(&[("album", "Homogenic"), ("date", "1997")]);
        assert_eq!(of(&plain, "Björk", 0), of(&row(&[("album", "HOMOGENIC"), ("date", "1997")]), "björk", 0));
        assert_ne!(of(&plain, "Björk", 0), of(&row(&[("album", "Homogenic"), ("date", "1998")]), "Björk", 0));
    }

    /// The ids in `tests/fixtures/0.15` are written down, not made, as nothing here can run 0.15: each must be what 0.15 made
    /// of the tags beside it, or the migration is proved on ids nobody ever had. The tables are the tag's, so what came after
    /// must be missing and what the migration moves must hold a row.
    #[test]
    fn every_id_the_data_of_0_15_names_is_the_hash_of_its_tags() {
        use std::collections::{BTreeMap, BTreeSet};
        let (catalogue, userdata) = (include_str!("../../../tests/fixtures/0.15/catalogue.sql"), include_str!("../../../tests/fixtures/0.15/userdata.sql"));
        let stores = [include_str!("../../../tests/fixtures/0.15/crates.json"), include_str!("../../../tests/fixtures/0.15/users/bob/crates.json")];
        let more = [include_str!("../../../tests/fixtures/0.15/queues.json"), include_str!("../../../tests/fixtures/0.15/journal.sql"), include_str!("../../../tests/fixtures/0.15/convert-queue.json"), include_str!("../../../tests/fixtures/0.15/track-intake.json")];
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(catalogue).unwrap();
        db.execute_batch(userdata).unwrap();

        let mut files: BTreeMap<(i64, String), Row> = BTreeMap::new();
        let mut st = db.prepare("SELECT folder, rel, name, value FROM tags ORDER BY folder, rel, n").unwrap();
        let tags = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))).unwrap();
        for tag in tags {
            let (folder, rel, name, value) = tag.unwrap();
            files.entry((folder, rel)).or_default().tags.push((name, value));
        }
        let (mut albums, mut artists) = (BTreeSet::new(), BTreeSet::new());
        for ((folder, _), row) in &files {
            let by = row.first("albumartist").unwrap();
            // A row can name an album by any place it has had: a folder's id was its place in a list, and Music is one of them.
            albums.extend([of(row, by, *folder), of(row, by, 0), of(row, by, 1), of(row, by, 2)].map(|g| g.as_str().to_string()));
            artists.extend(row.all("artist").chain([by]).map(|n| format!("{ARTIST}{}", artist_hash(n))));
        }
        // A hash is 22 letters and digits: a shorter word that happens to hold the prefix is no id.
        let named = |text: &str, prefix: &str| -> BTreeSet<String> {
            let word = |c: char| c.is_ascii_alphanumeric();
            let hashes = text.match_indices(prefix).filter(|(at, _)| !text[..*at].ends_with(word)).map(|(at, _)| &text[at..at + prefix.len() + text[at + prefix.len()..].chars().take_while(|c| word(*c)).count()]);
            hashes.filter(|id| id.len() == prefix.len() + 22).map(str::to_string).collect()
        };
        for text in std::iter::once(userdata).chain(stores) {
            let (album_ids, artist_ids) = (named(text, ALBUM), named(text, ARTIST));
            assert!(!album_ids.is_empty() && !artist_ids.is_empty(), "the ids there are found");
            assert!(album_ids.is_subset(&albums), "no such album: {:?}", album_ids.difference(&albums).collect::<Vec<_>>());
            assert!(artist_ids.is_subset(&artists), "no such artist: {:?}", artist_ids.difference(&artists).collect::<Vec<_>>());
        }
        for text in more {
            assert!(named(text, ALBUM).is_subset(&albums), "no such album: {text}");
        }

        let tables: BTreeSet<String> = db.prepare("SELECT name FROM sqlite_master WHERE type = 'table'").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        for later in ["records", "handovers", "migration_report", "playlist", "playlist_import", "playlist_item", "playlist_moved", "preference"] {
            assert!(!tables.contains(later), "{later} came after 0.15");
        }
        let columns = |table: &str| -> BTreeSet<String> { db.prepare(&format!("SELECT name FROM pragma_table_info('{table}')")).unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect() };
        assert!(["record", "disc", "number"].iter().all(|c| !columns("tracks").contains(*c)) && !columns("folders").contains("home") && !columns("files").contains("came"));
        let moved = [
            "added", "album_review", "album_tags", "annotation", "record_overrides", "classical_marks", "album_matches", "album_complete", "intake_heard", "record_references",
            "renumber_matched", "discogs_genres", "bandcamp_found", "request", "artist_person", "related_artists", "discography", "imported", "words", "words_asked", "discogs_facts",
            "release_types", "change_at", "change_log", "bookmark", "plays", "scrobble_queue", "track_words", "app_queue", "visual_rating", "playlist_entry_id", "audiomuse", "source_ids",
        ];
        for table in moved {
            assert!(db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get::<_, i64>(0)).unwrap() > 0, "{table} holds a row");
        }
        // A track retired before the migration has no file: the line and the plays on it are kept, missing.
        let retired: i64 = db.query_row("SELECT count(*) FROM tracks WHERE retired_at IS NOT NULL AND id NOT IN (SELECT track FROM files)", [], |r| r.get(0)).unwrap();
        assert_eq!(retired, 1);
    }

    /// What a lost catalogue's floor is taken from: an id for life wherever it is written, and never a hash that begins
    /// with digits, or one album's name would lift every id by a number nobody chose.
    #[test]
    fn the_highest_id_named_is_found_in_any_text_and_a_hash_is_none() {
        assert_eq!(highest_named("al-12"), 12);
        assert_eq!(highest_named("album:cratarr/al-7"), 7);
        assert_eq!(highest_named("like:ar-30"), 30);
        assert_eq!(highest_named(r#"{"of":"al-4","seeds":["ar-9","al-2"]}"#), 9);
        assert_eq!(highest_named("al-1 al-3 al-2"), 3);
        assert_eq!(highest_named("al-5vcUvYmuWJAgyxLXEUmaPz"), 0, "a hash");
        assert_eq!(highest_named("al-0000000000000000000012"), 0, "a hash of digits alone");
        assert_eq!(highest_named("tr-99 normal-12 al-"), 0, "no record's");
        assert_eq!(artists_named(r#"{"of":"al-4","seeds":["ar-9","ar-12x","like:ar-30@20"],"star":"bar-7"}"#).collect::<Vec<_>>(), [9, 30], "an artist's, as an id is read");
    }

    /// Changed by design (COU.9, T-COU-18): a song's key is its album and its place and title on it, never a release track id from the
    /// tags.
    #[test]
    fn a_song_is_its_place_and_title_on_its_album() {
        let a = song_key("A", "X", (None, Some(1)), "One");
        assert_ne!(a, song_key("A", "X", (None, Some(2)), "One"), "another place");
        assert_ne!(a, song_key("A", "Y", (None, Some(1)), "One"), "another album");
        assert_eq!(a, song_key("A", "X", (Some(1), Some(1)), "one"), "disc 1 by default, the title folded");
        assert_eq!(track_of(&song(42)), Some(42));
        assert_eq!(track_of("al-42"), None);
        assert_eq!(record(42), "al-42");
    }
}
