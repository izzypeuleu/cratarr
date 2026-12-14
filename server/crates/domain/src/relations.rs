//! An artist's relations as facts with sources, on ids (SCENARIOS-DC3 REL.1-REL.3, REL.6, REL.7; the owner's rule of 2026-11-20: an
//! alias is not a performance name is not a group). Three relations, as MusicBrainz and Discogs keep them:
//! - an **alias**: another name of the same artist, for search and matching only, never joining two artists (REL.7);
//! - a **performance name**: one person releasing under another name, a separate artist, linked (REL.6);
//! - a **group membership**: a band a person is in, a separate artist, linked both ways (REL.2).
//!
//! What a source says is read by kind (`from_musicbrainz`, `from_discogs`), kept beside what that source said before (`diff`: only what
//! changed is written, so the same answer logs nothing), and shown resolved against the artists here (`shown`: by a reference one holds,
//! else by MATCH.5's one sure name, unsaved; never by a name two artists here share). The related artists of one artist holding several
//! ids are one list (`one_list`, MATCH.8 (f)). Pure: what the sources said and what is kept are handed in.

use serde::Serialize;

use crate::identity::{Held, Here, Judged, Listed, alias_ref, judge_artist, one_name};
use crate::view::FactView;

/// A relation's kind, as kept (`artist_relations.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The artist read is a member of the other, a group ("In").
    MemberOf,
    /// The other is a member of the artist read, a group ("Members").
    Member,
    /// The other is a performance name of the same person ("Also as").
    PerformanceName,
    /// Another name of the artist read: search and matching only.
    Alias,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::MemberOf => "member_of",
            Kind::Member => "member",
            Kind::PerformanceName => "performance_name",
            Kind::Alias => "alias",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        [Kind::MemberOf, Kind::Member, Kind::PerformanceName, Kind::Alias].into_iter().find(|k| k.as_str() == s)
    }
}

/// A relation a source gave of the artist it was asked about: its kind, the other artist by its id at that source (none for an alias,
/// a name), the name as the source writes it (Discogs' "(n)" left off and kept as `namesake`), and whether the source ends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub kind: Kind,
    pub source: String,
    pub id: Option<String>,
    pub name: String,
    pub namesake: bool,
    pub past: bool,
}

impl Found {
    /// What it relates to, as kept (`artist_relations.ref`): `<source>:<id>` for another artist at its source, `name:<key>` for an
    /// alias (identity's key of its name).
    pub fn reference(&self) -> String {
        match &self.id {
            Some(id) => format!("{}:{id}", self.source),
            None => alias_ref(&self.name),
        }
    }
}

/// One of MusicBrainz's artist relationships, as its artist lookup gives it (`inc=artist-rels`): its type, its direction from the
/// artist asked about, the other artist, and whether it has ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MbRelation {
    pub kind: String,
    pub direction: String,
    pub id: String,
    pub name: String,
    pub ended: bool,
}

/// MusicBrainz's answer for one artist read by kind (REL.1): "member of band" and "collaboration" a group membership, either way
/// (forward: the artist asked about is in the other; backward: the other is in it), `past` where it has ended; "is person" a
/// performance name; its aliases aliases (but the artist's own name, `own`); the rest ("supporting musician", "subgroup", "tribute")
/// none kept.
pub fn from_musicbrainz(own: &str, relations: &[MbRelation], aliases: &[String]) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for r in relations.iter().filter(|r| !r.id.trim().is_empty()) {
        let forward = r.direction != "backward";
        let kind = match r.kind.as_str() {
            "member of band" | "collaboration" if forward => Kind::MemberOf,
            "member of band" | "collaboration" => Kind::Member,
            "is person" => Kind::PerformanceName,
            _ => continue,
        };
        push(&mut out, Found { kind, source: "musicbrainz".into(), id: Some(r.id.trim().to_string()), name: r.name.trim().to_string(), namesake: false, past: r.ended });
    }
    for a in aliases {
        alias(&mut out, own, "musicbrainz", a);
    }
    out
}

/// `found` added to `out` unless a relation of its kind to the same reference is there already.
fn push(out: &mut Vec<Found>, found: Found) {
    if !out.iter().any(|f| f.kind == found.kind && f.reference() == found.reference()) {
        out.push(found);
    }
}

/// An alias `name` from `source`, unless empty or the artist's own name (`own`, by identity's key).
fn alias(out: &mut Vec<Found>, own: &str, source: &str, name: &str) {
    let name = name.trim();
    if name.is_empty() || one_name(name, own) {
        return;
    }
    push(out, Found { kind: Kind::Alias, source: source.into(), id: None, name: name.to_string(), namesake: false, past: false });
}

/// One person, group or alias in a Discogs artist's answer: their Discogs id, their name with Discogs' "(n)" left off, whether Discogs
/// marked it so, and whether they are active (members and groups).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DcPerson {
    pub id: Option<u64>,
    pub name: String,
    pub namesake: bool,
    pub active: bool,
}

/// What a Discogs artist's answer says of its relations: its name, its aliases (other artist entries), its name variations, its
/// members and its groups.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DcArtist {
    pub name: String,
    pub aliases: Vec<DcPerson>,
    pub variations: Vec<String>,
    pub members: Vec<DcPerson>,
    pub groups: Vec<DcPerson>,
}

/// Discogs' answer for one artist read by kind (REL.1): its members and groups group memberships, `past` where not active; its aliases
/// performance names (Discogs' aliases are other artist entries: Aphex Twin's AFX), each by its Discogs id; its name variations
/// aliases (but its own name). Its real name is a text fact, not an artist (none here). One with no id is none: never kept by a name.
pub fn from_discogs(artist: &DcArtist) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let by_id = |kind: Kind, p: &DcPerson, past: bool| {
        p.id.map(|id| Found { kind, source: "discogs".into(), id: Some(id.to_string()), name: p.name.trim().to_string(), namesake: p.namesake, past })
    };
    for p in &artist.groups {
        if let Some(f) = by_id(Kind::MemberOf, p, !p.active) {
            push(&mut out, f);
        }
    }
    for p in &artist.members {
        if let Some(f) = by_id(Kind::Member, p, !p.active) {
            push(&mut out, f);
        }
    }
    for p in &artist.aliases {
        if let Some(f) = by_id(Kind::PerformanceName, p, false) {
            push(&mut out, f);
        }
    }
    for v in &artist.variations {
        alias(&mut out, &artist.name, "discogs", v);
    }
    out
}

/// A name as Discogs writes it, its "(n)" for another artist of the name left off, and whether it had one ("Carlos Niño (2)").
pub fn discogs_name(name: &str) -> (String, bool) {
    let name = name.trim();
    if crate::identity::discogs_marked(name)
        && let Some((base, _)) = name.rsplit_once(" (")
    {
        return (base.trim().to_string(), true);
    }
    (name.to_string(), false)
}

/// A relation kept of one source (`artist_relations`): its kind, what it relates to, its name, the mark, and whether it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub kind: Kind,
    pub reference: String,
    pub name: String,
    pub namesake: bool,
    pub past: bool,
}

/// What a source's new answer changes of what it said before: the relations it no longer gives (kind, reference), those it gives
/// newly, and those whose name, mark or end changed. Empty: the same answer, nothing written, nothing logged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diff {
    pub gone: Vec<(Kind, String)>,
    pub new: Vec<Found>,
    pub changed: Vec<Found>,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.gone.is_empty() && self.new.is_empty() && self.changed.is_empty()
    }
}

/// `found`, one source's whole answer, against what that source said before (`kept`): what goes, what comes, what changed (REL.2). A
/// relation given twice in one answer is one.
pub fn diff(kept: &[Kept], found: &[Found]) -> Diff {
    let mut answer: Vec<Found> = Vec::new();
    for f in found {
        push(&mut answer, f.clone());
    }
    let mut out = Diff::default();
    for k in kept {
        if !answer.iter().any(|f| f.kind == k.kind && f.reference() == k.reference) {
            out.gone.push((k.kind, k.reference.clone()));
        }
    }
    for f in answer {
        match kept.iter().find(|k| k.kind == f.kind && k.reference == f.reference()) {
            None => out.new.push(f),
            Some(k) if k.name != f.name || k.namesake != f.namesake || k.past != f.past => out.changed.push(f),
            Some(_) => {}
        }
    }
    out
}

/// A relation kept, of any source, as the view reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    pub reference: String,
    pub name: String,
    pub namesake: bool,
    pub past: bool,
    pub source: String,
}

/// A related artist as the artist's view shows it (REL.2, REL.3, REL.6; names only): its kind, the artist here it is (`ar-<n>`), else
/// the Listed one by its source and id, its name, and whether it ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct RelatedArtist {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub id: Option<String>,
    pub name: String,
    pub past: bool,
    /// Whether it has records in the library (the owner, 2026-12-07): its chip bright, else dim. An artist here with none, and one not
    /// here, false (`with_had`).
    pub had: bool,
}

/// The relations an artist's view shows (REL.2, REL.3, REL.6), each a fact with the sources it is by: every kept relation but its
/// aliases (search and matching only, REL.7), each resolved against the artists here (`here`: those that may be it) by MATCH.5's
/// judge: a reference one holds, else the one artist of its name holding no id of its source, unsaved; never by a name two hold, nor a
/// Discogs-marked name. Relations of one kind resolving to one artist here are one, by every source that gives them; one resolving to
/// none stays one per source and id, never joined by its name (X8). Ended only where every source ends it. In the order: In, Members,
/// Also as; then by name.
pub fn shown(rows: &[Row], here: &[Here]) -> Vec<FactView<RelatedArtist>> {
    let mut out: Vec<(Kind, FactView<RelatedArtist>, Vec<bool>)> = Vec::new();
    for r in rows.iter().filter(|r| r.kind != Kind::Alias) {
        let Some((source, id)) = r.reference.split_once(':') else { continue };
        let listed = Listed { name: r.name.clone(), refs: vec![Held::new(source, id)] };
        let artist = match judge_artist(&listed, here) {
            Judged::Reference(a) => Some(format!("ar-{a}")),
            // A Discogs-marked name is never matched by its name (A1.8, strict).
            Judged::Name { id: a, .. } if !r.namesake => Some(format!("ar-{a}")),
            _ => None,
        };
        let same = |v: &FactView<RelatedArtist>| match &artist {
            Some(a) => v.value.artist.as_deref() == Some(a.as_str()),
            None => v.value.source.as_deref() == Some(source) && v.value.id.as_deref() == Some(id),
        };
        match out.iter_mut().find(|(k, v, _)| *k == r.kind && same(v)) {
            Some((_, v, ended)) => {
                if !v.by.contains(&r.source) {
                    v.by.push(r.source.clone());
                }
                ended.push(r.past);
            }
            None => {
                let value = RelatedArtist {
                    kind: r.kind.as_str().into(),
                    source: artist.is_none().then(|| source.to_string()),
                    id: artist.is_none().then(|| id.to_string()),
                    artist,
                    name: r.name.clone(),
                    past: false,
                    had: false,
                };
                out.push((r.kind, FactView { value, by: vec![r.source.clone()], versions: Vec::new() }, vec![r.past]));
            }
        }
    }
    let rank = |s: &str| ["hand", "files", "musicbrainz", "discogs"].iter().position(|x| *x == s).unwrap_or(4);
    let mut shown: Vec<(Kind, FactView<RelatedArtist>)> = out
        .into_iter()
        .map(|(k, mut v, ended)| {
            v.value.past = ended.iter().all(|p| *p);
            v.by.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.cmp(b)));
            (k, v)
        })
        .collect();
    shown.sort_by(|(a, x), (b, y)| {
        a.cmp(b)
            .then_with(|| x.value.name.to_lowercase().cmp(&y.value.name.to_lowercase()))
            .then_with(|| y.value.artist.is_some().cmp(&x.value.artist.is_some()))
            .then_with(|| rank(x.value.source.as_deref().unwrap_or_default()).cmp(&rank(y.value.source.as_deref().unwrap_or_default())))
            .then_with(|| x.value.id.cmp(&y.value.id))
    });
    shown.into_iter().map(|(_, v)| v).collect()
}

/// The relations shown, each marked whether it has records in the library (`had`: by an artist here's number). One rule for a chip's
/// brightness and its open (0.19.1: Ringo dim, yet its open found him here): a relation not yet tied to an artist here by id is
/// resolved as its open resolves it (`here`: its MusicBrainz id, else its name), and takes that artist's id, so it opens by it. One
/// nothing resolves is not here and has none.
pub fn with_had(mut shown: Vec<FactView<RelatedArtist>>, here: impl Fn(&RelatedArtist) -> Option<i64>, had: impl Fn(i64) -> bool) -> Vec<FactView<RelatedArtist>> {
    for v in &mut shown {
        let tied = v.value.artist.as_deref().and_then(|a| a.strip_prefix("ar-")).and_then(|n| n.parse::<i64>().ok());
        let n = match tied {
            Some(n) => Some(n),
            None => {
                let found = here(&v.value);
                if let Some(n) = found {
                    v.value.artist = Some(format!("ar-{n}"));
                }
                found
            }
        };
        v.value.had = n.is_some_and(&had);
    }
    shown
}

/// A related artist in one of the lists `one_list` joins: the keys it is known by (`mb:<id>`, `ar-<n>`), how related, whether it plays.
#[derive(Debug, Clone, PartialEq)]
pub struct Near {
    pub keys: Vec<String>,
    pub score: f64,
    pub plays: bool,
}

/// The related artists of an artist holding several ids (MATCH.8 (f)): each id's list joined into one, none twice (an artist in two
/// lists, by any key they share, kept once, its first), none of the artist's own (`own`: its keys), those that play first, then the
/// most related. The places kept, as (list, index).
pub fn one_list(lists: &[Vec<Near>], own: &[String]) -> Vec<(usize, usize)> {
    let mut seen: Vec<&String> = own.iter().collect();
    let mut kept: Vec<(usize, usize, &Near)> = Vec::new();
    for (l, list) in lists.iter().enumerate() {
        for (i, n) in list.iter().enumerate() {
            if n.keys.iter().any(|k| seen.contains(&k)) {
                continue;
            }
            seen.extend(n.keys.iter());
            kept.push((l, i, n));
        }
    }
    kept.sort_by(|(_, _, a), (_, _, b)| b.plays.cmp(&a.plays).then_with(|| b.score.total_cmp(&a.score)));
    kept.into_iter().map(|(l, i, _)| (l, i)).collect()
}

#[cfg(test)]
mod tests;
