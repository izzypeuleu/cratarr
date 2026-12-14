//! 0.18's step, what each name-keyed entry 0.17 kept becomes (SCENARIOS-DC3 UPG.1-UPG.8, UPG.12; SCENARIOS-NAMES NAMES.13, NAMES.17
//! (a); F54.7), decided here once, pure: the store, the handlers and the step's parts read what 0.17 left, hand it in, and write what
//! comes back. Nothing is asked of a service, nothing read but what is handed in (DOMAIN-CORE §14).
//!
//! - **What an entry hid** (`hid`): 0.17 matched an Out entry and a crate's "Artist is" condition alike, by a name's key among the keys
//!   its files' credits name in 0.17's rule (`excluded_artists::hid_in_017`). It becomes every artist all of whose records it matched
//!   and whom it names (T-NAMES-7), and the rest it matched kept as its own list, exactly those (OQ-DC3-6 (b), T-DC3-36): a record it
//!   matched whole by its id, a track of one it matched in part by its id. One that matched nothing stays by name (T-NAMES-8).
//! - **Fit's dismissed artist** (`trait_artists`): every artist one of whose names has the trait's key.
//! - **A seed's namesakes** (`namesakes_017`): what `like:ar-<n>` played before, every artist of its 0.17 name (T-DC3-15).
//! - **A name 0.17 resolved itself** (`first_of_017`): a heart, a star by served name, the key's first (0.17's served id).
//! - **Discogs' facts by name** (`discogs_place`): shown on the one artist holding their id, or the key's one artist holding none;
//!   else kept unshown on each artist of the key (T-DC3-20); with none of the key, left by name. The step's rows together
//!   (`discogs_places`): an artist shows one row's facts, a later row that would show there kept unshown on it.
//! - **Autoplay within an artist** (`within_017`): the artist credited on what plays whose 0.17 name it was, else the bare name's
//!   (T-DC3-22).
//! - **Last-change-wins stamps** (`latest_stamps`): one per artist, the latest kept (0087).
//!
//! Every id handed in and given back is a number (an artist's, a record's, a track's); the caller writes them as the stores do.
//! 0.19 types them.

use std::collections::{BTreeMap, BTreeSet};

/// What 0.17's library held, as the step reads it: each live track's record and its files' credits as tagged (artist, album artist,
/// artists list); each live artist's names (its shown name, its 0.17 name, its files' spellings beside its id) and its records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Library017 {
    pub tracks: BTreeMap<i64, (i64, Vec<String>)>,
    pub artists: BTreeMap<i64, (Vec<String>, BTreeSet<i64>)>,
}

/// What an entry of a name's key matched in 0.17, as 0.18 keeps it: the artists it resolves to, each with its records; and the rest
/// it matched, its own list, the records it matched whole and the tracks of one it matched in part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hid {
    pub artists: Vec<(i64, Vec<i64>)>,
    pub records: Vec<i64>,
    pub tracks: Vec<i64>,
}

impl Hid {
    /// Its artists' ids, in order.
    pub fn artist_ids(&self) -> Vec<i64> {
        self.artists.iter().map(|(a, _)| *a).collect()
    }

    /// Whether it keeps an own list (OQ-DC3-6 (b)).
    pub fn listed(&self) -> bool {
        !self.records.is_empty() || !self.tracks.is_empty()
    }
}

/// What an entry of `key` (a name's key, `excluded_artists::key`) matched in 0.17 and becomes; none where it matched nothing here
/// (it stays by name, T-NAMES-8).
pub fn hid(lib: &Library017, key: &str) -> Option<Hid> {
    use cratarr_rules::excluded_artists::{hid_in_017, named_by};
    let hidden: BTreeSet<i64> = lib.tracks.iter().filter(|(_, (_, credits))| hid_in_017(credits, key)).map(|(t, _)| *t).collect();
    if hidden.is_empty() {
        return None;
    }
    let mut tracks_of: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    for (track, (record, _)) in &lib.tracks {
        tracks_of.entry(*record).or_default().insert(*track);
    }
    let whole = |record: &i64| tracks_of.get(record).is_some_and(|all| all.is_subset(&hidden));
    let touched: BTreeSet<i64> = hidden.iter().filter_map(|t| lib.tracks.get(t).map(|(r, _)| *r)).collect();
    let mut out = Hid::default();
    let mut covered: BTreeSet<i64> = BTreeSet::new();
    for (artist, (names, records)) in &lib.artists {
        // Its records holding live tracks: an artist none of whose records it touched is no one it named.
        let live: Vec<i64> = records.iter().filter(|r| tracks_of.contains_key(r)).copied().collect();
        if !live.iter().any(|r| touched.contains(r)) {
            continue;
        }
        if named_by(names, key) && live.iter().all(whole) {
            covered.extend(live.iter().copied());
            out.artists.push((*artist, live));
        }
    }
    for record in touched.iter().filter(|r| !covered.contains(r)) {
        if whole(record) {
            out.records.push(*record);
        } else {
            out.tracks.extend(tracks_of[record].iter().filter(|t| hidden.contains(t)));
        }
    }
    Some(out)
}

/// The artists a Fit's dismissed artist trait of `name` stands for at the step: every artist one of whose names has its key.
pub fn trait_artists(lib: &Library017, name: &str) -> Vec<i64> {
    let key = cratarr_rules::excluded_artists::key(name);
    lib.artists.iter().filter(|(_, (names, _))| cratarr_rules::excluded_artists::named_by(names, &key)).map(|(a, _)| *a).collect()
}

/// The artists of `name`'s 0.17 key, in id order.
fn of_key_017(names: &[(i64, String)], name: &str) -> Vec<i64> {
    let key = cratarr_rules::excluded_artists::key(name);
    let mut out: Vec<i64> = names.iter().filter(|(_, n)| cratarr_rules::excluded_artists::named_by(&[n], &key)).map(|(a, _)| *a).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Every artist sharing `of`'s 0.17 name by its key (`names`: each artist's 0.17 name), `of` among them: what a seed `like:ar-<of>`
/// played in 0.17 (its fan-out to the loose name, T-DC3-15).
pub fn namesakes_017(names: &[(i64, String)], of: i64) -> Vec<i64> {
    match names.iter().find(|(a, _)| *a == of) {
        Some((_, name)) => of_key_017(names, name),
        None => vec![of],
    }
}

/// The artist 0.17 took `name` for: the key's first (the lowest id among the artists of its 0.17 name), as its served library gave
/// every credited name the key's lowest id and a heart by name the key's first. None where no artist had the name.
pub fn first_of_017(names: &[(i64, String)], name: &str) -> Option<i64> {
    of_key_017(names, name).first().copied()
}

/// Where a Discogs facts row 0.17 kept by a name's key goes (UPG.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The artist's own, shown.
    Shown(i64),
    /// Kept as an unshown version on each (T-DC3-20), each read again by its own held id when due.
    Unshown(Vec<i64>),
    /// No artist of the key: left by name.
    Left,
}

/// Where a Discogs facts row of a key goes: `row` the Discogs artist id its facts are of (none: asked, none); `artists` each artist of
/// the key with the Discogs id it holds.
pub fn discogs_place(row: Option<u64>, artists: &[(i64, Option<u64>)]) -> Place {
    if let Some((a, _)) = row.and_then(|id| artists.iter().find(|(_, held)| *held == Some(id))) {
        return Place::Shown(*a);
    }
    match artists {
        [] => Place::Left,
        [(a, None)] => Place::Shown(*a),
        _ => {
            let mut on: Vec<i64> = artists.iter().map(|(a, _)| *a).collect();
            on.sort_unstable();
            Place::Unshown(on)
        }
    }
}

/// Where each of the step's Discogs facts rows by a name's key goes, all of them at once (UPG.8, T-DC3-20): each as `discogs_place`
/// says, but an artist shows one row's facts: a row that would show on an artist an earlier row shows on is kept unshown on it,
/// never replacing the first. `rows`: each row's Discogs id and the artists of its key with the Discogs id each holds.
pub fn discogs_places(rows: &[(Option<u64>, Vec<(i64, Option<u64>)>)]) -> Vec<Place> {
    let mut showing: BTreeSet<i64> = BTreeSet::new();
    rows.iter()
        .map(|(row, artists)| match discogs_place(*row, artists) {
            Place::Shown(a) if !showing.insert(a) => Place::Unshown(vec![a]),
            place => place,
        })
        .collect()
}

/// One artist as 0.17's photo store could have known them (UPG.9): its id, the MusicBrainz ids it holds, the names it went by (its
/// shown name, its 0.17 name, its files' spellings beside its id), and the key its artist page read the store by in 0.17
/// (`mbid:<its first MusicBrainz reference>`, else `name:<its name in lower case>`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhotoArtist {
    pub id: i64,
    pub mbids: Vec<String>,
    pub names: Vec<String>,
    pub page: String,
}

/// Where a row of 0.17's photo store goes (UPG.9, T-DC3-20), by its key: `mbid:<x>` to the one artist holding x; `name:<n>` (a name
/// in lower case) to the one artist of that name holding no MusicBrainz id, else to the name's one artist; a row two or more artists
/// could be (a name they share with none, or each, holding an id; an id two hold) kept unshown on each; none of them: left (by name,
/// a Listed artist's, as Discover read it).
pub fn photo_place(key: &str, artists: &[PhotoArtist]) -> Place {
    let on = |of: &[&PhotoArtist]| -> Place {
        match of {
            [] => Place::Left,
            [one] => Place::Shown(one.id),
            _ => {
                let mut ids: Vec<i64> = of.iter().map(|a| a.id).collect();
                ids.sort_unstable();
                ids.dedup();
                Place::Unshown(ids)
            }
        }
    };
    if let Some(mbid) = key.strip_prefix("mbid:") {
        return on(&artists.iter().filter(|a| a.mbids.iter().any(|m| m == mbid)).collect::<Vec<_>>());
    }
    let Some(name) = key.strip_prefix("name:") else { return Place::Left };
    // 0.17's key of a name: the name as written, in lower case.
    let of: Vec<&PhotoArtist> = artists.iter().filter(|a| a.names.iter().any(|n| n.to_lowercase() == name)).collect();
    match of.iter().copied().filter(|a| a.mbids.is_empty()).collect::<Vec<_>>()[..] {
        [free] => Place::Shown(free.id),
        _ => on(&of),
    }
}

/// Every row of 0.17's photo store together (`rows`: each key and when it was read): each placed as `photo_place` says, with when
/// each answered: its read, but an artist's page's row first among the rows shown on that artist, so the picture its page showed
/// stays shown (L17: Home's builder may have shown the other); the others answered after it.
pub fn photo_places(rows: &[(String, i64)], artists: &[PhotoArtist]) -> Vec<(Place, i64)> {
    let mut out: Vec<(Place, i64)> = rows.iter().map(|(key, at)| (photo_place(key, artists), *at)).collect();
    let mut shown_on: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    for (i, (place, _)) in out.iter().enumerate() {
        if let Place::Shown(a) = place {
            shown_on.entry(*a).or_default().push(i);
        }
    }
    let pages: BTreeMap<i64, &str> = artists.iter().map(|a| (a.id, a.page.as_str())).collect();
    for (artist, rows_of) in shown_on {
        let Some(page) = rows_of.iter().copied().find(|i| pages.get(&artist).is_some_and(|p| *p == rows[*i].0)) else { continue };
        let first = rows_of.iter().map(|i| rows[*i].1).min().unwrap_or(rows[page].1);
        for i in rows_of {
            out[i].1 = if i == page { first } else { rows[i].1.max(first + 1) };
        }
    }
    out
}

/// Which source a 0.17 photo row's picture is (UPG.9), by its credit's page: Discogs' (0.9.5), Commons' (0.9.3, credited), else
/// TheAudioDB's (uncredited).
pub fn photo_source_017(credit_url: Option<&str>) -> &'static str {
    match credit_url {
        Some(url) if url.contains("discogs.com") => "discogs",
        Some(_) => "commons",
        None => "theaudiodb",
    }
}

/// Autoplay's within an artist kept by `name` (UPG.7, T-DC3-22): the artist credited on the queue's playing track (`playing`: each
/// with its names, its 0.17 name among them) one of whose names is it, where exactly one is; else the bare name's (`bare`, T-NAMES-6).
pub fn within_017(name: &str, playing: &[(i64, Vec<String>)], bare: Option<i64>) -> Option<i64> {
    let key = cratarr_rules::excluded_artists::key(name);
    match playing.iter().filter(|(_, names)| cratarr_rules::excluded_artists::named_by(names, &key)).collect::<Vec<_>>()[..] {
        [(one, _)] => Some(*one),
        _ => bare,
    }
}

/// One stamp per artist (UPG.5): each artist's latest of the stamps resolved to it.
pub fn latest_stamps(stamps: &[(i64, i64)]) -> BTreeMap<i64, i64> {
    let mut out: BTreeMap<i64, i64> = BTreeMap::new();
    for (artist, at) in stamps {
        let kept = out.entry(*artist).or_insert(*at);
        *kept = (*kept).max(*at);
    }
    out
}

/// Where one of 0.17's shared crate pictures goes at 0.18's step (SCENARIOS-DC1b UG4, T-DC1b-31: each account's picture of a crate is
/// its own): the accounts it goes to, or none where no account holds an own crate of its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureFate {
    /// To these accounts' pictures: one, moved; several, copied to each (a fixed crate's to every account; an own crate's id two
    /// accounts hold to both, listed in the step's report).
    To(Vec<String>),
    /// No account holds an own crate of its id: 0.17 showed it to no one. Kept aside, listed.
    Unclaimed,
}

/// UG4: a picture of a fixed crate (`fixed`: Unlisted, a word's, a Home crate, a Sounds like) goes to every account in `accounts`, each
/// being its owner; one of an own crate to the accounts whose own crates hold its id (`holders`).
pub fn picture_018(fixed: bool, holders: &[&str], accounts: &[&str]) -> PictureFate {
    let to: Vec<String> = if fixed { accounts.iter().map(|a| a.to_string()).collect() } else { holders.iter().map(|a| a.to_string()).collect() };
    if to.is_empty() { PictureFate::Unclaimed } else { PictureFate::To(to) }
}

/// UG3: what a choice kept by a playlist's key is kept by from 0.18's step: the id a 0.15 key (a playlist's name, `owner/name`
/// another's) leads to (`moved`, the user data's `playlist_moved`); `None` where it stays (an id already, a crate's id, a key no
/// playlist was brought in by).
pub fn playlist_key_018<'m>(key: &str, moved: &'m BTreeMap<String, String>) -> Option<&'m str> {
    moved.get(key).map(String::as_str)
}

/// UG3: an account's pins (`pinned`, playlists' and crates' keys in their order) from 0.18's step: each 0.15 key by the id it leads
/// to (`playlist_key_018`), in its place; one pinned twice so (by its key and its id) kept once, where it came first.
pub fn pinned_018(pinned: &[String], moved: &BTreeMap<String, String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(pinned.len());
    for key in pinned {
        let kept = playlist_key_018(key, moved).unwrap_or(key);
        if !out.iter().any(|k| k == kept) {
            out.push(kept.to_string());
        }
    }
    out
}

/// One of the first administrator's playlists as 0.18's step reads it for the sync's links (UG3): its id, its name, and whether it is
/// set aside (deleted, kept for its Undo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist018 {
    pub id: String,
    pub name: String,
    pub gone: bool,
}

/// What a sync row 0.17 kept by a playlist's name is kept by from 0.18's step (UG3, PK8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkKey018 {
    /// By this playlist's id.
    To(String),
    /// Already by an id: as it is.
    Kept,
    /// No playlist of that name, there or set aside: the row names nothing; dropped and listed.
    Dropped,
}

/// UG3: a sync link 0.17 kept by the first administrator's playlist's name (`key`) is kept by that playlist's id: the one of that name
/// there now, else the one of that name set aside last (`playlists` in the order set aside, latest first); a key that is a playlist's
/// id stays; one no playlist had is dropped. Never read by its name after.
pub fn link_key_018(key: &str, playlists: &[Playlist018]) -> LinkKey018 {
    if playlists.iter().any(|p| p.id == key) {
        return LinkKey018::Kept;
    }
    // The list's order is the rule's: there now first, then set aside, the latest first. A name as kept, case and all.
    playlists.iter().find(|p| p.name == key).map_or(LinkKey018::Dropped, |p| LinkKey018::To(p.id.clone()))
}

#[cfg(test)]
mod tests;
