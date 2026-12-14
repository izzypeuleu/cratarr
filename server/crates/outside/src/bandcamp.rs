//! Bandcamp, read to play from (decision 0071): an album's page, its tracks and each one's stream; an artist's list of
//! releases; the search box's own answers (Bandcamp's autocomplete, JSON). Played, never downloaded: nothing is kept on
//! disk. Bandcamp's search page is not read: it answers with a check for browsers (a "Client Challenge"), which Cratarr
//! does not get around. Nor is an account's `/music` page (O4): one polite request met the check; an account's albums are the
//! search box's. After the check, or a search answer that is no JSON, Bandcamp is left alone for a day (`held_until`), said once in
//! the log and on Health; switched off (`switches::BANDCAMP`), it is asked nothing. An album is read from its page alone; a track's
//! own page only as the track is played.
//!
//! The page is read as yt-dlp's Bandcamp extractor reads it (`yt_dlp/extractor/bandcamp.py`, the Unlicense: public
//! domain): the album's data in the page's `data-tralbum` attribute (HTML-escaped JSON), each track's `file` holding
//! its `mp3-128` stream, its cover the page's `og:image`. Written for Cratarr in Rust.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// An album's page read again after this long: its streams' addresses expire.
const KEEP: Duration = Duration::from_secs(5 * 60);
/// The most album pages kept at once.
const KEEP_MOST: usize = 64;
/// The most of a page of Bandcamp's read (O1).
const PAGE_MOST: usize = 8 << 20;
/// Bandcamp's turn, its App's (O4, TN; `Outside::turn`): at most one page of Bandcamp's read a second, server-wide (Discover's
/// look, previews, a track's details: the owner asked, 2026-10-25, whether Cratarr is polite to it); none while it asked to be left
/// alone, after "too many" (429) or "unavailable" (503), or for a day after its bot check (its own hold, `hold_until`). A stream
/// played is not paced: it is a listener's.
fn turn(outside: &crate::app::outside::Outside) -> &crate::app::turn::Turn {
    outside.turn(crate::app::outside::Source::Bandcamp)
}
/// How long Bandcamp is left alone after it says "too many" (429) or "unavailable" (503) without saying how long.
const BACK_OFF: Duration = crate::app::turn::BANDCAMP.first;
/// How long Bandcamp is left alone after its bot check (O4): a day, nothing done to get past it.
pub const CHECK_HOLD_SECS: i64 = crate::app::turn::BANDCAMP.longest.as_secs() as i64;

/// A Bandcamp album page as a view offers it for its preview (G1, CN4): `shown_all` of one. Every view that carries one goes
/// through here or `shown_all`: a record not had's page, the missing lists and search's rows from them, Discover's cards and
/// related artists.
pub fn shown(cat: &cratarr_store::catalogue::Catalogue, page: Option<String>) -> Option<String> {
    let mut page = page;
    shown_all(cat, [&mut page]);
    page
}

/// `shown` for every page an answer carries, at one read of the catalogue (CN4): none while Bandcamp is switched off (G1), and none
/// whose last read let none of its tracks be heard; a page never read stays.
pub fn shown_all<'a>(cat: &cratarr_store::catalogue::Catalogue, pages: impl IntoIterator<Item = &'a mut Option<String>>) {
    shown_all_if(cat, pages, cratarr_store::app::switches::is_on(cratarr_store::app::switches::BANDCAMP));
}

/// `shown_all` off the async workers, for an answer's pages in order, each as shown; none at all where the read could not run.
pub async fn shown_each(cat: &std::sync::Arc<cratarr_store::catalogue::Catalogue>, pages: Vec<Option<String>>) -> Vec<Option<String>> {
    let (cat, n) = (cat.clone(), pages.len());
    let mut pages = pages;
    cratarr_core::run::spawn_blocking(move || {
        shown_all(&cat, pages.iter_mut());
        pages
    })
    .await
    .unwrap_or_else(|_| vec![None; n])
}

/// `shown_all`, Bandcamp switched `on` or not.
fn shown_all_if<'a>(cat: &cratarr_store::catalogue::Catalogue, pages: impl IntoIterator<Item = &'a mut Option<String>>, on: bool) {
    let pages: Vec<&mut Option<String>> = pages.into_iter().collect();
    if !on {
        for page in pages {
            *page = None;
        }
        return;
    }
    let silent = cat.silent_bandcamp_pages(pages.iter().filter_map(|p| p.as_deref())).unwrap_or_else(|e| {
        tracing::warn!(target: "bandcamp", "the pages' counts were not read: {e:#}");
        Default::default()
    });
    for page in pages {
        if page.as_deref().is_some_and(|p| silent.contains(p)) {
            *page = None;
        }
    }
}

/// Until when Cratarr leaves Bandcamp alone after its bot check (O4), where it does at `now`: its turn's own hold. Never longer than
/// the check's own day from now (U11, as V8 has it for the kept one): a hold set while the clock ran ahead is cut to that, and held so.
pub fn held_until(outside: &crate::app::outside::Outside, now: i64) -> Option<i64> {
    turn(outside).own_until(now)
}

/// Bandcamp left alone for a day after its bot check, or a search answer that is no JSON (O4): said in the log once, a failure for
/// Health's connections, nothing done to get past it. Kept where its turn is, the server's user data (Y8, OQ-T3).
pub fn hold(outside: &crate::app::outside::Outside) {
    hold_in(outside, None);
}

/// `hold`, its turn holding every reader for the day, kept in `ud` where given (else where the turn is kept: Y8), so a restart the
/// evening of a check still leaves Bandcamp alone until the day is out (`Turn::keep`).
pub fn hold_in(outside: &crate::app::outside::Outside, ud: Option<&cratarr_store::journal::Journal>) {
    let now = cratarr_store::app::moment::now_secs();
    if held_until(outside, now).is_none() {
        tracing::warn!(target: "bandcamp", "Bandcamp asked for a browser check: Cratarr stopped asking it for a day");
    }
    turn(outside).hold_until(now + CHECK_HOLD_SECS, ud);
    cratarr_store::app::reach::failed("bandcamp", "Bandcamp asked for a browser check".into());
}

/// Tests: the hold kept before a restart taken up again, as the start does (`Turn::keep`, Y8): nothing is asked of Bandcamp until it
/// is out, and Health says so. Never longer than the check's own day from now (V8): one kept while the clock ran ahead is cut to that,
/// in the user data too, so the next start does not take it up again.
#[cfg(any(test, feature = "test-utils"))]
pub fn hold_kept(outside: &crate::app::outside::Outside, ud: &cratarr_store::journal::Journal) {
    turn(outside).take_up(ud);
}

/// Bandcamp switched on or off by an administrator (O4): switched on, its bot check's hold is lifted (V8) through its turn, in memory
/// and in the user data `ud` where there is one, so it is asked again at once and a restart takes up nothing. Switched off, the hold
/// stays.
pub fn switched(outside: &crate::app::outside::Outside, ud: Option<&cratarr_store::journal::Journal>, on: bool) {
    if on {
        turn(outside).lift(ud);
    }
}

/// Tests: Bandcamp held back after its bot check until `until` (0: not), as its own tests hold it (its turn's own hold, nothing
/// kept); until when it was held so (0: it was not).
#[cfg(any(test, feature = "test-utils"))]
pub fn hold_for_tests(outside: &crate::app::outside::Outside, until: i64) -> i64 {
    let was = held_until(outside, cratarr_store::app::moment::now_secs()).unwrap_or(0);
    turn(outside).lift(None);
    turn(outside).hold_until(until, None);
    was
}

/// Why nothing is asked of Bandcamp now (O4): switched off (`SwitchedOff`: no pause, TN.12), or left alone after its bot check
/// (`NotRead`).
fn refused(outside: &crate::app::outside::Outside) -> Result<()> {
    if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::BANDCAMP) {
        return Err(crate::app::references_turn::SwitchedOff("Bandcamp").into());
    }
    if held_until(outside, cratarr_store::app::moment::now_secs()).is_some() {
        return Err(NotRead.into());
    }
    Ok(())
}

use cratarr_store::{bandcamp_ids::album_page, bandcamp_ids::label_release, bandcamp_ids::Named, bandcamp_ids::page};
use cratarr_store::bandcamp_ids::ID;
/// Bandcamp's MP3 streams are 128 kb/s throughout: a moment's place in the file, for seeking.
pub const BYTES_PER_SEC: u64 = 128_000 / 8;

/// A track's id in a queue: its album's page and its number (0: the album itself, for its cover), so a queue saved or
/// sent to another player still plays it.
pub fn track_id(album: &str, n: u32) -> String {
    use base64::Engine as _;
    format!("{ID}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(format!("{n}|{album}")))
}

/// Why Tape rewind and a wind refuse a preview: they are rendered from a file Cratarr keeps, and it keeps none.
pub const NO_TAPE: &str = "A Bandcamp preview does not wind: Cratarr keeps no file of it.";

/// An album as its page gives it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Album {
    /// Its page, as read (no query, no fragment).
    pub url: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<String>,
    pub tracks: Vec<Track>,
    /// When it came out ("2019-05-17"), as its page says.
    pub released: Option<String>,
    /// Its label: the page's publisher, where that is not the artist themselves.
    pub label: Option<String>,
    /// The account whose page it is (its `og:site_name`): a label's, where a label's own account lists its artists' releases (W1,
    /// `named_by_page`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// What the page says about it, and its credits, as written there.
    pub about: Option<String>,
    pub credits: Option<String>,
    /// Bandcamp's tags for it, as the page lists them.
    pub tags: Vec<String>,
}

impl Album {
    /// How many of its tracks can be heard (`Track::plays`).
    pub fn streamable(&self) -> usize {
        self.tracks.iter().filter(|t| t.plays()).count()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Track {
    /// Its number on the album (1 on).
    pub n: u32,
    pub title: String,
    /// Its artist where the album's is not its own (a compilation's).
    pub artist: Option<String>,
    pub duration_secs: Option<f64>,
    /// Its stream (MP3, 128 kb/s); `None`: not streamed (a track only bought).
    #[serde(skip)]
    pub stream: Option<String>,
    /// Its own page, where the album's has no stream for it.
    #[serde(skip)]
    pub page: Option<String>,
}

impl Track {
    /// Whether it plays: a stream on the album's page, or its own page, read as it is played (O4).
    pub fn plays(&self) -> bool {
        self.stream.is_some() || self.page.is_some()
    }
}

/// Reads Bandcamp: its pages on its service's kept client (O5), the album pages kept a few minutes.
pub struct Bandcamp {
    /// Its streams' client: Bandcamp's media hosts only (O1).
    media: reqwest::Client,
    /// Each album read, when, and whether its count is kept on its page yet (CN4, `note`).
    kept: Mutex<HashMap<String, (Instant, Album, bool)>>,
}

impl Bandcamp {
    pub fn new() -> Result<Self> {
        use cratarr_store::{app::reach::client, app::reach::Purpose};
        // Its streams on its media hosts (O1): a redirect off them is not followed. Its pages on its service's kept client (O5).
        let media = client(Purpose::BandcampMedia).build()?;
        Ok(Self { media, kept: Mutex::new(HashMap::new()) })
    }

    /// The one reader, for the server's life.
    pub fn get() -> &'static Bandcamp {
        static ONE: std::sync::OnceLock<Bandcamp> = std::sync::OnceLock::new();
        ONE.get_or_init(|| Bandcamp::new().expect("an HTTP client"))
    }

    /// A request of Bandcamp's (a page), in its turn (`TURN`): a second after the one before, none while it asked to be left
    /// alone. A back-off is waited out up to a page's patience, else told until when (OQ-T1 (a)).
    async fn send(&self, make: impl FnOnce(&reqwest::Client) -> reqwest::RequestBuilder, by: crate::app::outside::By) -> Result<reqwest::Response> {
        // Switched off, or left alone after its bot check (O4): nothing asked.
        let outside = by.outside().clone();
        refused(&outside)?;
        // Its turn taken at the outside sources' gate (OS1), as a person's (no read of Bandcamp's is the background's: BC-1); its
        // answer heard here, a limit answer told in the log and returned, as its page's refusal is read from it.
        let taken = crate::app::outside::begin(Some(turn(&outside)), crate::app::outside::Source::Bandcamp, &by).await;
        // Looked at again in its turn (Y8): a read that waited in line, or out a back-off, while the check came is not sent after it.
        refused(&outside)?;
        let _asking = taken?;
        // Out of reach (a timeout, a refused connection): counted at this one send point, its turn held at its threshold (RN2.4).
        let resp = match crate::app::outside::sent(crate::app::outside::Source::Bandcamp, &by, make).await {
            Ok(resp) => resp,
            Err(e) => {
                let e = e.context("cannot reach Bandcamp");
                return Err(turn(&outside).heard_error(&e).map_or(e, anyhow::Error::from));
            }
        };
        if let Err(p) = turn(&outside).heard_answer(resp.status(), resp.headers()) {
            tracing::warn!("Bandcamp answered {}: left alone until {}", resp.status(), p.until);
        }
        Ok(resp)
    }

    async fn text(&self, url: &str, by: crate::app::outside::By) -> Result<String> {
        let held_by = by.outside().clone();
        let resp = self.send(|c| c.get(url), by).await?;
        let (status, headers) = (resp.status(), resp.headers().clone());
        let body = String::from_utf8_lossy(&cratarr_store::app::reach::read_capped(resp, PAGE_MOST).await?).into_owned();
        // Its bot check in place of the page, whatever the status: not read, nothing is done to get past it, and Bandcamp is left
        // alone for a day (O4).
        if is_check(&body) {
            hold(&held_by);
            return Err(NotRead.into());
        }
        if !status.is_success() {
            return Err(refusal(status, &headers, cratarr_store::app::moment::now_secs()));
        }
        Ok(body)
    }

    /// An album's page read (kept a few minutes), its page alone (O4): a track without a stream on it is read from its own page only
    /// as it is played (`stream`).
    pub async fn album(&self, url: &str, by: crate::app::outside::By) -> Result<Album> {
        let url = album_page(url).context("Not an album's page on Bandcamp")?;
        let known = self.kept.lock().unwrap_or_else(|p| p.into_inner()).get(&url).filter(|(at, ..)| at.elapsed() < KEEP).map(|(_, a, noted)| (a.clone(), *noted));
        let (album, noted) = match known {
            Some(known) => known,
            None => {
                let album = parse_album(&self.text(&url, by.clone()).await?, &url)?;
                let mut kept = self.kept.lock().unwrap_or_else(|p| p.into_inner());
                if kept.len() >= KEEP_MOST {
                    kept.retain(|_, (at, ..)| at.elapsed() < KEEP);
                    if kept.len() >= KEEP_MOST {
                        kept.clear();
                    }
                }
                kept.insert(url.clone(), (Instant::now(), album.clone(), false));
                (album, false)
            }
        };
        if !noted {
            self.note(&url, &album, &by).await;
        }
        Ok(album)
    }

    /// CN4: how many of an album page's tracks can be heard, kept on its page (`bandcamp_pages`) where its App has a catalogue: the
    /// one writer, once an album is read, not at each of its streams.
    async fn note(&self, url: &str, album: &Album, by: &crate::app::outside::By) {
        let Some(cat) = by.outside().pages().cloned() else { return };
        let (page, n, at) = (url.to_string(), album.streamable(), cratarr_store::app::moment::now_secs());
        match cratarr_core::run::spawn_blocking(move || cat.keep_bandcamp_page(&page, n, at)).await {
            Ok(Ok(())) => {
                if let Some(k) = self.kept.lock().unwrap_or_else(|p| p.into_inner()).get_mut(url) {
                    k.2 = true;
                }
            }
            Ok(Err(e)) => tracing::warn!(target: "bandcamp", "a page's count was not kept: {e:#}"),
            Err(e) => tracing::warn!(target: "bandcamp", "a page's count was not kept: {e}"),
        }
    }

    /// An album's cover address at 700 px (`_16`), for the covers Cratarr keeps (app::cover_cache): its page read in
    /// turn, not its tracks' pages, and not kept with the albums being played.
    pub async fn cover(&self, url: &str, by: crate::app::outside::By) -> Result<Option<String>> {
        let url = album_page(url).context("Not an album's page on Bandcamp")?;
        let known = self.kept.lock().unwrap_or_else(|p| p.into_inner()).get(&url).map(|(_, a, _)| a.cover.clone());
        let cover = match known {
            Some(c) => c,
            None => parse_album(&self.text(&url, by).await?, &url)?.cover,
        };
        Ok(cover.map(|c| sized(&c, 16)))
    }

    /// A track's stream, asked for as it is played: the response, its status and headers as Bandcamp sends them
    /// (`range` passed on, so a player can seek), and the track's length as its page gives it.
    pub async fn stream(&self, url: &str, n: u32, range: Option<&str>, by: crate::app::outside::By) -> Result<(reqwest::Response, Option<f64>)> {
        // Switched off, its streams stop too, as the switch says (Y12): an album kept in memory's as well.
        if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::BANDCAMP) {
            return Err(crate::app::references_turn::SwitchedOff("Bandcamp").into());
        }
        let a = self.album(url, by.clone()).await?;
        let t = a.tracks.iter().find(|t| t.n == n).context("No such track on that album")?;
        // A track the album's page gives no stream for: its own page read now, as it is played (O4).
        let s = match (&t.stream, &t.page) {
            (Some(s), _) => s.clone(),
            (None, Some(p)) => self.track_stream(&a.url, n, p, by.clone()).await?.context("That track does not stream on Bandcamp")?,
            (None, None) => bail!("That track does not stream on Bandcamp"),
        };
        let media = self.media_for(&s).context("That track's stream is not on Bandcamp's own servers")?;
        let mut req = media.get(&s).timeout(Duration::from_secs(60 * 60));
        if let Some(r) = range {
            req = req.header(reqwest::header::RANGE, r);
        }
        let resp = crate::app::outside::stream(crate::app::outside::Source::Bandcamp, by, req).await.context("cannot reach Bandcamp")?;
        if !resp.status().is_success() {
            // An address expired early: read the page again next time.
            self.kept.lock().unwrap_or_else(|p| p.into_inner()).remove(&a.url);
            bail!("Bandcamp answered {}", resp.status());
        }
        Ok((resp, t.duration_secs))
    }

    /// The client a stream is fetched with: Bandcamp's own media hosts only (O1), as a page's data could name any address and a stream
    /// goes back to the listener whole, or a first hop on Bandcamp's own stream hosts, followed on to its media hosts only (Y10,
    /// `Purpose::starts_at`); none for any other address. Tests: their media hosts' streams answered by the App's fake (G4).
    fn media_for(&self, stream: &str) -> Option<reqwest::Client> {
        reqwest::Url::parse(stream).is_ok_and(|u| cratarr_store::app::reach::Purpose::BandcampMedia.starts_at(&u)).then(|| self.media.clone())
    }

    /// A track's stream from its own page (O4: read as it is played), kept on its album while the album is kept.
    async fn track_stream(&self, album: &str, n: u32, page: &str, by: crate::app::outside::By) -> Result<Option<String>> {
        let stream = parse_album(&self.text(page, by).await?, page)?.tracks.into_iter().next().and_then(|t| t.stream);
        if let Some(s) = &stream
            && let Some((_, a, _)) = self.kept.lock().unwrap_or_else(|p| p.into_inner()).get_mut(album)
            && let Some(t) = a.tracks.iter_mut().find(|t| t.n == n)
        {
            t.stream = Some(s.clone());
        }
        Ok(stream)
    }

    /// An album page's facts as kept from its last read, reading nothing (SCENARIOS-LOOKUPS LK.P3: a Want names its record by what is
    /// kept, never by a read in its handler). None where it was not read.
    pub fn kept_album(&self, url: &str) -> Option<Album> {
        let url = album_page(url)?;
        self.kept.lock().unwrap_or_else(|p| p.into_inner()).get(&url).map(|(_, a, _)| a.clone())
    }

    /// An album taken as read, as if its page had just been read (a fake Bandcamp's, in tests).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn keep(&self, album: Album) {
        let url = album_page(&album.url).unwrap_or_else(|| album.url.clone());
        self.kept.lock().unwrap_or_else(|p| p.into_inner()).insert(url, (Instant::now(), album, false));
    }

    /// An account's albums from its own page, read through its link (SCENARIOS-DC3 ENT.15, LBA: an artist's or a label's Bandcamp page
    /// is reached only by a link Cratarr holds, never a search box asked by a name): the account's home page read in Bandcamp's turn,
    /// its albums as it lists them (`parse_account`): each once, in its order, with its cover; one on another host too.
    pub async fn account_albums(&self, account_page: &str, by: crate::app::outside::By) -> Result<Vec<AccountAlbum>> {
        let home = page(account_page).context("Not a page on Bandcamp")?;
        Ok(parse_account(&self.text(&home, by).await?, &home))
    }


}

/// What an artist's list may ask of Bandcamp (F14, LBA; K6): an account's albums, by the page a link Cratarr holds names, and
/// nothing else: no search box, no album page, no stream. Never a search is what it can't be asked, not what a list remembers:
///
/// ```compile_fail
/// fn asked(pages: cratarr_outside::bandcamp::AccountPages, by: cratarr_outside::app::outside::By) {
///     let _ = pages.album("https://kite.bandcamp.com/album/pier", by);
/// }
/// ```
///
/// Its one question compiles: the twin says the path above is right, so the `compile_fail` fails for the question, never a name.
///
/// ```no_run
/// fn asked(pages: cratarr_outside::bandcamp::AccountPages, by: cratarr_outside::app::outside::By) {
///     let _ = pages.account_albums("https://kite.bandcamp.com", by);
/// }
/// ```
#[derive(Clone, Copy)]
pub struct AccountPages(&'static Bandcamp);

impl Bandcamp {
    /// The one reader, narrowed to an artist's list's one question (`AccountPages`).
    pub fn account_pages() -> AccountPages {
        AccountPages(Self::get())
    }
}

impl AccountPages {
    /// An account's albums from its own page (`Bandcamp::account_albums`).
    pub async fn account_albums(&self, account_page: &str, by: crate::app::outside::By) -> Result<Vec<AccountAlbum>> {
        self.0.account_albums(account_page, by).await
    }
}

/// An album an account's own page lists (`parse_account`): its title, its album page, and its cover where the page shows one, at the
/// size Cratarr keeps Bandcamp's covers (`_16`, 700 px; the owner 2026-12-07: Not in your library showed these rows without).
#[derive(Debug, Clone, PartialEq)]
pub struct AccountAlbum {
    pub title: String,
    pub page: String,
    pub cover: Option<String>,
}

/// An account's albums as its own home page lists them (ENT.15, LBA): each item of its music grid whose link is an album page, on
/// the account's own address (`/album/…`, made whole by `home`) or another's, and the items its page carries as data
/// (`data-client-items`, the grid's rest), each once, in the page's order. Each with its art: a grid item's image (its `img src`,
/// or a lazy one's `data-original`), a data item's `art_id`. Tracks and anything else left out. Pure.
pub fn parse_account(html: &str, home: &str) -> Vec<AccountAlbum> {
    let Ok(base) = reqwest::Url::parse(home) else { return Vec::new() };
    let Some(at) = html.find("id=\"music-grid\"").or_else(|| html.find("id='music-grid'")) else { return Vec::new() };
    let whole = |href: &str| {
        let u = base.join(&unescape(href.trim())).ok()?;
        let p = album_page(u.as_str())?;
        reqwest::Url::parse(&p).ok().filter(|u| u.path().starts_with("/album/")).map(|_| p)
    };
    let mut out: Vec<AccountAlbum> = Vec::new();
    let mut put = |title: String, page: String, cover: Option<String>| {
        if !title.is_empty() && !out.iter().any(|a| a.page == page) {
            out.push(AccountAlbum { title, page, cover });
        }
    };
    // The grid's own tag carries the rest of its items as data (`data-client-items`).
    let tag_start = html[..at].rfind('<').unwrap_or(at);
    let tag = &html[tag_start..html[at..].find('>').map_or(html.len(), |n| at + n)];
    let grid = &html[at..html[at..].find("</ol>").map_or(html.len(), |n| at + n)];
    for item in grid.split("<li").skip(1) {
        let Some(href) = attribute(item, "href") else { continue };
        let Some(page) = whole(&href) else { continue };
        let title = between(item, "class=\"title\">", "</p>").unwrap_or_default();
        let title = title.split("<br").next().unwrap_or_default();
        // A lazy image's own address waits in `data-original`, its `src` a blank.
        let art = attribute(item, "data-original").or_else(|| attribute(item, "src")).map(|a| unescape(a.trim())).filter(|a| a.contains("bcbits.com/img/"));
        put(unescape(&plain_text(title)), page, art.map(|a| sized(&a, 16)));
    }
    #[derive(Deserialize)]
    struct Item {
        #[serde(default)]
        page_url: String,
        #[serde(default)]
        title: String,
        #[serde(default)]
        art_id: Option<u64>,
    }
    if let Some(data) = attribute(tag, "data-client-items")
        && let Ok(items) = serde_json::from_str::<Vec<Item>>(&unescape(&data))
    {
        for i in items {
            if let Some(page) = whole(&i.page_url) {
                put(i.title.split_whitespace().collect::<Vec<_>>().join(" "), page, i.art_id.map(|id| format!("https://f4.bcbits.com/img/a{id:010}_16.jpg")));
            }
        }
    }
    out
}

/// An item's text as a grid writes it: its tags left out, its spaces made single.
fn plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}


// ---- The pages

#[derive(Deserialize)]
struct Tralbum {
    #[serde(default)]
    artist: Option<String>,
    #[serde(default)]
    album_release_date: Option<String>,
    #[serde(default)]
    current: Option<Current>,
    #[serde(default)]
    trackinfo: Vec<TrackInfo>,
}

#[derive(Deserialize, Default)]
struct Current {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    artist: Option<String>,
    #[serde(default)]
    about: Option<String>,
    #[serde(default)]
    credits: Option<String>,
    #[serde(default)]
    release_date: Option<String>,
}

#[derive(Deserialize)]
struct TrackInfo {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    artist: Option<String>,
    #[serde(default)]
    track_num: Option<u32>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    file: Option<HashMap<String, Option<String>>>,
    #[serde(default)]
    title_link: Option<String>,
}

/// An album's page: its `data-tralbum`, its cover.
pub fn parse_album(html: &str, url: &str) -> Result<Album> {
    let data = attribute(html, "data-tralbum").context("Bandcamp's page has no album data")?;
    let t: Tralbum = serde_json::from_str(&unescape(&data)).context("Bandcamp's album data was not understood")?;
    let current = t.current.unwrap_or_default();
    let artist = current.artist.or(t.artist).unwrap_or_default();
    let base = reqwest::Url::parse(url).ok();
    let tracks = t
        .trackinfo
        .into_iter()
        .enumerate()
        .map(|(i, x)| {
            let stream = x.file.and_then(|f| f.get("mp3-128").cloned().flatten()).map(|s| if s.starts_with("//") { format!("https:{s}") } else { s });
            Track {
                n: x.track_num.filter(|&n| n > 0).unwrap_or(i as u32 + 1),
                title: x.title.unwrap_or_default(),
                artist: x.artist.filter(|a| !a.is_empty() && *a != artist),
                duration_secs: x.duration.filter(|&d| d > 0.0),
                stream,
                page: x.title_link.and_then(|l| base.as_ref()?.join(&l).ok()).and_then(|u| page(u.as_str())),
            }
        })
        .collect();
    let cover = meta(html, "og:image").map(|c| large(&c));
    // The rest of what the page says of the album (0.9.2, the owner: its panel "as much as our own panel"): the date, its
    // label and tags from its schema.org description, its about and credits from its own data.
    let ld = ld_json(html);
    let released = current
        .release_date
        .as_deref()
        .or(t.album_release_date.as_deref())
        .and_then(iso_date)
        .or_else(|| ld.as_ref().and_then(|l| l["datePublished"].as_str()).and_then(iso_date));
    let label = ld
        .as_ref()
        .and_then(|l| l["publisher"]["name"].as_str())
        .map(str::trim)
        .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case(&artist))
        .map(str::to_string);
    let mut tags: Vec<String> = Vec::new();
    let words: Vec<String> = match ld.as_ref().map(|l| &l["keywords"]) {
        Some(serde_json::Value::Array(a)) => a.iter().filter_map(|k| k.as_str().map(str::to_string)).collect(),
        Some(serde_json::Value::String(s)) => s.split(',').map(str::to_string).collect(),
        _ => Vec::new(),
    };
    for w in words.iter().map(|w| w.trim()).filter(|w| !w.is_empty()) {
        if !tags.iter().any(|t| t.eq_ignore_ascii_case(w)) {
            tags.push(w.to_string());
        }
    }
    let text = |s: Option<String>| s.map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    Ok(Album {
        url: url.to_string(),
        title: current.title.unwrap_or_default(),
        artist,
        cover,
        tracks,
        released,
        label,
        account: meta(html, "og:site_name").map(|a| a.trim().to_string()).filter(|a| !a.is_empty()),
        about: text(current.about),
        credits: text(current.credits),
        tags,
    })
}

/// The page's own description of the album (schema.org's, its ld+json script).
fn ld_json(html: &str) -> Option<serde_json::Value> {
    let at = html.find("application/ld+json")?;
    let start = at + html[at..].find('>')? + 1;
    let end = start + html[start..].find("</script>")?;
    serde_json::from_str(html[start..end].trim()).ok()
}

/// A date as Bandcamp writes it ("17 May 2019 00:00:00 GMT", or already "2019-05-17…") as "2019-05-17".
fn iso_date(s: &str) -> Option<String> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let s = s.trim();
    if s.len() >= 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-' {
        return Some(s[..10].to_string());
    }
    let mut w = s.split_whitespace();
    let day: u32 = w.next()?.parse().ok()?;
    let month = w.next()?.get(..3)?.to_ascii_lowercase();
    let m = MONTHS.iter().position(|x| *x == month)? + 1;
    let year: u32 = w.next()?.parse().ok()?;
    (1..=31).contains(&day).then(|| format!("{year:04}-{m:02}-{day:02}"))
}

/// A cover's address at Bandcamp's large size (`_10`, 1200 px), from any size's.
fn large(cover: &str) -> String {
    sized(cover, 10)
}

/// A cover's address at one of Bandcamp's sizes (`_10` 1200 px, `_16` 700 px), from any size's.
fn sized(cover: &str, n: u32) -> String {
    match cover.strip_suffix(".jpg").and_then(|c| c.rsplit_once('_')) {
        Some((base, size)) if !size.is_empty() && size.chars().all(|c| c.is_ascii_digit()) => format!("{base}_{n}.jpg"),
        _ => cover.to_string(),
    }
}

/// The names a Want with a Bandcamp page names its record by (W1): the album as Bandcamp lists it, its own artist (not a track's,
/// which a track's menu sends), a label's release sorted out with the page's account as the label (`label_release`), its publisher
/// credited where that names none. The page not read (Bandcamp's bot check among the reasons) leaves the names sent, sorted out as
/// names alone are: nothing is done to get past the check. Pure.
pub fn named_by_page(read: Option<&Album>, artist: &str, title: &str) -> Named {
    match read.filter(|a| !a.artist.trim().is_empty() && !a.title.trim().is_empty()) {
        Some(a) => {
            let mut named = label_release(&a.artist, &a.title, a.account.as_deref());
            if named.label.is_none() {
                named.label = a.label.clone();
            }
            named
        }
        None => label_release(artist, title, None),
    }
}

/// How long Bandcamp is left alone after its 429 or 503: its Retry-After where it says (to its turn's `longest`, PC3), else
/// `BACK_OFF`.
fn back_off(headers: &reqwest::header::HeaderMap, now: i64) -> Duration {
    crate::app::turn::retry_after(headers, now, crate::app::turn::BANDCAMP.longest).unwrap_or(BACK_OFF)
}

/// What Bandcamp's answer of `status` comes to (TN.1): its 429 and 503 the pause they ask for, until its back-off is out; any other
/// refusal by its status, in its words ("Bandcamp answered 404 Not Found"). Pure.
pub fn refusal(status: reqwest::StatusCode, headers: &reqwest::header::HeaderMap, now: i64) -> anyhow::Error {
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS || status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
        let until = now + back_off(headers, now).as_secs() as i64;
        return crate::app::turn::Paused { source: crate::app::turn::BANDCAMP.name, until }.into();
    }
    crate::app::turn::Refused::new(crate::app::turn::BANDCAMP.name, status, format!("Bandcamp answered {status}")).into()
}

/// Bandcamp answered with its bot check (a "Client Challenge" page) in place of the page asked for: the page is not read, and
/// says so. Nothing is done to get past it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotRead;

impl std::fmt::Display for NotRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("not read: Bandcamp answered with its bot check")
    }
}

impl std::error::Error for NotRead {}

/// Whether a read failed for Bandcamp's bot check (`NotRead`), to show as "not read".
#[cfg_attr(not(test), allow(dead_code))] // a label's page (C56)
pub fn not_read(e: &anyhow::Error) -> bool {
    e.is::<NotRead>()
}

/// Whether a page Bandcamp sent is its bot check, not the page asked for: its title, or the check's own assets, near its top.
/// Pure.
pub fn is_check(html: &str) -> bool {
    ["<title>Client Challenge</title>", "/_fs-ch-"].iter().any(|mark| html.find(mark).is_some_and(|at| at < 4096))
}

/// An attribute's value (`name="…"` or `name='…'`), as it is written (still escaped).
fn attribute(html: &str, name: &str) -> Option<String> {
    let at = html.find(&format!("{name}="))? + name.len() + 1;
    let rest = &html[at..];
    let q = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &rest[1..];
    Some(rest[..rest.find(q)?].to_string())
}

/// A `<meta property="…" content="…">`'s content.
fn meta(html: &str, property: &str) -> Option<String> {
    let at = html.find(&format!("property=\"{property}\""))?;
    let tag_start = html[..at].rfind('<')?;
    let tag = &html[tag_start..tag_start + html[tag_start..].find('>')?];
    between(tag, "content=\"", "\"").map(|c| unescape(&c)).filter(|c| !c.is_empty())
}

fn between(s: &str, from: &str, to: &str) -> Option<String> {
    let a = s.find(from)? + from.len();
    let b = s[a..].find(to)?;
    Some(s[a..a + b].to_string())
}

/// HTML's entities read: the named few a page escapes with, and numbered ones.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.char_indices().take(12).find(|&(_, c)| c == ';').map(|(i, _)| i) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let c = match name {
            "quot" => Some('"'),
            "amp" => Some('&'),
            "apos" => Some('\''),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "nbsp" => Some(' '),
            _ if name.starts_with("#x") || name.starts_with("#X") => u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32),
            _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    /// CN4: an answer's pages, at one read: a page read with nothing to hear is not shown (its normal form, whatever the answer
    /// carries); one with a track to hear, or never read, is. G1: none at all while Bandcamp is switched off.
    #[test]
    fn a_page_read_with_nothing_to_hear_is_not_shown() {
        let cat = cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap();
        let (silent, heard, unread) = ("https://quay.bandcamp.com/album/silent", "https://quay.bandcamp.com/album/heard", "https://quay.bandcamp.com/album/unread");
        cat.keep_bandcamp_page(silent, 0, 1).unwrap();
        cat.keep_bandcamp_page(heard, 2, 1).unwrap();
        let mut pages = [Some(format!("{silent}?from=discover")), Some(heard.to_string()), Some(unread.to_string()), None];
        super::shown_all_if(&cat, pages.iter_mut(), true);
        assert_eq!(pages, [None, Some(heard.to_string()), Some(unread.to_string()), None]);
        let mut off = [Some(heard.to_string())];
        super::shown_all_if(&cat, off.iter_mut(), false);
        assert_eq!(off, [None], "switched off");
    }

    use super::*;
        use cratarr_store::{bandcamp_ids::album_page, bandcamp_ids::is_preview, bandcamp_ids::label_release, bandcamp_ids::page, bandcamp_ids::read_id};

    /// RN2.4 (TP7, red first): Bandcamp out of reach (its connection refused, on this machine's closed port 1) is counted as
    /// unreachable at its one send point (`send`): the first two are told as they are, the third in a row holds its turn for its
    /// unreachability, and the caller is told the pause. Its hold lifted after, as Bandcamp switched on again lifts it.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn bandcamp_out_of_reach_is_held_as_unreachable() {
        use crate::app::turn::class;
        use cratarr_domain::failures::Failure;
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let reader = Bandcamp::new().unwrap();
        let ask = || reader.send(|c| c.get("http://127.0.0.1:1/album/x"), crate::app::outside::By::for_tests());
        let (first, second, third) = (ask().await.unwrap_err(), ask().await.unwrap_err(), ask().await.unwrap_err());
        let out = crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).out();
        crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).lift(None);
        assert!(matches!(class(&first), Failure::Away(_)) && matches!(class(&second), Failure::Away(_)), "{first:#} / {second:#}");
        assert!(matches!(class(&third), Failure::Paused { .. }), "the third holds: {third:#}");
        assert!(out.is_some_and(|o| o.unreachable), "held for its unreachability");
    }

    /// ENT.15, LBA (3a-4): an account's albums read from its own home page, through its link, never Bandcamp's search box. Sigur Rós'
    /// page as Bandcamp serves it: its grid's two albums (one with its artist named beside the title), a track (left out), an album on
    /// another host (the label's, kept), an album the grid's data carries beyond its first items; each once, in the page's order, made
    /// whole on the account's own address. A page with no grid lists none. Red first: the stub reads nothing.
    #[test]
    fn an_accounts_albums_are_read_from_its_own_page() {
        let home = "https://sigurros.bandcamp.com/";
        let html = r#"<html><body>
<ol id="music-grid" class="editable-grid music-grid" data-client-items="[{&quot;page_url&quot;:&quot;/album/valtari&quot;,&quot;title&quot;:&quot;Valtari&quot;,&quot;type&quot;:&quot;album&quot;},{&quot;page_url&quot;:&quot;/album/takk&quot;,&quot;title&quot;:&quot;Takk...&quot;,&quot;type&quot;:&quot;album&quot;}]">
<li data-item-id="album-1" class="music-grid-item square first-four"><a href="/album/-"><div class="art"></div><p class="title">( )</p></a></li>
<li data-item-id="album-2" class="music-grid-item square first-four"><a href="/album/takk"><div class="art"></div><p class="title">Takk...<br><span class="artist-override">Sigur R&oacute;s</span></p></a></li>
<li data-item-id="track-3" class="music-grid-item square"><a href="/track/hoppipolla"><p class="title">Hopp&iacute;polla</p></a></li>
<li data-item-id="album-4" class="music-grid-item square"><a href="https://krunkrecords.bandcamp.com/album/route-one?label=1"><p class="title">Route One</p></a></li>
</ol></body></html>"#;
        assert_eq!(
            parse_account(html, home).into_iter().map(|a| (a.title, a.page)).collect::<Vec<_>>(),
            vec![
                ("( )".to_string(), "https://sigurros.bandcamp.com/album/-".to_string()),
                ("Takk...".to_string(), "https://sigurros.bandcamp.com/album/takk".to_string()),
                ("Route One".to_string(), "https://krunkrecords.bandcamp.com/album/route-one".to_string()),
                ("Valtari".to_string(), "https://sigurros.bandcamp.com/album/valtari".to_string()),
            ]
        );
        assert_eq!(parse_account("<html><body><p>Nothing here.</p></body></html>", home), Vec::new(), "no grid, none");
    }

    /// 0.18.12 (the owner 2026-12-07): an account's albums carry their covers from its own page, so its artist's Not in your
    /// library shows them (Wonder Waltz (LCD57) showed none, its own page a cover). The grid's first items' `img src`, the rest's lazy
    /// `data-original`, an item its data carries beyond them by its `art_id`; each at the size Cratarr keeps Bandcamp's covers
    /// (`_16`, 700 px). An item without art has none. Red first: the page's art was dropped.
    #[test]
    fn an_accounts_albums_carry_their_covers() {
        let home = "https://susumuyokota.bandcamp.com/";
        let html = r#"<html><body>
<ol id="music-grid" class="editable-grid music-grid" data-client-items="[{&quot;page_url&quot;:&quot;/album/will-skintone-edition&quot;,&quot;title&quot;:&quot;Will (Skintone Edition)&quot;,&quot;art_id&quot;:42,&quot;type&quot;:&quot;album&quot;}]">
<li data-item-id="album-1" class="music-grid-item square first-four">
    <a href="/album/wonder-waltz-lcd57">
        <div class="art">
            <img src="https://f4.bcbits.com/img/a0123456789_2.jpg" alt="" />
        </div>
        <p class="title">
            Wonder Waltz (LCD57)
        </p>
    </a>
</li>
<li data-item-id="album-2" class="music-grid-item square">
    <a href="/album/sakura-skintone-edition">
        <div class="art">
            <img class="lazy" src="/img/0.gif" data-original="https://f4.bcbits.com/img/a0987654321_2.jpg" alt="" />
        </div>
        <p class="title">Sakura (Skintone Edition)</p>
    </a>
</li>
<li data-item-id="album-3" class="music-grid-item square"><a href="/album/laputa-skintone-edition"><p class="title">Laputa (Skintone Edition)</p></a></li>
</ol></body></html>"#;
        let at = |page: &str, cover: Option<&str>| (format!("https://susumuyokota.bandcamp.com/album/{page}"), cover.map(str::to_string));
        let read: Vec<(String, Option<String>)> = parse_account(html, home).into_iter().map(|a| (a.page, a.cover)).collect();
        assert_eq!(
            read,
            vec![
                at("wonder-waltz-lcd57", Some("https://f4.bcbits.com/img/a0123456789_16.jpg")),
                at("sakura-skintone-edition", Some("https://f4.bcbits.com/img/a0987654321_16.jpg")),
                at("laputa-skintone-edition", None),
                at("will-skintone-edition", Some("https://f4.bcbits.com/img/a0000000042_16.jpg")),
            ]
        );
    }

    #[test]
    fn a_previews_id_holds_its_album_and_number() {
        let id = track_id("https://air.bandcamp.com/album/moon-safari", 3);
        assert!(is_preview(&id) && !is_preview("tr-1"));
        assert!(id[3..].chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'), "safe in a path");
        assert_eq!(read_id(&id), Some(("https://air.bandcamp.com/album/moon-safari".into(), 3)));
        assert_eq!(read_id(&track_id("https://evil.example/album/x", 1)), None, "only Bandcamp's own pages");
        assert_eq!(read_id("bc.!!"), None);
    }

    #[test]
    fn only_bandcamps_own_pages_are_read() {
        assert_eq!(album_page("http://air.bandcamp.com/album/moon-safari?from=search#x").as_deref(), Some("https://air.bandcamp.com/album/moon-safari"));
        assert!(album_page("https://air.bandcamp.com/music").is_none(), "not an album");
        assert!(album_page("https://bandcamp.com.evil.example/album/x").is_none());
        assert!(album_page("https://music.airband.example/album/x").is_none(), "an artist's own domain is left to its link");
        assert!(page("https://air.bandcamp.com").is_some());
    }

    /// Y11: a Bandcamp page written with a port is made plain without it: its own page at Bandcamp's usual address.
    #[test]
    fn a_bandcamp_page_loses_its_port() {
        assert_eq!(album_page("https://air.bandcamp.com:8443/album/moon-safari").as_deref(), Some("https://air.bandcamp.com/album/moon-safari"));
        assert_eq!(page("http://air.bandcamp.com:8080/").as_deref(), Some("https://air.bandcamp.com/"));
        assert_eq!(page("http://air.bandcamp.com:443/music").as_deref(), Some("https://air.bandcamp.com/music"));
    }

    #[test]
    fn an_albums_page_gives_its_tracks_and_their_streams() {
        let data = r#"{"artist":"Air","current":{"title":"Moon Safari","artist":"Air"},"trackinfo":[
            {"title":"La Femme d'Argent","track_num":1,"duration":428.5,"file":{"mp3-128":"https://t4.bcbits.com/stream/a/mp3-128/1?p=0&t=x"},"title_link":"/track/la-femme"},
            {"title":"Sexy Boy","track_num":2,"duration":298.0,"file":null,"title_link":"/track/sexy-boy"},
            {"title":"Kelly","artist":"Guest","track_num":3,"duration":0,"file":{"mp3-128":"//t4.bcbits.com/stream/c"}}]}"#;
        let esc = data.replace('&', "&amp;").replace('"', "&quot;");
        let html = format!(r#"<html><head><meta property="og:image" content="https://f4.bcbits.com/img/a1_10.jpg"></head><body><script data-tralbum="{esc}"></script></body></html>"#);
        let a = parse_album(&html, "https://air.bandcamp.com/album/moon-safari").unwrap();
        assert_eq!((a.title.as_str(), a.artist.as_str()), ("Moon Safari", "Air"));
        assert_eq!(a.cover.as_deref(), Some("https://f4.bcbits.com/img/a1_10.jpg"));
        assert_eq!(a.tracks.len(), 3);
        assert_eq!(a.tracks[0].stream.as_deref(), Some("https://t4.bcbits.com/stream/a/mp3-128/1?p=0&t=x"));
        assert_eq!(a.tracks[0].duration_secs, Some(428.5));
        assert_eq!(a.tracks[1].stream, None);
        assert_eq!(a.tracks[1].page.as_deref(), Some("https://air.bandcamp.com/track/sexy-boy"));
        assert_eq!(a.tracks[2].stream.as_deref(), Some("https://t4.bcbits.com/stream/c"), "a page's own scheme");
        assert_eq!(a.tracks[2].artist.as_deref(), Some("Guest"));
        assert_eq!(a.tracks[2].duration_secs, None);
        assert!(parse_album("<html></html>", "https://air.bandcamp.com/album/x").is_err());
        assert_eq!((a.released, a.label, a.about, a.tags.len()), (None, None, None, 0), "a page that says no more");
    }

    #[test]
    fn an_albums_page_says_when_it_came_out_its_label_its_tags_and_about() {
        let data = r#"{"artist":"Air","album_release_date":"01 Jan 1998 00:00:00 GMT","current":{"title":"Moon Safari","release_date":"16 Jan 1998 00:00:00 GMT","about":"  Their first album.  ","credits":"Produced by Air"},"trackinfo":[]}"#;
        let esc = data.replace('"', "&quot;");
        let ld = r#"{"@type":"MusicAlbum","publisher":{"name":"Source"},"keywords":["electronic","Electronic","downtempo"," Paris "]}"#;
        let html = format!(r#"<meta property="og:image" content="https://f4.bcbits.com/img/a1_16.jpg"><script type="application/ld+json">{ld}</script><script data-tralbum="{esc}"></script>"#);
        let a = parse_album(&html, "https://air.bandcamp.com/album/moon-safari").unwrap();
        assert_eq!(a.released.as_deref(), Some("1998-01-16"), "the album's own date first");
        assert_eq!(a.label.as_deref(), Some("Source"));
        assert_eq!(a.about.as_deref(), Some("Their first album."));
        assert_eq!(a.credits.as_deref(), Some("Produced by Air"));
        assert_eq!(a.tags, ["electronic", "downtempo", "Paris"], "each once, trimmed");
        assert_eq!(a.cover.as_deref(), Some("https://f4.bcbits.com/img/a1_10.jpg"), "the large size");
        assert_eq!(iso_date("2019-05-17T00:00:00Z").as_deref(), Some("2019-05-17"));
        assert_eq!(iso_date("5 Sept 2003 00:00:00 GMT").as_deref(), Some("2003-09-05"));
        assert_eq!(iso_date("someday"), None);
        let own = format!(r#"<script type="application/ld+json">{{"publisher":{{"name":"Air"}}}}</script><script data-tralbum="{esc}"></script>"#);
        assert_eq!(parse_album(&own, "https://air.bandcamp.com/album/x").unwrap().label, None, "the artist's own page is no label");
    }

    /// S12: a release named the way a label's own account names its artists' is sorted out by one rule. The owner's case and
    /// its counter-cases: a real artist whose title has a dash, a closing "(Remastered)" that names no label, a compilation
    /// of the label's own.
    #[test]
    fn a_labels_release_is_named_by_one_rule() {
        let named = |artist: &str, title: &str, label: Option<&str>| {
            let n = label_release(artist, title, label);
            (n.artist, n.title, n.label)
        };
        let up = Some("Up Records".to_string());
        assert_eq!(named("Up Records", "GROUCH - further (Up Records)", None), ("GROUCH".into(), "further".into(), up.clone()), "the label credits itself");
        assert_eq!(named("Up Records", "GROUCH - further (Up Records)", Some("Up Records")), ("GROUCH".into(), "further".into(), up.clone()));
        assert_eq!(named("Up Records", "GROUCH \u{2013} further", Some("up records")), ("GROUCH".into(), "further".into(), up.clone()), "the account known as the label");
        assert_eq!(named("Kite Theory", "Night Walks - Part One", Some("Up Records")), ("Kite Theory".into(), "Night Walks - Part One".into(), None), "a real artist's dash");
        assert_eq!(named("Kite Theory", "Night Walks - Part One", None), ("Kite Theory".into(), "Night Walks - Part One".into(), None));
        assert_eq!(named("Up Records", "GROUCH - further (Remastered)", Some("Up Records")), ("GROUCH".into(), "further (Remastered)".into(), up.clone()), "brackets that name no label stay");
        assert_eq!(named("Up Records", "GROUCH - further (Remastered)", None), ("Up Records".into(), "GROUCH - further (Remastered)".into(), None), "nothing says it is a label's");
        assert_eq!(named("Up Records", "Summer Sampler 2019", Some("Up Records")), ("Up Records".into(), "Summer Sampler 2019".into(), up.clone()), "the label's own compilation");
        assert_eq!(named("Up Records", "Summer Sampler (Up Records)", Some("Up Records")), ("Up Records".into(), "Summer Sampler".into(), up), "its compilation, the label known");
    }

    /// R18 (F10): a title closing on its own artist's name in brackets is no label's release unless it is "Artist - Title": a
    /// band's "Live (Orbit Lane)" stays as named, and so does a compilation crediting itself with no label known; the owner's
    /// case is still sorted out.
    #[test]
    fn a_title_closing_on_its_own_artist_is_no_labels_release() {
        let named = |artist: &str, title: &str| {
            let n = label_release(artist, title, None);
            (n.artist, n.title, n.label)
        };
        assert_eq!(named("Orbit Lane", "Live (Orbit Lane)"), ("Orbit Lane".into(), "Live (Orbit Lane)".into(), None));
        assert_eq!(named("ORBIT LANE", "Live - Encore (Orbit Lane)"), ("Live".into(), "Encore".into(), Some("ORBIT LANE".to_string())), "an \"Artist - Title\" closing on it");
        assert_eq!(named("Up Records", "Summer Sampler (Up Records)"), ("Up Records".into(), "Summer Sampler (Up Records)".into(), None));
        assert_eq!(named("Up Records", "GROUCH - further (Up Records)"), ("GROUCH".into(), "further".into(), Some("Up Records".to_string())));
    }

    /// S12: Bandcamp's bot check in place of a page (a stand-in written here, not a captured one) is not read: told apart from
    /// a page, and said as such; a page that merely mentions a challenge further down is a page.
    /// O4: Bandcamp switched off is asked nothing: an account's page, an album not kept, a stream. Its switch and its hold, which every read of
    /// Bandcamp's checks, are changed under the one test lock (`switches::TEST_STATE`, Y12).
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn bandcamp_switched_off_is_asked_nothing() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, false);
        let bc = Bandcamp::new().unwrap();
        let said = bc.account_albums("https://glassharbour.bandcamp.com", crate::app::outside::By::for_tests()).await.unwrap_err().to_string();
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, was);
        assert_eq!(said, "Bandcamp is switched off");
    }

    /// Y12: Bandcamp switched off, its streams stop too, as the switch says: an album kept in memory plays nothing.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn with_bandcamp_off_its_streams_stop() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let (page, stream) = ("https://glassharbour.bandcamp.com/album/low-tide", "https://t4.bcbits.com/stream/low-tide/1");
        let bc = Bandcamp::new().unwrap();
        let track = Track { n: 1, title: "Ebb".into(), artist: None, duration_secs: None, stream: Some(stream.into()), page: None };
        bc.keep(Album { url: page.into(), title: "Low Tide".into(), artist: "Glass Harbour".into(), cover: None, tracks: vec![track], released: None, label: None, account: None, about: None, credits: None, tags: Vec::new() });
        let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, false);
        let played = bc.stream(page, 1, None, crate::app::outside::By::for_tests()).await.map(|_| ());
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, was);
        assert_eq!(played.unwrap_err().to_string(), "Bandcamp is switched off");
    }

    /// Y8: the day's hold after the check survives a restart: kept in its row as it is set (RN's R4), taken up again at start.
    #[tokio::test]
    async fn the_bandcamp_hold_survives_a_restart() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let was = crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).as_held();
        let ud = cratarr_store::journal::Journal::open(None).unwrap();
        let now = cratarr_store::app::moment::now_secs();
        hold_in(&crate::app::outside::Outside::for_tests(), Some(&ud));
        crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).lift(None);
        hold_kept(&crate::app::outside::Outside::for_tests(), &ud);
        let until = held_until(&crate::app::outside::Outside::for_tests(), now);
        crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).put_back(was);
        assert!(until.is_some_and(|u| u >= now + CHECK_HOLD_SECS), "taken up again at start: {until:?}");
    }

    /// V8 (the review of run 8b, finding 8): a kept hold is taken up for a day from now at most: one kept while the clock ran a month
    /// ahead is cut to a day, in its row too.
    #[tokio::test]
    async fn a_kept_hold_beyond_a_day_is_cut_to_a_day() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let was = crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).as_held();
        let ud = cratarr_store::journal::Journal::open(None).unwrap();
        let now = cratarr_store::app::moment::now_secs();
        ud.set_pause(&cratarr_store::intake::Pause { source: "bandcamp".into(), until: now + 30 * 86_400, why: None, own: true }).unwrap();
        crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).lift(None);
        hold_kept(&crate::app::outside::Outside::for_tests(), &ud);
        let until = held_until(&crate::app::outside::Outside::for_tests(), now);
        crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).put_back(was);
        let kept = ud.pause("bandcamp").unwrap().map(|p| p.until);
        let a_day = now + CHECK_HOLD_SECS..=now + CHECK_HOLD_SECS + 60;
        assert!(until.is_some_and(|u| a_day.contains(&u)), "a day from now: {until:?}");
        assert!(kept.is_some_and(|k| a_day.contains(&k)), "kept cut too: {kept:?}");
    }

    /// U11 (the review of 8c/8d's nits): a hold set in memory while the clock ran ahead is cut to a day from now as it is read, and
    /// held so: a day on, it is over.
    #[tokio::test]
    async fn a_hold_set_while_the_clock_ran_ahead_is_a_day_at_most() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let was = crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).as_held();
        let now = cratarr_store::app::moment::now_secs();
        crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).lift(None);
        crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).hold_until(now + 200 * 86_400, None);
        let until = held_until(&crate::app::outside::Outside::for_tests(), now);
        let after = held_until(&crate::app::outside::Outside::for_tests(), now + CHECK_HOLD_SECS + 1);
        crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).put_back(was);
        assert_eq!(until, Some(now + CHECK_HOLD_SECS), "a day from now");
        assert_eq!(after, None, "a day on: over");
    }

    /// V8: an administrator switching Bandcamp on again lifts its hold, in memory and in its row: it is asked again at once, and a
    /// restart takes up nothing. Switched off, the hold stays.
    #[tokio::test]
    async fn switching_bandcamp_on_again_lifts_its_hold() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let was = crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).as_held();
        let ud = cratarr_store::journal::Journal::open(None).unwrap();
        let now = cratarr_store::app::moment::now_secs();
        hold_in(&crate::app::outside::Outside::for_tests(), Some(&ud));
        switched(&crate::app::outside::Outside::for_tests(), Some(&ud), false);
        let off = held_until(&crate::app::outside::Outside::for_tests(), now);
        switched(&crate::app::outside::Outside::for_tests(), Some(&ud), true);
        let on = held_until(&crate::app::outside::Outside::for_tests(), now);
        hold_kept(&crate::app::outside::Outside::for_tests(), &ud);
        let restarted = held_until(&crate::app::outside::Outside::for_tests(), now);
        crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).put_back(was);
        assert!(off.is_some(), "switched off: held still");
        assert_eq!((on, restarted), (None, None), "switched on: asked again, and a restart takes up nothing");
    }

    /// Y8: a read waiting in line when the check comes is not sent: it looks at the hold again in its turn.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_read_waiting_when_the_check_comes_is_not_sent() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let was = crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).as_held();
        let bc = Bandcamp::new().unwrap();
        // In line behind a read just taken: the next goes a second on.
        crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).turn().await;
        let waiting = bc.send(|c| c.get("http://127.0.0.1:9/"), crate::app::outside::By::for_tests());
        let check = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            hold_in(&crate::app::outside::Outside::for_tests(), None);
        };
        let (sent, ()) = tokio::join!(waiting, check);
        crate::app::outside::Outside::for_tests().turn(crate::app::outside::Source::Bandcamp).put_back(was);
        assert!(sent.is_err_and(|e| not_read(&e)), "not sent after the check");
    }

    /// O1: a track whose stream the page names anywhere but Bandcamp's media hosts is not fetched: an address at home, plain http,
    /// another site.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_stream_address_outside_bcbits_is_refused() {
        // A stream reads Bandcamp's switch (Y12).
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let bc = Bandcamp::new().unwrap();
        let page = "https://glassharbour.bandcamp.com/album/tide-tables";
        let track = |n: u32, stream: &str| Track { n, title: format!("Tide {n}"), artist: None, duration_secs: None, stream: Some(stream.into()), page: None };
        let tracks = vec![track(1, "http://192.168.1.20/admin"), track(2, "https://lidarr.example.org/initialize.json"), track(3, "http://t4.bcbits.com/stream/3")];
        bc.keep(Album { url: page.into(), title: "Tide Tables".into(), artist: "Glass Harbour".into(), cover: None, tracks, released: None, label: None, account: None, about: None, credits: None, tags: Vec::new() });
        for n in 1..=3 {
            let said = bc.stream(page, n, None, crate::app::outside::By::for_tests()).await.unwrap_err().to_string();
            assert_eq!(said, "That track's stream is not on Bandcamp's own servers", "track {n}");
        }
    }

    #[test]
    fn a_check_page_is_not_read() {
        let check = r#"<!DOCTYPE html><html lang="en"><head><link href="/_fs-ch-stand-in/assets/styles.css" rel="stylesheet" /><title>Client Challenge</title></head>
            <body><noscript>JavaScript is needed to go on.</noscript><div id="loading-error">There was a problem.</div><script src="/_fs-ch-stand-in/script.js"></script></body></html>"#;
        assert!(is_check(check));
        let page = format!(r#"<html><head><meta property="og:site_name" content="Up Records"></head><body>{}<p>Client Challenge EP</p></body></html>"#, "<div></div>".repeat(500));
        assert!(!is_check(&page));
        let e = anyhow::Error::from(NotRead);
        assert!(not_read(&e) && !not_read(&anyhow::anyhow!("Bandcamp answered 503")));
        assert_eq!(e.to_string(), "not read: Bandcamp answered with its bot check");
    }

    #[test]
    fn entities_are_read_and_a_stray_ampersand_stays() {
        assert_eq!(unescape("a &amp; b &quot;c&quot; &#39;d&#x27; R&B &unknown; x"), "a & b \"c\" 'd' R&B &unknown; x");
        assert_eq!(unescape("Björk &ééééééééééé; Sigur Rós"), "Björk &ééééééééééé; Sigur Rós", "never cut inside a letter");
    }
}
