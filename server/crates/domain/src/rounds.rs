//! The runner's rounds, decided where a moved loop needs a decision of its own (SCENARIOS-RN2 RN2.1; the owner's "a pure core",
//! 2026-11-22): whether a round has anything to do now. Pure: no clock, the time is handed in. A round with nothing due begins no job
//! (M2), so each answer here is what Activity shows or not.

/// Whether a read owed since `owed` (epoch s; none: nothing owed) is due at `now`, once it has settled `settle` seconds: the servers'
/// albums read a minute after an album action, whatever came meanwhile in that one read.
pub fn settled(owed: Option<i64>, now: i64, settle: i64) -> bool {
    owed.is_some_and(|at| now - at >= settle)
}

/// A player as the players' watch looks at it (`PlayOn`'s leases): whether it was online at the last look and is now, whether it
/// leads a group, follows another, and how long since it was last heard from (seconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Player {
    pub was_online: Option<bool>,
    pub online: bool,
    pub in_group: bool,
    pub following_lost: bool,
    pub quiet_secs: u64,
}

/// Whether the players' watch has anything to do at its look (RN2.1): a player whose being online changed since the last look (one
/// gone quiet among them), one in a group gone quiet past its `lease`, or one whose following is lost. None of these: no round.
pub fn players_due(players: &[Player], lease: u64) -> bool {
    players.iter().any(|p| p.was_online.is_some_and(|w| w != p.online) || (p.in_group && p.quiet_secs >= lease) || p.following_lost)
}

/// Whether a player that was waiting for its moved album gives up at `now` (decision 0013's carry-on): past `wait` seconds since the
/// move. Before then it is looked at again.
pub fn carry_on_gives_up(started: f64, now: f64, wait: f64) -> bool {
    now - started > wait
}

/// What the requests' round looks at (X1): whether Lidarr is set, when it was last asked whether it can be reached (epoch s) and how
/// often it is, and whether any request is pending, approved, or cancelled with its stop still owed to Lidarr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Requests {
    pub lidarr: bool,
    pub asked_at: i64,
    pub ask_every: i64,
    pub pending: bool,
    pub approved: bool,
    pub stops_owed: bool,
}

/// Whether the requests' round has anything to do at `now` (RN2.1): Lidarr's reach due its ask, or a request pending (it goes ahead),
/// approved (handed over, copied, delivered, out now), or a stop owed. None of these: no round.
pub fn requests_due(r: &Requests, now: i64) -> bool {
    (r.lidarr && now - r.asked_at >= r.ask_every) || r.pending || r.approved || r.stops_owed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RN2.1: an owed read is due once it has settled, not before; nothing owed is never due.
    #[test]
    fn an_owed_read_is_due_once_settled() {
        let cases: [(Option<i64>, i64, bool, &str); 5] = [
            (None, 1_000, false, "nothing owed"),
            (Some(1_000), 1_000, false, "owed now: not yet"),
            (Some(1_000), 1_059, false, "a second short"),
            (Some(1_000), 1_060, true, "settled a minute"),
            (Some(1_000), 9_000, true, "long owed"),
        ];
        for (owed, now, due, why) in cases {
            assert_eq!(settled(owed, now, 60), due, "{why}");
        }
    }

    /// RN2.1: the players' watch has a round only where a player's being online changed, a group's player went quiet past its lease,
    /// or a following was lost; a quiet look begins nothing.
    #[test]
    fn the_players_watch_has_a_round_only_where_something_changed() {
        let p = |was_online: Option<bool>, online: bool, in_group: bool, following_lost: bool, quiet_secs: u64| Player { was_online, online, in_group, following_lost, quiet_secs };
        let cases: [(&[Player], bool, &str); 8] = [
            (&[], false, "no players"),
            (&[p(Some(true), true, false, false, 10)], false, "online as before"),
            (&[p(Some(false), false, false, false, 900)], false, "offline as before"),
            (&[p(None, true, false, false, 0)], false, "new since the last look: nothing to compare"),
            (&[p(Some(true), false, false, false, 80)], true, "gone quiet"),
            (&[p(Some(false), true, false, false, 0)], true, "back"),
            (&[p(Some(true), true, true, false, 75)], true, "in a group, quiet past its lease"),
            (&[p(Some(true), true, false, true, 5)], true, "its following lost"),
        ];
        for (players, due, why) in cases {
            assert_eq!(players_due(players, 75), due, "{why}");
        }
    }

    /// RN2.1: the requests' round has work only where Lidarr's reach is due its ask, or a request waits on the round.
    #[test]
    fn the_requests_round_is_due_only_with_work() {
        let quiet = Requests { lidarr: true, asked_at: 1_000, ask_every: 300, pending: false, approved: false, stops_owed: false };
        let cases: [(Requests, i64, bool, &str); 7] = [
            (quiet, 1_100, false, "Lidarr asked lately, nothing open"),
            (quiet, 1_300, true, "Lidarr's reach due its ask"),
            (Requests { lidarr: false, ..quiet }, 9_000, false, "no Lidarr, nothing open"),
            (Requests { pending: true, ..quiet }, 1_100, true, "a request pending"),
            (Requests { approved: true, ..quiet }, 1_100, true, "a request approved"),
            (Requests { stops_owed: true, ..quiet }, 1_100, true, "a stop owed"),
            (Requests { lidarr: false, asked_at: 0, ..quiet }, 1_100, false, "never asked, but no Lidarr"),
        ];
        for (r, now, due, why) in cases {
            assert_eq!(requests_due(&r, now), due, "{why}");
        }
    }

    /// Decision 0013: carry-on gives up past its wait, not at it.
    #[test]
    fn carry_on_gives_up_past_its_wait() {
        for (now, gives_up) in [(100.0, false), (280.0, false), (280.5, true), (1_000.0, true)] {
            assert_eq!(carry_on_gives_up(100.0, now, 180.0), gives_up, "at {now}");
        }
    }
}
