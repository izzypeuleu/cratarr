//! The artist's pure rows (DC3a 3a-2): SCENARIOS-NAMES NAMES.1 and NAMES.2 (`tests/vectors/names.json`), SCENARIOS-DC3 MATCH.5 and
//! MATCH.6 (`tests/vectors/artists.json`, `labels.json`) and PIC.1.

use serde::Deserialize;
use serde_json::Value;

use super::*;
use crate::identity::{Held, Here, Judged, Listed, judge_artist, same_label, same_listed};

const NAMES: &str = include_str!("../../tests/vectors/names.json");
const ARTISTS: &str = include_str!("../../tests/vectors/artists.json");
const LABELS: &str = include_str!("../../tests/vectors/labels.json");

#[derive(Deserialize)]
struct NameRow {
    case: String,
    hand: Option<String>,
    files: Vec<FilesName>,
    said: Vec<Said>,
    others: Vec<String>,
    shown: String,
    by: Vec<String>,
    #[serde(default)]
    sources: Option<Vec<Value>>,
}

fn name_rows() -> Vec<NameRow> {
    let v: Value = serde_json::from_str(NAMES).expect("tests/vectors/names.json reads");
    serde_json::from_value(v["rows"].clone()).expect("its rows")
}

fn check(row: &NameRow) {
    let name = resolve_name(row.hand.as_deref(), &row.files, &row.said, &row.others).unwrap_or_else(|| panic!("{}: no name", row.case));
    assert_eq!((&name.shown.value, &name.shown.by), (&row.shown, &row.by), "{}", row.case);
    assert!(!name.shown.by.is_empty(), "{}: never a name shown with no source", row.case);
    if let Some(sources) = &row.sources {
        let got: Vec<Value> = name.sources.iter().map(|s| serde_json::json!({ "value": s.value, "by": s.by })).collect();
        assert_eq!(&got, sources, "{}: its Sources", row.case);
    }
}

/// NAMES.1 (OQ-NAMES-1 (a), OQ-NAMES-3 (a)): the hand; else the files' name beside the artist's own id, giving way only on a real
/// clash; else the first service to answer that still answers. Never a name with no source; "Jimi Hendrix" never shown for ar-202
/// once MusicBrainz's name is kept; Salamanda refused for neither; ar-241 never renamed by MusicBrainz's spelling alone; ar-242's
/// name never switched by which service a re-read asked first. Red first: no rule (each artist showed its birth name).
#[test]
fn an_artists_name_comes_from_its_own_id() {
    let rows = name_rows();
    assert!(rows.len() >= 12, "the table's rows");
    for row in rows.iter().filter(|r| !r.case.starts_with("NAMES.2")) {
        check(row);
    }
}

/// NAMES.2's pure half (T-NAMES-1): the files' name is the one most files pair with the id, a main library's before own music's, the
/// names that are another artist's left out on a clash. Never own music outvoting MUSIC; never the person's name winning by count
/// against the group's own once a service has said whose it is. Red first: R6 counted every file alike and named the artist once.
#[test]
fn the_files_name_counts_beside_its_own_id_only() {
    let rows: Vec<NameRow> = name_rows().into_iter().filter(|r| r.case.starts_with("NAMES.2")).collect();
    assert_eq!(rows.len(), 4);
    for row in &rows {
        check(row);
    }
}

fn held(v: &Value) -> Vec<Held> {
    v.as_array().unwrap().iter().map(|r| Held::new(r[0].as_str().unwrap(), r[1].as_str().unwrap())).collect()
}

fn here(v: &Value) -> Vec<Here> {
    v["here"].as_array().unwrap().iter().map(|a| Here { id: a["id"].as_i64().unwrap(), name: a["name"].as_str().unwrap().into(), refs: held(&a["refs"]) }).collect()
}

/// MATCH.5: a Listed artist to an artist here by a shared reference, else one sure name. Never a verdict by the loose fold alone
/// where two fold alike; never one for a Discogs-marked name; never one moving an id another artist holds. Red first: each join its
/// own way (the stub, today's naive key match, takes the first of a key and ignores the mark and the ids held).
#[test]
fn a_listed_artist_is_judged_once() {
    let v: Value = serde_json::from_str(ARTISTS).unwrap();
    let known = here(&v);
    for row in v["judge"].as_array().unwrap() {
        let listed = Listed { name: row["name"].as_str().unwrap().into(), refs: held(&row["refs"]) };
        let judged = judge_artist(&listed, &known);
        let want = match (row["verdict"].as_i64(), row["by"].as_str(), row["why"].as_str()) {
            (Some(id), Some("reference"), _) => Judged::Reference(id),
            (Some(id), Some("name"), _) => Judged::Name { id, keep: row.get("keep").map(|k| Held::new(k[0].as_str().unwrap(), k[1].as_str().unwrap())) },
            (None, _, Some("namesakes")) => Judged::Namesakes,
            (None, _, Some("marked")) => Judged::Marked,
            (None, _, Some("holds another")) => Judged::HoldsAnother,
            (None, _, Some("nobody")) => Judged::Nobody,
            other => panic!("a verdict the table does not know: {other:?}"),
        };
        assert_eq!(judged, want, "{}", row["case"]);
    }
}

/// MATCH.6's domain half: each join moved into identity, asked as today's and as identity's, agrees but on the named rows. A9
/// (related's marks): identity's verdict among the artists here, the library's alone marked (its store twin asks today's
/// `library_artist_of` over the same rows); A18 (related's self filter): today the loose names, identity the ids; L5 (a label's right)
/// today `artist_key`, L11 (a copy's labels) today ASCII case, identity `bare_key` for both. Never a row differing that the vectors
/// don't name. A characterization: its identity half fails until the joins move (the stubs are today's).
#[test]
fn today_and_identity_agree_but_the_named_rows() {
    let v: Value = serde_json::from_str(ARTISTS).unwrap();
    let known = here(&v);
    let library: Vec<i64> = v["here"].as_array().unwrap().iter().filter(|a| a["library"] == true).map(|a| a["id"].as_i64().unwrap()).collect();
    let named = |row: &Value| row["named"].as_bool().unwrap_or(false);
    for row in v["today"].as_array().unwrap() {
        assert_eq!(row["today"] != row["identity"], named(row), "{}: named exactly where the two differ", row["case"]);
        let listed = Listed { name: row["name"].as_str().unwrap().into(), refs: vec![Held::new("musicbrainz", row["mbid"].as_str().unwrap())] };
        match row["join"].as_str().unwrap() {
            "A9" => {
                let marked = judge_artist(&listed, &known).artist().filter(|id| library.contains(id));
                assert_eq!(marked, row["identity"].as_i64(), "A9, {}", row["case"]);
            }
            "A18" => {
                let page = Listed { name: row["page"][0].as_str().unwrap().into(), refs: vec![Held::new("musicbrainz", row["page"][1].as_str().unwrap())] };
                let today = cratarr_rules::names::loose(&listed.name) == cratarr_rules::names::loose(&page.name);
                assert_eq!(if today { "dropped" } else { "kept" }, row["today"], "A18 today, {}", row["case"]);
                assert_eq!(if same_listed(&listed, &page) { "dropped" } else { "kept" }, row["identity"], "A18, {}", row["case"]);
            }
            other => panic!("a join the table does not know: {other}"),
        }
    }
    let v: Value = serde_json::from_str(LABELS).unwrap();
    for row in v["today"].as_array().unwrap() {
        assert_eq!(row["today"] != row["identity"], named(row), "{}: named exactly where the two differ", row["case"]);
        let (kept, asked) = (row["kept"].as_str().unwrap(), row["asked"].as_str().unwrap());
        let today = match row["join"].as_str().unwrap() {
            "L5" => crate::identity::artist_key(kept.trim()) == crate::identity::artist_key(asked.trim()),
            "L11" => kept.eq_ignore_ascii_case(asked),
            other => panic!("a join the table does not know: {other}"),
        };
        assert_eq!(Value::Bool(today), row["today"], "{} today, {}", row["join"], row["case"]);
        assert_eq!(Value::Bool(same_label(kept, asked)), row["identity"], "{}, {}", row["join"], row["case"]);
    }
}

fn candidate(source: &str, file: &str, at: i64, answering: bool) -> Candidate {
    Candidate { source: source.into(), file: file.into(), at, answering, credit: None, unshown: false }
}

/// PIC.1: the pick; else the first candidate to answer whose source still answers (D.1's pictures row); else the stand-in. The field's
/// address is the artist's photo with a `v` that changes whenever what shows changes. (a) TheAudioDB at t, Commons at t + 1:
/// TheAudioDB; (b) TheAudioDB answers none at t + 90 days: Commons; (c) a pick of Discogs': Discogs', whatever else; (d) none: the
/// stand-in. Never a source ranked above another (the first to answer shows, whichever it is). Red first: today's fetch ranks
/// TheAudioDB, then Commons, then Discogs, and keeps one (the stub: the stand-in).
#[test]
fn an_artists_picture_is_resolved_once() {
    let t = 1_000;
    let adb = candidate("theaudiodb", "adb-1.jpg", t, true);
    let commons = Candidate { credit: Some(Credit { author: "A. Person".into(), licence: "CC BY-SA 4.0".into(), url: "https://example.org/file".into() }), ..candidate("commons", "commons-1.jpg", t + 1, true) };
    let a = picture_of("ar-361", None, &[commons.clone(), adb.clone()]);
    assert_eq!((a.source.as_deref(), a.stand_in, a.credit.is_none()), (Some("theaudiodb"), false, true), "(a) the first to answer");
    let url = a.url.clone().expect("an address");
    assert!(url.starts_with("/api/artists/ar-361/photo?v="), "{url}");
    // Commons first, TheAudioDB later: the order of answering decides, never the source.
    let first = picture_of("ar-361", None, &[Candidate { at: t + 5, ..adb.clone() }, commons.clone()]);
    assert_eq!(first.source.as_deref(), Some("commons"), "no source ranked above another");
    assert_eq!(first.credit, commons.credit, "a Commons photo with its credit");
    let b = picture_of("ar-361", None, &[Candidate { answering: false, ..adb.clone() }, commons.clone()]);
    assert_eq!(b.source.as_deref(), Some("commons"), "(b) TheAudioDB answers none: the next that answered");
    assert_ne!(b.url, a.url, "what shows changed: its address too");
    let pick = candidate("discogs", "dc-361.jpg", t + 9, true);
    let c = picture_of("ar-361", Some(&pick), &[adb.clone(), commons.clone()]);
    assert_eq!(c.source.as_deref(), Some("discogs"), "(c) the pick, whatever else");
    let d = picture_of("ar-351", None, &[]);
    assert_eq!((d.url, d.stand_in, d.source), (None, true, None), "(d) the stand-in, with no address");
    assert!(picture_of("ar-351", None, &[Candidate { answering: false, ..adb.clone() }]).stand_in, "a source answering none shows nothing of it");
    assert_eq!(picture_of("ar-361", None, &[adb.clone(), commons.clone()]).url, Some(url), "the same picture, the same address");
}

/// What shows, as `picture_of` resolves it: its source and its address' version (none: the stand-in).
fn shows(candidates: &[Candidate]) -> Option<(String, String)> {
    let p = picture_of("ar-361", None, candidates);
    p.source.clone().map(|s| (s, p.version().unwrap_or_default().to_string()))
}

/// PIC.4's pure core (`landed`: is a re-read allowed to replace what shows). `ar-361`'s TheAudioDB photo shown since t, Commons' kept
/// at t + 1; at t + 90 days the re-read finds a different TheAudioDB photo; later TheAudioDB answers none. Then: the new photo kept as
/// a candidate and the shown one stays; after "none" the next candidate that answered shows (Commons'); no candidate ever dropped; a
/// picture a source gives again keeps its first `at`; a candidate kept unshown (T-DC3-20) shows once the artist's own read gives it.
/// Never a re-read replacing the shown photo. Red first: the stub lands nothing.
#[test]
fn a_reread_never_replaces_the_shown_picture() {
    let (t, day) = (1_000_i64, 86_400_i64);
    let credit = Credit { author: "A. Person".into(), licence: "CC BY-SA 4.0".into(), url: "https://commons.wikimedia.org/wiki/File:Sigur.jpg".into() };
    let first = landed(&[], "theaudiodb", Some(("adb-1.jpg", None)), t);
    assert_eq!(first, vec![candidate("theaudiodb", "adb-1.jpg", t, true)], "a first answer kept, answering");
    let shown = shows(&first).expect("a picture");
    assert_eq!(shown.0, "theaudiodb");
    let both = landed(&first, "commons", Some(("wm-1.jpg", Some(&credit))), t + 1);
    assert_eq!(both.len(), 2, "Commons' kept beside it");
    assert_eq!(both[1].credit.as_ref(), Some(&credit), "with its credit");
    assert_eq!(shows(&both), Some(shown.clone()), "the first to answer stays shown");
    // The re-read: TheAudioDB gives another photo.
    let reread = landed(&both, "theaudiodb", Some(("adb-2.jpg", None)), t + 90 * day);
    assert_eq!(reread.len(), 3, "the new photo kept as a candidate, nothing dropped: {reread:?}");
    assert!(reread.iter().any(|c| c.file == "adb-2.jpg" && c.at == t + 90 * day && c.answering), "kept at its own time, answering");
    assert!(reread.iter().any(|c| c.file == "adb-1.jpg" && c.at == t && c.answering), "the first keeps its time and still answers");
    assert_eq!(shows(&reread), Some(shown.clone()), "Never a re-read replacing the shown photo");
    // The same picture again: its first time kept, nothing added.
    let again = landed(&reread, "commons", Some(("wm-1.jpg", Some(&credit))), t + 91 * day);
    assert_eq!(again, reread, "a picture given again is the candidate it was");
    // TheAudioDB answers none.
    let none = landed(&again, "theaudiodb", None, t + 120 * day);
    assert_eq!(none.len(), 3, "\"none\" drops no candidate: every file a candidate names stays");
    assert!(none.iter().filter(|c| c.source == "theaudiodb").all(|c| !c.answering), "TheAudioDB's no longer answer");
    assert_eq!(shows(&none).map(|s| s.0), Some("commons".to_string()), "the next candidate that answered shows");
    assert_ne!(shows(&none), Some(shown), "what shows changed: its address too");
    // Commons answers none as well: the stand-in, every candidate still kept.
    let neither = landed(&none, "commons", None, t + 121 * day);
    assert_eq!((shows(&neither), neither.len()), (None, 3), "the stand-in; nothing dropped");
    // A row namesakes shared, kept unshown (T-DC3-20): never shown, until the artist's own read gives that picture.
    let kept = vec![Candidate { unshown: true, ..candidate("theaudiodb", "kelpe.jpg", t, true) }];
    assert_eq!(shows(&kept), None, "an unshown candidate never shows");
    let own = landed(&kept, "theaudiodb", Some(("kelpe.jpg", None)), t + 5);
    assert_eq!(own, vec![candidate("theaudiodb", "kelpe.jpg", t + 5, true)], "read by its own reference: it shows from then");
    assert_eq!(shows(&own).map(|s| s.0), Some("theaudiodb".to_string()));
}

/// PIC.5's pure core (`photo_cache`): the address of what shows now, versioned, is that picture for good; an unversioned address, or
/// one of a version no longer shown, is asked again each time; the stand-in has no address. Never a day's stale photo from
/// `max-age=86400` on an unversioned address. Red first: the stub answers 0.17's day for every ask.
#[test]
fn a_pictures_address_is_kept_only_while_it_shows() {
    let adb = candidate("theaudiodb", "adb-1.jpg", 1, true);
    let shown = picture_of("ar-361", None, std::slice::from_ref(&adb));
    let v = shown.version().expect("a versioned address").to_string();
    assert_eq!(shown.url.as_deref(), Some(format!("/api/artists/ar-361/photo?v={v}").as_str()));
    assert_eq!(photo_cache(Some(&v), &shown), PHOTO_KEPT, "the address of what shows: kept for good");
    assert_eq!(photo_cache(None, &shown), PHOTO_FRESH, "unversioned: asked again each time");
    let changed = picture_of("ar-361", None, &[Candidate { answering: false, ..adb.clone() }, candidate("commons", "wm-1.jpg", 2, true)]);
    assert_ne!(changed.version(), Some(v.as_str()), "a changed picture, another address");
    assert_eq!(photo_cache(Some(&v), &changed), PHOTO_FRESH, "the old version's address, no longer shown: asked again");
    assert_eq!(photo_cache(changed.version(), &changed), PHOTO_KEPT);
    let stand_in = picture_of("ar-351", None, &[]);
    assert_eq!((stand_in.version(), stand_in.url.as_deref()), (None, None), "the stand-in has no address, so nothing fails");
    assert_eq!(photo_cache(Some(&v), &stand_in), PHOTO_FRESH);
    for cache in [PHOTO_KEPT, PHOTO_FRESH] {
        assert!(!cache.contains("max-age=86400"), "never a day's cache: {cache}");
    }
}

/// PIC.3's pure core (`photo_asks`, X8): what a picture read asks of each source, by what the artist holds. Sigur Rós (`mb:sigur`,
/// `dc:361`): TheAudioDB and Commons by its MusicBrainz id, Discogs by its own id; Grouch (no id, its name its own): TheAudioDB and
/// Commons by its name, Discogs nothing; both Kelpes (no MusicBrainz id, a name they share): never by the name, so `ar-231` is asked
/// nothing and `ar-371` Discogs alone by its own `dc:371`; each Salamanda (a shared name, each its own MusicBrainz id) by its own id;
/// Alfa Mist (a catalogue MusicBrainz reference) by it. Never a name two artists here hold asked by. Red first: the stub asks nothing.
#[test]
fn a_photo_is_asked_by_what_the_artist_holds() {
    let of = |name: &str, mbid: Option<&str>, discogs: Option<&str>, namesake: bool| PhotoOf { name: name.into(), mbid: mbid.map(Into::into), discogs: discogs.map(Into::into), namesake };
    let asks = |t: Option<By>, c: Option<By>, d: Option<By>| PhotoAsks { theaudiodb: t, commons: c, discogs: d };
    let mb = |s: &str| Some(By::Mbid(s.into()));
    let dc = |s: &str| Some(By::Discogs(s.into()));
    let name = |s: &str| Some(By::Name(s.into()));
    let rows = [
        ("Sigur Rós", of("Sigur Rós", Some("sigur"), Some("361"), false), asks(mb("sigur"), mb("sigur"), dc("361"))),
        ("Grouch", of("Grouch", None, None, false), asks(name("Grouch"), name("Grouch"), None)),
        ("Kelpe, ar-231", of("Kelpe", None, None, true), asks(None, None, None)),
        ("Kelpe, ar-371", of("Kelpe", None, Some("371"), true), asks(None, None, dc("371"))),
        ("Salamanda (2)", of("Salamanda", Some("ced3"), None, true), asks(mb("ced3"), mb("ced3"), mb("ced3"))),
        ("Alfa Mist", of("Alfa Mist", Some("alfa"), None, false), asks(mb("alfa"), mb("alfa"), mb("alfa"))),
        ("no name, no id", of("  ", None, None, false), asks(None, None, None)),
    ];
    for (case, held, want) in rows {
        assert_eq!(photo_asks(&held), want, "{case}");
    }
}

/// MATCH.8 (f), T-DC3-35 (3a-4): after root joins `ar-262` "The Night Ferry Band" (`mb:262`, `dc:262`) into `ar-261` "Night Ferry Band"
/// (`mb:261`), `ar-261` holds all three, and a picture read asks by every id it holds: its own first (TheAudioDB and Commons by
/// `mb:261`, Discogs by `dc:262`, the one Discogs id it holds), then TheAudioDB and Commons by `mb:262` (Discogs not again through
/// its link: a Discogs id is held). An artist holding a second Discogs id is asked by it too. One holding nothing more asks as before.
/// Never a read keyed by one id passing over another id the artist holds. Red first: the stub asks by its own ids alone.
#[test]
fn every_id_an_artist_holds_is_asked_for_its_picture() {
    let joined = PhotoOf { name: "Night Ferry Band".into(), mbid: Some("261".into()), discogs: Some("262".into()), namesake: false };
    let mb = |s: &str| Some(By::Mbid(s.into()));
    let dc = |s: &str| Some(By::Discogs(s.into()));
    assert_eq!(
        photo_asks_all(&joined, &[By::Mbid("262".into())]),
        vec![PhotoAsks { theaudiodb: mb("261"), commons: mb("261"), discogs: dc("262") }, PhotoAsks { theaudiodb: mb("262"), commons: mb("262"), discogs: None }],
        "both MusicBrainz ids asked; the held Discogs id once"
    );
    let no_discogs = PhotoOf { discogs: None, ..joined.clone() };
    assert_eq!(
        photo_asks_all(&no_discogs, &[By::Mbid("262".into())]),
        vec![PhotoAsks { theaudiodb: mb("261"), commons: mb("261"), discogs: mb("261") }, PhotoAsks { theaudiodb: mb("262"), commons: mb("262"), discogs: mb("262") }],
        "no Discogs id held: each MusicBrainz id's link asked"
    );
    assert_eq!(
        photo_asks_all(&joined, &[By::Discogs("777".into()), By::Mbid("261".into()), By::Discogs("262".into())]),
        vec![PhotoAsks { theaudiodb: mb("261"), commons: mb("261"), discogs: dc("262") }, PhotoAsks { theaudiodb: None, commons: None, discogs: dc("777") }],
        "a second Discogs id asked by it; an id already asked not again"
    );
    assert_eq!(photo_asks_all(&joined, &[]), vec![photo_asks(&joined)], "nothing more held: as before");
    let kelpe = PhotoOf { name: "Kelpe".into(), mbid: None, discogs: None, namesake: true };
    assert_eq!(photo_asks_all(&kelpe, &[By::Name("Kelpe".into())]), vec![photo_asks(&kelpe)], "never by a name (X8)");
}

/// MATCH.8 (f), PIC.4 (3a-4): a source asked by two ids lands both answers together: one id's picture kept beside the other's, the
/// source still answering while either gives one (so the first shown stays shown); both none: the source answers none; a picture it
/// gave before keeps its first time. Red first: the stub lands the last answer alone, so an id answering none after one answering a
/// picture would take the source's picture away.
#[test]
fn a_sources_answers_for_every_id_land_together() {
    let first = vec![candidate("theaudiodb", "adb-261.jpg", 1000, true)];
    let both = landed_from(&first, "theaudiodb", &[("adb-262.jpg", None), ("adb-261.jpg", None)], 2000);
    assert_eq!(both, vec![candidate("theaudiodb", "adb-261.jpg", 1000, true), candidate("theaudiodb", "adb-262.jpg", 2000, true)], "both kept, the first's time its own");
    let one = landed_from(&first, "theaudiodb", &[("adb-261.jpg", None)], 3000);
    assert_eq!(one, first, "one id answering its picture, the other none: still answering");
    assert_eq!(picture_of("ar-261", None, &both).source.as_deref(), Some("theaudiodb"));
    assert_eq!(picture_of("ar-261", None, &both), picture_of("ar-261", None, &first), "the first shown stays shown (PIC.4)");
    let none = landed_from(&first, "theaudiodb", &[], 4000);
    assert_eq!(none, vec![candidate("theaudiodb", "adb-261.jpg", 1000, false)], "every id none: asked, none");
    assert_eq!(landed_from(&first, "commons", &[("wm-1.jpg", None)], 5000)[1], candidate("commons", "wm-1.jpg", 5000, true), "another source beside it");
}
