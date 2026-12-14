//! What a failure of an outside service or fetcher comes to for whoever asked (TN.1, O2): one rule ([`class`]) over the kinds
//! of trouble ([`Trouble`]) the services and the fetchers name. Each side maps its own errors to a [`Trouble`] (`outside`'s
//! `turn::class`, a fetcher's own reading of its errors); the decision is this one. Pure.
//!
//! The trouble a fetcher raises lives here too (slskd's today: [`Declined`], [`Busy`], [`Lost`], [`NotKnown`], [`Away`]), so a
//! fetcher needs no `outside` to say it, and the turn reads it where it classes a failure.

/// What a failure comes to (TN.1): what the asker does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The one asked (a user of Soulseek) refused it or failed: another may not. The turn tries another.
    User,
    /// The file itself: frames that would not decode, a length not the recording's, a flaw, another recording. Given up.
    File,
    /// The source has no such thing. Given up.
    NotFound,
    /// The source cannot be asked now, with no deadline: down, not answering, its key refused, switched off, background reading
    /// paused. In its own words. Tried again later.
    Away(String),
    /// The source asked to be left alone until then (epoch s). Paused until then.
    Paused { until: i64 },
    /// Nothing goes on until someone acts.
    Stuck,
    /// None of these (an answer not understood): each reader keeps what it did with such an error.
    Other,
}

/// A kind of trouble an error names, as its side reads it: what [`class`] decides on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// A source paused until then (a turn's hold).
    Paused { until: i64 },
    /// A source asking to be left alone for this long from now (Bandcamp's bot check, AcoustID's limit).
    HeldFor { secs: i64 },
    /// The one asked refused or failed ([`Declined`]).
    Declined,
    /// The source can't be asked now, in its own words ([`Away`], [`Busy`], [`Lost`], switched off, background paused).
    Unreachable { said: String },
    /// The source doesn't know what was asked ([`NotKnown`]).
    NotKnown,
    /// A fetcher's own question not asked: paused until then where its service asked to be left alone, else away in its words.
    NotAsked { until: Option<i64>, said: String },
    /// The file itself.
    File,
    /// Nothing goes on until someone acts.
    Stuck,
    /// An answer of this status: `shown` as the status prints, `who` the service as named, `limit_secs` its hold for a limit
    /// answer, `busy_is_limit` where a 503 is its limit answer (MusicBrainz's).
    Status { code: u16, shown: String, who: String, limit_secs: i64, busy_is_limit: bool },
    /// No answer in time from `who`.
    Timeout { who: String },
    /// `who` could not be reached.
    Connect { who: String },
}

/// What a kind of trouble comes to at `now` (epoch s): the one rule (TN.1).
pub fn class(trouble: Trouble, now: i64) -> Failure {
    match trouble {
        Trouble::Paused { until } => Failure::Paused { until },
        Trouble::HeldFor { secs } => Failure::Paused { until: now + secs },
        Trouble::Declined => Failure::User,
        Trouble::Unreachable { said } => Failure::Away(said),
        Trouble::NotKnown => Failure::NotFound,
        Trouble::NotAsked { until: Some(until), .. } => Failure::Paused { until },
        Trouble::NotAsked { until: None, said } => Failure::Away(said),
        Trouble::File => Failure::File,
        Trouble::Stuck => Failure::Stuck,
        Trouble::Timeout { .. } | Trouble::Connect { .. } => Failure::Away(said(&trouble).unwrap_or_default()),
        // 404 and 400 nothing there; every 429, and a 503 that is the service's limit answer, a pause for its hold; any other
        // refusal or server error away.
        Trouble::Status { code, limit_secs, busy_is_limit, .. } => match code {
            400 | 404 | 410 => Failure::NotFound,
            429 => Failure::Paused { until: now + limit_secs },
            503 if busy_is_limit => Failure::Paused { until: now + limit_secs },
            400..=599 => Failure::Away(said(&trouble).unwrap_or_default()),
            _ => Failure::Other,
        },
    }
}

/// A source's trouble in words (the owner, 2026-12-06: one rule for every source's hold): its name and the kind of trouble, never
/// an address nor the system's own error, which stay beneath it for the warn line. A limit answer says the source asked Cratarr to
/// wait; a pause or a hold for a time names no source, so has none here (its cause says it). Pure.
pub fn said(trouble: &Trouble) -> Option<String> {
    match trouble {
        Trouble::Timeout { who } => Some(format!("{who} did not answer in time")),
        Trouble::Connect { who } => Some(format!("{who} could not be reached")),
        Trouble::Status { code: 429, who, .. } => Some(format!("{who} asked Cratarr to wait")),
        Trouble::Status { code: 503, who, busy_is_limit: true, .. } => Some(format!("{who} asked Cratarr to wait")),
        Trouble::Status { who, shown, .. } => Some(format!("{who} answered {shown}")),
        Trouble::Unreachable { said } | Trouble::NotAsked { said, .. } => Some(said.clone()),
        Trouble::Paused { .. } | Trouble::HeldFor { .. } | Trouble::Declined | Trouble::NotKnown | Trouble::File | Trouble::Stuck => None,
    }
}

/// What a fetcher's trouble met beneath it (a connection refused, an answer cut): its `source`, so the warn line's `{:#}` says the
/// whole chain while the trouble's own words say only its source and its kind (2026-12-06).
pub type Beneath = Box<dyn std::error::Error + Send + Sync + 'static>;

macro_rules! trouble {
    ($(#[$doc:meta])* $name:ident, beneath) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $name(pub String, pub Option<Beneath>);

        impl $name {
            /// In these words alone, nothing beneath.
            pub fn said(words: impl Into<String>) -> Self {
                $name(words.into(), None)
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl std::error::Error for $name {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                self.1.as_deref().map(|e| e as &(dyn std::error::Error + 'static))
            }
        }
    };
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $name(pub String);

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl std::error::Error for $name {}
    };
}

trouble!(
    /// The fetcher itself could not be asked: it did not answer, would not take Cratarr's key, or says it is not up. Nothing a
    /// user did, so nothing to hold against one (`soulseek::fetch_from`, `track_intake::fetch`). Reads as its source and its
    /// trouble ("Soulseek could not be reached", 2026-12-06), what it met beneath it for the warn line alone. To the turn: away,
    /// tried again later.
    Away, beneath
);

trouble!(
    /// The fetcher busy (SK2): a 429, "Only one concurrent operation is permitted". An operation meeting it is tried again in its
    /// lane; a read meeting it (a proxy in front of slskd) is read again at its next look, and is no failed read. Never an item's
    /// state, never a user's failure. To the turn: away, tried again later.
    Busy
);

trouble!(
    /// An operation's answer lost (SK2.3): it was sent, and the fetcher's answer never came whole (a timeout, the connection cut,
    /// an answer that could not be read). Whether it was taken is read back by its id; never a user's failure. Reads as its source
    /// and its trouble, what it met beneath it (`Away`). To the turn: away.
    Lost, beneath
);

trouble!(
    /// The fetcher does not know what was read (a 404): a batch it forgot, at a restart (SK1.7), or one it never took (SK2.3). To
    /// the turn: nothing there, given up.
    NotKnown
);

trouble!(
    /// What a user of Soulseek did, as the fetcher tells it (TN.1): offline, would not send, or failed while the fetcher itself
    /// was well. Held against that user. Reads as what it said. To the turn: another user is tried.
    Declined
);

/// The trouble one of the fetchers' kinds names, where `cause` is one: [`Declined`], [`Busy`] and [`Lost`], [`NotKnown`],
/// [`Away`]. Each side reads them the same, through this.
pub fn fetchers_trouble(cause: &(dyn std::error::Error + 'static)) -> Option<Trouble> {
    if cause.is::<Declined>() {
        return Some(Trouble::Declined);
    }
    if cause.is::<Busy>() || cause.is::<Lost>() || cause.is::<Away>() {
        return Some(Trouble::Unreachable { said: cause.to_string() });
    }
    if cause.is::<NotKnown>() {
        return Some(Trouble::NotKnown);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn status(code: u16, shown: &str, busy_is_limit: bool) -> Trouble {
        Trouble::Status { code, shown: shown.into(), who: "MusicBrainz".into(), limit_secs: 5, busy_is_limit }
    }

    /// TN.1's vectors, arm by arm as `turn::class_of` and `of_status` answered before O2.
    #[test]
    fn each_trouble_comes_to_what_it_did() {
        let away = |s: &str| Failure::Away(s.into());
        let cases = [
            (Trouble::Paused { until: NOW + 9 }, Failure::Paused { until: NOW + 9 }),
            (Trouble::HeldFor { secs: 86_400 }, Failure::Paused { until: NOW + 86_400 }),
            (Trouble::Declined, Failure::User),
            (Trouble::Unreachable { said: "slskd is not up".into() }, away("slskd is not up")),
            (Trouble::NotKnown, Failure::NotFound),
            (Trouble::NotAsked { until: Some(NOW + 30), said: "x".into() }, Failure::Paused { until: NOW + 30 }),
            (Trouble::NotAsked { until: None, said: "AcoustID is away".into() }, away("AcoustID is away")),
            (Trouble::File, Failure::File),
            (Trouble::Stuck, Failure::Stuck),
            (Trouble::Timeout { who: "Discogs".into() }, away("Discogs did not answer in time")),
            (Trouble::Connect { who: "Discogs".into() }, away("Discogs could not be reached")),
            (status(400, "400 Bad Request", false), Failure::NotFound),
            (status(404, "404 Not Found", false), Failure::NotFound),
            (status(410, "410 Gone", false), Failure::NotFound),
            (status(429, "429 Too Many Requests", false), Failure::Paused { until: NOW + 5 }),
            (status(503, "503 Service Unavailable", true), Failure::Paused { until: NOW + 5 }),
            (status(503, "503 Service Unavailable", false), away("MusicBrainz answered 503 Service Unavailable")),
            (status(401, "401 Unauthorized", false), away("MusicBrainz answered 401 Unauthorized")),
            (status(500, "500 Internal Server Error", false), away("MusicBrainz answered 500 Internal Server Error")),
            (status(302, "302 Found", false), Failure::Other),
        ];
        for (trouble, failure) in cases {
            assert_eq!(class(trouble.clone(), NOW), failure, "{trouble:?}");
        }
    }

    /// The fetchers' kinds read as before: declined a user's, busy, lost and away the fetcher's, not known nothing there.
    #[test]
    fn the_fetchers_kinds_read_as_their_trouble() {
        let said = |e: &(dyn std::error::Error + 'static)| fetchers_trouble(e).map(|t| class(t, NOW));
        assert_eq!(said(&Declined("offline".into())), Some(Failure::User));
        assert_eq!(said(&Busy("one at a time".into())), Some(Failure::Away("one at a time".into())));
        assert_eq!(said(&Lost("cut".into(), None)), Some(Failure::Away("cut".into())));
        assert_eq!(said(&Away("not up".into(), None)), Some(Failure::Away("not up".into())));
        assert_eq!(said(&NotKnown("no batch".into())), Some(Failure::NotFound));
        assert_eq!(said(&std::fmt::Error), None);
    }
}
