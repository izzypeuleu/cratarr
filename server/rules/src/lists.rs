//! Lists by kind (DOMAIN-CORE §9 and C.6; SCENARIOS-DC2 LI1–LI5): per kind of object, its groups in their order, the states each
//! holds, how its items are ordered inside, and whether it folds. One declaration, read by the server's answers and the page alike
//! (`index.wasm`): no list draws a group of its own, and a held item stays in its state's group (LI2).
//!
//! - **Soulseek's list** (the owner, on production 0.17.0, 2026-11-20: "something that is being looked for is not on its way; it
//!   should be in a different section at the top"): Looking for it, Found, On its way (only what is really coming), Not found yet,
//!   Stuck, and Done folded at the end, newest first, for good (OQ-DC2-1 (a)): nothing is cleared by hand.
//! - **Requests' list** (F22, SB9): the open ones first, then Done folded, newest first. Its count is the open ones'.
//!
//! A state is named as the server's views name it (`is`, snake case).

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A group of a list: its id, its title, the states it holds, whether it starts folded, and whether its newest come first (else its
/// oldest asked first).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Group {
    pub id: &'static str,
    pub title: &'static str,
    pub states: &'static [&'static str],
    pub folded: bool,
    pub newest_first: bool,
}

/// A kind's list: its groups in order, its filters and its orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct List {
    pub kind: &'static str,
    pub groups: &'static [Group],
    pub filters: &'static [&'static str],
    pub orders: &'static [&'static str],
}

const fn group(id: &'static str, title: &'static str, states: &'static [&'static str]) -> Group {
    Group { id, title, states, folded: false, newest_first: false }
}

const fn done(states: &'static [&'static str]) -> Group {
    Group { id: "done", title: "Done", states, folded: true, newest_first: true }
}

/// Soulseek's list (LI1): Looking for it, Found, On its way, Not found yet, Stuck, Done.
pub const SOULSEEK: List = List {
    kind: "soulseek",
    groups: &[
        group("looking", "Looking for it", &["searching"]),
        group("found", "Found", &["found"]),
        group("on_its_way", "On its way", &["picked", "fetching", "fetched", "checking", "placing"]),
        group("not_found_yet", "Not found yet", &["waiting"]),
        group("stuck", "Stuck", &["stuck"]),
        done(&["placed"]),
    ],
    filters: &[],
    orders: &["asked"],
};

/// Requests' list (LI4): the open ones first (waiting, found, fetching, arrived for review), then Done folded, newest first.
pub const REQUESTS: List = List {
    kind: "request",
    groups: &[
        group("waiting", "Waiting", &["waits", "looking", "not_found_yet", "stuck", "switched_off", "held"]),
        group("found", "Found", &["waits_for_pick"]),
        group("fetching", "On its way", &["fetching", "fetched", "checking", "placing", "partly"]),
        group("arrived", "Arrived", &["arrived"]),
        done(&["delivered", "rejected", "taken_back", "asked_twice", "merged", "declined", "done"]),
    ],
    filters: &["standing", "fetcher", "mine"],
    orders: &["asked", "delivered"],
};

/// The group of `list` that holds `state`, where one does.
pub fn group_of(list: &List, state: &str) -> Option<&'static Group> {
    list.groups.iter().find(|g| g.states.contains(&state))
}

/// Items in their groups (LI1): each in the one group of its state, the groups in the list's order and none empty; inside a group by
/// when each was asked, oldest first, or newest first where the group says so (Done). `state` names an item's state, `at` its time.
pub fn grouped<'a, T>(list: &List, items: &'a [T], state: impl Fn(&T) -> &str, at: impl Fn(&T) -> i64) -> Vec<(&'static Group, Vec<&'a T>)> {
    let mut out: Vec<(&'static Group, Vec<&'a T>)> = Vec::new();
    for g in list.groups {
        let mut of: Vec<&T> = items.iter().filter(|i| g.states.contains(&state(i))).collect();
        if of.is_empty() {
            continue;
        }
        of.sort_by_key(|i| at(i));
        if g.newest_first {
            of.reverse();
        }
        out.push((g, of));
    }
    out
}

/// How many of a list's items count (SB9): those outside its folded Done, never a done or no-longer-wanted one.
pub fn counted<T>(list: &List, items: &[T], state: impl Fn(&T) -> &str) -> usize {
    items.iter().filter(|i| group_of(list, state(i)).is_some_and(|g| !g.folded)).count()
}

// ---- Each kind's list, as data (SCENARIOS-DC1b LK1; DOMAIN-CORE §9) ----
//
// For the record, track, playlist and crate kinds (and the lists from no library that have a Filter sheet: Discover, Spotify): their
// conditions, switches, orders and views, written to shared/lists.json for the page's and the device's tests. The server's filter
// and the page read only this table: a switch, an order or its word is never written twice. The request and Soulseek kinds are
// DC2's above; the artist and label kinds DC3's (the artist kind's switches are here as the Library's Artists view has them today).

/// A list's switch: its key, its word (the chip's), the section it sits in. `invert`: shown on while the key is not kept (a source
/// to include, the key leaving it out). `incoming`: only where a library is used as Incoming. `device`: only the device answers it
/// (what it holds is no word of Cratarr's), so the server never takes it. `hides`: on, it leaves out what it names (a leave-out, a
/// source left out, Hide …); else it keeps only what it names (… only, 4 stars and up, Available offline): the one engine (LK4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Switch {
    pub key: &'static str,
    pub word: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<&'static str>,
    #[serde(skip_serializing_if = "no")]
    pub invert: bool,
    #[serde(skip_serializing_if = "no")]
    pub incoming: bool,
    #[serde(skip_serializing_if = "no")]
    pub device: bool,
    #[serde(skip_serializing_if = "no")]
    pub hides: bool,
}

fn no(b: &bool) -> bool {
    !*b
}

const fn switch(key: &'static str, word: &'static str) -> Switch {
    Switch { key, word, section: None, invert: false, incoming: false, device: false, hides: false }
}

/// A switch that leaves out what it names (Hide …).
const fn hide(key: &'static str, word: &'static str) -> Switch {
    Switch { hides: true, ..switch(key, word) }
}

const fn left_out(key: &'static str, word: &'static str) -> Switch {
    Switch { section: Some("Leave out"), ..hide(key, word) }
}

/// A kind's order keys as one closed type (0.19's one table for every order and column): every key the kind's orders and its places'
/// own orders name, each as the page names it, so a key the table does not hold is never written on either side. `ALL` in the
/// declaration's order; `as_str`, its name.
macro_rules! order_keys {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $key:literal),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
        #[cfg_attr(all(test, feature = "ts"), ts(export))]
        pub enum $name {
            $(#[serde(rename = $key)] $variant,)*
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant,)*];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $key,)*
                }
            }
        }
    };
}

order_keys! {
    /// The record's orders (the Library's, an artist's records, a label's, Downloads').
    RecordOrderKey {
        Artist = "artist",
        Title = "title",
        Year = "year",
        Added = "added",
        Plays = "plays",
        Played = "played",
        Rating = "rating",
        Quality = "quality",
        Tracks = "tracks",
        Length = "length",
        // The Library's while words are typed (`Place::searched`): the one rank search scores records by. A plain comment: the
        // macro takes no attributes, and a doc comment is one.
        BestMatch = "bestMatch",
    }
}

order_keys! {
    /// The track's orders (every list of tracks: a playlist's, an album's, an artist's, a crate's, and what a crate is asked in), and
    /// its places' own, a playlist's or a crate's order as made and a crate's Best match.
    TrackOrderKey {
        Own = "own",
        Title = "title",
        Artist = "artist",
        AlbumArtist = "albumArtist",
        Album = "album",
        Year = "year",
        Track = "track",
        Length = "length",
        Tempo = "tempo",
        Plays = "plays",
        LastPlayed = "lastPlayed",
        Added = "added",
        BestMatch = "bestMatch",
    }
}

/// Its own, as made and newest first, where nothing is said: what Home's shelf, a download, Home Assistant and voice take, asking no
/// one's taste.
impl Default for TrackOrderKey {
    fn default() -> Self {
        TrackOrderKey::Own
    }
}

impl TrackOrderKey {
    /// What every crate opens on when the page or a play names no order (decision 0094 as amended: every crate opens on Best match).
    pub fn opened() -> Self {
        TrackOrderKey::BestMatch
    }
}

order_keys! {
    /// The playlist's orders (the Playlists page's), and Add to playlist's own, Ticked first.
    PlaylistOrderKey {
        Name = "name",
        Tracks = "tracks",
        Length = "length",
        LastPlayed = "lastPlayed",
        Missing = "missing",
        Playing = "playing",
    }
}

order_keys! {
    /// The crate's orders (the Crates page's), and its own, As made.
    CrateOrderKey {
        Own = "own",
        Name = "name",
        Tracks = "tracks",
        Length = "length",
        Unplayed = "unplayed",
        NewWeek = "newWeek",
    }
}

order_keys! {
    /// The artist's orders (the Library's Artists and Classical composers).
    ArtistOrderKey {
        Name = "name",
        Records = "records",
    }
}

/// An order of a list: its key, its word, and whether it starts most (or newest, or best) first when chosen (`down`); the list's
/// arrow still turns it round.
///
/// Only this table makes one (0.19's one table, G1's server half): its private `table` field lets no code outside this module
/// write an order, so the compiler holds what a scan of the sources once did.
///
/// ```compile_fail
/// use cratarr_rules::lists::{Order, OrderKey};
/// fn written(key: OrderKey) -> Order { Order { key, word: "By hand", down: false, reads: None, table: () } }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Order {
    pub key: OrderKey,
    pub word: &'static str,
    pub down: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reads: Option<Reads>,
    #[serde(skip)]
    table: (),
}

/// What an order reads beside the list's own rows: how the account used each item (a shared view has none to offer), or facts
/// read after the list (a playlist's length and when it was last played).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reads {
    Use,
    Facts,
}

/// An order's key, of its kind's type; written as its name alone, so lists.json says what it said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum OrderKey {
    Record(RecordOrderKey),
    Track(TrackOrderKey),
    Playlist(PlaylistOrderKey),
    Crate(CrateOrderKey),
    Artist(ArtistOrderKey),
}

impl OrderKey {
    pub const fn as_str(self) -> &'static str {
        match self {
            OrderKey::Record(k) => k.as_str(),
            OrderKey::Track(k) => k.as_str(),
            OrderKey::Playlist(k) => k.as_str(),
            OrderKey::Crate(k) => k.as_str(),
            OrderKey::Artist(k) => k.as_str(),
        }
    }
}

impl Order {
    /// Its key's name, as the page and lists.json say it.
    pub const fn key_name(self) -> &'static str {
        self.key.as_str()
    }
}

const fn up(key: OrderKey, word: &'static str) -> Order {
    Order { key, word, down: false, reads: None, table: () }
}

const fn most(key: OrderKey, word: &'static str) -> Order {
    Order { key, word, down: true, reads: None, table: () }
}

/// A kind of list: whether its items hold tracks the Filter sheet's conditions test (the crate axes), its switches, its orders and
/// its views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Kind {
    pub kind: &'static str,
    pub conditions: bool,
    pub switches: &'static [Switch],
    pub orders: &'static [Order],
    pub views: &'static [&'static str],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<Columns>,
}

/// A kind's columns where its list shows as a table (decision 0042), in their first order, and the key the owner's own order of
/// them is kept under in the preferences (`saved_as`; 0.20's settings move renames it with the rest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Columns {
    pub saved_as: &'static str,
    pub list: &'static [Column],
}

/// A column: its id, its word, the least width it needs (px), set to the end (`end`: a number) or taking a share of the room a row
/// has left (`grow`: a name), and the order it stands for where a tap on it orders the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Column {
    pub id: &'static str,
    pub word: &'static str,
    pub width: u16,
    #[serde(skip_serializing_if = "no")]
    pub end: bool,
    #[serde(skip_serializing_if = "no")]
    pub grow: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<OrderKey>,
}

/// A place a list is seen in: its kind, and the order of its own that comes before its kind's, where it has one (a playlist's
/// own order, an album's, a crate's best match). `offers`: where the place takes only some of its kind's orders, those and its
/// own, in the order it shows them (Add to playlist: no facts to order by); none, every one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Place {
    pub place: &'static str,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<Order>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub offers: &'static [OrderKey],
    /// The order offered, and opened on, while words are typed (the owner: Best match, the Library's records only); none where
    /// the place has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub searched: Option<Order>,
}

/// The device's own switch: what it holds (lib/listFilter's `here`).
pub const HERE: &str = "here";

const FAVOURITES: Switch = switch("favourites", "Favourites only");
const UNPLAYED: Switch = switch("unplayed", "Unplayed only");
const TOP_RATED: Switch = switch("topRated", "4 stars and up");
const AVAILABLE_OFFLINE: Switch = Switch { device: true, ..switch(HERE, "Available offline") };

/// A source a list draws on, on unless left out (Discover's).
const fn source(key: &'static str, word: &'static str) -> Switch {
    Switch { section: Some("Sources"), invert: true, ..hide(key, word) }
}

/// The record's orders (the Library's, pageView's ALBUM_ORDERS): how it was used, its quality and its size start most first.
const RECORD_ORDERS: &[Order] = &[
    up(OrderKey::Record(RecordOrderKey::Artist), "Artist"),
    up(OrderKey::Record(RecordOrderKey::Title), "Title"),
    up(OrderKey::Record(RecordOrderKey::Year), "Year"),
    up(OrderKey::Record(RecordOrderKey::Added), "Added"),
    Order { reads: Some(Reads::Use), ..most(OrderKey::Record(RecordOrderKey::Plays), "Plays") },
    Order { reads: Some(Reads::Use), ..most(OrderKey::Record(RecordOrderKey::Played), "Last played") },
    Order { reads: Some(Reads::Use), ..most(OrderKey::Record(RecordOrderKey::Rating), "Rating") },
    most(OrderKey::Record(RecordOrderKey::Quality), "Quality"),
    most(OrderKey::Record(RecordOrderKey::Tracks), "Tracks"),
    most(OrderKey::Record(RecordOrderKey::Length), "Length"),
];

/// The kinds, each once (DOMAIN-CORE §9's table). Discover's and Spotify's leave-outs say the had rule's words (LK4); their keys stay
/// as kept until UG1's step moves them.
pub const KINDS: [Kind; 7] = [
    Kind {
        kind: "record",
        conditions: true,
        switches: &[FAVOURITES, UNPLAYED, TOP_RATED, AVAILABLE_OFFLINE],
        orders: RECORD_ORDERS,
        views: &["rows", "grid", "table", "flow"],
        columns: Some(Columns {
            saved_as: "albums",
            list: &[
                Column { id: "year", word: "Year", width: 48, end: true, grow: false, order: Some(OrderKey::Record(RecordOrderKey::Year)) },
                Column { id: "tracks", word: "Tracks", width: 52, end: true, grow: false, order: Some(OrderKey::Record(RecordOrderKey::Tracks)) },
                Column { id: "length", word: "Length", width: 64, end: true, grow: false, order: Some(OrderKey::Record(RecordOrderKey::Length)) },
                Column { id: "added", word: "Added", width: 96, end: false, grow: false, order: Some(OrderKey::Record(RecordOrderKey::Added)) },
                Column { id: "plays", word: "Plays", width: 52, end: true, grow: false, order: Some(OrderKey::Record(RecordOrderKey::Plays)) },
                Column { id: "lastPlayed", word: "Last played", width: 96, end: false, grow: false, order: Some(OrderKey::Record(RecordOrderKey::Played)) },
                Column { id: "quality", word: "Quality", width: 120, end: false, grow: false, order: Some(OrderKey::Record(RecordOrderKey::Quality)) },
                Column { id: "rating", word: "Rating", width: 76, end: false, grow: false, order: Some(OrderKey::Record(RecordOrderKey::Rating)) },
            ],
        }),
    },
    Kind {
        kind: "track",
        conditions: true,
        switches: &[FAVOURITES, UNPLAYED, hide("missing", "Hide missing tracks"), AVAILABLE_OFFLINE],
        orders: &[
            up(OrderKey::Track(TrackOrderKey::Title), "Title"),
            up(OrderKey::Track(TrackOrderKey::Artist), "Artist"),
            up(OrderKey::Track(TrackOrderKey::AlbumArtist), "Album artist"),
            up(OrderKey::Track(TrackOrderKey::Album), "Album"),
            up(OrderKey::Track(TrackOrderKey::Year), "Year"),
            up(OrderKey::Track(TrackOrderKey::Track), "Track number"),
            most(OrderKey::Track(TrackOrderKey::Length), "Length"),
            up(OrderKey::Track(TrackOrderKey::Tempo), "Tempo"),
            most(OrderKey::Track(TrackOrderKey::Plays), "Plays"),
            most(OrderKey::Track(TrackOrderKey::LastPlayed), "Last played"),
            most(OrderKey::Track(TrackOrderKey::Added), "Added"),
        ],
        views: &["rows", "columns"],
        columns: Some(Columns {
            saved_as: "tracks",
            list: &[
                Column { id: "album", word: "Album", width: 200, end: false, grow: true, order: Some(OrderKey::Track(TrackOrderKey::Album)) },
                Column { id: "tempo", word: "Tempo", width: 56, end: true, grow: false, order: Some(OrderKey::Track(TrackOrderKey::Tempo)) },
                Column { id: "plays", word: "Plays", width: 52, end: true, grow: false, order: Some(OrderKey::Track(TrackOrderKey::Plays)) },
                Column { id: "lastPlayed", word: "Last played", width: 96, end: false, grow: false, order: Some(OrderKey::Track(TrackOrderKey::LastPlayed)) },
                Column { id: "added", word: "Added", width: 96, end: false, grow: false, order: Some(OrderKey::Track(TrackOrderKey::Added)) },
                Column { id: "year", word: "Year", width: 48, end: true, grow: false, order: Some(OrderKey::Track(TrackOrderKey::Year)) },
                Column { id: "albumArtist", word: "Album artist", width: 160, end: false, grow: true, order: Some(OrderKey::Track(TrackOrderKey::AlbumArtist)) },
            ],
        }),
    },
    Kind {
        kind: "playlist",
        conditions: true,
        switches: &[FAVOURITES, switch("mine", "Mine only")],
        orders: &[
            up(OrderKey::Playlist(PlaylistOrderKey::Name), "Name"),
            most(OrderKey::Playlist(PlaylistOrderKey::Tracks), "Tracks"),
            Order { reads: Some(Reads::Facts), ..most(OrderKey::Playlist(PlaylistOrderKey::Length), "Length") },
            Order { reads: Some(Reads::Facts), ..most(OrderKey::Playlist(PlaylistOrderKey::LastPlayed), "Last played") },
            most(OrderKey::Playlist(PlaylistOrderKey::Missing), "Missing"),
        ],
        views: &["chips", "table"],
        columns: Some(Columns {
            saved_as: "playlists",
            list: &[
                Column { id: "length", word: "Length", width: 72, end: true, grow: false, order: Some(OrderKey::Playlist(PlaylistOrderKey::Length)) },
                Column { id: "genres", word: "Genres", width: 180, end: false, grow: true, order: None },
                Column { id: "lastPlayed", word: "Last played", width: 96, end: false, grow: false, order: Some(OrderKey::Playlist(PlaylistOrderKey::LastPlayed)) },
                Column { id: "changed", word: "Changed", width: 96, end: false, grow: false, order: None },
                Column { id: "unplayed", word: "Unplayed", width: 72, end: true, grow: false, order: None },
                Column { id: "missing", word: "Missing", width: 64, end: true, grow: false, order: Some(OrderKey::Playlist(PlaylistOrderKey::Missing)) },
            ],
        }),
    },
    Kind {
        kind: "crate",
        conditions: true,
        switches: &[hide("no-built-in", "Hide built-in crates")],
        orders: &[
            up(OrderKey::Crate(CrateOrderKey::Name), "Name"),
            most(OrderKey::Crate(CrateOrderKey::Tracks), "Tracks"),
            most(OrderKey::Crate(CrateOrderKey::Length), "Length"),
            most(OrderKey::Crate(CrateOrderKey::Unplayed), "Unplayed"),
            most(OrderKey::Crate(CrateOrderKey::NewWeek), "New this week"),
        ],
        views: &["chips", "table"],
        columns: None,
    },
    // DC3's kind; its switches as the Library's Artists view has them today.
    Kind {
        kind: "artist",
        conditions: false,
        switches: &[FAVOURITES, UNPLAYED, TOP_RATED],
        orders: &[up(OrderKey::Artist(ArtistOrderKey::Name), "Name"), most(OrderKey::Artist(ArtistOrderKey::Records), "Records")],
        views: &["cards", "rows"],
        columns: Some(Columns {
            saved_as: "composers",
            list: &[
                Column { id: "records", word: "Records", width: 64, end: true, grow: false, order: Some(OrderKey::Artist(ArtistOrderKey::Records)) },
            ],
        }),
    },
    Kind {
        kind: "discover",
        conditions: false,
        switches: &[
            source("no-source:ListenBrainz", "ListenBrainz"),
            source("no-source:Last.fm", "Last.fm"),
            source("no-source:MusicBrainz", "MusicBrainz"),
            left_out("no-favourite-artists", "Favourite artists"),
            left_out("no-library-artists", "In your library"),
            left_out("no-unplayable", "Unplayable"),
            left_out("no-monitored", "Requested"),
        ],
        orders: &[],
        views: &[],
        columns: None,
    },
    Kind {
        kind: "spotify",
        conditions: false,
        switches: &[left_out("no-in", "In your library"), left_out("no-partly", "Partly there"), left_out("no-requested", "Requested")],
        orders: &[],
        views: &[],
        columns: None,
    },
];

const fn at(place: &'static str, kind: &'static str) -> Place {
    Place { place, kind, own: None, offers: &[], searched: None }
}

const fn own(place: &'static str, kind: &'static str, own: Order) -> Place {
    Place { place, kind, own: Some(own), offers: &[], searched: None }
}

/// The places a list is seen in (UG1's, T-DC1b-32: a filter is kept per place), each with its kind and the order of its own.
pub const PLACES: [Place; 15] = [
    Place { searched: Some(up(OrderKey::Record(RecordOrderKey::BestMatch), "Best match")), ..at("library", "record") },
    at("artist_records", "record"),
    at("label", "record"),
    at("downloads", "record"),
    own("playlist", "track", up(OrderKey::Track(TrackOrderKey::Own), "Playlist order")),
    own("album", "track", up(OrderKey::Track(TrackOrderKey::Own), "Track number")),
    own("artist_tracks", "track", up(OrderKey::Track(TrackOrderKey::Own), "Newest album first")),
    own("crate", "track", up(OrderKey::Track(TrackOrderKey::BestMatch), "Best match")),
    at("playlists", "playlist"),
    Place {
        offers: &[OrderKey::Playlist(PlaylistOrderKey::Name), OrderKey::Playlist(PlaylistOrderKey::Tracks), OrderKey::Playlist(PlaylistOrderKey::Playing)],
        ..own("add_to_playlist", "playlist", up(OrderKey::Playlist(PlaylistOrderKey::Playing), "Ticked first"))
    },
    own("crates", "crate", up(OrderKey::Crate(CrateOrderKey::Own), "As made")),
    at("artists", "artist"),
    at("composers", "artist"),
    at("discover", "discover"),
    at("spotify", "spotify"),
];

/// A kind by its name.
pub fn kind(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.kind == name)
}

/// A place by its name.
pub fn place(name: &str) -> Option<&'static Place> {
    PLACES.iter().find(|p| p.place == name)
}

/// The switches the server takes for a kind: its own, but the device's.
pub fn server_switches(kind: &Kind) -> impl Iterator<Item = &'static Switch> + '_ {
    kind.switches.iter().filter(|s| !s.device)
}

/// A switch's word, where the kind has it.
pub fn switch_word(kind: &Kind, key: &str) -> Option<&'static str> {
    kind.switches.iter().find(|s| s.key == key).map(|s| s.word)
}

// ---- One engine for every switch (LK4) ----
//
// Each switch of a list is answered here, by its kind's table: on the server for what Cratarr holds, on the device for what the
// device holds (Available offline, the device alone, Cratarr away too). The asker says what an item is by each switch's key (hearted,
// never played, 4 stars and up, held here, in your library, requested, from a source …); the engine says what leaves it out. No list
// applies a switch of its own after an answer.

/// What the switches on leave an item out by: each one's key, in the kind's order (none: it shows); and those the asker could not
/// answer (`is` none: not held where it asks, as a record's stars on a device), which leave nothing out and are said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Judged<'a> {
    pub out: Vec<&'a str>,
    pub unanswered: Vec<&'a str>,
}

/// Whether an item stays with `sw` on, `is` saying whether the item is what the switch names: one that keeps only what it names
/// keeps it where it is; one that hides what it names keeps it where it is not.
pub fn keeps(sw: &Switch, is: bool) -> bool {
    is != sw.hides
}

/// The one engine (LK4): an item judged by the switches on (`on`, a list's keys as kept) of its kind. `is` answers, by a switch's
/// key, whether the item is what it names, or none where the asker does not hold it. A key the kind has not is refused (its key).
pub fn judge<'a>(kind: &Kind, on: &'a [String], is: impl Fn(&str) -> Option<bool>) -> Result<Judged<'a>, &'a str> {
    let mut judged = Judged::default();
    for key in on {
        let sw = kind.switches.iter().find(|s| s.key == key.as_str()).ok_or(key.as_str())?;
        match is(sw.key) {
            Some(is) if !keeps(sw, is) => judged.out.push(sw.key),
            Some(_) => {}
            None => judged.unanswered.push(sw.key),
        }
    }
    let at = |k: &str| kind.switches.iter().position(|s| s.key == k);
    judged.out.sort_by_key(|k| at(k));
    judged.unanswered.sort_by_key(|k| at(k));
    judged.out.dedup();
    judged.unanswered.dedup();
    Ok(judged)
}

/// Whether an item is left out by the switches on (`on`): one switch the engine leaves it out by is enough (`judge`). A key the kind
/// has not is refused (its key).
pub fn leaves_out<'a>(kind: &Kind, on: &'a [String], is: impl Fn(&str) -> Option<bool>) -> Result<bool, &'a str> {
    judge(kind, on, is).map(|j| !j.out.is_empty())
}

/// A Discover source's switch: `no-source:<source>`.
pub const SOURCE_OUT: &str = "no-source:";

/// What a Discover card is, as its switches read it (LK4): the services that suggested it, whether its artist is one of the account's
/// favourites, whether its artist is in your library (not a new artist), whether it has a page to hear it on (Bandcamp), and whether
/// it is asked for already (wanted in Lidarr, or a request waiting or approved).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Card<'a> {
    pub sources: &'a [String],
    pub favourite: bool,
    pub had: bool,
    pub playable: bool,
    pub requested: bool,
}

/// Whether a Discover card is what a switch of Discover's names (LK4; the page's meanings, Discover.svelte:130-136, moved here), `on`
/// the switches on: a source's names a card only sources left out suggested (one of them this one); Favourite artists a favourite
/// artist's; In your library one whose artist the library has; Unplayable one with no page to hear it on; Requested one asked for
/// already. None: not one of Discover's.
pub fn discover_is(key: &str, card: &Card, on: &[String]) -> Option<bool> {
    if let Some(source) = key.strip_prefix(SOURCE_OUT) {
        let left_out = |s: &String| on.iter().any(|k| k.strip_prefix(SOURCE_OUT) == Some(s.as_str()));
        return Some(card.sources.iter().any(|s| s == source) && card.sources.iter().all(left_out));
    }
    match key {
        "no-favourite-artists" => Some(card.favourite),
        "no-library-artists" => Some(card.had),
        "no-unplayable" => Some(!card.playable),
        "no-monitored" => Some(card.requested),
        _ => None,
    }
}

/// Whether a Spotify list's item, of its status (`in`, `partly`, `requested`, `missing`), is what a switch of Spotify's names (LK4;
/// spotify.svelte.ts:29-34, moved here). None: not one of Spotify's.
pub fn spotify_is(key: &str, status: &str) -> Option<bool> {
    let names = match key {
        "no-in" => "in",
        "no-partly" => "partly",
        "no-requested" => "requested",
        _ => return None,
    };
    Some(status == names)
}

/// Whether a crate is what the Crates page's switch names (LK4; Crates.svelte:48-49, moved here): Hide built-in crates names one
/// built in (a permanent crate, Home's). None: not the Crates page's.
pub fn crate_is(key: &str, built_in: bool) -> Option<bool> {
    (key == "no-built-in").then_some(built_in)
}

// ---- One order rule (LK5, T-DC1b-16) ----
//
// One collation: case and accents aside, numbers in number order, a leading "The" aside. Unknowns last both ways. Ties by artist,
// then title, then id (within an artist by year, then title), turned round with the rest. The same function orders every list:
// each place gives its own facts.

/// What an order reads of an item: its id, its texts and its numbers, each where known (the place works them out: a crate's record
/// its tracks' earliest year, latest added and count there; the Library's the copy that plays under the switch).
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize, Serialize)]
pub struct Facts {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    /// A record's or a track's title, a playlist's or a crate's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// A track's record, and that record's artist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_artist: Option<String>,
    /// A track's place on its record: its disc and number as one (disc × 10,000 + number).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<f64>,
    /// Beats per minute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo: Option<f64>,
    /// An artist's records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub records: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<f64>,
    /// Seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plays: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracks: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unplayed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_week: Option<f64>,
}

/// A text as the one collation reads it: accents and case aside, a leading "The" aside.
pub fn sort_key(s: &str) -> Vec<char> {
    let folded: Vec<char> = crate::names::name_key(&s.chars().map(crate::names::fold).collect::<String>());
    let the: Vec<char> = "the ".chars().collect();
    if folded.len() > the.len() && folded.starts_with(&the) { folded[the.len()..].to_vec() } else { folded }
}

/// Two texts in the one collation: numbers in number order.
pub fn collate(a: &str, b: &str) -> Ordering {
    crate::names::natural_keys(&sort_key(a), &sort_key(b))
}

/// One key of an order: a text (keyed as the one collation reads it) or a number, known or not.
enum Key {
    Text(Option<Vec<char>>),
    Number(Option<f64>),
}

/// Two keys: an unknown after every known one, whichever way round; known ones turned round with `down`.
fn by(a: &Key, b: &Key, down: bool) -> Ordering {
    let known = match (a, b) {
        (Key::Text(Some(x)), Key::Text(Some(y))) => crate::names::natural_keys(x, y),
        (Key::Number(Some(x)), Key::Number(Some(y))) => x.total_cmp(y),
        (Key::Text(x), Key::Text(y)) => return x.is_none().cmp(&y.is_none()),
        (Key::Number(x), Key::Number(y)) => return x.is_none().cmp(&y.is_none()),
        (Key::Text(_), Key::Number(_)) | (Key::Number(_), Key::Text(_)) => Ordering::Equal,
    };
    if down { known.reverse() } else { known }
}

fn text(s: Option<&str>) -> Key {
    Key::Text(s.map(sort_key))
}

/// What an order's field reads of an item. None: no list orders by it (a place's own order is the place's).
fn field_of(field: &str) -> Option<fn(&Facts) -> Key> {
    let read: fn(&Facts) -> Key = match field {
        "artist" => |f| text(f.artist.as_deref()),
        "title" | "name" => |f| text(f.title.as_deref()),
        "album" => |f| text(f.album.as_deref()),
        "albumArtist" => |f| text(f.album_artist.as_deref()),
        "year" => |f| Key::Number(f.year),
        "added" => |f| Key::Number(f.added),
        "length" => |f| Key::Number(f.length),
        "plays" => |f| Key::Number(f.plays),
        "played" | "lastPlayed" => |f| Key::Number(f.played),
        "rating" => |f| Key::Number(f.rating),
        "quality" => |f| Key::Number(f.quality),
        "tracks" => |f| Key::Number(f.tracks),
        "records" => |f| Key::Number(f.records),
        "missing" => |f| Key::Number(f.missing),
        "unplayed" => |f| Key::Number(f.unplayed),
        "newWeek" => |f| Key::Number(f.new_week),
        "track" => |f| Key::Number(f.number),
        "tempo" => |f| Key::Number(f.tempo),
        _ => return None,
    };
    Some(read)
}

/// An item's keys for an order, in turn: the field's, then the ties': by artist (within an artist by year, unknown last), then
/// title, then id.
fn keys(field: &str, read: fn(&Facts) -> Key, f: &Facts) -> Vec<Key> {
    let id = text(Some(f.id.as_str()));
    match field {
        "artist" => vec![read(f), Key::Number(f.year), text(f.title.as_deref()), id],
        "title" | "name" => vec![read(f), text(f.artist.as_deref()), id],
        _ => vec![read(f), text(f.artist.as_deref()), text(f.title.as_deref()), id],
    }
}

/// The places of `items` in their order by `field`, up or `down` (T-DC1b-16): one collation, unknowns last both ways, ties by
/// artist, then title, then id, turned round with the rest. None: a field no list orders by.
pub fn order(field: &str, down: bool, items: &[Facts]) -> Option<Vec<usize>> {
    let read = field_of(field)?;
    let keyed: Vec<Vec<Key>> = items.iter().map(|f| keys(field, read, f)).collect();
    let mut at: Vec<usize> = (0..items.len()).collect();
    at.sort_by(|&a, &b| keyed[a].iter().zip(&keyed[b]).map(|(x, y)| by(x, y, down)).find(|o| o.is_ne()).unwrap_or(Ordering::Equal));
    Some(at)
}

// ---- "A record is on" (LC9) ----

/// Whether a record (or a track) shows with the libraries `on` says are switched on: any of its copies in one, an Incoming copy
/// too (with the kept library off, that is where it is found). `None`: it lies in no library of this server (a list with no
/// libraries, a line that names none), nothing to switch off. A record with no copies (`Some(&[])`, one not had) is in none.
pub fn record_on<L>(libraries: Option<&[L]>, on: impl Fn(&L) -> bool) -> bool {
    libraries.is_none_or(|held| held.iter().any(on))
}

// ---- What the page asks of them (LO1, LK5, LC9: the page through the wasm, as the device runs them) ----

// ---- 0.17's stored filters reach 0.18's places (UG1, T-DC1b-32) ----
//
// 0.17 kept a list's filter per page or panel kind (the page's prefs' `filters`, decisions 0060 and 0061); 0.18 keeps one per place,
// each its kind's (LK2). The step moves the account's `preference` rows by this rule once, and the 0.18 page reads a device's copy
// (`cratarr-prefs`, the app's `PAGE_PREFS<who>`) through the same rule (index.wasm's `filters_018`). The switches' keys stay as kept
// (Visuals, TP17: keys are identifiers, the words changed in LK4). Nothing is dropped without being named.

/// Each key 0.17 kept a filter under, with the place it lands on in 0.18; none: stale, dropped and named (UG1: 0.17's `crate`, the
/// filter of a crate being made, whose conditions are the draft's). A key not listed that names a place stays that place's; any other
/// is stale.
pub const FILTERS_017: [(&str, Option<&str>); 8] = [
    ("library", Some("library")),
    ("playlists", Some("playlists")),
    ("playlist", Some("playlist")),
    ("discover", Some("discover")),
    ("spotify", Some("spotify")),
    ("crates", Some("crates")),
    ("downloads", Some("downloads")),
    ("crate", None),
];

/// A list's filter as kept: its conditions (each as its keeper writes it, untouched here) and its switches on, by their keys.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Filter<C> {
    #[serde(default = "Vec::new")]
    pub conditions: Vec<C>,
    #[serde(default)]
    pub on: Vec<String>,
}

/// What the move dropped of one 0.17 key's filter: the whole of it (a stale key, `place` none), or the switches its place's kind
/// has not and how many conditions where the kind takes none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dropped {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub switches: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub conditions: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// 0.17's filters as 0.18 keeps them: by place, and what was dropped, each named.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Filters018<C> {
    pub filters: BTreeMap<String, Filter<C>>,
    pub dropped: Vec<Dropped>,
}

/// UG1: each 0.17 filter under its place's key (`FILTERS_017`), its switches the place's kind has kept by their keys, its
/// conditions kept as written where the kind takes them; the rest dropped and named.
pub fn filters_018<C>(old: BTreeMap<String, Filter<C>>) -> Filters018<C> {
    let mut out = Filters018 { filters: BTreeMap::new(), dropped: Vec::new() };
    for (key, filter) in old {
        let landing = match FILTERS_017.iter().find(|(k, _)| *k == key) {
            Some((_, place)) => *place,
            None => place(&key).map(|p| p.place),
        };
        let Some(kind) = landing.and_then(place).and_then(|p| kind(p.kind)) else {
            out.dropped.push(Dropped { key, ..Dropped::default() });
            continue;
        };
        let at = landing.unwrap_or_default().to_string();
        let (on, switches): (Vec<String>, Vec<String>) = filter.on.into_iter().partition(|k| kind.switches.iter().any(|s| s.key == k.as_str()));
        let (conditions, gone) = if kind.conditions { (filter.conditions, 0) } else { (Vec::new(), filter.conditions.len()) };
        if !switches.is_empty() || gone > 0 {
            out.dropped.push(Dropped { key, place: Some(at.clone()), switches, conditions: gone });
        }
        out.filters.insert(at, Filter { conditions, on });
    }
    out
}

/// An order as the page asks it of index.wasm's `order`: the field, which way, and each item's facts as its place works them out.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
pub struct OrderAsked {
    pub field: String,
    #[serde(default)]
    pub down: bool,
    pub items: Vec<Facts>,
}

impl OrderAsked {
    /// `order`'s answer: the items' places in their order; none for a field no list orders by.
    pub fn answer(&self) -> Option<Vec<usize>> {
        order(&self.field, self.down, &self.items)
    }
}

/// "Is it on" as the page asks it of index.wasm's `record_on`: the libraries its copies lie in (none: it names none, LC9 (d)), and
/// the keys of those switched off.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
pub struct RecordOnAsked {
    #[serde(default)]
    pub libraries: Option<Vec<String>>,
    #[serde(default)]
    pub off: Vec<String>,
}

impl RecordOnAsked {
    /// `record_on`'s answer.
    pub fn answer(&self) -> bool {
        record_on(self.libraries.as_deref(), |l| !self.off.contains(l))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LI1 (R5): Soulseek's groups as the owner decided, in order; each state in one group; Searching never under On its way; an empty
    /// group not shown; inside a group by when asked, Done newest first. LI2: a held item stays in its state's group.
    #[test]
    fn soulseeks_groups_are_the_owners() {
        let ids: Vec<&str> = SOULSEEK.groups.iter().map(|g| g.id).collect();
        assert_eq!(ids, ["looking", "found", "on_its_way", "not_found_yet", "stuck", "done"]);
        let states = ["waiting", "searching", "found", "picked", "fetching", "fetched", "checking", "placing", "placed", "stuck"];
        for s in states {
            assert_eq!(SOULSEEK.groups.iter().filter(|g| g.states.contains(&s)).count(), 1, "{s} in one group");
        }
        assert_eq!(group_of(&SOULSEEK, "searching").map(|g| g.title), Some("Looking for it"), "never under On its way");
        let items = [("placed", 10), ("searching", 5), ("placed", 30), ("fetching", 7), ("picked", 2)];
        let g = grouped(&SOULSEEK, &items, |i| i.0, |i| i.1);
        let shown: Vec<(&str, Vec<i64>)> = g.iter().map(|(g, is)| (g.id, is.iter().map(|i| i.1).collect())).collect();
        assert_eq!(shown, [("looking", vec![5]), ("on_its_way", vec![2, 7]), ("done", vec![30, 10])], "no empty group; Done newest first");
        let done = group_of(&SOULSEEK, "placed").unwrap();
        assert!(done.folded && done.title == "Done", "folded, at the end");
    }

    /// LI4: Requests' list, open first and a folded Done, newest first; its count the open ones (SB9), never a done one.
    #[test]
    fn requests_list_open_first_and_fold_done() {
        let ids: Vec<&str> = REQUESTS.groups.iter().map(|g| g.id).collect();
        assert_eq!(ids, ["waiting", "found", "fetching", "arrived", "done"]);
        let alices = [("waits", 1), ("waits", 2), ("waits_for_pick", 3), ("fetching", 4), ("arrived", 5), ("delivered", 6), ("delivered", 8), ("rejected", 7), ("taken_back", 9)];
        assert_eq!(counted(&REQUESTS, &alices, |r| r.0), 5, "the open ones");
        let g = grouped(&REQUESTS, &alices, |r| r.0, |r| r.1);
        let last = g.last().unwrap();
        assert_eq!((last.0.id, last.1.iter().map(|r| r.1).collect::<Vec<_>>()), ("done", vec![9, 8, 7, 6]), "Done last, newest first");
        for s in ["delivered", "rejected", "taken_back", "asked_twice", "merged", "declined"] {
            assert!(group_of(&REQUESTS, s).is_some_and(|g| g.folded), "{s} done");
        }
        assert_eq!(REQUESTS.orders, ["asked", "delivered"]);
    }
}
