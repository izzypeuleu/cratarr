//! The stores' turns (SCENARIOS-ST1; the owner, 2026-11-26: "health and the light routes never wait on a store lock"). On 11-26
//! production's light routes waited behind long reads: every store was one `Mutex<Connection>`, long reads held it (the filter up
//! to 263 s), and the light routes waited for it on the runtime's workers. Each store moving to the one type has one writer and a
//! few read-only connections beside it (SQLite WAL), kept, not opened per call; every call runs off the runtime's workers.
//!
//! Decisions, pure: no clock, no thread, no file. What the shell counted is handed in.
//! - [`workers`] (Q-ST1-1): how many runtime workers the runtime has, whatever the CPU cap.
//! - [`readers`] (ST1.2, Q-ST1-2): how many read-only connections a store keeps.
//! - [`turn`] (ST1.2): whether a read takes a reader now, waits, or has waited past its patience.
//! - [`long`] (Q-ST1-4): whether a store's lock was held or waited for long enough to say so in the log.

/// The fewest runtime workers (Q-ST1-1): one lock wait on a lone worker held up every answer, health included; at least four (the
/// owner, 2026-11-28, S4.3: as production's 0.17 runs; two taken by requests' work left covers and health unbegun in the speed gate).
pub const WORKERS_LEAST: usize = 4;

/// How long a read waits for a reader before the log says it is late (ms; Q-ST1-2): it goes on waiting.
pub const PATIENCE_MS: u64 = 2_000;

/// A store's write-ahead log is cut back to this after a checkpoint (bytes; Q-ST1-3): every store, as it moves.
pub const JOURNAL_LIMIT: u64 = 8 * 1024 * 1024;

/// A lock held or waited for this long is said in the log, with the store, the lock and the caller (ms; the API's `SLOW_MS`).
pub const LONG_MS: u64 = 1_000;

/// A job's long write gives the writer back this often at most (ms; SCENARIOS-S3 H3): it commits what it wrote and lets a request's
/// write in, so that write waits one turn at most.
pub const TURN_MS: u64 = 100;

/// Whether a job's turn on the writer, held `ms`, is over: commit and give it back (H3).
pub fn turn_over(ms: u64) -> bool {
    ms >= TURN_MS
}

/// Whether a turn held `ms` ran past its own (one unit of its work took longer than a turn): said in the log (H3).
pub fn turn_long(ms: u64) -> bool {
    ms >= 2 * TURN_MS
}

/// Cratarr's stores (ST1's Today), each one SQLite file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StoreName {
    Catalogue,
    Library,
    Userdata,
    Sessions,
    Journal,
    Diagnostics,
    ArtistInfo,
    PlaylistSync,
    Spotify,
    /// The visuals' signals, the catalogue's second file (SE0).
    Signals,
}

impl StoreName {
    /// Its name in the log.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Catalogue => "catalogue",
            Self::Library => "library",
            Self::Userdata => "userdata",
            Self::Sessions => "sessions",
            Self::Journal => "journal",
            Self::Diagnostics => "diagnostics",
            Self::ArtistInfo => "artist-info",
            Self::PlaylistSync => "playlist-sync",
            Self::Spotify => "spotify",
            Self::Signals => "signals",
        }
    }
}

/// The runtime workers for the CPUs the runtime sees (`available_parallelism`, which counts a cgroup's quota): as many, at least
/// [`WORKERS_LEAST`].
pub fn workers(cpus_seen: usize) -> usize {
    cpus_seen.max(WORKERS_LEAST)
}

/// The blocking pool's threads at most (speed-9's gate, 2026-11-30: the runtime's default is 512, each thread with an allocator heap of its
/// own, and the floor climbed in steps after each burst of whole reads). Not fewer: an export's conversion and the moved tracks'
/// follow wait on the runtime from a blocking thread, and their own work may need another.
pub const BLOCKING_MOST: usize = 32;

/// The read-only connections a store keeps (Q-ST1-2): fixed, not by cores, as each has its own page cache inside the 768 MB (SQLite's
/// default, 2 MB at most). Four for the three with long reads, since every read takes one (SCENARIOS-S4 S4.5); one elsewhere; none
/// in memory (no file to open again: the writer reads).
pub fn readers(store: StoreName, in_memory: bool) -> usize {
    match (in_memory, store) {
        (true, _) => 0,
        (false, StoreName::Catalogue | StoreName::Library | StoreName::Userdata) => 4,
        (false, _) => 1,
    }
}

/// What a read does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// A reader is free: take it.
    Take,
    /// None is free, within the read's patience: wait.
    Wait,
    /// None is free past the read's patience: go on waiting, and say so once.
    Late,
    /// The store keeps no readers (in memory, tests only): the writer reads.
    Writer,
    /// None is free, but this read's own thread already holds the store (its writer, or a reader): one more reader, opened for it
    /// and closed when given back, as waiting could wait on itself (a lock held while a reader is asked for, ST1c1).
    Extra,
}

/// A read's turn (ST1.2): `busy` of the store's `max` readers in use, the read having waited `waited_ms` of its `patience_ms`;
/// `holding`: its thread holds the store already (its writer or a reader).
pub fn turn(busy: usize, max: usize, waited_ms: u64, patience_ms: u64, holding: bool) -> Turn {
    if max == 0 {
        Turn::Writer
    } else if busy < max {
        Turn::Take
    } else if holding {
        Turn::Extra
    } else if waited_ms < patience_ms {
        Turn::Wait
    } else {
        Turn::Late
    }
}

/// Whether a lock held or waited for `ms` is long enough to say in the log (Q-ST1-4: which lock each long read takes).
pub fn long(ms: u64) -> bool {
    ms >= LONG_MS
}
