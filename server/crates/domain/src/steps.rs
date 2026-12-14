//! A change that crosses a boundary (SE1b, SCENARIOS-S3: two stores, a store and files, a store and an outside service) as its
//! steps: planned with its intent, each done once and in order, then the change done. What a step's state is, which of a change's
//! steps runs now, when a failed one is tried again, and when it is stuck. Pure: the journal keeps the rows (`change_steps`), the
//! start's settling runs them (`Commands::settle`), Health shows the stuck ones.
//!
//! The owner 2026-12-01 (question tool): one ledger (the journal's `entries`); outside steps safe twice by nature;
//! store steps exactly once by a receipt (`db::Store::write_step`); steps in a table of their own; at start, resume, Health showing
//! what is stuck; per object, in order.

use serde::{Deserialize, Serialize};

use crate::can::{Decision, Viewer};
use crate::change::{Change, ChangeId, Facts, UndoState, undoer};

/// What a step changes, so its resume knows how it is made safe: a store's (exactly once, its receipt), files (0092's plan and
/// apply, checked before it acts), an outside service's (safe twice by nature).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Store,
    Files,
    Outside,
}

impl StepKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Store => "store",
            Self::Files => "files",
            Self::Outside => "outside",
        }
    }

    pub fn of(name: &str) -> Option<Self> {
        [Self::Store, Self::Files, Self::Outside].into_iter().find(|k| k.name() == name)
    }
}

/// A step as its change plans it: what it changes, in words (Health says it), and what its runner needs (JSON, its kind's own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub kind: StepKind,
    pub what: String,
    pub data: String,
}

/// A step's state as kept. Undo's outcomes are among them: an undone step, and one that can't be undone, with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Pending,
    Done,
    Undone,
    NotUndone(String),
    /// Never run: its change was dropped by a person first (Health's Drop).
    Dropped,
}

impl State {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Done => "done",
            Self::Undone => "undone",
            Self::NotUndone(_) => "not_undone",
            Self::Dropped => "dropped",
        }
    }
}

/// A step as the decision reads it: its place in its change, its state, how often it was tried, and when it is due again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub place: u32,
    pub state: State,
    pub tries: u32,
    /// Epoch seconds; 0: due at once.
    pub next_at: i64,
}

/// From this many failed tries a step is stuck: Health shows it with its change and its cause, a person may retry it or drop its
/// change. It is still tried, backing off, so a service that comes back settles it.
pub const TRIES_MOST: u32 = 5;

/// The first wait after a failed try, doubling with each, never more than `WAIT_MOST`.
pub const WAIT_FIRST_SECS: i64 = 60;
pub const WAIT_MOST_SECS: i64 = 6 * 3600;

/// What a change's steps do now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// This step runs now.
    Run(u32),
    /// Not yet: its step is due again then (epoch seconds).
    Until(i64),
    /// Not yet: an older change of the same object is unsettled (per object, in order).
    Behind(ChangeId),
    /// Every step done: the change is done.
    Done,
}

/// A change's next step at `now`: none while an older change of its object is unsettled (`older`); else its first step not done,
/// if its try is due. A step undone or not undone is past (its Undo said it), and one dropped (never run).
pub fn next(steps: &[Row], older: Option<ChangeId>, now: i64) -> Next {
    if let Some(o) = older {
        return Next::Behind(o);
    }
    let mut ordered: Vec<&Row> = steps.iter().collect();
    ordered.sort_by_key(|s| s.place);
    match ordered.into_iter().find(|s| s.state == State::Pending) {
        None => Next::Done,
        Some(s) if s.next_at > now => Next::Until(s.next_at),
        Some(s) => Next::Run(s.place),
    }
}

/// When a step that failed its `tries`-th try (1 the first) is tried again, from `now`.
pub fn again_at(tries: u32, now: i64) -> i64 {
    let doublings = tries.saturating_sub(1).min(30);
    now + WAIT_FIRST_SECS.saturating_mul(1_i64 << doublings).min(WAIT_MOST_SECS)
}

/// Whether a step is stuck after `tries` failed tries (Health shows it): one pending of a change being applied, or one done of a
/// change being dropped (`undoing`: its undo's tries, counted afresh from the drop).
pub fn stuck(state: &State, tries: u32, undoing: bool) -> bool {
    tries >= TRIES_MOST && *state == if undoing { State::Done } else { State::Pending }
}

/// The change an unsettled change waits behind: the oldest other unsettled change of the same object, older than it (ids grow).
pub fn behind(change: ChangeId, object: &str, unsettled: &[(ChangeId, String)]) -> Option<ChangeId> {
    unsettled.iter().filter(|(id, o)| *id < change && o == object).map(|(id, _)| *id).min()
}

/// A dropped change's next step to undo at `now` (SCENARIOS-S3: "drop undoes the change's done steps"): none while an older change
/// of its object is unsettled (`older`); else its last step done, by place (the reverse of their order), if its try is due; none
/// done any more: its drop is over.
pub fn undo_next(steps: &[Row], older: Option<ChangeId>, now: i64) -> Next {
    if let Some(o) = older {
        return Next::Behind(o);
    }
    match steps.iter().filter(|s| s.state == State::Done).max_by_key(|s| s.place) {
        None => Next::Done,
        Some(s) if s.next_at > now => Next::Until(s.next_at),
        Some(s) => Next::Run(s.place),
    }
}

/// The receipt place of a step's undo (`db::Store::write_step`): its own, apart from its step's (an undo written once too).
pub fn undo_place(place: u32) -> i64 {
    -1 - i64::from(place)
}

/// A person's hand in a stuck change (Health's tools): its stuck step tried again now, or the change dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Retry,
    Drop,
}

/// Why a hand is refused, with its status and words (CN1: no refusal without words).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// 403: Undo's rule, or its kind's right no longer held.
    NotYours,
    /// 409: applied, undone, or not there.
    Settled,
    /// 409: nothing stuck; its steps go by themselves.
    Going,
    /// 409: dropped already (its done steps being undone).
    Dropping,
}

impl Refused {
    pub fn status(self) -> u16 {
        match self {
            Self::NotYours => 403,
            Self::Settled | Self::Going | Self::Dropping => 409,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Self::NotYours => "That change isn't yours.",
            Self::Settled => "That change is settled.",
            Self::Going => "It isn't stuck; it is still being tried.",
            Self::Dropping => "It is being dropped already.",
        }
    }
}

/// Whether `v` may take `hand` in `c` (SE1b, the owner 12-02: a stuck step shown in Health for a person to retry it or drop its
/// change): Undo's rule and its kind's right held now first (a 403, as `may_undo`'s); then a change still being taken on with a
/// step stuck (`stuck`). A dropped change may only have its stuck undo tried again.
pub fn may_take(v: &Viewer, c: &Change, f: &Facts, stuck: bool, hand: Hand) -> Result<(), Refused> {
    undoer(v, c.who.as_deref(), c.kind.scope(), f.controls).map_err(|_| Refused::NotYours)?;
    if let Decision::Deny(_) = f.right {
        return Err(Refused::NotYours);
    }
    match (&c.state, hand) {
        (UndoState::Undoing { .. }, Hand::Drop) => Err(Refused::Dropping),
        (UndoState::Running | UndoState::Undoing { .. }, _) if stuck => Ok(()),
        (UndoState::Running | UndoState::Undoing { .. }, _) => Err(Refused::Going),
        _ => Err(Refused::Settled),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(place: u32, state: State, tries: u32, next_at: i64) -> Row {
        Row { place, state, tries, next_at }
    }

    /// The vectors: which step runs, when it waits, when it is done.
    #[test]
    fn the_next_step_is_the_first_not_done_when_due_and_not_behind_an_older_change() {
        let now = 1_000;
        let cases: Vec<(&str, Vec<Row>, Option<ChangeId>, Next)> = vec![
            ("none planned: done", vec![], None, Next::Done),
            ("every one done: done", vec![row(0, State::Done, 1, 0), row(1, State::Done, 0, 0)], None, Next::Done),
            ("the first pending runs", vec![row(0, State::Done, 0, 0), row(1, State::Pending, 0, 0), row(2, State::Pending, 0, 0)], None, Next::Run(1)),
            ("by place, not by the rows' order", vec![row(2, State::Pending, 0, 0), row(1, State::Pending, 0, 0)], None, Next::Run(1)),
            ("a failed one not yet due waits", vec![row(0, State::Pending, 2, 1_100)], None, Next::Until(1_100)),
            ("a failed one due runs", vec![row(0, State::Pending, 2, 1_000)], None, Next::Run(0)),
            ("an undone step is past", vec![row(0, State::Undone, 0, 0), row(1, State::Pending, 0, 0)], None, Next::Run(1)),
            ("not undone, with why, is past", vec![row(0, State::NotUndone("a scrobble stays".into()), 0, 0)], None, Next::Done),
            ("a dropped step is past", vec![row(0, State::Dropped, 0, 0)], None, Next::Done),
            ("behind an older change of its object", vec![row(0, State::Pending, 0, 0)], Some(ChangeId(3)), Next::Behind(ChangeId(3))),
        ];
        for (why, steps, older, want) in cases {
            assert_eq!(next(&steps, older, now), want, "{why}");
        }
    }

    #[test]
    fn a_failed_step_waits_doubling_to_its_most_and_is_stuck_from_its_fifth_try() {
        assert_eq!(again_at(1, 0), 60, "a minute after the first");
        assert_eq!(again_at(2, 0), 120);
        assert_eq!(again_at(5, 0), 960);
        assert_eq!(again_at(20, 0), WAIT_MOST_SECS, "never more than six hours");
        assert_eq!(again_at(u32::MAX, 0), WAIT_MOST_SECS, "nor overflowing");
        assert!(!stuck(&State::Pending, 4, false));
        assert!(stuck(&State::Pending, 5, false), "the fifth failed try: Health shows it");
        assert!(!stuck(&State::Done, 9, false), "a done step of a change being applied is never stuck");
        assert!(stuck(&State::Done, 5, true), "its undo's fifth failed try, its change dropped");
        assert!(!stuck(&State::Pending, 9, true) && !stuck(&State::Dropped, 9, true), "a step never run has nothing to undo");
    }

    #[test]
    fn a_change_waits_behind_the_oldest_older_unsettled_change_of_its_object() {
        let unsettled = vec![(ChangeId(2), "request:7".to_string()), (ChangeId(5), "request:7".to_string()), (ChangeId(3), "playlist:a".to_string())];
        assert_eq!(behind(ChangeId(6), "request:7", &unsettled), Some(ChangeId(2)), "the oldest of its object");
        assert_eq!(behind(ChangeId(2), "request:7", &unsettled), None, "the oldest waits for none");
        assert_eq!(behind(ChangeId(6), "playlist:b", &unsettled), None, "another object's changes keep none waiting");
    }

    /// The vectors of a drop: its done steps undone last first, when due, behind an older change of its object as its steps are.
    #[test]
    fn a_dropped_changes_done_steps_are_undone_last_first_when_due() {
        let now = 1_000;
        let cases: Vec<(&str, Vec<Row>, Option<ChangeId>, Next)> = vec![
            ("nothing done: its drop is over", vec![row(0, State::Dropped, 3, 0)], None, Next::Done),
            ("the last done first", vec![row(0, State::Done, 0, 0), row(1, State::Done, 0, 0), row(2, State::Dropped, 5, 0)], None, Next::Run(1)),
            ("then the one before", vec![row(0, State::Done, 0, 0), row(1, State::Undone, 0, 0)], None, Next::Run(0)),
            ("not undone, with why, is past", vec![row(0, State::NotUndone("a scrobble stays".into()), 0, 0)], None, Next::Done),
            ("a failed undo not yet due waits", vec![row(0, State::Done, 2, 1_100)], None, Next::Until(1_100)),
            ("behind an older change of its object", vec![row(0, State::Done, 0, 0)], Some(ChangeId(3)), Next::Behind(ChangeId(3))),
        ];
        for (why, steps, older, want) in cases {
            assert_eq!(undo_next(&steps, older, now), want, "{why}");
        }
        assert_eq!((undo_place(0), undo_place(3)), (-1, -4), "an undo's receipt apart from its step's");
    }

    /// Who may take a hand in a stuck change, and when (the owner 12-02): Undo's rule and right first; then stuck, still taken on.
    #[test]
    fn a_hand_in_a_change_is_undos_rule_then_a_stuck_change_still_taken_on() {
        use crate::can::{May, Why, said};
        use crate::change::ChangeKind;
        let root = Viewer::new("root", true, None, May::default(), None);
        let alice = Viewer::new("alice", false, None, May::default(), None);
        let change = |who: Option<&str>, state: UndoState| Change {
            id: ChangeId(7),
            kind: ChangeKind::TestPicture,
            who: who.map(str::to_string),
            at: 0,
            object: "request:7".into(),
            name: "a request taken back".into(),
            data: "{}".into(),
            steps: Vec::new(),
            state,
            key: None,
            rev: None,
        };
        let allow = Facts { now: 0, trash_days: 14, right: Decision::Allow, controls: false };
        let deny = Facts { now: 0, trash_days: 14, right: Decision::Deny(Why::Right(said::PLAYLISTS)), controls: false };
        let dropping = || UndoState::Undoing { by: Some("root".into()) };
        let cases: Vec<(&str, &Viewer, Change, &Facts, bool, Hand, Result<(), Refused>)> = vec![
            ("stuck: tried again", &root, change(None, UndoState::Running), &allow, true, Hand::Retry, Ok(())),
            ("stuck: dropped", &root, change(None, UndoState::Running), &allow, true, Hand::Drop, Ok(())),
            ("its maker may", &alice, change(Some("alice"), UndoState::Running), &allow, true, Hand::Drop, Ok(())),
            ("not theirs", &alice, change(None, UndoState::Running), &allow, true, Hand::Drop, Err(Refused::NotYours)),
            ("the right gone", &root, change(None, UndoState::Running), &deny, true, Hand::Retry, Err(Refused::NotYours)),
            ("not stuck: it goes by itself", &root, change(None, UndoState::Running), &allow, false, Hand::Retry, Err(Refused::Going)),
            ("a dropped one's undo tried again", &root, change(None, dropping()), &allow, true, Hand::Retry, Ok(())),
            ("dropped once", &root, change(None, dropping()), &allow, true, Hand::Drop, Err(Refused::Dropping)),
            ("applied", &root, change(None, UndoState::Open), &allow, true, Hand::Retry, Err(Refused::Settled)),
        ];
        for (why, v, c, f, stuck, hand, want) in cases {
            assert_eq!(may_take(v, &c, f, stuck, hand), want, "{why}");
        }
        assert_eq!((Refused::NotYours.status(), Refused::Going.status()), (403, 409));
    }
}
