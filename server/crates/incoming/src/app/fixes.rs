//! Health's fixes (0.9.7, the owner: every metadata problem gets a proposed fix with its source; core facts are written
//! into the files after an administrator approves, never before): what a finding's album would get, from where, and
//! how sure that is. Applied one at a time or every certain one at once: written into the tracks' tags (the audio
//! untouched, through `retag::rewrite`'s checked copy), the values before kept for Undo, the album read again at once.
//!
//! - **Year**: MusicBrainz's first release date of the album's release (the original years kept, `originals`).
//! - **Genre**: the album's strongest genre among the library's words (`app::words`); certain where two sources say it.
//! - **Album artist, MusicBrainz ids**: from a match with MusicBrainz's releases (`app::matching`), certain where every
//!   track is within 2 s and has its title.

use cratarr_domain::ids::FolderKey;
use std::path::PathBuf;

use anyhow::{Context, Result};

use cratarr_base::{app::fixes_base::Choice, app::fixes_base::Fix};
pub(crate) use cratarr_base::app::fixes_base::values;
use super::incoming_host::IncomingHost;

/// The files a fix of an album writes: every copy's, or the copy `at` alone.
fn track_paths(served: &cratarr_served::serve::Serve, album: &str, at: Option<&(i64, String)>) -> Result<Vec<PathBuf>> {
    Ok(cratarr_base::app::renumber_base::files_in(served, album, at)?.into_iter().map(|t| t.path).collect())
}

/// The fixes of a finding (`library:year`, `library:genre`, `library:album-artist`, `library:musicbrainz`), for each of
/// its albums that has one, the certain first. Blocking parts apart.
pub async fn of_finding(app: &dyn IncomingHost, key: &str, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<Fix>> {
    // Tracks shorter than their length (0.9.14): a fix a track.
    let served = app.served().clone().context("Cratarr's own library is not open")?;
    if key.starts_with("files:") {
        let k = key.to_string();
        return cratarr_core::run::spawn_blocking(move || super::length_fixes::of_finding(&served, &k)).await?;
    }
    let (s, k) = (served.clone(), key.to_string());
    // Year and genre from what is kept; album artist and MusicBrainz ids from a match (`matching`), its albums here.
    // Every library in use's albums, as Health finds them (the owner, 2026-11-02).
    let (mut fixes, to_match) = cratarr_core::run::spawn_blocking(move || -> Result<(Vec<Fix>, Vec<String>)> {
        let lacking: Vec<cratarr_store::serve::library::Lacks> = s.library.lacking()?;
        let ids = |pick: fn(&cratarr_store::serve::library::Lacks) -> bool| lacking.iter().filter(|r| pick(r)).map(|r| r.id.clone()).collect::<Vec<_>>();
        Ok(match k.as_str() {
            "library:year" => (year_fixes(&s, lacking.iter().filter(|r| r.year).map(|r| r.id.as_str()), None)?, Vec::new()),
            "library:genre" => (genre_fixes(&s, lacking.iter().filter(|r| r.genre).map(|r| r.id.as_str()), None)?, Vec::new()),
            "library:album-artist" => (Vec::new(), ids(|r| r.album_artist)),
            "library:musicbrainz" => (Vec::new(), ids(|r| r.musicbrainz)),
            "library:rules" => (ruled_albums(&s)?.iter().filter_map(|a| rule_fix(&s, a, None).transpose()).collect::<Result<Vec<_>>>()?, Vec::new()),
            _ => (Vec::new(), Vec::new()),
        })
    })
    .await??;
    if !to_match.is_empty() {
        fixes.extend(cratarr_requests::app::matching::fixes(&served, key, to_match, None, acting).await?);
    }
    // Missing genres and years: Discogs' facts as kept (SCENARIOS-CRED CRED.21; the owner's 04:43 rule: a GET asks no source). The
    // one scheduled Discogs job reads the records that show none (CRED.11 (g), T-CRED-28), and what it keeps shows here.
    fixes.sort_by(|a, b| (a.certainty != cratarr_domain::release_match::Certainty::Certain).cmp(&(b.certainty != cratarr_domain::release_match::Certainty::Certain)).then_with(|| a.id.cmp(&b.id)));
    Ok(fixes)
}

/// The fix of each album without a year whose release MusicBrainz dated: its first release's year, as `date`.
fn year_fixes<'a>(served: &cratarr_served::serve::Serve, albums: impl Iterator<Item = &'a str>, at: Option<&(i64, String)>) -> Result<Vec<Fix>> {
    let years = served.userdata.original_years()?;
    let mut out = Vec::new();
    for album in albums {
        let Some((release, _, _)) = served.library.album_names(album)? else { continue };
        // MusicBrainz's first release date, else Discogs' master's year (0.9.8).
        let (year, source, certainty, why) = match release.as_ref().and_then(|r| years.get(r)) {
            Some(y) => (*y, "MusicBrainz", cratarr_domain::release_match::Certainty::Certain, "Its release's first release date on MusicBrainz"),
            None => match cratarr_records::app::discogs_facts::album_kept(served, album)?.and_then(|f| f.year) {
                Some(y) => (y, "Discogs", cratarr_domain::release_match::Certainty::Likely, "Its master's year on Discogs"),
                None => continue,
            },
        };
        let paths = track_paths(served, album, at)?;
        out.push(Fix {
            id: format!("year:{album}"),
            album: album.to_string(),
            field: "year",
            from: None,
            to: year.to_string(),
            source: source.into(),
            certainty,
            why: why.into(),
            writes: paths.into_iter().map(|p| (p, vec![("date", Some(year.to_string()))])).collect(),
            candidates: Vec::new(),
        });
    }
    Ok(out)
}

/// The fix of each album without a genre that the library's words give one: its strongest genre, certain where two
/// sources or more say it.
fn genre_fixes<'a>(served: &cratarr_served::serve::Serve, albums: impl Iterator<Item = &'a str>, at: Option<&(i64, String)>) -> Result<Vec<Fix>> {
    use cratarr_base::app::words::store::Kind;
    let stored = cratarr_base::app::words::stored(served)?;
    let mut out = Vec::new();
    for album in albums {
        let Some(found) = stored.records.get(album) else { continue };
        let of = move |kind: Kind| found.kinds.iter().filter(move |k| k.kind == kind).flat_map(move |k| k.words.iter().map(move |w| (kind, w)));
        let Some((_, best)) = of(Kind::Genre).next() else { continue };
        let paths = track_paths(served, album, at)?;
        let said = |w: &cratarr_base::app::words::store::Word| names(&w.sources.iter().map(|s| s.name().to_string()).collect::<Vec<_>>());
        let sources = said(best);
        let candidates: Vec<Choice> = of(Kind::Genre)
            .chain(of(Kind::Style))
            .map(|(kind, w)| Choice { word: w.word.clone(), kind, source: said(w), certainty: if w.sources.len() >= 2 { cratarr_domain::release_match::Certainty::Certain } else { cratarr_domain::release_match::Certainty::Likely } })
            .collect();
        out.push(Fix {
            id: format!("genre:{album}"),
            album: album.to_string(),
            field: "genre",
            from: None,
            to: best.word.clone(),
            source: sources.clone(),
            certainty: if best.sources.len() >= 2 { cratarr_domain::release_match::Certainty::Certain } else { cratarr_domain::release_match::Certainty::Likely },
            why: format!("The genre {sources} give it most"),
            writes: paths.into_iter().map(|p| (p, vec![("genre", Some(best.word.clone()))])).collect(),
            candidates,
        });
    }
    Ok(out)
}

/// The albums whose files' genres or artists a rule names otherwise (0.9.7): the files' tags as the catalogue read
/// them, each split by its library's encoding (OQ-GEN-22), held against the install's aliases. None without aliases.
pub fn ruled_albums(served: &cratarr_served::serve::Serve) -> Result<Vec<String>> {
    let rules = served.rules();
    if rules.install().genre_aliases.is_empty() && rules.install().artist_aliases.is_empty() {
        return Ok(Vec::new());
    }
    let cat = served.catalogue();
    let mut places = Vec::new();
    for (folder, rel, name, value) in cat.tag_values(&["genre", "artist", "albumartist"])? {
        let (parts, aliases) = parts_of(rules.encoding(FolderKey::of_row(folder)), rules.install(), &name, &value);
        if parts.iter().any(|v| cratarr_domain::list_values::aliased(v, aliases) != v.trim()) {
            places.push((folder, rel));
        }
    }
    served.library.albums_of_files(&places)
}

/// A value of `field` in its parts as its library writes them (the core's one rule, `list_values::parts`: a genre by the one
/// split, artists by the library's artist separators), with the aliases that name them.
fn parts_of<'r>(encoding: &cratarr_domain::list_values::Encoding, rules: &'r cratarr_domain::list_values::Rules, field: &str, value: &str) -> (Vec<String>, &'r [cratarr_domain::list_values::Alias]) {
    let aliases = if field == "genre" { &rules.genre_aliases } else { &rules.artist_aliases };
    (cratarr_domain::list_values::parts(encoding, field, value), aliases)
}

/// An album's rule fix: its tracks' genres and artists as the rules name them, where any differs (each value split as
/// its library splits it, aliased, written joined by "; "); certain, the rules being the administrator's own.
pub fn rule_fix(served: &cratarr_served::serve::Serve, album: &str, at: Option<&(i64, String)>) -> Result<Option<Fix>> {
    let rules = served.rules();
    if rules.install().genre_aliases.is_empty() && rules.install().artist_aliases.is_empty() {
        return Ok(None);
    }
    let names = ["genre", "artist", "albumartist"];
    let (mut writes, mut said) = (Vec::new(), Vec::<String>::new());
    for track in cratarr_base::app::renumber_base::files_in(served, album, at)? {
        let encoding = rules.encoding(FolderKey::of_row(track.place.0));
        let now = values(&track.path, &names)?;
        let mut set = Vec::new();
        for (name, value) in names.iter().zip(now) {
            let Some(value) = value else { continue };
            let (parts, aliases) = parts_of(encoding, rules.install(), name, &value);
            let named: Vec<String> = parts.iter().map(|p| cratarr_domain::list_values::aliased(p, aliases)).collect();
            if named.iter().zip(&parts).any(|(n, p)| n != p.trim()) {
                for (n, p) in named.iter().zip(&parts).filter(|(n, p)| *n != p.trim()) {
                    let line = format!("{} → {n}", p.trim());
                    if !said.contains(&line) {
                        said.push(line);
                    }
                }
                set.push((*name, Some(cratarr_domain::list_values::dedupe(named).join("; "))));
            }
        }
        if !set.is_empty() {
            writes.push((track.path, set));
        }
    }
    let Some((first, rest)) = said.split_first() else { return Ok(None) };
    let (from, to) = first.split_once(" → ").map(|(f, t)| (f.to_string(), t.to_string())).unwrap_or_default();
    Ok(Some(Fix {
        id: format!("rule:{album}"),
        album: album.to_string(),
        field: "rule",
        from: Some(from),
        to,
        source: "Rule".into(),
        certainty: cratarr_domain::release_match::Certainty::Certain,
        why: if rest.is_empty() { format!("Rule: {first}") } else { format!("Rules: {first}, {}", rest.join(", ")) },
        writes,
        candidates: Vec::new(),
    }))
}

/// Sources as said: "MusicBrainz", "MusicBrainz and Discogs", "MusicBrainz, Discogs and Last.fm".
fn names(sources: &[String]) -> String {
    let shown: Vec<&str> = sources
        .iter()
        .map(|s| match s.as_str() {
            "musicbrainz" => "MusicBrainz",
            "discogs" => "Discogs",
            "lastfm" => "Last.fm",
            "files" => "the files",
            "household" => "the shared tags",
            other => other,
        })
        .collect();
    match shown.split_last() {
        None => String::new(),
        Some((last, [])) => last.to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// Every fix one album has (0.9.7, Incoming's intake: what an arrival would get before it is kept), wherever it is: a
/// year, a genre, the album artist and MusicBrainz ids from a match, a cover where it has none (the first the cover
/// look finds; certain from the Cover Art Archive). And whether its match is still being looked for. `at`: the copy they are
/// for, as (catalogue folder, folder in it): what it lacks and its files alone, as the "Before adding" sheet says (Q20).
pub async fn of_album(app: &dyn IncomingHost, album: &str, at: Option<(i64, String)>, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<(Vec<Fix>, bool)> {
    of_album_only(app, album, None, at, acting, by).await
}

/// `of_album`, only the fields named (`year`, `genre`, `rule`, `albumartist`, `musicbrainz`, `cover`); all of them for
/// none.
async fn of_album_only(app: &dyn IncomingHost, album: &str, fields: Option<&[&str]>, at: Option<(i64, String)>, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<(Vec<Fix>, bool)> {
    let wants = |f: &str| fields.is_none_or(|fs| fs.contains(&f));
    let served = app.served().clone().context("Cratarr's own library is not open")?;
    let (s, a, place) = (served.clone(), album.to_string(), at.clone());
    let (rule, year, genre) = (wants("rule"), wants("year"), wants("genre"));
    let lacks = cratarr_core::run::spawn_blocking(move || match &place {
        Some((folder, dir)) => s.lacks_at(&a, FolderKey::of_row(*folder), dir),
        None => s.library.lacks_of(&a),
    })
    .await??;
    // Discogs' genres, styles and year for it as kept (CRED.21: no plan's read asks Discogs; the one scheduled Discogs job and the
    // record's open read it, as jobs).
    let (s, a, place) = (served.clone(), album.to_string(), at.clone());
    let (mut fixes, lacks) = cratarr_core::run::spawn_blocking(move || -> Result<(Vec<Fix>, Option<cratarr_store::serve::library::Lacks>)> {
        let Some(l) = lacks else { return Ok((Vec::new(), None)) };
        let mut out: Vec<Fix> = if rule { rule_fix(&s, &a, place.as_ref())?.into_iter().collect() } else { Vec::new() };
        if year && l.year {
            out.extend(year_fixes(&s, std::iter::once(a.as_str()), place.as_ref())?);
        }
        if genre && l.genre {
            out.extend(genre_fixes(&s, std::iter::once(a.as_str()), place.as_ref())?);
        }
        Ok((out, Some(l)))
    })
    .await??;
    let Some(l) = lacks else { return Ok((fixes, false)) };
    if wants("albumartist") && l.album_artist {
        fixes.extend(cratarr_requests::app::matching::fixes(&served, "library:album-artist", vec![album.to_string()], at.clone(), acting).await?);
    }
    if wants("musicbrainz") && l.musicbrainz {
        fixes.extend(cratarr_requests::app::matching::fixes(&served, "library:musicbrainz", vec![album.to_string()], at, acting).await?);
    }
    if wants("cover") && l.cover
        && let Some(cover_served) = app.served().clone()
        && let Ok(found) = super::covers::candidates(&cover_served, album, by).await
        && let Some(c) = found.candidates.first()
    {
        let size = c.width.zip(c.height).map(|(w, h)| format!(" · {w}×{h}")).unwrap_or_default();
        fixes.push(Fix {
            id: format!("cover:{album}"),
            album: album.to_string(),
            field: "cover",
            from: None,
            to: c.url.clone(),
            source: if c.from == "discogs" { "Discogs" } else { "Cover Art Archive" }.into(),
            certainty: if c.from == "coverartarchive" { cratarr_domain::release_match::Certainty::Certain } else { cratarr_domain::release_match::Certainty::Likely },
            why: format!("{}{size}", c.what),
            writes: Vec::new(),
            candidates: Vec::new(),
        });
    }
    let matching = served.account_for(acting).is_some_and(|a| cratarr_requests::app::matching::running(a.as_str()));
    Ok((fixes, matching))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Shared", never "household" (the owner, 2026-12-06; 0.18.11): a file's words name the shared tags so.
    #[test]
    fn a_files_words_say_the_shared_tags() {
        assert_eq!(names(&["household".into()]), "the shared tags");
        assert_eq!(names(&["musicbrainz".into(), "household".into()]), "MusicBrainz and the shared tags");
    }

    #[test]
    fn sources_are_said_as_a_list() {
        assert_eq!(names(&["musicbrainz".into()]), "MusicBrainz");
        assert_eq!(names(&["musicbrainz".into(), "discogs".into(), "lastfm".into()]), "MusicBrainz, Discogs and Last.fm");
        assert_eq!(names(&[]), "");
        // The tags everyone here shares (the point release's wording in docs/plans.md).
        assert_eq!(names(&["household".into(), "musicbrainz".into()]), "the shared tags and MusicBrainz");
    }
}
