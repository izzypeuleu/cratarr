//! The relations run (0.18's REL, the owner's split of 2026-11-22 16:52), through the whole router: SCENARIOS-DC3 REL.2, REL.3, REL.6-REL.9;
//! SCENARIOS-NAMES NAMES.13's groups; MATCH.8 (f)'s related-artists half; SCENARIOS-LOOKUPS LK.D4 row 15 and LK.D7 row 24. An artist's
//! relations are facts with sources, on ids: read by its open's job (MusicBrainz's relations and ListenBrainz's similar artists by
//! every MusicBrainz id it holds, Discogs' facts by the Discogs id it holds), never on a GET, and shown to every account. The
//! stand-ins answer as each test's world says; anything else 404 (never a 599, which a turn counts as a source out of reach).

use cratarr_domain::ids::ArtistId;
use cratarr_domain::ids::AccountId;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
use crate::artists_dc3a2::{accounts, artist_rows, ask, by_id, holder, kept, more, rev};
use crate::artists_dc3a3::{artist_is, out, picks, songs_in};
use crate::artists_lookups::{asks_of, reads_job, scoped};
use crate::catalogue::records::Ref;
use crate::whole_router::Whole;

const NOEL: &str = "aaaa0000-0000-4000-8000-0000000b0203";
const MITCH: &str = "aaaa0000-0000-4000-8000-0000000b0204";
/// This file's own MusicBrainz ids (the looks' memory of what they could not hear is the process's, by id: an id another test's look
/// left unheard would wait its retry here).
const JH: &str = "aaaa0000-0000-4000-8000-0000000b0201";
const JHE: &str = "aaaa0000-0000-4000-8000-0000000b0202";
const SIGUR: &str = "aaaa0000-0000-4000-8000-0000000b0361";
const APHEX: &str = "aaaa0000-0000-4000-8000-0000000b0331";
const AFX: &str = "aaaa0000-0000-4000-8000-0000000b0332";
const RDJ: &str = "aaaa0000-0000-4000-8000-0000000b0330";
const CARIBOU: &str = "aaaa0000-0000-4000-8000-0000000b0321";
const NF1: &str = "aaaa0000-0000-4000-8000-0000000b0261";
const NF2: &str = "aaaa0000-0000-4000-8000-0000000b0262";
const TIDES: &str = "aaaa0000-0000-4000-8000-0000000b02a1";
const SHORE: &str = "aaaa0000-0000-4000-8000-0000000b02a2";
const DAY: i64 = 86_400;

/// What the stand-ins answer: MusicBrainz's artist by its id (its name, its artist relationships, its aliases; none: 404, asked and
/// none), ListenBrainz's similar artists by an id, Discogs' artist by its id (none: 404).
#[derive(Default)]
struct World {
    names: HashMap<String, String>,
    rels: HashMap<String, Option<Vec<Value>>>,
    aliases: HashMap<String, Vec<String>>,
    similar: HashMap<String, Vec<(String, String)>>,
    discogs: HashMap<String, Value>,
}

type Shared = Arc<Mutex<World>>;

fn answer(world: &Shared, q: &Asked) -> (u16, String) {
    let w = world.lock().unwrap();
    match (q.source, q.path.as_str()) {
        ("musicbrainz", p) if p.starts_with("/ws/2/artist/") && !p.contains("/release") => {
            let id = p.trim_start_matches("/ws/2/artist/").trim_end_matches('/');
            let name = w.names.get(id).cloned().unwrap_or_else(|| "Somebody".into());
            match w.rels.get(id) {
                Some(None) => (404, json!({ "error": "Not Found" }).to_string()),
                Some(Some(rels)) if q.query.contains("artist-rels") => {
                    let aliases: Vec<Value> = w.aliases.get(id).into_iter().flatten().map(|a| json!({ "name": a, "type": "Artist name" })).collect();
                    (200, json!({ "id": id, "name": name, "relations": rels, "aliases": aliases }).to_string())
                }
                _ => (200, json!({ "id": id, "name": name, "relations": [], "aliases": [] }).to_string()),
            }
        }
        ("musicbrainz", "/ws/2/release-group") => (200, json!({ "release-groups": [], "release-group-count": 0, "release-group-offset": 0 }).to_string()),
        ("listenbrainz", _) => {
            let found = w.similar.iter().find(|(id, _)| q.query.contains(id.as_str())).map(|(_, s)| s.clone()).unwrap_or_default();
            (200, Value::Array(found.into_iter().map(|(id, name)| json!({ "artist_mbid": id, "name": name, "score": 100 })).collect()).to_string())
        }
        ("discogs", p) if p.starts_with("/artists/") && !p.contains("/releases") => {
            let id = p.trim_start_matches("/artists/");
            w.discogs.get(id).map_or((404, json!({ "message": "Artist not found." }).to_string()), |v| (200, v.to_string()))
        }
        _ => (404, String::new()),
    }
}

/// The world's stand-ins, held for the test's length; MusicBrainz's web service theirs too.
async fn stand_ins(world: &Shared) -> StandIns {
    let at = world.clone();
    StandIns::set(Arc::new(move |q: &Asked| Some(answer(&at, q)))).await.with_musicbrainz_ws()
}

/// NAMES.3's records, by this file's ids: the person's "Rainbow Bridge" and "Both Sides Of The Sky", the group's "Are You Experienced?"
/// and "Electric Ladyland", every file "Jimi Hendrix", each beside its own id.
fn hendrix(w: &Whole) -> (i64, i64) {
    let person = [by_id("Jimi Hendrix/Rainbow Bridge", "Rainbow Bridge", "Jimi Hendrix", Some(JH), 3), by_id("Jimi Hendrix/Both Sides", "Both Sides Of The Sky", "Jimi Hendrix", Some(JH), 2)];
    let group = [by_id("Jimi Hendrix/Are You Experienced", "Are You Experienced?", "Jimi Hendrix", Some(JHE), 4), by_id("Jimi Hendrix/Electric Ladyland", "Electric Ladyland", "Jimi Hendrix", Some(JHE), 3)];
    crate::credits_dc3a::plant(w, &[person.concat(), group.concat()].concat());
    (holder(w, JH), holder(w, JHE))
}

/// MusicBrainz's artist relationship, as its lookup writes one.
fn mb_rel(kind: &str, direction: &str, id: &str, name: &str, ended: bool) -> Value {
    json!({ "type": kind, "direction": direction, "ended": ended, "target-type": "artist", "artist": { "id": id, "name": name } })
}

/// Discogs' artist answer.
fn dc_artist(id: u64, name: &str, real: &str, members: &[(u64, &str, bool)], aliases: &[(u64, &str)], groups: &[(u64, &str)]) -> Value {
    let people = |l: &[(u64, &str, bool)]| -> Vec<Value> { l.iter().map(|(i, n, a)| json!({ "id": i, "name": n, "active": a, "resource_url": format!("https://api.discogs.com/artists/{i}") })).collect() };
    json!({
        "id": id, "name": name, "realname": real, "profile": format!("{name}, on Discogs."), "uri": format!("https://www.discogs.com/artist/{id}"),
        "members": people(members),
        "aliases": aliases.iter().map(|(i, n)| json!({ "id": i, "name": n })).collect::<Vec<_>>(),
        "groups": people(&groups.iter().map(|(i, n)| (*i, *n, true)).collect::<Vec<_>>()),
        "namevariations": [], "urls": [],
    })
}

fn discogs_key(w: &Whole) {
    w.served.userdata.set_import_choice(cratarr_records::app::discogs::KEY, "abcdefgh12345678").unwrap();
    w.served.userdata.set_import_choice(cratarr_records::app::discogs::SECRET, "abcdefgh87654321").unwrap();
}

/// `by` opens `artist` (`POST /api/artists/open { artist }`) in route scope `n`: its answer, once the job it began (if any) has ended.
async fn open(w: &Whole, by: (&str, &str), artist: i64, n: u64) -> Value {
    let (status, v) = tokio::time::timeout(Duration::from_secs(5), scoped(w, by, Method::POST, "/api/artists/open", json!({ "artist": format!("ar-{artist}") }), n)).await.expect("an open answers at once");
    assert_eq!(status, StatusCode::OK, "ar-{artist}'s open: {v}");
    if let Some(task) = v["task"]["id"].as_u64() {
        for _ in 0..2000 {
            if reads_job(artist).is_some_and(|t| t.id == task && t.finished.is_some()) {
                return v;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("ar-{artist}'s reads never ended: {:?}", reads_job(artist));
    }
    v
}

/// The artist's relations as its view shows them (ENT.1's `relations`), for `by`: (kind, the artist here or "<source>:<id>", name,
/// past, by).
async fn relations(w: &Whole, by: (&str, &str), artist: i64) -> Vec<(String, String, String, bool, Vec<String>)> {
    let (status, v) = ask(w, by, Method::GET, &format!("/api/artists/ar-{artist}?from=library"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "ar-{artist}'s entity: {v}");
    v["properties"]["relations"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let x = &r["value"];
            let to = x["artist"].as_str().map(str::to_string).unwrap_or_else(|| format!("{}:{}", x["source"].as_str().unwrap_or_default(), x["id"].as_str().unwrap_or_default()));
            let by = r["by"].as_array().into_iter().flatten().filter_map(|b| b.as_str().map(str::to_string)).collect();
            (x["kind"].as_str().unwrap_or_default().to_string(), to, x["name"].as_str().unwrap_or_default().to_string(), x["past"] == true, by)
        })
        .collect()
}

fn rel(kind: &str, to: &str, name: &str, past: bool, by: &[&str]) -> (String, String, String, bool, Vec<String>) {
    (kind.into(), to.into(), name.into(), past, by.iter().map(|b| b.to_string()).collect())
}

/// The relation rows kept of `artist` (not its aliases): (kind, ref, source).
fn rows(w: &Whole, artist: i64) -> Vec<(String, String, String)> {
    let cat = w.app.library.catalogue();
    let db = cat.db_for_tests();
    let mut st = db.prepare("SELECT kind, ref, source FROM artist_relations WHERE artist = ?1 AND kind <> 'alias' ORDER BY kind, ref, source").unwrap();
    st.query_map([artist], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
}

/// The related artists' look of `mbid` kept as if read `days` ago (its re-read due after a month).
fn look_aged(w: &Whole, mbid: &str, days: i64) {
    let (at, json) = w.served.userdata.related_artists(mbid).unwrap().unwrap_or_else(|| panic!("{mbid}'s look kept"));
    w.served.userdata.set_related_artists(mbid, at - days * DAY, &json).unwrap();
}

/// `artist`'s Discogs facts kept as if read `days` ago.
fn discogs_aged(w: &Whole, artist: i64, days: i64) {
    let subject = format!("artist:ar-{artist}");
    let (at, facts) = w.served.userdata.discogs_facts(&subject).unwrap().unwrap_or_else(|| panic!("ar-{artist}'s Discogs facts kept"));
    w.served.userdata.set_discogs_facts(&subject, facts.as_deref(), at - days * DAY).unwrap();
}

/// The asks of `source` whose path is `path`.
fn asked(s: &StandIns, source: &str, path: &str) -> usize {
    s.asked().iter().filter(|a| a.source == source && a.path == path).count()
}

/// MusicBrainz's relations asks (an artist lookup with its artist relationships) of `mbid`.
fn rels_asked(s: &StandIns, mbid: &str) -> usize {
    s.asked().iter().filter(|a| a.source == "musicbrainz" && a.path == format!("/ws/2/artist/{mbid}") && a.query.contains("artist-rels")).count()
}

/// The Experience's world: MusicBrainz lists Jimi Hendrix, Noel Redding and Mitch Mitchell as its members; Discogs (`dc:202`) the
/// same three by their Discogs ids.
fn experience(world: &Shared) {
    let mut w = world.lock().unwrap();
    for (id, name) in [(JH, "Jimi Hendrix"), (JHE, "The Jimi Hendrix Experience"), (NOEL, "Noel Redding"), (MITCH, "Mitch Mitchell")] {
        w.names.insert(id.into(), name.into());
    }
    w.rels.insert(
        JHE.into(),
        Some(vec![mb_rel("member of band", "backward", JH, "Jimi Hendrix", false), mb_rel("member of band", "backward", NOEL, "Noel Redding", false), mb_rel("member of band", "backward", MITCH, "Mitch Mitchell", false)]),
    );
    w.rels.insert(JH.into(), Some(vec![mb_rel("member of band", "forward", JHE, "The Jimi Hendrix Experience", false)]));
    w.discogs.insert("202".into(), dc_artist(202, "The Jimi Hendrix Experience", "", &[(1001, "Jimi Hendrix", true), (1002, "Noel Redding", true), (1003, "Mitch Mitchell", true)], &[], &[]));
}

/// REL.2: relations are kept on ids, each with its sources, and follow the sources' changes. `ar-202` The Jimi Hendrix Experience
/// (`mb:jhe`, `dc:202`), `ar-201` Jimi Hendrix (`mb:jh`). (a) alice opens `ar-202`: its open's job reads MusicBrainz's relations and
/// Discogs': `ar-201` member of `ar-202` by [musicbrainz, discogs] (both resolve to `ar-201`), Noel Redding and Mitch Mitchell Listed,
/// one chip per source, never joined by the name; every account sees the same. A month on, the same answer: nothing written, nothing
/// told. (b) MusicBrainz no longer lists Mitch Mitchell: its relation goes, Discogs' stays; (c) Discogs' next read drops him too: none.
/// (d) MusicBrainz switched off: the kept relations stay and show. (e) MusicBrainz answers it has no such artist: its part of each
/// relation goes, Discogs' stays. Never a relation kept by a name key; a source's silence read as none; a relation flapping at each
/// read. Red first: no relation is kept.
#[tokio::test]
async fn relations_are_kept_on_ids_with_their_sources() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open_own_with_data("rel-2").await;
    let world: Shared = Default::default();
    experience(&world);
    let asks = stand_ins(&world).await;
    discogs_key(&w);
    let who = accounts(&w);
    let by = |n: usize| (who[n].1.0.as_str(), who[n].1.1.as_str());
    let (root, alice) = (by(0), by(1));
    let (jh, jhe) = hendrix(&w);
    kept(&w, jh, Some("Jimi Hendrix"), 1_000);
    kept(&w, jhe, Some("The Jimi Hendrix Experience"), 1_000);
    w.app.library.catalogue().set_reference(&format!("ar-{jhe}"), &Ref::new("discogs", "artist", "202"), "link").unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    // (a)
    open(&w, alice, jhe, 1).await;
    let h = format!("ar-{jh}");
    let n = |s: &str, id: &str| format!("{s}:{id}");
    let all = vec![
        rel("member", &h, "Jimi Hendrix", false, &["musicbrainz", "discogs"]),
        rel("member", &n("musicbrainz", MITCH), "Mitch Mitchell", false, &["musicbrainz"]),
        rel("member", &n("discogs", "1003"), "Mitch Mitchell", false, &["discogs"]),
        rel("member", &n("musicbrainz", NOEL), "Noel Redding", false, &["musicbrainz"]),
        rel("member", &n("discogs", "1002"), "Noel Redding", false, &["discogs"]),
    ];
    for (who, by) in [("root", root), ("alice", alice), ("bob", by(2)), ("carol", by(3)), ("the reading key", by(4))] {
        assert_eq!(relations(&w, by, jhe).await, all, "(a) {who} sees the relations kept, by their sources");
    }
    let kept_rows = rows(&w, jhe);
    assert_eq!(kept_rows.len(), 6, "(a) on ids, each source its own row: {kept_rows:?}");
    assert!(kept_rows.iter().all(|(_, r, _)| r.starts_with("musicbrainz:") || r.starts_with("discogs:")), "(a) never by a name key: {kept_rows:?}");
    // A month on, the same answer: nothing written, nothing told.
    look_aged(&w, JHE, 31);
    discogs_aged(&w, jhe, 31);
    let since = rev(&w);
    open(&w, alice, jhe, 2).await;
    assert_eq!(rels_asked(&asks, JHE), 2, "read again a month on: {:?}", asks.asked());
    assert_eq!(rows(&w, jhe), kept_rows, "the same answer keeps the same rows");
    assert!(!artist_rows(&w, root, since).await.contains(&(format!("ar-{jhe}"), "changed".to_string())), "the same answer tells nothing (no flapping)");
    // (b) MusicBrainz no longer lists Mitch Mitchell.
    world.lock().unwrap().rels.insert(JHE.into(), Some(vec![mb_rel("member of band", "backward", JH, "Jimi Hendrix", false), mb_rel("member of band", "backward", NOEL, "Noel Redding", false)]));
    look_aged(&w, JHE, 31);
    open(&w, alice, jhe, 3).await;
    let b = relations(&w, root, jhe).await;
    assert!(!b.contains(&all[1]) && b.contains(&all[2]), "(b) MusicBrainz's Mitch Mitchell goes, Discogs' stays: {b:?}");
    // (c) Discogs' next read drops him too.
    world.lock().unwrap().discogs.insert("202".into(), dc_artist(202, "The Jimi Hendrix Experience", "", &[(1001, "Jimi Hendrix", true), (1002, "Noel Redding", true)], &[], &[]));
    discogs_aged(&w, jhe, 31);
    open(&w, alice, jhe, 4).await;
    let c = relations(&w, root, jhe).await;
    assert!(c.iter().all(|r| r.2 != "Mitch Mitchell"), "(c) none: {c:?}");
    let now = vec![all[0].clone(), all[3].clone(), all[4].clone()];
    assert_eq!(c, now, "(c)");
    // (d) MusicBrainz switched off: kept, shown.
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::MUSICBRAINZ, false);
    look_aged(&w, JHE, 31);
    let before = rels_asked(&asks, JHE);
    open(&w, alice, jhe, 5).await;
    assert_eq!(rels_asked(&asks, JHE), before, "(d) switched off: MusicBrainz asked nothing");
    assert_eq!(relations(&w, root, jhe).await, now, "(d) the kept relations stay and show (T-NAMES-4)");
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::MUSICBRAINZ, was);
    // (e) MusicBrainz: no such artist.
    world.lock().unwrap().rels.insert(JHE.into(), None);
    look_aged(&w, JHE, 31);
    open(&w, alice, jhe, 6).await;
    assert_eq!(
        relations(&w, root, jhe).await,
        vec![rel("member", &h, "Jimi Hendrix", false, &["discogs"]), rel("member", &n("discogs", "1002"), "Noel Redding", false, &["discogs"])],
        "(e) asked, none: MusicBrainz's part of each relation goes, Discogs' stays"
    );
}

/// REL.3: a member resolved to an artist here. `ar-305` "Carlos Niño & Friends" (`dc:105`), whose Discogs members are "Carlos Niño"
/// (`dc:101`) and "Dexter Story" (`dc:106`); `ar-301` Carlos Niño, holding no Discogs id; `ar-307` "Niño Trio" (`dc:107`), whose
/// member is "Carlos Niño (2)" (`dc:102`). The open's job keeps each member Listed; each view resolves `dc:101` to `ar-301`, unsaved
/// (no reference kept on `ar-301` by a view's read); "(2)" stays Listed (A1.8, strict), as does Dexter Story; with a second
/// "Carlos Niño" here, `dc:101` stays Listed. Never a member resolved by a name two artists share; "Friends" a member; a reference kept
/// by a view's read. Red first: no member is kept.
#[tokio::test]
async fn a_member_is_the_artist_here_who_holds_their_reference() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open_own_with_data("rel-3").await;
    let world: Shared = Default::default();
    {
        let mut x = world.lock().unwrap();
        x.discogs.insert("105".into(), dc_artist(105, "Carlos Niño & Friends", "", &[(101, "Carlos Niño", true), (106, "Dexter Story", true)], &[], &[]));
        x.discogs.insert("107".into(), dc_artist(107, "Niño Trio", "", &[(102, "Carlos Niño (2)", true)], &[], &[]));
    }
    let _asks = stand_ins(&world).await;
    discogs_key(&w);
    let who = accounts(&w);
    let (root, alice) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[1].1.0.as_str(), who[1].1.1.as_str()));
    more(
        &w,
        &[
            by_id("Carlos Nino and Friends/Live", "Live at the Lodge", "Carlos Niño & Friends", None, 2),
            by_id("Carlos Nino/Flutes", "Flutes", "Carlos Niño", None, 2),
            by_id("Nino Trio/One", "One", "Niño Trio", None, 2),
        ]
        .concat(),
    );
    let cat = w.app.library.catalogue();
    let artist = |name: &str| cat.artist_of(name).unwrap().unwrap_or_else(|| panic!("{name} here"));
    let (friends, carlos, trio) = (artist("Carlos Niño & Friends"), artist("Carlos Niño"), artist("Niño Trio"));
    cat.set_reference(&format!("ar-{friends}"), &Ref::new("discogs", "artist", "105"), "link").unwrap();
    cat.set_reference(&format!("ar-{trio}"), &Ref::new("discogs", "artist", "107"), "link").unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    open(&w, alice, friends, 1).await;
    open(&w, alice, trio, 2).await;
    assert_eq!(rows(&w, friends), [("member".to_string(), "discogs:101".to_string(), "discogs".to_string()), ("member".into(), "discogs:106".into(), "discogs".into())], "kept Listed, on Discogs' ids");
    assert_eq!(
        relations(&w, alice, friends).await,
        vec![rel("member", &format!("ar-{carlos}"), "Carlos Niño", false, &["discogs"]), rel("member", "discogs:106", "Dexter Story", false, &["discogs"])],
        "the one Carlos Niño here, holding no Discogs id; Dexter Story Listed; no \"Friends\""
    );
    assert_eq!(relations(&w, root, trio).await, vec![rel("member", "discogs:102", "Carlos Niño", false, &["discogs"])], "\"(2)\": Listed, its mark kept");
    let held: Vec<String> = cat.references_of(&format!("ar-{carlos}")).unwrap().into_iter().filter(|(r, _)| r.source == "discogs").map(|(r, _)| r.value).collect();
    assert!(held.is_empty(), "no reference kept by a view's read: {held:?}");
    let other = cat.artist_apart("Carlos Niño").unwrap();
    assert_ne!(other, carlos);
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    assert_eq!(relations(&w, alice, friends).await[0], rel("member", "discogs:101", "Carlos Niño", false, &["discogs"]), "two of the name: Listed (X8)");
}

/// REL.6: performance names. `ar-331` Aphex Twin (`mb:aphex`, `dc:331`) and `ar-332` AFX (`mb:afx`); MusicBrainz: both "is person"
/// of Richard D. James (`mb:rdj`, no records here); Discogs: Aphex Twin's aliases AFX (`dc:332`) and Polygon Window (`dc:333`). bob's
/// Out on `ar-331`; alice's heart on `ar-332`. Then two artists, linked: Aphex Twin's "Also as" AFX (`ar-332`), Polygon Window and
/// Richard D. James Listed; each keeps its own records; search "afx" finds `ar-332` alone; bob's Out hides Aphex Twin's records, not
/// AFX's; alice's heart stays on AFX. Never AFX's records on Aphex Twin's page; AFX in Aphex Twin's search names; an Out or a heart
/// widening through the link. Red first: no relation is kept.
#[tokio::test]
async fn a_performance_name_is_a_linked_artist_of_its_own() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open_own_with_data("rel-6").await;
    let world: Shared = Default::default();
    {
        let mut x = world.lock().unwrap();
        for (id, name) in [(APHEX, "Aphex Twin"), (AFX, "AFX"), (RDJ, "Richard D. James")] {
            x.names.insert(id.into(), name.into());
        }
        x.rels.insert(APHEX.into(), Some(vec![mb_rel("is person", "forward", RDJ, "Richard D. James", false)]));
        x.rels.insert(AFX.into(), Some(vec![mb_rel("is person", "forward", RDJ, "Richard D. James", false)]));
        x.discogs.insert("331".into(), dc_artist(331, "Aphex Twin", "Richard David James", &[], &[(332, "AFX"), (333, "Polygon Window")], &[]));
    }
    let _asks = stand_ins(&world).await;
    discogs_key(&w);
    let who = accounts(&w);
    let by = |n: usize| (who[n].1.0.as_str(), who[n].1.1.as_str());
    let (root, alice, bob) = (by(0), by(1), by(2));
    more(&w, &[by_id("Aphex Twin/SAW", "Selected Ambient Works 85-92", "Aphex Twin", Some(APHEX), 2), by_id("AFX/Analord", "Analord 10", "AFX", Some(AFX), 2)].concat());
    let (aphex, afx) = (holder(&w, APHEX), holder(&w, AFX));
    let cat = w.app.library.catalogue();
    cat.set_reference(&format!("ar-{aphex}"), &Ref::new("discogs", "artist", "331"), "link").unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    w.served.userdata.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist, &[format!("ar-{afx}")], true).unwrap();
    out(&w, bob, &format!("ar-{aphex}"), "Aphex Twin").await;
    open(&w, alice, aphex, 1).await;
    open(&w, alice, afx, 2).await;
    let rdj = format!("musicbrainz:{RDJ}");
    assert_eq!(
        relations(&w, root, aphex).await,
        vec![
            rel("performance_name", &format!("ar-{afx}"), "AFX", false, &["discogs"]),
            rel("performance_name", "discogs:333", "Polygon Window", false, &["discogs"]),
            rel("performance_name", &rdj, "Richard D. James", false, &["musicbrainz"]),
        ],
        "Aphex Twin: Also as AFX here, Polygon Window and Richard D. James Listed"
    );
    assert_eq!(relations(&w, alice, afx).await, vec![rel("performance_name", &rdj, "Richard D. James", false, &["musicbrainz"])], "AFX: Richard D. James");
    assert!(cat.aliases_of(ArtistId::from_raw(aphex)).unwrap().iter().all(|a| a != "AFX"), "AFX never among Aphex Twin's names");
    let (found, _, _) = w.served.library.search("afx", (20, 0), (0, 0), (0, 0), None).unwrap();
    assert_eq!(found.iter().map(|a| a.id.clone()).collect::<Vec<_>>(), [format!("ar-{afx}")], "search \"afx\" finds AFX alone");
    let (aphex_songs, afx_songs) = (songs_in(&w, &["Aphex Twin/SAW"]), songs_in(&w, &["AFX/Analord"]));
    assert_eq!(picks(&w, root, &[artist_is("Aphex Twin")]).await, aphex_songs, "each keeps its own records");
    assert_eq!(picks(&w, bob, &[]).await, afx_songs, "bob's Out hides Aphex Twin's records, not AFX's");
    assert_eq!(w.served.userdata.starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist).unwrap().into_iter().collect::<Vec<_>>(), [format!("ar-{afx}")], "alice's heart stays on AFX alone");
}

/// REL.7: aliases are for search and matching only. `ar-321` Caribou (`mb:caribou`), MusicBrainz's alias "Dan Snaith"; `ar-202` The
/// Jimi Hendrix Experience, MusicBrainz's alias "Jimi Hendrix Experience"; two artists each holding "Kelly". After each open's job:
/// search "dan snaith" finds Caribou (the row named Caribou); a bare "Jimi Hendrix Experience" opens `ar-202`, "Jimi Hendrix" still
/// `ar-201`, "Kelly" none. Never an alias joining two artists; an alias two hold opening either; a credit moved by an alias; an alias
/// shown as the name. Red first: MusicBrainz's aliases are not kept.
#[tokio::test]
async fn an_alias_finds_and_never_joins() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open_own_with_data("rel-7").await;
    let world: Shared = Default::default();
    let (rowland, clarkson) = ("aaaa0000-0000-4000-8000-0000000b0901", "aaaa0000-0000-4000-8000-0000000b0902");
    experience(&world);
    {
        let mut x = world.lock().unwrap();
        x.names.insert(CARIBOU.into(), "Caribou".into());
        for id in [CARIBOU, rowland, clarkson] {
            x.rels.insert(id.into(), Some(Vec::new()));
        }
        x.aliases.insert(CARIBOU.into(), vec!["Dan Snaith".into()]);
        x.aliases.insert(JHE.into(), vec!["Jimi Hendrix Experience".into()]);
        x.aliases.insert(rowland.into(), vec!["Kelly".into()]);
        x.aliases.insert(clarkson.into(), vec!["Kelly".into()]);
    }
    let _asks = stand_ins(&world).await;
    let who = accounts(&w);
    let (root, alice) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[1].1.0.as_str(), who[1].1.1.as_str()));
    let (jh, jhe) = hendrix(&w);
    kept(&w, jh, Some("Jimi Hendrix"), 1_000);
    kept(&w, jhe, Some("The Jimi Hendrix Experience"), 1_000);
    more(
        &w,
        &[
            by_id("Caribou/Andorra", "Andorra", "Caribou", Some(CARIBOU), 2),
            by_id("Kelly Rowland/Simply Deep", "Simply Deep", "Kelly Rowland", Some(rowland), 2),
            by_id("Kelly Clarkson/Breakaway", "Breakaway", "Kelly Clarkson", Some(clarkson), 2),
        ]
        .concat(),
    );
    let cat = w.app.library.catalogue();
    let caribou = holder(&w, CARIBOU);
    let artists = cat.count_for_tests("SELECT count(*) FROM artists");
    for (n, a) in [caribou, jhe, jh, holder(&w, rowland), holder(&w, clarkson)].into_iter().enumerate() {
        open(&w, alice, a, n as u64 + 1).await;
    }
    assert!(cat.aliases_of(ArtistId::from_raw(caribou)).unwrap().contains(&"Dan Snaith".to_string()), "MusicBrainz's alias kept: {:?}", cat.aliases_of(ArtistId::from_raw(caribou)).unwrap());
    let (found, _, _) = w.served.library.search("dan snaith", (20, 0), (0, 0), (0, 0), None).unwrap();
    assert_eq!(found.iter().map(|a| (a.id.clone(), a.name.clone())).collect::<Vec<_>>(), [(format!("ar-{caribou}"), "Caribou".to_string())], "search finds the row named Caribou by its alias");
    let lookup = |name: &str| format!("/api/artists/lookup?name={}", name.replace(' ', "%20"));
    for (name, want) in [("Jimi Hendrix Experience", Some(jhe)), ("Jimi Hendrix", Some(jh)), ("Kelly", None)] {
        let (status, v) = ask(&w, root, Method::GET, &lookup(name), Value::Null).await;
        match want {
            Some(a) => assert_eq!((status, v["artist"].clone()), (StatusCode::OK, json!(format!("ar-{a}"))), "{name}: {v}"),
            None => assert!(v["artist"].is_null(), "{name}: an alias two artists hold opens neither: {v}"),
        }
    }
    assert_eq!(cat.count_for_tests("SELECT count(*) FROM artists"), artists, "no artist made or joined");
    assert_eq!(cat.count_for_tests("SELECT count(*) FROM artists WHERE merged_into IS NOT NULL"), 0, "never joined by an alias");
    assert_eq!(crate::artists_dc3a2::named(&w, caribou).0, "Caribou", "an alias never the name");
}

/// REL.8 (kind 2): stored relations show to every account; any account's open starts the Discogs lookup and MusicBrainz's and
/// ListenBrainz's, as a job, once while fresh. `ar-305` with relations and a real name kept from Discogs; `ar-361` Sigur Rós (`mb:sigur`,
/// `dc:361`), nothing read; Kelpe twice (no MusicBrainz or Discogs id; a namesake). (a) alice, carol, the reading key and root GET the
/// pages, the related artists and the Discogs facts of all three: `ar-305`'s Members and Real name for every one; nothing asked. (b)
/// alice's open answers at once (Discogs held) and its job reads Discogs once by `dc:361`, MusicBrainz's relations once by `mb:sigur`,
/// ListenBrainz once; the stream tells `ar-361`. (c) carol's open and root's ask nothing; every account sees the same. (d) Kelpe:
/// nobody's open asks anything of MusicBrainz's relations or Discogs. (e) a month on, Discogs switched off: bob's open asks Discogs
/// nothing; the stored stay. Red first: the Discogs GET asks under a GET and refuses users; the open reads neither.
#[tokio::test]
async fn stored_relations_show_to_all_and_any_accounts_open_asks_discogs() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open_own_with_data("rel-8").await;
    let world: Shared = Default::default();
    {
        let mut x = world.lock().unwrap();
        x.names.insert(SIGUR.into(), "Sigur Rós".into());
        x.rels.insert(SIGUR.into(), Some(vec![mb_rel("member of band", "backward", NOEL, "Jónsi", false)]));
        x.similar.insert(SIGUR.into(), vec![(TIDES.into(), "Amiina".into())]);
        x.discogs.insert("361".into(), dc_artist(361, "Sigur Rós", "", &[(3611, "Jónsi", true), (3612, "Georg Hólm", true)], &[], &[]));
    }
    let asks = stand_ins(&world).await;
    discogs_key(&w);
    let who = accounts(&w);
    let by = |n: usize| (who[n].1.0.as_str(), who[n].1.1.as_str());
    let (root, alice, bob, carol, key) = (by(0), by(1), by(2), by(3), by(4));
    more(
        &w,
        &[
            by_id("Carlos Nino and Friends/Live", "Live at the Lodge", "Carlos Niño & Friends", None, 2),
            by_id("Sigur Ros/Takk", "Takk...", "Sigur Rós", Some(SIGUR), 2),
            by_id("Kelpe/Fourth Hit", "Fourth Hit", "Kelpe", None, 2),
        ]
        .concat(),
    );
    let cat = w.app.library.catalogue();
    let friends = cat.artist_of("Carlos Niño & Friends").unwrap().expect("ar-305");
    let sigur = holder(&w, SIGUR);
    cat.set_reference(&format!("ar-{friends}"), &Ref::new("discogs", "artist", "105"), "link").unwrap();
    cat.set_reference(&format!("ar-{sigur}"), &Ref::new("discogs", "artist", "361"), "link").unwrap();
    let kelpe = cat.artist_of("Kelpe").unwrap().expect("Kelpe");
    let kelpe2 = cat.artist_apart("Kelpe").unwrap();
    // `ar-305`'s relations and facts, kept from Discogs before.
    cat.execute_for_tests(&format!("INSERT INTO artist_relations (artist, kind, ref, name, past, source, at) VALUES ({friends}, 'member', 'discogs:106', 'Dexter Story', 0, 'discogs', 1)"));
    let facts = json!({ "id": 105, "name": "Carlos Niño & Friends", "real_name": "Carlos Niño and friends", "profile": "", "aliases": [], "variations": [],
        "members": [{ "name": "Dexter Story", "active": true, "id": 106 }], "groups": [], "urls": [], "url": "https://www.discogs.com/artist/105" });
    w.served.userdata.set_discogs_facts(&format!("artist:ar-{friends}"), Some(&facts.to_string()), cratarr_store::app::moment::now_secs()).unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    // (a) Every GET, every account's: what is stored, nothing asked. (The runner is the process's: a job another test left keyed
    // `ar-<n>` may be there before; none may begin.)
    let jobs_before = reads_job(sigur).map(|t| t.id);
    let mut n = 100;
    for (who, by) in [("alice", alice), ("carol", carol), ("the reading key", key), ("root", root)] {
        for a in [friends, sigur, kelpe, kelpe2] {
            for path in [format!("/api/artists/ar-{a}?from=library"), format!("/api/artists/related?id=ar-{a}"), format!("/api/artists/discogs?id=ar-{a}&name=x")] {
                n += 1;
                let (status, v) = scoped(&w, by, Method::GET, &path, Value::Null, n).await;
                assert_eq!(status, StatusCode::OK, "(a) {who} {path}: {v}");
                let (inline, jobs) = asks_of(&asks.asked(), n);
                assert!(inline.is_empty() && jobs.is_empty(), "(a) {who} {path} asks nothing: {inline:?} {jobs:?}");
                if a == friends && path.contains("/discogs") {
                    assert_eq!((v["real_name"].as_str(), v["members"][0]["name"].as_str()), (Some("Carlos Niño and friends"), Some("Dexter Story")), "(a) {who} sees ar-305's Real name and Members: {v}");
                }
            }
        }
        assert_eq!(relations(&w, by, friends).await, vec![rel("member", "discogs:106", "Dexter Story", false, &["discogs"])], "(a) {who}: the stored relation");
    }
    assert_eq!(reads_job(sigur).map(|t| t.id), jobs_before, "(a) no read begun by a GET");
    // (b) alice's open answers at once; its job reads each once.
    let at = rev(&w);
    asks.hold("discogs");
    let (status, v) = tokio::time::timeout(Duration::from_secs(5), scoped(&w, alice, Method::POST, "/api/artists/open", json!({ "artist": format!("ar-{sigur}") }), 1)).await.expect("(b) the open answers before Discogs does");
    assert_eq!(status, StatusCode::OK, "(b) {v}");
    assert!(v["task"]["id"].is_u64(), "(b) its task: {v}");
    asks.let_go();
    crate::artists_lookups::reads_ended(sigur).await;
    let (inline, _) = asks_of(&asks.asked(), 1);
    assert!(inline.is_empty(), "(b) nothing asked in the open's handler: {inline:?}");
    assert_eq!(asked(&asks, "discogs", "/artists/361"), 1, "(b) Discogs once, by dc:361: {:?}", asks.asked());
    assert_eq!(rels_asked(&asks, SIGUR), 1, "(b) MusicBrainz's relations once, by mb:sigur");
    assert_eq!(asks.asked().iter().filter(|a| a.source == "listenbrainz" && a.query.contains(SIGUR)).count(), 1, "(b) ListenBrainz once");
    let shown = relations(&w, carol, sigur).await;
    assert!(shown.iter().any(|r| r.2 == "Georg Hólm") && shown.iter().any(|r| r.2 == "Jónsi"), "(b) kept: {shown:?}");
    let mut told = false;
    for _ in 0..500 {
        if artist_rows(&w, root, at).await.contains(&(format!("ar-{sigur}"), "changed".to_string())) {
            told = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(told, "(b) the stream tells ar-{sigur} (LVA.1)");
    // (c) carol's and root's opens ask nothing more; every account sees the same.
    let count = asks.asked().len();
    for (n, by) in [(2, carol), (3, root)] {
        let v = open(&w, by, sigur, n).await;
        assert!(v["task"].is_null(), "(c) fresh: nothing begun: {v}");
    }
    assert_eq!(asks.asked().len(), count, "(c) nothing asked while fresh");
    for by in [alice, root, key] {
        assert_eq!(relations(&w, by, sigur).await, shown, "(c) the same relations for every account");
        let (_, v) = ask(&w, by, Method::GET, &format!("/api/artists/discogs?id=ar-{sigur}&name=x"), Value::Null).await;
        assert_eq!(v["members"].as_array().map(Vec::len), Some(2), "(c) the same Members: {v}");
        let (_, v) = ask(&w, by, Method::GET, &format!("/api/artists/related?id=ar-{sigur}"), Value::Null).await;
        assert_eq!(v["artists"][0]["name"], "Amiina", "(c) the related artists kept: {v}");
    }
    // (d) Kelpe: nothing asked of MusicBrainz's relations or Discogs, by anyone.
    for (n, by) in [(4, alice), (5, carol), (6, root)] {
        for k in [kelpe, kelpe2] {
            open(&w, by, k, n).await;
            let (_, jobs) = asks_of(&asks.asked(), n);
            assert!(!jobs.iter().any(|a| a.starts_with("discogs ") || a.contains("artist-rels") || a.contains("Kelpe")), "(d) ar-{k}: {jobs:?}");
        }
    }
    // (e) A month on, Discogs switched off: bob's open asks it nothing; the stored stay.
    discogs_aged(&w, sigur, 31);
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
    let before = asks.count("discogs");
    open(&w, bob, sigur, 7).await;
    assert_eq!(asks.count("discogs"), before, "(e) switched off: Discogs asked nothing");
    assert_eq!(relations(&w, bob, sigur).await, shown, "(e) the stored relations stay and show");
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
}

/// REL.9 (kind 6), the artist route (LK.D7 row 24) and the album route beside it: the Discogs GETs keep and ask nothing, and answer
/// stored facts to every account. A had record with its Discogs facts kept a month ago; one with none; `ar-361` Sigur Rós (`mb:sigur`,
/// `dc:361`), nothing read; Kelpe. (a) alice, carol, the reading key and root GET each: 200 at once with what is stored (`{}` where
/// nothing is), nothing asked, no reference, fact or artist kept, no search by a name. (b) alice opens `ar-361`, its job reads Discogs
/// once by `dc:361`; each account's GET then answers the facts it stored. Never a refusal of a signed-in account; an administrator
/// answered more. Red first: the artist route is an administrator's and reads Discogs on the GET.
#[tokio::test]
async fn the_discogs_gets_keep_and_ask_nothing() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open_own_with_data("rel-9").await;
    let world: Shared = Default::default();
    {
        let mut x = world.lock().unwrap();
        x.names.insert(SIGUR.into(), "Sigur Rós".into());
        x.rels.insert(SIGUR.into(), Some(Vec::new()));
        x.discogs.insert("361".into(), dc_artist(361, "Sigur Rós", "", &[(3611, "Jónsi", true)], &[], &[]));
    }
    let asks = stand_ins(&world).await;
    discogs_key(&w);
    let who = accounts(&w);
    let by = |n: usize| (who[n].1.0.as_str(), who[n].1.1.as_str());
    let (root, alice, carol, key) = (by(0), by(1), by(3), by(4));
    more(
        &w,
        &[
            by_id("Aphex Twin/SAW", "Selected Ambient Works 85-92", "Aphex Twin", None, 2),
            by_id("Fire/Embers", "Embers", "Fire", None, 2),
            by_id("Sigur Ros/Takk", "Takk...", "Sigur Rós", Some(SIGUR), 2),
            by_id("Kelpe/Fourth Hit", "Fourth Hit", "Kelpe", None, 2),
        ]
        .concat(),
    );
    let (saw, embers) = (crate::credits_dc3a::album(&w, "Aphex Twin/SAW"), crate::credits_dc3a::album(&w, "Fire/Embers"));
    let saw_facts = json!({ "master": 331, "release": null, "year": 1992, "genres": ["Electronic"], "styles": ["Ambient", "IDM"], "labels": [], "credits": [], "url": null });
    let subject = format!("album:{saw}");
    w.served.userdata.set_discogs_facts(&subject, Some(&saw_facts.to_string()), cratarr_store::app::moment::now_secs() - 31 * DAY).unwrap();
    let cat = w.app.library.catalogue();
    let sigur = holder(&w, SIGUR);
    cat.set_reference(&format!("ar-{sigur}"), &Ref::new("discogs", "artist", "361"), "link").unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let counts = || {
        let c = w.app.library.catalogue();
        (
            c.count_for_tests("SELECT count(*) FROM \"references\""),
            c.count_for_tests("SELECT count(*) FROM artists"),
            w.served.userdata.discogs_facts_of("").unwrap().len(),
        )
    };
    let before = counts();
    let routes = [
        format!("/api/albums/cratarr/{saw}/discogs"),
        format!("/api/albums/cratarr/{embers}/discogs"),
        format!("/api/artists/discogs?name=Sigur%20R%C3%B3s&mbid={SIGUR}"),
        "/api/artists/discogs?name=Kelpe".to_string(),
    ];
    let mut root_answers = Vec::new();
    let mut n = 0;
    for (who, by) in [("root", root), ("alice", alice), ("carol", carol), ("the reading key", key)] {
        let mut answers = Vec::new();
        for path in &routes {
            n += 1;
            let (status, v) = tokio::time::timeout(Duration::from_secs(5), scoped(&w, by, Method::GET, path, Value::Null, n)).await.expect("(a) at once");
            assert_eq!(status, StatusCode::OK, "(a) {who} {path}: every account answered: {v}");
            let (inline, jobs) = asks_of(&asks.asked(), n);
            assert!(inline.is_empty() && jobs.is_empty(), "(a) {who} {path} asks nothing: {inline:?} {jobs:?}");
            answers.push(v);
        }
        assert_eq!(answers[2], json!({}), "(a) {who}: nothing kept of ar-361");
        assert_eq!(answers[3], json!({}), "(a) {who}: Kelpe, nothing, no search");
        if root_answers.is_empty() {
            root_answers = answers;
        } else {
            assert_eq!(answers, root_answers, "(a) {who} answered as root is");
        }
    }
    assert!(asks.asked().is_empty(), "(a) nothing asked: {:?}", asks.asked());
    assert_eq!(counts(), before, "(a) nothing kept by a GET");
    // (b) The open's job reads; each account's GET answers what it stored.
    open(&w, alice, sigur, 99).await;
    assert_eq!(asked(&asks, "discogs", "/artists/361"), 1, "(b) Discogs once, by dc:361");
    for (who, by) in [("root", root), ("carol", carol), ("the reading key", key)] {
        let (status, v) = ask(&w, by, Method::GET, &routes[2], Value::Null).await;
        assert_eq!((status, v["members"][0]["name"].as_str()), (StatusCode::OK, Some("Jónsi")), "(b) {who}: {v}");
    }
}

/// NAMES.13's groups: an Out never widens to its groups. Jimi Hendrix (`ar-201`) and The Jimi Hendrix Experience (`ar-202`), REL linking
/// the person as a member of the group (their opens' jobs, MusicBrainz's relations). bob's "Jimi Hendrix" leaves out `ar-201`'s
/// records alone; carol's new "Jimi Hendrix" too, no entry added for her. Never an Out of an artist widening to its groups by REL's
/// membership. Red first: no relation is kept, so the link is never made.
#[tokio::test]
async fn an_out_never_widens_to_its_groups() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open_own_with_data("names-13-groups").await;
    let world: Shared = Default::default();
    experience(&world);
    let _asks = stand_ins(&world).await;
    let who = accounts(&w);
    let by = |n: usize| (who[n].1.0.as_str(), who[n].1.1.as_str());
    let (root, bob, carol) = (by(0), by(2), by(3));
    let (jh, jhe) = hendrix(&w);
    kept(&w, jh, Some("Jimi Hendrix"), 1_000);
    kept(&w, jhe, Some("The Jimi Hendrix Experience"), 1_000);
    out(&w, bob, "jimi hendrix", "Jimi Hendrix").await;
    open(&w, root, jh, 1).await;
    open(&w, root, jhe, 2).await;
    assert_eq!(relations(&w, root, jh).await, vec![rel("member_of", &format!("ar-{jhe}"), "The Jimi Hendrix Experience", false, &["musicbrainz"])], "REL links the person to the group");
    assert!(relations(&w, root, jhe).await.contains(&rel("member", &format!("ar-{jh}"), "Jimi Hendrix", false, &["musicbrainz"])), "and the group to the person");
    let group = songs_in(&w, &["Jimi Hendrix/Are You Experienced", "Jimi Hendrix/Electric Ladyland"]);
    assert_eq!(picks(&w, bob, &[]).await, group, "bob's Out of Jimi Hendrix doesn't widen to the group");
    let put = out(&w, carol, "jimi hendrix", "Jimi Hendrix").await;
    assert_eq!(put["result"]["key"], format!("ar-{jh}"), "carol's entry is the person's: {put}");
    assert_eq!(picks(&w, carol, &[]).await, group, "carol's covers ar-201's records only");
    assert_eq!(crate::artists_dc3a3::listed(&w, carol).await, [(format!("ar-{jh}"), "Jimi Hendrix".to_string())], "no entry added for her");
}

/// MATCH.8 (f)'s related half: after a join the related read asks by both ids and gives one list. `ar-261` (`mb:261`) and `ar-262`
/// (`mb:262`), joined; ListenBrainz lists Tides and `mb:262` itself for `mb:261`, Tides and Shore for `mb:262`. The open's job asks
/// ListenBrainz and MusicBrainz's relations by both; `GET /api/artists/related` answers one list, Tides once, never the artist's own.
/// Red first: the related read asks by the first id alone, on the GET.
#[tokio::test]
async fn related_artists_are_read_by_every_id_held() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open_own_with_data("match-8f-related").await;
    let world: Shared = Default::default();
    {
        let mut x = world.lock().unwrap();
        x.rels.insert(NF1.into(), Some(Vec::new()));
        x.rels.insert(NF2.into(), Some(Vec::new()));
        x.similar.insert(NF1.into(), vec![(TIDES.into(), "Tides".into()), (NF2.into(), "The Night Ferry Band".into())]);
        x.similar.insert(NF2.into(), vec![(TIDES.into(), "Tides".into()), (SHORE.into(), "Shore".into())]);
    }
    let asks = stand_ins(&world).await;
    let who = accounts(&w);
    let (root, alice) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[1].1.0.as_str(), who[1].1.1.as_str()));
    more(&w, &[by_id("Night Ferry Band/Wake", "Wake Live", "Night Ferry Band", Some(NF1), 2), by_id("The Night Ferry Band/Shore", "Shore Live", "The Night Ferry Band", Some(NF2), 2)].concat());
    let (a, b) = (holder(&w, NF1), holder(&w, NF2));
    let (status, v) = ask(&w, root, Method::POST, &format!("/api/artists/ar-{b}/join"), json!({ "into": format!("ar-{a}") })).await;
    assert_eq!(status, StatusCode::OK, "the join: {v}");
    let (status, v) = scoped(&w, alice, Method::GET, &format!("/api/artists/related?id=ar-{a}"), Value::Null, 1).await;
    assert_eq!((status, v["looking"].clone()), (StatusCode::OK, json!(false)), "LK.D4 row 15: the GET begins no look: {v}");
    let (inline, jobs) = asks_of(&asks.asked(), 1);
    assert!(inline.is_empty() && jobs.is_empty(), "the GET asks nothing: {inline:?} {jobs:?}");
    open(&w, alice, a, 2).await;
    for id in [NF1, NF2] {
        assert_eq!(asks.asked().iter().filter(|q| q.source == "listenbrainz" && q.query.contains(id)).count(), 1, "ListenBrainz by {id}: {:?}", asks.asked());
        assert_eq!(rels_asked(&asks, id), 1, "MusicBrainz's relations by {id}");
    }
    let (status, v) = ask(&w, alice, Method::GET, &format!("/api/artists/related?id=ar-{a}"), Value::Null).await;
    let mut names: Vec<&str> = v["artists"].as_array().into_iter().flatten().filter_map(|r| r["name"].as_str()).collect();
    names.sort_unstable();
    assert_eq!((status, names), (StatusCode::OK, vec!["Shore", "Tides"]), "one list, none twice, never its own: {v}");
}

/// 0.18.11's regression (the owner, 2026-12-07: Susumu Yokota's In and Also as gone): an artist's Discogs facts kept before its
/// relations were kept on Discogs' ids (their groups, members and aliases as names alone, no id among them) are read again by its
/// next open, once, by the Discogs id it holds, and its relations kept on ids; the open after asks nothing. `ar-…` Susumu Yokota
/// (`dc:368`), its facts kept today in the old shape: Mantaray a group, Prism an alias, by name. Red first: those facts stood a
/// month, so the open read nothing and the artist showed no relations, its page no In or Also as.
#[tokio::test]
async fn facts_kept_before_relations_on_ids_are_read_again_by_the_next_open() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open_own_with_data("rel-heal").await;
    let world: Shared = Default::default();
    world.lock().unwrap().discogs.insert("368".into(), dc_artist(368, "Susumu Yokota", "横田 進", &[], &[(3681, "Prism")], &[(3682, "Mantaray")]));
    let asks = stand_ins(&world).await;
    discogs_key(&w);
    let who = accounts(&w);
    let alice = (who[1].1.0.as_str(), who[1].1.1.as_str());
    more(&w, &by_id("Susumu Yokota/Sakura", "Sakura", "Susumu Yokota", None, 2));
    let cat = w.app.library.catalogue();
    let yokota = cat.artist_of("Susumu Yokota").unwrap().expect("Susumu Yokota");
    cat.set_reference(&format!("ar-{yokota}"), &Ref::new("discogs", "artist", "368"), "link").unwrap();
    let old = json!({ "id": 368, "name": "Susumu Yokota", "real_name": "横田 進", "profile": "", "aliases": ["Prism"], "variations": [],
        "members": [], "groups": [{ "name": "Mantaray", "active": true }], "urls": [], "url": "https://www.discogs.com/artist/368" });
    w.served.userdata.set_discogs_facts(&format!("artist:ar-{yokota}"), Some(&old.to_string()), cratarr_store::app::moment::now_secs()).unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    assert!(relations(&w, alice, yokota).await.is_empty(), "before: the old facts keep no relation");
    open(&w, alice, yokota, 1).await;
    assert_eq!(asked(&asks, "discogs", "/artists/368"), 1, "read again once, by dc:368: {:?}", asks.asked());
    let shown = relations(&w, alice, yokota).await;
    assert!(shown.iter().any(|r| r.0 == "member_of" && r.2 == "Mantaray"), "In: Mantaray, on its id: {shown:?}");
    assert!(shown.iter().any(|r| r.0 == "performance_name" && r.2 == "Prism"), "Also as: Prism, on its id: {shown:?}");
    let count = asks.count("discogs");
    open(&w, alice, yokota, 2).await;
    assert_eq!(asks.count("discogs"), count, "the facts read on ids stand: the next open asks nothing");
}
