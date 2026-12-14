//! SE2's closing guard (SCENARIOS-S3 SE2): every table a store makes has an owner. Each store opened afresh on a file, every
//! migration run, and each of its tables in `sqlite_master` asked of the claims in its own file: a table added later and claimed
//! by no one fails here, not silently.

use std::path::Path;

use cratarr_domain::owners::CLAIMS;
use cratarr_domain::store::StoreName;

/// Every file a store keeps (no wildcard: a new file must be opened here too).
const FILES: [StoreName; 10] = [
    StoreName::Catalogue,
    StoreName::Library,
    StoreName::Userdata,
    StoreName::Sessions,
    StoreName::Journal,
    StoreName::Diagnostics,
    StoreName::ArtistInfo,
    StoreName::PlaylistSync,
    StoreName::Spotify,
    StoreName::Signals,
];

/// Tables no owner claims, on purpose, each with its reason. None today: the noise rows of the source scans (`IF`, `t`, `h1`,
/// `burst`, `notes`, the playlist method names) are words in code, never tables in a file.
const UNOWNED: &[(StoreName, &str, &str)] = &[];

/// `name`'s store opened on `dir/<name>.sqlite` as the server opens it, then let go.
fn open(name: StoreName, dir: &Path) {
    let at = dir.join(format!("{}.sqlite", name.as_str()));
    let at = Some(at.as_path());
    match name {
        StoreName::Catalogue => drop(cratarr_store::catalogue::Catalogue::open_as_is(at).unwrap()),
        StoreName::Library => drop(cratarr_store::serve::library::Library::open(at).unwrap()),
        StoreName::Userdata => drop(cratarr_store::userdata::UserData::open(at).unwrap()),
        StoreName::Sessions => drop(cratarr_library::sessions::Sessions::open(at).unwrap()),
        StoreName::Journal => drop(cratarr_store::journal::Journal::open(at).unwrap()),
        StoreName::Diagnostics => drop(cratarr_core::diagnostics::Diagnostics::start(at, cratarr_core::diagnostics::layer().1).unwrap()),
        // Its file is `artist-info.sqlite` in the data folder, as `ArtistInfo::open` names it.
        StoreName::ArtistInfo => {
            drop(cratarr_records::app::artists::ArtistInfo::open(dir.to_str(), cratarr_records::app::discogs::Discogs::anonymous()).unwrap())
        }
        StoreName::PlaylistSync => drop(cratarr_store::sync_state::SyncState::open(at).unwrap()),
        StoreName::Spotify => drop(cratarr_requests::app::spotify::store::Store::open(at).unwrap()),
        StoreName::Signals => drop(cratarr_store::catalogue::signals::open(at).unwrap()),
    }
}

/// `file`'s own tables: not SQLite's (`sqlite_*`), and not a full-text table's shadow tables (`<fts>_data`, `_idx`, `_content`,
/// `_docsize`, `_config`), which are its virtual table's.
fn tables(file: &Path) -> Vec<String> {
    let c = cratarr_core::db::open_read_only(file).unwrap();
    let all: Vec<(String, String)> = c
        .prepare("SELECT name, coalesce(sql, '') FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let virtual_: Vec<&str> = all.iter().filter(|(_, sql)| sql.starts_with("CREATE VIRTUAL TABLE")).map(|(n, _)| n.as_str()).collect();
    let shadow = |name: &str| {
        virtual_.iter().any(|v| {
            name.strip_prefix(v).and_then(|rest| rest.strip_prefix('_')).is_some_and(|s| ["data", "idx", "content", "docsize", "config"].contains(&s))
        })
    };
    all.iter().map(|(n, _)| n.clone()).filter(|n| !shadow(n)).collect()
}

#[test]
fn every_table_a_store_makes_has_an_owner() {
    let dir = std::env::temp_dir().join(format!("cratarr-claims-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut unowned = Vec::new();
    for name in FILES {
        open(name, &dir);
        let file = dir.join(format!("{}.sqlite", name.as_str()));
        assert!(file.exists(), "{} made no file", name.as_str());
        for table in tables(&file) {
            let exempt = UNOWNED.iter().any(|(f, t, _)| *f == name && *t == table);
            if CLAIMS.owner_in(name, &table).is_none() && !exempt {
                unowned.push(format!("{}.{table}", name.as_str()));
            }
        }
    }
    std::fs::remove_dir_all(&dir).ok();
    assert!(unowned.is_empty(), "tables no owner claims: {unowned:?}");
}
