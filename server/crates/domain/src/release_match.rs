//! An album matched with a MusicBrainz release, decided (SCENARIOS-S3 SE4; 0.9.7, the owner: as Picard does). Each of the album's
//! files meets the release's track of the same title with the closest length, each track once; certain where every track is within
//! [`CERTAIN_SECS`] and every title its own, likely where every track is found and most lengths are within [`LIKELY_SECS`]. The
//! match's words say what was compared, and the fix a match gives a Health finding is decided here too. `requests::matching` asks
//! MusicBrainz and reads the files, and hands the answers in: nothing here asks or reads (`tests/vectors/release_match.json`).

use serde::{Deserialize, Serialize};

use crate::identity::same_title;

/// Every track this close to its release's length makes a certain match (s); this close, a likely one.
pub const CERTAIN_SECS: i64 = 2;
pub const LIKELY_SECS: i64 = 5;
/// A search's score below this is no candidate (MusicBrainz's 0 to 100).
pub const LEAST_SCORE: i64 = 80;

/// An album's match, as kept (`UserData::album_match`, and the records' references keep it).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Match {
    pub release: String,
    pub release_group: Option<String>,
    pub title: String,
    /// Its artist credit as MusicBrainz writes it, and its first artist's id.
    pub artist: String,
    pub artist_id: Option<String>,
    pub year: Option<u32>,
    pub certain: bool,
    pub why: String,
    /// Each of the album's files (by name) with its recording and its first artist's id.
    pub tracks: Vec<(String, String, Option<String>)>,
    /// Each one's length on the release (s), as `tracks` (the intake card's reference lengths, 0.14).
    #[serde(default)]
    pub lengths: Vec<Option<i64>>,
    /// The release's format ("CD", "Digital Media"), as its words name it; none in a match kept before.
    #[serde(default)]
    pub format: String,
    /// How many of MusicBrainz's editions compared fit with every track within `LIKELY_SECS` (its words: "several fit").
    #[serde(default)]
    pub fits: usize,
}

/// One of the album's files as matching reads it: its name, its title, its length (s).
pub type File = (String, String, i64);

/// A release as matching scores it: what MusicBrainz says of it, and each track's title, length (s), recording id and first
/// artist's id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub id: String,
    pub group: Option<String>,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub year: Option<u32>,
    pub format: String,
    pub tracks: Vec<(String, Option<i64>, String, Option<String>)>,
}

/// How the album's files meet a release's tracks: each file at the release's track of the same title, the closest length first,
/// each track once. None where a file finds none, the counts differ, or more than a fifth of the lengths are far.
pub fn score(files: &[File], r: &Release) -> Option<Match> {
    if files.is_empty() || files.len() != r.tracks.len() {
        return None;
    }
    let mut used = vec![false; r.tracks.len()];
    let mut tracks = Vec::with_capacity(files.len());
    let mut lengths = Vec::with_capacity(files.len());
    let mut differ = Vec::new();
    let (mut close, mut near) = (0, 0);
    for (n, (file, title, secs)) in files.iter().enumerate() {
        let (at, best) = r
            .tracks
            .iter()
            .enumerate()
            .filter(|(i, t)| !used[*i] && same_title(title, &t.0))
            .min_by_key(|(_, t)| t.1.map_or(i64::MAX, |l| (l - secs).abs()))?;
        used[at] = true;
        let off = best.1.map_or(i64::MAX, |l| (l - secs).abs());
        close += usize::from(off <= CERTAIN_SECS);
        near += usize::from(off <= LIKELY_SECS);
        if off > CERTAIN_SECS {
            differ.push((n + 1, *secs, best.1));
        }
        tracks.push((file.clone(), best.2.clone(), best.3.clone()));
        lengths.push(best.1);
    }
    let n = files.len();
    // Every track found by its title: certain with every length close, likely with most near.
    let certain = close == n;
    if !certain && near * 5 < n * 4 {
        return None;
    }
    let fits = usize::from(near == n);
    let why = if certain { agrees_words(&r.title, n) } else { likely_words(&r.title, r.year, &r.format, &differ, false) };
    Some(Match {
        release: r.id.clone(),
        release_group: r.group.clone(),
        title: r.title.clone(),
        artist: r.artist.clone(),
        artist_id: r.artist_id.clone(),
        year: r.year,
        certain,
        why,
        tracks,
        lengths,
        format: r.format.clone(),
        fits,
    })
}

/// Whether a search's answer is a candidate worth reading: a score of [`LEAST_SCORE`], and the files' count of tracks where it
/// says its own.
pub fn candidate(score: i64, tracks: Option<usize>, files: usize) -> bool {
    score >= LEAST_SCORE && tracks.is_none_or(|n| n == files)
}

/// Whether a match scored now takes the place of the best so far: the first found, or certain where the best is not (certain
/// before likely, the first among equals).
pub fn better(scored: &Match, best: Option<&Match>) -> bool {
    best.is_none_or(|b| scored.certain && !b.certain)
}

/// The best match once every candidate is scored: how many editions fit (`fits`, the words' "several fit"), and a likely one's
/// words saying so where several did.
pub fn settled(mut m: Match, fits: usize, files: &[File]) -> Match {
    m.fits = fits;
    if !m.certain && fits > 1 {
        let differ = differing(m.tracks.iter().zip(&m.lengths).zip(files).enumerate().map(|(i, ((_, theirs), (_, _, secs)))| (i + 1, *secs, *theirs)));
        m.why = likely_words(&m.title, m.year, &m.format, &differ, true);
    }
    m
}

/// An edition as a match's words name it (the owner, 2026-11-19): its title, with its year and format where known,
/// "Down the Stairs (2002 CD)".
fn described(title: &str, year: Option<u32>, format: &str) -> String {
    let more: Vec<String> = [year.map(|y| y.to_string()), Some(format.trim().to_string()).filter(|f| !f.is_empty())].into_iter().flatten().collect();
    if more.is_empty() { title.to_string() } else { format!("{title} ({})", more.join(" ")) }
}

/// A length as the card shows it: "2:00", "10:38".
fn clock(secs: i64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// The tracks whose lengths keep a match from exact ([`CERTAIN_SECS`]): each `(number, the file's s, the edition's s)` of `tracks`
/// whose lengths differ by more, or that the edition gives no length.
pub fn differing(tracks: impl IntoIterator<Item = (usize, i64, Option<i64>)>) -> Vec<(usize, i64, Option<i64>)> {
    tracks.into_iter().filter(|(_, secs, theirs)| theirs.is_none_or(|t| (t - secs).abs() > CERTAIN_SECS)).collect()
}

/// A certain match in words (the intake card's Reference line, the fix sheet; the owner, 2026-11-19: what was compared, never
/// MusicBrainz as the authority): "Matches a MusicBrainz edition: <title>, all N tracks".
pub fn agrees_words(title: &str, n: usize) -> String {
    format!("Matches a MusicBrainz edition: {title}, all {n} tracks")
}

/// A likely match in words (the owner, 2026-11-19: "unreadable"; what was compared, which edition, which tracks differ, the file's
/// length against the edition's, up to three, then how many more): "Compared with MusicBrainz's editions: probably Down the Stairs
/// (2002 CD); track 18's length differs (2:00 against 10:38)". Where several editions fit with every track within a few seconds
/// (`several`), "Compared with MusicBrainz's editions: several fit within a few seconds; none exactly". No "likely", no tolerance in
/// seconds.
pub fn likely_words(title: &str, year: Option<u32>, format: &str, differ: &[(usize, i64, Option<i64>)], several: bool) -> String {
    const COMPARED: &str = "Compared with MusicBrainz's editions";
    let near = differ.iter().all(|(_, secs, theirs)| theirs.is_some_and(|t| (t - secs).abs() <= LIKELY_SECS));
    if several && near {
        return format!("{COMPARED}: several fit within a few seconds; none exactly");
    }
    let probably = format!("{COMPARED}: probably {}", described(title, year, format));
    let one = |(n, secs, theirs): &(usize, i64, Option<i64>)| match theirs {
        Some(t) => format!("track {n} ({} against {})", clock(*secs), clock(*t)),
        None => format!("track {n} ({}, none at MusicBrainz)", clock(*secs)),
    };
    match differ {
        [] => probably,
        [(n, secs, Some(t))] => format!("{probably}; track {n}'s length differs ({} against {})", clock(*secs), clock(*t)),
        [(n, secs, None)] => format!("{probably}; track {n} has no length at MusicBrainz ({})", clock(*secs)),
        _ => {
            let shown: Vec<String> = differ.iter().take(3).map(one).collect();
            let more = differ.len().saturating_sub(3);
            let listed = if more > 0 { format!("{} and {more} more", shown.join(", ")) } else { format!("{} and {}", shown[..shown.len() - 1].join(", "), shown[shown.len() - 1]) };
            format!("{probably}; lengths differ: {listed}")
        }
    }
}

/// The tags a fix writes: the same to every file of the album, or each matched file's own (by the file's name in the match).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Tags {
    EveryFile(Vec<(&'static str, Option<String>)>),
    ByFile(Vec<(String, Vec<(&'static str, Option<String>)>)>),
}

/// How sure a fix is: certain ones come ticked, likely ones not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Certainty {
    Certain,
    Likely,
}

impl Certainty {
    /// Every certainty, the surer first.
    pub const ALL: &[Self] = &[Certainty::Certain, Certainty::Likely];
}

/// The fix a match gives a Health finding: the field it sets, to what, how sure, why, and the tags it writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MatchFix {
    pub field: &'static str,
    pub to: String,
    pub certainty: Certainty,
    pub why: String,
    pub tags: Tags,
}

/// The fix a match gives `finding`, where it has one: `library:album-artist`, the album artist (none where the match names none);
/// `library:musicbrainz`, the release's, the release group's, the album artist's, and each track's recording and artist ids.
pub fn fix_of(finding: &str, m: &Match) -> Option<MatchFix> {
    let certainty = if m.certain { Certainty::Certain } else { Certainty::Likely };
    let tag = |name: &'static str, value: Option<String>| (name, value);
    match finding {
        "library:album-artist" if !m.artist.is_empty() => Some(MatchFix {
            field: "albumartist",
            to: m.artist.clone(),
            certainty,
            why: m.why.clone(),
            tags: Tags::EveryFile(vec![tag("albumartist", Some(m.artist.clone()))]),
        }),
        "library:musicbrainz" => Some(MatchFix {
            field: "musicbrainz",
            to: m.release.clone(),
            certainty,
            why: m.why.clone(),
            tags: Tags::ByFile(
                m.tracks
                    .iter()
                    .map(|(file, recording, artist)| {
                        let tags = vec![
                            tag("musicbrainz_albumid", Some(m.release.clone())),
                            tag("musicbrainz_releasegroupid", m.release_group.clone()),
                            tag("musicbrainz_albumartistid", m.artist_id.clone()),
                            tag("musicbrainz_trackid", Some(recording.clone()).filter(|r| !r.is_empty())),
                            tag("musicbrainz_artistid", artist.clone()),
                        ];
                        (file.clone(), tags)
                    })
                    .collect(),
            ),
        }),
        _ => None,
    }
}

/// Which of the files written to a matched file's tags go to (`written`, each `(track id, file name)`): a match names the files of
/// the copy it was made on (`record`, the same), and copies name their files as they like, so what links them is the track: every
/// file of it among `written`. A file on a track of its own there goes by its name, as nothing else says what it is. Their places
/// in `written`.
pub fn files_of_match(record: &[(String, String)], written: &[(String, String)], file: &str) -> Vec<usize> {
    let track = record.iter().find(|(_, f)| f == file).map(|(id, _)| id.as_str());
    let same: Vec<usize> = written.iter().enumerate().filter(|(_, (id, _))| Some(id.as_str()) == track).map(|(i, _)| i).collect();
    if same.is_empty() { written.iter().position(|(_, f)| f == file).into_iter().collect() } else { same }
}

#[cfg(test)]
mod certainty_tests {
    use super::Certainty;

    /// How sure a fix is, one set, named as the page names it.
    #[test]
    fn a_fixs_certainty_is_one_set_named_as_the_page_names_it() {
        assert_eq!(serde_json::to_value(Certainty::ALL).unwrap(), serde_json::json!(["certain", "likely"]));
    }
}
