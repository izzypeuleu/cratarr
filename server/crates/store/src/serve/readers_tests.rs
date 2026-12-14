//! SCENARIOS-S4 S4.5: a read never waits on the writer. The library and the catalogue on files (in memory a store has no readers),
//! their writers held on another thread as a long write holds them; each read answers beside it, the library's SQL functions on
//! its reader too (`index_rows` asks `cratarr_various`).

use std::time::{Duration, Instant};

use crate::catalogue::Catalogue;
use crate::catalogue::identity::Ref;
use crate::serve::library::Library;

/// How long the writers are held: a read that waits for them takes at least this.
const HELD: Duration = Duration::from_secs(3);

#[test]
fn reads_answer_while_a_write_holds_the_writer() {
    let dir = std::env::temp_dir().join(format!("cratarr-s45-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let lib = Library::open(Some(&dir.join("library.sqlite"))).unwrap();
    let cat = Catalogue::open(Some(&dir.join("catalogue.sqlite")), Vec::new()).unwrap();
    let (held, go) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        s.spawn(|| {
            let (_l, _c) = (lib.writer_for_tests(), cat.writer_for_tests());
            held.send(()).unwrap();
            std::thread::sleep(HELD);
        });
        go.recv().unwrap();
        let reads: [(&str, &dyn Fn() -> anyhow::Result<()>); 8] = [
            ("index_rows", &|| lib.index_rows().map(drop)),
            ("songs_by_id", &|| lib.songs_by_id(&["s1".into()]).map(drop)),
            ("album_names", &|| lib.album_names("a1").map(drop)),
            ("copies_of", &|| lib.copies_of("a1").map(drop)),
            ("files_of_record", &|| lib.files_of_record("a1").map(drop)),
            ("references_of", &|| cat.references_of("album:1").map(drop)),
            ("subject_of", &|| cat.subject_of(&Ref::new("musicbrainz", "release", "r1")).map(drop)),
            // S4.12: the pass's check held the catalogue's writer up to 40 s in the gate (speed-7*), though it only reads.
            ("records_unsettled", &|| {
                cat.records_unsettled();
                Ok(())
            }),
        ];
        for (name, read) in reads {
            let at = Instant::now();
            read().unwrap_or_else(|e| panic!("{name}: {e:#}"));
            assert!(at.elapsed() < Duration::from_secs(1), "{name} waited {:?} for the writer", at.elapsed());
        }
    });
    std::fs::remove_dir_all(&dir).ok();
}
