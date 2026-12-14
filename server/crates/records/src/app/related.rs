//! Related artists to explore, on an artist's page (0.9.2; the owner, 2026-10-25: "recommended artists, for example.
//! related artists to explore. That's the best."; "prioritize Bandcamp playable artists"): one ranked row from the
//! artists ListenBrainz finds listened to alongside (its similar artists, by MusicBrainz id) and MusicBrainz's members
//! and collaborators. One the library has opens its own page; a new one its album on Bandcamp, where one plays. Those
//! that play (the library's, and the new ones on Bandcamp) come first. Looked up in the background the first time the
//! page asks, kept 30 days for every account (userdata `related_artists`): MusicBrainz and Bandcamp at one request a
//! second.

use cratarr_domain::ids::ArtistId;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use cratarr_domain::identity::{Held, Listed, same_listed};

use super::references::Outcome;

/// ListenBrainz's similar artists, as its own artist pages ask for them (its labs API, with the algorithm they use).
const LB_LABS: &str = "https://labs.api.listenbrainz.org/similar-artists/json";
const LB_ALGORITHM: &str = "session_based_days_7500_session_300_contribution_5_threshold_10_limit_100_filter_True_skip_30";
/// Of ListenBrainz's similar artists, how many are taken; of all, how many the row shows.
const SIMILAR: usize = 30;
const MOST: usize = 20;
/// Of the new artists, the most related this many are looked for on Bandcamp (MusicBrainz, then Bandcamp).
const BANDCAMP_LOOKS: usize = 12;
/// Looked up again after this long.
pub const FRESH_SECS: i64 = 30 * 86_400;
/// What MusicBrainz's relations rank at, against ListenBrainz's most alike (1).
const RELATED_ON_MB: f64 = 0.8;

/// An artist related to another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct Related {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub mbid: Option<String>,
    /// Why, in a few words each: "Listened alongside", "Band member", "Worked together".
    pub why: Vec<String>,
    /// Their id in the library, whose page they open; none: new to the library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub id: Option<String>,
    /// Their number for their name (C55, G5), as they are sent: "Name (n)" where the list holds two of a name. Never kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub number: Option<i64>,
    /// Their one picture (SCENARIOS-DC3 PIC.2), as they are sent, for one the library has: the artist store's, by their id. Never
    /// kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub picture: Option<cratarr_domain::artist::Picture>,
    /// An album of theirs that plays on Bandcamp (a new artist's way in), and its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub bandcamp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album: Option<String>,
    /// How related, as ranked (kept, so Discover can weigh them: the most related 1, roughly).
    #[serde(default)]
    pub score: f64,
}

/// What a look found for an artist (by MusicBrainz id), and when.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub at: i64,
    pub artists: Vec<Related>,
}

/// An artist an artist page asks about (C55): who they are, and their MusicBrainz id.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    /// Their id for life, as served (`ar-<n>`).
    pub id: String,
    pub name: String,
    /// Their number among the artists of their name, and whether another artist has it (`Catalogue::artist_named`).
    pub number: Option<i64>,
    pub namesakes: bool,
    pub mbid: Option<String>,
    /// Every MusicBrainz id it holds, in the order held (MATCH.8 (f): after a join, both artists'); `mbid` alone where it holds none.
    pub mbids: Vec<String>,
}

/// The artist an artist page asks about (C55: its view, About, related artists, the photo), Cratarr's own:
/// - by their id for life, that artist, named as the catalogue names them, though another artist has the name;
/// - by name, the first artist of it (a bare name from outside opens the lowest number), named as asked.
///
/// Their MusicBrainz id is their own references' first (`Catalogue::artist_known`), else the library's row of them. None: a name
/// no artist has, or an id no artist has (forgotten, or never given). Blocking.
pub fn asked(serve: &cratarr_served::serve::Serve, id: Option<&str>, name: &str) -> Result<Option<Asked>> {
    let cat = serve.catalogue();
    let artist = match id {
        Some(id) => cratarr_library::ids::artist_number(id),
        None if name.trim().is_empty() => None,
        None => cat.artist_of(name.trim())?,
    };
    let Some(named) = artist.map(|a| cat.artist_named(ArtistId::from_raw(a))).transpose()?.flatten() else { return Ok(None) };
    let served = cratarr_library::ids::artist(named.id);
    let held: Vec<String> = cat
        .artist_known(ArtistId::from_raw(named.id))?
        .map(|(_, refs)| refs.into_iter().filter(|(r, _)| r.source == "musicbrainz" && r.kind == "artist").map(|(r, _)| r.value).collect())
        .unwrap_or_default();
    let own = held.first().cloned();
    let mbid = match own {
        Some(mbid) => Some(mbid),
        None => serve.library.artist(&served)?.and_then(|a| a.music_brainz_id),
    };
    Ok(Some(Asked {
        id: served,
        name: if id.is_some() { named.name } else { name.trim().to_string() },
        number: named.number,
        namesakes: named.namesakes,
        mbids: if held.is_empty() { mbid.iter().filter(|m| !m.is_empty()).cloned().collect() } else { held },
        mbid: mbid.filter(|m| !m.is_empty()),
    }))
}

/// The sources a look reads the recommendations from, in the order it asks them (F8): ListenBrainz's similar artists, MusicBrainz's
/// relations. Bandcamp is asked after them only for the new artists' albums.
const LISTS: [&str; 2] = ["listenbrainz", "musicbrainz"];

/// What a look reads (F8): ListenBrainz's similar artists, MusicBrainz's relations, an album of a new artist's on Bandcamp. The
/// server's ask those services (`Services`); a test's are fakes that keep what they are asked.
pub trait Lists: Send + Sync {
    fn similar<'a>(&'a self, mbid: &'a str, by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Vec<(String, String, f64)>>;
    fn related<'a>(&'a self, mbid: &'a str, by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, MbAnswer>;
    fn album<'a>(&'a self, mbid: &'a str, name: &'a str, by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Option<(String, String)>>;
}

/// The services themselves, each on its kept client (O5).
pub struct Services;

impl Services {
    pub fn new() -> Arc<dyn Lists> {
        Arc::new(Services)
    }
}

impl Lists for Services {
    fn similar<'a>(&'a self, mbid: &'a str, by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Vec<(String, String, f64)>> {
        Box::pin(lb_similar(mbid, by))
    }

    fn related<'a>(&'a self, mbid: &'a str, by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, MbAnswer> {
        Box::pin(mb_related(mbid, by))
    }

    fn album<'a>(&'a self, mbid: &'a str, name: &'a str, by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Option<(String, String)>> {
        Box::pin(async move { Ok(on_bandcamp(mbid, name, by).await) })
    }
}

/// The artists being looked up now (by MusicBrainz id), each with the source the look asks now (F8: the page's `reading`): one look
/// each at a time.
static LOOKING: Mutex<Option<HashMap<String, &'static str>>> = Mutex::new(None);

fn looking() -> std::sync::MutexGuard<'static, Option<HashMap<String, &'static str>>> {
    LOOKING.lock().unwrap_or_else(|p| p.into_inner())
}

/// A look of the artist begun, asking `LISTS`' first, unless one runs already: whether it begins.
fn begins(mbid: &str) -> bool {
    let mut all = looking();
    let all = all.get_or_insert_with(HashMap::new);
    if all.contains_key(mbid) {
        return false;
    }
    all.insert(mbid.to_string(), LISTS[0]);
    true
}

/// A look of the artist asking `source` now.
fn asks(mbid: &str, source: &'static str) {
    if let Some(now) = looking().as_mut().and_then(|all| all.get_mut(mbid)) {
        *now = source;
    }
}

/// Ends a look of the artist, whatever becomes of it (a panic, a task dropped).
struct Ends(String);

impl Drop for Ends {
    fn drop(&mut self) {
        if let Some(all) = looking().as_mut() {
            all.remove(&self.0);
        }
        #[cfg(any(test, feature = "test-utils"))]
        LOOK_ENDED.notify_waiters();
    }
}

/// Tests: told as each look ends, for a test to wait on rather than on a count of short sleeps (TS01).
#[cfg(any(test, feature = "test-utils"))]
static LOOK_ENDED: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// What the last look of an artist here could not hear (F8), by MusicBrainz id: when, and each source's outcome (F1's: switched off,
/// didn't answer), in the order the look asked them; none where it heard every source.
type Unheard = HashMap<String, (i64, Vec<(&'static str, Outcome)>)>;

static UNHEARD: Mutex<Option<Unheard>> = Mutex::new(None);

fn unheard() -> std::sync::MutexGuard<'static, Option<Unheard>> {
    UNHEARD.lock().unwrap_or_else(|p| p.into_inner())
}

fn unheard_of(mbid: &str) -> Option<(i64, Vec<(&'static str, Outcome)>)> {
    unheard().as_ref()?.get(mbid).cloned()
}

/// What is kept for the artist, and whether it is due to be looked up at `now`: never, or longer ago than `FRESH_SECS`; or the last look here could not
/// hear a source (F8): one it said was switched off is read at once once it is on again (F1.6), one that did not answer after
/// `discover::LIST_RETRY_SECS` whatever is kept, not before.
pub fn kept(serve: &cratarr_served::serve::Serve, mbid: &str, now: i64) -> Result<(Option<Found>, bool)> {
    let found = serve.userdata.related_artists(mbid)?.and_then(|(_, json)| serde_json::from_str::<Found>(&json).ok());
    let old = found.as_ref().is_none_or(|f| now - f.at > FRESH_SECS);
    let due = match unheard_of(mbid) {
        Some((_, said)) if !super::references::still_said(&serve.outside(), &said, now) => true,
        Some((at, said)) if said.iter().any(|(_, o)| *o != Outcome::Off) => now - at > super::discover::LIST_RETRY_SECS,
        _ => old,
    };
    Ok((found, due))
}

/// The artist's related artists as kept, looked up now (and kept) when none are or they are old: for Discover, which
/// waits for them in its own background look (0.9.2: the masonry's artists get their tiles from here). While another
/// look of the same artist runs, what is kept (possibly nothing).
pub async fn kept_or_look(serve: &Arc<cratarr_served::serve::Serve>, name: &str, mbid: &str, by: cratarr_outside::app::outside::By) -> Result<Found> {
    let (s, key) = (serve.clone(), mbid.to_string());
    let (found, due) = cratarr_core::run::spawn_blocking(move || kept(&s, &key, cratarr_store::app::moment::now_secs())).await??;
    if !due || !begins(mbid) {
        // A1.2.3: marked as the library is now.
        let mut found = found.unwrap_or_default();
        found.artists = marked(serve, std::mem::take(&mut found.artists)).await?;
        return Ok(found);
    }
    let _ends = Ends(mbid.to_string());
    Ok(looked(serve, name, mbid, Services::new().as_ref(), by).await?.0)
}

/// Looks the artist up in the background through `lists`, unless that runs already (`looked`). The tests' (F8): an artist's open's
/// job reads it (`read_for`), never a GET (SCENARIOS-LOOKUPS LK.D4 row 15).
#[cfg(test)]
pub fn start(serve: Arc<cratarr_served::serve::Serve>, name: String, mbid: String, lists: Arc<dyn Lists>) {
    if !begins(&mbid) {
        return;
    }
    cratarr_core::run::job::background(move |job| async move {
        let by = cratarr_outside::app::outside::By::job(&serve.outside(), &job);
        let _ends = Ends(mbid.clone());
        if let Err(e) = looked(&serve, &name, &mbid, lists.as_ref(), by).await {
            tracing::info!("related artists of {name}: {e:#}");
        }
    });
}

/// A look (`look`) and what came of it: what it found kept for every account where it heard a source (one that heard none keeps
/// nothing, so what was kept stays and a later open asks again, F8); what it could not hear remembered (`unheard_of`), forgotten where
/// it heard every source.
async fn looked(serve: &Arc<cratarr_served::serve::Serve>, name: &str, mbid: &str, lists: &dyn Lists, by: cratarr_outside::app::outside::By) -> Result<(Found, Option<MbAnswer>)> {
    let (found, said, heard_mb) = look(serve, name, mbid, lists, by).await?;
    let heard = LISTS.iter().any(|l| !said.iter().any(|(s, _)| s == l));
    {
        let mut all = unheard();
        let all = all.get_or_insert_with(HashMap::new);
        if said.is_empty() {
            all.remove(mbid);
        } else {
            all.insert(mbid.to_string(), (found.at, said));
        }
    }
    if heard {
        let (ud, key, json) = (serve.userdata.clone(), mbid.to_string(), serde_json::to_string(&found)?);
        let at = found.at;
        cratarr_core::run::spawn_blocking(move || ud.set_related_artists(&key, at, &json)).await??;
    }
    Ok((found, heard_mb))
}

/// An artist's related artists and MusicBrainz's relations read (SCENARIOS-DC3 REL.8 (b), MATCH.8 (f); SCENARIOS-LOOKUPS LK.D4 row
/// 15): the artist's open's job, never a GET. A look of each MusicBrainz id it holds (`mbids`), each kept by its id (one running
/// already, Discover's, is left to it); MusicBrainz's relationships and aliases of them all kept as MusicBrainz's relations of the
/// artist (`keep_relations`) where it heard MusicBrainz for every id, "no such artist" as none; switched off, busy or unreachable,
/// they stay (silence is not "none"). Whether its relations changed.
pub async fn read_for(serve: &Arc<cratarr_served::serve::Serve>, artist: ArtistId, name: &str, mbids: &[String], lists: &dyn Lists, by: cratarr_outside::app::outside::By) -> Result<bool> {
    let mut found = Vec::new();
    let mut heard = !mbids.is_empty();
    for mbid in mbids {
        if !begins(mbid) {
            heard = false;
            continue;
        }
        let _ends = Ends(mbid.clone());
        match looked(serve, name, mbid, lists, by.clone()).await?.1 {
            Some(answer) => found.extend(cratarr_domain::relations::from_musicbrainz(name, &answer.relations, &answer.aliases)),
            None => heard = false,
        }
    }
    if !heard {
        return Ok(false);
    }
    let (cat, now) = (serve.catalogue().clone(), cratarr_store::app::moment::now_secs());
    let diff = cratarr_core::run::spawn_blocking(move || cat.keep_relations(artist, "musicbrainz", &found, now)).await??;
    for (kind, reference) in &diff.gone {
        tracing::info!(target: "artists", artist = artist.number(), "a relation MusicBrainz no longer gives went: {} {reference}", kind.as_str());
    }
    Ok(!diff.is_empty())
}

/// One MusicBrainz id's look as `artist_reads::due` sees it (`Subject::related`): when it was last kept, and when a look last could
/// not hear a source that answers now (its retry); a source said switched off then and on now is read at once (F1.6). Blocking.
pub fn look_state(serve: &cratarr_served::serve::Serve, mbid: &str, now: i64) -> Result<cratarr_domain::artist_reads::List> {
    let mut read = serve.userdata.related_artists(mbid)?.map(|(at, _)| at);
    let mut failed = None;
    if let Some((at, said)) = unheard_of(mbid) {
        if !super::references::still_said(&serve.outside(), &said, now) {
            read = None;
        } else if said.iter().any(|(_, o)| *o != Outcome::Off) {
            failed = Some(at);
        }
    }
    Ok(cratarr_domain::artist_reads::List { source: mbid.to_string(), read, failed, by_id: true })
}

/// An artist's related artists as kept, for its page (LK.D4 row 15: a GET reads what is kept and begins nothing): each MusicBrainz id's
/// look (`mbids`) joined into one list (`relations::one_list`: none twice, none of its own, `own` its keys), marked as the library is
/// now; whether a look of one runs now and the source it asks, else what the last look of the first could not hear.
pub async fn kept_answer(serve: &Arc<cratarr_served::serve::Serve>, mbids: &[String], own: &str, now: i64) -> Result<Answer> {
    let mut lists: Vec<Vec<Related>> = Vec::new();
    for mbid in mbids {
        let (ud, key) = (serve.userdata.clone(), mbid.clone());
        let kept = cratarr_core::run::spawn_blocking(move || ud.related_artists(&key)).await??.and_then(|(_, json)| serde_json::from_str::<Found>(&json).ok());
        lists.push(marked(serve, kept.map(|f| f.artists).unwrap_or_default()).await?);
    }
    let near: Vec<Vec<cratarr_domain::relations::Near>> = lists
        .iter()
        .map(|l| {
            l.iter()
                .map(|r| cratarr_domain::relations::Near {
                    keys: r.mbid.iter().map(|m| format!("mb:{}", m.to_ascii_lowercase())).chain(r.id.clone()).collect(),
                    score: r.score,
                    plays: r.id.is_some() || r.bandcamp.is_some(),
                })
                .collect()
        })
        .collect();
    let own: Vec<String> = mbids.iter().map(|m| format!("mb:{}", m.to_ascii_lowercase())).chain(std::iter::once(own.to_string())).collect();
    let mut artists: Vec<Related> = cratarr_domain::relations::one_list(&near, &own).into_iter().map(|(l, i)| lists[l][i].clone()).collect();
    artists.truncate(MOST);
    let (looking, reading, no_list) = match mbids.iter().find_map(|m| looking().as_ref().and_then(|all| all.get(m.as_str()).copied())) {
        Some(source) => (true, Some(source), None),
        None => mbids.first().map(|m| said_now(&serve.outside(), m, now)).unwrap_or_default(),
    };
    Ok(Answer { artists, read: super::references::ListRead { looking, reading, no_list } })
}

/// An artist's recommendations as their page asks for them at `now` (F8): those kept, a look begun through `lists` where due
/// (`kept`); whether a look runs (`looking`) and the source it asks now (`reading`); where none runs, what the last look could not
/// hear, and MusicBrainz where it is switched off now (`no_list`, in F1's words), in the order a look asks them.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "RelatedAnswer"))]
pub struct Answer {
    pub artists: Vec<Related>,
    #[serde(flatten)]
    pub read: super::references::ListRead,
}

#[cfg(test)]
pub async fn answer(serve: &Arc<cratarr_served::serve::Serve>, name: &str, mbid: &str, now: i64, lists: Arc<dyn Lists>) -> Result<Answer> {
    let (s, key) = (serve.clone(), mbid.to_string());
    let (found, due) = cratarr_core::run::spawn_blocking(move || kept(&s, &key, now)).await??;
    if due {
        start(serve.clone(), name.to_string(), mbid.to_string(), lists);
    }
    let (looking, reading, no_list) = said_now(&serve.outside(), mbid, now);
    let artists = marked(serve, found.map(|f| f.artists).unwrap_or_default()).await?;
    Ok(Answer { artists, read: super::references::ListRead { looking, reading, no_list } })
}

/// What the looks of the artist say at `now` (F8): whether one runs, and the source it asks now; where none runs, what the last look
/// here could not hear, and MusicBrainz where it is switched off now, in F1's words (`references::Said`), in the order a look asks them;
/// none where every source answered.
fn said_now(outside: &cratarr_outside::app::outside::Outside, mbid: &str, now: i64) -> (bool, Option<&'static str>, Option<Vec<super::references::Said>>) {
    if let Some(source) = looking().as_ref().and_then(|all| all.get(mbid).copied()) {
        return (true, Some(source), None);
    }
    let mut said = unheard_of(mbid).map(|(_, said)| said).unwrap_or_default();
    // Switched off now, whatever the last look heard (F8.1 (c)).
    if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ) {
        said.retain(|(s, _)| *s != "musicbrainz");
        said.push(("musicbrainz", Outcome::Off));
    }
    let words: Vec<super::references::Said> =
        LISTS.iter().flat_map(|l| said.iter().filter(move |(s, _)| s == l)).map(|&(s, o)| super::references::Said::of(outside, s, o, now)).collect();
    (false, None, (!words.is_empty()).then_some(words))
}

/// Related artists as the library has them now (A1.2): each the catalogue's artist holding their MusicBrainz id, with albums here;
/// else, by their name, the one library artist of it holding no MusicBrainz id (a namesake holding another id, or two of the name, is
/// no one: new to the library). Marked at every answer: a look kept a month carries no marks of its own, so an artist the library
/// gained since is marked at once.
async fn marked(serve: &Arc<cratarr_served::serve::Serve>, mut artists: Vec<Related>) -> Result<Vec<Related>> {
    let cat = serve.catalogue().clone();
    cratarr_core::run::spawn_blocking(move || -> Result<Vec<Related>> {
        for r in artists.iter_mut() {
            r.id = cat.library_artist_of(r.mbid.as_deref(), &r.name)?.map(cratarr_library::ids::artist);
        }
        Ok(artists)
    })
    .await?
}

/// ListenBrainz's similar artists: (MusicBrainz id, name, its score).
async fn lb_similar(mbid: &str, by: cratarr_outside::app::outside::By) -> Result<Vec<(String, String, f64)>> {
    #[derive(Deserialize)]
    struct Similar {
        artist_mbid: String,
        name: String,
        #[serde(default)]
        score: f64,
    }
    // For someone (an artist opened, a radio seeded), through the outside sources' gate (OS1).
    let ask = cratarr_outside::app::outside::ask(cratarr_outside::app::outside::Source::ListenBrainz, by, |c| c.get(LB_LABS).query(&[("artist_mbids", mbid), ("algorithm", LB_ALGORITHM)]));
    let list: Vec<Similar> = ask
        .await
        .context("ListenBrainz did not answer")?
        .error_for_status()?
        .json()
        .await
        .context("ListenBrainz's similar artists could not be read")?;
    Ok(list.into_iter().filter(|s| s.artist_mbid != mbid).take(SIMILAR).map(|s| (s.artist_mbid, s.name, s.score)).collect())
}

/// A related artist as MusicBrainz names them: (their MusicBrainz id, name, why).
type MbRelated = Vec<(String, String, &'static str)>;

/// MusicBrainz's artists related to an artist, each with why: the bands they play in and their members, those they
/// worked with, those who played with them, the person a performance name is and the names a person performs as (0.10:
/// kept, `works::persons_of`, so an alias is the real person); and those "is person" relations as found.
/// What MusicBrainz said of one artist (`mb_related`): its related artists, each with why; the persons its "is person" relations name
/// (`works::persons_of`); its artist relationships and aliases as read, for `relations::from_musicbrainz` (REL.1); `none` where it has
/// no such artist (asked, none: REL.2 (e)).
#[derive(Debug, Clone, Default)]
pub struct MbAnswer {
    pub related: MbRelated,
    pub persons: Vec<(String, String, String)>,
    pub relations: Vec<cratarr_domain::relations::MbRelation>,
    pub aliases: Vec<String>,
    pub none: bool,
}

async fn mb_related(mbid: &str, by: cratarr_outside::app::outside::By) -> Result<MbAnswer> {
    #[derive(Deserialize)]
    struct Artist {
        id: String,
        name: String,
    }
    #[derive(Deserialize)]
    struct Relation {
        #[serde(rename = "type", default)]
        kind: String,
        #[serde(default)]
        direction: String,
        #[serde(default)]
        ended: bool,
        artist: Option<Artist>,
    }
    #[derive(Deserialize)]
    struct Alias {
        #[serde(default)]
        name: String,
    }
    #[derive(Deserialize)]
    struct Lookup {
        #[serde(default)]
        relations: Vec<Relation>,
        #[serde(default)]
        aliases: Vec<Alias>,
    }
    let url = format!("https://musicbrainz.org/ws/2/artist/{mbid}?inc=artist-rels+aliases&fmt=json");
    let r = cratarr_outside::app::musicbrainz::get(url, by).await?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(MbAnswer { none: true, ..MbAnswer::default() });
    }
    let raw: serde_json::Value = r.error_for_status()?.json().await?;
    let persons = super::works::persons_of(mbid, &raw);
    let found: Lookup = serde_json::from_value(raw)?;
    let relations = found
        .relations
        .iter()
        .filter_map(|r| {
            let a = r.artist.as_ref()?;
            Some(cratarr_domain::relations::MbRelation { kind: r.kind.clone(), direction: r.direction.clone(), id: a.id.clone(), name: a.name.clone(), ended: r.ended })
        })
        .collect();
    let aliases = found.aliases.into_iter().map(|a| a.name).collect();
    let related = found
        .relations
        .into_iter()
        .filter_map(|r| {
            let why = match (r.kind.as_str(), r.direction.as_str()) {
                ("member of band", "backward") => "Band member",
                ("member of band", _) => "Their band",
                ("collaboration", _) => "Worked together",
                ("supporting musician" | "instrumental supporting musician" | "vocal supporting musician", _) => "Played together",
                ("subgroup", _) => "Their group",
                ("is person", "backward") => "Same person",
                ("is person", _) => "Performs as",
                _ => return None,
            };
            let a = r.artist?;
            (a.id != mbid).then_some((a.id, a.name, why))
        })
        .collect();
    Ok(MbAnswer { related, persons, relations, aliases, none: false })
}

/// An album of the artist that plays on Bandcamp, and its title: their own Bandcamp page only as MusicBrainz links it (O5), the first
/// album their account's own page lists (SCENARIOS-DC3 ENT.15: never the search box, never by their name). None with Bandcamp
/// switched off.
async fn on_bandcamp(mbid: &str, _name: &str, by: cratarr_outside::app::outside::By) -> Option<(String, String)> {
    if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::BANDCAMP) {
        return None;
    }
    let urls = super::discover::mb_artist_urls(mbid, by.clone()).await.ok()?;
    let own = urls.iter().filter_map(|u| cratarr_store::bandcamp_ids::page(u)).find(|p| reqwest::Url::parse(p).ok().and_then(|u| u.host_str().map(|h| h != "bandcamp.com")).unwrap_or(false))?;
    cratarr_outside::bandcamp::Bandcamp::get().account_albums(&own, by).await.ok()?.into_iter().next().map(|a| (a.title, a.page))
}

/// Looks up the artists related to one (`name`, `mbid`) through `lists`: ListenBrainz's and MusicBrainz's, the library's marked, the
/// new ones' Bandcamp albums found, ranked: those that play first, then the most related. Each source it asks said as it asks it, and
/// what it could not hear (F8): ListenBrainz or MusicBrainz not answering, MusicBrainz switched off (asked nothing then, nor for the
/// new ones' albums on Bandcamp, which it links), in F1's outcomes.
async fn look(serve: &Arc<cratarr_served::serve::Serve>, name: &str, mbid: &str, lists: &dyn Lists, by: cratarr_outside::app::outside::By) -> Result<(Found, Vec<(&'static str, Outcome)>, Option<MbAnswer>)> {
    let mut said: Vec<(&'static str, Outcome)> = Vec::new();
    let mut by_id: HashMap<String, Related> = HashMap::new();
    let mut add = |id: String, name: String, why: &str, score: f64| {
        let r = by_id.entry(id.clone()).or_insert_with(|| Related { name, mbid: Some(id), why: Vec::new(), id: None, number: None, picture: None, bandcamp: None, album: None, score: 0.0 });
        if !r.why.iter().any(|w| w == why) {
            r.why.push(why.to_string());
        }
        // A second source counts extra.
        r.score = if r.score > 0.0 { r.score + score + 0.5 } else { score };
    };
    asks(mbid, "listenbrainz");
    match lists.similar(mbid, by.clone()).await {
        Ok(similar) => {
            let most = similar.iter().map(|s| s.2).fold(0.0, f64::max).max(f64::EPSILON);
            for (id, n, s) in similar {
                add(id, n, "Listened alongside", s / most);
            }
        }
        Err(e) => {
            tracing::info!("related artists of {name}: ListenBrainz: {e:#}");
            said.push(("listenbrainz", Outcome::of(&e)));
        }
    }
    let musicbrainz = cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ);
    let related = if musicbrainz {
        asks(mbid, "musicbrainz");
        lists.related(mbid, by.clone()).await
    } else {
        said.push(("musicbrainz", Outcome::Off));
        Ok(Default::default())
    };
    let mut heard_mb = None;
    match related {
        Ok(answer) if musicbrainz => {
            for (id, n, why) in answer.related.iter().cloned() {
                add(id, n, why, RELATED_ON_MB);
            }
            let persons = answer.persons.clone();
            heard_mb = Some(answer);
            if !persons.is_empty() {
                let ud = serve.userdata.clone();
                if let Err(e) = cratarr_core::run::spawn_blocking(move || ud.add_persons(&persons)).await.map_err(anyhow::Error::from).and_then(|r| r) {
                    tracing::info!("related artists of {name}: who is who not kept: {e:#}");
                }
            }
        }
        // Switched off: asked nothing, heard nothing.
        Ok(_) => {}
        Err(e) => {
            tracing::info!("related artists of {name}: MusicBrainz: {e:#}");
            said.push(("musicbrainz", Outcome::of(&e)));
        }
    }
    // A18 (MATCH.6): the page's own artist left out by its id alone, never by a name ("Orb" is not The Orb, a namesake another).
    let page = Listed { name: name.to_string(), refs: vec![Held::new("musicbrainz", mbid)] };
    let mut artists: Vec<Related> = by_id
        .into_values()
        .filter(|r| !same_listed(&Listed { name: r.name.clone(), refs: r.mbid.iter().map(|m| Held::new("musicbrainz", m)).collect() }, &page))
        .collect();
    // The library's (A1.2): by their MusicBrainz id first, by name only where it can be no other.
    artists = marked(serve, artists).await?;
    // The new ones on Bandcamp, the most related first.
    artists.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
    let mut looked = 0;
    for r in artists.iter_mut().filter(|r| musicbrainz && r.id.is_none()) {
        if looked == BANDCAMP_LOOKS {
            break;
        }
        if looked == 0 && cratarr_store::app::switches::is_on(cratarr_store::app::switches::BANDCAMP) {
            asks(mbid, "bandcamp");
        }
        looked += 1;
        if let Some(id) = r.mbid.clone()
            && let Ok(Some((title, page))) = lists.album(&id, &r.name, by.clone()).await
        {
            (r.album, r.bandcamp) = (Some(title), Some(page));
        }
    }
    // Those that play first (the owner: "prioritize Bandcamp playable artists"), then the most related.
    artists.sort_by(|a, b| {
        let plays = |r: &Related| r.id.is_some() || r.bandcamp.is_some();
        plays(b).cmp(&plays(a)).then_with(|| b.score.total_cmp(&a.score)).then_with(|| a.name.cmp(&b.name))
    });
    artists.truncate(MOST);
    Ok((Found { at: cratarr_store::app::moment::now_secs(), artists }, said, heard_mb))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_look_reads_back_and_says_when_it_is_due() {
        let found = Found {
            at: cratarr_store::app::moment::now_secs(),
            artists: vec![Related {
                name: "Extrawelt".into(),
                mbid: Some("m1".into()),
                why: vec!["Listened alongside".into()],
                id: None,
                number: None,
                picture: None,
                bandcamp: Some("https://extrawelt.bandcamp.com/album/x".into()),
                album: Some("Fernweh".into()),
                score: 0.75,
            }],
        };
        let json = serde_json::to_string(&found).unwrap();
        let back: Found = serde_json::from_str(&json).unwrap();
        assert_eq!(back.artists[0].bandcamp.as_deref(), Some("https://extrawelt.bandcamp.com/album/x"));
        assert_eq!((back.artists[0].album.as_deref(), back.artists[0].score), (Some("Fernweh"), 0.75), "kept with its rank, for Discover");
        assert!(cratarr_store::app::moment::now_secs() - back.at <= FRESH_SECS, "fresh");
    }

    /// C55: About, related artists and the photo go by the artist asked for (`asked`): by id, that one, named as the catalogue
    /// names them, with their own MusicBrainz id, though another has the name; by name, the first of it. An id no artist has is
    /// no one's.
    #[test]
    fn about_and_related_go_by_id() {
        let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.attach_catalogue(Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        let cat = serve.catalogue();
        let (first, second) = (cat.artist_for("Rone").unwrap(), cat.artist_apart("Rone").unwrap());
        let (french, other) = ("00000000-0000-4000-8000-000000000301", "00000000-0000-4000-8000-000000000302");
        for (artist, mbid) in [(first, french), (second, other)] {
            assert!(cat.set_reference(&cratarr_library::ids::artist(artist), &cratarr_store::catalogue::records::Ref::new("musicbrainz", "artist", mbid), "files").unwrap());
        }
        let id = cratarr_library::ids::artist;
        let by = |asked_id: Option<&str>, name: &str| asked(&serve, asked_id, name).unwrap().map(|a| (a.id, a.name, a.mbid));
        assert_eq!(by(Some(id(second).as_str()), ""), Some((id(second), "Rone".to_string(), Some(other.to_string()))), "by id: that one");
        assert_eq!(by(None, "RONE"), Some((id(first), "RONE".to_string(), Some(french.to_string()))), "a bare name: the first");
        assert_eq!(by(Some("ar-999999"), "Rone"), None, "an id no artist has");
    }

    // ---- A1.2: related artists marked by their MusicBrainz id

    /// A serve with a catalogue, and a library artist of `name` (a had record, credited first), holding MusicBrainz id `mbid` where given.
    fn library_artist(serve: &cratarr_served::serve::Serve, name: &str, mbid: Option<&str>) -> i64 {
        let cat = serve.catalogue();
        let artist = cat.artist_apart(name).unwrap();
        let record = cat.record_for_tests(&format!("{name}'s album"), 2);
        cat.db_for_tests().execute("INSERT INTO record_artists (record, artist, position, how) VALUES (?1, ?2, 0, 'files')", rusqlite::params![record, artist]).unwrap();
        if let Some(m) = mbid {
            assert!(cat.set_reference(&cratarr_library::ids::artist(artist), &cratarr_store::catalogue::records::Ref::new("musicbrainz", "artist", m), "files").unwrap());
        }
        artist
    }

    fn serve_with_catalogue() -> Arc<cratarr_served::serve::Serve> {
        let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.attach_catalogue(Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        serve
    }

    fn related(name: &str, mbid: &str) -> Related {
        Related { name: name.into(), mbid: Some(mbid.into()), why: vec!["Listened alongside".into()], id: None, number: None, picture: None, bandcamp: None, album: None, score: 0.5 }
    }

    /// A1.2.1: a related "Mo’ Horizons" carries MusicBrainz id A7, which the library's "mo'horizons" holds: marked theirs (`id`), so
    /// not new, and Discover's "Like <seed>" skips it.
    #[tokio::test]
    async fn a_related_artist_is_the_library_artist_who_holds_their_id() {
        const A7: &str = "00000000-0000-4000-8000-000000000c07";
        let serve = serve_with_catalogue();
        let horizons = library_artist(&serve, "mo'horizons", Some(A7));
        let marks = marked(&serve, vec![related("Mo\u{2019} Horizons", A7)]).await.unwrap();
        assert_eq!(marks[0].id.as_deref(), Some(cratarr_library::ids::artist(horizons).as_str()), "theirs by the id");
    }

    /// A1.2.2: a related "Glass Harbour" with id A8 is the library's by name only where it can be no other: (a) one library "Glass
    /// Harbour" holding no MusicBrainz id: marked; (b) one holding another id: new; (c) two of the name: new.
    #[tokio::test]
    async fn a_related_artist_by_name_only_where_one_with_no_id_has_it() {
        const A8: &str = "00000000-0000-4000-8000-000000000c08";
        let serve = serve_with_catalogue();
        let one = library_artist(&serve, "Glass Harbour", None);
        assert_eq!(marked(&serve, vec![related("Glass Harbour", A8)]).await.unwrap()[0].id.as_deref(), Some(cratarr_library::ids::artist(one).as_str()), "(a)");
        let serve = serve_with_catalogue();
        library_artist(&serve, "Glass Harbour", Some("00000000-0000-4000-8000-000000000c09"));
        assert_eq!(marked(&serve, vec![related("Glass Harbour", A8)]).await.unwrap()[0].id, None, "(b) a namesake holding another id: new");
        let serve = serve_with_catalogue();
        library_artist(&serve, "Glass Harbour", None);
        library_artist(&serve, "Glass Harbour", None);
        assert_eq!(marked(&serve, vec![related("Glass Harbour", A8)]).await.unwrap()[0].id, None, "(c) two of the name: new");
    }

    /// A1.2.3: a look kept a month carries no marks of its own: each answer marks again, so an artist the library gained since is marked
    /// at once, and one kept marked who is no longer the library's is not.
    #[tokio::test]
    async fn a_kept_look_is_marked_as_the_library_is_now() {
        const SEED: &str = "00000000-0000-4000-8000-000000000c10";
        const A9: &str = "00000000-0000-4000-8000-000000000c11";
        let serve = serve_with_catalogue();
        let stale = Related { id: Some("ar-999999".into()), ..related("Paper Lantern", "00000000-0000-4000-8000-000000000c12") };
        let found = Found { at: cratarr_store::app::moment::now_secs(), artists: vec![related("Tape Club", A9), stale] };
        serve.userdata.set_related_artists(SEED, found.at, &serde_json::to_string(&found).unwrap()).unwrap();
        let club = library_artist(&serve, "Tape Club", Some(A9));
        let lists: Arc<dyn Lists> = Arc::new(Fake { asked: Default::default(), similar: || Ok(Vec::new()) });
        let answered = answer(&serve, "Seed", SEED, cratarr_store::app::moment::now_secs(), lists).await.unwrap();
        let ids: Vec<Option<String>> = answered.artists.iter().map(|a| a.id.clone()).collect();
        assert_eq!(ids, [Some(cratarr_library::ids::artist(club)), None], "marked as the library is now");
        let discover = kept_or_look(&serve, "Seed", SEED, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        assert_eq!(discover.artists[0].id, Some(cratarr_library::ids::artist(club)), "Discover's look too");
    }

    // ---- F8 (preview 1's fix batch): the recommendations say what they read, and what they could not

    /// The recommendations' sources in a test: ListenBrainz answering `similar`, MusicBrainz a collaborator, Bandcamp no album; each ask
    /// kept by its source's id.
    struct Fake {
        asked: std::sync::Mutex<Vec<&'static str>>,
        similar: fn() -> Result<Vec<(String, String, f64)>>,
    }

    impl Lists for Fake {
        fn similar<'a>(&'a self, _: &'a str, _by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Vec<(String, String, f64)>> {
            self.asked.lock().unwrap().push("listenbrainz");
            let answer = (self.similar)();
            Box::pin(async move { answer })
        }

        fn related<'a>(&'a self, _: &'a str, _by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, MbAnswer> {
            self.asked.lock().unwrap().push("musicbrainz");
            let related = vec![("00000000-0000-4000-8000-000000000812".to_string(), "Salt Meridian".to_string(), "Worked together")];
            Box::pin(async move { Ok(MbAnswer { related, ..MbAnswer::default() }) })
        }

        fn album<'a>(&'a self, _: &'a str, _: &'a str, _by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Option<(String, String)>> {
            self.asked.lock().unwrap().push("bandcamp");
            Box::pin(async { Ok(None) })
        }
    }

    fn fake(similar: fn() -> Result<Vec<(String, String, f64)>>) -> Arc<Fake> {
        Arc::new(Fake { asked: Default::default(), similar })
    }

    /// The recommendations asked at `now` once no look runs: each look's end waited for (`LOOK_ENDED`), not a count of short
    /// sleeps that a busy machine outlasts (TS01, `app::related`'s timing); a test fails rather than waits for good.
    async fn ended(serve: &Arc<cratarr_served::serve::Serve>, name: &str, mbid: &str, now: i64, lists: &Arc<Fake>) -> Answer {
        loop {
            // Listening before asking, so a look that ends meanwhile is heard.
            let ending = super::LOOK_ENDED.notified();
            tokio::pin!(ending);
            ending.as_mut().enable();
            let a = answer(serve, name, mbid, now, lists.clone()).await.unwrap();
            if !a.read.looking {
                return a;
            }
            tokio::time::timeout(std::time::Duration::from_secs(30), ending).await.expect("still looking");
        }
    }

    /// F8.1 (c), as corrected (the recommendations read ListenBrainz and MusicBrainz, never Last.fm): while a look runs
    /// they say so, naming the source it asks first; MusicBrainz switched off, a look asks it nothing (nor for the new artists' albums on
    /// Bandcamp, which MusicBrainz links), still reads ListenBrainz, and they say MusicBrainz is switched off, in F1's words; switched on
    /// again, a look at once that asks it. A look that heard no source (ListenBrainz's connection reset, MusicBrainz off) keeps nothing
    /// and names both; a later open within the retry time asks nothing, one after it asks again.
    #[tokio::test]
    async fn the_recommendations_say_what_they_read_and_what_is_off() {
        use cratarr_store::{app::switches::MUSICBRAINZ, app::switches::set_for_tests};
        let _state = super::super::references::TestState::set().await;
        set_for_tests(MUSICBRAINZ, false);
        let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.attach_catalogue(Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        let (mbid, t) = ("00000000-0000-4000-8000-000000000810", cratarr_store::app::moment::now_secs());
        let lists = fake(|| Ok(vec![("00000000-0000-4000-8000-000000000811".into(), "Glass Harbour".into(), 0.9)]));
        let first = answer(&serve, "Kite Theory", mbid, t, lists.clone()).await.unwrap();
        assert_eq!((first.read.looking, first.read.reading, first.read.no_list.clone()), (true, Some("listenbrainz"), None), "a look runs, asking ListenBrainz first");
        let off = ended(&serve, "Kite Theory", mbid, t, &lists).await;
        assert_eq!(off.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Glass Harbour"], "ListenBrainz still read");
        let shown = serde_json::to_value(&off).unwrap();
        assert_eq!(shown["no_list"], serde_json::json!([{ "source": "musicbrainz", "said": "off" }]), "{shown}");
        assert!(shown.get("reading").is_none() && shown["looking"] == false, "{shown}");
        assert_eq!(*lists.asked.lock().unwrap(), ["listenbrainz"], "MusicBrainz asked nothing, nor Bandcamp through its links");
        assert!(!answer(&serve, "Kite Theory", mbid, t + 60, lists.clone()).await.unwrap().read.looking, "not looked again while it stays off");
        // Switched on again: a look at once, MusicBrainz asked.
        set_for_tests(MUSICBRAINZ, true);
        assert!(answer(&serve, "Kite Theory", mbid, t + 60, lists.clone()).await.unwrap().read.looking, "read at once");
        let on = ended(&serve, "Kite Theory", mbid, t + 60, &lists).await;
        assert_eq!(on.read.no_list, None, "every source answered");
        let mut names: Vec<&str> = on.artists.iter().map(|a| a.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["Glass Harbour", "Salt Meridian"]);
        assert_eq!(*lists.asked.lock().unwrap(), ["listenbrainz", "listenbrainz", "musicbrainz", "bandcamp", "bandcamp"]);
        // A look that heard no source: nothing kept, both named; asked again only after the retry time.
        set_for_tests(MUSICBRAINZ, false);
        let unheard = "00000000-0000-4000-8000-000000000813";
        let reset = fake(|| Err(anyhow::anyhow!("error sending request: Connection reset by peer (os error 104)")));
        assert!(answer(&serve, "Paper Lantern", unheard, t, reset.clone()).await.unwrap().read.looking);
        let none = ended(&serve, "Paper Lantern", unheard, t, &reset).await;
        assert!(none.artists.is_empty());
        assert_eq!(
            serde_json::to_value(&none).unwrap()["no_list"],
            serde_json::json!([{ "source": "listenbrainz", "said": "unanswered" }, { "source": "musicbrainz", "said": "off" }])
        );
        assert!(serve.userdata.related_artists(unheard).unwrap().is_none(), "nothing kept");
        assert!(!answer(&serve, "Paper Lantern", unheard, t + 60, reset.clone()).await.unwrap().read.looking, "not asked again within the retry time");
        let retry = super::super::discover::LIST_RETRY_SECS;
        assert!(answer(&serve, "Paper Lantern", unheard, t + retry + 60, reset.clone()).await.unwrap().read.looking, "a later open asks again");
        ended(&serve, "Paper Lantern", unheard, t + 60, &reset).await;
        assert_eq!(*reset.asked.lock().unwrap(), ["listenbrainz", "listenbrainz"]);
    }
}
