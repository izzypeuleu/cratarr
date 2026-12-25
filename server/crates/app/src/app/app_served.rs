//! What the crates' facts take from the app (`serve::services::FactsFrom`): Classical, the words and Discogs' labels. The
//! server's view hands them to the catalogue (`view::ServeView`); the app sets them on the server as it is made (`App::new`).

use std::collections::HashMap;

use anyhow::Result;

use cratarr_served::serve::Serve;
use cratarr_served::{serve::services::ArtistPictures, serve::services::FactsFrom};

/// The app's part of the crates' facts.
pub struct AppFacts;

impl FactsFrom for AppFacts {
    fn add_classical(&self, serve: &Serve, facts: &mut [cratarr_rules::crates::Facts]) -> Result<()> {
        cratarr_records::app::classical::add_kind(serve, facts)
    }

    fn classical_stands(&self, serve: &Serve, facts: &[cratarr_rules::crates::Facts]) -> Result<bool> {
        cratarr_records::app::classical::kind_stands(serve, facts)
    }

    fn add_words(&self, serve: &Serve, album_of: &HashMap<String, String>, facts: &mut [cratarr_rules::crates::Facts]) -> Result<()> {
        cratarr_base::app::words::build(serve, album_of, facts)
    }

    fn kept_labels(&self, serve: &Serve) -> Result<HashMap<String, Vec<String>>> {
        cratarr_records::app::discogs_facts::kept_labels(serve)
    }
}

/// Each artist's picture as the artist store shows it (PIC.1's field, `ArtistInfo::pictures`): what a device's index carries of an
/// artist (PIC.2 in device mode). Read from what is kept: nothing is asked.
pub struct AppPictures(pub std::sync::Arc<cratarr_records::app::artists::ArtistInfo>);

impl ArtistPictures for AppPictures {
    fn addresses(&self, artists: &[String]) -> HashMap<String, String> {
        self.0.pictures(artists).into_iter().filter_map(|(id, p)| Some((id, p.url?))).collect()
    }

    fn stamp(&self) -> u64 {
        self.0.stamp()
    }
}
