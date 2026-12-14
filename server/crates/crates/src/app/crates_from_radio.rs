//! What the crates read of an account's Radio settings and plays, moved down from radio.rs (and the panel's genre count from
//! playing.rs) so the collections name nothing of playing (SP3-U): an account's Similar by and More music choice, what Radio
//! leaves for later. Radio and playing re-export them where they used them.

use cratarr_domain::ids::AccountId;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use rusqlite::{Connection, params};

use cratarr_rules::similarity::Signal;

/// The most genres the panel shows on top of an album or a crate.
pub const GENRES_SHOWN: usize = 5;

/// An account's own "Similar by" (its settings' `similar_by`: signal names, the first counting most), when it set one;
/// names not known are left out. A player Cratarr drives (Play On, with nobody asking) takes its account's.
pub fn similar_by_of(served: &cratarr_served::serve::Serve, user: &str) -> Option<Vec<Signal>> {
    let (_, settings) = served.userdata.settings_of(&AccountId::from_raw(user) /* I2: crates next */).ok()?;
    similar_by_in(&settings)
}

/// An account's More music choice (0.9.5, its settings' `more_music`): the libraries Radio and Autoplay choose from
/// (by Cratarr's library ids, its folders; none: all) and whether Discover's Bandcamp suggestions join them.
pub fn more_music_of(served: &cratarr_served::serve::Serve, user: &str) -> (Option<Vec<String>>, bool) {
    match served.userdata.settings_of(&AccountId::from_raw(user) /* I2: crates next */).ok() {
        Some((_, settings)) => more_music_in(&settings),
        None => (None, false),
    }
}

pub fn more_music_in(settings: &serde_json::Value) -> (Option<Vec<String>>, bool) {
    let m = &settings["more_music"];
    (m["libraries"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()), m["bandcamp"].as_bool().unwrap_or(false))
}

/// "Similar by" as an account's settings hold it; none set, or none known: none.
pub fn similar_by_in(settings: &serde_json::Value) -> Option<Vec<Signal>> {
    let names = settings.get("similar_by")?.as_array()?.clone();
    Some(names.into_iter().filter_map(|n| serde_json::from_value(n).ok()).collect()).filter(|v: &Vec<Signal>| !v.is_empty())
}

/// Played within this long: left out while there is enough else (the owner, 2026-10-16).
const RECENT: Duration = Duration::from_secs(7 * 24 * 3600);

pub fn read_only(file: &Path) -> Result<Connection> {
    let conn = cratarr_core::db::open_read_only(file)?;
    conn.busy_timeout(Duration::from_secs(10))?;
    // `ALBUM_ARTIST_HEARD`'s one rule of a compilation's names (3a-3).
    cratarr_library::schema::register_various(&conn)?;
    Ok(conn)
}

/// Songs played within seven days as one's own, with when (epoch seconds): what was heard while following another
/// is not kept from the radio (the owner, 2026-10-30).
pub fn recent_plays(userdata: &Path, owner: &str) -> Result<HashMap<String, i64>> {
    let conn = read_only(userdata)?;
    let since = cratarr_store::app::moment::now_secs() - RECENT.as_secs() as i64;
    let mut st = conn.prepare("SELECT item, own_date FROM annotation WHERE user = ?1 AND kind = 'song' AND own_date >= ?2")?;
    let rows = st.query_map(params![owner, since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What Radio leaves for later of `user`'s, as `ready` reads it: nothing while its play history is off.
pub(super) fn recent_of(serve: &cratarr_served::serve::Serve, user: &str) -> Result<HashMap<String, i64>> {
    let Some(dir) = &serve.data_dir else { return Ok(HashMap::new()) };
    if serve.userdata.tracking(&AccountId::from_raw(user) /* I2: crates next */) { recent_plays(&dir.join("userdata.sqlite"), user) } else { Ok(HashMap::new()) }
}

/// The folders of the libraries `user` lets Radio and Autoplay choose from; none: every one.
pub(super) fn folders_of(serve: &cratarr_served::serve::Serve, user: &str) -> Option<Vec<i64>> {
    let (_, settings) = serve.userdata.settings_of(&AccountId::from_raw(user) /* I2: crates next */).ok()?;
    let libraries = more_music_in(&settings).0?;
    // Each by its folder (CU17: a library is its folder's id for life), never its key read as a path.
    Some(serve.library.roots().into_iter().map(|(f, _)| f.number()).filter(|f| libraries.iter().any(|l| cratarr_rules::crates::own_folder(l) == Some(*f))).collect())
}
