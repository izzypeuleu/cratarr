//! What changes live (SCENARIOS-DC1b step 6: CT6, TK12): which of an account's crates a write told the change log about, whether an
//! edit read before another's change is stale (T-DC1b-19, decision 0023's `expected` read by the change log's rev), and where a kept
//! track's sheet opens from on the device.

use std::collections::BTreeMap;

use crate::sheet::Opened;

/// How an item changed, as the change log tells it: there (made, edited) or gone (deleted).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    Changed,
    Gone,
}

/// The crates a write told (CT6): each id whose kept state differs between `before` and `after`, by id. A crate's state is whether it
/// is there as one's own (`true`: its definition kept) and everything kept of it beside (its favourites, what it leaves out, its fit,
/// the conditions added to a fixed crate). One there before and not after is gone; any other difference is a change.
pub fn told<V: PartialEq>(before: &BTreeMap<String, (bool, V)>, after: &BTreeMap<String, (bool, V)>) -> Vec<(String, Told)> {
    let ids: std::collections::BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    ids.into_iter()
        .filter_map(|id| match (before.get(id), after.get(id)) {
            (Some((true, _)), None | Some((false, _))) => Some((id.clone(), Told::Gone)),
            (was, now) if was != now => Some((id.clone(), Told::Changed)),
            _ => None,
        })
        .collect()
}

/// Whether an edit read at `read` (the change log's rev its editor read) is stale (T-DC1b-19): the item's last change was logged after
/// it. `floor`: the log's floor for the item's kind (rows at or below it pruned). An item with no change logged is never stale, but
/// where the log can't tell: read below the floor, its row may have been pruned, so the edit is refused as stale.
pub fn stale(read: i64, logged: Option<i64>, floor: i64) -> bool {
    match logged {
        Some(l) => l > read,
        None => read < floor,
    }
}

/// A kept item's kind, as the device keeps it (`/api/kept`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Album,
    Playlist,
    Crate,
    Artist,
}

/// Where a kept item's tracks' sheets open from, so the entity cached at sync is the one the device draws there (TK12): a playlist's
/// and a crate's tracks in their list; an album's and an artist's from Downloads.
pub fn kept_opened(kind: Kept) -> Opened {
    match kind {
        Kept::Playlist | Kept::Crate => Opened::List,
        Kept::Album | Kept::Artist => Opened::Downloads,
    }
}
