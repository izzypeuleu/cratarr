//! CU19: a crate's own libraries (SCENARIOS-LB §2; R8–R10), the app's half: CR6, one read of the facts per call however many crates
//! and rows. CR2, CR3's server half and CR8 ask the API over the fixture layout's libraries: the end-to-end suite's (tests/e2e.rs).

use super::library_ids_tests::{app_on, h17};

/// CR6: twelve crates, each leaving out other libraries (`CrateDef.off`), and Incoming switched off. The cards read the facts once,
/// each crate varying only its set of folders off; each crate's rows read them once.
#[tokio::test]
async fn crates_with_their_own_rows_read_the_facts_once() {
    let h = h17("cr6-one-read", false, false);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    // The first administrator's crates (read without an account): each a different set of H17's libraries off.
    let keys = ["cratarr/0", "cratarr/1", "cratarr/2", "cratarr/4"];
    let crates: Vec<serde_json::Value> = (0..12)
        .map(|i: usize| {
            let off: Vec<&str> = keys.iter().enumerate().filter(|(k, _)| i & (1 << k) != 0).map(|(_, key)| *key).collect();
            serde_json::json!({ "id": format!("c-{i}"), "name": format!("Crate {i}"), "conditions": [], "off": off })
        })
        .collect();
    std::fs::write(h.root.join("crates.json"), serde_json::to_vec(&serde_json::json!({ "version": 1, "crates": crates })).unwrap()).unwrap();
    let app = app_on(&h, saved).await;
    let reads = || app.crates.facts_reads_for_tests();
    let without = vec!["cratarr/1".to_string()];

    let before = reads();
    let cards = app.crates.crates(None, &without, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    assert_eq!(cards.iter().filter(|c| c.id.starts_with("c-")).count(), 12);
    assert_eq!(reads() - before, 1, "the cards read the facts once, however many crates and rows");
    for id in ["c-1", "c-5", "c-11"] {
        let before = reads();
        let look = cratarr_crates::app::crates::CrateLook { without: without.clone(), ..Default::default() };
        app.crates.crate_rows(&cratarr_domain::ids::CrateId::from_raw(id), None, 0, 100, &look, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(reads() - before, 1, "{id}'s rows read them once");
    }
}

/// CU19's CR4: an Undo puts a crate's rows back as they were before its edit; a 0.17 journal entry (its crates hold no rows) undone
/// restores its crate with none (every library).
#[tokio::test]
async fn undoing_a_crate_edit_restores_its_rows() {
    let h = h17("cr4-undo", false, false);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let app = app_on(&h, saved).await;
    let (id, _) = app.crates.crate_save_with(None, "Dub", Vec::new(), Some(vec!["cratarr/1".into()]), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    let (_, undo) = app.crates.crate_save_with(Some(&cratarr_domain::ids::CrateId::from_raw(id.as_str())), "Dub", Vec::new(), Some(vec!["cratarr/1".into(), "cratarr/2".into()]), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    assert_eq!(app.crates.crate_def(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().off, ["cratarr/1", "cratarr/2"]);
    app.playlists.undo(&undo.expect("an undo"), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    assert_eq!(app.crates.crate_def(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().off, ["cratarr/1"], "its rows as before the edit");

    // A 0.17 entry: a crate renamed, as 0.17 wrote both (no rows), on a crate that stands as it left it.
    let (old, _) = app.crates.crate_save_with(None, "Old 17", Vec::new(), None, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    let as_17 = |name: &str| -> cratarr_rules::crates::CrateDef { serde_json::from_value(serde_json::json!({ "id": old, "name": name, "conditions": [] })).unwrap() };
    let token = app.playlists.keep(cratarr_store::journal::Change::Crate { before: Some(as_17("Old")), after: Some(as_17("Old 17")) }, &cratarr_core::serve::who::Acting::Cratarr).expect("kept");
    app.playlists.undo(&token, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    let def = app.crates.crate_def(&cratarr_domain::ids::CrateId::from_raw(old.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    assert_eq!((def.name.as_str(), def.off.is_empty()), ("Old", true), "restored with no rows: every library");
}

/// 0.18.5 (the owner 2026-12-02: "Server groups records"; Origins said "1 of 14" with three of its tracks in the crate): a crate
/// asked as records pages by record, every page every track of its records, and it says how many records it holds. A record a
/// page: each page one album's, every track once, as many pages as records; turned round, the same records the other way.
#[tokio::test]
async fn a_crate_as_records_pages_whole_records() {
    let h = h17("records-whole", false, false);
    let ud = h.userdata();
    let saved = h.convert(&ud, None).unwrap();
    let all = serde_json::json!({ "version": 1, "crates": [{ "id": "all", "name": "All", "conditions": [] }] });
    std::fs::write(h.root.join("crates.json"), serde_json::to_vec(&all).unwrap()).unwrap();
    let app = app_on(&h, saved).await;
    let look = |v: serde_json::Value| -> cratarr_crates::app::crates::CrateLook { serde_json::from_value(v).unwrap() };
    let tracks = app.crates.crate_rows(&cratarr_domain::ids::CrateId::from_raw("all"), None, 0, 500, &look(serde_json::json!({ "order": "own" })), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    assert_eq!(tracks.records, None, "asked as tracks: no records said");
    let as_records = look(serde_json::json!({ "order": "own", "records": "crate" }));
    let first = app.crates.crate_rows(&cratarr_domain::ids::CrateId::from_raw("all"), None, 0, 1, &as_records, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    let n = first.records.expect("asked as records: how many");
    assert_eq!(first.total, tracks.total, "the tracks' count stays the crate's");
    let mut seen: Vec<String> = Vec::new();
    let mut order: Vec<String> = Vec::new();
    for at in 0..n {
        let page = app.crates.crate_rows(&cratarr_domain::ids::CrateId::from_raw("all"), None, at, 1, &as_records, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(!page.rows.is_empty(), "record {at} has its tracks");
        assert_eq!(page.record_sizes, Some(vec![page.rows.len()]), "record {at}: its size said");
        let album = |r: &cratarr_served::serve::playlists_row::PlaylistRow| (r.album_id.clone(), r.album.clone());
        assert!(page.rows.iter().all(|r| album(r) == album(&page.rows[0])), "record {at}: one album's tracks");
        order.push(page.rows[0].entry.clone());
        seen.extend(page.rows.into_iter().map(|r| r.entry));
    }
    assert!(seen.len() > n, "the fixture has a record with more than one track in it");
    let mut every: Vec<String> = tracks.rows.iter().map(|r| r.entry.clone()).collect();
    let mut once = seen.clone();
    once.sort();
    every.sort();
    assert_eq!(once, every, "every track, each once, on its record's page");
    let past = app.crates.crate_rows(&cratarr_domain::ids::CrateId::from_raw("all"), None, n, 1, &as_records, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    assert!(past.rows.is_empty(), "no page past the last record");
    let down = look(serde_json::json!({ "order": "own", "records": "crate", "down": true }));
    let turned = app.crates.crate_rows(&cratarr_domain::ids::CrateId::from_raw("all"), None, 0, 500, &down, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    let mut firsts: Vec<String> = Vec::new();
    let mut last_album = None;
    for r in &turned.rows {
        let a = (r.album_id.clone(), r.album.clone());
        if last_album.as_ref() != Some(&a) {
            firsts.push(r.entry.clone());
            last_album = Some(a);
        }
    }
    order.reverse();
    assert_eq!(firsts, order, "turned round: the same records, last first");
}
