//! DC3a 3a-3, joins, the hand split, Out by artist, aliases and the step, through the whole router (TS item 5's in-process harness):
//! SCENARIOS-NAMES NAMES.11's DC3 half, NAMES.13, NAMES.16, NAMES.17; SCENARIOS-DC3 MATCH.2, .3, .8, .9, .11, .12, ENT.5, .10, .11,
//! F54.7, LVA.1-.3, .5, .6, MORE.1; SCENARIOS-CRED CRED.12 (c), CRED.26's artist-credit Then. Out everywhere is kept by artist and
//! shown by name; the crates' facts credit each track's artists by the catalogue's ids, each by its one name.

use cratarr_domain::ids::ArtistId;
use cratarr_domain::ids::FolderKey;
use cratarr_domain::ids::AccountId;
use std::sync::{Arc, Mutex};

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use cratarr_store::app::reach::stand_ins::StandIns;
use crate::artists_dc3a2::{MC, MCJ, SAL_DE, SAL_KR, accounts, ask, by_id, hendrix, holder, kept, more, musicbrainz, named, rename, rev, until};
use crate::credits_dc3a::{album, plant};
use crate::whole_router::Whole;

/// 0.18's step on an install with nothing of 0.17's to carry, as every server's first start runs it: what lets a build resolve an
/// Out entry by a name (T-NAMES-8) from then on.
pub(crate) fn stepped(w: &Whole) {
    w.app.library.catalogue().step_018_names(&|| Ok(())).unwrap();
    crate::app::core::artists::step_018_artists(&w.served).unwrap();
}

/// "Artist is `name`", a crate's condition.
pub(crate) fn artist_is(name: &str) -> Value {
    json!({ "axis": "artist", "value": { "kind": "any_of", "values": [name] } })
}

/// What `by`'s crate of these conditions picks of Cratarr's own library, each song's id: what "Out everywhere" leaves out of `by`'s
/// crates (decision 0024 as amended 2026-10-19, decision 0083), and what the conditions take. A crate `by` keeps, read and let go
/// again: the builder's preview of a draft answers its conditions alone, never the account's Out.
pub(crate) async fn picks(w: &Whole, by: (&str, &str), conditions: &[Value]) -> Vec<String> {
    let (status, made) = ask(w, by, Method::POST, "/api/crates", json!({ "name": "Picks", "conditions": conditions })).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let id = made["id"].as_str().expect("the crate's id").to_string();
    let (status, v) = ask(w, by, Method::GET, &format!("/api/crates/{}/rows?source=cratarr&limit=500", urlencoding(&id)), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let (status, gone) = ask(w, by, Method::DELETE, &format!("/api/crates/{}", urlencoding(&id)), Value::Null).await;
    assert!(status.is_success(), "{gone}");
    let mut ids: Vec<String> = v["rows"].as_array().into_iter().flatten().filter_map(|r| r["id"].as_str().map(str::to_string)).collect();
    ids.sort();
    ids
}

/// The crates' Artist filter's values, as the builder offers them of Cratarr's own library.
pub(crate) async fn offered(w: &Whole, by: (&str, &str)) -> Vec<String> {
    let (status, v) = ask(w, by, Method::GET, "/api/crates/axes?source=cratarr", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let axes = v.as_array().cloned().unwrap_or_default();
    let artist = axes.iter().find(|a| a["key"] == "artist").cloned().unwrap_or(Value::Null);
    artist["values"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

/// `by` puts `name` out everywhere (`key` the path's: a name's, or an artist's id as a page or chip sends it).
pub(crate) async fn out(w: &Whole, by: (&str, &str), key: &str, name: &str) -> Value {
    let (status, v) = ask(w, by, Method::PUT, &format!("/api/me/excluded-artists/{}", urlencoding(key)), json!({ "name": name })).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v
}

/// `by` takes the entry of `key` off the list.
pub(crate) async fn back(w: &Whole, by: (&str, &str), key: &str) -> Value {
    let (status, v) = ask(w, by, Method::DELETE, &format!("/api/me/excluded-artists/{}", urlencoding(key)), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v
}

fn urlencoding(s: &str) -> String {
    s.replace('%', "%25").replace(' ', "%20").replace('&', "%26").replace('/', "%2F")
}

/// `by`'s Out list as Settings shows it: (key, name).
pub(crate) async fn listed(w: &Whole, by: (&str, &str)) -> Vec<(String, String)> {
    let (status, v) = ask(w, by, Method::GET, "/api/me/excluded-artists", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let mut rows: Vec<(String, String)> = v.as_array().into_iter().flatten().map(|a| (a["key"].as_str().unwrap_or_default().to_string(), a["name"].as_str().unwrap_or_default().to_string())).collect();
    rows.sort();
    rows
}

/// The served songs of the records in `dirs`, by id, sorted.
pub(crate) fn songs_in(w: &Whole, dirs: &[&str]) -> Vec<String> {
    let albums: Vec<String> = dirs.iter().map(|d| album(w, d)).collect();
    let mut ids: Vec<String> = w.served.library.songs_of_albums(&albums).unwrap().into_iter().map(|s| s.id).collect();
    ids.sort();
    ids
}

/// A cover beside each record's files (before they are planted): Home's shelves show no record without one.
pub(crate) fn covered(w: &Whole, dirs: &[&str]) {
    for d in dirs {
        let dir = w.dir().join(d);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cover.jpg"), b"a picture").unwrap();
    }
}

/// `by`'s New for you (Home's shelf): the records it picks whole, by id.
pub(crate) async fn new_for(w: &Whole, by: (&str, &str)) -> Vec<String> {
    let (status, v) = ask(w, by, Method::GET, "/api/home/new", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v["albums"].as_array().into_iter().flatten().filter_map(|a| a["id"].as_str().map(str::to_string)).collect()
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// The Hendrix records' folders: the person's, then the group's.
const PERSON: [&str; 2] = ["Jimi Hendrix/Rainbow Bridge", "Jimi Hendrix/Both Sides"];
const GROUP: [&str; 2] = ["Jimi Hendrix/Are You Experienced", "Jimi Hendrix/Electric Ladyland"];

/// NAMES.11's DC3 half (OQ-NAMES-5 (a)): the crates' Artist filter and "Out everywhere" follow the one name. A track's credits are
/// its credited artists by id, each offered and matched by its one name: the filter offers "The Jimi Hendrix Experience" for "Are
/// You Experienced?"'s tracks and "Jimi Hendrix" for "Rainbow Bridge"'s; bob's entry for "Jimi Hendrix" leaves out `ar-201`'s tracks,
/// not `ar-202`'s; after a hand rename the filter follows at once. The device's player reads the same entries over the same credits.
/// Never one reader naming `ar-202` by its files' string while another names it by its one name. Red first: the filter offers the
/// files' "Jimi Hendrix" for every one of them, and bob's "Jimi Hendrix" hides all four records.
#[tokio::test]
async fn every_reader_follows_the_name_fact() {
    let w = Whole::open_own("dc3a3-names-11").await;
    let who = accounts(&w);
    let (root, bob) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[2].1.0.as_str(), who[2].1.1.as_str()));
    let (jh, jhe, _) = hendrix(&w, false);
    kept(&w, jh, Some("Jimi Hendrix"), 1_000);
    kept(&w, jhe, Some("The Jimi Hendrix Experience"), 1_000);
    let (person, group) = (songs_in(&w, &PERSON), songs_in(&w, &GROUP));
    let values = offered(&w, root).await;
    assert!(values.contains(&"Jimi Hendrix".to_string()) && values.contains(&"The Jimi Hendrix Experience".to_string()), "the one names offered: {values:?}");
    assert_eq!(picks(&w, root, &[artist_is("The Jimi Hendrix Experience")]).await, group, "the group's tracks by its one name");
    assert_eq!(picks(&w, root, &[artist_is("Jimi Hendrix")]).await, person, "the person's alone");
    let put = out(&w, bob, "jimi hendrix", "Jimi Hendrix").await;
    assert_eq!(put["result"]["key"], format!("ar-{jh}"), "kept by artist: {put}");
    assert_eq!(picks(&w, bob, &[]).await, group, "bob's Out of Jimi Hendrix leaves out ar-201's tracks, not ar-202's");
    assert_eq!(listed(&w, bob).await, [(format!("ar-{jh}"), "Jimi Hendrix".to_string())], "shown by name");
    let (status, renamed) = rename(&w, root, jhe, "Jimi Hendrix Experience").await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    let values = offered(&w, root).await;
    assert!(values.contains(&"Jimi Hendrix Experience".to_string()) && !values.contains(&"The Jimi Hendrix Experience".to_string()), "the rename followed at once: {values:?}");
    assert_eq!(picks(&w, root, &[artist_is("Jimi Hendrix Experience")]).await, group);
    // The device: bob's own list and the index's credits are the server's, by id.
    let own = w.app.crates.device_own("bob", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    assert_eq!(own.artists_out, [format!("ar-{jh}")], "the device reads the same entry");
    let libraries = w.app.library.index_libraries(&w.served);
    let (index, _) = cratarr_playing::app::device_index::whole_of(&w.served, &libraries, Some("bob")).unwrap();
    let facts = index.facts(None);
    let credited: Vec<&Vec<std::sync::Arc<str>>> = facts.iter().filter(|f| f.song().is_some_and(|s| person.contains(&s))).map(|f| &f.credits).collect();
    assert!(!credited.is_empty() && credited.iter().all(|c| **c == cratarr_rules::crates::word_list([format!("ar-{jh}")])), "the index credits by id: {credited:?}");
}

/// NAMES.17 (b), (d), (e) and the device (its (a) with the step, NAMES.16's part; its (c) with the join, MATCH.8): an Out entry is kept
/// by artist and shown by name. (b) root renames `ar-202` "Jimi Hendrix Experience": bob's entry reads so, its records stay hidden;
/// after Reset it reads "The Jimi Hendrix Experience" again and still hides them. (d) "Kelpe" added by name is the artist whose shown
/// name it is; an Out tapped on `ar-222`'s chip is `ar-222`'s, never its namesake's; removing "Jimi Hendrix" plays `ar-201`'s records
/// again. (e) "Low Tide Choir", no artist here: kept by name, and a record of that name arriving is hidden from the moment it shows.
/// Never a rename making a hidden record reappear; never an entry widening to an artist that merely shares its name. Red first: the
/// entries are loose name keys, matched against the files' credit text.
#[tokio::test]
async fn an_out_entry_follows_its_artist_through_a_rename_and_a_merge() {
    // (a), with UPG.2's rows: bob's 0.17 entries, by the files' credit text, resolved at the step: "Jimi Hendrix" to `ar-201`, and to
    // `ar-202` all of whose records it hid; "Salamanda" to both, shown with their numbers; "Björk" to Björk and Bjork, "The Orb" to
    // The Orb and Orb, all of whose records each hid; "Manitoba", which hid "Up in Flames" and not "Andorra", keeps hiding "Up in
    // Flames" alone, as its own list. Nothing bob hid shown to him; "Andorra" plays.
    {
        let w = Whole::open_own("dc3a3-names-17a").await;
        let who = accounts(&w);
        let bob = (who[2].1.0.as_str(), who[2].1.1.as_str());
        let (jh, jhe, _) = hendrix(&w, false);
        let caribou = "aaaa0000-0000-4000-8000-0000000a0321";
        more(
            &w,
            &[
                by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 1),
                by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 1),
                by_id("Björk/Debut", "Debut", "Björk", None, 1),
                by_id("Bjork/Post", "Post", "Bjork", None, 1),
                by_id("The Orb/Adventures", "Adventures", "The Orb", None, 1),
                by_id("Orb/U.F.Orb", "U.F.Orb", "Orb", None, 1),
                by_id("Caribou/Andorra", "Andorra", "Caribou", Some(caribou), 2),
                by_id("Caribou/Up in Flames", "Up in Flames", "Manitoba", Some(caribou), 2),
            ]
            .concat(),
        );
        as_in_017(&w, &[(jh, "Jimi Hendrix"), (jhe, "Jimi Hendrix")]);
        for name in ["Jimi Hendrix", "Salamanda", "Björk", "The Orb", "Manitoba"] {
            w.served.userdata.exclude_artist(&AccountId::from_raw("bob"), &cratarr_rules::excluded_artists::key(name), name).unwrap();
        }
        let hidden = songs_in(&w, &[PERSON[0], PERSON[1], GROUP[0], GROUP[1], "Salamanda/Our Lair", "Salamanda/Allez", "Björk/Debut", "Bjork/Post", "The Orb/Adventures", "Orb/U.F.Orb", "Caribou/Up in Flames"]);
        step(&w);
        let cat = w.app.library.catalogue();
        let id = |name: &str| format!("ar-{}", cat.artist_of(name).unwrap().unwrap_or_else(|| panic!("{name}")));
        let (sal_de, sal_kr) = (format!("ar-{}", holder(&w, SAL_DE)), format!("ar-{}", holder(&w, SAL_KR)));
        let keys: Vec<String> = listed(&w, bob).await.into_iter().map(|(k, _)| k).collect();
        let want = vec![format!("ar-{jh}"), format!("ar-{jhe}"), sal_de.clone(), sal_kr.clone(), id("Björk"), id("Bjork"), id("The Orb"), id("Orb"), cratarr_rules::excluded_artists::key("Manitoba")];
        assert_eq!(sorted(keys), sorted(want), "(a) each entry resolved to its artists, Manitoba kept as its own list");
        let names: Vec<(String, String)> = listed(&w, bob).await;
        let salamandas = sorted(names.iter().filter(|(k, _)| *k == sal_de || *k == sal_kr).map(|(_, n)| n.clone()).collect());
        assert_eq!(salamandas, ["Salamanda (1)", "Salamanda (2)"], "(a) two entries, shown with their numbers: {names:?}");
        let up = album(&w, "Caribou/Up in Flames");
        let (status, list) = ask(&w, bob, Method::GET, "/api/me/excluded-artists", Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        let manitoba = list.as_array().into_iter().flatten().find(|a| a["name"] == "Manitoba").cloned().unwrap_or(Value::Null);
        assert_eq!(manitoba["records"], json!([up]), "(a) Manitoba keeps hiding Up in Flames alone: {list}");
        let now = picks(&w, bob, &[]).await;
        let shown: Vec<String> = hidden.iter().filter(|s| now.contains(s)).cloned().collect();
        assert!(shown.is_empty(), "(a) nothing bob hid shown to him: {:?} out {:?}", credited_as(&w, &shown), w.served.userdata.excluded_artists(&AccountId::from_raw("bob")).unwrap());
        assert!(songs_in(&w, &["Caribou/Andorra"]).iter().all(|s| now.contains(s)), "(a) Andorra plays for bob");
    }
    let w = Whole::open_own("dc3a3-names-17").await;
    stepped(&w);
    let who = accounts(&w);
    let (root, bob) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[2].1.0.as_str(), who[2].1.1.as_str()));
    let (jh, jhe, _) = hendrix(&w, false);
    kept(&w, jh, Some("Jimi Hendrix"), 1_000);
    kept(&w, jhe, Some("The Jimi Hendrix Experience"), 1_000);
    more(&w, &[by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 2), by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 2), by_id("Kelpe/Fourth Hit", "Fourth Hit", "Kelpe", None, 2)].concat());
    let (sal_de, sal_kr) = (holder(&w, SAL_DE), holder(&w, SAL_KR));
    let kelpe = w.app.library.catalogue().artist_of("Kelpe").unwrap().expect("Kelpe");
    let (person, group) = (songs_in(&w, &PERSON), songs_in(&w, &GROUP));
    let (lair, allez, hit) = (songs_in(&w, &["Salamanda/Our Lair"]), songs_in(&w, &["Salamanda/Allez"]), songs_in(&w, &["Kelpe/Fourth Hit"]));
    out(&w, bob, "jimi hendrix", "Jimi Hendrix").await;
    out(&w, bob, "the jimi hendrix experience", "The Jimi Hendrix Experience").await;
    // (b) A rename and its Reset.
    assert_eq!(rename(&w, root, jhe, "Jimi Hendrix Experience").await.0, StatusCode::OK);
    assert!(listed(&w, bob).await.contains(&(format!("ar-{jhe}"), "Jimi Hendrix Experience".to_string())), "(b) the entry reads the new name: {:?}", listed(&w, bob).await);
    assert!(picks(&w, bob, &[]).await.iter().all(|s| !group.contains(s) && !person.contains(s)), "(b) still hidden");
    let (status, reset) = ask(&w, root, Method::DELETE, &format!("/api/artists/ar-{jhe}/name"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{reset}");
    assert!(listed(&w, bob).await.contains(&(format!("ar-{jhe}"), "The Jimi Hendrix Experience".to_string())), "(b) after Reset");
    assert!(picks(&w, bob, &[]).await.iter().all(|s| !group.contains(s)), "(b) still hidden after Reset");
    // (d) By name, by a chip, and taken off.
    let put = out(&w, bob, "kelpe", "Kelpe").await;
    assert_eq!(put["result"]["key"], format!("ar-{kelpe}"), "(d) Kelpe by name is the artist so named: {put}");
    let put = out(&w, bob, &format!("ar-{sal_kr}"), "Salamanda").await;
    assert_eq!(put["result"]["key"], format!("ar-{sal_kr}"), "(d) a chip's Out is that artist's: {put}");
    let now = picks(&w, bob, &[]).await;
    assert!(lair.iter().all(|s| now.contains(s)) && allez.iter().all(|s| !now.contains(s)) && hit.iter().all(|s| !now.contains(s)), "(d) Allez and Kelpe out, Our Lair plays");
    assert!(!listed(&w, bob).await.iter().any(|(k, _)| *k == format!("ar-{sal_de}")), "(d) never its namesake");
    back(&w, bob, &format!("ar-{jh}")).await;
    let now = picks(&w, bob, &[]).await;
    assert!(person.iter().all(|s| now.contains(s)), "(d) Jimi Hendrix's records play again");
    assert!(!listed(&w, bob).await.iter().any(|(k, _)| *k == format!("ar-{jh}")), "(d) taken off");
    // (e) A name no artist here has: kept by name; its record hidden from the moment it shows.
    let put = out(&w, bob, "low tide choir", "Low Tide Choir").await;
    assert_eq!(put["result"]["key"], cratarr_rules::excluded_artists::key("Low Tide Choir"), "(e) kept by name: {put}");
    more(&w, &by_id("Low Tide Choir/Shoals", "Shoals", "Low Tide Choir", None, 2));
    let shoals = songs_in(&w, &["Low Tide Choir/Shoals"]);
    let now = picks(&w, bob, &[]).await;
    assert!(shoals.iter().all(|s| !now.contains(s)), "(e) hidden from the moment it shows");
    // The device's player leaves out the same entries.
    let own = w.app.crates.device_own("bob", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    let mut device = own.artists_out.clone();
    device.sort();
    let mut server: Vec<String> = listed(&w, bob).await.into_iter().map(|(k, _)| k).collect();
    server.sort();
    assert_eq!(device, server, "the device reads the same entries");
    // (c) A merge, either way: bob's one entry on the artist that remains, every record of both hidden for him.
    for (name, reverse) in [("dc3a3-names-17c", false), ("dc3a3-names-17c2", true)] {
        let w = Whole::open_own(name).await;
        stepped(&w);
        let who = accounts(&w);
        let (root, bob) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[2].1.0.as_str(), who[2].1.1.as_str()));
        let (a, b) = night_ferry(&w);
        out(&w, bob, &format!("ar-{a}"), "Night Ferry Band").await;
        let (from, into) = if reverse { (a, b) } else { (b, a) };
        let (status, v) = join(&w, root, from, into).await;
        assert_eq!(status, StatusCode::OK, "(c) {v}");
        assert_eq!(listed(&w, bob).await.into_iter().map(|(k, _)| k).collect::<Vec<_>>(), [format!("ar-{into}")], "(c) one entry, on the artist that remains");
        let both = songs_in(&w, &["Night Ferry Band/Tides", "The Night Ferry Band/Wake"]);
        assert!(picks(&w, bob, &[]).await.iter().all(|s| !both.contains(s)), "(c) every record of both hidden for bob");
    }
}

/// NAMES.17 (e)'s resolution (T-NAMES-8; the note (a)): an entry naming no artist here matches by the name until an
/// artist of the name exists; after the build that makes it, the entry is that artist's, and with two of the name (two records of
/// one name, each beside its own MusicBrainz id) one entry each, each shown by its artist's name. Then each follows its artist: a
/// later rename keeps hiding, and the entry reads the new name. Never the entry left by name once its artists exist; never one of
/// the two left out of it. Red first: the entry stays a loose key for good.
#[tokio::test]
async fn an_out_entry_by_name_resolves_to_its_artists_after_a_build() {
    let w = Whole::open_own("dc3a3-names-17e").await;
    stepped(&w);
    let who = accounts(&w);
    let (root, bob) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[2].1.0.as_str(), who[2].1.1.as_str()));
    plant(&w, &by_id("Kelpe/Fourth Hit", "Fourth Hit", "Kelpe", None, 1));
    out(&w, bob, "night harbour", "Night Harbour").await;
    assert_eq!(listed(&w, bob).await, [(cratarr_rules::excluded_artists::key("Night Harbour"), "Night Harbour".to_string())], "by name while no artist has it");
    let (a, b) = ("aaaa0000-0000-4000-8000-0000000a2421", "aaaa0000-0000-4000-8000-0000000a2422");
    more(&w, &[by_id("Night Harbour/Tides", "Tides", "Night Harbour", Some(a), 2), by_id("Night Harbour/Swell", "Swell", "Night Harbour", Some(b), 2)].concat());
    let (first, second) = (holder(&w, a), holder(&w, b));
    assert_ne!(first, second, "two artists of the name");
    let keys: Vec<String> = listed(&w, bob).await.into_iter().map(|(k, _)| k).collect();
    assert_eq!(sorted(keys), sorted(vec![format!("ar-{first}"), format!("ar-{second}")]), "resolved to each artist of the name");
    let hidden = songs_in(&w, &["Night Harbour/Tides", "Night Harbour/Swell"]);
    assert!(picks(&w, bob, &[]).await.iter().all(|s| !hidden.contains(s)), "both hidden");
    assert_eq!(rename(&w, root, first, "Night Harbor").await.0, StatusCode::OK);
    assert!(picks(&w, bob, &[]).await.iter().all(|s| !hidden.contains(s)), "a rename keeps hiding");
    assert!(listed(&w, bob).await.contains(&(format!("ar-{first}"), "Night Harbor".to_string())), "shown by its name now");
}

/// F54.4 (3) through the router (its (4), R6's pairing, is the store's test of the name): the crates' Artist filter offers "Simon &
/// Garfunkel" and "Earth, Wind & Fire" from the catalogue's credits, each one artist; Out matches them by id. Never a credit string
/// cut: no "Simon", "Garfunkel" or "Earth" offered; an Out of Fire (`ar-313`) never hides "All 'N All". Red first: `credit_names`
/// cuts both lines at "&" and ",", and Out of "Fire" hides Earth, Wind & Fire's record by its cut.
#[tokio::test]
async fn no_credit_is_cut_on_a_bare_ampersand() {
    let w = Whole::open_own("dc3a3-f54-4").await;
    let who = accounts(&w);
    let (root, bob) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[2].1.0.as_str(), who[2].1.1.as_str()));
    plant(
        &w,
        &[
            by_id("Simon & Garfunkel/Bookends", "Bookends", "Simon & Garfunkel", Some("aaaa0000-0000-4000-8000-0000000a0311"), 2),
            by_id("Earth, Wind & Fire/All 'N All", "All 'N All", "Earth, Wind & Fire", Some("aaaa0000-0000-4000-8000-0000000a0312"), 2),
            by_id("Fire/Embers", "Embers", "Fire", None, 2),
        ]
        .concat(),
    );
    let values = offered(&w, root).await;
    for whole in ["Simon & Garfunkel", "Earth, Wind & Fire", "Fire"] {
        assert!(values.iter().any(|v| v == whole), "{whole} offered: {values:?}");
    }
    for part in ["Simon", "Garfunkel", "Earth", "Wind"] {
        assert!(!values.iter().any(|v| v == part), "never the cut part {part}: {values:?}");
    }
    let fire = w.app.library.catalogue().artist_of("Fire").unwrap().expect("Fire");
    out(&w, bob, &format!("ar-{fire}"), "Fire").await;
    let bobs = picks(&w, bob, &[]).await;
    let (embers, all_n_all) = (songs_in(&w, &["Fire/Embers"]), songs_in(&w, &["Earth, Wind & Fire/All 'N All"]));
    assert!(embers.iter().all(|s| !bobs.contains(s)), "Fire's own left out");
    assert!(all_n_all.iter().all(|s| bobs.contains(s)), "\"Fire\" never matches Earth, Wind & Fire");
    assert!(picks(&w, root, &[artist_is("Fire")]).await == embers, "Artist is Fire takes Fire's alone");
}

/// CRED.26's artist-credit Then, with F54.1 (s) (the split of 06:57: DC3a's half): a featured artist is a credited artist
/// of her tracks. Night Signals (Oda Brenn featured on 1 and 4, a joint credit on 3, 5 and 6, absent from 2) and her own record: bob's
/// Out of Oda Brenn (her chip, by id) leaves out every track crediting her, main or featuring, and her own; track 2 plays. The
/// crates' Artist filter offers her once and "Artist is Oda Brenn" takes those tracks; an artist seed of hers (Sounds like, radio's
/// artist) holds them; OpenSubsonic's `artists` names both by id. Never a featured artist missing from a track's credited artists for
/// Out, the filter, similarity or radio. Red first: an Out by her id names a key no track's credits hold.
#[tokio::test]
async fn a_featured_artist_is_a_tracks_credited_artist_everywhere() {
    use crate::credits_dc3c::{OB, RF_NS, night_signals};
    let w = Whole::open_own("dc3a3-cred-26").await;
    let who = accounts(&w);
    let (root, bob) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[2].1.0.as_str(), who[2].1.1.as_str()));
    let mut files = night_signals();
    files.extend(by_id("Oda Brenn/Low Light", "Low Light", "Oda Brenn", Some(OB), 2));
    plant(&w, &files);
    let (oda, rowan) = (holder(&w, OB), holder(&w, RF_NS));
    let ns = album(&w, "Rowan Fell/Night Signals");
    let songs = w.served.library.songs_of_albums(std::slice::from_ref(&ns)).unwrap();
    let on = |numbers: &[u32]| -> Vec<String> { sorted(songs.iter().filter(|s| s.track.is_some_and(|t| numbers.contains(&t))).map(|s| s.id.clone()).collect()) };
    let (hers, two, low) = (on(&[1, 3, 4, 5, 6]), on(&[2]), songs_in(&w, &["Oda Brenn/Low Light"]));
    // OpenSubsonic: the song's artists by id, both.
    let first = songs.iter().find(|s| s.track == Some(1)).expect("track 1");
    assert_eq!(first.artists.iter().map(|a| a.id.clone()).collect::<Vec<_>>(), [format!("ar-{rowan}"), format!("ar-{oda}")], "OpenSubsonic's artists by id");
    // The filter.
    let values = offered(&w, root).await;
    assert_eq!(values.iter().filter(|v| *v == "Oda Brenn").count(), 1, "offered once: {values:?}");
    let taken = picks(&w, root, &[artist_is("Oda Brenn")]).await;
    assert_eq!(taken, sorted([hers.clone(), low.clone()].concat()), "Artist is Oda Brenn takes every track crediting her");
    // Out, by her id.
    out(&w, bob, &format!("ar-{oda}"), "Oda Brenn").await;
    let bobs = picks(&w, bob, &[]).await;
    assert!(hers.iter().chain(&low).all(|s| !bobs.contains(s)), "bob's Out of her leaves out every track crediting her");
    assert!(two.iter().all(|s| bobs.contains(s)), "track 2 plays");
    // Similarity and radio: an artist seed of hers holds her tracks, featured ones too.
    let facts = w.app.library.catalogue().crate_facts_for_request().unwrap();
    let alike = cratarr_rules::crates::Alike::of(&facts, &std::collections::HashMap::new(), &std::collections::HashMap::new());
    let seeded: Vec<String> = sorted(alike.seed_places(&format!("ar-{oda}")).into_iter().filter_map(|i| facts[i].song()).collect());
    assert_eq!(seeded, sorted([hers, low].concat()), "an artist seed of hers holds every track crediting her");
}

/// An artist's name and key as 0.17 left them (the name it was born with), as a copy of 0.17's data holds them before 0.18's step:
/// what the step's `names` part starts from.
pub(crate) fn as_in_017(w: &Whole, named: &[(i64, &str)]) {
    let cat = w.app.library.catalogue();
    for (artist, name) in named {
        cat.as_named_for_tests(ArtistId::from_raw(*artist), name);
        // As 0.17's library served them too (a build now would work the names out again, as the step does).
        w.served.library.artist_named_for_tests(&format!("ar-{artist}"), name);
    }
    cat.facts_forgotten_for_tests();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
}

/// 0.18's step over what 0.17 kept, as main.rs runs its parts: `names` (the catalogue), then `artists` (the Out entries), each once;
/// its reports.
pub(crate) fn step(w: &Whole) -> (Option<crate::catalogue::step_018::FactsReport>, Option<Value>) {
    let names = w.app.library.catalogue().step_018_names(&|| Ok(())).unwrap();
    let artists = crate::app::core::artists::step_018_artists(&w.served).unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    (names, artists)
}

/// NAMES.16: the step part, names resolved at the upgrade, and its round (OQ-NAMES-7 (a)). 0.17's copy: the Hendrix artists both
/// "Jimi Hendrix", MusicBrainz's answers kept for them; the Melanie Charles and Salamanda pairs, none kept; Kelpe, no id. The step:
/// `ar-202` becomes "The Jimi Hendrix Experience", the others as they were for now; nothing asked; no credit moved; one change-log
/// row per artist renamed; its report lists each renamed artist (before and after) and the round's artists; cut off, it leaves
/// nothing half done; run again, nothing. The round: once, MusicBrainz asked for each artist of every name A2.1 split by id (both
/// Melanie Charles, both Salamandas) and no other; `ar-212` becomes "Melanie Charles & The Journey", `ar-211` is "Melanie Charles"
/// unnumbered; both Salamandas stay; run again, it asks nothing. Never the step asking a service; the round asking an artist outside
/// its list, or running twice. Red first: no step part (it does nothing), no round.
#[tokio::test]
async fn the_018_step_resolves_artists_names_once() {
    let w = Whole::open_own("dc3a3-names-16").await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    let names: Arc<Mutex<Vec<(String, Option<String>)>>> = Arc::new(Mutex::new(vec![
        (MC.to_string(), Some("Melanie Charles".to_string())),
        (MCJ.to_string(), Some("Melanie Charles & The Journey".to_string())),
        (SAL_DE.to_string(), Some("Salamanda".to_string())),
        (SAL_KR.to_string(), Some("Salamanda".to_string())),
    ]));
    let stand_ins = StandIns::set(Arc::new(musicbrainz(names.clone()))).await;
    let (jh, jhe, _) = hendrix(&w, false);
    kept(&w, jh, Some("Jimi Hendrix"), 1_000);
    kept(&w, jhe, Some("The Jimi Hendrix Experience"), 1_000);
    more(
        &w,
        &[
            by_id("Melanie Charles/Y'All", "Y'All Don't Really Care About Black Women", "Melanie Charles", Some(MC), 2),
            by_id("Melanie Charles/Green Shoes", "The Girl With The Green Shoes", "Melanie Charles", Some(MCJ), 2),
            by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 2),
            by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 2),
            by_id("Kelpe/Fourth Hit", "Fourth Hit", "Kelpe", None, 2),
        ]
        .concat(),
    );
    let (mc, mcj, sal_de, sal_kr) = (holder(&w, MC), holder(&w, MCJ), holder(&w, SAL_DE), holder(&w, SAL_KR));
    let cat = w.app.library.catalogue();
    let kelpe = cat.artist_of("Kelpe").unwrap().expect("Kelpe");
    as_in_017(&w, &[(jh, "Jimi Hendrix"), (jhe, "Jimi Hendrix")]);
    let credits_before = cat.count_for_tests("SELECT count(*) FROM record_artists");
    let at = rev(&w);
    assert!(cat.step_018_names(&|| anyhow::bail!("cut off")).is_err(), "cut off after its writes, before its mark");
    assert_eq!(named(&w, jhe).0, "Jimi Hendrix", "a part cut off leaves nothing");
    let (report, _) = step(&w);
    let report = report.expect("its first run");
    assert_eq!(stand_ins.count("musicbrainz"), 0, "the step asks no service");
    assert_eq!(named(&w, jhe).0, "The Jimi Hendrix Experience", "ar-202 by its kept answer");
    assert_eq!((named(&w, jh).0.as_str(), named(&w, mcj).0.as_str(), named(&w, mc).0.as_str()), ("Jimi Hendrix", "Melanie Charles", "Melanie Charles"), "the rest as they were, for now");
    assert_eq!(cat.count_for_tests("SELECT count(*) FROM record_artists"), credits_before, "no credit moved");
    assert_eq!(report.listed.get("renamed").cloned().unwrap_or_default(), [format!("ar-{jhe}: Jimi Hendrix -> The Jimi Hendrix Experience")], "{report:?}");
    let round = sorted(report.listed.get("round").cloned().unwrap_or_default());
    assert_eq!(round, sorted([mc, mcj, sal_de, sal_kr].map(|a| format!("ar-{a}")).to_vec()), "the round's artists: each of every name split by id, none whose answer is kept");
    assert_eq!(crate::artists_dc3a2::artist_rows(&w, by, at).await, [(format!("ar-{jhe}"), "changed".to_string())], "one row an artist renamed, no flood");
    assert!(cat.step_018_names(&|| Ok(())).unwrap().is_none(), "run again: nothing");
    // The round.
    assert_eq!(crate::app::core::artists::names_round(w.served.clone()).unwrap(), 4, "four reads begun");
    until("the round's reads", || named(&w, mcj).0 == "Melanie Charles & The Journey" && stand_ins.count("musicbrainz") >= 4).await;
    let asked = sorted(stand_ins.asked().iter().map(|q| q.path.clone()).collect());
    assert_eq!(asked, sorted([MC, MCJ, SAL_DE, SAL_KR].iter().map(|m| format!("/ws/2/artist/{m}")).collect()), "its list alone");
    until("Melanie Charles unnumbered", || !named(&w, mc).2).await;
    assert_eq!(named(&w, mc).0, "Melanie Charles");
    assert_eq!((named(&w, sal_de).0.as_str(), named(&w, sal_kr).0.as_str(), named(&w, kelpe).0.as_str()), ("Salamanda", "Salamanda", "Kelpe"));
    assert_eq!(crate::app::core::artists::names_round(w.served.clone()).unwrap(), 0, "once");
    drop(stand_ins);
}

/// NAMES.13: what is kept on an artist's id stays with it; what an Out hid stays hidden. 0.17: alice hearted `ar-202` (the group,
/// "Jimi Hendrix" then); bob's "Jimi Hendrix" hid all four Hendrix records by credit text, his "Melanie Charles" both of hers; carol
/// has none. The step: alice's heart stays on `ar-202` (the id half, a guard); bob's list holds his "Jimi Hendrix" (`ar-201`) and the
/// added "The Jimi Hendrix Experience" (`ar-202`), each by artist, and both Melanie Charles; the records stay hidden for him; the
/// report lists the entry added: the account, the entry that caused it, the artist and the records it keeps hidden; nothing added
/// for carol. The round names `ar-212` "Melanie Charles & The Journey": bob's entry reads so, still hiding. After the upgrade carol's
/// new "Jimi Hendrix" covers `ar-201`'s records alone. Never a record bob hid shown to him after the step or the round; a heart
/// moved by a name; an entry added for an account whose entries hid none. Red first: no step part (bob's entries stay loose keys).
#[tokio::test]
async fn an_out_entry_keeps_hiding_what_it_hid_across_the_upgrade() {
    let w = Whole::open_own("dc3a3-names-13").await;
    let who = accounts(&w);
    let (bob, carol) = ((who[2].1.0.as_str(), who[2].1.1.as_str()), (who[3].1.0.as_str(), who[3].1.1.as_str()));
    let (jh, jhe, _) = hendrix(&w, true);
    kept(&w, jh, Some("Jimi Hendrix"), 1_000);
    kept(&w, jhe, Some("The Jimi Hendrix Experience"), 1_000);
    more(&w, &[by_id("Melanie Charles/Y'All", "Y'All", "Melanie Charles", Some(MC), 2), by_id("Melanie Charles/Green Shoes", "The Girl With The Green Shoes", "Melanie Charles", Some(MCJ), 2)].concat());
    let (mc, mcj) = (holder(&w, MC), holder(&w, MCJ));
    as_in_017(&w, &[(jh, "Jimi Hendrix"), (jhe, "Jimi Hendrix")]);
    let ud = &w.served.userdata;
    ud.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist, &[format!("ar-{jhe}")], true).unwrap();
    for name in ["Jimi Hendrix", "Melanie Charles"] {
        ud.exclude_artist(&AccountId::from_raw("bob"), &cratarr_rules::excluded_artists::key(name), name).unwrap();
    }
    let hidden = songs_in(&w, &[PERSON[0], PERSON[1], GROUP[0], GROUP[1], "Melanie Charles/Y'All", "Melanie Charles/Green Shoes"]);
    let shown: Vec<String> = picks(&w, bob, &[]).await.into_iter().filter(|s| hidden.contains(s)).collect();
    assert!(shown.is_empty(), "0.17: bob's entries hide them by name: {:?} out {:?}", credited_as(&w, &shown), ud.excluded_artists(&AccountId::from_raw("bob")).unwrap());
    let (_, report) = step(&w);
    let report = report.expect("its first run");
    assert!(ud.starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist).unwrap().contains(&format!("ar-{jhe}")), "alice's heart stays on ar-202");
    let keys: Vec<String> = listed(&w, bob).await.into_iter().map(|(k, _)| k).collect();
    assert_eq!(sorted(keys), sorted([jh, jhe, mc, mcj].map(|a| format!("ar-{a}")).to_vec()), "bob's entries, each by artist");
    assert!(listed(&w, bob).await.contains(&(format!("ar-{jhe}"), "The Jimi Hendrix Experience".to_string())), "the group's entry added, by its name");
    assert!(picks(&w, bob, &[]).await.iter().all(|s| !hidden.contains(s)), "nothing hidden reappears after the step");
    let added = report["added"].as_array().cloned().unwrap_or_default();
    assert!(
        added.iter().any(|a| a["account"] == "bob" && a["entry"] == "Jimi Hendrix" && a["artist"] == format!("ar-{jhe}") && a["records"].as_array().is_some_and(|r| r.len() == 2)),
        "the report lists the group's entry: {report}"
    );
    assert!(listed(&w, carol).await.is_empty(), "nothing added for carol");
    // The round names ar-212 by MusicBrainz: bob's entry follows it, still hiding.
    w.app.library.catalogue().keep_artist_said(ArtistId::from_raw(mcj), "musicbrainz", Some("Melanie Charles & The Journey"), 2_000).unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    assert!(listed(&w, bob).await.contains(&(format!("ar-{mcj}"), "Melanie Charles & The Journey".to_string())), "the round's name on bob's entry");
    assert!(picks(&w, bob, &[]).await.iter().all(|s| !hidden.contains(s)), "nothing hidden reappears after the round");
    // After the upgrade: carol's Jimi Hendrix is the person's alone.
    out(&w, carol, "jimi hendrix", "Jimi Hendrix").await;
    let carols = picks(&w, carol, &[]).await;
    let (person, group) = (songs_in(&w, &PERSON), songs_in(&w, &GROUP));
    assert!(person.iter().all(|s| !carols.contains(s)) && group.iter().all(|s| carols.contains(s)), "carol's covers ar-201's records only");
    assert!(crate::app::core::artists::step_018_artists(&w.served).unwrap().is_none(), "run again: nothing");
}

/// F54.7 (kind 7; its crate condition's half the UPG run's, asserted here with the rest): what was kept on a compound or a
/// fragment. 0.17: `ar-303` "Carlos Niño & Miguel Atwood-Ferguson" (Chicago Waves' compound) with alice's heart and 25 plays; bob's
/// Out of that line hid Chicago Waves by its credit text; carol's Out of "Friends" hid Going Home (its artists list); alice's crate
/// "Artist is" that line held Chicago Waves' eleven tracks. The step (its crate condition: UPG.4's part): that condition keeps exactly
/// those eleven tracks, as its own list, reported, never widening to Flutes. The step:
/// alice's heart and plays stay on `ar-303`, kept known while they name it; bob's entry keeps hiding exactly Chicago Waves, kept as
/// its own list, shown by its line with its one record, and hides nothing new (Carlos Niño's "Flutes" plays for him), no entry for
/// either part; carol's "Friends" keeps hiding exactly Going Home, no "Friends" artist kept or made. Never a heart, a play or an Out
/// entry dropped; a heart moved to the parts; an entry widening to the parts' other records. Red first: no step part.
#[tokio::test]
async fn a_split_credits_holdings_are_kept_and_reported() {
    let w = Whole::open_own("dc3a3-f54-7").await;
    let who = accounts(&w);
    let (bob, carol) = ((who[2].1.0.as_str(), who[2].1.1.as_str()), (who[3].1.0.as_str(), who[3].1.1.as_str()));
    let cat = w.app.library.catalogue();
    let compound = cat.artist_apart("Carlos Niño & Miguel Atwood-Ferguson").unwrap();
    let mut files = crate::credits_dc3a::own_record("Carlos Niño/Flutes", "Flutes, Echoes, It's All Happening!", "Carlos Niño", 2);
    let mut tracks: Vec<Vec<(&str, &str)>> = vec![vec![("artist", "Carlos Niño")]; 10];
    tracks.push(vec![("artist", "Miguel Atwood-Ferguson")]);
    files.extend(crate::credits_dc3a::record_files("Carlos Niño/Chicago Waves", "Chicago Waves (IA11 Edition)", &[("albumartist", "Carlos Niño & Miguel Atwood-Ferguson")], &tracks));
    files.extend(crate::credits_dc3a::going_home(None));
    plant(&w, &files);
    let ud = &w.served.userdata;
    ud.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist, &[format!("ar-{compound}")], true).unwrap();
    for _ in 0..25 {
        ud.count_play(&AccountId::from_raw("alice"), ("tr-0", "0"), "al-0", &[format!("ar-{compound}")], 1_000).unwrap();
    }
    ud.exclude_artist(&AccountId::from_raw("bob"), &cratarr_rules::excluded_artists::key("Carlos Niño & Miguel Atwood-Ferguson"), "Carlos Niño & Miguel Atwood-Ferguson").unwrap();
    ud.exclude_artist(&AccountId::from_raw("carol"), &cratarr_rules::excluded_artists::key("Friends"), "Friends").unwrap();
    let (waves, flutes, home) = (songs_in(&w, &["Carlos Niño/Chicago Waves"]), songs_in(&w, &["Carlos Niño/Flutes"]), songs_in(&w, &["Carlos Niño/Going Home"]));
    // alice's crate, as 0.17's crates.json held it.
    let line = cratarr_rules::crates::Condition::new("artist", false, cratarr_rules::crates::Value::AnyOf { values: vec!["Carlos Niño & Miguel Atwood-Ferguson".into()] });
    let store = w.app.playlists.crate_stores().of(Some("alice")).unwrap();
    let waves_crate = store.save(None, "Waves", vec![line]).await.unwrap();
    let (_, report) = step(&w);
    let report = report.expect("its first run");
    let stores = crate::artists_upg::stores(&w).await.expect("the stores' parts");
    let alice = (who[1].1.0.as_str(), who[1].1.1.as_str());
    let (status, v) = ask(&w, alice, Method::GET, &format!("/api/crates/{waves_crate}/rows?source=cratarr&limit=500"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let held = sorted(v["rows"].as_array().into_iter().flatten().filter_map(|r| r["id"].as_str().map(str::to_string)).collect());
    assert_eq!((held.len(), held.clone()), (11, sorted(waves.clone())), "alice's condition keeps exactly Chicago Waves' eleven, never Flutes");
    let kept = store.list().await.unwrap().into_iter().find(|c| c.id == waves_crate).expect("kept");
    assert_eq!(serde_json::to_value(&kept.conditions[0].value).unwrap()["values"], json!([album(&w, "Carlos Niño/Chicago Waves")]), "as its own list");
    assert!(stores["crates"]["lists"].as_array().is_some_and(|l| l.iter().any(|r| r["crate"] == waves_crate)), "reported: {stores}");
    assert!(ud.starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist).unwrap().contains(&format!("ar-{compound}")), "the heart stays on ar-303");
    let plays = ud.get(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist, &[format!("ar-{compound}")]).unwrap().get(&format!("ar-{compound}")).map(|a| a.play_count);
    assert_eq!(plays, Some(25), "its plays stay");
    let gone = cat.forget_quiet_artists(cratarr_store::app::moment::now_secs() + 3 * 86_400, &ud.artists_named().unwrap()).unwrap();
    assert!(!gone.contains(&compound), "ar-303 known while the heart names it");
    let waves_album = album(&w, "Carlos Niño/Chicago Waves");
    let (status, list) = ask(&w, bob, Method::GET, "/api/me/excluded-artists", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let entries = list.as_array().cloned().unwrap_or_default();
    assert_eq!(entries.len(), 1, "no entry for either part: {list}");
    assert_eq!((entries[0]["name"].clone(), entries[0]["records"].clone()), (json!("Carlos Niño & Miguel Atwood-Ferguson"), json!([waves_album])), "kept as its own list: {list}");
    let picked = picks(&w, bob, &[]).await;
    let shown: Vec<String> = waves.iter().filter(|s| picked.contains(s)).cloned().collect();
    assert!(shown.is_empty(), "Chicago Waves still hidden for bob: {:?} out {:?}", credited_as(&w, &shown), ud.excluded_artists(&AccountId::from_raw("bob")).unwrap());
    assert!(flutes.iter().all(|s| picked.contains(s)), "Flutes still plays for him: nothing new hidden");
    let carols = picks(&w, carol, &[]).await;
    assert!(home.iter().all(|s| !carols.contains(s)), "Going Home still hidden for carol");
    assert_eq!(listed(&w, carol).await.len(), 1, "carol's one entry");
    assert!(cat.artist_of("Friends").unwrap().is_none(), "no Friends artist kept or made");
    assert_eq!(report["lists"].as_array().map(Vec::len), Some(2), "the report lists both entries kept as lists: {report}");
}

/// MATCH.2, with the aliases (`artist_relations`, kind `alias`, REL.1's shape): one page per person, two spellings of one id.
/// "Andorra" (files "Caribou" beside `mb:caribou`) and "Up in Flames" (files "Manitoba" beside the same id) are both `ar-321`'s own,
/// in the catalogue and the served library; `ar-321` is "Caribou" (MusicBrainz's kept name, NAMES.1), and "Up in Flames"' chip reads
/// so; "Manitoba", its files' other spelling beside its own id, is its alias: search "manitoba" finds it, a bare "Manitoba" opens it
/// (T-DC3-6). An alias two artists hold opens neither. Never two pages for one id, a page per spelling, or "Manitoba" made an artist
/// by the served build. Red first: the served build makes an artist of "Manitoba"'s new key.
#[tokio::test]
async fn another_spelling_of_an_id_is_an_alias() {
    let w = Whole::open_own("dc3a3-match-2").await;
    stepped(&w);
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    let caribou = "aaaa0000-0000-4000-8000-0000000a0321";
    plant(&w, &[by_id("Caribou/Andorra", "Andorra", "Caribou", Some(caribou), 3), by_id("Caribou/Up in Flames", "Up in Flames", "Manitoba", Some(caribou), 2)].concat());
    let ar = holder(&w, caribou);
    kept(&w, ar, Some("Caribou"), 1_000);
    let cat = w.app.library.catalogue();
    for dir in ["Caribou/Andorra", "Caribou/Up in Flames"] {
        let a = album(&w, dir);
        assert_eq!(cat.record_artists(crate::credits_dc3a::record(&a)).unwrap(), [ar], "{dir}: ar-321's own in the catalogue");
        let served = w.served.library.album(&a).unwrap().unwrap_or_else(|| panic!("{dir} served"));
        assert_eq!(served.artists.iter().map(|r| (r.id.clone(), r.name.clone())).collect::<Vec<_>>(), [(format!("ar-{ar}"), "Caribou".to_string())], "{dir}: its chip reads Caribou");
    }
    assert_eq!(named(&w, ar).0, "Caribou");
    assert_eq!(cat.count_for_tests("SELECT count(*) FROM artists WHERE lower(name) = 'manitoba'"), 0, "no artist made of the other spelling");
    assert!(!w.served.library.album_artists_index().unwrap().iter().any(|a| a.name == "Manitoba"), "no served artist row Manitoba");
    assert_eq!(cat.aliases_of(ArtistId::from_raw(ar)).unwrap(), ["Manitoba"], "its files' other spelling beside its id is its alias");
    let (found, _, _) = w.served.library.search("manitoba", (20, 0), (0, 0), (0, 0), None).unwrap();
    assert_eq!(found.iter().map(|a| a.id.clone()).collect::<Vec<_>>(), [format!("ar-{ar}")], "search finds Caribou by its alias");
    assert_eq!(found.first().map(|a| a.name.clone()), Some("Caribou".to_string()), "the row named Caribou, never the alias");
    assert_eq!(cat.artist_of("Manitoba").unwrap(), Some(ar), "a bare Manitoba opens ar-321");
    let (status, v) = ask(&w, by, Method::GET, "/api/artists/lookup?name=Manitoba", Value::Null).await;
    assert_eq!((status, v["artist"].clone()), (StatusCode::OK, json!(format!("ar-{ar}"))), "the lookup too: {v}");
    // An alias two artists hold opens neither.
    let (rowland, clarkson) = ("aaaa0000-0000-4000-8000-0000000a0901", "aaaa0000-0000-4000-8000-0000000a0902");
    more(
        &w,
        &[
            by_id("Kelly Rowland/Simply Deep", "Simply Deep", "Kelly Rowland", Some(rowland), 3),
            by_id("Kelly Rowland/Ms Kelly", "Ms. Kelly", "Kelly", Some(rowland), 1),
            by_id("Kelly Clarkson/Breakaway", "Breakaway", "Kelly Clarkson", Some(clarkson), 3),
            by_id("Kelly Clarkson/Thankful", "Thankful", "Kelly", Some(clarkson), 1),
        ]
        .concat(),
    );
    assert_eq!((cat.aliases_of(ArtistId::from_raw(holder(&w, rowland))).unwrap(), cat.aliases_of(ArtistId::from_raw(holder(&w, clarkson))).unwrap()), (vec!["Kelly".to_string()], vec!["Kelly".to_string()]));
    assert_eq!(cat.artist_of("Kelly").unwrap(), None, "an alias two artists hold opens neither");
}

/// MATCH.8's fixture: `ar-261` "Night Ferry Band" (`mb:261`) and `ar-262` "The Night Ferry Band" (`mb:262`, `dc:262`), a record each.
const NF1: &str = "aaaa0000-0000-4000-8000-0000000a0261";
const NF2: &str = "aaaa0000-0000-4000-8000-0000000a0262";

fn night_ferry(w: &Whole) -> (i64, i64) {
    plant(w, &[by_id("Night Ferry Band/Tides", "Tides", "Night Ferry Band", Some(NF1), 2), by_id("The Night Ferry Band/Wake", "Wake", "The Night Ferry Band", Some(NF2), 2)].concat());
    let (a, b) = (holder(w, NF1), holder(w, NF2));
    w.app.library.catalogue().artist_by_reference(&crate::catalogue::records::Ref::new("discogs", "artist", "262"), "The Night Ferry Band", "link", true).unwrap();
    (a, b)
}

/// An artist's references, as (source, value).
fn refs(w: &Whole, artist: i64) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = w.app.library.catalogue().references_of(&format!("ar-{artist}")).unwrap().into_iter().filter(|(r, _)| r.kind == "artist").map(|(r, _)| (r.source, r.value)).collect();
    out.sort();
    out
}

/// `by` joins `from` into `into` (`POST /api/artists/{from}/join`).
async fn join(w: &Whole, by: (&str, &str), from: i64, into: i64) -> (StatusCode, Value) {
    ask(w, by, Method::POST, &format!("/api/artists/ar-{from}/join"), json!({ "into": format!("ar-{into}") })).await
}

/// MATCH.8 (a)-(d), (g), with the served `mbid` (its (e) is DC3b's, its (f) 3a-4's): the hand join of two artists, with one Undo. (a)
/// root joins `ar-262` into `ar-261`: one Change with its Undo and rev; `ar-262` answers as merged into `ar-261`; its credits, its
/// references (`mb:262`, `dc:262`) are `ar-261`'s; alice's heart is the union; carol's plays and rating by artist and root's star are
/// `ar-261`'s; bob's Out of `ar-261` hides `ar-262`'s record too (NAMES.17 (c)); "The Night Ferry Band" is `ar-261`'s alias; C55's
/// numbers untouched; the served `mbid` `ar-261`'s own first-held. (b) alice: 403 in words, nothing read or kept. (c) the Undo: all of
/// it as before. (d) joined again and built: `ar-262`'s credits stay `ar-261`'s (the hand's fact; `mb:262` names its holder). (g) a
/// record credited by `mb:262` after the join, and alice's heart on `ar-261` after it: the Undo takes the record back to `ar-262`
/// (its holder again), carol's later heart stays. Never a join by a name; an Undo leaving a row on the wrong artist; a merged id
/// numbered again. Red first: no join route (404).
#[tokio::test]
async fn a_hand_join_moves_everything_and_undoes_whole() {
    let w = Whole::open_own("dc3a3-match-8").await;
    stepped(&w);
    let who = accounts(&w);
    let (root, alice, bob) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[1].1.0.as_str(), who[1].1.1.as_str()), (who[2].1.0.as_str(), who[2].1.1.as_str()));
    let (a, b) = night_ferry(&w);
    let cat = w.app.library.catalogue();
    let ud = &w.served.userdata;
    let (tides, wake) = (album(&w, "Night Ferry Band/Tides"), album(&w, "The Night Ferry Band/Wake"));
    let record = |x: &str| crate::credits_dc3a::record(x);
    let (ida, idb) = (format!("ar-{a}"), format!("ar-{b}"));
    ud.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist, std::slice::from_ref(&idb), true).unwrap();
    ud.set_starred(&AccountId::from_raw("me"), cratarr_store::userdata::Kind::Artist, std::slice::from_ref(&idb), true).unwrap();
    for _ in 0..30 {
        ud.count_play(&AccountId::from_raw("carol"), ("tr-0", "0"), "al-0", std::slice::from_ref(&idb), 1_000).unwrap();
    }
    ud.set_rating(&AccountId::from_raw("carol"), cratarr_store::userdata::Kind::Artist, &idb, 4).unwrap();
    out(&w, bob, &ida, "Night Ferry Band").await;
    let numbers = (named(&w, a).1, named(&w, b).1);
    let wake_songs = songs_in(&w, &["The Night Ferry Band/Wake"]);
    // (b) alice: refused before anything is read or kept.
    let (status, refused) = join(&w, alice, b, a).await;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::FORBIDDEN, Some("Joining artists is for administrators")), "(b) {refused}");
    assert_eq!(cat.artist_state(ArtistId::from_raw(b)).unwrap(), crate::catalogue::ArtistState::Known, "(b) nothing kept");
    // (a)
    let (status, joined) = join(&w, root, b, a).await;
    assert_eq!(status, StatusCode::OK, "(a) {joined}");
    assert!(joined["undo"].as_str().is_some() && joined["rev"].is_i64(), "(a) one Change, its Undo and rev: {joined}");
    let v = ask(&w, root, Method::GET, &format!("/api/artists/{idb}?from=library"), Value::Null).await.1;
    assert_eq!((v["state"]["is"].as_str(), v["state"]["into"].as_str()), (Some("merged"), Some(ida.as_str())), "(a) {v}");
    assert_eq!((cat.record_artists(record(&wake)).unwrap(), cat.record_artists(record(&tides)).unwrap()), (vec![a], vec![a]), "(a) every credit ar-261's");
    assert_eq!(refs(&w, a), sorted_pairs(&[("discogs", "262"), ("musicbrainz", NF1), ("musicbrainz", NF2)]), "(a) ar-261 holds all three ids");
    let starred = |u: &str| ud.starred(&AccountId::from_raw(u) /* I2: server next */, cratarr_store::userdata::Kind::Artist).unwrap();
    assert!(starred("alice").contains(&ida) && !starred("alice").contains(&idb), "(a) alice's heart on ar-261");
    assert!(starred("me").contains(&ida), "(a) root's star on ar-261");
    let carols = ud.get(&AccountId::from_raw("carol"), cratarr_store::userdata::Kind::Artist, std::slice::from_ref(&ida)).unwrap();
    assert_eq!(carols.get(&ida).map(|r| (r.play_count, r.rating)), Some((30, 4)), "(a) carol's plays and rating by their rows");
    assert!(picks(&w, bob, &[]).await.iter().all(|s| !wake_songs.contains(s)), "(a) bob's Out of ar-261 hides ar-262's record too");
    assert!(cat.aliases_of(ArtistId::from_raw(a)).unwrap().contains(&"The Night Ferry Band".to_string()), "(a) its name ar-261's alias");
    assert_eq!((named(&w, a).1, cat.artist_named(ArtistId::from_raw(b)).unwrap().and_then(|n| n.number)), numbers, "(a) C55's numbers untouched");
    let served = w.served.library.artist(&ida).unwrap().expect("ar-261 served");
    assert_eq!(served.music_brainz_id.as_deref(), Some(NF1), "(a) the served mbid ar-261's own first-held");
    // (c) the Undo.
    crate::artists_dc3a2::undo(&w, root, &joined["undo"]).await;
    assert_eq!(cat.artist_state(ArtistId::from_raw(b)).unwrap(), crate::catalogue::ArtistState::Known, "(c) known again");
    assert_eq!((cat.record_artists(record(&wake)).unwrap(), cat.record_artists(record(&tides)).unwrap()), (vec![b], vec![a]), "(c) its credits back");
    assert_eq!((refs(&w, a), refs(&w, b)), (sorted_pairs(&[("musicbrainz", NF1)]), sorted_pairs(&[("discogs", "262"), ("musicbrainz", NF2)])), "(c) its references back");
    assert!(starred("alice").contains(&idb) && !starred("alice").contains(&ida), "(c) alice's heart back on ar-262");
    assert_eq!(ud.get(&AccountId::from_raw("carol"), cratarr_store::userdata::Kind::Artist, std::slice::from_ref(&idb)).unwrap().get(&idb).map(|r| (r.play_count, r.rating)), Some((30, 4)), "(c) carol's rows back");
    assert_eq!(listed(&w, bob).await, [(ida.clone(), "Night Ferry Band".to_string())], "(c) bob's Out where it was");
    assert!(!cat.aliases_of(ArtistId::from_raw(a)).unwrap().contains(&"The Night Ferry Band".to_string()), "(c) the alias gone");
    // (d) joined again, and built: the hand's fact holds.
    let (_, again_joined) = join(&w, root, b, a).await;
    crate::credits_dc3a::again(&w);
    assert_eq!(cat.record_artists(record(&wake)).unwrap(), [a], "(d) a build keeps ar-262's credits on ar-261");
    // (g) later writes: a record by mb:262 after the join, carol's heart on ar-261 (2026-11-22: alice's heart was
    // moved there by the join, so a heart of hers on ar-261 would write nothing); the Undo.
    more(&w, &by_id("The Night Ferry Band/Later", "Later", "The Night Ferry Band", Some(NF2), 1));
    let later = album(&w, "The Night Ferry Band/Later");
    assert_eq!(cat.record_artists(record(&later)).unwrap(), [a], "(g) credited ar-261, mb:262's holder now");
    ud.set_starred(&AccountId::from_raw("carol"), cratarr_store::userdata::Kind::Artist, std::slice::from_ref(&ida), true).unwrap();
    crate::artists_dc3a2::undo(&w, root, &again_joined["undo"]).await;
    assert_eq!(cat.record_artists(record(&later)).unwrap(), [b], "(g) the new record follows mb:262 back to ar-262");
    assert!(starred("carol").contains(&ida), "(g) carol's later heart stays on ar-261: {:?}", starred("carol"));
    assert!(starred("alice").contains(&idb) && !starred("alice").contains(&ida), "(g) alice's heart back on ar-262: {:?}", starred("alice"));
    let rows = |id: &str| ud.get(&AccountId::from_raw("carol"), cratarr_store::userdata::Kind::Artist, &[id.to_string()]).unwrap().get(id).map(|r| (r.play_count, r.rating));
    assert_eq!((rows(&idb), rows(&ida).map(|r| r.0)), (Some((30, 4)), Some(0)), "(g) carol's plays and rating back on ar-262, never counted twice");
}

fn sorted_pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    out.sort();
    out
}

/// MATCH.9 (kind 3): a join meeting a re-read, a heart and a retry. MusicBrainz's re-read of `ar-262` lands after the join: dropped,
/// never kept on the tombstone; alice's heart on `ar-262` replayed after the join lands on `ar-261`; the join sent twice with one
/// `Idempotency-Key` is one Change, the second answer the first's. Never a row written to a merged id after its join; two Changes for
/// one key. Red first: no join.
#[tokio::test]
async fn a_join_holds_against_a_reread_a_heart_and_a_retry() {
    let w = Whole::open_own("dc3a3-match-9").await;
    stepped(&w);
    // The heart's route reads the process's one library (the source's hearts).
    let _instance = crate::artists_dc3a2::Instance::set(&w).await;
    let who = accounts(&w);
    let (root, alice) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[1].1.0.as_str(), who[1].1.1.as_str()));
    let (a, b) = night_ferry(&w);
    let body = json!({ "into": format!("ar-{a}") });
    let path = format!("/api/artists/ar-{b}/join");
    let (s1, first) = crate::artists_dc3a2::keyed(&w, root.1, Method::POST, &path, body.clone(), "join-once").await;
    let (s2, second) = crate::artists_dc3a2::keyed(&w, root.1, Method::POST, &path, body, "join-once").await;
    assert_eq!((s1, s2), (StatusCode::OK, StatusCode::OK), "{first} / {second}");
    assert_eq!(first["undo"], second["undo"], "one Change for one key, the second answer the first's");
    // The re-read's answer, in flight at the join, lands after it: dropped.
    assert!(!w.app.library.catalogue().keep_artist_said(ArtistId::from_raw(b), "musicbrainz", Some("The Night Ferry Band (UK)"), 5_000).unwrap(), "the re-read's answer dropped");
    assert_eq!(w.app.library.catalogue().count_for_tests(&format!("SELECT count(*) FROM artist_said WHERE artist = {b} AND name = 'The Night Ferry Band (UK)'")), 0, "never kept on the tombstone");
    // alice's offline heart on ar-262, replayed after the join.
    let (status, v) = ask(&w, alice, Method::POST, &format!("/api/artists/cratarr/favorite?id=ar-{b}&on=true"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let starred = w.served.userdata.starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist).unwrap();
    assert!(starred.contains(&format!("ar-{a}")) && !starred.contains(&format!("ar-{b}")), "her heart lands on ar-261: {starred:?}");
}

/// ENT.11 (kind 3), its (c): a join and a forget never meet halfway. `ar-313` "Fire" bare and due; root joins it into `ar-312` while
/// the forget pass runs: the pass first, the join refused in words ("This artist is no longer known"), nothing joined; or the join
/// first, the pass forgets nothing (a merged artist is no bare one). Never a join onto or from a forgotten id; half of each. Red
/// first: no join.
#[tokio::test]
async fn a_join_and_a_forget_never_meet_halfway() {
    let w = Whole::open_own("dc3a3-ent-11").await;
    stepped(&w);
    let who = accounts(&w);
    let root = (who[0].1.0.as_str(), who[0].1.1.as_str());
    plant(&w, &by_id("Earth, Wind & Fire/All 'N All", "All 'N All", "Earth, Wind & Fire", None, 1));
    let cat = w.app.library.catalogue();
    let ewf = cat.artist_of("Earth, Wind & Fire").unwrap().expect("EWF");
    let soon = cratarr_store::app::moment::now_secs() + 3 * 86_400;
    // The pass first: the join refused, nothing half done.
    let fire = cat.artist_apart("Fire").unwrap();
    assert_eq!(cat.forget_quiet_artists(soon, &Default::default()).unwrap(), [fire]);
    let (status, refused) = join(&w, root, fire, ewf).await;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::CONFLICT, Some("This artist is no longer known")), "{refused}");
    assert!(cat.record_artists(crate::credits_dc3a::record(&album(&w, "Earth, Wind & Fire/All 'N All"))).unwrap() == [ewf]);
    // The join first: the pass finds nothing bare.
    let fire2 = cat.artist_apart("Fire").unwrap();
    let (status, v) = join(&w, root, fire2, ewf).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert!(cat.forget_quiet_artists(soon, &Default::default()).unwrap().is_empty(), "a merged artist is no bare one");
    assert_eq!(cat.artist_state(ArtistId::from_raw(fire2)).unwrap(), crate::catalogue::ArtistState::Merged { into: ewf });
}

/// ENT.10 (kind 6, its DC3 half) with ENT.4's rows for a join: OpenSubsonic and the device by catalogue id. `ar-262` joined into
/// `ar-261`: `getArtist id=ar-262` answers `ar-261`'s artist; search lists `ar-261` only; the device's index holds no row of `ar-262`
/// and credits its record to `ar-261`; a star on `ar-262` from an app lands on `ar-261`. Never a merged id unanswered; a merged artist
/// listed anywhere. Red first: no join.
#[tokio::test]
async fn subsonic_and_the_device_answer_a_merged_artist() {
    let w = Whole::open_own("dc3a3-ent-10").await;
    stepped(&w);
    let who = accounts(&w);
    let root = (who[0].1.0.as_str(), who[0].1.1.as_str());
    let (a, b) = night_ferry(&w);
    let (status, v) = join(&w, root, b, a).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let me = w.served.users.get("me").expect("the administrator");
    let subsonic = |method: &'static str, query: String| {
        let (served, me) = (w.served.clone(), me.clone());
        async move {
            match crate::serve::routes::handle(&served, &me, method, &crate::serve::routes::Params::parse(Some(&query), &[]), &axum::http::HeaderMap::new(), &cratarr_core::serve::who::Acting::Cratarr).await {
                Ok(crate::serve::routes::Answer::Json(v)) => v,
                _ => Value::Null,
            }
        }
    };
    let got = subsonic("getArtist", format!("id=ar-{b}")).await;
    assert_eq!(got["artist"]["id"], json!(format!("ar-{a}")), "getArtist id=ar-262 answers ar-261: {got}");
    let (found, _, _) = w.served.library.search("night ferry", (20, 0), (0, 0), (0, 0), None).unwrap();
    assert_eq!(found.iter().map(|x| x.id.clone()).collect::<Vec<_>>(), [format!("ar-{a}")], "search lists ar-261 only");
    let libraries = w.app.library.index_libraries(&w.served);
    let (index, _) = cratarr_playing::app::device_index::whole_of(&w.served, &libraries, None).unwrap();
    let wake = crate::credits_dc3a::record(&album(&w, "The Night Ferry Band/Wake"));
    assert_eq!(index.record(wake).map(|r| r.artist_ids.clone()), Some(vec![a]), "the device credits it to ar-261");
    assert!(!index.facts(None).iter().any(|f| f.credits.iter().any(|c| **c == *format!("ar-{b}"))), "no device credit of ar-262");
    assert_eq!(subsonic("star", format!("id=ar-{b}")).await, json!({}), "a star from an app");
    let starred = w.served.userdata.starred(&AccountId::from_raw("me"), cratarr_store::userdata::Kind::Artist).unwrap();
    assert!(starred.contains(&format!("ar-{a}")) && !starred.contains(&format!("ar-{b}")), "a star on ar-262 lands on ar-261: {starred:?}");
}

/// MATCH.3 (OQ-DC3-4 (a); T-DC3-29): a ghost artist, born by name from 0.17's served credits. "Up in Flames"' files spell Caribou
/// "Manitoba" beside Caribou's own id; 0.17's build made `ar-322` "Manitoba" of the spelling (no reference, no record credit, served
/// credits only), and alice hearted it and played it by artist. The step joins it into `ar-321`, as the hand's join does, one Change
/// with its Undo (its token in the report, for an administrator to tap): alice's heart and plays follow; `ar-322` answers as merged.
/// The build makes no artist of "Manitoba" and credits nothing to `ar-322`. An artist a heart made of a name (no served credit) is no
/// ghost and stays. Never a heart or a play dropped; a new ghost born by any build. Red first: the build makes "Manitoba" an artist,
/// and no step joins a ghost.
#[tokio::test]
async fn the_served_build_makes_no_artist_and_ghosts_join_their_holder() {
    let w = Whole::open_own("dc3a3-match-3").await;
    let who = accounts(&w);
    let root = (who[0].1.0.as_str(), who[0].1.1.as_str());
    let caribou = "aaaa0000-0000-4000-8000-0000000a0321";
    let cat = w.app.library.catalogue();
    let ghost = cat.artist_apart("Manitoba").unwrap();
    let fan = cat.artist_apart("Low Tide Choir").unwrap();
    plant(&w, &[by_id("Caribou/Andorra", "Andorra", "Caribou", Some(caribou), 3), by_id("Caribou/Up in Flames", "Up in Flames", "Manitoba", Some(caribou), 2)].concat());
    let holder = holder(&w, caribou);
    assert_eq!(cat.count_for_tests("SELECT count(*) FROM artists WHERE lower(name) = 'manitoba'"), 1, "the build makes no artist of Manitoba: the ghost alone");
    // 0.17's build credited the spelling to the ghost: its served credits, as 0.17 left them.
    let flames = songs_in(&w, &["Caribou/Up in Flames"]);
    for s in &flames {
        w.served.library.credit_for_tests(s, &format!("ar-{ghost}"), "Manitoba");
    }
    let ud = &w.served.userdata;
    ud.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist, &[format!("ar-{ghost}"), format!("ar-{fan}")], true).unwrap();
    for _ in 0..40 {
        ud.count_play(&AccountId::from_raw("alice"), ("tr-0", "0"), "al-0", &[format!("ar-{ghost}")], 1_000).unwrap();
    }
    stepped(&w);
    let report = crate::app::core::artists::step_018_ghosts(w.served.clone(), &w.app.commands).await.unwrap().expect("its first run");
    let rows = report["ghosts"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 1, "one ghost: {report}");
    assert_eq!((rows[0]["ghost"].clone(), rows[0]["holder"].clone()), (json!(format!("ar-{ghost}")), json!(format!("ar-{holder}"))), "{report}");
    assert_eq!(cat.artist_state(ArtistId::from_raw(ghost)).unwrap(), crate::catalogue::ArtistState::Merged { into: holder }, "joined into its holder");
    assert_eq!(cat.artist_state(ArtistId::from_raw(fan)).unwrap(), crate::catalogue::ArtistState::Known, "a heart's artist is no ghost");
    let starred = ud.starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist).unwrap();
    assert!(starred.contains(&format!("ar-{holder}")) && !starred.contains(&format!("ar-{ghost}")), "alice's heart follows: {starred:?}");
    assert_eq!(ud.get(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist, &[format!("ar-{holder}")]).unwrap().get(&format!("ar-{holder}")).map(|r| r.play_count), Some(40), "her plays follow");
    crate::credits_dc3a::again(&w);
    assert!(w.served.library.artist_songs(&format!("ar-{ghost}")).unwrap().is_empty(), "the build credits nothing to the ghost");
    assert!(crate::app::core::artists::step_018_ghosts(w.served.clone(), &w.app.commands).await.unwrap().is_none(), "once");
    // The step's join is a Change with its Undo, an administrator's to tap.
    crate::artists_dc3a2::undo(&w, root, &rows[0]["undo"]).await;
    assert_eq!(cat.artist_state(ArtistId::from_raw(ghost)).unwrap(), crate::catalogue::ArtistState::Known, "undone");
}

/// ENT.5: what names an artist by id keeps it. Six artists with no record credit, past their day: one hearted by alice; one in bob's
/// Out list (by artist, NAMES.17); one a crate's seed names; one a relation names (REL.2's table, written as DC3b will); one Autoplay's
/// within names; one with nothing: the day's pass forgets only the last. (The scenario's device-kept item waits for the UPG run: the
/// server keeps no store of a device's kept items until UPG.6 keeps them by id.) Never an artist forgotten while a heart, an Out
/// entry, a seed, Autoplay's within or a relation names it by id. Red first: an Out entry by id and a relation keep nothing.
#[tokio::test]
async fn what_names_an_artist_by_id_keeps_it() {
    let w = Whole::open_own_with_data("dc3a3-ent-5").await;
    stepped(&w);
    let stand_ins = StandIns::set(Arc::new(|_: &cratarr_store::app::reach::stand_ins::Asked| None)).await;
    let who = accounts(&w);
    let bob = (who[2].1.0.as_str(), who[2].1.1.as_str());
    let cat = w.app.library.catalogue();
    let made: Vec<i64> = ["Hearted", "Out", "Seeded", "Related", "Within", "Nothing"].iter().map(|n| cat.artist_apart(n).unwrap()).collect();
    let id = |i: usize| format!("ar-{}", made[i]);
    let ud = &w.served.userdata;
    ud.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist, &[id(0)], true).unwrap();
    out(&w, bob, &id(1), "Out").await;
    let data = w.served.data_dir.clone().expect("a data folder");
    let data = std::path::Path::new(&data);
    std::fs::write(data.join("crates.json"), json!({ "crates": [{ "id": "c1", "name": "Seeded", "conditions": [{ "axis": "like", "value": { "kind": "like", "of": [id(2)], "count": 10 } }] }] }).to_string()).unwrap();
    cat.execute_for_tests(&format!("INSERT INTO artist_relations (artist, kind, ref, name, past, source, at) VALUES ({}, 'member_of', '{}', 'Related', 0, 'musicbrainz', 1)", made[0], id(3)));
    std::fs::write(data.join("queues.json"), json!({ "queues": [{ "within": { "kind": "artist", "source": "cratarr", "name": "Within", "id": id(4) } }] }).to_string()).unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let passed = cratarr_requests::app::retention::pass(w.served.clone(), cratarr_store::app::moment::now_secs() + 3 * 86_400, crate::run::job::Job::for_tests()).await.unwrap().expect("its day's pass");
    assert_eq!(passed.artists, [ArtistId::from_raw(made[5])], "only the one nothing names is forgotten");
    drop(stand_ins);
}

/// LVA.1's merged and forgotten rows (3a-3's half) and LVA.3's server half: a join's row is `merged`, naming the artist it went
/// `into`, a forget's `forgotten`, each told to every page as the change log has it. Never a merged artist told as changed. Red
/// first: no artist is told.
#[tokio::test]
async fn a_join_and_a_forget_are_told_merged_and_forgotten() {
    let w = Whole::open_own("dc3a3-lva-1").await;
    stepped(&w);
    let who = accounts(&w);
    let root = (who[0].1.0.as_str(), who[0].1.1.as_str());
    let (a, b) = night_ferry(&w);
    let cat = w.app.library.catalogue();
    let mut told = w.served.subscribe_artists();
    let (status, v) = join(&w, root, b, a).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let fire = cat.artist_apart("Fire").unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    cat.forget_quiet_artists(cratarr_store::app::moment::now_secs() + 3 * 86_400, &Default::default()).unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let mut rows: Vec<(String, &str, Option<String>)> = Vec::new();
    while let Ok(c) = told.try_recv() {
        rows.extend(c.ids.iter().map(|i| (i.id.clone(), i.op, i.into.clone())));
    }
    assert!(rows.contains(&(format!("ar-{b}"), "merged", Some(format!("ar-{a}")))), "the join: {rows:?}");
    assert!(rows.contains(&(format!("ar-{fire}"), "forgotten", None)), "the forget: {rows:?}");
    assert!(!rows.iter().any(|(id, op, _)| *id == format!("ar-{b}") && *op == "changed"), "never a merged artist as changed: {rows:?}");
}

/// LVA.6 (kind 6): the device's index follows an artist by its catalogue id. A rename logs the artist's row, the row sent the
/// catalogue's name; a join logs the records it re-credits, each credited to the artist that remains, and no row of the merged one.
/// Never the device naming or crediting an artist otherwise than the server. A guard where the index's prints already carry it.
#[tokio::test]
async fn the_device_index_follows_artist_changes() {
    let w = Whole::open_own("dc3a3-lva-6").await;
    stepped(&w);
    let who = accounts(&w);
    let root = (who[0].1.0.as_str(), who[0].1.1.as_str());
    let (a, b) = night_ferry(&w);
    let cat = w.app.library.catalogue();
    let libraries = w.app.library.index_libraries(&w.served);
    let index = || cratarr_playing::app::device_index::whole_of(&w.served, &libraries, None).unwrap().0;
    let at = index().rev();
    let (status, v) = rename(&w, root, a, "Night Ferry").await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let now = index();
    assert!(cat.index_logged(at, now.rev()).unwrap().get("artist").is_some_and(|l| l.contains(&a)), "the rename logged by id");
    assert_eq!(now.artist(a).map(|r| r.name.clone()), Some("Night Ferry".to_string()), "the row sent is the catalogue's");
    let at = now.rev();
    let (status, v) = join(&w, root, b, a).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let now = index();
    let wake = crate::credits_dc3a::record(&album(&w, "The Night Ferry Band/Wake"));
    assert!(cat.index_logged(at, now.rev()).unwrap().get("record").is_some_and(|l| l.contains(&wake)), "the record re-credited logged");
    assert_eq!(now.record(wake).map(|r| r.artist_ids.clone()), Some(vec![a]), "credited to the one that remains");
    assert!(now.artist(b).is_none(), "no row of the merged artist");
}

/// MORE.1 (its server half): each Library list row carries its record's artists, `[{ id, name }]` in order, one artist too: what
/// the page's More from matches by id. Never a list row naming its artists by name alone. Red first: the row's artists are names,
/// and only for two or more.
#[tokio::test]
async fn a_list_row_carries_its_artists_ids() {
    let w = Whole::open_own("dc3a3-more-1").await;
    stepped(&w);
    let _instance = crate::artists_dc3a2::Instance::set(&w).await;
    // The scenario's Given: "All 'N All" (Earth, Wind & Fire) and Deep Harbour (Commodo, Alfa Mist).
    plant(&w, &[by_id("Earth, Wind & Fire/All 'N All", "All 'N All", "Earth, Wind & Fire", None, 1), crate::credits_dc3a::deep_harbour()].concat());
    let cat = w.app.library.catalogue();
    let id = |name: &str| Some(format!("ar-{}", cat.artist_of(name).unwrap().unwrap_or_else(|| panic!("{name} here"))));
    let view = w.app.albums(Some("cratarr"), &cratarr_core::serve::who::Acting::Cratarr).await;
    let rows: Vec<&cratarr_store::source::Album> = view.sources.iter().flat_map(|s| &s.albums).collect();
    // As the page reads the row: its JSON.
    let row = |dir: &str| {
        let wanted = album(&w, dir);
        rows.iter().find(|a| a.id == wanted).map(|a| serde_json::to_value(a).unwrap()["artists"].clone()).unwrap_or_else(|| panic!("{dir} listed: {rows:?}"))
    };
    let chip = |name: &str| json!({ "id": id(name), "name": name });
    assert_eq!(row("Earth, Wind & Fire/All 'N All"), json!([chip("Earth, Wind & Fire")]), "one artist too");
    assert_eq!(row("Commodo/Deep Harbour"), json!([chip("Commodo"), chip("Alfa Mist")]), "each by id, in order");
}

/// MATCH.13's served half: a record not had and the had record of one release group are one record, and what names the one not had
/// follows it. "Moving Images", a list's record holding release group G, hearted; the arrival's files name G: the old id answers as
/// merged into the had record, and the heart is the had record's. Never a heart left on a merged id. Red first: two records, the
/// heart on the listed one.
#[tokio::test]
async fn a_listed_records_heart_follows_it_into_the_had_one() {
    let w = Whole::open_own("dc3a3-match-13").await;
    stepped(&w);
    let group = "aaaa0000-0000-4000-8000-0000000a8715";
    let cat = w.app.library.catalogue();
    let listing = crate::catalogue::records::Listing {
        title: "Moving Images".into(),
        artist: "Maston".into(),
        kind: Some("album".into()),
        refs: vec![crate::catalogue::records::Ref::new("musicbrainz", "release-group", group)],
        ..Default::default()
    };
    let listed = cat.keep_listing(None, std::slice::from_ref(&listing), "link").unwrap()[0];
    let old = cratarr_library::ids::record(listed);
    let ud = &w.served.userdata;
    ud.set_starred(&AccountId::from_raw("me"), cratarr_store::userdata::Kind::Album, std::slice::from_ref(&old), true).unwrap();
    // The owner's request's record (production's `al-13189`, asked by a Discogs release): its copy placed for it (COU.18), so the
    // arrival is that record's, as production's request placed it.
    let asked = cat.record_for_tests("Moving Images", 0);
    cat.execute_for_tests(&format!("UPDATE records SET artist = 'Maston' WHERE id = {asked}"));
    cat.place_copy(FolderKey::of_row(0), "Maston/Moving Images", asked).unwrap();
    let tags = [("albumartist", "Maston"), ("artist", "Maston"), ("musicbrainz_releasegroupid", group)];
    plant(&w, &crate::credits_dc3a::record_files("Maston/Moving Images", "Moving Images", &tags, &[Vec::new(), Vec::new()]));
    let had = album(&w, "Maston/Moving Images");
    assert_eq!(had, cratarr_library::ids::record(asked), "the fixture: the arrival a record of its own");
    let merged: Option<i64> = cat.db_for_tests().query_row("SELECT merged_into FROM records WHERE id = ?1", [listed], |r| r.get(0)).unwrap();
    assert_eq!(merged.map(cratarr_library::ids::record), Some(had.clone()), "the listed record answers as the had one's");
    let starred = ud.starred(&AccountId::from_raw("me"), cratarr_store::userdata::Kind::Album).unwrap();
    assert!(starred.contains(&had) && !starred.contains(&old), "the heart follows it: {starred:?}");
}

/// Each track's credited artists of a record as the library serves them, by id.
fn tracks_credit(w: &Whole, album: &str) -> Vec<Vec<String>> {
    w.served.library.songs_of_albums(&[album.to_string()]).unwrap().into_iter().map(|s| s.artists.iter().map(|a| a.id.clone()).collect()).collect()
}

/// What the crates' facts credit each of these songs to: (song, artist ids, one names, album id), what an Out entry matches (a
/// failure's words).
fn credited_as(w: &Whole, songs: &[String]) -> Vec<(String, Vec<String>, Vec<String>, Option<String>)> {
    let facts = w.app.library.catalogue().crate_facts_for_request().unwrap();
    facts
        .iter()
        .filter_map(|f| {
            let s = f.song()?;
            songs.contains(&s).then(|| (s.clone(), f.credits.iter().map(|c| c.to_string()).collect(), f.credit_names.iter().map(|c| c.to_string()).collect(), f.album.as_deref().map(str::to_string)))
        })
        .collect()
}

/// A JSON list of strings as a set.
fn listed_set(v: &Value) -> std::collections::BTreeSet<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect()
}

/// `by`'s hand credit of `artist` (MATCH.11's split, MATCH.12's change): `POST /api/artists/{artist}/{how}`.
async fn by_hand(w: &Whole, by: (&str, &str), how: &str, artist: i64, body: Value) -> (StatusCode, Value) {
    ask(w, by, Method::POST, &format!("/api/artists/ar-{artist}/{how}"), body).await
}

/// MATCH.11 (kinds 2, 3, 6, 7): the hand split of a joint credit. `ar-511` "Commodo & Alfa Mist" (the files only, no id) credited on
/// Deep Harbour and three more; `ar-515` "Alfa Mist" (`mb:alfa`); no "Commodo"; alice's heart on `ar-511`. (a) The offer is the other
/// three, a stored read; root splits Deep Harbour into "Commodo" and "Alfa Mist", Two and Three ticked: one Change with its Undo and
/// rev; "Alfa Mist" is `ar-515`, "Commodo" a new artist made at the POST; the three records and their tracks are credited
/// [Commodo, Alfa Mist], "&" kept between them, the text "Commodo & Alfa Mist"; Four keeps `ar-511`. (b) alice: 403 in words, nothing
/// read or kept. (c) A build keeps it (the hand's fact); a new arrival credited "Commodo & Alfa Mist" stays `ar-511`'s. (d) The Undo
/// puts every credit back and forgets the new artist (never `ar-515`); split again, Reset on Two gives it back its files' credit
/// alone. alice's heart stays on `ar-511` all along. (e) A second "Alfa Mist" here: a part by that name is the administrator's pick,
/// refused until picked. Never a split by a rule; a part resolved to one of several namesakes by its name; an unticked record changed.
/// Red first: no split route (404).
#[tokio::test]
async fn a_hand_split_credits_each_artist_and_undoes_whole() {
    let w = Whole::open_own("dc3a3-match-11").await;
    stepped(&w);
    let who = accounts(&w);
    let (root, alice) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[1].1.0.as_str(), who[1].1.1.as_str()));
    let alfa_id = "aaaa0000-0000-4000-8000-0000000a0515";
    let joint = |title: &str| by_id(&format!("Commodo & Alfa Mist/{title}"), title, "Commodo & Alfa Mist", None, 2);
    plant(&w, &[joint("Deep Harbour"), joint("Two"), joint("Three"), joint("Four"), by_id("Alfa Mist/Antiphon", "Antiphon", "Alfa Mist", Some(alfa_id), 2)].concat());
    let cat = w.app.library.catalogue();
    let duo = cat.artist_of("Commodo & Alfa Mist").unwrap().expect("the joint credit's one artist");
    let alfa = holder(&w, alfa_id);
    let [deep, two, three, four] = ["Deep Harbour", "Two", "Three", "Four"].map(|t| album(&w, &format!("Commodo & Alfa Mist/{t}")));
    let credit = |a: &str| cat.record_artists(crate::credits_dc3a::record(a)).unwrap();
    let ud = &w.served.userdata;
    ud.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist, &[format!("ar-{duo}")], true).unwrap();
    let hearted = || ud.starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Artist).unwrap() == [format!("ar-{duo}")];
    // (a) The offer: the other records credited so, as stored.
    let (status, offer) = ask(&w, root, Method::GET, &format!("/api/artists/ar-{duo}/offer?record={deep}"), Value::Null).await;
    assert_eq!((status, listed_set(&offer["records"])), (StatusCode::OK, [&two, &three, &four].map(String::clone).into_iter().collect()), "(a) the offer: {offer}");
    let body = json!({ "record": deep, "parts": [{ "name": "Commodo" }, { "name": "Alfa Mist" }], "also": [two, three] });
    // (b) alice: refused before anything is read or kept.
    let (status, refused) = by_hand(&w, alice, "split", duo, body.clone()).await;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::FORBIDDEN, Some("Splitting artists is for administrators")), "(b) {refused}");
    assert_eq!(credit(&deep), [duo], "(b) nothing kept");
    // (a) The split.
    let (status, split) = by_hand(&w, root, "split", duo, body.clone()).await;
    assert_eq!(status, StatusCode::OK, "(a) {split}");
    assert!(split["undo"].as_str().is_some() && split["rev"].is_i64(), "(a) one Change, its Undo and rev: {split}");
    let commodo = match cat.artists_of_name("Commodo").unwrap().as_slice() {
        [one] => *one,
        other => panic!("(a) one new Commodo: {other:?}"),
    };
    assert!(commodo != duo && commodo != alfa);
    for r in [&deep, &two, &three] {
        assert_eq!(credit(r), [commodo, alfa], "(a) {r}: each artist");
        assert!(tracks_credit(&w, r).iter().all(|t| *t == [format!("ar-{commodo}"), format!("ar-{alfa}")]), "(a) {r}: its tracks too: {:?}", tracks_credit(&w, r));
    }
    assert_eq!(cat.record_mains(crate::credits_dc3a::record(&deep)).unwrap().iter().map(|m| m.phrase.clone()).collect::<Vec<_>>(), [Some("&".to_string()), None], "(a) the phrase between them kept");
    let served = w.served.library.album(&deep).unwrap().expect("served");
    assert_eq!(served.artists.iter().map(|a| a.id.clone()).collect::<Vec<_>>(), [format!("ar-{commodo}"), format!("ar-{alfa}")], "(a) two chips");
    assert_eq!(served.display_artist, "Commodo & Alfa Mist", "(a) its text as it was");
    assert_eq!(credit(&four), [duo], "(a) an unticked record keeps ar-511");
    assert!(hearted(), "a split moves credits only: alice's heart stays on ar-511");
    // (c) A build keeps the hand's split; a new arrival credited so stays as its files say.
    crate::credits_dc3a::again(&w);
    assert_eq!(credit(&deep), [commodo, alfa], "(c) the build keeps it");
    more(&w, &joint("Five"));
    assert_eq!(credit(&album(&w, "Commodo & Alfa Mist/Five")), [duo], "(c) a new arrival is never split by a rule");
    // (d) The Undo: every credit back, the new artist forgotten, Alfa Mist known.
    crate::artists_dc3a2::undo(&w, root, &split["undo"]).await;
    for r in [&deep, &two, &three] {
        assert_eq!(credit(r), [duo], "(d) {r} back on ar-511");
    }
    assert!(matches!(cat.artist_state(ArtistId::from_raw(commodo)).unwrap(), crate::catalogue::ArtistState::Forgotten { .. }), "(d) the artist it made forgotten");
    assert_eq!(cat.artist_state(ArtistId::from_raw(alfa)).unwrap(), crate::catalogue::ArtistState::Known, "(d) never ar-515");
    // Split again, then Reset on Two: its files' credit, for that record alone.
    let (status, again) = by_hand(&w, root, "split", duo, body.clone()).await;
    assert_eq!(status, StatusCode::OK, "(d) {again}");
    let (status, reset) = ask(&w, root, Method::DELETE, &format!("/api/records/{two}/artists"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "(d) Reset: {reset}");
    assert_eq!(credit(&two), [duo], "(d) Reset gives Two its files' credit");
    assert_eq!(credit(&deep).len(), 2, "(d) Deep Harbour stays split");
    assert!(hearted(), "alice's heart still on ar-511");
    // (e) A namesake of a part: the administrator's pick.
    let second = cat.artist_apart("Alfa Mist").unwrap();
    let by_name = json!({ "record": four, "parts": [{ "name": "Commodo" }, { "name": "Alfa Mist" }] });
    let (status, pick) = by_hand(&w, root, "split", duo, by_name).await;
    assert_eq!((status, pick["error"].as_str()), (StatusCode::BAD_REQUEST, Some("Pick which Alfa Mist.")), "(e) {pick}");
    assert_eq!(credit(&four), [duo], "(e) nothing kept");
    let picked = json!({ "record": four, "parts": [{ "name": "Commodo" }, { "name": "Alfa Mist", "artist": format!("ar-{second}") }] });
    let (status, v) = by_hand(&w, root, "split", duo, picked).await;
    assert_eq!(status, StatusCode::OK, "(e) {v}");
    assert_eq!(credit(&four)[1], second, "(e) the one picked");
}

/// MATCH.11, MATCH.12 (PAGE9-REPORT's reading): the record offers Split into artists and Change artist on its artist, decided by the
/// server for the asker: root's view offers both, each naming the artist and the record, and root's control key the same (it acts
/// as root); alice's, and a reading key's, neither. Red first: the record offers neither; the page's sheet opened for anyone.
#[tokio::test]
async fn the_record_offers_its_artists_split_and_change() {
    let w = Whole::open_own("dc3a3-match-11-offered").await;
    stepped(&w);
    let who = accounts(&w);
    let (root, alice, key) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[1].1.0.as_str(), who[1].1.1.as_str()), (who[4].1.0.as_str(), who[4].1.1.as_str()));
    plant(&w, &by_id("Commodo & Alfa Mist/Deep Harbour", "Deep Harbour", "Commodo & Alfa Mist", None, 2));
    let duo = w.app.library.catalogue().artist_of("Commodo & Alfa Mist").unwrap().expect("the joint credit's one artist");
    let deep = album(&w, "Commodo & Alfa Mist/Deep Harbour");
    let offered = |v: &Value| -> Vec<(String, String, String, String)> {
        v["actions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| a["name"] == "split_artist" || a["name"] == "change_artist")
            .map(|a| (a["name"].as_str().unwrap_or_default().into(), a["href"].as_str().unwrap_or_default().into(), a["fields"]["record"].as_str().unwrap_or_default().into(), a["fields"]["artist"].as_str().unwrap_or_default().into()))
            .collect()
    };
    let want = vec![
        ("split_artist".to_string(), format!("/api/artists/ar-{duo}/split"), deep.clone(), format!("ar-{duo}")),
        ("change_artist".to_string(), format!("/api/artists/ar-{duo}/change"), deep.clone(), format!("ar-{duo}")),
    ];
    assert_eq!(offered(&crate::credits_dc3a::view(&w, root, &deep).await), want, "root");
    let control = ("authorization", w.key("me", "control"));
    // A control key keeps what it had before DC1b (ruling (C)): splitting and changing artists are signed-in work (artist::decide).
    assert_eq!(offered(&crate::credits_dc3a::view(&w, (control.0, control.1.as_str()), &deep).await), Vec::new(), "root's control key: none");
    assert_eq!(offered(&crate::credits_dc3a::view(&w, alice, &deep).await), Vec::new(), "alice: none");
    assert_eq!(offered(&crate::credits_dc3a::view(&w, key, &deep).await), Vec::new(), "a reading key: none");
}

/// MATCH.11's namesake context (the sheet shows each part's resolution before Confirm; PAGE9-REPORT's "What waits"): where a part's
/// name has namesakes here, the picker the split sheet reads lists each with its context, the records credited to it and the ids it
/// holds, so the administrator picks one by what it is, never by its name alone. Two "Alfa Mist" here, each by its own MusicBrainz
/// id, each with a record of its own. A GET from what is stored, asking no source. Red first: each pick is its id, name and why alone.
#[tokio::test]
async fn a_parts_namesakes_come_with_their_records_and_ids() {
    let w = Whole::open_own("dc3a3-match-11-namesakes").await;
    stepped(&w);
    let who = accounts(&w);
    let root = (who[0].1.0.as_str(), who[0].1.1.as_str());
    let (alfa_id, alfa2_id) = ("aaaa0000-0000-4000-8000-0000000a0515", "aaaa0000-0000-4000-8000-0000000a0517");
    plant(
        &w,
        &[
            by_id("Commodo & Alfa Mist/Deep Harbour", "Deep Harbour", "Commodo & Alfa Mist", None, 2),
            by_id("Alfa Mist/Antiphon", "Antiphon", "Alfa Mist", Some(alfa_id), 2),
            by_id("Alfa Mist (2)/Bring Backs", "Bring Backs", "Alfa Mist", Some(alfa2_id), 2),
        ]
        .concat(),
    );
    let cat = w.app.library.catalogue();
    let duo = cat.artist_of("Commodo & Alfa Mist").unwrap().expect("the joint credit's one artist");
    let (alfa, alfa2) = (holder(&w, alfa_id), holder(&w, alfa2_id));
    assert_ne!(alfa, alfa2, "the fixture: two namesakes, each by its own id");
    let (status, picker) = ask(&w, root, Method::GET, &format!("/api/artists/ar-{duo}/picker?q=Alfa%20Mist"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{picker}");
    let of = |id: i64| picker["artists"].as_array().into_iter().flatten().find(|a| a["id"] == format!("ar-{id}")).cloned();
    for (id, dir, title, mbid) in [(alfa, "Alfa Mist/Antiphon", "Antiphon", alfa_id), (alfa2, "Alfa Mist (2)/Bring Backs", "Bring Backs", alfa2_id)] {
        let pick = of(id).unwrap_or_else(|| panic!("ar-{id} offered: {picker}"));
        assert_eq!(pick["name"], "Alfa Mist", "{pick}");
        assert_eq!(pick["records"], json!([{ "id": album(&w, dir), "title": title }]), "its records: {pick}");
        assert_eq!(pick["count"], 1, "how many it is credited on: {pick}");
        assert_eq!(pick["ids"], json!([{ "source": "musicbrainz", "id": mbid }]), "the ids it holds: {pick}");
    }
}

/// MATCH.12 (kinds 4, 6): a record's artist changed by hand to another artist. `ar-401` "Smurphy" (its own MusicBrainz id) and `ar-402`
/// "Upgrayedd Smurphy", two people; Hypnosis, Two and Three credited `ar-401` by their files' text "Smurphy" (no id), Paired by
/// `ar-401`'s id; alice's heart on Hypnosis; bob's Out on `ar-401`. The picker: alike names first (an alias's holder once, by its own
/// id), then the rest by search. root changes Hypnosis to `ar-402`: a hand fact with its Undo; the record and its tracks are `ar-402`'s;
/// the answer offers Two and Three, never Paired; alice's heart stays on Hypnosis; bob's Out of `ar-401` no longer hides it, an Out of
/// `ar-402` would. Two ticked is its own Change; Reset on Two gives it back its files' credit; the first Change's Undo puts Hypnosis
/// back. A name no artist here has makes a new artist by the hand, forgotten at its Undo. Never a join; a record credited by an id
/// offered. Red first: no change route (404).
#[tokio::test]
async fn a_records_artist_changed_by_hand_moves_it_and_offers_the_rest() {
    let w = Whole::open_own("dc3a3-match-12").await;
    stepped(&w);
    let who = accounts(&w);
    let (root, alice, bob) = ((who[0].1.0.as_str(), who[0].1.1.as_str()), (who[1].1.0.as_str(), who[1].1.1.as_str()), (who[2].1.0.as_str(), who[2].1.1.as_str()));
    let (smurphy_id, kite_id) = ("aaaa0000-0000-4000-8000-0000000a0401", "aaaa0000-0000-4000-8000-0000000a0404");
    plant(
        &w,
        &[
            by_id("Smurphy/Paired", "Paired", "Smurphy", Some(smurphy_id), 2),
            by_id("Upgrayedd Smurphy/Ebb", "Ebb", "Upgrayedd Smurphy", None, 2),
            by_id("Kite Theory/Shore", "Shore", "Kite Theory", Some(kite_id), 2),
            by_id("Kite Theory/Live", "Live", "Smurphy Kite", Some(kite_id), 1),
            by_id("Glass Harbour/Signal", "Signal", "Glass Harbour", None, 1),
        ]
        .concat(),
    );
    more(&w, &[by_id("Smurphy/Hypnosis", "Hypnosis", "Smurphy", None, 2), by_id("Smurphy/Two", "Two", "Smurphy", None, 1), by_id("Smurphy/Three", "Three", "Smurphy", None, 1)].concat());
    let cat = w.app.library.catalogue();
    let (smurphy, kite) = (holder(&w, smurphy_id), holder(&w, kite_id));
    let upgrayedd = cat.artist_of("Upgrayedd Smurphy").unwrap().expect("Upgrayedd Smurphy");
    let glass = cat.artist_of("Glass Harbour").unwrap().expect("Glass Harbour");
    let [hypnosis, two, three, paired] = ["Hypnosis", "Two", "Three", "Paired"].map(|t| album(&w, &format!("Smurphy/{t}")));
    let credit = |a: &str| cat.record_artists(crate::credits_dc3a::record(a)).unwrap();
    assert_eq!([credit(&hypnosis), credit(&two), credit(&paired)], [[smurphy], [smurphy], [smurphy]], "the fixture: all ar-401's");
    let ud = &w.served.userdata;
    ud.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Album, std::slice::from_ref(&hypnosis), true).unwrap();
    out(&w, bob, &format!("ar-{smurphy}"), "Smurphy").await;
    let songs = songs_in(&w, &["Smurphy/Hypnosis"]);
    assert!(picks(&w, bob, &[]).await.iter().all(|s| !songs.contains(s)), "bob's Out hides Hypnosis");
    // The picker: alike names (an alias's holder by its own id, once), then the rest by search; never ar-401 itself.
    let (status, picker) = ask(&w, root, Method::GET, &format!("/api/artists/ar-{smurphy}/picker?q=glass"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{picker}");
    let rows: Vec<(String, String)> =
        picker["artists"].as_array().into_iter().flatten().map(|a| (a["id"].as_str().unwrap_or_default().to_string(), a["why"].as_str().unwrap_or_default().to_string())).collect();
    let alike: std::collections::BTreeSet<String> = rows.iter().take(2).filter(|(_, why)| why == "alike").map(|(id, _)| id.clone()).collect();
    assert_eq!(alike, [format!("ar-{upgrayedd}"), format!("ar-{kite}")].into_iter().collect(), "alike first, Kite Theory by its alias: {rows:?}");
    assert_eq!(rows.get(2), Some(&(format!("ar-{glass}"), "search".to_string())), "then by search: {rows:?}");
    assert_eq!(rows.len(), 3, "each once, never ar-401: {rows:?}");
    let body = json!({ "record": hypnosis, "into": format!("ar-{upgrayedd}") });
    let (status, refused) = by_hand(&w, alice, "change", smurphy, body.clone()).await;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::FORBIDDEN, Some("Changing a record's artists is for administrators")), "{refused}");
    // Hypnosis is ar-402's.
    let (status, changed) = by_hand(&w, root, "change", smurphy, body).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert!(changed["undo"].as_str().is_some(), "{changed}");
    assert_eq!(listed_set(&changed["result"]["offer"]), [&two, &three].map(String::clone).into_iter().collect(), "the offer: the same evidence, never Paired");
    assert_eq!(credit(&hypnosis), [upgrayedd], "Hypnosis is ar-402's");
    assert!(cat.hand_credit(crate::credits_dc3a::record(&hypnosis)).unwrap().is_some(), "a hand fact");
    let tracks = tracks_credit(&w, &hypnosis);
    let hand = cat.served_credits().unwrap().hand.get(&crate::credits_dc3a::record(&hypnosis)).cloned();
    assert!(tracks.iter().all(|t| *t == [format!("ar-{upgrayedd}")]), "its tracks as the record: {tracks:?} (ar-{upgrayedd} by hand {hand:?}, ar-{smurphy} before)");
    let v = crate::credits_dc3a::view(&w, root, &hypnosis).await;
    assert_eq!(crate::credits_dc3a::artists_of(&v).into_iter().map(|(id, _)| id).collect::<Vec<_>>(), [format!("ar-{upgrayedd}")], "its chips");
    assert_eq!(credit(&two), [smurphy], "an unticked record unchanged");
    assert!(ud.starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Album).unwrap().contains(&hypnosis), "alice's heart stays on the record");
    let shown = picks(&w, bob, &[]).await;
    assert!(songs.iter().all(|s| shown.contains(s)), "bob's Out of ar-401 no longer hides Hypnosis");
    out(&w, bob, &format!("ar-{upgrayedd}"), "Upgrayedd Smurphy").await;
    assert!(picks(&w, bob, &[]).await.iter().all(|s| !songs.contains(s)), "an Out of ar-402 does");
    back(&w, bob, &format!("ar-{upgrayedd}")).await;
    // Two ticked: its own Change; Reset on it.
    let (status, ticked) = by_hand(&w, root, "change", smurphy, json!({ "record": two, "into": format!("ar-{upgrayedd}") })).await;
    assert_eq!(status, StatusCode::OK, "{ticked}");
    assert_ne!(ticked["undo"], changed["undo"], "its own Change");
    assert_eq!(credit(&two), [upgrayedd]);
    let (status, reset) = ask(&w, root, Method::DELETE, &format!("/api/records/{two}/artists"), Value::Null).await;
    assert_eq!((status, credit(&two)), (StatusCode::OK, vec![smurphy]), "Reset gives Two its files' credit: {reset}");
    // The first Change's Undo.
    crate::artists_dc3a2::undo(&w, root, &changed["undo"]).await;
    assert_eq!(credit(&hypnosis), [smurphy], "the Undo puts Hypnosis back");
    // A name no artist here has: a new artist by the hand, forgotten at the Undo.
    let (status, named_new) = by_hand(&w, root, "change", smurphy, json!({ "record": three, "name": "Smurphy Jr" })).await;
    assert_eq!(status, StatusCode::OK, "{named_new}");
    let made = match cat.artists_of_name("Smurphy Jr").unwrap().as_slice() {
        [one] => *one,
        other => panic!("one Smurphy Jr: {other:?}"),
    };
    assert_eq!((credit(&three), named(&w, made).0), (vec![made], "Smurphy Jr".to_string()));
    crate::artists_dc3a2::undo(&w, root, &named_new["undo"]).await;
    assert_eq!(credit(&three), [smurphy]);
    assert!(matches!(cat.artist_state(ArtistId::from_raw(made)).unwrap(), crate::catalogue::ArtistState::Forgotten { .. }), "the artist it made forgotten");
    assert_eq!(cat.artist_state(ArtistId::from_raw(upgrayedd)).unwrap(), crate::catalogue::ArtistState::Known, "never a join");
}
