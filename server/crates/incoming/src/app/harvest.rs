//! The harvest of the library's words (0.9.7, the owner: one structured harvest; `app::words` merges what it keeps):
//! MusicBrainz's genres and tags of each album's release group and of each artist, Discogs' genres and styles of each
//! album's master, Last.fm's top tags of each album and artist. In the background and gently (a request a second or
//! so, as MusicBrainz asks), a batch a round: the subjects never asked first, then those asked longest ago, each asked
//! again after its source's `again`. A source that does not answer keeps what it said before.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::Result;
use serde_json::Value;

use cratarr_store::userdata::words::RawWord;

/// The first round waits for the server to settle; the rounds follow each other at this distance.
const START_AFTER: Duration = Duration::from_secs(15 * 60);
pub const ROUND: Duration = Duration::from_secs(30 * 60);
/// The harvest's rounds as a schedule on the runner (SCENARIOS-RN2 RN2.1).
pub const KIND: &str = "harvest";
/// Subjects asked of each source a round.
const BATCH: usize = 200;
/// How long what a source said stands before it is asked again.
const MB_AGAIN: i64 = 90 * 86_400;
const LASTFM_AGAIN: i64 = 90 * 86_400;
/// MusicBrainz's tags kept from this many votes (its genres, a curated list, always).
const MB_TAG_VOTES: i64 = 2;
/// Last.fm's tags kept from this count (its top tag 100), at most this many.
const LASTFM_LEAST: f64 = 10.0;
const LASTFM_MOST: usize = 10;
/// Last.fm's tags that say nothing of the music.
const JUNK: [&str; 24] = [
    "seen live",
    "favorites",
    "favourites",
    "favorite",
    "favourite",
    "favorite albums",
    "albums i own",
    "owned",
    "my albums",
    "love",
    "loved",
    "awesome",
    "beautiful",
    "best",
    "good",
    "great",
    "cool",
    "amazing",
    "check out",
    "to listen",
    "vinyl",
    "cd",
    "spotify",
    "under 2000 listeners",
];

/// The harvest's rounds, in the background: a schedule on the runner (SCENARIOS-RN2 RN2.1), the first `START_AFTER` after the
/// start, then every `ROUND`, none while the background reading is paused (O5); a round a job only where a source has a subject due,
/// or an album missing tracks is due its look. Its questions to MusicBrainz behind any page's, as the background asker's (R7): no one
/// waits for a round.
pub fn start(served: &std::sync::Arc<cratarr_served::serve::Serve>) {
    // Its server held, not looked up (G2.2); `Weak`: the runner is the process's until G2.1, and a server gone (a stop, a test's end)
    // is due nothing.
    let (d, w) = (std::sync::Arc::downgrade(served), std::sync::Arc::downgrade(served));
    let outside = served.outside();
    let due = move || {
        let d = d.clone();
        async move {
            let served = d.upgrade()?;
            anything_due(&served).await.then(|| (KIND.to_string(), ()))
        }
    };
    let work = move |(), job: std::sync::Arc<cratarr_runner::Running>| {
        let w = w.clone();
        // Background work: the pause holds its questions (OS2).
        let by = cratarr_outside::app::outside::By::background(&outside, job.job());
        async move {
            let Some(served) = w.upgrade() else { return Ok(()) };
            if let Err(e) = round(&served, by).await {
                tracing::info!("harvest: a round stopped: {e:#}");
            }
            Ok(())
        }
    };
    // RN2.3: what is due asked again as a round ends, so Activity shows its next round while something is left.
    let when = cratarr_runner::When::every(ROUND).spread().first(START_AFTER).paused(cratarr_store::app::switches::background_paused).background().asks_again();
    if let Err(e) = cratarr_runner::runner().every_with(KIND, when, due, work) {
        tracing::warn!("harvest: not scheduled: {e}");
    }
}

/// Whether a round has anything to ask now, asked without a job: an album or artist due at MusicBrainz, or at Last.fm where the server
/// has its key, or an album missing tracks due its look.
async fn anything_due(served: &std::sync::Arc<cratarr_served::serve::Serve>) -> bool {
    let served = served.clone();
    let lib = served.library.clone();
    let Ok(Ok((albums, artists))) = cratarr_core::run::spawn_blocking(move || -> Result<_> { Ok((lib.album_subjects()?, lib.artist_subjects()?)) }).await else { return false };
    let mb_albums = albums.iter().filter(|a| cratarr_store::userdata::is_mbid(&a.1)).map(|a| (format!("album:{}", a.0), a));
    let mb_artists = artists.iter().filter(|a| cratarr_store::userdata::is_mbid(&a.1)).map(|a| (format!("artist:{}", a.0), a));
    if due(&served, "musicbrainz", mb_albums, MB_AGAIN).await.is_ok_and(|d| !d.is_empty()) || due(&served, "musicbrainz", mb_artists, MB_AGAIN).await.is_ok_and(|d| !d.is_empty()) {
        return true;
    }
    if super::incomplete::anything_due(&served).await {
        return true;
    }
    let ud = served.userdata.clone();
    let Some(key) = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::server_lastfm_key(&ud)).await.ok().and_then(Result::ok).flatten() else {
        return false;
    };
    // LF.1: a refused key makes no round of its own.
    if cratarr_listening::app::lastfm::gate(&key, "album.gettoptags").is_err() {
        return false;
    }
    due(&served, "lastfm", albums.iter().map(|a| (format!("album:{}", a.0), a)), LASTFM_AGAIN).await.is_ok_and(|d| !d.is_empty())
        || due(&served, "lastfm", artists.iter().map(|a| (format!("artist:{}", a.0), a)), LASTFM_AGAIN).await.is_ok_and(|d| !d.is_empty())
}

/// One round: each source asked about its batch.
async fn round(served: &std::sync::Arc<cratarr_served::serve::Serve>, by: cratarr_outside::app::outside::By) -> Result<()> {
    let served = served.clone();
    let lib = served.library.clone();
    let (albums, artists) = cratarr_core::run::spawn_blocking(move || -> Result<_> { Ok((lib.album_subjects()?, lib.artist_subjects()?)) }).await??;
    // MusicBrainz: albums with a release, artists with an id.
    for (subject, a) in due(&served, "musicbrainz", albums.iter().filter(|a| cratarr_store::userdata::is_mbid(&a.1)).map(|a| (format!("album:{}", a.0), a)), MB_AGAIN).await? {
        let said = match cratarr_records::app::discogs::release_group_of(&served, &a.1, by.clone()).await {
            Ok(Some(rg)) => mb_words(&format!("release-group/{rg}"), by.clone()).await,
            Ok(None) => Ok(Vec::new()),
            Err(e) => Err(e),
        };
        keep(&served, &subject, "musicbrainz", said).await?;
    }
    for (subject, a) in due(&served, "musicbrainz", artists.iter().filter(|a| cratarr_store::userdata::is_mbid(&a.1)).map(|a| (format!("artist:{}", a.0), a)), MB_AGAIN).await? {
        let said = mb_words(&format!("artist/{}", a.1), by.clone()).await;
        keep(&served, &subject, "musicbrainz", said).await?;
    }
    // Albums missing tracks (`incomplete`): at MusicBrainz's pace too.
    if let Err(e) = super::incomplete::pass(&served, by.clone()).await {
        tracing::info!("harvest: albums missing tracks not looked at: {e:#}");
    }
    // Discogs: every album's master's words come from the one scheduled Discogs job now (SCENARIOS-CRED CRED.11 (g), T-CRED-28;
    // LOOKUPS' LK.S1), one due marker per record, under the guess rule.
    // Last.fm, with the server's own key: albums by their names, artists by theirs.
    let ud = served.userdata.clone();
    let Some(key) = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::server_lastfm_key(&ud)).await?? else { return Ok(()) };
    // LF.1, LF.9: a key Last.fm refuses reads asks nothing, and what Last.fm said before stays.
    if cratarr_listening::app::lastfm::gate(&key, "album.gettoptags").is_err() {
        return Ok(());
    }
    let auth = cratarr_listening::app::lastfm::Auth { key, signed: None, source: cratarr_outside::app::outside::Source::LastFm };
    for (subject, a) in due(&served, "lastfm", albums.iter().map(|a| (format!("album:{}", a.0), a)), LASTFM_AGAIN).await? {
        let said = cratarr_records::app::discover::fm(&auth, by.clone(), "album.gettoptags", &[("artist", &a.2), ("album", &a.3), ("autocorrect", "1")]).await.map(|v| lastfm_words(&v, &a.2));
        keep(&served, &subject, "lastfm", said).await?;
    }
    for (subject, a) in due(&served, "lastfm", artists.iter().map(|a| (format!("artist:{}", a.0), a)), LASTFM_AGAIN).await? {
        let said = cratarr_records::app::discover::fm(&auth, by.clone(), "artist.gettoptags", &[("artist", &a.2), ("autocorrect", "1")]).await.map(|v| lastfm_words(&v, &a.2));
        keep(&served, &subject, "lastfm", said).await?;
    }
    Ok(())
}

/// The batch of `subjects` due at a source: those never asked, in the library's order, then those asked longest ago.
async fn due<'a, T: 'a>(served: &std::sync::Arc<cratarr_served::serve::Serve>, source: &'static str, subjects: impl Iterator<Item = (String, &'a T)>, again: i64) -> Result<Vec<(String, &'a T)>> {
    let ud = served.userdata.clone();
    let asked: HashMap<String, i64> = cratarr_core::run::spawn_blocking(move || ud.words_asked_at(source)).await??;
    let now = cratarr_store::app::moment::now_secs();
    let mut due: Vec<(i64, String, &T)> = subjects.filter_map(|(s, t)| {
        let at = asked.get(&s).copied();
        at.is_none_or(|at| now - at >= again).then(|| (at.unwrap_or(i64::MIN), s, t))
    }).collect();
    due.sort_by_key(|d| d.0);
    Ok(due.into_iter().take(BATCH).map(|(_, s, t)| (s, t)).collect())
}

/// What a source said of a subject kept (an error: noted as asked, what it said before kept).
async fn keep(served: &std::sync::Arc<cratarr_served::serve::Serve>, subject: &str, source: &'static str, said: Result<Vec<RawWord>>) -> Result<()> {
    let ok = said.is_ok();
    if let Err(e) = &said {
        tracing::debug!("harvest: {source} on {subject}: {e:#}");
    }
    let (ud, subject, words) = (served.userdata.clone(), subject.to_string(), said.unwrap_or_default());
    cratarr_core::run::spawn_blocking(move || ud.set_words(&subject, source, &words, ok, cratarr_store::app::moment::now_secs())).await??;
    Ok(())
}

/// MusicBrainz's genres (all, a curated list) and tags (from `MB_TAG_VOTES` votes, those not also a genre) of a release
/// group or an artist (`what`: `release-group/<id>`, `artist/<id>`), each weighed by its votes against the most.
async fn mb_words(what: &str, by: cratarr_outside::app::outside::By) -> Result<Vec<RawWord>> {
    let v: Value = cratarr_outside::app::musicbrainz::get(format!("https://musicbrainz.org/ws/2/{what}?inc=genres+tags&fmt=json"), by).await?.error_for_status()?.json().await?;
    Ok(mb_parse(&v))
}

fn mb_parse(v: &Value) -> Vec<RawWord> {
    let list = |k: &str| -> Vec<(String, i64)> {
        v[k].as_array().into_iter().flatten().filter_map(|g| Some((g["name"].as_str()?.to_string(), g["count"].as_i64().unwrap_or(1)))).collect()
    };
    let (genres, tags) = (list("genres"), list("tags"));
    let most = genres.iter().chain(&tags).map(|g| g.1).max().unwrap_or(1).max(1) as f64;
    let mut out: Vec<RawWord> = genres.iter().map(|(w, n)| RawWord { word: w.clone(), kind: "genre".into(), weight: (*n as f64 / most).max(0.2) }).collect();
    for (w, n) in tags.into_iter().filter(|(_, n)| *n >= MB_TAG_VOTES) {
        if !genres.iter().any(|(g, _)| g.eq_ignore_ascii_case(&w)) {
            out.push(RawWord { word: w, kind: "tag".into(), weight: n as f64 / most });
        }
    }
    out
}

/// Last.fm's top tags worth keeping: from `LASTFM_LEAST`, none that says nothing of the music (`JUNK`), names its
/// artist, or is a year or a decade; `LASTFM_MOST` at most, weighed by their count.
fn lastfm_words(v: &Value, artist: &str) -> Vec<RawWord> {
    let artist = cratarr_base::app::words::key(artist);
    v["toptags"]["tag"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let name = t["name"].as_str()?.trim();
            let count = t["count"].as_f64().or_else(|| t["count"].as_str()?.parse().ok()).unwrap_or(0.0);
            let k = cratarr_base::app::words::key(name);
            let dated = k.trim_end_matches('s').chars().all(|c| c.is_ascii_digit());
            (count >= LASTFM_LEAST && !k.is_empty() && !dated && k != artist && !JUNK.contains(&k.as_str())).then(|| RawWord { word: name.to_string(), kind: "tag".into(), weight: (count / 100.0).min(1.0) })
        })
        .take(LASTFM_MOST)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn musicbrainz_genres_are_all_kept_its_tags_from_two_votes() {
        let v = serde_json::json!({
            "genres": [{"name": "trip hop", "count": 4}, {"name": "downtempo", "count": 1}],
            "tags": [{"name": "trip hop", "count": 4}, {"name": "bristol", "count": 2}, {"name": "my faves", "count": 1}]
        });
        let got: Vec<(String, String)> = mb_parse(&v).into_iter().map(|w| (w.word, w.kind)).collect();
        assert_eq!(got, [("trip hop".to_string(), "genre".to_string()), ("downtempo".into(), "genre".into()), ("bristol".into(), "tag".into())]);
    }

    #[test]
    fn lastfm_keeps_what_describes_the_music() {
        let v = serde_json::json!({"toptags": {"tag": [
            {"name": "trip-hop", "count": 100}, {"name": "seen live", "count": 60}, {"name": "Portishead", "count": 40},
            {"name": "90s", "count": 30}, {"name": "1994", "count": 20}, {"name": "melancholic", "count": "25"}, {"name": "bristol", "count": 5}
        ]}});
        let got: Vec<String> = lastfm_words(&v, "Portishead").into_iter().map(|w| w.word).collect();
        assert_eq!(got, ["trip-hop", "melancholic"]);
    }
}
