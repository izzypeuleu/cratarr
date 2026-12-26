//! A device answering for itself, for the app (PREVIEW2's D18 to D20): `index::device` through UniFFI, so a crate, a Sounds like and a
//! pick are the page's answer with no page open, and what a player decides of its queue, as `radio` says it. Kotlin decides nothing
//! here: it hands in what it keeps and does what it is told.

use std::sync::{Arc, Mutex};

use cratarr_rules::index::device::Device;
use cratarr_rules::index::{Index, Marks, Sounds};
use cratarr_rules::radio::{self, KeptTrack, Queued};
use cratarr_rules::{Lane, Rng};

/// What the app asks of what it keeps, held in memory for as long as it asks: see `DeviceAnswers.kt`.
#[derive(uniffi::Object)]
pub struct RulesDevice(Mutex<Device>);

#[uniffi::export]
impl RulesDevice {
    /// What is asked, as JSON (`Device::ask`): the answer as JSON, none where it has none.
    pub fn ask(&self, asked: String) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).ask(&asked)
    }
}

/// A device over what is kept; none where the index cannot be read. Sounds and an account's own are read if they can be: without them
/// it answers what it can.
#[uniffi::export]
pub fn device_open(index: Vec<u8>, sounds: Option<Vec<u8>>, own: Option<Vec<u8>>) -> Option<Arc<RulesDevice>> {
    let index = Index::load(&index).ok()?;
    let sounds = sounds.and_then(|bytes| Sounds::load(&bytes).ok());
    let marks = own.and_then(|bytes| Marks::load(&bytes).ok()).unwrap_or_default();
    Some(Arc::new(RulesDevice(Mutex::new(Device::new(index, sounds.as_ref(), &marks)))))
}

/// Which lane a queue's track lies in: Play next's and Add to queue's each their own (SCENARIOS-PB).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum QueueLane {
    Own,
    Next,
    Last,
    Radio,
    Autoplay,
}

impl From<QueueLane> for Lane {
    fn from(lane: QueueLane) -> Self {
        match lane {
            QueueLane::Own => Self::Own,
            QueueLane::Next => Self::Next,
            QueueLane::Last => Self::Last,
            QueueLane::Radio => Self::Radio,
            QueueLane::Autoplay => Self::Autoplay,
        }
    }
}

/// A track of a queue, as repeat all reads it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct QueueTrack {
    pub key: String,
    pub place: Option<u32>,
    pub lane: QueueLane,
}

/// A track kept on the device.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct KeptPick {
    pub key: String,
    pub artist: Option<String>,
}

/// How many tracks Autoplay appends.
#[uniffi::export]
pub fn autoplay_batch() -> u32 {
    radio::AUTOPLAY_BATCH as u32
}

/// Whether Autoplay asks now.
#[uniffi::export]
pub fn autoplay_due(count: u32, playing: u32) -> bool {
    radio::autoplay_due(count as usize, playing as usize)
}

/// Where Radio's inserts go for the track at `playing`; none where they would not.
#[uniffi::export]
pub fn radio_place(lanes: Vec<QueueLane>, playing: u32) -> Option<u32> {
    let lanes: Vec<Lane> = lanes.into_iter().map(Into::into).collect();
    radio::radio_place(&lanes, playing as usize).map(|at| at as u32)
}

/// Where a track tapped in the queue plays (`rules::jump_place`): `current` the playing track's place, below 0 when none,
/// the queue's length when it ended. None for a played one, or any in a queue that ended: it plays again as a new entry,
/// as [`play_queued`] arranges it (the queue's past only grows, SCENARIOS-PB PB.14).
#[uniffi::export]
pub fn jump_place(current: i32, target: u32, len: u32) -> Option<u32> {
    cratarr_rules::jump_place(usize::try_from(current).ok(), target as usize, len as usize).map(|at| at as u32)
}

/// Where the tracks after the playing one start (`rules::upcoming_start`): right after it, or the whole queue when
/// nothing plays (below 0). A clear keeps the queue up to there.
#[uniffi::export]
pub fn upcoming_start(current: i32, len: u32) -> u32 {
    cratarr_rules::upcoming_start(usize::try_from(current).ok(), len as usize) as u32
}

/// The queue a Play now makes, as places: each a place in the queue or, from its length on, the track played again;
/// `at` the one that starts.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct QueuePlay {
    pub order: Vec<u32>,
    pub at: u32,
}

/// A row's Play now of a track already in the queue, or a played one tapped (`rules::play_queued`, SCENARIOS-PB PB.11):
/// `matches` its places (the same source and id), `current` as [`jump_place`]'s. None with nothing playing or no match.
#[uniffi::export]
pub fn play_queued(lanes: Vec<QueueLane>, current: i32, matches: Vec<u32>) -> Option<QueuePlay> {
    let lanes: Vec<Lane> = lanes.into_iter().map(Into::into).collect();
    let matches: Vec<usize> = matches.into_iter().map(|m| m as usize).collect();
    let made = cratarr_rules::play_queued(&lanes, usize::try_from(current).ok(), &matches, cratarr_rules::QUEUE_MOST)?;
    Some(QueuePlay { order: made.order.into_iter().map(|p| p.from as u32).collect(), at: made.at as u32 })
}

/// A Play that replaces the queue (`rules::play_replace`, SCENARIOS-PB): the new queue as places, each a place in `lanes`
/// or, from its length on, one of the `added` tracks played. Those from `start` on, the first starting; the tracks added by
/// hand still to come kept with `keep`, each in its place (where no sheet can show, PB.10). `current` the playing track's
/// place, below 0 when none.
#[uniffi::export]
pub fn play_replace(lanes: Vec<QueueLane>, current: i32, added: u32, start: u32, keep: bool) -> Vec<u32> {
    let lanes: Vec<Lane> = lanes.into_iter().map(Into::into).collect();
    let made = cratarr_rules::play_replace(&lanes, usize::try_from(current).ok(), added as usize, start as usize, keep, cratarr_rules::QUEUE_MOST);
    made.order.into_iter().map(|p| p.from as u32).collect()
}

/// The next round of repeat all, as places in `queue`; none while the track at `playing` is not the last.
#[uniffi::export]
pub fn next_round(queue: Vec<QueueTrack>, playing: u32, shuffled: bool, draw: u64) -> Vec<u32> {
    let queue: Vec<Queued> = queue.into_iter().map(|t| Queued { key: t.key, place: t.place, lane: t.lane.into() }).collect();
    radio::next_round(&queue, playing as usize, shuffled, &mut Rng::seeded(draw)).into_iter().map(|i| i as u32).collect()
}

/// What comes next with no index on the device, as places in `kept`.
#[uniffi::export]
pub fn picks_from_kept(kept: Vec<KeptPick>, queued: Vec<String>, artists: Vec<String>, any: bool, count: u32, draw: u64) -> Vec<u32> {
    let kept: Vec<KeptTrack> = kept.into_iter().map(|t| KeptTrack { key: t.key, artist: t.artist }).collect();
    radio::from_kept(&kept, &queued, &artists, any, count as usize, &mut Rng::seeded(draw)).into_iter().map(|i| i as u32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: &[u8] = include_bytes!("../../rules/tests/vectors/index/whole.bin");
    const SOUNDS: &[u8] = include_bytes!("../../rules/tests/vectors/index/sounds.bin");

    #[test]
    fn a_device_opens_on_what_is_kept_and_on_nothing_else() {
        assert!(device_open(WHOLE.to_vec(), Some(SOUNDS.to_vec()), None).is_some());
        assert!(device_open(WHOLE.to_vec(), Some(vec![1, 2, 3]), Some(vec![4])).is_some(), "without what cannot be read");
        assert!(device_open(vec![1, 2, 3], None, None).is_none(), "no index, nothing to answer from");
    }

    #[test]
    fn what_is_asked_goes_through_as_it_is() {
        let device = device_open(WHOLE.to_vec(), None, None).unwrap();
        assert_eq!(device.ask(r#"{"ask":"rows","id":"genre:none","offset":0,"limit":1,"now":1}"#.to_string()).map(|a| a.contains("\"total\":0")), Some(true));
        assert_eq!(device.ask("not json".to_string()), None);
    }

    #[test]
    fn a_queue_goes_by_the_rules_crates_word() {
        assert!(autoplay_due(3, 0));
        assert!(!autoplay_due(4, 0));
        assert_eq!(autoplay_batch(), 5);
        assert_eq!(radio_place(vec![QueueLane::Own, QueueLane::Next, QueueLane::Own], 0), Some(2));
        assert_eq!(radio_place(vec![QueueLane::Own, QueueLane::Radio], 0), None);
        // A Play from Android replaces the queue, keeping what was added by hand, each in its place (SCENARIOS-PB PB.10):
        // Play next's right after the first track played, Add to queue's after the rest.
        let added = vec![QueueLane::Own, QueueLane::Next, QueueLane::Own, QueueLane::Last];
        assert_eq!(play_replace(added.clone(), 0, 2, 0, true), [4, 1, 5, 3]);
        assert_eq!(play_replace(added, 0, 2, 0, false), [4, 5]);
        let at_the_end = vec![QueueLane::Own, QueueLane::Next, QueueLane::Last];
        assert_eq!(play_replace(at_the_end, 0, 3, 0, true), [3, 1, 4, 5, 2], "the album's last track: X, then Y after the album");
        assert_eq!(play_replace(vec![QueueLane::Own, QueueLane::Next], -1, 3, 1, true), [3, 4], "nothing playing: the tracks alone");
        let queue = vec![QueueTrack { key: "b".into(), place: Some(1), lane: QueueLane::Own }, QueueTrack { key: "a".into(), place: Some(0), lane: QueueLane::Own }];
        assert_eq!(next_round(queue, 1, false, 1), [1, 0]);
        let kept = vec![KeptPick { key: "a".into(), artist: Some("X".into()) }, KeptPick { key: "b".into(), artist: Some("Y".into()) }];
        assert_eq!(picks_from_kept(kept, vec!["a".into()], vec![], false, 5, 1), [1]);
    }

    #[test]
    fn the_queues_past_only_grows_through_the_bridge() {
        // SCENARIOS-PB PB.11, PB.14 (the owner, 2026-12-18): a played entry, or any in a queue that ended, has no place to
        // jump to; the app plays it again as a new entry, as play_queued arranges it.
        assert_eq!(jump_place(2, 0, 5), None, "a played entry");
        assert_eq!(jump_place(2, 2, 5), Some(2), "the playing one restarts in place");
        assert_eq!(jump_place(2, 4, 5), Some(3), "a later one moves to right after the playing one");
        assert_eq!(jump_place(5, 4, 5), None, "a queue that ended");
        let own = vec![QueueLane::Own; 5];
        assert_eq!(play_queued(own.clone(), 1, vec![3]), Some(QueuePlay { order: vec![0, 1, 3, 4], at: 2 }), "ahead: what lay between goes");
        assert_eq!(play_queued(own.clone(), 2, vec![0]), Some(QueuePlay { order: vec![0, 1, 2, 5, 3, 4], at: 3 }), "played: a new entry after the playing one");
        assert_eq!(play_queued(own.clone(), 5, vec![1]), Some(QueuePlay { order: vec![0, 1, 2, 3, 4, 5], at: 5 }), "ended: after all it played");
        assert_eq!(play_queued(own.clone(), 2, vec![2]), Some(QueuePlay { order: vec![0, 1, 2, 3, 4], at: 2 }), "the playing one restarts");
        assert_eq!(play_queued(own.clone(), 2, vec![]), None, "not queued: as play now");
        assert_eq!(play_queued(own, -1, vec![1]), None, "nothing playing");
    }
}
