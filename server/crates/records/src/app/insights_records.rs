//! What insights ask of the playlists, below them (the app split's phase 1): whose report it is, Cratarr's own library, and
//! the tracks in the asking account's crates. `CrateService` implements it (`crates_insights`); `InsightsService` holds
//! it as this.

use std::collections::HashSet;
use std::sync::Arc;

use cratarr_store::app::error::ToggleError;
use cratarr_base::app::settings_base::Later;

pub trait InsightsPlaylists: Send + Sync {
    fn asking_account(&self, acting: &cratarr_core::serve::who::Acting) -> Option<String>;
    fn served(&self) -> Option<Arc<cratarr_served::serve::Serve>>;
    fn crated_lines<'a>(&'a self, want: Option<&'a str>, without: &'a [String], acting: &'a cratarr_core::serve::who::Acting) -> Later<'a, Result<HashSet<String>, ToggleError>>;
}
