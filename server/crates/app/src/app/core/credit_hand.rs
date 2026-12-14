//! A record's credit by hand (SCENARIOS-DC3 MATCH.11, MATCH.12; F2.9-hand): an administrator's split of a joint credit into its
//! artists, a change of a record's artist to another, and a record's Reset, each a command on the one path with its Undo, on the
//! catalogue's one hand credit (`record_credit_hand`, read by the record pass before the files). Nothing is written to a file and no
//! source is asked: a new artist a part names is made here, Listed, its lookups a job of its open or a schedule.
//!
//! - **This record, the rest offered** (the owner, 2026-11-21 and 2026-11-22): the records credited the same way (`Catalogue::offer_of`:
//!   the artist by the same spelling, by the files, with no id) follow only where ticked; one Change moves them all and its one Undo
//!   puts each back. A new arrival credited so stays as its files say.
//! - **A part by its name** resolves to the one artist of that name here, or the one holding it as an alias; among namesakes it is the
//!   administrator's pick (`pick_which`), never the first; none: a new artist, made by the hand.
//! - **A split moves credits only:** hearts, plays, ratings, Out and seeds stay where they are (a split isn't a join).

use cratarr_domain::ids::AccountId;
use cratarr_domain::ids::ArtistId;
use std::sync::Arc;

use anyhow::Result;
use cratarr_domain::artist::{NAME_MOST, said};
use cratarr_domain::can::{Decision, Viewer};
use cratarr_domain::change::{Change, ChangeId, ChangeKind, Refusal};
use serde::{Deserialize, Serialize};

use cratarr_base::{
    app::commands::Applied, app::commands::Boxed, app::commands::Command, app::commands::Commands, app::commands::Failed,
    app::commands::Plan, app::commands::Planned, app::commands::Shows, app::commands::Undoable, app::commands::Undone,
};
use cratarr_store::app::error::ToggleError;
use cratarr_store::{catalogue::ArtistState, catalogue::HandCredit, catalogue::HandMain};
use cratarr_served::serve::Serve;

/// What a hand credit does: a split of the artist's credit into parts, a change of it to one artist, or the record's Reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum How {
    Split,
    Change,
    Reset,
}

/// One part of a split, or a change's one artist: its name as given, and the artist picked for it (none: by its name).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(rename = "CreditPart"))]
pub struct Part {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    pub artist: Option<String>,
}

/// A hand credit's body (MATCH.11, MATCH.12): the record (`al-<n>`) whose chip names the artist, the parts (a split's two or more,
/// each a name and the artist picked for it, if any), a change's one artist (`into`, else a `name`), and the records ticked to follow.
/// `POST /api/artists/{id}/split` and `/change` take it; the page's type is generated (`ByHand.ts`).
#[derive(Debug, Clone, Default, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct ByHand {
    pub record: String,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub parts: Vec<Part>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    pub into: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    pub name: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub also: Vec<String>,
}

/// The records offered with a hand credit (MATCH.11's "offer the rest", MATCH.12's offer): the other records whose files credit the
/// artist the same way as the record's (the same spelling, no id), as stored (`al-<n>`); `GET /api/artists/{id}/offer?record=`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct CreditOffer {
    pub records: Vec<String>,
}

/// The picker's suggestions for changing a record's artist (MATCH.12, the owner 15:25; `GET /api/artists/{id}/picker?q=`), in their
/// order: the alike names, then the rest by the search's words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct ArtistPicks {
    pub artists: Vec<ArtistPick>,
}

/// One suggestion: the artist (`ar-<n>`), its name, and why it is offered (`Catalogue::picker_of`'s words): an alike name (an alias's
/// holder by its own id), or the search's; with its context (MATCH.11's namesakes): the records credited to it, how many, and the ids
/// it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ArtistPick {
    pub id: String,
    pub name: String,
    #[cfg_attr(test, ts(type = "\"alike\" | \"search\""))]
    pub why: &'static str,
    pub records: Vec<PickRecord>,
    pub count: usize,
    pub ids: Vec<PickId>,
}

/// A record credited to a pick: `al-<n>` and its title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PickRecord {
    pub id: String,
    pub title: String,
}

/// An id a pick holds at a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PickId {
    pub source: String,
    pub id: String,
}

/// A record's credit by hand: `artist` on `record` (and the records `also` ticked) split into `parts`, or changed to its one part; or
/// `record`'s Reset.
pub struct CreditByHand {
    pub serve: Arc<Serve>,
    pub how: How,
    pub artist: ArtistId,
    pub record: i64,
    pub parts: Vec<Part>,
    pub also: Vec<i64>,
}

/// A part as planned: its name, and its artist (none: made by the hand at the write).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Resolved {
    name: String,
    artist: Option<ArtistId>,
    /// The phrase printed after it (the last part's: the artist's own).
    phrase: Option<String>,
}

/// What the plan keeps: the artist, the records, the parts resolved.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Planning {
    how: How,
    artist: ArtistId,
    records: Vec<i64>,
    parts: Vec<Resolved>,
}

/// What its write moved, kept by its Change for its Undo: each record's hand credit before it (none: its files'), and the artists it
/// made.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Moved {
    records: Vec<(i64, Option<HandCredit>)>,
    made: Vec<i64>,
}

/// A hand credit's answer: the records it moved, the artists they are credited to now, and the other records credited the same way
/// (MATCH.12's offer, each its own Change when ticked).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(rename = "HandCredited", export))]
pub struct Credited {
    pub records: Vec<String>,
    pub artists: Vec<String>,
    pub offer: Vec<String>,
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T, ToggleError> {
    Ok(cratarr_core::run::spawn_blocking(f).await.map_err(|e| anyhow::anyhow!("{e}"))??)
}

/// The phrases printed between a split's parts (MATCH.11's readings): the text between each part and the next in the credit's name
/// ("&", "x", "and"), kept as given; a separator ("/", ";", ",") none, `credit_text`'s join printing in its place; where a part isn't
/// found as written, none.
fn phrases_between(name: &str, parts: &[String]) -> Vec<Option<String>> {
    let lower = name.to_lowercase();
    let mut at = 0usize;
    let mut ends: Vec<Option<(usize, usize)>> = Vec::new();
    for p in parts {
        let p = p.trim().to_lowercase();
        match lower[at..].find(&p) {
            Some(i) => {
                ends.push(Some((at + i, at + i + p.len())));
                at += i + p.len();
            }
            None => ends.push(None),
        }
    }
    (0..parts.len().saturating_sub(1))
        .map(|i| match (ends[i], ends[i + 1]) {
            (Some((_, end)), Some((start, _))) if start >= end => {
                let between = name.get(end..start).unwrap_or_default().trim();
                (!between.is_empty() && !matches!(between, "/" | ";" | ",")).then(|| between.to_string())
            }
            _ => None,
        })
        .collect()
}

impl CreditByHand {
    fn action(&self) -> cratarr_domain::artist::Action {
        match self.how {
            How::Split => cratarr_domain::artist::Action::Split,
            How::Change | How::Reset => cratarr_domain::artist::Action::Change,
        }
    }

    /// The parts as asked, checked before anything is read: a split two or more, a change one, each name a name.
    fn asked(&self) -> Result<(), ToggleError> {
        match self.how {
            How::Split if self.parts.len() < 2 => return Err(ToggleError::BadSettings(said::SPLIT_PARTS.into())),
            How::Change if self.parts.len() != 1 => return Err(ToggleError::BadSettings(said::CHANGE_ITSELF.into())),
            _ => {}
        }
        for p in &self.parts {
            let id = p.artist.as_deref().map(|a| cratarr_library::ids::artist_number(a).ok_or_else(|| ToggleError::NotFound(said::UNKNOWN.into()))).transpose()?;
            if self.how == How::Change && id == Some(self.artist.number()) {
                return Err(ToggleError::BadSettings(said::CHANGE_ITSELF.into()));
            }
            if id.is_none() && (p.name.trim().is_empty() || p.name.trim().chars().count() > NAME_MOST) {
                return Err(ToggleError::BadSettings(said::NAME_LENGTH.into()));
            }
        }
        Ok(())
    }
}

impl Command for CreditByHand {
    type Result = Credited;

    fn kind(&self) -> ChangeKind {
        match self.how {
            How::Split => ChangeKind::ArtistSplit,
            How::Change | How::Reset => ChangeKind::RecordArtist,
        }
    }

    fn decide(&self, v: &Viewer) -> Decision {
        cratarr_domain::artist::decide(v, self.action(), true)
    }

    fn plan<'a>(&'a self, _v: &'a Viewer) -> Boxed<'a, Result<Plan<Credited>, ToggleError>> {
        Box::pin(async move {
            self.asked()?;
            let cat = self.serve.catalogue().clone();
            let (how, artist, record, also) = (self.how, self.artist, self.record, self.also.clone());
            // A record not in the library isn't edited (the owner, 2026-12-02), whatever the page offered: none of its files present.
            let held = {
                let cat = cat.clone();
                blocking(move || cat.held_in_set(&[record], &[])).await?
            };
            if held.is_empty() {
                return Err(ToggleError::Refused(said::NOT_HELD.into()));
            }
            if how == How::Reset {
                let held = blocking(move || cat.hand_credit(record)).await?;
                let nothing = Credited { records: vec![cratarr_library::ids::record(record)], ..Credited::default() };
                return Ok(match held {
                    None => Plan::Nothing(nothing),
                    Some(_) => Plan::Change(Planned {
                        object: cratarr_library::ids::record(record),
                        name: "Artists reset".into(),
                        data: serde_json::to_value(Planning { how, artist: ArtistId::from_raw(0), records: vec![record], parts: Vec::new() }).map_err(|e| anyhow::anyhow!("{e}"))?,
                    }),
                });
            }
            let parts = self.parts.clone();
            let (planning, shown) = blocking(move || -> Result<Result<(Planning, String), ToggleError>> {
                match cat.artist_state(artist)? {
                    ArtistState::Known => {}
                    ArtistState::Never => return Ok(Err(ToggleError::NotFound(said::UNKNOWN.into()))),
                    _ => return Ok(Err(ToggleError::Refused(said::NO_LONGER.into()))),
                }
                if !cat.record_mains(record)?.iter().any(|m| m.artist == artist) {
                    return Ok(Err(ToggleError::NotFound(said::NOT_CREDITED.into())));
                }
                let offered = cat.offer_of(artist, record)?;
                if also.iter().any(|r| !offered.contains(r)) {
                    return Ok(Err(ToggleError::BadSettings(said::NOT_OFFERED.into())));
                }
                let shown = cat.artist_named(artist)?.map(|n| n.name).unwrap_or_default();
                let names: Vec<String> = parts.iter().map(|p| p.name.trim().to_string()).collect();
                let between = phrases_between(&shown, &names);
                let mut resolved = Vec::new();
                for (i, p) in parts.iter().enumerate() {
                    let picked = p.artist.as_deref().and_then(cratarr_library::ids::artist_number);
                    let id = match picked {
                        Some(a) => match cat.artist_state(ArtistId::from_raw(a))? {
                            ArtistState::Known => Some(ArtistId::from_raw(a)),
                            ArtistState::Never => return Ok(Err(ToggleError::NotFound(said::UNKNOWN.into()))),
                            _ => return Ok(Err(ToggleError::Refused(said::NO_LONGER.into()))),
                        },
                        // T-CRED-4, X8: the one artist of the name, or the one holding it as an alias; among namesakes the
                        // administrator's pick; none here, a new artist.
                        None => match cat.artists_of_name(&p.name)?.as_slice() {
                            [one] => Some(ArtistId::from_raw(*one)),
                            [] => cat.alias_holder(&p.name)?.map(ArtistId::from_raw),
                            _ => return Ok(Err(ToggleError::BadSettings(cratarr_domain::artist::pick_which(p.name.trim())))),
                        },
                    };
                    if how == How::Change && id == Some(artist) {
                        return Ok(Err(ToggleError::BadSettings(said::CHANGE_ITSELF.into())));
                    }
                    let name = match id {
                        Some(a) => cat.artist_named(a)?.map(|n| n.name).unwrap_or_else(|| p.name.trim().to_string()),
                        None => p.name.trim().to_string(),
                    };
                    resolved.push(Resolved { name, artist: id, phrase: between.get(i).cloned().flatten() });
                }
                let mut records = vec![record];
                records.extend(also.iter().copied().filter(|r| *r != record));
                Ok(Ok((Planning { how, artist, records, parts: resolved }, shown)))
            })
            .await??;
            let words = match how {
                How::Split => format!("Split {shown}"),
                _ => format!("Changed to {}", planning.parts.first().map_or("", |p| p.name.as_str())),
            };
            Ok(Plan::Change(Planned {
                object: cratarr_library::ids::record(record),
                name: words,
                data: serde_json::to_value(&planning).map_err(|e| anyhow::anyhow!("{e}"))?,
            }))
        })
    }

    fn apply<'a>(&'a self, v: &'a Viewer, id: ChangeId, planned: &'a Planned) -> Boxed<'a, Result<Applied<Credited>, ToggleError>> {
        Box::pin(async move {
            let p: Planning = serde_json::from_value(planned.data.clone()).map_err(|e| anyhow::anyhow!("{e}"))?;
            let serve = self.serve.clone();
            let who = Some(v.account.clone()).filter(|a| !a.is_empty());
            let credited = blocking(move || -> Result<Credited> {
                let cat = serve.catalogue();
                let now = cratarr_store::app::moment::now_secs();
                let mut moved = Moved::default();
                // MATCH.12's offer, read before the record moves: the others credited the same way, those it moves now left out.
                let first = p.records.first().copied().unwrap_or_default();
                let offer: Vec<i64> = if p.how == How::Reset { Vec::new() } else { cat.offer_of(p.artist, first)?.into_iter().filter(|r| !p.records.contains(r)).collect() };
                if p.how == How::Reset {
                    for &record in &p.records {
                        let before = cat.hand_credit(record)?;
                        if cat.reset_hand_credit(record, now)? {
                            moved.records.push((record, before));
                        }
                    }
                } else {
                    // A part no artist here has: a new artist, made by the hand (its name a hand fact).
                    let mut parts: Vec<(ArtistId, Option<String>)> = Vec::new();
                    for r in &p.parts {
                        let a = match r.artist {
                            Some(a) => a,
                            None => {
                                let a = cat.artist_by_hand(&r.name, now)?;
                                cat.set_hand_name(ArtistId::from_raw(a), Some(&r.name), who.as_deref().map(AccountId::from_raw).as_ref() /* I2: app next */, Some(id.0), now)?;
                                moved.made.push(a);
                                // The hand's word that it is another artist: kept apart from those alike, undone with this Change.
                                cat.keep_made_apart(a, id.0, now)?;
                                ArtistId::from_raw(a)
                            }
                        };
                        parts.push((a, r.phrase.clone()));
                    }
                    for &record in &p.records {
                        let before = cat.hand_credit(record)?;
                        let mains = cat.record_mains(record)?;
                        let Some(at) = mains.iter().position(|m| m.artist == p.artist) else { continue };
                        let held = before.as_ref().map(|h| h.mains.clone()).unwrap_or_default();
                        // What each main stands for: the hand's word where it set one, else the files' spelling.
                        let stands = |i: usize, m: &cratarr_store::catalogue::MainNow| -> String {
                            held.get(i).filter(|h| h.artist == m.artist).map(|h| h.replaces.clone()).or_else(|| m.spelled_key.clone()).unwrap_or_else(|| {
                                cat.artist_named(m.artist).ok().flatten().map(|n| cratarr_domain::identity::artist_key(&n.name)).unwrap_or_default()
                            })
                        };
                        let replaced = stands(at, &mains[at]);
                        let mut new: Vec<HandMain> = Vec::new();
                        for (i, m) in mains.iter().enumerate() {
                            if i == at {
                                let last = parts.len().saturating_sub(1);
                                for (j, (a, phrase)) in parts.iter().enumerate() {
                                    let phrase = if j == last { m.phrase.clone() } else { phrase.clone() };
                                    new.push(HandMain { artist: *a, phrase, replaces: replaced.clone() });
                                }
                            } else {
                                new.push(HandMain { artist: m.artist, phrase: m.phrase.clone(), replaces: stands(i, m) });
                            }
                        }
                        cat.set_hand_credit(record, &new, Some(id.0), now)?;
                        moved.records.push((record, before));
                    }
                }
                cat.keep_hand_change(id.0, &serde_json::to_string(&moved)?)?;
                let records: Vec<i64> = moved.records.iter().map(|(r, _)| *r).collect();
                cat.owe_records(&records)?;
                serve.refresh(cratarr_core::run::job::ByHand::hand_edit().into())?;
                let artists = cat.record_mains(first)?.into_iter().map(|m| cratarr_library::ids::artist(m.artist.number())).collect();
                Ok(Credited { records: records.into_iter().map(cratarr_library::ids::record).collect(), artists, offer: offer.into_iter().map(cratarr_library::ids::record).collect() })
            })
            .await?;
            Ok(Applied { result: credited, rev: None, records: Vec::new() })
        })
    }
}

/// A hand credit's Undo (MATCH.11 (d), MATCH.12): each record it moved given back the credit it had (its files', or an earlier hand's)
/// where its credit is still the one this Change set (CP5), and each artist it made forgotten where it holds nothing else.
pub struct HandKind {
    pub serve: Arc<Serve>,
    pub kind: ChangeKind,
}

impl Undoable for HandKind {
    fn kind(&self) -> ChangeKind {
        self.kind
    }

    fn may(&self, v: &Viewer, _c: &Change) -> Decision {
        let action = if self.kind == ChangeKind::ArtistSplit { cratarr_domain::artist::Action::Split } else { cratarr_domain::artist::Action::Change };
        cratarr_domain::artist::decide(v, action, true)
    }

    fn shows<'a>(&'a self, c: &'a Change) -> Boxed<'a, Result<Shows, ToggleError>> {
        Box::pin(async move {
            let (cat, id) = (self.serve.catalogue().clone(), c.id.0);
            let kept = blocking(move || cat.hand_change_kept(id)).await?;
            Ok(if kept.is_some() { Shows::Applied } else { Shows::NotApplied })
        })
    }

    fn undo<'a>(&'a self, _path: &'a Commands, c: &'a Change, _by: &'a Viewer, _parts: Option<&'a [String]>) -> Boxed<'a, Result<Undone, Failed>> {
        Box::pin(async move {
            let (serve, id) = (self.serve.clone(), c.id.0);
            let undone = cratarr_core::run::spawn_blocking(move || -> Result<bool> {
                let cat = serve.catalogue();
                let Some(kept) = cat.hand_change_kept(id)? else { return Ok(false) };
                let moved: Moved = serde_json::from_str(&kept)?;
                let now = cratarr_store::app::moment::now_secs();
                let mut records = Vec::new();
                for (record, before) in &moved.records {
                    let now_held = cat.hand_credit(*record)?;
                    // Still this Change's credit (a Reset's: still none); a later hand's write is left alone.
                    let ours = match &now_held {
                        Some(h) => h.change == Some(id),
                        None => before.is_some(),
                    };
                    if !ours {
                        continue;
                    }
                    match before {
                        Some(h) => cat.set_hand_credit(*record, &h.mains, h.change, now)?,
                        None => {
                            cat.reset_hand_credit(*record, now)?;
                        }
                    }
                    records.push(*record);
                }
                // An artist it made, holding nothing else now (no record, heart, Out or kept reference): forgotten with it.
                let mut kept_ids = serve.userdata.artists_named()?;
                kept_ids.extend(cratarr_base::app::retention_protected::stores_name(serve.data_dir.as_deref(), |text| cratarr_library::ids::artists_named(text).collect())?);
                for a in &moved.made {
                    cat.forget_made_artist(ArtistId::from_raw(*a), &kept_ids, now)?;
                }
                // The new artists it kept apart from those alike, listed again where they still are.
                cat.unkeep_apart(id)?;
                cat.forget_hand_change(id)?;
                cat.owe_records(&records)?;
                serve.refresh(cratarr_core::run::job::ByHand::hand_edit().into())?;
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
    use super::phrases_between;

    /// MATCH.11's phrases: "&" and "x" kept as given; a separator none (`credit_text`'s join prints); a part not found as written none.
    #[test]
    fn a_splits_phrases_are_its_names_own() {
        let parts = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(phrases_between("Commodo & Alfa Mist", &parts(&["Commodo", "Alfa Mist"])), [Some("&".to_string())]);
        assert_eq!(phrases_between("Commodo x Alfa Mist", &parts(&["Commodo", "Alfa Mist"])), [Some("x".to_string())]);
        assert_eq!(phrases_between("Commodo/Alfa Mist", &parts(&["Commodo", "Alfa Mist"])), [None]);
        assert_eq!(phrases_between("A; B; C", &parts(&["A", "B", "C"])), [None, None]);
        assert_eq!(phrases_between("Commodo & Alfa Mist", &parts(&["Comodo", "Alfa Mist"])), [None]);
    }

    /// MATCH.11, MATCH.12's page halves (PAGE5's "What waits"): the offer's answer (`GET /api/artists/{id}/offer`), the picker's (`GET
    /// /api/artists/{id}/picker`), a hand credit's body (`POST /api/artists/{id}/split` and `/change`, with its parts) and its answer's
    /// result are typed, each its own generated file under `web/src/lib/generated`, with the same fields and words as today's. Red
    /// first: the offer and the picker answer `json!` literals, the body is the router's own struct, none is generated.
    #[test]
    fn a_hand_credits_shapes_are_written_in_generated_types() {
        use crate::app::core::generated::current;
        current::<super::CreditOffer>("credit-offer");
        current::<super::ArtistPicks>("artist-picks");
        current::<super::ByHand>("by-hand");
        current::<super::Credited>("hand-credited");
        crate::app::core::generated::pinned(&[
            ("CreditOffer", &["records: Array<string>, }"]),
            ("ArtistPicks", &["artists: Array<ArtistPick>, }"]),
            ("ArtistPick", &["id: string, name: string, why: \"alike\" | \"search\", records: Array<PickRecord>, count: number, ids: Array<PickId>, }"]),
            ("PickRecord", &["id: string, title: string, }"]),
            ("PickId", &["source: string, id: string, }"]),
            ("ByHand", &["record: string, parts?: Array<CreditPart>, into?: string, name?: string, also?: Array<string>, }"]),
            ("CreditPart", &["name: string, artist?: string, }"]),
            ("HandCredited", &["records: Array<string>, artists: Array<string>, offer: Array<string>, }"]),
        ]);
    }

    /// MATCH.11, MATCH.12: the typed answers and body say what the `json!` literals and the router's struct said, field for field and
    /// word for word: no behaviour changes.
    #[test]
    fn a_hand_credits_answers_and_body_are_as_they_were() {
        use super::{ArtistPick, ArtistPicks, ByHand, CreditOffer};
        use serde_json::json;
        let offer = CreditOffer { records: vec!["al-512".into(), "al-513".into()] };
        assert_eq!(serde_json::to_value(offer).unwrap(), json!({ "records": ["al-512", "al-513"] }));
        let picks = ArtistPicks {
            artists: vec![
                ArtistPick { id: "ar-402".into(), name: "Upgrayedd Smurphy".into(), why: "alike", records: Vec::new(), count: 0, ids: Vec::new() },
                ArtistPick {
                    id: "ar-9".into(),
                    name: "Glass Harbour".into(),
                    why: "search",
                    records: vec![super::PickRecord { id: "al-12".into(), title: "Lanterns".into() }],
                    count: 1,
                    ids: vec![super::PickId { source: "musicbrainz".into(), id: "m-9".into() }],
                },
            ],
        };
        // With each pick's context since lane E run 4 (MATCH.11's namesakes), by design.
        let said = json!({ "artists": [
            { "id": "ar-402", "name": "Upgrayedd Smurphy", "why": "alike", "records": [], "count": 0, "ids": [] },
            { "id": "ar-9", "name": "Glass Harbour", "why": "search", "records": [{ "id": "al-12", "title": "Lanterns" }], "count": 1, "ids": [{ "source": "musicbrainz", "id": "m-9" }] },
        ] });
        assert_eq!(serde_json::to_value(picks).unwrap(), said);
        let split: ByHand = serde_json::from_value(json!({ "record": "al-511", "parts": [{ "name": "Commodo" }, { "name": "Alfa Mist", "artist": "ar-517" }], "also": ["al-512"] })).unwrap();
        let parts: Vec<(&str, Option<&str>)> = split.parts.iter().map(|p| (p.name.as_str(), p.artist.as_deref())).collect();
        assert_eq!((split.record.as_str(), parts, split.also, split.into, split.name), ("al-511", vec![("Commodo", None), ("Alfa Mist", Some("ar-517"))], vec!["al-512".to_string()], None, None));
        let change: ByHand = serde_json::from_value(json!({ "record": "al-401", "into": "ar-402" })).unwrap();
        assert_eq!((change.record.as_str(), change.parts.len(), change.into.as_deref(), change.name, change.also.len()), ("al-401", 0, Some("ar-402"), None, 0));
        let named: ByHand = serde_json::from_value(json!({ "record": "al-403", "name": "Smurphy Jr" })).unwrap();
        assert_eq!((named.into, named.name.as_deref()), (None, Some("Smurphy Jr")));
    }
}
