//! Background reads within limits (SCENARIOS-AN1; the owner, 2026-11-25: "4 MB/s for background reads"). On 11-25 production's
//! background reads froze the whole NAS for 16 minutes: the analysis pass rested by its CPU time alone, and the library's reads were not
//! paced at all. Every background read of the music volume (the library's tag reads, the analysis pass, Soulseek's and the intake's
//! checks) now goes through one pace and one byte budget, shared; a person's own request (Play, an analysis asked for) is never paced.
//!
//! Two decisions, pure: no clock, no file, no memory read. What the shell measured is handed in.
//! - [`next`] (AN1.3): when the next background item may start, after the last one's bytes and time, and what holds it now.
//! - [`room`] (AN1.1): whether a work fits in the container now, waits, or never fits there at all.
//!
//! And the works' own peaks (AN1.2, [`need_mb`]): each decoding work's measured figure for its file, never one flat figure.

/// A megabyte, as the budget counts it (decimal: 4 MB/s is 4,000,000 bytes a second).
pub const MB: u64 = 1_000_000;

/// How background reads are paced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    /// The byte budget: bytes a second over any run.
    pub budget: u64,
    /// The CPU's share: an item's time this many times over before the next starts.
    pub rest: u32,
    /// The least pause after any item, a copy that read nothing included (ms).
    pub gap_ms: u64,
    /// A request unanswered past this holds the next item (ms): the API's own `SLOW_MS`.
    pub slow_ms: u64,
    /// A hold with no time of its own (a request waiting, no room) is looked at again after this (ms).
    pub look_ms: u64,
}

/// The owner's (2026-11-25 ~21:45, Q-AN1-4): 4 MB/s, rest 3, a 2 s gap, 1 s for a waiting request, 5 s between looks.
pub const BACKGROUND: Pace = Pace { budget: 4 * MB, rest: 3, gap_ms: 2_000, slow_ms: 1_000, look_ms: 5_000 };

/// The last background item, as its reader counted it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Last {
    /// The bytes it actually read, counted at the reader (never the catalogue's size column).
    pub bytes: u64,
    /// Its whole time, its catalogue questions included (ms).
    pub took_ms: u64,
    /// When it ended (ms, on the clock `now_ms` is on).
    pub ended_ms: u64,
}

/// The machine's state as the shell read it now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Machine {
    /// How long the oldest request unanswered has waited (ms), from its start until its answer starts; none: none waits.
    pub waiting_ms: Option<u64>,
    /// Whether the next item's work fits in memory now (`room` says `Fits`; a read that decodes nothing always does).
    pub room: bool,
}

impl Machine {
    /// Nothing waits, and there is room.
    pub const QUIET: Machine = Machine { waiting_ms: None, room: true };
}

/// What holds the next item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Its pace: the last item's pause has not passed. The rule gives its time.
    Pace,
    /// A request has waited past `slow`: no time, it looks again.
    Requests,
    /// No room for its work: no time, it looks again.
    Memory,
}

/// When the next item may start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Go {
    Now,
    /// After `ms` from now, and why.
    After { ms: u64, why: Why },
}

/// The pause after `last` before the next item (ms): the largest of the gap, `rest` times its time, and its bytes at the budget less its
/// time. So over any run the reads stay within the budget a second, plus one item; and a copy that read nothing still has its gap.
pub fn pause_ms(pace: &Pace, last: &Last) -> u64 {
    let at_budget = if pace.budget == 0 { 0 } else { last.bytes.saturating_mul(1_000).div_ceil(pace.budget) };
    pace.gap_ms.max(last.took_ms.saturating_mul(u64::from(pace.rest))).max(at_budget.saturating_sub(last.took_ms))
}

/// When the next background item may start (AN1.3), at `now_ms`, after `last` (none: the first since a start), on `machine`. The known
/// time first (its pace); then, in this order, a request unanswered past `slow`, and no room, each looked at again after `look`. No
/// credit: a quiet hour gives no burst after it, as only the last item counts.
pub fn next(pace: &Pace, last: Option<&Last>, now_ms: u64, machine: &Machine) -> Go {
    if let Some(l) = last {
        let at = l.ended_ms.saturating_add(pause_ms(pace, l));
        if now_ms < at {
            return Go::After { ms: at - now_ms, why: Why::Pace };
        }
    }
    if machine.waiting_ms.is_some_and(|w| w > pace.slow_ms) {
        return Go::After { ms: pace.look_ms, why: Why::Requests };
    }
    if !machine.room {
        return Go::After { ms: pace.look_ms, why: Why::Memory };
    }
    Go::Now
}

/// Memory as the shell read it (MB).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Memory {
    /// The process's resident memory (`VmRSS`).
    pub resident_mb: Option<u64>,
    /// What the container's cgroup counts against its limit: `memory.current` less its inactive file pages (`inactive_file`), as the
    /// kernel would take those back first (cgroup v1: `memory.usage_in_bytes` less `total_inactive_file`).
    pub charged_mb: Option<u64>,
    /// The container's limit; none: none known.
    pub limit_mb: Option<u64>,
}

/// Whether a work fits now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    Fits,
    /// Not now: what runs takes too much. It looks again.
    Wait,
    /// Never here: its peak and the reserve exceed the fill even with nothing else running.
    Never,
}

/// The reserve left for requests (MB): the owner's, Q-AN1-4.
pub const RESERVE_MB: u64 = 150;
/// Of the container's limit, how much Cratarr fills at most (percent; the rest for the kernel's pages).
pub const FILL_PCT: u64 = 90;

/// Whether a work of `need_mb` fits now (AN1.1): what the container counts (the larger of resident memory and the cgroup's own count
/// less its inactive file pages), the work's own peak and the reserve, against the limit times its fill. With no limit known it fits;
/// with no count known, the work and the reserve alone are counted.
pub fn room(memory: &Memory, need_mb: u64, reserve_mb: u64, fill_pct: u64) -> Room {
    let Some(limit) = memory.limit_mb else { return Room::Fits };
    let fill = limit.saturating_mul(fill_pct) / 100;
    if need_mb.saturating_add(reserve_mb) > fill {
        return Room::Never;
    }
    let counted = memory.resident_mb.into_iter().chain(memory.charged_mb).max().unwrap_or(0);
    if counted.saturating_add(need_mb).saturating_add(reserve_mb) <= fill { Room::Fits } else { Room::Wait }
}

/// How long a job waits for room with the reserve counted (issue #12: every waiting job; 0.18.0's crate facts waited 12 h 42 min
/// once): past it, it goes once it fits without the reserve, one job at a time (`let_in`).
pub const RESERVE_WAIT_MOST_MS: u64 = 15 * 60 * 1_000;

/// Whether a job waiting for memory goes now (issue #12, the owner: one rule for every waiting job, no case per kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Let {
    /// It fits with the reserve counted: it goes.
    Fits,
    /// It has waited its most and fits without the reserve, and no other job is past it: it goes, holding the one place past the
    /// reserve until its work ends.
    PastReserve,
    /// Not now: it looks again.
    Wait,
    /// Never here: its need alone is above the fill.
    Never,
}

/// One rule for every job waiting for memory (issue #12, the owner: no case per kind): with the reserve counted it goes when it fits
/// (`room`); once it has waited `most_ms` it goes when it fits without the reserve, if the one place past it is free (`past_free`);
/// never past the fill. `Never` only for a need alone above the fill: a need only the reserve keeps out goes past its most. With
/// no limit known it fits.
pub fn let_in(memory: &Memory, need_mb: u64, reserve_mb: u64, fill_pct: u64, waited_ms: u64, most_ms: u64, past_free: bool) -> Let {
    let Some(limit) = memory.limit_mb else { return Let::Fits };
    if need_mb > limit.saturating_mul(fill_pct) / 100 {
        return Let::Never;
    }
    if room(memory, need_mb, reserve_mb, fill_pct) == Room::Fits {
        return Let::Fits;
    }
    if waited_ms >= most_ms && past_free && room(memory, need_mb, 0, fill_pct) == Room::Fits { Let::PastReserve } else { Let::Wait }
}

/// A decoding work, by its own peak (AN1.2): one work is never checked against another's figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    /// The pass's analysis of a new or changed file (`analysis::analyse`).
    Analysis,
    /// The visuals' beats and signals (`analysis::analyse_with_signals`): a page's, or the look ahead's.
    Signals,
    /// The waveform in three bands (`analysis::band_wave`).
    BandWave,
    /// The full-screen player's spectrum, asked for (`analysis::spectrum`).
    Spectrum,
    /// Beat this!'s hearing of new music (`beat_this::hear`).
    BeatThis,
    /// Soulseek's and the intake's check: a decode and its print (`track_fetch::gate_track_with`).
    Check,
    /// The device covers' maker's resize of a record's cover (`Serve::small_cover`): a picture decoded and made small, not sound.
    Cover,
}

/// Every decoding work.
pub const WORKS: [Work; 7] = [Work::Analysis, Work::Signals, Work::BandWave, Work::Spectrum, Work::BeatThis, Work::Check, Work::Cover];

/// A work's peak (MB above what ran before it): a part whatever the file, and a part an hour of sound at 44.1 kHz grows by, where the
/// measurement shows one (a summary that grows with the file's length: hundredths, frames, a spectrogram).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peak {
    pub base_mb: u64,
    pub per_hour_mb: u64,
}

/// A work's peak as measured (AN1.2, Q-AN1-6: in the runner, each work in a process of its own, on FLACs the test wrote itself; a
/// five-minute and a half-hour 16/44.1, rounded up): its part whatever the file, and its part an hour. Beat this!'s hour is
/// cratarr-oom-768's (663 MB at 6 minutes, 737 at 60): a test build hears a long file past the runner's limit. AN1b's measurements
/// hold the table: two hours of 16/44.1 took +28 (analysis), +16 (band wave), +29 (check), +27 (spectrum), each under its figure for
/// two hours (60, 50, 60, 60); five minutes of 24/192 (a WAV) +7, +6, +13, +6 and +14 (signals), under their figures scaled by the rate
/// (20, 18, 20, 20, 52). The signals' two hours do not fit the runner's limit: their half hour (+53) stands.
pub fn peak(work: Work) -> Option<Peak> {
    let (base_mb, per_hour_mb) = match work {
        // +2 MB at 5 minutes, +11 at 30.
        Work::Analysis => (10, 25),
        // +6 at 5 minutes, +53 at 30: its frames grow with the length.
        Work::Signals => (10, 115),
        // +0 at 5 minutes, +8 at 30.
        Work::BandWave => (10, 20),
        // +1 at 5 minutes, +11 at 30.
        Work::Spectrum => (10, 25),
        // +680 at 5 minutes: never beside a running server in 768 MB.
        Work::BeatThis => (680, 90),
        // +4 at 5 minutes, +14 at 30.
        Work::Check => (10, 25),
        // A picture, not sound: no part an hour. +12 at 1,400 px, +40 at 3,000, +142 at 6,000 (a cover's size is known only once it
        // is read, so the largest).
        Work::Cover => (150, 0),
    };
    Some(Peak { base_mb, per_hour_mb })
}

/// What a work needs for a file of `secs` seconds at `rate` Hz (MB): its part whatever the file, and its part an hour at 44.1 kHz,
/// scaled by the file's length and rate, rounded up. None for a work with no figure.
pub fn need_mb(work: Work, secs: u64, rate: u32) -> Option<u64> {
    let p = peak(work)?;
    let cd_secs = secs.saturating_mul(u64::from(rate)).div_ceil(44_100);
    Some(p.base_mb.saturating_add(p.per_hour_mb.saturating_mul(cd_secs).div_ceil(3_600)))
}

/// Whether a request walks the whole library (SCENARIOS-S4 S4.6, plans.md's "letting go"): those take a share of the whole-library
/// turn (`whole_need_mb`), until jobs build and keep their answers (S4.1b, S4.2, S3.3). `route` as the request middleware names it
/// ("GET /api/index").
pub fn whole_read(route: &str) -> bool {
    whole_need_mb(route).is_some()
}

/// The whole-library turn's budget (S4.15, the owner 2026-11-29: "All seven"): what may be held at once by the whole-library reads
/// side by side, and all of it by a build (the library's, the crate facts'), so a build never runs beside any of them. Speed-8's
/// gate: ~540 MB held at the floor, 768 the cap.
pub const WHOLE_BUDGET_MB: u32 = 200;

/// What a whole-library read needs of the turn (S4.15), none for any other request: its growth measured alone (the sizing harness on
/// production's data, speed-8), rounded up; the search's from production (11-29: four searches and two filters, 160 -> 316 MB).
pub fn whole_need_mb(route: &str) -> Option<u32> {
    WHOLE_READS.iter().find(|(r, _)| *r == route).map(|(_, mb)| (*mb).max(WHOLE_READ_FLOOR_MB))
}

/// The least a whole-library read is counted as needing (speed-11): measured alone each grew 0 to 17 MB, but speed-10's gate let
/// seven in at once just after the library was built again (each had waited on the build) and they grew 314 MB together, 45 each.
pub const WHOLE_READ_FLOOR_MB: u32 = 50;

/// The routes `whole_read` names, with their needs: the device index and what goes with it, insights, the crates and the albums,
/// Home's sections; and (S4.11) the search, the filter, Health's report, a crate's and a playlist's alike, and a crate's rows. As
/// the request middleware names them, by their routes' patterns. None waits on a build that takes the turn: the crate facts answer
/// "being prepared" to a request, and a request's own library build takes no turn.
pub const WHOLE_READS: [(&str, u32); 16] = [
    ("GET /api/index", 45),
    ("GET /api/index/own", 40),
    ("GET /api/index/sounds", 20),
    ("GET /api/index/changes", 10),
    ("GET /api/insights", 140),
    ("GET /api/crates", 75),
    ("GET /api/albums", 10),
    ("GET /api/home/week", 20),
    ("GET /api/home/moment", 15),
    ("GET /api/home/digging", 20),
    ("GET /api/search", 30),
    ("POST /api/filter", 25),
    ("GET /api/health/report", 25),
    ("GET /api/crates/{id}/similar", 50),
    ("GET /api/playlists/{id}/similar", 50),
    ("GET /api/crates/{id}/rows", 25),
];
