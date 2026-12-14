//! The app as search reads it (`search_host::SearchHost`).

use std::sync::Arc;

use super::App;
use cratarr_search::app::search_host::SearchHost;

impl SearchHost for App {
    fn served(&self) -> &Option<Arc<cratarr_served::serve::Serve>> {
        &self.served
    }

    fn spotify(&self) -> Option<&Arc<cratarr_requests::app::spotify::Spotify>> {
        self.spotify.get()
    }

    fn library(&self) -> &Arc<cratarr_base::app::library::Library> {
        &self.library
    }

    fn playlists(&self) -> &Arc<cratarr_playlists::app::playlists::PlaylistService> {
        &self.playlists
    }

    fn crates(&self) -> &Arc<cratarr_crates::app::crates::CrateService> {
        &self.crates
    }
}
