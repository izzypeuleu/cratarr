//! The label as one entity (SCENARIOS-DC3 LBL.1, LBL.2, LBL.6): its facts read once for the domain to work out
//! (`cratarr_domain::label`), its two lists as the one record list (LISTS' row shape, DC3b.2), and
//! where each of its sources' lists stands. A GET of it reads only what is stored (RLB.4): its lists are read by its open's job.

use cratarr_domain::ids::AccountId;
use std::sync::Arc;

use anyhow::Result;
use cratarr_domain::can::{Decision, Scope, Viewer};
use cratarr_domain::change::{Change, ChangeId, ChangeKind, Refusal};
use cratarr_domain::label::{Action, LabelIs, LabelProperties, LabelShown, Reference, said};
use cratarr_domain::view::{ActionView, Link};
use cratarr_domain::when::Section;
use serde::{Deserialize, Serialize};

use cratarr_base::{
    app::commands::Applied, app::commands::Boxed, app::commands::Command, app::commands::Commands, app::commands::Failed,
    app::commands::Plan, app::commands::Planned, app::commands::Shows, app::commands::Undoable, app::commands::Undone,
};
use cratarr_store::app::error::ToggleError;
use cratarr_records::{app::labels::LabelEntry, app::labels::ListRead};
use cratarr_served::serve::Serve;

/// One of a label's two lists (LBL.1): "In your library" (`had`) and "Not in your library" (`not_had`), each the one record list
/// (LISTS, DEL.5) at its place in the lists' table (`place` `label`, `kind` `record`), its rows in the record row's shape.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LabelList {
    #[cfg_attr(test, ts(type = "\"had\" | \"not_had\""))]
    pub name: &'static str,
    pub title: &'static str,
    pub place: &'static str,
    pub kind: &'static str,
    pub rows: Vec<LabelEntry>,
}

/// The label's two sections (`cratarr_domain::label::SECTIONS`), at the lists' table's place.
fn sections_of(had: Vec<LabelEntry>, not_had: Vec<LabelEntry>) -> Vec<LabelList> {
    let [(had_name, had_title), (not_name, not_title)] = cratarr_domain::label::SECTIONS;
    let (place, kind) = cratarr_domain::label::LIST_PLACE;
    vec![LabelList { name: had_name, title: had_title, place, kind, rows: had }, LabelList { name: not_name, title: not_title, place, kind, rows: not_had }]
}

/// One answer for a label (LBL.1, DOMAIN-CORE §6): read at the change log's rev, keyed by its epoch, its properties (none for one
/// forgotten or joined into another), its state, the actions this viewer may take from `decide()`, its sheet's sections, its two
/// lists, where its sources' lists stand, and where it goes.
/// The page's LabelBody is built on it (D1): its type is generated (`web/src/lib/generated/LabelEntity.ts`), with its lists' and rows'.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct LabelEntity {
    pub class: String,
    pub id: String,
    pub rev: i64,
    pub epoch: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub properties: Option<LabelProperties>,
    pub state: LabelShown,
    pub actions: Vec<ActionView>,
    pub sections: Vec<Section>,
    pub lists: Vec<LabelList>,
    pub reads: Vec<ListRead>,
    pub links: Vec<Link>,
}

/// The label's answer (LBL.1) for `viewer`: `off` the catalogue folders the viewer has switched off (the place's set), `from` the
/// place its page or sheet is opened from (`label`: its own page). A forgotten label answers its tombstone (LBL.9); None for an id
/// never given. Reads only what is stored: no source is asked (RLB.4). Blocking.
pub fn label_entity(serve: &Serve, label: i64, viewer: &Viewer, off: &[i64], from: Option<&str>) -> Result<Option<LabelEntity>> {
    let cat = serve.catalogue();
    let rev = serve.userdata.change_rev()?;
    let epoch = cratarr_domain::record::epoch(viewer, &cratarr_domain::when::Place::Missing, off);
    let id = cratarr_library::ids::label(label);
    // Joined into another (MATCH.8 (e), LVA.3): it answers as merged, naming the label it is now; never shown as current.
    if let cratarr_domain::label::Stands::Merged { into } = cat.label_stands(label)? {
        let state = LabelShown { is: LabelIs::Merged, words: String::new(), at: None, into: Some(cratarr_library::ids::label(into)) };
        return Ok(Some(LabelEntity { class: "label".into(), id, rev, epoch, properties: None, state, actions: Vec::new(), sections: vec![Section::Head], lists: Vec::new(), reads: Vec::new(), links: Vec::new() }));
    }
    let Some((kept, had, not_had)) = cratarr_records::app::labels::kept_lists(cat, label, off)? else {
        let Some(at) = cat.forgotten_at(&id)? else { return Ok(None) };
        let state = LabelShown { is: LabelIs::Forgotten, words: said::GONE.to_string(), at: Some(at), into: None };
        return Ok(Some(LabelEntity { class: "label".into(), id, rev, epoch, properties: None, state, actions: Vec::new(), sections: vec![Section::Head], lists: Vec::new(), reads: Vec::new(), links: Vec::new() }));
    };
    let name = kept.label.name.clone();
    let named = cat.label_named(label)?;
    let elsewhere = from != Some("label");
    // Its references, each with its address (as the record's Sources), then what a source says it is elsewhere, differing (A17.3).
    let mut references: Vec<Reference> = cat
        .references_of(&id)?
        .into_iter()
        .map(|(r, row)| Reference { address: cratarr_domain::label::address(&r.source, &r.kind, &r.value), source: r.source, kind: r.kind, value: r.value, by: row.how, differs: false })
        .collect();
    references.sort_by(|a, b| (&a.source, &a.kind, &a.value).cmp(&(&b.source, &b.kind, &b.value)));
    for (r, by) in cat.label_said(label)? {
        if !references.iter().any(|h| h.source == r.source && h.kind == r.kind && h.value == r.value) {
            references.push(Reference { address: cratarr_domain::label::address(&r.source, &r.kind, &r.value), source: r.source, kind: r.kind, value: r.value, by, differs: true });
        }
    }
    // T-DC3-18: its records' covers in the viewer's set, had first; never a source's row's picture.
    let covers: Vec<String> = had.iter().chain(&not_had).filter(|r| r.record.is_some()).filter_map(|r| r.cover.clone()).collect();
    // The heart of whoever may heart it (LBL.6; a key that controls acts as its user, the ruling (C)).
    let favorite = viewer.scope != Scope::Read && !viewer.account.is_empty() && serve.userdata.starred(&AccountId::from_raw(viewer.account.clone()) /* I2: app next */, cratarr_store::userdata::Kind::Label)?.contains(&id);
    // On the viewer's everywhere list (LBL.7): its sheet offers Take back in Out everywhere's place. A control key's is its account's
    // (ruling (C)); a reading key keeps none.
    let out = viewer.scope != Scope::Read && !viewer.account.is_empty() && serve.userdata.excluded_labels(&AccountId::from_raw(viewer.account.clone()) /* I2: app next */)?.contains(&id);
    let properties = LabelProperties {
        number: named.as_ref().and_then(|n| n.number),
        namesakes: named.as_ref().is_some_and(|n| n.namesakes),
        // LBL.5: a label alone is never numbered.
        title: name.clone(),
        name: name.clone(),
        references,
        picture: cratarr_domain::label::picture_of(&covers),
        count: had.len(),
        line: cratarr_domain::label::line(had.len()),
        favorite,
    };
    let reads = cratarr_records::app::labels::reads_of(cat, &kept, &cratarr_records::app::labels::sources(&cratarr_records::app::discogs::Discogs::of(serve)), cratarr_store::app::moment::now_secs());
    Ok(Some(LabelEntity {
        class: "label".into(),
        actions: cratarr_domain::label::actions(viewer, &id, elsewhere, favorite, out),
        links: cratarr_domain::label::links(viewer, &id, &name, elsewhere),
        id,
        rev,
        epoch,
        properties: Some(properties),
        state: LabelShown { is: LabelIs::Known, words: String::new(), at: None, into: None },
        sections: vec![Section::Head, Section::Play, Section::Go],
        lists: sections_of(had, not_had),
        reads,
    }))
}

/// A label put out everywhere, or taken back (LBL.7, LBL.8), on the one path: `PUT` and `DELETE /api/me/excluded-labels/la-<n>` are
/// commands whose answer is `{ result, undo, rev }`; its Undo goes through `POST /api/undo` alone and answers a Redo. Per account (the
/// account's alone to undo), a day to undo it; its write and its change-log row one transaction (CP9). Kept by the label's id, never a
/// name; a label joined into another is that one (`label::put_out`).
pub struct LabelOut {
    pub serve: Arc<Serve>,
    pub label: String,
    pub out: bool,
}

/// What a label's Out answers: the label, its title, and since when (put on).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct LabelOuted {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub at: Option<i64>,
}

/// What its Change keeps: the label (`la-<n>`), its title, and whether it put it on.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutData {
    label: String,
    name: String,
    out: bool,
}

/// A label's title as the Out list shows it (LBL.7, LBL.5): its name, and its number where a namesake shows. Blocking.
pub fn shown_label(serve: &Serve, label: i64) -> Result<Option<String>> {
    Ok(serve.catalogue().label_named(label)?.map(|n| match n.number.filter(|_| n.namesakes) {
        Some(number) => format!("{} ({number})", n.name),
        None => n.name,
    }))
}

/// The account's labels out everywhere as its Out list shows them (LBL.7): each by its title now, beside its artists. Blocking.
pub fn label_out_list(serve: &Serve, user: &AccountId) -> Result<Vec<LabelOuted>> {
    let mut out = Vec::new();
    for l in serve.userdata.excluded_label_list(&AccountId::from_raw(user.as_str()) /* I2: app next */)? {
        let name = cratarr_library::ids::label_number(&l.label).map(|n| shown_label(serve, n)).transpose()?.flatten();
        out.push(LabelOuted { label: l.label, name, at: Some(l.at) });
    }
    Ok(out)
}

fn out_user(v: &Viewer) -> Result<String, ToggleError> {
    Some(v.account.clone()).filter(|a| !a.is_empty()).ok_or_else(|| ToggleError::Forbidden(said::OUT.into()))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T, ToggleError> {
    Ok(cratarr_core::run::spawn_blocking(f).await.map_err(|e| anyhow::anyhow!("{e}"))??)
}

/// Whether `user`'s list holds `label` now.
async fn listed(serve: &Arc<Serve>, user: &str, label: &str) -> Result<bool, ToggleError> {
    let (serve, user, label) = (serve.clone(), user.to_string(), label.to_string());
    blocking(move || Ok(serve.userdata.excluded_labels(&AccountId::from_raw(user) /* I2: app next */)?.contains(&label))).await
}

impl Command for LabelOut {
    type Result = LabelOuted;

    fn kind(&self) -> ChangeKind {
        ChangeKind::LabelOut
    }

    fn decide(&self, v: &Viewer) -> Decision {
        cratarr_domain::label::decide(v, if self.out { Action::Out } else { Action::TakeBack }, true)
    }

    fn plan<'a>(&'a self, v: &'a Viewer) -> Boxed<'a, Result<Plan<LabelOuted>, ToggleError>> {
        Box::pin(async move {
            let user = out_user(v)?;
            let number = cratarr_library::ids::label_number(self.label.trim());
            let (cat, asked) = (self.serve.catalogue().clone(), self.label.clone());
            // A label by its id alone (LBL.7's Never): the one it is now; a name or a Listed label's reference refused in words.
            let stands = match number {
                Some(n) => blocking(move || cat.label_stands(n)).await?,
                None => cratarr_domain::label::Stands::Gone,
            };
            let label = match cratarr_domain::label::put_out(&asked, stands) {
                Ok(id) => cratarr_library::ids::label(id),
                // Taken back by an id no longer here: the entry as kept.
                Err(_) if !self.out && number.is_some() => asked.trim().to_string(),
                Err(words) if words == said::GONE => return Err(ToggleError::NotFound(words.into())),
                Err(words) => return Err(ToggleError::Refused(words.into())),
            };
            let on = listed(&self.serve, &user, &label).await?;
            if on == self.out {
                return Ok(Plan::Nothing(LabelOuted { label, name: None, at: None }));
            }
            let (serve, l) = (self.serve.clone(), label.clone());
            let name = blocking(move || Ok(cratarr_library::ids::label_number(&l).map(|n| shown_label(&serve, n)).transpose()?.flatten())).await?.unwrap_or_else(|| label.clone());
            let words = if self.out { format!("{name} excluded everywhere.") } else { format!("{name} back everywhere.") };
            Ok(Plan::Change(Planned {
                object: label.clone(),
                name: words,
                data: serde_json::to_value(OutData { label, name, out: self.out }).map_err(|e| anyhow::anyhow!("{e}"))?,
            }))
        })
    }

    fn apply<'a>(&'a self, v: &'a Viewer, _id: ChangeId, planned: &'a Planned) -> Boxed<'a, Result<Applied<LabelOuted>, ToggleError>> {
        Box::pin(async move {
            let user = out_user(v)?;
            let d: OutData = serde_json::from_value(planned.data.clone()).map_err(|e| anyhow::anyhow!("{e}"))?;
            let (serve, u, label, out) = (self.serve.clone(), user.clone(), d.label.clone(), d.out);
            let Some(rev) = blocking(move || {
                let rev = serve.userdata.set_label_out(&AccountId::from_raw(u.clone()) /* I2: app next */, &label, out)?;
                // LVA.1: the view of the label changed for this account alone.
                if rev.is_some() {
                    serve.userdata.label_changed_for(&AccountId::from_raw(u.clone()) /* I2: app next */, &label)?;
                }
                Ok(rev)
            })
            .await?
            else {
                return Err(ToggleError::Refused(Refusal::ChangedSince(None).words().into()));
            };
            let at = if out {
                let (serve, u, l) = (self.serve.clone(), user.clone(), d.label.clone());
                blocking(move || Ok(serve.userdata.excluded_label_list(&AccountId::from_raw(u.clone()) /* I2: app next */)?.into_iter().find(|x| x.label == l).map(|x| x.at))).await?
            } else {
                None
            };
            Ok(Applied { result: LabelOuted { label: d.label, name: out.then_some(d.name), at }, rev: Some(rev), records: Vec::new() })
        })
    }
}

/// A label's Out's Undo (LBL.8 (a), (b)): the label back as it was, where the list still holds what the Change left; its Undo's Change
/// is the Redo.
pub struct LabelOutKind {
    pub serve: Arc<Serve>,
}

impl Undoable for LabelOutKind {
    fn kind(&self) -> ChangeKind {
        ChangeKind::LabelOut
    }

    fn may(&self, v: &Viewer, _c: &Change) -> Decision {
        cratarr_domain::label::decide(v, Action::Out, true)
    }

    fn shows<'a>(&'a self, c: &'a Change) -> Boxed<'a, Result<Shows, ToggleError>> {
        Box::pin(async move {
            let d: OutData = serde_json::from_str(&c.data).map_err(|e| anyhow::anyhow!("{e}"))?;
            let Some(user) = c.who.as_deref() else { return Ok(Shows::NotApplied) };
            Ok(if listed(&self.serve, user, &d.label).await? == d.out { Shows::Applied } else { Shows::NotApplied })
        })
    }

    fn undo<'a>(&'a self, path: &'a Commands, c: &'a Change, by: &'a Viewer, _parts: Option<&'a [String]>) -> Boxed<'a, Result<Undone, Failed>> {
        Box::pin(async move {
            let d: OutData = serde_json::from_str(&c.data).map_err(|e| Failed::Error(anyhow::anyhow!("{e}").into()))?;
            let user = c.who.as_deref().ok_or(Failed::Refused(Refusal::NoLonger))?;
            if listed(&self.serve, user, &d.label).await.map_err(Failed::Error)? != d.out {
                return Err(Failed::Refused(Refusal::ChangedSince(None)));
            }
            let back = LabelOut { serve: self.serve.clone(), label: d.label, out: !d.out };
            let answer = path.run(by, None, &back).await.map_err(Failed::Error)?;
            let redo = answer.undo.as_deref().and_then(ChangeId::of).ok_or(Failed::Refused(Refusal::ChangedSince(None)))?;
            Ok(Undone { rev: Some(answer.rev), redo: Some(redo), records: Vec::new() })
        })
    }
}

/// Two labels joined by hand (MATCH.8 (e)): `from` into `into`, an administrator's command on the one path, with one Undo putting
/// everything back; nothing written into a file, nothing asked outside.
pub struct LabelJoin {
    pub serve: Arc<Serve>,
    pub from: i64,
    pub into: i64,
}

/// What a label join keeps for its Undo: what it moved in the catalogue and in the user data.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct LabelJoinData {
    catalogue: cratarr_store::catalogue::label_join::LabelJoined,
    userdata: cratarr_store::userdata::labels::LabelUserJoined,
}

/// A label join's answer: the label joined and the one it is now.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LabelJoined {
    pub label: String,
    pub into: String,
}

/// The records a label join or its Undo touched: each owed to the change log, the library built (the crates' facts and the device's
/// index read their labels again).
fn after_label_join(serve: &Serve, records: &[i64]) -> Result<()> {
    serve.catalogue().owe_records(records)?;
    serve.refresh(cratarr_core::run::job::ByHand::hand_edit().into())?;
    Ok(())
}

impl Command for LabelJoin {
    type Result = LabelJoined;

    fn kind(&self) -> ChangeKind {
        ChangeKind::LabelJoin
    }

    fn decide(&self, v: &Viewer) -> Decision {
        cratarr_domain::label::decide(v, Action::Join, true)
    }

    fn plan<'a>(&'a self, _v: &'a Viewer) -> Boxed<'a, Result<Plan<LabelJoined>, ToggleError>> {
        Box::pin(async move {
            use cratarr_domain::label::Stands;
            if self.from == self.into {
                return Err(ToggleError::BadSettings(said::JOIN_ITSELF.into()));
            }
            let (cat, from, into) = (self.serve.catalogue().clone(), self.from, self.into);
            let (a, b, name) = blocking(move || Ok((cat.label_stands(from)?, cat.label_stands(into)?, cat.label(from)?.map(|l| l.name)))).await?;
            for stands in [a, b] {
                match stands {
                    Stands::Known => {}
                    Stands::Merged { .. } => return Err(ToggleError::Refused(said::JOIN_ITSELF.into())),
                    Stands::Gone => return Err(ToggleError::NotFound(said::GONE.into())),
                }
            }
            Ok(Plan::Change(Planned {
                object: cratarr_library::ids::label(from),
                name: format!("Joined {}", name.unwrap_or_default()),
                data: serde_json::to_value((from, into)).map_err(|e| anyhow::anyhow!("{e}"))?,
            }))
        })
    }

    fn apply<'a>(&'a self, _v: &'a Viewer, id: ChangeId, _planned: &'a Planned) -> Boxed<'a, Result<Applied<LabelJoined>, ToggleError>> {
        Box::pin(async move {
            let (serve, from, into) = (self.serve.clone(), self.from, self.into);
            let joined = blocking(move || -> Result<bool> {
                let cat = serve.catalogue();
                let Some(catalogue) = cat.join_labels(from, into)? else { return Ok(false) };
                let userdata = serve.userdata.join_labels(&cratarr_library::ids::label(from), &cratarr_library::ids::label(into))?;
                cat.keep_label_join(id.0, &serde_json::to_string(&LabelJoinData { catalogue: catalogue.clone(), userdata })?)?;
                after_label_join(&serve, &catalogue.records())?;
                Ok(true)
            })
            .await?;
            if !joined {
                return Err(ToggleError::Refused(said::JOIN_ITSELF.into()));
            }
            Ok(Applied { result: LabelJoined { label: cratarr_library::ids::label(from), into: cratarr_library::ids::label(into) }, rev: None, records: Vec::new() })
        })
    }
}

/// A label join's Undo (MATCH.8 (e), LBL.8 (c)): the label known again with all it held, where the join still holds it (CP5).
pub struct LabelJoinKind {
    pub serve: Arc<Serve>,
}

impl Undoable for LabelJoinKind {
    fn kind(&self) -> ChangeKind {
        ChangeKind::LabelJoin
    }

    fn may(&self, v: &Viewer, _c: &Change) -> Decision {
        cratarr_domain::label::decide(v, Action::Join, true)
    }

    fn shows<'a>(&'a self, c: &'a Change) -> Boxed<'a, Result<Shows, ToggleError>> {
        Box::pin(async move {
            let (from, into): (i64, i64) = serde_json::from_str(&c.data).map_err(|e| anyhow::anyhow!("{e}"))?;
            let (cat, id) = (self.serve.catalogue().clone(), c.id.0);
            let (stands, kept) = blocking(move || Ok((cat.label_stands(from)?, cat.label_join_kept(id)?.is_some()))).await?;
            Ok(if kept && stands == (cratarr_domain::label::Stands::Merged { into }) { Shows::Applied } else { Shows::NotApplied })
        })
    }

    fn undo<'a>(&'a self, _path: &'a Commands, c: &'a Change, _by: &'a Viewer, _parts: Option<&'a [String]>) -> Boxed<'a, Result<Undone, Failed>> {
        Box::pin(async move {
            let (serve, id) = (self.serve.clone(), c.id.0);
            let undone = cratarr_core::run::spawn_blocking(move || -> Result<bool> {
                let Some(kept) = serve.catalogue().label_join_kept(id)? else { return Ok(false) };
                let d: LabelJoinData = serde_json::from_str(&kept)?;
                if !serve.catalogue().unjoin_labels(&d.catalogue)? {
                    return Ok(false);
                }
                serve.userdata.unjoin_labels(&d.userdata)?;
                serve.catalogue().forget_label_join(id)?;
                after_label_join(&serve, &d.catalogue.records())?;
                Ok(true)
            })
            .await
            .map_err(|e| Failed::Error(anyhow::anyhow!("{e}").into()))?
            .map_err(|e| Failed::Error(e.into()))?;
            if !undone {
                return Err(Failed::Refused(Refusal::ChangedSince(None)));
            }
            Ok(Undone { rev: None, redo: None, records: Vec::new() })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratarr_domain::list_values::Rules;
    use cratarr_store::catalogue::labels::LabelListed;
    use cratarr_store::catalogue::records::Ref;
    use cratarr_domain::can::May;

    const MUSIC: i64 = 0;
    const MORE: i64 = 4;
    const ALL: May = May { request: true, offline: true, playlists: true, share: true };
    const WARP_MB: &str = "d3000000-0000-4000-8000-00000000a301";

    fn served() -> std::sync::Arc<Serve> {
        let serve = Serve::open(None, Rules::default(), &|_| None).unwrap();
        serve.attach_catalogue(std::sync::Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        serve
    }

    fn alice() -> Viewer {
        Viewer::new("alice", false, None, ALL, None)
    }

    fn carol() -> Viewer {
        Viewer::new("carol", false, None, May { request: false, offline: false, playlists: false, share: false }, None)
    }

    fn key() -> Viewer {
        Viewer::new("root", true, Some(cratarr_domain::can::Scope::Read), May::default(), None)
    }

    /// A record of `title` with a copy in `folder` (none: a record not had), tied to `label`.
    fn tied(serve: &Serve, label: i64, title: &str, folder: Option<i64>) -> i64 {
        let cat = serve.catalogue();
        let record = cat.record_for_tests(title, if folder.is_some() { 3 } else { 0 });
        if let Some(folder) = folder {
            cat.copy_for_tests(record, cratarr_domain::ids::FolderKey::of_row(folder));
        }
        cat.tie_label(record, label, "").unwrap();
        record
    }

    fn titles(e: &LabelEntity, list: &str) -> Vec<String> {
        e.lists.iter().find(|l| l.name == list).map(|l| l.rows.iter().map(|r| r.title.clone()).collect()).unwrap_or_default()
    }

    fn cover(record: i64) -> String {
        cratarr_records::app::cover_cache::record_address(record)
    }

    /// SCENARIOS-DC3 LBL.1 (T-DC3-18, T-DC3-21; HD7, SB4): one answer for a label, in the place's set. `la-301` Warp: three records
    /// had in MUSIC, one in MORE, and forty rows Discogs' list gives; its references `mb:warp` and `dc:L23`; alice with MORE off. Her
    /// answer: `class` "label", its id, rev and epoch; its name "Warp", its references each with its address, its picture the first
    /// four covers of its records in her set, had first; "In your library" the three by `holding()` in her set, MORE's record under
    /// "Not in your library" with the forty rows; the header "3 records in your library", the whole number following the set. root,
    /// with every library on: four had. A label with two records: one cover; with none: the stand-in, no line. Never the rows read so
    /// far as the count; the rows ignoring the switch; a page-side mosaic. Red first: the label's had is in any library (`page`, P1-FIX's
    /// gap: the switch half).
    #[test]
    fn a_label_is_one_entity_in_the_places_set() {
        let serve = served();
        let cat = serve.catalogue();
        let warp = cat.open_label(&Ref::new("musicbrainz", "label", WARP_MB), "Warp", true).unwrap();
        assert!(cat.set_reference(&cratarr_library::ids::label(warp), &Ref::new("discogs", "label", "23"), "link").unwrap());
        let had: Vec<i64> = ["Selected Ambient Works 85-92", "Analord 10", "Drukqs"].iter().map(|t| tied(&serve, warp, t, Some(MUSIC))).collect();
        let more = tied(&serve, warp, "Syro", Some(MORE));
        let rows: Vec<LabelListed> = (0..40)
            .map(|i| LabelListed { reference: Ref::new("discogs", "master", &(9000 + i).to_string()), title: format!("Row {i}"), artist: "Glass Harbour".into(), year: Some(1990 + i as i32), ..Default::default() })
            .collect();
        cat.keep_label_rows(warp, "discogs", &rows, None, true, cratarr_store::app::moment::now_secs()).unwrap();
        let e = label_entity(&serve, warp, &alice(), &[MORE], Some("search")).unwrap().expect("la-301 answers");
        let mut want_had = vec!["Analord 10".to_string(), "Drukqs".to_string(), "Selected Ambient Works 85-92".to_string()];
        want_had.sort();
        let mut got_had = titles(&e, "had");
        got_had.sort();
        assert_eq!(got_had, want_had, "In your library: the three of her set, MORE's off");
        let rest = titles(&e, "not_had");
        assert!(rest.contains(&"Syro".to_string()), "MORE's record under Not in your library: {rest:?}");
        assert_eq!(rest.len(), 41, "with the forty rows");
        let p = e.properties.clone().expect("its properties");
        assert_eq!((e.class.as_str(), e.id.clone(), e.rev), ("label", cratarr_library::ids::label(warp), serve.userdata.change_rev().unwrap()));
        assert!(!e.epoch.is_empty());
        assert_eq!((p.name.as_str(), p.count, p.line.as_deref()), ("Warp", 3, Some("3 records in your library")), "the whole number in her set, not the rows");
        let refs: Vec<(String, String, String)> = p.references.iter().map(|r| (r.source.clone(), r.value.clone(), r.address.clone())).collect();
        assert_eq!(
            refs,
            [
                ("discogs".to_string(), "23".to_string(), "https://www.discogs.com/label/23".to_string()),
                ("musicbrainz".to_string(), WARP_MB.to_string(), format!("https://musicbrainz.org/label/{WARP_MB}")),
            ],
            "its references, each with its address"
        );
        assert_eq!(p.picture.covers.len(), 4, "four covers: a mosaic");
        let firsts: Vec<String> = had.iter().map(|r| cover(*r)).collect();
        assert!(p.picture.covers[..3].iter().all(|c| firsts.contains(c)) && p.picture.covers[3] == cover(more), "had first: {:?}", p.picture.covers);
        let root = Viewer::new("root", true, None, May::default(), None);
        let e = label_entity(&serve, warp, &root, &[], Some("search")).unwrap().unwrap();
        assert_eq!((titles(&e, "had").len(), e.properties.as_ref().unwrap().line.as_deref()), (4, Some("4 records in your library")), "the set's whole number");
        // Two records: one cover; none: the stand-in, no line.
        let small = cat.label_for("Small Label").unwrap();
        let first = tied(&serve, small, "One", Some(MUSIC));
        tied(&serve, small, "Two", None);
        let p = label_entity(&serve, small, &alice(), &[], Some("search")).unwrap().unwrap().properties.unwrap();
        assert_eq!((p.picture.covers.clone(), p.picture.stand_in, p.line.as_deref()), (vec![cover(first)], false, Some("1 record in your library")));
        let empty = cat.label_for("Empty Label").unwrap();
        let p = label_entity(&serve, empty, &alice(), &[], Some("search")).unwrap().unwrap().properties.unwrap();
        assert_eq!((p.picture.covers.is_empty(), p.picture.stand_in, p.line), (true, true, None), "the stand-in, nothing said");
    }

    /// SCENARIOS-DC3 LBL.2 (OQ-DC3-2 (b)): the label's sheet is the server's, each row where `decide()` allows it, its actions with
    /// their addresses and its links as the record's (Go to, Share, Web search). alice from search: Play, Shuffle, Add to queue, Start radio,
    /// Add to playlist, Favourite, Out everywhere (DC3b.2, LBL.7), Go to label, Share, Web search; carol (no "Change playlists"): all but Add to playlist; the reading key:
    /// Play, Go to label, Share, Web search (no heart, no queue); on the label's own page, no Go to. Never the page deciding a right; a
    /// heart offered to the reading key. Red first: no actions.
    #[test]
    fn a_labels_actions_are_decided_by_the_server() {
        let serve = served();
        let warp = serve.catalogue().label_for("Warp").unwrap();
        // What the sheet offers: its actions (each with its address on the server), then its links (Go to, Share, Web search).
        let names = |v: &Viewer, from: &str| {
            let e = label_entity(&serve, warp, v, &[], Some(from)).unwrap().unwrap();
            e.actions.iter().map(|a| a.name.clone()).chain(e.links.iter().map(|l| l.name.clone())).collect::<Vec<_>>()
        };
        assert_eq!(names(&alice(), "search"), ["play", "shuffle", "add_to_queue", "start_radio", "add_to_playlist", "favourite", "out_everywhere", "go_label", "share", "web_search"]);
        assert_eq!(names(&carol(), "search"), ["play", "shuffle", "add_to_queue", "start_radio", "favourite", "out_everywhere", "go_label", "share", "web_search"]);
        assert_eq!(names(&key(), "search"), ["play", "go_label", "share", "web_search"]);
        assert_eq!(names(&alice(), "label"), ["play", "shuffle", "add_to_queue", "start_radio", "add_to_playlist", "favourite", "out_everywhere", "share", "web_search"], "no Go to on its own page");
        let id = cratarr_library::ids::label(warp);
        let e = label_entity(&serve, warp, &alice(), &[], Some("search")).unwrap().unwrap();
        assert!(e.actions.iter().all(|a| a.href.starts_with("/api/")), "each action's address on the server");
        assert!(e.links.iter().any(|l| l.name == "go_label" && l.href == format!("label:{id}")), "Go to opens the label's page");
    }

    /// D1's LabelBody (DC3b-labels Q1, PAGE5's "What waits"): `GET /api/labels/la-<n>`'s answer is written in generated types, each its
    /// own file under `web/src/lib/generated`, for the page to build LabelBody on: the entity, its two lists, their rows with a request's
    /// mark, and where each source's list stands. Red first: none is (D1 brought the properties and the state alone).
    #[test]
    fn the_label_entity_is_written_in_generated_types() {
        crate::app::core::generated::current::<LabelEntity>("label-entity");
        crate::app::core::generated::pinned(&[
            (
                "LabelEntity",
                &["class: string, id: string, rev: number, epoch: string, properties?: LabelProperties, state: LabelShown, actions: Array<ActionView>, sections: Array<Section>, lists: Array<LabelList>, reads: Array<LabelListRead>, links: Array<LinkView>, }"],
            ),
            ("LabelList", &["name: \"had\" | \"not_had\", title: string, place: string, kind: string, rows: Array<LabelEntry>, }"]),
            ("LabelEntry", &["title: string, credit: string, year?: number,", "catno?: string,", "type?: string,", "cover?: string,", "release_group?: string,", "discogs_master?: number,", "discogs_release?: number,", "id?: string,", "had: boolean,", "request?: RequestMark,", "editions?: number,"]),
            ("LabelListRead", &["source: \"musicbrainz\" | \"discogs\",", "at?: number,", "said?: \"off\" | \"unanswered\" | \"none\",", "reading: boolean,", "more: boolean,"]),
            ("RequestMark", &["state: \"wanted\" | \"downloading\", done?: number, }"]),
        ]);
    }
}
