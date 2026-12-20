//! Whether two names are one (DOMAIN-CORE §12, the one identity matcher's first part): the one title rule, X3's, for a file
//! against a list's track. Soulseek's folders and the holding's copies pair by it (PAIR01, OQ-PAIR01-1 (a), the owner
//! 2026-11-20); `assign` owns the lengths, the tiers and the ties, and is handed this rule's verdict.

use cratarr_rules::names::loose;

/// Navidrome's `str.Clear` (translated from Navidrome's `utils/str/str.go`, Copyright the Navidrome authors, GPL-3.0-or-later,
/// https://github.com/navidrome/navidrome; Rust; moved here from the store's served ids): typographic quotes and dashes as their
/// plain ASCII ones.
pub fn clear(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '‘' | '’' | '‛' | '′' => '\'',
            '＂' | '〃' | 'ˮ' | 'ײ' | '᳓' | '″' | '‶' | '˶' | 'ʺ' | '“' | '”' | '˝' | '‟' => '"',
            '‐' | '–' | '—' | '−' | '―' => '-',
            c => c,
        })
        .collect()
}

/// An artist's key, the catalogue's one fold of an artist's name (DOMAIN-CORE §12): the same name, ignoring case and typographic
/// quotes. Accents, "The", "&" and "feat." are kept: "Björk" and "Bjork", "The Orb" and "Orb" are other names.
pub fn artist_key(name: &str) -> String {
    clear(&name.to_lowercase())
}

/// The words a label's name carries or leaves off as a company, which say nothing of which label it is (A2.4).
pub const COMPANY: [&str; 5] = ["records", "recordings", "ltd", "limited", "inc"];

/// A label's key, labels' one key (A2.4; MATCH.10): its name folded as an artist's is, without the company words Discogs and the
/// files add or leave off ("Records", "Recordings", "Ltd", "Limited", "Inc", with or without a dot or a comma) while one is last,
/// keeping at least one word: "Warp Records" is "warp", "Freestyle Records Ltd." is "freestyle", "Records" stays "records".
pub fn bare_key(name: &str) -> String {
    let folded = artist_key(name.trim());
    let mut words: Vec<&str> = folded.split_whitespace().collect();
    while words.len() > 1 && words.last().is_some_and(|w| COMPANY.contains(&w.trim_end_matches(['.', ',']))) {
        words.pop();
    }
    let mut out = words.join(" ");
    while out.ends_with(',') {
        out.pop();
    }
    out
}

/// Two spellings of one artist's name, as one credit's names and Health's "maybe one artist" compare them (`names::alike_key`).
pub fn alike_key(name: &str) -> String {
    cratarr_rules::names::alike_key(name)
}

/// A text folded to compare: lower case, letters and digits only (decision 0011 §4's moves, the record matcher's facts).
pub fn fold(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The type an album's name gives: its last word "EP" an EP, "LP" an album (any case). The words an artist's own lists leave out of
/// a title (`title_key`, F2).
pub fn type_named(name: &str) -> Option<&'static str> {
    name.split(|c: char| !c.is_alphanumeric()).rev().find_map(|w| match w.to_ascii_lowercase().as_str() {
        "ep" => Some("ep"),
        "lp" => Some("album"),
        _ => None,
    })
}

/// An album's title as an artist's own lists compare it (F2): its words as the release type rule splits a name (`type_named`),
/// each word that rule reads as a type ("EP", "LP", any case) left out, the rest folded as `fold` folds them. "Answered EP" and
/// "Answered" are one; "Epoch" keeps its letters, and "Tide Tables (Remixes)" its brackets' words. Nothing left ("EP" alone):
/// empty, which matches nothing.
pub fn title_key(title: &str) -> String {
    title.split(|c: char| !c.is_alphanumeric()).filter(|w| type_named(w).is_none()).map(fold).collect()
}

/// Whether two names are one artist's name (`artist_key`'s fold): what an artist's name rule compares by (NAMES.1).
pub fn one_name(a: &str, b: &str) -> bool {
    artist_key(a.trim()) == artist_key(b.trim())
}

/// An alias's reference as its relation keeps it (REL.7: `name:<key>`, identity's key of the name), so one name is one alias however
/// its sources spell it.
pub fn alias_ref(name: &str) -> String {
    format!("name:{}", artist_key(name.trim()))
}

/// The keys of the artists here a Listed artist of each name may be by its name (`judge_artist`'s candidates: REL.3's members), so a
/// store reads only those.
pub fn keys_of<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut keys: Vec<String> = names.into_iter().map(|n| artist_key(n.trim())).collect();
    keys.sort();
    keys.dedup();
    keys
}

/// For each artist of `held` (an artist and a name it holds by its own id: its files' beside it, a service's for it), the names
/// another artist holds that are one of its own (`one_name`): what its name rule asks of a real clash (NAMES.1, OQ-NAMES-1 (a)).
pub fn held_by_others(held: &[(i64, &str)]) -> std::collections::HashMap<i64, Vec<String>> {
    let mut by_key: std::collections::HashMap<String, Vec<(i64, &str)>> = std::collections::HashMap::new();
    for &(artist, name) in held {
        by_key.entry(artist_key(name.trim())).or_default().push((artist, name));
    }
    let mut out: std::collections::HashMap<i64, Vec<String>> = std::collections::HashMap::new();
    for holders in by_key.values() {
        for &(artist, _) in holders {
            let others: Vec<String> = holders.iter().filter(|(a, _)| *a != artist).map(|(_, n)| n.to_string()).collect();
            if !others.is_empty() {
                out.entry(artist).or_default().extend(others);
            }
        }
    }
    out
}

/// Whether a name carries Discogs' "(n)" mark ("Coma (2)"): another artist or label of the name at Discogs, never matched by its
/// name (A1.8, strict).
pub fn discogs_marked(name: &str) -> bool {
    let name = name.trim_end();
    name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).is_some_and(|(before, n)| !before.trim().is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A reference an artist holds, or a Listed artist carries: its source and its value (an artist's, at that source).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Held {
    pub source: String,
    pub value: String,
}

impl Held {
    pub fn new(source: &str, value: &str) -> Self {
        Self { source: source.to_string(), value: value.to_string() }
    }

    fn is(&self, other: &Held) -> bool {
        self.source == other.source && self.value.eq_ignore_ascii_case(&other.value)
    }
}

/// An artist here as identity judges it: its id, its shown name and the references it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Here {
    pub id: i64,
    pub name: String,
    pub refs: Vec<Held>,
}

/// A Listed artist (DOMAIN-CORE §3.1): a related artist, a Beyond row, a Discover card, a relation's member: its name and the
/// references its source gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub refs: Vec<Held>,
}

/// Identity's verdict on a Listed artist against the artists here (MATCH.5): the one it is, by a reference they share or by one
/// sure name (the reference it carries kept on it as `search` where it held none of that source's: A1.8's rule); else none, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judged {
    Reference(i64),
    Name { id: i64, keep: Option<Held> },
    /// No artist here has the name.
    Nobody,
    /// Two or more artists here hold the name (X8).
    Namesakes,
    /// A Discogs-marked name (A1.8, strict).
    Marked,
    /// The one artist of the name holds another id of a source the Listed artist carries one of: a namesake (X8).
    HoldsAnother,
}

impl Judged {
    /// The artist it is, where it is one.
    pub fn artist(&self) -> Option<i64> {
        match self {
            Judged::Reference(id) | Judged::Name { id, .. } => Some(*id),
            _ => None,
        }
    }
}

/// The one judgement of a Listed artist against the artists here (MATCH.5; DOMAIN-CORE §12, D.3): a reference one of them holds
/// first; else a Discogs-marked name is none (A1.8); else the one artist whose name has its key (`artist_key`: "The" kept, a
/// letter another name), unless it holds another id of a source the Listed artist carries one of; two or more of the key are none
/// (X8). The loose fold never decides: "Bjork" is not Björk.
pub fn judge_artist(listed: &Listed, here: &[Here]) -> Judged {
    if let Some(a) = here.iter().find(|a| a.refs.iter().any(|h| listed.refs.iter().any(|l| l.is(h)))) {
        return Judged::Reference(a.id);
    }
    if discogs_marked(&listed.name) {
        return Judged::Marked;
    }
    let key = artist_key(listed.name.trim());
    let named: Vec<&Here> = here.iter().filter(|a| artist_key(a.name.trim()) == key).collect();
    match named.as_slice() {
        [] => Judged::Nobody,
        [one] => {
            // A source whose id it holds another of names another artist (X8); one it holds none of is kept on it as `search`.
            if listed.refs.iter().any(|l| one.refs.iter().any(|h| h.source == l.source)) {
                Judged::HoldsAnother
            } else {
                Judged::Name { id: one.id, keep: listed.refs.first().cloned() }
            }
        }
        _ => Judged::Namesakes,
    }
}

/// Whether two Listed artists are one (A18: related's list drops its page's own artist): by a reference they share alone, never
/// by their names ("Orb" is not The Orb, a namesake by another id is another artist).
pub fn same_listed(a: &Listed, b: &Listed) -> bool {
    a.refs.iter().any(|x| b.refs.iter().any(|y| x.is(y)))
}

/// Whether two label names are one label (MATCH.10: L5, the right to make one by a fact's reference; L11, a copy's labels): one
/// bare key.
pub fn same_label(a: &str, b: &str) -> bool {
    bare_key(a) == bare_key(b)
}

/// Whether a search's query names a label by its bare name (LBL.3: "warp records" finds Warp): one bare key, a query that keys to
/// nothing naming none.
pub fn label_named_by(name: &str, query: &str) -> bool {
    let q = bare_key(query);
    !q.is_empty() && bare_key(name) == q
}

/// Words that make a recording another version of its title (X3): a file's title saying one its list's title does not is not
/// that track.
pub const VERSIONS: [&str; 12] = ["instrumental", "live", "remix", "mix", "acoustic", "demo", "karaoke", "acapella", "cappella", "unplugged", "reprise", "edit"];

/// A title as compared: loose, its "(Remastered)" or "- Live" left off too.
fn titled(t: &str) -> [String; 2] {
    let base = t.split(" (").next().unwrap_or(t).split(" [").next().unwrap_or(t).split(" - ").next().unwrap_or(t);
    [loose(t), loose(base)]
}

/// Two titles of one track, loosely: the same loose name, or the same before a bracket or " - ".
pub fn same_title(a: &str, b: &str) -> bool {
    let (x, y) = (titled(a), titled(b));
    !x[0].is_empty() && (x[0] == y[0] || (!x[1].is_empty() && x[1] == y[1]))
}

/// Whether a file's title is a list track's (X3, the one title rule): as [`same_title`] has it, but an "Artist - Title" list
/// compares its title part, never its artist alone; and a version word in brackets or after " - " that the list's title lacks
/// (Instrumental, Live, Remix…) makes the file another version. A word on the list's side only still pairs (OQ-PAIR01-2 (a)),
/// and a bracket that names no version ("(Bonus Track)", "(Remastered)") is the same title (OQ-PAIR01-1 (a)).
pub fn titled_as(file: &str, list: &str) -> bool {
    let words = |s: &str| -> Vec<String> { s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect() };
    let listed = words(list);
    let lower = file.to_lowercase();
    let marked: Vec<&str> = lower.split(['(', '[']).skip(1).chain(lower.split(" - ").skip(1)).collect();
    if marked.iter().any(|part| words(part).iter().any(|w| VERSIONS.contains(&w.as_str()) && !listed.contains(w))) {
        return false;
    }
    match list.split_once(" - ") {
        Some((_, title)) => loose(file) == loose(list) || same_title(file, title.trim()),
        None => same_title(file, list),
    }
}

/// What an arrival is judged by (DOMAIN-CORE §12; SCENARIOS-WM WM.8): the record its placement names (the catalogue's placement row,
/// COU.18: provenance), the MusicBrainz release its files name, its artist (folded; empty where its files name none), and its files
/// (`facts::Present`, each its title through the one tag rule, else its name's, WM.25). Its album's name is no evidence: a stamp is
/// none, and a name alone never joins (X8).
#[derive(Debug, Clone, Default)]
pub struct Arrival<'a> {
    pub placed_for: Option<i64>,
    pub release: Option<&'a str>,
    pub artist: &'a str,
    pub files: &'a [crate::facts::Present],
}

/// A record an arrival may be: its id, the MusicBrainz releases it holds, its artist (folded), the lists it keeps that judge (no
/// guess), and its copies' files.
#[derive(Debug, Clone, Default)]
pub struct Candidate<'a> {
    pub id: i64,
    pub releases: &'a [String],
    pub artist: &'a str,
    pub lists: &'a [Vec<crate::facts::RefTrack>],
    pub copies: &'a [Vec<crate::facts::Present>],
}

/// Why a verdict holds, strongest first (WM.8): the placement's record (provenance); the MusicBrainz release; the titles and lengths
/// (`assign`, the one title rule); the artist agreeing, which the titles need where nothing stronger speaks (T-WM-4); the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    Provenance(i64),
    MbIds(String),
    Tracks,
    Artist,
    Folder,
}

/// The verdict on an arrival against one record: its copy; another record linked to it as an edition (an arrival fetched for it
/// whose tracks differ from a copy already whole: one card, H6, VR36; or naming its release where the tracks don't pair, FA19); or
/// apart, a record of its own by its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Same(Vec<Reason>),
    Edition(Vec<Reason>),
    Apart(Vec<Reason>),
}

/// A copy's files as a list to pair against (its files' places, titles and lengths).
pub fn as_list(files: &[crate::facts::Present]) -> Vec<crate::facts::RefTrack> {
    files
        .iter()
        .zip(1..)
        .map(|(f, n)| crate::facts::RefTrack { side: None,
            disc: f.disc.unwrap_or(1),
            position: f.number.unwrap_or(n),
            title: if f.title.is_empty() { f.named.first().cloned().unwrap_or_default() } else { f.title.clone() },
            length_ms: f.ms,
            recording: None,
        })
        .collect()
}

/// Whether every one of the arrival's files pairs with a track of `target` (`facts::pairs_with`); by a title each where `titled`
/// (without a placement or ids, pairs by length alone join nothing: T-WM-7), and one for one both ways where `both`.
fn covers(target: &[crate::facts::RefTrack], files: &[crate::facts::Present], titled: bool, both: bool) -> bool {
    let pairs = crate::facts::pairs_with(target, files);
    !files.is_empty()
        && pairs.len() == files.len()
        && (!both || pairs.len() == target.len())
        && (!titled || pairs.iter().all(|&(t, f)| crate::facts::by_title(&target[t], &files[f]) || files[f].told.is_some()))
}

/// The one judgement of an arrival against a record (WM.8; DOMAIN-CORE §12, D.3), the evidence read strongest first, a stronger one
/// saying "not the same" outweighing every weaker:
/// - **its placement** names this record: its copy where every one of its files pairs with a list the record keeps, or a copy's
///   tracks, and no copy of the record is already whole by a list that differs from that one (WM.10, WM.11, OQ-WM-2 (a)); else an
///   edition of it (WM.12). A record with no copy yet, or nothing to pair against: its copy all the same, its lists judging the
///   files (P1: a record not had, fetched by its names or its list). A placement
///   naming another record says this one is not it, whatever its ids or tracks (WM.8 (f));
/// - **its files' release** is one the record holds: its copy where its files pair; else an edition (FA19);
/// - **its titles and lengths with its artist**: every file and every track of a kept list or a copy one for one, by titles (T-WM-4,
///   T-WM-7);
/// - else **the folder**: a record of its own.
pub fn judge(a: &Arrival, r: &Candidate) -> Verdict {
    let lists: Vec<Vec<crate::facts::RefTrack>> = r.lists.iter().cloned().chain(r.copies.iter().map(|c| as_list(c))).collect();
    if let Some(placed) = a.placed_for {
        if placed != r.id {
            return Verdict::Apart(vec![Reason::Provenance(placed)]);
        }
        // A record with no copy takes it whatever its tracks (P1, the owner's ruling by question): its lists judge the files, and
        // what is missing or more is an issue of that copy, never another record.
        if r.copies.is_empty() || lists.iter().all(Vec::is_empty) {
            return Verdict::Same(vec![Reason::Provenance(placed)]);
        }
        // The lists the arrival is whole by, or a part of: every one of its files pairs with one.
        let by: Vec<&Vec<crate::facts::RefTrack>> = lists.iter().filter(|l| covers(l, a.files, false, false)).collect();
        // A copy of the record already whole by a kept list that differs from every one the arrival pairs with.
        let whole_apart = r.copies.iter().any(|copy| {
            r.lists.iter().any(|m| !m.is_empty() && crate::facts::pairs_with(m, copy).len() == m.len() && !by.iter().any(|l| crate::facts::agree(l, m)))
        });
        return if !by.is_empty() && !whole_apart {
            Verdict::Same(vec![Reason::Provenance(placed), Reason::Tracks])
        } else {
            Verdict::Edition(vec![Reason::Provenance(placed)])
        };
    }
    if let Some(release) = a.release.filter(|v| r.releases.iter().any(|h| h.eq_ignore_ascii_case(v))) {
        let release = release.to_lowercase();
        return if lists.iter().any(|l| covers(l, a.files, false, false)) {
            Verdict::Same(vec![Reason::MbIds(release), Reason::Tracks])
        } else {
            Verdict::Edition(vec![Reason::MbIds(release)])
        };
    }
    if !a.artist.is_empty() && a.artist == r.artist && lists.iter().any(|l| covers(l, a.files, true, true)) {
        return Verdict::Same(vec![Reason::Tracks, Reason::Artist]);
    }
    Verdict::Apart(vec![Reason::Folder])
}

/// Whether an edition a download's placement made joins the record it was placed for (P23, K8): only one linked by its placement
/// (`edition_links.how` "placement"), to a live record holding no file of its own (a parked library's counts, P3), as a download
/// placed for such a record is its copy now (P1). Every other edition stays (N14).
pub fn split_joins(how: &str, into_holds_files: bool, into_live: bool) -> bool {
    how == "placement" && !into_holds_files && into_live
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P23, N14: an edition a placement made joins a live record holding no file (a parked library's counts, P3); any other link,
    /// a record with files, or one retired or merged, never. Red first: none joins.
    #[test]
    fn a_placed_split_joins_only_a_live_record_with_no_files() {
        for (how, holds, live, joins) in [
            ("placement", false, true, true),
            ("placement", true, true, false),
            ("placement", false, false, false),
            ("hand", false, true, false),
            ("group", false, true, false),
        ] {
            assert_eq!(split_joins(how, holds, live), joins, "{how}, holds files {holds}, live {live}");
        }
    }

    /// WM.8: the evidence, strongest first, each verdict with its reasons in that order. Red first: no `judge`.
    #[test]
    fn the_evidence_is_read_strongest_first() {
        use crate::facts::{Present, RefTrack};
        let list = |titles: &[(&str, i64)]| -> Vec<RefTrack> {
            titles.iter().zip(1..).map(|((t, ms), position)| RefTrack { side: None, disc: 1, position, title: t.to_string(), length_ms: Some(*ms), recording: None }).collect()
        };
        let files = |titles: &[(&str, i64)]| -> Vec<Present> {
            titles.iter().map(|(t, ms)| Present { key: format!("{t}.mp3"), title: t.to_string(), ms: Some(ms + 400), ..Present::default() }).collect()
        };
        let names = |n: std::ops::RangeInclusive<i64>, word: &str, from: i64, step: i64| -> Vec<(String, i64)> { n.map(|i| (format!("{word}{i}"), from + i * step)).collect() };
        fn refs(v: &[(String, i64)]) -> Vec<(&str, i64)> {
            v.iter().map(|(t, ms)| (t.as_str(), *ms)).collect()
        }
        let mumia = [("T1", 190_000), ("T2", 260_000), ("T3", 330_000), ("T4", 400_000)];
        let (m_list, m_copy) = (vec![list(&mumia)], vec![files(&mumia)]);
        let al3211 = Candidate { id: 3211, artist: "polopan", lists: &m_list, copies: &m_copy, ..Candidate::default() };
        let arrival = files(&mumia);
        // (a) its placement names al-3211, its tracks pair one for one with its copy; (e) another record's album name changes nothing:
        // no name is evidence, so it is no input.
        let a = Arrival { placed_for: Some(3211), artist: "redaxespolopan", files: &arrival, ..Arrival::default() };
        assert_eq!(judge(&a, &al3211), Verdict::Same(vec![Reason::Provenance(3211), Reason::Tracks]));
        // (f) its files name al-156's release: below the placement; against al-156, not the same.
        let r156 = vec!["r156".to_string()];
        let remixes = vec![list(&[("Remix 1", 300_000), ("Remix 2", 310_000)])];
        let al156 = Candidate { id: 156, releases: &r156, artist: "polopan", lists: &remixes, ..Candidate::default() };
        let f = Arrival { release: Some("R156"), ..a.clone() };
        assert_eq!(judge(&f, &al3211), Verdict::Same(vec![Reason::Provenance(3211), Reason::Tracks]));
        assert_eq!(judge(&f, &al156), Verdict::Apart(vec![Reason::Provenance(3211)]), "a placement naming another record outweighs the ids");
        // (b) no placement; its files name R153, which al-153 holds.
        let glass = [("Q1", 200_000), ("Q2", 230_000)];
        let (r153, g_list) = (vec!["r153".to_string()], vec![list(&glass)]);
        let al153 = Candidate { id: 153, releases: &r153, artist: "glassharbour", lists: &g_list, ..Candidate::default() };
        let g_files = files(&glass);
        let b = Arrival { release: Some("r153"), files: &g_files, ..Arrival::default() };
        assert_eq!(judge(&b, &al153), Verdict::Same(vec![Reason::MbIds("r153".into()), Reason::Tracks]));
        // (c) no placement, no ids: its artist agrees and its six tracks agree with al-154's list.
        let shore = names(1..=6, "N", 180_000, 7_000);
        let s_list = vec![list(&refs(&shore))];
        let al154 = Candidate { id: 154, artist: "glassharbour", lists: &s_list, ..Candidate::default() };
        let s_files = files(&refs(&shore));
        let c = Arrival { artist: "glassharbour", files: &s_files, ..Arrival::default() };
        assert_eq!(judge(&c, &al154), Verdict::Same(vec![Reason::Tracks, Reason::Artist]));
        assert_eq!(judge(&Arrival { artist: "kitetheory", ..c.clone() }, &al154), Verdict::Apart(vec![Reason::Folder]), "never without the artist (T-WM-4)");
        let untitled: Vec<Present> = s_files.iter().map(|p| Present { title: String::new(), ..p.clone() }).collect();
        assert_eq!(judge(&Arrival { files: &untitled, ..c.clone() }, &al154), Verdict::Apart(vec![Reason::Folder]), "never by lengths alone (T-WM-7)");
        // (d) no placement, no ids, tracks that pair with no list it keeps: a record of its own, by its folder.
        let other = files(&[("Mumia II 1", 100_000), ("Mumia II 2", 120_000), ("Mumia II 3", 140_000), ("Mumia II 4", 160_000)]);
        assert_eq!(judge(&Arrival { artist: "glassharbour", files: &other, ..Arrival::default() }, &al154), Verdict::Apart(vec![Reason::Folder]));
        // WM.11's rule: partly there, the arrival whole by the list kept: its copy. WM.12's: a copy already whole by a list that
        // differs from the arrival's: an edition.
        let tide = names(1..=10, "W", 150_000, 9_000);
        let (t_list, t_copy) = (vec![list(&refs(&tide))], vec![files(&refs(&tide)[..7])]);
        let al151 = Candidate { id: 151, artist: "kitetheory", lists: &t_list, copies: &t_copy, ..Candidate::default() };
        let t_files = files(&refs(&tide));
        assert_eq!(judge(&Arrival { placed_for: Some(151), files: &t_files, ..Arrival::default() }, &al151), Verdict::Same(vec![Reason::Provenance(151), Reason::Tracks]));
        let pier = names(1..=12, "P", 150_000, 9_000);
        let (p_lists, p_copy) = (vec![list(&refs(&pier)[..10]), list(&refs(&pier))], vec![files(&refs(&pier)[..10])]);
        let al152 = Candidate { id: 152, artist: "kitetheory", lists: &p_lists, copies: &p_copy, ..Candidate::default() };
        let p_files = files(&refs(&pier));
        assert_eq!(judge(&Arrival { placed_for: Some(152), files: &p_files, ..Arrival::default() }, &al152), Verdict::Edition(vec![Reason::Provenance(152)]));
    }

    /// A download placed for a record with no files is its copy whatever its tracks (P1, P6-P10, the owner's ruling by
    /// question): twelve files against a kept list of ten, and files that pair with nothing, are al-160's copy, its list
    /// judging them; a record holding a copy already keeps WM.12's edition. Red first: an edition of a record with no files.
    #[test]
    fn a_download_placed_for_a_record_with_no_files_is_its_copy() {
        use crate::facts::{Present, RefTrack};
        let track = |n: i64| RefTrack { side: None, disc: 1, position: u32::try_from(n).unwrap(), title: format!("P{n}"), length_ms: Some(150_000 + n * 9_000), recording: None };
        let file = |n: i64, title: &str| Present { key: format!("{n:02}.flac"), title: title.to_string(), ms: Some(150_300 + n * 9_000), ..Present::default() };
        let ten = vec![(1..=10).map(track).collect::<Vec<_>>()];
        let al160 = Candidate { id: 160, artist: "kitetheory", lists: &ten, ..Candidate::default() };
        let twelve: Vec<Present> = (1..=12).map(|n| file(n, &format!("P{n}"))).collect();
        let placed = |files: &[Present]| judge(&Arrival { placed_for: Some(160), files, ..Arrival::default() }, &al160);
        assert_eq!(placed(&twelve), Verdict::Same(vec![Reason::Provenance(160)]), "more tracks than its list");
        let messy: Vec<Present> = (1..=16).map(|n| file(n, &format!("{n} Eretz Aheret MASTER"))).collect();
        assert_eq!(placed(&messy), Verdict::Same(vec![Reason::Provenance(160)]), "files that pair with nothing");
        let held = vec![(1..=10).map(|n| file(n, &format!("P{n}"))).collect::<Vec<_>>()];
        let had = Candidate { copies: &held, ..al160.clone() };
        assert_eq!(judge(&Arrival { placed_for: Some(160), files: &twelve, ..Arrival::default() }, &had), Verdict::Edition(vec![Reason::Provenance(160)]), "a copy held already: WM.12");
    }

    /// X3 and OQ-PAIR01-1/-2 (a), the owner 2026-11-20: the rule Soulseek's `titled_as` applied before it moved here, its
    /// verdicts kept (requests' `a_bracketed_version_word_is_another_version` pins the caller's side).
    #[test]
    fn one_title_rule_for_files_and_lists() {
        assert!(!titled_as("01 Pier (Instrumental)", "Pier") && !titled_as("Pier - Live", "Pier") && !titled_as("Pier [Remix]", "Pier"));
        assert!(titled_as("Pier (Live)", "Pier (Live)") && titled_as("Pier (Remastered)", "Pier"));
        assert!(titled_as("Pier (Bonus Track)", "Pier"), "a bracket that names no version: the same title");
        assert!(titled_as("Pier", "Pier (Live)"), "a version word on the list's side only still pairs");
        assert!(titled_as("Pier", "Glass Harbour - Pier") && !titled_as("Glass Harbour - Landing", "Glass Harbour - Pier"));
        assert!(!titled_as("Glass Harbour", "Glass Harbour - Pier"), "never by the artist alone");
        assert!(titled_as("Embrace (feat. Phoebe Killdeer)", "Embrace"), "a guest folds");
        assert!(!titled_as("Breakwater", "Pier"));
        assert!(same_title("The Wall (Remastered)", "Wall") && !same_title("", ""));
    }
}
