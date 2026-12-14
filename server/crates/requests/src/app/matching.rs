//! An album matched with a MusicBrainz release (0.9.7, the owner: as Picard does): its own release where its files name
//! one, else the releases MusicBrainz finds by its name and artist, each scored on its tracks: as many, each found by its
//! title with the closest length. Certain where every track is within `release_match::CERTAIN_SECS` and every title its
//! own; likely where every track is found and most lengths are close. What a match gives: the album artist, the release's and the tracks'
//! MusicBrainz ids (`fixes`: written only when an administrator applies them). Matching asks MusicBrainz a few times an
//! album, so it runs as a task, each album's result kept (`UserData::album_match`) and asked again after `AGAIN`. What it decides
//! is the pure core's (SCENARIOS-S3 SE4: `cratarr_domain::release_match`); here it asks, reads and keeps.

use std::sync::Arc;

use anyhow::{Context, Result};

use cratarr_base::app::fixes_base::Fix;
use cratarr_records::{app::references_door::Listing, app::references_door::References};
use cratarr_store::catalogue::identity::Ref;
use cratarr_domain::facts::RefTrack;
use cratarr_domain::release_match::Match;
use cratarr_domain::release_match as decide;

/// The job's kind, as the runner's table names it (`runner::kinds`: Activity calls it "Matching").
pub const KIND: &str = "matching";
/// Of the releases a search finds, how many are read (each a request).
const CANDIDATES: usize = 3;
/// A match is looked for again after this long.
const AGAIN: i64 = 30 * 86_400;

/// A release as matching reads it: what the decision scores (`release_match::Release`), and its list as a reference keeps it
/// (`reference_tracks`): MusicBrainz's own titles, lengths to the ms, recordings, each at its medium and place. A match keeps none
/// of the list, only its files' names.
#[derive(Debug, Clone)]
struct Release {
    scored: decide::Release,
    list: Vec<RefTrack>,
}

/// A release as the door read it (`references_door::Listing`): its list, and what it says of itself besides.
fn release_of(id: &str, l: Listing) -> Release {
    let about = l.about.unwrap_or_default();
    let tracks = l.tracks.iter().enumerate().map(|(i, t)| (t.title.clone(), t.length_ms.map(|ms| (ms + 500) / 1000), t.recording.clone().unwrap_or_default(), about.by.get(i).cloned().flatten())).collect();
    let scored = decide::Release { id: id.to_string(), group: about.group, title: about.title, artist: about.artist, artist_id: about.artist_id, year: about.year, format: about.format, tracks };
    Release { scored, list: l.tracks }
}

/// A MusicBrainz release read through the door (CU15.3): none where MusicBrainz has no such release.
async fn read(door: &dyn References, release: &str, by: cratarr_outside::app::outside::By) -> Result<Option<Release>> {
    Ok(door.tracklist(Ref::new("musicbrainz", "release", release), by).await?.map(|l| release_of(release, l)))
}

/// What `find` found: the match, the release's own list, and whether the files name that release.
pub(crate) type Found = (Match, Vec<RefTrack>, bool);

/// An album's best match: its own release where its files name one, else the best of what a search by its name and
/// artist finds (certain before likely, the first found among equals). Its files read from the library; asked through the door.
async fn find(served: &std::sync::Arc<cratarr_served::serve::Serve>, door: Arc<dyn References>, album: &str, by: cratarr_outside::app::outside::By) -> Result<Option<Found>> {
    let (s, a) = (served.clone(), album.to_string());
    let (tracks, release, artist, name) = cratarr_core::run::spawn_blocking(move || cratarr_base::app::renumber_base::tracks_of_in(&s, &a)).await??;
    let files: Vec<(String, String, i64)> = tracks.iter().map(|t| (t.file.clone(), t.title.clone(), i64::from(t.secs))).collect();
    find_in(door.as_ref(), &files, release.as_deref(), &artist, &name, by).await
}

/// `find` for these files (file name, title, length s): the release they name read through the door, else MusicBrainz's search by
/// the album's `name` and `artist` through the door, its candidates (a score of `release_match::LEAST_SCORE` and the files' count of tracks, the
/// first `CANDIDATES`) each read through it and scored (CU15.3). Nothing asked of MusicBrainz but through the door.
async fn find_in(door: &dyn References, files: &[(String, String, i64)], release: Option<&str>, artist: &str, name: &str, by: cratarr_outside::app::outside::By) -> Result<Option<Found>> {
    if let Some(r) = release {
        let read = read(door, r, by).await?.with_context(|| format!("MusicBrainz has no release {r}"))?;
        return Ok(decide::score(files, &read.scored).map(|m| (m, read.list, true)));
    }
    let ids: Vec<String> = door
        .find(artist, name, by.clone())
        .await?
        .into_iter()
        .filter(|c| decide::candidate(c.score, c.tracks, files.len()))
        .map(|c| c.id)
        .take(CANDIDATES)
        .collect();
    let mut best: Option<Found> = None;
    // How many editions fit with every track within a few seconds (the words' "several fit").
    let mut fits = 0;
    for id in ids {
        let Some(read) = read(door, &id, by.clone()).await? else { continue };
        let Some(m) = decide::score(files, &read.scored) else { continue };
        fits += m.fits;
        if decide::better(&m, best.as_ref().map(|(b, ..)| b)) {
            let certain = m.certain;
            best = Some((m, read.list, false));
            if certain {
                break;
            }
        }
    }
    Ok(best.map(|(m, list, named)| (decide::settled(m, fits, files), list, named)))
}

/// How the matching task finds an album's match through the door (`find`; the tests' stand in for it, V6).
type Finder = fn(std::sync::Arc<cratarr_served::serve::Serve>, Arc<dyn References>, String, cratarr_outside::app::outside::By) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<Found>>> + Send>>;

/// Whether a matching failed because MusicBrainz refused it (asked Cratarr to wait, out of reach), not an answer. Switched off is no
/// refusal (SCENARIOS-S2.7): nothing is kept of it, so switched on again it is asked at once.
fn refused_by_musicbrainz(e: &anyhow::Error) -> bool {
    cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ) && matches!(cratarr_outside::app::turn::class(e), cratarr_domain::failures::Failure::Away(_) | cratarr_domain::failures::Failure::Paused { .. })
}

/// Where a refused matching of an album is kept (SCENARIOS-S2.4).
pub fn refusal_key(album: &str) -> String {
    format!("matching:{album}")
}

/// The matches of these albums as kept; those never matched, or matched long ago, matched in a task (one at a time for
/// the account), each kept as it is found. One album (an intake card, a one-album fix) is a page's question (V6); a whole finding's
/// list goes behind the pages, as the background reads do, and stops at "Pause background reading" (U8). Blocking parts apart.
pub async fn kept_or_find(served: &std::sync::Arc<cratarr_served::serve::Serve>, albums: Vec<String>, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<(String, Match)>> {
    kept_or_find_by(served, albums, |served, door, album, by| Box::pin(async move { find(&served, door, &album, by).await }), acting).await
}

/// Tests (SCENARIOS-S2.4): `kept_or_find`, each album's match found by `finder`.
#[cfg(test)]
pub(crate) async fn kept_or_find_for_tests(served: &std::sync::Arc<cratarr_served::serve::Serve>, albums: Vec<String>, finder: Finder, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<(String, Match)>> {
    kept_or_find_by(served, albums, finder, acting).await
}

/// `kept_or_find`, each album's match found by `finder`.
async fn kept_or_find_by(served: &std::sync::Arc<cratarr_served::serve::Serve>, albums: Vec<String>, finder: Finder, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<(String, Match)>> {
    let ud = served.userdata.clone();
    let wanted = albums.clone();
    // Each album's match as kept, and its matching refused lately (SCENARIOS-S2.4: it waits its backoff, as a refused read does).
    type Kept = std::collections::HashMap<String, (i64, Option<String>)>;
    type Refusals = std::collections::HashMap<String, (i64, u32)>;
    let (kept, refused) = cratarr_core::run::spawn_blocking(move || -> Result<(Kept, Refusals)> {
        let refused: Refusals = wanted.iter().filter_map(|a| Some((a.clone(), ud.refusal(&refusal_key(a)).ok()??))).collect();
        Ok((ud.album_matches(&wanted)?, refused))
    })
    .await??;
    let now = cratarr_store::app::moment::now_secs();
    let waits = |a: &str| cratarr_domain::event_reads::waits(refused.get(a).map(|&(at, times)| cratarr_domain::event_reads::Refused { at, times }), now);
    let due: Vec<String> = albums.iter().filter(|a| kept.get(a.as_str()).is_none_or(|(at, _)| now - at >= AGAIN) && !waits(a)).cloned().collect();
    // MusicBrainz switched off: no matching begins, and nothing is kept of it (SCENARIOS-S2.7: a switch is no refusal).
    if !due.is_empty()
        && cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ)
        && let Some(account) = served.account_for(acting)
    {
        let (ud, served) = (served.userdata.clone(), served.clone());
        // One running for the account already: it is left to finish (asked again later, it takes the rest).
        // A page started it: one album's questions (an intake card, a one-album fix) are a page's, never the background asker's (V6),
        // so "Pause background reading" does not refuse them (Y7). A whole finding's list (Health's "library:musicbrainz", every album
        // lacking ids) asks behind the pages, as the background reads do, and the pause holds it (U8). One album asked, not one left
        // of many by the matches kept (T13.4): a finding whose other albums are matched already is still the background's.
        let page = albums.len() == 1;
        // The door as installed here (CU15): every question of the matching goes through it.
        let door = cratarr_records::app::references_door::door(Some(served.as_ref()));
        let _ = cratarr_runner::spawn(KIND, account.as_str(), false, move |h| async move {
            // Asked for someone where a page started it, else as the background's own (V6, U8).
            let outside = served.outside();
            let by = if page { cratarr_outside::app::outside::By::job(&outside, h.job()) } else { cratarr_outside::app::outside::By::background(&outside, h.job()) };
            let matching = match_each(h, due, ud, served, door, finder, by);
            // The background's `by` is held by the pause in the gate itself (OS2): no wrapper.
            matching.await
        });
    }
    Ok(kept.into_iter().filter_map(|(a, (_, json))| Some((a, serde_json::from_str(&json?).ok()?))).collect())
}

/// The matching task's work (`kept_or_find_by`): each album's match found by `finder` and kept, with the release's own list in its
/// references, as the task's steps say.
async fn match_each(h: std::sync::Arc<cratarr_runner::Running>, due: Vec<String>, ud: std::sync::Arc<cratarr_store::userdata::UserData>, served: std::sync::Arc<cratarr_served::serve::Serve>, door: Arc<dyn References>, finder: Finder, by: cratarr_outside::app::outside::By) -> Result<()> {
    let total = due.len() as u64;
    for (i, album) in due.into_iter().enumerate() {
        h.step("Matching albums with MusicBrainz", i as u64, Some(total));
        let found = match finder(served.clone(), door.clone(), album.clone(), by.clone()).await {
            Ok(m) => m,
            Err(e) => {
                // Refused (asked Cratarr to wait, out of reach, switched off): kept, so it waits its backoff (SCENARIOS-S2.4).
                if refused_by_musicbrainz(&e) {
                    let (ud, key, at) = (ud.clone(), refusal_key(&album), cratarr_store::app::moment::now_secs());
                    cratarr_core::run::spawn_blocking(move || ud.refused(&key, at)).await??;
                }
                tracing::debug!("matching: {album}: {e:#}");
                continue;
            }
        };
        let (ud, s, json) = (ud.clone(), served.clone(), found.as_ref().map(|(m, ..)| serde_json::to_string(m)).transpose()?);
        let (kept, record) = (found.is_some(), cratarr_library::ids::record_number(&album));
        cratarr_core::run::spawn_blocking(move || -> Result<()> {
            // An answer (found or none) clears a refusal kept (SCENARIOS-S2.4).
            ud.answered(&refusal_key(&album))?;
            ud.set_album_match(&album, json.as_deref(), cratarr_store::app::moment::now_secs())?;
            // In the references too (C43b), with the release's own list.
            if let Some((m, list, named)) = &found {
                cratarr_records::app::references::keep_match(&s, &album, m, list, *named)?;
            }
            Ok(())
        })
        .await??;
        // RN2.2: the reference newly kept begins the record's own reads, what is due of it.
        if let (true, Some(record)) = (kept, record) {
            cratarr_records::app::references::event_reads(served.clone(), record, cratarr_domain::event_reads::Event::Kept).await;
        }
    }
    Ok(())
}

/// The fixes a match gives a finding's albums (`library:album-artist`: the album artist; `library:musicbrainz`: the
/// release's and the tracks' ids). `at`: the copy written to, where they are one copy's and not the record's.
pub async fn fixes(served: &std::sync::Arc<cratarr_served::serve::Serve>, finding: &str, albums: Vec<String>, at: Option<(i64, String)>, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<Fix>> {
    let matched = kept_or_find(served, albums, acting).await?;
    let (finding, served) = (finding.to_string(), served.clone());
    cratarr_core::run::spawn_blocking(move || -> Result<Vec<Fix>> {
        let mut out = Vec::new();
        for (album, m) in matched {
            out.extend(fix_of(&served, &finding, &album, &m, at.as_ref())?);
        }
        Ok(out)
    })
    .await?
}

/// A match's fix of one album, where `finding` has one (`release_match::fix_of`), its tags written to the files of the copy at
/// `at` (the record's where none): every file of a matched file's track there (`release_match::files_of_match`). Blocking.
pub fn fix_of(served: &cratarr_served::serve::Serve, finding: &str, album: &str, m: &Match, at: Option<&(i64, String)>) -> Result<Option<Fix>> {
    let record = cratarr_base::app::renumber_base::files_in(served, album, None)?;
    let written = if at.is_some() { cratarr_base::app::renumber_base::files_in(served, album, at)? } else { record.clone() };
    let Some(fix) = decide::fix_of(finding, m) else { return Ok(None) };
    let named = |tracks: &[cratarr_base::app::renumber_base::Track]| -> Vec<(String, String)> { tracks.iter().map(|t| (t.id.clone(), t.file.clone())).collect() };
    let (record_named, written_named) = (named(&record), named(&written));
    let writes = match fix.tags {
        decide::Tags::EveryFile(tags) => written.iter().map(|t| (t.path.clone(), tags.clone())).collect(),
        decide::Tags::ByFile(by_file) => by_file
            .into_iter()
            .flat_map(|(file, tags)| decide::files_of_match(&record_named, &written_named, &file).into_iter().map(|i| (written[i].path.clone(), tags.clone())).collect::<Vec<_>>())
            .collect(),
    };
    Ok(Some(Fix {
        id: format!("{}:{album}", fix.field),
        album: album.to_string(),
        field: fix.field,
        from: None,
        to: fix.to,
        source: "MusicBrainz".into(),
        certainty: fix.certainty,
        why: fix.why,
        writes,
        candidates: Vec::new(),
    }))
}

/// Whether the account's matching runs now.
pub fn running(account: &str) -> bool {
    cratarr_runner::runner().of(account).iter().any(|t| t.kind == KIND && t.finished.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
            use cratarr_domain::release_match::Match;

    /// V6 (the review of run 8b, finding 6): the matching an intake card or Health's fixes start is a page's: while background reading
    /// is paused its questions to MusicBrainz still go, and what it found is kept.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn an_intake_cards_match_goes_while_paused() {
        use cratarr_store::{
            app::switches::BACKGROUND, app::switches::MUSICBRAINZ, app::switches::set_for_tests, app::switches::TEST_STATE,
        };
        static AT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
        static WENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        fn asking(_: Arc<cratarr_served::serve::Serve>, _: Arc<dyn References>, _: String, by: cratarr_outside::app::outside::By) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<Found>>> + Send>> {
            Box::pin(async move {
                let at = AT.lock().unwrap().clone();
                cratarr_outside::app::musicbrainz::get(at, by).await?.error_for_status()?;
                WENT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                anyhow::Ok(None::<Found>)
            })
        }
        let _one = TEST_STATE.write().await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        *AT.lock().unwrap() = format!("http://{}/ws/2/release", listener.local_addr().unwrap());
        cratarr_core::run::spawn(async move { axum::serve(listener, axum::Router::new().route("/ws/2/release", axum::routing::get(|| async { "{}" }))).await.unwrap() });
        let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.attach_catalogue(std::sync::Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        const ACCOUNT: &str = "matching-while-paused";
        let who = cratarr_core::serve::who::Who { user: ACCOUNT.into(), admin: true, scope: cratarr_core::serve::who::Scope::Full, home: true };
        let (musicbrainz, background) = (set_for_tests(MUSICBRAINZ, true), set_for_tests(BACKGROUND, false));
        let kept = kept_or_find_by(&serve, vec!["al-1".to_string()], asking, &cratarr_core::serve::who::Acting::of(&who)).await;
        for _ in 0..500 {
            if !running(ACCOUNT) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let matched = serve.userdata.album_matches(&["al-1".to_string()]).unwrap();
        set_for_tests(BACKGROUND, background);
        set_for_tests(MUSICBRAINZ, musicbrainz);
        assert!(kept.unwrap().is_empty(), "none kept before");
        assert_eq!(WENT.load(std::sync::atomic::Ordering::SeqCst), 1, "its question went while paused");
        assert!(matched.contains_key("al-1"), "what it found kept");
    }

    /// U8 (the review of 8c/8d, finding 8): a whole finding's matching (Health's "library:musicbrainz", every album lacking ids) asks
    /// behind the pages: while background reading is paused none of its questions go, and nothing is kept. One album alone goes (V6).
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_whole_findings_matching_waits_while_paused() {
        use cratarr_store::{
            app::switches::BACKGROUND, app::switches::MUSICBRAINZ, app::switches::set_for_tests, app::switches::TEST_STATE,
        };
        static AT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
        static WENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        fn asking(_: Arc<cratarr_served::serve::Serve>, _: Arc<dyn References>, _: String, by: cratarr_outside::app::outside::By) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<Found>>> + Send>> {
            Box::pin(async move {
                let at = AT.lock().unwrap().clone();
                cratarr_outside::app::musicbrainz::get(at, by).await?.error_for_status()?;
                WENT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                anyhow::Ok(None::<Found>)
            })
        }
        let _one = TEST_STATE.write().await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        *AT.lock().unwrap() = format!("http://{}/ws/2/release", listener.local_addr().unwrap());
        cratarr_core::run::spawn(async move { axum::serve(listener, axum::Router::new().route("/ws/2/release", axum::routing::get(|| async { "{}" }))).await.unwrap() });
        let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.attach_catalogue(std::sync::Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        const ACCOUNT: &str = "a-findings-matching-while-paused";
        let who = cratarr_core::serve::who::Who { user: ACCOUNT.into(), admin: true, scope: cratarr_core::serve::who::Scope::Full, home: true };
        let (musicbrainz, background) = (set_for_tests(MUSICBRAINZ, true), set_for_tests(BACKGROUND, false));
        let albums = vec!["al-1".to_string(), "al-2".to_string(), "al-3".to_string()];
        let kept = kept_or_find_by(&serve, albums.clone(), asking, &cratarr_core::serve::who::Acting::of(&who)).await;
        for _ in 0..500 {
            if !running(ACCOUNT) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let matched = serve.userdata.album_matches(&albums).unwrap();
        set_for_tests(BACKGROUND, background);
        set_for_tests(MUSICBRAINZ, musicbrainz);
        assert!(kept.unwrap().is_empty());
        assert_eq!(WENT.load(std::sync::atomic::Ordering::SeqCst), 0, "no question went while paused");
        assert!(matched.is_empty(), "nothing kept");
    }

    /// T13.4 (run 10's review, the nits, U8): a whole finding asks behind the pages however many of its albums are matched already:
    /// three asked, two matched a moment ago, one left to ask; while background reading is paused its question does not go, and
    /// nothing is kept of it.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_finding_with_one_album_left_to_match_still_waits_while_paused() {
        use cratarr_store::{
            app::switches::BACKGROUND, app::switches::MUSICBRAINZ, app::switches::set_for_tests, app::switches::TEST_STATE,
        };
        static AT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
        static WENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        fn asking(_: Arc<cratarr_served::serve::Serve>, _: Arc<dyn References>, _: String, by: cratarr_outside::app::outside::By) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<Found>>> + Send>> {
            Box::pin(async move {
                let at = AT.lock().unwrap().clone();
                cratarr_outside::app::musicbrainz::get(at, by).await?.error_for_status()?;
                WENT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                anyhow::Ok(None::<Found>)
            })
        }
        let _one = TEST_STATE.write().await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        *AT.lock().unwrap() = format!("http://{}/ws/2/release", listener.local_addr().unwrap());
        cratarr_core::run::spawn(async move { axum::serve(listener, axum::Router::new().route("/ws/2/release", axum::routing::get(|| async { "{}" }))).await.unwrap() });
        let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.attach_catalogue(std::sync::Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        const ACCOUNT: &str = "a-findings-last-album-while-paused";
        let who = cratarr_core::serve::who::Who { user: ACCOUNT.into(), admin: true, scope: cratarr_core::serve::who::Scope::Full, home: true };
        let albums = vec!["al-1".to_string(), "al-2".to_string(), "al-3".to_string()];
        for a in &albums[..2] {
            serve.userdata.set_album_match(a, None, cratarr_store::app::moment::now_secs()).unwrap();
        }
        let (musicbrainz, background) = (set_for_tests(MUSICBRAINZ, true), set_for_tests(BACKGROUND, false));
        let kept = kept_or_find_by(&serve, albums.clone(), asking, &cratarr_core::serve::who::Acting::of(&who)).await;
        for _ in 0..500 {
            if !running(ACCOUNT) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let matched = serve.userdata.album_matches(&albums).unwrap();
        set_for_tests(BACKGROUND, background);
        set_for_tests(MUSICBRAINZ, musicbrainz);
        assert!(kept.unwrap().is_empty(), "none kept with a release");
        assert_eq!(WENT.load(std::sync::atomic::Ordering::SeqCst), 0, "the last album's question did not go while paused");
        assert!(!matched.contains_key("al-3"), "nothing kept of it");
    }

    /// A match keeps its files' names; the release's list keeps MusicBrainz's own titles, to the ms, at their medium and place
    /// (a track with no place says its order), each with its recording.
    #[test]
    fn a_releases_list_is_its_own_titles() {
        let v = serde_json::json!({ "id": "r1", "media": [
            { "position": 1, "tracks": [{ "position": 1, "title": "Slack Water", "length": 181_234, "recording": { "id": "rec1" } }] },
            { "position": 2, "tracks": [{ "position": 1, "title": "Neap", "recording": { "id": "rec2" } }, { "title": "Ebb", "length": 90_000 }] }
        ]});
        let list = cratarr_records::app::references::list_of_release(&cratarr_records::app::track_fetch_records::release_of(&v));
        let rec = |disc: u32, position: u32, title: &str, length_ms: Option<i64>, recording: Option<&str>| RefTrack { side: None, disc, position, title: title.into(), length_ms, recording: recording.map(str::to_string) };
        assert_eq!(list, [rec(1, 1, "Slack Water", Some(181_234), Some("rec1")), rec(2, 1, "Neap", None, Some("rec2")), rec(2, 2, "Ebb", Some(90_000), None)]);
    }

    /// The runner's table names matching's job (Activity's "Matching", never "Working"): the kind matching runs as is the one the
    /// table lists, by its whole name.
    #[test]
    fn the_runners_table_names_matchings_kind() {
        let kind = cratarr_runner::kinds::of(KIND);
        assert_eq!((kind.kind, kind.named), (KIND, "Matching"));
    }

    /// CU15.3: matching finds through the door. An untagged album of 9 tracks; a stand-in door whose `find("Glass Harbour", "Tide
    /// Tables")` gives release R, and whose `tracklist(R)` gives 9 tracks within 2 s. Matching it (`kept_or_find`): the match is
    /// certain, kept as today (`album_matches`). Never MusicBrainz asked but through the door.
    #[tokio::test]
    async fn matching_finds_through_the_door() {
        use cratarr_records::{
            app::references_door::About, app::references_door::Asked, app::references_door::Candidate,
            app::references_door::StandIn,
        };
        fn nine() -> Vec<(String, String, i64)> {
            (1..=9).map(|n| (format!("{n:02}.flac"), format!("Tide {n}"), 200 + n)).collect()
        }
        fn tide(_: Arc<cratarr_served::serve::Serve>, door: Arc<dyn References>, _: String, by: cratarr_outside::app::outside::By) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<Found>>> + Send>> {
            Box::pin(async move { find_in(door.as_ref(), &nine(), None, "Glass Harbour", "Tide Tables", by).await })
        }
        let tracks: Vec<RefTrack> = (1..=9).map(|n| RefTrack { side: None, disc: 1, position: n as u32, title: format!("Tide {n}"), length_ms: Some((200 + n) * 1000 + 1_500), recording: Some(format!("rec-{n}")) }).collect();
        let about = About { title: "Tide Tables".into(), artist: "Glass Harbour".into(), year: Some(2012), format: "CD".into(), group: Some("rg-r".into()), by: vec![None; 9], ..About::default() };
        let listing = Listing { tracks, about: Some(about), ..Listing::default() };
        let door = StandIn::new()
            .find("Glass Harbour", "Tide Tables", vec![Candidate { id: "R".into(), score: 100, tracks: Some(9) }])
            .tracklist(Ref::new("musicbrainz", "release", "R"), Some(listing));
        let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.attach_catalogue(Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        let door = door.hand(&serve);
        const ACCOUNT: &str = "matching-through-the-door";
        let who = cratarr_core::serve::who::Who { user: ACCOUNT.into(), admin: true, scope: cratarr_core::serve::who::Scope::Full, home: true };
        let kept = kept_or_find_by(&serve, vec!["al-1".to_string()], tide, &cratarr_core::serve::who::Acting::of(&who)).await;
        for _ in 0..500 {
            if !running(ACCOUNT) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(kept.unwrap().is_empty(), "none kept before");
        let matched = serve.userdata.album_matches(&["al-1".to_string()]).unwrap();
        let m: Match = serde_json::from_str(matched["al-1"].1.as_deref().expect("a match kept")).unwrap();
        assert!(m.certain, "every track within 2 s: {m:?}");
        assert_eq!((m.release.as_str(), m.release_group.as_deref(), m.title.as_str()), ("R", Some("rg-r"), "Tide Tables"));
        assert_eq!(door.asked(), [Asked::Find("Glass Harbour".into(), "Tide Tables".into()), Asked::Tracklist(Ref::new("musicbrainz", "release", "R"))]);
        assert!(door.violations().is_empty(), "{:?}", door.violations());
    }
}
