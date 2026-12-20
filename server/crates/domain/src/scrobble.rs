//! Whether a counted play goes to the listening services (the owner, 2026-12-20, by question: "Count, scrobble past floor").
//! Cratarr's own history counts a play cut short for the time it got (the owner, 2026-11-02); a scrobble follows the services' own
//! rule, Last.fm's and ListenBrainz's alike: a track over 30 s, heard for half its length or 4 minutes, whichever comes first.
//! A tap's cut after a second never reaches them (0.19.8: 18 false scrobbles of one record in a minute). The rule is the rules
//! crate's (`cratarr_rules::scrobble`), which `rules.wasm` gives a device's own sending (decision 0091).

pub use cratarr_rules::scrobble::scrobbles;

#[cfg(test)]
mod tests {
    use super::scrobbles;

    #[test]
    fn a_play_scrobbles_past_the_services_floor() {
        let cases = [
            (None, None, true),
            (None, Some(209.0), true),
            (Some(1.0), Some(209.0), false),
            (Some(104.0), Some(209.0), false),
            (Some(104.5), Some(209.0), true),
            (Some(209.0), Some(209.0), true),
            (Some(239.0), Some(900.0), false),
            (Some(240.0), Some(900.0), true),
            (Some(25.0), Some(25.0), false),
            (Some(30.0), Some(30.0), false),
            (Some(29.0), None, false),
            (Some(30.0), None, true),
        ];
        for (heard, length, want) in cases {
            assert_eq!(scrobbles(heard, length), want, "heard {heard:?} of {length:?}");
        }
    }
}
