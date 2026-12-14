//! A Bandcamp record's artist on MusicBrainz (SCENARIOS-BCA): who a record from Bandcamp is by, where the record carries no
//! MusicBrainz id: by the artist's Bandcamp page linked there (BCA.1), else by the album's own link (BCA.2), else by the name where
//! it is not shared (BCA.3). Asked in a job only (decision 0104); MusicBrainz's own pace (`musicbrainz::get`).

use anyhow::Result;
use serde::{Deserialize, Serialize};

use cratarr_outside::app::outside::By;
use cratarr_rules::names::loose;

/// How an artist was found (BCA.1, BCA.2, BCA.3; BCA.8's pick).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "BandcampFoundHow"))]
#[serde(rename_all = "snake_case")]
pub enum How {
    BandcampLink,
    AlbumLink,
    Name,
    Picked,
}

/// One of the artists a shared name may be (BCA.3), as MusicBrainz gives them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "BandcampCandidate"))]
pub struct Candidate {
    pub mbid: String,
    pub name: String,
    pub disambiguation: Option<String>,
    pub kind: Option<String>,
    pub country: Option<String>,
    pub years: Option<String>,
}

/// A lookup's outcome (BCA.4): found, with how; candidates of a shared name; none found. A lookup MusicBrainz could not answer is
/// none of these: `look_up`'s error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Lookup {
    Found { mbid: String, how: How },
    Candidates { candidates: Vec<Candidate> },
    None,
}

/// Who a Bandcamp album page's credit is on MusicBrainz (BCA.1–3). An error where MusicBrainz could not be asked at any step (no
/// answer, an error, busy): never none (BCA.4). A page off Bandcamp, or no album's, asks nothing: none.
pub async fn look_up(page: &str, credit: &str, by: By) -> Result<Lookup> {
    let Some(page) = cratarr_store::bandcamp_ids::album_page(page) else { return Ok(Lookup::None) };
    if let Some(root) = artist_root(&page)
        && let [mbid] = linked_ids(&root, "artist", &by).await?.as_slice()
    {
        return Ok(Lookup::Found { mbid: mbid.clone(), how: How::BandcampLink });
    }
    if let Some(mbid) = by_release(&page, credit, &by).await? {
        return Ok(Lookup::Found { mbid, how: How::AlbumLink });
    }
    by_name(credit, &by).await
}

/// The artist's own page of an album's: its subdomain's root (`https://<artist>.bandcamp.com/`); none on Bandcamp's own domain.
fn artist_root(page: &str) -> Option<String> {
    let mut u = reqwest::Url::parse(page).ok()?;
    if u.host_str()? == "bandcamp.com" {
        return None;
    }
    u.set_path("/");
    Some(u.to_string())
}

/// The ids of the `kind`s (artist, release) MusicBrainz links `resource` to, each once, in its order; none where it keeps no such
/// address (its 404).
async fn linked_ids(resource: &str, kind: &str, by: &By) -> Result<Vec<String>> {
    let mut url = reqwest::Url::parse(&format!("{}/url", super::discover::mb_ws(by)))?;
    url.query_pairs_mut().append_pair("resource", resource).append_pair("inc", &format!("{kind}-rels")).append_pair("fmt", "json");
    let r = cratarr_outside::app::musicbrainz::get(url, by.clone()).await?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(Vec::new());
    }
    let v: serde_json::Value = r.error_for_status()?.json().await?;
    let rels = v["relations"].as_array().map(Vec::as_slice).unwrap_or_default();
    let ids = rels.iter().filter(|r| r["target-type"] == kind).filter_map(|r| r[kind]["id"].as_str());
    Ok(distinct(ids.map(str::to_string)))
}

fn distinct(ids: impl Iterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in ids {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Whether two names are one, as the matcher folds names (MATCH.5's sure name): MusicBrainz's and the credit's.
fn same_name(a: &str, b: &str) -> bool {
    loose(a.trim()) == loose(b.trim())
}

/// BCA.2: the artist of the release MusicBrainz links the album's page to: its credit's one artist, else the one the record's
/// credit names; none otherwise.
async fn by_release(page: &str, credit: &str, by: &By) -> Result<Option<String>> {
    let Some(release) = linked_ids(page, "release", by).await?.into_iter().next() else { return Ok(None) };
    let url = format!("{}/release/{release}?inc=artist-credits&fmt=json", super::discover::mb_ws(by));
    let v: serde_json::Value = cratarr_outside::app::musicbrainz::get(url, by.clone()).await?.error_for_status()?.json().await?;
    let credited: Vec<(String, String)> = v["artist-credit"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|c| Some((c["artist"]["id"].as_str()?.to_string(), c["artist"]["name"].as_str().unwrap_or_default().to_string())))
        .collect();
    let ids = distinct(credited.iter().map(|(id, _)| id.clone()));
    if let [one] = ids.as_slice() {
        return Ok(Some(one.clone()));
    }
    Ok(credited.into_iter().find(|(_, name)| !credit.trim().is_empty() && same_name(name, credit)).map(|(id, _)| id))
}

/// One of MusicBrainz's answers to a search by name.
#[derive(Debug, Deserialize)]
struct Searched {
    id: String,
    #[serde(default)]
    score: u32,
    #[serde(default)]
    name: String,
    disambiguation: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    country: Option<String>,
    #[serde(rename = "life-span", default)]
    life: LifeSpan,
}

#[derive(Debug, Default, Deserialize)]
struct LifeSpan {
    begin: Option<String>,
    end: Option<String>,
}

/// BCA.3: the one result of the credit's name MusicBrainz is sure of (95 or more), found; two or more of the name, candidates
/// (`CANDIDATES` at most); else none. No name, nothing asked.
async fn by_name(credit: &str, by: &By) -> Result<Lookup> {
    #[derive(Deserialize)]
    struct Search {
        #[serde(default)]
        artists: Vec<Searched>,
    }
    if credit.trim().is_empty() {
        return Ok(Lookup::None);
    }
    let mut url = reqwest::Url::parse(&format!("{}/artist", super::discover::mb_ws(by)))?;
    let query = format!("artist:\"{}\"", credit.trim().replace('\\', "\\\\").replace('"', "\\\""));
    url.query_pairs_mut().append_pair("query", &query).append_pair("fmt", "json").append_pair("limit", "10");
    let s: Search = cratarr_outside::app::musicbrainz::get(url, by.clone()).await?.error_for_status()?.json().await?;
    let mut of_name: Vec<Searched> = Vec::new();
    for a in s.artists.into_iter().filter(|a| same_name(&a.name, credit)) {
        if !of_name.iter().any(|o| o.id == a.id) {
            of_name.push(a);
        }
    }
    Ok(match of_name.as_slice() {
        [] => Lookup::None,
        [one] if one.score >= 95 => Lookup::Found { mbid: one.id.clone(), how: How::Name },
        [_] => Lookup::None,
        _ => Lookup::Candidates { candidates: of_name.into_iter().take(CANDIDATES).map(candidate).collect() },
    })
}

/// How many of a shared name's artists are offered (BCA.3).
const CANDIDATES: usize = 5;

fn candidate(a: Searched) -> Candidate {
    let year = |d: &Option<String>| d.as_deref().and_then(|d| d.get(..4)).map(str::to_string);
    let years = match (year(&a.life.begin), year(&a.life.end)) {
        (None, None) => None,
        (b, e) => Some(format!("{}–{}", b.unwrap_or_default(), e.unwrap_or_default())),
    };
    let some = |s: Option<String>| s.filter(|s| !s.trim().is_empty());
    Candidate { mbid: a.id, name: a.name, disambiguation: some(a.disambiguation), kind: some(a.kind), country: some(a.country), years }
}

/// How long a lookup that found no one (candidates, or none) is kept before the next open asks again (BCA.4): 30 days.
pub const ASKED_AGAIN: i64 = 30 * 86_400;

/// A page's lookup as kept (BCA.4): the credit's name it was asked by, its outcome, the candidates last offered (kept past a pick,
/// for choosing again: BCA.8), and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub credit: String,
    pub lookup: Lookup,
    pub offered: Vec<Candidate>,
    pub at: i64,
}

/// `page`'s lookup as kept; none where none is. Blocking.
pub fn kept(cat: &cratarr_store::catalogue::Catalogue, page: &str) -> Result<Option<Kept>> {
    let Some(k) = cat.bandcamp_credit(page)? else { return Ok(None) };
    let Stored { lookup, offered } = serde_json::from_str(&k.outcome)?;
    Ok(Some(Kept { credit: k.credit, lookup, offered, at: k.at }))
}

/// A lookup as the catalogue keeps it (`bandcamp_credits.outcome`).
#[derive(Serialize, Deserialize)]
struct Stored {
    lookup: Lookup,
    #[serde(default)]
    offered: Vec<Candidate>,
}

fn store(cat: &cratarr_store::catalogue::Catalogue, page: &str, credit: &str, stored: &Stored, at: i64) -> Result<()> {
    cat.keep_bandcamp_credit(page, credit, &serde_json::to_string(stored)?, at)
}

/// `lookup`, asked by `credit`, kept for `page` at `at` (BCA.4), its candidates offered. Never a failed lookup: its asker keeps
/// nothing. Blocking.
pub fn keep(cat: &cratarr_store::catalogue::Catalogue, page: &str, credit: &str, lookup: &Lookup, at: i64) -> Result<()> {
    let offered = match lookup {
        Lookup::Candidates { candidates } => candidates.clone(),
        _ => Vec::new(),
    };
    store(cat, page, credit, &Stored { lookup: lookup.clone(), offered }, at)
}

/// Whether an open at `now` asks again (BCA.4): nothing kept; the credit's name changed; candidates or none kept `ASKED_AGAIN`.
/// A found one, picked or not, never.
pub fn due(kept: Option<&Kept>, credit: &str, now: i64) -> bool {
    let Some(k) = kept else { return true };
    if !same_name(&k.credit, credit) {
        return true;
    }
    !matches!(k.lookup, Lookup::Found { .. }) && now - k.at >= ASKED_AGAIN
}

/// A candidate picked for `page` (BCA.8), for every account: kept found (how: picked), the candidates still offered. Refused
/// (false) where `mbid` is none of those offered. Blocking.
pub fn pick(cat: &cratarr_store::catalogue::Catalogue, page: &str, mbid: &str, at: i64) -> Result<bool> {
    let Some(k) = kept(cat, page)? else { return Ok(false) };
    if !k.offered.iter().any(|c| c.mbid == mbid) {
        return Ok(false);
    }
    store(cat, page, &k.credit, &Stored { lookup: Lookup::Found { mbid: mbid.to_string(), how: How::Picked }, offered: k.offered }, at)?;
    tell(page);
    Ok(true)
}

/// What a Bandcamp album's view says of its credit (BCA.5): found, with how; its candidates; none found; being asked (`asking`:
/// a job runs, or none has yet, the view's open beginning it); or MusicBrainz could not be asked (`failed`, BCA.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "BandcampCredit"))]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Credit {
    Found { mbid: String, name: String, how: How },
    Candidates { name: String, candidates: Vec<Candidate> },
    None,
    Asking,
    Failed,
}

/// What a view of a page whose credit reads `credit` says (BCA.5): its kept lookup where it was asked by that name, else a lookup
/// `running`, else its last one `failed`, else asking (its open begins one).
pub fn shown(kept: Option<&Kept>, credit: &str, running: bool, failed: bool) -> Credit {
    if let Some(k) = kept.filter(|k| same_name(&k.credit, credit)) {
        let name = k.credit.trim().to_string();
        return match &k.lookup {
            Lookup::Found { mbid, how } => Credit::Found { mbid: mbid.clone(), name, how: *how },
            Lookup::Candidates { candidates } => Credit::Candidates { name, candidates: candidates.clone() },
            Lookup::None => Credit::None,
        };
    }
    if failed && !running { Credit::Failed } else { Credit::Asking }
}

/// The pages whose last lookup MusicBrainz could not answer (BCA.4: nothing kept), by their normal form, until one is kept.
fn failed_pages() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static FAILED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> = std::sync::OnceLock::new();
    FAILED.get_or_init(Default::default)
}

/// A Bandcamp album view's credit (BCA.5): `page`'s kept lookup by `credit`, else whether one is asked (`shown`); none without
/// Cratarr's own library, or for a page that is no album's.
pub async fn credit_of(served: Option<std::sync::Arc<cratarr_served::serve::Serve>>, page: &str, credit: &str) -> Option<Credit> {
    let (served, key) = (served?, cratarr_store::bandcamp_ids::album_page(page)?);
    let (cat, p) = (served.catalogue().clone(), key.clone());
    let before = cratarr_core::run::spawn_blocking(move || kept(&cat, &p)).await.ok().and_then(Result::ok).flatten();
    let running = cratarr_runner::runner().running(KIND, &key).is_some();
    let failed = failed_pages().lock().unwrap_or_else(|p| p.into_inner()).contains(&key);
    Some(shown(before.as_ref(), credit, running, failed))
}

/// Whether a kept lookup lets anyone open `mbid` (BCA.7, as Beyond's listing does, U6): one it found, or offered among its
/// candidates, by the credit's name it was asked by (another name refused, Z8). The name to open by; none: not this way. Blocking.
pub fn kept_open(cat: &cratarr_store::catalogue::Catalogue, mbid: &str, name: &str) -> Result<Option<String>> {
    let mbid = mbid.trim().to_ascii_lowercase();
    if !cratarr_store::userdata::is_mbid(&mbid) {
        return Ok(None);
    }
    for (_, k) in cat.bandcamp_credits_holding(&mbid)? {
        let Ok(Stored { lookup, offered }) = serde_json::from_str::<Stored>(&k.outcome) else { continue };
        let found = matches!(&lookup, Lookup::Found { mbid: m, .. } if m.eq_ignore_ascii_case(&mbid));
        let gave = found || offered.iter().any(|c| c.mbid.eq_ignore_ascii_case(&mbid));
        if gave && same_name(&k.credit, name) {
            return Ok(Some(k.credit.trim().to_string()));
        }
    }
    Ok(None)
}

/// How a Bandcamp album's lookup found an artist (BCA.5's About sources line, BCA.8): the album's page, the credit it asked by,
/// how, and the candidates to choose again from (a shared name's only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "BandcampFoundBy"))]
#[cfg_attr(test, ts(export))]
pub struct FoundBy {
    pub page: String,
    pub credit: String,
    pub how: How,
    pub candidates: Vec<Candidate>,
}

/// The kept lookups that found `mbid` (BCA.5, BCA.8), in their pages' order; none for what is no MusicBrainz id. Blocking.
pub fn found_by(cat: &cratarr_store::catalogue::Catalogue, mbid: &str) -> Result<Vec<FoundBy>> {
    let mbid = mbid.trim().to_ascii_lowercase();
    if !cratarr_store::userdata::is_mbid(&mbid) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for (page, k) in cat.bandcamp_credits_holding(&mbid)? {
        let Ok(Stored { lookup: Lookup::Found { mbid: m, how }, offered }) = serde_json::from_str::<Stored>(&k.outcome) else { continue };
        if m.eq_ignore_ascii_case(&mbid) {
            let candidates = if offered.len() > 1 { offered } else { Vec::new() };
            out.push(FoundBy { page, credit: k.credit.trim().to_string(), how, candidates });
        }
    }
    out.sort_by(|a, b| a.page.cmp(&b.page));
    Ok(out)
}

/// A page whose kept outcome changed (BCA.6, the owner 2026-12-11: told as requests are), to every open page by the live
/// channel (`changed { area: 'bandcamp', page }`): a view of it reads again.
pub fn subscribe() -> tokio::sync::broadcast::Receiver<String> {
    told_channel().subscribe()
}

static TOLD: std::sync::OnceLock<tokio::sync::broadcast::Sender<String>> = std::sync::OnceLock::new();

fn told_channel() -> &'static tokio::sync::broadcast::Sender<String> {
    TOLD.get_or_init(|| tokio::sync::broadcast::channel(64).0)
}

/// `page` told (none listening: nothing).
fn tell(page: &str) {
    let _ = told_channel().send(page.to_string());
}

/// An artist the view's open is given (BCA.9): what the card that opened it credited, by the id it holds them by. The view's
/// open sends them; the server checks each (never a flag it can't check).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Given {
    /// An artist here: `ar-<n>`.
    Id { id: String },
    /// An artist by their MusicBrainz id alone.
    Mbid { mbid: String },
}

/// Whether the view's open asks who the credit is (BCA.6, BCA.9): none given; or one given that is neither an artist held here
/// (`held`, by its number) nor a well-formed MusicBrainz id. Never a lookup for a credit the card already named by id.
pub fn needs_lookup(given: &[Given], held: &dyn Fn(i64) -> bool) -> bool {
    given.is_empty()
        || !given.iter().all(|g| match g {
            Given::Id { id } => cratarr_library::ids::artist_number(id).is_some_and(held),
            Given::Mbid { mbid } => cratarr_store::userdata::is_mbid(mbid),
        })
}

/// The lookup's job kind (BCA.6): one Cratarr job a page, whoever opens it.
pub const KIND: &str = "bandcamp-credit";

/// A Bandcamp album view's open (BCA.6): where a lookup is needed (`needs_lookup`, the artists it was `given` checked here), its
/// job begun, keyed by the page, once while one runs. Its task, followed by `account` while it runs; none where none runs.
pub async fn begin(served: std::sync::Arc<cratarr_served::serve::Serve>, page: &str, given: Vec<Given>, account: Option<&str>) -> Option<cratarr_runner::Task> {
    let page = cratarr_store::bandcamp_ids::album_page(page)?;
    let cat = served.catalogue().clone();
    // The catalogue asked off the async workers only (ST1.6): the closure made where it runs.
    let needed = cratarr_core::run::spawn_blocking(move || needs_lookup(&given, &|n: i64| cat.artist_named(cratarr_domain::ids::ArtistId::from_raw(n)).ok().flatten().is_some()))
        .await
        .unwrap_or(false);
    if !needed {
        return None;
    }
    if let Ok(handle) = cratarr_runner::runner().begin_keyed(KIND, &page, None) {
        let p = page.clone();
        let _ = cratarr_runner::jobs::run(std::sync::Arc::new(handle), move |running| job(served, p, *running.job()));
    }
    cratarr_runner::runner().follow(KIND, &page, account.unwrap_or_default()).filter(|t| t.finished.is_none())
}

/// The lookup's job: the album page read for its credit (never a name the page sent), then `ask`. Its result: `{ asked }`.
async fn job(served: std::sync::Arc<cratarr_served::serve::Serve>, page: String, job: cratarr_core::run::job::Job) -> Result<serde_json::Value> {
    let by = By::job(&served.outside(), &job);
    let album = cratarr_outside::bandcamp::Bandcamp::get().album(&page, by.clone()).await?;
    let asked = ask(served.catalogue().clone(), &page, &album.artist, by, cratarr_store::app::moment::now_secs()).await;
    let mut failed = failed_pages().lock().unwrap_or_else(|p| p.into_inner());
    if asked.is_err() {
        failed.insert(page.clone());
    } else {
        failed.remove(&page);
    }
    drop(failed);
    // Its end told, so a view that showed it asking reads it again (BCA.6).
    tell(&page);
    Ok(serde_json::json!({ "asked": asked? }))
}

/// An open's ask (BCA.6, BCA.4): `page`'s lookup by `credit` where one is due at `now` (`due`), its outcome kept, and told
/// (`subscribe`) where it changed; whether it was asked. A lookup MusicBrainz could not answer keeps nothing: its error, the next open asks again.
pub async fn ask(cat: std::sync::Arc<cratarr_store::catalogue::Catalogue>, page: &str, credit: &str, by: By, now: i64) -> Result<bool> {
    let (c, p) = (cat.clone(), page.to_string());
    let before = cratarr_core::run::spawn_blocking(move || kept(&c, &p)).await??;
    if !due(before.as_ref(), credit, now) {
        return Ok(false);
    }
    let lookup = look_up(page, credit, by).await?;
    let changed = before.map(|k| k.lookup).as_ref() != Some(&lookup);
    let (p, credit) = (page.to_string(), credit.to_string());
    cratarr_core::run::spawn_blocking(move || keep(&cat, &p, &credit, &lookup, now)).await??;
    if changed {
        tell(page);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const PAGE: &str = "https://quay.bandcamp.com/album/tidewater";
    const ARTIST_PAGE: &str = "https://quay.bandcamp.com/";
    const QUAY: &str = "00000000-0000-4000-8000-000000000611";
    const OTHER: &str = "00000000-0000-4000-8000-000000000612";
    const RELEASE: &str = "00000000-0000-4000-8000-000000000613";

    /// A fake MusicBrainz answering a url lookup of a resource (its `inc`), a release's artist credit, and a search by
    /// `artist:"<name>"`: each by the answer given for it, else 404 (MusicBrainz's "no such url"); anything else asked is refused.
    fn fake(answers: Vec<(String, u16, serde_json::Value)>) -> (cratarr_outside::app::outside::By, Arc<cratarr_outside::app::fake::Fake>) {
        let fake = cratarr_outside::app::fake::Fake::new(Arc::new(move |a: &cratarr_outside::app::fake::Asked| {
            let pairs: Vec<(String, String)> = reqwest::Url::parse(&format!("http://fake/?{}", a.query)).unwrap().query_pairs().into_owned().collect();
            let field = |k: &str| pairs.iter().find(|(p, _)| p == k).map(|(_, v)| v.clone()).unwrap_or_default();
            let key = match a.path.as_str() {
                "/ws/2/url" => format!("url {} {}", field("resource"), field("inc")),
                "/ws/2/artist" if field("limit") == "10" => format!("search {}", field("query")),
                p if p.starts_with("/ws/2/release/") && field("inc") == "artist-credits" => format!("release {}", &p["/ws/2/release/".len()..]),
                _ => return Some((400, "not a question this fake knows".to_string())),
            };
            if a.method != "GET" || field("fmt") != "json" {
                return Some((400, "not a question this fake knows".to_string()));
            }
            Some(answers.iter().find(|(k, _, _)| *k == key).map_or((404, r#"{"error":"Not Found"}"#.to_string()), |(_, s, b)| (*s, b.to_string())))
        }));
        (cratarr_outside::app::outside::By::faked_alone(&fake), fake)
    }

    fn linked(kind: &str, ids: &[(&str, &str)]) -> serde_json::Value {
        let relations: Vec<serde_json::Value> = ids.iter().map(|(id, name)| serde_json::json!({ "type": "bandcamp", "target-type": kind, kind: { "id": id, "name": name, "title": name } })).collect();
        serde_json::json!({ "id": "u", "resource": "r", "relations": relations })
    }

    fn artists_of(page: &str) -> String {
        format!("url {page} artist-rels")
    }

    fn releases_of(page: &str) -> String {
        format!("url {page} release-rels")
    }

    fn searched(name: &str) -> String {
        format!("search artist:\"{name}\"")
    }

    fn result(id: &str, name: &str, score: u32, disambiguation: &str) -> serde_json::Value {
        serde_json::json!({ "id": id, "name": name, "score": score, "disambiguation": disambiguation, "type": "Person", "country": "NL", "life-span": { "begin": "1990" } })
    }

    #[tokio::test]
    async fn the_artist_linked_to_their_bandcamp_page_is_found_with_no_name_asked() {
        let (by, fake) = fake(vec![(artists_of(ARTIST_PAGE), 200, linked("artist", &[(QUAY, "Quay")]))]);
        let found = look_up(PAGE, "Someone Else Entirely", by).await.unwrap();
        assert_eq!(found, Lookup::Found { mbid: QUAY.into(), how: How::BandcampLink }, "BCA.1: the link, whatever the credit says");
        assert_eq!(fake.count_path("/ws/2/artist"), 0, "BCA.1: no name compared on this path");
    }

    #[tokio::test]
    async fn a_page_two_artists_link_is_read_by_the_album_s_release() {
        let release = serde_json::json!({ "id": RELEASE, "artist-credit": [{ "name": "Quay", "artist": { "id": QUAY, "name": "Quay" } }] });
        let (by, _fake) = fake(vec![
            (artists_of(ARTIST_PAGE), 200, linked("artist", &[(QUAY, "Quay"), (OTHER, "Label Mate")])),
            (releases_of(PAGE), 200, linked("release", &[(RELEASE, "Tidewater")])),
            (format!("release {RELEASE}"), 200, release),
        ]);
        assert_eq!(look_up(PAGE, "Quay", by).await.unwrap(), Lookup::Found { mbid: QUAY.into(), how: How::AlbumLink }, "BCA.2");
    }

    #[tokio::test]
    async fn a_release_of_several_artists_gives_the_one_the_credit_names() {
        let release = serde_json::json!({ "id": RELEASE, "artist-credit": [
            { "name": "Label Mate", "artist": { "id": OTHER, "name": "Label Mate" }, "joinphrase": " & " },
            { "name": "Quay", "artist": { "id": QUAY, "name": "Quay" } },
        ] });
        let answers = |credit_named: bool| {
            let mut a = vec![(releases_of(PAGE), 200, linked("release", &[(RELEASE, "Tidewater")])), (format!("release {RELEASE}"), 200, release.clone())];
            if !credit_named {
                a.push((searched("Nobody Here"), 200, serde_json::json!({ "artists": [] })));
            }
            a
        };
        let (by, _f) = fake(answers(true));
        assert_eq!(look_up(PAGE, "quay", by).await.unwrap(), Lookup::Found { mbid: QUAY.into(), how: How::AlbumLink }, "BCA.2: the credit's one");
        let (by, _f) = fake(answers(false));
        assert_eq!(look_up(PAGE, "Nobody Here", by).await.unwrap(), Lookup::None, "BCA.2: none of them the credit, then by name: none");
    }

    #[tokio::test]
    async fn by_name_only_where_the_name_is_not_shared() {
        let (by, _f) = fake(vec![(searched("Quay"), 200, serde_json::json!({ "artists": [result(QUAY, "Quay", 100, ""), result(OTHER, "Quayside", 90, "")] }))]);
        assert_eq!(look_up(PAGE, "Quay", by).await.unwrap(), Lookup::Found { mbid: QUAY.into(), how: How::Name }, "BCA.3: one of the name, sure");

        let (by, _f) = fake(vec![(searched("Quay"), 200, serde_json::json!({ "artists": [result(QUAY, "Quay", 80, "")] }))]);
        assert_eq!(look_up(PAGE, "Quay", by).await.unwrap(), Lookup::None, "BCA.3: one, MusicBrainz not sure: none");

        let (by, _f) = fake(vec![(searched("Quay"), 200, serde_json::json!({ "artists": [result(QUAY, "Quay", 100, "Dutch producer"), result(OTHER, "QUAY", 100, "US band")] }))]);
        let Lookup::Candidates { candidates } = look_up(PAGE, "Quay", by).await.unwrap() else { panic!("BCA.3: a shared name gives candidates, never one found") };
        assert_eq!(candidates.iter().map(|c| c.mbid.as_str()).collect::<Vec<_>>(), [QUAY, OTHER]);
        let first = &candidates[0];
        assert_eq!(
            (first.disambiguation.as_deref(), first.kind.as_deref(), first.country.as_deref(), first.years.as_deref()),
            (Some("Dutch producer"), Some("Person"), Some("NL"), Some("1990–")),
            "each as MusicBrainz gives them"
        );
    }

    #[tokio::test]
    async fn at_most_five_candidates() {
        let ids: Vec<String> = (0..7).map(|n| format!("00000000-0000-4000-8000-00000000062{n}")).collect();
        let all: Vec<serde_json::Value> = ids.iter().map(|id| result(id, "Quay", 100, "")).collect();
        let (by, _f) = fake(vec![(searched("Quay"), 200, serde_json::json!({ "artists": all }))]);
        let Lookup::Candidates { candidates } = look_up(PAGE, "Quay", by).await.unwrap() else { panic!("candidates") };
        assert_eq!(candidates.len(), 5);
    }

    #[tokio::test]
    async fn musicbrainz_not_answering_is_a_failure_never_none() {
        for (step, answers) in [
            ("the artist link", vec![(artists_of(ARTIST_PAGE), 500, serde_json::json!({}))]),
            ("the album link", vec![(releases_of(PAGE), 500, serde_json::json!({}))]),
            ("the name", vec![(searched("Quay"), 500, serde_json::json!({}))]),
        ] {
            let (by, _f) = fake(answers);
            assert!(look_up(PAGE, "Quay", by).await.is_err(), "BCA.4: {step} unanswered fails the lookup");
        }
    }

    #[tokio::test]
    async fn a_page_off_bandcamp_asks_nothing() {
        let (by, fake) = fake(Vec::new());
        assert_eq!(look_up("https://example.com/album/x", "Quay", by).await.unwrap(), Lookup::None);
        assert!(fake.asked().is_empty());
    }

    const DAY: i64 = 86_400;

    fn offered(ids: &[&str]) -> Vec<Candidate> {
        ids.iter().map(|id| Candidate { mbid: (*id).into(), name: "Quay".into(), disambiguation: None, kind: None, country: None, years: None }).collect()
    }

    #[test]
    fn a_found_artist_is_kept_and_the_rest_asked_again_after_thirty_days() {
        let cat = cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap();
        let (found, shared, none) = (PAGE, "https://quay.bandcamp.com/album/shared", "https://quay.bandcamp.com/album/none");
        assert!(due(None, "Quay", 0), "nothing kept: asked");
        keep(&cat, found, "Quay", &Lookup::Found { mbid: QUAY.into(), how: How::BandcampLink }, 0).unwrap();
        keep(&cat, shared, "Quay", &Lookup::Candidates { candidates: offered(&[QUAY, OTHER]) }, 0).unwrap();
        keep(&cat, none, "Quay", &Lookup::None, 0).unwrap();
        let k = kept(&cat, found).unwrap().expect("kept");
        assert_eq!((k.lookup.clone(), k.credit.as_str(), k.at), (Lookup::Found { mbid: QUAY.into(), how: How::BandcampLink }, "Quay", 0));
        assert!(!due(Some(&k), "Quay", 400 * DAY), "found: kept");
        assert!(!due(Some(&k), " quay ", 1), "the same name, as names are folded");
        assert!(due(Some(&k), "Quay Collective", 1), "the credit's name changed: asked again");
        for page in [shared, none] {
            let k = kept(&cat, page).unwrap().expect("kept");
            assert!(!due(Some(&k), "Quay", ASKED_AGAIN - 1), "{page}: within 30 days, kept");
            assert!(due(Some(&k), "Quay", ASKED_AGAIN), "{page}: asked again after 30 days");
        }
        assert_eq!(kept(&cat, shared).unwrap().unwrap().offered, offered(&[QUAY, OTHER]), "its candidates offered");
    }

    /// BCA.6 with BCA.4: an open asks where a lookup is due and keeps its outcome; the next open within its time asks MusicBrainz
    /// nothing; one MusicBrainz could not answer keeps nothing, so the next open asks again; a pick is never asked over.
    #[tokio::test]
    async fn an_open_asks_once_while_its_outcome_is_kept() {
        let cat = Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap());
        let (by, mb) = fake(vec![(artists_of(ARTIST_PAGE), 200, linked("artist", &[(QUAY, "Quay")]))]);
        assert!(ask(cat.clone(), PAGE, "Quay", by.clone(), 0).await.unwrap(), "nothing kept: asked");
        assert_eq!(kept(&cat, PAGE).unwrap().map(|k| k.lookup), Some(Lookup::Found { mbid: QUAY.into(), how: How::BandcampLink }), "its outcome kept");
        let asked = mb.count_path("/ws/2/url");
        assert!(!ask(cat.clone(), PAGE, "Quay", by, DAY).await.unwrap(), "kept: not asked");
        assert_eq!(mb.count_path("/ws/2/url"), asked, "MusicBrainz asked nothing");

        let failing = "https://quay.bandcamp.com/album/failing";
        let (down, _f) = fake(vec![(artists_of(ARTIST_PAGE), 503, serde_json::json!({ "error": "busy" }))]);
        assert!(ask(cat.clone(), failing, "Quay", down, 0).await.is_err(), "MusicBrainz could not answer: an error");
        assert_eq!(kept(&cat, failing).unwrap(), None, "nothing kept, so the next open asks again");

        let picked = "https://quay.bandcamp.com/album/picked";
        keep(&cat, picked, "Quay", &Lookup::Candidates { candidates: offered(&[QUAY, OTHER]) }, 0).unwrap();
        assert!(pick(&cat, picked, OTHER, 0).unwrap());
        let (by, _f) = fake(vec![(artists_of(ARTIST_PAGE), 200, linked("artist", &[(QUAY, "Quay")]))]);
        assert!(!ask(cat.clone(), picked, "Quay", by, 400 * DAY).await.unwrap(), "a pick is never asked over");
        assert_eq!(kept(&cat, picked).unwrap().unwrap().lookup, Lookup::Found { mbid: OTHER.into(), how: How::Picked });
    }

    /// BCA.6 (the owner, 2026-12-11): a page whose kept outcome changes, by an ask or a pick, is told, once; an ask that keeps the
    /// same outcome, or none due, tells nothing.
    #[tokio::test]
    async fn a_changed_outcome_is_told_by_its_page() {
        let page = "https://quay.bandcamp.com/album/told";
        let mut heard = subscribe();
        let mut told = || {
            let mut pages = Vec::new();
            while let Ok(p) = heard.try_recv() {
                if p == page {
                    pages.push(p);
                }
            }
            pages.len()
        };
        let cat = Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap());
        let (by, _f) = fake(vec![(searched("Quay"), 200, serde_json::json!({ "artists": [result(QUAY, "Quay", 100, "a"), result(OTHER, "Quay", 100, "b")] }))]);
        assert!(ask(cat.clone(), page, "Quay", by.clone(), 0).await.unwrap());
        assert_eq!(told(), 1, "candidates kept: told");
        assert!(!ask(cat.clone(), page, "Quay", by.clone(), DAY).await.unwrap());
        assert_eq!(told(), 0, "none due: nothing told");
        assert!(ask(cat.clone(), page, "Quay", by, ASKED_AGAIN).await.unwrap());
        assert_eq!(told(), 0, "asked again, the same outcome: nothing told");
        assert!(pick(&cat, page, OTHER, ASKED_AGAIN).unwrap());
        assert_eq!(told(), 1, "a pick: told");
    }

    /// BCA.9 (the owner, 2026-12-11, by question: Fresh's "Dear Darkness" by Alpha, held here as ar-142): a view opened with the
    /// card's artists by id asks no lookup; one the server can't check (an artist not held, an id of no MusicBrainz shape) asks it.
    #[test]
    fn an_open_given_the_cards_artists_by_id_asks_nothing() {
        let held = |n: i64| n == 142;
        let id = |s: &str| Given::Id { id: s.into() };
        let mbid = |s: &str| Given::Mbid { mbid: s.into() };
        assert!(needs_lookup(&[], &held), "none given: asked");
        assert!(!needs_lookup(&[id("ar-142")], &held), "an artist held here");
        assert!(!needs_lookup(&[mbid(QUAY)], &held), "a MusicBrainz id");
        assert!(!needs_lookup(&[id("ar-142"), mbid(OTHER)], &held), "both, a shared credit");
        assert!(needs_lookup(&[id("ar-999")], &held), "an artist not held: asked");
        assert!(needs_lookup(&[mbid("Alpha")], &held), "no MusicBrainz id's shape: asked");
        assert!(needs_lookup(&[id("ar-142"), id("al-7")], &held), "one the server can't check: asked");
        let body: Vec<Given> = serde_json::from_value(serde_json::json!([{ "id": "ar-142" }, { "mbid": QUAY }])).unwrap();
        assert_eq!(body, [id("ar-142"), mbid(QUAY)], "as the open's body sends them");
    }

    /// BCA.7: an artist a kept lookup found, or offered among its candidates, may be opened by anyone, by the credit's name it was
    /// asked by; never by another name, never an id no lookup gave (Z8 unchanged).
    #[test]
    fn a_kept_outcome_lets_anyone_open_its_artists_by_the_credits_name() {
        let cat = cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap();
        keep(&cat, PAGE, "Quay", &Lookup::Found { mbid: QUAY.into(), how: How::BandcampLink }, 0).unwrap();
        keep(&cat, "https://quay.bandcamp.com/album/shared", "Quay", &Lookup::Candidates { candidates: offered(&[OTHER]) }, 0).unwrap();
        assert_eq!(kept_open(&cat, QUAY, "Quay").unwrap(), Some("Quay".to_string()), "found");
        assert_eq!(kept_open(&cat, &QUAY.to_uppercase(), " quay ").unwrap(), Some("Quay".to_string()), "the credit's name, folded");
        assert_eq!(kept_open(&cat, OTHER, "Quay").unwrap(), Some("Quay".to_string()), "a candidate offered");
        assert_eq!(kept_open(&cat, QUAY, "Grouch").unwrap(), None, "another name: refused");
        assert_eq!(kept_open(&cat, RELEASE, "Quay").unwrap(), None, "an id no lookup gave");
    }

    /// BCA.5: a view says the kept lookup asked by its credit's name, whether or not one runs again; else being asked; else, the last
    /// one having failed, that MusicBrainz could not be asked; a lookup asked by another name says nothing of this one.
    /// BCA.5, BCA.8: an artist's page says how each Bandcamp album's lookup found them, a shared name's with its candidates to
    /// choose again from (a pick among them too); offered only, or another artist found, says nothing of them.
    #[test]
    fn an_artist_is_told_how_each_bandcamp_album_found_them() {
        let cat = cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap();
        let (linked, shared, other) = (PAGE, "https://quay.bandcamp.com/album/shared", "https://quay.bandcamp.com/album/other");
        keep(&cat, linked, "Quay", &Lookup::Found { mbid: QUAY.into(), how: How::BandcampLink }, 0).unwrap();
        keep(&cat, shared, "Quay", &Lookup::Candidates { candidates: offered(&[QUAY, OTHER]) }, 0).unwrap();
        keep(&cat, other, "Quay", &Lookup::Found { mbid: OTHER.into(), how: How::Name }, 0).unwrap();
        assert_eq!(found_by(&cat, QUAY).unwrap(), vec![FoundBy { page: PAGE.into(), credit: "Quay".into(), how: How::BandcampLink, candidates: Vec::new() }], "offered only: not found");
        assert!(pick(&cat, shared, QUAY, 1).unwrap());
        assert_eq!(
            found_by(&cat, &QUAY.to_ascii_uppercase()).unwrap(),
            vec![
                FoundBy { page: shared.into(), credit: "Quay".into(), how: How::Picked, candidates: offered(&[QUAY, OTHER]) },
                FoundBy { page: PAGE.into(), credit: "Quay".into(), how: How::BandcampLink, candidates: Vec::new() },
            ],
            "by page",
        );
        assert_eq!(found_by(&cat, "Quay").unwrap(), Vec::new(), "no MusicBrainz id");
    }

    #[test]
    fn a_view_says_its_kept_lookup_else_whether_one_is_asked() {
        let kept = |lookup: Lookup| Kept { credit: "Quay".into(), lookup, offered: Vec::new(), at: 0 };
        let found = kept(Lookup::Found { mbid: QUAY.into(), how: How::BandcampLink });
        assert_eq!(shown(Some(&found), "Quay", false, false), Credit::Found { mbid: QUAY.into(), name: "Quay".into(), how: How::BandcampLink });
        assert_eq!(shown(Some(&found), " quay ", true, true), Credit::Found { mbid: QUAY.into(), name: "Quay".into(), how: How::BandcampLink }, "kept, while asked again");
        let shared = kept(Lookup::Candidates { candidates: offered(&[QUAY, OTHER]) });
        assert_eq!(shown(Some(&shared), "Quay", false, false), Credit::Candidates { name: "Quay".into(), candidates: offered(&[QUAY, OTHER]) });
        assert_eq!(shown(Some(&kept(Lookup::None)), "Quay", false, false), Credit::None);
        assert_eq!(shown(Some(&found), "Quay Collective", false, false), Credit::Asking, "asked by another name: this one not yet");
        assert_eq!(shown(None, "Quay", true, false), Credit::Asking);
        assert_eq!(shown(None, "Quay", false, true), Credit::Failed);
        assert_eq!(shown(None, "Quay", true, true), Credit::Asking, "asked again after a failure");
        let said = serde_json::to_value(shown(Some(&found), "Quay", false, false)).unwrap();
        assert_eq!(said, serde_json::json!({ "state": "found", "mbid": QUAY, "name": "Quay", "how": "bandcamp_link" }), "as the page reads it");
    }

    #[test]
    fn a_pick_is_kept_for_the_page_never_asked_again_and_may_be_chosen_again() {
        let cat = cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap();
        keep(&cat, PAGE, "Quay", &Lookup::Candidates { candidates: offered(&[QUAY, OTHER]) }, 0).unwrap();
        assert!(!pick(&cat, PAGE, RELEASE, 5).unwrap(), "an id not offered is refused");
        assert!(matches!(kept(&cat, PAGE).unwrap().unwrap().lookup, Lookup::Candidates { .. }), "and changes nothing");
        assert!(pick(&cat, PAGE, OTHER, 5).unwrap());
        let k = kept(&cat, PAGE).unwrap().unwrap();
        assert_eq!(k.lookup, Lookup::Found { mbid: OTHER.into(), how: How::Picked });
        assert_eq!(k.offered, offered(&[QUAY, OTHER]), "the candidates kept for choosing again");
        assert!(!due(Some(&k), "Quay", 400 * DAY), "a pick is never asked again");
        assert!(pick(&cat, PAGE, QUAY, 6).unwrap(), "chosen again");
        assert_eq!(kept(&cat, PAGE).unwrap().unwrap().lookup, Lookup::Found { mbid: QUAY.into(), how: How::Picked });
        assert!(!pick(&cat, "https://quay.bandcamp.com/album/never", QUAY, 6).unwrap(), "a page with nothing offered");
    }
}
