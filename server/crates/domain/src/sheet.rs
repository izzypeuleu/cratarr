//! The track's, the playlist's and the crate's sheets as the server sends them (SCENARIOS-DC1b TK2, TK8, TK12, PK1, CT1, CT7;
//! DOMAIN-CORE §6): pure, over what the store read. Each entry is one `decide()` allows (`can::subjects`), its words, icon, group
//! and `away` mark the one wording table's (`words::entry`), its address today's handler; the sections those that hold an entry,
//! in the sheets' one order (`when::SHEET`). A place drops what it shows already (from a record's panel, no Go to its record).

use crate::can::subjects::{
    CrateAction, CrateFacts, CrateKind, PlaylistAction, PlaylistFacts, TrackAction, TrackFacts, WordKind, decide_crate, decide_playlist, decide_track,
};
use crate::can::{Decision, Viewer};
use crate::view::{ActionView, Fields, Group, Link, Method, Named, What};
use crate::when::{SHEET, Section};
use crate::words::{entry, titled};

/// What a sheet offers: its actions (each with its address), its links (Go to, View, Share, the web searches) and its sections.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sheet {
    pub actions: Vec<ActionView>,
    pub links: Vec<Link>,
    pub sections: Vec<Section>,
}

/// Where a track's sheet opens (TK2's `from`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    /// A record's panel (`library`, TK2: Night Ferry's): its record shown already.
    Record,
    /// A playlist's or a crate's list (`playlist`, `crate`): the list it names.
    List,
    Search,
    Home,
    Player,
    Work,
    Downloads,
    /// Ticked tracks: what every one allows, the page's to join.
    Several,
}

impl Opened {
    /// The place a `from` word names; none for a word no track's sheet opens from.
    pub fn of(from: &str) -> Option<Self> {
        Some(match from {
            "library" => Opened::Record,
            "playlist" | "crate" => Opened::List,
            "search" => Opened::Search,
            "home" => Opened::Home,
            "player" => Opened::Player,
            "work" => Opened::Work,
            "downloads" => Opened::Downloads,
            "several" => Opened::Several,
            _ => return None,
        })
    }
}

/// The list a track's sheet is opened in: its id and name, and a playlist's facts (none for a crate).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListOf {
    pub id: String,
    pub name: String,
    pub playlist: Option<PlaylistFacts>,
}

/// A track (or a line of a playlist) as the store read it for its sheet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackOf {
    pub source: String,
    /// Its song's id; empty for a line with no track (TK8).
    pub id: String,
    /// Its title; a line with no track, the file's name or the title it remembers.
    pub title: String,
    /// Its credit as the one formatter gives it.
    pub credit: String,
    /// Its credit's artists, each by its id.
    pub artists: Vec<Named>,
    /// Its record's id (`al-<n>`), where one is known.
    pub record: Option<String>,
    /// Its record's type's word ("album", "EP"; "record" where it has none: OQ-GOTO).
    pub word: String,
    /// Its record's genres as GEN's words layer holds them, strongest first (TK14).
    pub genres: Vec<String>,
    pub has_versions: bool,
    pub facts: TrackFacts,
    pub list: Option<ListOf>,
}

/// A playlist as the store read it for its sheet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaylistOf {
    pub id: String,
    pub name: String,
    pub facts: PlaylistFacts,
}

/// A crate as the store read it for its sheet: a word crate's kind and word (`genre`, `Electronic`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateOf {
    pub id: String,
    pub name: String,
    pub facts: CrateFacts,
    pub word: Option<(String, String)>,
    /// The record whose chip opened a word's crate (`al-<n>`, CT7): Remove from this record's address.
    pub record: Option<String>,
}

/// The section an entry of these sheets sits in, by its group: the large actions the Play row's; Change holds what changes or
/// removes it. A place's own entries (Remove from a playlist, Not in a crate) sit in the context instead.
fn section_of(name: &str) -> Section {
    match entry(name).group {
        Group::Play => Section::Play,
        Group::Want | Group::Go | Group::Discover => Section::Go,
        Group::Feel => Section::Feel,
        Group::Collect => Section::Collect,
        Group::Take => Section::Take,
        Group::Know => Section::Know,
        Group::Change | Group::Library | Group::Remove => Section::Change,
    }
}

/// A sheet as it is drawn up: each entry pushed only where `decide()` lets it go ahead.
#[derive(Default)]
struct Drawn {
    actions: Vec<ActionView>,
    links: Vec<Link>,
}

impl Drawn {
    /// An action, where `d` allows it (a yes asked first where it asks one), in its group's section or `section`.
    #[allow(clippy::too_many_arguments)]
    fn action(&mut self, d: Decision, name: &str, fill: &str, section: Option<Section>, method: Method, href: String, fields: Fields) {
        let confirm = match d {
            Decision::Allow => None,
            Decision::AskFirst(_) => Some(vec![format!("{}?", titled(name, fill))]),
            Decision::Deny(_) => return,
        };
        let e = entry(name);
        self.actions.push(ActionView {
            name: name.to_string(),
            title: titled(name, fill),
            icon: e.icon.to_string(),
            group: e.group,
            section: section.unwrap_or_else(|| section_of(name)),
            method,
            href,
            fields: Some(fields),
            confirm,
            away: e.away,
        });
    }

    /// A link (a place it goes, asking the server nothing), where `d` allows it.
    fn link(&mut self, d: Decision, name: &str, fill: &str, href: String) {
        if matches!(d, Decision::Deny(_)) {
            return;
        }
        let e = entry(name);
        self.links.push(Link { name: name.to_string(), title: titled(name, fill), icon: e.icon.to_string(), group: e.group, section: section_of(name), href, away: e.away, edition: None, tracks: None });
    }

    /// The sheet: the head, then each section that holds an entry, in the sheets' one order.
    fn sheet(self) -> Sheet {
        let used = |s: Section| s == Section::Head || self.actions.iter().any(|a| a.section == s) || self.links.iter().any(|l| l.section == s);
        let sections = SHEET.iter().copied().filter(|s| used(*s)).collect();
        Sheet { actions: self.actions, links: self.links, sections }
    }
}

/// Words as a web search's query asks them.
fn query(words: &str) -> String {
    words.bytes().map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else if b == b' ' { "+".into() } else { format!("%{b:02X}") }).collect()
}

/// What an action plays or keeps: `/api/play`'s, `/api/radio/next`'s and `/api/export`'s `what`.
fn what(kind: &str, source: &str, id: &str, how: Option<&str>) -> Fields {
    Fields { what: Some(What { kind: kind.into(), source: source.into(), id: id.into() }), how: how.map(str::to_string), ..Fields::default() }
}

/// The track's sheet for `v`, opened `from` (TK2, TK8): its large actions, the place's context (Remove from the playlist it is
/// opened in, its owner's; Not in the crate it is opened in), Go to its record (not from the record's own panel), its artists and
/// its genres (at most two, GEN's), Sounds like this and Other versions, one's own marks, Add to playlist, Download… and Share, Info
/// and the web searches, and the administrators' Edit and Find a better copy…. A line with no playable file (TK8): Remove from the
/// playlist and Repair… (its owner's), Go to its record where it remembers one, and Web search.
pub fn track_sheet(v: &Viewer, t: &TrackOf, from: Opened) -> Sheet {
    let mut b = Drawn::default();
    let d = |a: TrackAction| decide_track(v, a, &t.facts);
    let (source, id) = (t.source.as_str(), t.id.as_str());
    let api = format!("/api/track/{source}/{id}");
    let plays = t.facts.has_track && !t.facts.missing;
    b.action(d(TrackAction::PlayNext), "play_next", "", None, Method::Post, "/api/play".into(), what("track", source, id, Some("next")));
    b.action(d(TrackAction::AddToQueue), "add_to_queue", "", None, Method::Post, "/api/play".into(), what("track", source, id, Some("last")));
    b.action(d(TrackAction::StartRadio), "start_radio", "", None, Method::Post, "/api/radio/next".into(), what("track", source, id, None));
    // The snippet strip: drawn where the device's own "Snippets in menus" is on.
    b.action(d(TrackAction::Snippet), "snippet", "", None, Method::Get, format!("/api/file/{source}/{id}"), Fields::default());
    if let Some(list) = &t.list {
        match &list.playlist {
            Some(p) => {
                // A line with a track is taken out by its track (TK4); one with none by the playlist's ops.
                let href = if t.facts.has_track { format!("{api}/playlists/{}", list.id) } else { format!("/api/playlists/{}/ops", list.id) };
                b.action(d(TrackAction::RemoveFromList), "remove_from_list", &list.name, Some(Section::Context), Method::Post, href, Fields::default());
                if !plays {
                    let named = Fields { name: Some(list.name.clone()), ..Fields::default() };
                    b.action(decide_playlist(v, PlaylistAction::Repair, p), "repair", "", None, Method::Post, "/api/repairs/relink".into(), named);
                }
            }
            None => {
                for a in &t.artists {
                    let named = Fields { name: Some(a.name.clone()), ..Fields::default() };
                    b.action(d(TrackAction::NotInCrate), "not_in_crate", &a.name, Some(Section::Context), Method::Post, format!("/api/crates/{}/not-artist", list.id), named);
                }
                let href = format!("/api/crates/{}/left-out", list.id);
                b.action(d(TrackAction::ExcludeFromCrate), "exclude_from_crate", &list.name, None, Method::Post, href, what("track", source, id, None));
            }
        }
    }
    if from != Opened::Record
        && let Some(record) = &t.record
    {
        b.link(d(TrackAction::GoTo), "go_record", &t.word, format!("album:{source}/{record}"));
    }
    if plays {
        for a in &t.artists {
            b.link(d(TrackAction::GoTo), "go_artist", &a.name, format!("artist:{source}/{}", a.id));
        }
        for g in t.genres.iter().take(2) {
            b.link(d(TrackAction::GoTo), "go_genre", g, format!("crate:genre:{g}"));
        }
    }
    b.link(d(TrackAction::SoundsLike), "sounds_like", "", format!("crate-new:like:{id}"));
    if t.has_versions {
        b.action(d(TrackAction::OtherVersions), "other_versions", "", None, Method::Get, format!("/api/tracks/{source}/{id}/versions"), Fields::default());
    }
    b.action(d(TrackAction::Favourite), "favourite", "", None, Method::Post, format!("{api}/favorite"), Fields::default());
    // Its rating: OpenSubsonic's door (`setRating`), today's one for a track.
    b.action(d(TrackAction::Rating), "rating", "", None, Method::Post, format!("/rest/setRating?id={id}"), Fields::default());
    b.action(d(TrackAction::ExcludeEverywhere), "exclude_everywhere", "", None, Method::Post, "/api/excluded".into(), what("track", source, id, None));
    for a in &t.artists {
        let named = Fields { name: Some(a.name.clone()), ..Fields::default() };
        b.action(d(TrackAction::ExcludeArtistEverywhere), "exclude_artist_everywhere", &a.name, None, Method::Put, format!("/api/me/excluded-artists/{}", a.id), named);
    }
    b.action(d(TrackAction::AddToPlaylist), "add_to_playlist", "", None, Method::Get, format!("{api}/playlists"), Fields::default());
    b.action(d(TrackAction::Download), "download", "", None, Method::Post, "/api/export".into(), what("track", source, id, None));
    if let Some(record) = &t.record {
        b.link(d(TrackAction::Share), "share", "", format!("album:{source}/{record}"));
    }
    b.action(d(TrackAction::Info), "info", "", None, Method::Get, format!("{api}/details"), Fields::default());
    let words = query(&[t.credit.as_str(), t.title.as_str()].iter().filter(|w| !w.is_empty()).copied().collect::<Vec<_>>().join(" "));
    b.link(d(TrackAction::WebSearch), "web_search", "", format!("https://duckduckgo.com/?q={words}"));
    b.link(d(TrackAction::GeniusSearch), "genius_search", "", format!("https://genius.com/search?q={words}"));
    b.action(d(TrackAction::Edit), "edit", "", None, Method::Put, format!("{api}/words"), Fields::default());
    let record = Fields { record: t.record.clone(), ..Fields::default() };
    b.action(d(TrackAction::FindBetterCopy), "find_better_copy", "", None, Method::Post, "/api/track-search".into(), record);
    b.sheet()
}

/// The playlist's sheet for `v` (PK1): its large actions, View, one's own marks, Copy to my playlists, Download…, Sync, Share,
/// sharing with other users and its media servers' copies, Info, and its owner's changes; Delete asks first.
pub fn playlist_sheet(v: &Viewer, p: &PlaylistOf) -> Sheet {
    let mut b = Drawn::default();
    let d = |a: PlaylistAction| decide_playlist(v, a, &p.facts);
    let api = format!("/api/playlists/{}", p.id);
    let it = |how: Option<&str>| what("playlist", "cratarr", &p.id, how);
    b.action(d(PlaylistAction::Play), "play", "", None, Method::Post, "/api/play".into(), it(Some("play")));
    b.action(d(PlaylistAction::Shuffle), "shuffle", "", None, Method::Post, "/api/play".into(), it(Some("shuffle")));
    b.action(d(PlaylistAction::StartRadio), "start_radio", "", None, Method::Post, "/api/radio/next".into(), it(None));
    b.link(d(PlaylistAction::View), "view", "playlist", format!("playlist:{}", p.id));
    b.action(d(PlaylistAction::Favourite), "favourite", "", None, Method::Post, format!("{api}/favorite"), Fields::default());
    b.action(d(PlaylistAction::Pin), "pin", "", None, Method::Put, "/api/me/preferences/pinned".into(), Fields::default());
    b.action(d(PlaylistAction::CopyToMine), "copy_to_mine", "", None, Method::Post, format!("{api}/copy"), Fields::default());
    b.action(d(PlaylistAction::Download), "download", "", None, Method::Post, "/api/export".into(), it(None));
    b.action(d(PlaylistAction::Sync), "sync", "", None, Method::Get, format!("{api}/tracks"), Fields::default());
    b.link(d(PlaylistAction::Share), "share", "", format!("playlist:{}", p.id));
    let shared = PlaylistAction::SharedWithUsers { on: !p.facts.shared };
    b.action(d(shared), "shared_with_users", "", None, Method::Put, format!("{api}/shared"), Fields::default());
    b.action(d(PlaylistAction::SyncLinks), "sync_links", "", None, Method::Put, format!("{api}/link"), Fields::default());
    b.action(d(PlaylistAction::Info), "info", "", None, Method::Get, "/api/playlists/stats".into(), Fields::default());
    b.action(d(PlaylistAction::Rename), "rename", "", None, Method::Post, format!("{api}/rename"), Fields::default());
    b.action(d(PlaylistAction::SpokenAs), "spoken_as", "", None, Method::Put, format!("{api}/spoken"), Fields::default());
    b.action(d(PlaylistAction::Edit), "edit", "", None, Method::Put, format!("{api}/entries"), Fields::default());
    b.action(d(PlaylistAction::Repair), "repair", "", None, Method::Get, "/api/repairs".into(), Fields { name: Some(p.name.clone()), ..Fields::default() });
    b.action(d(PlaylistAction::Delete), "delete", "playlist", None, Method::Delete, api.clone(), Fields::default());
    b.sheet()
}

/// The crate's sheet for `v` (CT1, CT7): its large actions, View and Share, a pin, Save as playlist or a crate from it, Download… and
/// Sync, its picture (each account's own), Info, an own crate's Edit and Delete, a word's Rename everywhere, Merge into… and Remove
/// everywhere (the administrators'), and Remove from this record where it was opened from a record's chip and CN5's Edit allows.
pub fn crate_sheet(v: &Viewer, c: &CrateOf) -> Sheet {
    let mut b = Drawn::default();
    let d = |a: CrateAction| decide_crate(v, a, &c.facts);
    let api = format!("/api/crates/{}", c.id);
    let it = |how: Option<&str>| what("crate", "cratarr", &c.id, how);
    let word = c.word.clone().unwrap_or_default();
    b.action(d(CrateAction::Play), "play", "", None, Method::Post, "/api/play".into(), it(Some("play")));
    b.action(d(CrateAction::Shuffle), "shuffle", "", None, Method::Post, "/api/play".into(), it(Some("shuffle")));
    b.action(d(CrateAction::StartRadio), "start_radio", "", None, Method::Post, "/api/radio/next".into(), it(None));
    let kind = if matches!(c.facts.kind, CrateKind::Word(WordKind::Genre)) { "genre" } else { "crate" };
    b.link(d(CrateAction::View), "view", kind, format!("crate:{}", c.id));
    b.action(d(CrateAction::Pin), "pin", "", None, Method::Put, "/api/me/preferences/pinned".into(), Fields::default());
    b.action(d(CrateAction::SaveAsPlaylist), "save_as_playlist", "", None, Method::Post, format!("{api}/playlist"), Fields::default());
    b.action(d(CrateAction::StartCrate), "start_crate", "", None, Method::Post, "/api/crates".into(), it(None));
    b.action(d(CrateAction::GrabCrate), "grab_crate", "", None, Method::Post, "/api/crates".into(), it(None));
    b.action(d(CrateAction::Download), "download", "", None, Method::Post, "/api/export".into(), it(None));
    b.action(d(CrateAction::Sync), "sync", "", None, Method::Get, format!("{api}/rows"), Fields::default());
    b.link(d(CrateAction::Share), "share", "", format!("crate:{}", c.id));
    b.action(d(CrateAction::Info), "info", "", None, Method::Get, api.clone(), Fields::default());
    b.action(d(CrateAction::Edit), "edit", "", None, Method::Put, api.clone(), Fields::default());
    b.action(d(CrateAction::Picture), "change_cover", "", None, Method::Put, format!("{api}/image"), Fields::default());
    let named = Fields { name: Some(word.1.clone()), ..Fields::default() };
    b.action(d(CrateAction::RenameWord), "rename_word", "", None, Method::Put, format!("/api/words/aliases/{}", word.0), named.clone());
    b.action(d(CrateAction::MergeWord), "merge_word", "", None, Method::Post, format!("/api/words/{}/merge", word.0), named.clone());
    b.action(d(CrateAction::RemoveWord), "remove_word", "", None, Method::Put, format!("/api/words/catalogue/{}", word.0), named);
    b.action(d(CrateAction::RemoveFromRecord), "remove_from_record", "", None, Method::Put, "/api/albums/overrides".into(), Fields { record: c.record.clone(), ..Fields::default() });
    b.action(d(CrateAction::Delete), "delete", "crate", None, Method::Delete, api.clone(), Fields::default());
    b.sheet()
}
