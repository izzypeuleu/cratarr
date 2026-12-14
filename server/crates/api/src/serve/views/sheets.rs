//! The track's, the playlist's and the crate's entities and their routes (SCENARIOS-DC1b TK2, TK8, TK13, TK14, PK1, CT1, CT7;
//! DOMAIN-CORE §6): `GET /api/tracks/{source}/{id}?from=<place>&in=<list id>`, `GET /api/playlists/{id}/lines/{line}` (a line's,
//! TK8), `GET /api/playlists/{id}`, and `GET /api/crates/{id}?record=<al-n>` (the crate's definition grown into its entity). Each
//! reads what is stored once (no outside source is asked: LK.0) and the domain works out its entries (`cratarr_domain::sheet`):
//! each one `decide()` allows, with its address and its `away` mark, and the sections that hold them.
//!
//! - **A track of the device's own music or of another server's mode** has no Cratarr answer at all (DOMAIN-CORE §14): a 404.
//! - **A playlist not shared with the viewer** is as if there were none (RI1's hidden): a 404, its words.

use cratarr_domain::ids::AccountId;
use axum::Json;
use axum::extract::{Path, Query};
use cratarr_domain::can::subjects::{CrateFacts, CrateKind, InList, PlaylistFacts, TrackFacts, WordKind};
use cratarr_domain::can::{Viewer, said};
use cratarr_domain::sheet::{CrateOf, ListOf, Opened, PlaylistOf, Sheet, TrackOf, crate_sheet, playlist_sheet, track_sheet};
use cratarr_domain::view::{ActionView, Link, Named};
use cratarr_domain::when::{Place, Section};
use serde::{Deserialize, Serialize};

use crate::api::ApiError;
use cratarr_store::app::error::ToggleError;
use crate::ctx::Ctx;
use cratarr_served::serve::playlists_row::PlaylistRow;

/// The words a track with no Cratarr answer is refused with (DOMAIN-CORE §14).
pub const NO_ANSWER: &str = "That track isn't Cratarr's.";
/// A track or a line no longer there.
pub const TRACK_GONE: &str = "That track is gone.";
pub const LINE_GONE: &str = "That line is gone.";

/// What a track's sheet's address asks: the place it opens from, the list it is opened in.
#[derive(Debug, Default, Deserialize)]
pub struct Asked {
    from: Option<String>,
    #[serde(rename = "in")]
    list: Option<String>,
}

/// A track's state by name (TK2): it plays, it has no track ("Not matched yet"), its file is gone ("Missing file"); away is the
/// device's to say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[serde(rename_all = "snake_case")]
pub enum TrackIs {
    Playable,
    NoTrack,
    Missing,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct TrackShown {
    pub is: TrackIs,
    pub words: String,
}

/// A track's properties (TK2): its title, its credit as the server sends it, its artists by id, its record's id and type word, its
/// length in seconds, and whether the library holds another recording of its work.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct TrackProperties {
    pub title: String,
    pub credit: String,
    pub artists: Vec<Named>,
    pub record: Option<String>,
    pub word: String,
    pub duration: Option<f64>,
    pub has_versions: bool,
}

/// A playlist's properties (PK1): its name (never its id), its owner's name, its count under the viewer's switch, whether it is
/// shared with users and the viewer's own, and its media servers' links (its Sync tab's, PK8).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct PlaylistProperties {
    pub name: String,
    pub owner: String,
    pub count: usize,
    pub shared: bool,
    pub mine: bool,
    pub links: Vec<cratarr_store::sync_state::LinkView>,
}

/// One answer for a track, a line or a playlist (DOMAIN-CORE §6's `Entity`): read at the change log's rev, keyed by its epoch, its
/// properties, its state, the actions this viewer may take now (each with its address and `away` mark), its sections in the sheets'
/// one order, and its links.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct SubjectEntity<P, S> {
    pub class: &'static str,
    pub id: String,
    pub rev: i64,
    pub epoch: String,
    pub properties: P,
    pub state: S,
    pub actions: Vec<ActionView>,
    pub sections: Vec<Section>,
    pub links: Vec<Link>,
}

/// A crate's entity (CT1): its definition as today's `GET /api/crates/{id}` answered it (its editor reads it), grown into the
/// entity: its class and id, its rev, its name (the server's, for every kind), its count under the viewer's switch, its word's
/// sources where it is a word's, its actions, its sections and its links.
///
/// Its TypeScript (ts-rs) is `CrateEntity`, with `D` the editor's definition (`CrateGot`, the page's CrateDef: `GET /api/crates/{id}`);
/// the entity's own fields alone are `CrateHead` (SCENARIOS-S3 T2).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, concrete(D = crate::api::crates::CrateGot)))]
pub struct CrateEntity<D: Serialize> {
    #[serde(flatten)]
    pub got: D,
    #[serde(flatten)]
    pub head: CrateHead,
}

/// A crate's entity's own fields (`CrateEntity`).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct CrateHead {
    pub class: &'static str,
    pub rev: i64,
    pub count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub word: Option<cratarr_base::app::words::WordOf>,
    pub actions: Vec<ActionView>,
    pub sections: Vec<Section>,
    pub links: Vec<Link>,
}

fn entity<P, S>(class: &'static str, id: String, rev: i64, epoch: String, properties: P, state: S, sheet: Sheet) -> SubjectEntity<P, S> {
    SubjectEntity { class, id, rev, epoch, properties, state, actions: sheet.actions, sections: sheet.sections, links: sheet.links }
}

/// The viewer asking, and the catalogue folders their switch has off.
fn asking(serve: &cratarr_served::serve::Serve, app: &cratarr_app::app::App, acting: &cratarr_core::serve::who::Acting) -> (Viewer, Vec<i64>, Vec<String>) {
    let viewer = cratarr_base::app::requests_base::viewer(serve, acting);
    let keys = serve.userdata.hidden_libraries_kept(&AccountId::from_raw(viewer.account.clone()) /* I2: api next */).to_vec();
    let off = app.library.folders_off(&keys);
    (viewer, off, keys)
}

/// The list a track's sheet is opened in (`in`): a playlist the viewer sees, by its id, with its facts; else a crate, by its id
/// and its name. None where the sheet is not opened in a list.
pub async fn list_of(app: &cratarr_app::app::App, from: Opened, list: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<Option<ListOf>, ToggleError> {
    let (Opened::List, Some(id)) = (from, list) else { return Ok(None) };
    if cratarr_store::userdata::playlists::is_id(id) {
        let p = app.playlists.view(None, acting).await?.into_iter().find(|p| p.id == id).ok_or(ToggleError::NotFound(said::HIDDEN.into()))?;
        let facts = PlaylistFacts { mine: p.mine, shared: p.shared, gone: false };
        return Ok(Some(ListOf { id: p.id, name: p.name, playlist: Some(facts) }));
    }
    let def = app.crates.crate_def(&cratarr_domain::ids::CrateId::from_raw(id), acting).await?;
    Ok(Some(ListOf { id: id.to_string(), name: def.name, playlist: None }))
}

/// A row's track as the domain reads it (TK2, TK8, TK14): its song (`song`, a line's stored track where its file is gone), its
/// record's genres as GEN's words layer holds them, and whether the library holds another recording of its work.
fn track_of(serve: &cratarr_served::serve::Serve, row: &PlaylistRow, song: Option<String>, list: Option<ListOf>) -> TrackOf {
    let has_track = song.is_some();
    let in_list = list.as_ref().map(|l| match l.playlist {
        Some(p) => InList::Playlist { mine: p.mine },
        None => InList::Crate,
    });
    let record = row.album_id.clone().filter(|a| cratarr_library::ids::record_number(a).is_some());
    let genres = match (&record, &song) {
        (Some(album), Some(track)) if !row.missing => cratarr_base::app::words::stored(serve).map(|s| cratarr_base::app::words::track_genres(&s, album, track)).unwrap_or_default(),
        _ => Vec::new(),
    };
    let has_versions = row.has_versions.unwrap_or(false)
        || song.as_deref().is_some_and(|s| !row.missing && cratarr_records::app::classical::index(serve).is_ok_and(|ix| ix.has_versions(s)));
    TrackOf {
        source: cratarr_base::source::cratarr::KIND.id.to_string(),
        id: song.unwrap_or_default(),
        title: row.name.clone().unwrap_or_else(|| row.file.clone()),
        credit: row.artist.clone().unwrap_or_default(),
        artists: row.artists.iter().map(|a| Named { id: a.id.clone(), name: a.name.clone(), catno: None, picture: None }).collect(),
        record,
        word: cratarr_domain::words::record_word(row.album_type.as_deref(), &row.album_secondary).to_string(),
        genres,
        has_versions,
        facts: TrackFacts { has_track, missing: row.missing, in_list },
        list,
    }
}

fn shown(t: &TrackOf) -> TrackShown {
    use cratarr_domain::can::subjects::said;
    match (t.facts.has_track, t.facts.missing) {
        (false, _) => TrackShown { is: TrackIs::NoTrack, words: said::NOT_MATCHED.trim_end_matches('.').to_string() },
        (true, true) => TrackShown { is: TrackIs::Missing, words: "Missing file".to_string() },
        (true, false) => TrackShown { is: TrackIs::Playable, words: String::new() },
    }
}

fn properties(t: &TrackOf, row: &PlaylistRow) -> TrackProperties {
    TrackProperties {
        title: t.title.clone(),
        credit: t.credit.clone(),
        artists: t.artists.clone(),
        record: t.record.clone(),
        word: t.word.clone(),
        duration: row.duration_secs,
        has_versions: t.has_versions,
    }
}

/// The place a sheet's epoch is read under.
fn place_of(from: Opened, list: Option<&ListOf>) -> Place {
    match (from, list) {
        (Opened::List, Some(l)) if l.playlist.is_some() => Place::Playlist,
        (Opened::List, _) => Place::Crate { without: Vec::new() },
        (Opened::Record, _) => Place::Library,
        (Opened::Search | Opened::Home, _) => Place::Search,
        (Opened::Player, _) => Place::Player,
        (Opened::Work, _) => Place::Work,
        (Opened::Downloads, _) => Place::Downloads,
        (Opened::Several, _) => Place::Several { opener: Box::new(Place::Library) },
    }
}

/// `GET /api/tracks/{source}/{id}?from=<place>&in=<list id>` (TK2): the track's entity for the viewer asking, from the place asked.
pub async fn track(ctx: Ctx, Path((source, id)): Path<(String, String)>, Query(q): Query<Asked>) -> Result<Json<SubjectEntity<TrackProperties, TrackShown>>, ApiError> {
    // DOMAIN-CORE §14: the device's own music and another server's mode have no Cratarr answer at all.
    if source != cratarr_base::source::cratarr::KIND.id {
        return Err(ToggleError::NotFound(NO_ANSWER.into()).into());
    }
    let from = Opened::of(q.from.as_deref().unwrap_or("search")).ok_or_else(|| ToggleError::BadSettings("No place is called that.".into()))?;
    let list = list_of(&ctx.app, from, q.list.as_deref(), &ctx.acting).await?;
    Ok(Json(track_entity(&ctx, &id, from, list, &ctx.acting).await?))
}

/// The user data's change rev, read off the async workers (ST1.5: a moved store's lock is never taken on one).
async fn rev_now(serve: &cratarr_served::serve::Serve) -> Result<i64, ToggleError> {
    let userdata = serve.userdata.clone();
    cratarr_core::run::spawn_blocking(move || userdata.change_rev()).await.map_err(|e| ToggleError::Upstream(e.into()))?.map_err(ToggleError::Upstream)
}

/// A track's entity for the viewer asking, opened from `from` in `list` (TK2; the kept answer's, TK12): Cratarr's own track by its id.
pub async fn track_entity(ctx: &Ctx, id: &str, from: Opened, list: Option<ListOf>, acting: &cratarr_core::serve::who::Acting) -> Result<SubjectEntity<TrackProperties, TrackShown>, ToggleError> {
    let serve = ctx.serve()?;
    let (viewer, off, _) = asking(&serve, &ctx.app, acting);
    let row = ctx.app.playlists.track_row(id).await?.ok_or_else(|| ToggleError::NotFound(TRACK_GONE.into()))?;
    let place = place_of(from, list.as_ref());
    let (s, song) = (serve.clone(), row.id.clone());
    let (t, row) = cratarr_core::run::spawn_blocking(move || (track_of(&s, &row, song, list), row)).await.map_err(|e| ToggleError::Upstream(e.into()))?;
    let rev = rev_now(&serve).await?;
    let sheet = track_sheet(&viewer, &t, from);
    let epoch = cratarr_domain::record::epoch(&viewer, &place, &off);
    Ok(entity("track", id.to_string(), rev, epoch, properties(&t, &row), shown(&t), sheet))
}

/// `GET /api/playlists/{id}/lines/{line}` (TK8): a playlist's line, by its own id (its row's `entry_id`), as the one track sheet
/// answers it, a line with no track or whose file is gone included: its head the row's title, its state in the existing words, its
/// actions `decide()`'s. No place form: the page's place among the rows shown is not the server's where the switch hides lines.
pub async fn line(ctx: Ctx, Path((id, at)): Path<(String, String)>) -> Result<Json<SubjectEntity<TrackProperties, TrackShown>>, ApiError> {
    let serve = ctx.serve()?;
    let (viewer, off, _) = asking(&serve, &ctx.app, &ctx.acting);
    let (name, facts, row, song) = ctx.app.playlists.line_row(&id, &at, &ctx.acting).await?;
    let list = ListOf { id: id.clone(), name, playlist: Some(facts) };
    let s = serve.clone();
    let (t, row) = cratarr_core::run::spawn_blocking(move || (track_of(&s, &row, song, Some(list)), row)).await.map_err(|e| ToggleError::Upstream(e.into()))?;
    let rev = rev_now(&serve).await?;
    let sheet = track_sheet(&viewer, &t, Opened::List);
    let epoch = cratarr_domain::record::epoch(&viewer, &Place::Playlist, &off);
    Ok(Json(entity("track", format!("{id}/{at}"), rev, epoch, properties(&t, &row), shown(&t), sheet)))
}

/// `GET /api/playlists/{id}` (PK1): the playlist's entity for the viewer asking: one it may see, its own or another's shared; any
/// other is not there.
pub async fn playlist(ctx: Ctx, Path(id): Path<String>) -> Result<Json<SubjectEntity<PlaylistProperties, TrackShown>>, ApiError> {
    Ok(Json(playlist_entity(&ctx, &id, &ctx.acting).await?))
}

/// A playlist's entity for the viewer asking (PK1; the kept answer's, TK12): one it may see; any other is not there.
pub async fn playlist_entity(ctx: &Ctx, id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<SubjectEntity<PlaylistProperties, TrackShown>, ToggleError> {
    let serve = ctx.serve()?;
    let (viewer, off, _) = asking(&serve, &ctx.app, acting);
    let p = ctx.app.playlists.view(None, acting).await.map_err(ToggleError::Upstream)?.into_iter().find(|p| p.id == id).ok_or(ToggleError::NotFound(said::HIDDEN.into()))?;
    let facts = PlaylistFacts { mine: p.mine, shared: p.shared, gone: false };
    let sheet = playlist_sheet(&viewer, &PlaylistOf { id: p.id.clone(), name: p.name.clone(), facts });
    let rev = rev_now(&serve).await?;
    let epoch = cratarr_domain::record::epoch(&viewer, &Place::Playlist, &off);
    let properties = PlaylistProperties { name: p.name, owner: p.owner.to_string(), count: p.count, shared: p.shared, mine: p.mine, links: p.links };
    let state = TrackShown { is: TrackIs::Playable, words: String::new() };
    Ok(entity("playlist", p.id, rev, epoch, properties, state, sheet))
}

/// A crate's kind by its id (CT1): an own crate's, the permanent ones, Home's two, a word's, a Sounds like.
pub fn kind_of(id: &str) -> (CrateKind, Option<(String, String)>) {
    if cratarr_rules::crates::home_crate(id) {
        return (CrateKind::Home, None);
    }
    if id.starts_with(cratarr_rules::crates::LIKE) {
        return (CrateKind::Like, None);
    }
    if cratarr_rules::crates::is_permanent(id) {
        return (CrateKind::Permanent, None);
    }
    if let Some((kind, word)) = id.split_once(':') {
        let k = match kind {
            "genre" => Some(WordKind::Genre),
            "style" => Some(WordKind::Style),
            "label" => Some(WordKind::Label),
            "tag" | "mood" => Some(WordKind::Tag),
            _ => None,
        };
        if let Some(k) = k {
            return (CrateKind::Word(k), Some((kind.to_string(), word.to_string())));
        }
    }
    (CrateKind::Own, None)
}

/// A crate's entity (CT1, CT7) beside its definition `got`: its count under the viewer's switch (one row asked of its rows, as the
/// page asked them: CM:60-67), its word's sources, and its entries; `record` the record whose chip opened a word's crate.
pub async fn crate_entity<D: Serialize>(ctx: &Ctx, id: &str, name: &str, got: D, record: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<CrateEntity<D>, ToggleError> {
    let serve = ctx.serve()?;
    let (viewer, _, keys) = asking(&serve, &ctx.app, acting);
    let look = cratarr_crates::app::crates::CrateLook { without: keys, ..cratarr_crates::app::crates::CrateLook::default() };
    let page = ctx.app.crates.crate_rows(&cratarr_domain::ids::CrateId::from_raw(id), None, 0, 1, &look, acting).await?;
    let (kind, word) = kind_of(id);
    let mut facts = CrateFacts::of(kind, true);
    // CT7: the record whose chip opened it, as the record's own `decide()` reads it.
    let record = record.filter(|_| word.is_some()).map(str::to_string);
    if let Some(album) = &record
        && let Some(number) = cratarr_library::ids::record_number(album)
    {
        let around = crate::serve::views::record::around(&ctx.app, &serve, &viewer.account, number, &[]).await;
        let (s, v) = (serve.clone(), viewer.clone());
        let read = cratarr_core::run::spawn_blocking(move || cratarr_app::app::core::records::read(&s, number, &around, &v, &Place::Library, &[]))
            .await
            .map_err(|e| ToggleError::Upstream(e.into()))?
            .map_err(ToggleError::Upstream)?;
        facts.from = read.map(|(_, f)| f.record(&viewer));
    }
    let sheet = crate_sheet(&viewer, &CrateOf { id: id.to_string(), name: name.to_string(), facts, word, record });
    let rev = rev_now(&serve).await?;
    Ok(CrateEntity { got, head: CrateHead { class: "crate", rev, count: page.total, word: page.word, actions: sheet.actions, sections: sheet.sections, links: sheet.links } })
}

/// A kept crate's own entity in the kept answer (TK12): its id and name, and its entity's fields (`CrateHead`).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct KeptCrate {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub head: CrateHead,
}

/// A kept playlist's or crate's own entity (TK12, PK9).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[serde(untagged)]
pub enum KeptEntity {
    Playlist(SubjectEntity<PlaylistProperties, TrackShown>),
    Crate(KeptCrate),
}

/// What `/api/kept` answers beside each kept item's tracks (SCENARIOS-DC1b TK12, T-DC1b-35): its own entity (a playlist's, a crate's),
/// and, with its tracks, each kept track's entity by its id as the device opens it there (`live::kept_opened`), with the server's
/// `away` marks, so a track never opened while reachable offers the whole away set. The device caches them; no `can()` runs there.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct KeptSheets {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub entity: Option<KeptEntity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub entities: Option<std::collections::BTreeMap<String, SubjectEntity<TrackProperties, TrackShown>>>,
}

/// The kept item's sheets (`KeptSheets`): none for another server's item or one answered with an error (gone: its gone state is the
/// answer's own). An entity not read is left out, logged.
pub async fn kept_sheets(ctx: &Ctx, item: &cratarr_app::app::kept::Item, answer: &cratarr_app::app::kept::Answer, acting: &cratarr_core::serve::who::Acting) -> KeptSheets {
    use cratarr_app::app::kept::Kind;
    use cratarr_domain::live::{Kept, kept_opened};
    if item.source != cratarr_base::source::cratarr::KIND.id || answer.version.is_none() {
        return KeptSheets::default();
    }
    let kind = match item.kind {
        Kind::Album => Kept::Album,
        Kind::Playlist => Kept::Playlist,
        Kind::Crate => Kept::Crate,
        Kind::Artist => Kept::Artist,
    };
    let unread = |what: &str, e: &ToggleError| tracing::warn!(target: "server", item = %item.key(), what, reason = %e, "a kept entity was not read");
    let entity = match kind {
        Kept::Playlist => playlist_entity(ctx, &item.id, acting).await.map(KeptEntity::Playlist).map_err(|e| unread("its own", &e)).ok(),
        Kept::Crate => {
            let read = async {
                let name = ctx.app.crates.crate_def(&cratarr_domain::ids::CrateId::from_raw(item.id.as_str()), acting).await?.name;
                let head = crate_entity(ctx, &item.id, &name, (), None, acting).await?.head;
                Ok::<_, ToggleError>(KeptEntity::Crate(KeptCrate { id: item.id.clone(), name, head }))
            };
            read.await.map_err(|e| unread("its own", &e)).ok()
        }
        Kept::Album | Kept::Artist => None,
    };
    let Some(tracks) = &answer.tracks else { return KeptSheets { entity, entities: None } };
    let from = kept_opened(kind);
    let list = match from {
        Opened::List => list_of(&ctx.app, from, Some(&item.id), acting).await.map_err(|e| unread("its list", &e)).ok().flatten(),
        _ => None,
    };
    let mut entities = std::collections::BTreeMap::new();
    for t in tracks.iter().filter(|t| t.source == cratarr_base::source::cratarr::KIND.id) {
        if entities.contains_key(&t.id) {
            continue;
        }
        match track_entity(ctx, &t.id, from, list.clone(), acting).await {
            Ok(e) => {
                entities.insert(t.id.clone(), e);
            }
            Err(e) => unread("a track's", &e),
        }
    }
    KeptSheets { entity, entities: Some(entities) }
}

#[cfg(test)]
mod dc1b5 {
    fn generated(name: &str) -> String {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/src/lib/generated");
        std::fs::read_to_string(dir.join(format!("{name}.ts"))).unwrap_or_default().replace('\r', "")
    }

    /// PK10 (the types, TY2's way): the playlist sheet's and the track sheet's answers are generated by ts-rs, `owner`, `shared` and
    /// `mine` required, so the page has no "left out by a server from before several users" to fall back on. Red first: api.ts:25-42
    /// writes them by hand, optional.
    #[test]
    fn the_sheets_answers_are_generated_with_their_facts_required() {
        let shapes: [(&str, &[&str]); 4] = [
            ("PlaylistView", &["owner: string", "shared: boolean", "mine: boolean", "links: Array<SyncLink>"]),
            ("TrackStateView", &["playlists: Array<PlaylistView>", "addable: boolean"]),
            ("TrackFile", &["path: string", "tags: Array<"]),
            ("CrateView", &["permanent: boolean", "image: boolean"]),
        ];
        for (name, pins) in shapes {
            let text = generated(name);
            assert!(text.contains(&format!("export type {name} = ")), "{name} in web/src/lib/generated");
            for pin in pins {
                assert!(text.contains(pin), "{name} holds `{pin}`:\n{text}");
            }
            for optional in ["owner?:", "shared?:", "mine?:"] {
                assert!(!text.contains(optional), "{name}: `{optional}` never optional:\n{text}");
            }
        }
    }

    /// PK10, TY2's way: the four types written afresh are the ones in `web/src/lib/generated`, byte for byte: a stale one fails.
    #[test]
    fn the_sheets_answers_generated_are_current() {
        use ts_rs::TS;
        let out = std::env::temp_dir().join(format!("cratarr-pk10-{}", std::process::id()));
        let cfg = ts_rs::Config::from_env().with_out_dir(&out);
        cratarr_store::playlists::PlaylistView::export_all(&cfg).unwrap();
        cratarr_playing::app::playing::TrackStateView::export_all(&cfg).unwrap();
        cratarr_crates::app::crates::CrateView::export_all(&cfg).unwrap();
        crate::api::TrackFile::export_all(&cfg).unwrap();
        for entry in std::fs::read_dir(&out).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let fresh = std::fs::read_to_string(&path).unwrap();
            assert_eq!(generated(name.trim_end_matches(".ts")), fresh, "web/src/lib/generated/{name} is not the server's type: write it again");
        }
        std::fs::remove_dir_all(&out).ok();
    }

    /// LK9: the dead list paths go, each with its tests: `List::Artists` and `artists_of` (no page caller), the Library's tracks list
    /// (`/api/library/tracks`, whose last caller, `hasBatches`' probe, PK10 removed). Never a second order or a switch table left with
    /// no caller. Red first: each is there (filter.rs:25, :342; api.rs:297).
    #[test]
    fn no_dead_list_path() {
        let read = |rel: &str| cratarr_test_utils::code::module(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap();
        let filter = read("../app/src/app/filter.rs");
        let api = read("src/api.rs");
        assert!(!filter.contains("List::Artists") && !filter.contains("fn artists_of"), "List::Artists and artists_of go");
        assert!(!api.contains(".route(\"/api/library/tracks\","), "the Library's tracks list goes");
        assert!(!api.contains("async fn library_tracks("), "and its handler");
    }
}
