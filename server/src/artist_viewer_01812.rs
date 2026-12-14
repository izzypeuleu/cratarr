//! An artist's entity counts by the viewer's switched-on libraries (0.18.12; the chips' (a), the owner's ruling of 2026-12-07): its GET
//! carries the switch's `without` as the lists' requests do, and one count, the switched-off libraries left out, serves both the
//! artist's own records (its "Nothing by X here") and each related artist's `had` (its chip bright, else dim). On LC11's world
//! (`lists_dc1b::world`): MUSIC and IN; Glass Harbour's Night Ferry in both, its Signal only in IN; Kite Theory's Two Rooms only in
//! MUSIC. Kite Theory is a member of Glass Harbour here, by a Discogs id it holds.

use axum::http::{Method, StatusCode};
use serde_json::Value;

use crate::catalogue::records::Ref;
use crate::lists_dc1b::{send, world};

/// The artist here whose name's key holds `word`.
fn artist(l: &crate::lists_dc1b::Late, word: &str) -> i64 {
    let ids = l.w.app.library.catalogue().artist_ids().unwrap();
    let mut found: Vec<i64> = ids.iter().filter(|(k, _)| k.contains(word)).map(|(_, id)| *id).collect();
    found.sort_unstable();
    found.dedup();
    assert_eq!(found.len(), 1, "one artist of \"{word}\": {ids:?}");
    found[0]
}

/// alice's GET of the artist with `off` switched off: (status, answer).
async fn entity(l: &crate::lists_dc1b::Late, artist: i64, off: &[String]) -> Value {
    let without: String = off.iter().map(|k| format!("&without={}", k.replace('/', "%2F"))).collect();
    let (status, v) = send(&l.w, &l.w.session("alice"), Method::GET, &format!("/api/artists/ar-{artist}?from=artist{without}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "ar-{artist} with {off:?} off: {v}");
    v
}

/// Whether the artist's related `to` shows as had.
fn had(v: &Value, to: i64) -> bool {
    let rel = v["properties"]["relations"].as_array().into_iter().flatten().find(|r| r["value"]["artist"] == format!("ar-{to}"));
    rel.unwrap_or_else(|| panic!("ar-{to} among the relations: {v}"))["value"]["had"] == true
}

/// Given Kite Theory, a member of Glass Harbour here, with its records only in MUSIC; When alice asks for Glass Harbour with MUSIC
/// switched off; Then Kite Theory's chip is not had (dim), and with every library on it is had again; and Kite Theory's own page, with
/// MUSIC off, says "Nothing by Kite Theory here" (its own count leaves MUSIC out), with it on, nothing. Each answer under its own
/// epoch. Red first: the GET took no `without`, every library counted.
#[tokio::test]
async fn an_artists_counts_leave_the_switched_off_libraries_out() {
    let l = world("viewer01812").await;
    let (glass, kite) = (artist(&l, "glass"), artist(&l, "kite"));
    let cat = l.w.app.library.catalogue();
    assert!(cat.set_reference(&format!("ar-{kite}"), &Ref::new("discogs", "artist", "9001"), "link").unwrap());
    let member = cratarr_domain::relations::Found { kind: cratarr_domain::relations::Kind::Member, source: "discogs".into(), id: Some("9001".into()), name: "Kite Theory".into(), namesake: false, past: false };
    cat.keep_relations(cratarr_domain::ids::ArtistId::from_raw(glass), "discogs", &[member], 1).unwrap();
    l.w.served.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
    let music = vec![l.w.music_library()];

    let all = entity(&l, glass, &[]).await;
    assert!(had(&all, kite), "every library on: Kite Theory had: {all}");
    let off = entity(&l, glass, &music).await;
    assert!(!had(&off, kite), "MUSIC off: Kite Theory's records are none of what alice sees: {off}");
    assert_ne!(all["epoch"], off["epoch"], "an answer under the switch is its own epoch");

    let kite_on = entity(&l, kite, &[]).await;
    assert_eq!(kite_on["state"]["words"], "", "{kite_on}");
    let kite_off = entity(&l, kite, &music).await;
    assert_eq!(kite_off["state"]["words"], "Nothing by Kite Theory here", "{kite_off}");

    // Glass Harbour with IN off: Night Ferry's copy in MUSIC keeps it hers (on while any copy is).
    let glass_in_off = entity(&l, glass, std::slice::from_ref(&l.in_key)).await;
    assert_eq!(glass_in_off["state"]["words"], "", "{glass_in_off}");
}
