//! The one error type the services return; `api.rs` turns it into an HTTP status.

use crate::playlists::StoreError;
use crate::settings::ChangeError;

#[derive(Debug, thiserror::Error)]
pub enum ToggleError {
    #[error("nothing is playing")]
    NothingPlaying,
    #[error("the track is not in a library Cratarr can see, so it cannot be added to a playlist")]
    NotInLibrary,
    #[error("unknown playlist")]
    UnknownPlaylist,
    #[error("that repair is no longer offered")]
    NotOffered,
    #[error("there is no earlier version to go back to")]
    NothingToUndo,
    #[error("a playlist with that name already exists")]
    Exists,
    #[error("that is not a usable playlist name")]
    BadName,
    #[error("{0}")]
    CannotPlay(String),
    /// An action that cannot be done as asked (the album moved, the trash is gone…); shown as is.
    #[error("{0}")]
    Refused(String),
    /// Asks what cannot be answered (0.13, decision 0088: all of on an axis a track has one value on); shown as is.
    #[error("{0}")]
    Unanswerable(String),
    /// Not this account's to do (decision 0051): an administrator's, or another user's.
    #[error("{0}")]
    Forbidden(String),
    /// Not there for whoever asks (CN1: an upload hidden from all but its uploader and the administrators), said as is.
    #[error("{0}")]
    NotFound(String),
    /// What was there and is no more, said as is (RT01: a record not had that was forgotten, its id never given again).
    #[error("{0}")]
    Gone(String),
    /// Another user's shared device, from away from home (the owner, 2026-10-29: others use one's shared devices from
    /// home only).
    #[error("Works at home only.")]
    Fenced,
    /// A player's name another account's player has (decision 0051): the device takes another.
    #[error("{0} is another user's player.")]
    NameTaken(String),
    #[error("no Music library is set")]
    NoMusicFolder,
    #[error("settings cannot be saved: CRATARR_DATA_DIR is not set")]
    SettingsReadOnly,
    #[error("{0}")]
    BadSettings(String),
    #[error("{0:#}")]
    Upstream(#[from] anyhow::Error),
    /// What it is worked out from is being prepared (SCENARIOS-S3.1: the crate facts not built yet, the first start): no failure;
    /// the page keeps its loader and asks again.
    #[error("being prepared")]
    Preparing,
    /// A filter's build stopped by a newer ask from the same place (FB1): no failure; the page drops it quietly, as the newer answers.
    #[error("A newer filter took its place.")]
    Superseded,
}

impl ToggleError {
    /// The same error again, for another ask that waited on the run that failed (SCENARIOS-0181.3): its kind (the status it
    /// answers) and its words; an upstream error's chain as its words.
    pub fn again(&self) -> ToggleError {
        match self {
            ToggleError::NothingPlaying => ToggleError::NothingPlaying,
            ToggleError::NotInLibrary => ToggleError::NotInLibrary,
            ToggleError::UnknownPlaylist => ToggleError::UnknownPlaylist,
            ToggleError::NotOffered => ToggleError::NotOffered,
            ToggleError::NothingToUndo => ToggleError::NothingToUndo,
            ToggleError::Exists => ToggleError::Exists,
            ToggleError::BadName => ToggleError::BadName,
            ToggleError::CannotPlay(s) => ToggleError::CannotPlay(s.clone()),
            ToggleError::Refused(s) => ToggleError::Refused(s.clone()),
            ToggleError::Unanswerable(s) => ToggleError::Unanswerable(s.clone()),
            ToggleError::Forbidden(s) => ToggleError::Forbidden(s.clone()),
            ToggleError::NotFound(s) => ToggleError::NotFound(s.clone()),
            ToggleError::Gone(s) => ToggleError::Gone(s.clone()),
            ToggleError::Fenced => ToggleError::Fenced,
            ToggleError::NameTaken(s) => ToggleError::NameTaken(s.clone()),
            ToggleError::NoMusicFolder => ToggleError::NoMusicFolder,
            ToggleError::SettingsReadOnly => ToggleError::SettingsReadOnly,
            ToggleError::BadSettings(s) => ToggleError::BadSettings(s.clone()),
            ToggleError::Upstream(e) => ToggleError::Upstream(anyhow::anyhow!("{e:#}")),
            ToggleError::Preparing => ToggleError::Preparing,
            ToggleError::Superseded => ToggleError::Superseded,
        }
    }
}

/// What a failed write says to whoever asked (0.9.8, the owner): a folder Cratarr may not write to is one short line,
/// never the system's own words ("Read-only file system (os error 30)"); anything else as it is.
pub fn plain(message: String) -> String {
    if message.contains("(os error 30)") { READ_ONLY.to_string() } else { message }
}

/// A write refused because the music is mounted read-only.
pub const READ_ONLY: &str = "The music folder is read-only.";

impl From<ChangeError> for ToggleError {
    fn from(e: ChangeError) -> Self {
        ToggleError::BadSettings(e.to_string())
    }
}

impl From<cratarr_core::run::builds::Superseded> for ToggleError {
    fn from(_: cratarr_core::run::builds::Superseded) -> Self {
        ToggleError::Superseded
    }
}

impl From<StoreError> for ToggleError {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::Unknown => ToggleError::UnknownPlaylist,
            StoreError::NotOffered => ToggleError::NotOffered,
            StoreError::NothingToUndo => ToggleError::NothingToUndo,
            StoreError::Exists => ToggleError::Exists,
            StoreError::BadName => ToggleError::BadName,
            StoreError::Io(e) => ToggleError::Upstream(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_only_folder_is_one_short_line() {
        let raw = "writing /media/lidarr-music/A/B (1996)/cover.jpg: Read-only file system (os error 30)".to_string();
        assert_eq!(plain(raw), READ_ONLY);
        let other = "writing /media/A/cover.jpg: Permission denied (os error 13)".to_string();
        assert_eq!(plain(other.clone()), other, "any other failure as it is");
    }
}
