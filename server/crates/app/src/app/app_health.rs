//! Health as the app answers it: its checks are Health's (`health::Checks`), on the app as their host (`health_host::HealthHost`).

use std::sync::Arc;

use super::App;
use cratarr_health::{app::health_host::Asked, app::health_host::HealthHost};
use cratarr_health::{app::health::Checks, app::health::RecordHealth, app::health::Report};
use cratarr_base::app::health_findings::IssuePage;

impl App {
    /// Every domain's findings now (decision 0063), worst first, the most recent first among equals.
    pub async fn health_report(&self, acting: &cratarr_core::serve::who::Acting) -> Report {
        Checks(self).health_report(acting).await
    }

    /// An issue's own read (`Checks::issue`, RI.3): every subject of the finding `key`, paged and searched; none where the report
    /// holds no such finding now.
    pub async fn health_issue(&self, key: &str, offset: usize, limit: usize, q: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Option<IssuePage> {
        Checks(self).issue(key, offset, limit, q, acting).await
    }

    /// One record's Health (`Checks::record_health`).
    pub async fn record_health(&self, source: &str, album: &str, acting: &cratarr_core::serve::who::Acting) -> anyhow::Result<RecordHealth> {
        Checks(self).record_health(source, album, acting).await
    }
}

impl HealthHost for App {
    fn served(&self) -> &Option<Arc<cratarr_served::serve::Serve>> {
        &self.served
    }

    fn library(&self) -> &Arc<cratarr_base::app::library::Library> {
        &self.library
    }

    fn playlists(&self) -> &Arc<cratarr_playlists::app::playlists::PlaylistService> {
        &self.playlists
    }

    fn incoming(&self) -> &Arc<cratarr_incoming::app::incoming::IncomingService> {
        &self.incoming
    }

    fn play_on(&self) -> &Arc<cratarr_playing::app::playon::PlayOn> {
        &self.play_on
    }

    fn settings(&self) -> &cratarr_base::app::settings::SettingsService {
        &self.settings
    }

    fn albums<'a>(&'a self, want: Option<&'a str>, acting: &'a cratarr_core::serve::who::Acting) -> Asked<'a, cratarr_incoming::app::albums::AlbumsView> {
        Box::pin(App::albums(self, want, acting))
    }

    fn commands(&self) -> &Arc<cratarr_base::app::commands::Commands> {
        &self.commands
    }
}
