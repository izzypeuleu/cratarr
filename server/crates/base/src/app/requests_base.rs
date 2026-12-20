//! `requests`' marks, in base: an open request's mark on an album not in the library, and the marks by record and by what
//! names a record, as records' lists show them. `requests` re-exports them and makes them. And a request as the pages show it
//! (`View`, its state and its album's), which playing's album view carries.

use std::collections::HashMap;

use serde::Serialize;

use cratarr_domain::ids::AlbumKey;
use cratarr_store::userdata::Request;

/// An open request's mark on an album not in the library (0.9.5, the owner: a clock while it is wanted, an arrow in
/// the progress ring while it comes; none once it is in): `wanted`, or `downloading` and how far (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "RequestMark"))]
pub struct Mark {
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "\"wanted\" | \"downloading\""))]
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub done: Option<f32>,
}

/// The open requests' marks (C49b): by the record each asks for (merges followed), and by what names that record for lists
/// that have no record id (Discover's cards, Spotify's albums, search's "beyond"): its release groups, its names' key
/// and the key it was asked by (Discover's). One coming wins over one only wanted.
#[derive(Debug, Clone, Default)]
pub struct Marks {
    pub by_record: HashMap<i64, Mark>,
    pub by_key: HashMap<AlbumKey, Mark>,
}

impl Marks {
    /// A record's mark, by the id it answers by now (`Catalogue::record` follows a merge).
    pub fn of_record(&self, record: i64) -> Option<Mark> {
        self.by_record.get(&record).copied()
    }
}

/// An album's mark where a list has no record id for it: by its release group, else by its artist's and its name's key (a
/// Bandcamp album's Want), as `marks_of` keys them.
pub fn mark_of(marks: &Marks, release_group: Option<&str>, artist: &str, album: &str) -> Option<Mark> {
    release_group.filter(|g| !g.is_empty()).and_then(|g| marks.by_key.get(&AlbumKey::group(g))).or_else(|| marks.by_key.get(&AlbumKey::named(artist, album))).copied()
}

/// An album's own state beside its request's (decision 0070): asked for and not handed over yet, looked for, being
/// fetched (how far), in Incoming, partly there, in the library; or not known to the fetcher (it is not connected,
/// or did not answer).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "RequestedAlbum"))]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Album {
    Requested,
    Looking,
    Fetching { done: f32 },
    InIncoming,
    PartlyThere { tracks: u32, of: u32 },
    InLibrary,
    Unknown,
}

/// A request as the pages show it: as kept, its state (W5, `request_state`: the one every view reads), and whether Hand over
/// again is open for it; and its album's state as the page has read it so far (decision 0070), from that one state.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "AlbumRequest"))]
pub struct View {
    #[serde(flatten)]
    pub request: Request,
    pub state: RequestState,
    pub album_state: Album,
    pub hand_over_again: bool,
    /// Whether something fetches its record now (0.19.9, SCENARIOS DW2): Lidarr took it, or Soulseek searches for it, each while on.
    /// Where nothing does, the page shows what went wrong (the red mark, Retry); never while something fetches (N28).
    pub fetches: bool,
    /// The line a user sees of its hand-over (DW3): what fetches, or why nothing does; the page shows it as given, never reads it.
    pub line: String,
    /// Whether "Ask Lidarr again" is open for it (DW13'' (b)): wanted, Lidarr on, and Lidarr didn't take it (didn't know it, was
    /// away, refused it); quiet, Soulseek searching on.
    pub ask_lidarr_again: bool,
    /// Whether Accept is open for it (0.19.9, K7, the owner 12-20: in its asker's Requests view too): it arrived short (its copies
    /// all placed for it, some of its tracks there, not all: its state's `has` of `of`). Its asker or an administrator reads it;
    /// the POST decides again (`may_accept`).
    pub accept: bool,
}

/// A request's state, the one every view reads (W5, G1): its status as kept first (waiting for approval, declined, cancelled,
/// rejected), then how its record is held (W4: done, arrived, partly there), then what the fetchers say of one wanted: Lidarr's
/// progress, and Soulseek's item (searching, found and waiting for the tick, fetching and how far, or waiting and why). A
/// request's `fetched` stays the hand-over's words; its state is worked out at each read.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RequestState {
    WaitingForApproval,
    /// Its asker is over their room (AL02.2): handed to no fetcher and copied from nothing till they are under. Their room's
    /// numbers, in bytes, where a view read them (`views_of`).
    WaitingForRoom {
        used: u64,
        room: u64,
    },
    /// The server is short of space (AL03): a user's Want handed to no fetcher, or told to stop, till there is space.
    WaitingForSpace,
    Declined,
    Cancelled,
    Rejected,
    /// Done in a library for its asker, and closed ((c), AL02.8).
    Delivered,
    Wanted {
        #[serde(skip_serializing_if = "Option::is_none")]
        lidarr: Option<Fetching>,
        #[serde(skip_serializing_if = "Option::is_none")]
        soulseek: Option<super::soulseek_base::Word>,
    },
    PartlyThere {
        has: u32,
        of: u32,
    },
    Arrived,
    Done,
}

/// What Lidarr says of a request it was handed (W5): looking for it, or fetching it and how far (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "LidarrWord"))]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Fetching {
    Looking,
    Fetching { done: f32 },
    /// Its grab failed or stalls (X1): Soulseek's turn.
    Stuck,
}

/// What the signed-in account may do: its permissions, an administrator's all (signed in as one, not through one of their keys:
/// access.rs `administering`).
pub fn rights(serve: &cratarr_served::serve::Serve, acting: &cratarr_core::serve::who::Acting) -> cratarr_served::serve::users::Permissions {
    // Cratarr's own work: an administrator's, whether signing in is on or off (A4.4).
    if matches!(acting, cratarr_core::serve::who::Acting::Cratarr) || cratarr_served::serve::access::administering(Some(serve), acting) {
        return cratarr_served::serve::users::Permissions::all();
    }
    serve.account_for(acting).and_then(|n| serve.users.get(n.as_str())).map(|u| u.permissions).unwrap_or_default()
}

/// Who asks, once per request (CN8): the domain's viewer, its role decided in one place (`Role::of`) from the account's flag and
/// whether a key brought it (a key that reads or controls: a full key acts as its account signed in, as `access::signed_in` has
/// it), its permissions read once (`rights`). Cratarr's own work: a viewer of its own (A4.4: an administrator's rights, owning
/// nothing), whether signing in is on or off.
pub fn viewer(serve: &cratarr_served::serve::Serve, acting: &cratarr_core::serve::who::Acting) -> cratarr_domain::can::Viewer {
    use cratarr_domain::can::{May, Scope, Viewer};
    let cratarr_core::serve::who::Acting::Account { account, admin, scope, .. } = acting else {
        return Viewer::cratarr();
    };
    let key = match scope {
        cratarr_core::serve::who::Scope::Full => None,
        cratarr_core::serve::who::Scope::Control => Some(Scope::Control),
        cratarr_core::serve::who::Scope::Read => Some(Scope::Read),
    };
    let (account, admin) = (account.to_string(), *admin);
    let p = rights(serve, acting);
    Viewer::new(&account, admin, key, May { request: p.request, offline: p.offline, playlists: p.playlists, share: p.share }, None)
}
