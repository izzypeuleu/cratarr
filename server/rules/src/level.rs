//! Levelling (decision 0035; SCENARIOS-TP18): the one rule for how loud a track plays, the page's (rules.wasm), the app's
//! (rules-ffi) and the server's (`turned_down` for the gain answer). A track's level is decided at its start and held to its
//! end (the owner, 2026-11-26: a queue change applies from the next track); only Levelling switched on or off glides, over
//! [`SWITCH_MS`]. shared/rules.json's `level` holds the hand tables every build checks against.

/// The level of a track nothing was measured of, as a typical track (the device's "Typical" choice).
pub const UNKNOWN_DB: f64 = -6.0;
/// Levelling switched on or off: the playing track turns to its new level over this long, never at once.
pub const SWITCH_MS: u32 = 1_000;

/// The dB a track is turned down by, from its gain and peak (the server's answer, `trackDown`/`albumDown`): the gain, never
/// past the peak (no clipping) and never up (0 or less); none without a gain. To 2 decimals.
pub fn turned_down(gain: Option<f64>, peak: Option<f64>) -> Option<f64> {
    let gain = gain?;
    let room = peak.filter(|p| *p > 0.0).map_or(f64::INFINITY, |p| -20.0 * p.log10());
    Some((gain.min(room).min(0.0) * 100.0).round() / 100.0)
}

/// A queue neighbour of the playing track: its album, and whether a lane put it there (Radio's, Autoplay's).
#[derive(Debug, Clone, Copy)]
pub struct Neighbour<'a> {
    pub album: Option<&'a str>,
    pub lane: bool,
}

/// An album plays in its own order: unshuffled, and a queue neighbour no lane put there is of the playing track's album.
pub fn album_wise(album: Option<&str>, prev: Option<Neighbour>, next: Option<Neighbour>, shuffled: bool) -> bool {
    let Some(album) = album.filter(|a| !a.is_empty()) else { return false };
    let of_it = |n: Option<Neighbour>| n.is_some_and(|n| !n.lane && n.album == Some(album));
    !shuffled && (of_it(prev) || of_it(next))
}

/// What a device does with a track nothing was measured of (its Level sheet's choice).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unknown {
    /// As a typical track: [`UNKNOWN_DB`].
    Typical,
    /// As it is: 0 dB.
    Untouched,
}

/// The server's gain answer for a track: `trackDown` and `albumDown`. A failed or empty answer is both None.
#[derive(Debug, Clone, Copy, Default)]
pub struct Downs {
    pub track: Option<f64>,
    pub album: Option<f64>,
}

/// The level a track plays at: the factor its sound is multiplied by (never above 1), the dB shown for it (one decimal,
/// rounded from the dB, the same on every device), and whether it is the track's own (measured) level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    pub factor: f64,
    pub shown_db: f64,
    pub known: bool,
}

/// The level a track plays at, decided at its start. In its album's order the album's figure (the track's where the album
/// has none); else the track's own; nothing known: the device's choice. Levelling off, or a device's own music: the caller
/// does not ask (factor 1).
pub fn level(d: Downs, album_wise: bool, unknown: Unknown) -> Level {
    let down = if album_wise { d.album.or(d.track) } else { d.track };
    let db = down.unwrap_or(match unknown {
        Unknown::Typical => UNKNOWN_DB,
        Unknown::Untouched => 0.0,
    });
    // Never up: the player only lowers. `+ 0.0` keeps a -0.0 from showing as "-0".
    let db = db.min(0.0);
    Level { factor: 10f64.powf(db / 20.0), shown_db: (db * 10.0).round() / 10.0 + 0.0, known: down.is_some() }
}
