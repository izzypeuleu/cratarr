//! 0.18's step, CU17's part (SCENARIOS-LB §1, R1–R5): every Cratarr library key, a folder's path in 0.17, turned into the folder's
//! id for life (`folders.home`, as decimal text: "3"; its key `cratarr/3`), in every store at once, at the start, before anything
//! places a library in that process (R3).
//!
//! - **The ids** are the catalogue's (`folders`: path → `home`), which a 0.17 catalogue holds. A library chosen whose folder has no
//!   row (never placed, or its mount down since before ids for life) gets one first, parked with an id never given (`give_ids`),
//!   before any store is written.
//! - **The stores**, in turn: `settings.json` (version 6: each library of Cratarr's own `{id, path, …}`, its Keep to by id),
//!   the user data's switches and More music (one transaction, the rows dated at the step, R5), `queues.json`'s `from`. A key
//!   naming no folder the catalogue knows is dropped and listed (R4); a `from` naming none is dropped, so the rules pick the copy (R7).
//! - **Once, safe to repeat**: each store's conversion turns only what still names a path, so a start cut between two finishes at
//!   the next with the same ids; each store's counts are kept in the user data's `meta` as it is converted, so the report part,
//!   written once with the mark (last), counts the whole conversion's.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};

use super::Catalogue;
use crate::settings::{self, Saved, SourceConfig};
use crate::userdata::UserData;

/// The part's mark in the user data's `meta`: the part ran whole.
pub const MARK: &str = "step_018:library_ids";
/// Its part of the migration report.
pub const PART: &str = "library ids";
/// Each store's counts, kept as it is converted (so a cut start's report is the whole conversion's).
const SETTINGS_COUNTS: &str = "step_018:library_ids:settings";
const USERDATA_COUNTS: &str = "step_018:library_ids:userdata";
const QUEUES_COUNTS: &str = "step_018:library_ids:queues";

/// Where a test may stop the part (LI2): after the ids are given in the catalogue, after `settings.json` is written, inside the
/// user data's transaction, after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdsCut {
    IdsGiven,
    SettingsWritten,
    InUserData,
    UserDataWritten,
}

/// Whether a library's key is an id already (decimal text), not 0.17's path.
pub fn is_id(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit())
}

/// The folders a source of Cratarr's own names that need an id at a start: its libraries' paths (0.17's ids, or 0.18's `path`), its
/// chosen folders, and each account's own-music folder on the disk.
pub fn named_folders(cfg: &SourceConfig) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |p: &str| {
        let p = p.trim_end_matches('/').to_string();
        if !p.is_empty() && !out.contains(&p) {
            out.push(p);
        }
    };
    for l in &cfg.libraries.0 {
        match &l.path {
            Some(p) => add(p),
            None if !is_id(&l.id) => add(&l.id),
            None => {}
        }
    }
    for f in crate::source::list(&cfg.values, "folders") {
        add(&f);
    }
    if let Some(own) = cfg.own_music() {
        let mut found: Vec<String> = std::fs::read_dir(&own)
            .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).map(|p| p.display().to_string()).collect())
            .unwrap_or_default();
        found.sort();
        for f in found {
            add(&f);
        }
    }
    out
}

/// Each library of Cratarr's own where its settings place it: (its id, its path). A start moves a folder there where the catalogue
/// has it elsewhere (a start cut between a Change folder's save and its move, CU17).
pub fn placed_at(cfg: &SourceConfig) -> Vec<(i64, String)> {
    cfg.libraries.0.iter().filter_map(|l| Some((l.id.parse().ok()?, l.path.clone()?))).collect()
}

/// A source of Cratarr's own, its libraries named by id: each `{id, path}`, its Keep to by id. (libraries turned, Keep tos turned,
/// what named no folder).
fn turn(cfg: &mut SourceConfig, ids: &BTreeMap<String, i64>) -> (u64, u64, Vec<String>) {
    let id_of = |p: &str| ids.get(p.trim_end_matches('/')).copied();
    let (mut libraries, mut keep_to, mut unmatched) = (0u64, 0u64, Vec::new());
    for l in &mut cfg.libraries.0 {
        if !is_id(&l.id) {
            libraries += 1;
            match id_of(&l.id) {
                Some(id) => {
                    l.path = Some(std::mem::replace(&mut l.id, id.to_string()));
                }
                None => unmatched.push(format!("settings: library {}", l.id)),
            }
        }
        if let Some(k) = l.keep_to.clone().filter(|k| !is_id(k)) {
            keep_to += 1;
            match id_of(&k) {
                Some(id) => l.keep_to = Some(id.to_string()),
                None => unmatched.push(format!("settings: keep_to {k}")),
            }
        }
    }
    (libraries, keep_to, unmatched)
}

fn counts(ud: &UserData, key: &str) -> Result<serde_json::Value> {
    Ok(ud.meta(key)?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_else(|| serde_json::json!({})))
}

/// The part at a start: `data` the data folder, `saved` the settings as read (turned to ids in place), `now` the step's moment (ms,
/// as a preference's `changed`), `cut` a test's stop. Done before (its mark): nothing.
pub fn convert(data: &Path, saved: &mut Saved, ud: &UserData, now: i64, cut: &dyn Fn(IdsCut) -> Result<()>) -> Result<()> {
    if ud.meta(MARK)?.is_some() {
        return Ok(());
    }
    let Some(at) = saved.sources.iter().position(|s| s.kind == crate::source::CRATARR) else {
        ud.set_meta(MARK, "{}")?;
        return Ok(());
    };
    let source = saved.sources[at].id.clone();

    // 1. The ids, before any store is written (R3).
    let ids = {
        let cat = Catalogue::open_as_is(Some(&data.join("catalogue.sqlite"))).context("opening the catalogue")?;
        cat.give_ids(&named_folders(&saved.sources[at]))?;
        cat.ids_by_path()?
    };
    let id_of = |p: &str| ids.get(p.trim_end_matches('/')).copied();
    cut(IdsCut::IdsGiven)?;

    // 2. settings.json: the file's own settings turned and written (never what the start added to it, Lidarr from the environment);
    //    the same turn in memory, so nothing holds a path id after the part.
    let file = data.join("settings.json");
    if let Some(mut kept) = settings::load(&file, &|_| None)? {
        let version = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).and_then(|v| v["version"].as_u64());
        let mut turned = (0, 0, Vec::new());
        if let Some(cfg) = kept.sources.iter_mut().find(|s| s.id == source) {
            turned = turn(cfg, &ids);
        }
        if turned.0 + turned.1 > 0 {
            ud.set_meta(SETTINGS_COUNTS, &serde_json::json!({ "libraries": turned.0, "keep_to": turned.1, "unmatched": turned.2 }).to_string())?;
        }
        if turned.0 + turned.1 > 0 || version.is_some_and(|v| v < u64::from(settings::VERSION)) {
            settings::save(&file, &kept)?;
        }
    }
    turn(&mut saved.sources[at], &ids);
    cut(IdsCut::SettingsWritten)?;

    // 3. The user data: switches and More music, one transaction.
    ud.library_keys_to_ids(&source, &id_of, now, &|| cut(IdsCut::InUserData), USERDATA_COUNTS)?;
    cut(IdsCut::UserDataWritten)?;

    // 4. queues.json: each track's `from`.
    let queues = data.join("queues.json");
    if let Some(mut q) = std::fs::read(&queues).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
        let (mut from, mut dropped) = (0u64, Vec::new());
        let players: Vec<&mut serde_json::Value> = match &mut q {
            serde_json::Value::Object(m) => m.values_mut().collect(),
            serde_json::Value::Array(a) => a.iter_mut().collect(),
            _ => Vec::new(),
        };
        for player in players {
            for t in player.get_mut("tracks").and_then(|t| t.as_array_mut()).into_iter().flatten() {
                let Some(path) = t.get("from").and_then(|f| f.as_str()).filter(|f| !is_id(f)).map(str::to_string) else { continue };
                from += 1;
                match id_of(&path) {
                    Some(id) => t["from"] = serde_json::json!(id.to_string()),
                    None => {
                        if let Some(o) = t.as_object_mut() {
                            o.remove("from");
                        }
                        dropped.push(format!("queues: from {path}"));
                    }
                }
            }
        }
        if from > 0 {
            ud.set_meta(QUEUES_COUNTS, &serde_json::json!({ "from": from, "unmatched": dropped }).to_string())?;
            let tmp = queues.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec(&q)?).with_context(|| format!("cannot write {}", tmp.display()))?;
            std::fs::rename(&tmp, &queues)?;
        }
    }

    // 5. The report, from each store's counts, and the mark, last.
    let (s, u, q) = (counts(ud, SETTINGS_COUNTS)?, counts(ud, USERDATA_COUNTS)?, counts(ud, QUEUES_COUNTS)?);
    let n = |v: &serde_json::Value, k: &str| v[k].as_u64().unwrap_or(0);
    let mut unmatched: Vec<String> = Vec::new();
    for v in [&s["unmatched"], &u["dropped"], &q["unmatched"]] {
        unmatched.extend(v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)));
    }
    let report = serde_json::json!({
        "tables": [
            { "name": "settings: libraries named by a path", "before": n(&s, "libraries"), "after": 0 },
            { "name": "settings: keep_to naming a path", "before": n(&s, "keep_to"), "after": 0 },
            { "name": "switches naming a path (rows)", "before": n(&u, "switches"), "after": 0 },
            { "name": "more music naming a path (rows)", "before": n(&u, "more_music"), "after": 0 },
            { "name": "queues: from naming a path", "before": n(&q, "from"), "after": 0 },
        ],
        "unmatched": [{ "what": "keys naming no library (dropped)", "count": unmatched.len(), "sample": unmatched.iter().take(10).collect::<Vec<_>>() }],
        "ids": ids.iter().map(|(p, id)| (p.clone(), *id)).collect::<BTreeMap<_, _>>(),
    });
    ud.set_migration_part(PART, &report)?;
    ud.set_meta(MARK, &report.to_string())?;
    Ok(())
}
