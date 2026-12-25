//! What `Serve` holds of the app above it, once the app is up: the playlist service, Incoming and the players
//! (`Serve::set_playlists`, `set_incoming`, `set_play_on`), and what the crates' facts take from the app
//! (`Serve::set_facts_from`). Each is a narrow trait of what Serve itself asks of it, implemented where the service is.
//! Code above that knows a service takes it back as its own type (`as_any`: `CrateService::held_by` and the like).

use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use anyhow::Result;

use super::Serve;

/// Cratarr's crate service, over the playlist service, as Serve asks of it: the Subsonic playlists are the playlists' files.
pub trait Playlists: Send + Sync {
    /// What every account keeps in its crates follows ids a take moved (`CrateService::follow_tracks`).
    fn follow_tracks<'a>(&'a self, moved: &'a cratarr_store::moved::Moved) -> Pin<Box<dyn Future<Output = Result<()>> + 'a>>;
    /// The service as its own type, for code above that knows it.
    fn as_any(self: Arc<Self>) -> Arc<dyn Any + Send + Sync>;
}

/// Cratarr's Incoming, as Serve asks of it: promote and reject are its Keep and Delete.
pub trait Incoming: Send + Sync {
    /// Each catalogue folder's library, as Incoming knows them (`IncomingService::folder_kinds`).
    fn folder_kinds(&self) -> Vec<(i64, cratarr_store::settings::LibraryKind)>;
    /// The catalogue folders of the libraries switched off, all but `without` (`IncomingService::folders_off`).
    fn folders_off(&self, without: &[String]) -> Vec<i64>;
    /// Each catalogue folder's tag rules (OQ-GEN-22): its library's encoding, else the install's default, and the install's
    /// aliases (`Library::folder_rules`).
    fn folder_rules(&self) -> cratarr_store::catalogue::FolderRules;
    /// The service as its own type, for code above that knows it.
    fn as_any(self: Arc<Self>) -> Arc<dyn Any + Send + Sync>;
}

/// Cratarr's players (Play On): an account's devices, and what plays for getNowPlaying. Serve only holds them.
pub trait Players: Send + Sync {
    /// The players as their own type, for code above that knows them.
    fn as_any(self: Arc<Self>) -> Arc<dyn Any + Send + Sync>;
}

/// Each artist's one picture as the app's artist store keeps it (PIC.1, `records::artists::ArtistInfo::pictures`): what a device's
/// index carries of an artist (PIC.2 in device mode).
pub trait ArtistPictures: Send + Sync {
    /// The versioned address (PIC.5) of each of these artists (`ar-<n>`) that shows a picture; none for one that shows the stand-in.
    fn addresses(&self, artists: &[String]) -> HashMap<String, String>;
    /// Moves whenever what the store keeps may have changed what an artist shows: a device's index is made again for it, as a
    /// picture moves no row of the catalogue's log (`Settled::stands`).
    fn stamp(&self) -> u64;
}

/// What the crates' facts take from the app (`view::ServeView`'s): Classical, the words and Discogs' labels.
pub trait FactsFrom: Send + Sync {
    /// Classical where its album is one (`app::classical::add_kind`).
    fn add_classical(&self, serve: &Serve, facts: &mut [cratarr_rules::crates::Facts]) -> Result<()>;
    /// Whether each file is Classical, or not, as its album is now (`app::classical::kind_stands`).
    fn classical_stands(&self, serve: &Serve, facts: &[cratarr_rules::crates::Facts]) -> Result<bool>;
    /// Each file with its record's words and its own (`app::words::build`).
    fn add_words(&self, serve: &Serve, album_of: &HashMap<String, String>, facts: &mut [cratarr_rules::crates::Facts]) -> Result<()>;
    /// Every album's labels as kept from Discogs, by its id (`app::discogs_facts::kept_labels`).
    fn kept_labels(&self, serve: &Serve) -> Result<HashMap<String, Vec<String>>>;
}
