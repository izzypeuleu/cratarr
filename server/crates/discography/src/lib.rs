//! The records owner's tables (SCENARIOS-S3 SE2's fourth part): the records and what they are made of (their artists, labels,
//! credits, editions and links, the numbers given and owed, the joins and moves), and the accounts' own facts over them (overrides,
//! classical marks). Below the store (the owner's ruling on its place): its mark now, the store's code on these tables moving in
//! after it.

pub mod artists;
pub mod credit_hand;
pub mod label_join;
pub mod record_log;
pub mod records;

/// The records' mark: a statement made through `Owned<Mark>`, or while its guard lives, is the records'.
pub struct Mark;

impl cratarr_core::db::Owns for Mark {
    const OWNER: cratarr_domain::owners::Owner = cratarr_domain::owners::Owner::Records;
}
