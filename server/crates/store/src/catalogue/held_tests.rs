//! What a read of every file holds in memory, counted (`cratarr_test_utils::held`). After one new album the server's memory rose by
//! 160 MB, twice (2026-12-24): the library's build and the crates' facts read every file, and held the same words several times over.

use super::{Catalogue, FolderRules, ServedRow};
use crate::serve::library::{Library, testing::build_now};
use cratarr_domain::ids::FolderKey;
use cratarr_test_utils::held::held;

const MUSIC: FolderKey = FolderKey::of_row(0);
/// An album's files.
const ALBUM: usize = 10;

/// A catalogue of `files` files in albums of ten, each with a track, read, and tagged by `tags`.
fn library_of(files: usize, tags: &[(&str, &str)]) -> Catalogue {
    let cat = Catalogue::open(None, vec!["/music".into()]).unwrap();
    crate::serve::view::StandInForTests::held_by(&cat);
    cat.execute_for_tests("BEGIN");
    for n in 0..files {
        let (track, rel) = (n + 1, rel_of(n));
        cat.execute_for_tests(&format!(
            "INSERT INTO tracks (id, born) VALUES ({track}, {track});
             INSERT INTO files (folder, rel, size, mtime, state, format, duration_ms, track) VALUES (0, '{rel}', 1, 1, 1, 'FLAC', 200000, {track});"
        ));
        cat.tag_for_tests(MUSIC, &rel, tags);
    }
    cat.execute_for_tests("COMMIT");
    cat
}

fn rel_of(n: usize) -> String {
    format!("Album {:03}/{:02} Song.flac", n / ALBUM, n % ALBUM)
}

/// A row's tags weigh about what they say. As pairs of strings they took some eight times their text: 38,000 files' 72 MB for 9.
#[test]
fn a_rows_tags_weigh_about_their_text() {
    const FILES: usize = 100;
    let said = ["title", "artist", "artists", "albumartist", "albumartists", "album", "tracknumber", "discnumber", "date", "originaldate", "genre", "bpm"];
    let tags = said.map(|name| (name, "ten bytes!"));
    let weigh = |tags: &[(&str, &str)]| {
        let cat = library_of(FILES, tags);
        let (rows, _, kept) = held(|| cat.served_rows(MUSIC).unwrap());
        assert_eq!((rows.len(), rows[0].all("genre").count()), (FILES, tags.len().min(1)));
        kept
    };
    let (each, text) = ((weigh(&tags) - weigh(&[])) / FILES, tags.len() * 10);
    assert!(each <= 3 * text, "a file's {text} bytes of tags weigh {each}");
}

/// A row prints as it always did: `row_src` is made of that text, and another one is every folder of the library built again at the
/// first start after an upgrade. Several values in a tag, quotes, backslashes, a line's end, other letters, and nothing at all.
#[test]
fn a_rows_tags_print_as_pairs() {
    let said = [
        ("title", "One"), ("genre", "Dub; \"Rock\""), ("genre", ""), ("genre", "Rock\\Pop"), ("mood", "a=b"), ("mood", "it's\ttwo\r\nlines\0"),
        ("artist", "Björk"), ("artist", "Кино"), ("artist", "坂本龍一"), ("album", "e\u{301}\u{200b}\u{202e}🎵"), ("album", ""),
    ];
    let pairs = said.map(|(name, value)| (name.to_string(), value.to_string())).to_vec();
    let row = ServedRow { rel: "A/01.flac".into(), tags: pairs.iter().cloned().collect(), ..ServedRow::default() };
    let printed = format!("{row:?}");
    assert!(printed.contains(&format!("tags: {pairs:?}, analysis: None")), "{printed}");
    let written = r#"tags: [("title", "One"), ("genre", "Dub; \"Rock\""), ("genre", ""), ("genre", "Rock\\Pop"), ("mood", "a=b"), "#;
    assert!(printed.contains(written), "{printed}");
    assert_eq!((row.first("genre"), row.first("mood")), (Some("Dub; \"Rock\""), Some("a=b")));
    assert_eq!(row.all("genre").collect::<Vec<_>>(), ["Dub; \"Rock\"", "", "Rock\\Pop"]);
    assert_eq!(format!("{:?}", ServedRow::default().tags), "[]");
}

/// The loudness blocks of a track that has some of every loudness, (0.1 dB, how many).
fn blocks() -> Vec<(u16, u32)> {
    (0..700).map(|bin| (bin, 1)).collect()
}

fn analysed(cat: &Catalogue, rel: &str) {
    let analysis = cratarr_media::analysis::Analysis {
        version: cratarr_media::analysis::VERSION,
        duration_secs: 200.0,
        loudness_lufs: -15.0,
        track_gain_db: -3.0,
        track_peak: 0.9,
        blocks: cratarr_media::analysis::Loudness(blocks()),
        bpm: None,
        bpm_confidence: 0.0,
        waveform: vec![7; cratarr_media::analysis::WAVEFORM_BINS],
        complete: Some(true),
        beats: None,
        rhythm: None,
    };
    cat.store_analysis(MUSIC, rel, 1, 1, &analysis).unwrap();
}

/// The albums' gains add up a track's loudness as it is read: they never held an album's worth of it. Every track's at once was 67 MB.
#[test]
fn the_albums_gains_hold_less_than_an_albums_loudness() {
    const FILES: usize = 200;
    let cat = library_of(FILES, &[]);
    (0..FILES).for_each(|n| analysed(&cat, &rel_of(n)));
    let (gains, most, _) = held(|| cat.album_gains(MUSIC).unwrap());
    assert_eq!(gains.len(), FILES / ALBUM);
    let album = ALBUM * size_of_val(blocks().as_slice());
    assert!(most < album, "{FILES} tracks' gains held {most} bytes at once, an album's loudness being {album}");
}

/// An album is a folder's own files, whatever lies in the folders in it, and by path those come between them.
#[test]
fn a_folder_in_an_albums_folder_is_another_album() {
    let cat = library_of(0, &[]);
    let files = ["0.flac", "A b/1.flac", "A/1.flac", "A/CD 2/1.flac", "A/CD 2/2.flac", "A/z.flac", "A0/1.flac", "z.flac"];
    for rel in files {
        cat.execute_for_tests(&format!("INSERT INTO files (folder, rel, size, mtime, state, format, duration_ms) VALUES (0, '{rel}', 1, 1, 1, 'FLAC', 200000)"));
    }
    let gained = || -> Vec<String> { std::collections::BTreeMap::from_iter(cat.album_gains(MUSIC).unwrap()).into_keys().collect() };
    files.iter().filter(|rel| **rel != "A/z.flac").for_each(|rel| analysed(&cat, rel));
    assert_eq!(gained(), ["", "A b", "A/CD 2", "A0"], "A waits for its last track, the folder in it does not");
    analysed(&cat, "A/z.flac");
    assert_eq!(gained(), ["", "A", "A b", "A/CD 2", "A0"]);
}

/// A build that gives new tracks their records reads every row again after it: the rows read before are let go first.
#[test]
fn a_build_that_gives_records_never_holds_every_row_twice() {
    // A text no song takes, so the rows are what weighs.
    let long = "x".repeat(8000);
    let cat = library_of(300, &[("title", "Song"), ("album", "Album"), ("albumartist", "Artist"), ("replaygain_track_gain", &long)]);
    let (rows, _, read) = held(|| cat.served_rows(MUSIC).unwrap());
    drop(rows);
    let lib = Library::open(None).unwrap();
    let (_, most, _) = held(|| build_now(&lib, &cat));
    assert_eq!(lib.counts().unwrap().0, 300, "built, every track with its record");
    assert!(most < 2 * read, "the build held {most} bytes at once, a read of every row being {read}");
}

/// The crates' facts as the catalogue reads them: what they are, the most the read held, and what they weigh.
fn facts_of(cat: &Catalogue) -> (Vec<cratarr_rules::crates::Facts>, usize, usize) {
    held(|| Catalogue::read_crate_facts(&cat.reader().unwrap(), &cat.folders(), &FolderRules::default(), &Default::default()).unwrap())
}

/// The crates' facts are read a file at a time: every file's tags at once were 60 MB beside the facts.
#[test]
fn the_facts_are_read_a_file_at_a_time() {
    const FILES: usize = 200;
    // Read for its year alone.
    let date = format!("1999 {}", "x".repeat(8000));
    let (facts, most, kept) = facts_of(&library_of(FILES, &[("date", &date), ("genre", "Dub")]));
    assert_eq!((facts.len(), facts[0].year), (FILES, Some(1999.0)));
    let tags = FILES * date.len();
    assert!(most - kept < tags / 10, "beside the facts the read held {} bytes, every file's tags being {tags}", most - kept);
}

/// And each word is one copy from the start, not one a file until the facts are done.
#[test]
fn the_facts_are_read_with_each_word_once() {
    const FILES: usize = 200;
    let word = "x".repeat(2000);
    let weigh = |genre: &str| {
        let (facts, _, kept) = facts_of(&library_of(FILES, &[("genre", genre)]));
        assert_eq!((facts.len(), &*facts[0].genres[0]), (FILES, genre));
        kept
    };
    // The first read of a process makes what every later one uses.
    weigh("x");
    let more = weigh(&word) - weigh("x");
    assert!(more < FILES * word.len() / 10, "{FILES} files of one genre of {} bytes weigh {more} more", word.len());
}
