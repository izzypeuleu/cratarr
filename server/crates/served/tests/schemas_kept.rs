//! Moving a table's code to its owner changes no schema (SCENARIOS-S3 SE2's first part: the split moves code, not data). Each
//! store opened afresh on a file has the schema kept in `tests/schemas/<store>.sql`, byte for byte. A change of schema is made on
//! purpose, its file written again in the same commit (`CRATARR_WRITE_SCHEMAS=1`, then this test).
//!
//! The stores with tables of SE2's owners; Spotify's and artist-info's hold outside data only (SE2's second part).

use std::path::{Path, PathBuf};

fn kept_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/schemas")
}

/// `file`'s schema: every table, index, trigger and view as SQLite keeps it, by kind and name, then its `user_version`.
fn schema(file: &Path) -> String {
    let c = cratarr_core::db::open_read_only(file).unwrap();
    let mut st = c
        .prepare("SELECT type, name, coalesce(sql, '') FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name")
        .unwrap();
    let mut out = st
        .query_map([], |r| Ok(format!("-- {} {}\n{};\n", r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect::<String>();
    let version: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    out.push_str(&format!("-- user_version {version}\n"));
    out
}

#[test]
fn every_store_opens_to_the_schema_kept() {
    let root = std::env::temp_dir().join(format!("cratarr-schemas-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let at = |name: &str| root.join(format!("{name}.sqlite"));
    let catalogue = cratarr_store::catalogue::Catalogue::open_as_is(Some(&at("catalogue"))).unwrap();
    let library = cratarr_store::serve::library::Library::open(Some(&at("library"))).unwrap();
    let userdata = cratarr_store::userdata::UserData::open(Some(&at("userdata"))).unwrap();
    let journal = cratarr_store::journal::Journal::open(Some(&at("journal"))).unwrap();
    let sync = cratarr_store::sync_state::SyncState::open(Some(&at("playlist-sync"))).unwrap();
    let signals = cratarr_store::catalogue::signals::open(Some(&at("signals"))).unwrap();
    let sessions = cratarr_library::sessions::Sessions::open(Some(&at("sessions"))).unwrap();
    let write = std::env::var_os("CRATARR_WRITE_SCHEMAS").is_some();
    for name in ["catalogue", "library", "userdata", "journal", "playlist-sync", "signals", "sessions"] {
        let fresh = schema(&at(name));
        let file = kept_dir().join(format!("{name}.sql"));
        if write {
            std::fs::create_dir_all(kept_dir()).unwrap();
            std::fs::write(&file, &fresh).unwrap();
        }
        let kept = std::fs::read_to_string(&file).unwrap_or_default().replace('\r', "");
        assert_eq!(kept, fresh, "{name}'s schema is not the one kept in tests/schemas/{name}.sql");
    }
    drop((catalogue, library, userdata, journal, sync, signals, sessions));
    std::fs::remove_dir_all(&root).ok();
}
