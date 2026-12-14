//! SCENARIOS-DC1b step 4 through the router `main` serves: the track's, the playlist's and the crate's entities (TK2, TK8, TK13,
//! TK14, PK1, CT1, CT7), and what they meet (PK3, PK8, CT4, TK7). Two libraries, MUSIC (main) and IN (Incoming); Night Ferry's
//! track 3 (`tr-423`) in both, one track; Signal's track 3 only in IN; Two Rooms' track 1 in MUSIC; a line not matched yet and a
//! line whose file went. alice's "Drive" holds Night Ferry's track 3 by its IN line, Two Rooms', the unmatched line and the gone
//! one, shared with users; bob's "Gym" shared, holding Signal's.

use cratarr_domain::ids::FolderKey;
use axum::body::Body;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::whole_router::Whole;

const NIGHT: &str = "Glass Harbour/Night Ferry/03 Track 3.wav";
const SIGNAL: &str = "Glass Harbour/Signal/03 Track 3.wav";
const TWO: &str = "Kite Theory/Two Rooms/01 Track 1.wav";
const GONE: &str = "Beckon/Lanterns/09 Tidewater.wav";
const UNMATCHED: &str = "Nobody/Nothing/01.mp3";

pub(crate) struct World {
    pub(crate) w: Whole,
    /// Night Ferry's track 3's lines: MUSIC's and IN's.
    night: String,
    night_in: String,
    signal: String,
    two: String,
    /// The song ids: Night Ferry's track 3, Signal's.
    night_song: String,
    signal_song: String,
    /// alice's Drive, bob's Gym, bob's Private (not shared).
    drive: String,
    gym: String,
    private: String,
}

async fn send(w: &Whole, cookie: &str, method: Method, path: &str, body: Value) -> (StatusCode, Value) {
    let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
    w.send(("cookie", cookie), method, path, body).await
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

pub(crate) async fn world(name: &str, genre: &[(&str, &str)]) -> World {
    world_of(Whole::open_with_incoming(name).await, genre).await
}

/// The world over `w`'s two libraries (IN Incoming, or MORE main).
async fn world_of(w: Whole, genre: &[(&str, &str)]) -> World {
    // As `main` wires it: whoever listens hears by their switch.
    w.served.set_incoming(w.app.incoming.clone());
    for user in ["alice", "bob", "carol"] {
        w.served.users.from_directory(user, false, None).unwrap();
    }
    let (music, inc) = (w.dir().to_path_buf(), w.incoming_dir());
    let wav = crate::rights_dc1b::silence();
    for path in [music.join(NIGHT), inc.join(NIGHT), inc.join(SIGNAL), music.join(TWO), music.join(GONE)] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &wav).unwrap();
    }
    let cat = w.app.library.catalogue();
    cat.walk_all();
    cat.pretend_read_for_tests();
    let folders = cat.folders();
    let (m, i) = (folders.id_of(&music).expect("MUSIC's folder"), folders.id_of(&inc).expect("IN's folder"));
    for (folder, rel, album, artist) in [(m, NIGHT, "Night Ferry", "Glass Harbour"), (i, NIGHT, "Night Ferry", "Glass Harbour"), (i, SIGNAL, "Signal", "Glass Harbour"), (m, TWO, "Two Rooms", "Kite Theory"), (m, GONE, "Lanterns", "Beckon")] {
        let file = rel.rsplit('/').next().unwrap().trim_end_matches(".wav");
        let (number, title) = (file[..2].trim_start_matches('0').to_string(), file[3..].to_string());
        let mut tags = vec![("album", album), ("albumartist", artist), ("artist", artist), ("title", title.as_str()), ("tracknumber", number.as_str())];
        if album == "Night Ferry" {
            tags.extend_from_slice(genre);
        }
        cat.tag_for_tests(folder, rel, &tags);
    }
    cat.identify().unwrap();
    cat.give_track_for_tests(i, NIGHT, cat.track_of(m, NIGHT).unwrap());
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let line = |folder: i64, rel: &str| cat.line_of(FolderKey::of_row(folder), rel).unwrap();
    let (night, night_in, signal, two, gone) = (line(m.number(), NIGHT), line(i.number(), NIGHT), line(i.number(), SIGNAL), line(m.number(), TWO), line(m.number(), GONE));
    let made = |owner: Option<&'static str>, name: &'static str, lines: Vec<String>| {
        let store = w.app.playlists.lib().store_for(owner).unwrap();
        async move {
            store.create(name).await.unwrap();
            assert!(store.set_entries_if(name, &[], &lines).await.unwrap());
            store.key(name).as_str().to_string()
        }
    };
    let drive = made(Some("alice"), "Drive", vec![night_in.clone(), two.clone(), UNMATCHED.to_string(), gone.clone()]).await;
    let gym = made(Some("bob"), "Gym", vec![signal.clone()]).await;
    let private = made(Some("bob"), "Private", vec![two.clone()]).await;
    w.served.userdata.set_playlist_shared(&cratarr_domain::ids::PlaylistKey::Id(cratarr_domain::ids::PlaylistId::from_raw(drive.clone())), true).unwrap();
    w.served.userdata.set_playlist_shared(&cratarr_domain::ids::PlaylistKey::Id(cratarr_domain::ids::PlaylistId::from_raw(gym.clone())), true).unwrap();
    // The gone line's file goes after it was written.
    std::fs::remove_file(music.join(GONE)).unwrap();
    cat.walk_all();
    World {
        night_song: cat.track_of_line(&night).unwrap(),
        signal_song: cat.track_of_line(&signal).unwrap(),
        night,
        night_in,
        signal,
        two,
        drive,
        gym,
        private,
        w,
    }
}

/// An answer's actions' and links' names.
fn names(e: &Value) -> Vec<String> {
    let of = |k: &str| e[k].as_array().map(|a| a.iter().map(|x| x["name"].as_str().unwrap_or_default().to_string()).collect::<Vec<_>>()).unwrap_or_default();
    of("actions").into_iter().chain(of("links")).collect()
}

fn titles(e: &Value) -> Vec<String> {
    let of = |k: &str| e[k].as_array().map(|a| a.iter().map(|x| x["title"].as_str().unwrap_or_default().to_string()).collect::<Vec<_>>()).unwrap_or_default();
    of("actions").into_iter().chain(of("links")).collect()
}

fn sections(e: &Value) -> Vec<String> {
    e["sections"].as_array().map(|a| a.iter().map(|s| s.as_str().unwrap_or_default().to_string()).collect()).unwrap_or_default()
}

/// TK2. Given `tr-423` and alice; When she asks `GET /api/tracks/cratarr/tr-423?from=<place>&in=<id>` for each place: one entity,
/// its properties (title, credit, its record's id and type word, duration, `has_versions`), its state, its actions with their
/// addresses and its sections in the sheets' one order; from Drive (hers) "Remove from Drive" in its context, from a crate "Glass
/// Harbour not in this crate"; from the record's panel no Go to its record; Edit and Find a better copy… root's alone. Never a context
/// action for one not the list's owner (bob from Drive); Cratarr asked for a device's or another server's track. Red first: no
/// route (the page decides every entry, TM:470-549).
#[tokio::test]
async fn a_tracks_sheet_is_the_servers_by_place() {
    let x = world("tk2", &[]).await;
    let (alice, bob, root) = (x.w.session("alice"), x.w.session("bob"), x.w.session("me"));
    let track = |cookie: String, query: String| {
        let w = &x.w;
        let path = format!("/api/tracks/cratarr/{}?{query}", x.night_song);
        async move { send(w, &cookie, Method::GET, &path, Value::Null).await }
    };
    let (status, e) = track(alice.clone(), format!("from=playlist&in={}", x.drive)).await;
    assert_eq!(status, StatusCode::OK, "{e}");
    assert_eq!((e["class"].as_str(), e["id"].as_str()), (Some("track"), Some(x.night_song.as_str())));
    assert!(e["rev"].is_i64() && e["epoch"].is_string(), "{e}");
    let p = &e["properties"];
    assert_eq!((p["title"].as_str(), p["credit"].as_str()), (Some("Track 3"), Some("Glass Harbour")), "{p}");
    assert!(p["record"].as_str().is_some_and(|r| r.starts_with("al-")), "{p}");
    assert!(p["word"].is_string() && p.get("duration").is_some() && p["has_versions"].is_boolean(), "{p}");
    assert_eq!(e["state"]["is"].as_str(), Some("playable"), "{e}");
    let got = names(&e);
    for name in ["play_next", "add_to_queue", "start_radio", "remove_from_list", "go_record", "go_artist", "favourite", "rating", "add_to_playlist", "download", "share", "info", "web_search", "genius_search"] {
        assert!(got.contains(&name.to_string()), "alice from Drive: {name} in {got:?}");
    }
    assert!(titles(&e).contains(&"Remove from Drive".to_string()), "{:?}", titles(&e));
    for never in ["edit", "find_better_copy"] {
        assert!(!got.contains(&never.to_string()), "never the page's me.admin: {never}");
    }
    assert_eq!(sections(&e)[..3], ["head", "play", "context"], "{:?}", sections(&e));
    // Each action's address on the server (a track's rating: OpenSubsonic's `setRating`, today's one door), and its away mark.
    let on_server = |h: &str| h.starts_with("/api/") || h.starts_with("/rest/");
    assert!(e["actions"].as_array().unwrap().iter().all(|a| on_server(a["href"].as_str().unwrap()) && a["away"].is_boolean()), "{e}");

    let (_, e) = track(bob.clone(), format!("from=playlist&in={}", x.drive)).await;
    assert!(!names(&e).contains(&"remove_from_list".to_string()) && !sections(&e).contains(&"context".to_string()), "bob from Drive: {e}");
    let (_, e) = track(alice.clone(), "from=crate&in=unlisted".into()).await;
    assert!(titles(&e).contains(&"Glass Harbour not in this crate".to_string()), "{:?}", titles(&e));
    let (_, e) = track(alice.clone(), "from=library".into()).await;
    assert!(!names(&e).contains(&"go_record".to_string()), "from its record's panel: no Go to it");
    let (_, e) = track(root.clone(), "from=search".into()).await;
    let got = names(&e);
    assert!(got.contains(&"go_record".to_string()) && got.contains(&"edit".to_string()) && got.contains(&"find_better_copy".to_string()), "root from search: {got:?}");
    for from in ["search", "home", "player", "work", "downloads", "several"] {
        let (status, e) = track(alice.clone(), format!("from={from}")).await;
        assert_eq!((status, sections(&e).first().map(String::as_str)), (StatusCode::OK, Some("head")), "{from}: {e}");
    }
    // DOMAIN-CORE §14: a device's or another server's track has no Cratarr answer.
    let (status, _) = send(&x.w, &alice, Method::GET, "/api/tracks/device/12?from=player", Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// TK8. Given Drive's line 3 (not matched yet) and line 4 (its file gone, "Tidewater" remembered); When alice opens each line's sheet
/// (`GET /api/playlists/{id}/lines/{line id}`, its row's `entry_id`: DC1b.5): the one track sheet, its head the row's title and its state line in the existing words
/// ("Not matched yet", "Missing file"), its actions Remove from Drive, Repair… and Web search, Go to its record only where the
/// remembered record is (line 4); bob, from Drive shared: Web search only. Never Play, Play next, Add to queue, Favourite, Add to
/// playlist or Download… for a line with no playable file. Red first: no route (PV:2999 returns before the menu).
#[tokio::test]
async fn a_line_without_a_track_answers_its_sheet() {
    let x = world("tk8", &[]).await;
    let (alice, bob) = (x.w.session("alice"), x.w.session("bob"));
    // Each line's own id, as Drive's rows carry it (the route takes a line's id, never its place: DC1b.5).
    let (status, rows) = send(&x.w, &alice, Method::GET, &format!("/api/playlists/{}/rows?source=cratarr", x.drive), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{rows}");
    let ids: Vec<String> = rows["rows"].as_array().unwrap().iter().map(|r| r["entry_id"].as_str().unwrap_or("none").to_string()).collect();
    let line = |cookie: &str, at: usize| {
        let id = ids.get(at).cloned().unwrap_or_else(|| "e-not-there".into());
        let (w, path, cookie) = (&x.w, format!("/api/playlists/{}/lines/{id}", x.drive), cookie.to_string());
        async move { send(w, &cookie, Method::GET, &path, Value::Null).await }
    };
    let set = |e: &Value| names(e).into_iter().collect::<std::collections::BTreeSet<String>>();
    let want = |n: &[&str]| n.iter().map(|x| x.to_string()).collect::<std::collections::BTreeSet<String>>();
    let (status, e) = line(&alice, 2).await;
    assert_eq!(status, StatusCode::OK, "{e}");
    assert_eq!((e["properties"]["title"].as_str(), e["state"]["words"].as_str()), (Some("01.mp3"), Some("Not matched yet")), "{e}");
    assert_eq!(set(&e), want(&["remove_from_list", "repair", "web_search"]), "line 3");
    let (status, e) = line(&alice, 3).await;
    assert_eq!(status, StatusCode::OK, "{e}");
    assert_eq!((e["properties"]["title"].as_str(), e["state"]["words"].as_str()), (Some("Tidewater"), Some("Missing file")), "{e}");
    assert_eq!(set(&e), want(&["remove_from_list", "repair", "go_record", "web_search"]), "line 4");
    let (_, e) = line(&bob, 2).await;
    assert_eq!(set(&e), want(&["web_search"]), "bob: Web search only");
    let (status, _) = line(&alice, 9).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a line not there");
}

/// TK13 (a guard; T-DC1b-20). Given `tr-423` in MUSIC and MORE, both main; alice with MUSIC switched off, bob with none off; When
/// each opens Info (`GET /api/track/cratarr/tr-423/details`, the entity's `info` address): the file facts of the copy that plays for
/// each, MORE's for alice, MUSIC's for bob. Never a copy in a library switched off for the viewer. Green today; an entity that read
/// Info from the record's first copy would break it.
#[tokio::test]
async fn info_shows_the_copy_that_plays_for_the_viewer() {
    let x = world_of(Whole::open_with_more("tk13").await, &[]).await;
    let music_key = x.w.music_library();
    x.w.app.library.set_hidden_libraries("alice", &[music_key], now_ms()).unwrap();
    let details = format!("/api/track/cratarr/{}/details", x.night_song);
    for (who, from_in) in [("alice", true), ("bob", false)] {
        let cookie = x.w.session(who);
        let (status, d) = send(&x.w, &cookie, Method::GET, &details, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{who}: {d}");
        assert_eq!(d["folder"].as_str().is_some_and(|f| f.ends_with("-in")), from_in, "{who}: {d}");
        assert_eq!(d["path"].as_str(), Some(NIGHT), "{who}: {d}");
    }
    let alice = x.w.session("alice");
    let (status, e) = send(&x.w, &alice, Method::GET, &format!("/api/tracks/cratarr/{}?from=search", x.night_song), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{e}");
    let info = e["actions"].as_array().unwrap().iter().find(|a| a["name"] == "info").cloned().unwrap_or_default();
    assert_eq!(info["href"].as_str(), Some(details.as_str()), "Info is the copy that plays for the viewer: {e}");
}

/// TK14's Never through the router (T-DC1b-21). Given `tr-423`'s files' genres Dub, Dub Techno and Electronic; When alice opens its
/// sheet: Go to <genre> never names Dub or Dub Techno (styles under GEN) nor opens `crate:genre:Dub`, and offers at most two, each
/// opening its `crate:genre:` crate. The harness builds its facts' words layer as production does (G3: its catalogue holds its
/// server, `Catalogue::attach_server`), so GEN's own word for these files (Electronic) may be offered here, never Dub or Dub
/// Techno; GEN's mapping itself is `go_to_genre_names_the_tracks_genres_as_gen_holds_them`'s (base, words.rs). Red first: no route (the page's TM:324 offers the file's first two genres, raw).
#[tokio::test]
async fn go_to_genre_never_names_a_raw_file_genre() {
    let x = world("tk14", &[("genre", "Dub"), ("genre", "Dub Techno"), ("genre", "Electronic")]).await;
    let alice = x.w.session("alice");
    let (status, e) = send(&x.w, &alice, Method::GET, &format!("/api/tracks/cratarr/{}?from=search", x.night_song), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{e}");
    let genres: Vec<(String, String)> = e["links"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["name"] == "go_genre")
        .map(|l| (l["title"].as_str().unwrap().to_string(), l["href"].as_str().unwrap().to_string()))
        .collect();
    assert!(genres.len() <= 2, "{e}");
    assert!(genres.iter().all(|(t, h)| t != "Go to Dub" && t != "Go to Dub Techno" && h.starts_with("crate:genre:") && h != "crate:genre:Dub"), "{e}");
}

/// PK1. Given bob's Gym, shared; When alice opens its sheet (`GET /api/playlists/pl-b1`): its head "Gym", the owner's chip "bob", its
/// count; its actions for her Play, Shuffle, Start radio, View, Favourite, Pin, Copy to my playlists, Download…, Sync to this device,
/// Share, Info, and none of Rename, Spoken as…, Edit, Repair…, Delete, Shared with other users. bob's Private, not shared: not
/// there for her. Never a stand-in drawn from a map point; the head naming the playlist by its id. Red first: no `GET` of one
/// playlist (InsightsMap's stand-in, PM:166-170).
#[tokio::test]
async fn a_playlists_sheet_is_the_servers() {
    let x = world("pk1", &[]).await;
    let (alice, bob) = (x.w.session("alice"), x.w.session("bob"));
    let (status, e) = send(&x.w, &alice, Method::GET, &format!("/api/playlists/{}?from=playlists", x.gym), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{e}");
    assert_eq!((e["class"].as_str(), e["id"].as_str()), (Some("playlist"), Some(x.gym.as_str())));
    let p = &e["properties"];
    assert_eq!((p["name"].as_str(), p["owner"].as_str(), p["count"].as_u64(), p["shared"].as_bool(), p["mine"].as_bool()), (Some("Gym"), Some("bob"), Some(1), Some(true), Some(false)), "{p}");
    let got: std::collections::BTreeSet<String> = names(&e).into_iter().collect();
    let want: std::collections::BTreeSet<String> =
        ["play", "shuffle", "start_radio", "view", "favourite", "pin", "copy_to_mine", "download", "sync", "share", "info"].iter().map(|x| x.to_string()).collect();
    assert_eq!(got, want, "alice on Gym");
    let (_, e) = send(&x.w, &bob, Method::GET, &format!("/api/playlists/{}", x.gym), Value::Null).await;
    for name in ["rename", "spoken_as", "edit", "repair", "delete", "shared_with_users"] {
        assert!(names(&e).contains(&name.to_string()), "bob's own: {name}");
    }
    let (status, _) = send(&x.w, &alice, Method::GET, &format!("/api/playlists/{}", x.private), Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "another's not shared: not there");
}

/// PK3 (T-DC1b-7), the copy's half. Given alice's Drive shared, bob with a "Drive" of his own; When bob copies alice's Drive: the
/// answer names the copy by its own free name, "Drive 2", with its id and Undo; carol, with no Drive, copies it as "Drive". Never an
/// id where a name belongs. Red first: the copy answers its id only (api.rs:4310-4313).
#[tokio::test]
async fn a_copy_answers_its_own_name() {
    let x = world("pk3-copy", &[]).await;
    let store = x.w.app.playlists.lib().store_for(Some("bob")).unwrap();
    store.create("Drive").await.unwrap();
    let (status, a) = send(&x.w, &x.w.session("bob"), Method::POST, &format!("/api/playlists/{}/copy", x.drive), Value::Null).await;
    assert_eq!(status, StatusCode::CREATED, "{a}");
    assert_eq!(a["name"].as_str(), Some("Drive 2"), "{a}");
    assert_eq!(a["playlist"].as_str(), Some(store.key("Drive 2").as_str()), "{a}");
    assert!(a["undo"].is_string(), "{a}");
    let (_, a) = send(&x.w, &x.w.session("carol"), Method::POST, &format!("/api/playlists/{}/copy", x.drive), Value::Null).await;
    assert_eq!(a["name"].as_str(), Some("Drive"), "{a}");
}

/// PK3, the like crate's half. Given alice's Drive; When she opens "Sounds like" for it (`like:list:<Drive's id>`), then renames
/// Drive to "Road": the crate is named "Sounds like Drive", then "Sounds like Road", by the server. Never its id in its name. Red
/// first: the crate's name is the id's last part (cr.rs:1228).
#[tokio::test]
async fn a_like_crate_of_a_playlist_is_named_by_its_name() {
    let x = world("pk3-like", &[]).await;
    let alice = x.w.session("alice");
    let like = format!("/api/crates/like:list:{}", x.drive);
    let (status, c) = send(&x.w, &alice, Method::GET, &like, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{c}");
    assert_eq!(c["name"].as_str(), Some("Sounds like Drive"), "{c}");
    let (status, r) = send(&x.w, &alice, Method::POST, &format!("/api/playlists/{}/rename", x.drive), json!({ "to": "Road" })).await;
    assert_eq!(status, StatusCode::OK, "{r}");
    let (_, c) = send(&x.w, &alice, Method::GET, &like, Value::Null).await;
    assert_eq!(c["name"].as_str(), Some("Sounds like Road"), "{c}");
}

/// PK3, the crate's refusal. Given a crate id alice no longer has (another tab deleted it); When she deletes it: refused in a
/// crate's words, "That crate is gone.", a 404. Never "unknown playlist". Red first: `ToggleError::UnknownPlaylist` (cr.rs:1921-1923).
#[tokio::test]
async fn deleting_a_crate_not_there_says_crate() {
    let x = world("pk3-crate", &[]).await;
    let (status, a) = send(&x.w, &x.w.session("alice"), Method::DELETE, "/api/crates/c19a0000009", Value::Null).await;
    assert_eq!((status, a["error"].as_str()), (StatusCode::NOT_FOUND, Some("That crate is gone.")), "{a}");
}

/// CT1 (T-DC1b-4). Given alice; When she opens the sheet of each kind (`GET /api/crates/{id}`): its name, the server's for every
/// kind, its count, its actions from `decide()` and its sections; an own crate's Edit and Delete; `unlisted`'s none; a genre crate
/// offers Save as playlist and Sync to this device. Never a head showing an id; a kind with no count. Red first: `/api/crates/{id}`
/// answers the definition alone (CM:52, CM:60-67's `rows?limit=1`).
#[tokio::test]
async fn every_crate_kind_answers_its_entity() {
    let x = world("ct1", &[("genre", "Electronic")]).await;
    let alice = x.w.session("alice");
    let (status, made) = send(&x.w, &alice, Method::POST, "/api/crates", json!({ "name": "Dub", "conditions": [] })).await;
    assert!(status.is_success(), "{made}");
    let own = made["id"].as_str().unwrap().to_string();
    for (id, name) in [(own.as_str(), "Dub"), ("unlisted", "Unlisted"), ("genre:Electronic", "Electronic"), ("home:new", "New for you")] {
        let (status, e) = send(&x.w, &alice, Method::GET, &format!("/api/crates/{id}"), Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{id}: {e}");
        assert_eq!((e["class"].as_str(), e["id"].as_str(), e["name"].as_str()), (Some("crate"), Some(id), Some(name)), "{id}: {e}");
        assert!(e["count"].is_u64(), "{id}: a count: {e}");
        assert_eq!(sections(&e).first().map(String::as_str), Some("head"), "{id}");
        assert!(!names(&e).is_empty(), "{id}: its actions");
    }
    let got = |e: &Value, n: &str| names(e).contains(&n.to_string());
    let (_, e) = send(&x.w, &alice, Method::GET, &format!("/api/crates/{own}"), Value::Null).await;
    assert!(got(&e, "edit") && got(&e, "delete"), "{e}");
    let (_, e) = send(&x.w, &alice, Method::GET, "/api/crates/unlisted", Value::Null).await;
    assert!(!got(&e, "edit") && !got(&e, "delete") && got(&e, "save_as_playlist"), "{e}");
    let (_, e) = send(&x.w, &alice, Method::GET, "/api/crates/genre:Electronic", Value::Null).await;
    assert!(got(&e, "save_as_playlist") && got(&e, "sync"), "a genre crate is a crate: {e}");
}

/// CT7 (T-DC1b-5). Given `genre:Electronic` opened from Night Ferry's chip (MUSIC); When root, alice and bob open its sheet
/// (`?record=al-<n>`): "Remove from this record" for root alone, as `decide()`'s Edit has it; and `PUT /api/albums/overrides` asks
/// the same: alice's and bob's refused 403 in the record's words, root's done. Never the page offering it to administrators while
/// the server lets an own music's owner (their record: the domain's `remove_from_this_record_is_offered_by_edit`). Red first: no
/// entity offers it.
#[tokio::test]
async fn remove_from_this_record_follows_edit() {
    let x = world("ct7", &[("genre", "Electronic")]).await;
    let (alice, root) = (x.w.session("alice"), x.w.session("me"));
    // Night Ferry's record, as Drive's rows name it.
    let (_, rows) = send(&x.w, &alice, Method::GET, &format!("/api/playlists/{}/rows?source=cratarr", x.drive), Value::Null).await;
    let record = rows["rows"][0]["album_id"].as_str().unwrap_or_default().to_string();
    assert!(record.starts_with("al-"), "{rows}");
    let sheet = |cookie: String| {
        let (w, path) = (&x.w, format!("/api/crates/genre:Electronic?record={record}"));
        async move { names(&send(w, &cookie, Method::GET, &path, Value::Null).await.1).contains(&"remove_from_record".to_string()) }
    };
    assert!(sheet(root.clone()).await, "root may");
    assert!(!sheet(alice.clone()).await, "alice may not: MUSIC's record");
    assert!(!sheet(x.w.session("bob")).await, "bob may not");
    let body = json!({ "albums": [record], "set": { "genres": [] } });
    let (status, a) = send(&x.w, &alice, Method::PUT, "/api/albums/overrides", body.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{a}");
    let (status, a) = send(&x.w, &root, Method::PUT, "/api/albums/overrides", body).await;
    assert_eq!(status, StatusCode::OK, "{a}");
}

/// A record's facts set by hand refuse in `check()`'s words, 400, before anything is written (SCENARIOS-S3 T1: a refusal is
/// part of the wire, kept word for word as the request is typed): a fact of no such name, null or not; a type not of the
/// set, named as the set is; the first of several by the fact's name; nothing to set. A type is read trimmed, in any case.
#[tokio::test]
async fn record_facts_by_hand_refuse_in_their_words() {
    let x = world("ov1", &[("genre", "Electronic")]).await;
    let root = x.w.session("me");
    let (_, rows) = send(&x.w, &root, Method::GET, &format!("/api/playlists/{}/rows?source=cratarr", x.drive), Value::Null).await;
    let record = rows["rows"][0]["album_id"].as_str().unwrap_or_default().to_string();
    assert!(record.starts_with("al-"), "{rows}");
    let refused = [
        (json!({ "colour": "red" }), "colour cannot be set."),
        (json!({ "colour": null }), "colour cannot be set."),
        (json!({ "type": "LP" }), "A type is album, ep, single, broadcast or other."),
        (json!({ "year": "soon", "colour": 1 }), "colour cannot be set."),
        (json!({ "year": "soon" }), "A year is a number."),
        (json!({ "genres": "House" }), "genres is a list."),
        (json!({ "secondary": ["bootleg"] }), "bootleg is not a secondary type."),
        (json!({ "classical": "yes" }), "classical is yes or no."),
        (json!({}), "Name the records and what to set."),
    ];
    for (set, words) in refused {
        let (status, a) = send(&x.w, &root, Method::PUT, "/api/albums/overrides", json!({ "albums": [record], "set": set })).await;
        assert_eq!((status, a), (StatusCode::BAD_REQUEST, json!({ "error": words })), "{set}");
    }
    let (status, a) = send(&x.w, &root, Method::PUT, "/api/albums/overrides", json!({ "albums": [record], "set": { "type": " EP " } })).await;
    assert_eq!((status, a["albums"][record.as_str()]["type"].clone()), (StatusCode::OK, json!("ep")), "{a}");
}

/// CT4 (T-DC1b-31). Given `unlisted` and `genre:Electronic`, fixed; When alice sets a picture on `unlisted`, bob and root open it,
/// bob sets his own on `genre:Electronic`, and alice removes hers: each account's picture is its own: alice sees hers, bob and root
/// none (the crate's covers); bob's on `genre:Electronic` shows for him alone; any account sets and removes its own. Never one
/// account's picture on another's crate; an administrator's picture of a fixed crate shown to every account. Red first: one folder
/// for every account, keyed by the crate's id (cr.rs:1017-1019), a built-in's picture the administrators' (`may_picture`).
#[tokio::test]
async fn a_crates_picture_is_its_accounts() {
    let x = world("ct4", &[("genre", "Electronic")]).await;
    let (alice, bob, root) = (x.w.session("alice"), x.w.session("bob"), x.w.session("me"));
    let set = |cookie: String, id: &'static str| {
        let (w, body) = (&x.w, TINY_PNG.to_vec());
        async move {
            let req = axum::http::Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/crates/{id}/image"))
                .header("cookie", cookie)
                .header("content-type", "image/png")
                .body(Body::from(body))
                .unwrap();
            tower::ServiceExt::oneshot(w.router.clone(), req).await.unwrap().status()
        }
    };
    let has = |cookie: String, id: &'static str| {
        let w = &x.w;
        async move {
            let req = axum::http::Request::builder().method(Method::GET).uri(format!("/api/crates/{id}/image")).header("cookie", cookie).body(Body::empty()).unwrap();
            tower::ServiceExt::oneshot(w.router.clone(), req).await.unwrap().status() == StatusCode::OK
        }
    };
    assert!(set(alice.clone(), "unlisted").await.is_success(), "alice sets her own picture of a fixed crate");
    assert!(has(alice.clone(), "unlisted").await, "alice sees hers");
    assert!(!has(bob.clone(), "unlisted").await && !has(root.clone(), "unlisted").await, "bob and root see the crate's covers");
    assert!(set(bob.clone(), "genre:Electronic").await.is_success());
    assert!(has(bob.clone(), "genre:Electronic").await && !has(alice.clone(), "genre:Electronic").await, "bob's for him alone");
    let req = axum::http::Request::builder().method(Method::DELETE).uri("/api/crates/unlisted/image").header("cookie", alice.clone()).body(Body::empty()).unwrap();
    assert!(tower::ServiceExt::oneshot(x.w.router.clone(), req).await.unwrap().status().is_success());
    assert!(!has(alice.clone(), "unlisted").await, "removed: her crate's covers again");
    assert!(has(bob.clone(), "genre:Electronic").await, "bob's untouched");
}

/// A 1x1 PNG.
pub(crate) const TINY_PNG: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00,
    0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D,
    0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// TK7 (with GEN.58). Given root, an administrator, on `tr-423`; When root asks for Adjust BPM's plan (`PUT /api/tempo`): refused,
/// "Quiet until 0.19", GEN.58's words and status, and no run starts; the one track sheet offers no Adjust BPM. Never a BPM tag
/// written by any route in 0.18 (but a 0.17 run's Undo). Red first: the route starts a run (app_playlists.rs:11-19).
#[tokio::test]
async fn adjust_bpm_is_quiet_until_019() {
    let x = world("tk7", &[]).await;
    let root = x.w.session("me");
    let (status, a) = send(&x.w, &root, Method::PUT, "/api/tempo", json!({ "source": "cratarr", "ids": [x.night_song], "adjust": "double" })).await;
    assert_eq!((status, a["error"].as_str()), (StatusCode::CONFLICT, Some("Quiet until 0.19")), "{a}");
    let (status, runs) = send(&x.w, &root, Method::GET, "/api/file-changes/runs", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{runs}");
    assert!(runs.as_array().is_none_or(|r| r.is_empty()) && runs["runs"].as_array().is_none_or(|r| r.is_empty()), "no run starts: {runs}");
    let (_, e) = send(&x.w, &root, Method::GET, &format!("/api/tracks/cratarr/{}?from=search", x.night_song), Value::Null).await;
    assert!(!names(&e).iter().any(|n| n.contains("bpm") || n.contains("tempo")), "{e}");
    assert!(names(&e).contains(&"find_better_copy".to_string()), "Find a better copy… stays: {e}");
}

/// PK8. Given root's Evening; When root links it to the media servers' shared copy from its Sync tab (`PUT
/// /api/playlists/<Evening's id>/link?target=shared`), then renames it Dusk: the link is kept for its id; Dusk's sheet shows it. Never
/// "unknown playlist" for a playlist root owns; a link lost by a rename. Red first: `SyncService::link` looks its id up as a name
/// (sync.rs:411-418, st-pl:521-527).
#[tokio::test]
async fn a_playlist_links_by_its_id() {
    let x = world("pk8", &[]).await;
    let root = x.w.session("me");
    let store = x.w.app.playlists.lib().store_for(None).unwrap();
    store.create("Evening").await.unwrap();
    let evening = store.key("Evening").as_str().to_string();
    let (status, a) = send(&x.w, &root, Method::PUT, &format!("/api/playlists/{evening}/link?target=shared"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{a}");
    let shown = |e: &Value| e["properties"]["links"].as_array().is_some_and(|l| l.iter().any(|k| k["target"] == "shared"));
    let (_, e) = send(&x.w, &root, Method::GET, &format!("/api/playlists/{evening}"), Value::Null).await;
    assert!(shown(&e), "Evening's sheet shows its link: {e}");
    // Kept by its id (UG3's link half, the ruling in DC1b.6), never by its name.
    let state = x.w.app.playlists.sync().state_for_tests();
    assert_eq!(state.target_keys_for_tests(), vec![evening.clone()], "the link kept by Evening's id");
    let (status, r) = send(&x.w, &root, Method::POST, &format!("/api/playlists/{evening}/rename"), json!({ "to": "Dusk" })).await;
    assert_eq!(status, StatusCode::OK, "{r}");
    let (_, e) = send(&x.w, &root, Method::GET, &format!("/api/playlists/{evening}"), Value::Null).await;
    assert_eq!(e["properties"]["name"].as_str(), Some("Dusk"), "{e}");
    assert!(shown(&e), "Dusk's sheet shows the link: {e}");
    assert_eq!(state.target_keys_for_tests(), vec![evening.clone()], "a rename leaves the link by its id");
}

#[allow(dead_code)]
fn unused(x: &World) -> (&str, &str, &str, &str, &str) {
    (&x.night, &x.night_in, &x.signal, &x.two, &x.signal_song)
}

/// The Filter sheet's axes as disjunctive facets (the owner, 2026-12-11, by question: the Filter sheet follows the crate editor's
/// 2026-12-08 rule, amending decision 0061's counts over all its items). Given alice's Drive (Night Ferry's track, Two Rooms', and
/// two lines that show nothing) and Night Ferry's genre tag Dub (a style in its facts); When the Filter sheet asks Drive's answer with
/// Style Dub on; Then Artist counts only what Style Dub holds (Kite Theory 0, last, still there) and Style, its own condition left
/// out, counts as with none. Red first: the axes count every item, whatever the conditions.
#[tokio::test]
async fn the_filter_sheets_axes_count_over_what_its_other_conditions_hold() {
    let x = world("filter-facets", &[("genre", "Dub")]).await;
    let alice = x.w.session("alice");
    let asked = |conditions: Value| {
        let (w, alice, drive) = (&x.w, alice.clone(), x.drive.clone());
        async move {
            let (status, f) = send(w, &alice, Method::POST, "/api/filter", json!({ "list": { "kind": "playlist", "id": drive }, "conditions": conditions })).await;
            assert_eq!(status, StatusCode::OK, "{f}");
            f
        }
    };
    let counts = |f: &Value, key: &str| -> Vec<(String, u64)> {
        let a = f["axes"].as_array().unwrap().iter().find(|a| a["key"] == key).unwrap();
        let values = a["values"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string());
        values.zip(a["counts"].as_array().map(Vec::as_slice).unwrap_or_default().iter().map(|n| n.as_u64().unwrap())).collect()
    };
    let dub = json!([{ "axis": "style", "not": false, "value": { "kind": "any_of", "values": ["Dub"] } }]);
    let (all, dubbed) = (asked(json!([])).await, asked(dub).await);
    let kite = |f: &Value| counts(f, "artist").into_iter().find(|(v, _)| v == "Kite Theory").map(|(_, n)| n);
    assert_eq!(kite(&all), Some(1), "Two Rooms on Drive: {:?}", counts(&all, "artist"));
    assert_eq!(kite(&dubbed), Some(0), "Style Dub on: Kite Theory's track is not Dub, still there: {:?}", counts(&dubbed, "artist"));
    assert_eq!(counts(&dubbed, "artist").last().map(|(v, _)| v.as_str()), Some("Kite Theory"), "a value at 0 last");
    assert_eq!(counts(&dubbed, "style"), counts(&all, "style"), "Style's own condition left out of Style's counts");
}
