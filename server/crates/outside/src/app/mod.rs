//! The app's parts in this crate; the rest are above it (SPLIT-PLAN 5.2).


#[cfg(any(test, feature = "test-utils"))]
pub mod fake;
pub mod deezer;
pub mod musicbrainz;
pub mod outside;
pub mod references_turn;
pub mod requests_turn;
pub mod track_fetch_turn;
pub mod turn;
