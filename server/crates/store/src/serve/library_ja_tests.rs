//! SCENARIOS-JA wired: a file's ARTISTS holding the others joined is read through the one rule (`FolderRules::artists_listed`) by
//! the library's build, so the record is by the two and no artist of the joined name is built; backed, it stays.

use super::testing::*;
use super::*;

const JOINED: [(&str, &str); 5] = [
    ("title", "Do Dekor"),
    ("album", "Sound Of The Sky"),
    ("artists", "Susumu Yokota"),
    ("artists", "Rothko"),
    ("artists", "Susumu Yokota & Rothko"),
];

fn keys(names: &[&str]) -> std::collections::BTreeSet<String> {
    names.iter().map(|n| cratarr_domain::identity::artist_key(n)).collect()
}

/// What one file's song credits, read by these rules.
fn credited(tags: &[(&str, &str)], rules: &FolderRules) -> Vec<String> {
    song(&row(1, "Yokota Rothko/01 Do Dekor.flac", tags), FolderKey::of_row(0), rules).files_credit.names
}

/// The artists the library holds after a build of that one file by these rules.
fn built(tags: &[(&str, &str)], rules: &FolderRules) -> Vec<String> {
    let folders = vec![in_folder(0, vec![row(1, "Yokota Rothko/01 Do Dekor.flac", tags)])];
    let lib = Library::open(None).unwrap();
    lib.build(&folders, rules).unwrap();
    let w = lib.writer_for_tests();
    let mut st = w.prepare("SELECT name FROM artists ORDER BY name").unwrap();
    st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(Result::unwrap).collect()
}

/// JA.1: nothing backs the joined value: the record is by the two, and the build holds no artist of the joined name.
#[test]
fn an_unbacked_join_is_no_artist_after_the_build() {
    let rules = FolderRules::default();
    assert_eq!(credited(&JOINED, &rules), ["Susumu Yokota", "Rothko"]);
    let names = built(&JOINED, &rules);
    assert!(!names.iter().any(|n| n == "Susumu Yokota & Rothko"), "{names:?}");
    assert!(names.iter().any(|n| n == "Susumu Yokota") && names.iter().any(|n| n == "Rothko"), "{names:?}");
}

/// JA.2 (b): Simon & Garfunkel tied to a source's artist stays, with the two.
#[test]
fn a_tied_join_stays() {
    let tags = [("title", "The Boxer"), ("artists", "Paul Simon"), ("artists", "Art Garfunkel"), ("artists", "Simon & Garfunkel")];
    let rules = FolderRules::default().with_backed((keys(&["Simon & Garfunkel"]), Default::default()));
    assert_eq!(credited(&tags, &rules), ["Paul Simon", "Art Garfunkel", "Simon & Garfunkel"]);
    assert!(built(&tags, &rules).iter().any(|n| n == "Simon & Garfunkel"));
    // Untied too, it is no join: "Simon & Garfunkel" is the two's surnames, a partial match (JA.3: never a join by one).
    assert_eq!(credited(&tags, &FolderRules::default()), ["Paul Simon", "Art Garfunkel", "Simon & Garfunkel"], "a partial match, no join");
}

/// JA.2 (c): an artist of the joined name a hand credited whole on a record stays.
#[test]
fn a_join_credited_whole_by_a_hand_stays() {
    let rules = FolderRules::default().with_backed((Default::default(), keys(&["Susumu Yokota & Rothko"])));
    assert_eq!(credited(&JOINED, &rules), ["Susumu Yokota", "Rothko", "Susumu Yokota & Rothko"]);
}

/// JA.2 (a): an id in the files naming it, one for one with ARTISTS, keeps it; ids not one for one back nothing.
#[test]
fn a_join_the_files_give_an_id_stays() {
    let ids = "00000000-0000-4000-8000-0000000000a1;00000000-0000-4000-8000-0000000000a2;00000000-0000-4000-8000-0000000000a3";
    let mut tags = JOINED.to_vec();
    tags.push(("musicbrainz_artistid", ids));
    assert_eq!(credited(&tags, &FolderRules::default()).len(), 3);
    let mut two = JOINED.to_vec();
    two.push(("musicbrainz_artistid", "00000000-0000-4000-8000-0000000000a1;00000000-0000-4000-8000-0000000000a2"));
    assert_eq!(credited(&two, &FolderRules::default()), ["Susumu Yokota", "Rothko"], "two ids for three names: none pairs");
}
