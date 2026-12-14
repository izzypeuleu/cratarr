//! DC3a 3a-2, names and the artist entity, through the whole router (TS item 5's in-process harness): SCENARIOS-NAMES NAMES.2's
//! gathering, NAMES.3-.9, NAMES.12, NAMES.14, NAMES.15; SCENARIOS-DC3 ENT.1-.4, ENT.12's record half, ENT.13's server half, MATCH.10;
//! LVA.1's `artist` kind. An artist's name is a fact with sources (the hand, then its files beside its own id, then the services), the
//! catalogue's `artists.name` and `key` its derived index; an artist is one entity answered by its id. Fixture ids: the scenarios'
//! MusicBrainz prefixes as whole ids.

use cratarr_domain::ids::ArtistId;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;

use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
use crate::catalogue::records::Ref;
use crate::credits_dc3a::{File, again, album, artists_of, plant, record, record_files, view};
use crate::whole_router::Whole;

/// NAMES' fixture: Jimi Hendrix (a person), The Jimi Hendrix Experience (a group), Melanie Charles and Melanie Charles & The Journey,
/// the two Salamandas.
pub(crate) const JH: &str = "06fb1c8b-0000-4000-8000-000000000201";
pub(crate) const JHE: &str = "33b3c323-0000-4000-8000-000000000202";
pub(crate) const MC: &str = "04f9b575-0000-4000-8000-000000000211";
pub(crate) const MCJ: &str = "c92a3493-0000-4000-8000-000000000212";
pub(crate) const SAL_DE: &str = "c18f3ccc-0000-4000-8000-000000000221";
pub(crate) const SAL_KR: &str = "ced3fdc3-0000-4000-8000-000000000222";

pub(crate) async fn ask(w: &Whole, by: (&str, &str), method: Method, path: &str, body: Value) -> (StatusCode, Value) {
    let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
    w.send(by, method, path, body).await
}

/// `n` files of a record whose album artist and artist are `name`, paired with MusicBrainz id `id` where given.
pub(crate) fn by_id(dir: &str, title: &str, name: &str, id: Option<&str>, n: usize) -> Vec<File> {
    let mut common = vec![("albumartist", name), ("artist", name)];
    if let Some(id) = id {
        common.extend([("musicbrainz_albumartistid", id), ("musicbrainz_artistid", id)]);
    }
    record_files(dir, title, &common, &vec![Vec::new(); n])
}

/// The artist holding MusicBrainz id `mbid` here.
pub(crate) fn holder(w: &Whole, mbid: &str) -> i64 {
    match w.app.library.catalogue().opening_of(&Ref::new("musicbrainz", "artist", mbid), "").unwrap() {
        crate::catalogue::Opening::Held(a) => a,
        other => panic!("{mbid} is held by no one: {other:?}"),
    }
}

/// MusicBrainz's answer for an artist's id kept (`name` none: asked, none) at `at`, as its read keeps it; the library built.
pub(crate) fn kept(w: &Whole, artist: i64, name: Option<&str>, at: i64) {
    w.app.library.catalogue().keep_artist_said(ArtistId::from_raw(artist), "musicbrainz", name, at).unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
}

/// An artist as the catalogue names it: (name, number, namesakes).
pub(crate) fn named(w: &Whole, artist: i64) -> (String, Option<i64>, bool) {
    let n = w.app.library.catalogue().artist_named(ArtistId::from_raw(artist)).unwrap().unwrap_or_else(|| panic!("ar-{artist} known"));
    (n.name, n.number, n.namesakes)
}

/// The artist's entity (ENT.1) for `by`, from the Library.
async fn entity(w: &Whole, by: (&str, &str), artist: i64) -> Value {
    let (status, v) = ask(w, by, Method::GET, &format!("/api/artists/ar-{artist}?from=library"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "ar-{artist}'s entity: {v}");
    v
}

/// A name fact's value and its sources, the one library's files named `files@MUSIC`.
fn fact(v: &Value) -> (String, Vec<String>) {
    let by = v["properties"]["name"]["by"].as_array().into_iter().flatten().filter_map(|b| b.as_str()).map(|b| if b.starts_with("files@") { "files@MUSIC".to_string() } else { b.to_string() }).collect();
    (v["properties"]["name"]["value"].as_str().unwrap_or_default().to_string(), by)
}

/// The file bytes of every planted file: what no name write may change (NAMES.15).
fn bytes(w: &Whole, files: &[File]) -> Vec<Vec<u8>> {
    files.iter().map(|(rel, _)| std::fs::read(w.dir().join(rel)).unwrap()).collect()
}

/// NAMES.3's records: the person's "Rainbow Bridge" and "Both Sides Of The Sky", the group's "Are You Experienced?" and "Electric
/// Ladyland", every file "Jimi Hendrix", each beside its own id. The group's planted first where `group_first` (NAMES.12: the older).
pub(crate) fn hendrix(w: &Whole, group_first: bool) -> (i64, i64, Vec<File>) {
    let person = [by_id("Jimi Hendrix/Rainbow Bridge", "Rainbow Bridge", "Jimi Hendrix", Some(JH), 3), by_id("Jimi Hendrix/Both Sides", "Both Sides Of The Sky", "Jimi Hendrix", Some(JH), 2)].concat();
    let group = [by_id("Jimi Hendrix/Are You Experienced", "Are You Experienced?", "Jimi Hendrix", Some(JHE), 4), by_id("Jimi Hendrix/Electric Ladyland", "Electric Ladyland", "Jimi Hendrix", Some(JHE), 3)].concat();
    if group_first {
        plant(w, &group);
        more(w, &person);
    } else {
        plant(w, &[person.clone(), group.clone()].concat());
    }
    (holder(w, JH), holder(w, JHE), [person, group].concat())
}

/// More files planted after the first: the next pass tells the library, as a walk that found them does.
pub(crate) fn more(w: &Whole, files: &[File]) {
    plant(w, files);
    again(w);
}

/// Waits (bounded) until `done` holds, or fails naming `what`.
pub(crate) async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..1500 {
        if done() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("waited for {what}");
}

/// The artist rows the change log holds for `by`'s account since `rev`: (item, op).
pub(crate) async fn artist_rows(w: &Whole, by: (&str, &str), rev: i64) -> Vec<(String, String)> {
    let (status, v) = ask(w, by, Method::GET, &format!("/api/changes?since={rev}&kinds=artist"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v["changes"].as_array().into_iter().flatten().filter(|c| c["kind"] == "artist").map(|c| (c["id"].as_str().unwrap_or_default().to_string(), c["op"].as_str().unwrap_or_default().to_string())).collect()
}

/// The stand-ins' one-test lock, held for the test (none answers: nothing outside is asked).
pub(crate) struct Instance {
    _one: StandIns,
}

impl Instance {
    pub(crate) async fn set(_w: &Whole) -> Instance {
        let one = StandIns::set(Arc::new(|_: &Asked| None)).await;
        Instance { _one: one }
    }
}

pub(crate) fn rev(w: &Whole) -> i64 {
    w.served.userdata.change_rev().unwrap()
}

/// NAMES.2's gathering (T-NAMES-1): the pass gathers what the files call each artist beside its own id, and the name resolves from
/// it. The group's records pair "Jimi Hendrix" (the person's own name) with its id on 7 files; MusicBrainz's answers are kept for
/// both ids; (a) a third record pairs "The Jimi Hendrix Experience" with it on 2 files: the group's files' name is its own, "The
/// Jimi Hendrix Experience", by its files and MusicBrainz. Never the person's name winning by count once a service has said whose it
/// is. Red first: R6 named the artist once, at its birth ("Jimi Hendrix").
#[tokio::test]
async fn the_files_name_counts_beside_its_own_id_only() {
    let w = Whole::open_own("dc3a2-names-2").await;
    let me = w.session("me");
    let (person, group, _) = hendrix(&w, false);
    kept(&w, person, Some("Jimi Hendrix"), 100);
    kept(&w, group, Some("The Jimi Hendrix Experience"), 100);
    more(&w, &by_id("The Jimi Hendrix Experience/Live at Monterey", "Live at Monterey", "The Jimi Hendrix Experience", Some(JHE), 2));
    assert_eq!(named(&w, group).0, "The Jimi Hendrix Experience", "(a) the group's own name, though the person's has more files");
    let v = entity(&w, ("cookie", &me), group).await;
    assert_eq!(fact(&v), ("The Jimi Hendrix Experience".to_string(), vec!["files@MUSIC".to_string(), "musicbrainz".to_string()]), "{v}");
    assert_eq!(fact(&entity(&w, ("cookie", &me), person).await), ("Jimi Hendrix".to_string(), vec!["files@MUSIC".to_string(), "musicbrainz".to_string()]));
}

/// NAMES.3: Jimi Hendrix and The Jimi Hendrix Experience. Every file says "Jimi Hendrix", each beside its own id; MusicBrainz's answers
/// kept. Then: ar-202 "The Jimi Hendrix Experience" by MusicBrainz; ar-201 "Jimi Hendrix" by its files and MusicBrainz, unnumbered (no
/// namesake left: the group's key follows its name, T-NAMES-14); the credits as 0.17 made them; "Are You Experienced?"'s line and chip
/// read the group's name; each page its own records. Never a credit moved, the two merged, "Jimi Hendrix (2)" left on the group, its
/// key left at "jimi hendrix", a tag written. Red first: both "Jimi Hendrix", (1) and (2); MusicBrainz's name kept nowhere.
#[tokio::test]
async fn a_group_id_under_a_persons_name_takes_its_own_name() {
    let w = Whole::open_own("dc3a2-names-3").await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    let (person, group, files) = hendrix(&w, false);
    let before = bytes(&w, &files);
    let cat = w.app.library.catalogue();
    let (aye, ladyland, rainbow) = (album(&w, "Jimi Hendrix/Are You Experienced"), album(&w, "Jimi Hendrix/Electric Ladyland"), album(&w, "Jimi Hendrix/Rainbow Bridge"));
    let credits = |a: &str| cat.record_artists(record(a)).unwrap();
    let credited = [credits(&aye), credits(&ladyland), credits(&rainbow)];
    kept(&w, person, Some("Jimi Hendrix"), 100);
    kept(&w, group, Some("The Jimi Hendrix Experience"), 100);
    assert_eq!(named(&w, group), ("The Jimi Hendrix Experience".to_string(), named(&w, group).1, false), "the group by its own name");
    assert_eq!(named(&w, person).0, "Jimi Hendrix");
    assert!(!named(&w, person).2, "\"Jimi Hendrix\" with no number: no namesake left");
    assert_eq!(cat.artist_of("The Jimi Hendrix Experience").unwrap(), Some(group), "the group's key follows its name");
    assert_eq!(fact(&entity(&w, by, group).await), ("The Jimi Hendrix Experience".to_string(), vec!["musicbrainz".to_string()]));
    assert_eq!(fact(&entity(&w, by, person).await), ("Jimi Hendrix".to_string(), vec!["files@MUSIC".to_string(), "musicbrainz".to_string()]));
    again(&w);
    assert_eq!([credits(&aye), credits(&ladyland), credits(&rainbow)], credited, "the credits as 0.17 made them, through a pass");
    assert_eq!(credited[0], [group], "Are You Experienced? the group's");
    let v = view(&w, by, &aye).await;
    assert_eq!(artists_of(&v), [(format!("ar-{group}"), "The Jimi Hendrix Experience".to_string())], "its chip");
    assert_eq!(v["properties"]["credit"], "The Jimi Hendrix Experience", "its line");
    let served = w.served.library.artist(&format!("ar-{group}")).unwrap().expect("the group served");
    assert_eq!(served.name, "The Jimi Hendrix Experience", "OpenSubsonic's name");
    let own: Vec<String> = served.album.unwrap_or_default().iter().map(|a| a.id.clone()).collect();
    assert!(own.contains(&aye) && own.contains(&ladyland) && !own.contains(&rainbow), "its own records only: {own:?}");
    assert_eq!(bytes(&w, &files), before, "no tag written");
}

/// NAMES.4: Melanie Charles and Melanie Charles & The Journey. ar-212 "Melanie Charles & The Journey" by MusicBrainz, ar-211
/// "Melanie Charles", unnumbered; one artist's name everywhere: one chip, one served artist row, one search hit. Never the name split
/// at "&"; an artist "The Journey" born; ar-212 matched by name to ar-211. Red first: both "Melanie Charles", (1) and (2).
#[tokio::test]
async fn a_name_with_an_ampersand_is_one_artists() {
    let w = Whole::open_own("dc3a2-names-4").await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    plant(&w, &[by_id("Melanie Charles/Yall", "Y'All Don't Really Care About Black Women", "Melanie Charles", Some(MC), 3), by_id("Melanie Charles/Green Shoes", "The Girl With The Green Shoes", "Melanie Charles", Some(MCJ), 3)].concat());
    let (one, journey) = (holder(&w, MC), holder(&w, MCJ));
    assert_ne!(one, journey);
    kept(&w, one, Some("Melanie Charles"), 100);
    kept(&w, journey, Some("Melanie Charles & The Journey"), 100);
    assert_eq!(named(&w, journey).0, "Melanie Charles & The Journey");
    assert_eq!((named(&w, one).0, named(&w, one).2), ("Melanie Charles".to_string(), false), "unnumbered now");
    let shoes = album(&w, "Melanie Charles/Green Shoes");
    assert_eq!(artists_of(&view(&w, by, &shoes).await), [(format!("ar-{journey}"), "Melanie Charles & The Journey".to_string())], "one chip");
    let rows: Vec<String> = w.served.library.album_artists_index().unwrap().into_iter().map(|a| a.name).collect();
    assert_eq!(rows.iter().filter(|n| n.contains("Journey")).count(), 1, "one row in the artists list: {rows:?}");
    let (status, found) = ask(&w, by, Method::GET, "/api/search?q=Melanie%20Charles%20%26%20The%20Journey&kinds=artist", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let hits: Vec<&Value> = found["groups"]["artist"]["items"].as_array().into_iter().flatten().filter(|i| i["title"].as_str().is_some_and(|n| n.contains("Journey"))).collect();
    assert_eq!(hits.len(), 1, "one search hit: {found}");
    assert_eq!(w.app.library.catalogue().artist_of("The Journey").unwrap(), None, "no artist \"The Journey\" born");
}

/// NAMES.5 (a guard): the two Salamandas, each "Salamanda" by its files and MusicBrainz, told apart as (1) and (2); each keeps its
/// records' credits by id; a bare name opens the first (C55). Never the two merged, either renamed, or the files' name refused for
/// either as another artist's. Green today in its catalogue half: a rule refusing a files' name because another artist holds it,
/// without asking whether a service names the id otherwise, would rename one or both.
#[tokio::test]
async fn two_artists_of_one_name_keep_it_and_their_numbers() {
    let w = Whole::open_own("dc3a2-names-5").await;
    plant(&w, &[by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 2), by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 2), by_id("Salamanda/Sphere", "Sphere", "Salamanda", Some(SAL_KR), 2)].concat());
    let (de, kr) = (holder(&w, SAL_DE), holder(&w, SAL_KR));
    kept(&w, de, Some("Salamanda"), 100);
    kept(&w, kr, Some("Salamanda"), 100);
    let (a, b) = (named(&w, de), named(&w, kr));
    assert_eq!((a.0.as_str(), b.0.as_str()), ("Salamanda", "Salamanda"), "each its own name");
    assert!(a.2 && b.2 && a.1 != b.1, "told apart by their numbers: {a:?} {b:?}");
    let cat = w.app.library.catalogue();
    assert_eq!(cat.record_artists(record(&album(&w, "Salamanda/Our Lair"))).unwrap(), [de]);
    assert_eq!(cat.record_artists(record(&album(&w, "Salamanda/Allez"))).unwrap(), [kr]);
    assert_eq!(cat.artist_of("Salamanda").unwrap(), Some(de.min(kr)), "a bare name opens the first");
}

/// NAMES.12 (T-NAMES-6): set up the other way, the group the older (the first of the key). A bare "Jimi Hendrix" from outside opens
/// ar-201, the one artist whose name it is; "The Jimi Hendrix Experience" opens ar-202; among namesakes C55's first (the pin
/// `a_bare_name_opens_the_first`). Never the group opened by the person's name because it was born first. Red first: `artist_by_key`
/// took the lowest id of the key: the group.
#[tokio::test]
async fn a_bare_name_opens_the_artist_so_named() {
    let w = Whole::open_own("dc3a2-names-12").await;
    let (person, group, _) = hendrix(&w, true);
    assert!(group < person, "the group the older");
    kept(&w, person, Some("Jimi Hendrix"), 100);
    kept(&w, group, Some("The Jimi Hendrix Experience"), 100);
    let cat = w.app.library.catalogue();
    assert_eq!(cat.artist_of("Jimi Hendrix").unwrap(), Some(person), "the one whose name it is");
    assert_eq!(cat.artist_of("the jimi hendrix experience").unwrap(), Some(group), "by its new key");
    let me = w.session("me");
    let (status, v) = ask(&w, ("cookie", &me), Method::GET, "/api/artists/lookup?name=Jimi%20Hendrix", Value::Null).await;
    assert_eq!((status, v["artist"].clone()), (StatusCode::OK, json!(format!("ar-{person}"))), "{v}");
}

/// The stand-ins' MusicBrainz: an artist's record by its id, its name as `names` says now (none: 404, asked and none; "busy": 503).
pub(crate) fn musicbrainz(names: Arc<Mutex<Vec<(String, Option<String>)>>>) -> impl Fn(&Asked) -> Option<(u16, String)> + Send + Sync {
    move |q: &Asked| {
        if q.source != "musicbrainz" {
            return None;
        }
        let id = q.path.strip_prefix("/ws/2/artist/")?;
        let names = names.lock().unwrap();
        match names.iter().find(|(m, _)| m == id).map(|(_, n)| n.clone()) {
            Some(Some(n)) if n == "busy" => Some((503, json!({ "error": "busy" }).to_string())),
            Some(Some(n)) => Some((200, json!({ "id": id, "name": n, "type": "Group" }).to_string())),
            _ => Some((404, json!({ "error": "Not Found" }).to_string())),
        }
    }
}

/// NAMES.14 (kind 3): a service's name arrives later, changes, or its source goes. ar-202's files "Jimi Hendrix", none kept. (a) the
/// pass: "Jimi Hendrix" by its files, numbered beside ar-201; (b) root opens ar-202 (`POST /api/artists/open { artist }`): its read, a
/// runner job, asks MusicBrainz for its id: "The Jimi Hendrix Experience" by MusicBrainz, logged once; an open while it is fresh asks
/// nothing; (c) MusicBrainz later reads "The Jimi Hendrix Experience (UK)": the new name; (d) MusicBrainz switched off: the kept
/// answer stays a fact, the name stays; (e) MusicBrainz has no such artist: "asked, none" kept with its time, the files' name shows
/// again. Never a lookup of every artist at once; a source's silence (busy) read as none; a name flapping (the same answer logs
/// nothing). Red first: no service's name kept; the open takes no artist id.
#[tokio::test]
async fn a_services_name_is_kept_and_followed() {
    let w = Whole::open_own("dc3a2-names-14").await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    let names: Arc<Mutex<Vec<(String, Option<String>)>>> = Arc::new(Mutex::new(vec![(JHE.to_string(), Some("The Jimi Hendrix Experience".to_string()))]));
    let stand_ins = StandIns::set(Arc::new(musicbrainz(names.clone()))).await;
    let (person, group, _) = hendrix(&w, false);
    // (a)
    let (name, number, namesakes) = named(&w, group);
    assert_eq!((name.as_str(), namesakes), ("Jimi Hendrix", true), "(a) its files' name, numbered beside the person ({number:?})");
    assert_eq!(fact(&entity(&w, by, group).await), ("Jimi Hendrix".to_string(), vec!["files@MUSIC".to_string()]));
    assert_eq!(stand_ins.count("musicbrainz"), 0, "the pass asks no one");
    // (b)
    let at = rev(&w);
    let open = |artist: i64| json!({ "artist": format!("ar-{artist}") });
    let (status, answer) = ask(&w, by, Method::POST, "/api/artists/open", open(group)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    until("the group's name read", || named(&w, group).0 == "The Jimi Hendrix Experience").await;
    // Its id alone (that it ran as a runner job, never under the route, is LK.0b's scan's to see: this harness carries no route scope).
    // Its open reads what is due of it as one job (3a-4: LK.D3's facts beside its name): MusicBrainz by its id alone, nothing by a name.
    assert!(stand_ins.asked().iter().filter(|q| q.source == "musicbrainz").all(|q| q.path == format!("/ws/2/artist/{JHE}")), "its id alone: {:?}", stand_ins.asked());
    assert!(stand_ins.asked().iter().all(|q| !q.query.contains("Hendrix")), "never by a name: {:?}", stand_ins.asked());
    assert!(crate::runner::runner().rows().iter().any(|r| r.kind == crate::app::core::artists::READS_KIND), "its read, a runner job");
    assert_eq!(fact(&entity(&w, by, group).await), ("The Jimi Hendrix Experience".to_string(), vec!["musicbrainz".to_string()]), "(b)");
    let mut logged = false;
    for _ in 0..500 {
        if artist_rows(&w, by, at).await.contains(&(format!("ar-{group}"), "changed".to_string())) {
            logged = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(logged, "the read's change logged, told on the stream");
    // The open's job reads its name, then its facts (MusicBrainz again, for their links): what it asked is counted once the job
    // has ended, so its own facts ask landing late is never taken for the next open's (SE0's full suites: left 2, right 1, the
    // count taken between its two asks). A second open that asks is then the open's own, and still fails here.
    let key = format!("ar-{group}");
    until("the open's reads ended", || {
        crate::runner::runner().follow(crate::app::core::artists::READS_KIND, &key, "").is_none_or(|t| t.finished.is_some())
    })
    .await;
    let asked = stand_ins.count("musicbrainz");
    ask(&w, by, Method::POST, "/api/artists/open", open(group)).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(stand_ins.count("musicbrainz"), asked, "an open while its name is fresh asks nothing");
    assert_eq!(named(&w, person).0, "Jimi Hendrix", "no other artist asked or renamed");
    // The second open's reads ended first: each list read it began has told its end (LVA.4: whatever it found) when its job ends.
    until("the second open's reads ended", || {
        crate::runner::runner().follow(crate::app::core::artists::READS_KIND, &key, "").is_none_or(|t| t.finished.is_some())
    })
    .await;
    // The same answer read again logs nothing.
    let at = rev(&w);
    crate::app::core::artists::read_name(w.served.clone(), ArtistId::from_raw(group), crate::run::job::Job::for_tests(), cratarr_outside::app::outside::By::for_tests()).await.unwrap();
    let rows = artist_rows(&w, by, at).await;
    assert!(rows.is_empty(), "the same answer logs nothing: {rows:?}");
    // (c)
    names.lock().unwrap()[0].1 = Some("The Jimi Hendrix Experience (UK)".into());
    crate::app::core::artists::read_name(w.served.clone(), ArtistId::from_raw(group), crate::run::job::Job::for_tests(), cratarr_outside::app::outside::By::for_tests()).await.unwrap();
    assert_eq!(named(&w, group).0, "The Jimi Hendrix Experience (UK)", "(c) the new name at that read");
    // A busy MusicBrainz is no answer.
    names.lock().unwrap()[0].1 = Some("busy".into());
    let _ = crate::app::core::artists::read_name(w.served.clone(), ArtistId::from_raw(group), crate::run::job::Job::for_tests(), cratarr_outside::app::outside::By::for_tests()).await;
    assert_eq!(named(&w, group).0, "The Jimi Hendrix Experience (UK)", "silence is not none");
    // (d)
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::MUSICBRAINZ, false);
    let asked = stand_ins.count("musicbrainz");
    ask(&w, by, Method::POST, "/api/artists/open", open(group)).await;
    let _ = crate::app::core::artists::read_name(w.served.clone(), ArtistId::from_raw(group), crate::run::job::Job::for_tests(), cratarr_outside::app::outside::By::for_tests()).await;
    assert_eq!((named(&w, group).0.as_str(), stand_ins.count("musicbrainz")), ("The Jimi Hendrix Experience (UK)", asked), "(d) the kept answer stays, nothing asked");
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::MUSICBRAINZ, was);
    // (e)
    names.lock().unwrap()[0].1 = None;
    crate::app::core::artists::read_name(w.served.clone(), ArtistId::from_raw(group), crate::run::job::Job::for_tests(), cratarr_outside::app::outside::By::for_tests()).await.unwrap();
    assert_eq!(named(&w, group).0, "Jimi Hendrix", "(e) asked, none: the files' name again");
    let v = entity(&w, by, group).await;
    assert_eq!(fact(&v), ("Jimi Hendrix".to_string(), vec!["files@MUSIC".to_string()]), "{v}");
}

/// `body` sent with an `Idempotency-Key`.
pub(crate) async fn keyed(w: &Whole, cookie: &str, method: Method, path: &str, body: Value, key: &str) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("cookie", cookie)
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .header("idempotency-key", key)
        .body(Body::from(body.to_string()))
        .unwrap();
    let r = w.router.clone().oneshot(req).await.unwrap();
    let status = r.status();
    let body = axum::body::to_bytes(r.into_body(), 1 << 24).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

pub(crate) async fn rename(w: &Whole, by: (&str, &str), artist: i64, name: &str) -> (StatusCode, Value) {
    ask(w, by, Method::PUT, &format!("/api/artists/ar-{artist}/name"), json!({ "name": name })).await
}

pub(crate) async fn undo(w: &Whole, by: (&str, &str), token: &Value) -> Value {
    let (status, v) = ask(w, by, Method::POST, "/api/undo", json!({ "tokens": [token] })).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v
}

/// The accounts of NAMES.7: root (the harness's administrator), alice, bob and carol (users), root's reading key.
pub(crate) fn accounts(w: &Whole) -> Vec<(&'static str, (String, String))> {
    for name in ["alice", "bob", "carol"] {
        w.served.users.from_directory(name, false, None).unwrap();
    }
    vec![
        ("root", ("cookie".into(), w.session("me"))),
        ("alice", ("cookie".into(), w.session("alice"))),
        ("bob", ("cookie".into(), w.session("bob"))),
        ("carol", ("cookie".into(), w.session("carol"))),
        ("key", ("authorization".into(), w.key("me", "read"))),
    ]
}

/// NAMES.6: a hand rename, and Reset. (a) root renames ar-202 "Jimi Hendrix Experience": by hand, every reader shows it, MusicBrainz's
/// name stays kept; (b) MusicBrainz read again and the pass rebuilds: unchanged; (c) the answer's Undo: "The Jimi Hendrix Experience"
/// again; (d) renamed again, then Reset: by MusicBrainz; (e) ar-231 Kelpe renamed "KELPE", then Reset: "Kelpe" by its files. Each
/// change one journal entry and one change-log row of kind `artist`. Never a rename lost at a re-read or a rebuild; stored as the
/// files' or a service's; an empty name or spaces kept ("A name can't be empty"); a tag written. Red first: no rename, no Reset.
#[tokio::test]
async fn a_hand_rename_wins_until_reset() {
    let w = Whole::open_own("dc3a2-names-6").await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    let (person, group, mut files) = hendrix(&w, false);
    let kelpe_files = by_id("Kelpe/Ex Ex", "Ex Ex", "Kelpe", None, 3);
    more(&w, &kelpe_files);
    files.extend(kelpe_files);
    let before = bytes(&w, &files);
    let kelpe = w.app.library.catalogue().artist_of("Kelpe").unwrap().unwrap();
    kept(&w, person, Some("Jimi Hendrix"), 100);
    kept(&w, group, Some("The Jimi Hendrix Experience"), 100);
    // (a)
    let at = rev(&w);
    let (status, a) = rename(&w, by, group, "Jimi Hendrix Experience").await;
    assert_eq!(status, StatusCode::OK, "{a}");
    assert!(a["undo"].as_str().is_some_and(|t| t.starts_with('j')), "one journal entry, its Undo: {a}");
    let v = entity(&w, by, group).await;
    assert_eq!(fact(&v), ("Jimi Hendrix Experience".to_string(), vec!["hand".to_string()]), "(a)");
    assert!(v["properties"]["sources"].as_array().unwrap().iter().any(|s| s["value"] == "The Jimi Hendrix Experience" && s["by"] == json!(["musicbrainz"])), "MusicBrainz's kept: {v}");
    assert_eq!(w.served.library.artist(&format!("ar-{group}")).unwrap().unwrap().name, "Jimi Hendrix Experience", "every reader");
    assert_eq!(artist_rows(&w, by, at).await, [(format!("ar-{group}"), "changed".to_string())], "one change-log row");
    // (b)
    kept(&w, group, Some("The Jimi Hendrix Experience"), 200);
    again(&w);
    assert_eq!(named(&w, group).0, "Jimi Hendrix Experience", "(b) the hand wins until Reset");
    // (c)
    undo(&w, by, &a["undo"]).await;
    assert_eq!(fact(&entity(&w, by, group).await), ("The Jimi Hendrix Experience".to_string(), vec!["musicbrainz".to_string()]), "(c)");
    // (d)
    rename(&w, by, group, "TJHE").await;
    let (status, reset) = ask(&w, by, Method::DELETE, &format!("/api/artists/ar-{group}/name"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{reset}");
    assert_eq!(fact(&entity(&w, by, group).await), ("The Jimi Hendrix Experience".to_string(), vec!["musicbrainz".to_string()]), "(d)");
    // (e)
    rename(&w, by, kelpe, "KELPE").await;
    assert_eq!(fact(&entity(&w, by, kelpe).await), ("KELPE".to_string(), vec!["hand".to_string()]));
    ask(&w, by, Method::DELETE, &format!("/api/artists/ar-{kelpe}/name"), Value::Null).await;
    assert_eq!(fact(&entity(&w, by, kelpe).await), ("Kelpe".to_string(), vec!["files@MUSIC".to_string()]), "(e)");
    // Never an empty name.
    for empty in ["", "   "] {
        let at = rev(&w);
        let (status, v) = rename(&w, by, kelpe, empty).await;
        assert_eq!((status, v["error"].as_str()), (StatusCode::BAD_REQUEST, Some("A name can't be empty")), "{empty:?}: {v}");
        assert!(artist_rows(&w, by, at).await.is_empty() && named(&w, kelpe).0 == "Kelpe", "nothing kept");
    }
    assert_eq!(bytes(&w, &files), before, "no tag written");
}

/// NAMES.7: who may rename. root allowed, and the artist view lists Rename (Reset where a hand name is set) for administrators only;
/// alice, bob, carol and the reading key refused, 403, "Renaming artists is for administrators", before anything is read or kept;
/// an artist credited only in alice's own music the same. Never anyone but an administrator renaming or resetting; the page deciding;
/// a refused rename kept or logged. Red first: no rename.
#[tokio::test]
async fn renaming_an_artist_is_for_administrators() {
    let w = Whole::open_own("dc3a2-names-7").await;
    let (_, group, _) = hendrix(&w, false);
    let who = accounts(&w);
    let words = "Renaming artists is for administrators";
    for (name, (way, value)) in &who {
        let by = (way.as_str(), value.as_str());
        let v = entity(&w, by, group).await;
        let actions: Vec<&str> = v["actions"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()).collect();
        assert_eq!(actions.contains(&"rename"), *name == "root", "{name}: {actions:?}");
        assert!(!actions.contains(&"reset"), "{name}: no hand name yet");
        if *name == "root" {
            continue;
        }
        let at = rev(&w);
        let (status, answer) = rename(&w, by, group, "The Experience").await;
        // The reading key is refused at the door, in its words (the key layer governs: 2026-11-22); `decide()`'s
        // policy row for it says NAMES.7's.
        let said = if *name == "key" { "This key only reads." } else { words };
        assert_eq!((status, answer["error"].as_str()), (StatusCode::FORBIDDEN, Some(said)), "{name}: {answer}");
        let (status, _) = ask(&w, by, Method::DELETE, &format!("/api/artists/ar-{group}/name"), Value::Null).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{name}'s Reset");
        assert!(artist_rows(&w, (who[0].1.0.as_str(), who[0].1.1.as_str()), at).await.is_empty() && named(&w, group).0 == "Jimi Hendrix", "{name}: nothing kept or logged");
    }
    let root = (who[0].1.0.as_str(), who[0].1.1.as_str());
    assert_eq!(rename(&w, root, group, "The Experience").await.0, StatusCode::OK);
    let actions: Vec<String> = entity(&w, root, group).await["actions"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().map(str::to_string)).collect();
    assert!(actions.contains(&"reset".to_string()), "Reset, a hand name set: {actions:?}");
}

/// NAMES.8 (kind 4): a rename meeting a re-read, another rename, or a retry. (a) the hand's name shows whichever lands first, and
/// MusicBrainz's is kept; (b) two renames, "TJHE" at t and "The Experience" at t + 5: the last wins, two journal entries each with its
/// Undo; (c) one rename sent twice with one `Idempotency-Key`: one change, the second answer the first's. Never a service's answer
/// replacing the hand's; two changes for one key. Red first: no rename.
#[tokio::test]
async fn a_rename_holds_against_a_reread_and_a_retry() {
    let w = Whole::open_own("dc3a2-names-8").await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    let (_, group, _) = hendrix(&w, false);
    // (a) the rename first, then MusicBrainz's answer; then the answer first, then a rename.
    assert_eq!(rename(&w, by, group, "Experience").await.0, StatusCode::OK);
    kept(&w, group, Some("The Jimi Hendrix Experience"), 100);
    let v = entity(&w, by, group).await;
    assert_eq!(fact(&v).0, "Experience", "the hand's, the answer landing after");
    assert!(v["properties"]["sources"].as_array().unwrap().iter().any(|s| s["value"] == "The Jimi Hendrix Experience"), "MusicBrainz's kept");
    kept(&w, group, Some("The Jimi Hendrix Experience"), 150);
    assert_eq!(rename(&w, by, group, "Experience II").await.0, StatusCode::OK);
    assert_eq!(fact(&entity(&w, by, group).await).0, "Experience II", "the hand's, the answer landing first");
    // (b)
    let (_, one) = rename(&w, by, group, "TJHE").await;
    let (_, two) = rename(&w, by, group, "The Experience").await;
    assert_eq!(named(&w, group).0, "The Experience", "the last change wins");
    assert!(one["undo"].is_string() && two["undo"].is_string() && one["undo"] != two["undo"], "two journal entries: {one} {two}");
    // (c)
    let at = rev(&w);
    let first = keyed(&w, &me, Method::PUT, &format!("/api/artists/ar-{group}/name"), json!({ "name": "Once" }), "k-1").await;
    let second = keyed(&w, &me, Method::PUT, &format!("/api/artists/ar-{group}/name"), json!({ "name": "Once" }), "k-1").await;
    assert_eq!(first.0, StatusCode::OK, "{}", first.1);
    assert_eq!(second.1["undo"], first.1["undo"], "the second answer the first's");
    assert_eq!(artist_rows(&w, by, at).await.len(), 1, "one change");
}

/// NAMES.9 (kind 6): a name another artist has. (a) ar-202 renamed "Jimi Hendrix", back into the person's key: two "Jimi Hendrix"
/// again, (1) and (2), the group keeping its own number, the credits unchanged, a bare "Jimi Hendrix" opening the person; (b) ar-222
/// renamed "Salamanda (KR)": both Salamandas unnumbered; (c) ar-231 "Kelpe" renamed "Salamanda", a key whose (1) and (2) are taken:
/// "Salamanda (3)"; a rebuild keeps Kelpe's records on it. Never the two joined, or a credit moved, by their names; two artists of a
/// key with one number; a number the key gave before. Red first: no rename.
#[tokio::test]
async fn a_rename_to_a_namesake_joins_nothing() {
    let w = Whole::open_own("dc3a2-names-9").await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    let (person, group, _) = hendrix(&w, false);
    more(&w, &[by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 2), by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 2), by_id("Kelpe/Ex Ex", "Ex Ex", "Kelpe", None, 2)].concat());
    let (de, kr) = (holder(&w, SAL_DE), holder(&w, SAL_KR));
    let cat = w.app.library.catalogue();
    let kelpe = cat.artist_of("Kelpe").unwrap().unwrap();
    kept(&w, group, Some("The Jimi Hendrix Experience"), 100);
    let group_number = named(&w, group).1;
    let aye = album(&w, "Jimi Hendrix/Are You Experienced");
    // (a)
    assert_eq!(rename(&w, by, group, "Jimi Hendrix").await.0, StatusCode::OK);
    let (p, g) = (named(&w, person), named(&w, group));
    assert!(p.2 && g.2 && p.1 != g.1, "two of the name, numbered: {p:?} {g:?}");
    assert_eq!(g.1, group_number, "the group's own number");
    assert_eq!(cat.record_artists(record(&aye)).unwrap(), [group], "its credits unchanged");
    assert_eq!(cat.artist_of("Jimi Hendrix").unwrap(), Some(person.min(group)), "C55's first among namesakes");
    // (b)
    assert_eq!(rename(&w, by, kr, "Salamanda (KR)").await.0, StatusCode::OK);
    assert!(!named(&w, kr).2 && !named(&w, de).2, "each unnumbered now");
    assert_eq!(rename(&w, by, kr, "Salamanda").await.0, StatusCode::OK);
    // (c)
    assert_eq!(rename(&w, by, kelpe, "Salamanda").await.0, StatusCode::OK);
    let k = named(&w, kelpe);
    assert_eq!((k.0.as_str(), k.1), ("Salamanda", Some(3)), "the key's next number, never one it gave");
    assert_eq!(entity(&w, by, kelpe).await["properties"]["title"], "Salamanda (3)");
    again(&w);
    let ex = album(&w, "Kelpe/Ex Ex");
    assert_eq!(cat.record_artists(record(&ex)).unwrap(), [kelpe], "a rebuild keeps its records on it");
    assert_eq!(artists_of(&view(&w, by, &ex).await), [(format!("ar-{kelpe}"), "Salamanda".to_string())], "its chip");
    // Since 3a-3 (MATCH.2, changed by design): the files' old name is the renamed artist's alias, so a bare "Kelpe" finds it, the one
    // renamed, never an artist born of the name.
    assert_eq!(cat.artist_of("Kelpe").unwrap(), Some(kelpe), "no artist born by its files' old name");
}

/// NAMES.15 (a guard): nothing is written in 0.18. The records whose files name the person beside the group's id: their record views
/// offer no write, plan or run for a name or a credit; their files are unchanged. Green today: nothing writes names.
#[tokio::test]
async fn names_write_nothing_in_018() {
    let w = Whole::open_own("dc3a2-names-15").await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    let (_, group, files) = hendrix(&w, false);
    let before = bytes(&w, &files);
    kept(&w, group, Some("The Jimi Hendrix Experience"), 100);
    for dir in ["Jimi Hendrix/Are You Experienced", "Jimi Hendrix/Electric Ladyland"] {
        let v = view(&w, by, &album(&w, dir)).await;
        let named: Vec<String> = v["actions"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().map(str::to_string)).collect();
        assert!(!named.iter().any(|n| n.contains("write") || n.contains("tag") || n.contains("credit")), "{dir}: {named:?}");
    }
    assert_eq!(bytes(&w, &files), before, "the files unchanged");
}

/// ENT.1: one answer for an artist. alice asks `GET /api/artists/ar-222?from=library`: class "artist", its id, the rev and epoch; its
/// name as NAMES' fact, its number 2 and namesakes true, its picture; state known; its actions from `decide()`; the header "Salamanda
/// (2)". Never a field the page must work out; a name as the key; the asked spelling as the title. (References, relations and
/// sections are DC3b's.) Red first: `artist_view` sends an `ArtistView` by name, its title the asked one.
#[tokio::test]
async fn an_artist_is_one_entity() {
    let w = Whole::open_own("dc3a2-ent-1").await;
    w.served.users.from_directory("alice", false, None).unwrap();
    let alice = w.session("alice");
    plant(&w, &[by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 2), by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 2)].concat());
    let (de, kr) = (holder(&w, SAL_DE), holder(&w, SAL_KR));
    let second = de.max(kr);
    let v = entity(&w, ("cookie", &alice), second).await;
    assert_eq!((v["class"].as_str(), v["id"].as_str()), (Some("artist"), Some(format!("ar-{second}").as_str())), "{v}");
    assert!(v["rev"].is_i64() && v["epoch"].is_string(), "{v}");
    assert_eq!(fact(&v).0, "Salamanda");
    assert_eq!((v["properties"]["number"].as_i64(), v["properties"]["namesakes"].as_bool()), (Some(2), Some(true)));
    assert_eq!(v["properties"]["title"], "Salamanda (2)", "the header");
    assert_eq!(v["properties"]["picture"]["stand_in"], true, "its picture, the stand-in where none is kept");
    assert_eq!(v["state"]["is"], "known");
    assert!(v["actions"].as_array().is_some_and(|a| a.iter().all(|x| x["name"] != "rename")), "alice may not rename");
    // The `ar-<n>` form is the entity's alone: no source is named so (one place dispatches it).
    assert!(crate::source::KINDS.iter().all(|k| cratarr_library::ids::artist_number(k.id).is_none()), "no source's name is an artist's id");
    let (status, _) = ask(&w, ("cookie", &alice), Method::GET, "/api/artists/ar-999999?from=library", Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "an id never given");
}

/// ENT.2: a bare or unknown name is a lookup, never a birth. Root, then alice, ask each GET that takes a name by "Low Tide Choir"
/// (no artist here): no artist, number, reference, credit or `listing` record made, no change-log row; the lookup answers 404, no
/// artist of that name here (alice's words). (b) "Jimi Hendrix" answers the person, "The Jimi Hendrix Experience" the group; (c)
/// "Salamanda" C55's first; (e) "" and 600 characters refused in words. Never `artist_by_reference`, `artist_for` or `give_artist`
/// under a GET; the asked spelling becoming a shown name. Red first: `/api/artists/missing?name=` made an artist of an unknown name.
/// (The "nothing asked outside" count for the GETs on LK.0's waiting list is 3a-4's, as they leave it; (d), an alias, is 3a-3's.)
#[tokio::test]
async fn a_get_by_an_unknown_name_makes_nothing() {
    let w = Whole::open_own("dc3a2-ent-2").await;
    let who = accounts(&w);
    let stand_ins = StandIns::set(Arc::new(|_: &Asked| Some((404, json!({ "error": "Not Found" }).to_string())))).await;
    let (person, group, _) = hendrix(&w, false);
    kept(&w, group, Some("The Jimi Hendrix Experience"), 100);
    more(&w, &[by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 2), by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 2)].concat());
    let cat = w.app.library.catalogue();
    let count = |sql: &str| cat.count_for_tests(sql);
    let counts = || (count("SELECT count(*) FROM artists"), count("SELECT count(*) FROM artist_numbers"), count("SELECT count(*) FROM \"references\""), count("SELECT count(*) FROM record_artists"), count("SELECT count(*) FROM records"));
    let before = counts();
    let at = rev(&w);
    let routes = ["/api/artists/cratarr?name=Low%20Tide%20Choir", "/api/artists/missing?name=Low%20Tide%20Choir", "/api/artists/about?name=Low%20Tide%20Choir", "/api/artists/related?name=Low%20Tide%20Choir", "/api/artists/picks?name=Low%20Tide%20Choir", "/api/discover/artist?name=Low%20Tide%20Choir", "/api/artists/lookup?name=Low%20Tide%20Choir"];
    for (name, (way, value)) in who.iter().filter(|(n, _)| ["root", "alice"].contains(n)) {
        for route in routes {
            ask(&w, (way.as_str(), value.as_str()), Method::GET, route, Value::Null).await;
            assert_eq!(counts(), before, "{name}: {route} made nothing");
        }
        let (status, v) = ask(&w, (way.as_str(), value.as_str()), Method::GET, "/api/artists/lookup?name=Low%20Tide%20Choir", Value::Null).await;
        assert_eq!((status, v["known"].as_bool()), (StatusCode::NOT_FOUND, Some(false)), "{name}: {v}");
        if *name == "alice" {
            assert_eq!(v["error"], "No artist of that name here", "{v}");
        }
    }
    let root = (who[0].1.0.as_str(), who[0].1.1.as_str());
    assert!(artist_rows(&w, root, at).await.is_empty(), "neither change log gains a row");
    // Of these GETs, those off LK.0's waiting list ask no one (the rest leave it in 3a-4, LK.D3-LK.D5).
    stand_ins.clear();
    for route in ["/api/artists/lookup?name=Low%20Tide%20Choir", "/api/artists/cratarr?name=Low%20Tide%20Choir", "/api/artists/picks?name=Low%20Tide%20Choir"] {
        ask(&w, root, Method::GET, route, Value::Null).await;
    }
    assert!(stand_ins.asked().is_empty(), "no source asked: {:?}", stand_ins.asked());
    // (b), (c)
    let lookup = |name: &str| format!("/api/artists/lookup?name={}", name.replace(' ', "%20"));
    for (name, want) in [("Jimi Hendrix", person), ("The Jimi Hendrix Experience", group), ("Salamanda", holder(&w, SAL_DE).min(holder(&w, SAL_KR)))] {
        let (status, v) = ask(&w, root, Method::GET, &lookup(name), Value::Null).await;
        assert_eq!((status, v["artist"].clone()), (StatusCode::OK, json!(format!("ar-{want}"))), "{name}: {v}");
    }
    // (e)
    for bad in [String::new(), "x".repeat(600)] {
        let (status, v) = ask(&w, root, Method::GET, &lookup(&bad), Value::Null).await;
        assert_eq!((status, v["error"].as_str()), (StatusCode::BAD_REQUEST, Some("An artist's name is 1 to 500 characters.")), "{}: {v}", bad.len());
    }
    assert_eq!(counts(), before, "nothing made");
}

/// ENT.3: a heart or a play by name makes no artist. Hearts replayed by name: "Kelpe" hearts ar-231 as a bare name; "Commodo / Alfa
/// Mist" (a credit line) names no artist: 404 in words, nothing made; `/api/play` of an artist by an unknown name answers in words,
/// nothing played. Never `artist_for` making an artist for a name; a whole credit line becoming an artist by a heart. Red first: a
/// heart by a name no file credits made an artist.
#[tokio::test]
async fn a_heart_by_name_makes_no_artist() {
    let w = Whole::open_own("dc3a2-ent-3").await;
    let _instance = Instance::set(&w).await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    plant(&w, &by_id("Kelpe/Ex Ex", "Ex Ex", "Kelpe", None, 2));
    let cat = w.app.library.catalogue();
    let kelpe = cat.artist_of("Kelpe").unwrap().unwrap();
    let artists = || cat.count_for_tests("SELECT count(*) FROM artists");
    let before = artists();
    let (status, v) = ask(&w, by, Method::POST, "/api/artists/cratarr/favorite?name=Kelpe&on=true", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let (_, hearted) = ask(&w, by, Method::GET, &format!("/api/artists/cratarr/favorite?id=ar-{kelpe}"), Value::Null).await;
    assert_eq!(hearted["favorite"], true, "Kelpe's heart lands on ar-{kelpe}: {hearted}");
    for line in ["Commodo / Alfa Mist", "Low Tide Choir"] {
        let (status, v) = ask(&w, by, Method::POST, &format!("/api/artists/cratarr/favorite?name={}&on=true", line.replace(' ', "%20").replace('/', "%2F")), Value::Null).await;
        assert_eq!((status, v["error"].as_str()), (StatusCode::NOT_FOUND, Some("No artist of that name here")), "{line}: {v}");
    }
    assert_eq!(artists(), before, "nothing made");
    let (status, v) = ask(&w, by, Method::POST, "/api/play", json!({ "what": { "kind": "artist", "source": "cratarr", "name": "Low Tide Choir" }, "how": "play" })).await;
    assert!(!status.is_success() && v["error"].as_str().is_some_and(|e| e.contains("No artist")), "the play answers in words: {status} {v}");
    assert_eq!(artists(), before, "nothing made by the play");
}

/// ENT.4: an artist's states. `ar-313` "Fire", credited on one record, forgotten a day after its files go: `{ is: "forgotten", since }`
/// in the tombstone's words, no sections, its number kept, its id never given again; an artist joined into another answers `{ is:
/// "merged", into }`. One function says the state. Never a forgotten id reused; a merged id answering 404. Red first: "forgotten" an
/// error string; no merge. (The join itself, OpenSubsonic's and search's merged rows: 3a-3.)
#[tokio::test]
async fn an_artists_state_is_known_forgotten_or_merged() {
    let w = Whole::open_own("dc3a2-ent-4").await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    plant(&w, &by_id("Kelpe/Ex Ex", "Ex Ex", "Kelpe", None, 2));
    let cat = w.app.library.catalogue();
    // "Fire", its last credit gone (RT01's own path from a record's files deleted to its credit let go is RT01's to test): bare.
    let fire = cat.artist_apart("Fire").unwrap();
    assert_eq!(entity(&w, by, fire).await["state"]["is"], "known");
    let now = cratarr_store::app::moment::now_secs();
    cat.forget_quiet_artists(now + 3 * 86_400, &Default::default()).unwrap();
    let v = entity(&w, by, fire).await;
    assert_eq!((v["state"]["is"].as_str(), v["state"]["words"].as_str()), (Some("forgotten"), Some("That artist is gone")), "{v}");
    assert!(v["state"]["at"].is_i64() && v["sections"].as_array().is_some_and(Vec::is_empty), "since when; no sections: {v}");
    let next = cat.artist_apart("Fire").unwrap();
    assert!(next > fire, "its id never given again");
    // A join's state (the join itself is 3a-3's): ar-262 into ar-261.
    more(&w, &[by_id("Night Ferry Band/One", "One", "Night Ferry Band", None, 2), by_id("The Night Ferry Band/Two", "Two", "The Night Ferry Band", None, 2)].concat());
    let (into, from) = (cat.artist_of("Night Ferry Band").unwrap().unwrap(), cat.artist_of("The Night Ferry Band").unwrap().unwrap());
    cat.execute_for_tests(&format!("UPDATE artists SET merged_into = {into} WHERE id = {from}"));
    let (status, v) = ask(&w, by, Method::GET, &format!("/api/artists/ar-{from}?from=library"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "a merged id never 404: {v}");
    assert_eq!((v["state"]["is"].as_str(), v["state"]["into"].as_str()), (Some("merged"), Some(format!("ar-{into}").as_str())), "{v}");
}

/// ENT.12's record half (kind 8): a record of 7 album artists, one of them 131 characters, one "Ü": the record's answer carries each
/// artist's `{ id, name, picture }`, so its chips need no request of their own; "Ü" is found by the lookup and opened by id. Never a
/// request per chip. Red first: each chip asked twice (its photo, its heart).
#[tokio::test]
async fn a_records_artists_come_with_it() {
    let w = Whole::open_own("dc3a2-ent-12").await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    let long = "L".repeat(131);
    let names = ["Kite Theory", "Glass Harbour", "Tape Club", "Orbit Lane", "Ü", long.as_str(), "Night Ferry Band"];
    let mut common: Vec<(&str, &str)> = vec![("albumartist", "Kite Theory; Glass Harbour; Tape Club; Orbit Lane; Ü; Night Ferry Band")];
    common.extend(names.iter().map(|n| ("albumartists", *n)));
    plant(&w, &record_files("Seven/Together", "Together", &common, &vec![vec![("artist", "Kite Theory")]; 2]));
    let together = album(&w, "Seven/Together");
    let v = view(&w, by, &together).await;
    let artists = v["properties"]["artists"]["value"].as_array().unwrap();
    assert_eq!(artists.len(), 7, "{v}");
    for a in artists {
        assert!(a["id"].as_str().is_some_and(|i| i.starts_with("ar-")) && a["name"].is_string() && a["picture"].is_object(), "id, name and picture: {a}");
    }
    let (status, u) = ask(&w, by, Method::GET, "/api/artists/lookup?name=%C3%9C", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{u}");
    let id = u["artist"].as_str().unwrap();
    assert_eq!(fact(&entity(&w, by, cratarr_library::ids::artist_number(id).unwrap()).await).0, "Ü", "opened by id");
}

/// ENT.13's server half: "Nothing by X here" comes from the server's state. Miguel Atwood-Ferguson, an artist here with no record of
/// his own and no kept list: his entity's sections empty, its state's words "Nothing by Miguel Atwood-Ferguson here" (the rules
/// crate's one rule, which the device and the page take too). Never the words over a filled list (SB5's pin). Red first: the page
/// worked the words out from its `looking` flags.
#[tokio::test]
async fn nothing_by_comes_from_the_artists_state() {
    let w = Whole::open_own("dc3a2-ent-13").await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    plant(&w, &by_id("Kelpe/Ex Ex", "Ex Ex", "Kelpe", None, 2));
    let cat = w.app.library.catalogue();
    let maf = cat.artist_apart("Miguel Atwood-Ferguson").unwrap();
    let v = entity(&w, by, maf).await;
    assert_eq!(v["state"]["words"], "Nothing by Miguel Atwood-Ferguson here", "{v}");
    assert!(v["sections"].as_array().is_some_and(Vec::is_empty));
    assert_eq!(cratarr_rules::names::nothing_by("Miguel Atwood-Ferguson", 0, 0).as_deref(), Some("Nothing by Miguel Atwood-Ferguson here"));
    assert_eq!(cratarr_rules::names::nothing_by("Miguel Atwood-Ferguson", 0, 3), None, "never over a filled list");
    let kelpe = cat.artist_of("Kelpe").unwrap().unwrap();
    assert_ne!(entity(&w, by, kelpe).await["state"]["words"], "Nothing by Kelpe here", "an artist with records here");
}

/// MATCH.10's L11 half (its L5 half, the right, is the records crate's `a_labels_right_and_identity_read_one_key`): a copy's labels
/// are one label by identity's key (`bare_key`), not by ASCII case: files naming "Warp" and "warp records" give the record one label,
/// its catalogue number with it. Red first: the served build kept the two apart (`eq_ignore_ascii_case`), so the record's labels
/// listed Warp twice.
#[tokio::test]
async fn a_copys_labels_are_one_by_identitys_key() {
    let w = Whole::open_own("dc3a2-match-10").await;
    let me = w.session("me");
    let files = record_files("AFX/Analord", "Analord 10", &[("albumartist", "AFX"), ("artist", "AFX"), ("label", "Warp"), ("label", "warp records"), ("catalognumber", "ANALORD10")], &vec![Vec::new(); 2]);
    plant(&w, &files);
    let v = view(&w, ("cookie", &me), &album(&w, "AFX/Analord")).await;
    let labels = v["properties"]["labels"]["value"].as_array().cloned().unwrap_or_default();
    assert_eq!(labels.len(), 1, "one label: {labels:?}");
    assert_eq!(labels[0]["catno"], "ANALORD10", "{labels:?}");
}

/// LVA.1 (the artist kind): every change an artist view shows is logged, one row an artist (its latest) at a rev above every rev
/// before, owed by triggers on the tables the view reads: a hand rename; a service's name kept (the same answer again: nothing); a
/// build crediting a new record; a reference kept; a forget (`deleted`); alice's heart and bob's Out, each for their own account alone.
/// Never a change an artist view shows with no row. Red first: no `artist` kind or area.
#[tokio::test]
async fn every_change_an_artist_shows_is_logged() {
    let w = Whole::open_own("dc3a2-lva-1").await;
    let _instance = Instance::set(&w).await;
    for name in ["alice", "bob"] {
        w.served.users.from_directory(name, false, None).unwrap();
    }
    let (me, alice, bob) = (w.session("me"), w.session("alice"), w.session("bob"));
    let root = ("cookie", me.as_str());
    plant(&w, &by_id("Kelpe/Ex Ex", "Ex Ex", "Kelpe", None, 2));
    let cat = w.app.library.catalogue();
    let kelpe = cat.artist_of("Kelpe").unwrap().unwrap();
    let ar = format!("ar-{kelpe}");
    let one = vec![(ar.clone(), "changed".to_string())];
    // A hand rename.
    let at = rev(&w);
    rename(&w, root, kelpe, "KELPE").await;
    assert_eq!(artist_rows(&w, root, at).await, one, "a rename");
    // A service's name kept; the same again logs nothing.
    let at = rev(&w);
    kept(&w, kelpe, Some("Kelpe"), 100);
    assert_eq!(artist_rows(&w, root, at).await, one, "a service's answer kept");
    let at = rev(&w);
    kept(&w, kelpe, Some("Kelpe"), 100);
    assert!(artist_rows(&w, root, at).await.is_empty(), "the same answer: nothing");
    // A build crediting a new record.
    let at = rev(&w);
    more(&w, &by_id("Kelpe/Fourth Ruin", "Fourth Ruin", "Kelpe", None, 2));
    assert_eq!(artist_rows(&w, root, at).await, one, "a new record credited");
    // A reference kept.
    let at = rev(&w);
    assert!(cat.set_reference(&ar, &Ref::new("discogs", "artist", "231"), "link").unwrap());
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    assert_eq!(artist_rows(&w, root, at).await, one, "a reference kept");
    // alice's heart, hers alone; bob's Out, his alone.
    let at = rev(&w);
    ask(&w, ("cookie", &alice), Method::POST, &format!("/api/artists/cratarr/favorite?id={ar}&on=true"), Value::Null).await;
    assert_eq!(artist_rows(&w, ("cookie", &alice), at).await, one, "alice's heart, for her");
    assert!(artist_rows(&w, ("cookie", &bob), at).await.is_empty(), "never told to bob");
    let at = rev(&w);
    ask(&w, ("cookie", &bob), Method::PUT, "/api/me/excluded-artists/kelpe", json!({ "name": "KELPE" })).await;
    assert_eq!(artist_rows(&w, ("cookie", &bob), at).await, one, "bob's Out, for him");
    assert!(artist_rows(&w, ("cookie", &alice), at).await.is_empty(), "never told to alice");
    // A forget (an artist bare: its last credit gone, RT01's path).
    let gone = cat.artist_apart("Fire").unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let at = rev(&w);
    cat.forget_quiet_artists(cratarr_store::app::moment::now_secs() + 3 * 86_400, &Default::default()).unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    assert_eq!(artist_rows(&w, root, at).await, [(format!("ar-{gone}"), "deleted".to_string())], "a forget");
}
