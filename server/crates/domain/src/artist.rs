//! An artist as one entity (SCENARIOS-DC3 ENT, PIC; SCENARIOS-NAMES NAMES.1, NAMES.2, NAMES.7): its name as a fact with sources,
//! its one picture, its state, and what a viewer may do with it. Pure: the store hands it what it keeps.
//!
//! - **The name** ([`resolve_name`], decision 0105 rule 6 as amended 2026-11-20; Q1 (a)): the hand's, else the files' name beside
//!   the artist's own id (the one most files pair with it, a main library's files before own music's: T-NAMES-1), else the first
//!   service to answer a name that still answers it (OQ-NAMES-3 (a)). The files' name gives way only on a real clash: a service
//!   names the id otherwise **and** another artist here holds that name by its own id (OQ-NAMES-1 (a)).
//! - **The picture** ([`picture_of`], D.1's pictures row; PIC.1): the hand's pick, else the first candidate to answer whose source
//!   still answers, else the stand-in. No source ranks above another, and a record's cover never stands in.
//! - **Who may rename** ([`decide`], NAMES.7, OQ-NAMES-4 (a)): administrators, any artist, wherever its records lie.

use serde::{Deserialize, Serialize};

use crate::can::{Decision, Scope, Viewer, Why};
use crate::identity::one_name;
use crate::view::{FactVersion, FactView};

/// The words an artist's answers and refusals say, in one place.
pub mod said {
    /// NAMES.7: a rename or a Reset asked by anyone but an administrator.
    pub const RENAME: &str = "Renaming artists is for administrators";
    /// NAMES.6 (Never): a name of nothing but spaces.
    pub const EMPTY: &str = "A name can't be empty";
    /// A Reset with no name of the hand's set.
    pub const NO_HAND: &str = "No name is set by hand.";
    /// ENT.2 (a), ENT.3: a bare name no artist here has.
    pub const UNKNOWN: &str = "No artist of that name here";
    /// ENT.11 (c): an artist forgotten while it was asked of.
    pub const NO_LONGER: &str = "This artist is no longer known";
    /// ENT.4: a forgotten artist's tombstone, in the record tombstone's words.
    pub const GONE: &str = "That artist is gone";
    /// ENT.2 (e), ENT.12: a name longer than any is (`NAME_MOST`), or none.
    pub const NAME_LENGTH: &str = "An artist's name is 1 to 500 characters.";
    /// MATCH.8 (b): a join asked by anyone but an administrator.
    pub const JOIN: &str = "Joining artists is for administrators";
    /// MATCH.8: an artist joined into itself, or into one joined into another.
    pub const JOIN_ITSELF: &str = "An artist is joined into another artist.";
    /// MATCH.11 (b): a split asked by anyone but an administrator.
    pub const SPLIT: &str = "Splitting artists is for administrators";
    /// MATCH.12: a record's artist changed by anyone but an administrator, or its hand credit reset.
    pub const CHANGE: &str = "Changing a record's artists is for administrators";
    /// MATCH.11: a split into fewer than two artists.
    pub const SPLIT_PARTS: &str = "A credit is split into two artists or more.";
    /// MATCH.12: a record's artist changed into itself.
    pub const CHANGE_ITSELF: &str = "A record's artist is changed into another artist.";
    /// MATCH.11, MATCH.12: the record named is not credited to the artist.
    pub const NOT_CREDITED: &str = "That record isn't credited to this artist.";
    /// MATCH.11, MATCH.12 (the owner, 2026-12-02): a record not in the library isn't edited.
    pub const NOT_HELD: &str = "A record that isn't in your library can't be changed.";
    /// MATCH.11, MATCH.12: a record asked to follow that isn't credited the same way (never one credited by an id).
    pub const NOT_OFFERED: &str = "Only the records credited the same way can follow.";
}

/// MATCH.11 (the reading, 2026-11-21): a part with namesakes here is the administrator's pick, never the first of them.
pub fn pick_which(name: &str) -> String {
    format!("Pick which {name}.")
}

/// The longest name a lookup takes (ENT.12: `NAME_MOST`, as a label's).
pub const NAME_MOST: usize = 500;

/// One name the files pair with an artist's own id (T-NAMES-1): the name, and the files naming it so in each library, main libraries'
/// and own music's apart (an own copy's files speak only where no other copy names the artist).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct FilesName {
    pub name: String,
    #[serde(default)]
    pub main: Vec<(String, u32)>,
    #[serde(default)]
    pub own: Vec<(String, u32)>,
}

/// A service's kept answer for an artist's id (NAMES.14): its source, the name it gives (none: asked, none), and since when it has
/// answered a name without a break (a re-read of the same, or of another name, keeps it; an "asked, none" ends it).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Said {
    pub source: String,
    pub name: Option<String>,
    pub at: i64,
}

/// An artist's name as resolved: the name shown, with what it is by, and every name its sources give (its Sources: what the files
/// call it beside what each service does, nothing to do).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub shown: FactView<String>,
    pub sources: Vec<FactVersion<String>>,
}

/// The name an artist shows (NAMES.1): `hand` the name set by hand, `files` the names its files pair with its own id, `said` each
/// service's kept answer, `others` the names other artists here hold by their own id (their files' beside it, or a service's for
/// it). None where nothing names it (the store keeps the name it was made by).
pub fn resolve_name(hand: Option<&str>, files: &[FilesName], said: &[Said], others: &[String]) -> Option<Name> {
    let count = |libraries: &[(String, u32)]| libraries.iter().map(|(_, n)| *n).sum::<u32>();
    let lib_by = |libraries: &[(String, u32)]| libraries.iter().filter(|(_, n)| *n > 0).map(|(l, _)| format!("files@{l}")).collect::<Vec<_>>();
    let answered: Vec<&Said> = said.iter().filter(|s| s.name.as_deref().is_some_and(|n| !n.trim().is_empty())).collect();
    let agreeing = |name: &str| -> Vec<String> {
        let mut by: Vec<&Said> = answered.iter().copied().filter(|s| s.name.as_deref().is_some_and(|n| one_name(n, name))).collect();
        by.sort_by_key(|s| crate::facts::asked_at(&s.source));
        by.into_iter().map(|s| s.source.clone()).collect()
    };
    // OQ-NAMES-1 (a): a real clash, a service naming the id otherwise and another artist here holding the name by its own id.
    let clash = |name: &str| answered.iter().any(|s| s.name.as_deref().is_some_and(|n| !one_name(n, name))) && others.iter().any(|o| one_name(o, name));
    let kept: Vec<&FilesName> = files.iter().filter(|f| !clash(&f.name)).collect();
    // The most files, the lower spelling where as many (R6); a main library's files first, own music's where none speaks (T-NAMES-1).
    let most = |side: fn(&FilesName) -> &[(String, u32)]| kept.iter().copied().filter(|f| count(side(f)) > 0).max_by(|a, b| count(side(a)).cmp(&count(side(b))).then(b.name.cmp(&a.name)));
    let shown = if let Some(hand) = hand.map(str::trim).filter(|h| !h.is_empty()) {
        FactView { value: hand.to_string(), by: vec!["hand".to_string()], versions: Vec::new() }
    } else if let Some((f, side)) = most(|f| &f.main).map(|f| (f, &f.main)).or_else(|| most(|f| &f.own).map(|f| (f, &f.own))) {
        let mut by = lib_by(side);
        by.extend(agreeing(&f.name));
        FactView { value: f.name.clone(), by, versions: Vec::new() }
    } else {
        // OQ-NAMES-3 (a): the first to answer that still answers stays, whichever source it is.
        let first = answered.iter().min_by_key(|s| (s.at, crate::facts::asked_at(&s.source)))?;
        let name = first.name.clone().unwrap_or_default();
        FactView { by: agreeing(&name), value: name, versions: Vec::new() }
    };
    // Its Sources: every name a source gives, each with the sources that give it (spellings apart, as each is said).
    let mut sources: Vec<FactVersion<String>> = Vec::new();
    let mut add = |value: &str, by: Vec<String>| match sources.iter_mut().find(|s| s.value == value) {
        Some(s) => s.by.extend(by),
        None => sources.push(FactVersion { value: value.to_string(), by }),
    };
    if let Some(h) = hand.map(str::trim).filter(|h| !h.is_empty()) {
        add(h, vec!["hand".to_string()]);
    }
    for f in files {
        let mut by = lib_by(&f.main);
        by.extend(lib_by(&f.own));
        add(&f.name, by);
    }
    let mut services = answered.clone();
    services.sort_by_key(|s| crate::facts::asked_at(&s.source));
    for s in services {
        add(s.name.as_deref().unwrap_or_default(), vec![s.source.clone()]);
    }
    sources.sort_by(|a, b| a.value.cmp(&b.value));
    Some(Name { shown, sources })
}

/// A photo's credit, where its licence asks for one (Wikimedia Commons'): who made it, under which licence, and its page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(rename = "PhotoCredit"))]
#[cfg_attr(test, ts(export))]
pub struct Credit {
    pub author: String,
    pub licence: String,
    pub url: String,
}

/// A picture a source gave for an artist's id (PIC.1, AP01's candidates): its source, its file, when it first answered it, whether
/// that source still answers (its latest read gave a picture), and its credit. `unshown`: kept and never shown (T-DC3-20: a row
/// namesakes shared at the upgrade, on each of them, until the artist's own read answers it).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Candidate {
    pub source: String,
    pub file: String,
    pub at: i64,
    pub answering: bool,
    #[serde(default)]
    pub credit: Option<Credit>,
    #[serde(default)]
    pub unshown: bool,
}

/// The server's one picture field of an artist (PIC.1): its address (versioned: `v` changes whenever what shows changes), its
/// source and credit; or the stand-in, which has no address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(rename = "ArtistPicture"))]
#[cfg_attr(test, ts(export))]
pub struct Picture {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub credit: Option<Credit>,
    pub stand_in: bool,
}

impl Picture {
    /// The stand-in: no address, so nothing to fail.
    pub fn stand_in() -> Self {
        Self { url: None, source: None, credit: None, stand_in: true }
    }
}

/// The picture an artist (`ar-<n>`) shows (PIC.1): `pick` the hand's (AP01), `candidates` each source's.
pub fn picture_of(artist: &str, pick: Option<&Candidate>, candidates: &[Candidate]) -> Picture {
    let shown = pick.or_else(|| candidates.iter().filter(|c| c.answering && !c.unshown).min_by(|a, b| a.at.cmp(&b.at).then(a.source.cmp(&b.source)).then(a.file.cmp(&b.file))));
    match shown {
        Some(c) => Picture { url: Some(format!("/api/artists/{artist}/photo?v={}", version(c))), source: Some(c.source.clone()), credit: c.credit.clone(), stand_in: false },
        None => Picture::stand_in(),
    }
}

/// What a picture's address is versioned by (PIC.5): its source and its file, so another picture is another address and the same one
/// keeps its own (FNV-1a, 64 bits, as hex).
fn version(c: &Candidate) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in c.source.bytes().chain([0]).chain(c.file.bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

impl Picture {
    /// The version its address carries (`v`); none for the stand-in.
    pub fn version(&self) -> Option<&str> {
        self.url.as_deref().and_then(|u| u.rsplit_once("?v=")).map(|(_, v)| v)
    }
}

/// A source's answer, as a read lands it (PIC.4): every candidate is kept, none ever replaced. `answer`: the picture it gave (its
/// file, its credit), none: asked, none. The source's candidates still answer only while it gives a picture (any: a different one
/// keeps the first answering, so it stays shown); a picture it gives that is not among its candidates is kept beside them, first
/// answering at `at`; one it gave before keeps its first `at`, but one kept unshown (T-DC3-20) shows from now, read by the artist's
/// own reference.
pub fn landed(candidates: &[Candidate], source: &str, answer: Option<(&str, Option<&Credit>)>, at: i64) -> Vec<Candidate> {
    landed_from(candidates, source, &answer.into_iter().collect::<Vec<_>>(), at)
}

/// The cache an artist's photo is answered with (PIC.5): the address of what shows now, versioned, is that picture for good; any
/// other (unversioned, or a version no longer shown) is asked again each time, so a changed picture is never a day stale.
pub const PHOTO_KEPT: &str = "private, max-age=31536000, immutable";
pub const PHOTO_FRESH: &str = "private, no-cache";

/// The cache for an ask of `asked` (its `v`, none unversioned) while `shown` shows.
pub fn photo_cache(asked: Option<&str>, shown: &Picture) -> &'static str {
    match (asked, shown.version()) {
        (Some(asked), Some(v)) if asked == v => PHOTO_KEPT,
        _ => PHOTO_FRESH,
    }
}

/// What an artist holds that a picture read may ask by (PIC.3): its name, its MusicBrainz and Discogs ids, and whether another
/// artist here holds its name (C55's namesakes).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct PhotoOf {
    pub name: String,
    #[serde(default)]
    pub mbid: Option<String>,
    #[serde(default)]
    pub discogs: Option<String>,
    #[serde(default)]
    pub namesake: bool,
}

/// How a source is asked for an artist's picture: by a MusicBrainz id, a Discogs id, or a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    Mbid(String),
    Discogs(String),
    Name(String),
}

/// What a picture read asks of each source (PIC.3, X8); none: that source is not asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoAsks {
    pub theaudiodb: Option<By>,
    pub commons: Option<By>,
    pub discogs: Option<By>,
}

/// What a read of `of`'s picture asks (PIC.3): TheAudioDB by the MusicBrainz id, else by the name; Wikimedia Commons through the
/// MusicBrainz id's Wikidata item, else through MusicBrainz's one sure match for the name; Discogs by its held id, else through the
/// MusicBrainz id's link, never by a name. A name another artist here holds is never asked by (X8): an artist of a shared name with
/// no id is asked nothing, and shows the stand-in until a reference finds one.
pub fn photo_asks(of: &PhotoOf) -> PhotoAsks {
    let held = |id: &Option<String>| id.as_deref().map(str::trim).filter(|i| !i.is_empty()).map(str::to_string);
    let mbid = held(&of.mbid).map(By::Mbid);
    let name = Some(of.name.trim()).filter(|n| !of.namesake && !n.is_empty()).map(|n| By::Name(n.to_string()));
    PhotoAsks { theaudiodb: mbid.clone().or_else(|| name.clone()), commons: mbid.clone().or(name), discogs: held(&of.discogs).map(By::Discogs).or(mbid) }
}

/// What a read of an artist's picture asks for every id it holds (MATCH.8 (f), T-DC3-35: after a join each read keyed by one id reads
/// every id held, so photo candidates come from both): `of`'s own asks first (`photo_asks`), then, for each further MusicBrainz id it
/// holds (`more`), TheAudioDB and Commons by it and Discogs through its link where the artist holds no Discogs id of its own, and for
/// each further Discogs id, Discogs by it. Never a name asked twice; an id `of` already asks by is not asked again.
pub fn photo_asks_all(of: &PhotoOf, more: &[By]) -> Vec<PhotoAsks> {
    let held = |id: &Option<String>| id.as_deref().map(str::trim).filter(|i| !i.is_empty()).map(str::to_string);
    let trimmed = |b: &By| match b {
        By::Mbid(m) => Some(By::Mbid(m.trim().to_string())).filter(|_| !m.trim().is_empty()),
        By::Discogs(d) => Some(By::Discogs(d.trim().to_string())).filter(|_| !d.trim().is_empty()),
        By::Name(_) => None,
    };
    let more: Vec<By> = more.iter().filter_map(trimmed).collect();
    let holds_discogs = held(&of.discogs).is_some() || more.iter().any(|b| matches!(b, By::Discogs(_)));
    let mut asked: Vec<By> = [held(&of.mbid).map(By::Mbid), held(&of.discogs).map(By::Discogs)].into_iter().flatten().collect();
    let mut out = vec![photo_asks(of)];
    for by in more {
        if asked.contains(&by) {
            continue;
        }
        asked.push(by.clone());
        out.push(match &by {
            By::Mbid(_) => PhotoAsks { theaudiodb: Some(by.clone()), commons: Some(by.clone()), discogs: (!holds_discogs).then(|| by.clone()) },
            _ => PhotoAsks { theaudiodb: None, commons: None, discogs: Some(by.clone()) },
        });
    }
    out
}

/// A source's answers for every id a read asked it by, landed together (MATCH.8 (f)): `given` the pictures it gave (none: asked,
/// none, for every id). As `landed`, its candidates still answer while any id's answer gives a picture, and each picture given that is
/// not among them is kept beside them, first answering at `at`.
pub fn landed_from(candidates: &[Candidate], source: &str, given: &[(&str, Option<&Credit>)], at: i64) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = candidates.iter().map(|c| if c.source == source { Candidate { answering: !given.is_empty(), ..c.clone() } } else { c.clone() }).collect();
    for (file, credit) in given {
        match out.iter_mut().find(|c| c.source == source && c.file == *file) {
            Some(c) if c.unshown => {
                c.unshown = false;
                c.at = at;
            }
            Some(_) => {}
            None => out.push(Candidate { source: source.to_string(), file: (*file).to_string(), at, answering: true, credit: credit.cloned(), unshown: false }),
        }
    }
    out
}

/// What may be asked of an artist (NAMES.6, NAMES.7; ENT.6's other rows are DC3a.2's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Rename,
    /// Its hand name let go, the rule speaking again.
    Reset,
    /// Joined into another artist (MATCH.8).
    Join,
    /// A joint credit split into its artists by hand (MATCH.11).
    Split,
    /// A record's artist changed by hand, or the record's hand credit reset (MATCH.12).
    Change,
}

/// `decide()` for an artist (NAMES.7, OQ-NAMES-4 (a); MATCH.8 (b)): renaming, resetting and joining are an administrator's, any
/// artist, wherever its records lie; refused before anything is read or kept, in each action's words. `hand`: whether a name is set
/// by hand (Reset's state).
pub fn decide(v: &Viewer, action: Action, hand: bool) -> Decision {
    if v.scope != Scope::Full || !v.role.administers() {
        return Decision::Deny(Why::Right(match action {
            Action::Join => said::JOIN,
            Action::Split => said::SPLIT,
            Action::Change => said::CHANGE,
            Action::Rename | Action::Reset => said::RENAME,
        }));
    }
    match action {
        Action::Reset if !hand => Decision::Deny(Why::State(said::NO_HAND)),
        Action::Rename | Action::Reset | Action::Join | Action::Split | Action::Change => Decision::Allow,
    }
}

/// An artist's title as its page heads it (ENT.1, C55; the owner's rule of 2026-11-06): its name, numbered where a namesake exists.
pub fn titled(name: &str, number: Option<i64>, namesakes: bool) -> String {
    match number.filter(|_| namesakes) {
        Some(n) => format!("{name} ({n})"),
        None => name.to_string(),
    }
}

/// An artist's state by name (ENT.4, 0104's machines).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ArtistIs {
    Known,
    Forgotten,
    Merged,
}

/// An artist's state as said (ENT.4, ENT.13): what it is, its words, since when (a forgotten one's), and the one it was joined into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct ArtistShown {
    pub is: ArtistIs,
    pub words: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub into: Option<String>,
}

/// An artist's properties (ENT.1): its name as a fact with what it is by, every name its sources give (its Sources), its number
/// among the artists of its name and whether a namesake is here (C55), its title as its page heads it, its one picture, its relations
/// (REL). Its references and sections are later runs'.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct ArtistProperties {
    pub name: FactView<String>,
    pub sources: Vec<FactVersion<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub number: Option<i64>,
    pub namesakes: bool,
    pub title: String,
    pub picture: Picture,
    /// Its relations (SCENARIOS-DC3 REL.2, REL.3, REL.6): its groups, its members and its performance names, each a fact with the
    /// sources it is by, resolved to an artist here where one is it (`relations::shown`). Names only.
    pub relations: Vec<FactView<crate::relations::RelatedArtist>>,
}

/// One answer for an artist (ENT.1, DOMAIN-CORE §6): read at the change log's rev, keyed by its epoch, its properties (none for one
/// forgotten or joined into another), its state, the actions this viewer may take from `decide()`, its sections and links.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct ArtistEntity {
    pub class: String,
    pub id: String,
    pub rev: i64,
    pub epoch: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub properties: Option<ArtistProperties>,
    pub state: ArtistShown,
    pub actions: Vec<crate::view::ActionView>,
    pub sections: Vec<crate::when::Section>,
    pub links: Vec<crate::view::Link>,
}

/// What an artist's answer is worked out from (the store reads it once).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtistFacts {
    Known {
        /// Its number for life (`ar-<n>`).
        id: i64,
        name: Name,
        number: Option<i64>,
        namesakes: bool,
        picture: Picture,
        /// A name of the hand's is set (Reset's state).
        hand: bool,
        /// Its records here, its own (ENT.13), and the rows of its lists kept.
        own: usize,
        listed: usize,
        /// Its relations as its view shows them (`relations::shown`).
        relations: Vec<FactView<crate::relations::RelatedArtist>>,
    },
    Forgotten {
        id: i64,
        since: i64,
    },
    Merged {
        id: i64,
        into: i64,
    },
}

/// The artist's answer for `viewer` (ENT.1), at `rev`, keyed by `epoch`.
pub fn entity(facts: ArtistFacts, viewer: &Viewer, rev: i64, epoch: String) -> ArtistEntity {
    let id_of = |n: i64| format!("ar-{n}");
    let (id, properties, state, actions) = match facts {
        ArtistFacts::Known { id, name, number, namesakes, picture, hand, own, listed, relations } => {
            let words = cratarr_rules::names::nothing_by(&name.shown.value, own, listed).unwrap_or_default();
            let title = titled(&name.shown.value, number, namesakes);
            let mut actions = Vec::new();
            let href = format!("/api/artists/{}/name", id_of(id));
            for (action, entry, title, method) in [(Action::Rename, "rename", "Rename", crate::view::Method::Put), (Action::Reset, "reset", "Reset name", crate::view::Method::Delete)] {
                if decide(viewer, action, hand) == Decision::Allow {
                    actions.push(crate::view::ActionView {
                        name: entry.into(),
                        title: title.into(),
                        icon: "edit".into(),
                        group: crate::view::Group::Change,
                        section: crate::when::Section::Go,
                        method,
                        href: href.clone(),
                        fields: None,
                        confirm: None,
                        away: false,
                    });
                }
            }
            let properties = ArtistProperties { name: name.shown, sources: name.sources, number, namesakes, title, picture, relations };
            (id, Some(properties), ArtistShown { is: ArtistIs::Known, words, at: None, into: None }, actions)
        }
        ArtistFacts::Forgotten { id, since } => (id, None, ArtistShown { is: ArtistIs::Forgotten, words: said::GONE.into(), at: Some(since), into: None }, Vec::new()),
        ArtistFacts::Merged { id, into } => (id, None, ArtistShown { is: ArtistIs::Merged, words: String::new(), at: None, into: Some(id_of(into)) }, Vec::new()),
    };
    ArtistEntity { class: "artist".into(), id: id_of(id), rev, epoch, properties, state, actions, sections: Vec::new(), links: Vec::new() }
}

#[cfg(test)]
mod tests;
