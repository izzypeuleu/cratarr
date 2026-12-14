//! A hand join of two labels (SCENARIOS-DC3 MATCH.8 (e), LBL.8 (c)), with what its Undo needs to put everything back; where a label
//! stands for a put out and a join (`label::Stands`); and the ties every pick reads a label's Out by (LBL.7: a record's labels by id),
//! and a label word's labels by its bare key (UPG.10). The records' tables and their statements are the discography crate's (SE2);
//! the catalogue's methods call into it.

use std::collections::HashMap;

use anyhow::Result;
use cratarr_discography::label_join;

use super::Catalogue;
pub use cratarr_discography::label_join::LabelJoined;

impl Catalogue {
    /// Where a label stands (LBL.7, MATCH.8 (e)): known, joined into another (the live one it answers as), or none here. Blocking.
    pub fn label_stands(&self, label: i64) -> Result<cratarr_domain::label::Stands> {
        label_join::stands(&*self.reader()?, label)
    }

    /// Where each joined label went (MATCH.8 (e), LVA.3): each merged id to the live label it answers as. Blocking.
    pub fn merged_labels(&self) -> Result<HashMap<i64, i64>> {
        label_join::merged(&*self.reader()?)
    }

    /// Every record's labels by id (LBL.7): what the crates' facts and the device's index say each record is tied to. On a reader.
    /// Blocking.
    pub fn labels_by_record(&self) -> Result<HashMap<i64, Vec<i64>>> {
        label_join::by_record(&*self.reader()?)
    }

    /// The records tied to any of these labels, by any of their labels (LBL.7: what an Out of them leaves out where a pick reads a
    /// record, not a file's facts). Blocking.
    pub fn records_of_labels(&self, labels: &[i64]) -> Result<Vec<i64>> {
        if labels.is_empty() {
            return Ok(Vec::new());
        }
        label_join::records_of(&*self.reader()?, labels)
    }

    /// The live labels of a name's bare key (UPG.10: what a label word resolves to), in their ids' order. Blocking.
    pub fn labels_of_key(&self, name: &str) -> Result<Vec<i64>> {
        label_join::of_key(&*self.reader()?, name)
    }

    /// Every live label by its bare key (UPG.10: what the step resolves each label word by), each key's in their ids' order. Blocking.
    pub fn labels_by_key(&self) -> Result<std::collections::BTreeMap<String, Vec<i64>>> {
        label_join::by_key(&*self.reader()?)
    }

    /// `from` joined into `into` by hand (MATCH.8 (e)), in one IMMEDIATE transaction (`label_join::join`). None, nothing done: either
    /// is not a live label, or they are one. What it moved, for its Undo. Blocking.
    pub fn join_labels(&self, from: i64, into: i64) -> Result<Option<LabelJoined>> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let Some(joined) = self.store.owned::<cratarr_discography::Mark>().write_blocking(|tx| label_join::join(tx, from, into))? else {
            return Ok(None);
        };
        self.changed_outside_pass();
        Ok(Some(joined))
    }

    /// A label join's Undo (MATCH.8 (e)), in one IMMEDIATE transaction (`label_join::unjoin`). False, nothing done: `from` is no
    /// longer joined into `into` (a change on top, CP5). Blocking.
    pub fn unjoin_labels(&self, joined: &LabelJoined) -> Result<bool> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        if !self.store.owned::<cratarr_discography::Mark>().write_blocking(|tx| label_join::unjoin(tx, joined))? {
            return Ok(false);
        }
        self.changed_outside_pass();
        Ok(true)
    }

    /// What a label join's Change `change` moved, kept for its Undo (`data`, the command's own JSON). Blocking.
    pub fn keep_label_join(&self, change: i64, data: &str) -> Result<()> {
        self.store.owned::<cratarr_discography::Mark>().write_blocking(|tx| label_join::keep(tx, change, data))
    }

    /// What a label join's Change moved, where it is still kept. Blocking.
    pub fn label_join_kept(&self, change: i64) -> Result<Option<String>> {
        label_join::kept(&*self.reader()?, change)
    }

    /// A label join undone: what it moved let go. Blocking.
    pub fn forget_label_join(&self, change: i64) -> Result<()> {
        self.store.owned::<cratarr_discography::Mark>().write_blocking(|tx| label_join::forget(tx, change))
    }
}
