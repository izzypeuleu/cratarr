//! An arrival's job (SCENARIOS-F53 F53.7, T-F53-7; SCENARIOS-LOOKUPS LK.B1, LK.S1): for an arrival whose record has no sure
//! reference (no item, no release its files name: OQ-F53-1 (a)), MusicBrainz's matching and Discogs' search by its names, each once,
//! as a runner job (Cratarr's, keyed by the record), never by a read (AMENDMENTS 23:55: a GET makes nothing).
//!
//! - **Begun when Cratarr first knows the arrival:** the record pass's build that finds it in an Incoming library (`watch`), placed or
//!   dropped in by hand (T-F53-7).
//! - **What it keeps:** each candidate as the record's reference found by a search (`how` "search", not confirmed: a guess, VR8),
//!   its list where the source gives one, its title and year as that reference's facts; no "certain" label, never `take_reference`,
//!   no count worked out (VR10). A candidate a copy in a main library or own music pairs whole with is a reference at each read
//!   (02:32, C15): nothing stored says so.
//! - **It reads no Bandcamp page** (decision 0109, rule 1; F1): no search, and no list through a link either.
//! - **Each search once:** a mark per record and source, kept, so the row says the searches answered (red only then: T-F53-2).
//! - **A refused search waits its backoff** (the audit of 0.18.8, M2): a source that refused (asked Cratarr to wait, out of reach) is
//!   kept refused with S2.3's backoff, the other source asked all the same; the watch asks it again once its backoff has passed,
//!   with no new build and no restart.

use cratarr_domain::ids::FolderKey;
use std::sync::Arc;

use anyhow::{Context, Result};

use cratarr_records::app::references_door::References;
use cratarr_store::catalogue::identity::Ref;

/// The job's kind: matching's (`runner::kinds`: Activity calls it "Matching").
pub const KIND: &str = super::matching::KIND;
/// A MusicBrainz candidate below this search score is none (0 to 100).
const LEAST_SCORE: i64 = 80;
/// Of what each search finds, how many are read (each a request).
const CANDIDATES: usize = 3;
/// Where a source's search for a record is marked done (the user data's choices, `arrival:searched:<source>:<al-n>`).
const SEARCHED: &str = "arrival:searched:";

fn mark(source: &str, subject: &str) -> String {
    format!("{SEARCHED}{source}:{subject}")
}

/// Where a source's search for the record `subject` refused (MusicBrainz asking Cratarr to wait, out of reach) is kept, with S2.3's
/// backoff (the audit of 0.18.8, M2).
pub fn refusal_key(source: &str, subject: &str) -> String {
    format!("{REFUSED}{source}:{subject}")
}

/// Where an arrival's refusals are kept (`refusal_key`).
const REFUSED: &str = "arrival:";

/// How often the watch asks again the arrivals whose refusal's backoff has passed (S2.3's first backoff).
const AGAIN_EVERY: std::time::Duration = std::time::Duration::from_secs(cratarr_domain::event_reads::BACKOFF_FIRST as u64);

/// Whether `source`'s search of `subject` still waits on its refusal at `now`. Blocking.
fn waits(ud: &cratarr_store::userdata::UserData, subject: &str, source: &str, now: i64) -> bool {
    let kept = ud.refusal(&refusal_key(source, subject)).ok().flatten();
    cratarr_domain::event_reads::waits(kept.map(|(at, times)| cratarr_domain::event_reads::Refused { at, times }), now)
}

/// Whether a search failed because its source refused it (asked Cratarr to wait, out of reach), not an answer. Switched off is no
/// refusal (SCENARIOS-S2.7).
fn refused_by(source: &str, e: &anyhow::Error) -> bool {
    on(source) && matches!(cratarr_outside::app::turn::class(e), cratarr_domain::failures::Failure::Away(_) | cratarr_domain::failures::Failure::Paused { .. })
}

/// Whether the arrival's job asked `source` about the record `subject` (`al-<n>`). Blocking.
pub fn searched(ud: &cratarr_store::userdata::UserData, subject: &str, source: &str) -> bool {
    ud.import_choice(&mark(source, subject)).ok().flatten().is_some()
}

/// Whether the record holds a sure reference: one by its files, a link, a hand, or a guess confirmed (OQ-F53-1 (a)). Blocking.
fn sure(cat: &cratarr_store::catalogue::Catalogue, subject: &str) -> Result<bool> {
    Ok(cat.references_of(subject)?.iter().any(|(_, row)| row.how != "search" || row.confirmed))
}

/// The arrival's job for `record`, begun where it is due: its record holds no sure reference and a switched-on source of the two
/// isn't asked yet. One running is followed, never doubled. Its task.
pub async fn begin(served: Arc<cratarr_served::serve::Serve>, record: i64) -> Option<cratarr_runner::Task> {
    let door = cratarr_records::app::references_door::door(Some(&*served));
    begin_through(served, record, door).await
}

/// [`begin`], asking through `door`.
pub async fn begin_through(served: Arc<cratarr_served::serve::Serve>, record: i64, door: Arc<dyn References>) -> Option<cratarr_runner::Task> {
    let subject = cratarr_library::ids::record(record);
    let (s, sub) = (served.clone(), subject.clone());
    let due = cratarr_core::run::spawn_blocking(move || -> Result<bool> {
        let now = cratarr_store::app::moment::now_secs();
        let left = super::intake_card::SEARCHED.iter().any(|source| on(source) && !searched(&s.userdata, &sub, source) && !waits(&s.userdata, &sub, source, now));
        Ok(left && !sure(s.catalogue(), &sub)?)
    })
    .await
    .ok()?
    .ok()?;
    if !due {
        return None;
    }
    let handle = match cratarr_runner::runner().begin_keyed(KIND, &subject, None) {
        Ok(h) => h,
        Err(Ok(running)) => return Some(running),
        Err(Err(_)) => return None,
    };
    cratarr_runner::jobs::run(Arc::new(handle), move |h| async move {
        h.step("Looking for the arrival's release", 0, None);
        // Begun by the record pass (LK.S1): the background's own questions, held by the pause (OS2).
        let by = cratarr_outside::app::outside::By::background(&served.outside(), h.job());
        work(served, door, record, by).await
    })
    .ok()
}

fn on(source: &str) -> bool {
    use cratarr_store::{app::switches::DISCOGS, app::switches::is_on, app::switches::MUSICBRAINZ};
    match source {
        "musicbrainz" => is_on(MUSICBRAINZ),
        "discogs" => is_on(DISCOGS),
        _ => false,
    }
}

/// The job's work: each source not asked yet asked by the record's names, its candidates read and kept as guesses, then marked.
async fn work(served: Arc<cratarr_served::serve::Serve>, door: Arc<dyn References>, record: i64, by: cratarr_outside::app::outside::By) -> Result<()> {
    let cat = served.catalogue().clone();
    let c = cat.clone();
    let row = cratarr_core::run::spawn_blocking(move || c.record(record)).await??.context("No such record")?;
    let subject = cratarr_library::ids::record(row.id);
    let files = {
        let c = cat.clone();
        cratarr_core::run::spawn_blocking(move || c.copy_files(record)).await??.into_values().map(|f| f.len()).max().unwrap_or(0)
    };
    let mut refused = None;
    for source in super::intake_card::SEARCHED {
        let (ud, sub) = (served.userdata.clone(), subject.clone());
        let asked = cratarr_core::run::spawn_blocking(move || searched(&ud, &sub, source)).await?;
        if asked || !on(source) {
            continue;
        }
        let key = refusal_key(source, &subject);
        match search(&door, &cat, (&row.artist, &row.title), &subject, files, record, source, by.clone()).await {
            Ok(()) => {
                let (ud, mark) = (served.userdata.clone(), mark(source, &subject));
                cratarr_core::run::spawn_blocking(move || -> Result<()> {
                    ud.set_import_choice(&mark, &cratarr_store::app::moment::now_secs().to_string())?;
                    ud.answered(&key)
                })
                .await??;
            }
            Err(e) if refused_by(source, &e) => {
                let (ud, at) = (served.userdata.clone(), cratarr_store::app::moment::now_secs());
                cratarr_core::run::spawn_blocking(move || ud.refused(&key, at)).await??;
                refused.get_or_insert(e);
            }
            Err(e) => return Err(e),
        }
    }
    // The open section reads the row again by the change log (LV1).
    cratarr_core::run::spawn_blocking(move || cat.owe_records(&[record])).await??;
    // Refused: said as it failed (Activity), and asked again after its backoff.
    refused.map_or(Ok(()), Err)
}

/// One source's search of the arrival by its names: its candidates read and kept as guesses.
async fn search(
    door: &Arc<dyn References>,
    cat: &Arc<cratarr_store::catalogue::Catalogue>,
    (artist, title): (&str, &str),
    subject: &str,
    files: usize,
    record: i64,
    source: &str,
    by: cratarr_outside::app::outside::By,
) -> Result<()> {
    {
        let found = match source {
            "musicbrainz" => door
                .find(artist, title, by.clone())
                .await?
                .into_iter()
                .filter(|c| c.score >= LEAST_SCORE && c.tracks.is_none_or(|n| files == 0 || n == files))
                .take(CANDIDATES)
                .map(|c| Ref::new("musicbrainz", "release", &c.id))
                .collect::<Vec<_>>(),
            _ => door.find_masters(artist, title, by.clone()).await?.into_iter().take(CANDIDATES).map(|c| Ref::new("discogs", "master", &c.id)).collect(),
        };
        for r in found {
            let listing = door.tracklist(r.clone(), by.clone()).await?;
            let (c, sub, at) = (cat.clone(), subject.to_string(), cratarr_store::app::moment::now_secs());
            cratarr_core::run::spawn_blocking(move || -> Result<()> {
                // A guess: found by a search, not confirmed (VR8); held by another record already, it stays theirs.
                if !c.set_reference(&sub, &r, "search")? {
                    return Ok(());
                }
                let of = cratarr_store::catalogue::facts::of_ref(&r.kind, &r.value);
                if let Some(l) = &listing {
                    let reference = cratarr_domain::facts::Reference::new(&r.source, &r.kind, &r.value);
                    c.keep_list(record, &reference, &l.tracks, at)?;
                    if let Some(about) = &l.about {
                        c.said(record, "title", &r.source, &of, Some(&about.title), at)?;
                        if let Some(y) = about.year {
                            c.said(record, "year", &r.source, &of, Some(&y.to_string()), at)?;
                        }
                    }
                }
                Ok(())
            })
            .await??;
        }
    }
    Ok(())
}

/// The arrivals whose search was refused, asked again through `door` where their backoff has passed (the audit of 0.18.8, M2). The
/// tasks begun or followed.
pub async fn again_through(served: Arc<cratarr_served::serve::Serve>, door: Arc<dyn References>) -> Vec<cratarr_runner::Task> {
    let ud = served.userdata.clone();
    let Ok(Ok(keys)) = cratarr_core::run::spawn_blocking(move || ud.refusals_under(REFUSED)).await else { return Vec::new() };
    let of_record = |k: &String| cratarr_library::ids::record_number(k.strip_prefix(REFUSED)?.split_once(':')?.1);
    let refused: std::collections::BTreeSet<i64> = keys.iter().filter_map(of_record).collect();
    if refused.is_empty() {
        return Vec::new();
    }
    // Only those still arrivals: one gone from Incoming is asked nothing, and its refusal row goes (the review of 0.18.9: else
    // the rows pile up, each read every round).
    let Some(held) = held_in_incoming(&served).await else { return Vec::new() };
    let gone: Vec<String> = keys.into_iter().filter(|k| of_record(k).is_some_and(|r| !held.contains(&r))).collect();
    if !gone.is_empty() {
        let ud = served.userdata.clone();
        let cleared = cratarr_core::run::spawn_blocking(move || gone.iter().try_for_each(|k| ud.answered(k))).await;
        if !matches!(cleared, Ok(Ok(()))) {
            tracing::warn!("arrivals: the refusals of records no longer in Incoming were not cleared; the next round tries again");
        }
    }
    let mut out = Vec::new();
    for record in held.into_iter().filter(|r| refused.contains(r)) {
        if let Some(t) = begin_through(served.clone(), record, door.clone()).await {
            out.push(t);
        }
    }
    out
}

/// [`again_through`], through the door as installed.
async fn again(served: Arc<cratarr_served::serve::Serve>) -> Vec<cratarr_runner::Task> {
    let door = cratarr_records::app::references_door::door(Some(&*served));
    again_through(served, door).await
}

/// The arrivals Cratarr knows now (the records with a copy in an Incoming library), each one's job begun where it is due. The tasks
/// begun or followed.
pub async fn arrivals_found(served: Arc<cratarr_served::serve::Serve>) -> Vec<cratarr_runner::Task> {
    let Some(records) = held_in_incoming(&served).await else { return Vec::new() };
    begin_each(served, records).await
}

/// The records with a copy in an Incoming library now; none where there is no Incoming library or the catalogue could not say.
async fn held_in_incoming(served: &Arc<cratarr_served::serve::Serve>) -> Option<Vec<i64>> {
    let incoming: Vec<i64> = served.library.kinds().into_iter().filter(|(_, k)| *k == cratarr_store::settings::LibraryKind::Incoming).map(|(f, _)| f).collect();
    if incoming.is_empty() {
        return None;
    }
    let c = served.catalogue().clone();
    cratarr_core::run::spawn_blocking(move || c.records_held_in(&incoming.iter().copied().map(FolderKey::of_row).collect::<Vec<_>>())).await.ok()?.ok()
}

/// Each of `records` as an arrival: its job and its own reads begun where due. The tasks begun or followed.
async fn begin_each(served: Arc<cratarr_served::serve::Serve>, records: Vec<i64>) -> Vec<cratarr_runner::Task> {
    let mut out = Vec::new();
    for record in records {
        if let Some(t) = begin(served.clone(), record).await {
            out.push(t);
        }
        // RN2.2: its own reads begun at once, one job for the record (its release's facts, types and works, Discogs' by a confirmed
        // link), what is due of it alone.
        if let Some(t) = cratarr_records::app::references::event_reads(served.clone(), record, cratarr_domain::event_reads::Event::Arrival).await {
            out.push(t);
        }
    }
    out
}

/// The arrivals as the record pass sees them, build after build (SCENARIOS-S2.1, S2.2): the records held in an Incoming library at the
/// last build, so a record is an arrival only when it is newly held. A library built again (any change, an arrival's own write too)
/// begins nothing for records already seen; one that leaves Incoming and comes back is an arrival again.
#[derive(Default)]
pub struct Arrivals {
    /// What was held at the last build; none before the first.
    seen: Option<std::collections::HashSet<i64>>,
}

impl Arrivals {
    /// Of the records held now, those newly held since the last build (all of them at the first), what is held now kept for the next.
    pub fn newly(&mut self, held: Vec<i64>) -> Vec<i64> {
        let new = match &self.seen {
            Some(seen) => held.iter().copied().filter(|r| !seen.contains(r)).collect(),
            None => held.clone(),
        };
        self.seen = Some(held.into_iter().collect());
        new
    }

    /// The arrivals newly held now, each one's jobs begun where due. The tasks begun or followed.
    pub async fn found(&mut self, served: Arc<cratarr_served::serve::Serve>) -> Vec<cratarr_runner::Task> {
        let Some(held) = held_in_incoming(&served).await else { return Vec::new() };
        begin_each(served, self.newly(held)).await
    }
}

/// The record pass's arrivals (LK.S1's line: begun by the pass when it finds an arrival, T-F53-7): each build of the library, the
/// arrivals newly found, their jobs begun (`Arrivals`). Started once, by the server's start.
pub fn watch(served: Arc<cratarr_served::serve::Serve>) {
    let mut built = served.subscribe_built();
    cratarr_core::run::spawn(async move {
        let mut arrivals = Arrivals::default();
        loop {
            arrivals.found(served.clone()).await;
            // Until the next build, the refused arrivals asked again as their backoff passes (the audit of 0.18.8, M2).
            loop {
                match tokio::time::timeout(AGAIN_EVERY, built.changed()).await {
                    Ok(Ok(())) => break,
                    Ok(Err(_)) => return,
                    Err(_) => {
                        again(served.clone()).await;
                    }
                }
            }
        }
    });
}
