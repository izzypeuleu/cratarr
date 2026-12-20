//! A record's references (0.14, the owner, 2026-11-02: one Health item for them): each source that may know the record
//! (MusicBrainz, Discogs, Bandcamp, AcoustID), as agreeing, differing, found (known, not compared) or missing, with what
//! it says (its tracks, year, type, page); which one counts; and whether the record was checked by hand. A record no
//! reference speaks for is Health's item.
//!
//! - **Kept in the catalogue** (decision 0100, `catalogue::records`): what each source knows the record by, and the tracklist
//!   each gives. What 0.14 kept as one JSON an album (`Chosen`, in `record_references`) moved there at 0.17's step
//!   (`step_017`), which alone reads it now.
//! - **One measure of agreeing:** a source's list agrees with the files as `identity::agrees` says, row and count alike, and
//!   the one that counts is `identity::counting`'s, worked out whenever a list arrives (`work_out`) unless chosen by hand: "Use
//!   this", or a link pasted.
//! - **A list read once:** one not kept yet is read when the record is opened, and kept: MusicBrainz's release (its own titles,
//!   which a match keeps none of), Discogs' release. Bandcamp's page is looked up when the record is opened, as before, and read
//!   then; what it found is kept as a guess.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use cratarr_store::catalogue::Catalogue;
use cratarr_store::{catalogue::identity, catalogue::identity::Listed};
use cratarr_domain::facts::RefTrack;
use cratarr_store::{catalogue::records::RecordRow, catalogue::records::Ref, catalogue::records::ReferenceRow};
use cratarr_store::catalogue::step_018::main_ref;
use cratarr_library::ids;

use cratarr_store::app::moment::now_secs;
use super::records_host::RecordsHost;

/// A source a record's references are read from, as its row and its choices name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[serde(rename_all = "lowercase")]
pub enum ReferenceSource {
    Musicbrainz,
    Discogs,
    Bandcamp,
    Acoustid,
}

impl ReferenceSource {
    /// Every source, in the order a record's entry lists them.
    pub const ALL: &[Self] = &[ReferenceSource::Musicbrainz, ReferenceSource::Discogs, ReferenceSource::Bandcamp, ReferenceSource::Acoustid];

    /// The source of this name; none for a name no source has.
    pub fn of(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|s| s.as_str() == name)
    }

    /// Its name, as a reference and a list kept of it name it.
    pub fn as_str(self) -> &'static str {
        match self {
            ReferenceSource::Musicbrainz => "musicbrainz",
            ReferenceSource::Discogs => "discogs",
            ReferenceSource::Bandcamp => "bandcamp",
            ReferenceSource::Acoustid => "acoustid",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct References {
    pub album: String,
    pub title: String,
    pub artist: String,
    pub sources: Vec<Source>,
    /// The source that counts: worked out from the lists and the files, or chosen ("Use this", a link pasted); none where
    /// none fits and none was chosen.
    pub counting: Option<ReferenceSource>,
    pub by_hand: bool,
    /// The record's read a choice began (LOOKUPS Found 10, RI.10, LK.A1: a link pasted, a Confirm), to follow by its key; what
    /// it learns reaches the page by `changed`. None on a GET.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub task: Option<ReadTask>,
}

/// How a source's list stands to the record: agrees, differs, found (known, not held against the record), missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "ReferenceState"))]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Agrees,
    Differs,
    Found,
    Missing,
}

impl Standing {
    /// Every standing a source's row can have.
    pub const ALL: &[Self] = &[Standing::Agrees, Standing::Differs, Standing::Found, Standing::Missing];
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "Reference"))]
pub struct Source {
    pub source: ReferenceSource,
    pub state: Standing,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub tracks: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub year: Option<u32>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub url: Option<String>,
    /// Its tracks' lengths (ms), in its order, where it has them: side by side with the record's.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub lengths: Option<Vec<i64>>,
    /// Found by guessing (a search by name, not an id the files carry), until confirmed once.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub guessed: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub confirmed: bool,
    /// One sentence: what it says, or why it differs.
    pub said: String,
}

/// What 0.14 kept of a record's references (`record_references`, JSON an album). Read by 0.17's step alone, which moves it
/// into the catalogue: `counting` a choice by hand, `by_hand` "Checked by hand", the links pasted, the guesses confirmed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Chosen {
    #[serde(default)]
    pub counting: Option<String>,
    #[serde(default)]
    pub by_hand: bool,
    /// Links pasted by hand, by source.
    #[serde(default)]
    pub links: std::collections::BTreeMap<String, String>,
    /// Sources found by guessing that were confirmed once.
    #[serde(default)]
    pub confirmed: std::collections::BTreeSet<String>,
}

/// What a pasted link names: a MusicBrainz release or release group, a Discogs release or master (a language before it, a
/// name after its number, or Discogs' older `/master/view/N`, which 0.16 kept as pasted), a Bandcamp album page. None for
/// anything else.
pub fn ref_of_link(url: &str) -> Option<Ref> {
    let url = url.trim();
    let u = reqwest::Url::parse(url).ok()?;
    if !matches!(u.scheme(), "https" | "http") {
        return None;
    }
    let host = u.host_str()?.to_ascii_lowercase();
    let segments: Vec<&str> = u.path_segments()?.filter(|s| !s.is_empty()).collect();
    if host == "musicbrainz.org" || host.ends_with(".musicbrainz.org") {
        let [kind @ ("release" | "release-group"), id, ..] = segments.as_slice() else { return None };
        let id = id.to_ascii_lowercase();
        return cratarr_store::userdata::is_mbid(&id).then(|| Ref::new("musicbrainz", kind, &id));
    }
    if host == "discogs.com" || host.ends_with(".discogs.com") {
        let kind = segments.iter().position(|s| *s == "release" || *s == "master")?;
        let at = if segments.get(kind + 1) == Some(&"view") { kind + 1 } else { kind };
        let number: u64 = segments.get(at + 1)?.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()?;
        return Some(Ref::new("discogs", segments[kind], &number.to_string()));
    }
    if host.ends_with(".bandcamp.com") && u.path().starts_with("/album/") {
        return cratarr_store::bandcamp_ids::album_page(url).map(|page| Ref::new("bandcamp", "album", &page));
    }
    None
}

/// A reference's page at its source.
pub fn url_of(r: &Ref) -> Option<String> {
    Some(match (r.source.as_str(), r.kind.as_str()) {
        ("musicbrainz", "release" | "release-group") => format!("https://musicbrainz.org/{}/{}", r.kind, r.value),
        ("discogs", "release" | "master") => format!("https://www.discogs.com/{}/{}", r.kind, r.value),
        ("bandcamp", "album") => r.value.clone(),
        _ => return None,
    })
}

/// MusicBrainz's list of a release, as `track_fetch` reads it: its own titles, lengths and recordings.
pub fn list_of_release(v: &super::track_fetch_records::ReleaseView) -> Vec<RefTrack> {
    v.tracks
        .iter()
        .map(|t| RefTrack { side: None, disc: t.disc, position: t.position, title: t.title.clone(), length_ms: t.length_ms, recording: Some(t.recording.clone()).filter(|r| !r.is_empty()) })
        .collect()
}

/// Discogs' list of a release (its JSON): each track on its disc, a side's disc two sides a disc by the format's quantity, counted
/// along the disc (SCENARIOS-SD, `discogs::list_places`); no recordings.
pub fn list_of_discogs(v: &serde_json::Value) -> Vec<RefTrack> {
    super::discogs::list_places(v)
        .into_iter()
        .map(|(t, (disc, position), side)| RefTrack {
            side,
            disc,
            position,
            title: t["title"].as_str().unwrap_or_default().to_string(),
            length_ms: t["duration"].as_str().and_then(cratarr_base::app::renumber_base::duration).map(|s| i64::from(s) * 1000),
            recording: None,
        })
        .collect()
}

/// Bandcamp's list of an album page.
pub fn list_of_bandcamp(a: &cratarr_outside::bandcamp::Album) -> Vec<RefTrack> {
    a.tracks.iter().map(|t| RefTrack { side: None, disc: 1, position: t.n, title: t.title.clone(), length_ms: t.duration_secs.map(|s| (s * 1000.0).round() as i64), recording: None }).collect()
}

/// A source's list where one reference names it alone: a MusicBrainz release, a Discogs release. A release group or a master
/// has no one list.
async fn read_list(dc: &super::discogs::Discogs, r: &Ref, by: cratarr_outside::app::outside::By) -> Result<Option<Vec<RefTrack>>> {
    Ok(match (r.source.as_str(), r.kind.as_str()) {
        ("musicbrainz", "release") => Some(list_of_release(&super::track_fetch_records::release_by_id(&r.value, by).await?)),
        ("discogs", "release") => super::discogs::release_raw(dc, r.value.parse()?, by).await?.map(|v| list_of_discogs(&v)),
        _ => None,
    })
}

// ---- A record's counting list (C51a)

/// A source by the name the pages give it.
pub fn source_name(source: &str) -> &'static str {
    match source {
        "musicbrainz" => "MusicBrainz",
        "discogs" => "Discogs",
        "bandcamp" => "Bandcamp",
        _ => "Its source",
    }
}

/// The lists a record's Soulseek folders are judged by (R33, N17, as the owner amended it): the first in the design's order whose
/// every track has its length, folders judged by titles and lengths; and the first without them, read before it, judged by titles
/// and count only where the first finds no folder (`soulseek::untimed_folders`). One at least.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Judging {
    pub timed: Option<(String, Vec<RefTrack>)>,
    pub untimed: Option<(String, Vec<RefTrack>)>,
}

/// Whether every track of a list has its length: a list a folder can be judged by, by titles and lengths (R33).
pub fn timed(list: &[RefTrack]) -> bool {
    list.iter().all(|t| t.length_ms.is_some_and(|ms| ms > 0))
}

/// What a record with files where no list agrees says until an administrator picks its list (C51a): nothing counts, nothing is read.
pub const NO_LIST_CHOSEN: &str = "No list counts until one is chosen";

/// A record's lists, the one that counts first (C51a, Q31: what judges a Soulseek folder), each read once through `read` and kept
/// (`reference_tracks`), with its source (`Judging`):
/// - **Counted** (by hand, or worked out): that source's list, kept or read now; where it has no lengths, the others in the
///   design's order, for one with them (R33), the count left as it is.
/// - **Not had**: no files to hold a list against, so "none until chosen" is not its case: its references count in the
///   design's order (`identity::COUNTING_ORDER`: MusicBrainz's release, else its release group's; Discogs'; Bandcamp's album),
///   the first whose list answers, and that source counts from then on, lengths or none. One that answers nothing (no such
///   release) gives way to the next, and so does one without lengths, for judging (R33).
/// - **Had, no count**: its files and no list agree, so none counts until an administrator picks one (the owner, 2026-11-16):
///   nothing is read. One whose files are short of the list they name (W4: "partly there") is judged by that list, counted by
///   nothing.
///
/// `Ok(Err(why))`: no list to judge by, and why in few words. `Err`: a source could not be reached, or every reference the record
/// holds is a guess (`Unconfirmed`); asked again later.
pub async fn tracklist<R, F>(cat: &Arc<Catalogue>, record: i64, read: R) -> Result<std::result::Result<Judging, String>>
where
    R: Fn(Ref) -> F,
    F: std::future::Future<Output = Result<Option<Read>>>,
{
    let j = judge(cat, record, read, false).await?;
    if let Some(e) = j.stop {
        return Err(e);
    }
    // No list, and every reference it holds a guess (VR8): it waits a round for one to be confirmed, never Stuck.
    if j.answer.is_err() && j.unconfirmed {
        return Err(Unconfirmed.into());
    }
    match (j.answer, j.off) {
        // Switched off (R23, N16) where no other gave a list: out of reach until it is on again.
        (Err(_), Some(off)) => Err(off),
        (answer, _) => Ok(answer),
    }
}

/// A record with no list to judge by whose every reference is a guess (VR8): no list is read through one, so it waits a round for a
/// reference to be confirmed (by a hand, a link, an id or today's pairing), never Stuck.
#[derive(Debug)]
pub struct Unconfirmed;

impl std::fmt::Display for Unconfirmed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Waits for a reference to be confirmed")
    }
}

impl std::error::Error for Unconfirmed {}

/// What a source said of a record's list where it gave none (F1): switched off, held back after Bandcamp's bot check, not
/// answering (out of reach: its turn past its patience, its client's timeout, a failure), or no list of it (no such release, none
/// with tracks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Off,
    Held,
    Unanswered,
    None,
}

impl Outcome {
    /// What a reader's failure says: a source switched off, Bandcamp's bot check, else no answer.
    pub(crate) fn of(e: &anyhow::Error) -> Outcome {
        if e.is::<SwitchedOff>() {
            Outcome::Off
        } else if cratarr_outside::bandcamp::not_read(e) {
            Outcome::Held
        } else {
            Outcome::Unanswered
        }
    }

    /// As a record not had's page says it (`Said::said`).
    fn word(self) -> &'static str {
        match self {
            Outcome::Off => "off",
            Outcome::Held => "held",
            Outcome::Unanswered => "unanswered",
            Outcome::None => "none",
        }
    }
}

/// What `tracklist`'s reading came to (F1.11: one set of outcomes, two wordings: Soulseek's `why`, the page's `no_list`): its answer
/// where no source stopped it; what each source read said where it gave no list, in the order read, up to the first that did not
/// answer; that one's failure, and a source's switched off.
struct Judged {
    answer: std::result::Result<Judging, String>,
    said: Vec<(&'static str, Outcome)>,
    /// The failure that stopped it: a source out of reach, Bandcamp's bot check.
    stop: Option<anyhow::Error>,
    /// A source switched off, passed over.
    off: Option<anyhow::Error>,
    /// Every reference a list could be read through is a guess, at least one held (VR8).
    unconfirmed: bool,
}

/// `tracklist`'s reading and keeping, each source's outcome kept (`Judged`): `tracklist` words it for Soulseek, a page's read
/// (`read_soon_with`) for the page.
async fn judge<R, F>(cat: &Arc<Catalogue>, record: i64, read: R, page: bool) -> Result<Judged>
where
    R: Fn(Ref) -> F,
    F: std::future::Future<Output = Result<Option<Read>>>,
{
    let answered = |answer: std::result::Result<Judging, String>| Judged { answer, said: Vec::new(), stop: None, off: None, unconfirmed: false };
    let c = cat.clone();
    let Some((row, refs, kept, short)) = cratarr_core::run::spawn_blocking(move || -> Result<_> {
        let Some(row) = c.record(record)? else { return Ok(None) };
        let refs = c.references_of(&ids::record(row.id))?;
        let kept = c.lists_kept(row.id)?;
        // Had, short of the list its files name (W4: "partly there"; Health's "Ask for the full album").
        let short = row.had && c.requested(&[row.id])?.get(&row.id).is_some_and(|q| q.list.is_some_and(|l| q.present < l));
        Ok(Some((row, refs, kept, short)))
    })
    .await??
    else {
        return Ok(answered(Err("No such record".into())));
    };
    // A source's list kept already: the one its main reference names, or a release's read through it (VR7 (b): one row a
    // reference); a guess's list never stands for it (VR8).
    // A list 0.17 kept (keyed by none until the step keys it) stands for its source unless a hand named another reference since.
    let kept_of = |source: &str| -> Option<Vec<RefTrack>> {
        let main = main_ref(&refs, source);
        kept.iter()
            .filter(|l| l.reference.source == source && !l.guessed && !l.tracks.is_empty())
            .find(|l| match main {
                Some((m, row)) => (l.reference.kind == m.kind && l.reference.value == m.value) || (l.reference.kind.is_empty() && row.how != "hand"),
                None => true,
            })
            .map(|l| l.tracks.clone())
    };
    // Whether a reference is a guess's (a name search alone, never confirmed, VR8): a release read through it is a guess's too.
    let guessed = |r: &Ref| refs.iter().any(|(k, row)| k == r && row.how == "search" && !row.confirmed);
    let keep = |reference: Ref, list: Vec<RefTrack>, release: Option<Ref>, read: Option<(Ref, ReadMore)>| {
        let (c, id, had) = (cat.clone(), row.id, row.had);
        // The release a group's or a master's list was read from (R25, N6; VR8, H1): kept as `group`, no guess, where the group is
        // itself none; else a list read through a guess, a guess.
        let how = if guessed(&reference) { "search" } else { "group" };
        async move {
            cratarr_core::run::spawn_blocking(move || -> Result<()> {
                // Kept under the reference it was read for (VR7 (b)): the release read where the record holds it, else the one asked.
                let held = match &release {
                    Some(release) => c.set_reference(&ids::record(id), release, how)?,
                    None => false,
                };
                let under = release.filter(|_| held).unwrap_or(reference);
                let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                c.keep_list(id, &cratarr_domain::facts::Reference::new(&under.source, &under.kind, &under.value), &list, at)?;
                // Nothing is counted (VR10, decision 0105): the versions are the lists, none chosen but by a hand.
                // F15.1, F18.2: what the answer says besides its list, for a record not had: its master joins it, its artists credit it.
                if let Some((read, more)) = read.filter(|_| !had) {
                    let artists: Vec<(Ref, String, bool)> = more
                        .artists
                        .iter()
                        .map(|(r, name)| {
                            // A Discogs name decides where Discogs marks no namesake; a MusicBrainz name never (CI.4): its id alone.
                            if r.source != "discogs" {
                                return (r.clone(), name.trim().to_string(), false);
                            }
                            let clean = super::discogs::clean_name(name);
                            let marked = clean != name.trim();
                            (r.clone(), clean, !marked)
                        })
                        .collect();
                    let now = c.learn_from_read(id, &read, &more.also, &artists)?;
                    // RLB.1-.3 (T-DC3-27): the release's labels, by reference alone, its source the tie's.
                    c.tie_read_labels(now, &read.source, &more.labels)?;
                }
                Ok(())
            })
            .await?
        }
    };
    let sources: Vec<&'static str> = match row.counting.as_deref() {
        // Its own first; the others in the order where its own has no lengths (R33).
        Some(counting) => identity::COUNTING_ORDER.iter().copied().filter(|s| *s == counting).chain(identity::COUNTING_ORDER.iter().copied().filter(|s| *s != counting)).collect(),
        // Had, short of the list its files name: searched by that list (W4), nothing counted by it.
        None if row.had && short && kept_of("musicbrainz").is_some() => vec!["musicbrainz"],
        None if row.had => return Ok(answered(Err(NO_LIST_CHOSEN.into()))),
        None => identity::COUNTING_ORDER.to_vec(),
    };
    let mut judging = Judging::default();
    let mut said: Vec<(&'static str, Outcome)> = Vec::new();
    let mut stop = None;
    let mut off = None;
    // A source out of reach that Soulseek's judging passed over (KM13; OQ-VR-10 (b), decision 0105 rule 1: a busy source never stops
    // another): where no other gives a list, the judging waits for it.
    let mut busy: Option<anyhow::Error> = None;
    for (n, source) in sources.into_iter().enumerate() {
        // Its own list alone, the others only where it has no lengths (R33); where its own source is switched off, the next judges
        // and its count stays (Y12).
        // A page's read asks every source with a reference, each once a round, the order only who is asked first (VR1, decision
        // 0105 rule 1); Soulseek's judging its own first, the others where its own has no lengths (R33; DC2's to change).
        if !page && n > 0 && row.counting.is_some() && judging.untimed.is_none() && off.is_none() && busy.is_none() {
            break;
        }
        let list = match kept_of(source) {
            Some(list) => list,
            None => {
                let r: Ref = match main_ref(&refs, source) {
                    Some((r, _)) => r.clone(),
                    // RLB.2 (b): a record not had's page read reads a reference an earlier source's answer named since it began
                    // (MusicBrainz's link to the Discogs release), its labels read with its list.
                    None if page && !row.had => {
                        let (c, subject) = (cat.clone(), ids::record(row.id));
                        let learnt = cratarr_core::run::spawn_blocking(move || c.references_of(&subject)).await??;
                        match main_ref(&learnt, source) {
                            Some((r, _)) => r.clone(),
                            None => continue,
                        }
                    }
                    None => continue,
                };
                let r = &r;
                // A guess's list is never read for the record (VR8: no name search, nor a guess's list taken for one).
                if guessed(r) {
                    continue;
                }
                match read(r.clone()).await {
                    Ok(Some((list, release, more))) if !list.is_empty() => {
                        keep(r.clone(), list.clone(), release, Some((r.clone(), more))).await?;
                        list
                    }
                    Ok(_) => {
                        said.push((source, Outcome::None));
                        continue;
                    }
                    Err(e) => {
                        let outcome = Outcome::of(&e);
                        said.push((source, outcome));
                        // Switched off (R23, N16): passed over for the next list; where none answers, out of reach until it is on again.
                        if outcome == Outcome::Off {
                            off = Some(e);
                            continue;
                        }
                        // F13: a page's read passes over a source out of reach (unanswered, Bandcamp's bot check) for the next, as no source
                        // ranks above another; what it read after it counts nothing. Soulseek's judging likewise (KM13, OQ-VR-10 (b): R23
                        // goes): judged by the lists the others give, the busy one asked again later; where none gives one, it waits for
                        // the busy one. What a read would ask (`ToAsk`) stops either.
                        if e.is::<ToAsk>() {
                            stop = Some(e);
                            break;
                        }
                        if !page {
                            busy.get_or_insert(e);
                        }
                        continue;
                    }
                }
            }
        };
        if timed(&list) {
            if judging.timed.is_none() {
                judging.timed = Some((source.to_string(), list));
            }
            if !page {
                break;
            }
            continue;
        }
        // Without its tracks' lengths (R33, N17): no judge of a folder by itself, but the fallback where the next list with them
        // finds none; kept, and counting where nothing does, as the record page may show it.
        if judging.untimed.is_none() {
            judging.untimed = Some((source.to_string(), list));
        }
    }
    let judged = judging.timed.is_some() || judging.untimed.is_some();
    if !judged && stop.is_none() {
        stop = busy;
    }
    let answer = if judged {
        Ok(judging)
    } else {
        let none: Vec<String> = said.iter().filter(|(_, o)| *o == Outcome::None).map(|(s, _)| format!("{} has no list of it", source_name(s))).collect();
        Err(if none.is_empty() { "No list to judge by".to_string() } else { none.join("; ") })
    };
    let listed: Vec<&Ref> = refs.iter().map(|(r, _)| r).filter(|r| matches!(r.kind.as_str(), "release" | "release-group" | "master" | "album")).collect();
    let unconfirmed = !listed.is_empty() && listed.iter().all(|r| guessed(r));
    Ok(Judged { answer, said, stop, off, unconfirmed })
}

/// What a source's answer says besides its list (F14.5, F15, F18.2): other references of the album it names (`also`: a Discogs
/// release's master, a MusicBrainz release's Bandcamp page), and the release's artists by their id there, each with their name as
/// that source writes it. Test readers give none.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReadMore {
    pub also: Vec<Ref>,
    pub artists: Vec<(Ref, String)>,
    /// A Bandcamp album page's tags, as it lists them (GEN.60: kept by `read_reference_kept`).
    pub tags: Vec<String>,
    /// The credits the answer gives, and the reference they were read by (T-CRED-8: kept by `read_reference_kept` for any opener).
    pub credits: Option<(Ref, Vec<cratarr_store::catalogue::credits::CreditRow>)>,
    /// The release's labels, each by its id at that source (RLB.1-.3, T-DC3-27: tied to a record not had by its open's job).
    pub labels: Vec<cratarr_store::catalogue::labels::ReadLabel>,
}

/// A list read through a reference (`tracklist`'s reader): its tracks, the release they were read from where the reference was a
/// release group's (R25: kept as a reference), and what the answer says besides (`ReadMore`).
pub type Read = (Vec<RefTrack>, Option<Ref>, ReadMore);

/// What a MusicBrainz release's answer says besides its list (F14.5): its Bandcamp album page, where MusicBrainz links one; its
/// Discogs release, where MusicBrainz links one (RLB.2 (b): the release a record not had's labels are read from too); its artist
/// credit's artists by their ids (SCENARIOS-CI CI.4, as `discogs_more`'s: F18.2 credits a record not had by them).
pub fn musicbrainz_more(links: &[String], credit: &[(String, String)]) -> ReadMore {
    let page = links.iter().find_map(|u| cratarr_store::bandcamp_ids::album_page(u));
    let discogs = super::discogs::id_in(links, "release").map(|r| Ref::new("discogs", "release", &r.to_string()));
    let artists = credit.iter().map(|(id, name)| (Ref::new("musicbrainz", "artist", id), name.clone())).collect();
    ReadMore { also: page.map(|p| Ref::new("bandcamp", "album", &p)).into_iter().chain(discogs).collect(), artists, ..ReadMore::default() }
}

/// A MusicBrainz release's labels as a read ties them (RLB.1): each by its MusicBrainz id, with its catalogue number there.
fn musicbrainz_labels(labels: &[super::discogs::MbLabel]) -> Vec<cratarr_store::catalogue::labels::ReadLabel> {
    labels
        .iter()
        .map(|l| cratarr_store::catalogue::labels::ReadLabel { reference: Ref::new("musicbrainz", "label", &l.mbid), name: l.name.clone(), catno: l.catno.clone(), namesake: false })
        .collect()
}

/// A Discogs release's labels as a read ties them (RLB.2, RLB.3): each by its Discogs id, its namesake mark said (it joins no label by
/// its name); one with no id none.
fn discogs_labels(v: &serde_json::Value) -> Vec<cratarr_store::catalogue::labels::ReadLabel> {
    super::discogs::labels_of(v)
        .into_iter()
        .filter_map(|l| Some(cratarr_store::catalogue::labels::ReadLabel { reference: Ref::new("discogs", "label", &l.id?.to_string()), name: l.name, catno: l.catno, namesake: l.namesake }))
        .collect()
}

/// What a Discogs release's answer says besides its list (F15, F18.2): its master, where it was read as a release (`as_release`),
/// and its artists by their Discogs ids, Discogs' "Various" none.
pub fn discogs_more(v: &serde_json::Value, as_release: bool) -> ReadMore {
    let master = v["master_id"].as_u64().filter(|m| *m > 0 && as_release).map(|m| Ref::new("discogs", "master", &m.to_string()));
    let artists = v["artists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| Some((a["id"].as_u64().filter(|id| *id > 0)?, a["name"].as_str()?.trim().to_string())))
        .filter(|(_, name)| !name.is_empty() && !name.eq_ignore_ascii_case("various"))
        .map(|(id, name)| (Ref::new("discogs", "artist", &id.to_string()), name))
        .collect();
    ReadMore { also: master.into_iter().collect(), artists, ..ReadMore::default() }
}

/// `discogs_more`, with the release's credits (CRED.6 (b), T-CRED-8) and labels (RLB.2): the answer the tracklist is read from, its
/// credits kept too, its labels tied to a record not had.
fn discogs_credited(v: &serde_json::Value, release: &str, as_release: bool) -> ReadMore {
    ReadMore { credits: Some((Ref::new("discogs", "release", release), super::discogs::release_credit_rows(v))), labels: discogs_labels(v), ..discogs_more(v, as_release) }
}

/// How long a record's list its page asked for and could not have is left before a page asks for it again (C54), unless a source
/// it said was switched off is on again, or Bandcamp's hold it said was lifted (F1.6): read at once then.
const PAGE_READ_AGAIN_SECS: i64 = 15 * 60;

/// What a source said of a record not had's list where it gave none, as its page tells it (F1, `AlbumMore::no_list`): `off`
/// (switched off), `held` (Bandcamp held back after its bot check, `until` when), `unanswered` (out of reach), `none`
/// (no list of it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "NoList"))]
pub struct Said {
    pub source: &'static str,
    /// `Outcome::word`'s, and an artist's list no read has read yet (`discover::UNREAD`).
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "\"off\" | \"held\" | \"unanswered\" | \"none\" | \"unread\""))]
    pub said: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub until: Option<i64>,
}

/// Where an artist's lists stand as their page asks (F8: what is read and what could not be, so a section never goes silent):
/// whether one is being read (`looking`) and from which source now (`reading`); where none is, each source switched off and each
/// whose last read failed (`no_list`, in F1's words), in the order they are read; none where every source answered.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct ListRead {
    pub looking: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional, type = "string"))]
    pub reading: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub no_list: Option<Vec<Said>>,
}

/// What a record not had's page has of its list where none is kept (F1): being read (`looking`), from which source now (F6:
/// `reading`), or why there is none.
#[derive(Debug, Clone, PartialEq)]
pub enum PageList {
    Looking(Option<&'static str>),
    Said(Vec<Said>),
}

impl Said {
    /// What `source` said at `now` (`Outcome`), as the pages word it: Bandcamp's hold until when. A record not had's page (F1) and an
    /// artist's sections (F8) alike.
    pub(crate) fn of(outside: &cratarr_outside::app::outside::Outside, source: &'static str, outcome: Outcome, now: i64) -> Said {
        Said { source, said: outcome.word(), until: if outcome == Outcome::Held { cratarr_outside::bandcamp::held_until(outside, now) } else { None } }
    }
}

/// Where a page's read of a record's list stands (C54): being read, asking which source now (F6; before its first question, the
/// first it will ask), or ended (when) without one, with what its sources said.
enum PageReadState {
    Reading(Option<&'static str>),
    Ended(i64, Vec<(&'static str, Outcome)>),
}

/// The records whose list a page asked for (C54), by the catalogue and the record, each with its catalogue: while the entry holds
/// it, its address is no other catalogue's; one gone is let go of as a read begins.
type PageReads = std::sync::Mutex<HashMap<(usize, i64), (std::sync::Weak<Catalogue>, PageReadState)>>;

fn page_reads() -> std::sync::MutexGuard<'static, HashMap<(usize, i64), (std::sync::Weak<Catalogue>, PageReadState)>> {
    static READS: std::sync::OnceLock<PageReads> = std::sync::OnceLock::new();
    READS.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner())
}

/// Ends a page's read, whatever becomes of its task: what its sources said and when, where it came to no list; else (a list kept, an
/// error, a panic, a task dropped) let go of, so the next open shows the rows or reads again.
struct PageRead((usize, i64), Option<(i64, Vec<(&'static str, Outcome)>)>);

impl Drop for PageRead {
    fn drop(&mut self) {
        let mut reads = page_reads();
        match self.1.take() {
            Some((at, said)) => {
                if let Some(entry) = reads.get_mut(&self.0) {
                    entry.1 = PageReadState::Ended(at, said);
                }
            }
            None => {
                reads.remove(&self.0);
            }
        }
    }
}

/// A source switched off (R23, X3, Y12): asked nothing.
fn switched_off(source: &str) -> Option<SwitchedOff> {
    use cratarr_store::{app::switches::BANDCAMP, app::switches::DISCOGS, app::switches::is_on, app::switches::MUSICBRAINZ};
    match source {
        "musicbrainz" if !is_on(MUSICBRAINZ) => Some(SwitchedOff("MusicBrainz")),
        "discogs" if !is_on(DISCOGS) => Some(SwitchedOff("Discogs")),
        "bandcamp" if !is_on(BANDCAMP) => Some(SwitchedOff("Bandcamp")),
        _ => None,
    }
}

/// Why a page's read asks a source nothing at `now` (F1.1, F1.5): switched off, or Bandcamp held back after its bot check.
fn refused(outside: &cratarr_outside::app::outside::Outside, source: &str, now: i64) -> Option<anyhow::Error> {
    if let Some(off) = switched_off(source) {
        return Some(off.into());
    }
    (source == "bandcamp" && cratarr_outside::bandcamp::held_until(outside, now).is_some()).then(|| cratarr_outside::bandcamp::NotRead.into())
}

/// Whether what a page's read said still stands at `now` (F1.6): each source it said was switched off still is, and Bandcamp still
/// held back where it said so.
pub(crate) fn still_said(outside: &cratarr_outside::app::outside::Outside, said: &[(&'static str, Outcome)], now: i64) -> bool {
    said.iter().all(|(source, o)| match o {
        Outcome::Off => switched_off(source).is_some(),
        Outcome::Held => cratarr_outside::bandcamp::held_until(outside, now).is_some(),
        Outcome::Unanswered | Outcome::None => true,
    })
}

/// What the page says of its sources at `now` (`Said`), in the design's order (`identity::COUNTING_ORDER`): Bandcamp's hold until when.
fn page_words(outside: &cratarr_outside::app::outside::Outside, said: &[(&'static str, Outcome)], now: i64) -> Vec<Said> {
    let at = |s: &str| identity::COUNTING_ORDER.iter().position(|o| *o == s).unwrap_or(usize::MAX);
    let mut words: Vec<Said> =
        said.iter().map(|&(source, o)| Said::of(outside, source, o, now)).collect();
    words.sort_by_key(|w| at(w.source));
    words
}

/// What a page's read of `key` has to say at `now`: being read, or what its sources said within `PAGE_READ_AGAIN_SECS`, where that
/// still stands.
fn page_read_known(key: (usize, i64), cat: &Arc<Catalogue>, outside: &Arc<cratarr_outside::app::outside::Outside>, now: i64) -> Option<PageList> {
    match page_reads().get(&key).filter(|(c, _)| c.upgrade().is_some_and(|c| Arc::ptr_eq(&c, cat)))? {
        (_, PageReadState::Reading(source)) => Some(PageList::Looking(*source)),
        (_, PageReadState::Ended(at, said)) => ((0..PAGE_READ_AGAIN_SECS).contains(&(now - at)) && still_said(outside, said, now)).then(|| PageList::Said(page_words(outside, said, now))),
    }
}

/// A page's read of `key` begun where none is being read, `first` the source it asks first, the catalogues gone let go of first.
/// Whether it begins.
fn page_read_begins(key: (usize, i64), cat: &Arc<Catalogue>, first: Option<&'static str>) -> bool {
    let mut reads = page_reads();
    reads.retain(|_, (c, _)| c.strong_count() > 0);
    if matches!(reads.get(&key), Some((c, PageReadState::Reading(_))) if c.upgrade().is_some_and(|c| Arc::ptr_eq(&c, cat))) {
        return false;
    }
    reads.insert(key, (Arc::downgrade(cat), PageReadState::Reading(first)));
    true
}

/// A page's read of `key` asking `source` now (F6: the page's loader names it).
fn page_read_asks(key: (usize, i64), source: &str) {
    let source = identity::COUNTING_ORDER.iter().copied().find(|s| *s == source);
    if let Some((_, PageReadState::Reading(asking))) = page_reads().get_mut(&key) {
        *asking = source;
    }
}

/// What an ended read of `key` said let go of: its sources say so unasked now.
fn page_read_unasked(key: (usize, i64)) {
    let mut reads = page_reads();
    if matches!(reads.get(&key), Some((_, PageReadState::Ended(..)))) {
        reads.remove(&key);
    }
}

/// A source a page's read would ask (`said_unasked`'s reader).
#[derive(Debug)]
struct ToAsk;

impl std::fmt::Display for ToAsk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("to be asked")
    }
}

impl std::error::Error for ToAsk {}

/// What a record's sources say at `now` without one being asked (F1.1, F1.5): where every source a read would ask is switched off or
/// held back, what each says (`Err`), in `tracklist`'s way; else the source a read asks first (F6; none where a list was kept
/// meanwhile).
async fn said_unasked(cat: &Arc<Catalogue>, outside: &Arc<cratarr_outside::app::outside::Outside>, record: i64, now: i64) -> Result<std::result::Result<Option<&'static str>, Vec<(&'static str, Outcome)>>> {
    let j = judge(cat, record, |r: Ref| std::future::ready(Err::<Option<Read>, _>(refused(outside, &r.source, now).unwrap_or_else(|| anyhow::Error::from(ToAsk)))), true).await?;
    if j.answer.is_ok() {
        return Ok(Ok(None));
    }
    if j.stop.is_some_and(|e| e.is::<ToAsk>()) {
        return Ok(Ok(j.said.last().map(|(source, _)| *source)));
    }
    Ok(Err(j.said))
}

/// What a record not had's page says at once on a GET (F1.1 with RV12): where every source it would read is switched off or Bandcamp
/// held back, why, nothing asked; else none (its open's job reads it). Asks nothing, keeps nothing.
pub async fn page_said_at_once(cat: &Arc<Catalogue>, outside: &Arc<cratarr_outside::app::outside::Outside>, record: i64, now: i64) -> Option<PageList> {
    match said_unasked(cat, outside, record, now).await {
        Ok(Err(said)) => Some(PageList::Said(page_words(outside, &said, now))),
        _ => None,
    }
}

/// A record not had's list asked for by its page at `now` where none is kept (C54, F1), its sources read through `read`
/// (`read_reference` for the server's page): in the background, as `tracklist` reads and keeps (`judge`), so the page lists its rows
/// when asked again; a page's, so read while background reading is paused (Y7). One read a record at a time, a job no page waits on
/// and none cuts: each question bounded by its source's turn and client. Where every source it would read is switched off or Bandcamp
/// held back, said at once, nothing read; a read that
/// came to no list is said, and read again after `PAGE_READ_AGAIN_SECS`, or at once where a source it said was off is on again or
/// Bandcamp's hold was lifted. `Looking` while it is read (the page's `looking`), with the source it asks now (`reading`, F6), else
/// why it has no list (`no_list`). A source out of reach (unanswered, Bandcamp held back) is passed over for the next (F13): a list
/// read after it shows and counts nothing while it is so, and that source is asked again later (`read_again_with`).
pub async fn read_soon_with<R, F>(cat: &Arc<Catalogue>, outside: &Arc<cratarr_outside::app::outside::Outside>, record: i64, now: i64, read: R) -> PageList
where
    R: Fn(Ref) -> F + Send + Sync + 'static,
    F: std::future::Future<Output = Result<Option<Read>>> + Send + 'static,
{
    let key = (Arc::as_ptr(cat) as usize, record);
    if let Some(known) = page_read_known(key, cat, outside, now) {
        return known;
    }
    let first = match said_unasked(cat, outside, record, now).await {
        Ok(Err(said)) => {
            page_read_unasked(key);
            return PageList::Said(page_words(outside, &said, now));
        }
        Ok(Ok(first)) => first,
        Err(e) => {
            tracing::debug!(target: "library", record, "a page's list: {e:#}");
            None
        }
    };
    if !page_read_begins(key, cat, first) {
        return page_read_known(key, cat, outside, now).unwrap_or(PageList::Looking(first));
    }
    let (cat, read) = (cat.clone(), Arc::new(read));
    let started = std::time::Instant::now();
    // Each source asked as the page may: nothing of one switched off or held back. A job's read is never cut by how long a page
    // would wait (DC1a part 2's read, found by lane D, 2026-11-22: lookups are jobs): each question is bounded by its source's own
    // turn (its patience, `musicbrainz::PATIENCE`) and its client's timeout, and the job lives on the runner meanwhile.
    let asks_of = outside.clone();
    let asking = move |r: Ref| {
        let (read, outside) = (read.clone(), asks_of.clone());
        async move {
            if let Some(e) = refused(&outside, &r.source, now) {
                return Err(e);
            }
            page_read_asks(key, &r.source);
            (*read)(r).await
        }
    };
    let work = async move {
        let mut ends = PageRead(key, None);
        match judge(&cat, record, asking, true).await {
            Ok(j) => {
                let at = now + i64::try_from(started.elapsed().as_secs()).unwrap_or(0);
                if let Err(why) = &j.answer {
                    tracing::debug!(target: "library", record, "a page's list not read: {why}");
                    ends.1 = Some((at, j.said));
                } else if j.said.iter().any(|(_, o)| matches!(o, Outcome::Unanswered | Outcome::Held)) {
                    // F13.3: a list shows, read while an earlier source did not answer: that one asked again later.
                    ends.1 = Some((at, j.said.into_iter().filter(|(_, o)| matches!(o, Outcome::Unanswered | Outcome::Held)).collect()));
                }
            }
            Err(e) => tracing::debug!(target: "library", record, "a page's list not read: {e:#}"),
        }
        Ok::<(), anyhow::Error>(())
    };
    // RV12 (the owner's "built once"): the record's read is a job on the runner, one a record (keyed by it), begun at its open,
    // never by a GET.
    match cratarr_runner::runner().begin_keyed(READ_KIND, &ids::record(record), None) {
        Ok(handle) => {
            if let Err(e) = cratarr_runner::jobs::run(Arc::new(handle), move |_| work) {
                tracing::debug!(target: "library", record, "the record's read not begun: {e}");
            }
        }
        // One of this record's reads runs already (a second asker follows it): this one's state ends at once.
        Err(_) => drop(PageRead(key, None)),
    }
    PageList::Looking(first)
}

/// The record's read's kind on the runner (RV12; Activity names it).
pub const READ_KIND: &str = "record:read";

/// A subject's own reads' kind on the runner (SCENARIOS-RN2 RN2.2): one job a record, begun by its event.
pub const READS_KIND: &str = "record:reads";

use cratarr_outside::app::references_turn::SwitchedOff;
use cratarr_domain::event_reads::Event;

/// What a record's own reads say while the others read (SCENARIOS-S4 S4.4: `AT_ONCE` at a time).
pub const WAITS_FOR_READS: &str = "the other records' reads";

/// How long each of a subject's reads stands: the works pass's and the originals pass's own (`domain::event_reads::Fresh`).
const FRESH: cratarr_domain::event_reads::Fresh =
    cratarr_domain::event_reads::Fresh { facts: super::works::FACTS_SECS, facts_none: super::works::FACTS_NONE_SECS, group_none: super::originals::GROUP_NONE_SECS };

/// A record's own reads begun by `event` (SCENARIOS-RN2 RN2.2: events first, rounds as backfill): an arrival, an open (LK's open
/// route, never a GET), a reference newly kept. One job a record, keyed by it (a second event while it runs follows it), reading what
/// is due of it now as the pure core decides (`domain::event_reads::due`): each release's facts and works, its group's year and types,
/// then Discogs' facts by a confirmed link; every question on its service's turn, so a burst of events is jobs queued at its pace. Its
/// task, begun or followed; none where nothing is due.
pub async fn event_reads(served: Arc<cratarr_served::serve::Serve>, record: i64, event: Event) -> Option<cratarr_runner::Task> {
    let key = ids::record(record);
    if let Some(running) = cratarr_runner::runner().follow(READS_KIND, &key, "").filter(|t| t.finished.is_none()) {
        return Some(running);
    }
    let (reads, years) = match due_of(&served, record, event).await {
        Ok(due) => due,
        Err(e) => {
            tracing::info!(target: "library", record, "a record's own reads: {e:#}");
            return None;
        }
    };
    if reads.is_empty() {
        return None;
    }
    let handle = match cratarr_runner::runner().begin_keyed(READS_KIND, &key, None) {
        Ok(h) => h,
        Err(Ok(running)) => return Some(running),
        Err(Err(_)) => return None,
    };
    cratarr_runner::jobs::run(Arc::new(handle), move |job| read_due_of(served, record, reads, years, job)).ok()
}

/// What `event` would read of the record now, as the pure core answers on what the stores keep: asked without a job (a GET may
/// show it; nothing is read).
pub async fn reads_due(served: &Arc<cratarr_served::serve::Serve>, record: i64, event: Event) -> Result<Vec<cratarr_domain::event_reads::Read>> {
    Ok(due_of(served, record, event).await?.0)
}

/// A record's pending reads (SCENARIOS-RN2 RN2.3), as its entity carries them: its own reads' job's state where one runs, else what
/// MusicBrainz' round would read of it, by the round's next time, only where the store says the round's own set holds it (asked for
/// this one record). Reads only: the runner's jobs and schedules, the turns' holds, the stores; nothing begun, nothing asked.
pub async fn pending_reads(served: &Arc<cratarr_served::serve::Serve>, record: i64) -> Result<Vec<cratarr_domain::waits::PendingRead>> {
    pending_reads_on(cratarr_runner::runner(), served, record).await
}

/// `pending_reads`, on `runner`: its own reads' job there, else MusicBrainz' round there (`originals::KIND`), on MusicBrainz' turn.
pub async fn pending_reads_on(runner: &cratarr_runner::Runner, served: &Arc<cratarr_served::serve::Serve>, record: i64) -> Result<Vec<cratarr_domain::waits::PendingRead>> {
    use cratarr_domain::waits::{OwnJob, Round, pending, round_reads};
    let now = now_secs();
    // Its own reads' job as the runner holds it: where it waits on a service's turn held, which service and until when.
    let own = runner.running(READS_KIND, &ids::record(record)).map(|row| OwnJob { paused: row.waits.and_then(|w| Some((w.source?, w.until?))) });
    let outside = served.outside();
    let turn = outside.turn(cratarr_outside::app::outside::Source::MusicBrainz);
    let round = Round { schedule: runner.schedule_now(super::originals::KIND), source: cratarr_store::app::reach::label(turn.source()).to_string(), held_until: turn.paused_until() };
    let reads = match own {
        Some(_) => Vec::new(),
        None => {
            let s = served.clone();
            let (subject, sets) = cratarr_core::run::spawn_blocking(move || -> Result<_> {
                let subject = subject_of(&s, record, now)?;
                let sets = sets_of(&s, &subject)?;
                Ok((subject, sets))
            })
            .await??;
            round_reads(&subject, &sets, now, &FRESH)
        }
    };
    Ok(pending(own.as_ref(), &reads, &round, now))
}

/// For each of `subject`'s releases, whether MusicBrainz' rounds' own sets hold it, as the stores say for that one release (M5): the
/// works round's (`works::releases_due`'s `all`: the library's releases, a had record's held ones), the types round's (`originals::
/// due_now`'s: the library's). Blocking.
fn sets_of(served: &cratarr_served::serve::Serve, subject: &cratarr_domain::event_reads::Subject) -> Result<Vec<cratarr_domain::waits::Sets>> {
    let mut sets = Vec::with_capacity(subject.releases.len());
    for r in &subject.releases {
        let (library, _) = served.library.release_held(&r.id)?;
        sets.push(cratarr_domain::waits::Sets { works: library || served.catalogue().release_held_by_had(&r.id)?, types: library });
    }
    Ok(sets)
}

/// `reads_due`, with the releases whose first year is wanted.
async fn due_of(served: &Arc<cratarr_served::serve::Serve>, record: i64, event: Event) -> Result<(Vec<cratarr_domain::event_reads::Read>, Vec<String>)> {
    let (s, now) = (served.clone(), now_secs());
    let subject = cratarr_core::run::spawn_blocking(move || subject_of(&s, record, now)).await??;
    let years = subject.releases.iter().filter(|r| r.year_wanted).map(|r| r.id.clone()).collect();
    Ok((cratarr_domain::event_reads::due(event, &subject, now, &FRESH), years))
}

/// Where a refusal of a record's read is kept (SCENARIOS-S2.3): by the record and the read.
pub fn refusal_key(record: i64, read: &cratarr_domain::event_reads::Read) -> String {
    use cratarr_domain::event_reads::Read;
    match read {
        Read::Facts(r) => format!("reads:{}:facts:{r}", ids::record(record)),
        Read::Group(r) => format!("reads:{}:group:{r}", ids::record(record)),
        Read::Discogs => format!("reads:{}:discogs", ids::record(record)),
    }
}

/// The record as its reads see it at `now`: each MusicBrainz release it holds (its files' release, a reference that counts) with
/// when each read of it was asked, whether its Discogs facts are due by their marker, which sources are on. Blocking.
fn subject_of(served: &cratarr_served::serve::Serve, record: i64, now: i64) -> Result<cratarr_domain::event_reads::Subject> {
    use cratarr_domain::event_reads::{Asked, Read, Refused, Release, Subject};
    use cratarr_store::{app::switches::DISCOGS, app::switches::is_on, app::switches::MUSICBRAINZ};
    let album = ids::record(record);
    let (cat, ud) = (served.catalogue(), &served.userdata);
    let mut ids: Vec<String> = served.library.album_names(&album)?.and_then(|(release, _, _)| release).filter(|r| cratarr_store::userdata::is_mbid(r)).into_iter().collect();
    for (r, row) in cat.references_of(&album)? {
        if r.source == "musicbrainz" && r.kind == "release" && (row.how != "search" || row.confirmed) && !ids.contains(&r.value) {
            ids.push(r.value.clone());
        }
    }
    let asked = |a: Option<(i64, bool)>| a.map(|(at, found)| Asked { at, found });
    let mut releases = Vec::new();
    // Each release asked of the stores for itself (RN2.3: a record's view reads this too), as the rounds' lists hold it.
    for id in ids {
        releases.push(Release {
            facts: asked(ud.mb_release_asked(&id)?),
            again: ud.mb_release_again(&id)?,
            types: asked(ud.release_type_asked(&format!("mb:{id}"))?),
            year_wanted: served.library.release_held(&id)?.1,
            year: asked(ud.original_year_asked(&id)?),
            id,
        });
    }
    let discogs_due = super::discogs_facts::due(ud.discogs_facts(&super::discogs_facts::album_subject(&album))?.as_ref(), now);
    // Each read its sources refused lately, kept with its time and count (SCENARIOS-S2.3): it waits its backoff.
    let mut refused = Vec::new();
    let reads = releases.iter().flat_map(|r| [Read::Facts(r.id.clone()), Read::Group(r.id.clone())]).chain([Read::Discogs]);
    for read in reads {
        if let Some((at, times)) = ud.refusal(&refusal_key(record, &read))? {
            refused.push((read, Refused { at, times }));
        }
    }
    Ok(Subject { releases, discogs_due, musicbrainz: is_on(MUSICBRAINZ), discogs: is_on(DISCOGS), paused: cratarr_store::app::switches::background_paused(), refused })
}

/// The reads `reads` of the record, in their order, on `job`: each on its service's turn, one out of reach said in the log and the
/// next read all the same (the round reads it later); the record's row told to read again (LV1).
async fn read_due_of(served: Arc<cratarr_served::serve::Serve>, record: i64, reads: Vec<cratarr_domain::event_reads::Read>, years: Vec<String>, job: Arc<cratarr_runner::Running>) -> Result<serde_json::Value> {
    // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
    let by = cratarr_outside::app::outside::By::job(&served.outside(), job.job());
    use cratarr_domain::event_reads::Read;
    // S4.4: `AT_ONCE` records read at once, the others waiting in the order they came (the semaphore is fair), holding nothing yet.
    static READING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(cratarr_domain::event_reads::AT_ONCE);
    let _reading = match READING.try_acquire() {
        Ok(p) => p,
        Err(_) => {
            job.wait_for(WAITS_FOR_READS, None);
            let p = READING.acquire().await?;
            job.go();
            p
        }
    };
    let total = reads.len() as u64;
    let mut failed: Vec<String> = Vec::new();
    for (n, read) in reads.into_iter().enumerate() {
        // On its service's turn: while the turn holds, the job says "Paused for MusicBrainz until …" (RN2.3, RN2.4), not failing.
        let turn = by.outside().turn(if read == Read::Discogs { cratarr_outside::app::outside::Source::Discogs } else { cratarr_outside::app::outside::Source::MusicBrainz });
        super::discogs::on_turn(&job, turn);
        let (step, done) = match &read {
            Read::Facts(r) => ("Reading the release's works", super::works::read_release(&served, r, by.clone()).await),
            Read::Group(r) => ("Reading the release's types", super::originals::read_group(&served, r, years.contains(r), by.clone()).await),
            Read::Discogs => ("Reading Discogs", super::discogs_facts::read_record(served.clone(), record, by.clone()).await),
        };
        job.step(step, n as u64 + 1, Some(total));
        // A refusal kept, so the read waits its backoff before it is due again (SCENARIOS-S2.3); an answer clears it. Said once a
        // refusal: no event or round begins it again within its backoff (S2.6).
        let key = refusal_key(record, &read);
        let refusal = done.as_ref().err().is_some_and(|e| refused_by_source(&read, e));
        let ud = served.userdata.clone();
        let at = now_secs();
        cratarr_core::run::spawn_blocking(move || if refusal { ud.refused(&key, at) } else { ud.answered(&key) }).await??;
        if let Err(e) = done {
            tracing::info!(target: "library", record, "a record's own reads: {step}: {e:#}");
            failed.push(format!("{step}: {e:#}"));
        }
    }
    let cat = served.catalogue().clone();
    cratarr_core::run::spawn_blocking(move || cat.owe_records(&[record])).await??;
    // What did not answer, beside the job (its lines in the log): the round reads it later.
    Ok(serde_json::json!({ "read": total as usize - failed.len(), "failed": failed }))
}

/// How often the schedule reads a record due its read (RV12 (d)): one record a tick, never in bulk (LK.S1, 2026-11-21:
/// a minute, about 5.5 days to catch up 0.17's 7,871 records not had, then about 260 a day).
pub const DUE_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// What the due read says of a Bandcamp page it skips: no job reads Bandcamp on its own (decision 0109, clause 1).
#[derive(Debug)]
struct NotOnItsOwn;

impl std::fmt::Display for NotOnItsOwn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Bandcamp is read only on someone's behalf")
    }
}

impl std::error::Error for NotOnItsOwn {}

/// How long a record's kept lists stand before the schedule reads it again (RT01b's thirty days).
const DUE_AFTER_SECS: i64 = 30 * 86_400;

/// The record due its read at `now` (RV12 (d), `Catalogue::due_for_read`: made in 0.17 and never read, or its lists stale; never
/// one whose only reference is Bandcamp's): the schedule's question, asked without a job. None: nothing is due.
pub async fn due_record(cat: &Arc<Catalogue>, now: i64) -> Result<Option<i64>> {
    let c = cat.clone();
    cratarr_core::run::spawn_blocking(move || c.due_for_read(now - DUE_AFTER_SECS)).await?
}

/// One tick of the records' due read as the schedule runs it (`start_due_reads`, on the runner's `every`): the record due, its job
/// begun (Cratarr's, no account's, keyed by the record as an open's is: one read of a record at a time, whoever asked; an open's
/// running is followed, not doubled), read (`read_due`). The record read, if one was due.
pub async fn due_read_tick<R, F>(cat: &Arc<Catalogue>, outside: &Arc<cratarr_outside::app::outside::Outside>, now: i64, read: R) -> Result<Option<i64>>
where
    R: Fn(Ref) -> F + Send + Sync + 'static,
    F: std::future::Future<Output = Result<Option<Read>>> + Send + 'static,
{
    let Some(record) = due_record(cat, now).await? else { return Ok(None) };
    let Ok(handle) = cratarr_runner::runner().begin_keyed(READ_KIND, &ids::record(record), None) else {
        return Ok(None);
    };
    let done = read_due(cat, outside, record, now, read).await;
    handle.finish(done.as_ref().map(|_| ()).map_err(|e| anyhow::anyhow!("{e:#}")));
    done.map(|_| Some(record))
}

/// A due record's read, the schedule's job (RV12 (d)): read as its open reads it (every source with a reference, each list kept,
/// what the answer says besides learnt: artists credited, the master or group merged, labels tied), on each source's turn, Bandcamp
/// never; its time kept, so it waits its turn again.
pub async fn read_due<R, F>(cat: &Arc<Catalogue>, outside: &Arc<cratarr_outside::app::outside::Outside>, record: i64, now: i64, read: R) -> Result<()>
where
    R: Fn(Ref) -> F + Send + Sync + 'static,
    F: std::future::Future<Output = Result<Option<Read>>> + Send + 'static,
{
    let read = Arc::new(read);
    // Each source asked as the page may: nothing of one switched off or held back; and Bandcamp never, by a job (decision 0109:
    // only on someone's behalf), passed over as a source out of reach is.
    let asks_of = outside.clone();
    let asking = move |r: Ref| {
        let (read, outside) = (read.clone(), asks_of.clone());
        async move {
            if r.source == "bandcamp" {
                return Err(anyhow::Error::from(NotOnItsOwn));
            }
            if let Some(e) = refused(&outside, &r.source, now) {
                return Err(e);
            }
            (*read)(r).await
        }
    };
    let judged = judge(cat, record, asking, true).await;
    if let Err(e) = &judged {
        tracing::debug!(target: "library", record, "a due read: {e:#}");
    }
    let c = cat.clone();
    cratarr_core::run::spawn_blocking(move || c.read_at(record, now)).await??;
    judged.map(|_| ())
}

/// A record's read as a task to follow by its key (RV12): its kind and the record.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct ReadTask {
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "string"))]
    pub kind: &'static str,
    pub key: String,
}

/// The task an open's or a schedule's read of `record` runs as, to follow by its key (RV12): its kind and the record.
pub fn read_task(record: i64) -> ReadTask {
    ReadTask { kind: READ_KIND, key: ids::record(record) }
}

/// The records' due read on the runner (RV12 (d), LK.S1): every `DUE_EVERY` the record due (`due_record`, no job), and only then
/// its job (`read_due`, its sources read through the References door, CU15), keyed by the record. "Pause background reading" holds it, as it
/// holds the works pass (Y7): a paused minute asks nothing. Started once, at the server's start; a second start is refused.
pub fn start_due_reads(served: &std::sync::Arc<cratarr_served::serve::Serve>) -> std::result::Result<(), String> {
    // Its server held, not looked up (G2.2); `Weak`: the runner is the process's until G2.1, and a server gone (a stop, a test's end)
    // is due nothing.
    let (d, w) = (std::sync::Arc::downgrade(served), std::sync::Arc::downgrade(served));
    let outside = served.outside();
    cratarr_runner::runner().every_with(
        READ_KIND,
        cratarr_runner::When::every(DUE_EVERY).spread().paused(cratarr_store::app::switches::background_paused),
        move || {
            let d = d.clone();
            async move {
                let cat = d.upgrade()?.catalogue().clone();
                match due_record(&cat, now_secs()).await {
                    Ok(record) => record.map(|record| (ids::record(record), record)),
                    Err(e) => {
                        tracing::warn!(target: "library", "the records' due read: {e:#}");
                        None
                    }
                }
            }
        },
        move |record, running: std::sync::Arc<cratarr_runner::Running>| {
            let w = w.clone();
            // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
            let by = cratarr_outside::app::outside::By::job(&outside, running.job());
            async move {
                let served = w.upgrade().ok_or_else(|| anyhow::anyhow!("The server is stopping."))?;
                let cat = served.catalogue().clone();
                read_due(&cat, &served.outside(), record, now_secs(), due_reader(served, by)).await
            }
        },
    )
}

/// The records' due read's reader (`start_due_reads`): every list through the door made for `served` (G2.3: its Discogs key, its
/// AcoustID key that server's), never anonymously.
pub fn due_reader(
    served: Arc<cratarr_served::serve::Serve>,
    by: cratarr_outside::app::outside::By,
) -> impl Fn(Ref) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<Read>>> + Send>> + Send + Sync + 'static {
    move |r: Ref| Box::pin(super::references_door::read(Some(&served), r, by.clone()))
}

/// What a record's page shows of its read at `now`, a GET's (RV12): being read (`Looking`, with the source asked now), or what its
/// sources said within `PAGE_READ_AGAIN_SECS`; none where no read began (the page says its read is under way, as the loader does,
/// until its open's job begins). Asks nothing, keeps nothing.
pub fn page_read_now(cat: &Arc<Catalogue>, outside: &Arc<cratarr_outside::app::outside::Outside>, record: i64, now: i64) -> Option<PageList> {
    page_read_known((Arc::as_ptr(cat) as usize, record), cat, outside, now)
}

/// A record's read at its open (RV12, `POST /api/records/open`): its sources read as a page's read reads them (`read_soon_with`:
/// every source with a reference, each list kept, what the answer says besides learnt: its artists made and credited, its master
/// or group merged, its labels tied), as a job on the runner; or, where its lists show while a source passed over is due again
/// (F13.3), that source asked again (`read_again_with`). Never begun by a GET.
pub async fn read_at_open<R, F>(cat: &Arc<Catalogue>, outside: &Arc<cratarr_outside::app::outside::Outside>, record: i64, now: i64, read: R) -> PageList
where
    R: Fn(Ref) -> F + Send + Sync + 'static,
    F: std::future::Future<Output = Result<Option<Read>>> + Send + 'static,
{
    let c = cat.clone();
    let has_list = cratarr_core::run::spawn_blocking(move || c.lists_kept(record).map(|l| l.iter().any(|l| !l.guessed && !l.tracks.is_empty())))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or(false);
    if has_list {
        read_again_with(cat, outside, record, now, read).await;
        return page_read_now(cat, outside, record, now).unwrap_or(PageList::Looking(None));
    }
    read_soon_with(cat, outside, record, now, read).await
}

/// F13.3: a record not had showing a list read while an earlier source did not answer: that source asked again once
/// `PAGE_READ_AGAIN_SECS` is over, or at once where Bandcamp's hold it said was lifted (F1.6), in the background (`read_soon_with`),
/// the rows showing meanwhile and nothing looking; its list counts and shows once it answers. Not before.
pub async fn read_again_with<R, F>(cat: &Arc<Catalogue>, outside: &Arc<cratarr_outside::app::outside::Outside>, record: i64, now: i64, read: R)
where
    R: Fn(Ref) -> F + Send + Sync + 'static,
    F: std::future::Future<Output = Result<Option<Read>>> + Send + 'static,
{
    let key = (Arc::as_ptr(cat) as usize, record);
    let due = matches!(page_reads().get(&key), Some((c, PageReadState::Ended(at, said)))
        if c.upgrade().is_some_and(|c| Arc::ptr_eq(&c, cat))
            && said.iter().any(|(_, o)| matches!(o, Outcome::Unanswered | Outcome::Held))
            && (now - at >= PAGE_READ_AGAIN_SECS || !still_said(outside, said, now)));
    if due {
        let _ = read_soon_with(cat, outside, record, now, read).await;
    }
}

/// Tests: where a page's read of `record` stands: being read (true), ended without a list (false), or none kept.
#[cfg(any(test, feature = "test-utils"))]
pub fn page_read_of(cat: &Arc<Catalogue>, record: i64) -> Option<bool> {
    page_reads().get(&(Arc::as_ptr(cat) as usize, record)).map(|(_, s)| matches!(s, PageReadState::Reading(_)))
}

/// A reference's list, read from its source (C51a, `tracklist`'s reader): a MusicBrainz release's own; a release group's, one
/// of its releases (the first official one with tracks, else the first with tracks, as 0.16's Soulseek chose); a Discogs
/// release's, a master's main release's; a Bandcamp album's. None where the source has no such thing (an answer "not found");
/// Bandcamp's bot check is its `NotRead`. Every MusicBrainz question in its turn (S10).
pub async fn read_reference(dc: super::discogs::Discogs, r: Ref, by: cratarr_outside::app::outside::By) -> Result<Option<Read>> {
    let not_found = |e: &anyhow::Error| e.downcast_ref::<reqwest::Error>().and_then(reqwest::Error::status) == Some(reqwest::StatusCode::NOT_FOUND);
    let releases_by = by.clone();
    let by_ref = &releases_by;
    let release = |id: String| async move {
        match super::track_fetch_records::release_by_id(&id, by_ref.clone()).await {
            Ok(v) => {
                let credits = Some((Ref::new("musicbrainz", "release", &v.release), v.credits.clone()));
                Ok(Some((list_of_release(&v), ReadMore { credits, labels: musicbrainz_labels(&v.labels), ..musicbrainz_more(&v.links, &v.credit) })))
            }
            Err(e) if not_found(&e) => Ok(None),
            Err(e) => Err(e),
        }
    };
    // Discogs switched off is passed over as MusicBrainz is (X3): out of reach until it is on, nothing said against the record.
    // Bandcamp too (Y12): its plain "switched off" ended the read, so no other list was tried.
    if let Some(off) = switched_off(&r.source) {
        return Err(off.into());
    }
    match (r.source.as_str(), r.kind.as_str()) {
        ("musicbrainz", "release") => Ok(release(r.value).await?.map(|(list, more)| (list, None, more))),
        // Its read is judged by one release; its Bandcamp page is the group's one page alone (BC-7), never that release's.
        ("musicbrainz", "release-group") => match release_of_group(&r.value, by).await? {
            Some((id, pages)) => Ok(release(id.clone()).await?.map(|(list, mut more)| {
                more.also.retain(|a| a.source != "bandcamp");
                more.also.extend(cratarr_domain::editions::edition_page(None, &pages).map(|p| Ref::new("bandcamp", "album", &p)));
                (list, Some(Ref::new("musicbrainz", "release", &id)), more)
            })),
            None => Ok(None),
        },
        ("discogs", "release") => Ok(super::discogs::release_raw(&dc, r.value.parse()?, by).await?.map(|v| (list_of_discogs(&v), None, discogs_credited(&v, &r.value, true)))),
        ("discogs", "master") => match super::discogs::master(&dc, r.value.parse()?, by.clone()).await?.and_then(|m| m.main_release) {
            Some(main) => Ok(super::discogs::release_raw(&dc, main, by).await?.map(|v| (list_of_discogs(&v), None, discogs_credited(&v, &main.to_string(), false)))),
            None => Ok(None),
        },
        ("bandcamp", "album") => match cratarr_outside::bandcamp::Bandcamp::get().album(&r.value, by).await {
            Ok(a) => Ok(Some((list_of_bandcamp(&a), None, ReadMore { tags: a.tags, ..ReadMore::default() }))),
            Err(e) if cratarr_outside::bandcamp::not_read(&e) => Err(e),
            // Bandcamp has no such page (`Bandcamp::text` says its status in words).
            Err(e) if e.to_string().starts_with("Bandcamp answered 404") => Ok(None),
            Err(e) => Err(e),
        },
        _ => Ok(None),
    }
}

/// The reader of a page's and Soulseek's reads: `read_reference`, keeping what a record's own Bandcamp page says of it besides
/// its list as it is read (GEN.60): its tags, as Bandcamp's words of the record whose reference the page is (`words::keep_bandcamp`).
/// A page read so is the record's own reference (`main_ref`), never a candidate. Read through the References door (CU15); without
/// Cratarr's own library, the door's read alone.
pub fn read_reference_kept(served: Option<Arc<cratarr_served::serve::Serve>>, by: cratarr_outside::app::outside::By) -> impl Fn(Ref) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<Read>>> + Send>> + Send + Sync + 'static {
    move |r: Ref| {
        let (served, by) = (served.clone(), by.clone());
        Box::pin(async move {
            let read = super::references_door::read(served.as_deref(), r.clone(), by).await;
            if let Ok(Some((_, _, more))) = &read
                && r.source == "bandcamp"
            {
                cratarr_base::app::words::keep_bandcamp_read(served.clone(), &r.value, &more.tags).await;
            }
            // T-CRED-8: the credits of an answer read anyway, kept for the record the reference names; a name-found reference that
            // nothing confirms keeps them unshown (T-CRED-13).
            if let (Ok(Some((_, _, more))), Some(served)) = (&read, &served)
                && let Some((by, rows)) = more.credits.clone()
            {
                let (s, r) = (served.clone(), r.clone());
                let _ = cratarr_core::run::spawn_blocking(move || -> Result<()> {
                    let cat = s.catalogue();
                    for subject in cat.subject_of(&r)? {
                        let Some(record) = ids::record_number(&subject) else { continue };
                        let guess = cat.references_of(&subject)?.iter().any(|(x, row)| *x == r && row.how == "search" && !row.confirmed);
                        cat.keep_credits(record, &by.source, &format!("{}:{}", by.kind, by.value), Some(&rows), guess, now_secs())?;
                    }
                    Ok(())
                })
                .await;
            }
            read
        })
    }
}

/// The release a release group is judged by: its first official one with tracks, else its first with tracks (0.16's
/// Soulseek's `reference`); and the Bandcamp album pages its releases link (BC-7), in the same question. None where MusicBrainz
/// lists none with tracks.
async fn release_of_group(group: &str, by: cratarr_outside::app::outside::By) -> Result<Option<(String, Vec<String>)>> {
    #[derive(Deserialize)]
    struct Browse {
        #[serde(default)]
        releases: Vec<serde_json::Value>,
    }
    let url = format!("{}/release?release-group={group}&inc=media+url-rels&fmt=json&limit=25", super::discover::mb_ws_own());
    let b: Browse = cratarr_outside::app::musicbrainz::get(url, by).await?.error_for_status()?.json().await?;
    let tracks = |v: &serde_json::Value| v["media"].as_array().map_or(0, |m| m.iter().map(|x| x["track-count"].as_u64().unwrap_or(0)).sum::<u64>());
    let one = b.releases.iter().filter(|v| tracks(v) > 0).find(|v| v["status"].as_str() == Some("Official")).or_else(|| b.releases.iter().find(|v| tracks(v) > 0));
    let pages: Vec<String> = b
        .releases
        .iter()
        .flat_map(|v| v["relations"].as_array().into_iter().flatten())
        .filter_map(|r| r["url"]["resource"].as_str().and_then(cratarr_store::bandcamp_ids::album_page))
        .collect();
    Ok(one.and_then(|v| v["id"].as_str()).map(|id| (id.to_string(), pages)))
}

/// The record's tracks as a list is held against them: the copy that plays, in its order, each by its title and length.
/// Blocking.
fn files_of(served: &cratarr_served::serve::Serve, album: &str) -> Result<Vec<Listed>> {
    Ok(served.library.album_tracks(album)?.into_iter().map(|(_, _, _, title, ms, _, _)| Listed::of(&title, ms as i64)).collect())
}

/// The source a record's list is picked from: a hand's pick alone (VR10, decision 0105 rules 1-3). Nothing is worked out, by
/// order or by agreement: the lists are versions, none chosen (VR4), and the holding reads them all (VR12). `files` is no longer
/// read. Blocking.
pub fn work_out_in(cat: &Catalogue, record: i64, files: &[Listed]) -> Result<Option<String>> {
    let _ = files;
    Ok(cat.record(record)?.and_then(|row| row.counting.filter(|_| row.counted_by_hand)))
}

/// The lists of records waiting since 0.17's step (`Catalogue::lists_to_read`, 0.16's certain matches), up to `n`, the oldest
/// first: each release's list read (`read`; none, MusicBrainz has no such release), kept where the record still holds the
/// release, and held against its files (`files`) by `work_out_in`, so MusicBrainz counts only where the list agrees
/// (`identity::agrees`). Either way the record waits no more: on Health's references item where nothing speaks for it. A
/// question that fails stops the pass there; the rest wait for the next. How many were read.
pub async fn read_lists<R, F>(cat: &Arc<Catalogue>, files: Arc<dyn Fn(i64) -> Result<Vec<Listed>> + Send + Sync>, read: R, n: usize) -> Result<usize>
where
    R: Fn(String) -> F,
    F: std::future::Future<Output = Result<Option<Vec<RefTrack>>>>,
{
    let waiting = {
        let cat = cat.clone();
        cratarr_core::run::spawn_blocking(move || cat.lists_to_read(n)).await??
    };
    let mut read_n = 0;
    for (record, release) in waiting {
        let list = match read(release.clone()).await {
            Ok(list) => list,
            // MusicBrainz out of reach: the rest wait for the next pass, nothing counted against them.
            Err(e) if out_of_reach(&e) => {
                tracing::info!(target: "library", "the lists 0.17's step left: stopped after {read_n}: {e:#}");
                break;
            }
            // This release's question failed: counted against it, and the rest go on (R7).
            Err(e) => {
                let cat = cat.clone();
                if cratarr_core::run::spawn_blocking(move || cat.list_failed(record, LIST_TRIES)).await?? {
                    tracing::info!(target: "library", "the lists 0.17's step left: record {record} let go of after {LIST_TRIES} tries: {e:#}");
                }
                continue;
            }
        };
        read_n += 1;
        let (cat, files) = (cat.clone(), files.clone());
        cratarr_core::run::spawn_blocking(move || -> Result<()> {
            if let Some(list) = list.filter(|l| !l.is_empty())
                && cat.subject_of(&Ref::new("musicbrainz", "release", &release))? == [ids::record(record)]
            {
                // Kept under its release (VR7 (b)); a match found by name stays a guess until today's pairing confirms it (VR48).
                cat.keep_list(record, &cratarr_domain::facts::Reference::new("musicbrainz", "release", &release), &list, now_secs())?;
                let _ = files(record)?;
            }
            cat.list_read(record)
        })
        .await??;
    }
    Ok(read_n)
}

/// 0.18's step, its part `facts` (VR42, VR43): what the user data kept of Discogs' answers, MusicBrainz's matches and the groups
/// requests were asked with, read for the catalogue's part (`Catalogue::step_018_facts`: once, whole or nothing). Its report.
/// Blocking.
pub fn step_018_facts(served: &cratarr_served::serve::Serve) -> Result<cratarr_store::catalogue::step_018::FactsReport> {
    let (discogs, matches, asked) = served.userdata.carry_018()?;
    let record_of = |album: &str| ids::record_number(album);
    let mut carry = cratarr_store::catalogue::step_018::FactsCarry::default();
    for (subject, at, facts) in discogs {
        let Some(record) = subject.strip_prefix("album:").and_then(record_of) else { continue };
        let year = facts.as_deref().and_then(|f| serde_json::from_str::<super::discogs::AlbumFacts>(f).ok()).and_then(|f| f.year).and_then(|y| i32::try_from(y).ok());
        carry.discogs.push((record, year, at));
    }
    for (album, at, found) in matches {
        let Some(record) = record_of(&album) else { continue };
        let m = found.as_deref().and_then(|f| serde_json::from_str::<cratarr_domain::release_match::Match>(f).ok());
        carry.matches.push((record, m.as_ref().map(|m| m.release.clone()), m.and_then(|m| m.year).and_then(|y| i32::try_from(y).ok()), at));
    }
    carry.asked = asked;
    served.catalogue().step_018_facts(&carry, &|| Ok(()))
}

/// 0.18's step, its part `credits` (SCENARIOS-CRED CRED.17): what 0.17 kept of the records' credits, read from the user data and
/// handed to the catalogue's part: each MusicBrainz release's tracks that perform works with each work's composers, and its Discogs
/// links; each album's Discogs credits as kept, by name, with the master and release they were read by. Nothing is asked. Done
/// before: none. Blocking.
pub fn step_018_credits(served: &cratarr_served::serve::Serve) -> Result<Option<cratarr_store::catalogue::step_018::FactsReport>> {
    let mut carry = cratarr_store::catalogue::step_018::CreditsCarry::default();
    let works = served.userdata.mb_works()?;
    for (release, json) in served.userdata.mb_releases()? {
        let Ok(stored) = serde_json::from_str::<super::works::Stored>(&json) else { continue };
        let tracks = stored
            .tracks
            .iter()
            .map(|t| {
                let composers: Vec<(String, String)> = t
                    .works
                    .iter()
                    .filter_map(|w| works.get(w))
                    .flat_map(|(_, c)| serde_json::from_str::<Vec<super::works::Person>>(c).unwrap_or_default())
                    .map(|p| (p.mbid, p.name))
                    .collect();
                (t.disc, t.position, composers)
            })
            .collect();
        carry.releases.insert(release, (tracks, stored.discogs));
    }
    for (subject, json) in served.userdata.discogs_facts_of("album:")? {
        let (Some(album), Ok(f)) = (subject.strip_prefix("album:"), serde_json::from_str::<super::discogs::AlbumFacts>(&json)) else { continue };
        let credits = f.credits.iter().map(|c| (c.name.clone(), c.role.clone(), c.tracks.clone())).collect();
        carry.discogs.insert(album.to_string(), (credits, f.master, f.release));
    }
    served.catalogue().step_018_credits(&carry, &|| Ok(()))
}

/// How many failed questions a record's list is asked again after, before the record is let go of to Health's item.
const LIST_TRIES: i64 = 3;

/// Whether an error is MusicBrainz out of reach, not an answer about one release, as the failure class has it (TN.13): away (no
/// answer at all, down, a 401 or 403 from it or a proxy, any other refusal than "no such release": R15, R23) or paused (its 429 or
/// 503, its turn holding past a question's patience), or switched off.
fn out_of_reach(e: &anyhow::Error) -> bool {
    matches!(cratarr_outside::app::turn::class(e), cratarr_domain::failures::Failure::Away(_) | cratarr_domain::failures::Failure::Paused { .. }) || !cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ)
}

/// Whether a read failed because its source refused it (asked Cratarr to wait, could not be reached), not an answer (SCENARIOS-S2.3):
/// MusicBrainz' reads as `out_of_reach` has it, Discogs' by its turn's class. Switched off is no refusal (S2.7): no read of it is due
/// while it is off, and switched on again it is due at once.
fn refused_by_source(read: &cratarr_domain::event_reads::Read, e: &anyhow::Error) -> bool {
    use cratarr_store::{app::switches::DISCOGS, app::switches::is_on, app::switches::MUSICBRAINZ};
    match read {
        cratarr_domain::event_reads::Read::Discogs => is_on(DISCOGS) && matches!(cratarr_outside::app::turn::class(e), cratarr_domain::failures::Failure::Away(_) | cratarr_domain::failures::Failure::Paused { .. }),
        _ => is_on(MUSICBRAINZ) && out_of_reach(e),
    }
}

/// Whether MusicBrainz answered that it will not give this release: 404, no such release, or 400, an id it refuses (R23, N13).
fn no_such(e: &anyhow::Error) -> bool {
    e.downcast_ref::<reqwest::Error>().and_then(reqwest::Error::status).is_some_and(no_such_status)
}

fn no_such_status(s: reqwest::StatusCode) -> bool {
    s == reqwest::StatusCode::NOT_FOUND || s == reqwest::StatusCode::BAD_REQUEST
}

/// How many lists `lists_pass` reads in one pass.
const LISTS: usize = 200;

/// The background asker's pass over the lists 0.17's step left to read (`read_lists`), each a question to MusicBrainz on its
/// turn, behind a page's (`musicbrainz::behind`, which the asker sets), every other turn at most. How many were read.
pub async fn lists_pass(served: &std::sync::Arc<cratarr_served::serve::Serve>, by: cratarr_outside::app::outside::By) -> Result<usize> {
    let served = served.clone();
    let cat = served.catalogue().clone();
    let files: Arc<dyn Fn(i64) -> Result<Vec<Listed>> + Send + Sync> = Arc::new(move |record| judged_files_of(&served, record));
    let by = &by;
    let read = |release: String| async move {
        let read = match super::track_fetch_records::release_by_id(&release, by.clone()).await {
            Ok(v) => Ok(Some(list_of_release(&v))),
            // MusicBrainz will not answer for it (no such release, an id it refuses): no list, let go of at once (R7).
            Err(e) if no_such(&e) => Ok(None),
            Err(e) => Err(e),
        };
        read
    };
    read_lists(&cat, files, read, LISTS).await
}

/// `work_out_in` for an album of Cratarr's own library. Blocking.
pub fn work_out(served: &cratarr_served::serve::Serve, album: &str) -> Result<Option<String>> {
    let Some(record) = ids::record_number(album) else { return Ok(None) };
    work_out_in(served.catalogue(), record, &files_of(served, album)?)
}

/// A match matching found (`album_matches` keeps it as before), kept as references too: its release and release group, how
/// the files say (their own release: `files`, else `search`), and the release's own list; the count worked out with it. A
/// certain match takes its release from another record that only held it by its files or a guess: MusicBrainz matched this
/// one's tracks to it (one release's files on two records, G1). Its list is kept only where its release is this record's.
/// Blocking.
pub fn keep_match(served: &cratarr_served::serve::Serve, album: &str, m: &cratarr_domain::release_match::Match, list: &[RefTrack], named: bool) -> Result<()> {
    let Some(record) = ids::record_number(album) else { return Ok(()) };
    keep_match_in(served.catalogue(), record, album, m, list, named, &files_of(served, album)?)
}

/// `keep_match`, `files` the record's.
fn keep_match_in(cat: &Catalogue, record: i64, album: &str, m: &cratarr_domain::release_match::Match, list: &[RefTrack], named: bool, files: &[Listed]) -> Result<()> {
    let how = if named { "files" } else { "search" };
    let release = Ref::new("musicbrainz", "release", &m.release);
    let held = if m.certain { cat.take_reference(album, &release, how)? } else { cat.set_reference(album, &release, how)? };
    if let Some(group) = &m.release_group {
        cat.set_reference(album, &Ref::new("musicbrainz", "release-group", group), how)?;
    }
    if held && !list.is_empty() {
        cat.keep_list(record, &cratarr_domain::facts::Reference::new("musicbrainz", "release", &m.release), list, now_secs())?;
    }
    let _ = files;
    Ok(())
}

/// What Discogs said of a record (`discogs_facts` keeps it as before), kept as references too: its master and main release,
/// found by the record's name or MusicBrainz's link (the facts do not say which: `search`, which a link at 0.17's step makes
/// surer), and the main release's list; the count worked out with it. Blocking.
pub fn keep_discogs(served: &cratarr_served::serve::Serve, album: &str, f: &super::discogs::AlbumFacts) -> Result<()> {
    keep_discogs_as(served, album, f, "search")
}

/// `keep_discogs`, the master and release kept as found `how`: "link" for MusicBrainz's link (the record's Discogs job, CRED.6 (a):
/// never "search" standing for a link), "hand" for a hand's pick.
pub fn keep_discogs_as(served: &cratarr_served::serve::Serve, album: &str, f: &super::discogs::AlbumFacts, how: &str) -> Result<()> {
    let Some(record) = ids::record_number(album) else { return Ok(()) };
    keep_discogs_in(served.catalogue(), record, album, f, &files_of(served, album)?, how)?;
    // A search hit's list kept: the rule judges the record's search hits by it (SCENARIOS-RV AC1).
    served.catalogue().confirm_paired(cratarr_store::catalogue::holding::ConfirmOver::Records(&[record]), &served.library.kinds())?;
    Ok(())
}

/// A record's files as a list is held against them (`read_lists`' `files`, called on its blocking thread), the rule having
/// judged the record's search hits first by the list just kept (SCENARIOS-RV AC2). Blocking.
fn judged_files_of(served: &cratarr_served::serve::Serve, record: i64) -> Result<Vec<Listed>> {
    served.catalogue().confirm_paired(cratarr_store::catalogue::holding::ConfirmOver::Records(&[record]), &served.library.kinds())?;
    files_of(served, &ids::record(record))
}

/// `keep_discogs_as`, `files` the record's.
fn keep_discogs_in(cat: &Catalogue, record: i64, album: &str, f: &super::discogs::AlbumFacts, files: &[Listed], how: &str) -> Result<()> {
    if let Some(master) = f.master {
        cat.set_reference(album, &Ref::new("discogs", "master", &master.to_string()), how)?;
    }
    let held = match f.release {
        Some(release) => cat.set_reference(album, &Ref::new("discogs", "release", &release.to_string()), how)?,
        None => false,
    };
    if let (true, Some(release)) = (held && !f.tracks.is_empty(), f.release) {
        cat.keep_list(record, &cratarr_domain::facts::Reference::new("discogs", "release", &release.to_string()), &f.tracks, now_secs())?;
    }
    let _ = files;
    Ok(())
}

/// A source's list held against the record's files, as `identity::agrees` decides: the one measure, so a row never says it
/// agrees where the count says it does not. Its state, and what it says.
fn held(list: &[RefTrack], files: &[Listed]) -> (Standing, String) {
    if identity::agrees(list, files) {
        return (Standing::Agrees, format!("All {} tracks, each within 2 s", files.len()));
    }
    if list.len() != files.len() {
        return (Standing::Differs, format!("{} tracks; the record has {}", list.len(), files.len()));
    }
    let off = list.iter().zip(files).filter(|(t, f)| !Listed::of(&t.title, t.length_ms.unwrap_or(f.duration_ms)).same_track(f)).count();
    (Standing::Differs, format!("{off} of {} tracks differ", files.len()))
}

/// What is kept of a record, as its references are told.
struct Kept {
    title: String,
    artist: String,
    refs: Vec<(Ref, ReferenceRow)>,
    lists: Vec<(String, Vec<RefTrack>)>,
    row: RecordRow,
    /// Matching's find (`album_matches`): the year it read and why it matched.
    matched: Option<cratarr_domain::release_match::Match>,
    /// What Discogs said (`discogs_facts`): its year.
    discogs: Option<super::discogs::AlbumFacts>,
    heard: Option<cratarr_base::app::intake_card_base::Heard>,
    types: HashMap<String, (Option<String>, Vec<String>)>,
    files: Vec<Listed>,
}

/// A record not had (D18, C54) is no album of the library: its names are the catalogue's. Blocking.
fn kept(served: &cratarr_served::serve::Serve, album: &str, record: i64) -> Result<Kept> {
    let cat = served.catalogue();
    let row = cat.record(record)?.context("No such album in Cratarr's own library")?;
    let (title, artist) = match served.library.album(album)? {
        Some(rec) => (rec.name, rec.artist),
        None if !row.had => (row.title.clone(), row.artist.clone()),
        None => bail!("No such album in Cratarr's own library"),
    };
    let matched = served.userdata.album_matches(&[album.to_string()])?.remove(album).and_then(|(_, j)| serde_json::from_str(&j?).ok());
    Ok(Kept {
        title,
        artist,
        refs: cat.references_of(album)?,
        lists: cat.reference_tracks(record)?,
        row,
        matched,
        discogs: super::discogs_facts::album_kept(served, album).ok().flatten(),
        heard: served.userdata.intake_heard(album, None)?.and_then(|(_, j)| serde_json::from_str(&j).ok()),
        types: served.userdata.release_types()?,
        files: files_of(served, album)?,
    })
}

/// One source's row, from its reference and its list.
fn source_of(source: ReferenceSource, k: &Kept, found: &str, missing: &str) -> Source {
    let main = main_ref(&k.refs, source.as_str());
    let list = k.lists.iter().find(|(s, _)| s == source.as_str()).map(|(_, l)| l.as_slice()).filter(|l| !l.is_empty());
    let (state, said) = match (list, main) {
        // A record not had (D18): no files to hold its list against.
        (Some(l), _) if !k.row.had => (Standing::Found, format!("{} tracks", l.len())),
        (Some(l), _) => held(l, &k.files),
        (None, Some((_, row))) if row.how == "hand" => (Standing::Agrees, "Pasted by hand".to_string()),
        (None, Some(_)) => (Standing::Found, found.to_string()),
        (None, None) => (Standing::Missing, missing.to_string()),
    };
    Source {
        source,
        state,
        tracks: list.map(<[RefTrack]>::len),
        year: None,
        kind: None,
        url: main.and_then(|(r, _)| url_of(r)),
        lengths: list.map(|l| l.iter().map(|t| t.length_ms.unwrap_or(0)).collect()),
        guessed: main.is_some_and(|(_, row)| row.how == "search"),
        confirmed: main.is_some_and(|(_, row)| row.confirmed),
        said,
    }
}

/// Every source's row, `bandcamp_year` as its page said it when read now.
fn sources(k: &Kept, bandcamp_year: Option<u32>) -> Vec<Source> {
    let mut mb = source_of(ReferenceSource::Musicbrainz, k, "Found by its name", "No release matched yet");
    if let Some((r, row)) = main_ref(&k.refs, "musicbrainz") {
        let matched = k.matched.as_ref().filter(|m| m.release == r.value || m.release_group.as_deref() == Some(r.value.as_str()));
        let release = matched.map(|m| m.release.as_str()).or((r.kind == "release").then_some(r.value.as_str()));
        mb.year = matched.and_then(|m| m.year);
        mb.kind = release.and_then(|rel| k.types.get(&format!("mb:{rel}"))).and_then(|t| t.0.clone());
        if mb.state == Standing::Found {
            match (row.how.as_str(), matched) {
                ("files", _) => mb.said = "The files name this release".into(),
                (_, Some(m)) => mb.said = m.why.clone(),
                _ => {}
            }
        }
    }
    let mut discogs = source_of(ReferenceSource::Discogs, k, "Discogs knows it", "Discogs has not said");
    discogs.year = main_ref(&k.refs, "discogs").and(k.discogs.as_ref()).and_then(|d| d.year);
    let mut bandcamp = source_of(ReferenceSource::Bandcamp, k, "Its page on Bandcamp", "No page found on Bandcamp");
    bandcamp.year = bandcamp_year;
    // AcoustID: its tracks as heard (the intake's hearing), no reference of its own.
    let acoustid = match k.heard.as_ref().filter(|h| !h.no_acoustid) {
        Some(h) => {
            let known = h.tracks.iter().filter(|t| !t.recordings.is_empty()).count();
            Source {
                source: ReferenceSource::Acoustid,
                state: if known == h.tracks.len() { Standing::Agrees } else { Standing::Differs },
                tracks: Some(known),
                year: None,
                kind: None,
                url: None,
                lengths: None,
                guessed: false,
                confirmed: false,
                said: format!("AcoustID knows {known} of {} tracks", h.tracks.len()),
            }
        }
        None => Source { source: ReferenceSource::Acoustid, state: Standing::Missing, tracks: None, year: None, kind: None, url: None, lengths: None, guessed: false, confirmed: false, said: "Not heard yet".into() },
    };
    vec![mb, discogs, bandcamp, acoustid]
}

/// A record's references as kept, a list not kept yet read now (Bandcamp's page looked up when the record is opened).
pub async fn of<H: RecordsHost + ?Sized>(app: &Arc<H>, album: &str) -> Result<References> {
    of_served(app.served(), album).await
}

/// `of`, with Cratarr's own library as the app holds it.
async fn of_served(served: &Option<Arc<cratarr_served::serve::Serve>>, album: &str) -> Result<References> {
    let served = served.clone().context("Cratarr's own library is not open")?;
    let record = ids::record_number(album).context("No such album in Cratarr's own library")?;
    // A GET reads only what is kept and asks no outside source (the owner, 2026-11-21): the reading is the open's job
    // (`read_references`).
    let (s, a) = (served.clone(), album.to_string());
    let k = cratarr_core::run::spawn_blocking(move || kept(&s, &a, record)).await??;
    let year = bandcamp_year(&served, record);
    Ok(References { album: album.to_string(), title: k.title.clone(), artist: k.artist.clone(), sources: sources(&k, year), counting: k.row.counting.as_deref().and_then(ReferenceSource::of), by_hand: k.row.checked_by_hand, task: None })
}

/// Bandcamp's year of a record as its page said it when last read (a fact kept on its page, FA15).
fn bandcamp_year(served: &cratarr_served::serve::Serve, record: i64) -> Option<u32> {
    let said = served.catalogue().facts_said(record).ok()?;
    said.iter().find(|s| s.fact == "year" && s.source == "bandcamp").and_then(|s| s.value.as_deref()?.parse().ok())
}

/// A record's references read at its open (the owner, 2026-11-21: every lookup a runner job begun by an open or a schedule; a GET
/// reads only what is kept): each source's list not kept yet, read by its main reference and kept under it (VR7 (b)), a guess's
/// never (VR8); Bandcamp's page by its kept link alone (decision 0109), its list kept and its year kept as a fact. What the
/// References panel used to read on its GET. Its job's kind is the record's read (`READ_KIND`), keyed by the record.
pub async fn read_references(served: Arc<cratarr_served::serve::Serve>, album: String, record: i64, by: cratarr_outside::app::outside::By) -> Result<()> {
    let (s, a) = (served.clone(), album.clone());
    let k = cratarr_core::run::spawn_blocking(move || kept(&s, &a, record)).await??;
    let album = album.as_str();
    // Each source's list not kept yet, read by its main reference and kept under it (VR7 (b)); a guess's never (VR8).
    let mut read: Vec<(Ref, Vec<RefTrack>)> = Vec::new();
    for source in ["musicbrainz", "discogs"] {
        let Some((r, row)) = main_ref(&k.refs, source) else { continue };
        if row.how == "search" && !row.confirmed || k.lists.iter().any(|(s, l)| s == source && !l.is_empty()) {
            continue;
        }
        match read_list(&super::discogs::Discogs::of(&served), r, by.clone()).await {
            Ok(Some(list)) if !list.is_empty() => read.push((r.clone(), list)),
            Ok(_) => {}
            Err(e) => tracing::debug!("references: {source} of {album} not read: {e:#}"),
        }
    }
    // Bandcamp: its page as kept (a link, never a search by name: decision 0109), read on this open.
    let page = main_ref(&k.refs, "bandcamp").filter(|(_, row)| row.how != "search" || row.confirmed).map(|(r, _)| r.clone());
    let page_read = match &page {
        Some(p) => cratarr_outside::bandcamp::Bandcamp::get().album(&p.value, by).await.ok(),
        None => None,
    };
    // Its tags, Bandcamp's words of the record whose own page it is (GEN.60), kept by this job alone (LK.A2: never by a GET).
    if let (Some(a), Some(p)) = (&page_read, &page) {
        cratarr_base::app::words::keep_bandcamp_read(Some(served.clone()), &p.value, &a.tags).await;
    }
    let year: Option<u32> = page_read.as_ref().and_then(|a| a.released.as_deref()).and_then(|d| d.get(..4)?.parse().ok());
    if let (Some(a), Some(p)) = (&page_read, &page) {
        let list = list_of_bandcamp(a);
        if !k.lists.iter().any(|(s, l)| s == "bandcamp" && *l == list) {
            read.push((p.clone(), list));
        }
    }
    let s = served.clone();
    let year_of = page.filter(|_| page_read.is_some()).map(|p| (cratarr_store::catalogue::facts::of_ref(&p.kind, &p.value), year));
    cratarr_core::run::spawn_blocking(move || -> Result<()> {
        let cat = s.catalogue();
        for (r, list) in &read {
            cat.keep_list(record, &cratarr_domain::facts::Reference::new(&r.source, &r.kind, &r.value), list, now_secs())?;
        }
        if let Some((of, year)) = year_of {
            cat.said(record, "year", "bandcamp", &of, year.map(|y| y.to_string()).as_deref(), now_secs())?;
        }
        Ok(())
    })
    .await??;
    Ok(())
}

/// What the administrator chose of a record's references: the source that counts ("Use this"; none: none chosen), a
/// link pasted (its source then counts), or checked by hand.
#[derive(Debug, Default, Deserialize)]
pub struct Choose {
    /// Use this by the list's reference (VR5), or Reset (null).
    #[serde(default)]
    pub pick: Option<Option<cratarr_domain::facts::Reference>>,
    #[serde(default)]
    pub counting: Option<Option<String>>,
    #[serde(default)]
    pub link: Option<String>,
    #[serde(default)]
    pub by_hand: Option<bool>,
    /// A source found by guessing, confirmed once.
    #[serde(default)]
    pub confirm: Option<String>,
}

/// What `choose` writes, in the catalogue, `files` the record's: a source chosen counts by hand, and taken back the count is
/// worked out again; a link pasted is a reference by hand, and its source counts. Whether the record became checked by hand
/// now. Blocking.
fn chose(cat: &Catalogue, record: i64, album: &str, c: &Choose, files: &[Listed]) -> Result<bool> {
    let _ = files;
    // Use this (VR5, FA6): the pick names its list's reference; a source named alone names its one list, and refuses where it keeps
    // two (VR7 (b): a source name cannot say which). Reset chooses none, and nothing is worked out in its place (VR10).
    if let Some(pick) = &c.pick {
        cat.pick_list(record, pick.as_ref())?;
    } else if let Some(counting) = &c.counting {
        let pick = match counting {
            Some(src) => {
                if ReferenceSource::of(src).is_none() {
                    bail!("No such source: {src}");
                }
                let of_source: Vec<cratarr_domain::facts::Reference> =
                    cat.lists_kept(record)?.into_iter().filter(|l| &l.reference.source == src && !l.tracks.is_empty()).map(|l| l.reference).collect();
                match of_source.as_slice() {
                    [one] => Some(one.clone()),
                    // None kept yet: its main reference, whose list is read for it (Search then judges by it).
                    [] => match main_ref(&cat.references_of(album)?, src) {
                        Some((r, _)) => Some(cratarr_domain::facts::Reference::new(&r.source, &r.kind, &r.value)),
                        None => bail!("{} knows nothing of it", source_name(src)),
                    },
                    _ => bail!("{} keeps two lists of it: pick one by its reference", source_name(src)),
                }
            }
            None => None,
        };
        cat.pick_list(record, pick.as_ref())?;
    }
    if let Some(link) = c.link.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
        let r = ref_of_link(link).context("Paste a release's page on MusicBrainz or Discogs, or an album's on Bandcamp")?;
        cat.set_reference(album, &r, "hand")?;
        // The link is the pick, by its reference (VR23 (b)): its list is read and kept under it; another reference's list of its
        // source stays that reference's while the record holds it.
        cat.pick_list(record, Some(&cratarr_domain::facts::Reference::new(&r.source, &r.kind, &r.value)))?;
    }
    if let Some(src) = &c.confirm {
        if ReferenceSource::of(src).is_none() {
            bail!("No such source: {src}");
        }
        cat.confirm_reference(album, src)?;
    }
    let was = cat.record(record)?.is_some_and(|r| r.checked_by_hand);
    if let Some(b) = c.by_hand {
        cat.set_checked_by_hand(record, b)?;
    }
    Ok(c.by_hand == Some(true) && !was)
}

pub async fn choose<H: RecordsHost + ?Sized>(app: &Arc<H>, album: &str, c: Choose, by: cratarr_outside::app::outside::By) -> Result<References> {
    let read = read_reference_kept(app.served().clone(), by);
    choose_reading(app, album, c, read).await
}

/// `choose`, a record not had's sources read through `read` (the tests' stand-in): the choice kept, then the record's read begun
/// as its open begins it (`begin_read_with`: LOOKUPS Found 10, RI.10, LK.A1), and the answer given at once from what is kept,
/// with the read's task.
pub async fn choose_reading<H, R, F>(app: &Arc<H>, album: &str, c: Choose, read: R) -> Result<References>
where
    H: RecordsHost + ?Sized,
    R: Fn(Ref) -> F + Send + Sync + 'static,
    F: std::future::Future<Output = Result<Option<Read>>> + Send + 'static,
{
    let served = app.served().clone().context("Cratarr's own library is not open")?;
    let record = ids::record_number(album).context("No such album in Cratarr's own library")?;
    let (s, a) = (served.clone(), album.to_string());
    cratarr_core::run::spawn_blocking(move || choose_in(&s, &a, record, &c)).await??;
    app.collection().refresh().await;
    app.collection().tell_changed();
    // RN2.2: a reference newly kept begins the record's own reads, what is due of it.
    event_reads(served.clone(), record, Event::Kept).await;
    let task = begin_read_with(served, record, read).await;
    let mut answer = of(app, album).await?;
    answer.task = Some(task);
    Ok(answer)
}

/// The record's read begun as its open begins it (RV12; LOOKUPS Found 10: an open, a link pasted, a Confirm): a record not had's
/// sources read on their turn (`read_at_open`), a had record's references (`read_references`), each a Cratarr job of `READ_KIND`
/// (no account's) keyed by the record, one running already followed, not doubled. Its task, to follow by its key.
pub async fn begin_read(served: Arc<cratarr_served::serve::Serve>, record: i64, by: cratarr_outside::app::outside::By) -> ReadTask {
    // Its own Bandcamp page read by its link keeps its tags as the record's words (GEN.60), by this job alone (LK.A2).
    let read = read_reference_kept(Some(served.clone()), by);
    begin_read_with(served, record, read).await
}

/// `begin_read`, a record not had's sources read through `read`.
pub async fn begin_read_with<R, F>(served: Arc<cratarr_served::serve::Serve>, record: i64, read: R) -> ReadTask
where
    R: Fn(Ref) -> F + Send + Sync + 'static,
    F: std::future::Future<Output = Result<Option<Read>>> + Send + 'static,
{
    let cat = served.catalogue().clone();
    let c = cat.clone();
    let had = cratarr_core::run::spawn_blocking(move || c.record(record)).await.ok().and_then(Result::ok).flatten().is_some_and(|r| r.had);
    if !had {
        let _ = read_at_open(&cat, &served.outside(), record, now_secs(), read).await;
    } else if let Ok(handle) = cratarr_runner::runner().begin_keyed(READ_KIND, &ids::record(record), None) {
        let (album, outside) = (ids::record(record), served.outside());
        let _ = cratarr_runner::jobs::run(Arc::new(handle), move |running| read_references(served, album, record, cratarr_outside::app::outside::By::job(&outside, running.job())));
    }
    read_task(record)
}

/// `choose` in the catalogue and the user data. A record not had (D18, C54) is no album of the library: its choice is the
/// catalogue's alone, with no files to write its facts to. Blocking.
fn choose_in(s: &cratarr_served::serve::Serve, a: &str, record: i64, c: &Choose) -> Result<()> {
    let rec = s.library.album(a)?;
    if rec.is_none() && !s.catalogue().record(record)?.is_some_and(|r| !r.had) {
        bail!("No such album in Cratarr's own library");
    }
    let checked = chose(s.catalogue(), record, a, c, &files_of(s, a)?)?;
    // Checked by hand: the record is its own reference for its type and year from now on, as it shows them (set as
    // by hand, so no source's guess changes them after).
    if checked && let Some(rec) = rec {
        let mut facts: Vec<(String, Option<serde_json::Value>)> = Vec::new();
        if let Some(kind) = rec.release.kind.clone() {
            facts.push(("type".into(), Some(serde_json::Value::String(kind))));
        }
        if let Some(y) = rec.year.filter(|y| *y >= 1000) {
            facts.push(("year".into(), Some(serde_json::json!(y))));
        }
        if !facts.is_empty() {
            s.userdata.set_overrides(&[a.to_string()], &facts, now_secs())?;
            s.refresh(cratarr_core::run::job::ByHand::hand_edit().into())?;
        }
    }
    Ok(())
}

/// Tests: what a page's read looks at that the whole process shares (Y12): every source and background reading switched on, Bandcamp
/// not held back, under the one test lock (`switches::TEST_STATE`); put back as they were when it ends.
#[cfg(any(test, feature = "test-utils"))]
pub struct TestState {
    was: Vec<(&'static str, bool)>,
    held: i64,
    _one: tokio::sync::RwLockWriteGuard<'static, ()>,
}

#[cfg(any(test, feature = "test-utils"))]
impl TestState {
    pub async fn set() -> TestState {
        use cratarr_store::{
            app::switches::BACKGROUND, app::switches::BANDCAMP, app::switches::DISCOGS, app::switches::MUSICBRAINZ,
            app::switches::set_for_tests, app::switches::TEST_STATE,
        };
        let one = TEST_STATE.write().await;
        let was = [MUSICBRAINZ, DISCOGS, BANDCAMP, BACKGROUND].into_iter().map(|name| (name, set_for_tests(name, true))).collect();
        TestState { was, held: cratarr_outside::bandcamp::hold_for_tests(&cratarr_outside::app::outside::Outside::for_tests(), 0), _one: one }
    }
}

#[cfg(any(test, feature = "test-utils"))]
impl Drop for TestState {
    fn drop(&mut self) {
        for &(name, on) in &self.was {
            cratarr_store::app::switches::set_for_tests(name, on);
        }
        cratarr_outside::bandcamp::hold_for_tests(&cratarr_outside::app::outside::Outside::for_tests(), self.held);
    }
}

/// Tests: waits for a page's read of `record` to end (ten seconds at most): its state no longer reading AND its job ended on the
/// runner. The state ends inside the job, a moment before the runner lets the job go; an open in that moment found the job still
/// running and ended its own read at once (the gate's first full run, 2026-12-07: "at t: being read" failed under load).
#[cfg(any(test, feature = "test-utils"))]
pub async fn page_read_settled(cat: &Arc<Catalogue>, record: i64) {
    for _ in 0..1_000 {
        if page_read_of(cat, record) != Some(true) && cratarr_runner::runner().running(READ_KIND, &ids::record(record)).is_none() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("a page's read of record {record} never ended");
}

#[cfg(any(test, feature = "test-utils"))]
pub mod tests {
    // Shared with the tests of the crates above (test-utils): idle where no test calls it.
    #![cfg_attr(not(test), allow(dead_code, unused_imports))]
    use super::*;

    /// A record's sources are one set, named as the page names them, in the entry's order; a name no source has is none.
    #[test]
    fn the_sources_are_one_set_named_as_the_page_names_them() {
        assert_eq!(serde_json::to_value(ReferenceSource::ALL).unwrap(), serde_json::json!(["musicbrainz", "discogs", "bandcamp", "acoustid"]));
        assert_eq!(ReferenceSource::of("discogs"), Some(ReferenceSource::Discogs));
        assert_eq!(ReferenceSource::of("lastfm"), None);
    }

    /// A source's row stands to the record in one of a set, named as the page names it.
    #[test]
    fn a_sources_standing_is_one_set_named_as_the_page_names_it() {
        assert_eq!(serde_json::to_value(Standing::ALL).unwrap(), serde_json::json!(["agrees", "differs", "found", "missing"]));
    }
            use cratarr_outside::app::references_turn::SwitchedOff;

    /// SCENARIOS-CI CI.4: a MusicBrainz release's answer gives its artists by their ids, as a Discogs one does (F18.2), each with
    /// their name at MusicBrainz; Various Artists none. `learn_from_read` credits a record not had by them.
    #[test]
    fn a_musicbrainz_read_credits_a_record_not_had() {
        let gcm = "a0000000-0000-4000-8000-000000000001";
        let v = serde_json::json!({ "id": "546cb8c9-22a2-4b23-b9d0-e56ac9eb3fe3", "title": "Entertainment", "media": [], "artist-credit": [
            { "name": "GCM", "joinphrase": " & ", "artist": { "id": gcm, "name": "Garden City Movement" } },
            { "name": "Various Artists", "joinphrase": "", "artist": { "id": "89ad4ac3-39f7-470e-963a-56509c546377", "name": "Various Artists" } }
        ] });
        let view = super::super::track_fetch_records::release_of(&v);
        let more = musicbrainz_more(&view.links, &view.credit);
        assert_eq!(more.artists, [(Ref::new("musicbrainz", "artist", gcm), "Garden City Movement".to_string())]);
    }

    #[test]
    fn a_pasted_link_names_its_source_kind_and_value() {
        let r = |url: &str| ref_of_link(url).map(|r| (r.source, r.kind, r.value));
        let named = |s: &str, k: &str, v: &str| Some((s.to_string(), k.to_string(), v.to_string()));
        let mbid = "0b6f4bd4-2f0c-4b7e-9a51-6c1c0d8f7a11";
        assert_eq!(r(&format!("https://musicbrainz.org/release/{mbid}")), named("musicbrainz", "release", mbid));
        assert_eq!(r(&format!("https://beta.musicbrainz.org/release-group/{}/", mbid.to_uppercase())), named("musicbrainz", "release-group", mbid));
        assert_eq!(r("https://musicbrainz.org/release/not-an-id"), None);
        assert_eq!(r("https://www.discogs.com/release/123-Air-Moon-Safari"), named("discogs", "release", "123"));
        assert_eq!(r("https://www.discogs.com/de/master/456"), named("discogs", "master", "456"));
        assert_eq!(r("https://www.discogs.com/Air-Moon-Safari/master/0456"), named("discogs", "master", "456"));
        assert_eq!(r("https://www.discogs.com/master/view/456"), named("discogs", "master", "456"), "Discogs' older link, kept by 0.16");
        assert_eq!(r("  https://air.bandcamp.com/album/moon-safari?from=search  "), named("bandcamp", "album", "https://air.bandcamp.com/album/moon-safari"));
        assert_eq!(r("https://air.bandcamp.com/track/la-femme"), None, "a track, not an album");
        assert_eq!(r("https://example.org/release/1"), None);
        assert_eq!(r("not a link"), None);
    }

    pub fn list(tracks: &[(&str, Option<i64>)]) -> Vec<RefTrack> {
        tracks.iter().zip(1..).map(|((title, length_ms), position)| RefTrack { side: None, disc: 1, position, title: title.to_string(), length_ms: *length_ms, recording: None }).collect()
    }

    fn files(tracks: &[(&str, i64)]) -> Vec<Listed> {
        tracks.iter().map(|(t, ms)| Listed::of(t, *ms)).collect()
    }

    /// A row agrees exactly where the count would take it: `identity::agrees`, titles and two seconds.
    #[test]
    fn a_row_agrees_by_the_one_measure() {
        let held_files = files(&[("Slack Water", 200_000), ("Neap", 180_000)]);
        for (l, agrees) in [
            (list(&[("Slack Water", Some(201_000)), ("Neap", Some(181_000))]), true),
            (list(&[("Slack Water", None), ("Neap (feat. A Guest)", Some(180_000))]), true),
            (list(&[("Slack Water", Some(201_000)), ("Neap", Some(184_000))]), false),
            (list(&[("Slack Water", Some(200_000)), ("Spring Tide", Some(180_000))]), false),
            (list(&[("Slack Water", Some(200_000))]), false),
        ] {
            assert_eq!(held(&l, &held_files).0 == Standing::Agrees, agrees, "{l:?}");
            assert_eq!(identity::agrees(&l, &held_files), agrees);
        }
        assert_eq!(held(&list(&[("Slack Water", Some(200_000)), ("Spring Tide", Some(180_000))]), &held_files).1, "1 of 2 tracks differ");
        assert_eq!(held(&list(&[("Slack Water", Some(200_000))]), &held_files).1, "1 tracks; the record has 2");
    }

    /// A record had: its tracks on it (no files are read here).
    fn had(cat: &Catalogue, title: &str, tracks: usize) -> (i64, String) {
        let record = cat.record_for_tests(title, tracks);
        (record, ids::record(record))
    }

    /// 0.14's "Use this" before whatever agrees, a list arriving or not; taken back, the count is worked out again.
    #[test]
    fn a_hand_choice_comes_first() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let (record, album) = had(&cat, "Tide Tables", 2);
        let tracks = files(&[("Slack Water", 200_000), ("Neap", 180_000)]);
        let choose = |counting: Option<&str>| Choose { counting: Some(counting.map(str::to_string)), ..Choose::default() };
        // VR5 (H5): Use this names the source's list by its reference: the record holds Discogs' release (the fixture's, by design).
        assert!(cat.set_reference(&album, &Ref::new("discogs", "release", "2000099"), "link").unwrap());
        chose(&cat, record, &album, &choose(Some("discogs")), &tracks).unwrap();
        cat.set_reference_tracks(record, "musicbrainz", &list(&[("Slack Water", Some(200_000)), ("Neap", Some(180_000))])).unwrap();
        assert_eq!(work_out_in(&cat, record, &tracks).unwrap().as_deref(), Some("discogs"), "a list that agrees does not take its place");
        let row = cat.record(record).unwrap().unwrap();
        assert_eq!((row.counting.as_deref(), row.counted_by_hand), (Some("discogs"), true));
        chose(&cat, record, &album, &choose(None), &tracks).unwrap();
        let row = cat.record(record).unwrap().unwrap();
        assert_eq!((row.counting, row.counted_by_hand), (None, false), "taken back (Reset): none, nothing worked out in its place (VR5, VR10: changed by design)");
        assert!(chose(&cat, record, &album, &choose(Some("nowhere")), &tracks).is_err());
    }

    /// A link pasted names what it names: a reference by hand, its source counting, taken from a record that guessed it.
    #[test]
    fn a_pasted_link_is_a_hand_reference() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let ((record, album), (_, other)) = (had(&cat, "Two Rooms", 2), had(&cat, "Two Rooms (Other)", 2));
        let release = Ref::new("discogs", "release", "2000002");
        assert!(cat.set_reference(&other, &release, "search").unwrap());
        let paste = Choose { link: Some(" https://www.discogs.com/release/2000002-Noor-Field-Two-Rooms ".into()), ..Choose::default() };
        chose(&cat, record, &album, &paste, &[]).unwrap();
        assert_eq!(cat.subject_of(&release).unwrap(), [album.clone()]);
        let refs = cat.references_of(&album).unwrap();
        assert_eq!(refs.iter().map(|(r, row)| (r.clone(), row.how.as_str())).collect::<Vec<_>>(), [(release.clone(), "hand")]);
        let row = cat.record(record).unwrap().unwrap();
        assert_eq!((row.counting.as_deref(), row.counted_by_hand), (Some("discogs"), true));
        let k = Kept { title: String::new(), artist: String::new(), refs, lists: Vec::new(), row, matched: None, discogs: None, heard: None, types: HashMap::new(), files: Vec::new() };
        let discogs = &sources(&k, None)[1];
        assert_eq!((discogs.state, discogs.said.as_str(), discogs.guessed), (Standing::Agrees, "Pasted by hand", false));
        assert_eq!(discogs.url.as_deref(), Some("https://www.discogs.com/release/2000002"));
        assert!(chose(&cat, record, &album, &Choose { link: Some("https://example.org/x".into()), ..Choose::default() }, &[]).is_err());
    }

    fn matched(release: &str, certain: bool) -> cratarr_domain::release_match::Match {
        cratarr_domain::release_match::Match {
            release: release.into(),
            release_group: Some("00000000-0000-4000-8000-000000000101".into()),
            title: "Tide Tables".into(),
            artist: "Glass Harbour".into(),
            artist_id: None,
            year: Some(2012),
            certain,
            why: String::new(),
            tracks: Vec::new(),
            lengths: Vec::new(),
            format: String::new(),
            fits: 0,
        }
    }

    /// A match kept as references, with the release's own list (C43b). A likely one takes nothing another record holds; a
    /// certain one does, as MusicBrainz matched its tracks to it.
    #[test]
    fn a_match_becomes_a_reference_with_its_tracklist() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let ((record, album), (_, other)) = (had(&cat, "Tide Tables", 2), had(&cat, "Tide Tables (Bonus)", 3));
        let tracks = files(&[("Slack Water", 200_000), ("Neap", 180_000)]);
        let own = list(&[("Slack Water", Some(200_400)), ("Neap", Some(180_000))]);
        let release = Ref::new("musicbrainz", "release", "00000000-0000-4000-8000-000000000001");
        cat.set_reference(&other, &release, "files").unwrap();
        keep_match_in(&cat, record, &album, &matched(&release.value, false), &own, false, &tracks).unwrap();
        assert_eq!(cat.subject_of(&release).unwrap(), [other.clone()], "a likely match takes nothing");
        assert!(cat.reference_tracks(record).unwrap().is_empty(), "nor keeps a list of a release not its own");
        keep_match_in(&cat, record, &album, &matched(&release.value, true), &own, false, &tracks).unwrap();
        assert_eq!(cat.subject_of(&release).unwrap(), [album.clone()], "a certain match: its tracks are the release's");
        let how = || cat.references_of(&album).unwrap().into_iter().map(|(r, row)| (r.kind, row.how)).collect::<Vec<_>>();
        assert_eq!(how(), [("release".to_string(), "search".to_string()), ("release-group".to_string(), "search".to_string())]);
        assert_eq!(cat.reference_tracks(record).unwrap(), [("musicbrainz".to_string(), own.clone())], "the release's titles");
        assert_eq!(cat.record(record).unwrap().unwrap().counting, None, "VR10, changed by design: nothing worked out as it arrives");
        keep_match_in(&cat, record, &album, &matched(&release.value, true), &own, true, &tracks).unwrap();
        assert!(how().iter().all(|(_, how)| how == "files"), "matched again by its files' own release: surer");
    }

    /// The count is worked out as each list arrives, and follows the lists (C43b): none fitting, none counting.
    #[test]
    fn counting_follows_a_new_list() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let (record, album) = had(&cat, "Tide Tables", 2);
        let tracks = files(&[("Slack Water", 200_000), ("Neap", 180_000)]);
        let fits = list(&[("Slack Water", Some(200_000)), ("Neap", Some(180_000))]);
        let bonus = list(&[("Slack Water", Some(200_000)), ("Neap", Some(180_000)), ("Bonus", Some(90_000))]);
        let counting = || cat.record(record).unwrap().unwrap().counting;
        assert_eq!(work_out_in(&cat, record, &tracks).unwrap(), None, "no list");
        let discogs = crate::app::discogs::AlbumFacts { master: Some(1000001), release: Some(2000001), tracks: bonus.clone(), ..Default::default() };
        keep_discogs_in(&cat, record, &album, &discogs, &tracks, "search").unwrap();
        assert_eq!(counting(), None, "Discogs' main release has a bonus track");
        assert_eq!(cat.references_of(&album).unwrap().len(), 2, "its master and release, kept all the same");
        // VR10, changed by design: no count is worked out as lists arrive, by order or by agreement; the hand's line stays.
        keep_match_in(&cat, record, &album, &matched("00000000-0000-4000-8000-000000000001", true), &fits, false, &tracks).unwrap();
        assert_eq!(counting(), None, "a list that fits counts nothing");
        cat.set_reference_tracks(record, "bandcamp", &fits).unwrap();
        work_out_in(&cat, record, &tracks).unwrap();
        assert_eq!(counting(), None, "of two that fit, none (never the first in order)");
        cat.set_reference_tracks(record, "musicbrainz", &bonus).unwrap();
        work_out_in(&cat, record, &tracks).unwrap();
        assert_eq!(counting(), None);
        cat.set_reference_tracks(record, "bandcamp", &bonus).unwrap();
        work_out_in(&cat, record, &tracks).unwrap();
        assert_eq!(counting(), None, "none fits: none counts");
        chose(&cat, record, &album, &Choose { counting: Some(Some("discogs".into())), ..Choose::default() }, &tracks).unwrap();
        cat.set_reference_tracks(record, "musicbrainz", &fits).unwrap();
        work_out_in(&cat, record, &tracks).unwrap();
        assert_eq!(counting().as_deref(), Some("discogs"), "chosen by hand, whatever arrives");
    }

    /// R19 (R7's rest): with no files to hold its lists against, a had record (not served now) counts nothing new, and a record not
    /// had counts its lists in the design's order (C51a's rule): one rule for a list read, a match kept and Discogs' facts.
    #[test]
    fn with_no_files_a_had_record_counts_nothing_and_one_not_had_counts_in_order() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let (had, not_had) = (cat.record_for_tests("Signal", 1), cat.record_for_tests("Lamplight", 0));
        for record in [had, not_had] {
            cat.set_reference_tracks(record, "bandcamp", &list(&[("Lamplight", Some(200_000))])).unwrap();
            cat.set_reference_tracks(record, "discogs", &list(&[("Lamplight", Some(200_000))])).unwrap();
        }
        assert_eq!(work_out_in(&cat, had, &[]).unwrap(), None);
        assert_eq!(cat.record(had).unwrap().unwrap().counting, None);
        assert_eq!(work_out_in(&cat, not_had, &[]).unwrap(), None, "VR10, changed by design: the order says who is asked first, nothing counts");
    }

    /// A record waiting for a list, its release its own, and a list of `titles` for it.
    fn waiting(cat: &Catalogue, title: &str, release: &str) -> i64 {
        let record = cat.record_for_tests(title, 1);
        assert!(cat.set_reference(&ids::record(record), &Ref::new("musicbrainz", "release", release), "search").unwrap());
        cat.wait_for_list_for_tests(record, release);
        record
    }

    fn files_none() -> Arc<dyn Fn(i64) -> Result<Vec<Listed>> + Send + Sync> {
        Arc::new(|_| Ok(Vec::new()))
    }

    /// R7 (N3): a list read for a record with no files to hold it against (not served now) is kept, and nothing counts by it:
    /// the record waits no more, and is on Health's item.
    #[tokio::test]
    async fn a_list_read_with_no_files_counts_nothing() {
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = waiting(&cat, "Signal", "r7");
        let read = |_| async { Ok(Some(list(&[("Signal", Some(180_000))]))) };
        assert_eq!(read_lists(&cat, files_none(), read, 10).await.unwrap(), 1);
        assert_eq!(cat.record(record).unwrap().unwrap().counting, None, "no files, no count");
        assert_eq!(cat.reference_tracks(record).unwrap().len(), 1, "the list kept");
        assert!(cat.lists_to_read(10).unwrap().is_empty());
        // RI.1, changed by the plan (HS01): References missing lists had records alone, and one with no file is not had.
        assert!(!cat.references_missing_for_tests().contains(&record), "not had: no Health item");
    }

    /// R7 (N4): a release whose question always fails lets the rest through: the others are read in the same pass, and it is
    /// let go of after its tries, onto Health's item; MusicBrainz refusing it (a 4xx, `lists_pass`) lets it go at once.
    #[tokio::test]
    async fn a_release_that_always_fails_lets_the_rest_through() {
        // MusicBrainz switched off makes any failure "out of reach" (`out_of_reach`): the switches as they are by default, under
        // the one test lock, or a test switching it off meanwhile stops this pass at its first failure.
        let _state = super::TestState::set().await;
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let (broken, fine) = (waiting(&cat, "Broken", "r1"), waiting(&cat, "Signal", "r2"));
        // RI.1, changed by the plan (HS01): Health lists had records alone, so Broken holds its file too.
        cat.db_for_tests().execute("INSERT INTO files (folder, rel, size, mtime, track, duration_ms) SELECT 0, 'broken/01.flac', 1, 1, id, 180000 FROM tracks WHERE record = ?1", [broken]).unwrap();
        // Its file as the catalogue holds it (changed by design, VR10 and RI.1's clause: the list is held against the record's own
        // files, no longer kept off the item by a count worked out).
        cat.db_for_tests().execute("INSERT INTO files (folder, rel, size, mtime, track, duration_ms) SELECT 0, 'signal/01.flac', 1, 1, id, 180000 FROM tracks WHERE record = ?1", [fine]).unwrap();
        cat.db_for_tests().execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, 'signal/01.flac', 0, 'title', 'title', 'Signal')", []).unwrap();
        let files: Arc<dyn Fn(i64) -> Result<Vec<Listed>> + Send + Sync> = Arc::new(|_| Ok(files(&[("Signal", 180_000)])));
        let read = |release: String| async move { if release == "r1" { anyhow::bail!("not understood") } else { Ok(Some(list(&[("Signal", Some(180_000))]))) } };
        assert_eq!(read_lists(&cat, files.clone(), read, 10).await.unwrap(), 1, "the other read in the same pass");
        assert_eq!(cat.record(fine).unwrap().unwrap().counting, None, "VR10, changed by design: its list kept, nothing counted");
        assert_eq!(cat.reference_tracks(fine).unwrap().len(), 1, "its list kept");
        assert_eq!(cat.lists_to_read(10).unwrap(), [(broken, "r1".to_string())], "tried again later");
        for _ in 1..LIST_TRIES {
            read_lists(&cat, files.clone(), read, 10).await.unwrap();
        }
        assert!(cat.lists_to_read(10).unwrap().is_empty(), "let go of after its tries");
        assert_eq!(cat.references_missing_for_tests(), [broken], "RI.1: its guess keeps no list, so no reference yet");
    }

    /// A server of the test's own answering every question with `status`: what MusicBrainz busy, down or limiting its rate is to
    /// a reader, as `error_for_status` gives it.
    async fn serving(status: u16) -> String {
        let app = axum::Router::new().fallback(move || async move { axum::http::StatusCode::from_u16(status).unwrap() });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/ws/2/release/r1", listener.local_addr().unwrap());
        cratarr_core::run::spawn(async move { axum::serve(listener, app).await.unwrap() });
        url
    }

    /// The error a reader meets asking `url`.
    async fn asked(url: String) -> anyhow::Error {
        reqwest::get(url).await.unwrap().error_for_status().unwrap_err().into()
    }

    /// R15 (F4): MusicBrainz busy or down (a 5xx) or limiting its rate (a 429) is out of reach, never the release's own failure:
    /// each pass stops at it, and no record waiting for a list is counted against or let go of, however many passes it lasts.
    #[tokio::test]
    async fn a_musicbrainz_outage_lets_no_record_go() {
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let mut waits = vec![waiting(&cat, "Signal", "r1"), waiting(&cat, "Lamplight", "r2")];
        waits.sort();
        for status in [503, 502, 429] {
            let url = serving(status).await;
            let read = |_| {
                let url = url.clone();
                async move { Err(asked(url).await) }
            };
            for _ in 0..=LIST_TRIES {
                assert_eq!(read_lists(&cat, files_none(), read, 10).await.unwrap(), 0);
            }
            let mut left: Vec<i64> = cat.lists_to_read(10).unwrap().into_iter().map(|(r, _)| r).collect();
            left.sort();
            assert_eq!(left, waits, "{status}: both still wait");
        }
        assert!(cat.references_missing_for_tests().is_empty(), "none on Health's item (RI.1, changed by the plan: none had)");
    }

    /// TN.13 (OQ-T1 (a)): MusicBrainz held a minute (its 503 saying `Retry-After: 60`), 43 records waiting for their lists, none tried
    /// yet (production's shape). The lists pass, a background asker, is refused at its first question at once, and stops there: every
    /// `tries` still 0, no record let go to Health's item, nothing counted (the class: a pause is out of reach). After the deadline it
    /// goes on and reads them all.
    #[tokio::test(start_paused = true)]
    async fn a_paused_musicbrainz_counts_no_try_against_a_list() {
        use cratarr_outside::{app::turn::class, app::turn::MUSICBRAINZ, app::turn::Turn};
        use cratarr_domain::failures::Failure;
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let mut waits: Vec<i64> = (0..43).map(|n| waiting(&cat, &format!("Record {n}"), &format!("r{n}"))).collect();
        waits.sort();
        let tries = |cat: &Catalogue| -> (i64, i64) { cat.db_for_tests().query_row("SELECT COUNT(*), COALESCE(SUM(tries), 0) FROM lists_to_read", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap() };
        let turn = Arc::new(Turn::new(MUSICBRAINZ));
        turn.heard(true, Some(std::time::Duration::from_secs(60)));
        let until = turn.paused_until().unwrap();
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let refused = Arc::new(std::sync::Mutex::new(Vec::new()));
        let read = |_release: String| {
            let (turn, asked, refused) = (turn.clone(), asked.clone(), refused.clone());
            async move {
                // As `lists_pass` asks: behind a page's, within the background asker's patience.
                if let Err(p) = turn.take_within(true, cratarr_outside::app::musicbrainz::PATIENCE).await {
                    refused.lock().unwrap().push(tokio::time::Instant::now());
                    return Err(anyhow::Error::from(p));
                }
                asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(Some(list(&[("Signal", Some(180_000))])))
            }
        };
        let before = tokio::time::Instant::now();
        assert_eq!(read_lists(&cat, files_none(), read, 100).await.unwrap(), 0, "stopped at its first question");
        assert_eq!(tokio::time::Instant::now() - before, std::time::Duration::ZERO, "told at once, never held");
        assert_eq!(refused.lock().unwrap().len(), 1, "one question, refused");
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0, "nothing asked while held");
        assert_eq!(tries(&cat), (43, 0), "every record still waits, every try still 0");
        assert!(cat.references_missing_for_tests().is_empty(), "none on Health's item (RI.1, changed by the plan: none had)");
        let e = anyhow::Error::from(turn.paused());
        assert!(matches!(class(&e), Failure::Paused { until: u } if u == until) && out_of_reach(&e), "a pause is out of reach");
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        assert_eq!(read_lists(&cat, files_none(), read, 100).await.unwrap(), 43, "after the deadline it goes on");
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 43);
        assert_eq!(tries(&cat), (0, 0));
    }

    /// R23 (N13): a 401 or 403 from MusicBrainz, or a proxy in front of it, is out of reach, not "no such release": no record waiting
    /// for a list is let go of, however many passes it lasts; a 404 or a 400 is that answer.
    #[tokio::test]
    async fn a_forbidden_answer_lets_no_record_go() {
        for status in [403, 401] {
            assert!(!no_such(&asked(serving(status).await).await), "{status}");
        }
        assert!(no_such(&asked(serving(404).await).await) && no_such(&asked(serving(400).await).await));
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let mut waits = vec![waiting(&cat, "Signal", "r1"), waiting(&cat, "Lamplight", "r2")];
        waits.sort();
        let url = serving(403).await;
        let read = |_| {
            let url = url.clone();
            async move { Err(asked(url).await) }
        };
        for _ in 0..=LIST_TRIES {
            read_lists(&cat, files_none(), read, 10).await.unwrap();
        }
        let mut left: Vec<i64> = cat.lists_to_read(10).unwrap().into_iter().map(|(r, _)| r).collect();
        left.sort();
        assert_eq!(left, waits);
    }

    /// R23 (N16): with MusicBrainz switched off, a record not had is judged by its next list in the order; one MusicBrainz alone
    /// counts is out of reach until it is on again, nothing said against it.
    #[tokio::test]
    async fn with_musicbrainz_off_a_record_is_judged_by_its_next_list() {
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let both = wanted(&cat, "Night Walks", &[("musicbrainz", "release", "r5"), ("discogs", "release", "2000005")]);
        let off = |r: Ref| {
            std::future::ready(if r.source == "musicbrainz" { Err(anyhow::Error::from(SwitchedOff("MusicBrainz"))) } else { Ok(Some((list(&[("Lamplight", Some(200_000))]), None, Default::default()))) })
        };
        assert_eq!(tracklist(&cat, both, off).await.unwrap().unwrap().timed.unwrap().0, "discogs");
        let alone = wanted(&cat, "Undated", &[("musicbrainz", "release", "r6")]);
        assert!(tracklist(&cat, alone, off).await.unwrap_err().is::<SwitchedOff>());
    }

    /// R33 (N17, the owner's): a list without its tracks' lengths judges no Soulseek folder by itself: kept, and counting where
    /// nothing counts, it gives way to the next list in the design's order that has them, and stands beside it as the fallback.
    #[tokio::test]
    async fn a_list_without_lengths_gives_way_to_the_next_with_them() {
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = wanted(&cat, "Night Walks", &[("discogs", "release", "2000007"), ("bandcamp", "album", "https://kitetheory.bandcamp.com/album/night-walks")]);
        let read = |r: Ref| std::future::ready(Ok(Some((list(&[("Lamplight", if r.source == "discogs" { None } else { Some(200_000) })]), None, Default::default()))));
        let first = tracklist(&cat, record, read).await.unwrap().unwrap();
        assert_eq!((first.timed.map(|(s, _)| s), first.untimed.map(|(s, _)| s)), (Some("bandcamp".to_string()), Some("discogs".to_string())));
        assert_eq!(cat.record(record).unwrap().unwrap().counting, None, "VR10, changed by design: nothing is counted, by order or by agreement");
        let nothing = |_| std::future::ready(Err::<Option<Read>, _>(anyhow::anyhow!("nothing is read again")));
        let again = tracklist(&cat, record, nothing).await.unwrap().unwrap();
        assert_eq!(again.timed.map(|(s, _)| s).as_deref(), Some("bandcamp"), "both kept: the counted list first, then the next");
    }

    /// X3: with Discogs switched off, a Discogs reference is passed over as MusicBrainz's is: nothing is asked of Discogs.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn with_discogs_off_a_record_is_judged_by_its_next_list() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
        let read = read_reference(crate::app::discogs::Discogs::anonymous(), Ref::new("discogs", "release", "2000009"), cratarr_outside::app::outside::By::for_tests()).await;
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
        assert!(read.unwrap_err().is::<SwitchedOff>());
    }

    /// Y12: with Bandcamp switched off, a record counted by Bandcamp's list (the GROUCH kind) is judged by its next list, its count
    /// kept: Bandcamp's reference says it is switched off, and nothing is asked of Bandcamp.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn with_bandcamp_off_a_record_is_judged_by_its_next_list() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = wanted(&cat, "Further", &[("bandcamp", "album", "https://grouch.bandcamp.com/album/further"), ("discogs", "release", "2000011")]);
        // VR10: a count is a hand's pick alone (the fixture's worked-out count, changed by design).
        cat.set_counting(record, Some("bandcamp"), true).unwrap();
        let read = |r: Ref| async move { if r.source == "bandcamp" { read_reference(crate::app::discogs::Discogs::anonymous(), r, cratarr_outside::app::outside::By::for_tests()).await } else { Ok(Some((list(&[("Lamplight", Some(200_000))]), None, Default::default()))) } };
        let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, false);
        let judged = tracklist(&cat, record, read).await;
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, was);
        assert_eq!(judged.unwrap().unwrap().timed.map(|(s, _)| s).as_deref(), Some("discogs"));
        assert_eq!(cat.record(record).unwrap().unwrap().counting.as_deref(), Some("bandcamp"), "its count kept");
    }

    /// R15 (F4): a release MusicBrainz says it will not give (a 404) has no list, at once; its rate limit (a 429) is no such answer.
    #[tokio::test]
    async fn a_musicbrainz_rate_limit_is_no_answer_about_a_release() {
        assert!(no_such(&asked(serving(404).await).await));
        assert!(!no_such(&asked(serving(429).await).await));
        assert!(!no_such(&asked(serving(503).await).await));
    }

    /// R7 (N4), changed by the plan (HS01 RI.1's al-407): a had record waiting for its guessed match's list keeps no list, so it is
    /// on Health's item, "No reference yet", with MusicBrainz on and off alike: the switch never keeps it off.
    #[test]
    fn with_musicbrainz_off_waiting_records_are_on_health() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let record = waiting(&cat, "Signal", "r7");
        cat.db_for_tests().execute("INSERT INTO files (folder, rel, size, mtime, track, duration_ms) SELECT 0, 'signal/01.flac', 1, 1, id, 180000 FROM tracks WHERE record = ?1", [record]).unwrap();
        assert_eq!(cat.references_missing_for_tests(), [record], "it is on the item while it waits");
    }

    /// A record not had, of `title`, holding these references (`link`).
    pub fn wanted(cat: &Catalogue, title: &str, refs: &[(&str, &str, &str)]) -> i64 {
        let record = cat.record_for_tests(title, 0);
        for (source, kind, value) in refs {
            assert!(cat.set_reference(&ids::record(record), &Ref::new(source, kind, value), "link").unwrap());
        }
        record
    }

    /// A reader answering each reference by its source: a list of `titles` for those named, the rest as `other` says; it
    /// counts what it was asked.
    pub fn reader(lists: &'static [(&'static str, &'static [&'static str])], asked: Arc<std::sync::Mutex<Vec<String>>>, other: fn() -> Result<Option<Read>>) -> impl Fn(Ref) -> std::future::Ready<Result<Option<Read>>> {
        move |r: Ref| {
            asked.lock().unwrap().push(format!("{}:{}", r.source, r.kind));
            let answer = match lists.iter().find(|(s, _)| *s == r.source) {
                Some((_, titles)) => Ok(Some((list(&titles.iter().map(|t| (*t, Some(200_000))).collect::<Vec<_>>()), None, Default::default()))),
                None => other(),
            };
            std::future::ready(answer)
        }
    }

    /// R25 (N6): the release a release group's list was read from is kept as the record's reference, as found (`search`), so the
    /// record knows which edition its list is.
    #[tokio::test]
    async fn a_groups_release_read_is_kept_as_a_reference() {
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = wanted(&cat, "Signal", &[("musicbrainz", "release-group", "00000000-0000-4000-8000-000000000190")]);
        let release = "00000000-0000-4000-8000-000000000191";
        let read = |_| std::future::ready(Ok(Some((list(&[("Signal", Some(200_000))]), Some(Ref::new("musicbrainz", "release", release)), Default::default()))));
        tracklist(&cat, record, read).await.unwrap().unwrap();
        let refs = cat.references_of(&ids::record(record)).unwrap();
        // VR8 (H1), changed by design: a release read through a group that is no guess is `group`, never a search's guess.
        assert!(refs.iter().any(|(r, row)| (r.kind.as_str(), r.value.as_str(), row.how.as_str()) == ("release", release, "group")), "{refs:?}");
    }

    /// C51a: a record's counting list is read once and kept: asked again, the kept list answers and nothing is read.
    #[tokio::test]
    async fn tracklist_reads_once_and_keeps() {
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = wanted(&cat, "Signal", &[("musicbrainz", "release", "r7")]);
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let read = reader(&[("musicbrainz", &["Signal"])], asked.clone(), || Ok(None));
        let (source, first) = tracklist(&cat, record, &read).await.unwrap().unwrap().timed.unwrap();
        let (_, again) = tracklist(&cat, record, &read).await.unwrap().unwrap().timed.unwrap();
        assert_eq!((source.as_str(), first.len(), again), ("musicbrainz", 1, first.clone()));
        assert_eq!(asked.lock().unwrap().len(), 1, "read once");
        assert_eq!(cat.reference_tracks(record).unwrap(), [("musicbrainz".to_string(), first)], "kept");
    }

    /// C51a: the list that counts is the counting source's: a record counted by Discogs reads Discogs', though MusicBrainz is
    /// first in the order.
    #[tokio::test]
    async fn tracklist_follows_counting() {
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = wanted(&cat, "Two Rooms", &[("musicbrainz", "release", "r2"), ("discogs", "release", "2000002")]);
        cat.set_counting(record, Some("discogs"), true).unwrap();
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let read = reader(&[("musicbrainz", &["Hall"]), ("discogs", &["Hall", "Stair"])], asked.clone(), || Ok(None));
        let (source, list) = tracklist(&cat, record, &read).await.unwrap().unwrap().timed.unwrap();
        assert_eq!((source.as_str(), list.len()), ("discogs", 2));
        assert_eq!(*asked.lock().unwrap(), ["discogs:release"]);
    }

    /// D18 (C54): the References panel works on a record not had. It is read with its names from the catalogue, its list as found
    /// (no files to hold it against). A link pasted on it is its hand reference and counts, the list kept from another reference
    /// let go of, so Search now (`tracklist`) reads what was pasted; "Use this" the same.
    #[tokio::test]
    async fn the_references_panel_works_on_a_record_not_had() {
        let served = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        served.attach_catalogue(Arc::new(Catalogue::open(None, Vec::new()).unwrap()));
        let cat = served.catalogue().clone();
        let record = wanted(&cat, "Night Walks", &[("musicbrainz", "release-group", "00000000-0000-4000-8000-000000000192"), ("discogs", "release", "2000010")]);
        let album = ids::record(record);
        cat.set_reference_tracks(record, "musicbrainz", &list(&[("Lamplight", Some(200_000)), ("Bonus", Some(90_000))])).unwrap();
        let k = kept(&served, &album, record).unwrap();
        assert_eq!((k.title.as_str(), k.artist.as_str()), ("Night Walks", "Glass Harbour"));
        let mb = &sources(&k, None)[0];
        assert_eq!((mb.state, mb.said.as_str(), mb.tracks), (Standing::Found, "2 tracks", Some(2)), "no files to hold it against");
        let release = "00000000-0000-4000-8000-000000000193";
        choose_in(&served, &album, record, &Choose { link: Some(format!("https://musicbrainz.org/release/{release}")), ..Choose::default() }).unwrap();
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let read = {
            let asked = asked.clone();
            move |r: Ref| {
                asked.lock().unwrap().push(format!("{}:{}", r.kind, r.value));
                std::future::ready(Ok(Some((list(&[("Lamplight", Some(200_000))]), None, Default::default()))))
            }
        };
        let (source, pasted) = tracklist(&cat, record, &read).await.unwrap().unwrap().timed.unwrap();
        assert_eq!((source.as_str(), pasted.len()), ("musicbrainz", 1), "the pasted release's list, not the one kept before");
        assert_eq!(*asked.lock().unwrap(), [format!("release:{release}")]);
        asked.lock().unwrap().clear();
        choose_in(&served, &album, record, &Choose { counting: Some(Some("discogs".into())), ..Choose::default() }).unwrap();
        assert_eq!(tracklist(&cat, record, &read).await.unwrap().unwrap().timed.unwrap().0, "discogs", "Use this");
        assert_eq!(*asked.lock().unwrap(), ["release:2000010"]);
    }

    /// CN4: a read of a Bandcamp page keeps how many of its tracks Bandcamp lets be heard, on the page (`bandcamp_pages`, written by
    /// the one album reader): what every Play row of it is offered by, with no read when it is shown (decision 0109). Changed by
    /// design: a fact on its record before.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_bandcamp_page_read_keeps_how_many_of_its_tracks_can_be_heard() {
        let _state = super::TestState::set().await;
        let served = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        served.attach_catalogue(Arc::new(Catalogue::open(None, Vec::new()).unwrap()));
        let fake = cratarr_outside::app::fake::Fake::new(Arc::new(|_: &cratarr_outside::app::fake::Asked| Some((404, String::new()))));
        assert!(served.attach_outside(cratarr_outside::app::outside::Outside::faked(fake)));
        let by = cratarr_outside::app::outside::By::job(&served.outside(), &cratarr_core::run::job::Job::for_tests());
        const PAGE: &str = "https://gardens.bandcamp.com/album/in-a-garden";
        let cat = served.catalogue().clone();
        let record = wanted(&cat, "In A Garden", &[("bandcamp", "album", PAGE)]);
        let track = |n: u32, stream: Option<&str>| cratarr_outside::bandcamp::Track { n, title: format!("Part {n}"), artist: None, duration_secs: Some(200.0), stream: stream.map(str::to_string), page: None };
        let album = |tracks| cratarr_outside::bandcamp::Album {
            url: PAGE.into(),
            title: "In A Garden".into(),
            artist: "Gardens".into(),
            cover: None,
            tracks,
            released: None,
            label: None,
            account: None,
            about: None,
            credits: None,
            tags: Vec::new(),
        };
        let _ = record;
        let silent = || cat.silent_bandcamp_pages([PAGE]).unwrap().len() == 1;
        let read = read_reference_kept(Some(served.clone()), by);
        cratarr_outside::bandcamp::Bandcamp::get().keep(album(vec![track(1, None), track(2, None)]));
        read(Ref::new("bandcamp", "album", PAGE)).await.unwrap().expect("its list");
        assert!(silent(), "none to hear");
        cratarr_outside::bandcamp::Bandcamp::get().keep(album(vec![track(1, Some("https://t4.bcbits.com/stream/a")), track(2, None)]));
        read(Ref::new("bandcamp", "album", PAGE)).await.unwrap().expect("its list");
        assert!(!silent(), "read again: one to hear");
    }

    /// C51a: a record not had counts its first reference in the design's order whose list answers: MusicBrainz before Discogs
    /// before Bandcamp; one answering nothing (no such release) gives way to the next. That source counts from then on.
    #[tokio::test]
    async fn a_record_not_had_counts_its_first_reference_in_order() {
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let all = wanted(&cat, "Night Walks", &[("bandcamp", "album", "https://kitetheory.bandcamp.com/album/night-walks"), ("discogs", "release", "2000003"), ("musicbrainz", "release", "r3")]);
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let every = reader(&[("musicbrainz", &["Lamplight"]), ("discogs", &["Lamplight"]), ("bandcamp", &["Lamplight"])], asked.clone(), || Ok(None));
        assert_eq!(tracklist(&cat, all, &every).await.unwrap().unwrap().timed.unwrap().0, "musicbrainz");
        assert_eq!(cat.record(all).unwrap().unwrap().counting, None, "VR10, changed by design: the order says who is asked first, nothing counts");
        let gone = wanted(&cat, "Undated", &[("bandcamp", "album", "https://kitetheory.bandcamp.com/album/undated"), ("musicbrainz", "release", "r4")]);
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mb_gone = reader(&[("bandcamp", &["Morning"])], asked.clone(), || Ok(None));
        assert_eq!(tracklist(&cat, gone, &mb_gone).await.unwrap().unwrap().timed.unwrap().0, "bandcamp", "MusicBrainz has no such release: the next");
        assert_eq!(*asked.lock().unwrap(), ["musicbrainz:release", "bandcamp:album"]);
    }

    /// C51a, the owner's rule: a record with files where no list agrees counts nothing, and nothing is read for it, until an
    /// administrator picks a list. Its own lists are not tried in order: that is a record not had's way alone.
    #[tokio::test]
    async fn a_record_with_files_where_nothing_agrees_counts_nothing() {
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = cat.record_for_tests("Tide Tables", 2);
        assert!(cat.set_reference(&ids::record(record), &Ref::new("musicbrainz", "release", "r1"), "files").unwrap());
        cat.set_reference_tracks(record, "musicbrainz", &list(&[("Other", Some(1_000)), ("Neap", Some(180_000))])).unwrap();
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let read = reader(&[("musicbrainz", &["Slack Water", "Neap"])], asked.clone(), || Ok(None));
        assert_eq!(tracklist(&cat, record, &read).await.unwrap(), Err("No list counts until one is chosen".to_string()));
        assert!(asked.lock().unwrap().is_empty(), "nothing read");
        assert_eq!(cat.record(record).unwrap().unwrap().counting, None);
    }

    /// C51a, R23 (N3): Bandcamp's bot check where Bandcamp is the only reference is Bandcamp out of reach, nothing said against the
    /// record: asked again later; with no reference at all, no list, and why in few words; nothing counts.
    #[tokio::test]
    async fn a_record_with_only_bandcamp_behind_its_check_has_no_list() {
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = wanted(&cat, "After Hours", &[("bandcamp", "album", "https://paperlantern.bandcamp.com/album/after-hours")]);
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let checked = reader(&[], asked, || Err(anyhow::Error::from(cratarr_outside::bandcamp::NotRead)));
        assert!(cratarr_outside::bandcamp::not_read(&tracklist(&cat, record, &checked).await.unwrap_err()));
        let none = wanted(&cat, "Quiet Lanes", &[]);
        assert_eq!(tracklist(&cat, none, &checked).await.unwrap(), Err("No list to judge by".to_string()));
        assert_eq!(cat.record(record).unwrap().unwrap().counting, None);
    }

    /// Health's item: what 0.16 left off it stays off, in one query. A guess confirmed and checked by hand, the record's.
    #[test]
    fn a_record_no_reference_speaks_for_is_healths() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let [(alone, _), (counted, _), (checked, _), (_, named_id), (pasted, pasted_id), (guessed, guessed_id)] =
            ["Alone", "Counted", "Checked", "Named", "Pasted", "Guessed"].map(|t| had(&cat, t, 1));
        // VR10: a count is a hand's pick alone (the fixture's worked-out count, changed by design).
        cat.set_counting(counted, Some("musicbrainz"), true).unwrap();
        let none = Choose { by_hand: Some(true), ..Choose::default() };
        assert!(chose(&cat, checked, &ids::record(checked), &none, &[]).unwrap(), "checked now");
        assert!(!chose(&cat, checked, &ids::record(checked), &none, &[]).unwrap(), "and not again");
        cat.set_reference(&named_id, &Ref::new("musicbrainz", "release", "00000000-0000-4000-8000-000000000001"), "files").unwrap();
        cat.set_reference(&pasted_id, &Ref::new("bandcamp", "album", "https://glassharbour.bandcamp.com/album/x"), "hand").unwrap();
        cat.set_reference(&guessed_id, &Ref::new("musicbrainz", "release", "00000000-0000-4000-8000-000000000002"), "search").unwrap();
        cat.set_reference(&guessed_id, &Ref::new("musicbrainz", "release-group", "00000000-0000-4000-8000-000000000102"), "files").unwrap();
        // AC10: That's it makes the source's guess a hand's reference; the files' row is the files' still.
        assert_eq!(cat.confirm_reference(&guessed_id, "musicbrainz").unwrap(), 1);
        assert!(cat.references_of(&guessed_id).unwrap().iter().all(|(_, row)| row.how != "search"));
        had(&cat, "Not Had", 0);
        // Each had: a present file of its track (RI.1 lists had records alone).
        cat.db_for_tests().execute("INSERT INTO files (folder, rel, size, mtime, track, duration_ms) SELECT 0, 'r' || record || '/01.flac', 1, 1, id, 180000 FROM tracks", []).unwrap();
        // RI.1, changed by the plan (HS01; VR11, VR15): a pick with no list, and a pasted page with no list kept, agree with nothing.
        assert_eq!(cat.references_missing_for_tests(), [alone, counted, pasted, guessed], "only a list that agrees, the files' release or the hand's check keep one off");
    }

    /// DC1a part 2's read (found by lane D, 2026-11-22; LOOKUPS: lookups are jobs): a record's read is a job, never cut by a page's
    /// limit. A record not had, opened: its one source answers after 1.5 s, past what a page's read was cut at in tests (1 s;
    /// 300 s in production) and within the turn's patience (10 s a question). Its list is kept, the read ended, and its source is
    /// never said unanswered. Never a job's read cut by how long a page would wait. Red first: the job's reads carried the page's
    /// `PAGE_READ_AT_MOST` and said the source unanswered.
    #[tokio::test]
    async fn a_records_read_job_is_never_cut_by_a_pages_limit() {
        let _state = TestState::set().await;
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = wanted(&cat, "Late Answer", &[("musicbrainz", "release", "00000000-0000-4000-8000-000000000a15")]);
        let late = |_: Ref| async {
            tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
            Ok::<Option<Read>, anyhow::Error>(Some((list(&[("Late One", Some(200_000)), ("Late Two", Some(210_000))]), None, ReadMore::default())))
        };
        let now = now_secs();
        assert!(matches!(read_at_open(&cat, &cratarr_outside::app::outside::Outside::for_tests(), record, now, late).await, PageList::Looking(_)), "begun as a job, the open waiting on nothing");
        page_read_settled(&cat, record).await;
        let kept: Vec<usize> = cat.lists_kept(record).unwrap().iter().map(|l| l.tracks.len()).collect();
        assert_eq!(kept, [2], "its list kept: the job waited for its source");
        let said = match page_read_now(&cat, &cratarr_outside::app::outside::Outside::for_tests(), record, now) {
            Some(PageList::Said(said)) => said.iter().map(|s| s.said).collect(),
            _ => Vec::new(),
        };
        assert!(!said.contains(&"unanswered"), "never said unanswered: {said:?}");
    }

    /// F1.9's other half, kept with the cut gone (2026-11-22): a read never hangs. A source that never answers is
    /// bounded by its own client: MusicBrainz (the App's fake, silenced: as a server that takes the connection and never answers) is said unanswered once its
    /// client's 20 s are out, and the record's read job ends. Never a read left running for good. A guard, not red first (it held
    /// before the cut went, then by the page's limit).
    #[tokio::test]
    async fn a_source_that_never_answers_ends_unanswered_by_its_own_client() {
        let _state = TestState::set().await;
        // The App's fake (G4): MusicBrainz silent, each question ended as its client's timeout ends one a server never answers.
        let fake = cratarr_outside::app::fake::Fake::new(Arc::new(|_: &cratarr_outside::app::fake::Asked| Some((404, String::new()))));
        fake.silence("musicbrainz");
        let by = cratarr_outside::app::outside::By::faked(&fake);
        let reading = by.clone();
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        let record = wanted(&cat, "Never Answered", &[("musicbrainz", "release", "00000000-0000-4000-8000-000000000a16")]);
        let (now, started) = (now_secs(), std::time::Instant::now());
        assert!(matches!(read_at_open(&cat, by.outside(), record, now, move |r| read_reference(crate::app::discogs::Discogs::anonymous(), r, reading.clone())).await, PageList::Looking(_)));
        for _ in 0..6_000 {
            if page_read_of(&cat, record) != Some(true) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_ne!(page_read_of(&cat, record), Some(true), "the job ended: never left being read");
        assert!(started.elapsed() >= std::time::Duration::from_secs(20), "ended by the client's timeout, no sooner: {:?}", started.elapsed());
        let said: Vec<(&str, &str)> = match page_read_now(&cat, by.outside(), record, now + 60) {
            Some(PageList::Said(said)) => said.iter().map(|s| (s.source, s.said)).collect(),
            _ => Vec::new(),
        };
        assert_eq!(said, [("musicbrainz", "unanswered")], "said unanswered");
        assert!(fake.count("musicbrainz") >= 1, "MusicBrainz asked");
    }

    /// A release of a group's browse: its id, status, tracks' count and the pages it links.
    #[cfg(test)] // the fake MusicBrainz is this crate's own tests', not test-support's
    fn browsed(id: &str, status: &str, tracks: u64, links: &[&str]) -> serde_json::Value {
        let relations: Vec<serde_json::Value> = links.iter().map(|u| serde_json::json!({ "type": "purchase for download", "target-type": "url", "url": { "resource": u } })).collect();
        serde_json::json!({ "id": id, "status": status, "media": [{ "position": 1, "track-count": tracks }], "relations": relations })
    }

    /// A fake MusicBrainz knowing a release group's browse (`group`) and its releases by id: the App's fake (G4), asked by the `By`
    /// given back; every question it is asked kept (its path and query).
    #[cfg(test)]
    async fn group_musicbrainz(group: &str, browse: serde_json::Value, releases: Vec<(&str, serde_json::Value)>) -> (cratarr_outside::app::outside::By, Arc<std::sync::Mutex<Vec<String>>>) {
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = asked.clone();
        let group = group.to_string();
        let releases: std::collections::HashMap<String, serde_json::Value> = releases.into_iter().map(|(id, v)| (id.to_string(), v)).collect();
        let fake = cratarr_outside::app::fake::Fake::new(Arc::new(move |a: &cratarr_outside::app::fake::Asked| {
            kept.lock().unwrap().push(format!("{}?{}", a.path, a.query));
            Some(match a.path.strip_prefix("/ws/2/release") {
                Some("") if a.query.contains(&format!("release-group={group}")) => (200, browse.to_string()),
                Some(id) => match releases.get(id.trim_start_matches('/')) {
                    Some(v) => (200, v.to_string()),
                    None => (404, String::new()),
                },
                None => (400, String::new()),
            })
        }));
        (cratarr_outside::app::outside::By::faked(&fake), asked)
    }

    /// A MusicBrainz release's answer: two tracks, linking `links`.
    #[cfg(test)] // the fake MusicBrainz is this crate's own tests', not test-support's
    fn release_answer(id: &str, links: &[&str]) -> serde_json::Value {
        let relations: Vec<serde_json::Value> = links.iter().map(|u| serde_json::json!({ "type": "purchase for download", "target-type": "url", "url": { "resource": u } })).collect();
        let track = |n: u32, title: &str| serde_json::json!({ "position": n, "number": n.to_string(), "title": title, "length": 200_000 + n * 1_000, "recording": { "id": format!("r{n}"), "title": title, "length": 200_000 + n * 1_000 } });
        serde_json::json!({ "id": id, "title": "Late Set", "date": "1998", "media": [{ "position": 1, "format": "CD", "tracks": [track(1, "Dawn"), track(2, "Tide")] }], "relations": relations })
    }

    #[cfg(test)]
    const GROUP: &str = "00000000-0000-4000-8000-0000000bc001";
    #[cfg(test)]
    const CD: &str = "00000000-0000-4000-8000-0000000bc0cd";
    #[cfg(test)]
    const DIGITAL: &str = "00000000-0000-4000-8000-0000000bc0d1";

    /// BCRG.1, BCRG.3: a record's MusicBrainz release group read, no release held: its list from the first official release with tracks
    /// (the CD, linking nothing), and the Bandcamp page the group's digital release links, found in the same browse. MusicBrainz is
    /// asked twice: the group's browse with its releases' links, one page of it, and the CD. A group none of whose releases links one:
    /// no Bandcamp page, the same two questions. Never a third question for the links, a second page of the browse, nor Bandcamp asked.
    #[tokio::test]
    async fn a_release_groups_bandcamp_page_is_found_on_another_of_its_releases() {
        let _state = TestState::set().await;
        let page = "https://artist.bandcamp.com/album/late-set";
        for (digital_links, found) in [(vec![page], Some(page)), (Vec::new(), None)] {
            let browse = serde_json::json!({ "release-count": 2, "releases": [browsed(CD, "Official", 2, &[]), browsed(DIGITAL, "Official", 2, &digital_links)] });
            let (by, asked) = group_musicbrainz(GROUP, browse, vec![(CD, release_answer(CD, &[])), (DIGITAL, release_answer(DIGITAL, &digital_links))]).await;
            let (list, release, more) = read_reference(crate::app::discogs::Discogs::anonymous(), Ref::new("musicbrainz", "release-group", GROUP), by).await.unwrap().expect("its list");
            assert_eq!(list.len(), 2, "the CD's list");
            assert_eq!(release, Some(Ref::new("musicbrainz", "release", CD)));
            let pages: Vec<&str> = more.also.iter().filter(|r| r.source == "bandcamp").map(|r| r.value.as_str()).collect();
            assert_eq!(pages, found.into_iter().collect::<Vec<_>>(), "the group's Bandcamp page");
            let asked = asked.lock().unwrap().clone();
            assert_eq!(asked.len(), 2, "the browse and the CD alone: {asked:?}");
            let browse_q = &asked[0];
            assert!(browse_q.starts_with("/ws/2/release?") && browse_q.contains("url-rels") && browse_q.contains("limit=25") && !browse_q.contains("offset"), "one page, with links: {browse_q}");
            assert!(asked[1].starts_with(&format!("/ws/2/release/{CD}")), "{asked:?}");
        }
    }

    /// BCRG.2, as BC-7 rules it (the owner, 2026-12-06), the cases `a_release_groups_bandcamp_page_belongs_to_one_edition` leaves:
    /// one page linked by two releases gives it; the read release's own page, the group's only one, gives it as the group's; an
    /// artist's own page is no album page and never counts.
    #[tokio::test]
    async fn a_groups_bandcamp_page_is_its_releases_one_page_or_none() {
        let _state = TestState::set().await;
        let a = "https://artist.bandcamp.com/album/late-set";
        let root = "https://artist.bandcamp.com/";
        let cases: [(&str, &[&str], &[&str], Option<&str>); 3] = [
            ("one page linked by both releases", &[a], &[a], Some(a)),
            ("the read release's own, the group's only page", &[a], &[], Some(a)),
            ("an artist's own page never counts", &[], &[root], None),
        ];
        for (what, cd, digital, want) in cases {
            let browse = serde_json::json!({ "releases": [browsed(CD, "Official", 2, cd), browsed(DIGITAL, "Official", 2, digital)] });
            let (by, _) = group_musicbrainz(GROUP, browse, vec![(CD, release_answer(CD, cd))]).await;
            let (_, _, more) = read_reference(crate::app::discogs::Discogs::anonymous(), Ref::new("musicbrainz", "release-group", GROUP), by).await.unwrap().expect("its list");
            let pages: Vec<&str> = more.also.iter().filter(|r| r.source == "bandcamp").map(|r| r.value.as_str()).collect();
            assert_eq!(pages, want.into_iter().collect::<Vec<_>>(), "{what}");
        }
    }

    /// BCRG.4: a record holding a MusicBrainz release reads it as today, its own Bandcamp link alone; its group is not browsed.
    #[tokio::test]
    async fn a_held_release_reads_its_own_bandcamp_page_and_browses_no_group() {
        let _state = TestState::set().await;
        let own = "https://label.bandcamp.com/album/late-set";
        let browse = serde_json::json!({ "releases": [browsed(CD, "Official", 2, &[own]), browsed(DIGITAL, "Official", 2, &["https://artist.bandcamp.com/album/late-set"])] });
        let (by, asked) = group_musicbrainz(GROUP, browse, vec![(CD, release_answer(CD, &[own]))]).await;
        let (_, release, more) = read_reference(crate::app::discogs::Discogs::anonymous(), Ref::new("musicbrainz", "release", CD), by).await.unwrap().expect("its list");
        assert_eq!(release, None);
        assert_eq!(more.also.iter().filter(|r| r.source == "bandcamp").map(|r| r.value.as_str()).collect::<Vec<_>>(), [own]);
        let asked = asked.lock().unwrap().clone();
        assert!(asked.len() == 1 && asked[0].starts_with(&format!("/ws/2/release/{CD}")), "the release alone, no browse: {asked:?}");
    }

    /// A fake MusicBrainz with one release group's releases (BC-7): its browse of the group (`/release?release-group=`) lists each
    /// release, official, with tracks, in the order given, and its links only where asked with `url-rels` (as MusicBrainz does);
    /// a release's own question answers it with one track and its links. The App's fake (G4), asked by the `By` given back.
    #[cfg(test)]
    pub(crate) fn editions_musicbrainz(group: &'static str, releases: Vec<(&'static str, Option<&'static str>)>) -> cratarr_outside::app::outside::By {
        let rels = |page: Option<&str>| page.map(|p| vec![serde_json::json!({ "type": "bandcamp", "url": { "resource": p } })]).unwrap_or_default();
        let fake = cratarr_outside::app::fake::Fake::new(Arc::new(move |a: &cratarr_outside::app::fake::Asked| {
            let with_links = a.query.split('&').any(|p| p.starts_with("inc=") && p.contains("url-rels"));
            Some(if a.path == "/ws/2/release" && a.query.contains(&format!("release-group={group}")) {
                let listed: Vec<serde_json::Value> = releases
                    .iter()
                    .map(|(id, page)| {
                        let mut v = serde_json::json!({ "id": id, "status": "Official", "media": [{ "track-count": 1 }] });
                        if with_links {
                            v["relations"] = serde_json::json!(rels(*page));
                        }
                        v
                    })
                    .collect();
                (200, serde_json::json!({ "release-count": listed.len(), "release-offset": 0, "releases": listed }).to_string())
            } else if let Some((id, page)) = releases.iter().find(|(id, _)| a.path == format!("/ws/2/release/{id}")) {
                let release = serde_json::json!({
                    "id": id, "title": "When Can", "artist-credit": [], "release-group": { "id": group },
                    "media": [{ "position": 1, "format": "Digital Media", "tracks": [{ "position": 1, "title": "When Can", "length": 200000, "recording": { "id": "00000000-0000-4000-8000-00000000b7a1" } }] }],
                    "relations": rels(*page)
                });
                (200, release.to_string())
            } else {
                (400, "not a question this fake knows".to_string())
            })
        }));
        cratarr_outside::app::outside::By::faked(&fake)
    }

    /// The Bandcamp pages a read gives a record (its `also`).
    #[cfg(test)]
    fn pages_of(read: Option<Read>) -> Vec<String> {
        read.map(|(_, _, more)| more.also.into_iter().filter(|r| r.source == "bandcamp").map(|r| r.value).collect()).unwrap_or_default()
    }

    /// BC-7 (outside-sources.md): a release group with two releases, the 2024 one linking the deluxe edition's page and listed
    /// first, the 2012 one linking when-can. Each release's read gives its own page; the group's read gives neither (nothing chosen
    /// between two), where today it gave the page of the release it judged by. And a group with one page among its releases gives
    /// it to the group's read, whichever release that read is judged by.
    #[tokio::test]
    async fn a_release_groups_bandcamp_page_belongs_to_one_edition() {
        const GROUP: &str = "00000000-0000-4000-8000-00000000b700";
        const DELUXE_R: &str = "00000000-0000-4000-8000-00000000b724";
        const WHEN_R: &str = "00000000-0000-4000-8000-00000000b712";
        const DELUXE: &str = "https://artist.bandcamp.com/album/when-can-deluxe-edition";
        const WHEN_CAN: &str = "https://artist.bandcamp.com/album/when-can";
        let _state = TestState::set().await;
        let read = |by: &cratarr_outside::app::outside::By, kind: &str, id: &str| read_reference(crate::app::discogs::Discogs::anonymous(), Ref::new("musicbrainz", kind, id), by.clone());
        {
            let by = editions_musicbrainz(GROUP, vec![(DELUXE_R, Some(DELUXE)), (WHEN_R, Some(WHEN_CAN))]);
            assert_eq!(pages_of(read(&by, "release", WHEN_R).await.unwrap()), [WHEN_CAN], "the 2012 release: its own page");
            assert_eq!(pages_of(read(&by, "release", DELUXE_R).await.unwrap()), [DELUXE], "the 2024 release: its own page");
            assert_eq!(pages_of(read(&by, "release-group", GROUP).await.unwrap()), Vec::<String>::new(), "the group: two pages, none chosen");
        }
        {
            const ONE: &str = "https://artist.bandcamp.com/album/x";
            let by = editions_musicbrainz(GROUP, vec![(DELUXE_R, None), (WHEN_R, Some(ONE))]);
            assert_eq!(pages_of(read(&by, "release-group", GROUP).await.unwrap()), [ONE], "the group's one page, though its read is judged by the release listing none");
        }
    }
}
