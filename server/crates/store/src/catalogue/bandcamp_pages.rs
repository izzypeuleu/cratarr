//! A Bandcamp album page's own count, by the page (CN4): how many of its tracks Bandcamp lets be heard, as its last read said.
//! Written by the one album reader (`cratarr_outside::bandcamp::Bandcamp::album`); read by every view that offers the page's
//! preview (`cratarr_outside::bandcamp::shown_all`) and by a record's Play row. A page never read is unknown: its preview stays.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::params;

use super::Catalogue;

pub(super) const SCHEMA: &str = "
-- CN4: a Bandcamp album page (its normal form, `bandcamp_pages::key`) and how many of its tracks Bandcamp let be heard at its
-- last read (`at`, epoch seconds).
CREATE TABLE IF NOT EXISTS bandcamp_pages (page TEXT PRIMARY KEY, streamable INTEGER NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
";

/// A page as the table keys it: the album page's normal form (`bandcamp_ids::album_page`); none for a page that is no album's.
pub fn key(page: &str) -> Option<String> {
    crate::bandcamp_ids::album_page(page)
}

impl Catalogue {
    /// How many of `page`'s tracks can be heard, as its read just said, at `at`. A page that is no album's keeps nothing. Blocking.
    pub fn keep_bandcamp_page(&self, page: &str, streamable: usize, at: i64) -> Result<()> {
        let Some(page) = key(page) else { return Ok(()) };
        let n = i64::try_from(streamable)?;
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            tx.prepare_cached(
                "INSERT INTO bandcamp_pages (page, streamable, at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (page) DO UPDATE SET streamable = excluded.streamable, at = excluded.at",
            )?
            .execute(params![page, n, at])?;
            Ok(())
        })
    }

    /// Of `pages`, those whose last read let none of their tracks be heard, as given. On a reader. Blocking.
    pub fn silent_bandcamp_pages<'a>(&self, pages: impl IntoIterator<Item = &'a str>) -> Result<HashSet<String>> {
        let keyed: Vec<(String, String)> = pages.into_iter().filter_map(|p| Some((p.to_string(), key(p)?))).collect();
        if keyed.is_empty() {
            return Ok(HashSet::new());
        }
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut silent = db.prepare_cached("SELECT EXISTS (SELECT 1 FROM bandcamp_pages WHERE page = ?1 AND streamable = 0)")?;
        let mut out = HashSet::new();
        for (asked, page) in keyed {
            if silent.query_row([&page], |r| r.get::<_, bool>(0))? {
                out.insert(asked);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CN4: a page keeps its last read's count by its normal form; silent only at 0, a page never read unknown, a page that is no
    /// album's keeps nothing.
    #[test]
    fn a_page_keeps_how_many_of_its_tracks_can_be_heard() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let (silent, heard, unread) = ("https://quay.bandcamp.com/album/silent", "https://quay.bandcamp.com/album/heard", "https://quay.bandcamp.com/album/unread");
        cat.keep_bandcamp_page(&format!("{silent}?from=search"), 0, 1).unwrap();
        cat.keep_bandcamp_page(heard, 0, 1).unwrap();
        cat.keep_bandcamp_page(heard, 2, 2).unwrap();
        cat.keep_bandcamp_page("https://quay.example.org/album/elsewhere", 0, 1).unwrap();
        let asked = [silent, heard, unread, "https://quay.example.org/album/elsewhere"];
        assert_eq!(cat.silent_bandcamp_pages(asked).unwrap(), HashSet::from([silent.to_string()]), "the read again replaces the count");
        assert!(cat.silent_bandcamp_pages([&*format!("http://quay.bandcamp.com:80/album/silent#t")]).unwrap().len() == 1, "by its normal form");
    }
}
