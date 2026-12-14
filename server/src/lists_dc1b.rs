//! SCENARIOS-DC1b LC11 through the router `main` serves: a playlist follows the libraries' switch, and its lines never change
//! (OQ-DC1b-1 (a), the owner). Two libraries, MUSIC (main) and IN (Incoming); alice's "Late" holds, in order, Night Ferry's track 3
//! (copies in MUSIC and IN, `tr-423`'s part), Signal's track 3 (only in IN, `tr-203`'s), Two Rooms' track 1 (only in MUSIC, `tr-91`'s:
//! OWN-A's part, a library left on), a line not matched yet and a line whose file went.

use cratarr_domain::ids::FolderKey;
use axum::body::Body;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::whole_router::Whole;

const NIGHT: &str = "Glass Harbour/Night Ferry/03 Track 3.wav";
const SIGNAL: &str = "Glass Harbour/Signal/03 Track 3.wav";
const TWO: &str = "Kite Theory/Two Rooms/01 Track 1.wav";
const GONE: &str = "Beckon/Lanterns/09 Track 9.wav";
const UNMATCHED: &str = "Nobody/Nothing/01.mp3";
const CHANGED: &str = "The playlist changed meanwhile: look at it again.";

/// LC11's world: the server with MUSIC and IN, alice and bob, the tracks planted and read.
pub(crate) struct Late {
    pub(crate) w: Whole,
    /// IN's key in the libraries' switch (`cratarr/<its id>`).
    pub(crate) in_key: String,
    /// The lines: Night Ferry's (MUSIC's), Signal's (IN's), Two Rooms', the unmatched one, the gone one.
    pub(crate) night: String,
    pub(crate) signal: String,
    pub(crate) two: String,
    /// The songs: Night Ferry's track 3, Signal's.
    pub(crate) night_song: String,
    pub(crate) signal_song: String,
}

pub(crate) async fn send(w: &Whole, cookie: &str, method: Method, path: &str, body: Value) -> (StatusCode, Value) {
    let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
    w.send(("cookie", cookie), method, path, body).await
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

/// The world, `late` lines in alice's "Late" (and the gone line's file gone).
pub(crate) async fn world(name: &str) -> Late {
    let w = Whole::open_with_incoming(name).await;
    for user in ["alice", "bob"] {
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
        let title = rel.rsplit('/').next().unwrap().trim_end_matches(".wav")[3..].to_string();
        let number = rel.rsplit('/').next().unwrap()[..2].trim_start_matches('0').to_string();
        let tags = [("album", album), ("albumartist", artist), ("artist", artist), ("title", title.as_str()), ("tracknumber", number.as_str())];
        cat.tag_for_tests(folder, rel, &tags);
    }
    cat.identify().unwrap();
    // Night Ferry's two copies hold one track (the take's).
    cat.give_track_for_tests(i, NIGHT, cat.track_of(m, NIGHT).unwrap());
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let line = |folder: i64, rel: &str| cat.line_of(FolderKey::of_row(folder), rel).unwrap();
    let in_key = w.app.library.live()[0]
        .libraries()
        .into_iter()
        .find(|l| l.kind == crate::settings::LibraryKind::Incoming)
        .map(|l| format!("cratarr/{}", l.id))
        .expect("IN, a library of Cratarr's own");
    Late {
        night: line(m.number(), NIGHT),
        signal: line(i.number(), SIGNAL),
        two: line(m.number(), TWO),
        night_song: cat.track_of_line(&line(m.number(), NIGHT)).unwrap(),
        signal_song: cat.track_of_line(&line(i.number(), SIGNAL)).unwrap(),
        in_key,
        w,
    }
}

impl Late {
    /// Late's lines in LC11's order: tr-423, tr-203, tr-91, the unmatched line, the gone line.
    fn lines(&self) -> Vec<String> {
        vec![self.night.clone(), self.signal.clone(), self.two.clone(), UNMATCHED.to_string(), GONE.to_string()]
    }

    /// A playlist of `owner`'s holding `lines`: its id.
    pub(crate) async fn made(&self, owner: Option<&str>, name: &str, lines: &[String]) -> String {
        let store = self.w.app.playlists.lib().store_for(owner).unwrap();
        store.create(name).await.unwrap();
        assert!(store.set_entries_if(name, &[], lines).await.unwrap());
        store.key(name).as_str().to_string()
    }

    /// alice's "Late", the gone line's file gone after it was written: its id.
    async fn late(&self) -> String {
        let id = self.made(Some("alice"), "Late", &self.lines()).await;
        let gone = self.w.dir().join(GONE);
        if gone.exists() {
            std::fs::remove_file(gone).unwrap();
            self.w.app.library.catalogue().walk_all();
        }
        id
    }

    pub(crate) fn switch(&self, who: &str, off: bool) {
        let sent = if off { vec![self.in_key.clone()] } else { Vec::new() };
        self.w.app.library.set_hidden_libraries(who, &sent, now_ms()).unwrap();
    }

    /// A playlist's `.m3u` copy, where the server writes it (the data folder's `playlists`, an account's in a folder of its own).
    fn copy(&self, owner: Option<&str>, name: &str) -> std::path::PathBuf {
        let at = self.w.data_dir().expect("a data folder").join("playlists");
        owner.map_or(at.clone(), |o| at.join(o)).join(format!("{name}.m3u"))
    }

    async fn entries(&self, owner: Option<&str>, name: &str) -> Vec<String> {
        self.w.app.playlists.lib().store_for(owner).unwrap().entries(name).await.unwrap()
    }

    /// A playlist's rows as `cookie` reads them: each row's line.
    async fn rows(&self, cookie: &str, id: &str) -> (Vec<String>, Value) {
        let (status, answer) = send(&self.w, cookie, Method::GET, &format!("/api/playlists/{id}/rows?source=cratarr"), Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        (answer["rows"].as_array().unwrap().iter().map(|r| r["entry"].as_str().unwrap().to_string()).collect(), answer)
    }

    /// The songs a playlist plays as `cookie` asks (the local player's list, what Play and Shuffle take).
    async fn played(&self, cookie: &str, id: &str) -> Vec<String> {
        let (status, answer) = send(&self.w, cookie, Method::GET, &format!("/api/playlists/{id}/tracks?source=cratarr"), Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["ids"].as_array().unwrap().iter().map(|i| i.as_str().unwrap().to_string()).collect()
    }

    /// The songs Play takes of one playlist as `cookie` asks (`/api/play`: the page's Play and Shuffle of one playlist, and radio
    /// within it).
    async fn picked(&self, cookie: &str, id: &str) -> Vec<String> {
        let ask = json!({ "what": { "kind": "playlist", "id": id }, "how": "play" });
        let (status, answer) = send(&self.w, cookie, Method::POST, "/api/play?source=cratarr", ask).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["tracks"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_string()).collect()
    }

    /// A playlist's count on the Playlists page, as `cookie` reads it.
    async fn count(&self, cookie: &str, id: &str) -> u64 {
        let (status, answer) = send(&self.w, cookie, Method::GET, "/api/state", Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["playlists"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap_or_else(|| panic!("{id} listed: {answer}"))["count"].as_u64().unwrap()
    }

    /// How many tracks an export of a playlist takes (Download…'s Export as files).
    async fn exported(&self, cookie: &str, id: &str) -> u64 {
        let (status, answer) = send(&self.w, cookie, Method::POST, "/api/export/preview", json!({ "playlists": [id], "tracks": true })).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["tracks"].as_u64().unwrap()
    }
}

/// LC11 (a), (b), (d). Given alice's Late (tr-423 in MUSIC and IN, tr-203 only in IN, tr-91, a line not matched, a line gone) and
/// bob's Gym, shared, holding tr-203; When alice switches IN off: Then Late's rows, its count, what it plays and an export leave
/// tr-203 out, tr-423 stays (its MUSIC copy is on), the unmatched and gone lines show as before; Gym the same for her. (b) Her
/// edit of what shows (tr-91 to the top, the gone line out) puts the hidden line back after the line it followed: Late reads exactly
/// tr-91, tr-423, tr-203, the unmatched line; its Undo puts back exactly what was; Remove repeats never touches a hidden line; her
/// copy of Gym holds every line of Gym. (d) IN on again: tr-203 shows where it was; root's switch narrows his view of Evening, never
/// its `.m3u` copy. Never a line removed, moved or rewritten because its library is off. Red first: a playlist follows no switch
/// (filter.rs:243-247, api.rs:1996-1999); the edit refuses what the view showed with a line hidden.
#[tokio::test]
async fn a_playlist_follows_the_switch_and_keeps_its_lines() {
    let l = world("lc11-a").await;
    let late = l.late().await;
    let gym = l.made(Some("bob"), "Gym", &[l.signal.clone(), l.night.clone()]).await;
    l.w.served.userdata.set_playlist_shared(&cratarr_domain::ids::PlaylistKey::Id(cratarr_domain::ids::PlaylistId::from_raw(gym.clone())), true).unwrap();
    let evening = l.made(None, "Evening", &[l.signal.clone(), l.two.clone()]).await;
    let (alice, me) = (l.w.session("alice"), l.w.session("me"));
    let (all, _) = l.rows(&alice, &late).await;
    assert_eq!(all, l.lines(), "every line while every library is on");
    let (count_on, played_on, exported_on) = (l.count(&alice, &late).await, l.played(&alice, &late).await, l.exported(&alice, &late).await);
    assert!(played_on.contains(&l.signal_song));

    // (a) IN off.
    l.switch("alice", true);
    let shown = vec![l.night.clone(), l.two.clone(), UNMATCHED.to_string(), GONE.to_string()];
    let (rows, _) = l.rows(&alice, &late).await;
    assert_eq!(rows, shown, "(a) tr-203 left out; tr-423 stays by its MUSIC copy; the unmatched and gone lines as before");
    assert_eq!(l.count(&alice, &late).await, count_on - 1, "(a) its count leaves tr-203 out");
    let played = l.played(&alice, &late).await;
    assert!(!played.contains(&l.signal_song) && played.contains(&l.night_song), "(a) Play leaves tr-203 out: {played:?}");
    assert_eq!(played.len(), played_on.len() - 1, "(a) a count that promises what Play gives");
    let picked = l.picked(&alice, &late).await;
    assert!(!picked.contains(&l.signal_song) && picked.contains(&l.night_song), "(a) Play's own door leaves tr-203 out too: {picked:?}");
    assert_eq!(picked.len(), played.len(), "(a) the count Play gives");
    assert_eq!(l.exported(&alice, &late).await, exported_on - 1, "(a) Export as files leaves tr-203 out");
    assert_eq!(l.rows(&alice, &gym).await.0, [l.night.clone()], "(a) Gym the same for her, by her switch");
    assert_eq!(l.entries(Some("alice"), "Late").await, l.lines(), "(a) its lines never change for the switch");

    // (b) Her edit of what shows: tr-91 to the top, the gone line out.
    let edit = json!({ "expected": shown, "entries": [l.two, l.night, UNMATCHED], "without": [l.in_key] });
    let (status, answer) = send(&l.w, &alice, Method::PUT, &format!("/api/playlists/{late}/entries"), edit).await;
    assert_eq!(status, StatusCode::OK, "(b) {answer}");
    let edited = vec![l.two.clone(), l.night.clone(), l.signal.clone(), UNMATCHED.to_string()];
    assert_eq!(l.entries(Some("alice"), "Late").await, edited, "(b) the hidden line keeps its place after the line it followed");
    let copy = l.copy(Some("alice"), "Late");
    assert_eq!(std::fs::read_to_string(&copy).unwrap().lines().filter(|x| !x.starts_with('#') && !x.is_empty()).count(), 4, "(b) the .m3u copy as the lines");
    let undo = answer["undo"].as_str().expect("(b) its Undo").to_string();
    let (status, answer) = send(&l.w, &alice, Method::POST, "/api/undo", json!({ "tokens": [undo] })).await;
    assert_eq!(status, StatusCode::OK, "(b) {answer}");
    assert_eq!(l.entries(Some("alice"), "Late").await, l.lines(), "(b) Undo puts back exactly what was");
    // Repair… never touches a hidden line: every safe repair applied, tr-203's line is where it was, as it was.
    let (status, answer) = send(&l.w, &alice, Method::POST, "/api/repairs/apply", json!({ "kind": "safe" })).await;
    assert!(status.is_success(), "(b) {answer}");
    let repaired = l.entries(Some("alice"), "Late").await;
    assert_eq!(repaired[..4], l.lines()[..4], "(b) Repair… never touches the hidden line, nor the lines that show");
    let store = l.w.app.playlists.lib().store_for(Some("alice")).unwrap();
    assert!(store.set_entries_if("Late", &repaired, &l.lines()).await.unwrap());
    // Remove repeats never touches a hidden line: tr-203 twice stays, tr-423's repeat goes.
    let twice = vec![l.night.clone(), l.signal.clone(), l.signal.clone(), l.night.clone()];
    assert!(store.set_entries_if("Late", &l.lines(), &twice).await.unwrap());
    let (status, answer) = send(&l.w, &alice, Method::DELETE, &format!("/api/playlists/{late}/repeats"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "(b) {answer}");
    assert_eq!(l.entries(Some("alice"), "Late").await, [l.night.clone(), l.signal.clone(), l.signal.clone()], "(b) the hidden lines untouched");
    // Her copy of Gym holds every line of Gym.
    let (status, answer) = send(&l.w, &alice, Method::POST, &format!("/api/playlists/{gym}/copy"), Value::Null).await;
    assert!(status.is_success(), "(b) {answer}");
    assert_eq!(l.entries(Some("alice"), "Gym").await, [l.signal.clone(), l.night.clone()], "(b) the copy holds tr-203 too");

    // (d) IN on again: tr-203 where it was. root switches IN off: his view of Evening narrows, never its .m3u copy.
    assert!(store.set_entries_if("Late", &[l.night.clone(), l.signal.clone(), l.signal.clone()], &l.lines()).await.unwrap());
    l.switch("alice", false);
    assert_eq!(l.rows(&alice, &late).await.0, l.lines(), "(d) tr-203 shows again where it was");
    let evening_copy = l.copy(None, "Evening");
    let before = std::fs::read_to_string(&evening_copy).expect("Evening's .m3u copy");
    assert_eq!(before.lines().filter(|x| !x.starts_with('#') && !x.is_empty()).count(), 2, "(d) Evening's copy holds both its lines");
    l.switch("me", true);
    assert_eq!(l.rows(&me, &evening).await.0, [l.two.clone()], "(d) root's view of Evening narrows");
    assert_eq!(std::fs::read_to_string(&evening_copy).unwrap(), before, "(d) never its .m3u copy");
    assert_eq!(l.entries(None, "Evening").await, [l.signal.clone(), l.two.clone()], "(d) every line kept");
}

/// LC11 (c): a switch changed while an editor was open. The tablet opens Late with IN on, the phone switches IN off, the tablet saves
/// (tr-91 to the top, the gone line out): it applies to all five lines as the editor showed them. The other way round, opened with
/// IN off and saved after the phone switched IN on: by (b)'s rule. Each gives (b)'s result; neither refused because the switch
/// changed; only a change to Late's own lines since is. Red first: the edit takes what the view showed as all its lines.
#[tokio::test]
async fn an_edit_meets_a_switch_changed_meanwhile() {
    let l = world("lc11-c").await;
    let late = l.late().await;
    let alice = l.w.session("alice");
    let result = vec![l.two.clone(), l.night.clone(), l.signal.clone(), UNMATCHED.to_string()];
    // Opened with IN on: the editor shows all five, and keeps what its rows were drawn with.
    let (opened, answer) = l.rows(&alice, &late).await;
    assert_eq!(answer["without"], json!([]), "the rows say the switch they were drawn with: {answer}");
    l.switch("alice", true);
    let edit = json!({ "expected": opened, "entries": [l.two, l.night, l.signal, UNMATCHED], "without": answer["without"] });
    let (status, answer) = send(&l.w, &alice, Method::PUT, &format!("/api/playlists/{late}/entries"), edit).await;
    assert_eq!(status, StatusCode::OK, "opened with IN on, saved with it off: {answer}");
    assert_eq!(l.entries(Some("alice"), "Late").await, result, "applied to all five lines");
    // The other way round.
    let store = l.w.app.playlists.lib().store_for(Some("alice")).unwrap();
    assert!(store.set_entries_if("Late", &result, &l.lines()).await.unwrap());
    let (opened, answer) = l.rows(&alice, &late).await;
    assert_eq!(answer["without"], json!([l.in_key]), "{answer}");
    l.switch("alice", false);
    let edit = json!({ "expected": opened, "entries": [l.two, l.night, UNMATCHED], "without": answer["without"] });
    let (status, answer) = send(&l.w, &alice, Method::PUT, &format!("/api/playlists/{late}/entries"), edit.clone()).await;
    assert_eq!(status, StatusCode::OK, "opened with IN off, saved with it on: {answer}");
    assert_eq!(l.entries(Some("alice"), "Late").await, result, "by (b)'s rule");
    // Only a change to Late's own lines since is refused.
    assert!(store.set_entries_if("Late", &result, &l.lines()).await.unwrap());
    let (status, answer) = send(&l.w, &alice, Method::PUT, &format!("/api/playlists/{late}/entries"), edit).await;
    assert_eq!((status, answer["error"].as_str()), (StatusCode::OK, None), "the same lines: {answer}");
    let mut more = l.lines();
    more.push(l.night.clone());
    assert!(store.set_entries_if("Late", &result, &more).await.unwrap());
    let edit = json!({ "expected": [l.night, l.two, UNMATCHED, GONE], "entries": [l.two, l.night, UNMATCHED], "without": [l.in_key] });
    let (status, answer) = send(&l.w, &alice, Method::PUT, &format!("/api/playlists/{late}/entries"), edit).await;
    assert_eq!((status, answer["error"].as_str()), (StatusCode::CONFLICT, Some(CHANGED)), "a line added meanwhile: {answer}");
    assert_eq!(l.entries(Some("alice"), "Late").await, more, "nothing written");
}

/// LC11's kept half: Late kept on alice's phone; IN switched off on the phone. The kept answer holds tr-203 still, marked held but
/// hidden, so the device keeps its file (no deletion was named; Kept.kt removes the downloads no item wants); its version changes
/// with the switch, so the device hears of it; with IN on again, no mark. Red first: kept playlists are read whole, unmarked.
#[tokio::test]
async fn a_kept_playlists_hidden_tracks_stay_on_the_device() {
    let l = world("lc11-kept").await;
    let late = l.late().await;
    let alice = l.w.session("alice");
    let ask = |without: Vec<String>| json!({ "items": [{ "kind": "playlist", "source": "cratarr", "id": late }], "without": without });
    let (status, on) = send(&l.w, &alice, Method::POST, "/api/kept", ask(Vec::new())).await;
    assert_eq!(status, StatusCode::OK, "{on}");
    let (status, off) = send(&l.w, &alice, Method::POST, "/api/kept", ask(vec![l.in_key.clone()])).await;
    assert_eq!(status, StatusCode::OK, "{off}");
    let tracks = |a: &Value| a["items"][0]["tracks"].as_array().cloned().unwrap_or_default();
    let ids = |a: &Value| tracks(a).iter().map(|t| t["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(ids(&off).contains(&l.signal_song), "tr-203 still in the answer: the device keeps its file: {off}");
    let marked: Vec<String> = tracks(&off).iter().filter(|t| t["hidden"] == true).map(|t| t["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(marked, [l.signal_song.clone()], "held but hidden: {off}");
    assert_ne!(on["items"][0]["version"], off["items"][0]["version"], "the switch reaches the device");
    assert!(tracks(&on).iter().all(|t| t.get("hidden").is_none()), "with IN on, no mark: {on}");
    assert_eq!(ids(&on), ids(&off), "the same tracks either way");
}

/// TK8's line route takes a line's own id (DC1b.5; page run 10's finding). Given alice's Late with IN switched off,
/// so Signal's line (IN only) is hidden before Two Rooms'; When her page opens Two Rooms' line sheet by the id its row carries (`GET
/// /api/playlists/{id}/lines/{line id}`); Then the sheet is Two Rooms', whatever the switch hides before it; a place asked as the line
/// answers "That line is gone." Never the sheet of another line than the row's. Red first: the route takes the line's place among all
/// the rows (`line_row`'s `nth`), which the page's place, the rows shown, is not.
#[tokio::test]
async fn a_lines_sheet_is_asked_by_its_id() {
    let l = world("tk8-id").await;
    let alice = l.w.session("alice");
    let late = l.late().await;
    l.switch("alice", true);
    let (lines, answer) = l.rows(&alice, &late).await;
    assert!(!lines.contains(&l.signal) && lines.contains(&l.two), "IN off: Signal's line hidden, Two Rooms' shown: {lines:?}");
    let row = answer["rows"].as_array().unwrap().iter().find(|r| r["entry"] == l.two.as_str()).cloned().unwrap();
    let line = row["entry_id"].as_str().unwrap_or_else(|| panic!("the row carries its line's id: {row}")).to_string();
    let (status, e) = send(&l.w, &alice, Method::GET, &format!("/api/playlists/{late}/lines/{line}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{e}");
    assert_eq!(e["properties"]["title"], row["name"], "Two Rooms' sheet: {e}");
    let place = lines.iter().position(|x| *x == l.two).unwrap();
    let (status, e) = send(&l.w, &alice, Method::GET, &format!("/api/playlists/{late}/lines/{place}"), Value::Null).await;
    assert_eq!((status, e["error"].as_str()), (StatusCode::NOT_FOUND, Some("That line is gone.")), "no place form: {e}");
}
