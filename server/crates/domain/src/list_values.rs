//! List values (decision 0008; the owner's 0.19 foundation, "List values split"): how one tag's value is read as the values it
//! lists, the one rule every reader takes, pure. A library's [`Encoding`] says how its files write several values in one tag (its
//! separators and its never-split lists, OQ-GEN-22); the install's [`Rules`] add the aliases, which every library shares. Artist
//! fields split on credit-list separators only ("&", "," and "feat." are part of credits, so they stay); genres by the one split
//! ([`cratarr_rules::genres::split`]: the owner's exceptions first, then the library's separators and keep list); whitelisted names
//! are never split, also inside a longer value. Old ID3v1 numeric genres become names; repeats are dropped case-insensitively.
//!
//! [`parts`] is a value's parts as its library writes them, before any alias names them (what a fix proposes from, `fixes`);
//! [`Rules::values_in`] the values as read, named. The store's `normalise` picks each file's encoding by its folder
//! (`FolderRules`) and calls these; no reader outside the catalogue splits a list its own way (`server/tests/raw_tags.txt`).

use serde::{Deserialize, Serialize};

/// How a library's files write several values in one tag: its tag rules' encoding, per library (OQ-GEN-22).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(rename = "TagEncoding"))]
#[cfg_attr(test, ts(export))]
pub struct Encoding {
    #[serde(default = "artist_separators")]
    pub artist_separators: Vec<String>,
    #[serde(default = "genre_separators")]
    pub genre_separators: Vec<String>,
    /// Artist names that contain a separator but are one name (AC/DC).
    #[serde(default)]
    pub artist_keep: Vec<String>,
    /// Genres that contain a separator but are one genre ("Funk / Soul").
    #[serde(default)]
    pub genre_keep: Vec<String>,
}

/// Why "&" is no genre separator (OQ-GEN-21), as the editors and a refused save say it.
pub const AMPERSAND: &str = "\"&\" sits inside genres, as in Drum & Bass and R&B, so it can't separate them";
/// Why only "/", ";" and "|" separate artists (the credit model, 2026-11-21 14:24, GEN.63; "|" since 2026-12-11): "&", "and",
/// "x", "with", "vs." and "," are printed phrases of a credit, kept as written.
pub const ARTIST_PHRASE: &str = "Only \"/\", \";\" and \"|\" separate artists: \"&\", \"x\" and the like are kept as the credit prints them";
/// Why "feat." separates no artists (the credit model): it names a featured artist (the Featuring role, F54).
pub const FEATURING: &str = "\"feat.\" names a featured artist, so it can't separate artists";
/// The artist separators a library may hold: list separators only (GEN.63; "|" since 2026-12-11).
pub const LIST_SEPARATORS: [&str; 3] = ["/", ";", "|"];

impl Default for Encoding {
    fn default() -> Self {
        Self { artist_separators: artist_separators(), genre_separators: genre_separators(), artist_keep: vec![], genre_keep: vec![] }
    }
}

impl Encoding {
    /// Refused (OQ-GEN-21, GEN.63): "&" among the genre separators, or in one of them; any artist separator but a list
    /// separator, "/", ";" or "|" (a Featuring word with its own reason).
    pub fn check(&self) -> Result<(), &'static str> {
        if self.genre_separators.iter().any(|s| s.contains('&')) {
            return Err(AMPERSAND);
        }
        for s in &self.artist_separators {
            let word = s.trim().to_lowercase();
            if matches!(word.as_str(), "feat." | "feat" | "ft." | "ft" | "featuring") {
                return Err(FEATURING);
            }
            if !LIST_SEPARATORS.contains(&word.as_str()) {
                return Err(ARTIST_PHRASE);
            }
        }
        Ok(())
    }

    /// A words field's value (GENRE, STYLE, MOOD, Grouping) as its words: the one split, by this encoding's genre
    /// separators and keep list, the owner's exceptions first.
    pub fn words(&self, value: &str) -> Vec<String> {
        cratarr_rules::genres::split(value, &self.genre_separators, &self.genre_keep)
    }

    /// Several values of one words field (a file's genre tags) as its words: each split by `words`, trimmed, none empty, each
    /// once (capitals aside) as first met, as the crates' facts gather them.
    pub fn words_of<'a>(&self, values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for v in values {
            for w in self.words(v) {
                let w = w.trim();
                if !w.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(w)) {
                    out.push(w.to_string());
                }
            }
        }
        out
    }
}

/// The install's tag rules: the encoding new libraries and own music start from (and any folder no library of the list
/// holds), and the aliases, which every library shares (OQ-GEN-22: an alias says what a word means).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(rename = "TagRules"))]
#[cfg_attr(test, ts(export))]
pub struct Rules {
    /// The default encoding, kept as 0.17 kept the one set: its fields beside the aliases.
    #[serde(flatten)]
    pub encoding: Encoding,
    /// Names read as another (an alias: one `from`; a merge: several), matched case-insensitively after splitting.
    #[serde(default)]
    pub genre_aliases: Vec<Alias>,
    #[serde(default)]
    pub artist_aliases: Vec<Alias>,
}

/// One name for others (0.9.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(rename = "TagAlias"))]
#[cfg_attr(test, ts(export))]
pub struct Alias {
    pub from: Vec<String>,
    pub to: String,
}

/// A value as the aliases name it: the `to` of the first alias one of whose `from` it is, else itself.
pub fn aliased(value: &str, aliases: &[Alias]) -> String {
    let v = value.trim();
    aliases.iter().find(|a| a.from.iter().any(|f| f.trim().eq_ignore_ascii_case(v))).map_or_else(|| v.to_string(), |a| a.to.trim().to_string())
}

/// The default's (GEN.63; "|" since 2026-12-11: a saved library keeps its own, its admin adds "|" in Settings).
fn artist_separators() -> Vec<String> {
    vec!["/".into(), ";".into(), "|".into()]
}

fn genre_separators() -> Vec<String> {
    vec!["/".into(), ";".into(), ",".into(), "|".into()]
}

/// Fields read as artist lists.
pub const ARTIST_FIELDS: [&str; 5] = ["artist", "albumartist", "artists", "albumartists", "performer"];
/// Role tags read as lists of people (CRED.19, the owner 2026-12-11): by the library's artist separators as written, a bare "/"
/// included (ID3v2.3's list), and its never-split list, as Jellyfin and Navidrome read every name tag. A role tag carries no ids
/// or line to check a bare slash against, as an artist field does (CRED.24).
pub const ROLE_LIST_FIELDS: [&str; 4] = ["composer", "lyricist", "writer", "remixer"];

impl Rules {
    /// The values of one field, split and cleaned per these rules, by the default encoding. Other fields only lose
    /// surrounding space and empty values.
    pub fn values(&self, field: &str, raw: &[String]) -> Vec<String> {
        self.values_in(&self.encoding, field, raw)
    }

    /// The values of one field written by `encoding` (a library's), named by these rules' aliases: artists split on
    /// their separators, genres by the one split (the owner's exceptions first), then their ID3v1 numbers named.
    pub fn values_in(&self, encoding: &Encoding, field: &str, raw: &[String]) -> Vec<String> {
        let each = raw.iter().flat_map(|v| parts(encoding, field, v));
        let named: Vec<String> = if ARTIST_FIELDS.contains(&field) || ROLE_LIST_FIELDS.contains(&field) {
            each.map(|a| aliased(&a, &self.artist_aliases)).collect()
        } else if field == "genre" {
            each.map(|g| id3v1_genre(&g).map(str::to_string).unwrap_or(g)).map(|g| aliased(&g, &self.genre_aliases)).collect()
        } else {
            each.collect()
        };
        dedupe(named)
    }
}

/// The artist separators as they are used (0.9.7, the owner: 30/70 was read as two artists, "30" and "70"): a slash
/// splits artists only with a space each side (" / "), as a credit list writes it; a slash inside a name (30/70, AC/DC,
/// Cos/Mes) is the name. The tags' own lists (ARTISTS, ALBUMARTISTS) are several values already.
pub fn artist_separators_as_used(separators: &[String]) -> Vec<String> {
    separators.iter().map(|s| if s.trim() == "/" { " / ".to_string() } else { s.clone() }).collect()
}

/// Split `value` on any separator, except inside whitelisted names (matched case-insensitively).
pub fn split(value: &str, separators: &[String], keep: &[String]) -> Vec<String> {
    let seps: Vec<&str> = separators.iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
    let lower = value.to_lowercase();
    // Byte ranges covered by a whitelisted name; separators inside them do not count. Longest names first, so a
    // name containing another one wins.
    let mut keeps: Vec<&String> = keep.iter().filter(|k| !k.trim().is_empty()).collect();
    keeps.sort_by_key(|k| std::cmp::Reverse(k.len()));
    let mut protected: Vec<(usize, usize)> = Vec::new();
    for k in keeps {
        let k = k.to_lowercase();
        let mut from = 0;
        while let Some(i) = lower[from..].find(&k) {
            let (a, b) = (from + i, from + i + k.len());
            if !protected.iter().any(|&(x, y)| a < y && x < b) {
                protected.push((a, b));
            }
            from = b;
        }
    }
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    // `lower` has the same byte offsets as `value` only for ASCII; split on `value` itself, checking the protected
    // ranges by its offsets (lowercasing ASCII separators and names keeps lengths for the cases that matter).
    let same_offsets = lower.len() == value.len();
    while i < value.len() {
        if !value.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let inside = same_offsets && protected.iter().any(|&(a, b)| i >= a && i < b);
        match (!inside).then(|| seps.iter().find(|s| value[i..].starts_with(**s))).flatten() {
            Some(sep) => {
                out.push(value[start..i].trim().to_string());
                i += sep.len();
                start = i;
            }
            None => i += 1,
        }
    }
    out.push(value[start..].trim().to_string());
    out.into_iter().filter(|s| !s.is_empty()).collect()
}

/// A file's list (ARTISTS, ALBUMARTISTS) apart: an ID3v2.3 tag holds one value per frame, so a tagger joins the list with a bare
/// "/" ("Roc Marciano/Q-Tip", its ids "9b14…/b3c9…"). Split on a bare "/" (CRED.24 (p19)-(p22), the owner 2026-12-11) where the
/// ids, one per artist, number its parts exactly; or where it is one value that is not the file's text tag (`line`, its ARTIST
/// or ALBUMARTIST, spaces dropped and case folded) and that line begins with its first part ("Swindle/JME" by "Swindle", one id). Else as written, never guessed:
/// a name holding a slash is its own line ("Cos/Mes" by "Cos/Mes"; 0.9.7: AC/DC is one name).
pub fn listed_apart(values: &[String], ids: &[String], line: &str) -> Vec<String> {
    let parts: Vec<String> = values.iter().flat_map(|v| v.split('/')).map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    if parts.len() <= values.len() {
        return values.to_vec();
    }
    let numbered = ids.len() > values.len() && parts.len() == ids.len();
    // Compared with every space dropped and case folded: "cos / mes" is the name "Cos/Mes" as its line, never a list it leads.
    let fold = |v: &str| v.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let (line, first) = (fold(line), fold(&parts[0]));
    let led = values.len() == 1 && line != fold(&values[0]) && line.starts_with(&first);
    if numbered || led { parts } else { values.to_vec() }
}

/// Drop repeats, ignoring case, keeping the first spelling and the order.
pub fn dedupe(values: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    values.into_iter().filter(|v| seen.insert(v.to_lowercase())).collect()
}

/// "17", "(17)" or "(17)Rock" → the ID3v1 name; anything else `None`.
pub fn id3v1_genre(value: &str) -> Option<&'static str> {
    let v = value.trim();
    let digits = v.strip_prefix('(').and_then(|r| r.split_once(')')).map(|(n, _)| n).unwrap_or(v);
    let n: usize = digits.parse().ok()?;
    ID3V1_GENRES.get(n).copied()
}

/// The ID3v1 genre list with the Winamp extensions (0–191).
const ID3V1_GENRES: [&str; 192] = [
    "Blues", "Classic Rock", "Country", "Dance", "Disco", "Funk", "Grunge", "Hip-Hop", "Jazz", "Metal", "New Age", "Oldies",
    "Other", "Pop", "R&B", "Rap", "Reggae", "Rock", "Techno", "Industrial", "Alternative", "Ska", "Death Metal", "Pranks",
    "Soundtrack", "Euro-Techno", "Ambient", "Trip-Hop", "Vocal", "Jazz+Funk", "Fusion", "Trance", "Classical", "Instrumental",
    "Acid", "House", "Game", "Sound Clip", "Gospel", "Noise", "AlternRock", "Bass", "Soul", "Punk", "Space", "Meditative",
    "Instrumental Pop", "Instrumental Rock", "Ethnic", "Gothic", "Darkwave", "Techno-Industrial", "Electronic", "Pop-Folk",
    "Eurodance", "Dream", "Southern Rock", "Comedy", "Cult", "Gangsta", "Top 40", "Christian Rap", "Pop/Funk", "Jungle",
    "Native American", "Cabaret", "New Wave", "Psychedelic", "Rave", "Showtunes", "Trailer", "Lo-Fi", "Tribal", "Acid Punk",
    "Acid Jazz", "Polka", "Retro", "Musical", "Rock & Roll", "Hard Rock", "Folk", "Folk-Rock", "National Folk", "Swing",
    "Fast Fusion", "Bebop", "Latin", "Revival", "Celtic", "Bluegrass", "Avantgarde", "Gothic Rock", "Progressive Rock",
    "Psychedelic Rock", "Symphonic Rock", "Slow Rock", "Big Band", "Chorus", "Easy Listening", "Acoustic", "Humour", "Speech",
    "Chanson", "Opera", "Chamber Music", "Sonata", "Symphony", "Booty Bass", "Primus", "Porn Groove", "Satire", "Slow Jam",
    "Club", "Tango", "Samba", "Folklore", "Ballad", "Power Ballad", "Rhythmic Soul", "Freestyle", "Duet", "Punk Rock",
    "Drum Solo", "A Cappella", "Euro-House", "Dance Hall", "Goa", "Drum & Bass", "Club-House", "Hardcore", "Terror", "Indie",
    "BritPop", "Negerpunk", "Polsk Punk", "Beat", "Christian Gangsta Rap", "Heavy Metal", "Black Metal", "Crossover",
    "Contemporary Christian", "Christian Rock", "Merengue", "Salsa", "Thrash Metal", "Anime", "JPop", "Synthpop", "Abstract",
    "Art Rock", "Baroque", "Bhangra", "Big Beat", "Breakbeat", "Chillout", "Downtempo", "Dub", "EBM", "Eclectic", "Electro",
    "Electroclash", "Emo", "Experimental", "Garage", "Global", "IDM", "Illbient", "Industro-Goth", "Jam Band", "Krautrock",
    "Leftfield", "Lounge", "Math Rock", "New Romantic", "Nu-Breakz", "Post-Punk", "Post-Rock", "Psytrance", "Shoegaze",
    "Space Rock", "Trop Rock", "World Music", "Neoclassical", "Audiobook", "Audio Theatre", "Neue Deutsche Welle", "Podcast",
    "Indie Rock", "G-Funk", "Dubstep", "Garage Rock", "Psybient",
];


/// A value of `field` in its parts as `encoding` writes them, before any alias names them: an artist field's by its separators as
/// used (a slash only spaced, [`artist_separators_as_used`]) and its keep list; a role list's ([`ROLE_LIST_FIELDS`]) by them as
/// written and that keep list; a genre's by the one split ([`Encoding::words`]);
/// any other field's the value trimmed. None empty.
pub fn parts(encoding: &Encoding, field: &str, value: &str) -> Vec<String> {
    let parts = if ARTIST_FIELDS.contains(&field) {
        split(value, &artist_separators_as_used(&encoding.artist_separators), &encoding.artist_keep)
    } else if ROLE_LIST_FIELDS.contains(&field) {
        split(value, &encoding.artist_separators, &encoding.artist_keep)
    } else if field == "genre" {
        encoding.words(value)
    } else {
        vec![value.to_string()]
    };
    parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    /// CRED.19 (the owner, 2026-12-11, by question): a role tag that lists people (composer, lyricist, writer, remixer) is read
    /// with the library's artist separators and never-split list, as Jellyfin and Navidrome read every name tag, and a bare "/"
    /// splits there (ID3v2.3's list), as a role tag carries no ids or line to check it against; its names named by the artist
    /// aliases. An artist field keeps the spaced slash (0.9.7).
    #[test]
    fn a_role_tag_splits_on_a_bare_slash_but_never_a_name_kept_whole() {
        let enc = Encoding { artist_keep: s(&["AC/DC"]), ..Encoding::default() };
        for role in ["composer", "lyricist", "writer", "remixer"] {
            assert_eq!(parts(&enc, role, "John Lennon/Paul McCartney"), s(&["John Lennon", "Paul McCartney"]), "{role}");
            assert_eq!(parts(&enc, role, "Angus Young; Malcolm Young"), s(&["Angus Young", "Malcolm Young"]), "{role}");
            assert_eq!(parts(&enc, role, "AC/DC"), s(&["AC/DC"]), "{role}: a name never split");
        }
        assert_eq!(parts(&enc, "artist", "John Lennon/Paul McCartney"), s(&["John Lennon/Paul McCartney"]), "an artist field: a slash splits only spaced");
        let rules = Rules { encoding: enc, artist_aliases: vec![Alias { from: s(&["J. Lennon"]), to: "John Lennon".into() }], ..Rules::default() };
        assert_eq!(rules.values("composer", &s(&["J. Lennon/Paul McCartney"])), s(&["John Lennon", "Paul McCartney"]), "named by the artist aliases");
    }

    /// GEN.63 widened (the owner, 2026-12-11, by question: a crate's Style offered one chip, "Psychill | Psybient"): "|" lists
    /// values. It joins the default artist and genre separators, and a library may hold it among its artist separators; the
    /// refusal names it. A saved library keeps its own separators.
    #[test]
    fn a_pipe_lists_values_by_default_and_may_separate_artists() {
        let d = Encoding::default();
        assert_eq!(d.words("Psychill | Psybient"), s(&["Psychill", "Psybient"]), "a genre list");
        assert_eq!(parts(&d, "artist", "Ame | Dixon"), s(&["Ame", "Dixon"]), "an artist list");
        assert_eq!(Encoding { artist_separators: s(&["/", ";", "|"]), ..Encoding::default() }.check(), Ok(()), "\"|\" a list separator");
        assert!(ARTIST_PHRASE.contains("\"|\""), "the refusal names it: {ARTIST_PHRASE}");
        let saved = Encoding { genre_separators: s(&[";"]), ..Encoding::default() };
        assert_eq!(saved.words("Psychill | Psybient"), s(&["Psychill | Psybient"]), "a saved library's own separators kept");
    }

    /// The rules this install uses (canon-tags.py, nas-infra 526c441).
    fn reference() -> Rules {
        Rules {
            encoding: Encoding {
                artist_keep: s(&["Cos/Mes", "30/70", "The/Das", "AC/DC", "FC/Kahuna"]),
                genre_keep: s(&["Folk, World, & Country", "Funk / Soul"]),
                ..Encoding::default()
            },
            ..Rules::default()
        }
    }

    #[test]
    fn aliases_name_one_thing_one_way_and_merges_many() {
        let r = Rules {
            genre_aliases: vec![
                Alias { from: s(&["Hip-Hop"]), to: "Hip Hop".into() },
                Alias { from: s(&["Electronica", "electronic music"]), to: "Electronic".into() },
            ],
            artist_aliases: vec![Alias { from: s(&["Beyonce"]), to: "Beyoncé".into() }],
            ..reference()
        };
        assert_eq!(r.values("genre", &s(&["hip-hop; Electronica", "Electronic Music"])), s(&["Hip Hop", "Electronic"]), "merged, then once");
        assert_eq!(r.values("artist", &s(&["Beyonce / Jay-Z"])), s(&["Beyoncé", "Jay-Z"]));
        assert_eq!(aliased(" Jazz ", &r.genre_aliases), "Jazz");
    }

    #[test]
    fn artists_split_on_list_separators_only() {
        let r = reference();
        assert_eq!(r.values("artist", &s(&["Moodymann / Andrés; Theo Parrish"])), s(&["Moodymann", "Andrés", "Theo Parrish"]));
        let none_kept = Rules::default();
        assert_eq!(none_kept.values("artist", &s(&["30/70"])), s(&["30/70"]), "a slash inside a name is the name, kept or not");
        assert_eq!(none_kept.values("artist", &s(&["AC/DC / Lamb"])), s(&["AC/DC", "Lamb"]), "a spaced slash splits");
        assert_eq!(none_kept.values("genre", &s(&["Jazz/Rock"])), s(&["Jazz", "Rock"]), "genres split on a slash as before");
        assert_eq!(r.values("artist", &s(&["Simon & Garfunkel"])), s(&["Simon & Garfunkel"]));
        assert_eq!(r.values("artist", &s(&["Kruder, Dorfmeister"])), s(&["Kruder, Dorfmeister"]));
        assert_eq!(r.values("artist", &s(&["Wax feat. Cuffed"])), s(&["Wax feat. Cuffed"]));
        assert_eq!(r.values("albumartist", &s(&["AC/DC"])), s(&["AC/DC"]));
        assert_eq!(r.values("artist", &s(&["Cos/Mes / Moodymann"])), s(&["Cos/Mes", "Moodymann"]));
        assert_eq!(r.values("artist", &s(&["ac/dc"])), s(&["ac/dc"]), "whitelist ignores case");
    }

    #[test]
    fn genres_split_more_but_keep_whitelisted_names_even_inside_compounds() {
        let r = reference();
        assert_eq!(r.values("genre", &s(&["Jazz/Rock/Folk, World, & Country"])), s(&["Jazz", "Rock", "Folk, World, & Country"]));
        assert_eq!(r.values("genre", &s(&["Funk / Soul; Electronic, Downtempo"])), s(&["Funk / Soul", "Electronic", "Downtempo"]));
        assert_eq!(r.values("genre", &s(&["(17)", "13"])), s(&["Rock", "Pop"]));
        assert_eq!(r.values("genre", &s(&["House", "house", "Techno/House"])), s(&["House", "Techno"]));
    }

    #[test]
    fn without_a_whitelist_names_with_separators_are_split_but_an_artist_s_slash_only_spaced() {
        let r = Rules::default();
        assert_eq!(r.values("artist", &s(&["AC/DC"])), s(&["AC/DC"]), "0.9.7: a slash inside a name is the name");
        assert_eq!(r.values("artist", &s(&["AC / DC"])), s(&["AC", "DC"]));
        assert_eq!(r.values("genre", &s(&["Funk / Soul"])), s(&["Funk", "Soul"]));
    }

    #[test]
    fn other_fields_are_only_trimmed() {
        let r = reference();
        assert_eq!(r.values("title", &s(&[" Love, Love/Love ", "  "])), s(&["Love, Love/Love"]));
    }

    #[test]
    fn id3v1_codes() {
        assert_eq!(id3v1_genre("(31)"), Some("Trance"));
        assert_eq!(id3v1_genre("31"), Some("Trance"));
        assert_eq!(id3v1_genre("(4)Disco"), Some("Disco"));
        assert_eq!(id3v1_genre("999"), None);
        assert_eq!(id3v1_genre("Rock"), None);
        assert_eq!(ID3V1_GENRES[191], "Psybient");
    }

    #[test]
    fn non_ascii_values_split_safely() {
        let r = Rules::default();
        assert_eq!(r.values("artist", &s(&["Ålborg / Ødegård"])), s(&["Ålborg", "Ødegård"]));
        assert_eq!(r.values("genre", &s(&["Ålborg/Ødegård"])), s(&["Ålborg", "Ødegård"]), "unspaced, at a character boundary");
    }
    /// The 0.19 foundation's "List values split": a value's parts as its library writes them, before the aliases, by its field's
    /// kind. Hand vectors.
    #[test]
    fn a_values_parts_by_its_fields_kind() {
        let e = reference().encoding;
        assert_eq!(parts(&e, "genre", "Ambient; Dub"), s(&["Ambient", "Dub"]));
        assert_eq!(parts(&e, "genre", "Jazz/Rock/Folk, World, & Country"), s(&["Jazz", "Rock", "Folk, World, & Country"]), "kept whole inside");
        assert_eq!(parts(&e, "genre", "Drum & Bass"), s(&["Drum & Bass"]), "\"&\" separates no genres");
        assert_eq!(parts(&e, "artist", "Bonobo; Andreya Triana"), s(&["Bonobo", "Andreya Triana"]));
        assert_eq!(parts(&e, "albumartist", "AC/DC / Lamb"), s(&["AC/DC", "Lamb"]), "a slash inside a name is the name");
        assert_eq!(parts(&e, "artists", "Simon & Garfunkel"), s(&["Simon & Garfunkel"]), "a credit's phrase stays");
        assert_eq!(parts(&e, "title", " Love, Love/Love "), s(&["Love, Love/Love"]), "other fields trimmed");
        assert_eq!(parts(&e, "genre", " ; "), Vec::<String>::new(), "none empty");
        // Before the aliases and the ID3v1 names: the parts as written.
        let r = Rules { genre_aliases: vec![Alias { from: s(&["Hip-Hop"]), to: "Hip Hop".into() }], ..reference() };
        assert_eq!(parts(&r.encoding, "genre", "Hip-Hop; (17)"), s(&["Hip-Hop", "(17)"]));
        assert_eq!(r.values("genre", &s(&["Hip-Hop; (17)"])), s(&["Hip Hop", "Rock"]), "the values: named");
        // The values are the parts, named and once: the same split.
        for (field, value) in [("genre", "House; house/Techno"), ("artist", "Moodymann / Andrés; Theo Parrish"), ("mood", " Calm ")] {
            let named: Vec<String> = dedupe(parts(&e, field, value));
            assert_eq!(reference().values(field, &s(&[value])), named, "{field}: {value}");
        }
    }

    /// CRED.24 (p19)-(p22)'s rule (their rows in credits/tests.rs): never guessed where neither the ids nor the line say a list.
    #[test]
    fn a_bare_slash_is_split_only_where_the_ids_or_the_line_say_a_list() {
        let two = s(&["mb:a", "mb:b"]);
        assert_eq!(listed_apart(&s(&["AC/DC/Lamb"]), &two, "AC/DC/Lamb"), s(&["AC/DC/Lamb"]), "three parts, two ids, the line itself");
        assert_eq!(listed_apart(&s(&["AC/DC"]), &[], "AC/DC"), s(&["AC/DC"]), "no ids, the line itself: one name");
        assert_eq!(listed_apart(&s(&["KEYAH/BLU"]), &two[..1], "Joy Orbison"), s(&["KEYAH/BLU"]), "a line not led by its first part");
        assert_eq!(listed_apart(&s(&["A / B"]), &two, "A & B"), s(&["A", "B"]), "spaces around the slash: trimmed");
        assert_eq!(listed_apart(&s(&["Swindle/JME"]), &[], "swindle "), s(&["Swindle", "JME"]), "the line's case and spaces folded");
        assert_eq!(listed_apart(&s(&["Cos/Mes"]), &[], "cos / mes"), s(&["Cos/Mes"]), "a spaced line is the same name: whole");
    }
}
