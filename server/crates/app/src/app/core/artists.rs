//! The artist as one entity (SCENARIOS-DC3 ENT; SCENARIOS-NAMES NAMES.6-.9, NAMES.14): its facts read once for the domain to work out
//! (`cratarr_domain::artist`), its name's read (a runner job begun by an artist's open), and its rename and Reset on the one path.

use cratarr_domain::ids::ArtistId;
use cratarr_domain::ids::AccountId;
use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use cratarr_domain::artist::{ArtistEntity, ArtistFacts, Name, Picture, entity, said};
use cratarr_domain::can::{Decision, Viewer};
use cratarr_domain::change::{Change, ChangeId, ChangeKind, Refusal};
use cratarr_domain::view::FactView;
use serde::{Deserialize, Serialize};

use cratarr_base::{
    app::commands::Applied, app::commands::Boxed, app::commands::Command, app::commands::Commands, app::commands::Failed,
    app::commands::Plan, app::commands::Planned, app::commands::Shows, app::commands::Undoable, app::commands::Undone,
};
use cratarr_store::app::error::ToggleError;
use cratarr_store::catalogue::ArtistState;
use cratarr_served::serve::Serve;

/// What the name's read is on the runner (one an artist, whoever opens it).
pub const READ_KIND: &str = "artist:name";

/// What an artist's reads at its open are on the runner (SCENARIOS-LOOKUPS LK.D3, LK.D4; SCENARIOS-DC3 ENT.14): one job an artist,
/// keyed by it, whoever opens it, reading what is due of it (`cratarr_domain::artist_reads::due`).
pub const READS_KIND: &str = "artist:reads";

/// How long an artist's name read from MusicBrainz stays read before an open asks again: a month, as its lists' (RT01c).
pub const READ_EVERY: i64 = 30 * 86_400;

/// The artist's answer (ENT.1) for `viewer`: none for an id never given. `libraries`: each catalogue folder's library name, as the
/// viewer names it (its files' sources say `files@<library>`); `picture` its one picture, worked out by the route; `off` the catalogue
/// folders the viewer has switched off (the GET's `without`, 0.18.12): its records and its related artists' counted without them,
/// under their own epoch.
pub fn artist_entity(serve: &Serve, artist: ArtistId, viewer: &Viewer, libraries: &HashMap<i64, String>, picture: Picture, off: &[i64]) -> Result<Option<ArtistEntity>> {
    let cat = serve.catalogue();
    let rev = serve.userdata.change_rev()?;
    let epoch = cratarr_domain::record::epoch(viewer, &cratarr_domain::when::Place::Library, off);
    let facts = match cat.artist_state(artist)? {
        ArtistState::Never => return Ok(None),
        ArtistState::Forgotten { since } => ArtistFacts::Forgotten { id: artist.number(), since },
        ArtistState::Merged { into } => ArtistFacts::Merged { id: artist.number(), into },
        ArtistState::Known => {
            let Some(named) = cat.artist_named(artist)? else { return Ok(None) };
            let (said, others) = cat.name_said(artist)?;
            let files = cratarr_store::catalogue::files_names(&said.files, |folder| libraries.get(&folder).cloned().unwrap_or_else(|| folder.to_string()));
            let name = cratarr_domain::artist::resolve_name(said.hand.as_deref(), &files, &said.said, &others).unwrap_or_else(|| {
                // Nothing names it but what it was made by: that name, by the sources its references are.
                let by = cat.references_of(&cratarr_library::ids::artist(artist.number())).unwrap_or_default().into_iter().map(|(r, _)| r.source).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
                Name { shown: FactView { value: named.name.clone(), by, versions: Vec::new() }, sources: Vec::new() }
            });
            let (own, listed) = cat.artist_records(artist, off)?;
            // REL.2, REL.3, REL.6: its relations as kept, resolved against the artists here, every account's.
            let (rows, here) = cat.relations_of(artist)?;
            // Each marked whether it has records in the libraries the viewer has on (the owner, 2026-12-07: its chip bright, else dim),
            // by the one count its own page reads. One not yet tied by id resolved as its open resolves it (0.19.1): its MusicBrainz
            // id's artist here, else the one live artist of its name; then bright by that artist's records, and opened by its id. A
            // Discogs-marked name ("Carlos Niño (2)") is never resolved by its name (A1.8, strict), as `shown` keeps it.
            let marked: std::collections::HashSet<&str> = rows.iter().filter(|r| r.namesake).map(|r| r.reference.as_str()).collect();
            let resolve = |r: &cratarr_domain::relations::RelatedArtist| -> Option<i64> {
                let by_id = (r.source.as_deref() == Some("musicbrainz"))
                    .then_some(r.id.as_deref())
                    .flatten()
                    .and_then(|id| cat.by_reference(&[], &[cratarr_store::catalogue::records::Ref::new("musicbrainz", "artist", id)]).ok())
                    .and_then(|b| b.artists.into_iter().next().flatten())
                    .map(|(n, _)| n);
                let reference = format!("{}:{}", r.source.as_deref().unwrap_or_default(), r.id.as_deref().unwrap_or_default());
                if marked.contains(reference.as_str()) {
                    return by_id;
                }
                by_id.or_else(|| match cat.artists_of_name(&r.name).ok()?.as_slice() {
                    [one] => Some(*one),
                    _ => None,
                })
            };
            let relations = cratarr_domain::relations::with_had(cratarr_domain::relations::shown(&rows, &here), resolve, |n| {
                cat.artist_records(ArtistId::from_raw(n), off).is_ok_and(|(own, _)| own > 0)
            });
            ArtistFacts::Known { id: artist.number(), name, number: named.number, namesakes: named.namesakes, picture, hand: said.hand.is_some(), own, listed, relations }
        }
    };
    Ok(Some(entity(facts, viewer, rev, epoch)))
}

/// An artist's name read (NAMES.14): MusicBrainz asked for the record of the id the artist holds, its answer kept as a fact with its
/// time, the name worked out again with it; "no such artist" kept as "asked, none". A source busy, unreachable or switched off keeps
/// nothing (silence is not "none"); an artist holding no MusicBrainz id is asked nothing. The library built, so every reader names it.
pub async fn read_name(served: Arc<Serve>, artist: ArtistId, job: cratarr_core::run::job::Job, by: cratarr_outside::app::outside::By) -> Result<()> {
    if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ) {
        return Ok(());
    }
    let (cat, subject) = (served.catalogue().clone(), cratarr_library::ids::artist(artist.number()));
    let refs = cratarr_core::run::spawn_blocking(move || cat.references_of(&subject)).await??;
    let Some(mbid) = refs.into_iter().find(|(r, _)| r.source == "musicbrainz" && r.kind == "artist").map(|(r, _)| r.value) else { return Ok(()) };
    let answer = cratarr_outside::app::musicbrainz::artist_name(&mbid, by).await?;
    let now = cratarr_store::app::moment::now_secs();
    let s = served.clone();
    cratarr_core::run::spawn_blocking(move || -> Result<()> {
        s.catalogue().keep_artist_said(artist, "musicbrainz", answer.as_deref(), now)?;
        s.refresh(cratarr_core::run::job::Builder::Job(job))?;
        Ok(())
    })
    .await??;
    Ok(())
}

/// 0.18's step, its part `artists` (UPG.1's "artists and labels by id", its Out store; NAMES.13, NAMES.17 (a), UPG.2, F54.7), once,
/// after the part `names`: every account's Out entry 0.17 kept by a name's key, resolved by what it hid by the files' credit text in
/// 0.17 (`Catalogue::out_017`): an entry for every artist it names all of whose records it hid (T-NAMES-7; "added" where the
/// artist's name is no longer the entry's, NAMES.13), the rest it hid kept as its own list, exactly those (OQ-DC3-6 (b)); one that
/// hid nothing here stays by name (T-NAMES-8). Asks nothing. The user data's one transaction, its report its last write (the mark).
/// Done before: none. Its report: `added` (account, entry, artist, the records it keeps hidden) and `lists` (account, entry,
/// records). Blocking.
pub fn step_018_artists(served: &Serve) -> Result<Option<serde_json::Value>> {
    use cratarr_store::catalogue::step_018::ARTISTS;
    if served.userdata.migration_part(ARTISTS)?.is_some() {
        return Ok(None);
    }
    let cat = served.catalogue();
    let entries = served.userdata.excluded_by_name()?;
    let keys: Vec<String> = entries.iter().map(|(_, k, _)| k.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let hid = cat.out_017(&keys)?;
    let (mut changes, mut added, mut lists) = (Vec::new(), Vec::new(), Vec::new());
    for (user, key, said) in &entries {
        let Some(h) = hid.get(key) else { continue };
        let artists: Vec<String> = h.artists.iter().map(|(a, _)| cratarr_library::ids::artist(*a)).collect();
        for (artist, records) in &h.artists {
            let name = cat.artist_named(ArtistId::from_raw(*artist))?.map(|n| n.name).unwrap_or_default();
            if !cratarr_domain::identity::one_name(&name, said) {
                added.push(serde_json::json!({ "account": user, "entry": said, "artist": cratarr_library::ids::artist(*artist), "name": name, "records": records.iter().map(|r| cratarr_library::ids::record(*r)).collect::<Vec<_>>() }));
            }
        }
        let list = cratarr_store::catalogue::step_018::own_list(h);
        if !list.is_empty() {
            lists.push(serde_json::json!({ "account": user, "entry": said, "records": list }));
        }
        changes.push((user.clone(), key.clone(), artists, list));
    }
    let report = serde_json::json!({ "entries": entries.len(), "added": added, "lists": lists });
    served.userdata.step_018_out(ARTISTS, &changes, &report)?;
    Ok(Some(report))
}

/// 0.18's step, its part `ghosts` (MATCH.3, OQ-DC3-4 (a); T-DC3-29), once, after `artists`: every ghost 0.17's build made (an artist
/// a served credit names, holding no reference and no record credit, whose name the files give beside exactly one other artist's
/// own MusicBrainz id) joined into that artist, as the hand's join does: each one Change on the path, with its Undo, made by the
/// step for the server's owner; its heart, plays, Out entries and the rest follow. Asks nothing. Its report: each ghost, its holder
/// and its Undo's token (an administrator may tap it), written last (its mark). Done before: none.
pub async fn step_018_ghosts(served: Arc<Serve>, commands: &Commands) -> Result<Option<serde_json::Value>> {
    use cratarr_store::catalogue::step_018::GHOSTS;
    let s = served.clone();
    let found = cratarr_core::run::spawn_blocking(move || -> Result<Option<(Vec<(i64, i64)>, String)>> {
        if s.userdata.migration_part(GHOSTS)?.is_some() {
            return Ok(None);
        }
        let credited: Vec<i64> = s.library.artists_credited()?.into_iter().collect();
        Ok(Some((s.catalogue().ghosts(&credited)?, s.users.owner().unwrap_or_default())))
    })
    .await??;
    let Some((ghosts, owner)) = found else { return Ok(None) };
    let step = Viewer::new(&owner, true, None, cratarr_domain::can::May { request: true, offline: true, playlists: true, share: true }, None);
    let mut rows = Vec::new();
    for (ghost, holder) in ghosts {
        let join = Join { serve: served.clone(), from: ghost, into: holder };
        let (artist, into) = (cratarr_library::ids::artist(ghost), cratarr_library::ids::artist(holder));
        rows.push(match commands.run(&step, None, &join).await {
            Ok(answer) => serde_json::json!({ "ghost": artist, "holder": into, "undo": answer.undo }),
            Err(e) => serde_json::json!({ "ghost": artist, "holder": into, "error": format!("{e}") }),
        });
    }
    let report = serde_json::json!({ "ghosts": rows });
    let (s, r) = (served.clone(), report.clone());
    cratarr_core::run::spawn_blocking(move || s.userdata.set_migration_part(GHOSTS, &r)).await??;
    Ok(Some(report))
}

/// The mark of NAMES.16's round (OQ-NAMES-7 (a)), in the catalogue's notes: begun once.
pub const ROUND: &str = "018:round";

/// NAMES.16's one round after the upgrade (OQ-NAMES-7 (a)): each artist the step's `names` part listed (every artist of a name A2.1
/// split by id, holding a MusicBrainz id) whose MusicBrainz answer is still not kept, its name read as NAMES.14's job on the runner
/// (MusicBrainz's turns, its pace), and no other; once, its mark set as it begins. Begun at the server's start (`start::loops`).
/// How many reads it began. Blocking.
pub fn names_round(served: Arc<Serve>) -> Result<usize> {
    let cat = served.catalogue().clone();
    // Not yet: before the step's names, or while MusicBrainz is switched off (the round waits for a start it may ask at).
    if cat.meta(ROUND).is_some() || cat.meta(cratarr_store::catalogue::step_018::NAMES).is_none() || !cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ) {
        return Ok(0);
    }
    let mut begun = 0;
    for artist in cat.round_018()? {
        if cat.artist_said_at(ArtistId::from_raw(artist), "musicbrainz")?.is_some() {
            continue;
        }
        let Ok(handle) = cratarr_runner::runner().begin_keyed(READ_KIND, &cratarr_library::ids::artist(artist), None) else { continue };
        let (s, outside) = (served.clone(), served.outside());
        if cratarr_runner::jobs::run(Arc::new(handle), move |running| read_name(s, ArtistId::from_raw(artist), *running.job(), cratarr_outside::app::outside::By::background(&outside, running.job()))).is_ok() {
            begun += 1;
        }
    }
    cat.set_meta(ROUND, &begun.to_string());
    Ok(begun)
}

/// How long each of an artist's reads stands (`artist_reads::due`): its name a month (`READ_EVERY`); its facts three months where
/// something was found, a month where nothing was (the artist store's); its lists a month, one whose read failed retried after a
/// quarter of an hour (the lists' own).
pub const FRESH: cratarr_domain::artist_reads::Fresh = cratarr_domain::artist_reads::Fresh {
    name: READ_EVERY,
    facts: cratarr_records::app::artists::FOUND_KEEP,
    facts_none: cratarr_records::app::artists::MISSING_KEEP,
    lists: cratarr_records::app::discover::LIST_FRESH_SECS,
    list_retry: cratarr_records::app::discover::LIST_RETRY_SECS,
    related: cratarr_records::app::related::FRESH_SECS,
    discogs: cratarr_records::app::discogs_facts::ARTIST_AGAIN,
    discogs_none: cratarr_records::app::discogs_facts::ARTIST_NONE_AGAIN,
};

/// The artist as its reads see it at `now` (`artist_reads::Subject`): its name and ids, when each read was last asked, whether a picture
/// read could ask anything of it, its lists at the sources switched on (each by an id held there, or not), the switches. None: no such
/// artist. Blocking.
fn reads_subject(served: &Serve, store: Option<&cratarr_records::app::artists::ArtistInfo>, artist: ArtistId) -> Result<Option<cratarr_domain::artist_reads::Subject>> {
    use cratarr_domain::artist_reads::{Asked, List, Subject};
    let cat = served.catalogue();
    let Some((name, refs)) = cat.artist_known(artist)? else { return Ok(None) };
    let mut read_at: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for (r, row) in refs.iter().filter(|(r, _)| r.kind == "artist") {
        if let Some(at) = row.read_at {
            let e = read_at.entry(r.source.clone()).or_insert(at);
            *e = (*e).max(at);
        }
    }
    let asked = cratarr_records::app::discover::ArtistAsked::of(artist.number(), name, refs);
    let mbids = asked.ids_at("musicbrainz");
    let of = cratarr_records::app::artists::photo_of(served, artist)?;
    let more = cratarr_records::app::artists::photo_more(served, artist)?;
    let asks_facts = of.as_ref().is_some_and(|of| cratarr_domain::artist::photo_asks_all(of, &more).iter().any(|a| a.theaudiodb.is_some() || a.commons.is_some() || a.discogs.is_some()));
    // REL.8: its related artists by every MusicBrainz id it holds; Discogs by an id alone (one held, or MusicBrainz's link from one),
    // switched on with the server's key.
    let now = cratarr_store::app::moment::now_secs();
    let related = mbids.iter().map(|m| cratarr_records::app::related::look_state(served, m, now)).collect::<Result<Vec<_>>>()?;
    let switches = |name| cratarr_store::app::switches::is_on(name);
    let discogs = if switches(cratarr_store::app::switches::DISCOGS) && cratarr_records::app::discogs::keyed(&served.userdata) {
        let by_id = !asked.ids_at("discogs").is_empty() || (!mbids.is_empty() && switches(cratarr_store::app::switches::MUSICBRAINZ));
        Some(cratarr_domain::artist_reads::Discogs { by_id, read: cratarr_records::app::discogs_facts::artist_asked(served, artist)? })
    } else {
        None
    };
    let lists = cratarr_records::app::discover::artist_sources(&cratarr_records::app::discogs::Discogs::of(served))
        .into_iter()
        .filter(|s| s.on())
        .map(|s| {
            let (done, failed) = cratarr_records::app::discover::list_state(cat, artist, s.source());
            List { source: s.source().to_string(), read: read_at.get(s.source()).copied().max(done), failed, by_id: !asked.ids_at(s.source()).is_empty() }
        })
        .collect();
    Ok(Some(Subject {
        listless: asked.listless(),
        namesake: of.as_ref().is_some_and(|of| of.namesake),
        mbids,
        name_read: cat.artist_said_at(artist, "musicbrainz")?,
        facts: store.and_then(|s| s.facts_asked(&cratarr_library::ids::artist(artist.number()))).map(|(at, found)| Asked { at, found }),
        asks_facts,
        lists,
        musicbrainz: cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ),
        paused: cratarr_store::app::switches::background_paused(),
        related,
        discogs,
    }))
}

/// An artist's open (`POST /api/artists/open { artist }`; SCENARIOS-LOOKUPS LK.D3, LK.D4; SCENARIOS-DC3 ENT.14; NAMES.14 (b)), any
/// account's: what is due of it (`artist_reads::due`: its name, its facts by every id held, each list) read as one Cratarr-owned job
/// keyed by the artist, whoever opens it; never on a GET. The job running, its task (followed by `account`); none where nothing was
/// due.
pub async fn begin_reads(served: Arc<Serve>, store: Option<Arc<cratarr_records::app::artists::ArtistInfo>>, artist: ArtistId, account: Option<&str>) -> Option<cratarr_runner::jobs::Task> {
    let key = cratarr_library::ids::artist(artist.number());
    let (s, st) = (served.clone(), store.clone());
    let subject = match cratarr_core::run::spawn_blocking(move || reads_subject(&s, st.as_deref(), artist)).await {
        Ok(Ok(Some(subject))) => subject,
        Ok(Ok(None)) => return None,
        Ok(Err(e)) => {
            tracing::warn!(target: "artists", artist = artist.number(), "an artist's reads not begun: {e:#}");
            return None;
        }
        Err(e) => {
            tracing::warn!(target: "artists", artist = artist.number(), "an artist's reads not begun: {e}");
            return None;
        }
    };
    let due = cratarr_domain::artist_reads::due(cratarr_domain::artist_reads::Event::Open, &subject, cratarr_store::app::moment::now_secs(), &FRESH);
    if !due.is_empty()
        && let Ok(handle) = cratarr_runner::runner().begin_keyed(READS_KIND, &key, None)
    {
        let _ = cratarr_runner::jobs::run(Arc::new(handle), move |running| cratarr_records::app::discogs::one_read(reads(served, store, artist, due, *running.job())));
    }
    cratarr_runner::runner().follow(READS_KIND, &key, account.unwrap_or_default()).filter(|t| t.finished.is_none())
}

/// The artist's reads (`begin_reads`' job): its lists first (each cut at its longest, so first in its source's line), then its name
/// and its facts, as `due` gives them. Each that fails says so in the log and the rest go on; lists read owe the artist to the change
/// log (LVA.1: its page's "Not in your library").
async fn reads(served: Arc<Serve>, store: Option<Arc<cratarr_records::app::artists::ArtistInfo>>, artist: ArtistId, due: Vec<cratarr_domain::artist_reads::Read>, job: cratarr_core::run::job::Job) -> Result<()> {
    // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
    let by = cratarr_outside::app::outside::By::job(&served.outside(), &job);
    use cratarr_domain::artist_reads::Read;
    let lists: Vec<String> = due.iter().filter_map(|r| if let Read::List(s) = r { Some(s.clone()) } else { None }).collect();
    if !lists.is_empty() && cratarr_records::app::discover::read_lists_now(&served, artist, &lists, by.clone()).await? {
        let s = served.clone();
        cratarr_core::run::spawn_blocking(move || -> Result<()> {
            s.catalogue().owe_artists(&[artist])?;
            // An id a list found by the name (a reference outside a build, 3a-3's open edge) reaches the served library at once.
            s.catalogue().changed_outside_pass();
            s.refresh(cratarr_core::run::job::Builder::Job(job))?;
            Ok(())
        })
        .await??;
    }
    let mut told = false;
    for read in due {
        match read {
            Read::Name => {
                if let Err(e) = read_name(served.clone(), artist, job, by.clone()).await {
                    tracing::info!(target: "artists", artist = artist.number(), "an artist's name not read: {e:#}");
                }
            }
            Read::Facts => {
                if let Some(store) = &store
                    && let Err(e) = cratarr_records::app::artists::read_artist(store, &served, artist, cratarr_store::app::moment::now_secs(), job).await
                {
                    tracing::info!(target: "artists", artist = artist.number(), "an artist's facts not read: {e:#}");
                }
            }
            Read::Related => match related_read(&served, artist, by.clone()).await {
                Ok(true) => told = true,
                Ok(false) => {}
                Err(e) => tracing::info!(target: "artists", artist = artist.number(), "an artist's related artists not read: {e:#}"),
            },
            Read::Discogs => match cratarr_records::app::discogs_facts::read_artist(served.clone(), artist, by.clone()).await {
                Ok(true) => told = true,
                Ok(false) => {}
                Err(e) => tracing::info!(target: "artists", artist = artist.number(), "an artist's Discogs facts not read: {e:#}"),
            },
            Read::List(_) => {}
        }
    }
    // Its relations or aliases changed: search and the bare name's lookup follow at once.
    if told {
        let s = served.clone();
        cratarr_core::run::spawn_blocking(move || s.refresh(cratarr_core::run::job::Builder::Job(job))).await??;
    }
    Ok(())
}

/// The artist's related artists and MusicBrainz's relations (REL.8 (b), MATCH.8 (f)): by every MusicBrainz id it holds
/// (`related::read_for`). Whether its relations changed.
async fn related_read(served: &Arc<Serve>, artist: ArtistId, by: cratarr_outside::app::outside::By) -> Result<bool> {
    let s = served.clone();
    let Some(asked) = cratarr_core::run::spawn_blocking(move || cratarr_records::app::related::asked(&s, Some(&cratarr_library::ids::artist(artist.number())), "")).await?? else { return Ok(false) };
    cratarr_records::app::related::read_for(served, artist, &asked.name, &asked.mbids, cratarr_records::app::related::Services::new().as_ref(), by).await
}

/// An artist's name set by hand, or its Reset (NAMES.6, NAMES.7; T-NAMES-5): a command on the one path, an administrator's, with its
/// Undo; the hand's name kept as a hand fact, nothing written into a file.
pub struct Rename {
    pub serve: Arc<Serve>,
    pub artist: ArtistId,
    /// The name; none: Reset.
    pub name: Option<String>,
}

/// What a rename keeps: the artist, the hand's name before it (none: no hand), and the one it set (none: Reset).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct RenameData {
    artist: ArtistId,
    before: Option<String>,
    name: Option<String>,
}

/// A rename's answer: the name the artist shows now.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Renamed {
    pub artist: String,
    pub name: String,
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T, ToggleError> {
    Ok(cratarr_core::run::spawn_blocking(f).await.map_err(|e| anyhow::anyhow!("{e}"))??)
}

/// The hand's name on the artist set to `name` (none: let go) by the Change `change`; the records crediting it owed to the change log
/// (their lines name it), the library built. The name shown now.
fn set_name(serve: &Serve, artist: ArtistId, name: Option<&str>, who: Option<&str>, change: Option<i64>) -> Result<String> {
    let cat = serve.catalogue();
    cat.set_hand_name(artist, name, who.map(AccountId::from_raw).as_ref() /* I2: app next */, change, cratarr_store::app::moment::now_secs())?;
    cat.owe_records(&cat.records_crediting(artist)?)?;
    serve.refresh(cratarr_core::run::job::ByHand::hand_edit().into())?;
    Ok(cat.artist_named(artist)?.map(|n| n.name).unwrap_or_default())
}

impl Command for Rename {
    type Result = Renamed;

    fn kind(&self) -> ChangeKind {
        ChangeKind::ArtistName
    }

    fn decide(&self, v: &Viewer) -> Decision {
        // The right first, before anything is read (CN9); Reset's state is the plan's.
        cratarr_domain::artist::decide(v, cratarr_domain::artist::Action::Rename, true)
    }

    fn plan<'a>(&'a self, _v: &'a Viewer) -> Boxed<'a, Result<Plan<Renamed>, ToggleError>> {
        Box::pin(async move {
            let name = match &self.name {
                Some(n) if n.trim().is_empty() => return Err(ToggleError::BadSettings(said::EMPTY.into())),
                Some(n) if n.trim().chars().count() > cratarr_domain::artist::NAME_MOST => return Err(ToggleError::BadSettings(said::NAME_LENGTH.into())),
                Some(n) => Some(n.trim().to_string()),
                None => None,
            };
            let (cat, artist) = (self.serve.catalogue().clone(), self.artist);
            let (state, before, shown) = blocking(move || Ok((cat.artist_state(artist)?, cat.hand_name(artist)?.map(|(n, _)| n), cat.artist_named(artist)?.map(|n| n.name)))).await?;
            match state {
                ArtistState::Known => {}
                ArtistState::Never => return Err(ToggleError::NotFound(said::UNKNOWN.into())),
                _ => return Err(ToggleError::Refused(said::NO_LONGER.into())),
            }
            let result = Renamed { artist: cratarr_library::ids::artist(artist.number()), name: shown.unwrap_or_default() };
            if name == before {
                return Ok(Plan::Nothing(result));
            }
            let words = match &name {
                Some(n) => format!("Renamed {n}"),
                None => "Name reset".to_string(),
            };
            Ok(Plan::Change(Planned {
                object: cratarr_library::ids::artist(artist.number()),
                name: words,
                data: serde_json::to_value(RenameData { artist, before, name }).map_err(|e| anyhow::anyhow!("{e}"))?,
            }))
        })
    }

    fn apply<'a>(&'a self, v: &'a Viewer, id: ChangeId, planned: &'a Planned) -> Boxed<'a, Result<Applied<Renamed>, ToggleError>> {
        Box::pin(async move {
            let d: RenameData = serde_json::from_value(planned.data.clone()).map_err(|e| anyhow::anyhow!("{e}"))?;
            let who = Some(v.account.clone()).filter(|a| !a.is_empty());
            let (serve, artist, name) = (self.serve.clone(), d.artist, d.name.clone());
            let shown = blocking(move || set_name(&serve, artist, name.as_deref(), who.as_deref(), Some(id.0))).await?;
            Ok(Applied { result: Renamed { artist: cratarr_library::ids::artist(d.artist.number()), name: shown }, rev: None, records: Vec::new() })
        })
    }
}

/// A rename's Undo: the hand's name before it back (or none), where the store still holds what the Change left (CP5).
pub struct RenameKind {
    pub serve: Arc<Serve>,
}

impl Undoable for RenameKind {
    fn kind(&self) -> ChangeKind {
        ChangeKind::ArtistName
    }

    fn may(&self, v: &Viewer, _c: &Change) -> Decision {
        cratarr_domain::artist::decide(v, cratarr_domain::artist::Action::Rename, true)
    }

    fn shows<'a>(&'a self, c: &'a Change) -> Boxed<'a, Result<Shows, ToggleError>> {
        Box::pin(async move {
            let d: RenameData = serde_json::from_str(&c.data).map_err(|e| anyhow::anyhow!("{e}"))?;
            let (cat, artist) = (self.serve.catalogue().clone(), d.artist);
            let now = blocking(move || cat.hand_name(artist)).await?;
            Ok(if left_by(&d, c.id.0, now.as_ref()) { Shows::Applied } else { Shows::NotApplied })
        })
    }

    fn undo<'a>(&'a self, _path: &'a Commands, c: &'a Change, by: &'a Viewer, _parts: Option<&'a [String]>) -> Boxed<'a, Result<Undone, Failed>> {
        Box::pin(async move {
            let d: RenameData = serde_json::from_str(&c.data).map_err(|e| Failed::Error(anyhow::anyhow!("{e}").into()))?;
            let (serve, id) = (self.serve.clone(), c.id.0);
            let who = Some(by.account.clone()).filter(|a| !a.is_empty());
            let undone = cratarr_core::run::spawn_blocking(move || -> Result<bool> {
                let now = serve.catalogue().hand_name(d.artist)?;
                // A change on top (another rename, a Reset since) changes nothing (CP5).
                if !left_by(&d, id, now.as_ref()) {
                    return Ok(false);
                }
                set_name(&serve, d.artist, d.before.as_deref(), who.as_deref(), None)?;
                Ok(true)
            })
            .await
            .map_err(|e| Failed::Error(anyhow::anyhow!("{e}").into()))?
            .map_err(|e| Failed::Error(e.into()))?;
            if !undone {
                return Err(Failed::Refused(Refusal::ChangedSince(None)));
            }
            Ok(Undone { rev: None, redo: None, records: Vec::new() })
        })
    }
}

/// Two artists joined by hand (MATCH.8): `from` into `into`, an administrator's command on the one path, with one Undo; nothing
/// written into a file, nothing asked outside.
pub struct Join {
    pub serve: Arc<Serve>,
    pub from: i64,
    pub into: i64,
}

/// The catalogue's mark that 0.19.1's step ran (`join_id_twins`).
pub const JOINS_0191: &str = "joins_0191";

/// 0.19.1's step (the owner, 2026-12-08: "the rows made so far are joined by the upgrade's step"): each second artist a file's credit
/// made of one artist's name (an ID3v1 trailer's "YIN YIN" beside "YĪN YĪN"; a "Curren$y" read twice) joined into the artist holding
/// the id (`Catalogue::id_twins_now`), each as a hand join is (MATCH.8: the user data's rows moved too) but as Cratarr's own work, a
/// Change in the journal with its Undo. Once: its mark is set when every join was tried; a start with the ids lost waits. Run after
/// a start's first build, so a join's refresh follows it. How many were joined.
pub async fn join_id_twins(app: &crate::app::App, serve: Arc<Serve>) -> Result<usize> {
    let cat = serve.catalogue().clone();
    let pairs = {
        let cat = cat.clone();
        // Off the workers (ST1.6): its marks and its pairs read on a blocking thread.
        cratarr_core::run::spawn_blocking(move || twins_due(&cat)).await??
    };
    let Some(pairs) = pairs else { return Ok(0) };
    let mut joined = 0;
    for (from, into) in pairs {
        if join_twin(app, &serve, from, into).await {
            joined += 1;
        }
    }
    cratarr_core::run::spawn_blocking(move || cat.set_meta(JOINS_0191, "1")).await?;
    Ok(joined)
}

/// `join_id_twins`' pairs, none where its step ran already or the ids are lost (it waits for them). Blocking.
fn twins_due(cat: &cratarr_store::catalogue::Catalogue) -> Result<Option<Vec<(i64, i64)>>> {
    if cat.ids_lost() || cat.meta(JOINS_0191).is_some() {
        return Ok(None);
    }
    Ok(Some(cat.id_twins_now()?))
}

/// One of `join_id_twins`' joins, Cratarr's own, said in the log: whether it was made.
async fn join_twin(app: &crate::app::App, serve: &Arc<Serve>, from: i64, into: i64) -> bool {
    let (artist, holder) = (cratarr_library::ids::artist(from), cratarr_library::ids::artist(into));
    let join = Join { serve: serve.clone(), from, into };
    let made = app.commands.run(&Viewer::cratarr(), None, &join).await;
    match &made {
        Ok(_) => said_joined(&artist, &holder),
        Err(e) => said_not_joined(&artist, &holder, e),
    }
    made.is_ok()
}

/// A twin's join made, in the log. Apart from `join_twin`: a tracing macro's expansion is most of a function's complexity score.
fn said_joined(artist: &str, holder: &str) {
    tracing::info!("0.19.1: {artist} joined into {holder} (one artist's name, its files' id)");
}

/// A twin's join refused, in the log, with why.
fn said_not_joined(artist: &str, holder: &str, why: &dyn std::fmt::Display) {
    tracing::warn!("0.19.1: {artist} not joined into {holder}: {why}");
}

/// What a join keeps for its Undo: what it moved in the catalogue and in the user data.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct JoinData {
    catalogue: cratarr_store::catalogue::Joined,
    userdata: cratarr_store::userdata::UserJoined,
}

/// A join's answer: the artist joined and the one it is now.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(rename = "ArtistJoined", export))]
pub struct Joined {
    pub artist: String,
    pub into: String,
}

/// The records a join or its Undo touched: each owed to the change log (their lines name the artists), the library built.
fn after_join(serve: &Serve, records: &[i64]) -> Result<()> {
    let cat = serve.catalogue();
    cat.owe_records(records)?;
    serve.refresh(cratarr_core::run::job::ByHand::hand_edit().into())?;
    Ok(())
}

impl Command for Join {
    type Result = Joined;

    fn kind(&self) -> ChangeKind {
        ChangeKind::ArtistJoin
    }

    fn decide(&self, v: &Viewer) -> Decision {
        cratarr_domain::artist::decide(v, cratarr_domain::artist::Action::Join, true)
    }

    fn plan<'a>(&'a self, _v: &'a Viewer) -> Boxed<'a, Result<Plan<Joined>, ToggleError>> {
        Box::pin(async move {
            if self.from == self.into {
                return Err(ToggleError::BadSettings(said::JOIN_ITSELF.into()));
            }
            let (cat, from, into) = (self.serve.catalogue().clone(), self.from, self.into);
            let (a, b, name) = blocking(move || Ok((cat.artist_state(ArtistId::from_raw(from))?, cat.artist_state(ArtistId::from_raw(into))?, cat.artist_named(ArtistId::from_raw(from))?.map(|n| n.name)))).await?;
            for state in [a, b] {
                match state {
                    ArtistState::Known => {}
                    ArtistState::Never => return Err(ToggleError::NotFound(said::UNKNOWN.into())),
                    ArtistState::Merged { .. } => return Err(ToggleError::Refused(said::JOIN_ITSELF.into())),
                    ArtistState::Forgotten { .. } => return Err(ToggleError::Refused(said::NO_LONGER.into())),
                }
            }
            Ok(Plan::Change(Planned {
                object: cratarr_library::ids::artist(from),
                name: format!("Joined {}", name.unwrap_or_default()),
                data: serde_json::to_value((from, into)).map_err(|e| anyhow::anyhow!("{e}"))?,
            }))
        })
    }

    fn apply<'a>(&'a self, _v: &'a Viewer, id: ChangeId, _planned: &'a Planned) -> Boxed<'a, Result<Applied<Joined>, ToggleError>> {
        Box::pin(async move {
            let (serve, from, into) = (self.serve.clone(), self.from, self.into);
            let joined = blocking(move || -> Result<bool> {
                // ENT.11 (c): one transaction decides; an artist forgotten meanwhile refuses it, never half of each.
                let cat = serve.catalogue();
                let Some(catalogue) = cat.join_artists(from, into, cratarr_store::app::moment::now_secs())? else { return Ok(false) };
                let userdata = serve.userdata.join_artists(&cratarr_library::ids::artist(from), &cratarr_library::ids::artist(into))?;
                // What it moved, kept by its Change for its Undo.
                cat.keep_join(id.0, &serde_json::to_string(&JoinData { catalogue: catalogue.clone(), userdata })?)?;
                let mut records = catalogue.moved.clone();
                records.extend(catalogue.dropped.iter().map(|d| d.record));
                after_join(&serve, &records)?;
                Ok(true)
            })
            .await?;
            if !joined {
                return Err(ToggleError::Refused(said::NO_LONGER.into()));
            }
            Ok(Applied { result: Joined { artist: cratarr_library::ids::artist(from), into: cratarr_library::ids::artist(into) }, rev: None, records: Vec::new() })
        })
    }
}

/// Artists whose names fold alike kept apart by hand (class 1 of the 0.19.1 artist audit, the owner 2026-12-08: Keep apart):
/// they are two (or more), Health's Artists perhaps one lists them no more; an administrator's command on the one path, with
/// one Undo; nothing joined, nothing written into a file, nothing asked outside.
pub struct KeepApart {
    pub serve: Arc<Serve>,
    pub artists: Vec<ArtistId>,
}

/// A Keep apart's answer: the artists kept apart (`ar-<n>`), in order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(rename = "ArtistsKeptApart", export))]
pub struct KeptApart {
    pub artists: Vec<String>,
}

impl KeepApart {
    fn ids(&self) -> Vec<i64> {
        let mut ids: Vec<i64> = self.artists.iter().map(|a| a.number()).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

impl Command for KeepApart {
    type Result = KeptApart;

    fn kind(&self) -> ChangeKind {
        ChangeKind::ArtistsKeptApart
    }

    fn decide(&self, v: &Viewer) -> Decision {
        cratarr_domain::artist::decide(v, cratarr_domain::artist::Action::Join, true)
    }

    fn plan<'a>(&'a self, _v: &'a Viewer) -> Boxed<'a, Result<Plan<KeptApart>, ToggleError>> {
        Box::pin(async move {
            let ids = self.ids();
            if ids.len() < 2 {
                return Err(ToggleError::BadSettings("Keep apart takes two artists or more.".into()));
            }
            let (cat, asked) = (self.serve.catalogue().clone(), ids.clone());
            let (states, name) = blocking(move || {
                let states = asked.iter().map(|a| cat.artist_state(ArtistId::from_raw(*a))).collect::<Result<Vec<_>>>()?;
                Ok((states, cat.artist_named(ArtistId::from_raw(asked[0]))?.map(|n| n.name)))
            })
            .await?;
            for state in states {
                match state {
                    ArtistState::Known => {}
                    ArtistState::Never => return Err(ToggleError::NotFound(said::UNKNOWN.into())),
                    ArtistState::Merged { .. } | ArtistState::Forgotten { .. } => return Err(ToggleError::Refused(said::NO_LONGER.into())),
                }
            }
            Ok(Plan::Change(Planned {
                object: cratarr_library::ids::artist(ids[0]),
                name: format!("Kept apart {}", name.unwrap_or_default()),
                data: serde_json::to_value(&ids).map_err(|e| anyhow::anyhow!("{e}"))?,
            }))
        })
    }

    fn apply<'a>(&'a self, _v: &'a Viewer, id: ChangeId, _planned: &'a Planned) -> Boxed<'a, Result<Applied<KeptApart>, ToggleError>> {
        Box::pin(async move {
            let (serve, ids) = (self.serve.clone(), self.ids());
            let kept = self.artists.clone();
            blocking(move || serve.catalogue().keep_apart(&kept, id.0, cratarr_store::app::moment::now_secs())).await?;
            Ok(Applied { result: KeptApart { artists: ids.into_iter().map(cratarr_library::ids::artist).collect() }, rev: None, records: Vec::new() })
        })
    }
}

/// A Keep apart's Undo: the pairs its Change kept let go, listed again where they still fold alike (CP5: gone already, refused).
pub struct KeepApartKind {
    pub serve: Arc<Serve>,
}

impl Undoable for KeepApartKind {
    fn kind(&self) -> ChangeKind {
        ChangeKind::ArtistsKeptApart
    }

    fn may(&self, v: &Viewer, _c: &Change) -> Decision {
        cratarr_domain::artist::decide(v, cratarr_domain::artist::Action::Join, true)
    }

    fn shows<'a>(&'a self, c: &'a Change) -> Boxed<'a, Result<Shows, ToggleError>> {
        Box::pin(async move {
            let (cat, id) = (self.serve.catalogue().clone(), c.id.0);
            let kept = blocking(move || cat.apart_kept_by(id)).await?;
            Ok(if kept { Shows::Applied } else { Shows::NotApplied })
        })
    }

    fn undo<'a>(&'a self, _path: &'a Commands, c: &'a Change, _by: &'a Viewer, _parts: Option<&'a [String]>) -> Boxed<'a, Result<Undone, Failed>> {
        Box::pin(async move {
            let (serve, id) = (self.serve.clone(), c.id.0);
            let let_go = cratarr_core::run::spawn_blocking(move || serve.catalogue().unkeep_apart(id))
                .await
                .map_err(|e| Failed::Error(anyhow::anyhow!("{e}").into()))?
                .map_err(|e| Failed::Error(e.into()))?;
            if let_go == 0 {
                return Err(Failed::Refused(Refusal::ChangedSince(None)));
            }
            Ok(Undone { rev: None, redo: None, records: Vec::new() })
        })
    }
}

/// A join's Undo (MATCH.8 (c), (g)): the artist known again with all it held, where the join is still what holds it (CP5).
pub struct JoinKind {
    pub serve: Arc<Serve>,
}

impl Undoable for JoinKind {
    fn kind(&self) -> ChangeKind {
        ChangeKind::ArtistJoin
    }

    fn may(&self, v: &Viewer, _c: &Change) -> Decision {
        cratarr_domain::artist::decide(v, cratarr_domain::artist::Action::Join, true)
    }

    fn shows<'a>(&'a self, c: &'a Change) -> Boxed<'a, Result<Shows, ToggleError>> {
        Box::pin(async move {
            let (from, into): (i64, i64) = serde_json::from_str(&c.data).map_err(|e| anyhow::anyhow!("{e}"))?;
            let (cat, id) = (self.serve.catalogue().clone(), c.id.0);
            let (state, kept) = blocking(move || Ok((cat.artist_state(ArtistId::from_raw(from))?, cat.join_kept(id)?.is_some()))).await?;
            Ok(if kept && state == (ArtistState::Merged { into }) { Shows::Applied } else { Shows::NotApplied })
        })
    }

    fn undo<'a>(&'a self, _path: &'a Commands, c: &'a Change, _by: &'a Viewer, _parts: Option<&'a [String]>) -> Boxed<'a, Result<Undone, Failed>> {
        Box::pin(async move {
            let (serve, id) = (self.serve.clone(), c.id.0);
            let undone = cratarr_core::run::spawn_blocking(move || -> Result<bool> {
                let Some(kept) = serve.catalogue().join_kept(id)? else { return Ok(false) };
                let d: JoinData = serde_json::from_str(&kept)?;
                if !serve.catalogue().unjoin_artists(&d.catalogue)? {
                    return Ok(false);
                }
                serve.userdata.unjoin_artists(&d.userdata)?;
                serve.catalogue().forget_join(id)?;
                let mut records = d.catalogue.moved.clone();
                records.extend(d.catalogue.dropped.iter().map(|x| x.record));
                after_join(&serve, &records)?;
                Ok(true)
            })
            .await
            .map_err(|e| Failed::Error(anyhow::anyhow!("{e}").into()))?
            .map_err(|e| Failed::Error(e.into()))?;
            if !undone {
                return Err(Failed::Refused(Refusal::ChangedSince(None)));
            }
            Ok(Undone { rev: None, redo: None, records: Vec::new() })
        })
    }
}

/// Whether the hand's name now is what a rename's Change `id` left: its own name, or none after its Reset.
fn left_by(d: &RenameData, id: i64, now: Option<&(String, Option<i64>)>) -> bool {
    match (now, &d.name) {
        (Some((name, change)), Some(set)) => name == set && *change == Some(id),
        (None, None) => true,
        _ => false,
    }
}
