//! Who may do what with a playlist, a crate and a track in a list (SCENARIOS-DC1b RI1; DOMAIN-CORE §5), beside the record's
//! [`super::decide`]: one `decide` a kind, its spec the policy table's sheets (`shared/policy.json`). In the record's order:
//! hidden first (another account's own crate, or its playlist not shared, is as if there were none), then the state, then the
//! right. Each kind's actions are its own enum, matched whole (no row the compiler lets pass unmatched).
//!
//! - **"Change playlists" holds everywhere** (the owner, 2026-11-20 21:37; T-DC1b-10): making, copying, changing, renaming, naming
//!   for voice, repairing and deleting a playlist, and Add to playlist. Favourite and Pin are one's own marks; sharing keeps its own
//!   right ("Share playlists"), and stopping is always the owner's to do.
//! - **"Offline" holds on every door that keeps music** (T-DC1b-26): Download… (both halves) and Sync. Playback is never its own.
//! - **A reading key is offered no POST** (T-DC1b-34; access.rs): Play, Shuffle, Start radio, Play next and Add to queue are POSTs.
//! - **A fixed crate is every account's own** (21:37): its Not in this crate, Excludes and picture are each account's, so a fixed
//!   crate needs no owner's right.

use serde::Serialize;

use super::{Action, Decision, Plan, Record, Scope, Viewer, Why, decide as decide_record};

/// The refusals' words for these kinds, in one place (RI1's Never: no refusal without words).
pub mod said {
    /// RI2: the right's one refusal, by the right's name (RI4: "Change playlists").
    pub const PLAYLISTS: &str = super::super::said::PLAYLISTS;
    /// RI3: "Download" (RI4).
    pub const OFFLINE: &str = super::super::said::OFFLINE;
    pub const SHARE: &str = "Sharing playlists is not on for this account.";
    /// Another's playlist, shared: played and copied, changed by its owner alone (today's words).
    pub const OWNER: &str = "Only its owner changes it: copy it into your own.";
    pub const YOURS: &str = "It is yours already.";
    pub const PLAYLIST_GONE: &str = "That playlist is gone.";
    pub const CRATE_GONE: &str = "That crate is gone.";
    /// A stale crate edit (CT6, T-DC1b-19): a playlist's stale edit's words (pl.rs), in a crate's.
    pub const CRATE_CHANGED: &str = "The crate changed meanwhile: look at it again.";
    /// A fixed crate (Unlisted, a word crate, a Home crate, Sounds like) is everyone's: never edited nor deleted.
    pub const FIXED: &str = "A fixed crate can't be changed.";
    /// A Sounds like crate starts a crate instead (CM:205-206).
    pub const LIKE: &str = "Start a crate from it instead.";
    pub const NOT_A_WORD: &str = "It isn't a word's crate.";
    pub const NOT_A_LIKE: &str = "It isn't a Sounds like crate.";
    pub const NO_RECORD: &str = "It wasn't opened from a record.";
    /// A line with no track (TK8): "Not matched yet".
    pub const NOT_MATCHED: &str = "Not matched yet.";
    pub const FILE_GONE: &str = "Its file is gone.";
    pub const NOT_IN_A_PLAYLIST: &str = "It isn't opened from a playlist.";
    pub const NOT_IN_A_CRATE: &str = "It isn't opened from a crate.";
}

/// How an action reaches the server: a GET (or nothing but the page: a link, a web search), or a POST that changes or starts
/// something. A reading key is offered only the first (T-DC1b-34).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Door {
    Read,
    Post,
}

/// What a playlist is to the viewer asking (the store's facts, handed in).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlaylistFacts {
    /// The viewer's own.
    pub mine: bool,
    /// Shared with the other users (0051).
    pub shared: bool,
    /// Deleted since it was opened.
    pub gone: bool,
}

/// What may be asked of a playlist (RI1's rows; New shapes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaylistAction {
    Play,
    Shuffle,
    StartRadio,
    View,
    Info,
    /// Its link.
    Share,
    Favourite,
    Pin,
    /// A new playlist of one's own (New playlist, from the queue, Save as playlist): the made one is the viewer's.
    Make,
    CopyToMine,
    Rename,
    SpokenAs,
    /// Its lines changed: an edit, Remove repeats, a track added or taken out, its ops.
    Edit,
    Repair,
    Delete,
    /// Shared with other users, turned on or off.
    SharedWithUsers { on: bool },
    /// Download… (offline listening and Export as files).
    Download,
    /// Sync to this device.
    Sync,
    /// Sync… (its media servers' copies): the administrators', of their own.
    SyncLinks,
}

impl PlaylistAction {
    pub const ALL: [PlaylistAction; 20] = [
        PlaylistAction::Play,
        PlaylistAction::Shuffle,
        PlaylistAction::StartRadio,
        PlaylistAction::View,
        PlaylistAction::Info,
        PlaylistAction::Share,
        PlaylistAction::Favourite,
        PlaylistAction::Pin,
        PlaylistAction::Make,
        PlaylistAction::CopyToMine,
        PlaylistAction::Rename,
        PlaylistAction::SpokenAs,
        PlaylistAction::Edit,
        PlaylistAction::Repair,
        PlaylistAction::Delete,
        PlaylistAction::SharedWithUsers { on: true },
        PlaylistAction::SharedWithUsers { on: false },
        PlaylistAction::Download,
        PlaylistAction::Sync,
        PlaylistAction::SyncLinks,
    ];

    pub fn door(self) -> Door {
        match self {
            PlaylistAction::View | PlaylistAction::Info | PlaylistAction::Share => Door::Read,
            PlaylistAction::Play
            | PlaylistAction::Shuffle
            | PlaylistAction::StartRadio
            | PlaylistAction::Favourite
            | PlaylistAction::Pin
            | PlaylistAction::Make
            | PlaylistAction::CopyToMine
            | PlaylistAction::Rename
            | PlaylistAction::SpokenAs
            | PlaylistAction::Edit
            | PlaylistAction::Repair
            | PlaylistAction::Delete
            | PlaylistAction::SharedWithUsers { .. }
            | PlaylistAction::Download
            | PlaylistAction::Sync
            | PlaylistAction::SyncLinks => Door::Post,
        }
    }
}

/// What a crate is (New shapes' `CrateFacts.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrateKind {
    /// An account's own crate.
    Own,
    /// Unlisted, Second chance.
    Permanent,
    /// Home's two (`home:new`, `home:graves`).
    Home,
    /// A word's crate: a genre, a style, a label, a tag.
    Word(WordKind),
    /// Sounds like (`like:…`).
    Like,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordKind {
    Genre,
    Style,
    Label,
    Tag,
}

/// What a crate is to the viewer asking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateFacts {
    pub kind: CrateKind,
    /// The viewer's own: a fixed crate is every account's (21:37).
    pub mine: bool,
    pub gone: bool,
    /// The record whose chip opened a word's crate (CT7: Remove from this record).
    pub from: Option<Record>,
}

impl CrateFacts {
    /// A crate of this kind: an own crate the viewer's or not; a fixed one always the viewer's.
    pub fn of(kind: CrateKind, mine: bool) -> Self {
        Self { kind, mine: mine || kind != CrateKind::Own, gone: false, from: None }
    }
}

/// What may be asked of a crate (RI1's rows; New shapes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CrateAction {
    Play,
    Shuffle,
    StartRadio,
    View,
    Info,
    Share,
    Pin,
    Edit,
    Delete,
    SaveAsPlaylist,
    Download,
    Sync,
    /// A Sounds like crate's: a crate of one's own from it.
    StartCrate,
    /// A word crate's: a crate of one's own from it.
    GrabCrate,
    /// A word everywhere (CN5's words, administrators').
    RenameWord,
    MergeWord,
    RemoveWord,
    /// Its picture: each account's own (T-DC1b-31).
    Picture,
    /// Each account's own lists of a fixed crate (0083).
    NotInCrate,
    ExcludeFromCrate,
    /// A word taken off the record whose chip opened it (CT7: CN5's Edit right).
    RemoveFromRecord,
}

impl CrateAction {
    pub const ALL: [CrateAction; 21] = [
        CrateAction::Play,
        CrateAction::Shuffle,
        CrateAction::StartRadio,
        CrateAction::View,
        CrateAction::Info,
        CrateAction::Share,
        CrateAction::Pin,
        CrateAction::Edit,
        CrateAction::Delete,
        CrateAction::SaveAsPlaylist,
        CrateAction::Download,
        CrateAction::Sync,
        CrateAction::StartCrate,
        CrateAction::GrabCrate,
        CrateAction::RenameWord,
        CrateAction::MergeWord,
        CrateAction::RemoveWord,
        CrateAction::Picture,
        CrateAction::NotInCrate,
        CrateAction::ExcludeFromCrate,
        CrateAction::RemoveFromRecord,
    ];

    pub fn door(self) -> Door {
        match self {
            CrateAction::View | CrateAction::Info | CrateAction::Share => Door::Read,
            CrateAction::Play
            | CrateAction::Shuffle
            | CrateAction::StartRadio
            | CrateAction::Pin
            | CrateAction::Edit
            | CrateAction::Delete
            | CrateAction::SaveAsPlaylist
            | CrateAction::Download
            | CrateAction::Sync
            | CrateAction::StartCrate
            | CrateAction::GrabCrate
            | CrateAction::RenameWord
            | CrateAction::MergeWord
            | CrateAction::RemoveWord
            | CrateAction::Picture
            | CrateAction::NotInCrate
            | CrateAction::ExcludeFromCrate
            | CrateAction::RemoveFromRecord => Door::Post,
        }
    }
}

/// The list a track's sheet was opened in, where one was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InList {
    /// A playlist: the viewer's own to change, or another's.
    Playlist { mine: bool },
    Crate,
}

/// What a track (or a line of a list) is (New shapes' `TrackFacts`). A track of the device's own music or of another server's
/// mode has no Cratarr answer at all (DOMAIN-CORE §14): no facts here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TrackFacts {
    /// Its line names a track (else "Not matched yet").
    pub has_track: bool,
    /// Its file is gone: the line remembers it.
    pub missing: bool,
    pub in_list: Option<InList>,
}

/// What may be asked of a track (RI1's rows; New shapes). No tempo adjusting (writing is quiet in 0.18). The player's objects' entries
/// (the queue's and the Ask's) are 0.19's, drawn on the page as today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackAction {
    PlayNext,
    AddToQueue,
    StartRadio,
    /// Go to its record, artist, genre…
    GoTo,
    SoundsLike,
    OtherVersions,
    Favourite,
    ExcludeEverywhere,
    ExcludeArtistEverywhere,
    NotInCrate,
    ExcludeFromCrate,
    AddToPlaylist,
    /// Remove from the playlist it was opened in.
    RemoveFromList,
    Download,
    Share,
    Info,
    WebSearch,
    GeniusSearch,
    /// Its words (administrators').
    Edit,
    FindBetterCopy,
    Rating,
    /// The snippet strip.
    Snippet,
}

impl TrackAction {
    pub const ALL: [TrackAction; 22] = [
        TrackAction::PlayNext,
        TrackAction::AddToQueue,
        TrackAction::StartRadio,
        TrackAction::GoTo,
        TrackAction::SoundsLike,
        TrackAction::OtherVersions,
        TrackAction::Favourite,
        TrackAction::ExcludeEverywhere,
        TrackAction::ExcludeArtistEverywhere,
        TrackAction::NotInCrate,
        TrackAction::ExcludeFromCrate,
        TrackAction::AddToPlaylist,
        TrackAction::RemoveFromList,
        TrackAction::Download,
        TrackAction::Share,
        TrackAction::Info,
        TrackAction::WebSearch,
        TrackAction::GeniusSearch,
        TrackAction::Edit,
        TrackAction::FindBetterCopy,
        TrackAction::Rating,
        TrackAction::Snippet,
    ];

    pub fn door(self) -> Door {
        match self {
            TrackAction::GoTo
            | TrackAction::SoundsLike
            | TrackAction::OtherVersions
            | TrackAction::Share
            | TrackAction::Info
            | TrackAction::WebSearch
            | TrackAction::GeniusSearch
            | TrackAction::Snippet => Door::Read,
            TrackAction::PlayNext
            | TrackAction::AddToQueue
            | TrackAction::StartRadio
            | TrackAction::Favourite
            | TrackAction::ExcludeEverywhere
            | TrackAction::ExcludeArtistEverywhere
            | TrackAction::NotInCrate
            | TrackAction::ExcludeFromCrate
            | TrackAction::AddToPlaylist
            | TrackAction::RemoveFromList
            | TrackAction::Download
            | TrackAction::Edit
            | TrackAction::FindBetterCopy
            | TrackAction::Rating => Door::Post,
        }
    }
}

/// A sign-in or a full key: the administrators' own work (`administering`), and a record's Edit (the record's rule).
fn full(v: &Viewer) -> Result<(), &'static str> {
    if v.scope == Scope::Full { Ok(()) } else { Err(super::said::KEY) }
}

/// The key's scope for a track, a playlist and a crate: a key that controls acts as its account (an OpenSubsonic app asks as one,
/// api/serve/routes.rs "An app controls"; Home Assistant's key is one), so it does what its account may, as it did before RI1;
/// a reading key changes nothing, Play included (RI1's key column, RI5).
fn controls(v: &Viewer) -> Result<(), &'static str> {
    if v.scope == Scope::Read { Err(super::said::KEY) } else { Ok(()) }
}

fn administers(v: &Viewer) -> Result<(), &'static str> {
    if v.role.administers() { Ok(()) } else { Err(super::said::ADMINISTRATORS) }
}

/// The administrators' own work, behind their fence (`access::admin`: an administrator signed in, never a key): a playlist's media
/// servers' links, a word renamed, merged or removed everywhere, a track's words, Find a better copy.
fn administering(v: &Viewer) -> Result<(), &'static str> {
    full(v).and_then(|()| administers(v))
}

/// A permission: an administrator has every one.
fn granted(v: &Viewer, may: bool, refused: &'static str) -> Result<(), &'static str> {
    if v.role.administers() || may { Ok(()) } else { Err(refused) }
}

fn allowed(r: Result<(), &'static str>) -> Decision {
    match r {
        Ok(()) => Decision::Allow,
        Err(words) => Decision::Deny(Why::Right(words)),
    }
}

/// "Download" alone (T-DC1b-26): what every door that keeps music asks first, whatever it keeps (a track, a record, a playlist, a
/// crate, an artist): offline listening, Export as files, Sync to this device, the device's sync. Never playback's.
pub fn keeps(v: &Viewer) -> Decision {
    allowed(controls(v).and_then(|()| granted(v, v.may.offline, said::OFFLINE)))
}

/// "Change playlists" (T-DC1b-10), by any key but a reading one (`controls`): an OpenSubsonic app's createPlaylist, updatePlaylist and
/// deletePlaylist are that right's first door (OpenSubsonic's reading of the same right).
fn changes_lists(v: &Viewer) -> Result<(), &'static str> {
    controls(v).and_then(|()| granted(v, v.may.playlists, said::PLAYLISTS))
}

/// "Change playlists" alone (T-DC1b-10): a playlist of one's own made (New playlist, from the queue, Save as playlist, a copy), or
/// a track added to one.
pub fn changes_playlists(v: &Viewer) -> Decision {
    allowed(changes_lists(v))
}

/// One's own mark (a heart, a pin, a rating, an Exclude, a crate's own lists), by any key but a reading one (`controls`): the track's,
/// the playlist's, the crate's and the label's (LBL.6) alike.
pub fn marks(v: &Viewer) -> Decision {
    allowed(controls(v))
}

/// What `viewer` may do to a playlist, now (RI1).
pub fn decide_playlist(v: &Viewer, a: PlaylistAction, p: &PlaylistFacts) -> Decision {
    if !p.mine && !p.shared && a != PlaylistAction::Make {
        return Decision::Deny(Why::Hidden);
    }
    if p.gone && a != PlaylistAction::Make {
        return Decision::Deny(Why::State(said::PLAYLIST_GONE));
    }
    if a == PlaylistAction::CopyToMine && p.mine {
        return Decision::Deny(Why::State(said::YOURS));
    }
    let owner = || if p.mine { Ok(()) } else { Err(said::OWNER) };
    let changes = || -> Result<(), &'static str> {
        changes_lists(v)?;
        owner()
    };
    match a {
        PlaylistAction::Play | PlaylistAction::Shuffle | PlaylistAction::StartRadio => allowed(controls(v)),
        PlaylistAction::View | PlaylistAction::Info | PlaylistAction::Share => Decision::Allow,
        PlaylistAction::Favourite | PlaylistAction::Pin => allowed(controls(v)),
        PlaylistAction::Make | PlaylistAction::CopyToMine => changes_playlists(v),
        PlaylistAction::Rename | PlaylistAction::SpokenAs | PlaylistAction::Edit | PlaylistAction::Repair => allowed(changes()),
        PlaylistAction::Delete => match changes() {
            Ok(()) => Decision::AskFirst(Plan::DeletePlaylist),
            Err(words) => Decision::Deny(Why::Right(words)),
        },
        // Stopping is always the owner's to do; turning it on takes "Share playlists".
        PlaylistAction::SharedWithUsers { on } => allowed(controls(v).and_then(|()| owner()).and_then(|()| if on { granted(v, v.may.share, said::SHARE) } else { Ok(()) })),
        PlaylistAction::Download | PlaylistAction::Sync => keeps(v),
        PlaylistAction::SyncLinks => allowed(administering(v).and_then(|()| owner())),
    }
}

/// What `viewer` may do to a crate, now (RI1).
pub fn decide_crate(v: &Viewer, a: CrateAction, c: &CrateFacts) -> Decision {
    if c.kind == CrateKind::Own && !c.mine {
        return Decision::Deny(Why::Hidden);
    }
    if c.gone {
        return Decision::Deny(Why::State(said::CRATE_GONE));
    }
    let word = || if matches!(c.kind, CrateKind::Word(_)) { Ok(()) } else { Err(said::NOT_A_WORD) };
    let state = match a {
        CrateAction::Edit | CrateAction::Delete => if c.kind == CrateKind::Own { Ok(()) } else { Err(said::FIXED) },
        CrateAction::SaveAsPlaylist => if c.kind == CrateKind::Like { Err(said::LIKE) } else { Ok(()) },
        CrateAction::StartCrate => if c.kind == CrateKind::Like { Ok(()) } else { Err(said::NOT_A_LIKE) },
        CrateAction::GrabCrate | CrateAction::RenameWord | CrateAction::MergeWord | CrateAction::RemoveWord => word(),
        CrateAction::RemoveFromRecord => word().and_then(|()| if c.from.is_some() { Ok(()) } else { Err(said::NO_RECORD) }),
        CrateAction::Play
        | CrateAction::Shuffle
        | CrateAction::StartRadio
        | CrateAction::View
        | CrateAction::Info
        | CrateAction::Share
        | CrateAction::Pin
        | CrateAction::Download
        | CrateAction::Sync
        | CrateAction::Picture
        | CrateAction::NotInCrate
        | CrateAction::ExcludeFromCrate => Ok(()),
    };
    if let Err(words) = state {
        return Decision::Deny(Why::State(words));
    }
    match a {
        CrateAction::Play | CrateAction::Shuffle | CrateAction::StartRadio => allowed(controls(v)),
        CrateAction::View | CrateAction::Info | CrateAction::Share => Decision::Allow,
        CrateAction::Pin
        | CrateAction::Edit
        | CrateAction::Delete
        | CrateAction::StartCrate
        | CrateAction::GrabCrate
        | CrateAction::Picture
        | CrateAction::NotInCrate
        | CrateAction::ExcludeFromCrate => allowed(controls(v)),
        CrateAction::SaveAsPlaylist => changes_playlists(v),
        CrateAction::Download | CrateAction::Sync => keeps(v),
        CrateAction::RenameWord | CrateAction::MergeWord | CrateAction::RemoveWord => allowed(administering(v)),
        // CN5's Edit right on the record the chip names: the administrators', and the first own copy's owner (the record's rule, which
        // takes a sign-in or a full key).
        CrateAction::RemoveFromRecord => match (full(v), c.from.as_ref()) {
            (Err(words), _) => Decision::Deny(Why::Right(words)),
            (Ok(()), Some(record)) => match decide_record(v, &Action::Edit, record) {
                Decision::Deny(why) => Decision::Deny(why),
                Decision::Allow | Decision::AskFirst(_) => Decision::Allow,
            },
            (Ok(()), None) => Decision::Deny(Why::State(said::NO_RECORD)),
        },
    }
}

/// What `viewer` may do to a track, or a line of a list, now (RI1).
pub fn decide_track(v: &Viewer, a: TrackAction, t: &TrackFacts) -> Decision {
    let plays = || if !t.has_track { Err(said::NOT_MATCHED) } else if t.missing { Err(said::FILE_GONE) } else { Ok(()) };
    let tracked = || if t.has_track { Ok(()) } else { Err(said::NOT_MATCHED) };
    let state = match a {
        // A line with no playable file (TK8: not matched yet, or its file gone) offers Go to its record where it remembers one, Web
        // search and its playlist's own; nothing that plays, marks, collects, keeps, shares or tells of a file.
        TrackAction::PlayNext
        | TrackAction::AddToQueue
        | TrackAction::StartRadio
        | TrackAction::Download
        | TrackAction::Snippet
        | TrackAction::SoundsLike
        | TrackAction::OtherVersions
        | TrackAction::Favourite
        | TrackAction::ExcludeEverywhere
        | TrackAction::ExcludeArtistEverywhere
        | TrackAction::AddToPlaylist
        | TrackAction::Edit
        | TrackAction::FindBetterCopy
        | TrackAction::Rating
        | TrackAction::Share
        | TrackAction::Info
        | TrackAction::GeniusSearch => plays(),
        TrackAction::GoTo => tracked(),
        TrackAction::RemoveFromList => match t.in_list {
            Some(InList::Playlist { .. }) => Ok(()),
            Some(InList::Crate) | None => Err(said::NOT_IN_A_PLAYLIST),
        },
        TrackAction::NotInCrate | TrackAction::ExcludeFromCrate => match t.in_list {
            Some(InList::Crate) => tracked(),
            Some(InList::Playlist { .. }) | None => Err(said::NOT_IN_A_CRATE),
        },
        TrackAction::WebSearch => Ok(()),
    };
    if let Err(words) = state {
        return Decision::Deny(Why::State(words));
    }
    match a {
        TrackAction::PlayNext | TrackAction::AddToQueue | TrackAction::StartRadio => allowed(controls(v)),
        TrackAction::GoTo
        | TrackAction::SoundsLike
        | TrackAction::OtherVersions
        | TrackAction::Share
        | TrackAction::Info
        | TrackAction::WebSearch
        | TrackAction::GeniusSearch
        | TrackAction::Snippet => Decision::Allow,
        TrackAction::Favourite
        | TrackAction::ExcludeEverywhere
        | TrackAction::ExcludeArtistEverywhere
        | TrackAction::NotInCrate
        | TrackAction::ExcludeFromCrate
        | TrackAction::Rating => allowed(controls(v)),
        TrackAction::AddToPlaylist => changes_playlists(v),
        TrackAction::RemoveFromList => {
            let mine = matches!(t.in_list, Some(InList::Playlist { mine: true }));
            allowed(changes_lists(v).and_then(|()| if mine { Ok(()) } else { Err(said::OWNER) }))
        }
        TrackAction::Download => keeps(v),
        TrackAction::Edit | TrackAction::FindBetterCopy => allowed(administering(v)),
    }
}

/// What a sheet offers (RI5): each action `decide` lets go ahead, in the kind's order. A reading key is offered no POST: the key's
/// rights above refuse each (T-DC1b-34), and this list is what an entity's `actions` hold.
pub fn playlist_offers(v: &Viewer, p: &PlaylistFacts) -> Vec<PlaylistAction> {
    PlaylistAction::ALL.into_iter().filter(|a| *a != PlaylistAction::Make && !matches!(decide_playlist(v, *a, p), Decision::Deny(_))).collect()
}

pub fn crate_offers(v: &Viewer, c: &CrateFacts) -> Vec<CrateAction> {
    CrateAction::ALL.into_iter().filter(|a| !matches!(decide_crate(v, *a, c), Decision::Deny(_))).collect()
}

pub fn track_offers(v: &Viewer, t: &TrackFacts) -> Vec<TrackAction> {
    TrackAction::ALL.into_iter().filter(|a| !matches!(decide_track(v, *a, t), Decision::Deny(_))).collect()
}
