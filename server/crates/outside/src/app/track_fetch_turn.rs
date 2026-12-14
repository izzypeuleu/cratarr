//! What the turn reads of track_fetch.rs, moved down from the app (its failure class).

/// The gate stopped short of a verdict: AcoustID could not be asked (away, over its limit, its key gone or never set).
/// That says nothing of the file, so it is no refusal: what fetched the file on its own must not treat it as one
/// (`soulseek::check`, `track_intake::fetch`). Reads as the failure it carries; where AcoustID asked to be left alone, until when
/// (epoch s), so its class is that pause (TN.1). It reads as AcoustID and its trouble (2026-12-06), the error it met beneath it,
/// for the warn line alone.
#[derive(Debug)]
pub struct NotAsked(pub String, pub Option<i64>, Option<anyhow::Error>);

impl NotAsked {
    /// AcoustID not answering `e`: AcoustID and its trouble, its pause's deadline kept where it was one, `e` beneath.
    pub fn of(e: anyhow::Error) -> Self {
        let until = match super::turn::class(&e) {
            cratarr_domain::failures::Failure::Paused { until } => Some(until),
            _ => None,
        };
        let words = match e.chain().find_map(|c| c.downcast_ref::<reqwest::Error>()) {
            Some(r) => cratarr_store::app::reach::trouble_words("AcoustID", r),
            None => super::turn::said(&e),
        };
        // Beneath it only where it says more than these words (an address, the system's error), so `{:#}` never says it twice.
        let beneath = (format!("{e:#}") != words).then_some(e);
        NotAsked(words, until, beneath)
    }

    /// AcoustID not asked, in these words alone.
    pub fn said(words: impl Into<String>, until: Option<i64>) -> Self {
        NotAsked(words.into(), until, None)
    }
}

impl std::fmt::Display for NotAsked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotAsked {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.2.as_ref().map(|e| e.as_ref() as &(dyn std::error::Error + 'static))
    }
}

/// What the gate found wrong with a file itself (TN.1): frames that would not decode, a length not the recording's, a flaw heard, or
/// AcoustID knowing it as another recording. Reads as why.
#[derive(Debug)]
pub struct Unfit(pub String);

impl std::fmt::Display for Unfit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unfit {}
