//! Play On (decision 0031): the players Cratarr commands, and what each plays.
//!
//! A player is the Android app (android/). It keeps `GET /api/players/{name}/connect` open (server-sent events: the
//! commands for it) and reports what it plays with `PUT /api/players/{name}/state`. Home Assistant, or anything else,
//! reads `GET /api/players`, commands a player with `POST /api/players/{name}/command`, and is told of every change:
//! the player list is POSTed to each webhook (`GET`/`PUT /api/players/settings`, kept in `players.json`).
//!
//! Players live in memory: one whose connection is closed is offline; one not heard of since the start is unknown.

use cratarr_domain::ids::AccountId;
use std::collections::HashMap;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc};

use cratarr_rules::{How, QUEUE_MOST};
use cratarr_base::{app::queue_base::PlayedOn, app::queue_base::Repeat};
use super::queue::Queue;
use super::{radio::Autoplay, radio::from_old};
use cratarr_base::{app::radio_base::AutoplayMode, app::radio_base::Within};
use cratarr_rules::{radio::Mode as RadioMode, radio::RadioBy};
use cratarr_playlists::app::playlists::PlaylistService;
use cratarr_store::app::error::ToggleError;

mod along;
use cratarr_base::{app::along_base::FollowTarget, app::playon_base::AnnounceState, app::playon_base::Announcing, app::playon_base::AutoplayView, app::playon_base::Command, app::playon_base::Landing, app::playon_base::LinkView, app::playon_base::MovedTo, app::playon_base::Notice, app::playon_base::Output, app::playon_base::PlayerView, app::playon_base::PlayFrom, app::playon_base::QueueItem, app::playon_base::QueueTrack, app::playon_base::ReportedLink, app::playon_base::Sleep, app::playon_base::TrackIds};
use cratarr_base::app::playon_base::present;

/// A player not heard from (a report, the 30 s heartbeat) for this long is offline, even if its connection still looks
/// open: a device that lost power or the network leaves the connection open until a write fails, minutes later.
const LEASE: Duration = Duration::from_secs(75);
/// The players' leases looked at as a schedule on the runner (SCENARIOS-RN2 RN2.1), every 15 s.
pub const WATCH_KIND: &str = "players";
pub const WATCH_EVERY: Duration = Duration::from_secs(15);
/// A player not heard from for this long (longer than its 30 s heartbeat) gives way to another page of the same
/// account taking up its name.
const QUIET: Duration = Duration::from_secs(35);
/// A wind is counted on from its report at its speed this long at most (0.11.1: a driven player's wind shown as it is,
/// 2026-10-30): a winding player reports every quarter to third of a second (a page every 250 ms, the app every 300);
/// one silent longer has stopped or is late, and at tens of times its music's speed a guess carries it far.
const WIND_COUNTED: Duration = Duration::from_secs(2);
/// Changes reaching the webhooks within this long go out as one.
const SETTLE: Duration = Duration::from_millis(300);
/// A player back without its queue plays on only if it was heard this recently (an app updated, or crashed and started
/// again); gone longer, its queue comes back paused (the owner, 2026-11-04).
const PLAY_ON_WITHIN: Duration = Duration::from_secs(5 * 60);
/// How long a webhook may take to answer.
const WEBHOOK_TIMEOUT: Duration = Duration::from_secs(5);

/// What a player reports.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export, rename = "PlayerReport"))]
pub struct Report {
    /// The playing track's place in the queue; -1 with nothing loaded.
    pub index: i64,
    /// The entry that plays (decision 0033); apps from before it say only `index`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub entry: Option<String>,
    /// The queue's version in the last command the player took: a queue it reports from before Cratarr's latest edit
    /// reached it is not taken (that edit is on its way). Apps from before it leave it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub version: Option<u64>,
    /// Its repeat mode, as it applies it (it may change it itself: a new play turns repeat one off).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub repeat: Option<Repeat>,
    /// Its sleep timer, as it keeps it; none set (or one that fired) is left out or null.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional = nullable))]
    pub sleep: Option<Sleep>,
    /// Its Radio (decision 0036, amended): on or off. Apps from before the amendment report their Autoplay here, as an
    /// object; apps from before 0036 leave it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub radio: Option<ReportedRadio>,
    /// What its Radio's inserts are like, and how many follow each own track; left out: not said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub radio_by: Option<RadioBy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub radio_count: Option<u8>,
    /// Whether its Radio and Autoplay leave favourites out; left out: not said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub skip_favourites: Option<bool>,
    /// Its Autoplay: the setting, or null while off; left out: not said.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub autoplay: Option<Option<Autoplay>>,
    pub position_ms: u64,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    pub playing: bool,
    /// 0 to 100.
    #[serde(default = "full_volume")]
    pub volume: u8,
    #[serde(default)]
    pub ducked: bool,
    /// An announcement it plays or last played (Command::Announce): Home Assistant waits on it. Apps from before it
    /// leave it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub announce: Option<Announcing>,
    /// The whole queue when it changed since the last report; `None` keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub queue: Option<Vec<QueueTrack>>,
    /// Its own view of its link to Cratarr (decision 0045); apps from before it leave it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub link: Option<ReportedLink>,
    /// Why it does not play what it was told to: the device would not let it (decision 0031, amended 2026-10-19). Left
    /// out or null: nothing holds it back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub held: Option<String>,
    /// Tape rewind under way (0.9.10): `position_ms` goes back to the start as the clip plays, so it is not counted on
    /// from the report. Apps from before leave it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rewinding: bool,
    /// Asked to play from rest and not sounding yet (0.9.14, the owner: the waveform shows the truth, grey until it
    /// sounds). The tape's own stops and starts are not this. Apps from before leave it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starting: bool,
    /// How it moves (0075): track ms per ms, signed, and how fast that changes a second; a page following it counts on
    /// from them, as the app's own page does (the audit, 2026-10-29: the app sent them and they were dropped here).
    /// Players from before leave them out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub speed_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub accel_x: Option<f64>,
    /// Where its hold lands (0.11.1: a driven player's wind shown as it is, 2026-10-30), as a page says it while it holds;
    /// null once it holds no more. Left out: not said (apps and pages from before, a page in a group).
    #[serde(default, deserialize_with = "landing_said", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub landing: Option<Option<Landing>>,
    /// Radio or Autoplay found nothing for its playing track (RD1.4), while that stands; left out otherwise. One not read as a
    /// notice is none, and the report is still taken.
    #[serde(default, deserialize_with = "notice_said", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub notice: Option<Notice>,
    /// The direction knob as set (0.9.12): `L` backwards, `R` (or left out) forwards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub direction: Option<String>,
    /// Level the volume as the player has it (0.9.12): on, how a track not measured is taken, and what it turns the
    /// playing track down by now (dB, 0 or less). Players from before leave them out: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub levelling: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub level_unknown: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub level_db: Option<f64>,
    /// `device` while the app plays the device's own music (decision 0052, local mode): the rest of this report is that
    /// player's, and Cratarr's queue is left as it was. Left out: Cratarr's music, as ever.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub mode: Option<String>,
    /// In local mode, the track that plays (the device's own: Cratarr cannot serve it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub device_track: Option<DeviceTrack>,
    /// Where its sound goes now (decision 0033, amended 2026-10-19), as its app tells: left out by pages, Kodi and
    /// apps from before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub output: Option<Output>,
    /// Which queue it plays, and its name (decision 0033, amended): another id than Cratarr's is a queue the player
    /// started itself, and the one before is kept. Apps from before leave them out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub queue_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub queue_name: Option<String>,
}

/// A report's `landing` (0.11.1): left out, not said (`None`, its default); null, or one not read as a landing, none
/// (`Some(None)`): a report is never refused for it.
fn landing_said<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<Landing>>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(Some(serde_json::from_value(v).ok()))
}

fn notice_said<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Notice>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok())
}

/// A track of a device's own music, as its app tells it in local mode (decision 0052).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DeviceTrack {
    pub name: String,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub album: Option<String>,
}

/// A report's mode for the device's own music (decision 0052).
const DEVICE_MODE: &str = "device";

/// Why Cratarr refuses to change a device's queue in local mode (decision 0052).
const OWN_MUSIC: &str = "That device plays its own music.";

fn full_volume() -> u8 {
    100
}

/// A report's `radio`: Radio's switch, or (an app from before the amendment) its Autoplay as the radio was then.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(untagged)]
pub enum ReportedRadio {
    On(bool),
    Old(RadioState),
}

/// A player's radio as apps before the amendment report it: on with its mode and seed, or off. Taken as Autoplay.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct RadioState {
    pub on: bool,
    #[serde(default)]
    pub mode: RadioMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seed: Vec<String>,
    /// What it plays inside, when it does ("Play as radio"; decision 0094: the page's collection).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub within: Option<Within>,
}

/// How many tracks `play {library}` picks when not told.
const LIBRARY_PICK: usize = 100;

/// How long a player shows where its music went, unless it plays again first.
const MOVED_SHOWN: Duration = Duration::from_secs(5 * 60);

/// How many moves on Play On follows from a player to where its music is now (`PlayOn::moved_on`).
const MOVES_FOLLOWED: usize = 4;

/// A view as compared for news (a change pushed to the pages and the webhooks): its place moves on as counted and is no
/// news. Its speed is, in along's twentieths (0.11.1: a wind's speed changes as it goes; a group's drift in the third
/// decimal is no news), and how fast that changes is not.
fn still(v: &PlayerView) -> PlayerView {
    PlayerView { position_ms: 0, position_at: 0, seen: 0, speed_x: v.speed_x.map(|s| along::rate(Some(s)) as f64), accel_x: None, ..v.clone() }
}

/// Saved in `players.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct PlayOnSettings {
    /// Addresses the player list is POSTed to on every change (`{"players": [...]}`).
    #[serde(default)]
    pub webhooks: Vec<String>,
    /// Each player's speaker delay (decision 0037): how late its speaker sounds, in ms; in a group it plays that much
    /// earlier. Set with `PUT /api/players/{name}/delay`; kept when the webhooks are saved.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub delays: std::collections::BTreeMap<String, u16>,
    /// The players that have ever been in a group (the owner, 2026-10-24: only they need a speaker delay, so only they
    /// are listed for one); kept when the webhooks are saved, a player forgotten leaves it.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub grouped: std::collections::BTreeSet<String>,
    /// Kodis Cratarr plays on (their passwords are never shown: blank keeps the saved one).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kodi: Vec<super::kodi::KodiConfig>,
}

/// The Play On settings as the page sees them: no password, whether one is set, and Cratarr's address on the local
/// network as a Kodi's default `stream_from`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct PlayOnSettingsView {
    pub webhooks: Vec<String>,
    pub kodi: Vec<KodiView>,
    pub stream_default: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct KodiView {
    pub name: String,
    pub url: String,
    pub user: String,
    pub password_set: bool,
    pub stream_from: String,
}

/// The most a speaker delay can be (ms): well inside the group's buffer, which snapclient shortens by it.
pub const MAX_DELAY_MS: u16 = 500;

struct Entry {
    /// The open connection, as (its number, where its commands go).
    connection: Option<(u64, mpsc::Sender<String>)>,
    /// The id the player gave its connection (`X-Cratarr-Connection`; a page's own id), for the log (decision 0045).
    conn: Option<String>,
    /// Offline since, and how its last connection ended, and when (decision 0045).
    offline_since: Option<SystemTime>,
    ended: Option<(&'static str, SystemTime)>,
    seen: SystemTime,
    /// When its last report came (a connection is not one): whether it plays on when it comes back ([`PLAY_ON_WITHIN`]).
    reported: SystemTime,
    /// When it was last heard from, for the lease.
    heard: Instant,
    /// Cratarr's ids of the track that plays, looked up when it changes, with that track (`source`, `id`): shown only
    /// while it is still the one that plays, as a queue changed here first moves on before the player reports.
    ids: (Option<(String, String)>, TrackIds),
    /// Album ids from the tracks' own sources, for tracks queued without one (`source\nid` → album id).
    album_ids: HashMap<String, String>,
    report: Report,
    /// Its queue, held here (decision 0033).
    queue: Queue,
    /// When `report` came.
    at: Instant,
    /// Connected and not yet heard from: its first report says whether it came back without its queue.
    fresh: bool,
    /// The queue's version in the last edit told to the player: what a report must have seen to be taken.
    told: u64,
    /// Its queue was given back on this connection, and it has not reported since with the version that came with it.
    giving_back: bool,
    /// The entries of a queue handed over from it while it was offline (the handover's stop could not reach it): back
    /// and still playing one of them, it is stopped then.
    moved: Vec<String>,
    /// The leader of the group it plays in (itself when it leads), decision 0037.
    leader: Option<String>,
    /// When it joined its group, counted: the longest-joined leads when the leader leaves.
    joined: u64,
    kind: PlayerKind,
    /// A page's own id (one per browser tab), while a page is this player: another page may not take its name.
    page: Option<String>,
    /// The account it is a device of (decision 0051): only they play on it. None: from before accounts, the owner's.
    owner: Option<String>,
    /// Shared with everyone on this Cratarr (0.9.8, the owner): others see it and Play On to it as its owner does; its
    /// settings, log and removal stay its owner's (and administrators').
    shared: bool,
    /// What it shows the sync server it is (decision 0051), told it with its group; new with each start of Cratarr.
    secret: String,
    /// Its queues left behind, newest first (decision 0033, amended: queue history); a browser's too (0.12, the owner:
    /// a desktop app driven from the tablet showed none to switch back to).
    kept: Vec<Kept>,
    /// While it plays the device's own music (decision 0052, local mode): its last report then, and when it came.
    device: Option<(Report, Instant)>,
    /// Goes up whenever that list changes, so a page asks for it again.
    kept_version: u64,
    /// The player it follows (decision 0079), and whether its own listener paused it meanwhile (its pause and resume
    /// stay its own, the owner 2026-10-30).
    following: Option<FollowTarget>,
    held: bool,
    /// When it was last put in line (a play or a seek sent): its reports just after are not judged.
    lined: Option<Instant>,
    /// When it followed (epoch seconds: from, and until once it stopped), the latest last: a play it tells later is
    /// known as heard while following.
    follow_spans: Vec<(i64, Option<i64>)>,
    /// It was set following from away from home: where the music it follows moves, the shared-device fence is
    /// judged as then.
    follow_away: bool,
    /// Where a handover moved its music, and since when (`PlayerView::moved_to`).
    moved_to: Option<(MovedTo, Instant)>,
}

/// What a player is: the app; a Kodi (driven by Cratarr, app::kodi); a page in a browser, a player while it is open
/// (decision 0033; 0031 amended): it plays on its own, never in a group (no sync play there).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum PlayerKind {
    #[default]
    App,
    Kodi,
    Browser,
}

impl PlayerKind {
    fn name(self) -> &'static str {
        match self {
            PlayerKind::App => "app",
            PlayerKind::Kodi => "kodi",
            PlayerKind::Browser => "browser",
        }
    }

    /// Whether it sync plays, so a measure asks it what it plays (decision 0037): the app alone. A page never plays in a group
    /// (decision 0033), and a Kodi's driver answers no sample (app::kodi), so asking either only waits out the measure.
    fn syncs(self) -> bool {
        self == PlayerKind::App
    }
}

impl Entry {
    fn new() -> Self {
        Self {
            connection: None,
            conn: None,
            offline_since: None,
            ended: None,
            seen: SystemTime::now(),
            reported: UNIX_EPOCH,
            heard: Instant::now(),
            ids: (None, TrackIds::default()),
            album_ids: HashMap::new(),
            report: Report { index: -1, volume: 100, ..Report::default() },
            queue: Queue::default(),
            at: Instant::now(),
            fresh: false,
            told: 0,
            giving_back: false,
            moved: Vec::new(),
            leader: None,
            joined: 0,
            kind: PlayerKind::App,
            page: None,
            owner: None,
            shared: false,
            secret: new_secret(),
            kept: Vec::new(),
            kept_version: 0,
            device: None,
            following: None,
            held: false,
            lined: None,
            follow_spans: Vec::new(),
            follow_away: false,
            moved_to: None,
        }
    }

    /// Where its music went, while that is shown.
    fn moved_now(&self) -> Option<&MovedTo> {
        self.moved_to.as_ref().filter(|(_, since)| since.elapsed() < MOVED_SHOWN).map(|(m, _)| m)
    }

    /// The queue that plays, as it stands now, to be kept as it is left behind; none when there is none. A browser's
    /// too, as its reports gave it (0.12, amending decision 0033: its own list in the page stays, for when it is
    /// offline).
    fn standing(&self) -> Option<Kept> {
        if self.queue.tracks.is_empty() {
            return None;
        }
        let index = usize::try_from(self.index()).ok();
        let entry = index.and_then(|i| self.queue.tracks.get(i)).map(|t| t.entry.clone()).filter(|e| !e.is_empty());
        Some(Kept { queue: self.queue.clone(), entry, position_ms: self.position_now(), playing: self.report.playing, updated: now_secs() })
    }

    /// A queue left behind, kept: first, in place of an earlier copy of it; a queue from before gets an id and a name.
    /// At most `QUEUES` in all with the one that plays: the oldest not renamed goes first, a renamed one stays.
    fn keep(&mut self, k: Option<Kept>) {
        let Some(mut k) = k else { return };
        if k.queue.id.is_empty() {
            k.queue.id = super::queue::new_entry();
        }
        if k.queue.name.is_empty() {
            k.queue.name = name_of(&k.queue.tracks);
        }
        self.kept.retain(|x| x.queue.id != k.queue.id);
        self.kept.insert(0, k);
        while self.kept.len() >= QUEUES {
            let Some(oldest) = self.kept.iter().rposition(|x| !x.queue.renamed) else { break };
            self.kept.remove(oldest);
        }
        self.kept_version += 1;
    }

    /// The list a page shows: the queue that plays (marked) and those left behind, newest first.
    fn queues(&self) -> Vec<QueueItem> {
        let playing = (!self.queue.tracks.is_empty()).then(|| QueueItem {
            id: self.queue.id.clone(),
            name: if self.queue.name.is_empty() { name_of(&self.queue.tracks) } else { self.queue.name.clone() },
            tracks: self.queue.tracks.len(),
            from: self.queue.from.clone(),
            updated: self.queue.started,
            playing: true,
            played_on: self.queue.played_on.clone(),
        });
        let kept = self.kept.iter().map(|k| QueueItem {
            id: k.queue.id.clone(),
            name: k.queue.name.clone(),
            tracks: k.queue.tracks.len(),
            from: k.queue.from.clone(),
            updated: k.updated,
            playing: false,
            played_on: k.queue.played_on.clone(),
        });
        playing.into_iter().chain(kept).collect()
    }

    /// The place of the entry that plays: found by its entry where the player says it, else as the player counts.
    fn index(&self) -> i64 {
        let found = self.report.entry.as_deref().and_then(|e| self.queue.at(e));
        found.map_or(self.report.index, |i| i as i64)
    }

    fn online(&self) -> bool {
        self.connection.is_some() && self.heard.elapsed() < LEASE
    }

    /// Where it is in its track now: as it last reported, moved on by the time since while it plays and is there. A
    /// player gone away stays where it last said (2026-10-24: one left playing read 14.6 hours into a song, and a
    /// browser taken up again was told to start 36 minutes into a track of 2:23).
    fn position_now(&self) -> u64 {
        let on = self.online();
        if let Some((d, at)) = &self.device {
            let mut p = d.position_ms;
            if d.playing && on {
                p += at.elapsed().as_millis() as u64;
                if let Some(len) = d.duration_ms {
                    p = p.min(len);
                }
            }
            return p;
        }
        let r = &self.report;
        // A wind (0.11.1: a driven player's wind shown as it is, 2026-10-30): on at the speed it says, back or forth, so a
        // view made between its reports (another player's change, a page asking) shows where it is, not where it was.
        if let Some(v) = self.winding_at().filter(|_| on) {
            let ms = self.at.elapsed().min(WIND_COUNTED).as_millis() as f64;
            let p = (r.position_ms as f64 + v * ms).max(0.0) as u64;
            return r.duration_ms.map_or(p, |d| p.min(d));
        }
        let mut position_ms = r.position_ms;
        if r.playing && on && !r.rewinding {
            position_ms += self.at.elapsed().as_millis() as u64;
            if let Some(d) = r.duration_ms {
                position_ms = position_ms.min(d);
            }
        }
        position_ms
    }

    /// The speed it winds at, as it says (0.11.1): one other than its music's own (1) and other than still (0), in
    /// along's twentieths (a group's drift in the third decimal is its music's own), while it plays or winds. None
    /// otherwise, and for a player that says no speed: counted on as before.
    fn winding_at(&self) -> Option<f64> {
        let r = &self.report;
        let v = r.speed_x.filter(|v| v.is_finite())?;
        ((r.playing || r.rewinding) && !matches!(along::rate(Some(v)), 0 | 20)).then_some(v)
    }

    fn view(&self, name: &str, with_queue: bool) -> PlayerView {
        let mut v = self.cratarr_view(name, with_queue);
        // Local mode (decision 0052): the device's own music is what plays.
        if let Some((d, at)) = &self.device {
            let t = d.device_track.clone().unwrap_or_default();
            let mut position_ms = d.position_ms;
            if d.playing && self.online() {
                position_ms += at.elapsed().as_millis() as u64;
                if let Some(len) = d.duration_ms {
                    position_ms = position_ms.min(len);
                }
            }
            v.mode = DEVICE_MODE;
            v.state = if d.playing { "playing" } else { "paused" };
            (v.playing, v.position_ms, v.duration_ms, v.index, v.queue_length) = (d.playing, position_ms, d.duration_ms, -1, 0);
            // How that music moves, as its report says (none: the deck's speed is Cratarr's music's).
            (v.speed_x, v.accel_x, v.landing) = (d.speed_x, d.accel_x, d.landing.clone());
            (v.title, v.artist, v.album) = (Some(t.name).filter(|n| !n.is_empty()), t.artist, t.album);
            (v.track, v.ids, v.current_entry_id) = (None, TrackIds::default(), None);
            v.queue = with_queue.then(Vec::new);
        }
        v
    }

    /// The view of Cratarr's music on it.
    fn cratarr_view(&self, name: &str, with_queue: bool) -> PlayerView {
        let r = &self.report;
        let position_ms = self.position_now();
        let index = self.index();
        let track = usize::try_from(index).ok().and_then(|i| self.queue.tracks.get(i)).cloned().map(|mut t| {
            if t.album_id.is_none() {
                t.album_id = self.album_ids.get(&format!("{}\n{}", t.source, t.id)).cloned();
            }
            t
        });
        let secs = |t: SystemTime| t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        PlayerView {
            name: name.to_string(),
            online: self.online(),
            link: LinkView {
                offline_since: self.offline_since.filter(|_| !self.online()).map(secs),
                ended: self.ended.map(|(why, _)| why),
                ended_at: self.ended.map(|(_, at)| secs(at)),
                own: self.report.link.clone(),
            },
            state: if track.is_none() {
                "stopped"
            } else if r.playing {
                "playing"
            } else {
                "paused"
            },
            seen: self.seen.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            playing: r.playing,
            index,
            position_ms,
            position_at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
            duration_ms: r.duration_ms,
            volume: r.volume,
            ducked: r.ducked,
            announce: r.announce.clone(),
            held: r.held.clone(),
            rewinding: r.rewinding,
            starting: r.starting,
            // As it says them, for a page driving it to count on from (0.11.1: a driven player's wind shown as it is).
            speed_x: r.speed_x,
            accel_x: r.accel_x,
            landing: r.landing.clone(),
            // As it says it (RD1.4): a page steering it shows it once; none when its report leaves it out.
            notice: r.notice.clone(),
            direction: if r.direction.as_deref() == Some("L") { "L" } else { "R" },
            levelling: r.levelling.unwrap_or(false),
            level_unknown: r.level_unknown.clone(),
            level_db: r.level_db,
            output: r.output.clone(),
            queue_length: self.queue.tracks.len(),
            repeat: self.queue.repeat,
            shuffled: false,
            sleep: r.sleep.filter(|s| s.at_ms.is_some() || s.end_of_track),
            radio: self.queue.radio,
            radio_by: self.queue.radio_by,
            radio_count: self.queue.radio_count(),
            skip_favourites: self.queue.skip_favourites,
            autoplay: self.queue.autoplay.as_ref().map(|a| AutoplayView { mode: a.mode, albums: a.albums, restart: a.restart }),
            queue_version: self.queue.version,
            queue_started: self.queue.started,
            title: track.as_ref().map(|t| t.name.clone()),
            artist: track.as_ref().and_then(|t| t.artist.clone()),
            album: track.as_ref().and_then(|t| t.album.clone()),
            ids: if self.ids.0 == key(track.as_ref()) { self.ids.1.clone() } else { TrackIds::default() },
            current_entry_id: track.as_ref().map(|t| t.entry.clone()).filter(|e| !e.is_empty()),
            group: self.leader.clone(),
            delay_ms: 0,
            grouped: false,
            // Whose it is: set for the asking account (`whose_view`).
            shared: false,
            mine: true,
            owner: None,
            kind: self.kind.name(),
            track,
            queue: with_queue.then(|| self.queue.tracks.clone()),
            queues: Some(self.queues()),
            queues_version: self.kept_version,
            mode: "cratarr",
            following: self.following.clone(),
            // Others' and the requests: filled where all players are known (`view_in`, `list_for`).
            followers: Vec::new(),
            queue_requests: 0,
            moved_to: self.moved_now().cloned(),
        }
    }
}

impl PlayOn {
    /// Whose players the running request reaches (decision 0051): its account's own. `None`: every one, for Cratarr's own
    /// work (a task of its own, a signed link), and for the owner while signing in is off (one user, whose they all are). Read in
    /// its library's server (G2.2: handed, never looked up).
    pub fn whose(&self, acting: &cratarr_core::serve::who::Acting) -> Option<AccountId> {
        let served = self.lib.served()?;
        let acting_now = acting;
        let user = acting_now.account()?.to_string();
        if !served.sign_in_required() && served.users.owner().as_deref() == Some(user.as_str()) {
            return None;
        }
        Some(AccountId::from_raw(user))
    }

    /// The first administrator: a player from before accounts is theirs. Read in its library's server.
    fn first_owner(&self) -> Option<String> {
        self.lib.served().and_then(|s| s.users.owner())
    }
}

impl PlayOn {
    /// The account player `name` is of (one from before accounts: the first administrator's).
    fn account_of(&self, name: &str) -> Option<String> {
        self.entries().get(name).and_then(|e| e.owner.clone()).or_else(|| self.first_owner())
    }
}

/// Whether an account's settings arm Autoplay for a new queue, and with which mode and albums (0.9.5): `autoplay`'s
/// `arm` (absent: armed), its `mode` and `albums` as defaults; an old `autoplay: null` was Autoplay off: not armed.
fn armed(settings: &serde_json::Value) -> Option<(cratarr_base::app::radio_base::AutoMode, bool)> {
    let a = match settings.get("autoplay") {
        Some(serde_json::Value::Null) => return None,
        Some(a) => a.clone(),
        None => serde_json::json!({}),
    };
    if a["arm"].as_bool() == Some(false) {
        return None;
    }
    let mode = serde_json::from_value(a["mode"].clone()).unwrap_or_default();
    Some((mode, a["albums"].as_bool().unwrap_or(false)))
}

/// The id a name means among playlists, each (id, name, the asker's own) (X6): an id as it is; else the one of that very name, the
/// asker's own first, another's where it is the one alone of that name (Y12: two others' of one name are alike); else the one alone
/// of it regardless of capitals. None where none is, or several are alike: then no playlist is meant. Pure.
fn named_in(list: &[(String, String, bool)], asked: &str) -> Option<String> {
    if list.iter().any(|(id, ..)| id == asked) {
        return Some(asked.to_string());
    }
    let exact = |mine: bool| list.iter().filter(move |(_, name, own)| name == asked && *own == mine);
    if let Some((id, ..)) = exact(true).next() {
        return Some(id.clone());
    }
    let mut theirs = exact(false);
    match (theirs.next(), theirs.next()) {
        (Some((id, ..)), None) => return Some(id.clone()),
        (Some(_), Some(_)) => return None,
        _ => {}
    }
    let want = asked.to_lowercase();
    let mut like = list.iter().filter(|(_, name, _)| name.to_lowercase() == want);
    match (like.next(), like.next()) {
        (Some((id, ..)), None) => Some(id.clone()),
        _ => None,
    }
}

/// Whether the running request may announce (O2): an administrator, signed in or by a key that controls (Home Assistant's); Cratarr's
/// own work as `access::administering` has it, on `served` (its library's server).
fn may_announce(served: Option<&cratarr_served::serve::Serve>, acting: &cratarr_core::serve::who::Acting) -> bool {
    cratarr_served::serve::access::administering(served, acting) || matches!(*acting, cratarr_core::serve::who::Acting::Account { admin: true, scope: cratarr_core::serve::who::Scope::Control, .. })
}

/// Whether `e` is `user`'s (`first`: the first administrator's name).
fn belongs_to(e: &Entry, user: &str, first: Option<&str>) -> bool {
    e.owner.as_deref().or(first) == Some(user)
}

/// Whether the running request comes from away from home (`Who::home`): another user's shared device is theirs to
/// use from home only (the owner, 2026-10-29); its owner uses it from anywhere. Cratarr's own work is at home.
fn away(acting: &cratarr_core::serve::who::Acting) -> bool {
    matches!(*acting, cratarr_core::serve::who::Acting::Account { home: false, .. })
}

/// Whether `user` sees player `e` and plays on it, from where the request came from: theirs from anywhere, one shared
/// with everyone (0.9.8) from home only (`Err(Fenced)`), any other not at all (as if there were none).
fn reach(e: &Entry, user: &str, first: Option<&str>, away: bool) -> Result<(), ToggleError> {
    if belongs_to(e, user, first) {
        return Ok(());
    }
    match (e.shared, away) {
        (true, false) => Ok(()),
        (true, true) => Err(ToggleError::Fenced),
        (false, _) => Err(ToggleError::Refused(String::new())),
    }
}

/// The player `name` for whose it is to be: made theirs when new; another account's is refused (a name is one
/// player's, and one plays on one's own devices only).
fn claim<'a>(entries: &'a mut HashMap<String, Entry>, name: &str, whose: Option<&str>, first: Option<String>) -> Result<&'a mut Entry, ToggleError> {
    if let (Some(user), Some(e)) = (whose, entries.get(name))
        && !belongs_to(e, user, first.as_deref())
    {
        return Err(ToggleError::NameTaken(name.to_string()));
    }
    let e = entries.entry(name.to_string()).or_insert_with(Entry::new);
    if e.owner.is_none() {
        e.owner = whose.map(str::to_string);
    }
    Ok(e)
}

/// How long a player still named as a browser names itself stays known once offline (`PlayOn::expire_generic`).
const GENERIC_IDLE: Duration = Duration::from_secs(3600);

/// Whether a name is one a browser gives itself (lib/playOnTarget's `defaultBrowserName`, "Chrome on Android", with
/// `freeName`'s number when taken: "Chrome on Android 2", and `ownName`'s account when another account holds it: "Chrome on
/// Android (anna)"): no one chose it.
fn generic_name(name: &str) -> bool {
    // The account `ownName` adds off first (2026-12-01: one such player stayed listed for weeks, never forgotten).
    let mut base = name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).map_or(name, |(b, _)| b);
    // Its numbers off, however many a free name was given ("Edge on Windows 3 2 2").
    while let Some((b, _)) = base.rsplit_once(' ').filter(|(_, n)| n.parse::<u32>().is_ok()) {
        base = b;
    }
    let (browser, os) = base.split_once(" on ").map_or((base, None), |(b, o)| (b, Some(o)));
    ["Edge", "Firefox", "Chrome", "Safari", "Browser"].contains(&browser) && os.is_none_or(|o| ["Android", "iOS", "Windows", "Mac", "Linux"].contains(&o))
}

/// A player as seen: a player of a group that does not lead it shows what the group plays, with its own name, reach
/// and volume (decision 0037).
/// A view with whose it is for `user` (`None`: no accounts, everyone's own): `mine`, `shared`, and its owner where
/// it is another's.
/// Where its music went is shown only to one who may reach that player (the owner, 2026-10-30), from where they ask
/// (`away`).
fn whose_view(mut v: PlayerView, entries: &HashMap<String, Entry>, e: &Entry, user: Option<&str>, first: Option<&str>, away: bool) -> PlayerView {
    v.shared = e.shared;
    v.mine = user.is_none_or(|u| belongs_to(e, u, first));
    v.owner = (!v.mine).then(|| e.owner.clone().or_else(|| first.map(str::to_string))).flatten();
    v.moved_to = v.moved_to.filter(|m| user.is_none_or(|u| entries.get(&m.player).is_some_and(|y| reach(y, u, first, away).is_ok())));
    v
}

/// `first`: the first administrator (`PlayOn::first_owner`), whose a player from before accounts is.
fn view_in(entries: &HashMap<String, Entry>, name: &str, with_queue: bool, first: Option<String>) -> Option<PlayerView> {
    let e = entries.get(name)?;
    let own = e.view(name, with_queue);
    let leader = e.leader.as_deref().filter(|l| *l != name).and_then(|l| Some((l, entries.get(l)?)));
    let mut v = match leader {
        Some((l, le)) => PlayerView {
            name: own.name,
            online: own.online,
            link: own.link,
            seen: own.seen,
            volume: own.volume,
            ducked: own.ducked,
            held: own.held,
            output: own.output,
            // What the device is (a Kodi stays one, so it is never made a leader).
            kind: own.kind,
            following: own.following,
            moved_to: own.moved_to,
            ..le.view(l, with_queue)
        },
        None => own,
    };
    v.followers = along::followers_in(entries, name, first);
    Some(v)
}

/// The one PlayOn, for the Cratarr source's players (decision 0032), which plugins cannot be handed.
static INSTANCE: std::sync::OnceLock<Arc<PlayOn>> = std::sync::OnceLock::new();

pub struct PlayOn {
    entries: Mutex<HashMap<String, Entry>>,
    changed: broadcast::Sender<()>,
    connections: AtomicU64,
    /// Numbers the webhook POSTs: a receiver drops one older than the last it took.
    seq: AtomicU64,
    lib: Arc<cratarr_base::app::library::Library>,
    settings: Mutex<PlayOnSettings>,
    file: Option<PathBuf>,
    /// The queues, saved after every change (`queues.json`), so a player that comes back without one gets it back.
    queues_file: Option<PathBuf>,
    save: tokio::sync::Notify,
    playlists: Arc<PlaylistService>,
    /// Sync play's measurements, waiting for the players' samples (decision 0037, step 1).
    samples: super::together::Samples,
    /// Where groups' sound is (Snapcast's port, its buffer, the host when another), once Cratarr serves it (0037).
    sync_play: Mutex<Option<(u16, u32, Option<String>)>>,
    /// Counts joins, for who joined longest ago.
    joins: AtomicU64,
    /// The Kodi drivers running (stopped when the settings change).
    kodis: Mutex<Vec<tokio::task::AbortHandle>>,
    /// Cratarr's address on the local network (a Kodi's default `stream_from`).
    lan_base: Mutex<Option<String>>,
    /// Cratarr is stopping: the connections that end now end for that.
    stopping: AtomicBool,
    /// The app, for what a play names (app::play: one way to choose for every play); set once it is made.
    app: std::sync::OnceLock<std::sync::Weak<dyn super::playing_host::PlayingHost>>,
    /// Queue requests (decision 0079), kept in memory for two hours.
    pub requests: super::queue_requests::Requests,
    /// New requests waiting to be told to their leaders as one notice, by leader (decision 0079).
    asked: along::Asked,
}

/// A player's queue as saved, with where it was in it and whether it played.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(flatten)]
    queue: Queue,
    #[serde(default)]
    entry: Option<String>,
    #[serde(default)]
    position_ms: u64,
    #[serde(default)]
    playing: bool,
    /// When it was last heard (epoch s): a player gone longer than [`PLAY_ON_WITHIN`] gets its queue back paused, after a
    /// restart too. None kept (before 0.15): long ago.
    #[serde(default)]
    heard_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    shared: bool,
    /// Its queues left behind (decision 0033, amended).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    kept: Vec<Kept>,
    /// The player it follows, and when it followed (decision 0079).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    following: Option<FollowTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    follow_spans: Vec<(i64, Option<i64>)>,
}

/// The players' saved queues from `queues.json`'s text (decision 0033: a player's queue outlasts a restart), each read on its
/// own: one that will not read (a word no player writes, a field gone) is left out for its player alone and named, so it is
/// logged, never every player's queue lost with it. Err: the file is not a map of players at all.
fn saved_queues(text: &str) -> serde_json::Result<(HashMap<String, Saved>, Vec<(String, String)>)> {
    let all: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text)?;
    let (mut saved, mut unread) = (HashMap::with_capacity(all.len()), Vec::new());
    for (player, queue) in all {
        match serde_json::from_value::<Saved>(queue) {
            Ok(s) => {
                saved.insert(player, s);
            }
            Err(e) => unread.push((player, e.to_string())),
        }
    }
    Ok((saved, unread))
}

/// The players' saved queues from `file` at start (decision 0033), each player's read on its own (`saved_queues`). Where one
/// was left out, or the file will not read at all, the file is first copied beside it as [`UNREAD_QUEUES`], the latest only
/// (replaced each time, never growing copies): the first save writes only what came back, so without it what was left
/// out would be lost for good. The copy's path is logged with the warning.
fn read_saved_queues(file: &std::path::Path) -> HashMap<String, Saved> {
    let Ok(text) = std::fs::read_to_string(file) else { return HashMap::new() };
    let read = saved_queues(&text);
    let all_read = matches!(&read, Ok((_, unread)) if unread.is_empty());
    let kept = if all_read { String::new() } else { keep_unread(file) };
    match read {
        Ok((saved, unread)) => {
            for (player, error) in &unread {
                tracing::warn!(target: "playon", player, error, kept = kept.as_str(), "a saved queue that cannot be read is left out");
            }
            saved
        }
        Err(e) => {
            let error = e.to_string();
            tracing::error!(target: "playon", error, kept = kept.as_str(), "the saved queues cannot be read");
            HashMap::new()
        }
    }
}

/// Where the saved queues are kept aside when some of them would not read (`read_saved_queues`), beside `queues.json`.
const UNREAD_QUEUES: &str = "queues.unread.json";

/// `file` copied to [`UNREAD_QUEUES`] beside it, replacing the one there: its path, or empty where it could not be (logged).
fn keep_unread(file: &std::path::Path) -> String {
    let aside = file.with_file_name(UNREAD_QUEUES);
    match std::fs::copy(file, &aside) {
        Ok(_) => aside.display().to_string(),
        Err(e) => {
            let error = e.to_string();
            tracing::error!(target: "playon", error, "cannot keep the saved queues aside");
            String::new()
        }
    }
}

/// A queue left behind (decision 0033, amended: queue history), whole: its tracks with their entries, its repeat,
/// Radio and Autoplay, and where it stood (the entry that played, the position, whether it played).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    #[serde(flatten)]
    queue: Queue,
    #[serde(default)]
    entry: Option<String>,
    #[serde(default)]
    position_ms: u64,
    #[serde(default)]
    playing: bool,
    /// When it was left (epoch seconds).
    #[serde(default)]
    updated: u64,
}

/// Queues per player, with the one that plays (decision 0033, amended).
const QUEUES: usize = 20;
/// A queue's name, at most this many characters.
const QUEUE_NAME_MAX: usize = 100;
/// How many tracks a radio started here plays first (as the page's Autoplay asks at a time).
const RADIO_START: usize = 5;

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// A queue's name when none was given: its album's, else its artist's, else its first track's.
fn name_of(tracks: &[QueueTrack]) -> String {
    let own: Vec<&QueueTrack> = tracks.iter().filter(|t| t.lane.is_none()).collect();
    let own = if own.is_empty() { tracks.iter().collect() } else { own };
    let same = |f: fn(&QueueTrack) -> Option<&String>| {
        let first = own.first().and_then(|t| f(t))?;
        own.iter().all(|t| f(t) == Some(first)).then(|| first.clone())
    };
    same(|t| t.album.as_ref()).or_else(|| same(|t| t.artist.as_ref())).or_else(|| own.first().map(|t| t.name.clone())).unwrap_or_default()
}

/// A player known before a restart, as its saved queue makes it: offline until it connects.
fn entry_of(s: Saved) -> Entry {
    let mut e = Entry::new();
    e.report.index = s.entry.as_deref().and_then(|x| s.queue.at(x)).map_or(-1, |i| i as i64);
    e.report.entry = s.entry;
    e.report.position_ms = s.position_ms;
    e.report.playing = s.playing;
    e.reported = UNIX_EPOCH + Duration::from_secs(s.heard_at);
    e.queue = s.queue;
    if e.queue.id.is_empty() && !e.queue.tracks.is_empty() {
        (e.queue.id, e.queue.name) = (super::queue::new_entry(), name_of(&e.queue.tracks));
    }
    e.owner = s.owner;
    e.shared = s.shared;
    e.kept = s.kept;
    (e.following, e.follow_spans) = (s.following, s.follow_spans);
    e
}

/// A player's queue as it is saved.
fn saved_of(n: &str, e: &Entry) -> Saved {
    let v = e.view(n, false);
    let (queue, owner, kept) = (e.queue.clone(), e.owner.clone(), e.kept.clone());
    let (following, follow_spans) = (e.following.clone(), e.follow_spans.clone());
    let heard_at = e.reported.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    Saved { queue, entry: v.current_entry_id, position_ms: v.position_ms, playing: v.playing, heard_at, owner, shared: e.shared, kept, following, follow_spans }
}

/// Autoplay's within of Cratarr's own artist kept by a name alone (0.17's), and the song its queue plays where it does: what 0.18's
/// step resolves (UPG.7).
fn within_017<'q>(queue: &'q mut Queue, entry: Option<&str>) -> Option<(&'q mut Option<String>, String, Option<String>)> {
    let playing = entry.and_then(|x| queue.at(x)).and_then(|i| queue.tracks.get(i)).map(|t| t.id.clone());
    match queue.autoplay.as_mut()?.within.as_mut()? {
        Within::Artist { source, name, id, .. } if id.is_none() && source == cratarr_base::source::cratarr::KIND.id => Some((id, name.clone(), playing)),
        _ => None,
    }
}

impl PlayOn {
    /// 0.18's step, the queues' part (UPG.7, T-DC3-22): each queue's Autoplay within Cratarr's own artist kept by a name alone, a
    /// player's and those it left behind, given the artist `resolve` names for that name and the song its queue plays (none: left by
    /// name); `queues.json` written whole at once, the old kept once beside it as `queues.json.017`, then `after` heard. Each one
    /// resolved: (player, name, artist). What else a queue holds stays as it was.
    pub fn step_018_within(&self, resolve: &dyn Fn(&str, Option<&str>) -> Option<String>, after: &dyn Fn() -> Result<()>) -> Result<Vec<(String, String, String)>> {
        let mut resolved = Vec::new();
        let body = {
            let mut entries = self.entries();
            for (player, e) in entries.iter_mut() {
                let entry = e.report.entry.clone();
                let mut queues: Vec<(&mut Queue, Option<String>)> = vec![(&mut e.queue, entry)];
                queues.extend(e.kept.iter_mut().map(|k| (&mut k.queue, k.entry.clone())));
                for (queue, entry) in queues {
                    let Some((id, name, playing)) = within_017(queue, entry.as_deref()) else { continue };
                    if let Some(artist) = resolve(&name, playing.as_deref()) {
                        *id = Some(artist.clone());
                        resolved.push((player.clone(), name, artist));
                    }
                }
            }
            let saved: std::collections::BTreeMap<String, Saved> = entries.iter().map(|(n, e)| (n.clone(), saved_of(n, e))).collect();
            serde_json::to_string(&saved)?
        };
        if let Some(file) = &self.queues_file {
            let old = file.with_extension("json.017");
            if file.exists() && !old.exists() {
                std::fs::copy(file, &old).with_context(|| format!("keeping {}", old.display()))?;
            }
            write_private(file, &body)?;
        }
        after()?;
        if !resolved.is_empty() {
            self.changed();
        }
        Ok(resolved)
    }

    /// Tests elsewhere: a player's queue as `queues.json` kept it (its JSON as given), known as a restart knows it, and in the file
    /// where there is a data folder (as a copy of an older Cratarr's data holds it).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn keep_for_tests(&self, player: &str, saved: serde_json::Value) {
        let s: Saved = serde_json::from_value(saved).unwrap();
        let mut entries = self.entries();
        entries.insert(player.to_string(), entry_of(s));
        // Written where its folder still is: the process's first Play On (`instance`, what Cratarr's own source reads) may be a test's
        // gone with its folder.
        if let Some(file) = self.queues_file.as_ref().filter(|f| f.parent().is_some_and(std::path::Path::exists)) {
            let saved: std::collections::BTreeMap<String, Saved> = entries.iter().map(|(n, e)| (n.clone(), saved_of(n, e))).collect();
            write_private(file, &serde_json::to_string(&saved).unwrap()).unwrap();
        }
    }

    /// Tests elsewhere: a player's queue as it would be saved, as JSON.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn saved_for_tests(&self, player: &str) -> serde_json::Value {
        let entries = self.entries();
        entries.get(player).map(|e| serde_json::to_value(saved_of(player, e)).unwrap()).unwrap_or(serde_json::Value::Null)
    }

    pub fn new(lib: Arc<cratarr_base::app::library::Library>, playlists: Arc<PlaylistService>, data_dir: Option<&str>) -> Arc<Self> {
        let file = data_dir.map(|d| PathBuf::from(d).join("players.json"));
        let settings = file.as_deref().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let queues_file = data_dir.map(|d| PathBuf::from(d).join("queues.json"));
        let saved = queues_file.as_deref().map(read_saved_queues).unwrap_or_default();
        // The players known before a restart, offline until they connect, with their queues.
        let entries = saved.into_iter().map(|(name, s)| (name, entry_of(s))).collect();
        let me = Arc::new(Self {
            entries: Mutex::new(entries),
            changed: broadcast::channel(16).0,
            connections: AtomicU64::new(0),
            seq: AtomicU64::new(0),
            lib,
            settings: Mutex::new(settings),
            file,
            queues_file,
            save: tokio::sync::Notify::new(),
            playlists,
            samples: super::together::Samples::default(),
            sync_play: Mutex::new(None),
            joins: AtomicU64::new(1),
            kodis: Mutex::new(Vec::new()),
            lan_base: Mutex::new(None),
            stopping: AtomicBool::new(false),
            app: std::sync::OnceLock::new(),
            requests: Default::default(),
            asked: Default::default(),
        });
        // Cratarr's own work, begun with the players (no request's): its loop lists every account's players.
        me.clone().tell_webhooks();
        me.clone().keep_queues();
        me.start_kodis();
        let _ = INSTANCE.set(me.clone());
        cratarr_base::app::playon_base::set_players(me.clone());
        me
    }

    /// The app it is part of, once made: what a play names is chosen through app::play.
    pub fn set_app<H: super::playing_host::PlayingHost>(&self, app: &Arc<H>) {
        let app: std::sync::Weak<dyn super::playing_host::PlayingHost> = Arc::<H>::downgrade(app);
        let _ = self.app.set(app);
    }

    /// Cratarr's address on the local network, as players there reach it (a Kodi streams from it).
    pub fn set_lan_base(self: &Arc<Self>, base: Option<String>) {
        *self.lan_base.lock().unwrap_or_else(|p| p.into_inner()) = base;
        self.start_kodis();
    }

    /// A driver for each Kodi of the settings (the ones before stopped).
    fn start_kodis(self: &Arc<Self>) {
        let base = self.lan_base.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let mut running = self.kodis.lock().unwrap_or_else(|p| p.into_inner());
        for h in running.drain(..) {
            h.abort();
        }
        for mut cfg in self.settings().kodi {
            if cfg.stream_from.trim().is_empty() {
                cfg.stream_from = base.clone().unwrap_or_default();
            }
            if cfg.name.trim().is_empty() || cfg.url.trim().is_empty() || cfg.stream_from.trim().is_empty() {
                continue;
            }
            running.push(cratarr_core::run::spawn(super::kodi::drive(Arc::downgrade(self), cfg)).abort_handle());
        }
    }

    /// A Kodi's driver joins as a player (`app::kodi`), a device of the administrator who added it.
    pub(super) fn connect_kodi(self: &Arc<Self>, name: &str, owner: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<Commands, ToggleError> {
        let commands = self.connect_as(name, PlayerKind::Kodi, None, None, acting)?;
        if let Some(e) = self.entries().get_mut(name) {
            e.owner = owner.map(str::to_string);
        }
        Ok(commands)
    }

    /// A page in a browser joins as a player while it is open (decision 0033; 0031 amended).
    /// `page`: the page's own id (one per tab). A name held now by another page, or by the app or a Kodi, is refused:
    /// two players under one name pushed each other off every few seconds (2026-10-16, two tabs both "Chrome on
    /// Android"). The same page coming back (a reload, a new connection) takes its name back.
    pub fn connect_browser(self: &Arc<Self>, name: &str, page: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<Commands, ToggleError> {
        // Another page of the account's under this name, quiet longer than a heartbeat, is gone (a computer that
        // slept, a page closed without a word): this one takes its place at once (the owner, 2026-10-30: a fast
        // reconnect after waking). One still heard from keeps its name.
        if let Some(e) = self.entries().get(name)
            && e.online()
            && (e.kind != PlayerKind::Browser || (e.page.as_deref() != page && e.heard.elapsed() < QUIET))
        {
            return Err(ToggleError::Refused(format!("{name} is another player's name.")));
        }
        self.connect_as(name, PlayerKind::Browser, page, page, acting)
    }

    /// The app joins as a player (a name a page used before is the app's again); `conn`: the id it gave this
    /// connection (decision 0045).
    pub fn connect_app(self: &Arc<Self>, name: &str, conn: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<Commands, ToggleError> {
        self.connect_as(name, PlayerKind::App, None, conn, acting)
    }

    /// The Play On settings as the page sees them.
    pub fn settings_view(&self) -> PlayOnSettingsView {
        let s = self.settings();
        PlayOnSettingsView {
            webhooks: s.webhooks,
            kodi: s
                .kodi
                .into_iter()
                .map(|k| KodiView { password_set: !k.password.is_empty(), name: k.name, url: k.url, user: k.user, stream_from: k.stream_from })
                .collect(),
            stream_default: self.lan_base.lock().unwrap_or_else(|p| p.into_inner()).clone(),
        }
    }

    /// Sync play, step 1 (decision 0037): every online player that sync plays (`PlayerKind::syncs`) asked what it plays this
    /// moment, and the answers compared at one moment of Cratarr's time.
    pub async fn measure(&self, acting: &cratarr_core::serve::who::Acting) -> super::together::Measure {
        let id = self.samples.open();
        let syncing = |name: &str| self.entries().get(name).is_some_and(|e| e.kind.syncs());
        let online: Vec<String> = self.list(acting).into_iter().filter(|v| v.online && syncing(&v.name)).map(|v| v.name).collect();
        let asked: Vec<String> = online.into_iter().filter(|n| self.send(n, &Command::Sample { id }).is_ok()).collect();
        self.samples.wait(id, &asked).await
    }

    /// A player's answer to a measurement.
    pub fn sample(&self, name: &str, s: super::together::Sample, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        valid_name(name)?;
        self.reached(name, acting)?;
        self.samples.answer(name, s);
        Ok(())
    }

    /// The PlayOn of this Cratarr, once it is open. The app holds it (`App::play_on`) and the server is handed it
    /// (`Serve::set_play_on`); this stays for the built-in Cratarr source, which plugins' rules leave without a handle,
    /// and Playing, which is made before it.
    pub fn instance() -> Option<Arc<Self>> {
        INSTANCE.get().cloned()
    }

    /// The player Cratarr itself follows (its own source, 0032): of those online with something loaded, the one
    /// playing, else the one heard from last; else any online one. With its queue. `None` when none is online.
    pub fn followed(&self, acting: &cratarr_core::serve::who::Acting) -> Option<PlayerView> {
        let (whose, first) = (self.whose(acting), self.first_owner());
        let entries = self.entries();
        let online = entries.iter().filter(|(_, e)| e.online() && whose.as_ref().map(AccountId::as_str).is_none_or(|u| belongs_to(e, u, first.as_deref())));
        let best = online
            .clone()
            .filter(|(_, e)| e.index() >= 0)
            .max_by_key(|(_, e)| (e.report.playing, std::cmp::Reverse(e.at.elapsed())))
            .or_else(|| online.max_by_key(|(_, e)| std::cmp::Reverse(e.heard.elapsed())));
        let mut v = best.and_then(|(n, _)| view_in(&entries, n, true, self.first_owner()));
        drop(entries);
        // Described by Cratarr, not as reported (0.9.6).
        if let Some(v) = v.as_mut() {
            cratarr_base::app::describe::fill_view(self.lib.served().as_deref(), v);
        }
        v
    }

    /// A short summary of what the players do (track, playing, queue), compared to notice a change cheaply.
    pub fn summary(&self, acting: &cratarr_core::serve::who::Acting) -> String {
        self.list(acting)
            .iter()
            .map(|p| format!("{}|{}|{}|{}|{}", p.name, p.online, p.index, p.playing, p.queue_version))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Cratarr's ids of a player's track, from its own library (0030); `None` parts when that does not know it.
    fn ids_of(&self, t: Option<&QueueTrack>) -> TrackIds {
        let (Some(t), Some(served)) = (t, self.playlists.served()) else { return TrackIds::default() };
        let library = &served.library;
        let Some(track) = self.lib.catalogue().track_of_source(&t.source, &t.id) else { return TrackIds::default() };
        match library.song_ids(track) {
            Ok(Some(ids)) => TrackIds { track_id: Some(ids.song_id), album_id: Some(ids.album_id), album_artist: Some(ids.album_artist) },
            _ => TrackIds { track_id: Some(track.served()), ..TrackIds::default() },
        }
    }

    /// Asks the track's own source for its album's id, and tells of the change once it is known.
    fn find_album_id(self: &Arc<Self>, name: &str, t: QueueTrack) {
        let Some(source) = self.lib.connected_sources().into_iter().find(|(id, _)| *id == t.source).map(|(_, s)| s) else { return };
        let (me, name) = (Arc::downgrade(self), name.to_string());
        cratarr_core::run::spawn(async move {
            let Ok(found) = source.track(&t.id).await else { return };
            let (Some(album), Some(me)) = (found.album_id, me.upgrade()) else { return };
            if let Some(e) = me.entries().get_mut(&name) {
                e.album_ids.insert(format!("{}\n{}", t.source, t.id), album);
            }
            me.changed();
        });
    }

    /// A player whose lease runs out goes offline without a word from it: looked at every `WATCH_EVERY`, a schedule on the runner
    /// (SCENARIOS-RN2 RN2.1) the server's start begins, its round a job only where something changed (`domain::rounds::players_due`):
    /// a player gone quiet or back, one in a group quiet past its lease, a following lost.
    pub fn watch_leases(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        // Each player's being online at the last look.
        let was: Arc<Mutex<HashMap<String, bool>>> = Default::default();
        let due = {
            let was = was.clone();
            move || {
                let (me, was) = (me.upgrade(), was.clone());
                async move {
                    let me = me?;
                    let players = me.watched(&mut was.lock().unwrap_or_else(|p| p.into_inner()));
                    cratarr_domain::rounds::players_due(&players, LEASE.as_secs()).then(|| (WATCH_KIND.to_string(), me))
                }
            }
        };
        let work = move |me: Arc<Self>, _| {
            let was = was.clone();
            async move {
                me.watch_round(&was).await;
                Ok(())
            }
        };
        if let Err(e) = cratarr_runner::runner().every_with(WATCH_KIND, cratarr_runner::When::every(WATCH_EVERY), due, work) {
            tracing::debug!(target: "playon", "the players' leases: {e}");
        }
    }

    /// The players as the watch looks at them now, against `was` (each one's being online at the last look); a player new since then
    /// is noted as it is, one gone is forgotten.
    fn watched(&self, was: &mut HashMap<String, bool>) -> Vec<cratarr_domain::rounds::Player> {
        let entries = self.entries();
        was.retain(|n, _| entries.contains_key(n));
        entries
            .iter()
            .map(|(n, e)| {
                let online = e.online();
                let was_online = match was.get(n) {
                    Some(w) => Some(*w),
                    None => {
                        was.insert(n.clone(), online);
                        None
                    }
                };
                cratarr_domain::rounds::Player { was_online, online, in_group: e.leader.is_some(), following_lost: along::following_lost(&entries, e), quiet_secs: e.heard.elapsed().as_secs() }
            })
            .collect()
    }

    /// One round of the watch: what changed told; one gone quiet ended as such, when last heard from; one in a group past its lease out
    /// of it; a lost following ended; the queue requests pruned.
    async fn watch_round(self: &Arc<Self>, was: &Mutex<HashMap<String, bool>>) {
        let now: HashMap<String, bool> = self.entries().iter().map(|(n, e)| (n.clone(), e.online())).collect();
        let before = std::mem::replace(&mut *was.lock().unwrap_or_else(|p| p.into_inner()), now.clone());
        if now.iter().any(|(n, on)| before.get(n).is_some_and(|w| w != on)) {
            self.changed();
        }
        // Its connection still open but nothing heard for the lease: it ended, gone quiet, when last heard from.
        let quiet: Vec<(String, Option<String>)> = self
            .entries()
            .iter_mut()
            .filter(|(n, e)| before.get(*n) == Some(&true) && now.get(*n) == Some(&false) && e.connection.is_some())
            .map(|(n, e)| {
                e.ended = Some(("gone quiet", SystemTime::now()));
                e.offline_since = SystemTime::now().checked_sub(e.heard.elapsed());
                (n.clone(), e.conn.clone())
            })
            .collect();
        for (n, conn) in quiet {
            tracing::info!(target: "playon", player = n.as_str(), conn = conn.as_deref(), reason = "gone quiet", "connection ended");
        }
        // Gone (its lease over) leaves its group, which plays on; back, it does not join again by itself.
        let gone: Vec<String> = self.entries().iter().filter(|(_, e)| e.leader.is_some() && e.heard.elapsed() >= LEASE).map(|(n, _)| n.clone()).collect();
        for n in gone {
            tracing::info!(target: "playon", player = n.as_str(), reason = "gone quiet", "out of its group");
            // The watch's own round: Cratarr's own work.
            let _ = self.leave(&n, &cratarr_core::serve::who::Acting::Cratarr).await;
        }
        // Following ends once the player followed, or the follower, has been gone a while (decision 0079).
        self.drop_lost_follows();
        self.requests.prune();
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
        self.entries.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn changed(&self) {
        let _ = self.changed.send(());
        self.save.notify_one();
    }

    /// Saves the queues after changes (those close together as one), in the background.
    fn keep_queues(self: Arc<Self>) {
        let Some(file) = self.queues_file.clone() else { return };
        let me = Arc::downgrade(&self);
        drop(self);
        cratarr_core::run::spawn(async move {
            let mut last = String::new();
            loop {
                let Some(notified) = me.upgrade() else { return };
                notified.save.notified().await;
                drop(notified);
                tokio::time::sleep(Duration::from_secs(1)).await;
                let Some(me) = me.upgrade() else { return };
                let saved: std::collections::BTreeMap<String, Saved> = me.entries().iter().map(|(n, e)| (n.clone(), saved_of(n, e))).collect();
                drop(me);
                let Ok(body) = serde_json::to_string(&saved) else { continue };
                if body == last {
                    continue;
                }
                let (f, b) = (file.clone(), body.clone());
                match cratarr_core::run::spawn_blocking(move || write_private(&f, &b)).await {
                    Ok(Ok(())) => last = body,
                    Ok(Err(e)) => {
                        let error = format!("{e:#}");
                        tracing::error!(target: "playon", error, "cannot save the queues");
                    }
                    Err(e) => {
                        let error = e.to_string();
                        tracing::error!(target: "playon", error, "cannot save the queues");
                    }
                }
            }
        });
    }

    /// Told on every change of a player (the pages' live channel).
    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.changed.subscribe()
    }

    /// Every player of the running request's account (`whose`) Cratarr has heard of since it started, by name.
    pub fn list(&self, acting: &cratarr_core::serve::who::Acting) -> Vec<PlayerView> {
        self.list_for(self.whose(acting).as_ref().map(AccountId::as_str), acting)
    }

    /// `user`'s players and those shared with everyone (`None`: every one).
    pub fn list_for(&self, user: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Vec<PlayerView> {
        self.expire_generic();
        let first = self.first_owner();
        let entries = self.entries();
        // Away from home, others' shared devices are left out: they would only be refused.
        let away = away(acting);
        let mut out: Vec<PlayerView> = entries
            .iter()
            .filter(|(_, e)| user.is_none_or(|u| reach(e, u, first.as_deref(), away).is_ok()))
            .filter_map(|(n, e)| Some(whose_view(view_in(&entries, n, false, self.first_owner())?, &entries, e, user, first.as_deref(), away)))
            .collect();
        drop(entries);
        let PlayOnSettings { delays, grouped, .. } = self.settings();
        for v in &mut out {
            v.delay_ms = delays.get(&v.name).copied().unwrap_or(0);
            v.grouped = grouped.contains(&v.name);
            if v.mine {
                v.queue_requests = self.requests.pending_for(&v.name);
            }
            cratarr_base::app::describe::fill_view(self.lib.served().as_deref(), v);
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out
    }

    /// Whether the running request reaches player `name` (`whose`): its own, or one shared with everyone (0.9.8) from
    /// the home network; else it is as if there were none. What Play On does on it, it may do.
    pub fn reached(&self, name: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        let Some(user) = self.whose(acting) else { return Ok(()) };
        let first = self.first_owner();
        match self.entries().get(name).map(|e| reach(e, user.as_str(), first.as_deref(), away(acting))) {
            Some(Err(ToggleError::Refused(_))) => Err(ToggleError::Refused(format!("No player is called {name}."))),
            Some(Err(e)) => Err(e),
            _ => Ok(()),
        }
    }

    /// Whether the running request may hear `leader`'s group as player `name` (decision 0051: "Listening is private",
    /// "Sync play admits only its own players"): `name` plays in that group, and the request reaches it. What a player's
    /// secret is on the sync port, here over HTTP. A signed link reaches every player (`whose`), so a Kodi's goes by its
    /// group alone.
    pub fn hears(&self, leader: &str, name: &str, acting: &cratarr_core::serve::who::Acting) -> bool {
        self.heard_by(self.whose(acting).as_ref().map(AccountId::as_str), away(acting), leader, name)
    }

    fn heard_by(&self, user: Option<&str>, away: bool, leader: &str, name: &str) -> bool {
        let first = self.first_owner();
        self.entries().get(name).is_some_and(|e| e.leader.as_deref() == Some(leader) && user.is_none_or(|u| reach(e, u, first.as_deref(), away).is_ok()))
    }

    /// Cratarr's server, its library's (none where a test's Play On has none): what signs the addresses a Kodi is handed.
    pub(crate) fn served(&self) -> Option<std::sync::Arc<cratarr_served::serve::Serve>> {
        self.lib.served()
    }

    /// Whether player `name` is the running request's own, or the request an administrator's: its settings, its log
    /// and its sharing are theirs only. A shared one of another's is refused as one not theirs (it is seen, so it says
    /// so); one not seen at all, as if there were none.
    pub fn owned(&self, name: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        let Some(user) = self.whose(acting) else { return Ok(()) };
        if cratarr_served::serve::access::administering(self.lib.served().as_deref(), acting) {
            return Ok(());
        }
        let first = self.first_owner();
        match self.entries().get(name) {
            Some(e) if belongs_to(e, user.as_str(), first.as_deref()) => Ok(()),
            Some(e) if e.shared => Err(ToggleError::Forbidden(format!("{name} is another user's: only they change it."))),
            Some(_) => Err(ToggleError::Refused(format!("No player is called {name}."))),
            None => Ok(()),
        }
    }

    /// Shares player `name` with everyone on this Cratarr, or stops (0.9.8): its owner's, or an administrator's, to do.
    pub fn set_shared(&self, name: &str, shared: bool, acting: &cratarr_core::serve::who::Acting) -> Result<bool, ToggleError> {
        valid_name(name)?;
        self.owned(name, acting)?;
        {
            let mut entries = self.entries();
            let Some(e) = entries.get_mut(name) else { return Err(ToggleError::Refused(format!("No player is called {name}."))) };
            if e.shared == shared {
                return Ok(shared);
            }
            e.shared = shared;
        }
        tracing::info!(target: "playon", player = name, shared, "sharing changed");
        self.save.notify_one();
        self.changed();
        Ok(shared)
    }

    /// Forgets `user`'s player `name` (decision 0051: one's devices, removed): not while it is connected, nor a Kodi
    /// (the Players settings' to remove). `false`: no such player of theirs.
    pub fn forget(&self, name: &str, user: &str) -> Result<bool, ToggleError> {
        let first = self.first_owner();
        let mut entries = self.entries();
        match entries.get(name) {
            Some(e) if belongs_to(e, user, first.as_deref()) => {
                if e.online() {
                    return Err(ToggleError::Refused(format!("{name} is connected: close Cratarr there first.")));
                }
                if e.kind == PlayerKind::Kodi {
                    return Err(ToggleError::Refused(format!("{name} is a Kodi: remove it in Players.")));
                }
            }
            _ => return Ok(false),
        }
        entries.remove(name);
        drop(entries);
        {
            let mut settings = self.settings.lock().unwrap_or_else(|p| p.into_inner());
            settings.delays.remove(name);
            settings.grouped.remove(name);
        }
        tracing::info!(target: "playon", player = name, user, "forgotten");
        self.changed();
        Ok(true)
    }

    /// One player, with its queue.
    /// `name`'s queues left behind, newest first, each with its tracks (source, id): Home's Jump back in, which shows
    /// one that is an album's tracks as that album (the owner, 2026-10-24).
    pub fn left_queues(&self, name: &str, acting: &cratarr_core::serve::who::Acting) -> Vec<(QueueItem, Vec<(String, String)>)> {
        if self.reached(name, acting).is_err() {
            return Vec::new();
        }
        let entries = self.entries();
        let Some(e) = entries.get(name) else { return Vec::new() };
        e.queues()
            .into_iter()
            .filter(|q| !q.playing)
            .filter_map(|q| {
                let k = e.kept.iter().find(|k| k.queue.id == q.id)?;
                let tracks = k.queue.tracks.iter().map(|t| (t.source.clone(), t.id.clone())).collect();
                Some((q, tracks))
            })
            .collect()
    }

    pub fn get(&self, name: &str, acting: &cratarr_core::serve::who::Acting) -> Option<PlayerView> {
        self.reached(name, acting).ok()?;
        let entries = self.entries();
        let mut v = whose_view(view_in(&entries, name, true, self.first_owner())?, &entries, entries.get(name)?, self.whose(acting).as_ref().map(AccountId::as_str), self.first_owner().as_deref(), away(acting));
        drop(entries);
        cratarr_base::app::describe::fill_view(self.lib.served().as_deref(), &mut v);
        if v.mine {
            v.queue_requests = self.requests.pending_for(name);
        }
        Some(PlayerView { delay_ms: self.delay_of(name), ..v })
    }

    /// An app's player, without a connection id (the tests').
    #[cfg(any(test, feature = "test-utils"))]
    pub fn connect(self: &Arc<Self>, name: &str, acting: &cratarr_core::serve::who::Acting) -> Result<Commands, ToggleError> {
        self.connect_as(name, PlayerKind::App, None, None, acting)
    }

    /// Play On over an empty library, with no files kept (other modules' tests).
    #[cfg(any(test, feature = "test-utils"))]
    pub async fn for_tests() -> Arc<Self> {
        testing::play_on().await
    }

    /// Player `name` made `owner`'s device (the tests').
    #[cfg(any(test, feature = "test-utils"))]
    pub fn own(&self, name: &str, owner: &str) {
        if let Some(e) = self.entries().get_mut(name) {
            e.owner = Some(owner.to_string());
        }
    }

    /// The webhooks the player list is pushed to, nothing written (the tests': `save_settings` keeps them in `players.json`).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn set_webhooks_for_tests(&self, webhooks: Vec<String>) {
        self.settings.lock().unwrap_or_else(|p| p.into_inner()).webhooks = webhooks;
    }

    /// A player connects: the commands for it come out of the returned stream, which closes the connection when it
    /// is dropped (the player went away). A second connection under the same name replaces the first.
    fn connect_as(self: &Arc<Self>, name: &str, kind: PlayerKind, page: Option<&str>, conn: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<Commands, ToggleError> {
        valid_name(name)?;
        let (tx, rx) = mpsc::channel(16);
        let id = self.connections.fetch_add(1, Ordering::Relaxed);
        let replaced = {
            let mut entries = self.entries();
            let e = claim(&mut entries, name, self.whose(acting).as_ref().map(AccountId::as_str), self.first_owner())?;
            let replaced = e.connection.is_some().then(|| e.conn.clone());
            if replaced.is_some() {
                e.ended = Some(("replaced", SystemTime::now()));
            }
            e.connection = Some((id, tx));
            e.conn = conn.map(str::to_string);
            e.kind = kind;
            e.page = page.map(str::to_string);
            e.offline_since = None;
            e.seen = SystemTime::now();
            e.heard = Instant::now();
            e.fresh = true;
            e.giving_back = false;
            replaced
        };
        if let Some(old) = replaced {
            tracing::info!(target: "playon", player = name, conn = old.as_deref(), reason = "replaced", "connection ended");
        }
        tracing::info!(target: "playon", player = name, conn, kind = kind.name(), "connection opened");
        // Its group as Cratarr knows it (none, after it was gone): what it played with before it went is set straight.
        self.tell_group(name);
        self.changed();
        Ok(Commands { rx, play_on: self.clone(), name: name.to_string(), id })
    }

    /// Its connection closed: by the player or the network (Cratarr cannot tell which; the player's own log can).
    fn disconnected(&self, name: &str, id: u64) {
        let mut entries = self.entries();
        let Some(e) = entries.get_mut(name) else { return };
        if e.connection.as_ref().is_some_and(|(c, _)| *c == id) {
            e.connection = None;
            e.offline_since.get_or_insert_with(SystemTime::now);
            let stopping = self.stopping.load(Ordering::Relaxed);
            if !stopping {
                e.ended = Some(("closed", SystemTime::now()));
            }
            let conn = e.conn.clone();
            drop(entries);
            if !stopping {
                tracing::info!(target: "playon", player = name, conn = conn.as_deref(), reason = "closed", "connection ended");
            }
            self.changed();
        }
    }

    /// Cratarr is stopping: each player connected now has its connection end for that (decision 0045).
    pub fn stopping(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        let ended: Vec<(String, Option<String>)> = self
            .entries()
            .iter_mut()
            .filter(|(_, e)| e.connection.is_some())
            .map(|(n, e)| {
                e.ended = Some(("server stopping", SystemTime::now()));
                (n.clone(), e.conn.clone())
            })
            .collect();
        for (n, conn) in ended {
            tracing::info!(target: "playon", player = n.as_str(), conn = conn.as_deref(), reason = "server stopping", "connection ended");
        }
    }

    /// [`PlayOn::report`] on a thread of its own, as the request's account and in its span (0.10.2: the slow answers of
    /// 2026-10-30): a new track's ids (the catalogue's and the library's SQLite) and its listening start (the accounts'
    /// data) wait on locks a slow disk can hold for seconds, and on one of the server's few async threads that held up
    /// every answer. Whole, so its steps and its holds of the players' lock stay as they are.
    pub async fn report_off(self: &Arc<Self>, name: String, report: Report, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        let (me, span, acting) = (Arc::clone(self), tracing::Span::current(), acting.clone());
        cratarr_core::run::spawn_blocking(move || span.in_scope(|| me.report(&name, report, &acting)))
            .await
            .map_err(|e| ToggleError::Upstream(anyhow::Error::from(e)))?
    }

    /// What a player says it plays. Blocking (its SQLite): from a request, [`PlayOn::report_off`].
    pub fn report(self: &Arc<Self>, name: &str, report: Report, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        valid_name(name)?;
        let mut entries = self.entries();
        let e = claim(&mut entries, name, self.whose(acting).as_ref().map(AccountId::as_str), self.first_owner())?;
        let before = e.view(name, false);
        let speed_before = e.report.speed_x;
        // The announce channel (0.9.1): each announcement written down once, as it ends, with its timeline.
        if let Some(a) = report.announce.as_ref().filter(|a| a.state != AnnounceState::Playing)
            && e.report.announce.as_ref().is_none_or(|was| was.id != a.id || was.state != a.state)
        {
            tracing::info!(target: "playon", player = name, "{}", a.summary());
        }
        // Local mode (decision 0052): what plays there is kept as said, its volume, output and link with it; Cratarr's
        // queue, the queue given back on a return, and its history are left alone until the app plays Cratarr again.
        if report.mode.as_deref() == Some(DEVICE_MODE) {
            e.seen = SystemTime::now();
            e.heard = Instant::now();
            (e.report.volume, e.report.ducked, e.report.announce) = (report.volume, report.ducked, report.announce.clone());
            (e.report.output, e.report.link, e.report.held) = (report.output.clone(), report.link.clone(), report.held.clone());
            // Playing again, its own music: where its music went before is no longer news.
            if report.playing {
                e.moved_to = None;
            }
            e.device = Some((report, Instant::now()));
            let after = e.view(name, false);
            drop(entries);
            if still(&before) != still(&after) {
                self.changed();
            }
            return Ok(());
        }
        e.device = None;
        // When it last reported, before this report: a player gone longer does not play on by itself.
        let last_heard = std::mem::replace(&mut e.reported, SystemTime::now());
        e.seen = SystemTime::now();
        e.heard = Instant::now();
        // Back without a queue (the app was updated, or killed): it gets its queue back where it was, playing on if it
        // played (the owner's wish, 2026-10-15) and was heard within [`PLAY_ON_WITHIN`] (the owner, 2026-11-04: an app
        // killed while it played stayed "playing" for good, and the next start of it played by itself, in the salon at
        // night), else paused.
        let came_back_empty = std::mem::take(&mut e.fresh) && report.index < 0 && !e.queue.tracks.is_empty() && e.kind != PlayerKind::Kodi;
        let plays_on = before.playing && last_heard.elapsed().is_ok_and(|gone| gone <= PLAY_ON_WITHIN);
        let given = came_back_empty.then(|| (e.queue.tracks.len(), plays_on));
        let give_back = came_back_empty.then(|| {
            // A version of its own: what the player was told before (its group, as it connected, carries the queue's
            // version too) must not count as having this queue (the tablet's queue was taken as empty at 00:36,
            // 2026-10-18, by a report with its group's version).
            e.queue.version += 1;
            let (index, position_ms, paused) = (before.index.max(0) as usize, before.position_ms, !plays_on);
            let (queue_id, queue_name) = ((!e.queue.id.is_empty()).then(|| e.queue.id.clone()), (!e.queue.name.is_empty()).then(|| e.queue.name.clone()));
            Command::Play { from: PlayFrom::default(), tracks: Some(e.queue.tracks.clone()), index, position_ms, shuffle: false, paused, queue_id, queue_name }
        });
        // Back after its music was handed away (its stop could not reach it): still playing that music, it stops now, as
        // it would have then; what was started on it since is its own.
        let stop_moved = e.connection.is_some() && !e.moved.is_empty() && {
            let moved = std::mem::take(&mut e.moved);
            report.entry.as_deref().map_or(report.index >= 0, |x| moved.iter().any(|m| m == x))
        };
        let mut adopted = None;
        // Given its queue back, a player reports from before that queue reaches it (without a version, or with an
        // older one): it says what it held before, nothing, and neither empties Cratarr's queue nor stands for what it
        // plays (the tablet's queue was taken as empty for 0.75 s after its app was updated, 2026-10-17). Its first
        // report with the given version counts again.
        let before_given = e.giving_back && report.version.is_none_or(|v| v < e.told);
        if report.version.is_some_and(|v| v >= e.told) {
            e.giving_back = false;
        }
        // Back without a queue before its command stream is open (an app reports as it starts, and may before it
        // connects): what it says is not taken, and its queue is given back once it is connected (the tablet's was taken
        // as empty at 13:23, 2026-10-19, after its app was updated, and was lost).
        let early_empty = e.connection.is_none() && report.index < 0 && !e.queue.tracks.is_empty() && e.kind != PlayerKind::Kodi;
        if give_back.is_some() {
            e.giving_back = true;
            // Told here already (`send` tells it again): a report between this lock and the send must not count.
            e.told = e.queue.version;
            e.at = Instant::now();
        } else if !before_given && !early_empty {
            // Taken as the player holds it, unless it was made before Cratarr's latest edit reached the player: that edit
            // is on its way, and the player reports again once it has it (no flip back and forth).
            if report.version.is_none_or(|v| v >= e.told) {
                // Another queue (decision 0033, amended): one the player names itself, something new it started, or
                // none at all. The one before is kept as it stood.
                let standing = e.standing();
                let named = report.queue_id.clone().filter(|id| *id != e.queue.id);
                let other = match report.queue.clone().map(|q| e.queue.adopted(q)) {
                    Some(Some(other)) => {
                        adopted = Some((e.queue.tracks.len(), e.queue.version));
                        other
                    }
                    _ => false,
                };
                if named.is_some() || other {
                    e.keep(standing);
                    // Without a name of its own: its Bluetooth device's (a car's), else after its tracks.
                    let given = report.queue_name.clone().filter(|n| !n.trim().is_empty());
                    let unnamed = || report.output.as_ref().and_then(Output::queue_name).unwrap_or_else(|| name_of(&e.queue.tracks));
                    let (id, name) = match named {
                        Some(id) => (id, given.unwrap_or_else(unnamed)),
                        None if e.queue.tracks.is_empty() => (String::new(), String::new()),
                        None => (super::queue::new_entry(), unnamed()),
                    };
                    e.queue.from = (!id.is_empty()).then(|| "player".to_string());
                    (e.queue.id, e.queue.name, e.queue.renamed) = (id, name, false);
                    e.queue.played_on.clear();
                }
                if let Some(r) = report.repeat {
                    e.queue.repeat = r;
                }
                match &report.radio {
                    Some(ReportedRadio::On(on)) => e.queue.radio = *on,
                    // An app from before the amendment: its radio was Autoplay.
                    Some(ReportedRadio::Old(r)) => {
                        e.queue.autoplay = r.on.then(|| {
                            let (mode, albums, restart) = from_old(Some(r.mode));
                            Autoplay { mode, albums, restart, seed: r.seed.clone(), within: r.within.clone() }
                        })
                    }
                    None => {}
                }
                if let Some(b) = report.radio_by {
                    e.queue.radio_by = b;
                }
                if let Some(n) = report.radio_count {
                    e.queue.radio_count = Some(n);
                }
                if let Some(on) = report.skip_favourites {
                    e.queue.skip_favourites = on;
                }
                if let Some(a) = &report.autoplay {
                    e.queue.autoplay = a.clone();
                }
            }
            e.report = Report { queue: None, ..report };
            e.at = Instant::now();
            // Playing again: where its music went before is no longer news (unless what plays is that music, stopped
            // just below).
            if e.report.playing && !stop_moved {
                e.moved_to = None;
            }
            // Where its queue is heard (decision 0033, amended 2026-10-19): this player, through its output.
            if e.report.playing && !e.queue.tracks.is_empty() && e.kind != PlayerKind::Browser {
                let out = e.report.output.clone();
                e.queue.heard(PlayedOn { player: name.to_string(), kind: out.as_ref().map(|o| o.kind.clone()), name: out.and_then(|o| o.name) });
            }
        }
        let track = e.view(name, false).track;
        let new_track = key(track.as_ref()) != e.ids.0;
        drop(entries);
        if let (Some(c), Some((tracks, playing))) = (give_back, given) {
            tracing::info!(target: "playon", player = name, tracks, playing, "queue given back");
            // Not sent, nothing is on its way: its reports count as they come.
            if self.send(name, &c).is_err()
                && let Some(e) = self.entries().get_mut(name)
            {
                e.giving_back = false;
            }
        }
        if let Some((tracks, version)) = adopted {
            tracing::info!(target: "playon", player = name, tracks, version, "queue adopted");
        }
        if stop_moved {
            tracing::info!(target: "playon", player = name, "stopped on its return");
            // Told where the music went while that is still shown (the owner, 2026-10-30: a screen asleep at the
            // handover switches there as it wakes).
            let moved_to = self.entries().get(name).and_then(|e| e.moved_now().map(|m| m.player.clone()));
            let _ = self.send(name, &Command::Stop { moved_to, kept: true });
        }
        // A new track: its ids, looked up outside the lock; its album's id from its own source when it came without one
        // (queued by a page, handed over): Home Assistant finds "this album" by it.
        if new_track {
            let ids = self.ids_of(track.as_ref());
            if let Some(e) = self.entries().get_mut(name) {
                e.ids = (key(track.as_ref()), ids);
            }
            if let Some(t) = track.as_ref().filter(|t| t.album_id.is_none()) {
                self.find_album_id(name, t.clone());
            }
        }
        let after = match self.entries().get(name) {
            Some(e) => e.view(name, false),
            None => return Ok(()),
        };
        // A track begun (decision 0068): told once per change of song on this player, Cratarr's own songs only.
        if after.playing
            && let (Some(user), Some(t)) = (self.whose(acting), after.track.as_ref())
            && t.source == cratarr_base::source::cratarr::KIND.id
        {
            cratarr_listening::app::listening::started(self.lib.served().as_deref(), user.as_str(), name, &t.id);
        }
        // A position that moves on as counted is no news; a jump (a seek) is, and so is each step of Tape rewind's way
        // back (0.9.10), which is not counted on.
        let jumped = before.position_ms.abs_diff(after.position_ms) > 2_000;
        // Listening along (decision 0079): a leader's change (its track, play or pause, a seek, its speed) puts each of
        // its followers in line; a follower's own report is checked against its leader.
        let speed_now = self.entries().get(name).and_then(|e| e.report.speed_x);
        if key(before.track.as_ref()) != key(after.track.as_ref()) || before.playing != after.playing || jumped || along::rate(speed_before) != along::rate(speed_now) {
            for f in self.followers_of(name) {
                self.line_up(&f);
            }
        }
        if after.following.is_some() {
            self.check_in_line(name);
        }
        if still(&before) != still(&after) || jumped || after.rewinding {
            self.changed();
        }
        Ok(())
    }

    /// Asks player `name` to do something.
    pub async fn command(&self, name: &str, command: Command, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        self.answer(name, command, acting).await.map(drop)
    }

    /// As [`PlayOn::command`], answered with the command that undoes it: a `restore` for a shuffle or a clear that changed
    /// what was to come (the order before, by entry), else none.
    pub async fn answer(&self, name: &str, command: Command, acting: &cratarr_core::serve::who::Acting) -> Result<Option<Command>, ToggleError> {
        // A player's command is a person's, answered while they wait: a Bandcamp album played or named asks as a listed page
        // (OS2, tests/outside_gate.rs).
        let by = cratarr_outside::app::outside::By::listed_page(&self.playlists.served().map_or_else(cratarr_outside::app::outside::Outside::new, |s| s.outside()));
        // A player that follows another (decision 0079): its queue is the leader's, its pause and resume its own.
        let Some(command) = self.along(name, command, acting)? else { return Ok(None) };
        // A new queue (not one taken up again, not a radio): Autoplay armed as its account says (0.9.5).
        let new_queue = matches!(&command, Command::Play { queue_id: None, from, .. } if !from.radio);
        let answer = self.answer_now(name, command, acting, by).await?;
        if new_queue {
            self.arm(name, acting).await;
        }
        Ok(answer)
    }

    /// Autoplay armed for a new queue (0.9.5, the owner): off, and the account's `settings.autoplay` arming it (`arm`
    /// absent: armed; an old `autoplay: null`: not), it is turned on with the account's default mode and albums. Never
    /// turned off; a queue moved or taken up again keeps its own.
    async fn arm(&self, name: &str, acting: &cratarr_core::serve::who::Acting) {
        let leader = self.leader_of(name).unwrap_or_else(|| name.to_string());
        if !self.entries().get(&leader).is_some_and(|e| e.queue.autoplay.is_none()) {
            return;
        }
        let Some(user) = self.account_of(&leader) else { return };
        let Some(served) = self.playlists.served() else { return };
        // ST1.5: the account's settings read off the async workers.
        let (userdata, of) = (served.userdata.clone(), AccountId::from_raw(user.clone()) /* I2: playing next */);
        let Ok(Ok((_, settings))) = cratarr_core::run::spawn_blocking(move || userdata.settings_of(&of)).await else { return };
        let Some((mode, albums)) = armed(&settings) else { return };
        let auto = Command::Autoplay { mode: AutoplayMode::of(Some(mode)), albums: Some(albums), restart: None, seed: None, within: None };
        if let Err(e) = Box::pin(self.command(&leader, auto, acting)).await {
            tracing::info!(player = %leader, "Autoplay not armed: {e}");
        }
    }

    async fn answer_now(&self, name: &str, command: Command, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<Option<Command>, ToggleError> {
        // One's own players only, and only with one's own (decision 0051).
        self.reached(name, acting)?;
        if let Command::Join { to } | Command::Handover { to } = &command {
            self.reached(to, acting)?;
        }
        // An announcement to a player whose music a handover moved goes where the music is now (the owner, 2026-10-30:
        // Home Assistant names its players).
        let moved = matches!(command, Command::Announce { .. }).then(|| self.moved_on(name)).filter(|m| m != name);
        if let Some(m) = &moved {
            self.reached(m, acting)?;
            tracing::info!(target: "playon", player = name, to = m.as_str(), "announcement sent where the music moved");
        }
        let name = moved.as_deref().unwrap_or(name);
        // A command to any player of a group is the group's, played by its leader; its volume stays its own.
        let own = matches!(command, Command::Volume { .. } | Command::Duck | Command::Unduck | Command::Sample { .. } | Command::Join { .. } | Command::Leave);
        let leader = if own { None } else { self.leader_of(name) };
        let name = leader.as_deref().unwrap_or(name);
        let mut started: Option<&'static str> = None;
        // Local mode (decision 0052): steered, not edited. A play (or a queue taken up, or a handover to it) is Cratarr's
        // music again, and the app goes back to it; a stop pauses it, so Cratarr's waiting queue stays.
        let command = if self.entries().get(name).is_some_and(|e| e.device.is_some()) {
            match command {
                Command::Pause | Command::Resume | Command::Toggle { .. } | Command::Next | Command::Previous | Command::Volume { .. } => command,
                // Device music cannot be rendered: a hold there is a plain skip (0074's fallback), the player's to do.
                Command::Wind { .. } | Command::Direction { .. } | Command::Level { .. } => command,
                Command::Duck | Command::Unduck | Command::Sleep { .. } | Command::Seek { .. } | Command::Sample { .. } => command,
                Command::Announce { .. } => command,
                Command::Play { .. } | Command::Queue { .. } | Command::QueueRename { .. } | Command::QueueDelete { .. } => command,
                Command::Stop { .. } => Command::Pause,
                _ => return Err(ToggleError::Refused(OWN_MUSIC.into())),
            }
        } else {
            command
        };
        let command = match command {
            Command::Join { to } => return self.join(name, &to, acting).await.map(|()| None),
            Command::Leave => return self.leave(name, acting).await.map(|()| None),
            Command::Group { .. } => return Err(ToggleError::Refused("A group is made with join and leave.".into())),
            Command::Notice { .. } => return Err(ToggleError::Refused("A notice is Cratarr's own.".into())),
            // Played on one player: the group ends (decision 0037).
            Command::Handover { to } => {
                // The group's other players played this music too: whoever followed them goes with it.
                let also: Vec<String> = self.leader_of(name).map(|l| self.group(&l)).unwrap_or_default().into_iter().filter(|m| m != name && *m != to).collect();
                self.dissolve(name);
                return self.handover(name, &to, &also, acting).await.map(|()| None);
            }
            Command::Queue { played_on: Some(text), .. } => return self.switch_to_played_on(name, &text, acting).await.map(|()| None),
            Command::Queue { id, .. } => return self.switch(name, &id, acting).await.map(|()| None),
            Command::QueueRename { id, name: new } => return self.rename_queue(name, &id, &new).map(|()| None),
            Command::QueueDelete { id } => return self.delete_queue(name, &id).map(|()| None),
            Command::Play { from, tracks, .. } if from.radio => return self.start_radio(name, from, tracks, acting, by).await.map(|()| None),
            Command::Play { from, tracks, mut index, mut position_ms, shuffle, paused, queue_id, queue_name } => {
                // A new queue (decision 0033, amended): what it was started from, kept with it; one taken up again (a
                // handover, a switch) comes with its own id, and keeps what it had.
                if queue_id.is_none() {
                    started = Some(match () {
                        _ if from.playlist.is_some() => "playlist",
                        _ if from.album.is_some() => "album",
                        _ if from.favourites => "favourites",
                        _ if from.library => "library",
                        _ => "tracks",
                    });
                }
                // Chosen as every play is (app::play, cratarr-rules): at most 500 (or the limit asked), in order from the
                // track at `index`, or a shuffle drawn from all of it (then from its first). Shuffled once: no state.
                let how = if shuffle { How::Shuffle } else { How::Play };
                let start = (!shuffle && index > 0).then_some(super::play::Start::Place(index));
                let most = from.limit.unwrap_or(QUEUE_MOST);
                let (tracks, at) = match self.picked(name, &from, how, start.clone(), acting, by.clone()).await? {
                    Some(picked) => picked,
                    None => {
                        let Some(tracks) = tracks else {
                            return Err(ToggleError::Refused("Play what? Give a playlist, an album, the favourites, the library or tracks.".into()));
                        };
                        // A queue taken up again (a handover, a switch) comes as it was; tracks given are picked as any.
                        if queue_id.is_some() { (numbered(tracks), index) } else { picked_from(tracks, how, start, most) }
                    }
                };
                if tracks.is_empty() {
                    return Err(ToggleError::Refused("There is nothing there that can be played.".into()));
                }
                if shuffle {
                    position_ms = 0;
                }
                index = at;
                let tracks = self.named(tracks, by).await;
                // Its name: as given, else the playlist's, else Cratarr's own (the album's title, say).
                // Not a playlist or an album, and the player's sound goes to a Bluetooth device of its own name (a car's):
                // named after that device (decision 0033, amended 2026-10-19).
                let device = (from.album.is_none() && queue_name.is_none() && from.name.is_none())
                    .then(|| self.entries().get(name).and_then(|e| e.report.output.as_ref().and_then(Output::queue_name)))
                    .flatten();
                let queue_name = queue_name.or(from.name).or(from.playlist).or(device).unwrap_or_else(|| match started {
                    Some("favourites") => "Favourites".into(),
                    Some("library") => "Library".into(),
                    _ => name_of(&tracks),
                });
                // A Play replaces the queue (decision 0033, amended 2026-12-14; SCENARIOS-PB PB.1): with a queue playing (a
                // track in it to play from), a new queue in its place, the tracks added by hand to it kept unless the play
                // says `clear` (PB.8; nothing says it where no sheet can show, PB.10), the one it leaves kept as it stood. A
                // queue moved or taken up again comes with its own id and stays a queue of its own.
                let replaces = queue_id.is_none()
                    && !from.whole
                    && self.entries().get(name).is_some_and(|e| usize::try_from(e.index()).is_ok_and(|i| i < e.queue.tracks.len()));
                let queue_id = Some(queue_id.unwrap_or_else(super::queue::new_entry));
                let from = PlayFrom { whole: from.whole, replaces, clear: from.clear, ..PlayFrom::default() };
                Command::Play { from, tracks: Some(tracks), index, position_ms, shuffle: false, paused, queue_id, queue_name: Some(queue_name) }
            }
            // By name too (a playlist, an album, the favourites), as `play` takes them: Home Assistant's "add this album".
            Command::Add { from, mut tracks, at, after, how, now } => {
                // Now goes where Play next goes (right after the playing track), and plays.
                let how = if now { Some("next".into()) } else { how };
                let placed = if how.as_deref() == Some("next") { How::Next } else { How::Last };
                tracks.truncate(QUEUE_MOST);
                let tracks = self.picked(name, &from, placed, None, acting, by.clone()).await?.map_or(tracks, |(t, _)| t);
                if tracks.is_empty() {
                    return Err(ToggleError::Refused("Add what? Give tracks, a playlist, an album or the favourites.".into()));
                }
                Command::Add { from: PlayFrom::default(), tracks: self.named(tracks, by).await, at, after, how, now }
            }
            Command::Seek { position_ms: None, percent: Some(p), wind, .. } => {
                let duration = self.entries().get(name).and_then(|e| e.report.duration_ms);
                let Some(d) = duration else { return Err(ToggleError::Refused("The track's length is not known yet.".into())) };
                Command::Seek { position_ms: Some((d as f64 * p.clamp(0.0, 100.0) / 100.0) as u64), percent: None, by_ms: None, wind }
            }
            // On or back from where it is now (as Cratarr reckons it: its last report moved on), never past the start,
            // and short of the end by a second (a seek past it would skip the track).
            Command::Seek { position_ms: None, percent: None, by_ms: Some(by), wind } => {
                let (now, duration) = match self.entries().get(name) {
                    Some(e) => (e.position_now(), e.report.duration_ms),
                    None => return Err(ToggleError::Refused(format!("No player is called {name}."))),
                };
                let mut to = (now as i64 + by).max(0) as u64;
                if let Some(d) = duration {
                    to = to.min(d.saturating_sub(1000));
                }
                Command::Seek { position_ms: Some(to), percent: None, by_ms: None, wind }
            }
            Command::Seek { position_ms: None, percent: None, by_ms: None, .. } => return Err(ToggleError::Refused("Seek where?".into())),
            Command::Announce { url, id } => {
                // Administrators and Home Assistant's key only (O2): any other account at home could have a shared player say
                // anything aloud, or open any address the player reaches.
                if !may_announce(self.lib.served().as_deref(), acting) {
                    return Err(ToggleError::Forbidden("Announcing is for administrators and Home Assistant.".into()));
                }
                if !reqwest::Url::parse(url.trim()).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
                    return Err(ToggleError::Refused("Announce what? Give the clip's web address (http or https).".into()));
                }
                if self.entries().get(name).is_some_and(|e| matches!(e.kind, PlayerKind::Kodi)) {
                    return Err(ToggleError::Refused(format!("{name} cannot announce: a Kodi plays no clip over its music.")));
                }
                let id = if id.trim().is_empty() { super::queue::new_entry() } else { id };
                let command = Command::Announce { url, id };
                // A group whose leader plays nothing: nothing runs through the leader's chain for its members to hear,
                // so each plays the clip itself (on a player of its own, as one alone does); the leader's is the one
                // reported. A member offline is left out.
                if leader.is_some() && self.entries().get(name).is_some_and(|e| !e.report.playing) {
                    for member in self.group(name).into_iter().filter(|m| m != name) {
                        if let Err(e) = self.send(&member, &command) {
                            tracing::info!(target: "playon", player = member.as_str(), "announce not sent to an idle group's member: {e:?}");
                        }
                    }
                }
                command
            }
            other => other,
        };
        // The queue is edited here first (decision 0033), and the player told the edit by entry.
        let mut entries = self.entries();
        let Some(e) = entries.get_mut(name) else { return Err(ToggleError::Refused(format!("No player is called {name}."))) };
        if !e.online() {
            tracing::warn!(target: "playon", player = name, command = command_name(&command).as_str(), reason = "offline", "command not delivered");
            // A pause or a stop while it is away is kept: back, its queue is given back paused, not playing on
            // (2026-10-30: a laptop started again playing what Home Assistant had paused while it was away).
            if matches!(command, Command::Pause | Command::Stop { .. }) || (matches!(command, Command::Toggle { .. }) && e.report.playing) {
                e.report.playing = false;
                self.save.notify_one();
            }
            return Err(ToggleError::Refused(format!("{name} is not connected.")));
        }
        let leaves = matches!(command, Command::Play { .. } | Command::Stop { .. });
        let standing = if leaves { e.standing() } else { None };
        // Played again: where its music went before is no longer news.
        if matches!(command, Command::Play { .. }) {
            e.moved_to = None;
        }
        let mut queue = e.queue.clone();
        let current = usize::try_from(e.index()).ok();
        let start = cratarr_rules::upcoming_start(current, queue.tracks.len());
        // What was to come, for the Undo of a shuffle or a clear.
        let before = matches!(command, Command::Shuffle { on: true } | Command::Clear).then(|| queue.tracks[start..].to_vec());
        // A jump past the next track moves it first, told as the move it is (SCENARIOS-HP HP2): players apply moves by entry.
        // One to a played track is an add of it again, played now (SCENARIOS-PB PB.14).
        let command = match command {
            Command::Jump { index, entry } => {
                let (moved, jump) = queue.jump_to(entry.as_deref(), index, current)?;
                if let Some(m) = moved {
                    let told = queue.edit_at(m, current)?;
                    Self::tell(e, name, &told, queue.version)?;
                }
                jump
            }
            other => other,
        };
        let told = queue.edit_at(command, current)?;
        Self::tell(e, name, &told, queue.version)?;
        let edited = queue != e.queue;
        if edited {
            e.told = queue.version;
        }
        if leaves {
            // Kept only once a queue took its place, or it stopped (decision 0033, amended).
            if standing.as_ref().is_some_and(|s| s.queue.id != queue.id || queue.tracks.is_empty()) {
                e.keep(standing);
            }
            if queue.tracks.is_empty() {
                (queue.id, queue.name, queue.renamed, queue.from) = (String::new(), String::new(), false, None);
            } else if let Some(kind) = started {
                queue.from = Some(kind.to_string());
            }
            let before = e.kept.len();
            e.kept.retain(|k| k.queue.id != queue.id);
            if e.kept.len() != before {
                e.kept_version += 1;
            }
        }
        let undo = before.filter(|b| !b.is_empty() && queue.tracks.get(start..) != Some(&b[..])).map(|tracks| Command::Restore { tracks });
        e.queue = queue;
        drop(entries);
        if edited {
            self.changed();
        }
        Ok(undo)
    }

    /// A command to a player as it is, its queue not edited here (a queue given back, a handover's stop).
    fn send(&self, name: &str, command: &Command) -> Result<(), ToggleError> {
        let mut entries = self.entries();
        let Some(e) = entries.get_mut(name) else { return Err(ToggleError::Refused(format!("No player is called {name}."))) };
        let version = e.queue.version;
        // A queue given back replaces the player's: what it reports from before does not count.
        if matches!(command, Command::Play { .. }) {
            e.told = version;
        }
        Self::tell(e, name, command, version)
    }

    /// Sends a command down a player's connection, with the version of the queue it leaves the player at.
    fn tell(e: &mut Entry, name: &str, command: &Command, version: u64) -> Result<(), ToggleError> {
        let json = serde_json::to_value(cratarr_base::app::playon_base::CommandEvent { command, version }).map_err(anyhow::Error::from)?;
        let what = json["command"].as_str().unwrap_or_default().to_string();
        let Some((_, tx)) = &e.connection else {
            tracing::warn!(target: "playon", player = name, command = what.as_str(), reason = "offline", "command not delivered");
            return Err(ToggleError::Refused(format!("{name} is not connected.")));
        };
        tx.try_send(json.to_string()).map_err(|err| {
            let reason = if matches!(err, mpsc::error::TrySendError::Full(_)) { "too many waiting" } else { "closed" };
            tracing::warn!(target: "playon", player = name, command = what.as_str(), reason, "command not delivered");
            ToggleError::Refused(format!("{name} does not take commands now."))
        })
    }

    /// The queue and position of `from` go to `to`, which plays them, with their entries; `from` stops (decision 0033).
    /// The queue moves on as itself, its id and name with it, and the player it left keeps it as it stood (0033 amended).
    /// What goes with the music (the owner, 2026-10-30): the sleep timer, whoever followed `from` (or the players of
    /// `also`, a group's that played it too), the queue requests waiting on it, its shared visuals, and whom `from`
    /// followed itself. Its stop names `to`, and so does its view a while (`moved_to`): every screen showing it
    /// switches there.
    async fn handover(&self, from: &str, to: &str, also: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        tracing::info!(target: "playon", player = from, to, "handover");
        if self.entries().get(from).is_some_and(|e| e.device.is_some()) {
            return Err(ToggleError::Refused(OWN_MUSIC.into()));
        }
        let (queue, index, position_ms, sleep, following) = {
            let entries = self.entries();
            let Some(e) = entries.get(from) else { return Err(ToggleError::Refused(format!("No player is called {from}."))) };
            let v = e.view(from, false);
            (e.queue.clone(), v.index.max(0) as usize, v.position_ms, e.report.sleep, e.following.clone().map(|f| (f, e.follow_away)))
        };
        if queue.tracks.is_empty() {
            return Err(ToggleError::Refused(format!("{from} has nothing to hand over.")));
        }
        let id = if queue.id.is_empty() { super::queue::new_entry() } else { queue.id.clone() };
        let name = if queue.name.is_empty() { name_of(&queue.tracks) } else { queue.name.clone() };
        let play = Command::Play {
            from: PlayFrom::default(),
            tracks: Some(queue.tracks.clone()),
            index,
            position_ms,
            shuffle: false,
            paused: false,
            queue_id: Some(id),
            queue_name: Some(name),
        };
        Box::pin(self.command(to, play, acting)).await?;
        self.settle(to, &queue, acting).await;
        // A sleep timer moves with the music: the time it ends, or the end of the track; the one here is cleared.
        if let Some(s) = sleep.filter(|s| s.at_ms.is_some() || s.end_of_track) {
            let _ = Box::pin(self.command(to, Command::Sleep { at_ms: s.at_ms, end_of_track: s.end_of_track }, acting)).await;
            let _ = Box::pin(self.command(from, Command::Sleep { at_ms: None, end_of_track: false }, acting)).await;
        }
        if let Some(e) = self.entries().get_mut(from) {
            e.moved_to = Some((MovedTo { player: to.to_string(), at: now_ms() }, Instant::now()));
        }
        // Whoever followed it follows the music there, put in line with what plays there now: the track and place
        // just handed over (the player there has not reported it yet).
        let now = queue.tracks.get(index).cloned().map(|t| (t, position_ms, true));
        for p in std::iter::once(from).chain(also.iter().map(String::as_str)) {
            self.follow_moved(p, to, now.clone());
        }
        let leader = self.owner_of(to).unwrap_or_default();
        let requests = self.requests.moved(from, to, &leader);
        if requests > 0 {
            tracing::info!(target: "playon", player = from, to, requests, "queue requests moved");
        }
        if let Some(app) = self.app.get().and_then(std::sync::Weak::upgrade) {
            app.visuals().moved(from, to);
        }
        // The music is on its way there; this one stopping is no reason to fail the handover. One that cannot be told
        // (offline) is stopped here as the stop would have left it, and stopped itself once it is back.
        let stop = Command::Stop { moved_to: Some(to.to_string()), kept: false };
        if Box::pin(self.command(from, stop, acting)).await.is_err() {
            self.stopped_away(from);
        }
        // It followed another's music itself (decision 0079): the player the music went to follows it now, if it
        // may (the stop above ended this one's following).
        if let Some((target, away)) = following {
            let user = self.account_of(to).unwrap_or_default();
            match self.follow(&user, to, target.clone(), away, true) {
                Ok(()) => tracing::info!(target: "playon", player = to, leader = target.player.as_str(), "following moved with the music"),
                Err(e) => {
                    tracing::info!(target: "playon", player = to, leader = target.player.as_str(), "following not moved: {e}");
                    self.notice(&user, &format!("{to} does not follow {}: {e}", target.user));
                }
            }
        }
        self.changed();
        Ok(())
    }

    /// Where player `name`'s music is now: the player a handover moved it to while that is shown, and on from there,
    /// a few moves at most and never round in a circle (a guest's host, an announcement); `name` itself when it moved
    /// nowhere.
    pub fn moved_on(&self, name: &str) -> String {
        let entries = self.entries();
        let mut seen = vec![name.to_string()];
        while seen.len() <= MOVES_FOLLOWED {
            let Some(next) = seen.last().and_then(|n| entries.get(n)).and_then(Entry::moved_now).map(|m| m.player.clone()) else { break };
            if seen.contains(&next) {
                break;
            }
            seen.push(next);
        }
        seen.pop().unwrap_or_else(|| name.to_string())
    }

    /// A queue's settings on the player that takes it up (a handover, a switch): repeat (repeat one too, decision 0033
    /// amended), Radio with its choice and count, favourites in or out, and Autoplay with its seed and bound (decision
    /// 0036, amended). Autoplay last (on turns repeat all off, and both came so). Its queue keeps what it was started
    /// from, and a name the owner gave it.
    async fn settle(&self, to: &str, queue: &Queue, acting: &cratarr_core::serve::who::Acting) {
        let _ = Box::pin(self.command(to, Command::Repeat { mode: queue.repeat }, acting)).await;
        let radio = Command::Radio {
            on: queue.radio,
            mode: None,
            seed: None,
            within: None,
            by: Some(queue.radio_by),
            count: Some(queue.radio_count().max(1)),
        };
        let _ = Box::pin(self.command(to, radio, acting)).await;
        let _ = Box::pin(self.command(to, Command::SkipFavourites { on: queue.skip_favourites }, acting)).await;
        let auto = match queue.autoplay.clone() {
            Some(a) => Command::Autoplay {
                mode: AutoplayMode::of(Some(a.mode)),
                albums: Some(a.albums),
                restart: Some(a.restart),
                seed: Some(a.seed),
                within: Some(a.within),
            },
            None => Command::Autoplay { mode: AutoplayMode::Stop, albums: None, restart: None, seed: None, within: None },
        };
        let _ = Box::pin(self.command(to, auto, acting)).await;
        let target = self.leader_of(to).unwrap_or_else(|| to.to_string());
        if let Some(e) = self.entries().get_mut(&target)
            && e.queue.id == queue.id
        {
            (e.queue.from, e.queue.renamed, e.queue.played_on) = (queue.from.clone(), queue.renamed, queue.played_on.clone());
        }
    }

    /// The tracks a play or an add names, and the one that plays first: a playlist's, the favourites or the library,
    /// chosen as every play is (app::play: at most 500, or the limit asked; the library's always drawn at random, 100
    /// unless told), or an album's, whole in its order. None when it names none (it brings its tracks).
    async fn picked(&self, name: &str, from: &PlayFrom, how: How, start: Option<super::play::Start>, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<Option<(Vec<QueueTrack>, usize)>, ToggleError> {
        use super::play::Collection;
        let (what, how, most) = match () {
            _ if from.album.is_some() => return Ok(own_album(self.playlists.served(), from, by).await?.map(|t| picked_from(t, how, start, from.limit.unwrap_or(QUEUE_MOST)))),
            _ if from.playlist.is_some() => (Collection::Playlist { id: self.playlist_named(from.playlist.as_deref().unwrap_or_default(), acting).await? }, how, from.limit),
            _ if from.favourites => (Collection::Favourites, how, from.limit),
            _ if from.library => (Collection::Library, How::Shuffle, Some(from.limit.unwrap_or(LIBRARY_PICK))),
            _ => return Ok(None),
        };
        let Some(app) = self.app.get().and_then(std::sync::Weak::upgrade) else { return Err(ToggleError::Refused("Cratarr is starting.".into())) };
        let start = if how == How::Shuffle { None } else { start };
        let owner = self.owner_of(name);
        let c = match super::play::choose_with(&*app, None, &what, how, start, most.unwrap_or(QUEUE_MOST), owner.as_deref(), acting).await {
            Ok(c) => c,
            Err(ToggleError::CannotPlay(_)) => return Ok(Some((Vec::new(), 0))),
            Err(e) => return Err(e),
        };
        Ok(Some((c.tracks, c.index)))
    }

    /// Start radio (decision 0036, amended), as the page's "Start radio" does it: Autoplay on, seeded from what the play
    /// names (a playlist, an album, the favourites, tracks) or else from the track that plays, in the player's own
    /// Autoplay mode (Similar at first); its first tracks play as a queue named "Radio: …".
    async fn start_radio(&self, name: &str, from: PlayFrom, tracks: Option<Vec<QueueTrack>>, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<(), ToggleError> {
        let seeds = match self.picked(name, &from, How::Play, None, acting, by.clone()).await?.map(|(t, _)| t).or(tracks) {
            Some(t) => t,
            None => self.get(name, acting).and_then(|v| v.track).into_iter().collect(),
        };
        let own = cratarr_base::source::cratarr::KIND.id;
        let seed: Vec<String> = seeds.iter().filter(|t| t.source == own).map(|t| t.id.clone()).collect();
        if seed.is_empty() {
            return Err(ToggleError::Refused("Nothing to start a radio from: play something of the library, or name a playlist or an album.".into()));
        }
        let (mode, albums, skip_favourites) = {
            let entries = self.entries();
            let q = entries.get(name).map(|e| &e.queue);
            let a = q.and_then(|q| q.autoplay.as_ref());
            (a.map(|a| a.mode).unwrap_or_default(), a.is_some_and(|a| a.albums), q.is_some_and(|q| q.skip_favourites))
        };
        let ask = super::radio::NextRequest {
            ask: cratarr_rules::radio::Ask {
                mode: mode.asks(),
                seed: seed.clone(),
                exclude: seed.clone(),
                last: None,
                count: Some(RADIO_START),
                albums,
                by: RadioBy::default(),
                skip_favourites,
                // Its account's "Similar by": a start from Home Assistant or another of Cratarr's own has no listener.
                similar_by: self.lib.served().and_then(|s| self.account_of(name).and_then(|u| cratarr_crates::app::crates_from_radio::similar_by_of(&s, &u))),
                folders: None,
            },
            within: None,
            // Its account's More music choice (0.9.5), as for its "Similar by".
            account: self.account_of(name),
        };
        let Some(app) = self.app.get().and_then(std::sync::Weak::upgrade) else { return Err(ToggleError::Refused("Cratarr is starting.".into())) };
        let first = super::radio::next_with(&*app, ask, acting, by).await?.tracks;
        if first.is_empty() {
            return Err(ToggleError::Refused("Nothing like it was found.".into()));
        }
        let title = from.name.clone().or(from.playlist.clone()).unwrap_or_else(|| name_of(&seeds));
        // Set before the play: a play of Autoplay's tracks only keeps its seed.
        let auto = Command::Autoplay { mode: AutoplayMode::of(Some(mode)), albums: Some(albums), restart: Some(false), seed: Some(seed), within: Some(None) };
        Box::pin(self.command(name, auto, acting)).await?;
        let play = Command::Play {
            from: PlayFrom { name: Some(format!("Radio: {title}")), ..PlayFrom::default() },
            tracks: Some(first),
            index: 0,
            position_ms: 0,
            shuffle: false,
            paused: false,
            queue_id: None,
            queue_name: None,
        };
        Box::pin(self.command(name, play, acting)).await?;
        let target = self.leader_of(name).unwrap_or_else(|| name.to_string());
        if let Some(e) = self.entries().get_mut(&target) {
            e.queue.from = Some("radio".into());
        }
        Ok(())
    }

    /// Queue history (decision 0033, amended): the player takes up its queue `id` where it was left, playing if it
    /// played, else paused there; the one it leaves is kept as it stood.
    async fn switch(&self, name: &str, id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        let kept = {
            let entries = self.entries();
            let Some(e) = entries.get(name) else { return Err(ToggleError::Refused(format!("No player is called {name}."))) };
            if !id.is_empty() && e.queue.id == id {
                return Ok(());
            }
            e.kept.iter().find(|k| k.queue.id == id).cloned()
        };
        let Some(k) = kept else { return Err(ToggleError::Refused("That queue is not kept.".into())) };
        let index = k.entry.as_deref().and_then(|x| k.queue.at(x)).unwrap_or(0);
        let play = Command::Play {
            from: PlayFrom { whole: true, ..PlayFrom::default() },
            tracks: Some(k.queue.tracks.clone()),
            index,
            position_ms: k.position_ms,
            shuffle: false,
            paused: !k.playing,
            queue_id: Some(k.queue.id.clone()),
            queue_name: Some(k.queue.name.clone()),
        };
        Box::pin(self.command(name, play, acting)).await?;
        self.settle(name, &k.queue, acting).await;
        tracing::info!(target: "playon", player = name, queue = k.queue.name.as_str(), "queue taken up again");
        self.changed();
        Ok(())
    }

    /// Queue history by where it was heard (decision 0033, amended 2026-10-19): the newest queue heard on an output or
    /// player `text` names, from this player's list, else from the same account's other players' lists (newest left
    /// first). Played here from where it stood.
    async fn switch_to_played_on(&self, name: &str, text: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(ToggleError::Refused("Played on what?".into()));
        }
        let found = {
            let entries = self.entries();
            let Some(me) = entries.get(name) else { return Err(ToggleError::Refused(format!("No player is called {name}."))) };
            let heard = |k: &&Kept| k.queue.played_on.iter().any(|p| p.named(text));
            let first = self.first_owner();
            let mine = |e: &Entry| e.owner.as_deref().or(first.as_deref()) == me.owner.as_deref().or(first.as_deref());
            me.kept.iter().find(heard).cloned().or_else(|| {
                entries.iter().filter(|(n, e)| n.as_str() != name && mine(e)).flat_map(|(_, e)| e.kept.iter().filter(heard)).max_by_key(|k| k.updated).cloned()
            })
        };
        let Some(k) = found else { return Err(ToggleError::Refused(format!("No queue played on {text}."))) };
        let index = k.entry.as_deref().and_then(|x| k.queue.at(x)).unwrap_or(0);
        let play = Command::Play {
            from: PlayFrom { whole: true, ..PlayFrom::default() },
            tracks: Some(k.queue.tracks.clone()),
            index,
            position_ms: k.position_ms,
            shuffle: false,
            paused: false,
            queue_id: Some(k.queue.id.clone()),
            queue_name: Some(k.queue.name.clone()),
        };
        Box::pin(self.command(name, play, acting)).await?;
        self.settle(name, &k.queue, acting).await;
        tracing::info!(target: "playon", player = name, queue = k.queue.name.as_str(), played_on = text, "queue taken up again");
        self.changed();
        Ok(())
    }

    /// Queue history: queue `id` (the one that plays too) renamed; kept then until deleted.
    fn rename_queue(&self, name: &str, id: &str, new: &str) -> Result<(), ToggleError> {
        let new: String = new.trim().chars().take(QUEUE_NAME_MAX).collect();
        if new.is_empty() {
            return Err(ToggleError::Refused("A queue needs a name.".into()));
        }
        let mut entries = self.entries();
        let Some(e) = entries.get_mut(name) else { return Err(ToggleError::Refused(format!("No player is called {name}."))) };
        let queue = if !id.is_empty() && e.queue.id == id {
            &mut e.queue
        } else if let Some(k) = e.kept.iter_mut().find(|k| k.queue.id == id) {
            &mut k.queue
        } else {
            return Err(ToggleError::Refused("That queue is not kept.".into()));
        };
        (queue.name, queue.renamed) = (new, true);
        e.kept_version += 1;
        drop(entries);
        self.changed();
        Ok(())
    }

    /// Queue history: queue `id` out of the list; not the one that plays (switch to another first).
    fn delete_queue(&self, name: &str, id: &str) -> Result<(), ToggleError> {
        let mut entries = self.entries();
        let Some(e) = entries.get_mut(name) else { return Err(ToggleError::Refused(format!("No player is called {name}."))) };
        if !id.is_empty() && e.queue.id == id {
            return Err(ToggleError::Refused("That queue plays: switch to another first.".into()));
        }
        let before = e.kept.len();
        e.kept.retain(|k| k.queue.id != id);
        if e.kept.len() == before {
            return Err(ToggleError::Refused("That queue is not kept.".into()));
        }
        e.kept_version += 1;
        drop(entries);
        self.changed();
        Ok(())
    }

    /// A player the music was handed away from without its knowing: its queue emptied here, as a stop does, so it is
    /// not given back when the player returns without one; the entries that moved kept, to stop it should it still
    /// play one of them.
    fn stopped_away(&self, name: &str) {
        let mut entries = self.entries();
        let Some(e) = entries.get_mut(name) else { return };
        e.moved = e.queue.tracks.iter().map(|t| t.entry.clone()).filter(|x| !x.is_empty()).collect();
        let standing = e.standing();
        e.keep(standing);
        if e.queue.edit_at(Command::Stop { moved_to: None, kept: false }, None).is_ok() {
            e.told = e.queue.version;
        }
        (e.queue.id, e.queue.name, e.queue.renamed, e.queue.from) = (String::new(), String::new(), false, None);
        e.report = Report { index: -1, volume: e.report.volume, ducked: e.report.ducked, ..Report::default() };
        e.at = Instant::now();
        drop(entries);
        tracing::info!(target: "playon", player = name, "stopped while offline");
        self.changed();
    }

    /// Cratarr serves groups' sound (decision 0037): on Snapcast's `port` (on `host`, when the players reach it on
    /// another host than Cratarr's pages), played `buffer_ms` after it is stamped.
    pub fn serve_sync_play(&self, port: u16, buffer_ms: u32, host: Option<String>) {
        *self.sync_play.lock().unwrap_or_else(|p| p.into_inner()) = Some((port, buffer_ms, host));
    }

    /// The host players reach sync play on, changed in Settings (0.9.8): the same port, the new host.
    pub fn set_sync_host(&self, host: Option<String>) {
        if let Some(s) = self.sync_play.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
            s.2 = host;
        }
    }

    fn sync_play(&self) -> Option<(u16, u32, Option<String>)> {
        self.sync_play.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// The leader of the group `name` plays in (itself when it leads); `None` when it plays alone.
    pub fn leader_of(&self, name: &str) -> Option<String> {
        self.entries().get(name).and_then(|e| e.leader.clone())
    }

    /// The players of `leader`'s group, the longest-joined first (the leader among them).
    fn group(&self, leader: &str) -> Vec<String> {
        let entries = self.entries();
        let mut players: Vec<(u64, String)> =
            entries.iter().filter(|(_, e)| e.leader.as_deref() == Some(leader)).map(|(n, e)| (e.joined, n.clone())).collect();
        players.sort();
        players.into_iter().map(|(_, n)| n).collect()
    }

    /// Tells a player the group it plays in (none: alone), as Cratarr knows it.
    fn tell_group(&self, name: &str) {
        let (port, buffer_ms, host) = self.sync_play().unwrap_or((crate::snapcast::PORT, crate::snapcast::BUFFER_MS, None));
        let leader = self.leader_of(name);
        let secret = self.entries().get(name).map(|e| e.secret.clone()).unwrap_or_default();
        let _ = self.send(name, &Command::Group { leader, host, port, buffer_ms, secret });
    }

    /// `name` plays with `to`'s group, which `to` leads when it plays in none (decision 0037). Out of any group it
    /// played in first.
    async fn join(&self, name: &str, to: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        if self.sync_play().is_none() {
            return Err(ToggleError::Refused("Sync play is not served here.".into()));
        }
        let leader = {
            let entries = self.entries();
            for n in [name, to] {
                let Some(e) = entries.get(n) else { return Err(ToggleError::Refused(format!("No player is called {n}."))) };
                if !e.online() {
                    return Err(ToggleError::Refused(format!("{n} is not connected.")));
                }
            }
            let leader = entries.get(to).and_then(|e| e.leader.clone()).unwrap_or_else(|| to.to_string());
            // A Kodi or a page in a browser follows, never leads (the owner): its sound cannot be sent on. It listens
            // to the group's sound over HTTP (`snapcast::listen`).
            if entries.get(&leader).is_some_and(|e| e.kind != PlayerKind::App) {
                return Err(ToggleError::Refused(format!("{leader} cannot lead a group: play on another player and add {leader} to it.")));
            }
            leader
        };
        if name == leader || self.leader_of(name).as_deref() == Some(leader.as_str()) {
            return Ok(());
        }
        if self.leader_of(name).is_some() {
            self.leave(name, acting).await?;
        }
        let newly_leads = {
            let mut entries = self.entries();
            let n = self.joins.fetch_add(2, Ordering::Relaxed);
            let newly = entries.get_mut(&leader).filter(|l| l.leader.is_none()).map(|l| {
                l.leader = Some(leader.clone());
                l.joined = n;
            });
            if let Some(e) = entries.get_mut(name) {
                e.leader = Some(leader.clone());
                e.joined = n + 1;
            }
            newly.is_some()
        };
        tracing::info!(target: "playon", player = name, leader = leader.as_str(), "joined a group");
        self.mark_grouped(&[name, leader.as_str()]).await;
        if newly_leads {
            self.tell_group(&leader);
        }
        self.tell_group(name);
        self.changed();
        Ok(())
    }

    /// `name` plays alone again. A leader's music goes on with the others, the longest-joined leading (a handover, as
    /// decision 0033's); the last one left plays alone.
    async fn leave(&self, name: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        let Some(leader) = self.leader_of(name) else { return Ok(()) };
        if let Some(e) = self.entries().get_mut(name) {
            e.leader = None;
        }
        self.tell_group(name);
        let rest = self.group(&leader);
        tracing::info!(target: "playon", player = name, leader = leader.as_str(), "left its group");
        if leader == name {
            // The longest-joined of the app's players leads on; with none (Kodis only), the first plays alone.
            let apps: Vec<String> = {
                let entries = self.entries();
                rest.iter().filter(|n| entries.get(*n).is_some_and(|e| e.kind == PlayerKind::App)).cloned().collect()
            };
            let next = apps.first().or(rest.first()).cloned();
            if let Some(next) = next.as_ref() {
                let alone = rest.len() == 1 || apps.is_empty();
                {
                    let mut entries = self.entries();
                    for n in &rest {
                        if let Some(e) = entries.get_mut(n) {
                            e.leader = (!alone).then(|| next.clone());
                        }
                    }
                }
                for n in &rest {
                    self.tell_group(n);
                }
                let _ = self.handover(name, next, &[], acting).await;
            }
        } else if rest.len() == 1 {
            // Only the leader left: it plays alone.
            if let Some(e) = self.entries().get_mut(&leader) {
                e.leader = None;
            }
            self.tell_group(&leader);
        }
        self.changed();
        Ok(())
    }

    /// The group `name` plays in ends: everyone in it plays alone (its music stays with the leader).
    fn dissolve(&self, name: &str) {
        let Some(leader) = self.leader_of(name) else { return };
        let players = self.group(&leader);
        {
            let mut entries = self.entries();
            for n in &players {
                if let Some(e) = entries.get_mut(n) {
                    e.leader = None;
                }
            }
        }
        for n in &players {
            self.tell_group(n);
        }
        self.changed();
    }

    /// Tracks sent by their ids only (a page sends a playlist's ids and looks their names up later) get their title,
    /// artist and album from the catalogue, so the player, the pages and Home Assistant all show them; a Bandcamp
    /// preview from its album's page (decision 0071).
    async fn named(&self, mut tracks: Vec<QueueTrack>, by: cratarr_outside::app::outside::By) -> Vec<QueueTrack> {
        let bc = cratarr_store::bandcamp_ids::SOURCE;
        if tracks.iter().all(|t| !t.name.is_empty()) {
            return tracks;
        }
        for t in tracks.iter_mut().filter(|t| t.source == bc && t.name.is_empty()) {
            if let Some(d) = cratarr_base::app::describe::bandcamp(self.lib.served(), &t.id, by.clone()).await {
                (t.name, t.artist, t.album, t.album_id) = (d.name, d.artist, d.album, d.album_id);
                t.duration_secs = t.duration_secs.or(d.duration_secs);
            }
        }
        if tracks.iter().all(|t| !t.name.is_empty() || t.source == bc) {
            return tracks;
        }
        let (cat, sent) = (self.lib.catalogue(), tracks.clone());
        let named = cratarr_core::run::spawn_blocking(move || {
            let mut tracks = tracks;
            let mut by_source: HashMap<String, Vec<usize>> = HashMap::new();
            for (i, t) in tracks.iter().enumerate().filter(|(_, t)| t.name.is_empty() && t.source != bc) {
                by_source.entry(t.source.clone()).or_default().push(i);
            }
            for (source, at) in by_source {
                let ids: Vec<String> = at.iter().map(|&i| tracks[i].id.clone()).collect();
                let Ok(rows) = cat.source_rows(&source, &ids) else { continue };
                for (&i, r) in at.iter().zip(rows) {
                    let t = &mut tracks[i];
                    t.name = r.title.unwrap_or_default();
                    t.artist = t.artist.take().or(r.artist);
                    t.album = t.album.take().or(r.album);
                }
            }
            tracks
        })
        .await;
        named.unwrap_or(sent)
    }

    /// The playlist a name means, as its id, which Play On then asks for (X6: ids are `pl-<hex>` since 0.16, and Home Assistant
    /// plays playlists by their spoken names): among the asking account's own playlists and those others share (`reach`'s), as
    /// `named_in` finds it ("Restaurant de Lift" for "Restaurant De Lift").
    pub async fn playlist_named(&self, playlist: &str, acting: &cratarr_core::serve::who::Acting) -> Result<String, ToggleError> {
        let list: Vec<(String, String, bool)> = self.playlists.view(None, acting).await?.into_iter().map(|p| (p.id, p.name, p.mine)).collect();
        named_in(&list, playlist).ok_or(ToggleError::UnknownPlaylist)
    }

    pub fn settings(&self) -> PlayOnSettings {
        self.settings.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub async fn save_settings(self: &Arc<Self>, draft: PlayOnSettings, acting: &cratarr_core::serve::who::Acting) -> Result<PlayOnSettingsView, ToggleError> {
        let Some(file) = self.file.clone() else { return Err(ToggleError::SettingsReadOnly) };
        let mut webhooks = Vec::new();
        for w in draft.webhooks.iter().map(|w| w.trim()).filter(|w| !w.is_empty()) {
            if !(w.starts_with("http://") || w.starts_with("https://")) || reqwest::Url::parse(w).is_err() {
                return Err(ToggleError::BadSettings(format!("{w} is not a web address (http:// or https://)")));
            }
            webhooks.push(w.to_string());
        }
        let before = self.settings();
        let mut kodi: Vec<super::kodi::KodiConfig> = Vec::new();
        for k in draft.kodi {
            let name = k.name.trim().to_string();
            valid_name(&name)?;
            let url = k.url.trim().to_string();
            if !(url.starts_with("http://") || url.starts_with("https://")) || reqwest::Url::parse(&url).is_err() {
                return Err(ToggleError::BadSettings(format!("{url} is not Kodi's web address (http://host:8080)")));
            }
            let stream_from = k.stream_from.trim().trim_end_matches('/').to_string();
            if !stream_from.is_empty() && reqwest::Url::parse(&stream_from).is_err() {
                return Err(ToggleError::BadSettings(format!("{stream_from} is not an address")));
            }
            if kodi.iter().any(|o| o.name == name) {
                return Err(ToggleError::BadSettings(format!("two Kodis are called {name}")));
            }
            let was = before.kodi.iter().find(|o| o.name == name);
            let password = if k.password.is_empty() { was.map(|o| o.password.clone()).unwrap_or_default() } else { k.password };
            // Whose device it is: as it was, else the administrator's who adds it.
            let owner = was.and_then(|o| o.owner.clone()).or_else(|| self.whose(acting).map(|a| a.to_string()) /* I2: playing next */);
            kodi.push(super::kodi::KodiConfig { name, url, user: k.user.trim().to_string(), password, stream_from, owner });
        }
        let saved = PlayOnSettings { webhooks, delays: before.delays, grouped: before.grouped, kodi };
        let body = serde_json::to_string_pretty(&saved).map_err(anyhow::Error::from)?;
        cratarr_core::run::spawn_blocking(move || write_private(&file, &body)).await.map_err(|e| anyhow::anyhow!("{e}"))??;
        *self.settings.lock().unwrap_or_else(|p| p.into_inner()) = saved;
        self.start_kodis();
        self.changed();
        Ok(self.settings_view())
    }

    /// The account a player is a device of (the first administrator for one from before accounts).
    pub fn owner_of(&self, name: &str) -> Option<String> {
        self.entries().get(name).and_then(|e| e.owner.clone()).or_else(|| self.first_owner())
    }

    /// Forgets the players still named as a browser names itself (`generic_name`) that have been offline for
    /// `GENERIC_IDLE` (the owner, 2026-10-24: "a rather short expiration time after becoming idle", under the hood too):
    /// their queue, delay and group mark with them, as `forget` does. A Kodi, or a player given a name, stays.
    fn expire_generic(&self) {
        let now = SystemTime::now();
        let gone: Vec<String> = {
            let mut entries = self.entries();
            let gone: Vec<String> = entries
                .iter()
                .filter(|(n, e)| {
                    !e.online()
                        && e.kind != PlayerKind::Kodi
                        && generic_name(n)
                        && now.duration_since(e.offline_since.unwrap_or(e.seen)).is_ok_and(|idle| idle >= GENERIC_IDLE)
                })
                .map(|(n, _)| n.clone())
                .collect();
            for n in &gone {
                entries.remove(n);
            }
            gone
        };
        if gone.is_empty() {
            return;
        }
        {
            let mut settings = self.settings.lock().unwrap_or_else(|p| p.into_inner());
            for n in &gone {
                settings.delays.remove(n);
                settings.grouped.remove(n);
            }
        }
        tracing::info!(target: "playon", players = ?gone, "generically named players forgotten, offline too long");
        self.changed();
    }

    /// Players that have now been in a group, kept in `players.json` (when there is one) the first time.
    async fn mark_grouped(&self, names: &[&str]) {
        let saved = {
            let mut settings = self.settings.lock().unwrap_or_else(|p| p.into_inner());
            let mut new = false;
            for n in names {
                new |= settings.grouped.insert(n.to_string());
            }
            new.then(|| settings.clone())
        };
        let (Some(saved), Some(file)) = (saved, self.file.clone()) else { return };
        let Ok(body) = serde_json::to_string_pretty(&saved) else { return };
        if let Err(e) = cratarr_core::run::spawn_blocking(move || write_private(&file, &body)).await.map_err(anyhow::Error::from).and_then(|r| r) {
            tracing::warn!(target: "playon", "the grouped players were not kept: {e:#}");
        }
    }

    /// A player's speaker delay (ms).
    pub fn delay_of(&self, name: &str) -> u16 {
        self.settings.lock().unwrap_or_else(|p| p.into_inner()).delays.get(name).copied().unwrap_or(0)
    }

    /// Sets a player's speaker delay (0 to [`MAX_DELAY_MS`]); heard at once in a group. Saved in `players.json` when
    /// there is one.
    pub async fn set_delay(&self, name: &str, ms: u16, acting: &cratarr_core::serve::who::Acting) -> Result<u16, ToggleError> {
        valid_name(name)?;
        self.owned(name, acting)?;
        // A Kodi's delay is its own buffering too: up to the group's whole buffer.
        let kodi = self.entries().get(name).is_some_and(|e| e.kind == PlayerKind::Kodi);
        let ms = ms.min(if kodi { crate::snapcast::BUFFER_MS as u16 } else { MAX_DELAY_MS });
        let saved = {
            let mut settings = self.settings.lock().unwrap_or_else(|p| p.into_inner());
            if ms == 0 {
                settings.delays.remove(name);
            } else {
                settings.delays.insert(name.to_string(), ms);
            }
            settings.clone()
        };
        if let Some(file) = self.file.clone() {
            let body = serde_json::to_string_pretty(&saved).map_err(anyhow::Error::from)?;
            cratarr_core::run::spawn_blocking(move || write_private(&file, &body)).await.map_err(|e| anyhow::anyhow!("{e}"))??;
        }
        self.changed();
        Ok(ms)
    }

    /// POSTs the player list to every webhook after each change (changes close together go out as one).
    fn tell_webhooks(self: Arc<Self>) {
        let mut rx = self.changed.subscribe();
        let me = Arc::downgrade(&self);
        drop(self);
        cratarr_core::run::spawn(async move {
            // Never a redirect (O1).
            let http = cratarr_store::app::reach::lan_client().timeout(WEBHOOK_TIMEOUT).build().expect("a plain client builds");
            // Each webhook's failures in a row, so the log shows when a bad spell began, why, and when it ended.
            let mut failing: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
            loop {
                // Behind (more changes than the channel holds) is a change too; closed is Cratarr stopping.
                if let Err(broadcast::error::RecvError::Closed) = rx.recv().await {
                    return;
                }
                tokio::time::sleep(SETTLE).await;
                while rx.try_recv().is_ok() {}
                let Some(me) = me.upgrade() else { return };
                // Home Assistant's: its key acts for the first administrator, whose players these are (decision 0051);
                // every one while signing in is off.
                let reach = me.playlists.served().filter(|s| s.sign_in_required()).and_then(|s| s.users.owner());
                let (hooks, players) = (me.settings().webhooks, me.list_for(reach.as_deref(), &cratarr_core::serve::who::Acting::Cratarr));
                let seq = me.seq.fetch_add(1, Ordering::Relaxed) + 1;
                drop(me);
                if hooks.is_empty() {
                    continue;
                }
                let body = serde_json::json!({ "seq": seq, "players": players });
                for url in hooks {
                    let started = std::time::Instant::now();
                    let sent = http.post(&url).json(&body).send().await.and_then(|r| r.error_for_status());
                    if let Err(e) = sent {
                        let n = failing.entry(url.clone()).or_insert(0);
                        *n += 1;
                        let (hook, e) = (hook_shown(&url), e.without_url());
                        tracing::warn!("Play On webhook {hook} failed after {} ms ({n} in a row): {}", started.elapsed().as_millis(), causes(&e));
                    } else if let Some(n) = failing.remove(&url) {
                        tracing::info!("Play On webhook {} answers again, after {n} failures", hook_shown(&url));
                    }
                }
            }
        });
    }
}

/// A Play On webhook as a log line names it: the address's scheme, host and port, never its path, whose webhook id is the
/// hook's only credential (the audit of 0.18.8, L1).
fn hook_shown(url: &str) -> String {
    match reqwest::Url::parse(url) {
        Ok(u) if u.has_host() => u.origin().ascii_serialization(),
        _ => "a webhook (no valid address)".to_string(),
    }
}

/// An error with each of its causes. reqwest's own message leaves them out: a refused connection, a timeout and a name
/// not found all read "error sending request for url".
fn causes(e: &dyn std::error::Error) -> String {
    let mut out = e.to_string();
    let mut cause = e.source();
    while let Some(c) = cause {
        out.push_str(": ");
        out.push_str(&c.to_string());
        cause = c.source();
    }
    out
}

/// What the Snapcast server asks of Play On (decision 0037).
impl crate::snapcast::Groups for PlayOn {
    fn leader_of(&self, player: &str) -> Option<String> {
        PlayOn::leader_of(self, player)
    }

    fn latency_of(&self, player: &str) -> i32 {
        i32::from(self.delay_of(player))
    }

    fn admits(&self, player: &str, secret: &str) -> bool {
        self.entries().get(player).is_some_and(|e| !secret.is_empty() && same(e.secret.as_bytes(), secret.as_bytes()))
    }

    fn volume_of(&self, player: &str) -> u8 {
        self.entries().get(player).map_or(100, |e| {
            let v = e.report.volume.min(100);
            if e.report.ducked { (f32::from(v) * DUCKED) as u8 } else { v }
        })
    }
}

/// A player's sync play secret: 16 random bytes, as hex.
fn new_secret() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the operating system's random source");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Equal, in a time that does not tell how much of it is.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A ducked player plays at this part of its volume (as the app ducks: PlayOnLink's DUCKED).
const DUCKED: f32 = 0.25;

/// The commands for one connected player; dropping it (the connection closed) marks the player offline.
pub struct Commands {
    rx: mpsc::Receiver<String>,
    play_on: Arc<PlayOn>,
    name: String,
    id: u64,
}

impl tokio_stream::Stream for Commands {
    type Item = String;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<String>> {
        self.rx.poll_recv(cx)
    }
}

impl Drop for Commands {
    fn drop(&mut self) {
        self.play_on.disconnected(&self.name, self.id);
    }
}

/// A command's name as players are told it (`play`, `stop`…), for the log.
fn command_name(c: &Command) -> String {
    serde_json::to_value(c).ok().and_then(|v| v["command"].as_str().map(str::to_string)).unwrap_or_default()
}

/// A track as its source knows it, to tell whether two are the same track.
fn key(t: Option<&QueueTrack>) -> Option<(String, String)> {
    t.map(|t| (t.source.clone(), t.id.clone()))
}

fn valid_name(name: &str) -> Result<(), ToggleError> {
    if name.trim().is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(ToggleError::BadSettings("a player's name is 1 to 64 characters, no control characters".into()));
    }
    Ok(())
}

/// Tracks given (or an album's), picked by the rules every play follows (cratarr-rules): at most `most` (at most 500),
/// in order from the one at `start`, or a shuffle of them; the one that plays first with them. Their own order is kept
/// on them first (`n`).
fn picked_from(tracks: Vec<QueueTrack>, how: How, start: Option<super::play::Start>, most: usize) -> (Vec<QueueTrack>, usize) {
    let tracks = numbered(tracks);
    let at = match start {
        Some(super::play::Start::Place(p)) => Some(p),
        _ => None,
    };
    let p = cratarr_rules::pick(tracks.len(), how, at, most.clamp(1, QUEUE_MOST), &mut super::play::rng());
    (cratarr_rules::take(&tracks, &p.chosen), p.index)
}

/// The album's or playlist's own order kept on its tracks, where they came without (Repeat all's rounds follow it).
fn numbered(mut tracks: Vec<QueueTrack>) -> Vec<QueueTrack> {
    for (i, t) in tracks.iter_mut().enumerate().filter(|(_, t)| t.lane.is_none() && t.n.is_none()) {
        t.n = u32::try_from(i).ok();
    }
    tracks
}

/// A Bandcamp album's tracks that can be heard, as players hold them (SPLIT-PLAN P8: up here, with `QueueTrack`).
pub trait QueueTracks {
    fn queue_tracks(&self) -> Vec<QueueTrack>;
}

impl QueueTracks for cratarr_outside::bandcamp::Album {
    /// Its tracks that can be heard, as players hold them (`QueueTrack`): each with its own name, artist, album and
    /// length from the page, its album's id `track_id(page, 0)`.
    fn queue_tracks(&self) -> Vec<QueueTrack> {
        let album_id = cratarr_outside::bandcamp::track_id(&self.url, 0);
        self.tracks
            .iter()
            .filter(|t| t.plays())
            .map(|t| QueueTrack {
                source: cratarr_store::bandcamp_ids::SOURCE.into(),
                id: cratarr_outside::bandcamp::track_id(&self.url, t.n),
                name: t.title.clone(),
                artist: Some(t.artist.clone().unwrap_or_else(|| self.artist.clone())),
                album: Some(self.title.clone()),
                album_id: Some(album_id.clone()),
                duration_secs: t.duration_secs,
                n: Some(t.n),
                ..Default::default()
            })
            .collect()
    }
}

/// An album of Cratarr's own library (decision 0032) for `play` and `add`, in its order, or a Bandcamp album by its id
/// (`track_id(page, 0)`, decision 0071) as its previews. `None` when none is asked for.
async fn own_album(served: Option<Arc<cratarr_served::serve::Serve>>, from: &PlayFrom, by: cratarr_outside::app::outside::By) -> Result<Option<Vec<QueueTrack>>, ToggleError> {
    let Some(album) = from.album.clone() else { return Ok(None) };
    if cratarr_store::bandcamp_ids::is_preview(&album) {
        let (page, _) = cratarr_store::bandcamp_ids::read_id(&album).ok_or_else(|| ToggleError::Refused("That is not an album on Bandcamp.".into()))?;
        let a = cratarr_outside::bandcamp::Bandcamp::get().album(&page, by).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
        return Ok(Some(a.queue_tracks()));
    }
    let Some(served) = served else { return Err(ToggleError::Refused("Cratarr's own library is not open.".into())) };
    let reading = served.clone();
    let songs = cratarr_core::run::spawn_blocking(move || -> Result<Vec<cratarr_store::serve::api::Song>> {
        Ok(reading.library.album(&album)?.and_then(|a| a.song).unwrap_or_default())
    })
    .await
    .map_err(|e| anyhow::anyhow!("{e}"))??;
    Ok(Some(songs.into_iter().map(|s| super::play::own_track(Some(&served), s)).collect()))
}

/// Written whole (a temporary file, then renamed), readable by the owner only: webhook addresses can carry secrets.
fn write_private(path: &std::path::Path, body: &str) -> Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("json.tmp");
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp).with_context(|| format!("cannot write {}", tmp.display()))?;
    f.write_all(body.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path).with_context(|| format!("cannot replace {}", path.display()))
}

/// Test helpers, for this module's tests and those of the crates above (`PlayOn::for_tests`, SPLIT-PLAN 3.2).
#[cfg(any(test, feature = "test-utils"))]
pub mod testing {
    use super::*;

    /// Play On over an empty library, with no files kept.
    pub async fn play_on() -> Arc<PlayOn> {
        static N: AtomicU64 = AtomicU64::new(0);
        let d = std::env::temp_dir().join(format!("cratarr-playon-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(d.join(cratarr_store::playlists::PLAYLIST_DIR)).unwrap();
        // Cratarr's own server, as `App::new` and `main` wire it (G3: who administers and whose players are its word): no account, so
        // signing in is off; its user data the library's, the library's catalogue attached to it both ways.
        let served = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        let lib = cratarr_base::app::library::Library::new(None, Some(d.to_string_lossy().into_owned()), Vec::new(), Default::default(), None, served.userdata.clone(), None, Some(&served)).await.unwrap();
        served.attach_catalogue(lib.catalogue());
        let journal = Arc::new(cratarr_store::journal::Journal::open(None).unwrap());
        let state = cratarr_store::sync_state::SyncState::open(None).unwrap();
        let sync = Arc::new(cratarr_base::app::sync::SyncService::new(lib.clone(), state, journal.clone()));
        PlayOn::new(lib.clone(), Arc::new(PlaylistService::for_tests(lib, sync, journal, Some(served))), None)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
            use cratarr_base::{app::along_base::FollowTarget, app::playon_base::AnnounceState, app::playon_base::Announcing, app::playon_base::Command, app::playon_base::Landing, app::playon_base::LinkView, app::playon_base::MovedTo, app::playon_base::Output, app::playon_base::PlayFrom, app::playon_base::QueueTrack, app::playon_base::ReportedLink, app::playon_base::Sleep, app::playon_base::TrackIds};

    /// The audit of 0.18.8 (L1): a failing Play On webhook was logged with its whole address, webhook id and all, and kept in
    /// diagnostics. A log line names the host only, and reqwest's error goes without its address.
    #[test]
    fn a_webhook_is_logged_without_its_id() {
        assert_eq!(hook_shown("http://homeassistant.local:8123/api/webhook/cratarr_players_abc123"), "http://homeassistant.local:8123");
        assert_eq!(hook_shown("https://ha.example.org/api/webhook/abc?x=1"), "https://ha.example.org");
        assert_eq!(hook_shown("not an address"), "a webhook (no valid address)");
        let src = cratarr_test_utils::code::production(include_str!("playon.rs"));
        let (whole, bare) = (concat!("webhook {", "url}"), concat!("e.without", "_url()"));
        assert!(!src.contains(whole), "a log line names a webhook by its whole address");
        assert!(src.contains(bare), "reqwest's error carries the address: logged without_url()");
    }

    /// A saved queue of one track in `lane`, as `queues.json` holds it: any word, so one no player writes can be written.
    fn saved_with_lane(lane: &str) -> serde_json::Value {
        let track = QueueTrack { id: "tr-1".into(), source: "cratarr".into(), ..Default::default() };
        let mut v = serde_json::to_value(Saved { queue: Queue { tracks: vec![track], ..Default::default() }, ..Default::default() }).unwrap();
        v["tracks"][0]["lane"] = lane.into();
        v
    }

    /// Saved queues that did not all read are kept aside as they were before the first save writes only what came back:
    /// one copy, the latest, replaced each time; none where everything read.
    #[test]
    fn saved_queues_that_did_not_all_read_are_kept_aside() {
        let d = std::env::temp_dir().join(format!("cratarr-queues-unread-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let (file, aside) = (d.join("queues.json"), d.join("queues.unread.json"));
        let one_left_out = serde_json::json!({ "player-a": saved_with_lane("elsewhere"), "player-b": saved_with_lane("autoplay") }).to_string();
        std::fs::write(&file, &one_left_out).unwrap();
        assert_eq!(read_saved_queues(&file).keys().map(String::as_str).collect::<Vec<_>>(), ["player-b"]);
        assert_eq!(std::fs::read_to_string(&aside).ok().as_deref(), Some(one_left_out.as_str()), "kept aside as it was");
        std::fs::write(&file, "[1, 2]").unwrap();
        assert!(read_saved_queues(&file).is_empty());
        assert_eq!(std::fs::read_to_string(&aside).ok().as_deref(), Some("[1, 2]"), "one copy, the latest");
        std::fs::remove_file(&aside).unwrap();
        std::fs::write(&file, serde_json::json!({ "player-b": saved_with_lane("autoplay") }).to_string()).unwrap();
        assert_eq!(read_saved_queues(&file).len(), 1);
        assert!(!aside.exists(), "nothing left out: nothing kept aside");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "no copies besides");
        std::fs::remove_dir_all(&d).ok();
    }

    /// One saved queue that will not read (here a lane no player writes) is left out for its player alone, named; another
    /// player's comes back. A file that is no map of players is an error, not an empty start.
    #[test]
    fn a_saved_queue_that_will_not_read_is_left_out_alone() {
        let text = serde_json::json!({ "player-a": saved_with_lane("elsewhere"), "player-b": saved_with_lane("autoplay") }).to_string();
        let (saved, unread) = saved_queues(&text).unwrap();
        assert_eq!(saved.keys().map(String::as_str).collect::<Vec<_>>(), ["player-b"], "the other player's queue comes back");
        assert_eq!(unread.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), ["player-a"], "the one left out is named");
        assert!(saved_queues("[1, 2]").is_err(), "no map of players");
    }

    /// The fixture's store is what 0.15 left, or a move proved on it proves nothing: a player reads it.
    #[test]
    fn the_queues_of_0_15_are_read_as_a_player_reads_them() {
        let saved: HashMap<String, Saved> = serde_json::from_str(include_str!("../../../../tests/fixtures/0.15/queues.json")).unwrap();
        let player = &saved["a player"];
        assert_eq!((player.queue.tracks.len(), player.kept.len(), player.position_ms), (2, 1, 1500));
        assert_eq!(player.kept[0].queue.autoplay.as_ref().and_then(|a| a.within.clone()), Some(Within::Crate { id: "like:al-4Jx9dQszNKgnbo4mZtic7y@50".into(), without: Vec::new() }));
    }

    /// A queue is what plays on: each track by its id, its album for its cover, what its Autoplay stays close to and inside,
    /// and the queues it left behind. The store goes through the mover as JSON and comes back as a server reads it.
    #[test]
    fn a_queue_keeps_playing_after_the_move() {
        const OLD: &str = "al-5vcUvYmuWJAgyxLXEUmaPz";
        let d = std::env::temp_dir().join(format!("cratarr-queue-moved-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let track = |id: &str, entry: &str| QueueTrack { source: "cratarr".into(), id: id.into(), album_id: Some(OLD.into()), entry: entry.into(), ..QueueTrack::default() };
        let queue = |within| Queue {
            tracks: vec![track("tr-9", "e1"), track("tr-2", "e2")],
            autoplay: Some(Autoplay { seed: vec!["tr-9".into()], within: Some(within), ..Autoplay::default() }),
            ..Queue::default()
        };
        let source = "cratarr".to_string();
        let saved = Saved {
            queue: queue(Within::Album { source: source.clone(), id: OLD.into() }),
            entry: Some("e1".into()),
            position_ms: 5000,
            playing: true,
            kept: vec![
                Kept { queue: queue(Within::Crate { id: format!("like:{OLD}@50"), without: Vec::new() }), ..Kept::default() },
                Kept { queue: queue(Within::Tracks { source: source.clone(), ids: vec!["tr-9".into(), "tr-2".into()] }), ..Kept::default() },
            ],
            ..Saved::default()
        };
        std::fs::write(d.join("queues.json"), serde_json::to_vec(&HashMap::from([("Kitchen".to_string(), saved)])).unwrap()).unwrap();
        let moved = cratarr_store::moved::Moved { ids: [(OLD, "al-7"), ("tr-9", "tr-4")].map(|(a, b)| (a.to_string(), b.to_string())).into(), ..Default::default() };
        let report = moved.stores(&d).unwrap();
        let back: HashMap<String, Saved> = serde_json::from_slice(&std::fs::read(d.join("queues.json")).unwrap()).unwrap();
        let kitchen = &back["Kitchen"];
        let ids = |q: &Queue| q.tracks.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&kitchen.queue), ["tr-4", "tr-2"]);
        assert!(kitchen.queue.tracks.iter().all(|t| t.album_id.as_deref() == Some("al-7")), "a cover found by its album");
        assert_eq!((kitchen.entry.as_deref(), kitchen.position_ms, kitchen.playing), (Some("e1"), 5000, true), "where it stood, by its entry");
        let autoplay = |q: &Queue| q.autoplay.clone().unwrap();
        assert_eq!(autoplay(&kitchen.queue).seed, ["tr-4"]);
        assert_eq!(autoplay(&kitchen.queue).within, Some(Within::Album { source: source.clone(), id: "al-7".into() }));
        assert_eq!(ids(&kitchen.kept[0].queue), ["tr-4", "tr-2"], "a queue left behind too");
        assert_eq!(autoplay(&kitchen.kept[0].queue).within, Some(Within::Crate { id: "like:al-7@50".into(), without: Vec::new() }));
        assert_eq!(autoplay(&kitchen.kept[1].queue).within, Some(Within::Tracks { source, ids: vec!["tr-4".into(), "tr-2".into()] }));
        assert_eq!(report.table_named("queues.json").unwrap().before, 1);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_webhook_failure_is_logged_with_its_causes() {
        #[derive(Debug, thiserror::Error)]
        #[error("error sending request for url")]
        struct Sending(#[source] std::io::Error);
        let refused = Sending(std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "connection refused"));
        assert_eq!(causes(&refused), "error sending request for url: connection refused");
        assert_eq!(causes(&std::io::Error::other("plain")), "plain");
    }

    #[test]
    fn commands_read_as_home_assistant_sends_them_and_reach_the_player_resolved() {
        let c: Command = serde_json::from_str(r#"{"command":"play","playlist":"Chill","shuffle":true}"#).unwrap();
        let chill = PlayFrom { playlist: Some("Chill".into()), ..PlayFrom::default() };
        assert_eq!(c, Command::Play { from: chill, tracks: None, index: 0, position_ms: 0, shuffle: true, paused: false, queue_id: None, queue_name: None });
        let c: Command = serde_json::from_str(r#"{"command":"play","library":true,"shuffle":true,"limit":50}"#).unwrap();
        let library = PlayFrom { library: true, limit: Some(50), ..PlayFrom::default() };
        assert_eq!(c, Command::Play { from: library, tracks: None, index: 0, position_ms: 0, shuffle: true, paused: false, queue_id: None, queue_name: None });
        let c: Command = serde_json::from_str(r#"{"command":"play","album":"al-x"}"#).unwrap();
        assert!(matches!(c, Command::Play { from: PlayFrom { album: Some(a), favourites: false, .. }, .. } if a == "al-x"));
        let c: Command = serde_json::from_str(r#"{"command":"seek","percent":50}"#).unwrap();
        assert_eq!(c, Command::Seek { position_ms: None, percent: Some(50.0), by_ms: None, wind: false });
        assert_eq!(serde_json::from_str::<Command>(r#"{"command":"duck"}"#).unwrap(), Command::Duck);
        // The announce channel (0.9): a clip by url, its id the caller's or none (Cratarr gives one).
        assert_eq!(
            serde_json::from_str::<Command>(r#"{"command":"announce","url":"http://ha:8123/api/tts_proxy/a.mp3","id":"ha-1"}"#).unwrap(),
            Command::Announce { url: "http://ha:8123/api/tts_proxy/a.mp3".into(), id: "ha-1".into() }
        );
        assert_eq!(serde_json::from_str::<Command>(r#"{"command":"announce","url":"u"}"#).unwrap(), Command::Announce { url: "u".into(), id: String::new() });
        let r: Report = serde_json::from_str(r#"{"index":0,"position_ms":0,"playing":true,"announce":{"id":"ha-1","state":"done"}}"#).unwrap();
        assert_eq!(r.announce, Some(Announcing { id: "ha-1".into(), state: AnnounceState::Done, error: None, timeline: None }));
        // With its timeline (0.9.1): each part as far as it came, and the duck's exit after the speech.
        let r: Report = serde_json::from_str(
            r#"{"index":0,"position_ms":0,"playing":true,"announce":{"id":"ha-2","state":"done","timeline":{"clip_ms":2400,"started_ms":120,"ducked_ms":150,"speech_end_ms":2380,"released_ms":3100,"done_ms":3350}}}"#,
        )
        .unwrap();
        let a = r.announce.unwrap();
        let t = a.timeline.clone().unwrap();
        assert_eq!((t.clip_ms, t.done_ms, t.gave_up), (Some(2400), Some(3350), false));
        assert_eq!(t.release_after_speech_ms(), Some(720));
        assert_eq!(
            a.summary(),
            "announcement ha-2 done: clip 2400 ms, started 120 ms, ducked 150 ms, speech ended 2380 ms, released 3100 ms, done 3350 ms; the music back up 720 ms after the speech"
        );
        let gave_up: Announcing = serde_json::from_str(r#"{"id":"ha-3","state":"failed","error":"the music stopped under it","timeline":{"clip_ms":2000,"gave_up":true}}"#).unwrap();
        assert_eq!(gave_up.summary(), "announcement ha-3 failed (the music stopped under it): clip 2000 ms; given up");
        // To the player: tracks, never the playlist's name or the shuffle wish.
        let to_player = Command::play(vec![], 2, 5);
        assert_eq!(serde_json::to_string(&to_player).unwrap(), r#"{"command":"play","tracks":[],"index":2,"position_ms":5}"#);
        assert_eq!(serde_json::to_string(&Command::Seek { position_ms: Some(9), percent: None, by_ms: None, wind: false }).unwrap(), r#"{"command":"seek","position_ms":9}"#);
        // The sleep timer: a time, the end of the track, or null to clear it; passed on as it came.
        let c: Command = serde_json::from_str(r#"{"command":"sleep","at_ms":1760000000000}"#).unwrap();
        assert_eq!(c, Command::Sleep { at_ms: Some(1_760_000_000_000), end_of_track: false });
        assert_eq!(serde_json::to_string(&c).unwrap(), r#"{"command":"sleep","at_ms":1760000000000}"#);
        let c: Command = serde_json::from_str(r#"{"command":"sleep","at_ms":null,"end_of_track":true}"#).unwrap();
        assert_eq!(serde_json::to_string(&c).unwrap(), r#"{"command":"sleep","at_ms":null,"end_of_track":true}"#);
        let mut q = Queue::default();
        assert_eq!(q.edit(Command::Sleep { at_ms: None, end_of_track: false }).unwrap(), Command::Sleep { at_ms: None, end_of_track: false });
        assert_eq!(q.version, 0);
    }

    #[test]
    fn a_sleep_timer_shows_while_the_player_keeps_one() {
        let mut e = Entry::new();
        assert_eq!(e.view("p", false).sleep, None);
        e.report.sleep = Some(Sleep { at_ms: Some(5), end_of_track: false });
        assert_eq!(e.view("p", false).sleep, Some(Sleep { at_ms: Some(5), end_of_track: false }));
        // One that fired, reported empty, is no timer.
        e.report.sleep = Some(Sleep::default());
        assert_eq!(e.view("p", false).sleep, None);
    }

    #[test]
    fn a_player_its_device_holds_back_says_why() {
        let mut e = Entry::new();
        assert_eq!(e.view("p", false).held, None);
        // As the app reports it (decision 0031, amended 2026-10-19); an app from before it says nothing.
        let r: Report = serde_json::from_str(r#"{"index":0,"position_ms":0,"playing":false,"held":"Android would not let it play"}"#).unwrap();
        e.report = r;
        assert_eq!(e.view("p", false).held.as_deref(), Some("Android would not let it play"));
        e.report = serde_json::from_str(r#"{"index":0,"position_ms":0,"playing":true,"held":null}"#).unwrap();
        assert_eq!(e.view("p", false).held, None);
    }

    /// A player online: connected (its commands go nowhere) and just heard from.
    fn online_entry() -> Entry {
        let mut e = Entry::new();
        let (tx, _) = mpsc::channel(1);
        e.connection = Some((1, tx));
        e
    }

    #[test]
    fn a_players_notice_reaches_the_page_steering_it() {
        // SCENARIOS-RD1 RD1.4: the app's notice of an empty Radio answer, passed on in its view as it says it.
        let mut e = online_entry();
        e.report = serde_json::from_str(r#"{"index":0,"position_ms":0,"playing":true,"notice":{"what":"radio","why":"none_here","track":"a"}}"#).unwrap();
        let v = serde_json::to_value(e.view("p", false)).unwrap();
        assert_eq!(v["notice"], serde_json::json!({"what": "radio", "why": "none_here", "track": "a"}), "{v}");
        // A report without one lets it go.
        e.report = serde_json::from_str(r#"{"index":0,"position_ms":0,"playing":true}"#).unwrap();
        assert!(serde_json::to_value(e.view("p", false)).unwrap().get("notice").is_none());
        // One not read as a notice is none, and the report is still taken.
        let r: Report = serde_json::from_str(r#"{"index":0,"position_ms":7,"playing":true,"notice":{"what":1}}"#).unwrap();
        assert_eq!((r.notice, r.position_ms), (None, 7));
    }

    #[test]
    fn a_driven_players_speed_and_landing_reach_the_page_driving_it() {
        // As a page reports while it holds (0.11.1, lib/playOnTarget): its speed as measured, and where the hold lands.
        let mut e = online_entry();
        e.report = serde_json::from_str(r#"{"index":0,"position_ms":30000,"duration_ms":200000,"playing":true,"speed_x":4,"landing":{"index":1,"position_ms":5000,"top_x":16}}"#).unwrap();
        let v = serde_json::to_value(e.view("p", false)).unwrap();
        assert_eq!((v["speed_x"].as_f64(), v.get("accel_x")), (Some(4.0), None));
        assert_eq!(v["landing"], serde_json::json!({"index": 1, "position_ms": 5000, "top_x": 16.0}));
        // Its hold over: null, so the page driving it lets its hold go; at its music's own speed a page says none.
        e.report = serde_json::from_str(r#"{"index":1,"position_ms":5000,"playing":true,"landing":null}"#).unwrap();
        let v = serde_json::to_value(e.view("p", false)).unwrap();
        assert_eq!(v.get("landing"), Some(&serde_json::Value::Null));
        assert!(v.get("speed_x").is_none());
        // A landing not read as one is none; the report is still taken.
        let r: Report = serde_json::from_str(r#"{"index":0,"position_ms":0,"playing":true,"landing":{"index":"x"}}"#).unwrap();
        assert_eq!(r.landing, Some(None));
        // A player from before says none of them: its view leaves them out, as before.
        e.report = serde_json::from_str(r#"{"index":0,"position_ms":0,"playing":true}"#).unwrap();
        let v = serde_json::to_value(e.view("p", false)).unwrap();
        assert!(["speed_x", "accel_x", "landing"].iter().all(|k| v.get(k).is_none()), "{v}");
        // The app's deck (0075), as it reports it: passed on (the audit, 2026-10-29: it was dropped here).
        e.report = serde_json::from_str(r#"{"index":0,"position_ms":0,"playing":true,"speed_x":1.0,"accel_x":0.0}"#).unwrap();
        let v = e.view("p", false);
        assert_eq!((v.speed_x, v.accel_x, v.landing), (Some(1.0), Some(0.0), None));
    }

    #[test]
    fn a_winding_player_is_counted_on_at_its_speed_between_its_reports() {
        let ago = |ms: u64| Instant::now().checked_sub(Duration::from_millis(ms)).unwrap();
        let mut e = online_entry();
        // A page winding back at 8× (0.11.1): a second after its report, 8 s further back.
        e.report = serde_json::from_str(r#"{"index":0,"position_ms":60000,"duration_ms":200000,"playing":true,"rewinding":true,"speed_x":-8}"#).unwrap();
        e.at = ago(1_000);
        let p = e.position_now();
        assert!((50_400..=52_000).contains(&p), "{p}");
        assert!(e.view("p", false).position_ms.abs_diff(p) < 400, "the view's place is the one counted on");
        // Silent longer than a wind reports: counted on no further than WIND_COUNTED, and never before the start.
        e.at = ago(10_000);
        assert_eq!(e.position_now(), 60_000 - 8 * 2_000);
        e.report.position_ms = 5_000;
        assert_eq!(e.position_now(), 0);
        // Forwards at 30×: never past the track's end.
        e.report = serde_json::from_str(r#"{"index":0,"position_ms":190000,"duration_ms":200000,"playing":true,"rewinding":true,"speed_x":30}"#).unwrap();
        assert_eq!(e.position_now(), 200_000);
        // A page's hold at 4× (not the tape's wind: `rewinding` false): at its speed too.
        e.report = Report { index: 0, position_ms: 30_000, duration_ms: Some(200_000), playing: true, speed_x: Some(4.0), ..Report::default() };
        e.at = ago(500);
        let p = e.position_now();
        assert!((32_000..=32_800).contains(&p), "{p}");
        // Its music's own speed (a group's drift with it) and still: counted on at 1× while it plays, as before.
        for speed in [1.0, 1.0004, 0.0] {
            e.report = Report { index: 0, position_ms: 30_000, duration_ms: Some(200_000), playing: true, speed_x: Some(speed), ..Report::default() };
            e.at = ago(10_000);
            let p = e.position_now();
            assert!((40_000..=40_800).contains(&p), "{speed}: {p}");
        }
        // A wind from a player that says no speed: where it said, as before; paused, a speed is not counted on; nor
        // once it is offline.
        e.report = Report { index: 0, position_ms: 30_000, playing: true, rewinding: true, ..Report::default() };
        assert_eq!(e.position_now(), 30_000);
        e.report = Report { index: 0, position_ms: 30_000, playing: false, speed_x: Some(4.0), ..Report::default() };
        assert_eq!(e.position_now(), 30_000);
        e.report = Report { index: 0, position_ms: 30_000, playing: true, rewinding: true, speed_x: Some(-8.0), ..Report::default() };
        e.connection = None;
        assert_eq!(e.position_now(), 30_000);
    }

    #[test]
    fn a_winds_speed_and_landing_are_news_and_a_groups_drift_is_not() {
        let mut e = online_entry();
        e.report = Report { index: 0, playing: true, speed_x: Some(1.0), accel_x: Some(0.0), ..Report::default() };
        let one = still(&e.view("p", false));
        (e.report.speed_x, e.report.accel_x) = (Some(1.0004), Some(0.3));
        assert_eq!(still(&e.view("p", false)), one, "a group's drift, and how fast a speed changes, are no news");
        e.report.speed_x = Some(4.0);
        let four = still(&e.view("p", false));
        assert_ne!(four, one);
        e.report.landing = Some(Some(Landing { index: 0, position_ms: 9_000, top_x: None }));
        assert_ne!(still(&e.view("p", false)), four);
    }

    #[test]
    fn a_track_shows_its_own_ids_only() {
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let mut e = Entry::new();
        e.queue.edit(Command::play(vec![t("tr-1"), t("tr-2")], 0, 0)).unwrap();
        e.report.index = 0;
        let ids = TrackIds { track_id: Some("tr-1".into()), album_id: Some("al-one".into()), album_artist: None };
        e.ids = (key(e.queue.tracks.first()), ids.clone());
        assert_eq!(e.view("p", false).ids, ids);
        // Another queue played: Cratarr's copy changes before the player reports, at the same place.
        e.queue.edit(Command::play(vec![t("tr-9")], 0, 0)).unwrap();
        let v = e.view("p", false);
        assert_eq!(v.track.map(|t| t.id).as_deref(), Some("tr-9"));
        assert_eq!(v.ids, TrackIds::default(), "never the last album's ids beside this track");
        assert_ne!(key(e.queue.tracks.first()), e.ids.0, "a new track to look up when the player reports");
    }

    /// X6: two playlists alike but for their capitals (one's own and another's shared) need the exact name; of two of one name, the
    /// asker's own.
    #[test]
    fn two_playlists_differing_only_in_capitals_need_the_exact_name() {
        let pl = |id: &str, name: &str, mine: bool| (id.to_string(), name.to_string(), mine);
        let list = [pl("pl-1", "Chill", true), pl("pl-2", "CHILL", false), pl("pl-3", "Road", false)];
        assert_eq!(named_in(&list, "chill"), None, "two alike: the exact name is needed");
        assert_eq!(named_in(&list, "CHILL").as_deref(), Some("pl-2"));
        assert_eq!(named_in(&list, "Chill").as_deref(), Some("pl-1"));
        assert_eq!(named_in(&list, "road").as_deref(), Some("pl-3"), "one alone: whatever its capitals");
        assert_eq!(named_in(&list, "pl-3").as_deref(), Some("pl-3"), "an id as it is");
        assert_eq!(named_in(&[pl("pl-4", "Road", false), pl("pl-5", "Road", true)], "Road").as_deref(), Some("pl-5"), "of one name, the asker's own");
    }

    /// Y12 (X6): two shared playlists of one exact name, neither the asker's own, are no such playlist, not the first in the list; one
    /// of the asker's own of that name is still meant first, and another's alone of it is meant.
    #[test]
    fn two_shared_playlists_of_one_name_are_no_such_playlist() {
        let pl = |id: &str, name: &str, mine: bool| (id.to_string(), name.to_string(), mine);
        let theirs = [pl("pl-1", "Chill", false), pl("pl-2", "Chill", false)];
        assert_eq!(named_in(&theirs, "Chill"), None, "two alike: neither is meant");
        assert_eq!(named_in(&theirs, "chill"), None);
        let with_mine = [pl("pl-1", "Chill", false), pl("pl-2", "Chill", false), pl("pl-3", "Chill", true)];
        assert_eq!(named_in(&with_mine, "Chill").as_deref(), Some("pl-3"), "the asker's own first");
        assert_eq!(named_in(&[pl("pl-1", "Chill", false), pl("pl-2", "CHILL", false)], "Chill").as_deref(), Some("pl-1"), "one alone of that very name");
    }

    #[tokio::test]
    async fn a_page_quiet_past_a_heartbeat_gives_its_name_to_the_next() {
        let p = play_on().await;
        let _page = p.connect_browser("Laptop", Some("tab-1"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert!(matches!(p.connect_browser("Laptop", Some("tab-2"), &cratarr_core::serve::who::Acting::Cratarr), Err(ToggleError::Refused(_))), "still heard from");
        // The computer slept: the page before is quiet longer than its heartbeat.
        p.entries().get_mut("Laptop").unwrap().heard = Instant::now().checked_sub(QUIET + Duration::from_secs(1)).unwrap();
        let _woken = p.connect_browser("Laptop", Some("tab-2"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(p.entries()["Laptop"].page.as_deref(), Some("tab-2"));
    }

    /// The commands a player was told since last asked.
    fn told(c: &mut Commands) -> Vec<serde_json::Value> {
        std::iter::from_fn(|| c.rx.try_recv().ok()).map(|m| serde_json::from_str(&m).unwrap()).collect()
    }

    fn said(c: &mut Commands) -> Vec<String> {
        told(c).iter().map(|m| m["command"].as_str().unwrap().to_string()).collect()
    }

    fn group_of(c: &mut Commands) -> Vec<Option<String>> {
        told(c).iter().filter(|m| m["command"] == "group").map(|m| m["leader"].as_str().map(str::to_string)).collect()
    }

    /// The commands a player got up to now, waiting a little for the first (a command sent from a task running beside the test).
    async fn told_soon(c: &mut Commands) -> Vec<serde_json::Value> {
        for _ in 0..50 {
            let got = told(c);
            if !got.is_empty() {
                return got;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        Vec::new()
    }

    /// TYPED-CONTRACT-CLIENTS B-M7 (red first): a measure asks only the players that sync play (the app); a page in a browser,
    /// which never plays in a group (decision 0033), is not asked, so the measure answers as soon as the app has, not after the wait.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_measure_asks_only_the_players_that_sync_play() {
        let cratarr = cratarr_core::serve::who::Acting::Cratarr;
        let p = play_on().await;
        let (mut tablet, mut page) = (p.connect("tablet", &cratarr).unwrap(), p.connect_browser("Laptop", Some("tab-1"), &cratarr).unwrap());
        let _ = (told(&mut tablet), told(&mut page));
        let started = std::time::Instant::now();
        let measuring = {
            let p = p.clone();
            tokio::spawn(async move { p.measure(&cratarr_core::serve::who::Acting::Cratarr).await })
        };
        let asked = told_soon(&mut tablet).await;
        let sample = asked.iter().find(|m| m["command"] == "sample").expect("the app is asked");
        let id = sample["id"].as_u64().unwrap();
        let heard = super::super::together::Sample { id, track: Some("cratarr/tr-1".into()), playing: true, position_ms: 1000.0, at_ms: 5000.0, ..Default::default() };
        p.sample("tablet", heard, &cratarr).unwrap();
        let measure = measuring.await.unwrap();
        assert!(started.elapsed() < std::time::Duration::from_millis(1200), "answered once the app had, not after the wait: {:?}", started.elapsed());
        assert!(!said(&mut page).iter().any(|c| c == "sample"), "the page is not asked");
        assert_eq!(measure.players.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["tablet"]);
        assert!(measure.silent.is_empty(), "none asked in vain: {:?}", measure.silent);
    }

    #[tokio::test]
    async fn anothers_shared_device_is_used_from_home_only() {
        use cratarr_core::{serve::who::Scope, serve::who::Who};
        let mut tablet = Entry::new();
        (tablet.owner, tablet.shared) = (Some("ann".into()), true);
        let mut phone = Entry::new();
        phone.owner = Some("ann".into());
        assert!(reach(&tablet, "bob", None, false).is_ok(), "another user at home");
        assert!(matches!(reach(&tablet, "bob", None, true), Err(ToggleError::Fenced)), "another user away");
        assert!(reach(&tablet, "ann", None, true).is_ok(), "its owner from anywhere");
        assert!(matches!(reach(&phone, "bob", None, false), Err(ToggleError::Refused(_))), "not shared: none of theirs");

        let p = play_on().await;
        let _t = p.connect("Tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let _p = p.connect("Phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.entries().get_mut("Tablet").unwrap().owner = Some("ann".into());
        p.entries().get_mut("Tablet").unwrap().shared = true;
        p.entries().get_mut("Phone").unwrap().owner = Some("bob".into());
        let listed = |user: &str, home: bool| {
            let who = Who { user: user.into(), admin: false, scope: Scope::Full, home };
            let p = p.clone();
            let user = user.to_string();
            async move { async move { p.list_for(Some(&user), &cratarr_core::serve::who::Acting::of(&who)).into_iter().map(|v| v.name).collect::<Vec<_>>() }.await }
        };
        assert_eq!(listed("bob", true).await, ["Phone", "Tablet"]);
        assert_eq!(listed("bob", false).await, ["Phone"], "away, another's shared device is left out");
        assert_eq!(listed("ann", false).await, ["Tablet"], "one's own from anywhere");
    }

    /// O2: announcing is for administrators and Home Assistant's key (an administrator's that controls), and of an http(s) clip
    /// only: any other account may not, not even on its own player, and no one sends a file's address.
    #[tokio::test]
    async fn a_user_may_not_announce() {
        use cratarr_core::{serve::who::Scope, serve::who::Who};
        let p = play_on().await;
        let mut tablet = p.connect("Tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let _phone = p.connect("Phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.entries().get_mut("Tablet").unwrap().owner = Some("me".into());
        p.entries().get_mut("Phone").unwrap().owner = Some("bob".into());
        said(&mut tablet);
        let clip = |url: &str| Command::Announce { url: url.into(), id: "ha-1".into() };
        let who = |user: &str, admin: bool, scope: Scope| Who { user: user.into(), admin, scope, home: true };
        for scope in [Scope::Full, Scope::Control] {
            let r = p.command("Phone", clip("http://ha/tts.mp3"), &cratarr_core::serve::who::Acting::of(&who("bob", false, scope))).await;
            assert!(matches!(r, Err(ToggleError::Forbidden(_))), "{scope:?}: {r:?}");
        }
        p.command("Tablet", clip("http://ha/tts.mp3"), &cratarr_core::serve::who::Acting::of(&who("me", true, Scope::Control))).await.unwrap();
        assert_eq!(said(&mut tablet), vec!["announce"], "Home Assistant's key");
        let r = p.command("Tablet", clip("file:///sdcard/Music/a.mp3"), &cratarr_core::serve::who::Acting::of(&who("me", true, Scope::Full))).await;
        assert!(matches!(r, Err(ToggleError::Refused(_))), "{r:?}");
        let r = p.command("Tablet", clip("http://ha/tts.mp3"), &cratarr_core::serve::who::Acting::of(&who("me", true, Scope::Read))).await;
        assert!(r.is_err(), "a key that only reads");
    }

    #[tokio::test]
    async fn a_player_is_its_accounts_and_one_from_before_the_first_administrators() {
        // A name is one account's player (decision 0051).
        let mut entries = HashMap::new();
        claim(&mut entries, "Phone", Some("ann"), None).unwrap();
        assert_eq!(entries["Phone"].owner.as_deref(), Some("ann"));
        assert!(claim(&mut entries, "Phone", Some("bob"), None).is_err(), "a name is one player's");
        claim(&mut entries, "Phone", None, None).unwrap();
        assert_eq!(entries["Phone"].owner.as_deref(), Some("ann"), "Cratarr's own work makes no one its owner");
        let old = Entry::new();
        assert!(belongs_to(&old, "me", Some("me")) && !belongs_to(&old, "bob", Some("me")), "from before accounts: the first administrator's");

        let p = play_on().await;
        let _phone = p.connect("Phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let tablet = p.connect("Tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.entries().get_mut("Phone").unwrap().owner = Some("ann".into());
        p.entries().get_mut("Tablet").unwrap().owner = Some("bob".into());
        let names = |user: Option<&str>| p.list_for(user, &cratarr_core::serve::who::Acting::Cratarr).into_iter().map(|v| v.name).collect::<Vec<_>>();
        assert_eq!(names(Some("ann")), ["Phone"]);
        assert_eq!(names(Some("bob")), ["Tablet"]);
        assert_eq!(names(None), ["Phone", "Tablet"]);
        // One's own devices, removed: not while connected, nor another's.
        assert!(p.forget("Tablet", "bob").is_err(), "connected");
        drop(tablet);
        assert!(!p.forget("Tablet", "ann").unwrap(), "not hers");
        assert!(p.forget("Tablet", "bob").unwrap());
        assert_eq!(names(None), ["Phone"]);

        // Shared with everyone (0.9.8): bob sees ann's Phone, marked hers; he still cannot remove it.
        p.entries().get_mut("Phone").unwrap().shared = true;
        let seen = p.list_for(Some("bob"), &cratarr_core::serve::who::Acting::Cratarr);
        assert_eq!(seen.iter().map(|v| (v.name.as_str(), v.mine, v.shared, v.owner.as_deref())).collect::<Vec<_>>(), [("Phone", false, true, Some("ann"))]);
        assert!(p.list_for(Some("ann"), &cratarr_core::serve::who::Acting::Cratarr)[0].mine);
        assert!(!p.forget("Phone", "bob").unwrap(), "removing stays hers");
    }

    #[tokio::test]
    async fn a_group_is_heard_through_one_s_own_player_in_it_and_no_other_way() {
        let p = play_on().await;
        p.serve_sync_play(1704, 1000, None);
        let (_tablet, _page, _his) = (p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap(), p.connect_browser("page", Some("tab-1"), &cratarr_core::serve::who::Acting::Cratarr).unwrap(), p.connect("his", &cratarr_core::serve::who::Acting::Cratarr).unwrap());
        p.own("tablet", "ann");
        p.own("page", "ann");
        p.own("his", "bob");
        p.command("page", Command::Join { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let hears = |user: &str, leader: &str, player: &str| p.heard_by(Some(user), false, leader, player);
        assert!(hears("ann", "tablet", "page"));
        assert!(hears("ann", "tablet", "tablet"), "the leader is in its own group");
        assert!(!hears("bob", "tablet", "page"), "another account's player in the group");
        assert!(!hears("bob", "tablet", "his"), "his own player, not in the group");
        assert!(!hears("ann", "tablet", "made up"), "no such player");
        assert!(!hears("ann", "made up", "page"), "no such group");
        assert!(!hears("ann", "page", "page"), "a follower leads nothing");
        // A Kodi's signed link is no one's: it goes by the group alone.
        assert!(p.heard_by(None, false, "tablet", "page"));
        assert!(!p.heard_by(None, false, "tablet", "his"));
        // Shared with everyone, a player is theirs to use at home, and so is what it hears.
        p.entries().get_mut("page").unwrap().shared = true;
        assert!(hears("bob", "tablet", "page"));
        assert!(!p.heard_by(Some("bob"), true, "tablet", "page"), "away from home");
    }

    #[tokio::test]
    async fn a_browser_is_a_player_while_open_and_follows_a_group_but_never_leads_one() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        p.serve_sync_play(1704, 1000, None);
        let mut page = p.connect_browser("Chrome on Android", Some("tab-1"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let _tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(p.get("Chrome on Android", &cratarr_core::serve::who::Acting::Cratarr).unwrap().kind, "browser");
        // Commands reach it as they reach the app.
        p.command("Chrome on Android", Command::play(vec![t("tr-1"), t("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(said(&mut page).contains(&"play".to_string()));
        p.report("Chrome on Android", Report { index: 1, playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        // A page follows a group as a Kodi does (its sound as one stream), and none follows it.
        said(&mut page);
        p.command("Chrome on Android", Command::Join { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(group_of(&mut page), vec![Some("tablet".to_string())]);
        p.command("Chrome on Android", Command::Leave, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(group_of(&mut page), vec![None]);
        assert!(matches!(p.command("tablet", Command::Join { to: "Chrome on Android".into() }, &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(_))));
        // The page reloaded: it comes back without a queue and gets Cratarr's back.
        drop(page);
        let mut again = p.connect_browser("Chrome on Android", Some("tab-1"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        // Another tab may not take that name while this one holds it, nor a name the app holds.
        assert!(matches!(p.connect_browser("Chrome on Android", Some("tab-2"), &cratarr_core::serve::who::Acting::Cratarr), Err(ToggleError::Refused(_))));
        assert!(matches!(p.connect_browser("tablet", Some("tab-2"), &cratarr_core::serve::who::Acting::Cratarr), Err(ToggleError::Refused(_))));
        said(&mut again);
        p.report("Chrome on Android", Report { index: -1, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let back = told(&mut again);
        let play = back.iter().find(|m| m["command"] == "play").expect("its queue given back");
        assert_eq!((play["tracks"].as_array().unwrap().len(), play["index"].as_u64()), (2, Some(1)));
    }

    #[tokio::test]
    async fn a_player_gone_long_gets_its_queue_back_paused_and_one_just_gone_plays_on() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let page = p.connect_browser("tablet", Some("tab-1"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("tablet", Command::play(vec![t("tr-1"), t("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.report("tablet", Report { index: 0, playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        // Killed while it played (no pause reported), and back at once: it plays on (an update, a crash and restart).
        drop(page);
        let mut again = p.connect_browser("tablet", Some("tab-1"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut again);
        p.report("tablet", Report { index: -1, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let play = told(&mut again).into_iter().find(|m| m["command"] == "play").expect("its queue given back");
        assert_eq!(play["paused"].as_bool(), None, "just gone: playing on");
        p.report("tablet", Report { index: 0, playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        // Killed while it played, and back only an hour later (the salon at night, 2026-11-04): paused, where it was.
        drop(again);
        p.entries().get_mut("tablet").unwrap().reported = SystemTime::now() - Duration::from_secs(3_600);
        let mut later = p.connect_browser("tablet", Some("tab-1"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut later);
        p.report("tablet", Report { index: -1, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let play = told(&mut later).into_iter().find(|m| m["command"] == "play").expect("its queue given back");
        assert_eq!(play["paused"].as_bool(), Some(true), "gone long: paused");
    }

    #[tokio::test]
    async fn a_pause_while_away_gives_the_queue_back_paused() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let page = p.connect_browser("Laptop", Some("tab-1"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("Laptop", Command::play(vec![t("tr-1"), t("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.report("Laptop", Report { index: 0, playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        // The computer went away playing; Home Assistant paused it meanwhile.
        drop(page);
        assert!(matches!(p.command("Laptop", Command::Pause, &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(_))));
        let mut again = p.connect_browser("Laptop", Some("tab-1"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut again);
        p.report("Laptop", Report { index: -1, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let back = told(&mut again);
        let play = back.iter().find(|m| m["command"] == "play").expect("its queue given back");
        assert_eq!(play["paused"].as_bool(), Some(true), "paused, as it was told while away");
    }

    #[tokio::test]
    async fn a_seek_by_moves_on_or_back_from_where_it_is() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("tablet", Command::play(vec![t("tr-1")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        said(&mut tablet);
        p.report("tablet", Report { index: 0, position_ms: 60_000, duration_ms: Some(200_000), playing: false, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let sought = |c: &mut Commands| told(c).iter().filter(|m| m["command"] == "seek").filter_map(|m| m["position_ms"].as_u64()).last();
        let by = |ms: i64| Command::Seek { position_ms: None, percent: None, by_ms: Some(ms), wind: false };
        p.command("tablet", by(10_000), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(sought(&mut tablet), Some(70_000), "on from where it is");
        p.command("tablet", by(-90_000), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(sought(&mut tablet), Some(0), "never before the start");
        p.command("tablet", by(500_000), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(sought(&mut tablet), Some(199_000), "short of the end by a second");
        // As the page sends it; the player is told a position only.
        let c: Command = serde_json::from_str(r#"{"command":"seek","by_ms":-30000}"#).unwrap();
        assert_eq!(c, by(-30_000));
    }

    /// Play from: a queue's tracks name the copy they are heard from, and that lasts as long as the queue. A player is told it,
    /// reports it with the rest and is given it back: a field `QueueTrack` lacks is lost at any of the three.
    #[tokio::test]
    async fn a_queue_keeps_the_copy_its_tracks_are_heard_from_through_a_report_and_back() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut tablet);
        p.command("tablet", Command::play(vec![QueueTrack { from: Some("/media/incoming".into()), ..t("tr-1") }, t("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let first = told(&mut tablet);
        let play = first.iter().find(|m| m["command"] == "play").expect("told to play");
        assert_eq!(play["tracks"][0]["from"], "/media/incoming");
        assert_eq!(play["tracks"][1].get("from"), None, "a track that names none");

        // As a player reports its queue, by what it was told.
        let queue: Vec<QueueTrack> = serde_json::from_value(play["tracks"].clone()).unwrap();
        let version = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("tablet", Report { index: 0, version: Some(version), queue: Some(queue), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();

        // Its app is updated: back without a queue, it is given Cratarr's.
        drop(tablet);
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut tablet);
        p.report("tablet", Report { index: -1, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let back = told(&mut tablet);
        let play = back.iter().find(|m| m["command"] == "play").expect("its queue given back");
        assert_eq!(play["tracks"][0]["from"], "/media/incoming", "whole");
        assert_eq!(play["tracks"][1].get("from"), None);
    }

    #[tokio::test]
    async fn a_player_given_its_queue_back_is_not_emptied_by_what_it_said_before_it_had_it() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("tablet", Command::play(vec![t("tr-1"), t("tr-2"), t("tr-3")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let version = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("tablet", Report { index: 1, version: Some(version), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();

        // Its app is updated: back without a queue, it is given Cratarr's, and reports once more before that reaches it.
        drop(tablet);
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut tablet);
        p.report("tablet", Report { index: -1, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let back = told(&mut tablet);
        let play = back.iter().find(|m| m["command"] == "play").expect("its queue given back");
        p.report("tablet", Report { index: -1, queue: Some(Vec::new()), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let v = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!((v.queue_length, v.index), (3, 1), "not emptied, and still where it was");
        // Nor with the version its group came with as it connected (the tablet at 00:36, 2026-10-18): the queue given
        // back has a version of its own.
        assert!(play["version"].as_u64() > Some(version));
        p.report("tablet", Report { index: -1, queue: Some(Vec::new()), version: Some(version), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let v = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!((v.queue_length, v.index), (3, 1), "not emptied by a report with the group's version");

        // Once it has it, its reports count again: the queue as it holds it, emptied too.
        p.report("tablet", Report { index: -1, queue: Some(Vec::new()), version: play["version"].as_u64(), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_length, 0);
    }

    #[tokio::test]
    async fn a_stopped_queue_is_kept_and_a_switch_takes_it_up_where_it_was() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), album: Some("Transit".into()), ..QueueTrack::default() };
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("tablet", Command::play(vec![t("tr-1"), t("tr-2"), t("tr-3")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let first = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap();
        assert_eq!((first.len(), first[0].name.as_str(), first[0].playing, first[0].from.as_deref()), (1, "Transit", true, Some("tracks")));
        let version = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        let reported = std::time::Instant::now();
        p.report("tablet", Report { index: 1, version: Some(version), position_ms: 40_000, playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();

        // Stopped, then something new, by name: the one before is kept whole, where it stood. (A Play while it plays goes into
        // it: decision 0033, amended.)
        p.command("tablet", Command::Stop { moved_to: None, kept: false }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let mut chill = Command::play(vec![t("tr-7")], 0, 0);
        if let Command::Play { from, .. } = &mut chill {
            from.name = Some("Chill".into());
        }
        p.command("tablet", chill, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let list = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap();
        assert_eq!(list.iter().map(|q| (q.name.as_str(), q.playing, q.tracks)).collect::<Vec<_>>(), vec![("Chill", true, 1), ("Transit", false, 3)]);
        let told_play = told(&mut tablet).into_iter().rfind(|m| m["command"] == "play").unwrap();
        assert_eq!(told_play["queue_name"], "Chill", "the player is told the queue's name and id");
        assert_eq!(told_play["queue_id"].as_str(), Some(list[0].id.as_str()));

        // Taken up again: from its track and position, playing as it played; Chill kept in its place.
        let transit = list[1].id.clone();
        p.command("tablet", Command::Queue { id: transit.clone(), played_on: None }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let play = told(&mut tablet).into_iter().find(|m| m["command"] == "play").unwrap();
        // A playing queue's position moves with time until it is left (`position_now`): from where it was told, no further than the
        // time since (real time, which the runtime's pause does not hold; G2.4 gives Play On its runtime's clock).
        assert_eq!((play["index"].as_u64(), play["paused"].as_bool()), (Some(1), None));
        let position = play["position_ms"].as_u64().unwrap();
        assert!((40_000..=40_000 + reported.elapsed().as_millis() as u64).contains(&position), "{position}");
        assert_eq!(play["tracks"].as_array().map(Vec::len), Some(3), "whole, nothing of Chill's brought along");
        let list = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap();
        assert_eq!(list.iter().map(|q| (q.name.as_str(), q.playing)).collect::<Vec<_>>(), vec![("Transit", true), ("Chill", false)]);
        assert_eq!(list[0].id, transit);

        // Renamed (the playing one too) and deleted (not the playing one).
        p.command("tablet", Command::QueueRename { id: list[1].id.clone(), name: "  Evening  ".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(matches!(p.command("tablet", Command::QueueDelete { id: transit }, &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(_))));
        let evening = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap()[1].clone();
        assert_eq!(evening.name, "Evening");
        p.command("tablet", Command::QueueDelete { id: evening.id }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap().len(), 1);
        // A stop keeps it too.
        p.command("tablet", Command::Stop { moved_to: None, kept: false }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let list = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap();
        assert_eq!(list.iter().map(|q| (q.name.as_str(), q.playing)).collect::<Vec<_>>(), vec![("Transit", false)]);
    }

    /// A tablet playing album A (a1 to a4) from a1, with p added by Play next and q by Add to queue; its connection cleared
    /// of what it was told, and the queues it lists.
    async fn album_with_added(p: &Arc<PlayOn>) -> (Commands, Vec<QueueItem>) {
        let t = |id: &str, album: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), album: Some(album.into()), ..QueueTrack::default() };
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let a: Vec<QueueTrack> = ["a1", "a2", "a3", "a4"].into_iter().map(|id| t(id, "A")).collect();
        p.command("tablet", Command::play(a, 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        playing_at(p, 0);
        let add = |id: &str, how: &str| Command::Add { from: PlayFrom::default(), tracks: vec![t(id, "X")], at: None, after: None, how: Some(how.into()), now: false };
        p.command("tablet", add("p", "next"), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("tablet", add("q", "last"), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let before = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap();
        said(&mut tablet);
        (tablet, before)
    }

    /// Album B's three tracks, played: as a Play button asks.
    fn album_b(clear: bool) -> Command {
        let b = ["b1", "b2", "b3"].into_iter().map(|id| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), album: Some("B".into()), ..QueueTrack::default() });
        let mut play = Command::play(b.collect(), 0, 0);
        if let Command::Play { from, .. } = &mut play {
            from.clear = clear;
        }
        play
    }

    #[tokio::test]
    async fn an_album_played_replaces_the_queue_and_keeps_what_was_added_by_hand() {
        // A Play replaces the queue (decision 0033, amended 2026-12-14; SCENARIOS-PB PB.1): B is the queue, b1 starting, a
        // new queue named after B; A is left behind as it stood. Asked where no sheet can show, the tracks added by hand
        // still to come are kept, each in its place (PB.8's Keep, PB.10): p right after b1, q after B.
        let p = play_on().await;
        let (mut tablet, before) = album_with_added(&p).await;
        p.command("tablet", album_b(false), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let play = told(&mut tablet).into_iter().rfind(|m| m["command"] == "play").expect("the player told the queue");
        let ids: Vec<&str> = play["tracks"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["b1", "p", "b2", "b3", "q"]);
        assert_eq!(play["index"].as_u64(), Some(0), "B starts");
        let lanes: Vec<Option<&str>> = play["tracks"].as_array().unwrap().iter().map(|t| t["lane"].as_str()).collect();
        assert_eq!(lanes, [None, Some("next"), None, None, Some("last")], "p and q still added by hand, each in its lane");
        let after = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap();
        assert_eq!(after.len(), before.len() + 1, "A left behind");
        assert_ne!(after[0].id, before[0].id, "a new queue");
        assert_eq!(after[0].name, "B");
        assert_eq!(after[1].id, before[0].id, "A, as it stood");
    }

    #[tokio::test]
    async fn an_album_played_with_clear_leaves_what_was_added_by_hand_out() {
        // The sheet's Clear (SCENARIOS-PB PB.8): B's tracks alone.
        let p = play_on().await;
        let (mut tablet, _) = album_with_added(&p).await;
        p.command("tablet", album_b(true), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let play = told(&mut tablet).into_iter().rfind(|m| m["command"] == "play").expect("the player told the queue");
        let ids: Vec<&str> = play["tracks"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["b1", "b2", "b3"]);
    }

    /// A tablet playing `ids` from the first (its report in), and its connection, cleared of what it was told.
    async fn playing_on_the_tablet(p: &Arc<PlayOn>, ids: &[&str]) -> Commands {
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("tablet", Command::play(ids.iter().map(|id| t(id)).collect(), 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        playing_at(p, 0);
        said(&mut tablet);
        tablet
    }

    /// The tablet's report: it plays the track at `index`.
    fn playing_at(p: &Arc<PlayOn>, index: i64) {
        let version = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("tablet", Report { index, version: Some(version), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
    }

    fn queued(p: &Arc<PlayOn>) -> Vec<String> {
        p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue.unwrap_or_default().into_iter().map(|t| t.id).collect()
    }

    fn entries(p: &Arc<PlayOn>) -> Vec<String> {
        p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue.unwrap_or_default().into_iter().map(|t| t.entry).collect()
    }

    #[tokio::test]
    async fn a_play_from_a_later_track_leaves_the_tracks_before_it_out() {
        // The history holds only what played (decision 0033, amended; SCENARIOS-HP HP1): an album played from its fourth
        // track goes in from there on, nothing queued or something playing alike.
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let album = || ["t1", "t2", "t3", "t4", "t5", "t6"].into_iter().map(t).collect::<Vec<_>>();
        let p = play_on().await;
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("tablet", Command::play(album(), 3, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let play = told(&mut tablet).into_iter().rfind(|m| m["command"] == "play").unwrap();
        assert_eq!(play["index"].as_u64(), Some(0), "nothing queued: it plays first");
        assert_eq!(queued(&p), ["t4", "t5", "t6"]);
        // Over a queue that plays: it replaces it (SCENARIOS-PB PB.7), from t4 on.
        let p = play_on().await;
        let mut tablet = playing_on_the_tablet(&p, &["p", "q"]).await;
        p.command("tablet", Command::play(album(), 3, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let play = told(&mut tablet).into_iter().rfind(|m| m["command"] == "play").unwrap();
        assert_eq!(play["index"].as_u64(), Some(0));
        assert_eq!(queued(&p), ["t4", "t5", "t6"]);
    }

    #[tokio::test]
    async fn a_tap_on_a_later_track_plays_it_now_and_keeps_the_ones_passed() {
        // SCENARIOS-HP HP2: w4 tapped while w1 plays is moved right after it and played; w2 and w3 stay to come, in order.
        // The player is told the move and the jump, each by entry, as it applies them now.
        let p = play_on().await;
        let mut tablet = playing_on_the_tablet(&p, &["w1", "w2", "w3", "w4", "w5"]).await;
        let w4 = entries(&p)[3].clone();
        p.command("tablet", Command::Jump { index: None, entry: Some(w4.clone()) }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(queued(&p), ["w1", "w4", "w2", "w3", "w5"]);
        let heard = told(&mut tablet);
        let names: Vec<&str> = heard.iter().filter_map(|m| m["command"].as_str()).collect();
        assert_eq!(names, ["move", "jump"]);
        assert_eq!((heard[0]["entry"].as_str(), heard[1]["entry"].as_str(), heard[1]["index"].as_u64()), (Some(w4.as_str()), Some(w4.as_str()), Some(1)));
        // The next one: where it is, nothing moved.
        playing_at(&p, 1);
        let w2 = entries(&p)[2].clone();
        p.command("tablet", Command::Jump { index: None, entry: Some(w2) }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(queued(&p), ["w1", "w4", "w2", "w3", "w5"]);
        let names: Vec<String> = told(&mut tablet).iter().filter_map(|m| m["command"].as_str().map(str::to_string)).collect();
        assert_eq!(names, ["jump"]);
    }

    #[tokio::test]
    async fn a_tap_on_a_played_track_plays_it_again_as_a_new_entry_and_the_past_stays() {
        // SCENARIOS-PB PB.14 (the owner, 2026-12-18: the past only grows): w1 tapped in the queue while w3 plays goes in again
        // right after w3, a new entry, and plays now; w1 and w2 stay as they played. Back is Previous, not a jump.
        let p = play_on().await;
        let mut tablet = playing_on_the_tablet(&p, &["w1", "w2", "w3", "w4"]).await;
        playing_at(&p, 2);
        let (w1, w3) = (entries(&p)[0].clone(), entries(&p)[2].clone());
        p.command("tablet", Command::Jump { index: None, entry: Some(w1.clone()) }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(queued(&p), ["w1", "w2", "w3", "w1", "w4"]);
        let now = entries(&p);
        assert_eq!(now[0], w1, "the played one stays where it played");
        assert_ne!(now[3], w1, "a new entry");
        let heard = told(&mut tablet);
        let add = heard.iter().find(|m| m["command"] == "add").expect("told as an add");
        assert_eq!((add["after"].as_str(), add["now"].as_bool()), (Some(w3.as_str()), Some(true)));
        assert!(heard.iter().all(|m| m["command"] != "jump"), "no jump into the past");
        // A queue that ended keeps its past: the tapped one goes in after its last.
        playing_at(&p, 5);
        let w4 = entries(&p)[4].clone();
        p.command("tablet", Command::Jump { index: Some(1), entry: None }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(queued(&p), ["w1", "w2", "w3", "w1", "w4", "w2"]);
        let add = told(&mut tablet).into_iter().find(|m| m["command"] == "add").expect("told as an add");
        assert_eq!(add["after"].as_str(), Some(w4.as_str()));
    }

    #[tokio::test]
    async fn a_move_into_the_history_goes_next_and_a_played_track_does_not_move() {
        // SCENARIOS-HP HP4: what is to come moved into the history (Home Assistant's or the queue sheet's "to the top")
        // goes to the first place to come; a played track is refused, as the page's own move does.
        let p = play_on().await;
        let _tablet = playing_on_the_tablet(&p, &["w1", "w2", "w3", "w4"]).await;
        playing_at(&p, 1);
        let e = entries(&p);
        let moved = |entry: &str, after: &str| Command::Move { from: None, to: None, entry: Some(entry.into()), after: Some(after.into()) };
        p.command("tablet", moved(&e[3], &e[0]), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(queued(&p), ["w1", "w2", "w4", "w3"], "after a played one: next");
        p.command("tablet", moved(&e[2], ""), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(queued(&p), ["w1", "w2", "w3", "w4"], "to the front: next");
        let refused = p.command("tablet", moved(&e[0], &e[3]), &cratarr_core::serve::who::Acting::Cratarr).await;
        assert!(matches!(refused, Err(ToggleError::Refused(_))), "a played one");
        assert_eq!(queued(&p), ["w1", "w2", "w3", "w4"]);
    }

    #[tokio::test]
    async fn an_add_before_the_playing_track_goes_right_after_it() {
        // SCENARIOS-HP HP5: an add placed in the history (a page that read the queue before these played) goes at the first
        // place to come.
        let p = play_on().await;
        let _tablet = playing_on_the_tablet(&p, &["w1", "w2", "w3"]).await;
        playing_at(&p, 2);
        let w1 = entries(&p)[0].clone();
        let x = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), ..QueueTrack::default() };
        let add = |id: &str, at: Option<usize>, after: Option<String>| Command::Add { from: PlayFrom::default(), tracks: vec![x(id)], at, after, how: None, now: false };
        p.command("tablet", add("x", None, Some(w1)), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("tablet", add("y", Some(0), None), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(queued(&p), ["w1", "w2", "w3", "y", "x"]);
    }

    #[tokio::test]
    async fn twenty_queues_a_player_the_oldest_not_renamed_going_first() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        // A Play while one plays goes into it (decision 0033, amended): each is left by a stop.
        let stop = || Command::Stop { moved_to: None, kept: false };
        p.command("tablet", Command::play(vec![t("first")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("tablet", stop(), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("tablet", Command::play(vec![t("second")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let first = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap()[1].id.clone();
        p.command("tablet", Command::QueueRename { id: first, name: "Keep".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        for i in 0..30 {
            p.command("tablet", stop(), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
            p.command("tablet", Command::play(vec![t(&format!("tr-{i}"))], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
            said(&mut tablet);
        }
        let list = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap();
        assert_eq!(list.len(), QUEUES);
        assert_eq!(list[0].name, "tr-29");
        assert!(list.iter().any(|q| q.name == "Keep"), "a renamed one stays");
        assert!(!list.iter().any(|q| q.name == "second"), "the oldest not renamed went");
    }

    #[tokio::test]
    async fn a_queue_the_player_starts_itself_or_empties_keeps_the_one_before() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), artist: Some("Skalpel".into()), ..QueueTrack::default() };
        let _tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("tablet", Command::play(vec![t("tr-1"), t("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let version = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("tablet", Report { index: 0, version: Some(version), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();

        // Its own, named: the page in the app played an album there.
        let own = vec![QueueTrack { entry: "e-9".into(), ..t("tr-9") }];
        let named = Report { index: 0, version: Some(version), queue: Some(own), queue_id: Some("q-own".into()), queue_name: Some("Sleep".into()), ..Report::default() };
        p.report("tablet", named, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let list = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap();
        assert_eq!(list.iter().map(|q| (q.id.as_str(), q.name.as_str(), q.playing)).collect::<Vec<_>>()[0], ("q-own", "Sleep", true));
        assert_eq!((list[1].name.as_str(), list[1].tracks), ("Skalpel", 2), "the one before, named after its artist");
        // Emptied there (an app from before names none): kept too, and nothing plays.
        p.report("tablet", Report { index: -1, version: Some(version), queue: Some(Vec::new()), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let list = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap();
        assert_eq!(list.iter().map(|q| (q.name.as_str(), q.playing)).collect::<Vec<_>>(), vec![("Sleep", false), ("Skalpel", false)]);
    }

    #[tokio::test]
    async fn a_handover_moves_the_queue_as_itself_and_the_player_it_left_keeps_it() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let (_phone, mut tablet) = (p.connect("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap(), p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap());
        let mut car = Command::play(vec![t("tr-1"), t("tr-2")], 0, 0);
        if let Command::Play { from, .. } = &mut car {
            from.name = Some("Car".into());
        }
        p.command("phone", car, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let id = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap()[0].id.clone();
        p.command("phone", Command::Handover { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let play = told(&mut tablet).into_iter().find(|m| m["command"] == "play").unwrap();
        assert_eq!((play["queue_id"].as_str(), play["queue_name"].as_str()), (Some(id.as_str()), Some("Car")));
        let phone = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap();
        assert_eq!(phone.iter().map(|q| (q.id.as_str(), q.playing)).collect::<Vec<_>>(), vec![(id.as_str(), false)]);
        // A browser's are kept here too (0.12), so a device driving it can switch back.
        let _page = p.connect_browser("Chrome on Android", Some("tab-1"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("Chrome on Android", Command::play(vec![t("tr-1")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        // Left by a stop: a Play while one plays goes into it (decision 0033, amended).
        p.command("Chrome on Android", Command::Stop { moved_to: None, kept: false }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("Chrome on Android", Command::play(vec![t("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let page = p.get("Chrome on Android", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap();
        assert_eq!(page.iter().map(|q| q.playing).collect::<Vec<_>>(), vec![true, false], "the playing one and the one left");
    }

    #[test]
    fn tracks_given_are_picked_as_any_play() {
        let t = |i: usize| QueueTrack { source: "cratarr".into(), id: format!("tr-{i}"), ..QueueTrack::default() };
        let given: Vec<QueueTrack> = (0..600).map(t).collect();
        // In order from the 551st: it and the 49 after it, it first to play, none before it (the history holds only what
        // played: decision 0033, amended); each keeps its place in what was given.
        let (tracks, index) = picked_from(given.clone(), How::Play, Some(super::super::play::Start::Place(550)), QUEUE_MOST);
        assert_eq!((tracks.len(), index, tracks[index].id.as_str()), (50, 0, "tr-550"));
        assert_eq!(tracks.iter().map(|t| t.n).collect::<Vec<_>>(), (550..600u32).map(Some).collect::<Vec<_>>());
        // A shuffle draws from all of them; a limit asked caps it.
        let (tracks, index) = picked_from(given.clone(), How::Shuffle, None, 50);
        assert_eq!((tracks.len(), index), (50, 0));
        assert!(tracks.iter().any(|t| t.n > Some(500)), "drawn from all 600 (one chance in 10^10 of none past 500)");
        // A small play from its third track: that track alone.
        let (tracks, index) = picked_from(given[..3].to_vec(), How::Play, Some(super::super::play::Start::Place(2)), QUEUE_MOST);
        assert_eq!((tracks.len(), index), (1, 0));
    }

    #[tokio::test]
    async fn a_shuffle_and_a_clear_are_once_and_answer_with_their_undo() {
        let p = play_on().await;
        let t = |i: usize| QueueTrack { source: "cratarr".into(), id: format!("tr-{i}"), name: format!("t{i}"), ..QueueTrack::default() };
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        // 600 given, Home Assistant's play with shuffle: 500 drawn, shuffled once, told with no shuffle state.
        let play = Command::Play {
            from: PlayFrom::default(),
            tracks: Some((0..600).map(t).collect()),
            index: 0,
            position_ms: 0,
            shuffle: true,
            paused: false,
            queue_id: None,
            queue_name: None,
        };
        p.command("tablet", play, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let sent = told(&mut tablet).pop().unwrap();
        assert_eq!((sent["command"].as_str(), sent["tracks"].as_array().map(Vec::len), sent.get("shuffle")), (Some("play"), Some(500), None));
        let v = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.report("tablet", Report { index: 0, version: Some(v.queue_version), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let order = |p: &PlayOn| p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue.unwrap().iter().map(|t| t.entry.clone()).collect::<Vec<_>>();
        let before = order(&p);

        // Home Assistant's shuffle switch on: shuffled once; the view says off; the player is told the order, not a state.
        let undo = p.answer("tablet", serde_json::from_str(r#"{"command":"shuffle","on":true}"#).unwrap(), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let Some(Command::Restore { tracks }) = undo.clone() else { panic!("{undo:?}") };
        assert_eq!(tracks.iter().map(|t| t.entry.clone()).collect::<Vec<_>>(), before[1..], "the order before, by entry");
        assert_ne!(order(&p), before);
        assert_eq!(order(&p)[0], before[0], "the playing track stays");
        assert!(!p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().shuffled, "no shuffle state");
        let sent = told(&mut tablet).pop().unwrap();
        assert_eq!((sent["command"].as_str(), sent["shuffled"].as_bool()), (Some("upcoming"), Some(false)));
        // Its Undo, sent back as it came: the order before.
        assert_eq!(p.answer("tablet", undo.unwrap(), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap(), None);
        assert_eq!(order(&p), before);

        // Clear: the playing track plays on; Undo puts the rest back.
        let undo = p.answer("tablet", Command::Clear, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().unwrap();
        assert_eq!(order(&p), before[..1]);
        p.answer("tablet", undo, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(order(&p), before);
        // Nothing to clear: nothing to undo. (A queue of one, after a stop: a Play while one plays goes into it.)
        p.command("tablet", Command::Stop { moved_to: None, kept: false }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("tablet", Command::play(vec![t(1)], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(p.answer("tablet", Command::Clear, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap(), None);
    }

    #[tokio::test]
    async fn bandcamp_previews_are_played_and_added_as_any_track_with_their_own_names() {
        let p = play_on().await;
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        // A Bandcamp album as its page was read a moment ago: nothing is asked of Bandcamp here.
        let page = "https://playon.bandcamp.com/album/fake";
        let track = |n: u32, title: &str| cratarr_outside::bandcamp::Track {
            n,
            title: title.into(),
            artist: None,
            duration_secs: Some(60.0),
            stream: Some(format!("http://127.0.0.1:9/{n}")),
            page: None,
        };
        cratarr_outside::bandcamp::Bandcamp::get().keep(cratarr_outside::bandcamp::Album {
            url: page.into(),
            title: "Fake".into(),
            artist: "Faker".into(),
            cover: None,
            tracks: vec![track(1, "One"), track(2, "Two"), track(3, "Three")],
            released: None,
            label: None,
            account: None,
            about: None,
            credits: None,
            tags: Vec::new(),
        });
        let id = |n: u32| cratarr_outside::bandcamp::track_id(page, n);
        let one = QueueTrack { source: "bandcamp".into(), id: id(1), name: "One".into(), artist: Some("Faker".into()), album: Some("Fake".into()), ..QueueTrack::default() };
        let own = QueueTrack { source: "cratarr".into(), id: "tr-1".into(), name: "Own".into(), ..QueueTrack::default() };
        p.command("tablet", Command::play(vec![one, own], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        // Play next with a preview as a page sends it; Add to queue with one by its id alone (Home Assistant's): named
        // from its album's page.
        let next: Command = serde_json::from_value(serde_json::json!({ "command": "add", "how": "next", "tracks": [{ "source": "bandcamp", "id": id(2), "name": "Two" }] })).unwrap();
        p.command("tablet", next, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let last: Command = serde_json::from_value(serde_json::json!({ "command": "add", "how": "last", "tracks": [{ "source": "bandcamp", "id": id(3) }] })).unwrap();
        p.command("tablet", last, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        // A whole Bandcamp album by its id, as an album of the library's is added.
        let album: Command = serde_json::from_value(serde_json::json!({ "command": "add", "how": "last", "album": id(0) })).unwrap();
        p.command("tablet", album, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();

        let queue = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue.unwrap();
        assert_eq!(queue.len(), 7);
        let mut names: Vec<&str> = queue.iter().filter(|t| t.source == "bandcamp").map(|t| t.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["One", "One", "Three", "Three", "Two", "Two"]);
        let three = queue.iter().find(|t| t.id == id(3)).unwrap();
        assert_eq!((three.artist.as_deref(), three.album.as_deref(), three.album_id.clone()), (Some("Faker"), Some("Fake"), Some(id(0))));
        // The player is told them as they are, and streams them from Cratarr (`/api/stream/bandcamp/…`).
        let sent = told(&mut tablet).iter().map(|m| m.to_string()).collect::<Vec<_>>().join(" ");
        assert!(sent.contains(&id(2)) && sent.contains(&id(3)), "{sent}");
    }

    #[tokio::test]
    async fn home_assistant_adds_by_name_starts_a_radio_and_has_the_queues_pushed() {
        // Add by name, as play takes them; told to the player as tracks only.
        let c: Command = serde_json::from_str(r#"{"command":"add","playlist":"Chill","how":"next"}"#).unwrap();
        assert!(matches!(&c, Command::Add { from: PlayFrom { playlist: Some(p), .. }, tracks, .. } if p == "Chill" && tracks.is_empty()));
        let c: Command = serde_json::from_str(r#"{"command":"play","radio":true,"album":"al-x"}"#).unwrap();
        assert!(matches!(&c, Command::Play { from: PlayFrom { radio: true, album: Some(a), .. }, .. } if a == "al-x"));

        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let _tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let nothing: Command = serde_json::from_str(r#"{"command":"add","how":"last"}"#).unwrap();
        assert!(matches!(p.command("tablet", nothing, &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(_))), "nothing named, nothing given");
        // A radio from what plays: nothing plays.
        let radio: Command = serde_json::from_str(r#"{"command":"play","radio":true}"#).unwrap();
        assert!(matches!(p.command("tablet", radio, &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(m)) if m.starts_with("Nothing to start a radio from")));

        // The list goes out with every player, as the stream and the webhook send them.
        p.command("tablet", Command::play(vec![t("tr-1")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        // Left by a stop: a Play while one plays goes into it (decision 0033, amended).
        p.command("tablet", Command::Stop { moved_to: None, kept: false }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("tablet", Command::play(vec![t("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let all = p.list_for(None, &cratarr_core::serve::who::Acting::Cratarr);
        let tablet = all.iter().find(|v| v.name == "tablet").unwrap();
        assert_eq!(tablet.queues.as_ref().map(Vec::len), Some(2));
        assert!(tablet.queue.is_none(), "the tracks themselves only by name");
    }

    #[tokio::test]
    async fn a_queue_remembers_where_it_was_heard_and_is_found_by_it() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let (_phone, mut tablet) = (p.connect("Phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap(), p.connect("Salon tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap());
        let car = Output { kind: "bluetooth".into(), name: Some("JVC KW-M560BT".into()) };
        // The phone in the car: its output said, and a play of no playlist or album named after the car's device.
        p.report("Phone", Report { index: -1, output: Some(car.clone()), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(p.get("Phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().output, Some(car.clone()));
        p.command("Phone", Command::play(vec![t("tr-1"), t("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let version = p.get("Phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("Phone", Report { index: 0, version: Some(version), playing: true, output: Some(car.clone()), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let q = p.get("Phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap().remove(0);
        assert_eq!(q.name, "JVC KW-M560BT");
        assert_eq!(q.played_on, vec![PlayedOn { player: "Phone".into(), kind: Some("bluetooth".into()), name: Some("JVC KW-M560BT".into()) }]);

        // Home: the phone's queue goes to the salon and is heard there too; the phone keeps it as it stood.
        p.command("Phone", Command::Handover { to: "Salon tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let version = p.get("Salon tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("Salon tablet", Report { index: 0, version: Some(version), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let heard: Vec<String> = p.get("Salon tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap()[0].played_on.iter().map(|o| o.player.clone()).collect();
        assert_eq!(heard, ["Phone", "Salon tablet"], "where it was heard moves with it");
        // Stopped, and something else in the salon; later "the car queue again": found by the car's device, played from where it
        // was. (A Play while it played would go into it: decision 0033, amended.)
        p.command("Salon tablet", Command::Stop { moved_to: None, kept: false }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("Salon tablet", Command::play(vec![t("tr-9")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        said(&mut tablet);
        let again = Command::Queue { id: String::new(), played_on: Some("jvc".into()) };
        p.command("Salon tablet", again, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let play = told(&mut tablet).into_iter().find(|m| m["command"] == "play").unwrap();
        assert_eq!((play["queue_name"].as_str(), play["paused"].as_bool()), (Some("JVC KW-M560BT"), None), "played");
        let nowhere = Command::Queue { id: String::new(), played_on: Some("kitchen".into()) };
        assert!(matches!(p.command("Salon tablet", nowhere, &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(m)) if m == "No queue played on kitchen."));
    }

    #[tokio::test]
    async fn a_device_in_local_mode_is_seen_and_steered_but_its_queue_is_not_cratarrs_to_change() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let mut phone = p.connect("Phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("Phone", Command::play(vec![t("tr-1"), t("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let version = p.get("Phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("Phone", Report { index: 1, version: Some(version), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut phone);

        // Local mode (decision 0052): its own music shows; Cratarr's queue waits as it was.
        let own = DeviceTrack { name: "Demo take".into(), artist: Some("Me".into()), album: None };
        let local = Report { mode: Some("device".into()), device_track: Some(own), playing: true, position_ms: 5_000, index: -1, ..Report::default() };
        p.report("Phone", local, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let v = p.get("Phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!((v.mode, v.title.as_deref(), v.artist.as_deref(), v.state, v.queue_length, v.index), ("device", Some("Demo take"), Some("Me"), "playing", 0, -1));
        assert!(v.track.is_none());
        // Steered: a pause reaches it; a stop is a pause there; an edit or a handover from it is refused.
        p.command("Phone", Command::Pause, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("Phone", Command::Stop { moved_to: None, kept: false }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(said(&mut phone), ["pause", "pause"]);
        let add = Command::Add { from: Default::default(), tracks: vec![t("tr-9")], at: None, after: None, how: None, now: false };
        assert!(matches!(p.command("Phone", add, &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(m)) if m == OWN_MUSIC));
        let _tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert!(matches!(p.command("Phone", Command::Handover { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(m)) if m == OWN_MUSIC));

        // Back to Cratarr's music: its queue as it was.
        p.report("Phone", Report { index: 1, version: Some(version), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let v = p.get("Phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!((v.mode, v.queue_length, v.index), ("cratarr", 2, 1));
    }

    #[test]
    fn kept_queues_are_saved_with_the_queue() {
        let s: Saved = serde_json::from_str(
            r#"{"version":3,"tracks":[],"kept":[{"version":1,"tracks":[{"source":"cratarr","id":"tr-1","name":"One"}],"id":"q1","name":"Morning","renamed":true,"entry":"e1","position_ms":5,"playing":true,"updated":9}]}"#,
        )
        .unwrap();
        assert_eq!((s.kept[0].queue.name.as_str(), s.kept[0].queue.renamed, s.kept[0].position_ms), ("Morning", true, 5));
        let again: Saved = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(again.kept, s.kept);
    }

    #[tokio::test]
    async fn a_player_back_without_its_queue_before_it_connects_still_gets_it_back() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("tablet", Command::play(vec![t("tr-1"), t("tr-2"), t("tr-3")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let version = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("tablet", Report { index: 2, version: Some(version), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();

        // Its app is updated and starts again by itself: it reports nothing queued before its connection is open (the
        // tablet at 13:23, 2026-10-19), and that is not taken.
        drop(tablet);
        p.report("tablet", Report { index: -1, queue: Some(Vec::new()), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_length, 3, "not emptied before it is connected");
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut tablet);
        p.report("tablet", Report { index: -1, queue: Some(Vec::new()), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let back = told(&mut tablet);
        let play = back.iter().find(|m| m["command"] == "play").expect("its queue given back once connected");
        assert_eq!((play["index"].as_u64(), play["tracks"].as_array().map(Vec::len)), (Some(2), Some(3)));
    }

    #[tokio::test]
    async fn a_generically_named_player_is_forgotten_an_hour_after_it_went_offline() {
        assert!(generic_name("Chrome on Android") && generic_name("Edge on Windows 2") && generic_name("Safari"));
        assert!(generic_name("Edge on Windows 3 2 2 2"), "renumbered again and again");
        assert!(generic_name("Chrome on Android (anna)") && generic_name("Edge on Windows 2 (bo)"), "with ownName's account (2026-12-01)");
        assert!(!generic_name("Salon tablet (anna)") && !generic_name("Chrome on Android (") && !generic_name("(anna)"), "a chosen name keeps its account");
        assert!(!generic_name("Salon tablet") && !generic_name("Chrome on the shelf") && !generic_name("Chromecast"));
        let p = play_on().await;
        let (_a, _b) = (p.connect("Chrome on Android", &cratarr_core::serve::who::Acting::Cratarr).unwrap(), p.connect("Salon tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap());
        for (name, ago) in [("Chrome on Android", 3601), ("Salon tablet", 7200)] {
            let mut entries = p.entries();
            let e = entries.get_mut(name).unwrap();
            e.connection = None;
            e.offline_since = SystemTime::now().checked_sub(Duration::from_secs(ago));
        }
        let names: Vec<String> = p.list_for(None, &cratarr_core::serve::who::Acting::Cratarr).into_iter().map(|v| v.name).collect();
        assert_eq!(names, ["Salon tablet"], "the default name went, the chosen one stays");
    }

    #[tokio::test]
    async fn a_group_plays_as_one_and_goes_on_without_its_leader() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let (mut tablet, mut phone, mut kitchen) = (p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap(), p.connect("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap(), p.connect("kitchen", &cratarr_core::serve::who::Acting::Cratarr).unwrap());
        // Each is told its group as it connects: none.
        for c in [&mut tablet, &mut phone, &mut kitchen] {
            assert_eq!(group_of(c), vec![None]);
        }
        assert!(matches!(p.command("phone", Command::Join { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(_))), "not served");
        p.serve_sync_play(1704, 1000, Some("192.168.1.5".into()));
        p.command("tablet", Command::play(vec![t("tr-1"), t("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.report("tablet", Report { index: 0, playing: true, volume: 80, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        told(&mut tablet);

        p.command("phone", Command::Join { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let grouped = p.settings().grouped;
        assert!(grouped.contains("phone") && grouped.contains("tablet") && !grouped.contains("kitchen"), "ever in a group: {grouped:?}");
        let to_tablet = told(&mut tablet);
        assert_eq!((to_tablet[0]["leader"].as_str(), to_tablet[0]["host"].as_str()), (Some("tablet"), Some("192.168.1.5")));
        assert_eq!(group_of(&mut phone), vec![Some("tablet".to_string())]);
        // The phone shows the group's music, with its own name and volume.
        p.report("phone", Report { index: -1, volume: 30, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let v = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!((v.name.as_str(), v.title.as_deref(), v.volume, v.group.as_deref()), ("phone", Some("tr-1"), 30, Some("tablet")));
        // A command to the phone is the group's; its volume its own.
        p.command("phone", Command::Next, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("phone", Command::Volume { level: 40 }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(said(&mut tablet), vec!["next"]);
        assert_eq!(said(&mut phone), vec!["volume"]);
        // An announcement to the phone is the group's too: the tablet, its leader, mixes it into the group's sound (the
        // 0.9 announce channel), with the caller's id or one of Cratarr's; one without a clip is refused.
        p.command("phone", Command::Announce { url: "http://ha/tts.mp3".into(), id: "ha-1".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let to_tablet = told(&mut tablet);
        assert_eq!((to_tablet[0]["command"].as_str(), to_tablet[0]["url"].as_str(), to_tablet[0]["id"].as_str()), (Some("announce"), Some("http://ha/tts.mp3"), Some("ha-1")));
        assert!(said(&mut phone).is_empty());
        p.command("tablet", Command::Announce { url: "http://ha/tts.mp3".into(), id: String::new() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(!told(&mut tablet)[0]["id"].as_str().unwrap().is_empty(), "Cratarr's own id");
        assert!(matches!(p.command("tablet", Command::Announce { url: " ".into(), id: String::new() }, &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(_))));
        // A group whose leader plays nothing: each of its players plays the clip itself, with the same id.
        p.report("tablet", Report { index: 0, playing: false, volume: 80, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("phone", Command::Announce { url: "http://ha/tts.mp3".into(), id: "ha-2".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let announced = |c: &mut Commands| told(c).into_iter().filter(|m| m["command"] == "announce").map(|m| m["id"].as_str().map(str::to_string)).collect::<Vec<_>>();
        assert_eq!(announced(&mut tablet), vec![Some("ha-2".to_string())]);
        assert_eq!(announced(&mut phone), vec![Some("ha-2".to_string())]);
        assert!(told(&mut kitchen).iter().all(|c| c["command"] != "announce"), "only the group's players");
        p.report("tablet", Report { index: 0, playing: true, volume: 80, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        // The group shows the leader's announcement, as it shows the leader's music.
        let playing = Announcing { id: "ha-1".into(), state: AnnounceState::Playing, error: None, timeline: None };
        p.report("tablet", Report { index: 0, playing: true, volume: 80, announce: Some(playing.clone()), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().announce, Some(playing));

        // Joining the phone is joining the tablet's group; the tablet already leads it.
        p.command("kitchen", Command::Join { to: "phone".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(group_of(&mut kitchen), vec![Some("tablet".to_string())]);
        assert!(told(&mut tablet).is_empty());
        // A Kodi in a group shows as one, not as its leader's kind.
        p.entries().get_mut("kitchen").unwrap().kind = PlayerKind::Kodi;
        assert_eq!(p.get("kitchen", &cratarr_core::serve::who::Acting::Cratarr).unwrap().kind, "kodi");
        p.entries().get_mut("kitchen").unwrap().kind = PlayerKind::App;

        // The tablet leaves: the phone, joined longest, leads with the tablet's music; the tablet stops.
        p.command("tablet", Command::Leave, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let to_tablet = said(&mut tablet);
        assert_eq!((to_tablet.first().map(String::as_str), to_tablet.last().map(String::as_str)), (Some("group"), Some("stop")));
        let to_phone = told(&mut phone);
        assert_eq!(to_phone[0]["leader"], "phone");
        assert_eq!(to_phone[1]["command"], "play");
        assert_eq!(to_phone[1]["tracks"].as_array().unwrap().len(), 2);
        assert_eq!(group_of(&mut kitchen), vec![Some("phone".to_string())]);

        // A speaker delay: kept, shown, at most 500 ms.
        assert_eq!(p.set_delay("kitchen", 120, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap(), 120);
        assert_eq!(p.get("kitchen", &cratarr_core::serve::who::Acting::Cratarr).unwrap().delay_ms, 120);
        assert_eq!(p.set_delay("phone", 900, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap(), MAX_DELAY_MS);
        assert_eq!(crate::snapcast::Groups::latency_of(p.as_ref(), "phone"), 500);
        p.set_delay("phone", 0, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(p.settings().delays.get("phone").is_none());

        // The kitchen leaves: the phone, alone, plays on its own.
        p.command("kitchen", Command::Leave, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(group_of(&mut kitchen), vec![None]);
        assert_eq!(group_of(&mut phone), vec![None]);
        assert_eq!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().group, None);

        // Played on one player, a group ends: the music goes there and the others play alone.
        p.command("kitchen", Command::Join { to: "phone".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("tablet", Command::Join { to: "phone".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        told(&mut kitchen);
        told(&mut tablet);
        told(&mut phone);
        p.command("tablet", Command::Handover { to: "kitchen".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(p.list(&cratarr_core::serve::who::Acting::Cratarr).iter().all(|v| v.group.is_none()));
        assert_eq!(said(&mut kitchen).iter().filter(|c| *c == "play").count(), 1);
        assert_eq!(said(&mut phone).last().map(String::as_str), Some("stop"));
    }

    #[tokio::test]
    async fn a_player_handed_away_from_while_offline_does_not_play_that_music_again() {
        let p = play_on().await;
        let t = |id: &str| QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() };
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let phone = p.connect("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("phone", Command::play(vec![t("tr-1"), t("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let entries: Vec<String> = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue.unwrap().iter().map(|t| t.entry.clone()).collect();
        let version = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        let playing = |entry: &str| Report { index: 0, entry: Some(entry.into()), version: Some(version), playing: true, ..Report::default() };
        p.report("phone", playing(&entries[0]), &cratarr_core::serve::who::Acting::Cratarr).unwrap();

        // The phone drops off; the music is handed over from it all the same (Cratarr holds its queue).
        drop(phone);
        p.command("phone", Command::Handover { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(said(&mut tablet).iter().filter(|c| *c == "play").count(), 1);
        let v = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!((v.state, v.playing, v.queue_length), ("stopped", false, 0), "stopped here, as the stop would have");

        // Back without a queue: nothing is given back.
        let mut phone = p.connect("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.report("phone", Report { index: -1, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert!(!said(&mut phone).iter().any(|c| c == "play" || c == "stop"));

        // Back still playing what moved: it is stopped.
        p.command("phone", Command::play(vec![t("tr-3")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let moved = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue.unwrap()[0].entry.clone();
        drop(phone);
        p.command("phone", Command::Handover { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let mut phone = p.connect("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut phone);
        p.report("phone", playing(&moved), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(said(&mut phone), vec!["stop"]);

        // Back playing something started on it since: that plays on.
        p.command("phone", Command::play(vec![t("tr-4")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        drop(phone);
        p.command("phone", Command::Handover { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let mut phone = p.connect("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut phone);
        p.report("phone", playing("chosen-on-the-phone"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert!(said(&mut phone).is_empty());
    }

    #[tokio::test]
    async fn a_players_link_shows_how_its_connection_ended() {
        let p = play_on().await;
        let first = p.connect_app("phone", Some("c-1"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().link, LinkView::default());
        let second = p.connect_app("phone", Some("c-2"), &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().link.ended, Some("replaced"));
        // The replaced connection closing changes nothing.
        drop(first);
        assert!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().online);
        drop(second);
        let v = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!((v.online, v.link.ended), (false, Some("closed")));
        assert!(v.link.offline_since.is_some() && v.link.ended_at.is_some());
        // Its own view, while its reports get through.
        let own = ReportedLink { failed: 3, last_error: Some("HTTP 401".into()), wait_why: Some("refused".into()), ..ReportedLink::default() };
        p.report("phone", Report { index: -1, link: Some(own.clone()), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().link.own, Some(own));
        // Cratarr stopping: that is why the connections end.
        let _third = p.connect_app("phone", None, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().link.offline_since, None);
        p.stopping();
        assert_eq!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().link.ended, Some("server stopping"));
    }

    #[test]
    fn names_that_cannot_be_a_player() {
        assert!(valid_name("Salon tablet").is_ok());
        assert!(valid_name(" ").is_err());
        assert!(valid_name("a\nb").is_err());
        assert!(valid_name(&"x".repeat(65)).is_err());
    }

    #[test]
    fn a_new_queue_arms_autoplay_as_the_account_says() {
        use cratarr_base::app::radio_base::AutoMode;
        assert_eq!(armed(&serde_json::json!({})), Some((AutoMode::Similar, false)), "nothing said: armed, the default mode");
        assert_eq!(armed(&serde_json::json!({ "autoplay": { "mode": "era", "albums": true } })), Some((AutoMode::Era, true)));
        assert_eq!(armed(&serde_json::json!({ "autoplay": { "mode": "artist", "arm": false } })), None);
        assert_eq!(armed(&serde_json::json!({ "autoplay": null })), None, "an old Autoplay off");
        assert_eq!(armed(&serde_json::json!({ "autoplay": { "mode": "nonsense" } })), Some((AutoMode::Similar, false)));
    }

    /// Players of accounts, connected: (name, account).
    fn owned(p: &Arc<PlayOn>, players: &[(&str, &str)]) -> Vec<Commands> {
        players
            .iter()
            .map(|(name, user)| {
                let c = p.connect(name, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
                p.entries().get_mut(*name).unwrap().owner = Some(user.to_string());
                c
            })
            .collect()
    }

    fn track(id: &str) -> QueueTrack {
        QueueTrack { source: "cratarr".into(), id: id.into(), name: id.into(), ..QueueTrack::default() }
    }

    /// The leader plays `ids` from the first, `position_ms` into it; its queue's version.
    async fn leading(p: &Arc<PlayOn>, name: &str, ids: &[&str], position_ms: u64) -> u64 {
        p.command(name, Command::play(ids.iter().map(|i| track(i)).collect(), 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let version = p.get(name, &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report(name, Report { index: 0, version: Some(version), position_ms, duration_ms: Some(200_000), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        version
    }

    fn last_play(c: &mut Commands) -> Option<serde_json::Value> {
        told(c).into_iter().rfind(|m| m["command"] == "play")
    }

    #[tokio::test]
    async fn one_opened_to_followers_is_listed_with_the_players_one_may_reach() {
        let p = play_on().await;
        let _players = owned(&p, &[("Ann phone", "ann"), ("Salon", "ann"), ("Bob phone", "bob")]);
        p.entries().get_mut("Salon").unwrap().shared = true;
        leading(&p, "Ann phone", &["tr-1"], 5_000).await;
        let open = |u: &str| u == "ann";
        let listed = |asker: &str, away: bool, open: &dyn Fn(&str) -> bool| {
            p.leaders(asker, away, open).into_iter().map(|l| (l.user, l.players.into_iter().map(|x| x.name).collect::<Vec<_>>())).collect::<Vec<_>>()
        };
        assert_eq!(listed("bob", false, &open), [("ann".to_string(), vec!["Ann phone".to_string(), "Salon".to_string()])]);
        assert_eq!(listed("bob", true, &open), [("ann".to_string(), vec!["Ann phone".to_string()])], "another's shared player, away: left out");
        assert!(listed("bob", false, &|_: &str| false).is_empty(), "not open to followers: absent");
        assert!(listed("ann", false, &|_: &str| true).iter().all(|(u, _)| u != "ann"), "never the asker");
        let ann = p.leaders("bob", false, &open).remove(0);
        assert_eq!(ann.players[0].track.as_ref().map(|t| t.id.as_str()), Some("tr-1"));
    }

    #[tokio::test]
    async fn a_follower_plays_the_leaders_track_where_the_leader_is_and_asks_instead_of_editing() {
        let p = play_on().await;
        let mut players = owned(&p, &[("Ann phone", "ann"), ("Bob phone", "bob")]);
        let bob = &mut players[1];
        let version = leading(&p, "Ann phone", &["tr-1", "tr-2"], 30_000).await;
        said(bob);
        let to = FollowTarget { user: "ann".into(), player: "Ann phone".into() };
        assert!(p.follow("bob", "Bob phone", to.clone(), false, false).is_err(), "not open to followers");
        assert!(p.follow("ann", "Bob phone", to.clone(), false, true).is_err(), "only one's own player follows");
        p.follow("bob", "Bob phone", to.clone(), false, true).unwrap();
        let play = last_play(bob).expect("put in line at once");
        assert_eq!(play["tracks"].as_array().map(Vec::len), Some(1), "the leader's one track");
        assert_eq!(play["tracks"][0]["id"], "tr-1");
        let at = play["position_ms"].as_u64().unwrap();
        assert!((30_000..31_000).contains(&at), "where the leader is now: {at}");
        assert!(play.get("paused").is_none(), "playing, as the leader is");
        assert_eq!(p.get("Bob phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().following, Some(to.clone()));
        assert_eq!(p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().followers, ["bob"]);

        // Only the leader edits the queue: Next, Previous and the queue's edits are refused.
        for c in [
            Command::Next,
            Command::Previous,
            Command::Add { from: PlayFrom::default(), tracks: vec![track("tr-9")], at: None, after: None, how: Some("next".into()), now: false },
            Command::Remove { index: Some(0), entry: None },
            Command::Upcoming { tracks: Vec::new(), shuffled: None },
        ] {
            let refused = p.answer("Bob phone", c, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap_err();
            assert!(matches!(refused, ToggleError::Refused(_)));
            assert_eq!(refused.to_string(), "Following ann: ask for a track instead.");
        }

        // The leader seeks and pauses: the follower too.
        p.report("Ann phone", Report { index: 0, version: Some(version), position_ms: 90_000, duration_ms: Some(200_000), playing: false, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let play = last_play(bob).expect("the leader's change");
        assert_eq!((play["position_ms"].as_u64(), play["paused"].as_bool()), (Some(90_000), Some(true)));
        // Its next track, playing.
        p.report("Ann phone", Report { index: 1, version: Some(version), position_ms: 0, duration_ms: Some(200_000), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let play = last_play(bob).expect("the leader's next track");
        assert_eq!((play["tracks"][0]["id"].as_str(), play.get("paused")), (Some("tr-2"), None));

        // More than two seconds off: sought back to the leader.
        p.entries().get_mut("Bob phone").unwrap().lined = None;
        let mine = p.get("Bob phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("Bob phone", Report { index: 0, version: Some(mine), position_ms: 9_000, duration_ms: Some(200_000), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let seek = told(bob).into_iter().rfind(|m| m["command"] == "seek").expect("sought back");
        assert!(seek["position_ms"].as_u64().unwrap() < 2_000);

        // Its pause is its own; its resume catches up with the leader.
        p.command("Bob phone", Command::Pause, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(said(bob).contains(&"pause".to_string()));
        assert!(p.entries()["Bob phone"].held);
        p.command("Bob phone", Command::Resume, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let play = last_play(bob).expect("caught up");
        assert_eq!((play["tracks"][0]["id"].as_str(), play.get("paused")), (Some("tr-2"), None));

        // Stopped: its own again, and its plays since are its own.
        assert!(p.unfollow("bob", "Bob phone").unwrap());
        assert_eq!(p.get("Bob phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().following, None);
        assert!(p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().followers.is_empty());
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
        assert!(p.was_following("Bob phone", now - 3), "a play told later is known as heard while following");
        assert!(!p.was_following("Bob phone", now + 10));
        let add = Command::Add { from: PlayFrom::default(), tracks: vec![track("tr-9")], at: None, after: None, how: Some("next".into()), now: false };
        assert!(p.answer("Bob phone", add, &cratarr_core::serve::who::Acting::Cratarr).await.is_ok());
    }

    /// TYPED-CONTRACT-T1 rank 1 (D1): the report's generated type says what serde takes, a null too, where the page sends
    /// one (its sleep timer cleared, its Autoplay inside nothing).
    #[test]
    fn the_reports_type_takes_the_nulls_it_is_sent() {
        let report: Report = serde_json::from_str(r#"{"index":0,"position_ms":0,"playing":true,"sleep":null,"autoplay":{"within":null}}"#).unwrap();
        assert_eq!((report.sleep, report.autoplay.flatten().map(|a| a.within)), (None, Some(None)), "serde takes both");
        let out = std::env::temp_dir().join(format!("cratarr-t1-report-{}", std::process::id()));
        <Report as ts_rs::TS>::export_all(&ts_rs::Config::from_env().with_out_dir(&out)).unwrap();
        let written = |name: &str| std::fs::read_to_string(out.join(format!("{name}.ts"))).unwrap();
        let (report, autoplay) = (written("PlayerReport"), written("Autoplay"));
        std::fs::remove_dir_all(&out).ok();
        assert!(report.contains("sleep?: Sleep | null,"), "{report}");
        assert!(autoplay.contains("within?: Within | null,"), "{autoplay}");
    }

    /// SCENARIOS-PLAIN P1: a page's toggle while it switches devices says `plain`, and the player it reaches is told so,
    /// wherever the server sends it: to the player, to its group's leader, to a device in local mode, and from a
    /// follower's pause. Every other toggle says none.
    #[tokio::test]
    async fn a_plain_toggle_reaches_the_player_plain_wherever_it_goes() {
        let cratarr = &cratarr_core::serve::who::Acting::Cratarr;
        let plain = || Command::Toggle { plain: true };
        // The wire: read and written as the page sends it; without it, as before.
        assert_eq!(serde_json::from_str::<Command>(r#"{"command":"toggle","plain":true}"#).unwrap(), plain());
        assert_eq!(serde_json::to_string(&plain()).unwrap(), r#"{"command":"toggle","plain":true}"#);
        assert_eq!(serde_json::from_str::<Command>(r#"{"command":"toggle"}"#).unwrap(), Command::Toggle { plain: false });
        assert_eq!(serde_json::to_string(&Command::Toggle { plain: false }).unwrap(), r#"{"command":"toggle"}"#);
        // A command goes out with its version beside it (`tell`); the version is not what this test reads.
        let bare = |told: Vec<serde_json::Value>| {
            told.into_iter()
                .map(|mut m| {
                    m.as_object_mut().map(|o| o.remove("version"));
                    m
                })
                .collect::<Vec<_>>()
        };
        let toggles = |c: &mut Commands| bare(told(c)).into_iter().filter(|m| m["command"] == "toggle").collect::<Vec<_>>();

        // To the player itself, and to a group's leader through one of its players.
        let p = play_on().await;
        let (mut tablet, mut phone) = (p.connect("tablet", cratarr).unwrap(), p.connect("phone", cratarr).unwrap());
        p.serve_sync_play(1704, 1000, None);
        leading(&p, "tablet", &["tr-1", "tr-2"], 0).await;
        told(&mut tablet);
        p.command("tablet", plain(), cratarr).await.unwrap();
        p.command("tablet", Command::Toggle { plain: false }, cratarr).await.unwrap();
        assert_eq!(toggles(&mut tablet), [serde_json::json!({ "command": "toggle", "plain": true }), serde_json::json!({ "command": "toggle" })], "the player");
        p.command("phone", Command::Join { to: "tablet".into() }, cratarr).await.unwrap();
        told(&mut tablet);
        told(&mut phone);
        p.command("phone", plain(), cratarr).await.unwrap();
        assert_eq!(toggles(&mut tablet), [serde_json::json!({ "command": "toggle", "plain": true })], "the group's leader");
        assert!(toggles(&mut phone).is_empty(), "the group's command is its leader's");

        // To a device in local mode (decision 0052): passed on as it came.
        let p = play_on().await;
        let mut own = p.connect("Phone", cratarr).unwrap();
        let local = Report { mode: Some("device".into()), playing: true, index: -1, ..Report::default() };
        p.report("Phone", local, cratarr).unwrap();
        told(&mut own);
        p.command("Phone", plain(), cratarr).await.unwrap();
        assert_eq!(toggles(&mut own), [serde_json::json!({ "command": "toggle", "plain": true })], "local mode");

        // From a follower that plays (decision 0079): its pause is its own, and at once where it was plain.
        let p = play_on().await;
        let mut players = owned(&p, &[("Ann phone", "ann"), ("Bob phone", "bob")]);
        leading(&p, "Ann phone", &["tr-1"], 0).await;
        p.follow("bob", "Bob phone", FollowTarget { user: "ann".into(), player: "Ann phone".into() }, false, true).unwrap();
        let bob = &mut players[1];
        p.entries().get_mut("Bob phone").unwrap().report.playing = true;
        told(bob);
        p.command("Bob phone", plain(), cratarr).await.unwrap();
        assert_eq!(bare(told(bob)), [serde_json::json!({ "command": "toggle", "plain": true })], "a follower's plain pause");
        assert!(p.entries()["Bob phone"].held, "held, as its pause");
        p.entries().get_mut("Bob phone").unwrap().held = false;
        p.command("Bob phone", Command::Toggle { plain: false }, cratarr).await.unwrap();
        assert_eq!(said(bob), ["pause"], "an ordinary toggle pauses as it did");
    }

    #[tokio::test]
    async fn a_play_of_something_else_ends_the_following_and_a_closed_leader_ends_it_too() {
        let p = play_on().await;
        let _players = owned(&p, &[("Ann phone", "ann"), ("Bob phone", "bob"), ("Bob tablet", "bob")]);
        leading(&p, "Ann phone", &["tr-1"], 0).await;
        let to = FollowTarget { user: "ann".into(), player: "Ann phone".into() };
        p.follow("bob", "Bob phone", to.clone(), false, true).unwrap();
        let back = FollowTarget { user: "bob".into(), player: "Bob phone".into() };
        assert!(p.follow("ann", "Ann phone", back, false, true).is_err(), "no chains");
        p.command("Bob phone", Command::play(vec![track("tr-7")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(p.following_of("Bob phone"), None, "its owner played something else: it follows no one");
        p.follow("bob", "Bob phone", to.clone(), false, true).unwrap();
        p.follow("bob", "Bob tablet", to, false, true).unwrap();
        p.end_following_of("ann");
        assert_eq!((p.following_of("Bob phone"), p.following_of("Bob tablet")), (None, None), "Others may follow me turned off");
    }

    #[tokio::test]
    async fn a_queue_request_waits_for_its_leader_and_goes_where_it_says() {
        use super::super::queue_requests::{Asker, KEEP_SECS, State as Asked};
        let p = play_on().await;
        let mut players = owned(&p, &[("Ann phone", "ann"), ("Bob phone", "bob")]);
        leading(&p, "Ann phone", &["tr-1", "tr-2"], 0).await;
        let bob = Asker::User("bob".into());
        let r = p.ask_for(bob.clone(), "Ann phone", "ann", track("tr-9"), "next", None, false, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        assert_eq!(r.state, Asked::Pending);
        assert_eq!(p.requests.waiting_for("ann", Some("Ann phone")).len(), 1);
        assert_eq!(p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_requests, 1, "the leader's player carries the count");
        // Only the leader answers (or an administrator).
        assert!(matches!(p.accept(&r.id, "carl", false).await, Err(ToggleError::Forbidden(_))));
        said(&mut players[1]);
        assert_eq!(p.accept(&r.id, "ann", false).await.unwrap().state, Asked::Accepted);
        let queue = p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue.unwrap();
        assert_eq!((queue[1].id.as_str(), queue[1].lane), ("tr-9", Some(cratarr_rules::QueueLane::Next)), "played next");
        let notice = |c: &mut Commands| told(c).into_iter().filter(|m| m["command"] == "notice").map(|m| m["text"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(notice(&mut players[1]), ["ann added your request: tr-9"], "the asker's app is told");
        assert_eq!(p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_requests, 0);

        let r = p.ask_for(bob.clone(), "Ann phone", "ann", track("tr-8"), "last", None, false, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        assert_eq!(p.decline(&r.id, "ann", false).unwrap().state, Asked::Declined);
        assert!(p.requests.waiting_for("ann", None).is_empty(), "out of the leader's list at once");
        assert_eq!(p.requests.of_user("bob").iter().find(|q| q.id == r.id).unwrap().state, Asked::Declined, "the asker sees it declined");
        assert_eq!(notice(&mut players[1]), ["ann declined: tr-8"]);
        let r = p.ask_for(bob.clone(), "Ann phone", "ann", track("tr-8"), "last", None, false, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        assert!(p.decline(&r.id, "carl", true).is_ok(), "an administrator answers too");

        // Marked by the leader: straight in, at the end as asked.
        let r = p.ask_for(bob.clone(), "Ann phone", "ann", track("tr-6"), "last", None, true, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        assert_eq!(r.state, Asked::Accepted);
        assert_eq!(p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue.unwrap().iter().filter(|t| t.id == "tr-6").count(), 1);

        // Two hours on, a request has expired.
        let r = p.ask_for(bob, "Ann phone", "ann", track("tr-5"), "next", None, false, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        p.requests.age(&r.id, KEEP_SECS);
        assert!(p.accept(&r.id, "ann", false).await.is_err());
        assert_eq!(p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_requests, 0);
    }

    #[tokio::test]
    async fn an_accepted_request_says_who_asked_wherever_its_entry_goes() {
        use super::super::queue_requests::Asker;
        let p = play_on().await;
        let mut players = owned(&p, &[("Ann phone", "ann"), ("Bob phone", "bob")]);
        leading(&p, "Ann phone", &["tr-1", "tr-2"], 0).await;
        let queue = |p: &Arc<PlayOn>| p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue.unwrap();
        let who = |q: &[QueueTrack], id: &str| q.iter().find(|t| t.id == id).and_then(|t| t.asked_by.clone());

        // Who asked is the server's to say: what the asker sends is not taken.
        let sent = QueueTrack { asked_by: Some("carl".into()), ..track("tr-9") };
        let r = p.ask_for(Asker::User("bob".into()), "Ann phone", "ann", sent, "next", None, false, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        assert_eq!(r.track.asked_by, None);
        p.accept(&r.id, "ann", false).await.unwrap();
        let add = told(&mut players[0]).into_iter().rfind(|m| m["command"] == "add").expect("the leader's player told");
        assert_eq!(add["tracks"][0]["asked_by"], "bob");
        // A guest's, accepted at once; an ordinary add says nothing.
        p.ask_for(Asker::Guest("Sam".into()), "Ann phone", "ann", track("tr-8"), "last", Some("tok".into()), true, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        let plain = Command::Add { from: PlayFrom::default(), tracks: vec![track("tr-7")], at: None, after: None, how: Some("last".into()), now: false };
        p.command("Ann phone", plain, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let q = queue(&p);
        assert_eq!((who(&q, "tr-9").as_deref(), who(&q, "tr-8").as_deref()), (Some("bob"), Some("Guest Sam")));
        assert_eq!((who(&q, "tr-7"), who(&q, "tr-1")), (None, None));
        assert!(serde_json::to_value(&q[0]).unwrap().get("asked_by").is_none(), "left out where none asked");

        // Moved to the end.
        let entry = q.iter().find(|t| t.id == "tr-9").unwrap().entry.clone();
        p.command("Ann phone", Command::Move { from: None, to: Some(q.len() - 1), entry: Some(entry.clone()), after: None }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let q = queue(&p);
        assert_eq!((q.last().map(|t| t.entry.as_str()), who(&q, "tr-9").as_deref()), (Some(entry.as_str()), Some("bob")));

        // The player sends its queue back, reordered, with it; and an app from before it, without it.
        let mut reported = q.clone();
        reported[1..].reverse();
        let version = p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("Ann phone", Report { index: 0, version: Some(version), playing: true, queue: Some(reported.clone()), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let q = queue(&p);
        assert_eq!(q.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), reported.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), "taken");
        assert_eq!((who(&q, "tr-9").as_deref(), who(&q, "tr-8").as_deref()), (Some("bob"), Some("Guest Sam")));
        let mut old: Vec<QueueTrack> = reported.iter().map(|t| QueueTrack { asked_by: None, ..t.clone() }).collect();
        old[1..].reverse();
        let version = p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("Ann phone", Report { index: 0, version: Some(version), playing: true, queue: Some(old), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let q = queue(&p);
        assert_eq!((who(&q, "tr-9").as_deref(), who(&q, "tr-8").as_deref()), (Some("bob"), Some("Guest Sam")), "the entry keeps it");

        // Left behind by a stop for something new, then taken up again from the queue history. (A Play while it plays would
        // go into it: decision 0033, amended.)
        let id = p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queues.unwrap()[0].id.clone();
        p.command("Ann phone", Command::Stop { moved_to: None, kept: false }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.command("Ann phone", Command::play(vec![track("tr-5")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(queue(&p)[0].id, "tr-5");
        p.command("Ann phone", Command::Queue { id, played_on: None }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(who(&queue(&p), "tr-9").as_deref(), Some("bob"));

        // Back without a queue (its app updated): given back with it.
        drop(players.remove(0));
        let mut ann = p.connect("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut ann);
        p.report("Ann phone", Report { index: -1, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let play = told(&mut ann).into_iter().find(|m| m["command"] == "play").expect("its queue given back");
        let asked: Vec<&str> = play["tracks"].as_array().unwrap().iter().filter_map(|t| t["asked_by"].as_str()).collect();
        assert_eq!(asked.len(), 2);
        assert!(asked.contains(&"bob") && asked.contains(&"Guest Sam"));
    }

    #[test]
    fn a_stop_names_where_the_music_went_only_at_a_handover() {
        // From before (pages, Home Assistant, the app): a plain stop still reads, and is sent as it was.
        let plain: Command = serde_json::from_str(r#"{"command":"stop"}"#).unwrap();
        assert_eq!(plain, Command::Stop { moved_to: None, kept: false });
        assert_eq!(serde_json::to_string(&plain).unwrap(), r#"{"command":"stop"}"#);
        let moved = Command::Stop { moved_to: Some("tablet".into()), kept: false };
        assert_eq!(serde_json::to_string(&moved).unwrap(), r#"{"command":"stop","moved_to":"tablet"}"#);
        assert_eq!(serde_json::from_str::<Command>(r#"{"command":"stop","moved_to":"tablet"}"#).unwrap(), moved);
    }

    #[tokio::test]
    async fn a_handover_tells_the_player_it_left_where_the_music_went_until_it_plays_again() {
        let p = play_on().await;
        let (mut phone, mut tablet) = (p.connect("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap(), p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap());
        p.command("phone", Command::play(vec![track("tr-1"), track("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        said(&mut phone);
        p.command("phone", Command::Handover { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let stop = told(&mut phone).into_iter().find(|m| m["command"] == "stop").expect("stopped");
        assert_eq!(stop["moved_to"], "tablet");
        let moved = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().moved_to.expect("its view says where the music went");
        assert_eq!(moved.player, "tablet");
        assert!(moved.at > 0);
        assert_eq!(p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().moved_to, None);
        assert_eq!(p.moved_on("phone"), "tablet");

        // An announcement to it goes where the music is.
        said(&mut tablet);
        p.command("phone", Command::Announce { url: "http://ha/tts.mp3".into(), id: "ha-1".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(said(&mut tablet), vec!["announce"]);
        assert!(!said(&mut phone).contains(&"announce".to_string()));

        // Played again (here, the music handed back): no longer.
        p.command("tablet", Command::Handover { to: "phone".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().moved_to, None, "a play to it clears it");
        assert_eq!(p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().moved_to.map(|m| m.player).as_deref(), Some("phone"));
        // A report that it plays clears it too.
        let version = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("tablet", Report { index: -1, version: Some(version), playing: false, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert!(p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().moved_to.is_some(), "stopped: still shown");
        p.command("tablet", Command::play(vec![track("tr-9")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        p.entries().get_mut("tablet").unwrap().moved_to = Some((MovedTo { player: "phone".into(), at: 1 }, Instant::now()));
        let version = p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("tablet", Report { index: 0, version: Some(version), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        assert_eq!(p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().moved_to, None, "playing again");

        // Five minutes on, it is no longer shown.
        p.command("phone", Command::Handover { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().moved_to.is_some());
        p.entries().get_mut("phone").unwrap().moved_to.as_mut().unwrap().1 = Instant::now().checked_sub(MOVED_SHOWN + Duration::from_secs(1)).unwrap();
        assert_eq!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().moved_to, None);
        assert_eq!(p.moved_on("phone"), "phone");

        // Any other stop names nothing.
        told(&mut tablet);
        p.command("tablet", Command::Stop { moved_to: None, kept: false }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let stop = told(&mut tablet).into_iter().find(|m| m["command"] == "stop").unwrap();
        assert!(stop.get("moved_to").is_none());
        assert_eq!(p.get("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap().moved_to, None);
    }

    #[test]
    fn where_the_music_went_is_shown_only_to_one_who_may_reach_it() {
        let mut entries = HashMap::new();
        for (name, shared) in [("Kitchen", true), ("Salon", true), ("Ann phone", false)] {
            let mut e = Entry::new();
            (e.owner, e.shared) = (Some("ann".into()), shared);
            entries.insert(name.to_string(), e);
        }
        let shown = |entries: &HashMap<String, Entry>, user: &str, away: bool| {
            let e = &entries["Kitchen"];
            whose_view(e.view("Kitchen", false), entries, e, Some(user), None, away).moved_to.map(|m| m.player)
        };
        let moved = |entries: &mut HashMap<String, Entry>, to: &str| {
            entries.get_mut("Kitchen").unwrap().moved_to = Some((MovedTo { player: to.into(), at: 1 }, Instant::now()));
        };
        moved(&mut entries, "Ann phone");
        assert_eq!(shown(&entries, "ann", true).as_deref(), Some("Ann phone"), "one's own, from anywhere");
        assert_eq!(shown(&entries, "bob", false), None, "another's own device: not theirs to reach");
        moved(&mut entries, "Salon");
        assert_eq!(shown(&entries, "bob", false).as_deref(), Some("Salon"), "another's shared device, at home");
        assert_eq!(shown(&entries, "bob", true), None, "away");
    }

    #[tokio::test]
    async fn a_player_asleep_at_the_handover_is_told_where_the_music_went_as_it_wakes() {
        let p = play_on().await;
        let mut tablet = p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let phone = p.connect("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        p.command("phone", Command::play(vec![track("tr-1"), track("tr-2")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let entry = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue.unwrap()[0].entry.clone();
        let version = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        p.report("phone", Report { index: 0, entry: Some(entry.clone()), version: Some(version), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        drop(phone);
        p.command("phone", Command::Handover { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(said(&mut tablet).iter().filter(|c| *c == "play").count(), 1);
        // Back: its view says so at once, and its stop names where the music went.
        let mut phone = p.connect("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        said(&mut phone);
        assert_eq!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().moved_to.map(|m| m.player).as_deref(), Some("tablet"));
        p.report("phone", Report { index: 0, entry: Some(entry), version: Some(version), playing: true, ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        let stop = told(&mut phone).into_iter().find(|m| m["command"] == "stop").expect("stopped on its return");
        assert_eq!(stop["moved_to"], "tablet");
        assert_eq!(stop["kept"], true, "its queue kept to go on with later");
        assert_eq!(p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().moved_to.map(|m| m.player).as_deref(), Some("tablet"), "still shown");
    }

    #[tokio::test]
    async fn a_sleep_timer_goes_with_the_music() {
        let p = play_on().await;
        let (mut phone, mut tablet) = (p.connect("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap(), p.connect("tablet", &cratarr_core::serve::who::Acting::Cratarr).unwrap());
        p.command("phone", Command::play(vec![track("tr-1")], 0, 0), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let version = p.get("phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
        let sleep = Sleep { at_ms: Some(1_900_000_000_000), end_of_track: false };
        p.report("phone", Report { index: 0, version: Some(version), playing: true, sleep: Some(sleep), ..Report::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        told(&mut phone);
        p.command("phone", Command::Handover { to: "tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let there = told(&mut tablet).into_iter().find(|m| m["command"] == "sleep").expect("the timer told there");
        assert_eq!(there["at_ms"].as_u64(), Some(1_900_000_000_000));
        let here: Vec<serde_json::Value> = told(&mut phone);
        let cleared = here.iter().position(|m| m["command"] == "sleep").expect("cleared here");
        assert!(here[cleared]["at_ms"].is_null() && here[cleared].get("end_of_track").is_none());
        assert!(here.iter().position(|m| m["command"] == "stop").is_some_and(|s| s > cleared), "before its stop");
    }

    #[tokio::test]
    async fn followers_and_requests_go_with_the_music() {
        use super::super::queue_requests::Asker;
        let p = play_on().await;
        let mut players = owned(&p, &[("Ann phone", "ann"), ("Salon", "ann"), ("Bob phone", "bob"), ("Carl phone", "carl")]);
        p.entries().get_mut("Salon").unwrap().shared = true;
        leading(&p, "Ann phone", &["tr-1", "tr-2"], 30_000).await;
        let ann = FollowTarget { user: "ann".into(), player: "Ann phone".into() };
        p.follow("bob", "Bob phone", ann.clone(), false, true).unwrap();
        // Carl follows from away: Ann's phone is no shared device, so that may be.
        p.follow("carl", "Carl phone", ann.clone(), true, true).unwrap();
        let r = p.ask_for(Asker::User("bob".into()), "Ann phone", "ann", track("tr-9"), "next", None, false, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        for c in players.iter_mut() {
            told(c);
        }

        p.command("Ann phone", Command::Handover { to: "Salon".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        // Bob follows the Salon now, put in line at once where the music is.
        assert_eq!(p.following_of("Bob phone"), Some(FollowTarget { user: "ann".into(), player: "Salon".into() }));
        let play = last_play(&mut players[2]).expect("put in line with the Salon");
        assert_eq!(play["tracks"][0]["id"], "tr-1");
        let at = play["position_ms"].as_u64().unwrap();
        assert!((30_000..31_000).contains(&at), "where the music is: {at}");
        assert_eq!(p.get("Salon", &cratarr_core::serve::who::Acting::Cratarr).unwrap().followers, ["bob"]);
        // Carl, away, may not follow a shared device: no longer following, and told.
        assert_eq!(p.following_of("Carl phone"), None);
        let notices: Vec<String> = told(&mut players[3]).into_iter().filter(|m| m["command"] == "notice").map(|m| m["text"].as_str().unwrap().to_string()).collect();
        assert_eq!(notices, ["ann's music moved to Salon"]);
        // The request waits on the Salon, for Ann.
        assert_eq!(p.requests.get(&r.id).map(|q| q.player).as_deref(), Some("Salon"));
        assert_eq!(p.requests.waiting_for("ann", Some("Salon")).len(), 1);
        assert_eq!(p.get("Salon", &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_requests, 1);
    }

    #[tokio::test]
    async fn a_follower_handing_its_music_over_follows_on_there() {
        let p = play_on().await;
        let mut players = owned(&p, &[("Ann phone", "ann"), ("Bob phone", "bob"), ("Bob tablet", "bob")]);
        leading(&p, "Ann phone", &["tr-1"], 10_000).await;
        let ann = FollowTarget { user: "ann".into(), player: "Ann phone".into() };
        p.follow("bob", "Bob phone", ann.clone(), false, true).unwrap();
        told(&mut players[2]);
        p.command("Bob phone", Command::Handover { to: "Bob tablet".into() }, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(p.following_of("Bob tablet"), Some(ann));
        assert_eq!(p.following_of("Bob phone"), None);
        let play = last_play(&mut players[2]).expect("in line with Ann");
        assert_eq!(play["tracks"][0]["id"], "tr-1");
        assert!(play["position_ms"].as_u64().unwrap() >= 10_000);
        assert_eq!(p.get("Ann phone", &cratarr_core::serve::who::Acting::Cratarr).unwrap().followers, ["bob"]);
    }

    /// Signing in on, with ann and bob, ann's Kitchen and bob's Den connected (A3 (a), A4.1).
    async fn two_accounts_players() -> (Arc<PlayOn>, Vec<Commands>) {
        let p = play_on().await;
        let served = p.lib.served().expect("its server");
        served.users.create("ann", "a-test-password", true).unwrap();
        served.users.create("bob", "a-test-password", false).unwrap();
        served.sessions.set_required(true).unwrap();
        assert!(served.sign_in_required());
        let held = vec![p.connect("Kitchen", &cratarr_core::serve::who::Acting::Cratarr).unwrap(), p.connect("Den", &cratarr_core::serve::who::Acting::Cratarr).unwrap()];
        p.own("Kitchen", "ann");
        p.own("Den", "bob");
        (p, held)
    }

    fn names(listed: Vec<PlayerView>) -> Vec<String> {
        listed.into_iter().map(|v| v.name).collect()
    }

    /// A3 (a), 0.19's changes: a pass of Cratarr's own reads the players as Cratarr, and lists every account's, never none (an
    /// account's "none" read as nobody's). Passed when written; a guard against falling back.
    #[tokio::test]
    async fn cratarrs_own_sweep_lists_every_accounts_players() {
        let (p, _held) = two_accounts_players().await;
        assert_eq!(names(p.list(&cratarr_core::serve::who::Acting::Cratarr)), ["Den", "Kitchen"]);
    }

    /// A4.1, 0.19's changes: bob's request spawns a task that lists the players; it lists, and may claim, bob's alone, never
    /// ann's. Passed when written; a guard against falling back.
    #[tokio::test]
    async fn a_spawned_listing_for_bob_lists_bobs_players_alone() {
        let (p, _held) = two_accounts_players().await;
        let bob = cratarr_core::serve::who::Acting::Account { account: AccountId::from_raw("bob"), admin: false, scope: cratarr_core::serve::who::Scope::Full, home: true };
        let (on, asks) = (p.clone(), bob.clone());
        let listed = cratarr_core::run::spawn(async move { on.list(&asks) }).await.unwrap();
        assert_eq!(names(listed), ["Den"]);
        assert!(matches!(p.report("Kitchen", Report::default(), &bob), Err(ToggleError::NameTaken(_))), "ann's player is not his to claim");
        assert!(p.report("Den", Report::default(), &bob).is_ok(), "his own is");
    }
}
