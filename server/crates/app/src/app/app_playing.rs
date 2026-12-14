//! The app as playing's functions read it (`playing_host::PlayingHost`).

use std::sync::Arc;

use super::App;
use cratarr_playing::{app::playing_host::Asked, app::playing_host::FileFacts, app::playing_host::PlayingHost};

impl PlayingHost for App {
    fn library(&self) -> &Arc<cratarr_base::app::library::Library> {
        &self.library
    }

    fn playlists(&self) -> &Arc<cratarr_playlists::app::playlists::PlaylistService> {
        &self.playlists
    }

    fn crates(&self) -> &Arc<cratarr_crates::app::crates::CrateService> {
        &self.crates
    }

    fn playing(&self) -> &cratarr_playing::app::playing::PlayingService {
        &self.playing
    }

    fn play_on(&self) -> &Arc<cratarr_playing::app::playon::PlayOn> {
        &self.play_on
    }

    fn visuals(&self) -> &Arc<cratarr_playing::app::visuals::GroupVisuals> {
        &self.visuals
    }

    fn served(&self) -> &Option<Arc<cratarr_served::serve::Serve>> {
        &self.served
    }

    fn album_moved_to<'a>(&'a self, source: &'a str, id: &'a str) -> Asked<'a, Option<String>> {
        Box::pin(async move {
            match self.incoming.album_fate(source, id).await {
                Some(cratarr_incoming::app::incoming::AlbumFate::Moved(now)) => Some(now),
                _ => None,
            }
        })
    }
}

/// The records' files' state as Incoming tells it (`file_facts::tell`), for the artist view (`PlayingService`'s slot).
/// It holds App's server (G2.2: handed when App makes it).
pub struct AppFileFacts(pub Option<Arc<cratarr_served::serve::Serve>>);

impl FileFacts for AppFileFacts {
    fn tell(&self, source: &str, albums: &mut [cratarr_store::source::Album]) {
        cratarr_incoming::app::file_facts::tell(self.0.clone(), source, albums);
    }
}
