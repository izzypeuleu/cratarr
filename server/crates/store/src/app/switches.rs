//! Connections switched off (0.9.6, the owner: every connection can be, as servers and Lidarr already can): every outside source
//! the server asks on its own (EQ1, SRC-3), and slskd. Off, Cratarr asks it nothing of its own; a person's own account's questions
//! (their scrobbles, their history's import) go on; its key is kept, and what it already brought stays. Kept as server choices
//! (`off:<name>`), and in memory once read: they are asked at every call.

use std::collections::HashMap;
use std::sync::Mutex;

use anyhow::Result;

pub const LASTFM: &str = "lastfm";
pub const DISCOGS: &str = "discogs";
pub const MUSICBRAINZ: &str = "musicbrainz";
pub const SLSKD: &str = "slskd";
/// Bandcamp (O4): its pages, its search box, its streams.
pub const BANDCAMP: &str = "bandcamp";
/// AcoustID (EQ1): a fetch's checks, a track's fingerprint looked up.
pub const ACOUSTID: &str = "acoustid";
/// ListenBrainz with no one's account (EQ1): Discover's and an artist's similar artists.
pub const LISTENBRAINZ: &str = "listenbrainz";
/// Wikidata and Wikimedia Commons (EQ1): an artist's picture and facts.
pub const WIKIMEDIA: &str = "wikimedia";
/// The Cover Art Archive (EQ1): a release's covers.
pub const COVERARTARCHIVE: &str = "coverartarchive";
/// TheAudioDB (EQ1): an artist's biography and picture.
pub const THEAUDIODB: &str = "theaudiodb";
/// Cratarr's reading of outside services on its own, in the background (O5, "Pause background reading"): MusicBrainz's lists, years
/// and works, harvest, Discogs' passes, artist info, Spotify's looks, Soulseek's list reads and its gate's AcoustID (Y7). Off, none
/// asks anything until it is on again, a pass stopping at its next question or album; what a page asks for still goes.
pub const BACKGROUND: &str = "background";

/// Whether an administrator paused the background reading (`BACKGROUND` off).
pub fn background_paused() -> bool {
    !is_on(BACKGROUND)
}

/// What a background read refused while background reading is paused says (Y7).
pub const PAUSED: &str = "Background reading is paused";

static KNOWN: Mutex<Option<HashMap<&'static str, bool>>> = Mutex::new(None);

/// The user data the switches are read from and written to: the server's, named once at its start (`read_from`). The one
/// process-wide read left of G3 (agreed 12-02, SCENARIOS-S3's "As built"): two servers in one process share one set of switches
/// until G1's per-App Switches, each server's own.
static FROM: std::sync::OnceLock<std::sync::Arc<crate::userdata::UserData>> = std::sync::OnceLock::new();

/// The switches read from `userdata`, the server's: once, at its start (`main`; a test's boot). A second is ignored.
pub fn read_from(userdata: std::sync::Arc<crate::userdata::UserData>) {
    let _ = FROM.set(userdata);
}

fn key(name: &str) -> String {
    format!("off:{name}")
}

/// Whether a connection is on (on unless switched off; on where nothing can be read).
pub fn is_on(name: &'static str) -> bool {
    if let Some(on) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|k| k.get(name)) {
        return *on;
    }
    let on = FROM.get().is_none_or(|ud| ud.import_choice(&key(name)).ok().flatten().is_none_or(|c| c != "1"));
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(name, on);
    on
}

/// Tests: the user data the switches read and write, the one a test's boot named, else one in memory named now (K6: what a
/// test reads to see nothing else wrote there).
#[cfg(any(test, feature = "test-utils"))]
pub fn user_data_for_tests() -> std::sync::Arc<crate::userdata::UserData> {
    FROM.get_or_init(|| std::sync::Arc::new(crate::userdata::UserData::open(None).expect("a user data in memory"))).clone()
}

/// Tests: a connection taken as switched on or off, nothing written; what it was, for the test to put back (Y12). Under
/// `TEST_STATE`.
#[cfg(any(test, feature = "test-utils"))]
pub fn set_for_tests(name: &'static str, on: bool) -> bool {
    let was = is_on(name);
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(name, on);
    was
}

/// Tests: the one lock for the state the whole process shares that some tests change (Y12): the switches, Bandcamp's and Discogs'
/// holds, a fetcher said down, the epoch clock pinned (`moment::PINNED`). A test that changes one takes it to write, and puts back
/// what was there; a test that only reads one another test changes takes it to read, beside the other readers (TS01: a hundred
/// of Soulseek's tests read `now()` alone, and waited for each other in turn).
#[cfg(any(test, feature = "test-utils"))]
pub static TEST_STATE: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

/// A connection switched on or off. Blocking.
pub fn set_on(name: &'static str, on: bool) -> Result<()> {
    let ud = FROM.get().ok_or_else(|| anyhow::anyhow!("Cratarr's own library is not open"))?;
    ud.set_import_choice(&key(name), if on { "" } else { "1" })?;
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(name, on);
    Ok(())
}
