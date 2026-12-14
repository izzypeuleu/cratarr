//! SCENARIOS-ST1: the stores' turns, decided by `store::workers` (Q-ST1-1), `store::readers` (ST1.2, Q-ST1-2), `store::turn`
//! (ST1.2) and `store::long` (Q-ST1-4), table after table, by hand. No vectors file: no second reader needs one.

use cratarr_domain::store::{JOURNAL_LIMIT, LONG_MS, PATIENCE_MS, StoreName, Turn, WORKERS_LEAST, long, readers, turn, workers};

/// Q-ST1-1: the CPUs the runtime sees under a cap, and the workers it gets: at least four (the owner, 2026-11-28: as production's
/// 0.17 runs, sized before its cap; the speed gate saw two taken by requests' work leave covers and health unbegun, S4.3).
#[test]
fn at_least_four_workers_whatever_the_cap() {
    let rows: [(&str, usize, usize); 6] = [
        ("W1: a cap of 0.5 or 1 core is seen as 1: four workers", 1, 4),
        ("W2: none seen (available_parallelism failed): four", 0, 4),
        ("W3: two seen: four", 2, 4),
        ("W4: four seen (production's start, 11-25, before the cap): four", 4, 4),
        ("W5: sixteen seen: sixteen", 16, 16),
        ("W6: six seen: six", 6, 6),
    ];
    for (row, seen, want) in rows {
        assert_eq!(workers(seen), want, "{row}");
    }
    assert_eq!(WORKERS_LEAST, 4);
}

/// Q-ST1-2: each store's readers; four for the three with long reads since every read takes one (SCENARIOS-S4 S4.5).
#[test]
fn each_store_keeps_its_readers() {
    use StoreName::*;
    let rows: [(&str, StoreName, bool, usize); 11] = [
        ("R1: the catalogue: the filter, the health report, file-facts, every read (S4.5)", Catalogue, false, 4),
        ("R2: the library: the filter's rows, every read (S4.5)", Library, false, 4),
        ("R3: userdata", Userdata, false, 4),
        ("R4: sessions: one", Sessions, false, 1),
        ("R5: journal", Journal, false, 1),
        ("R6: diagnostics", Diagnostics, false, 1),
        ("R7: artist-info", ArtistInfo, false, 1),
        ("R8: playlist-sync", PlaylistSync, false, 1),
        ("R9: spotify", Spotify, false, 1),
        ("R10: the catalogue in memory (tests): none, the writer reads", Catalogue, true, 0),
        ("R11: sessions in memory: none", Sessions, true, 0),
    ];
    for (row, store, in_memory, want) in rows {
        assert_eq!(readers(store, in_memory), want, "{row}");
    }
}

/// ST1.2's table, T1–T7: patience 2,000 ms.
#[test]
fn a_read_takes_waits_or_is_late() {
    let rows: [(&str, usize, usize, u64, Turn); 7] = [
        ("T1: none busy", 0, 2, 0, Turn::Take),
        ("T2: one of two busy", 1, 2, 0, Turn::Take),
        ("T3: both busy, just asked", 2, 2, 0, Turn::Wait),
        ("T4: both busy, a millisecond short of patience", 2, 2, 1_999, Turn::Wait),
        ("T5: both busy, patience reached: late, said once", 2, 2, 2_000, Turn::Late),
        ("T6: the one busy", 1, 1, 50, Turn::Wait),
        ("T7: no readers (in memory): the writer reads", 0, 0, 0, Turn::Writer),
    ];
    for (row, busy, max, waited, want) in rows {
        assert_eq!(turn(busy, max, waited, PATIENCE_MS, false), want, "{row}");
    }
    // A reader that comes free after the read was late is taken.
    assert_eq!(turn(1, 2, 9_000, PATIENCE_MS, false), Turn::Take, "T8: late, then one free");
    // No readers is the writer whatever the wait.
    assert_eq!(turn(0, 0, 9_000, PATIENCE_MS, false), Turn::Writer, "T9: in memory, never late");
}

/// ST1c1: a read whose own thread holds the store already never waits for a reader: it could wait on itself (its thread's writer
/// or reader, given back only once this read is done), or on another thread that waits for its writer.
#[test]
fn a_read_holding_the_store_never_waits() {
    let rows: [(&str, usize, usize, u64, Turn); 5] = [
        ("T10: both busy, its thread holds the writer: one more", 2, 2, 0, Turn::Extra),
        ("T11: the one busy is its own: one more", 1, 1, 0, Turn::Extra),
        ("T12: holding, past patience: still one more, never late", 2, 2, 5_000, Turn::Extra),
        ("T13: holding, one free: that one", 1, 2, 0, Turn::Take),
        ("T14: holding, in memory: the writer", 0, 0, 0, Turn::Writer),
    ];
    for (row, busy, max, waited, want) in rows {
        assert_eq!(turn(busy, max, waited, PATIENCE_MS, true), want, "{row}");
    }
}

/// Q-ST1-4: what the log says of a lock.
#[test]
fn a_long_hold_is_said() {
    let rows: [(&str, u64, bool); 4] = [
        ("H1: a record's page, 3 ms", 3, false),
        ("H2: just short", 999, false),
        ("H3: the API's slow mark", 1_000, true),
        ("H4: the filter, 263 s (11-26)", 263_000, true),
    ];
    for (row, ms, want) in rows {
        assert_eq!(long(ms), want, "{row}");
    }
    assert_eq!(LONG_MS, 1_000);
    assert_eq!(JOURNAL_LIMIT, 8_388_608, "the stores' setting today (catalogue/mod.rs: 8388608)");
    assert_eq!(PATIENCE_MS, 2_000);
}
