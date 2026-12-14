//! A label as one entity (SCENARIOS-DC3 LBL): its title among namesakes, its one picture, its state, and what a viewer may do with
//! it. Pure: the store hands it what it keeps.
//!
//! - **Its title** ([`titled`], LBL.5, OQ-DC3-3 (a)): its name; its number shows only where a view shows two of the name, never on a
//!   label alone.
//! - **Its picture** ([`picture_of`], LBL.1, T-DC3-18): the first four covers of its records in the viewer's set, had first; one
//!   cover where fewer; none, the stand-in. The server's, never the page's.
//! - **Its sheet** ([`decide`], LBL.2, OQ-DC3-2 (b)): the artist sheet's rows that need no new store, a heart, and Go to where it is
//!   opened from elsewhere; each where `decide()` allows it, the policy table's `labels` rows its spec.
//! - **What a label comes to** (the owner's rule, 2026-11-22 18:17: each decision one pure function, its shared cases
//!   `tests/vectors/label-rules.json`; the store, the jobs and the handlers read, call it and write): the label a source's read ties
//!   ([`tie`], RLB.1-.3), what a label's job knows before it asks ([`known`], A17.1-.2), whether a source's list is read at an open
//!   ([`due`], RLB.4), an id found against the one held ([`found`], A17.3), whether a label is forgotten ([`forgotten`], LBL.9), a
//!   bare key's next number ([`next_number`], LBL.5), search's Labels ([`wanted`], [`search_rows`], [`listed_rows`], LBL.3), a
//!   record's Go to by reference ([`go_by_reference`], LBL.4), and what its labels are by ([`labels_by`], RLB.3 (a)).

use serde::{Deserialize, Serialize};

use crate::can::{Decision, Scope, Viewer, Why};
use crate::view::{ActionView, Fields, Link, Method, What};
use crate::when::Section;

/// The words a label's answers and refusals say, in one place.
pub mod said {
    /// LBL.6: a heart asked by no account (a reading key is refused by the key's own words, `can::said::KEY`).
    pub const HEART: &str = "Hearts are kept for a signed-in account";
    /// LBL.2: a queue's change asked by a reading key.
    pub const QUEUE: &str = "This key only reads.";
    /// LBL.4: Go to on the label's own page.
    pub const HERE: &str = "This is the label's page";
    /// LBL.9, a forgotten label's tombstone, in the record tombstone's words.
    pub const GONE: &str = "That label is gone";
    /// LBL.7: Out everywhere or Take back asked by a key, or by no account.
    pub const OUT: &str = "What is left out everywhere is kept for a signed-in account";
    /// LBL.7's Never: a label with no id yet (a Listed one) put out.
    pub const NO_ID: &str = "A label is put out by its id: open it first";
    /// MATCH.8 (e): a join asked by one who isn't an administrator.
    pub const JOIN: &str = "Joining labels is for administrators";
    /// MATCH.8 (e): a label joined into itself, or into one joined already.
    pub const JOIN_ITSELF: &str = "A label is joined into another label.";
    /// UPG.10: a word looked up that is no label's name (empty, or longer than a name is: `artist::NAME_MOST`).
    pub const NAME_LENGTH: &str = "A label's name is 1 to 500 characters.";
}

/// What may be asked of a label (LBL.2; Out everywhere and Take back with LBL.7, its join with MATCH.8 (e); Start radio with
/// `Within::Label`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Play,
    Shuffle,
    AddToQueue,
    /// A radio inside the label's records in the viewer's set (`Within::Label`, L6), as a record's Start radio.
    StartRadio,
    AddToPlaylist,
    Share,
    WebSearch,
    /// Go to the label's page, where its sheet is opened from elsewhere.
    GoTo,
    Favourite,
    /// Put out everywhere for the viewer's account (LBL.7).
    Out,
    /// Taken back off its everywhere list (LBL.7).
    TakeBack,
    /// Joined into another label by hand (MATCH.8 (e)).
    Join,
}

/// `decide()` for a label (LBL.2, OQ-DC3-2 (b)), the policy table's `labels` rows its spec: Play, Share and Web search for anyone a
/// track plays for; Shuffle, Add to queue and Start radio (`Within::Label`) for all but the reading key, as a record's; Add to playlist
/// for "Change playlists" and Favourite as one's own mark, each asked of `can::subjects` as a track's are, so a key that controls acts
/// as its user (the ruling (C), 2026-11-25) and a refusal says the right's one words; Out everywhere and Take back for an account, its
/// own, a control key acting as its account (LBL.7, ruling (C)), never the reading key; a join an administrator's (MATCH.8 (e)); Go to
/// only where the sheet is opened from another place than the label's own page (`elsewhere`).
pub fn decide(v: &Viewer, action: Action, elsewhere: bool) -> Decision {
    match action {
        Action::Play | Action::Share | Action::WebSearch => Decision::Allow,
        Action::GoTo if elsewhere => Decision::Allow,
        Action::GoTo => Decision::Deny(Why::State(said::HERE)),
        Action::Shuffle | Action::AddToQueue | Action::StartRadio if v.scope == Scope::Read => Decision::Deny(Why::Right(said::QUEUE)),
        Action::Shuffle | Action::AddToQueue | Action::StartRadio => Decision::Allow,
        Action::AddToPlaylist => crate::can::subjects::changes_playlists(v),
        Action::Favourite => crate::can::subjects::marks(v),
        // Ruling (C): a control key acts as its account; a reading key keeps no list.
        Action::Out | Action::TakeBack if v.scope == Scope::Read => Decision::Deny(Why::Right(said::OUT)),
        Action::Out | Action::TakeBack => Decision::Allow,
        Action::Join if v.scope != Scope::Full || !v.role.administers() => Decision::Deny(Why::Right(said::JOIN)),
        Action::Join => Decision::Allow,
    }
}

/// A label's title as a view heads it (LBL.5): its name, numbered only where the view shows two of the name.
pub fn titled(name: &str, number: Option<i64>, namesakes: bool) -> String {
    crate::artist::titled(name, number, namesakes)
}

/// A label's one picture (LBL.1, T-DC3-18): up to four covers (a mosaic where four), or the stand-in where none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(rename = "LabelPicture"))]
#[cfg_attr(test, ts(export))]
pub struct Picture {
    pub covers: Vec<String>,
    pub stand_in: bool,
}

/// The picture of a label whose records' covers are `covers` in the viewer's set, had first (LBL.1, T-DC3-18): the first four, a
/// mosaic, where it has four; one where fewer; none, the stand-in.
pub fn picture_of(covers: &[String]) -> Picture {
    let shown = match covers.len() {
        0 => return Picture { covers: Vec::new(), stand_in: true },
        1..=3 => &covers[..1],
        _ => &covers[..4],
    };
    Picture { covers: shown.to_vec(), stand_in: false }
}

/// The header's line (LBL.1, SB4's words): the records in the viewer's library, the whole number; none where none.
pub fn line(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 record in your library".to_string()),
        n => Some(format!("{n} records in your library")),
    }
}

/// A label's reference's address at its source (LBL.1, as a record's Sources): Discogs' and MusicBrainz's label pages; an account's
/// own page as it is.
pub fn address(source: &str, kind: &str, value: &str) -> String {
    match (source, kind) {
        ("discogs", "label") => format!("https://www.discogs.com/label/{value}"),
        ("musicbrainz", "label") => format!("https://musicbrainz.org/label/{value}"),
        _ => value.to_string(),
    }
}

/// A label's reference as its page lists it (LBL.1, A17.3): its source, kind and value, its address there, what it is known by
/// (`by`: how it was kept, or the source whose answer names it), and whether it differs from the one kept (none chosen until a
/// hand picks).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(rename = "LabelReference"))]
#[cfg_attr(test, ts(export))]
pub struct Reference {
    pub source: String,
    pub kind: String,
    pub value: String,
    pub address: String,
    pub by: String,
    pub differs: bool,
}

/// A label's state by name (LBL.9; a join's `merged` comes with MATCH.8 (e)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[serde(rename_all = "snake_case")]
pub enum LabelIs {
    Known,
    Forgotten,
    Merged,
}

/// A label's state as said: what it is, its words, since when (a forgotten one's), and the one it was joined into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct LabelShown {
    pub is: LabelIs,
    pub words: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub into: Option<String>,
}

/// A label's properties (LBL.1): its name (its birth name: labels aren't renamed in 0.18), its number among the labels of its bare
/// name and whether a namesake is here (LBL.5), its title, its references (A17.3's differing one among them), its one picture, how
/// many of its records are in the viewer's library and the header's line, and the viewer's own heart (LBL.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct LabelProperties {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub number: Option<i64>,
    pub namesakes: bool,
    pub title: String,
    pub references: Vec<Reference>,
    pub picture: Picture,
    pub count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub line: Option<String>,
    pub favorite: bool,
}

/// The actions a viewer may take on a label (LBL.2, ENT.6's sheet), each where `decide()` allows it, with its address on the server:
/// Play, Shuffle, Add to queue and Add to playlist read the label's page (its records in the viewer's set, which the page queues, as a
/// record's Play reads its view); Start radio is the radio's, within the label (`Within::Label`, L6); Favourite sets the viewer's
/// heart; Out everywhere puts it on the viewer's everywhere list, Take back (where it is `out` already) takes it off, by its id (LBL.7,
/// LBL.8). `label` its id (`la-<n>`), `elsewhere` whether its sheet is opened from another place than its own page, `favorite` the
/// viewer's heart, `out` whether it is on the viewer's list.
pub fn actions(v: &Viewer, label: &str, elsewhere: bool, favorite: bool, out: bool) -> Vec<ActionView> {
    let page = format!("/api/labels/{label}");
    let listed = format!("/api/me/excluded-labels/{label}");
    let radio = Fields { what: Some(What { kind: "label".into(), source: "cratarr".into(), id: label.to_string() }), ..Fields::default() };
    let none = Fields::default;
    let mut rows = vec![
        (Action::Play, "play", Section::Play, Method::Get, page.clone(), none()),
        (Action::Shuffle, "shuffle", Section::Play, Method::Get, page.clone(), none()),
        (Action::AddToQueue, "add_to_queue", Section::Play, Method::Get, page.clone(), none()),
        (Action::StartRadio, "start_radio", Section::Play, Method::Post, "/api/radio/next".to_string(), radio),
        (Action::AddToPlaylist, "add_to_playlist", Section::Go, Method::Get, page.clone(), none()),
        (Action::Favourite, "favourite", Section::Go, Method::Post, format!("{page}/favorite?on={}", !favorite), none()),
    ];
    rows.push(if out { (Action::TakeBack, "take_back", Section::Go, Method::Delete, listed, none()) } else { (Action::Out, "out_everywhere", Section::Go, Method::Put, listed, none()) });
    rows.into_iter()
        .filter(|(action, ..)| decide(v, *action, elsewhere) == Decision::Allow)
        .map(|(_, name, section, method, href, fields)| {
            let e = crate::words::entry(name);
            let fields = (fields != Fields::default()).then_some(fields);
            ActionView { name: name.into(), title: e.title.into(), icon: e.icon.into(), group: e.group, section, method, href, fields, confirm: None, away: false }
        })
        .collect()
}

/// A label's two sections (LBL.1): "In your library" and "Not in your library", each the one record list (LISTS, DEL.5) at the label's
/// place in the lists' table (`label`, kind `record`: its filter, orders and views, shared/lists.json), its rows in the record row's
/// shape (`id`, `title`, `credit`, `type`, `year`, `cover`) with the label's own catalogue number.
pub const SECTIONS: [(&str, &str); 2] = [("had", "In your library"), ("not_had", "Not in your library")];

/// The place of the lists' table a label's sections are (rules `lists.rs`' `label`, kind `record`).
pub const LIST_PLACE: (&str, &str) = ("label", "record");

/// Where a label's sheet goes (LBL.2, LBL.4), as a record's links: Go to its page (where opened from elsewhere), Share, Web search.
pub fn links(v: &Viewer, label: &str, name: &str, elsewhere: bool) -> Vec<Link> {
    let link = |entry: &str, fill: &str, href: String| {
        let e = crate::words::entry(entry);
        Link { name: entry.to_string(), title: crate::words::titled(entry, fill), icon: e.icon.to_string(), group: e.group, section: Section::Go, href, away: e.away, edition: None, tracks: None }
    };
    let mut out = Vec::new();
    if decide(v, Action::GoTo, elsewhere) == Decision::Allow {
        out.push(link("go_label", name, format!("label:{label}")));
    }
    out.push(link("share", "", format!("label:{label}")));
    let words = format!("{name} label");
    let q: String = words.bytes().map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else if b == b' ' { "+".into() } else { format!("%{b:02X}") }).collect();
    out.push(link("web_search", "", format!("https://duckduckgo.com/?q={q}")));
    out
}

// ---- What a label comes to (the owner's rule, 2026-11-22 18:17): one pure function a decision, over what the store reads.

/// Discogs' "Not On Label" (self-released, "Not On Label (Self-released)"): no label (L12), as the house's Discogs facts name it.
pub fn not_on_label(name: &str) -> bool {
    name.trim().to_lowercase().starts_with("not on label")
}

/// No label at all (L12): Discogs' "Not On Label", or MusicBrainz's "[no label]".
pub fn no_label(name: &str) -> bool {
    not_on_label(name) || name.trim().to_lowercase() == "[no label]"
}

/// A label a source's read names, as the store finds it before it ties (RLB.1-.3): its name (Discogs' namesake mark off), whether
/// Discogs marks it a namesake's, the label here holding its reference, and the labels of its bare name (two at most: X8 needs one
/// alone), each with whether it holds a reference of that source already.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadNamed {
    pub name: String,
    pub namesake: bool,
    pub holder: Option<i64>,
    pub of_name: Vec<(i64, bool)>,
}

/// What a label a read names comes to (RLB.1-.3, T-DC3-27).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tie {
    /// No label: no name, "Not On Label" or "[no label]" (L12).
    None,
    /// The label holding its reference.
    Holder(i64),
    /// The one label of its bare name, holding none of that source's references (PB3, X8).
    Joins(i64),
    /// A label made now by its reference (numbered, LBL.5).
    Made,
}

/// RLB.1-.3 (L4, L12, X8, PB3): a read's label by its reference alone: the label holding it; else, unless Discogs marks it a namesake's,
/// the one label of its bare name holding none of that source's; else one made by it. "Not On Label" and "[no label]" none.
pub fn tie(n: &ReadNamed) -> Tie {
    let name = n.name.trim();
    if name.is_empty() || no_label(name) {
        return Tie::None;
    }
    if let Some(holder) = n.holder {
        return Tie::Holder(holder);
    }
    match n.of_name[..] {
        [(one, false)] if !n.namesake => Tie::Joins(one),
        _ => Tie::Made,
    }
}

/// What a label's job knows of it before it asks anything (RLB.4; A1.7; X8, T-LK-10): the Discogs id the house's own facts give its
/// bare name alone, and whether a source may be searched by its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    pub facts: Option<u64>,
    pub searchable: bool,
}

impl Default for Known {
    /// A page's own reads (the tests'): nothing known besides, its name searchable.
    fn default() -> Self {
        Known { facts: None, searchable: true }
    }
}

/// A1.7 with the reading of A17.2 (2026-11-22): `shared`, another label here has its bare name; `ids`, the Discogs ids
/// the house's facts give that bare name unmarked, each once; `marked`, whether a fact marks it a namesake's ("Source (2)"). The facts'
/// id where they give one alone and no other label has the name; searchable where neither another label nor a mark says the name is
/// shared, and it is no "Not On Label".
pub fn known(name: &str, shared: bool, ids: &[u64], marked: bool) -> Known {
    let facts = match ids {
        [one] if !shared => Some(*one),
        _ => None,
    };
    Known { facts, searchable: !shared && !marked && !not_on_label(name) }
}

/// How long a source's list of a label is kept fresh (C56): not read again at an open within it, let go of after it.
pub const LIST_FRESH: i64 = 30 * 86_400;
/// How long a failed read of a label's list holds the next back (Z8).
pub const READ_RETRY: i64 = 15 * 60;

/// Where one source's list of a label stands at an open (RLB.4): whether the source is on, when its list was read (none: never, or let
/// go of), whether it reads on ("More"), when its last read failed, and whether one is being read now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListAt {
    pub on: bool,
    pub read_at: Option<i64>,
    pub reads_on: bool,
    pub failed_at: Option<i64>,
    pub reading: bool,
}

/// RLB.4 (OQ-LK-5 (a), T-LK-8, Z8): whether a source's list is read at an open at `now`: one switched on whose list was not read within
/// `LIST_FRESH`, or, for "More" (`more`), the next hundred where it reads on; never one being read or failed within `READ_RETRY`.
pub fn due(l: &ListAt, more: bool, now: i64) -> bool {
    if !l.on || l.reading || l.failed_at.is_some_and(|at| now - at <= READ_RETRY) {
        return false;
    }
    match l.read_at.filter(|at| now - at <= LIST_FRESH) {
        None => true,
        Some(_) => more && l.reads_on,
    }
}

/// What a label keeps of an id a source's answer names for it at a source (A17.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Found {
    /// Kept as its id there (none held, or the one held).
    Keep,
    /// The label holds another there: that one stays and is read by; this one is kept beside it as what `by` says, never chosen.
    Differs { by: String },
}

/// A17.3 (T-DC3-13): `held` the label's id at `source` now, `found` the one the answer names, `how` the way it was found (`link`: by
/// MusicBrainz's link; else that source's own search). Never a held id replaced by a later read.
pub fn found(held: Option<&str>, found: &str, source: &str, how: &str) -> Found {
    match held {
        Some(h) if h != found => Found::Differs { by: if how == "link" { "musicbrainz".to_string() } else { source.to_string() } },
        _ => Found::Keep,
    }
}

/// How long a label is left with nothing before it is forgotten (LBL.9), from when it was made or its last tie went: an open or a
/// build may be about to tie one just made.
pub const LABEL_GRACE: i64 = 86_400;

/// LBL.9 (T-DC3-33): whether a label is forgotten at `now`: no record tied to it, nothing the user data or a store names it by its id
/// (`protected`), a day after it was made (`born`) or its last tie went (`bare_since`). The references it holds keep nothing.
pub fn forgotten(born: i64, bare_since: Option<i64>, tied: bool, protected: bool, now: i64) -> bool {
    !tied && !protected && born.max(bare_since.unwrap_or(0)) <= now - LABEL_GRACE
}

/// LBL.5 (T-DC3-30): the number a new label of a bare key is given: the next after any its key ever gave (`given`) or holds now
/// (`held`), so none is given twice.
pub fn next_number(given: Option<i64>, held: Option<i64>) -> i64 {
    given.unwrap_or(0).max(held.unwrap_or(0)) + 1
}

/// LBL.3: whether search's query finds a label's name: its words do (`words`, search's own matcher), or the query's bare name is the
/// label's ("warp records" finds Warp).
pub fn wanted(name: &str, query: &str, words: bool) -> bool {
    words || crate::identity::label_named_by(name, query)
}

/// A label as search reads it (LBL.3): its id, name, bare key and number, how many records are tied to it and how many of those are in
/// the viewer's set (held there, or not had at all), and whether the query finds it (`wanted`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InSet {
    pub id: i64,
    pub name: String,
    pub key: String,
    pub number: Option<i64>,
    pub tied: usize,
    pub in_set: usize,
    pub wanted: bool,
}

/// A row of search's Labels: what it opens, its title and its line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub subject: String,
    pub title: String,
    pub sub: String,
}

/// LBL.3 (OQ-DC3-3 (a), T-DC3-11; LBL.5): search's Labels of the labels here: those the query finds with something in the viewer's set
/// or nothing tied at all, each opening its page, "(n)" where two shown share a bare key, its line its records in the set; each with
/// its place among `labels`, in their order.
pub fn search_rows(labels: &[InSet]) -> Vec<(usize, Row)> {
    let shown: Vec<(usize, &InSet)> = labels.iter().enumerate().filter(|(_, l)| l.wanted && (l.tied == 0 || l.in_set > 0)).collect();
    shown
        .iter()
        .map(|&(i, l)| {
            let shared = shown.iter().filter(|(_, o)| o.key == l.key).count() > 1;
            let title = match l.number.filter(|_| shared) {
                Some(n) => format!("{} ({n})", l.name),
                None => l.name.clone(),
            };
            let sub = match l.in_set {
                1 => "1 album".to_string(),
                n => format!("{n} albums"),
            };
            (i, Row { subject: format!("label:la-{}", l.id), title, sub })
        })
        .collect()
}

/// A label the house's kept facts name by a reference, as search reads it (LBL.3's Listed labels): its source and id there, its name,
/// whether a label here holds that reference, and whether the record whose facts name it is in the viewer's set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub source: String,
    pub id: String,
    pub name: String,
    pub held: bool,
    pub in_set: bool,
}

/// LBL.3's Listed labels, after the labels here: each reference the query finds that no label holds, of a record in the set, once,
/// opened by its reference (`label-open:<source>/<id>`). Nothing is made.
pub fn listed_rows(listed: &[Listed]) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for l in listed.iter().filter(|l| !l.held && l.in_set) {
        let subject = format!("label-open:{}/{}", l.source, l.id);
        if out.iter().any(|r| r.subject == subject) {
            continue;
        }
        out.push(Row { subject, title: l.name.clone(), sub: String::new() });
    }
    out
}

/// A label a record's kept facts name (LBL.4): its source and id there, its name, and the label here holding that reference.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactLabel {
    pub source: String,
    pub id: String,
    pub name: String,
    pub holder: Option<i64>,
}

/// LBL.4 (L12): the labels a record's kept facts name that its "Go to" opens by reference: none a label tied to the record holds or
/// shares a bare name with (`tied`: each tied label's id and name), one per bare name, Discogs' "Not On Label" none; each (source, id,
/// name), in the facts' order.
pub fn go_by_reference(facts: &[FactLabel], tied: &[(i64, String)]) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    for f in facts {
        if f.source == "discogs" && f.name.to_lowercase().starts_with("not on label") {
            continue;
        }
        let tied_one = f.holder.is_some_and(|h| tied.iter().any(|(t, _)| *t == h)) || tied.iter().any(|(_, n)| crate::identity::same_label(n, &f.name));
        if tied_one || out.iter().any(|(_, _, n)| crate::identity::same_label(n, &f.name)) {
            continue;
        }
        out.push((f.source.clone(), f.id.clone(), f.name.clone()));
    }
    out
}

/// RLB.3 (a): what a record's labels are by: each tie's ways (`files`, `listing`, the sources whose answers its open's job read, a tie
/// two answers name keeping both comma-joined), once each, in order.
pub fn labels_by(hows: &[String]) -> Vec<String> {
    let mut by: Vec<String> = hows.iter().flat_map(|how| how.split(',').map(str::to_string)).collect();
    by.sort();
    by.dedup();
    by
}

/// Where a label stands, as the store says it for a put out, a join and their Undo: known, joined into another (`into`), or no label
/// here (forgotten, or an id never given).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stands {
    Known,
    Merged { into: i64 },
    Gone,
}

/// LBL.7 (T-DC3-23; its Never: "a label's Out matched by a name", "a Listed label (no id yet)"): the label an Out everywhere keeps,
/// asked by `asked` (a page's or a chip's `la-<n>`) where it `stands`: a known label itself, a joined one the label it went into; a
/// name, a Listed label's reference or a label gone is refused in words.
pub fn put_out(asked: &str, stands: Stands) -> Result<i64, &'static str> {
    let Some(id) = asked.trim().strip_prefix("la-").and_then(|n| n.parse::<i64>().ok().filter(|n| *n > 0)) else { return Err(said::NO_ID) };
    match stands {
        Stands::Known => Ok(id),
        Stands::Merged { into } => Ok(into),
        Stands::Gone => Err(said::GONE),
    }
}

/// What one account keeps of one label (LBL.6, LBL.7): its heart's stamp (none: not hearted) and its Out entry's (none: not out).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub heart: Option<i64>,
    pub out: Option<i64>,
}

/// MATCH.8 (e), LBL.8 (c) (0087, NAMES.17 (c)'s way): what an account keeps of the label a join leaves, of what it kept of the label
/// joined (`from`) and of the one it went into (`into`): a heart where either was hearted, its stamp the later; an Out entry where
/// either was out, the one it went into keeping its own, else the joined one's moving with its time.
pub fn joined(from: Kept, into: Kept) -> Kept {
    let heart = match (from.heart, into.heart) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    Kept { heart, out: into.out.or(from.out) }
}

/// What a label word comes to at 0.18's step (UPG.10, T-NAMES-8's way): the labels of its bare key here (`of_key`, in their ids' order).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Word {
    /// Kept by these labels' ids: each label of the word's bare key ("Ninja Tune" both la-302 and la-303).
    Labels(Vec<i64>),
    /// No label has it: it stays by name, matched by name as today until a label of that name exists. The step makes none.
    Name,
}

/// UPG.10: a crate's "Label is" value resolved at the step: every label of its bare key, else by name.
pub fn word(of_key: &[i64]) -> Word {
    if of_key.is_empty() { Word::Name } else { Word::Labels(of_key.to_vec()) }
}

/// UPG.10 (X8): a kept item's or an address's `crate:label:<word>` as one label's (`label:la-<n>`): where exactly one label has the
/// word's bare key; else none, and it stays as it is (never dropped, never one of two guessed).
pub fn one_label(of_key: &[i64]) -> Option<i64> {
    match of_key {
        [one] => Some(*one),
        _ => None,
    }
}

/// UPG.10's lookup (`GET /api/labels/lookup?name=`): what a word's bare key is held by: its one label, several (none chosen), or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordHeld {
    One(i64),
    Several(Vec<i64>),
    None,
}

/// What a word's bare key is held by, from the labels holding it (`one_label`'s rule: one is the label, two or more are none chosen).
pub fn word_held(of_key: &[i64]) -> WordHeld {
    match (one_label(of_key), of_key) {
        (Some(one), _) => WordHeld::One(one),
        (None, []) => WordHeld::None,
        (None, several) => WordHeld::Several(several.to_vec()),
    }
}

#[cfg(test)]
mod word_held_tests {
    use super::{WordHeld, word_held};

    /// UPG.10, by hand: one label of the key is the label; two are several, none chosen; none is none.
    #[test]
    fn a_words_key_is_held_by_one_several_or_none() {
        assert_eq!(word_held(&[301]), WordHeld::One(301));
        assert_eq!(word_held(&[5, 9]), WordHeld::Several(vec![5, 9]));
        assert_eq!(word_held(&[]), WordHeld::None);
    }
}
