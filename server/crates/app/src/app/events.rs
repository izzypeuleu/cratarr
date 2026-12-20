//! The page's live channel (server-sent events): what plays and which playlists hold it, the conversion queue, Cratarr's
//! own players (Play On), a note when an album action changed a list, and the account's favourites as they change. Pages open one stream; each connection is sent only what changed for it.
//!
//! What plays is noticed by watching the servers' players: about once a second, and only while some page listens.
//! A server that cannot say cheaply what its players do (`Source::players`) is asked for the whole state every two
//! seconds instead, which is what the pages did themselves before.

use cratarr_domain::ids::AccountId;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::sync::broadcast;

use super::App;

/// How often the players are looked at while someone listens.
const WATCH: Duration = Duration::from_secs(1);
/// The state is sent again at least this often (a position drifts, another page changed a playlist).
const RESEND: Duration = Duration::from_secs(10);

/// One message on the channel: an SSE event name and its JSON data.
#[derive(Debug, Clone)]
pub struct Message {
    pub name: &'static str,
    pub data: String,
}

impl Message {
    fn of(name: &'static str, data: &impl Serialize) -> Option<Self> {
        serde_json::to_string(data).ok().map(|data| Self { name, data })
    }
}

/// Tells the connections that a player may have changed; runs the watcher while any listen.
pub struct PlayerWatch {
    tell: broadcast::Sender<()>,
}

impl Default for PlayerWatch {
    fn default() -> Self {
        Self { tell: broadcast::channel(16).0 }
    }
}

impl PlayerWatch {
    /// Listen; starts the watcher when this is the first.
    fn subscribe(&self, app: &Arc<App>) -> broadcast::Receiver<()> {
        let rx = self.tell.subscribe();
        if self.tell.receiver_count() == 1 {
            let (tell, app) = (self.tell.clone(), Arc::downgrade(app));
            cratarr_core::run::spawn(async move {
                let mut last: Vec<Option<String>> = Vec::new();
                while tell.receiver_count() > 0 {
                    let Some(app) = app.upgrade() else { return };
                    let mut now = Vec::new();
                    for (_, s) in app.library.connected_sources() {
                        // One watcher for every page: Cratarr's own work (no request's), as before.
                        now.push(s.players(&cratarr_core::serve::who::Acting::Cratarr).await.ok().flatten());
                    }
                    drop(app);
                    // Unknown (a server that cannot tell, or did not answer) counts as changed.
                    if now != last || now.iter().any(Option::is_none) {
                        let _ = tell.send(());
                        last = now;
                    }
                    tokio::time::sleep(if last.iter().any(Option::is_none) { 2 * WATCH } else { WATCH }).await;
                }
            });
        }
        rx
    }
}

/// One page's stream: the state for the source it follows, the queue, and list changes, from now on.
pub fn connect(app: &Arc<App>, follow: Option<String>, acting: &cratarr_core::serve::who::Acting) -> tokio::sync::mpsc::Receiver<Message> {
    let (out, rx) = tokio::sync::mpsc::channel::<Message>(16);
    let mut player = app.events.subscribe(app);
    let mut applied = app.journal.subscribe();
    let mut undone = app.journal.subscribe_undone();
    let mut jobs = app.incoming.subscribe_jobs();
    let mut arrived = app.incoming.subscribe_incoming();
    let mut collected = app.collection.subscribe();
    let mut players = app.play_on.subscribe();
    let mut tasks = cratarr_runner::runner().subscribe();
    // Health › Activity's jobs as they change (RN, administrators' only, R8): a patch per change, a step at most four a second.
    let mut activity = cratarr_runner::runner().subscribe_activity();
    // The account's favourites as they change, by any way (userdata `Starred`), where Cratarr's own library is open.
    let mut starred = app.served.as_ref().map(|s| s.userdata.subscribe_starred());
    // The account's requests as any way changes them (0.19.4): made, answered, withdrawn or closed.
    let mut requests = app.served.as_ref().map(|s| s.userdata.subscribe_requests());
    // The account's preferences as another of its devices changes them (decision 0101 point 14).
    let mut preferences = app.served.as_ref().map(|s| s.userdata.subscribe_preferences());
    // Albums' covers as they change (0.9.7): their new stamps.
    let mut covers = app.served.as_ref().map(|s| s.subscribe_covers());
    // Records a view shows as they change (LV3): the change log's rev and their ids.
    let mut records = app.served.as_ref().map(|s| s.subscribe_records());
    // Artists a view shows as they change (LVA.2): the catalogue's to every page; an account's heart and Out entries to its own.
    let mut artists = app.served.as_ref().map(|s| s.subscribe_artists());
    let mut artists_for = app.served.as_ref().map(|s| s.userdata.subscribe_artists_for());
    // Labels a view shows as they change (LVA.3's label row): the catalogue's to every page, a merged one naming where it went.
    let mut labels = app.served.as_ref().map(|s| s.subscribe_labels());
    // Single-track replacement's downloads as they go (0.9.8).
    let mut fetches = cratarr_requests::app::track_fetch::subscribe(&app.soulseek);
    // Runs changing the library's files (decision 0092), as they go.
    let mut runs = cratarr_incoming::app::file_runs::subscribe();
    // The library's words as they change, by any way (0.15, decision 0097).
    let mut words = cratarr_base::app::words::subscribe();
    // The account's favourites as the crates heard them anew (0.19.9): a crate list read while they were not known is read again.
    let mut crate_favourites = cratarr_playlists::app::playlists::subscribe_favourites();
    // Bandcamp pages whose artist's lookup changed (BCA.6), to every page.
    let mut bandcamp = cratarr_records::app::bandcamp_credit::subscribe();
    // Who the page is signed in as, handed to its channel's task.
    let (app, acting) = (app.clone(), acting.clone());
    cratarr_core::run::spawn(async move {
        // Whose tasks this page is told of (`app::tasks`): the account it is signed in as.
        let account = app.served.as_ref().and_then(|s| s.account_for(&acting));
        for t in account.as_ref().map(AccountId::as_str).map(|a| cratarr_runner::runner().of(a)).unwrap_or_default() {
            if let Some(m) = Message::of("task", &t)
                && out.send(m).await.is_err()
            {
                return;
            }
        }
        let mut sent = String::new();
        let send_state = async |sent: &mut String| -> bool {
            match app.playing.state(follow.as_deref(), &acting).await {
                Ok(view) => match Message::of("state", &view) {
                    Some(m) if m.data != *sent => {
                        *sent = m.data.clone();
                        out.send(m).await.is_ok()
                    }
                    _ => !out.is_closed(),
                },
                Err(e) => {
                    tracing::debug!("events: state: {e:#}");
                    !out.is_closed()
                }
            }
        };
        // The jobs this page is sent (G8): an administrator's every one, a user's their own.
        let admin = cratarr_served::serve::access::administering(app.served.as_deref(), &acting);
        let shown = |jobs: Vec<cratarr_incoming::app::JobView>| cratarr_incoming::app::incoming::shown_jobs(jobs, account.as_ref().map(AccountId::as_str), admin);
        if let Some(m) = Message::of("jobs", &shown(app.incoming.jobs()))
            && out.send(m).await.is_err()
        {
            return;
        }
        if !send_state(&mut sent).await {
            return;
        }
        // Cratarr's own players (Play On, decision 0031): their list now and on every change.
        let send_players = async || match Message::of("players", &app.play_on.list(&acting)) {
            Some(m) => out.send(m).await.is_ok(),
            None => true,
        };
        if !send_players().await {
            return;
        }
        // Whether the journal's two channels, the Incoming one and the Collection one still send (a closed one is left
        // alone).
        let mut open = [true; 4];
        let mut resend = tokio::time::interval(RESEND);
        resend.reset();
        let mut burst = Burst::default();
        let mut artist_burst = Burst::default();
        let mut label_burst = Burst::default();
        loop {
            let alive = tokio::select! {
                r = player.recv() => match r {
                    Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) => send_state(&mut sent).await,
                    Err(broadcast::error::RecvError::Closed) => false,
                },
                _ = resend.tick() => send_state(&mut sent).await,
                r = jobs.recv() => match r {
                    Ok(list) => match Message::of("jobs", &shown(list)) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Err(broadcast::error::RecvError::Lagged(_)) => match Message::of("jobs", &shown(app.incoming.jobs())) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Err(broadcast::error::RecvError::Closed) => false,
                },
                r = applied.recv(), if open[0] => changed(&out, r, &mut open[0], &["incoming", "playlists"]).await,
                r = undone.recv(), if open[1] => changed(&out, r, &mut open[1], &["incoming", "playlists"]).await,
                r = arrived.recv(), if open[2] => changed(&out, r, &mut open[2], &["incoming"]).await,
                r = collected.recv(), if open[3] => changed(&out, r, &mut open[3], &["collection"]).await,
                r = tasks.recv() => match r {
                    // Its own jobs, and the Cratarr-owned ones it follows (N8): never another's.
                    Ok(t) if account.as_ref().map(AccountId::as_str).is_some_and(|a| t.told_to(a)) => match Message::of("task", &t) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => true,
                    Err(broadcast::error::RecvError::Closed) => false,
                },
                r = activity.recv() => match r {
                    Ok(row) if cratarr_served::serve::access::administering(app.served.as_deref(), &acting) => match Message::of("activity", &row) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => true,
                    Err(broadcast::error::RecvError::Closed) => false,
                },
                r = players.recv() => match r {
                    Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) => send_players().await,
                    Err(broadcast::error::RecvError::Closed) => false,
                },
                r = fetches.recv() => match r {
                    Ok(t) if cratarr_served::serve::access::administering(app.served.as_deref(), &acting) => match Message::of("fetch", &t) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => true,
                    Err(broadcast::error::RecvError::Closed) => false,
                },
                r = words.recv() => match r {
                    Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) => match Message::of("changed", &serde_json::json!({ "area": "words" })) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Err(broadcast::error::RecvError::Closed) => false,
                },
                r = crate_favourites.recv() => match r {
                    Ok(user) if user.as_deref() == account.as_ref().map(AccountId::as_str) => match Message::of("changed", &serde_json::json!({ "area": "crates" })) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    // Lagged: who was told is not known, so every page reads its crates again.
                    Err(broadcast::error::RecvError::Lagged(_)) => match Message::of("changed", &serde_json::json!({ "area": "crates" })) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Ok(_) => true,
                    Err(broadcast::error::RecvError::Closed) => false,
                },
                r = bandcamp.recv() => match r {
                    Ok(page) => send_told(&out, bandcamp_told(Some(&page))).await,
                    Err(broadcast::error::RecvError::Lagged(_)) => send_told(&out, bandcamp_told(None)).await,
                    Err(broadcast::error::RecvError::Closed) => false,
                },
                r = runs.recv() => match r {
                    Ok(s) if cratarr_served::serve::access::administering(app.served.as_deref(), &acting) => match Message::of("file_run", &s) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => true,
                    Err(broadcast::error::RecvError::Closed) => false,
                },
                r = async {
                    match starred.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => match r {
                    // Each of the account's hearts at once, then the state (the player's heart) without waiting.
                    Ok(s) if account.as_ref().map(AccountId::as_str) == Some(s.user.as_str()) => {
                        let mut ok = true;
                        for source in app.library.own_sources() {
                            let told = serde_json::json!({ "source": source, "kind": s.kind, "items": s.items, "on": s.on });
                            if let Some(m) = Message::of("favourite", &told) {
                                ok = ok && out.send(m).await.is_ok();
                            }
                        }
                        ok && send_state(&mut sent).await
                    }
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => true,
                    Err(broadcast::error::RecvError::Closed) => {
                        starred = None;
                        true
                    }
                },
                r = async {
                    match preferences.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => match r {
                    // Only to the account's own pages: which preference changed, the page reads them again.
                    Ok(p) if account.as_ref().map(AccountId::as_str) == Some(p.account.as_str()) => {
                        match Message::of("changed", &serde_json::json!({ "area": "preferences", "key": p.key })) {
                            Some(m) => out.send(m).await.is_ok(),
                            None => true,
                        }
                    }
                    Ok(_) => true,
                    // Some went by unheard: whichever they were, the page reads them all again.
                    Err(broadcast::error::RecvError::Lagged(_)) => match Message::of("changed", &serde_json::json!({ "area": "preferences" })) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Err(broadcast::error::RecvError::Closed) => {
                        preferences = None;
                        true
                    }
                },
                r = async {
                    match requests.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => match r {
                    Ok(c) => match requests_told(&c, account.as_ref()) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    // Some went by unheard, whosever they were: this page reads its requests again.
                    Err(broadcast::error::RecvError::Lagged(_)) => match Message::of("changed", &serde_json::json!({ "area": "requests" })) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Err(broadcast::error::RecvError::Closed) => {
                        requests = None;
                        true
                    }
                },
                r = async {
                    match records.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => match r {
                    Ok(c) => match records_told(&c, &mut burst, std::time::Instant::now()) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    // Some went by unheard: the page reads the records on screen again.
                    Err(broadcast::error::RecvError::Lagged(_)) => match Message::of("changed", &serde_json::json!({ "stale": "record" })) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Err(broadcast::error::RecvError::Closed) => {
                        records = None;
                        true
                    }
                },
                r = async {
                    match artists.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => match r {
                    Ok(c) => match artists_told(&c, &mut artist_burst, std::time::Instant::now()) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    // Some went by unheard: the page reads the artists on screen again.
                    Err(broadcast::error::RecvError::Lagged(_)) => match Message::of("changed", &serde_json::json!({ "store": "catalogue", "stale": "artist" })) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Err(broadcast::error::RecvError::Closed) => {
                        artists = None;
                        true
                    }
                },
                r = async {
                    match labels.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => match r {
                    Ok(c) => match labels_told(&c, &mut label_burst, std::time::Instant::now()) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Err(broadcast::error::RecvError::Lagged(_)) => match Message::of("changed", &serde_json::json!({ "store": "catalogue", "stale": "label" })) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Err(broadcast::error::RecvError::Closed) => {
                        labels = None;
                        true
                    }
                },
                r = async {
                    match artists_for.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => match r {
                    // Only to the account's own pages (LVA.2: its heart, its Out entry).
                    Ok(a) if account.as_ref().map(AccountId::as_str) == Some(a.user.as_str()) => match account_told(&a) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Ok(_) => true,
                    Err(broadcast::error::RecvError::Lagged(_)) => match Message::of("changed", &serde_json::json!({ "store": "userdata", "stale": "artist" })) {
                        Some(m) => out.send(m).await.is_ok(),
                        None => true,
                    },
                    Err(broadcast::error::RecvError::Closed) => {
                        artists_for = None;
                        true
                    }
                },
                r = async {
                    match covers.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => match r {
                    Ok(changes) => covers_changed(&out, &app.library.own_sources(), &changes).await,
                    // Too many to tell one by one: the page reads every stamp again.
                    Err(broadcast::error::RecvError::Lagged(_)) => covers_changed(&out, &app.library.own_sources(), &[]).await,
                    Err(broadcast::error::RecvError::Closed) => {
                        covers = None;
                        true
                    }
                },
                () = out.closed() => false,
            };
            if !alive {
                return;
            }
        }
    });
    rx
}

/// An account's requests changed (0.19.4), told to that account's own pages alone as `changed { area: 'requests' }`: they read
/// what they show of its requests again (a Bandcamp album's Want made on another device). None to any other page.
fn requests_told(c: &cratarr_store::userdata::RequestsChanged, account: Option<&AccountId>) -> Option<Message> {
    if account != Some(&c.account) {
        return None;
    }
    Message::of("changed", &serde_json::json!({ "area": "requests" }))
}

/// `m` sent where there is one: whether the page still listens.
async fn send_told(out: &tokio::sync::mpsc::Sender<Message>, m: Option<Message>) -> bool {
    match m {
        Some(m) => out.send(m).await.is_ok(),
        None => true,
    }
}

/// A Bandcamp page whose artist's lookup changed (BCA.6, the owner 2026-12-11), told to every page as
/// `changed { area: 'bandcamp', page }`; a view of it reads again. None: some went by unheard, every Bandcamp view reads again.
fn bandcamp_told(page: Option<&str>) -> Option<Message> {
    match page {
        Some(page) => Message::of("changed", &serde_json::json!({ "area": "bandcamp", "page": page })),
        None => Message::of("changed", &serde_json::json!({ "area": "bandcamp" })),
    }
}

/// Above this many records told in one second, the page is told the records are stale in place of their ids (LV12, the review's M4):
/// it reads what is on screen.
const RECORDS_ONE_BY_ONE: usize = 200;

/// How many records a stream told in the second it is in.
#[derive(Debug, Default)]
struct Burst {
    since: Option<std::time::Instant>,
    told: usize,
}

/// What a stream is told of records changed (LV3, LV12): `changed { rev, ids }`, every page alike (a record row is everyone's:
/// what one account alone sees, its hearts, comes as its favourites); past `RECORDS_ONE_BY_ONE` in a second, `changed { rev,
/// stale: "record" }` once that second. Pure.
fn records_told(c: &cratarr_served::serve::RecordsChanged, burst: &mut Burst, now: std::time::Instant) -> Option<Message> {
    told(c, burst, now, None, "record")
}

/// What a stream is told of artists changed (LVA.2, LVA.3, LVA.5), as records are: `changed { store: "catalogue", rev, ids }`, every
/// page alike, each id with what it is now (`changed`, `merged` with the artist it went `into`, `forgotten`); past
/// `RECORDS_ONE_BY_ONE` in a second, `changed { store: "catalogue", rev, stale: "artist" }` once that second, never a reset. Pure.
fn artists_told(c: &cratarr_served::serve::RecordsChanged, burst: &mut Burst, now: std::time::Instant) -> Option<Message> {
    told(c, burst, now, Some("catalogue"), "artist")
}

/// What a stream is told of labels changed (LVA.1's label twin, LVA.3's label row), as artists are: `changed { store: "catalogue", rev,
/// ids }`, each id with what it is now (`changed`, `merged` with the label it went `into`, `forgotten`); past `RECORDS_ONE_BY_ONE` in a
/// second, `changed { store: "catalogue", rev, stale: "label" }` once that second. Pure.
fn labels_told(c: &cratarr_served::serve::RecordsChanged, burst: &mut Burst, now: std::time::Instant) -> Option<Message> {
    told(c, burst, now, Some("catalogue"), "label")
}

/// What an account's own pages are told of an artist its view of changed (LVA.2: its heart, its Out entry): `changed { store:
/// "userdata", rev, ids }`. Pure.
fn account_told(a: &cratarr_store::userdata::ArtistFor) -> Option<Message> {
    Message::of("changed", &serde_json::json!({ "store": "userdata", "rev": a.rev, "ids": [{ "id": a.artist, "op": "changed" }] }))
}

/// `changed { rev, ids }` (with its `store` where given), or past `RECORDS_ONE_BY_ONE` in a second `changed { rev, stale }` once.
fn told(c: &cratarr_served::serve::RecordsChanged, burst: &mut Burst, now: std::time::Instant, store: Option<&str>, stale: &str) -> Option<Message> {
    if burst.since.is_none_or(|s| now.duration_since(s) >= std::time::Duration::from_secs(1)) {
        *burst = Burst { since: Some(now), told: 0 };
    }
    let before = burst.told;
    burst.told += c.ids.len();
    let mut said = if burst.told <= RECORDS_ONE_BY_ONE {
        serde_json::json!({ "rev": c.rev, "ids": c.ids })
    } else if before <= RECORDS_ONE_BY_ONE {
        serde_json::json!({ "rev": c.rev, "stale": stale })
    } else {
        // Told stale already this second: the page reads what is on screen once.
        return None;
    };
    if let Some(store) = store {
        said["store"] = store.into();
    }
    Message::of("changed", &said)
}

/// Above this many covers changed at once (a library restructured), the page is told to read every stamp again.
const COVERS_ONE_BY_ONE: usize = 200;

/// Covers changed: each told (`cover`: source, album, its stamp), or, for none or too many, all at once (`covers`: the
/// page reads `GET /api/covers/stamps` again).
async fn covers_changed(out: &tokio::sync::mpsc::Sender<Message>, sources: &[String], changes: &[cratarr_served::serve::CoverChange]) -> bool {
    for source in sources {
        if changes.is_empty() || changes.len() > COVERS_ONE_BY_ONE {
            if let Some(m) = Message::of("covers", &serde_json::json!({ "source": source }))
                && out.send(m).await.is_err()
            {
                return false;
            }
            continue;
        }
        for c in changes {
            if let Some(m) = Message::of("cover", &serde_json::json!({ "source": source, "album": c.album, "v": c.v }))
                && out.send(m).await.is_err()
            {
                return false;
            }
        }
    }
    true
}

/// An album action was applied or undone, or new albums arrived: the pages showing those `areas` read them again.
async fn changed<T: Clone>(
    out: &tokio::sync::mpsc::Sender<Message>,
    r: Result<T, broadcast::error::RecvError>,
    open: &mut bool,
    areas: &[&str],
) -> bool {
    if matches!(r, Err(broadcast::error::RecvError::Closed)) {
        *open = false; // the sender went away; the stream itself carries on
        return true;
    }
    for area in areas {
        if let Some(m) = Message::of("changed", &serde_json::json!({ "area": area }))
            && out.send(m).await.is_err()
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use cratarr_domain::ids::AccountId;
    use super::*;
    use cratarr_served::{serve::RecordChanged, serve::RecordsChanged};

    fn changed(rev: i64, ids: std::ops::Range<i64>) -> RecordsChanged {
        RecordsChanged { rev, ids: ids.map(|n| RecordChanged { id: format!("al-{n}"), op: "changed", into: None }).collect() }
    }

    fn data(m: Option<Message>) -> serde_json::Value {
        let m = m.expect("told");
        assert_eq!(m.name, "changed");
        serde_json::from_str(&m.data).unwrap()
    }

    /// BCA.6 (the owner, 2026-12-11): a Bandcamp page's lookup changed is told to every page with its page; some unheard, without.
    #[test]
    fn a_bandcamp_lookup_changed_is_told_to_every_page() {
        let page = "https://quay.bandcamp.com/album/tidewater";
        assert_eq!(data(bandcamp_told(Some(page))), serde_json::json!({ "area": "bandcamp", "page": page }));
        assert_eq!(data(bandcamp_told(None)), serde_json::json!({ "area": "bandcamp" }));
    }

    /// 0.19.4 (the owner, 2026-12-11): a request made, answered or withdrawn is told to its account's pages alone, as
    /// `changed { area: 'requests' }`, whichever way it changed; a write that changed nothing is told nothing.
    #[test]
    fn a_request_changed_is_told_to_its_accounts_pages() {
        use cratarr_store::userdata::{Request, UserData};
        let ud = UserData::open(None).unwrap();
        let mut told = ud.subscribe_requests();
        let ann = AccountId::from_raw("ann");
        let asked = Request {
            id: 0, user: ann.clone(), album_key: cratarr_domain::ids::AlbumKey::from_raw("k"), artist_key: "quay".into(), release_group: None,
            album: "Tidewater".into(), artist: "Quay".into(), year: None, cover: None, at: 1, status: "pending".into(), reason: None,
            decided_by: None, decided_at: None, fetched: None, record: None,
        };
        let id = ud.add_request(&asked).unwrap();
        assert!(ud.set_request_status(id, "pending", "approved", None, None).unwrap(), "answered");
        assert!(!ud.set_request_status(id, "pending", "declined", None, None).unwrap(), "read as pending, answered meanwhile: not written");
        assert!(ud.set_request_status(id, "approved", "cancelled", None, Some(&ann)).unwrap(), "withdrawn");
        let heard: Vec<_> = std::iter::from_fn(|| told.try_recv().ok()).collect();
        assert_eq!(heard.len(), 3, "made, answered, withdrawn; nothing for the write that changed nothing: {heard:?}");
        for c in &heard {
            assert_eq!(c.account, ann);
            assert_eq!(data(requests_told(c, Some(&ann))), serde_json::json!({ "area": "requests" }));
            assert!(requests_told(c, Some(&AccountId::from_raw("bob"))).is_none(), "never to another's pages");
            assert!(requests_told(c, None).is_none(), "nor to no one's");
        }
    }

    /// LV3: a record's change is told as `changed { rev, ids }`, the same to every stream: a record row is everyone's (the log's
    /// `account` ''), and what one account alone sees, its hearts, is its favourites' (the starred channel, to its pages alone). A
    /// merged record names where it went.
    #[test]
    fn a_change_is_told_to_whose_view_it_changes() {
        let night_ferry = RecordsChanged { rev: 140, ids: vec![RecordChanged { id: "al-42".into(), op: "changed", into: None }] };
        let now = std::time::Instant::now();
        let told: Vec<serde_json::Value> = ["root", "alice", "bob"].iter().map(|_| data(records_told(&night_ferry, &mut Burst::default(), now))).collect();
        for t in &told {
            assert_eq!(t, &serde_json::json!({ "rev": 140, "ids": [{ "id": "al-42", "op": "changed" }] }));
        }
        let merged = RecordsChanged { rev: 141, ids: vec![RecordChanged { id: "al-21".into(), op: "merged", into: Some("al-20".into()) }] };
        assert_eq!(data(records_told(&merged, &mut Burst::default(), now))["ids"][0], serde_json::json!({ "id": "al-21", "op": "merged", "into": "al-20" }));
    }

    /// LV12 (kind 4): past 200 ids in a second, "records stale" in place of the ids, once that second; the next second, ids again.
    /// Never 11,000 ids in one message.
    #[test]
    fn a_burst_tells_records_stale() {
        let start = std::time::Instant::now();
        let mut burst = Burst::default();
        assert_eq!(data(records_told(&changed(100, 0..150), &mut burst, start))["ids"].as_array().unwrap().len(), 150);
        let stale = data(records_told(&changed(101, 150..11_000), &mut burst, start + std::time::Duration::from_millis(300)));
        assert_eq!(stale, serde_json::json!({ "rev": 101, "stale": "record" }));
        assert!(records_told(&changed(102, 11_000..11_010), &mut burst, start + std::time::Duration::from_millis(600)).is_none(), "told once that second");
        let later = data(records_told(&changed(103, 0..5), &mut burst, start + std::time::Duration::from_millis(1_200)));
        assert_eq!(later["ids"].as_array().unwrap().len(), 5, "a new second: ids again");
        // One burst alone past the limit: stale, never its ids.
        assert_eq!(data(records_told(&changed(104, 0..11_000), &mut Burst::default(), start))["stale"], "record");
    }

    /// SCENARIOS-DC3 LVA.2, LVA.3 (their server half): an artist's change is told to whose view it changes. A rename (the catalogue's)
    /// is told to every page as `{ store: "catalogue", rev, ids }`; a join as `merged` with the artist it went `into`, a forget as
    /// `forgotten`; alice's heart is told to her pages alone as `{ store: "userdata", rev, ids }`. Never an artist change no page is
    /// told; one account's heart told to another's. Red first: no artist is told.
    #[test]
    fn an_artist_change_is_told_to_whose_view_it_changes() {
        let now = std::time::Instant::now();
        let renamed = RecordsChanged { rev: 150, ids: vec![RecordChanged { id: "ar-231".into(), op: "changed", into: None }] };
        assert_eq!(data(artists_told(&renamed, &mut Burst::default(), now)), serde_json::json!({ "store": "catalogue", "rev": 150, "ids": [{ "id": "ar-231", "op": "changed" }] }));
        let joined = RecordsChanged {
            rev: 151,
            ids: vec![RecordChanged { id: "ar-262".into(), op: "merged", into: Some("ar-261".into()) }, RecordChanged { id: "ar-313".into(), op: "forgotten", into: None }],
        };
        assert_eq!(data(artists_told(&joined, &mut Burst::default(), now))["ids"], serde_json::json!([{ "id": "ar-262", "op": "merged", "into": "ar-261" }, { "id": "ar-313", "op": "forgotten" }]));
        let hers = cratarr_store::userdata::ArtistFor { user: AccountId::from_raw("alice"), rev: 152, artist: "ar-231".into() };
        assert_eq!(data(account_told(&hers)), serde_json::json!({ "store": "userdata", "rev": 152, "ids": [{ "id": "ar-231", "op": "changed" }] }));
    }

    /// LVA.5 (kind 8): a burst of artists (the step and the first pass touching 4,000 in a minute): past about 200 ids a second, "artist
    /// lists stale" in place of the ids, once that second, never a reset; the next second, ids again. Never a device sent to read
    /// everything again by an artist burst. Red first: no artist is told.
    #[test]
    fn a_burst_of_artists_resets_no_device() {
        let artists = |rev: i64, ids: std::ops::Range<i64>| RecordsChanged { rev, ids: ids.map(|n| RecordChanged { id: format!("ar-{n}"), op: "changed", into: None }).collect() };
        let start = std::time::Instant::now();
        let mut burst = Burst::default();
        assert_eq!(data(artists_told(&artists(200, 0..150), &mut burst, start))["ids"].as_array().unwrap().len(), 150);
        let stale = data(artists_told(&artists(201, 150..4_000), &mut burst, start + std::time::Duration::from_millis(300)));
        assert_eq!(stale, serde_json::json!({ "store": "catalogue", "rev": 201, "stale": "artist" }), "stale, never a reset");
        assert!(artists_told(&artists(202, 4_000..4_010), &mut burst, start + std::time::Duration::from_millis(600)).is_none(), "told once that second");
        assert_eq!(data(artists_told(&artists(203, 0..5), &mut burst, start + std::time::Duration::from_millis(1_200)))["ids"].as_array().unwrap().len(), 5);
        // Records' bursts are their own: an artist burst leaves them told one by one.
        assert_eq!(data(records_told(&changed(204, 0..5), &mut Burst::default(), start))["ids"].as_array().unwrap().len(), 5);
    }
}
