//! The app as base's functions read it (`base_host::BaseHost`).

use std::sync::Arc;

use super::App;
use cratarr_base::app::base_host::BaseHost;
use cratarr_base::{app::file_runs_base::Proposal, app::file_runs_base::Status};

impl BaseHost for App {
    fn library(&self) -> &Arc<cratarr_base::app::library::Library> {
        &self.library
    }

    fn settings(&self) -> &cratarr_base::app::settings::SettingsService {
        &self.settings
    }

    fn own_folder(&self, acting: &cratarr_core::serve::who::Acting) -> String {
        self.playlists.own_folder(acting)
    }

    fn run_busy(&self, what: &str) -> bool {
        cratarr_incoming::app::file_runs::busy(&self.journal, what)
    }

    fn start_run(self: Arc<Self>, p: Proposal, acting: &cratarr_core::serve::who::Acting) -> Status {
        cratarr_incoming::app::file_runs::start(&self, p, acting)
    }
}
