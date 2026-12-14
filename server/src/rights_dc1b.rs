//! SCENARIOS-DC1b part 1 through the router `main` serves: "Change playlists" holds on every door (RI2), "Offline" on every door
//! that keeps music and never on playback (RI3), and a reading key changes nothing (RI5's door half). The rights are the domain's
//! `decide()` (RI1); these ask each door as the fixture's accounts.

use cratarr_domain::ids::FolderKey;
use cratarr_domain::ids::AccountId;
use axum::body::Body;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::whole_router::Whole;

const PLAYLISTS: &str = "Changing playlists is not on for this account.";
const OFFLINE: &str = "Downloading is not on for this account.";

async fn send(w: &Whole, cookie: &str, method: Method, path: &str, body: Value) -> (StatusCode, Value) {
    let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
    w.send(("cookie", cookie), method, path, body).await
}

/// The fixture's accounts beside the administrator `me` (root): alice, bob, carol and dave, users with every right of the Users
/// panel until a test turns some off.
async fn accounts(name: &str) -> Whole {
    let w = Whole::open(name).await;
    for user in ["alice", "bob", "carol", "dave"] {
        w.served.users.from_directory(user, false, None).unwrap();
    }
    w
}

/// An account's playlists' store: the administrator `me`'s are the first administrator's.
fn store_of(w: &Whole, owner: &str) -> std::sync::Arc<crate::playlists::Store> {
    w.app.playlists.lib().store_for((owner != "me").then_some(owner)).unwrap()
}

/// A playlist of `owner`'s holding these lines: its id.
async fn made(w: &Whole, owner: &str, name: &str, lines: &[&str]) -> String {
    let store = store_of(w, owner);
    store.create(name).await.unwrap();
    let lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    assert!(store.set_entries_if(name, &[], &lines).await.unwrap());
    store.key(name).as_str().to_string()
}

/// What a playlist of `owner`'s is now: its lines, its `.m3u` copy's text (none where it has none), the journal's last change and
/// the change log's rev.
async fn as_now(w: &Whole, owner: &str, name: &str) -> (Option<Vec<String>>, Option<String>, Option<i64>, i64) {
    let store = store_of(w, owner);
    let copy = std::fs::read_to_string(store_copy(w, owner, name)).ok();
    let last = w.app.playlists.journal().last_change_for_tests();
    (store.entries(name).await.ok(), copy, last, w.served.userdata.change_rev().unwrap())
}

/// Where an account's playlist's `.m3u` copy is written.
fn store_copy(w: &Whole, owner: &str, name: &str) -> std::path::PathBuf {
    w.dir().join(crate::playlists::PLAYLIST_DIR).join(owner).join(format!("{name}.m3u"))
}

fn no_rights() -> cratarr_served::serve::users::Permissions {
    cratarr_served::serve::users::Permissions { offline: false, playlists: false, share: false, links: false, request: false, manage_requests: false }
}

/// RI2's doors: every route that makes, copies, changes, renames, names for voice, repairs or deletes a playlist, as carol asks it
/// of her own "Old" (`old`), bob's shared "Gym" (`gym`) and her crate (`crate_id`).
fn doors(old: &str, gym: &str, crate_id: &str) -> Vec<(Method, String, Value)> {
    vec![
        (Method::POST, "/api/playlists".into(), json!({ "name": "New" })),
        (Method::POST, format!("/api/playlists/{gym}/copy"), Value::Null),
        (Method::PUT, format!("/api/playlists/{old}/entries"), json!({ "expected": [], "entries": [] })),
        (Method::POST, format!("/api/playlists/{old}/ops"), json!({ "ops": [] })),
        (Method::POST, format!("/api/playlists/{old}/append"), json!({ "source": "cratarr", "ids": ["tr-1"] })),
        (Method::POST, format!("/api/playlists/{old}/toggle?member=true"), Value::Null),
        (Method::DELETE, format!("/api/playlists/{old}/repeats"), Value::Null),
        (Method::POST, format!("/api/playlists/{old}/rename"), json!({ "to": "Older" })),
        (Method::PUT, format!("/api/playlists/{old}/spoken"), json!({ "names": ["the old one"] })),
        (Method::DELETE, format!("/api/playlists/{old}"), Value::Null),
        (Method::POST, "/api/batch/playlists/delete".into(), json!({ "ids": [old] })),
        (Method::POST, format!("/api/track/cratarr/tr-1/playlists/{old}?member=true"), Value::Null),
        (Method::POST, "/api/repairs/apply".into(), json!({ "kind": "one", "playlist": "Old", "from": "A/1.mp3", "to": "A/1.flac" })),
        (Method::POST, "/api/repairs/relink".into(), json!({ "playlist": "Old", "from": "A/1.mp3", "to": "A/1.flac" })),
        (Method::POST, format!("/api/crates/{crate_id}/playlist"), json!({ "name": "From Old Dub" })),
        (Method::POST, "/api/queue/playlist".into(), json!({ "name": "From the queue", "ids": ["tr-1"] })),
    ]
}

/// RI2. Given carol (Change playlists off) with her own "Old" (6 lines), bob's "Gym" and alice's "Drive" shared; When carol asks
/// every door; Then each answers 403 with the right's one refusal, and nothing is written: "Old"'s rows, its `.m3u` copy, the
/// journal and the change log as before, no playlist made; she still plays, hearts and pins "Old" and Gym. Her tablet's tick on
/// "Old", queued while she was away, is refused once when replayed, in the same words. Red first: none of these but OpenSubsonic's
/// check the right (pl.rs's `own()` is the only check).
#[tokio::test]
async fn change_playlists_holds_on_every_door() {
    let w = accounts("ri2").await;
    let lines = ["A/1.mp3", "A/2.mp3", "A/3.mp3", "A/4.mp3", "A/5.mp3", "A/6.mp3"];
    let old = made(&w, "carol", "Old", &lines).await;
    let gym = made(&w, "bob", "Gym", &["B/1.mp3"]).await;
    let drive = made(&w, "alice", "Drive", &["C/1.mp3"]).await;
    for id in [&gym, &drive] {
        w.served.userdata.set_playlist_shared(&cratarr_domain::ids::PlaylistKey::Id(cratarr_domain::ids::PlaylistId::from_raw(id.clone())), true).unwrap();
    }
    let carol = w.session("carol");
    // Her crate, made while she had every right.
    let (status, made_crate) = send(&w, &carol, Method::POST, "/api/crates", json!({ "name": "Old Dub", "conditions": [] })).await;
    assert_eq!(status, StatusCode::CREATED, "{made_crate}");
    let crate_id = made_crate["id"].as_str().unwrap().to_string();
    assert!(w.served.users.set_permissions("carol", no_rights()).unwrap());
    let before = as_now(&w, "carol", "Old").await;
    let mine_before = w.app.playlists.lib().store_for(Some("carol")).unwrap().view(None).await.unwrap().len();
    for (method, path, body) in doors(&old, &gym, &crate_id) {
        let (status, answer) = send(&w, &carol, method.clone(), &path, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {answer}");
        assert_eq!(answer["error"].as_str(), Some(PLAYLISTS), "{method} {path}: {answer}");
    }
    // The tablet's tick, queued away and replayed: refused once, in the same words.
    let (status, answer) = send(&w, &carol, Method::POST, &format!("/api/track/cratarr/tr-1/playlists/{old}?member=true"), Value::Null).await;
    assert_eq!((status, answer["error"].as_str()), (StatusCode::FORBIDDEN, Some(PLAYLISTS)), "{answer}");
    // Nothing written: no row, no copy, no journal row, no change-log row, no playlist made.
    assert_eq!(as_now(&w, "carol", "Old").await, before, "Old as before");
    assert_eq!(w.app.playlists.lib().store_for(Some("carol")).unwrap().view(None).await.unwrap().len(), mine_before, "no playlist made");
    // She still plays, hearts and pins "Old" and Gym: no door of those is this right's.
    for id in [&old, &gym] {
        let (status, answer) = send(&w, &carol, Method::POST, &format!("/api/playlists/{id}/favorite?on=true"), Value::Null).await;
        assert_ne!(status, StatusCode::FORBIDDEN, "the heart is one's own mark: {answer}");
        let (status, answer) = send(&w, &carol, Method::POST, &format!("/api/playlists/{id}/play"), json!({})).await;
        assert!(answer["error"].as_str() != Some(PLAYLISTS) && status != StatusCode::FORBIDDEN, "Play is no change: {answer}");
    }
}

/// An OpenSubsonic call of `user`'s app (its password "pw"), as a GET: its `subsonic-response`.
async fn app(w: &Whole, user: &str, call: &str) -> Value {
    let sep = if call.contains('?') { '&' } else { '?' };
    let (status, answer) = w.send(("user-agent", "an app"), Method::GET, &format!("/rest/{call}{sep}u={user}&p=pw&v=1.16.1&c=an-app&f=json"), Body::empty()).await;
    assert_eq!(status, StatusCode::OK, "{call}: {answer}");
    answer["subsonic-response"].clone()
}

/// RI2 beside T-DC1b-10: an OpenSubsonic app changes its account's playlists by "Change playlists", as it always did (OpenSubsonic's
/// reading of the same right: createPlaylist, updatePlaylist, deletePlaylist, the right's first door). An app asks as its account
/// with a control scope (api/serve/routes.rs, "An app controls"), so the right decides, not the scope: alice's app makes, renames
/// and deletes her playlist, each written; carol's (the right off) is refused in OpenSubsonic's words, as today (the pin), and
/// nothing is made. Red first: RI1's green asked a sign-in or a full key of every change, so alice's app was refused "This key
/// can't change anything."
#[tokio::test]
async fn an_app_changes_playlists_by_the_right() {
    let w = accounts("ri2-app").await;
    // As `main` has it: OpenSubsonic reaches the playlists through the served instance.
    w.served.set_playlists(w.app.crates.clone());
    for user in ["alice", "carol"] {
        w.served.users.set_app_password(user, "pw").unwrap();
    }
    assert!(w.served.users.set_permissions("carol", no_rights()).unwrap());
    let store = store_of(&w, "alice");
    let made = app(&w, "alice", "createPlaylist?name=Bus").await;
    assert_eq!(made["status"], "ok", "createPlaylist: {made}");
    let id = made["playlist"]["id"].as_str().expect("its id").to_string();
    assert!(store.entries("Bus").await.is_ok(), "alice's Bus made");
    let renamed = app(&w, "alice", &format!("updatePlaylist?playlistId={id}&name=Tram")).await;
    assert_eq!(renamed["status"], "ok", "updatePlaylist: {renamed}");
    assert!(store.entries("Tram").await.is_ok() && store.entries("Bus").await.is_err(), "Bus renamed Tram");
    let deleted = app(&w, "alice", &format!("deletePlaylist?id={id}")).await;
    assert_eq!(deleted["status"], "ok", "deletePlaylist: {deleted}");
    assert!(store.entries("Tram").await.is_err(), "Tram deleted");
    // carol's app: the right off, refused in OpenSubsonic's words as today; nothing made.
    let refused = app(&w, "carol", "createPlaylist?name=Bus").await;
    assert_eq!((refused["status"].as_str(), refused["error"]["code"].as_u64()), (Some("failed"), Some(50)), "{refused}");
    assert_eq!(refused["error"]["message"], "This account may not change playlists.", "{refused}");
    assert!(store_of(&w, "carol").view(None).await.unwrap().is_empty(), "nothing made for carol");
}

/// RI2's scan: every route that makes, copies, changes, renames, names for voice, repairs or deletes a playlist is one of the doors
/// the test above asks (so a new one is asked too), and every writer of the playlist service asks `decide()` first (`may`, or `own`
/// which asks it). Red first: no writer asks.
#[test]
fn every_playlist_writer_decides_first() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let api = cratarr_test_utils::code::module(root.join("crates/api/src/api.rs")).unwrap();
    let api = api.as_str();
    // The routes that name a playlist and change something, but its lines, name or being: one's own marks (a heart), playing it,
    // sharing it (its own right), its media servers' links (Sync…, administrators'), and a read sent as a POST.
    let not_a_change = ["/api/playlists/{id}/favorite", "/api/playlists/{id}/play", "/api/playlists/{id}/shared", "/api/playlists/{id}/link", "/api/batch/playlists/favorite", "/api/batch/playlists/rows", "/api/batch/playlists/link"];
    let asked: Vec<String> = doors("{id}", "{id}", "{id}").into_iter().map(|(_, p, _)| p.split('?').next().unwrap().replace("tr-1", "{id}").replace("/cratarr/", "/{source}/")).collect();
    let mut rest = api;
    let mut writers = Vec::new();
    while let Some(at) = rest.find(".route(\"") {
        rest = &rest[at + 8..];
        let path = &rest[..rest.find('"').unwrap()];
        let call = &rest[..rest.find(')').map_or(rest.len(), |e| e + 1)];
        let changes = ["post(", "put(", "delete("].iter().any(|m| call.contains(m));
        let named = path.contains("playlist") || path.starts_with("/api/repairs/");
        if changes && named && !not_a_change.contains(&path) {
            writers.push(path.replace("{playlist}", "{id}"));
        }
    }
    assert!(writers.len() >= 15, "{writers:?}");
    for w in &writers {
        assert!(asked.contains(w), "{w}: a route that changes a playlist, not among RI2's doors");
    }
    // Every writer of the service asks decide() before its first write.
    let writes = [".create(", ".create_with(", ".replace_entries_if(", ".edit_shown(", ".set_entries_if(", ".set_member(", ".toggle(", ".remove_repeats(", ".append(", ".rename(", ".delete(", ".apply_repairs(", ".relink(", ".put_entries_if(", "sync.set_spoken(", "set_playlist_shared("];
    let mut owns = 0;
    for file in ["crates/playlists/src/app/playlists.rs", "crates/playlists/src/app/playlists/ops.rs"] {
        let text = std::fs::read_to_string(root.join(file)).unwrap().replace('\r', "");
        // The service's own blocks: each `impl PlaylistService {` to its closing brace.
        let blocks: Vec<&str> = text.match_indices("\nimpl PlaylistService {").map(|(at, _)| &text[at..at + text[at..].find("\n}\n").unwrap()]).collect();
        assert!(!blocks.is_empty(), "{file}: the service");
        for f in blocks.iter().flat_map(|b| b.split("\n    pub async fn ").skip(1).chain(b.split("\n    pub fn ").skip(1))) {
            let body = &f[..f.find("\n    }\n").unwrap_or(f.len())];
            let name = &body[..body.find('(').unwrap_or(0)];
            let Some(first) = writes.iter().filter_map(|w| body.find(w)).min() else { continue };
            // What restores a playlist from the journal acts for its maker (the Undo's own rule, `undo`).
            if ["undo", "keep", "reverse"].contains(&name) {
                continue;
            }
            let asks = ["self.may(", "self.own("].iter().filter_map(|m| body.find(m)).min();
            assert!(asks.is_some_and(|a| a < first), "{file}: {name} writes a playlist without asking decide() first");
        }
        for b in &blocks {
            if let Some(at) = b.find("    fn own(") {
                owns += 1;
                let own = &b[at..];
                assert!(own[..own.find("\n    }\n").unwrap()].contains("self.may("), "own() asks decide()");
            }
        }
    }
    assert_eq!(owns, 1, "one own()");
}

/// RI3. Given carol (Download off) with her "Old" and the crate `unlisted`, and Night Ferry in MUSIC; When she asks every door that
/// keeps music: `/api/offline/prepare` and `/api/offline` (both forms, the Stream form's hand-out too), `/api/kept` for a playlist,
/// a crate and an album, every export route; Then each refuses in the right's one refusal and prepares nothing, `/api/kept` answers
/// each item refused with the same words and no tracks. And every play works: `/api/file` and `/api/stream` answer her as any
/// account that may play (a guard). Red first: routes.rs:554 only; the offline, kept and export routes ask nothing.
#[tokio::test]
async fn offline_holds_on_every_door_that_keeps() {
    let w = accounts("ri3").await;
    let track = plant_night_ferry(&w);
    made(&w, "carol", "Old", &["Glass Harbour/Night Ferry/03 Track 3.wav"]).await;
    let old = w.app.playlists.lib().store_for(Some("carol")).unwrap().key("Old").as_str().to_string();
    assert!(w.served.users.set_permissions("carol", no_rights()).unwrap());
    let carol = w.session("carol");
    let tracks = json!({ "tracks": [{ "source": "cratarr", "id": track }] });
    for form in [json!({}), json!({ "as": "stream" })] {
        let mut body = tracks.clone();
        body.as_object_mut().unwrap().extend(form.as_object().unwrap().clone());
        for path in ["/api/offline/prepare", "/api/offline"] {
            let (status, answer) = send(&w, &carol, Method::POST, path, body.clone()).await;
            assert_eq!((status, answer["error"].as_str()), (StatusCode::FORBIDDEN, Some(OFFLINE)), "{path} {body}: {answer}");
        }
    }
    let export = json!({ "what": { "kind": "playlists", "names": ["Old"] } });
    for (method, path, body) in [
        (Method::POST, "/api/export/preview", export.clone()),
        (Method::POST, "/api/export", export.clone()),
        (Method::GET, "/api/export?playlist=Old", Value::Null),
        (Method::GET, "/api/export/some-token", Value::Null),
    ] {
        let (status, answer) = send(&w, &carol, method.clone(), path, body).await;
        assert_eq!((status, answer["error"].as_str()), (StatusCode::FORBIDDEN, Some(OFFLINE)), "{method} {path}: {answer}");
    }
    let items = json!({ "items": [
        { "kind": "playlist", "source": "cratarr", "id": old },
        { "kind": "crate", "source": "cratarr", "id": "unlisted" },
        { "kind": "album", "source": "cratarr", "id": "al-1" },
    ] });
    let (status, kept) = send(&w, &carol, Method::POST, "/api/kept", items).await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    let answered = kept["items"].as_array().unwrap();
    assert_eq!(answered.len(), 3, "{kept}");
    for item in answered {
        assert_eq!(item["error"].as_str(), Some(OFFLINE), "{item}");
        assert!(item.get("tracks").is_none_or(Value::is_null) && item.get("version").is_none_or(Value::is_null), "no tracks: {item}");
    }
    // Every play works: the Android player's and the tape engine's `/api/file`, the browser's `/api/stream`.
    plays(&w, &carol, &track).await;
}

/// `/api/file` and `/api/stream` answer `cookie`'s account as any that may play.
async fn plays(w: &Whole, cookie: &str, track: &str) {
    for path in [format!("/api/file/cratarr/{track}"), format!("/api/stream/cratarr/{track}")] {
        let (status, answer) = send(w, cookie, Method::GET, &path, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
    }
}

/// RI3's guard (green today, red on a build that refused playback): `/api/file` and `/api/stream` carry playback (the Android
/// player, the browser's tape engine, Kodi, the waveforms): "Offline" never refuses them.
#[tokio::test]
async fn playback_is_never_refused_by_offline() {
    let w = accounts("ri3-plays").await;
    let track = plant_night_ferry(&w);
    assert!(w.served.users.set_permissions("carol", no_rights()).unwrap());
    let carol = w.session("carol");
    plays(&w, &carol, &track).await;
}

/// SCENARIOS-S3 A2 (0.19, red first: `offline_facts` reads the account inside its blocking work, where the request's is not
/// carried, so with sign-in on a device's offline facts came without its account's own): Night Ferry's track 3 starred by bob,
/// asked offline by bob, is his favourite; asked by carol, who starred nothing, it is not.
#[tokio::test]
async fn offline_facts_carry_the_asking_accounts_own() {
    let w = accounts("a2-offline").await;
    let track = plant_night_ferry(&w);
    w.served.userdata.set_starred(&AccountId::from_raw("bob"), cratarr_store::userdata::Kind::Song, std::slice::from_ref(&track), true).unwrap();
    let body = json!({ "tracks": [{ "source": "cratarr", "id": track }] });
    for (who, starred) in [("bob", true), ("carol", false)] {
        let cookie = w.session(who);
        let (status, v) = send(&w, &cookie, Method::POST, "/api/offline", body.clone()).await;
        assert_eq!(status, StatusCode::OK, "{who}: {v}");
        let one = &v["tracks"][0];
        assert_eq!(one["offline"], json!(true), "{who}: kept offline: {one}");
        assert_eq!(one["track"]["favorite"], json!(starred), "{who}: the track's row is {who}'s own: {one}");
    }
}

/// A second of silence as a 16-bit mono WAV at 8 kHz.
pub(crate) fn silence() -> Vec<u8> {
    let data = vec![0u8; 16_000];
    let mut b = Vec::with_capacity(44 + data.len());
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    for (n, w) in [(16u32, 4), (1, 2), (1, 2), (8_000, 4), (16_000, 4), (2, 2), (16, 2)] {
        b.extend_from_slice(&n.to_le_bytes()[..w]);
    }
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(data.len() as u32).to_le_bytes());
    b.extend_from_slice(&data);
    b
}

/// Night Ferry by Glass Harbour, three tracks in the Music folder (MUSIC): track 3's served id.
fn plant_night_ferry(w: &Whole) -> String {
    let cat = w.app.library.catalogue();
    let mut rels = Vec::new();
    for t in 1..=3u32 {
        let rel = format!("Glass Harbour/Night Ferry/{t:02} Track {t}.wav");
        let path = w.dir().join(&rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Real audio: a stream reads it.
        std::fs::write(&path, silence()).unwrap();
        rels.push((rel, t));
    }
    cat.walk_all();
    cat.pretend_read_for_tests();
    for (rel, t) in &rels {
        let (title, number) = (format!("Track {t}"), t.to_string());
        let tags = [("album", "Night Ferry"), ("albumartist", "Glass Harbour"), ("artist", "Glass Harbour"), ("title", title.as_str()), ("tracknumber", number.as_str())];
        cat.tag_for_tests(FolderKey::of_row(0), rel, &tags);
    }
    cat.identify().unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    cat.track_of_line("Glass Harbour/Night Ferry/03 Track 3.wav").expect("track 3 in the catalogue")
}

/// RI5's door half (a pin): a reading key root made is refused every write of RI2's doors with "This key only reads." before any
/// handler runs (access.rs), so nothing a key's sheet could offer is a write.
#[tokio::test]
async fn a_reading_key_changes_nothing_at_the_door() {
    let w = accounts("ri5").await;
    let old = made(&w, "me", "Evening", &["A/1.mp3"]).await;
    let key = w.key("me", "read");
    for (method, path, body) in doors(&old, &old, "c1") {
        let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
        let (status, answer) = w.send(("authorization", &key), method.clone(), &path, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {answer}");
    }
    let (status, _) = w.send(("authorization", &key), Method::POST, &format!("/api/playlists/{old}/play"), Body::from("{}")).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "Play is a POST: never a reading key's");
}
