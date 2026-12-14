//! SCENARIOS-DC1b LC7 (global search follows the libraries' switch) and IS2 (Insights answers fresh after a change it counts), through
//! the router `main` serves, on LC11's world (`lists_dc1b::world`): MUSIC (main) and IN (Incoming); Night Ferry's track 3 in both,
//! Signal only in IN, Two Rooms (Kite Theory) only in MUSIC. LC6 (every list reads one switch) on the label fixture (`labels_fixture`).

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::{send, world};

/// One search for alice with `off` switched off: each kind's total and its items' titles.
async fn search(l: &crate::lists_dc1b::Late, q: &str, off: &[&str]) -> Value {
    let without: String = off.iter().map(|k| format!("&without={}", k.replace('/', "%2F"))).collect();
    let (status, a) = send(&l.w, &l.w.session("alice"), Method::GET, &format!("/api/search?q={}&limit=100{without}", q.replace(' ', "%20")), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{a}");
    a
}

fn titles(a: &Value, kind: &str) -> Vec<String> {
    a["groups"][kind]["items"].as_array().map(|i| i.iter().map(|x| x["title"].as_str().unwrap_or_default().to_string()).collect()).unwrap_or_default()
}

fn total(a: &Value, kind: &str) -> u64 {
    a["groups"][kind]["total"].as_u64().unwrap_or(0)
}

/// Each kind's count agrees with what shows (no hit the count promises that opens to nothing).
fn counts_agree(a: &Value, what: &str) {
    for kind in ["album", "artist", "track"] {
        assert_eq!(total(a, kind), titles(a, kind).len() as u64, "{what}: {kind}'s count against its hits: {}", a["groups"][kind]);
    }
}

/// LC7. Given alice with IN switched off: Signal only in IN, Night Ferry in MUSIC and IN; then with MUSIC off: Kite Theory's records only
/// in MUSIC. When she searches "Signal", "Night Ferry" and "Kite Theory"; Then Signal and its track are not found, Night Ferry is (a
/// copy on), Kite Theory is not with MUSIC off; each kind's count agrees with what shows; with every library on, each is found again.
/// Never a hit that opens to nothing; a count promising more than opens. Red first: album, track and artist hits ignored `without`.
#[tokio::test]
async fn global_search_follows_the_switch() {
    let l = world("lc7").await;
    let (in_key, music) = (l.in_key.clone(), l.w.music_library());
    let on = search(&l, "Signal", &[]).await;
    assert!(titles(&on, "album").contains(&"Signal".to_string()), "every library on: Signal found: {on}");
    let signal = search(&l, "Signal", &[&in_key]).await;
    assert!(!titles(&signal, "album").contains(&"Signal".to_string()), "IN off: Signal not found: {}", signal["groups"]["album"]);
    assert_eq!(total(&signal, "track"), 0, "IN off: Signal's track not found: {}", signal["groups"]["track"]);
    counts_agree(&signal, "Signal, IN off");
    let night = search(&l, "Night Ferry", &[&in_key]).await;
    assert!(titles(&night, "album").contains(&"Night Ferry".to_string()), "a copy on: Night Ferry found: {night}");
    counts_agree(&night, "Night Ferry, IN off");
    let kite = search(&l, "Kite Theory", &[&music]).await;
    assert!(!titles(&kite, "artist").contains(&"Kite Theory".to_string()), "MUSIC off: Kite Theory not found: {}", kite["groups"]["artist"]);
    assert!(!titles(&kite, "album").contains(&"Two Rooms".to_string()), "MUSIC off: Two Rooms not found: {}", kite["groups"]["album"]);
    counts_agree(&kite, "Kite Theory, MUSIC off");
    let kite_on = search(&l, "Kite Theory", &[]).await;
    assert!(titles(&kite_on, "artist").contains(&"Kite Theory".to_string()), "every library on: Kite Theory found: {kite_on}");
}

/// IS2. Given alice's Insights read (and kept); When she adds tracks to her playlist "Drive", then an album arrives into MUSIC, each
/// time opening Insights again; Then each answer counts the change: Drive's tracks among the playlists', the album's track in the
/// library. Never an answer older than a change it counts. Red first: a report was kept 300 s whatever changed.
#[tokio::test]
async fn insights_answers_fresh_after_a_change() {
    let l = world("is2").await;
    let alice = l.w.session("alice");
    let (status, made) = send(&l.w, &alice, Method::POST, "/api/playlists", json!({ "name": "Drive" })).await;
    assert!(status.is_success(), "{made}");
    assert!(made["playlist"].as_str().is_some_and(|id| !id.is_empty()), "Drive made: {made}");
    let insights = || async {
        let (status, i) = send(&l.w, &alice, Method::GET, "/api/insights", Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{i}");
        i
    };
    let before = insights().await;
    assert_eq!(before["playlists"]["distinct_tracks"], 0, "Drive empty: {}", before["playlists"]);
    // Night Ferry's track and Two Rooms', by their lines, written through alice's store (its writes are logged as written).
    let store = l.w.app.playlists.lib().store_for(Some("alice")).unwrap();
    assert!(store.set_entries_if("Drive", &[], &[l.night.clone(), l.two.clone()]).await.unwrap(), "Drive's lines written");
    let after_add = insights().await;
    assert_eq!(after_add["playlists"]["distinct_tracks"], 2, "Drive's tracks counted at once: {}", after_add["playlists"]);
    // An album arrives into MUSIC.
    let tracks = after_add["library"]["tracks"].as_u64().unwrap();
    let rel = "Beckon/Ether/01 Track 1.wav";
    let path = l.w.dir().join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, crate::rights_dc1b::silence()).unwrap();
    let cat = l.w.app.library.catalogue();
    cat.walk_all();
    cat.pretend_read_for_tests();
    let m = cat.folders().id_of(l.w.dir()).unwrap();
    cat.tag_for_tests(m, rel, &[("album", "Ether"), ("albumartist", "Beckon"), ("artist", "Beckon"), ("title", "Track 1"), ("tracknumber", "1")]);
    cat.identify().unwrap();
    l.w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let after_album = insights().await;
    let (_, probe) = send(&l.w, &alice, Method::GET, "/api/insights?without=none", Value::Null).await;
    assert_eq!(probe["library"]["tracks"].as_u64(), Some(tracks + 1), "the fixture: a fresh read counts the album: {}", probe["library"]);
    assert_eq!(after_album["library"]["tracks"].as_u64(), Some(tracks + 1), "the album counted at once: {}", after_album["library"]);
}

/// The names of the albums an artist's page lists (its own and those it appears on), as `cookie` asks with `query`.
async fn artist_albums(w: &crate::whole_router::Whole, cookie: &str, name: &str, query: &str) -> Vec<String> {
    let (status, a) = send(w, cookie, Method::GET, &format!("/api/artists/cratarr?name={}&{query}", name.replace(' ', "%20")), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{a}");
    ["albums", "appears_on"]
        .iter()
        .flat_map(|k| a[*k].as_array().cloned().unwrap_or_default())
        .filter_map(|x| x["name"].as_str().or_else(|| x["title"].as_str()).map(str::to_string))
        .collect()
}

/// LC6. Given alice; Warp's label page lists Night Ferry (in MUSIC only), Glass Harbour's artist page too. When she switches MUSIC off
/// and, before the preference's PUT lands, the label page and the artist page are asked with it; Then both leave Night Ferry out of
/// "In your library": every list reads the switch the request sends (one channel). And with the stored switch MUSIC off but the request
/// sending every library on, both show it. Never the label page answering by the stored switch while the artist page answers by the
/// sent one. Red first: the label page read the stored switch (`ctx.listener().off`).
#[tokio::test]
async fn every_list_reads_one_switch() {
    use crate::labels_fixture::{by, entity_asked, labelled, listed, ties, way};
    const NIGHT_FERRY: &str = "Glass Harbour/Night Ferry";
    let w = crate::whole_router::Whole::open_own("lc6").await;
    let who = crate::artists_dc3a2::accounts(&w);
    let alice = way(&who, "alice");
    crate::credits_dc3a::plant(&w, &labelled(NIGHT_FERRY, "Night Ferry", "Glass Harbour", "Warp", 2));
    let warp = ties(&w, NIGHT_FERRY)[0];
    let music = w.music_library();
    let off = format!("without={}", music.replace('/', "%2F"));
    let label = entity_asked(&w, by(&alice), warp, "from=label").await;
    assert!(listed(&label, "had").contains(&"Night Ferry".to_string()), "the fixture: every library on, Night Ferry in your library: {label}");
    // MUSIC switched off on the device, its PUT not landed: the stored switch has every library on.
    let label = entity_asked(&w, by(&alice), warp, &format!("from=label&{off}")).await;
    let artist = artist_albums(&w, &alice.1, "Glass Harbour", &off).await;
    assert!(!artist.contains(&"Night Ferry".to_string()), "the artist page reads the sent switch: {artist:?}");
    assert!(!listed(&label, "had").contains(&"Night Ferry".to_string()), "the label page reads the sent switch too: {}", label["lists"]);
    // The stored switch MUSIC off, the request every library on: both answer the request's.
    w.app.library.set_hidden_libraries("alice", std::slice::from_ref(&music), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64).unwrap();
    let label = entity_asked(&w, by(&alice), warp, "from=label").await;
    let artist = artist_albums(&w, &alice.1, "Glass Harbour", "").await;
    assert!(artist.contains(&"Night Ferry".to_string()), "the artist page: every library on as sent: {artist:?}");
    assert!(listed(&label, "had").contains(&"Night Ferry".to_string()), "the label page: every library on as sent, never the stored switch: {}", label["lists"]);
}
