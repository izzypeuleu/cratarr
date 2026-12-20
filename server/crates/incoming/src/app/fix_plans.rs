//! Health's fixes and an arrival's intake on the one path (decision 0092; the writers' map, 0.14): what Cratarr proposes
//! is reviewed on the sheet, the ticked written as one run in Changes to files, its Undo the run's.
//!
//! - `fix:<finding>` (`fix:library:year`): a finding's fixes, each record's fields now → proposed, with the source.
//! - `intake:<album>`: every fix one record would get before it is kept.
//!
//! Each field says how sure it is (certain ones come ticked, likely ones not: the owner's choice 2, 2026-11-01); a genre
//! offers what was found to choose from. A file's length is written whole, its original kept beside the journal; a
//! cover is fetched once ticked and kept in Cratarr's store as the record's chosen cover, an entry of the run whose Undo
//! puts back the cover shown before: no file changes (the owner, 2026-12-16: "Keep it in the store", "One run, one Undo").

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use serde::Deserialize;

use super::file_runs;
use cratarr_base::{app::file_runs_base::FieldOption, app::file_runs_base::PlanView, app::file_runs_base::Proposal};
use cratarr_base::app::fixes_base::Fix;
use super::incoming_host::IncomingHost;
use cratarr_store::{journal::FileWrite, journal::RunRecord};

/// A finding's fixes (`fix:<finding>`).
pub const FIX: &str = "fix";
/// A record's fixes before it is kept (`intake:<album>`).
pub const INTAKE: &str = "intake";

/// What the sheet chose, besides the records ticked: per record the fields ticked (none named: every field), and a
/// genre's words chosen among those offered.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export, rename = "FileChosen"))]
pub struct Chosen {
    #[serde(default)]
    pub fields: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub genres: HashMap<String, Vec<String>>,
}

/// Whether a kind of plan is one of these (`fix:…`, `intake:…`).
pub fn owns(kind: &str) -> bool {
    kind.split_once(':').is_some_and(|(k, rest)| (k == FIX || k == INTAKE) && !rest.is_empty())
}

/// Every fix is on the path.
fn on_path(_: &Fix) -> bool {
    true
}

/// The sheet's title: the finding's ("Missing years"), or the record's intake.
fn title_of(kind: &str) -> String {
    match kind.split_once(':') {
        Some((FIX, finding)) => cratarr_base::app::health_base::name_of(finding).to_string(),
        _ => "Before adding".to_string(),
    }
}

/// The copy an intake's plan is about, as (catalogue folder, folder in it): in library `from`, else the record's copy waiting.
/// With one id for every copy, the record's rows would be the kept copy's files. None for any other plan.
async fn copy_of(app: &dyn IncomingHost, kind: &str, from: Option<&str>) -> Result<Option<(i64, String)>> {
    let Some((INTAKE, album)) = kind.split_once(':') else { return Ok(None) };
    let (served, album, from) = (app.served().clone().context("Cratarr's own library is not open")?, album.to_string(), from.map(str::to_string));
    cratarr_core::run::spawn_blocking(move || served.waiting_copy(&album, from.as_deref())).await?
}

/// The fixes a plan proposes (`at`: for this copy alone), and whether more are still being looked for (a match with
/// MusicBrainz).
async fn fixes_of(app: &dyn IncomingHost, kind: &str, at: Option<(i64, String)>, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<(Vec<Fix>, bool)> {
    let (k, rest) = kind.split_once(':').context("Not a plan")?;
    let (fixes, making) = match k {
        FIX => {
            let making = matches!(rest, "library:album-artist" | "library:musicbrainz") && (acting).account().is_some_and(|a| cratarr_requests::app::matching::running(a.as_str()));
            (super::fixes::of_finding(app, rest, acting).await?, making)
        }
        _ => super::fixes::of_album(app, rest, at, acting, by).await?,
    };
    Ok((fixes.into_iter().filter(on_path).collect(), making))
}

/// What a plan's sheet shows of its fields besides old → new: how sure each is, and a genre's choices.
#[derive(Debug, Default)]
pub struct Notes {
    /// (album, tag) → certain or likely.
    certainty: HashMap<(String, String), cratarr_domain::release_match::Certainty>,
    /// album → a genre's choices.
    genres: HashMap<String, Vec<FieldOption>>,
}

/// The fixes as a proposal: each track's tags now (read again from its file) → what its fixes give, said where from.
/// Blocking.
pub fn proposal(served: &cratarr_served::serve::Serve, kind: &str, fixes: &[Fix], at: Option<&(i64, String)>) -> Result<(Proposal, Notes)> {
    let mut p = Proposal { kind: kind.to_string(), title: title_of(kind), ..Proposal::default() };
    let mut notes = Notes::default();
    let mut by_album: Vec<(String, Vec<&Fix>)> = Vec::new();
    for f in fixes {
        // A cover's: one entry of the record, at the copy it is about (else the one that plays first), its picture fetched once
        // ticked (`apply`) and kept in Cratarr's store by the run (`covers::keep_picked`), no file written.
        if f.field == "cover" {
            let Some((_, artist, title)) = served.library.album_names(&f.album)? else { continue };
            let Some(copy) = super::covers::copies(served, &f.album, at)?.into_iter().next() else { continue };
            if !p.records.iter().any(|r| r.album == f.album) {
                p.records.push(RunRecord { album: f.album.clone(), title, artist });
            }
            notes.certainty.insert((f.album.clone(), "cover".into()), f.certainty);
            p.files.push(FileWrite {
                album: f.album.clone(),
                path: copy.dir,
                track: None,
                before: vec![("cover".into(), f.from.clone().into_iter().collect())],
                after: vec![("cover".into(), vec![f.to.clone()])],
                from: vec![("cover".into(), f.source.clone())],
                undone: false,
                whole: Some(cratarr_store::journal::Whole { op: super::covers::PICK.into(), ms: None, kept: None, planned: String::new(), wrote: None }),
            });
            continue;
        }
        // A length's: its file written whole.
        if super::length_fixes::FIELDS.contains(&f.field) {
            if let Some(w) = super::length_fixes::file_write(served, f)? {
                if !p.records.iter().any(|r| r.album == w.album)
                    && let Some((_, artist, title)) = served.library.album_names(&w.album)?
                {
                    p.records.push(RunRecord { album: w.album.clone(), title, artist });
                }
                notes.certainty.insert((w.album.clone(), w.after[0].0.clone()), f.certainty);
                p.files.push(w);
            }
            continue;
        }
        match by_album.iter_mut().find(|(a, _)| *a == f.album) {
            Some((_, v)) => v.push(f),
            None => by_album.push((f.album.clone(), vec![f])),
        }
    }
    for (album, fixes) in by_album {
        let Some((_, artist, title)) = served.library.album_names(&album)? else { continue };
        let names: HashMap<std::path::PathBuf, String> = cratarr_base::app::renumber_base::files_in(served, &album, at).map(|t| t.into_iter().map(|t| (t.path, t.title)).collect()).unwrap_or_default();
        // Per file, every fix's tags, in the order the fixes come.
        let mut files: Vec<(std::path::PathBuf, Vec<(String, Vec<String>)>, Vec<(String, String)>)> = Vec::new();
        for f in &fixes {
            for (path, set) in &f.writes {
                let at = match files.iter().position(|(p, ..)| p == path) {
                    Some(i) => i,
                    None => {
                        files.push((path.clone(), Vec::new(), Vec::new()));
                        files.len() - 1
                    }
                };
                for (tag, value) in set {
                    let (_, after, from) = &mut files[at];
                    after.retain(|(n, _)| n != tag);
                    after.push((tag.to_string(), value.iter().cloned().collect()));
                    from.retain(|(n, _)| n != tag);
                    from.push((tag.to_string(), f.source.clone()));
                    notes.certainty.insert((album.clone(), tag.to_string()), f.certainty);
                }
            }
            if f.field == "genre" && !f.candidates.is_empty() {
                notes.genres.insert(
                    album.clone(),
                    f.candidates.iter().map(|c| FieldOption { value: c.word.clone(), kind: Some(c.kind), from: c.source.clone(), certainty: c.certainty }).collect(),
                );
            }
        }
        let mut any = false;
        for (path, after, from) in files {
            let tags: Vec<&str> = after.iter().map(|(n, _)| n.as_str()).collect();
            let now = file_runs::fields_of(&path, &tags)?;
            let before: Vec<(String, Vec<String>)> = after.iter().map(|(n, _)| (n.clone(), now.get(n).cloned().unwrap_or_default())).collect();
            // Only what differs from what the file holds.
            let differs: Vec<usize> = (0..after.len()).filter(|&i| cratarr_base::app::file_runs_base::flat(&before[i].1) != cratarr_base::app::file_runs_base::flat(&after[i].1)).collect();
            if differs.is_empty() {
                continue;
            }
            any = true;
            let pick = |v: &[(String, Vec<String>)]| differs.iter().map(|&i| v[i].clone()).collect::<Vec<_>>();
            let from = from.into_iter().filter(|(n, _)| differs.iter().any(|&i| after[i].0 == *n)).collect();
            let track = names.get(&path).cloned();
            p.files.push(FileWrite { album: album.clone(), path, track, before: pick(&before), after: pick(&after), from, undone: false, whole: None });
        }
        if any {
            p.records.push(RunRecord { album, title, artist });
        }
    }
    Ok((p, notes))
}

/// The review sheet of a plan: its records' fields, how sure each is, a genre's choices; `making` while a match is still
/// looked for (the sheet asks again).
pub async fn plan<H: IncomingHost>(app: &Arc<H>, kind: &str, from: Option<&str>, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<PlanView> {
    plan_on(&**app, kind, from, acting, by).await
}

/// The plans whose finding 0.18 no longer raises, refused whole as quiet (HS01 RI.2, GEN.58): "MusicBrainz ids missing" is gone, and
/// writing its ids into files waits for 0.19's writeback.
fn quiet(kind: &str) -> bool {
    kind == "fix:library:musicbrainz"
}

/// `plan`, on its host.
async fn plan_on(app: &dyn IncomingHost, kind: &str, from: Option<&str>, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<PlanView> {
    anyhow::ensure!(!quiet(kind), "{}", super::incoming::QUIET);
    let at = copy_of(app, kind, from).await?;
    let (fixes, making) = fixes_of(app, kind, at.clone(), acting, by).await?;
    let (k, served) = (kind.to_string(), app.served().clone().context("Cratarr's own library is not open")?);
    let (p, notes) = cratarr_core::run::spawn_blocking(move || proposal(&served, &k, &fixes, at.as_ref())).await??;
    let mut view = cratarr_base::app::file_runs_base::view(app.served().as_deref(), &p.kind, &p.title, &p.records, &p.files, false);
    for r in &mut view.records {
        for f in &mut r.fields {
            f.certainty = notes.certainty.get(&(r.album.clone(), f.field.clone())).copied();
            if f.field == "genre" {
                f.options = notes.genres.get(&r.album).cloned().unwrap_or_default();
            }
        }
    }
    view.making = making;
    Ok(view)
}

/// The ticked records written (an administrator's yes on the sheet): only the fields ticked of each, a genre as chosen,
/// each record set aside where it is no longer what the sheet showed (its stamp). A run on the one path.
pub async fn apply<H: IncomingHost>(app: &Arc<H>, kind: &str, from: Option<&str>, albums: Vec<String>, stamps: Option<HashMap<String, String>>, chosen: Chosen, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<cratarr_base::app::file_runs_base::Status> {
    apply_on(app.clone(), kind, from, albums, stamps, chosen, acting, by).await
}

/// `apply`, on its host.
async fn apply_on(app: Arc<dyn IncomingHost>, kind: &str, from: Option<&str>, albums: Vec<String>, stamps: Option<HashMap<String, String>>, chosen: Chosen, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<cratarr_base::app::file_runs_base::Status> {
    anyhow::ensure!(!quiet(kind), "{}", super::incoming::QUIET);
    anyhow::ensure!(!albums.is_empty(), "No records ticked");
    anyhow::ensure!(!file_runs::busy(app.journal(), kind), "Already writing");
    let at = copy_of(&*app, kind, from).await?;
    let (fixes, _) = fixes_of(&*app, kind, at.clone(), acting, by.clone()).await?;
    found_on(app, kind, at, fixes, albums, stamps, chosen, acting, by).await
}

/// `apply` once its lookups are done: the plan's fixes as found (`at`: for this copy alone), the ticked records written as `apply`
/// writes them.
pub async fn apply_found<H: IncomingHost>(
    app: &Arc<H>,
    kind: &str,
    at: Option<(i64, String)>,
    fixes: Vec<Fix>,
    albums: Vec<String>,
    stamps: Option<HashMap<String, String>>,
    chosen: Chosen,
    acting: &cratarr_core::serve::who::Acting,
    by: cratarr_outside::app::outside::By,
) -> Result<cratarr_base::app::file_runs_base::Status> {
    found_on(app.clone(), kind, at, fixes, albums, stamps, chosen, acting, by).await
}

/// `apply_found`, on its host.
async fn found_on(
    app: Arc<dyn IncomingHost>,
    kind: &str,
    at: Option<(i64, String)>,
    fixes: Vec<Fix>,
    albums: Vec<String>,
    stamps: Option<HashMap<String, String>>,
    chosen: Chosen,
    acting: &cratarr_core::serve::who::Acting,
    by: cratarr_outside::app::outside::By,
) -> Result<cratarr_base::app::file_runs_base::Status> {
    // A genre's words, each among those its fix offered.
    for (album, words) in &chosen.genres {
        let offered: Vec<&str> =
            fixes.iter().filter(|f| f.album == *album && f.field == "genre").flat_map(|f| f.candidates.iter().map(|c| c.word.as_str()).chain([f.to.as_str()])).collect();
        if let Some(w) = words.iter().find(|w| !offered.iter().any(|o| o.eq_ignore_ascii_case(w.trim()))) {
            anyhow::bail!("{w} was not found for it");
        }
    }
    let (k, served, copy) = (kind.to_string(), app.served().clone().context("Cratarr's own library is not open")?, at);
    let s = served.clone();
    let p = cratarr_core::run::spawn_blocking(move || -> Result<Proposal> {
        let (p, _) = proposal(&s, &k, &fixes, copy.as_ref())?;
        let mut p = cratarr_base::app::file_runs_base::ticked(p, &albums, stamps.as_ref());
        choose(&mut p, &chosen);
        Ok(p)
    })
    .await??;
    let mut p = p;
    // A cover ticked: its picture fetched once and kept beside the journal, for the run to keep in Cratarr's store (a record's
    // that cannot be is set aside).
    let is_pick = |f: &FileWrite| f.whole.as_ref().is_some_and(|w| w.op == super::covers::PICK);
    let mut set_aside = Vec::new();
    for f in p.files.iter_mut().filter(|f| is_pick(f)) {
        let url = f.after.first().and_then(|(_, v)| v.first()).cloned().unwrap_or_default();
        match super::covers::fetched(&served, &f.album, &url, by.clone()).await {
            Ok((kept, said)) => {
                f.after = vec![("cover".into(), vec![said])];
                if let Some(w) = f.whole.as_mut() {
                    w.kept = Some(kept);
                }
            }
            Err(e) => set_aside.push(cratarr_store::journal::RunFailed { album: f.album.clone(), title: None, artist: None, file: None, why: cratarr_store::app::error::plain(format!("{e:#}")) }),
        }
    }
    p.files.retain(|f| !(is_pick(f) && set_aside.iter().any(|x| x.album == f.album)));
    p.failed.extend(set_aside);
    anyhow::ensure!(!p.files.is_empty() || !p.failed.is_empty(), "Nothing to fix: look again");
    Ok(file_runs::start_on(app, p, acting))
}

/// The sheet's choices kept to: a record's fields ticked (the rest left as the file has them), a genre's chosen words.
fn choose(p: &mut Proposal, chosen: &Chosen) {
    for f in &mut p.files {
        if let Some(keep) = chosen.fields.get(&f.album) {
            let kept = |n: &String| keep.contains(n);
            f.before.retain(|(n, _)| kept(n));
            f.after.retain(|(n, _)| kept(n));
            f.from.retain(|(n, _)| kept(n));
        }
        if let Some(words) = chosen.genres.get(&f.album).filter(|w| !w.is_empty())
            && let Some((_, after)) = f.after.iter_mut().find(|(n, _)| n == "genre")
        {
            *after = words.iter().map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect();
        }
    }
    p.files.retain(|f| !f.after.is_empty());
    let left: Vec<&str> = p.files.iter().map(|f| f.album.as_str()).collect();
    p.records.retain(|r| left.contains(&r.album.as_str()) || p.failed.iter().any(|x| x.album == r.album));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn a_plan_is_named_by_its_kind() {
        assert!(owns("fix:library:year"));
        assert!(owns("intake:al-1"));
        assert!(!owns("fix:"));
        assert!(!owns("types"));
    }

    #[test]
    fn the_sheet_s_choices_are_what_is_written() {
        let file = |album: &str, after: Vec<(String, Vec<String>)>| FileWrite {
            album: album.into(),
            path: format!("/m/{album}.flac").into(),
            track: None,
            before: after.iter().map(|(n, _)| (n.clone(), Vec::new())).collect(),
            from: after.iter().map(|(n, _)| (n.clone(), "MusicBrainz".to_string())).collect(),
            after,
            undone: false,
            whole: None,
        };
        let mut p = Proposal {
            kind: "intake:al-1".into(),
            title: "Before adding".into(),
            records: vec![RunRecord { album: "al-1".into(), title: "A".into(), artist: "B".into() }, RunRecord { album: "al-2".into(), title: "C".into(), artist: "D".into() }],
            files: vec![
                file("al-1", vec![("date".into(), s(&["1998"])), ("genre".into(), s(&["Rock"]))]),
                file("al-2", vec![("date".into(), s(&["2001"]))]),
            ],
            failed: Vec::new(),
        };
        let chosen = Chosen {
            // al-1: only the genre, chosen as two; al-2: none of its fields, so it goes.
            fields: HashMap::from([("al-1".to_string(), s(&["genre"])), ("al-2".to_string(), Vec::new())]),
            genres: HashMap::from([("al-1".to_string(), s(&["Rock", " Krautrock "]))]),
        };
        choose(&mut p, &chosen);
        assert_eq!(p.files.len(), 1);
        assert_eq!(p.files[0].after, vec![("genre".to_string(), s(&["Rock", "Krautrock"]))]);
        assert_eq!(p.files[0].from, vec![("genre".to_string(), "MusicBrainz".to_string())]);
        assert_eq!(p.records.iter().map(|r| r.album.as_str()).collect::<Vec<_>>(), ["al-1"]);
    }
}
