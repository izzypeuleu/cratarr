//! The server as the stores below it see it (SPLIT-PLAN P4, P5): `Serve` sits above the catalogue, which holds its own
//! (`Catalogue::attach_server`, G3: no process-wide copy), and MusicBrainz' status, handed it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;

use crate::catalogue::Catalogue;
use crate::serve::library::Library;
use crate::userdata::UserData;

/// What of the server the stores below it read, and what the crates' facts take from above (`Catalogue::crate_facts`).
pub trait ServeView: Send + Sync {
    fn userdata(&self) -> &Arc<UserData>;
    fn library(&self) -> &Arc<Library>;
    /// Cratarr's data folder.
    fn data_dir(&self) -> Option<PathBuf>;
    /// When the library was last built, epoch seconds.
    fn built_at(&self) -> i64;
    /// When a build last built something (a folder, or the whole library), epoch seconds.
    fn changed_at(&self) -> i64;
    /// `changed_at` as the crate facts read it: a build of no folder changes nothing of them (issue #12), nor does one for the words
    /// store's genres alone, but for Classical (`Library::builds_for_genres`).
    fn facts_changed_at(&self) -> i64;
    fn has_catalogue(&self) -> bool;
    fn catalogue(&self) -> &Arc<Catalogue>;
    /// What the library's words are made from, cheaply (`app::words::stamp`).
    fn words_stamp(&self) -> i64;
    /// What Classical is made of, cheaply (`app::classical::stamp`).
    fn classical_stamp(&self) -> i64;
    /// Classical where its album is one (`app::classical::add_kind`).
    fn add_classical(&self, facts: &mut [cratarr_rules::crates::Facts]) -> Result<()>;
    /// Whether each of these files is Classical, or not, as its album is now: nothing of `add_classical`'s to change.
    fn classical_stands(&self, facts: &[cratarr_rules::crates::Facts]) -> Result<bool>;
    /// Each file with its record's words and its own (`app::words::build`).
    fn add_words(&self, album_of: &HashMap<String, String>, facts: &mut [cratarr_rules::crates::Facts]) -> Result<()>;
    /// Every album's labels as kept from Discogs, by its id (`app::discogs_facts::kept_labels`).
    fn kept_labels(&self) -> Result<HashMap<String, Vec<String>>>;
}


/// Tests: a server of the store's own for a catalogue, as `Serve` lies above the store: its user data and a library in memory,
/// nothing classical, no words, no labels; its library not attached as the catalogue's (its credits read as with none). Held by the
/// catalogue it is given to (`held_by`).
#[cfg(any(test, feature = "test-utils"))]
pub struct StandInForTests {
    userdata: Arc<UserData>,
    library: Arc<Library>,
    catalogue: Arc<Catalogue>,
}

#[cfg(any(test, feature = "test-utils"))]
impl StandInForTests {
    /// A stand-in server attached to `cat` and held by it.
    pub fn held_by(cat: &Catalogue) {
        let me = Arc::new(Self {
            userdata: Arc::new(UserData::open(None).expect("an in-memory user data")),
            library: Arc::new(Library::open(None).expect("an in-memory library")),
            catalogue: Arc::new(Catalogue::open(None, Vec::new()).expect("an in-memory catalogue")),
        });
        cat.hold_server_for_tests(me);
    }
}

#[cfg(any(test, feature = "test-utils"))]
impl ServeView for StandInForTests {
    fn userdata(&self) -> &Arc<UserData> {
        &self.userdata
    }
    fn library(&self) -> &Arc<Library> {
        &self.library
    }
    fn data_dir(&self) -> Option<PathBuf> {
        None
    }
    fn built_at(&self) -> i64 {
        0
    }
    fn changed_at(&self) -> i64 {
        0
    }
    fn facts_changed_at(&self) -> i64 {
        0
    }
    fn has_catalogue(&self) -> bool {
        false
    }
    fn catalogue(&self) -> &Arc<Catalogue> {
        &self.catalogue
    }
    fn words_stamp(&self) -> i64 {
        0
    }
    fn classical_stamp(&self) -> i64 {
        0
    }
    fn add_classical(&self, _facts: &mut [cratarr_rules::crates::Facts]) -> Result<()> {
        Ok(())
    }
    fn classical_stands(&self, _facts: &[cratarr_rules::crates::Facts]) -> Result<bool> {
        Ok(true)
    }
    fn add_words(&self, _album_of: &HashMap<String, String>, _facts: &mut [cratarr_rules::crates::Facts]) -> Result<()> {
        Ok(())
    }
    fn kept_labels(&self) -> Result<HashMap<String, Vec<String>>> {
        Ok(HashMap::new())
    }
}
