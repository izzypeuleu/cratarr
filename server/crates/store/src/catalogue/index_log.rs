//! The library's change log for devices (SCENARIOS-S3 SE2): the catalogue's, in `cratarr_catalogue::index_log`; here the
//! catalogue's methods that read and write it on its file.

use std::collections::BTreeMap;

use anyhow::Result;
use cratarr_catalogue::index_log::{floor_in, log_one, logged_in, moved, rev_in, settle};
use rusqlite::Connection;

use super::Catalogue;

pub(super) use cratarr_catalogue::index_log::start;

impl Catalogue {
    /// `f` on a connection of its own, beside a writer in the middle of something long; in memory, the catalogue's own. Blocking.
    fn beside<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        f(&*self.reader()?)
    }

    /// Where the library's change log stands. Blocking.
    pub fn index_rev(&self) -> Result<i64> {
        self.beside(rev_in)
    }

    /// The items of each kind written after `after`, up to and with `upto`. Blocking.
    pub fn index_logged(&self, after: i64, upto: i64) -> Result<BTreeMap<String, Vec<i64>>> {
        self.beside(|db| logged_in(db, after, upto))
    }

    /// `kind`'s `item` changed, in what has no trigger to say so: a small cover made. Blocking.
    pub fn index_note(&self, kind: &str, item: i64) -> Result<()> {
        // SE1: the item's old row and its new one, in one transaction.
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| log_one(tx, kind, item))
    }

    /// Whether the log names anything but covers after `after`, up to and with `upto`. Covers are no rows and have a feed of their
    /// own, and a library's worth of them takes hours: at each a device would ask for a whole build, to hear nothing. Blocking.
    pub fn index_moved(&self, after: i64, upto: i64) -> Result<bool> {
        self.beside(|db| moved(db, after, upto))
    }

    /// The lowest rev a device can go on from. Blocking.
    pub fn index_floor(&self) -> Result<i64> {
        self.beside(floor_in)
    }

    /// The index as it stands now, each kind's rows as (id, print): every row that says something else than when last told, or
    /// has left, or is new, joins the log. `read_at` is where the log stood before these were read. Where it stood so still, the
    /// rows hold all that is logged, and the rev answered is the log's, past what this logged, so a device given these rows is not
    /// sent them again. Where something was written meanwhile, `read_at`: what the rows may lack comes by the feed. The first time
    /// there is nothing to compare with and no device told anything, so no row is logged, and none goes on from before. Blocking.
    pub fn index_settle(&self, read_at: i64, rows: &[(&str, &[(i64, u64)])]) -> Result<i64> {
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| settle(tx, read_at, rows))
    }

    /// Tests elsewhere: the crates' facts read again at the next asking. With no server behind them a build does not tell them.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn facts_forgotten_for_tests(&self) {
        *self.facts.lock().unwrap() = None;
    }

    /// Tests elsewhere: how long the facts kept took (seconds, `Kept::took`): what spaces the next build; none kept, none.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn facts_took_for_tests(&self) -> Option<i64> {
        self.facts.lock().unwrap().as_ref().map(|k| k.kept.took)
    }

    /// Tests elsewhere: the crates' facts as read kept past the library's builds since (`Library::builds`), as a build whose songs'
    /// facts are not read yet leaves them: since 3a-3 a build of the catalogue's own library reads them again at the next asking.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn facts_kept_past_builds_for_tests(&self) {
        let builds = self.library.get().and_then(std::sync::Weak::upgrade).map_or(0, |l| l.builds());
        // Its server's build too, which a build moves (G3: the server attached, as in production, so the facts see it).
        let built = self.server.get().and_then(std::sync::Weak::upgrade).map(|s| s.changed_at());
        if let Some(kept) = self.facts.lock().unwrap().as_mut() {
            kept.kept.stamps.credited = builds;
            if let Some(built) = built {
                kept.kept.stamps.built = built;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use cratarr_catalogue::index_log::LOG_MOST;
    use rusqlite::params;

    use super::*;
    use crate::catalogue::tests::copy;
    use crate::catalogue::{AlbumCopy, AudioMuseRow, BeatThisRow, TAG_BATCH};

    /// Two folders on the disk, the first with `files` files of one album in it, read and identified, each on its record.
    struct Library {
        roots: [PathBuf; 2],
        cat: Catalogue,
    }

    impl Drop for Library {
        fn drop(&mut self) {
            self.roots.iter().for_each(|r| {
                std::fs::remove_dir_all(r).ok();
            });
        }
    }

    fn library(name: &str, file: Option<&str>, files: usize) -> Library {
        let root = |n: u8| std::env::temp_dir().join(format!("cratarr-index-log-{name}-{n}-{}", std::process::id()));
        let roots = [root(0), root(1)];
        for r in &roots {
            std::fs::remove_dir_all(r).ok();
            std::fs::create_dir_all(r.join("A")).unwrap();
        }
        for n in 0..files {
            std::fs::write(roots[0].join(format!("A/{n:02}.flac")), format!("file {n}")).unwrap();
        }
        let cat = Catalogue::open(file.map(|f| roots[1].join(f)).as_deref(), roots.to_vec()).unwrap();
        cat.walk_all();
        cat.pretend_read_for_tests();
        cat.identify().unwrap();
        let held = Library { cat, roots };
        held.cat.assign_records(&[held.album()]).unwrap();
        held
    }

    impl Library {
        /// The album its first folder holds, as a build hands it over.
        fn album(&self) -> AlbumCopy {
            let db = self.cat.db();
            let mut st = db.prepare("SELECT track, rel, duration_ms FROM files WHERE folder = 0 ORDER BY rel").unwrap();
            let rows: Vec<(i64, String, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect();
            let listed: Vec<(i64, &str, i64)> = rows.iter().map(|(t, rel, ms)| (*t, rel.as_str(), *ms)).collect();
            AlbumCopy { files: rows.iter().map(|(_, rel, _)| (0, rel.clone())).collect(), ..copy(None, "A", "B", &listed) }
        }

        fn track(&self, n: usize) -> i64 {
            self.cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &format!("A/{n:02}.flac")).unwrap()
        }

        fn record(&self, n: usize) -> i64 {
            let track = self.track(n);
            self.cat.db().query_row("SELECT record FROM tracks WHERE id = ?1", [track], |r| r.get(0)).unwrap()
        }

        /// What `f` logged, by kind.
        fn logged_by(&self, f: impl FnOnce(&Catalogue)) -> BTreeMap<String, Vec<i64>> {
            let before = self.cat.index_rev().unwrap();
            f(&self.cat);
            self.cat.index_logged(before, i64::MAX).unwrap()
        }
    }

    fn just(kinds: &[(&str, &[i64])]) -> BTreeMap<String, Vec<i64>> {
        kinds.iter().map(|(k, items)| (k.to_string(), items.to_vec())).collect()
    }

    /// A retag reads a file's tags whole: every tag row of it written, one track logged.
    #[test]
    fn a_retag_logs_the_track_it_touched_and_no_other() {
        let l = library("retag", None, 3);
        let one = l.track(1);
        let logged = l.logged_by(|cat| cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), "A/01.flac", &[("title", "New"), ("artist", "Other"), ("genre", "Dub")]));
        assert_eq!(logged, just(&[("track", &[one])]));
    }

    /// Keep moves an album's rows into another library with their track ids.
    #[test]
    fn a_keep_logs_every_track_it_moves() {
        let l = library("keep", None, 2);
        let (a, b) = (l.track(0), l.track(1));
        let logged = l.logged_by(|cat| {
            cat.move_files(0, "A", 1, "B").unwrap();
        });
        let mut tracks = logged["track"].clone();
        tracks.sort_unstable();
        assert_eq!(tracks, [a.min(b), a.max(b)]);
        assert_eq!(logged.len(), 1, "{logged:?}");
    }

    /// A delete goes to the trash and retires when it is emptied: its tracks log both, and what retires names its record too.
    #[test]
    fn a_delete_logs_its_tracks_and_their_record_as_they_retire() {
        let l = library("delete", None, 2);
        let (a, record) = (l.track(0), l.record(0));
        let logged = l.logged_by(|cat| {
            cat.mark_trashed(cratarr_domain::ids::FolderKey::of_row(0), "A/00.flac", "token").unwrap();
        });
        assert_eq!(logged, just(&[("track", &[a])]), "in the trash it leaves the index");
        let logged = l.logged_by(|cat| {
            cat.db().execute("UPDATE tracks SET retired_at = 1, record = NULL WHERE id = ?1", [a]).unwrap();
        });
        assert_eq!(logged, just(&[("record", &[record]), ("track", &[a])]), "the record it left is another row now");
        let logged = l.logged_by(|cat| {
            cat.db().execute("DELETE FROM files WHERE track = ?1", [a]).unwrap();
        });
        assert_eq!(logged, just(&[("track", &[a])]));
    }

    /// The owner's proof for D08: a pass over a library as it was, to its end, logs nothing. What it does write is its links, its
    /// time and a first play's shape, none of which a row of the index says.
    #[test]
    fn a_pass_that_changes_nothing_logs_nothing() {
        let l = library("pass", None, 3);
        let album = l.album();
        let logged = l.logged_by(|cat| {
            assert!(cat.walk_all().is_empty());
            assert_eq!(cat.read_tags_batch(TAG_BATCH).unwrap(), 0);
            cat.identify().unwrap();
            cat.assign_records(std::slice::from_ref(&album)).unwrap();
            cat.record_links("jellyfin", "lib", &[("t1".into(), 0, "A/00.flac".into())], 100).unwrap();
            cat.set_meta("pass:cratarr", "1");
            cat.db().execute("INSERT INTO analysis_shape (folder, rel, spectrum) VALUES (0, 'A/00.flac', x'00')", []).unwrap();
        });
        assert_eq!(logged, BTreeMap::new());
    }

    #[test]
    fn a_write_that_changes_nothing_the_index_reads_logs_nothing() {
        let l = library("nothing", None, 1);
        let same = [
            "UPDATE files SET bitrate = bitrate",
            "UPDATE files SET issue = 'broken', issue_detail = 'x', error = 'y', mtime = 5",
            "UPDATE tracks SET was_title = 'x', back = NULL",
            "UPDATE records SET counting = 'x'",
        ];
        for sql in same {
            let logged = l.logged_by(|cat| {
                cat.db().execute(sql, []).unwrap();
            });
            assert_eq!(logged, BTreeMap::new(), "{sql}");
        }
    }

    /// Each table the index reads, each way a write reaches it: a table left out would part a device from a fresh index with
    /// nothing to say so.
    #[test]
    fn every_table_the_index_reads_logs_a_write() {
        let l = library("tables", None, 1);
        let (track, record) = (l.track(0), l.record(0));
        let file = "A/00.flac";
        let (cat, ours) = (&l.cat, &[track][..]);
        let in_file = just(&[("track", ours)]);
        let muse = just(&[("sound", ours), ("track", ours)]);
        let held = |sql: &str| {
            cat.db().execute_batch(sql).unwrap();
        };
        let cases: Vec<(String, BTreeMap<String, Vec<i64>>)> = vec![
            ("UPDATE files SET bitrate = 320".into(), in_file.clone()),
            ("UPDATE files SET duration_ms = 1".into(), in_file.clone()),
            ("UPDATE files SET bits = 24".into(), in_file.clone()),
            (format!("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, '{file}', 0, 'GENRE', 'genre', 'Jazz')"), in_file.clone()),
            ("UPDATE tags SET value = 'Dub'".into(), in_file.clone()),
            ("DELETE FROM tags".into(), in_file.clone()),
            (format!("UPDATE tracks SET born = 1 WHERE id = {track}"), just(&[("record", &[record]), ("track", ours)])),
            (format!("INSERT INTO analysis (folder, rel, size, mtime, version, analysed_at) VALUES (0, '{file}', 1, 1, 1, 1)"), in_file.clone()),
            ("UPDATE analysis SET bpm = 120".into(), in_file.clone()),
            ("UPDATE analysis SET four = 0.5".into(), in_file.clone()),
            ("DELETE FROM analysis".into(), in_file.clone()),
            (format!("INSERT INTO beat_this (folder, rel, size, mtime, beats, downbeats, at) VALUES (0, '{file}', 1, 1, x'00', x'00', 1)"), in_file.clone()),
            ("UPDATE beat_this SET meter = 3".into(), in_file.clone()),
            ("DELETE FROM beat_this".into(), in_file.clone()),
            (format!("INSERT INTO audiomuse (track, energy) VALUES ({track}, 0.5)"), muse.clone()),
            ("UPDATE audiomuse SET embedding = x'00000000'".into(), muse.clone()),
            ("DELETE FROM audiomuse".into(), muse.clone()),
            (format!("UPDATE records SET title = 'New' WHERE id = {record}"), just(&[("record", &[record])])),
            (format!("INSERT INTO record_artists (record, artist) VALUES ({record}, 1); INSERT INTO artists (born, name, key) VALUES (1, 'A', 'a')"), just(&[("artist", &[1])])),
            ("UPDATE artists SET name = 'B'".into(), just(&[("artist", &[1])])),
            ("UPDATE folders SET path = '/elsewhere' WHERE id = 1".into(), just(&[("library", &[1])])),
        ];
        for (sql, wanted) in cases {
            let logged = l.logged_by(|_| held(&sql));
            let sorted: BTreeMap<String, Vec<i64>> = logged.into_iter().map(|(k, mut v)| (k, { v.sort_unstable(); v })).collect();
            assert_eq!(sorted, wanted, "{sql}");
        }
    }

    /// A record nobody holds is no row of a device's index (a record not had, 0100): a discography or a label's page names
    /// hundreds, and each would cost every device a row. The track that joins one logs it, as it moves onto it.
    #[test]
    fn a_record_not_had_logs_nothing_for_devices() {
        let l = library("not-had", None, 1);
        let (track, had) = (l.track(0), l.record(0));
        let mut wanted = 0;
        let logged = l.logged_by(|cat| {
            let db = cat.db();
            db.execute("INSERT INTO records (born, title, artist, year) VALUES (1, 'Wanted', 'Someone', 2001)", []).unwrap();
            wanted = db.last_insert_rowid();
            for sql in ["UPDATE records SET title = 'Still Wanted', kind = 'ep' WHERE id = ?1", "UPDATE records SET retired_at = 5 WHERE id = ?1", "UPDATE records SET retired_at = NULL WHERE id = ?1"] {
                db.execute(sql, [wanted]).unwrap();
            }
        });
        assert_eq!(logged, BTreeMap::new(), "born, named and retired with no track: nothing");
        let mut logged = l.logged_by(|cat| {
            cat.db().execute("UPDATE tracks SET record = ?1 WHERE id = ?2", [wanted, track]).unwrap();
        });
        logged.values_mut().for_each(|items| items.sort_unstable());
        assert_eq!(logged, just(&[("record", &[had.min(wanted), had.max(wanted)]), ("track", &[track])]), "a track on it makes it a row");
        let logged = l.logged_by(|cat| {
            cat.db().execute("UPDATE records SET title = 'Had' WHERE id = ?1", [wanted]).unwrap();
        });
        assert_eq!(logged, just(&[("record", &[wanted])]), "held, it logs as any record does");
    }

    /// An artist only records not had credit, a discography's or a label's, is no row of a device's index either (C46): named
    /// and renamed, nothing. A record had crediting them makes them one.
    #[test]
    fn an_artist_of_records_not_had_logs_nothing_for_devices() {
        let l = library("artist-not-had", None, 1);
        let had = l.record(0);
        let logged = l.logged_by(|cat| {
            let db = cat.db();
            db.execute("INSERT INTO records (born, title) VALUES (1, 'Wanted')", []).unwrap();
            let wanted = db.last_insert_rowid();
            db.execute("INSERT INTO artists (born, name, key) VALUES (1, 'Someone', 'someone')", []).unwrap();
            let artist = db.last_insert_rowid();
            db.execute("INSERT INTO record_artists (record, artist) VALUES (?1, ?2)", [wanted, artist]).unwrap();
            db.execute("UPDATE artists SET name = 'Someone Else' WHERE id = ?1", [artist]).unwrap();
        });
        assert_eq!(logged, BTreeMap::new(), "an artist of a record not had: nothing");
        let logged = l.logged_by(|cat| {
            let db = cat.db();
            db.execute("INSERT INTO record_artists (record, artist) SELECT ?1, id FROM artists", [had]).unwrap();
            db.execute("UPDATE artists SET name = 'Someone'", []).unwrap();
        });
        assert_eq!(logged.get("artist").map(Vec::len), Some(1), "credited by a record had, it logs as any artist does");
    }

    /// AudioMuse is taken in whole, and SQLite would empty a table with no trigger on it in one step, row by row or not.
    #[test]
    fn audiomuses_rows_taken_in_whole_log_each_track() {
        let l = library("muse", None, 2);
        let (a, b) = (l.track(0), l.track(1));
        let row = |track: i64| AudioMuseRow { track, energy: Some(0.5), ..AudioMuseRow::default() };
        l.cat.replace_audiomuse(&[row(a), row(b)]).unwrap();
        let logged = l.logged_by(|cat| cat.replace_audiomuse(&[row(a)]).unwrap());
        let mut tracks = logged["track"].clone();
        tracks.sort_unstable();
        assert_eq!(tracks, [a.min(b), a.max(b)], "the one left too: it was deleted and written again");
        assert_eq!(logged["sound"].len(), 2);
    }

    /// The beats written by what the PC heard go by file, and through a statement of their own.
    #[test]
    fn beats_taken_in_log_their_file_as_it_stands() {
        let l = library("beats", None, 1);
        let (size, mtime) = l.cat.file_stamp(cratarr_domain::ids::FolderKey::of_row(0), "A/00.flac").unwrap();
        let row = BeatThisRow { folder: cratarr_domain::ids::FolderKey::of_row(0), rel: "A/00.flac".into(), size, mtime, beats: vec![500, 1000, 1500, 2000], downbeats: vec![500, 2000] };
        let logged = l.logged_by(|cat| cat.store_beat_this(std::slice::from_ref(&row)).unwrap());
        assert_eq!(logged, just(&[("track", &[l.track(0)])]));
    }

    #[test]
    fn an_item_keeps_only_its_latest_change_and_the_rev_goes_on() {
        let l = library("latest", None, 2);
        let (a, b) = (l.track(0), l.track(1));
        let before = l.cat.index_rev().unwrap();
        let set = |rel: &str, kbps: i64| {
            l.cat.db().execute("UPDATE files SET bitrate = ?2 WHERE rel = ?1", params![rel, kbps]).unwrap();
        };
        set("A/00.flac", 1);
        set("A/01.flac", 2);
        set("A/00.flac", 3);
        let now = l.cat.index_rev().unwrap();
        assert_eq!(now, before + 3, "each change a rev of its own");
        assert_eq!(l.cat.index_logged(before, now).unwrap(), just(&[("track", &[b, a])]), "in the order of their last change, once each");
        assert_eq!(l.cat.index_logged(now - 1, now).unwrap(), just(&[("track", &[a])]), "what came after a rev alone");
        assert_eq!(l.cat.index_logged(before, before + 1).unwrap(), BTreeMap::new(), "the row that held that rev went on");
    }

    /// `UPDATE OR IGNORE` hands its conflict handling to its triggers: an `OR REPLACE` in one of them would keep the old rev, and a
    /// device past that rev would never hear of it.
    #[test]
    fn a_statement_that_ignores_conflicts_still_moves_its_item_on() {
        let l = library("ignore", None, 1);
        let track = l.track(0);
        l.cat.db().execute("UPDATE files SET bitrate = 1", []).unwrap();
        let first = l.cat.index_rev().unwrap();
        l.cat.db().execute("UPDATE OR IGNORE files SET bitrate = 2", []).unwrap();
        assert_eq!(l.cat.index_logged(first, i64::MAX).unwrap(), just(&[("track", &[track])]));
    }

    /// Triggers on the file, not on one connection: whoever writes, and whenever it was opened last.
    #[test]
    fn the_log_holds_across_a_restart_and_a_write_from_any_connection() {
        let mut l = library("restart", Some("catalogue.sqlite"), 1);
        let track = l.track(0);
        let file = l.roots[1].join("catalogue.sqlite");
        let before = l.cat.index_rev().unwrap();
        l.cat.db().execute("UPDATE files SET bitrate = 1", []).unwrap();
        assert_eq!(l.cat.reader().map(|c| rev_in(&c).unwrap()).ok(), Some(before + 1), "beside the writer");
        l.cat = Catalogue::open(Some(&file), l.roots.to_vec()).unwrap();
        assert_eq!(l.cat.index_rev().unwrap(), before + 1, "a restart keeps where it stands");
        let other = Connection::open(&file).unwrap();
        other.execute("UPDATE files SET bitrate = 2", []).unwrap();
        drop(other);
        assert_eq!(l.cat.index_logged(before + 1, i64::MAX).unwrap(), just(&[("track", &[track])]));
        l.cat.db().execute("DELETE FROM index_log", []).unwrap();
        l.cat.db().execute("UPDATE files SET bitrate = 3", []).unwrap();
        assert_eq!(l.cat.index_rev().unwrap(), before + 3, "a rev is never handed out again, however much is pruned");
    }

    /// What a row said, as a settle is handed it.
    fn said(l: &Library, read_at: i64, tracks: &[(i64, u64)]) -> i64 {
        l.cat.index_settle(read_at, &[("track", tracks)]).unwrap()
    }

    fn settled(l: &Library, tracks: &[(i64, u64)]) -> i64 {
        said(l, l.cat.index_rev().unwrap(), tracks)
    }

    /// The first settle tells no one anything: no device holds a row to go on from.
    #[test]
    fn the_first_prints_log_nothing_and_no_rev_before_them_goes_on() {
        let l = library("first", None, 2);
        let (a, b) = (l.track(0), l.track(1));
        let before = l.cat.index_rev().unwrap();
        let rev = settled(&l, &[(a, 1), (b, 2)]);
        assert_eq!(rev, before, "nothing logged");
        assert_eq!(l.cat.index_floor().unwrap(), rev);
    }

    #[test]
    fn a_row_that_says_something_else_joins_the_log_with_no_write_to_it() {
        let l = library("moved", None, 3);
        let (a, b, c) = (l.track(0), l.track(1), l.track(2));
        let first = settled(&l, &[(a, 1), (b, 2), (c, 3)]);
        assert_eq!(settled(&l, &[(a, 1), (b, 2), (c, 3)]), first, "as it was: nothing");
        let rev = settled(&l, &[(a, 1), (b, 20), (c, 3)]);
        assert_eq!(rev, first + 1);
        assert_eq!(l.cat.index_logged(first, rev).unwrap(), just(&[("track", &[b])]));
        assert_eq!(settled(&l, &[(a, 1), (b, 20), (c, 3)]), rev, "and it is not told twice");
    }

    #[test]
    fn a_row_gone_or_new_joins_the_log() {
        let l = library("gone", None, 2);
        let (a, b) = (l.track(0), l.track(1));
        let first = settled(&l, &[(a, 1)]);
        let rev = settled(&l, &[(b, 2)]);
        let mut logged = l.cat.index_logged(first, rev).unwrap().remove("track").unwrap();
        logged.sort_unstable();
        assert_eq!(logged, [a.min(b), a.max(b)]);
    }

    /// A kind not handed over is no kind that went: each is compared with itself alone.
    #[test]
    fn kinds_are_held_apart() {
        let l = library("kinds", None, 1);
        let a = l.track(0);
        l.cat.index_settle(l.cat.index_rev().unwrap(), &[("track", &[(a, 1)]), ("record", &[(a + 100, 1)])]).unwrap();
        let before = l.cat.index_rev().unwrap();
        let rev = l.cat.index_settle(before, &[("record", &[(a + 100, 2)])]).unwrap();
        assert_eq!(l.cat.index_logged(before, rev).unwrap(), just(&[("record", &[a + 100])]), "and the track's row is no record that left");
    }

    /// Rows read before a write lack it, and a device told the log's rev would never be sent it.
    #[test]
    fn what_was_written_while_the_rows_were_read_comes_again() {
        let l = library("meanwhile", None, 2);
        let (a, b) = (l.track(0), l.track(1));
        settled(&l, &[(a, 1), (b, 2)]);
        let read_at = l.cat.index_rev().unwrap();
        l.cat.db().execute("UPDATE files SET bitrate = 9 WHERE track = ?1", [b]).unwrap();
        assert_eq!(said(&l, read_at, &[(a, 10), (b, 2)]), read_at, "where the rows were read");
        let logged = l.cat.index_logged(read_at, i64::MAX).unwrap().remove("track").unwrap();
        assert_eq!(logged, [b, a], "both to come, what this logged too");
    }

    #[test]
    fn a_log_past_its_most_goes_from_its_oldest_and_a_device_from_before_starts_again() {
        let l = library("most", None, 1);
        let a = l.track(0);
        settled(&l, &[(a, 1)]);
        let at = l.cat.index_rev().unwrap();
        {
            let db = l.cat.db();
            let tx = db.unchecked_transaction().unwrap();
            for item in 0..LOG_MOST + 3 {
                log_one(&tx, "artist", item).unwrap();
            }
            tx.commit().unwrap();
        }
        settled(&l, &[(a, 1)]);
        let floor = l.cat.index_floor().unwrap();
        assert!(floor > at, "{floor} over {at}");
        assert_eq!(l.cat.db().query_row("SELECT count(*) FROM index_log", [], |r| r.get::<_, i64>(0)).unwrap(), LOG_MOST);
        assert_eq!(l.cat.index_logged(at, floor).unwrap(), BTreeMap::new(), "nothing is left from before it");
    }

    #[test]
    fn a_folder_parked_is_no_library_until_it_is_back() {
        let l = library("parked", None, 1);
        let track = l.track(0);
        let root: &Path = &l.roots[0];
        let logged = l.logged_by(|cat| cat.set_folders(vec![l.roots[1].clone()]).unwrap());
        assert_eq!(logged["library"], [0], "its id for life, and no negative one");
        assert_eq!(logged["track"], [track], "its files went with it");
        let logged = l.logged_by(|cat| cat.set_folders(vec![root.to_path_buf(), l.roots[1].clone()]).unwrap());
        assert_eq!(logged["library"], [0]);
        assert_eq!(logged["track"], [track]);
    }
}
