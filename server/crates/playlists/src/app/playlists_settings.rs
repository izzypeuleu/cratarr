//! The playlists as the Settings page asks them (`settings_base::SettingsPlaylists`).

use anyhow::Result;

use super::playlists::PlaylistService;
use cratarr_base::{app::settings_base::Later, app::settings_base::SettingsPlaylists};

impl SettingsPlaylists for PlaylistService {
    fn count<'a>(&'a self, acting: &'a cratarr_core::serve::who::Acting) -> Later<'a, Result<usize>> {
        Box::pin(PlaylistService::count(self, acting))
    }
}
