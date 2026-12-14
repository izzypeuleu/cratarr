//! SCENARIOS-S3 H1.3 (SRV-1): the catalogue's reads go through its readers, so a read answers while a job holds its writer.

use std::sync::Barrier;
use std::time::{Duration, Instant};

use super::*;
use cratarr_catalogue::tags;

/// A folder of the test's own.
fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cratarr-h1-catalogue-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// H1's red for the catalogue (500 ms here against the job's 1.5 s, so a slow machine can't fail it). RED before H1: these reads
/// were on the writer (`read_own_with`, `read_own_blocking`) and waited the job out. With H1 they answer from a reader, with
/// what was committed.
#[test]
fn the_catalogues_reads_answer_while_a_job_holds_its_writer() {
    let d = dir("writer-held");
    let music = d.join("music");
    std::fs::create_dir_all(&music).unwrap();
    tags::fixtures::flac(&music, "01");
    let cat = Catalogue::open(Some(&d.join("catalogue.sqlite")), vec![music.clone()]).unwrap();
    cat.walk_all();
    let (folder, rel): (i64, String) = cat.reader().unwrap().query_row("SELECT folder, rel FROM files LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    let holding = Barrier::new(2);
    std::thread::scope(|s| {
        s.spawn(|| {
            let _job = cat.db();
            holding.wait();
            std::thread::sleep(Duration::from_millis(1_500));
        });
        holding.wait();
        let t = Instant::now();
        assert!(cat.has_file(cratarr_domain::ids::FolderKey::of_row(folder), &rel), "the walked file, read beside the job");
        assert!(cat.file_stamp(cratarr_domain::ids::FolderKey::of_row(folder), &rel).is_some(), "its size and time");
        assert!(cat.analysis_of(cratarr_domain::ids::FolderKey::of_row(folder), &rel).is_none(), "not analysed");
        assert!(cat.due_for_read(0).is_ok());
        assert!(cat.hand_name(cratarr_domain::ids::ArtistId::from_raw(1)).is_ok());
        assert!(t.elapsed() < Duration::from_millis(500), "the reads waited {:?} for the job's writer", t.elapsed());
    });
    drop(cat);
    std::fs::remove_dir_all(&d).ok();
}
