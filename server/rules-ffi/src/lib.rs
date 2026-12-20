//! Cratarr's rules for the Android app (Spike B, 0.11; the owner, 2026-10-30): the rules crate as the app's Kotlin calls
//! it, through UniFFI, so the app, the page (WebAssembly) and the server share one implementation. In every build of the
//! app (`rulesLibrary` in its Gradle build). The brake, what the app's sync of the library asks, and what a device answers for itself.

uniffi::setup_scaffolding!();

mod device;
mod device_index;
mod fresh;

/// How long a brake from `v0` to `to` lasts (ms), never shorter than `brake_ms`.
#[uniffi::export]
pub fn brake_length_ms(v0: f64, to: f64, brake_ms: f64) -> f64 {
    cratarr_rules::brake::length_ms(v0, to, brake_ms)
}

/// Its speed `t` ms after it was let go (×).
#[uniffi::export]
pub fn brake_v(v0: f64, to: f64, length: f64, t: f64) -> f64 {
    cratarr_rules::brake::v(v0, to, length, t)
}

/// Its way by `t` ms after it was let go (ms of track).
#[uniffi::export]
pub fn brake_way(v0: f64, to: f64, length: f64, t: f64) -> f64 {
    cratarr_rules::brake::way(v0, to, length, t)
}

/// How fast its speed changes `t` ms after it was let go (× a second).
#[uniffi::export]
pub fn brake_accel(v0: f64, to: f64, length: f64, t: f64) -> f64 {
    cratarr_rules::brake::accel(v0, to, length, t)
}

/// Whether a play the device's player counted scrobbles (0.19.9 item 17, rules::scrobble): heard and length in seconds, None
/// where not known.
#[uniffi::export]
pub fn scrobbles(heard_secs: Option<f64>, length_secs: Option<f64>) -> bool {
    cratarr_rules::scrobble::scrobbles(heard_secs, length_secs)
}

/// A track's level (SCENARIOS-TP18, rules::level): the factor its sound plays at, the dB shown for it, and whether it is its own.
#[derive(uniffi::Record)]
pub struct Level {
    pub factor: f64,
    pub shown_db: f64,
    pub known: bool,
}

/// The level a track plays at, decided at its start (held to its end): `track_down`/`album_down` the server's answer (None:
/// not measured, or the ask failed), `typical` the Level sheet's choice for an unknown track (else as it is).
#[uniffi::export]
pub fn level(track_down: Option<f64>, album_down: Option<f64>, album_wise: bool, typical: bool) -> Level {
    use cratarr_rules::level::{Downs, Unknown};
    let unknown = if typical { Unknown::Typical } else { Unknown::Untouched };
    let l = cratarr_rules::level::level(Downs { track: track_down, album: album_down }, album_wise, unknown);
    Level { factor: l.factor, shown_db: l.shown_db, known: l.known }
}

/// A queue neighbour of the playing track: its album, and whether a lane (Radio, Autoplay) put it there.
#[derive(uniffi::Record)]
pub struct LevelNeighbour {
    pub album: Option<String>,
    pub lane: bool,
}

/// Whether the playing track's album plays in its own order (its level is then the album's).
#[uniffi::export]
pub fn level_album_wise(album: Option<String>, prev: Option<LevelNeighbour>, next: Option<LevelNeighbour>, shuffled: bool) -> bool {
    cratarr_rules::level::album_wise(album.as_deref(), neighbour(&prev), neighbour(&next), shuffled)
}

/// A neighbour as the rule takes it (a fn, not a closure: a closure's return cannot borrow from its argument).
fn neighbour(x: &Option<LevelNeighbour>) -> Option<cratarr_rules::level::Neighbour<'_>> {
    x.as_ref().map(|x| cratarr_rules::level::Neighbour { album: x.album.as_deref(), lane: x.lane })
}

/// Levelling switched on or off: how long the playing track's level glides (ms).
#[uniffi::export]
pub fn level_switch_ms() -> u32 {
    cratarr_rules::level::SWITCH_MS
}

/// One entry of a credit as its text reads it (CRED.27): the artist's name and the phrase printed after it, if any.
#[derive(uniffi::Record)]
pub struct CreditEntry {
    pub name: String,
    pub phrase: Option<String>,
}

/// A credit as one text where only text fits, the notification's (NAMES.24's one formatter, CRED.27: each entry's phrase printed
/// after it, else "A & B", "A, B & C"), as the server and the page say it.
#[uniffi::export]
pub fn credit_text(entries: Vec<CreditEntry>) -> String {
    let entries: Vec<(&str, Option<&str>)> = entries.iter().map(|e| (e.name.as_str(), e.phrase.as_deref())).collect();
    cratarr_rules::names::credit_text(&entries)
}

/// The catalogue folder a library key of Cratarr's own names (`cratarr/<n>`, CU17's id for life; LI10): none for another server's
/// key or a 0.17 path (`crates::own_folder`, vectors `tests/vectors/library_keys.json`). The device asks it of a queue track's copy.
#[uniffi::export]
pub fn own_folder(key: String) -> Option<i64> {
    cratarr_rules::crates::own_folder(&key)
}

/// LI10's own version (`crates::LIBRARY_KEYS_STEP`): the device's one step is due while it was last done below it, never by the
/// index's version.
#[uniffi::export]
pub fn library_keys_step() -> u32 {
    cratarr_rules::crates::LIBRARY_KEYS_STEP
}
