//! Who may do what with a record, its copies and its arrivals (DOMAIN-CORE §5; SCENARIOS-DC1 CN1-CN13): one [`decide`] for
//! every view and every handler, its spec the policy table (CN1, `tests/policy.json`). A view offers what `decide` allows; a
//! handler asks it first and answers a refusal with its words: a right missing is a 403, a state a 409, an upload hidden a
//! 404 ([`Why::status`]).
//!
//! - **One viewer per request** ([`Viewer`]): its role decided once ([`Role::of`], CN8). No right here reads an account's
//!   stored flag, and the page decides none (CN13).
//! - **In order:** hidden first (an upload is its uploader's and the administrators' until it is added, UP03); then the
//!   state (what the record, the copy or the arrival is now); then the right (the key's scope, the role, the account's
//!   permissions, whose copy or request it is).
//! - **Facts, not lookups** ([`Record`]): what the store and the requests hand over. Nothing here reads them itself.

use cratarr_rules::holding::{Holding, Library};
use serde::{Deserialize, Serialize};

use crate::arrival::Arrival;
use crate::ids::FolderId;

/// The playlist's, the crate's and the track's rights beside the record's (SCENARIOS-DC1b RI1).
pub mod subjects;

/// A viewer's role (CN8): an administrator signed in, an administrator's API key, or a user (signed in or by key).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Administrator,
    AdministratorsKey,
    User,
    /// Cratarr's own work (a pass, a round, a job; SCENARIOS-S3 A4.4, the owner 2026-12-04): an administrator's rights, whether
    /// signing in is on or off; it owns nothing, as it has no account.
    Cratarr,
}

impl Role {
    /// The one place a role is decided (CN8): from the account's own flag and whether the request came with an API key.
    pub fn of(admin: bool, by_key: bool) -> Role {
        match (admin, by_key) {
            (true, false) => Role::Administrator,
            (true, true) => Role::AdministratorsKey,
            (false, _) => Role::User,
        }
    }

    /// An administrator, or their key (its scope still bounds what it does), or Cratarr's own work (A4.4).
    pub fn administers(self) -> bool {
        matches!(self, Role::Administrator | Role::AdministratorsKey | Role::Cratarr)
    }
}

/// How far a request may go: a sign-in or a full key everywhere its account may; a key that controls the players; a key
/// that reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Full,
    Control,
    Read,
}

/// An account's permissions that the actions read (the Users panel, decision 0051): "Request albums", "Download", "Change
/// playlists", "Share playlists" (SCENARIOS-DC1b RI1: the last three hold everywhere, the owner 2026-11-20 21:37). An
/// administrator has every one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct May {
    pub request: bool,
    pub offline: bool,
    pub playlists: bool,
    pub share: bool,
}

/// Who asks, once per request (CN8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Viewer {
    /// The account signed in, or the one that made the key.
    pub account: String,
    pub role: Role,
    pub scope: Scope,
    pub may: May,
    /// Their own music's catalogue folder, while it is on: an arrival they asked for goes there (their default target).
    pub own: Option<FolderId>,
}

impl Viewer {
    /// Cratarr's own work as a viewer (A4.4): [`Role::Cratarr`], no account (its `account` empty: owns nothing), every permission.
    pub fn cratarr() -> Self {
        Self { account: String::new(), role: Role::Cratarr, scope: Scope::Full, may: May { request: true, offline: true, playlists: true, share: true }, own: None }
    }

    /// A viewer, its role by [`Role::of`]: `key` is the scope of the API key the request came with, none for a sign-in.
    pub fn new(account: &str, admin: bool, key: Option<Scope>, may: May, own: Option<FolderId>) -> Self {
        Self { account: account.to_string(), role: Role::of(admin, key.is_some()), scope: key.unwrap_or(Scope::Full), may, own }
    }
}

/// A library as an action's target names it: its catalogue folder, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub folder: FolderId,
    pub library: Library,
}

/// What an arrival is (the album review's facts): its state, whose requests it came for, and who answered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrivalFacts {
    pub state: Arrival,
    pub asked_by: Vec<String>,
    pub by: Option<String>,
}

/// One present copy of a record (the store's `copies_of`), as its actions read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordCopy {
    pub folder: FolderId,
    pub library: Library,
    /// When it was added: of a record only in people's own music, the first own copy's owner may Edit it (CN5).
    pub added: i64,
    pub converting: bool,
    /// An Incoming copy's arrival, or a copy kept from one (its Undo).
    pub arrival: Option<ArrivalFacts>,
}

/// What `decide` reads of a record, for one viewer in one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Its present copies.
    pub copies: Vec<RecordCopy>,
    /// The copy that plays for this viewer here (`copy_for`'s answer), if one does.
    pub plays: Option<usize>,
    /// A page that previews it (Bandcamp's): the preview's Play row.
    pub preview: bool,
    /// The viewer's holding with every library counted, as the requests read it (HD7, HD15).
    pub holding: Holding,
    /// The accounts with an open request of it, or of its release group (want-path's rule, the requests' to work out).
    pub open_requests: Vec<String>,
    /// What Cratarr may do in the folders its actions write in, as the one owner keeps it (SCENARIOS-WR WR1): a folder not here
    /// is not known, and offers (WR3).
    pub rights: Vec<(FolderId, crate::writability::Rights)>,
}

/// What a viewer may ask of a record (SCENARIOS-DC1's shapes; the arrival's last four). An action on a copy names it, by its
/// place in [`Record::copies`] (CN6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Play,
    Shuffle,
    PlayNext,
    AddToQueue,
    StartRadio,
    Resume,
    Want,
    Requested,
    Favourite,
    Rating,
    Share,
    WebSearch,
    GeniusSearch,
    GoTo,
    SoundsLike,
    View,
    Edit,
    ChangeCover,
    MissingTracks,
    AddToPlaylist,
    SaveTo { copy: usize, to: Target },
    MoveTo { copy: usize, to: Target },
    /// Replace a library's copy (the better one, or a file, the plan's to pick: RY01, C37a).
    ReplaceIn { into: Target },
    PlayFrom { copy: usize },
    CancelConversion { copy: usize },
    Delete { copy: usize },
    Download,
    Sync,
    RemoveFromDevice,
    AddTo { copy: usize, to: Target },
    Replace { copy: usize, into: Target },
    DeleteArrival { copy: usize },
    Undo { copy: usize },
}

impl Action {
    /// The copy an action names, where it names one.
    pub fn copy(&self) -> Option<usize> {
        match self {
            Action::SaveTo { copy, .. }
            | Action::MoveTo { copy, .. }
            | Action::PlayFrom { copy }
            | Action::CancelConversion { copy }
            | Action::Delete { copy }
            | Action::AddTo { copy, .. }
            | Action::Replace { copy, .. }
            | Action::DeleteArrival { copy }
            | Action::Undo { copy } => Some(*copy),
            Action::Play
            | Action::Shuffle
            | Action::PlayNext
            | Action::AddToQueue
            | Action::StartRadio
            | Action::Resume
            | Action::Want
            | Action::Requested
            | Action::Favourite
            | Action::Rating
            | Action::Share
            | Action::WebSearch
            | Action::GeniusSearch
            | Action::GoTo
            | Action::SoundsLike
            | Action::View
            | Action::Edit
            | Action::ChangeCover
            | Action::MissingTracks
            | Action::AddToPlaylist
            | Action::ReplaceIn { .. }
            | Action::Download
            | Action::Sync
            | Action::RemoveFromDevice => None,
        }
    }
}

/// What a yes is asked for before a command runs (§11: the plan's own words come with the command path).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Plan {
    Delete { copy: usize },
    /// A playlist deleted (its Undo brings it back: `subjects::decide_playlist`).
    DeletePlaylist,
}

/// Why an action is refused, with its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The viewer may not: a 403.
    Right(&'static str),
    /// The record, the copy or the arrival is not so now: a 409.
    State(&'static str),
    /// An upload the viewer may not see: as if it were not there, a 404.
    Hidden,
}

impl Why {
    pub fn status(self) -> u16 {
        match self {
            Why::Right(_) => 403,
            Why::State(_) => 409,
            Why::Hidden => 404,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Why::Right(words) | Why::State(words) => words,
            Why::Hidden => said::HIDDEN,
        }
    }
}

/// `decide`'s answer: go ahead; go ahead once the viewer says yes; or no, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allow,
    AskFirst(Plan),
    Deny(Why),
}

/// The refusals' words, in one place (CN1's Never: no reason without words).
pub mod said {
    pub const ADMINISTRATORS: &str = "This is for administrators.";
    pub const REQUEST: &str = "Requesting albums is not on for this account";
    /// "Download" and "Change playlists" hold everywhere, not only in apps (SCENARIOS-DC1b RI2, RI3, RI4; the owner 2026-11-20
    /// 21:37): each right's one refusal, by the right's name.
    pub const OFFLINE: &str = "Downloading is not on for this account.";
    pub const PLAYLISTS: &str = "Changing playlists is not on for this account.";
    pub const KEY: &str = "This key can't change anything.";
    pub const OWNER: &str = "This is for the owner of this music.";
    pub const ASKERS: &str = "This is for administrators and whoever asked for it.";
    pub const HIDDEN: &str = "Not found.";
    pub const NOTHING_PLAYS: &str = "Nothing of it plays here.";
    pub const NOT_HAD: &str = "Not in your library";
    pub const HAD: &str = "In your library";
    pub const REQUESTED: &str = "Requested";
    pub const NOT_REQUESTED: &str = "No request of yours is open.";
    /// RS19's words: a copy gone while its sheet was open.
    pub const NO_COPY: &str = "That copy is gone";
    pub const CONVERTING: &str = "Its copy is being converted.";
    pub const NOT_CONVERTING: &str = "Its copy isn't being converted.";
    pub const NOT_A_TARGET: &str = "It can't go there.";
    /// F34: an Incoming library is filled by its fetcher alone (today's words, move_refused's).
    pub const INTO_INCOMING: &str = "It can't be copied into Incoming";
    pub const NOTHING_TO_REPLACE: &str = "No copy there to replace.";
    pub const UPLOAD_REPLACES_NOTHING: &str = "An upload replaces nothing.";
    pub const NOT_WAITING: &str = "It isn't waiting to be added.";
    pub const NOTHING_TO_UNDO: &str = "Nothing to undo.";
    /// WR2: a folder an action writes in that Cratarr can't write in (the surface names the library: N25).
    pub const CANT_WRITE: &str = "Cratarr can't write there.";
}

/// What `viewer` may do: `action` on `record`, now (CN1).
pub fn decide(viewer: &Viewer, action: &Action, record: &Record) -> Decision {
    judge(viewer, action, record).unwrap_or_else(Decision::Deny)
}

/// Whether `decide` lets it go ahead, with or without a yes first.
pub fn can(viewer: &Viewer, action: &Action, record: &Record) -> bool {
    !matches!(decide(viewer, action, record), Decision::Deny(_))
}

fn judge(v: &Viewer, a: &Action, r: &Record) -> Result<Decision, Why> {
    if let Some(copy) = a.copy()
        && let Some(c) = r.copies.get(copy)
        && hidden(c, v)
    {
        return Err(Why::Hidden);
    }
    state(v, a, r).map_err(Why::State)?;
    let decision = right(v, a, r).map_err(Why::Right)?;
    // After the right: one who may not hears that, never what a folder allows.
    writes(a, r).map_err(Why::State)?;
    Ok(decision)
}

/// Whose upload a copy is, while it waits in Incoming.
fn uploaded(c: &RecordCopy) -> Option<&str> {
    match &c.library {
        Library::Incoming { uploader: Some(uploader), .. } => Some(uploader.as_str()),
        _ => None,
    }
}

/// An upload is hidden from all but its uploader and the administrators (UP03).
fn hidden(c: &RecordCopy, v: &Viewer) -> bool {
    uploaded(c).is_some_and(|uploader| uploader != v.account.as_str() && !v.role.administers())
}

fn copy_at(r: &Record, copy: usize) -> Result<&RecordCopy, &'static str> {
    r.copies.get(copy).ok_or(said::NO_COPY)
}

fn asked(v: &Viewer, r: &Record) -> bool {
    r.open_requests.iter().any(|asker| asker == &v.account)
}

/// Whether the viewer asked for this arrival, or uploaded it.
fn asked_for(c: &RecordCopy, v: &Viewer) -> bool {
    uploaded(c) == Some(v.account.as_str()) || c.arrival.as_ref().is_some_and(|x| x.asked_by.iter().any(|asker| asker == &v.account))
}

fn plays(r: &Record) -> Result<(), &'static str> {
    if r.plays.is_some() { Ok(()) } else { Err(said::NOTHING_PLAYS) }
}

fn has_copy(v: &Viewer, r: &Record) -> Result<(), &'static str> {
    if r.copies.iter().any(|c| !hidden(c, v)) { Ok(()) } else { Err(said::NOT_HAD) }
}

fn unconverted(c: &RecordCopy) -> Result<(), &'static str> {
    if c.converting { Err(said::CONVERTING) } else { Ok(()) }
}

/// A copy may go into a main library or someone's own music, never into Incoming (F34) nor where it is.
fn target(c: &RecordCopy, to: &Target) -> Result<(), &'static str> {
    if matches!(to.library, Library::Incoming { .. }) {
        Err(said::INTO_INCOMING)
    } else if to.folder == c.folder {
        Err(said::NOT_A_TARGET)
    } else {
        Ok(())
    }
}

/// A main library's copy to replace: present there, and not being converted.
fn replaceable(r: &Record, into: &Target) -> Result<(), &'static str> {
    if !matches!(into.library, Library::Main) {
        return Err(said::NOT_A_TARGET);
    }
    let there: Vec<&RecordCopy> = r.copies.iter().filter(|c| c.folder == into.folder).collect();
    if there.is_empty() {
        Err(said::NOTHING_TO_REPLACE)
    } else if there.iter().any(|c| c.converting) {
        Err(said::CONVERTING)
    } else {
        Ok(())
    }
}

/// An arrival waiting for its review: an Incoming copy not yet answered.
fn waiting(c: &RecordCopy) -> Result<&RecordCopy, &'static str> {
    let unanswered = c.arrival.as_ref().is_none_or(|x| x.state == Arrival::Waiting);
    if matches!(c.library, Library::Incoming { .. }) && unanswered { Ok(c) } else { Err(said::NOT_WAITING) }
}

/// What the record, the copy or the arrival must be now (a 409 where it isn't).
fn state(v: &Viewer, a: &Action, r: &Record) -> Result<(), &'static str> {
    match a {
        Action::Share | Action::WebSearch | Action::GeniusSearch | Action::GoTo | Action::View | Action::RemoveFromDevice => Ok(()),
        // A preview plays and queues as its card menu does (0.19.7, the owner, 2026-12-17, by question); no radio of it.
        Action::Play | Action::Shuffle | Action::PlayNext | Action::AddToQueue => {
            if r.plays.is_some() || r.preview {
                Ok(())
            } else {
                Err(said::NOTHING_PLAYS)
            }
        }
        Action::StartRadio
        | Action::Resume
        | Action::AddToPlaylist
        | Action::Download
        | Action::Sync => plays(r),
        Action::SoundsLike | Action::Favourite | Action::Rating | Action::Edit | Action::ChangeCover | Action::MissingTracks => {
            has_copy(v, r)
        }
        Action::Want => {
            if r.holding == Holding::Had {
                Err(said::HAD)
            } else if asked(v, r) {
                Err(said::REQUESTED)
            } else {
                Ok(())
            }
        }
        Action::Requested => {
            if asked(v, r) {
                Ok(())
            } else {
                Err(said::NOT_REQUESTED)
            }
        }
        Action::PlayFrom { copy } => copy_at(r, *copy).map(|_| ()),
        Action::SaveTo { copy, to } => target(copy_at(r, *copy)?, to),
        Action::MoveTo { copy, to } => {
            let c = copy_at(r, *copy)?;
            unconverted(c)?;
            // Between main libraries only (§5): into own music is a Save, into Incoming never (F34).
            if matches!(to.library, Library::Incoming { .. }) {
                Err(said::INTO_INCOMING)
            } else if matches!(c.library, Library::Main) && matches!(to.library, Library::Main) && to.folder != c.folder {
                Ok(())
            } else {
                Err(said::NOT_A_TARGET)
            }
        }
        Action::ReplaceIn { into } => replaceable(r, into),
        Action::CancelConversion { copy } => {
            if copy_at(r, *copy)?.converting {
                Ok(())
            } else {
                Err(said::NOT_CONVERTING)
            }
        }
        Action::Delete { copy } => unconverted(copy_at(r, *copy)?),
        Action::AddTo { copy, to } => target(waiting(copy_at(r, *copy)?)?, to),
        Action::Replace { copy, into } => {
            let c = waiting(copy_at(r, *copy)?)?;
            // UP03.4: an upload is added, never put in another's place.
            if uploaded(c).is_some() {
                return Err(said::UPLOAD_REPLACES_NOTHING);
            }
            replaceable(r, into)
        }
        Action::DeleteArrival { copy } => waiting(copy_at(r, *copy)?).map(|_| ()),
        Action::Undo { copy } => match copy_at(r, *copy)?.arrival.as_ref().map(|x| x.state) {
            Some(Arrival::Kept { .. } | Arrival::Replaced { .. } | Arrival::Rejected) => Ok(()),
            Some(Arrival::Waiting | Arrival::Gone) | None => Err(said::NOTHING_TO_UNDO),
        },
    }
}

/// What an action needs of a folder (SCENARIOS-WR K11): to make files there, to take them away, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Needs {
    Create,
    Remove,
    Both,
}

/// What the action writes, as the folders' rights allow it (WR2, WR17): a no for what it needs hides it; yes or not known offers
/// (WR3), the POST testing afresh (WR8).
fn writes(a: &Action, r: &Record) -> Result<(), &'static str> {
    use crate::writability::Answer;
    let from = |copy: &usize| r.copies.get(*copy).map(|c| (c.folder, Needs::Remove));
    let needs: Vec<(FolderId, Needs)> = match a {
        // A copy: the source keeps its files.
        Action::SaveTo { to, .. } => vec![(to.folder, Needs::Create)],
        // The files go from the source to the target (WR17: Keep takes them from Incoming).
        Action::MoveTo { copy, to } | Action::AddTo { copy, to } => from(copy).into_iter().chain([(to.folder, Needs::Create)]).collect(),
        // The target's copy goes and another comes.
        Action::ReplaceIn { into } => vec![(into.folder, Needs::Both)],
        Action::Replace { copy, into } => from(copy).into_iter().chain([(into.folder, Needs::Both)]).collect(),
        Action::Delete { copy } | Action::DeleteArrival { copy } => from(copy).into_iter().collect(),
        _ => Vec::new(),
    };
    let no = |a: &Answer| matches!(a, Answer::No(_));
    let refused = needs.iter().any(|(folder, needs)| {
        r.rights.iter().find(|(f, _)| f == folder).is_some_and(|(_, rights)| match needs {
            Needs::Create => no(&rights.create),
            Needs::Remove => no(&rights.remove),
            Needs::Both => no(&rights.create) || no(&rights.remove),
        })
    });
    if refused { Err(said::CANT_WRITE) } else { Ok(()) }
}

/// The key's scope: what changes anything takes a sign-in or a full key.
fn full(v: &Viewer) -> Result<(), &'static str> {
    if v.scope == Scope::Full { Ok(()) } else { Err(said::KEY) }
}

/// What a key that controls may do besides (CHECK-DC1's rulings 1 and 2): play (a reading key never: it is GET-only); and, an
/// administrator's control key alone, what Home Assistant does to a record (HA-CONTRACT-0.18 exactly: the review of an arrival and
/// its Undo; a track's heart and an album's tags are no record action). No record heart, no rating (RECHECK-DC1-VR01).
fn controls(v: &Viewer) -> Result<(), &'static str> {
    if v.scope == Scope::Read { Err(said::KEY) } else { Ok(()) }
}

/// Home Assistant's: a full key, or an administrator's control key.
fn reviews(v: &Viewer) -> Result<(), &'static str> {
    if v.scope == Scope::Full || (v.scope == Scope::Control && v.role.administers()) { Ok(()) } else { Err(said::KEY) }
}

fn administers(v: &Viewer) -> Result<(), &'static str> {
    if v.role.administers() { Ok(()) } else { Err(said::ADMINISTRATORS) }
}

/// A permission: an administrator has every one.
fn granted(v: &Viewer, may: bool, refused: &'static str) -> Result<(), &'static str> {
    if v.role.administers() || may { Ok(()) } else { Err(refused) }
}

/// Of a record only in people's own music, the owner of the copy added first (CN5).
fn first_owner(r: &Record) -> Option<&str> {
    let mut owners = Vec::new();
    for c in &r.copies {
        match &c.library {
            Library::Own(owner) => owners.push((c.added, owner.as_str())),
            Library::Main | Library::Incoming { .. } => return None,
        }
    }
    owners.into_iter().min_by_key(|&(added, _)| added).map(|(_, owner)| owner)
}

/// Who may delete a copy (§5): a main library's, administrators; own music's, its owner alone; Incoming's, administrators or
/// whoever asked for it (or uploaded it).
fn may_delete(v: &Viewer, c: &RecordCopy) -> Result<(), &'static str> {
    match &c.library {
        Library::Main => administers(v),
        Library::Own(owner) => {
            if owner == &v.account {
                Ok(())
            } else {
                Err(said::OWNER)
            }
        }
        Library::Incoming { .. } => {
            if v.role.administers() || asked_for(c, v) {
                Ok(())
            } else {
                Err(said::ASKERS)
            }
        }
    }
}

/// Whether a target is the viewer's own music, while it is on (their default target).
fn into_own(v: &Viewer, to: &Target) -> bool {
    matches!(&to.library, Library::Own(owner) if owner == &v.account) && v.own == Some(to.folder)
}

/// Whether the viewer may (a 403 where not), once the state allows it.
fn right(v: &Viewer, a: &Action, r: &Record) -> Result<Decision, &'static str> {
    match a {
        // Reading: anyone, a key of any scope too (§5: "a reading key too"). Play and Play from read the record's tracks (a GET).
        Action::Play
        | Action::SoundsLike
        | Action::PlayFrom { .. }
        | Action::Share
        | Action::WebSearch
        | Action::GeniusSearch
        | Action::GoTo
        | Action::View
        | Action::Requested
        | Action::RemoveFromDevice => Ok(Decision::Allow),
        // Queued or started on a player (a POST): never a reading key.
        Action::Shuffle | Action::PlayNext | Action::AddToQueue | Action::StartRadio | Action::Resume => controls(v).map(|()| Decision::Allow),
        Action::Favourite | Action::Rating => full(v).map(|()| Decision::Allow),
        Action::Want => {
            full(v)?;
            granted(v, v.may.request, said::REQUEST).map(|()| Decision::Allow)
        }
        Action::Download | Action::Sync => {
            full(v)?;
            granted(v, v.may.offline, said::OFFLINE).map(|()| Decision::Allow)
        }
        Action::AddToPlaylist => {
            full(v)?;
            granted(v, v.may.playlists, said::PLAYLISTS).map(|()| Decision::Allow)
        }
        Action::Edit => {
            full(v)?;
            if v.role.administers() || first_owner(r) == Some(v.account.as_str()) {
                Ok(Decision::Allow)
            } else {
                Err(said::ADMINISTRATORS)
            }
        }
        Action::ChangeCover
        | Action::MissingTracks
        | Action::SaveTo { .. }
        | Action::MoveTo { .. }
        | Action::ReplaceIn { .. }
        | Action::CancelConversion { .. }
        | Action::Replace { .. } => {
            full(v)?;
            administers(v).map(|()| Decision::Allow)
        }
        Action::Delete { copy } | Action::DeleteArrival { copy } => {
            // An arrival's Delete is the review's reject: Home Assistant's too.
            if matches!(a, Action::DeleteArrival { .. }) { reviews(v)? } else { full(v)? }
            may_delete(v, copy_at(r, *copy)?)?;
            Ok(Decision::AskFirst(Plan::Delete { copy: *copy }))
        }
        Action::AddTo { copy, to } => {
            reviews(v)?;
            if v.role.administers() {
                return Ok(Decision::Allow);
            }
            if !asked_for(copy_at(r, *copy)?, v) {
                return Err(said::ASKERS);
            }
            // Its asker adds it to their own music only, its default target.
            if into_own(v, to) { Ok(Decision::Allow) } else { Err(said::ADMINISTRATORS) }
        }
        // An arrival's answer is shared data: undone by whoever gave it, or any administrator (AMENDMENTS 2026-11-20 23:59), by the one
        // rule of who may undo (`change::undoer`, which the one path's `may_undo` reads too).
        Action::Undo { copy } => {
            reviews(v)?;
            let by = copy_at(r, *copy)?.arrival.as_ref().and_then(|x| x.by.as_deref());
            crate::change::undoer(v, by, crate::change::Scope::Shared, false).map(|()| Decision::Allow)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratarr_rules::holding::{CopyFacts, On, holding};

    // SCENARIOS-DC1's libraries, by their catalogue folders; root's own music for CN6's "Save to Your music".
    const MUSIC: FolderId = FolderId::from_raw(0);
    const IN: FolderId = FolderId::from_raw(1);
    const OWN_A: FolderId = FolderId::from_raw(2);
    const OWN_B: FolderId = FolderId::from_raw(3);
    const MORE: FolderId = FolderId::from_raw(4);
    const IN2: FolderId = FolderId::from_raw(5);
    const ROOTS: FolderId = FolderId::from_raw(7);
    const ALL: May = May { request: true, offline: true, playlists: true, share: true };

    fn root() -> Viewer {
        Viewer::new("root", true, None, May::default(), Some(ROOTS))
    }

    /// The reading key: an API key root made, scope Read.
    fn key() -> Viewer {
        Viewer::new("root", true, Some(Scope::Read), May::default(), Some(ROOTS))
    }

    fn alice() -> Viewer {
        Viewer::new("alice", false, None, ALL, Some(OWN_A))
    }

    fn bob() -> Viewer {
        Viewer::new("bob", false, None, ALL, Some(OWN_B))
    }

    /// A user with none of "Request albums", "Download in apps" and "Upload music".
    fn carol() -> Viewer {
        Viewer::new("carol", false, None, May { request: false, offline: false, playlists: true, share: true }, None)
    }

    fn main_lib(folder: FolderId) -> Target {
        Target { folder, library: Library::Main }
    }

    fn own_lib(folder: FolderId, owner: &str) -> Target {
        Target { folder, library: Library::Own(owner.to_string()) }
    }

    fn incoming_lib(folder: FolderId) -> Target {
        Target { folder, library: Library::Incoming { fetcher: cratarr_rules::holding::Fetcher::Lidarr, uploader: None } }
    }

    fn copy(target: Target, added: i64) -> RecordCopy {
        RecordCopy { folder: target.folder, library: target.library, added, converting: false, arrival: None }
    }

    fn arrival(target: Target, asked_by: &[&str]) -> RecordCopy {
        let asked_by = asked_by.iter().map(|a| a.to_string()).collect();
        RecordCopy { arrival: Some(ArrivalFacts { state: Arrival::Waiting, asked_by, by: None }), ..copy(target, 300) }
    }

    /// A record with these whole copies, for this viewer: its holding by the rules, every library counted.
    fn record(copies: Vec<RecordCopy>, plays: Option<usize>, v: &Viewer) -> Record {
        let facts: Vec<CopyFacts> =
            copies.iter().map(|c| CopyFacts { folder: c.folder.number(), library: c.library.clone(), present: 10, paired: 10, went: None }).collect();
        let holding = holding(&facts, Some(10), &v.account, &On::all());
        Record { copies, plays, preview: false, holding, open_requests: Vec::new(), rights: Vec::new() }
    }

    fn not_had() -> Record {
        Record { copies: Vec::new(), plays: None, preview: false, holding: Holding::NotHad, open_requests: Vec::new(), rights: Vec::new() }
    }

    fn refused_right(d: Decision) -> bool {
        matches!(d, Decision::Deny(Why::Right(_)))
    }

    fn refused_state(d: Decision) -> bool {
        matches!(d, Decision::Deny(Why::State(_)))
    }

    /// CN2 (SB8). Red first: the page offers Want to everyone (recordNotHad.ts:34), Discover alone reads `may_request`
    /// (Discover.svelte:72), and no answer carries a 403 for it (app/requests.rs:279 refuses with its words alone).
    #[test]
    fn want_is_offered_only_with_request_albums() {
        // "Answered", not had. `decide` takes no place: from search, an artist's missing list, a label page, Beyond and
        // Discover alike, one answer; Discover has no `may_request` of its own.
        let answered = not_had();
        assert_eq!(decide(&alice(), &Action::Want, &answered), Decision::Allow);
        let refused = decide(&carol(), &Action::Want, &answered);
        assert_eq!(refused, Decision::Deny(Why::Right("Requesting albums is not on for this account")));
        assert!(!can(&carol(), &Action::Want, &answered), "never shown to carol");
        let Decision::Deny(why) = refused else { panic!("{refused:?}") };
        assert_eq!(why.status(), 403, "a right is a 403, never a 409");
        assert_eq!(why.words(), said::REQUEST);
    }

    /// CN3 (OQ-DC1-3 (a): Requested shows its words with no tap before DC2). Red first: the sheet has no Requested of the
    /// server's (want-path.test.ts decides it on the page).
    #[test]
    fn requested_replaces_want_for_its_asker() {
        let mut answered = not_had();
        answered.open_requests = vec!["alice".to_string()];
        assert!(refused_state(decide(&alice(), &Action::Want, &answered)), "alice: no Want while hers is open");
        assert_eq!(decide(&alice(), &Action::Requested, &answered), Decision::Allow);
        assert_eq!(decide(&bob(), &Action::Want, &answered), Decision::Allow, "bob: Want");
        assert!(!can(&bob(), &Action::Requested, &answered), "never Requested by another account's request");
        for v in [root(), key(), alice(), bob(), carol()] {
            assert!(!(can(&v, &Action::Want, &answered) && can(&v, &Action::Requested, &answered)), "never both: {}", v.account);
        }
        // After the take-back: Want again for alice.
        answered.open_requests.clear();
        assert_eq!(decide(&alice(), &Action::Want, &answered), Decision::Allow);
        assert!(!can(&alice(), &Action::Requested, &answered));
    }

    /// CN5. Red first: the page decides it (`mayEdit`, copiesRule.ts:316).
    #[test]
    fn edit_is_the_administrators_and_the_first_own_copys_owner() {
        let edit = |v: &Viewer, copies: Vec<RecordCopy>| decide(v, &Action::Edit, &record(copies, Some(0), v));
        // Only in OWN-A (alice's first) and OWN-B (bob's, later), listed bob's first: the first added decides.
        let both = || vec![copy(own_lib(OWN_B, "bob"), 200), copy(own_lib(OWN_A, "alice"), 100)];
        let only_a = || vec![copy(own_lib(OWN_A, "alice"), 100)];
        let with_music = || vec![copy(main_lib(MUSIC), 50), copy(own_lib(OWN_A, "alice"), 100)];
        assert_eq!(edit(&alice(), both()), Decision::Allow);
        assert_eq!(edit(&alice(), only_a()), Decision::Allow);
        assert!(refused_right(edit(&alice(), with_music())), "only root may Edit the third");
        assert!(refused_right(edit(&bob(), both())), "bob's copy came later");
        assert!(refused_right(edit(&bob(), only_a())));
        assert!(refused_right(edit(&bob(), with_music())));
        for copies in [both(), only_a(), with_music()] {
            assert_eq!(edit(&root(), copies), Decision::Allow);
        }
    }

    /// A record with `rights` as the folders' (SCENARIOS-WR's tests).
    fn with_rights(mut r: Record, rights: Vec<(FolderId, crate::writability::Rights)>) -> Record {
        r.rights = rights;
        r
    }

    /// A read-only mount's rights (WR12).
    fn read_only() -> crate::writability::Rights {
        crate::writability::Rights::both(crate::writability::Answer::No(crate::writability::READ_ONLY_MOUNT.into()))
    }

    /// The refusal a write the folders can't take gets (WR2).
    fn cant_write() -> Decision {
        Decision::Deny(Why::State(said::CANT_WRITE))
    }

    /// Two Rooms' four writes: Keep and Replace of the arrival in IN (1), its Delete, and the Delete of MUSIC's older copy (0).
    fn two_rooms_writes() -> [Action; 4] {
        [
            Action::AddTo { copy: 1, to: main_lib(MUSIC) },
            Action::Replace { copy: 1, into: main_lib(MUSIC) },
            Action::DeleteArrival { copy: 1 },
            Action::Delete { copy: 0 },
        ]
    }

    /// SCENARIOS-WR WR2, WR3, WR17: what an action writes, offered by the folders' rights; never tested, everything offers;
    /// Incoming on a read-only mount: no Delete of the arrival, and no Keep or Replace, which take the files from it.
    #[test]
    fn an_action_is_offered_where_its_folders_can_be_written() {
        let root = root();
        let [keep, replace, discard, delete] = two_rooms_writes();
        for a in [&keep, &replace, &discard, &delete] {
            assert!(can(&root, a, &two_rooms(&root)), "{a:?}");
        }
        let in_ro = with_rights(two_rooms(&root), vec![(IN, read_only())]);
        assert_eq!(decide(&root, &discard, &in_ro), cant_write());
        assert_eq!(decide(&root, &keep, &in_ro), cant_write());
        assert_eq!(decide(&root, &replace, &in_ro), cant_write());
        assert!(can(&root, &delete, &in_ro), "MUSIC's copy is MUSIC's to remove");
    }

    /// SCENARIOS-WR WR2, WR6: Incoming writable, MUSIC read-only: the arrival's Delete is offered, Keep into MUSIC is not, nor a
    /// Delete of MUSIC's copy. MUSIC half right (takes files, none go): a Keep still lands; a Replace, which removes the old
    /// copy, does not.
    #[test]
    fn a_read_only_or_half_right_main_library_hides_what_it_cannot_take() {
        use crate::writability::{Answer, CANNOT_REMOVE, Rights};
        let root = root();
        let [keep, replace, discard, delete] = two_rooms_writes();
        let music_ro = with_rights(two_rooms(&root), vec![(IN, Rights::both(Answer::Yes)), (MUSIC, read_only())]);
        assert!(can(&root, &discard, &music_ro));
        assert_eq!(decide(&root, &keep, &music_ro), cant_write());
        assert_eq!(decide(&root, &replace, &music_ro), cant_write());
        assert_eq!(decide(&root, &delete, &music_ro), cant_write());
        let half = with_rights(two_rooms(&root), vec![(MUSIC, Rights { create: Answer::Yes, remove: Answer::No(CANNOT_REMOVE.into()) })]);
        assert!(can(&root, &keep, &half));
        assert_eq!(decide(&root, &replace, &half), cant_write());
        assert_eq!(decide(&root, &delete, &half), cant_write());
    }

    /// SCENARIOS-WR WR2: a Move between main libraries needs the source to give its files up and the target to take them; a Save
    /// copies, so only the target's no counts; what writes nothing is never refused for writing.
    #[test]
    fn a_move_needs_both_ends_and_a_save_its_target() {
        use crate::writability::{Answer, Rights};
        let root = root();
        let no = || Answer::No("cannot create a file here: Permission denied (os error 13)".into());
        let moved = || record(vec![copy(main_lib(MUSIC), 10)], Some(0), &root);
        let move_to = Action::MoveTo { copy: 0, to: main_lib(MORE) };
        assert!(can(&root, &move_to, &moved()));
        assert_eq!(decide(&root, &move_to, &with_rights(moved(), vec![(MORE, Rights { create: no(), remove: no() })])), cant_write());
        assert_eq!(decide(&root, &move_to, &with_rights(moved(), vec![(MUSIC, Rights { create: Answer::Yes, remove: no() })])), cant_write());
        let save = Action::SaveTo { copy: 0, to: own_lib(OWN_A, "alice") };
        assert!(can(&root, &save, &with_rights(moved(), vec![(MUSIC, read_only())])));
        assert_eq!(decide(&root, &save, &with_rights(moved(), vec![(OWN_A, read_only())])), cant_write());
        assert!(can(&root, &Action::Play, &with_rights(moved(), vec![(MUSIC, read_only())])));
    }

    /// SCENARIOS-WR WR23: a record held only in another server's folders has no copy of ours (rules::holding::Library is Main,
    /// Incoming or Own), so no Move or Delete is offered for it. WR24: each user's own folder is its own fact, so one user's
    /// read-only folder hides Save for that user only.
    #[test]
    fn another_servers_copy_and_each_own_folder_are_their_own() {
        use crate::writability::{Answer, READ_ONLY_MOUNT, Rights};
        let root = root();
        let elsewhere = record(Vec::new(), None, &root);
        assert!(!can(&root, &Action::MoveTo { copy: 0, to: main_lib(MORE) }, &elsewhere), "WR23: no copy of ours to move");
        assert!(!can(&root, &Action::Delete { copy: 0 }, &elsewhere), "WR23: none to delete");
        let mut r = record(vec![copy(main_lib(MUSIC), 10)], Some(0), &root);
        r.rights = vec![(OWN_A, Rights::both(Answer::No(READ_ONLY_MOUNT.into())))];
        let cant = Decision::Deny(Why::State(said::CANT_WRITE));
        assert_eq!(decide(&root, &Action::SaveTo { copy: 0, to: own_lib(OWN_A, "alice") }, &r), cant, "WR24: alice's folder says no");
        assert!(can(&root, &Action::SaveTo { copy: 0, to: own_lib(OWN_B, "bob") }, &r), "WR24: bob's is its own");
    }

    /// The Two Rooms arrival of CN7: `al-9` in IN, asked by alice (her own music on, OWN-A her default); MUSIC holds an
    /// older MP3.
    fn two_rooms(v: &Viewer) -> Record {
        record(vec![copy(main_lib(MUSIC), 10), arrival(incoming_lib(IN), &["alice"])], Some(0), v)
    }

    /// CN7. Red first: three paths decide apart today (api.rs:287-289, app/albums.rs:30-48, serve/review.rs).
    #[test]
    fn an_arrival_is_the_administrators_and_its_askers() {
        let add_own = Action::AddTo { copy: 1, to: own_lib(OWN_A, "alice") };
        let add_music = Action::AddTo { copy: 1, to: main_lib(MUSIC) };
        let replace = Action::Replace { copy: 1, into: main_lib(MUSIC) };
        let delete = Action::DeleteArrival { copy: 1 };
        let ask = Decision::AskFirst(Plan::Delete { copy: 1 });
        // Add to Your music (OWN-A, her default).
        assert_eq!(decide(&alice(), &add_own, &two_rooms(&alice())), Decision::Allow);
        for v in [bob(), carol()] {
            assert!(refused_right(decide(&v, &add_own, &two_rooms(&v))), "{}", v.account);
        }
        assert!(!can(&key(), &add_own, &two_rooms(&key())));
        // Add to MUSIC; Replace in MUSIC (better): administrators.
        for action in [&add_music, &replace] {
            assert_eq!(decide(&root(), action, &two_rooms(&root())), Decision::Allow, "{action:?}");
            for v in [alice(), bob(), carol()] {
                assert!(refused_right(decide(&v, action, &two_rooms(&v))), "{action:?} for {}", v.account);
            }
            assert!(!can(&key(), action, &two_rooms(&key())));
        }
        // Delete: administrators or its asker, a yes first.
        assert_eq!(decide(&root(), &delete, &two_rooms(&root())), ask);
        assert_eq!(decide(&alice(), &delete, &two_rooms(&alice())), ask);
        for v in [bob(), carol()] {
            assert!(refused_right(decide(&v, &delete, &two_rooms(&v))), "{}", v.account);
        }
        // Undo, after root's Add to MUSIC: whoever did it.
        let kept = |v: &Viewer| {
            let mut r = two_rooms(v);
            r.copies[1] = RecordCopy {
                arrival: Some(ArrivalFacts { state: Arrival::Kept { into: MUSIC }, asked_by: vec!["alice".to_string()], by: Some("root".to_string()) }),
                ..copy(main_lib(MUSIC), 300)
            };
            r
        };
        let undo = Action::Undo { copy: 1 };
        assert_eq!(decide(&root(), &undo, &kept(&root())), Decision::Allow);
        for v in [alice(), bob(), carol()] {
            assert!(refused_right(decide(&v, &undo, &kept(&v))), "{}", v.account);
        }
        assert!(!can(&key(), &undo, &kept(&key())));
        // A kept arrival is no longer waiting: a second Keep is refused by its state (AR3).
        assert!(refused_state(decide(&root(), &Action::AddTo { copy: 1, to: main_lib(MORE) }, &kept(&root()))));
    }

    /// A4.4 (the owner 2026-12-04: an administrator's rights, owning nothing): Cratarr's own work is a viewer of its own, never an
    /// account "" whose rights hang on whether signing in is on.
    #[test]
    fn cratarr_s_own_work_administers_and_owns_nothing() {
        let v = Viewer::cratarr();
        assert_eq!((v.role, v.scope, v.may, v.own), (Role::Cratarr, Scope::Full, May { request: true, offline: true, playlists: true, share: true }, None));
        assert!(v.role.administers(), "an administrator's rights");
        assert!(v.account.is_empty(), "no account: owns nothing");
    }

    /// CN8. Red first: five ways decide a role today (`administering()`, `admin_or_key`, the stored flag, `rights()`, the
    /// page's `me.admin`).
    #[test]
    fn the_role_is_decided_once() {
        assert_eq!(root().role, Role::Administrator);
        for scope in [Scope::Full, Scope::Control, Scope::Read] {
            let v = Viewer::new("root", true, Some(scope), May::default(), None);
            assert_eq!((v.role, v.scope), (Role::AdministratorsKey, scope), "an administrator's key");
        }
        assert_eq!(alice().role, Role::User);
        assert_eq!(Viewer::new("alice", false, Some(Scope::Full), ALL, Some(OWN_A)).role, Role::User, "a user's key");
        // A record right reads the role and the key's scope: an administrator's full key edits, a reading key doesn't.
        let had = record(vec![copy(main_lib(MUSIC), 10)], Some(0), &root());
        let full_key = Viewer::new("root", true, Some(Scope::Full), May::default(), None);
        assert_eq!(decide(&full_key, &Action::Edit, &had), Decision::Allow);
        assert_eq!(decide(&key(), &Action::Edit, &had), Decision::Deny(Why::Right(said::KEY)));
        // Never a record right reading the admin flag itself: `decide`'s module reads `role` alone.
        let rules = cratarr_test_utils::code::production(include_str!("can.rs"));
        assert!(!rules.contains(".admin "), "a right reads the role, never the flag");
        assert!(!rules.contains(".admin)") && !rules.contains(".admin,") && !rules.contains(".admin;"));
    }

    /// CN4's `decide` half (its test, `the_play_row_is_offered_where_a_copy_plays_or_a_preview`, is the records crate's: it
    /// reads `copy_for`, which gives `plays` here).
    #[test]
    fn the_play_row_follows_the_copy_that_plays_or_a_preview() {
        let night_ferry = |plays: Option<usize>| record(vec![copy(main_lib(MUSIC), 10), arrival(incoming_lib(IN), &[])], plays, &alice());
        assert_eq!(decide(&alice(), &Action::Play, &night_ferry(Some(0))), Decision::Allow, "every library on: MUSIC's plays");
        // No copy named to play: refused (the records crate's `copy_opened` names one wherever a copy is present, CN4).
        assert!(refused_state(decide(&alice(), &Action::Play, &night_ferry(None))));
        assert_eq!(decide(&alice(), &Action::PlayFrom { copy: 1 }, &night_ferry(None)), Decision::Allow);
        // Not had, with a preview; without.
        let preview = Record { preview: true, ..not_had() };
        assert_eq!(decide(&alice(), &Action::Play, &preview), Decision::Allow);
        assert!(refused_state(decide(&alice(), &Action::Play, &not_had())));
        // The preview queues as its card menu does (0.19.7, the owner, 2026-12-17, by question); no radio of it.
        for action in [Action::Shuffle, Action::PlayNext, Action::AddToQueue] {
            assert_eq!(decide(&alice(), &action, &preview), Decision::Allow, "{action:?}");
            assert!(refused_state(decide(&alice(), &action, &not_had())), "{action:?}: nothing to hear");
        }
        assert!(refused_state(decide(&alice(), &Action::StartRadio, &preview)), "no radio of a preview");
        // The reading key: Play and Play from (a GET); never what is queued or started on a player (a POST: CHECK-DC1's ruling 1).
        assert_eq!(decide(&key(), &Action::Play, &night_ferry(Some(0))), Decision::Allow);
        assert_eq!(decide(&key(), &Action::PlayFrom { copy: 1 }, &night_ferry(Some(0))), Decision::Allow);
        for action in [Action::Shuffle, Action::PlayNext, Action::AddToQueue, Action::StartRadio] {
            assert!(refused_right(decide(&key(), &action, &night_ferry(Some(0)))), "{action:?}");
        }
    }

    /// The 23:59 rule (CHECK-DC1's ruling 3), the one rule GF's path reads (`change::undoer`): what is kept per account is its
    /// account's alone, an administrator's too; shared data is its maker's or any administrator's; the refusal says "That isn't
    /// yours to undo.".
    #[test]
    fn undo_is_the_makers_or_for_shared_data_any_administrators() {
        use crate::change::{Scope as Kept, said as undo_said, undoer};
        let admin2 = Viewer::new("admin2", true, None, May::default(), None);
        assert_eq!(undoer(&alice(), Some("alice"), Kept::Account, false), Ok(()));
        assert_eq!(undoer(&root(), Some("alice"), Kept::Account, false), Err(undo_said::NOT_YOURS), "her playlist: hers alone");
        assert_eq!(undoer(&admin2, Some("root"), Kept::Shared, false), Ok(()), "any administrator");
        assert_eq!(undoer(&bob(), Some("root"), Kept::Shared, false), Err("That isn't yours to undo."));
        assert_eq!(undoer(&bob(), Some("bob"), Kept::Shared, false), Ok(()), "its maker");
    }

    /// CN6's `decide` half (its test, `library_actions_name_their_copy_and_follow_the_server`, is the records crate's: the
    /// view lists them). Night Ferry in MUSIC (MP3) and OWN-A (FLAC, better); MORE, IN and IN2 exist.
    #[test]
    fn each_library_action_names_its_copy_and_decide_holds_it() {
        let night_ferry = |v: &Viewer| record(vec![copy(main_lib(MUSIC), 10), copy(own_lib(OWN_A, "alice"), 20)], Some(0), v);
        let (r, a) = (night_ferry(&root()), night_ferry(&alice()));
        // root.
        assert_eq!(decide(&root(), &Action::MoveTo { copy: 0, to: main_lib(MORE) }, &r), Decision::Allow, "Move to MORE");
        assert_eq!(decide(&root(), &Action::SaveTo { copy: 0, to: own_lib(ROOTS, "root") }, &r), Decision::Allow, "Save to Your music");
        assert_eq!(decide(&root(), &Action::SaveTo { copy: 0, to: own_lib(OWN_B, "bob") }, &r), Decision::Allow, "Save to bob's music");
        assert_eq!(decide(&root(), &Action::ReplaceIn { into: main_lib(MUSIC) }, &r), Decision::Allow, "Replace in MUSIC");
        assert_eq!(decide(&root(), &Action::Delete { copy: 0 }, &r), Decision::AskFirst(Plan::Delete { copy: 0 }), "MUSIC's copy");
        assert!(refused_state(decide(&root(), &Action::MoveTo { copy: 0, to: incoming_lib(IN) }, &r)), "no Move to IN");
        assert!(refused_state(decide(&root(), &Action::MoveTo { copy: 0, to: incoming_lib(IN2) }, &r)), "no Move to IN2");
        assert!(refused_right(decide(&root(), &Action::Delete { copy: 1 }, &r)), "no Delete of OWN-A's copy");
        // Never: root denied Save to MUSIC from OWN-A because the copy is not his to delete (A.4's 7th).
        assert_eq!(decide(&root(), &Action::SaveTo { copy: 1, to: main_lib(MUSIC) }, &r), Decision::Allow);
        // alice.
        assert_eq!(decide(&alice(), &Action::Delete { copy: 1 }, &a), Decision::AskFirst(Plan::Delete { copy: 1 }), "OWN-A's copy");
        assert!(refused_right(decide(&alice(), &Action::MoveTo { copy: 0, to: main_lib(MORE) }, &a)), "no Move");
        assert!(refused_right(decide(&alice(), &Action::SaveTo { copy: 1, to: main_lib(MUSIC) }, &a)), "no Save to MUSIC");
        // A copy that isn't there is a state, never a panic.
        assert!(refused_state(decide(&root(), &Action::Delete { copy: 9 }, &r)));
    }
}
