//! Discogs (0.9.5, the owner: "Discogs, with an app key and secret"): albums' masters, their images, genres and
//! styles, and artists' images. The server's own key and secret (Settings › Server; never shown, never in an address)
//! go in the Authorization header; without them Discogs answers at its anonymous pace and gives no images. One turn
//! for every call (`TURN`, TN.4), kept under the limit Discogs reports in each reply. An album's master is MusicBrainz's link from its
//! release group first, else Discogs' own search by artist and title (which needs the key).

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use anyhow::Result;
use serde_json::Value;

use cratarr_store::userdata::UserData;
use cratarr_outside::app::turn::Turn;

/// Where the key and secret are kept (user data's server choices, as the server's Last.fm key).
pub const KEY: &str = "discogs:key";
pub const SECRET: &str = "discogs:secret";
const API: &str = "https://api.discogs.com";
/// Discogs' limits a minute, until a reply says.
const ANONYMOUS_PER_MINUTE: u32 = 25;
const KEYED_PER_MINUTE: u32 = 60;
/// Discogs counts its limit over a moving minute: one spent, every caller held this long.
const MOVING_MINUTE: Duration = Duration::from_secs(60);
/// An album's cover found (or not) is kept this long before it is looked for again.
const COVER_FOUND_SECS: i64 = 30 * 86_400;
const COVER_NONE_SECS: i64 = 7 * 86_400;

/// The limit a minute Discogs said last (0: not yet).
static PER_MINUTE: AtomicU32 = AtomicU32::new(0);
use cratarr_store::userdata::is_mbid;

/// The limit a minute Discogs reported last, for Settings.
pub fn per_minute() -> Option<u32> {
    Some(PER_MINUTE.load(Ordering::Relaxed)).filter(|n| *n > 0)
}

/// A key or secret as Discogs gives them: letters and digits.
pub fn valid(s: &str) -> bool {
    (8..=64).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The server's key and secret, where both are saved.
pub fn credentials(ud: &UserData) -> Result<Option<(String, String)>> {
    let get = |k: &str| ud.import_choice(k).map(|v| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
    Ok(match (get(KEY)?, get(SECRET)?) {
        (Some(k), Some(s)) => Some((k, s)),
        _ => None,
    })
}

/// Discogs as a caller asks it (G2.3: no locator): with the key and secret the user data of its server saves, read at each request
/// (a key changed in Settings applies to the next). `anonymous()` asks with none (Discogs allows it, at its lower pace): only where
/// there is no server, said where it is used. No `Default`: a caller that forgets its server shows.
#[derive(Clone)]
pub struct Discogs(Option<std::sync::Arc<UserData>>);

impl Discogs {
    /// Discogs as `served` asks it.
    pub fn of(served: &cratarr_served::serve::Serve) -> Self {
        Self(Some(served.userdata.clone()))
    }

    /// Discogs as these user data's key asks it (a holder that keeps its server's user data, not the server: the references door).
    pub fn with(userdata: std::sync::Arc<UserData>) -> Self {
        Self(Some(userdata))
    }

    /// Discogs with no key: only where there is no server.
    pub fn anonymous() -> Self {
        Self(None)
    }

    /// The key and secret as its user data saves them now (read at each request); none anonymous.
    async fn saved(&self) -> Option<(String, String)> {
        let ud = self.0.clone()?;
        cratarr_core::run::spawn_blocking(move || credentials(&ud)).await.ok()?.ok()?
    }
}

/// The time between two calls at `per_minute`, a little over it.
fn gap(per_minute: u32) -> Duration {
    Duration::from_millis(60_000 / u64::from(per_minute.max(1)) + 50)
}

/// Whether a release group's kept cover answer is a fresh "none" (O6): no cover anywhere, so the Cover Art Archive is not asked for
/// it either while it is kept. Pure.
pub fn none_kept(kept: Option<(i64, Option<String>)>, now: i64) -> bool {
    matches!(kept, Some((at, None)) if now - at <= COVER_NONE_SECS)
}

/// `none_kept` for a release group, as the user data keeps its answer.
pub async fn kept_without_cover(served: &cratarr_served::serve::Serve, rg: &str) -> bool {
    let (ud, key) = (served.userdata.clone(), rg.to_string());
    let kept = cratarr_core::run::spawn_blocking(move || ud.rg_cover(&key)).await.ok().and_then(Result::ok).flatten();
    none_kept(kept, cratarr_store::app::moment::now_secs())
}

/// What a reply says of the limits (TN.4): the limit a minute, `turn`'s questions `gap` apart at it from the next on; and every caller
/// held a minute when one call or none is left.
fn note_limits(turn: &Turn, h: &reqwest::header::HeaderMap) {
    let num = |name: &str| h.get(name).and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<u32>().ok());
    if let Some(n) = num("x-discogs-ratelimit") {
        PER_MINUTE.store(n, Ordering::Relaxed);
        turn.set_apart(gap(n));
    }
    if num("x-discogs-ratelimit-remaining").is_some_and(|left| left <= 1) {
        turn.hold_for(MOVING_MINUTE);
    }
}

/// A master Discogs' search finds for free words (0076, Beyond): its id, title and artist (its "Artist - Title" split,
/// the artist's "(2)" taken off), year, picture, and its page on Discogs (shown with "Data from Discogs").
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct FoundMaster {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub year: Option<i32>,
    pub cover: Option<String>,
    pub url: String,
}

/// Discogs' masters for the words, a page of `limit` from `offset` (the key's search: none without it); kept a few
/// minutes per query, so typing back and forth asks nothing again.
pub async fn search_masters(dc: &Discogs, q: &str, limit: usize, offset: usize, by: cratarr_outside::app::outside::By) -> Result<Vec<FoundMaster>> {
    type Kept = std::collections::HashMap<String, (std::time::Instant, Vec<FoundMaster>)>;
    static KEPT: std::sync::OnceLock<std::sync::Mutex<Kept>> = std::sync::OnceLock::new();
    let q = q.trim();
    if q.is_empty() || dc.saved().await.is_none() {
        return Ok(Vec::new());
    }
    let limit = limit.clamp(1, 50);
    let page = offset / limit + 1;
    let key = format!("{}|{limit}|{page}", cratarr_rules::names::key(q));
    let kept = KEPT.get_or_init(Default::default);
    if let Some((at, found)) = kept.lock().unwrap_or_else(|p| p.into_inner()).get(&key).cloned()
        && at.elapsed() < Duration::from_secs(600)
    {
        return Ok(found);
    }
    let mut u = reqwest::Url::parse("https://x/database/search")?;
    u.query_pairs_mut().append_pair("type", "master").append_pair("q", q).append_pair("per_page", &limit.to_string()).append_pair("page", &page.to_string());
    let Some(v) = get(dc, &format!("/database/search?{}", u.query().unwrap_or_default()), by).await? else { return Ok(Vec::new()) };
    let found: Vec<FoundMaster> = v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let id = r["id"].as_u64()?;
            let whole = r["title"].as_str()?;
            let (artist, title) = whole.split_once(" - ").unwrap_or(("", whole));
            let cover = r["cover_image"].as_str().or(r["thumb"].as_str()).filter(|c| !c.is_empty() && !c.contains("spacer.gif")).map(str::to_string);
            let url = r["uri"].as_str().map_or_else(|| format!("https://www.discogs.com/master/{id}"), |p| format!("https://www.discogs.com{p}"));
            Some(FoundMaster { id, title: title.trim().to_string(), artist: clean_name(artist.trim()), year: r["year"].as_str().and_then(|y| y.parse().ok()), cover, url })
        })
        .collect();
    kept.lock().unwrap_or_else(|p| p.into_inner()).insert(key, (std::time::Instant::now(), found.clone()));
    Ok(found)
}

/// One GET of Discogs' API (`path` with its query), in its turn; none where Discogs has no such thing.
async fn get(dc: &Discogs, path: &str, by: cratarr_outside::app::outside::By) -> Result<Option<Value>> {
    if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::DISCOGS) {
        return Ok(None);
    }
    let creds = dc.saved().await;
    let outside = by.outside().clone();
    let sender = by.clone();
    get_in(outside.turn(cratarr_outside::app::outside::Source::Discogs), creds.as_ref(), path, |q: Question| {
        let by = sender.clone();
        async move {
            cratarr_outside::app::outside::sent(cratarr_outside::app::outside::Source::Discogs, &by, move |c| {
                let req = c.get(format!("{API}{}", q.path));
                match q.authorization {
                    Some(a) => req.header(reqwest::header::AUTHORIZATION, a),
                    None => req,
                }
            })
            .await
        }
    }, by)
    .await
}

/// One question to Discogs as it is sent (`get_in`): its path with its query, and the key's Authorization where one is saved.
pub(crate) struct Question {
    pub path: String,
    pub authorization: Option<String>,
}

/// `get`, in `turn`, each question sent by `send` (Discogs' address in `get`; the tests' stand-in for it, TN.4, as a paused clock
/// and sockets do not mix): with the key `creds` where saved. Switched off (0.9.6), Discogs is asked nothing, as if it had nothing.
/// Its 429 holds every caller: a person's question is told the pause it asks for (TN.1); the background's waits it out (O6).
pub(crate) async fn get_in<S, F, E>(turn: &Turn, creds: Option<&(String, String)>, path: &str, send: S, by: cratarr_outside::app::outside::By) -> Result<Option<Value>>
where
    S: Fn(Question) -> F,
    F: std::future::Future<Output = std::result::Result<reqwest::Response, E>>,
    E: Into<anyhow::Error>,
{
    if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::DISCOGS) {
        return Ok(None);
    }
    let authorization = creds.map(|(k, s)| format!("Discogs key={k}, secret={s}"));
    // Its pace until a reply says its limit: the key's, else the anonymous one.
    if per_minute().is_none() {
        turn.set_apart(gap(if creds.is_some() { KEYED_PER_MINUTE } else { ANONYMOUS_PER_MINUTE }));
    }
    // Through the outside sources' gate (OS1): its turn, its answer heard there (out of reach counted, its turn held at its
    // threshold, RN2.4), and first what the reply says of its limits (TN.4). Its 429 holds everyone, not only this caller: a
    // person's question is told the pause; the background's waits it out and is asked again, as every service's (O6).
    let question = || Question { path: path.to_string(), authorization: authorization.clone() };
    let r = cratarr_outside::app::outside::ask_with(Some(turn), cratarr_outside::app::outside::Source::Discogs, by, || send(question()), |r| note_limits(turn, r.headers())).await?;
    match r.status() {
        reqwest::StatusCode::NOT_FOUND => Ok(None),
        _ => Ok(Some(r.error_for_status()?.json().await?)),
    }
}

/// An image as Discogs lists it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Image {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub primary: bool,
}

fn images_of(v: &Value) -> Vec<Image> {
    v["images"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            Some(Image {
                url: i["uri"].as_str().filter(|u| !u.is_empty())?.to_string(),
                width: i["width"].as_u64().map(|w| w as u32),
                height: i["height"].as_u64().map(|h| h as u32),
                primary: i["type"].as_str() == Some("primary"),
            })
        })
        .collect()
}

/// A master as Cratarr uses it: its images (the primary first), genres and styles, and its main release.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Master {
    pub id: u64,
    pub images: Vec<Image>,
    pub genres: Vec<String>,
    pub styles: Vec<String>,
    pub main_release: Option<u64>,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).collect()
}

pub async fn master(dc: &Discogs, id: u64, by: cratarr_outside::app::outside::By) -> Result<Option<Master>> {
    let Some(v) = get(dc, &format!("/masters/{id}"), by).await? else { return Ok(None) };
    let mut images = images_of(&v);
    images.sort_by_key(|i| !i.primary);
    Ok(Some(Master { id, images, genres: strings(&v["genres"]), styles: strings(&v["styles"]), main_release: v["main_release"].as_u64() }))
}

/// A Discogs id of this kind (`master`, `artist`, `release`) among MusicBrainz's links ("…discogs.com/master/123").
pub fn id_in(urls: &[String], kind: &str) -> Option<u64> {
    let mark = format!("discogs.com/{kind}/");
    urls.iter().find_map(|u| u.split(&mark).nth(1)?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
}

/// A MusicBrainz entity's links (`release-group`, `artist`, `label`), MusicBrainz asked at its pace.
pub(crate) async fn mb_links(entity: &str, id: &str, by: cratarr_outside::app::outside::By) -> Result<Vec<String>> {
    if !is_mbid(id) {
        return Ok(Vec::new());
    }
    let v: Value = cratarr_outside::app::musicbrainz::get(format!("https://musicbrainz.org/ws/2/{entity}/{id}?inc=url-rels&fmt=json"), by).await?.error_for_status()?.json().await?;
    Ok(v["relations"].as_array().into_iter().flatten().filter_map(|r| r["url"]["resource"].as_str().map(str::to_string)).collect())
}

/// An album's master: MusicBrainz's link from its release group, else Discogs' search by artist and title (with the
/// key only: Discogs' search needs it), the first whose "Artist - Title" is the album's.
pub async fn master_of(dc: &Discogs, release_group: Option<&str>, artist: &str, title: &str, by: cratarr_outside::app::outside::By) -> Result<Option<u64>> {
    Ok(masters_of(dc, release_group, artist, title, by).await?.into_iter().next())
}

/// The masters Discogs' search finds for an album by its names alone (F53.7, an arrival's job: never by a link it has not, never
/// Bandcamp's): every one of its first five whose "Artist - Title" is the album's, in the search's order; none without a key.
pub async fn masters_by_names(dc: &Discogs, artist: &str, title: &str, by: cratarr_outside::app::outside::By) -> Result<Vec<u64>> {
    masters_of(dc, None, artist, title, by).await
}

/// An album's possible masters: MusicBrainz's link from its release group alone, else every one of Discogs' first five
/// search results whose "Artist - Title" is the album's, in the search's order (a same-named single or EP among them).
async fn masters_of(dc: &Discogs, release_group: Option<&str>, artist: &str, title: &str, by: cratarr_outside::app::outside::By) -> Result<Vec<u64>> {
    if let Some(rg) = release_group
        && let Some(id) = id_in(&mb_links("release-group", rg, by.clone()).await?, "master")
    {
        return Ok(vec![id]);
    }
    if artist.trim().is_empty() || title.trim().is_empty() || dc.saved().await.is_none() {
        return Ok(Vec::new());
    }
    let mut q = reqwest::Url::parse("https://x/database/search")?;
    q.query_pairs_mut().append_pair("type", "master").append_pair("artist", artist).append_pair("release_title", title).append_pair("per_page", "5");
    let Some(v) = get(dc, &format!("/database/search?{}", q.query().unwrap_or_default()), by).await? else { return Ok(Vec::new()) };
    let want = cratarr_rules::names::loose(&format!("{artist} - {title}"));
    Ok(v["results"].as_array().into_iter().flatten().filter(|r| r["title"].as_str().is_some_and(|t| cratarr_rules::names::loose(t) == want)).filter_map(|r| r["id"].as_u64()).collect())
}

/// A Discogs release's tracklist as counted: its tracks (an index track's parts each one, headings none), and their
/// length (s) where every one has one.
fn tracklist_size(release: &Value) -> (usize, Option<u64>) {
    let (mut n, mut secs) = (0usize, Some(0u64));
    for t in release["tracklist"].as_array().into_iter().flatten() {
        let parts: Vec<&Value> = match t["type_"].as_str() {
            Some("heading") => continue,
            Some("index") => match t["sub_tracks"].as_array() {
                Some(s) if !s.is_empty() => s.iter().collect(),
                _ => vec![t],
            },
            _ => vec![t],
        };
        for p in parts {
            n += 1;
            secs = secs.zip(p["duration"].as_str().and_then(cratarr_base::app::renumber_base::duration)).map(|(a, b)| a + u64::from(b));
        }
    }
    (n, secs.filter(|_| n > 0))
}

/// Whether a Discogs release is the album (0.10, the owner: albums were typed from their same-named single): by length
/// where Discogs gives every track's, within 15%; else by tracks, within two or a fifth, whichever is more. An empty
/// tracklist is never the album.
fn fits((n, length): (usize, Option<u64>), tracks: usize, secs: u64) -> bool {
    if n == 0 || tracks == 0 {
        return false;
    }
    match length {
        Some(l) if secs > 0 => l.abs_diff(secs) * 100 <= secs * 15,
        _ => n.abs_diff(tracks) <= 2 || n.abs_diff(tracks) * 5 <= tracks,
    }
}

/// The main release of the first of the album's masters that `fits` it, each asked in turn (`main_release`); none where
/// none does: the type is then left unknown, never taken from another record.
#[cfg_attr(not(test), allow(dead_code))] // `types_pass`'s, folded into the one scheduled job (T-CRED-28)
async fn fitting_release<F, Fut>(masters: Vec<u64>, tracks: usize, secs: u64, mut main_release: F) -> Result<Option<Value>>
where
    F: FnMut(u64) -> Fut,
    Fut: std::future::Future<Output = Result<Option<Value>>>,
{
    for m in masters {
        if let Some(r) = main_release(m).await?
            && fits(tracklist_size(&r), tracks, secs)
        {
            return Ok(Some(r));
        }
    }
    Ok(None)
}

/// Some of a master's releases (its `main` one left out: the master's images are its), each with what it is
/// ("CD · Germany · 2012").
pub async fn versions(dc: &Discogs, master: u64, main: Option<u64>, most: usize, by: cratarr_outside::app::outside::By) -> Result<Vec<(u64, String)>> {
    let Some(v) = get(dc, &format!("/masters/{master}/versions?per_page={}", most + 1), by).await? else { return Ok(Vec::new()) };
    Ok(v["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let id = r["id"].as_u64().filter(|id| Some(*id) != main)?;
            let format = r["major_formats"].as_array().and_then(|f| f.first()).and_then(|f| f.as_str()).or(r["format"].as_str()).unwrap_or_default();
            let year = r["released"].as_str().and_then(|d| d.get(..4)).filter(|y| *y != "0000").unwrap_or_default();
            let what: Vec<&str> = [format, r["country"].as_str().unwrap_or_default(), year].into_iter().filter(|s| !s.is_empty()).collect();
            Some((id, if what.is_empty() { "Release".to_string() } else { what.join(" · ") }))
        })
        .take(most)
        .collect())
}

/// A master's releases with their format as Discogs lists them ("CD", "File", "Vinyl"), at most `most` (Renumber).
pub async fn version_formats(dc: &Discogs, master: u64, most: usize, by: cratarr_outside::app::outside::By) -> Result<Vec<(u64, String)>> {
    let Some(v) = get(dc, &format!("/masters/{master}/versions?per_page={most}"), by).await? else { return Ok(Vec::new()) };
    Ok(v["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let format = r["major_formats"].as_array().and_then(|f| f.first()).and_then(|f| f.as_str()).or(r["format"].as_str()).unwrap_or_default();
            Some((r["id"].as_u64()?, format.to_string()))
        })
        .collect())
}

/// A release as Discogs gives it: its formats and tracklist (Renumber).
pub async fn release_raw(dc: &Discogs, release: u64, by: cratarr_outside::app::outside::By) -> Result<Option<Value>> {
    get(dc, &format!("/releases/{release}"), by).await
}

/// A release's images, the primary first.
pub async fn release_images(dc: &Discogs, release: u64, by: cratarr_outside::app::outside::By) -> Result<Vec<Image>> {
    let Some(v) = get(dc, &format!("/releases/{release}"), by).await? else { return Ok(Vec::new()) };
    let mut images = images_of(&v);
    images.sort_by_key(|i| !i.primary);
    Ok(images)
}

/// An artist's primary image on Discogs, by their Discogs id (held, or MusicBrainz's link from the artist: the artist store asks
/// MusicBrainz once for both its links, PIC); and their Discogs page.
pub async fn artist_image_of(dc: &Discogs, id: u64, by: cratarr_outside::app::outside::By) -> Result<Option<(Image, String)>> {
    let Some(v) = artist_answer(dc, id, by).await? else { return Ok(None) };
    let mut images = images_of(&v);
    images.sort_by_key(|i| !i.primary);
    let page = v["uri"].as_str().map_or_else(|| format!("https://www.discogs.com/artist/{id}"), str::to_string);
    Ok(images.into_iter().next().map(|i| (i, page)))
}

/// An album's cover for a release group not in the library (Discover, missing albums, requests): the Cover Art
/// Archive's where it has one, else its Discogs master's primary image; none otherwise. Kept a month (a week when none).
pub async fn release_group_cover(dc: &Discogs, served: &cratarr_served::serve::Serve, rg: &str, by: cratarr_outside::app::outside::By) -> Result<Option<String>> {
    if !is_mbid(rg) {
        return Ok(None);
    }
    let now = cratarr_store::app::moment::now_secs();
    let (ud, key) = (served.userdata.clone(), rg.to_string());
    if let Some((at, url)) = cratarr_core::run::spawn_blocking(move || ud.rg_cover(&key)).await??
        && now - at <= if url.is_some() { COVER_FOUND_SECS } else { COVER_NONE_SECS }
    {
        return Ok(url);
    }
    let caa = format!("https://coverartarchive.org/release-group/{rg}/front-250");
    let found = if cratarr_outside::app::outside::ask(cratarr_outside::app::outside::Source::CoverArtArchive, by.clone(), |c| c.head(&caa)).await.is_ok_and(|r| r.status().is_success()) {
        Some(caa)
    } else {
        match master_of(dc, Some(rg), "", "", by.clone()).await? {
            Some(id) => master(dc, id, by).await?.and_then(|m| m.images.into_iter().next()).map(|i| i.url),
            None => None,
        }
    };
    let (ud, key, url) = (served.userdata.clone(), rg.to_string(), found.clone());
    cratarr_core::run::spawn_blocking(move || ud.set_rg_cover(&key, url.as_deref(), now)).await??;
    Ok(found)
}

/// The boot's setup (LOOKUPS R-N3), no loop: Bandcamp's own hold (its bot check's day) seen in Activity while it holds (AC4): no
/// job of its own asks Bandcamp meanwhile: `outside`'s, its App's.
pub fn provide(outside: std::sync::Arc<cratarr_outside::app::outside::Outside>) {
    cratarr_runner::runner().provide("sources", std::sync::Arc::new(move || sources_held(&outside)));
}

/// The background asker for albums whose files carry no genre (the owner: fill gaps only, files never written):
/// their master's genres and styles, kept by album; the library is built with them (`Library::set_extra_genres`). A schedule on the
/// runner (SCENARIOS-RN2 RN2.1), every `ROUND_EVERY` from ten minutes after the start, held while background reading is paused (O5;
/// `schedules()` says so, AC4's words, and no job row is written while it holds: LK.S1): its round a job only where something is due,
/// the one scheduled Discogs job's records (CRED.11 (g), T-CRED-28) and classical's links (0.10).
pub fn start(served: &std::sync::Arc<cratarr_served::serve::Serve>) {
    // Its server held, not looked up (G2.2); `Weak`: the runner is the process's until G2.1, and a server gone (a stop, a test's end)
    // is due nothing.
    let (d, w) = (std::sync::Arc::downgrade(served), std::sync::Arc::downgrade(served));
    let outside = served.outside();
    let due = move || {
        let d = d.clone();
        async move {
            let served = d.upgrade()?;
            let records = super::discogs_facts::pass_due(served.clone(), cratarr_store::app::moment::now_secs()).await.ok()?;
            (!records.0.is_empty() || super::works::discogs_due(&served).await).then(|| (super::discogs_facts::PASS_KIND.to_string(), records))
        }
    };
    let work = move |(due, typed): (Vec<(String, String, String)>, std::collections::HashSet<String>), job: std::sync::Arc<cratarr_runner::Running>| {
        let w = w.clone();
        // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
        let by = cratarr_outside::app::outside::By::job(&outside, job.job());
        async move {
            let Some(served) = w.upgrade() else { return Ok(()) };
            if !due.is_empty() {
                super::discogs_facts::pass_with(served.clone(), due, &typed, &job, by.clone()).await;
            }
            // Classical's (0.10): only through MusicBrainz's links.
            if let Err(e) = super::works::discogs_pass(&served, by).await {
                tracing::info!("discogs: the works' genres and names not asked now: {e:#}");
            }
            Ok(())
        }
    };
    // RN2.3: what is due asked again as a round ends, so Activity shows its next round while something is left.
    let when = cratarr_runner::When::every(ROUND_EVERY).spread().first(Duration::from_secs(600)).paused(cratarr_store::app::switches::background_paused).background().asks_again();
    if let Err(e) = cratarr_runner::runner().every_with(super::discogs_facts::PASS_KIND, when, due, work) {
        tracing::warn!("discogs: the round not scheduled: {e}");
    }
}

/// Discogs' round, a schedule on the runner (SCENARIOS-RN2 RN2.1), 6-hourly: its kind is the pass's (`discogs_facts::PASS_KIND`).
pub const ROUND_EVERY: Duration = Duration::from_secs(6 * 3600);

/// Discogs' typing pass's job kind and key on the runner (A1.1, C.8: a background job on its service's turn).
pub const TYPING: &str = "discogs:type";

/// A job on a service's turn (RL2, RN2.4): while the turn is held, for its limit or its unreachability, the job says "Paused for
/// <service> until …" and counts no try; else it runs. The turn is the one limit: the job waits in it, never in a gate of its own.
pub fn on_turn(job: &cratarr_runner::Handle, turn: &Turn) {
    match turn.paused_until() {
        Some(until) => job.paused_for(cratarr_store::app::reach::label(turn.source()), until),
        None => job.go(),
    }
}

/// The sources held by a deadline of their own (Bandcamp's bot check's day), as Activity lists them: "Bandcamp · Paused until …".
fn sources_held(outside: &cratarr_outside::app::outside::Outside) -> Vec<cratarr_runner::Row> {
    let now = cratarr_store::app::moment::now_secs();
    let Some(until) = cratarr_outside::bandcamp::held_until(outside, now) else { return Vec::new() };
    vec![cratarr_runner::Row {
        id: "source:bandcamp".into(),
        kind: "source:bandcamp".into(),
        state: cratarr_runner::State::Waiting,
        what: "Bandcamp".into(),
        detail: None,
        done: None,
        of: None,
        unit: None,
        waits: Some(cratarr_runner::Wait { what: String::new(), until: Some(until), source: None }),
        at: None,
        last: None,
        tries: None,
        whose: None,
        started: 0,
        finished: None,
    }]
}

/// A background pass's albums in turn while background reading is not paused (Y7): looked at before each, so a pass paused meanwhile
/// stops at its next album, what it found so far kept by its caller.
pub(super) fn until_paused<T>(albums: Vec<T>, pass: &'static str) -> impl Iterator<Item = T> {
    albums.into_iter().take_while(move |_| {
        let paused = cratarr_store::app::switches::background_paused();
        if paused {
            tracing::info!("{pass}: background reading paused; stopped at its next album");
        }
        !paused
    })
}

/// Albums whose type MusicBrainz did not give (0.9.6): the format descriptions ("EP", "Single", "LP", "Compilation")
/// of the main release of the first of their masters whose tracklist fits the album (0.10), kept by album
/// (`dc:<album id>`). An album with a MusicBrainz release waits until MusicBrainz was asked about it; one Discogs typed
/// by an older rule is asked again (`UserData::release_types_asked`).
/// A MusicBrainz release's release group: from its kept answer where that is fresh and came with it (SCENARIOS-S3 O7), asked else.
pub async fn release_group_of(served: &cratarr_served::serve::Serve, release: &str, by: cratarr_outside::app::outside::By) -> Result<Option<String>> {
    if let Some((g, _)) = super::works::kept_group_of(served, release).await? {
        return Ok(Some(g.id));
    }
    let v: Value = cratarr_outside::app::musicbrainz::get(format!("https://musicbrainz.org/ws/2/release/{release}?inc=release-groups&fmt=json"), by).await?.error_for_status()?.json().await?;
    Ok(v["release-group"]["id"].as_str().map(str::to_string))
}

/// A label as a MusicBrainz release names it (F9): its name, its MBID, and the release's catalogue number there.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MbLabel {
    pub name: String,
    pub mbid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catno: Option<String>,
}

/// A MusicBrainz release's release group and its labels (F9): `release_group_of`'s one question, its labels with it (`+labels`).
/// From its kept answer where that is fresh and came with them (SCENARIOS-S3 O7).
pub(super) async fn release_group_and_labels(served: &cratarr_served::serve::Serve, release: &str, by: cratarr_outside::app::outside::By) -> Result<(Option<String>, Vec<MbLabel>)> {
    if let Some((g, labels)) = super::works::kept_group_of(served, release).await? {
        return Ok((Some(g.id), labels));
    }
    let v: Value = cratarr_outside::app::musicbrainz::get(format!("https://musicbrainz.org/ws/2/release/{release}?inc=release-groups+labels&fmt=json"), by).await?.error_for_status()?.json().await?;
    Ok((v["release-group"]["id"].as_str().map(str::to_string), mb_labels_of(&v)))
}

/// A MusicBrainz release's labels (`label-info`, F9): each with its MBID as MusicBrainz writes it, its name and its catalogue number
/// ("[none]" none), each once; one with no label or no id, and MusicBrainz's "[no label]", none. Pure.
pub(crate) fn mb_labels_of(v: &Value) -> Vec<MbLabel> {
    let mut out: Vec<MbLabel> = Vec::new();
    for info in v["label-info"].as_array().into_iter().flatten() {
        let (Some(id), Some(name)) = (info["label"]["id"].as_str(), info["label"]["name"].as_str()) else { continue };
        let (mbid, name) = (id.trim().to_ascii_lowercase(), name.trim().to_string());
        if !is_mbid(&mbid) || name.is_empty() || name.eq_ignore_ascii_case("[no label]") {
            continue;
        }
        let catno = info["catalog-number"].as_str().map(str::trim).filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("[none]")).map(str::to_string);
        let label = MbLabel { name, mbid, catno };
        if !out.contains(&label) {
            out.push(label);
        }
    }
    out
}

// ---- An artist's and a label's lists (0100, S11)

/// A row of an artist's or a label's list at Discogs (S11): a master, or a release Discogs gives no master of (G5: a row of
/// its own, typed once read); its title and artist as credited (Discogs' "(2)" and the "*" of a name's variation taken off),
/// its year (none for Discogs' 0), its picture, and what a release's row says besides: its format and, on a label's list, its
/// catalogue number. A master's main release, whose list is the master's.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Listed {
    pub id: u64,
    pub master: bool,
    pub main_release: Option<u64>,
    pub title: String,
    pub artist: String,
    pub year: Option<i32>,
    pub thumb: Option<String>,
    pub format: Option<String>,
    pub catno: Option<String>,
}

/// Whether Discogs' format words say a record of the artist's own (A1.1, as MusicBrainz's list keeps albums and EPs of their own): an
/// album ("Album", "LP") or an EP, and no compilation ("Comp", "Smplr", "Compilation"), DJ mix ("Mixed"), mixtape or single. None:
/// no record of their own, or words that say no type ("12\""). Pure.
pub fn own_record(format: &str) -> bool {
    let words: Vec<String> = format.split(',').map(|w| w.trim().trim_matches('"').to_ascii_lowercase()).collect();
    let has = |w: &str| words.iter().any(|x| x == w);
    if ["comp", "smplr", "compilation", "mixed", "mixtape", "single"].iter().any(|w| has(w)) {
        return false;
    }
    has("album") || has("lp") || has("ep")
}

/// A master's main release's format words (A1.1.2: what types a master row), from Discogs' release answer: each format's name and
/// descriptions, comma-joined; none where Discogs has no such master or main release.
pub async fn master_format(dc: &Discogs, master: u64, by: cratarr_outside::app::outside::By) -> Result<Option<String>> {
    let Some(main) = self::master(dc, master, by.clone()).await?.and_then(|m| m.main_release) else { return Ok(None) };
    let Some(v) = release_raw(dc, main, by).await? else { return Ok(None) };
    let words: Vec<String> = v["formats"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|f| f["name"].as_str().map(str::to_string).into_iter().chain(f["descriptions"].as_array().into_iter().flatten().filter_map(|d| d.as_str().map(str::to_string))))
        .collect();
    Ok(Some(words.join(", ")))
}

/// One page of an artist's (`/artists/{id}/releases`) or a label's (`/labels/{id}/releases`) list, read: its rows, each once
/// (a label's lists a release once for each time it names the label), and of an artist's only those they made themselves,
/// role Main: their remixes, appearances and productions are other artists' records. Pure.
fn listed_of(v: &Value) -> Vec<Listed> {
    let mut out: Vec<Listed> = Vec::new();
    for r in v["releases"].as_array().into_iter().flatten() {
        if r["role"].as_str().is_some_and(|role| role != "Main") {
            continue;
        }
        let (Some(id), Some(title)) = (r["id"].as_u64(), r["title"].as_str()) else { continue };
        let master = r["type"].as_str() == Some("master");
        if out.iter().any(|l| l.id == id && l.master == master) {
            continue;
        }
        let text = |k: &str| r[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        out.push(Listed {
            id,
            master,
            main_release: r["main_release"].as_u64().filter(|_| master),
            title: title.trim().to_string(),
            artist: r["artist"].as_str().unwrap_or_default().trim().trim_end_matches('*').trim().to_string(),
            year: r["year"].as_i64().filter(|y| *y > 0).map(|y| y as i32),
            thumb: text("thumb"),
            format: text("format"),
            catno: text("catno"),
        });
    }
    out
}

/// How many pages a list has, as its page says (one where it does not).
fn pages_of(v: &Value) -> u32 {
    v["pagination"]["pages"].as_u64().map_or(1, |p| p.max(1) as u32)
}

/// How many pages of 100 an artist's list is read to: nearly every artist's is shorter, and the few with thousands of rows are
/// mostly others' records they appear on.
const ARTIST_PAGES: u32 = 10;

/// An artist's own records at Discogs (S11, role Main): every page of their list up to `ARTIST_PAGES`, oldest first, at
/// Discogs' pace. Empty where Discogs has no such artist or is switched off.
pub async fn artist_masters(dc: &Discogs, artist: u64, by: cratarr_outside::app::outside::By) -> Result<Vec<Listed>> {
    let mut out: Vec<Listed> = Vec::new();
    let mut page = 1;
    loop {
        let Some(v) = get(dc, &format!("/artists/{artist}/releases?sort=year&sort_order=asc&per_page=100&page={page}"), by.clone()).await? else { break };
        for l in listed_of(&v) {
            if !out.iter().any(|o| o.id == l.id && o.master == l.master) {
                out.push(l);
            }
        }
        if page >= pages_of(&v).min(ARTIST_PAGES) {
            break;
        }
        page += 1;
    }
    Ok(out)
}

/// A label as Discogs knows it (S11): its name, its profile in plain words, its page, its own links, and the label it belongs
/// to.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct LabelFacts {
    pub id: u64,
    pub name: String,
    pub profile: String,
    pub url: String,
    pub urls: Vec<String>,
    pub parent: Option<(u64, String)>,
}

/// A label's own answer (`/labels/{id}`), read. Pure.
fn label_of(v: &Value) -> Option<LabelFacts> {
    let id = v["id"].as_u64()?;
    Some(LabelFacts {
        id,
        name: clean_name(v["name"].as_str()?),
        profile: plain_text(v["profile"].as_str().unwrap_or_default()),
        url: v["uri"].as_str().map_or_else(|| format!("https://www.discogs.com/label/{id}"), str::to_string),
        urls: strings(&v["urls"]),
        parent: v["parent_label"]["id"].as_u64().zip(v["parent_label"]["name"].as_str().map(clean_name)),
    })
}

/// A label at Discogs (S11); none where Discogs has no such label or is switched off.
#[allow(dead_code)] // a label's page (C56)
pub async fn label(dc: &Discogs, id: u64, by: cratarr_outside::app::outside::By) -> Result<Option<LabelFacts>> {
    Ok(get(dc, &format!("/labels/{id}"), by).await?.as_ref().and_then(label_of))
}

/// One page of a label's list at Discogs (S11), newest first, as its page lists it (C56): a label's runs to thousands (OQ10), so
/// it is read a page of 100 at a time, the next when it is asked for, further back. Its rows and how many pages there are; none
/// where Discogs has no such label.
pub async fn label_releases(dc: &Discogs, id: u64, page: u32, by: cratarr_outside::app::outside::By) -> Result<Option<(Vec<Listed>, u32)>> {
    let Some(v) = get(dc, &format!("/labels/{id}/releases?sort=year&sort_order=desc&per_page=100&page={}", page.max(1)), by).await? else { return Ok(None) };
    Ok(Some((listed_of(&v), pages_of(&v))))
}

/// A label's Discogs id by MusicBrainz's link to it from its MusicBrainz id (C56: never a search by name); none where
/// MusicBrainz links none.
pub async fn label_linked(mbid: &str, by: cratarr_outside::app::outside::By) -> Result<Option<u64>> {
    Ok(id_in(&mb_links("label", mbid, by).await?, "label"))
}

// Below the production code: a source scan cut at the first test gate reads all of it.
#[cfg(test)]
mod listing_tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let text = match name {
            "artist" => include_str!("../../../../tests/fixtures/listings/discogs-artist-releases.json"),
            "label releases" => include_str!("../../../../tests/fixtures/listings/discogs-label-releases.json"),
            _ => include_str!("../../../../tests/fixtures/listings/discogs-label.json"),
        };
        serde_json::from_str(text).unwrap()
    }

    /// S11: an artist's list (a page of Discogs' own answer, trimmed): their masters and the release they have no master of,
    /// role Main alone; how many pages it has.
    #[test]
    fn an_artists_list_is_their_own_records() {
        let v = fixture("artist");
        let listed = listed_of(&v);
        let rows: Vec<(u64, bool, Option<u64>, &str, &str, Option<i32>)> = listed.iter().map(|l| (l.id, l.master, l.main_release, l.title.as_str(), l.artist.as_str(), l.year)).collect();
        assert_eq!(
            rows,
            [
                (406662, true, Some(15288), "Twoism", "Boards Of Canada", Some(1995)),
                (2059417, true, Some(690476), "A Few Old Tunes", "Boards Of Canada", Some(1996)),
                (14936, false, None, "Aquarius", "Boards Of Canada", Some(1998)),
            ],
            "no remix, appearance or production of theirs"
        );
        assert_eq!((listed[0].thumb.as_deref(), listed[2].format.as_deref()), (None, Some("7\", Ltd")));
        assert_eq!(pages_of(&v), 6);
    }

    /// S11: a label's list: each release once, its catalogue number and format, the "*" of a name's variation taken off, no
    /// year for Discogs' 0; and the label itself, its profile in plain words.
    #[test]
    fn a_labels_list_and_the_label() {
        let v = fixture("label releases");
        let listed = listed_of(&v);
        assert_eq!(listed.iter().map(|l| l.id).collect::<Vec<_>>(), [136, 137, 1384, 2801], "each once");
        assert_eq!(
            (listed[0].artist.as_str(), listed[0].catno.as_deref(), listed[0].format.as_deref(), listed[0].year, listed[0].master),
            ("Glass Harbour", Some("WAP 67"), Some("12\", EP, Mono, Ltd"), Some(1995), false)
        );
        assert!(listed[0].thumb.is_some() && listed[1].thumb.is_none());
        assert_eq!(listed[2].year, None, "Discogs' 0: no year");
        assert_eq!(pages_of(&v), 86);
        let label = label_of(&fixture("label")).unwrap();
        assert_eq!(
            label,
            LabelFacts {
                id: 23528,
                name: "Warp Records".into(),
                profile: "British electronic label. Since 1989.".into(),
                url: "https://www.discogs.com/label/23528-Warp-Records".into(),
                urls: vec!["http://warp.net".into(), "http://warppublishing.net".into(), "http://warprecords.bandcamp.com/music".into()],
                parent: Some((264514, "Warp Records Limited".into())),
            }
        );
        assert_eq!(pages_of(&serde_json::json!({})), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
            use cratarr_store::userdata::is_mbid;

    /// Y8: a 429 holds every caller, not only the one it answered: another caller's question waits its minute out; any other
    /// answer holds no one. Through `get_in`, the real path (TN-a2: the hold is Discogs' turn's, on tokio's clock).
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn every_discogs_429_holds_everyone() {
        use cratarr_outside::app::turn::Paused;
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let per_minute_was = PER_MINUTE.swap(0, Ordering::Relaxed);
        let creds = ("AbCdEf1234567890".to_string(), "Secret1234567890".to_string());
        let fake = DiscogsFake {
            key: format!("Discogs key={}, secret={}", creds.0, creds.1),
            script: std::sync::Mutex::new([Scripted(429, None, None, None), Scripted(200, Some(60), Some(59), None)].into()),
            asked: Default::default(),
            spent_until: Default::default(),
            violations: Default::default(),
        };
        let turn = Turn::new(cratarr_outside::app::turn::DISCOGS);
        let master = |n: u32| {
            let (turn, fake, creds) = (&turn, &fake, &creds);
            async move { get_in(turn, Some(creds), &format!("/masters/{n}"), |q| fake.answer(q), cratarr_outside::app::outside::By::for_tests()).await }
        };
        let first = master(1).await;
        let held = turn.held_at();
        let second = master(2).await;
        let after = turn.held_at();
        PER_MINUTE.store(per_minute_was, Ordering::Relaxed);
        let at = |n: u32| fake.at(&format!("/masters/{n}"));
        assert!(first.is_err_and(|e| e.is::<Paused>()), "the caller answered 429 told the pause");
        assert!(held.is_some_and(|h| h >= at(1)[0] + Duration::from_secs(59)), "a minute, for every caller");
        assert!(second.unwrap().is_some(), "another caller asked once its minute is out");
        assert!(at(2)[0] - at(1)[0] >= Duration::from_secs(60), "held by the first's 429");
        assert!(after.is_none_or(|h| h <= tokio::time::Instant::now()), "any other answer holds no one");
        assert!(fake.violations.lock().unwrap().is_empty(), "{:?}", fake.violations.lock().unwrap());
    }

    /// O6: Discogs' "too many" holds every caller, not only the one it answered; a release group kept as having no cover anywhere
    /// is not asked of the Cover Art Archive again while that is kept. (TN-a2: the hold is Discogs' turn's, on tokio's clock.)
    #[test]
    fn a_discogs_429_holds_everyone_and_a_kept_none_asks_nothing() {
        let _one = cratarr_store::app::switches::TEST_STATE.blocking_write();
        let turn = Turn::new(cratarr_outside::app::turn::DISCOGS);
        let _ = turn.heard_answer(reqwest::StatusCode::TOO_MANY_REQUESTS, &reqwest::header::HeaderMap::new());
        let held = turn.held_at();
        assert!(held.is_some_and(|h| h >= tokio::time::Instant::now() + Duration::from_secs(59)), "held a minute for every caller");
        let now = 1_800_000_000;
        assert!(none_kept(Some((now - 60, None)), now));
        assert!(!none_kept(Some((now - COVER_NONE_SECS - 1, None)), now), "an old none is asked again");
        assert!(!none_kept(Some((now, Some("https://coverartarchive.org/release-group/x/front-250".into()))), now) && !none_kept(None, now));
    }

    /// One answer of `DiscogsFake`'s script: its status, its `X-Discogs-Ratelimit` and `-Remaining`, its Retry-After.
    #[derive(Clone, Copy)]
    struct Scripted(u16, Option<u32>, Option<u32>, Option<&'static str>);

    /// Discogs as TN.4's fake answers it, standing in for its address: its script in order (then 200 at 25 a minute), each answer
    /// with its limit headers; every question kept with its instant on the paused clock. A question while its minute was spent
    /// (`Remaining` 0, its minute not over), one without the key's Authorization while a key is saved, or one while Discogs is switched
    /// off, is a violation.
    struct DiscogsFake {
        key: String,
        script: std::sync::Mutex<std::collections::VecDeque<Scripted>>,
        asked: std::sync::Mutex<Vec<(tokio::time::Instant, String)>>,
        spent_until: std::sync::Mutex<Option<tokio::time::Instant>>,
        violations: std::sync::Mutex<Vec<String>>,
    }

    impl DiscogsFake {
        fn answer(&self, q: Question) -> std::future::Ready<reqwest::Result<reqwest::Response>> {
            let now = tokio::time::Instant::now();
            let mut violations = self.violations.lock().unwrap();
            if q.authorization.as_deref() != Some(self.key.as_str()) {
                violations.push(format!("{} asked without the key: {:?}", q.path, q.authorization));
            }
            if self.spent_until.lock().unwrap().is_some_and(|until| now < until) {
                violations.push(format!("{} asked while its minute was spent", q.path));
            }
            if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::DISCOGS) {
                violations.push(format!("{} asked while Discogs is switched off", q.path));
            }
            self.asked.lock().unwrap().push((now, q.path.clone()));
            let Scripted(status, limit, remaining, said) = self.script.lock().unwrap().pop_front().unwrap_or(Scripted(200, Some(25), Some(20), None));
            if remaining == Some(0) {
                *self.spent_until.lock().unwrap() = Some(now + Duration::from_secs(60));
            }
            let mut r = axum::http::Response::builder().status(status);
            if let Some(n) = limit {
                r = r.header("x-discogs-ratelimit", n).header("x-discogs-ratelimit-used", n - remaining.unwrap_or(0));
            }
            if let Some(n) = remaining {
                r = r.header("x-discogs-ratelimit-remaining", n);
            }
            if let Some(s) = said {
                r = r.header("retry-after", s);
            }
            let body = if status == 200 { format!(r#"{{"id":{},"main_release":1}}"#, q.path.trim_start_matches("/masters/")) } else { String::new() };
            std::future::ready(Ok(reqwest::Response::from(r.body(body).unwrap())))
        }

        /// The instants `path` was asked at.
        fn at(&self, path: &str) -> Vec<tokio::time::Instant> {
            self.asked.lock().unwrap().iter().filter(|(_, p)| p == path).map(|(at, _)| *at).collect()
        }
    }

    /// RN2.4 (TP7, red first): Discogs out of reach (its connection refused, on this machine's closed port 1) is counted as
    /// unreachable at its one send point (`get_in`): the first two are told as they are, the third in a row holds its turn for its
    /// unreachability, and its caller is told the pause rather than an error of its own.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn discogs_out_of_reach_is_held_as_unreachable() {
        use cratarr_outside::app::turn::class;
        use cratarr_domain::failures::Failure;
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let per_minute_was = PER_MINUTE.swap(6_000, Ordering::Relaxed);
        let turn = Turn::new(cratarr_outside::app::turn::DISCOGS);
        turn.set_apart(Duration::ZERO);
        let http = reqwest::Client::new();
        let ask = || get_in(&turn, None, "/masters/1", |q: Question| http.get(format!("http://127.0.0.1:1{}", q.path)).send(), cratarr_outside::app::outside::By::for_tests());
        let (first, second, third) = (ask().await.unwrap_err(), ask().await.unwrap_err(), ask().await.unwrap_err());
        PER_MINUTE.store(per_minute_was, Ordering::Relaxed);
        assert!(matches!(class(&first), Failure::Away(_)) && matches!(class(&second), Failure::Away(_)), "{first:#} / {second:#}");
        assert!(matches!(class(&third), Failure::Paused { .. }), "the third holds: {third:#}");
        assert!(turn.out().is_some_and(|o| o.unreachable), "held for its unreachability");
    }

    /// TN.4: Discogs follows its limit headers, every caller in its one turn on tokio's clock. A key saved: questions go `gap(60)`
    /// apart while it says 60 a minute, `gap(25)` once it says 25; after an answer with one call left or none, no question for its
    /// minute, every caller held; a person's question answered by a bare 429 is told the pause at once, never asked again; the
    /// background's waits each hold out and is asked again in its turn (O6b, every service's rule): its 429s in a row held a minute,
    /// then 120 s, then 240 s for one saying 30 (O4), then answered. Each hold ends moved on by this server's jitter (PC4); the limit
    /// answers widen its gap until answers step it back (PC1). Never a question while its minute is spent, none without the key,
    /// none while switched off.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn discogs_follows_its_limit_headers() {
        use cratarr_outside::{app::turn::class, app::turn::Pinned};
        use cratarr_domain::failures::Failure;
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let t0 = Pinned::now();
        let t0 = t0.0;
        let per_minute_was = PER_MINUTE.swap(0, Ordering::Relaxed);
        let reading = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BACKGROUND, true);
        let creds = ("AbCdEf1234567890".to_string(), "Secret1234567890".to_string());
        // 60 a minute, one call fewer left each time down to none; then 25 a minute; then a bare 429 twice, and a 429 saying 30.
        let mut script: std::collections::VecDeque<Scripted> = (1..=60).map(|n| Scripted(200, Some(60), Some(60 - n), None)).collect();
        script.push_back(Scripted(200, Some(25), Some(24), None));
        script.extend([Scripted(429, None, None, None), Scripted(429, None, None, None), Scripted(429, None, None, Some("30")), Scripted(200, Some(25), Some(23), None)]);
        let fake = DiscogsFake {
            key: format!("Discogs key={}, secret={}", creds.0, creds.1),
            script: std::sync::Mutex::new(script),
            asked: Default::default(),
            spent_until: Default::default(),
            violations: Default::default(),
        };
        let turn = Turn::new(cratarr_outside::app::turn::DISCOGS);
        let master = |n: u32| {
            let (turn, fake, creds) = (&turn, &fake, &creds);
            async move { get_in(turn, Some(creds), &format!("/masters/{n}"), |q| fake.answer(q), cratarr_outside::app::outside::By::for_tests()).await }
        };
        // The same, asked as the background's own (O6b).
        let background = |n: u32| {
            let (turn, fake, creds) = (&turn, &fake, &creds);
            async move { get_in(turn, Some(creds), &format!("/masters/{n}"), |q| fake.answer(q), cratarr_outside::app::outside::By::background_for_tests()).await }
        };
        let start = tokio::time::Instant::now();
        // A hold of `secs` as this server's turn waits it out (PC4).
        let held_for = |secs: u64| Duration::from_secs(secs) + cratarr_outside::app::turn::late_for_tests(&cratarr_outside::app::turn::DISCOGS, Duration::from_secs(secs));

        // 61 masters in a row: the last two asked at once, every caller held by the spent minute.
        for n in 1..=59 {
            assert!(master(n).await.unwrap().is_some());
        }
        let (sixty, sixty_one) = tokio::join!(master(60), master(61));
        assert!(sixty.unwrap().is_some() && sixty_one.unwrap().is_some());
        let at = |n: u32| fake.at(&format!("/masters/{n}"));
        let first: Vec<tokio::time::Instant> = (1..=61).map(|n| at(n)[0]).collect();
        let gaps: Vec<Duration> = first.windows(2).map(|w| w[1] - w[0]).collect();
        assert_eq!(first[0], start, "the first at once");
        assert!(gaps[..58].iter().all(|g| *g == gap(60)), "gap(60) apart while it says 60: {:?}", &gaps[..58]);
        assert_eq!(gap(60), Duration::from_millis(1050));
        assert_eq!((gaps[58], gaps[59]), (held_for(60), held_for(60)), "one left, then none: its minute waited out, by every caller");

        // Then a person's question: a bare 429, told the pause at once, never asked again (O6b).
        let paused = master(62).await.unwrap_err();
        assert_eq!(at(62).len(), 1, "a person's question asked once");
        assert_eq!(at(62)[0] - first[60], gap(25), "gap(25) once it says 25");
        assert_eq!(gap(25), Duration::from_millis(2450));
        assert_eq!(class(&paused), Failure::Paused { until: t0 + 60 }, "a bare 429: the pause, a minute");
        assert_eq!(turn.paused_until(), Some(t0 + 60), "and it holds every caller");
        // The background's: held by it, then each 429 in a row waited out and asked again (O6b): 120 s, then 240 s for one saying
        // 30 (O4: never below what it said), then answered.
        assert!(background(63).await.unwrap().is_some(), "late, never failed");
        assert_eq!(at(63).len(), 3, "asked again after each hold");
        assert_eq!(at(63)[0] - at(62)[0], held_for(60), "another caller held by it");
        assert_eq!(at(63)[1] - at(63)[0], held_for(120), "the second in a row: doubled (TN.3)");
        assert_eq!(at(63)[2] - at(63)[1], held_for(240), "Retry-After: 30, third in a row: the run's doubled wait, never below what it said (O4)");
        assert!(master(64).await.unwrap().is_some());
        // O8: the refusals widen the background's pace alone; a person's question keeps apart.
        assert_eq!(at(64)[0] - at(63)[2], gap(25), "three limit answers, then one answer: a person's question at its gap (O8)");

        // Switched off: nothing asked.
        let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
        let off = master(65).await;
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
        PER_MINUTE.store(per_minute_was, Ordering::Relaxed);
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BACKGROUND, reading);
        assert!(off.unwrap().is_none() && at(65).is_empty(), "switched off, asked nothing");
        assert!(fake.violations.lock().unwrap().is_empty(), "{:?}", fake.violations.lock().unwrap());
    }

    #[test]
    fn discogs_ids_are_read_from_musicbrainz_links() {
        let urls = vec!["https://www.wikidata.org/wiki/Q1".to_string(), "https://www.discogs.com/master/12345-Ott-Skylon".to_string(), "https://www.discogs.com/artist/678".to_string()];
        assert_eq!(id_in(&urls, "master"), Some(12345));
        assert_eq!(id_in(&urls, "artist"), Some(678));
        assert_eq!(id_in(&urls, "release"), None);
    }

    #[test]
    fn the_pace_stays_under_the_limit_and_keys_are_letters_and_digits() {
        assert!(gap(60) > Duration::from_secs(1));
        assert!(gap(25) > Duration::from_millis(2400));
        assert!(valid("AbCdEf1234567890"));
        assert!(!valid("short") && !valid("with space 12345") && !valid("a=b&c=d12345"));
        assert!(is_mbid("d21c604f-13a0-3fc7-9965-1ed65fd919d0") && !is_mbid("../x"));
    }

    #[test]
    fn images_put_the_primary_first_and_skip_empty_ones() {
        let v = serde_json::json!({ "images": [
            { "type": "secondary", "uri": "https://i.discogs.com/b.jpg", "width": 500, "height": 500 },
            { "type": "primary", "uri": "https://i.discogs.com/a.jpg", "width": 600, "height": 600 },
            { "type": "primary", "uri": "" }
        ] });
        let mut i = images_of(&v);
        i.sort_by_key(|i| !i.primary);
        assert_eq!(i.iter().map(|i| i.url.as_str()).collect::<Vec<_>>(), ["https://i.discogs.com/a.jpg", "https://i.discogs.com/b.jpg"]);
        assert_eq!(i[0].width, Some(600));
    }

    /// A release as Discogs gives it: one track a length ("" for none), and its format descriptions.
    fn release(lengths: &[&str], descriptions: &[&str]) -> Value {
        let tracks: Vec<Value> = lengths
            .iter()
            .enumerate()
            .map(|(i, d)| serde_json::json!({ "position": (i + 1).to_string(), "type_": "track", "title": format!("Track {}", i + 1), "duration": d }))
            .collect();
        serde_json::json!({ "formats": [{ "name": "CD", "descriptions": descriptions }], "tracklist": tracks })
    }

    #[test]
    fn a_tracklist_counts_its_tracks_and_their_length_where_every_one_has_one() {
        let v = serde_json::json!({ "tracklist": [
            { "type_": "heading", "title": "Act 1" },
            { "type_": "index", "title": "Scene 1", "sub_tracks": [{ "type_": "track", "duration": "10:00" }, { "type_": "track", "duration": "5:00" }] },
            { "type_": "track", "duration": "1:02:03" }
        ] });
        assert_eq!(tracklist_size(&v), (3, Some(15 * 60 + 3723)));
        assert_eq!(tracklist_size(&release(&["4:00", ""], &[])), (2, None), "one without a length: none for all");
        assert_eq!(tracklist_size(&serde_json::json!({})), (0, None));
    }

    #[test]
    fn a_release_fits_the_album_by_length_where_known_else_by_tracks() {
        assert!(fits((14, None), 12, 3000) && fits((24, None), 20, 3000), "within two, or a fifth");
        assert!(!fits((16, None), 12, 3000));
        assert!(fits((13, Some(66 * 60)), 9, 60 * 60), "the length decides where Discogs gives it");
        assert!(!fits((12, Some(75 * 60)), 12, 60 * 60));
        assert!(!fits((0, None), 12, 3000), "an empty tracklist never");
        // Die Walküre, 220 minutes, typed an EP from a four-track release: not the album, with lengths or without.
        assert!(!fits(tracklist_size(&release(&["6:00"; 4], &["EP"])), 40, 220 * 60));
        assert!(!fits(tracklist_size(&release(&[""; 4], &["EP"])), 40, 220 * 60));
    }

    #[tokio::test]
    async fn a_master_whose_release_does_not_fit_is_passed_over_for_a_later_one_that_does() {
        // Since I Left You: the title track's single (four tracks, 22 minutes) found first, the album (18, an hour) after.
        let single = release(&["5:30"; 4], &["Single"]);
        let album = release(&["3:20"; 18], &["Album"]);
        let mains: std::collections::HashMap<u64, Value> = [(1, single), (2, album.clone())].into();
        let ask = |m: u64| {
            let r = mains.get(&m).cloned();
            async move { Ok::<_, anyhow::Error>(r) }
        };
        assert_eq!(fitting_release(vec![1, 2], 18, 3600, &ask).await.unwrap(), Some(album));
        assert_eq!(fitting_release(vec![1], 18, 3600, &ask).await.unwrap(), None, "none fits: no type, never the single's");
    }
}

// ---- What Discogs says of an album, an artist, a release group (0.9.8, the owner: "Missing genres also do not yet get
// Discogs info because there is a lot more there"; labels, catalogue numbers, credits, artist profiles).

/// An album's facts on Discogs: its master's genres, styles and year, and its main release's labels with their
/// catalogue numbers and its credits.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AlbumFacts {
    pub master: Option<u64>,
    pub release: Option<u64>,
    pub year: Option<u32>,
    pub genres: Vec<String>,
    pub styles: Vec<String>,
    pub labels: Vec<Label>,
    pub credits: Vec<Credit>,
    /// Its page on Discogs (the master's, else the release's).
    pub url: Option<String>,
    /// Its main release's list, as read: kept as Discogs' list of the record (`reference_tracks`), not with these facts; a guess's
    /// kept with its facts instead (`guess`), for today's pairing (CRED.21).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<Vec<cratarr_domain::facts::RefTrack>>,
    #[serde(skip)]
    pub tracks: Vec<cratarr_domain::facts::RefTrack>,
    /// Found by Discogs' search for its names, and today's pairing confirming it not: a guess (T-CRED-13), its facts counting nowhere.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guess: bool,
    /// The release's format words ("LP", "Album", "Compilation"), as `types_pass` read them: what its release type is by.
    #[serde(skip)]
    pub formats: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Label {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catno: Option<String>,
    /// Discogs' own id for it (C46: what a label's reference is). Facts kept before it was read have none until read again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    /// Whether Discogs marks its name as one another label shares ("Source (2)", A1.8.4): it never joins a label by its name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub namesake: bool,
}

/// Who did what on a release (`role`: "Producer", "Mastered By"…), on which tracks where not all ("A1 to A3").
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "DiscogsCredit"))]
pub struct Credit {
    /// The name as Discogs writes it, its namesake mark "(n)" kept (T-CRED-16).
    pub name: String,
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub tracks: Option<String>,
    /// Discogs' artist id (CRED.6: a credit keeps its person by id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub id: Option<u64>,
    /// The name as credited on this release (Discogs' `anv`): the source's words (T-CRED-17).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub credited_as: Option<String>,
}

/// An artist on Discogs: the profile, plain; other names; members of a group, and the groups of a member.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ArtistFacts {
    pub id: u64,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub real_name: Option<String>,
    pub profile: String,
    pub aliases: Vec<String>,
    pub variations: Vec<String>,
    pub members: Vec<Member>,
    pub groups: Vec<Member>,
    /// Its aliases as Discogs keeps them, other artist entries, each by its Discogs id (REL.1: performance names, never its names).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<Member>,
    pub urls: Vec<String>,
    pub url: String,
}

/// A member, a group or an alias of an artist on Discogs: its name with Discogs' "(n)" left off and whether it had one (REL.1), its
/// Discogs id, whether active.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "DiscogsMember"))]
pub struct Member {
    pub name: String,
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub id: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub namesake: bool,
}

impl ArtistFacts {
    /// Whether they were kept before their relations were kept on Discogs' ids (0.18.11): people named (a group, a member or an
    /// alias) and not one of them by its id. A read since gives each its id (`artist_of`), so a fresh read never counts so.
    pub fn named_without_ids(&self) -> bool {
        let mut people = self.groups.iter().chain(&self.members).chain(&self.also);
        let named = !self.aliases.is_empty() || !self.groups.is_empty() || !self.members.is_empty();
        named && people.all(|m| m.id.is_none())
    }

    /// What its answer says of its relations, for `relations::from_discogs` (REL.1).
    pub fn relations(&self) -> cratarr_domain::relations::DcArtist {
        let person = |m: &Member| cratarr_domain::relations::DcPerson { id: m.id, name: m.name.clone(), namesake: m.namesake, active: m.active };
        cratarr_domain::relations::DcArtist {
            name: self.name.clone(),
            aliases: self.also.iter().map(person).collect(),
            variations: self.variations.clone(),
            members: self.members.iter().map(person).collect(),
            groups: self.groups.iter().map(person).collect(),
        }
    }
}

/// A name as Discogs writes one, without its "(2)" for a second artist of the same name.
pub fn clean_name(name: &str) -> String {
    let n = name.trim();
    match n.rsplit_once(" (") {
        Some((base, rest)) if rest.strip_suffix(')').is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit())) => base.trim().to_string(),
        _ => n.to_string(),
    }
}

/// Discogs' text markup made plain: `[a=Name]` and `[l=Label]` as their names, `[url=…]text[/url]` as its text, styles
/// (`[b]`, `[i]`, `[u]`) and links by number alone (`[a123]`, `[r456]`) left out.
pub fn plain_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let tag = &after[..close];
        rest = &after[close + 1..];
        if let Some(name) = tag.strip_prefix("a=").or_else(|| tag.strip_prefix("l=")).or_else(|| tag.strip_prefix("g=")) {
            out.push_str(&clean_name(name));
        }
        // Anything else ([b], [/url], [url=…], [a123], [r456]…): nothing of its own; a link's text is what follows it.
    }
    out.push_str(rest);
    out.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// A Discogs release's tracks (its rows of type track; a heading or an index row none) with their place on its list (SCENARIOS-SD,
/// `cratarr_domain::discogs_sides::disc_places`): a side's disc two sides a disc by the format's quantity, counted along the disc.
/// The one placing for its list (`references::list_of_discogs`) and its credits (`positions_of`). With each its side, where its
/// position names one (the side headings).
pub(crate) fn list_places(v: &Value) -> Vec<(&Value, (u32, u32), Option<String>)> {
    use cratarr_domain::discogs_sides::{Row, disc_places, places};
    let all: Vec<&Value> = v["tracklist"].as_array().into_iter().flatten().collect();
    let rows: Vec<Row> =
        all.iter().map(|t| Row { position: t["position"].as_str().unwrap_or_default(), heading: !t["type_"].as_str().is_none_or(|k| k == "track") }).collect();
    // The format's quantity ("2× Vinyl"): Discogs writes it a string; its first format's.
    let quantity = v["formats"]
        .as_array()
        .and_then(|f| f.first())
        .and_then(|f| f["qty"].as_str().and_then(|q| q.trim().parse::<u32>().ok()).or_else(|| f["qty"].as_u64().and_then(|q| u32::try_from(q).ok())));
    let sides = places(&rows, quantity).into_iter().map(|p| p.and_then(|p| p.side));
    let at = disc_places(&rows, quantity);
    all.into_iter().zip(at).zip(sides).filter_map(|((t, p), side)| p.map(|p| (t, p, side))).collect()
}

/// Each track's position on a Discogs release ("A4") as its list places it (`list_places`), in the tracklist's order.
fn positions_of(v: &Value) -> Vec<(String, (u32, u32))> {
    list_places(v).into_iter().map(|(t, at, _)| (t["position"].as_str().unwrap_or_default().trim().to_string(), at)).collect()
}

/// A credit's tracks as Discogs writes them ("A4, B3", "A1 to A3", "A1-A3") placed on its list (`positions_of`); none where one of
/// them names no position of the list (placed by guess on none: T-CRED-6).
fn placed(tracks: &str, positions: &[(String, (u32, u32))]) -> Option<Vec<(u32, u32)>> {
    let at = |p: &str| positions.iter().position(|(x, _)| x.eq_ignore_ascii_case(p.trim()));
    let mut out = Vec::new();
    for part in tracks.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let range = part.split_once(" to ").or_else(|| part.split_once(" - ")).or_else(|| part.split_once('-').filter(|(a, b)| at(a).is_some() && at(b).is_some()));
        match range {
            Some((a, b)) => {
                let (i, j) = (at(a)?, at(b)?);
                out.extend(positions[i.min(j)..=i.max(j)].iter().map(|(_, p)| *p));
            }
            None => out.push(positions[at(part)?].1),
        }
    }
    (!out.is_empty()).then_some(out)
}

/// An artist credit of Discogs' (a release's or a track's `artists`, each with its `join`) as credit rows at `at` (CRED.24 (p11)):
/// each artist by Discogs' id, its name as Discogs writes it ("(n)" kept: T-CRED-16), its `anv` as credited-as.
fn dc_artist_rows(artists: &Value, at: &[(u32, u32)], into: &mut Vec<cratarr_store::catalogue::credits::CreditRow>) {
    let entries: Vec<(String, Option<cratarr_domain::credits::Listed>, String)> = artists
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let name = a["name"].as_str().filter(|n| !n.trim().is_empty())?.trim().to_string();
            let id = a["id"].as_u64().map(|id| cratarr_domain::credits::Listed { source: "discogs".into(), id: id.to_string() });
            Some((name, id, a["join"].as_str().unwrap_or_default().to_string()))
        })
        .collect();
    let anv = |name: &str| artists.as_array().into_iter().flatten().find(|a| a["name"].as_str().map(str::trim) == Some(name)).and_then(|a| a["anv"].as_str()).filter(|a| !a.is_empty()).map(str::to_string);
    for e in cratarr_domain::credits::source_list(&entries) {
        into.push(cratarr_store::catalogue::credits::CreditRow {
            track: at.to_vec(),
            credited_as: anv(&e.name),
            person: e.person.map(|p| p.id),
            name: e.name,
            word: match e.role {
                cratarr_domain::credits::ListRole::Main => "artist".into(),
                cratarr_domain::credits::ListRole::Featuring => "featuring".into(),
            },
            phrase: e.phrase,
            ..Default::default()
        });
    }
}

/// Every credit a Discogs release gives (CRED.6): its `artists` (the record's credit) and its extra artists on every track or on
/// the tracks they name, each track's `artists` and extra artists on that track; each person by Discogs' artist id, the name as
/// Discogs writes it with its namesake mark (T-CRED-16), the `anv` as the credited-as (T-CRED-17), the role string whole (the roles
/// table reads it), the tracks placed on Discogs' list where it names its positions, else kept as written.
pub fn release_credit_rows(v: &Value) -> Vec<cratarr_store::catalogue::credits::CreditRow> {
    use cratarr_store::catalogue::credits::CreditRow;
    let positions = positions_of(v);
    let mut out = Vec::new();
    dc_artist_rows(&v["artists"], &[], &mut out);
    let extra = |c: &Value, at: Vec<(u32, u32)>, said: Option<String>| -> Option<CreditRow> {
        let name = c["name"].as_str().filter(|n| !n.trim().is_empty())?.trim().to_string();
        let role = c["role"].as_str().unwrap_or_default().trim().to_string();
        (!role.is_empty()).then(|| CreditRow {
            track: at,
            tracks_said: said,
            person: c["id"].as_u64().map(|id| id.to_string()),
            credited_as: c["anv"].as_str().filter(|a| !a.is_empty()).map(str::to_string),
            name,
            word: role,
            ..Default::default()
        })
    };
    for c in v["extraartists"].as_array().into_iter().flatten() {
        let said = c["tracks"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
        // Positions the list doesn't name are kept as written, on no track (T-CRED-6): the row's track names none, its words stay.
        let at = said.as_deref().map(|t| placed(t, &positions).unwrap_or_else(|| vec![(0, 0)])).unwrap_or_default();
        out.extend(extra(c, at, said));
    }
    for t in v["tracklist"].as_array().into_iter().flatten().filter(|t| t["type_"].as_str().is_none_or(|k| k == "track")) {
        let position = t["position"].as_str().unwrap_or_default().trim().to_string();
        let at: Vec<(u32, u32)> = positions.iter().find(|(p, _)| *p == position).map(|(_, x)| vec![*x]).unwrap_or_else(|| vec![(0, 0)]);
        dc_artist_rows(&t["artists"], &at, &mut out);
        for c in t["extraartists"].as_array().into_iter().flatten() {
            out.extend(extra(c, at.clone(), Some(position.clone()).filter(|p| !p.is_empty())));
        }
    }
    out
}

fn credits_of(v: &Value) -> Vec<Credit> {
    // The person by Discogs' id and name as Discogs writes it, its "(n)" kept (T-CRED-16); the `anv` beside it (T-CRED-17).
    let one = |c: &Value, tracks: Option<String>| -> Option<Credit> {
        let name = c["name"].as_str().map(str::trim).filter(|n| !n.is_empty())?;
        let role = c["role"].as_str().unwrap_or_default().trim();
        (!role.is_empty()).then(|| Credit {
            name: name.to_string(),
            role: role.to_string(),
            tracks: tracks.filter(|t| !t.is_empty()),
            id: c["id"].as_u64(),
            credited_as: c["anv"].as_str().filter(|a| !a.is_empty()).map(str::to_string),
        })
    };
    let mut out: Vec<Credit> = v["extraartists"].as_array().into_iter().flatten().filter_map(|c| one(c, c["tracks"].as_str().map(str::to_string))).collect();
    for t in v["tracklist"].as_array().into_iter().flatten() {
        let at = t["position"].as_str().map(str::to_string);
        for c in t["extraartists"].as_array().into_iter().flatten() {
            if let Some(credit) = one(c, at.clone()) {
                out.push(credit);
            }
        }
    }
    out
}

/// `labels_of` for the tests of other modules.
#[cfg(any(test, feature = "test-utils"))]
pub fn labels_of_for_tests(v: &Value) -> Vec<Label> {
    labels_of(v)
}

/// A Discogs release's labels (F9, C46): each once, by its id there, its name without the namesake mark and the mark said. Pure.
pub(crate) fn labels_of(v: &Value) -> Vec<Label> {
    let mut out: Vec<Label> = Vec::new();
    for l in v["labels"].as_array().into_iter().flatten() {
        let Some(name) = l["name"].as_str() else { continue };
        let catno = l["catno"].as_str().map(str::trim).filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("none")).map(str::to_string);
        let label = Label { name: clean_name(name), catno, id: l["id"].as_u64(), namesake: clean_name(name) != name.trim() };
        if !out.contains(&label) {
            out.push(label);
        }
    }
    out
}

/// An album's facts: its master (MusicBrainz's link from its release group, else Discogs' search), and the master's
/// main release. None where Discogs has no master for it.
pub async fn album_facts(dc: &Discogs, release_group: Option<&str>, artist: &str, title: &str, by: cratarr_outside::app::outside::By) -> Result<Option<AlbumFacts>> {
    let Some(id) = master_of(dc, release_group, artist, title, by.clone()).await? else { return Ok(None) };
    let Some(v) = get(dc, &format!("/masters/{id}"), by.clone()).await? else { return Ok(None) };
    let mut facts = AlbumFacts {
        master: Some(id),
        release: v["main_release"].as_u64(),
        year: v["year"].as_u64().filter(|y| *y > 0).map(|y| y as u32),
        genres: strings(&v["genres"]),
        styles: strings(&v["styles"]),
        url: v["uri"].as_str().map(str::to_string),
        ..AlbumFacts::default()
    };
    if let Some(release) = facts.release
        && let Some(r) = get(dc, &format!("/releases/{release}"), by).await?
    {
        facts.labels = labels_of(&r);
        facts.credits = credits_of(&r);
        facts.tracks = super::references::list_of_discogs(&r);
        if facts.year.is_none() {
            facts.year = r["year"].as_u64().filter(|y| *y > 0).map(|y| y as u32);
        }
    }
    Ok(Some(facts))
}

/// An album's facts by the Discogs master or release it is read by (CRED.11; T-CRED-13: by MusicBrainz's link or a reference that
/// counts, never by a name): the master's genres, styles, year and page; the release's (`release`, else the master's main one)
/// labels, credits (as the page reads them, and as the credits store keeps them: CRED.6) and list. None where Discogs knows
/// neither.
pub async fn album_facts_by(dc: &Discogs, master: Option<u64>, release: Option<u64>, by: cratarr_outside::app::outside::By) -> Result<Option<(AlbumFacts, Vec<cratarr_store::catalogue::credits::CreditRow>)>> {
    let mut facts = AlbumFacts { release, ..AlbumFacts::default() };
    if let Some(id) = master {
        match get(dc, &format!("/masters/{id}"), by.clone()).await? {
            Some(v) => {
                facts.master = Some(id);
                facts.release = release.or(v["main_release"].as_u64());
                facts.year = v["year"].as_u64().filter(|y| *y > 0).map(|y| y as u32);
                facts.genres = strings(&v["genres"]);
                facts.styles = strings(&v["styles"]);
                facts.url = v["uri"].as_str().map(str::to_string);
            }
            None if release.is_none() => return Ok(None),
            None => {}
        }
    }
    let mut credits = Vec::new();
    match facts.release {
        Some(id) => {
            let Some(r) = get(dc, &format!("/releases/{id}"), by).await? else { return Ok(facts.master.map(|_| (facts, credits))) };
            facts.labels = labels_of(&r);
            facts.credits = credits_of(&r);
            facts.tracks = super::references::list_of_discogs(&r);
            facts.formats = r["formats"].as_array().into_iter().flatten().flat_map(|f| f["descriptions"].as_array().into_iter().flatten().filter_map(|d| d.as_str().map(str::to_string)).collect::<Vec<_>>()).collect();
            credits = release_credit_rows(&r);
            if facts.year.is_none() {
                facts.year = r["year"].as_u64().filter(|y| *y > 0).map(|y| y as u32);
            }
            if facts.master.is_none() {
                facts.genres = strings(&r["genres"]);
                facts.styles = strings(&r["styles"]);
                facts.url = r["uri"].as_str().map(str::to_string);
            }
        }
        None if facts.master.is_none() => return Ok(None),
        None => {}
    }
    Ok(Some((facts, credits)))
}

/// A release group's genres, styles and year (Discover's suggestions): its master's, by MusicBrainz's link alone.
pub async fn release_group_facts(dc: &Discogs, release_group: &str, by: cratarr_outside::app::outside::By) -> Result<Option<AlbumFacts>> {
    if !is_mbid(release_group) {
        return Ok(None);
    }
    let Some(id) = master_of(dc, Some(release_group), "", "", by.clone()).await? else { return Ok(None) };
    Ok(master(dc, id, by).await?.map(|m| AlbumFacts { master: Some(id), release: m.main_release, genres: m.genres, styles: m.styles, ..AlbumFacts::default() }))
}

/// The one rule for a Discogs id by a name (A1.8, X8), an artist's or a label's: the one result of Discogs' search (`results`)
/// whose name is the name (case and quotes folded as `loose` folds them), where no result of that name carries Discogs'
/// namesake mark "(n)": Discogs itself says such a name is shared, so it names none. Two results of the name, none. Pure.
pub fn name_match(results: &Value, name: &str) -> Option<u64> {
    let want = cratarr_rules::names::loose(name.trim());
    if want.is_empty() {
        return None;
    }
    let mut found = None;
    for r in results.as_array().into_iter().flatten() {
        let Some(title) = r["title"].as_str() else { continue };
        if cratarr_rules::names::loose(&clean_name(title)) != want {
            continue;
        }
        if clean_name(title) != title.trim() {
            return None;
        }
        match (found, r["id"].as_u64()) {
            (None, Some(id)) => found = Some(id),
            (Some(was), Some(id)) if was != id => return None,
            _ => {}
        }
    }
    found
}

/// An artist's Discogs id and how it was found (A1.8.3): MusicBrainz's link among their MusicBrainz links (`links`), kept `link`;
/// else Discogs' search for their name (`search`, its answer), by the one rule (`name_match`), kept `search`. Pure.
pub fn artist_id_of(links: &[String], search: Option<&Value>, name: &str) -> Option<(u64, super::discover::FoundBy)> {
    if let Some(id) = id_in(links, "artist") {
        return Some((id, super::discover::FoundBy::Link));
    }
    name_match(&search?["results"], name).map(|id| (id, super::discover::FoundBy::Search))
}

/// Discogs' search answer for an artist's name, where a key is saved (Discogs' search needs it); none without.
async fn artist_search(dc: &Discogs, name: &str, by: cratarr_outside::app::outside::By) -> Result<Option<Value>> {
    if name.trim().is_empty() || dc.saved().await.is_none() {
        return Ok(None);
    }
    let mut q = reqwest::Url::parse("https://x/database/search")?;
    q.query_pairs_mut().append_pair("type", "artist").append_pair("q", name).append_pair("per_page", "5");
    get(dc, &format!("/database/search?{}", q.query().unwrap_or_default()), by).await
}

/// An artist's Discogs id as `artist_found` found it: the id and how (`artist_id_of`), none where no way names one; and whether
/// MusicBrainz's links of them could not be had this time (F47: busy, failed), so the link is to be asked again later.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ArtistFound {
    pub id: Option<(u64, super::discover::FoundBy)>,
    pub link_unread: bool,
}

/// An artist's Discogs id and how it was found (`artist_id_of`): by MusicBrainz's link from their id, else Discogs' search by their
/// name, asked only where MusicBrainz links none. A busy MusicBrainz never stops it (F47): its search by the name stands in, and the
/// link is to be asked again later (`link_unread`).
pub async fn artist_found(dc: &Discogs, mbid: Option<&str>, name: &str, by: cratarr_outside::app::outside::By) -> Result<ArtistFound> {
    let by = &by;
    artist_found_with(mbid, name, |m| async move { mb_links("artist", &m, by.clone()).await }, |n| async move { artist_search(dc, &n, by.clone()).await }).await
}

/// What an artist's list asks of Discogs (G4's seam): an artist's id and how it was found (`artist_found`), and their list
/// (`artist_masters`). `Discogs` asks Discogs; a test's fake answers in its place.
pub trait ArtistAsk: Send + Sync {
    fn artist_found<'a>(&'a self, mbid: Option<&'a str>, name: &'a str, by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, ArtistFound>;
    fn artist_masters<'a>(&'a self, artist: u64, by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Vec<Listed>>;
}

impl ArtistAsk for Discogs {
    fn artist_found<'a>(&'a self, mbid: Option<&'a str>, name: &'a str, by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, ArtistFound> {
        Box::pin(artist_found(self, mbid, name, by))
    }

    fn artist_masters<'a>(&'a self, artist: u64, by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Vec<Listed>> {
        Box::pin(artist_masters(self, artist, by))
    }
}

/// `artist_found` with its two questions: MusicBrainz's links of an id (`links`), Discogs' search for a name (`search`). MusicBrainz
/// switched off is not asked. Its question failing (busy, a 503) is no answer of Discogs': the search by the name stands in, by the
/// one rule (A1.8 strict), and `link_unread` says to ask for the link again later (F47).
async fn artist_found_with<L, LF, S, SF>(mbid: Option<&str>, name: &str, links: L, search: S) -> Result<ArtistFound>
where
    L: FnOnce(String) -> LF,
    LF: std::future::Future<Output = Result<Vec<String>>>,
    S: FnOnce(String) -> SF,
    SF: std::future::Future<Output = Result<Option<Value>>>,
{
    let (links, link_unread) = match mbid.filter(|_| cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ)) {
        Some(m) => match links(m.to_string()).await {
            Ok(links) => (links, false),
            Err(e) => {
                tracing::info!(target: "discover", "an artist's MusicBrainz links not read, Discogs searched by their name: {e:#}");
                (Vec::new(), true)
            }
        },
        None => (Vec::new(), false),
    };
    if let Some(found) = artist_id_of(&links, None, name) {
        return Ok(ArtistFound { id: Some(found), link_unread });
    }
    Ok(ArtistFound { id: artist_id_of(&links, search(name.to_string()).await?.as_ref(), name), link_unread })
}

/// Discogs' genres and styles of a release or master MusicBrainz links (0.10, `app::works`: `release:<id>`,
/// `master:<id>`); empty where Discogs has none. Never a search: the link is MusicBrainz's.
pub async fn linked_genres(dc: &Discogs, link: &str, by: cratarr_outside::app::outside::By) -> Result<Vec<String>> {
    let path = match link.split_once(':') {
        Some(("release", id)) if id.chars().all(|c| c.is_ascii_digit()) => format!("/releases/{id}"),
        Some(("master", id)) if id.chars().all(|c| c.is_ascii_digit()) => format!("/masters/{id}"),
        _ => return Ok(Vec::new()),
    };
    let Some(v) = get(dc, &path, by).await? else { return Ok(Vec::new()) };
    Ok(strings(&v["genres"]).into_iter().chain(strings(&v["styles"])).collect())
}

tokio::task_local! {
    /// The Discogs artists one job has asked for, by id, and their answers (REL.8: one artist's due read asks Discogs once, for its
    /// picture, its facts and its relations together).
    static ONE_READ: std::cell::RefCell<std::collections::HashMap<u64, Option<Value>>>;
}

/// `f` run as one read: each Discogs artist it asks for is asked once (`artist_answer`).
pub async fn one_read<F: std::future::Future>(f: F) -> F::Output {
    ONE_READ.scope(std::cell::RefCell::new(std::collections::HashMap::new()), f).await
}

/// A Discogs artist's answer by its id: none where Discogs has no such artist or is switched off. Within `one_read`, asked once.
pub async fn artist_answer(dc: &Discogs, id: u64, by: cratarr_outside::app::outside::By) -> Result<Option<Value>> {
    if let Ok(Some(kept)) = ONE_READ.try_with(|m| m.borrow().get(&id).cloned()) {
        return Ok(kept);
    }
    let v = get(dc, &format!("/artists/{id}"), by).await?;
    let _ = ONE_READ.try_with(|m| m.borrow_mut().insert(id, v.clone()));
    Ok(v)
}

/// An artist's facts read by its Discogs id (REL.8 (b), REL.9 (b): the artist's open's job): none where Discogs has no such artist.
pub async fn artist_by_id(dc: &Discogs, id: u64, by: cratarr_outside::app::outside::By) -> Result<Option<ArtistFacts>> {
    Ok(artist_answer(dc, id, by).await?.map(|v| artist_of(id, &v)))
}

/// Whether the server's Discogs key is saved (REL.8: Discogs is read with it alone). Blocking.
pub fn keyed(ud: &UserData) -> bool {
    credentials(ud).ok().flatten().is_some()
}

/// A Discogs artist's real name and aliases, by the id MusicBrainz links (0.10, `app::works`); none where Discogs has no
/// such artist.
pub async fn artist_names(dc: &Discogs, id: u64, by: cratarr_outside::app::outside::By) -> Result<Option<(Option<String>, Vec<String>)>> {
    let Some(v) = get(dc, &format!("/artists/{id}"), by).await? else { return Ok(None) };
    let a = artist_of(id, &v);
    Ok(Some((a.real_name, a.aliases)))
}

fn artist_of(id: u64, v: &Value) -> ArtistFacts {
    let people = |k: &str| -> Vec<Member> {
        v[k].as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let (name, namesake) = cratarr_domain::relations::discogs_name(m["name"].as_str()?);
                Some(Member { name, active: m["active"].as_bool().unwrap_or(true), id: m["id"].as_u64(), namesake })
            })
            .collect()
    };
    ArtistFacts {
        id,
        name: clean_name(v["name"].as_str().unwrap_or_default()),
        real_name: v["realname"].as_str().map(plain_text).filter(|r| !r.is_empty()),
        profile: plain_text(v["profile"].as_str().unwrap_or_default()),
        aliases: v["aliases"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().map(clean_name)).collect(),
        variations: strings(&v["namevariations"]),
        members: people("members"),
        groups: people("groups"),
        also: people("aliases"),
        urls: strings(&v["urls"]),
        url: v["uri"].as_str().map_or_else(|| format!("https://www.discogs.com/artist/{id}"), str::to_string),
    }
}

#[cfg(test)]
#[path = "discogs_sides_tests.rs"]
mod sides_tests;

#[cfg(test)]
mod facts_tests {
    use super::*;

    /// A1.8.1, A1.8.2 (OQ-A1.8 (a), strict): Discogs' search answers "Coma (2)" (11) before "Coma" (12). Today's match takes the first
    /// whose name with its "(n)" cleaned is the name: 11, a namesake's, whose whole list would then be the library artist's. The one
    /// rule: where any result of the name carries Discogs' namesake mark, none; one unmarked result of the name, that one (case and
    /// quotes folded); another name, none.
    #[test]
    fn a_discogs_namesake_is_never_matched_by_name() {
        let results = |rows: &[(&str, u64)]| serde_json::Value::Array(rows.iter().map(|(t, id)| serde_json::json!({ "title": t, "id": id })).collect());
        assert_eq!(name_match(&results(&[("Coma (2)", 11), ("Coma", 12)]), "Coma"), None, "a namesake answered first: never its id");
        assert_eq!(name_match(&results(&[("Coma", 12)]), "Coma"), Some(12));
        assert_eq!(name_match(&results(&[("Coma", 12), ("Coma (2)", 11)]), "Coma"), None, "Discogs says the name is shared");
        assert_eq!(name_match(&results(&[("Coma (2)", 11)]), "Coma"), None);
        assert_eq!(name_match(&results(&[("COMA", 12)]), "Coma"), Some(12), "case folded as loose folds it");
        assert_eq!(name_match(&results(&[("Coma\u{2019}s", 13)]), "Coma's"), Some(13), "quotes folded");
        assert_eq!(name_match(&results(&[("Coma Band", 14)]), "Coma"), None, "another name");
        assert_eq!(name_match(&results(&[("Coma", 12), ("Coma", 15)]), "Coma"), None, "two of the name: none");
        // How it was found (A1.8.3's half here): MusicBrainz's link first, else the search by the one rule.
        let linked = ["https://www.discogs.com/artist/700001-Coma".to_string()];
        assert_eq!(artist_id_of(&linked, Some(&serde_json::json!({ "results": [{ "title": "Coma", "id": 12 }] })), "Coma"), Some((700001, super::super::discover::FoundBy::Link)));
        assert_eq!(artist_id_of(&[], Some(&serde_json::json!({ "results": [{ "title": "Coma", "id": 12 }] })), "Coma"), Some((12, super::super::discover::FoundBy::Search)));
        assert_eq!(artist_id_of(&[], Some(&serde_json::json!({ "results": [{ "title": "Coma (2)", "id": 11 }, { "title": "Coma", "id": 12 }] })), "Coma"), None);
        assert_eq!(artist_id_of(&[], None, "Coma"), None, "no search, no link: none");
    }

    /// F47 (the owner, 2026-11-19): an artist holding a MusicBrainz id, MusicBrainz busy (a 503) for their links. Discogs is never
    /// stopped by it: its own search by the name stands in, by the one rule (A1.8 strict: a namesake-marked answer stays none), and the
    /// link is to be asked again later (`link_unread`). MusicBrainz answering with a link: that one, `link`, and no search asked.
    #[tokio::test]
    async fn a_busy_musicbrainz_never_stops_discogs_finding_an_artist() {
        let _state = crate::app::references::TestState::set().await;
        let m = "00000000-0000-4000-8000-000000000f47";
        let busy = |_: String| std::future::ready(Err::<Vec<String>, _>(anyhow::anyhow!("MusicBrainz answered 503")));
        let answer = |v: serde_json::Value| move |_: String| std::future::ready(Ok::<_, anyhow::Error>(Some(v)));
        let one = serde_json::json!({ "results": [{ "title": "Kite Theory", "id": 12 }] });
        let found = artist_found_with(Some(m), "Kite Theory", busy, answer(one.clone())).await.expect("never stopped by MusicBrainz");
        assert_eq!(found, ArtistFound { id: Some((12, super::super::discover::FoundBy::Search)), link_unread: true });
        let marked = serde_json::json!({ "results": [{ "title": "Kite Theory (2)", "id": 11 }, { "title": "Kite Theory", "id": 12 }] });
        let found = artist_found_with(Some(m), "Kite Theory", busy, answer(marked)).await.expect("never stopped by MusicBrainz");
        assert_eq!(found, ArtistFound { id: None, link_unread: true }, "A1.8 strict, as ever");
        let searched = std::sync::atomic::AtomicUsize::new(0);
        let linked = |_: String| std::future::ready(Ok::<_, anyhow::Error>(vec!["https://www.discogs.com/artist/700001-Kite-Theory".to_string()]));
        let counted = |_: String| {
            searched.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::future::ready(Ok::<_, anyhow::Error>(Some(one.clone())))
        };
        assert_eq!(artist_found_with(Some(m), "Kite Theory", linked, counted).await.unwrap(), ArtistFound { id: Some((700001, super::super::discover::FoundBy::Link)), link_unread: false });
        assert_eq!(searched.load(std::sync::atomic::Ordering::SeqCst), 0, "no search where MusicBrainz links one");
    }

    #[test]
    fn discogs_markup_and_names_are_made_plain() {
        assert_eq!(clean_name("Jon Hopkins (2)"), "Jon Hopkins");
        assert_eq!(clean_name("The Orb (UK)"), "The Orb (UK)");
        assert_eq!(
            plain_text("[b]Swedish[/b] producer, one half of [a=Studio (3)] with [a123456]. Released on [l=Kompakt]. See [url=https://x.y]his site[/url]."),
            "Swedish producer, one half of Studio with . Released on Kompakt. See his site."
        );
    }

    /// C46: a label is kept with Discogs' id for it, what its reference will be; facts kept before have none, and read as before.
    #[test]
    fn labels_of_keeps_the_id() {
        let v = serde_json::json!({ "labels": [{ "name": "Low Tide Records", "catno": "LTR-012", "id": 23528 }, { "name": "Bleep (2)", "catno": "none", "id": 9 }] });
        assert_eq!(labels_of(&v), [Label { name: "Low Tide Records".into(), catno: Some("LTR-012".into()), id: Some(23528), namesake: false }, Label { name: "Bleep".into(), catno: None, id: Some(9), namesake: true }]);
        let kept: Label = serde_json::from_str(r#"{"name":"Low Tide Records","catno":"LTR-012"}"#).unwrap();
        assert_eq!(kept.id, None);
        assert_eq!(id_in(&["https://www.discogs.com/label/23528-Low-Tide-Records".to_string()], "label"), Some(23528), "a label's page names its id");
    }

    /// F9.1 (e): a MusicBrainz release names its labels with their MBIDs (`+labels` on the question its release group is asked by):
    /// each with its catalogue number ("[none]" none), each once, as MusicBrainz writes its ids; one with no label or no id, and
    /// MusicBrainz's "[no label]", none.
    #[test]
    fn a_musicbrainz_release_names_its_labels_by_their_mbids() {
        let (anthem, nonesuch) = ("00000000-0000-4000-8000-000000000901", "00000000-0000-4000-8000-000000000902");
        let v = serde_json::json!({ "release-group": { "id": "00000000-0000-4000-8000-000000000900" }, "label-info": [
            { "catalog-number": "IARC0041", "label": { "id": anthem.to_uppercase(), "name": "International Anthem Recording Company" } },
            { "catalog-number": "[none]", "label": { "id": nonesuch, "name": "Nonesuch" } },
            { "catalog-number": "X-1", "label": null },
            { "catalog-number": "IARC0041", "label": { "id": anthem, "name": "International Anthem Recording Company" } },
            { "catalog-number": null, "label": { "id": "157afde4-4bf5-4039-8ad2-5a15acc85176", "name": "[no label]" } },
            { "catalog-number": "Y-1", "label": { "name": "No Id" } }
        ] });
        assert_eq!(
            mb_labels_of(&v),
            [
                MbLabel { name: "International Anthem Recording Company".into(), mbid: anthem.into(), catno: Some("IARC0041".into()) },
                MbLabel { name: "Nonesuch".into(), mbid: nonesuch.into(), catno: None },
            ]
        );
        assert!(mb_labels_of(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn a_release_gives_its_labels_and_credits() {
        let v = serde_json::json!({
            "labels": [{ "name": "Studio Barnhus", "catno": "BARN 042" }, { "name": "Studio Barnhus", "catno": "BARN 042" }, { "name": "Self Released", "catno": "none" }],
            "extraartists": [{ "id": 1001, "name": "Axel Boman", "anv": "", "role": "Producer", "tracks": "" }, { "id": 1002, "name": "Mandy Parnell (2)", "role": "Mastered By" }],
            "tracklist": [{ "position": "A2", "extraartists": [{ "id": 1003, "name": "Kornél Kovács", "anv": "Kornél", "role": "Vocals" }] }]
        });
        assert_eq!(labels_of(&v), [Label { name: "Studio Barnhus".into(), catno: Some("BARN 042".into()), id: None, namesake: false }, Label { name: "Self Released".into(), catno: None, id: None, namesake: false }]);
        // Its credits half, rewritten for CRED.6 (a pin changed by design): the person's Discogs id kept, its "(n)" kept (T-CRED-16),
        // the `anv` the credited-as name beside the name (T-CRED-17).
        let c = credits_of(&v);
        assert_eq!(c[0], Credit { name: "Axel Boman".into(), role: "Producer".into(), tracks: None, id: Some(1001), credited_as: None });
        assert_eq!(c[1].name, "Mandy Parnell (2)");
        assert_eq!(c[2], Credit { name: "Kornél Kovács".into(), role: "Vocals".into(), tracks: Some("A2".into()), id: Some(1003), credited_as: Some("Kornél".into()) });
    }

    /// CRED.6, the parse: Tide Lines' main release `dc:R431`. Each extra artist kept by Discogs' artist id with its role string whole
    /// (the roles table splits "Producer, Mixed By" and reads the brackets), its namesake mark kept ("Mandy Parnell (2)": T-CRED-16),
    /// its `anv` the credited-as (T-CRED-17); its tracks ("A1 to A3", "B2") placed on Discogs' list (a side's disc, counted along it: SD.2, SD.3), a release-level
    /// one on every track; each track's `artists` its artist credit by id with the `join` as its phrase (CRED.24 (p11)). Never a
    /// Discogs id or its "(n)" mark dropped. Red first: `credits_of` keeps name (anv first), role and tracks, drops the id and the
    /// "(n)"; the tracklist's `artists` aren't read (rec/discogs.rs:1219-1235).
    #[test]
    fn discogs_credits_keep_every_role_by_id() {
        let v = serde_json::json!({
            "artists": [{ "id": 431, "name": "Rowan Fell", "anv": "", "join": "" }],
            "extraartists": [
                { "id": 9001, "name": "Sanne Vos", "anv": "", "role": "Producer, Mixed By", "tracks": "" },
                { "id": 9002, "name": "Jonah Pike", "anv": "J. Pike", "role": "Double Bass, Vocals", "tracks": "A1 to A3" },
                { "id": 9003, "name": "Mandy Parnell (2)", "anv": "", "role": "Engineer [Mastering]", "tracks": "" },
                { "id": 9004, "name": "Mira Holt", "anv": "", "role": "Instruments [Synthesizer, Drum Machine]", "tracks": "B2" }
            ],
            "tracklist": [
                { "position": "A1", "type_": "track", "title": "One", "duration": "3:20" },
                { "position": "A2", "type_": "track", "title": "Two", "duration": "3:20" },
                { "position": "A3", "type_": "track", "title": "Three", "duration": "3:20" },
                { "position": "B1", "type_": "track", "title": "Four", "duration": "3:20",
                  "artists": [{ "id": 431, "name": "Rowan Fell", "anv": "", "join": "&" }, { "id": 9005, "name": "Oda Brenn", "anv": "", "join": "" }] },
                { "position": "B2", "type_": "track", "title": "Five", "duration": "3:20",
                  "extraartists": [{ "id": 9006, "name": "Lou Kerjean", "anv": "", "role": "Artwork" }] }
            ]
        });
        let rows = release_credit_rows(&v);
        let row = |person: &str, word: &str| rows.iter().find(|r| r.person.as_deref() == Some(person) && r.word == word).unwrap_or_else(|| panic!("{person} {word}: {rows:?}"));
        assert!(row("9001", "Producer, Mixed By").track.is_empty(), "release-level: every track");
        let pike = row("9002", "Double Bass, Vocals");
        assert_eq!((pike.track.clone(), pike.tracks_said.as_deref(), pike.credited_as.as_deref()), (vec![(1, 1), (1, 2), (1, 3)], Some("A1 to A3"), Some("J. Pike")));
        assert_eq!(row("9003", "Engineer [Mastering]").name, "Mandy Parnell (2)", "the namesake mark kept");
        // Changed by SCENARIOS-SD (SD.2, SD.3): one LP's two sides are one disc, counted along it, so B2 is its fifth track.
        assert_eq!(row("9004", "Instruments [Synthesizer, Drum Machine]").track, [(1, 5)], "B2: the second side's second track, the disc's fifth");
        assert_eq!(row("9006", "Artwork").track, [(1, 5)], "a track's own extra artist on that track");
        let b1: Vec<(&str, Option<&str>, Option<&str>)> = rows.iter().filter(|r| r.track == [(1, 4)]).map(|r| (r.word.as_str(), r.person.as_deref(), r.phrase.as_deref())).collect();
        assert_eq!(b1, [("artist", Some("431"), Some("&")), ("artist", Some("9005"), None)], "B1's artists, by id, with the join as the phrase");
        assert!(row("431", "artist").track.is_empty(), "the release's artists, on every track");
    }

    #[test]
    fn an_artist_gives_profile_names_and_members() {
        let v = serde_json::json!({
            "name": "Studio (3)", "realname": "", "profile": "Swedish duo of [a=Dan Lissvik] and Rasmus Hägg.",
            "aliases": [{ "name": "Studio Barnhus (2)" }], "namevariations": ["Studio Sweden"],
            "members": [{ "name": "Dan Lissvik", "active": true }, { "name": "Rasmus Hägg", "active": false }],
            "urls": ["https://studio.example"], "uri": "https://www.discogs.com/artist/1-Studio"
        });
        let a = artist_of(1, &v);
        assert_eq!((a.name.as_str(), a.real_name.as_deref(), a.profile.as_str()), ("Studio", None, "Swedish duo of Dan Lissvik and Rasmus Hägg."));
        assert_eq!(a.aliases, ["Studio Barnhus"]);
        assert_eq!(a.members[1], Member { name: "Rasmus Hägg".into(), active: false, ..Member::default() });
    }

    /// Y7: a Discogs pass looks at the pause before each album: paused meanwhile, it stops at its next one, what it found kept.
    /// Unpaused, it goes through.
    #[test]
    fn a_discogs_pass_stops_at_its_next_album_when_paused() {
        use cratarr_store::{app::switches::BACKGROUND, app::switches::set_for_tests, app::switches::TEST_STATE};
        let _one = TEST_STATE.blocking_write();
        let was = set_for_tests(BACKGROUND, true);
        let mut asked = Vec::new();
        for n in until_paused(vec![1, 2, 3], "test") {
            asked.push(n);
            if n == 1 {
                set_for_tests(BACKGROUND, false);
            }
        }
        set_for_tests(BACKGROUND, true);
        let all = until_paused(vec![1, 2, 3], "test").collect::<Vec<_>>();
        set_for_tests(BACKGROUND, was);
        assert_eq!(asked, [1]);
        assert_eq!(all, [1, 2, 3]);
    }

    /// RL2: Discogs' typing pass a job on the runner, waiting in Discogs' one turn (its TN turn, the runner's resource for its calls).
    /// Discogs answers 429 with Retry-After 60 at t0: the turn holds the pass and a page's read to t0+60, its row in `source_pauses`;
    /// the job says "Paused until …", its step kept, no try counted, not failed; the page is told until when within its patience;
    /// the pass's next question goes at t0+60, from the turn alone, and the job runs again. Never two limits for one answer, the job
    /// failed for a pause, nor Discogs asked by the job outside its turn (the scan: `every_work_limit_is_the_runners_or_named`).
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn discogs_turn_is_the_runners_resource() {
        use cratarr_outside::{app::turn::DISCOGS, app::turn::Paused, app::turn::Turn};
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let t0 = 1_800_000_000;
        let _pinned = cratarr_outside::app::turn::Pinned(t0);
        cratarr_store::app::moment::PINNED.store(t0, std::sync::atomic::Ordering::Relaxed);
        let journal = std::sync::Arc::new(cratarr_store::journal::Journal::open(None).unwrap());
        let turn = Turn::new(DISCOGS);
        turn.keep(journal.clone());
        let r: &'static cratarr_runner::Runner = Box::leak(Box::new(cratarr_runner::Runner::new()));
        let job = r.begin_keyed(super::TYPING, super::TYPING, None).unwrap();
        job.step("Typing records", 30, Some(300));
        let said = turn.heard_answer(reqwest::StatusCode::TOO_MANY_REQUESTS, &cratarr_outside::app::turn::fakes::headers(&[("retry-after", "60".into())]));
        assert_eq!(said, Err(Paused { source: "discogs", until: t0 + 60 }));
        super::on_turn(&job, &turn);
        let row = r.rows()[0].clone();
        assert_eq!((row.state, row.done, row.waits.as_ref().and_then(|w| w.until)), (cratarr_runner::State::Waiting, Some(30), Some(t0 + 60)), "waits, its step kept");
        assert_eq!(row.words(&|_| "14:05".to_string()), "Typing records · 30 of 300 · Paused for Discogs until 14:05", "its service named (RN2.4)");
        assert_eq!(journal.pause("discogs").unwrap().map(|p| p.until), Some(t0 + 60), "its row in source_pauses");
        assert_eq!(turn.take_within(false, std::time::Duration::from_secs(10)).await, Err(Paused { source: "discogs", until: t0 + 60 }), "a page told until when");
        let start = tokio::time::Instant::now();
        turn.take(true).await;
        assert!(start.elapsed() >= std::time::Duration::from_secs(60), "the pass's next question from the turn alone, at its time");
        cratarr_store::app::moment::PINNED.store(t0 + 60, std::sync::atomic::Ordering::Relaxed);
        super::on_turn(&job, &turn);
        let row = r.rows()[0].clone();
        assert_eq!((row.state, row.done, row.waits.clone()), (cratarr_runner::State::Running, Some(30), None), "runs again: no try counted, never failed");
        drop(job);
    }

    /// AC4: the sources' background reading with their holds: Discogs' typing paused until 14:05 says only until when (RL2's), Bandcamp
    /// held for its bot check reads "Bandcamp · Paused until …" (the page's one `when()`), and background reading switched off reads
    /// "Background reading is paused" with no deadline (TN.12). Never a pause shown as a failure, nor a switch shown with a deadline.
    #[tokio::test]
    async fn activity_shows_the_sources_reading_and_their_holds() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let when = |_: i64| "21 Nov".to_string();
        let now = cratarr_store::app::moment::now_secs();
        let shared = cratarr_outside::app::outside::Outside::for_tests();
        let was = cratarr_outside::bandcamp::hold_for_tests(&shared, now + 3_600);
        let held = super::sources_held(&shared);
        cratarr_outside::bandcamp::hold_for_tests(&shared, was);
        assert_eq!(held.iter().map(|r| (r.state, r.words(&when))).collect::<Vec<_>>(), [(cratarr_runner::State::Waiting, "Bandcamp · Paused until 21 Nov".to_string())]);
        let r: &'static cratarr_runner::Runner = Box::leak(Box::new(cratarr_runner::Runner::new()));
        let job = r.begin_keyed(super::TYPING, super::TYPING, None).unwrap();
        job.step("Typing records", 12, Some(43));
        job.wait_for(cratarr_runner::words::word("background_off").unwrap(), None);
        let row = r.rows()[0].clone();
        assert_eq!((row.state, row.words(&when), row.waits.and_then(|w| w.until)), (cratarr_runner::State::Waiting, "Typing records · 12 of 43 · Background reading is paused".to_string(), None), "a switch, no deadline");
        job.finish(Ok::<_, anyhow::Error>(()));
    }
}
