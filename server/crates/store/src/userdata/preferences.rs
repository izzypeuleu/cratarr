//! The person's preferences on their account (decision 0101 point 14): pinned items, libraries switched off, filters,
//! Home's header picture, crate drafts and Radio's last choice, followed from device to device. Per preference the
//! latest change wins, the whole value; offline a device works from its cached copy. Only the libraries switched off
//! mean anything to the server (which copy plays); the others are the page's, kept and handed back.

use cratarr_domain::ids::AccountId;
use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::Result;
use rusqlite::params;

use super::UserData;
// SE2: the statements on the preferences are the served's, in its library crate.
use cratarr_library::preferences as kept;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS preference (
  account TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, changed INTEGER NOT NULL,
  PRIMARY KEY (account, key)) WITHOUT ROWID;
";

/// The libraries switched off, as `source/library` (the page's `without` keys).
pub const HIDDEN_LIBRARIES: &str = "hidden_libraries";

/// Basic or Advanced in Settings (CU22): a yes or a no, one per account.
pub const SETTINGS_ADVANCED: &str = "settings_advanced";

/// What a Play that replaces the queue does with the tracks added by hand still to come (SCENARIOS-PB PB.9): `ask` (the
/// sheet), `keep` or `clear`, one per account, as Settings' Player part sets it. The page's alone: where no sheet can show,
/// the server keeps them whatever it says (PB.10).
pub const ADDED_ON_PLAY: &str = "added_on_play";

/// The preferences an account keeps; any other key is refused.
pub const KEYS: [&str; 8] = [HIDDEN_LIBRARIES, "pinned", "filters", "home_picture", "crate_drafts", "radio_last", SETTINGS_ADVANCED, ADDED_ON_PLAY];

/// The version of What's New this account last saw (UC02), written by the server alone (`POST /api/whats-new/seen`): not among
/// `KEYS`, so a device's preference never sets it.
pub const WHATS_NEW_SEEN: &str = "whats_new_seen";

/// The largest value kept, as JSON (a crate draft is the largest, far below it).
pub const MOST_BYTES: usize = 256 * 1024;

/// A preference as kept: its value, and when it was changed (epoch ms).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct Preference {
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "unknown"))]
    pub value: serde_json::Value,
    pub changed: i64,
}

/// The person's preferences on their account (TYPED-CONTRACT-T1 rank 17; decision 0101 point 14): the keys it holds.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct PreferencesView {
    pub values: std::collections::BTreeMap<String, Preference>,
}

/// A change of a preference that was kept, for the account's open pages (app/events.rs: `changed`, area
/// `preferences`).
#[derive(Debug, Clone, PartialEq)]
pub struct PreferenceChanged {
    pub account: AccountId,
    pub key: String,
}

/// Why a preference is refused before it is looked at: an unknown key, a value of the wrong shape, too big.
pub fn refusal(key: &str, value: &serde_json::Value) -> Option<String> {
    if !KEYS.contains(&key) {
        return Some(format!("{key} is not a preference"));
    }
    if key == SETTINGS_ADVANCED && !value.is_boolean() {
        return Some("Basic or Advanced is a yes or a no".into());
    }
    if key == ADDED_ON_PLAY && !matches!(value.as_str(), Some("ask" | "keep" | "clear")) {
        return Some("What a Play does with the tracks added is Ask, Keep or Clear".into());
    }
    if key == HIDDEN_LIBRARIES && !value.as_array().is_some_and(|a| a.iter().all(serde_json::Value::is_string)) {
        return Some("The libraries switched off are a list of names".into());
    }
    (value.to_string().len() > MOST_BYTES).then(|| format!("A preference holds at most {} KB", MOST_BYTES / 1024))
}

/// Each account's filters moved (`Moved::filters`), in the caller's transaction. One that moved is changed `now` (epoch ms): the
/// latest change wins, so a device's copy from before must not win back the old ids. One that did not keep its time.
pub(crate) fn move_filters(conn: &rusqlite::Connection, moved: &crate::moved::Moved, now: i64) -> Result<crate::moved::Report> {
    let rows = kept::of_key(conn, "filters")?;
    let (n, mut walk) = (rows.len() as u64, crate::moved::Walk::default());
    for (account, text) in rows {
        let Ok(mut filters) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        let was = filters.clone();
        moved.filters(&mut filters, &mut walk);
        if filters != was {
            kept::set(conn, &account, "filters", &filters.to_string(), now)?;
        }
    }
    let mut report = crate::moved::Report::default();
    report.walked("preference: filters", n, walk);
    Ok(report)
}

impl UserData {
    /// Every preference `account` keeps, by key. Blocking.
    pub fn preferences(&self, account: &AccountId) -> Result<BTreeMap<String, Preference>> {
        let mut out = BTreeMap::new();
        for (key, value, changed) in kept::all(&*self.reader()?, account.as_str())? {
            out.insert(key, Preference { value: serde_json::from_str(&value).unwrap_or(serde_json::Value::Null), changed });
        }
        Ok(out)
    }

    /// Keep `value` as `account`'s `key` when `changed` (epoch ms) is later than the kept change: the latest change wins,
    /// a tie keeps what is kept. A change dated ahead of the server's clock counts as now, as every change a device dates
    /// (`ctx::ChangeAt`), so a device whose clock runs ahead cannot outlast later changes. Answers what is kept afterwards;
    /// a kept change is told to the account's open pages. Blocking.
    pub fn set_preference(&self, account: &AccountId, key: &str, value: &serde_json::Value, changed: i64) -> Result<Preference> {
        let changed = changed.min(super::now_ms());
        // SE1 by type: kept where newer, and what is kept read back, in one transaction; told once it commits.
        let (was_kept, value, changed) = self.store.write_blocking(|tx| kept::keep_if_newer(tx, account.as_str(), key, &value.to_string(), changed))?;
        if was_kept {
            if key == HIDDEN_LIBRARIES {
                self.hidden.lock().unwrap_or_else(|p| p.into_inner()).remove(account.as_str());
            }
            let _ = self.preferences.send(PreferenceChanged { account: account.clone(), key: key.to_string() });
        }
        Ok(Preference { value: serde_json::from_str(&value).unwrap_or(serde_json::Value::Null), changed })
    }

    /// `move_filters`, in a transaction of its own. Blocking.
    pub fn move_filters(&self, moved: &crate::moved::Moved) -> Result<crate::moved::Report> {
        self.store.write_blocking(|tx| {
            let report = move_filters(tx, moved, super::now_ms())?;
            Ok(report)
        })
    }

    /// The libraries `account` has switched off, as `source/library`. Blocking.
    pub fn hidden_libraries(&self, account: &AccountId) -> Result<Vec<String>> {
        let value = kept::kept_of(&*self.reader()?, account.as_str(), HIDDEN_LIBRARIES)?.map(|(v, _)| v);
        Ok(value.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
    }

    /// `hidden_libraries` as every stream asks for it: read once and kept until the account changes it, where the change
    /// is told (`set_preference`). The lock held over the read, so a change landing meanwhile cannot leave the old list.
    /// One that cannot be read counts as nothing off, and is asked again.
    pub fn hidden_libraries_kept(&self, account: &AccountId) -> Arc<Vec<String>> {
        let mut kept = self.hidden.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(list) = kept.get(account.as_str()) {
            return list.clone();
        }
        match self.hidden_libraries(account) {
            Ok(list) => kept.entry(account.to_string()).or_insert(Arc::new(list)).clone(),
            Err(e) => {
                tracing::warn!(account = %account, reason = %format!("{e:#}"), "the libraries switched off not read");
                Arc::default()
            }
        }
    }

    /// `libraries` (each `source/library`) switched off for each of `accounts`, beside what they have off: libraries that start
    /// off for them (0101 point 6: someone's own music, at its making; everyone else's, for an account new here). Only then: one
    /// switched on again stays on. Each account's list read and written once, as one change, in one transaction (RF12, the review of
    /// runs 11 and 12, RB11, RA14), so no other writer's list lands between the read and the write; stamped past the kept change
    /// (now, or the kept one's millisecond and one), so a tie, or one dated ahead, never drops it (run 12's close: root kept Bob's
    /// music on). Its accounts' open pages are told, and their streams read it anew. Blocking.
    pub fn switch_library_off(&self, accounts: &[AccountId], libraries: &[String]) -> Result<()> {
        let mut told = Vec::new();
        {
            // SE1 by type: every account's switch in one transaction (IMMEDIATE dropped: the one writer is the store's).
            self.store.write_blocking(|tx| {
                for account in accounts {
                    let was = kept::kept_of(tx, account.as_str(), HIDDEN_LIBRARIES)?;
                    let mut off: Vec<String> = was.as_ref().and_then(|(v, _)| serde_json::from_str(v).ok()).unwrap_or_default();
                    let had = off.len();
                    for library in libraries {
                        if !off.iter().any(|k| k == library) {
                            off.push(library.clone());
                        }
                    }
                    if off.len() == had {
                        continue;
                    }
                    let changed = super::now_ms().max(was.map_or(0, |(_, at)| at + 1));
                    kept::put(tx, account.as_str(), HIDDEN_LIBRARIES, &serde_json::json!(off).to_string(), changed)?;
                    told.push(account.clone());
                }
                Ok(())
            })?;
        }
        {
            let mut hidden = self.hidden.lock().unwrap_or_else(|p| p.into_inner());
            for account in &told {
                hidden.remove(account.as_str());
            }
        }
        for account in told {
            let _ = self.preferences.send(PreferenceChanged { account: account.clone(), key: HIDDEN_LIBRARIES.to_string() });
        }
        Ok(())
    }

    /// CU17's step, the user data's store (LI1, R4, R5): each account's switch (`hidden_libraries`) and the libraries Radio and Autoplay
    /// choose from (More music) naming a library of `source` (Cratarr's own) by its folder's path, named by its id (`id_of`): the
    /// switch's keys `source/<id>`, More music's in the switch's form too (R7b). A key whose path `id_of` doesn't know is dropped and
    /// listed, never silently (R4). A row changed is dated `now` (ms), so a device's older copy loses at its next compare; one
    /// unchanged keeps its time. One transaction: `inside` (a test's stop) runs in it, and the counts are kept in `meta` under
    /// `counts` in it when anything changed, so a cut leaves nothing and the counts are the whole conversion's. Blocking.
    pub fn library_keys_to_ids(&self, source: &str, id_of: &dyn Fn(&str) -> Option<i64>, now: i64, inside: &dyn Fn() -> Result<()>, counts: &str) -> Result<serde_json::Value> {
        let prefix = format!("{source}/");
        let is_id = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let mut told = Vec::new();
        let mut dropped: Vec<String> = Vec::new();
        let (mut switches, mut keys, mut more_rows, mut more) = (0u64, 0u64, 0u64, 0u64);
        // SE1 by type: the switches and More music's libraries, with their counts, in one transaction.
        let report = self.store.write_blocking(|tx| {
            for (account, text) in kept::of_key(tx, HIDDEN_LIBRARIES)? {
                let Ok(off) = serde_json::from_str::<Vec<String>>(&text) else { continue };
                let mut turned: Vec<String> = Vec::with_capacity(off.len());
                let mut changed = false;
                for key in &off {
                    let key = match key.strip_prefix(&prefix) {
                        Some(rest) if !is_id(rest) => {
                            changed = true;
                            keys += 1;
                            match id_of(rest) {
                                Some(id) => format!("{prefix}{id}"),
                                None => {
                                    dropped.push(format!("{account}: {key}"));
                                    continue;
                                }
                            }
                        }
                        _ => key.clone(),
                    };
                    if !turned.contains(&key) {
                        turned.push(key);
                    }
                }
                if changed {
                    switches += 1;
                    kept::set(tx, &account, HIDDEN_LIBRARIES, &serde_json::json!(turned).to_string(), now)?;
                    told.push(account);
                }
            }
            for (user, version, text) in kept::every_settings(tx)? {
                let Ok(mut settings) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
                let Some(chosen) = settings["more_music"]["libraries"].as_array() else { continue };
                // 0.17 named a library of Cratarr's own by its path (absolute); a key of the switch's form is kept as it is.
                let mut turned: Vec<serde_json::Value> = Vec::with_capacity(chosen.len());
                let mut changed = false;
                for library in chosen {
                    match library.as_str() {
                        Some(path) if std::path::Path::new(path).is_absolute() => {
                            changed = true;
                            more += 1;
                            match id_of(path) {
                                Some(id) => turned.push(serde_json::json!(format!("{prefix}{id}"))),
                                None => dropped.push(format!("{user}: More music {path}")),
                            }
                        }
                        _ => turned.push(library.clone()),
                    }
                }
                if changed {
                    more_rows += 1;
                    settings["more_music"]["libraries"] = serde_json::Value::Array(turned);
                    kept::set_settings(tx, &user, now.max(version + 1), &settings.to_string())?;
                }
            }
            inside()?;
            let report = serde_json::json!({ "switches": switches, "keys": keys, "more_music": more_rows, "more_music_keys": more, "dropped": dropped });
            if switches + more_rows > 0 {
                // SE2: the user data's meta made as the store, its file's owner.
                let _store = cratarr_core::db::owned::acting::<crate::Mark>();
                tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![counts, report.to_string()])?;
            }
            Ok(report)
        })?;
        for account in told {
            self.hidden.lock().unwrap_or_else(|p| p.into_inner()).remove(&account);
            let _ = self.preferences.send(PreferenceChanged { account: AccountId::from_raw(account) /* I2: store next */, key: HIDDEN_LIBRARIES.to_string() });
        }
        Ok(report)
    }

    /// Every kept change of a preference from now on, whoever's.
    pub fn subscribe_preferences(&self) -> tokio::sync::broadcast::Receiver<PreferenceChanged> {
        self.preferences.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// SCENARIOS-PB PB.9: the choice a Play's sheet remembers is the account's, so the page and the app read the same one:
    /// Ask, Keep or Clear, nothing else.
    #[test]
    fn what_a_play_does_with_tracks_added_by_hand_is_the_accounts() {
        for kept in ["ask", "keep", "clear"] {
            assert_eq!(refusal(ADDED_ON_PLAY, &json!(kept)), None, "{kept} kept");
        }
        for wrong in [json!("sometimes"), json!(true), json!(null), json!(["keep"])] {
            assert!(refusal(ADDED_ON_PLAY, &wrong).is_some(), "Ask, Keep or Clear only, not {wrong}");
        }
    }

    /// CU22: Basic or Advanced in Settings is the account's, a device's change kept and followed to its other devices. It was
    /// refused (no such key), so the page took the account's none and showed Advanced again after every switch to Basic (found
    /// 2026-12-03; the owner: 0.19's changes). It is a yes or a no, nothing else.
    #[test]
    fn basic_or_advanced_is_kept_on_the_account() {
        assert_eq!(refusal("settings_advanced", &json!(false)), None, "Basic kept");
        assert_eq!(refusal("settings_advanced", &json!(true)), None, "Advanced kept");
        for wrong in [json!("false"), json!(0), json!(null), json!({ "on": true })] {
            assert!(refusal("settings_advanced", &wrong).is_some(), "a yes or a no only, not {wrong}");
        }
    }

    /// A device's copy of a filter holds the old ids and an older time. The latest change wins, so the move is dated now, or
    /// the copy wins and the old ids come back; one that holds nothing to move keeps its time.
    #[test]
    fn a_filter_that_moved_is_the_latest_change() {
        let u = UserData::open(None).unwrap();
        let album = |id: &str| json!({ "albums": { "on": [], "conditions": [{ "axis": "album", "not": false, "value": { "kind": "any_of", "values": [id] } }] } });
        u.set_preference(&AccountId::from_raw("ann"), "filters", &album("al-old"), 100).unwrap();
        u.set_preference(&AccountId::from_raw("bob"), "filters", &album("al-5"), 100).unwrap();
        u.set_preference(&AccountId::from_raw("ann"), "pinned", &json!(["al-old"]), 100).unwrap();
        let moved = crate::moved::Moved { ids: [("al-old".to_string(), "al-7".to_string())].into(), ..Default::default() };
        let report = u.move_filters(&moved).unwrap();
        let kept = |who: &str, key: &str| u.preferences(&AccountId::from_raw(who) /* I2: store next */).unwrap().remove(key).unwrap();
        assert_eq!(kept("ann", "filters").value, album("al-7"));
        assert!(kept("ann", "filters").changed > 100);
        assert_eq!(kept("bob", "filters").changed, 100, "nothing moved, nothing changed");
        assert_eq!(kept("ann", "pinned").value, json!(["al-old"]), "another preference is no filter");
        assert_eq!(u.set_preference(&AccountId::from_raw("ann"), "filters", &album("al-old"), 200).unwrap().value, album("al-7"), "the device's copy loses");
        let t = report.table_named("preference: filters").unwrap();
        assert_eq!((t.before, t.moved), (2, 1));
    }

    /// 0101 point 6: someone's own music starts off for the others, beside what they have off; only at its making.
    #[test]
    fn a_library_switched_off_for_others_joins_what_they_have_off() {
        let u = UserData::open(None).unwrap();
        u.set_preference(&AccountId::from_raw("ann"), HIDDEN_LIBRARIES, &json!(["cratarr/x"]), 1).unwrap();
        u.switch_library_off(&["ann".to_string(), "bo".to_string()].iter().map(AccountId::from_raw).collect::<Vec<_>>() /* I2: store next */, &["cratarr//own/cy".to_string()]).unwrap();
        assert_eq!(u.hidden_libraries(&AccountId::from_raw("ann")).unwrap(), ["cratarr/x", "cratarr//own/cy"]);
        assert_eq!(u.hidden_libraries(&AccountId::from_raw("bo")).unwrap(), ["cratarr//own/cy"]);
        let changed = u.preferences(&AccountId::from_raw("bo")).unwrap()[HIDDEN_LIBRARIES].changed;
        u.switch_library_off(&["bo".to_string()].iter().map(AccountId::from_raw).collect::<Vec<_>>() /* I2: store next */, &["cratarr//own/cy".to_string()]).unwrap();
        assert_eq!(u.preferences(&AccountId::from_raw("bo")).unwrap()[HIDDEN_LIBRARIES].changed, changed, "already off: nothing changes");
    }

    /// Run 12's close (0101 point 6): libraries switched off together are every one of them off, for each account, as a stream
    /// reads them. One by one, each write after the first fell in the millisecond of the one before, and a tie keeps what is kept:
    /// root, new beside Ann's and Bob's own music, had Bob's on and heard his FLAC over Music's MP3.
    #[test]
    fn libraries_switched_off_together_are_all_off() {
        let u = UserData::open(None).unwrap();
        let own: Vec<String> = ["ann", "bob", "carl", "dee"].iter().map(|n| format!("cratarr//own/{n}")).collect();
        u.switch_library_off(&["root".to_string(), "eve".to_string()].iter().map(AccountId::from_raw).collect::<Vec<_>>() /* I2: store next */, &own).unwrap();
        for account in ["root", "eve"] {
            assert_eq!(u.hidden_libraries(&AccountId::from_raw(account) /* I2: store next */).unwrap(), own, "{account}");
            assert_eq!(*u.hidden_libraries_kept(&AccountId::from_raw(account) /* I2: store next */), own, "{account}, as a stream reads them");
        }
    }

    /// RF12 (the review of runs 11 and 12, RB11, RA14): a library switched off for an account is off however close its last change:
    /// one kept in the same millisecond, or dated ahead (a clock put back since), loses nothing. The write is stamped past the kept
    /// one, and a stream reads it at once.
    #[test]
    fn a_switch_off_is_kept_however_close_the_last_change() {
        let u = UserData::open(None).unwrap();
        u.set_preference(&AccountId::from_raw("ann"), HIDDEN_LIBRARIES, &json!(["cratarr/x"]), 1).unwrap();
        let ahead = super::super::now_ms() + 60_000;
        u.db().execute("UPDATE preference SET changed = ?1 WHERE account = 'ann'", [ahead]).unwrap();
        assert_eq!(*u.hidden_libraries_kept(&AccountId::from_raw("ann")), ["cratarr/x"], "kept, as a stream reads it");
        u.switch_library_off(&["ann".to_string()].iter().map(AccountId::from_raw).collect::<Vec<_>>() /* I2: store next */, &["cratarr//own/bo".to_string()]).unwrap();
        assert_eq!(u.hidden_libraries(&AccountId::from_raw("ann")).unwrap(), ["cratarr/x", "cratarr//own/bo"], "off, beside what she had off");
        assert!(u.preferences(&AccountId::from_raw("ann")).unwrap()[HIDDEN_LIBRARIES].changed > ahead, "stamped past the kept change");
        assert_eq!(*u.hidden_libraries_kept(&AccountId::from_raw("ann")), ["cratarr/x", "cratarr//own/bo"], "a stream reads it at once");
    }

    /// RF12 (RB11, RA14): switches thrown on one account at once (own music made for two accounts back to back, an account new here,
    /// its own switch) all land: each a read and a write in one, so none reads a list another is writing over.
    #[test]
    fn switches_off_at_once_on_one_account_all_land() {
        let u = std::sync::Arc::new(UserData::open(None).unwrap());
        for round in 0..4 {
            let start = std::sync::Arc::new(std::sync::Barrier::new(8));
            let threads: Vec<_> = (0..8)
                .map(|n| {
                    let (u, start) = (u.clone(), start.clone());
                    std::thread::spawn(move || {
                        start.wait();
                        u.switch_library_off(&["root".to_string()].iter().map(AccountId::from_raw).collect::<Vec<_>>() /* I2: store next */, &[format!("cratarr//own/r{round}-{n}")]).unwrap();
                    })
                })
                .collect();
            threads.into_iter().for_each(|t| t.join().unwrap());
            let off = u.hidden_libraries(&AccountId::from_raw("root")).unwrap();
            for n in 0..8 {
                assert!(off.contains(&format!("cratarr//own/r{round}-{n}")), "round {round}: {n} lost: {off:?}");
            }
        }
        assert_eq!(u.hidden_libraries(&AccountId::from_raw("root")).unwrap().len(), 32);
    }

    /// 0101 point 14: per preference the latest change wins, the whole value; a tie keeps what is kept; each account's
    /// own; a clock ahead counts as now; a kept change is told, a refused one is not.
    #[test]
    fn the_latest_change_of_a_preference_wins_whole() {
        let u = UserData::open(None).unwrap();
        let mut told = u.subscribe_preferences();
        let p = u.set_preference(&AccountId::from_raw("ann"), "pinned", &json!(["a", "b"]), 1_000).unwrap();
        assert_eq!(p, Preference { value: json!(["a", "b"]), changed: 1_000 });
        assert_eq!(told.try_recv().unwrap(), PreferenceChanged { account: AccountId::from_raw("ann"), key: "pinned".into() });
        // An older change (a device offline since) loses, and hears what is kept.
        assert_eq!(u.set_preference(&AccountId::from_raw("ann"), "pinned", &json!(["old"]), 900).unwrap().value, json!(["a", "b"]));
        assert_eq!(u.set_preference(&AccountId::from_raw("ann"), "pinned", &json!(["tie"]), 1_000).unwrap().value, json!(["a", "b"]), "a tie keeps it");
        assert!(told.try_recv().is_err(), "nothing kept, nothing told");
        // A later one wins whole: no merging of lists.
        assert_eq!(u.set_preference(&AccountId::from_raw("ann"), "pinned", &json!(["c"]), 2_000).unwrap(), Preference { value: json!(["c"]), changed: 2_000 });
        assert!(u.preferences(&AccountId::from_raw("bob")).unwrap().is_empty(), "each account's own");
        // A device whose clock runs a day ahead is taken as now: a change made a moment later still wins.
        let ahead = super::super::now_ms() + 86_400_000;
        let p = u.set_preference(&AccountId::from_raw("ann"), "radio_last", &json!({"how": "similar"}), ahead).unwrap();
        assert!(p.changed <= super::super::now_ms(), "dated now, not a day ahead");
        std::thread::sleep(std::time::Duration::from_millis(2));
        let later = super::super::now_ms();
        assert_eq!(u.set_preference(&AccountId::from_raw("ann"), "radio_last", &json!({"how": "random"}), later).unwrap().value, json!({"how": "random"}));
        let all = u.preferences(&AccountId::from_raw("ann")).unwrap();
        assert_eq!(all.keys().collect::<Vec<_>>(), ["pinned", "radio_last"]);
    }

    #[test]
    fn the_libraries_switched_off_are_a_list_and_unknown_keys_are_refused() {
        let u = UserData::open(None).unwrap();
        assert!(refusal("theme", &json!("dark")).is_some(), "a device's own setting is no preference");
        assert!(refusal(HIDDEN_LIBRARIES, &json!("cratarr/m")).is_some());
        assert!(refusal(HIDDEN_LIBRARIES, &json!(["cratarr/m", 3])).is_some());
        assert!(refusal("filters", &json!("x".repeat(MOST_BYTES + 1))).is_some(), "too big");
        assert_eq!(refusal(HIDDEN_LIBRARIES, &json!(["cratarr/m"])), None);
        assert_eq!(*u.hidden_libraries_kept(&AccountId::from_raw("ann")), Vec::<String>::new());
        assert_eq!(u.hidden_libraries(&AccountId::from_raw("ann")).unwrap(), Vec::<String>::new());
        u.set_preference(&AccountId::from_raw("ann"), HIDDEN_LIBRARIES, &json!(["cratarr/m", "jf/x"]), 5).unwrap();
        assert_eq!(u.hidden_libraries(&AccountId::from_raw("ann")).unwrap(), ["cratarr/m", "jf/x"]);
        assert_eq!(*u.hidden_libraries_kept(&AccountId::from_raw("ann")), ["cratarr/m", "jf/x"], "a stream hears of a switch at once");
    }
}
