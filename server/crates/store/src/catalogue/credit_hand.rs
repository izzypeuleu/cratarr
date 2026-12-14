//! A record's credit set by hand (SCENARIOS-DC3 MATCH.11, MATCH.12; F2.9-hand, hand > files > services): the main artists an
//! administrator gave a record, by a split of a joint credit or a change of its artist, kept as a hand fact (`record_credit_hand`)
//! that the record pass reads before the files. While it holds, the record's `record_artists` are the hand's (`how` 'hand') and what
//! its files credit is kept beside it (`record_credit_files`, written by the pass) for its Reset; nothing is written to a file, and
//! no source is asked. Each hand main names the key of the files' spelling it stands for (`replaces`): what the library credits a
//! track's entry of that spelling to (`Credits::hand`), and where the files' own featuring goes after it.
//!
//! - **Offered, never applied by a rule:** the records credited the same way (`offer_of`: the artist by the same spelling, by the
//!   files, with no id), read from the store; a new arrival credited so stays as its files say.
//! - **Every writer of a record's mains but the pass** clears its extras in the same transaction (`mains_changed`).
//!
//! The records' tables and their statements are the discography crate's (SE2); the catalogue's methods call into it.

use cratarr_domain::ids::ArtistId;
use std::collections::BTreeSet;

use anyhow::Result;
use cratarr_discography::credit_hand;

use super::Catalogue;
pub use cratarr_discography::credit_hand::{HandCredit, HandMain, MainNow};
pub(super) use cratarr_discography::credit_hand::{hand_in, keep_files_credit};

impl Catalogue {
    /// A record's main artists as stored now, in order (MATCH.11, MATCH.12's plan). Blocking.
    pub fn record_mains(&self, record: i64) -> Result<Vec<MainNow>> {
        credit_hand::record_mains(&*self.reader()?, record)
    }

    /// A record's hand credit; none: its files speak. Blocking.
    pub fn hand_credit(&self, record: i64) -> Result<Option<HandCredit>> {
        hand_in(&*self.reader()?, record)
    }

    /// A record's mains set by hand to `mains` by the Change `change` (MATCH.11, MATCH.12), or put back to an earlier hand credit (an
    /// Undo). Blocking.
    pub fn set_hand_credit(&self, record: i64, mains: &[HandMain], change: Option<i64>, at: i64) -> Result<()> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        self.store.owned::<cratarr_discography::Mark>().write_blocking(|tx| credit_hand::write_hand_in(tx, record, mains, change, at))?;
        // The library builds the record's credit anew (its tracks as the record).
        self.changed_outside_pass();
        Ok(())
    }

    /// A record's hand credit let go (Reset, MATCH.11 (d)): its credit its files' again, for that record alone. Whether it held one.
    /// Blocking.
    pub fn reset_hand_credit(&self, record: i64, at: i64) -> Result<bool> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let held = self.store.owned::<cratarr_discography::Mark>().write_blocking(|tx| credit_hand::reset_in(tx, record, at))?;
        if held {
            self.changed_outside_pass();
        }
        Ok(held)
    }

    /// The records offered to follow a hand's split or change of `artist` on `record` (MATCH.11's "offer the rest", MATCH.12's offer):
    /// every other live record whose files credit `artist` by the same spelling with no id, as stored. Never one credited by an id, by
    /// the hand, or by a list; never a search. Blocking.
    pub fn offer_of(&self, artist: ArtistId, record: i64) -> Result<Vec<i64>> {
        credit_hand::offer_of(&*self.reader()?, artist, record)
    }

    /// The live artists of a name's key (identity's), in id order: a hand's part resolves only where exactly one is (MATCH.11, X8).
    /// Blocking.
    pub fn artists_of_name(&self, name: &str) -> Result<Vec<i64>> {
        credit_hand::artists_of_name(&*self.reader()?, name)
    }

    /// The one live artist holding `name` as an alias (T-DC3-6); none where none or several do. Blocking.
    pub fn alias_holder(&self, name: &str) -> Result<Option<i64>> {
        super::artists::alias_holder(&*self.reader()?, &cratarr_domain::identity::artist_key(name))
    }

    /// A new artist of `name` made by the hand (MATCH.11's "Commodo", MATCH.12's name no artist has): Listed, no reference, asked of
    /// no source here. Blocking.
    pub fn artist_by_hand(&self, name: &str, at: i64) -> Result<i64> {
        self.store.owned::<cratarr_discography::Mark>().write_blocking(|tx| super::artists::give_artist(tx, name.trim(), at))
    }

    /// An artist a hand's Change made, forgotten at its Undo where it holds nothing else (MATCH.11 (d)): no record, no reference, no
    /// relation, no kept credit, nothing `kept` names (a heart, an Out, a seed: the user data and the stores). What its own lookups
    /// stored goes with it. Whether it was forgotten. Blocking.
    pub fn forget_made_artist(&self, artist: ArtistId, kept: &BTreeSet<i64>, now: i64) -> Result<bool> {
        if kept.contains(&artist.number()) {
            return Ok(false);
        }
        self.store.owned::<cratarr_discography::Mark>().write_blocking(|tx| {
            let bare = credit_hand::made_artist_bare(tx, artist)?;
            if bare {
                super::records::forget_artists_in(tx, &[artist.number()], now)?;
            }
            Ok(bare)
        })
    }

    /// What a hand credit's Change `change` moved, kept for its Undo (`data`, the command's own JSON). Blocking.
    pub fn keep_hand_change(&self, change: i64, data: &str) -> Result<()> {
        self.store.owned::<cratarr_discography::Mark>().write_blocking(|tx| credit_hand::keep_hand_change(tx, change, data))
    }

    /// What a hand credit's Change moved, while its Undo may come. Blocking.
    pub fn hand_change_kept(&self, change: i64) -> Result<Option<String>> {
        credit_hand::hand_change_kept(&*self.reader()?, change)
    }

    /// A hand credit's Change undone: what it moved let go. Blocking.
    pub fn forget_hand_change(&self, change: i64) -> Result<()> {
        self.store.owned::<cratarr_discography::Mark>().write_blocking(|tx| credit_hand::forget_hand_change(tx, change))
    }

    /// A pick's context (MATCH.11's namesakes, PAGE9-REPORT's "What waits"): the live records crediting `artist`, each its number and
    /// title (by title), and the ids it holds, each its source and value, so a namesake is picked by what it is, never its name alone.
    /// From what is stored. Blocking.
    pub fn pick_context(&self, artist: ArtistId) -> Result<(Vec<(i64, String)>, Vec<(String, String)>)> {
        credit_hand::pick_context(&*self.reader()?, artist)
    }

    /// The picker's suggestions for changing a record's artist `artist` (MATCH.12, the owner 15:25), from what is stored, asking no
    /// source (`credit_hand::picker_of`). At most `most`. Blocking.
    pub fn picker_of(&self, artist: ArtistId, q: &str, most: usize) -> Result<Vec<(i64, String, &'static str)>> {
        credit_hand::picker_of(&*self.reader()?, artist, q, most)
    }
}
