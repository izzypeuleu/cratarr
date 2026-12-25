//! Cratarr's stores: the catalogue, the user data, the journal, crates and playlists, the served library (split from the server crate: SPLIT-PLAN.md).


pub mod albums;
pub mod app;
pub mod bandcamp_ids;
pub mod catalogue;
pub mod crates;
pub mod data_file;
pub mod entries;
pub mod incoming;
pub mod insights;
pub mod intake;
pub mod journal;
pub mod moved;
pub mod placement;
pub mod playlists;
pub mod serve;
pub mod settings;
pub mod source;
pub mod sync_state;
pub mod userdata;

/// Its tests count what they hold (`cratarr_test_utils::held`).
#[cfg(test)]
#[global_allocator]
static COUNTED: cratarr_test_utils::held::Counted = cratarr_test_utils::held::Counted;

/// The store's mark (SE2): a statement on a table the store's own file keeps for itself (the user data's `meta`) is the store's.
pub struct Mark;

impl cratarr_core::db::Owns for Mark {
    const OWNER: cratarr_domain::owners::Owner = cratarr_domain::owners::Owner::Store;
}
