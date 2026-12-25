//! The crates' facts as the whole server builds them: the record's words merged into them (`base::app::words::build`), the library built
//! again for the genres that makes. What that holds in memory is counted (`cratarr_test_utils::held`): after one new album the server's
//! rose by 160 MB, twice (2026-12-24).

use std::sync::Arc;

use super::every_copy::{Copies, two_copies};
use cratarr_core::run::job::{Builder, Job};
use cratarr_domain::ids::FolderKey;
use cratarr_records::app::works::{Person, Stored, TrackWorks};
use cratarr_rules::crates::{CLASSICAL, Facts};
use cratarr_test_utils::held::held;

/// A record's words are read for the merge as it comes to it. Every record's at once held each file's words a second time.
#[test]
fn the_words_are_merged_a_record_at_a_time() {
    const FILES: i64 = 200;
    let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
    let word = "x".repeat(2000);
    let mut facts: Vec<Facts> = (0..FILES).map(|track| Facts { rel: format!("line {track}"), track: Some(track), tags: cratarr_rules::crates::word_list([word.as_str()]), ..Facts::default() }).collect();
    let album_of = (0..FILES).map(|track| (cratarr_rules::ids::song(track), cratarr_library::ids::record(track / 10))).collect();
    let ((), most, kept) = held(|| cratarr_base::app::words::build(&serve, &album_of, &mut facts).unwrap());
    let words = FILES as usize * word.len();
    assert!(most - kept < words / 2, "beside what it makes the merge held {} bytes, every file's words being {words}", most - kept);
}

/// A record of two copies on a server whose facts take from the app what the whole server's do.
fn served(name: &str) -> Copies {
    let c = two_copies(name, true);
    c.serve.set_facts_from(Arc::new(super::app_served::AppFacts));
    c
}

/// The facts and the library built in turn, as their jobs do, until neither is due: each version of the facts that made. The index
/// Classical is read from is one for the whole process, so a test here has a process of its own (nextest's way).
fn versions(c: &Copies) -> Vec<Arc<Vec<Facts>>> {
    let (cat, job) = (c.serve.catalogue(), Job::for_tests());
    // Past every wait between two builds of the facts.
    let now = cratarr_store::app::moment::now_secs() + 3600;
    let mut made: Vec<Arc<Vec<Facts>>> = cat.crate_facts_kept().into_iter().collect();
    let kept = made.len();
    for _ in 0..6 {
        c.serve.refresh(Builder::Job(job)).unwrap();
        let Some(why) = cat.facts_due(now).unwrap() else { return made.split_off(kept) };
        let facts = cat.build_crate_facts(&job, why).unwrap();
        if !made.iter().any(|m| Arc::ptr_eq(m, &facts)) {
            made.push(facts);
        }
    }
    panic!("the facts and the library are due again and again");
}

/// Every file of the record given this genre, by hand on the disk as it were, and found by a pass.
fn retagged(c: &Copies, genre: &str) {
    let cat = c.serve.catalogue();
    for (folder, rel, title, number) in [(0, "Kept/01 One.flac", "One", "1"), (0, "Kept/02 Two.flac", "Two", "2"), (1, "Waiting/one.mp3", "One", "1"), (1, "Waiting/two.mp3", "Two", "2")] {
        let tags = [("album", "Both Shores"), ("albumartist", "The Band"), ("artist", "The Band"), ("title", title), ("tracknumber", number), ("musicbrainz_albumid", "release-1"), ("genre", genre)];
        cat.tag_for_tests(FolderKey::of_row(folder), rel, &tags);
    }
    cat.changed_outside_pass();
}

fn genres(facts: &[Facts]) -> Vec<&str> {
    facts.iter().flat_map(|f| &f.genres).map(|g| &**g).collect()
}

/// The facts' build hands the library every record's genres, and the library is built again for them: of what the facts read only
/// Classical asks a record's genres, so that build is no reason to build them again. It was, for the very same facts.
#[test]
fn a_records_new_genre_builds_the_facts_once() {
    let c = served("facts-once");
    let first = versions(&c);
    assert_eq!(first.iter().map(|f| genres(f)).collect::<Vec<_>>(), [["Rock", "Rock"]], "at the start, one version");
    retagged(&c, "Jazz");
    let then = versions(&c);
    assert_eq!(then.iter().map(|f| genres(f)).collect::<Vec<_>>(), [["Jazz", "Jazz"]], "and one for the record's new genre");
    let shown = c.serve.library.work_albums().unwrap();
    assert_eq!(shown.iter().map(|a| a.genres.clone()).collect::<Vec<_>>(), [["Jazz"]], "which the library shows");
}

/// What the facts do read of it: a record whose new genre makes it a classical one is classical in the facts too.
#[test]
fn a_record_its_new_genre_makes_classical_is_so_in_the_facts() {
    let c = served("facts-classical");
    let played = Stored { performed: true, tracks: vec![TrackWorks { recording: None, disc: 1, position: 1, works: vec!["work-1".into()] }], ..Stored::default() };
    let composer = [Person { mbid: "composer-1".into(), name: "A Composer".into(), sort_name: None }];
    let work = ("work-1".to_string(), "Sonata".to_string(), serde_json::to_string(&composer).unwrap(), None);
    c.serve.userdata.set_mb_release("release-1", Some(&serde_json::to_string(&played).unwrap()), &[work], 1).unwrap();
    let classical = |facts: &[Facts]| facts.iter().map(|f| f.release_types.iter().any(|t| &**t == CLASSICAL)).collect::<Vec<_>>();
    retagged(&c, "Jazz");
    assert_eq!(versions(&c).last().map(|f| classical(f)), Some(vec![false, false]));
    retagged(&c, "Classical");
    assert_eq!(versions(&c).last().map(|f| classical(f)), Some(vec![true, true]), "its works were read, and its genre is one of Classical's now");
    retagged(&c, "Jazz");
    assert_eq!(versions(&c).last().map(|f| classical(f)), Some(vec![false, false]), "and no longer");
}

/// What a service says of a record while the library is built for its genres is not taken for read with them: the facts are due for it
/// at its own time, and have it then.
#[test]
fn a_word_harvested_beside_a_new_genre_reaches_the_facts() {
    let c = served("facts-harvested");
    versions(&c);
    retagged(&c, "Jazz");
    let (cat, job) = (c.serve.catalogue(), Job::for_tests());
    c.serve.refresh(Builder::Job(job)).unwrap();
    let why = cat.facts_due(cratarr_store::app::moment::now_secs() + 3600).unwrap().expect("due for the files' new genre");
    let jazz = cat.build_crate_facts(&job, why).unwrap();
    let heard = [cratarr_store::userdata::words::RawWord { word: "Shoegaze".into(), kind: "style".into(), weight: 1.0 }];
    c.serve.userdata.set_words(&format!("album:{}", c.album), "discogs", &heard, true, 1).unwrap();
    // The library built for the genres those facts gave it.
    c.serve.refresh(Builder::Job(job)).unwrap();
    let now = cratarr_store::app::moment::now_secs();
    if let Some(why) = cat.facts_due(now).unwrap() {
        assert!(Arc::ptr_eq(&cat.build_crate_facts(&job, why).unwrap(), &jazz), "the genres alone, and they stand");
    }
    assert_eq!(cat.facts_due(now).unwrap(), None, "a service's word waits its time");
    let why = cat.facts_due(now + 3600).unwrap().expect("due for the word once that has passed");
    let facts = cat.build_crate_facts(&job, why).unwrap();
    assert!(facts.iter().all(|f| f.styles.iter().any(|s| &**s == "Shoegaze")), "{:?}", facts.iter().map(|f| &f.styles).collect::<Vec<_>>());
}
