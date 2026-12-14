//! `search`'s answer, in base: one result, the same shape for every kind, as records' editions fold them; its kinds, its
//! groups and the answer itself, generated for the page (SCENARIOS-S3 T2). `search` re-exports them.

use std::collections::BTreeMap;

use serde::Serialize;

/// What a search may find: the library's kinds, the account's playlists and crates, the library's words, and what Cratarr
/// knows of outside the library (decision 0072). In the order of their names, as the answer's groups go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub enum SearchKind {
    Album,
    Artist,
    Crate,
    Excluded,
    Genre,
    Label,
    Missing,
    Mood,
    Playlist,
    Requested,
    Spotify,
    Style,
    Suggested,
    Tag,
    Track,
    Work,
}

impl SearchKind {
    pub const ALL: [SearchKind; 16] = [
        Self::Album,
        Self::Artist,
        Self::Crate,
        Self::Excluded,
        Self::Genre,
        Self::Label,
        Self::Missing,
        Self::Mood,
        Self::Playlist,
        Self::Requested,
        Self::Spotify,
        Self::Style,
        Self::Suggested,
        Self::Tag,
        Self::Track,
        Self::Work,
    ];

    /// Its name on the wire and in the library's words' index.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Album => "album",
            Self::Artist => "artist",
            Self::Crate => "crate",
            Self::Excluded => "excluded",
            Self::Genre => "genre",
            Self::Label => "label",
            Self::Missing => "missing",
            Self::Mood => "mood",
            Self::Playlist => "playlist",
            Self::Requested => "requested",
            Self::Spotify => "spotify",
            Self::Style => "style",
            Self::Suggested => "suggested",
            Self::Tag => "tag",
            Self::Track => "track",
            Self::Work => "work",
        }
    }

    /// The kind a name asked for is; none for a name no search finds.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == name)
    }
}

/// Its name, as a crate's subject names a word's kind (`crate:<kind>:<word>`).
impl std::fmt::Display for SearchKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One kind's results: how many it matches in all, and those shown.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "SearchGroup"))]
#[cfg_attr(test, ts(export))]
pub struct Group {
    pub total: usize,
    pub items: Vec<Item>,
}

/// What `GET /api/search` answers: the words, each kind's group, and the kinds merged for Top results.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "SearchAnswer"))]
#[cfg_attr(test, ts(export))]
pub struct Answer {
    pub q: String,
    pub groups: BTreeMap<SearchKind, Group>,
    pub top: Vec<Item>,
}

/// Why a result is there: what it matched on (`name`, `artist`, `album`, `track`), the text, and how many.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "SearchMatched"))]
#[cfg_attr(test, ts(export))]
pub struct Matched {
    pub on: &'static str,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub count: Option<u32>,
}

/// One result, the same shape for every kind.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "SearchItem"))]
#[cfg_attr(test, ts(export))]
pub struct Item {
    pub kind: SearchKind,
    /// What the panel opens: `album:cratarr/<id>`, `artist:cratarr/<name>`, `playlist:<id>`, `crate:<id>`,
    /// `crate:genre:<name>`; a track its album's.
    pub subject: String,
    pub title: String,
    pub sub: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub cover: Option<String>,
    /// A track's own id, to play it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub track: Option<String>,
    /// An album's artist where the panel needs it apart from `sub`: one not in the library, to look for on Bandcamp.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub artist: Option<String>,
    /// A track's album and its id, and its length (0.12: the page opens a track's own menu from a search hit, and
    /// no longer reads them out of `sub`, which a name holding " · " broke).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album_id: Option<String>,
    /// Its record's type and secondary types as the Library list serves them (GOTO.S1): a track's Go to names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<String>>", optional))]
    pub album_secondary: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub duration_secs: Option<u64>,
    /// A missing album's page on Bandcamp where an open of it found one lately (0.9.5).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub bandcamp: Option<String>,
    /// A missing album's open request (0.9.5): wanted, or coming and how far.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub request: Option<super::requests_base::Mark>,
    /// Why Cratarr knows an album not in the library (0076, the indexed universe): "Missing from <artist>", "On your
    /// Spotify", "Suggested", "Requested"; one album once, its reasons together.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<String>>", optional))]
    pub known: Vec<String>,
    /// A classical record's, or its track's, composers (0.10); a record found by its composer says so in `matched`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<cratarr_store::source::ComposerRef>>", optional))]
    pub composers: Vec<cratarr_store::source::ComposerRef>,
    /// An artist's library id (`ar-…`; 0.11, quick crates: what a Sounds like is seeded with from a search hit).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub id: Option<String>,
    /// An artist's number for their name (C55, G5): the page shows "Name (n)" where a list holds two of a name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub number: Option<i64>,
    /// An artist's one picture (SCENARIOS-DC3 PIC.2), filled by the route from the artist store; its `cover` that field's address
    /// alone (none for the stand-in). None for every other kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub picture: Option<cratarr_domain::artist::Picture>,
    /// How many editions of one album a record's item stands for, its own among them (F12.1, `app::editions`); none: one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub editions: Option<u32>,
    pub score: f32,
    pub matched: Vec<Matched>,
}
