//! Playing: Play On, the queue, devices, radio, home, the stream and the opus copies, beside requests, over the crates
//! and the playlists. Depends on crates and the crates below it; not on requests, nor anything above it (split from the
//! app crate: SP2-MOVE-NIGHT.md; the playlists and the crates out of it, SP3-SCAN.md).


pub mod app;
pub mod opus_copies;
pub mod opus_copy;
pub mod snapcast;
pub mod stream;
pub mod stream_forms;
