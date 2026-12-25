//! The one store of words (decision 0097, the owner 2026-11-02: "We need a North Star"): each record's genres, styles,
//! moods and tags, and a track's own where they differ, each word with the sources that say it. Every reader reads
//! this: crate conditions, the filter and 0095's reasons (a track's facts), search, the word crates, similarity, a
//! record's rows.
//!
//! - **Layers.** By hand wins for its kind (0089's fields, with Reset); then the files' tags; then AudioMuse (styles,
//!   and moods: mood is AudioMuse's alone); then the services (MusicBrainz, Discogs, Last.fm, Bandcamp, the household's
//!   tags), weighted, a word below the floor left out.
//! - **Record and track.** A word of the files is the record's where half its tracks have it, AudioMuse's where its
//!   average score over the heard tracks reaches [`RISE`] (a mood: half those heard); else the tracks that have it own it.
//!   A track reads its record's words and its own; its mood is its own measure where it was heard.
//! - **Kind by the word (GEN, decision 0097 amended 2026-11-20).** Every word from every source is sorted alike, never by
//!   the field or the service it came from: an ID3v1 number named first, the genre aliases next; a word of the 26
//!   (`shared/genres.json`) is a genre, named as the list names it; one a caller (Discogs' genres and styles, MusicBrainz's
//!   genres, a file's GENRE) names is a style; any other a tag. Digits alone are no word, and so is a word only a file's
//!   STYLE uses that no caller knows (GEN-DESIGN §8). Mood is AudioMuse's and the hand's alone. A service's stored word is
//!   split by that service's rule as it is read (GEN.4).
//! - **Links** (GEN-DESIGN §5). After the merge, a record's genres and each track's are its genre words and the genre of each
//!   style linked to exactly one (`shared/genres.json`'s links; a blend, linked to several, gives none: GEN.64), by one
//!   function, `with_links`: never shown, naming no source, never held to the services' three; a hand genre list final. A track's start from its record's genre words, not its record's
//!   link-given genres, so a track's own hand style list gives its genres alone (OQ-GEN-15).
//! - **One spelling.** A word's key folds case, spaces and hyphens, and an "and" or "n" between two words as "&"
//!   (`super::key`, 0.18.5); a kind's aliases name the word it is; its shown spelling is the 26's name, the alias's, else
//!   the most written with a capital, else the most written capitalised (`genres::spelling`, 0.18.5).

use std::collections::{HashMap, HashSet};

use cratarr_rules::genres::{self, Genres};
use serde::Serialize;

/// A track's own words where they differ from its record's (GEN.25), by kind: a list sets them, null goes back to the record's.
/// `PUT /api/track/{source}/{id}/words` reads this shape, each kind checked by its name to say which is wrong, and answers the
/// track's own words after it (SCENARIOS-S3 T2). The page's TrackWords; not [`TrackWords`], a record's track that differs.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(transparent)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "TrackWords"))]
#[cfg_attr(test, ts(export))]
pub struct TrackOwnWords(pub std::collections::BTreeMap<Kind, Option<Vec<String>>>);

/// The kinds, in the order every answer gives them.
pub const KINDS: [Kind; 4] = [Kind::Genre, Kind::Style, Kind::Mood, Kind::Tag];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "WordKind"))]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Genre,
    Style,
    Mood,
    Tag,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Genre => "genre",
            Kind::Style => "style",
            Kind::Mood => "mood",
            Kind::Tag => "tag",
        }
    }

    pub fn of(name: &str) -> Option<Self> {
        KINDS.into_iter().find(|k| k.name() == name)
    }

    /// The most words a record keeps of it from the services (0.9.7: the strongest only; the files', AudioMuse's and
    /// the hand's are always kept).
    fn most(self) -> usize {
        match self {
            Kind::Genre | Kind::Mood => 3,
            Kind::Style | Kind::Tag => 5,
        }
    }
}

/// Who says a word, strongest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "WordSource"))]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Hand,
    Files,
    Audiomuse,
    Household,
    Musicbrainz,
    Discogs,
    Lastfm,
    /// A record's Bandcamp page's tags (GEN.59): last as a serialisation order, not a rank.
    Bandcamp,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Hand => "hand",
            Source::Files => "files",
            Source::Audiomuse => "audiomuse",
            Source::Household => "household",
            Source::Musicbrainz => "musicbrainz",
            Source::Discogs => "discogs",
            Source::Lastfm => "lastfm",
            Source::Bandcamp => "bandcamp",
        }
    }

    pub fn of(name: &str) -> Option<Self> {
        Some(match name {
            "hand" => Source::Hand,
            "files" => Source::Files,
            "audiomuse" => Source::Audiomuse,
            "household" => Source::Household,
            "musicbrainz" => Source::Musicbrainz,
            "discogs" => Source::Discogs,
            "lastfm" => Source::Lastfm,
            "bandcamp" => Source::Bandcamp,
            _ => return None,
        })
    }

    /// How far a service's word is trusted: the household's as the files'; the curated services' genres and styles alike,
    /// MusicBrainz's and Discogs' (the owner, 2026-11-21, "Curated equal, tags lower", GEN.66); the crowd's free tags lower:
    /// Last.fm's, Bandcamp's (OQ-GEN-23: no rank of its own) and MusicBrainz's tags.
    fn trust(self, raw_kind: &str) -> f32 {
        match (self, raw_kind) {
            (Source::Hand | Source::Files | Source::Audiomuse | Source::Household, _) => 1.0,
            (Source::Musicbrainz, "tag") => 0.5,
            (Source::Musicbrainz, _) => 0.9,
            (Source::Discogs, _) => 0.9,
            (Source::Lastfm | Source::Bandcamp, _) => 0.5,
        }
    }

    /// How the source writes several words in one value (GEN-DESIGN §4's second layer): each service's shipped rule; what
    /// people type (the hand, the household's tags) one word. A file's fields come split by its library's rules as read.
    fn rule(self) -> &'static [&'static str] {
        match self {
            Source::Discogs => genres::rules::DISCOGS,
            Source::Musicbrainz => genres::rules::MUSICBRAINZ,
            Source::Lastfm => genres::rules::LASTFM,
            Source::Bandcamp => genres::rules::BANDCAMP,
            Source::Audiomuse => genres::rules::AUDIOMUSE,
            Source::Hand | Source::Household | Source::Files => genres::rules::TYPED,
        }
    }

    /// Whether the source, calling a word `raw_kind`, names it a genre or a style (GEN-DESIGN §3: a caller): Discogs, its genres
    /// and styles; MusicBrainz, its genres. A file's GENRE is the third caller ([`TrackIn::genre`]).
    fn calls(self, raw_kind: &str) -> bool {
        matches!((self, raw_kind), (Source::Discogs, "genre" | "style") | (Source::Musicbrainz, "genre"))
    }
}

/// A service's stored word as its words (GEN.4): the one split by the service's own rule, the owner's exceptions first.
fn said_words(s: &Said) -> Vec<String> {
    genres::split(&s.word, &genres::rules::separators(s.source.rule()), &[])
}

/// A typed word as its words (GEN.1 (d), OQ-GEN-24): the owner's exceptions, and no split.
fn typed_words(w: &str) -> Vec<String> {
    genres::split(w, &genres::rules::separators(genres::rules::TYPED), &[])
}

/// Where a word was read, for its sort: a file's STYLE alone can hold a non-word (GEN-DESIGN §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Style,
    Other,
}

/// A service's word below this merged weight is left out (0.9.7's floor).
pub const FLOOR: f32 = 0.15;

/// Two merged weights this close are one: equally weighted words, which a cap keeps together (GEN.66).
const TIED: f32 = 1e-6;

/// One track as read: its files' tags (Genre, STYLE, MOOD, Grouping) and what AudioMuse heard (its styles, and the
/// moods it stands out on); its words set by hand (0.15's track Edit), by kind.
#[derive(Debug, Clone, Default)]
pub struct TrackIn {
    pub id: String,
    pub genre: Vec<String>,
    pub style: Vec<String>,
    pub mood: Vec<String>,
    pub tag: Vec<String>,
    pub heard: bool,
    /// AudioMuse's top styles of it, each with its score (GEN.26).
    pub heard_styles: Vec<(String, f32)>,
    pub heard_moods: Vec<String>,
    pub hand: HashMap<Kind, Vec<String>>,
}

/// A service's word for a record (an artist's already shared out to each of their records).
#[derive(Debug, Clone)]
pub struct Said {
    pub source: Source,
    pub word: String,
    /// What the service called it: genre, style, mood or tag.
    pub raw_kind: String,
    /// The service's own strength, 0 to 1.
    pub weight: f32,
}

/// One record as read: its tracks, the services' words, its words set by hand by kind.
#[derive(Debug, Clone, Default)]
pub struct RecordIn {
    pub id: String,
    pub tracks: Vec<TrackIn>,
    pub said: Vec<Said>,
    pub hand: HashMap<Kind, Vec<String>>,
}

//// What the whole library says, for sorting a word into its kind and naming it (GEN-DESIGN §1–§3, §8): the 26 and their words,
/// the words a caller names a genre or a style, the words any source but a file's STYLE uses, and each kind's aliases (a key to
/// the word it is).
#[derive(Debug, Clone)]
pub struct Library {
    /// The 26 and their words (`shared/genres.json`).
    genres: &'static Genres,
    /// Every word a caller names (Discogs' genres and styles, MusicBrainz's genres, a file's GENRE), by its key as named: the
    /// library's style vocabulary, the genres among it aside. Worked out from the stored words: no fixed list (§3).
    called: HashSet<String>,
    /// Every word a source other than a file's STYLE uses, by its key as named: a STYLE word none of them uses, and no caller
    /// knows, is no word (§8, §13 C1).
    used: HashSet<String>,
    aliases: HashMap<Kind, HashMap<String, String>>,
    /// Each word's one spelling across the library: the most written (rule 4, one spelling everywhere).
    spellings: HashMap<String, String>,
    /// The sources switched off for a kind (the Catalogue sheet, 0.15): their words leave it, kept to come back.
    off: HashMap<Kind, HashSet<Source>>,
    /// AudioMuse's threshold ([`RISE`]).
    rise: f32,
}

impl Default for Library {
    fn default() -> Self {
        Self { genres: genres::shipped(), called: HashSet::new(), used: HashSet::new(), aliases: HashMap::new(), spellings: HashMap::new(), off: HashMap::new(), rise: RISE }
    }
}

/// AudioMuse's threshold (GEN.27–GEN.29): a word AudioMuse hears rises to the record where its average score over the record's
/// heard tracks reaches it. Until the rehearsal on production's copy sets it (GEN.29), the scenarios' 0.25.
pub const RISE: f32 = 0.25;

/// The scenarios' fixture map (SCENARIOS-GEN, "The fixture map": `server/rules/tests/genres-fixture.json`): GEN's tests read
/// it, never the shipped links, so an edit of the owner's map changes no scenario.
#[cfg(test)]
pub(crate) const FIXTURE: &str = include_str!("../../../../../rules/tests/genres-fixture.json");

/// [`FIXTURE`], read once.
#[cfg(test)]
pub(crate) fn fixture() -> &'static Genres {
    static MAP: std::sync::OnceLock<Genres> = std::sync::OnceLock::new();
    MAP.get_or_init(|| Genres::from_json(FIXTURE).unwrap_or_else(|e| panic!("genres-fixture.json: {e}")))
}

/// A record's or a track's hand lists as an Edit makes them (GEN.25): each `None` where that row is left as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Routed {
    pub genres: Option<Vec<String>>,
    pub styles: Option<Vec<String>>,
}

/// The hand's genre and style rows as an Edit sends them (`genres`, `styles`; none: not sent), against the rows shown at that
/// moment (`shown_genres`, `shown_styles`): the lists to keep by hand (GEN.25; GEN-DESIGN §13, C6, OQ-GEN-16, C12, R9).
/// - Each typed word is the owner's exceptions' words ("RnB/Swing": R&B and New Jack Swing), never split.
/// - Routed by the word: a word of the 26 is the genre row's, any other the style row's, whichever row it was typed into; a
///   word routed out of the row it was typed into edits its own row as that row is shown, never a list of that word alone.
/// - Only an edited row becomes a hand list: one that gains or loses a word of its own kind. A row sent as shown is none.
pub fn route(shown_genres: &[String], shown_styles: &[String], genres: Option<&[String]>, styles: Option<&[String]>) -> Routed {
    let list = genres::shipped();
    let is_genre = |w: &String| list.genre_of(w).is_some();
    let typed = |sent: Option<&[String]>| -> Option<Vec<String>> { sent.map(|s| s.iter().flat_map(|w| typed_words(w)).collect()) };
    let (genres, styles) = (typed(genres), typed(styles));
    // Each row: its own words as sent (else as shown), and the words of its kind typed into the other row.
    let into_genres: Vec<String> = styles.iter().flatten().filter(|&w| is_genre(w)).cloned().collect();
    let into_styles: Vec<String> = genres.iter().flatten().filter(|&w| !is_genre(w)).cloned().collect();
    let row = |shown: &[String], sent: &Option<Vec<String>>, own: &dyn Fn(&String) -> bool, routed: Vec<String>| -> Option<Vec<String>> {
        let kept: Vec<String> = match sent {
            Some(s) => s.iter().filter(|&w| own(w)).cloned().collect(),
            None => shown.to_vec(),
        };
        let edited = !routed.is_empty() || !same(&kept, shown);
        edited.then(|| once(kept.into_iter().chain(routed)))
    };
    let not_genre = |w: &String| !is_genre(w);
    Routed { genres: row(shown_genres, &genres, &is_genre, into_genres), styles: row(shown_styles, &styles, &not_genre, into_styles) }
}

/// Whether two lists hold the same words, by their keys, whatever their order.
fn same(a: &[String], b: &[String]) -> bool {
    let keys = |l: &[String]| l.iter().map(|w| super::key(w)).collect::<HashSet<_>>();
    keys(a) == keys(b)
}

/// Each word once, by its key, in order.
fn once(words: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    words.filter(|w| seen.insert(super::key(w))).collect()
}

impl Library {
    /// From every record's inputs and each kind's aliases (the word, and the spellings that are it).
    /// The records one after another, none kept: what every one of them holds is every file's words again.
    pub fn of<R: std::borrow::Borrow<RecordIn>>(records: impl IntoIterator<Item = R>, aliases: &HashMap<Kind, Vec<(String, Vec<String>)>>) -> Self {
        let aliases = aliases
            .iter()
            .map(|(kind, list)| {
                let by: HashMap<String, String> = list.iter().flat_map(|(to, from)| from.iter().chain(std::iter::once(to)).map(move |f| (super::key(f), to.clone()))).collect();
                (*kind, by)
            })
            .collect();
        let mut lib = Self { aliases, ..Self::default() };
        // Who calls each word what, and who uses it, every word named first (an ID3v1 number, a genre alias).
        let (mut called, mut used) = (HashSet::new(), HashSet::new());
        // Each word's spellings across the library, the most written shown everywhere.
        let mut written: HashMap<String, HashMap<String, usize>> = HashMap::new();
        for r in records {
            let r = r.borrow();
            for t in &r.tracks {
                for w in &t.genre {
                    called.insert(lib.named_key(w));
                }
                let heard = t.heard_styles.iter().map(|(w, _)| w);
                let hand = t.hand.values().flatten();
                for w in t.genre.iter().chain(&t.mood).chain(&t.tag).chain(heard).chain(&t.heard_moods).chain(hand) {
                    used.insert(lib.named_key(w));
                }
            }
            for s in &r.said {
                for w in said_words(s) {
                    let k = lib.named_key(&w);
                    if s.source.calls(&s.raw_kind) {
                        called.insert(k.clone());
                    }
                    used.insert(k);
                }
            }
            for w in r.hand.values().flatten() {
                used.insert(lib.named_key(w));
            }
            let tracks = r.tracks.iter().flat_map(|t| t.genre.iter().chain(&t.style).chain(&t.mood).chain(&t.tag).chain(t.heard_styles.iter().map(|(w, _)| w)).chain(&t.heard_moods)).cloned();
            for w in tracks.chain(r.said.iter().flat_map(said_words)) {
                *written.entry(super::key(&w)).or_default().entry(w.trim().to_string()).or_default() += 1;
            }
        }
        (lib.called, lib.used) = (called, used);
        // One with a capital first, else the most written capitalised (0.18.5: AudioMuse's lowercase labels, `genres::spelling`).
        lib.spellings = written.into_iter().filter_map(|(k, s)| genres::spelling(s.iter().map(|(w, n)| (w.as_str(), *n))).map(|w| (k, w))).collect();
        lib
    }

    /// The sources switched off for each kind (never the hand: what is set by hand is always the record's).
    pub fn with_off(mut self, off: HashMap<Kind, HashSet<Source>>) -> Self {
        self.off = off.into_iter().map(|(k, mut s)| {
            s.remove(&Source::Hand);
            (k, s)
        }).collect();
        self
    }

    /// AudioMuse's threshold ([`RISE`] unless set: the scenarios pass theirs).
    pub fn with_rise(mut self, rise: f32) -> Self {
        self.rise = rise;
        self
    }

    /// The genres, their words and their links as another list has them (the shipped one, `shared/genres.json`, unless set:
    /// the scenarios pass their fixture map, and an edit of the map is another list).
    pub fn with_genres(mut self, genres: &'static Genres) -> Self {
        self.genres = genres;
        self
    }

    /// Whether a source's words are out of a kind.
    fn is_off(&self, kind: Kind, source: Source) -> bool {
        self.off.get(&kind).is_some_and(|o| o.contains(&source))
    }

    /// A word as it is named before its sort (GEN-DESIGN §13 C10, OQ-GEN-9): an ID3v1 genre number by its name ("26": Ambient),
    /// then a genre alias's word ("Electronica": Electronic; "dnb": Drum & Bass).
    fn named_first(&self, word: &str) -> String {
        let word = cratarr_domain::list_values::id3v1_genre(word).map_or_else(|| word.trim().to_string(), str::to_string);
        match self.aliases.get(&Kind::Genre).and_then(|a| a.get(&super::key(&word))) {
            Some(to) => to.clone(),
            None => word,
        }
    }

    /// [`Library::named_first`]'s key.
    fn named_key(&self, word: &str) -> String {
        super::key(&self.named_first(word))
    }

    /// A word's kind by the word (GEN-DESIGN §1–§3, §8), and the word as named: a genre where it is one of the 26 or one of
    /// their words; no word where it is digits alone, or read from a file's STYLE (`field`) with no caller knowing it and no
    /// other source using it; a style where a caller names it; else a tag. Never a mood: mood is AudioMuse's.
    fn sort(&self, word: &str, field: Field) -> Option<(Kind, String)> {
        let named = self.named_first(word);
        let k = super::key(&named);
        if k.is_empty() {
            return None;
        }
        if let Some(genre) = self.genres.genre_of_key(&k) {
            return Some((Kind::Genre, genre.to_string()));
        }
        if k.chars().all(|c| c.is_ascii_digit() || c == ' ') {
            return None;
        }
        if self.called.contains(&k) {
            return Some((Kind::Style, named));
        }
        if field == Field::Style && !self.used.contains(&k) {
            return None;
        }
        Some((Kind::Tag, named))
    }

    /// A word's key in its kind: a genre's by the 26 (one of their words: the genre), else an alias's word's.
    fn key(&self, kind: Kind, word: &str) -> String {
        let k = super::key(word);
        let k = match self.aliases.get(&kind).and_then(|a| a.get(&k)) {
            Some(to) => super::key(to),
            None => k,
        };
        match self.genres.genre_of_key(&k).filter(|_| kind == Kind::Genre) {
            Some(genre) => super::key(genre),
            None => k,
        }
    }

    /// The spelling a genre's name or an alias names, if one does.
    fn named(&self, kind: Kind, key: &str) -> Option<&str> {
        if kind == Kind::Genre
            && let Some(genre) = self.genres.genre_of_key(key)
        {
            return Some(genre);
        }
        self.aliases.get(&kind)?.get(key).map(String::as_str)
    }
}

// A word as answered: its one spelling and who says it, strongest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct Word {
    pub word: String,
    pub sources: Vec<Source>,
}

/// A kind's words, strongest first; `hand`: set by hand (exactly the hand's list).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct KindWords {
    pub kind: Kind,
    pub hand: bool,
    #[cfg_attr(any(test, feature = "test-utils"), ts(inline))]
    pub words: Vec<Word>,
}

/// A track whose words differ from its record's: its kinds that differ, each whole.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "TrackDiffering"))]
pub struct TrackWords {
    pub id: String,
    pub kinds: Vec<KindWords>,
}

/// A record's words (the album view's `words`): its kinds that have any, in `KINDS`' order, and its tracks that differ.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "RecordWords"))]
pub struct Words {
    pub kinds: Vec<KindWords>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(inline))]
    pub tracks: Vec<TrackWords>,
}

impl Words {
    /// A track's words of a kind as its readers take them: its own where it differs, else its record's.
    pub fn of_track(&self, track: &str, kind: Kind) -> &[Word] {
        let own = self.tracks.iter().find(|t| t.id == track).and_then(|t| t.kinds.iter().find(|k| k.kind == kind));
        own.or_else(|| self.kinds.iter().find(|k| k.kind == kind)).map_or(&[], |k| k.words.as_slice())
    }
}

/// A word on its way: its spellings as written, its weight, its sources, whether it is kept whatever its weight, and
/// AudioMuse's score of it on a track (GEN.26).
#[derive(Debug, Default)]
struct Heard {
    spellings: HashMap<String, usize>,
    weight: f32,
    sources: Vec<Source>,
    firm: bool,
    score: f32,
}

impl Heard {
    fn add(&mut self, word: &str, source: Source, weight: f32, firm: bool) {
        *self.spellings.entry(word.trim().to_string()).or_default() += 1;
        self.weight += weight;
        self.firm |= firm;
        if !self.sources.contains(&source) {
            self.sources.push(source);
        }
    }
}

/// Words being gathered, by kind and key, in the order first heard.
#[derive(Debug, Default)]
struct Gathered {
    order: Vec<(Kind, String)>,
    by: HashMap<(Kind, String), Heard>,
}

impl Gathered {
    fn add(&mut self, lib: &Library, kind: Kind, word: &str, source: Source, weight: f32, firm: bool) {
        if lib.is_off(kind, source) {
            return;
        }
        let key = lib.key(kind, word);
        if key.is_empty() {
            return;
        }
        let at = (kind, key);
        if !self.by.contains_key(&at) {
            self.order.push(at.clone());
        }
        self.by.entry(at).or_default().add(word, source, weight, firm);
    }

    /// A word AudioMuse heard on a track, with its score: firm, its score kept for the record's average (GEN.26–GEN.28).
    fn heard(&mut self, lib: &Library, kind: Kind, word: &str, score: f32) {
        self.add(lib, kind, word, Source::Audiomuse, 1.0, true);
        if let Some(h) = self.by.get_mut(&(kind, lib.key(kind, word))) {
            h.score = h.score.max(score);
        }
    }

    /// A kind's words kept: the firm ones, then the services' strongest above the floor, up to the kind's most; a word weighed
    /// as the last one kept is kept too, so a cap never cuts one of equally weighted words by its spelling (GEN.66).
    fn words(&self, lib: &Library, kind: Kind) -> Vec<(String, Word, f32)> {
        let mut out: Vec<(String, Word, f32, bool)> = self
            .order
            .iter()
            .filter(|(k, _)| *k == kind)
            .filter_map(|at| {
                let h = &self.by[at];
                let weight = h.weight.min(1.0);
                (h.firm || weight >= FLOOR).then(|| {
                    let mut sources = h.sources.clone();
                    sources.sort();
                    (at.1.clone(), Word { word: shown(lib, kind, &at.1, &h.spellings), sources }, weight, h.firm)
                })
            })
            .collect();
        out.sort_by(|a, b| b.3.cmp(&a.3).then(b.2.total_cmp(&a.2)).then_with(|| a.1.word.cmp(&b.1.word)));
        let mut services = 0;
        let mut last = f32::INFINITY;
        out.retain(|(_, _, weight, firm)| {
            *firm || {
                services += 1;
                let kept = services <= kind.most() || (weight - last).abs() < TIED;
                if kept {
                    last = *weight;
                }
                kept
            }
        });
        out.into_iter().map(|(k, w, x, _)| (k, w, x)).collect()
    }
}

/// A word's one spelling: its alias's word, else the library's most written, else this record's (the first such in
/// order of their names).
fn shown(lib: &Library, kind: Kind, key: &str, spellings: &HashMap<String, usize>) -> String {
    if let Some(named) = lib.named(kind, key).or_else(|| lib.spellings.get(key).map(String::as_str)) {
        return named.to_string();
    }
    genres::spelling(spellings.iter().map(|(w, n)| (w.as_str(), *n))).unwrap_or_else(|| key.to_string())
}

/// A track's words of the files and AudioMuse, by kind and key, with their sources: what it says itself. Each word of its
/// files' four fields and of AudioMuse's styles sorted by the word (GEN.10), never by its field; a non-word left out.
fn own_words(lib: &Library, t: &TrackIn) -> Gathered {
    let mut g = Gathered::default();
    for (field, words) in [(Field::Other, &t.genre), (Field::Style, &t.style), (Field::Other, &t.tag), (Field::Other, &t.mood)] {
        for w in words {
            if let Some((kind, named)) = lib.sort(w, field) {
                g.add(lib, kind, &named, Source::Files, 1.0, true);
            }
        }
    }
    if t.heard {
        for (w, score) in &t.heard_styles {
            if let Some((kind, named)) = lib.sort(w, Field::Other) {
                g.heard(lib, kind, &named, *score);
            }
        }
        for w in &t.heard_moods {
            g.add(lib, Kind::Mood, w, Source::Audiomuse, 1.0, true);
        }
    }
    g
}

/// A hand's list as a kind's words: each once, in its order, folded and named.
fn by_hand(lib: &Library, kind: Kind, list: &[String]) -> KindWords {
    let mut seen = HashSet::new();
    let words = list
        .iter()
        .filter_map(|w| {
            let key = lib.key(kind, w);
            (!key.is_empty() && seen.insert(key.clone())).then(|| Word { word: lib.named(kind, &key).or_else(|| lib.spellings.get(&key).map(String::as_str)).map_or_else(|| w.trim().to_string(), str::to_string), sources: vec![Source::Hand] })
        })
        .collect();
    KindWords { kind, hand: true, words }
}

/// A kind's genres from its genre words and its style words (GEN-DESIGN §5, GEN.22): the one link function, for a record and for
/// each of its tracks alike, after the merge. A hand genre list is final: the links add nothing to it (GEN.23, GEN.51). Else its
/// genre words, then the genre of each style linked to exactly one, in the styles' order, each genre once (one its genre words
/// hold adds nothing). A style linked to several genres, a blend, gives none (the owner, 2026-11-21, "Blends give none",
/// GEN.64), though the map keeps its links. Never held to the services' three (R7), and naming no source and no style (C7 (c),
/// GEN.48).
fn with_links(lib: &Library, genres: KindWords, styles: &[Word]) -> KindWords {
    if genres.hand {
        return genres;
    }
    let mut have: HashSet<String> = genres.words.iter().map(|w| lib.key(Kind::Genre, &w.word)).collect();
    let mut words = genres.words;
    for genre in styles.iter().filter_map(|s| match lib.genres.genres_of(&s.word) {
        [one] => Some(one),
        _ => None,
    }) {
        if have.insert(lib.key(Kind::Genre, genre)) {
            words.push(Word { word: genre.clone(), sources: Vec::new() });
        }
    }
    KindWords { kind: Kind::Genre, hand: false, words }
}

/// A record's words from its inputs (decision 0097): the store's one merge, then the links (GEN-DESIGN §5).
pub fn record(lib: &Library, r: &RecordIn) -> Words {
    let own: Vec<Gathered> = r.tracks.iter().map(|t| own_words(lib, t)).collect();
    let tracks = r.tracks.len();
    let heard = r.tracks.iter().filter(|t| t.heard).count();
    // The files' and AudioMuse's words that are the record's: the files' on half its tracks; AudioMuse's where its average score
    // over the heard tracks reaches the threshold (GEN.27, GEN.28: a heard track without it counts 0, an unheard one not at all),
    // a mood on half those heard.
    let mut on: HashMap<(Kind, String), (usize, usize, f32)> = HashMap::new();
    for g in &own {
        for (at, h) in &g.by {
            let e = on.entry(at.clone()).or_default();
            if h.sources.contains(&Source::Files) {
                e.0 += 1;
            }
            if h.sources.contains(&Source::Audiomuse) {
                e.1 += 1;
                e.2 += h.score;
            }
        }
    }
    let half = |n: usize, of: usize| of > 0 && n * 2 >= of;
    let rises = |kind: Kind, n: usize, scores: f32| match kind {
        Kind::Mood => half(n, heard),
        _ => heard > 0 && scores / heard as f32 >= lib.rise,
    };
    let mut gathered = Gathered::default();
    // AudioMuse's genre and style words wait for the others' (FINDINGS-SF, Q-SF-c); its moods and tags go in as before.
    let mut heard_words: Vec<(Kind, String)> = Vec::new();
    for g in &own {
        for at in &g.order {
            let (files, heard_by, scores) = on[at];
            let h = &g.by[at];
            for (source, by) in [(Source::Files, half(files, tracks)), (Source::Audiomuse, rises(at.0, heard_by, scores))] {
                if by && h.sources.contains(&source) {
                    for spelling in h.spellings.keys() {
                        if source == Source::Audiomuse && matches!(at.0, Kind::Genre | Kind::Style) {
                            heard_words.push((at.0, spelling.clone()));
                        } else {
                            gathered.add(lib, at.0, spelling, source, 1.0, true);
                        }
                    }
                }
            }
        }
    }
    // The services' words, each split by its service's rule as it is read (GEN.4), then sorted by the word: never a mood.
    for s in &r.said {
        let weight = s.weight.clamp(0.0, 1.0) * s.source.trust(&s.raw_kind);
        for w in said_words(s) {
            if let Some((kind, named)) = lib.sort(&w, Field::Other) {
                gathered.add(lib, kind, &named, s.source, weight, false);
            }
        }
    }
    // AudioMuse's genres and styles count only for a record no other source gives any genre, a genre word or a style's link, the
    // hand's included (FINDINGS-SF §5, Q-SF-c: its guesses are near-flat rankings, not confidences).
    let listed = |kind: Kind| -> Vec<Word> {
        match r.hand.get(&kind) {
            Some(list) => by_hand(lib, kind, list).words,
            None => gathered.words(lib, kind).into_iter().map(|(_, w, _)| w).collect(),
        }
    };
    let none_else = with_links(lib, KindWords { kind: Kind::Genre, hand: false, words: listed(Kind::Genre) }, &listed(Kind::Style)).words.is_empty();
    if none_else {
        for (kind, spelling) in &heard_words {
            gathered.add(lib, *kind, spelling, Source::Audiomuse, 1.0, true);
        }
    }
    let mut by_kind: HashMap<Kind, KindWords> = KINDS
        .into_iter()
        .map(|kind| match r.hand.get(&kind) {
            Some(list) => (kind, by_hand(lib, kind, list)),
            None => (kind, KindWords { kind, hand: false, words: gathered.words(lib, kind).into_iter().map(|(_, w, _)| w).collect() }),
        })
        .collect();
    let keyed = |kind: Kind, words: &[Word]| -> Vec<(String, Word)> { words.iter().map(|w| (lib.key(kind, &w.word), w.clone())).collect() };
    // The links, after the merge (GEN-DESIGN §5): the record's genres are its genre words and its styles' links. Its genre words
    // before them are where each track's genres start (OQ-GEN-15): a track's own styles give its links.
    let genre_words = by_kind.remove(&Kind::Genre).unwrap_or(KindWords { kind: Kind::Genre, hand: false, words: Vec::new() });
    let record_genre_words = keyed(Kind::Genre, &genre_words.words);
    let genres = with_links(lib, genre_words, &by_kind[&Kind::Style].words);
    by_kind.insert(Kind::Genre, genres);
    let mut kinds = Vec::new();
    let mut kept: HashMap<Kind, Vec<(String, Word)>> = HashMap::new();
    for kind in KINDS {
        let Some(k) = by_kind.remove(&kind) else { continue };
        kept.insert(kind, keyed(kind, &k.words));
        if !k.words.is_empty() || k.hand {
            kinds.push(k);
        }
    }
    let record_of = |kind: Kind| -> &[(String, Word)] { kept.get(&kind).map(Vec::as_slice).unwrap_or_default() };
    let mut out_tracks = Vec::new();
    for (t, g) in r.tracks.iter().zip(&own) {
        // A kind as the track reads it, from its record's words of it (`record_words`): none where its record's hand list covers
        // it, so it reads the record's.
        let read = |kind: Kind, record_words: &[(String, Word)]| -> Option<KindWords> {
            if let Some(list) = t.hand.get(&kind) {
                Some(by_hand(lib, kind, list))
            } else if r.hand.contains_key(&kind) {
                None
            } else if kind == Kind::Mood && t.heard {
                // A heard track's mood is its own measure.
                let mine = g.words(lib, Kind::Mood);
                Some(KindWords { kind, hand: false, words: mine.into_iter().map(|(_, w, _)| Word { word: w.word, sources: vec![Source::Audiomuse] }).collect() })
            } else {
                // Its record's, and its own besides.
                let mut words: Vec<Word> = record_words.iter().map(|(_, w)| w.clone()).collect();
                let have: HashSet<&str> = record_words.iter().map(|(k, _)| k.as_str()).collect();
                for (key, w, _) in g.words(lib, kind) {
                    // AudioMuse's alone, where another source gives its record a genre: not the track's either (Q-SF-c).
                    let gated = !none_else && matches!(kind, Kind::Genre | Kind::Style) && w.sources.iter().all(|s| *s == Source::Audiomuse);
                    if !have.contains(key.as_str()) && !gated {
                        words.push(w);
                    }
                }
                Some(KindWords { kind, hand: false, words })
            }
        };
        let mut reads: HashMap<Kind, Option<KindWords>> = [Kind::Style, Kind::Mood, Kind::Tag].into_iter().map(|kind| (kind, read(kind, record_of(kind)))).collect();
        // Its genres: its genre words (its record's before the links, and its own) and the links of the styles it reads.
        let genres = read(Kind::Genre, &record_genre_words).map(|k| {
            let styles: Vec<Word> = match &reads[&Kind::Style] {
                Some(own) => own.words.clone(),
                None => record_of(Kind::Style).iter().map(|(_, w)| w.clone()).collect(),
            };
            with_links(lib, k, &styles)
        });
        reads.insert(Kind::Genre, genres);
        let mut differ = Vec::new();
        for kind in KINDS {
            let record_words = record_of(kind);
            let Some(words) = reads.remove(&kind).flatten() else { continue };
            let same = !words.hand && {
                let mine: Vec<String> = words.words.iter().map(|w| lib.key(kind, &w.word)).collect();
                let theirs: Vec<&str> = record_words.iter().map(|(k, _)| k.as_str()).collect();
                mine.len() == theirs.len() && mine.iter().all(|k| theirs.contains(&k.as_str()))
            };
            if !same {
                differ.push(words);
            }
        }
        if !differ.is_empty() {
            out_tracks.push(TrackWords { id: t.id.clone(), kinds: differ });
        }
    }
    Words { kinds, tracks: out_tracks }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> TrackIn {
        TrackIn { id: id.into(), ..TrackIn::default() }
    }

    /// A link-given genre's sources: none (C7 (c), the owner: a link-given genre shows no source).
    const LINKED: &[Source] = &[];

    /// A library of these records, read under the scenarios' fixture map ([`fixture`]): no test reads the shipped links.
    fn of(records: &[RecordIn], aliases: &HashMap<Kind, Vec<(String, Vec<String>)>>) -> Library {
        Library::of(records, aliases).with_genres(fixture())
    }

    fn said(source: Source, word: &str, raw_kind: &str, weight: f32) -> Said {
        Said { source, word: word.into(), raw_kind: raw_kind.into(), weight }
    }

    fn kind<'a>(w: &'a Words, kind: Kind) -> Vec<(&'a str, &'a [Source])> {
        w.kinds.iter().find(|k| k.kind == kind).map(|k| k.words.iter().map(|w| (w.word.as_str(), w.sources.as_slice())).collect()).unwrap_or_default()
    }

    #[test]
    fn a_files_mood_word_is_read_again_and_mood_is_audiomuses() {
        // The owner's "melancholic" crates of whole albums: a MOOD tag is a genre, a style or a tag, never a mood.
        let mut a = track("a");
        a.mood = vec!["Techno".into(), "religious".into(), "melancholic".into()];
        a.heard = true;
        a.heard_moods = vec!["sad".into()];
        let r = RecordIn { id: "r".into(), tracks: vec![a], said: vec![said(Source::Discogs, "Religious", "style", 1.0), said(Source::Lastfm, "dark", "mood", 1.0)], ..RecordIn::default() };
        // Another record's file genre names Techno: a caller's word, so a style everywhere (GEN.9).
        let mut b = track("b");
        b.genre = vec!["techno".into()];
        let other = RecordIn { id: "o".into(), tracks: vec![b], ..RecordIn::default() };
        let lib = of(&[r.clone(), other], &HashMap::new());
        let w = record(&lib, &r);
        // GEN's sort, by design: "religious" is the genre Religious, whoever says it; Techno a style, whose link gives Dance (the
        // fixture map), naming no source (C7 (c)).
        assert_eq!(kind(&w, Kind::Genre), [("Religious", &[Source::Files, Source::Discogs][..]), ("Dance", LINKED)], "one of the 26, named as the list names it");
        assert_eq!(kind(&w, Kind::Style), [("Techno", &[Source::Files][..])], "one spelling, the library's");
        assert_eq!(kind(&w, Kind::Mood), [("Sad", &[Source::Audiomuse][..])], "mood measured only");
        let tags: Vec<&str> = kind(&w, Kind::Tag).into_iter().map(|(w, _)| w).collect();
        assert_eq!(tags, ["Melancholic", "Dark"], "the files' word kept, the service's above the floor");
        assert!(w.tracks.is_empty(), "one track: nothing differs");
    }

    /// 0.18.5 (the owner 2026-12-02, Supreme Beings Of Leisure's header: Drum & Bass and Drum n Bass, chillout and electro in
    /// lowercase): one style by the key, "n" and "and" as "&"; AudioMuse's lowercase words capitalised, a capital spelling any
    /// source writes first.
    #[test]
    fn drum_and_bass_is_one_style_and_lowercase_words_are_capitalised() {
        let mut ts: Vec<TrackIn> = (0..2).map(|i| track(&format!("t{i}"))).collect();
        for t in &mut ts {
            t.genre = vec!["Drum & Bass".into()];
            t.heard = true;
            t.heard_styles = vec![("chillout".into(), 0.9), ("electronica".into(), 0.9)];
            t.heard_moods = vec!["happy".into()];
        }
        let r = RecordIn { id: "r".into(), tracks: ts, said: vec![said(Source::Discogs, "Drum n Bass", "style", 1.0), said(Source::Discogs, "Electronica", "style", 1.0)], ..RecordIn::default() };
        let lib = of(std::slice::from_ref(&r), &HashMap::new());
        let w = record(&lib, &r);
        let styles: Vec<&str> = kind(&w, Kind::Style).into_iter().map(|(w, _)| w).collect();
        assert_eq!(styles.iter().filter(|s| super::super::key(s) == "drum bass").count(), 1, "one Drum & Bass: {styles:?}");
        assert!(styles.contains(&"Drum & Bass"), "the most written: {styles:?}");
        // AudioMuse's "chillout", no caller naming it, is a tag (GEN's sort); capitalised all the same.
        let tags: Vec<&str> = kind(&w, Kind::Tag).into_iter().map(|(w, _)| w).collect();
        assert!(tags.contains(&"Chillout"), "AudioMuse's alone, capitalised: {tags:?}");
        assert!(styles.contains(&"Electronica"), "Discogs' capital spelling over AudioMuse's more written lowercase: {styles:?}");
        let moods: Vec<&str> = kind(&w, Kind::Mood).into_iter().map(|(w, _)| w).collect();
        assert_eq!(moods, ["Happy"]);
    }

    #[test]
    fn a_word_of_half_the_tracks_is_the_records_and_a_few_tracks_own_theirs() {
        let mut ts: Vec<TrackIn> = (0..4).map(|i| track(&format!("t{i}"))).collect();
        for t in &mut ts {
            t.genre = vec!["Dub".into()];
            t.heard = true;
            t.heard_moods = vec!["relaxed".into()];
        }
        ts[0].genre.push("Hip-Hop".into());
        ts[3].heard_moods = vec!["aggressive".into()];
        let r = RecordIn { id: "r".into(), tracks: ts, ..RecordIn::default() };
        let lib = of(std::slice::from_ref(&r), &HashMap::new());
        let w = record(&lib, &r);
        // GEN's sort, by design: Dub, a file's GENRE and none of the 26, is a style. Changed by design (GEN.64): Dub links to two
        // (Electronic, Reggae by the fixture map), a blend, so the record has no genre.
        assert_eq!(kind(&w, Kind::Style), [("Dub", &[Source::Files][..])], "Dub on every track: the record's");
        assert!(kind(&w, Kind::Genre).is_empty(), "Dub, a blend, gives none; Hip-Hop is one track's");
        assert_eq!(kind(&w, Kind::Mood), [("Relaxed", &[Source::Audiomuse][..])]);
        let t0: Vec<&str> = w.of_track("t0", Kind::Genre).iter().map(|w| w.word.as_str()).collect();
        assert_eq!(t0, ["Hip Hop"], "its own, one of the 26, named as the list names it, alone");
        let t3: Vec<&str> = w.of_track("t3", Kind::Mood).iter().map(|w| w.word.as_str()).collect();
        assert_eq!(t3, ["Aggressive"], "a heard track's mood is its own measure");
        let t1: Vec<&str> = w.of_track("t1", Kind::Genre).iter().map(|w| w.word.as_str()).collect();
        assert!(t1.is_empty(), "a track like its record reads its record's: none");
        assert_eq!(w.tracks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t0", "t3"]);
    }

    #[test]
    fn a_source_switched_off_leaves_its_kind_and_the_hand_never_does() {
        // The Catalogue sheet (0.15): Last.fm off for tags, AudioMuse off for moods; the hand on whatever is asked.
        let mut a = track("a");
        a.heard = true;
        a.heard_moods = vec!["sad".into()];
        a.tag = vec!["night".into()];
        let r = RecordIn { id: "r".into(), tracks: vec![a], said: vec![said(Source::Lastfm, "driving", "tag", 1.0)], ..RecordIn::default() };
        let off = HashMap::from([(Kind::Tag, HashSet::from([Source::Lastfm])), (Kind::Mood, HashSet::from([Source::Audiomuse, Source::Hand]))]);
        let lib = of(std::slice::from_ref(&r), &HashMap::new()).with_off(off);
        let w = record(&lib, &r);
        assert_eq!(kind(&w, Kind::Tag), [("Night", &[Source::Files][..])], "Last.fm's tag out, the files' kept");
        assert!(kind(&w, Kind::Mood).is_empty(), "AudioMuse's mood out");
        let mut by_hand = r.clone();
        by_hand.hand.insert(Kind::Mood, vec!["calm".into()]);
        assert_eq!(kind(&record(&lib, &by_hand), Kind::Mood), [("calm", &[Source::Hand][..])], "the hand is never off");
    }

    #[test]
    fn the_hand_wins_its_kind_and_one_spelling_is_shown() {
        let mut a = track("a");
        a.genre = vec!["hip hop".into(), "Hip-Hop".into()];
        let mut r = RecordIn { id: "r".into(), tracks: vec![a], said: vec![said(Source::Musicbrainz, "HIP HOP", "genre", 1.0)], ..RecordIn::default() };
        let aliases = HashMap::from([(Kind::Genre, vec![("Hip Hop".to_string(), vec!["rap".to_string()])])]);
        let lib = of(std::slice::from_ref(&r), &aliases);
        let w = record(&lib, &r);
        assert_eq!(kind(&w, Kind::Genre), [("Hip Hop", &[Source::Files, Source::Musicbrainz][..])], "folded into the alias's word");
        r.hand.insert(Kind::Genre, vec!["Rap".into(), "Soul".into()]);
        r.hand.insert(Kind::Mood, vec!["calm".into()]);
        let w = record(&lib, &r);
        let genre = w.kinds.iter().find(|k| k.kind == Kind::Genre).unwrap();
        assert!(genre.hand);
        assert_eq!(genre.words.iter().map(|w| w.word.as_str()).collect::<Vec<_>>(), ["Hip Hop", "Soul"], "rap is Hip Hop");
        assert_eq!(kind(&w, Kind::Mood), [("calm", &[Source::Hand][..])], "the hand may set a mood");
    }

    #[test]
    fn the_shared_record_reads_as_every_reader_must_see_it() {
        // Decision 0097's one reader test (shared/words.json): the page's tests read the same expectations.
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../../../../../shared/words.json")).unwrap();
        let list = |v: &serde_json::Value| -> Vec<String> { v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default() };
        let r = &fixture["record"];
        let tracks = r["tracks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| TrackIn {
                id: t["id"].as_str().unwrap().into(),
                genre: list(&t["genre"]),
                style: list(&t["style"]),
                mood: list(&t["mood"]),
                tag: list(&t["tag"]),
                heard: t["heard"].as_bool().unwrap_or(false),
                // AudioMuse's styles with their scores (GEN.26): `[name, score]`.
                heard_styles: t["heard_styles"].as_array().map(|a| a.iter().map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_f64().unwrap() as f32)).collect()).unwrap_or_default(),
                heard_moods: list(&t["heard_moods"]),
                hand: HashMap::new(),
            })
            .collect();
        let said = r["said"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| Said { source: Source::of(s["source"].as_str().unwrap()).unwrap(), word: s["word"].as_str().unwrap().into(), raw_kind: s["raw_kind"].as_str().unwrap().into(), weight: s["weight"].as_f64().unwrap() as f32 })
            .collect();
        let hand = r["hand"].as_object().unwrap().iter().map(|(k, v)| (Kind::of(k).unwrap(), list(v))).collect();
        let record_in = RecordIn { id: r["id"].as_str().unwrap().into(), tracks, said, hand };
        // The rest of the library: its files' genres, each kind's aliases.
        let mut elsewhere = track("elsewhere");
        elsewhere.genre = list(&fixture["library"]["genres"]);
        let other = RecordIn { id: "elsewhere".into(), tracks: vec![elsewhere], ..RecordIn::default() };
        let aliases = fixture["library"]["aliases"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (Kind::of(k).unwrap(), v.as_array().unwrap().iter().map(|a| (a["to"].as_str().unwrap().to_string(), list(&a["from"]))).collect()))
            .collect();
        // Its genres file: the scenarios' fixture map, whose links give Dub's and Dub Techno's genres.
        assert_eq!(fixture["library"]["genres_file"], "server/rules/tests/genres-fixture.json");
        let lib = of(&[record_in.clone(), other], &aliases);
        let words = record(&lib, &record_in);
        assert_eq!(serde_json::to_value(&words).unwrap(), fixture["expect"]["words"]);
        // Each word's crate: the tracks whose words of its kind hold it.
        for (id, want) in fixture["expect"]["crates"].as_object().unwrap() {
            let (kind, word) = id.split_once(':').unwrap();
            let kind = Kind::of(kind).unwrap();
            let held: Vec<String> = record_in.tracks.iter().filter(|t| words.of_track(&t.id, kind).iter().any(|w| super::super::key(&w.word) == super::super::key(word))).map(|t| t.id.clone()).collect();
            assert_eq!(held, list(want), "{id}");
        }
    }

    #[test]
    fn a_passing_service_word_stays_out_and_the_services_keep_their_strongest() {
        let mut said_: Vec<Said> = (0..9).map(|i| said(Source::Lastfm, &format!("tag {i}"), "tag", 0.9 - i as f32 * 0.05)).collect();
        said_.push(said(Source::Lastfm, "jazzy", "tag", 0.2));
        let r = RecordIn { id: "r".into(), tracks: vec![track("a")], said: said_, ..RecordIn::default() };
        let lib = of(std::slice::from_ref(&r), &HashMap::new());
        let words = record(&lib, &r);
        let tags: Vec<&str> = kind(&words, Kind::Tag).into_iter().map(|(w, _)| w).collect();
        assert_eq!(tags, ["Tag 0", "Tag 1", "Tag 2", "Tag 3", "Tag 4"]);
    }

    // ---- GEN steps 2–5 (SCENARIOS-GEN): the sort, the links, the hand, AudioMuse's weight, Bandcamp's words; every test read under
    // the scenarios' fixture map (`of`).

    fn tracks(n: usize) -> Vec<TrackIn> {
        (1..=n).map(|i| track(&format!("t{i}"))).collect()
    }

    fn rec(id: &str, tracks: Vec<TrackIn>, said: Vec<Said>) -> RecordIn {
        RecordIn { id: id.into(), tracks, said, ..RecordIn::default() }
    }

    fn strings(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    /// A kind's words of a record, each by its key ("Deep House": "deep house").
    fn keys(w: &Words, k: Kind) -> Vec<String> {
        kind(w, k).into_iter().map(|(w, _)| super::super::key(w)).collect()
    }

    /// A track's words of a kind as its readers take them, each by its key.
    fn keys_of(w: &Words, track: &str, k: Kind) -> Vec<String> {
        w.of_track(track, k).iter().map(|x| super::super::key(&x.word)).collect()
    }

    /// Whether a word (by its key) is shown in a kind anywhere in a record's answer: the record's or any track's.
    fn shows(w: &Words, k: Kind, word: &str) -> bool {
        w.kinds.iter().chain(w.tracks.iter().flat_map(|t| t.kinds.iter())).filter(|x| x.kind == k).flat_map(|x| x.words.iter()).any(|x| super::super::key(&x.word) == super::super::key(word))
    }

    fn shown_anywhere(w: &Words, word: &str) -> bool {
        KINDS.into_iter().any(|k| shows(w, k, word))
    }

    /// GEN.4: the services' stored words split as they are read, each by its service's rule, the owner's exceptions first; the
    /// stored rows as they were.
    #[test]
    fn stored_service_words_split_as_they_are_read() {
        // Funk Stack (al-114): Discogs' master as the harvest stores it. Signal Path (al-115): MusicBrainz's group's.
        let funk = rec("al-114", vec![track("t1")], vec![said(Source::Discogs, "Funk / Soul", "genre", 1.0), said(Source::Discogs, "RnB/Swing", "style", 1.0), said(Source::Discogs, "Cut-up/DJ", "style", 1.0)]);
        let signal = rec("al-115", vec![track("t1")], vec![said(Source::Musicbrainz, "deep house", "genre", 1.0), said(Source::Musicbrainz, "r&b/hip-hop", "tag", 0.67)]);
        let lib = of(&[funk.clone(), signal.clone()], &HashMap::new());
        let w = record(&lib, &funk);
        // The services' three, Discogs' 0.9 each (GEN.66); after the merge, the links: New Jack Swing's R&B once, naming no source.
        // Changed by design (GEN.64): Turntablism, a blend (Hip Hop and Electronic), gives neither.
        assert_eq!(kind(&w, Kind::Genre), [("Funk", &[Source::Discogs][..]), ("R&B", &[Source::Discogs][..]), ("Soul", &[Source::Discogs][..])]);
        assert_eq!(kind(&w, Kind::Style), [("New Jack Swing", &[Source::Discogs][..]), ("Turntablism", &[Source::Discogs][..])]);
        let s = record(&lib, &signal);
        assert_eq!(kind(&s, Kind::Style), [("Deep House", &[Source::Musicbrainz][..])]);
        assert_eq!(
            kind(&s, Kind::Genre),
            [("Hip Hop", &[Source::Musicbrainz][..]), ("R&B", &[Source::Musicbrainz][..]), ("Dance", LINKED)],
            "MusicBrainz's \"/\": 0.67 × 0.5, above the floor; Dance by deep house's link"
        );
        // Never: a compound, or a word an exception's form holds, as one word anywhere; a stored row rewritten.
        for (r, w) in [(&funk, &w), (&signal, &s)] {
            for whole in ["Funk / Soul", "RnB/Swing", "Cut-up/DJ", "r&b/hip-hop", "Swing", "DJ", "Cut-up"] {
                assert!(!shown_anywhere(w, whole), "{}: {whole}", r.id);
            }
        }
        assert_eq!((funk.said[0].word.as_str(), signal.said[1].word.as_str()), ("Funk / Soul", "r&b/hip-hop"), "the stored words as stored");
    }

    /// GEN.9: a caller's word (Discogs', MusicBrainz's genres, a file's GENRE) is a style everywhere, and only while one says it;
    /// a Last.fm or MusicBrainz tag, AudioMuse and the hand make no style for anyone.
    #[test]
    fn a_callers_word_is_a_style_everywhere_and_only_while_one_says_it() {
        let a = rec("a", vec![track("t1")], vec![said(Source::Discogs, "Deep House", "style", 1.0), said(Source::Discogs, "Dub", "style", 1.0)]);
        let b = rec("b", vec![track("t1")], vec![said(Source::Musicbrainz, "hauntology", "genre", 1.0)]);
        let mut c = rec("c", tracks(1), Vec::new());
        c.tracks[0].genre = strings(&["Female Vocalists"]);
        let d = rec(
            "d",
            vec![track("t1")],
            vec![
                said(Source::Lastfm, "deep house", "tag", 0.9),
                said(Source::Lastfm, "hauntology", "tag", 0.6),
                said(Source::Lastfm, "female vocalists", "tag", 0.5),
                said(Source::Lastfm, "seen live", "tag", 0.5),
                said(Source::Lastfm, "melancholic", "tag", 0.4),
                said(Source::Musicbrainz, "dub", "tag", 0.4),
            ],
        );
        // Others' words no caller says: a Last.fm tag, a MusicBrainz tag, AudioMuse's, the hand's.
        let mut e = rec("e", tracks(1), vec![said(Source::Lastfm, "chillwave", "tag", 1.0), said(Source::Musicbrainz, "witch house", "tag", 1.0)]);
        e.tracks[0].heard = true;
        e.tracks[0].heard_styles = vec![("glitch hop".into(), 0.9)];
        e.hand.insert(Kind::Style, strings(&["Wonky"]));
        let f = rec("f", vec![track("t1")], ["chillwave", "witch house", "glitch hop", "wonky"].iter().map(|t| said(Source::Lastfm, t, "tag", 1.0)).collect());
        let all = [a.clone(), b.clone(), c.clone(), d.clone(), e.clone(), f.clone()];
        let lib = of(&all, &HashMap::new());
        let w = record(&lib, &d);
        assert_eq!(keys(&w, Kind::Style), ["deep house", "hauntology", "female vocalists", "dub"]);
        assert_eq!(keys(&w, Kind::Tag), ["seen live", "melancholic"]);
        // Changed by design (GEN.64): dub, a blend (Electronic and Reggae), gives none.
        assert_eq!(kind(&w, Kind::Genre), [("Dance", LINKED)], "only a link's: deep house's");
        assert_eq!(keys(&record(&lib, &f), Kind::Tag), ["chillwave", "glitch hop", "witch house", "wonky"], "no style made for others");
        assert!(keys(&record(&lib, &f), Kind::Style).is_empty());
        // B gone, nobody calls "hauntology" any more: a tag at the next build. Nothing stored changes.
        let lib = of(&[a, c, d.clone(), e, f], &HashMap::new());
        let w = record(&lib, &d);
        assert!(keys(&w, Kind::Tag).contains(&"hauntology".to_string()) && !keys(&w, Kind::Style).contains(&"hauntology".to_string()));
        assert_eq!(keys(&w, Kind::Genre), ["dance"], "its styles' links as before");
        assert_eq!(d.said.len(), 6);
    }

    /// GEN.10: STYLE, Grouping, MOOD and AudioMuse sorted by the word.
    #[test]
    fn every_sorted_source_sorts_by_the_word() {
        let elsewhere = rec("x", tracks(1), vec![said(Source::Discogs, "Deep House", "style", 1.0), said(Source::Discogs, "Techno", "style", 1.0), said(Source::Discogs, "House", "style", 1.0)]);
        let mut chill = rec("y", tracks(1), Vec::new());
        chill.tracks[0].genre = strings(&["Chillout"]);
        let mut lantern = rec("al-101", tracks(2), Vec::new());
        let t1 = &mut lantern.tracks[0];
        t1.style = strings(&["Jazz", "Deep House"]);
        t1.tag = strings(&["Deep House", "Jazz", "night drive"]);
        t1.mood = strings(&["Techno", "religious", "melancholic"]);
        t1.heard = true;
        t1.heard_styles = vec![("electronic".into(), 0.608), ("house".into(), 0.561), ("indie".into(), 0.540), ("chillout".into(), 0.512), ("hip-hop".into(), 0.497)];
        lantern.tracks[1].heard = true;
        lantern.tracks[1].heard_styles = vec![("80s".into(), 0.5)];
        let lib = of(&[elsewhere, chill, lantern.clone()], &HashMap::new()).with_rise(0.25);
        let w = record(&lib, &lantern);
        // AudioMuse's genres and styles (Electronic, House, chillout, Hip Hop) are none of it: its files give it Jazz (FINDINGS-SF,
        // Q-SF-c); its tags (indie, 80s) sort as before. The bare record below sorts them.
        let table = [
            ("t1", "Jazz", Some(Kind::Genre)),
            ("t1", "Deep House", Some(Kind::Style)),
            ("t1", "night drive", Some(Kind::Tag)),
            ("t1", "Techno", Some(Kind::Style)),
            ("t1", "Religious", Some(Kind::Genre)),
            ("t1", "melancholic", Some(Kind::Tag)),
            ("t1", "Electronic", None),
            ("t1", "House", None),
            ("t1", "indie", Some(Kind::Tag)),
            ("t1", "chillout", None),
            ("t1", "Hip Hop", None),
            ("t2", "80s", Some(Kind::Tag)),
        ];
        for (t, word, want) in table {
            for k in KINDS {
                assert_eq!(keys_of(&w, t, k).contains(&super::super::key(word)), Some(k) == want, "{t}: {word} as {}", k.name());
            }
        }
        // A record no other source gives a genre: AudioMuse's words sorted by the word, as GEN.10 sorts them.
        let mut bare = rec("al-102", tracks(1), Vec::new());
        bare.tracks[0].heard = true;
        bare.tracks[0].heard_styles = vec![("electronic".into(), 0.608), ("house".into(), 0.561), ("chillout".into(), 0.512)];
        let lib = of(&[rec("x2", tracks(1), vec![said(Source::Discogs, "House", "style", 1.0)]), rec("y2", tracks(1), Vec::new()), bare.clone()], &HashMap::new()).with_rise(0.25);
        let w = record(&lib, &bare);
        let has = |k: Kind, word: &str| keys(&w, k).contains(&word.to_string());
        assert!(has(Kind::Genre, "electronic") && has(Kind::Style, "house") && has(Kind::Tag, "chillout"), "a genre, a caller's style, a tag: {w:?}");
        // Never a mood but AudioMuse's (it heard none here).
        assert!(kind(&w, Kind::Mood).is_empty() && w.tracks.iter().all(|t| t.kinds.iter().all(|k| k.kind != Kind::Mood || k.words.is_empty())));
    }

    /// GEN.11: Discogs and MusicBrainz sort by the word, not by their own kind.
    #[test]
    fn services_words_sort_by_the_word() {
        let a116 = rec("al-116", tracks(1), vec![said(Source::Discogs, "Stage & Screen", "genre", 1.0), said(Source::Discogs, "Non-Music", "genre", 1.0), said(Source::Discogs, "Brass & Military", "genre", 1.0), said(Source::Discogs, "Score", "style", 1.0)]);
        let a117 = rec("al-117", tracks(1), vec![said(Source::Discogs, "Electronic", "genre", 1.0), said(Source::Discogs, "Ambient", "style", 1.0), said(Source::Discogs, "Experimental", "style", 1.0)]);
        let a118 = rec("al-118", tracks(1), vec![said(Source::Musicbrainz, "edm", "genre", 1.0), said(Source::Musicbrainz, "deep house", "genre", 0.5), said(Source::Musicbrainz, "dance", "tag", 0.75)]);
        let lib = of(&[a116.clone(), a117.clone(), a118.clone()], &HashMap::new());
        let w = record(&lib, &a116);
        let mut styles = keys(&w, Kind::Style);
        styles.sort();
        assert_eq!(styles, ["brass military", "non music", "score", "stage screen"]);
        let mut genres = kind(&w, Kind::Genre);
        genres.sort();
        assert_eq!(genres, [("Soundtrack", LINKED), ("Spoken Word", LINKED)], "by their links: Stage & Screen's and Score's, Non-Music's; Brass & Military none");
        let w = record(&lib, &a117);
        let mut genres = keys(&w, Kind::Genre);
        genres.sort();
        assert_eq!(genres, ["ambient", "electronic", "experimental"], "a Discogs style of the 26 is a genre");
        assert!(keys(&w, Kind::Style).is_empty());
        let w = record(&lib, &a118);
        assert_eq!(kind(&w, Kind::Genre), [("Dance", &[Source::Musicbrainz][..])], "one word from the genre \"edm\" and the tag \"dance\"");
        assert_eq!(keys(&w, Kind::Style), ["deep house"]);
    }

    /// GEN.12: an ID3v1 number is named first, in every field; a non-word (digits alone, or a word only a file's STYLE uses that
    /// no caller knows) is no word; a STYLE word another source uses is sorted by the word.
    #[test]
    fn a_non_word_is_no_word_and_its_raw_value_stays() {
        let callers = rec("c", tracks(1), vec![said(Source::Discogs, "Classical", "genre", 1.0), said(Source::Discogs, "Sonata", "style", 1.0), said(Source::Discogs, "House", "style", 1.0), said(Source::Discogs, "Techno", "style", 1.0)]);
        let mut brahms = rec("al-106", tracks(3), Vec::new());
        for t in &mut brahms.tracks {
            t.genre = strings(&["Classical"]);
        }
        brahms.tracks[0].style = strings(&["Sonata", "op. 100 \"Thun\""]);
        brahms.tracks[1].style = strings(&["Sonata", "op. 108"]);
        brahms.tracks[2].style = strings(&["F-A-E Sonata"]);
        let mut silent = rec("al-107", tracks(2), Vec::new());
        for t in &mut silent.tracks {
            t.genre = strings(&["Jazz", "Fusion"]);
        }
        silent.tracks[0].style = strings(&["In a Silent Way"]);
        silent.tracks[1].style = strings(&["It's About That Time"]);
        let mut tapes = rec("al-119", tracks(1), Vec::new());
        tapes.tracks[0].style = strings(&["26", "35", "2001"]);
        tapes.tracks[0].tag = strings(&["1999"]);
        tapes.tracks[0].mood = strings(&["18"]);
        let mut indie = rec("indie", tracks(2), Vec::new());
        indie.tracks[0].style = strings(&["indie"]);
        indie.tracks[1].heard = true;
        indie.tracks[1].heard_styles = vec![("indie".into(), 0.6)];
        let mut numbers = rec("numbers", tracks(1), Vec::new());
        numbers.tracks[0].genre = strings(&["17", "(17)", "13"]);
        // A Last.fm tag no caller says, which a file's STYLE elsewhere holds too: STYLE is no caller, so a tag.
        let lastfm = rec("lastfm", tracks(1), vec![said(Source::Lastfm, "Chamber", "tag", 1.0)]);
        let mut chamber = rec("chamber", tracks(1), Vec::new());
        chamber.tracks[0].style = strings(&["Chamber"]);
        let all = [callers, brahms.clone(), silent.clone(), tapes.clone(), indie.clone(), numbers.clone(), lastfm.clone(), chamber];
        let lib = of(&all, &HashMap::new());
        let w = record(&lib, &tapes);
        assert_eq!(
            (keys(&w, Kind::Genre), keys(&w, Kind::Style), keys(&w, Kind::Tag)),
            (strings(&["ambient", "dance"]), strings(&["house", "techno"]), Vec::new()),
            "26 Ambient, 35 House, 18 Techno; Dance by House's and Techno's links"
        );
        let w = record(&lib, &numbers);
        assert_eq!(kind(&w, Kind::Genre), [("Pop", &[Source::Files][..]), ("Rock", &[Source::Files][..])], "17 and (17) Rock, 13 Pop");
        let w = record(&lib, &brahms);
        assert_eq!((keys(&w, Kind::Genre), keys(&w, Kind::Style)), (strings(&["classical"]), strings(&["sonata"])));
        let w = record(&lib, &silent);
        assert_eq!((keys(&w, Kind::Genre), keys(&w, Kind::Style)), (strings(&["jazz"]), strings(&["fusion"])));
        let w = record(&lib, &indie);
        assert!(keys_of(&w, "t1", Kind::Tag).contains(&"indie".to_string()) && !shows(&w, Kind::Style, "indie"), "AudioMuse uses it too: sorted by the word, a tag");
        assert!(shows(&record(&lib, &lastfm), Kind::Tag, "Chamber") && !shows(&record(&lib, &lastfm), Kind::Style, "Chamber"), "a non-word makes no style");
        // Never: a non-word in any kind, a number shown as digits.
        for (r, words) in [
            (&brahms, &["op. 100 \"Thun\"", "op. 108", "F-A-E Sonata"][..]),
            (&silent, &["In a Silent Way", "It's About That Time"][..]),
            (&tapes, &["26", "35", "2001", "1999", "18"][..]),
            (&numbers, &["17", "13"][..]),
        ] {
            let w = record(&lib, r);
            for word in words {
                assert!(!shown_anywhere(&w, word), "{}: {word}", r.id);
            }
        }
        assert_eq!(tapes.tracks[0].style, ["26", "35", "2001"], "the raw values are the file's, as read");
    }

    /// GEN.13: a word only a file's STYLE uses is a style while a caller says it, and no word before and after.
    #[test]
    fn a_non_word_is_a_style_while_a_caller_says_it() {
        let mut held = rec("held", tracks(1), Vec::new());
        held.tracks[0].style = strings(&["Chamber"]);
        let mut arrival = rec("arrival", tracks(1), Vec::new());
        arrival.tracks[0].genre = strings(&["Chamber"]);
        let alone = || of(std::slice::from_ref(&held), &HashMap::new());
        assert!(!shown_anywhere(&record(&alone(), &held), "Chamber"), "no caller: no word");
        let with = of(&[held.clone(), arrival], &HashMap::new());
        assert_eq!(keys(&record(&with, &held), Kind::Style), ["chamber"], "while the arrival's GENRE says it");
        assert!(!shown_anywhere(&record(&alone(), &held), "Chamber"), "the arrival gone: no word again");
    }

    /// GEN.14 (OQ-GEN-9): a genre alias renames, then its word is sorted; one outside the 26 makes no genre.
    #[test]
    fn a_genre_alias_makes_no_genre_outside_the_26() {
        let aliases = HashMap::from([(Kind::Genre, vec![("Electronic".to_string(), strings(&["Electronica", "Electronic Music"])), ("Drum & Bass".to_string(), strings(&["dnb", "Drum n Bass"]))])]);
        let mut r = rec("r", tracks(1), Vec::new());
        r.tracks[0].genre = strings(&["Electronica", "DnB"]);
        let lib = of(std::slice::from_ref(&r), &aliases);
        let w = record(&lib, &r);
        assert_eq!(kind(&w, Kind::Genre), [("Electronic", &[Source::Files][..])]);
        assert_eq!(kind(&w, Kind::Style), [("Drum & Bass", &[Source::Files][..])], "renamed, then sorted: a file's GENRE names it, so a style");
        assert!(!shown_anywhere(&w, "DnB") && !shows(&w, Kind::Genre, "Drum & Bass"));
    }

    // ---- Set 3: the links at record and track (GEN.16–GEN.22), never shown, after the merge, one function per level.

    /// A record of `n` tracks, each with these files' genres.
    fn on_every(id: &str, n: usize, genre: &[&str]) -> RecordIn {
        let mut r = rec(id, tracks(n), Vec::new());
        for t in &mut r.tracks {
            t.genre = strings(genre);
        }
        r
    }

    /// Lantern Rooms (al-101): 10 tracks, all heard; t1–t5 GENRE Electronic and Deep House, t6–t10 Electronic.
    fn lantern_rooms() -> RecordIn {
        let mut r = on_every("al-101", 10, &["Electronic"]);
        for (i, t) in r.tracks.iter_mut().enumerate() {
            t.heard = true;
            if i < 5 {
                t.genre.push("Deep House".into());
            }
        }
        r
    }

    /// Night Shift (al-102): 10 tracks of Electronic; t3 and t7 Deep House too.
    fn night_shift() -> RecordIn {
        let mut r = on_every("al-102", 10, &["Electronic"]);
        for i in [2, 6] {
            r.tracks[i].genre.push("Deep House".into());
        }
        r
    }

    /// Pale Dock (al-110): five Discogs styles, each 1.0. (Samba dropped by design, 2026-11-21 14:31: six tied styles would
    /// all be kept; the cut moved to Shore Line.)
    fn pale_dock() -> RecordIn {
        rec("al-110", tracks(4), ["Abstract", "Deep House", "Dub", "Electro", "Glitch"].iter().map(|w| said(Source::Discogs, w, "style", 1.0)).collect())
    }

    /// Shore Line (al-137): six Discogs styles at 1.0; Last.fm's tag "samba" at 1.0, a style since Discogs names it for another
    /// record of the library (`elsewhere`).
    fn shore_line() -> (RecordIn, RecordIn) {
        let mut said_: Vec<Said> = ["Abstract", "Deep House", "Dub", "Electro", "Glitch", "Techno"].iter().map(|w| said(Source::Discogs, w, "style", 1.0)).collect();
        said_.push(said(Source::Lastfm, "samba", "tag", 1.0));
        (rec("al-137", tracks(4), said_), rec("elsewhere", tracks(1), vec![said(Source::Discogs, "Samba", "style", 1.0)]))
    }

    /// al-116 (GEN.11): Discogs' three genres outside the 26, and Score.
    fn al_116() -> RecordIn {
        rec("al-116", tracks(1), vec![said(Source::Discogs, "Stage & Screen", "genre", 1.0), said(Source::Discogs, "Non-Music", "genre", 1.0), said(Source::Discogs, "Brass & Military", "genre", 1.0), said(Source::Discogs, "Score", "style", 1.0)])
    }

    /// The fixture map as an edit of its links makes it (GEN.21, GEN.51): a list of its own.
    fn map(edit: impl FnOnce(&mut Vec<serde_json::Value>)) -> &'static Genres {
        let mut v: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        edit(v["links"].as_array_mut().unwrap());
        Box::leak(Box::new(Genres::from_json(&v.to_string()).unwrap()))
    }

    /// A library of these records read under a map.
    fn under(records: &[RecordIn], genres: &'static Genres) -> Library {
        Library::of(records, &HashMap::new()).with_genres(genres)
    }

    /// Whether a record's genres, at the record and every track, name a style anywhere in their JSON (a link shown).
    fn names_a_style(w: &Words, style: &str) -> bool {
        let genres: Vec<&KindWords> = w.kinds.iter().chain(w.tracks.iter().flat_map(|t| t.kinds.iter())).filter(|k| k.kind == Kind::Genre).collect();
        serde_json::to_string(&genres).unwrap().to_lowercase().contains(&style.to_lowercase())
    }

    /// GEN.16: Deep House on half the tracks gives the record Dance, after the merge; every track reads it, down.
    #[test]
    fn half_the_tracks_style_gives_the_record_its_links() {
        let lantern = lantern_rooms();
        let lib = of(std::slice::from_ref(&lantern), &HashMap::new());
        let w = record(&lib, &lantern);
        assert_eq!(kind(&w, Kind::Genre), [("Electronic", &[Source::Files][..]), ("Dance", LINKED)], "Dance by the link, naming no source");
        assert_eq!(kind(&w, Kind::Style), [("Deep House", &[Source::Files][..])]);
        assert!(w.tracks.is_empty(), "no track differs");
        for t in &lantern.tracks {
            assert_eq!((keys_of(&w, &t.id, Kind::Genre), keys_of(&w, &t.id, Kind::Style)), (strings(&["electronic", "dance"]), strings(&["deep house"])), "{}", t.id);
        }
        // Never: Deep House in a genre row; Dance shown with Deep House as its reason.
        assert!(!shows(&w, Kind::Genre, "Deep House") && !names_a_style(&w, "Deep House"));
    }

    /// GEN.17: a track's own Deep House gives that track Dance; never the record, from two tracks of ten.
    #[test]
    fn a_tracks_own_style_gives_that_track_its_links() {
        let night = night_shift();
        let lib = of(std::slice::from_ref(&night), &HashMap::new());
        let w = record(&lib, &night);
        assert_eq!(kind(&w, Kind::Genre), [("Electronic", &[Source::Files][..])], "never Dance from two tracks of ten");
        assert!(kind(&w, Kind::Style).is_empty());
        for t in &night.tracks {
            let own = t.id == "t3" || t.id == "t7";
            let (genres, styles) = if own { (strings(&["electronic", "dance"]), strings(&["deep house"])) } else { (strings(&["electronic"]), Vec::new()) };
            assert_eq!((keys_of(&w, &t.id, Kind::Genre), keys_of(&w, &t.id, Kind::Style)), (genres, styles), "{}", t.id);
        }
        assert_eq!(w.tracks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t3", "t7"], "the others read the record's");
        assert!(!names_a_style(&w, "Deep House"));
    }

    /// GEN.18 (R7), changed by design (GEN.64, the owner, 2026-11-21: "Blends give none"; and GEN.66's ties): a style linked to
    /// several genres gives none, at the record or any track, and stays a style; single-genre styles' genres are a union after
    /// the merge, any number, never held to the services' three; a cap keeps every word tied at its edge.
    #[test]
    fn single_genre_styles_give_any_number_and_a_multi_genre_style_none() {
        let saturday = on_every("al-103", 8, &["Jazz-Funk"]);
        let moss = on_every("al-105", 8, &["Acid Jazz"]);
        let lib = of(&[saturday.clone(), moss.clone()], &HashMap::new());
        let w = record(&lib, &saturday);
        assert!(kind(&w, Kind::Genre).is_empty() && !w.tracks.iter().any(|t| t.kinds.iter().any(|k| k.kind == Kind::Genre)), "Jazz-Funk links to two: none");
        assert_eq!(kind(&w, Kind::Style), [("Jazz-Funk", &[Source::Files][..])]);
        let w = record(&lib, &moss);
        assert!(kind(&w, Kind::Genre).is_empty() && !w.tracks.iter().any(|t| t.kinds.iter().any(|k| k.kind == Kind::Genre)), "Acid Jazz links to five: none");
        assert_eq!(kind(&w, Kind::Style), [("Acid Jazz", &[Source::Files][..])]);
        // Wide Shelf: Discogs' four genres tie at 0.9 at the cap's edge, all kept (GEN.66); then its four single-genre styles'
        // genres, in the styles' order: eight, never held to the services' three (R7).
        let said_ = ["Rock", "Pop", "Blues", "Latin"].iter().map(|g| said(Source::Discogs, g, "genre", 1.0)).chain(["Deep House", "Swing", "Score", "Sonata"].iter().map(|st| said(Source::Discogs, st, "style", 1.0))).collect();
        let r = rec("wide-shelf", tracks(1), said_);
        let lib = of(std::slice::from_ref(&r), &HashMap::new());
        assert_eq!(keys(&record(&lib, &r), Kind::Genre), ["blues", "latin", "pop", "rock", "dance", "soundtrack", "classical", "jazz"]);
    }

    /// GEN.19: an unlinked style gives nothing, and no genre is guessed from a style's name; Discogs' three fixed.
    #[test]
    fn a_style_without_a_link_gives_no_genre() {
        let grey = on_every("al-104", 6, &["Hauntology"]);
        let a116 = al_116();
        let mut named = rec("named", tracks(2), vec![said(Source::Discogs, "Dub & Reggae", "style", 1.0), said(Source::Discogs, "Ambient Dub", "style", 1.0)]);
        for t in &mut named.tracks {
            t.genre = strings(&["Dub & Reggae", "Ambient Dub"]);
        }
        let all = [grey.clone(), a116.clone(), named.clone()];
        let lib = of(&all, &HashMap::new());
        let w = record(&lib, &grey);
        assert_eq!(kind(&w, Kind::Style), [("Hauntology", &[Source::Files][..])]);
        assert!(!w.kinds.iter().any(|k| k.kind == Kind::Genre) && w.tracks.is_empty(), "no genre at the record or a track");
        let mut genres = keys(&record(&lib, &a116), Kind::Genre);
        genres.sort();
        assert_eq!(genres, ["soundtrack", "spoken word"], "Stage & Screen's and Score's, Non-Music's; Brass & Military none");
        // Never a genre guessed from a style's name: "Dub & Reggae" gives no Reggae, "Ambient Dub" only its links (none here; Reggae
        // alone where the map says Reggae alone).
        let w = record(&lib, &named);
        assert_eq!(keys(&w, Kind::Style), ["ambient dub", "dub reggae"]);
        assert!(!shown_anywhere(&w, "Reggae") && !shown_anywhere(&w, "Ambient") && !w.kinds.iter().any(|k| k.kind == Kind::Genre));
        let reggae = map(|links| links.push(serde_json::json!({ "style": "Ambient Dub", "genres": ["Reggae"] })));
        let w = record(&under(&all, reggae), &named);
        assert_eq!(kind(&w, Kind::Genre), [("Reggae", LINKED)], "Ambient Dub's link alone: no Ambient by its name");
    }

    /// GEN.20: the links read the merged words: the services' most, a source switched off, never a link-given genre rising, one
    /// word from two fields rising once.
    #[test]
    fn links_read_the_merged_words() {
        // (a) The services' most, changed by design (GEN.66's ties, GEN.64's blends): Shore Line's six styles tie at 0.9 at the cap's
        // edge, so all six are kept; Last.fm's samba, a style at 0.5 below the last kept, is cut, and its Latin not given. Dub, a
        // blend, gives no Reggae.
        let (shore, elsewhere) = shore_line();
        let lib = of(&[shore.clone(), elsewhere], &HashMap::new());
        let w = record(&lib, &shore);
        assert_eq!(keys(&w, Kind::Style), ["abstract", "deep house", "dub", "electro", "glitch", "techno"]);
        assert_eq!(kind(&w, Kind::Genre), [("Electronic", LINKED), ("Dance", LINKED)]);
        assert!(!shown_anywhere(&w, "Latin") && !shown_anywhere(&w, "Samba"), "never a link read from a word the merge left out");
        assert!(!shown_anywhere(&w, "Reggae"));
        let pale = pale_dock();
        let lib = of(std::slice::from_ref(&pale), &HashMap::new());
        let w = record(&lib, &pale);
        assert_eq!(keys(&w, Kind::Style), ["abstract", "deep house", "dub", "electro", "glitch"]);
        assert_eq!(kind(&w, Kind::Genre), [("Electronic", LINKED), ("Dance", LINKED)], "no Reggae: Dub is a blend");
        // (b) Discogs off for Style: its styles leave the kind, and their links give nothing.
        let off = HashMap::from([(Kind::Style, HashSet::from([Source::Discogs]))]);
        let w = record(&of(std::slice::from_ref(&pale), &HashMap::new()).with_off(off), &pale);
        assert!(w.kinds.is_empty(), "no style, no genre: {w:?}");
        // (c) Links don't rise: Dance on two tracks of ten, Deep House on three; the record has neither, t1–t5 each Dance.
        let mut r = rec("c", tracks(10), Vec::new());
        for (i, t) in r.tracks.iter_mut().enumerate() {
            match i {
                0 | 1 => t.genre = strings(&["Dance"]),
                2..=4 => t.genre = strings(&["Deep House"]),
                _ => {}
            }
        }
        let lib = of(std::slice::from_ref(&r), &HashMap::new());
        let w = record(&lib, &r);
        assert!(w.kinds.is_empty(), "never a link-given genre counted toward the half: {w:?}");
        for (i, t) in r.tracks.iter().enumerate() {
            assert_eq!(keys_of(&w, &t.id, Kind::Genre), if i < 5 { strings(&["dance"]) } else { Vec::new() }, "{}", t.id);
        }
        // (d) One word from two fields rises once: GENRE Techno on t1–t3, STYLE Techno on t4–t5, so style Techno on five of ten,
        // and Dance.
        let mut r = rec("d", tracks(10), Vec::new());
        for (i, t) in r.tracks.iter_mut().enumerate() {
            match i {
                0..=2 => t.genre = strings(&["Techno"]),
                3 | 4 => t.style = strings(&["Techno"]),
                _ => {}
            }
        }
        let lib = of(std::slice::from_ref(&r), &HashMap::new());
        let w = record(&lib, &r);
        assert_eq!((kind(&w, Kind::Style), kind(&w, Kind::Genre)), (vec![("Techno", &[Source::Files][..])], vec![("Dance", LINKED)]));
    }

    /// GEN.21 (kind 3): an edit of the map changes the genres at the next build, with no step and nothing stored. (Its "even after
    /// a Write put Dance into GENRE" is the read-back's, GEN.53, GEN step 6.)
    #[test]
    fn an_edit_of_the_map_needs_no_step() {
        let grey = on_every("al-104", 6, &["Hauntology"]);
        let lantern = lantern_rooms();
        // Floor Notes (al-124): Dance and Deep House in its files' GENRE, every track.
        let floor = on_every("al-124", 4, &["Dance", "Deep House"]);
        let all = [grey.clone(), lantern.clone(), floor.clone()];
        let stored = format!("{all:?}");
        let before = under(&all, fixture());
        assert!(!record(&before, &grey).kinds.iter().any(|k| k.kind == Kind::Genre));
        assert_eq!(keys(&record(&before, &lantern), Kind::Genre), ["electronic", "dance"]);
        let gains = map(|links| links.push(serde_json::json!({ "style": "Hauntology", "genres": ["Electronic"] })));
        assert_eq!(kind(&record(&under(&all, gains), &grey), Kind::Genre), [("Electronic", LINKED)], "Hauntology's new link");
        // Changed by design (GEN.64): a second link takes the style's genre away at the next build, at the record and every
        // track; back to one, Electronic again.
        let two = map(|links| links.push(serde_json::json!({ "style": "Hauntology", "genres": ["Electronic", "Experimental"] })));
        let w = record(&under(&all, two), &grey);
        assert!(!shown_anywhere(&w, "Electronic") && !shown_anywhere(&w, "Experimental"), "a blend gives none: {w:?}");
        assert_eq!(kind(&record(&under(&all, gains), &grey), Kind::Genre), [("Electronic", LINKED)], "back to one link");
        let loses = map(|links| {
            for l in links.iter_mut().filter(|l| l["style"] == "Deep House") {
                l["genres"] = serde_json::json!([]);
            }
        });
        let lib = under(&all, loses);
        assert_eq!(kind(&record(&lib, &lantern), Kind::Genre), [("Electronic", &[Source::Files][..])], "Deep House no longer gives Dance");
        assert!(!shown_anywhere(&record(&lib, &lantern), "Dance"));
        assert_eq!(kind(&record(&lib, &floor), Kind::Genre), [("Dance", &[Source::Files][..])], "a Dance the files hold on their own stays");
        assert_eq!(format!("{all:?}"), stored, "nothing stored changes");
    }

    /// GEN.23: a hand genre list is final, at either level; the styles still shown, and their links add nothing to it.
    #[test]
    fn a_hand_genre_list_is_final() {
        let mut lantern = rec("al-101", tracks(10), Vec::new());
        for (i, t) in lantern.tracks.iter_mut().enumerate() {
            t.genre = if i < 5 { strings(&["Electronic", "Deep House"]) } else { strings(&["Electronic"]) };
        }
        lantern.hand.insert(Kind::Genre, strings(&["Electronic"]));
        let mut night = rec("al-102", tracks(10), Vec::new());
        for (i, t) in night.tracks.iter_mut().enumerate() {
            t.genre = if i == 2 || i == 6 { strings(&["Electronic", "Deep House"]) } else { strings(&["Electronic"]) };
        }
        night.tracks[2].hand.insert(Kind::Genre, strings(&["Jazz"]));
        let mut moss = rec("al-105", tracks(8), Vec::new());
        for t in &mut moss.tracks {
            t.genre = strings(&["Acid Jazz"]);
        }
        moss.tracks[3].genre.push("Deep House".into());
        moss.hand.insert(Kind::Genre, strings(&["Jazz"]));
        let lib = of(&[lantern.clone(), night.clone(), moss.clone()], &HashMap::new());
        let w = record(&lib, &lantern);
        let genre = w.kinds.iter().find(|k| k.kind == Kind::Genre).unwrap();
        assert!(genre.hand && keys(&w, Kind::Genre) == ["electronic"], "the hand's, marked so");
        assert_eq!(keys(&w, Kind::Style), ["deep house"], "no hand style list: Deep House still shown");
        let w = record(&lib, &night);
        assert_eq!((keys(&w, Kind::Genre), keys(&w, Kind::Style)), (strings(&["electronic"]), Vec::new()));
        assert_eq!((keys_of(&w, "t3", Kind::Genre), keys_of(&w, "t3", Kind::Style)), (strings(&["jazz"]), strings(&["deep house"])), "t3's own: the hand's genres, its Deep House its style");
        let w = record(&lib, &moss);
        assert_eq!((keys(&w, Kind::Genre), keys_of(&w, "t4", Kind::Genre)), (strings(&["jazz"]), strings(&["jazz"])), "a record's hand kind is every track's");
        assert_eq!(keys_of(&w, "t4", Kind::Style), ["acid jazz", "deep house"]);
        // Never a link-given genre added to a hand list, at either level: none on Lantern Rooms or Moss Garden (a record's list,
        // every track's), none on Night Shift's t3 (its own list); t7, with no hand list, has Deep House's Dance (GEN.17).
        for (r, hand) in [(&lantern, "electronic"), (&moss, "jazz")] {
            let w = record(&lib, r);
            for t in &r.tracks {
                assert_eq!(keys_of(&w, &t.id, Kind::Genre), [hand], "{} {}: never a link-given genre beside a hand list", r.id, t.id);
            }
            assert_eq!(keys(&w, Kind::Genre), [hand], "{}", r.id);
        }
        let w = record(&lib, &night);
        assert!(!keys_of(&w, "t3", Kind::Genre).contains(&"dance".to_string()), "t3: its own list");
        assert_eq!(keys_of(&w, "t7", Kind::Genre), ["electronic", "dance"], "t7: no hand list, its Deep House's link");
    }

    /// Tin Harbour (al-111): every track GENRE Jazz, Dub and Samba (Samba added by design, 2026-11-21, so the record level's
    /// left-out style is a single-genre one); the hand's styles Deep House and Jazz-Funk.
    fn tin_harbour() -> RecordIn {
        let mut r = on_every("al-111", 4, &["Jazz", "Dub", "Samba"]);
        r.hand.insert(Kind::Style, strings(&["Deep House", "Jazz-Funk"]));
        r
    }

    /// GEN.24 (OQ-GEN-15): a hand style list's links give genres where the genre kind has no hand list; a hand genre list stays
    /// final; a track's hand style list gives its genres by its own styles alone, one function per level.
    #[test]
    fn a_hand_style_lists_links_give_genres() {
        let tin = tin_harbour();
        let mut twin = on_every("al-111-twin", 4, &["Jazz", "Dub"]);
        twin.hand.insert(Kind::Genre, strings(&["Soul"]));
        twin.hand.insert(Kind::Style, strings(&["Deep House"]));
        // Changed by design (GEN.64): Lantern Rooms' t2 replaces Saturday Band's, whose record and list both link to two genres.
        let mut lantern = lantern_rooms();
        lantern.tracks[1].hand.insert(Kind::Style, strings(&["Turntablism", "Swing"]));
        let lib = of(&[tin.clone(), twin.clone(), lantern.clone()], &HashMap::new());
        let w = record(&lib, &tin);
        assert_eq!(kind(&w, Kind::Genre), [("Jazz", &[Source::Files][..]), ("Dance", LINKED)], "the files' Jazz; Deep House's Dance; Jazz-Funk, a blend, none");
        assert!(!shown_anywhere(&w, "Funk") && !shown_anywhere(&w, "Latin") && !shown_anywhere(&w, "Samba"), "never Funk, a blend's; never Samba's Latin, left out");
        let styles = w.kinds.iter().find(|k| k.kind == Kind::Style).unwrap();
        assert!(styles.hand && keys(&w, Kind::Style) == ["deep house", "jazz funk"], "the hand's, final");
        // Never: a link read from a style the hand's list left out: the files' Dub gives no Electronic or Reggae, at any level.
        assert!(!shown_anywhere(&w, "Electronic") && !shown_anywhere(&w, "Reggae") && !shown_anywhere(&w, "Dub"));
        assert!(w.tracks.is_empty(), "every track reads the record's");
        let w = record(&lib, &twin);
        assert_eq!(kind(&w, Kind::Genre), [("Soul", &[Source::Hand][..])], "a hand genre list is final");
        assert!(!shown_anywhere(&w, "Dance") && !shown_anywhere(&w, "Jazz"));
        // Lantern Rooms' t2: its genre words (the record's before the links, and its own: Electronic) and Swing's Jazz, alone.
        // Turntablism, a blend, gives neither of its two; the record's Dance doesn't come down, and t2's own Deep House, which its
        // hand list leaves out, gives none: one function per level.
        let w = record(&lib, &lantern);
        assert_eq!(keys(&w, Kind::Genre), ["electronic", "dance"]);
        assert_eq!((keys_of(&w, "t2", Kind::Genre), keys_of(&w, "t2", Kind::Style)), (strings(&["electronic", "jazz"]), strings(&["turntablism", "swing"])));
        assert_eq!(keys_of(&w, "t1", Kind::Genre), ["electronic", "dance"], "a track without a hand list reads the record's");
        // GEN.25's Grey Archive after its routing: the hand's styles Hauntology and Leftfield, no hand genre list; its genres as
        // given, Electronic by Leftfield's link as for any style, and never Leftfield as a genre.
        let mut grey = on_every("al-104", 6, &["Hauntology"]);
        grey.hand.insert(Kind::Style, strings(&["Hauntology", "Leftfield"]));
        let w = record(&of(std::slice::from_ref(&grey), &HashMap::new()), &grey);
        assert_eq!(kind(&w, Kind::Genre), [("Electronic", LINKED)]);
        assert!(!shows(&w, Kind::Genre, "Leftfield") && !w.kinds.iter().find(|k| k.kind == Kind::Genre).unwrap().hand);
    }

    /// GEN.25 (C6, OQ-GEN-16, C12, R9): a typed word is routed by the word and edits its own kind's row as that row is shown;
    /// only a row that gains or loses a word of its own kind becomes a hand list. The exceptions apply to a typed word, the split
    /// doesn't (GEN.1 (d)).
    #[test]
    fn a_routed_hand_word_edits_its_own_row_as_shown() {
        let s = |w: &[&str]| strings(w);
        let k = |list: &Option<Vec<String>>| list.as_ref().map(|l| l.iter().map(|w| super::super::key(w)).collect::<Vec<_>>());
        let ks = |w: &[&str]| Some(w.iter().map(|x| super::super::key(x)).collect::<Vec<_>>());
        // (rows shown, rows sent, the lists made)
        let cases: [((Vec<String>, Vec<String>), (Option<Vec<String>>, Option<Vec<String>>), (Option<Vec<String>>, Option<Vec<String>>)); 7] = [
            // Lantern Rooms: "Jazz" and "Wonky Jazz" typed into the style row: both rows edited, Dance stays.
            ((s(&["Electronic", "Dance"]), s(&["Deep House"])), (None, Some(s(&["Deep House", "Jazz", "Wonky Jazz"]))), (ks(&["Electronic", "Dance", "Jazz"]), ks(&["Deep House", "Wonky Jazz"]))),
            // Pale Dock: "Dance" typed into the style row: the genre row's, as shown; the style row gained and lost no style. (Its
            // rows as now shown, Dub a blend: GEN.64.)
            (
                (s(&["Electronic", "Dance"]), s(&["Abstract", "Deep House", "Dub", "Electro", "Glitch"])),
                (None, Some(s(&["Abstract", "Deep House", "Dub", "Electro", "Glitch", "Dance"]))),
                (ks(&["Electronic", "Dance"]), None),
            ),
            // Grey Archive (R9): "Leftfield" typed into the genre row edits the style row; the genre row isn't edited.
            ((Vec::new(), s(&["Hauntology"])), (Some(s(&["Leftfield"])), None), (None, ks(&["Hauntology", "Leftfield"]))),
            // Night Shift (C12): "Jazz" alone in the style row edits the genre row only.
            ((s(&["Electronic"]), Vec::new()), (None, Some(s(&["Jazz"]))), (ks(&["Electronic", "Jazz"]), None)),
            // Typed exceptions: "RnB/Swing" is R&B and New Jack Swing, each to its own row.
            ((Vec::new(), Vec::new()), (None, Some(s(&["RnB/Swing"]))), (ks(&["R&B"]), ks(&["New Jack Swing"]))),
            // Typed words aren't split: "Drum/Bass" and "Funk / Soul" are one word each, styles.
            ((s(&["Jazz"]), Vec::new()), (Some(s(&["Jazz", "Funk / Soul"])), Some(s(&["Drum/Bass"]))), (None, ks(&["Drum/Bass", "Funk / Soul"]))),
            // A row sent as shown is no edit.
            ((s(&["Jazz"]), s(&["Fusion"])), (Some(s(&["Jazz"])), Some(s(&["Fusion"]))), (None, None)),
        ];
        for ((shown_g, shown_s), (g, st), (want_g, want_s)) in cases {
            let r = route(&shown_g, &shown_s, g.as_deref(), st.as_deref());
            assert_eq!((k(&r.genres), k(&r.styles)), (want_g, want_s), "shown {shown_g:?} {shown_s:?}, sent {g:?} {st:?}");
            // Never: a word of the 26 in a hand style list, one outside them in a hand genre list; a word shown just before gone.
            let genres = cratarr_rules::genres::shipped();
            assert!(r.genres.iter().flatten().all(|w| genres.genre_of(w).is_some()), "{:?}", r.genres);
            assert!(r.styles.iter().flatten().all(|w| genres.genre_of(w).is_none()), "{:?}", r.styles);
            let after: HashSet<String> = r.genres.clone().unwrap_or(shown_g.clone()).iter().chain(r.styles.clone().unwrap_or(shown_s.clone()).iter()).map(|w| super::super::key(w)).collect();
            assert!(shown_g.iter().chain(&shown_s).all(|w| after.contains(&super::super::key(w))), "nothing shown lost: {after:?}");
        }
    }

    /// GEN.27: a strong AudioMuse style on few tracks against a weak one on many: the average over the heard tracks decides.
    #[test]
    fn audiomuse_rises_by_its_average_score() {
        let elsewhere = rec("x", tracks(1), vec![said(Source::Discogs, "Dub Techno", "style", 1.0), said(Source::Discogs, "Downtempo", "style", 1.0)]);
        let mut r = rec("r", tracks(10), Vec::new());
        for (i, t) in r.tracks.iter_mut().enumerate() {
            t.heard = true;
            if i < 4 {
                t.heard_styles.push(("dub techno".into(), 0.65));
            }
            if i < 6 {
                t.heard_styles.push(("downtempo".into(), 0.40));
            }
        }
        let lib = of(&[elsewhere, r.clone()], &HashMap::new()).with_rise(0.25);
        let w = record(&lib, &r);
        assert_eq!(keys(&w, Kind::Style), ["dub techno"], "0.26 on average: the record's");
        assert_eq!(kind(&w, Kind::Genre), [("Dance", LINKED)], "Dub Techno's link");
        for t in 1..=10 {
            let t_ = format!("t{t}");
            assert_eq!(keys_of(&w, &t_, Kind::Style).contains(&"downtempo".to_string()), t <= 6, "t{t}: downtempo, 0.24 on average, the six tracks' own");
            let want: &[&str] = if t <= 6 { &["dance", "electronic"] } else { &["dance"] };
            assert_eq!(keys_of(&w, &t_, Kind::Genre), want, "t{t}: the record's Dance, and its own downtempo's Electronic");
        }
        assert!(!keys(&w, Kind::Genre).contains(&"electronic".to_string()), "never downtempo's by the record's count of tracks");
    }

    /// GEN.28: the edge: the average over the heard tracks alone, a heard track without the word counting 0, reaching T.
    #[test]
    fn audiomuses_average_is_over_the_heard_tracks_and_reaches_its_threshold() {
        let mut r = rec("r", tracks(12), Vec::new());
        for (i, t) in r.tracks.iter_mut().enumerate() {
            t.heard = i < 8;
            if i < 4 {
                t.heard_styles.push(("electronic".into(), 0.50));
            } else if i < 8 {
                t.heard_styles.push(("ambient".into(), 0.49));
            }
        }
        let lib = of(std::slice::from_ref(&r), &HashMap::new()).with_rise(0.25);
        let w = record(&lib, &r);
        assert_eq!(kind(&w, Kind::Genre), [("Electronic", &[Source::Audiomuse][..])], "0.25 over the eight heard: the record's");
        for t in 1..=12 {
            assert_eq!(keys_of(&w, &format!("t{t}"), Kind::Genre).contains(&"ambient".to_string()), (5..=8).contains(&t), "t{t}: Ambient, 0.245, the four tracks' own");
        }
    }

    /// GEN.59: Bandcamp's tags, a record's words sorted by the word, at Last.fm's trust; never a caller.
    #[test]
    fn bandcamps_tags_are_a_records_words_sorted_by_the_word() {
        let quay = rec("al-129", tracks(6), ["electronic", "downtempo", "Paris"].iter().map(|t| said(Source::Bandcamp, t, "tag", 1.0)).collect());
        let discogs = rec("x", tracks(1), vec![said(Source::Discogs, "Downtempo", "style", 1.0)]);
        let lib = of(&[quay.clone(), discogs.clone()], &HashMap::new());
        let w = record(&lib, &quay);
        assert_eq!(kind(&w, Kind::Genre), [("Electronic", &[Source::Bandcamp][..])], "Bandcamp's own; Downtempo's link adds no second Electronic and no source");
        assert_eq!(kind(&w, Kind::Style), [("Downtempo", &[Source::Bandcamp][..])], "a caller (Discogs) knows the word");
        assert_eq!(kind(&w, Kind::Tag), [("Paris", &[Source::Bandcamp][..])]);
        assert!(kind(&w, Kind::Mood).is_empty() && w.tracks.is_empty(), "every track reads the three, down");
        // Never a caller: with Discogs' record gone, "downtempo" is a tag; Paris is a style nowhere.
        let lib = of(std::slice::from_ref(&quay), &HashMap::new());
        let w = record(&lib, &quay);
        assert_eq!((keys(&w, Kind::Genre), keys(&w, Kind::Style)), (strings(&["electronic"]), Vec::new()));
        // 0.18.5: by the word as spelled, capitalised now ("Downtempo" before "Paris").
        assert_eq!(keys(&w, Kind::Tag), ["downtempo", "paris"], "0.5 each, by the word");
        // Last.fm's trust, no rank of its own: at the floor's edge each is kept or left out alike.
        for source in [Source::Bandcamp, Source::Lastfm] {
            let r = rec("edge", tracks(1), vec![said(source, "kept", "tag", 0.3), said(source, "left", "tag", 0.29)]);
            let lib = of(std::slice::from_ref(&r), &HashMap::new());
            assert_eq!(keys(&record(&lib, &r), Kind::Tag), ["kept"], "{}", source.name());
        }
        assert_eq!((Source::of("bandcamp"), Source::Bandcamp.name()), (Some(Source::Bandcamp), "bandcamp"));
        // A Bandcamp tag is one value: no split, the exceptions first.
        let r = rec("split", tracks(1), ["hip-hop/rap", "drum & bass", "RnB/Swing"].iter().map(|t| said(Source::Bandcamp, t, "tag", 1.0)).collect());
        let lib = of(std::slice::from_ref(&r), &HashMap::new());
        let w = record(&lib, &r);
        assert!(keys(&w, Kind::Tag).contains(&"hip hop rap".to_string()) && keys(&w, Kind::Tag).contains(&"drum bass".to_string()));
        assert_eq!(keys(&w, Kind::Genre), ["r b"], "RnB/Swing: R&B and New Jack Swing");
        assert!(keys(&w, Kind::Tag).contains(&"new jack swing".to_string()), "no caller says New Jack Swing here: a tag");
    }

    /// GEN.61: the default is a tag: a place, a mood, any word no caller names, each alike; mood stays AudioMuse's.
    #[test]
    fn a_word_no_caller_names_is_a_tag_whatever_it_means() {
        let mut rue = rec("al-131", tracks(4), ["Paris", "melancholic", "chillwave"].iter().map(|t| said(Source::Bandcamp, t, "tag", 1.0)).collect());
        rue.said.push(said(Source::Lastfm, "melancholic", "tag", 0.4));
        for t in &mut rue.tracks[..3] {
            t.heard = true;
            t.heard_moods = strings(&["calm"]);
        }
        let lib = of(std::slice::from_ref(&rue), &HashMap::new());
        let w = record(&lib, &rue);
        assert_eq!(kind(&w, Kind::Tag), [("Melancholic", &[Source::Lastfm, Source::Bandcamp][..]), ("Chillwave", &[Source::Bandcamp][..]), ("Paris", &[Source::Bandcamp][..])], "0.7 first, then 0.5 each by the word");
        assert_eq!(kind(&w, Kind::Mood), [("Calm", &[Source::Audiomuse][..])]);
        assert_eq!(w.kinds.iter().map(|k| k.kind).collect::<Vec<_>>(), [Kind::Mood, Kind::Tag], "no genre or style by what a word means");
        // A Discogs style "Chillwave" elsewhere: chillwave a style; Paris and melancholic stay tags. The stored rows as they were.
        let other = rec("x", tracks(1), vec![said(Source::Discogs, "Chillwave", "style", 1.0)]);
        let lib = of(&[rue.clone(), other], &HashMap::new());
        let w = record(&lib, &rue);
        assert_eq!((keys(&w, Kind::Style), keys(&w, Kind::Tag)), (strings(&["chillwave"]), strings(&["melancholic", "paris"])));
        assert_eq!(rue.said.len(), 4);
    }

    /// GEN.51 (Never 4): no map changes a hand list. Every hand list of sets 4 and 8, at record and track, reads exactly as
    /// `by_hand` gives it, marked by hand, under the fixture map, the empty map and one linking every style to all 26.
    #[test]
    fn no_map_changes_a_hand_list() {
        let hand = |r: &mut RecordIn, kind: Kind, words: &[&str]| {
            r.hand.insert(kind, strings(words));
        };
        let mut records: Vec<RecordIn> = Vec::new();
        // Set 4: GEN.23, GEN.24 and GEN.25's lists.
        let mut lantern = lantern_rooms();
        hand(&mut lantern, Kind::Genre, &["Electronic"]);
        let mut night = night_shift();
        night.tracks[2].hand.insert(Kind::Genre, strings(&["Jazz"]));
        let mut moss = on_every("al-105", 8, &["Acid Jazz"]);
        moss.tracks[3].genre.push("Deep House".into());
        hand(&mut moss, Kind::Genre, &["Jazz"]);
        let mut twin = on_every("al-111-twin", 4, &["Jazz", "Dub"]);
        hand(&mut twin, Kind::Genre, &["Soul"]);
        hand(&mut twin, Kind::Style, &["Deep House"]);
        let mut saturday = on_every("al-103", 8, &["Jazz-Funk"]);
        saturday.tracks[1].hand.insert(Kind::Style, strings(&["Turntablism"]));
        let mut routed = lantern_rooms();
        routed.id = "al-101-routed".into();
        hand(&mut routed, Kind::Genre, &["Electronic", "Dance", "Jazz"]);
        hand(&mut routed, Kind::Style, &["Deep House", "Wonky Jazz"]);
        let mut grey = on_every("al-104", 6, &["Hauntology"]);
        hand(&mut grey, Kind::Style, &["Hauntology", "Leftfield"]);
        let mut pale = pale_dock();
        // Changed by design (GEN.64): Pale Dock's list as GEN.25 now shows it, Dub a blend.
        hand(&mut pale, Kind::Genre, &["Electronic", "Dance"]);
        records.extend([lantern, night, moss, tin_harbour(), twin, saturday, routed, grey, pale]);
        // GEN.64's lists: Copper Steps' t5 and its twin's record; and GEN.43's al-133, a hand genre word linked to several.
        let mut copper = on_every("al-132", 8, &["Acid Jazz", "Samba"]);
        copper.tracks[4].hand.insert(Kind::Style, strings(&["Turntablism", "Swing"]));
        let mut copper_twin = on_every("al-132-twin", 8, &["Acid Jazz", "Samba"]);
        hand(&mut copper_twin, Kind::Style, &["Acid Jazz", "Turntablism", "Score"]);
        let mut r133 = on_every("al-133", 3, &["Electronic"]);
        hand(&mut r133, Kind::Genre, &["Acid Jazz", "Soul"]);
        records.extend([copper, copper_twin, r133]);
        // Set 8: GEN.43's lists, before the step and after it.
        let mut kept = rec("al-109", tracks(2), vec![said(Source::Discogs, "Modern Classical", "style", 1.0), said(Source::Discogs, "Drone", "style", 1.0)]);
        hand(&mut kept, Kind::Genre, &["Contemporary", "Experimental", "Leftfield", "Neo-Classical"]);
        let mut r122 = rec("al-122", tracks(2), Vec::new());
        hand(&mut r122, Kind::Genre, &["Rap", "Soul"]);
        hand(&mut r122, Kind::Style, &["Neo Soul"]);
        let mut r123 = rec("al-123", tracks(2), Vec::new());
        hand(&mut r123, Kind::Genre, &["Leftfield", "Jazz"]);
        hand(&mut r123, Kind::Style, &["Modern Classical"]);
        let mut r125 = on_every("al-125", 3, &["Electronic"]);
        hand(&mut r125, Kind::Style, &["Jazz", "Deep House"]);
        let mut r126 = on_every("al-126", 3, &["Downtempo"]);
        hand(&mut r126, Kind::Genre, &["Leftfield"]);
        r126.tracks[1].hand = HashMap::from([(Kind::Genre, strings(&["Deep House"])), (Kind::Style, strings(&["Soul"]))]);
        let mut r127 = on_every("al-127", 3, &["Electronic"]);
        hand(&mut r127, Kind::Genre, &["Hauntology"]);
        let mut after = Vec::new();
        for (r, genres, styles) in [
            (&kept, Some(&["Experimental", "Classical", "Electronic"][..]), &["Modern Classical", "Drone", "Contemporary", "Leftfield", "Neo-Classical"][..]),
            (&r123, Some(&["Jazz", "Electronic"][..]), &["Modern Classical", "Leftfield"][..]),
            (&r125, Some(&["Electronic", "Dance", "Jazz"][..]), &["Deep House"][..]),
            (&r126, Some(&["Electronic"][..]), &["Downtempo", "Leftfield"][..]),
            (&r127, None, &["Hauntology"][..]),
        ] {
            let mut a = r.clone();
            a.id = format!("{}-after", r.id);
            a.hand.remove(&Kind::Genre);
            if let Some(g) = genres {
                hand(&mut a, Kind::Genre, g);
            }
            hand(&mut a, Kind::Style, styles);
            if a.id == "al-126-after" {
                a.tracks[1].hand = HashMap::from([(Kind::Genre, strings(&["Dance", "Soul"])), (Kind::Style, strings(&["Deep House"]))]);
            }
            after.push(a);
        }
        records.extend([kept, r122, r123, r125, r126, r127]);
        records.extend(after);
        // The four maps: the fixture's, none, every style of these records linked to all 26, and every one linked to one genre
        // alone, Country, which no hand list holds (changed by design, GEN.64: the all-26 map's blends give nothing).
        let every: Vec<serde_json::Value> = {
            let list = fixture();
            let all26: Vec<&str> = list.genres().iter().map(|g| g.name.as_str()).collect();
            let mut seen = HashSet::new();
            let words = records.iter().flat_map(|r| {
                let files = r.tracks.iter().flat_map(|t| t.genre.iter().chain(&t.style).chain(t.hand.values().flatten()));
                files.chain(r.said.iter().map(|s| &s.word)).chain(r.hand.values().flatten()).cloned().collect::<Vec<_>>()
            });
            words.filter(|w| list.genre_of(w).is_none() && seen.insert(super::super::key(w))).map(|w| serde_json::json!({ "style": w, "genres": all26 })).collect()
        };
        assert!(every.len() > 15, "{every:?}");
        let one: Vec<serde_json::Value> = every.iter().map(|l| serde_json::json!({ "style": l["style"].clone(), "genres": ["Country"] })).collect();
        let maps = [fixture(), map(|links| links.clear()), map(|links| *links = every), map(|links| *links = one)];
        for (at, genres) in maps.into_iter().enumerate() {
            let lib = under(&records, genres);
            for r in &records {
                let w = record(&lib, r);
                // Where the genre kind has no hand list: the all-26 map's links give nothing; the one-genre map's give Country
                // wherever the record has a style.
                if !r.hand.contains_key(&Kind::Genre) {
                    let country = keys(&w, Kind::Genre).contains(&"country".to_string());
                    let styled = w.kinds.iter().any(|k| k.kind == Kind::Style && !k.words.is_empty());
                    match at {
                        2 => assert!(!country, "{}: a blend of all 26 gives none", r.id),
                        3 => assert_eq!(country, styled, "{}: every style gives Country", r.id),
                        _ => {}
                    }
                }
                for (kind, list) in &r.hand {
                    let want = by_hand(&lib, *kind, list);
                    let got = w.kinds.iter().find(|k| k.kind == *kind);
                    assert_eq!(got, Some(&want), "{}: the record's {} list", r.id, kind.name());
                    for t in r.tracks.iter().filter(|t| !t.hand.contains_key(kind)) {
                        assert_eq!(w.of_track(&t.id, *kind), want.words.as_slice(), "{} {}: the record's {} list covers it", r.id, t.id, kind.name());
                    }
                }
                for t in &r.tracks {
                    for (kind, list) in &t.hand {
                        let want = by_hand(&lib, *kind, list);
                        let got = w.tracks.iter().find(|x| x.id == t.id).and_then(|x| x.kinds.iter().find(|k| k.kind == *kind));
                        assert_eq!(got, Some(&want), "{} {}: its own {} list", r.id, t.id, kind.name());
                    }
                }
            }
        }
    }

    /// GEN.64 (the owner, 2026-11-21 13:47, "Only single-genre styles"; "Blends give none"): only a style linked to exactly
    /// one genre gives it, at the record, at a track, from a track's hand style list and a record's. A blend (Acid Jazz's five,
    /// Dub's, Jazz-Funk's and Turntablism's two in the fixture map) gives none, stays a style where it was, and keeps its links.
    #[test]
    fn only_a_style_linked_to_one_genre_gives_it() {
        let mut copper = on_every("al-132", 8, &["Acid Jazz", "Samba"]);
        copper.tracks[1].genre.extend(strings(&["Dub", "Deep House"]));
        copper.tracks[4].hand.insert(Kind::Style, strings(&["Turntablism", "Swing"]));
        copper.said.push(said(Source::Discogs, "Jazz-Funk", "style", 1.0));
        let mut twin = on_every("al-132-twin", 8, &["Acid Jazz", "Samba"]);
        twin.hand.insert(Kind::Style, strings(&["Acid Jazz", "Turntablism", "Score"]));
        let lib = of(&[copper.clone(), twin.clone()], &HashMap::new());

        let w = record(&lib, &copper);
        assert_eq!(kind(&w, Kind::Genre), [("Latin", LINKED)], "the record: Samba's Latin alone, naming no source");
        assert_eq!(keys(&w, Kind::Style), ["acid jazz", "samba", "jazz funk"], "the files' two, then Discogs'");
        assert_eq!(keys_of(&w, "t1", Kind::Genre), ["latin"], "a track without words of its own reads the record's");
        assert_eq!(keys_of(&w, "t2", Kind::Genre), ["latin", "dance"], "t2: Deep House's Dance; Dub gives none");
        let t2 = keys_of(&w, "t2", Kind::Style);
        assert!(["acid jazz", "samba", "jazz funk", "dub", "deep house"].iter().all(|x| t2.contains(&x.to_string())), "{t2:?}");
        assert_eq!(keys_of(&w, "t5", Kind::Genre), ["jazz"], "t5: Swing's Jazz alone; the record's Latin doesn't come down");
        assert_eq!(keys_of(&w, "t5", Kind::Style), ["turntablism", "swing"], "the hand's, final");
        for t in ["t1", "t2", "t3", "t4", "t6", "t7", "t8"] {
            assert!(keys_of(&w, t, Kind::Style).contains(&"acid jazz".to_string()), "{t}: Acid Jazz stays a style");
        }
        assert!(!keys_of(&w, "t5", Kind::Style).contains(&"acid jazz".to_string()));
        assert!(shows(&w, Kind::Style, "Dub") && shows(&w, Kind::Style, "Jazz-Funk") && shows(&w, Kind::Style, "Turntablism"));
        for blend in ["Jazz", "Electronic", "Funk", "Hip Hop", "Soul", "Reggae"] {
            for t in ["t1", "t2", "t3"] {
                assert!(!keys_of(&w, t, Kind::Genre).contains(&super::super::key(blend)), "{t}: never {blend}, a blend's");
            }
            assert!(!keys(&w, Kind::Genre).contains(&super::super::key(blend)), "the record: never {blend}");
        }
        for style in ["Samba", "Deep House", "Swing", "Acid Jazz"] {
            assert!(!names_a_style(&w, style), "no link shown: {style}");
        }

        let w = record(&lib, &twin);
        assert_eq!(kind(&w, Kind::Genre), [("Soundtrack", LINKED)], "the twin: Score's Soundtrack alone");
        assert!(w.tracks.iter().all(|t| t.kinds.iter().filter(|k| k.kind == Kind::Genre).all(|k| k.words.iter().all(|x| x.word == "Soundtrack"))));
        assert_eq!(keys_of(&w, "t3", Kind::Genre), ["soundtrack"], "every track reads it");
        assert_eq!(keys(&w, Kind::Style), ["acid jazz", "turntablism", "score"], "the hand's three, final");
        assert!(!shown_anywhere(&w, "Latin"), "the files' Samba, left out by the hand's list, gives nothing");

        // The map stays true: the one link function alone applies the rule (GEN.22).
        let links = |style: &str| fixture().links().iter().find(|l| super::super::key(&l.style) == super::super::key(style)).map_or(0, |l| l.genres.len());
        assert_eq!(links("Acid Jazz"), 5);
        for blend in ["Dub", "Jazz-Funk", "Turntablism"] {
            assert_eq!(links(blend), 2, "{blend}");
        }
    }

    /// GEN.66 (the owner, 2026-11-21, "Curated equal, tags lower"): MusicBrainz's and Discogs' genres and styles weigh the same,
    /// 0.9 each; the crowd's tags 0.5 (Last.fm's, Bandcamp's, MusicBrainz's tags); the floor and the caps stay; and a cap never
    /// cuts one of equally weighted words (14:31): ties at its edge are all kept, never cut by their spelling.
    #[test]
    fn curated_words_weigh_the_same_and_crowd_tags_less() {
        let crowd = || vec![said(Source::Musicbrainz, "reggae", "tag", 1.0), said(Source::Lastfm, "rock", "tag", 1.0), said(Source::Bandcamp, "latin", "tag", 1.0)];
        let mut even = rec("al-135", tracks(1), vec![
            said(Source::Discogs, "Blues", "genre", 1.0),
            said(Source::Discogs, "Funk", "genre", 1.0),
            said(Source::Musicbrainz, "jazz", "genre", 1.0),
            said(Source::Musicbrainz, "soul", "genre", 1.0),
        ]);
        even.said.extend(crowd());
        let mut mirror = rec("al-135b", tracks(1), vec![
            said(Source::Discogs, "Jazz", "genre", 1.0),
            said(Source::Discogs, "Soul", "genre", 1.0),
            said(Source::Musicbrainz, "blues", "genre", 1.0),
            said(Source::Musicbrainz, "funk", "genre", 1.0),
        ]);
        mirror.said.extend(crowd());
        let edge = |at: f32| rec("al-136", tracks(1), vec![said(Source::Discogs, "Hard Bop", "style", at), said(Source::Musicbrainz, "post-bop", "genre", at)]);
        let lib = of(&[even.clone(), mirror.clone(), edge(0.17), edge(0.16)], &HashMap::new());

        let w = record(&lib, &even);
        assert_eq!(keys(&w, Kind::Genre), ["blues", "funk", "jazz", "soul"], "four tied at 0.9 at the cap's edge: all kept");
        assert_eq!(kind(&w, Kind::Genre).iter().map(|(_, s)| s.to_vec()).collect::<Vec<_>>(), [vec![Source::Discogs], vec![Source::Discogs], vec![Source::Musicbrainz], vec![Source::Musicbrainz]]);
        for tag in ["Rock", "Reggae", "Latin"] {
            assert!(!shows(&w, Kind::Genre, tag), "{tag}: a crowd tag at 0.5, below the last kept");
        }
        let m = record(&lib, &mirror);
        assert_eq!(keys(&m, Kind::Genre), keys(&w, Kind::Genre), "which curated service said which word changes nothing kept");

        let at = record(&lib, &edge(0.17));
        assert_eq!(keys(&at, Kind::Style), ["hard bop", "post bop"], "0.153 each, above the floor: both kept");
        let below = record(&lib, &edge(0.16));
        assert!(keys(&below, Kind::Style).is_empty(), "0.144 each, below the floor: both left out");
    }

    /// FINDINGS-SF §5, the owner's Q-SF-c ("Genres only when none else"): AudioMuse's genre and style words count only for a record
    /// no other source gives any genre (the hand, the files, MusicBrainz, Discogs); its moods as now. The vectors: (what, the
    /// files' genre, a service's genre, the hand's genre) → whether AudioMuse's words are among the record's genres and styles.
    #[test]
    fn audiomuses_words_count_only_where_no_other_source_gives_a_genre() {
        // FINDINGS-SF §3's Symphonies 5 & 6: AudioMuse's near-flat guesses on a Classical record.
        let heard = [("instrumental", 0.57), ("jazz", 0.54), ("ambient", 0.53), ("rock", 0.52), ("progressive rock", 0.52)];
        let with = |id: &str, files: Option<&str>, service: Option<Said>, hand: Option<&str>| -> RecordIn {
            let tracks = (1..=2)
                .map(|n| {
                    let mut t = track(&format!("{id}-{n}"));
                    t.genre = files.map(|g| vec![g.to_string()]).unwrap_or_default();
                    t.heard = true;
                    t.heard_styles = heard.iter().map(|(w, s)| (w.to_string(), *s)).collect();
                    t.heard_moods = vec!["calm".into()];
                    t
                })
                .collect();
            let hand = hand.map(|g| HashMap::from([(Kind::Genre, vec![g.to_string()])])).unwrap_or_default();
            RecordIn { id: id.into(), tracks, said: service.into_iter().collect(), hand }
        };
        let cases = [
            ("the files say Classical", with("files", Some("Classical"), None, None), false),
            ("MusicBrainz says Classical", with("mb", None, Some(said(Source::Musicbrainz, "Classical", "genre", 1.0)), None), false),
            ("Discogs says Electronic", with("discogs", None, Some(said(Source::Discogs, "Electronic", "genre", 1.0)), None), false),
            ("the hand says Classical", with("hand", None, None, Some("Classical")), false),
            ("no other source gives any genre", with("bare", None, None, None), true),
        ];
        let records: Vec<RecordIn> = cases.iter().map(|(_, r, _)| r.clone()).collect();
        let lib = of(&records, &HashMap::new());
        for (what, r, counts) in &cases {
            let w = record(&lib, r);
            let audiomuses: Vec<&str> = [Kind::Genre, Kind::Style]
                .into_iter()
                .flat_map(|k| kind(&w, k))
                .filter(|(_, sources)| sources.contains(&Source::Audiomuse))
                .map(|(word, _)| word)
                .collect();
            assert_eq!(!audiomuses.is_empty(), *counts, "{what}: AudioMuse's genres and styles {audiomuses:?}");
            assert_eq!(kind(&w, Kind::Mood), [("Calm", &[Source::Audiomuse][..])], "{what}: its moods as now");
        }
    }
}

/// SCENARIOS-S3 T2 (family 4b): a track's words, as their type, are the map they were (a kind by its name, a list or null).
#[cfg(test)]
mod answers_tests {
    use serde_json::{json, to_value};

    #[test]
    fn a_tracks_words_are_their_json_as_a_type() {
        let words = super::TrackOwnWords([(super::Kind::Genre, Some(vec!["Electronic".to_string()])), (super::Kind::Mood, None)].into());
        assert_eq!(to_value(&words).unwrap(), json!({ "genre": ["Electronic"], "mood": null }));
    }
}
