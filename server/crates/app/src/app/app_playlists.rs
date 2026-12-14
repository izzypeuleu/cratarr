//! Cratarr's own tracks' tempo as a run (moved from `PlaylistService::tempo_run`): an administrator's check, the tracks'
//! proposal and a run on the one path, across the areas, so the app's.

use std::sync::Arc;

use super::App;
use cratarr_store::app::error::ToggleError;

impl App {
    /// Cratarr's own tracks' tempo halved, doubled or reset as a run on the one path (decision 0092's writers' map,
    /// 0.14): the tracks' tempos as they will be, and the run (none where nothing changes).
    pub async fn tempo_run(self: &Arc<Self>, ids: &[String], how: cratarr_base::app::tempo::Adjust, acting: &cratarr_core::serve::who::Acting) -> Result<(Vec<cratarr_base::app::tempo::TrackTempo>, Option<cratarr_base::app::file_runs_base::Status>), ToggleError> {
        if !cratarr_served::serve::access::administering(self.served.as_deref(), acting) {
            return Err(ToggleError::Forbidden("Adjusting a track's BPM is for administrators.".into()));
        }
        let (served, list) = (self.served.clone().ok_or_else(|| anyhow::anyhow!("Cratarr's own library is not open"))?, ids.to_vec());
        let (p, tempos) = cratarr_core::run::spawn_blocking(move || cratarr_base::app::tempo::proposal(&served, &list, how)).await.map_err(|e| anyhow::anyhow!("{e}"))??;
        let run = (!p.files.is_empty()).then(|| cratarr_incoming::app::file_runs::start(self, p, acting));
        Ok((tempos, run))
    }
}
