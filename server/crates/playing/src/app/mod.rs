//! The app's playing (SP2-MOVE-NIGHT.md): Play On, the queue, devices, radio, home, playlists and crates, the visuals.
//! The app's other parts are below it and above it.


pub mod kodi;
pub mod playing;
pub mod playing_host;
pub mod play;
pub mod playon;
pub mod playon_served;
pub mod queue;
pub mod home;
pub mod around;
#[cfg(test)]
mod references_playing_tests;
#[cfg(test)]
mod discover_playing_tests;
#[cfg(test)]
mod labels_playing_tests;
pub mod queue_requests;
pub mod radio;
pub mod similar;
pub mod together;
pub mod device_covers;
pub mod device_index;
pub mod visuals;
pub mod playon_players;

pub use playing::{AlbumMore, AlbumView, ArtistView, FromQueue, PlayingService, StateView, TrackStateView};
pub use playon::{PlayOn, PlayOnSettings, PlayOnSettingsView, QueueTracks, Report as PlayerReport};
