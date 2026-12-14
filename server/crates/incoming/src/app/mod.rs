//! The app's incoming (SP2-MOVE-NIGHT.md): Incoming and its runs, the album actions, fixes, covers and the
//! analysis pass. The app's other parts are below it and above it.


pub mod albums;
pub mod beat_this;
pub mod analysis_again;
pub mod analysis_pass;
pub mod analysis_import;
pub mod length_fixes;
pub mod incoming;
pub mod incoming_served;
pub mod incoming_host;
pub mod harvest;
pub mod fixes;
pub mod fix_plans;
#[cfg(test)]
mod backup_list_tests;
pub mod file_facts;
pub mod file_runs;
pub mod incomplete;
// Bulk intake of missing tracks (0.13, decision 0080 amended).
pub mod step_018;
#[cfg(test)]
mod runner_tests;
pub mod track_intake;
#[cfg(test)]
mod u1_tests_incoming;
pub mod covers;
pub mod renumber;
pub mod incoming_settings;

pub use albums::{AlbumsView, ReplaceAsk};
pub use incoming::{AlbumFate, CopySheet, DeleteResult, IncomingService, IncomingView, JobView, KeepPreview, KeepResult, ReplacePreview, ReplaceSheet, shown_jobs as incoming_jobs_shown};
