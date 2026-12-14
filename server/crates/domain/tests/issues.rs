//! Each issue kind's rule against SCENARIOS-HS01's rows (the fixtures' records, al-400 to al-425): RI.1, RI.4, RI.5, RI.7, RI.9
//! and HL.1, each Then as the rule answers it. The same rows are `tests/vectors/issues.json`, for the other readers, written again
//! from here with `CRATARR_RULES_WRITE=1 cargo test -p cratarr-domain --test issues -- --ignored write`, only when a rule changes on
//! purpose. Out of `src` as rules' vectors are: it reads and writes that file (tests/pure.rs).

use cratarr_domain::facts::{List, Present, RefTrack, Reference, Resolved, Said, record_year};
use cratarr_domain::issues::*;
use cratarr_domain::picture::{FIRST, Picture, resolve};

/// A record the house has, live.
fn rec(id: &str, title: &str) -> Record {
    Record { id: id.to_string(), title: title.to_string(), had: true, live: true }
}

/// A track of a kept list: (number, title, length in ms).
type T = (u32, &'static str, i64);

fn list(source: &str, value: &str, guessed: bool, tracks: &[T]) -> List {
    List {
        reference: Reference::new(source, "release", value),
        tracks: tracks.iter().map(|&(n, title, ms)| RefTrack { side: None, disc: 1, position: n, title: title.to_string(), length_ms: Some(ms), recording: None }).collect(),
        at: 0,
        guessed,
    }
}

fn copy(sure: bool, files: &[T]) -> Copy {
    Copy {
        sure,
        files: files
            .iter()
            .map(|&(n, title, ms)| Present { disc: None, number: Some(n), key: format!("{n:02} {title}.flac"), title: title.to_string(), named: Vec::new(), ms: Some(ms), told: None })
            .collect(),
    }
}

/// `n` tracks, "Track 1"…, each 200 s and a second more per place.
fn tracks(n: u32) -> Vec<T> {
    (1..=n).map(|i| (i, TITLES[i as usize - 1], 200_000 + i64::from(i) * 1_000)).collect()
}

const TITLES: [&str; 12] = ["One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve"];

/// The same tracks, some lengths moved: (number, ms more).
fn moved(mut t: Vec<T>, by: &[(u32, i64)]) -> Vec<T> {
    for &(n, ms) in by {
        t[n as usize - 1].2 += ms;
    }
    t
}

/// What an answer is, as a row's Then says it: its kind, level, line, and what it lists.
fn said(i: &Option<Issue>) -> Option<(&'static str, Level, String, Vec<String>)> {
    i.as_ref().map(|i| (i.key, i.level, i.line.clone(), i.missing.clone()))
}

fn on(key: &'static str, level: Level, line: &str) -> Option<(&'static str, Level, String, Vec<String>)> {
    Some((key, level, line.to_string(), Vec::new()))
}

/// RI.1's rows (al-400 to al-409, al-419 to al-422, al-425, the records out of scope), each (row, record, what is known, Then).
fn references_rows() -> Vec<(&'static str, Record, References, Option<&'static str>)> {
    let ten = tracks(10);
    let reference = |n: usize| References { references: n, ..References::default() };
    vec![
        ("al-400: its files name its MusicBrainz release", rec("al-400", "Harbour Ledger"), References { files_name_release: true, ..References::default() }, None),
        (
            "al-401: Discogs, its kept list of 12 against 10 files",
            rec("al-401", "Quiet Engines"),
            References { lists: vec![list("discogs", "D401", false, &tracks(12))], copies: vec![copy(true, &ten)], ..reference(1) },
            Some(NO_LIST_AGREES),
        ),
        ("al-402: Bandcamp, its list not read", rec("al-402", "Paper Coast"), References { copies: vec![copy(true, &ten)], ..reference(1) }, Some(NO_LIST_AGREES)),
        ("al-403: Last.fm's words kept, a failed re-ask or Last.fm off alike", rec("al-403", "Low Fields II"), References { lastfm_words: true, ..References::default() }, Some(NO_LIST_AGREES)),
        ("al-403 (iii): Last.fm answered no words", rec("al-403", "Low Fields II"), References::default(), Some(NO_REFERENCE)),
        ("al-404: nothing references it", rec("al-404", "Untitled Shore II"), References { copies: vec![copy(true, &ten)], ..References::default() }, Some(NO_REFERENCE)),
        ("al-405: a fresh match by name, its list not read: a guess", rec("al-405", "Second Light"), References::default(), Some(NO_REFERENCE)),
        ("al-406: checked by hand", rec("al-406", "Grey Pier"), References { checked_by_hand: true, ..References::default() }, None),
        ("al-407 before (v): a carried guess, its list still to read", rec("al-407", "Field Recordings"), References { copies: vec![copy(true, &ten)], ..References::default() }, Some(NO_REFERENCE)),
        (
            "al-407 after (v): its guessed list fails the pairing (tracks 4 and 7 off by 5 s and 9 s): not known whole",
            rec("al-407", "Field Recordings"),
            References { lists: vec![list("musicbrainz", "R407", true, &ten)], copies: vec![copy(true, &moved(ten.clone(), &[(4, 5_000), (7, 9_000)]))], ..References::default() },
            Some(NO_LIST_AGREES),
        ),
        (
            "al-407 confirmed by hand: a reference, its list still disagreeing",
            rec("al-407", "Field Recordings"),
            References { lists: vec![list("musicbrainz", "R407", true, &ten)], copies: vec![copy(true, &moved(ten.clone(), &[(4, 5_000), (7, 9_000)]))], ..reference(1) },
            Some(NO_LIST_AGREES),
        ),
        (
            "al-425: a carried guess whose kept list pairs whole both ways within 2 s: a reference",
            rec("al-425", "Field Recordings II"),
            References { lists: vec![list("musicbrainz", "R425", true, &tracks(8))], copies: vec![copy(true, &moved(tracks(8), &[(2, 2_000), (5, -1_500)]))], ..References::default() },
            None,
        ),
        (
            "al-425's guard: 2 s and a millisecond is past the slack",
            rec("al-425", "Field Recordings II"),
            References { lists: vec![list("musicbrainz", "R425", true, &tracks(8))], copies: vec![copy(true, &moved(tracks(8), &[(2, 2_001)]))], ..References::default() },
            Some(NO_LIST_AGREES),
        ),
        (
            "a guess pairs one way only: its 8 tracks with 9 files",
            rec("al-425", "Field Recordings II"),
            References { lists: vec![list("musicbrainz", "R425", true, &tracks(8))], copies: vec![copy(true, &tracks(9))], ..References::default() },
            Some(NO_LIST_AGREES),
        ),
        (
            "a guess is judged only against a sure copy (not Incoming's)",
            rec("al-425", "Field Recordings II"),
            References { lists: vec![list("musicbrainz", "R425", true, &tracks(8))], copies: vec![copy(false, &tracks(8))], ..References::default() },
            Some(NO_LIST_AGREES),
        ),
        (
            "al-408: Discogs, its kept list agreeing; Discogs switched off since",
            rec("al-408", "Signal Fires"),
            References { lists: vec![list("discogs", "D408", false, &ten)], copies: vec![copy(true, &ten)], ..reference(1) },
            None,
        ),
        ("al-409: Last.fm answered no words, then failed", rec("al-409", "Low Fields III"), References::default(), Some(NO_REFERENCE)),
        ("al-409 (iv): Last.fm answers with \"dub\"", rec("al-409", "Low Fields III"), References { lastfm_words: true, ..References::default() }, Some(NO_LIST_AGREES)),
        (
            "al-419: group G419's kept list agrees with its files",
            rec("al-419", "Twin Harbour"),
            References { lists: vec![list("musicbrainz", "G419", false, &ten)], copies: vec![copy(true, &ten)], ..reference(1) },
            None,
        ),
        (
            "al-420: the same group; its 12 files agree with no kept list",
            rec("al-420", "Twin Harbour (Deluxe)"),
            References { lists: vec![list("musicbrainz", "G419", false, &ten)], copies: vec![copy(true, &tracks(12))], ..reference(1) },
            Some(NO_LIST_AGREES),
        ),
        ("al-421: nothing; held only in alice's own music", rec("al-421", "Kitchen Tapes"), References::default(), Some(NO_REFERENCE)),
        ("al-422: nothing; held only in MORE, switched off", rec("al-422", "Far Shelf"), References::default(), Some(NO_REFERENCE)),
        ("al-7: Answered, not had", Record { had: false, ..rec("al-7", "Answered") }, References::default(), None),
        ("a retired or merged record", Record { live: false, ..rec("al-430", "Gone Record") }, References::default(), None),
    ]
}

/// RI.4's rows (GEN.65): (row, record, the genres it shows as `with_links` gave them, "No genre"). Which words give which genres
/// (GEN.64: a style linked to several gives none) is `with_links`' own to test, in base (GEN.22: the links are read there alone).
fn genre_rows() -> Vec<(&'static str, Record, Vec<&'static str>, bool)> {
    vec![
        ("al-410: Answered EP shows Electronic (IDM's link, Bandcamp's tag)", rec("al-410", "Answered EP"), vec!["Electronic"], false),
        ("al-411: Bare Room shows no genre", rec("al-411", "Bare Room"), vec![], true),
        ("al-411 once root saves Electronic", rec("al-411", "Bare Room"), vec!["Electronic"], false),
        ("al-417: Lone Style's Hauntology gives no genre", rec("al-417", "Lone Style"), vec![], true),
        ("a record whose only style is linked to several genres (Dub) shows none", rec("al-417b", "Blend"), vec![], true),
        ("a blank genre is none", rec("al-417c", "Blank"), vec![" "], true),
        ("a record not had", Record { had: false, ..rec("al-7", "Answered") }, vec![], false),
    ]
}

fn year_of(said: &[(&str, &str, i32)], hand: Option<i32>, made: Option<i32>) -> Resolved<i32> {
    let said: Vec<Said<i32>> = said
        .iter()
        .map(|&(source, value, year)| Said { reference: Some(Reference::new(source, "release", value)), source: source.to_string(), value: Some(year), guessed: false })
        .collect();
    record_year(hand, true, made, &said, None)
}

/// RI.5's year rows: (row, record, its year, "No year").
fn year_rows() -> Vec<(&'static str, Record, Resolved<i32>, bool)> {
    vec![
        ("al-412: 2011 by MusicBrainz through its linked reference", rec("al-412", "Undated"), year_of(&[("musicbrainz", "R412", 2011)], None, None), false),
        ("Two Years: 2014 and 2015, versions none chosen", rec("al-415", "Two Years"), year_of(&[("musicbrainz", "R415", 2014), ("discogs", "D415", 2015)], None, None), false),
        ("al-413: no source gives a year", rec("al-413", "Undated Too"), year_of(&[], None, None), true),
        ("al-413 once 2009 is set by the hand", rec("al-413", "Undated Too"), year_of(&[], Some(2009), None), false),
        ("a record its files date", rec("al-400", "Harbour Ledger"), year_of(&[], None, Some(2016)), false),
    ]
}

/// RI.5's cover rows: (row, record, its picture, "No cover").
fn cover_rows() -> Vec<(&'static str, Record, Picture, bool)> {
    vec![
        ("al-414: no picture anywhere", rec("al-414", "Blank Sleeve"), resolve(None, None), true),
        ("al-414 once a cover is picked, kept in Cratarr's store", rec("al-414", "Blank Sleeve"), resolve(Some(("hand", "hand")), None), false),
        ("al-414b: the Cover Art Archive's front, by its reference", rec("al-414b", "Blank Sleeve II"), resolve(Some((FIRST, "coverartarchive")), None), false),
        ("al-410: a cover.jpg beside its files", rec("al-410", "Answered EP"), resolve(None, Some("files@MUSIC")), false),
    ]
}

/// RI.5's artist rows: (row, record, the names it credits, "No artist").
fn artist_rows() -> Vec<(&'static str, Record, Vec<&'static str>, bool)> {
    vec![
        ("al-418: no ARTIST, ALBUMARTIST or reference credit", rec("al-418", "Nameless"), vec![], true),
        ("al-418 with a blank ARTIST", rec("al-418", "Nameless"), vec![" "], true),
        ("al-410: Kelpe", rec("al-410", "Answered EP"), vec!["Kelpe"], false),
    ]
}

fn numbers(n: &[u32]) -> Vec<(Option<u32>, Option<u32>)> {
    n.iter().map(|&t| (None, Some(t))).collect()
}

/// RI.9's rows: (row, record, its tracks, Then: its line and what it lists).
fn tracks_rows() -> Vec<(&'static str, Record, Tracks, Option<(&'static str, Vec<&'static str>)>)> {
    vec![
        ("al-423: files 01, 02, 04, each TRACKTOTAL 4: a gap item, 03", rec("al-423", "Gap Rows"), Tracks::Numbers { numbers: numbers(&[1, 2, 4]), totals: vec![4, 4, 4] }, Some((NO_LIST_JUDGES, vec!["03"]))),
        ("05/06: 06 is missing too", rec("al-426", "Five Of Six"), Tracks::Numbers { numbers: numbers(&[1, 2, 3, 5]), totals: vec![6, 6, 6, 6] }, Some((NO_LIST_JUDGES, vec!["04", "06"]))),
        ("one track's slip is not the record's total", rec("al-426", "Five Of Six"), Tracks::Numbers { numbers: numbers(&[1, 2, 3, 5]), totals: vec![6, 6, 6, 12] }, Some((NO_LIST_JUDGES, vec!["04", "06"]))),
        ("whole by its numbers", rec("al-427", "Whole"), Tracks::Numbers { numbers: numbers(&[1, 2, 3]), totals: vec![3, 3, 3] }, None),
        ("two tracks numbered 02: numbers off raise nothing (RI.7)", rec("al-404", "Untitled Shore II"), Tracks::Numbers { numbers: numbers(&[1, 2, 2, 3]), totals: vec![] }, None),
        (
            "several discs: not the gap item's",
            rec("al-428", "Two Discs"),
            Tracks::Numbers { numbers: vec![(Some(1), Some(1)), (Some(1), Some(3)), (Some(2), Some(1))], totals: vec![3, 3, 3] },
            None,
        ),
        ("numbered nowhere", rec("al-429", "Unnumbered"), Tracks::Numbers { numbers: vec![(None, None), (None, None)], totals: vec![6, 6] }, None),
        (
            "al-416: 9 of R416's 10, against the release (VR31)",
            rec("al-416", "Tide Rows"),
            Tracks::Judged { has: 9, of: 10, missing: vec!["07 · Low Water".to_string()] },
            Some(("9 of 10", vec!["07 · Low Water"])),
        ),
        (
            "al-423 once a list is picked: judged against it",
            rec("al-423", "Gap Rows"),
            Tracks::Judged { has: 3, of: 4, missing: vec!["03 · Three".to_string()] },
            Some(("3 of 4", vec!["03 · Three"])),
        ),
        ("al-400: whole against its release, two files numbered 04 (RI.7)", rec("al-400", "Harbour Ledger"), Tracks::Judged { has: 10, of: 10, missing: vec![] }, None),
        ("a record not had", Record { had: false, ..rec("al-7", "Answered") }, Tracks::Numbers { numbers: numbers(&[1, 3]), totals: vec![] }, None),
    ]
}

/// A record whose facts are all known and whole, but for what a row changes.
fn known_whole() -> Known {
    Known {
        references: References { files_name_release: true, ..References::default() },
        genres: vec!["Electronic".to_string()],
        year: year_of(&[], None, Some(2016)),
        picture: resolve(None, Some("files@MUSIC")),
        credited: vec!["Harbour".to_string()],
        tracks: Tracks::Judged { has: 10, of: 10, missing: Vec::new() },
    }
}

/// RI.7's rows: (row, record, what is known, the kinds it is on).
fn record_rows() -> Vec<(&'static str, Record, Known, Vec<&'static str>)> {
    vec![
        ("al-400: its list kept through R400, none picked, two files numbered 04: nothing", rec("al-400", "Harbour Ledger"), known_whole(), vec![]),
        (
            "a record that lost its disc numbers, its list kept, none picked: nothing",
            rec("al-431", "Lost Discs"),
            Known { tracks: Tracks::Numbers { numbers: vec![(None, Some(1)), (None, Some(2)), (None, Some(1)), (None, Some(2))], totals: vec![2, 2, 2, 2] }, ..known_whole() },
            vec![],
        ),
        (
            "al-404: no list kept, two files numbered 02: References missing alone",
            rec("al-404", "Untitled Shore II"),
            Known { references: References::default(), tracks: Tracks::Numbers { numbers: numbers(&[1, 2, 2, 3]), totals: vec![] }, ..known_whole() },
            vec!["library:references"],
        ),
        (
            "al-423: References missing and Tracks missing, each its own",
            rec("al-423", "Gap Rows"),
            Known { references: References::default(), tracks: Tracks::Numbers { numbers: numbers(&[1, 2, 4]), totals: vec![4, 4, 4] }, ..known_whole() },
            vec!["library:references", "library:incomplete"],
        ),
        (
            "every kind at once, in Health's order",
            rec("al-432", "Bare Everything"),
            Known {
                references: References::default(),
                genres: vec![],
                year: year_of(&[], None, None),
                picture: resolve(None, None),
                credited: vec![],
                tracks: Tracks::Numbers { numbers: numbers(&[1, 3]), totals: vec![] },
            },
            vec!["library:references", "library:genre", "library:year", "library:cover", "library:album-artist", "library:incomplete"],
        ),
        ("a record not had: nothing", Record { had: false, ..rec("al-7", "Answered") }, Known { references: References::default(), genres: vec![], ..known_whole() }, vec![]),
    ]
}

fn service(name: &str, label: &str, kind: ServiceKind, on: bool, trouble: Option<(bool, Option<&str>)>) -> Service {
    Service {
        name: name.to_string(),
        label: label.to_string(),
        kind,
        on,
        trouble: trouble.map(|(failing, error)| Trouble { since: 1_800_000_000, failing, error: error.map(str::to_string) }),
    }
}

/// HL.1's rows: (row, the service, Then: its row's kind, level and line).
fn service_rows() -> Vec<(&'static str, Service, Option<(&'static str, Level, &'static str)>)> {
    let mut rows = Vec::new();
    for (name, label) in [
        ("musicbrainz", "MusicBrainz"),
        ("discogs", "Discogs"),
        ("lastfm", "Last.fm"),
        ("listenbrainz", "ListenBrainz"),
        ("coverartarchive", "Cover Art Archive"),
        ("bandcamp", "Bandcamp"),
        ("theaudiodb", "TheAudioDB"),
        ("wikimedia", "Wikimedia"),
        ("acoustid", "AcoustID"),
        ("spotify", "Spotify"),
    ] {
        rows.push(("a reach service fails once: its row, no level word", service(name, label, ServiceKind::Reach, true, Some((false, Some("operation timed out")))), Some(("connections", Level::Info, "Not answering · operation timed out"))));
        rows.push(("then \"failing\": a Warning", service(name, label, ServiceKind::Reach, true, Some((true, Some("operation timed out")))), Some(("connections", Level::Warning, "Failing · operation timed out"))));
        rows.push(("switched off: no row", service(name, label, ServiceKind::Reach, false, Some((true, None))), None));
        rows.push(("answering: no row", service(name, label, ServiceKind::Reach, true, None), None));
    }
    rows.extend([
        ("slskd refuses once: its row, by reach's rule (T-HS01-10)", service("slskd", "slskd", ServiceKind::Fetcher, true, Some((false, Some("connection refused")))), Some(("connections", Level::Info, "Not answering · connection refused"))),
        ("slskd failing", service("slskd", "slskd", ServiceKind::Fetcher, true, Some((true, None))), Some(("connections", Level::Warning, "Failing"))),
        ("slskd switched off", service("slskd", "slskd", ServiceKind::Fetcher, false, Some((true, None))), None),
        ("Lidarr answers 503: one Warning row", service("lidarr", "Lidarr", ServiceKind::Lidarr, true, Some((false, Some("503")))), Some(("servers", Level::Warning, "Can't be reached · 503"))),
        ("Lidarr down past an hour: the same one row", service("lidarr", "Lidarr", ServiceKind::Lidarr, true, Some((true, Some("503")))), Some(("servers", Level::Warning, "Can't be reached · 503"))),
        ("Lidarr switched off", service("lidarr", "Lidarr", ServiceKind::Lidarr, false, Some((true, None))), None),
        ("Jellyfin on, not connected: Critical, as today", service("jellyfin", "Jellyfin", ServiceKind::MediaServer, true, Some((false, None))), Some(("servers", Level::Critical, "Can't be reached"))),
        ("Jellyfin switched off", service("jellyfin", "Jellyfin", ServiceKind::MediaServer, false, Some((false, None))), None),
    ]);
    rows
}

#[test]
fn a_held_library_is_one_critical_issue_by_its_folders_id() {
    let i = library_held("Music", cratarr_domain::ids::FolderId::from_raw(0), &Hold { missing: 2_475, since: 1_800_000_000 });
    assert_eq!(
        (i.key, i.level, i.title.as_str(), i.line.as_str(), i.detail, i.since, i.folder()),
        ("library:held", Level::Critical, "Music", "2,475 not found at once", "Nothing was changed.", Some(1_800_000_000), Some("0"))
    );
    assert_eq!(serde_json::to_value(&i).unwrap()["folder"], "0", "the page reads its folder as before");
}

/// RI.1 (red first): the two lines, the level, al-407 before and after its list, al-403's and al-409's steps, al-425's guard.
#[test]
fn references_missing_by_agreement_with_its_two_lines() {
    for (row, record, known, then) in references_rows() {
        let i = references_missing(&record, &known);
        assert_eq!(said(&i), then.and_then(|line| on("library:references", Level::Warning, line)), "{row}");
        if let Some(i) = i {
            assert_eq!((i.title.as_str(), &i.subject), (record.title.as_str(), &Subject::Record(record.id.clone())), "{row}");
        }
    }
}

/// RI.4: "No genre" by the genres a record shows (as `with_links` gave them; GEN.22).
#[test]
fn no_genre_is_judged_by_the_genres_a_record_shows() {
    for (row, record, genres, then) in genre_rows() {
        let genres: Vec<String> = genres.into_iter().map(str::to_string).collect();
        let i = no_genre(&record, &genres);
        assert_eq!(said(&i), if then { on("library:genre", Level::Warning, "No genre") } else { None }, "{row}");
    }
}

/// RI.5 (red first): No year, No cover, No artist, by what the database knows.
#[test]
fn missing_facts_are_judged_by_what_the_database_knows() {
    for (row, record, year, then) in year_rows() {
        assert_eq!(said(&no_year(&record, &year)), if then { on("library:year", Level::Warning, "No year") } else { None }, "{row}");
    }
    for (row, record, picture, then) in cover_rows() {
        assert_eq!(said(&no_cover(&record, &picture)), if then { on("library:cover", Level::Warning, "No cover") } else { None }, "{row}");
    }
    for (row, record, credited, then) in artist_rows() {
        let credited: Vec<String> = credited.into_iter().map(str::to_string).collect();
        assert_eq!(said(&no_artist(&record, &credited)), if then { on("library:album-artist", Level::Warning, "No artist") } else { None }, "{row}");
    }
}

/// RI.9 (a guard on today's gaps, and red for the line): gap items stay, by the files' own numbers, until a list judges.
#[test]
fn gap_items_stay_by_the_files_numbers() {
    for (row, record, tracks, then) in tracks_rows() {
        let want = then.map(|(line, missing)| ("library:incomplete", Level::Warning, line.to_string(), missing.into_iter().map(str::to_string).collect()));
        assert_eq!(said(&tracks_missing(&record, &tracks)), want, "{row}");
    }
}

/// RI.7 (red first, part of `files_that_differ_raise_nothing`): a record's issues are its kinds' answers alone; track and disc
/// numbers off raise none.
#[test]
fn track_and_disc_numbers_off_raise_no_issue() {
    for (row, record, known, then) in record_rows() {
        let keys: Vec<&str> = record_issues(&record, &known).iter().map(|i| i.key).collect();
        assert_eq!(keys, then, "{row}");
    }
}

/// HL.1 (red first): every service in trouble has one row, by kind; none switched off.
#[test]
fn every_service_in_trouble_has_one_row() {
    for (row, s, then) in service_rows() {
        let i = service_in_trouble(&s);
        let want = then.map(|(key, level, line)| (key, level, line.to_string(), Vec::new()));
        assert_eq!(said(&i), want, "{} {row}", s.name);
        if let Some(i) = i {
            assert_eq!((i.title.as_str(), &i.subject, i.since), (s.label.as_str(), &Subject::Service(s.name.clone()), Some(1_800_000_000)), "{row}");
        }
    }
}

/// HL.1's state words (T-HS01-10): each service row's word, as its line says it: (the row, its word).
fn state_rows() -> Vec<(Service, &'static str)> {
    vec![
        (service("acoustid", "AcoustID", ServiceKind::Reach, true, Some((false, None))), "not answering"),
        (service("spotify", "Spotify", ServiceKind::Reach, true, Some((true, None))), "failing"),
        (service("slskd", "slskd", ServiceKind::Fetcher, true, Some((false, None))), "not answering"),
        (service("slskd", "slskd", ServiceKind::Fetcher, true, Some((true, None))), "failing"),
        (service("lidarr", "Lidarr", ServiceKind::Lidarr, true, Some((false, None))), "can't be reached"),
        (service("jellyfin", "Jellyfin", ServiceKind::MediaServer, true, Some((false, None))), "can't be reached"),
    ]
}

/// HL.1's One state (T-HS01-10): a service row's word is its line's state, Health's and Settings' alike.
#[test]
fn a_service_rows_word_is_its_lines_state() {
    for (s, word) in state_rows() {
        let i = service_in_trouble(&s).expect("its row");
        assert_eq!(service_state(&i), word, "{}", s.name);
        assert!(i.line.to_lowercase().starts_with(word), "{}: its line says it: {}", s.name, i.line);
    }
}

/// Settings › Connections' rows (HL.1's One state): (row, Health's rows as (service, word), Then: each service named with its word).
fn connections_rows() -> Vec<(&'static str, Vec<(&'static str, &'static str)>, Vec<(&'static str, Option<&'static str>)>)> {
    vec![
        ("AcoustID not answering: Health's word", vec![("acoustid", "not answering")], vec![("acoustid", Some("not answering")), ("musicbrainz", None)]),
        ("Spotify failing", vec![("spotify", "failing")], vec![("spotify", Some("failing"))]),
        ("Bandcamp held for its browser check: Health's \"paused\"", vec![("bandcamp", "paused")], vec![("bandcamp", Some("paused"))]),
        ("slskd failing, MusicBrainz not answering", vec![("slskd", "failing"), ("musicbrainz", "not answering")], vec![("slskd", Some("failing")), ("musicbrainz", Some("not answering")), ("discogs", None)]),
        ("Lidarr's row is its own list's: no service here takes its word", vec![("lidarr", "can't be reached")], vec![("musicbrainz", None), ("slskd", None)]),
        ("none in trouble: no word", vec![], vec![("musicbrainz", None), ("acoustid", None), ("spotify", None)]),
    ]
}

/// HL.1's One state (T-HS01-10): Settings › Connections names every service Health may hold a row for, AcoustID, Spotify and slskd
/// too, each with Health's own row's word, none where Health holds none. Never two states for one service.
#[test]
fn settings_connections_read_healths_rows() {
    for (row, health, then) in connections_rows() {
        let listed = connections(&health);
        assert_eq!(listed.iter().map(|(n, _)| *n).collect::<Vec<_>>(), CONNECTIONS, "{row}: every service, in order");
        for (name, word) in then {
            assert_eq!(listed.iter().find(|(n, _)| *n == name).and_then(|(_, w)| *w), word, "{row}: {name}");
        }
        assert!(!listed.iter().any(|(n, _)| *n == "lidarr"), "{row}: Lidarr is Settings' own list");
    }
}

/// HL.1's two states of a service's failures (TP7): (row, failures in a row, seconds since the first, "failing").
fn failing_rows() -> Vec<(&'static str, u32, i64, bool)> {
    vec![
        ("its first unanswered request: not answering", 1, 0, false),
        ("two over ten minutes: not answering", 2, 600, false),
        ("three at once: a busy moment, not answering", 3, 10, false),
        ("three over four minutes fifty-nine: not answering", 3, 299, false),
        ("three over five minutes: failing", 3, 300, true),
        ("ten over an hour: failing", 10, 3600, true),
        ("none: not in trouble", 0, 3600, false),
    ]
}

/// HL.1 (TP7, red first): a service not answering is so from its first unanswered request, and failing from three over five minutes
/// (reach's threshold, moved into the pure core).
#[test]
fn a_service_fails_after_three_over_five_minutes() {
    for (row, failures, over, then) in failing_rows() {
        assert_eq!(failing(failures, 1_800_000_000, 1_800_000_000 + over), then, "{row}");
    }
}

/// The rows as the shared cases say them: each its row, its kind's function, what it is given, and the rule's answer.
fn vectors() -> serde_json::Value {
    use serde_json::{Value, json};
    let list = |l: &List| json!({ "reference": l.reference, "guessed": l.guessed, "tracks": l.tracks });
    let copy = |c: &Copy| json!({ "sure": c.sure, "files": c.files.iter().map(|f| json!({ "disc": f.disc, "number": f.number, "title": f.title, "ms": f.ms })).collect::<Vec<_>>() });
    let references = |k: &References| {
        json!({
            "checked_by_hand": k.checked_by_hand,
            "files_name_release": k.files_name_release,
            "references": k.references,
            "lastfm_words": k.lastfm_words,
            "lists": k.lists.iter().map(list).collect::<Vec<_>>(),
            "copies": k.copies.iter().map(copy).collect::<Vec<_>>(),
        })
    };
    let year = |y: &Resolved<i32>| json!({ "value": y.value, "versions": y.versions.iter().map(|v| json!({ "value": v.value, "by": v.by })).collect::<Vec<_>>() });
    let picture = |p: &Picture| json!({ "shows": format!("{:?}", p.shows).to_lowercase(), "by": p.by });
    let answer = |i: Option<Issue>| serde_json::to_value(i).unwrap();
    let strings = |w: Vec<&str>| w.into_iter().map(str::to_string).collect::<Vec<String>>();
    let mut cases: Vec<Value> = Vec::new();
    let mut case = |rule: &str, row: &str, given: Value, answer: Value| cases.push(json!({ "rule": rule, "row": row, "given": given, "answer": answer }));
    for (row, r, k, _) in references_rows() {
        case("references_missing", row, json!({ "record": r, "references": references(&k) }), answer(references_missing(&r, &k)));
    }
    for (row, r, w, _) in genre_rows() {
        let w = strings(w);
        case("no_genre", row, json!({ "record": r, "genres": w }), answer(no_genre(&r, &w)));
    }
    for (row, r, y, _) in year_rows() {
        case("no_year", row, json!({ "record": r, "year": year(&y) }), answer(no_year(&r, &y)));
    }
    for (row, r, p, _) in cover_rows() {
        case("no_cover", row, json!({ "record": r, "picture": picture(&p) }), answer(no_cover(&r, &p)));
    }
    for (row, r, c, _) in artist_rows() {
        let c = strings(c);
        case("no_artist", row, json!({ "record": r, "credited": c }), answer(no_artist(&r, &c)));
    }
    for (row, r, t, _) in tracks_rows() {
        case("tracks_missing", row, json!({ "record": r, "tracks": t }), answer(tracks_missing(&r, &t)));
    }
    for (row, r, k, _) in record_rows() {
        let given = json!({
            "record": r,
            "references": references(&k.references),
            "genres": k.genres,
            "year": year(&k.year),
            "picture": picture(&k.picture),
            "credited": k.credited,
            "tracks": k.tracks,
        });
        case("record_issues", row, given, serde_json::to_value(record_issues(&r, &k)).unwrap());
    }
    for (row, s, _) in service_rows() {
        case("service_in_trouble", &format!("{}: {row}", s.name), json!({ "service": s }), answer(service_in_trouble(&s)));
    }
    for (row, failures, over, _) in failing_rows() {
        let (since, now) = (1_800_000_000_i64, 1_800_000_000 + over);
        case("failing", row, json!({ "failures": failures, "since": since, "now": now }), json!(failing(failures, since, now)));
    }
    json!({
        "about": "Each Health issue kind's one rule (cratarr-domain issues.rs; SCENARIOS-HS01 RI.1, RI.4, RI.5, RI.7, RI.9, HL.1; IS.10): what the database knows of a subject (`given`) and the issue the rule answers (`answer`, null for none). `no_genre` is given the genres the record shows, as `with_links` gave them (GEN.22). Written by `CRATARR_RULES_WRITE=1 cargo test -p cratarr-domain --test issues -- --ignored write`, only when a rule changes on purpose.",
        "cases": cases,
    })
}

const VECTORS: &str = include_str!("vectors/issues.json");

/// The shared cases are the rules' answers: a rule changed without its vectors written again fails here.
#[test]
fn the_vectors_are_the_rules_answers() {
    let kept: serde_json::Value = serde_json::from_str(VECTORS).expect("tests/vectors/issues.json reads");
    assert_eq!(kept, vectors(), "tests/vectors/issues.json is not what the rules answer: write it again, on purpose");
}

#[test]
#[ignore = "writes the vectors: only when a rule changes on purpose"]
fn write() {
    if std::env::var("CRATARR_RULES_WRITE").as_deref() != Ok("1") {
        return;
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/vectors/issues.json");
    std::fs::write(path, serde_json::to_string_pretty(&vectors()).unwrap() + "\n").unwrap();
}
