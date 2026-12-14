//! Cratarr's sound and pictures: analysis, conversion, covers, the tape's rewind and wind (split from the server crate: SPLIT-PLAN.md).

// Decision 0035's core; the pass that uses it comes next.
#[allow(dead_code)]
pub mod analysis;
pub mod convert;
pub mod covers;
pub mod rewind;
pub mod serve;
pub mod wind;

/// The media's mark (SCENARIOS-S3 SE2): a statement made through `Owned<Mark>` is the media's (its analyses, signals, AudioMuse).
pub struct Mark;

impl cratarr_core::db::Owns for Mark {
    const OWNER: cratarr_domain::owners::Owner = cratarr_domain::owners::Owner::Media;
}
