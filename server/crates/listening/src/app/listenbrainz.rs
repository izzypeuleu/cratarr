//! Listening history from ListenBrainz (decision 0064, amended 2026-10-23: the owner chose Jellyfin's history to fill
//! the log; Jellyfin kept none, and its ListenBrainz plugin sent every listen there). An account's listens are read
//! from ListenBrainz's public API (no token: a user's listens are public), each matched to a song of Cratarr's library
//! and logged as heard: finished, not counted (the plays they were reached the counts by Jellyfin's import already),
//! context `listenbrainz`. A listen's own id (its time and recording) makes an import safe to run again. One import
//! (decision 0067): found by the shared matcher (`app::import`), previewed before, undone as a whole (by its context).
//! It goes in by the one routine for listens (`import::into_history`): one the history has from anywhere is not added
//! twice, and that includes every listen Cratarr itself sent to ListenBrainz.

use cratarr_domain::ids::AccountId;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use serde::Deserialize;

use super::{import::into_history, import::Listened};
use cratarr_store::{app::import::Matcher, app::import::Tally, app::import::Track};
use cratarr_store::userdata::ImportKey;

const API: &str = "https://api.listenbrainz.org/1/user";
/// ListenBrainz's feedback of a user, where its Last.fm import puts Last.fm's loves (SCENARIOS-LF LF.8).
const FEEDBACK: &str = "https://api.listenbrainz.org/1/feedback/user";
/// The import's source, for the stars its loves set (LF.8, Q-LF-b): an import's own, its undo takes them back.
const SOURCE: &str = "listenbrainz";
/// ListenBrainz's largest page.
const PAGE: usize = 1000;

/// One listen as ListenBrainz keeps it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Listen {
    pub at: i64,
    pub msid: String,
    /// MusicBrainz's recording, where ListenBrainz mapped the listen to one.
    pub recording: Option<String>,
    pub artist: String,
    pub title: String,
    pub release: Option<String>,
    pub duration_ms: Option<i64>,
    /// The player it was heard on ("Jellyfin").
    pub player: Option<String>,
}

#[derive(Deserialize)]
struct Page {
    payload: Payload,
}

#[derive(Deserialize)]
struct Payload {
    listens: Vec<Raw>,
}

#[derive(Deserialize)]
struct Raw {
    listened_at: i64,
    #[serde(default)]
    recording_msid: String,
    track_metadata: Meta,
}

#[derive(Deserialize)]
struct Meta {
    #[serde(default)]
    artist_name: String,
    #[serde(default)]
    track_name: String,
    release_name: Option<String>,
    mbid_mapping: Option<Mapping>,
    additional_info: Option<Info>,
}

#[derive(Deserialize)]
struct Mapping {
    recording_mbid: Option<String>,
}

#[derive(Deserialize)]
struct Info {
    duration_ms: Option<i64>,
    media_player: Option<String>,
    recording_mbid: Option<String>,
}

/// Every listen of a ListenBrainz user, newest first, a page at a time, each page kept in `spool` as it comes; one that
/// holds a read stopped before goes on from its oldest (0.9.7). `progress` says how many so far.
async fn fetch(user: &str, progress: &super::lastfm::Progress, spool: &mut super::resume::Spool<Listen>, by: cratarr_outside::app::outside::By) -> Result<Vec<Listen>> {
    let mut out = Vec::new();
    let mut before: Option<i64> = spool.items.iter().map(|l| l.at).min();
    loop {
        let mut url = reqwest::Url::parse(API)?;
        url.path_segments_mut().map_err(|()| anyhow::anyhow!("no path"))?.extend([user, "listens"]);
        url.query_pairs_mut().append_pair("count", &PAGE.to_string());
        if let Some(ts) = before {
            url.query_pairs_mut().append_pair("max_ts", &ts.to_string());
        }
        let page: Page = cratarr_outside::app::outside::ask(cratarr_outside::app::outside::Source::ListenBrainzAccount, by.clone(), |c| c.get(url)).await?.error_for_status().context("ListenBrainz did not answer")?.json().await?;
        let n = page.payload.listens.len();
        let from = out.len();
        for r in page.payload.listens {
            let m = r.track_metadata;
            let info = m.additional_info.unwrap_or(Info { duration_ms: None, media_player: None, recording_mbid: None });
            out.push(Listen {
                at: r.listened_at,
                msid: r.recording_msid,
                recording: m.mbid_mapping.and_then(|x| x.recording_mbid).or(info.recording_mbid).filter(|x| !x.is_empty()),
                artist: m.artist_name,
                title: m.track_name,
                release: m.release_name.filter(|x| !x.is_empty()),
                duration_ms: info.duration_ms.filter(|d| *d > 0),
                player: info.media_player.filter(|x| !x.is_empty()),
            });
        }
        spool.add(out[from..].iter().cloned())?;
        progress("Reading listens", (spool.items.len()) as u64, None);
        // The next page: listens before the oldest so far (two at one second are rare; one may be missed then).
        match out.last() {
            Some(last) if n == PAGE => before = Some(last.at),
            _ => return Ok(spool.items.clone()),
        }
    }
}

/// A loved track as ListenBrainz's feedback keeps it (LF.8): when, its recording where it has one, its names where it sent them.
#[derive(Debug, Clone, PartialEq)]
pub struct Love {
    pub at: i64,
    pub recording: Option<String>,
    pub artist: String,
    pub title: String,
    pub release: Option<String>,
}

/// A page of ListenBrainz's feedback as loves (LF.8): a loved one (score 1) by its recording or its names; a hated one, or one
/// with nothing to find it by, left out.
fn loves_of(page: &serde_json::Value) -> Vec<Love> {
    let rows = page["feedback"].as_array().map(Vec::as_slice).unwrap_or_default();
    rows.iter()
        .filter(|f| f["score"].as_i64() == Some(1))
        .filter_map(|f| {
            let m = &f["track_metadata"];
            let name = |k: &str| m[k].as_str().unwrap_or_default().to_string();
            let love = Love {
                at: f["created"].as_i64().unwrap_or_default(),
                recording: f["recording_mbid"].as_str().filter(|r| !r.is_empty()).map(str::to_string),
                artist: name("artist_name"),
                title: name("track_name"),
                release: m["release_name"].as_str().filter(|r| !r.is_empty()).map(str::to_string),
            };
            (love.recording.is_some() || (!love.artist.is_empty() && !love.title.is_empty())).then_some(love)
        })
        .collect()
}

/// Every track a ListenBrainz user loved (LF.8), a page at a time.
async fn fetch_loves(user: &str, progress: &super::lastfm::Progress, by: cratarr_outside::app::outside::By) -> Result<Vec<Love>> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    loop {
        let mut url = reqwest::Url::parse(FEEDBACK)?;
        url.path_segments_mut().map_err(|()| anyhow::anyhow!("no path"))?.extend([user, "get-feedback"]);
        url.query_pairs_mut()
            .append_pair("score", "1")
            .append_pair("count", &PAGE.to_string())
            .append_pair("offset", &offset.to_string())
            .append_pair("metadata", "true");
        let page: serde_json::Value = cratarr_outside::app::outside::ask(cratarr_outside::app::outside::Source::ListenBrainzAccount, by.clone(), |c| c.get(url)).await?.error_for_status().context("ListenBrainz did not answer")?.json().await?;
        let n = page["feedback"].as_array().map_or(0, Vec::len);
        out.extend(loves_of(&page));
        progress("Reading loved tracks", out.len() as u64, None);
        if n < PAGE {
            return Ok(out);
        }
        offset += n;
    }
}

/// A love's track, for the matcher.
fn love_track(l: &Love) -> Track<'_> {
    Track { recording: l.recording.as_deref(), artist: &l.artist, title: &l.title, album: l.release.as_deref(), length_secs: None }
}

/// Loves as `account`'s stars, the import's own (LF.8, Q-LF-b), through the one routine Last.fm's import uses; written unless
/// `preview`. Blocking.
fn loves_in(serve: &cratarr_served::serve::Serve, songs: &Matcher, account: &str, user: &str, loves: &[Love], preview: bool) -> Result<Tally> {
    let key = ImportKey { account: &AccountId::from_raw(account) /* I2: listening next */, source: SOURCE, server_user: user };
    let loved: Vec<(Track<'_>, i64)> = loves.iter().map(|l| (love_track(l), l.at)).collect();
    super::lastfm::loves_into_stars(serve, songs, key, &loved, false, preview)
}

/// The stars `user`'s loves set taken back where they are still as the import set them (LF.8): how many.
pub fn undo_loves(serve: &cratarr_served::serve::Serve, account: &str, user: &str) -> Result<usize> {
    Ok(serve.userdata.undo_import(ImportKey { account: &AccountId::from_raw(account) /* I2: listening next */, source: SOURCE, server_user: user }, |_| None)?.unstarred)
}

/// What a ListenBrainz import brings (LF.8): its listens (as before, at the top level), and its loved tracks as favourites.
#[derive(Debug, Default, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "ListenBrainzBrought"))]
#[cfg_attr(test, ts(export))]
pub struct Brought {
    #[serde(flatten)]
    pub listens: Tally,
    pub loved: Tally,
}

/// A listen's track, for the matcher.
fn track(l: &Listen) -> Track<'_> {
    Track {
        recording: l.recording.as_deref(),
        artist: &l.artist,
        title: &l.title,
        album: l.release.as_deref(),
        length_secs: l.duration_ms.map(|d| d as f64 / 1000.0),
    }
}

/// The history's own id for a listen: its time and ListenBrainz's id for it (safe to import again).
fn event(l: &Listen) -> String {
    format!("{CONTEXT}:{}:{}", l.at, l.msid)
}

/// What the history calls an imported listen's context: how its undo finds it.
const CONTEXT: &str = "listenbrainz";

/// The listens through the one routine for listens (decision 0067): what they bring to `account`'s history, written
/// unless `preview`. Blocking.
fn into_log(serve: &cratarr_served::serve::Serve, songs: &Matcher, account: &str, listens: &[Listen], preview: bool) -> Result<Tally> {
    let listened: Vec<Listened> = listens.iter().map(|l| Listened { track: track(l), at: l.at, event: event(l), player: l.player.as_deref() }).collect();
    into_history(serve, songs, account, CONTEXT, "ListenBrainz", &listened, preview)
}

/// What importing a ListenBrainz user's listens into `account`'s history would bring (decision 0067): nothing written.
pub async fn preview(serve: &Arc<cratarr_served::serve::Serve>, account: &AccountId, user: &str, progress: &super::lastfm::Progress, by: cratarr_outside::app::outside::By) -> Result<Brought> {
    let dir = serve.data_dir.clone().context("the history needs Cratarr's data folder")?;
    let loves = fetch_loves(user, progress, by.clone()).await?;
    // Its read kept too: an import after it goes on from there.
    let mut spool = super::resume::Spool::<Listen>::open(Path::new(&dir), CONTEXT, account.as_str(), user);
    let listens = fetch(user, progress, &mut spool, by).await?;
    // Read whole: the import after it reads again (and the new listens with it).
    spool.finish();
    progress("Matching", 0, None);
    let (serve, account, user) = (serve.clone(), account.to_string(), user.to_string());
    cratarr_core::run::spawn_blocking(move || -> Result<Brought> {
        let songs = Matcher::read(&Path::new(&dir).join("library.sqlite"))?;
        Ok(Brought { listens: into_log(&serve, &songs, &account, &listens, true)?, loved: loves_in(&serve, &songs, &account, &user, &loves, true)? })
    })
    .await?
}

/// Takes out every listen imported from ListenBrainz into `account`'s history (decision 0067): how many.
pub fn undo(serve: &cratarr_served::serve::Serve, account: &str) -> Result<usize> {
    serve.userdata.forget_heard(&AccountId::from_raw(account) /* I2: listening next */, CONTEXT)
}

/// Imports a ListenBrainz user's listens into `account`'s history (decisions 0064 and 0067): what it brought. Blocking
/// parts run apart.
pub async fn import(serve: &Arc<cratarr_served::serve::Serve>, account: &str, user: &str, progress: &super::lastfm::Progress, by: cratarr_outside::app::outside::By) -> Result<Brought> {
    let dir = serve.data_dir.clone().context("the history needs Cratarr's data folder")?;
    let loves = fetch_loves(user, progress, by.clone()).await?;
    let mut spool = super::resume::Spool::<Listen>::open(Path::new(&dir), CONTEXT, account, user);
    // Stopped part of the way (0.9.7): the listens read so far go in now, and the next import goes on from there.
    let (listens, stopped) = match fetch(user, progress, &mut spool, by).await {
        Ok(listens) => (listens, None),
        Err(e) => (spool.items.clone(), Some(e)),
    };
    if stopped.is_none() {
        spool.finish();
    }
    progress("Matching", 0, None);
    let (serve, account, user) = (serve.clone(), account.to_string(), user.to_string());
    let tally = cratarr_core::run::spawn_blocking(move || -> Result<Brought> {
        let songs = Matcher::read(&Path::new(&dir).join("library.sqlite"))?;
        Ok(Brought { listens: into_log(&serve, &songs, &account, &listens, false)?, loved: loves_in(&serve, &songs, &account, &user, &loves, false)? })
    })
    .await?;
    match stopped {
        None => tally,
        Some(e) => {
            let n = listens_in(&tally);
            Err(e.context(format!("the {n} listens read before it stopped are in; the next import goes on from where it stopped")))
        }
    }
}

/// How many of an import's listens were found in the library (what went in).
fn listens_in(t: &Result<Brought>) -> u64 {
    t.as_ref().map_or(0, |t| t.listens.found as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratarr_store::{catalogue::Catalogue, catalogue::FolderRules, catalogue::ServedRow};
    use cratarr_domain::list_values::Rules;
    use cratarr_store::serve::library::FolderRows;
    use cratarr_store::userdata::Heard;

    /// One song served, Hunter by Björk; its id and a matcher that knows it.
    fn one_song(name: &str) -> (std::path::PathBuf, Arc<cratarr_served::serve::Serve>, String, Matcher) {
        let d = std::env::temp_dir().join(format!("cratarr-listenbrainz-{name}-{}", std::process::id()));
        let file = "Björk/Homogenic (1997)/01 Hunter.mp3";
        std::fs::create_dir_all(d.join(file).parent().unwrap()).unwrap();
        std::fs::write(d.join(file), file).unwrap();
        let cat = Arc::new(Catalogue::open(None, vec![d.clone()]).unwrap());
        cat.walk_all();
        cat.pretend_read_for_tests();
        cat.identify().unwrap();
        let track = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), file).unwrap();
        let serve = cratarr_served::serve::Serve::open(None, Rules::default(), &|_| None).unwrap();
        serve.attach_catalogue(cat);
        let tags = [("title", "Hunter"), ("artist", "Björk"), ("albumartist", "Björk"), ("album", "Homogenic"), ("date", "1997"), ("tracknumber", "1")];
        let row = ServedRow { rel: file.into(), track: Some(track), size: 1, mtime: 1, tags: tags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..ServedRow::default() };
        serve.library.refresh(&[FolderRows { folder: cratarr_domain::ids::FolderKey::of_row(0), root: d.display().to_string(), rows: vec![row] }], &FolderRules::default()).unwrap();
        let song = cratarr_rules::ids::song(track);
        let mut songs = Matcher::default();
        songs.add(&song, "Hunter", Some("Björk"), "Homogenic", None, Some(250.0));
        (d, serve, song, songs)
    }

    fn listen(at: i64, msid: &str, player: Option<&str>) -> Listen {
        Listen { at, msid: msid.into(), recording: None, artist: "Björk".into(), title: "Hunter".into(), release: None, duration_ms: Some(250_000), player: player.map(Into::into) }
    }

    fn love(at: i64, recording: Option<&str>, artist: &str, title: &str, release: Option<&str>) -> Love {
        Love { at, recording: recording.map(Into::into), artist: artist.into(), title: title.into(), release: release.map(Into::into) }
    }

    /// SCENARIOS-LF LF.8, Q-LF-b: ListenBrainz's loved feedback (where its own Last.fm import puts Last.fm's loves) read as loves:
    /// a hated one, and one with nothing to find it by, left out.
    #[test]
    fn loved_feedback_is_read_as_loves() {
        let page = serde_json::json!({ "feedback": [
            { "created": 1_000, "recording_mbid": "rec-1", "recording_msid": null, "score": 1,
              "track_metadata": { "artist_name": "A", "track_name": "T", "release_name": "R" } },
            { "created": 2_000, "recording_mbid": "rec-2", "score": 1, "track_metadata": null },
            { "created": 3_000, "recording_mbid": "rec-3", "score": -1, "track_metadata": null },
            { "created": 4_000, "recording_mbid": null, "recording_msid": "msid-x", "score": 1, "track_metadata": null },
        ], "count": 4, "offset": 0, "total_count": 4 });
        assert_eq!(loves_of(&page), [love(1_000, Some("rec-1"), "A", "T", Some("R")), love(2_000, Some("rec-2"), "", "", None)]);
        assert!(loves_of(&serde_json::json!({})).is_empty());
        let t = love_track(&loves_of(&page)[0]).recording.map(str::to_string);
        assert_eq!(t.as_deref(), Some("rec-1"));
    }

    /// LF.8: loves become the import's stars, through the one routine Last.fm's import uses, under ListenBrainz's own source; a
    /// preview stars nothing; the undo takes them back.
    #[test]
    fn loved_feedback_becomes_the_imports_stars() {
        let (d, serve, song, songs) = one_song("loves");
        let loves = [love(5_000, None, "Björk", "Hunter", None), love(6_000, None, "Nobody", "Missing", None)];
        let said = loves_in(&serve, &songs, "me", "lb-user", &loves, true).unwrap();
        assert_eq!((said.items, said.found), (2, 1));
        assert!(serve.userdata.starred(&AccountId::from_raw("me"), cratarr_store::userdata::Kind::Song).unwrap().is_empty(), "a preview stars nothing");
        loves_in(&serve, &songs, "me", "lb-user", &loves, false).unwrap();
        assert_eq!(serve.userdata.starred(&AccountId::from_raw("me"), cratarr_store::userdata::Kind::Song).unwrap(), [song.clone()]);
        assert_eq!(undo_loves(&serve, "me", "lb-user").unwrap(), 1);
        assert!(serve.userdata.starred(&AccountId::from_raw("me"), cratarr_store::userdata::Kind::Song).unwrap().is_empty());
        assert_eq!(SOURCE, "listenbrainz");
        let one = ["loves_into", "_stars("].concat();
        assert_eq!(cratarr_test_utils::code::production(include_str!("listenbrainz.rs")).matches(one.as_str()).count(), 1, "ListenBrainz's loves through it");
        assert_eq!(cratarr_test_utils::code::production(include_str!("lastfm.rs")).matches(one.as_str()).count(), 2, "its home, and Last.fm's loves through it");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_listen_cratarr_sent_comes_back_as_the_play_it_was_not_a_second_one() {
        let (d, serve, song, songs) = one_song("sent");
        let (pid, album, artists) = serve.library.play_targets(&song).unwrap().unwrap();
        // A live play: no event of ListenBrainz's to know it by, as `plays` is unique on nothing else.
        serve.userdata.record(&AccountId::from_raw("me"), (&song, &pid), &album, &artists, &Heard { event: Some("the-players-own".into()), ..Heard::counted(1_000) }).unwrap();
        let back = [listen(1_000, "m1", Some("Cratarr"))];
        let said = into_log(&serve, &songs, "me", &back, true).unwrap();
        assert_eq!((said.found, said.new), (1, 0), "the preview says it is there");
        let brought = into_log(&serve, &songs, "me", &back, false).unwrap();
        assert_eq!((brought.found, brought.new), (1, 0));
        let log = serve.userdata.heard_since(&AccountId::from_raw("me"), 0).unwrap();
        assert_eq!(log.len(), 1, "one row, Insights' plays and the taste as they were");
        assert_eq!(undo(&serve, "me").unwrap(), 0, "and nothing an Undo would take");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_listen_the_history_has_not_comes_in_once_however_often_it_is_imported() {
        let (d, serve, _, songs) = one_song("new");
        let old = [listen(1_000, "m1", Some("Jellyfin")), listen(9_000, "m2", None)];
        assert_eq!(into_log(&serve, &songs, "me", &old, true).unwrap().new, 2, "a preview writes nothing");
        assert!(serve.userdata.heard_since(&AccountId::from_raw("me"), 0).unwrap().is_empty());
        assert_eq!(into_log(&serve, &songs, "me", &old, false).unwrap().new, 2);
        assert_eq!(into_log(&serve, &songs, "me", &old, true).unwrap().new, 0, "run again it brings nothing");
        assert_eq!(into_log(&serve, &songs, "me", &old, false).unwrap().new, 0);
        let log = serve.userdata.heard_since(&AccountId::from_raw("me"), 0).unwrap();
        assert_eq!(log.iter().map(|l| (l.at, l.counted, l.context.as_deref())).collect::<Vec<_>>(), [(1_000, false, Some(CONTEXT)), (9_000, false, Some(CONTEXT))], "finished, not counted, its context how its Undo finds it");
        assert_eq!(undo(&serve, "me").unwrap(), 2);
        std::fs::remove_dir_all(&d).ok();
    }
}
