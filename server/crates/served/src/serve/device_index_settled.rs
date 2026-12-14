//! What a device's index was last settled at, below the app (moved from `app::device_index`, which keeps its name): the
//! server holds it, one index made at a time (`Serve::device_turn`).

use std::sync::{Arc, OnceLock, Weak};

use cratarr_rules::index;

use cratarr_rules::crates::Facts;

/// What the log was last brought up to: all that can move a row without moving the log. The reading only weakly, so as not to
/// hold on to it, and so its address stays taken: a reading made in the same place would pass for it (`Catalogue::crate_facts`).
#[derive(Debug, Default)]
pub struct Settled {
    pub facts: Weak<Vec<Facts>>,
    pub built: i64,
    pub rev: i64,
    pub libraries: Vec<index::Library>,
    /// Where the artist store's pictures stood (`Serve::artist_pictures_stamp`, PIC.2): a picture moves a row with no word in the log.
    pub pictures: u64,
    /// The index settled here, kept (SCENARIOS-S4 S4.1a): a request at the same state sends it and builds nothing.
    pub kept: Option<Arc<Kept>>,
}

/// The index last settled, with its bytes made on their first ask: about 40 MB at 34,000 tracks, one held at a time.
#[derive(Debug)]
pub struct Kept {
    pub index: index::Index,
    /// When it was settled: it is sent for a while only (`device_index::KEEP_FOR`), as what a row says comes from places with no
    /// stamp of their own (a list picked moves a row and nothing else).
    pub at: std::time::Instant,
    /// As `Index::save` writes it. Shared with each answer that sends it, not copied for each (S4.9).
    pub plain: OnceLock<axum::body::Bytes>,
    /// The same, gzip.
    pub gzip: OnceLock<axum::body::Bytes>,
    /// The sounds of its tracks, as `Sounds::save` writes them.
    pub sounds: OnceLock<axum::body::Bytes>,
}

impl Kept {
    pub fn of(index: index::Index) -> Self {
        Self { index, at: std::time::Instant::now(), plain: OnceLock::new(), gzip: OnceLock::new(), sounds: OnceLock::new() }
    }
}

impl Settled {
    /// Whether what was settled is what stands now: no row can differ, and nothing needs building.
    pub fn holds(&self, facts: &Arc<Vec<Facts>>, built: i64, pictures: u64, rev: i64, libraries: &[index::Library]) -> bool {
        self.rev == rev && self.stands(facts, built, pictures, libraries)
    }

    /// `holds`, but for the log: the reading, the build, the artists' pictures and the libraries, which move rows with no word in it.
    pub fn stands(&self, facts: &Arc<Vec<Facts>>, built: i64, pictures: u64, libraries: &[index::Library]) -> bool {
        std::ptr::eq(self.facts.as_ptr(), Arc::as_ptr(facts)) && self.built == built && self.pictures == pictures && self.libraries == libraries
    }
}
