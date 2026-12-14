use cratarr_domain::ids::AccountId;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use super::super::{UserData, now};

/// An album answered in Discover, as kept (`discover_exclusions`).
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub key: String,
    pub artist_key: String,
    /// `no` (Not interested) or `hidden`.
    pub answer: String,
    pub at: i64,
    /// Its name and its artist's, its year and cover, where they were kept with the answer (from 0.9.3).
    pub name: Option<String>,
    pub artist: Option<String>,
    pub year: Option<i32>,
    pub cover: Option<String>,
}

impl UserData {

    /// An artist's related artists as last looked up (JSON, app::related), and when.
    pub fn related_artists(&self, artist: &str) -> Result<Option<(i64, String)>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        Ok(self.reader()?.query_row("SELECT at, found FROM related_artists WHERE artist = ?1", [artist], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    pub fn set_related_artists(&self, artist: &str, at: i64, found: &str) -> Result<()> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO related_artists (artist, at, found) VALUES (?1, ?2, ?3)", params![artist, at, found])?))?;
        Ok(())
    }

    /// An artist's discography as Discover keeps it (JSON), and when it was read (decision 0069 amended).
    pub fn discography(&self, artist: &str) -> Result<Option<(i64, String)>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self.reader()?.query_row("SELECT at, groups FROM discography WHERE artist = ?1", [artist], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    pub fn set_discography(&self, artist: &str, at: i64, groups: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO discography (artist, at, groups) VALUES (?1, ?2, ?3)", params![artist, at, groups])?))?;
        Ok(())
    }

    /// Discover's suggestions for `user` as last looked up (JSON), and when (decision 0069).
    pub fn discover_found(&self, user: &AccountId) -> Result<Option<(i64, String)>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self.reader()?.query_row("SELECT at, found FROM discover_found WHERE user = ?1", [user.as_str()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    pub fn set_discover_found(&self, user: &AccountId, at: i64, found: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO discover_found (user, at, found) VALUES (?1, ?2, ?3)", params![user.as_str(), at, found])?))?;
        Ok(())
    }

    /// Discover's Around artists for `user` (JSON, 0.9.7).
    pub fn discover_around(&self, user: &AccountId) -> Result<Option<String>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self.reader()?.query_row("SELECT state FROM discover_around WHERE user = ?1", [user.as_str()], |r| r.get(0)).optional()?)
    }

    pub fn set_discover_around(&self, user: &AccountId, state: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO discover_around (user, state) VALUES (?1, ?2)", params![user.as_str(), state])?))?;
        Ok(())
    }

    /// An album of Discover answered: `no` or `wanted`, kept by its key and its artist's.
    pub fn answer_discover(&self, user: &AccountId, album: &str, artist: &str, answer: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute(
            "INSERT OR REPLACE INTO discover_answer (user, album, artist, answer, at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![user.as_str(), album, artist, answer, now()],
        )?))?;
        Ok(())
    }

    /// What an answered album is called, kept with the answer (0.9.3: Insights' Discovery exclusions list it).
    pub fn name_discover_answer(&self, user: &AccountId, album: &str, name: &str, artist: &str, year: Option<i32>, cover: Option<&str>) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute(
            "UPDATE discover_answer SET name = ?3, artist_name = ?4, year = ?5, cover = ?6 WHERE user = ?1 AND album = ?2",
            params![user.as_str(), album, name, artist, year, cover],
        )?))?;
        Ok(())
    }

    /// The albums `user` left out of Discover (Not interested and Hide; not those wanted), the newest first, with what
    /// is kept of them.
    pub fn discover_exclusions(&self, user: &AccountId) -> Result<Vec<Answer>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT album, artist, answer, at, name, artist_name, year, cover FROM discover_answer
             WHERE user = ?1 AND answer IN ('no', 'hidden', 'artist') ORDER BY at DESC",
        )?;
        let rows = st.query_map([user.as_str()], |r| {
            Ok(Answer {
                key: r.get(0)?,
                artist_key: r.get(1)?,
                answer: r.get(2)?,
                at: r.get(3)?,
                name: r.get(4)?,
                artist: r.get(5)?,
                year: r.get(6)?,
                cover: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every Not interested for an artist taken back: they are suggested again.
    pub fn unanswer_discover_artist(&self, user: &AccountId, artist: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute("DELETE FROM discover_answer WHERE user = ?1 AND artist = ?2 AND answer IN ('no', 'artist')", params![user.as_str(), artist])?))?;
        Ok(())
    }

    /// Every discography Discover keeps: (the artist's MusicBrainz id, its albums as JSON).
    pub fn discographies(&self) -> Result<Vec<(String, String)>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT artist, groups FROM discography")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// An answer taken back (its Undo): the album is suggested again.
    pub fn unanswer_discover(&self, user: &AccountId, album: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute("DELETE FROM discover_answer WHERE user = ?1 AND album = ?2", params![user.as_str(), album])?))?;
        Ok(())
    }

    /// The albums `user` answered (their keys), and the artists twice said no to, or said no to as artists (theirs).
    pub fn discover_answered(&self, user: &AccountId) -> Result<(std::collections::HashSet<String>, std::collections::HashSet<String>)> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT album FROM discover_answer WHERE user = ?1")?;
        let albums = st.query_map([user.as_str()], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?;
        let mut st = db.prepare_cached(
            "SELECT artist FROM discover_answer WHERE user = ?1 AND answer IN ('no', 'artist') GROUP BY artist HAVING count(*) >= 2 OR max(answer = 'artist') = 1",
        )?;
        let artists = st.query_map([user.as_str()], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?;
        Ok((albums, artists))
    }
}
