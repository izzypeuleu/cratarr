//! The "analyse again" job (the 0.19 foundation; the owner 2026-12-02: "a feature, no hand edit"): files whose analysis the pass
//! works out again. Two askers: an administrator's chosen tracks (`POST /api/analysis/again`), and once, at 0.19's first start, as
//! Cratarr's own, every analysed file whose genres, split, take another tempo rule than as written (production's 72 files whose
//! slow genre sat inside a joined value, analysed before 0.18.4 split them).
//!
//! The rule reads a file's genres through the one split (`Catalogue::tempo_changed_by_split`: its folder's encoding, as
//! `genres_of_file` gives the pass since 0.18.4, and as the batch analysis reads them since the list values split of the same
//! release), so the tempo the pass works out anew is the split one. The job only marks (`Catalogue::analyse_again`: what the
//! files show stays until then) and wakes the pass; the decoding is the pass's, at its pace and on its gate. One job a key: the
//! same tracks asked while it runs are followed, not asked twice.

use std::sync::Arc;

use anyhow::Result;
use serde::Serialize;

use cratarr_store::catalogue::Catalogue;

/// The job's kind (`runner::kinds`).
pub const KIND: &str = "analyse-again";
/// The first start's run, done once: the catalogue's note of it (its value, how many files it marked).
pub const GENRES_ONCE: &str = "analysis_again_genres_019";

/// What the job brought: how many files the pass works out again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Again {
    pub marked: usize,
}

/// Whose files: chosen tracks', or those whose split genres change their tempo rule.
enum Which {
    Tracks(Vec<i64>),
    GenresChanged,
}

/// An administrator's chosen tracks, every file of each analysed again: one job of the same tracks (in order, once each), whoever
/// asks it while it runs following it. The job's task.
pub fn chosen(cat: Arc<Catalogue>, mut tracks: Vec<i64>, account: Option<&str>) -> Result<cratarr_runner::Task, String> {
    tracks.sort_unstable();
    tracks.dedup();
    let key = tracks.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    begin(cat, &key, account, Which::Tracks(tracks))
}

/// At a start: once (`GENRES_ONCE`), as Cratarr's own, every analysed file whose split genres change its tempo rule. A restart after
/// it never asks again.
pub fn once_for_genres(cat: Arc<Catalogue>) {
    if cat.meta(GENRES_ONCE).is_some() {
        return;
    }
    if let Err(e) = begin(cat, "genres", None, Which::GenresChanged) {
        tracing::warn!(target: "library", "analyse again: {e}");
    }
}

fn begin(cat: Arc<Catalogue>, key: &str, account: Option<&str>, which: Which) -> Result<cratarr_runner::Task, String> {
    let handle = match cratarr_runner::runner().begin_keyed(KIND, key, account) {
        Ok(h) => h,
        Err(Ok(running)) => return Ok(running),
        Err(Err(words)) => return Err(words),
    };
    cratarr_runner::jobs::run(Arc::new(handle), move |job| async move {
        job.step("Marking files to analyse again", 0, None);
        let marked = cratarr_core::run::spawn_blocking(move || -> Result<usize> {
            let (files, once) = match which {
                Which::Tracks(tracks) => (tracks.iter().flat_map(|t| cat.files_of(cratarr_domain::ids::TrackId::from_raw(*t))).collect::<Vec<_>>(), false),
                Which::GenresChanged => (cat.tempo_changed_by_split()?, true),
            };
            let marked = cat.analyse_again(&files)?;
            if once {
                cat.set_meta(GENRES_ONCE, &marked.to_string());
            }
            Ok(marked)
        })
        .await??;
        tracing::info!(target: "library", marked, "analyse again: files the analysis pass works out anew");
        cratarr_base::app::runtime_base::CHANGED.notify_waiters();
        Ok(Again { marked })
    })
}
