//! The catalogue (decision 0008): every audio file in the playlist folder and the extra folders, its tags as stored,
//! and each server's id for it, in one SQLite file in the data folder (or in memory without one). Its track ids are the
//! truth everything else names (0101): a lost file is restored from the nightly backup, never made anew in passing (a new
//! one gives out no ids until an administrator starts them afresh; `Library::fresh_track_ids`).
//!
//! Passes run in the background (`run`): walk the folders (size and modification time decide what changed), read
//! the tags of new and changed files a batch at a time, then ask every server for its tracks (paged, then only what
//! changed) and link each to a file. A folder that cannot be read, or that walks to nothing where it had files, keeps its
//! rows and reports it: an unmounted folder must never look like "everything was deleted".

mod adding;
pub mod artist_rows;
#[cfg(test)]
mod artist_rows_tests;
#[cfg(test)]
mod adding_tests;
#[cfg(test)]
mod an1_tests;
#[cfg(test)]
mod h1_tests;
#[cfg(test)]
mod held_tests;
mod artists;
pub mod covers;
pub mod credits;
mod credit_hand;
pub use artists::Credits;
pub use credit_hand::{HandCredit, HandMain, MainNow};
mod editions;
pub mod bandcamp_credits;
pub mod bandcamp_pages;
pub mod facts;
mod first;
pub mod guard;
pub mod holding;
pub mod identity;
pub mod issues_known;
mod index_log;
pub mod changed_files;
#[cfg(test)]
mod coupling_tests;
#[cfg(test)]
mod genre_words_tests;
#[cfg(test)]
mod lines_now_tests;
#[cfg(test)]
mod join_tests;
#[cfg(test)]
mod keys_tests;
#[cfg(test)]
mod judging_tests;
mod provenance;
#[cfg(test)]
mod step_018_tests;
#[cfg(test)]
mod wm_tests;
pub mod labels;
pub mod label_join;
pub mod lists;
pub mod normalise;
pub mod record_log;
pub mod records;
pub mod library_ids;
pub mod signals;
pub mod step_018;
pub use artists::Opening;
pub use artists::{ArtistState, Beside, CreditKept, Joined, NameSaid, files_names};
use std::collections::BTreeMap;
#[cfg(test)]
use std::collections::HashMap;
#[cfg(any(test, feature = "test-utils"))]
use std::path::PathBuf;
#[cfg(test)]
use std::path::Path;
use std::sync::atomic::AtomicU64;
#[cfg(test)]
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, RwLock};
#[cfg(test)]
use std::time::Duration;
#[cfg(test)]
use anyhow::Result;
#[cfg(test)]
use rusqlite::params;
pub use first::{First, FirstAlbums};
pub use normalise::FolderRules;

/// A file the catalogue counts: neither gone (no longer where it was, waiting to be recognised elsewhere) nor in the
/// trash.
/// A file that counts: in a folder in use (a parked folder's are negative, see `set_folders`), there, not in the trash.
const PRESENT: &str = "folder >= 0 AND gone_at IS NULL AND trashed IS NULL";
/// The same, with the files table named `f` (in a join with `source_ids`, which has a folder too).
const PRESENT_F: &str = "f.folder >= 0 AND f.gone_at IS NULL AND f.trashed IS NULL";

/// T2's test of "the same bytes", one test read by two rules of their own (the backup's `SHARED_WITH`, room's `FREE_OF_ROOM`):
/// file `$o` lies on file `$f`'s track with its size and time, as a copy keeps its original's (C38 keeps both), and is present
/// (in a folder in use, neither gone nor in a trash). Text, so that each rule's SQL holds it whole.
macro_rules! same_bytes {
    ($o:literal, $f:literal) => {
        concat!($o, ".track = ", $f, ".track AND ", $o, ".size = ", $f, ".size AND ", $o, ".mtime = ", $f, ".mtime AND ", $o, ".folder >= 0 AND ", $o, ".gone_at IS NULL AND ", $o, ".trashed IS NULL")
    };
}

/// A file's place in the catalogue: its folder and path there.
type Place = (i64, String);

// SE2: the file states are the catalogue's.
use cratarr_catalogue::files::{FAILED, PENDING, READ};

/// A kept list as made, with when: of the maker's own type (`Arc::downcast`).
pub type KeptAt = (std::time::Instant, Arc<dyn std::any::Any + Send + Sync>);

/// A list made of the catalogue and kept between asks (search's missing albums: `cratarr_search`'s `all_missing`): the list, of the
/// maker's own type, when it was made, and its making's marks: one making at a time; whether the last making behind failed. Kept on
/// the catalogue, as its crates' facts are, never once per process (0.18.1).
#[derive(Default)]
pub struct KeptList {
    pub list: Mutex<Option<KeptAt>>,
    pub making: std::sync::atomic::AtomicBool,
    pub failed: std::sync::atomic::AtomicBool,
}

/// SE2: a statement on the catalogue file's `meta` made as the catalogue, the file's owner, from inside another owner's function
/// (the records' and the media's step marks).
pub(crate) fn as_catalogue<R>(f: impl FnOnce() -> R) -> R {
    cratarr_core::db::owned::as_owner::<cratarr_catalogue::Mark, R>(f)
}

pub struct Catalogue {
    /// Its writer and its kept readers (SCENARIOS-ST1.1).
    store: cratarr_core::db::Store,
    /// How many readers it opened (`reader`): what a test counts.
    #[cfg(any(test, feature = "test-utils"))]
    readers: std::sync::atomic::AtomicUsize,
    /// How many times its missing albums were made (`missing_everywhere`): what a test counts (0.18.1, the stall of 2026-12-02: one
    /// making at a time).
    #[cfg(any(test, feature = "test-utils"))]
    missing_makings: std::sync::atomic::AtomicUsize,
    /// How many times the background loop was poked for a pass (`poke`): what a test counts (the pass that chained itself,
    /// 2026-12-07).
    #[cfg(any(test, feature = "test-utils"))]
    pokes: std::sync::atomic::AtomicUsize,
    /// A test's hold on the next making of its missing albums (`hold_missing_for_tests`): it waits for the sender, or its drop.
    #[cfg(any(test, feature = "test-utils"))]
    missing_hold: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    /// The folders in use, by their ids for life.
    folders: RwLock<InUse>,
    progress: Mutex<Progress>,
    /// A whole pass has ended since the start: the libraries' files are read (PL1: a library's layout is no longer pending).
    passed: std::sync::atomic::AtomicBool,
    /// Asks the background loop for a pass now (settings changed, a playlist was edited…).
    poke: tokio::sync::Notify,
    /// Told when files were read again outside a pass (`reread`), or a pass ended: the library is built from them at once.
    reread: tokio::sync::Notify,
    /// How many times the rows were told changed, at each pass's end and each change outside one (`told`): what the library looks
    /// again by (RF8). A count, as a second is not one: a change told in the second of the library's last look went unseen until the
    /// next pass (run 12's close: RY01's Undo told at its first `set_tracks`, was looked at half done, and the rest was told in that
    /// second).
    told: AtomicU64,
    /// How much the passes have done since the server started (files read, folders walked, links made): what shows a
    /// long pass moving (0.9.7: a reader's reread of every file takes hours on the NAS, and Cratarr's own library
    /// looked stopped to the watch on the servers' scans).
    worked: std::sync::atomic::AtomicU64,
    /// The crates' facts, as last built, with what they were built from (`build_crate_facts`). Held only to read or swap them, never
    /// while they are built: a reader gets the last complete version at once (SCENARIOS-S3.1).
    facts: Mutex<Option<KeptFacts>>,
    /// One build of the facts at a time (`build_crate_facts`). 0.9.7's lesson: each request read the facts again over every file,
    /// three at a time on each Home, and the sim went past 768 MB. The bound now: one build at a time, so at most the kept version
    /// and the one being built are held, never more.
    facts_building: Mutex<()>,
    /// Told when a build ends: a background reader waiting for the first version (`crate_facts`, none built yet) wakes.
    facts_built: std::sync::Condvar,
    /// The writes since the facts were built (`count_facts_writes`).
    facts_writes: Arc<FactsWrites>,
    /// The facts' builds failed in a row, and the last error's first line (SCENARIOS-FB): what holds the next one back. In memory: a
    /// restart tries once at once.
    facts_failed: Mutex<Option<(cratarr_domain::facts_due::Failed, String)>>,
    /// The facts' job's wake (SCENARIOS-S3.1: the crates' watcher, `set_facts_hook`): told when a reader finds them due. None (a test,
    /// a tool): a reader due them builds them itself, as before.
    facts_hook: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    /// What lets go of results kept over the facts' version before, each by its name, told once a new version is swapped in
    /// (`on_facts_swapped`; the radio's index, the alike layers).
    facts_swapped: Mutex<Vec<(&'static str, Box<dyn Fn() + Send + Sync>)>>,
    /// Each folder's tag rules (OQ-GEN-22), as the library last set them (`set_folder_rules`): how the crates' facts split a
    /// file's words fields, by its library's encoding.
    folder_rules: RwLock<FolderRules>,
    /// Each folder's library kind, as the library last set them (`set_folder_kinds`): what the walk's guard holds (R19a).
    kinds: RwLock<BTreeMap<i64, crate::settings::LibraryKind>>,
    /// Rows written to what the crates' facts are read from (`count_facts_writes`).
    facts_written: Arc<AtomicU64>,
    /// How far above its start the last facts build's memory peaked, in MB (`Steps::grew_mb`): the room the next one waits for.
    facts_need_mb: AtomicU64,
    /// Its track ids lost (0101, the owner 2026-11-04: Cratarr stops and says so): a catalogue made anew while the user
    /// data remembers another. No ids are given out meanwhile (`identify`).
    ids_lost: std::sync::atomic::AtomicBool,
    /// How many album actions are moving a copy's files now (`copies_moving`).
    moving: Arc<AtomicU64>,
    /// One was when the albums `assign_records` is about to be given were read (`reading_albums`).
    read_half_way: std::sync::atomic::AtomicBool,
    /// The visuals' signals in their own file beside it (SCENARIOS-AN2 AN2.5), opened when they first ask.
    signals: signals::SignalsStore,
    /// The library its server builds from it (`attach_library`): what the crates' facts take each track's credited artists from
    /// (`crate_facts`), its own and no other server's.
    library: std::sync::OnceLock<std::sync::Weak<crate::serve::library::Library>>,
    /// Search's missing albums of it, kept between searches and made one at a time (0.18.1, the stall of 2026-12-02).
    missing_kept: KeptList,
    /// Its server (`attach_server`): what its facts read beyond its own rows (the build's stamp, the marks, the words, the shared
    /// copies, classical, labels). None attached, or gone: its facts answer `CATALOGUE_UNSERVED`.
    server: std::sync::OnceLock<std::sync::Weak<dyn crate::serve::view::ServeView>>,
    /// Tests: a stand-in server the catalogue holds itself (`hold_server_for_tests`), as no `Serve` lies below the store.
    #[cfg(any(test, feature = "test-utils"))]
    held: std::sync::OnceLock<std::sync::Arc<dyn crate::serve::view::ServeView>>,
}

/// A catalogue's facts asked with no server attached (`Catalogue::attach_server`): facts are one server's, never built without it.
pub const CATALOGUE_UNSERVED: &str = "the catalogue has no server attached: its facts are a server's";

// SE2: the catalogue's clock, its crate's.
use cratarr_catalogue::now;


/// Test helpers, for this module's tests and those moved up to the crates above (SPLIT-PLAN 3.2).
#[cfg(any(test, feature = "test-utils"))]
pub mod testing {
    use super::*;

    pub fn music() -> PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let d = std::env::temp_dir().join(format!("cratarr-cat-{}-{n}", std::process::id()));
        std::fs::create_dir_all(d.join("A - B (2020)")).unwrap();
        std::fs::write(d.join("A - B (2020)/01 One.mp3"), b"not really an mp3").unwrap();
        std::fs::write(d.join("A - B (2020)/02 Two.flac"), b"nor a flac").unwrap();
        d
    }

    /// Pretend the tags of every file waiting were read: a length (the test files are not audio).
    pub fn read_as_audio(cat: &Catalogue) {
        cat.db().execute("UPDATE files SET state = 1, duration_ms = 200000 WHERE state = 0", []).unwrap();
    }

    pub fn retired(cat: &Catalogue, track: i64) -> bool {
        cat.db().query_row("SELECT retired_at FROM tracks WHERE id = ?1", [track], |r| r.get::<_, Option<i64>>(0)).unwrap().is_some()
    }
}

mod parts;
pub use self::parts::analyses::{BeatThisRow, AudioMuseRow, BAND_WAVE_BATCH, band_waves};
pub use self::parts::served::{SHARED_WITH, FREE_OF_ROOM, fact_value, FileNow, AlbumCopy, FileRow, AlbumFact, TrackRow, ServedRow, RowAnalysis, served_rows, served_rows_in, cover_prints, CoverDir, served_fingerprint};
pub use self::parts::identify::{Say, vote_of, Remembered};
pub use self::parts::record_glue::{HOLD_OLD_WHILE_BUILDING, FactsPreparing, OwnWrite, said_stamp};
pub use self::parts::folders::{Missing, ParkedLibrary, MissingTrack, Progress, Problem, ProblemKind, FolderStatus, Status, InUse, RoomRows, RoomCopy, CopiesMoving, link_source, read_tags_paced, run, TRASH_DIR, PASS_EVERY};
#[cfg(any(test, feature = "test-utils"))]
pub use self::parts::served::album_gains;
use self::parts::identify::{REMEMBER, taken_by, taken_for_good};
use self::parts::folders::holds_nothing;
use self::parts::record_glue::{KeptFacts, FactsWrites};
use self::parts::served::rows_in;
#[cfg(test)]
use self::parts::folders::{TAG_BATCH, FILE_TABLES, Held, Roots, problems_anew};
#[cfg(test)]
use self::parts::identify::{GONE_KEEP_SECS, Take};
#[cfg(test)]
use self::parts::analyses::{BAND_WAVE_MARK, KEPT_BAND_WAVE, without_band_wave_sql, BLOCKS_FORMAT, blocks_bytes, blocks_from};
#[cfg(test)]
use self::parts::served::row_line_of;

#[cfg(test)]
mod tests {
    use super::*;
    use super::testing::*;
        use cratarr_domain::{list_values::Encoding, list_values::Rules};

    /// A file of track 7 in catalogue folder 0, read, its tags and analysis kept (C39).
    fn read_file_in(cat: &Catalogue) {
        let db = cat.db();
        db.execute("INSERT INTO files (folder, rel, size, mtime, track, state, format) VALUES (0, 'A/1.flac', 10, 5, 7, ?1, 'FLAC')", [READ]).unwrap();
        db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, 'A/1.flac', 0, 'TITLE', 'title', 'One')", []).unwrap();
        db.execute("INSERT INTO analysis (folder, rel, size, mtime, version, analysed_at) VALUES (0, 'A/1.flac', 10, 5, ?1, 1)", [cratarr_media::analysis::VERSION]).unwrap();
        db.execute("INSERT INTO source_ids (source, track_id, library, folder, rel, seen) VALUES ('jf', 'x1', 'Music', 0, 'A/1.flac', 1)", []).unwrap();
    }

    /// C39: a copy's rows are its original's: on the same track, read, its tags and analysis kept, so no pass reads or analyses it
    /// again; it came now, shares as it was copied, and names no other server's item. A walk's row there first gives way.
    #[test]
    fn a_copy_is_not_analysed_again() {
        let cat = Catalogue::open(None, vec![PathBuf::from("/music"), PathBuf::from("/own")]).unwrap();
        read_file_in(&cat);
        assert!(cat.store_band_wave(cratarr_domain::ids::FolderKey::of_row(0), "A/1.flac", 10, 5, &a_band_wave()).unwrap());
        cat.db().execute("INSERT INTO files (folder, rel, size, mtime, state) VALUES (1, 'A/1.flac', 10, 5, 0)", []).unwrap();
        assert_eq!(cat.copy_rows(&[((0, "A/1.flac".into()), (1, "A/1.flac".into()), true)]).unwrap(), 1);
        let db = cat.db();
        let (track, state, shared, came): (Option<i64>, i64, i64, Option<i64>) =
            db.query_row("SELECT track, state, shared, came FROM files WHERE folder = 1 AND rel = 'A/1.flac'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap();
        assert_eq!((track, state, shared), (Some(7), READ, 1), "the same track, read, shared");
        assert!(came.is_some_and(|c| c > 5), "come now");
        let title: String = db.query_row("SELECT value FROM tags WHERE folder = 1 AND rel = 'A/1.flac' AND name = 'title'", [], |r| r.get(0)).unwrap();
        assert_eq!(title, "One");
        let named: i64 = db.query_row("SELECT count(*) FROM source_ids WHERE folder = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(named, 0, "no other server's item");
        drop(db);
        let waiting = cat.unanalysed(10).unwrap();
        assert!(!waiting.iter().any(|(f, rel, ..)| (*f, rel.as_str()) == (1, "A/1.flac")), "not analysed again: {waiting:?}");
        assert_eq!(cat.without_band_wave(10).unwrap(), Vec::new(), "nor its waveform in three bands worked out again");
    }

    /// OQ1: a record waiting whose names another record in a main library has is another edition there, by its names alone; one
    /// only elsewhere, itself, or another name is none.
    #[test]
    fn another_edition_is_found_by_its_names_in_the_main_libraries() {
        let cat = Catalogue::open(None, vec![PathBuf::from("/music"), PathBuf::from("/incoming")]).unwrap();
        let kept = cat.record_for_tests("Night Ferry", 10);
        let waiting = cat.record_for_tests("Night Ferry", 12);
        let other = cat.record_for_tests("Day Ferry", 10);
        cat.copy_for_tests(kept, cratarr_domain::ids::FolderKey::of_row(0));
        cat.copy_for_tests(other, cratarr_domain::ids::FolderKey::of_row(0));
        cat.copy_for_tests(waiting, cratarr_domain::ids::FolderKey::of_row(1));
        assert_eq!(cat.other_edition_in(waiting, &[cratarr_domain::ids::FolderKey::of_row(0)]).unwrap(), Some(0), "Music has another edition");
        assert_eq!(cat.other_edition_in(waiting, &[cratarr_domain::ids::FolderKey::of_row(1)]).unwrap(), None, "only itself there");
        assert_eq!(cat.other_edition_in(other, &[cratarr_domain::ids::FolderKey::of_row(0)]).unwrap(), None, "another name");
        assert_eq!(cat.other_edition_in(waiting, &[]).unwrap(), None);
    }

    /// T2.4: one rule says whether the backup's list covers a copy: it asks the original's size and time (`same_bytes!`, the one
    /// test of the same bytes, which room's rule of its own reads too), and the backup's list reads it. T2b: the original is one
    /// (not a copy), present, outside any trash, in a kept library.
    #[test]
    fn the_shared_rule_is_one() {
        assert!(SHARED_WITH.contains("o.size = f.size") && SHARED_WITH.contains("o.mtime = f.mtime"), "{SHARED_WITH}");
        assert!(SHARED_WITH.contains("o.shared = 0") && SHARED_WITH.contains("o.trashed IS NULL") && SHARED_WITH.contains("json_each(:kept)"), "{SHARED_WITH}");
        let source = cratarr_test_utils::code::file(concat!(env!("CARGO_MANIFEST_DIR"), "/src/catalogue/mod.rs")).unwrap() + &cratarr_test_utils::code::module(concat!(env!("CARGO_MANIFEST_DIR"), "/src/catalogue/parts/mod.rs")).unwrap();
        let at = source.find("pub fn shared_copies").unwrap();
        let body = &source[at..at + source[at..].find("\n    }\n").unwrap()];
        assert!(body.contains("{SHARED_WITH}") && !body.contains("f.shared ="), "shared_copies reads the backup's one rule: {body}");
    }

    /// RF5: a copy is its album's only copy of its bytes once no original in a kept library holds them: Music's original holds
    /// them, and so does one moved into someone's own music; one moved into Incoming (not kept), rewritten, or in a trash does not,
    /// nor does another copy sharing their blocks (two copies never hold each other, as T2b). A file on no track (a cover) is never
    /// one.
    #[test]
    fn a_copys_bytes_are_held_while_an_original_in_a_kept_library_has_them() {
        let cat = Catalogue::open(None, vec![PathBuf::from("/music"), PathBuf::from("/incoming"), PathBuf::from("/own/ann"), PathBuf::from("/own/bob")]).unwrap();
        let record = cat.record_for_tests("Tide Tables", 2);
        cat.copy_for_tests(record, cratarr_domain::ids::FolderKey::of_row(0));
        let original = |n: i64| format!("copy-{record}/{n}.flac");
        cat.copy_rows(&[1, 2].map(|n| ((0, original(n)), (2, format!("Own/{n}.flac")), true))).unwrap();
        let copies = ["Own/1.flac", "Own/2.flac", "Own/cover.jpg"].map(String::from);
        let only = || cat.only_copies(cratarr_domain::ids::FolderKey::of_row(2), &copies, &[0, 2, 3]).unwrap();
        assert!(only().is_empty(), "Music's originals hold them");
        cat.move_files(0, &format!("copy-{record}"), 3, "Moved").unwrap();
        assert!(only().is_empty(), "moved into Bob's own music: kept, and holding them still");
        cat.move_files(3, "Moved", 1, "Moved").unwrap();
        assert_eq!(only(), ["Own/1.flac", "Own/2.flac"], "moved into Incoming: no kept library holds them");
        cat.move_files(1, "Moved", 0, &format!("copy-{record}")).unwrap();
        assert!(only().is_empty(), "back in Music");
        cat.rewrite_for_tests(cratarr_domain::ids::FolderKey::of_row(0), &original(2), 2, 2);
        assert_eq!(only(), ["Own/2.flac"], "its original rewritten: other bytes");
        cat.copy_rows(&[((0, original(1)), (3, "Bob/1.flac".to_string()), true)]).unwrap();
        cat.mark_trashed(cratarr_domain::ids::FolderKey::of_row(0), &original(1), &format!("100/{}", original(1))).unwrap();
        assert_eq!(only(), ["Own/1.flac", "Own/2.flac"], "its original in the trash; Bob's copy sharing its blocks holds nothing");
    }

    /// M1: the pass's question of which files have no waveform in three bands reads `analysis_band_wave`'s index of forms
    /// alone: no wave, and nothing of `analysis_shape`, whose rows hold the visuals' signals (250 KB each: 0.16.2's question read
    /// 1.3 GB behind them every ten minutes). With the shape's table away, it answers as before.
    #[test]
    fn the_band_wave_question_reads_the_index_alone() {
        use cratarr_media::{analysis::band_wave::FAILED, analysis::band_wave::FORMAT};
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        let todo = cat.unanalysed(10).unwrap();
        for (folder, rel, _, size, mtime) in &todo {
            cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(*folder), rel, *size, *mtime, &an_analysis(-3.0, 500)).unwrap();
        }
        let (folder, one, _, size, mtime) = todo.iter().find(|t| t.1.ends_with("One.mp3")).unwrap().clone();
        assert!(cat.store_band_wave(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &a_band_wave()).unwrap());
        let plan: Vec<String> = {
            let db = cat.db();
            let mut st = db.prepare(&format!("EXPLAIN QUERY PLAN {}", without_band_wave_sql())).unwrap();
            st.query_map(params![READ, FORMAT, FAILED, 10], |r| r.get::<_, String>(3)).unwrap().map(Result::unwrap).collect()
        };
        assert!(plan.iter().any(|p| p.contains("USING COVERING INDEX analysis_band_wave_form")), "{plan:?}");
        assert!(!plan.iter().any(|p| p.contains("analysis_shape")), "{plan:?}");
        let wanted = |cat: &Catalogue| cat.without_band_wave(10).unwrap().into_iter().map(|t| t.1).collect::<Vec<_>>();
        let before = wanted(&cat);
        assert_eq!(before.len(), 1, "{before:?}");
        assert!(!before.contains(&one));
        cat.db().execute_batch("ALTER TABLE analysis_shape RENAME TO analysis_shape_away").unwrap();
        assert_eq!(wanted(&cat), before, "the shape's table away, the same answer");
        std::fs::remove_dir_all(&d).ok();
    }

    /// P6.3 (W6): with the part `band_wave` marked by hand, the pass's question still reads no shape (K3: run with the shape
    /// fenced off), and the copy of a file's kept wave reads one shape row by its key (folder, rel), the file being worked on alone,
    /// and nothing else of the shape: its one question of the shape searches by the key (its plan), and the copy, fenced, reads
    /// the shape by its key's columns and writes the wave alone.
    #[test]
    fn the_wave_copy_reads_one_row_by_its_key() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let fence = cat.fence_for_tests(cratarr_core::db::fence::Fence { read_not: &["analysis_shape"], write_only: Some(&[]) });
        cat.without_band_wave(10).expect("the pass's question reads no shape");
        let seen = fence.seen();
        drop(fence);
        assert!(seen.refused.is_empty() && !seen.read.contains("analysis_shape") && seen.read.contains("analysis_band_wave"), "{seen:?}");
        let plan: Vec<String> = {
            let db = cat.db();
            let mut st = db.prepare(&format!("EXPLAIN QUERY PLAN {KEPT_BAND_WAVE}")).unwrap();
            st.query_map(params![0, "A/1.flac"], |r| r.get::<_, String>(3)).unwrap().map(Result::unwrap).collect()
        };
        assert!(!plan.is_empty() && plan.iter().all(|p| p.starts_with("SEARCH analysis_shape USING") && p.ends_with("(folder=? AND rel=?)")), "{plan:?}");
        let cat = Catalogue::open(None, vec![PathBuf::from("/music")]).unwrap();
        read_file_in(&cat);
        cat.db().execute("INSERT INTO analysis_shape (folder, rel, bands, band_wave, spectrum) VALUES (0, 'A/1.flac', x'00', ?1, x'00')", [a_band_wave().0]).unwrap();
        let fence = cat.fence_for_tests(cratarr_core::db::fence::Fence::default());
        assert!(cat.copy_kept_band_wave(cratarr_domain::ids::FolderKey::of_row(0), "A/1.flac", 10, 5).unwrap(), "copied");
        let seen = fence.seen();
        drop(fence);
        assert!(seen.read.contains("analysis_shape"), "{seen:?}");
        let shape: Vec<&String> = seen.columns.iter().filter(|c| c.starts_with("analysis_shape.")).collect();
        assert_eq!(shape, ["analysis_shape.band_wave", "analysis_shape.folder", "analysis_shape.rel"], "the wave by its key alone: {seen:?}");
        assert_eq!(seen.written, std::collections::BTreeSet::from(["analysis_band_wave".to_string()]), "the wave written alone");
    }

    /// M1, 0.17's step's part `band_wave`: the waves 0.16 kept in `analysis_shape` copied apart once, a batch at a time, each
    /// with its form (current, the mark of a failure, an older form); a start cut off after a batch goes on at the next and
    /// copies each once; the shape's rows, signals and all, are read and never written; done, the part does not run again.
    #[test]
    fn the_band_waves_move_apart_once_a_batch_at_a_time() {
        use cratarr_media::{analysis::band_wave::FAILED, analysis::band_wave::FORMAT};
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let current = a_band_wave().0;
        {
            let db = cat.db();
            let mut put = db.prepare("INSERT INTO analysis_shape (folder, rel, bands, band_wave, spectrum) VALUES (?1, ?2, zeroblob(300000), ?3, x'0102')").unwrap();
            let waves = [Some(current.clone()), Some(vec![FAILED]), None, Some(vec![FORMAT, 1, 2]), Some(current.clone()), Some(current.clone()), Some(current.clone())];
            for (n, wave) in waves.into_iter().enumerate() {
                put.execute(params![if n == 6 { -2 } else { 0 }, format!("A/{n}.flac"), wave]).unwrap();
            }
        }
        let shapes = |cat: &Catalogue| -> Vec<(i64, i64, String, i64, Option<Vec<u8>>, Option<Vec<u8>>)> {
            let db = cat.db();
            let mut st = db.prepare("SELECT rowid, folder, rel, length(bands), band_wave, spectrum FROM analysis_shape ORDER BY rowid").unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).unwrap().map(Result::unwrap).collect()
        };
        let apart = |cat: &Catalogue| -> Vec<(i64, String, u8)> {
            let db = cat.db();
            let mut st = db.prepare("SELECT folder, rel, form FROM analysis_band_wave ORDER BY folder, rel").unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
        };
        let marked = |cat: &Catalogue| cat.meta(BAND_WAVE_MARK);
        let before = shapes(&cat);
        let cut = cat.band_waves_apart(2, &|| anyhow::bail!("stopped")).unwrap_err();
        assert_eq!(cut.to_string(), "stopped");
        assert_eq!(apart(&cat), [(-2, "A/6.flac".to_string(), FORMAT), (0, "A/0.flac".to_string(), FORMAT)], "the first batch, kept");
        assert_eq!(marked(&cat), None, "not done");
        assert_eq!(cat.band_waves_apart(2, &|| Ok(())).unwrap(), Some(6));
        let each = |rel: &str, form: u8| (0, rel.to_string(), form);
        assert_eq!(
            apart(&cat),
            [(-2, "A/6.flac".to_string(), FORMAT), each("A/0.flac", FORMAT), each("A/1.flac", FAILED), each("A/3.flac", 0), each("A/4.flac", FORMAT), each("A/5.flac", FORMAT)],
            "each once, by its form; none where there was none"
        );
        let same: i64 = cat.db().query_row("SELECT count(*) FROM analysis_band_wave w JOIN analysis_shape s USING (folder, rel) WHERE w.band_wave = s.band_wave", [], |r| r.get(0)).unwrap();
        assert_eq!(same, 6, "the waves as they were");
        assert_eq!(shapes(&cat), before, "the shape's rows read, never written");
        assert_eq!(marked(&cat).as_deref(), Some(r#"{"band_waves":6}"#));
        cat.db().execute("DELETE FROM analysis_band_wave WHERE rel = 'A/4.flac'", []).unwrap();
        assert_eq!(cat.band_waves_apart(2, &|| Ok(())).unwrap(), None, "done: not again");
        assert_eq!(apart(&cat).len(), 5);
    }

    /// P1.3 (W1): the part `band_wave` says how far it is at the first batch past every 5,000 waves, never more often and never
    /// once its mark is set, then its closing line; cut off at 6,000, the next start counts the waves already apart and says
    /// no count again.
    #[test]
    fn band_wave_says_how_far_it_is_every_five_thousand() {
        const ROWS: u64 = 12_001;
        let made = || {
            let cat = Catalogue::open(None, Vec::new()).unwrap();
            let wave = a_band_wave().0;
            let mut db = cat.db();
            let tx = db.transaction().unwrap();
            {
                let mut put = tx.prepare("INSERT INTO analysis_shape (folder, rel, band_wave) VALUES (0, ?1, ?2)").unwrap();
                for n in 0..ROWS {
                    put.execute(params![format!("A/{n:05}.flac"), wave]).unwrap();
                }
            }
            tx.commit().unwrap();
            drop(db);
            cat
        };
        let so_far = |lines: &[String]| -> Vec<u64> {
            lines.iter().filter_map(|l| l.strip_prefix("library: 0.17's step: waveforms in three bands apart so far band_waves=")?.parse().ok()).collect()
        };
        let cat = made();
        let lines = cratarr_core::diagnostics::logged_lines(|| crate::catalogue::band_waves(&cat).unwrap());
        assert_eq!(so_far(&lines), [5_000, 10_000], "at the first batch past 5,000 and 10,000: {lines:#?}");
        assert!(so_far(&lines).iter().all(|n| *n < ROWS), "none once the mark is set");
        assert_eq!(lines.first().map(String::as_str), Some("library: 0.17's step, part band_wave"), "{lines:#?}");
        assert!(lines.last().is_some_and(|l| l.starts_with("library: 0.17's step: the waveforms in three bands apart from the visuals' signals band_waves=12001")), "{lines:#?}");
        assert_eq!(cat.meta(BAND_WAVE_MARK).as_deref(), Some(r#"{"band_waves":12001}"#));

        let cut = made();
        let batches = std::cell::Cell::new(0);
        let first = cratarr_core::diagnostics::logged_lines(|| {
            cut.band_waves_apart(500, &|| {
                batches.set(batches.get() + 1);
                if batches.get() == 12 { anyhow::bail!("stopped") } else { Ok(()) }
            })
            .unwrap_err();
        });
        let copied: i64 = cut.db().query_row("SELECT count(*) FROM analysis_band_wave", [], |r| r.get(0)).unwrap();
        assert_eq!(copied, 6_000, "cut off inside the part");
        let again = cratarr_core::diagnostics::logged_lines(|| crate::catalogue::band_waves(&cut).unwrap());
        let said = so_far(&again);
        assert!(said.first().is_some_and(|n| *n >= 6_000), "the waves apart before counted: {again:#?}");
        assert!(said.len() <= 3, "{again:#?}");
        let all: Vec<u64> = so_far(&first).into_iter().chain(said).collect();
        assert!(all.windows(2).all(|w| w[0] / 5_000 < w[1] / 5_000), "one line per 5,000, no count again: {all:?}");
        assert!(all.iter().all(|n| *n < ROWS), "none once the mark is set: {all:?}");
    }

    /// C39: a copy shares no more once its file is written (a tag write: a new size or time, read again or walked); it keeps its
    /// mark as it moves.
    #[test]
    fn a_written_file_stops_being_shared() {
        let cat = Catalogue::open(None, vec![PathBuf::from("/music"), PathBuf::from("/own")]).unwrap();
        read_file_in(&cat);
        cat.copy_rows(&[((0, "A/1.flac".into()), (1, "A/1.flac".into()), true)]).unwrap();
        let shared = |rel: &str| cat.db().query_row("SELECT shared FROM files WHERE folder = 1 AND rel = ?1", [rel], |r| r.get::<_, i64>(0)).unwrap();
        cat.move_files(1, "A", 1, "B").unwrap();
        assert_eq!(shared("B/1.flac"), 1, "kept as it moves");
        cat.carry_over(cratarr_domain::ids::FolderKey::of_row(1), "B/1.flac", (10, 5), (12, 9)).unwrap();
        assert_eq!(shared("B/1.flac"), 0, "written: its own file");
        cat.copy_rows(&[((0, "A/1.flac".into()), (1, "C/1.flac".into()), true)]).unwrap();
        cat.record_walk(cratarr_domain::ids::FolderKey::of_row(1), &[cratarr_catalogue::walk::Found { rel: "C/1.flac".into(), size: 11, mtime: 6 }], &[]).unwrap();
        assert_eq!(shared("C/1.flac"), 0, "walked with another size: its own file");
    }

    #[test]
    fn the_write_ahead_log_is_cut_back_after_a_burst() {
        let d = music();
        let file = d.join("catalogue.sqlite");
        let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
        let wal = || std::fs::metadata(d.join("catalogue.sqlite-wal")).map(|m| m.len()).unwrap_or(0);
        // About 26 MB in one transaction, far over the limit.
        cat.db()
            .execute_batch(
                "CREATE TABLE burst (b BLOB);
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 400)
                 INSERT INTO burst SELECT randomblob(65536) FROM n;",
            )
            .unwrap();
        assert!(wal() > 20 << 20, "the burst went through the log: {} bytes", wal());
        cat.db().execute_batch("PRAGMA wal_checkpoint(PASSIVE); DELETE FROM burst; INSERT INTO meta (key, value) VALUES ('x', '1');").unwrap();
        cat.db().execute_batch("PRAGMA wal_checkpoint(PASSIVE); INSERT OR REPLACE INTO meta (key, value) VALUES ('x', '2');").unwrap();
        assert!(wal() <= 8 << 20, "cut back to the limit: {} bytes", wal());
        drop(cat);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn an_albums_length_is_its_files_summed_and_unknown_when_one_is() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        cat.pretend_read_for_tests();
        let facts = cat.album_facts(cratarr_domain::ids::FolderKey::of_row(0)).unwrap();
        let f = facts.iter().find(|f| f.dir == "A - B (2020)").unwrap();
        assert_eq!((f.tracks, f.duration_ms), (2, Some(400_000)));
        cat.db().execute("UPDATE files SET duration_ms = NULL WHERE rel = 'A - B (2020)/02 Two.flac'", []).unwrap();
        let facts = cat.album_facts(cratarr_domain::ids::FolderKey::of_row(0)).unwrap();
        let f = facts.iter().find(|f| f.dir == "A - B (2020)").unwrap();
        assert_eq!((f.tracks, f.duration_ms), (2, None), "one file's length unknown: the album's is");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_walk_records_new_changed_and_gone_files() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        assert!(cat.walk_all().is_empty());
        let s = cat.status().unwrap();
        assert_eq!((s.files, s.tags_pending), (2, 2));
        // Unreadable files are recorded as failed, not retried forever.
        assert_eq!(cat.read_tags_batch(10).unwrap(), 2);
        assert_eq!(cat.read_tags_batch(10).unwrap(), 0);
        let s = cat.status().unwrap();
        assert_eq!(s.tags_failed, 2);
        assert_eq!(s.issues.get("broken"), Some(&2), "unreadable files are classified as broken");
        assert_eq!(cat.problems(10).unwrap().len(), 2);
        // Capped by kind: one of each, whatever the first kind holds.
        cat.db().execute("UPDATE files SET issue = 'no_length' WHERE rel = 'A - B (2020)/02 Two.flac'", []).unwrap();
        let kinds: Vec<&str> = cat.problems(1).unwrap().into_iter().map(|p| p.kind.as_str()).collect();
        assert_eq!(kinds, ["broken", "no_length"]);
        cat.db().execute("UPDATE files SET issue = 'broken' WHERE rel = 'A - B (2020)/02 Two.flac'", []).unwrap();
        // A changed file is read again; a removed one is forgotten.
        std::fs::write(d.join("A - B (2020)/01 One.mp3"), b"changed and longer than before").unwrap();
        std::fs::remove_file(d.join("A - B (2020)/02 Two.flac")).unwrap();
        cat.walk_all();
        let s = cat.status().unwrap();
        assert_eq!((s.files, s.tags_pending), (1, 1));
        std::fs::remove_dir_all(&d).ok();
    }

    fn an_analysis(gain: f32, bin: u16) -> cratarr_media::analysis::Analysis {
        cratarr_media::analysis::Analysis {
            version: cratarr_media::analysis::VERSION,
            duration_secs: 200.0,
            loudness_lufs: -18.0 - gain,
            track_gain_db: gain,
            track_peak: 0.9,
            blocks: cratarr_media::analysis::Loudness(vec![(bin, 40)]),
            bpm: Some(120.0),
            bpm_confidence: 0.9,
            waveform: vec![7; cratarr_media::analysis::WAVEFORM_BINS],
            complete: Some(true),
            beats: None,
            rhythm: None,
        }
    }

    #[test]
    fn beats_are_kept_beside_their_analysis_and_only_for_the_file_as_it_was() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        let todo = cat.unanalysed(10).unwrap();
        let (folder, one, path, size, mtime) = todo.iter().find(|t| t.1.ends_with("One.mp3")).unwrap().clone();
        let two = todo.iter().find(|t| t.1.ends_with("Two.flac")).unwrap().clone();
        assert_eq!(cat.file_to_analyse(cratarr_domain::ids::FolderKey::of_row(folder), &one), Some((path, size, mtime)));
        assert_eq!(cat.beats_of(cratarr_domain::ids::FolderKey::of_row(folder), &one), None, "no analysis");
        // An analysis from before beats were kept: none worked out.
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &an_analysis(-3.0, 500)).unwrap();
        assert_eq!(cat.beats_of(cratarr_domain::ids::FolderKey::of_row(folder), &one), Some(None));
        // Not for the file as it was before: nothing kept.
        let b = cratarr_media::analysis::Beats(vec![244, 1, 0, 0, 255, 232, 3, 0, 0, 128]);
        assert!(!cat.store_beats(cratarr_domain::ids::FolderKey::of_row(folder), &one, size + 1, mtime, &b, false).unwrap());
        assert_eq!(cat.beats_of(cratarr_domain::ids::FolderKey::of_row(folder), &one), Some(None));
        assert!(cat.store_beats(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &b, false).unwrap());
        assert_eq!(cat.beats_of(cratarr_domain::ids::FolderKey::of_row(folder), &one), Some(Some(b.clone())));
        assert_eq!(b.each().collect::<Vec<_>>(), vec![(0.5, 255), (1.0, 128)]);
        // The rest of the analysis is as it was; its reads leave the beats out.
        let back = cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(folder), &one).unwrap();
        assert_eq!((back.track_gain_db, back.waveform.len(), back.beats), (-3.0, 512, None));
        // None (no tempo) is an answer, not "not worked out"; and a whole analysis keeps its beats too.
        let none = cratarr_media::analysis::Analysis { beats: Some(cratarr_media::analysis::Beats::default()), ..an_analysis(-5.0, 480) };
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(two.0), &two.1, two.3, two.4, &none).unwrap();
        assert_eq!(cat.beats_of(cratarr_domain::ids::FolderKey::of_row(two.0), &two.1), Some(Some(cratarr_media::analysis::Beats::default())));
        // An analysis without a shape row (none is written so; an older build's might be) gets one for its beats.
        cat.db().execute("DELETE FROM analysis_shape WHERE folder = ?1 AND rel = ?2", params![folder, one]).unwrap();
        assert_eq!(cat.beats_of(cratarr_domain::ids::FolderKey::of_row(folder), &one), Some(None));
        assert!(!cat.store_beats(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime + 1, &b, false).unwrap(), "still only for the file as analysed");
        assert!(cat.store_beats(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &b, true).unwrap());
        assert!(cat.beats_are_beat_this(cratarr_domain::ids::FolderKey::of_row(folder), &one));
        assert!(cat.store_beats(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &b, false).unwrap());
        assert!(!cat.beats_are_beat_this(cratarr_domain::ids::FolderKey::of_row(folder), &one), "the analysis' own again");
        assert_eq!(cat.beats_of(cratarr_domain::ids::FolderKey::of_row(folder), &one), Some(Some(b.clone())));
        // A file changed since has none.
        std::fs::write(d.join(&one), b"changed").unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        assert_eq!(cat.beats_of(cratarr_domain::ids::FolderKey::of_row(folder), &one), None);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_file_whose_bands_fail_is_marked_and_not_tried_again_until_it_changes() {
        use cratarr_media::{
            analysis::band_wave::BandWave, analysis::band_wave::FAILED, analysis::band_wave::FORMAT, analysis::band_wave::LEN,
        };
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        let todo = cat.unanalysed(10).unwrap();
        let (folder, one, _, size, mtime) = todo.iter().find(|t| t.1.ends_with("One.mp3")).unwrap().clone();
        let two = todo.iter().find(|t| t.1.ends_with("Two.flac")).unwrap().clone();
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &an_analysis(-3.0, 500)).unwrap();
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(two.0), &two.1, two.3, two.4, &an_analysis(-5.0, 480)).unwrap();
        let wanted = |cat: &Catalogue| cat.without_band_wave(10).unwrap().into_iter().map(|t| t.1).collect::<Vec<_>>();
        assert_eq!(wanted(&cat).len(), 2);
        // One fails: marked, and the pass no longer asks for it; the other, worked out, neither.
        assert!(cat.store_band_wave_failed(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime).unwrap());
        assert!(cat.band_wave_of(cratarr_domain::ids::FolderKey::of_row(folder), &one).unwrap().unwrap().failed());
        let mut w = vec![FORMAT];
        w.resize(LEN, 9);
        assert!(cat.store_band_wave(cratarr_domain::ids::FolderKey::of_row(two.0), &two.1, two.3, two.4, &BandWave(w)).unwrap());
        assert!(wanted(&cat).is_empty());
        // An older form's mark is not this one's: asked for again.
        assert!(cat.store_band_wave(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &BandWave(vec![FAILED - 1])).unwrap());
        assert_eq!(wanted(&cat), vec![one.clone()]);
        // A new analysis of a file lets go of the waveform worked out of it before (M1, as the shape's row did): asked for again.
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(two.0), &two.1, two.3, two.4, &an_analysis(-5.0, 480)).unwrap();
        assert_eq!(cat.band_wave_of(cratarr_domain::ids::FolderKey::of_row(two.0), &two.1), Some(None));
        assert_eq!(wanted(&cat).len(), 2);
        std::fs::remove_dir_all(&d).ok();
    }

    /// The 0.19 foundation's "analyse again" (the owner 2026-12-02: production's 72 files whose slow genre sat inside a joined value):
    /// an analysed file whose genres, split by its library's encoding, take another tempo rule than as written is the job's; one
    /// whose split leaves the rule is not. Marked, it is the pass's again while what it shows stays; worked out, it is done; a file
    /// with no analysis is not marked (the pass's already).
    #[test]
    fn a_file_whose_split_genres_change_its_tempo_rule_is_analysed_again() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        let todo = cat.unanalysed(10).unwrap();
        assert!(todo.len() >= 2, "{todo:?}");
        for (folder, rel, _, size, mtime) in &todo {
            cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(*folder), rel, *size, *mtime, &an_analysis(-3.0, 500)).unwrap();
        }
        assert!(cat.unanalysed(10).unwrap().is_empty());
        let (folder, one) = (todo[0].0, todo[0].1.clone());
        let (other_folder, other) = (todo[1].0, todo[1].1.clone());
        {
            let db = cat.db();
            db.execute("DELETE FROM tags WHERE name = 'genre'", []).unwrap();
            let genre = |folder: i64, rel: &str, value: &str| {
                db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (?1, ?2, 900, 'GENRE', 'genre', ?3)", params![folder, rel, value]).unwrap();
            };
            genre(folder, &one, "Ambient; Dub");
            genre(other_folder, &other, "Techno; Ambient");
        }
        assert_eq!(cat.tempo_changed_by_split().unwrap(), [(folder, one.clone())], "Plain as written, Slow split; Dance either way");

        assert_eq!(cat.analyse_again(&[(folder, one.clone()), (folder, "Nowhere/01.flac".into())]).unwrap(), 1, "an analysed file only");
        let again = cat.unanalysed(10).unwrap();
        assert_eq!(again.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), [one.as_str()], "the pass's again");
        assert!(cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(folder), &one).is_some(), "what it shows stays until the pass works it out");
        assert_eq!(cat.analysis_counts().unwrap().0, todo.len() as u64 - 1, "counted as to do");
        let (f, r, _, size, mtime) = &again[0];
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(*f), r, *size, *mtime, &an_analysis(-3.0, 500)).unwrap();
        assert!(cat.unanalysed(10).unwrap().is_empty(), "worked out: done");
        assert_eq!(cat.analyse_again(&[(folder, one)]).unwrap(), 1, "asked again: marked again");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn an_analysis_serves_while_its_file_is_as_it_was_and_follows_a_move() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        read_as_audio(&cat);
        let todo = cat.unanalysed(10).unwrap();
        assert_eq!(todo.len(), 2);
        let (folder, one, path, size, mtime) = todo.iter().find(|t| t.1.ends_with("One.mp3")).unwrap().clone();
        assert_eq!(path, d.join(&one));
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &an_analysis(-3.0, 500)).unwrap();
        let back = cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(folder), &one).unwrap();
        assert_eq!((back.track_gain_db, back.bpm, back.waveform.len(), back.blocks.0.clone()), (-3.0, Some(120.0), 512, vec![(500, 40)]));
        assert_eq!(back.complete, Some(true));
        // Not known, as for an analysis from before it was recorded, stays not known.
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &cratarr_media::analysis::Analysis { complete: None, ..an_analysis(-3.0, 500) }).unwrap();
        assert_eq!(cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(folder), &one).unwrap().complete, None);
        assert_eq!(cat.analysis_counts().unwrap(), (1, 2));
        // The crates' BPM range finds it by its analysis (the file has no BPM tag).
        assert_eq!(cat.crate_facts_for_request().unwrap().iter().find(|f| f.rel == one).unwrap().bpm, Some(120.0));
        assert!(cat.album_gains(cratarr_domain::ids::FolderKey::of_row(folder)).unwrap().is_empty(), "the album waits for its last track");
        let two = cat.unanalysed(10).unwrap().remove(0);
        assert!(two.1.ends_with("Two.flac"));
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(two.0), &two.1, two.3, two.4, &an_analysis(-5.0, 480)).unwrap();
        assert!(cat.unanalysed(10).unwrap().is_empty());
        assert!(cat.album_gains(cratarr_domain::ids::FolderKey::of_row(folder)).unwrap().contains_key("A - B (2020)"));
        // An analysis of only part of its track: no BPM from it, and its album waits as for a track without one.
        let partial = cratarr_media::analysis::Analysis { complete: Some(false), ..an_analysis(-5.0, 480) };
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(two.0), &two.1, two.3, two.4, &partial).unwrap();
        assert_eq!(cat.crate_facts_for_request().unwrap().iter().find(|f| f.rel == two.1).unwrap().bpm, None);
        assert!(cat.album_gains(cratarr_domain::ids::FolderKey::of_row(folder)).unwrap().is_empty(), "a partial track holds its album back");
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(two.0), &two.1, two.3, two.4, &an_analysis(-5.0, 480)).unwrap();
        assert!(cat.album_gains(cratarr_domain::ids::FolderKey::of_row(folder)).unwrap().contains_key("A - B (2020)"));
        // A file changed since is analysed again, and its old analysis no longer serves.
        std::fs::write(d.join(&one), b"changed, so analysed again").unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        assert!(cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(folder), &one).is_none());
        assert_eq!(cat.unanalysed(10).unwrap().len(), 1);
        // It follows its file.
        cat.move_files(folder, "A - B (2020)", folder, "A - B (2020) moved").unwrap();
        assert!(cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(folder), &two.1.replace("A - B (2020)", "A - B (2020) moved")).is_some());
        std::fs::remove_dir_all(&d).ok();
    }

    /// A folder's first file given an analysis, with its shape, and Beat this!'s beats.
    fn heard(cat: &Catalogue, folder: i64) -> (String, BeatThisRow) {
        let (_, one, _, size, mtime) = cat.unanalysed(10).unwrap().into_iter().find(|t| t.0 == folder && t.1.ends_with("One.mp3")).unwrap();
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &an_analysis(-3.0, 500)).unwrap();
        let row = BeatThisRow { folder: cratarr_domain::ids::FolderKey::of_row(folder), rel: one.clone(), size, mtime, beats: vec![500, 1_000], downbeats: vec![500] };
        cat.store_beat_this(std::slice::from_ref(&row)).unwrap();
        assert!(cat.store_band_wave(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &a_band_wave()).unwrap());
        (one, row)
    }

    /// A waveform in three bands of the form this Cratarr makes.
    fn a_band_wave() -> cratarr_media::analysis::band_wave::BandWave {
        let mut w = vec![cratarr_media::analysis::band_wave::FORMAT];
        w.resize(cratarr_media::analysis::band_wave::LEN, 9);
        cratarr_media::analysis::band_wave::BandWave(w)
    }

    /// How many rows of a file's shape, beats and waveform in three bands are kept at a place.
    fn parts_at(cat: &Catalogue, folder: i64, rel: &str) -> (i64, i64, i64) {
        let count = |table: &str| cat.db().query_row(&format!("SELECT COUNT(*) FROM {table} WHERE folder = ?1 AND rel = ?2"), params![folder, rel], |r| r.get(0)).unwrap();
        (count("analysis_shape"), count("beat_this"), count("analysis_band_wave"))
    }

    /// Beats left behind would list the file for hearing again, and a row a walk left in the way would break the shape's key.
    #[test]
    fn a_moved_file_keeps_its_beats_and_shape() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        let (one, row) = heard(&cat, 0);
        let moved = one.replace("A - B (2020)", "A - B (2020) moved");
        cat.store_beat_this(&[BeatThisRow { rel: moved.clone(), beats: vec![9], ..row }]).unwrap();
        cat.db().execute("INSERT INTO analysis_shape (folder, rel) VALUES (0, ?1)", [&moved]).unwrap();
        cat.move_files(0, "A - B (2020)", 0, "A - B (2020) moved").unwrap();
        assert_eq!(cat.beat_this_of(cratarr_domain::ids::FolderKey::of_row(0), &moved).map(|(beats, _)| beats), Some(vec![0.5, 1.0]), "its own beats, not what stood there");
        assert_eq!(cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(0), &moved).unwrap().waveform.len(), 512, "its shape came along");
        assert_eq!(cat.band_wave_of(cratarr_domain::ids::FolderKey::of_row(0), &moved), Some(Some(a_band_wave())), "its waveform in three bands too");
        assert_eq!(parts_at(&cat, 0, &one), (0, 0, 0), "nothing left behind");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_parked_folder_keeps_its_beats_and_shape_and_a_forgotten_one_leaves_none() {
        let (a, b) = (music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        let (one, _) = heard(&cat, 0);
        cat.set_folders(vec![b.clone()]).unwrap();
        assert_eq!(parts_at(&cat, 0, &one), (0, 0, 0), "parked, with its files");
        cat.set_folders(vec![a.clone(), b.clone()]).unwrap();
        assert_eq!(parts_at(&cat, 0, &one), (1, 1, 1), "back, with them");
        assert!(cat.beat_this_of(cratarr_domain::ids::FolderKey::of_row(0), &one).is_some());
        cat.set_folders(vec![b.clone()]).unwrap();
        std::fs::remove_dir_all(a.join("A - B (2020)")).unwrap();
        std::fs::write(a.join("other.mp3"), "x").unwrap();
        cat.set_folders(vec![a.clone(), b.clone()]).unwrap();
        let left: i64 = cat
            .db()
            .query_row("SELECT (SELECT COUNT(*) FROM analysis_shape) + (SELECT COUNT(*) FROM beat_this) + (SELECT COUNT(*) FROM analysis_band_wave)", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0, "its files gone from its path: forgotten, and all of theirs with them");
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }

    #[test]
    fn a_changed_file_is_served_as_it_was_read_until_it_is_read_again() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        let folder = cat.unanalysed(10).unwrap()[0].0;
        let before = cat.served_fingerprint().unwrap();
        let rows = cat.served_rows(cratarr_domain::ids::FolderKey::of_row(folder)).unwrap();
        let one = rows.iter().find(|r| r.rel.ends_with("One.mp3")).unwrap().rel.clone();
        cat.db().execute("UPDATE files SET format = 'mp3' WHERE format IS NULL", []).unwrap();
        // Changed on disk (Cratarr's own write, or another's): waiting to be read, served as it was.
        std::fs::write(d.join(&one), b"its tags written again").unwrap();
        cat.walk_all();
        let state: i64 = cat.db().query_row("SELECT state FROM files WHERE rel = ?1", [&one], |r| r.get(0)).unwrap();
        assert_eq!(state, PENDING);
        assert!(cat.served_rows(cratarr_domain::ids::FolderKey::of_row(folder)).unwrap().iter().any(|r| r.rel == one), "still served");
        let pending = cat.served_fingerprint().unwrap();
        assert_ne!(pending, before, "its new size is the library's to build");
        // Read again as it is now: the same size and time, but read, so built again with its new tags.
        cat.db().execute("UPDATE files SET state = ?1 WHERE rel = ?2", params![READ, one]).unwrap();
        assert_ne!(cat.served_fingerprint().unwrap(), pending, "its new tags are the library's to build");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_cover_file_changed_on_disk_builds_once_and_an_embedded_cover_adds_nothing() {
        let d = music();
        // The other album's cover is inside its files only: no file beside them.
        std::fs::create_dir_all(d.join("C - D (2021)")).unwrap();
        std::fs::write(d.join("C - D (2021)/01 Three.mp3"), b"its cover inside").unwrap();
        std::fs::write(d.join("A - B (2020)/cover.jpg"), b"a picture").unwrap();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        let kept: i64 = cat.db().query_row("SELECT count(*) FROM cover_files", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 1, "the cover beside A - B; none for the embedded one");
        let first = cat.served_fingerprint().unwrap();
        cat.walk_all();
        assert_eq!(cat.served_fingerprint().unwrap(), first, "as it was: no change");
        // Touched only (the same picture, another time): one change, not one each pass.
        let f = std::fs::File::options().write(true).open(d.join("A - B (2020)/cover.jpg")).unwrap();
        f.set_modified(std::time::SystemTime::now() + Duration::from_secs(60)).unwrap();
        drop(f);
        cat.walk_all();
        let touched = cat.served_fingerprint().unwrap();
        assert_ne!(touched, first, "the library builds, the stamp moves");
        cat.walk_all();
        assert_eq!(cat.served_fingerprint().unwrap(), touched, "counted once");
        // Gone: a change again.
        std::fs::remove_file(d.join("A - B (2020)/cover.jpg")).unwrap();
        cat.walk_all();
        assert_ne!(cat.served_fingerprint().unwrap(), touched);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_reread_reads_cratarrs_own_write_at_once() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        let (folder, one, path, size, mtime) = cat.unanalysed(10).unwrap().into_iter().find(|t| t.1.ends_with("One.mp3")).unwrap();
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &an_analysis(-3.0, 500)).unwrap();
        std::fs::write(&path, b"its tags written again, its audio as it was").unwrap();
        assert_eq!(cat.reread(&[path.clone(), d.join("not known.mp3")]).unwrap(), 1, "the file the catalogue knows");
        let (state, size_now): (i64, i64) =
            cat.db().query_row("SELECT state, size FROM files WHERE folder = ?1 AND rel = ?2", params![folder, one], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_ne!(state, PENDING, "read now, not at the next pass");
        assert_eq!(size_now as u64, std::fs::metadata(&path).unwrap().len());
        assert!(cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(folder), &one).is_some(), "its analysis carried over");
        assert!(cat.last_pass().is_some(), "the library builds from it");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_measured_length_is_served_only_from_a_whole_decode() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        let todo = cat.unanalysed(10).unwrap();
        let (folder, one) = (todo[0].0, todo.iter().find(|t| t.1.ends_with("One.mp3")).unwrap().clone());
        let two = todo.iter().find(|t| t.1.ends_with("Two.flac")).unwrap().clone();
        let served = |end: &str| cat.served_rows(cratarr_domain::ids::FolderKey::of_row(folder)).unwrap().into_iter().find(|r| r.rel.ends_with(end)).unwrap();
        // Night Lights: the header says ten times the length a whole decode found.
        cat.db().execute("UPDATE files SET duration_ms = 2000000 WHERE rel = ?1", params![one.1]).unwrap();
        let measured = |complete| cratarr_media::analysis::Analysis { duration_secs: 200.0, complete, ..an_analysis(-3.0, 500) };
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(folder), &one.1, one.3, one.4, &measured(Some(true))).unwrap();
        assert_eq!(served("One.mp3").duration_ms, Some(200_000), "a whole decode");
        // Contact Note: the decoder stopped early. Neither its length nor its gain is served.
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(folder), &one.1, one.3, one.4, &measured(Some(false))).unwrap();
        let row = served("One.mp3");
        assert_eq!((row.duration_ms, row.analysis.is_none()), (Some(2_000_000), true), "stopped early");
        // From before it was known: as before, the header's length and the gain.
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(folder), &one.1, one.3, one.4, &measured(None)).unwrap();
        let row = served("One.mp3");
        assert_eq!((row.duration_ms, row.analysis.is_some()), (Some(2_000_000), true), "not known");
        // A second off is the header's to keep.
        cat.db().execute("UPDATE files SET duration_ms = 201000 WHERE rel = ?1", params![two.1]).unwrap();
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(folder), &two.1, two.3, two.4, &measured(Some(true))).unwrap();
        assert_eq!(served("Two.flac").duration_ms, Some(201_000));
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_catalogue_keeps_its_generation_and_a_new_one_gets_its_own() {
        let d = std::env::temp_dir().join(format!("cratarr-generation-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("catalogue.sqlite");
        let first = Catalogue::open(Some(&file), Vec::new()).unwrap().generation();
        assert!(!first.is_empty());
        assert_eq!(Catalogue::open(Some(&file), Vec::new()).unwrap().generation(), first);
        std::fs::remove_dir_all(&d).unwrap();
        std::fs::create_dir_all(&d).unwrap();
        assert_ne!(Catalogue::open(Some(&file), Vec::new()).unwrap().generation(), first);
        std::fs::remove_dir_all(&d).ok();
    }

    /// Decision 0101: a catalogue's track ids are its own for life, its generation saying which. One whose readers fail at its
    /// open (a page locked past their wait, a WAL being recovered) is the same catalogue, never taken for one made afresh: a new
    /// generation would be every id it gave lost.
    #[test]
    fn a_read_refused_at_the_open_keeps_the_generation() {
        let d = std::env::temp_dir().join(format!("cratarr-generation-read-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("catalogue.sqlite");
        let first = Catalogue::open_as_is(Some(&file)).unwrap().generation();
        cratarr_core::db::store::refuse_reads_for_tests(true);
        let again = Catalogue::open_as_is(Some(&file));
        cratarr_core::db::store::refuse_reads_for_tests(false);
        assert_eq!(again.unwrap().generation(), first, "the same catalogue, its readers refused at the open");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn analyses_kept_whole_move_their_shape_apart_once_and_read_the_same() {
        let d = music();
        let file = d.join("catalogue.sqlite");
        let (folder, one, size, mtime) = {
            let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
            cat.walk_all();
            read_as_audio(&cat);
            let (folder, one, _, size, mtime) = cat.unanalysed(10).unwrap().into_iter().find(|t| t.1.ends_with("One.mp3")).unwrap();
            cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(folder), &one, size, mtime, &an_analysis(-3.0, 500)).unwrap();
            let (shape_waveform, kept_whole): (Vec<u8>, Option<Vec<u8>>) = cat
                .db()
                .query_row("SELECT s.waveform, a.waveform FROM analysis a JOIN analysis_shape s USING (folder, rel) WHERE a.rel = ?1", [&one], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap();
            assert_eq!((shape_waveform.len(), kept_whole), (cratarr_media::analysis::WAVEFORM_BINS, None), "kept apart from the start");
            // As a build before the move kept it: whole, the blocks as JSON, no shape row, no mark.
            cat.db()
                .execute_batch(&format!(
                    "UPDATE analysis SET waveform = x'{}', blocks = '[[500,40],[501,2]]';
                     DELETE FROM analysis_shape; DELETE FROM meta WHERE key = 'analysis_shape';",
                    "07".repeat(cratarr_media::analysis::WAVEFORM_BINS)
                ))
                .unwrap();
            (folder, one, size, mtime)
        };
        let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
        let a = cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(folder), &one).unwrap();
        assert_eq!((a.waveform.len(), a.waveform[0], a.blocks.0.clone()), (cratarr_media::analysis::WAVEFORM_BINS, 7, vec![(500, 40), (501, 2)]));
        let (whole, mark): (i64, String) = cat
            .db()
            .query_row("SELECT (SELECT count(*) FROM analysis WHERE waveform IS NOT NULL OR blocks IS NOT NULL), (SELECT value FROM meta WHERE key = 'analysis_shape')", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((whole, mark.as_str()), (0, "apart"));
        let temp_store: i64 = cat.db().query_row("PRAGMA temp_store", [], |r| r.get(0)).unwrap();
        assert_eq!(temp_store, 2, "temporary storage stays in memory after the vacuum: the image has no /tmp");
        // The album's gain reads the moved blocks; the file as it is is analysed again only when changed.
        assert!(cat.unanalysed(10).unwrap().iter().all(|t| t.1 != one));
        let _ = (size, mtime);
        drop(cat);
        // Opened again: nothing to do.
        let again = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
        assert_eq!(again.analysis_of(cratarr_domain::ids::FolderKey::of_row(folder), &one).unwrap().blocks.0, vec![(500, 40), (501, 2)]);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn blocks_keep_their_format_byte_and_older_json_still_reads() {
        use rusqlite::types::ValueRef;
        let blocks = cratarr_media::analysis::Loudness(vec![(0, 1), (700, 70_000), (u16::MAX, u32::MAX)]);
        let bytes = blocks_bytes(&blocks);
        assert_eq!((bytes[0], bytes.len()), (BLOCKS_FORMAT, 1 + 3 * 6));
        assert_eq!(blocks_from(ValueRef::Blob(&bytes)).0, blocks.0);
        assert_eq!(blocks_from(ValueRef::Text(b"[[500,40]]")).0, vec![(500, 40)]);
        assert!(blocks_from(ValueRef::Blob(&[9, 1, 2, 3, 4, 5, 6])).0.is_empty(), "an unknown format reads as none");
        assert!(blocks_from(ValueRef::Null).0.is_empty());
    }

    #[test]
    fn every_identified_file_gets_a_lasting_track_id() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        assert_eq!(cat.identify().unwrap(), (0, 0), "tags not read yet: no ids");
        read_as_audio(&cat);
        assert_eq!(cat.identify().unwrap(), (0, 2));
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3").unwrap();
        assert_eq!(cat.file_of(cratarr_domain::ids::TrackId::from_raw(one)), Some((0, "A - B (2020)/01 One.mp3".to_string())));
        assert_eq!(cat.identify().unwrap(), (0, 0), "ids are given once");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_folder_renamed_outside_cratarr_keeps_its_track_ids() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3").unwrap();
        let two = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/02 Two.flac").unwrap();
        std::fs::rename(d.join("A - B (2020)"), d.join("A - B (2020) [FLAC]")).unwrap();
        cat.walk_all();
        assert_eq!(cat.status().unwrap().files, 2, "gone files are not counted twice");
        assert_eq!(cat.file_of(cratarr_domain::ids::TrackId::from_raw(one)), None, "gone, waiting");
        read_as_audio(&cat);
        assert_eq!(cat.identify().unwrap(), (2, 0), "same file names and lengths: recognised, no new ids");
        assert_eq!(cat.file_of(cratarr_domain::ids::TrackId::from_raw(one)), Some((0, "A - B (2020) [FLAC]/01 One.mp3".to_string())));
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020) [FLAC]/02 Two.flac"), Some(two));
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_file_that_comes_back_keeps_its_id_and_one_that_never_does_is_retired() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3").unwrap();
        let away = d.join("one.away");
        std::fs::rename(d.join("A - B (2020)/01 One.mp3"), &away).unwrap();
        cat.walk_all();
        std::fs::rename(&away, d.join("A - B (2020)/01 One.mp3")).unwrap();
        cat.walk_all();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3"), Some(one), "back where it was: same id, tags kept");
        std::fs::remove_file(d.join("A - B (2020)/01 One.mp3")).unwrap();
        cat.walk_all();
        cat.db().execute("UPDATE files SET gone_at = gone_at - ?1 WHERE gone_at IS NOT NULL", [GONE_KEEP_SECS + 1]).unwrap();
        cat.identify().unwrap();
        assert!(retired(&cat, one), "unclaimed for a day: retired");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A3.1.3: a copy whose files went (moved outside Cratarr) is not had while they are gone; recognised as moved within the day, it
    /// is had again, on the same tracks (the 24 hours are for track ids alone, `GONE_KEEP_SECS`).
    #[test]
    fn a_copy_back_within_a_day_is_had_again() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let (one, two) = (cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3").unwrap(), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/02 Two.flac").unwrap());
        let record = cat.record_for_tests("B", 0);
        cat.db().execute("UPDATE tracks SET record = ?1 WHERE id IN (?2, ?3)", params![record, one, two]).unwrap();
        let had = || cat.record(record).unwrap().unwrap().had;
        assert!(had(), "its copy there");
        std::fs::rename(d.join("A - B (2020)"), d.join("A - B (2020) [FLAC]")).unwrap();
        cat.walk_all();
        assert_eq!(cat.file_of(cratarr_domain::ids::TrackId::from_raw(one)), None, "gone, waiting");
        assert!(!had(), "gone: not had, its tracks kept for the day");
        read_as_audio(&cat);
        cat.identify().unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020) [FLAC]/01 One.mp3"), Some(one), "recognised as moved");
        assert!(had(), "back within the day: had again, on the same tracks");
        std::fs::remove_dir_all(&d).ok();
    }

    /// 0101 point 11: a retired track keeps what it was (its tags go with its file), and a file that is it again, days
    /// later and elsewhere, takes its id back rather than a new one.
    #[test]
    fn a_retired_track_keeps_what_it_was_and_comes_back_as_itself() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3").unwrap();
        for (n, (name, value)) in [("title", "One"), ("artist", "A"), ("album", "B"), ("musicbrainz_trackid", "rec-1")].into_iter().enumerate() {
            cat.db()
                .execute(
                    "INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, 'A - B (2020)/01 One.mp3', ?1, ?2, ?2, ?3)",
                    params![n as i64, name, value],
                )
                .unwrap();
        }
        assert_eq!(cat.remembered(one).unwrap().title.as_deref(), Some("One"), "from its file while it has one");
        std::fs::remove_file(d.join("A - B (2020)/01 One.mp3")).unwrap();
        cat.walk_all();
        cat.db().execute("UPDATE files SET gone_at = gone_at - ?1 WHERE gone_at IS NOT NULL", [GONE_KEEP_SECS + 1]).unwrap();
        cat.identify().unwrap();
        assert!(retired(&cat, one));
        let r = cat.remembered(one).unwrap();
        assert_eq!(
            (r.title.as_deref(), r.artist.as_deref(), r.album.as_deref(), r.recording.as_deref(), r.duration_ms, r.retired),
            (Some("One"), Some("A"), Some("B"), Some("rec-1"), Some(200_000), true),
            "kept as it retired"
        );
        // The same recording, back elsewhere days later: the old id.
        std::fs::create_dir_all(d.join("Elsewhere")).unwrap();
        std::fs::write(d.join("Elsewhere/1-01 Uno.mp3"), b"again").unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.db()
            .execute(
                "INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, 'Elsewhere/1-01 Uno.mp3', 0, 'musicbrainz_trackid', 'musicbrainz_trackid', 'rec-1')",
                [],
            )
            .unwrap();
        assert_eq!(cat.identify().unwrap(), (1, 0), "recognised as the retired track: no new id");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Elsewhere/1-01 Uno.mp3"), Some(one));
        assert!(!retired(&cat, one), "back in use");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A copy keeps its own date (docs/explanation/records-and-copies.md): the row Cratarr moves, and a file that takes a gone row's
    /// place, whichever way. A date made anew, or read from the track, would be another copy's once tracks are shared.
    #[test]
    fn a_file_keeps_when_it_came_across_a_move() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let came = |rel: &str| cat.db().query_row("SELECT came FROM files WHERE folder = 0 AND rel = ?1", [rel], |r| r.get::<_, Option<i64>>(0)).unwrap();
        assert!(came("A - B (2020)/01 One.mp3").is_some_and(|at| at > 1_000_000_000), "a new file came now");
        // Long ago, and not when the track was born: a date made anew or read from the track would show.
        cat.db().execute_batch("UPDATE files SET came = 100; UPDATE tracks SET born = 50;").unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3").unwrap();
        // Renamed outside Cratarr: a new row pairs with the gone one.
        std::fs::rename(d.join("A - B (2020)"), d.join("A - B")).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        assert_eq!(cat.identify().unwrap(), (2, 0));
        assert_eq!(came("A - B/01 One.mp3"), Some(100), "renamed outside");
        // Moved by Cratarr: the same row.
        std::fs::rename(d.join("A - B"), d.join("Moved")).unwrap();
        cat.move_files(0, "A - B", 0, "Moved").unwrap();
        assert_eq!(came("Moved/01 One.mp3"), Some(100), "moved by Cratarr");
        // A better copy handed the track.
        std::fs::remove_file(d.join("Moved/01 One.mp3")).unwrap();
        std::fs::write(d.join("Moved/01 One.flac"), b"better").unwrap();
        cat.hand_over(&d.join("Moved/01 One.flac"), &d.join("Moved/01 One.mp3"), one).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        assert_eq!(cat.identify().unwrap(), (1, 0));
        assert_eq!(came("Moved/01 One.flac"), Some(100), "handed its track");
        assert_eq!(cat.served_rows(cratarr_domain::ids::FolderKey::of_row(0)).unwrap().iter().find(|r| r.rel == "Moved/01 One.flac").and_then(|r| r.came), Some(100), "and served so");
        // Retired and back days later: its row went, so when the track was born stands in.
        std::fs::remove_file(d.join("Moved/01 One.flac")).unwrap();
        cat.walk_all();
        cat.db().execute("UPDATE files SET gone_at = gone_at - ?1 WHERE gone_at IS NOT NULL", [GONE_KEEP_SECS + 1]).unwrap();
        cat.identify().unwrap();
        assert!(retired(&cat, one));
        std::fs::create_dir_all(d.join("Back")).unwrap();
        std::fs::write(d.join("Back/01 One.flac"), b"again").unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        assert_eq!(cat.identify().unwrap(), (1, 0), "the retired track");
        assert_eq!(came("Back/01 One.flac"), Some(50), "back from retirement");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A catalogue from before 0.16: its files take their tracks' dates, once. Filled again later, a date would be the
    /// track's, which by then may be another copy's.
    #[test]
    fn a_file_from_before_came_when_its_track_was_born_and_only_once() {
        let d = music();
        let file = d.join("catalogue.sqlite");
        let (one, two) = ("A - B (2020)/01 One.mp3", "A - B (2020)/02 Two.flac");
        let came = |cat: &Catalogue, rel: &str| cat.db().query_row("SELECT came FROM files WHERE folder = 0 AND rel = ?1", [rel], |r| r.get::<_, Option<i64>>(0)).unwrap();
        {
            let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
            cat.walk_all();
            read_as_audio(&cat);
            cat.identify().unwrap();
            cat.db().execute_batch("UPDATE files SET came = NULL; UPDATE tracks SET born = 50; DELETE FROM meta WHERE key = 'came';").unwrap();
            cat.db().execute("UPDATE files SET track = NULL WHERE rel = ?1", [two]).unwrap();
        }
        let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
        assert_eq!(came(&cat, one), Some(50));
        assert!(came(&cat, two).is_some_and(|at| at > 1_000_000_000), "no track yet: it comes now");
        cat.db().execute_batch("UPDATE files SET came = NULL;").unwrap();
        drop(cat);
        let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
        assert_eq!(came(&cat, one), None, "once");
        drop(cat);
        std::fs::remove_dir_all(&d).ok();
    }

    /// 0.18.6: reader 11 names a file's type by its extension where its bytes name none (345 of production's MP3s "no format
    /// could be determined" since 0.18.0): the files that failed are read again at the next open, and only they.
    #[test]
    fn reader_11_rereads_the_failed_files_only() {
        let d = music();
        let file = d.join("catalogue.sqlite");
        {
            let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
            for (rel, state) in [("a.mp3", FAILED), ("b.mp3", READ), ("c.flac", FAILED)] {
                cat.db().execute("INSERT INTO files (folder, rel, size, mtime, state, format) VALUES (0, ?1, 1, 1, ?2, 'MP3')", params![rel, state]).unwrap();
            }
            cat.set_meta("reader", "10");
        }
        let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
        let waiting: Vec<String> = cat.db().prepare("SELECT rel FROM files WHERE state = ?1 ORDER BY rel").unwrap().query_map([PENDING], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(waiting, ["a.mp3", "c.flac"]);
        let due: i64 = cat.db().query_row("SELECT COUNT(*) FROM tags_due", [], |r| r.get(0)).unwrap();
        assert_eq!(due, 0, "a file read before owes no re-read");
        // A pin changed by design: the reader is 12 since 0.19.1 (its re-read is of files whose tags name a field twice; none here).
        assert_eq!(cat.meta("reader").as_deref(), Some(cratarr_catalogue::tags::READER_VERSION.to_string().as_str()));
        drop(cat);
        std::fs::remove_dir_all(&d).ok();
    }

    /// 0.19.1 (YIN YIN, Covert Coup): reader 12 reads a field from the file's primary tag alone where it holds it. The files whose
    /// kept tags hold one field under two tags' keys (ID3v2's TPE1 and the v1 trailer's TrackArtist; an id under ID3v2's and APE's
    /// names) are due again, and only they: a field with two values in one tag (a FLAC's two ALBUMARTIST, two artists) is the file's
    /// own, and a FLAC's two keys for one field (DATE, YEAR) are one tag's. (Two values that fold alike are due by another rule:
    /// `reader_12_rereads_the_files_one_artist_field_spells_two_ways`.)
    #[test]
    fn reader_12_rereads_the_files_one_field_of_two_tags_named() {
        let d = music();
        let file = d.join("catalogue.sqlite");
        {
            let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
            for (rel, format) in [("a.mp3", "MP3"), ("b.mp3", "MP3"), ("c.flac", "FLAC"), ("d.mp3", "MP3"), ("e.flac", "FLAC")] {
                cat.db().execute("INSERT INTO files (folder, rel, size, mtime, state, format) VALUES (0, ?1, 1, 1, ?2, ?3)", params![rel, READ, format]).unwrap();
            }
            let tags = [
                ("a.mp3", "TPE1", "artist", "YĪN YĪN"),
                ("a.mp3", "TrackArtist", "artist", "YIN YIN"),
                ("b.mp3", "TPE1", "artist", "Bonobo"),
                ("b.mp3", "TIT2", "title", "Kong"),
                ("c.flac", "ALBUMARTIST", "albumartist", "Holden & Zimpel"),
                ("c.flac", "ALBUMARTIST", "albumartist", "James Holden"),
                ("d.mp3", "MusicBrainz Artist Id", "musicbrainz_artistid", "4ce1c576-305a-4b82-82fa-5e5359056219"),
                ("d.mp3", "MUSICBRAINZ_ARTISTID", "musicbrainz_artistid", "4ce1c576-305a-4b82-82fa-5e5359056219"),
                ("e.flac", "DATE", "date", "2018"),
                ("e.flac", "YEAR", "date", "2018"),
            ];
            for (n, (rel, raw, name, value)) in tags.into_iter().enumerate() {
                cat.db().execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, ?2, ?3, ?4, ?5)", params![rel, n as i64, raw, name, value]).unwrap();
            }
            cat.set_meta("reader", "11");
        }
        let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
        let due: Vec<String> = cat.db().prepare("SELECT rel FROM tags_due ORDER BY rel").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(due, ["a.mp3", "d.mp3"]);
        assert_eq!(cat.meta("reader").as_deref(), Some(cratarr_catalogue::tags::READER_VERSION.to_string().as_str()));
        drop(cat);
        std::fs::remove_dir_all(&d).ok();
    }

    /// 0.19.1 (The Age of Aquarius: a FLAC's two ALBUMARTIST, "Yin Yin" and "YĪN YĪN"): reader 12 also reads again the files whose
    /// kept tags give an artist field two values that fold alike (`alike_key`), so their credit is worked out again as one artist;
    /// two artists under one field (a joint credit's) and one value twice owe nothing.
    #[test]
    fn reader_12_rereads_the_files_one_artist_field_spells_two_ways() {
        let d = music();
        let file = d.join("catalogue.sqlite");
        {
            let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
            for rel in ["a.flac", "b.flac", "c.flac"] {
                cat.db().execute("INSERT INTO files (folder, rel, size, mtime, state, format) VALUES (0, ?1, 1, 1, ?2, 'FLAC')", params![rel, READ]).unwrap();
            }
            let tags = [
                ("a.flac", "ALBUMARTIST", "albumartist", "Yin Yin"),
                ("a.flac", "ALBUMARTIST", "albumartist", "YĪN YĪN"),
                ("b.flac", "ALBUMARTIST", "albumartist", "Holden & Zimpel"),
                ("b.flac", "ALBUMARTIST", "albumartist", "James Holden"),
                ("c.flac", "ARTIST", "artist", "Bonobo"),
                ("c.flac", "ARTIST", "artist", "Bonobo"),
            ];
            for (n, (rel, raw, name, value)) in tags.into_iter().enumerate() {
                cat.db().execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, ?2, ?3, ?4, ?5)", params![rel, n as i64, raw, name, value]).unwrap();
            }
            cat.set_meta("reader", "11");
        }
        let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
        let due: Vec<String> = cat.db().prepare("SELECT rel FROM tags_due ORDER BY rel").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(due, ["a.flac"]);
        drop(cat);
        std::fs::remove_dir_all(&d).ok();
    }

    /// Issue #4 (SF3): reader 13 reads again the files whose kept tags give an artist field a name in sort form beside the plain
    /// one ("Beatles, The" and "The Beatles"), so their credit is worked out again as one artist; two artists under one field owe
    /// nothing. Red first.
    #[test]
    fn reader_13_rereads_the_files_one_artist_field_names_in_sort_form() {
        let d = music();
        let file = d.join("catalogue.sqlite");
        {
            let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
            for rel in ["a.flac", "b.flac"] {
                cat.db().execute("INSERT INTO files (folder, rel, size, mtime, state, format) VALUES (0, ?1, 1, 1, ?2, 'FLAC')", params![rel, READ]).unwrap();
            }
            let tags = [
                ("a.flac", "ARTIST", "artist", "Beatles, The"),
                ("a.flac", "ARTIST", "artist", "The Beatles"),
                ("b.flac", "ARTIST", "artist", "Bach, Johann Sebastian"),
                ("b.flac", "ARTIST", "artist", "Glenn Gould"),
            ];
            for (n, (rel, raw, name, value)) in tags.into_iter().enumerate() {
                cat.db().execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, ?2, ?3, ?4, ?5)", params![rel, n as i64, raw, name, value]).unwrap();
            }
            cat.set_meta("reader", "12");
        }
        let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
        let due: Vec<String> = cat.db().prepare("SELECT rel FROM tags_due ORDER BY rel").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(due, ["a.flac"]);
        drop(cat);
        std::fs::remove_dir_all(&d).ok();
    }

    /// N7: only lossless copies rank by bit depth and rate, and reading every file again takes hours on the NAS. What
    /// waits for it is served as it was read.
    #[test]
    fn reader_9_rereads_lossless_files_only() {
        let d = music();
        let file = d.join("catalogue.sqlite");
        {
            let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
            for (rel, format, kbps) in [("a.flac", "FLAC", 900), ("b.mp3", "MP3", 320), ("c.m4a", "MP4", 1000), ("d.m4a", "MP4", 256), ("e.opus", "OPUS", 128), ("f.wav", "WAV", 1411)] {
                cat.db().execute("INSERT INTO files (folder, rel, size, mtime, state, format, bitrate) VALUES (0, ?1, 1, 1, ?2, ?3, ?4)", params![rel, READ, format, kbps]).unwrap();
            }
            cat.set_meta("reader", "8");
        }
        let cat = Catalogue::open(Some(&file), vec![d.clone()]).unwrap();
        let waiting: Vec<String> = cat.db().prepare("SELECT rel FROM files WHERE state = ?1 ORDER BY rel").unwrap().query_map([PENDING], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(waiting, ["a.flac", "c.m4a", "f.wav"]);
        // Reader 10 (SCENARIOS-CRED CRED.4, T-CRED-26) follows at the same open: its re-read of every other read file waits apart
        // (`tags_due`), never as PENDING (a pin changed by design: the reader is 10; 11 since 0.18.6).
        assert_eq!(cat.meta("reader").as_deref(), Some(cratarr_catalogue::tags::READER_VERSION.to_string().as_str()));
        let due: Vec<String> = cat.db().prepare("SELECT rel FROM tags_due ORDER BY rel").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(due, ["b.mp3", "d.m4a", "e.opus"], "the files 9 left as read, due 10's re-read");
        assert_eq!(cat.served_rows(cratarr_domain::ids::FolderKey::of_row(0)).unwrap().len(), 6, "served as read until then");
        drop(cat);
        std::fs::remove_dir_all(&d).ok();
    }

    /// What `copy_for` ranks lossless copies by comes from the file, where its read lands.
    #[test]
    fn a_read_keeps_a_files_bit_depth_and_rate() {
        let d = music();
        let (rate, block, bits) = (48_000u32, 6u16, 24u16);
        let audio = vec![0u8; rate as usize * usize::from(block) / 2];
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + audio.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
        wav.extend_from_slice(&block.to_le_bytes());
        wav.extend_from_slice(&bits.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(audio.len() as u32).to_le_bytes());
        wav.extend_from_slice(&audio);
        std::fs::write(d.join("A - B (2020)/03 Three.wav"), wav).unwrap();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        cat.read_tags_batch(10).unwrap();
        let rows = cat.served_rows(cratarr_domain::ids::FolderKey::of_row(0)).unwrap();
        let row = rows.iter().find(|r| r.rel.ends_with("Three.wav")).expect("read");
        assert_eq!((row.bits, row.rate), (Some(24), Some(48_000)));
        std::fs::remove_dir_all(&d).ok();
    }

    pub(super) fn copy(release: Option<&str>, artist: &str, title: &str, tracks: &[(i64, &str, i64)]) -> AlbumCopy {
        AlbumCopy {
            facts: identity::RecordFacts {
                release: release.map(str::to_string),
                artist: identity::fold(artist),
                title: identity::fold(title),
                tracks: tracks.iter().map(|(_, t, ms)| identity::Listed::of(t, *ms)).collect(),
            },
            title: title.to_string(),
            artist: artist.to_string(),
            year: Some(2020),
            tracks: tracks.iter().enumerate().map(|(i, (id, _, _))| (*id, None, Some(i as u32 + 1))).collect(),
            files: Vec::new(),
            ..Default::default()
        }
    }

    /// 0100: the same tracks are one record, a deluxe edition its own; a track keeps its record, a new one joins.
    #[test]
    fn albums_get_their_records() {
        let cat = Catalogue::open(None, vec![]).unwrap();
        for _ in 0..7 {
            cat.db().execute("INSERT INTO tracks (born) VALUES (1)", []).unwrap();
        }
        let record = |t: i64| cat.db().query_row("SELECT record FROM tracks WHERE id = ?1", [t], |r| r.get::<_, Option<i64>>(0)).unwrap();
        assert!(cat.records_unsettled());
        let music = copy(None, "A", "B", &[(1, "One", 200_000), (2, "Two", 180_000)]);
        let own = copy(None, "A", "B", &[(3, "One", 201_000), (4, "Two", 180_000)]);
        let deluxe = copy(None, "A", "B", &[(5, "One", 200_000), (6, "Two", 180_000), (7, "Bonus", 90_000)]);
        assert_eq!(cat.assign_records(&[music.clone(), own.clone(), deluxe.clone()]).unwrap(), 7);
        assert!(!cat.records_unsettled());
        assert_eq!(cat.moved_tracks().unwrap(), HashMap::from([(3, 1), (4, 2)]), "the same tracks: one record, on one set of them");
        assert_ne!(record(1), record(5), "a deluxe edition is its own");
        let first = record(1);
        let (title, year): (String, u32) = cat.db().query_row("SELECT title, year FROM records WHERE id = ?1", [first], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((title.as_str(), year), ("B", 2020));
        let own = copy(None, "A", "B", &[(1, "One", 201_000), (2, "Two", 180_000)]);
        assert_eq!(cat.assign_records(&[music, own, deluxe]).unwrap(), 0, "for life: nothing to give again");
        cat.db().execute("INSERT INTO tracks (born) VALUES (1)", []).unwrap();
        let grown = copy(None, "A", "B", &[(1, "One", 200_000), (2, "Two", 180_000), (8, "Three", 100_000)]);
        assert_eq!(cat.assign_records(&[grown]).unwrap(), 1);
        assert_eq!(record(8), record(1), "a new track joins its album's record");
        let gone = record(5).unwrap();
        cat.db().execute("UPDATE tracks SET retired_at = 5 WHERE record = ?1", [gone]).unwrap();
        cat.assign_records(&[]).unwrap();
        let retired = |r: i64| cat.db().query_row("SELECT retired_at IS NOT NULL FROM records WHERE id = ?1", [r], |x| x.get::<_, bool>(0)).unwrap();
        assert!(retired(gone), "its last track went");
        cat.db().execute("UPDATE tracks SET retired_at = NULL WHERE id = 5", []).unwrap();
        cat.assign_records(&[]).unwrap();
        assert!(!retired(gone), "a track came back");
    }

    /// `n` tracks with no files.
    pub(super) fn tracks(n: usize) -> Catalogue {
        let cat = Catalogue::open(None, vec![]).unwrap();
        for _ in 0..n {
            cat.db().execute("INSERT INTO tracks (born) VALUES (1)", []).unwrap();
        }
        cat
    }

    pub(super) fn record_of(cat: &Catalogue, track: i64) -> Option<i64> {
        cat.db().query_row("SELECT record FROM tracks WHERE id = ?1", [track], |r| r.get(0)).unwrap()
    }

    fn record_retired(cat: &Catalogue, record: i64) -> bool {
        cat.db().query_row("SELECT retired_at IS NOT NULL FROM records WHERE id = ?1", [record], |r| r.get(0)).unwrap()
    }

    fn records_made(cat: &Catalogue) -> i64 {
        cat.db().query_row("SELECT count(*) FROM records", [], |r| r.get(0)).unwrap()
    }

    /// These tracks retired, as their last files' day passing leaves them.
    fn retire(cat: &Catalogue, ids: &[i64]) {
        for id in ids {
            cat.db().execute("UPDATE tracks SET retired_at = 5 WHERE id = ?1", [id]).unwrap();
        }
    }

    /// These tracks back from retirement, as `identify` leaves them.
    fn come_back(cat: &Catalogue, ids: &[i64]) {
        for id in ids {
            cat.db().execute("UPDATE tracks SET retired_at = NULL, back = 1 WHERE id = ?1", [id]).unwrap();
        }
    }

    /// A file of a track, as `identify` leaves it.
    pub(super) fn file_of_track(cat: &Catalogue, rel: &str, track: i64) {
        cat.db().execute("INSERT INTO files (folder, rel, size, mtime, track, state) VALUES (0, ?1, 1, 1, ?2, ?3)", params![rel, track, READ]).unwrap();
    }

    /// One album of `tracks`, each given a title and length by its id.
    fn album(title: &str, tracks: &[i64]) -> AlbumCopy {
        let names: Vec<String> = tracks.iter().map(|t| format!("Track {t}")).collect();
        let list: Vec<(i64, &str, i64)> = tracks.iter().zip(&names).map(|(t, n)| (*t, n.as_str(), 200_000)).collect();
        copy(None, "A", title, &list)
    }

    /// A file of a best-of takes a retired track's id back by its name. One track of three is no vote: the album is a
    /// record of its own, and neither takes the old record's id, favourites and facts nor brings it back.
    #[test]
    fn one_returned_track_does_not_pull_an_album_into_its_record() {
        let d = music();
        // Another album stays: a folder that walks to nothing keeps its rows.
        std::fs::create_dir_all(d.join("Stays")).unwrap();
        std::fs::write(d.join("Stays/01 Here.mp3"), b"not really an mp3").unwrap();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let (one, two) = (cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3").unwrap(), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/02 Two.flac").unwrap());
        let here = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Stays/01 Here.mp3").unwrap();
        cat.assign_records(&[copy(None, "A", "B", &[(one, "One", 200_000), (two, "Two", 200_000)]), copy(None, "C", "Stays", &[(here, "Here", 200_000)])]).unwrap();
        let old = record_of(&cat, one).unwrap();
        std::fs::remove_dir_all(d.join("A - B (2020)")).unwrap();
        cat.walk_all();
        cat.db().execute("UPDATE files SET gone_at = gone_at - ?1 WHERE gone_at IS NOT NULL", [GONE_KEEP_SECS + 1]).unwrap();
        cat.identify().unwrap();
        cat.assign_records(&[]).unwrap();
        assert!(record_retired(&cat, old));
        std::fs::create_dir_all(d.join("Best Of")).unwrap();
        for name in ["01 One.mp3", "02 Another.mp3", "03 Third.mp3"] {
            std::fs::write(d.join("Best Of").join(name), name).unwrap();
        }
        cat.walk_all();
        read_as_audio(&cat);
        assert_eq!(cat.identify().unwrap(), (1, 2), "its name and length: the old id");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Best Of/01 One.mp3"), Some(one));
        let (another, third) = (cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Best Of/02 Another.mp3").unwrap(), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Best Of/03 Third.mp3").unwrap());
        let best = copy(None, "Various", "Best Of", &[(one, "One", 200_000), (another, "Another", 200_000), (third, "Third", 200_000)]);
        assert_eq!(cat.assign_records(&[best.clone()]).unwrap(), 3);
        let new = record_of(&cat, another).unwrap();
        assert_ne!(new, old, "a record of its own");
        assert_eq!(record_of(&cat, one), Some(new), "the track's only file is in it, so the track moved");
        assert!(record_retired(&cat, old), "its old record stays gone");
        assert!(!cat.records_unsettled());
        assert_eq!(cat.assign_records(&[best]).unwrap(), 0, "settled");
        std::fs::remove_dir_all(&d).ok();
    }

    /// One track alone is the whole of its album, so it holds the vote; but it came back by its name, and a single with that
    /// recording is not the record, gone or still in use.
    #[test]
    fn a_returned_track_alone_in_an_album_is_not_its_record() {
        let cat = tracks(3);
        cat.assign_records(&[album("Long", &[1, 2, 3])]).unwrap();
        let old = record_of(&cat, 1).unwrap();
        retire(&cat, &[1, 2, 3]);
        cat.assign_records(&[]).unwrap();
        come_back(&cat, &[1]);
        assert!(cat.records_unsettled(), "held against its album, though it has a record");
        cat.assign_records(&[album("Single", &[1])]).unwrap();
        assert_ne!(record_of(&cat, 1), Some(old));
        assert!(record_retired(&cat, old), "gone, it stays gone");

        let cat = tracks(3);
        cat.assign_records(&[album("Long", &[1, 2, 3])]).unwrap();
        let old = record_of(&cat, 1).unwrap();
        retire(&cat, &[3]);
        come_back(&cat, &[3]);
        cat.assign_records(&[album("Long", &[1, 2]), album("Single", &[3])]).unwrap();
        assert_ne!(record_of(&cat, 3), Some(old), "in use, it takes in no album either");
        assert_eq!(record_of(&cat, 1), Some(old));
    }

    /// Beside a track that stayed, a track back from retirement is simply home, even in an album of two.
    #[test]
    fn a_returned_track_in_its_own_album_keeps_its_record() {
        let cat = tracks(2);
        cat.assign_records(&[album("Two", &[1, 2])]).unwrap();
        let old = record_of(&cat, 1);
        retire(&cat, &[2]);
        come_back(&cat, &[2]);
        assert_eq!(cat.assign_records(&[album("Two", &[1, 2])]).unwrap(), 0);
        assert_eq!(record_of(&cat, 2), old);
        assert!(!cat.records_unsettled(), "it counts as any other track now");
    }

    /// A folder moved back after its day, or fetched again: most of a record's tracks together are the record.
    #[test]
    fn most_of_a_record_coming_back_brings_it_back() {
        let cat = tracks(3);
        cat.assign_records(&[album("Three", &[1, 2, 3])]).unwrap();
        let old = record_of(&cat, 1).unwrap();
        retire(&cat, &[1, 2, 3]);
        cat.assign_records(&[]).unwrap();
        assert!(record_retired(&cat, old));
        come_back(&cat, &[1, 2]);
        assert_eq!(cat.assign_records(&[album("Three", &[1, 2])]).unwrap(), 0);
        assert_eq!(record_of(&cat, 1), Some(old));
        assert!(!record_retired(&cat, old));
    }

    /// These tracks each with a file, as the albums of a test lie.
    fn on_files(cat: &Catalogue, tracks: std::ops::RangeInclusive<i64>) {
        tracks.for_each(|t| file_of_track(cat, &format!("A/{t}.flac"), t));
    }

    /// Half of an album holding a record is no vote while another album holds it too: the album is held against the others
    /// as a new one is, and its tracks go with it.
    #[test]
    fn half_of_an_album_holding_a_record_is_no_vote() {
        let cat = tracks(5);
        on_files(&cat, 1..=5);
        cat.assign_records(&[album("Half", &[1, 2, 3])]).unwrap();
        let old = record_of(&cat, 1);
        assert_eq!(cat.assign_records(&[album("Half", &[1, 2, 4, 5]), album("Rest", &[3])]).unwrap(), 4);
        assert_ne!(record_of(&cat, 4), old);
        assert_eq!(record_of(&cat, 1), record_of(&cat, 4));
        assert_eq!(record_of(&cat, 3), old, "the other album keeps it");
    }

    /// m5, the owner: three tracks of a record and seven added outside Cratarr in one pass are no majority, but nothing else
    /// holds it, so it stays, ten tracks, with all that names it.
    #[test]
    fn an_album_keeps_its_id_when_most_of_it_came_in_at_once() {
        let cat = tracks(10);
        on_files(&cat, 1..=10);
        cat.assign_records(&[album("Grown", &[1, 2, 3])]).unwrap();
        let (kept, made) = (record_of(&cat, 1), records_made(&cat));
        let grown = album("Grown", &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        assert_eq!(cat.assign_records(&[grown.clone()]).unwrap(), 7);
        assert!((1..=10).all(|t| record_of(&cat, t) == kept));
        assert_eq!(records_made(&cat), made, "no record born for it");
        assert_eq!(cat.assign_records(&[grown]).unwrap(), 0, "settled");

        // A file of it gone a while holds nothing: what is left of the record is what is here.
        let cat = tracks(11);
        on_files(&cat, 1..=11);
        cat.assign_records(&[album("Grown", &[1, 2, 3, 4])]).unwrap();
        let kept = record_of(&cat, 1);
        cat.db().execute("UPDATE files SET gone_at = 1 WHERE track = 4", []).unwrap();
        cat.assign_records(&[album("Grown", &[1, 2, 3, 5, 6, 7, 8, 9, 10, 11])]).unwrap();
        assert_eq!(record_of(&cat, 11), kept);

        // So does one not read: it is no file here for any list.
        let cat = tracks(11);
        on_files(&cat, 1..=11);
        cat.assign_records(&[album("Grown", &[1, 2, 3, 4])]).unwrap();
        let kept = record_of(&cat, 1);
        cat.db().execute("UPDATE files SET state = ?1 WHERE track = 4", [FAILED]).unwrap();
        cat.assign_records(&[album("Grown", &[1, 2, 3, 5, 6, 7, 8, 9, 10, 11])]).unwrap();
        assert_eq!(record_of(&cat, 11), kept);
    }

    /// Where a record has a file in another album it has somewhere to be, and the majority rule stands.
    #[test]
    fn another_album_holding_the_record_leaves_the_majority_to_stand() {
        let cat = tracks(11);
        on_files(&cat, 1..=11);
        cat.assign_records(&[album("Whole", &[1, 2, 3, 4])]).unwrap();
        let kept = record_of(&cat, 1);
        cat.assign_records(&[album("Grown", &[1, 2, 3, 5, 6, 7, 8, 9, 10, 11]), album("Left", &[4])]).unwrap();
        assert_eq!(record_of(&cat, 4), kept);
        assert_ne!(record_of(&cat, 11), kept);
        assert_eq!(record_of(&cat, 1), record_of(&cat, 11), "its free tracks went with it");
    }

    /// What came back by its name says nothing of where it landed, however little is left of its record.
    #[test]
    fn a_returned_track_is_no_album_that_holds_its_record_alone() {
        let cat = tracks(5);
        on_files(&cat, 1..=5);
        cat.assign_records(&[album("Old", &[1, 2])]).unwrap();
        let old = record_of(&cat, 1).unwrap();
        retire(&cat, &[1, 2]);
        cat.db().execute("DELETE FROM files WHERE track = 2", []).unwrap();
        cat.assign_records(&[]).unwrap();
        come_back(&cat, &[1]);
        cat.assign_records(&[album("Best Of", &[1, 3, 4, 5])]).unwrap();
        assert_ne!(record_of(&cat, 3), Some(old));
        assert!(record_retired(&cat, old));
    }

    /// No track of it retired, so nothing else says it went; and left with no tracks and no retirement, it would read as a
    /// record never had, offering Want for what is here under another id.
    #[test]
    fn a_record_whose_tracks_all_moved_away_retires() {
        let cat = tracks(10);
        on_files(&cat, 1..=10);
        cat.assign_records(&[album("Whole", &[1, 2, 3, 4])]).unwrap();
        let old = record_of(&cat, 1).unwrap();
        cat.assign_records(&[album("One", &[1, 2, 5, 6, 7]), album("Two", &[3, 4, 8, 9, 10])]).unwrap();
        let new = record_of(&cat, 1).unwrap();
        assert_ne!(new, old);
        assert!(record_retired(&cat, old), "born anew: the tracks left it");
        assert!(!record_retired(&cat, new));
        let title: String = cat.db().query_row("SELECT title FROM records WHERE id = ?1", [old], |r| r.get(0)).unwrap();
        assert_eq!(title, "Whole", "it keeps what it was");

        let cat = tracks(4);
        cat.assign_records(&[album("Lone", &[1]), album("Big", &[2, 3, 4])]).unwrap();
        let (lone, big) = (record_of(&cat, 1).unwrap(), record_of(&cat, 2).unwrap());
        cat.assign_records(&[album("Big", &[2, 3, 4, 1])]).unwrap();
        assert_eq!(record_of(&cat, 1), Some(big));
        assert!(record_retired(&cat, lone), "its one track went to a record already there");
    }

    /// What an album's files name at MusicBrainz is their record's `files` reference (C43b), as its copy's files say (R8). One
    /// release's files on two records (G1, a bonus track): the older keeps the release, the newer its group, until a certain
    /// match or a hand says otherwise.
    #[test]
    fn a_files_release_is_a_files_reference() {
        let cat = tracks(6);
        let (release, group) = ("00000000-0000-4000-8000-000000000001", "00000000-0000-4000-8000-000000000101");
        let tagged = |title: &str, ids: &[i64], release: &str| {
            let a = album(title, ids);
            AlbumCopy { facts: identity::RecordFacts { release: Some(release.into()), ..a.facts.clone() }, group: Some(group.into()), ..a }
        };
        let refs = |record: i64| -> Vec<(String, String, String)> {
            cat.references_of(&cratarr_library::ids::record(record)).unwrap().into_iter().map(|(r, row)| (r.kind, r.value, row.how)).collect()
        };
        let by_files = |kind: &str, value: &str| (kind.to_string(), value.to_string(), "files".to_string());
        cat.assign_records(&[tagged("Tide Tables", &[1, 2], release)]).unwrap();
        let first = record_of(&cat, 1).unwrap();
        assert_eq!(refs(first), [by_files("release", release), by_files("release-group", group)]);
        let (bonus, junk) = (tagged("Tide Tables", &[3, 4, 5], release), AlbumCopy { group: None, ..tagged("Junk", &[6], "not a release") });
        cat.assign_records(&[tagged("Tide Tables", &[1, 2], release), bonus, junk]).unwrap();
        let (second, third) = (record_of(&cat, 3).unwrap(), record_of(&cat, 6).unwrap());
        assert_ne!(first, second, "a bonus track: two records");
        assert_eq!(refs(first), [by_files("release", release), by_files("release-group", group)]);
        assert_eq!(refs(second), [by_files("release-group", group)], "the older keeps the release");
        assert!(refs(third).is_empty(), "a tag that is no MusicBrainz id names nothing");
    }

    /// A copy of `title` over `ids` whose files name `release`, ranked `rank`.
    fn naming(title: &str, ids: &[i64], release: &str, rank: u8) -> AlbumCopy {
        let a = album(title, ids);
        AlbumCopy { facts: identity::RecordFacts { release: Some(release.into()), ..a.facts.clone() }, rank, ..a }
    }

    /// R8 (N7): a retag that lets go of a release takes the MusicBrainz list read for it, and the count is worked out again
    /// from what is left; a count chosen by hand from that list keeps it.
    #[test]
    fn a_retag_drops_the_old_releases_list_and_count() {
        let cat = tracks(4);
        let mbid = |n: u32| format!("00000000-0000-4000-8000-{n:012}");
        cat.assign_records(&[naming("Tide Tables", &[1, 2], &mbid(1), 0), naming("Two Rooms", &[3, 4], &mbid(3), 0)]).unwrap();
        let (worked, chosen) = (record_of(&cat, 1).unwrap(), record_of(&cat, 3).unwrap());
        for (record, ids, by_hand) in [(worked, [1, 2], false), (chosen, [3, 4], true)] {
            let list: Vec<cratarr_domain::facts::RefTrack> = ids.iter().zip(1..).map(|(t, position)| cratarr_domain::facts::RefTrack { side: None, disc: 1, position, title: format!("Track {t}"), length_ms: Some(200_000), recording: None }).collect();
            cat.set_reference_tracks(record, "musicbrainz", &list).unwrap();
            cat.set_counting(record, Some("musicbrainz"), by_hand).unwrap();
        }
        cat.keep_files_names(&[naming("Tide Tables", &[1, 2], &mbid(2), 0), naming("Two Rooms", &[3, 4], &mbid(4), 0)]).unwrap();
        let state = |record: i64| (cat.reference_tracks(record).unwrap().len(), cat.record(record).unwrap().unwrap().counting);
        assert_eq!(state(worked), (0, None), "the old release's list gone, and its count");
        assert_eq!(state(chosen), (1, Some("musicbrainz".to_string())), "chosen by hand: kept");
        assert_eq!(cat.references_of(&cratarr_library::ids::record(worked)).unwrap().into_iter().map(|(r, _)| r.value).collect::<Vec<_>>(), [mbid(2)]);
    }

    /// R8 (N9): a record's `files` release is what its first-ranked copy names (CR18): Music's over an Incoming copy of its
    /// tracks naming another, at a build with every record settled, wherever each comes in the list.
    #[test]
    fn the_main_librarys_copy_names_the_records_release() {
        let mbid = |n: u32| format!("00000000-0000-4000-8000-{n:012}");
        for (incoming_first, label) in [(true, "Incoming listed first"), (false, "Music listed first")] {
            let cat = tracks(2);
            let (main, incoming) = (naming("Tide Tables", &[1, 2], &mbid(1), 2), AlbumCopy { folder: cratarr_domain::ids::FolderKey::of_row(1), ..naming("Tide Tables", &[1, 2], &mbid(9), 0) });
            cat.assign_records(std::slice::from_ref(&main)).unwrap();
            let record = record_of(&cat, 1).unwrap();
            let albums = if incoming_first { [incoming, main] } else { [main, incoming] };
            cat.keep_files_names(&albums).unwrap();
            assert_eq!(record_of(&cat, 2), Some(record), "{label}: one record");
            let releases: Vec<String> = cat.references_of(&cratarr_library::ids::record(record)).unwrap().into_iter().filter(|(r, _)| r.kind == "release").map(|(r, _)| r.value).collect();
            assert_eq!(releases, [mbid(1)], "{label}");
        }
    }

    /// A copy of `title` lying in `dir` of folder 0, its tracks `ids` named "Track <id>".
    fn arriving(title: &str, ids: &[i64], dir: &str) -> AlbumCopy {
        AlbumCopy { files: ids.iter().map(|t| (0, format!("{dir}/{t:02}.flac"))).collect(), ..album(title, ids) }
    }

    /// A record not had, of `title` by "A" (as `album` names its albums), holding `refs`.
    fn not_had(cat: &Catalogue, title: &str, refs: &[(&str, &str)]) -> i64 {
        cat.db().execute("INSERT INTO records (born, title, artist) VALUES (1, ?1, 'A')", [title]).unwrap();
        let record = cat.db().last_insert_rowid();
        for (kind, value) in refs {
            assert!(cat.set_reference(&cratarr_library::ids::record(record), &records::Ref::new("musicbrainz", kind, value), "link").unwrap());
        }
        record
    }

    /// C50: an album that arrives in a folder a fetcher placed for a record not had is that record, whatever it is named: its
    /// tracks given to it; the expectation used up.
    #[test]
    fn a_wanted_record_gets_its_tracks_by_expectation() {
        let cat = tracks(2);
        let wanted = not_had(&cat, "Quiet Lanes", &[]);
        cat.expect_record(cratarr_domain::ids::FolderKey::of_row(0), "Orbit Lane/Quiet Lanes", wanted).unwrap();
        cat.assign_records(&[arriving("Silent Roads", &[1, 2], "Orbit Lane/Quiet Lanes")]).unwrap();
        assert_eq!((record_of(&cat, 1), record_of(&cat, 2)), (Some(wanted), Some(wanted)));
        assert!(cat.record(wanted).unwrap().unwrap().had);
        assert_eq!(cat.db().query_row("SELECT count(*) FROM expected", [], |r| r.get::<_, i64>(0)).unwrap(), 0, "used up");
    }

    /// The owner's Prism (2026-12-06): Soulseek placed it in Incoming (folder 1, `expect_record`), its 11 files listed there and not yet
    /// read (state 0, no track). Its read says its placing, with the files under its folder; files beside its folder, or gone, or a
    /// placing in a main library, count nothing.
    #[test]
    fn a_records_read_says_its_placing_in_incoming_with_the_files_under_its_folder() {
        use cratarr_rules::holding::{Fetcher, Library, Placed};
        let cat = tracks(0);
        let wanted = not_had(&cat, "Fallen Angel", &[]);
        let dir = "Prism/Fallen Angel (1997)";
        cat.expect_record(cratarr_domain::ids::FolderKey::of_row(1), dir, wanted).unwrap();
        let at: i64 = cat.db().query_row("SELECT at FROM expected", [], |r| r.get(0)).unwrap();
        let file = |folder: i64, rel: String, gone: Option<i64>| {
            cat.db().execute("INSERT INTO files (folder, rel, size, mtime, gone_at) VALUES (?1, ?2, 1, 1, ?3)", params![folder, rel, gone]).unwrap();
        };
        for n in [1, 2, 3, 4, 6, 7, 9, 10, 11, 12, 13] {
            file(1, format!("{dir}/{n:02} - Track.flac"), None);
        }
        file(1, format!("{dir} (Bonus)/01 - Other.flac"), None);
        file(1, format!("{dir}/14 - Gone.flac"), Some(at));
        file(0, format!("{dir}/01 - Elsewhere.flac"), None);
        let library = |f: i64| if f == 1 { Library::Incoming { fetcher: Fetcher::Soulseek, uploader: None } } else { Library::Main };
        assert_eq!(cat.record_read(wanted, &library).unwrap().unwrap().placed, Some(Placed { at, files: 11 }));
        let main = |_: i64| Library::Main;
        assert_eq!(cat.record_read(wanted, &main).unwrap().unwrap().placed, None, "a placing outside Incoming says nothing");
    }

    /// R17 (F7): a record not had, credited as a listing named it, goes by its files once an album joins it: the artist they credit
    /// in place of the listing's, and their own row of a label the listing named too; a label they do not name stays (R9).
    #[test]
    fn a_joined_record_is_credited_as_its_files_say() {
        let cat = tracks(2);
        let group = "00000000-0000-4000-8000-000000000107";
        let wanted = not_had(&cat, "Two Rooms", &[("release-group", group)]);
        let (listed, kite, lantern) = (cat.artist_for("No\u{f6}r Field").unwrap(), cat.label_for("Kite Records").unwrap(), cat.label_for("Paper Lantern").unwrap());
        cat.db().execute("INSERT INTO record_artists (record, artist, position, how) VALUES (?1, ?2, 0, 'listing')", params![wanted, listed]).unwrap();
        for label in [kite, lantern] {
            cat.db().execute("INSERT INTO record_labels (record, label, catno, how) VALUES (?1, ?2, '', 'listing')", params![wanted, label]).unwrap();
        }
        let arrival = AlbumCopy { group: Some(group.into()), artists: vec!["Noor Field".into()], labels: vec![("Kite Records".into(), "KR-7".into())], ..arriving("Two Rooms", &[1, 2], "Noor Field/Two Rooms") };
        cat.assign_records(&[arrival]).unwrap();
        assert_eq!(record_of(&cat, 1), Some(wanted));
        assert_eq!(cat.record_artists(wanted).unwrap(), [cat.artist_of("Noor Field").unwrap().unwrap()]);
        assert_eq!(cat.label_records(kite).unwrap(), [(wanted, "KR-7".to_string())], "the files' row of it in place of the listing's");
        assert_eq!(cat.label_records(lantern).unwrap(), [(wanted, String::new())], "a label the files do not name stays");
    }

    /// R17 (F8): a build without the copy that names the record's release (its library not read this time, its files gone for a
    /// pass) keeps the release, its list and its count: they are let go of only when the first-ranked copy names another release.
    #[test]
    fn a_copy_missing_for_one_build_keeps_the_records_list() {
        let cat = tracks(2);
        let mbid = |n: u32| format!("00000000-0000-4000-8000-{n:012}");
        let (main, incoming) = (naming("Tide Tables", &[1, 2], &mbid(1), 2), AlbumCopy { folder: cratarr_domain::ids::FolderKey::of_row(1), ..album("Tide Tables", &[1, 2]) });
        cat.assign_records(&[main, incoming.clone()]).unwrap();
        let record = record_of(&cat, 1).unwrap();
        let list: Vec<cratarr_domain::facts::RefTrack> = [1, 2].iter().zip(1..).map(|(t, position)| cratarr_domain::facts::RefTrack { side: None, disc: 1, position, title: format!("Track {t}"), length_ms: Some(200_000), recording: None }).collect();
        cat.set_reference_tracks(record, "musicbrainz", &list).unwrap();
        cat.set_counting(record, Some("musicbrainz"), false).unwrap();
        let state = || {
            let refs: Vec<String> = cat.references_of(&cratarr_library::ids::record(record)).unwrap().into_iter().map(|(r, _)| r.value).collect();
            (refs, cat.reference_tracks(record).unwrap().len(), cat.record(record).unwrap().unwrap().counting)
        };
        cat.keep_files_names(&[incoming.clone()]).unwrap();
        // VR10, changed by design: a count worked out is never written (`set_counting(.., false)` writes nothing), so none to keep.
        assert_eq!(state(), (vec![mbid(1)], 1, None), "kept: its release and its list");
        cat.keep_files_names(&[naming("Tide Tables", &[1, 2], &mbid(2), 2), incoming]).unwrap();
        assert_eq!(state(), (vec![mbid(2)], 0, None), "a retag lets them go");
    }

    /// R25 (N6): a record not had that a list counted before its album came (Soulseek's search) works its count out against the
    /// files that came: where the list disagrees, none counts until one is chosen; where it agrees, it still counts.
    #[test]
    fn a_count_given_before_the_album_came_goes_where_the_files_disagree() {
        let cat = tracks(4);
        let list = |ids: &[i64]| -> Vec<cratarr_domain::facts::RefTrack> { ids.iter().zip(1..).map(|(t, position)| cratarr_domain::facts::RefTrack { side: None, disc: 1, position, title: format!("Track {t}"), length_ms: Some(200_000), recording: None }).collect() };
        let (odd_group, fits_group) = ("00000000-0000-4000-8000-000000000180", "00000000-0000-4000-8000-000000000181");
        let (odd, fits) = (not_had(&cat, "Lost Tapes", &[("release-group", odd_group)]), not_had(&cat, "Night Walks", &[("release-group", fits_group)]));
        for (record, ids) in [(odd, &[1, 2, 9][..]), (fits, &[3, 4][..])] {
            cat.set_reference_tracks(record, "musicbrainz", &list(ids)).unwrap();
            cat.set_counting(record, Some("musicbrainz"), false).unwrap();
        }
        let first = AlbumCopy { group: Some(odd_group.into()), ..arriving("Lost Tapes", &[1, 2], "Lost Tapes") };
        let second = AlbumCopy { group: Some(fits_group.into()), ..arriving("Night Walks", &[3, 4], "Night Walks") };
        cat.assign_records(&[first, second]).unwrap();
        assert_eq!((record_of(&cat, 1), record_of(&cat, 3)), (Some(odd), Some(fits)));
        // VR10, changed by design: no count is worked out, before the album came or after; the lists stay kept, none chosen.
        assert_eq!(cat.record(odd).unwrap().unwrap().counting, None, "a list of three against two files");
        assert_eq!(cat.record(fits).unwrap().unwrap().counting, None, "a list that agrees counts nothing either");
        assert_eq!(cat.reference_tracks(fits).unwrap().len(), 1, "its list kept");
    }

    /// R28 (N11): a record's names change on a real retag only: a build without the copy that named it (its library parked, an
    /// Incoming copy ranked first meanwhile) leaves them; a retag of that copy shows.
    #[test]
    fn a_copy_missing_for_one_build_keeps_the_records_names() {
        let cat = tracks(2);
        let tracks_of = [(1, "Track 1", 200_000), (2, "Track 2", 200_000)];
        let main = AlbumCopy { rank: 2, ..copy(None, "Glass Harbour", "Tide Tables", &tracks_of) };
        cat.assign_records(std::slice::from_ref(&main)).unwrap();
        let record = record_of(&cat, 1).unwrap();
        let title = || cat.record(record).unwrap().unwrap().title;
        assert_eq!(title(), "Tide Tables");
        let incoming = AlbumCopy { folder: cratarr_domain::ids::FolderKey::of_row(1), rank: 0, ..copy(None, "Glass Harbour", "Tide Tables (WEB)", &tracks_of) };
        cat.keep_files_names(&[incoming]).unwrap();
        assert_eq!(title(), "Tide Tables", "kept through a build without it");
        cat.keep_files_names(&[AlbumCopy { title: "Tide Tables (Remastered)".into(), ..main }]).unwrap();
        assert_eq!(title(), "Tide Tables (Remastered)", "a retag of the copy that counts");
    }

    /// R14 (F6): a had record's title and artist follow its first-ranked copy at each build: a retag shows.
    #[test]
    fn a_records_names_follow_a_retag() {
        let cat = tracks(2);
        cat.assign_records(&[album("Tide Tables", &[1, 2])]).unwrap();
        let record = record_of(&cat, 1).unwrap();
        cat.keep_files_names(&[copy(None, "Glass Harbour", "Tide Tables (Remastered)", &[(1, "Track 1", 200_000), (2, "Track 2", 200_000)])]).unwrap();
        let row = cat.record(record).unwrap().unwrap();
        assert_eq!((row.artist.as_str(), row.title.as_str()), ("Glass Harbour", "Tide Tables (Remastered)"));
    }

    /// C51b (F9): a download placed with its discs in folders of their own (`CD1`, `CD2`) joins the record expected for the
    /// download's folder.
    #[test]
    fn a_multi_disc_download_joins_its_expected_record() {
        let cat = tracks(2);
        let wanted = not_had(&cat, "Quiet Lanes", &[]);
        assert!(cat.expect_record(cratarr_domain::ids::FolderKey::of_row(0), "Orbit Lane/Quiet Lanes (2017)", wanted).unwrap());
        let discs = AlbumCopy { files: vec![(0, "Orbit Lane/Quiet Lanes (2017)/CD1/01.flac".into()), (0, "Orbit Lane/Quiet Lanes (2017)/CD2/01.flac".into())], ..album("Silent Roads", &[1, 2]) };
        cat.assign_records(&[discs]).unwrap();
        assert_eq!((record_of(&cat, 1), record_of(&cat, 2)), (Some(wanted), Some(wanted)));
        assert_eq!(cat.db().query_row("SELECT count(*) FROM expected", [], |r| r.get::<_, i64>(0)).unwrap(), 0, "used up");
    }

    /// C51b (F9): one record is expected in a folder: another's expectation there is refused while the first waits, and the album
    /// that arrives is the first's; the first said again (its last file landed) waits a week from then; one a week unclaimed
    /// waits no more.
    #[test]
    fn two_records_expected_in_one_folder_do_not_swap() {
        let cat = tracks(2);
        let (first, second) = (not_had(&cat, "Quiet Lanes", &[]), not_had(&cat, "Quiet Lanes (Deluxe)", &[]));
        let at = || cat.db().query_row("SELECT at FROM expected", [], |r| r.get::<_, i64>(0)).unwrap();
        assert!(cat.expect_record(cratarr_domain::ids::FolderKey::of_row(0), "Orbit Lane/Quiet Lanes", first).unwrap());
        assert!(!cat.expect_record(cratarr_domain::ids::FolderKey::of_row(0), "Orbit Lane/Quiet Lanes", second).unwrap(), "refused");
        cat.db().execute("UPDATE expected SET at = at - 3 * 86400", []).unwrap();
        let before = at();
        assert!(cat.expect_record(cratarr_domain::ids::FolderKey::of_row(0), "/Orbit Lane/Quiet Lanes/", first).unwrap(), "its own, said again");
        assert!(at() > before);
        cat.assign_records(&[arriving("Silent Roads", &[1, 2], "Orbit Lane/Quiet Lanes")]).unwrap();
        assert_eq!((record_of(&cat, 1), cat.record(second).unwrap().unwrap().had), (Some(first), false));
        assert!(cat.expect_record(cratarr_domain::ids::FolderKey::of_row(0), "Orbit Lane/Undertow", first).unwrap());
        cat.db().execute("UPDATE expected SET at = 0", []).unwrap();
        assert!(cat.expect_record(cratarr_domain::ids::FolderKey::of_row(0), "Orbit Lane/Undertow", second).unwrap(), "one a week unclaimed");
    }

    /// C50: an album whose files name a release a record not had holds is that record; one naming its release group too.
    #[test]
    fn a_wanted_record_gets_its_tracks_by_reference() {
        let cat = tracks(4);
        let (release, group) = ("00000000-0000-4000-8000-000000000005", "00000000-0000-4000-8000-000000000105");
        let (by_release, by_group) = (not_had(&cat, "Late Train OST", &[("release", release)]), not_had(&cat, "Lost Tapes", &[("release-group", group)]));
        let first = AlbumCopy { facts: identity::RecordFacts { release: Some(release.into()), ..album("Late Train", &[1, 2]).facts }, ..arriving("Late Train", &[1, 2], "Late Train") };
        let second = AlbumCopy { group: Some(group.into()), ..arriving("Lost Tapes (Remaster)", &[3, 4], "Lost Tapes") };
        cat.assign_records(&[first, second]).unwrap();
        assert_eq!((record_of(&cat, 1), record_of(&cat, 3)), (Some(by_release), Some(by_group)));
    }

    /// C50: an album named as a record not had, whose kept tracklist agrees with its files, is that record; of the same names
    /// with a list that does not agree, a record of its own.
    #[test]
    fn a_wanted_record_gets_its_tracks_by_tracklist() {
        let cat = tracks(4);
        let list = |titles: &[&str]| -> Vec<cratarr_domain::facts::RefTrack> { titles.iter().zip(1..).map(|(t, position)| cratarr_domain::facts::RefTrack { side: None, disc: 1, position, title: t.to_string(), length_ms: Some(200_000), recording: None }).collect() };
        let agreeing = not_had(&cat, "Tide Tables", &[]);
        cat.set_reference_tracks(agreeing, "discogs", &list(&["Track 1", "Track 2"])).unwrap();
        let other = not_had(&cat, "Ferry Lights", &[]);
        cat.set_reference_tracks(other, "musicbrainz", &list(&["Track 3", "Track 4 (Remastered)"])).unwrap();
        cat.assign_records(&[arriving("Tide Tables", &[1, 2], "Tide Tables"), arriving("Ferry Lights", &[3, 4], "Ferry Lights")]).unwrap();
        assert_eq!(record_of(&cat, 1), Some(agreeing));
        assert_ne!(record_of(&cat, 3), Some(other), "its list does not agree: a name alone joins nothing");
        assert!(record_of(&cat, 3).is_some());
    }

    /// C50: a retired record is never joined: expected in a folder and holding the release the album names, still the album
    /// that arrives makes a record of its own (under OQ16 the retired record stays its group's record not had).
    #[test]
    fn a_retired_record_is_not_joined() {
        let cat = tracks(2);
        let release = "00000000-0000-4000-8000-000000000006";
        let gone = not_had(&cat, "Partial Shore", &[("release-group", "00000000-0000-4000-8000-000000000106")]);
        cat.db().execute("UPDATE records SET retired_at = 5 WHERE id = ?1", [gone]).unwrap();
        cat.expect_record(cratarr_domain::ids::FolderKey::of_row(0), "Partial Shore", gone).unwrap();
        let back = AlbumCopy { group: Some("00000000-0000-4000-8000-000000000106".into()), facts: identity::RecordFacts { release: Some(release.into()), ..album("Partial Shore", &[1, 2]).facts }, ..arriving("Partial Shore", &[1, 2], "Partial Shore") };
        cat.assign_records(&[back]).unwrap();
        let record = record_of(&cat, 1).unwrap();
        assert_ne!(record, gone);
        assert!(cat.record(gone).unwrap().unwrap().retired_at.is_some(), "still retired");
    }

    /// Only a record tracks left retires for having none: one that never had any is one not had, whatever else a pass moves.
    #[test]
    fn a_record_that_never_had_tracks_is_not_retired() {
        let cat = tracks(4);
        cat.db().execute("INSERT INTO records (born, title) VALUES (1, 'Wanted')", []).unwrap();
        let wanted = cat.db().last_insert_rowid();
        cat.assign_records(&[album("Half", &[1, 2])]).unwrap();
        cat.assign_records(&[album("Half", &[1, 2, 3, 4])]).unwrap();
        assert!(!record_retired(&cat, wanted));
    }

    /// Gone before its last track moved on, a record stays gone from when it went.
    #[test]
    fn a_retired_record_keeps_its_date_when_a_returned_track_moves_on() {
        let cat = tracks(3);
        cat.assign_records(&[album("Single", &[1])]).unwrap();
        let old = record_of(&cat, 1).unwrap();
        retire(&cat, &[1]);
        cat.assign_records(&[]).unwrap();
        cat.db().execute("UPDATE records SET retired_at = 5 WHERE id = ?1", [old]).unwrap();
        come_back(&cat, &[1]);
        cat.assign_records(&[album("Best Of", &[1, 2, 3])]).unwrap();
        assert_ne!(record_of(&cat, 1), Some(old));
        let at: i64 = cat.db().query_row("SELECT retired_at FROM records WHERE id = ?1", [old], |r| r.get(0)).unwrap();
        assert_eq!(at, 5);
    }

    /// RF4 (the review of runs 11 and 12, RB4): a record every track of which moves on to another record's album (the same file rows,
    /// retagged) retires keeping where their files lay, gone when they moved on: what `went_of` reads for it. A record living on
    /// keeps nothing of the kind.
    #[test]
    fn a_record_whose_tracks_moved_on_keeps_where_they_lay() {
        let cat = tracks(5);
        let lying = |title: &str, dir: &str, ids: &[i64]| AlbumCopy { files: ids.iter().map(|t| (1, format!("{dir}/{t:02}.flac"))).collect(), folder: cratarr_domain::ids::FolderKey::of_row(1), ..album(title, ids) };
        cat.assign_records(&[lying("First", "First", &[1, 2]), lying("Second", "Second", &[3, 4, 5])]).unwrap();
        let (first, second) = (record_of(&cat, 1).unwrap(), record_of(&cat, 3).unwrap());
        // Retagged: First's files, where they lie, are of Second's album now.
        let mut retagged = lying("Second", "Second", &[3, 4, 5, 1, 2]);
        retagged.files[3..].clone_from_slice(&[(1, "First/01.flac".to_string()), (1, "First/02.flac".to_string())]);
        cat.assign_records(&[retagged]).unwrap();
        assert_eq!((record_of(&cat, 1), record_of(&cat, 2)), (Some(second), Some(second)), "its tracks moved on");
        assert!(record_retired(&cat, first) && !record_retired(&cat, second));
        let at: i64 = cat.db().query_row("SELECT retired_at FROM records WHERE id = ?1", [first], |r| r.get(0)).unwrap();
        let went = cat.went_of(&[first, second]).unwrap();
        assert_eq!(went.get(&first).cloned(), Some(vec![records::Went { folder: cratarr_domain::ids::FolderKey::of_row(1), came: None, gone: Some(at), trashed: None }]), "where they lay, gone as they moved on");
        assert!(!went.contains_key(&second), "a record living on: nothing kept");
    }

    /// `tracks.record` is for life but for this: a track whose only file went to another record's album.
    #[test]
    fn a_track_moves_when_its_only_file_sits_in_another_records_album() {
        let cat = tracks(6);
        cat.assign_records(&[album("First", &[1, 2, 3]), album("Second", &[4, 5, 6])]).unwrap();
        let (first, second) = (record_of(&cat, 1), record_of(&cat, 4));
        assert_ne!(first, second);
        assert_eq!(cat.assign_records(&[album("First", &[1, 2]), album("Second", &[4, 5, 6, 3])]).unwrap(), 1);
        assert_eq!(record_of(&cat, 3), second);
        let number: i64 = cat.db().query_row("SELECT number FROM tracks WHERE id = 3", [], |r| r.get(0)).unwrap();
        assert_eq!(number, 4, "its place is in that record now");
        assert!(!record_retired(&cat, first.unwrap()), "two tracks are left in it");
    }

    /// A shared track has a copy's file in its own record's album: one file elsewhere does not take it away.
    #[test]
    fn a_track_with_a_file_in_its_own_album_stays_with_its_record() {
        let cat = tracks(6);
        cat.assign_records(&[album("First", &[1, 2, 3]), album("Second", &[4, 5, 6])]).unwrap();
        let first = record_of(&cat, 1);
        file_of_track(&cat, "First/03.flac", 3);
        file_of_track(&cat, "Second/03.flac", 3);
        assert_eq!(cat.assign_records(&[album("First", &[1, 2, 3]), album("Second", &[4, 5, 6, 3])]).unwrap(), 0);
        assert_eq!(record_of(&cat, 3), first);
    }

    /// Shared tracks cannot move, so an album of them with no vote must settle all the same, or a record is born for it at
    /// every build.
    #[test]
    fn an_album_of_shared_tracks_settles_once() {
        let cat = tracks(6);
        cat.assign_records(&[album("First", &[1, 2]), album("Second", &[3, 4])]).unwrap();
        for track in [1, 2, 3, 4] {
            file_of_track(&cat, &format!("Elsewhere/{track}.flac"), track);
            file_of_track(&cat, &format!("Together/{track}.flac"), track);
        }
        let made = records_made(&cat);
        let half_new = album("Half new", &[1, 2, 5, 6]);
        assert_eq!(cat.assign_records(&[half_new.clone()]).unwrap(), 2);
        assert_eq!(records_made(&cat), made + 1);
        assert_eq!(record_of(&cat, 5), record_of(&cat, 6));
        assert_eq!(cat.assign_records(&[half_new]).unwrap(), 0);
        assert_eq!(records_made(&cat), made + 1, "born once");
        assert_eq!(cat.assign_records(&[album("Mixed", &[1, 3])]).unwrap(), 0);
        assert_eq!(records_made(&cat), made + 1, "nothing here to give a record to");
    }

    /// What a few folders' albums settle alone is what their tracks say. Nothing moves there, nothing is born, and a vote
    /// counts as it does in a whole pass.
    #[test]
    fn a_join_gives_only_what_a_vote_says() {
        let cat = tracks(9);
        cat.assign_records(&[album("Grown", &[1, 2]), album("Other", &[3, 4, 5])]).unwrap();
        let made = records_made(&cat);
        assert_eq!(cat.join_records(&[album("Grown", &[1, 2, 6])]).unwrap(), 1);
        assert_eq!(record_of(&cat, 6), record_of(&cat, 1));
        assert_eq!(cat.join_records(&[album("New", &[7, 8])]).unwrap(), 0, "no vote: nothing given");
        assert_eq!(cat.join_records(&[album("Other", &[3, 9, 7, 8])]).unwrap(), 0, "one of four is no vote");
        assert_eq!(record_of(&cat, 9), None);
        assert_eq!(cat.join_records(&[album("Other", &[1, 3, 4, 5])]).unwrap(), 0, "a stray stays for the whole pass");
        assert_ne!(record_of(&cat, 1), record_of(&cat, 3));
        assert_eq!(records_made(&cat), made);
    }

    /// A record of three tracks, on these ids.
    fn three(ids: [i64; 3]) -> AlbumCopy {
        copy(None, "A", "Three", &[(ids[0], "One", 200_000), (ids[1], "Two", 200_000), (ids[2], "Three", 200_000)])
    }

    /// `a` with a file of each track in `dir`, as `identify` leaves them.
    fn lying_in(cat: &Catalogue, dir: &str, mut a: AlbumCopy) -> AlbumCopy {
        a.files = a.tracks.iter().map(|(t, _, _)| (0, format!("{dir}/{t}.flac"))).collect();
        for ((track, _, _), (_, rel)) in a.tracks.iter().zip(&a.files) {
            file_of_track(cat, rel, *track);
        }
        a
    }

    /// `a` as a pass after the take lists it: its files where they lay, each on the track it holds now.
    fn as_it_stands(cat: &Catalogue, a: &AlbumCopy) -> AlbumCopy {
        let mut now = a.clone();
        for (place, (track, _, _)) in now.files.iter().zip(&mut now.tracks) {
            *track = cat.track_of(cratarr_domain::ids::FolderKey::of_row(place.0), &place.1).unwrap();
        }
        now
    }

    /// Two copies of record `three`, on tracks 1, 2 and 3, the second taken from tracks 4, 5 and 6: the copies, and the record.
    fn two_copies(cat: &Catalogue) -> (AlbumCopy, AlbumCopy, i64) {
        let kept = lying_in(cat, "Kept", three([1, 2, 3]));
        cat.assign_records(std::slice::from_ref(&kept)).unwrap();
        let second = lying_in(cat, "Second", three([4, 5, 6]));
        cat.assign_records(&[kept.clone(), second.clone()]).unwrap();
        let second = as_it_stands(cat, &second);
        (kept, second, record_of(cat, 1).unwrap())
    }

    #[test]
    fn a_second_copy_takes_the_records_tracks() {
        let cat = tracks(6);
        let (kept, second, record) = two_copies(&cat);
        assert_eq!(second.tracks.iter().map(|t| t.0).collect::<Vec<_>>(), [1, 2, 3], "place by place");
        assert_eq!((1..=3).map(|t| cat.files_of(cratarr_domain::ids::TrackId::from_raw(t)).len()).collect::<Vec<_>>(), [2, 2, 2], "each track a file in each copy");
        assert_eq!(cat.moved_tracks().unwrap(), HashMap::from([(4, 1), (5, 2), (6, 3)]));
        assert_eq!(cat.tracks_to_follow().unwrap().len(), 3, "what names them is to follow");
        assert!((4..=6).all(|t| retired(&cat, t) && record_of(&cat, t).is_none()), "gone, its row kept, no track of any record");
        assert_eq!(record_of(&cat, 1), Some(record));
        assert_eq!(records_made(&cat), 1);
        assert!(!cat.records_unsettled());
        assert_eq!(cat.assign_records(&[kept, second]).unwrap(), 0, "settled");
    }

    /// Both new at once: the first album met is the record, and the other takes its tracks, whichever folder it lies in.
    #[test]
    fn two_new_copies_are_one_record_on_one_set_of_tracks() {
        let cat = tracks(6);
        let (a, b) = (lying_in(&cat, "A", three([1, 2, 3])), lying_in(&cat, "B", three([4, 5, 6])));
        cat.assign_records(&[a, b]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "B/5.flac"), Some(2));
        assert_eq!(records_made(&cat), 1);
        assert_eq!(cat.tracks_to_follow().unwrap().len(), 3);
    }

    /// A third copy takes what the second took, and an id two takes old still leads to the track that stands.
    #[test]
    fn a_line_of_takes_ends_at_the_track_that_stands() {
        let cat = tracks(9);
        let (kept, second, _) = two_copies(&cat);
        let third = lying_in(&cat, "Third", three([7, 8, 9]));
        cat.assign_records(&[kept, second, third]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Third/8.flac"), Some(2));
        let moved = cat.moved_tracks().unwrap();
        assert_eq!((moved[&5], moved[&8]), (2, 2));
        let held = Held::read(&cat.db()).unwrap();
        let mut take = Take::default();
        take.pair(&held, 99, 4, 5);
        take.pair(&held, 99, 5, 6);
        assert_eq!((take.now(4), take.now(5)), (6, 6), "in one pass, read through to the end");
    }

    /// A track that took others can be taken itself, by an older track of the record: `track_moved` holds the end of the line,
    /// so what names an id two takes old finds a track, and it stays marked as what it was.
    #[test]
    fn an_id_taken_twice_leads_to_the_track_that_stands() {
        let cat = tracks(9);
        let kept = lying_in(&cat, "Kept", three([4, 5, 6]));
        cat.assign_records(std::slice::from_ref(&kept)).unwrap();
        let record = record_of(&cat, 4).unwrap();
        let second = lying_in(&cat, "Second", three([7, 8, 9]));
        cat.assign_records(&[kept.clone(), second.clone()]).unwrap();
        let followed = cat.tracks_to_follow().unwrap();
        cat.tracks_followed(&followed).unwrap();
        cat.db().execute("UPDATE tracks SET record = ?1 WHERE id IN (1, 2, 3)", [record]).unwrap();
        let older = lying_in(&cat, "Older", three([1, 2, 3]));
        cat.assign_records(&[kept, as_it_stands(&cat, &second), older]).unwrap();
        let moved = cat.moved_tracks().unwrap();
        assert_eq!((moved[&4], moved[&7]), (1, 1), "the end of the line, for the id two takes old too");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Second/7.flac"), Some(1));
        let waiting = cat.tracks_to_follow().unwrap();
        assert!(waiting.contains(&(4, 1)) && !waiting.iter().any(|(old, _)| *old == 7), "what named 7 moved to 4 already, and goes on with 4");
    }

    /// N1: an id that comes back and is taken has what it held. AudioMuse's row moves where the track that stays has none, and
    /// that track's own stands; the built-in source's link names one file a track, and goes.
    #[test]
    fn what_a_taken_track_held_goes_with_it() {
        let cat = tracks(6);
        let row = |track: i64, energy: f64| AudioMuseRow { track, energy: Some(energy), ..Default::default() };
        cat.replace_audiomuse(&[row(2, 0.2), row(4, 0.4), row(5, 0.5)]).unwrap();
        let link = "INSERT INTO source_ids (source, track_id, library, folder, rel, seen) VALUES (?1, ?2, 'l', 0, ?3, 1)";
        cat.db().execute(link, params!["cratarr", "tr-4", "Second/4.flac"]).unwrap();
        cat.db().execute(link, params!["jf", "j-4", "Second/4.flac"]).unwrap();
        two_copies(&cat);
        assert_eq!(cat.audiomuse_of(cratarr_domain::ids::TrackId::from_raw(1)).and_then(|r| r.energy), Some(0.4), "the track that stays had none");
        assert_eq!(cat.audiomuse_of(cratarr_domain::ids::TrackId::from_raw(2)).and_then(|r| r.energy), Some(0.2), "its own stands");
        assert!(cat.audiomuse_of(cratarr_domain::ids::TrackId::from_raw(4)).is_none() && cat.audiomuse_of(cratarr_domain::ids::TrackId::from_raw(5)).is_none());
        let links: Vec<String> = cat.db().prepare("SELECT track_id FROM source_ids").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(links, ["j-4"], "another server's item is a file, and stands");
    }

    /// A gone or trashed file of the id that goes comes along: back, it must not be a track of its own.
    #[test]
    fn every_file_of_a_taken_track_goes_to_the_track_that_stays() {
        let cat = tracks(6);
        file_of_track(&cat, "Second/old name.flac", 4);
        cat.db().execute("UPDATE files SET gone_at = 1 WHERE rel = 'Second/old name.flac'", []).unwrap();
        two_copies(&cat);
        let held: i64 = cat.db().query_row("SELECT track FROM files WHERE rel = 'Second/old name.flac'", [], |r| r.get(0)).unwrap();
        assert_eq!(held, 1);
    }

    fn two_folders_on_disk(name: &str) -> (PathBuf, PathBuf, Catalogue, i64, i64) {
        let (a, b) = (music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let rel = "A - B (2020)/01 One.mp3";
        let (stays, goes) = (cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), rel).unwrap(), cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), rel).unwrap());
        let album = |folder: i64, track: i64| AlbumCopy { files: vec![(folder, rel.to_string())], ..copy(None, "A", name, &[(track, "One", 200_000)]) };
        cat.assign_records(&[album(0, stays), album(1, goes)]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), rel), Some(stays), "taken");
        (a, b, cat, stays, goes)
    }

    /// N2: what fits what the taken id was gets an id of its own. Handed the old one, it would split the record again.
    #[test]
    fn a_taken_id_never_comes_back() {
        let (a, b, cat, stays, goes) = two_folders_on_disk("no-return");
        std::fs::create_dir_all(a.join("Later")).unwrap();
        std::fs::write(a.join("Later/01 One.mp3"), b"its name and its length").unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let later = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Later/01 One.mp3").unwrap();
        assert!(later != goes && later != stays, "{later}");
        assert!(retired(&cat, goes), "it stays gone");
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }

    /// CR4: an Undo from before the take names the id that went, by a file's place or a hand-over. Either lands on the
    /// record's track, or the record is two sets of tracks again.
    #[test]
    fn undo_from_before_the_move_keeps_the_record() {
        let (a, b, cat, stays, goes) = two_folders_on_disk("undo");
        let rel = "A - B (2020)/01 One.mp3";
        cat.set_tracks(&[((1, rel.to_string()), Some(goes))]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), rel), Some(stays), "a Replace's Undo");
        cat.set_tracks(&[((1, rel.to_string()), None)]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), rel), None, "letting go still lets go");
        cat.set_tracks(&[((1, rel.to_string()), Some(stays))]).unwrap();

        let back = b.join("A - B (2020)/01 Back.mp3");
        std::fs::write(&back, b"the file it was").unwrap();
        cat.hand_over(&back, &b.join(rel), goes).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 Back.mp3"), Some(stays), "a better copy's Undo");
        assert!(retired(&cat, goes), "it stays gone");
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }

    /// A queue, a crate or an export can name an id long after it went: it plays what took it.
    #[test]
    fn a_taken_id_still_stands_for_its_track() {
        let (a, b, cat, stays, goes) = two_folders_on_disk("named");
        let own = crate::source::CRATARR;
        assert_eq!(cat.track_of_source(own, &cratarr_rules::ids::song(goes)), Some(cratarr_domain::ids::TrackId::from_raw(stays)));
        let files = cat.files_of_sources(&[(own, cratarr_rules::ids::song(goes).as_str())]);
        assert_eq!((files[0].0, files[0].1.len()), (stays, 2), "both copies to choose from");
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }

    /// The followed mark: a stop between the user data's move and the mark goes over it again, and one taken further since
    /// waits for its own turn.
    #[test]
    fn what_was_followed_is_not_followed_again() {
        let cat = tracks(6);
        two_copies(&cat);
        let moved = cat.tracks_to_follow().unwrap();
        assert_eq!(moved.len(), 3);
        cat.tracks_followed(&moved[..1]).unwrap();
        assert_eq!(cat.tracks_to_follow().unwrap().len(), 2);
        cat.tracks_followed(&moved).unwrap();
        assert!(cat.tracks_to_follow().unwrap().is_empty());
        assert_eq!(cat.moved_tracks().unwrap().len(), 3, "kept for good");
    }

    /// N3: a file replaced outside Cratarr in one copy has a fresh id, and without this the record lists a track more.
    #[test]
    fn a_fresh_file_in_a_copy_takes_its_track() {
        let cat = tracks(7);
        let (kept, second, _) = two_copies(&cat);
        let replaced = second.files[2].1.clone();
        cat.db().execute("UPDATE files SET track = 7 WHERE rel = ?1", [&replaced]).unwrap();
        let now = as_it_stands(&cat, &second);
        assert_eq!(cat.assign_records(&[kept, now]).unwrap(), 1);
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &replaced), Some(3));
        assert_eq!(cat.moved_tracks().unwrap()[&7], 3, "the fresh id goes, not the one that has the plays");
        assert!(retired(&cat, 7));
    }

    /// The same where it joined by its album's vote first: both hold the record, and the older id stays.
    #[test]
    fn a_fresh_file_that_joined_the_record_still_takes_its_track() {
        let cat = tracks(7);
        let (kept, second, record) = two_copies(&cat);
        let replaced = second.files[2].1.clone();
        cat.db().execute("UPDATE files SET track = 7 WHERE rel = ?1", [&replaced]).unwrap();
        cat.db().execute("UPDATE tracks SET record = ?1 WHERE id = 7", [record]).unwrap();
        let now = as_it_stands(&cat, &second);
        cat.assign_records(&[now, kept]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &replaced), Some(3), "first on the tie, the fresh file does not win");
        assert_eq!(record_of(&cat, 7), None, "no track of the record now, or it counts as one: a track back would need a vote more");
    }

    /// A fresh file with no number sorts last, so its album is not the same tracks place by place: its name and length say.
    #[test]
    fn a_fresh_file_takes_its_track_whatever_its_place() {
        let cat = tracks(7);
        let (kept, second, _) = two_copies(&cat);
        cat.db().execute("UPDATE files SET track = 7 WHERE rel = ?1", [&second.files[1].1]).unwrap();
        let mut now = copy(None, "A", "Three", &[(1, "One", 200_000), (3, "Three", 200_000), (7, "Two", 200_000)]);
        now.files = vec![second.files[0].clone(), second.files[2].clone(), second.files[1].clone()];
        cat.assign_records(&[kept, now.clone()]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &second.files[1].1), Some(2));
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &second.files[0].1), Some(1), "the rest stay: it is still a copy");
    }

    /// A file of another record's track lying in a copy, where its name fits: that track has its own album, and a take would
    /// take its file there along, for good.
    #[test]
    fn a_track_of_another_record_is_not_taken_by_its_name() {
        let cat = tracks(7);
        let (kept, second, _) = two_copies(&cat);
        let other = lying_in(&cat, "Other", album("Other", &[7]));
        cat.assign_records(&[kept.clone(), second.clone(), other.clone()]).unwrap();
        let elsewhere = record_of(&cat, 7);
        cat.db().execute("UPDATE files SET track = 7 WHERE rel = ?1", [&second.files[2].1]).unwrap();
        let now = as_it_stands(&cat, &second);
        cat.assign_records(&[kept, now, other]).unwrap();
        assert!(!cat.moved_tracks().unwrap().contains_key(&7));
        assert_eq!((record_of(&cat, 7), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Other/7.flac")), (elsewhere, Some(7)));
    }

    /// Two fresh files that fit one track is a guess: neither takes it.
    #[test]
    fn a_fresh_file_that_could_be_two_takes_nothing() {
        let cat = tracks(9);
        let (kept, second, record) = two_copies(&cat);
        cat.db().execute("UPDATE tracks SET record = ?1 WHERE id IN (7, 8)", [record]).unwrap();
        cat.db().execute("UPDATE files SET track = 7 WHERE rel = ?1", [&second.files[1].1]).unwrap();
        cat.db().execute("UPDATE files SET track = 8 WHERE rel = ?1", [&second.files[2].1]).unwrap();
        let mut now = copy(None, "A", "Elsewhere", &[(1, "One", 200_000), (7, "Two", 200_000), (8, "Two", 200_000)]);
        now.files = second.files.clone();
        cat.assign_records(&[kept, now]).unwrap();
        assert!(!cat.moved_tracks().unwrap().contains_key(&7));
    }

    /// Q8, the owner: a track added to one of two copies splits them, as a deluxe edition is its own record, and the copy with
    /// more tracks keeps the record, its id and what points at it. Their tracks are shared by now, so the one that leaves
    /// takes tracks of its own: nothing moves but its files.
    #[test]
    fn a_track_added_to_one_of_two_copies_splits_them() {
        let cat = tracks(7);
        let (_, second, record) = two_copies(&cat);
        let grown = AlbumCopy { files: vec![(0, "Kept/1.flac".into()), (0, "Kept/2.flac".into()), (0, "Kept/3.flac".into()), (0, "Kept/7.flac".into())], ..copy(None, "A", "Three", &[(1, "One", 200_000), (2, "Two", 200_000), (3, "Three", 200_000), (7, "Four", 200_000)]) };
        file_of_track(&cat, "Kept/7.flac", 7);
        let moved = cat.moved_tracks().unwrap();
        // Larger or first, the order of the albums says nothing.
        cat.assign_records(&[second.clone(), grown.clone()]).unwrap();
        assert!((1..=3).chain([7]).all(|t| record_of(&cat, t) == Some(record)), "the copy with more tracks keeps the record");
        assert!((1..=3).all(|t| cat.files_of(cratarr_domain::ids::TrackId::from_raw(t)).len() == 1), "and the tracks, on its files alone");
        let left = as_it_stands(&cat, &second);
        let ids: Vec<i64> = left.tracks.iter().map(|t| t.0).collect();
        assert!(ids.iter().all(|t| *t > 7), "tracks of its own: {ids:?}");
        let other = record_of(&cat, ids[0]).unwrap();
        assert_ne!(other, record);
        assert!(ids.iter().all(|t| record_of(&cat, *t) == Some(other)));
        assert_eq!(cat.moved_tracks().unwrap(), moved, "nothing to follow: what points at the record stays");
        let born = |t: i64| cat.db().query_row("SELECT born FROM tracks WHERE id = ?1", [t], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(born(ids[0]), born(1), "as old as the file: it is no new music");
        assert_eq!(cat.assign_records(&[left, grown]).unwrap(), 0, "settled");
    }

    /// MTC-8: a record two untagged folders were glued into parts once each folder is an album of its own: the folder with more
    /// tracks keeps the record and its id, the other is a record with the next number never used, and every track keeps its
    /// id, so what names a track (plays, hearts, playlist lines) follows it. Red first: as one record's two copies.
    #[test]
    fn a_record_glued_from_two_folders_parts_and_the_larger_keeps_it() {
        let cat = tracks(5);
        let files = |a: &mut AlbumCopy, rels: &[&str]| {
            a.files = rels.iter().map(|r| (0, r.to_string())).collect();
        };
        let all = [(1, "Intro", 69_000), (2, "Scene", 200_000), (3, "Danseuses", 218_000), (4, "Voiles", 240_000), (5, "Brouillards", 180_000)];
        let mut glued = copy(None, "[Unknown Artist]", "[Unknown Album]", &all);
        let rels = ["Lagero/01.mp3", "Lagero/02.mp3", "Debussy/CD 1/01.flac", "Debussy/CD 1/02.flac", "Debussy/CD 2/01.flac"];
        files(&mut glued, &rels);
        for (rel, t) in rels.iter().zip(1..) {
            file_of_track(&cat, rel, t);
        }
        cat.assign_records(std::slice::from_ref(&glued)).unwrap();
        let record = record_of(&cat, 1).unwrap();
        assert!((1..=5).all(|t| record_of(&cat, t) == Some(record)), "glued: one record");
        let moved = cat.moved_tracks().unwrap();
        let mut lagero = copy(None, "[Unknown Artist]", "[Unknown Album]", &all[..2]);
        files(&mut lagero, &rels[..2]);
        let mut debussy = copy(None, "[Unknown Artist]", "[Unknown Album]", &all[2..]);
        files(&mut debussy, &rels[2..]);
        cat.assign_records(&[lagero.clone(), debussy.clone()]).unwrap();
        assert!((3..=5).all(|t| record_of(&cat, t) == Some(record)), "the folder with more tracks keeps the record");
        let other = record_of(&cat, 1).unwrap();
        assert!(other > record && record_of(&cat, 2) == Some(other), "the other a record of its own, a number never used");
        assert!((1..=5).all(|t| cat.files_of(cratarr_domain::ids::TrackId::from_raw(t)).len() == 1), "every track on its own file");
        assert_eq!(cat.moved_tracks().unwrap(), moved, "no track moved: each keeps its id");
        assert_eq!(cat.assign_records(&[lagero, debussy]).unwrap(), 0, "settled");
    }

    /// On an equal count the first album keeps it, as built, and only what the other shares with it lets go.
    #[test]
    fn of_two_copies_as_long_the_first_keeps_the_record() {
        let cat = tracks(9);
        let (kept, second, record) = two_copies(&cat);
        cat.db().execute("UPDATE files SET track = 7 WHERE rel = ?1", [&kept.files[2].1]).unwrap();
        cat.db().execute("UPDATE files SET track = 8 WHERE rel = ?1", [&second.files[2].1]).unwrap();
        let mut a = copy(None, "A", "Three", &[(1, "One", 200_000), (2, "Two", 200_000), (7, "Other", 200_000)]);
        a.files = kept.files.clone();
        let mut b = copy(None, "A", "Three", &[(1, "One", 200_000), (2, "Two", 200_000), (8, "Else", 200_000)]);
        b.files = second.files.clone();
        cat.assign_records(&[a, b.clone()]).unwrap();
        assert_eq!(record_of(&cat, 7), Some(record));
        let left = as_it_stands(&cat, &b);
        assert_ne!(left.tracks[0].0, 1);
        assert_eq!(left.tracks[2].0, 8, "its own track stays its own");
        assert_ne!(record_of(&cat, 8), Some(record), "and goes with it");
    }

    /// Where the other copy gained more than it held it has no majority, and something else holds the record, so the rule
    /// stands (m5): the record stays with the copy that is still it, though that is the smaller. This is where Q8 and m5 meet.
    #[test]
    fn a_copy_that_gained_more_than_it_held_leaves_the_record_to_the_other() {
        let cat = tracks(14);
        let (kept, second, record) = two_copies(&cat);
        for t in 7..=14 {
            file_of_track(&cat, &format!("Kept/{t}.flac"), t);
        }
        let list: Vec<(i64, String)> = (7..=14).map(|t| (t, format!("New {t}"))).collect();
        let names = [(1, "One".to_string()), (2, "Two".to_string()), (3, "Three".to_string())];
        let all: Vec<(i64, &str, i64)> = names.iter().chain(&list).map(|(t, n)| (*t, n.as_str(), 200_000)).collect();
        let mut grown = copy(None, "A", "Three", &all);
        grown.files = kept.files.iter().cloned().chain((7..=14).map(|t| (0, format!("Kept/{t}.flac")))).collect();
        cat.assign_records(&[grown.clone(), second.clone()]).unwrap();
        assert!((1..=3).all(|t| record_of(&cat, t) == Some(record)));
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &second.files[0].1), Some(1), "the copy that is still the record");
        let now = as_it_stands(&cat, &grown);
        let new = record_of(&cat, 14).unwrap();
        assert_ne!(new, record);
        assert!(now.tracks.iter().all(|(t, _, _)| record_of(&cat, *t) == Some(new)), "all of it, or three files would never be listed");
        assert_eq!(cat.assign_records(&[now, second]).unwrap(), 0, "settled");
    }

    /// A copy leaving a record goes to the record it is the same as, if there is one, without touching what stays.
    #[test]
    fn a_copy_that_leaves_takes_the_tracks_of_the_record_it_is_the_same_as() {
        let cat = tracks(10);
        let (kept, second, record) = two_copies(&cat);
        let grown = AlbumCopy { files: kept.files.iter().cloned().chain([(0, "Kept/7.flac".to_string())]).collect(), ..copy(None, "A", "Three", &[(1, "One", 200_000), (2, "Two", 200_000), (3, "Three", 200_000), (7, "Four", 200_000)]) };
        file_of_track(&cat, "Kept/7.flac", 7);
        let other = lying_in(&cat, "Other", copy(Some("r"), "A", "Three", &[(8, "One", 200_000), (9, "Two", 200_000), (10, "Three", 200_000)]));
        cat.assign_records(&[other.clone()]).unwrap();
        let elsewhere = record_of(&cat, 8);
        assert_ne!(elsewhere, Some(record));
        cat.assign_records(&[other, grown, second.clone()]).unwrap();
        assert_eq!(as_it_stands(&cat, &second).tracks.iter().map(|t| t.0).collect::<Vec<_>>(), [8, 9, 10]);
        assert_eq!(cat.files_of(cratarr_domain::ids::TrackId::from_raw(1)).len(), 1);
        assert!(!retired(&cat, 1), "the track that stays with its record is not taken");
    }

    /// A file gone a while is no copy lacking a track: a mount that blinks must not split a record, nor give a copy new ids.
    /// Gone for good a day later, what is left is not the same tracks, and leaves.
    #[test]
    fn a_file_gone_a_while_splits_nothing() {
        let cat = tracks(6);
        let (kept, second, record) = two_copies(&cat);
        let rel = second.files[2].1.clone();
        cat.db().execute("UPDATE files SET gone_at = 1 WHERE rel = ?1", [&rel]).unwrap();
        let lacking = AlbumCopy { files: second.files[..2].to_vec(), ..copy(None, "A", "Three", &[(1, "One", 200_000), (2, "Two", 200_000)]) };
        assert_eq!(cat.assign_records(&[kept.clone(), lacking.clone()]).unwrap(), 0);
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &second.files[0].1), Some(1));
        cat.db().execute("DELETE FROM files WHERE rel = ?1", [&rel]).unwrap();
        cat.assign_records(&[kept, lacking.clone()]).unwrap();
        let left = as_it_stands(&cat, &lacking);
        assert_ne!(left.tracks[0].0, 1);
        assert_ne!(record_of(&cat, left.tracks[0].0), Some(record));
        assert_eq!(cat.files_of(cratarr_domain::ids::TrackId::from_raw(3)).len(), 1);
    }

    /// `three` as a copy lacking the tracks after the first `n`, its files those of `a`.
    fn the_first(n: usize, a: &AlbumCopy) -> AlbumCopy {
        let names = [(1, "One", 200_000), (2, "Two", 200_000), (3, "Three", 200_000)];
        AlbumCopy { files: a.files[..n].to_vec(), ..copy(None, "A", "Three", &names[..n]) }
    }

    /// A file that cannot be read is no gone file, and nothing reads it again until it changes. A tagger writing as a pass reads,
    /// or a mount dropped during a read, must not split a record: its copy lacks it for now, however long.
    #[test]
    fn a_file_not_read_splits_nothing() {
        let cat = tracks(6);
        let (kept, second, _) = two_copies(&cat);
        cat.db().execute("UPDATE files SET state = ?2 WHERE rel = ?1", params![second.files[2].1, FAILED]).unwrap();
        assert_eq!(cat.assign_records(&[kept, the_first(2, &second)]).unwrap(), 0);
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &second.files[0].1), Some(1));
    }

    /// A disc gone whole leaves no file of the album in its folder, so the album's other folder has to say where it lay.
    #[test]
    fn a_disc_gone_a_while_splits_nothing() {
        let cat = tracks(6);
        let kept = lying_in(&cat, "Kept", three([1, 2, 3]));
        cat.assign_records(std::slice::from_ref(&kept)).unwrap();
        let mut second = three([4, 5, 6]);
        second.files = [(4, "Second/CD1/4.flac"), (5, "Second/CD1/5.flac"), (6, "Second/CD2/6.flac")].map(|(t, rel)| {
            file_of_track(&cat, rel, t);
            (0, rel.to_string())
        }).to_vec();
        cat.assign_records(&[kept.clone(), second.clone()]).unwrap();
        cat.db().execute("UPDATE files SET gone_at = 1 WHERE rel = 'Second/CD2/6.flac'", []).unwrap();
        assert_eq!(cat.assign_records(&[kept, the_first(2, &second)]).unwrap(), 0);
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Second/CD1/4.flac"), Some(1));
    }

    /// Each lacks what the other has, for now: that is no reason for one to leave.
    #[test]
    fn two_copies_each_lacking_a_file_for_now_stay_one() {
        let cat = tracks(6);
        let (kept, second, _) = two_copies(&cat);
        for rel in [&kept.files[2].1, &second.files[1].1] {
            cat.db().execute("UPDATE files SET gone_at = 1 WHERE rel = ?1", [rel]).unwrap();
        }
        let names = [(1, "One", 200_000), (3, "Three", 200_000)];
        let other = AlbumCopy { files: vec![second.files[0].clone(), second.files[2].clone()], ..copy(None, "A", "Three", &names) };
        assert_eq!(cat.assign_records(&[the_first(2, &kept), other]).unwrap(), 0);
    }

    /// `by_name` is for a file replaced in a copy, and a take cannot be undone. Two discs of one record that part hold no such
    /// file: a title they share is two tracks, whose plays and entries stay on each.
    #[test]
    fn a_retagged_disc_keeps_a_title_it_shares_with_the_other_disc() {
        let cat = tracks(4);
        let names = [(1, "One", 200_000), (2, "Interlude", 60_000), (3, "Three", 200_000), (4, "Interlude", 61_500)];
        let whole = lying_in(&cat, "Box", copy(None, "A", "Box", &names));
        cat.assign_records(std::slice::from_ref(&whole)).unwrap();
        let first = AlbumCopy { files: whole.files[..2].to_vec(), ..copy(None, "A", "Box", &names[..2]) };
        let other = AlbumCopy { files: whole.files[2..].to_vec(), ..copy(None, "A", "Box", &names[2..]) };
        cat.assign_records(&[first, other]).unwrap();
        assert!(cat.moved_tracks().unwrap().is_empty());
        assert_ne!(record_of(&cat, 1), record_of(&cat, 3), "two albums, as a retag makes them");
    }

    /// `pair`'s own guard, by the way that has none before it: of two albums not the same, a fresh file whose name fits a track of
    /// another record that lies in the other album. The track stays that record's, and the file its own.
    #[test]
    fn a_track_of_another_record_is_not_taken_by_name_between_albums_that_differ() {
        let cat = tracks(9);
        let (kept, second, _) = two_copies(&cat);
        let other = lying_in(&cat, "Other", album("Other", &[7]));
        cat.assign_records(&[kept.clone(), second.clone(), other.clone()]).unwrap();
        let elsewhere = record_of(&cat, 7);
        cat.db().execute("UPDATE files SET track = 7 WHERE rel = ?1", [&kept.files[2].1]).unwrap();
        cat.db().execute("UPDATE files SET track = 9 WHERE rel = ?1", [&second.files[2].1]).unwrap();
        let mut renamed = as_it_stands(&cat, &second);
        renamed.facts.title = identity::fold("Another Name");
        cat.assign_records(&[as_it_stands(&cat, &kept), renamed, other]).unwrap();
        assert!(!cat.moved_tracks().unwrap().contains_key(&9));
        assert_eq!(record_of(&cat, 7), elsewhere);
    }

    /// CR19, the owner: a folder arriving file by file joins the record you hold. Each pass sees it short of the record, so it
    /// is a record of its own until its last file, and a young one is held against the others as a new folder is.
    #[test]
    fn a_folder_that_comes_in_over_three_passes_becomes_a_copy() {
        let cat = tracks(6);
        let kept = lying_in(&cat, "Kept", three([1, 2, 3]));
        cat.assign_records(std::slice::from_ref(&kept)).unwrap();
        let record = record_of(&cat, 1);
        let names = [(4, "One", 200_000), (5, "Two", 200_000), (6, "Three", 200_000)];
        let arriving = |n: usize| {
            let mut a = copy(None, "A", "Three", &names[..n]);
            a.files = names[..n].iter().map(|(t, _, _)| (0, format!("Copy/{t}.flac"))).collect();
            a
        };
        for n in 1..=3 {
            file_of_track(&cat, &format!("Copy/{}.flac", n + 3), n as i64 + 3);
            cat.assign_records(&[kept.clone(), arriving(n)]).unwrap();
        }
        assert_eq!(cat.moved_tracks().unwrap(), HashMap::from([(4, 1), (5, 2), (6, 3)]));
        assert_eq!(record_of(&cat, 1), record);
        assert_eq!(cat.assign_records(&[kept, as_it_stands(&cat, &arriving(3))]).unwrap(), 0, "settled");
        let young = cat.db().query_row("SELECT count(*) FROM records WHERE retired_at IS NULL", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(young, 1, "the record it was for a while went with its tracks");
    }

    /// These tracks by name as a folder of the very same release holds them so far.
    fn of_the_release(list: &[(i64, &str)]) -> AlbumCopy {
        let tracks: Vec<(i64, &str, i64)> = list.iter().map(|(t, name)| (*t, *name, 200_000)).collect();
        copy(Some("release"), "A", "Three", &tracks)
    }

    /// Three tracks of the release in `Kept`, on tracks 1, 2 and 3, as the record stands: the copy, and the record.
    fn kept_of_the_release(cat: &Catalogue) -> (AlbumCopy, Option<i64>) {
        let kept = lying_in(cat, "Kept", of_the_release(&[(1, "One"), (2, "Two"), (3, "Three")]));
        cat.assign_records(std::slice::from_ref(&kept)).unwrap();
        let record = record_of(cat, 1);
        (kept, record)
    }

    /// One folder of the release as a pass reads it: these files, by name, on the tracks they hold now.
    fn as_read(cat: &Catalogue, dir: &str, names: &[&str]) -> AlbumCopy {
        let places: Vec<(i64, String)> = names.iter().map(|name| (0, format!("{dir}/{name}.flac"))).collect();
        let list: Vec<(i64, &str)> = places.iter().zip(names).map(|((folder, rel), name)| (cat.track_of(cratarr_domain::ids::FolderKey::of_row(*folder), rel).unwrap(), *name)).collect();
        AlbumCopy { files: places, ..of_the_release(&list) }
    }

    /// The owner, 2026-11-07: a folder of the very same release is the record from its first file, and each file takes the track it
    /// is: the last track first here, which place by place would take the record's first. No record is born for it on the way.
    #[test]
    fn a_folder_of_the_very_same_release_joins_at_its_first_file() {
        let cat = tracks(6);
        let (kept, record) = kept_of_the_release(&cat);
        file_of_track(&cat, "Copy/Three.flac", 6);
        cat.assign_records(&[kept.clone(), as_read(&cat, "Copy", &["Three"])]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Copy/Three.flac"), Some(3), "the track it is");
        assert_eq!(cat.files_of(cratarr_domain::ids::TrackId::from_raw(1)).len(), 1, "and no track it does not hold");
        assert_eq!(records_made(&cat), 1, "no record of its own");
        file_of_track(&cat, "Copy/One.flac", 4);
        cat.assign_records(&[kept.clone(), as_read(&cat, "Copy", &["One", "Three"])]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Copy/One.flac"), Some(1));
        file_of_track(&cat, "Copy/Two.flac", 5);
        cat.assign_records(&[kept.clone(), as_read(&cat, "Copy", &["One", "Two", "Three"])]).unwrap();
        assert_eq!(cat.moved_tracks().unwrap(), HashMap::from([(4, 1), (5, 2), (6, 3)]));
        assert_eq!((record_of(&cat, 1), records_made(&cat)), (record, 1));
        assert_eq!(cat.assign_records(&[kept, as_read(&cat, "Copy", &["One", "Two", "Three"])]).unwrap(), 0, "settled");
    }

    /// While it is short it is settled too: nothing moves at the next build, and nothing of it leaves.
    #[test]
    fn a_folder_short_of_its_release_stays_as_it_is_between_files() {
        let cat = tracks(5);
        let (kept, record) = kept_of_the_release(&cat);
        file_of_track(&cat, "Copy/One.flac", 4);
        file_of_track(&cat, "Copy/Two.flac", 5);
        cat.assign_records(&[kept.clone(), as_read(&cat, "Copy", &["One", "Two"])]).unwrap();
        assert_eq!(cat.assign_records(&[kept, as_read(&cat, "Copy", &["One", "Two"])]).unwrap(), 0);
        assert_eq!((cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Copy/Two.flac"), record_of(&cat, 2)), (Some(2), record));
    }

    /// Short of it, the tags no longer say what they did, and what the ids hold together stays together, as with a whole copy.
    #[test]
    fn a_copy_short_of_its_release_stays_whatever_the_tags_say_since() {
        let cat = tracks(4);
        let (kept, _) = kept_of_the_release(&cat);
        file_of_track(&cat, "Copy/One.flac", 4);
        cat.assign_records(&[kept.clone(), as_read(&cat, "Copy", &["One"])]).unwrap();
        let mut retagged = as_read(&cat, "Copy", &["One"]);
        retagged.facts.tracks[0] = identity::Listed::of("Uno", 200_000);
        assert_eq!(cat.assign_records(&[kept, retagged]).unwrap(), 0);
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Copy/One.flac"), Some(1));
    }

    /// Without that very release nothing changes: a folder short of a record is a record of its own until its last file (CR19).
    #[test]
    fn a_folder_with_no_release_or_another_waits_for_its_last_file() {
        for release in [None, Some("another")] {
            let cat = tracks(4);
            let (kept, record) = kept_of_the_release(&cat);
            file_of_track(&cat, "Copy/One.flac", 4);
            let first = AlbumCopy { files: vec![(0, "Copy/One.flac".to_string())], ..copy(release, "A", "Three", &[(4, "One", 200_000)]) };
            cat.assign_records(&[kept, first]).unwrap();
            assert!(cat.moved_tracks().unwrap().is_empty(), "{release:?}");
            assert_ne!(record_of(&cat, 4), record, "{release:?}");
        }
    }

    /// A track the record does not list is no track of that release, whatever the folder says: nothing here joins.
    #[test]
    fn a_folder_with_a_track_the_record_does_not_list_stays_out() {
        let cat = tracks(5);
        let (kept, record) = kept_of_the_release(&cat);
        file_of_track(&cat, "Copy/One.flac", 4);
        file_of_track(&cat, "Copy/Bonus.flac", 5);
        let mine = AlbumCopy { files: vec![(0, "Copy/One.flac".to_string()), (0, "Copy/Bonus.flac".to_string())], ..of_the_release(&[(4, "One"), (5, "Bonus")]) };
        cat.assign_records(&[kept, mine]).unwrap();
        assert!(cat.moved_tracks().unwrap().is_empty());
        assert_ne!(record_of(&cat, 4), record);
    }

    /// The other way round: the record is short of the folder, a whole copy landing beside a few tracks you hold. It is that record,
    /// and what it brings are tracks of it. Who keeps the record goes by kind still: Music's stays what it was.
    #[test]
    fn a_whole_folder_joins_a_record_short_of_it() {
        let cat = tracks(5);
        let kept = AlbumCopy { rank: 2, ..lying_in(&cat, "Kept", of_the_release(&[(1, "One"), (2, "Two")])) };
        cat.assign_records(std::slice::from_ref(&kept)).unwrap();
        cat.db().execute("UPDATE records SET born = born - ?1", [GONE_KEEP_SECS + 1]).unwrap();
        let record = record_of(&cat, 1);
        for (rel, track) in [("Copy/One.flac", 3), ("Copy/Two.flac", 4), ("Copy/Three.flac", 5)] {
            file_of_track(&cat, rel, track);
        }
        cat.assign_records(&[kept.clone(), as_read(&cat, "Copy", &["One", "Two", "Three"])]).unwrap();
        assert_eq!(cat.moved_tracks().unwrap(), HashMap::from([(3, 1), (4, 2)]));
        assert_eq!(record_of(&cat, 5), record, "a track of the record now");
        assert_eq!(cat.assign_records(&[kept, as_read(&cat, "Copy", &["One", "Two", "Three"])]).unwrap(), 0, "settled, the shorter staying");
    }

    /// Q8 stands where it is a copy that grew: a track new to the record parts two whole copies, of one release too, and the one that
    /// left does not come back as a folder short of it.
    #[test]
    fn a_track_new_to_the_record_parts_whole_copies_of_one_release() {
        let cat = tracks(7);
        let (kept, record) = kept_of_the_release(&cat);
        for (rel, track) in [("Copy/One.flac", 4), ("Copy/Two.flac", 5), ("Copy/Three.flac", 6)] {
            file_of_track(&cat, rel, track);
        }
        let second = as_read(&cat, "Copy", &["One", "Two", "Three"]);
        cat.assign_records(&[kept.clone(), second.clone()]).unwrap();
        file_of_track(&cat, "Kept/Four.flac", 7);
        let list = [(1, "One"), (2, "Two"), (3, "Three"), (7, "Four")];
        let grown = AlbumCopy { files: [kept.files.clone(), vec![(0, "Kept/Four.flac".to_string())]].concat(), ..of_the_release(&list) };
        cat.assign_records(&[grown.clone(), as_read(&cat, "Copy", &["One", "Two", "Three"])]).unwrap();
        let left = as_read(&cat, "Copy", &["One", "Two", "Three"]);
        assert_eq!(record_of(&cat, 1), record, "the copy with more keeps it");
        assert_eq!(record_of(&cat, 7), record);
        assert_ne!(record_of(&cat, left.tracks[0].0), record, "the other leaves");
        assert_eq!(cat.assign_records(&[grown, left.clone()]).unwrap(), 0, "and stays out");
        assert_ne!(record_of(&cat, left.tracks[0].0), record);
    }

    /// A copy of the release that lost a file for good is short of it, as one arriving is: it stays, and its track stays the record's.
    #[test]
    fn a_copy_of_one_release_that_lost_a_file_for_good_stays_short_of_it() {
        let cat = tracks(6);
        let (kept, record) = kept_of_the_release(&cat);
        for (rel, track) in [("Copy/One.flac", 4), ("Copy/Two.flac", 5), ("Copy/Three.flac", 6)] {
            file_of_track(&cat, rel, track);
        }
        cat.assign_records(&[kept.clone(), as_read(&cat, "Copy", &["One", "Two", "Three"])]).unwrap();
        cat.db().execute("DELETE FROM files WHERE rel = 'Copy/Two.flac'", []).unwrap();
        assert_eq!(cat.assign_records(&[kept, as_read(&cat, "Copy", &["One", "Three"])]).unwrap(), 0);
        assert_eq!((cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Copy/One.flac"), record_of(&cat, 2)), (Some(1), record));
    }

    /// Two folders arriving at once, the release in neither yet: the first met is the record, the other joins it file by file.
    #[test]
    fn two_folders_of_one_release_arriving_at_once_are_one_record() {
        let cat = tracks(3);
        let a = lying_in(&cat, "A", of_the_release(&[(1, "One"), (2, "Two")]));
        let b = lying_in(&cat, "B", of_the_release(&[(3, "Two")]));
        cat.assign_records(&[a, b]).unwrap();
        assert_eq!((cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "B/3.flac"), records_made(&cat)), (Some(2), 1));
    }

    /// Gaining more than it held takes a copy past any vote, and it is held against the others as a new folder is. It is no new folder:
    /// the record holds it already, and it grew, so it leaves as Q8 and m5 say, the record staying with the copy that is still it.
    #[test]
    fn a_copy_of_one_release_that_gained_more_than_it_held_still_leaves() {
        let cat = tracks(14);
        let (kept, record) = kept_of_the_release(&cat);
        for (rel, track) in [("Copy/One.flac", 4), ("Copy/Two.flac", 5), ("Copy/Three.flac", 6)] {
            file_of_track(&cat, rel, track);
        }
        cat.assign_records(&[kept.clone(), as_read(&cat, "Copy", &["One", "Two", "Three"])]).unwrap();
        (7..=14).for_each(|t| file_of_track(&cat, &format!("Kept/{t}.flac"), t));
        let names: Vec<String> = (7..=14).map(|t| format!("New {t}")).collect();
        let list: Vec<(i64, &str)> = [(1, "One"), (2, "Two"), (3, "Three")].into_iter().chain((7..=14).zip(names.iter().map(String::as_str))).collect();
        let grown = AlbumCopy { files: kept.files.iter().cloned().chain((7..=14).map(|t| (0, format!("Kept/{t}.flac")))).collect(), ..of_the_release(&list) };
        cat.assign_records(&[grown, as_read(&cat, "Copy", &["One", "Two", "Three"])]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Copy/One.flac"), Some(1), "the copy that is still the record");
        assert_ne!(record_of(&cat, 14), record, "what grew left with what it brought");
    }

    /// A folder held against a copy short of the record would keep tracks of its own for what the other copy has: it goes by the longest.
    #[test]
    fn a_folder_of_one_release_is_held_against_the_longest_copy_of_it() {
        let cat = tracks(6);
        let (kept, _) = kept_of_the_release(&cat);
        file_of_track(&cat, "Short/One.flac", 4);
        cat.assign_records(&[kept.clone(), as_read(&cat, "Short", &["One"])]).unwrap();
        file_of_track(&cat, "Copy/One.flac", 5);
        file_of_track(&cat, "Copy/Two.flac", 6);
        cat.assign_records(&[as_read(&cat, "Short", &["One"]), kept, as_read(&cat, "Copy", &["One", "Two"])]).unwrap();
        assert_eq!((cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Copy/One.flac"), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Copy/Two.flac")), (Some(1), Some(2)), "each on the record's own");
    }

    /// CR19: only the young. Past a day a record has what names it, and nothing merges two records.
    #[test]
    fn a_record_past_its_first_day_joins_nothing() {
        let cat = tracks(6);
        let kept = lying_in(&cat, "Kept", three([1, 2, 3]));
        cat.assign_records(std::slice::from_ref(&kept)).unwrap();
        let mut older = lying_in(&cat, "Copy", three([4, 5, 6]));
        older.facts.title = identity::fold("For Now");
        cat.assign_records(&[kept.clone(), older.clone()]).unwrap();
        let record = record_of(&cat, 4);
        assert_ne!(record, record_of(&cat, 1));
        older.facts.title = identity::fold("Three");
        cat.db().execute("UPDATE records SET born = born - ?1", [GONE_KEEP_SECS + 1]).unwrap();
        cat.assign_records(&[kept.clone(), older.clone()]).unwrap();
        assert!(cat.moved_tracks().unwrap().is_empty());
        assert_eq!(record_of(&cat, 4), record);

        cat.db().execute("UPDATE records SET born = ?2 WHERE id = ?1", params![record, now()]).unwrap();
        cat.assign_records(&[kept, older]).unwrap();
        assert_eq!(cat.moved_tracks().unwrap().len(), 3, "the same album on its first day");
    }

    /// CR19: a record with a file of it elsewhere is a record of copies, though that file is gone for now.
    #[test]
    fn a_young_record_with_a_track_shared_joins_nothing() {
        let cat = tracks(6);
        let kept = lying_in(&cat, "Kept", three([1, 2, 3]));
        cat.assign_records(std::slice::from_ref(&kept)).unwrap();
        let mut young = lying_in(&cat, "Copy", three([4, 5, 6]));
        young.facts.title = identity::fold("For Now");
        cat.assign_records(&[kept.clone(), young.clone()]).unwrap();
        file_of_track(&cat, "Beside/4.flac", 4);
        cat.db().execute("UPDATE files SET gone_at = 1 WHERE rel = 'Beside/4.flac'", []).unwrap();
        young.facts.title = identity::fold("Three");
        let record = record_of(&cat, 1);
        cat.db().execute("UPDATE records SET born = born - ?2 WHERE id = ?1", params![record, GONE_KEEP_SECS + 1]).unwrap();
        cat.assign_records(&[kept, young]).unwrap();
        assert!(cat.moved_tracks().unwrap().is_empty());
    }

    /// CR19: nor is a record with a file in another folder a folder arriving: it is alone in none of them.
    #[test]
    fn a_young_record_in_two_folders_joins_nothing() {
        let cat = tracks(7);
        let kept = lying_in(&cat, "Kept", three([1, 2, 3]));
        cat.assign_records(std::slice::from_ref(&kept)).unwrap();
        let mut young = lying_in(&cat, "Copy", three([4, 5, 6]));
        young.facts.title = identity::fold("For Now");
        cat.assign_records(&[kept.clone(), young.clone()]).unwrap();
        let (record, other) = (record_of(&cat, 4), record_of(&cat, 1));
        let beside = lying_in(&cat, "Beside", album("For Now", &[7]));
        cat.db().execute("UPDATE tracks SET record = ?1 WHERE id = 7", [record]).unwrap();
        young.facts.title = identity::fold("Three");
        cat.db().execute("UPDATE records SET born = born - ?2 WHERE id = ?1", params![other, GONE_KEEP_SECS + 1]).unwrap();
        cat.assign_records(&[kept, young, beside]).unwrap();
        assert!(cat.moved_tracks().unwrap().is_empty());
    }

    /// CR19 goes by CR18's order: whichever came first, Music's stands.
    #[test]
    fn of_two_young_records_that_are_one_the_first_by_kind_stands() {
        let cat = tracks(6);
        let kept = AlbumCopy { rank: 2, ..lying_in(&cat, "Kept", three([1, 2, 3])) };
        let mut waiting = lying_in(&cat, "Copy", three([4, 5, 6]));
        waiting.facts.title = identity::fold("For Now");
        cat.assign_records(&[waiting.clone(), kept.clone()]).unwrap();
        let record = record_of(&cat, 1);
        waiting.facts.title = identity::fold("Three");
        cat.assign_records(&[waiting, kept]).unwrap();
        assert_eq!(cat.moved_tracks().unwrap(), HashMap::from([(4, 1), (5, 2), (6, 3)]));
        assert_eq!(record_of(&cat, 1), record);
    }

    /// The take goes by every row of a track, gone ones too, and a let-go must as well. Left on the record's track, a file back
    /// from a moment away is a file of the other record, in an album that goes by its own vote and never lists it.
    #[test]
    fn a_file_of_a_copy_that_left_comes_back_to_its_copy() {
        let cat = tracks(7);
        let (kept, second, _) = two_copies(&cat);
        let rel = second.files[2].1.clone();
        cat.db().execute("UPDATE files SET gone_at = 1 WHERE rel = ?1", [&rel]).unwrap();
        file_of_track(&cat, "Kept/7.flac", 7);
        let names = [(1, "One", 200_000), (2, "Two", 200_000), (3, "Three", 200_000), (7, "Four", 200_000)];
        let mut more = copy(None, "A", "Three", &names);
        more.files = [kept.files.clone(), vec![(0, "Kept/7.flac".to_string())]].concat();
        let lacking = the_first(2, &second);
        cat.assign_records(&[more.clone(), lacking.clone()]).unwrap();
        let left = as_it_stands(&cat, &lacking);
        assert_ne!(left.tracks[0].0, 1, "the copy left");

        cat.db().execute("UPDATE files SET gone_at = NULL WHERE rel = ?1", [&rel]).unwrap();
        let back = as_it_stands(&cat, &second);
        assert_ne!(back.tracks[2].0, 3, "on no track of the record it left");
        cat.assign_records(&[more, back.clone()]).unwrap();
        assert_eq!(record_of(&cat, back.tracks[2].0), record_of(&cat, left.tracks[0].0), "in its copy's record");
    }

    /// A Keep across a mount lands a file at a time, and `identify` pairs what has arrived with its gone row, so nothing says it
    /// lacks anything for now. While an album action is open no copy leaves: what is half way is no copy that stopped being one.
    #[test]
    fn a_copy_half_way_through_a_move_keeps_its_tracks() {
        let cat = tracks(6);
        let (kept, second, _) = two_copies(&cat);
        cat.db().execute("UPDATE files SET rel = 'Third/4.flac' WHERE rel = ?1", [&second.files[0].1]).unwrap();
        let left = AlbumCopy { files: second.files[1..].to_vec(), ..copy(None, "A", "Three", &[(2, "Two", 200_000), (3, "Three", 200_000)]) };
        let arrived = AlbumCopy { files: vec![(0, "Third/4.flac".to_string())], ..copy(None, "A", "Three", &[(1, "One", 200_000)]) };
        let moving = cat.copies_moving();
        assert_eq!(cat.assign_records(&[kept.clone(), left.clone(), arrived.clone()]).unwrap(), 0);
        assert_eq!((cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Third/4.flac"), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &second.files[1].1)), (Some(1), Some(2)));
        drop(moving);
        assert!(cat.assign_records(&[kept, left, arrived]).unwrap() > 0, "with none open, what is apart is apart");
    }

    /// A read takes seconds, and an action can end inside it: what was read is half way all the same.
    #[test]
    fn albums_read_half_way_let_nothing_leave_though_the_move_has_ended() {
        let cat = tracks(6);
        let (kept, second, _) = two_copies(&cat);
        let left = the_first(2, &second);
        let moving = cat.copies_moving();
        cat.reading_albums();
        drop(moving);
        assert_eq!(cat.assign_records(&[kept.clone(), left.clone()]).unwrap(), 0);
        cat.reading_albums();
        assert!(cat.assign_records(&[kept, left]).unwrap() > 0, "read with none open, what is apart is apart");
    }

    /// What stays of two copies' analyses must not hang on a map's order.
    #[test]
    fn of_two_copies_taken_at_once_the_older_id_keeps_its_audiomuse_row() {
        let cat = tracks(9);
        let kept = lying_in(&cat, "Kept", three([1, 2, 3]));
        cat.assign_records(std::slice::from_ref(&kept)).unwrap();
        let (second, third) = (lying_in(&cat, "Second", three([4, 5, 6])), lying_in(&cat, "Third", three([7, 8, 9])));
        cat.db().execute_batch("INSERT INTO audiomuse (track, energy) VALUES (4, 0.4), (7, 0.7);").unwrap();
        cat.assign_records(&[kept, second, third]).unwrap();
        let energy: f64 = cat.db().query_row("SELECT energy FROM audiomuse WHERE track = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(energy, 0.4);
    }

    /// Copies are held together by their ids once taken: a retag or a length fix in one is no reason to split them.
    #[test]
    fn copies_on_one_set_of_tracks_stay_copies_whatever_their_tags_say() {
        let cat = tracks(6);
        let (kept, second, record) = two_copies(&cat);
        let mut fixed = second.clone();
        fixed.facts.tracks[1].duration_ms = 90_000;
        fixed.facts.title = "another name".to_string();
        assert_eq!(cat.assign_records(&[kept, fixed]).unwrap(), 0);
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &second.files[0].1), Some(1));
        assert_eq!(record_of(&cat, 1), Some(record));
    }

    /// m1: the library votes with `vote_of`, so where shared tracks hold no majority both go by the free ones. An album of
    /// `Held`'s reading and a group of rows say the same.
    #[test]
    fn the_one_vote_goes_by_the_free_tracks_where_shared_ones_hold_no_majority() {
        let said = |record: i64, free: bool| Say { record: Some(record), free, back: false };
        assert_eq!(vote_of(&[said(1, false), said(1, false), said(2, true), said(2, true)], &|_| 0), Some(2), "t1, t2 shared on the lower, t3, t4 free");
        assert_eq!(vote_of(&[said(1, false), said(1, false), said(1, true), said(2, true)], &|_| 0), Some(1), "a majority of all comes first");
        assert_eq!(vote_of(&[said(1, false), said(2, false)], &|_| 0), None, "nothing free to go by");
        assert_eq!(vote_of(&[Say { record: Some(1), free: true, back: true }], &|_| 3), None, "one back from retirement stands alone: not enough of its record");
        assert_eq!(vote_of(&[Say { record: Some(1), free: true, back: true }], &|_| 0), Some(1));
    }

    #[test]
    fn a_retired_file_leaves_no_beats() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let (one, _) = heard(&cat, 0);
        assert_eq!(parts_at(&cat, 0, &one), (1, 1, 1));
        std::fs::remove_file(d.join(&one)).unwrap();
        cat.walk_all();
        cat.db().execute("UPDATE files SET gone_at = gone_at - ?1 WHERE gone_at IS NOT NULL", [GONE_KEEP_SECS + 1]).unwrap();
        cat.identify().unwrap();
        assert_eq!(parts_at(&cat, 0, &one), (0, 0, 0));
        std::fs::remove_dir_all(&d).ok();
    }

    /// A track is the record's (0101): two copies hold its id, and it lives until the last of them goes.
    #[test]
    fn a_track_with_two_copies_retires_with_the_last() {
        let (a, b) = (music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let rel = "A - B (2020)/01 One.mp3";
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), rel).unwrap();
        cat.set_tracks(&[((1, rel.to_string()), Some(one))]).unwrap();
        let lost = |dir: &PathBuf| {
            std::fs::remove_file(dir.join(rel)).unwrap();
            cat.walk_all();
            cat.db().execute("UPDATE files SET gone_at = gone_at - ?1 WHERE gone_at IS NOT NULL", [GONE_KEEP_SECS + 1]).unwrap();
            cat.identify().unwrap();
        };
        lost(&b);
        assert!(!retired(&cat, one), "a copy is left");
        assert_eq!(cat.file_of(cratarr_domain::ids::TrackId::from_raw(one)), Some((0, rel.to_string())));
        lost(&a);
        assert!(retired(&cat, one), "the last copy went");
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }

    /// Lost track ids (0101, the owner): nothing is given out while they are lost; started afresh, the new ids come above
    /// the floor, so an old id names no new track.
    #[test]
    fn lost_ids_give_nothing_out_and_a_fresh_start_numbers_above_the_old() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.set_ids_lost(true);
        assert_eq!(cat.identify().unwrap(), (0, 0), "lost: no ids");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3"), None);
        cat.number_above(2_000_000).unwrap();
        cat.set_ids_lost(false);
        assert_eq!(cat.identify().unwrap(), (0, 2));
        assert!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3").unwrap() > 2_000_000, "above every old id");
        assert!(cat.top_id().unwrap() > 2_000_000);
        std::fs::remove_dir_all(&d).ok();
    }

    /// CR3: `records` starts at 1 in a new file, so without this `al-12` in a favourite, a tag or a crate quietly names
    /// another album, where a track's id names a missing one.
    #[test]
    fn a_fresh_start_numbers_records_above_every_old_album_id() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        cat.number_above(3_000_000).unwrap();
        let born = |cat: &Catalogue| {
            cat.db().execute("INSERT INTO records (born, title) VALUES (1, 'New')", []).unwrap();
            cat.db().last_insert_rowid()
        };
        assert_eq!(born(&cat), 3_000_001);
        assert_eq!(cat.top_id().unwrap(), 3_000_001, "what the user data remembers next");
        cat.number_above(5).unwrap();
        assert_eq!(born(&cat), 3_000_002, "a floor never lowers");
        let fresh = Catalogue::open(None, Vec::new()).unwrap();
        assert_eq!(born(&fresh), 1, "as any new catalogue");
        assert_eq!(fresh.top_id().unwrap(), 1, "a record counts though no track was given");
    }

    /// A better copy hands its id over (0101 point 11): the file arriving where Cratarr said takes the track, though no
    /// rule would pair it (another format, another length), and the replaced file's gone row lets go.
    #[test]
    fn a_file_handed_a_track_takes_it() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3").unwrap();
        assert_eq!(cat.place_of_path(&d.join("A - B (2020)/01 One.mp3")), Some((0, "A - B (2020)/01 One.mp3".to_string())));
        std::fs::remove_file(d.join("A - B (2020)/01 One.mp3")).unwrap();
        std::fs::write(d.join("A - B (2020)/01 One.flac"), b"better").unwrap();
        cat.hand_over(&d.join("A - B (2020)/01 One.flac"), &d.join("A - B (2020)/01 One.mp3"), one).unwrap();
        cat.walk_all();
        cat.db().execute("UPDATE files SET state = 1, duration_ms = 260000 WHERE state = 0", []).unwrap();
        assert_eq!(cat.identify().unwrap(), (1, 0), "handed over: no new id");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.flac"), Some(one));
        let rows: i64 = cat.db().query_row("SELECT COUNT(*) FROM files WHERE track = ?1", [one], |r| r.get(0)).unwrap();
        assert_eq!(rows, 1, "the replaced file's row let go");
        let nowhere = std::env::temp_dir().join("nowhere/x.flac");
        assert!(cat.hand_over(&nowhere, &nowhere, one).is_err(), "in no library");
        std::fs::remove_dir_all(&d).ok();
    }

    /// Each new file fits the gone rows of both copies: as a whole that is no pair, and fresh ids would split the track.
    #[test]
    fn both_copies_renamed_outside_keep_their_track() {
        let (a, b) = (music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let (one, two) = ("01 One.mp3", "02 Two.flac");
        let track_of = |name: &str| cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &format!("A - B (2020)/{name}")).unwrap();
        let (track_one, track_two) = (track_of(one), track_of(two));
        cat.set_tracks(&[((1, format!("A - B (2020)/{one}")), Some(track_one)), ((1, format!("A - B (2020)/{two}")), Some(track_two))]).unwrap();
        for d in [&a, &b] {
            std::fs::rename(d.join("A - B (2020)"), d.join("A - B (2020) [FLAC]")).unwrap();
        }
        cat.walk_all();
        read_as_audio(&cat);
        assert_eq!(cat.identify().unwrap(), (4, 0), "each paired in its own folder: no new ids");
        for folder in [0, 1] {
            assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(folder), &format!("A - B (2020) [FLAC]/{one}")), Some(track_one));
            assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(folder), &format!("A - B (2020) [FLAC]/{two}")), Some(track_two));
        }
        assert!(!retired(&cat, track_one) && !retired(&cat, track_two));
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }

    /// A copy is a record's files in one directory, so two can sit in one library: a rename above both leaves each new file
    /// fitting both gone rows on every rule, in its own folder too. They are one track's rows: fresh ids would retire it.
    #[test]
    fn both_copies_in_one_folder_renamed_outside_keep_their_track() {
        let d = music();
        let (one, two) = ("01 One.mp3", "02 Two.flac");
        std::fs::create_dir_all(d.join("A/B [MP3]")).unwrap();
        std::fs::rename(d.join("A - B (2020)"), d.join("A/B")).unwrap();
        for name in [one, two] {
            std::fs::copy(d.join("A/B").join(name), d.join("A/B [MP3]").join(name)).unwrap();
        }
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let (track_one, track_two) = (cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &format!("A/B/{one}")).unwrap(), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &format!("A/B/{two}")).unwrap());
        cat.set_tracks(&[((0, format!("A/B [MP3]/{one}")), Some(track_one)), ((0, format!("A/B [MP3]/{two}")), Some(track_two))]).unwrap();
        std::fs::rename(d.join("A"), d.join("A again")).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        assert_eq!(cat.identify().unwrap(), (4, 0), "one track's gone rows are one fit: no new ids");
        for dir in ["A again/B", "A again/B [MP3]"] {
            assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &format!("{dir}/{one}")), Some(track_one));
            assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &format!("{dir}/{two}")), Some(track_two));
        }
        assert!(!retired(&cat, track_one) && !retired(&cat, track_two));
        std::fs::remove_dir_all(&d).ok();
    }

    /// A better copy in one directory, the record's other copy in the same library away for a moment: only the file it
    /// replaces lets go, or that copy comes back with a fresh id and the track splits.
    #[test]
    fn a_claim_leaves_another_directorys_gone_copy_alone() {
        let d = music();
        let (rel, copy, better) = ("A - B (2020)/01 One.mp3", "A - B (2020) [MP3]/01 One.mp3", "A - B (2020)/01 One.flac");
        std::fs::create_dir_all(d.join("A - B (2020) [MP3]")).unwrap();
        std::fs::copy(d.join(rel), d.join(copy)).unwrap();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), rel).unwrap();
        cat.set_tracks(&[((0, copy.to_string()), Some(one))]).unwrap();
        std::fs::remove_file(d.join(rel)).unwrap();
        std::fs::write(d.join(better), b"better").unwrap();
        cat.hand_over(&d.join(better), &d.join(rel), one).unwrap();
        let away = d.join("one.away");
        std::fs::rename(d.join(copy), &away).unwrap();
        cat.walk_all();
        cat.db().execute("UPDATE files SET state = 1, duration_ms = 260000 WHERE state = 0", []).unwrap();
        assert_eq!(cat.identify().unwrap(), (1, 0), "handed over: no new id");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), better), Some(one));
        let gone: Vec<String> = {
            let db = cat.db();
            let mut st = db.prepare("SELECT rel FROM files WHERE track = ?1 AND gone_at IS NOT NULL").unwrap();
            st.query_map([one], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
        };
        assert_eq!(gone, vec![copy.to_string()], "the replaced file let go; the other copy's row stayed");
        std::fs::rename(&away, d.join(copy)).unwrap();
        cat.walk_all();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), copy), Some(one), "back, the same track");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A mount away for a moment leaves a copy's rows gone: a better file claiming the track in another folder must leave
    /// them, or that copy comes back with a fresh id and the track splits.
    #[test]
    fn a_claim_leaves_another_folders_gone_copy_alone() {
        let (a, b) = (music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let rel = "A - B (2020)/01 One.mp3";
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), rel).unwrap();
        cat.set_tracks(&[((1, rel.to_string()), Some(one))]).unwrap();
        let better = "A - B (2020)/01 One.flac";
        std::fs::remove_file(a.join(rel)).unwrap();
        std::fs::write(a.join(better), b"better").unwrap();
        cat.hand_over(&a.join(better), &a.join(rel), one).unwrap();
        let away = b.join("one.away");
        std::fs::rename(b.join(rel), &away).unwrap();
        cat.walk_all();
        assert_eq!(cat.file_of_any(cratarr_domain::ids::TrackId::from_raw(one)), Some((0, rel.to_string())), "both away: by folder and path");
        cat.db().execute("UPDATE files SET state = 1, duration_ms = 260000 WHERE state = 0", []).unwrap();
        assert_eq!(cat.identify().unwrap(), (1, 0), "handed over: no new id");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), better), Some(one));
        let rows = |folder: i64| -> i64 { cat.db().query_row("SELECT COUNT(*) FROM files WHERE track = ?1 AND folder = ?2", params![one, folder], |r| r.get(0)).unwrap() };
        assert_eq!((rows(0), rows(1)), (1, 1), "the replaced file let go; the other copy's row stayed");
        std::fs::rename(&away, b.join(rel)).unwrap();
        cat.walk_all();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), rel), Some(one), "back, the same track");
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }

    #[test]
    fn moves_and_replacements_made_by_cratarr_keep_track_ids() {
        let (a, b) = (music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3").unwrap();
        // Adopt: the album moves from folder 1 to folder 0 under a new name.
        std::fs::rename(b.join("A - B (2020)"), a.join("A - B (2020) adopted")).unwrap();
        assert_eq!(cat.move_files(1, "A - B (2020)", 0, "A - B (2020) adopted").unwrap(), 2);
        cat.walk_all();
        assert_eq!(cat.identify().unwrap(), (0, 0), "nothing new, nothing recognised: the rows moved");
        assert_eq!(cat.file_of(cratarr_domain::ids::TrackId::from_raw(one)), Some((0, "A - B (2020) adopted/01 One.mp3".to_string())));
        // Moved again, and a walk saw the files at their new place before the rows followed: the rows it made there
        // give way, and the track keeps its id.
        std::fs::rename(a.join("A - B (2020) adopted"), a.join("A - B (2020) kept")).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        assert_eq!(cat.move_files(0, "A - B (2020) adopted", 0, "A - B (2020) kept").unwrap(), 2);
        assert_eq!(cat.file_of(cratarr_domain::ids::TrackId::from_raw(one)), Some((0, "A - B (2020) kept/01 One.mp3".to_string())));
        std::fs::rename(a.join("A - B (2020) kept"), a.join("A - B (2020) adopted")).unwrap();
        assert_eq!(cat.move_files(0, "A - B (2020) kept", 0, "A - B (2020) adopted").unwrap(), 2);
        // Replace: a new file takes the old one's id.
        std::fs::write(a.join("A - B (2020) adopted/01 One.flac"), b"flac now").unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        let (old, new) = ((0, "A - B (2020) adopted/01 One.mp3".to_string()), (0, "A - B (2020) adopted/01 One.flac".to_string()));
        let own = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &new.1);
        assert_eq!(cat.last_pass(), None, "no background pass in a test");
        cat.set_tracks(&[(old.clone(), None), (new.clone(), Some(one))]).unwrap();
        assert!(cat.last_pass().is_some(), "the library is told at once, not at its next check");
        assert_eq!(cat.file_of(cratarr_domain::ids::TrackId::from_raw(one)), Some(new.clone()));
        // Undo: each its own again.
        cat.set_tracks(&[(new.clone(), own), (old.clone(), Some(one))]).unwrap();
        assert_eq!(cat.file_of(cratarr_domain::ids::TrackId::from_raw(one)), Some(old));
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }

    #[test]
    fn a_playlist_line_names_a_file_in_music_or_beside_it() {
        let root = music();
        let (m, inc) = (root.join("Music"), root.join("lidarr-music"));
        std::fs::create_dir_all(m.join("A")).unwrap();
        std::fs::create_dir_all(inc.join("X/New")).unwrap();
        std::fs::write(m.join("A/01.mp3"), "a").unwrap();
        std::fs::write(inc.join("X/New/01.flac"), "x").unwrap();
        let cat = Catalogue::open(None, vec![m.clone(), inc.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        assert_eq!(cat.place_of_line("A/01.mp3"), Some((0, "A/01.mp3".to_string())));
        assert_eq!(cat.place_of_line("../lidarr-music/X/New/01.flac"), Some((1, "X/New/01.flac".to_string())));
        assert_eq!(cat.place_of_line("../elsewhere/01.flac"), None, "in no folder");
        assert_eq!(cat.place_of_line("../../../../../../../../x"), None);
        cat.record_links("jf", "lib", &[("i1".to_string(), 1, "X/New/01.flac".to_string())], 1).unwrap();
        let lines = ["../lidarr-music/X/New/01.flac".to_string(), "../elsewhere/01.flac".to_string()];
        assert_eq!(cat.line_track_ids("jf", &lines).unwrap(), vec![Some("i1".to_string()), None]);
        assert_eq!(cat.line_rows("jf", &lines).unwrap()[0].track_id.as_deref(), Some("i1"));
        // And the other way round: a file's line, its file on the disk, a server id's line.
        assert_eq!(cat.line_of(cratarr_domain::ids::FolderKey::of_row(1), "X/New/01.flac").as_deref(), Some(lines[0].as_str()));
        assert_eq!(cat.line_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01.mp3").as_deref(), Some("A/01.mp3"));
        assert_eq!(cat.line_of(cratarr_domain::ids::FolderKey::of_row(7), "A/01.mp3"), None, "no such folder");
        assert_eq!(cat.path_of_line(&lines[0]), Some(inc.join("X/New/01.flac")));
        assert_eq!(cat.lines_of("jf", &["i1".to_string()]).unwrap(), [lines[0].clone()].into_iter().collect());
        std::fs::remove_dir_all(&root).ok();
    }

    /// The stable track ids (0101): a file's, by its library's root and its path there, and a playlist line's, as
    /// served; none for a file with no track, a library not in use, or a line in no folder.
    #[test]
    fn a_file_and_a_line_give_their_stable_track_id() {
        let root = music();
        let (m, inc) = (root.join("Music"), root.join("lidarr-music"));
        std::fs::create_dir_all(m.join("A")).unwrap();
        std::fs::create_dir_all(inc.join("X/New")).unwrap();
        std::fs::write(m.join("A/01.mp3"), "a").unwrap();
        std::fs::write(inc.join("X/New/01.flac"), "x").unwrap();
        let cat = Catalogue::open(None, vec![m.clone(), inc.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let (one, other) = (cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01.mp3").unwrap(), cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "X/New/01.flac").unwrap());
        let song = cratarr_rules::ids::song;
        assert_eq!(cat.track_by_path(&m.to_string_lossy(), "A/01.mp3"), Some(song(one)));
        assert_eq!(cat.track_by_path(&inc.to_string_lossy(), "X/New/01.flac"), Some(song(other)));
        assert_eq!(cat.track_by_path(&m.to_string_lossy(), "A/02.mp3"), None, "no such file");
        assert_eq!(cat.track_by_path(&root.join("elsewhere").to_string_lossy(), "A/01.mp3"), None, "no such library");
        assert_eq!(cat.track_of_line("A/01.mp3"), Some(song(one)));
        assert_eq!(cat.track_of_line("../lidarr-music/X/New/01.flac"), Some(song(other)));
        assert_eq!(cat.track_of_line("../elsewhere/01.flac"), None);
        std::fs::remove_dir_all(&root).ok();
    }

    /// The heap profile's facts list (0.19, memory): built by pushes it doubles, 65,536 places for 36,066 files, ~18 MB of empty
    /// places held for the facts' life. Measured: its places (capacity) against its files (length). Red: 8 places for 5 files.
    #[test]
    fn the_crate_facts_list_holds_a_place_per_file_and_no_more() {
        let root = music();
        std::fs::create_dir_all(root.join("A")).unwrap();
        for n in 1..=5 {
            std::fs::write(root.join(format!("A/{n:02}.mp3")), "a").unwrap();
        }
        let cat = Catalogue::open(None, vec![root.clone()]).unwrap();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        let facts = cat.crate_facts_for_request().unwrap();
        assert_eq!(facts.len(), 7, "its five and the two `music()` puts there");
        assert_eq!(facts.capacity(), facts.len(), "{} places for {} files", facts.capacity(), facts.len());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn crate_facts_hold_every_folder_in_use_each_track_by_its_line() {
        let root = music();
        let (m, inc) = (root.join("Music"), root.join("lidarr-music"));
        std::fs::create_dir_all(m.join("A")).unwrap();
        std::fs::create_dir_all(inc.join("X/New")).unwrap();
        std::fs::write(m.join("A/01.mp3"), "a").unwrap();
        std::fs::write(inc.join("X/New/01.flac"), "x").unwrap();
        let cat = Catalogue::open(None, vec![m.clone(), inc.clone()]).unwrap();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        let facts = cat.crate_facts_for_request().unwrap();
        let mut lines: Vec<(i64, &str)> = facts.iter().map(|f| (f.folders[0], f.rel.as_str())).collect();
        lines.sort();
        assert_eq!(lines, [(0, "A/01.mp3"), (1, "../lidarr-music/X/New/01.flac")], "Incoming's climb out of Music");
        // Out of use, a folder's files leave the crates.
        cat.set_folders(vec![m.clone()]).unwrap();
        assert_eq!(cat.crate_facts_for_request().unwrap().iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(), ["A/01.mp3"]);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_heard_track_reads_to_the_bit_as_the_library_made_it_and_is_one_vector_wherever_it_is_held() {
        let root = music();
        for n in 0..24 {
            std::fs::write(root.join(format!("A - B (2020)/{n:02}.mp3")), "a").unwrap();
        }
        let cat = Catalogue::open(None, vec![root.clone()]).unwrap();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        let heard = |track: i64| -> Vec<f32> {
            let mut r = cratarr_rules::Rng::seeded(track as u64);
            (0..200).map(|_| r.unit() as f32 - 0.5).collect()
        };
        for n in 0..24 {
            cat.db().execute("INSERT INTO tracks (id, born) VALUES (?1, 5)", [100 + n]).unwrap();
            cat.give_track_for_tests(cratarr_domain::ids::FolderKey::of_row(0), &format!("A - B (2020)/{n:02}.mp3"), 100 + n);
        }
        let rows: Vec<AudioMuseRow> =
            (100..124).map(|track| AudioMuseRow { track, embedding: Some(heard(track).iter().flat_map(|x| x.to_le_bytes()).collect()), ..AudioMuseRow::default() }).collect();
        cat.replace_audiomuse(&rows).unwrap();
        let facts = cat.crate_facts_for_request().unwrap();
        let held: Vec<&cratarr_rules::crates::Facts> = facts.iter().filter(|f| f.sound.is_some()).collect();
        assert_eq!(held.len(), 24);

        // Made so as the catalogue did, then as the library did what it was handed, when it kept a copy.
        let made_so = |v: &[f32]| -> Vec<f32> {
            let len = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            v.iter().map(|x| x / len).collect()
        };
        let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
        for f in &held {
            let once = made_so(&heard(f.track.unwrap()));
            assert_eq!(bits(f.sound.as_ref().unwrap()), bits(&made_so(&once)), "{}", f.rel);
        }
        assert!(held.iter().any(|f| bits(f.sound.as_ref().unwrap()) != bits(&made_so(&heard(f.track.unwrap())))), "once is not twice, or this says nothing");

        let alike = cratarr_rules::crates::Alike::of(&facts, &HashMap::new(), &HashMap::new());
        let songs = facts.iter().map(|f| cratarr_rules::radio::Song { id: cratarr_rules::ids::song(f.track.unwrap_or_default()), ..Default::default() }).collect();
        let index = cratarr_rules::radio::Index::new(songs).with_facts(&facts);
        for (place, f) in facts.iter().enumerate() {
            let Some(sound) = &f.sound else { continue };
            assert!(alike.heard(place) && index.like.sound(place).is_some_and(|held| std::ptr::eq(held, &**sound)), "{}", f.rel);
            // S3.1 a2: the catalogue keeps the Alike's core with the facts, holding the same vector (an account's layer shares
            // the core's whole list, so adds none).
            assert_eq!(std::sync::Arc::strong_count(sound), 4, "{}: the facts, the kept core and the two libraries", f.rel);
        }
        std::fs::remove_dir_all(&root).ok();
    }

    /// One track with a file in Music and one in own music, told apart by their genres.
    fn one_track_twice() -> (PathBuf, Catalogue) {
        let root = music();
        let (m, own) = (root.join("Music"), root.join("own"));
        for dir in [&m, &own] {
            std::fs::create_dir_all(dir.join("A")).unwrap();
            std::fs::write(dir.join("A/01.mp3"), "a").unwrap();
        }
        let cat = Catalogue::open(None, vec![m, own]).unwrap();
        cat.walk_all();
        cat.db().execute("INSERT INTO tracks (id, born) VALUES (77, 5)", []).unwrap();
        cat.give_track_for_tests(cratarr_domain::ids::FolderKey::of_row(0), "A/01.mp3", 77);
        cat.give_track_for_tests(cratarr_domain::ids::FolderKey::of_row(1), "A/01.mp3", 77);
        cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), "A/01.mp3", &[("genre", "Dub")]);
        cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(1), "A/01.mp3", &[("genre", "Jazz")]);
        (root, cat)
    }

    /// GEN.5: a file's four words fields (GENRE, STYLE, MOOD, Grouping) split alike, by the one split, by the rules of the
    /// library that holds it (OQ-GEN-22: its folder's, through the folder rules): MUSIC with GEN.3's rules ("/", ";", ",";
    /// the canon-tags keep list), ARCHIVE with ";" alone.
    #[test]
    fn a_files_four_fields_split_by_its_librarys_rules() {
        let root = music();
        let (m, archive) = (root.join("Music"), root.join("Archive"));
        for dir in [&m, &archive] {
            std::fs::create_dir_all(dir.join("A")).unwrap();
            std::fs::write(dir.join("A/01.flac"), "a").unwrap();
        }
        let cat = Catalogue::open(None, vec![m, archive]).unwrap();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        for (folder, track) in [(0, 51), (1, 52)] {
            cat.db().execute("INSERT INTO tracks (id, born) VALUES (?1, 5)", params![track]).unwrap();
            cat.give_track_for_tests(cratarr_domain::ids::FolderKey::of_row(folder), "A/01.flac", track);
            cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(folder), "A/01.flac", &[("genre", "Electronic/Deep House"), ("style", "Cut-up/DJ; Abstract"), ("mood", "Techno, & melancholic"), ("grouping", "RnB/Swing")]);
        }
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        let music_rules = Encoding { genre_keep: s(&["Folk, World, & Country", "Funk / Soul"]), ..Encoding::default() };
        let archive_rules = Encoding { genre_separators: s(&[";"]), genre_keep: s(&["RnB/Swing"]), ..Encoding::default() };
        cat.set_folder_rules(FolderRules::new(Rules::default(), BTreeMap::from([(0, music_rules), (1, archive_rules)])));
        let facts = cat.crate_facts_for_request().unwrap();
        let of = |track: i64| facts.iter().find(|f| f.track == Some(track)).unwrap();
        // (genres, styles, moods, grouping) as each file's library reads them, before the sort.
        let fields = |track: i64| {
            let f = of(track);
            let read = f.read_words.as_deref().cloned().unwrap_or_default();
            (f.genres.iter().map(|w| w.to_string()).collect::<Vec<_>>(), read.style, read.mood, f.tags.iter().map(|w| w.to_string()).collect::<Vec<_>>())
        };
        let (music_words, archive_words) = (fields(51), fields(52));
        assert_eq!(
            music_words,
            (s(&["Electronic", "Deep House"]), s(&["Turntablism", "Abstract"]), s(&["Techno", "melancholic"]), s(&["R&B", "New Jack Swing"])),
            "MUSIC's file: its four fields by its rules, the \",\" split dropping the \"&\""
        );
        assert_eq!(
            archive_words,
            (s(&["Electronic/Deep House"]), s(&["Turntablism", "Abstract"]), s(&["Techno, & melancholic"]), s(&["R&B", "New Jack Swing"])),
            "ARCHIVE's file: \";\" alone, the owner's exceptions first all the same"
        );
        // Never: "DJ", "Swing" or a leading "&" made in either; a file read by another library's rules.
        for (name, (genres, styles, moods, grouping)) in [("MUSIC", &music_words), ("ARCHIVE", &archive_words)] {
            for w in genres.iter().chain(styles).chain(moods).chain(grouping) {
                assert!(!["DJ", "Swing", "Cut-up", "RnB"].contains(&w.as_str()) && !w.starts_with('&'), "{name}: {w:?}");
            }
        }
        assert!(!archive_words.0.iter().any(|g| g == "Electronic" || g == "Deep House"), "never MUSIC's rules on ARCHIVE's file");
        assert!(!music_words.0.iter().any(|g| g == "Electronic/Deep House"), "never ARCHIVE's rules on MUSIC's file");
        // A change of a library's rules reads its files again at once (GEN.7): ARCHIVE's now "/" too.
        let archive_slash = Encoding { genre_separators: s(&[";", "/"]), ..Encoding::default() };
        cat.set_folder_rules(FolderRules::new(Rules::default(), BTreeMap::from([(0, Encoding::default()), (1, archive_slash)])));
        assert_eq!(cat.crate_facts_for_request().unwrap().iter().find(|f| f.track == Some(52)).unwrap().genres, cratarr_rules::crates::word_list(["Electronic", "Deep House"]));
        std::fs::remove_dir_all(&root).ok();
    }

    /// GEN.26: AudioMuse's top five styles of a track, each with its score, lower-cased as `weighted` reads them; the sixth not
    /// kept, no score dropped.
    #[test]
    fn audiomuses_top_five_keep_their_scores() {
        let (root, cat) = one_track_twice();
        crate::serve::view::StandInForTests::held_by(&cat);
        let line = "electronic:0.608,chillout:0.561,ambient:0.540,downtempo:0.512,House:0.497,jazz:0.301";
        cat.db().execute("INSERT INTO audiomuse (track, style) VALUES (77, ?1)", [line]).unwrap();
        let facts = cat.crate_facts_for_request().unwrap();
        let heard: Vec<(String, i32)> = facts[0].read_words.as_deref().map(|r| r.heard.iter().map(|(n, s)| (n.clone(), (s * 1000.0).round() as i32)).collect()).unwrap_or_default();
        let want = [("electronic", 608), ("chillout", 561), ("ambient", 540), ("downtempo", 512), ("house", 497)];
        assert_eq!(heard, want.map(|(n, s)| (n.to_string(), s)));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_track_in_two_folders_is_one_fact() {
        let (root, cat) = one_track_twice();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.db().execute("INSERT INTO audiomuse (track, energy) VALUES (77, 0.5)", []).unwrap();
        let facts = cat.crate_facts_for_request().unwrap();
        assert_eq!(facts.len(), 1);
        let f = &facts[0];
        assert_eq!((f.rel.as_str(), f.lines.as_slice(), f.folders.as_slice()), ("A/01.mp3", ["../own/A/01.mp3".to_string()].as_slice(), [0, 1].as_slice()), "with no library: the first by folder");
        assert_eq!((f.track, f.genres.as_slice(), f.energy), (Some(77), cratarr_rules::crates::word_list(["Dub"]).as_slice(), Some(50.0)), "the facts of the one it is read from");
        // With a library, the row copy's, wherever that lies.
        let row = HashMap::from([(77, Some((1, "A/01.mp3".to_string())))]);
        let read = Catalogue::read_crate_facts(&cat.db(), &cat.folders(), &cat.folder_rules(), &row).unwrap();
        assert_eq!((read.len(), read[0].rel.as_str(), read[0].lines.as_slice(), read[0].folders.as_slice()), (1, "../own/A/01.mp3", ["A/01.mp3".to_string()].as_slice(), [1, 0].as_slice()));
        assert_eq!(read[0].genres, cratarr_rules::crates::word_list(["Jazz"]));
        // A row the catalogue no longer has: the first by folder, never nothing.
        let gone = HashMap::from([(77, Some((1, "Gone/01.mp3".to_string())))]);
        assert_eq!(Catalogue::read_crate_facts(&cat.db(), &cat.folders(), &cat.folder_rules(), &gone).unwrap()[0].rel, "A/01.mp3");
        // Two files of no track are two.
        cat.db().execute("UPDATE files SET track = NULL", []).unwrap();
        assert_eq!(Catalogue::read_crate_facts(&cat.db(), &cat.folders(), &cat.folder_rules(), &HashMap::new()).unwrap().len(), 2);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn two_copies_count_once_in_a_crate() {
        let (root, cat) = one_track_twice();
        crate::serve::view::StandInForTests::held_by(&cat);
        let facts = cat.crate_facts_for_request().unwrap();
        let membership = HashMap::new();
        let w = cratarr_rules::crates::World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let dub = cratarr_rules::crates::Condition::new("genre", false, cratarr_rules::crates::Value::AnyOf { values: vec!["Dub".into()] });
        assert_eq!(cratarr_rules::crates::select(facts.iter(), &[dub], &w), ["A/01.mp3"]);
        let one: Vec<[&cratarr_rules::crates::Facts; 1]> = facts.iter().map(|f| [f]).collect();
        let items: Vec<&[&cratarr_rules::crates::Facts]> = one.iter().map(|f| f.as_slice()).collect();
        let genre = cratarr_rules::crates::list_axes(&items, &[], None, None, 0).into_iter().find(|a| a.key == "genre").unwrap();
        assert_eq!((genre.values, genre.counts), (vec!["Dub".to_string()], vec![1]));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_line_on_any_copy_has_its_track() {
        let (root, cat) = one_track_twice();
        let own = crate::source::CRATARR;
        let song = Some("tr-77".to_string());
        let lines = ["A/01.mp3".to_string(), "../own/A/01.mp3".to_string(), "Nowhere/01.mp3".to_string()];
        assert_eq!(cat.line_track_ids(own, &lines).unwrap(), [song.clone(), song.clone(), None]);
        assert_eq!(cat.line_rows(own, &lines).unwrap().into_iter().map(|r| r.track_id).collect::<Vec<_>>(), [song.clone(), song.clone(), None]);
        assert_eq!(cat.track_ids(own, cratarr_domain::ids::FolderKey::of_row(1), &["A/01.mp3".to_string()]).unwrap(), [song]);
        // Another server's item is its own link to one file.
        cat.record_links("jf", "lib", &[("i1".to_string(), 0, "A/01.mp3".to_string())], 1).unwrap();
        assert_eq!(cat.line_track_ids("jf", &lines).unwrap(), [Some("i1".to_string()), None, None]);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_tracks_line_is_its_row_copys() {
        let (root, cat) = one_track_twice();
        let (folders, files) = (cat.folders(), cat.files_of(cratarr_domain::ids::TrackId::from_raw(77)));
        let row = (1, "A/01.mp3".to_string());
        assert_eq!(row_line_of(&folders, &files, Some(&row)).as_deref(), Some("../own/A/01.mp3"));
        assert_eq!(row_line_of(&folders, &files, None).as_deref(), Some("A/01.mp3"), "no library to ask: the first by folder");
        assert_eq!(row_line_of(&folders, &files, Some(&(1, "Gone/01.mp3".to_string()))).as_deref(), Some("A/01.mp3"), "a row from before the file went");
        let own = crate::source::CRATARR;
        assert_eq!(cat.lines_of(own, &["tr-77".to_string()]).unwrap(), ["A/01.mp3".to_string()].into_iter().collect(), "one line a track, as the crates know it");
        std::fs::remove_dir_all(&root).ok();
    }

    /// Decision 0083, as 3a-3 reads it (NAMES.11, CRED.26, F54.4 (3); changed by design): a file's credited artists are its song's in
    /// the library, by the catalogue's ids, main and featured, each once with its one name; never its tags' text cut at "feat." or a
    /// list's parts. Its tags' artists stay its own (a list's profile); a compilation's album artist is no one.
    #[test]
    fn a_files_credits_are_every_artist_it_names_featured_ones_too() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        let one = "A - B (2020)/01 One.mp3".to_string();
        let db = cat.db();
        let tags = [(0, "artist", "Air feat. Beck"), (1, "albumartist", "Various Artists"), (2, "artists", "Air"), (3, "artists", "Jarvis Cocker")];
        for (n, name, value) in tags {
            db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, ?2, ?3, ?3, ?4)", params![one, n, name, value]).unwrap();
        }
        drop(db);
        let facts = cat.crate_facts_for_request().unwrap();
        let f = facts.iter().find(|f| f.rel == one).unwrap();
        assert_eq!(f.artists, cratarr_rules::crates::word_list(["Air feat. Beck"]), "shown as tagged");
        assert!(f.credits.is_empty() && f.credit_names.is_empty(), "no credit cut from its tags: the library's credits say who");
        let mut made = vec![cratarr_rules::crates::Facts { rel: one.clone(), track: Some(7), ..Default::default() }];
        let credits = HashMap::from([(cratarr_rules::ids::song(7), vec![("ar-1".to_string(), "Air".to_string()), ("ar-2".to_string(), "Beck".to_string()), ("ar-1".to_string(), "Air".to_string())])]);
        Catalogue::with_credits(&mut made, &credits);
        assert_eq!((made[0].credits.clone(), made[0].credit_names.clone()), (cratarr_rules::crates::word_list(["ar-1", "ar-2"]), cratarr_rules::crates::word_list(["Air", "Beck"])), "by id, each once, as the Artist filter offers them");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_files_labels_are_its_label_tags_by_name_or_by_raw_key() {
        // 0.11, quick crates: lofty reads ID3v2 TPUB (and Vorbis PUBLISHER) as the publisher, kept by its raw key alone;
        // Vorbis LABEL as "label". Several in one value are several.
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        let (one, two) = ("A - B (2020)/01 One.mp3".to_string(), "A - B (2020)/02 Two.flac".to_string());
        let db = cat.db();
        db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, 0, 'TPUB', NULL, 'Warp; Bleep')", params![one]).unwrap();
        db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, 0, 'LABEL', 'label', 'Ninja Tune')", params![two]).unwrap();
        db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, 1, 'ORGANIZATION', 'label', 'ninja tune')", params![two]).unwrap();
        drop(db);
        let facts = cat.crate_facts_for_request().unwrap();
        let labels = |rel: &str| facts.iter().find(|f| f.rel == rel).unwrap().labels.clone();
        assert_eq!(labels(one.as_str()), cratarr_rules::crates::word_list(["Warp", "Bleep"]));
        assert_eq!(labels(two.as_str()), cratarr_rules::crates::word_list(["Ninja Tune"]), "one label once, in any case");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn an_unreadable_folder_keeps_its_rows() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        std::fs::rename(&d, d.with_extension("gone")).unwrap();
        let problems = cat.walk_all();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(cat.status().unwrap().files, 2, "an unmounted folder must not look emptied");
        std::fs::remove_dir_all(d.with_extension("gone")).ok();
    }

    /// As if the facts were built, and the writes since them made, longer ago than the rule waits (`facts_due::MOST`).
    fn facts_grown_old(cat: &Catalogue) {
        let long_ago = now() - cratarr_domain::facts_due::MOST - 1;
        if let Some(k) = cat.facts.lock().unwrap().as_mut() {
            k.kept.at = long_ago;
        }
        if cat.facts_writes.first.load(Ordering::Relaxed) > 0 {
            cat.facts_writes.first.store(long_ago, Ordering::Relaxed);
            cat.facts_writes.last.store(long_ago, Ordering::Relaxed);
        }
    }

    #[test]
    fn crate_facts_are_kept_until_what_they_are_read_from_changes_and_a_while_has_passed() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        let first = cat.crate_facts_for_request().unwrap();
        assert!(!first.is_empty());
        assert!(Arc::ptr_eq(&first, &cat.crate_facts_for_request().unwrap()), "nothing changed: the same facts");
        cat.db().execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, 0, 'GENRE', 'genre', 'Jazz')", [&first[0].rel]).unwrap();
        assert!(Arc::ptr_eq(&first, &cat.crate_facts_for_request().unwrap()), "a change just after: still the same (0.9.7)");
        facts_grown_old(&cat);
        let again = cat.crate_facts_for_request().unwrap();
        assert!(!Arc::ptr_eq(&first, &again), "a change a while after: read again");
        assert_eq!(again.iter().find(|f| f.rel == first[0].rel).unwrap().genres, cratarr_rules::crates::word_list(["Jazz"]));
        std::fs::remove_dir_all(&d).ok();
    }

    /// 0.19 memory (stage C): a build of the crate facts holds each word once, the files pointing at it (`share_words` as the
    /// build calls it, after the words' step): two files saying Jazz hold one copy of it.
    #[test]
    fn a_crate_facts_build_holds_one_copy_of_a_word_two_files_say() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        for rel in ["A - B (2020)/01 One.mp3", "A - B (2020)/02 Two.flac"] {
            cat.db().execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, 0, 'GENRE', 'genre', 'Jazz')", [rel]).unwrap();
        }
        let facts = cat.crate_facts_for_request().unwrap();
        let jazz: Vec<&Arc<str>> = facts.iter().filter_map(|f| f.genres.iter().find(|g| &***g == "Jazz")).collect();
        assert_eq!(jazz.len(), 2, "both files say Jazz: {facts:?}");
        assert!(Arc::ptr_eq(jazz[0], jazz[1]), "one copy of the word, both files pointing at it");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn what_a_pass_over_an_unchanged_library_writes_leaves_the_crate_facts_kept() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        cat.pretend_read_for_tests();
        cat.identify().unwrap();
        let first = cat.crate_facts_for_request().unwrap();
        // A pass with nothing to do, to its end: `link_source` writes its time every five minutes, whatever it found.
        assert!(cat.walk_all().is_empty());
        assert_eq!(cat.read_tags_batch(TAG_BATCH).unwrap(), 0);
        cat.identify().unwrap();
        cat.set_meta("pass:cratarr", "1");
        // A media server's links, and what a track writes as it is first played: nothing a fact reads.
        cat.record_links("jellyfin", "lib", &[("t1".into(), 0, first[0].rel.clone())], 100).unwrap();
        cat.db().execute("INSERT INTO analysis_shape (folder, rel, spectrum) VALUES (0, ?1, x'00')", [&first[0].rel]).unwrap();
        facts_grown_old(&cat);
        assert!(Arc::ptr_eq(&first, &cat.crate_facts_for_request().unwrap()), "nothing they are read from changed");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_write_to_every_table_the_facts_are_read_from_counts() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        cat.pretend_read_for_tests();
        cat.identify().unwrap();
        let written = || cat.facts_written.load(Ordering::Relaxed);
        let rel = cat.crate_facts_for_request().unwrap()[0].rel.clone();
        let shape = |table: &str| format!("INSERT INTO {table} (folder, rel, size, mtime, {}) VALUES (0, ?1, 1, 1, {})", if table == "analysis" { "version, analysed_at" } else { "beats, downbeats, at" }, if table == "analysis" { "1, 1" } else { "x'00', x'00', 1" });
        let sql = [
            "UPDATE files SET bitrate = 320 WHERE rel = ?1".to_string(),
            "INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, 0, 'GENRE', 'genre', 'Jazz')".to_string(),
            "DELETE FROM tags WHERE rel = ?1".to_string(),
            "UPDATE tracks SET born = 1 WHERE id = (SELECT track FROM files WHERE rel = ?1)".to_string(),
            shape("analysis"),
            "UPDATE analysis SET bpm = 120 WHERE rel = ?1".to_string(),
            shape("beat_this"),
            "DELETE FROM beat_this WHERE rel = ?1".to_string(),
            "INSERT INTO audiomuse (track, energy) SELECT track, 1 FROM files WHERE rel = ?1".to_string(),
        ];
        for q in &sql {
            let before = written();
            assert_eq!(cat.db().execute(q, [&rel]).unwrap(), 1, "{q}");
            assert!(written() > before, "{q}");
        }
        // AudioMuse is taken in whole: a DELETE with no WHERE, which SQLite would not go through row by row.
        let before = written();
        cat.replace_audiomuse(&[]).unwrap();
        assert!(written() > before, "the whole table emptied");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn the_crate_facts_are_read_beside_the_catalogue_not_under_its_lock() {
        let d = music();
        let cat = Arc::new(Catalogue::open(Some(&d.join("catalogue.sqlite")), vec![d.clone()]).unwrap());
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        // A writer in the middle of something long, as far as the read can tell.
        let lock = cat.db();
        let (c, (tell, told)) = (cat.clone(), std::sync::mpsc::channel());
        std::thread::spawn(move || tell.send(c.crate_facts_for_request().unwrap().len()));
        let read = told.recv_timeout(Duration::from_secs(20));
        drop(lock);
        assert_eq!(read, Ok(2));
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn the_crate_facts_before_are_let_go_before_the_new_ones_are_read() {
        let d = music();
        let cat = Arc::new(Catalogue::open(None, vec![d.clone()]).unwrap());
        crate::serve::view::StandInForTests::held_by(&cat);
        cat.walk_all();
        let before = Arc::downgrade(&cat.crate_facts_for_request().unwrap());
        assert_eq!(before.strong_count(), 1, "only what is kept holds them");
        cat.db().execute("UPDATE files SET bitrate = 320", []).unwrap();
        facts_grown_old(&cat);
        // In memory the read has only the catalogue's own connection: held here, it stops just before its first row.
        let lock = cat.db();
        let c = cat.clone();
        let reading = std::thread::spawn(move || c.crate_facts_for_request().unwrap().len());
        let waited = std::time::Instant::now();
        // (b) lets it go before its read: waited for; (a) holds it, as a moment shows.
        let patience = Duration::from_secs(if HOLD_OLD_WHILE_BUILDING { 1 } else { 20 });
        while before.strong_count() > 0 && waited.elapsed() < patience {
            std::thread::sleep(Duration::from_millis(5));
        }
        let gone = before.strong_count() == 0;
        drop(lock);
        assert_eq!(reading.join().unwrap(), 2);
        // SCENARIOS-S3.1: (a) holds the version before while the next is built (readers get it at once); one build at a time, so at
        // most two are held. (b) lets it go first, as 0.9.7 did.
        assert_eq!(gone, !HOLD_OLD_WHILE_BUILDING, "the version before held while the next is built: {HOLD_OLD_WHILE_BUILDING}");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn server_paths_are_linked_to_files_and_unseen_links_forgotten() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        let mut roots = Roots::default();
        let a = roots.locate(&cat, "/data/media/Music/A - B (2020)/01 One.mp3").unwrap();
        assert_eq!(a, (0, "A - B (2020)/01 One.mp3".to_string()));
        assert_eq!(roots.0, vec![(0, "/data/media/Music/".to_string())], "the root is learnt once");
        assert!(roots.locate(&cat, "/data/media/lidarr-music/X/01.mp3").is_none());
        cat.record_links("jellyfin", "lib", &[("t1".into(), 0, a.1.clone())], 100).unwrap();
        let ids = cat.track_ids("jellyfin", cratarr_domain::ids::FolderKey::of_row(0), &[a.1.clone(), "nope.mp3".into()]).unwrap();
        assert_eq!(ids, vec![Some("t1".to_string()), None]);
        assert_eq!(cat.forget_unseen("jellyfin", "lib", 101).unwrap(), 1);
        assert_eq!(cat.track_ids("jellyfin", cratarr_domain::ids::FolderKey::of_row(0), &[a.1]).unwrap(), vec![None]);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_playlists_rows_come_from_the_catalogue_in_order() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        let (one, two) = ("A - B (2020)/01 One.mp3".to_string(), "A - B (2020)/02 Two.flac".to_string());
        let db = cat.db();
        for (n, name, value) in [(0, "title", "One"), (1, "artist", "A"), (2, "artist", "Feat"), (3, "album", "B")] {
            db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, ?2, ?3, ?3, ?4)", params![one, n, name, value]).unwrap();
        }
        db.execute("UPDATE files SET duration_ms = 61500 WHERE rel = ?1", params![one]).unwrap();
        drop(db);
        cat.record_links("jellyfin", "lib", &[("t1".into(), 0, one.clone())], 100).unwrap();
        let rows = cat.file_rows("jellyfin", cratarr_domain::ids::FolderKey::of_row(0), &[two.clone(), one.clone(), "gone.mp3".into()]).unwrap();
        assert_eq!(rows.len(), 3, "one row per line, in the playlist's order");
        assert_eq!(rows[0], FileRow::default(), "a file without tags or a link has no facts");
        assert_eq!(
            rows[1],
            FileRow {
                track_id: Some("t1".into()),
                title: Some("One".into()),
                artist: Some("A".into()),
                album: Some("B".into()),
                duration_ms: Some(61500),
                ..FileRow::default()
            },
            "the first value of a tag that has several"
        );
        assert_eq!(rows[2], FileRow::default());
        // Its tempo: the BPM tag, else the analysis' while the file is as analysed, rounded.
        let db = cat.db();
        db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, 0, 'bpm', 'bpm', '92,5')", params![two]).unwrap();
        db.execute(
            "INSERT INTO analysis (folder, rel, size, mtime, version, bpm, analysed_at) SELECT folder, rel, size, mtime, 1, 136.97, 0 FROM files WHERE rel = ?1",
            params![one],
        )
        .unwrap();
        drop(db);
        let rows = cat.file_rows("jellyfin", cratarr_domain::ids::FolderKey::of_row(0), &[two.clone(), one.clone()]).unwrap();
        assert_eq!((rows[0].bpm, rows[1].bpm), (Some(93), Some(137)));
        // A whole decode's length where the header said otherwise; an early-stopped decode gives nothing; old rows
        // (complete unknown) keep the header's length.
        let length = |complete: Option<bool>, secs: f64| {
            cat.db().execute("UPDATE analysis SET duration_secs = ?2, complete = ?3 WHERE rel = ?1", params![one, secs, complete]).unwrap();
            let r = cat.file_rows("jellyfin", cratarr_domain::ids::FolderKey::of_row(0), &[one.clone()]).unwrap().remove(0);
            (r.duration_ms, r.bpm)
        };
        assert_eq!(length(Some(true), 408.2), (Some(408_200), Some(137)));
        assert_eq!(length(Some(false), 7.2), (Some(61_500), None));
        assert_eq!(length(None, 7.2), (Some(61_500), Some(137)));
        cat.db().execute("UPDATE analysis SET mtime = mtime + 1 WHERE rel = ?1", params![one]).unwrap();
        assert_eq!(cat.file_rows("jellyfin", cratarr_domain::ids::FolderKey::of_row(0), &[one.clone()]).unwrap()[0].bpm, None, "a file changed since its analysis");
        std::fs::remove_dir_all(&d).ok();
    }

    /// S6, P4: a playlist row's year is its file's date as a fact reads it: a tagger's placeholder (the real library's 0001) is
    /// none, never the year 1; a year somebody wrote on purpose, an opera's 1870, stays.
    #[test]
    fn a_playlist_row_shows_no_year_for_a_placeholder_date() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        let (one, two) = ("A - B (2020)/01 One.mp3".to_string(), "A - B (2020)/02 Two.flac".to_string());
        let db = cat.db();
        db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, 0, 'date', 'date', '0001-01-01')", params![one]).unwrap();
        db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (0, ?1, 0, 'originaldate', 'originaldate', '1870')", params![two]).unwrap();
        drop(db);
        let rows = cat.file_rows("jellyfin", cratarr_domain::ids::FolderKey::of_row(0), &[one, two]).unwrap();
        assert_eq!((rows[0].year, rows[1].year), (None, Some(1870)), "a placeholder is no year; 1870 is one");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn crates_see_a_folders_files_newest_first_and_map_server_ids_to_files() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        let (one, two) = ("A - B (2020)/01 One.mp3".to_string(), "A - B (2020)/02 Two.flac".to_string());
        // Two seen later than One.
        let db = cat.db();
        db.execute("INSERT INTO tracks (born) VALUES (100), (200)", []).unwrap();
        db.execute("UPDATE files SET track = (SELECT id FROM tracks WHERE born = 100) WHERE rel = ?1", params![one]).unwrap();
        db.execute("UPDATE files SET track = (SELECT id FROM tracks WHERE born = 200) WHERE rel = ?1", params![two]).unwrap();
        drop(db);
        assert_eq!(cat.files_newest_first().unwrap(), vec![(0, two.clone(), Some(200)), (0, one.clone(), Some(100))]);
        cat.record_links("jellyfin", "lib", &[("t1".into(), 0, one.clone())], 100).unwrap();
        let found = cat.lines_of("jellyfin", &["t1".into(), "unknown".into()]).unwrap();
        assert_eq!(found, [one].into_iter().collect(), "unknown ids are left out");
        std::fs::remove_dir_all(&d).ok();
    }

    /// 0101 point 1 (the owner, 2026-11-04): a folder keeps its id for life. A folder added, wherever it is asked for in
    /// the list, takes a new id and moves no other; one taken out moves no other either; the ids and the tracks under
    /// them stay put, so what names a folder by its id (album ids, Subsonic's folders, the journal) never points
    /// elsewhere.
    #[test]
    fn a_folder_keeps_its_id_for_life_whatever_comes_and_goes() {
        let (a, b, c) = (music(), music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let in_b = cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3").unwrap();
        let ids = |cat: &Catalogue| [&a, &b, &c].map(|p| cat.folders().id_of(p).map(cratarr_domain::ids::FolderKey::number));
        // Asked for first, the new one still comes after the others.
        cat.set_folders(vec![c.clone(), a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        assert_eq!(ids(&cat), [Some(0), Some(1), Some(2)]);
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3"), Some(in_b), "b's tracks where they were");
        // The first taken out: no other moves up into its place.
        cat.set_folders(vec![b.clone(), c.clone()]).unwrap();
        assert_eq!(ids(&cat), [None, Some(1), Some(2)]);
        assert_eq!(cat.folders().first().map(|(id, _)| id.number()), Some(1), "lines start from the first in use");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3"), Some(in_b));
        // And back: its own id again.
        cat.set_folders(vec![a.clone(), b.clone(), c.clone()]).unwrap();
        assert_eq!(ids(&cat), [Some(0), Some(1), Some(2)]);
        assert_eq!(cat.status().unwrap().files, 6);
        for d in [&a, &b, &c] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    #[test]
    fn changing_a_folder_drops_only_its_rows() {
        let (a, b) = (music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        assert_eq!(cat.status().unwrap().files, 4);
        cat.set_folders(vec![a.clone()]).unwrap();
        assert_eq!(cat.status().unwrap().files, 2);
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }

    #[test]
    fn a_folder_that_moved_with_its_files_keeps_its_rows() {
        let a = music();
        let cat = Catalogue::open(None, vec![a.clone()]).unwrap();
        cat.walk_all();
        let moved = a.with_extension("moved");
        std::fs::rename(&a, &moved).unwrap();
        cat.set_folders(vec![moved.clone()]).unwrap();
        assert_eq!(cat.status().unwrap().files, 2, "same files under the new path: nothing to read again");
        let empty = moved.with_extension("empty");
        std::fs::create_dir_all(&empty).unwrap();
        cat.set_folders(vec![empty.clone()]).unwrap();
        assert_eq!(cat.status().unwrap().files, 0, "different files: the rows go");
        std::fs::remove_dir_all(&moved).ok();
        std::fs::remove_dir_all(&empty).ok();
    }

    /// A mount is changed first, so a start finds its library not there and parks it, and Settings names the new place afterwards:
    /// taken for a new folder, every file of it read as new and every id it held lost. A copy of a folder is another matter: the one
    /// parked still holds its files, so it stays what it is, to come back.
    #[test]
    fn a_folder_renamed_first_and_named_after_keeps_its_id_and_its_tracks() {
        let (a, b) = (music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3").unwrap();
        let renamed = b.with_extension("renamed");
        std::fs::rename(&b, &renamed).unwrap();
        cat.set_folders(vec![a.clone()]).unwrap();
        cat.set_folders(vec![a.clone(), renamed.clone()]).unwrap();
        assert_eq!(cat.folders().id_of(&renamed).map(cratarr_domain::ids::FolderKey::number), Some(1), "its own id");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3"), Some(one), "and its rows");

        cat.set_folders(vec![a.clone()]).unwrap();
        let copy = renamed.with_extension("copy");
        std::fs::create_dir_all(copy.join("A - B (2020)")).unwrap();
        for file in ["01 One.mp3", "02 Two.flac"] {
            std::fs::copy(renamed.join("A - B (2020)").join(file), copy.join("A - B (2020)").join(file)).unwrap();
        }
        cat.set_folders(vec![a.clone(), copy.clone()]).unwrap();
        assert_eq!(cat.folders().id_of(&copy).map(cratarr_domain::ids::FolderKey::number), Some(2), "a folder of its own");
        cat.set_folders(vec![a.clone(), copy.clone(), renamed.clone()]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3"), Some(one), "the one parked comes back as itself");
        for d in [&a, &renamed, &copy] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    /// SCENARIOS-S4 S4.14's orphans (0.19, red first; 57 on production, their file rows gone with a folder forgotten before 10-15's
    /// parking): a track no file row holds is retired at the next pass, as one whose last file went is; its id never given again.
    /// Never one a row still holds: a file gone a while (within `GONE_KEEP_SECS`), or under a parked folder.
    #[test]
    fn a_track_no_file_row_holds_retires() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        cat.db()
            .execute_batch(&format!(
                "INSERT INTO tracks (id, born) VALUES (1, 0), (2, 0), (3, 0);
                 INSERT INTO files (folder, rel, size, mtime, state, track, gone_at) VALUES (0, 'gone.flac', 1, 1, 1, 2, {});
                 INSERT INTO files (folder, rel, size, mtime, state, track) VALUES (-1, 'parked.flac', 1, 1, 1, 3);",
                now()
            ))
            .unwrap();
        cat.identify().unwrap();
        let retired = |t: i64| cat.db().query_row("SELECT retired_at IS NOT NULL FROM tracks WHERE id = ?1", [t], |r| r.get::<_, bool>(0)).unwrap();
        assert!(retired(1), "no file row holds it: retired");
        assert!(!retired(2), "its file gone a moment ago: kept, a move may claim it");
        assert!(!retired(3), "its file under a parked folder: kept, the folder may come back");
        cat.identify().unwrap();
        assert!(retired(1) && !retired(2) && !retired(3), "a second pass the same");
    }

    /// The same-answers run of 0.19 (2026-12-03): a record retires when its last track does, wherever that track retires (here a
    /// pass's files gone too long), not only where `assign_records` runs: with S4.14's orphans retired a whole build no longer runs
    /// it, and 8 records whose every track retired stayed live (0.18.8 retired them; Discover's was_until). One live track keeps
    /// its record.
    #[test]
    fn a_record_retires_with_its_last_track_wherever_it_retires() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let long_ago = now() - GONE_KEEP_SECS - 100;
        cat.db()
            .execute_batch(&format!(
                "INSERT INTO records (id, born, title) VALUES (10, 1, 'All gone'), (11, 1, 'One left');
                 INSERT INTO tracks (id, born, record) VALUES (1, 0, 10), (2, 0, 10), (3, 0, 11), (4, 0, 11);
                 INSERT INTO files (folder, rel, size, mtime, state, track, gone_at) VALUES
                   (0, 'a.flac', 1, 1, 1, 1, {long_ago}), (0, 'b.flac', 1, 1, 1, 2, {long_ago}), (0, 'c.flac', 1, 1, 1, 3, {long_ago});
                 INSERT INTO files (folder, rel, size, mtime, state, track) VALUES (0, 'd.flac', 1, 1, 1, 4);"
            ))
            .unwrap();
        cat.identify().unwrap();
        let track_retired = |t: i64| cat.db().query_row("SELECT retired_at IS NOT NULL FROM tracks WHERE id = ?1", [t], |r| r.get::<_, bool>(0)).unwrap();
        assert!(track_retired(1) && track_retired(2) && track_retired(3) && !track_retired(4), "the gone tracks retired, the held one kept");
        let record_retired = |r: i64| cat.db().query_row("SELECT retired_at IS NOT NULL FROM records WHERE id = ?1", [r], |x| x.get::<_, bool>(0)).unwrap();
        assert!(record_retired(10), "its every track retired: the record retires with the last");
        assert!(!record_retired(11), "a track of it still lives: the record lives");
    }

    /// A1: a place stands in for a file in these tables, so a new one left out of `FILE_TABLES` stays where its file left, as a
    /// waveform once did. `handovers` is the one that is not a file's: it is a promise about a place a file is on its way to, kept
    /// through what lies there now going, and taken along it would be gone before the file came. It goes by the folder's id, which
    /// is for life, so a parked folder finds it on its return, and it ends by itself within the day. `changed_files` (S4.14) is
    /// what changed, not a file's: a move marks the old place and the new one itself (its triggers), and a mark left where a file
    /// went builds that folder once more, as it should.
    #[test]
    fn every_table_by_folder_and_path_goes_with_its_file() {
        const OF_NO_FILE: [&str; 2] = ["handovers", "changed_files"];
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let tables: Vec<String> = {
            let db = cat.db();
            let mut st = db
                .prepare(
                    "SELECT m.name FROM sqlite_master m WHERE m.type = 'table'
                       AND EXISTS (SELECT 1 FROM pragma_table_info(m.name) WHERE name = 'folder')
                       AND EXISTS (SELECT 1 FROM pragma_table_info(m.name) WHERE name = 'rel') ORDER BY m.name",
                )
                .unwrap();
            st.query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
        };
        for table in &tables {
            assert!(FILE_TABLES.contains(&table.as_str()) || OF_NO_FILE.contains(&table.as_str()), "{table} goes by folder and path: add it to FILE_TABLES, or say why not");
        }
        let named: Vec<&str> = FILE_TABLES.iter().chain(&OF_NO_FILE).copied().collect();
        assert_eq!(named.len(), tables.len(), "a table named is a table there: {named:?} against {tables:?}");
    }

    /// A library's cover files are parked with it and go when it is forgotten, or they stay for good under an id nothing will hold.
    #[test]
    fn a_librarys_cover_files_go_where_it_goes() {
        let (a, b) = (music(), music());
        std::fs::write(b.join("A - B (2020)/cover.jpg"), b"a picture").unwrap();
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        let print = cat.cover_prints().unwrap();
        assert!(print.contains_key(&(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)".to_string())), "{print:?}");
        cat.set_folders(vec![a.clone()]).unwrap();
        assert!(!cat.cover_prints().unwrap().contains_key(&(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)".to_string())), "parked with its library");
        cat.set_folders(vec![a.clone(), b.clone()]).unwrap();
        assert_eq!(cat.cover_prints().unwrap(), print, "back with it");

        cat.set_folders(vec![a.clone()]).unwrap();
        std::fs::remove_dir_all(&b).unwrap();
        std::fs::create_dir_all(b.join("Other")).unwrap();
        std::fs::write(b.join("Other/01 Other.mp3"), b"other files at its path").unwrap();
        cat.set_folders(vec![a.clone(), b.clone()]).unwrap();
        assert_eq!(cat.folders().id_of(&b).map(cratarr_domain::ids::FolderKey::number), Some(2), "a new library");
        assert!(cat.cover_prints().unwrap().is_empty(), "nothing left of the one forgotten");
        for d in [&a, &b] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    /// A4: what no file answers for, each with where it lay and since when: a library out of use, a track with nothing but gone files,
    /// and one retired. A file gone beside another of its track is no track missing, and what a take took is not missing at all.
    #[test]
    fn the_missing_list_says_what_has_no_file_and_since_when() {
        let (a, b) = (music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let rel = "A - B (2020)/01 One.mp3";
        let (gone, other) = (cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), rel).unwrap(), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/02 Two.flac").unwrap());
        cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), rel, &[("title", "One"), ("artist", "A"), ("album", "B")]);
        std::fs::remove_file(a.join(rel)).unwrap();
        cat.walk_all();
        cat.set_folders(vec![a.clone()]).unwrap();
        let missing = cat.missing().unwrap();
        assert_eq!((missing.parked.len(), missing.parked[0].path.as_str(), missing.parked[0].files), (1, &*b.display().to_string(), 2));
        assert!(missing.parked[0].since.is_some(), "since when");
        assert_eq!(missing.gone.len(), 1);
        assert_eq!((missing.gone[0].track, missing.gone[0].title.as_deref(), missing.gone[0].album.as_deref(), missing.gone[0].rel.as_deref()), (gone, Some("One"), Some("B"), Some(rel)));
        assert!(missing.retired.is_empty());

        cat.gone_long_ago_for_tests();
        cat.identify().unwrap();
        let missing = cat.missing().unwrap();
        assert!(missing.gone.is_empty(), "its day over");
        assert_eq!(missing.retired.iter().map(|t| (t.track, t.title.as_deref())).collect::<Vec<_>>(), [(gone, Some("One"))], "it is remembered");
        cat.reconnect(gone, other).unwrap();
        assert!(cat.missing().unwrap().retired.is_empty(), "what was taken is not missing");
        for d in [&a, &b] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    /// SCENARIOS-LS LS02 (red first): Gone retires a track gone within its day at once, what it was kept and its gone row let go, its
    /// record with it; a track with a file stays as it is, and none named retires none.
    #[test]
    fn gone_tracks_retire_at_once_and_what_has_a_file_stays() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let rel = "A - B (2020)/01 One.mp3";
        let (one, two) = (cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), rel).unwrap(), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/02 Two.flac").unwrap());
        cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), rel, &[("title", "One"), ("artist", "A"), ("album", "B")]);
        std::fs::remove_file(d.join(rel)).unwrap();
        cat.walk_all();
        cat.identify().unwrap();
        assert!(!retired(&cat, one), "within its day: waiting");
        assert_eq!(cat.missing().unwrap().gone.iter().map(|t| t.track).collect::<Vec<_>>(), [one], "on the list");
        assert_eq!(cat.retire_gone(&[]).unwrap(), 0, "none named, none retired");
        assert_eq!(cat.retire_gone(&[one, two]).unwrap(), 1, "the gone one; the one with a file skipped");
        assert!(retired(&cat, one), "retired now, not after its day");
        assert!(!retired(&cat, two), "it has a file: as it was");
        assert_eq!(cat.remembered(one).unwrap().title.as_deref(), Some("One"), "what it was, kept");
        let rows_of = |t: i64| cat.db().query_row("SELECT count(*) FROM files WHERE track = ?1", [t], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((rows_of(one), rows_of(two)), (0, 1), "its gone row let go; the other's file kept");
        let missing = cat.missing().unwrap();
        assert!(missing.gone.is_empty(), "off the gone list");
        assert_eq!(missing.retired.iter().map(|t| t.track).collect::<Vec<_>>(), [one], "remembered with what it holds");
        assert_eq!(cat.retire_gone(&[one]).unwrap(), 0, "retired already: skipped");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A gone file with another of its track still here plays from that one: nothing is missing.
    #[test]
    fn a_file_gone_beside_another_of_its_track_is_no_track_missing() {
        let cat = tracks(6);
        let (_, second, _) = two_copies(&cat);
        cat.db().execute("UPDATE files SET gone_at = 1 WHERE rel = ?1", [&second.files[0].1]).unwrap();
        assert!(cat.missing().unwrap().gone.is_empty());
    }

    /// A5: a person's word, as a take: the old id leads to the track chosen, for good, and what names it is there to follow.
    #[test]
    fn a_track_reconnected_by_hand_is_taken_by_the_one_chosen() {
        let cat = tracks(2);
        file_of_track(&cat, "A/2.flac", 2);
        cat.db().execute("UPDATE tracks SET retired_at = 5, was_title = 'Gone', record = NULL WHERE id = 1", []).unwrap();
        cat.reconnect(1, 2).unwrap();
        assert_eq!(cat.moved_tracks().unwrap(), HashMap::from([(1, 2)]));
        assert_eq!(cat.tracks_to_follow().unwrap(), [(1, 2)]);
        assert_eq!(cat.track_of_source(crate::source::CRATARR, "tr-1"), Some(cratarr_domain::ids::TrackId::from_raw(2)), "an old id plays what took it");
        assert_eq!(cat.remembered(1).unwrap().title.as_deref(), Some("Gone"), "what it was stays");
        assert!(retired(&cat, 1));
    }

    /// One gone a while has its file's row still: that goes too, and comes to nothing when its day is over.
    #[test]
    fn a_track_gone_a_while_can_be_reconnected_and_lets_go_of_its_file() {
        let cat = tracks(2);
        file_of_track(&cat, "A/1.flac", 1);
        file_of_track(&cat, "B/2.flac", 2);
        cat.db().execute("UPDATE files SET gone_at = 1 WHERE track = 1", []).unwrap();
        cat.db().execute("UPDATE tracks SET was_title = NULL WHERE id = 1", []).unwrap();
        cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), "A/1.flac", &[("title", "Was")]);
        cat.reconnect(1, 2).unwrap();
        assert!(retired(&cat, 1));
        assert_eq!(cat.remembered(1).unwrap().title.as_deref(), Some("Was"), "read before its file went to the other");
        assert_eq!(cat.files_of(cratarr_domain::ids::TrackId::from_raw(2)).len(), 1, "the one to play");
    }

    #[test]
    fn a_track_is_reconnected_only_from_nothing_to_something() {
        let cat = tracks(4);
        file_of_track(&cat, "A/1.flac", 1);
        file_of_track(&cat, "A/2.flac", 2);
        cat.db().execute("UPDATE tracks SET retired_at = 5 WHERE id IN (3, 4)", []).unwrap();
        assert!(cat.reconnect(1, 2).is_err(), "it has a file");
        assert!(cat.reconnect(3, 3).is_err(), "itself");
        assert!(cat.reconnect(3, 4).is_err(), "onto one that has none");
        assert!(cat.reconnect(99, 2).is_err(), "not known");
        cat.reconnect(3, 2).unwrap();
        assert!(cat.reconnect(3, 1).is_err(), "taken already: a take stands");
        assert_eq!(cat.moved_tracks().unwrap(), HashMap::from([(3, 2)]));
    }

    /// A record of tracks all gone on goes with the last of them, as a take leaves it.
    #[test]
    fn a_record_whose_last_track_was_reconnected_retires() {
        let cat = tracks(2);
        cat.assign_records(&[album("Gone", &[1])]).unwrap();
        let record = record_of(&cat, 1).unwrap();
        cat.db().execute("UPDATE tracks SET retired_at = NULL WHERE id = 1", []).unwrap();
        file_of_track(&cat, "A/2.flac", 2);
        cat.reconnect(1, 2).unwrap();
        assert!(record_retired(&cat, record));
    }

    /// The review of the 0.19 fixes (2026-12-03): a reconnect that takes a record's last live track retires the record though its
    /// other tracks stay as retired rows (the zero-track rule alone left it live, the same gap as the same-answers run's 8).
    #[test]
    fn a_record_whose_last_live_track_was_reconnected_retires_with_its_retired_ones() {
        let cat = tracks(3);
        cat.assign_records(&[album("Gone", &[1, 3])]).unwrap();
        let record = record_of(&cat, 1).unwrap();
        cat.db().execute("UPDATE tracks SET retired_at = NULL WHERE id = 1", []).unwrap();
        cat.db().execute("UPDATE tracks SET retired_at = 5 WHERE id = 3", []).unwrap();
        file_of_track(&cat, "A/2.flac", 2);
        cat.reconnect(1, 2).unwrap();
        assert_eq!(record_of(&cat, 3), Some(record), "its retired track still holds it");
        assert!(record_retired(&cat, record), "no live track of it left: retired");
    }

    /// A3: a library out of use is forgotten by nobody's clock: however long it is parked, its rows wait, and it comes back as itself,
    /// the same ids on the same files, with nothing read again.
    #[test]
    fn a_library_parked_however_long_comes_back_as_itself() {
        let (a, b) = (music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3").unwrap();
        cat.set_folders(vec![a.clone()]).unwrap();
        let parked: Vec<(String, String)> = {
            let db = cat.db();
            let mut st = db.prepare("SELECT key, value FROM meta WHERE key LIKE 'parked:%'").unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
        };
        assert_eq!(parked.len(), 1, "since when it is parked is kept");
        let years_ago = now() - 10 * 365 * 24 * 3600;
        cat.db().execute("UPDATE meta SET value = ?2 WHERE key = ?1", params![parked[0].0, years_ago.to_string()]).unwrap();
        // Every start and every change of the libraries looks at it again.
        cat.set_folders(vec![a.clone()]).unwrap();
        let (rows, retired): (i64, i64) = cat.db().query_row("SELECT (SELECT count(*) FROM files WHERE folder < 0), (SELECT count(*) FROM tracks WHERE retired_at IS NOT NULL)", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((rows, retired), (2, 0), "its rows wait, and no track of it retires");
        cat.set_folders(vec![a.clone(), b.clone()]).unwrap();
        assert_eq!(cat.folders().id_of(&b).map(cratarr_domain::ids::FolderKey::number), Some(1), "its own id");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3"), Some(one), "its own track");
        for d in [&a, &b] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    /// A2 at the door: a file with no tags to speak of, moved and renamed, keeps its track by its size, time and length. Walked in
    /// two passes, as a `mv` is seen: gone from one place, new at another, with what the disk says of it unchanged.
    #[test]
    fn a_file_moved_and_renamed_with_no_tags_keeps_its_track() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3").unwrap();
        std::fs::create_dir_all(d.join("Elsewhere")).unwrap();
        std::fs::rename(d.join("A - B (2020)/01 One.mp3"), d.join("Elsewhere/first take.mp3")).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        assert_eq!(cat.identify().unwrap(), (1, 0), "recognised: no id given");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Elsewhere/first take.mp3"), Some(one));
        std::fs::remove_dir_all(&d).ok();
    }

    /// A file renamed or moved outside Cratarr is the same sound under another name: what was worked out of it goes with it, or its
    /// waveform is out of view until the pass has gone over it again, and what it left stays behind with nothing to say whose it is.
    #[test]
    fn a_file_moved_outside_cratarr_keeps_what_was_worked_out_of_its_sound() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let (one, _) = heard(&cat, 0);
        std::fs::rename(d.join("A - B (2020)"), d.join("A - B (2020) moved")).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        assert_eq!(cat.identify().unwrap(), (2, 0), "recognised");
        let moved = one.replace("A - B (2020)", "A - B (2020) moved");
        assert_eq!(cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(0), &moved).map(|a| a.waveform.len()), Some(cratarr_media::analysis::WAVEFORM_BINS), "its analysis, as it is the file it was");
        assert_eq!(parts_at(&cat, 0, &moved), (1, 1, 1), "its shape, beats and waveform in three bands");
        assert_eq!(parts_at(&cat, 0, &one), (0, 0, 0), "nothing left behind");
        let left: i64 = cat.db().query_row("SELECT count(*) FROM analysis WHERE rel = ?1", [&one], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_wind_s_tracks_are_found_at_once_as_one_by_one() {
        let a = music();
        let cat = Catalogue::open(None, vec![a.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/01 One.mp3").unwrap();
        let two = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A - B (2020)/02 Two.flac").unwrap();
        cat.record_links("jf", "music", &[("j-2".into(), 0, "A - B (2020)/02 Two.flac".into())], 1).unwrap();
        let (one, two) = (cratarr_rules::ids::song(one), cratarr_rules::ids::song(two));
        let each = |items: &[(&str, &str)]| -> Vec<(i64, String, Option<u64>)> {
            items
                .iter()
                .map_while(|(s, i)| {
                    let (folder, rel) = cat.file_of(cat.track_of_source(s, i)?)?;
                    let d = cat.duration_of(cratarr_domain::ids::FolderKey::of_row(folder), &rel);
                    Some((folder, rel, d))
                })
                .collect()
        };
        let asked = [("cratarr", two.as_str()), ("jf", "j-2"), ("cratarr", one.as_str()), ("jf", "j-unknown"), ("cratarr", one.as_str())];
        let found: Vec<(i64, String, Option<u64>)> = cat.files_of_sources(&asked).into_iter().map(|(_, mut files)| files.remove(0)).collect();
        assert_eq!(found, each(&asked));
        assert_eq!(found.len(), 3, "up to the first it has no file of: {found:?}");
        assert_eq!(found[1], (0, "A - B (2020)/02 Two.flac".to_string(), Some(200_000)), "a server's id, linked");
        assert!(cat.files_of_sources(&[]).is_empty());
        std::fs::remove_dir_all(&a).ok();
    }

    #[test]
    fn a_folder_that_reads_empty_keeps_its_rows_and_says_so_and_nothing_is_lost_when_it_is_back() {
        let d = music();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let rel = "A - B (2020)/01 One.mp3";
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), rel).unwrap();
        cat.record_links("jf", "music", &[("j-1".into(), 0, rel.into())], 1).unwrap();
        let (size, mtime): (i64, i64) = cat.db().query_row("SELECT size, mtime FROM files WHERE rel = ?1", [rel], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(0), rel, size as u64, mtime, &an_analysis(-3.0, 500)).unwrap();
        // The mount not up: a folder there, readable, nothing in it.
        let away = d.with_extension("away");
        let _ = std::fs::remove_dir_all(&away);
        std::fs::rename(&d, &away).unwrap();
        std::fs::create_dir_all(&d).unwrap();

        let problems = cat.walk_all();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains(&d.display().to_string()), "{problems:?}");
        assert_eq!(cat.status().unwrap().files, 2, "the library lists what it listed");
        assert_eq!(cat.track_of_source("jf", "j-1"), Some(cratarr_domain::ids::TrackId::from_raw(one)), "its links to the servers stand");
        let gone: i64 = cat.db().query_row("SELECT COUNT(*) FROM files WHERE gone_at IS NOT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(gone, 0, "so no day's wait runs out on them");
        cat.identify().unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), rel), Some(one));
        assert!(cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(0), rel).is_some());

        std::fs::remove_dir_all(&d).unwrap();
        std::fs::rename(&away, &d).unwrap();
        assert!(cat.walk_all().is_empty(), "back: nothing to say");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), rel), Some(one));
        assert!(cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(0), rel).is_some(), "nothing to analyse again");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_folder_that_was_never_anything_but_empty_is_no_problem() {
        let d = std::env::temp_dir().join(format!("cratarr-cat-empty-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        assert!(cat.walk_all().is_empty());
        std::fs::remove_dir_all(d).ok();
    }

    /// A folder of ten albums of ten tracks, `A00` first, read and given track ids.
    fn shelf() -> (PathBuf, Catalogue) {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let d = std::env::temp_dir().join(format!("cratarr-shelf-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for album in 0..10 {
            shelve(&d, album);
        }
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        (d, cat)
    }

    fn shelve(at: &Path, album: usize) {
        std::fs::create_dir_all(at.join(format!("A{album:02}"))).unwrap();
        for track in 0..10 {
            std::fs::write(at.join(format!("A{album:02}/{track:02}.mp3")), b"not really an mp3").unwrap();
        }
    }

    fn elsewhere(d: &Path) -> PathBuf {
        let e = d.with_extension("elsewhere");
        let _ = std::fs::remove_dir_all(&e);
        std::fs::create_dir_all(&e).unwrap();
        std::fs::write(e.join("kept.mp3"), b"another folder").unwrap();
        e
    }

    #[test]
    fn the_album_that_sorts_first_gone_from_a_parked_folder_forgets_nothing_else() {
        let (d, cat) = shelf();
        let other = elsewhere(&d);
        let track = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A05/03.mp3").unwrap();
        cat.set_folders(vec![other.clone()]).unwrap();
        std::fs::remove_dir_all(d.join("A00")).unwrap();
        cat.set_folders(vec![d.clone(), other.clone()]).unwrap();
        assert_eq!(cat.folders().id_of(&d).map(cratarr_domain::ids::FolderKey::number), Some(0), "its own id");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A05/03.mp3"), Some(track), "the rest of its rows came back with it");
        for d in [d, other] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    #[test]
    fn a_parked_folder_with_most_of_its_files_gone_is_another_folder() {
        let (d, cat) = shelf();
        let other = elsewhere(&d);
        cat.set_folders(vec![other.clone()]).unwrap();
        for album in 0..7 {
            std::fs::remove_dir_all(d.join(format!("A{album:02}"))).unwrap();
        }
        cat.set_folders(vec![d.clone(), other.clone()]).unwrap();
        assert_ne!(cat.folders().id_of(&d).map(cratarr_domain::ids::FolderKey::number), Some(0));
        for d in [d, other] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    #[test]
    fn a_mount_moved_with_an_album_lost_keeps_the_rest_of_its_rows() {
        let (d, cat) = shelf();
        let track = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A05/03.mp3").unwrap();
        let moved = d.with_extension("moved");
        let _ = std::fs::remove_dir_all(&moved);
        std::fs::rename(&d, &moved).unwrap();
        std::fs::remove_dir_all(moved.join("A00")).unwrap();
        cat.set_folders(vec![moved.clone()]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A05/03.mp3"), Some(track));
        std::fs::remove_dir_all(moved).ok();
    }

    /// Two libraries made by one template can hold the same album under the same names: what is first in the one is no
    /// proof that the other is the same library.
    #[test]
    fn a_folder_alike_in_its_first_albums_is_not_handed_another_folder_s_rows() {
        let (d, cat) = shelf();
        let alike = d.with_extension("alike");
        let _ = std::fs::remove_dir_all(&alike);
        shelve(&alike, 0);
        shelve(&alike, 1);
        cat.set_folders(vec![alike.clone()]).unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A00/00.mp3"), None, "those rows stay parked");
        assert_ne!(cat.folders().id_of(&alike).map(cratarr_domain::ids::FolderKey::number), Some(0));
        for d in [d, alike] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    #[test]
    fn a_mount_not_up_when_its_library_is_switched_on_forgets_nothing() {
        let (d, cat) = shelf();
        let other = elsewhere(&d);
        let track = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A00/00.mp3").unwrap();
        cat.set_folders(vec![other.clone()]).unwrap();
        // A folder there, as a mount point is, and nothing in it.
        let away = d.with_extension("away");
        let _ = std::fs::remove_dir_all(&away);
        std::fs::rename(&d, &away).unwrap();
        std::fs::create_dir_all(d.join(".cratarr-trash")).unwrap();
        cat.set_folders(vec![d.clone(), other.clone()]).unwrap();
        assert_eq!(cat.folders().id_of(&d).map(cratarr_domain::ids::FolderKey::number), Some(0));
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A00/00.mp3"), Some(track), "its rows are its own again");
        assert_eq!(cat.walk_all().len(), 1, "said so");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A00/00.mp3"), Some(track), "and the walk keeps them");
        for d in [d, other, away] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    #[test]
    fn a_folder_out_of_use_is_parked_and_comes_back_with_its_track_ids() {
        let (a, b) = (music(), music());
        let cat = Catalogue::open(None, vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        let one = cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3").unwrap();
        let own = cratarr_rules::ids::song(one);
        assert_eq!(cat.track_of_source("cratarr", &own), Some(cratarr_domain::ids::TrackId::from_raw(one)), "Cratarr's own ids need no links");
        assert_eq!(cat.track_of_source("cratarr", "al-x"), None);
        cat.set_meta("full-folders:jf", "as at the last full listing");
        cat.set_folders(vec![a.clone(), b.clone()]).unwrap();
        assert!(cat.meta("full-folders:jf").is_some(), "the same folders: nothing to list again");
        // Out of use (its source switched off): parked, not counted, not forgotten.
        cat.set_folders(vec![a.clone()]).unwrap();
        assert_eq!(cat.status().unwrap().files, 2, "only the folder in use counts");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3"), None);
        assert_eq!(cat.track_of_source("cratarr", &own), None, "a parked track does not play");
        // Back, whatever its place in the list asked: under its own folder id, with the same track id, and the servers
        // list again.
        cat.set_folders(vec![b.clone(), a.clone()]).unwrap();
        assert_eq!(cat.folders().id_of(&b).map(cratarr_domain::ids::FolderKey::number), Some(1), "its own id for life");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A - B (2020)/01 One.mp3"), Some(one), "the same id after the break");
        assert_eq!(cat.meta("full-folders:jf"), None, "links checked again after a break");
        assert_eq!(cat.status().unwrap().files, 4);
        // Parked, then other files at that path: forgotten, and back as a new folder with an id never given before.
        cat.set_folders(vec![a.clone()]).unwrap();
        std::fs::remove_dir_all(&b).unwrap();
        std::fs::create_dir_all(b.join("X")).unwrap();
        std::fs::write(b.join("X/other.mp3"), "x").unwrap();
        cat.set_folders(vec![a.clone(), b.clone()]).unwrap();
        cat.walk_all();
        assert_eq!(cat.folders().id_of(&b).map(cratarr_domain::ids::FolderKey::number), Some(2), "its old id is never given again");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(2), "A - B (2020)/01 One.mp3"), None, "those files are gone: their rows with them");
        assert_eq!(cat.status().unwrap().files, 3);
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }
}
