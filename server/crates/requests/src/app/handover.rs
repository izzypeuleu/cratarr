//! A request's hand-over, read from and written to its stored line (`fetched`), in one place (0.19.9, the owner, 2026-12-20, by
//! question: "One reader now, table in 0.21"). The line keeps today's words; `line_of` reads them into the domain's
//! [`Handed`], `handover_line` writes them from it, and no other code reads the words (SCENARIOS DW1', N29, N35). 0.21 stores the
//! state as the request's own column and this pair goes.
//!
//! The line is segments joined by "; ": Lidarr's part (its words when it took the record, "Not handed over to Lidarr: …" when it
//! didn't), Soulseek's ("Soulseek searches for it"), then a stop mark where Lidarr was told to stop or kept on. A line about the
//! house's copy into the asker's own music, or a wait, is the whole line.

use super::requests::{
    ALREADY_HAD, COPIED_INTO_OWN, LIDARR_AWAY, LIDARR_KEPT, LIDARR_TO_TELL, LIDARR_TOLD, NOT_COPIED, SOULSEEK_SEARCHES, STOPPED_ON_ARRIVAL, WAITS_FOR_RELEASE,
    WAITS_FOR_ROOM, WAITS_FOR_SPACE,
};
use cratarr_domain::request::{Handed, House, Lidarr, On, Wait};

/// What a stored line says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// What was handed, and to whom (the house's copy too).
    Handed(Handed),
    /// It waits (for room, for space, for its release): the line as written, which its own readers keep.
    Waits(String),
    /// Words no rule wrote: read as nothing handed (N34: never an error), and the round hands it again.
    Unread(String),
}

/// The stored line read (DW20): never an error, never a panic (N34). None, or an empty line, is nothing handed yet.
pub fn line_of(fetched: Option<&str>) -> Line {
    let Some(text) = fetched.filter(|t| !t.is_empty()) else { return Line::Handed(Handed::default()) };
    // The house's lines and the waits are the whole line.
    let house = |h: House| Line::Handed(Handed { house: h, ..Handed::default() });
    if text == ALREADY_HAD {
        return house(House::AlreadyHad);
    }
    if text == COPIED_INTO_OWN {
        return house(House::Copied);
    }
    if let Some(why) = text.strip_prefix(NOT_COPIED).and_then(|r| r.strip_prefix(": ")) {
        return house(House::NotCopied(why.to_owned()));
    }
    if text == WAITS_FOR_ROOM || text == WAITS_FOR_SPACE || text.starts_with(WAITS_FOR_RELEASE) {
        return Line::Waits(text.to_owned());
    }
    if text == NO_FETCHER {
        return Line::Handed(Handed::default());
    }
    let mut parts: Vec<&str> = text.split("; ").collect();
    // A stop mark last.
    let stop = match parts.last().copied() {
        Some(STOPPED_ON_ARRIVAL) => Some(Lidarr::StoppedOnArrival),
        Some(LIDARR_TO_TELL) => Some(Lidarr::StopOwed),
        Some(LIDARR_TOLD) => Some(Lidarr::StoppedTakenBack),
        Some(LIDARR_KEPT) => Some(Lidarr::KeptForAnother),
        _ => None,
    };
    if stop.is_some() {
        parts.pop();
    }
    let soulseek = parts.last() == Some(&SOULSEEK_SEARCHES);
    if soulseek {
        parts.pop();
    }
    let (lidarr, said) = match parts.as_slice() {
        [] => (Lidarr::NotYet, None),
        [one] if *one == LIDARR_AWAY => (Lidarr::Away, None),
        [one] => match one.strip_prefix(NOT_HANDED) {
            Some(rest) if rest.starts_with(DOES_NOT_KNOW) => (Lidarr::Unknown, Some(rest)),
            // 0.19.8 and before wrote an away hand-over's own error, after the step it failed at ("asking Lidarr: ") or none
            // (DW20); 0.21's column drops this.
            Some(rest) if rest.contains(AWAY_ERROR) => (Lidarr::Away, Some(rest)),
            // Lidarr failing in itself (a server error) is away (DW6), as 0.19.8 wrote it.
            Some(rest) if rest.strip_prefix(ANSWERED).is_some_and(|status| status.starts_with('5')) => (Lidarr::Away, Some(rest)),
            Some(rest) => (Lidarr::Refused, Some(rest)),
            None if TOOK.contains(one) => (Lidarr::Took, Some(*one)),
            None => return Line::Unread(text.to_owned()),
        },
        _ => return Line::Unread(text.to_owned()),
    };
    let lidarr = match (stop, lidarr) {
        (Some(stopped), Lidarr::Took) => stopped,
        (Some(_), _) => return Line::Unread(text.to_owned()),
        (None, l) => l,
    };
    Line::Handed(Handed { lidarr, soulseek, house: House::Nothing, said: said.map(str::to_owned) })
}

/// The stored line written from what was handed (DW1'): `line_of(Some(&handover_line(h)))` gives `h` back.
pub fn handover_line(handed: &Handed) -> String {
    match &handed.house {
        House::AlreadyHad => return ALREADY_HAD.to_owned(),
        House::Copied => return COPIED_INTO_OWN.to_owned(),
        House::NotCopied(why) => return format!("{NOT_COPIED}: {why}"),
        House::Nothing | House::CopyOwed => {}
    }
    let said = handed.said.as_deref().unwrap_or_default();
    let not_handed = |words: &str| format!("{NOT_HANDED}{words}");
    let (lidarr, stop) = match handed.lidarr {
        Lidarr::NotYet | Lidarr::StoppedForSpace => (None, None),
        Lidarr::Took => (Some(said.to_owned()), None),
        Lidarr::Unknown | Lidarr::Refused => (Some(not_handed(said)), None),
        Lidarr::Away => (Some(if said.is_empty() { LIDARR_AWAY.to_owned() } else { not_handed(said) }), None),
        Lidarr::StoppedOnArrival => (Some(said.to_owned()), Some(STOPPED_ON_ARRIVAL)),
        Lidarr::StopOwed => (Some(said.to_owned()), Some(LIDARR_TO_TELL)),
        Lidarr::StoppedTakenBack => (Some(said.to_owned()), Some(LIDARR_TOLD)),
        Lidarr::KeptForAnother => (Some(said.to_owned()), Some(LIDARR_KEPT)),
    };
    let parts: Vec<&str> = lidarr.as_deref().into_iter().chain(handed.soulseek.then_some(SOULSEEK_SEARCHES)).chain(stop).collect();
    if parts.is_empty() { NO_FETCHER.to_owned() } else { parts.join("; ") }
}

/// The line a user sees (DW3; the owner, 2026-12-20: a Want Lidarr didn't know says only "Soulseek searches for it"): while
/// something fetches, only what fetches, Lidarr's miss left to the log; where nothing does, what went wrong. Other lines as stored.
pub fn shown_line(handed: &Handed, on: On) -> String {
    if !handing(handed) {
        return handover_line(handed);
    }
    if handed.fetches(on) {
        let took = (handed.lidarr == Lidarr::Took && on.lidarr).then(|| handed.said.as_deref().unwrap_or_default());
        return took.into_iter().chain((handed.soulseek && on.soulseek).then_some(SOULSEEK_SEARCHES)).collect::<Vec<_>>().join("; ");
    }
    let lidarr = match handed.lidarr {
        Lidarr::Unknown => Some("Lidarr doesn't know it"),
        Lidarr::Away => Some("Lidarr can't be reached"),
        Lidarr::Refused => Some("Lidarr refused it"),
        _ => None,
    };
    let soulseek = if on.soulseek { "Soulseek isn't searching for it" } else { "Soulseek is off" };
    match lidarr {
        Some(l) => format!("{NOTHING_FETCHES}{l}, and {soulseek}"),
        None => format!("{NOTHING_FETCHES}no fetcher is connected"),
    }
}

/// Whether the fetchers are on a hand-over: neither a house line nor a stop (the one reader of it: the line shown, Health's items).
pub(crate) fn handing(handed: &Handed) -> bool {
    matches!(handed.house, House::Nothing | House::CopyOwed) && matches!(handed.lidarr, Lidarr::NotYet | Lidarr::Took | Lidarr::Unknown | Lidarr::Refused | Lidarr::Away)
}

/// What a line says the request waits for (DW1': the one reader of the waits), and the day a release waits for where the line
/// names one.
pub(crate) fn wait_of(fetched: Option<&str>) -> Option<(Wait, Option<String>)> {
    let Line::Waits(text) = line_of(fetched) else { return None };
    if text == WAITS_FOR_ROOM {
        Some((Wait::Room, None))
    } else if text == WAITS_FOR_SPACE {
        Some((Wait::Space, None))
    } else {
        let day = text.strip_prefix(WAITS_FOR_RELEASE).map(str::trim).filter(|d| !d.is_empty()).map(str::to_owned);
        Some((Wait::Release, day))
    }
}

/// Whether a line says the house's copy for its asker was looked at already (C52, T5, AL02; DW1'): copied, not copied (why), nothing
/// to copy into, or waiting for room or for space.
pub(crate) fn house_looked(fetched: Option<&str>) -> bool {
    match line_of(fetched) {
        Line::Handed(h) => matches!(h.house, House::AlreadyHad | House::Copied | House::NotCopied(_)),
        Line::Waits(_) => matches!(wait_of(fetched), Some((Wait::Room | Wait::Space, _))),
        Line::Unread(_) => false,
    }
}

/// Whether a taken-back request's Lidarr is still to be told to stop (X2; DW1').
pub(crate) fn stop_owed(fetched: Option<&str>) -> bool {
    matches!(line_of(fetched), Line::Handed(h) if h.lidarr == Lidarr::StopOwed)
}

/// What a line says of Lidarr (RQ01.3; DW1'), as the Requests page shows Lidarr's part: its words when it took the record, with
/// its stop mark, or why it was not handed over; Soulseek's part left out. Words no rule wrote are shown as stored, as the page
/// showed them before (the truth principle; N34 reads them as nothing handed). None where Lidarr has no part.
pub(crate) fn lidarr_words(fetched: Option<&str>) -> Option<String> {
    let h = match line_of(fetched) {
        Line::Handed(h) => h,
        Line::Unread(text) => return Some(text),
        Line::Waits(_) => return None,
    };
    if !matches!(h.house, House::Nothing | House::CopyOwed) || matches!(h.lidarr, Lidarr::NotYet | Lidarr::StoppedForSpace) {
        return None;
    }
    Some(handover_line(&Handed { soulseek: false, house: House::Nothing, ..h }))
}

/// A taken-back request's line once Lidarr was told to stop, is still to be told, or goes on for another (X2; DW1'): `stop` in
/// place of any stop it had, so the line reads again (one taken back after its arrival stop loses the arrival's mark). None where
/// Lidarr never took it. Pure.
pub(crate) fn stop_line(fetched: Option<&str>, stop: Lidarr) -> Option<String> {
    let Line::Handed(h) = line_of(fetched) else { return None };
    lidarr_took(fetched).then(|| handover_line(&Handed { lidarr: stop, ..h }))
}

/// Where nothing fetches the record, the line's start (DW9, DW10).
const NOTHING_FETCHES: &str = "Nothing fetches it: ";

/// Lidarr's part where it didn't take the record.
const NOT_HANDED: &str = "Not handed over to Lidarr: ";
/// Lidarr's answer where it doesn't know the record by its names.
const DOES_NOT_KNOW: &str = cratarr_fetchers::lidarr::DOES_NOT_KNOW;
/// How 0.19.8 and before wrote an away hand-over (reqwest's words); 0.21's column drops it.
const AWAY_ERROR: &str = "error sending request";
const ANSWERED: &str = cratarr_fetchers::lidarr::ANSWERED;
/// Nothing handed: no fetcher on.
pub const NO_FETCHER: &str = "Not handed over: no fetcher is connected, or they are switched off";
/// Lidarr's words when it takes the record: the fetcher's closed set (DW20).
const TOOK: [&str; 4] = cratarr_fetchers::lidarr::TOOK;

/// Whether Lidarr took the record (DW1': the one reader of it): it looks for it, has it, or did and was told to stop or kept on.
pub(crate) fn lidarr_took(fetched: Option<&str>) -> bool {
    matches!(line_of(fetched), Line::Handed(h) if matches!(h.lidarr, Lidarr::Took | Lidarr::StoppedOnArrival | Lidarr::StopOwed | Lidarr::StoppedTakenBack | Lidarr::KeptForAnother))
}

/// Whether Lidarr took the record and is at it still: [`lidarr_took`], not told to stop on its arrival.
pub(crate) fn lidarr_at_it(fetched: Option<&str>) -> bool {
    lidarr_took(fetched) && !matches!(line_of(fetched), Line::Handed(h) if h.lidarr == Lidarr::StoppedOnArrival)
}

/// Whether Lidarr was away for the record (out of reach, or failing in itself): the round asks it again (DW5, DW20).
pub(crate) fn lidarr_away(fetched: Option<&str>) -> bool {
    matches!(line_of(fetched), Line::Handed(h) if h.lidarr == Lidarr::Away)
}

/// Whether Lidarr should have had the record and did not (didn't know it, refused it, was away), or the line is no rule's words
/// (N34: read as nothing handed).
pub(crate) fn lidarr_missed(fetched: Option<&str>) -> bool {
    match line_of(fetched) {
        Line::Handed(h) => matches!(h.lidarr, Lidarr::Unknown | Lidarr::Refused | Lidarr::Away),
        Line::Unread(_) => true,
        Line::Waits(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handed(lidarr: Lidarr, soulseek: bool, said: Option<&str>) -> Line {
        Line::Handed(Handed { lidarr, soulseek, house: House::Nothing, said: said.map(str::to_owned) })
    }
    fn house(h: House) -> Line {
        Line::Handed(Handed { house: h, ..Handed::default() })
    }

    /// Today's exact lines, each read into its state (DW18'): every constant, the shapes the tests write, and the 57 production
    /// lines' shape (a Discogs-only Want Lidarr didn't know, Soulseek searching; names replaced). Red first: nothing read them.
    #[test]
    fn todays_lines_read_into_their_state() {
        let rows: Vec<(String, Line)> = vec![
            ("Lidarr is looking for it".into(), handed(Lidarr::Took, false, Some("Lidarr is looking for it"))),
            ("Lidarr added it and is looking for it; Soulseek searches for it".into(), handed(Lidarr::Took, true, Some("Lidarr added it and is looking for it"))),
            ("Lidarr has it already".into(), handed(Lidarr::Took, false, Some("Lidarr has it already"))),
            ("Lidarr will fetch it when it comes out".into(), handed(Lidarr::Took, false, Some("Lidarr will fetch it when it comes out"))),
            (
                "Not handed over to Lidarr: Lidarr does not know Rowan Fell's Record by Oda Brenn; Soulseek searches for it".into(),
                handed(Lidarr::Unknown, true, Some("Lidarr does not know Rowan Fell's Record by Oda Brenn")),
            ),
            (LIDARR_AWAY.into(), handed(Lidarr::Away, false, None)),
            (format!("{LIDARR_AWAY}; {SOULSEEK_SEARCHES}"), handed(Lidarr::Away, true, None)),
            (
                "Not handed over to Lidarr: error sending request for url (http://lidarr.test:8686/api/v1/album)".into(),
                handed(Lidarr::Away, false, Some("error sending request for url (http://lidarr.test:8686/api/v1/album)")),
            ),
            // Lidarr failing in itself (a server error) is away, as 0.19.8 wrote it; any other answer is about the record.
            (
                "Not handed over to Lidarr: Lidarr answered 503 Service Unavailable; Soulseek searches for it".into(),
                handed(Lidarr::Away, true, Some("Lidarr answered 503 Service Unavailable")),
            ),
            ("Not handed over to Lidarr: Lidarr answered 500 Internal Server Error".into(), handed(Lidarr::Away, false, Some("Lidarr answered 500 Internal Server Error"))),
            ("Not handed over to Lidarr: Lidarr answered 400 Bad Request".into(), handed(Lidarr::Refused, false, Some("Lidarr answered 400 Bad Request"))),
            // As production holds them (0.19.8): the step it failed at before reqwest's words.
            (
                "Not handed over to Lidarr: asking Lidarr: error sending request for url (http://lidarr.test:8686/api/v1/album/lookup); Soulseek searches for it".into(),
                handed(Lidarr::Away, true, Some("asking Lidarr: error sending request for url (http://lidarr.test:8686/api/v1/album/lookup)")),
            ),
            (
                "Not handed over to Lidarr: telling Lidarr: error sending request for url (http://lidarr.test:8686/api/v1/album)".into(),
                handed(Lidarr::Away, false, Some("telling Lidarr: error sending request for url (http://lidarr.test:8686/api/v1/album)")),
            ),
            (
                "Not handed over to Lidarr: Lidarr has no quality profile, metadata profile or root folder to add it with; Soulseek searches for it".into(),
                handed(Lidarr::Refused, true, Some("Lidarr has no quality profile, metadata profile or root folder to add it with")),
            ),
            (SOULSEEK_SEARCHES.into(), handed(Lidarr::NotYet, true, None)),
            ("Not handed over: no fetcher is connected, or they are switched off".into(), handed(Lidarr::NotYet, false, None)),
            (format!("Lidarr added it and is looking for it; {STOPPED_ON_ARRIVAL}"), handed(Lidarr::StoppedOnArrival, false, Some("Lidarr added it and is looking for it"))),
            (
                format!("Lidarr is looking for it; {SOULSEEK_SEARCHES}; {STOPPED_ON_ARRIVAL}"),
                handed(Lidarr::StoppedOnArrival, true, Some("Lidarr is looking for it")),
            ),
            (format!("Lidarr is looking for it; {LIDARR_TO_TELL}"), handed(Lidarr::StopOwed, false, Some("Lidarr is looking for it"))),
            (format!("Lidarr is looking for it; {LIDARR_TOLD}"), handed(Lidarr::StoppedTakenBack, false, Some("Lidarr is looking for it"))),
            (format!("Lidarr is looking for it; {LIDARR_KEPT}"), handed(Lidarr::KeptForAnother, false, Some("Lidarr is looking for it"))),
            (ALREADY_HAD.into(), house(House::AlreadyHad)),
            (COPIED_INTO_OWN.into(), house(House::Copied)),
            (format!("{NOT_COPIED}: no room left"), house(House::NotCopied("no room left".into()))),
            (WAITS_FOR_ROOM.into(), Line::Waits(WAITS_FOR_ROOM.into())),
            (WAITS_FOR_SPACE.into(), Line::Waits(WAITS_FOR_SPACE.into())),
            (format!("{WAITS_FOR_RELEASE} 2027-02-05"), Line::Waits(format!("{WAITS_FOR_RELEASE} 2027-02-05"))),
        ];
        for (text, want) in &rows {
            assert_eq!(&line_of(Some(text)), want, "{text}");
            // Written back, the same words (DW1': the pair can't drift).
            if let Line::Handed(h) = want {
                assert_eq!(&handover_line(h), text, "written back");
            }
        }
    }

    /// DW3: while something fetches, the line says only what does (a Discogs-only Want: "Soulseek searches for it", Lidarr's miss
    /// left to the log); where nothing does, why. Red first: the stored line was shown, "Not handed over to Lidarr: …" in red.
    #[test]
    fn the_line_shown_says_what_fetches() {
        let on = On { lidarr: true, soulseek: true };
        let h = |lidarr: Lidarr, soulseek: bool, said: Option<&str>| Handed { lidarr, soulseek, house: House::Nothing, said: said.map(str::to_owned) };
        let unknown = Some("Lidarr does not know Rowan Fell's Record by Oda Brenn");
        assert_eq!(shown_line(&h(Lidarr::Unknown, true, unknown), on), SOULSEEK_SEARCHES);
        assert_eq!(shown_line(&h(Lidarr::Away, true, None), on), SOULSEEK_SEARCHES);
        assert_eq!(shown_line(&h(Lidarr::Refused, true, Some("Lidarr has no root folder")), on), SOULSEEK_SEARCHES);
        assert_eq!(shown_line(&h(Lidarr::Took, true, Some("Lidarr is looking for it")), on), "Lidarr is looking for it; Soulseek searches for it");
        assert_eq!(shown_line(&h(Lidarr::Took, false, Some("Lidarr has it already")), on), "Lidarr has it already");
        // Nothing fetches it: why, in one line (DW9, DW10).
        let off = On { lidarr: true, soulseek: false };
        assert_eq!(shown_line(&h(Lidarr::Unknown, true, unknown), off), "Nothing fetches it: Lidarr doesn't know it, and Soulseek is off");
        assert_eq!(shown_line(&h(Lidarr::Away, false, None), off), "Nothing fetches it: Lidarr can't be reached, and Soulseek is off");
        assert_eq!(shown_line(&h(Lidarr::Refused, false, Some("Lidarr has no root folder")), off), "Nothing fetches it: Lidarr refused it, and Soulseek is off");
        assert_eq!(shown_line(&h(Lidarr::NotYet, false, None), On { lidarr: false, soulseek: false }), "Nothing fetches it: no fetcher is connected");
        // The house's lines and the stops as stored.
        assert_eq!(shown_line(&Handed { house: House::AlreadyHad, ..Handed::default() }, on), ALREADY_HAD);
        let stopped = h(Lidarr::StoppedOnArrival, false, Some("Lidarr is looking for it"));
        assert_eq!(shown_line(&stopped, on), handover_line(&stopped));
    }

    /// Nothing handed yet, and words no rule wrote: never an error (N34).
    /// DW1': the readers that read the words themselves, read through `line_of`, each as it read them, a test each: the waits
    /// and the day a release waits for. Red first: nothing said.
    #[test]
    fn the_waits_read_through_line_of() {
        assert_eq!(super::wait_of(Some(WAITS_FOR_ROOM)), Some((Wait::Room, None)));
        assert_eq!(super::wait_of(Some(WAITS_FOR_SPACE)), Some((Wait::Space, None)));
        assert_eq!(super::wait_of(Some("Waits for its release: 4 Dec")), Some((Wait::Release, Some("4 Dec".into()))));
        assert_eq!(super::wait_of(Some(WAITS_FOR_RELEASE)), Some((Wait::Release, None)), "no day");
        assert_eq!(super::wait_of(Some("Lidarr is looking for it")), None);
        assert_eq!(super::wait_of(None), None);
    }

    /// DW1': the house's lines and the room and space waits as the copy looked at.
    #[test]
    fn the_house_lines_read_through_line_of() {
        for f in [COPIED_INTO_OWN, ALREADY_HAD, WAITS_FOR_ROOM, WAITS_FOR_SPACE, "Not copied into your music: Cratarr can't write in your music (read-only mount)"] {
            assert!(super::house_looked(Some(f)), "{f}");
        }
        for f in [None, Some(SOULSEEK_SEARCHES), Some("Waits for its release: 4 Dec"), Some("Lidarr is looking for it")] {
            assert!(!super::house_looked(f), "{f:?}");
        }
    }

    /// DW1': a stop still to be told.
    #[test]
    fn a_stop_owed_reads_through_line_of() {
        assert!(super::stop_owed(Some("Lidarr is looking for it; Soulseek searches for it; Lidarr to be told to stop")));
        assert!(!super::stop_owed(Some("Lidarr is looking for it; Lidarr told to stop")));
        assert!(!super::stop_owed(Some("Lidarr is looking for it")));
    }

    /// DW1': Lidarr's part of the line, its stop mark with it and Soulseek's left out.
    #[test]
    fn lidarrs_words_read_through_line_of() {
        let words = |f: &str| super::lidarr_words(Some(f));
        assert_eq!(words("Lidarr is looking for it; Soulseek searches for it"), Some("Lidarr is looking for it".into()));
        assert_eq!(words("Lidarr added it and is looking for it; Lidarr told to stop: it arrived"), Some("Lidarr added it and is looking for it; Lidarr told to stop: it arrived".into()));
        assert_eq!(
            words("Not handed over to Lidarr: Lidarr does not know Quiet Lanes by Rowan Fell; Soulseek searches for it"),
            Some("Not handed over to Lidarr: Lidarr does not know Quiet Lanes by Rowan Fell".into())
        );
        assert_eq!(words(LIDARR_AWAY), Some(LIDARR_AWAY.into()));
        let old = "Not handed over: Lidarr answered 500 Internal Server Error";
        assert_eq!(words(old), Some(old.into()), "0.19.8's line no rule reads: shown as stored");
        assert_eq!(words(SOULSEEK_SEARCHES), None, "Soulseek's alone");
        assert_eq!(words(WAITS_FOR_ROOM), None);
        assert_eq!(words(COPIED_INTO_OWN), None);
    }

    /// X2, DW1': a request taken back writes its stop in place of any it had, so its line reads again: taken back after its arrival
    /// stop, the arrival's mark goes. One Lidarr never took writes none. Red first: never written.
    #[test]
    fn a_stop_takes_the_place_of_the_one_before() {
        let took = "Lidarr is looking for it";
        assert_eq!(super::stop_line(Some(took), Lidarr::StopOwed), Some(format!("{took}; {LIDARR_TO_TELL}")));
        assert_eq!(super::stop_line(Some(&format!("{took}; {SOULSEEK_SEARCHES}; {LIDARR_TO_TELL}")), Lidarr::StoppedTakenBack), Some(format!("{took}; {SOULSEEK_SEARCHES}; {LIDARR_TOLD}")));
        let arrived = format!("{took}; {STOPPED_ON_ARRIVAL}");
        let written = super::stop_line(Some(&arrived), Lidarr::StoppedTakenBack).expect("taken back after its arrival stop");
        assert_eq!(written, format!("{took}; {LIDARR_TOLD}"));
        assert!(matches!(line_of(Some(&written)), Line::Handed(h) if h.lidarr == Lidarr::StoppedTakenBack), "it reads again");
        assert_eq!(super::stop_line(Some(&arrived), Lidarr::KeptForAnother), Some(format!("{took}; {LIDARR_KEPT}")));
        assert_eq!(super::stop_line(Some(LIDARR_AWAY), Lidarr::StopOwed), None, "Lidarr never took it");
        assert_eq!(super::stop_line(None, Lidarr::StopOwed), None);
    }

    #[test]
    fn no_line_and_unknown_words_are_nothing_handed() {
        assert_eq!(line_of(None), Line::Handed(Handed::default()));
        assert_eq!(line_of(Some("")), Line::Handed(Handed::default()));
        assert_eq!(line_of(Some("Something from 0.9")), Line::Unread("Something from 0.9".into()));
    }

    /// Every state written and read again is itself (DW1'): each Lidarr state with Soulseek on and off, with and without its words.
    #[test]
    fn lidarr_took_or_missed_it_as_the_line_reads() {
        let took = ["Lidarr is looking for it; Soulseek searches for it", "Lidarr added it and is looking for it; Lidarr told to stop: it arrived", "Lidarr is looking for it; Soulseek searches for it; Lidarr told to stop"];
        let missed = [
            "Not handed over to Lidarr: Lidarr does not know Quiet Lanes by Rowan Fell; Soulseek searches for it",
            "Not handed over to Lidarr: Lidarr answered 503 Service Unavailable",
            "Not handed over to Lidarr: asking Lidarr: error sending request for url (http://lidarr.test:8686/api/v1/album/lookup); Soulseek searches for it",
            "Not handed over to Lidarr: away, asked again once it answers",
            "Not handed over: Lidarr answered 500 Internal Server Error",
        ];
        let neither = [None, Some("Soulseek searches for it"), Some(COPIED_INTO_OWN), Some(WAITS_FOR_ROOM), Some(NO_FETCHER)];
        for f in took {
            assert!(super::lidarr_took(Some(f)) && !super::lidarr_missed(Some(f)), "took: {f}");
        }
        for f in missed {
            assert!(super::lidarr_missed(Some(f)) && !super::lidarr_took(Some(f)), "missed: {f}");
        }
        for f in neither {
            assert!(!super::lidarr_took(f) && !super::lidarr_missed(f), "neither: {f:?}");
        }
    }

    #[test]
    fn every_state_written_reads_back_as_itself() {
        let took = Some("Lidarr is looking for it");
        let states = [
            (Lidarr::NotYet, None),
            (Lidarr::Took, took),
            (Lidarr::Unknown, Some("Lidarr does not know A by B")),
            (Lidarr::Refused, Some("Lidarr has no root folder")),
            (Lidarr::Away, None),
            (Lidarr::StoppedOnArrival, took),
            (Lidarr::StopOwed, took),
            (Lidarr::StoppedTakenBack, took),
            (Lidarr::KeptForAnother, took),
        ];
        for (lidarr, said) in states {
            for soulseek in [false, true] {
                let h = Handed { lidarr, soulseek, house: House::Nothing, said: said.map(str::to_owned) };
                assert_eq!(line_of(Some(&handover_line(&h))), Line::Handed(h.clone()), "{h:?}");
            }
        }
        for h in [House::AlreadyHad, House::Copied, House::NotCopied("no room left".into())] {
            let h = Handed { house: h, ..Handed::default() };
            assert_eq!(line_of(Some(&handover_line(&h))), Line::Handed(h.clone()), "{h:?}");
        }
    }
}
