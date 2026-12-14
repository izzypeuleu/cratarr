//! The ids, each a type of its own (0.19's first half, SCENARIOS-S3 I1): an account, a record, a track, an artist, a label, a
//! library folder, a playlist, a crate, what gathers an album's files and its key to match by (I6). Nothing uses them yet; each crate takes them in its turn (I2-I6), bottom-up from the store.
//!
//! - **The number, not its wire form:** a record is its catalogue number; `al-<n>` is how the OpenSubsonic API and the pages name
//!   it ([`RecordId::served`]), and each edge says its own form. No serde here for that reason, but where one form is kept
//!   everywhere: an account's name (I2.0), a folder's number (I4: an arrival's state keeps the library it went into), a crate's
//!   id and an album's key as their text (I6: the undo journal, a request and a suggestion keep them).
//! - **No SQL here** (the owner 2026-11-30: the domain stays pure): the store, the one part that talks to the databases, writes
//!   an id's plain value (`as_str`, `number`) and reads it back (`from_raw`) at its own edge.
//! - **Read as today:** each `of_served` reads exactly what the server's parser reads now (`library::ids::record_number`,
//!   `artist_number`, `label_number`; the rules' `track_of`; userdata's `playlists::is_id`), so taking the types in changes no
//!   answer; those parsers become these in their turn (I3, I5, I6).
//! - **A folder's two numbers:** its id for life ([`FolderId`]), and where its rows lie now ([`FolderKey`]): its id while in use,
//!   a negative row of its own while parked (its id for life kept in that row's `home`, the catalogue's `set_folders`).
//! - **No title, no name** is an id: an album's title and an artist's name stay strings.

use cratarr_rules::ids::{ALBUM, ARTIST};

/// What a label's served id starts with (0100): a number for life, as an artist's.
pub const LABEL: &str = "la-";

/// The number in `id` after `prefix`, where it is one for life: 1 to 15 digits, nothing else (a hash from before 0.16 is 22
/// letters and digits, and names none).
fn for_life(id: &str, prefix: &str) -> Option<i64> {
    let digits = id.strip_prefix(prefix)?;
    ((1..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok()).flatten()
}

/// An account, by its name (the users' table's key).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct AccountId(String);

impl AccountId {
    /// The account named `name`, as the access check or a row read has it. Only where an id comes in (I2's end: the access check,
    /// the users' rows, a route's path).
    pub fn from_raw(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for AccountId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// An id that is a catalogue number for life, served with a prefix: a record (`al-`), an artist (`ar-`), a label (`la-`). Where a
/// row or a kept value carries one, its wire form is its number, as the catalogue's; the API's form is [`served`](Self::served).
macro_rules! numbered {
    ($(#[$doc:meta])* $name:ident, $prefix:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
        #[serde(transparent)]
        pub struct $name(i64);

        impl $name {
            /// The one the catalogue numbers `n`. Only where an id comes in (a row read, a route's path).
            pub fn from_raw(n: i64) -> Self {
                Self(n)
            }

            /// Its catalogue number.
            pub fn number(self) -> i64 {
                self.0
            }

            /// Its id as the API serves it.
            pub fn served(self) -> String {
                format!("{}{}", $prefix, self.0)
            }

            /// The one a served id names, where it is one for life of this kind; another kind's, or a hash, is none.
            pub fn of_served(id: &str) -> Option<Self> {
                for_life(id, $prefix).map(Self)
            }
        }
    };
}

numbered!(
    /// A record (0100): what the lists call an album, whatever copies it has and wherever they lie.
    RecordId,
    ALBUM
);
numbered!(
    /// An artist: one name one artist until references split them.
    ArtistId,
    ARTIST
);
numbered!(
    /// A label.
    LabelId,
    LABEL
);

/// A track (decision 0011): Cratarr's own id for a song, for life, whichever file holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrackId(i64);

impl TrackId {
    pub fn from_raw(n: i64) -> Self {
        Self(n)
    }

    pub fn number(self) -> i64 {
        self.0
    }

    /// Its song's id as the API serves it (`tr-<n>`).
    pub fn served(self) -> String {
        cratarr_rules::ids::song(self.0)
    }

    /// The track a song id names, as the rules read one (`track_of`: any number after `tr-`, as Rust reads an `i64`).
    pub fn of_served(id: &str) -> Option<Self> {
        cratarr_rules::ids::track_of(id).map(Self)
    }
}

/// A library folder's id for life (0101 point 1): kept while it is parked, so it comes back as itself. Never an artist's, though
/// both are numbers (I4, I5):
///
/// ```
/// use cratarr_domain::ids::{ArtistId, FolderId};
/// let artist: ArtistId = ArtistId::from_raw(3);
/// let folder: FolderId = FolderId::from_raw(3);
/// assert_eq!(artist.number(), folder.number());
/// ```
///
/// ```compile_fail
/// use cratarr_domain::ids::{ArtistId, FolderId};
/// let artist: ArtistId = FolderId::from_raw(3);
/// ```
///
/// ```compile_fail
/// use cratarr_domain::ids::{ArtistId, FolderId};
/// fn artist_page(_: ArtistId) {}
/// artist_page(FolderId::from_raw(3));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct FolderId(i64);

impl FolderId {
    pub const fn from_raw(n: i64) -> Self {
        Self(n)
    }

    pub const fn number(self) -> i64 {
        self.0
    }
}

/// Where a folder's rows lie now, as every table by folder and path keys them: a folder in use under its id, a parked one under a
/// negative row of its own. Its wire form is its number, as a folder's is. Its default is the first folder's rows (a row struct's
/// default, as its tests build one).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct FolderKey(i64);

impl FolderKey {
    /// The key a row holds.
    pub const fn of_row(n: i64) -> Self {
        Self(n)
    }

    /// The key of a folder in use.
    pub const fn in_use(folder: FolderId) -> Self {
        Self(folder.0)
    }

    pub fn number(self) -> i64 {
        self.0
    }

    /// Whether its rows lie under a parked folder (not on the server).
    pub fn is_parked(self) -> bool {
        self.0 < 0
    }

    /// The folder in use these rows are under; none while parked (its id for life is in the parked row's `home`).
    pub fn folder(self) -> Option<FolderId> {
        (!self.is_parked()).then_some(FolderId(self.0))
    }
}

/// A playlist: `pl-` and 12 hex digits, kept through a rename.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlaylistId(String);

impl PlaylistId {
    /// The playlist `id` names, where it has a playlist's id's shape (userdata's `playlists::is_id`).
    pub fn of_served(id: &str) -> Option<Self> {
        id.strip_prefix("pl-").is_some_and(|h| h.len() == 12 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| Self(id.to_string()))
    }

    /// The playlist `id` names, as its row has it (the store's edge, I6).
    pub fn from_raw(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A playlist's key in Cratarr's own records and to every client (the store's `key`, decision 0101): its id, or, for a name no
/// playlist ever had, that name, which nothing is kept for (I6: kept as it was, each place it reaches said where it is read).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PlaylistKey {
    Id(PlaylistId),
    Unmade(String),
}

impl PlaylistKey {
    /// Its text, as it was kept and sent before it had a type: the id, or the name.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Id(id) => id.as_str(),
            Self::Unmade(name) => name,
        }
    }

    /// The id, where the playlist was made.
    pub fn id(&self) -> Option<&PlaylistId> {
        match self {
            Self::Id(id) => Some(id),
            Self::Unmade(_) => None,
        }
    }
}

/// What is asked of the playlists (a route's path, Play On, a Subsonic id from before 0.16): a playlist's id, else a name, the
/// asking account's own or another's as `owner/name` (decision 0051). Read once, where it is reached (I6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistRef {
    Id(PlaylistId),
    Named { owner: Option<String>, name: String },
}

impl PlaylistRef {
    /// `asked` read: an id where it has an id's shape (`PlaylistId::of_served`), else a name, `owner/name` at its first `/`.
    pub fn parse(asked: &str) -> Self {
        match PlaylistId::of_served(asked) {
            Some(id) => Self::Id(id),
            None => match asked.split_once('/') {
                Some((owner, name)) => Self::Named { owner: Some(owner.to_string()), name: name.to_string() },
                None => Self::Named { owner: None, name: asked.to_string() },
            },
        }
    }
}

/// A crate: `c` and a number from the clock, or one of the crates every account has by name (Second chance, the unlisted).
/// Serde as its text: the undo journal keeps it (I6). Never a playlist's, though both are text (I6):
///
/// ```
/// use cratarr_domain::ids::{CrateId, PlaylistId};
/// let playlist = PlaylistId::of_served("pl-0123456789ab").unwrap();
/// let crate_id = CrateId::from_raw("c1733561234");
/// assert_ne!(playlist.as_str(), crate_id.as_str());
/// ```
///
/// ```compile_fail
/// use cratarr_domain::ids::{CrateId, PlaylistId};
/// let crate_id: CrateId = PlaylistId::of_served("pl-0123456789ab").unwrap();
/// ```
///
/// ```compile_fail
/// use cratarr_domain::ids::{CrateId, PlaylistId};
/// fn crate_page(_: &CrateId) {}
/// crate_page(&PlaylistId::of_served("pl-0123456789ab").unwrap());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct CrateId(String);

impl CrateId {
    /// The crate `id` names, as a row or a route's path has it.
    pub fn from_raw(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What gathers one folder's files of an album (SCENARIOS-S3 I6): the hash of its persistent id there (`library::ids::album`,
/// `album_at`), which was the album's id until 0.16 and is written `al-` too, or a placed copy's folder. Never a record's id
/// ([`RecordId`]): the type keeps the two apart, and neither becomes the other.
///
/// ```
/// use cratarr_domain::ids::{AlbumGroup, RecordId};
/// let (group, record) = (AlbumGroup::from_raw("al-5vcUvYmuWJAgyxLXEUmaPz"), RecordId::from_raw(12));
/// assert_ne!(group.as_str(), record.served().as_str());
/// ```
///
/// ```compile_fail
/// use cratarr_domain::ids::{AlbumGroup, RecordId};
/// let record: RecordId = AlbumGroup::from_raw("al-5vcUvYmuWJAgyxLXEUmaPz");
/// ```
///
/// ```compile_fail
/// use cratarr_domain::ids::{AlbumGroup, RecordId};
/// let group: AlbumGroup = RecordId::from_raw(12).into();
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AlbumGroup(String);

impl AlbumGroup {
    /// The group `group` names, as its maker writes it or a row from before 0.16 kept it.
    pub fn from_raw(group: impl Into<String>) -> Self {
        Self(group.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An album's key to match by (SCENARIOS-S3 I6): its MusicBrainz release group, else its artist's and its title's keys
/// (`key(artist)|key(title)`). What a request, a Discover suggestion and its answer, and a Bandcamp find are kept by; written as
/// it is kept (serde as its text). Never an [`AlbumGroup`] nor a [`RecordId`].
///
/// ```
/// use cratarr_domain::ids::{AlbumGroup, AlbumKey};
/// assert_eq!(AlbumKey::of(None, "Björk", "Post").as_str(), "björk|post");
/// assert_eq!(AlbumKey::of(Some("f1a2"), "Björk", "Post"), AlbumKey::group("f1a2"));
/// assert_ne!(AlbumKey::from_raw("al-x").as_str(), AlbumGroup::from_raw("al-y").as_str());
/// ```
///
/// ```compile_fail
/// use cratarr_domain::ids::{AlbumGroup, AlbumKey};
/// let key: AlbumKey = AlbumGroup::from_raw("al-5vcUvYmuWJAgyxLXEUmaPz");
/// ```
///
/// ```compile_fail
/// use cratarr_domain::ids::{AlbumKey, RecordId};
/// let key: AlbumKey = RecordId::from_raw(12).into();
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct AlbumKey(String);

impl AlbumKey {
    /// The key of an album by its release group where one is given, else by its names.
    pub fn of(release_group: Option<&str>, artist: &str, title: &str) -> Self {
        release_group.map_or_else(|| Self::named(artist, title), Self::group)
    }

    /// The key of an album known by its release group.
    pub fn group(release_group: &str) -> Self {
        Self(release_group.to_string())
    }

    /// The key of an album known by its names only.
    pub fn named(artist: &str, title: &str) -> Self {
        Self(format!("{}|{}", cratarr_rules::names::key(artist), cratarr_rules::names::key(title)))
    }

    /// The key `key` names, as a row kept it or a route's path has it.
    pub fn from_raw(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
