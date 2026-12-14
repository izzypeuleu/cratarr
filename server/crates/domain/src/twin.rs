//! Which recording a file is, by what AcoustID says of it (SCENARIOS-SKR SKR1): the one twin rule, for every gate that judges
//! it (Soulseek's check, single-track fetch's gate, Incoming's AcoustID line). Pure: the answers and the requested recording
//! come in as plain data; asking AcoustID is the carrier's.
//!
//! - **The exact recording** at [`SURE`] or more passes at the surest such answer's score (SKR1.2).
//! - **A twin** passes too (MusicBrainz lists one sound twice): a sibling recording at [`SURE`] or more whose title is the
//!   requested one's by the search's title rule ([`titled_as`]) and whose length is within the one length rule
//!   ([`cratarr_assign::fit`]), both lengths known (SKR1.3); or one in the requested record's release group (SKR1.4).
//! - **A requested recording with no fingerprints** can never be named, so a file known as another recording is judged as one
//!   AcoustID knows nothing of (SKR1.5). Whether it has any is the carrier's question ([`Prints`]), asked only when the answer
//!   would otherwise refuse.
//! - **Anything else known as another recording** is refused, naming it (SKR1.6).

use crate::identity::titled_as;
use cratarr_assign::{Fit, fit};

/// The lowest AcoustID score that counts as a recording (the owner's gate, 2026-10-26).
pub const SURE: f32 = 0.9;

/// A recording AcoustID names in one answer, at that answer's score: its MusicBrainz id, title, length and release groups as
/// AcoustID gives them (`meta=recordings releasegroups`). A missing title or length is unknown, never a match.
#[derive(Debug, Clone, PartialEq)]
pub struct Named<'a> {
    pub score: f32,
    pub id: &'a str,
    pub title: Option<&'a str>,
    pub length_ms: Option<i64>,
    pub groups: &'a [String],
}

/// The recording a file is judged against: its id, the list's title and length, and the release groups of the record it is
/// fetched for (empty where the surface knows none: that route then doesn't apply).
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted<'a> {
    pub recording: &'a str,
    pub title: &'a str,
    pub length_ms: Option<i64>,
    pub groups: &'a [String],
}

/// Whether the requested recording has fingerprints at AcoustID (`track/list_by_mbid`): not asked yet, some, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prints {
    Unasked,
    Some,
    None,
}

/// How a twin was told to be one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    TitleAndLength,
    ReleaseGroup,
}

/// The rule's word on a file.
#[derive(Debug, Clone, PartialEq)]
pub enum Judgement {
    /// AcoustID knows nothing of the file: judged by its sound and length (X3).
    Unknown,
    /// The requested recording, at this score.
    Exact(f32),
    /// A twin of it, at this score: which recording, its title where known, and how.
    Twin { score: f32, recording: String, title: Option<String>, by: By },
    /// Known as another recording, but the requested one has no fingerprints: judged as unknown (SKR1.5).
    NoPrints,
    /// Known as another recording, no twin, and the requested one may have fingerprints: ask AcoustID whether it has any, then
    /// judge again with the answer. Only ever given for [`Prints::Unasked`].
    AskPrints,
    /// Refused: the requested recording, but only at this score, below [`SURE`].
    Unsure(f32),
    /// Refused: known as this other recording (its title where known), the requested one having fingerprints.
    Another { recording: String, title: Option<String> },
}

impl Judgement {
    /// The score a passing file passes at (an unknown file at 1.0, as `judged` passes one today); none for a refusal or a
    /// question.
    pub fn passes(&self) -> Option<f32> {
        match self {
            Judgement::Unknown | Judgement::NoPrints => Some(1.0),
            Judgement::Exact(s) | Judgement::Twin { score: s, .. } => Some(*s),
            Judgement::AskPrints | Judgement::Unsure(_) | Judgement::Another { .. } => None,
        }
    }

    /// What the file's judgement says beside its pass, where it is more than "the recording" (SKR1.3, SKR1.5).
    pub fn note(&self) -> Option<String> {
        match self {
            Judgement::Twin { recording, title, by, .. } => Some(format!(
                "AcoustID knows it as {}, a twin of this recording ({})",
                title.as_deref().map_or_else(|| recording.clone(), |t| format!("\"{t}\" ({recording})")),
                match by {
                    By::TitleAndLength => "the same title and length",
                    By::ReleaseGroup => "the same release group",
                }
            )),
            Judgement::NoPrints => Some("AcoustID knows it as another recording, but this recording has no fingerprints there: judged by its sound and length".into()),
            _ => None,
        }
    }

    /// Why a refused file is refused (SKR1.6).
    pub fn refusal(&self) -> Option<String> {
        match self {
            Judgement::Another { recording, title } => Some(match title {
                Some(t) => format!("AcoustID knows this file as another recording: \"{t}\" ({recording})"),
                None => format!("AcoustID knows this file as another recording ({recording})"),
            }),
            Judgement::Unsure(s) => Some(format!("AcoustID is not sure this file is that recording ({s:.2}, under {SURE})")),
            _ => None,
        }
    }
}

/// The twin rule: what `named` (every recording of every answer, each at its answer's score) says of a file judged against
/// `wanted`, given what is known of `wanted`'s fingerprints.
pub fn judge(named: &[Named], wanted: &Wanted, prints: Prints) -> Judgement {
    if named.is_empty() {
        return Judgement::Unknown;
    }
    let sure = || named.iter().filter(|n| n.score >= SURE);
    if let Some(s) = sure().filter(|n| n.id.eq_ignore_ascii_case(wanted.recording)).map(|n| n.score).reduce(f32::max) {
        return Judgement::Exact(s);
    }
    // A twin, the surest first; by its release group before its title and length where both hold.
    let by = |n: &Named| -> Option<By> {
        if !wanted.groups.is_empty() && n.groups.iter().any(|g| wanted.groups.iter().any(|w| w.eq_ignore_ascii_case(g))) {
            return Some(By::ReleaseGroup);
        }
        let titled = n.title.is_some_and(|t| titled_as(t, wanted.title));
        let length = matches!((wanted.length_ms, n.length_ms), (Some(_), Some(_))) && matches!(fit(wanted.length_ms, n.length_ms), Fit::Within(_));
        (titled && length).then_some(By::TitleAndLength)
    };
    if let Some((n, by)) = sure().filter_map(|n| Some((n, by(n)?))).max_by(|a, b| a.0.score.total_cmp(&b.0.score)) {
        return Judgement::Twin { score: n.score, recording: n.id.to_string(), title: n.title.map(str::to_string), by };
    }
    // The requested recording itself, named below SURE: its fingerprints exist, and AcoustID is not sure enough this is it.
    if let Some(s) = named.iter().filter(|n| n.id.eq_ignore_ascii_case(wanted.recording)).map(|n| n.score).reduce(f32::max) {
        return Judgement::Unsure(s);
    }
    match prints {
        Prints::Unasked => Judgement::AskPrints,
        Prints::None => Judgement::NoPrints,
        Prints::Some => {
            let other = named.iter().max_by(|a, b| a.score.total_cmp(&b.score)).expect("not empty");
            Judgement::Another { recording: other.id.to_string(), title: other.title.map(str::to_string) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASKED: &str = "9f1fa801-0000-4000-8000-000000000001";
    const TWIN: &str = "7bc37c0a-0000-4000-8000-000000000002";
    const GROUP: &str = "feabbf5e-0000-4000-8000-000000000003";
    const OTHER_GROUP: &str = "28b52399-0000-4000-8000-000000000004";

    fn wanted<'a>(groups: &'a [String]) -> Wanted<'a> {
        Wanted { recording: ASKED, title: "Daisies", length_ms: Some(214_600), groups }
    }
    fn named<'a>(score: f32, id: &'a str, title: Option<&'a str>, length_ms: Option<i64>, groups: &'a [String]) -> Named<'a> {
        Named { score, id, title, length_ms, groups }
    }

    #[test]
    fn skr1_2_the_exact_recording_passes_at_the_surest_score() {
        let none: Vec<String> = Vec::new();
        let j = judge(&[named(0.93, ASKED, Some("Daisies"), Some(214_000), &none), named(0.97, &ASKED.to_uppercase(), None, None, &none)], &wanted(&none), Prints::Unasked);
        assert_eq!(j, Judgement::Exact(0.97));
        assert_eq!(j.passes(), Some(0.97));
        let unsure = judge(&[named(0.85, ASKED, None, None, &none)], &wanted(&none), Prints::Unasked);
        assert_eq!(unsure, Judgement::Unsure(0.85), "below SURE: not the recording, and no question asked (it has fingerprints)");
        assert_eq!(unsure.passes(), None);
        assert!(unsure.refusal().is_some_and(|r| r.contains("not sure")));
    }

    #[test]
    fn a_file_acoustid_knows_nothing_of_is_unknown() {
        let none: Vec<String> = Vec::new();
        assert_eq!(judge(&[], &wanted(&none), Prints::Unasked), Judgement::Unknown);
        assert_eq!(Judgement::Unknown.passes(), Some(1.0));
    }

    #[test]
    fn skr1_3_a_twin_by_title_and_length_passes_and_says_so() {
        let none: Vec<String> = Vec::new();
        // AcoustID gives whole seconds: 215 s against the list's 214.6 s.
        let j = judge(&[named(0.95, TWIN, Some("daisies"), Some(215_000), &none)], &wanted(&none), Prints::Unasked);
        assert_eq!(j, Judgement::Twin { score: 0.95, recording: TWIN.into(), title: Some("daisies".into()), by: By::TitleAndLength });
        assert_eq!(j.passes(), Some(0.95));
        assert!(j.note().is_some_and(|n| n.contains(TWIN) && n.contains("twin")), "{:?}", j.note());
        // Punctuation and spacing aside, as the search compares words.
        assert!(judge(&[named(0.95, TWIN, Some("Daisies!"), Some(214_000), &none)], &wanted(&none), Prints::Unasked).passes().is_some());
    }

    #[test]
    fn skr1_3_never_a_twin_by_title_alone() {
        let none: Vec<String> = Vec::new();
        let past = judge(&[named(0.95, TWIN, Some("Daisies"), Some(220_000), &none)], &wanted(&none), Prints::Some);
        assert!(matches!(past, Judgement::Another { .. }), "a length past the rule: {past:?}");
        let unknown = judge(&[named(0.95, TWIN, Some("Daisies"), None, &none)], &wanted(&none), Prints::Some);
        assert!(matches!(unknown, Judgement::Another { .. }), "its length unknown: {unknown:?}");
        let ours_unknown = judge(&[named(0.95, TWIN, Some("Daisies"), Some(214_000), &none)], &Wanted { length_ms: None, ..wanted(&none) }, Prints::Some);
        assert!(matches!(ours_unknown, Judgement::Another { .. }), "the list's length unknown: {ours_unknown:?}");
        let untitled = judge(&[named(0.95, TWIN, None, Some(214_000), &none)], &wanted(&none), Prints::Some);
        assert!(matches!(untitled, Judgement::Another { .. }), "a missing title is no match: {untitled:?}");
        let weak = judge(&[named(0.8, TWIN, Some("Daisies"), Some(214_000), &none)], &wanted(&none), Prints::Some);
        assert!(matches!(weak, Judgement::Another { .. }), "below SURE: {weak:?}");
    }

    #[test]
    fn skr1_4_a_twin_by_release_group_passes() {
        let ours = vec![GROUP.to_string()];
        let theirs = vec![OTHER_GROUP.to_string(), GROUP.to_uppercase()];
        let j = judge(&[named(0.92, TWIN, Some("Daisies (single version)"), Some(190_000), &theirs)], &wanted(&ours), Prints::Unasked);
        assert_eq!(j, Judgement::Twin { score: 0.92, recording: TWIN.into(), title: Some("Daisies (single version)".into()), by: By::ReleaseGroup });
        // No release group known on this surface: that route doesn't apply, and never a guess.
        let none: Vec<String> = Vec::new();
        assert!(matches!(judge(&[named(0.92, TWIN, Some("Other"), Some(190_000), &theirs)], &wanted(&none), Prints::Some), Judgement::Another { .. }));
        // Another release group: no twin by it.
        let elsewhere = vec![OTHER_GROUP.to_string()];
        assert!(matches!(judge(&[named(0.92, TWIN, Some("Other"), Some(190_000), &elsewhere)], &wanted(&ours), Prints::Some), Judgement::Another { .. }));
    }

    #[test]
    fn skr1_5_a_requested_recording_with_no_fingerprints_is_judged_as_unknown() {
        let none: Vec<String> = Vec::new();
        let answer = [named(0.97, TWIN, Some("Something Else"), Some(100_000), &none)];
        // Not asked yet: the rule asks for it rather than refuse.
        assert_eq!(judge(&answer, &wanted(&none), Prints::Unasked), Judgement::AskPrints);
        assert_eq!(Judgement::AskPrints.passes(), None);
        let j = judge(&answer, &wanted(&none), Prints::None);
        assert_eq!(j, Judgement::NoPrints);
        assert_eq!(j.passes(), Some(1.0));
        assert!(j.note().is_some_and(|n| n.contains("no fingerprints")), "its judgement says why");
    }

    #[test]
    fn skr1_6_another_recording_that_is_no_twin_is_refused_naming_it() {
        let none: Vec<String> = Vec::new();
        // An instrumental merged with its vocal version: another title by the search's rule.
        let w = Wanted { recording: ASKED, title: "One Beer (Instrumental)", length_ms: Some(240_000), groups: &none };
        let vocal = [named(1.0, TWIN, Some("One Beer"), Some(250_000), &none)];
        let j = judge(&vocal, &w, Prints::Some);
        assert_eq!(j, Judgement::Another { recording: TWIN.into(), title: Some("One Beer".into()) });
        assert_eq!(j.passes(), None);
        assert_eq!(j.refusal().as_deref(), Some("AcoustID knows this file as another recording: \"One Beer\" (7bc37c0a-0000-4000-8000-000000000002)"));
        // The vocal's title on an instrumental's length: the version word on the file's side keeps it another recording.
        let w2 = Wanted { recording: ASKED, title: "One Beer", length_ms: Some(250_000), groups: &none };
        let instrumental = [named(1.0, TWIN, Some("One Beer (Instrumental)"), Some(250_000), &none)];
        assert!(matches!(judge(&instrumental, &w2, Prints::Some), Judgement::Another { .. }));
    }
}
