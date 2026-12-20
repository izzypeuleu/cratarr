//! SCENARIOS-HS01's record issues on the whole app (RI.1–RI.7, RI.9; IS.10): Health's report, an issue's own read and a record's
//! own Health, each through the app as the routes call it, over a catalogue of the tests' own. Folder 0 is MUSIC (a main library),
//! 1 IN (Incoming), 2 OWN-A (alice's own music) and 4 MORE (a main library) as the served kinds say.

use std::sync::Arc;

use cratarr_domain::facts::{RefTrack, Reference};

use super::App;
use cratarr_store::catalogue::records::Ref;
use cratarr_library::ids;
use cratarr_store::serve::copies::Kind;

const MUSIC: i64 = 0;
const IN: i64 = 1;
const OWN_A: i64 = 2;
const MORE: i64 = 4;

/// Track n's length: 200 s and n s.
fn ms(n: u32) -> i64 {
    200_000 + i64::from(n) * 1_000
}

struct Fx {
    serve: Arc<cratarr_served::serve::Serve>,
    app: Arc<App>,
    root: std::path::PathBuf,
}

impl Drop for Fx {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

impl Fx {
    async fn new(name: &str) -> Fx {
        Fx::open(name, false).await
    }

    /// With MUSIC a folder on disk (folder 0), for records made of real files (`real`, then `walked`).
    async fn with_music(name: &str) -> Fx {
        Fx::open(name, true).await
    }

    /// With every library a folder on disk, MUSIC (0) to MORE (4), so a walk's hold names MORE by its folder.
    async fn with_more(name: &str) -> Fx {
        Fx::open_in(name, &["music", "in", "own-a", "unused", "more"]).await
    }

    async fn open(name: &str, music: bool) -> Fx {
        Fx::open_in(name, if music { &["music"] } else { &[] }).await
    }

    async fn open_in(name: &str, on_disk: &[&str]) -> Fx {
        let root = cratarr_catalogue::tags::fixtures::dir(&format!("hs01-{name}"));
        std::fs::create_dir_all(root.join(cratarr_store::playlists::PLAYLIST_DIR)).unwrap();
        std::fs::create_dir_all(root.join("music")).unwrap();
        let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.library.set_kinds(vec![(MUSIC, Kind::Main), (IN, Kind::Incoming), (OWN_A, Kind::Own), (MORE, Kind::Main)]);
        let folders: Vec<std::path::PathBuf> = on_disk.iter().map(|f| root.join(f)).collect();
        for f in &folders {
            std::fs::create_dir_all(f).unwrap();
        }
        serve.attach_catalogue(Arc::new(cratarr_store::catalogue::Catalogue::open(None, folders).unwrap()));
        let cfg = cratarr_core::config::Config::from_lookup(|_| None).unwrap();
        let saved = cratarr_store::settings::Saved { music_folder: Some(root.to_string_lossy().into_owned()), ..Default::default() };
        let app = App::new(cfg, saved, cratarr_store::settings::Origin::Env, Some(serve.clone())).await.unwrap();
        Fx { serve, app, root }
    }

    fn cat(&self) -> &Arc<cratarr_store::catalogue::Catalogue> {
        self.serve.catalogue()
    }

    fn sql(&self, sql: &str, p: impl rusqlite::Params) {
        self.cat().db_for_tests().execute(sql, p).unwrap();
    }

    /// A record of `title` by `artist`, credited to them, with no file yet.
    fn record(&self, title: &str) -> i64 {
        let r = self.cat().record_for_tests(title, 0);
        self.sql("UPDATE records SET artist = 'Archive Unit' WHERE id = ?1", [r]);
        self.sql("INSERT INTO artists (born, name, key) VALUES (1, 'Archive Unit', 'archive unit')", []);
        self.sql("INSERT INTO record_artists (record, artist, position) VALUES (?1, last_insert_rowid(), 0)", [r]);
        r
    }

    /// A copy of `record` in `folder`: each file (its place, its TITLE, its length) on a track of its own, numbered of `total`.
    fn copy(&self, record: i64, folder: i64, files: &[(u32, String, i64)], total: u32) {
        let total = total.to_string();
        for (n, title, ms) in files {
            let track = self.cat().track_for_tests(record, *n);
            let number = n.to_string();
            let tags = [("title", title.as_str()), ("tracknumber", number.as_str()), ("totaltracks", total.as_str()), ("artist", "Archive Unit"), ("album", "x")];
            self.cat().file_for_tests(cratarr_domain::ids::FolderKey::of_row(folder), &format!("r{record}/{folder}/{n:02} {title}.flac"), track, *ms, &tags);
        }
    }

    /// S1–S`n` as files, each its length, in `folder`.
    fn salt_copy(&self, record: i64, folder: i64, n: u32) {
        self.copy(record, folder, &(1..=n).map(|i| (i, format!("S{i}"), ms(i))).collect::<Vec<_>>(), n);
    }

    fn refer(&self, record: i64, source: &str, kind: &str, value: &str, how: &str) {
        assert!(self.cat().set_reference(&ids::record(record), &Ref::new(source, kind, value), how).unwrap(), "{source} {value} kept");
    }

    fn keep(&self, record: i64, source: &str, kind: &str, value: &str, tracks: &[(String, Option<i64>)]) {
        let list: Vec<RefTrack> = tracks.iter().zip(1..).map(|((title, ms), position)| RefTrack { side: None, disc: 1, position, title: title.clone(), length_ms: *ms, recording: None }).collect();
        self.cat().keep_list(record, &Reference::new(source, kind, value), &list, 1).unwrap();
    }

    fn words(&self, record: i64, source: &str, words: &[&str], ok: bool, at: i64) {
        let words: Vec<cratarr_store::userdata::words::RawWord> = words.iter().map(|w| cratarr_store::userdata::words::RawWord { word: w.to_string(), kind: "tag".into(), weight: 1.0 }).collect();
        self.serve.userdata.set_words(&format!("album:{}", ids::record(record)), source, &words, ok, at).unwrap();
    }

    fn built(&self) {
        self.serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
    }

    /// A record of real FLACs in MUSIC's `album` folder: each (number, title) tagged as a release has it, of `total`, by Archive
    /// Unit, with no genre. Read by `walked`.
    fn real(&self, album: &str, tracks: &[(u32, &str)], total: u32) {
        use lofty::tag::ItemKey;
        let dir = self.root.join("music").join(album);
        std::fs::create_dir_all(&dir).unwrap();
        for (n, title) in tracks {
            let stem = format!("{n:02} {title}");
            cratarr_catalogue::tags::fixtures::flac(&dir, &stem);
            let (number, total) = (n.to_string(), total.to_string());
            let set = |t: &mut lofty::tag::Tag| {
                for (key, value) in [
                    (ItemKey::AlbumTitle, album),
                    (ItemKey::AlbumArtist, "Archive Unit"),
                    (ItemKey::TrackArtist, "Archive Unit"),
                    (ItemKey::TrackTitle, title),
                    (ItemKey::TrackNumber, number.as_str()),
                    (ItemKey::TrackTotal, total.as_str()),
                ] {
                    t.insert_text(key, value.to_string());
                }
            };
            cratarr_gate::retag::rewrite(&cratarr_gate::turn::Turn::for_tests(), &dir.join(format!("{stem}.flac")), set, |_| Ok(())).unwrap();
        }
    }

    /// The real files read, their records made and the library built: each record by its title.
    fn walked(&self, titles: &[&str]) -> Vec<i64> {
        let cat = self.cat();
        cat.walk_all();
        cat.reread(&walkdir(&self.root.join("music"))).unwrap();
        cat.identify().unwrap();
        self.built();
        titles
            .iter()
            .map(|t| cat.db_for_tests().query_row("SELECT id FROM records WHERE title = ?1 AND retired_at IS NULL", [t], |r| r.get::<_, i64>(0)).unwrap_or_else(|e| panic!("{t}: {e}")))
            .collect()
    }

    /// Health's finding `key` as the report has it: each item's (record, line).
    async fn lines(&self, key: &str) -> Vec<(String, String)> {
        let report = self.app.health_report(&cratarr_core::serve::who::Acting::Cratarr).await;
        let mut out: Vec<(String, String)> = report
            .findings
            .iter()
            .filter(|f| f.key == key)
            .flat_map(|f| &f.items)
            .map(|i| (i.album.clone().map(|a| a.1).unwrap_or_default(), i.line.clone().unwrap_or_default()))
            .collect();
        out.sort();
        out
    }

    /// A record's own Health (RS9's section): each issue of its record (`library:*`) as (key, line).
    async fn own(&self, record: i64) -> Vec<(String, String)> {
        let h = self.app.record_health("cratarr", &ids::record(record), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let mut out: Vec<(String, String)> = h
            .findings
            .iter()
            .filter(|f| f.key.starts_with("library:"))
            .flat_map(|f| f.items.iter().map(move |i| (f.key.clone(), i.line.clone().unwrap_or_default())))
            .collect();
        out.sort();
        out
    }
}

/// Every file under `dir`.
fn walkdir(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walkdir(&p))
        } else {
            out.push(p)
        }
    }
    out
}

/// S1–S`n`, each its length (`ms`), as a list gives them.
fn salt(n: u32) -> Vec<(String, Option<i64>)> {
    (1..=n).map(|i| (format!("S{i}"), Some(ms(i)))).collect()
}

const NO_REFERENCE: &str = "No reference yet";
const NO_LIST: &str = "No list agrees yet";

/// RI.1 (VR11, VR15; OQ-HS01-4 (a), OQ-HS01-5 (a), T-HS01-19, T-HS01-21): References missing lists a had, live record not checked by
/// hand whose files name no MusicBrainz release and no kept list agrees with, at Warning: "No reference yet" where nothing references
/// it, "No list agrees yet" where something does (Last.fm's kept words, a link, a hand's paste) or it keeps only guessed lists. A
/// match found by name is a reference only where today's pairing confirms it whole (al-425); a failed Last.fm re-ask, Last.fm
/// switched off or MusicBrainz switched off move nothing; the count stays 10 as each step moves a record between the two lines.
/// Never a record off whose files no kept list agrees with, nor one on that a kept list agrees with. Red first: today's item is
/// one line at Info, keeps al-407 off while MusicBrainz is on and al-401, al-402, al-403 off by their references.
#[tokio::test(flavor = "multi_thread")]
async fn references_missing_by_agreement_with_its_two_lines() {
    use cratarr_store::{app::switches::DISCOGS, app::switches::LASTFM, app::switches::MUSICBRAINZ, app::switches::set_for_tests};
    let _state = cratarr_records::app::references::TestState::set().await;
    let fx = Fx::new("ri1").await;
    let r = |t: &str| fx.record(t);
    let al400 = r("Harbour Ledger");
    fx.salt_copy(al400, MUSIC, 10);
    fx.refer(al400, "musicbrainz", "release", "R400", "files");
    let al401 = r("Quiet Engines");
    fx.salt_copy(al401, MUSIC, 10);
    fx.refer(al401, "discogs", "release", "D401", "link");
    fx.keep(al401, "discogs", "release", "D401", &salt(12));
    let al402 = r("Paper Coast");
    fx.salt_copy(al402, MUSIC, 10);
    fx.refer(al402, "bandcamp", "album", "https://papercoast.bandcamp.com/album/paper-coast", "link");
    let al403 = r("Low Fields II");
    fx.salt_copy(al403, MUSIC, 10);
    fx.words(al403, "lastfm", &["idm", "ambient"], true, 1);
    let al404 = r("Untitled Shore II");
    fx.salt_copy(al404, MUSIC, 10);
    let al405 = r("Second Light");
    fx.salt_copy(al405, MUSIC, 10);
    fx.refer(al405, "musicbrainz", "release", "R405", "search");
    let al406 = r("Grey Pier");
    fx.salt_copy(al406, MUSIC, 10);
    fx.cat().set_checked_by_hand(al406, true).unwrap();
    let al407 = r("Field Recordings");
    fx.salt_copy(al407, MUSIC, 10);
    fx.refer(al407, "musicbrainz", "release", "R407", "search");
    fx.cat().wait_for_list_for_tests(al407, "R407");
    let al425 = r("Field Recordings II");
    fx.salt_copy(al425, MUSIC, 8);
    fx.refer(al425, "musicbrainz", "release", "R425", "search");
    fx.keep(al425, "musicbrainz", "release", "R425", &(1..=8).map(|i| (format!("S{i}"), Some(ms(i) + 1_500))).collect::<Vec<_>>());
    let al408 = r("Signal Fires");
    fx.salt_copy(al408, MUSIC, 10);
    fx.refer(al408, "discogs", "release", "D408", "link");
    fx.keep(al408, "discogs", "release", "D408", &salt(10));
    let al409 = r("Low Fields III");
    fx.salt_copy(al409, MUSIC, 10);
    fx.words(al409, "lastfm", &[], true, 1);
    fx.words(al409, "lastfm", &[], false, 2);
    let (al419, al420) = (r("Twin Harbour"), r("Twin Harbour (Deluxe)"));
    fx.salt_copy(al419, MUSIC, 10);
    fx.salt_copy(al420, MUSIC, 12);
    for rec in [al419, al420] {
        fx.refer(rec, "musicbrainz", "release-group", "G419", "link");
        fx.keep(rec, "musicbrainz", "release-group", "G419", &salt(10));
    }
    let al421 = r("Kitchen Tapes");
    fx.salt_copy(al421, OWN_A, 4);
    let al422 = r("Far Shelf");
    fx.salt_copy(al422, MORE, 4);
    // Not had (alice's "Answered"), a retired record and a merged one, none referenced.
    let _answered = r("Answered");
    let retired = r("Retired Shore");
    fx.salt_copy(retired, MUSIC, 2);
    fx.sql("UPDATE records SET retired_at = 1 WHERE id = ?1", [retired]);
    let merged = r("Merged Shore");
    fx.salt_copy(merged, MUSIC, 2);
    fx.sql("UPDATE records SET merged_into = ?1 WHERE id = ?2", [al404, merged]);
    set_for_tests(DISCOGS, false);
    fx.built();
    let al = ids::record;
    let want = |three: &str, seven: &str, nine: &str| -> Vec<(String, String)> {
        let mut w = vec![
            (al(al401), NO_LIST.to_string()),
            (al(al402), NO_LIST.to_string()),
            (al(al403), three.to_string()),
            (al(al404), NO_REFERENCE.to_string()),
            (al(al405), NO_REFERENCE.to_string()),
            (al(al407), seven.to_string()),
            (al(al409), nine.to_string()),
            (al(al420), NO_LIST.to_string()),
            (al(al421), NO_REFERENCE.to_string()),
            (al(al422), NO_REFERENCE.to_string()),
        ];
        w.sort();
        w
    };
    let level = |fx: &Fx| {
        let fx = fx.app.clone();
        async move { fx.health_report(&cratarr_core::serve::who::Acting::Cratarr).await.findings.into_iter().find(|f| f.key == "library:references").map(|f| (f.level, f.count)) }
    };
    for on in [true, false] {
        set_for_tests(MUSICBRAINZ, on);
        assert_eq!(fx.lines("library:references").await, want(NO_LIST, NO_REFERENCE, NO_REFERENCE), "MusicBrainz on: {on}");
    }
    set_for_tests(MUSICBRAINZ, true);
    assert_eq!(level(&fx).await, Some((cratarr_domain::issues::Level::Warning, 10)), "a Warning, counting 10");
    // RS01's line: the record's own Health says exactly the row's word.
    for (rec, line) in [(al401, NO_LIST), (al404, NO_REFERENCE), (al407, NO_REFERENCE)] {
        assert!(fx.own(rec).await.contains(&("library:references".to_string(), line.to_string())), "{rec}: {:?}", fx.own(rec).await);
    }
    for rec in [al400, al406, al425, al408, al419] {
        assert!(!fx.own(rec).await.iter().any(|(k, _)| k == "library:references"), "{rec} off");
    }
    // (i) Last.fm asked again about al-403, failing: its words kept, its reference with them.
    fx.words(al403, "lastfm", &[], false, 3);
    assert_eq!(fx.lines("library:references").await, want(NO_LIST, NO_REFERENCE, NO_REFERENCE), "(i)");
    // (ii) Last.fm switched off.
    set_for_tests(LASTFM, false);
    assert_eq!(fx.lines("library:references").await, want(NO_LIST, NO_REFERENCE, NO_REFERENCE), "(ii)");
    // (iii) Last.fm on, answering for al-403 with no words.
    set_for_tests(LASTFM, true);
    fx.words(al403, "lastfm", &[], true, 4);
    assert_eq!(fx.lines("library:references").await, want(NO_REFERENCE, NO_REFERENCE, NO_REFERENCE), "(iii)");
    // (iv) Last.fm answers for al-409 with "dub".
    fx.words(al409, "lastfm", &["dub"], true, 5);
    assert_eq!(fx.lines("library:references").await, want(NO_REFERENCE, NO_REFERENCE, NO_LIST), "(iv)");
    // (v) al-407's guessed list read and kept, tracks 4 and 7 off by 5 s and 9 s: not known whole.
    fx.keep(al407, "musicbrainz", "release", "R407", &(1..=10).map(|i| (format!("S{i}"), Some(ms(i) + if i == 4 { 5_000 } else if i == 7 { 9_000 } else { 0 }))).collect::<Vec<_>>());
    fx.cat().list_read(al407).unwrap();
    for on in [true, false] {
        set_for_tests(MUSICBRAINZ, on);
        assert_eq!(fx.lines("library:references").await, want(NO_REFERENCE, NO_LIST, NO_LIST), "(v), MusicBrainz on: {on}");
    }
    set_for_tests(MUSICBRAINZ, true);
    assert_eq!(level(&fx).await, Some((cratarr_domain::issues::Level::Warning, 10)), "still 10");
}

/// RI.3 (kind 8; T-HS01-6): 120 records no reference speaks for, "Bulk 120" sorting last. The row counts 120; Bulk 120's own Health
/// shows its line; the issue's own read reaches all 120 in pages, and its search finds Bulk 120. The report's answer may cut its
/// items; a check never does. Never a line depending on a place in a list; never a subject the read can't reach. Red first: the
/// check cut its items at 100 and the record's Health reused it.
#[tokio::test(flavor = "multi_thread")]
async fn a_records_line_is_found_among_all() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let fx = Fx::with_music("ri3").await;
    let titles: Vec<String> = (1..=120).map(|n| format!("Bulk {n:03}")).collect();
    for t in &titles {
        fx.real(t, &[(1, "S1")], 1);
    }
    let bulk = fx.walked(&titles.iter().map(String::as_str).collect::<Vec<_>>());
    let last = *bulk.last().unwrap();
    let report = fx.app.health_report(&cratarr_core::serve::who::Acting::Cratarr).await;
    let f = report.findings.iter().find(|f| f.key == "library:references").expect("References missing");
    assert_eq!(f.count, 120, "the row counts 120");
    assert!(f.items.len() <= 100, "the report's answer may cut its items");
    assert!(fx.own(last).await.contains(&("library:references".to_string(), NO_REFERENCE.to_string())), "Bulk 120's own Health shows its line");
    let first = fx.app.health_issue("library:references", 0, 100, None, &cratarr_core::serve::who::Acting::Cratarr).await.expect("the issue's own read");
    assert_eq!((first.count, first.matched, first.items.len()), (120, 120, 100));
    let rest = fx.app.health_issue("library:references", 100, 100, None, &cratarr_core::serve::who::Acting::Cratarr).await.expect("its second page");
    assert_eq!(rest.items.len(), 20, "all 120 reached");
    assert_eq!(rest.items.last().and_then(|i| i.album.clone()).map(|a| a.1), Some(ids::record(last)), "Bulk 120 last, by artist then title");
    let found = fx.app.health_issue("library:references", 0, 100, Some("bulk 120"), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    assert_eq!((found.matched, found.items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>()), (1, vec!["Bulk 120"]), "Health's search finds it");
    assert!(fx.app.health_issue("library:nothing", 0, 100, None, &cratarr_core::serve::who::Acting::Cratarr).await.is_none(), "no such issue now");
}

/// RI.2 (21:37, GEN.58): "MusicBrainz ids missing" goes: no finding and no record line for a record whose files hold no MusicBrainz
/// id; its plan refused, "Quiet until 0.19"; the wording has no "MusicBrainz ids". Red first: it was raised at Info, its plan made.
#[tokio::test(flavor = "multi_thread")]
async fn no_issue_for_musicbrainz_ids() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let fx = Fx::new("ri2").await;
    let (al401, al400) = (fx.record("Quiet Engines"), fx.record("Harbour Ledger"));
    fx.salt_copy(al401, MUSIC, 3);
    fx.salt_copy(al400, MUSIC, 3);
    fx.refer(al400, "musicbrainz", "release", "R400", "files");
    fx.built();
    let report = fx.app.health_report(&cratarr_core::serve::who::Acting::Cratarr).await;
    assert!(!report.findings.iter().any(|f| f.key == "library:musicbrainz"), "{:?}", report.findings.iter().map(|f| &f.key).collect::<Vec<_>>());
    for rec in [al401, al400] {
        assert!(!fx.own(rec).await.iter().any(|(k, _)| k == "library:musicbrainz"));
    }
    let refused = cratarr_incoming::app::fix_plans::plan(&fx.app, "fix:library:musicbrainz", None, &cratarr_core::serve::who::Acting::Cratarr, cratarr_outside::app::outside::By::for_tests()).await.unwrap_err();
    assert_eq!(refused.to_string(), cratarr_incoming::app::incoming::QUIET);
    assert_ne!(cratarr_base::app::health_base::name_of("library:musicbrainz"), "Missing MusicBrainz ids");
    assert!(cratarr_base::app::health_findings::label_of("library:musicbrainz").is_none(), "no MusicBrainz ids in the words");
}

/// RI.4 (GEN.65): No genre by the genres a record shows. (b) Bare Room: no words, Last.fm and Discogs asked and answered with none:
/// "No genre", its item saying both answered; once the hand sets Electronic the line leaves. (c) Lone Style: only a style linked to
/// no genre: "No genre". Never "No genre" on a record that shows one. Red first: `library:genre` read the files' GENRE alone.
#[tokio::test(flavor = "multi_thread")]
async fn no_genre_is_judged_by_the_words_a_record_shows() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let fx = Fx::with_music("ri4").await;
    for album in ["Bare Room", "Lone Style", "Shown"] {
        fx.real(album, &[(1, "S1"), (2, "S2")], 2);
    }
    let [bare, lone, shown]: [i64; 3] = fx.walked(&["Bare Room", "Lone Style", "Shown"]).try_into().unwrap();
    for source in ["lastfm", "discogs"] {
        fx.words(bare, source, &[], true, 1);
    }
    fx.words(lone, "lastfm", &["Hauntology"], true, 1);
    fx.serve.userdata.set_overrides(&[ids::record(shown)], &[("genres".to_string(), Some(serde_json::json!(["Electronic"])))], 1).unwrap();
    let genre = |fx: &Fx| {
        let app = fx.app.clone();
        async move {
            let report = app.health_report(&cratarr_core::serve::who::Acting::Cratarr).await;
            report.findings.into_iter().filter(|f| f.key == "library:genre").flat_map(|f| f.items).map(|i| (i.album.unwrap().1, i.asked.iter().map(|a| (a.source.clone(), a.answered)).collect::<Vec<_>>())).collect::<Vec<_>>()
        }
    };
    let found = genre(&fx).await;
    let of = |rec: i64| found.iter().find(|(a, _)| *a == ids::record(rec)).map(|(_, asked)| asked.clone());
    assert_eq!(of(bare), Some(vec![("discogs".to_string(), true), ("lastfm".to_string(), true)]), "(b) No genre, both said to have answered with none");
    assert!(of(lone).is_some(), "(c) a style linked to no genre gives none");
    assert_eq!(of(shown), None, "a record that shows a genre has no line");
    fx.serve.userdata.set_overrides(&[ids::record(bare)], &[("genres".to_string(), Some(serde_json::json!(["Electronic"])))], 2).unwrap();
    assert!(!genre(&fx).await.iter().any(|(a, _)| *a == ids::record(bare)), "the line leaves once the hand sets a genre");
    assert!(!fx.own(bare).await.iter().any(|(k, _)| k == "library:genre"), "and from its own Health with it");
}

/// RI.5 (T-HS01-1, T-HS01-22; FA13, FA14): No year, No cover and No artist by what the database knows. al-412: its year 2011 by its
/// linked MusicBrainz reference: no line. "Two Years": 2014 and 2015, versions, none chosen: no line. al-413: "No year" until the
/// hand sets 2009. al-414: "No cover" until a cover is chosen. al-414b: the Cover Art Archive's front kept: no line. al-418: credits
/// no one: "No artist". Red first: the rows read the files' DATE, the served cover and ALBUMARTIST.
#[tokio::test(flavor = "multi_thread")]
async fn missing_facts_are_judged_by_what_the_database_knows() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let fx = Fx::new("ri5").await;
    let [al412, two, al413, al414, al414b, al418] = ["Undated", "Two Years", "Undated Too", "Blank Sleeve", "Blank Sleeve II", "Nameless"].map(|t| fx.record(t));
    for rec in [al412, two, al413, al414, al414b, al418] {
        fx.salt_copy(rec, MUSIC, 3);
    }
    fx.refer(al412, "musicbrainz", "release", "R412", "link");
    fx.sql("INSERT INTO facts (record, fact, source, ref, value, at) VALUES (?1, 'year', 'musicbrainz', 'release:R412', '2011', 1)", [al412]);
    fx.refer(two, "musicbrainz", "release", "R2", "link");
    fx.refer(two, "discogs", "release", "D2", "link");
    fx.sql("INSERT INTO facts (record, fact, source, ref, value, at) VALUES (?1, 'year', 'musicbrainz', 'release:R2', '2014', 1)", [two]);
    fx.sql("INSERT INTO facts (record, fact, source, ref, value, at) VALUES (?1, 'year', 'discogs', 'release:D2', '2015', 1)", [two]);
    fx.sql("INSERT INTO record_covers (record, bytes, mime, source, at, how) VALUES (?1, x'00', 'image/jpeg', 'coverartarchive', 1, 'first')", [al414b]);
    fx.sql("DELETE FROM record_artists WHERE record = ?1", [al418]);
    fx.built();
    let rows = |fx: &Fx| {
        let app = fx.app.clone();
        async move {
            let report = app.health_report(&cratarr_core::serve::who::Acting::Cratarr).await;
            let mut out: Vec<(String, String)> = report
                .findings
                .into_iter()
                .filter(|f| matches!(f.key.as_str(), "library:year" | "library:cover" | "library:album-artist"))
                .flat_map(|f| f.items.into_iter().map(move |i| (f.key.clone(), i.album.unwrap().1)))
                .collect();
            out.sort();
            out
        }
    };
    let k = |key: &str, rec: i64| (key.to_string(), ids::record(rec));
    let mut want = vec![k("library:album-artist", al418), k("library:cover", al412), k("library:cover", two), k("library:cover", al413), k("library:cover", al414), k("library:cover", al418), k("library:year", al413), k("library:year", al414), k("library:year", al414b), k("library:year", al418)];
    want.sort();
    assert_eq!(rows(&fx).await, want);
    assert!(fx.own(al418).await.contains(&("library:album-artist".to_string(), "No artist".to_string())), "No artist, its line");
    fx.serve.userdata.set_overrides(&[ids::record(al413)], &[("year".to_string(), Some(serde_json::json!(2009)))], 2).unwrap();
    fx.sql("INSERT INTO record_covers (record, bytes, mime, source, who, at, how) VALUES (?1, x'00', 'image/jpeg', 'hand', 'root', 2, 'hand')", [al414]);
    let after = rows(&fx).await;
    assert!(!after.contains(&k("library:year", al413)), "the hand's year takes al-413 off");
    assert!(!after.contains(&k("library:cover", al414)), "the chosen cover takes al-414 off");
}

/// RI.6, RI.7 (OQ-HS01-8 (a), T-HS01-2, T-HS01-23): files that differ from the database raise nothing: a record whose files number two
/// tracks 04 raises no track or disc numbers row, and no `words:*`, `library:rules` or `library:musicbrainz` row is raised at all.
/// Red first: `library:track-numbers` listed it.
#[tokio::test(flavor = "multi_thread")]
async fn files_that_differ_raise_nothing() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let fx = Fx::with_music("ri6").await;
    fx.real("Harbour Ledger", &[(1, "S1"), (4, "S2"), (4, "S3")], 3);
    let r = fx.walked(&["Harbour Ledger"])[0];
    let keys: Vec<String> = fx.app.health_report(&cratarr_core::serve::who::Acting::Cratarr).await.findings.into_iter().map(|f| f.key).collect();
    for gone in ["library:track-numbers", "library:discs", "library:rules", "library:musicbrainz"] {
        assert!(!keys.contains(&gone.to_string()), "{gone}: {keys:?}");
    }
    assert!(!keys.iter().any(|k| k.starts_with("words:")), "{keys:?}");
    assert!(!fx.own(r).await.iter().any(|(k, _)| k == "library:track-numbers" || k == "library:discs"));
}

/// RI.9 (VR31, COU.6, T-HS01-23): Gap Rows, no reference, its files numbered 01, 02 and 04, each of 4: Tracks missing lists it with 03,
/// its line saying no list is kept to judge it by; it is also on References missing, each issue its own. Never a gap item dropped for
/// want of a MusicBrainz release. A guard of the gap items, with the wording table's line: today's said "no MusicBrainz match yet".
#[tokio::test(flavor = "multi_thread")]
async fn gap_items_stay_by_the_files_numbers() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let fx = Fx::with_music("ri9").await;
    fx.real("Gap Rows", &[(1, "S1"), (2, "S2"), (4, "S4")], 4);
    let gap = fx.walked(&["Gap Rows"])[0];
    let report = fx.app.health_report(&cratarr_core::serve::who::Acting::Cratarr).await;
    let item = report.findings.iter().filter(|f| f.key == "library:incomplete").flat_map(|f| &f.items).find(|i| i.album.as_ref().map(|a| a.1.as_str()) == Some(ids::record(gap).as_str())).expect("a gap item");
    assert_eq!((item.missing.clone(), item.line.as_deref()), (vec!["03".to_string()], Some(cratarr_domain::issues::NO_LIST_JUDGES)));
    let own = fx.own(gap).await;
    assert!(own.contains(&("library:incomplete".to_string(), cratarr_domain::issues::NO_LIST_JUDGES.to_string())) && own.contains(&("library:references".to_string(), NO_REFERENCE.to_string())), "{own:?}");
}

/// IS.10 (the owner's "Issues are facts of their objects", PLAN §0): one rule decides a record's issues, and Health and the record
/// read it. (Scan) every record issue kind is decided in domain `issues.rs` alone: Health's reader hands the stores to
/// `issues::record_issues`, and the report's check and the record's own Health both group its answer through one function; the
/// deciders that were (`lacking`, `unreferenced`, `files_agree_in`, `gaps_in` in Health) are gone. (Equivalence) for every record,
/// its own Health's issues are exactly Health's items naming it, words alike; after the hand's genre, No genre leaves both together.
/// Red first: Health decided its rows in its own checks.
#[tokio::test(flavor = "multi_thread")]
async fn health_and_the_sheet_read_one_rule() {
    let src = |p: &str| cratarr_test_utils::code::file(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(p)).unwrap_or_default();
    let (health, reader) = (src("health/src/app/health.rs"), src("health/src/app/record_issues.rs"));
    assert_eq!(reader.matches("issues::record_issues(").count(), 1, "the reader hands the stores to the one rule");
    assert_eq!(health.matches("self.record_findings(").count(), 2, "the report's check and the record's own Health, through one grouping");
    for gone in ["lacking()", "unreferenced(", "fn gaps_in", "file_words::findings", "ruled_albums", "renumber::off", "\"library:musicbrainz\""] {
        assert!(!health.contains(gone), "Health decides no record issue itself: {gone}");
    }
    let store = src("store/src/catalogue/records.rs") + &src("store/src/catalogue/lists.rs");
    assert!(!store.contains("fn unreferenced") && !store.contains("fn files_agree_in"), "the store decides none");
    let _state = cratarr_records::app::references::TestState::set().await;
    let fx = Fx::with_music("is10").await;
    for album in ["Quiet Engines", "Untitled Shore II", "Bare Room"] {
        fx.real(album, &[(1, "S1"), (2, "S2"), (3, "S3")], 3);
    }
    fx.real("Tide Rows", &[(1, "S1"), (3, "S3")], 3);
    let [a, b, c, d]: [i64; 4] = fx.walked(&["Quiet Engines", "Untitled Shore II", "Bare Room", "Tide Rows"]).try_into().unwrap();
    fx.refer(a, "discogs", "release", "D401", "link");
    fx.keep(a, "discogs", "release", "D401", &salt(4));
    let before = same(&fx, [a, b, c, d]).await;
    assert_eq!(before, 4, "each shows no genre");
    fx.serve.userdata.set_overrides(&[ids::record(c)], &[("genres".to_string(), Some(serde_json::json!(["Electronic"])))], 2).unwrap();
    assert_eq!(same(&fx, [a, b, c, d]).await, 3, "No genre leaves the record and Health's count together");
    assert!(!fx.own(c).await.iter().any(|(k, _)| k == "library:genre"));
}

/// IS.10's other subjects (HS01 run 3's "Not done"): an arrival with a better copy, MORE unreachable (held) and Discogs failing. (Scan)
/// Incoming's issues (a better copy, a record in two libraries, a conversion failed, an arrival waiting) are decided by one function
/// in cratarr-domain's `issues.rs`, as a held library's (`library_held`) and a service's (`service_in_trouble`) are: Health only says
/// them, and every other reader reads the same answer (a record's own Health the same `check_incoming`, Settings' libraries the same
/// `held_issues`, Settings › Connections Health's own rows). (Equivalence) MORE held: Health's item is exactly the issue Settings'
/// libraries read for it; Discogs failing: Health's row says the state word Settings › Connections says. Red first: Health decides
/// Incoming's issues itself (their keys, levels and words in health.rs).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "0.22: HS01's IS.10 extras moved there by the runway re-cut (the owner, 2026-11-26 09:10); red until that run"]
async fn every_subjects_issue_is_decided_by_the_one_rule() {
    let src = |p: &str| cratarr_test_utils::code::module(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(p)).unwrap_or_default();
    let (health, issues, settings) = (src("health/src/app/health.rs"), src("domain/src/issues.rs"), src("base/src/app/settings.rs"));
    for key in ["\"incoming:upgrades\"", "\"incoming:duplicates\"", "\"incoming:failed\"", "\"incoming:arrived\""] {
        assert!(!health.contains(key), "Health decides no arrival's issue itself: {key}");
        assert!(issues.contains(key), "the one rule decides it: {key}");
    }
    assert_eq!(health.matches("self.check_incoming()").count(), 2, "the report's and a record's own Health read one check of Incoming");
    let everywhere = ["health/src/app/health.rs", "base/src/app/library.rs", "base/src/app/settings.rs", "api/src/api.rs", "app/src/app/app_health.rs"].map(src).concat();
    assert_eq!(everywhere.matches("issues::library_held(").count(), 1, "a held library's issue decided once");
    assert!(health.contains("library.held_issues()") && settings.contains("lib.held_issues()"), "Health and Settings' libraries read the one answer");
    assert_eq!(everywhere.matches("issues::service_in_trouble(").count(), 1, "a service's issue decided once");
    let _state = cratarr_records::app::references::TestState::set().await;
    let fx = Fx::with_more("is10-subjects").await;
    // MORE held: the walk found its files gone at once.
    fx.sql("INSERT OR REPLACE INTO meta (key, value) VALUES ('held:4', '{\"missing\":2475,\"since\":1800000000}')", []);
    let report = fx.app.health_report(&cratarr_core::serve::who::Acting::Cratarr).await;
    let held: Vec<(Option<String>, String, Option<String>, Option<i64>)> =
        report.findings.iter().filter(|f| f.key == "library:held").flat_map(|f| &f.items).map(|i| (i.folder.clone(), i.title.clone(), i.line.clone(), i.since)).collect();
    let libraries: Vec<(Option<String>, String, Option<String>, Option<i64>)> =
        fx.app.library.held_issues().unwrap().into_iter().map(|(_, _, i)| (i.folder().map(str::to_string), i.title, Some(i.line), i.since)).collect();
    assert_eq!(held, libraries, "MORE held: Health's item is the issue Settings' libraries read");
    assert_eq!(held.iter().map(|h| h.0.as_deref()).collect::<Vec<_>>(), [Some("4")], "MORE's alone");
    // Discogs failing: Health's row and Settings › Connections say one word.
    for _ in 0..5 {
        cratarr_store::app::reach::failed("discogs", "Discogs did not answer in time".into());
    }
    let at = cratarr_store::app::moment::now_secs() + 3_600;
    let rows = cratarr_health::app::health::check_connections(&cratarr_outside::app::outside::Outside::for_tests(), at);
    let row = rows.iter().find(|f| f.key.ends_with(":discogs")).map(|f| f.state.clone());
    let said = cratarr_health::app::health::connection_states(&cratarr_outside::app::outside::Outside::for_tests(), at).into_iter().find(|(n, _)| *n == "discogs").and_then(|(_, w)| w);
    cratarr_store::app::reach::answered_for_tests("discogs");
    assert!(row.is_some(), "Discogs failing has its row: {rows:?}");
    assert_eq!(row.flatten(), said, "Health's row and Settings › Connections say one word");
}

/// IS.10's equivalence: for each record, its own Health's issues are exactly Health's items naming it, words alike; No genre's count.
async fn same(fx: &Fx, records: [i64; 4]) -> u64 {
    let report = fx.app.health_report(&cratarr_core::serve::who::Acting::Cratarr).await;
    for rec in records {
        let mut named: Vec<(String, String)> = report
            .findings
            .iter()
            .filter(|f| f.key.starts_with("library:"))
            .flat_map(|f| f.items.iter().filter(|i| i.album.as_ref().map(|x| x.1.clone()) == Some(ids::record(rec))).map(move |i| (f.key.clone(), i.line.clone().unwrap_or_default())))
            .collect();
        named.sort();
        assert_eq!(fx.own(rec).await, named, "{rec}: its own Health is Health's items naming it");
    }
    report.findings.iter().find(|f| f.key == "library:genre").map_or(0, |f| f.count)
}

/// The issue's own read's answer in the page's generated types (ts-rs): `IssuePage`, its subjects (`IssueSubject`) and their asks
/// (`IssueAsked`), as the server writes them.
#[test]
fn the_issue_read_is_typed() {
    super::core::generated::current::<cratarr_base::app::health_findings::IssuePage>("issue-page");
    super::core::generated::pinned(&[("IssuePage", &["count: number", "matched: number", "items: Array<IssueSubject>"]), ("IssueSubject", &["asked: Array<IssueAsked>", "album?: [string, string]"])]);
}
