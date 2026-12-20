//! The app's requests (SP2-MOVE-NIGHT.md): requests, Soulseek, the turn, track fetches, intake cards, rooms, retention
//! and Spotify. The app's other parts are below it and above it.


pub mod step_017;
#[cfg(test)]
mod peaks;
pub mod health_requests;
#[cfg(test)]
mod library_tests;
pub mod intake_card;
// An arrival's matching and Discogs' search by its names, its job (F53.7, LK.B1).
pub mod arrival_job;
// SCENARIOS-F53's app half: the arrival's row as read, its job, its Confirm.
#[cfg(test)]
mod arrival_row_tests;
#[cfg(test)]
mod event_reads_tests;
#[cfg(test)]
mod o7_tests;
#[cfg(test)]
mod s2_tests;
pub mod matching;
pub mod track_fetch;
pub mod soulseek;
pub mod refind;
pub mod handover;
pub mod requests;
pub mod requests_host;
#[cfg(test)]
mod served_tests_requests;
#[cfg(test)]
mod had_vectors;
// What counts against each user's room (AL01).
pub mod room;
// Records not had that nobody sees, forgotten (RT01).
pub mod retention;
pub mod spotify;
#[cfg(test)]
mod turn_tests;
