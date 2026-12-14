//! The walk's guard (CU17, LS6; R19, R19a; AMENDMENTS 2026-11-21 19:10): a walk of a folder that misses more than a tenth of its
//! files at once, and at least 10, is held whole: nothing of it is recorded, and `held:<id>` says so until a walk goes through.
//! A mount half up or a wrong folder chosen never reads as "these were deleted".

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    // SE2: the guard's rule is the catalogue's.
    use cratarr_catalogue::folders::held_back;
    use crate::catalogue::Catalogue;
    use crate::catalogue::testing::read_as_audio;
    use crate::settings::LibraryKind;

    /// LS6's table.
    #[test]
    fn held_back_counts_a_tenth_and_ten() {
        for (missing, present, held) in [(10, 100, false), (11, 100, true), (9, 20, false), (2_475, 24_747, true), (2_474, 24_747, false), (0, 0, false)] {
            assert_eq!(held_back(missing, present), held, "{missing} of {present}");
        }
    }

    /// File `i`'s place: ten to an album.
    fn rel(i: usize) -> String {
        format!("A{:03}/{:02}.mp3", i / 10, i % 10)
    }

    /// File `i` written at `d`, its size its own (a move pairs by size, time and length).
    fn put(d: &Path, i: usize) {
        let p = d.join(rel(i));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![b'x'; 100 + i]).unwrap();
    }

    /// A folder of this test's own with `n` files, walked as `kind`'s folder 0, read and given track ids.
    fn library(name: &str, n: usize, kind: LibraryKind) -> (PathBuf, Catalogue) {
        let d = std::env::temp_dir().join(format!("cratarr-guard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for i in 0..n {
            put(&d, i);
        }
        let cat = Catalogue::open(None, vec![d.clone()]).unwrap();
        cat.set_folder_kinds(vec![(0, kind)]);
        cat.walk_all();
        read_as_audio(&cat);
        cat.identify().unwrap();
        (d, cat)
    }

    /// Folder 0's rows: (rel, gone, track).
    fn rows(cat: &Catalogue) -> Vec<(String, bool, Option<i64>)> {
        let db = cat.db();
        let mut st = db.prepare("SELECT rel, gone_at IS NOT NULL, track FROM files WHERE folder = 0 ORDER BY rel").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
    }

    fn now_s() -> i64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
    }

    /// LS6: MUSIC's walk misses 300 of its 400 at once and finds 5 new: held whole. No `gone_at`, no new rows, its server links
    /// kept; `held:0` says how many and since when, and the next walk is held too, since the first.
    #[test]
    fn a_tenth_gone_at_once_changes_nothing() {
        let (d, cat) = library("tenth", 400, LibraryKind::Main);
        let track = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &rel(0)).unwrap();
        cat.record_links("jf", "music", &[("j-0".into(), 0, rel(0))], 1).unwrap();
        let before = rows(&cat);
        for i in 0..300 {
            std::fs::remove_file(d.join(rel(i))).unwrap();
        }
        for i in 400..405 {
            put(&d, i);
        }
        let at = now_s();
        cat.walk_all();
        assert_eq!(rows(&cat), before, "nothing of the walk recorded: no file gone, none of the 5 new given a row");
        assert_eq!(cat.track_of_source("jf", "j-0"), Some(cratarr_domain::ids::TrackId::from_raw(track)), "its links kept");
        let hold = cat.holds().unwrap().get(&0).copied().expect("held:0");
        assert_eq!(hold.missing, 300);
        assert!((at..=now_s()).contains(&hold.since), "since the walk: {hold:?}");
        cat.walk_all();
        assert_eq!(rows(&cat), before, "the next walk held too");
        assert_eq!(cat.holds().unwrap().get(&0), Some(&hold), "since its first");
        std::fs::remove_dir_all(d).ok();
    }

    /// SCENARIOS-LS LS03 (red first): They are gone on a held library lets its next walk through, once: 299 recorded gone and the
    /// one moved paired by identify, the hold cleared; a library not held is refused; the walk after it is guarded again.
    #[test]
    fn a_held_scan_let_through_goes_once() {
        let (d, cat) = library("through", 400, LibraryKind::Main);
        let moved = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &rel(0)).unwrap();
        assert!(!cat.let_walk_through(cratarr_domain::ids::FolderKey::of_row(0)).unwrap(), "not held: refused");
        std::fs::create_dir_all(d.join("Moved")).unwrap();
        std::fs::rename(d.join(rel(0)), d.join("Moved/0.mp3")).unwrap();
        for i in 1..300 {
            std::fs::remove_file(d.join(rel(i))).unwrap();
        }
        cat.walk_all();
        assert!(cat.holds().unwrap().contains_key(&0), "held");
        assert!(cat.let_walk_through(cratarr_domain::ids::FolderKey::of_row(0)).unwrap(), "held: let through");
        cat.walk_all();
        assert!(cat.holds().unwrap().is_empty(), "the hold cleared");
        let gone = rows(&cat).into_iter().filter(|r| r.1).count();
        assert_eq!(gone, 300, "every one it missed recorded gone, the moved one's old place among them");
        read_as_audio(&cat);
        cat.identify().unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "Moved/0.mp3"), Some(moved), "the move paired, its track kept");
        // Once: the 101 left, 50 of them gone at once, held again.
        for i in 300..350 {
            std::fs::remove_file(d.join(rel(i))).unwrap();
        }
        cat.walk_all();
        assert!(cat.holds().unwrap().contains_key(&0), "guarded again");
        std::fs::remove_dir_all(d).ok();
    }

    /// LS6: 9 of MUSIC's 400 missing go as before: recorded gone, keeping their track ids while they wait (LS1); nothing held.
    #[test]
    fn nine_gone_go_as_before() {
        let (d, cat) = library("nine", 400, LibraryKind::Main);
        let tracks: Vec<Option<i64>> = (0..9).map(|i| cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &rel(i))).collect();
        for i in 0..9 {
            std::fs::remove_file(d.join(rel(i))).unwrap();
        }
        cat.walk_all();
        let gone: Vec<String> = rows(&cat).into_iter().filter(|r| r.1).map(|r| r.0).collect();
        assert_eq!(gone, (0..9).map(rel).collect::<Vec<_>>(), "the 9 recorded gone");
        assert!(cat.holds().unwrap().is_empty(), "nothing held");
        cat.identify().unwrap();
        let waiting: Vec<Option<i64>> = rows(&cat).into_iter().filter(|r| r.1).map(|r| r.2).collect();
        assert_eq!(waiting, tracks, "they wait, each row with its track id");
        std::fs::remove_dir_all(d).ok();
    }

    /// LS6, R19a: Incoming's fetchers change it themselves. Lidarr's "rename all" moves 600 of IN's 1,000 to new paths, the same
    /// bytes: the walk is recorded (600 gone, 600 new), `identify` pairs the 600 moves, and IN holds no `held:` key. An empty walk of
    /// it is still held (OQ-LB-5 (a)): a mount that is down reads as nothing.
    #[test]
    fn incoming_is_not_guarded() {
        let (d, cat) = library("incoming", 1_000, LibraryKind::Incoming);
        let tracks: Vec<Option<i64>> = (0..600).map(|i| cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &rel(i))).collect();
        assert!(tracks.iter().all(Option::is_some));
        for i in 0..600 {
            let to = d.join("Renamed").join(rel(i));
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::rename(d.join(rel(i)), to).unwrap();
        }
        cat.walk_all();
        assert!(cat.holds().unwrap().is_empty(), "IN isn't held: {:?}", cat.holds());
        let after = rows(&cat);
        assert_eq!(after.iter().filter(|r| r.1).count(), 600, "600 gone");
        assert_eq!(after.iter().filter(|r| r.0.starts_with("Renamed/")).count(), 600, "600 new");
        read_as_audio(&cat);
        let (moved, _) = cat.identify().unwrap();
        assert_eq!(moved, 600, "identify pairs the 600 moves");
        assert_eq!((0..600).map(|i| cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &format!("Renamed/{}", rel(i)))).collect::<Vec<_>>(), tracks, "each keeps its track id");

        // The mount down: an empty walk, held though IN is Incoming.
        let present = rows(&cat).into_iter().filter(|r| !r.1).count();
        let away = d.with_extension("away");
        let _ = std::fs::remove_dir_all(&away);
        std::fs::rename(&d, &away).unwrap();
        std::fs::create_dir_all(&d).unwrap();
        cat.walk_all();
        assert_eq!(cat.holds().unwrap().get(&0).map(|h| h.missing), Some(present as u64), "an empty walk is held everywhere");
        assert_eq!(rows(&cat).into_iter().filter(|r| !r.1).count(), present, "nothing marked gone");
        std::fs::remove_dir_all(d).ok();
        std::fs::remove_dir_all(away).ok();
    }
    /// The pass says a problem as it begins, not again while it stands, and again once it comes back.
    #[test]
    fn a_problem_is_said_as_it_begins() {
        let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(crate::catalogue::problems_anew(&lines(&[]), &lines(&["/music: 3 places could not be read"])), ["/music: 3 places could not be read"]);
        assert!(crate::catalogue::problems_anew(&lines(&["a"]), &lines(&["a"])).is_empty(), "standing: not again");
        assert_eq!(crate::catalogue::problems_anew(&lines(&["a"]), &lines(&["a", "b"])), ["b"]);
    }

    /// The walk's gaps after TOS 7 (the owner 2026-11-29: production read 761 of Music's 27,886 files and its library showed 12,861
    /// songs): files under a folder the walk could not read are unread, never gone, in any library (Incoming too, which no guard
    /// holds) and below the guard's tenth alike; their server links stay. Red first: they were recorded gone.
    #[test]
    fn what_could_not_be_read_is_never_gone() {
        for (name, kind, n) in [("unread-in", LibraryKind::Incoming, 100), ("unread-main", LibraryKind::Main, 400)] {
            let (d, cat) = library(name, n, kind);
            cat.record_links("jf", "music", &[("j-0".into(), 0, rel(0))], 1).unwrap();
            let before = rows(&cat);
            // Album A000 (files 0..10) behind a folder the walk could not list; the rest found as they are.
            let (found, _, _) = cratarr_catalogue::walk::walk_with_covers(&d).unwrap();
            let found: Vec<_> = found.into_iter().filter(|f| !f.rel.starts_with("A000/")).collect();
            assert_eq!(cat.record_walk(cratarr_domain::ids::FolderKey::of_row(0), &found, &["A000".to_string()]).unwrap(), None, "{name}: not held, recorded");
            assert_eq!(rows(&cat), before, "{name}: no row gone, none changed");
            assert!(cat.track_of_source("jf", "j-0").is_some(), "{name}: its links kept");
            // The same folder gone in fact (read, not there): its files go as before.
            assert_eq!(cat.record_walk(cratarr_domain::ids::FolderKey::of_row(0), &found, &[]).unwrap(), None);
            let gone: Vec<String> = rows(&cat).into_iter().filter(|r| r.1).map(|r| r.0).collect();
            assert_eq!(gone, (0..10).map(rel).collect::<Vec<_>>(), "{name}: once read and missing, gone");
            std::fs::remove_dir_all(d).ok();
        }
    }
}
