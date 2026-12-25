//! A record's card (requests' intake card) on the whole app: the app is its one host (`RequestsHost`), so its tests that read real
//! files run here, on the fixture library.

use std::sync::Arc;

use super::App;
use super::filter_builds_tests::fixture_app;

/// A record's card, asked as its route asks of a record that waits nowhere: no copy named, no library.
async fn card_of(app: &Arc<App>, title: &str) -> cratarr_requests::app::intake_card::Card {
    let library = &app.served.as_ref().expect("Cratarr's own library").library;
    let albums = library.albums_by_id(&library.album_ids().unwrap()).unwrap();
    let album = albums.into_iter().find(|a| a.name == title).unwrap_or_else(|| panic!("the fixture library has {title}"));
    cratarr_requests::app::intake_card::card(app, &album.id, None, None).await.unwrap()
}

/// The year rule (0.19.10): a card's year is its files' date read by the one rule, so the fixture's junk date, 0001-01-01, names
/// none, as a Keep's folder and a playlist row name none; Partial Shore's 2011, written on purpose, names its year.
#[tokio::test]
async fn a_record_s_card_names_no_year_for_a_placeholder_date() {
    let app = fixture_app("card-year").await;
    assert_eq!(card_of(&app, "Partial Shore").await.year, Some(2011), "a date written on purpose names its year");
    assert_eq!(card_of(&app, "Junk Dates").await.year, None, "0001-01-01 is a tagger's placeholder: no year");
}
