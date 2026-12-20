//! CU17: a library by its id (SCENARIOS-LB §1; R1–R5). 0.18's step turns every Cratarr library key, a folder's path in 0.17, into
//! the folder's id for life (`folders.home`, as decimal text), in every store at once: `settings.json` (version 6, each library
//! `{id, path, …}`), the user data's switches and More music, and `queues.json`'s `from`. LI1 (what is written where; its readers'
//! half is the reader sweep's, LI8), LI2 (a cut conversion finishes at the next start), LI3 (libraries away at the upgrade keep
//! their ids) and LI4 (each library's tag rules follow its id); then Change folder: LI5 (a move keeps the id and reads nothing),
//! LI12 (an older page's save moves nothing back) and LI15 (a) (a library added where a moved mount's files are takes its id);
//! LI9 (an unknown library key is refused) and LI11 (own music by its id); LI13 (List F goes); with the walk's guard (LS6, in the
//! catalogue's `guard`), LS13's held library, LI7 (a wrong folder chosen loses nothing) and LI15 (b) (two mounts exchanged).

use cratarr_domain::ids::AccountId;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cratarr_store::{catalogue::library_ids, catalogue::library_ids::IdsCut};
use cratarr_store::catalogue::Catalogue;
use cratarr_domain::list_values::Encoding;
use cratarr_store::{settings, settings::Saved};
use cratarr_store::userdata::UserData;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn path(p: &Path) -> String {
    p.display().to_string()
}

/// The install's one set of 0.17 (E0).
fn e0() -> Encoding {
    Encoding { genre_separators: s(&["/", ";", ","]), genre_keep: s(&["Drum & Bass/Jungle"]), artist_separators: s(&["/", ";"]), artist_keep: Vec::new() }
}

/// The step's moment (t0).
const T0: i64 = 1_800_000_000_000;

/// H17's data folder (SCENARIOS-LB:74), its paths under a folder of the test's own.
pub(super) struct H17 {
    pub(super) root: PathBuf,
    music: PathBuf,
    archive: PathBuf,
    incoming: PathBuf,
    soulseek: PathBuf,
    own: PathBuf,
    alice: PathBuf,
    gone: PathBuf,
    vinyl: PathBuf,
}

impl H17 {
    fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    fn queues(&self) -> PathBuf {
        self.root.join("queues.json")
    }

    pub(super) fn userdata(&self) -> Arc<UserData> {
        Arc::new(UserData::open(Some(&self.root.join("userdata.sqlite"))).unwrap())
    }

    /// The catalogue's folders: (id, path, home), parked ones too, by id.
    fn folder_rows(&self) -> Vec<(i64, String, Option<i64>)> {
        let db = cratarr_core::db::open(Some(&self.root.join("catalogue.sqlite"))).unwrap();
        let mut st = db.prepare("SELECT id, path, home FROM folders ORDER BY id").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
    }

    fn folder_top(&self) -> Option<i64> {
        let db = cratarr_core::db::open(Some(&self.root.join("catalogue.sqlite"))).unwrap();
        db.query_row("SELECT value FROM meta WHERE key = 'folder_top'", [], |r| r.get::<_, String>(0)).ok().and_then(|v| v.parse().ok())
    }

    fn written(&self) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(self.settings()).unwrap()).unwrap()
    }

    fn load(&self) -> Saved {
        settings::load(&self.settings(), &|_| None).unwrap().unwrap()
    }

    /// The step's part as a start runs it, cut where `cut` says (none: whole).
    pub(super) fn convert(&self, ud: &UserData, cut: Option<IdsCut>) -> anyhow::Result<Saved> {
        let mut saved = self.load();
        library_ids::convert(&self.root, &mut saved, ud, T0, &|at| match cut {
            Some(c) if c == at => anyhow::bail!("cut at {at:?}"),
            _ => Ok(()),
        })?;
        Ok(saved)
    }
}

/// A library folder's one album: named as the folder is.
fn album(d: &Path) -> PathBuf {
    d.join(d.file_name().unwrap())
}

/// H17 written: `vinyl` adds LI3 (c)'s Vinyl (a chosen folder with no row, a switch naming it); `own_in_use` LI3 (b'): alice's own
/// music in use as folder 3 rather than parked.
pub(super) fn h17(name: &str, vinyl: bool, own_in_use: bool) -> H17 {
    let root = cratarr_catalogue::tags::fixtures::dir(name);
    let h = H17 {
        music: root.join("Music"),
        archive: root.join("Archive"),
        incoming: root.join("Incoming"),
        soulseek: root.join("Soulseek"),
        own: root.join("Own"),
        alice: root.join("Own").join("alice"),
        gone: root.join("Gone"),
        vinyl: root.join("Vinyl"),
        root,
    };
    for d in [&h.music, &h.archive, &h.incoming, &h.soulseek, &h.alice] {
        // An album of its own name in each: no two folders alike in what they hold (placement samples a library's files).
        std::fs::create_dir_all(album(d)).unwrap();
        std::fs::write(album(d).join("01.flac"), "a").unwrap();
    }
    // The catalogue's folders: MUSIC 0, IN 1, SLSK 2, alice's own music 3, ARCHIVE 4; then alice's parked (−1, home 3) unless in use.
    {
        let db = h.root.join("catalogue.sqlite");
        drop(Catalogue::open(Some(&db), vec![h.music.clone(), h.incoming.clone(), h.soulseek.clone(), h.alice.clone(), h.archive.clone()]).unwrap());
        let mut kept = vec![h.music.clone(), h.incoming.clone(), h.soulseek.clone(), h.archive.clone()];
        if own_in_use {
            kept.push(h.alice.clone());
        }
        drop(Catalogue::open(Some(&db), kept).unwrap());
    }
    let mut folders = vec![path(&h.music), path(&h.archive), path(&h.incoming), path(&h.soulseek)];
    let mut libraries = vec![
        serde_json::json!({ "id": path(&h.music), "kind": "main", "name": "Music", "colour": "#c0392b" }),
        serde_json::json!({ "id": path(&h.archive), "kind": "main", "name": "Archive", "quality": "none" }),
        serde_json::json!({ "id": path(&h.incoming), "kind": "incoming", "fetcher": "lidarr", "keep_to": path(&h.music) }),
        serde_json::json!({ "id": path(&h.soulseek), "kind": "incoming", "fetcher": "soulseek", "keep_to": path(&h.archive) }),
    ];
    if vinyl {
        folders.push(path(&h.vinyl));
        libraries.push(serde_json::json!({ "id": path(&h.vinyl), "kind": "main", "name": "Vinyl" }));
    }
    let body = serde_json::json!({
        "version": 4,
        "sources": [
            {
                "id": "cratarr", "kind": "cratarr", "enabled": true, "libraries": libraries,
                "values": { "folders": folders, "own_music": path(&h.own), "own_music_off": ["bob"] },
            },
            { "id": "jf", "kind": "jellyfin", "enabled": true, "libraries": [{ "id": "9f1c", "kind": "main" }], "values": {} },
        ],
        "tag_rules": { "genre_separators": ["/", ";", ","], "genre_keep": ["Drum & Bass/Jungle"], "artist_separators": ["/", ";"] },
    });
    std::fs::write(h.settings(), serde_json::to_vec_pretty(&body).unwrap()).unwrap();
    let ud = h.userdata();
    let key = |p: &Path| format!("cratarr/{}", path(p));
    ud.set_preference(&AccountId::from_raw("alice"), "hidden_libraries", &serde_json::json!([key(&h.incoming), "jf/9f1c"]), T0 - 86_400_000).unwrap();
    ud.set_preference(&AccountId::from_raw("bob"), "hidden_libraries", &serde_json::json!([key(&h.alice)]), T0 - 86_400_000).unwrap();
    ud.set_preference(&AccountId::from_raw("carol"), "hidden_libraries", &serde_json::json!([key(&h.gone)]), T0 - 86_400_000).unwrap();
    if vinyl {
        ud.set_preference(&AccountId::from_raw("dave"), "hidden_libraries", &serde_json::json!([key(&h.vinyl)]), T0 - 86_400_000).unwrap();
    }
    ud.put_settings(&AccountId::from_raw("alice"), 0, &serde_json::json!({ "more_music": { "libraries": [path(&h.music), path(&h.alice)] } })).unwrap().unwrap();
    let track = |id: &str, from: Option<&Path>| {
        let mut t = serde_json::json!({ "entry": format!("e-{id}"), "source": "cratarr", "id": id, "name": id });
        if let Some(f) = from {
            t["from"] = serde_json::json!(path(f));
        }
        t
    };
    let queues = serde_json::json!({ "Salon tablet": { "name": "Salon tablet", "tracks": [track("tr-1", Some(&h.soulseek)), track("tr-2", None), track("tr-3", None)] } });
    std::fs::write(h.queues(), serde_json::to_vec(&queues).unwrap()).unwrap();
    h
}

/// A Cratarr library's id or key that is a path: none after a completed conversion (the Never of §1).
fn holds_a_path(text: &str, h: &H17) -> bool {
    text.contains(&path(&h.root))
        && [&h.music, &h.archive, &h.incoming, &h.soulseek, &h.alice, &h.vinyl].iter().any(|p| text.contains(&format!("cratarr/{}", path(p))) || text.contains(&format!("\"id\":\"{}\"", path(p))))
}

fn hidden(ud: &UserData, account: &str) -> Option<(serde_json::Value, i64)> {
    ud.preferences(&AccountId::from_raw(account) /* I2: app next */).unwrap().get("hidden_libraries").map(|p| (p.value.clone(), p.changed))
}

/// LI1, what is written where (split 2026-11-21: the readers' half is `..._reads_alike`, the sweep's).
#[test]
fn the_upgrade_turns_path_keys_into_ids_writes_ids() {
    let h = h17("li1-writes-ids", false, false);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();

    // settings.json: version 6, each Cratarr library `{id, path, …}`, every other field as it was; Jellyfin's untouched.
    let w = h.written();
    assert_eq!(w["version"].as_u64(), Some(6), "written as version 6");
    let libraries = w["sources"][0]["libraries"].as_array().unwrap();
    let got: Vec<(String, String)> = libraries.iter().map(|l| (l["id"].as_str().unwrap().to_string(), l["path"].as_str().unwrap_or_default().to_string())).collect();
    assert_eq!(got, [("0".into(), path(&h.music)), ("4".into(), path(&h.archive)), ("1".into(), path(&h.incoming)), ("2".into(), path(&h.soulseek))]);
    assert_eq!((libraries[0]["name"].as_str(), libraries[0]["colour"].as_str()), (Some("Music"), Some("#c0392b")));
    assert_eq!((libraries[1]["name"].as_str(), libraries[1]["quality"].as_str()), (Some("Archive"), Some("none")));
    assert_eq!((libraries[2]["fetcher"].as_str(), libraries[2]["keep_to"].as_str()), (Some("lidarr"), Some("0")), "Keep to by id");
    assert_eq!((libraries[3]["fetcher"].as_str(), libraries[3]["keep_to"].as_str()), (Some("soulseek"), Some("4")));
    for l in libraries {
        let rules: Encoding = serde_json::from_value(l["tag_rules"].clone()).unwrap();
        assert_eq!(rules, e0(), "{l}: GEN.62's copy of the install's");
    }
    // Jellyfin's library untouched: its server's key, no path (its tag rules GEN.62's copy, as every library's).
    let jf = &w["sources"][1]["libraries"][0];
    assert_eq!((jf["id"].as_str(), jf["kind"].as_str(), jf.get("path")), (Some("9f1c"), Some("main"), None), "Jellyfin's library untouched: {jf}");
    // The same in memory: nothing holds a path id after the part (two truths in one process).
    let ids: Vec<&str> = saved.sources[0].libraries.0.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["0", "4", "1", "2"]);
    assert_eq!(h.load().sources, saved.sources, "what is in memory is what is written");

    // The user data: switches by id, dated at the step (R5); carol's removed library dropped and listed (R4).
    assert_eq!(hidden(&ud, "alice"), Some((serde_json::json!(["cratarr/1", "jf/9f1c"]), T0)));
    assert_eq!(hidden(&ud, "bob"), Some((serde_json::json!(["cratarr/3"]), T0)), "alice's own music, parked, by its id for life");
    assert_eq!(hidden(&ud, "carol"), Some((serde_json::json!([]), T0)));
    assert_eq!(hidden(&ud, "root"), None, "root's (none) unchanged");
    assert_eq!(ud.settings_of(&AccountId::from_raw("alice")).unwrap().1["more_music"]["libraries"], serde_json::json!(["cratarr/0", "cratarr/3"]), "More music in the switch's form (R7b)");

    // queues.json: the Play from track's `from` by id; the two without one unchanged.
    let q: serde_json::Value = serde_json::from_slice(&std::fs::read(h.queues()).unwrap()).unwrap();
    let tracks = q["Salon tablet"]["tracks"].as_array().unwrap();
    assert_eq!(tracks.iter().map(|t| t.get("from").and_then(|f| f.as_str())).collect::<Vec<_>>(), [Some("2"), None, None]);

    // The migration report's part, once: tables before and after per store, and what was dropped.
    let report = ud.migration_report().unwrap();
    let (_, part) = report.get(library_ids::PART).unwrap_or_else(|| panic!("a part {:?}: {report:?}", library_ids::PART));
    let tables: Vec<(String, u64, u64)> = part["tables"].as_array().unwrap().iter().map(|t| (t["name"].as_str().unwrap().to_string(), t["before"].as_u64().unwrap(), t["after"].as_u64().unwrap())).collect();
    for name in ["settings: libraries", "settings: keep_to", "switches", "more music", "queues: from"] {
        assert!(tables.iter().any(|(n, _, _)| n.starts_with(name)), "a table for {name}: {tables:?}");
    }
    assert_eq!(part["unmatched"][0]["count"].as_u64(), Some(1), "{part}");
    assert!(part["unmatched"][0]["sample"].to_string().contains("Gone"), "carol's removed library named: {part}");
    assert!(ud.meta(library_ids::MARK).unwrap().is_some(), "the part's mark");

    // The Never: no path left as a Cratarr library's id or key in any store.
    let text = |p: PathBuf| String::from_utf8(std::fs::read(p).unwrap()).unwrap().replace(char::is_whitespace, "");
    assert!(!holds_a_path(&text(h.settings()), &h), "settings.json");
    assert!(!holds_a_path(&text(h.queues()), &h), "queues.json");
    for who in ["alice", "bob", "carol"] {
        assert!(!holds_a_path(&hidden(&ud, who).unwrap().0.to_string(), &h), "{who}'s switch");
    }
    assert!(!holds_a_path(&ud.settings_of(&AccountId::from_raw("alice")).unwrap().1.to_string(), &h), "alice's More music");
}

/// LI1's Never on memory: the library a start builds from the converted settings places and names every Cratarr library by its id,
/// own music included, and its folder rules are by the same folders.
#[tokio::test]
async fn the_library_built_after_the_part_holds_no_path_id() {
    let h = h17("li1-live", false, true);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let cratarr: Vec<settings::SourceConfig> = saved.sources.iter().filter(|s| s.id == "cratarr").cloned().collect();
    let lib = cratarr_base::app::library::Library::new(Some(path(&h.root)), None, cratarr, saved.tag_rules.clone(), None, ud.clone(), None, None).await.unwrap();
    let live = lib.live();
    let mut used: Vec<(String, Option<String>)> = live[0].libraries().into_iter().map(|u| (u.id, u.owner)).collect();
    used.sort();
    assert_eq!(used, [("0".into(), None), ("1".into(), None), ("2".into(), None), ("3".into(), Some("alice".into())), ("4".into(), None)], "by id; alice's own music hers, read from its path");
    for p in &live[0].placement.libraries {
        assert!(p.id.parse::<i64>().is_ok(), "placed by id, not {:?}", p.id);
    }
}

/// LI2: a start cut between the stores (or inside the user data's transaction, or after Vinyl's id is given) finishes at the next
/// start with the same ids and the report part once; a third start writes nothing.
#[test]
fn a_cut_conversion_of_library_keys_finishes_at_the_next_start() {
    for (n, cut) in [IdsCut::SettingsWritten, IdsCut::UserDataWritten, IdsCut::InUserData, IdsCut::IdsGiven].into_iter().enumerate() {
        let h = h17(&format!("li2-cut-{n}"), true, false);
        let ud = h.userdata();
        assert!(h.convert(&ud, Some(cut)).is_err(), "{cut:?}: the hook stops the start");
        assert!(ud.meta(library_ids::MARK).unwrap().is_none(), "{cut:?}: not marked done");
        h.convert(&ud, None).unwrap();
        let w = h.written();
        let ids: Vec<&str> = w["sources"][0]["libraries"].as_array().unwrap().iter().map(|l| l["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["0", "4", "1", "2", "5"], "{cut:?}: LI1's ids, Vinyl's the one given first (above folder_top 4)");
        assert_eq!(hidden(&ud, "alice").unwrap().0, serde_json::json!(["cratarr/1", "jf/9f1c"]), "{cut:?}");
        assert_eq!(hidden(&ud, "dave").unwrap().0, serde_json::json!(["cratarr/5"]), "{cut:?}: Vinyl's switch");
        let q: serde_json::Value = serde_json::from_slice(&std::fs::read(h.queues()).unwrap()).unwrap();
        assert_eq!(q["Salon tablet"]["tracks"][0]["from"].as_str(), Some("2"), "{cut:?}");
        let vinyls: Vec<_> = h.folder_rows().into_iter().filter(|(_, p, _)| *p == path(&h.vinyl)).collect();
        assert_eq!(vinyls.len(), 1, "{cut:?}: one row for Vinyl: {vinyls:?}");
        assert_eq!(vinyls[0].2, Some(5), "{cut:?}");
        let report = ud.migration_report().unwrap();
        let (stamp, part) = report.get(library_ids::PART).cloned().unwrap_or_else(|| panic!("{cut:?}: the part"));
        let switches = part["tables"].as_array().unwrap().iter().find(|t| t["name"].as_str().unwrap().starts_with("switches")).unwrap().clone();
        assert_eq!(switches["before"].as_u64(), Some(4), "{cut:?}: the whole conversion's counts: {part}");

        // The third start: nothing written.
        let before = (std::fs::read(h.settings()).unwrap(), std::fs::metadata(h.settings()).unwrap().modified().unwrap(), std::fs::metadata(h.queues()).unwrap().modified().unwrap());
        let switches_before: Vec<_> = ["alice", "bob", "carol", "dave"].iter().map(|a| hidden(&ud, a)).collect();
        h.convert(&ud, None).unwrap();
        let after = (std::fs::read(h.settings()).unwrap(), std::fs::metadata(h.settings()).unwrap().modified().unwrap(), std::fs::metadata(h.queues()).unwrap().modified().unwrap());
        assert_eq!(before, after, "{cut:?}: the third start writes no file");
        assert_eq!(switches_before, ["alice", "bob", "carol", "dave"].iter().map(|a| hidden(&ud, a)).collect::<Vec<_>>(), "{cut:?}");
        assert_eq!(ud.migration_report().unwrap().get(library_ids::PART).map(|p| p.0), Some(stamp), "{cut:?}: the part once");
        assert_eq!(h.folder_top(), Some(5), "{cut:?}");
    }
}

/// LI3: libraries with no folder in use at the upgrade keep their ids and switches.
#[test]
fn libraries_away_at_the_upgrade_keep_their_ids_and_switches() {
    // (a) Archive's mount down; (c) Vinyl chosen with no row; (d) the own-music mount down while bob's switch names alice's.
    let h = h17("li3-away", true, false);
    std::fs::remove_dir_all(&h.archive).unwrap();
    std::fs::remove_dir_all(&h.own).unwrap();
    let ud = h.userdata();
    h.convert(&ud, None).unwrap();
    let w = h.written();
    let libraries = w["sources"][0]["libraries"].as_array().unwrap();
    assert_eq!(libraries[1]["id"].as_str(), Some("4"), "(a) Archive's id, its home, though its mount is down");
    assert_eq!(libraries[3]["keep_to"].as_str(), Some("4"), "(a) Soulseek keeps to it");
    assert_eq!(libraries[4]["id"].as_str(), Some("5"), "(c) Vinyl an id for life above folder_top");
    assert!(h.folder_rows().iter().any(|(id, p, home)| *id < 0 && *p == path(&h.vinyl) && *home == Some(5)), "(c) a parked row for Vinyl, home 5: {:?}", h.folder_rows());
    assert_eq!(h.folder_top(), Some(5), "(c) folder_top raised with it");
    assert_eq!(hidden(&ud, "bob").unwrap().0, serde_json::json!(["cratarr/3"]), "(d) alice's own music by its id, its mount down");
    assert_eq!(hidden(&ud, "dave").unwrap().0, serde_json::json!(["cratarr/5"]), "(c) Vinyl's switch by its id");
    assert!(h.folder_rows().iter().all(|(id, p, _)| *id >= 0 || *p != path(&h.gone)), "no row made for carol's removed library");

    // (b') alice's own music in use as folder 3.
    let h = h17("li3-own-in-use", false, true);
    let ud = h.userdata();
    h.convert(&ud, None).unwrap();
    assert_eq!(hidden(&ud, "bob").unwrap().0, serde_json::json!(["cratarr/3"]), "(b') in use, the same id");
}

/// LI4 (ii): a version-5 file (lane C's dev data) keeps each library's own tag rules through the id change, written under its id
/// in version 6; no copy of E0 over them, and the tag rules' report part is for files older than 5 only (R1).
#[test]
fn a_librarys_tag_rules_follow_its_id() {
    let h = h17("li4-rules", false, false);
    let mut v5 = h.written();
    v5["version"] = serde_json::json!(5);
    let own = |seps: &[&str]| serde_json::json!({ "genre_separators": seps, "genre_keep": [], "artist_separators": ["/"], "artist_keep": [] });
    for (i, seps) in [vec!["/", ";"], vec![";"], vec![","], vec!["|"]].iter().enumerate() {
        v5["sources"][0]["libraries"][i]["tag_rules"] = own(seps);
    }
    std::fs::write(h.settings(), serde_json::to_vec_pretty(&v5).unwrap()).unwrap();
    assert_eq!(settings::tag_rules_migration(&h.settings()).unwrap(), None, "a version-5 file has no tag rules part (pinned to 5, R1)");
    let ud = h.userdata();
    h.convert(&ud, None).unwrap();
    let w = h.written();
    assert_eq!(w["version"].as_u64(), Some(6));
    let by_id: Vec<(String, serde_json::Value)> = w["sources"][0]["libraries"].as_array().unwrap().iter().map(|l| (l["id"].as_str().unwrap().to_string(), l["tag_rules"]["genre_separators"].clone())).collect();
    assert_eq!(
        by_id,
        [("0".into(), serde_json::json!(["/", ";"])), ("4".into(), serde_json::json!([";"])), ("1".into(), serde_json::json!([","])), ("2".into(), serde_json::json!(["|"]))],
        "each library's own rules under its id, none overwritten"
    );
    assert_eq!(settings::tag_rules_migration(&h.settings()).unwrap(), None, "and none for the version-6 file");
}

/// The app on H17 converted (its catalogue, its settings), the files walked once: Settings saves as the page's.
pub(super) async fn app_on(h: &H17, saved: Saved) -> Arc<crate::app::App> {
    cratarr_base::folders::add_test_root(&h.root);
    let dir = path(&h.root);
    let env = |k: &str| (k == "CRATARR_DATA_DIR").then(|| dir.clone());
    let cfg = cratarr_core::config::Config::from_lookup(env).unwrap();
    // Its server opened as a start opens it (its user data the data folder's), this test's alone.
    let served = cratarr_served::serve::Serve::open(Some(&h.root), saved.tag_rules.clone(), &env).unwrap();
    let app = crate::app::App::new(cfg, saved, settings::Origin::File, Some(served.clone())).await.unwrap();
    served.attach_catalogue(app.library.catalogue());
    let cat = app.library.catalogue();
    tokio::task::spawn_blocking(move || cat.walk_all()).await.unwrap();
    // Its library checked once, as a start checks it: the crates' facts wait for that (they would credit no one before it).
    let s = served.clone();
    tokio::task::spawn_blocking(move || s.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()))).await.unwrap().unwrap();
    app
}

/// The drafts as Settings holds them now (each library's `was` its path as the page opened it); H17's Jellyfin, which no test can
/// reach, switched off, so a save checks Cratarr's own alone.
fn drafts_of(app: &crate::app::App) -> Vec<settings::SourceConfig> {
    let mut drafts: Vec<settings::SourceConfig> = app.library.live().iter().map(|a| a.cfg.clone()).collect();
    for d in drafts.iter_mut().filter(|d| d.kind != cratarr_store::source::CRATARR) {
        d.enabled = false;
    }
    for l in drafts.iter_mut().flat_map(|d| d.libraries.0.iter_mut()) {
        l.was = l.path.clone();
    }
    drafts
}

/// Change folder on library `id` in `drafts`: its path, and the chosen folders with the new path in the old one's place.
fn change_folder(drafts: &mut [settings::SourceConfig], id: &str, to: &Path) {
    let c = drafts.iter_mut().find(|d| d.kind == cratarr_store::source::CRATARR).unwrap();
    let l = c.libraries.0.iter_mut().find(|l| l.id == id).unwrap();
    let from = l.path.clone().unwrap();
    l.path = Some(path(to));
    let folders: Vec<String> = cratarr_store::source::list(&c.values, "folders").into_iter().map(|f| if f == from { path(to) } else { f }).collect();
    c.values.insert("folders".into(), serde_json::json!(folders));
}

/// Folder `id`'s file rows: (rel, track).
fn file_rows(h: &H17, id: i64) -> Vec<(String, Option<i64>)> {
    let db = cratarr_core::db::open(Some(&h.root.join("catalogue.sqlite"))).unwrap();
    let mut st = db.prepare("SELECT rel, track FROM files WHERE folder = ?1 ORDER BY rel").unwrap();
    st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
}

/// Folder `id`'s files as the walk keeps them for reading: (rel, state, size, mtime). A file to be read again goes back to pending
/// (state 0) with what the walk found: what "nothing read again" compares (the catalogue's readers count its database reads).
fn file_states(h: &H17, id: i64) -> Vec<(String, i64, i64, i64)> {
    let db = cratarr_core::db::open(Some(&h.root.join("catalogue.sqlite"))).unwrap();
    let mut st = db.prepare("SELECT rel, state, size, mtime FROM files WHERE folder = ?1 ORDER BY rel").unwrap();
    st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().map(Result::unwrap).collect()
}

/// LI5: Change folder on a main library is a move: the same id, its rows and track ids kept, nothing read again; its name, colour,
/// quality and tag rules unchanged.
#[tokio::test]
async fn a_path_changed_in_settings_keeps_the_id_and_reads_nothing() {
    let h = h17("li5-move", false, false);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    let rows = file_rows(&h, 0);
    assert!(!rows.is_empty(), "Music's files have rows");
    let cat = app.library.catalogue();
    let states = file_states(&h, 0);
    let before = app.library.live()[0].cfg.libraries.get("0").cloned().unwrap();

    // The owner moved the mount: the same files now at Music2, Music gone.
    let moved = h.root.join("Music2");
    std::fs::rename(&h.music, &moved).unwrap();
    let mut drafts = drafts_of(&app);
    change_folder(&mut drafts, "0", &moved);
    app.settings.save(drafts, None, None, None, None, &cratarr_core::serve::who::Acting::Cratarr).await.expect("a move is accepted, never \"no longer on the server\"");

    assert!(h.folder_rows().contains(&(0, path(&moved), Some(0))), "folder 0 is at Music2: {:?}", h.folder_rows());
    let c2 = cat.clone();
    tokio::task::spawn_blocking(move || c2.walk_all()).await.unwrap();
    assert_eq!(file_rows(&h, 0), rows, "every file row and track id kept; the next walk changes nothing");
    assert_eq!(file_states(&h, 0), states, "no file of folder 0 read again");
    let after = app.library.live()[0].cfg.libraries.get("0").cloned().unwrap();
    assert_eq!(after.path.as_deref(), Some(path(&moved).as_str()));
    assert_eq!((after.name, after.colour, after.quality, after.tag_rules), (before.name, before.colour, before.quality, before.tag_rules), "the rest as it was");
    let w = h.written();
    assert_eq!(w["sources"][0]["libraries"][0]["path"].as_str(), Some(path(&moved).as_str()), "saved");
    assert!(w["sources"][0]["libraries"][0].get("was").is_none(), "`was` is never saved");
    assert_eq!(w["sources"][0]["libraries"][2]["keep_to"].as_str(), Some("0"), "Lidarr's Incoming still keeps to Music");
    let folders = w["sources"][0]["values"]["folders"].to_string();
    assert!(folders.contains("Music2") && !folders.contains(&format!("\"{}\"", path(&h.music))), "{folders}");
}

/// LI12: a save from a page opened before a Change folder moves nothing back; the rest of it is saved.
#[tokio::test]
async fn a_save_from_an_older_page_moves_no_library_back() {
    let h = h17("li12-older-page", false, false);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    // root and admin2 open Settings.
    let (mut root, admin2) = (drafts_of(&app), drafts_of(&app));
    let moved = h.root.join("Music2");
    std::fs::rename(&h.music, &moved).unwrap();
    change_folder(&mut root, "0", &moved);
    app.settings.save(root, None, None, None, None, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    // admin2 changes the trash days on the page it opened before, and saves its whole source list.
    app.settings.save(admin2, None, None, Some(45), None, &cratarr_core::serve::who::Acting::Cratarr).await.expect("the older page's save is kept, not refused");
    assert!(h.folder_rows().contains(&(0, path(&moved), Some(0))), "Music stays at Music2: {:?}", h.folder_rows());
    let w = h.written();
    assert_eq!(w["sources"][0]["libraries"][0]["path"].as_str(), Some(path(&moved).as_str()), "nothing moved back");
    assert_eq!(w["trash_days"].as_u64(), Some(45), "the trash days saved");
    assert!(w["sources"][0]["values"]["folders"].to_string().contains("Music2"), "the chosen folders keep the move");
}

/// LI15 (a): Music's mount moved outside Cratarr, a start parks folder 0; root removes Music and adds the new path as a new library
/// in one save. The server samples it before it checks the save: the same files, so it takes id "0" with its rows, and Lidarr's
/// Incoming's Keep to "0" stands.
#[tokio::test]
async fn a_library_whose_mount_moved_takes_its_id_again() {
    let h = h17("li15-moved-mount", false, false);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    let rows = file_rows(&h, 0);
    assert!(!rows.is_empty(), "Music's files have rows");
    let moved = h.root.join("Music2");
    std::fs::rename(&h.music, &moved).unwrap();
    // A start finds Music not there, and parks folder 0 (as a start does; the test's user data is the app's own, so not another start).
    let cat = app.library.catalogue();
    let kept: Vec<PathBuf> = cat.folders().iter().map(|(_, p)| p.clone()).filter(|p| *p != h.music).collect();
    cat.set_folders(kept).unwrap();
    assert!(h.folder_rows().iter().any(|(id, p, home)| *id < 0 && *p == path(&h.music) && *home == Some(0)), "parked: {:?}", h.folder_rows());
    let mut drafts = drafts_of(&app);
    let c = &mut drafts[0];
    c.libraries.0.retain(|l| l.id != "0");
    c.libraries.0.insert(0, settings::LibrarySetting { name: Some("Music".into()), ..settings::LibrarySetting::new(path(&moved), settings::LibraryKind::Main) });
    let folders: Vec<String> = cratarr_store::source::list(&c.values, "folders").into_iter().map(|f| if f == path(&h.music) { path(&moved) } else { f }).collect();
    c.values.insert("folders".into(), serde_json::json!(folders));
    app.settings.save(drafts, None, None, None, None, &cratarr_core::serve::who::Acting::Cratarr).await.expect("Keep to \"0\" accepted: the new library is \"0\"");
    let w = h.written();
    let first = &w["sources"][0]["libraries"][0];
    assert_eq!((first["id"].as_str(), first["path"].as_str()), (Some("0"), Some(path(&moved).as_str())), "the new library takes id 0 (R7a)");
    assert_eq!(w["sources"][0]["libraries"][2]["keep_to"].as_str(), Some("0"));
    assert!(h.folder_rows().contains(&(0, path(&moved), Some(0))), "{:?}", h.folder_rows());
    assert_eq!(file_rows(&h, 0), rows, "its rows, nothing read again");
}

/// Whether `path` says it is an EP (a run's write).
fn ep(path: &Path) -> bool {
    use cratarr_incoming::{app::file_runs::fields_of, app::file_runs::holds};
    holds(&fields_of(path, &["releasetype"]).unwrap(), &[("releasetype".to_string(), s(&["ep"]))])
}

/// LI5's Undo across a Change folder (CHECK-LB L17; AMENDMENTS 2026-11-21 23:32 and 23:50: mapped by the moment,
/// not refused): a 0.17 run's file written under Music's old path is undone where Music's files are now; one written under
/// Archive's path before an exchange is undone where Archive's files went, not at the path Music's files hold since; one whose
/// library was removed since (its folder parked) is refused, saying why, and left as it is.
#[tokio::test]
async fn an_undo_after_a_change_folder_writes_the_moved_file() {
    use cratarr_incoming::{app::file_runs::testing::proposal, app::file_runs::testing::tag_write};
    use cratarr_incoming::{
        app::file_runs::apply_one, app::file_runs::RUN, app::file_runs::RunEntry, app::file_runs::subscribe,
        app::file_runs::undo,
    };
    let h = h17("li5-undo", false, false);
    let fixture = |d: &Path, name: &str| cratarr_catalogue::tags::fixtures::flac(&album(d), name);
    let (m, a, v) = (fixture(&h.music, "t"), fixture(&h.archive, "u"), fixture(&h.soulseek, "v"));
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    // Three runs of 0.17's, a minute before: each its library's file made an EP.
    let then = cratarr_store::app::moment::now_secs() - 60;
    let mut ids = Vec::new();
    for f in [&m, &a, &v] {
        let p = proposal(vec![tag_write("a", f, &["ep"])]);
        let id = RunEntry::begin(app.journal.clone(), &p, then, None, 30 * 86_400).id.unwrap();
        apply_one(&cratarr_gate::turn::Turn::for_tests(), &p.files[0].path, &p.files[0].before, &p.files[0].after, "moved").unwrap();
        app.journal.run_ended(id);
        ids.push(id);
    }
    assert!(ep(&m) && ep(&a) && ep(&v));

    // Music moved to Music2; then Music2 and Archive exchanged: Music's files at Archive's path, Archive's at Music2.
    let music2 = h.root.join("Music2");
    std::fs::rename(&h.music, &music2).unwrap();
    let mut drafts = drafts_of(&app);
    change_folder(&mut drafts, "0", &music2);
    app.settings.save(drafts, None, None, None, None, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    let aside = h.root.join("aside");
    std::fs::rename(&music2, &aside).unwrap();
    std::fs::rename(&h.archive, &music2).unwrap();
    std::fs::rename(&aside, &h.archive).unwrap();
    let mut drafts = drafts_of(&app);
    let id_at = |drafts: &[settings::SourceConfig], p: &Path| drafts[0].libraries.0.iter().find(|l| l.path.as_deref() == Some(path(p).as_str())).map(|l| l.id.clone()).unwrap();
    let archive = id_at(&drafts, &h.archive);
    for l in drafts[0].libraries.0.iter_mut() {
        if l.id == "0" {
            l.path = Some(path(&h.archive));
        } else if l.id == archive {
            l.path = Some(path(&music2));
        }
    }
    app.settings.save(drafts, None, None, None, None, &cratarr_core::serve::who::Acting::Cratarr).await.expect("two libraries exchanged in one save");
    // Then Soulseek removed: its folder parked.
    let mut drafts = drafts_of(&app);
    let soulseek = id_at(&drafts, &h.soulseek);
    drafts[0].libraries.0.retain(|l| l.id != soulseek);
    let folders: Vec<String> = cratarr_store::source::list(&drafts[0].values, "folders").into_iter().filter(|f| *f != path(&h.soulseek)).collect();
    drafts[0].values.insert("folders".into(), serde_json::json!(folders));
    app.settings.save(drafts, None, None, None, None, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    // Music's album (its folder "Music") at Archive's path now, Archive's (its folder "Archive") at Music2.
    let (music_now, archive_now) = (h.archive.join("Music/t.flac"), music2.join("Archive/u.flac"));
    assert!(ep(&music_now) && ep(&archive_now) && ep(&v), "each file where its library is now");

    // Each Undo runs in the background, told as it goes: the first two until their runs are undone, the third until it is told done.
    let done = |id: i64| app.journal.file_run(id).unwrap().unwrap().2;
    let mut told = subscribe();
    for id in &ids[..2] {
        undo(&app, &format!("{RUN}{id}"), None, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        for _ in 0..1000 {
            if done(*id) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }
    assert!(done(ids[0]) && !ep(&music_now), "Music's file, written at Music before two moves, undone where Music's files are now");
    let cat = app.library.catalogue();
    assert!(
        done(ids[1]) && !ep(&archive_now),
        "Archive's file, written before the exchange, undone where Archive's files went: {:?} ({}, {}), folders {:?}",
        cat.path_now(&a, then),
        done(ids[1]),
        ep(&archive_now),
        h.folder_rows()
    );
    assert!(!h.music.exists(), "nothing written at Music's old path");
    // Soulseek's: refused, saying why, and left as it is.
    let third = format!("{RUN}{}", ids[2]);
    undo(&app, &third, None, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    let refused = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            match told.recv().await {
                Ok(s) if s.id == third && s.state == cratarr_base::app::file_runs_base::RunState::Done => return s,
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(e) => panic!("{e}"),
            }
        }
    })
    .await
    .expect("its Undo told done");
    assert!(refused.failed.iter().any(|f| f.why.contains("isn't on the server")), "{:?}", refused.failed);
    assert!(!done(ids[2]) && ep(&v), "a removed library's file is not written");
}

/// LI9: a stored switch naming a library the server doesn't know is refused, as the preference PUT sends it
/// (`Library::set_hidden_libraries`). Another server's library part isn't checked (its server may be away); a key stored before
/// that names nothing now is dropped, never refused (R6).
#[tokio::test]
async fn an_unknown_library_key_is_refused() {
    use cratarr_store::userdata::preferences::HIDDEN_LIBRARIES;
    let h = h17("li9-refused", false, false);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    let ud = app.library.playlists_db().clone();
    // An account with nothing stored (H17's are dated at its step, ahead of the clock), each change a moment after the last.
    let at = std::cell::Cell::new(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64 - 1_000_000);
    let next = || {
        at.set(at.get() + 1);
        at.get()
    };
    let put = |sent: &[&str]| app.library.set_hidden_libraries("listener", &s(sent), next());
    // (a) Incoming and a Jellyfin library; (d) alice's own music, parked, by its id for life; (f) a Jellyfin library its server may
    // list later.
    for kept in [&["cratarr/1", "jf/9f1c"][..], &["cratarr/3"], &["jf/unknown"]] {
        put(kept).expect("kept");
        assert_eq!(ud.hidden_libraries(&AccountId::from_raw("listener")).unwrap(), s(kept));
    }
    // (b) a device's 0.17 copy, (c) no such folder, (e) no such source: refused whole, naming the first unknown key the PUT adds.
    for (sent, named) in [(&["cratarr/1", "cratarr//media/Incoming"][..], "cratarr//media/Incoming"), (&["cratarr/77"], "cratarr/77"), (&["nas2/x"], "nas2/x")] {
        let before = ud.hidden_libraries(&AccountId::from_raw("listener")).unwrap();
        let refused = put(sent).unwrap_err().to_string();
        assert!(refused.contains(named), "{refused}");
        assert_eq!(ud.hidden_libraries(&AccountId::from_raw("listener")).unwrap(), before, "the value before stays");
    }
    // (g) a source removed while switched off, then a parked folder forgotten since: the stale key dropped, Archive turned off.
    for stale in ["old/7", "cratarr/9"] {
        ud.set_preference(&AccountId::from_raw("listener"), HIDDEN_LIBRARIES, &serde_json::json!(["cratarr/1", stale]), next()).unwrap();
        put(&["cratarr/1", stale, "cratarr/4"]).expect("a stale key never refuses a switch");
        assert_eq!(ud.hidden_libraries(&AccountId::from_raw("listener")).unwrap(), s(&["cratarr/1", "cratarr/4"]), "{stale} dropped");
    }
}

/// LI11: own music goes by its id. (c) eve's folder made by hand while the server ran; (a) root makes dave: every other account's
/// own music off for him by its id, eve's given its id first; (b) dave's first album: his folder made and given its id above
/// `folder_top`, its owner read from its path, off for every other account; (d) carol's own music on but not made: what her
/// delivery is kept to is made, and named by its id, before it is placed.
#[tokio::test]
async fn own_music_goes_by_its_id() {
    use cratarr_store::settings::LibraryKind;
    let h = h17("li11-own", false, false);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    let served = app.served.clone().unwrap();
    let eve = h.own.join("eve");
    std::fs::create_dir_all(album(&eve)).unwrap();
    std::fs::write(album(&eve).join("01.flac"), "a").unwrap();
    let top = h.folder_top().unwrap();

    // (a)
    served.users.create("carol", "a-test-password", false).unwrap();
    served.users.create("dave", "a-test-password", false).unwrap();
    served.others_own_off("dave");
    let off = served.userdata.hidden_libraries(&AccountId::from_raw("dave")).unwrap();
    let rows = h.folder_rows();
    let eve_id = rows.iter().find(|(_, p, _)| *p == path(&eve)).and_then(|r| r.2).expect("eve's folder given its id");
    assert!(off.contains(&"cratarr/3".to_string()) && off.contains(&format!("cratarr/{eve_id}")), "{off:?}");
    assert!(off.iter().filter_map(|k| k.strip_prefix("cratarr/")).all(library_ids::is_id), "no path key: {off:?}");

    // (b)
    let id = app.library.own_library("dave").await.unwrap().expect("dave's own music");
    let n: i64 = id.parse().unwrap_or_else(|_| panic!("an id, not a path: {id}"));
    assert!(n > top, "above folder_top ({top}): {n}");
    assert!(h.folder_rows().contains(&(n, path(&h.own.join("dave")), Some(n))), "{:?}", h.folder_rows());
    let used = app.library.live()[0].libraries().into_iter().find(|u| u.id == id).expect("in use");
    assert_eq!((used.kind, used.owner.as_deref()), (LibraryKind::Own, Some("dave")), "its owner read from its path");
    assert!(served.userdata.hidden_libraries(&AccountId::from_raw("carol")).unwrap().contains(&format!("cratarr/{id}")), "off for carol");

    // (d)
    let live = app.library.live();
    let to = live[0].own_of("carol").expect("carol's own music is on");
    assert!(!live[0].used(&to), "not made yet: made before anything is placed in it, never a main library's Keep to");
    let made = app.library.own_library("carol").await.unwrap().expect("made");
    assert!(library_ids::is_id(&made), "{made}");
    assert_eq!(app.library.live()[0].own_of("carol"), Some(made), "her delivery's target named by its id");
}

/// LI13: List F goes. A library is named by its folder's id for life, which no move changes, so nothing follows a path: no code names
/// the folders' `was`, `paths_to_follow`, `paths_followed`, `follow_paths`, `follow_library_paths` or `key_moved`. Their asserts are
/// LI5's (a switch and More music kept through a Change folder) and LI15's (a mount moved outside, two exchanged).
#[test]
fn no_library_is_followed_by_its_path() {
    let code = super::tag_rules_tests::sources();
    assert!(code.len() > 100, "{} files", code.len());
    let names = ["paths_to_follow", "paths_followed", "follow_paths", "follow_library_paths", "key_moved", "\"was TEXT\"", "was = coalesce(was", "SET was"];
    let found: Vec<String> = code.iter().flat_map(|(file, text)| names.iter().filter(|n| text.contains(**n)).map(move |n| format!("{file}: {n}"))).collect();
    assert!(found.is_empty(), "a path-following pass left beside the ids: {found:?}");
}

/// `n` more files in folder `d`'s album, after its 01.flac.
fn more(d: &Path, n: usize) {
    for i in 0..n {
        std::fs::write(album(d).join(format!("{:02}.flac", i + 2)), "a").unwrap();
    }
}

/// How many of folder `id`'s rows are gone.
fn gone_rows(h: &H17, id: i64) -> i64 {
    let db = cratarr_core::db::open(Some(&h.root.join("catalogue.sqlite"))).unwrap();
    db.query_row("SELECT count(*) FROM files WHERE folder = ?1 AND gone_at IS NOT NULL", [id], |r| r.get(0)).unwrap()
}

async fn walk(app: &crate::app::App) {
    let cat = app.library.catalogue();
    tokio::task::spawn_blocking(move || cat.walk_all()).await.unwrap();
}

/// LS13's `library:held` (R17, R16; AMENDMENTS 2026-11-21 19:10): a held library is Critical, one item per held folder: its
/// library's name, "{n} not found at once", since the hold, its folder's id; the finding's detail says nothing was changed. The
/// library's own entity (Settings' view of it) carries the same issue in the same words (IS.10).
#[tokio::test]
async fn a_held_library_is_critical() {
    use cratarr_domain::issues::Level;
    let h = h17("ls13-held", false, false);
    more(&h.music, 12);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    // 12 of Music's 13 files gone at once.
    for i in 0..12 {
        std::fs::remove_file(album(&h.music).join(format!("{:02}.flac", i + 2))).unwrap();
    }
    walk(&app).await;
    let hold = app.library.catalogue().holds().unwrap().get(&0).copied().expect("Music held");
    let report = app.health_report(&cratarr_core::serve::who::Acting::Cratarr).await;
    let held: Vec<_> = report.findings.iter().filter(|f| f.key == "library:held").collect();
    assert_eq!(held.len(), 1, "{:?}", report.findings.iter().map(|f| &f.key).collect::<Vec<_>>());
    let f = held[0];
    assert_eq!((f.level, f.count, f.detail.as_deref()), (Level::Critical, 1, Some("Nothing was changed.")));
    assert_eq!(f.items.len(), 1, "one item per held folder");
    let item = &f.items[0];
    assert_eq!((item.title.as_str(), item.line.as_deref(), item.since, item.folder.as_deref()), ("Music", Some("12 not found at once"), Some(hold.since), Some("0")));

    let view = app.settings.view(&cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    let issues = &view.sources.iter().find(|s| s.id == "cratarr").unwrap().issues;
    assert_eq!(issues.keys().collect::<Vec<_>>(), ["0"], "Music's alone");
    let i = &issues["0"][..];
    assert_eq!(i.len(), 1);
    assert_eq!(
        (i[0].key, i[0].level, i[0].title.as_str(), Some(i[0].line.as_str()), i[0].since, Some(i[0].detail), i[0].folder().unwrap_or_default()),
        (f.key.as_str(), f.level, item.title.as_str(), item.line.as_deref(), item.since, f.detail.as_deref(), "0"),
        "the entity's issue is Health's item"
    );
}

/// LI7: Change folder to a folder of other files by mistake loses nothing, (a) in Music, (b) in Soulseek's Incoming, whose first
/// walk after a person's Change folder is guarded too (R19a, RECHECK-LB M-d). The walk is held whole: nothing gone (so no Soulseek
/// item's `copy_gone` fires and no request is searched again, soulseek.rs: it fires at `gone_at`), none of the other files given a
/// row, `held:<id>` set and Health's `library:held` naming it. Changed back, every file is found and the hold clears.
#[tokio::test]
async fn a_wrong_folder_chosen_and_changed_back_loses_nothing() {
    let h = h17("li7-wrong-folder", false, false);
    // Music with 30 files; Soulseek's Incoming with 20 in 4 albums (production's 376 in 40, scaled).
    more(&h.music, 29);
    for a in 0..4 {
        let d = h.soulseek.join(format!("Album {a}"));
        std::fs::create_dir_all(&d).unwrap();
        for t in 0..5 {
            std::fs::write(d.join(format!("{t:02}.flac")), "s").unwrap();
        }
    }
    let other = h.root.join("Other");
    std::fs::create_dir_all(other.join("Elsewhere")).unwrap();
    for i in 0..12 {
        std::fs::write(other.join("Elsewhere").join(format!("{i:02}.flac")), "o").unwrap();
    }
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    let cat = app.library.catalogue();
    for (id, home) in [(0, h.music.clone()), (2, h.soulseek.clone())] {
        let rows = file_rows(&h, id);
        assert!(rows.len() >= 20, "folder {id}: {rows:?}");
        let mut drafts = drafts_of(&app);
        change_folder(&mut drafts, &id.to_string(), &other);
        app.settings.save(drafts, None, None, None, None, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        walk(&app).await;
        assert_eq!((file_rows(&h, id), gone_rows(&h, id)), (rows.clone(), 0), "folder {id}: nothing recorded");
        assert_eq!(cat.holds().unwrap().get(&id).map(|h| h.missing), Some(rows.len() as u64), "held:{id}");
        let report = app.health_report(&cratarr_core::serve::who::Acting::Cratarr).await;
        assert!(
            report.findings.iter().any(|f| f.key == "library:held" && f.items.iter().any(|i| i.folder.as_deref() == Some(id.to_string().as_str()))),
            "Health names folder {id} held"
        );

        let mut drafts = drafts_of(&app);
        change_folder(&mut drafts, &id.to_string(), &home);
        app.settings.save(drafts, None, None, None, None, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        walk(&app).await;
        assert_eq!((file_rows(&h, id), gone_rows(&h, id)), (rows, 0), "folder {id}: every row and track id as before");
        assert!(!cat.holds().unwrap().contains_key(&id), "folder {id}: the hold cleared");
    }
}

/// LI15 (b): outside Cratarr, Music's and Archive's mounts are exchanged (CHECK-LB L7). Both walks are held (LS6), so nothing is
/// recorded. root then changes both folders in one save: each library keeps its id, its rows and every switch (prefs.rs:369's
/// assert, by id: dave's Archive off stays Archive's, never following the files), the holds clear and nothing is read again.
#[tokio::test]
async fn two_libraries_exchanged_outside_keep_their_ids() {
    let h = h17("li15-exchanged", false, false);
    more(&h.music, 12);
    more(&h.archive, 12);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    ud.set_preference(&AccountId::from_raw("dave"), "hidden_libraries", &serde_json::json!(["cratarr/4"]), T0 + 1).unwrap();
    let app = app_on(&h, saved).await;
    let cat = app.library.catalogue();
    let (music, archive) = (file_rows(&h, 0), file_rows(&h, 4));
    assert!(music.len() == 13 && archive.len() == 13, "{music:?} {archive:?}");
    let states = (file_states(&h, 0), file_states(&h, 4));

    let swap = h.root.join("swap");
    std::fs::rename(&h.music, &swap).unwrap();
    std::fs::rename(&h.archive, &h.music).unwrap();
    std::fs::rename(&swap, &h.archive).unwrap();
    walk(&app).await;
    assert_eq!((file_rows(&h, 0), file_rows(&h, 4)), (music.clone(), archive.clone()), "both walks held: nothing recorded");
    assert_eq!((gone_rows(&h, 0), gone_rows(&h, 4)), (0, 0));
    let holds = cat.holds().unwrap();
    assert!(holds.contains_key(&0) && holds.contains_key(&4), "{holds:?}");

    // Music "0" → Archive's path, Archive "4" → Music's, in one save.
    let mut drafts = drafts_of(&app);
    let c = drafts.iter_mut().find(|d| d.kind == cratarr_store::source::CRATARR).unwrap();
    let (pm, pa) = (path(&h.music), path(&h.archive));
    for l in c.libraries.0.iter_mut() {
        match l.id.as_str() {
            "0" => l.path = Some(pa.clone()),
            "4" => l.path = Some(pm.clone()),
            _ => {}
        }
    }
    let folders: Vec<String> = cratarr_store::source::list(&c.values, "folders").into_iter().map(|f| if f == pm { pa.clone() } else if f == pa { pm.clone() } else { f }).collect();
    c.values.insert("folders".into(), serde_json::json!(folders));
    app.settings.save(drafts, None, None, None, None, &cratarr_core::serve::who::Acting::Cratarr).await.expect("an exchange is one set of moves");
    assert!(h.folder_rows().contains(&(0, pa.clone(), Some(0))) && h.folder_rows().contains(&(4, pm.clone(), Some(4))), "{:?}", h.folder_rows());
    walk(&app).await;
    assert_eq!((file_rows(&h, 0), file_rows(&h, 4)), (music, archive), "each its id and rows");
    assert_eq!((gone_rows(&h, 0), gone_rows(&h, 4)), (0, 0));
    assert!(cat.holds().unwrap().is_empty(), "the holds clear");
    assert_eq!((file_states(&h, 0), file_states(&h, 4)), states, "nothing read again");
    assert_eq!(hidden(&ud, "dave").map(|(v, _)| v), Some(serde_json::json!(["cratarr/4"])), "dave's switch stays Archive's");
}

/// LI8: every reader names a Cratarr library by its id (MAP-LB §1.3), after the upgrade, in the process that converted. H17 with alice's
/// own music in use (folder 3). The switch: alice's Incoming off is folder 1. More music (Radio, Autoplay): alice's ["cratarr/0",
/// "cratarr/3"] are Music's and her own music's folders, as the device is told them. Settings' server libraries leave out own music,
/// found by its folder's path (whose name is its account's), never by its id. LI1's readers' half (`_reads_alike`) asks the same.
#[tokio::test]
async fn every_reader_names_a_library_by_its_id() {
    let h = h17("li8-readers", false, true);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    // The served library built from the catalogue, as a start's check builds it: More music reads the folders it holds (`roots`).
    let served = app.served.clone().unwrap();
    let rules = cratarr_store::catalogue::FolderRules::default();
    let (_, print) = served.library.change(served.catalogue(), &rules).unwrap();
    served.library.build_from(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), served.catalogue(), &rules, &print).unwrap();
    assert_eq!((served.folder_of_library("0"), served.folder_of_library(&path(&h.music))), (Some(0), None), "a copy's library (`from=`) by its id, never a path");
    assert_eq!(app.library.folders_off(&s(&["cratarr/1"])), [1], "the switch: alice's Incoming");
    let more = app.crates.device_own("alice", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().libraries.map(|mut l| {
        l.sort();
        l
    });
    assert_eq!(more, Some(vec![0, 3]), "More music by its libraries' folders, not by their paths");
    let view = app.settings.view(&cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    let cratarr = view.sources.iter().find(|x| x.id == "cratarr").unwrap();
    let listed: Vec<&str> = cratarr.server_libraries.iter().map(|l| l.id.as_str()).collect();
    assert!(!listed.contains(&"3"), "alice's own music is no server library: {listed:?}");
    assert!(listed.contains(&"0") && listed.contains(&"4"), "Music's and Archive's are: {listed:?}");
}

/// LI6: Change folder on Soulseek's Incoming ("2"): the id stays, its fetcher and Keep to stay, a switch on it stays off, and Soulseek
/// places into the library's path (`library_in`, read from the settings on disk), never its id as a folder.
#[tokio::test]
async fn an_incoming_library_moved_in_settings_keeps_its_fetcher_and_switch() {
    let h = h17("li6-incoming-moved", false, false);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    // dave has Soulseek's Incoming off (an account with no row of its own: H17's are dated ahead, at its step's moment).
    app.library.set_hidden_libraries("dave", &s(&["cratarr/2"]), T0 + 1_000).unwrap();
    let moved = h.root.join("Slsk2");
    std::fs::rename(&h.soulseek, &moved).unwrap();
    let mut drafts = drafts_of(&app);
    change_folder(&mut drafts, "2", &moved);
    app.settings.save(drafts, None, None, None, None, &cratarr_core::serve::who::Acting::Cratarr).await.expect("an Incoming library moved is accepted");
    let l = app.library.live()[0].cfg.libraries.get("2").cloned().unwrap();
    assert_eq!((l.path.as_deref(), l.fetcher.as_deref(), l.keep_to.as_deref()), (Some(path(&moved).as_str()), Some("soulseek"), Some("4")));
    assert_eq!(hidden(&ud, "dave").map(|(v, _)| v), Some(serde_json::json!(["cratarr/2"])), "dave's switch stays on 2");
    let placing = cratarr_requests::app::soulseek::view(&app).library;
    assert_eq!(placing.as_deref(), Some(path(&moved).as_str()), "Soulseek places into the library's path");
}

/// LI8's scan: no library id reaches a path, and no reader reads a library's owner or kind off its id as a folder's name. Until 0.19's
/// `LibraryId` makes the compiler say it (PLAN §0, "Type safety first"): a library's id goes in, its folder's path comes out, never the
/// reverse.
#[test]
fn no_library_id_is_read_as_a_path() {
    let code = super::tag_rules_tests::sources();
    let made = ["Path::new(", "PathBuf::from("];
    let ids = ["&l.id", "&u.id", "l.id.as_str()", "u.id.as_str()", "(l.id", "(u.id", "library_id", "keep_to", "fetched_by(", "own_of(", "c.library", "copy.library", "album.library"];
    let mut found = Vec::new();
    for (file, text) in &code {
        // A module of test helpers shared with the crates above (test-utils) is tests too: their fixtures name 0.17's libraries.
        let text = text.split("
#[cfg(any(test, feature = \"test-utils\"))]
pub mod tests").next().unwrap_or(text);
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.starts_with("//") {
                continue;
            }
            // An id inside the call that makes the path: `Path::new(&l.id)`, `PathBuf::from(keep_to)`; never a path's own parts.
            let as_path = made.iter().any(|m| line.match_indices(m).any(|(at, _)| {
                let inside = &line[at + m.len()..];
                let inside = &inside[..inside.find(')').unwrap_or(inside.len())];
                ids.iter().any(|i| inside.contains(i.trim_start_matches('(')))
            }));
            // A copy's library as the folder its path starts with (`Album::as_copy`).
            let as_folder = line.contains(".library.trim_end_matches('/')");
            // More music's keys matched as folders' paths (`crates_from_radio::folders_of`).
            let as_root = line.contains("libraries.iter().any(|l| Path::new(l) == Path::new(r))");
            if as_path || as_folder || as_root {
                found.push(format!("{file}:{}: {line}", n + 1));
            }
        }
    }
    assert!(found.is_empty(), "a library's id read as a path ({}):\n{}", found.len(), found.join("\n"));
}

/// A save checks only the folders it adds or changes (decision 0044: one chosen before "may stay, as long as it lies there"):
/// Music, chosen while it lay in a mount, no longer does, and the tag rules (what a genre merge saves) are still saved; a folder
/// newly chosen outside every mount is still refused.
#[tokio::test]
async fn a_save_checks_only_the_folders_it_changes() {
    let h = h17("li-saved-folder-stays", false, false);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    cratarr_base::folders::clear_test_roots();
    let acting = cratarr_core::serve::who::Acting::Cratarr;
    let mut rules = app.settings.tag_rules();
    rules.genre_aliases = vec![cratarr_domain::list_values::Alias { from: vec!["Electronic".into()], to: "Ambient".into() }];
    // The page's save of the tag rules (H17's Jellyfin off, as drafts_of has it: no test reaches it).
    app.settings.save(drafts_of(&app), Some(rules), None, None, None, &acting).await.expect("the tag rules saved: Music's folder is as it was");
    assert!(h.written()["tag_rules"]["genre_aliases"].to_string().contains("Ambient"), "{}", h.written()["tag_rules"]);
    let mut drafts = drafts_of(&app);
    let elsewhere = h.root.join("Elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    change_folder(&mut drafts, "0", &elsewhere);
    let refused = app.settings.save(drafts, None, None, None, None, &acting).await.expect_err("a folder outside every mount");
    assert!(refused.to_string().contains("Cratarr cannot see"), "{refused}");
}
