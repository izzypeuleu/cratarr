use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use super::super::UserData;

/// The rule release types are found by (0.10: a Discogs release must fit the album's tracks or length; 0.13: a release
/// group's type kept as said, the owner's rule applied as the library is built, decision 0081's second amendment).
/// Rows an older rule wrote that this one could find otherwise are asked again (`release_types_asked`).
pub const RELEASE_TYPES_RULE: i64 = 2;

impl UserData {

    /// Every Discogs facts row 0.17 kept of an artist by a name's key (`artist:<key>`, none by an artist's id): (subject, at, facts).
    /// Blocking.
    pub fn artist_discogs_rows(&self) -> Result<Vec<(String, i64, Option<String>)>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT subject, at, facts FROM discogs_facts WHERE subject GLOB 'artist:*' AND NOT subject GLOB 'artist:ar-[0-9]*' ORDER BY subject")?;
        Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    /// A release group's cover as last looked for (`Some(None)`: neither has one), and when.
    pub fn rg_cover(&self, rg: &str) -> Result<Option<(i64, Option<String>)>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        Ok(self.reader()?.query_row("SELECT at, url FROM rg_covers WHERE rg = ?1", [rg], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    pub fn set_rg_cover(&self, rg: &str, url: Option<&str>, at: i64) -> Result<()> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO rg_covers (rg, url, at) VALUES (?1, ?2, ?3)", params![rg, url, at])?))?;
        Ok(())
    }

    /// Discogs' genres and styles found for albums, by album (those found none left out).
    pub fn discogs_genres(&self) -> Result<std::collections::HashMap<String, Vec<String>>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT album, genres FROM discogs_genres WHERE genres <> ''")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?.split('\u{1f}').map(str::to_string).collect())))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The albums not to ask Discogs about again: those with genres found, and those asked since `since`.
    pub fn discogs_genres_asked(&self, since: i64) -> Result<std::collections::HashSet<String>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT album FROM discogs_genres WHERE genres <> '' OR at >= ?1")?;
        let rows = st.query_map([since], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What Discogs answered for these albums (genres and styles, or none), as one write.
    pub fn set_discogs_genres(&self, found: &[(String, Vec<String>)], at: i64) -> Result<()> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            {
                let mut st = tx.prepare("INSERT OR REPLACE INTO discogs_genres (album, genres, at) VALUES (?1, ?2, ?3)")?;
                for (album, genres) in found {
                    st.execute(params![album, genres.join("\u{1f}"), at])?;
                }
            }
            Ok(())
        })
    }

    /// The albums a renumber look matched to a release (0.9.6).
    pub fn renumber_matched(&self) -> Result<std::collections::HashSet<String>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT album FROM renumber_matched")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// An album a renumber look matched to a release.
    pub fn set_renumber_matched(&self, album: &str, at: i64) -> Result<()> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO renumber_matched (album, at) VALUES (?1, ?2)", params![album, at])?))?;
        Ok(())
    }

    /// Every release type found (0.9.6), by `mb:<release>` or `dc:<album id>`: (primary, secondary).
    pub fn release_types(&self) -> Result<std::collections::HashMap<String, (Option<String>, Vec<String>)>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT key, primary_type, secondary FROM release_types WHERE primary_type IS NOT NULL OR secondary <> ''")?;
        let rows = st.query_map([], |r| {
            let secondary: String = r.get(2)?;
            Ok((r.get::<_, String>(0)?, (r.get::<_, Option<String>>(1)?, secondary.split('\u{1f}').filter(|s| !s.is_empty()).map(str::to_string).collect())))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The keys starting `prefix` not to ask about again: those with a primary type, and those asked since `since`;
    /// without their prefix. Those an older rule found where `RELEASE_TYPES_RULE` changed it (Discogs' before rule 1; every
    /// one of MusicBrainz's before rule 2, which kept a long EP's or single's edition as an album) are asked again, kept
    /// as they are until then.
    pub fn release_types_asked(&self, prefix: &str, since: i64) -> Result<std::collections::HashSet<String>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare(
            "SELECT key FROM release_types WHERE substr(key, 1, length(?1)) = ?1 AND (primary_type IS NOT NULL OR at >= ?2)
             AND NOT (rule < ?3 AND substr(key, 1, 3) = 'mb:') AND NOT (rule < 1 AND substr(key, 1, 3) = 'dc:')",
        )?;
        let rows = st.query_map(params![prefix, since, RELEASE_TYPES_RULE], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|k| k.ok().map(|k| k[prefix.len()..].to_string())).collect())
    }

    /// When `key`'s types were last asked under today's rule (epoch s), and whether a primary type was found; none where never, or
    /// under an older rule (as `release_types_asked` reads it: SCENARIOS-RN2 RN2.2).
    pub fn release_type_asked(&self, key: &str) -> Result<Option<(i64, bool)>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT at, primary_type IS NOT NULL FROM release_types WHERE key = ?1
             AND NOT (rule < ?2 AND substr(key, 1, 3) = 'mb:') AND NOT (rule < 1 AND substr(key, 1, 3) = 'dc:')",
        )?;
        Ok(st.query_map(params![key, RELEASE_TYPES_RULE], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?)))?.next().transpose()?)
    }

    /// When a release's group's first year was last asked (epoch s), and whether one was found; none where never (SCENARIOS-RN2 RN2.2).
    pub fn original_year_asked(&self, release: &str) -> Result<Option<(i64, bool)>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT at, year IS NOT NULL FROM original_years WHERE release = ?1")?;
        Ok(st.query_map([release], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?)))?.next().transpose()?)
    }

    /// What was found for these keys (a primary type or none, the secondary ones), as one write.
    pub fn set_release_types(&self, found: &[(String, Option<String>, Vec<String>)], at: i64) -> Result<()> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            {
                let mut st = tx.prepare("INSERT OR REPLACE INTO release_types (key, primary_type, secondary, at, rule) VALUES (?1, ?2, ?3, ?4, ?5)")?;
                for (key, primary, secondary) in found {
                    st.execute(params![key, primary, secondary.join("\u{1f}"), at, RELEASE_TYPES_RULE])?;
                }
            }
            Ok(())
        })
    }

    /// Every original year MusicBrainz gave, by the album's MusicBrainz release (0.9.5).
    pub fn original_years(&self) -> Result<std::collections::HashMap<String, u32>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT release, year FROM original_years WHERE year IS NOT NULL")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?.clamp(0, i64::from(u32::MAX)) as u32)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The releases not to ask about again: those with a year, and those asked since `since`.
    pub fn original_years_asked(&self, since: i64) -> Result<std::collections::HashSet<String>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT release FROM original_years WHERE year IS NOT NULL OR at >= ?1")?;
        let rows = st.query_map([since], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What MusicBrainz answered for these releases (a year, or none), as one write.
    pub fn set_original_years(&self, found: &[(String, Option<u32>)], at: i64) -> Result<()> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            {
                let mut st = tx.prepare("INSERT OR REPLACE INTO original_years (release, year, at) VALUES (?1, ?2, ?3)")?;
                for (release, year) in found {
                    st.execute(params![release, year, at])?;
                }
            }
            Ok(())
        })
    }
}
