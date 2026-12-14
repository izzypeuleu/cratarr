use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use super::super::UserData;

/// A MusicBrainz id's shape (so it can go into an address as it is).
pub fn is_mbid(id: &str) -> bool {
    id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

impl UserData {

    /// An album's page on Bandcamp as last looked for (`Some(None)`: looked for, not found), and when.
    pub fn bandcamp_found(&self, album: &cratarr_domain::ids::AlbumKey) -> Result<Option<(i64, Option<String>)>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self.reader()?.query_row("SELECT at, page FROM bandcamp_found WHERE album = ?1", [album.as_str()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    /// The release group an album's page on Bandcamp was found by (W1), where Discover found it by one: what a Want of it sends.
    pub fn bandcamp_found_group(&self, page: &str) -> Result<Option<String>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT album FROM bandcamp_found WHERE page = ?1 ORDER BY at DESC")?;
        let keys: Vec<String> = st.query_map([page], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(keys.into_iter().find(|k| is_mbid(k)))
    }

    /// Every album page found on Bandcamp since `since` (epoch seconds), by the album's key: what lists of albums not in
    /// the library show without looking again (0.9.5).
    pub fn bandcamp_pages(&self, since: i64) -> Result<std::collections::HashMap<String, String>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT album, page FROM bandcamp_found WHERE at >= ?1 AND page IS NOT NULL")?;
        let rows = st.query_map([since], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether Discover's search found this album page by a name (its memory, `bandcamp_found`): a guess, never a record's reference
    /// (SCENARIOS-DC3 ENT.16; SCENARIOS-LOOKUPS LK.P3).
    pub fn bandcamp_found_page(&self, page: &str) -> Result<bool> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self.reader()?.prepare_cached("SELECT 1 FROM bandcamp_found WHERE page = ?1")?.exists([page])?)
    }

    pub fn set_bandcamp_found(&self, album: &cratarr_domain::ids::AlbumKey, at: i64, page: Option<&str>) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO bandcamp_found (album, at, page) VALUES (?1, ?2, ?3)", params![album.as_str(), at, page])?))?;
        Ok(())
    }
}
