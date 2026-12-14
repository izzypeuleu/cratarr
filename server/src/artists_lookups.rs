//! 3a-4, the artist lookups (SCENARIOS-LOOKUPS LK.D3, LK.D4 rows 16-17, LK.D5, LK.D8's and LK.P1's server halves, LK.P2; SCENARIOS-DC3
//! ENT.14-ENT.16, MATCH.8 (f), T-DC3-35), through the whole router: every outside read about an artist is a job, begun at its open, by
//! a schedule, or by Discover's look; never on a GET (the owner's rule of 2026-11-21 04:43). The stand-ins answer as each test's world
//! says, held for the test's length. Each ask is made in a route's scope (`scoped`), so an ask inside a runner job's work (`job`) is
//! told from one made in a handler.

use cratarr_domain::ids::ArtistId;
use cratarr_domain::ids::AccountId;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use cratarr_store::app::reach::stand_ins::Asked;
use crate::artists_dc3a2::{artist_rows, by_id, holder, more, rev};
use crate::artists_dc3a3::covered;
use crate::artists_pic::{Pic, SIGUR, stand_in};
use crate::catalogue::records::Ref;
use crate::whole_router::Whole;

/// `path` asked by `by` with `body` (none: no body) in route scope `n`: its answer. Every ask its work makes, a job's it begins
/// included, is that scope's (`Asked::scope`), a job's marked so (`Asked::job`).
pub(crate) async fn scoped(w: &Whole, by: (&str, &str), method: Method, path: &str, body: Value, n: u64) -> (StatusCode, Value) {
    use crate::run::scope::{Scope, within};
    let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
    within(Scope::new(n), w.send(by, method, path, body)).await
}

/// The asks of scope `n`: (made in its handler, made in a job it began), each as "<source> <path>?<query>".
pub(crate) fn asks_of(asked: &[Asked], n: u64) -> (Vec<String>, Vec<String>) {
    let said = |a: &Asked| format!("{} {}?{}", a.source, a.path, a.query);
    let of: Vec<&Asked> = asked.iter().filter(|a| a.scope == Some(n)).collect();
    (of.iter().filter(|a| !a.job).map(|a| said(*a)).collect(), of.iter().filter(|a| a.job).map(|a| said(*a)).collect())
}

/// The artist reads' job of `artist` (kind and key), as the runner keeps it: none where none ran within its hour.
pub(crate) fn reads_job(artist: i64) -> Option<crate::runner::jobs::Task> {
    crate::runner::runner().follow(crate::app::core::artists::READS_KIND, &format!("ar-{artist}"), "")
}

/// Waits (bounded) until `artist`'s reads' job has ended.
pub(crate) async fn reads_ended(artist: i64) {
    for _ in 0..1500 {
        if reads_job(artist).is_some_and(|t| t.finished.is_some()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("ar-{artist}'s reads never ended: {:?}", reads_job(artist));
}

/// LK.D3 (rows 11, 12, 13): an artist's facts and photo are read at its open, by the builder, or by Discover's look, never on a GET.
/// `ar-361` Sigur Rós (`mb:sigur`, `dc:361`), nothing read; both Kelpes (no MusicBrainz id; the second made by `dc:371`); Home's
/// library artists, none read; Discover's "Low Tide Choir", no artist here, its facts not read. (a) alice, carol and root GET About by
/// id and by "Kelpe", Home's Artists to explore and Discover's artist: each answers what is stored (no biography, the stand-in; Home
/// none, as none is read) and asks nothing, root's neither, and no job begins. (b) alice opens `ar-361`: 200 at once, while
/// TheAudioDB is held, with the artist and its task, nothing asked in the handler; carol's open while it runs follows the same task
/// (one read of one artist at once); the job reads its facts by its held id (TheAudioDB by `mb:sigur`, never by the name; Commons
/// through Wikidata) and keeps them as candidates; the change log tells `ar-361`; carol's open after, within the month, begins
/// nothing and asks nothing. (c) Each Kelpe opened: neither is read by the name they share (X8). (d) Discover's look reads Low Tide
/// Choir's facts in its job (`get_or_read_named`, the look's own read): the GET then answers them, asking nothing. Never a source
/// asked by any of the three GETs; a read by a name two artists here share; Home's answer waiting on a source; two reads of one
/// artist at once. Red first: About and Home read an unread artist on the GET; the open reads only its name.
#[tokio::test]
async fn an_artists_facts_are_read_by_its_open_the_builder_or_the_look() {
    let w = Whole::open_own_with_data("lk-d3").await;
    // The PIC tests' world, an ask it has no answer for refused with a 404 (no turn counts it as a source out of reach).
    let world: crate::artists_pic::Shared = Default::default();
    let at = world.clone();
    let asks = cratarr_store::app::reach::stand_ins::StandIns::set(std::sync::Arc::new(move |q: &Asked| crate::artists_pic::answer(&at, q).or_else(|| Some((404, String::new()))))).await;
    let pic = Pic { world, asks };
    for name in ["alice", "carol"] {
        w.served.users.from_directory(name, false, None).unwrap();
    }
    let (root, alice, carol) = (w.session("me"), w.session("alice"), w.session("carol"));
    let (root, alice, carol) = (("cookie", root.as_str()), ("cookie", alice.as_str()), ("cookie", carol.as_str()));
    covered(&w, &["Sigur Ros/Agaetis", "Sigur Ros/Takk", "Alfa Mist/Antiphon", "Alfa Mist/Bring Backs", "Kelpe/Fourth Hit"]);
    more(
        &w,
        &[
            by_id("Sigur Ros/Agaetis", "Ágætis byrjun", "Sigur Rós", Some(SIGUR), 2),
            by_id("Sigur Ros/Takk", "Takk...", "Sigur Rós", Some(SIGUR), 2),
            by_id("Alfa Mist/Antiphon", "Antiphon", "Alfa Mist", None, 2),
            by_id("Alfa Mist/Bring Backs", "Bring Backs", "Alfa Mist", None, 2),
            by_id("Kelpe/Fourth Hit", "Fourth Hit", "Kelpe", None, 2),
        ]
        .concat(),
    );
    let cat = w.app.library.catalogue();
    let sigur = holder(&w, SIGUR);
    cat.set_reference(&format!("ar-{sigur}"), &Ref::new("discogs", "artist", "361"), "link").unwrap();
    let kelpe = cat.artist_of("Kelpe").unwrap().expect("Kelpe");
    let kelpe2 = cat.artist_by_reference(&Ref::new("discogs", "artist", "371"), "Kelpe", "search", false).unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    {
        let mut world = pic.world();
        world.audiodb.insert(format!("i={SIGUR}"), ("361".into(), Some("Sigur Rós, of Reykjavík.".into()), Some("sigur".into())));
        world.audiodb.insert("s=Sigur%20R%C3%B3s".into(), ("361".into(), Some("By its name.".into()), Some("sigur-by-name".into())));
        world.audiodb.insert("s=Kelpe".into(), ("900".into(), Some("Some Kelpe.".into()), Some("kelpe".into())));
        world.audiodb.insert("s=Low%20Tide%20Choir".into(), ("777".into(), Some("Low Tide Choir, of Hull.".into()), None));
        world.wikidata.insert(SIGUR.into(), "Q361".into());
        world.commons.insert("Q361".into(), "sigur-wm".into());
    }
    let mut n = 0u64;
    let mut next = || {
        n += 1;
        n
    };
    // (a) The three GETs, each account's: what is stored, nothing asked, no job begun.
    let gets = [
        format!("/api/artists/about?id=ar-{sigur}"),
        "/api/artists/about?name=Kelpe".to_string(),
        "/api/home/artists".to_string(),
        "/api/discover/artist?name=Low%20Tide%20Choir".to_string(),
    ];
    for (who, by) in [("alice", alice), ("carol", carol), ("root", root)] {
        for path in &gets {
            let s = next();
            let (status, v) = scoped(&w, by, Method::GET, path, Value::Null, s).await;
            assert_eq!(status, StatusCode::OK, "{who} {path}: {v}");
            let (inline, jobs) = asks_of(&pic.asks.asked(), s);
            assert!(inline.is_empty() && jobs.is_empty(), "(a) {who} {path} asks nothing, begins nothing: {inline:?} {jobs:?}");
            if path.starts_with("/api/home/") {
                assert_eq!(v["artists"], json!([]), "(a) {who}: Home shows only artists already read: {v}");
            } else {
                assert!(v["bio"].is_null(), "(a) {who} {path}: no biography stored: {v}");
                assert_eq!(v["photo"], false, "(a) {who} {path}: {v}");
            }
            if path.contains("about?id=") {
                assert_eq!(v["id"], format!("ar-{sigur}"), "(a) {who}: About by id answers the artist as stored: {v}");
                assert!(stand_in(&v["picture"]), "(a) {who}: the stand-in (PIC.1 (d)): {v}");
            }
        }
    }
    assert!(reads_job(sigur).is_none(), "(a) no read begun by a GET");
    // (b) alice's open answers at once, TheAudioDB held; carol's while it runs follows it.
    let at = rev(&w);
    let open = json!({ "artist": format!("ar-{sigur}") });
    pic.asks.hold("theaudiodb");
    let s = next();
    let (status, v) = tokio::time::timeout(Duration::from_secs(5), scoped(&w, alice, Method::POST, "/api/artists/open", open.clone(), s)).await.expect("(b) the open answers before TheAudioDB does");
    assert_eq!(status, StatusCode::OK, "(b) {v}");
    assert_eq!(v["artist"], format!("ar-{sigur}"), "(b) {v}");
    let task = v["task"]["id"].as_u64().unwrap_or_else(|| panic!("(b) the open answers its task: {v}"));
    let c = next();
    let (status, followed) = tokio::time::timeout(Duration::from_secs(5), scoped(&w, carol, Method::POST, "/api/artists/open", open.clone(), c)).await.expect("(b) carol's open answers at once");
    assert_eq!(status, StatusCode::OK, "(b) {followed}");
    assert_eq!(followed["task"]["id"].as_u64(), Some(task), "(b) carol's open follows the one read: {followed}");
    pic.asks.let_go();
    reads_ended(sigur).await;
    let asked = pic.asks.asked();
    let (inline, jobs) = asks_of(&asked, s);
    assert!(inline.is_empty(), "(b) nothing asked in the open's handler: {inline:?}");
    let audiodb: Vec<&String> = jobs.iter().filter(|a| a.starts_with("theaudiodb ") && a.contains(".php")).collect();
    assert_eq!(audiodb, vec![&format!("theaudiodb /api/v1/json/123/artist-mb.php?i={SIGUR}")], "(b) TheAudioDB once, by its held id, never by the name: {jobs:?}");
    assert!(jobs.iter().any(|a| a.starts_with("wikimedia ")), "(b) Commons through Wikidata: {jobs:?}");
    let (inline, jobs) = asks_of(&asked, c);
    assert!(inline.is_empty() && jobs.is_empty(), "(b) carol's open, following, asks nothing of its own: {inline:?} {jobs:?}");
    let store = w.app.artists.clone().expect("the artist store");
    let candidates = store.candidates(&format!("ar-{sigur}"));
    assert!(candidates.iter().any(|c| c.source == "theaudiodb") && candidates.iter().any(|c| c.source == "commons"), "(b) kept as candidates: {candidates:?}");
    let (status, v) = ask_plain(&w, alice, &format!("/api/artists/about?id=ar-{sigur}")).await;
    assert_eq!((status, v["bio"].as_str()), (StatusCode::OK, Some("Sigur Rós, of Reykjavík.")), "(b) About then answers what the job kept: {v}");
    let mut told = false;
    for _ in 0..500 {
        if artist_rows(&w, root, at).await.contains(&(format!("ar-{sigur}"), "changed".to_string())) {
            told = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(told, "(b) the change log tells ar-{sigur} (LVA.1)");
    let c = next();
    let (status, again) = scoped(&w, carol, Method::POST, "/api/artists/open", open, c).await;
    assert_eq!(status, StatusCode::OK, "(b) {again}");
    assert!(again["task"].is_null(), "(b) carol's open after, within the month, begins nothing: {again}");
    let (inline, jobs) = asks_of(&pic.asks.asked(), c);
    assert!(inline.is_empty() && jobs.is_empty(), "(b) and asks nothing: {inline:?} {jobs:?}");
    // (c) Neither Kelpe read by the name they share.
    for k in [kelpe, kelpe2] {
        let s = next();
        let (status, v) = scoped(&w, alice, Method::POST, "/api/artists/open", json!({ "artist": format!("ar-{k}") }), s).await;
        assert_eq!(status, StatusCode::OK, "(c) {v}");
        if !v["task"].is_null() {
            reads_ended(k).await;
        }
        let (inline, jobs) = asks_of(&pic.asks.asked(), s);
        assert!(inline.is_empty(), "(c) ar-{k}'s open asks nothing in its handler: {inline:?}");
        assert!(!jobs.iter().any(|a| a.contains("Kelpe")), "(c) ar-{k}: never a read by the name two artists here share (X8): {jobs:?}");
    }
    assert!(pic.searched().iter().all(|q| !q.contains("Kelpe")), "(c) {:?}", pic.searched());
    // (d) The look's read of a new artist's facts; the GET then answers them, asking nothing.
    cratarr_records::app::artists::get_or_read_named(&store, &w.served, "Low Tide Choir", crate::run::job::Job::for_tests(), cratarr_outside::app::outside::By::for_tests()).await;
    let s = next();
    let (status, v) = scoped(&w, carol, Method::GET, "/api/discover/artist?name=Low%20Tide%20Choir", Value::Null, s).await;
    assert_eq!((status, v["bio"].as_str()), (StatusCode::OK, Some("Low Tide Choir, of Hull.")), "(d) {v}");
    let (inline, jobs) = asks_of(&pic.asks.asked(), s);
    assert!(inline.is_empty() && jobs.is_empty(), "(d) {inline:?} {jobs:?}");
}

/// `path` asked by `by` outside any scope: its answer.
pub(crate) async fn ask_plain(w: &Whole, by: (&str, &str), path: &str) -> (StatusCode, Value) {
    w.send(by, Method::GET, path, Body::empty()).await
}

/// LK.P1's MusicBrainz ids: "Low Harbour" (the name's first sure match), "Pale Harbour" as Beyond listed it and as MusicBrainz's
/// first match for the name, "Glass Pier", "Low Tide Choir".
const LH1: &str = "1aa00000-0000-4000-8000-000000000391";
const PH2: &str = "1aa00000-0000-4000-8000-000000000394";
const PH_FIRST: &str = "1aa00000-0000-4000-8000-000000000395";
const GP: &str = "1aa00000-0000-4000-8000-000000000393";
const LTC: &str = "1aa00000-0000-4000-8000-000000000399";

/// The artist open's job (`artist:open`) of a MusicBrainz id, as the runner keeps it.
fn open_job(mbid: &str) -> Option<crate::runner::jobs::Task> {
    crate::runner::runner().follow(cratarr_records::app::beyond::OPEN_KIND, mbid, "")
}

async fn open_ended(mbid: &str) -> crate::runner::jobs::Task {
    for _ in 0..1500 {
        if let Some(t) = open_job(mbid).filter(|t| t.finished.is_some()) {
            return t;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{mbid}'s open never ended: {:?}", open_job(mbid));
}

/// The MusicBrainz ids an artist holds here.
fn mbids_of(w: &Whole, artist: i64) -> Vec<String> {
    w.app.library.catalogue().references_of(&format!("ar-{artist}")).unwrap().into_iter().filter(|(r, _)| r.source == "musicbrainz" && r.kind == "artist").map(|(r, _)| r.value).collect()
}

/// LK.P1 (P1), with 3a-3's open edge: an artist opened by Beyond's id answers at once; MusicBrainz's question is a job. `ar-391` "Low
/// Harbour" (the one of its name, no MusicBrainz id; Beyond lists it as `mb:lh1`, the name's first sure match), `ar-394` "Pale
/// Harbour" (listed as `mb:ph2`, not the name's first match), `ar-393` "Glass Pier" (listed as `mb:gp`), `ar-361` Sigur Rós holding
/// `mb:sigur`, "Low Tide Choir" (`mb:ltc`, no artist of its name); MusicBrainz's stand-in counting, held. (a) alice opens `mb:lh1`
/// while MusicBrainz is held: 200 at once, `ar-391` as it is and the task, no id given yet; bob's open follows the one job; the job
/// asks once and gives `mb:lh1` to `ar-391` (its result names it), and the served library answers `ar-391` with that id at once,
/// with no build between (the open edge: a lookup's MusicBrainz reference written outside a build or a join owes the served library
/// a refresh). (b) `mb:ph2`: 200 with `ar-394` and the task; the job makes an artist of their own holding it, its result names them;
/// `ar-394` gains no id. (c) `mb:sigur` and `mb:ltc`: 200 at once, the holder and a new artist holding the id, nothing asked, no
/// task. (d) MusicBrainz switched off, root opens `mb:gp`: 200 with `ar-393` and the task; the job asks nothing; `ar-393` as it is,
/// no id, no namesake made. Never the handler waiting on MusicBrainz; a question for a held or a new opening; two jobs for one id at
/// once; an artist made or given an id before the job decides. Red first: the open awaits MusicBrainz in its handler.
#[tokio::test]
async fn an_artist_open_asks_musicbrainz_in_a_job_not_its_handler() {
    use std::sync::Arc;
    let w = Whole::open_own_with_data("lk-p1").await;
    let asks = cratarr_store::app::reach::stand_ins::StandIns::set(Arc::new(|q: &Asked| match (q.source, q.path.as_str()) {
        ("musicbrainz", "/ws/2/artist") => {
            let asked = q.query.replace('+', " ");
            let first = [(LH1, "Low Harbour"), (PH_FIRST, "Pale Harbour"), (GP, "Glass Pier")].into_iter().find(|(_, name)| asked.contains(name));
            let artists = first.map_or_else(|| json!([]), |(id, name)| json!([{ "id": id, "name": name, "score": 100 }]));
            Some((200, json!({ "artists": artists }).to_string()))
        }
        _ => Some((404, String::new())),
    }))
    .await.with_musicbrainz_ws();
    for name in ["alice", "bob"] {
        w.served.users.from_directory(name, false, None).unwrap();
    }
    let (root, alice, bob) = (w.session("me"), w.session("alice"), w.session("bob"));
    let (root, alice, bob) = (("cookie", root.as_str()), ("cookie", alice.as_str()), ("cookie", bob.as_str()));
    more(
        &w,
        &[
            by_id("Low Harbour/Tide", "Tide", "Low Harbour", None, 2),
            by_id("Pale Harbour/Mist", "Mist", "Pale Harbour", None, 2),
            by_id("Glass Pier/Piers", "Piers", "Glass Pier", None, 2),
            by_id("Sigur Ros/Takk", "Takk...", "Sigur Rós", Some(SIGUR), 2),
        ]
        .concat(),
    );
    let cat = w.app.library.catalogue();
    let of = |name: &str| cat.artist_of(name).unwrap().unwrap_or_else(|| panic!("{name}"));
    let (low, pale, pier, sigur) = (of("Low Harbour"), of("Pale Harbour"), of("Glass Pier"), holder(&w, SIGUR));
    let now = cratarr_store::app::moment::now_secs();
    let listed = |mbid: &str, name: &str| cratarr_records::app::discover::FoundArtist { mbid: mbid.into(), name: name.into(), disambiguation: None, have: false };
    cratarr_records::app::beyond::keep_listed(&[listed(LH1, "Low Harbour"), listed(PH2, "Pale Harbour"), listed(GP, "Glass Pier"), listed(SIGUR, "Sigur Rós"), listed(LTC, "Low Tide Choir")], now);
    let artists = || cat.count_for_tests("SELECT count(*) FROM artists");
    let before = artists();
    let open = |mbid: &str, name: &str| json!({ "mbid": mbid, "name": name });
    // (a)
    asks.hold("musicbrainz");
    let (status, v) = tokio::time::timeout(Duration::from_secs(5), scoped(&w, alice, Method::POST, "/api/artists/open", open(LH1, "Low Harbour"), 1)).await.expect("(a) the open answers before MusicBrainz does");
    assert_eq!((status, v["artist"].clone()), (StatusCode::OK, json!(format!("ar-{low}"))), "(a) the name's one artist, as they are: {v}");
    let task = v["task"]["id"].as_u64().unwrap_or_else(|| panic!("(a) and the job's task: {v}"));
    assert!(mbids_of(&w, low).is_empty() && artists() == before, "(a) no id given, no artist made, before the job decides");
    let (status, followed) = tokio::time::timeout(Duration::from_secs(5), scoped(&w, bob, Method::POST, "/api/artists/open", open(LH1, "Low Harbour"), 2)).await.expect("(a) bob's open answers at once");
    assert_eq!((status, followed["task"]["id"].as_u64()), (StatusCode::OK, Some(task)), "(a) bob follows the one job: {followed}");
    asks.let_go();
    let ended = open_ended(LH1).await;
    assert_eq!(ended.result.as_ref().map(|r| r["artist"].clone()), Some(json!(format!("ar-{low}"))), "(a) its result names ar-{low}: {ended:?}");
    assert_eq!(mbids_of(&w, low), vec![LH1.to_string()], "(a) mb:lh1 given to ar-{low}");
    assert_eq!(asks.count("musicbrainz"), 1, "(a) asked once: {:?}", asks.asked());
    for s in [1, 2] {
        let (inline, _) = asks_of(&asks.asked(), s);
        assert!(inline.is_empty(), "(a) nothing asked in a handler: {inline:?}");
    }
    let served = w.served.library.artist(&format!("ar-{low}")).unwrap().expect("Low Harbour served");
    assert_eq!(served.music_brainz_id.as_deref(), Some(LH1), "(a) the served artist holds the id the job gave, with no build between");
    // (b)
    let (status, v) = scoped(&w, alice, Method::POST, "/api/artists/open", open(PH2, "Pale Harbour"), 3).await;
    assert_eq!((status, v["artist"].clone()), (StatusCode::OK, json!(format!("ar-{pale}"))), "(b) {v}");
    assert!(v["task"]["id"].is_u64(), "(b) the job's task: {v}");
    let ended = open_ended(PH2).await;
    let theirs = ended.result.as_ref().and_then(|r| r["artist"].as_str()).and_then(cratarr_library::ids::artist_number).unwrap_or_else(|| panic!("(b) its result names an artist: {ended:?}"));
    assert_ne!(theirs, pale, "(b) not the name's first match: an artist of their own");
    assert_eq!(mbids_of(&w, theirs), vec![PH2.to_string()], "(b) holding mb:ph2");
    assert!(mbids_of(&w, pale).is_empty(), "(b) ar-{pale} gains no id");
    // (c)
    let asked = asks.asked().len();
    let (status, v) = scoped(&w, alice, Method::POST, "/api/artists/open", open(SIGUR, "Sigur Rós"), 4).await;
    assert_eq!((status, v["artist"].clone(), v["task"].clone()), (StatusCode::OK, json!(format!("ar-{sigur}")), Value::Null), "(c) the holder, at once, no task: {v}");
    assert_eq!(v.get("task"), Some(&Value::Null), "(c) `task` written, null, as every open answers it (SCENARIOS-S3 T1): {v}");
    let (status, v) = scoped(&w, alice, Method::POST, "/api/artists/open", open(LTC, "Low Tide Choir"), 5).await;
    let made = v["artist"].as_str().and_then(cratarr_library::ids::artist_number).unwrap_or_else(|| panic!("(c) a new artist: {v}"));
    assert_eq!((status, v["task"].clone()), (StatusCode::OK, Value::Null), "(c) {v}");
    assert_eq!(mbids_of(&w, made), vec![LTC.to_string()], "(c) holding mb:ltc");
    assert_eq!(asks.asked().len(), asked, "(c) nothing asked for a held or a new opening");
    // (d)
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::MUSICBRAINZ, false);
    let count = artists();
    let (status, v) = scoped(&w, root, Method::POST, "/api/artists/open", open(GP, "Glass Pier"), 6).await;
    assert_eq!((status, v["artist"].clone()), (StatusCode::OK, json!(format!("ar-{pier}"))), "(d) {v}");
    assert!(v["task"]["id"].is_u64(), "(d) the job's task: {v}");
    let ended = open_ended(GP).await;
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::MUSICBRAINZ, was);
    assert_eq!(ended.result.as_ref().map(|r| r["artist"].clone()), Some(json!(format!("ar-{pier}"))), "(d) as they are: {ended:?}");
    assert!(mbids_of(&w, pier).is_empty() && artists() == count, "(d) no id given, no namesake made");
    assert_eq!(asks.asked().len(), asked, "(d) MusicBrainz switched off is asked nothing");
}

/// 3a-3's open edge (DC3a-3-REPORT, "Not checked further"): a lookup that writes a MusicBrainz artist reference outside a build or a
/// join (an open by Beyond's id giving the name's one artist its id, LK.P1) owes the served library a refresh, so the served `mbid`
/// follows at once, not at the next build. `ar-391` "Low Harbour", no id; root opens `mb:lh1`, MusicBrainz's first sure match for the
/// name. Then the catalogue's artist holds it and the served artist answers it, with no build between. Never a served `mbid` behind
/// what the catalogue holds. Red first: the reference is written, the fingerprint does not move, the served artist holds none.
#[tokio::test]
async fn an_id_an_open_gives_reaches_the_served_artist() {
    use std::sync::Arc;
    let w = Whole::open_own_with_data("lk-edge").await;
    let _asks = cratarr_store::app::reach::stand_ins::StandIns::set(Arc::new(|q: &Asked| {
        Some(if q.source == "musicbrainz" && q.path == "/ws/2/artist" { (200, json!({ "artists": [{ "id": LH1, "name": "Low Harbour", "score": 100 }] }).to_string()) } else { (404, String::new()) })
    }))
    .await.with_musicbrainz_ws();
    let root = w.session("me");
    more(&w, &by_id("Low Harbour/Tide", "Tide", "Low Harbour", None, 2));
    let low = w.app.library.catalogue().artist_of("Low Harbour").unwrap().expect("Low Harbour");
    let served = |w: &Whole| w.served.library.artist(&format!("ar-{low}")).unwrap().expect("Low Harbour served").music_brainz_id;
    assert_eq!(served(&w), None, "no id served before");
    let (status, v) = w.send(("cookie", root.as_str()), Method::POST, "/api/artists/open", Body::from(json!({ "mbid": LH1, "name": "Low Harbour" }).to_string())).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    crate::artists_dc3a2::until("the id given", || mbids_of(&w, low) == vec![LH1.to_string()]).await;
    crate::artists_dc3a2::until("its job's end", || open_job(LH1).is_none_or(|t| t.finished.is_some())).await;
    assert_eq!(served(&w).as_deref(), Some(LH1), "the served artist holds the id the open gave, with no build between");
}

/// The task `id` as `account` sees it (its own, or one it follows), once ended.
async fn ended_for(account: &str, id: u64) -> crate::runner::jobs::Task {
    for _ in 0..1500 {
        if let Some(t) = crate::runner::runner().of(account).into_iter().find(|t| t.id == id && t.finished.is_some()) {
            return t;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("task {id} never ended for {account}");
}

/// LK.D8 (rows 19, 20), the server's half: a typed search is a POST and a job; its GETs read the answer kept. alice, carol, the reading
/// key; MusicBrainz and Discogs answering "warp" and "warp films", held; Discogs' key set. (a) alice POSTs "warp": 202 at once with
/// its task, nothing asked in the handler; (b) carol POSTs "WARP " while it runs: 202, the same task (one key a folded query); (c)
/// alice POSTs "warp films" meanwhile: its own job, never refused for the other; the jobs ask each source once for their query, and
/// end with their rows by source; (d) the reading key's POST is refused and asks nothing; (e) "warp" POSTed again within its 600 s:
/// 200 with the answer kept, nothing asked; (g) `GET /api/search/beyond?q=warp` answers the kept answer, asking nothing, and a query
/// never asked answers 404; "Find more music" (`sources: ["musicbrainz"]`) is its own key, and its GET (`/api/musicbrainz/search`)
/// reads what that job kept. Never a source asked under a GET or in a POST's handler; a POST waiting on a source; one query asked
/// twice within its 600 s; a query refused because another runs; a reading key starting a search. Red first: no POST, and the GETs
/// ask MusicBrainz and Discogs.
#[tokio::test]
async fn a_typed_search_is_a_post_and_a_job() {
    use std::sync::Arc;
    let w = Whole::open_own_with_data("lk-d8").await;
    let asks = cratarr_store::app::reach::stand_ins::StandIns::set(Arc::new(|q: &Asked| {
        let words = q.query.replace('+', " ").replace("%20", " ").to_lowercase();
        let title = if words.contains("films") { "Warp Films Reel" } else { "Warp Tunes" };
        match (q.source, q.path.as_str()) {
            ("musicbrainz", "/ws/2/release-group") => {
                let g = json!({ "id": "1cc00000-0000-4000-8000-000000000001", "title": title, "score": 100, "primary-type": "Album", "first-release-date": "2001", "artist-credit": [{ "name": "Warp Band" }] });
                Some((200, json!({ "release-groups": [g] }).to_string()))
            }
            ("musicbrainz", "/ws/2/artist") => Some((200, json!({ "artists": [{ "id": "1cc00000-0000-4000-8000-000000000002", "name": "Warp Band", "score": 100 }] }).to_string())),
            ("discogs", "/database/search") => Some((200, json!({ "results": [{ "id": 4242, "title": format!("Warp Band - {title}"), "year": "2001" }], "pagination": { "pages": 1 } }).to_string())),
            _ => Some((404, String::new())),
        }
    }))
    .await.with_musicbrainz_ws();
    w.served.userdata.set_import_choice(cratarr_records::app::discogs::KEY, "a-key").unwrap();
    w.served.userdata.set_import_choice(cratarr_records::app::discogs::SECRET, "a-secret").unwrap();
    for name in ["alice", "carol"] {
        w.served.users.from_directory(name, false, None).unwrap();
    }
    let (alice, carol, key) = (w.session("alice"), w.session("carol"), w.key("me", "read"));
    let (alice, carol, key) = (("cookie", alice.as_str()), ("cookie", carol.as_str()), ("authorization", key.as_str()));
    let search = |q: &str| json!({ "q": q, "limit": 20, "offset": 0 });
    // (a), (b), (c)
    asks.hold("musicbrainz");
    asks.hold("discogs");
    let (status, v) = tokio::time::timeout(Duration::from_secs(5), scoped(&w, alice, Method::POST, "/api/search/beyond", search("warp"), 1)).await.expect("(a) the POST answers at once");
    assert_eq!(status, StatusCode::ACCEPTED, "(a) {v}");
    let warp = v["task"]["id"].as_u64().unwrap_or_else(|| panic!("(a) its task: {v}"));
    let (status, v) = tokio::time::timeout(Duration::from_secs(5), scoped(&w, carol, Method::POST, "/api/search/beyond", search("WARP "), 2)).await.expect("(b) at once");
    assert_eq!((status, v["task"]["id"].as_u64()), (StatusCode::ACCEPTED, Some(warp)), "(b) carol's \"WARP \" is alice's job: {v}");
    let (status, v) = tokio::time::timeout(Duration::from_secs(5), scoped(&w, alice, Method::POST, "/api/search/beyond", search("warp films"), 3)).await.expect("(c) at once");
    assert_eq!(status, StatusCode::ACCEPTED, "(c) never refused for the other: {v}");
    let films = v["task"]["id"].as_u64().unwrap_or_else(|| panic!("(c) its task: {v}"));
    assert_ne!(films, warp, "(c) two queries, two jobs");
    asks.let_go();
    let ended = ended_for("alice", warp).await;
    let result = ended.result.clone().unwrap_or_default();
    assert_eq!(result["albums"].as_array().map(Vec::len), Some(2), "(a) MusicBrainz's row and Discogs': {result}");
    assert!(result.to_string().contains("Warp Tunes") && !result.to_string().contains("Films"), "(c) never an older or another query's rows: {result}");
    ended_for("alice", films).await;
    for s in [1, 2, 3] {
        let (inline, _) = asks_of(&asks.asked(), s);
        assert!(inline.is_empty(), "nothing asked in a POST's handler: {inline:?}");
    }
    let of = |source: &str, films: bool| asks.asked().iter().filter(|a| a.source == source && a.query.to_lowercase().contains("films") == films).count();
    assert_eq!((of("musicbrainz", false), of("discogs", false)), (2, 1), "(a) each source asked once for \"warp\" (MusicBrainz's albums and artists): {:?}", asks.asked());
    let asked = asks.asked().len();
    // (d)
    let (status, v) = scoped(&w, key, Method::POST, "/api/search/beyond", search("warp"), 4).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "(d) a reading key starts no search: {v}");
    // (e)
    let (status, v) = scoped(&w, alice, Method::POST, "/api/search/beyond", search("warp"), 5).await;
    assert_eq!((status, v["albums"].as_array().map(Vec::len)), (StatusCode::OK, Some(2)), "(e) within its 600 s, the answer kept: {v}");
    assert!(v["task"].is_null(), "(e) no job: {v}");
    // (g)
    let (status, v) = scoped(&w, carol, Method::GET, "/api/search/beyond?q=warp&limit=20&offset=0", Value::Null, 6).await;
    assert_eq!((status, v["albums"].as_array().map(Vec::len)), (StatusCode::OK, Some(2)), "(g) the GET answers the kept answer: {v}");
    let (status, v) = scoped(&w, carol, Method::GET, "/api/search/beyond?q=never%20asked", Value::Null, 7).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "(g) a query no job answered: {v}");
    let (status, v) = scoped(&w, carol, Method::GET, "/api/musicbrainz/search?q=warp", Value::Null, 8).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "(g) Find more music is its own key: {v}");
    assert_eq!(asks.asked().len(), asked, "(d), (e), (g) nothing asked");
    let (status, v) = scoped(&w, carol, Method::POST, "/api/search/beyond", json!({ "q": "warp", "limit": 20, "offset": 0, "sources": ["musicbrainz"] }), 9).await;
    assert_eq!(status, StatusCode::ACCEPTED, "Find more music's POST: its own job: {v}");
    ended_for("carol", v["task"]["id"].as_u64().unwrap_or_else(|| panic!("its task: {v}"))).await;
    let (status, v) = scoped(&w, carol, Method::GET, "/api/musicbrainz/search?q=warp", Value::Null, 10).await;
    assert_eq!((status, v["albums"].as_array().map(Vec::len)), (StatusCode::OK, Some(1)), "its GET reads what its job kept, MusicBrainz's alone: {v}");
    let (inline, jobs) = asks_of(&asks.asked(), 10);
    assert!(inline.is_empty() && jobs.is_empty(), "(g) {inline:?} {jobs:?}");
}

/// ENT.14 (its GET half and the trigger; (e), the list rows' own store, run 3a-5) with LK.D4 rows 16 and 17: an artist page's list read
/// is its open's job, never its GET's, and keeps facts, not records or references. `ar-361` Sigur Rós (`mb:sigur`), its lists due: MusicBrainz's
/// lists "Valtari"; the stand-ins counting; alice, root. (a) alice and root GET its "Not in your library" by id and by its name before
/// anyone opens it: the rows stored (none), its lists said not read yet (F1's words: `unread`), nothing asked, no list read begun,
/// nothing stored (no record, reference or credit); a name no artist here has answers 404 `{ known: false }`, asking nothing. (b)
/// alice opens it: the open's job reads its lists (MusicBrainz by its id, in the job) and keeps their rows as the artist's list rows
/// (as a label's `label_rows` are): no record, no credit, no reference; the change log tells the artist; the GET then answers its
/// rows, asking nothing: "Valtari" a list row with no `al-` id, in the one record list's shape (place `artist_records`, kind `record`,
/// rows `credit`/`type`), as Insights' Missing albums lists it too; root's open while they are fresh begins nothing. Never a source
/// asked, or a list read begun, by a GET, any account's; a `listing` record, a credit or a `references` row made by a GET or by the
/// list read the artist's open begins. Red first: the GET reads the lists; (3a-5) the open's read makes a `listing` record.
#[tokio::test]
async fn an_artist_list_get_keeps_facts_not_records_or_references() {
    use std::sync::Arc;
    let w = Whole::open_own_with_data("ent-14").await;
    let asks = cratarr_store::app::reach::stand_ins::StandIns::set(Arc::new(|q: &Asked| match (q.source, q.path.as_str()) {
        ("musicbrainz", "/ws/2/release-group") if q.query.contains(SIGUR) => {
            let g = json!({ "id": "1dd00000-0000-4000-8000-000000000001", "title": "Valtari", "primary-type": "Album", "secondary-types": [], "first-release-date": "2012-05-28" });
            Some((200, json!({ "release-groups": [g], "release-group-count": 1, "release-group-offset": 0 }).to_string()))
        }
        ("musicbrainz", p) if p.starts_with("/ws/2/artist/") => Some((200, json!({ "id": SIGUR, "name": "Sigur Rós", "relations": [] }).to_string())),
        _ => Some((404, String::new())),
    }))
    .await.with_musicbrainz_ws();
    w.served.users.from_directory("alice", false, None).unwrap();
    let (root, alice) = (w.session("me"), w.session("alice"));
    let (root, alice) = (("cookie", root.as_str()), ("cookie", alice.as_str()));
    more(&w, &[by_id("Sigur Ros/Agaetis", "Ágætis byrjun", "Sigur Rós", Some(SIGUR), 2), by_id("Sigur Ros/Takk", "Takk...", "Sigur Rós", Some(SIGUR), 2)].concat());
    let sigur = holder(&w, SIGUR);
    let cat = w.app.library.catalogue();
    let counts = || (cat.count_for_tests("SELECT count(*) FROM records"), cat.count_for_tests("SELECT count(*) FROM \"references\""), cat.count_for_tests("SELECT count(*) FROM record_artists"));
    let before = counts();
    // (a)
    let by_id_path = format!("/api/artists/missing?id=ar-{sigur}");
    let mut s = 30;
    for (who, by) in [("alice", alice), ("root", root)] {
        for path in [by_id_path.as_str(), "/api/artists/missing?name=Sigur%20R%C3%B3s"] {
            s += 1;
            let (status, v) = scoped(&w, by, Method::GET, path, Value::Null, s).await;
            assert_eq!((status, v["albums"].clone()), (StatusCode::OK, json!([])), "(a) {who} {path}: the rows stored, none: {v}");
            assert_eq!(v["looking"], false, "(a) {who} {path}: no read begun: {v}");
            let unread = v["no_list"].as_array().into_iter().flatten().any(|n| n["source"] == "musicbrainz" && n["said"] == "unread");
            assert!(unread, "(a) {who} {path}: its lists said not read yet: {v}");
            let (inline, jobs) = asks_of(&asks.asked(), s);
            assert!(inline.is_empty() && jobs.is_empty(), "(a) {who} {path} asks nothing: {inline:?} {jobs:?}");
        }
        s += 1;
        let (status, v) = scoped(&w, by, Method::GET, "/api/artists/missing?name=Low%20Tide%20Choir", Value::Null, s).await;
        assert_eq!((status, v["known"].clone()), (StatusCode::NOT_FOUND, json!(false)), "(a) {who}: a name no artist here has: {v}");
        assert!(asks_of(&asks.asked(), s).0.is_empty(), "(a) {who}: by a name, nothing asked");
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(counts(), before, "(a) nothing stored by a GET: no record, reference or credit");
    assert!(asks.asked().is_empty(), "(a) no source asked by any GET: {:?}", asks.asked());
    assert!(reads_job(sigur).is_none(), "(a) no read begun by a GET");
    // (b)
    let at = rev(&w);
    let (status, v) = scoped(&w, alice, Method::POST, "/api/artists/open", json!({ "artist": format!("ar-{sigur}") }), 40).await;
    assert_eq!(status, StatusCode::OK, "(b) {v}");
    assert!(v["task"]["id"].is_u64(), "(b) its read begun: {v}");
    reads_ended(sigur).await;
    // ENT.14's Never (3a-5): the read the artist's open began kept facts, not records or references.
    assert_eq!(counts(), before, "(b) the open's read: no `listing` record, credit or `references` row");
    assert_eq!(cat.count_for_tests(&format!("SELECT count(*) FROM artist_rows WHERE artist = {sigur}")), 1, "(b) its rows the artist's list rows");
    let (inline, jobs) = asks_of(&asks.asked(), 40);
    assert!(inline.is_empty(), "(b) nothing asked in the open's handler: {inline:?}");
    assert!(jobs.iter().any(|a| a.starts_with("musicbrainz /ws/2/release-group?") && a.contains(SIGUR)), "(b) its MusicBrainz list read by its id, in the job: {jobs:?}");
    let (status, v) = scoped(&w, root, Method::GET, &by_id_path, Value::Null, 41).await;
    let titles: Vec<&str> = v["albums"].as_array().into_iter().flatten().filter_map(|a| a["title"].as_str()).collect();
    assert_eq!((status, titles), (StatusCode::OK, vec!["Valtari"]), "(b) the GET then answers its rows: {v}");
    assert_eq!((v["place"].clone(), v["kind"].clone()), (json!("artist_records"), json!("record")), "(b) the one record list's place: {v}");
    let row = &v["albums"][0];
    assert!(row["id"].is_null(), "(b) a list row, no `al-` id: {row}");
    assert_eq!((row["credit"].clone(), row["type"].clone(), row["release_group"].clone()), (json!("Sigur Rós"), json!("album"), json!("1dd00000-0000-4000-8000-000000000001")), "(b) the row's shape: {row}");
    let (status, v) = scoped(&w, root, Method::GET, "/api/discover/missing", Value::Null, 43).await;
    let missing: Vec<(Value, Value)> = v["albums"].as_array().into_iter().flatten().map(|a| (a["title"].clone(), a["id"].clone())).collect();
    assert_eq!((status, missing), (StatusCode::OK, vec![(json!("Valtari"), Value::Null)]), "(b) Insights' Missing albums lists the row: {v}");
    let (inline, jobs) = asks_of(&asks.asked(), 41);
    assert!(inline.is_empty() && jobs.is_empty(), "(b) the GET asks nothing: {inline:?} {jobs:?}");
    let mut told = false;
    for _ in 0..500 {
        if artist_rows(&w, root, at).await.contains(&(format!("ar-{sigur}"), "changed".to_string())) {
            told = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(told, "(b) the change log tells ar-{sigur} (LVA.1)");
    let asked = asks.asked().len();
    let (status, v) = scoped(&w, root, Method::POST, "/api/artists/open", json!({ "artist": format!("ar-{sigur}") }), 42).await;
    assert_eq!((status, v["task"].clone()), (StatusCode::OK, Value::Null), "(b) root's open while they are fresh begins nothing: {v}");
    assert_eq!(asks.asked().len(), asked, "(b) and asks nothing");
}

/// MATCH.8's two artists' MusicBrainz ids.
const NF1: &str = "1ee00000-0000-4000-8000-000000000261";
const NF2: &str = "1ee00000-0000-4000-8000-000000000262";

/// MATCH.8 (f), T-DC3-35: after a join each read keyed by one id reads every id held. `ar-261` "Night Ferry Band" (`mb:261`) and `ar-262`
/// "The Night Ferry Band" (`mb:262`, `dc:262`), each with records; TheAudioDB has a photo by each MusicBrainz id; MusicBrainz lists
/// "Wake" and "Tides" for `mb:261`, "Shore" and "Tides" (the same release group) for `mb:262`. Root joins `ar-262` into `ar-261`; its
/// picture and its MusicBrainz list are read as every path reads them (its open's job, the builder, the monthly re-read). Then
/// TheAudioDB is asked by both ids and both photos are kept as candidates, the first shown staying shown (PIC.4); both discographies
/// are read, their rows one list, "Tides" once. Never a read keyed by one id passing over another id the artist holds. Red first: the
/// reads ask by the first id alone.
#[tokio::test]
async fn every_id_a_joined_artist_holds_is_read() {
    use std::sync::Arc;
    let w = Whole::open_own_with_data("match-8f").await;
    let asks = cratarr_store::app::reach::stand_ins::StandIns::set(Arc::new(|q: &Asked| {
        let group = |id: &str, title: &str| json!({ "id": id, "title": title, "primary-type": "Album", "secondary-types": [], "first-release-date": "2015-01-01" });
        match (q.source, q.path.as_str()) {
            ("theaudiodb", p) if p.ends_with("/artist-mb.php") => {
                let photo = [(NF1, "nf1"), (NF2, "nf2")].into_iter().find(|(id, _)| q.query.contains(id)).map(|(_, p)| p);
                let found = photo.map(|p| json!([{ "idArtist": p, "strBiography": format!("By {p}."), "strArtistThumb": format!("https://www.theaudiodb.com/images/media/artist/thumb/{p}.jpg") }]));
                Some((200, json!({ "artists": found }).to_string()))
            }
            ("theaudiodb", p) if p.starts_with("/images/media/artist/thumb/") => {
                Some((200, format!("image/jpeg\nbytes:{}", p.trim_start_matches("/images/media/artist/thumb/").split(".jpg").next().unwrap_or_default())))
            }
            ("musicbrainz", "/ws/2/release-group") => {
                let groups = if q.query.contains(NF1) {
                    json!([group("1ee00000-0000-4000-8000-0000000000a1", "Wake"), group("1ee00000-0000-4000-8000-0000000000a3", "Tides")])
                } else if q.query.contains(NF2) {
                    json!([group("1ee00000-0000-4000-8000-0000000000a2", "Shore"), group("1ee00000-0000-4000-8000-0000000000a3", "Tides")])
                } else {
                    json!([])
                };
                let n = groups.as_array().map_or(0, Vec::len);
                Some((200, json!({ "release-groups": groups, "release-group-count": n, "release-group-offset": 0 }).to_string()))
            }
            ("musicbrainz", p) if p.starts_with("/ws/2/artist/") => Some((200, json!({ "id": p.trim_start_matches("/ws/2/artist/"), "relations": [] }).to_string())),
            _ => Some((404, String::new())),
        }
    }))
    .await.with_musicbrainz_ws();
    w.served.users.from_directory("alice", false, None).unwrap();
    let (root, alice) = (w.session("me"), w.session("alice"));
    let (root, alice) = (("cookie", root.as_str()), ("cookie", alice.as_str()));
    more(&w, &[by_id("Night Ferry Band/Wake", "Wake Live", "Night Ferry Band", Some(NF1), 2), by_id("The Night Ferry Band/Shore", "Shore Live", "The Night Ferry Band", Some(NF2), 2)].concat());
    let (a, b) = (holder(&w, NF1), holder(&w, NF2));
    let cat = w.app.library.catalogue();
    cat.set_reference(&format!("ar-{b}"), &Ref::new("discogs", "artist", "262"), "link").unwrap();
    let (status, v) = crate::artists_dc3a2::ask(&w, root, Method::POST, &format!("/api/artists/ar-{b}/join"), json!({ "into": format!("ar-{a}") })).await;
    assert_eq!(status, StatusCode::OK, "the join: {v}");
    // Its picture's read and its lists' read, as its open's job, the builder and the monthly re-read all read it.
    let store = w.app.artists.clone().expect("the artist store");
    cratarr_records::app::artists::read_artist(&store, &w.served, ArtistId::from_raw(a), cratarr_store::app::moment::now_secs(), crate::run::job::Job::for_tests()).await.unwrap();
    let asked = |source: &str, path: &str, id: &str| asks.asked().iter().filter(|q| q.source == source && q.path.starts_with(path) && q.query.contains(id)).count();
    for id in [NF1, NF2] {
        assert_eq!(asked("theaudiodb", "/api/v1/json/123/artist-mb.php", id), 1, "photo candidates from both: TheAudioDB by {id}: {:?}", asks.asked());
    }
    let files: Vec<String> = store.candidates(&format!("ar-{a}")).into_iter().filter(|c| c.source == "theaudiodb").map(|c| c.file).collect();
    assert_eq!(files.len(), 2, "both ids' photos kept as candidates: {files:?}");
    let shown = crate::artists_pic::picture(&w, alice, a).await;
    let (_, _, bytes) = crate::artists_pic::fetched(&w, alice, shown["url"].as_str().unwrap_or_default()).await;
    assert_eq!(bytes, "bytes:nf1", "the first to answer stays shown (PIC.4): {shown}");
    // Its MusicBrainz list, by both ids (the open's job and the monthly re-read, RT01c, read it so).
    let (name, refs) = cat.artist_known(ArtistId::from_raw(a)).unwrap().expect("ar-261 known");
    let source = cratarr_records::app::discover::reread_sources(&cratarr_records::app::discogs::Discogs::of(&w.served)).into_iter().find(|s| s.source() == "musicbrainz").expect("MusicBrainz's list");
    cratarr_records::app::discover::reread_one(&cat, Some(&w.served), &cratarr_records::app::discover::ArtistAsked::of(a, name, refs), source.as_ref(), cratarr_outside::app::outside::By::for_tests()).await.unwrap();
    for id in [NF1, NF2] {
        assert_eq!(asked("musicbrainz", "/ws/2/release-group", id), 1, "both discographies: MusicBrainz's list of {id}: {:?}", asks.asked());
    }
    let (status, v) = scoped(&w, root, Method::GET, &format!("/api/artists/missing?id=ar-{a}"), Value::Null, 51).await;
    let mut titles: Vec<&str> = v["albums"].as_array().into_iter().flatten().filter_map(|x| x["title"].as_str()).collect();
    titles.sort();
    assert_eq!((status, titles), (StatusCode::OK, vec!["Shore", "Tides", "Wake"]), "one list, none twice: {v}");
    let _ = alice;
}

/// The account's jobs of `kind`, running or ended within the hour (its last of a kind kept).
fn jobs_of(account: &str, kind: &str) -> usize {
    crate::runner::runner().of(account).iter().filter(|t| t.kind == kind).count()
}

/// The account's last job of `kind`: its task's id.
fn last_of(account: &str, kind: &str) -> Option<u64> {
    crate::runner::runner().of(account).iter().filter(|t| t.kind == kind).map(|t| t.id).max()
}

/// LK.D5 (rows 14, 21, 22): Discover's look and Around begin at Discover's open, a new artist's albums at a tap; never on a GET.
/// alice, her look 25 hours old, playing Glass Harbour, no Around group made; bob, his look 2 hours old; a New to you card "Low Tide
/// Choir" (`mb:ltc`) with no albums kept; the stand-ins counting. (a) alice GETs Discover, Around and the card's albums: what is
/// kept (her cards from 25 hours ago; no group, `making` false; no albums), nothing asked, no job begun. (b) alice's Discover sends
/// its open: 200 at once, one `discover` job of hers and one Around job begun. (c) bob's open begins no look: his is 2 hours old. (d)
/// alice taps the card's albums (`POST`): 200, none yet, and the task; bob's tap while it runs follows the one job; MusicBrainz asked
/// by `mb:ltc` once, never by the name; then each GET answers the count kept. (e) Around's Refresh makes its group as a runner job.
/// Never a look, an Around make, a look ahead or an artist's albums read begun by a GET; a look begun within its day but by Look
/// again; two albums reads of one artist at once; a search by a name. Red first: the GET of Discover begins alice's look.
#[tokio::test]
async fn discover_begins_its_jobs_at_its_open_not_its_get() {
    use std::sync::Arc;
    let w = Whole::open_own_with_data("lk-d5").await;
    let asks = cratarr_store::app::reach::stand_ins::StandIns::set(Arc::new(|q: &Asked| match (q.source, q.path.as_str()) {
        ("musicbrainz", "/ws/2/release-group") if q.query.contains(LTC) => {
            let groups = json!([{ "id": "1bb00000-0000-4000-8000-000000000001", "title": "Undertow", "primary-type": "Album", "secondary-types": [], "first-release-date": "2019-03-01" }]);
            Some((200, json!({ "release-groups": groups, "release-group-count": 1, "release-group-offset": 0 }).to_string()))
        }
        _ => Some((404, String::new())),
    }))
    .await.with_musicbrainz_ws();
    for name in ["alice", "bob"] {
        w.served.users.from_directory(name, false, None).unwrap();
    }
    let (alice, bob) = (w.session("alice"), w.session("bob"));
    let (alice, bob) = (("cookie", alice.as_str()), ("cookie", bob.as_str()));
    // Around's seeds are the account's artists played that hold a MusicBrainz id.
    const GH: &str = "1ff00000-0000-4000-8000-000000000001";
    more(&w, &[by_id("Glass Harbour/Night Ferry", "Night Ferry", "Glass Harbour", Some(GH), 2), by_id("Glass Harbour/Signal", "Signal", "Glass Harbour", Some(GH), 2)].concat());
    let harbour = holder(&w, GH);
    let now = cratarr_store::app::moment::now_secs();
    let played = cratarr_store::userdata::Annotation { play_count: 5, play_date: Some(now), own_count: 5, own_date: Some(now), ..Default::default() };
    w.served.userdata.set_annotation(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist, &format!("ar-{harbour}"), None, &played).unwrap();
    let card = json!({ "key": "rg:undertow", "album": "Undertow", "artist": "Low Tide Choir", "artist_key": "low tide choir", "artist_mbid": LTC, "links": [], "why": [], "new_artist": true });
    for (who, ago) in [("alice", 25 * 3600), ("bob", 2 * 3600)] {
        let found = json!({ "at": now - ago, "albums": [card], "notes": [] });
        w.served.userdata.set_discover_found(&AccountId::from_raw(who) /* I2: server next */, now - ago, &found.to_string()).unwrap();
    }
    // (a)
    let albums_of = format!("/api/discover/artist/albums?name=Low%20Tide%20Choir&mbid={LTC}");
    let gets = ["/api/discover", "/api/discover/around", albums_of.as_str()];
    for (i, path) in gets.iter().enumerate() {
        let s = 10 + i as u64;
        let (status, v) = scoped(&w, alice, Method::GET, path, Value::Null, s).await;
        assert_eq!(status, StatusCode::OK, "(a) {path}: {v}");
        let (inline, jobs) = asks_of(&asks.asked(), s);
        assert!(inline.is_empty() && jobs.is_empty(), "(a) {path} asks nothing: {inline:?} {jobs:?}");
        match i {
            0 => assert_eq!(v["found"]["at"], json!(now - 25 * 3600), "(a) her cards from 25 hours ago: {v}"),
            1 => assert_eq!((v["seeds"].clone(), v["making"].clone()), (json!([]), json!(false)), "(a) no group, not making: {v}"),
            _ => assert!(v["albums"].is_null(), "(a) no albums read yet: {v}"),
        }
    }
    assert_eq!((jobs_of("alice", cratarr_records::app::discover::KIND), jobs_of("alice", cratarr_playing::app::around::KIND)), (0, 0), "(a) no job begun by a GET");
    // (b)
    let (status, v) = tokio::time::timeout(Duration::from_secs(5), scoped(&w, alice, Method::POST, "/api/discover/open", json!({}), 20)).await.expect("(b) the open answers at once");
    assert_eq!(status, StatusCode::OK, "(b) {v}");
    let (inline, _) = asks_of(&asks.asked(), 20);
    assert!(inline.is_empty(), "(b) nothing asked in the open's handler: {inline:?}");
    assert_eq!(jobs_of("alice", cratarr_records::app::discover::KIND), 1, "(b) one look of hers begun");
    assert_eq!(jobs_of("alice", cratarr_playing::app::around::KIND), 1, "(b) and one Around job");
    // (c)
    let (status, v) = scoped(&w, bob, Method::POST, "/api/discover/open", json!({}), 21).await;
    assert_eq!(status, StatusCode::OK, "(c) {v}");
    assert_eq!(jobs_of("bob", cratarr_records::app::discover::KIND), 0, "(c) bob's look is 2 hours old: none begun");
    // (d)
    asks.hold("musicbrainz");
    let tap = json!({ "mbid": LTC, "name": "Low Tide Choir" });
    let (status, v) = tokio::time::timeout(Duration::from_secs(5), scoped(&w, alice, Method::POST, "/api/discover/artist/albums", tap.clone(), 22)).await.expect("(d) the tap answers at once");
    assert_eq!(status, StatusCode::OK, "(d) {v}");
    assert!(v["albums"].is_null(), "(d) none yet: {v}");
    let task = v["task"]["id"].as_u64().unwrap_or_else(|| panic!("(d) the job's task: {v}"));
    let (status, followed) = scoped(&w, bob, Method::POST, "/api/discover/artist/albums", tap, 23).await;
    assert_eq!((status, followed["task"]["id"].as_u64()), (StatusCode::OK, Some(task)), "(d) bob follows the one job: {followed}");
    asks.let_go();
    crate::artists_dc3a2::until("the albums job's end", || crate::runner::runner().follow(cratarr_records::app::discover::ALBUMS_KIND, LTC, "").is_some_and(|t| t.finished.is_some())).await;
    let by_ltc: Vec<Asked> = asks.asked().into_iter().filter(|a| a.source == "musicbrainz" && a.scope.is_some_and(|s| s == 22 || s == 23)).collect();
    assert_eq!(by_ltc.len(), 1, "(d) MusicBrainz asked once: {by_ltc:?}");
    assert!(by_ltc[0].query.contains(LTC) && !by_ltc[0].query.contains("Low"), "(d) by its id, never its name: {by_ltc:?}");
    assert!(by_ltc.iter().all(|a| a.job), "(d) in the job");
    for by in [alice, bob] {
        let (status, v) = ask_plain(&w, by, gets[2]).await;
        assert_eq!((status, v["albums"].as_u64()), (StatusCode::OK, Some(1)), "(d) the count kept: {v}");
    }
    // (e)
    crate::artists_dc3a2::until("Around's first make", || crate::runner::runner().of("alice").iter().all(|t| t.kind != cratarr_playing::app::around::KIND || t.finished.is_some())).await;
    let before = last_of("alice", cratarr_playing::app::around::KIND);
    let (status, v) = scoped(&w, alice, Method::POST, "/api/discover/around/next", json!({}), 24).await;
    assert_eq!(status, StatusCode::OK, "(e) {v}");
    let (inline, _) = asks_of(&asks.asked(), 24);
    assert!(inline.is_empty(), "(e) Around's make asks nothing outside a job: {inline:?}");
    assert!(last_of("alice", cratarr_playing::app::around::KIND) > before, "(e) its make a runner job");
}

/// Sigur Rós' account page as Bandcamp serves it: its grid's albums, a track, the data the grid carries beyond its first items.
const SIGUR_ACCOUNT: &str = r#"<html><body><ol id="music-grid" class="music-grid" data-client-items="[{&quot;page_url&quot;:&quot;/album/valtari&quot;,&quot;title&quot;:&quot;Valtari&quot;,&quot;type&quot;:&quot;album&quot;}]">
<li class="music-grid-item"><a href="/album/takk"><p class="title">Takk...</p></a></li>
<li class="music-grid-item"><a href="/track/hoppipolla"><p class="title">Hoppipolla</p></a></li>
</ol></body></html>"#;

/// ENT.15 (with ENT.16's memory readers): an artist's own Bandcamp page only by a link; Bandcamp's search box asked by no name. `ar-361`
/// Sigur Rós, its account `sigurros.bandcamp.com` by MusicBrainz's link; `ar-371` Kelpe (2), no Bandcamp link anywhere; a release group
/// no record holds a Bandcamp page of; Bandcamp's stand-in answering the account's own page and refusing its search box, counting
/// both. (a) Sigur Rós' Bandcamp list read, as its open's job reads it: from its account's own page through the link, its albums kept
/// (shown under "Not in your library"), the search box never asked; (b) alice opens Kelpe (2) and taps its Listen: nothing asked of Bandcamp,
/// no page; (c) `GET /api/bandcamp/find` for the release group: none, by a link alone, Discover's memory not read and nothing asked.
/// Never Bandcamp's search box asked by a record's, an artist's or a label's name on these paths; an artist's page taken from a name.
/// Red first: the list read asks the search box by the account's name (`albums_on`), and `bandcamp/find` falls back to it.
#[tokio::test]
async fn an_artists_bandcamp_page_is_reached_only_by_a_link() {
    use std::sync::Arc;
    let w = Whole::open_own_with_data("ent-15").await;
    let asks = cratarr_store::app::reach::stand_ins::StandIns::set(Arc::new(|q: &Asked| match (q.source, q.host.as_str(), q.path.as_str()) {
        ("bandcamp", "sigurros.bandcamp.com", "/") => Some((200, SIGUR_ACCOUNT.to_string())),
        _ => Some((404, String::new())),
    }))
    .await
    .with_musicbrainz_ws();
    w.served.users.from_directory("alice", false, None).unwrap();
    let alice = w.session("alice");
    let alice = ("cookie", alice.as_str());
    more(&w, &[by_id("Sigur Ros/Takk", "Ágætis byrjun", "Sigur Rós", Some(SIGUR), 2)].concat());
    let sigur = holder(&w, SIGUR);
    let cat = w.app.library.catalogue();
    cat.set_reference(&format!("ar-{sigur}"), &Ref::new("bandcamp", "artist", "https://sigurros.bandcamp.com"), "link").unwrap();
    let kelpe2 = cat.artist_by_reference(&Ref::new("discogs", "artist", "371"), "Kelpe", "search", false).unwrap();
    let search_box = |a: &Asked| a.source == "bandcamp" && a.host == "bandcamp.com" && a.path.starts_with("/api/bcsearch_public_api/");
    // (a) Its Bandcamp list read, as its open's job reads it.
    let (name, refs) = cat.artist_known(ArtistId::from_raw(sigur)).unwrap().expect("Sigur Rós known");
    let bandcamp = cratarr_records::app::discover::artist_sources(&cratarr_records::app::discogs::Discogs::of(&w.served)).into_iter().find(|s| s.source() == "bandcamp").expect("Bandcamp's list");
    let read = cratarr_records::app::discover::reread_one(&cat, Some(&w.served), &cratarr_records::app::discover::ArtistAsked::of(sigur, name, refs), bandcamp.as_ref(), cratarr_outside::app::outside::By::for_tests()).await;
    assert!(!asks.asked().iter().any(search_box), "(a) never the search box by its name: {:?}", asks.asked());
    assert!(asks.asked().iter().any(|a| a.host == "sigurros.bandcamp.com" && a.path == "/"), "(a) its account's own page read through its link: {:?}", asks.asked());
    assert!(read.as_ref().is_ok_and(|known| *known), "(a) its list read: {read:?}");
    let (status, v) = ask_plain(&w, alice, &format!("/api/artists/missing?id=ar-{sigur}")).await;
    let mut titles: Vec<&str> = v["albums"].as_array().into_iter().flatten().filter_map(|a| a["title"].as_str()).collect();
    titles.sort();
    assert_eq!((status, titles), (StatusCode::OK, vec!["Takk...", "Valtari"]), "(a) its albums, as its own page lists them: {v}");
    // (b)
    let (status, v) = scoped(&w, alice, Method::POST, "/api/artists/open", json!({ "artist": format!("ar-{kelpe2}") }), 61).await;
    assert_eq!(status, StatusCode::OK, "(b) {v}");
    if !v["task"].is_null() {
        reads_ended(kelpe2).await;
    }
    let (status, v) = scoped(&w, alice, Method::GET, "/api/preview/bandcamp/artist?name=Kelpe", Value::Null, 62).await;
    assert_eq!((status, v["page"].clone()), (StatusCode::OK, Value::Null), "(b) no Listen: no page of theirs by a link: {v}");
    for s in [61, 62] {
        let (inline, jobs) = asks_of(&asks.asked(), s);
        assert!(inline.iter().chain(&jobs).all(|a| !a.starts_with("bandcamp ")), "(b) nothing asked of Bandcamp for Kelpe (2): {inline:?} {jobs:?}");
    }
    // (c)
    let path = "/api/bandcamp/find?artist=Glass%20Harbour&album=Tide%20Tables&release_group=1ab00000-0000-4000-8000-000000000001";
    let (status, v) = scoped(&w, alice, Method::GET, path, Value::Null, 63).await;
    assert_eq!((status, v["page"].clone()), (StatusCode::OK, Value::Null), "(c) none by a link: {v}");
    let (inline, jobs) = asks_of(&asks.asked(), 63);
    assert!(inline.is_empty() && jobs.is_empty(), "(c) nothing asked: {inline:?} {jobs:?}");
    assert!(!asks.asked().iter().any(search_box), "never Bandcamp's search box: {:?}", asks.asked().iter().filter(|a| search_box(a)).collect::<Vec<_>>());
}
