//! TP12, DC3b's label half's Group B (lane D's D1 report, "What remains"), through the whole router (TS item 5's in-process harness):
//! SCENARIOS-DC3 LBL.7 (a label out everywhere, with its rules twin), LBL.8 (its Undo, a join carrying hearts and Out entries, the
//! step), MATCH.8 (e) (the hand join of two labels, with one Undo), LVA.3's label row and UPG.10 (label words). A label is kept by its
//! id for life; every record tied to it, by any of its labels, is out where 0083 puts an artist out; the device reads the same ties.

use std::collections::HashSet;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::artists_dc3a2::{accounts, ask};
use crate::artists_dc3a3::{picks, songs_in};
use crate::catalogue::records::Ref;
use crate::credits_dc3a::{File, album, plant, record};
use crate::labels_fixture::{by, entity, la, labelled, ties, way};
use crate::whole_router::Whole;

/// `by` puts `label` out everywhere (`PUT /api/me/excluded-labels/{label}`).
async fn out(w: &Whole, by: (&str, &str), label: &str) -> (StatusCode, Value) {
    ask(w, by, Method::PUT, &format!("/api/me/excluded-labels/{}", label.replace('/', "%2F").replace(' ', "%20")), Value::Null).await
}

/// `by` takes `label` back (`DELETE /api/me/excluded-labels/{label}`).
async fn back(w: &Whole, by: (&str, &str), label: &str) -> (StatusCode, Value) {
    ask(w, by, Method::DELETE, &format!("/api/me/excluded-labels/{label}"), Value::Null).await
}

/// `by`'s labels out everywhere, as its Out list shows them: (label, name).
async fn outs(w: &Whole, by: (&str, &str)) -> Vec<(String, String)> {
    let (status, v) = ask(w, by, Method::GET, "/api/me/excluded-labels", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v.as_array().into_iter().flatten().map(|l| (l["label"].as_str().unwrap_or_default().to_string(), l["name"].as_str().unwrap_or_default().to_string())).collect()
}

/// An Undo through the one path (`POST /api/undo`): its status and answer.
async fn undo(w: &Whole, by: (&str, &str), token: &Value) -> (StatusCode, Value) {
    ask(w, by, Method::POST, "/api/undo", json!({ "tokens": [token] })).await
}

/// `by` joins `from` into `into` (`POST /api/labels/{from}/join`).
async fn join(w: &Whole, by: (&str, &str), from: i64, into: i64) -> (StatusCode, Value) {
    ask(w, by, Method::POST, &format!("/api/labels/{}/join", la(from)), json!({ "into": la(into) })).await
}

/// The songs `user`'s Radio, Autoplay and the shuffles leave out (`excluded_songs_of`).
async fn left_out(w: &Whole, user: &str) -> HashSet<String> {
    w.app.crates.excluded_songs_of(Some(user)).await.unwrap()
}

fn all_in(songs: &[String], set: &[String]) -> bool {
    !songs.is_empty() && songs.iter().all(|s| set.contains(s))
}

fn none_in(songs: &[String], set: &[String]) -> bool {
    songs.iter().all(|s| !set.contains(s))
}

/// The labels `la-<n>` in the record of `dir`'s answer for `by` (a record's labels fact, by id).
async fn record_says(w: &Whole, by: (&str, &str), dir: &str) -> Value {
    let (status, v) = ask(w, by, Method::GET, &format!("/api/records/{}?from=library", album(w, dir)), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v
}

/// LBL.7's four records: `al-331` (files "Warp"), `al-332` (files "Warp Records"), `al-391` (files "Warp; Leaving Records") and
/// `al-303` (files "Ninja Tune").
const WARP: [&str; 3] = ["Aphex Twin/SAW", "AFX/Analord", "Boards of Canada/Geogaddi"];
const NINJA: &str = "Bonobo/Black Sands";

fn lbl7_files() -> Vec<File> {
    [
        labelled(WARP[0], "Selected Ambient Works 85-92", "Aphex Twin", "Warp", 2),
        labelled(WARP[1], "Analord 10", "AFX", "Warp Records", 2),
        labelled(WARP[2], "Geogaddi", "Boards of Canada", "Warp; Leaving Records", 2),
        labelled(NINJA, "Black Sands", "Bonobo", "Ninja Tune", 2),
    ]
    .concat()
}

/// SCENARIOS-DC3 LBL.7 (T-DC3-23; decision 0083's way): "Out everywhere" for a label leaves its records out everywhere. `la-301` Warp
/// tied to `al-331` (files "Warp"), `al-332` (files "Warp Records") and `al-391` (also tied to `la-304` Leaving Records); `al-303` Ninja
/// Tune's. bob puts Warp out from its sheet: kept by label id in his own list (`excluded_label`), shown by its name; every record tied to
/// it, by any of its labels, is out of his crates, Radio, Autoplay and the shuffles; `al-303` stays; each record's own page still shows
/// them; alice's and carol's lists unchanged; his device leaves out the same tracks (the index's records' label ids, his `Own`'s
/// `labels_out`, one rule); a record tied to Warp later is out from the moment it is tied. Never a label's Out by a name or a Listed
/// label's reference; a record left out by a label it isn't tied to. Red first: no label Out (no route).
#[tokio::test]
async fn a_label_out_leaves_its_records_out_everywhere() {
    let w = Whole::open_own("tp12-lbl-7").await;
    let who = accounts(&w);
    let (alice, bob, key) = (way(&who, "alice"), way(&who, "bob"), way(&who, "key"));
    plant(&w, &lbl7_files());
    let warp = ties(&w, WARP[0])[0];
    assert_eq!(ties(&w, WARP[1]), [warp], "Given: al-332's files' \"Warp Records\" are the one Warp");
    assert!(ties(&w, WARP[2]).contains(&warp) && ties(&w, WARP[2]).len() == 2, "Given: al-391 tied to Warp and Leaving Records: {:?}", ties(&w, WARP[2]));
    assert!(!ties(&w, NINJA).contains(&warp), "Given: al-303 isn't Warp's");
    let warped = songs_in(&w, &WARP);
    let ninja = songs_in(&w, &[NINJA]);
    assert!(all_in(&warped, &picks(&w, by(&bob), &[]).await), "Given: bob's crates hold Warp's records");
    // Never by a name, a Listed label's reference, or by a key that only reads.
    for asked in ["Warp", "label-open:discogs/23"] {
        let (status, v) = out(&w, by(&bob), asked).await;
        assert!(status.is_client_error() && v["error"].as_str().is_some_and(|e| !e.is_empty()), "{asked}: refused in words: {status} {v}");
    }
    let (status, v) = out(&w, by(&key), &la(warp)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the reading key: {v}");
    assert!(outs(&w, by(&bob)).await.is_empty(), "nothing kept by a name");
    // bob puts Warp out.
    let (status, put) = out(&w, by(&bob), &la(warp)).await;
    assert_eq!(status, StatusCode::OK, "{put}");
    assert_eq!(put["result"]["label"], la(warp), "kept by label id: {put}");
    assert!(put["undo"].as_str().is_some_and(|t| t.starts_with('j')), "one Change, with its Undo: {put}");
    assert_eq!(outs(&w, by(&bob)).await, [(la(warp), "Warp".to_string())], "shown by its name");
    // His crates, Radio, Autoplay and the shuffles: every record tied to Warp, by any of its labels; al-303 stays.
    let now = picks(&w, by(&bob), &[]).await;
    assert!(none_in(&warped, &now), "out of his crates: {now:?}");
    assert!(all_in(&ninja, &now), "al-303 stays in his crates");
    let gone: Vec<String> = left_out(&w, "bob").await.into_iter().collect();
    assert!(all_in(&warped, &gone) && none_in(&ninja, &gone), "out of Radio, Autoplay and the shuffles: {gone:?}");
    // Each record's own page still shows them to bob.
    for dir in WARP {
        let v = record_says(&w, by(&bob), dir).await;
        assert!(v["properties"].is_object(), "{dir}: its own page still shows it: {v}");
    }
    // alice's and carol's lists unchanged.
    assert!(outs(&w, by(&alice)).await.is_empty(), "alice's list unchanged");
    assert!(all_in(&warped, &picks(&w, by(&alice), &[]).await), "alice's crates unchanged");
    assert!(left_out(&w, "alice").await.is_empty(), "alice's picks unchanged");
    // His device: the same entries, the index's records' label ids, one rule.
    let own = w.app.crates.device_own("bob", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    assert_eq!(own.labels_out, [la(warp)], "the device's own carries labels_out");
    let libraries = w.app.library.index_libraries(&w.served);
    let (index, _) = cratarr_playing::app::device_index::whole_of(&w.served, &libraries, Some("bob")).unwrap();
    let keys: HashSet<String> = own.artists_out.iter().chain(&own.labels_out).cloned().collect();
    let mut device: Vec<String> = index.facts(None).iter().filter(|f| cratarr_rules::crates::credits_out(f, &keys)).filter_map(|f| f.song()).collect();
    device.sort();
    let mut server = gone.clone();
    server.sort();
    assert_eq!(device, server, "the device and the server leave out the same tracks");
    // A record tied to Warp later: out from the moment it is tied.
    crate::artists_dc3a2::more(&w, &labelled("Plaid/Polymer", "Polymer", "Plaid", "Warp", 2));
    let polymer = songs_in(&w, &["Plaid/Polymer"]);
    assert_eq!(ties(&w, "Plaid/Polymer"), [warp], "Given: tied to Warp by its build");
    assert!(none_in(&polymer, &picks(&w, by(&bob), &[]).await), "a record tied later is out from the moment it is tied");
    assert!(all_in(&polymer, &left_out(&w, "bob").await.into_iter().collect::<Vec<_>>()), "out of his Radio too");
}

/// SCENARIOS-DC3 LBL.8 (T-DC3-24; MATCH.8 (e)): a label's Out has its Undo; a label join carries hearts and Out entries; the step. (a)
/// bob taps the answer's Undo on his Out of Warp: one journal Change (`label_out`), his list as it was, Warp's records back in his
/// picks; (b) he puts it out again and takes it back from his Out list: Take back a Change too, with its own Undo; (c) `la-306` "Warp
/// Recordings" (`dc:L66`, made by reference) with carol's heart and Out entry; root joins `la-306` into `la-301`: carol's heart and Out
/// entry move to `la-301`, her Out now covers both labels' records; the Undo puts her heart and Out back on `la-306` alone; (d) 0.18's
/// step leaves the label stores empty (0.17 kept no label heart or Out). Never an Undo leaving an entry by a name; a join's Undo
/// leaving a heart or an Out entry on the wrong label. Red first: no label Out, no label join.
#[tokio::test]
async fn a_label_out_undoes_and_follows_a_join() {
    let w = Whole::open_own("tp12-lbl-8").await;
    let who = accounts(&w);
    let (root, bob, carol) = (way(&who, "root"), way(&who, "bob"), way(&who, "carol"));
    plant(&w, &[lbl7_files(), labelled("Bola/Soup", "Soup", "Bola", "", 2)].concat());
    let cat = w.app.library.catalogue();
    let warp = ties(&w, WARP[0])[0];
    let recordings = cat.open_label(&Ref::new("discogs", "label", "66"), "Warp Recordings", false).unwrap();
    cat.tie_label(record(&album(&w, "Bola/Soup")), recordings, "").unwrap();
    crate::credits_dc3a::again(&w);
    assert_ne!(recordings, warp, "Given: la-306 made by its reference, a label of its own");
    let (warped, soup) = (songs_in(&w, &WARP), songs_in(&w, &["Bola/Soup"]));
    // (a) Out, and its Undo.
    let (status, put) = out(&w, by(&bob), &la(warp)).await;
    assert_eq!(status, StatusCode::OK, "(a) {put}");
    assert!(put["undo"].as_str().is_some_and(|t| t.starts_with('j')), "(a) one journal Change, its token: {put}");
    let (status, undone) = undo(&w, by(&bob), &put["undo"]).await;
    assert_eq!(status, StatusCode::OK, "(a) its Undo: {undone}");
    assert!(outs(&w, by(&bob)).await.is_empty(), "(a) his list as it was");
    assert!(all_in(&warped, &picks(&w, by(&bob), &[]).await), "(a) Warp's records back in his picks");
    // (b) out again, then taken back from his list: a Change with its own Undo.
    assert_eq!(out(&w, by(&bob), &la(warp)).await.0, StatusCode::OK);
    let (status, took) = back(&w, by(&bob), &la(warp)).await;
    assert_eq!(status, StatusCode::OK, "(b) {took}");
    assert!(took["undo"].as_str().is_some(), "(b) Take back is a Change too: {took}");
    assert!(outs(&w, by(&bob)).await.is_empty() && all_in(&warped, &picks(&w, by(&bob), &[]).await), "(b) taken back");
    let (status, v) = undo(&w, by(&bob), &took["undo"]).await;
    assert_eq!(status, StatusCode::OK, "(b) its own Undo: {v}");
    // LBL.5: la-306 shares Warp's bare key, so the list shows Warp's number.
    assert_eq!(outs(&w, by(&bob)).await, [(la(warp), "Warp (1)".to_string())], "(b) out again by its Undo, shown with its number where a namesake shows");
    // (c) carol's heart and Out on la-306; root joins it into la-301.
    let (status, v) = ask(&w, by(&carol), Method::POST, &format!("/api/labels/{}/favorite?on=true", la(recordings)), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "(c) carol's heart: {v}");
    assert_eq!(out(&w, by(&carol), &la(recordings)).await.0, StatusCode::OK, "(c) carol's Out");
    assert!(none_in(&soup, &picks(&w, by(&carol), &[]).await) && all_in(&warped, &picks(&w, by(&carol), &[]).await), "Given: carol's Out of la-306 alone");
    let (status, joined) = join(&w, by(&root), recordings, warp).await;
    assert_eq!(status, StatusCode::OK, "(c) {joined}");
    assert_eq!(entity(&w, by(&carol), warp).await["properties"]["favorite"].as_bool(), Some(true), "(c) carol's heart on la-301");
    assert_eq!(outs(&w, by(&carol)).await.into_iter().map(|(l, _)| l).collect::<Vec<_>>(), [la(warp)], "(c) her Out entry on la-301");
    let now = picks(&w, by(&carol), &[]).await;
    assert!(none_in(&soup, &now) && none_in(&warped, &now), "(c) her Out covers both labels' records");
    let (status, v) = undo(&w, by(&root), &joined["undo"]).await;
    assert_eq!(status, StatusCode::OK, "(c) the join's Undo: {v}");
    assert_eq!(outs(&w, by(&carol)).await.into_iter().map(|(l, _)| l).collect::<Vec<_>>(), [la(recordings)], "(c) her Out back on la-306 alone");
    assert_eq!(entity(&w, by(&carol), recordings).await["properties"]["favorite"].as_bool(), Some(true), "(c) her heart back on la-306");
    assert_eq!(entity(&w, by(&carol), warp).await["properties"]["favorite"].as_bool(), Some(false), "(c) never left on la-301");
    let now = picks(&w, by(&carol), &[]).await;
    assert!(none_in(&soup, &now) && all_in(&warped, &now), "(c) her Out covers la-306's records alone again");
    // (d) 0.18's step on 0.17's data: the label stores empty, within UPG.1's part and its mark.
    let copy = Whole::open_own_with_data("tp12-lbl-8d").await;
    let them = accounts(&copy);
    crate::artists_dc3a3::step(&copy);
    crate::artists_upg::stores(&copy).await;
    for name in ["root", "alice", "bob", "carol"] {
        let w2 = way(&them, name);
        assert!(outs(&copy, by(&w2)).await.is_empty(), "(d) {name}: no label out");
    }
}

/// SCENARIOS-DC3 MATCH.8 (e), with LVA.3's label row: root joins two labels made apart by reference, `la-306` "Warp Recordings"
/// (`dc:L66`) into `la-301` (`dc:L23`), then undoes it. `record_labels`, references, list rows, and each account's heart and Out entry
/// move; `la-306` answers as merged into `la-301` and the stream tells it so (`merged`, `into`), its old address re-keyed on the page;
/// the Undo restores them whole. (b)'s twin: alice asks the same, refused in words before anything is read. Never a join by a name; an
/// Undo leaving a row on the wrong label; a merged id numbered again. Red first: no label join (no route).
#[tokio::test]
async fn a_hand_join_of_two_labels_moves_everything_and_undoes_whole() {
    let w = Whole::open_own("tp12-match-8e").await;
    let who = accounts(&w);
    let (root, alice, carol) = (way(&who, "root"), way(&who, "alice"), way(&who, "carol"));
    plant(&w, &[labelled(WARP[0], "Selected Ambient Works 85-92", "Aphex Twin", "Warp", 2), labelled("Bola/Soup", "Soup", "Bola", "", 2)].concat());
    let cat = w.app.library.catalogue();
    let warp = ties(&w, WARP[0])[0];
    assert!(cat.set_reference(&la(warp), &Ref::new("discogs", "label", "23"), "link").unwrap());
    let recordings = cat.open_label(&Ref::new("discogs", "label", "66"), "Warp Recordings", false).unwrap();
    let soup = record(&album(&w, "Bola/Soup"));
    cat.tie_label(soup, recordings, "WR-1").unwrap();
    let row = crate::catalogue::labels::LabelListed { reference: Ref::new("discogs", "master", "6601"), title: "Lost Tapes".into(), artist: "Bola".into(), ..Default::default() };
    cat.keep_label_rows(recordings, "discogs", &[row], None, true, cratarr_store::app::moment::now_secs()).unwrap();
    crate::credits_dc3a::again(&w);
    let (status, v) = ask(&w, by(&carol), Method::POST, &format!("/api/labels/{}/favorite?on=true", la(recordings)), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "Given: carol's heart: {v}");
    let refs = |label: i64| {
        let mut r: Vec<String> = cat.references_of(&la(label)).unwrap().into_iter().filter(|(r, _)| r.kind == "label").map(|(r, _)| format!("{}:{}", r.source, r.value)).collect();
        r.sort();
        r
    };
    let titles = |v: &Value| -> Vec<String> {
        let mut t: Vec<String> = v["lists"].as_array().into_iter().flatten().flat_map(|l| l["rows"].as_array().cloned().unwrap_or_default()).filter_map(|r| r["title"].as_str().map(str::to_string)).collect();
        t.sort();
        t
    };
    let number = cat.label_named(recordings).unwrap().and_then(|n| n.number);
    // (b)'s twin: alice is refused before anything is read or kept.
    let (status, refused) = join(&w, by(&alice), recordings, warp).await;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::FORBIDDEN, Some("Joining labels is for administrators")), "{refused}");
    assert!(cat.label_records(recordings).unwrap().iter().any(|(r, _)| *r == soup), "nothing moved");
    // The stream, from before the join.
    let mut told = w.served.subscribe_labels();
    let (status, joined) = join(&w, by(&root), recordings, warp).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert!(joined["undo"].as_str().is_some() && joined["rev"].is_i64(), "one Change, its Undo and rev: {joined}");
    assert!(cat.label_records(warp).unwrap().iter().any(|(r, c)| *r == soup && c == "WR-1"), "record_labels: Soup is la-301's, its number kept");
    assert!(cat.label_records(recordings).unwrap().is_empty(), "nothing tied to la-306");
    assert_eq!(refs(warp), ["discogs:23", "discogs:66"], "la-301 holds both ids");
    assert!(titles(&entity(&w, by(&root), warp).await).contains(&"Lost Tapes".to_string()), "la-306's list rows are la-301's");
    assert_eq!(entity(&w, by(&carol), warp).await["properties"]["favorite"].as_bool(), Some(true), "carol's heart moved");
    let merged = entity(&w, by(&root), recordings).await;
    assert_eq!((merged["state"]["is"].as_str(), merged["state"]["into"].as_str()), (Some("merged"), Some(la(warp).as_str())), "la-306 answers as merged: {merged}");
    // LVA.3's label row: the stream says it merged, naming where it went, and a page re-keys its panel and address by it.
    let mut said = Vec::new();
    while let Ok(c) = told.try_recv() {
        said.extend(c.ids.iter().map(|i| (i.id.clone(), i.op.to_string(), i.into.clone())));
    }
    assert!(said.contains(&(la(recordings), "merged".to_string(), Some(la(warp)))), "the stream re-keys la-306 to la-301: {said:?}");
    // A join by a name: none.
    let (status, v) = ask(&w, by(&root), Method::POST, "/api/labels/Warp%20Recordings/join", json!({ "into": "Warp" })).await;
    assert!(status.is_client_error(), "never a join by a name: {v}");
    // The Undo: everything back whole.
    let (status, v) = undo(&w, by(&root), &joined["undo"]).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert!(cat.label_records(recordings).unwrap().iter().any(|(r, c)| *r == soup && c == "WR-1") && !cat.label_records(warp).unwrap().iter().any(|(r, _)| *r == soup), "Soup back on la-306");
    assert_eq!((refs(warp), refs(recordings)), (vec!["discogs:23".to_string()], vec!["discogs:66".to_string()]), "the references back");
    assert!(titles(&entity(&w, by(&root), recordings).await).contains(&"Lost Tapes".to_string()) && !titles(&entity(&w, by(&root), warp).await).contains(&"Lost Tapes".to_string()), "the rows back");
    assert_eq!((entity(&w, by(&carol), recordings).await["properties"]["favorite"].as_bool(), entity(&w, by(&carol), warp).await["properties"]["favorite"].as_bool()), (Some(true), Some(false)), "carol's heart back on la-306 alone");
    assert_eq!(cat.label_named(recordings).unwrap().and_then(|n| n.number), number, "its number its own, never given again");
}

/// SCENARIOS-DC3 UPG.10 (T-NAMES-8's way): label words. alice's 0.17 crates: "Label is Warp Records", "Label is Ninja Tune" (which
/// matched `la-302`'s and `la-303`'s records by name), "Label is Mo Wax" (no label row; `dc:L9` in the facts) and "Label is Blue Note"
/// (no row, no id); her device's kept `crate:label:Warp`. The step: "Warp Records" resolves to `la-301` (bare key), "Ninja Tune" to
/// both `la-302` and `la-303`, "Mo Wax" and "Blue Note" stay by name; each crate holds what it held; the kept item becomes
/// `label:la-301`; the device's crates match labels by id where resolved, by name where not. Never a condition or a kept item
/// dropped; a label made by the step. Red first: the words stay names.
#[tokio::test]
async fn label_words_resolve_to_labels() {
    let w = Whole::open_own_with_data("tp12-upg-10").await;
    let who = accounts(&w);
    let alice = way(&who, "alice");
    plant(
        &w,
        &[
            labelled(WARP[0], "Selected Ambient Works 85-92", "Aphex Twin", "Warp", 2),
            labelled(NINJA, "Black Sands", "Bonobo", "Ninja Tune", 2),
            labelled("Amon Tobin/Bricolage", "Bricolage", "Amon Tobin", "", 2),
            labelled("DJ Shadow/Endtroducing", "Endtroducing", "DJ Shadow", "", 2),
        ]
        .concat(),
    );
    let cat = w.app.library.catalogue();
    let warp = ties(&w, WARP[0])[0];
    let ninja = ties(&w, NINJA)[0];
    assert!(cat.set_reference(&la(ninja), &Ref::new("discogs", "label", "2"), "link").unwrap());
    let ninja_two = cat.open_label(&Ref::new("discogs", "label", "3"), "Ninja Tune", false).unwrap();
    cat.tie_label(record(&album(&w, "Amon Tobin/Bricolage")), ninja_two, "").unwrap();
    // Bricolage's word "Ninja Tune" its Discogs facts' (its files name none): what 0.17's "Label is Ninja Tune" matched it by.
    let bricolage = json!({ "genres": [], "styles": [], "labels": [{ "name": "Ninja Tune", "catno": "ZEN 1", "id": 3, "namesake": false }], "tracks": [] });
    w.served.userdata.set_discogs_facts(&format!("album:{}", album(&w, "Amon Tobin/Bricolage")), Some(&bricolage.to_string()), cratarr_store::app::moment::now_secs()).unwrap();
    // Mo Wax: no label row, `dc:L9` in the house's Discogs facts of Endtroducing (what a crate's word matched it by in 0.17).
    let facts = json!({ "genres": [], "styles": [], "labels": [{ "name": "Mo Wax", "catno": "MW059", "id": 9, "namesake": false }], "tracks": [] });
    w.served.userdata.set_discogs_facts(&format!("album:{}", album(&w, "DJ Shadow/Endtroducing")), Some(&facts.to_string()), cratarr_store::app::moment::now_secs()).unwrap();
    crate::credits_dc3a::again(&w);
    assert!(ties(&w, "DJ Shadow/Endtroducing").is_empty(), "Given: no Mo Wax label row");
    assert_ne!(ninja, ninja_two, "Given: two Ninja Tunes");
    let labels_before: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM labels", [], |r| r.get(0)).unwrap();
    // As 0.17's crates.json held them.
    let label_is = |word: &str| cratarr_rules::crates::Condition::new("label", false, cratarr_rules::crates::Value::AnyOf { values: vec![word.to_string()] });
    let store = w.app.playlists.crate_stores().of(Some("alice")).unwrap();
    let mut made = Vec::new();
    for word in ["Warp Records", "Ninja Tune", "Mo Wax", "Blue Note"] {
        made.push((word, store.save(None, word, vec![label_is(word)]).await.unwrap()));
    }
    let rows = |id: String| {
        let (w, alice) = (&w, by(&alice));
        async move {
            let (status, v) = ask(w, alice, Method::GET, &format!("/api/crates/{id}/rows?source=cratarr&limit=500"), Value::Null).await;
            assert_eq!(status, StatusCode::OK, "{v}");
            let mut ids: Vec<String> = v["rows"].as_array().into_iter().flatten().filter_map(|r| r["id"].as_str().map(str::to_string)).collect();
            ids.sort();
            ids
        }
    };
    let mut before = Vec::new();
    for (_, id) in &made {
        before.push(rows(id.clone()).await);
    }
    crate::artists_dc3a3::step(&w);
    crate::artists_upg::stores(&w).await.expect("its first run");
    let kept = store.list().await.unwrap();
    let values = |id: &str| -> Vec<String> {
        let c = kept.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("{id} kept"));
        assert_eq!(c.conditions.len(), 1, "{id}: no condition dropped");
        match &c.conditions[0].value {
            cratarr_rules::crates::Value::AnyOf { values } => {
                let mut v = values.clone();
                v.sort();
                v
            }
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(values(&made[0].1), [la(warp)], "\"Warp Records\" resolves to la-301, by its bare key");
    let mut both = vec![la(ninja), la(ninja_two)];
    both.sort();
    assert_eq!(values(&made[1].1), both, "\"Ninja Tune\" to both la-302 and la-303");
    assert_eq!(values(&made[2].1), ["Mo Wax"], "\"Mo Wax\" stays by name");
    assert_eq!(values(&made[3].1), ["Blue Note"], "\"Blue Note\" stays by name");
    // What each crate holds now: the resolved ones their labels' records by id; the ones by name as before the step.
    assert_eq!(rows(made[0].1.clone()).await, songs_in(&w, &[WARP[0]]), "Warp Records: la-301's records, by its id");
    let mut ninjas = songs_in(&w, &[NINJA, "Amon Tobin/Bricolage"]);
    ninjas.sort();
    assert_eq!(rows(made[1].1.clone()).await, ninjas, "Ninja Tune: la-302's and la-303's records, by their ids");
    for n in [2, 3] {
        assert_eq!(rows(made[n].1.clone()).await, before[n], "{}: matching by name as before the step", made[n].0);
    }
    let labels_after: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM labels", [], |r| r.get(0)).unwrap();
    assert_eq!(labels_after, labels_before, "no label made by the step");
    // The device's first sync: its kept crate:label:Warp becomes label:la-301; one with two labels of its word, or none, stays.
    let item = |id: &str| json!({ "kind": "crate", "source": "cratarr", "id": id });
    let (status, v) = ask(&w, by(&alice), Method::POST, "/api/kept", json!({ "items": [item("label:Warp"), item("label:Ninja Tune"), item("label:Blue Note")] })).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let answers = v["items"].as_array().cloned().unwrap_or_default();
    assert_eq!(answers.len(), 3, "no kept item dropped: {answers:?}");
    assert_eq!(answers[0]["resolved"], format!("crate:cratarr/label:{}", la(warp)), "the kept item becomes label:la-301: {answers:?}");
    assert!(answers[1]["resolved"].is_null() && answers[2]["resolved"].is_null(), "two labels of the word, or none: as it is: {answers:?}");
    let synced: Vec<String> = answers[0]["tracks"].as_array().into_iter().flatten().filter_map(|t| t["id"].as_str().map(str::to_string)).collect();
    assert!(all_in(&songs_in(&w, &[WARP[0]]), &synced), "its tracks, by the label's id: {synced:?}");
    // The device's crates by id where resolved, by name where not.
    let as_alice = cratarr_core::serve::who::Who { user: "alice".into(), admin: false, scope: cratarr_core::serve::who::Scope::Full, home: true };
    let own = w.app.crates.device_own("alice", &cratarr_core::serve::who::Acting::of(&as_alice)).await.unwrap();
    let on_device = |name: &str| -> Value { own.crates.iter().find(|k| k.name == name).map(|k| json!(k.conditions)).unwrap_or(Value::Null) };
    assert_eq!(on_device("Warp Records")[0]["value"]["values"], json!([la(warp)]), "the device's crates by id where resolved");
    assert_eq!(on_device("Mo Wax")[0]["value"]["values"], json!(["Mo Wax"]), "by name where not");
}

/// UPG.10's word addresses (PAGE9-REPORT's "What waits": the page opens `crate:label:<word>` as one label's): `GET
/// /api/labels/lookup?name=<word>` answers the one label of the word's bare key (`label::one_label`, X8), or that several hold it
/// (none chosen), or none; for any account, from what is stored, making nothing. "Warp Records" is `la-301` (bare key); "Ninja Tune"
/// both of its labels; "Blue Note" none. Never one of two guessed; never a label made. Red first: no such route (the label page's
/// `{id}` answers it, 404).
#[tokio::test]
async fn a_label_word_resolves_to_its_one_label() {
    let w = Whole::open_own("tp12-upg-10-address").await;
    let who = accounts(&w);
    let alice = way(&who, "alice");
    plant(&w, &[labelled(WARP[0], "Selected Ambient Works 85-92", "Aphex Twin", "Warp", 2), labelled(NINJA, "Black Sands", "Bonobo", "Ninja Tune", 2)].concat());
    let cat = w.app.library.catalogue();
    let (warp, ninja) = (ties(&w, WARP[0])[0], ties(&w, NINJA)[0]);
    assert!(cat.set_reference(&la(ninja), &Ref::new("discogs", "label", "2"), "link").unwrap());
    let ninja_two = cat.open_label(&Ref::new("discogs", "label", "3"), "Ninja Tune", false).unwrap();
    assert_ne!(ninja, ninja_two, "Given: two Ninja Tunes");
    let labels_before: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM labels", [], |r| r.get(0)).unwrap();
    let mut both = vec![la(ninja), la(ninja_two)];
    both.sort();
    for (word, want) in [
        ("Warp%20Records", json!({ "held": "one", "label": la(warp) })),
        ("warp", json!({ "held": "one", "label": la(warp) })),
        ("Ninja%20Tune", json!({ "held": "several", "labels": both })),
        ("Blue%20Note", json!({ "held": "none" })),
    ] {
        let (status, v) = ask(&w, by(&alice), Method::GET, &format!("/api/labels/lookup?name={word}"), Value::Null).await;
        assert_eq!((status, &v), (StatusCode::OK, &want), "{word}");
    }
    let (status, v) = ask(&w, by(&alice), Method::GET, "/api/labels/lookup?name=%20", Value::Null).await;
    assert_eq!((status, v["error"].as_str()), (StatusCode::BAD_REQUEST, Some("A label's name is 1 to 500 characters.")), "{v}");
    let labels_after: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM labels", [], |r| r.get(0)).unwrap();
    assert_eq!(labels_after, labels_before, "no label made");
}
