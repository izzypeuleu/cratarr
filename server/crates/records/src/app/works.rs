//! What MusicBrainz says of the library's releases as music (0.10, the owner, 2026-10-30: Classical as a kind, and
//! Other versions): one question per release, `release/<id>` with its recordings, their works and the works'
//! composers, the artist credits and the performers' relations, its genres and its links (Discogs'), kept in the user
//! data (`mb_releases`, `mb_works`) as the release types are. Then the artists of the records that may be classical
//! (their album artists and their works' composers): MusicBrainz's "is person", so a performance name is the person it
//! is, and their Discogs page; and from Discogs, only through those links, the artists' real names and aliases and the
//! releases' genres. In MusicBrainz's background asker after the release types (`originals`), at its pace; Discogs' in
//! Discogs' own rounds. Each answer is kept as it comes, so a pass stopped goes on where it was.
//!
//! Works and movements (0.12, decision 0086): the same question carries each work's parent ("parts", backward: the
//! movement is a part of the symphony) with its number there (the relation's ordering key) and the parent's title, so
//! no question is added; a release kept before they were read is asked again first (`releases_pass`).

use std::time::Duration;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use cratarr_store::catalogue::credits::CreditRow;

/// Releases or artists asked about in one pass.
const BATCH: usize = 200;
/// Between two questions: the release types' pace (the two take turns, never at once).
/// What was found is asked again after this; a release MusicBrainz did not know, sooner.
const AGAIN_SECS: i64 = 180 * 86_400;
const NONE_AGAIN_SECS: i64 = 30 * 86_400;
/// MusicBrainz busy (503): once more after this.
const BUSY: Duration = Duration::from_secs(3);
/// Discogs' links and artists asked about in one of its rounds (at its own pace, `discogs::get`).
const DISCOGS_BATCH: usize = 300;
/// The one question per release (the owner's, with the artists' relations, which the works' composers need, and the
/// genres and links): each work's composers come with the work-level relations of artists; its labels too (RLB.1: a record not had's
/// open's job ties them).
pub(crate) const INC: &str = "recordings+recording-level-rels+work-rels+work-level-rels+artist-credits+artist-rels+url-rels+genres+release-groups+release-group-level-rels+labels";
/// The same without genres and links, should MusicBrainz refuse the long one.
const INC_PLAIN: &str = "recordings+recording-level-rels+work-rels+work-level-rels+artist-credits+artist-rels";
/// MusicBrainz's Various Artists.
const VARIOUS: &str = "89ad4ac3-39f7-470e-963a-56509c546377";

/// An artist as a work's composer: their MusicBrainz id, name and sort name ("Brahms, Johannes").
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub mbid: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_name: Option<String>,
}

/// What a performer did, in the order a record's performers are shown (the owner: conductor, orchestra, soloists, then
/// the others).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Conductor,
    Orchestra,
    Soloist,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Performer {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mbid: Option<String>,
    pub role: Role,
}

/// A track of the release that performs works: its recording, disc and place on it, and the works.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TrackWorks {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<String>,
    pub disc: u32,
    pub position: u32,
    pub works: Vec<String>,
}

/// A release as kept (`mb_releases.facts`): its genres and its release group's, its verified Discogs links
/// (`release:<id>`, `master:<id>`, the release's own first), its performers in order, whether someone is credited as
/// performing (`performed`), and its tracks that perform works.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Stored {
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub discogs: Vec<String>,
    #[serde(default)]
    pub performers: Vec<Performer>,
    #[serde(default)]
    pub performed: bool,
    #[serde(default)]
    pub tracks: Vec<TrackWorks>,
    /// Its works' parents were read (0.12, decision 0086): a release kept before is asked again first.
    #[serde(default)]
    pub with_parents: bool,
    /// Its credits were read and kept (SCENARIOS-CRED CRED.5): a release kept before (0.17's) is asked again first (OQ-CRED-2 (a)).
    #[serde(default)]
    pub with_credits: bool,
    /// Its release group as the same answer gives it (SCENARIOS-S3 O7): every reader of the group derives it from here. None where the
    /// answer came without it (`INC_PLAIN`), or was kept before O7: its readers ask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<Group>,
    /// Its labels (F9), read with its group: what they are worth only where `group` is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<super::discogs::MbLabel>,
}

/// A release's release group as the works' answer gives it (SCENARIOS-S3 O7): its id, its first release year, its primary type and
/// secondary types as MusicBrainz words them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_year: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secondary: Vec<String>,
}

/// Release `release`'s group and labels from its kept answer (SCENARIOS-S3 O7), where that answer is fresh at `now` (`FACTS_SECS`, the
/// facts' own read window) and came with its group; none else, and its reader asks. Blocking.
pub fn kept_group(ud: &cratarr_store::userdata::UserData, release: &str, now: i64) -> Result<Option<(Group, Vec<super::discogs::MbLabel>)>> {
    match ud.mb_release_asked(release)? {
        Some((at, true)) if now - at < FACTS_SECS => {}
        _ => return Ok(None),
    }
    let Some(json) = ud.mb_release(release)? else { return Ok(None) };
    let Ok(stored) = serde_json::from_str::<Stored>(&json) else { return Ok(None) };
    Ok(stored.group.map(|g| (g, stored.labels)))
}

/// `kept_group`, off the runtime's threads.
pub async fn kept_group_of(served: &cratarr_served::serve::Serve, release: &str) -> Result<Option<(Group, Vec<super::discogs::MbLabel>)>> {
    let (ud, r) = (served.userdata.clone(), release.to_string());
    cratarr_core::run::spawn_blocking(move || kept_group(&ud, &r, cratarr_store::app::moment::now_secs())).await?
}

/// A work: its MusicBrainz id, title and composers, and the work it is a part of where MusicBrainz says (0.12).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Work {
    pub mbid: String,
    pub title: String,
    pub composers: Vec<Person>,
    pub parent: Option<Parent>,
}

/// The work a work is a part of (0.12, decision 0086: a movement's symphony, an aria's act): its MusicBrainz id and
/// title, and the part's number in it (the relation's ordering key; none where MusicBrainz gives none).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parent {
    pub mbid: String,
    pub title: String,
    pub number: Option<u32>,
}

/// What one answer about a release gives: the release as kept, and its works.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Release {
    pub stored: Stored,
    pub works: Vec<Work>,
}

/// The role a relation of a recording or a release gives an artist; none for one that is no performing.
fn role_of(kind: &str) -> Option<Role> {
    match kind {
        "conductor" | "chorus master" => Some(Role::Conductor),
        "performing orchestra" => Some(Role::Orchestra),
        "instrument" | "vocal" | "performer" => Some(Role::Soloist),
        _ => None,
    }
}

/// A performer added once (by MusicBrainz id, else by name), with the first role among those they have.
fn add_performer(into: &mut Vec<Performer>, name: &str, mbid: Option<&str>, role: Role) {
    let same = |p: &Performer| match (p.mbid.as_deref(), mbid) {
        (Some(a), Some(b)) => a == b,
        _ => cratarr_rules::names::loose(&p.name) == cratarr_rules::names::loose(name),
    };
    match into.iter_mut().find(|p| same(&**p)) {
        Some(p) => p.role = p.role.min(role),
        None => into.push(Performer { name: name.to_string(), mbid: mbid.map(str::to_string), role }),
    }
}

/// Whether a name is written in Latin letters: it has letters, and every one is Latin.
fn latin_letters(name: &str) -> bool {
    let latin = |c: char| c.is_ascii_alphabetic() || matches!(c, '\u{c0}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}');
    let mut letters = name.chars().filter(|c| c.is_alphabetic()).peekable();
    letters.peek().is_some() && letters.all(latin)
}

/// A name as Cratarr shows it (0.13: MusicBrainz names an artist in their own script, Mulatu Astatke in Ethiopic): the
/// name where it is in Latin letters; else the name credited (as printed on the release) where that is; else the sort
/// name turned round ("Astatke, Mulatu": "Mulatu Astatke") where that is; else the name as it is.
pub fn latin(name: &str, credited: Option<&str>, sort: Option<&str>) -> String {
    if latin_letters(name) {
        return name.to_string();
    }
    if let Some(c) = credited.filter(|c| latin_letters(c)) {
        return c.to_string();
    }
    if let Some(s) = sort.filter(|s| latin_letters(s)) {
        return match s.split_once(", ") {
            Some((last, first)) => format!("{first} {last}"),
            None => s.to_string(),
        };
    }
    name.to_string()
}

/// The performers among relations (`relations` of a release or a recording); whether there was one.
fn performer_rels(relations: &Value, into: &mut Vec<Performer>) -> bool {
    let mut any = false;
    for r in relations.as_array().into_iter().flatten() {
        let (Some(role), Some(name)) = (role_of(r["type"].as_str().unwrap_or_default()), r["artist"]["name"].as_str()) else { continue };
        any = true;
        let name = latin(name, r["target-credit"].as_str().filter(|c| !c.is_empty()), r["artist"]["sort-name"].as_str());
        add_performer(into, &name, r["artist"]["id"].as_str(), role);
    }
    any
}

/// The artists of an artist credit, each once: (MusicBrainz id, name); Various Artists left out.
fn credits(credit: &Value, into: &mut Vec<(Option<String>, String)>) {
    for c in credit.as_array().into_iter().flatten() {
        let name = c["artist"]["name"].as_str().or_else(|| c["name"].as_str()).unwrap_or_default();
        let id = c["artist"]["id"].as_str().map(str::to_string);
        if name.is_empty() || id.as_deref() == Some(VARIOUS) || cratarr_rules::crates::various(name) {
            continue;
        }
        let name = &latin(name, c["name"].as_str(), c["artist"]["sort-name"].as_str());
        if !into.iter().any(|(i, n)| (id.is_some() && *i == id) || n == name) {
            into.push((id, name.to_string()));
        }
    }
}

/// A work's composers, from its relations.
fn composers_of(relations: &Value) -> Vec<Person> {
    let mut out: Vec<Person> = Vec::new();
    for r in relations.as_array().into_iter().flatten().filter(|r| r["type"].as_str() == Some("composer")) {
        let a = &r["artist"];
        let (Some(id), Some(name)) = (a["id"].as_str(), a["name"].as_str()) else { continue };
        if !out.iter().any(|p| p.mbid == id) {
            let sort = a["sort-name"].as_str();
            let name = latin(name, r["target-credit"].as_str().filter(|c| !c.is_empty()), sort);
            out.push(Person { mbid: id.to_string(), name, sort_name: sort.map(str::to_string) });
        }
    }
    out
}

/// The work a work is a part of, from its relations (0.12): the first "parts" relation pointing backward (MusicBrainz:
/// the parent has the part), with its ordering key. A work's own parts (forward) are not its parent.
fn parent_of(work: &str, relations: &Value) -> Option<Parent> {
    relations
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["type"].as_str() == Some("parts") && r["direction"].as_str() == Some("backward"))
        .find_map(|r| {
            let w = &r["work"];
            let id = w["id"].as_str().filter(|id| !id.is_empty() && *id != work)?;
            let number = r["ordering-key"].as_u64().and_then(|n| u32::try_from(n).ok());
            Some(Parent { mbid: id.to_string(), title: w["title"].as_str().unwrap_or_default().to_string(), number })
        })
}

/// The links among relations (their URLs).
fn urls_of(relations: &Value) -> Vec<String> {
    relations.as_array().into_iter().flatten().filter_map(|r| r["url"]["resource"].as_str().map(str::to_string)).collect()
}

/// A release as MusicBrainz answers the works' question (`INC`): its genres and links, its tracks' works with their
/// composers and parents (0.12), and its performers (the performing relations of the release and its recordings, then
/// the artists credited who composed none of its works). Someone is credited as performing (`performed`) where there is such a
/// relation, or a credited artist who is not one of the works' composers: a composer credited alone performs nothing
/// by that.
pub fn release_of(v: &Value) -> Release {
    let mut stored = Stored::default();
    for g in [&v["genres"], &v["release-group"]["genres"]] {
        for name in g.as_array().into_iter().flatten().filter_map(|g| g["name"].as_str()) {
            if !stored.genres.iter().any(|x| x.eq_ignore_ascii_case(name)) {
                stored.genres.push(name.to_string());
            }
        }
    }
    if let Some(id) = super::discogs::id_in(&urls_of(&v["relations"]), "release") {
        stored.discogs.push(format!("release:{id}"));
    }
    if let Some(id) = super::discogs::id_in(&urls_of(&v["release-group"]["relations"]), "master") {
        stored.discogs.push(format!("master:{id}"));
    }
    // O7: the group and labels the same answer gives, kept for their readers.
    let g = &v["release-group"];
    if let Some(id) = g["id"].as_str() {
        let word = |w: &Value| w.as_str().map(str::to_string);
        stored.group = Some(Group {
            id: id.to_string(),
            first_year: super::originals::year_of(v),
            primary: word(&g["primary-type"]),
            secondary: g["secondary-types"].as_array().into_iter().flatten().filter_map(word).collect(),
        });
        stored.labels = super::discogs::mb_labels_of(v);
    }
    let mut works: Vec<Work> = Vec::new();
    let mut performers: Vec<Performer> = Vec::new();
    let mut credited: Vec<(Option<String>, String)> = Vec::new();
    let mut performed = performer_rels(&v["relations"], &mut performers);
    credits(&v["artist-credit"], &mut credited);
    for (mi, medium) in v["media"].as_array().into_iter().flatten().enumerate() {
        let disc = medium["position"].as_u64().map_or(mi as u32 + 1, |d| d as u32);
        for (ti, t) in medium["tracks"].as_array().into_iter().flatten().enumerate() {
            let position = t["position"].as_u64().map(|p| p as u32).or_else(|| t["number"].as_str().and_then(|n| n.parse().ok())).unwrap_or(ti as u32 + 1);
            let rec = &t["recording"];
            credits(&t["artist-credit"], &mut credited);
            credits(&rec["artist-credit"], &mut credited);
            performed |= performer_rels(&rec["relations"], &mut performers);
            let mut here: Vec<String> = Vec::new();
            for r in rec["relations"].as_array().into_iter().flatten().filter(|r| r["type"].as_str() == Some("performance")) {
                let w = &r["work"];
                let Some(id) = w["id"].as_str() else { continue };
                if !here.iter().any(|h| h == id) {
                    here.push(id.to_string());
                }
                if !works.iter().any(|x| x.mbid == id) {
                    works.push(Work {
                        mbid: id.to_string(),
                        title: w["title"].as_str().unwrap_or_default().to_string(),
                        composers: composers_of(&w["relations"]),
                        parent: parent_of(id, &w["relations"]),
                    });
                }
            }
            if !here.is_empty() {
                stored.tracks.push(TrackWorks { recording: rec["id"].as_str().map(str::to_string), disc, position, works: here });
            }
        }
    }
    let composers: std::collections::HashSet<String> = works.iter().flat_map(|w| w.composers.iter().map(|c| c.mbid.clone())).collect();
    for (id, name) in &credited {
        if id.as_ref().is_some_and(|i| composers.contains(i)) {
            continue;
        }
        performed = true;
        add_performer(&mut performers, name, id.as_deref(), Role::Other);
    }
    // In the owner's order; within a role, as MusicBrainz lists them.
    performers.sort_by_key(|p| p.role);
    stored.performers = performers;
    stored.performed = performed;
    stored.with_parents = true;
    stored.with_credits = true;
    Release { stored, works }
}

/// An artist credit as credit rows at `at` (CRED.24): its ordered list, each artist by MusicBrainz id (in Latin letters where
/// MusicBrainz names them otherwise), its role (an artist, or featured after a "feat." joinphrase), the phrase after it, and the
/// name the release credits them as where it differs (T-CRED-17); Various Artists left out.
fn credit_rows(credit: &Value, at: &[(u32, u32)], into: &mut Vec<CreditRow>) {
    let kept: Vec<&Value> = credit
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| {
            let name = c["artist"]["name"].as_str().or_else(|| c["name"].as_str()).unwrap_or_default();
            !name.trim().is_empty() && c["artist"]["id"].as_str() != Some(VARIOUS) && !cratarr_rules::crates::various(name)
        })
        .collect();
    let entries: Vec<(String, Option<cratarr_domain::credits::Listed>, String)> = kept
        .iter()
        .map(|c| {
            let name = c["artist"]["name"].as_str().or_else(|| c["name"].as_str()).unwrap_or_default();
            let person = c["artist"]["id"].as_str().map(|id| cratarr_domain::credits::Listed { source: "musicbrainz".into(), id: id.to_string() });
            (latin(name, c["name"].as_str(), c["artist"]["sort-name"].as_str()), person, c["joinphrase"].as_str().unwrap_or_default().to_string())
        })
        .collect();
    for (e, c) in cratarr_domain::credits::source_list(&entries).into_iter().zip(kept) {
        let credited_as = c["name"].as_str().filter(|n| !n.is_empty() && *n != e.name).map(str::to_string);
        into.push(CreditRow {
            track: at.to_vec(),
            person: e.person.map(|p| p.id),
            name: e.name,
            credited_as,
            word: match e.role {
                cratarr_domain::credits::ListRole::Main => "artist".into(),
                cratarr_domain::credits::ListRole::Featuring => "featuring".into(),
            },
            phrase: e.phrase,
            ..Default::default()
        });
    }
}

/// The relationships of an artist among `relations` as credit rows at `at` (CRED.5): every type kept, its attributes with it, the
/// person by MusicBrainz id, the name MusicBrainz credits them as kept as the source's words (T-CRED-17). Work relationships of
/// other kinds (a performance, parts) and links are no credit.
fn relation_rows(relations: &Value, at: &[(u32, u32)], into: &mut Vec<CreditRow>) {
    for r in relations.as_array().into_iter().flatten() {
        let a = &r["artist"];
        let (Some(kind), Some(name)) = (r["type"].as_str(), a["name"].as_str()) else { continue };
        if a["id"].as_str() == Some(VARIOUS) {
            continue;
        }
        let credited = r["target-credit"].as_str().filter(|c| !c.is_empty());
        into.push(CreditRow {
            track: at.to_vec(),
            person: a["id"].as_str().map(str::to_string),
            name: latin(name, credited, a["sort-name"].as_str()),
            credited_as: credited.map(str::to_string),
            word: kind.to_string(),
            attributes: r["attributes"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect(),
            ..Default::default()
        });
    }
}

/// Every credit a release's answer gives (CRED.5; T-CRED-12, the works pass's one question): the release's artist credit and its
/// relationships on every track; each track's artist credit (every artist of it by id, with its phrases), its recording's
/// relationships (an instrument as the detail, its qualifiers kept apart), and the relationships of the works it performs
/// (composer, lyricist, writer, arranger), on that track by the release's own disc and position. Every relationship type is kept,
/// the table's and the others (shown by MusicBrainz's own word).
pub fn release_credits(v: &Value) -> Vec<CreditRow> {
    let mut out = Vec::new();
    credit_rows(&v["artist-credit"], &[], &mut out);
    relation_rows(&v["relations"], &[], &mut out);
    for (mi, medium) in v["media"].as_array().into_iter().flatten().enumerate() {
        let disc = medium["position"].as_u64().map_or(mi as u32 + 1, |d| d as u32);
        for (ti, t) in medium["tracks"].as_array().into_iter().flatten().enumerate() {
            let position = t["position"].as_u64().map(|p| p as u32).or_else(|| t["number"].as_str().and_then(|n| n.parse().ok())).unwrap_or(ti as u32 + 1);
            let at = [(disc, position)];
            let rec = &t["recording"];
            let credit = if t["artist-credit"].as_array().is_some_and(|a| !a.is_empty()) { &t["artist-credit"] } else { &rec["artist-credit"] };
            credit_rows(credit, &at, &mut out);
            relation_rows(&rec["relations"], &at, &mut out);
            for r in rec["relations"].as_array().into_iter().flatten().filter(|r| r["type"].as_str() == Some("performance")) {
                relation_rows(&r["work"]["relations"], &at, &mut out);
            }
        }
    }
    out
}

/// An artist's "is person" relations (MusicBrainz: a person performs as a performance name), from the artist's
/// (`artist`, its MusicBrainz id) lookup: (the performance name, the person, the person's name). From the performance
/// name the relation points backward to the person (Aphex Twin is person Richard D. James); from the person, forward
/// to each name they perform as.
pub fn persons_of(artist: &str, v: &Value) -> Vec<(String, String, String)> {
    let own = v["name"].as_str().unwrap_or_default();
    v["relations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["type"].as_str() == Some("is person"))
        .filter_map(|r| {
            let other = &r["artist"];
            let id = other["id"].as_str()?;
            match r["direction"].as_str() {
                Some("backward") => Some((artist.to_string(), id.to_string(), other["name"].as_str().unwrap_or_default().to_string())),
                _ => Some((id.to_string(), artist.to_string(), own.to_string())),
            }
        })
        .filter(|(alias, person, _)| alias != person)
        .collect()
}

/// MusicBrainz's answer to one question.
enum Answer {
    Found(Value),
    /// No such thing.
    None,
    /// The question refused (400).
    Refused,
}

/// One question to MusicBrainz, once more when it is busy.
async fn ask(url: &str, by: cratarr_outside::app::outside::By) -> Result<Answer> {
    let mut again = true;
    loop {
        let r = match cratarr_outside::app::musicbrainz::get(url, by.clone()).await {
            // Busy (its 503, the pause its turn holds for): once more, in its turn, for a page or a person; the background's has
            // waited the gate's refusals out already (O6).
            Err(e) if e.is::<cratarr_outside::app::turn::Paused>() && by.why() != cratarr_outside::app::outside::Why::Background && std::mem::take(&mut again) => {
                tokio::time::sleep(BUSY).await;
                continue;
            }
            r => r?,
        };
        match r.status() {
            reqwest::StatusCode::NOT_FOUND => return Ok(Answer::None),
            reqwest::StatusCode::BAD_REQUEST => return Ok(Answer::Refused),
            _ => return Ok(Answer::Found(r.error_for_status()?.json().await?)),
        }
    }
}

/// A release as the works' question gets it; none where MusicBrainz has no such release.
async fn release(release: &str, by: cratarr_outside::app::outside::By) -> Result<Option<Value>> {
    let url = |inc: &str| format!("https://musicbrainz.org/ws/2/release/{release}?inc={inc}&fmt=json");
    match ask(&url(INC), by.clone()).await? {
        Answer::Found(v) => Ok(Some(v)),
        Answer::None => Ok(None),
        Answer::Refused => {
            match ask(&url(INC_PLAIN), by).await? {
                Answer::Found(v) => Ok(Some(v)),
                Answer::None | Answer::Refused => Ok(None),
            }
        }
    }
}

/// One pass (`originals` runs it when the release types have nothing to ask): the releases not asked yet, else the
/// artists. How many questions were asked.
pub async fn pass(served: &std::sync::Arc<cratarr_served::serve::Serve>, by: cratarr_outside::app::outside::By) -> Result<usize> {
    let asked = releases_pass(served, by.clone()).await?;
    if asked > 0 {
        return Ok(asked);
    }
    artists_pass(served, by).await
}

/// The works pass's next releases (`releases_pass`): up to `batch` of `all` (the library's releases, a had record's held ones
/// after them) not asked yet, then those asked whose facts are due `again` (kept before their works' parents or their credits).
fn due_releases(all: &[String], asked: &std::collections::HashSet<String>, again: &std::collections::HashSet<String>, batch: usize) -> Vec<String> {
    let mut due: Vec<String> = all.iter().filter(|r| !asked.contains(*r)).take(batch).cloned().collect();
    let room = batch - due.len();
    due.extend(all.iter().filter(|r| asked.contains(*r) && again.contains(*r)).take(room).cloned());
    due
}

/// Whether the works pass has anything due now (its releases, else its artists), asked without a job (SCENARIOS-RN2 RN2.1: MusicBrainz'
/// pass begins a round only where something is due).
pub async fn anything_due(served: &std::sync::Arc<cratarr_served::serve::Serve>) -> bool {
    let served = served.clone();
    let now = cratarr_store::app::moment::now_secs();
    let s = served.clone();
    let releases = cratarr_core::run::spawn_blocking(move || releases_due(&s, now).map(|d| !d.is_empty())).await.ok().and_then(Result::ok).unwrap_or(false);
    releases || cratarr_core::run::spawn_blocking(move || artists_due(&served, now).map(|d| !d.is_empty())).await.ok().and_then(Result::ok).unwrap_or(false)
}

/// The works pass's releases due at `now` (`due_releases`): the library's, a had record's held ones after them. Blocking.
fn releases_due(served: &cratarr_served::serve::Serve, now: i64) -> Result<Vec<String>> {
    let (lib, ud, cat) = (&served.library, &served.userdata, served.catalogue());
    let asked = ud.mb_releases_asked(now - AGAIN_SECS, now - NONE_AGAIN_SECS)?;
    let mut again = ud.mb_releases_without_parents()?;
    // OQ-CRED-2 (a): the releases 0.17 read, whose credits it never kept, asked again first, as 0.12's without parents were.
    again.extend(ud.mb_releases_without_credits()?);
    let mut all = lib.album_releases()?;
    // T-CRED-24: a had record's held release its files don't name (a match's, a hand's pick, a list's), with the same question.
    for r in cat.held_releases()? {
        if !all.contains(&r) {
            all.push(r);
        }
    }
    Ok(due_releases(&all, &asked, &again, BATCH))
}

/// Up to `BATCH` releases of the library's albums not asked about yet (or due again), then those kept before their
/// works' parents were read (0.12, decision 0086: asked again first, at the same pace, so they fill in within hours
/// rather than at their next asking), each kept as it comes.
async fn releases_pass(served: &std::sync::Arc<cratarr_served::serve::Serve>, by: cratarr_outside::app::outside::By) -> Result<usize> {
    let served = served.clone();
    let now = cratarr_store::app::moment::now_secs();
    let s = served.clone();
    let due: Vec<String> = cratarr_core::run::spawn_blocking(move || releases_due(&s, now)).await??;
    if due.is_empty() {
        return Ok(0);
    }
    let mut n = 0;
    for r in &due {
        // MusicBrainz out of reach (or switched off): what was found is kept, the rest asked next time.
        if let Err(e) = read_release(&served, r, by.clone()).await {
            tracing::info!("works: stopped after {n} of {}: {e:#}", due.len());
            break;
        }
        n += 1;
    }
    tracing::info!("works: {n} releases asked of MusicBrainz");
    Ok(n)
}

/// One release's facts, works and credits read and kept (the works pass's read of it; SCENARIOS-RN2 RN2.2, a subject's own reads):
/// asked on MusicBrainz' turn, its works with their composers (what the classical confirmation reads), every credit the answer gives
/// kept for the record holding the release (CRED.5 (a)). MusicBrainz out of reach: an error, nothing kept.
pub async fn read_release(served: &std::sync::Arc<cratarr_served::serve::Serve>, r: &str, by: cratarr_outside::app::outside::By) -> Result<()> {
    let answer = release(r, by).await?;
    let found = answer.as_ref().map(release_of);
    // CRED.5 (a): every credit the one answer gives, kept for the record holding the release (FA15's "asked, none" where
    // MusicBrainz knows it not: its part of each credit goes, CRED.7 (d)).
    let credits = answer.as_ref().map(release_credits);
    let facts = match &found {
        Some(f) => Some(serde_json::to_string(&f.stored)?),
        None => None,
    };
    let mut works: Vec<cratarr_store::userdata::works::ReadWork> = Vec::new();
    for w in found.iter().flat_map(|f| f.works.iter()) {
        let parent = w.parent.as_ref().map(|p| (p.mbid.clone(), p.title.clone(), p.number));
        works.push((w.mbid.clone(), w.title.clone(), serde_json::to_string(&w.composers)?, parent));
    }
    let (s, key) = (served.clone(), r.to_string());
    cratarr_core::run::spawn_blocking(move || -> Result<()> {
        let now = cratarr_store::app::moment::now_secs();
        s.userdata.set_mb_release(&key, facts.as_deref(), &works, now)?;
        for subject in s.catalogue().subject_of(&cratarr_store::catalogue::records::Ref::new("musicbrainz", "release", &key))? {
            if let Some(record) = cratarr_library::ids::record_number(&subject) {
                s.catalogue().keep_credits(record, "musicbrainz", &format!("release:{key}"), credits.as_deref(), false, now)?;
            }
        }
        Ok(())
    })
    .await?
}

/// A release's facts' freshness (SCENARIOS-RN2 RN2.2): found, and not found.
pub const FACTS_SECS: i64 = AGAIN_SECS;
pub const FACTS_NONE_SECS: i64 = NONE_AGAIN_SECS;

/// Up to `BATCH` artists of the records that may be classical (their genres open the gate, `classical::gate`): their
/// album artists and their works' composers, not asked yet (or due again).
async fn artists_pass(served: &std::sync::Arc<cratarr_served::serve::Serve>, by: cratarr_outside::app::outside::By) -> Result<usize> {
    let served = served.clone();
    let now = cratarr_store::app::moment::now_secs();
    let s = served.clone();
    let due: Vec<String> = cratarr_core::run::spawn_blocking(move || artists_due(&s, now)).await??;
    if due.is_empty() {
        return Ok(0);
    }
    ask_artists(&served, &due, by).await
}

/// The works pass's artists due at `now`: up to `BATCH` of the records that may be classical, not asked yet (or due again). Blocking.
fn artists_due(served: &cratarr_served::serve::Serve, now: i64) -> Result<Vec<String>> {
    let (lib, ud) = (&served.library, &served.userdata);
    {
        let asked = ud.artists_asked(now - AGAIN_SECS)?;
        let releases = ud.mb_releases()?;
        let works = ud.mb_works()?;
        let mut out: Vec<String> = Vec::new();
        for a in lib.work_albums()? {
            let stored: Option<Stored> = a.release.as_ref().and_then(|r| releases.get(r)).and_then(|j| serde_json::from_str(j).ok());
            if !super::classical::gate(a.genres.iter().chain(stored.iter().flat_map(|s| s.genres.iter())).map(String::as_str)) {
                continue;
            }
            let mut ids: Vec<String> = a.artists.iter().filter_map(|x| x.mbid.clone()).collect();
            for w in stored.iter().flat_map(|s| s.tracks.iter()).flat_map(|t| t.works.iter()) {
                if let Some((_, composers)) = works.get(w) {
                    ids.extend(serde_json::from_str::<Vec<Person>>(composers).unwrap_or_default().into_iter().map(|p| p.mbid));
                }
            }
            for id in ids {
                if cratarr_store::userdata::is_mbid(&id) && !asked.contains(&id) && !out.contains(&id) {
                    out.push(id);
                }
            }
            if out.len() >= BATCH {
                break;
            }
        }
        out.truncate(BATCH);
        Ok(out)
    }
}

/// The artists `due` asked of MusicBrainz at its pace, each kept as it comes. How many were asked.
async fn ask_artists(served: &std::sync::Arc<cratarr_served::serve::Serve>, due: &[String], by: cratarr_outside::app::outside::By) -> Result<usize> {
    let mut n = 0;
    for id in due {
        let url = format!("https://musicbrainz.org/ws/2/artist/{id}?inc=artist-rels+url-rels&fmt=json");
        let v = match ask(&url, by.clone()).await {
            Ok(Answer::Found(v)) => Some(v),
            Ok(Answer::None | Answer::Refused) => None,
            Err(e) => {
                tracing::info!("works: artists stopped after {n} of {}: {e:#}", due.len());
                break;
            }
        };
        let persons = v.as_ref().map(|v| persons_of(id, v)).unwrap_or_default();
        let discogs = v.as_ref().and_then(|v| super::discogs::id_in(&urls_of(&v["relations"]), "artist"));
        let (ud, key) = (served.userdata.clone(), id.clone());
        cratarr_core::run::spawn_blocking(move || -> Result<()> {
            ud.add_persons(&persons)?;
            ud.set_artist_asked(&key, discogs, cratarr_store::app::moment::now_secs())
        })
        .await??;
        n += 1;
    }
    tracing::info!("works: {n} artists asked of MusicBrainz");
    Ok(n)
}

/// Discogs' part, in its own rounds (`discogs::start`), only through MusicBrainz's links: the genres of the linked
/// releases (the release's own, else its master) of albums whose files' and MusicBrainz's genres leave the gate shut,
/// and the real names and aliases of the linked artists.
pub async fn discogs_pass(served: &std::sync::Arc<cratarr_served::serve::Serve>, by: cratarr_outside::app::outside::By) -> Result<()> {
    // Switched off: asked nothing, and nothing kept as if Discogs had nothing.
    if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::DISCOGS) {
        return Ok(());
    }
    let served = served.clone();
    let now = cratarr_store::app::moment::now_secs();
    let s = served.clone();
    let (links, artists) = cratarr_core::run::spawn_blocking(move || discogs_links_due(&s, now)).await??;
    // The pause looked at before each (Y7).
    for link in super::discogs::until_paused(links, "works: Discogs' genres") {
        let genres = match super::discogs::linked_genres(&super::discogs::Discogs::of(&served), &link, by.clone()).await {
            Ok(g) => g,
            Err(e) => {
                tracing::info!("works: Discogs' genres stopped: {e:#}");
                break;
            }
        };
        let ud = served.userdata.clone();
        cratarr_core::run::spawn_blocking(move || ud.set_discogs_link_genres(&link, &genres, cratarr_store::app::moment::now_secs())).await??;
    }
    for id in super::discogs::until_paused(artists, "works: Discogs' names") {
        let (real, aliases) = match super::discogs::artist_names(&super::discogs::Discogs::of(&served), id, by.clone()).await {
            Ok(names) => names.unwrap_or_default(),
            Err(e) => {
                tracing::info!("works: Discogs' names stopped: {e:#}");
                break;
            }
        };
        let ud = served.userdata.clone();
        cratarr_core::run::spawn_blocking(move || ud.set_discogs_names(id, real.as_deref(), &aliases, cratarr_store::app::moment::now_secs())).await??;
    }
    Ok(())
}

/// Whether Discogs' part of the works has anything due now, asked without a job (SCENARIOS-RN2 RN2.1).
pub async fn discogs_due(served: &std::sync::Arc<cratarr_served::serve::Serve>) -> bool {
    if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::DISCOGS) {
        return false;
    }
    let served = served.clone();
    let now = cratarr_store::app::moment::now_secs();
    cratarr_core::run::spawn_blocking(move || discogs_links_due(&served, now).map(|(l, a)| !l.is_empty() || !a.is_empty())).await.ok().and_then(Result::ok).unwrap_or(false)
}

/// The links and artists Discogs' part of the works asks at `now`: the linked releases of albums whose genres leave the gate shut,
/// not asked yet, and the linked artists not named yet, `DISCOGS_BATCH` each at most. Blocking.
fn discogs_links_due(served: &cratarr_served::serve::Serve, now: i64) -> Result<(Vec<String>, Vec<u64>)> {
    let (lib, ud) = (&served.library, &served.userdata);
    let asked = ud.discogs_links_asked(now - AGAIN_SECS)?;
    let releases = ud.mb_releases()?;
    let mut links: Vec<String> = Vec::new();
    for a in lib.work_albums()? {
        let Some(stored) = a.release.as_ref().and_then(|r| releases.get(r)).and_then(|j| serde_json::from_str::<Stored>(j).ok()) else { continue };
        if super::classical::gate(a.genres.iter().chain(&stored.genres).map(String::as_str)) {
            continue;
        }
        if let Some(link) = stored.discogs.first()
            && !asked.contains(link)
            && !links.contains(link)
        {
            links.push(link.clone());
        }
        if links.len() >= DISCOGS_BATCH {
            break;
        }
    }
    let named = ud.discogs_names_asked(now - AGAIN_SECS)?;
    let mut artists: Vec<u64> = ud.artist_discogs()?.into_values().filter(|d| !named.contains(d)).collect();
    artists.sort_unstable();
    artists.dedup();
    artists.truncate(DISCOGS_BATCH);
    Ok((links, artists))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O6c: a background read under a busy MusicBrainz is asked as the gate's rule says (5 refusals, each hold waited out) and is
    /// told the pause at the 5th, with no wait of this reader's own after it: its once-more is a page's and a person's (the owner's
    /// sync 2026-10-25), not the background's.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_background_works_read_waits_only_the_gates_refusals() {
        use cratarr_store::app::switches::{BACKGROUND, MUSICBRAINZ, TEST_STATE, set_for_tests};
        let _one = TEST_STATE.write().await;
        let (reading, on) = (set_for_tests(BACKGROUND, true), set_for_tests(MUSICBRAINZ, true));
        let last = std::sync::Arc::new(std::sync::Mutex::new(None::<tokio::time::Instant>));
        let seen = last.clone();
        let stand = cratarr_store::app::reach::stand_ins::StandIns::set(std::sync::Arc::new(move |_: &cratarr_store::app::reach::stand_ins::Asked| {
            *seen.lock().unwrap() = Some(tokio::time::Instant::now());
            Some((503, String::new()))
        }))
        .await;
        cratarr_outside::app::outside::Outside::for_tests().turn(cratarr_outside::app::outside::Source::MusicBrainz).lift(None);
        let read = ask("https://musicbrainz.org/ws/2/release/0f0e0d0c-0b0a-4909-8807-060504030201?inc=recordings&fmt=json", cratarr_outside::app::outside::By::background_for_tests()).await;
        let done = tokio::time::Instant::now();
        cratarr_outside::app::outside::Outside::for_tests().turn(cratarr_outside::app::outside::Source::MusicBrainz).lift(None);
        set_for_tests(BACKGROUND, reading);
        set_for_tests(MUSICBRAINZ, on);
        assert!(read.is_err_and(|e| e.is::<cratarr_outside::app::turn::Paused>()), "told the pause");
        assert_eq!(stand.count(cratarr_outside::app::outside::Source::MusicBrainz.name()), 5, "the gate's five refusals, no more");
        let last = last.lock().unwrap().expect("asked");
        assert!(done - last < BUSY, "no wait of its own after the gate's last refusal: {:?}", done - last);
    }

    /// An artist as a relationship or a credit names them.
    fn who(id: &str, name: &str) -> Value {
        serde_json::json!({ "id": id, "name": name, "sort-name": name })
    }

    /// ALL's shape, cut down to four tracks (SCENARIOS-CRED's fixture): the release credited to Yann Tiersen, track 4 "Yann Tiersen
    /// feat. Kerys Lae"; the release's producer and mix (Gwen Arzel), mastering (Nils Fréjus) and an orchestrator (a type the roles
    /// table names no row for); piano on every recording, the violin with "guest" on 2 (Maëlle Dour, credited "M. Dour"), the vocal
    /// on 4; every recording a work Yann Tiersen composed.
    fn all_four() -> Value {
        let rel = |kind: &str, id: &str, name: &str, attributes: &[&str]| serde_json::json!({ "type": kind, "target-type": "artist", "attributes": attributes, "artist": who(id, name) });
        let tracks: Vec<Value> = (1..=4u32)
            .map(|t| {
                let credit = if t == 4 {
                    serde_json::json!([{ "name": "Yann Tiersen", "joinphrase": " feat. ", "artist": who("yt", "Yann Tiersen") }, { "name": "Kerys Lae", "joinphrase": "", "artist": who("kl", "Kerys Lae") }])
                } else {
                    serde_json::json!([{ "name": "Yann Tiersen", "joinphrase": "", "artist": who("yt", "Yann Tiersen") }])
                };
                let mut relations = vec![rel("instrument", "yt", "Yann Tiersen", &["piano"])];
                if t == 2 {
                    let mut violin = rel("instrument", "md", "Maëlle Dour", &["guest", "violin"]);
                    violin["target-credit"] = "M. Dour".into();
                    relations.push(violin);
                }
                if t == 4 {
                    relations.push(rel("vocal", "kl", "Kerys Lae", &[]));
                }
                relations.push(serde_json::json!({ "type": "performance", "target-type": "work", "work": { "id": format!("w{t}"), "title": format!("Track {t}"),
                    "relations": [rel("composer", "yt", "Yann Tiersen", &[])] } }));
                serde_json::json!({ "position": t, "title": format!("Track {t}"), "artist-credit": credit, "recording": { "id": format!("r{t}"), "relations": relations } })
            })
            .collect();
        serde_json::json!({
            "artist-credit": [{ "name": "Yann Tiersen", "joinphrase": "", "artist": who("yt", "Yann Tiersen") }],
            "relations": [rel("producer", "ga", "Gwen Arzel", &[]), rel("mix", "ga", "Gwen Arzel", &[]), rel("mastering", "nf", "Nils Fréjus", &[]), rel("orchestrator", "ga", "Gwen Arzel", &[])],
            "media": [{ "position": 1, "tracks": tracks }]
        })
    }

    /// CRED.5 (a), the parse (T-CRED-12): the works pass's one answer keeps every credit by MusicBrainz id: each track's artist credit,
    /// every artist of it with its phrase (track 4: Yann Tiersen "feat.", Kerys Lae featuring); the release's relationships on every
    /// track (producer, mix, mastering, and the orchestrator under MusicBrainz's own word); each recording's on its track (the piano,
    /// the violin with its "guest" attribute and its credited-as name, the vocal); each work's composer on the tracks performing it.
    /// Never a relationship type dropped, a credited person's id dropped, a track's credit cut to its first artist. Red first: the
    /// works pass keeps only the performing relationships as four roles, with no instrument and no track, and drops the phrases
    /// (rec/works.rs:125-132, :185-199).
    #[test]
    fn musicbrainz_credits_keep_every_role_by_id() {
        let rows = release_credits(&all_four());
        let has = |word: &str, person: &str, track: &[(u32, u32)]| rows.iter().any(|r| r.word == word && r.person.as_deref() == Some(person) && r.track == track);
        assert!(has("artist", "yt", &[]), "the release's credit, on every track: {rows:?}");
        for word in ["producer", "mix", "mastering", "orchestrator"] {
            assert!(rows.iter().any(|r| r.word == word && r.track.is_empty() && r.person.is_some()), "the release's {word}, on every track: {rows:?}");
        }
        for t in 1..=4 {
            assert!(has("instrument", "yt", &[(1, t)]), "track {t}'s piano: {rows:?}");
            assert!(has("composer", "yt", &[(1, t)]), "track {t}'s work's composer: {rows:?}");
            assert!(has("artist", "yt", &[(1, t)]), "track {t}'s artist credit: {rows:?}");
        }
        let violin = rows.iter().find(|r| r.person.as_deref() == Some("md")).expect("the violin");
        assert_eq!((violin.word.as_str(), violin.attributes.clone(), violin.track.clone()), ("instrument", vec!["guest".to_string(), "violin".to_string()], vec![(1, 2)]));
        assert_eq!((violin.name.as_str(), violin.credited_as.as_deref()), ("Maëlle Dour", Some("M. Dour")), "the person by their name, the credited-as kept as MusicBrainz's words");
        assert!(has("vocal", "kl", &[(1, 4)]), "{rows:?}");
        let four: Vec<(&str, Option<&str>, Option<&str>)> =
            rows.iter().filter(|r| r.track == [(1, 4)] && matches!(r.word.as_str(), "artist" | "featuring")).map(|r| (r.word.as_str(), r.person.as_deref(), r.phrase.as_deref())).collect();
        assert_eq!(four, [("artist", Some("yt"), Some("feat.")), ("featuring", Some("kl"), None)], "track 4's credit, every artist by id, its phrase");
    }

    /// CRED.5 (b), T-CRED-12, T-CRED-8: `release_by_id`, the reader of every MusicBrainz release read (the open's job, the References
    /// sheet, `lists_to_read`), asks the works pass's one question, its relationships with it, and its answer carries every credit as
    /// the works pass keeps them, for its reader to keep. Never a second question for the credits. Red first: it asked
    /// `recordings+artist-credits+url-rels+release-groups` and carried no credit.
    #[tokio::test]
    async fn a_release_read_asks_the_works_question_and_carries_every_credit() {
        // Its own App alone (G4): its fake MusicBrainz answering every question with the release, counted, and its own switches, all
        // on; never the process's, which another test of this binary switched off mid-run (2026-11-27), and no lock on them to wait
        // for (over a minute, 87 times). Asked at once: never a pace or another test's wait.
        let fake = cratarr_outside::app::fake::Fake::new(std::sync::Arc::new(|_: &cratarr_outside::app::fake::Asked| Some((200, all_four().to_string()))));
        let read = super::super::track_fetch_records::release_by_id("rel-all", cratarr_outside::app::outside::By::faked_alone(&fake));
        let v = tokio::time::timeout(std::time::Duration::from_secs(10), read).await.expect("asked at once, never waiting on another test").unwrap();
        let asked: Vec<String> = fake.asked().iter().map(|a| format!("{}?{}", a.path, a.query)).collect();
        assert_eq!(asked, [format!("/ws/2/release/rel-all?inc={INC}&fmt=json")], "one question, the works pass's");
        assert_eq!(v.credits, release_credits(&all_four()), "every credit, as the works pass keeps them");
        assert!(v.credits.iter().any(|r| r.word == "producer" && r.person.is_some()), "{:?}", v.credits);
    }

    /// CRED.5 (d), T-CRED-24, OQ-CRED-2 (a): the works pass's next releases. A had record's held release its files don't name
    /// (`mb:rel-wi`, a hand's pick) is asked as the library's are, at the same pace; a release asked by 0.17 whose credits were never
    /// kept is due again, after those never asked. Red first: held releases weren't read, and 0.17's were never asked again.
    #[test]
    fn the_works_pass_asks_held_releases_and_017s_again() {
        let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<std::collections::HashSet<String>>();
        let all: Vec<String> = ["rel-all", "rel-017", "rel-wi"].map(String::from).to_vec();
        let asked = set(&["rel-all", "rel-017"]);
        assert_eq!(due_releases(&all, &asked, &set(&["rel-017"]), 10), ["rel-wi", "rel-017"], "the held release first, 0.17's again");
        assert_eq!(due_releases(&all, &asked, &set(&[]), 10), ["rel-wi"], "one asked with its credits kept is not due");
        assert_eq!(due_releases(&all, &asked, &set(&["rel-017"]), 1), ["rel-wi"], "at the same pace: the batch");
    }

    /// A release of Brahms' piano works played by Claudio Arrau, as MusicBrainz answers the works' question (cut down:
    /// two discs, three tracks, one without a work).
    fn arrau() -> Value {
        serde_json::from_str(include_str!("../../../../tests/fixtures/musicbrainz-release-works.json")).unwrap()
    }

    #[test]
    fn a_release_gives_its_works_composers_performers_genres_and_links() {
        let r = release_of(&arrau());
        assert_eq!(r.stored.genres, ["classical", "romantic"]);
        assert_eq!(r.stored.discogs, ["release:1234567", "master:76543"]);
        assert_eq!(r.works.len(), 2);
        let sonata = &r.works[0];
        assert_eq!((sonata.mbid.as_str(), sonata.title.as_str()), ("w-sonata-3", "Piano Sonata no. 3 in F minor, op. 5"));
        assert_eq!(sonata.composers, [Person { mbid: "a-brahms".into(), name: "Johannes Brahms".into(), sort_name: Some("Brahms, Johannes".into()) }]);
        // Two tracks perform works, the encore none: only those kept. The fixture's are whole works: no parent.
        assert_eq!(r.stored.tracks.len(), 2);
        assert!(r.works.iter().all(|w| w.parent.is_none()));
        assert!(r.stored.with_parents);
        assert_eq!(r.stored.tracks[0], TrackWorks { recording: Some("rec-1".into()), disc: 1, position: 1, works: vec!["w-sonata-3".into()] });
        assert_eq!((r.stored.tracks[1].disc, r.stored.tracks[1].position), (2, 1));
        // The conductor first, then the orchestra, then the soloist; Brahms, credited, composed the works: no performer.
        let shown: Vec<(&str, Role)> = r.stored.performers.iter().map(|p| (p.name.as_str(), p.role)).collect();
        assert_eq!(shown, [("Bernard Haitink", Role::Conductor), ("Royal Concertgebouw Orchestra", Role::Orchestra), ("Claudio Arrau", Role::Soloist)]);
        assert!(r.stored.performed);
    }

    #[test]
    fn a_composer_credited_alone_performs_nothing_by_that() {
        // As a pop album whose songs link to works its artist composed: works and composers, nobody performing.
        let v = serde_json::json!({
            "artist-credit": [{ "name": "Moby", "artist": { "id": "a-moby", "name": "Moby" } }],
            "media": [{ "position": 1, "tracks": [{ "position": 1, "recording": { "id": "r1", "relations": [
                { "type": "performance", "target-type": "work", "work": { "id": "w1", "title": "Porcelain", "relations": [
                    { "type": "composer", "target-type": "artist", "direction": "backward", "artist": { "id": "a-moby", "name": "Moby", "sort-name": "Moby" } }
                ] } }
            ] } }] }]
        });
        let r = release_of(&v);
        assert_eq!(r.works[0].composers[0].mbid, "a-moby");
        assert!(!r.stored.performed);
        assert!(r.stored.performers.is_empty());
        // Another artist credited performs.
        let mut v = v;
        v["artist-credit"] = serde_json::json!([{ "name": "Moby", "artist": { "id": "a-moby", "name": "Moby" } }, { "name": "Budapest Art Orchestra", "artist": { "id": "a-bao", "name": "Budapest Art Orchestra" } }]);
        let r = release_of(&v);
        assert!(r.stored.performed);
        assert_eq!(r.stored.performers[0].name, "Budapest Art Orchestra");
    }

    #[test]
    fn a_kept_release_reads_back() {
        let r = release_of(&arrau());
        let back: Stored = serde_json::from_str(&serde_json::to_string(&r.stored).unwrap()).unwrap();
        assert_eq!(back, r.stored);
        assert_eq!(serde_json::from_str::<Stored>("{}").unwrap(), Stored::default(), "an empty row reads as nothing found");
    }

    #[test]
    fn a_movement_knows_its_work_and_its_number_there() {
        // As MusicBrainz answers the works' question (cut down from Kleiber's Fifth): two movements, the first also
        // arranged by another (a work relation forward), the second's parent without an ordering key.
        let v = serde_json::json!({ "media": [{ "position": 1, "tracks": [
            { "position": 1, "recording": { "id": "r1", "relations": [
                { "type": "performance", "target-type": "work", "direction": "forward", "work": { "id": "w-5-1", "title": "Symphony no. 5 in C minor, op. 67: I. Allegro con brio", "relations": [
                    { "type": "composer", "target-type": "artist", "direction": "backward", "artist": { "id": "a-lvb", "name": "Ludwig van Beethoven", "sort-name": "Beethoven, Ludwig van" } },
                    { "type": "arrangement", "target-type": "work", "direction": "forward", "work": { "id": "w-liszt", "title": "Symphony no. 5, S. 464 no. 5: I." } },
                    { "type": "parts", "target-type": "work", "direction": "backward", "ordering-key": 1, "attributes": ["movement"], "work": { "id": "w-5", "title": "Symphony no. 5 in C minor, op. 67" } }
                ] } }
            ] } },
            { "position": 2, "recording": { "id": "r2", "relations": [
                { "type": "performance", "target-type": "work", "direction": "forward", "work": { "id": "w-5-2", "title": "Symphony no. 5 in C minor, op. 67: II. Andante con moto", "relations": [
                    { "type": "parts", "target-type": "work", "direction": "backward", "work": { "id": "w-5", "title": "Symphony no. 5 in C minor, op. 67" } }
                ] } }
            ] } }
        ] }] });
        let r = release_of(&v);
        assert_eq!(r.works[0].parent, Some(Parent { mbid: "w-5".into(), title: "Symphony no. 5 in C minor, op. 67".into(), number: Some(1) }));
        assert_eq!(r.works[1].parent.as_ref().map(|p| (p.mbid.as_str(), p.number)), Some(("w-5", None)));
        // A whole work's own parts (forward) are not its parent.
        let whole = serde_json::json!([{ "type": "parts", "direction": "forward", "ordering-key": 1, "work": { "id": "w-5-1", "title": "I." } }]);
        assert_eq!(parent_of("w-5", &whole), None);
    }

    #[test]
    fn a_performance_name_is_its_person_from_either_side() {
        let aphex = serde_json::json!({ "name": "Aphex Twin", "relations": [
            { "type": "is person", "direction": "backward", "artist": { "id": "rdj", "name": "Richard D. James" } },
            { "type": "member of band", "direction": "backward", "artist": { "id": "x", "name": "X" } }
        ] });
        assert_eq!(persons_of("aphex", &aphex), [("aphex".to_string(), "rdj".to_string(), "Richard D. James".to_string())]);
        let rdj = serde_json::json!({ "name": "Richard D. James", "relations": [
            { "type": "is person", "direction": "forward", "artist": { "id": "aphex", "name": "Aphex Twin" } },
            { "type": "is person", "direction": "forward", "artist": { "id": "afx", "name": "AFX" } }
        ] });
        let found = persons_of("rdj", &rdj);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], ("aphex".to_string(), "rdj".to_string(), "Richard D. James".to_string()));
    }

    #[test]
    fn a_name_is_shown_in_latin_letters() {
        assert_eq!(latin("Johannes Brahms", None, Some("Brahms, Johannes")), "Johannes Brahms");
        assert_eq!(latin("Béla Bartók", None, None), "Béla Bartók", "accents are Latin");
        assert_eq!(latin("ሙላቱ አስታጥቄ", None, Some("Astatke, Mulatu")), "Mulatu Astatke", "the sort name turned round");
        assert_eq!(latin("ሙላቱ አስታጥቄ", Some("Mulatu Astatke"), Some("ሙላቱ አስታጥቄ")), "Mulatu Astatke", "as credited");
        assert_eq!(latin("Пётр Ильич Чайковский", None, Some("Чайковский, Пётр Ильич")), "Пётр Ильич Чайковский", "nothing in Latin letters: as it is");
    }
}
