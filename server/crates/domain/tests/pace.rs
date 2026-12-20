//! SCENARIOS-AN1: background reads within limits, decided by `pace::room` (AN1.1) and `pace::next` (AN1.3), table after table, by
//! hand. No vectors file: no second reader needs one (the scenarios' level).
//!
//! The disks' rows of AN1.3's table (P9, P10) are not here: the NAS's kernel has no pressure reading and its disks run mq-deadline, so
//! the ruling dropped the disks' input (Q-AN1-5's ruling, 2026-11-25); the byte budget is the lever.

use cratarr_domain::pace::{Go, Last, Let, MB, Machine, Memory, Pace, RESERVE_WAIT_MOST_MS, Room, Why, let_in, next, room};

/// The test's own room: a limit of 768, filled to 90% (691), with 150 for requests.
const RESERVE: u64 = 150;
const FILL: u64 = 90;

fn mem(resident: Option<u64>, charged: Option<u64>, limit: Option<u64>) -> Memory {
    Memory { resident_mb: resident, charged_mb: charged, limit_mb: limit }
}

/// AN1.1's rows: what the container counts, the work's own peak and the reserve, against the fill.
#[test]
fn room_counts_what_the_container_counts() {
    let rows: [(&str, Memory, u64, Room); 7] = [
        ("M1: resident 276, charged 300, an analysis: 510 within 691", mem(Some(276), Some(300), Some(768)), 60, Room::Fits),
        ("M2: charged 734 (11-23)", mem(Some(300), Some(734), Some(768)), 60, Room::Wait),
        ("M3: resident 300, the pass's file pages charged to 650: today's check said yes (300 + 250 = 550)", mem(Some(300), Some(650), Some(768)), 60, Room::Wait),
        ("M4: Beat this! at 700: 700 + 150 past 691 whatever runs", mem(Some(276), None, Some(768)), 700, Room::Never),
        ("M5: no limit known: it fits, as today", mem(Some(600), Some(900), None), 700, Room::Fits),
        ("M6: no cgroup count readable: by resident", mem(Some(276), None, Some(768)), 60, Room::Fits),
        ("M6 (b): by resident, past the fill", mem(Some(500), None, Some(768)), 60, Room::Wait),
    ];
    for (row, m, need, want) in rows {
        assert_eq!(room(&m, need, RESERVE, FILL), want, "{row}");
    }
    // At the fill exactly it fits; one over waits.
    assert_eq!(room(&mem(Some(481), None, Some(768)), 60, RESERVE, FILL), Room::Fits, "481 + 60 + 150 = 691");
    assert_eq!(room(&mem(Some(482), None, Some(768)), 60, RESERVE, FILL), Room::Wait, "692 past 691");
    // Never is the work's alone: with nothing running, and nothing counted.
    assert_eq!(room(&mem(None, None, Some(768)), 541, RESERVE, FILL), Room::Fits, "541 + 150 = 691");
    assert_eq!(room(&mem(None, None, Some(768)), 542, RESERVE, FILL), Room::Never, "542 + 150 past 691");
}

/// Issue #12 (the owner: one rule for every waiting job, no case per kind): every job waiting for memory, whatever its kind, goes
/// with the reserve counted; past its most (15 min) it goes once it fits without the reserve, but only one job at a time: the one
/// place past the reserve is held from the moment it goes until its work ends, even if memory frees meanwhile, so a second job past
/// its most waits for it, unless it fits with the reserve. `Never` is a need alone above the fill (90% of the limit): no wait and no
/// waiver lets it in; the job says so at warn in the log ("never fits in this container's memory"), with its need and the fill, and
/// fails or is passed over, never waiting for ever. A need only the reserve keeps out is no `Never`: past its most it goes.
#[test]
fn every_waiting_job_goes_by_one_rule() {
    let most = RESERVE_WAIT_MOST_MS;
    let steady = mem(Some(400), Some(420), Some(768));
    let rows: [(&str, Memory, u64, u64, bool, Let); 11] = [
        ("L1: fits with the reserve: 420 + 60 + 150 within 691", steady, 60, 0, true, Let::Fits),
        ("L2: just begun, only without the reserve: 420 + 235 + 150 past 691", steady, 235, 0, true, Let::Wait),
        ("L3: a moment before its most, as L2", steady, 235, most - 1, true, Let::Wait),
        ("L4: at its most, the place past the reserve free: 420 + 235 = 655", steady, 235, most, true, Let::PastReserve),
        ("L5: at its most, another job past the reserve: it waits for that one's work to end", steady, 235, most, false, Let::Wait),
        ("L6: another past the reserve, but this one fits with it: it goes", steady, 60, most, false, Let::Fits),
        ("L7: hours on, still never past the fill: 500 + 235", mem(Some(500), None, Some(768)), 235, most * 50, true, Let::Wait),
        ("L8: only the reserve keeps it out: waits, not never", mem(Some(50), None, Some(768)), 600, 0, true, Let::Wait),
        ("L9: as L8 at its most: 50 + 600 = 650", mem(Some(50), None, Some(768)), 600, most, true, Let::PastReserve),
        ("L10: its need alone above the fill: never, from the first look", mem(None, None, Some(768)), 692, 0, true, Let::Never),
        ("L11: no limit known: it fits", mem(Some(5_000), None, None), 692, 0, false, Let::Fits),
    ];
    for (row, m, need, waited, free, want) in rows {
        assert_eq!(let_in(&m, need, RESERVE, FILL, waited, most, free), want, "{row}");
    }
}

/// The test's own pace: 4 MB/s, rest 3, a 2 s gap, 1 s for a waiting request, 5 s between looks.
const PACE: Pace = Pace { budget: 4 * MB, rest: 3, gap_ms: 2_000, slow_ms: 1_000, look_ms: 5_000 };

fn last(mb: u64, took_ms: u64, ended_ms: u64) -> Last {
    Last { bytes: mb * MB, took_ms, ended_ms }
}

fn waiting(ms: u64) -> Machine {
    Machine { waiting_ms: Some(ms), room: true }
}

const QUIET: Machine = Machine::QUIET;
const NO_ROOM: Machine = Machine { waiting_ms: None, room: false };

fn after(ms: u64, why: Why) -> Go {
    Go::After { ms, why }
}

/// AN1.3's rows (P9 and P10, the disks', dropped: see the top).
#[test]
fn the_next_item_waits_for_its_pace() {
    let p2 = last(30, 300, 0);
    let rows: [(&str, Option<Last>, u64, Machine, Go); 10] = [
        ("P1: none (the first after a start)", None, 0, QUIET, Go::Now),
        ("P2: 30 MB in 300, ended at 0: 7,500 at the budget, less its 300", Some(p2), 0, QUIET, after(7_200, Why::Pace)),
        ("P3: as P2, at 7,200", Some(p2), 7_200, QUIET, Go::Now),
        ("P4: 30 MB in 4,000 (CPU-bound): rest 3x", Some(last(30, 4_000, 0)), 0, QUIET, after(12_000, Why::Pace)),
        ("P5: a copy, 0 bytes in 50: the gap, never zero", Some(Last { bytes: 0, took_ms: 50, ended_ms: 0 }), 0, QUIET, after(2_000, Why::Pace)),
        ("P6: 2 GB in 20,000 (a long hi-res mix)", Some(last(2_000, 20_000, 0)), 0, QUIET, after(480_000, Why::Pace)),
        ("P7: as P2 at 7,200, a request unanswered 1,500", Some(p2), 7_200, waiting(1_500), after(5_000, Why::Requests)),
        ("P8: as P2 at 7,200, a request unanswered 300", Some(p2), 7_200, waiting(300), Go::Now),
        ("P11: as P2 at 7,200, no room", Some(p2), 7_200, NO_ROOM, after(5_000, Why::Memory)),
        ("P12: as P2 at 1,000, a request unanswered 1,500: the known time first", Some(p2), 1_000, waiting(1_500), after(6_200, Why::Pace)),
    ];
    for (row, l, now, machine, want) in rows {
        assert_eq!(next(&PACE, l.as_ref(), now, &machine), want, "{row}");
    }
    // A request waiting exactly `slow` holds nothing; one past it holds. A request comes before memory.
    assert_eq!(next(&PACE, Some(&p2), 7_200, &waiting(1_000)), Go::Now, "at slow exactly");
    assert_eq!(next(&PACE, Some(&p2), 7_200, &Machine { waiting_ms: Some(1_001), room: false }), after(5_000, Why::Requests), "requests first");
    // The known time, also past the pause when it ended later than it began.
    assert_eq!(next(&PACE, Some(&last(30, 300, 10_000)), 10_000, &QUIET), after(7_200, Why::Pace));
}

/// An item that read `mb` in `took` ms.
fn item(bytes: u64, took_ms: u64) -> (u64, u64) {
    (bytes, took_ms)
}

/// The rule applied item after item from `from` (after `before`, none: a start): each starts at its first `Now` (the shell sleeping for
/// what the rule says and no more), reads its bytes in its time. Each item's start.
fn run(items: &[(u64, u64)], from: u64, before: Option<Last>) -> Vec<u64> {
    let (mut now, mut l, mut starts) = (from, before, Vec::new());
    for &(bytes, took_ms) in items {
        loop {
            match next(&PACE, l.as_ref(), now, &QUIET) {
                Go::Now => break,
                Go::After { ms, .. } => {
                    assert!(ms > 0, "a sleep of nothing would loop");
                    now += ms;
                }
            }
        }
        starts.push(now);
        now += took_ms;
        l = Some(Last { bytes, took_ms, ended_ms: now });
    }
    starts
}

/// AN1.3's runs.
#[test]
fn a_run_never_reads_past_its_budget() {
    // R1: 30 MB files at 300 each, for 44 minutes: 352 files, 10.56 GB. Today's rest alone (a 1,200 cycle) read 2,200, 66 GB.
    let window = 44 * 60 * 1_000;
    let starts = run(&vec![item(30 * MB, 300); 400], 0, None);
    let within = starts.iter().filter(|s| **s < window).count() as u64;
    assert_eq!(within, 352, "R1: 352 files in 44 minutes");
    assert_eq!(within * 30 * MB, 10_560 * MB, "R1: 10.56 GB");
    assert!(starts.windows(2).all(|w| w[1] - w[0] == 7_500), "R1: one every 7,500");
    assert_eq!((window / 1_200, window / 1_200 * 30 * MB), (2_200, 66_000 * MB), "R1: today's 1,200 cycle, for the record");

    // R2: 100 copies of 50 each: 2,050 apart, never a tight loop.
    let starts = run(&vec![item(0, 50); 100], 0, None);
    assert!(starts.windows(2).all(|w| w[1] - w[0] == 2_050), "R2: {:?}", &starts[..4]);

    // R3: 5 MB, 120 MB, 30 MB, 1 MB after a quiet hour (each read at 50 MB/s): within the budget a second plus the largest item, at
    // every start; no burst.
    let hour = 3_600_000;
    let items = [item(5 * MB, 100), item(120 * MB, 2_400), item(30 * MB, 600), item(MB, 20)];
    let starts = run(&items, hour, Some(last(30, 300, 0)));
    assert_eq!(starts[0], hour, "R3: after a quiet hour the first starts at once");
    let largest = items.iter().map(|i| i.0).max().unwrap();
    for (k, s) in starts.iter().enumerate() {
        let read: u64 = items[..=k].iter().map(|i| i.0).sum();
        let allowed = PACE.budget * (s - starts[0]) / 1_000 + largest;
        assert!(read <= allowed, "R3: {read} read by {s}, past {allowed}");
    }
    assert_eq!(starts[1] - starts[0], 2_100, "R3: 5 MB is 1,250 at the budget: its 100 and the gap hold it");
    assert_eq!(starts[2] - starts[1], 30_000, "R3: 120 MB at the budget, never a burst for the quiet hour");
}

/// S4.6: the requests that walk the whole library, route by route; a record's page, covers, health and state never wait their turn.
/// S4.11: the search, the filter, Health's report, a crate's and a playlist's alike, and a crate's rows walk it too.
#[test]
fn whole_reads_route_by_route() {
    use cratarr_domain::pace::whole_read;
    let rows: [(&str, bool); 23] = [
        ("GET /api/index", true),
        ("GET /api/index/own", true),
        ("GET /api/index/sounds", true),
        ("GET /api/index/changes", true),
        ("GET /api/insights", true),
        ("GET /api/crates", true),
        ("GET /api/albums", true),
        ("GET /api/home/week", true),
        ("GET /api/home/moment", true),
        ("GET /api/home/digging", true),
        ("GET /api/search", true),
        ("POST /api/filter", true),
        ("GET /api/health/report", true),
        ("GET /api/crates/{id}/similar", true),
        ("GET /api/playlists/{id}/similar", true),
        ("GET /api/crates/{id}/rows", true),
        ("POST /api/crates", false),
        ("GET /api/albums/{source}/{album}", false),
        ("GET /api/albums/{source}/{album}/cover", false),
        ("GET /api/health", false),
        ("GET /api/state", false),
        ("GET /api/index/covers", false),
        ("GET /api/playlists/{id}/rows", false),
    ];
    for (route, want) in rows {
        assert_eq!(whole_read(route), want, "{route}");
    }
}

/// S4.15 (red first): the turn weighs memory. Small reads go side by side within its budget, the big ones never beside each other,
/// and none needs more than the whole (a build takes it all, so it never runs beside any of them).
#[test]
fn the_whole_reads_share_the_turn_by_their_needs() {
    use cratarr_domain::pace::{WHOLE_BUDGET_MB, WHOLE_READS, whole_need_mb};
    let need = |route: &str| whole_need_mb(route).unwrap_or_else(|| panic!("{route} needs a share"));
    let fit = |routes: &[&str]| routes.iter().map(|r| need(r)).sum::<u32>() <= WHOLE_BUDGET_MB;
    assert!(fit(&["POST /api/filter"; 4]), "a screen's four filters at once");
    assert!(fit(&["GET /api/search", "GET /api/search", "POST /api/filter", "POST /api/filter"]), "a burst of searches beside filters");
    assert!(fit(&["GET /api/index", "GET /api/home/week", "GET /api/home/moment", "GET /api/home/digging"]), "Home beside the index");
    assert!(!fit(&["GET /api/insights", "GET /api/crates"]), "insights and crates never side by side");
    assert!(!fit(&["GET /api/insights", "GET /api/insights"]), "two insights never");
    assert!(WHOLE_READS.iter().all(|(_, mb)| *mb > 0 && *mb <= WHOLE_BUDGET_MB), "each within the whole");
    assert_eq!(whole_need_mb("GET /api/state"), None, "any other request takes no share");
    // speed-11: none counted below the floor (speed-10's gate: seven measured at 0 to 17 MB alone grew 45 MB each together).
    assert_eq!(whole_need_mb("GET /api/albums"), Some(cratarr_domain::pace::WHOLE_READ_FLOOR_MB), "a small one at the floor");
    assert_eq!(whole_need_mb("GET /api/insights"), Some(140), "a big one at its own");
}
