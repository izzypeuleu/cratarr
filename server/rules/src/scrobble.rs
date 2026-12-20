//! Whether a counted play goes to the listening services (the owner, 2026-12-20, by question: "Count, scrobble past floor").
//! Cratarr's own history counts a play cut short for the time it got (the owner, 2026-11-02); a scrobble follows the services' own
//! rule, Last.fm's and ListenBrainz's alike: a track over 30 s, heard for half its length or 4 minutes, whichever comes first.
//! A tap's cut after a second never reaches them (0.19.8: 18 false scrobbles of one record in a minute). One rule for the server's
//! queue and a device's own sending (decision 0091), the latter through `rules.wasm`'s `scrobbles`.

/// The shortest track that scrobbles, and the most a long one must be heard (Last.fm's numbers, ListenBrainz's too).
const SHORTEST: f64 = 30.0;
const ENOUGH: f64 = 240.0;

/// Whether a counted play scrobbles: `heard` and `length` in seconds as the player reported them. Heard unknown (a Subsonic app's
/// own scrobble, which applied the rule itself): it does. Length unknown: heard 30 s at least. Pure.
pub fn scrobbles(heard: Option<f64>, length: Option<f64>) -> bool {
    match (heard, length) {
        (None, _) => true,
        (Some(heard), Some(length)) => length > SHORTEST && heard >= (length / 2.0).min(ENOUGH),
        (Some(heard), None) => heard >= SHORTEST,
    }
}
