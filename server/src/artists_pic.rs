//! The PIC run (SCENARIOS-DC3 section 6: PIC.2-PIC.5, and UPG.9): an artist's picture on its id, one resolver, never replaced or
//! stale, through the whole router. The stand-ins answer for TheAudioDB, MusicBrainz, Wikidata, Commons and Discogs as each test's
//! `World` says (anything else refused), held for the test's length; a picture's bytes are its name (`bytes:<name>`).

use cratarr_domain::ids::ArtistId;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use serde_json::{Value, json};
use tower::ServiceExt;

use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
use crate::artists_dc3a2::{SAL_DE, SAL_KR, artist_rows, ask, by_id, holder, more, rev};
use crate::artists_dc3a3::covered;
use crate::catalogue::records::Ref;
use crate::credits_dc3a::{album, view};
use crate::whole_router::Whole;

pub(crate) const SIGUR: &str = "f6f2a7d3-0000-4000-8000-000000000361";
const ALFA: &str = "a1fa0293-0000-4000-8000-000000000293";
const CARIBOU: &str = "aaaa0000-0000-4000-8000-0000000a0321";

/// What the stand-ins answer: TheAudioDB's artist by `i=<mbid>` or `s=<name as asked>` (its id, its biography, its photo's name; none:
/// it knows no such artist); MusicBrainz's Wikidata item of an artist by its id; each item's Commons file. A photo's bytes are
/// `bytes:<its name>`.
#[derive(Default)]
pub(crate) struct World {
    pub(crate) audiodb: HashMap<String, (String, Option<String>, Option<String>)>,
    pub(crate) wikidata: HashMap<String, String>,
    pub(crate) commons: HashMap<String, String>,
}

pub(crate) type Shared = Arc<Mutex<World>>;

/// The stand-ins' answer to one ask, as the world says.
pub(crate) fn answer(world: &Shared, q: &Asked) -> Option<(u16, String)> {
    let w = world.lock().unwrap();
    let image = |name: &str| Some((200, format!("image/jpeg\nbytes:{name}")));
    match (q.source, q.path.as_str()) {
        ("theaudiodb", p) if p.ends_with("/artist-mb.php") || p.ends_with("/search.php") => {
            let found = w.audiodb.get(&q.query).map(|(id, bio, photo)| {
                json!([{ "idArtist": id, "strBiography": bio, "strArtistThumb": photo.as_ref().map(|p| format!("https://www.theaudiodb.com/images/media/artist/thumb/{p}.jpg")) }])
            });
            Some((200, json!({ "artists": found }).to_string()))
        }
        ("theaudiodb", p) if p.starts_with("/images/media/artist/thumb/") => {
            let name = p.trim_start_matches("/images/media/artist/thumb/").split(".jpg").next().unwrap_or_default().to_string();
            image(&name)
        }
        ("musicbrainz", p) if p.starts_with("/ws/2/artist/") => {
            let mbid = p.trim_start_matches("/ws/2/artist/");
            let relations: Vec<Value> = w.wikidata.get(mbid).map(|item| json!({ "type": "wikidata", "url": { "resource": format!("https://www.wikidata.org/wiki/{item}") } })).into_iter().collect();
            Some((200, json!({ "id": mbid, "relations": relations }).to_string()))
        }
        ("musicbrainz", _) => Some((200, json!({ "artists": [] }).to_string())),
        ("wikimedia", p) if p.starts_with("/wiki/Special:EntityData/") => {
            let item = p.trim_start_matches("/wiki/Special:EntityData/").trim_end_matches(".json").to_string();
            // An item with no Commons file: Wikidata answers it with no image (Commons answers none; a refusal would be no answer).
            let claims = w.commons.get(&item).map_or_else(|| json!({}), |file| json!({ "P18": [{ "mainsnak": { "datavalue": { "value": format!("{file}.jpg") } } }] }));
            Some((200, json!({ "entities": { item.clone(): { "claims": claims } } }).to_string()))
        }
        ("wikimedia", "/w/api.php") => {
            let file = w.commons.values().find(|f| q.query.contains(&format!("{f}.jpg")))?;
            let info = json!({ "thumburl": format!("https://upload.wikimedia.org/thumb/{file}.jpg"), "descriptionurl": format!("https://commons.wikimedia.org/wiki/File:{file}.jpg"),
                "extmetadata": { "LicenseShortName": { "value": "CC BY-SA 4.0" }, "Artist": { "value": "<a href=\"x\">A. Person</a>" } } });
            Some((200, json!({ "query": { "pages": { "1": { "imageinfo": [info] } } } }).to_string()))
        }
        ("wikimedia", p) if p.starts_with("/thumb/") => image(p.trim_start_matches("/thumb/").trim_end_matches(".jpg")),
        _ => None,
    }
}

/// The test's world answering through the stand-ins, held for its length.
pub(crate) struct Pic {
    pub(crate) world: Shared,
    pub(crate) asks: StandIns,
}

impl Pic {
    pub(crate) async fn set() -> Pic {
        let world: Shared = Arc::default();
        let at = world.clone();
        let asks = StandIns::set(Arc::new(move |q: &Asked| answer(&at, q))).await;
        Pic { world, asks }
    }

    pub(crate) fn world(&self) -> std::sync::MutexGuard<'_, World> {
        self.world.lock().unwrap()
    }

    /// TheAudioDB's asks by a name (its search), each its query.
    pub(crate) fn searched(&self) -> Vec<String> {
        self.asks.asked().into_iter().filter(|q| q.source == "theaudiodb" && q.path.ends_with("/search.php")).map(|q| q.query).collect()
    }
}

/// An artist's picture read now, as a read of it lands (`now` in seconds): the store's own read for `artist`, by what it holds.
async fn read(w: &Whole, artist: i64, now: i64) {
    let store = w.app.artists.clone().expect("the artist store");
    cratarr_records::app::artists::read_artist(&store, &w.served, ArtistId::from_raw(artist), now, crate::run::job::Job::for_tests()).await.unwrap();
}

/// The artist's one picture field, as its entity answers it.
pub(crate) async fn picture(w: &Whole, by: (&str, &str), artist: i64) -> Value {
    let (status, v) = ask(w, by, Method::GET, &format!("/api/artists/ar-{artist}?from=library"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v["properties"]["picture"].clone()
}

/// `path` asked raw: its status, its Cache-Control, its bytes as text.
pub(crate) async fn fetched(w: &Whole, by: (&str, &str), path: &str) -> (StatusCode, Option<String>, String) {
    let req = Request::builder().method(Method::GET).uri(path).header(by.0, by.1).body(Body::empty()).unwrap();
    let r = w.router.clone().oneshot(req).await.unwrap();
    let status = r.status();
    let cache = r.headers().get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()).map(str::to_string);
    let body = axum::body::to_bytes(r.into_body(), 1 << 24).await.unwrap();
    (status, cache, String::from_utf8_lossy(&body).to_string())
}

/// About's answer for an artist by id: (its `photo` flag, its bio).
pub(crate) async fn about(w: &Whole, by: (&str, &str), artist: i64) -> (bool, Option<String>) {
    let (status, v) = ask(w, by, Method::GET, &format!("/api/artists/about?id=ar-{artist}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    (v["photo"].as_bool().unwrap_or(false), v["bio"].as_str().map(str::to_string))
}

pub(crate) fn stand_in(p: &Value) -> bool {
    p["stand_in"] == true && p.get("url").is_none_or(Value::is_null)
}

/// No address an artist's picture carries is a record's cover.
fn no_cover(p: &Value, what: &str) {
    let text = p.to_string();
    assert!(!text.contains("/api/albums/") && !text.contains("/cover"), "{what}: a record's cover never stands in for an artist: {p}");
}

/// PIC.3: `ar-231` and `ar-371`, both "Kelpe", neither with a MusicBrainz id (`ar-371` made by its Discogs id); `ar-293` Alfa Mist, a
/// catalogue MusicBrainz reference and none in its files (none served); both Salamandas, each with its own MusicBrainz id. Photos read
/// for each; Home and the page ask. Then: candidates kept per artist id; TheAudioDB's search by name asked only for an artist whose
/// name no other artist here holds (X8), so neither Kelpe is read by name and both show the stand-in; Alfa Mist's page and Home show
/// the same picture (one key, not two builders); each Salamanda's photo is its own id's. Never one photo for two artists through a
/// shared name; `photo: true` with a 404. Red first: the store is keyed `mbid:` else `name:` (rec/artists.rs:66-69), so both Kelpes
/// are read by the name and share its row, and Alfa Mist's page and Home read two rows.
#[tokio::test]
async fn photos_are_kept_on_the_artist_id() {
    let w = Whole::open_own_with_data("pic-3").await;
    let pic = Pic::set().await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    covered(&w, &["Kelpe/Fourth Hit", "Alfa Mist/Antiphon", "Alfa Mist/Bring Backs", "Salamanda/Our Lair", "Salamanda/Allez"]);
    more(
        &w,
        &[
            by_id("Kelpe/Fourth Hit", "Fourth Hit", "Kelpe", None, 2),
            by_id("Alfa Mist/Antiphon", "Antiphon", "Alfa Mist", None, 2),
            by_id("Alfa Mist/Bring Backs", "Bring Backs", "Alfa Mist", None, 2),
            by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 2),
            by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 2),
        ]
        .concat(),
    );
    let cat = w.app.library.catalogue();
    let kelpe = cat.artist_of("Kelpe").unwrap().expect("Kelpe");
    let kelpe2 = cat.artist_by_reference(&Ref::new("discogs", "artist", "371"), "Kelpe", "search", false).unwrap();
    let alfa = cat.artist_of("Alfa Mist").unwrap().expect("Alfa Mist");
    cat.set_reference(&format!("ar-{alfa}"), &Ref::new("musicbrainz", "artist", ALFA), "link").unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let (sal_de, sal_kr) = (holder(&w, SAL_DE), holder(&w, SAL_KR));
    {
        let mut world = pic.world();
        world.audiodb.insert("s=Kelpe".into(), ("900".into(), Some("Some Kelpe.".into()), Some("kelpe".into())));
        world.audiodb.insert(format!("i={ALFA}"), ("293".into(), Some("Alfa Mist, of London.".into()), Some("alfa".into())));
        world.audiodb.insert("s=Alfa%20Mist".into(), ("293".into(), Some("Alfa Mist, of London.".into()), Some("alfa-by-name".into())));
        world.audiodb.insert(format!("i={SAL_DE}"), ("221".into(), Some("Salamanda of Berlin.".into()), Some("sal-de".into())));
        world.audiodb.insert(format!("i={SAL_KR}"), ("222".into(), Some("Salamanda of Seoul.".into()), Some("sal-kr".into())));
    }
    let now = cratarr_store::app::moment::now_secs();
    for a in [kelpe, kelpe2, alfa, sal_de, sal_kr] {
        read(&w, a, now).await;
    }
    // X8: neither Kelpe read by the name they share.
    assert!(!pic.searched().iter().any(|q| q.contains("Kelpe")), "never asked by a name two artists here hold: {:?}", pic.searched());
    let store = w.app.artists.clone().unwrap();
    for (a, name) in [(kelpe, "ar-231's"), (kelpe2, "ar-371's")] {
        assert!(store.candidates(&format!("ar-{a}")).is_empty(), "{name}: nothing kept by a shared name");
        assert!(stand_in(&picture(&w, by, a).await), "{name}: the stand-in until a reference finds one");
    }
    // Alfa Mist: one key, the page's and Home's.
    let alfa_pic = picture(&w, by, alfa).await;
    let alfa_url = alfa_pic["url"].as_str().unwrap_or_else(|| panic!("Alfa Mist's photo: {alfa_pic}")).to_string();
    let (status, v) = ask(&w, by, Method::GET, "/api/home/artists", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let home = v["artists"].as_array().into_iter().flatten().find(|a| a["id"] == format!("ar-{alfa}")).cloned().unwrap_or_else(|| panic!("Alfa Mist on Home: {v}"));
    assert_eq!(home["picture"]["url"], alfa_url.as_str(), "Home shows the page's picture: {home}");
    let (status, _, bytes) = fetched(&w, by, &alfa_url).await;
    assert_eq!((status, bytes.as_str()), (StatusCode::OK, "bytes:alfa"), "by its catalogue MusicBrainz reference");
    // Each Salamanda its own.
    let (de, kr) = (picture(&w, by, sal_de).await, picture(&w, by, sal_kr).await);
    assert_ne!(de["url"], kr["url"], "two namesakes, two pictures");
    assert_eq!(fetched(&w, by, de["url"].as_str().unwrap()).await.2, "bytes:sal-de");
    assert_eq!(fetched(&w, by, kr["url"].as_str().unwrap()).await.2, "bytes:sal-kr");
    assert_eq!(store.candidates(&format!("ar-{sal_de}")).len(), 1, "kept on its id");
    // Never `photo: true` with a 404.
    for a in [kelpe, kelpe2, alfa, sal_de, sal_kr] {
        let (flag, _) = about(&w, by, a).await;
        let (status, _, _) = fetched(&w, by, &format!("/api/artists/ar-{a}/photo")).await;
        assert_eq!(flag, status == StatusCode::OK, "ar-{a}: About's photo flag and its photo agree ({status})");
    }
}

/// PIC.2's server half: `ar-351` Grouch, each source having answered none, its record "Further" with a cover; `ar-361` Sigur Rós with
/// a TheAudioDB photo. Every answer naming them carries the one field: the entity, the record's chips, Home's Artists to explore,
/// RelatedArtists' rows, search's artist rows. Then the stand-in for Grouch and the photo for Sigur Rós, from the field each answer
/// carries; none shows "Further"'s cover for Grouch. Never a cover for an artist; a chip without its picture. Red first: Home's,
/// related's and search's rows carry no field (search's an unversioned photo address for every artist, Grouch's a 404).
#[tokio::test]
async fn every_artist_answer_carries_its_picture() {
    let w = Whole::open_own_with_data("pic-2").await;
    let pic = Pic::set().await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    covered(&w, &["Grouch/Further", "Sigur Ros/Agaetis", "Sigur Ros/Takk"]);
    more(
        &w,
        &[
            by_id("Grouch/Further", "Further", "Grouch", None, 2),
            by_id("Sigur Ros/Agaetis", "Ágætis byrjun", "Sigur Rós", Some(SIGUR), 2),
            by_id("Sigur Ros/Takk", "Takk...", "Sigur Rós", Some(SIGUR), 2),
        ]
        .concat(),
    );
    let cat = w.app.library.catalogue();
    let grouch = cat.artist_of("Grouch").unwrap().expect("Grouch");
    let sigur = holder(&w, SIGUR);
    pic.world().audiodb.insert(format!("i={SIGUR}"), ("361".into(), Some("Sigur Rós, of Reykjavík.".into()), Some("sigur".into())));
    let now = cratarr_store::app::moment::now_secs();
    read(&w, grouch, now).await;
    read(&w, sigur, now).await;
    let sigur_pic = picture(&w, by, sigur).await;
    assert_eq!(sigur_pic["source"], "theaudiodb", "{sigur_pic}");
    let url = sigur_pic["url"].as_str().expect("an address").to_string();
    let grouch_pic = picture(&w, by, grouch).await;
    assert!(stand_in(&grouch_pic), "the entity: {grouch_pic}");
    // The record's chips.
    let further = view(&w, by, &album(&w, "Grouch/Further")).await;
    let chip = &further["properties"]["artists"]["value"][0];
    assert!(stand_in(&chip["picture"]), "the record chip: {chip}");
    let takk = view(&w, by, &album(&w, "Sigur Ros/Takk")).await;
    assert_eq!(takk["properties"]["artists"]["value"][0]["picture"]["url"], url.as_str(), "{takk}");
    // Home's Artists to explore (only those with a biography: Sigur Rós).
    let (status, v) = ask(&w, by, Method::GET, "/api/home/artists", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let home = v["artists"].as_array().into_iter().flatten().find(|a| a["id"] == format!("ar-{sigur}")).cloned().unwrap_or_else(|| panic!("Sigur Rós on Home: {v}"));
    assert_eq!(home["picture"]["url"], url.as_str(), "Home's: {home}");
    // RelatedArtists: Sigur Rós' kept look names Grouch, the library's.
    let found = json!({ "at": now, "artists": [{ "name": "Grouch", "why": ["Listened alongside"], "score": 1.0 }] });
    w.served.userdata.set_related_artists(SIGUR, now, &found.to_string()).unwrap();
    let (status, v) = ask(&w, by, Method::GET, &format!("/api/artists/related?id=ar-{sigur}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let row = v["artists"].as_array().into_iter().flatten().find(|a| a["id"] == format!("ar-{grouch}")).cloned().unwrap_or_else(|| panic!("Grouch related: {v}"));
    assert!(stand_in(&row["picture"]), "the related row: {row}");
    // Search's rows.
    for (q, artist, want) in [("Grouch", grouch, None), ("Sigur", sigur, Some(url.as_str()))] {
        let (status, v) = ask(&w, by, Method::GET, &format!("/api/search?q={q}&kinds=artist"), Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        let item = v["groups"]["artist"]["items"].as_array().into_iter().flatten().find(|i| i["id"] == format!("ar-{artist}")).cloned().unwrap_or_else(|| panic!("{q} found: {v}"));
        assert_eq!(item["picture"]["url"].as_str(), want, "search's {q}: {item}");
        assert_eq!(item["picture"]["stand_in"], want.is_none(), "{item}");
        assert_eq!(item["cover"].as_str(), want, "its cover the field's address alone: {item}");
        no_cover(&item, q);
    }
    for (p, what) in [(&grouch_pic, "the entity"), (&chip["picture"], "the chip"), (&row["picture"], "related")] {
        no_cover(p, what);
    }
}

/// PIC.4: `ar-361`'s TheAudioDB photo shown since t (Commons' kept beside it at the same read); at t + 90 days the re-read finds a
/// different TheAudioDB photo; later TheAudioDB answers none. Then: the new photo kept as a candidate and the shown one stays; after
/// "none", the next candidate that answered shows (Commons'); every file a candidate names stays on disk. Never a re-read replacing
/// the shown photo; a file deleted while a candidate names it. Red first: the re-read's INSERT replaces `photo` (rec/artists.rs:187-192).
#[tokio::test]
async fn a_reread_keeps_the_shown_photo() {
    let w = Whole::open_own_with_data("pic-4").await;
    let pic = Pic::set().await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    more(&w, &by_id("Sigur Ros/Agaetis", "Ágætis byrjun", "Sigur Rós", Some(SIGUR), 2));
    let sigur = holder(&w, SIGUR);
    {
        let mut world = pic.world();
        world.audiodb.insert(format!("i={SIGUR}"), ("361".into(), Some("Sigur Rós.".into()), Some("sigur-1".into())));
        world.wikidata.insert(SIGUR.into(), "Q361".into());
        world.commons.insert("Q361".into(), "Sigur-wm".into());
    }
    let (t, day) = (cratarr_store::app::moment::now_secs() - 200 * 86_400, 86_400);
    read(&w, sigur, t).await;
    let first = picture(&w, by, sigur).await;
    assert_eq!(first["source"], "theaudiodb", "{first}");
    assert_eq!(fetched(&w, by, first["url"].as_str().unwrap()).await.2, "bytes:sigur-1");
    // The re-read at t + 90 days: another TheAudioDB photo.
    pic.world().audiodb.insert(format!("i={SIGUR}"), ("361".into(), Some("Sigur Rós.".into()), Some("sigur-2".into())));
    read(&w, sigur, t + 90 * day).await;
    assert_eq!(picture(&w, by, sigur).await, first, "Never a re-read replacing the shown photo");
    assert_eq!(fetched(&w, by, first["url"].as_str().unwrap()).await.2, "bytes:sigur-1", "Never a re-read replacing the shown photo: its bytes the first's");
    let store = w.app.artists.clone().unwrap();
    let key = format!("ar-{sigur}");
    let kept = store.candidates(&key);
    assert_eq!(kept.len(), 3, "the new photo kept beside the two: {kept:?}");
    // Later TheAudioDB answers none.
    pic.world().audiodb.remove(&format!("i={SIGUR}"));
    read(&w, sigur, t + 120 * day).await;
    let next = picture(&w, by, sigur).await;
    assert_eq!(next["source"], "commons", "the next candidate that answered: {next}");
    assert_eq!(next["credit"]["author"], "A. Person", "with its credit: {next}");
    assert_ne!(next["url"], first["url"], "another picture, another address");
    assert_eq!(fetched(&w, by, next["url"].as_str().unwrap()).await.2, "bytes:Sigur-wm");
    let kept = store.candidates(&key);
    assert_eq!(kept.len(), 3, "\"none\" drops nothing");
    for c in &kept {
        assert!(store.photo_path(&c.file).exists(), "{} stays on disk while a candidate names it", c.file);
    }
}

/// PIC.5: a page showing `ar-361`'s photo; then PIC.4's "none" (Commons' showing next), then Commons' "none" too (the stand-in). Then
/// `v` changes, so the address changes; the change log tells `ar-361` (LVA.1), for the page to draw the new field; the address of what
/// shows is kept for good, an unversioned one or a version no longer shown asked again each time; the stand-in has no address, so
/// nothing fails. Never a day's stale photo from `max-age=86400` on an unversioned address (api.rs:6642). Red first: the address is
/// unversioned and cached a day; a photo answered logs nothing.
#[tokio::test]
async fn a_pictures_address_changes_with_it() {
    let w = Whole::open_own_with_data("pic-5").await;
    let pic = Pic::set().await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    more(&w, &by_id("Sigur Ros/Agaetis", "Ágætis byrjun", "Sigur Rós", Some(SIGUR), 2));
    let sigur = holder(&w, SIGUR);
    {
        let mut world = pic.world();
        world.audiodb.insert(format!("i={SIGUR}"), ("361".into(), None, Some("sigur-1".into())));
        world.wikidata.insert(SIGUR.into(), "Q361".into());
        world.commons.insert("Q361".into(), "Sigur-wm".into());
    }
    let (t, day) = (cratarr_store::app::moment::now_secs() - 200 * 86_400, 86_400);
    read(&w, sigur, t).await;
    let shown = picture(&w, by, sigur).await;
    let url = shown["url"].as_str().expect("a versioned address").to_string();
    assert!(url.starts_with(&format!("/api/artists/ar-{sigur}/photo?v=")), "{url}");
    let (status, cache, _) = fetched(&w, by, &url).await;
    assert_eq!((status, cache.as_deref()), (StatusCode::OK, Some(cratarr_domain::artist::PHOTO_KEPT)), "what shows: kept for good");
    let (status, cache, _) = fetched(&w, by, &format!("/api/artists/ar-{sigur}/photo")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(cache.as_deref().is_some_and(|c| !c.contains("max-age=86400") && c.contains("no-cache")), "unversioned: asked again each time ({cache:?})");
    // TheAudioDB answers none: Commons' shows.
    pic.world().audiodb.remove(&format!("i={SIGUR}"));
    let at = rev(&w);
    read(&w, sigur, t + 90 * day).await;
    let next = picture(&w, by, sigur).await;
    let url2 = next["url"].as_str().expect("Commons' address").to_string();
    assert_ne!(url2, url, "v changed, so the address changed");
    assert!(artist_rows(&w, by, at).await.contains(&(format!("ar-{sigur}"), "changed".to_string())), "the change log tells ar-{sigur}");
    let (_, cache, bytes) = fetched(&w, by, &url).await;
    assert!(cache.as_deref().is_some_and(|c| c.contains("no-cache")), "the old version's address, no longer shown, is never kept ({cache:?})");
    assert_eq!(bytes, "bytes:Sigur-wm", "it answers what shows now");
    assert_eq!(fetched(&w, by, &url2).await.1.as_deref(), Some(cratarr_domain::artist::PHOTO_KEPT));
    // Commons answers none too: the stand-in, which has no address.
    pic.world().commons.clear();
    let at = rev(&w);
    read(&w, sigur, t + 120 * day).await;
    let none = picture(&w, by, sigur).await;
    assert!(stand_in(&none), "the stand-in: {none}");
    assert!(artist_rows(&w, by, at).await.contains(&(format!("ar-{sigur}"), "changed".to_string())), "told again");
    assert_eq!(about(&w, by, sigur).await.0, false, "About says no photo");
    // The same answers again: what shows is unchanged, nothing logged.
    let at = rev(&w);
    read(&w, sigur, t + 150 * day).await;
    assert!(artist_rows(&w, by, at).await.is_empty(), "nothing changed, nothing told");
}

/// UPG.9 (T-DC3-20, L17): 0.17's artist-info.sqlite keyed two ways: `mbid:ced3…` (Salamanda (2)'s), `mbid:c18f…` (Salamanda (1)'s,
/// a Commons photo with its credit), `mbid:caribou` and `name:caribou` (two rows for one artist, by the two builders; Home's read
/// first), `name:kelpe` (TheAudioDB by name, `ar-231` and `ar-371` of that key), `name:low tide choir` (Discover's, no artist here),
/// and a file no row names. The step: an `mbid:` row to the artist holding that id; a `name:` row to the one artist of that key with
/// no MusicBrainz id, else the name's one artist; Caribou's two rows two candidates of `ar-321`, the page's (`mbid:`) shown;
/// `name:kelpe` unshown on both Kelpes, each showing the stand-in; Low Tide Choir's kept by its name; every file stays, the file no row
/// names listed, none deleted. Cut off before its mark it leaves nothing; run again, nothing. Never a photo file deleted; a namesake
/// shown another's photo; a row lost; a service asked. Red first: no part (the store stays keyed two ways).
#[tokio::test]
async fn photos_move_to_artist_ids() {
    let w = Whole::open_own_with_data("upg-9").await;
    let pic = Pic::set().await;
    let me = w.session("me");
    let by = ("cookie", me.as_str());
    more(
        &w,
        &[
            by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 1),
            by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 1),
            by_id("Caribou/Andorra", "Andorra", "Caribou", Some(CARIBOU), 1),
            by_id("Kelpe/Fourth Hit", "Fourth Hit", "Kelpe", None, 1),
        ]
        .concat(),
    );
    let cat = w.app.library.catalogue();
    let kelpe = cat.artist_of("Kelpe").unwrap().expect("Kelpe");
    let kelpe2 = cat.artist_by_reference(&Ref::new("discogs", "artist", "371"), "Kelpe", "search", false).unwrap();
    let (sal_de, sal_kr, caribou) = (holder(&w, SAL_DE), holder(&w, SAL_KR), holder(&w, CARIBOU));
    // 0.17's store, as it was left: its table and its files.
    let store = w.app.artists.clone().expect("the artist store");
    let credit = json!({ "author": "A. Person", "licence": "CC BY-SA 4.0", "url": "https://commons.wikimedia.org/wiki/File:Salamanda.jpg" }).to_string().replace('\'', "''");
    // Read lately (not due again: About's GET reads what is kept), Caribou by name (Home's builder) before its page's read.
    let now = cratarr_store::app::moment::now_secs();
    let (lately, by_name, by_page) = (now - 500, now - 2000, now - 1000);
    store.exec_for_tests(&format!(
        "CREATE TABLE IF NOT EXISTS artist_info (key TEXT PRIMARY KEY, name TEXT NOT NULL, mbid TEXT, adb TEXT, bio TEXT, photo TEXT, read_at INTEGER NOT NULL, credit TEXT, commons INTEGER NOT NULL DEFAULT 0);
         INSERT INTO artist_info VALUES ('mbid:{SAL_KR}', 'Salamanda', '{SAL_KR}', '222', 'Salamanda of Seoul.', '222.jpg', {lately}, NULL, 2);
         INSERT INTO artist_info VALUES ('mbid:{SAL_DE}', 'Salamanda', '{SAL_DE}', NULL, NULL, 'wm-{SAL_DE}.jpg', {lately}, '{credit}', 2);
         INSERT INTO artist_info VALUES ('name:caribou', 'Caribou', NULL, '321', 'Caribou, by name.', '321-by-name.jpg', {by_name}, NULL, 2);
         INSERT INTO artist_info VALUES ('mbid:{CARIBOU}', 'Caribou', '{CARIBOU}', '321', 'Caribou.', '321.jpg', {by_page}, NULL, 2);
         INSERT INTO artist_info VALUES ('name:kelpe', 'Kelpe', NULL, '900', 'Some Kelpe.', '900.jpg', {lately}, NULL, 2);
         INSERT INTO artist_info VALUES ('name:low tide choir', 'Low Tide Choir', NULL, '700', 'A choir.', '700.jpg', {lately}, NULL, 2);
         INSERT INTO artist_info VALUES ('name:grouch', 'Grouch', NULL, NULL, NULL, NULL, {lately}, NULL, 2);"
    ));
    let files = ["222.jpg", &format!("wm-{SAL_DE}.jpg"), "321-by-name.jpg", "321.jpg", "900.jpg", "700.jpg", "stray.jpg"];
    for f in &files {
        std::fs::write(store.photo_path(f), format!("bytes:{f}")).unwrap();
    }
    crate::artists_dc3a3::step(&w);
    // Cut off after its writes, before its mark: nothing of it kept.
    let cut = crate::app::core::upgrade::step_018_stores(&w.app, Arc::new(|part: &str| if part == "018:photos" { anyhow::bail!("cut off") } else { Ok(()) })).await;
    assert!(cut.is_err(), "the part cut off fails the step, naming itself");
    assert!(store.candidates(&format!("ar-{sal_kr}")).is_empty(), "a part cut off leaves nothing half done");
    let report = crate::app::core::upgrade::step_018_stores(&w.app, Arc::new(|_: &str| Ok(()))).await.unwrap().expect("its run");
    let photos = &report["photos"];
    assert!(photos.is_object(), "reported: {report}");
    assert_eq!(pic.asks.asked(), Vec::new(), "the step asks no service");
    // An `mbid:` row to the artist holding its id.
    let kr = picture(&w, by, sal_kr).await;
    assert_eq!((kr["source"].as_str(), fetched(&w, by, kr["url"].as_str().unwrap_or("/x")).await.2.as_str()), (Some("theaudiodb"), "bytes:222.jpg"), "{kr}");
    let de = picture(&w, by, sal_de).await;
    assert_eq!((de["source"].as_str(), de["credit"]["author"].as_str()), (Some("commons"), Some("A. Person")), "a Commons photo with its credit: {de}");
    assert_eq!(about(&w, by, sal_kr).await.1.as_deref(), Some("Salamanda of Seoul."), "its facts too");
    // Caribou's two rows: two candidates, the page's shown.
    assert_eq!(store.candidates(&format!("ar-{caribou}")).len(), 2, "two candidates of one artist");
    let shown = picture(&w, by, caribou).await;
    assert_eq!(fetched(&w, by, shown["url"].as_str().expect("Caribou's")).await.2, "bytes:321.jpg", "the one the artist page showed stays shown");
    // Kelpe's by name: unshown on both.
    for a in [kelpe, kelpe2] {
        let kept = store.candidates(&format!("ar-{a}"));
        assert!(kept.iter().any(|c| c.file == "900.jpg" && c.unshown), "ar-{a}: kept as an unshown candidate: {kept:?}");
        assert!(stand_in(&picture(&w, by, a).await), "ar-{a}: the stand-in until read by its own reference");
        assert_eq!(about(&w, by, a).await, (false, None), "ar-{a}: never another's facts");
    }
    // Discover's by name, kept by it.
    let (status, v) = ask(&w, by, Method::GET, "/api/discover/artist?name=Low%20Tide%20Choir", Value::Null).await;
    assert_eq!((status, v["photo"].as_bool(), v["bio"].as_str()), (StatusCode::OK, Some(true), Some("A choir.")), "{v}");
    // Discover's by a name nothing is kept for: every key written, `photo_credit` null too (SCENARIOS-S3 T1).
    let (status, v) = ask(&w, by, Method::GET, "/api/discover/artist?name=Nobody%20Kept%20Here", Value::Null).await;
    assert_eq!((status, v), (StatusCode::OK, json!({ "bio": null, "photo": false, "photo_credit": null })), "nothing found");
    // Every file stays; the one no row names listed.
    for f in &files {
        assert!(store.photo_path(f).exists(), "{f} stays");
    }
    assert!(photos.to_string().contains("stray.jpg"), "the file no row names listed: {photos}");
    // Run again: nothing.
    assert_eq!(crate::app::core::upgrade::step_018_stores(&w.app, Arc::new(|_: &str| Ok(()))).await.unwrap(), None, "a second run does nothing");
    assert_eq!(store.candidates(&format!("ar-{caribou}")).len(), 2);
}
