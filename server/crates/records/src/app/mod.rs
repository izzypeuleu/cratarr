//! The app's records (SP2-MOVE-NIGHT.md): discovery, references, labels, classical, Discogs, artists, works and their
//! kin. The app's other parts are below it and above it.


pub mod artists;
pub mod insights;
pub mod discover;
pub mod editions;
pub mod beyond;
pub mod bandcamp_credit;
pub mod labels;
pub mod around_records;
pub mod references;
pub mod references_door;
pub mod discogs_facts;
pub mod related;
pub mod originals;
pub mod works;
pub mod classical;
pub mod discogs;
pub mod cover_cache;
pub mod track_fetch_records;
pub mod insights_records;
pub mod records_host;

pub use insights::InsightsService;
