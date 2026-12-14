//! The app's playlists (SP3-SCAN.md): the playlist service. The app's other parts are below it and above it.


pub mod playlists;
pub mod playlists_settings;

pub use playlists::{ByName, OpsAnswer, PlaylistOps, PlaylistService, PlaylistStats, PlayResult};
