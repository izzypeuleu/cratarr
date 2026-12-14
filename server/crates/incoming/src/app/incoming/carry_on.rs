//! Carry on playing (decision 0013): Keep and Replace move files, which the server then knows by new items. When the
//! album being moved is the one playing, the player goes on with the old item. Once the server drops it (Jellyfin's
//! real-time monitor does so about a minute after the files leave), the player's reports name an item that is gone:
//! the server cannot say what plays (header, voice and favourites lose track), and Jellyfin's database refuses those
//! reports. On 2026-10-13 its library work hung after them; why is not known, the refused reports were the only
//! anomaly (decision 0017).
//!
//! So the player stops right before the move (a stopped player reports nothing), the server hears of the new folders
//! at once and of the old ones only once the same track plays again, on its new item, from where it stopped, with the
//! rest of the album after it.

use cratarr_domain::ids::FolderKey;
use cratarr_core::run::Blocking;
use std::sync::Arc;

use super::{IncomingService, Told, tell_moved};
use cratarr_base::app::library::Library;
use cratarr_store::journal::Event;
use cratarr_store::serve::listener::Listener;

/// How long to wait for the server to have the moved files: the player is stopped meanwhile. A server that takes
/// longer has stopped processing changes (Jellyfin did, 2026-10-13).
const WAIT_SECS: u64 = 3 * 60;
/// How often to look.
const EVERY_SECS: u64 = 5;
/// Carry-on as a schedule on the runner (SCENARIOS-RN2 RN2.1): each player waiting for its moved album looked at every `EVERY_SECS`.
pub const CARRY_KIND: &str = "carry-on";
pub const CARRY_EVERY: std::time::Duration = std::time::Duration::from_secs(EVERY_SECS);

/// What was playing from an album about to move.
pub(super) struct Playing {
    source: String,
    /// The catalogue track playing, as it will be known after the move.
    track: i64,
    /// The server's item for it before the move (gone after it).
    old_item: String,
    at_secs: f64,
    paused: bool,
    /// When the position was read, epoch seconds.
    read_at: f64,
    duration_secs: Option<f64>,
    /// The album's tracks from this one on, in album order, as known after the move.
    rest: Vec<i64>,
    /// The player it plays on, as the source named it: stopped, looked at and carried on on, whichever is followed by
    /// then (0.9.8: stopped on the Salon tablet, it went on on Bedroom).
    player: Option<String>,
    /// Who hears it: which copy it plays from after the move is theirs to hear.
    who: Listener,
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Who a player plays for, as a stream of it was told: its owner, as the server the caller holds says.
fn listening_on(served: Option<&cratarr_served::serve::Serve>, player: Option<&str>) -> Listener {
    let Some(served) = served else { return Listener::default() };
    let owner = player.and_then(|name| cratarr_playing::app::playon::PlayOn::instance()?.owner_of(name));
    served.listener(owner.as_deref())
}

impl IncomingService {
    /// Stop the player before its album moves, keeping where it was. Best effort: when it cannot be stopped, carry-on
    /// still follows (and the position keeps running).
    pub(super) async fn hold(&self, p: &mut Playing, acting: &cratarr_core::serve::who::Acting) {
        let Some((_, s)) = self.lib.connected_sources().into_iter().find(|(id, _)| *id == p.source) else { return };
        if p.paused {
            return;
        }
        match s.transport_on(cratarr_store::source::Transport::Stop, p.player.as_deref(), acting).await {
            Ok(player) => {
                p.at_secs += now() - p.read_at;
                p.read_at = now();
                p.paused = true;
                tracing::info!("stopped {player} while its album moves, {:.0} s into the track", p.at_secs);
            }
            Err(e) => tracing::warn!("{}: could not stop the player before moving its album: {e:#}", p.source),
        }
    }

    /// What plays from an album about to move: `order` is its tracks in album order as known after the move,
    /// `before` maps each id a playing file may have now to its id after, `leaving` is the files about to go. `None` when none
    /// of them plays: a record's copies hold one track, and what plays from a copy that stays goes on undisturbed.
    pub(super) async fn playing_among(&self, order: &[i64], before: &[(i64, i64)], leaving: &[(i64, String)], acting: &cratarr_core::serve::who::Acting) -> Option<Playing> {
        let c = self.lib.catalogue();
        for (source, s) in self.lib.connected_sources() {
            let Ok(Some(p)) = s.now_playing(acting).await else { continue };
            let Some(after) = before_ids(before, c.blocking({ let source = source.to_owned(); let id = p.track.id.to_owned(); move |cat| Ok(cat.track_of_source(&source, &id)) }).await.ok().flatten().map(cratarr_domain::ids::TrackId::number)) else { continue };
            let Some(at) = order.iter().position(|t| *t == after) else { continue };
            let who = listening_on(self.lib.served().as_deref(), p.player.as_deref());
            let (cat, heard, asked, item, files) = (c.clone(), who.clone(), source.clone(), p.track.id.clone(), leaving.to_vec());
            if !cratarr_core::run::spawn_blocking(move || heard.hears_one_of(&cat, &asked, &item, &files)).await.unwrap_or(true) {
                continue;
            }
            let progress = p.progress.as_ref();
            return Some(Playing {
                source,
                track: after,
                old_item: p.track.id.clone(),
                at_secs: progress.map_or(0.0, |g| g.position_secs),
                paused: progress.is_some_and(|g| g.paused),
                read_at: now(),
                duration_secs: progress.and_then(|g| g.duration_secs),
                rest: order[at..].to_vec(),
                player: p.player.clone(),
                who,
            });
        }
        None
    }
}

/// A track's id on its source after the move: a server's new one, once it has the file; Cratarr's own the same, once
/// the file `who` hears is where the library says, which with another copy to play from is at once.
fn id_after(served: Option<&cratarr_served::serve::Serve>, c: &cratarr_store::catalogue::Catalogue, who: &Listener, source: &str, track: i64) -> Option<String> {
    if source != cratarr_base::source::cratarr::KIND.id {
        return c.source_id_of(source, cratarr_domain::ids::TrackId::from_raw(track));
    }
    let song = cratarr_rules::ids::song(track);
    let s = served?;
    let (folder, rel) = s.library.file_for(&song, &[], who).ok()??;
    let root = s.library.roots().into_iter().find(|(f, _)| *f == FolderKey::of_row(folder))?.1;
    std::path::Path::new(&root).join(rel).exists().then_some(song)
}

/// A playing file's track id after the move.
fn before_ids(before: &[(i64, i64)], track: Option<i64>) -> Option<i64> {
    let t = track?;
    before.iter().find(|(b, _)| *b == t).map(|(_, a)| *a)
}

/// A player waiting for its moved album, as the carry-on's schedule keeps it: the library, what plays, the album's title and its
/// moves (told to the servers once it is over), and since when it waits (epoch s).
struct Waiting {
    lib: Arc<Library>,
    p: Playing,
    title: String,
    moved: Vec<((i64, String), (i64, String))>,
    started: f64,
}

/// The players waiting for their moved albums.
static WAITING: std::sync::Mutex<Vec<Waiting>> = std::sync::Mutex::new(Vec::new());

/// After the move: wait in the background until the server has the new items, then play the track again from where
/// it is now, with the rest of the album after it; then tell the server the old folders are gone. Gives up (and tells
/// it) when the player moved on to something else, or after `WAIT_SECS`. The waiting is the carry-on's schedule's (`schedule`).
pub(super) fn carry_on(lib: Arc<Library>, p: Playing, event: &Event) {
    let (title, moved) = match event {
        Event::AlbumAdopted { title, moves, .. } => (title.clone(), moves.iter().map(|m| (m.from.clone(), m.to.clone())).collect()),
        Event::AlbumReplaced { title, moves, replaced, .. } => {
            (title.clone(), replaced.iter().chain(moves).map(|m| (m.from.clone(), m.to.clone())).collect())
        }
        // From someone's own music (RY01): the main library's old folder alone goes; the own copy stays where it was.
        Event::AlbumReplacedFromCopy { title, .. } => (title.clone(), super::replace::moved_pairs(event, false)),
        Event::AlbumRejected { .. } | Event::AlbumCopied { .. } => (String::new(), Vec::new()),
    };
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).push(Waiting { lib, p, title, moved, started: now() });
    // Begun by the server's start; begun here where it was not (one of its kind: a second is refused).
    let _ = schedule();
}

/// Carry-on as a schedule on the runner (SCENARIOS-RN2 RN2.1): every `EVERY_SECS`, a round a job only while a player waits for its
/// moved album, each looked at once a round (`look`); one over is told to the servers as gone.
pub fn schedule() -> Result<(), String> {
    let due = || async { (!WAITING.lock().unwrap_or_else(|e| e.into_inner()).is_empty()).then(|| (CARRY_KIND.to_string(), ())) };
    let work = |(), _| async {
        let waiting = std::mem::take(&mut *WAITING.lock().unwrap_or_else(|e| e.into_inner()));
        for w in waiting {
            if look(&w.lib, &w.p, w.started, &cratarr_core::serve::who::Acting::Cratarr).await {
                tell_moved(&w.lib, &w.title, &w.moved, Told::Gone).await;
            } else {
                WAITING.lock().unwrap_or_else(|e| e.into_inner()).push(w);
            }
        }
        Ok(())
    };
    cratarr_runner::runner().every_with(CARRY_KIND, cratarr_runner::When::every(CARRY_EVERY), due, work)
}

/// One look at a player waiting for its moved album: whether it is over (carried on, moved on to something else, or given up after
/// `WAIT_SECS`, `domain::rounds::carry_on_gives_up`), else it waits on.
async fn look(lib: &Arc<Library>, p: &Playing, started: f64, acting: &cratarr_core::serve::who::Acting) -> bool {
    if cratarr_domain::rounds::carry_on_gives_up(started, now(), WAIT_SECS as f64) {
        // Where "the server stopped processing changes" is told (decision 0013).
        tracing::warn!("{}: the moved track never appeared within {WAIT_SECS} s; the player stays stopped", p.source);
        lib.server_stuck(&p.source, &format!("moved files did not show up within {} min", WAIT_SECS / 60));
        return true;
    }
    let Some((_, s)) = lib.connected_sources().into_iter().find(|(id, _)| *id == p.source) else { return true };
    let (c, served) = (lib.catalogue(), lib.served());
    // Cratarr's own tracks keep their ids (0.9.6: waiting for a new one flagged it as stuck, its player stopped).
    let own = p.source == cratarr_base::source::cratarr::KIND.id;
    let new = id_after(served.as_deref(), &c, &p.who, &p.source, p.track).filter(|n| own || *n != p.old_item);
    if let Ok(Some(now_playing)) = s.now_playing_on(p.player.as_deref(), acting).await {
        let id = now_playing.track.id;
        if !own && Some(&id) == new.as_ref() {
            return true; // the server knows it again
        }
        if id != p.old_item && c.blocking({ let source = p.source.to_owned(); let id = id.to_owned(); move |cat| Ok(cat.track_of_source(&source, &id)) }).await.ok().flatten().is_some_and(|t| t.number() != p.track) {
            return true; // something else plays now
        }
    }
    if new.is_none() {
        return false;
    }
    let mut position = p.at_secs + if p.paused { 0.0 } else { now() - p.read_at };
    let mut rest = p.rest.clone();
    if p.duration_secs.is_some_and(|d| position >= d - 1.0) {
        // It ended meanwhile: the next one, from its start.
        rest.remove(0);
        position = 0.0;
    }
    let ids: Vec<String> = rest.iter().filter_map(|t| id_after(served.as_deref(), &c, &p.who, &p.source, *t)).collect();
    if ids.is_empty() {
        return true;
    }
    // A track that was paused comes back playing: it was stopped for the move, or paused by hand.
    match s.play_from_on(&ids, position, p.player.as_deref(), acting).await {
        Ok(player) => tracing::info!("carried on on {player} with the moved album, {position:.0} s in"),
        Err(e) => tracing::warn!("{}: could not carry on with the moved album: {e:#}", p.source),
    }
    true
}
