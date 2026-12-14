//! 0.18's step over the name-keyed stores DC3a's parts `names` and `artists` do not hold (SCENARIOS-DC3 UPG.1, T-DC3-14): store by
//! store, each its own part with its own mark, after `names` (entries resolve against the names shown) and `artists` (the Out store).
//! What each old key becomes is `cratarr_domain::upgrade`'s; here the stores are read, the decisions called and the results written.
//!
//! - **`crates`** (UPG.4, F54.7, T-DC3-36): every account's crates, their fits and the conditions added to fixed crates, each "Artist
//!   is" said by a name kept by what it matched in 0.17 (its artists, else its own list), a dismissed artist trait by every artist of
//!   its key; a seed whose 0.17 fan-out reached its namesakes listed. Each store in one hold of it, its file written beside and
//!   renamed, the old kept once as `crates.json.017`; the mark in the user data's migration report once every store is.
//! - **`preferences`** (UPG.4): the filters and the crate drafts the same way, in the user data's one transaction with its mark.
//! - **`filters`** (SCENARIOS-DC1b UG1, T-DC1b-32): each account's filters, kept per page or panel kind in 0.17, onto 0.18's places
//!   by the rules' one rule (`lists::filters_018`, which the 0.18 page reads a device's copy by too); what it drops named in its
//!   report; in the user data's one transaction with its mark, each row it changed changed now.
//! - **`journal`** (UPG.3, T-DC3-19): each kept change naming an artist rewritten to what its store's entries became; one the step
//!   cannot read kept as `stale`, its Undo refused in words; in the journal's one transaction with its mark there.
//! - **`stamps`** (UPG.5, 0087): one last-change stamp per artist, a name's resolved as 0.17 took it, the latest kept, logged anew.
//! - **`queues`** (UPG.7, T-DC3-22): Autoplay within an artist by name, to what plays, else the bare name's.
//! - **`discogs`** (UPG.8, T-DC3-20, T-DC3-8): Discogs' facts by a name's key, to the artist holding their id, else unshown on each.
//! - **`photos`** (UPG.9, T-DC3-20): the artist store's photos, keyed `mbid:` or `name:` by 0.17's two builders, onto artist ids as
//!   candidates (`decide::photo_places`), a row namesakes shared unshown on each, Discover's by its name; in the artist store's one
//!   transaction with its mark there, its report copied into the user data's migration report.
//! - **`served`** (UPG.12): a report only: per pair of one 0.17 name split by id and per ghost, the rows each id holds; nothing moves.
//! - **`pictures`** (SCENARIOS-DC1b UG4, T-DC1b-31): 0.17's shared crate pictures to each account's own (`crate-images/<account>/`):
//!   a fixed crate's copied to every account, an own crate's to the accounts whose crates hold its id (several listed), one no account
//!   holds kept aside in `crate-images/.017/` and listed; what an account set since stays. The mark once the shared folder is empty.
//! - **`playlist_keys`** (SCENARIOS-DC1b UG3): each account's pins kept by a playlist's 0.15 key (its name, `owner/name` another's)
//!   kept by the id it leads to (`decide::playlist_key_018`, `pinned_018`), each in its place, with the mark in one transaction. The
//!   sync's links stay as kept: by the first administrator's playlist's name, which the sync and the media servers' copies go by and
//!   a rename carries (PK8, DC1b.2), the sheet reaching them by its id. What a device keeps by a key (its `crateViews`) stays the
//!   device's: it follows `/api/playlists/moved` at its first read.
//!
//! Nothing is asked of any service. A part that fails stops the step, naming itself; one done before is passed over.

use cratarr_domain::ids::ArtistId;
use cratarr_domain::ids::AccountId;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use anyhow::{Context, Result};
use cratarr_domain::upgrade::{self as decide, Hid, Library017, Place};
use serde_json::{Value as Json, json};

use super::super::App;
use cratarr_store::catalogue::step_018::own_list;
use cratarr_served::serve::Serve;
use cratarr_library::ids;

/// What a test cuts a part by: heard after the part's writes and before its mark, by the part's name.
pub type Cut = Arc<dyn Fn(&str) -> Result<()> + Send + Sync>;

/// The parts' marks, in the order they run (each in the store it writes, or the user data's migration report for a file's).
pub const CRATES: &str = "018:crates";
pub const PREFERENCES: &str = "018:preferences";
pub const FILTERS: &str = "018:filters";
pub const JOURNAL: &str = "018:journal";
pub const STAMPS: &str = "018:stamps";
pub const QUEUES: &str = "018:queues";
pub const DISCOGS: &str = "018:discogs";
pub const PHOTOS: &str = cratarr_records::app::artists::PHOTOS;
pub const SERVED: &str = "018:served";
pub const PICTURES: &str = "018:pictures";
pub const PLAYLIST_KEYS: &str = "018:playlist_keys";
pub const STORES: [&str; 11] = [CRATES, PREFERENCES, FILTERS, JOURNAL, STAMPS, QUEUES, DISCOGS, PHOTOS, SERVED, PICTURES, PLAYLIST_KEYS];

/// The report's name of a part.
fn store_of(part: &str) -> &str {
    part.strip_prefix("018:").unwrap_or(part)
}

/// What the parts that resolve names read once: 0.17's library, each live artist's 0.17 name, and the labels here by their bare key
/// (UPG.10).
struct Read {
    lib: Library017,
    names: Vec<(i64, String)>,
    labels: BTreeMap<String, Vec<i64>>,
}

/// One part's counts, as the report says them: the entries resolved to one artist, to several, left by name (T-NAMES-8), kept as
/// their own lists (each listed), and kept unshown.
#[derive(Default)]
struct Counts {
    one: u64,
    several: u64,
    by_name: u64,
    lists: Vec<Json>,
}

impl Counts {
    fn json(&self) -> Json {
        json!({ "one": self.one, "several": self.several, "by name": self.by_name, "lists": self.lists })
    }
}

impl Read {
    /// An entry said by a name as it is kept from now on: what it matched in 0.17 (`decide::hid`), its artists by id and its own list;
    /// none matched, by the name (T-NAMES-8). An id stays itself. `row`: the report's row of an entry kept as its own list.
    fn entry(&self, value: &str, counts: &mut Counts, row: &dyn Fn(&str, &Hid) -> Json) -> Vec<String> {
        if cratarr_rules::excluded_artists::by_id(value) {
            return vec![value.to_string()];
        }
        let key = cratarr_rules::excluded_artists::key(value);
        let Some(h) = decide::hid(&self.lib, &key) else {
            counts.by_name += 1;
            return vec![value.to_string()];
        };
        match h.artists.len() {
            0 => {}
            1 => counts.one += 1,
            _ => counts.several += 1,
        }
        if h.listed() {
            counts.lists.push(row(value, &h));
        }
        h.artist_ids().into_iter().map(ids::artist).chain(own_list(&h)).collect()
    }

    /// A label word as it is kept from now on (UPG.10, `label::word`): every label of its bare key by id, else by name (none made).
    fn label_word(&self, value: &str) -> Vec<String> {
        if ids::label_number(value).is_some() {
            return vec![value.to_string()];
        }
        let of_key = self.labels.get(&cratarr_domain::identity::bare_key(value.trim())).map_or(&[][..], Vec::as_slice);
        match cratarr_domain::label::word(of_key) {
            cratarr_domain::label::Word::Labels(labels) => labels.into_iter().map(ids::label).collect(),
            cratarr_domain::label::Word::Name => vec![value.to_string()],
        }
    }

    /// A list of conditions as the stores keep them (JSON): each "Artist is" value said by a name kept by what it matched, each
    /// "Label is" by the labels of its bare key (UPG.10).
    fn conditions(&self, list: &mut Json, counts: &mut Counts, row: &dyn Fn(&str, &Hid) -> Json) {
        for c in list.as_array_mut().into_iter().flatten() {
            if c.get("axis").and_then(Json::as_str) == Some("label") {
                let Some(values) = c.pointer_mut("/value/values").and_then(Json::as_array_mut) else { continue };
                let mut now: Vec<Json> = Vec::with_capacity(values.len());
                for v in values.drain(..) {
                    let kept: Vec<Json> = match v.as_str() {
                        Some(said) => self.label_word(said).into_iter().map(Json::from).collect(),
                        None => vec![v],
                    };
                    for k in kept {
                        if !now.contains(&k) {
                            now.push(k);
                        }
                    }
                }
                *values = now;
                continue;
            }
            if c.get("axis").and_then(Json::as_str) != Some("artist") {
                continue;
            }
            let Some(values) = c.pointer_mut("/value/values").and_then(Json::as_array_mut) else { continue };
            let mut now: Vec<Json> = Vec::with_capacity(values.len());
            for v in values.drain(..) {
                let kept = match v.as_str() {
                    Some(said) => self.entry(said, counts, row).into_iter().map(Json::from).collect(),
                    None => vec![v],
                };
                for k in kept {
                    if !now.contains(&k) {
                        now.push(k);
                    }
                }
            }
            *values = now;
        }
    }

    /// Fit's dismissed traits: an artist's by name (`artist:<name>`, 0.17's) as every artist of its key (`artist:ar-<n>`), still
    /// dismissed; one of no artist here stays. How many were.
    fn dismissed(&self, list: &mut Json) -> u64 {
        let Some(keys) = list.as_array_mut() else { return 0 };
        let mut n = 0;
        let mut now: Vec<Json> = Vec::with_capacity(keys.len());
        for k in keys.drain(..) {
            let artists = k.as_str().and_then(|s| s.strip_prefix("artist:")).filter(|name| !cratarr_rules::excluded_artists::by_id(name)).map(|name| decide::trait_artists(&self.lib, name)).unwrap_or_default();
            let kept: Vec<Json> = if artists.is_empty() { vec![k] } else { artists.into_iter().map(|a| Json::from(format!("artist:{}", ids::artist(a)))).collect() };
            n += u64::from(kept.len() > 1 || kept.first().and_then(Json::as_str).is_some_and(|s| s.starts_with("artist:ar-")));
            for k in kept {
                if !now.contains(&k) {
                    now.push(k);
                }
            }
        }
        *keys = now;
        n
    }

    /// A seed `like:ar-<n>[@count]` whose 0.17 fan-out reached its namesakes (T-DC3-15): the artists it played then.
    fn seed(&self, id: &str) -> Option<Vec<i64>> {
        let item = id.strip_prefix("like:")?;
        let item = item.split_once('@').map_or(item, |(i, _)| i);
        let artist = ids::artist_number(item)?;
        let before = decide::namesakes_017(&self.names, artist);
        (before.len() > 1).then_some(before)
    }
}

/// Every store's part not done before, in order: each part's report by its store's name (`crates`, `preferences`, `filters`, `journal`,
/// `stamps`, `queues`, `discogs`, `served`, `pictures`); none where every part was done before. A part that fails stops the step, naming itself.
pub async fn step_018_stores(app: &App, after: Cut) -> Result<Option<Json>> {
    let served = app.served.clone().context("0.18's step reads Cratarr's own library")?;
    let (s, j, photo_store) = (served.clone(), app.journal.clone(), app.artists.clone());
    let done: Vec<bool> = cratarr_core::run::spawn_blocking(move || -> Result<Vec<bool>> {
        STORES
            .iter()
            .map(|p| {
                Ok(match *p {
                    JOURNAL => j.step_mark(p)?.is_some(),
                    // Its mark in the artist store, beside its rows; none without a store (no data folder): nothing to move.
                    PHOTOS => photo_store.as_ref().map_or(Ok(true), |store| store.step_done())?,
                    _ => s.userdata.migration_part(p)?.is_some(),
                })
            })
            .collect()
    })
    .await??;
    if done.iter().all(|d| *d) {
        return Ok(None);
    }
    let s = served.clone();
    let read = Arc::new(
        cratarr_core::run::spawn_blocking(move || -> Result<Read> {
            let cat = s.catalogue();
            Ok(Read { lib: cat.library_017()?, names: cat.names_017()?.into_iter().collect(), labels: cat.labels_by_key()? })
        })
        .await??,
    );
    let mut report = serde_json::Map::new();
    for (part, done) in STORES.iter().zip(done) {
        if done {
            continue;
        }
        let one = match *part {
            CRATES => crates(app, &served, &read, &after).await,
            PREFERENCES => blocking(&served, &read, &after, preferences).await,
            FILTERS => blocking(&served, &read, &after, filters).await,
            JOURNAL => journal(app, &served, &read, &after).await,
            STAMPS => blocking(&served, &read, &after, stamps).await,
            QUEUES => queues(app, &served, &read, &after).await,
            DISCOGS => blocking(&served, &read, &after, discogs).await,
            PICTURES => pictures(app, &served, &after).await,
            PLAYLIST_KEYS => playlist_keys(app, &served, &after).await,
            PHOTOS => photos(app, &served, &read, &after).await,
            _ => blocking(&served, &read, &after, served_ids).await,
        }
        .with_context(|| format!("0.18's step, part {}", store_of(part)))?;
        report.insert(store_of(part).to_string(), one);
    }
    Ok(Some(Json::Object(report)))
}

/// The part `pictures` (UG4): each picture's accounts decided by `cratarr_domain::upgrade::picture_018`, the files copied there, the
/// shared one removed last.
async fn pictures(app: &App, served: &Arc<Serve>, after: &Cut) -> Result<Json> {
    let mut report = json!({ "moved": 0, "copied": 0, "several": [], "unclaimed": [] });
    if let Some(root) = app.playlists.lib().data_dir().map(|d| std::path::PathBuf::from(d).join("crate-images")) {
        let owner = served.users.owner().unwrap_or_default();
        let accounts = served.users.names();
        let mut holders: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (account, store) in app.playlists.crate_stores().every() {
            let who = account.unwrap_or_else(|| owner.clone());
            for c in store.list().await? {
                holders.entry(c.id).or_default().push(who.clone());
            }
        }
        let (r, a) = (report.clone(), accounts.clone());
        report = cratarr_core::run::spawn_blocking(move || pictures_moved(&root, &holders, &a, r)).await??;
    }
    after(PICTURES)?;
    let (s, r) = (served.clone(), report.clone());
    cratarr_core::run::spawn_blocking(move || s.userdata.set_migration_part(PICTURES, &r)).await??;
    Ok(report)
}

/// The part `playlist_keys` (UG3): each account's pins, from 0.15's keys to the playlists' ids.
async fn playlist_keys(app: &App, served: &Arc<Serve>, after: &Cut) -> Result<Json> {
    let moved: BTreeMap<String, String> = app.playlists.lib().playlists_db().playlists_moved()?.into_iter().collect();
    // The user data's reads at once, on the blocking pool (ST1c2).
    let s = served.clone();
    let (pins, theirs) = cratarr_core::run::spawn_blocking(move || -> Result<_> { Ok((s.userdata.preference_rows(&["pinned"])?, s.userdata.playlists_018(&AccountId::from_raw(""))?)) }).await??;
    let mut changed = Vec::new();
    for (account, key, value) in pins {
        let Some(was) = value.as_array().and_then(|l| l.iter().map(|v| v.as_str().map(str::to_string)).collect::<Option<Vec<String>>>()) else { continue };
        let now = decide::pinned_018(&was, &moved);
        if now != was {
            changed.push((account, key, json!(now)));
        }
    }
    // UG3's link half (the ruling, DC1b.6): the sync's rows, kept by the first administrator's playlists' names in
    // 0.17, kept by their ids; a name no playlist had dropped and listed. Once: a second run finds only ids.
    let (links, dropped) = app.playlists.sync().state().rekey_018(&|key| decide::link_key_018(key, &theirs))?;
    let report = json!({ "pins": changed.iter().map(|(a, _, _)| a.clone()).collect::<Vec<_>>(), "links": { "moved": links, "dropped": dropped } });
    let (s, r, a) = (served.clone(), report.clone(), after.clone());
    cratarr_core::run::spawn_blocking(move || s.userdata.step_018_preferences(PLAYLIST_KEYS, &changed, &r, &|| a(PLAYLIST_KEYS))).await??;
    Ok(report)
}

/// `pictures`' files: each shared `<id>.jpg` (or `x<hex>.jpg`) in `root` copied to its accounts' folders (an account's own picture,
/// set since 0.18 began, kept), then removed. Blocking.
fn pictures_moved(root: &std::path::Path, holders: &BTreeMap<String, Vec<String>>, accounts: &[String], mut report: Json) -> Result<Json> {
    use cratarr_domain::upgrade::{PictureFate, picture_018};
    let Ok(dir) = std::fs::read_dir(root) else { return Ok(report) };
    let mut files: Vec<String> = dir.flatten().filter(|e| e.path().is_file()).filter_map(|e| e.file_name().into_string().ok()).filter(|f| f.ends_with(".jpg")).collect();
    files.sort();
    let folder = |account: &str| root.join(cratarr_store::crates::image_file(account).trim_end_matches(".jpg"));
    let all: Vec<&str> = accounts.iter().map(String::as_str).collect();
    for file in files {
        let id = cratarr_store::crates::image_crate(&file).unwrap_or_else(|| file.trim_end_matches(".jpg").to_string());
        let held: Vec<&str> = holders.get(&id).map(|h| h.iter().map(String::as_str).collect()).unwrap_or_default();
        let from = root.join(&file);
        match picture_018(cratarr_rules::crates::is_fixed(&id), &held, &all) {
            PictureFate::To(to) => {
                for account in &to {
                    let at = folder(account);
                    std::fs::create_dir_all(&at).with_context(|| format!("{}'s crate pictures", account))?;
                    if !at.join(&file).exists() {
                        std::fs::copy(&from, at.join(&file)).with_context(|| format!("{file} to {account}"))?;
                    }
                }
                let key = if to.len() == 1 { "moved" } else { "copied" };
                report[key] = (report[key].as_u64().unwrap_or(0) + 1).into();
                if to.len() > 1 && !cratarr_rules::crates::is_fixed(&id) {
                    report["several"].as_array_mut().into_iter().for_each(|l| l.push(json!({ "crate": id, "accounts": to })));
                }
            }
            PictureFate::Unclaimed => {
                let aside = root.join(".017");
                std::fs::create_dir_all(&aside)?;
                std::fs::copy(&from, aside.join(&file)).with_context(|| format!("{file} kept aside"))?;
                report["unclaimed"].as_array_mut().into_iter().for_each(|l| l.push(json!(file)));
            }
        }
        std::fs::remove_file(&from).with_context(|| format!("{file} left the shared folder"))?;
    }
    Ok(report)
}

/// A part that reads and writes only the user data and the catalogue, on a blocking thread.
async fn blocking(served: &Arc<Serve>, read: &Arc<Read>, after: &Cut, part: fn(&Serve, &Read, &Cut) -> Result<Json>) -> Result<Json> {
    let (s, r, a) = (served.clone(), read.clone(), after.clone());
    cratarr_core::run::spawn_blocking(move || part(&s, &r, &a)).await?
}

/// The part `crates` (UPG.4, F54.7): every account's store, each in one hold of it.
async fn crates(app: &App, served: &Arc<Serve>, read: &Read, after: &Cut) -> Result<Json> {
    let owner = served.users.owner().unwrap_or_default();
    let mut counts = Counts::default();
    let (mut dismissed, mut seeds): (u64, BTreeMap<String, Vec<i64>>) = (0, BTreeMap::new());
    for (account, store) in app.playlists.crate_stores().every() {
        let who = account.unwrap_or_else(|| owner.clone());
        store
            .upgrade_018(|v| {
                let row = |crate_id: &str| {
                    let (who, crate_id) = (who.clone(), crate_id.to_string());
                    move |said: &str, h: &Hid| json!({ "account": who, "crate": crate_id, "entry": said, "records": own_list(h) })
                };
                for c in v.get_mut("crates").and_then(Json::as_array_mut).into_iter().flatten() {
                    let id = c.get("id").and_then(Json::as_str).unwrap_or_default().to_string();
                    if let Some(list) = c.get_mut("conditions") {
                        read.conditions(list, &mut counts, &row(&id));
                    }
                    for like in c.get("conditions").and_then(Json::as_array).into_iter().flatten().filter_map(|c| c.pointer("/value/of").and_then(Json::as_array)).flatten() {
                        if let Some(before) = like.as_str().and_then(|s| read.seed(&format!("like:{s}"))) {
                            seeds.insert(format!("like:{}", like.as_str().unwrap_or_default()), before);
                        }
                    }
                }
                for (id, fit) in v.get_mut("fits").and_then(Json::as_object_mut).into_iter().flatten() {
                    if let Some(rules) = fit.get_mut("rules") {
                        read.conditions(rules, &mut counts, &row(id));
                    }
                    if let Some(list) = fit.get_mut("dismissed") {
                        dismissed += read.dismissed(list);
                    }
                }
                for (id, added) in v.get_mut("added").and_then(Json::as_object_mut).into_iter().flatten() {
                    read.conditions(added, &mut counts, &row(id));
                }
                // The seeds a store keeps by a crate's id.
                for map in ["favourites", "favourite_albums", "left_out", "left_out_albums", "fits", "added"] {
                    for id in v.get(map).and_then(Json::as_object).into_iter().flat_map(|m| m.keys()) {
                        if let Some(before) = read.seed(id) {
                            seeds.insert(id.split_once('@').map_or(id.as_str(), |(i, _)| i).to_string(), before);
                        }
                    }
                }
                Ok(())
            })
            .await?;
    }
    let mut report = counts.json();
    report["dismissed"] = dismissed.into();
    report["seeds"] = seeds.into_iter().map(|(seed, before)| json!({ "seed": seed, "before": before.into_iter().map(ids::artist).collect::<Vec<_>>() })).collect();
    after(CRATES)?;
    let (s, r) = (served.clone(), report.clone());
    cratarr_core::run::spawn_blocking(move || s.userdata.set_migration_part(CRATES, &r)).await??;
    Ok(report)
}

/// The part `preferences` (UPG.4): the filters and the crate drafts.
fn preferences(served: &Serve, read: &Read, after: &Cut) -> Result<Json> {
    let mut counts = Counts::default();
    let mut changed = Vec::new();
    for (account, key, mut value) in served.userdata.preference_rows(&["filters", "crate_drafts"])? {
        let was = value.clone();
        let row = |said: &str, h: &Hid| json!({ "account": account, "preference": key, "entry": said, "records": own_list(h) });
        for one in value.as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
            if let Some(list) = one.get_mut("conditions") {
                read.conditions(list, &mut counts, &row);
            }
        }
        if value != was {
            changed.push((account, key, value));
        }
    }
    let report = counts.json();
    served.userdata.step_018_preferences(PREFERENCES, &changed, &report, &|| after(PREFERENCES))?;
    Ok(report)
}

/// The part `filters` (UG1): each account's `filters` row onto 0.18's places (`lists::filters_018`), the switches by their keys, the
/// conditions as the part `preferences` left them; the report names what it dropped, per account, and nothing else. A row that
/// cannot be read as filters is left as it is and named.
fn filters(served: &Serve, _: &Read, after: &Cut) -> Result<Json> {
    use cratarr_rules::lists::{Filter, filters_018};
    let (mut changed, mut dropped) = (Vec::new(), Vec::new());
    for (account, key, value) in served.userdata.preference_rows(&["filters"])? {
        let Ok(old) = serde_json::from_value::<BTreeMap<String, Filter<Json>>>(value.clone()) else {
            dropped.push(json!({ "account": account, "unread": true }));
            continue;
        };
        let moved = filters_018(old);
        for d in &moved.dropped {
            let mut row = serde_json::to_value(d)?;
            row["account"] = account.clone().into();
            dropped.push(row);
        }
        let now = serde_json::to_value(&moved.filters)?;
        if now != value {
            changed.push((account, key, now));
        }
    }
    let report = json!({ "dropped": dropped });
    served.userdata.step_018_preferences(FILTERS, &changed, &report, &|| after(FILTERS))?;
    Ok(report)
}

/// The part `journal` (UPG.3): each kept change naming an artist by name rewritten to what its store's entries became.
async fn journal(app: &App, served: &Arc<Serve>, read: &Read, after: &Cut) -> Result<Json> {
    let rows = app.journal.change_rows()?;
    let mut counts = Counts::default();
    let (mut rewritten, mut stale) = (Vec::new(), Vec::new());
    for (id, text) in rows {
        let Ok(mut v) = serde_json::from_str::<Json>(&text) else {
            stale.push(id);
            rewritten.push((id, json!({ "kind": "stale", "was": text }).to_string()));
            continue;
        };
        let was = v.clone();
        let row = |said: &str, h: &Hid| json!({ "change": format!("c{id}"), "entry": said, "records": own_list(h) });
        let kind = v.get("kind").and_then(Json::as_str).map(str::to_string);
        match kind.as_deref() {
            Some("artist_out") if v.get("entries").is_none() => match (was["user"].as_str(), was["key"].as_str(), was["name"].as_str(), was["out"].as_bool()) {
                (Some(user), Some(key), Some(name), Some(out)) => {
                    let entries: Vec<Json> = match decide::hid(&read.lib, key) {
                        Some(h) => {
                            match h.artists.len() {
                                0 => {}
                                1 => counts.one += 1,
                                _ => counts.several += 1,
                            }
                            let list = own_list(&h);
                            let mut e: Vec<Json> = h.artist_ids().into_iter().map(|a| json!({ "key": ids::artist(a) })).collect();
                            if !list.is_empty() {
                                counts.lists.push(row(name, &h));
                                e.push(json!({ "key": key, "records": list }));
                            }
                            e
                        }
                        None => {
                            counts.by_name += 1;
                            vec![json!({ "key": key })]
                        }
                    };
                    v = json!({ "kind": "artist_out", "user": user, "entries": entries, "name": name, "out": out });
                }
                _ => {
                    stale.push(id);
                    v = json!({ "kind": "stale", "was": was.clone() });
                }
            },
            Some("crate") => {
                for side in ["before", "after"] {
                    if let Some(list) = v.get_mut(side).and_then(|d| d.get_mut("conditions")) {
                        read.conditions(list, &mut counts, &row);
                    }
                }
            }
            Some("added") => {
                for side in ["before", "after"] {
                    if let Some(list) = v.get_mut(side) {
                        read.conditions(list, &mut counts, &row);
                    }
                }
            }
            _ => {}
        }
        if v != was {
            rewritten.push((id, v.to_string()));
        }
    }
    let mut report = counts.json();
    report["stale"] = stale.iter().map(|id| format!("c{id}")).collect();
    let (j, r, a) = (app.journal.clone(), report.clone(), after.clone());
    cratarr_core::run::spawn_blocking(move || j.step_018_changes(JOURNAL, &rewritten, &r.to_string(), &|| a(JOURNAL))).await??;
    let (s, r) = (served.clone(), report.clone());
    cratarr_core::run::spawn_blocking(move || s.userdata.set_migration_part(JOURNAL, &r)).await??;
    Ok(report)
}

/// The part `stamps` (UPG.5): one last-change stamp per artist of Cratarr's own, a name's resolved as 0.17 took it (the key's first),
/// the latest kept.
fn stamps(served: &Serve, read: &Read, after: &Cut) -> Result<Json> {
    let own = cratarr_base::source::cratarr::KIND.id;
    let prefix = format!("artist:{own}/");
    let (mut by_name, mut gone) = (0u64, Vec::new());
    let mut groups: BTreeMap<(String, String), Vec<(i64, i64)>> = BTreeMap::new();
    let mut touched: BTreeSet<(String, String)> = BTreeSet::new();
    for (account, kind, item, at) in served.userdata.artist_stamps()? {
        let Some(said) = item.strip_prefix(&prefix) else { continue };
        let artist = match ids::artist_number(said) {
            Some(a) => a,
            None => match decide::first_of_017(&read.names, said) {
                Some(a) => {
                    gone.push((account.clone(), kind.clone(), item.clone()));
                    touched.insert((account.clone(), kind.clone()));
                    a
                }
                None => {
                    by_name += 1;
                    continue;
                }
            },
        };
        groups.entry((account, kind)).or_default().push((artist, at));
    }
    let mut kept = Vec::new();
    for ((account, kind), stamps) in groups.into_iter().filter(|(g, _)| touched.contains(g)) {
        for (artist, at) in decide::latest_stamps(&stamps) {
            kept.push((account.clone(), kind.clone(), format!("{prefix}{}", ids::artist(artist)), at));
        }
    }
    let report = json!({ "resolved": gone.len(), "by name": by_name, "stamps": kept.len() });
    served.userdata.step_018_stamps(STAMPS, &gone, &kept, &report, &|| after(STAMPS))?;
    Ok(report)
}

/// The part `queues` (UPG.7): Autoplay within an artist by name, to what its queue plays, else the bare name's.
async fn queues(app: &App, served: &Arc<Serve>, read: &Read, after: &Cut) -> Result<Json> {
    // The players' queues resolved off the async workers (SCENARIOS-ST1.6): each name asks the library and the catalogue.
    let (s, a, play_on, artists) = (served.clone(), after.clone(), app.play_on.clone(), read.lib.artists.clone());
    let resolved = cratarr_core::run::spawn_blocking(move || {
        let resolve = |name: &str, song: Option<&str>| -> Option<String> {
            let credited: Vec<i64> = song
                .and_then(|song| s.library.songs_by_id(&[song.to_string()]).ok())
                .into_iter()
                .flatten()
                .flat_map(|t| t.artists.into_iter().chain(t.album_artists).map(|a| a.id))
                .filter_map(|id| ids::artist_number(&id))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let playing: Vec<(i64, Vec<String>)> = credited.into_iter().map(|a| (a, artists.get(&a).map(|(n, _)| n.clone()).unwrap_or_default())).collect();
            let bare = s.catalogue().artist_of(name).ok().flatten();
            decide::within_017(name, &playing, bare).map(ids::artist)
        };
        play_on.step_018_within(&resolve, &|| a(QUEUES))
    })
    .await??;
    let report = json!({ "resolved": resolved.into_iter().map(|(player, name, artist)| json!({ "player": player, "name": name, "artist": artist })).collect::<Vec<_>>() });
    let (s, r) = (served.clone(), report.clone());
    cratarr_core::run::spawn_blocking(move || s.userdata.set_migration_part(QUEUES, &r)).await??;
    Ok(report)
}

/// The part `discogs` (UPG.8): each row by a name's key to the artist holding its Discogs id, else the key's one artist holding none;
/// else unshown on each artist of the key (`artist:ar-<n>:<discogs id>`), never shown until read by its own held id; none of the
/// key, left. No relation derived (T-DC3-8).
fn discogs(served: &Serve, read: &Read, after: &Cut) -> Result<Json> {
    let held = served.catalogue().artist_discogs_ids()?;
    // Each artist of a key: by its 0.17 name and its shown one, as a page asked by either.
    let mut of_key: BTreeMap<String, BTreeSet<i64>> = BTreeMap::new();
    for (artist, (names, _)) in &read.lib.artists {
        for n in names {
            of_key.entry(cratarr_base::app::words::key(n)).or_default().insert(*artist);
        }
    }
    for (artist, name) in &read.names {
        of_key.entry(cratarr_base::app::words::key(name)).or_default().insert(*artist);
    }
    let (mut shown, mut unshown, mut left) = (0u64, 0u64, 0u64);
    let mut moves = Vec::new();
    // Each row's subject and Discogs id, and its key's artists with the id each holds; placed together (one shown per artist).
    let mut rows: Vec<(String, Option<u64>)> = Vec::new();
    let mut given: Vec<(Option<u64>, Vec<(i64, Option<u64>)>)> = Vec::new();
    for (subject, _, facts) in served.userdata.artist_discogs_rows()? {
        let key = subject.strip_prefix("artist:").unwrap_or_default();
        let row: Option<u64> = facts.as_deref().and_then(|f| serde_json::from_str::<Json>(f).ok()).and_then(|f| f["id"].as_u64());
        given.push((row, of_key.get(key).into_iter().flatten().map(|a| (*a, held.get(a).copied())).collect()));
        rows.push((subject, row));
    }
    for ((subject, row), place) in rows.into_iter().zip(decide::discogs_places(&given)) {
        let unshown_of = |a: i64| format!("artist:{}:{}", ids::artist(a), row.map_or_else(|| "none".to_string(), |r| r.to_string()));
        let to: Vec<String> = match place {
            Place::Shown(a) => {
                shown += 1;
                vec![format!("artist:{}", ids::artist(a))]
            }
            Place::Unshown(on) => {
                unshown += on.len() as u64;
                on.into_iter().map(unshown_of).collect()
            }
            Place::Left => {
                left += 1;
                Vec::new()
            }
        };
        moves.push((subject, to));
    }
    let report = json!({ "shown": shown, "unshown": unshown, "by name": left });
    served.userdata.step_018_discogs(DISCOGS, &moves, &report, &|| after(DISCOGS))?;
    Ok(report)
}

/// The part `photos` (UPG.9, T-DC3-20, L17): 0.17's photo store onto artist ids, each row where `decide::photo_places` puts it, by
/// each live artist's MusicBrainz ids, the names it went by (its 0.17 name, its shown name, its files' spellings) and the key its
/// page read in 0.17 (its first MusicBrainz reference, else its name). Nothing asked; no file moved or deleted.
async fn photos(app: &App, served: &Arc<Serve>, read: &Arc<Read>, after: &Cut) -> Result<Json> {
    let Some(store) = app.artists.clone() else { return Ok(Json::Null) };
    let (s, r, a) = (served.clone(), read.clone(), after.clone());
    cratarr_core::run::spawn_blocking(move || -> Result<Json> {
        let mbids = s.catalogue().artist_mbids()?;
        let artists: Vec<decide::PhotoArtist> = r
            .names
            .iter()
            .map(|(id, name)| {
                let held = mbids.get(id).cloned().unwrap_or_default();
                let mut names: Vec<String> = r.lib.artists.get(id).map(|(n, _)| n.clone()).unwrap_or_default();
                names.push(name.clone());
                // 0.17's page key: `artists::key(name, mbid)`, the catalogue's MusicBrainz reference first.
                let page = held.first().map_or_else(|| format!("name:{}", name.to_lowercase()), |m| format!("mbid:{m}"));
                decide::PhotoArtist { id: *id, mbids: held, names, page }
            })
            .collect();
        let report = store.step_018(&|rows| decide::photo_places(rows, &artists), &|| a(PHOTOS))?.unwrap_or(Json::Null);
        s.userdata.set_migration_part(PHOTOS, &report)?;
        Ok(report)
    })
    .await?
}

/// The part `served` (UPG.12, T-NAMES-2): nothing moves; per pair of one 0.17 name split by id, and per ghost the step joined, the
/// stars, ratings and plays each id holds.
fn served_ids(served: &Serve, read: &Read, after: &Cut) -> Result<Json> {
    let mut by_key: BTreeMap<String, (String, Vec<ArtistId>)> = BTreeMap::new();
    for (artist, name) in &read.names {
        by_key.entry(cratarr_rules::excluded_artists::key(name)).or_insert_with(|| (name.clone(), Vec::new())).1.push(ArtistId::from_raw(*artist));
    }
    let rows_of = |artists: &[ArtistId]| -> Result<Json> {
        let rows = served.userdata.artist_rows(&artists.iter().map(|a| a.served()).collect::<Vec<_>>())?;
        Ok(rows.into_iter().map(|(id, (stars, ratings, plays))| (id, json!({ "stars": stars, "ratings": ratings, "plays": plays }))).collect::<serde_json::Map<_, _>>().into())
    };
    let mut pairs = Vec::new();
    for (_, (name, artists)) in by_key.into_iter().filter(|(_, (_, a))| a.len() > 1) {
        pairs.push(json!({ "name": name, "rows": rows_of(&artists)? }));
    }
    let mut ghosts = Vec::new();
    let joined = served.userdata.migration_part(cratarr_store::catalogue::step_018::GHOSTS)?.unwrap_or(Json::Null);
    for g in joined["ghosts"].as_array().into_iter().flatten() {
        let both: Vec<ArtistId> = [&g["ghost"], &g["holder"]].iter().filter_map(|v| v.as_str().and_then(ArtistId::of_served)).collect();
        ghosts.push(json!({ "ghost": g["ghost"], "holder": g["holder"], "rows": rows_of(&both)? }));
    }
    let report = json!({ "pairs": pairs, "ghosts": ghosts });
    after(SERVED)?;
    served.userdata.set_migration_part(SERVED, &report)?;
    Ok(report)
}
