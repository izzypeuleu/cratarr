//! 0.18's step, its part `facts` (SCENARIOS-VR01 VR42, VR43, VR48; DC1's FA15): what 0.17 kept of a record's lists, counts and
//! years carried onto 0.18's shapes once, at the first start, in one IMMEDIATE transaction whose last write is its mark.
//!
//! - **The lists keyed by reference** (H5): each 0.17 row (one per source, keyed by none) given its source's main reference for the
//!   record (`main_ref`: a link by hand, then a release before a group or master, then the surest), after the relabels below; a row
//!   whose source holds no reference on the record is listed and not carried, one of two references of one rank keyed by the pick and
//!   listed.
//! - **The relabels** (H1, N2, X1, X2): a MusicBrainz group a request was asked with by its id (`album_key` that group) is "asked";
//!   a MusicBrainz release found by a search, unconfirmed, on a record whose group is itself no guess (judged after "asked"), and no
//!   carried match's release, is "group". Every other "search" row stays a guess, re-judged by today's pairing at each read (the
//!   owner's 02:32): nothing stored decides it.
//! - **The counts** (M7): one by hand stays the record's pick, named as its source's main reference; one by hand naming a source that
//!   keeps no list (0.16's AcoustID) listed, no pick made; one worked out (`counted_by_hand` 0) set to none, its lists staying.
//! - **The years on their references** (H4, RV-5): Discogs' year of each album on its Discogs main reference (none: "asked, none"
//!   with its time; with no Discogs reference, for the record, counted apart); MusicBrainz's from `album_matches` on the release its
//!   match names (none found: "asked, none" for the record). `mb_releases` is not read for years.
//! - **The report** gives, per part, the rows read and written, every row not carried with why, the re-keys, relabels and counts
//!   set to none; and the carried name-found matches, per source, how many today's pairing confirms and how many stay guesses, each
//!   listed with why (VR48).

use cratarr_domain::ids::AccountId;
use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use super::Catalogue;
use super::credits::CreditRow;
use super::records::{Ref, ReferenceRow};
use cratarr_library::ids;

/// The part's mark in `meta`, holding its report.
pub const FACTS: &str = "018:facts";
/// The part `fold`'s (FA22): the merges it made, each "al-<from> into al-<into>".
pub const FOLD: &str = "018:fold";

/// What the user data kept that the part reads (the app reads it and hands it here).
#[derive(Debug, Clone, Default)]
pub struct FactsCarry {
    /// Discogs' answer for each record (`discogs_facts`): its year, or none (asked, none), and when.
    pub discogs: Vec<(i64, Option<i32>, i64)>,
    /// MusicBrainz's match of each record (`album_matches`): the release it names (none: none found), its year, and when.
    pub matches: Vec<(i64, Option<String>, Option<i32>, i64)>,
    /// The groups requests were asked with by their id (`album_key` the group itself, N2): (record, group).
    pub asked: Vec<(i64, String)>,
}

/// The part's report: counts by line, and the rows listed by why.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FactsReport {
    pub counts: BTreeMap<String, u64>,
    pub listed: BTreeMap<String, Vec<String>>,
}

impl FactsReport {
    pub(super) fn count(&mut self, line: &str, n: u64) {
        *self.counts.entry(line.to_string()).or_default() += n;
    }

    pub(super) fn list(&mut self, why: &str, row: String) {
        self.listed.entry(why.to_string()).or_default().push(row);
    }
}

/// The one reference of `source` that speaks for a record: a link pasted by hand, else its release (or album page) before its
/// release group or master, else the surest found (the References panel's and the step's one rule).
pub fn main_ref<'k>(refs: &'k [(Ref, ReferenceRow)], source: &str) -> Option<&'k (Ref, ReferenceRow)> {
    let kind = |r: &Ref| match r.kind.as_str() {
        "release" | "album" => 0,
        "release-group" | "master" => 1,
        _ => 2,
    };
    let how = |h: &str| match h {
        "hand" => 0,
        "files" => 1,
        "link" => 2,
        _ => 3,
    };
    refs.iter().filter(|(r, _)| r.source == source).min_by_key(|(r, row)| (row.how != "hand", kind(r), how(&row.how)))
}

fn refs_of(tx: &Connection, record: i64) -> Result<Vec<(Ref, ReferenceRow)>> {
    // SE2: the records' tables read here, made as the records.
    let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let mut st = tx.prepare_cached("SELECT source, kind, value, at, how, confirmed, read_at FROM \"references\" WHERE subject = ?1 ORDER BY source, kind, value")?;
    let rows = st.query_map([ids::record(record)], |r| {
        Ok((Ref { source: r.get(0)?, kind: r.get(1)?, value: r.get(2)? }, ReferenceRow { at: r.get(3)?, how: r.get(4)?, confirmed: r.get(5)?, read_at: r.get(6)? }))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whether two references of `source` share the main one's rank (an unclear key, listed).
fn unclear(refs: &[(Ref, ReferenceRow)], source: &str) -> bool {
    let rank = |(r, row): &(Ref, ReferenceRow)| (row.how != "hand", matches!(r.kind.as_str(), "release-group" | "master"), row.how.clone());
    let mut ranks: Vec<_> = refs.iter().filter(|(r, _)| r.source == source).map(rank).collect();
    ranks.sort();
    ranks.len() > 1 && ranks[0] == ranks[1]
}

impl Catalogue {
    /// The part `facts` (VR42), once: done before (its mark kept), its report; else run now, in one IMMEDIATE transaction whose last
    /// write is its mark, `after` heard after its writes and before its mark (what a test cuts it by: VR43). Blocking.
    pub fn step_018_facts(&self, carry: &FactsCarry, after: &dyn Fn() -> Result<()>) -> Result<FactsReport> {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let report = match self.store.write_blocking(|tx| {
            // SE2: catalogue.meta made as the catalogue, its file's owner.
            let meta_kept = crate::catalogue::as_catalogue(|| tx.query_row("SELECT value FROM meta WHERE key = ?1", [FACTS], |r| r.get::<_, String>(0)).optional())?;
            if let Some(kept) = meta_kept {
                return Ok(std::ops::ControlFlow::Break(serde_json::from_str(&kept).unwrap_or_default()));
            }
            let mut report = FactsReport::default();
            // "asked" first: a group a request was asked with by its id (N2).
            for (record, group) in &carry.asked {
                let n = tx.execute(
                    "UPDATE \"references\" SET how = 'asked' WHERE subject = ?1 AND source = 'musicbrainz' AND kind = 'release-group' AND value = ?2 AND how = 'search' AND confirmed = 0",
                    params![ids::record(*record), group],
                )?;
                report.count("relabelled asked", n as u64);
            }
            // "group": a release found by a search on a record whose group is no guess, and no carried match's release (X1, X2).
            let matched: BTreeSet<(i64, String)> = carry.matches.iter().filter_map(|(r, release, ..)| Some((*r, release.clone()?))).collect();
            let candidates: Vec<(String, String)> = tx
                .prepare(
                    "SELECT r.subject, r.value FROM \"references\" r WHERE r.source = 'musicbrainz' AND r.kind = 'release' AND r.how = 'search' AND r.confirmed = 0
                       AND EXISTS (SELECT 1 FROM \"references\" g WHERE g.subject = r.subject AND g.source = 'musicbrainz' AND g.kind = 'release-group'
                                     AND (g.how <> 'search' OR g.confirmed = 1))",
                )?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (subject, release) in candidates {
                let Some(record) = ids::record_number(&subject) else { continue };
                if matched.contains(&(record, release.clone())) {
                    report.list("a carried match's release: stays a guess, re-judged by the pairing", format!("{subject} {release}"));
                    continue;
                }
                tx.execute(
                    "UPDATE \"references\" SET how = 'group' WHERE subject = ?1 AND source = 'musicbrainz' AND kind = 'release' AND value = ?2",
                    params![subject, release],
                )?;
                report.count("relabelled group", 1);
            }
            // The lists keyed by reference (H5).
            let unkeyed: Vec<(i64, String, String, i64)> = tx
                .prepare("SELECT record, source, tracks, at FROM reference_tracks WHERE kind = '' ORDER BY record, source")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<rusqlite::Result<_>>()?;
            report.count("lists read", unkeyed.len() as u64);
            for (record, source, tracks, at) in &unkeyed {
                let refs = refs_of(tx, *record)?;
                tx.execute("DELETE FROM reference_tracks WHERE record = ?1 AND source = ?2 AND kind = ''", params![record, source])?;
                let Some((r, _)) = main_ref(&refs, source) else {
                    report.list("lists: no reference of its source on the record, not carried", format!("al-{record} {source}"));
                    continue;
                };
                if unclear(&refs, source) {
                    report.list("lists: two references of one rank, keyed by the first", format!("al-{record} {source} {}:{}", r.kind, r.value));
                }
                tx.execute(
                    "INSERT INTO reference_tracks (record, source, kind, value, tracks, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT (record, source, kind, value) DO UPDATE SET tracks = excluded.tracks, at = excluded.at WHERE excluded.at > reference_tracks.at",
                    params![record, source, r.kind, r.value, tracks, at],
                )?;
                report.count("lists keyed", 1);
            }
            // The counts (M7): by hand, the pick by its reference; worked out, none.
            let counts: Vec<(i64, String, bool)> = tx
                .prepare("SELECT id, counting, counted_by_hand FROM records WHERE counting IS NOT NULL")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (record, source, by_hand) in counts {
                if !by_hand {
                    tx.execute("UPDATE records SET counting = NULL, counting_ref = NULL WHERE id = ?1", [record])?;
                    report.count("counts worked out, set to none", 1);
                    continue;
                }
                let kept: Option<(String, String)> = tx
                    .query_row("SELECT kind, value FROM reference_tracks WHERE record = ?1 AND source = ?2 ORDER BY at DESC LIMIT 1", params![record, source], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?;
                match kept {
                    Some((kind, value)) => {
                        tx.execute("UPDATE records SET counting_ref = ?2 WHERE id = ?1", params![record, format!("{kind}\u{1f}{value}")])?;
                        report.count("picks by hand, named by their reference", 1);
                    }
                    None => {
                        tx.execute("UPDATE records SET counting = NULL, counting_ref = NULL, counted_by_hand = 0 WHERE id = ?1", [record])?;
                        report.list("picks by hand: a source that keeps no list of it, no pick made", format!("al-{record} {source}"));
                    }
                }
            }
            // The years on their references (H4).
            report.count("discogs_facts read", carry.discogs.len() as u64);
            for (record, year, at) in &carry.discogs {
                let refs = refs_of(tx, *record)?;
                let of = main_ref(&refs, "discogs").map(|(r, _)| super::facts::of_ref(&r.kind, &r.value));
                if of.is_none() {
                    report.count("discogs: asked, none, with no reference", 1);
                }
                super::facts::said_in(tx, *record, "year", "discogs", of.as_deref().unwrap_or(""), year.map(|y| y.to_string()).as_deref(), *at)?;
                report.count("years written: discogs", 1);
            }
            report.count("album_matches read", carry.matches.len() as u64);
            for (record, release, year, at) in &carry.matches {
                let of = release.as_deref().map(|r| super::facts::of_ref("release", r)).unwrap_or_default();
                super::facts::said_in(tx, *record, "year", "musicbrainz", &of, year.map(|y| y.to_string()).as_deref(), *at)?;
                report.count("years written: musicbrainz", 1);
            }
            after()?;
            // Its last write: its mark, holding its report.
            {
                // SE2: catalogue.meta made as the catalogue, its file's owner.
                let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
                tx.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", params![FACTS, serde_json::to_string(&report)?])?;
            }
            Ok(std::ops::ControlFlow::Continue(report))
        })? {
            std::ops::ControlFlow::Continue(kept) => kept,
            std::ops::ControlFlow::Break(early) => return Ok(early),
        };
        Ok(report)
    }

    /// The part `fold` (FA22, F40; RG2-wide, FA18): every two records of one tracklist joined once, in one IMMEDIATE transaction
    /// whose last write is its mark, listing each merge ("al-2899 into al-1790") for the HA session; a merged id answers as the record
    /// it went into on every route (RV3). Done before: none. `after` is heard before the mark (what a test cuts it by). Blocking.
    pub fn fold_018(&self, kinds: &[(i64, crate::settings::LibraryKind)], after: &dyn Fn() -> Result<()>) -> Result<Option<Vec<(i64, i64)>>> {
        self.store.write_blocking(|tx| {
            // SE2: catalogue.meta made as the catalogue, its file's owner.
            let meta_marked = crate::catalogue::as_catalogue(|| tx.query_row("SELECT 1 FROM meta WHERE key = ?1", [FOLD], |_| Ok(())).optional())?.is_some();
            if meta_marked {
                return Ok(None);
            }
            let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            let folded = super::records::fold_in(tx, at, kinds)?;
            after()?;
            let lines: Vec<String> = folded.iter().map(|(from, into)| format!("{} into {}", ids::record(*from), ids::record(*into))).collect();
            {
                // SE2: catalogue.meta made as the catalogue, its file's owner.
                let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
                tx.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", params![FOLD, serde_json::json!({ "folded": lines }).to_string()])?;
            }
            Ok(Some(folded))
        })
    }

    /// The carried name-found matches today's pairing confirms, and those that stay guesses with why (VR48's counts, the rehearsal's
    /// line): each `search` reference, unconfirmed, whose list is kept, held against the record's copies in a main library or own
    /// music (C15) by the holding's one pairing. By source. Blocking.
    pub fn matches_confirmed(&self, library: &dyn Fn(i64) -> cratarr_rules::holding::Library) -> Result<BTreeMap<String, (u64, Vec<String>)>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let rows: Vec<(i64, String, String, String)> = {
            let db = self.reader()?;
            let mut st = db.prepare(
                "SELECT CAST(substr(r.subject, 4) AS INTEGER), r.source, r.kind, r.value FROM \"references\" r
                  WHERE r.subject GLOB 'al-[0-9]*' AND r.how = 'search' AND r.confirmed = 0 AND r.kind IN ('release', 'album')",
            )?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?
        };
        let mut out: BTreeMap<String, (u64, Vec<String>)> = BTreeMap::new();
        // Every such record's copies in one read (the copy reader read once for the whole list).
        let records: Vec<i64> = rows.iter().map(|(r, ..)| *r).collect::<BTreeSet<i64>>().into_iter().collect();
        let held = self.copies_of(&records, library)?;
        for (record, source, kind, value) in rows {
            let lists = self.lists_kept(record)?;
            let entry = out.entry(source.clone()).or_default();
            let Some(list) = lists.iter().find(|l| l.reference.source == source && l.reference.kind == kind && l.reference.value == value) else {
                entry.1.push(format!("al-{record} {value}: its list not read"));
                continue;
            };
            let copies = held.get(&record).cloned().unwrap_or_default();
            if !list.guessed || copies.confirmed.contains(&list.reference) {
                entry.0 += 1;
                continue;
            }
            let why = if copies.copies.iter().all(|c| c.present == 0 || !matches!(library(c.folder), cratarr_rules::holding::Library::Main | cratarr_rules::holding::Library::Own(_))) {
                "no copy in a main library or own music"
            } else {
                "a track missing or mismatched"
            };
            entry.1.push(format!("al-{record} {value}: {why}"));
        }
        Ok(out)
    }
}

/// The part `wm`'s mark (SCENARIOS-WM WM.22): its report, in `FactsReport`'s shape.
pub const WM: &str = "018:wm";

/// How long 0.17's expectation of a folder (C50) still speaks at the step: its own week (`expect_record`).
const EXPECTED_WEEK: i64 = 7 * 86_400;

/// A value as a fact reads it (the one tag rule): what's left, else none.
fn cleaned(value: &str) -> Option<String> {
    use cratarr_rules::hygiene::{Field, value as clean};
    clean(Field::Album, value).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

impl Catalogue {
    /// The part `wm` (WM.22, T-WM-5, T-WM-9), once, before the part `fold`: WM's cleaned values at the upgrade, the raw tags kept.
    /// - **Provenance seeded** from what 0.17 holds alone: its C50 expectations still within their week, and the placings `seeds`
    ///   names (a fetcher's items still placed, listing their folder: the requests crate's to read), each a copy's placement row.
    /// - **A record named by a stamp** takes its clean name: a stamp beside a name is cut; a title that is only a stamp is merged into
    ///   the record a seeded placement names where its copy is that record's (WM.10 (b1): `identity::judge`), else titled as a file
    ///   with no album titles it, and listed as made by a stamp with no placement known (b2). Its artist line the same way.
    /// - **Artists and labels named by a stamp** are listed: their credits follow the files' cleaned names at the first build.
    /// One IMMEDIATE transaction whose last write is its mark (its report); `after` heard before the mark (what a test cuts it by). Done
    /// before: none. The merges, each (the record that went, the one it went into), are said for the user data to follow. Blocking.
    pub fn step_018_wm(&self, seeds: &[(i64, String, i64)], after: &dyn Fn() -> Result<()>) -> Result<Option<(FactsReport, Vec<(i64, i64)>)>> {
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| {
            if tx.query_row("SELECT 1 FROM meta WHERE key = ?1", [WM], |_| Ok(())).optional()?.is_some() {
                return Ok(None);
            }
            let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            let mut report = FactsReport::default();
            // Provenance from what 0.17 holds, never invented (T-WM-9).
            // SE2: the expectations are the records' to read, the placements the catalogue's to write: read, then seeded in their order.
            let expected: Vec<(i64, String, i64, i64)> = {
                let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
                tx.prepare("SELECT folder, dir, record, at FROM expected WHERE at >= ?1")?
                    .query_map([at - EXPECTED_WEEK], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                    .collect::<rusqlite::Result<_>>()?
            };
            let mut n = 0;
            for (folder, dir, record, when) in &expected {
                n += tx.prepare_cached("INSERT OR IGNORE INTO placements (folder, path, record, at) VALUES (?1, ?2, ?3, ?4)")?.execute(params![folder, dir, record, when])?;
            }
            report.count("placements seeded from expectations", n as u64);
            for (folder, dir, record) in seeds {
                let n = tx.execute("INSERT OR IGNORE INTO placements (folder, path, record, at) VALUES (?1, ?2, ?3, ?4)", params![folder, dir.trim_matches('/'), record, at])?;
                report.count("placements seeded from placed items", n as u64);
            }
            let placed = super::records::placed_in(tx)?;
            let mut merges: Vec<(i64, i64)> = Vec::new();
            let named: Vec<(i64, String, String)> = {
                // SE2: the records' table read here, made as the records.
                let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
                tx.prepare("SELECT id, COALESCE(title, ''), COALESCE(artist, '') FROM records WHERE merged_into IS NULL AND retired_at IS NULL ORDER BY id")?
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<rusqlite::Result<_>>()?
            };
            for (record, title, artist) in named {
                let (title_clean, artist_clean) = (cleaned(&title), cleaned(&artist));
                let title_stamped = !title.trim().is_empty() && title_clean.as_deref() != Some(title.trim());
                let artist_stamped = !artist.trim().is_empty() && artist_clean.as_deref() != Some(artist.trim());
                if !title_stamped && !artist_stamped {
                    continue;
                }
                let subject = ids::record(record);
                if title_stamped && title_clean.is_none() {
                    // A title only a stamp: its copy under a placement 0.17's evidence names is that record's, merged (WM.10 (b1)).
                    let files: Vec<(i64, String, i64)> = tx
                        .prepare(&format!(
                            "SELECT f.folder, f.rel, f.track FROM files f JOIN tracks t ON t.id = f.track WHERE t.record = ?1 AND t.retired_at IS NULL AND {} ORDER BY f.folder, f.rel",
                            super::PRESENT_F
                        ))?
                        .query_map([record], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                        .collect::<rusqlite::Result<_>>()?;
                    let places: Vec<(i64, String)> = files.iter().map(|(f, r, _)| (*f, r.clone())).collect();
                    if let Some(into) = super::provenance::placed_for(&placed, &places).filter(|into| *into != record) {
                        let folded = super::identity::fold(&artist_clean.clone().unwrap_or_default());
                        match super::provenance::judged_in(tx, &places, None, &folded, into)? {
                            Some(super::provenance::Placed::Copy { takes, .. }) => {
                                for (f, stays) in takes {
                                    let goes = files[f].2;
                                    if goes != stays {
                                        tx.execute(&format!("UPDATE tracks SET retired_at = ?2, record = NULL, back = NULL, {} WHERE id = ?1", super::REMEMBER), params![goes, at])?;
                                        super::taken_for_good(tx, goes, stays)?;
                                    }
                                }
                                tx.execute("UPDATE tracks SET record = ?2 WHERE record = ?1", params![record, into])?;
                                super::records::merge_records_in(tx, record, into)?;
                                report.list("merged by its seeded placement", format!("{subject} \"{title}\" into {}", ids::record(into)));
                                merges.push((record, into));
                                continue;
                            }
                            _ => report.list("a placement names another record, its tracks differ: not merged", format!("{subject} \"{title}\" ({})", ids::record(into))),
                        }
                    } else {
                        report.list("made by a stamp, no placement known", format!("{subject} \"{title}\""));
                    }
                }
                // Its clean name: the stamp cut, or as a file with no album titles it.
                let new_title = if title_stamped { title_clean.unwrap_or_else(|| super::records::UNKNOWN_ALBUM.to_string()) } else { title.clone() };
                let new_artist = if artist_stamped { artist_clean.unwrap_or_else(|| crate::serve::library::UNKNOWN_ARTIST.to_string()) } else { artist.clone() };
                {
                    // SE2: the records' table written here, made as the records.
                    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
                    tx.execute("UPDATE records SET title = ?2, artist = ?3 WHERE id = ?1", params![record, new_title, new_artist])?;
                }
                report.list("named again by the tag rule", format!("{subject} \"{title}\" by \"{artist}\" -> \"{new_title}\" by \"{new_artist}\""));
                report.count("records named again", 1);
            }
            for (table, line) in [("artists", "artists named by a stamp (their credits follow the cleaned files at the first build)"), ("labels", "labels named by a stamp (their credits follow the cleaned files at the first build)")] {
                let rows: Vec<(i64, String)> = {
                    // SE2: the records' tables read here (the catalogue's file's artists and labels), made as the records.
                    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
                    tx.prepare(&format!("SELECT id, name FROM {table} ORDER BY id"))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
                };
                for (id, name) in rows.into_iter().filter(|(_, name)| cleaned(name).as_deref() != Some(name.trim())) {
                    report.list(line, format!("{id} \"{name}\""));
                }
            }
            report.count("merged", merges.len() as u64);
            after()?;
            tx.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", params![WM, serde_json::to_string(&report)?])?;
            Ok(Some((report, merges)))
        })
    }
}

/// The part `covers`' mark (SCENARIOS-COUPLING COU.20, T-COU-21): its report, in `FactsReport`'s shape.
pub const COVERS: &str = "018:covers";

/// A 0.17 Change cover pick as its kept run gives it: the record it was for (`al-<n>`, followed through merges), the picture's bytes
/// read from what the run kept (the file it wrote), who and when (the run's), and the run, whose Undo drops the pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverPick {
    pub record: i64,
    pub bytes: Vec<u8>,
    pub who: Option<AccountId>,
    pub at: i64,
    pub run: i64,
}

impl Catalogue {
    /// The part `covers` (COU.20, T-COU-21), once: each 0.17 Change cover pick still kept and not undone (`picks`, the journal's,
    /// read by the app) becomes its record's chosen cover in Cratarr's store, by the hand, at its run's time; of two picks of one
    /// record the later stays. A record a hand picked since in the store keeps that. `unknown`: picks whose run 0.17 pruned (what the
    /// data folder still holds of them), listed: they can't be known as picks, so their records show their files' picture (C-COU-6).
    /// No file is read but the kept pictures, and none written. One IMMEDIATE transaction whose last write is its mark; `after` heard
    /// before it. Done before: none. Blocking.
    pub fn step_018_covers(&self, picks: &[CoverPick], unknown: &[String], after: &dyn Fn() -> Result<()>) -> Result<Option<FactsReport>> {
        // SE2: the records' tables written here, made as the records (its meta statements as the catalogue).
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            // SE2: catalogue.meta made as the catalogue, its file's owner.
            let meta_marked = crate::catalogue::as_catalogue(|| tx.query_row("SELECT 1 FROM meta WHERE key = ?1", [COVERS], |_| Ok(())).optional())?.is_some();
            if meta_marked {
                return Ok(None);
            }
            let mut report = FactsReport::default();
            let mut picks: Vec<&CoverPick> = picks.iter().collect();
            picks.sort_by_key(|p| (p.at, p.run));
            for p in picks {
                let Some(record) = super::records::merged_end(tx, p.record)? else {
                    report.list("a 0.17 cover pick of a record no longer known", ids::record(p.record));
                    continue;
                };
                let held: Option<(String, i64)> = tx.query_row("SELECT how, at FROM record_covers WHERE record = ?1", [record], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
                if held.as_ref().is_some_and(|(how, at)| how != super::covers::CARRIED && how != super::covers::FIRST && *at > p.at) {
                    report.list("a 0.17 cover pick a later hand pick keeps", ids::record(record));
                    continue;
                }
                let cover = super::covers::Cover {
                    mime: cratarr_media::serve::art::sniff(&p.bytes).to_string(),
                    bytes: p.bytes.clone(),
                    source: "upload".to_string(),
                    who: p.who.clone(),
                    at: p.at,
                    how: super::covers::CARRIED.to_string(),
                    run: Some(p.run),
                    change: None,
                };
                super::covers::keep_in(tx, record, &cover)?;
                report.count("0.17 cover picks carried", 1);
            }
            for u in unknown {
                report.list("a 0.17 cover pick whose run was pruned: its files' picture shows", u.clone());
            }
            after()?;
            {
                // SE2: catalogue.meta made as the catalogue, its file's owner.
                let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
                tx.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", params![COVERS, serde_json::to_string(&report)?])?;
            }
            Ok(Some(report))
        })
    }
}

/// The part `names`' mark (SCENARIOS-NAMES NAMES.16): its report.
pub const NAMES: &str = "018:names";
/// The part `artists`' mark (UPG.1's part, its Out store: NAMES.13, NAMES.17 (a), UPG.2, F54.7): kept in the user data's migration
/// report, the store it writes, as its last write.
pub const ARTISTS: &str = "018:artists";
/// The part `ghosts`' mark (MATCH.3, UPG.1's ghosts): the joins it made, each a Change with its Undo, in the user data's migration
/// report, written last.
pub const GHOSTS: &str = "018:ghosts";

use cratarr_domain::upgrade::Hid;

/// An entry's own list as the stores keep it: `al-<n>` a record it matched whole, `tr-<n>` a track of one it matched in part.
pub fn own_list(h: &Hid) -> Vec<String> {
    h.records.iter().map(|r| ids::record(*r)).chain(h.tracks.iter().map(|t| cratarr_rules::ids::song(*t))).collect()
}

impl Catalogue {
    /// The part `names` (NAMES.16), once: every artist's name worked out again from what is kept (its files' names beside its own id,
    /// each service's kept answer; no hand yet), asking no service. Its report lists each artist whose shown name changed (`renamed`:
    /// "ar-<n>: before -> after") and the round's artists (`round`): each live artist of a name two or more share as 0.17 left them
    /// (A2.1 split them by id), holding a MusicBrainz id, none of whose answers is kept. One IMMEDIATE transaction whose last write is
    /// its mark; `after` heard after its writes and before its mark (what a test cuts it by). Done before: none. Blocking.
    pub fn step_018_names(&self, after: &dyn Fn() -> Result<()>) -> Result<Option<FactsReport>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let (report, changed) = match self.store.write_blocking(|tx| {
            // SE2: catalogue.meta made as the catalogue, its file's owner.
            let meta_marked = crate::catalogue::as_catalogue(|| tx.query_row("SELECT 1 FROM meta WHERE key = ?1", [NAMES], |_| Ok(())).optional())?.is_some();
            if meta_marked {
                return Ok(std::ops::ControlFlow::Break(None));
            }
            let mut report = FactsReport::default();
            let before: BTreeMap<i64, String> = tx.prepare("SELECT id, name FROM artists WHERE merged_into IS NULL")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            let round: Vec<i64> = tx
                .prepare(
                    "SELECT a.id FROM artists a WHERE a.merged_into IS NULL
                       AND (SELECT count(*) FROM artists b WHERE b.key = a.key AND b.merged_into IS NULL) > 1
                       AND EXISTS (SELECT 1 FROM \"references\" r WHERE r.subject = 'ar-' || a.id AND r.source = 'musicbrainz' AND r.kind = 'artist')
                       AND NOT EXISTS (SELECT 1 FROM artist_said s WHERE s.artist = a.id AND s.source = 'musicbrainz')
                     ORDER BY a.id",
                )?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let changed = super::artists::names_again(tx)?;
            for artist in &changed {
                let now: String = tx.query_row("SELECT name FROM artists WHERE id = ?1", [artist], |r| r.get(0))?;
                report.list("renamed", format!("{}: {} -> {now}", ids::artist(*artist), before.get(artist).map_or("", String::as_str)));
            }
            report.count("renamed", changed.len() as u64);
            for a in &round {
                report.list("round", ids::artist(*a));
            }
            report.count("round", round.len() as u64);
            after()?;
            {
                // SE2: catalogue.meta made as the catalogue, its file's owner.
                let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
                tx.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", params![NAMES, serde_json::to_string(&report)?])?;
            }
            Ok(std::ops::ControlFlow::Continue((report, changed)))
        })? {
            std::ops::ControlFlow::Continue(kept) => kept,
            std::ops::ControlFlow::Break(early) => return Ok(early),
        };
        // A name shown anew: the library builds with it (every surface names the artist so).
        if !changed.is_empty() {
            self.changed_outside_pass();
        }
        Ok(Some(report))
    }

    /// The round's artists (NAMES.16): the names part's list; none before it ran. Blocking.
    pub fn round_018(&self) -> Result<Vec<i64>> {
        let Some(kept) = self.meta(NAMES) else { return Ok(Vec::new()) };
        let report: FactsReport = serde_json::from_str(&kept).unwrap_or_default();
        Ok(report.listed.get("round").into_iter().flatten().filter_map(|a| ids::artist_number(a)).collect())
    }

    /// What 0.17's entries of these keys (an Out entry's, an "Artist is" condition's: 0.17 matched both alike) hid, as the step reads
    /// it (NAMES.13, NAMES.17 (a), UPG.2, UPG.4, F54.7): the domain's decision (`cratarr_domain::upgrade::hid`) over `library_017`. A
    /// key that matched nothing is left out (it stays by name). Asks nothing. Blocking.
    pub fn out_017(&self, keys: &[String]) -> Result<std::collections::HashMap<String, Hid>> {
        let lib = self.library_017()?;
        Ok(keys.iter().filter_map(|k| Some((k.clone(), cratarr_domain::upgrade::hid(&lib, k)?))).collect())
    }

    /// 0.17's library as the step reads it (`cratarr_domain::upgrade::Library017`): every live track's record and its files' credits
    /// as tagged (artist, album artist, artists list); every live artist's names (its shown name, its name before the step's `names`
    /// part, its files' spellings beside its id) and its records. Asks nothing. Blocking.
    pub fn library_017(&self) -> Result<cratarr_domain::upgrade::Library017> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let before = self.names_017()?;
        let db = self.reader()?;
        let mut lib = cratarr_domain::upgrade::Library017::default();
        let mut st = db.prepare(&format!(
            "SELECT t.id, t.record, g.value FROM tracks t JOIN files f ON f.track = t.id JOIN tags g ON g.folder = f.folder AND g.rel = f.rel
             WHERE t.retired_at IS NULL AND t.record IS NOT NULL AND {} AND g.name IN ('artist', 'albumartist', 'artists')",
            super::PRESENT_F
        ))?;
        for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))? {
            let (track, record, value) = row?;
            lib.tracks.entry(track).or_insert_with(|| (record, Vec::new())).1.push(value);
        }
        let mut names_of: BTreeMap<i64, BTreeSet<String>> = BTreeMap::new();
        let mut st = db.prepare("SELECT ra.record, ra.artist, a.name, ra.spelled FROM record_artists ra JOIN artists a ON a.id = ra.artist WHERE a.merged_into IS NULL")?;
        for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?)))? {
            let (record, artist, name, spelled) = row?;
            lib.artists.entry(artist).or_default().1.insert(record);
            let names = names_of.entry(artist).or_default();
            names.insert(name);
            names.extend(spelled);
            names.extend(before.get(&artist).cloned());
        }
        for (artist, names) in names_of {
            lib.artists.entry(artist).or_default().0 = names.into_iter().collect();
        }
        Ok(lib)
    }

    /// The Discogs artist id each artist here holds (UPG.8), by its id. Blocking.
    pub fn artist_discogs_ids(&self) -> Result<BTreeMap<i64, u64>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT subject, value FROM \"references\" WHERE source = 'discogs' AND kind = 'artist' AND subject GLOB 'ar-[0-9]*' ORDER BY subject")?;
        let rows: Vec<(String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows.into_iter().filter_map(|(s, v)| Some((ids::artist_number(&s)?, v.parse().ok()?))).collect())
    }

    /// The MusicBrainz artist ids each artist here holds (UPG.9), by its id, each artist's in the order its page reads them
    /// (`artist_known`'s: by value). Blocking.
    pub fn artist_mbids(&self) -> Result<BTreeMap<i64, Vec<String>>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT subject, value FROM \"references\" WHERE source = 'musicbrainz' AND kind = 'artist' AND subject GLOB 'ar-[0-9]*' ORDER BY subject, value")?;
        let rows: Vec<(String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut out: BTreeMap<i64, Vec<String>> = BTreeMap::new();
        for (subject, value) in rows {
            if let Some(artist) = ids::artist_number(&subject) {
                out.entry(artist).or_default().push(value);
            }
        }
        Ok(out)
    }

    /// Every live artist's name as 0.17 left it: its shown name, else the name the step's `names` part renamed it from (its report's
    /// `renamed`). Blocking.
    pub fn names_017(&self) -> Result<BTreeMap<i64, String>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let mut names: BTreeMap<i64, String> = self.reader()?.prepare("SELECT id, name FROM artists WHERE merged_into IS NULL")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let report: FactsReport = self.meta(NAMES).and_then(|kept| serde_json::from_str(&kept).ok()).unwrap_or_default();
        for line in report.listed.get("renamed").into_iter().flatten() {
            // "ar-<n>: before -> after"
            let Some((artist, rest)) = line.split_once(": ") else { continue };
            let (Some(artist), Some((was, _))) = (ids::artist_number(artist), rest.rsplit_once(" -> ")) else { continue };
            if names.contains_key(&artist) {
                names.insert(artist, was.to_string());
            }
        }
        Ok(names)
    }
}

/// The part `credits`' mark (SCENARIOS-CRED CRED.17): its report, in `FactsReport`'s shape.
pub const CREDITS: &str = "018:credits";

/// The 0.18 step's parts, in the order the server runs them (main.rs): NAMES.16's `names` and UPG.1's `artists` (its Out store, DC3a
/// 3a-3) before `credits`, since credits resolve to artist ids (CRED.17's Run), `names` first so entries resolve against the names
/// shown (UPG's set).
pub const PARTS: [&str; 9] = [FACTS, WM, FOLD, COVERS, NAMES, ARTISTS, GHOSTS, super::artist_rows::ROWS, CREDITS];

/// What 0.17 kept of the records' credits, read from the user data by the caller (CRED.17): each MusicBrainz release's tracks that
/// perform works, with each work's composers (`mb_releases.facts`' tracks, `mb_works`), and its Discogs links (`Stored.discogs`);
/// each album's Discogs facts' credits, kept by name (`discogs_facts` `album:<id>`), with the master and release they were read by.
#[derive(Debug, Clone, Default)]
pub struct CreditsCarry {
    /// A release's id: its tracks' (disc, position, composers as (MusicBrainz id, name)), and its Discogs links ("master:<id>").
    pub releases: BTreeMap<String, (Vec<(u32, u32, Vec<(String, String)>)>, Vec<String>)>,
    /// An album (`al-<n>`): its Discogs credits as 0.17 kept them (name, role, tracks as Discogs writes them), and the master and
    /// release they were read by.
    pub discogs: BTreeMap<String, (Vec<(String, String, Option<String>)>, Option<u64>, Option<u64>)>,
}

/// A Discogs credit's tracks as 0.17 kept them ("A4, B3", "A1 to A3", "1-4") as positions on Discogs' list (each side or disc a disc
/// of it, its tracks numbered from 1): what the kept list's pairing places. None where a position doesn't read so.
fn positions_said(tracks: &str) -> Option<Vec<(u32, u32)>> {
    let one = |p: &str| -> Option<(u32, u32)> {
        let p = p.trim();
        if let Some((d, n)) = p.split_once(['-', '.']) {
            return Some((d.trim().parse().ok()?, n.trim().parse().ok()?));
        }
        let letters: String = p.chars().take_while(char::is_ascii_alphabetic).collect();
        let number: u32 = p[letters.len()..].trim().parse().ok()?;
        let disc = match letters.chars().next() {
            Some(c) => (c.to_ascii_uppercase() as u32).checked_sub('A' as u32)? + 1,
            None => 1,
        };
        Some((disc, number))
    };
    let mut out = Vec::new();
    for part in tracks.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        match part.split_once(" to ") {
            Some((a, b)) => {
                let ((d1, n1), (d2, n2)) = (one(a)?, one(b)?);
                if d1 != d2 || n2 < n1 {
                    return None;
                }
                out.extend((n1..=n2).map(|n| (d1, n)));
            }
            None => out.push(one(part)?),
        }
    }
    (!out.is_empty()).then_some(out)
}

impl Catalogue {
    /// The part `credits` (SCENARIOS-CRED CRED.17), once: what 0.17 kept fills the credits store, and nothing is asked. In one
    /// IMMEDIATE transaction whose last write is its mark; `after` heard after its writes and before its mark (what a test cuts it by).
    /// - **MusicBrainz's:** each work's composers on the tracks that perform it, by the release's disc and place, for the record holding
    ///   the release. The performers 0.17 kept (no tracks, no instrument) are left to the works pass's next read (OQ-CRED-2 (a)).
    /// - **Discogs':** each kept credit, by its name (0.17 kept no id), its role and its tracks, counted only where its master counts
    ///   (T-CRED-13, T-CRED-14): MusicBrainz's link (the record's release's `Stored.discogs`), or a kept Discogs list today's pairing
    ///   confirms whole; else kept as an unshown fact of a guess, and counted in the report.
    /// - **The files':** nothing to carry: their credits are read from their tags, and reader 10's re-read reads the role tags.
    ///
    /// No artist is made, no file read. Done before: none. Blocking.
    pub fn step_018_credits(&self, carry: &CreditsCarry, after: &dyn Fn() -> Result<()>) -> Result<Option<FactsReport>> {
        // SE2: the records' tables written here, made as the records (its meta statements as the catalogue).
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            // SE2: catalogue.meta made as the catalogue, its file's owner.
            let meta_marked = crate::catalogue::as_catalogue(|| tx.query_row("SELECT 1 FROM meta WHERE key = ?1", [CREDITS], |_| Ok(())).optional())?.is_some();
            if meta_marked {
                return Ok(None);
            }
            let at = super::now();
            let mut report = FactsReport::default();
            let holder = |release: &str| -> Result<Option<i64>> {
                let subject: Option<String> = tx
                    .query_row(
                        "SELECT subject FROM \"references\" WHERE source = 'musicbrainz' AND kind = 'release' AND value = ?1 AND subject GLOB 'al-[0-9]*'",
                        [release],
                        |r| r.get(0),
                    )
                    .optional()?;
                Ok(subject.as_deref().and_then(ids::record_number))
            };
            for (release, (tracks, _)) in &carry.releases {
                let Some(record) = holder(release)? else { continue };
                let rows: Vec<CreditRow> = tracks
                    .iter()
                    .flat_map(|(disc, position, composers)| {
                        composers.iter().map(move |(id, name)| CreditRow { track: vec![(*disc, *position)], person: Some(id.clone()), name: name.clone(), word: "composer".into(), ..Default::default() })
                    })
                    .collect();
                if rows.is_empty() {
                    continue;
                }
                report.count("records given MusicBrainz's composers", 1);
                report.count("MusicBrainz's composer credits", rows.len() as u64);
                super::credits::keep_credits_in(tx, record, "musicbrainz", &format!("release:{release}"), Some(&rows), false, at)?;
            }
            for (album, (credits, master, release)) in &carry.discogs {
                let Some(record) = ids::record_number(album) else { continue };
                let Some(record) = super::records::merged_end(tx, record)? else { continue };
                if credits.is_empty() {
                    continue;
                }
                // By MusicBrainz's link: the record's own release's links name the master or release the facts came by.
                let releases: Vec<String> = tx
                    .prepare_cached("SELECT value FROM \"references\" WHERE subject = ?1 AND source = 'musicbrainz' AND kind = 'release'")?
                    .query_map([ids::record(record)], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                let links: Vec<String> = releases.iter().filter_map(|r| carry.releases.get(r).map(|(_, l)| l.clone())).flatten().collect();
                let by_link = master.is_some_and(|m| links.contains(&format!("master:{m}"))) || release.is_some_and(|r| links.contains(&format!("release:{r}")));
                // Else by today's pairing: a kept Discogs list that a copy's files pair with whole.
                let by_pairing = !by_link && {
                    let lists = super::lists::lists_in(tx, record)?;
                    let copies = super::holding::copy_files_in(tx, record)?;
                    lists.iter().filter(|l| l.reference.source == "discogs").any(|l| copies.values().any(|files| cratarr_domain::facts::confirms(&l.tracks, files)))
                };
                let guess = !(by_link || by_pairing);
                let rows: Vec<CreditRow> = credits
                    .iter()
                    .map(|(name, role, tracks)| CreditRow {
                        track: tracks.as_deref().and_then(positions_said).unwrap_or_default(),
                        tracks_said: tracks.clone(),
                        name: name.clone(),
                        word: role.clone(),
                        ..Default::default()
                    })
                    .map(|mut r| {
                        // A position 0.17 kept that reads as none stays as written, on no track (T-CRED-6).
                        if r.track.is_empty() && r.tracks_said.is_some() {
                            r.track = vec![(0, 0)];
                        }
                        r
                    })
                    .collect();
                let kind = if by_link { "Discogs credits counted by MusicBrainz's link" } else if by_pairing { "Discogs credits counted by the pairing" } else { "Discogs credits kept unshown (a guess's)" };
                report.count(kind, rows.len() as u64);
                if guess {
                    report.list("Discogs credits kept unshown: its master found by name, today's pairing confirming it not", ids::record(record));
                }
                let of = format!("release:{}", release.or(*master).unwrap_or_default());
                super::credits::keep_credits_in(tx, record, "discogs", &of, Some(&rows), guess, at)?;
            }
            after()?;
            {
                // SE2: catalogue.meta made as the catalogue, its file's owner.
                let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
                tx.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", params![CREDITS, serde_json::to_string(&report)?])?;
            }
            Ok(Some(report))
        })
    }
}
