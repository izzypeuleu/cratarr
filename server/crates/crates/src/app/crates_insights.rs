//! The crates as insights ask them (`insights_records::InsightsPlaylists`).

use std::collections::HashSet;
use std::sync::Arc;

use cratarr_store::app::error::ToggleError;
use super::crates::CrateService;
use cratarr_records::app::insights_records::InsightsPlaylists;
use cratarr_base::app::settings_base::Later;

impl InsightsPlaylists for CrateService {
    fn asking_account(&self, acting: &cratarr_core::serve::who::Acting) -> Option<String> {
        self.playlists().asking_account(acting)
    }

    fn served(&self) -> Option<Arc<cratarr_served::serve::Serve>> {
        self.playlists().served()
    }

    fn crated_lines<'a>(&'a self, want: Option<&'a str>, without: &'a [String], acting: &'a cratarr_core::serve::who::Acting) -> Later<'a, Result<HashSet<String>, ToggleError>> {
        Box::pin(CrateService::crated_lines(self, want, without, acting))
    }
}
