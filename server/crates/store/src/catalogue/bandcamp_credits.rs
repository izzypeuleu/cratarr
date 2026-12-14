//! A Bandcamp album page's artist on MusicBrainz, by the page (SCENARIOS-BCA BCA.4): the credit's name it was asked by, the
//! lookup's outcome as its asker writes it (`cratarr_records::app::bandcamp_credit`), and when. Never the catalogue's artists: an
//! artist is made only when someone opens them (C57).

use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use super::Catalogue;

pub(super) const SCHEMA: &str = "
-- BCA.4: a Bandcamp album page (its normal form, `bandcamp_pages::key`), the credit's name its artist was looked up by, the
-- lookup's outcome as its asker writes it, and when (`at`, epoch seconds).
CREATE TABLE IF NOT EXISTS bandcamp_credits (page TEXT PRIMARY KEY, credit TEXT NOT NULL, outcome TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
";

/// A page's lookup as kept: the credit's name it was asked by, its outcome (the asker's own form), and when it was kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptCredit {
    pub credit: String,
    pub outcome: String,
    pub at: i64,
}

impl Catalogue {
    /// `page`'s lookup kept as `outcome`, asked by `credit`, at `at`: what it kept before replaced. A page that is no album's keeps
    /// nothing. Blocking.
    pub fn keep_bandcamp_credit(&self, page: &str, credit: &str, outcome: &str, at: i64) -> Result<()> {
        let Some(page) = super::bandcamp_pages::key(page) else { return Ok(()) };
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            tx.prepare_cached(
                "INSERT INTO bandcamp_credits (page, credit, outcome, at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (page) DO UPDATE SET credit = excluded.credit, outcome = excluded.outcome, at = excluded.at",
            )?
            .execute(params![page, credit, outcome, at])?;
            Ok(())
        })
    }

    /// `page`'s lookup as kept, by its normal form; none where none is. On a reader. Blocking.
    pub fn bandcamp_credit(&self, page: &str) -> Result<Option<KeptCredit>> {
        let Some(page) = super::bandcamp_pages::key(page) else { return Ok(None) };
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut kept = db.prepare_cached("SELECT credit, outcome, at FROM bandcamp_credits WHERE page = ?1")?;
        Ok(kept.query_row([&page], |r| Ok(KeptCredit { credit: r.get(0)?, outcome: r.get(1)?, at: r.get(2)? })).optional()?)
    }

    /// The lookups whose outcome holds `text` (an artist's MusicBrainz id, BCA.7), each by its page: its asker reads which name
    /// them. On a reader. Blocking.
    pub fn bandcamp_credits_holding(&self, text: &str) -> Result<Vec<(String, KeptCredit)>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT page, credit, outcome, at FROM bandcamp_credits WHERE instr(outcome, ?1) > 0")?;
        let rows = st.query_map([text], |r| Ok((r.get(0)?, KeptCredit { credit: r.get(1)?, outcome: r.get(2)?, at: r.get(3)? })))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BCA.4: a page keeps its last lookup by its normal form, replaced by the next; a page that is no album's keeps nothing.
    #[test]
    fn a_page_keeps_its_last_lookup() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let page = "https://quay.bandcamp.com/album/tidewater";
        assert_eq!(cat.bandcamp_credit(page).unwrap(), None, "none asked yet");
        cat.keep_bandcamp_credit(&format!("{page}?from=search"), "Quay", "first", 1).unwrap();
        cat.keep_bandcamp_credit(page, "Quay", "second", 2).unwrap();
        let kept = KeptCredit { credit: "Quay".into(), outcome: "second".into(), at: 2 };
        assert_eq!(cat.bandcamp_credit("http://quay.bandcamp.com:80/album/tidewater#t").unwrap(), Some(kept), "the last, by its normal form");
        cat.keep_bandcamp_credit("https://quay.example.org/album/elsewhere", "Quay", "x", 1).unwrap();
        assert_eq!(cat.bandcamp_credit("https://quay.example.org/album/elsewhere").unwrap(), None);
    }
}
