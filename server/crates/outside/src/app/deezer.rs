//! Deezer's thirty seconds (the owner, 2026-12-20: "Ik vind het jammer dat we geen previews hebben bij discover. Hoe weet ik dan of
//! het vet is voor dat ik besluit te downloaden?"): a Discover card's album, heard before it is asked for, from the preview every one
//! of Deezer's tracks carries. No key, no sign-in: its album search answers a name, its album answers its tracks, and a track's
//! `preview` is an MP3 of thirty seconds on its preview host (`Purpose::Previews`, the only hosts this source may reach).
//!
//! One look is one album search and one album fetch, never more: the search's rows are matched against the card's own names — the
//! album's title to the letter (case and punctuation aside) and its artist's alike — so an album that only nearly matches, a
//! cover version, a remix, or another artist's of the same title, is refused rather than played. Nothing matched: none, and the card
//! keeps no button (`204`).
//!
//! The answer is kept, hits and misses alike, so looking at the same card again costs nothing: ten minutes, because the preview
//! address carries a token of Deezer's own that is spent within the hour (`hdnea=exp=…`), and an address kept past it plays
//! nothing. Kept in memory, as a new artist's album count is (`cratarr-records`' `discover::kept_albums`, M4's pattern): a restart asks
//! twice, which is what one card's play costs anyway.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

use anyhow::Result;

use cratarr_store::app::reach::Purpose;

use super::outside::{self, By, Source};

/// Deezer's album API: its search and its albums, by id. Its answers are JSON, no key, no sign-in.
const API: &str = "https://api.deezer.com";

/// How many rows of an album search are looked at: enough for the album asked to be among near matches, a page of them at most.
const ROWS: usize = 10;

/// How long a kept answer stands: ten minutes. Deezer's preview address is signed for a while of its own (about a quarter of an hour
/// from here, `hdnea=exp=…`), so a longer keep would hand the page an address that plays nothing.
pub const KEPT_SECS: i64 = 600;

/// A card's thirty seconds: the address to play, and whose it is, so the card can say what it is hearing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    /// An MP3 of thirty seconds, https, on Deezer's preview host (`Purpose::Previews`, checked before it is answered).
    pub url: String,
    /// The track it is of, as Deezer names it.
    pub track: String,
    /// The album, as the album's own answer names it (the title the card's matched).
    pub album: String,
    /// Its artist, as the album's own answer names them.
    pub artist: String,
}

/// The thirty seconds of `album` by `artist`, or none where Deezer has no album that is both: one album search, and the one album
/// fetch its best row names (never a second look). Asked through the gate (`ask`, OS1), as `by` asks (OS2): a card's play waits as
/// the page does, paced by Deezer's turn.
pub async fn preview(artist: &str, album: &str, by: By) -> Result<Option<Preview>> {
    let (artist, album) = (artist.trim(), album.trim());
    if artist.is_empty() || album.is_empty() {
        return Ok(None);
    }
    // Its album search, the card's own names in it: the two words a question of its own would be, rows of near matches.
    let rows = get("/search/album", &[("q", &format!("{artist} {album}")), ("limit", &ROWS.to_string())], by.clone()).await?;
    let Some(id) = picked(&rows, artist, album) else { return Ok(None) };
    // The album itself, asked by the id its row names: its tracks, the first with a preview.
    let found = get(&format!("/album/{id}"), &[], by).await?;
    Ok(preview_of(&found, artist, album))
}

/// A card's thirty seconds as kept at `now` (within [`KEPT_SECS`]): the one looked for before, its absence too; none kept, a look
/// (`preview`) whose answer is kept either way, so a second tap on a card costs nothing.
pub async fn preview_kept(artist: &str, album: &str, by: By, now: i64) -> Result<Option<Preview>> {
    let key = key_of(artist, album);
    let before = kept().get(&key).filter(|(at, _)| now - at < KEPT_SECS).map(|(_, found)| found.clone());
    if before.is_some() {
        return Ok(before.flatten());
    }
    let found = preview(artist, album, by).await?;
    {
        let mut answers = kept();
        // The answers past their keep go as this one comes in: read, a spent one is only skipped, and nothing else would ever take
        // it out — a process left running would hold every card ever played. One pass over what the last ten minutes tapped.
        answers.retain(|_, (at, _)| now - *at < KEPT_SECS);
        answers.insert(key, (now, found.clone()));
    }
    Ok(found)
}

/// Tests: every kept answer forgotten, a test's own look at a card its own.
#[cfg(any(test, feature = "test-utils"))]
pub fn forget_for_tests() {
    kept().clear();
}

/// The answers kept, by the card's names (`key_of`): when looked at, and what was found (none: nothing of Deezer's is that album).
/// Bounded by [`KEPT_SECS`]: an answer past its keep is skipped by a look and dropped as the next one is inserted (`preview_kept`).
fn kept() -> MutexGuard<'static, HashMap<String, (i64, Option<Preview>)>> {
    static KEPT: OnceLock<Mutex<HashMap<String, (i64, Option<Preview>)>>> = OnceLock::new();
    KEPT.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner())
}

/// The key a card's thirty seconds is kept by: its artist's and its album's names as they are matched (`same`), so "Ex!" and "ex"
/// are one card.
fn key_of(artist: &str, album: &str) -> String {
    format!("{}|{}", matched(artist), matched(album))
}

/// A GET of Deezer's through the gate (OS1), its answer read as JSON: the answer's status a failure's (a 404 where the album is
/// gone, its 429 the turn's hold).
async fn get(path: &str, query: &[(&str, &str)], by: By) -> Result<serde_json::Value> {
    let r = outside::ask(Source::Deezer, by, |c| c.get(format!("{API}{path}")).query(query)).await?;
    Ok(r.error_for_status()?.json().await?)
}

/// The album in a search's answer that is `album` by `artist`, by its id: the rows in Deezer's own order, the first whose title and
/// artist both match (`same`). Another artist's album of the title, a remix's or a deluxe edition's of the artist's, is no match.
fn picked(answer: &serde_json::Value, artist: &str, album: &str) -> Option<u64> {
    answer["data"].as_array()?.iter().find(|a| is_it(a, artist, album)).and_then(|a| a["id"].as_u64())
}

/// The thirty seconds in an album's answer (`GET /album/<id>`), where that answer is the album asked for: its title and artist
/// matched again (an album moved under the id since the search), and its first track carrying a preview on Deezer's own preview
/// hosts (an address elsewhere is never played).
fn preview_of(answer: &serde_json::Value, artist: &str, album: &str) -> Option<Preview> {
    if !is_it(answer, artist, album) {
        return None;
    }
    let tracks = answer["tracks"]["data"].as_array()?;
    let track = tracks.iter().find(|t| t["preview"].as_str().is_some_and(playable))?;
    Some(Preview {
        url: track["preview"].as_str().unwrap_or_default().to_string(),
        track: track["title"].as_str().unwrap_or_default().trim().to_string(),
        album: answer["title"].as_str().unwrap_or_default().trim().to_string(),
        artist: answer["artist"]["name"].as_str().unwrap_or_default().trim().to_string(),
    })
}

/// Whether an album of Deezer's answer is the one asked for: its title to `album` and its artist's name to `artist`, matched as
/// `same` matches them. An answer with neither field is none of the two.
fn is_it(album: &serde_json::Value, artist: &str, wanted: &str) -> bool {
    album["title"].as_str().is_some_and(|t| same(t, wanted)) && album["artist"]["name"].as_str().is_some_and(|n| same(n, artist))
}

/// Whether an address may be played: https, on Deezer's preview hosts (`Purpose::Previews`), as the client would answer it.
fn playable(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| Purpose::Previews.allows(&u))
}

/// A name as the two are compared: lower case, and only its letters and digits (spacing, punctuation and the case aside), so
/// "Sonora" and "SONORA!" are one album and "Hedonic Setpoint VI" and "Hedonic Setpoint VI (Deluxe)" are not.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (matched(a), matched(b));
    !a.is_empty() && a == b
}

/// A name reduced as `same` compares them: its letters and digits, each lower case.
fn matched(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use cratarr_store::app::reach::stand_ins::{Asked, StandIns};
    use cratarr_store::app::switches::TEST_STATE;

    use super::*;

    /// One of Deezer's preview addresses, as its album's answer names it.
    const PREVIEW: &str =
        "https://cdnt-preview.dzcdn.net/api/1/1/b/5/2/0/b529ec8bda513e9a9513b33271cfb0d4.mp3?hdnea=exp=1797787336~acl=/api/1/1/b/5/2/0/b529ec8bda513e9a9513b33271cfb0d4.mp3*~data=user_id=0,application_id=42~hmac=f90f";

    /// An album search's answer, as `GET /search/album?q=Mandar+Shrim` answers it: another artist's of the title first, then a
    /// remix of the artist's own, then the album itself.
    fn search() -> serde_json::Value {
        serde_json::json!({ "data": [
            { "id": 1, "title": "Shrim", "artist": { "name": "Shrim Collective" } },
            { "id": 2, "title": "Shrim (Remixes)", "artist": { "name": "Mandar" } },
            { "id": 78277252, "title": "Shrim", "artist": { "name": "Mandar" } },
            { "id": 4, "title": "Shrim", "artist": { "name": "Mandar" } },
        ] })
    }

    /// The album's own answer (`GET /album/78277252`): two tracks, the first without a preview, the second with one.
    fn album() -> serde_json::Value {
        serde_json::json!({
            "id": 78277252,
            "title": "Shrim",
            "artist": { "name": "Mandar" },
            "tracks": { "data": [
                { "title": "Shrim", "preview": "" },
                { "title": "Lawed Mack", "preview": PREVIEW },
            ] }
        })
    }

    /// The right album among near matches (the other artist's, the remix of the artist's own), and the first of its tracks that has
    /// a preview; a title that only nearly matches, or another artist's of the title, is refused.
    #[test]
    fn the_right_album_is_picked_among_near_matches() {
        let found = search();
        assert_eq!(picked(&found, "Mandar", "Shrim"), Some(78277252), "never another artist's, nor a remix's");
        assert_eq!(picked(&found, "Mandar", "shrim!"), Some(78277252), "case and punctuation aside");
        assert_eq!(picked(&found, "Mandar", "Shrimp"), None, "a title that only nearly matches is no match");
        assert_eq!(picked(&found, "Mandrake", "Shrim"), None, "nor is another artist's");
        assert_eq!(picked(&serde_json::json!({ "data": [] }), "Mandar", "Shrim"), None, "nothing found");
        assert_eq!(picked(&serde_json::json!({ "error": { "code": 4 } }), "Mandar", "Shrim"), None, "no rows at all");
        let second = preview_of(&album(), "Mandar", "Shrim").expect("the second track's thirty seconds");
        assert_eq!((second.track.as_str(), second.album.as_str(), second.artist.as_str()), ("Lawed Mack", "Shrim", "Mandar"));
        assert_eq!(second.url, PREVIEW);
        assert!(preview_of(&album(), "Mandar", "Shrim (Deluxe)").is_none(), "an album that is not the one asked for");
        assert!(preview_of(&album(), "Mandrake", "Shrim").is_none(), "nor is another artist's");
        let elsewhere = serde_json::json!({
            "title": "Shrim", "artist": { "name": "Mandar" },
            "tracks": { "data": [ { "title": "Shrim", "preview": "https://preview.example.org/x.mp3" } ] }
        });
        assert!(preview_of(&elsewhere, "Mandar", "Shrim").is_none(), "an address off Deezer's preview hosts is never played");
    }

    /// The gate's two questions, answered by the stand-ins: the album search and the album's own answer, and nothing else.
    #[tokio::test(start_paused = true)]
    async fn a_card_is_one_search_and_one_fetch_never_more() {
        let _one = TEST_STATE.read().await;
        forget_for_tests();
        let (search, album) = (search(), album());
        let stand = StandIns::set(Arc::new(move |a: &Asked| match a.path.as_str() {
            "/search/album" => Some((200, search.to_string())),
            p if p.starts_with("/album/") => Some((200, album.to_string())),
            _ => None,
        }))
        .await;
        let found = preview(" Mandar ", "Shrim", By::for_tests()).await.expect("answered");
        assert_eq!(found.map(|p| p.url), Some(PREVIEW.to_string()));
        let asked = stand.asked();
        assert_eq!(asked.iter().map(|a| (a.source, a.path.as_str())).collect::<Vec<_>>(), [("deezer", "/search/album"), ("deezer", "/album/78277252")]);
        assert_eq!(asked[0].query, "q=Mandar+Shrim&limit=10", "the card's own names, a page of rows");
        assert_eq!(stand.count(Source::Deezer.name()), 2, "one search, one fetch");
    }

    /// Red first: the second look at the same card asks Deezer nothing, a kept answer and a kept absence alike; another card, or the
    /// same one past the keep, asks again.
    #[tokio::test(start_paused = true)]
    async fn a_kept_preview_is_answered_without_a_second_look() {
        let _one = TEST_STATE.read().await;
        forget_for_tests();
        let (search, album) = (search(), album());
        let stand = StandIns::set(Arc::new(move |a: &Asked| match a.path.as_str() {
            "/search/album" => Some((200, search.to_string())),
            p if p.starts_with("/album/") => Some((200, album.to_string())),
            _ => None,
        }))
        .await;
        let first = preview_kept("Mandar", "Shrim", By::for_tests(), 1_000).await.expect("answered");
        assert!(first.is_some());
        assert_eq!(stand.count(Source::Deezer.name()), 2, "a search and a fetch");
        let again = preview_kept("MANDAR!", " shrim ", By::for_tests(), 1_000 + KEPT_SECS - 1).await.expect("answered");
        assert_eq!(again, first, "the same thirty seconds, kept");
        assert_eq!(stand.count(Source::Deezer.name()), 2, "a second look at the same card asks nothing");
        // Past the keep (its token would be spent): asked again.
        let _later = preview_kept("Mandar", "Shrim", By::for_tests(), 1_000 + KEPT_SECS).await.expect("answered");
        assert_eq!(stand.count(Source::Deezer.name()), 4, "kept ten minutes, never longer");
        // A miss is kept too: nothing of Deezer's is that album, and a second tap asks nothing of it either.
        let miss = preview_kept("Mandar", "Sonora", By::for_tests(), 2_000).await;
        assert_eq!(miss.unwrap(), None, "nothing matched: no preview");
        let count = stand.count(Source::Deezer.name());
        assert_eq!(preview_kept("Mandar", "Sonora", By::for_tests(), 2_001).await.unwrap(), None);
        assert_eq!(stand.count(Source::Deezer.name()), count, "a kept absence costs nothing either");
    }

    /// Red first: an answer past its ten minutes is dropped as the next one is kept, so the map holds only what was tapped in the
    /// last ten minutes however long the process runs.
    #[tokio::test(start_paused = true)]
    async fn a_spent_answer_is_dropped_as_a_new_one_is_kept() {
        let _one = TEST_STATE.read().await;
        forget_for_tests();
        let (search, album) = (search(), album());
        let stand = StandIns::set(Arc::new(move |a: &Asked| match a.path.as_str() {
            "/search/album" => Some((200, search.to_string())),
            p if p.starts_with("/album/") => Some((200, album.to_string())),
            _ => None,
        }))
        .await;
        preview_kept("Mandar", "Shrim", By::for_tests(), 1_000).await.expect("answered");
        assert_eq!(kept().len(), 1, "the card played is kept");
        // A second card, asked past the first's keep: it goes as this one comes in.
        preview_kept("Mandar", "Sonora", By::for_tests(), 1_000 + KEPT_SECS).await.expect("answered");
        let left: Vec<String> = kept().keys().cloned().collect();
        assert_eq!(left, [key_of("Mandar", "Sonora")], "the spent one is gone, never carried for the process's life");
        assert_eq!(stand.count(Source::Deezer.name()), 3, "one search and one fetch, then the second card's search");
    }

    /// A card's names with nothing in them are no question at all: no search is sent, and nothing is found.
    #[tokio::test(start_paused = true)]
    async fn a_card_without_names_asks_nothing() {
        let _one = TEST_STATE.read().await;
        let stand = StandIns::set(Arc::new(|_: &Asked| Some((200, "{\"data\":[]}".to_string())))).await;
        assert_eq!(preview(" ", "", By::for_tests()).await.unwrap(), None);
        assert_eq!(stand.count(Source::Deezer.name()), 0);
    }
}
