//! What plays (decision 0011): asks the servers, picks one, and the actions on what plays (the controls, adding it
//! to a playlist, its cover).

use cratarr_domain::ids::AccountId;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use serde::Serialize;

use cratarr_store::app::error::ToggleError;
use cratarr_base::{app::library::Active, app::library::label_of, app::library::Library, app::library::SourceTab};
use cratarr_playlists::app::playlists::PlaylistService;
use cratarr_store::source::Progress;
use cratarr_store::playlists::PlaylistView;
use cratarr_store::{source::Playing, source::TrackInfo};

/// One track of several albums' (`Playing::tracks_of_albums`), as the web's album tracks are.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct AlbumsTrack {
    pub source: String,
    pub id: String,
    pub name: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_id: String,
    /// Its record's type and secondary types as the Library list serves them (GOTO.S1): a track's Go to names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<String>>", optional))]
    pub album_secondary: Vec<String>,
    pub duration_secs: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct NowPlayingView {
    /// Which source this came from; covers are looked up there.
    pub source: String,
    pub id: String,
    pub name: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// The source's album id: the Incoming page uses it to mark the album that is playing.
    pub album_id: Option<String>,
    /// Its record's type and secondary types as the Library list serves them (GOTO.S1): a track's Go to names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub album_secondary: Vec<String>,
    /// False when the track's library is not in use (an incoming folder, say): it cannot be added.
    pub addable: bool,
    /// `None` when nothing reports a position.
    pub progress: Option<Progress>,
    /// The player it plays on ("Finamp on Lenovo Tab"); the controls act on it.
    pub player: Option<String>,
    /// Whether the player's account has it as a favourite; `None` when not known.
    pub favorite: Option<bool>,
    /// What plays next, in order, as far as the player reports (the page moves on at once when Next is pressed).
    pub upcoming: Vec<UpcomingView>,
    /// What the server knows about the file and its plays (the info chips, decision 0019).
    pub info: Option<TrackInfo>,
}

/// A track the player plays after the current one.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct UpcomingView {
    pub id: String,
    pub name: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_id: Option<String>,
    /// Its record's type and secondary types as the Library list serves them (GOTO.S1): a track's Go to names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub album_secondary: Vec<String>,
    pub addable: bool,
    pub duration_secs: Option<f64>,
    /// Who asked for it, a queue request accepted (0.10).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub asked_by: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export, rename = "PlayingState"))]
pub struct StateView {
    pub now_playing: Option<NowPlayingView>,
    pub playlists: Vec<PlaylistView>,
    pub sources: Vec<SourceTab>,
    /// A membership tick's Undo token, where the answer is to one that changed a playlist (TK5).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub undo: Option<String>,
}

use cratarr_crates::app::crates::CoverRef;
use cratarr_crates::app::crates_from_radio::GENRES_SHOWN;

/// An artist as the panel shows them (decided 2026-10-16, as Symfonium's): their albums and the albums they appear on,
/// newest first, and their tracks album by album as a playlist's rows, with the owner's plays (Top tracks; what Play
/// plays).
#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct ArtistView {
    pub source: String,
    pub name: String,
    pub albums: Vec<cratarr_store::source::Album>,
    pub appears_on: Vec<cratarr_store::source::Album>,
    pub rows: Vec<cratarr_served::serve::playlists_row::PlaylistRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub favorite: Option<bool>,
    /// Their MusicBrainz id, where Cratarr's own library knows it (0.9.8: Discogs' profile by MusicBrainz's link).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub mbid: Option<String>,
    /// Their id for life (C55, `ar-<n>`): Cratarr's own artist, the one asked for by id, else the first of the name asked for.
    /// None: a name no artist has, or another server's artist.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub id: Option<String>,
    /// Their number among the artists of their name (C55): the first 1, the next 2, for life.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub number: Option<i64>,
    /// Another artist has their name (C55): where a view shows two of it, each shows its number, "Rone (2)".
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub namesakes: bool,
}

/// Cratarr's own artist an artist view asks for (C55), and their works in the library, as `account` sees them (`related::asked`):
/// by their id for life, that artist, though another has the name; by name, the first of it. One with no albums here (records
/// not had alone, or nothing yet) is a page too, with none. None: by name, a name no artist has. An id no artist has is no
/// longer known where it was forgotten (`retention::unknown_artist`), else no artist.
/// The artist a bare name from outside is (T-NAMES-6: the one whose shown name it is; among namesakes C55's first), where one here
/// has it: a page, a play or a heart by a name (ENT.2, ENT.3). It makes nothing.
async fn bare_name(served: &Arc<cratarr_served::serve::Serve>, name: &str) -> Result<Option<i64>, ToggleError> {
    let (cat, asked) = (served.catalogue().clone(), name.trim().to_string());
    Ok(cratarr_core::run::spawn_blocking(move || cat.artist_of(&asked)).await.map_err(anyhow::Error::from).and_then(|r| r)?)
}

async fn own_artist(served: &Arc<cratarr_served::serve::Serve>, account: &AccountId, id: Option<&str>, name: &str) -> Result<Option<(cratarr_records::app::related::Asked, cratarr_store::source::ArtistWorks)>, ToggleError> {
    let (s, i, n) = (served.clone(), id.map(str::to_string), name.to_string());
    let asked = cratarr_core::run::spawn_blocking(move || cratarr_records::app::related::asked(&s, i.as_deref(), &n)).await.map_err(anyhow::Error::from).and_then(|r| r).map_err(ToggleError::from)?;
    let Some(asked) = asked else {
        let Some(id) = id else { return Ok(None) };
        let (c, i) = (served.catalogue().clone(), id.to_string());
        let gone = cratarr_core::run::spawn_blocking(move || cratarr_base::app::retention_base::unknown_artist(&c, &i)).await.ok().flatten();
        return Err(gone.unwrap_or_else(|| ToggleError::Refused("That is not an artist.".into())));
    };
    let works = cratarr_base::source::cratarr::artist_works_of(served, account, &asked.id).await.map_err(|e| {
        tracing::warn!("artist {}: {e:#}", asked.id);
        ToggleError::Refused("The server could not read this artist.".into())
    })?;
    Ok(Some((asked, works)))
}

/// An album as its view in the panel shows it (decision 0023): what its tracks say of it, and its tracks in play order
/// as a playlist's rows. A row's `entry` is the server's path of the file.
#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct AlbumView {
    pub source: String,
    /// The album's id: another than asked for when the album moved (Keep, Replace) and this is where it is now.
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub year: Option<u32>,
    /// Its tracks' genres, most shared first.
    pub genres: Vec<String>,
    /// "FLAC", "MP3"…: `None` when mixed, unknown, or the source cannot say (the header's detail line).
    pub format: Option<String>,
    /// Its weakest track's bitrate.
    pub bitrate_kbps: Option<u32>,
    pub rows: Vec<cratarr_served::serve::playlists_row::PlaylistRow>,
    /// When it came and when it was last played (epoch seconds), and how often: the panel's About; absent where the
    /// source cannot say.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub added: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub played: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub plays: Option<u32>,
    /// Its files against Cratarr's facts, as its card in the list says them (decision 0092, `FileFacts::state_of`); none where they
    /// agree, and on a record not had or another server's album.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub files_state: Option<cratarr_store::source::FilesState>,
    /// What else is known of it (a Bandcamp album's page, and Discover's suggestion of it): each left out when unknown.
    #[serde(flatten)]
    pub more: AlbumMore,
}

/// An album's further facts, beyond what its tracks say (0.9.2; the owner, 2026-10-25: a Bandcamp album's panel "as much
/// as our own panel").
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct AlbumMore {
    /// When it came out ("2019-05-17").
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub released: Option<String>,
    /// Its edition's own year beside the original one shown (FINDINGS-SF, "original year, edition as detail"): its files' date.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub edition: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub label: Option<String>,
    /// Its description, and its credits, as its page writes them.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub about: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub credits: Option<String>,
    /// Its tags that are not among its genres.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<String>>", optional))]
    pub tags: Vec<String>,
    /// Its words by kind, with their sources, and its tracks' own (decision 0097, the one store): Cratarr's own
    /// library's records.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub words: Option<cratarr_base::app::words::store::Words>,
    /// Where it is elsewhere: its own page first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<cratarr_records::app::discover::Link>>", optional, inline))]
    pub links: Vec<cratarr_records::app::discover::Link>,
    /// How many listen to it: ListenBrainz's listeners (LF.7), a Discover suggestion's.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub listeners: Option<u64>,
    /// A Bandcamp album's artist on MusicBrainz (BCA.5): what its view's chip opens, offers or says.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub bandcamp_credit: Option<cratarr_records::app::bandcamp_credit::Credit>,
    /// What a Want of a Bandcamp album sends (W1): Cratarr's record that holds its page (`al-<n>`), else the release group its page
    /// was found by. A record not had's page (C54): the record itself, and its first release group.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub record: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub release_group: Option<String>,
    /// A record not had (C54): said with its rows, so its page never takes them for files gone before its head comes (0.19.9).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub not_had: bool,
    /// Its list is being read (C54): none kept yet, so its rows come when the page asks again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub looking: bool,
    /// Why a record not had has no rows (F1), where its list is not being read: what each source it has a reference of said
    /// (`references::Said`: switched off, held back until when, didn't answer, has none), in the design's order, up to the first that
    /// didn't answer or is held back; empty where it has no reference of those sources.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub no_list: Option<Vec<cratarr_records::app::references::Said>>,
    /// The source its list is being read from now (F6), while `looking`: the page's loader names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub reading: Option<&'static str>,
    /// The account's newest request of it, whatever its status, as the Requests page shows it (C54): Discover's Bandcamp albums read
    /// it until RV7; a record's page reads its entity's (RV9).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub request: Option<cratarr_base::app::requests_base::View>,
    /// Its labels as About shows them (C54; F9, `labels::LabelOf`): a record's each by its id for life; a Bandcamp album's by its
    /// name, the one label of it where exactly one has it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<LabelOf>>", optional))]
    pub labels: Vec<LabelOf>,
    /// Its credited artists in credit order, each by their id for life (`ar-<n>`): the page opens and pictures each by it, never by
    /// a name (M8, M9: the second "Coma" is never the first's). A record had's and a record not had's alike.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<ArtistOf>>", optional, inline))]
    pub artists: Vec<ArtistOf>,
    /// Its cover's address (C54): its own, else its release group's, else its Bandcamp page's (`cover_cache::addresses_of`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub cover: Option<String>,
    /// Its Bandcamp album page (Q34): its preview plays through the Bandcamp source, as before.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub bandcamp: Option<String>,
}

// A label as an album's view names it: as every label About shows (F9, `labels::LabelOf`).
use cratarr_records::app::labels::LabelOf;

/// A credited artist as an album's view names them (M8, M9): their name and their id for life (`ar-<n>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct ArtistOf {
    pub name: String,
    pub id: String,
}

/// A record's credited artists as its view names them, in credit order (M8, M9), on a reader. Blocking.
fn artists_of(cat: &cratarr_store::catalogue::Catalogue, record: i64) -> Result<Vec<ArtistOf>> {
    Ok(cat.record_credits_named(record)?.into_iter().map(|(artist, name)| ArtistOf { name, id: cratarr_library::ids::artist(artist) }).collect())
}

/// A record's labels as its view names them (C54, G4): a record not had's page and an owned album's alike, each by its id for life
/// (`la-<n>`), its name and its catalogue number there. Blocking.
fn labels_of(cat: &cratarr_store::catalogue::Catalogue, record: i64) -> Result<Vec<LabelOf>> {
    // One a label (A2.5), its catalogue numbers together, in the order they come.
    let mut out: Vec<(i64, LabelOf)> = Vec::new();
    for (l, catno) in cat.record_labels(record)? {
        match out.iter_mut().find(|(id, _)| *id == l.id) {
            Some((_, shown)) => cratarr_records::app::labels::add_catno(&mut shown.catno, &catno),
            None => out.push((l.id, LabelOf { name: l.name, catno: Some(catno).filter(|c| !c.is_empty()), id: Some(cratarr_library::ids::label(l.id)), reference: None })),
        }
    }
    Ok(out.into_iter().map(|(_, l)| l).collect())
}

/// A2.5's record half for `labels`' tests: a record tied to one label ("Traum Schallplatten") by two catalogue numbers, as its view
/// names its labels: how many, and the first's catalogue numbers.
#[cfg(test)]
pub fn record_labels_shown_for_tests(cat: &cratarr_store::catalogue::Catalogue) -> (usize, Option<String>) {
    let record = cat.record_for_tests("Dehli9", 0);
    let label = cat.label_for("Traum Schallplatten").unwrap();
    for catno in ["TRAUM CD21", "TRAUM SCHALLPLATTEN CD21"] {
        cat.db_for_tests().execute("INSERT INTO record_labels (record, label, catno, how) VALUES (?1, ?2, ?3, 'listing')", rusqlite::params![record, label, catno]).unwrap();
    }
    let shown = labels_of(cat, record).unwrap();
    (shown.len(), shown.first().and_then(|l| l.catno.clone()))
}

/// One of a record's references as its About names it (F7): its source, its kind there ("release-group", "release", "master",
/// "album"), its page there, and whether the record's rows are its list (`tracks`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SourceOf {
    pub source: &'static str,
    pub kind: &'static str,
    pub url: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tracks: bool,
}

/// A record's references as its About names them (F7): MusicBrainz's release and release group, Discogs' release and master,
/// Bandcamp's album page, in the design's order (`identity::COUNTING_ORDER`), a source's release or album before its release group
/// or master, as `references::main_ref` reads them; an AcoustID reference, a recording, an artist are not named. Each with its page
/// at its source (`references::url_of`: a MusicBrainz id, a Discogs number; a Bandcamp page made plain by `bandcamp::album_page`),
/// only where the guard for outside hosts lets that address through (`reach::Purpose::allows`: https, the source's own hosts by
/// name) and it carries no name, key or query. The first of `listed`'s, the source whose list the record's rows are, marked
/// `tracks`. Pure.
fn sources_of(refs: &[(String, String, String)], listed: Option<&str>) -> Vec<SourceOf> {
    use cratarr_store::app::reach::Purpose;
    const SHOWN: [(&str, &str); 5] = [("musicbrainz", "release"), ("musicbrainz", "release-group"), ("discogs", "release"), ("discogs", "master"), ("bandcamp", "album")];
    let mut out: Vec<SourceOf> = Vec::new();
    for (source, kind) in SHOWN {
        for (_, _, value) in refs.iter().filter(|(s, k, _)| s == source && k == kind) {
            let plain = match source {
                "musicbrainz" => cratarr_store::userdata::is_mbid(value),
                "discogs" => !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()),
                _ => true,
            };
            let page = cratarr_records::app::references::url_of(&cratarr_store::catalogue::records::Ref::new(source, kind, value))
                .filter(|_| plain)
                .and_then(|p| if source == "bandcamp" { cratarr_store::bandcamp_ids::album_page(&p) } else { Some(p) });
            let guard = if source == "bandcamp" { Purpose::BandcampPages } else { Purpose::Metadata };
            let Some(url) = page
                .and_then(|p| reqwest::Url::parse(&p).ok())
                .filter(|u| guard.allows(u) && u.username().is_empty() && u.password().is_none() && u.query().is_none() && u.fragment().is_none())
            else {
                continue;
            };
            let tracks = listed == Some(source) && !out.iter().any(|s| s.source == source);
            out.push(SourceOf { source, kind, url: url.to_string(), tracks });
        }
    }
    out
}

/// A record's references as About's Sources row reads them (F7; DL2 (a): the record's entity sends them): `sources_of` over its
/// references. A record had's rows are its files, so none is marked; a record not had's, the source whose kept list its page shows
/// (its counting source's, else the first in the design's order). Blocking.
pub fn source_refs(cat: &cratarr_store::catalogue::Catalogue, record: i64, had: bool) -> Result<Vec<SourceOf>> {
    let refs: Vec<(String, String, String)> = cat.references_of(&cratarr_library::ids::record(record))?.into_iter().map(|(r, _)| (r.source, r.kind, r.value)).collect();
    let listed = if had {
        None
    } else {
        let kept = cat.reference_tracks(record)?;
        let counting = cat.record(record)?.and_then(|r| r.counting);
        shown_list(counting.as_deref(), &kept).map(|(s, _)| s.to_string())
    };
    Ok(sources_of(&refs, listed.as_deref()))
}

/// The kept list a record not had's page shows (C54; F7: About marks its source as giving the tracks): its counting source's, else
/// the first kept in the design's order (`identity::COUNTING_ORDER`); none where none is kept. `record_page`'s rows and
/// `source_refs`' mark read this one rule. Pure.
fn shown_list<'a>(counting: Option<&str>, kept: &'a [(String, Vec<cratarr_domain::facts::RefTrack>)]) -> Option<(&'a str, &'a [cratarr_domain::facts::RefTrack])> {
    use cratarr_store::catalogue::identity::COUNTING_ORDER;
    let listed = |source: &str| kept.iter().find(|(s, l)| s == source && !l.is_empty()).map(|(s, l)| (s.as_str(), l.as_slice()));
    counting.and_then(listed).or_else(|| COUNTING_ORDER.iter().find_map(|&s| listed(s)))
}

/// What Cratarr's album answers where the served library cannot read it (C54, `record_page`).
pub(crate) enum RecordPage {
    /// A record not had: its own page (C54).
    NotHad(Box<AlbumView>),
    /// Merged into a record that is had (G3): that record's id, whose usual view answers.
    Held(String),
}

/// The page of Cratarr's record `record` from the catalogue alone (C54), merges followed, read on readers: it never waits on the
/// writer (Z11). A record not had is opened at `at` (RT01: kept six months from then; not while the writer is busy), and shows:
/// - its names, year, genres and release date;
/// - its rows from its counting list as kept, else from the first kept in the design's order, none of them playable; with none
///   kept and a reference to read one by, `looking`;
/// - its labels, its cover's address and its Bandcamp page (Q34). Its state (who has it, when it went from Music), its sources and
///   its editions are its entity's (RV9).
///
/// One merged into a record had is `Held`; a record had itself, or no such record, none: answered as before. Blocking.
fn record_page(cat: &cratarr_store::catalogue::Catalogue, record: i64, at: i64) -> Result<Option<RecordPage>> {
    use cratarr_store::catalogue::identity::COUNTING_ORDER;
    use cratarr_library::ids;
    let Some(q) = cat.requested(&[record])?.remove(&record) else { return Ok(None) };
    let album = ids::record(q.row.id);
    if q.row.had {
        return Ok((q.row.id != record).then_some(RecordPage::Held(album)));
    }
    cat.opened(q.row.id, at)?;
    let kept = cat.reference_tracks(q.row.id)?;
    // The list and its source (F7: About marks it as giving the tracks).
    let list = shown_list(q.row.counting.as_deref(), &kept);
    // Its Bandcamp page, where it is shown (CN4, G1), and the row each of its tracks plays (0.19.9, the owner: the tracklist queues the
    // Bandcamp tracks whichever source lists them): a row the page has plays the page's track, as its album view's does.
    let page = cratarr_outside::bandcamp::shown(cat, q.bandcamp.clone());
    let bandcamp_list = kept.iter().find(|(s, l)| s == cratarr_store::bandcamp_ids::SOURCE && !l.is_empty()).map(|(_, l)| l.as_slice()).unwrap_or_default();
    let places = match (&page, list) {
        (Some(_), Some((source, l))) => cratarr_domain::preview::bandcamp_places(source == cratarr_store::bandcamp_ids::SOURCE, l, bandcamp_list),
        _ => Vec::new(),
    };
    let rows: Vec<cratarr_served::serve::playlists_row::PlaylistRow> = list
        .map(|(_, l)| l)
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, t)| (t, places.get(i).copied().flatten().zip(page.as_deref()).map(|(n, page)| cratarr_outside::bandcamp::track_id(page, n))))
        .map(|(t, plays)| cratarr_served::serve::playlists_row::PlaylistRow {
            picture: None,
            artists: Vec::new(),
            entry: format!("{album}/{}.{}", t.disc, t.position),
            file: t.title.clone(),
            source: plays.as_ref().map(|_| cratarr_store::bandcamp_ids::SOURCE.to_string()),
            id: plays.clone(),
            name: Some(t.title.clone()),
            album: Some(q.row.title.clone()),
            duration_secs: t.length_ms.map(|ms| ms as f64 / 1000.0),
            disc: Some(t.disc),
            track: Some(t.position),
            album_id: Some(album.clone()),
            missing: plays.is_none(),
            // Its kept kind (GOTO.S2: the kind its card and label row show).
            album_type: q.row.kind.clone(),
            ..Default::default()
        })
        .collect();
    let referenced = q.refs.iter().any(|(s, ..)| COUNTING_ORDER.contains(&s.as_str()));
    // None kept: read where a reference may give it (`looking`); with no reference to read one from, said so (F1.4).
    let (looking, no_list) = (list.is_none() && referenced, (list.is_none() && !referenced).then(Vec::new));
    let labels = labels_of(cat, q.row.id)?;
    let artists = artists_of(cat, q.row.id)?;
    // F16.1: its own address, which tries each of its pictures.
    let cover = Some(cratarr_records::app::cover_cache::record_address(q.row.id));
    let row = q.row;
    Ok(Some(RecordPage::NotHad(Box::new(AlbumView {
        source: cratarr_base::source::cratarr::KIND.id.to_string(),
        id: album.clone(),
        title: row.title,
        artist: Some(row.artist).filter(|a| !a.is_empty()),
        year: row.year.and_then(|y| u32::try_from(y).ok()).filter(|y| *y > 0),
        genres: row.genres.into_iter().take(GENRES_SHOWN).collect(),
        format: None,
        bitrate_kbps: None,
        rows,
        added: None,
        played: None,
        plays: None,
        files_state: None,
        more: AlbumMore {
            released: row.released,
            record: Some(album),
            release_group: q.groups.into_iter().next(),
            not_had: true,
            looking,
            no_list,
            labels,
            artists,
            cover,
            bandcamp: page,
            ..AlbumMore::default()
        },
    }))))
}

/// A record's page at `now` from the catalogue (`record_page`), a GET's (RV12): what its read says where no list is kept, being read
/// (`looking`, from which source now: `reading`, F6) or why it has none (`no_list`), asked of nothing and keeping nothing: the read
/// itself runs at the record's open, as a job (`open_at`). `record_view`'s.
pub(crate) async fn page_at(cat: &Arc<cratarr_store::catalogue::Catalogue>, outside: &Arc<cratarr_outside::app::outside::Outside>, record: i64, now: i64) -> Result<Option<RecordPage>> {
    let c = cat.clone();
    let mut page = cratarr_core::run::spawn_blocking(move || record_page(&c, record, now)).await??;
    if let Some(RecordPage::NotHad(view)) = &mut page {
        let end = cratarr_library::ids::record_number(&view.id).unwrap_or(record);
        if view.more.looking {
            // Its read's state; else, where every source it would read is off or held back, why at once (F1.1), nothing asked.
            let read = match cratarr_records::app::references::page_read_now(cat, outside, end, now) {
                Some(read) => Some(read),
                None => cratarr_records::app::references::page_said_at_once(cat, outside, end, now).await,
            };
            said(view, read);
        }
    }
    Ok(page)
}

/// What a page's read said, on its view: the source it asks now, or why it has no list.
fn said(view: &mut AlbumView, read: Option<cratarr_records::app::references::PageList>) {
    match read {
        Some(cratarr_records::app::references::PageList::Looking(reading)) => view.more.reading = reading,
        Some(cratarr_records::app::references::PageList::Said(said)) => {
            view.more.looking = false;
            view.more.no_list = Some(said);
        }
        None => {}
    }
}

/// A record opened at `now` (RV12; C54, F1): its read begun at its open as a job, its sources read through `read`
/// (`references::read_at_open`; the server's open is `POST /api/records/open`'s), and its page as a GET then gives it. The tests'.
#[cfg(test)]
pub(crate) async fn open_at<R, F>(cat: &Arc<cratarr_store::catalogue::Catalogue>, record: i64, now: i64, read: R) -> Result<Option<RecordPage>>
where
    R: Fn(cratarr_store::catalogue::records::Ref) -> F + Send + Sync + 'static,
    F: std::future::Future<Output = Result<Option<cratarr_records::app::references::Read>>> + Send + 'static,
{
    let c = cat.clone();
    let end = cratarr_core::run::spawn_blocking(move || c.record(record).map(|r| r.map(|r| (r.id, r.had)))).await??;
    if let Some((end, false)) = end {
        let list = cratarr_records::app::references::read_at_open(cat, &cratarr_outside::app::outside::Outside::for_tests(), end, now, read).await;
        let c = cat.clone();
        let mut page = cratarr_core::run::spawn_blocking(move || record_page(&c, record, now)).await??;
        if let Some(RecordPage::NotHad(view)) = &mut page
            && view.more.looking
        {
            said(view, Some(list));
        }
        return Ok(page);
    }
    page_at(cat, &cratarr_outside::app::outside::Outside::for_tests(), record, now).await
}

/// A track the page plays itself (decision 0022) as the player shows it: its playlists, and whether it can be added
/// to them or is a favourite. The same as for what the server's player plays, but for the track asked about.
#[derive(Debug, Serialize)]
// The page's type (PK10): generated.
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct TrackStateView {
    pub addable: bool,
    /// The server's id of the track's album: View album.
    pub album_id: Option<String>,
    /// `None` when the source cannot tell (no account to ask for).
    pub favorite: Option<bool>,
    pub playlists: Vec<PlaylistView>,
    pub info: Option<TrackInfo>,
    /// A membership tick's Undo token, where the answer is to one that changed a playlist (TK5).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub undo: Option<String>,
}

/// A playlist made from the queue: how many tracks it got, and how many were left out (not in the library). What
/// `POST /api/queue/playlist` answers (SCENARIOS-S3 T2: generated for the page).
#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct FromQueue {
    pub playlist: String,
    pub added: usize,
    pub left_out: usize,
    /// Its undo token (decision 0026).
    pub undo: Option<String>,
}

pub struct PlayingService {
    lib: Arc<Library>,
    playlists: Arc<PlaylistService>,
    /// The info chips of the last track asked about: the page asks for the state every few seconds, the file does not
    /// change meanwhile (the play count is read again for the next track).
    info: Mutex<Option<(String, Option<TrackInfo>)>>,
    /// The states worked out lately, one per `StateKey` (for whom, the source followed, their libraries' switch), with when.
    /// Whoever asks the same within `STATE_REUSE` gets it, and the same ask in flight is worked out once (`state`): a page
    /// asking often, or caught in a loop, costs the media server one question at a time per key at most (2026-10-14: one tab's
    /// loop of 200 a second took it down). One per key, not one in all, and no lock across the work (speed-13, the owner
    /// 2026-12-01): with one kept in all, each account's ask evicted the other's and every ask waited out the others' work
    /// (speed-12's gate: /api/state's p95 176 -> 723 ms, one answer 1.5 s of waiting alone).
    state_kept: Mutex<std::collections::HashMap<StateKey, (std::time::Instant, StateView)>>,
    /// How many states were worked out (the tests').
    #[cfg(any(test, feature = "test-utils"))]
    states_worked: std::sync::atomic::AtomicUsize,
    /// Cratarr's own records' files' state, once the app is up (`set_file_facts`): the artist view lists them with it.
    file_facts: std::sync::OnceLock<Arc<dyn super::playing_host::FileFacts>>,
}

/// A state is its account's (their player, their favourites: decision 0051) for the source followed, under their libraries' switch
/// (its playlists' counts follow it, LC11: a switch is read at once).
type StateKey = (Option<String>, Option<String>, Arc<Vec<String>>);

fn state_key(served: Option<&cratarr_served::serve::Serve>, want: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> StateKey {
    let user = served.and_then(|s| s.account_for(acting));
    let switch = match (served, user.as_ref().map(AccountId::as_str)) {
        (Some(s), Some(user)) => s.userdata.hidden_libraries_kept(&AccountId::from_raw(user) /* I2: playing next */),
        _ => Arc::default(),
    };
    (user.as_ref().map(ToString::to_string), want.map(str::to_string), switch)
}

/// How long a state worked out is answered again.
const STATE_REUSE: std::time::Duration = std::time::Duration::from_secs(1);

/// How long a state is kept at all: one older is let go when the next is kept (the kept are one per account and source, few).
const STATE_KEEP: std::time::Duration = std::time::Duration::from_secs(60);

impl PlayingService {
    pub fn new(lib: Arc<Library>, playlists: Arc<PlaylistService>) -> Self {
        Self {
            lib,
            playlists,
            info: Mutex::new(None),
            state_kept: Mutex::default(),
            #[cfg(any(test, feature = "test-utils"))]
            states_worked: Default::default(),
            file_facts: Default::default(),
        }
    }

    /// The records' files' state as Incoming tells it (`super::playing_host::FileFacts`), set as the app is made.
    pub fn set_file_facts(&self, files: Arc<dyn super::playing_host::FileFacts>) {
        let _ = self.file_facts.set(files);
    }

    /// What plays and which playlists hold it: as worked out within the last second, else afresh.
    pub async fn state(&self, want: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<StateView> {
        static STATES: std::sync::LazyLock<cratarr_core::run::join::Joining<StateView, String>> = std::sync::LazyLock::new(Default::default);
        let key = state_key(self.playlists.served().as_deref(), want, acting);
        if let Some((at, view)) = self.state_kept.lock().unwrap_or_else(|p| p.into_inner()).get(&key)
            && at.elapsed() < STATE_REUSE
        {
            return Ok(view.clone());
        }
        // By this service too, as the crate rows' joining: two servers in one process are two services.
        let ask = format!("{:p} {key:?}", self);
        let (answer, _) = STATES.join(&ask, async { self.work_out_state(want, acting).await.map_err(|e| format!("{e:#}")) }).await;
        let view = answer.map(|v| (*v).clone()).map_err(|e| anyhow::anyhow!("{e}"))?;
        self.keep_state(key, view.clone());
        Ok(view)
    }

    /// After a change (a favourite, a playlist's membership): worked out afresh, never joined to an ask begun before the change,
    /// and kept for whoever asks next.
    async fn fresh_state(&self, want: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<StateView> {
        let view = self.work_out_state(want, acting).await?;
        self.keep_state(state_key(self.playlists.served().as_deref(), want, acting), view.clone());
        Ok(view)
    }

    /// `view` kept for `key`, the kept older than `STATE_KEEP` let go.
    fn keep_state(&self, key: StateKey, view: StateView) {
        let mut kept = self.state_kept.lock().unwrap_or_else(|p| p.into_inner());
        kept.retain(|_, (at, _)| at.elapsed() < STATE_KEEP);
        kept.insert(key, (std::time::Instant::now(), view));
    }

    /// How many states were worked out so far (the tests').
    #[cfg(any(test, feature = "test-utils"))]
    pub fn states_worked(&self) -> usize {
        self.states_worked.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// A track's info chips, from the cache when it is the last one asked about. `None` when the source cannot tell.
    async fn info(&self, s: &Arc<dyn cratarr_store::source::Source>, source_id: &str, id: &str, acting: &cratarr_core::serve::who::Acting) -> Option<TrackInfo> {
        let key = format!("{source_id}/{id}");
        if let Some((k, v)) = self.info.lock().unwrap_or_else(|p| p.into_inner()).as_ref()
            && *k == key
        {
            return v.clone();
        }
        let got = s.track_info(id, acting).await.unwrap_or_else(|e| {
            tracing::warn!("info for {key}: {e:#}");
            None
        });
        *self.info.lock().unwrap_or_else(|p| p.into_inner()) = Some((key, got.clone()));
        got
    }

    /// The connected source with that id.
    fn source(&self, source_id: &str) -> Result<(Arc<Active>, Arc<dyn cratarr_store::source::Source>), ToggleError> {
        self.lib
            .connected()
            .into_iter()
            .find(|(a, _)| a.cfg.id == source_id)
            .ok_or_else(|| ToggleError::Refused("That server is not connected.".into()))
    }

    /// The source to send a queue command to: the asked one, else the one whose player plays.
    async fn queue_source(&self, want: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<(Arc<Active>, Arc<dyn cratarr_store::source::Source>, Playing), ToggleError> {
        let (np, _) = self.playing(want, acting).await?;
        let (active, playing) = np.ok_or(ToggleError::NothingPlaying)?;
        let (_, s) = self.source(&active.cfg.id)?;
        Ok((active, s, playing))
    }

    /// Play tracks next, or at the end of the queue, in order, on the player that plays (the track menu, decision 0019; a
    /// crate's tracks, decision 0024).
    pub async fn queue_add(&self, want: Option<&str>, ids: &[String], how: cratarr_store::source::PlayHow, acting: &cratarr_core::serve::who::Acting) -> Result<String, ToggleError> {
        let (_, s, _) = self.queue_source(want, acting).await?;
        s.play_tracks(ids, how, acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// The player plays from this track of its queue on (the queue view's tap, decision 0019).
    pub async fn queue_jump(&self, want: Option<&str>, id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<String, ToggleError> {
        let (_, s, _) = self.queue_source(want, acting).await?;
        s.jump_to(id, acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// A new playlist of these tracks (`ids` on `want`, the local player's queue), or else of what the server's player
    /// plays and what comes next; tracks outside the library are left out (decision 0019). A track the queue plays
    /// twice is in it twice when `repeats` (the page asked: Keep repeats), else once (decision 0025, amended
    /// 2026-10-16).
    pub async fn playlist_from_queue(&self, want: Option<&str>, name: &str, ids: Option<Vec<String>>, repeats: bool, acting: &cratarr_core::serve::who::Acting) -> Result<FromQueue, ToggleError> {
        // "Change playlists" before the queue is read (SCENARIOS-DC1b RI2).
        self.playlists.may_change_playlists(acting)?;
        // Bandcamp's previews are never in a playlist (decision 0071); among a server's tracks they are left out.
        if want == Some(cratarr_store::bandcamp_ids::SOURCE) {
            return Err(ToggleError::Refused(cratarr_store::bandcamp_ids::NOT_KEPT.into()));
        }
        let (active, s, ids) = match ids {
            Some(ids) => {
                let (a, s) = self.source(want.ok_or_else(|| ToggleError::Refused("Which server are the tracks on?".into()))?)?;
                (a, s, ids)
            }
            None => {
                let (a, s, p) = self.queue_source(want, acting).await?;
                let ids = std::iter::once(p.track.id).chain(p.upcoming.into_iter().map(|u| u.track.id)).collect();
                (a, s, ids)
            }
        };
        self.lib.store()?;
        let folders = self.lib.catalogue().folders();
        let mut entries = Vec::new();
        let mut left_out = 0;
        for id in &ids {
            let entry = match s.track(id).await {
                Ok(t) => active.line(&folders, &t),
                Err(_) => None,
            };
            match entry {
                // A track twice in the queue: twice in the playlist when asked to keep repeats, else once.
                Some(e) if repeats || !entries.contains(&e) => entries.push(e),
                Some(_) => {}
                None => left_out += 1,
            }
        }
        if entries.is_empty() {
            return Err(ToggleError::Refused("None of those tracks are in your Music.".into()));
        }
        let undo = self.playlists.create_with(name, &entries, acting).await?;
        Ok(FromQueue { playlist: name.to_string(), added: entries.len(), left_out, undo })
    }

    /// Up to four albums of a playlist, in its order, for the mosaic on its menu (decision 0021): each as a crate's card
    /// names its covers (one type per shape, SCENARIOS-S3 T2).
    pub async fn playlist_covers(&self, playlist_id: &str, want: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<CoverRef>, ToggleError> {
        let (source_id, ids, _) = self.playlists.track_ids(playlist_id, want, acting).await?;
        let (_, s) = self.source(&source_id)?;
        let mut albums: Vec<CoverRef> = Vec::new();
        // A few tracks per album are usual: looking at the first 40 finds four albums in most playlists.
        for id in ids.iter().take(40) {
            let Ok(t) = s.track(id).await else { continue };
            let Some(album_id) = t.album_id else { continue };
            if !albums.iter().any(|a| a.album_id == album_id) {
                albums.push(CoverRef { source: source_id.clone(), album_id });
                if albums.len() == 4 {
                    break;
                }
            }
        }
        Ok(albums)
    }

    /// Count a play of a track the page played itself (decision 0022).
    pub async fn count_play(&self, source_id: &str, id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        self.count_play_at(source_id, id, None, acting).await
    }

    /// Count a play, played at `at` (epoch seconds) when a player tells it late (decision 0033); now without.
    pub async fn count_play_at(&self, source_id: &str, id: &str, at: Option<i64>, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        let (s, id) = match self.find(source_id, id).await {
            Ok((_, s, _)) => (s, id.to_string()),
            // A track of a server no longer on (Jellyfin, once Cratarr is its own library, decision 0032), still in a
            // queue: its play counts in Cratarr's own library, by the file the catalogue links it to.
            Err(gone) => {
                let (cat, src, item) = (self.lib.catalogue(), source_id.to_string(), id.to_string());
                let own = cratarr_core::run::spawn_blocking(move || cat.track_of_source(&src, &item)).await.ok().flatten().ok_or(gone)?;
                let own = own.served();
                let (_, s, _) = self.find(cratarr_base::source::cratarr::KIND.id, &own).await?;
                (s, own)
            }
        };
        let counted = match at {
            Some(at) => s.count_play_at(&id, at, acting).await,
            None => s.count_play(&id, acting).await,
        };
        counted.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))?;
        // The play count changed: the next state asks again.
        *self.info.lock().unwrap_or_else(|p| p.into_inner()) = None;
        Ok(())
    }

    /// A track a player heard (decision 0064): a row in the account's log, and the play counted when it counts. Cratarr's
    /// own library's (a track of a server no longer on, by the file the catalogue links it to); another server's
    /// counts there as before, unlogged.
    pub async fn hear(&self, e: &cratarr_listening::app::plays::PlayEvent, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        // Never a play (decision 0071): answered as taken, so the player does not send it again.
        if cratarr_store::bandcamp_ids::is_preview(&e.track) {
            return Ok(());
        }
        let own = if e.source == cratarr_base::source::cratarr::KIND.id {
            Some(e.track.clone())
        } else {
            let (cat, src, item) = (self.lib.catalogue(), e.source.clone(), e.track.clone());
            let gone = self.find(&e.source, &e.track).await.is_err();
            if gone { cratarr_core::run::spawn_blocking(move || cat.track_of_source(&src, &item)).await.ok().flatten().map(cratarr_domain::ids::TrackId::served) } else { None }
        };
        let Some(song) = own else {
            // A server switched off or removed, its track not linked to a file of Cratarr's own: nowhere to count it,
            // now or later, so taken. Only a server that is on but away leaves a play for later.
            if !self.lib.live().iter().any(|a| a.cfg.id == e.source && a.cfg.enabled) {
                tracing::debug!("a play of {}/{} is dropped: its server is off", e.source, e.track);
                return Ok(());
            }
            // Another server's track: only a play that counts reaches it.
            return if e.counts.unwrap_or(true) { self.count_play_at(&e.source, &e.track, Some(e.at / 1000), acting).await } else { Ok(()) };
        };
        let s = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        let user = s.account_for(acting).ok_or_else(|| ToggleError::Refused("No one is signed in.".into()))?;
        let mut heard = e.heard();
        // Heard while its player followed another listener (the owner, 2026-10-30): history, not taste.
        heard.followed = e.player.as_deref().is_some_and(|p| super::PlayOn::instance().is_some_and(|on| on.was_following(p, heard.at)));
        cratarr_listening::app::queues_listening::record(&s, user.as_str(), &song, &heard).await.map_err(|f| ToggleError::CannotPlay(format!("{f:#}")))?;
        if e.counts.unwrap_or(true) {
            *self.info.lock().unwrap_or_else(|p| p.into_inner()) = None;
        }
        Ok(())
    }

    /// Ask every connected source what it plays, all at once, and pick: the requested source, or (`None` / unknown)
    /// the one whose track started most recently.
    async fn playing(&self, want: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<(Option<(Arc<Active>, Playing)>, Vec<SourceTab>)> {
        let sources = self.lib.connected();
        let mut set = tokio::task::JoinSet::new();
        for (i, (_, s)) in sources.iter().enumerate() {
            let (s, acting) = (s.clone(), acting.clone());
            // As the asking account, handed to the task (a task of its own is no one's, and Cratarr's own source would follow any
            // account's player and describe it for no one); `carried` until the last of A2.
            set.spawn(Box::pin(async move { (i, s.now_playing(&acting).await) }));
        }
        let mut results: Vec<Option<Result<Option<Playing>>>> = (0..sources.len()).map(|_| None).collect();
        while let Some(done) = set.join_next().await {
            let (i, r) = done.map_err(|e| anyhow::anyhow!("asking a source what plays: {e}"))?;
            results[i] = Some(r);
        }
        let results: Vec<Result<Option<Playing>>> = results.into_iter().map(|r| r.unwrap_or(Ok(None))).collect();
        let tabs = sources
            .iter()
            .zip(&results)
            .map(|((a, _), r)| SourceTab { id: a.cfg.id.clone(), label: label_of(&a.cfg), playing: matches!(r, Ok(Some(_))) })
            .collect();
        let wanted = want.and_then(|w| sources.iter().position(|(a, _)| a.cfg.id == w));
        let mut first_error = None;
        let mut errors = 0;
        let mut best: Option<(usize, Playing)> = None;
        for (i, r) in results.into_iter().enumerate() {
            match r {
                Err(e) => {
                    tracing::warn!("source {}: {e:#}", sources[i].0.cfg.id);
                    if wanted == Some(i) {
                        return Err(e);
                    }
                    errors += 1;
                    first_error.get_or_insert(e);
                }
                Ok(Some(p)) if wanted.is_none_or(|w| w == i) => {
                    let newer = best.as_ref().is_none_or(|(_, b)| p.started_at.unwrap_or(0) > b.started_at.unwrap_or(0));
                    if newer {
                        best = Some((i, p));
                    }
                }
                Ok(_) => {}
            }
        }
        // Every source failed: say so instead of "nothing is playing".
        if errors == sources.len() {
            if let Some(e) = first_error {
                return Err(e);
            }
        }
        Ok((best.map(|(i, p)| (sources[i].0.clone(), p)), tabs))
    }

    /// Previous / play-pause / next on the player that plays now (on `want`'s server, else the one playing).
    pub async fn transport(&self, want: Option<&str>, command: cratarr_store::source::Transport, acting: &cratarr_core::serve::who::Acting) -> Result<String, ToggleError> {
        let (np, _) = self.playing(want, acting).await?;
        let source = match np {
            Some((a, _)) => self.lib.connected().into_iter().find(|(c, _)| c.cfg.id == a.cfg.id).map(|(_, s)| s),
            None => None,
        }
        .ok_or_else(|| ToggleError::CannotPlay("nothing is playing".into()))?;
        source.transport(command, acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// Mark the playing track a favourite (`on`) or not, for the account of its player. Safe to repeat.
    pub async fn set_favorite(&self, want: Option<&str>, on: bool, acting: &cratarr_core::serve::who::Acting) -> Result<StateView, ToggleError> {
        let (np, _) = self.playing(want, acting).await?;
        let (active, playing) = np.ok_or(ToggleError::NothingPlaying)?;
        let source = self.lib.connected().into_iter().find(|(a, _)| a.cfg.id == active.cfg.id).map(|(_, s)| s);
        let source = source.ok_or(ToggleError::NothingPlaying)?;
        source.set_favorite(&playing.track.id, on, acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))?;
        // The crates' kept favourites take it at once (decision 0024), the account's whose heart it is.
        cratarr_store::crates::favourite_changed(acting.account(), &active.cfg.id, &playing.track.id, on);
        Ok(self.fresh_state(want, acting).await?)
    }

    async fn work_out_state(&self, want: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<StateView> {
        #[cfg(any(test, feature = "test-utils"))]
        self.states_worked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (np, sources) = self.playing(want, acting).await?;
        let folders = self.lib.catalogue().folders();
        let entry = np.as_ref().and_then(|(a, p)| a.line(&folders, &p.track));
        let playlists = self.playlists.view(entry.as_deref(), acting).await?;
        let info = match &np {
            Some((a, p)) => match self.source(&a.cfg.id) {
                Ok((_, s)) => self.info(&s, &a.cfg.id, &p.track.id, acting).await,
                Err(_) => None,
            },
            None => None,
        };
        let now_playing = np.map(|(a, p)| NowPlayingView {
            info,
            upcoming: p
                .upcoming
                .into_iter()
                .map(|u| UpcomingView {
                    addable: a.line(&folders, &u.track).is_some(),
                    id: u.track.id,
                    name: u.track.title,
                    artist: u.track.artist,
                    album: u.track.album,
                    album_id: u.track.album_id,
                    album_type: None,
                    album_secondary: Vec::new(),
                    duration_secs: u.duration_secs,
                    asked_by: u.asked_by,
                })
                .collect(),
            source: a.cfg.id.clone(),
            addable: entry.is_some(),
            progress: p.progress,
            id: p.track.id,
            name: p.track.title,
            artist: p.track.artist,
            album: p.track.album,
            album_id: p.track.album_id,
            album_type: None,
            album_secondary: Vec::new(),
            player: p.player,
            favorite: p.favorite,
        });
        let mut now_playing = now_playing;
        if let Some(n) = now_playing.as_mut().filter(|n| n.source == cratarr_base::source::cratarr::KIND.id) {
            // GOTO.S1, S6: each track its record's type, one read for the answer.
            let ids: Vec<String> = n.album_id.iter().chain(n.upcoming.iter().filter_map(|u| u.album_id.as_ref())).cloned().collect();
            // Off the async workers (SCENARIOS-S3 (e)): the catalogue's and the library's reads.
            let types = match self.lib.served() {
                Some(s) => cratarr_core::run::spawn_blocking(move || {
                    cratarr_core::run::noted("state record types");
                    s.record_types(&ids)
                })
                .await
                .unwrap_or_default(),
                None => Default::default(),
            };
            let typed = |a: &Option<String>| a.as_ref().and_then(|a| types.get(a)).cloned().unwrap_or_default();
            (n.album_type, n.album_secondary) = typed(&n.album_id);
            for u in &mut n.upcoming {
                (u.album_type, u.album_secondary) = typed(&u.album_id);
            }
        }
        Ok(StateView { now_playing, playlists, sources, undo: None })
    }

    /// Put the playing track in the playlist (`member: Some(true)`), take it out (`Some(false)`), or flip it (`None`).
    /// With `Some`, a repeated or retried request changes nothing more.
    pub async fn toggle(&self, playlist_id: &str, want: Option<&str>, member: Option<bool>, acting: &cratarr_core::serve::who::Acting) -> Result<StateView, ToggleError> {
        // "Change playlists" and the playlist's owner, before what plays is read (SCENARIOS-DC1b RI2).
        self.playlists.may_change(playlist_id, acting)?;
        let (np, _) = self.playing(want, acting).await?;
        let (active, playing) = np.ok_or(ToggleError::NothingPlaying)?;
        self.lib.store()?;
        let entry = active.line(&self.lib.catalogue().folders(), &playing.track).ok_or(ToggleError::NotInLibrary)?;
        let undo = self.playlists.set_entry(playlist_id, &entry, member, acting).await?;
        Ok(StateView { undo, ..self.fresh_state(want, acting).await? })
    }

    /// The connected source with that id and its track with that id.
    async fn find(&self, source_id: &str, id: &str) -> Result<(Arc<Active>, Arc<dyn cratarr_store::source::Source>, cratarr_store::source::Track), ToggleError> {
        let gone = || ToggleError::Refused("That track is not on a connected server.".into());
        if !cratarr_media::covers::valid_item_id(id) {
            return Err(gone());
        }
        let (a, s) = self.lib.connected().into_iter().find(|(a, _)| a.cfg.id == source_id).ok_or_else(gone)?;
        let track = s.track(id).await.map_err(|_| gone())?;
        Ok((a, s, track))
    }

    /// A given track's playlists, favourite and info chips (the local player's, decision 0022).
    pub async fn track_state(&self, source_id: &str, id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<TrackStateView, ToggleError> {
        let (a, s, track) = self.find(source_id, id).await?;
        let entry = a.line(&self.lib.catalogue().folders(), &track);
        let (favorite, info) = tokio::join!(s.favorite(id, acting), self.info(&s, source_id, id, acting));
        let playlists = self.playlists.view(entry.as_deref(), acting).await?;
        Ok(TrackStateView { addable: entry.is_some(), album_id: track.album_id.clone(), favorite: favorite.unwrap_or(None), playlists, info, undo: None })
    }

    /// Puts a given track in the playlist or takes it out, as `toggle` does for what the server's player plays.
    pub async fn track_toggle(&self, source_id: &str, id: &str, playlist_id: &str, member: Option<bool>, acting: &cratarr_core::serve::who::Acting) -> Result<TrackStateView, ToggleError> {
        self.playlists.may_change(playlist_id, acting)?;
        if source_id == cratarr_store::bandcamp_ids::SOURCE {
            return Err(ToggleError::Refused(cratarr_store::bandcamp_ids::NOT_KEPT.into()));
        }
        let (a, _, track) = self.find(source_id, id).await?;
        self.lib.store()?;
        let entry = a.line(&self.lib.catalogue().folders(), &track).ok_or(ToggleError::NotInLibrary)?;
        let undo = self.playlists.set_entry(playlist_id, &entry, member, acting).await?;
        Ok(TrackStateView { undo, ..self.track_state(source_id, id, acting).await? })
    }

    /// Which of these tracks are favourites, in one go (the hearts on a list's rows, decision 0023).
    pub async fn favorites(&self, source_id: &str, ids: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<std::collections::BTreeMap<String, bool>, ToggleError> {
        let (_, s) = self.source(source_id)?;
        s.favorites(ids, acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// Makes an album a favourite or not (the album panel's heart). Its tracks keep their own hearts.
    pub async fn album_favorite(&self, source_id: &str, album_id: &str, on: bool, acting: &cratarr_core::serve::who::Acting) -> Result<bool, ToggleError> {
        if !cratarr_media::covers::valid_item_id(album_id) {
            return Err(ToggleError::Refused("That is not an album.".into()));
        }
        let (_, s) = self.source(source_id)?;
        s.set_album_favorite(album_id, on, acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// An album's rating on a connected server, 0 to 5; `None` when the server keeps none.
    pub async fn album_rating(&self, source_id: &str, album_id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<Option<u8>, ToggleError> {
        if !cratarr_media::covers::valid_item_id(album_id) {
            return Err(ToggleError::Refused("That is not an album.".into()));
        }
        let (_, s) = self.source(source_id)?;
        s.album_rating(album_id, acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// Rates an album, 0 (none) to 5.
    pub async fn set_album_rating(&self, source_id: &str, album_id: &str, stars: u8, acting: &cratarr_core::serve::who::Acting) -> Result<u8, ToggleError> {
        if !cratarr_media::covers::valid_item_id(album_id) {
            return Err(ToggleError::Refused("That is not an album.".into()));
        }
        let (_, s) = self.source(source_id)?;
        s.set_album_rating(album_id, stars.min(5), acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))?;
        Ok(stars.min(5))
    }

    /// The favourite tracks of a connected server (their ids): Home's Favourite tracks.
    pub async fn favorite_tracks(&self, source_id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<String>, ToggleError> {
        let (_, s) = self.source(source_id)?;
        s.favorite_tracks(acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// The favourite albums of a connected server (their ids): the Library's Favourites only, the album panel's heart.
    pub async fn favorite_albums(&self, source_id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<String>, ToggleError> {
        let (_, s) = self.source(source_id)?;
        s.favorite_albums(acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// The favourite artists of a connected server, by name: Artists' Favourites only (0.9.15-1).
    pub async fn favorite_artists(&self, source_id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<String>, ToggleError> {
        let (_, s) = self.source(source_id)?;
        s.favorite_artists(acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// How the owner used each album of a connected server (plays, last played, rating): the Library's orders and
    /// filters.
    pub async fn album_uses(&self, source_id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<std::collections::BTreeMap<String, cratarr_store::source::AlbumUse>, ToggleError> {
        let (_, s) = self.source(source_id)?;
        s.album_uses(acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// An album of a connected server, for its view in the panel.
    /// Several albums' tracks in one call (0.9.4): the albums in the order given (`(source, album)`), each one's in play
    /// order. A source read once for all its albums; an album, or a source, that cannot be read left out.
    pub async fn tracks_of_albums(&self, albums: &[(String, String)]) -> Vec<AlbumsTrack> {
        let mut by_source: Vec<(&str, Vec<String>)> = Vec::new();
        for (source, id) in albums.iter().filter(|(_, id)| cratarr_media::covers::valid_item_id(id)) {
            match by_source.iter_mut().find(|(s, _)| *s == source.as_str()) {
                Some((_, ids)) => ids.push(id.clone()),
                None => by_source.push((source.as_str(), vec![id.clone()])),
            }
        }
        let mut of: std::collections::HashMap<(String, String), Vec<cratarr_store::source::AlbumTrack>> = std::collections::HashMap::new();
        for (source_id, ids) in by_source {
            let tracks = match self.source(source_id) {
                Ok((_, s)) => s.tracks_of_albums(&ids).await,
                Err(e) => Err(anyhow::anyhow!("{e}")),
            };
            match tracks {
                Ok(t) => t.into_iter().for_each(|(album, t)| of.entry((source_id.to_string(), album)).or_default().push(t)),
                Err(e) => tracing::warn!("{source_id}: {} albums' tracks not read: {e:#}", ids.len()),
            }
        }
        let mut out: Vec<AlbumsTrack> = albums
            .iter()
            .filter_map(|k| Some((k, of.remove(k)?)))
            .flat_map(|((source, album), tracks)| {
                tracks.into_iter().map(move |t| AlbumsTrack {
                    source: source.clone(),
                    id: t.id,
                    name: t.title,
                    artist: t.artist,
                    album: t.album,
                    album_id: album.clone(),
                    album_type: None,
                    album_secondary: Vec::new(),
                    duration_secs: t.duration_secs,
                })
            })
            .collect();
        // GOTO.S1, S6: Cratarr's own tracks each with its record's type, one read for the answer.
        let own: Vec<String> = out.iter().filter(|t| t.source == cratarr_base::source::cratarr::KIND.id).map(|t| t.album_id.clone()).collect();
        let types = self.lib.served().filter(|_| !own.is_empty()).map(|s| s.record_types(&own)).unwrap_or_default();
        for t in out.iter_mut().filter(|t| t.source == cratarr_base::source::cratarr::KIND.id) {
            if let Some((kind, secondary)) = types.get(&t.album_id) {
                (t.album_type, t.album_secondary) = (kind.clone(), secondary.clone());
            }
        }
        out
    }

    pub async fn album_view(&self, source_id: &str, album_id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<AlbumView, ToggleError> {
        if !cratarr_media::covers::valid_item_id(album_id) {
            return Err(ToggleError::Refused("That is not an album.".into()));
        }
        let (_, s) = self.source(source_id)?;
        // The server's own words (a request and its status) go to the log, not the page. A record not had that was forgotten
        // (RT01) says so, by its tombstone.
        let tracks = match s.tracks_of_album(album_id).await {
            Ok(tracks) => tracks,
            Err(e) => {
                if source_id == cratarr_base::source::cratarr::KIND.id {
                    let (c, id) = (self.lib.catalogue(), album_id.to_string());
                    if let Ok(Some(gone)) = cratarr_core::run::spawn_blocking(move || cratarr_base::app::retention_base::unknown_album(&c, &id)).await {
                        return Err(gone);
                    }
                    // A record not had is no album of the library: its page answers from the catalogue (C54, `record_view`).
                    if let Some(n) = cratarr_library::ids::record_number(album_id) {
                        // A record had whose tracks will not read is said, with its id and the cause (the owner, 2026-12-07);
                        // one not had has none to read.
                        let c = self.lib.catalogue();
                        let had = matches!(cratarr_core::run::spawn_blocking(move || c.record(n)).await, Ok(Ok(Some(r))) if r.had);
                        if had {
                            tracing::warn!(target: "library", record = %album_id, reason = %format!("{e:#}"), "a record had whose tracks will not read");
                        } else {
                            tracing::debug!("{source_id}: album {album_id}: {e:#}");
                        }
                        return Err(ToggleError::Refused("The server could not read this album.".into()));
                    }
                }
                tracing::warn!("{source_id}: album {album_id}: {e:#}");
                return Err(ToggleError::Refused("The server could not read this album.".into()));
            }
        };
        let first = tracks.first();
        let (title, artist, year) =
            (first.and_then(|t| t.album.clone()).unwrap_or_default(), first.and_then(|t| t.album_artist.clone()), first.and_then(|t| t.year));
        // Another server's album: its files' genres, as they read them. Cratarr's own reads its words store's, below.
        let (c, sid, ids) = (self.lib.catalogue(), source_id.to_string(), tracks.iter().map(|t| t.id.clone()).collect::<Vec<_>>());
        let per_track = cratarr_core::run::spawn_blocking(move || c.genres_of_ids(&sid, &ids)).await.unwrap_or_default();
        let genres = cratarr_rules::crates::top_words(per_track.iter().map(|g| g.as_slice()), GENRES_SHOWN);
        // What the source knows of the files (Cratarr's own library does; a source that cannot say leaves them out).
        let details = s.album_summary(album_id).await.ok().flatten();
        let (format, bitrate_kbps) = details.map_or((None, None), |d| (d.format, d.bitrate_kbps));
        let mut rows: Vec<cratarr_served::serve::playlists_row::PlaylistRow> = tracks
            .into_iter()
            .map(|t| {
                let entry = t.path.unwrap_or_else(|| t.id.clone());
                cratarr_served::serve::playlists_row::PlaylistRow {
                    picture: None,
                    artists: Vec::new(),
                    file: entry.rsplit('/').next().unwrap_or(&entry).to_string(),
                    entry,
                    id: Some(t.id),
                    name: Some(t.title),
                    artist: t.artist,
                    album: t.album,
                    duration_secs: t.duration_secs,
                    missing: false,
                    // Its place as an app's album shows it (FINDINGS-SF, `track_place`).
                    disc: t.disc,
                    track: t.number,
                    ..Default::default()
                }
            })
            .collect();
        // Other versions (0.10): the tracks whose work the library holds another recording of. Works and movements
        // (0.12, decision 0086): each track's work, with the work that holds it, so the page sets a work's heading over
        // its movements.
        if source_id == cratarr_base::source::cratarr::KIND.id
            && let Some(served) = self.lib.served()
            && let Ok(Ok(ix)) = cratarr_core::run::spawn_blocking(move || cratarr_records::app::classical::index(&served)).await
        {
            for r in rows.iter_mut() {
                let Some(id) = r.id.as_deref() else { continue };
                if ix.has_versions(id) {
                    r.has_versions = Some(true);
                }
                r.work = ix.row_work(id);
            }
        }
        let listening = s.album_listening(album_id, acting).await.unwrap_or_default();
        // Its labels (G4), as a record not had's page shows them: each a chip that opens the label's page; and where it comes from
        // (F7), its rows its files.
        let (labels, credited) = match cratarr_library::ids::record_number(album_id).filter(|_| source_id == cratarr_base::source::cratarr::KIND.id) {
            Some(record) => {
                let c = self.lib.catalogue();
                cratarr_core::run::spawn_blocking(move || (labels_of(&c, record).unwrap_or_default(), artists_of(&c, record).unwrap_or_default()))
                    .await
                    .unwrap_or_default()
            }
            None => Default::default(),
        };
        // Its words, from the one store (decision 0097).
        let words = match self.lib.served() {
            Some(served) if source_id == cratarr_base::source::cratarr::KIND.id => {
                let id = album_id.to_string();
                cratarr_core::run::spawn_blocking(move || cratarr_base::app::words::stored(&served).map(|s| s.records.get(&id).cloned())).await.ok().and_then(Result::ok).flatten()
            }
            _ => None,
        };
        // Its year by the one rule (FINDINGS-SF): Cratarr's own album's as its build read it, the edition's as detail; another
        // source's as its first track says.
        let years = match self.lib.served() {
            Some(served) if source_id == cratarr_base::source::cratarr::KIND.id => {
                let id = album_id.to_string();
                cratarr_core::run::spawn_blocking(move || served.library.album_years(&id)).await.ok().and_then(Result::ok).flatten()
            }
            _ => None,
        };
        // Its genres by the one rule (FINDINGS-SF, Q-SF-c): its words store's, as About's rows show them.
        let genres = match &words {
            Some(w) => w.kinds.iter().filter(|k| k.kind == cratarr_base::app::words::store::Kind::Genre).flat_map(|k| k.words.iter().map(|x| x.word.clone())).collect(),
            None => genres,
        };
        let year: Option<u32> = years.and_then(|y| y.shown).or_else(|| year.and_then(|y| u32::try_from(y).ok()));
        let edition = years.and_then(|y| y.edition);
        Ok(AlbumView {
            source: source_id.to_string(),
            id: album_id.to_string(),
            title,
            artist,
            year,
            genres,
            format,
            bitrate_kbps,
            rows,
            added: listening.added,
            played: listening.played,
            plays: listening.plays,
            files_state: self.file_facts.get().and_then(|f| f.state_of(source_id, album_id)),
            more: AlbumMore { words, labels, artists: credited, edition, ..AlbumMore::default() },
        })
    }

    /// What Cratarr's album `album` answers where the served library cannot read it (C54): a record not had, its own page from the
    /// catalogue, its list asked for where none is kept, or why it has none (`page_at`: what is kept alone,
    /// nothing read on a GET (RV12); the record's open reads its sources, a Bandcamp page's tags kept by that job, LK.A2); one merged into a record had, that
    /// one's view. The page's path alone: opening it marks the record opened. None: no record of the catalogue's, or one had that
    /// the library does not serve now (answered as before).
    pub async fn record_view(&self, album: &str, acting: &cratarr_core::serve::who::Acting) -> Result<Option<(AlbumView, bool)>, ToggleError> {
        let Some(record) = cratarr_library::ids::record_number(album) else { return Ok(None) };
        let outside = self.playlists.served().map_or_else(cratarr_outside::app::outside::Outside::new, |s| s.outside());
        let page = match page_at(&self.lib.catalogue(), &outside, record, cratarr_store::app::moment::now_secs()).await {
            Ok(page) => page,
            Err(e) => {
                tracing::warn!("record {album}: {e:#}");
                None
            }
        };
        match page {
            Some(RecordPage::NotHad(view)) => Ok(Some((*view, true))),
            Some(RecordPage::Held(end)) => self.album_view(cratarr_base::source::cratarr::KIND.id, &end, acting).await.map(|v| Some((v, false))),
            None => Ok(None),
        }
    }

    /// An artist of a connected server, for their view in the panel (by name, as the albums credit them).
    /// `without`: the libraries switched off (`source/library` keys): their albums and tracks left out, as every list
    /// leaves them (the owner, 2026-11-02).
    /// Cratarr's own artist goes by their id for life (C55, `id`): one asked for by name is the first of it, and the view says who.
    pub async fn artist_view(&self, source_id: &str, name: &str, id: Option<&str>, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<ArtistView, ToggleError> {
        let name = name.trim();
        let own = source_id == cratarr_base::source::cratarr::KIND.id;
        let id = id.map(str::trim).filter(|i| own && !i.is_empty());
        if name.is_empty() && id.is_none() {
            return Err(ToggleError::Refused("That is not an artist.".into()));
        }
        // ENT.2, ENT.3 (T-DC3-2): Cratarr's own artist by a bare name is the one whose shown name it is; a name no artist here has
        // answers so in words (a page, a play from outside), nothing made and nothing asked.
        if own
            && id.is_none()
            && let Some(served) = self.playlists.served()
        {
            if bare_name(&served, name).await?.is_none() {
                return Err(ToggleError::NotFound(cratarr_domain::artist::said::UNKNOWN.into()));
            }
        }
        let (_, s) = self.source(source_id)?;
        let found = match self.playlists.served() {
            Some(served) if own => {
                let account = served.account_for(acting).ok_or_else(|| ToggleError::Refused("No one is signed in.".into()))?;
                own_artist(&served, &account, id, name).await?
            }
            _ => None,
        };
        let (asked, works) = match found {
            Some((asked, works)) => (Some(asked), Some(works)),
            None => (
                None,
                s.artist_works(name, acting).await.map_err(|e| {
                    tracing::warn!("{source_id}: artist {name}: {e:#}");
                    ToggleError::Refused("The server could not read this artist.".into())
                })?,
            ),
        };
        let name = asked.as_ref().map_or(name, |a| a.name.as_str());
        let w = works.ok_or_else(|| ToggleError::Refused("This server cannot show artists.".into()))?;
        let mut rows: Vec<cratarr_served::serve::playlists_row::PlaylistRow> = w
            .tracks
            .into_iter()
            .map(|a| {
                let t = a.track;
                let entry = t.path.unwrap_or_else(|| t.id.clone());
                cratarr_served::serve::playlists_row::PlaylistRow {
                    picture: None,
                    artists: Vec::new(),
                    file: entry.rsplit('/').next().unwrap_or(&entry).to_string(),
                    entry,
                    id: Some(t.id),
                    name: Some(t.title),
                    artist: t.artist,
                    album: t.album,
                    duration_secs: t.duration_secs,
                    album_artist: t.album_artist,
                    year: t.year.map(|y| y as i32),
                    play_count: Some(a.plays),
                    last_played: a.played,
                    album_id: Some(a.album_id),
                    missing: false,
                    ..Default::default()
                }
            })
            .collect();
        // Their tempo (decision 0035), as a playlist's rows have it: the catalogue's (the BPM tag, else the analysis').
        let (c, sid, ids) = (self.lib.catalogue(), source_id.to_string(), rows.iter().filter_map(|r| r.id.clone()).collect::<Vec<_>>());
        if let Ok(Ok(facts)) = cratarr_core::run::spawn_blocking(move || c.source_rows(&sid, &ids)).await {
            for (row, f) in rows.iter_mut().filter(|r| r.id.is_some()).zip(facts) {
                row.bpm = f.bpm;
            }
        }
        // Their own references' first, else the library's (C55, `related::asked`).
        let mbid = asked.as_ref().and_then(|a| a.mbid.clone());
        // Classical (0.10), as the Library's albums say it.
        let (mut albums, mut appears_on) = (w.albums, w.appears_on);
        // Of the libraries switched on: an album of one switched off goes, and its tracks with it.
        if !without.is_empty() {
            // Cratarr's own records by their copies: its list names the copy that plays, and that one can be the library off.
            let held = match self.playlists.served() {
                Some(served) if source_id == cratarr_base::source::cratarr::KIND.id => cratarr_core::run::spawn_blocking(move || served.library.album_folders()).await.ok().and_then(Result::ok).unwrap_or_default(),
                _ => Default::default(),
            };
            let folders_off: std::collections::HashSet<i64> = self.lib.folders_off(without).into_iter().collect();
            let off = |a: &cratarr_store::source::Album| match held.get(&a.id) {
                Some(folders) => !cratarr_rules::crates::on_for(folders, &folders_off),
                None => a.library.as_ref().is_some_and(|l| without.contains(&format!("{source_id}/{l}"))),
            };
            let gone: std::collections::HashSet<String> = albums.iter().chain(&appears_on).filter(|a| off(a)).map(|a| a.id.clone()).collect();
            albums.retain(|a| !off(a));
            appears_on.retain(|a| !off(a));
            rows.retain(|r| r.album_id.as_ref().is_none_or(|a| !gone.contains(a)));
        }
        // F12.1 (the owner: "One card, 2 editions"): Cratarr's editions of one album, one card.
        if own {
            // RG6: of the editions the libraries switched on hold.
            let off = self.lib.folders_off(without);
            cratarr_records::app::editions::fold_albums(&self.lib, &mut albums, &off).await;
            cratarr_records::app::editions::fold_albums(&self.lib, &mut appears_on, &off).await;
        }
        let served = self.lib.served();
        cratarr_records::app::classical::tell(served.clone(), source_id, &mut albums).await;
        cratarr_records::app::classical::tell(served, source_id, &mut appears_on).await;
        if let Some(files) = self.file_facts.get() {
            files.tell(source_id, &mut albums);
            files.tell(source_id, &mut appears_on);
        }
        Ok(ArtistView {
            source: source_id.to_string(),
            name: name.to_string(),
            albums,
            appears_on,
            rows,
            favorite: w.favorite,
            mbid,
            id: asked.as_ref().map(|a| a.id.clone()),
            number: asked.as_ref().and_then(|a| a.number),
            namesakes: asked.as_ref().is_some_and(|a| a.namesakes),
        })
    }

    /// Cratarr's own artist asked for by their id for life (C55): the library, the asking account and the id. None: none asked
    /// for, or another server's artist.
    fn own_artist_id(&self, source_id: &str, id: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<Option<(Arc<cratarr_served::serve::Serve>, String, String)>, ToggleError> {
        let Some(id) = id.map(str::trim).filter(|i| !i.is_empty() && source_id == cratarr_base::source::cratarr::KIND.id) else { return Ok(None) };
        if cratarr_library::ids::artist_number(id).is_none() {
            return Err(ToggleError::Refused("That is not an artist.".into()));
        }
        let served = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        let account = served.account_for(acting).ok_or_else(|| ToggleError::Refused("No one is signed in.".into()))?;
        Ok(Some((served, account.to_string(), id.to_string())))
    }

    /// Makes an artist a favourite or not (the artist panel's heart): Cratarr's own by their id for life where one is given (C55).
    pub async fn artist_favorite(&self, source_id: &str, name: &str, id: Option<&str>, on: bool, acting: &cratarr_core::serve::who::Acting) -> Result<bool, ToggleError> {
        let (_, s) = self.source(source_id)?;
        // ENT.3 (T-DC3-2): a heart by a name (an outbox's replay, an old address) is a bare name, the artist whose shown name it is
        // (T-NAMES-6); one no artist here has is refused in words, nothing made.
        let by_name;
        let id = match id.map(str::trim).filter(|i| !i.is_empty()) {
            None if source_id == cratarr_base::source::cratarr::KIND.id => {
                let served = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
                let found = bare_name(&served, name).await?;
                by_name = cratarr_library::ids::artist(found.ok_or_else(|| ToggleError::NotFound(cratarr_domain::artist::said::UNKNOWN.into()))?);
                Some(by_name.as_str())
            }
            id => id,
        };
        if let Some((served, account, id)) = self.own_artist_id(source_id, id, acting)? {
            let set = cratarr_core::run::spawn_blocking(move || cratarr_base::source::cratarr::set_artist_favorite_of(&served, &account, &id, on));
            return set.await.map_err(anyhow::Error::from).and_then(|r| r).map_err(|e| ToggleError::CannotPlay(format!("{e:#}")));
        }
        s.set_artist_favorite(name.trim(), on).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// Whether an artist is a favourite (the heart on their chip); `None` where the server keeps no favourite artists. Cratarr's
    /// own by their id for life where one is given (C55).
    pub async fn artist_is_favorite(&self, source_id: &str, name: &str, id: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<Option<bool>, ToggleError> {
        let (_, s) = self.source(source_id)?;
        if let Some((served, account, id)) = self.own_artist_id(source_id, id, acting)? {
            let read = cratarr_core::run::spawn_blocking(move || cratarr_base::source::cratarr::artist_favorite_of(&served, &account, &id));
            return read.await.map_err(anyhow::Error::from).and_then(|r| r).map(Some).map_err(|e| ToggleError::CannotPlay(format!("{e:#}")));
        }
        s.artist_favorite(name.trim(), acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// Plays an album of a connected server on that server's player. Returns the player's label.
    pub async fn play_album(&self, source_id: &str, album_id: &str) -> Result<String, ToggleError> {
        if !cratarr_media::covers::valid_item_id(album_id) {
            return Err(ToggleError::Refused("That is not an album.".into()));
        }
        let (_, s) = self.source(source_id)?;
        s.play_album(album_id).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))
    }

    /// An album's image from a connected server (the album lists, the panel, the now-playing header for music
    /// outside the library). Only images come back, and the id is only ever passed on to that server.
    pub async fn album_cover(&self, source_id: &str, album_id: &str) -> Option<(String, Vec<u8>)> {
        if !cratarr_media::covers::valid_item_id(album_id) {
            return None;
        }
        let (_, s) = self.source(source_id).ok()?;
        match s.album_cover(album_id).await {
            Ok(found) => found,
            Err(e) => {
                tracing::warn!("cover of {album_id} on {source_id}: {e:#}");
                None
            }
        }
    }

    /// Marks a given track a favourite, or not.
    pub async fn track_favorite(&self, source_id: &str, id: &str, on: bool, acting: &cratarr_core::serve::who::Acting) -> Result<TrackStateView, ToggleError> {
        let (_, s, _) = self.find(source_id, id).await?;
        s.set_favorite(id, on, acting).await.map_err(|e| ToggleError::CannotPlay(format!("{e:#}")))?;
        cratarr_store::crates::favourite_changed(acting.account(), source_id, id, on);
        self.track_state(source_id, id, acting).await
    }

    /// The cover of the album that holds the given track. `NotFound` when the source or track is unknown, the track
    /// is not in a library in use, or there is no cover; `Unread` where the catalogue could not be read now (M4). The ids are
    /// only lookup keys, never paths.
    pub async fn cover(&self, source_id: &str, id: &str, if_none_match: Option<&str>) -> cratarr_media::covers::Outcome {
        use cratarr_media::{covers::Outcome, covers::resolve, covers::valid_item_id};
        if !valid_item_id(id) {
            return Outcome::NotFound;
        }
        // Where the catalogue has the track: in any of its folders, and for Cratarr's own ids without the source
        // connected (decision 0032).
        let (cat, source, item) = (self.lib.catalogue(), source_id.to_string(), id.to_string());
        let place = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<Option<(std::path::PathBuf, String)>> {
            let Some(track) = cat.track_of_source_read(&source, &item)? else { return Ok(None) };
            let Some((folder, rel)) = cat.file_of_read(track)? else { return Ok(None) };
            Ok(cat.folders().get(cratarr_domain::ids::FolderKey::of_row(folder)).cloned().map(|root| (root, rel)))
        })
        .await;
        match place {
            Ok(Ok(Some((root, rel)))) => return resolve(&root, &rel, if_none_match).await,
            Ok(Ok(None)) => {}
            Ok(Err(e)) => {
                tracing::warn!(target: "library", track = %id, reason = %format!("{e:#}"), "a cover not read now");
                return Outcome::Unread;
            }
            Err(e) => {
                tracing::warn!(target: "library", track = %id, reason = %e, "a cover not read now");
                return Outcome::Unread;
            }
        }
        let Some((a, s)) = self.lib.connected().into_iter().find(|(a, _)| a.cfg.id == source_id) else { return Outcome::NotFound };
        let Ok(track) = s.track(id).await else { return Outcome::NotFound };
        let Some(music) = self.lib.music() else { return Outcome::NotFound };
        match a.entry(Some(&music), &track) {
            Some(entry) => resolve(std::path::Path::new(&music), &entry, if_none_match).await,
            None => Outcome::NotFound,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(source: &str, track: &str) -> cratarr_listening::app::plays::PlayEvent {
        serde_json::from_value(serde_json::json!({ "id": "p", "source": source, "track": track, "at": 1_792_000_000_000_i64 })).unwrap()
    }

    #[tokio::test]
    async fn a_play_that_can_never_count_is_taken_and_one_of_a_server_away_is_left_for_later() {
        let d = std::env::temp_dir().join(format!("cratarr-hear-{}", std::process::id()));
        std::fs::create_dir_all(d.join(cratarr_store::playlists::PLAYLIST_DIR)).unwrap();
        let source = |id: &str, enabled| cratarr_store::settings::SourceConfig { id: id.into(), kind: "jellyfin".into(), enabled, libraries: Default::default(), values: Default::default() };
        let lib = cratarr_base::app::library::Library::new(None, Some(d.to_string_lossy().into_owned()), vec![source("old", false), source("away", true)], Default::default(), None, Arc::new(cratarr_store::userdata::UserData::open(None).unwrap()), None, None).await.unwrap();
        let journal = Arc::new(cratarr_store::journal::Journal::open(None).unwrap());
        let state = cratarr_store::sync_state::SyncState::open(None).unwrap();
        let sync = Arc::new(cratarr_base::app::sync::SyncService::new(lib.clone(), state, journal.clone()));
        let playing = PlayingService::new(lib.clone(), Arc::new(PlaylistService::for_tests(lib, sync, journal, None)));
        assert!(playing.hear(&play(cratarr_store::bandcamp_ids::SOURCE, &cratarr_outside::bandcamp::track_id("https://a.bandcamp.com/album/b", 1)), &cratarr_core::serve::who::Acting::Cratarr).await.is_ok(), "a preview");
        assert!(playing.hear(&play("old", "3d5336410f0c2dbfca17dd0dbc334d23"), &cratarr_core::serve::who::Acting::Cratarr).await.is_ok(), "a server switched off");
        assert!(playing.hear(&play("gone", "3d5336410f0c2dbfca17dd0dbc334d23"), &cratarr_core::serve::who::Acting::Cratarr).await.is_ok(), "a server removed");
        assert!(playing.hear(&play("away", "3d5336410f0c2dbfca17dd0dbc334d23"), &cratarr_core::serve::who::Acting::Cratarr).await.is_err(), "a server on but away");
        std::fs::remove_dir_all(&d).ok();
    }

    /// Decision 0092: an album's panel says its files' state as its list's card does, by the one `tell`, wherever it is opened
    /// from; a record whose files `tell` says nothing of says none.
    #[test]
    fn an_albums_panel_says_its_files_state_as_its_card_does() {
        struct Told;
        impl super::super::playing_host::FileFacts for Told {
            fn tell(&self, source: &str, albums: &mut [cratarr_store::source::Album]) {
                for a in albums.iter_mut().filter(|a| source == "cratarr" && a.id == "al-1") {
                    a.release.files_state = Some(cratarr_store::source::FilesState { state: "writing".into(), done: Some(1), of: Some(2), run: None, at: None, facts: None });
                }
            }
        }
        use super::super::playing_host::FileFacts;
        assert_eq!(Told.state_of("cratarr", "al-1").map(|s| (s.state, s.done, s.of)), Some(("writing".to_string(), Some(1), Some(2))));
        assert_eq!(Told.state_of("cratarr", "al-2"), None, "its files agree");
        assert_eq!(Told.state_of("jf", "al-1"), None, "another server's");
    }

    // ---- C54: the page of a record not had

    use cratarr_store::catalogue::Catalogue;
    use cratarr_domain::facts::RefTrack;
    use cratarr_store::catalogue::records::Ref;
    use cratarr_library::ids;

    /// The pages' clock in the tests, and a month.
    const NOW: i64 = 1_800_000_000;
    const MONTH: i64 = 30 * 86_400;

    /// A record not had's page, as `record_page` answers it now.
    fn page(cat: &Catalogue, record: i64) -> AlbumView {
        match record_page(cat, record, NOW).unwrap() {
            Some(RecordPage::NotHad(v)) => *v,
            _ => panic!("al-{record} is no page of a record not had"),
        }
    }

    fn track(position: u32, title: &str) -> RefTrack {
        RefTrack { side: None, disc: 1, position, title: title.into(), length_ms: Some(200_000), recording: None }
    }

    /// A record not had says so in its own answer (0.19.9, the owner: "Missing file" showed on each row until its head came): the
    /// rows and the fact arrive together. Any other album's view leaves it out.
    #[test]
    fn a_record_not_had_says_so_with_its_rows() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let record = cat.record_for_tests("Night Walks", 0);
        cat.set_reference_tracks(record, "discogs", &[track(1, "Lamplight")]).unwrap();
        let v = serde_json::to_value(page(&cat, record)).unwrap();
        assert_eq!(v["not_had"], serde_json::json!(true), "with its rows");
        assert_eq!(serde_json::to_value(AlbumMore::default()).unwrap().get("not_had"), None, "a view of an album had leaves it out");
    }

    /// C54: a record not had is a page from the catalogue: its names, year and date; its rows its counting list's (Bandcamp's here,
    /// though Discogs' comes first in the order), none of them playable; its labels; its cover's address. With no list kept it has
    /// no rows yet, and asks for one where a reference may give it; its cover is then its Bandcamp page's, and its page is kept for
    /// the preview (Q34).
    #[test]
    fn a_record_not_had_is_a_page_not_playable() {
        let _one = cratarr_store::app::switches::TEST_STATE.blocking_write();
        let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, true);
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let record = cat.record_for_tests("Night Walks", 0);
        let group = "00000000-0000-4000-8000-000000000194";
        assert!(cat.set_reference(&ids::record(record), &Ref::new("musicbrainz", "release-group", group), "link").unwrap());
        cat.db_for_tests().execute("UPDATE records SET year = 2019, released = '2019-05-17', genres = 'Ambient' WHERE id = ?1", [record]).unwrap();
        let label = cat.label_for("Low Tide Records").unwrap();
        cat.db_for_tests().execute("INSERT INTO record_labels (record, label, catno, how) VALUES (?1, ?2, 'LTR-012', 'listing')", [record, label]).unwrap();
        cat.set_reference_tracks(record, "discogs", &[track(1, "Other")]).unwrap();
        cat.set_reference_tracks(record, "bandcamp", &[track(1, "Lamplight"), track(2, "Morning")]).unwrap();
        // VR10: a count is a hand's pick alone (the fixture's worked-out count, changed by design).
        cat.set_counting(record, Some("bandcamp"), true).unwrap();
        let v = page(&cat, record);
        assert_eq!((v.id.clone(), v.title.as_str(), v.artist.as_deref(), v.year), (ids::record(record), "Night Walks", Some("Glass Harbour"), Some(2019)));
        assert_eq!((v.genres.clone(), v.more.released.as_deref()), (vec!["Ambient".to_string()], Some("2019-05-17")));
        let rows: Vec<(Option<&str>, Option<u32>, Option<f64>)> = v.rows.iter().map(|r| (r.name.as_deref(), r.track, r.duration_secs)).collect();
        assert_eq!(rows, [(Some("Lamplight"), Some(1), Some(200.0)), (Some("Morning"), Some(2), Some(200.0))], "its counting list's");
        assert!(v.rows.iter().all(|r| r.id.is_none() && r.missing), "none of them plays");
        assert!(!v.more.looking);
        assert_eq!(v.more.cover, Some(cratarr_records::app::cover_cache::record_address(record)), "F16.1 (changed by design): its own address");
        assert_eq!(serde_json::to_value(&v.more.labels).unwrap(), serde_json::json!([{ "id": ids::label(label), "name": "Low Tide Records", "catno": "LTR-012" }]));
        assert_eq!((v.more.record.clone(), v.more.release_group.as_deref()), (Some(ids::record(record)), Some(group)), "what a Want sends");
        // No list kept, a Bandcamp page alone: no rows yet, its list asked for; the page's cover, and its preview.
        let at = "https://kitetheory.bandcamp.com/album/quiet-lanes";
        let bare = cat.record_for_tests("Quiet Lanes", 0);
        assert!(cat.set_reference(&ids::record(bare), &Ref::new("bandcamp", "album", at), "link").unwrap());
        let v = page(&cat, bare);
        assert!(v.rows.is_empty() && v.more.looking);
        assert_eq!(v.more.cover, Some(cratarr_records::app::cover_cache::record_address(bare)), "F16.1 (changed by design): its own address, which tries its page's");
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, false);
        let hidden = page(&cat, bare).more.bandcamp;
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, was);
        assert_eq!((v.more.bandcamp.as_deref(), v.more.labels.len()), (Some(at), 0));
        assert_eq!(hidden, None, "G1: Bandcamp switched off, no preview offered");
    }

    /// 0.19.9 (the owner, 2026-12-20: "When Discogs is the tracklist provider, the tracklist cannot be used to queue the Bandcamp
    /// tracks"): a record not had whose Bandcamp page has a row's track plays it from the page, whichever list it shows; a row the page
    /// has not stays unplayable. With Bandcamp switched off, no row plays.
    #[test]
    fn a_record_not_had_plays_the_rows_its_bandcamp_page_has() {
        let _one = cratarr_store::app::switches::TEST_STATE.blocking_write();
        let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, true);
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let record = cat.record_for_tests("Vapour Lanes", 0);
        let at = "https://kitetheory.bandcamp.com/album/vapour-lanes";
        assert!(cat.set_reference(&ids::record(record), &Ref::new("bandcamp", "album", at), "link").unwrap());
        cat.set_reference_tracks(record, "discogs", &[track(1, "Lamplight"), track(2, "Morning"), track(3, "Coda")]).unwrap();
        cat.set_reference_tracks(record, "bandcamp", &[track(1, "Morning"), track(2, "Lamplight")]).unwrap();
        let v = page(&cat, record);
        let rows: Vec<(Option<&str>, Option<String>, Option<&str>, bool)> = v.rows.iter().map(|r| (r.name.as_deref(), r.id.clone(), r.source.as_deref(), r.missing)).collect();
        let bc = |n| Some(cratarr_outside::bandcamp::track_id(at, n));
        assert_eq!(
            rows,
            [(Some("Lamplight"), bc(2), Some("bandcamp"), false), (Some("Morning"), bc(1), Some("bandcamp"), false), (Some("Coda"), None, None, true)],
            "Discogs' list, its rows played from the page"
        );
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, false);
        let off = page(&cat, record);
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, was);
        assert!(off.rows.iter().all(|r| r.id.is_none() && r.missing && r.source.is_none()), "G1: Bandcamp off, none plays");
    }

    /// C54 (G3): a record merged into another answers as that one: its page moves to the record it is now; merged into a record
    /// had, that record's usual view answers. A record had is the library's, no page.
    #[test]
    fn a_merged_record_moves() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let (from, into) = (cat.record_for_tests("Two Rooms", 0), cat.record_for_tests("Two Rooms (Deluxe)", 0));
        cat.merge_records(from, into).unwrap();
        let v = page(&cat, from);
        assert_eq!((v.id, v.title), (ids::record(into), "Two Rooms (Deluxe)".to_string()));
        let (gone, had) = (cat.record_for_tests("Signal", 0), cat.record_for_tests("Signal", 2));
        cat.merge_records(gone, had).unwrap();
        assert!(matches!(record_page(&cat, gone, NOW).unwrap(), Some(RecordPage::Held(id)) if id == ids::record(had)), "its usual view");
        assert!(record_page(&cat, had, NOW).unwrap().is_none(), "a record had is the library's");
    }

    /// C54, RT01: opening a record's page marks it opened, never earlier than it was, and only it: it is kept six months from
    /// then, though no list showed it for longer.
    #[test]
    fn opening_a_record_marks_it_opened() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let (opened, other) = (cat.record_for_tests("Undertow", 0), cat.record_for_tests("Open Water", 0));
        cat.db_for_tests().execute("UPDATE records SET seen_at = ?1", [NOW - 7 * MONTH]).unwrap();
        let at = |id: i64| cat.db_for_tests().query_row("SELECT opened_at FROM records WHERE id = ?1", [id], |r| r.get::<_, Option<i64>>(0)).unwrap();
        record_page(&cat, opened, NOW - MONTH).unwrap();
        assert_eq!(at(opened), Some(NOW - MONTH));
        record_page(&cat, opened, NOW - 2 * MONTH).unwrap();
        assert_eq!(at(opened), Some(NOW - MONTH), "never earlier than it was");
        assert_eq!(at(other), None, "only the record opened");
        assert_eq!(cat.forget_quiet(NOW, &Default::default()).unwrap(), [other], "the record opened stays");
    }

    /// Z11: a record not had's page never waits on the writer: while a build holds it, the page answers, its list's rows from a
    /// reader, and its opening's mark is skipped (a missed mark only shortens the keep by one visit); the writer free, it is marked.
    #[test]
    fn a_record_page_never_waits_on_the_writer() {
        let dir = std::env::temp_dir().join(format!("cratarr-page-writer-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let cat = Catalogue::open(Some(&dir.join("catalogue.sqlite")), Vec::new()).unwrap();
        let record = cat.record_for_tests("Night Walks", 0);
        cat.set_reference_tracks(record, "musicbrainz", &[track(1, "Lamplight")]).unwrap();
        let opened_at = || cat.db_for_tests().query_row("SELECT opened_at FROM records WHERE id = ?1", [record], |r| r.get::<_, Option<i64>>(0)).unwrap();
        let build = cat.writer_for_tests();
        let answered = std::thread::scope(|s| {
            let (tx, rx) = std::sync::mpsc::channel();
            let c = &cat;
            s.spawn(move || tx.send(record_page(c, record, NOW).map(|p| matches!(p, Some(RecordPage::NotHad(v)) if v.rows.len() == 1))).ok());
            let answered = rx.recv_timeout(std::time::Duration::from_secs(5));
            drop(build);
            answered
        });
        assert!(answered.expect("answered while a build holds the writer").unwrap(), "its page, its list's rows");
        assert_eq!(opened_at(), None, "the mark skipped");
        record_page(&cat, record, NOW).unwrap();
        assert_eq!(opened_at(), Some(NOW), "the writer free: marked");
        drop(cat);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// OQ16 (a): a retired record's page is a record not had's, what a Want sends with it, and says when it went from Music; one
    /// never had says nothing of the kind.
    #[test]
    fn a_retired_record_says_until_when() {
        const WENT: i64 = 1_790_000_000;
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let record = cat.record_for_tests("Harbour Lights", 2);
        cat.db_for_tests().execute("UPDATE tracks SET retired_at = ?2 WHERE record = ?1", [record, WENT]).unwrap();
        cat.db_for_tests().execute("UPDATE records SET retired_at = ?2 WHERE id = ?1", [record, WENT]).unwrap();
        let v = page(&cat, record);
        assert_eq!(v.more.record, Some(ids::record(record)), "its page; when it went is its entity's state (RV9)");
    }

    /// G4: an owned record's labels, as its view shows them (`labels_of`): each by its `la-` id, its name and its catalogue number
    /// where it has one, so the page shows chips that open the label's page, as for a record not had.
    #[test]
    fn an_owned_records_labels_open_their_pages() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let owned = cat.record_for_tests("Tide Tables", 2);
        let (low, kite) = (cat.label_for("Low Tide Records").unwrap(), cat.label_for("Kite Records").unwrap());
        for (label, catno) in [(low, "LTR-007"), (kite, "")] {
            cat.db_for_tests().execute("INSERT INTO record_labels (record, label, catno, how) VALUES (?1, ?2, ?3, 'files')", rusqlite::params![owned, label, catno]).unwrap();
        }
        let mut labels = serde_json::to_value(labels_of(&cat, owned).unwrap()).unwrap().as_array().cloned().unwrap();
        labels.sort_by_key(|l| l["name"].as_str().unwrap_or_default().to_string());
        assert_eq!(
            serde_json::Value::Array(labels),
            serde_json::json!([{ "id": ids::label(kite), "name": "Kite Records" }, { "id": ids::label(low), "name": "Low Tide Records", "catno": "LTR-007" }])
        );
    }

    /// M8, M9 (the review of 1.2): a record's view names its credited artists in credit order, each by their id for life, a record
    /// not had's and a had one's alike: the second "Coma" by their own id, never the first's by the name.
    #[test]
    fn a_records_view_names_its_artists_by_id_in_credit_order() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let (kite, coma) = (cat.artist_for("Kite Theory").unwrap(), cat.artist_for("Coma").unwrap());
        let second = cat.artist_apart("Coma").unwrap();
        let (wanted, owned) = (cat.record_for_tests("Viaggio", 0), cat.record_for_tests("Tide Tables", 2));
        for (record, artist, at) in [(wanted, second, 1), (wanted, kite, 0), (owned, coma, 0)] {
            cat.db_for_tests().execute("INSERT OR REPLACE INTO record_artists (record, artist, position, how) VALUES (?1, ?2, ?3, 'listing')", rusqlite::params![record, artist, at]).unwrap();
        }
        let shown = serde_json::to_value(&page(&cat, wanted).more).unwrap();
        assert_eq!(shown["artists"], serde_json::json!([{ "name": "Kite Theory", "id": ids::artist(kite) }, { "name": "Coma", "id": ids::artist(second) }]));
        let had = artists_of(&cat, owned).unwrap();
        assert!(had.contains(&ArtistOf { name: "Coma".into(), id: ids::artist(coma) }), "{had:?}");
    }

    /// RV9: a record's view carries its rows and words, never its state: who has it, until when it was in Music, its sources and its
    /// editions are its entity's (`GET /api/records/{id}`). `request` stays for Discover's Bandcamp albums (RV7). Changed by design
    /// (0.19.9, 88d48ea0b): not had arrives with its rows (`a_record_not_had_says_so_with_its_rows`).
    #[test]
    fn album_view_carries_no_record_state() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let (_, wanted) = (cat.record_for_tests("Tide Tables", 2), cat.record_for_tests("Tide Tables", 0));
        let v = serde_json::to_value(page(&cat, wanted)).unwrap();
        for f in ["have", "was_until", "sources", "editions"] {
            assert!(v.get(f).is_none(), "{f} in the view: {v}");
        }
    }

    // ---- C55: an artist page for anyone, by id or name

    /// Cratarr's own library, in memory, its catalogue attached.
    fn own_library() -> Arc<cratarr_served::serve::Serve> {
        let served = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        served.attach_catalogue(Arc::new(Catalogue::open(None, Vec::new()).unwrap()));
        served
    }

    /// C55: an artist with no albums here (a record not had of theirs alone) is a page all the same: by their id, their name and
    /// number, no albums, no rows. A forgotten id is no longer known; an id never given is no artist.
    #[tokio::test]
    async fn an_artist_with_no_albums_here_is_a_page() {
        let served = own_library();
        let cat = served.catalogue().clone();
        let artist = cat.artist_for("Paper Lantern").unwrap();
        let record = cat.record_for_tests("After Hours", 0);
        cat.db_for_tests().execute("INSERT INTO record_artists (record, artist, position, how) VALUES (?1, ?2, 0, 'listing')", [record, artist]).unwrap();
        let (asked, works) = own_artist(&served, &AccountId::from_raw("me"), Some(ids::artist(artist).as_str()), "").await.unwrap().expect("a page");
        assert_eq!((asked.id, asked.name.as_str(), asked.number, asked.namesakes), (ids::artist(artist), "Paper Lantern", Some(1), false));
        assert!(works.albums.is_empty() && works.appears_on.is_empty() && works.tracks.is_empty(), "nothing here");
        assert_eq!(works.favorite, Some(false));
        let gone = cat.artist_for("Quiet Lanes").unwrap();
        let kept: std::collections::BTreeSet<i64> = [artist].into();
        assert_eq!(cat.forget_quiet_artists(cratarr_store::app::moment::now_secs() + 2 * 86_400, &kept).unwrap(), [gone]);
        assert!(matches!(own_artist(&served, &AccountId::from_raw("me"), Some(ids::artist(gone).as_str()), "").await, Err(ToggleError::Gone(_))), "no longer known");
        assert!(matches!(own_artist(&served, &AccountId::from_raw("me"), Some("ar-999999"), "").await, Err(ToggleError::Refused(_))), "no artist");
    }

    /// C55: an artist asked for by name hands back the id it resolved: the first of the name, with their number and whether
    /// another has it, named as asked. By that other's id, the view is theirs. A name no artist has is no one's.
    #[tokio::test]
    async fn a_name_hands_back_its_id() {
        let served = own_library();
        let cat = served.catalogue().clone();
        let (first, second) = (cat.artist_for("Rone").unwrap(), cat.artist_apart("Rone").unwrap());
        let (asked, _) = own_artist(&served, &AccountId::from_raw("me"), None, " rone ").await.unwrap().expect("the first of the name");
        assert_eq!((asked.id, asked.name.as_str(), asked.number, asked.namesakes), (ids::artist(first), "rone", Some(1), true));
        let (asked, _) = own_artist(&served, &AccountId::from_raw("me"), Some(ids::artist(second).as_str()), "Rone").await.unwrap().expect("the second");
        assert_eq!((asked.id, asked.name.as_str(), asked.number), (ids::artist(second), "Rone", Some(2)), "by id, though another has the name");
        assert!(own_artist(&served, &AccountId::from_raw("me"), None, "Nobody Here").await.unwrap().is_none());
    }

    // ---- F1 (preview 1's fix batch): a record not had says why it has no tracks

    use cratarr_records::{
        app::references::page_read_of, app::references::page_read_settled, app::references::Read, app::references::Said,
        app::references::TestState,
    };
    use cratarr_store::{app::switches::DISCOGS, app::switches::MUSICBRAINZ, app::switches::set_for_tests};

    /// A record not had's page as `record_view` answers it at `now`, its list asked for through `read`.
    async fn opened<R, F>(cat: &Arc<Catalogue>, record: i64, now: i64, read: R) -> AlbumView
    where
        R: Fn(Ref) -> F + Send + Sync + 'static,
        F: std::future::Future<Output = Result<Option<Read>>> + Send + 'static,
    {
        match open_at(cat, record, now, read).await.unwrap() {
            Some(RecordPage::NotHad(v)) => *v,
            _ => panic!("al-{record} is no page of a record not had"),
        }
    }

    /// A reader that keeps what it is asked and answers `answer`.
    fn asking(asked: &Arc<std::sync::Mutex<Vec<String>>>, answer: fn() -> Result<Option<Read>>) -> impl Fn(Ref) -> std::future::Ready<Result<Option<Read>>> + Clone + Send + Sync + 'static {
        let asked = asked.clone();
        move |r: Ref| {
            asked.lock().unwrap().push(format!("{}:{}", r.source, r.kind));
            std::future::ready(answer())
        }
    }

    fn off(source: &'static str) -> Said {
        Said { source, said: "off", until: None }
    }

    /// F1.1: a record not had every source of whose references is switched off says so at once, as the page reads it: no rows, not
    /// looking, MusicBrainz and Discogs said off, nothing asked and no read kept for it (one switched on is read at once). Never
    /// Bandcamp named: it has no page. F1.4: one with no reference, or only an AcoustID one, says it has none to read one from.
    #[tokio::test]
    async fn a_record_whose_sources_are_switched_off_says_so_at_once() {
        let _state = TestState::set().await;
        set_for_tests(MUSICBRAINZ, false);
        set_for_tests(DISCOGS, false);
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = cat.record_for_tests("Answered", 0);
        for r in [Ref::new("musicbrainz", "release-group", "00000000-0000-4000-8000-000000000514"), Ref::new("discogs", "master", "4001")] {
            assert!(cat.set_reference(&ids::record(record), &r, "link").unwrap());
        }
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let t = cratarr_store::app::moment::now_secs();
        let v = opened(&cat, record, t, asking(&asked, || Ok(None))).await;
        assert!(v.rows.is_empty() && !v.more.looking, "said at once, not being read");
        assert_eq!(v.more.no_list, Some(vec![off("musicbrainz"), off("discogs")]));
        assert!(asked.lock().unwrap().is_empty(), "nothing asked");
        assert_eq!(page_read_of(&cat, record), None, "no read kept for it");
        let shown = serde_json::to_value(&v).unwrap();
        assert_eq!(shown["no_list"], serde_json::json!([{ "source": "musicbrainz", "said": "off" }, { "source": "discogs", "said": "off" }]), "{shown}");
        assert!(shown.get("looking").is_none() && shown.get("reading").is_none(), "{shown}");
        // F1.4: no reference to read one from.
        let bare = cat.record_for_tests("Quiet Lanes", 0);
        let heard = cat.record_for_tests("Lamplight", 0);
        cat.set_reference(&ids::record(heard), &Ref::new("acoustid", "track", "00000000-0000-4000-8000-000000000515"), "link").unwrap();
        for record in [bare, heard] {
            let v = opened(&cat, record, t, asking(&asked, || Ok(None))).await;
            assert_eq!((v.rows.len(), v.more.looking, v.more.no_list.clone()), (0, false, Some(Vec::new())), "{record}");
            assert_eq!(serde_json::to_value(&v).unwrap()["no_list"], serde_json::json!([]));
        }
        assert!(asked.lock().unwrap().is_empty(), "nothing asked");
    }

    /// F1.7 (kind 3, a pin): a list kept another way after a read came to none (Soulseek's `tracklist`, Search now): the next open shows
    /// its rows, never the old reason beside them, and reads nothing.
    #[tokio::test]
    async fn a_list_kept_since_shows_its_rows_not_the_old_reason() {
        let _state = TestState::set().await;
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = cat.record_for_tests("Answered", 0);
        assert!(cat.set_reference(&ids::record(record), &Ref::new("musicbrainz", "release", "r17"), "link").unwrap());
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let away = asking(&asked, || Err(anyhow::anyhow!("MusicBrainz answered 503 Service Unavailable")));
        let t = cratarr_store::app::moment::now_secs();
        assert!(opened(&cat, record, t, away.clone()).await.more.looking);
        page_read_settled(&cat, record).await;
        assert!(!opened(&cat, record, t + 60, away.clone()).await.more.looking, "its read came to nothing");
        cat.set_reference_tracks(record, "musicbrainz", &[track(1, "Lamplight"), track(2, "Morning")]).unwrap();
        let v = opened(&cat, record, t + 180, away.clone()).await;
        assert_eq!((v.rows.len(), v.more.looking, v.more.no_list.clone()), (2, false, None), "the rows, not the old reason");
        assert_eq!(page(&cat, record).rows.len(), 2);
        assert_eq!(asked.lock().unwrap().len(), 1, "nothing read again");
    }

    // ---- F7 (preview 1's fix batch): About says where a record comes from

    /// F7.1: a record's About names where it comes from (`sources`). A record not had (a MusicBrainz release group, a Bandcamp page)
    /// names both in the design's order while its list is read, none marked; once its page read its list from MusicBrainz, MusicBrainz's
    /// is marked as giving its tracks, Bandcamp's page not read. An album had (a MusicBrainz release) names its release, none marked:
    /// its rows are its files; its AcoustID reference is not named. A record with no reference names none, and its answer has no
    /// `sources`. Never an address the guard for outside hosts refuses (a page off Bandcamp's hosts, a name and key in it), a query
    /// (a token), an id that is no id, or a reference of another kind (a recording).
    #[tokio::test]
    async fn a_records_about_says_where_it_comes_from() {
        let _state = TestState::set().await;
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let (group, page_bc) = ("00000000-0000-4000-8000-000000000701", "https://kitetheory.bandcamp.com/album/answered");
        let record = cat.record_for_tests("Answered", 0);
        for r in [Ref::new("musicbrainz", "release-group", group), Ref::new("bandcamp", "album", page_bc)] {
            assert!(cat.set_reference(&ids::record(record), &r, "link").unwrap());
        }
        let named = |c: &Catalogue, r: i64| source_refs(c, r, false).unwrap().into_iter().map(|s| (s.source, s.kind, s.url, s.tracks)).collect::<Vec<_>>();
        let group_page = format!("https://musicbrainz.org/release-group/{group}");
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        // RV9: the sources are the entity's, read from the catalogue, so the read is held at a gate while they are named: none
        // marked while its list is being read.
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let reads = {
            let (asked, gate) = (asked.clone(), gate.clone());
            move |r: Ref| {
                asked.lock().unwrap().push(format!("{}:{}", r.source, r.kind));
                let gate = gate.clone();
                async move {
                    let _open = gate.acquire().await;
                    Ok::<Option<Read>, anyhow::Error>(Some((vec![track(1, "Lamplight"), track(2, "Morning")], None, Default::default())))
                }
            }
        };
        let t = cratarr_store::app::moment::now_secs();
        let first = opened(&cat, record, t, reads.clone()).await;
        assert!(first.more.looking, "its list being read");
        assert_eq!(named(&cat, record), [("musicbrainz", "release-group", group_page.clone(), false), ("bandcamp", "album", page_bc.to_string(), false)], "both, none marked yet");
        gate.add_permits(1);
        page_read_settled(&cat, record).await;
        let read = opened(&cat, record, t + 1, reads).await;
        assert_eq!(read.rows.len(), 2, "its list, read from MusicBrainz");
        assert_eq!(named(&cat, record), [("musicbrainz", "release-group", group_page.clone(), true), ("bandcamp", "album", page_bc.to_string(), false)]);
        // VR1, changed by design: every source with a reference is read, each once a round (decision 0105 rule 1).
        assert_eq!(*asked.lock().unwrap(), ["musicbrainz:release-group", "bandcamp:album"], "every source read, MusicBrainz first");
        assert_eq!(
            serde_json::to_value(source_refs(&cat, record, false).unwrap()).unwrap(),
            serde_json::json!([{ "source": "musicbrainz", "kind": "release-group", "url": group_page, "tracks": true }, { "source": "bandcamp", "kind": "album", "url": page_bc }])
        );
        // An album had: its release, nothing marked; its AcoustID reference not named.
        let owned = cat.record_for_tests("Tide Tables", 2);
        let release = "00000000-0000-4000-8000-000000000702";
        for r in [Ref::new("musicbrainz", "release", release), Ref::new("acoustid", "track", "00000000-0000-4000-8000-000000000703")] {
            assert!(cat.set_reference(&ids::record(owned), &r, "files").unwrap());
        }
        assert_eq!(
            serde_json::to_value(source_refs(&cat, owned, true).unwrap()).unwrap(),
            serde_json::json!([{ "source": "musicbrainz", "kind": "release", "url": format!("https://musicbrainz.org/release/{release}") }])
        );
        // No reference: none, and no `sources` in its answer.
        let bare = cat.record_for_tests("Quiet Lanes", 0);
        assert!(source_refs(&cat, bare, true).unwrap().is_empty());
        // Never an address the guard refuses, a query, a name and key, an id that is none, a recording; a master by its number.
        let odd = cat.record_for_tests("Night Walks", 0);
        for r in [
            Ref::new("bandcamp", "album", "https://music.example.org/album/night-walks"),
            Ref::new("bandcamp", "album", "https://user:key@kitetheory.bandcamp.com/album/night-walks-live"),
            Ref::new("bandcamp", "album", "https://kitetheory.bandcamp.com/album/night-walks?token=secret"),
            Ref::new("musicbrainz", "release-group", "not-an-id/../x?key=secret"),
            Ref::new("musicbrainz", "recording", "00000000-0000-4000-8000-000000000704"),
            Ref::new("discogs", "master", "4001"),
            Ref::new("discogs", "release", "4002?token=secret"),
            Ref::new("discogs", "release", "r4003"),
        ] {
            cat.set_reference(&ids::record(odd), &r, "link").unwrap();
        }
        let shown = named(&cat, odd);
        assert_eq!(
            shown,
            [("discogs", "master", "https://www.discogs.com/master/4001".to_string(), false), ("bandcamp", "album", "https://kitetheory.bandcamp.com/album/night-walks".to_string(), false)]
        );
        for (source, _, url, _) in shown {
            let u = reqwest::Url::parse(&url).unwrap();
            let guard = if source == "bandcamp" { cratarr_store::app::reach::Purpose::BandcampPages } else { cratarr_store::app::reach::Purpose::Metadata };
            assert!(guard.allows(&u) && u.query().is_none() && u.username().is_empty() && u.password().is_none(), "{url}");
        }
    }
}
