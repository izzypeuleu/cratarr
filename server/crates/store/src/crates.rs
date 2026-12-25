//! Crates (decision 0024): how a crate is worked out lives in the rules crate (`cratarr_rules::crates`), and is named here
//! too, so the server says `crate::crates` as it always did. What stays is the server's own: one's crates kept in
//! `crates.json`, and the log of the favourites Cratarr itself changed.

use cratarr_domain::ids::{AccountId, CrateId};
use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use cratarr_rules::{crates::Condition, crates::CrateDef, crates::Favourites, crates::Fit, crates::is_axis, crates::is_permanent, crates::LeftOut, crates::permanent, crates::Value, crates::VERSION};

use crate::moved::Moved;

/// A picture's file name, of a crate's id or of an account's folder by its name: the name where it is a plain one, else in hex.
pub fn image_file(name: &str) -> String {
    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        format!("{name}.jpg")
    } else {
        format!("x{}.jpg", name.bytes().map(|b| format!("{b:02x}")).collect::<String>())
    }
}

/// The crate a picture in hex is of: `image_file` read back. None for a plain name, whose crate is one's own and keeps it.
pub fn image_crate(file: &str) -> Option<String> {
    let hex = file.strip_prefix('x')?.strip_suffix(".jpg")?;
    let bytes: Option<Vec<u8>> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()).collect();
    String::from_utf8(bytes?).ok().filter(|id| image_file(id) == file)
}

// --- Freshness of the media server's favourites (decision 0024, issue 5) ---

/// The favourites Cratarr itself changed, numbered. The kept favourites take these at once instead of being asked for
/// again: asking Jellyfin for 4,786 took a minute (2026-10-14).
static FAVOURITES_CHANGED: std::sync::Mutex<(u64, Vec<FavouriteChange>)> = std::sync::Mutex::new((0, Vec::new()));

/// A favourite Cratarr itself changed: its number, whose heart it is (decision 0051: each user's own; none, no one is signed
/// in), on which server, the track's id there, and whether it is a favourite now.
struct FavouriteChange {
    n: u64,
    account: Option<AccountId>,
    source: String,
    track: String,
    on: bool,
}

fn favourite_log() -> std::sync::MutexGuard<'static, (u64, Vec<FavouriteChange>)> {
    FAVOURITES_CHANGED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cratarr itself made `track` a favourite of `account`'s on `source` (`on`), or not.
pub fn favourite_changed(account: Option<&AccountId>, source: &str, track: &str, on: bool) {
    let mut log = favourite_log();
    log.0 += 1;
    let n = log.0;
    log.1.push(FavouriteChange { n, account: account.cloned(), source: source.to_string(), track: track.to_string(), on });
}

/// The number of the latest change: an answer asked for now holds every change up to it.
pub fn favourite_changes_made() -> u64 {
    favourite_log().0
}

/// `account`'s changes on `source` after number `after`, oldest first: (track id, favourite now).
pub fn favourite_changes_since(account: Option<&AccountId>, source: &str, after: u64) -> Vec<(String, bool)> {
    favourite_log().1.iter().filter(|c| c.n > after && c.source == source && c.account.as_ref() == account).map(|c| (c.track.clone(), c.on)).collect()
}

/// An answer from `source` for `account` holds that account's changes up to `upto`: those are no longer needed.
pub fn favourite_changes_held(account: Option<&AccountId>, source: &str, upto: u64) {
    favourite_log().1.retain(|c| c.n > upto || c.source != source || c.account.as_ref() != account);
}

// --- One's own crates, kept in crates.json ---

/// A crate's rows as kept: each library once, none blank, in the order given.
fn rows_kept(off: Vec<String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for key in off.into_iter().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) {
        if !kept.contains(&key) {
            kept.push(key);
        }
    }
    kept
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Stored {
    version: u32,
    crates: Vec<CrateDef>,
    /// Each crate's favourites setting (permanent ones too), by id; a crate not in it shows none.
    #[serde(default)]
    favourites: BTreeMap<String, Favourites>,
    /// Each crate's favourite albums setting (decision 0024, amended 2026-10-19), by id; a crate not in it shows all.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    favourite_albums: BTreeMap<String, Favourites>,
    /// Each crate's tracks left out by hand (decision 0024, amended 2026-10-19), by id: their song ids.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    left_out: BTreeMap<String, Vec<String>>,
    /// Each crate's albums left out by hand, by id: the albums' ids (a rule: an album's tracks now and later).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    left_out_albums: BTreeMap<String, Vec<String>>,
    /// The tracks excluded from every automatic pick (decision 0024, amended 2026-10-19: global exclusions): their song ids.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    excluded: Vec<String>,
    /// Each ranked crate's fit (its rules and the learned traits dismissed), by its id without a count.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    fits: BTreeMap<String, Fit>,
    /// The conditions the account added to a fixed crate (decision 0083: Not in this crate), by `kept_id`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    added: BTreeMap<String, Vec<Condition>>,
}

impl Stored {
    /// A crate's tracks and albums left out by hand (none until some are).
    fn left_out_of(&self, id: &CrateId) -> LeftOut {
        LeftOut { tracks: self.left_out.get(id.as_str()).cloned().unwrap_or_default(), albums: self.left_out_albums.get(id.as_str()).cloned().unwrap_or_default() }
    }

    /// A crate's tracks and albums left out, set: an empty list is none kept.
    fn put_left_out(&mut self, id: &CrateId, left: LeftOut) {
        for (kept, list) in [(&mut self.left_out, left.tracks), (&mut self.left_out_albums, left.albums)] {
            if list.is_empty() {
                kept.remove(id.as_str());
            } else {
                kept.insert(id.as_str().to_string(), list);
            }
        }
    }

    /// A fixed crate's added conditions, set by its `kept_id`: none is none kept.
    fn put_added(&mut self, id: &CrateId, conditions: Vec<Condition>) {
        if conditions.is_empty() {
            self.added.remove(id.as_str());
        } else {
            self.added.insert(id.as_str().to_string(), conditions);
        }
    }

    /// What names these ids names what they became, everywhere `Moved::crates` looks. Whether anything did.
    fn follow(&mut self, moved: &Moved) -> Result<bool> {
        if moved.ids.is_empty() {
            return Ok(false);
        }
        let was = serde_json::to_value(&*self)?;
        let mut now = was.clone();
        moved.crates(&mut now, &mut Default::default());
        if now == was {
            return Ok(false);
        }
        *self = serde_json::from_value(now)?;
        Ok(true)
    }
}

/// One's own crates (decision 0024, issue 2): one file in Cratarr's data folder, the version before each change kept
/// beside it (`crates.json.bak`). Without a data folder they live in memory only.
pub struct CrateStore {
    path: Option<PathBuf>,
    memory: tokio::sync::Mutex<Option<Stored>>,
    /// The ids `follow` has moved since the start: a change that read them before writes them after, here and in whoever asked
    /// (`crate_leave_out` reads, works out and sets), and must not bring back what went.
    followed: std::sync::Mutex<Moved>,
    /// Told of the crates each write changed (SCENARIOS-DC1b CT6): the change log's `crate` rows, this store's account's.
    teller: std::sync::OnceLock<Teller>,
}

/// What a store tells of the crates a write changed, each by its id (CT6, `cratarr_domain::live::told`).
pub type Teller = std::sync::Arc<dyn Fn(Vec<(String, cratarr_domain::live::Told)>) + Send + Sync>;

/// Everything kept of each crate, by its id (CT6): whether it is there as one's own (its definition), and what is kept beside it.
fn kept_of(s: &Stored) -> BTreeMap<String, (bool, BTreeMap<&'static str, serde_json::Value>)> {
    let mut out: BTreeMap<String, (bool, BTreeMap<&'static str, serde_json::Value>)> = BTreeMap::new();
    let mut put = |id: &str, part: &'static str, v: serde_json::Value| {
        out.entry(id.to_string()).or_default().1.insert(part, v);
    };
    for c in &s.crates {
        put(&c.id, "def", serde_json::to_value(c).unwrap_or_default());
    }
    for (id, v) in &s.favourites {
        put(id, "favourites", serde_json::to_value(v).unwrap_or_default());
    }
    for (id, v) in &s.favourite_albums {
        put(id, "favourite_albums", serde_json::to_value(v).unwrap_or_default());
    }
    for (id, v) in &s.left_out {
        put(id, "left_out", serde_json::to_value(v).unwrap_or_default());
    }
    for (id, v) in &s.left_out_albums {
        put(id, "left_out_albums", serde_json::to_value(v).unwrap_or_default());
    }
    for (id, v) in &s.fits {
        put(id, "fit", serde_json::to_value(v).unwrap_or_default());
    }
    for (id, v) in &s.added {
        put(id, "added", serde_json::to_value(v).unwrap_or_default());
    }
    for c in &s.crates {
        if let Some(e) = out.get_mut(&c.id) {
            e.0 = true;
        }
    }
    out
}

impl CrateStore {
    fn at(path: Option<PathBuf>) -> Self {
        Self { path, memory: tokio::sync::Mutex::new(None), followed: Default::default(), teller: std::sync::OnceLock::new() }
    }

    /// Tells `teller` of the crates each write changes from now on (CT6); the first one set stays.
    pub fn tell_by(&self, teller: Teller) {
        let _ = self.teller.set(teller);
    }

    pub fn new(data_dir: Option<&str>) -> Self {
        Self::at(data_dir.map(|d| PathBuf::from(d).join("crates.json")))
    }

    /// Another account's crates (decision 0051: one's own, not shared), in its folder of the data folder.
    pub fn of_account(data_dir: Option<&str>, account: &AccountId) -> Self {
        Self::at(data_dir.map(|d| PathBuf::from(d).join("users").join(account.as_str()).join("crates.json")))
    }

    /// What names these ids follows them to what they became (a take, `Serve::follow_taken`), read, changed and written in one
    /// hold of the store, so no change lands between. The second time finds nothing to move and writes nothing. Whether what is
    /// excluded moved: a device keeps its own copy of that list.
    #[allow(clippy::await_holding_invalid_type, reason = "a crate store's read-change-write: one hold, so no change lands between its read and its write")]
    pub async fn follow(&self, moved: &Moved) -> Result<bool> {
        let mut memory = self.hold().await?;
        self.followed.lock().unwrap_or_else(|p| p.into_inner()).ids.extend(moved.ids.clone());
        let mut s = memory.clone().unwrap_or_default();
        let excluded = s.excluded.clone();
        if !s.follow(moved)? {
            return Ok(false);
        }
        let told = s.excluded != excluded;
        self.written(&mut memory, s).await?;
        Ok(told)
    }

    /// 0.18's step over this store (UPG.4, T-DC3-14): `f` changes what it holds, as JSON, read, changed and written in one hold of the
    /// store, so no change lands between; the file written beside and renamed, the old kept once beside it as `crates.json.017` (a
    /// second run finds it there and keeps it). Without a data folder, in memory.
    #[allow(clippy::await_holding_invalid_type, reason = "a crate store's read-change-write: one hold, so no change lands between its read and its write")]
    pub async fn upgrade_018(&self, f: impl FnOnce(&mut serde_json::Value) -> Result<()>) -> Result<()> {
        let mut memory = self.hold().await?;
        let s = memory.clone().unwrap_or_default();
        let mut value = serde_json::to_value(&s)?;
        f(&mut value)?;
        let now: Stored = serde_json::from_value(value).context("the crates as 0.18's step left them")?;
        if let Some(path) = &self.path {
            let old = path.with_extension("json.017");
            if tokio::fs::try_exists(path).await.unwrap_or(false) && !tokio::fs::try_exists(&old).await.unwrap_or(false) {
                tokio::fs::copy(path, &old).await.context("keeping 0.17's crates")?;
            }
        }
        self.written(&mut memory, now).await
    }

    /// What the store holds, read from its file the first time, in a hold of its lock that lasts as long as the guard: a change is
    /// read, made and written in one hold, so none lands between another's read and its write to be written over (the audit of
    /// 2026-12-10, server data 1: each read in one hold and wrote in the next).
    #[allow(clippy::await_holding_invalid_type, reason = "a crate store's read-change-write: one hold, so no change lands between its read and its write")]
    async fn hold(&self) -> Result<tokio::sync::MutexGuard<'_, Option<Stored>>> {
        let mut memory = self.memory.lock().await;
        if memory.is_none() {
            *memory = Some(self.read().await?);
        }
        Ok(memory)
    }

    /// One change, in one hold (`hold`): `change` makes it on what the store holds now, and what it leaves is written. Its answer is
    /// returned; when it fails, nothing is written.
    #[allow(clippy::await_holding_invalid_type, reason = "a crate store's read-change-write: one hold, so no change lands between its read and its write")]
    async fn update<T>(&self, change: impl FnOnce(&mut Stored) -> Result<T>) -> Result<T> {
        let mut memory = self.hold().await?;
        let mut s = memory.clone().unwrap_or_default();
        let answer = change(&mut s)?;
        self.write_held(&mut memory, s).await?;
        Ok(answer)
    }

    /// One change worked out from what the store holds now, in one hold (`hold`): `edit` gives a part's new value from what it is,
    /// `part` reading it and `put` setting it. What it was and what it is after; nothing written when they are the same.
    #[allow(clippy::await_holding_invalid_type, reason = "a crate store's read-change-write: one hold, so no change lands between its read and its write")]
    async fn edited<P: Clone + PartialEq>(&self, part: impl FnOnce(&Stored) -> P, put: impl FnOnce(&mut Stored, P), edit: impl FnOnce(&P) -> P) -> Result<(P, P)> {
        let mut memory = self.hold().await?;
        let mut s = memory.clone().unwrap_or_default();
        let before = part(&s);
        let after = edit(&before);
        if after != before {
            put(&mut s, after.clone());
            self.write_held(&mut memory, s).await?;
        }
        Ok((before, after))
    }

    async fn stored(&self) -> Result<Stored> {
        Ok(self.hold().await?.clone().unwrap_or_default())
    }

    pub async fn list(&self) -> Result<Vec<CrateDef>> {
        Ok(self.stored().await?.crates)
    }

    /// A crate's favourites setting (all until set: the owner, 2026-11-07, favourites taken in everywhere).
    pub async fn favourites(&self, id: &CrateId) -> Result<Favourites> {
        Ok(self.stored().await?.favourites.get(id.as_str()).copied().unwrap_or(Favourites::All))
    }

    /// Every crate's favourites setting that was set.
    pub async fn all_favourites(&self) -> Result<BTreeMap<String, Favourites>> {
        Ok(self.stored().await?.favourites)
    }

    pub async fn set_favourites(&self, id: &CrateId, favourites: Favourites) -> Result<()> {
        self.update(|s| {
            s.favourites.insert(id.as_str().to_string(), favourites);
            Ok(())
        })
        .await
    }

    /// A crate's favourite albums setting (all until set).
    pub async fn favourite_albums(&self, id: &CrateId) -> Result<Favourites> {
        Ok(self.stored().await?.favourite_albums.get(id.as_str()).copied().unwrap_or(Favourites::All))
    }

    /// Every crate's favourite albums setting that was set.
    pub async fn all_favourite_albums(&self) -> Result<BTreeMap<String, Favourites>> {
        Ok(self.stored().await?.favourite_albums)
    }

    pub async fn set_favourite_albums(&self, id: &CrateId, albums: Favourites) -> Result<()> {
        self.update(|s| {
            s.favourite_albums.insert(id.as_str().to_string(), albums);
            Ok(())
        })
        .await
    }

    /// A crate's tracks and albums left out by hand (none until some are).
    pub async fn left_out(&self, id: &CrateId) -> Result<LeftOut> {
        Ok(self.stored().await?.left_out_of(id))
    }

    /// Every crate's left-out list that holds any.
    pub async fn all_left_out(&self) -> Result<BTreeMap<String, LeftOut>> {
        let s = self.stored().await?;
        let mut all: BTreeMap<String, LeftOut> = BTreeMap::new();
        for (id, tracks) in s.left_out {
            all.entry(id).or_default().tracks = tracks;
        }
        for (id, albums) in s.left_out_albums {
            all.entry(id).or_default().albums = albums;
        }
        Ok(all)
    }

    pub async fn set_left_out(&self, id: &CrateId, left: LeftOut) -> Result<()> {
        self.update(|s| {
            s.put_left_out(id, left);
            Ok(())
        })
        .await
    }

    /// A ranked crate's fit (none until set).
    pub async fn fit(&self, id: &CrateId) -> Result<Fit> {
        Ok(self.stored().await?.fits.get(id.as_str()).cloned().unwrap_or_default())
    }

    /// Every ranked crate's fit that holds anything, by its id.
    pub async fn all_fits(&self) -> Result<BTreeMap<String, Fit>> {
        Ok(self.stored().await?.fits)
    }

    pub async fn set_fit(&self, id: &CrateId, fit: Fit) -> Result<()> {
        self.update(|s| {
            if fit.is_empty() {
                s.fits.remove(id.as_str());
            } else {
                s.fits.insert(id.as_str().to_string(), fit);
            }
            Ok(())
        })
        .await
    }

    /// Every fixed crate with conditions added to it, by `kept_id`.
    pub async fn all_added(&self) -> Result<BTreeMap<String, Vec<Condition>>> {
        Ok(self.stored().await?.added)
    }

    /// The conditions added to a fixed crate (decision 0083), by `kept_id` (none until some are).
    pub async fn added(&self, id: &CrateId) -> Result<Vec<Condition>> {
        Ok(self.stored().await?.added.get(id.as_str()).cloned().unwrap_or_default())
    }

    pub async fn set_added(&self, id: &CrateId, conditions: Vec<Condition>) -> Result<()> {
        self.update(|s| {
            s.put_added(id, conditions);
            Ok(())
        })
        .await
    }

    /// The tracks excluded from every automatic pick (their song ids).
    pub async fn excluded(&self) -> Result<Vec<String>> {
        Ok(self.stored().await?.excluded)
    }

    pub async fn set_excluded(&self, tracks: Vec<String>) -> Result<()> {
        self.update(|s| {
            s.excluded = tracks;
            Ok(())
        })
        .await
    }

    /// A crate's left-out list changed by `edit` from what it holds now, as one change: what it held and what it holds after,
    /// nothing written when they are the same (`crate_leave_out`'s change, and its undo's `before`).
    pub async fn edit_left_out(&self, id: &CrateId, edit: impl FnOnce(&LeftOut) -> LeftOut) -> Result<(LeftOut, LeftOut)> {
        self.edited(|s| s.left_out_of(id), |s, left| s.put_left_out(id, left), edit).await
    }

    /// A fixed crate's added conditions changed by `edit` from what they are now, by its `kept_id`, as one change: before and
    /// after, nothing written when they are the same (`crate_not_artist`'s change and its way back, and their undo's `before`).
    pub async fn edit_added(&self, id: &CrateId, edit: impl FnOnce(&[Condition]) -> Vec<Condition>) -> Result<(Vec<Condition>, Vec<Condition>)> {
        self.edited(|s| s.added.get(id.as_str()).cloned().unwrap_or_default(), |s, conditions| s.put_added(id, conditions), |before: &Vec<Condition>| edit(&before[..])).await
    }

    /// The account's excluded tracks changed by `edit` from what they are now, as one change: before and after, nothing written
    /// when they are the same (`exclude`'s change, and its undo's `before`).
    pub async fn edit_excluded(&self, edit: impl FnOnce(&[String]) -> Vec<String>) -> Result<(Vec<String>, Vec<String>)> {
        self.edited(|s| s.excluded.clone(), |s, tracks| s.excluded = tracks, |before: &Vec<String>| edit(&before[..])).await
    }

    async fn read(&self) -> Result<Stored> {
        let Some(path) = &self.path else { return Ok(Stored::default()) };
        match tokio::fs::read(path).await {
            Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("reading {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Stored::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    /// Writes `s` in the hold given (`hold`), the previous file kept as `.bak`, with what `follow` moved since the start followed in
    /// it: a change worked out from ids read before a move (an undo's) never brings back what went.
    async fn write_held(&self, memory: &mut Option<Stored>, mut s: Stored) -> Result<()> {
        s.follow(&self.followed.lock().unwrap_or_else(|p| p.into_inner()))?;
        self.written(memory, s).await
    }

    async fn written(&self, memory: &mut Option<Stored>, mut s: Stored) -> Result<()> {
        s.version = VERSION;
        // What each crate was before this write, for the change log (CT6).
        let before = match (self.teller.get(), memory.as_ref()) {
            (None, _) => None,
            (Some(_), Some(m)) => Some(kept_of(m)),
            (Some(_), None) => Some(kept_of(&self.read().await.unwrap_or_default())),
        };
        if let Some(path) = &self.path {
            let bytes = serde_json::to_vec_pretty(&s)?;
            if let Some(dir) = path.parent() {
                tokio::fs::create_dir_all(dir).await.context("making the crates' folder")?;
            }
            if tokio::fs::try_exists(path).await.unwrap_or(false) {
                tokio::fs::copy(path, path.with_extension("json.bak")).await.context("keeping the crates' previous version")?;
            }
            let tmp = path.with_extension("json.tmp");
            tokio::fs::write(&tmp, bytes).await.context("writing the crates")?;
            tokio::fs::rename(&tmp, path).await.context("writing the crates")?;
        }
        if let (Some(teller), Some(before)) = (self.teller.get(), before) {
            let told = cratarr_domain::live::told(&before, &kept_of(&s));
            if !told.is_empty() {
                teller(told);
            }
        }
        *memory = Some(s);
        Ok(())
    }

    /// Saves a crate: a new one (no id) gets one; a known id is changed. The name must be unique among crates and not a
    /// permanent crate's. Returns its id. Its rows (`CrateDef.off`) as they were: `save_with`.
    pub async fn save(&self, id: Option<&CrateId>, name: &str, conditions: Vec<Condition>) -> Result<String, String> {
        self.save_with(id, name, conditions, None).await
    }

    /// `save`, with the libraries the crate leaves out (CU19, R8): `None` keeps a known crate's as they were (a new one has none).
    pub async fn save_with(&self, id: Option<&CrateId>, name: &str, conditions: Vec<Condition>, off: Option<Vec<String>>) -> Result<String, String> {
        self.save_checked(id, name, conditions, off, &|| Ok(())).await
    }

    /// `save_with`, `check` heard first inside the store's one write (SCENARIOS-DC1b CT6, T-DC1b-19): what it refuses is refused and
    /// nothing written, and no other write lands between it and this one (an editor's stale check and its save, one step).
    #[allow(clippy::await_holding_invalid_type, reason = "a crate store's read-change-write: one hold, so no change lands between its read and its write")]
    pub async fn save_checked(
        &self,
        id: Option<&CrateId>,
        name: &str,
        conditions: Vec<Condition>,
        off: Option<Vec<String>>,
        check: &(dyn Fn() -> Result<(), String> + Send + Sync),
    ) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 100 {
            return Err("A crate needs a name (at most 100 characters).".into());
        }
        // A Bandcamp preview seeds no crate kept (decision 0071): it is not Cratarr's to keep.
        if conditions.iter().any(|c| matches!(&c.value, Value::Like { of, .. } if of.iter().any(|s| crate::bandcamp_ids::is_preview(s)))) {
            return Err(crate::bandcamp_ids::NOT_KEPT.into());
        }
        if let Some(c) = conditions.iter().find(|c| !is_axis(&c.axis)) {
            return Err(format!("Unknown axis: {}.", c.axis));
        }
        let mut memory = self.hold().await.map_err(|e| format!("{e:#}"))?;
        check()?;
        let mut s = memory.clone().unwrap_or_default();
        let crates = &mut s.crates;
        let taken = permanent().iter().chain(crates.iter()).any(|c| Some(c.id.as_str()) != id.map(CrateId::as_str) && c.name.eq_ignore_ascii_case(name));
        if taken {
            return Err("A crate with that name already exists.".into());
        }
        let id = match id {
            Some(id) => {
                let c = crates.iter_mut().find(|c| c.id == id.as_str()).ok_or("That crate does not exist (any more).")?;
                c.name = name.to_string();
                c.conditions = conditions;
                if let Some(off) = off {
                    c.off = rows_kept(off);
                }
                id.as_str().to_string()
            }
            None => {
                let id = new_id(crates);
                crates.push(CrateDef { id: id.clone(), name: name.to_string(), conditions, off: rows_kept(off.unwrap_or_default()) });
                id
            }
        };
        self.write_held(&mut memory, s).await.map_err(|e| format!("{e:#}"))?;
        Ok(id)
    }

    /// Puts a crate back as it was (an undo, decision 0026): replaced by its id, or added again. Refused when another
    /// crate has its name now.
    pub async fn put(&self, def: CrateDef) -> Result<(), String> {
        self.update(|s| {
            if s.crates.iter().any(|c| c.id != def.id && c.name.eq_ignore_ascii_case(&def.name)) {
                anyhow::bail!("Another crate has that name now; nothing was undone.");
            }
            match s.crates.iter_mut().find(|c| c.id == def.id) {
                Some(c) => *c = def,
                None => s.crates.push(def),
            }
            Ok(())
        })
        .await
        .map_err(|e| format!("{e:#}"))
    }

    #[allow(clippy::await_holding_invalid_type, reason = "a crate store's read-change-write: one hold, so no change lands between its read and its write")]
    pub async fn delete(&self, id: &CrateId) -> Result<bool> {
        let mut memory = self.hold().await?;
        let mut s = memory.clone().unwrap_or_default();
        let before = s.crates.len();
        s.crates.retain(|c| c.id != id.as_str());
        if s.crates.len() == before {
            return Ok(false);
        }
        self.write_held(&mut memory, s).await?;
        Ok(true)
    }
}

/// A short id no crate has: `c` and a number from the clock.
fn new_id(crates: &[CrateDef]) -> String {
    let mut n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(1);
    loop {
        let id = format!("c{n:x}");
        if !crates.iter().any(|c| c.id == id) && !is_permanent(&id) {
            return id;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    /// CU19's CR4: 0.17's crates.json (root's three shared crates of two to four conditions; an account's one), none holding `off`,
    /// reads as every library: each crate's rows none, and none written back when it is saved.
    #[tokio::test]
    async fn a_0_17_crate_reads_as_every_library() {
        let dir = std::env::temp_dir().join(format!("cratarr-cr4-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("users/dee")).unwrap();
        let genre = |g: &str| serde_json::json!({ "axis": "genre", "not": false, "value": { "kind": "any_of", "values": [g] } });
        let root = serde_json::json!({ "version": 1, "crates": [
            { "id": "c-1", "name": "Friday", "conditions": [genre("Dub"), genre("Reggae")] },
            { "id": "c-2", "name": "Late", "conditions": [genre("Jazz"), genre("Soul"), genre("Funk")] },
            { "id": "c-3", "name": "Long", "conditions": [genre("Ambient"), genre("Drone"), genre("Dub"), genre("Dark Ambient")] },
        ] });
        let dee = serde_json::json!({ "version": 1, "crates": [{ "id": "c-1", "name": "Mine", "conditions": [genre("Rock"), genre("Punk")] }] });
        std::fs::write(dir.join("crates.json"), root.to_string()).unwrap();
        std::fs::write(dir.join("users/dee/crates.json"), dee.to_string()).unwrap();
        for (path, n) in [(dir.join("crates.json"), 3), (dir.join("users/dee/crates.json"), 1)] {
            let store = CrateStore::at(Some(path.clone()));
            let crates = store.list().await.expect("0.17's file opens");
            assert_eq!(crates.len(), n);
            assert!(crates.iter().all(|c| c.off.is_empty()), "every library: {crates:?}");
            let first = &crates[0];
            store.save(Some(&cratarr_domain::ids::CrateId::from_raw(first.id.as_str())), &first.name, first.conditions.clone()).await.unwrap();
            assert!(!std::fs::read_to_string(&path).unwrap().contains("\"off\""), "none written back");
        }
        std::fs::remove_dir_all(dir).ok();
    }

    /// CU19's CR5, the store's half: a crate's rows naming a library since removed are kept as they are, without an error; what
    /// reads them ignores that key (`Library::folders_off`).
    #[tokio::test]
    async fn a_crates_off_list_meets_a_library_added_or_gone() {
        let store = CrateStore::at(None);
        let id = store.save_with(None, "Night", Vec::new(), Some(vec!["cratarr/1".into(), "cratarr/4".into(), "cratarr/1".into(), " ".into()])).await.unwrap();
        let night = store.list().await.unwrap().into_iter().find(|c| c.id == id).unwrap();
        assert_eq!(night.off, ["cratarr/1", "cratarr/4"], "each library once, none blank, as given");
        store.save(Some(&cratarr_domain::ids::CrateId::from_raw(id.as_str())), "Night", Vec::new()).await.unwrap();
        assert_eq!(store.list().await.unwrap()[0].off, ["cratarr/1", "cratarr/4"], "a change naming none keeps them");
    }

    use super::*;
        use cratarr_rules::{crates::Alike, crates::Avoid, crates::Condition, crates::Facts, crates::Favourites, crates::Fit, crates::LeftOut, crates::named_ids, crates::Value};

    /// An artist seed is the artist's own tracks by the catalogue's credits (3a-3, changed by design: by the credit's ids, no name
    /// map): "Air feat. Beck" credits Air and, featured, Beck; one credited on nothing here seeds nothing.
    #[test]
    fn an_artist_seed_finds_their_songs_by_the_id_the_library_makes() {
        use cratarr_library::ids;
        use std::collections::HashMap;
        let (credits, credit_names) = (cratarr_rules::crates::word_list([ids::artist(8), ids::artist(7)]), cratarr_rules::crates::word_list(["Air", "Beck"]));
        let files = vec![Facts { rel: "a.flac".into(), artists: vec!["Air feat. Beck".into()], credits, credit_names, ..Facts::default() }];
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let places = |id: i64| alike.seed_places(&ids::artist(id));
        assert_eq!(places(7), [0], "a featured credit");
        assert_eq!(places(8), [0], "its main artist");
        assert!(places(9).is_empty(), "credited on nothing here");
    }

    #[test]
    fn a_pictures_name_reads_back_as_its_crate() {
        assert_eq!(image_crate(&image_file("like:al-1")).as_deref(), Some("like:al-1"));
        assert_eq!(image_crate(&image_file("../x")).as_deref(), Some("../x"));
        assert_eq!(image_crate("c-12ab.jpg"), None, "one's own, by its own name");
        assert_eq!(image_crate("xylophone.jpg"), None, "no hex");
        assert_eq!(image_crate("xabc.jpg"), None, "half a byte");
        assert_eq!(image_crate("x41.jpg"), None, "one's own, whose name reads as hex");
    }

    #[tokio::test]
    async fn crates_are_kept_with_unique_names_and_stable_ids() {
        let dir = std::env::temp_dir().join(format!("cratarr-crates-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = CrateStore::new(dir.to_str());
        let rock = vec![Condition::new("genre", false, Value::AnyOf { values: vec!["rock".into()] })];
        let id = store.save(None, "Rock", rock.clone()).await.unwrap();
        assert!(store.save(None, "rock", rock.clone()).await.is_err(), "names are unique, case ignored");
        assert!(store.save(None, "Unlisted", rock.clone()).await.is_err(), "a permanent crate's name");
        assert_eq!(store.save(Some(&cratarr_domain::ids::CrateId::from_raw(id.as_str())), "Rock all", rock.clone()).await.unwrap(), id, "a rename keeps the id");
        assert_eq!(store.favourites(&cratarr_domain::ids::CrateId::from_raw(id.as_str())).await.unwrap(), Favourites::All, "a new crate takes them all");
        store.set_favourites(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), Favourites::Only).await.unwrap();
        store.set_favourites(&cratarr_domain::ids::CrateId::from_raw("unlisted"), Favourites::All).await.unwrap();
        let again = CrateStore::new(dir.to_str());
        assert_eq!(again.list().await.unwrap()[0].name, "Rock all", "kept in crates.json");
        assert_eq!(again.favourites(&cratarr_domain::ids::CrateId::from_raw(id.as_str())).await.unwrap(), Favourites::Only, "the setting too");
        assert_eq!(again.favourites(&cratarr_domain::ids::CrateId::from_raw("unlisted")).await.unwrap(), Favourites::All, "a permanent crate's as well");
        again.save(Some(&cratarr_domain::ids::CrateId::from_raw(id.as_str())), "Rock", rock.clone()).await.unwrap();
        assert_eq!(again.favourites(&cratarr_domain::ids::CrateId::from_raw(id.as_str())).await.unwrap(), Favourites::Only, "a change to the crate keeps it");
        // The favourite albums toggle (decision 0024, amended 2026-10-19): all until set, kept the same way.
        assert_eq!(again.favourite_albums(&cratarr_domain::ids::CrateId::from_raw(id.as_str())).await.unwrap(), Favourites::All, "all until set");
        again.set_favourite_albums(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), Favourites::None).await.unwrap();
        again.save(Some(&cratarr_domain::ids::CrateId::from_raw(id.as_str())), "Rock", rock.clone()).await.unwrap();
        assert_eq!(CrateStore::new(dir.to_str()).favourite_albums(&cratarr_domain::ids::CrateId::from_raw(id.as_str())).await.unwrap(), Favourites::None, "kept, and through a change");
        // Tracks and albums left out by hand: kept per crate, through a change of it; an empty list is none.
        let left = LeftOut { tracks: vec!["tr-1".into()], albums: vec!["al-1".into()] };
        again.set_left_out(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), left.clone()).await.unwrap();
        again.save(Some(&cratarr_domain::ids::CrateId::from_raw(id.as_str())), "Rock", rock.clone()).await.unwrap();
        assert_eq!(CrateStore::new(dir.to_str()).left_out(&cratarr_domain::ids::CrateId::from_raw(id.as_str())).await.unwrap(), left);
        assert_eq!(again.all_left_out().await.unwrap().get(&id).map(LeftOut::len), Some(2));
        again.set_left_out(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), LeftOut::default()).await.unwrap();
        assert!(again.all_left_out().await.unwrap().is_empty());
        // Excluded everywhere: one list for the account, kept.
        again.set_excluded(vec!["y.flac".into()]).await.unwrap();
        assert_eq!(CrateStore::new(dir.to_str()).excluded().await.unwrap(), vec!["y.flac".to_string()]);
        assert!(dir.join("crates.json.bak").exists(), "the version before kept");
        assert!(again.delete(&cratarr_domain::ids::CrateId::from_raw(id.as_str())).await.unwrap());
        assert!(again.list().await.unwrap().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The audit of 2026-12-10 (server data 1): one account's crate changes made at once each stay. Each reads and writes in one
    /// hold of the store, so none lands between another's read and its write to be written over. Seven at once: four crates'
    /// settings, a crate deleted, one put back (an undo) and one saved.
    #[tokio::test]
    async fn changes_made_at_once_each_stay() {
        let dir = std::env::temp_dir().join(format!("cratarr-crates-at-once-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let store = CrateStore::new(dir.to_str());
        let rock = vec![Condition::new("genre", false, Value::AnyOf { values: vec!["rock".into()] })];
        let old = CrateId::from_raw(store.save(None, "Old", rock.clone()).await.unwrap());
        let (ca, cb, cc) = (CrateId::from_raw("ca"), CrateId::from_raw("cb"), CrateId::from_raw("cc"));
        let left = LeftOut { tracks: vec!["tr-1".into()], albums: Vec::new() };
        let back = CrateDef { id: "cback".into(), name: "Back".into(), conditions: rock.clone(), off: Vec::new() };
        let (a, b, c, d, gone, put, new) = tokio::join!(
            store.set_favourites(&ca, Favourites::Only),
            store.set_favourite_albums(&cb, Favourites::None),
            store.set_left_out(&cc, left.clone()),
            store.set_excluded(vec!["x.flac".into()]),
            store.delete(&old),
            store.put(back),
            store.save(None, "New", rock.clone()),
        );
        for done in [a, b, c, d] {
            done.unwrap();
        }
        assert!(gone.unwrap(), "Old was there to delete");
        put.unwrap();
        let mut want = vec!["cback".to_string(), new.unwrap()];
        want.sort();
        for kept in [&store, &CrateStore::new(dir.to_str())] {
            assert_eq!(kept.favourites(&ca).await.unwrap(), Favourites::Only, "the favourites setting stays");
            assert_eq!(kept.favourite_albums(&cb).await.unwrap(), Favourites::None, "the favourite albums setting");
            assert_eq!(kept.left_out(&cc).await.unwrap(), left, "the tracks left out");
            assert_eq!(kept.excluded().await.unwrap(), ["x.flac"], "the tracks excluded");
            let mut ids: Vec<String> = kept.list().await.unwrap().into_iter().map(|c| c.id).collect();
            ids.sort();
            assert_eq!(ids, want, "Old deleted, Back put back, New saved");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The same for a change worked out from what the store holds (`crate_leave_out`, `exclude`, `crate_not_artist`): two tracks
    /// left out of one crate at once, two excluded at once and two artists left out of a fixed crate at once, each on a store just
    /// opened, all stay; the second worked out from what the first left, so each undo's `before` is what was there just before it.
    #[tokio::test]
    async fn changes_worked_out_at_once_each_stay() {
        let dir = std::env::temp_dir().join(format!("cratarr-crates-worked-out-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let id = cratarr_domain::ids::CrateId::from_raw("c1");
        let leave = |t: &'static str| move |l: &LeftOut| LeftOut { tracks: l.tracks.iter().cloned().chain([t.to_string()]).collect(), albums: l.albums.clone() };
        let store = CrateStore::new(dir.to_str());
        let (a, b) = tokio::join!(store.edit_left_out(&id, leave("tr-1")), store.edit_left_out(&id, leave("tr-2")));
        let (a, b) = (a.unwrap(), b.unwrap());
        let mut kept = CrateStore::new(dir.to_str()).left_out(&id).await.unwrap().tracks;
        kept.sort();
        assert_eq!(kept, ["tr-1", "tr-2"], "both left out");
        let mut befores = [a.0.tracks.len(), b.0.tracks.len()];
        befores.sort();
        assert_eq!(befores, [0, 1], "the second from the first's list: {a:?} {b:?}");
        let exclude = |t: &'static str| move |l: &[String]| l.iter().cloned().chain([t.to_string()]).collect::<Vec<String>>();
        let store = CrateStore::new(dir.to_str());
        let (x, y) = tokio::join!(store.edit_excluded(exclude("x.flac")), store.edit_excluded(exclude("y.flac")));
        x.unwrap();
        y.unwrap();
        let mut out = CrateStore::new(dir.to_str()).excluded().await.unwrap();
        out.sort();
        assert_eq!(out, ["x.flac", "y.flac"], "both excluded");
        let not = |artist: &'static str| move |c: &[Condition]| c.iter().cloned().chain([Condition::new("artist", true, Value::AnyOf { values: vec![artist.into()] })]).collect::<Vec<Condition>>();
        let fixed = cratarr_domain::ids::CrateId::from_raw("unlisted");
        let store = CrateStore::new(dir.to_str());
        let (p, q) = tokio::join!(store.edit_added(&fixed, not("Kite Theory")), store.edit_added(&fixed, not("Glass Harbour")));
        p.unwrap();
        q.unwrap();
        assert_eq!(CrateStore::new(dir.to_str()).added(&fixed).await.unwrap().len(), 2, "both artists left out");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn an_accounts_crates_are_its_own() {
        let dir = std::env::temp_dir().join(format!("cratarr-crates-ann-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (first, ann) = (CrateStore::new(dir.to_str()), CrateStore::of_account(dir.to_str(), &AccountId::from_raw("ann")));
        ann.save(None, "Late", Vec::new()).await.unwrap();
        assert!(dir.join("users/ann/crates.json").is_file(), "in her folder, made with her first crate");
        assert!(first.list().await.unwrap().is_empty(), "not the first administrator's");
        first.save(None, "Late", Vec::new()).await.unwrap();
        assert_eq!(ann.list().await.unwrap().len(), 1, "a name is unique among one's own only");
        std::fs::remove_dir_all(&dir).ok();
    }

    fn taken() -> Moved {
        Moved { ids: [("tr-5".to_string(), "tr-1".to_string())].into(), ..Default::default() }
    }

    fn seeded(of: &[&str]) -> Vec<Condition> {
        let of = of.iter().map(|s| s.to_string()).collect();
        vec![Condition::new("like", false, Value::Like { of, count: 20, min: None, own: None, mode: None, fresh: false, weights: Vec::new(), unlisted: false, records: false, avoid: Avoid::default() })]
    }

    /// A take names no crate, so it walks all of a store: lists, seeds, and what goes by a Sounds like's id. A stop before the mark
    /// goes over it again, and that second time must leave the file alone: `.bak` is the version before the last real change.
    #[tokio::test]
    async fn a_store_follows_a_take_once() {
        let dir = std::env::temp_dir().join(format!("cratarr-crates-take-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let store = CrateStore::new(dir.to_str());
        let id = store.save(None, "Late", seeded(&["tr-5", "al-1"])).await.unwrap();
        let left = LeftOut { tracks: vec!["tr-5".into(), "tr-1".into(), "tr-2".into()], albums: Vec::new() };
        store.set_left_out(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), left).await.unwrap();
        store.set_left_out(&cratarr_domain::ids::CrateId::from_raw("like:tr-5@50"), LeftOut { tracks: vec!["tr-2".into()], albums: Vec::new() }).await.unwrap();
        store.set_fit(&cratarr_domain::ids::CrateId::from_raw("like:tr-5"), Fit { rules: seeded(&["tr-5"]), dismissed: vec!["tempo".into()] }).await.unwrap();
        store.set_added(&cratarr_domain::ids::CrateId::from_raw("like:tr-5"), seeded(&["tr-5"])).await.unwrap();
        store.set_favourites(&cratarr_domain::ids::CrateId::from_raw("like:tr-5"), Favourites::Only).await.unwrap();
        store.set_excluded(vec!["tr-5".into(), "tr-9".into()]).await.unwrap();

        assert!(store.follow(&taken()).await.unwrap(), "what is excluded moved");
        for kept in [&store, &CrateStore::new(dir.to_str())] {
            assert_eq!(named_ids(&kept.list().await.unwrap()[0].conditions), ["tr-1", "al-1"], "its seed");
            assert_eq!(kept.left_out(&cratarr_domain::ids::CrateId::from_raw(id.as_str())).await.unwrap().tracks, ["tr-1", "tr-2"], "two ids of one track are one");
            assert_eq!(kept.left_out(&cratarr_domain::ids::CrateId::from_raw("like:tr-1@50")).await.unwrap().tracks, ["tr-2"], "its count stays with it");
            assert_eq!(named_ids(&kept.fit(&cratarr_domain::ids::CrateId::from_raw("like:tr-1")).await.unwrap().rules), ["tr-1"]);
            assert_eq!(named_ids(&kept.added(&cratarr_domain::ids::CrateId::from_raw("like:tr-1")).await.unwrap()), ["tr-1"]);
            assert_eq!(kept.favourites(&cratarr_domain::ids::CrateId::from_raw("like:tr-1")).await.unwrap(), Favourites::Only);
            assert_eq!(kept.excluded().await.unwrap(), ["tr-1", "tr-9"]);
            assert!(kept.left_out(&cratarr_domain::ids::CrateId::from_raw("like:tr-5@50")).await.unwrap().is_empty(), "no key left behind");
        }

        let read = |name: &str| std::fs::read(dir.join(name)).unwrap();
        let (file, before) = (read("crates.json"), read("crates.json.bak"));
        assert!(!store.follow(&taken()).await.unwrap(), "nothing moved, nothing told");
        assert_eq!((read("crates.json"), read("crates.json.bak")), (file.clone(), before.clone()), "nothing written");
        assert!(!CrateStore::new(dir.to_str()).follow(&taken()).await.unwrap(), "the same from the file alone");
        assert_eq!((read("crates.json"), read("crates.json.bak")), (file, before));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn a_store_nobody_opened_follows_from_its_file() {
        let dir = std::env::temp_dir().join(format!("cratarr-crates-closed-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        CrateStore::new(dir.to_str()).set_excluded(vec!["tr-5".into()]).await.unwrap();
        assert!(CrateStore::new(dir.to_str()).follow(&taken()).await.unwrap());
        assert_eq!(CrateStore::new(dir.to_str()).excluded().await.unwrap(), ["tr-1"]);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A store with no file makes none by following: an account with no crates stays one.
    #[tokio::test]
    async fn following_makes_no_file_for_a_store_with_nothing_in_it() {
        let dir = std::env::temp_dir().join(format!("cratarr-crates-none-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!CrateStore::of_account(dir.to_str(), &AccountId::from_raw("ann")).follow(&taken()).await.unwrap());
        assert!(!dir.join("users").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `crate_leave_out` reads the list, works out the new one and sets it. A take that lands between must not lose to it: what it
    /// sets holds the id that went, and nothing would ever follow that id again.
    #[tokio::test]
    async fn a_change_that_read_before_a_take_does_not_bring_its_id_back() {
        let store = CrateStore::new(None);
        store.set_left_out(&cratarr_domain::ids::CrateId::from_raw("c1"), LeftOut { tracks: vec!["tr-5".into()], albums: Vec::new() }).await.unwrap();
        store.set_excluded(vec!["tr-5".into()]).await.unwrap();
        let (mut read, mut excluded) = (store.left_out(&cratarr_domain::ids::CrateId::from_raw("c1")).await.unwrap(), store.excluded().await.unwrap());
        store.follow(&taken()).await.unwrap();
        read.tracks.push("tr-2".into());
        excluded.push("tr-3".into());
        store.set_left_out(&cratarr_domain::ids::CrateId::from_raw("c1"), read).await.unwrap();
        store.set_excluded(excluded).await.unwrap();
        assert_eq!(store.left_out(&cratarr_domain::ids::CrateId::from_raw("c1")).await.unwrap().tracks, ["tr-1", "tr-2"]);
        assert_eq!(store.excluded().await.unwrap(), ["tr-1", "tr-3"]);
    }

    #[test]
    fn own_favourite_changes_are_numbered_per_server_and_dropped_once_heard() {
        // Its own server names: the log is shared by every test.
        let before = favourite_changes_made();
        favourite_changed(None, "test-a", "t1", true);
        favourite_changed(None, "test-b", "t2", true);
        favourite_changed(None, "test-a", "t1", false);
        assert_eq!(favourite_changes_since(None, "test-a", before), vec![("t1".to_string(), true), ("t1".to_string(), false)]);
        let held = favourite_changes_made();
        favourite_changed(None, "test-a", "t3", true);
        favourite_changes_held(None, "test-a", held);
        assert_eq!(favourite_changes_since(None, "test-a", before), vec![("t3".to_string(), true)]);
        assert_eq!(favourite_changes_since(None, "test-b", before), vec![("t2".to_string(), true)]);
    }
}
