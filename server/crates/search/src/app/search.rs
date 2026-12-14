//! One search, answered by kind (decision 0072): `GET /api/search?q=&kinds=&limit=` → `{ q, groups, top }`. Every
//! result in one shape (`Item`), what the panel opens as its `subject`, why it is there in `matched`. Cratarr's own
//! library: albums (by their tracks too), artists (by their albums too), tracks, genres; the account's playlists and
//! crates by their names and by the tracks in them (a track's title, artist or album); and what is not in the library
//! (point 7): the albums missing from its artists, and what Discover leaves out for the account; and (0.12, decision
//! 0086: works reachable) the classical works the library holds a recording of. `top` is every group merged by score,
//! a weight per kind (Meilisearch's federated search).

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::search_host::SearchHost;
use cratarr_rules::matcher::closeness;
use cratarr_core::search::words;

pub use cratarr_base::app::search_base::{Answer, Group, Item, Matched, SearchKind};

/// What a search may find, and how much each kind weighs in `top`.
const KINDS: [(SearchKind, f32); 16] = [
    (SearchKind::Artist, 1.0),
    (SearchKind::Album, 0.95),
    // The classical works (0.12, decision 0086: works reachable).
    (SearchKind::Work, 0.92),
    (SearchKind::Playlist, 0.9),
    (SearchKind::Crate, 0.85),
    (SearchKind::Track, 0.8),
    (SearchKind::Genre, 0.7),
    // The library's words of the other kinds (0.9.7, `app::words`).
    (SearchKind::Style, 0.68),
    (SearchKind::Mood, 0.66),
    (SearchKind::Tag, 0.64),
    // The labels (0.11, quick crates: a Label chip), the files' and Discogs'.
    (SearchKind::Label, 0.62),
    // What Cratarr knows of outside the library (0076, the indexed universe), surest first.
    (SearchKind::Missing, 0.6),
    (SearchKind::Requested, 0.58),
    (SearchKind::Spotify, 0.56),
    (SearchKind::Suggested, 0.54),
    (SearchKind::Excluded, 0.5),
];
/// The known-elsewhere kinds in the order an album shown in several is kept in the first (its reasons gathered there).
const KNOWN: [SearchKind; 5] = [SearchKind::Missing, SearchKind::Requested, SearchKind::Spotify, SearchKind::Suggested, SearchKind::Excluded];
/// Most a page of one kind (Show all) reaches into it.
const DEEPEST: usize = 2000;
/// Each group's most, unless asked for fewer (`limit`), and `top`'s.
pub const LIMIT: usize = 20;
const TOP: usize = 8;
/// Most tracks a search looks for in playlists and crates.
const DEEP: usize = 2000;
/// How long the missing albums are kept for search: reading them weighs the whole library against every discography.
const MISSING_KEEP: Duration = Duration::from_secs(60);
/// How long an account's crates, with their tracks, are kept for search: a query is asked again as it is typed, and
/// making every crate is the Crates page's work.
const CRATES_KEEP: Duration = Duration::from_secs(60);
/// Past this age, where the last making behind failed, a kept list is made again inline (M6): a refresh that keeps failing never
/// serves the old list for good, while an idle while's first search is still served at once.
const KEPT_MOST: Duration = Duration::from_secs(10 * 60);

/// What a search does with a kept list (M6): serves it; serves it and makes it again behind; makes it again inline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeptUse {
    Serve,
    Behind,
    Inline,
}

/// `KeptUse` of a list `age` old, kept `keep`, whose last making behind failed or not.
fn kept_use(age: Duration, keep: Duration, last_failed: bool) -> KeptUse {
    if age >= KEPT_MOST && last_failed {
        KeptUse::Inline
    } else if age >= keep {
        KeptUse::Behind
    } else {
        KeptUse::Serve
    }
}

/// Runs its closure when dropped, however a making ends, a panic too (M6): a making's mark is never left set, so its list is made
/// again; `std::thread::panicking` says a panic ended it.
struct OnDrop<F: FnMut()>(F);

impl<F: FnMut()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)()
    }
}

/// Takes a kept list's making mark: whether this caller makes it. One making at a time, behind (M6) and inline alike (0.18.1, the
/// stall of 2026-12-02: the first search after a start found no list, and every search while it was made made it again).
fn take_making(mark: &AtomicBool) -> bool {
    !mark.swap(true, Ordering::AcqRel)
}

type Members = Arc<Vec<(String, String, Vec<String>)>>;

/// Why a track found makes a list found: the field that holds the words (`track`, its title, best; then `artist`;
/// then `album`), how well, and its text.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    rank: (u8, u8),
    on: &'static str,
    text: String,
}

/// A found track's `Entry`: the first of its title, artist and album holding every word; its title where the words
/// are spread over them.
fn entry(title: String, artist: String, album: String, w: &[String]) -> Entry {
    for (rank, on, text) in [(3, "track", &title), (2, "artist", &artist), (1, "album", &album)] {
        if cratarr_core::search::matches(text, w) {
            return Entry { rank: (rank, closeness(text, w)), on, text: text.clone() };
        }
    }
    Entry { rank: (0, 0), on: "track", text: title }
}


/// A result's score (0.9.7, `search::rank`): a direct hit first, then how close its own name is (a whole name, whole
/// words, a start), then how much of its name the words make up, then its place in the order its source gave
/// (`at` of `of`). One found through what it holds (no word in its name) scores below 1, as `by_tracks` does.
fn score(title: &str, words: &[String], at: usize, of: usize) -> f32 {
    cratarr_rules::matcher::rank(title, words, at, of)
}

/// The library's words of one kind the words find (0.9.7, `app::words`), in the index's order, each with its score. A
/// genre or a style by its name or one of its aliases (0.12: one matcher, genre aliases, the hand-kept list, which
/// names Cratarr's styles too: "dnb" finds Drum and Bass); a mood, a tag or a label by its name.
fn word_hits<'a>(index: &'a [(&'static str, String, usize)], kind: &str, w: &[String]) -> Vec<(&'a (&'static str, String, usize), f32)> {
    let aliased = matches!(kind, "genre" | "style");
    let found: Vec<(&(&'static str, String, usize), Option<cratarr_rules::matcher::Name>)> = index
        .iter()
        .filter(|(k, ..)| *k == kind)
        .filter_map(|e| {
            if aliased {
                let name = cratarr_core::search::genre_name(&e.1);
                cratarr_core::search::matches_name(&name, w).then_some((e, Some(name)))
            } else {
                cratarr_core::search::matches(&e.1, w).then_some((e, None))
            }
        })
        .collect();
    let n = found.len();
    found
        .into_iter()
        .enumerate()
        .map(|(i, (e, name))| {
            let s = match &name {
                Some(name) => cratarr_core::search::rank_name(name, w, i, n),
                None => score(&e.1, w, i, n),
            };
            (e, s)
        })
        .collect()
}

/// The library's genres with the other names they go by (0.12: one matcher, genre aliases; `GET /api/genres/aliases`,
/// what the page's matcher is given as each genre's `aliases`), those with none left out: the genres the library reads
/// from its files and those its words name (`words::search_index`, the genre crates' and search's), as written there.
pub async fn genre_aliases<H: SearchHost>(app: &Arc<H>) -> anyhow::Result<BTreeMap<String, Vec<String>>> {
    genre_aliases_on(&**app).await
}

/// `genre_aliases`, on its host.
async fn genre_aliases_on(app: &dyn SearchHost) -> anyhow::Result<BTreeMap<String, Vec<String>>> {
    let Some(served) = app.served().clone() else { return Ok(BTreeMap::new()) };
    let cat = app.library().catalogue();
    cratarr_core::run::spawn_blocking(move || -> anyhow::Result<BTreeMap<String, Vec<String>>> {
        let mut genres: Vec<String> = served.library.genres()?.into_iter().map(|(g, _, _)| g).collect();
        match cratarr_base::app::words::search_index(&served, &cat, &std::collections::HashSet::new()) {
            Ok(index) => genres.extend(index.iter().filter(|(kind, ..)| *kind == "genre").map(|(_, g, _)| g.clone())),
            Err(e) => tracing::debug!("genre aliases: the library's words not read: {e:#}"),
        }
        Ok(cratarr_core::search::library_genre_aliases(genres.iter().map(String::as_str)))
    })
    .await?
}

fn matched_name(title: &str) -> Vec<Matched> {
    vec![Matched { on: "name", text: title.to_string(), count: None }]
}

fn matched(h: &cratarr_store::serve::read::Hit) -> Vec<Matched> {
    vec![Matched { on: h.on, text: h.text.clone(), count: h.count }]
}

/// Search's Labels (SCENARIOS-DC3 LBL.3, T-DC3-11): the labels here whose name the words find (or whose bare name the query's is:
/// "warp records" is Warp), each opening its page, counted by the viewer's set (`off`: the catalogue folders switched off) and listed
/// where something of it is in that set, or it has no record at all; "(n)" where two shown share a bare name (LBL.5); then the Listed
/// labels the house's kept facts name by a reference no label here holds, of a record in the set, each opened by its reference. Nothing
/// is made. The domain's rules decide which are found and listed and how each row reads (`wanted`, `search_rows`, `listed_rows`); search
/// reads what they need and scores the rows as its other groups. Blocking.
fn label_items(served: &cratarr_served::serve::Serve, q: &str, w: &[String], off: &[i64]) -> anyhow::Result<Vec<Item>> {
    let cat = served.catalogue();
    let wanted = |name: &str| cratarr_domain::label::wanted(name, q, cratarr_core::search::matches(name, w));
    let labels: Vec<cratarr_domain::label::InSet> = cat
        .labels_in_set(off)?
        .into_iter()
        .map(|l| cratarr_domain::label::InSet { wanted: wanted(&l.name), id: l.id, name: l.name, key: l.key, number: l.number, tied: l.tied, in_set: l.in_set })
        .collect();
    let item = |subject: String, title: String, sub: String, score: f32| Item {
        editions: None,
        number: None,
        // A label's row shows no artist picture (PIC.2 is the artists' rows).
        picture: None,
        kind: SearchKind::Label,
        album: None,
        album_id: None,
        album_type: None,
        album_secondary: Vec::new(),
        duration_secs: None,
        subject,
        matched: matched_name(&title),
        title,
        sub,
        cover: None,
        track: None,
        artist: None,
        bandcamp: None,
        known: Vec::new(),
        composers: Vec::new(),
        id: None,
        request: None,
        score,
    };
    let shown = cratarr_domain::label::search_rows(&labels);
    let n = shown.len();
    let mut out: Vec<Item> = shown.into_iter().enumerate().map(|(i, (at, row))| item(row.subject, row.title, row.sub, score(&labels[at].name, w, i, n))).collect();
    // Listed labels: by a reference no label here holds, named by the house's facts of a record in the viewer's set.
    let listed: Vec<cratarr_records::app::discogs_facts::ListedLabel> = cratarr_records::app::discogs_facts::listed_labels(served)?.iter().filter(|l| wanted(&l.name)).cloned().collect();
    if !listed.is_empty() {
        let records: Vec<i64> = listed.iter().filter_map(|l| cratarr_library::ids::record_number(&l.album)).collect();
        let in_set = cat.held_in_set(&records, off)?;
        let asked: Vec<(Option<cratarr_store::catalogue::records::Ref>, String)> = listed.iter().map(|l| (Some(cratarr_store::catalogue::records::Ref::new(l.source, "label", &l.id)), String::new())).collect();
        let held = cat.labels_shown(&asked)?;
        let facts: Vec<cratarr_domain::label::Listed> = listed
            .iter()
            .zip(held)
            .map(|(l, holder)| cratarr_domain::label::Listed {
                source: l.source.to_string(),
                id: l.id.clone(),
                name: l.name.clone(),
                held: holder.is_some(),
                in_set: cratarr_library::ids::record_number(&l.album).is_some_and(|r| in_set.contains(&r)),
            })
            .collect();
        for row in cratarr_domain::label::listed_rows(&facts) {
            let s = score(&row.title, w, n, n + 1);
            out.push(item(row.subject, row.title, row.sub, s));
        }
    }
    Ok(out)
}

/// The lines of the tracks the words name (title, artist, album), with why; none without Cratarr's own library.
async fn found_lines(served: Option<Arc<cratarr_served::serve::Serve>>, w: &[String]) -> anyhow::Result<HashMap<String, Entry>> {
    let Some(served) = served else { return Ok(HashMap::new()) };
    let words = w.to_vec();
    cratarr_core::run::spawn_blocking(move || -> anyhow::Result<HashMap<String, Entry>> {
        let cat = served.catalogue();
        Ok(served
            .library
            .songs_naming(&words, DEEP)?
            .into_iter()
            .filter_map(|(id, title, artist, album)| Some((cratarr_served::serve::playlists::line_of_song(cat, &id)?, entry(title, artist, album, &words))))
            .collect())
    })
    .await?
}

/// How many of a list's lines are tracks found, and the best of them (`Entry::rank`, the first among equals); none when
/// it has none.
fn holding<'a>(lines: impl IntoIterator<Item = &'a String>, deep: &HashMap<String, Entry>) -> Option<(u32, Entry)> {
    let mut best: Option<&Entry> = None;
    let mut n = 0;
    for e in lines.into_iter().filter_map(|l| deep.get(l)) {
        n += 1;
        if best.is_none_or(|b| e.rank > b.rank) {
            best = Some(e);
        }
    }
    best.map(|e| (n, e.clone()))
}

/// A list found by its tracks only: below every name that matches (those score 2 and up), more tracks higher.
fn by_tracks(count: u32, e: Entry) -> (f32, Vec<Matched>) {
    (1.0 - 1.0 / (1.0 + count as f32), vec![Matched { on: e.on, text: e.text, count: Some(count) }])
}

/// Why an album not in the library is there: its name holding the words, else its artist; its name where the words are
/// spread over both. Its closeness, the better of the two.
fn album_match(title: &str, artist: &str, w: &[String]) -> Option<(u8, Vec<Matched>)> {
    if !cratarr_core::search::matches(&format!("{title} {artist}"), w) {
        return None;
    }
    let close = closeness(title, w).max(closeness(artist, w));
    let on = if !cratarr_core::search::matches(title, w) && cratarr_core::search::matches(artist, w) { ("artist", artist) } else { ("name", title) };
    Some((close, vec![Matched { on: on.0, text: on.1.to_string(), count: None }]))
}

/// An album outside the library ranked as `search::rank` ranks a name: its name's or its artist's closeness, the typos
/// the one matched needs, then how much of it the words make up.
fn matched_rank(close: u8, matched: &[Matched], w: &[String], at: usize, of: usize) -> f32 {
    let text = matched.first().map_or("", |m| m.text.as_str());
    cratarr_rules::matcher::ranked(close, cratarr_core::search::typos(text, w), cratarr_rules::matcher::coverage(text, w), at, of)
}

/// An artist found: how many albums of their own; one with tracks only, no count (the device's the same, lib/deviceReads).
fn artist_line(albums: u32) -> String {
    match albums {
        0 => String::new(),
        1 => "1 album".to_string(),
        c => format!("{c} albums"),
    }
}

/// The missing records the words name, each by its record (`album:cratarr/al-<n>`, C53b), the best first, the newest among equals.
fn missing_items(list: &[cratarr_records::app::discover::Missing], w: &[String], marks: Option<&cratarr_base::app::requests_base::Marks>) -> Vec<Item> {
    let n = list.len();
    let mut out: Vec<Item> = list
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let (close, matched) = album_match(&m.title, &m.artist, w)?;
            Some(Item {
                editions: None,
                number: None, picture: None,
                kind: SearchKind::Missing,
                album: None,
                album_id: None,
                album_type: None,
                album_secondary: Vec::new(),
                duration_secs: None,
                // A list row no record holds (ENT.14 (e)) has no subject here: its open is by its references (the page's).
                subject: format!("album:{}/{}", cratarr_base::source::cratarr::KIND.id, m.record.as_deref()?),
                known: vec![format!("Missing from {}", m.artist)],
                composers: Vec::new(),
                id: None,
                title: m.title.clone(),
                sub: [Some(m.artist.clone()), m.year.map(|y| y.to_string())].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
                cover: Some(m.cover.clone()),
                track: None,
                artist: Some(m.artist.clone()),
                bandcamp: m.bandcamp.clone(),
                request: marks.and_then(|k| m.record.as_deref().and_then(cratarr_library::ids::record_number).and_then(|r| k.of_record(r))),
                score: matched_rank(close, &matched, w, i, n),
                matched,
            })
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

/// What Discover leaves out for the account that the words name: albums (`excluded:<key>`, Not interested or Hidden)
/// and artists (`excluded-artist:<their key>`, what Take back takes); and the artists it excluded everywhere, a kind of
/// their own (`excluded-everywhere:<their key>`, decision 0083: what DELETE /api/me/excluded-artists/{key} takes back).
/// The best first, the newest among equals.
fn excluded_items(
    albums: &[cratarr_records::app::discover::Excluded],
    artists: &[cratarr_records::app::discover::LeftOutArtist],
    everywhere: &[cratarr_store::userdata::ExcludedArtist],
    w: &[String],
) -> Vec<Item> {
    let n = albums.len() + artists.len() + everywhere.len();
    let mut out: Vec<Item> = albums
        .iter()
        .enumerate()
        .filter_map(|(i, x)| {
            let (close, matched) = album_match(&x.album, &x.artist, w)?;
            Some(Item {
                editions: None,
                number: None, picture: None,
                kind: SearchKind::Excluded,
                album: None,
                album_id: None,
                album_type: None,
                album_secondary: Vec::new(),
                duration_secs: None,
                subject: format!("excluded:{}", x.key),
                title: x.album.clone(),
                sub: if x.how == "hidden" { "Hidden" } else { "Not interested" }.to_string(),
                cover: x.cover.clone(),
                track: None,
                artist: Some(x.artist.clone()),
                bandcamp: None,
                known: Vec::new(),
                composers: Vec::new(),
                id: None,
                request: None,
                score: matched_rank(close, &matched, w, i, n),
                matched,
            })
        })
        .chain(artists.iter().enumerate().filter(|(_, a)| cratarr_core::search::matches(&a.artist, w)).map(|(i, a)| Item {
            editions: None,
            number: None, picture: None,
            kind: SearchKind::Excluded,
            album: None,
            album_id: None,
            album_type: None,
            album_secondary: Vec::new(),
            duration_secs: None,
            subject: format!("excluded-artist:{}", a.key),
            title: a.artist.clone(),
            sub: "Artist left out".to_string(),
            cover: None,
            track: None,
            artist: Some(a.artist.clone()),
            bandcamp: None,
            known: Vec::new(),
            composers: Vec::new(),
            id: None,
            request: None,
            score: score(&a.artist, w, i, n),
            matched: matched_name(&a.artist),
        }))
        .chain(everywhere.iter().enumerate().filter(|(_, a)| cratarr_core::search::matches(&a.name, w)).map(|(i, a)| Item {
            editions: None,
            number: None, picture: None,
            kind: SearchKind::Excluded,
            album: None,
            album_id: None,
            album_type: None,
            album_secondary: Vec::new(),
            duration_secs: None,
            subject: format!("excluded-everywhere:{}", a.key),
            title: a.name.clone(),
            sub: "Excluded everywhere".to_string(),
            cover: None,
            track: None,
            artist: Some(a.name.clone()),
            bandcamp: None,
            known: Vec::new(),
            composers: Vec::new(),
            id: None,
            request: None,
            score: score(&a.name, w, i, n),
            matched: matched_name(&a.name),
        }))
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

/// An album outside the library from one of the known-elsewhere lists, as search shows it.
fn known_item(kind: SearchKind, id: String, title: &str, artist: &str, year: Option<i32>, cover: Option<String>, why: &str, w: &[String], at: usize, of: usize) -> Option<Item> {
    let (close, matched) = album_match(title, artist, w)?;
    Some(Item {
        editions: None,
        number: None, picture: None,
        kind,
        album: None,
        album_id: None,
        album_type: None,
        album_secondary: Vec::new(),
        duration_secs: None,
        subject: format!("{kind}:{id}"),
        title: title.to_string(),
        sub: [Some(artist.to_string()), year.map(|y| y.to_string())].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
        cover,
        track: None,
        artist: Some(artist.to_string()),
        bandcamp: None,
        request: None,
        known: vec![why.to_string()],
        composers: Vec::new(),
        id: None,
        score: matched_rank(close, &matched, w, at, of),
        matched,
    })
}

/// One album once outside the library (0076): in the first known-elsewhere kind that has it, the reasons of every kind naming it
/// gathered there; a record by its id (`album_key`, C53b), so a missing record that is requested too is one row.
fn once_known(groups: &mut BTreeMap<SearchKind, Vec<Item>>) {
    let mut first: HashMap<String, (SearchKind, usize)> = HashMap::new();
    for kind in KNOWN {
        let Some(items) = groups.remove(&kind) else { continue };
        let mut kept: Vec<Item> = Vec::new();
        for item in items {
            let key = album_key(&item);
            if let Some((k, at)) = first.get(&key).copied() {
                let into = if k == kind { kept.get_mut(at) } else { groups.get_mut(&k).and_then(|g| g.get_mut(at)) };
                if let Some(into) = into {
                    for why in item.known {
                        if !into.known.contains(&why) {
                            into.known.push(why);
                        }
                    }
                }
                continue;
            }
            first.insert(key, (kind, kept.len()));
            kept.push(item);
        }
        groups.insert(kind, kept);
    }
}

/// A request found, as the known-elsewhere lists show it: by its record where it names one (`album:cratarr/al-<n>`, C53b: a
/// missing record it asks for is one row), else by its release group, else its id.
fn requested_item(r: &cratarr_store::userdata::Request, w: &[String], at: usize, of: usize) -> Option<Item> {
    let mut item = known_item(SearchKind::Requested, r.release_group.clone().unwrap_or_else(|| r.id.to_string()), &r.album, &r.artist, r.year, r.cover.clone(), "Requested", w, at, of)?;
    if let Some(record) = r.record {
        item.subject = format!("album:{}/{}", cratarr_base::source::cratarr::KIND.id, cratarr_library::ids::record(record));
    }
    Some(item)
}

/// What one album is, across the known-elsewhere lists: its record where the item names one (`album:cratarr/al-<n>`, C53b), else
/// its release group where one is known, else its names.
fn album_key(i: &Item) -> String {
    let id = i.subject.split_once(':').map_or("", |(_, id)| id);
    if i.subject.starts_with("album:") {
        return id.to_string();
    }
    let uuid = id.len() == 36 && id.chars().filter(|c| *c == '-').count() == 4;
    if uuid { id.to_string() } else { cratarr_domain::ids::AlbumKey::named(i.artist.as_deref().unwrap_or_default(), &i.title).as_str().to_string() }
}

/// The classical records the words find by their composers (0.10, the owner: "Brahms" finds the records where Brahms
/// is not the album artist, Arrau's, Schiff's), those found already (`have`, by id) left out: under the composer's
/// name, the composers' best first, each composer's records in the library's order.
fn by_composer(c: &cratarr_records::app::classical::Index, w: &[String], have: &std::collections::HashSet<String>) -> Vec<Item> {
    let named = c.composers_named(w);
    let n = named.len();
    // Below the records named by the words themselves, the composer's closeness among them.
    let by = named.iter().enumerate().map(|(i, composer)| (composer.albums.as_slice(), Matched { on: "composer", text: composer.name.clone(), count: None }, score(&composer.name, w, i, n) * 0.9));
    classical_hits(c, by, have)
}

/// The classical records the words find by their performers (SCENARIOS-PF PF.1: "Kempff" finds the records he plays, whoever the
/// album artist is): soloists, conductors, orchestras and ensembles as MusicBrainz names them; those found already (`have`, by id:
/// by name, by composer) left out (PF.2); only classical records keep performers (PF.3). Under the performer's name, just below
/// the composers' hits.
fn by_performer(c: &cratarr_records::app::classical::Index, w: &[String], have: &std::collections::HashSet<String>) -> Vec<Item> {
    let named = c.performers_named(w);
    let n = named.len();
    let by = named.iter().enumerate().map(|(i, (name, albums))| (*albums, Matched { on: "performer", text: name.to_string(), count: None }, score(name, w, i, n) * 0.85));
    classical_hits(c, by, have)
}

/// Classical records as album hits, each under what found it (`by`: the records, the match, its score), each once, those in
/// `have` left out; in `by`'s order, each one's records in the library's order.
fn classical_hits<'a>(c: &cratarr_records::app::classical::Index, by: impl Iterator<Item = (&'a [String], Matched, f32)>, have: &std::collections::HashSet<String>) -> Vec<Item> {
    let mut seen = have.clone();
    let mut out: Vec<Item> = Vec::new();
    for (albums, matched, score) in by {
        for id in albums {
            let Some(r) = c.records.get(id).filter(|r| r.classical) else { continue };
            if !seen.insert(id.clone()) {
                continue;
            }
            out.push(Item {
                editions: None,
                number: None, picture: None,
                kind: SearchKind::Album,
                album: None,
                album_id: None,
                album_type: None,
                album_secondary: Vec::new(),
                duration_secs: None,
                subject: format!("album:cratarr/{id}"),
                title: r.title.clone(),
                sub: [Some(r.artist.clone()), r.year.map(|y| y.to_string())].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
                cover: Some(format!("/api/albums/cratarr/{id}/cover")),
                track: None,
                artist: None,
                bandcamp: None,
                known: Vec::new(),
                composers: r.composers.clone(),
                id: None,
                request: None,
                score,
                matched: vec![matched.clone()],
            });
        }
    }
    out
}

/// The works the words name (0.12, decision 0086: works reachable; `subject` `work:<mbid>`): the top-level works the
/// library holds a recording of (`Index::top_works`), by their title (its catalogue number is in it: "op 67" is
/// "op. 67", the matcher's folding), with their composers' names as words too ("goldberg bach"). Ranked as
/// `search::rank` ranks the title and the names together, or the title alone where that ranks it higher; the most
/// recorded first among equals (the index's order, `at`). `matched` the title, or the composer where their name holds
/// the words and the title does not.
fn work_items(c: &cratarr_records::app::classical::Index, w: &[String]) -> Vec<Item> {
    let works = c.top_works();
    let n = works.len();
    let mut out: Vec<Item> = works
        .iter()
        .enumerate()
        .filter_map(|(i, x)| {
            let names = x.composers.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(" ");
            let text = format!("{} {names}", x.title);
            if !cratarr_core::search::matches(&text, w) {
                return None;
            }
            // The better of the two where the title is found (one the matcher only likens beside a direct hit on both).
            let (score, matched) = if cratarr_core::search::matches(&x.title, w) {
                (score(&x.title, w, i, n).max(score(&text, w, i, n)), matched_name(&x.title))
            } else if let Some(by) = x.composers.iter().find(|c| cratarr_core::search::matches(&c.name, w)) {
                (score(&text, w, i, n), vec![Matched { on: "composer", text: by.name.clone(), count: None }])
            } else {
                (score(&text, w, i, n), matched_name(&x.title))
            };
            let recordings = match x.recordings {
                1 => "1 recording".to_string(),
                r => format!("{r} recordings"),
            };
            Some(Item {
                editions: None,
                number: None, picture: None,
                kind: SearchKind::Work,
                album: None,
                album_id: None,
                album_type: None,
                album_secondary: Vec::new(),
                duration_secs: None,
                subject: format!("work:{}", x.mbid),
                title: x.title.clone(),
                sub: match &x.catalogue {
                    Some(cat) => format!("{cat} · {recordings}"),
                    None => recordings,
                },
                cover: x.oldest.as_ref().map(|id| format!("/api/albums/cratarr/{id}/cover")),
                track: None,
                artist: None,
                bandcamp: None,
                known: Vec::new(),
                composers: x.composers.clone(),
                id: None,
                request: None,
                score,
                matched,
            })
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

/// Every missing album of the library's artists: the same for every account. Made once; then the last answer comes at once and,
/// older than `MISSING_KEEP`, is made again behind it, one making at a time (the owner, 2026-11-19, F45: a search waited 8.7 s
/// while this list of every missing record was made again inside it). Kept on the catalogue (`Catalogue::missing_kept`), and made
/// inline by one search at a time too (0.18.1, the stall of 2026-12-02: the first search after a start found no list; each search
/// while it was made made it again, each holding one of the catalogue's two readers for six minutes, so every read waited, health
/// too). A search while it is made answers with the old list, or with none: no missing albums this once, never a second making.
async fn all_missing(app: &dyn SearchHost) -> anyhow::Result<Arc<Vec<cratarr_records::app::discover::Missing>>> {
    type List = Vec<cratarr_records::app::discover::Missing>;
    let cat = app.library().catalogue();
    let kept = cat.missing_kept();
    let old: Option<(Instant, Arc<List>)> =
        kept.list.lock().unwrap_or_else(|p| p.into_inner()).clone().and_then(|(at, l)| l.downcast::<List>().ok().map(|l| (at, l)));
    if let Some((at, m)) = &old {
        match kept_use(at.elapsed(), MISSING_KEEP, kept.failed.load(Ordering::Acquire)) {
            KeptUse::Serve => return Ok(m.clone()),
            KeptUse::Behind => {
                if take_making(&kept.making) {
                    let cat = cat.clone();
                    cratarr_core::run::spawn(async move {
                        let kept = cat.missing_kept();
                        // M6: the mark let go of however the making ends; a panic is a failure.
                        let _making = OnDrop(|| {
                            if std::thread::panicking() {
                                kept.failed.store(true, Ordering::Release);
                            }
                            kept.making.store(false, Ordering::Release);
                        });
                        match cratarr_records::app::discover::all_missing(cat.clone()).await {
                            Ok((m, _)) => {
                                *kept.list.lock().unwrap_or_else(|p| p.into_inner()) = Some((Instant::now(), Arc::new(m) as Arc<dyn std::any::Any + Send + Sync>));
                                kept.failed.store(false, Ordering::Release);
                            }
                            Err(e) => {
                                kept.failed.store(true, Ordering::Release);
                                tracing::warn!(target: "search", "the missing albums not made again: {e:#}");
                            }
                        }
                    });
                }
                return Ok(m.clone());
            }
            KeptUse::Inline => {}
        }
    }
    if !take_making(&kept.making) {
        return Ok(old.map(|(_, m)| m).unwrap_or_default());
    }
    let _making = OnDrop(|| {
        if std::thread::panicking() {
            kept.failed.store(true, Ordering::Release);
        }
        kept.making.store(false, Ordering::Release);
    });
    match cratarr_records::app::discover::all_missing(cat.clone()).await {
        Ok((m, _)) => {
            let m = Arc::new(m);
            *kept.list.lock().unwrap_or_else(|p| p.into_inner()) = Some((Instant::now(), m.clone() as Arc<dyn std::any::Any + Send + Sync>));
            kept.failed.store(false, Ordering::Release);
            Ok(m)
        }
        // Made again inline and failing: the old list rather than no search.
        Err(e) => match old {
            Some((_, m)) => {
                tracing::warn!(target: "search", "the missing albums not made again: {e:#}");
                Ok(m)
            }
            None => Err(e),
        },
    }
}

/// The missing albums made once, behind, after a start (0.18.1): so the first search finds them kept instead of making them inside
/// itself. The start calls it once the catalogue's first pass has read the files (`Catalogue::passed`): its own work comes first.
pub async fn warm_missing(app: &dyn SearchHost) {
    if let Err(e) = all_missing(app).await {
        tracing::warn!(target: "search", "the missing albums not made after the start: {e:#}");
    }
}

/// The asking account's crates with their tracks. Made once per account and libraries switched off; then the last answer comes at
/// once and, older than `CRATES_KEEP`, is made again behind it as that account, one making at a time (F45: making every crate
/// inside a search is not cheap).
async fn crate_members(app: &dyn SearchHost, without: &[String], acting: &cratarr_core::serve::who::Acting) -> anyhow::Result<Members> {
    type Key = (Option<String>, Vec<String>);
    static KEPT: OnceLock<Mutex<HashMap<Key, (Instant, Members)>>> = OnceLock::new();
    static MAKING: OnceLock<Mutex<std::collections::HashSet<Key>>> = OnceLock::new();
    static FAILED: OnceLock<Mutex<std::collections::HashSet<Key>>> = OnceLock::new();
    let account = (app.playlists().asking_account(acting), without.to_vec());
    let kept = KEPT.get_or_init(Default::default);
    let failed = FAILED.get_or_init(Default::default);
    let old = kept.lock().unwrap_or_else(|p| p.into_inner()).get(&account).cloned();
    if let Some((at, m)) = &old {
        let last_failed = failed.lock().unwrap_or_else(|p| p.into_inner()).contains(&account);
        match kept_use(at.elapsed(), CRATES_KEEP, last_failed) {
            KeptUse::Serve => return Ok(m.clone()),
            KeptUse::Behind => {
                let making = MAKING.get_or_init(Default::default);
                if making.lock().unwrap_or_else(|p| p.into_inner()).insert(account.clone()) {
                    // The asking account's, handed to the task (it was carried there before).
                    let (crates, key, acting) = (app.crates().clone(), account.clone(), acting.clone());
                    cratarr_core::run::spawn(async move {
                        // M6: the mark let go of however the making ends; a panic is a failure.
                        let gone = key.clone();
                        let _making = OnDrop(move || {
                            if std::thread::panicking() {
                                failed.lock().unwrap_or_else(|p| p.into_inner()).insert(gone.clone());
                            }
                            making.lock().unwrap_or_else(|p| p.into_inner()).remove(&gone);
                        });
                        match crates.crate_members(&key.1, &acting).await {
                            Ok(m) => {
                                kept.lock().unwrap_or_else(|p| p.into_inner()).insert(key.clone(), (Instant::now(), Arc::new(m)));
                                failed.lock().unwrap_or_else(|p| p.into_inner()).remove(&key);
                            }
                            Err(e) => {
                                failed.lock().unwrap_or_else(|p| p.into_inner()).insert(key.clone());
                                tracing::warn!(target: "search", "the crates not made again: {e}");
                            }
                        }
                    });
                }
                return Ok(m.clone());
            }
            KeptUse::Inline => {}
        }
    }
    match app.crates().crate_members(without, acting).await {
        Ok(m) => {
            let m: Members = Arc::new(m);
            kept.lock().unwrap_or_else(|p| p.into_inner()).insert(account.clone(), (Instant::now(), m.clone()));
            failed.lock().unwrap_or_else(|p| p.into_inner()).remove(&account);
            Ok(m)
        }
        // Made again inline and failing: the old list rather than no search.
        Err(e) => match old {
            Some((_, m)) => {
                tracing::warn!(target: "search", "the crates not made again: {e}");
                Ok(m)
            }
            None => Err(e.into()),
        },
    }
}

/// Each stage of a search and how long it took (F45): one line in the log when the whole took more than `SLOW_SEARCH`, so a slow
/// search says where its time went (the words' count only: what was searched is the account's own).
const SLOW_SEARCH: Duration = Duration::from_secs(1);
struct Laps {
    start: Instant,
    last: Instant,
    laps: Vec<(&'static str, u128)>,
}

impl Laps {
    fn new() -> Self {
        let now = Instant::now();
        Laps { start: now, last: now, laps: Vec::new() }
    }

    fn lap(&mut self, stage: &'static str) {
        let now = Instant::now();
        self.laps.push((stage, now.duration_since(self.last).as_millis()));
        self.last = now;
    }

    fn said(&self, q: &str) {
        let total = self.start.elapsed();
        if total >= SLOW_SEARCH {
            let stages = self.laps.iter().map(|(s, ms)| format!("{s} {ms} ms")).collect::<Vec<_>>().join(", ");
            tracing::warn!(words = q.split_whitespace().count(), ms = total.as_millis() as u64, %stages, "slow search");
        }
    }
}

/// Answers a query for the asking account (its playlists and crates): every kind asked for (`kinds`, all when empty).
/// `without`: the libraries switched off (`source/library` keys): a word's albums and a crate's tracks are counted, and
/// found, in those switched on, as what they open shows them (the owner, 2026-11-02).
pub async fn search<H: SearchHost>(app: &Arc<H>, q: &str, kinds: &[String], limit: usize, offset: usize, without: &[String], acting: &cratarr_core::serve::who::Acting) -> anyhow::Result<Answer> {
    search_on(&**app, q, kinds, limit, offset, without, acting).await
}

/// `search`, on its host.
async fn search_on(app: &dyn SearchHost, q: &str, kinds: &[String], limit: usize, offset: usize, without: &[String], acting: &cratarr_core::serve::who::Acting) -> anyhow::Result<Answer> {
    let mut laps = Laps::new();
    let w = words(q);
    let mut answer = Answer { q: q.to_string(), ..Answer::default() };
    if w.is_empty() {
        return Ok(answer);
    }
    let kinds: Vec<SearchKind> = kinds.iter().filter_map(|k| SearchKind::named(k)).collect();
    let wants = |k: SearchKind| kinds.is_empty() || kinds.contains(&k);
    let limit = limit.clamp(1, 100);
    // Show all (0076): a page of one kind from `offset`, of the one list its pages share. So the library is asked the same
    // for each, as far as any of them goes: `find` ranks what it is asked for, so one asked for no further than its page
    // ranked another list than the page before, and an offset into that showed some twice and others never.
    let offset = offset.min(DEEPEST);
    let reach = if kinds.len() == 1 { DEEPEST } else { (offset + limit).min(DEEPEST) };
    let mut groups: BTreeMap<SearchKind, Vec<Item>> = BTreeMap::new();
    // How many each kind matches in all, where the library shows fewer (`limit`); the rest count what they hold.
    let mut totals: HashMap<SearchKind, usize> = HashMap::new();
    // Classical (0.10): the records' composers, and the records found by them ("Brahms" finds Arrau's); and (0.12,
    // decision 0086: works reachable) the works.
    let classical = match app.served().clone() {
        Some(s) if [SearchKind::Album, SearchKind::Artist, SearchKind::Track, SearchKind::Genre, SearchKind::Work].into_iter().any(wants) => {
            cratarr_core::run::spawn_blocking(move || cratarr_records::app::classical::index(&s)).await?.inspect_err(|e| tracing::debug!("search: Classical not read: {e:#}")).ok()
        }
        _ => None,
    };
    laps.lap("classical");
    if wants(SearchKind::Work)
        && let Some(c) = &classical
    {
        groups.insert(SearchKind::Work, work_items(c, &w));
    }
    if [SearchKind::Album, SearchKind::Artist, SearchKind::Track, SearchKind::Genre].into_iter().any(wants)
        && let Some(served) = app.served().clone()
    {
        // Of the libraries switched on (SCENARIOS-DC1b LC7): a hit opens to what it promises, each kind's count of those.
        let (lib, words_, off) = (served.library.clone(), w.clone(), app.library().folders_off(without));
        let found = cratarr_core::run::spawn_blocking(move || lib.find_on(&words_, reach, &off)).await??;
        let t = found.totals;
        totals.extend([(SearchKind::Album, t.albums), (SearchKind::Artist, t.artists), (SearchKind::Track, t.tracks), (SearchKind::Genre, t.genres)]);
        let n = found.albums.len();
        let composers_of = |album: &str| classical.as_ref().and_then(|c| c.records.get(album)).filter(|r| r.classical).map(|r| r.composers.clone()).unwrap_or_default();
        let mut albums: Vec<Item> = found
            .albums
            .iter()
            .enumerate()
            .map(|(i, (a, h))| Item {
                editions: None,
                number: None, picture: None,
                kind: SearchKind::Album,
                album: None,
                album_id: None,
                album_type: None,
                album_secondary: Vec::new(),
                duration_secs: None,
                subject: format!("album:cratarr/{}", a.id),
                title: a.name.clone(),
                sub: [Some(a.artist.clone()), a.year.map(|y| y.to_string())].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
                cover: Some(format!("/api/albums/cratarr/{}/cover", a.id)),
                track: None,
                artist: None,
                bandcamp: None,
                known: Vec::new(),
                composers: composers_of(a.id.as_str()),
                id: None,
                request: None,
                score: score(&a.name, &w, i, n),
                matched: matched(h),
            })
            .collect();
        if let Some(c) = &classical {
            let found = |albums: &[Item]| -> std::collections::HashSet<String> { albums.iter().filter_map(|a| a.subject.strip_prefix("album:cratarr/").map(str::to_string)).collect() };
            let by = by_composer(c, &w, &found(albums.as_slice()));
            if let Some(t) = totals.get_mut(&SearchKind::Album) {
                *t += by.len();
            }
            albums.extend(by);
            // SCENARIOS-PF PF.1, PF.2: then by their performers, those found by name or composer left out.
            let by = by_performer(c, &w, &found(albums.as_slice()));
            if let Some(t) = totals.get_mut(&SearchKind::Album) {
                *t += by.len();
            }
            albums.extend(by);
        }
        // F12.1 (the owner: "One card, 2 editions"): Cratarr's editions of one album, one item.
        let folded = cratarr_records::app::editions::fold_items(app.library(), &mut albums, &app.library().folders_off(without)).await;
        if let Some(t) = totals.get_mut(&SearchKind::Album) {
            *t = t.saturating_sub(folded);
        }
        groups.insert(SearchKind::Album, albums);
        let n = found.artists.len();
        groups.insert(
            SearchKind::Artist,
            found
                .artists
                .iter()
                .enumerate()
                .map(|(i, (a, h))| Item {
                    editions: None,
                    number: None, picture: None,
                    kind: SearchKind::Artist,
                    album: None,
                    album_id: None,
                    album_type: None,
                    album_secondary: Vec::new(),
                    duration_secs: None,
                    // By its id (NAMES.25): two namesakes are two subjects, "(2)" opening the second.
                    subject: format!("artist:cratarr/{}", a.id),
                    title: a.name.clone(),
                    sub: artist_line(a.album_count),
                    // Its one picture (PIC.2), the route's from the artist store: never an unversioned address here.
                    cover: None,
                    track: None,
                    artist: None,
                    bandcamp: None,
                    known: Vec::new(),
                    composers: Vec::new(),
                    id: Some(a.id.clone()),
                    request: None,
                    score: score(&a.name, &w, i, n),
                    matched: matched(h),
                })
                .collect(),
        );
        // GOTO.S1, S6: each track its record's type, as the Library list serves it, one read for the answer.
        let track_albums: Vec<String> = found.tracks.iter().map(|t| t.album_id.clone()).collect();
        let types = app.served().as_ref().map(|s| s.record_types(&track_albums)).unwrap_or_default();
        let n = found.tracks.len();
        groups.insert(
            SearchKind::Track,
            found
                .tracks
                .iter()
                .enumerate()
                .map(|(i, t)| Item {
                    editions: None,
                    number: None, picture: None,
                    kind: SearchKind::Track,
                    album: (!t.album.is_empty()).then(|| t.album.clone()),
                    album_id: Some(t.album_id.clone()),
                    album_type: types.get(&t.album_id).and_then(|k| k.0.clone()),
                    album_secondary: types.get(&t.album_id).map(|k| k.1.clone()).unwrap_or_default(),
                    duration_secs: Some(t.duration),
                    subject: format!("album:cratarr/{}", t.album_id),
                    title: t.title.clone(),
                    sub: [t.artist.clone(), t.album.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
                    cover: Some(format!("/api/albums/cratarr/{}/cover", t.album_id)),
                    track: Some(t.id.clone()),
                    artist: (!t.artist.is_empty()).then(|| t.artist.clone()),
                    bandcamp: None,
                    known: Vec::new(),
                    composers: classical.as_ref().map(|c| c.song_composers(&t.id)).unwrap_or_default(),
                    id: None,
                    request: None,
                    score: score(&t.title, &w, i, n),
                    matched: if cratarr_core::search::matches(&t.title, &w) { matched_name(&t.title) } else { vec![Matched { on: "artist", text: t.artist.clone(), count: None }] },
                })
                .collect(),
        );
        let n = found.genres.len();
        groups.insert(
            SearchKind::Genre,
            found
                .genres
                .iter()
                .enumerate()
                .map(|(i, (g, count))| Item {
                    editions: None,
                    number: None, picture: None,
                    kind: SearchKind::Genre,
                    album: None,
                    album_id: None,
                    album_type: None,
                    album_secondary: Vec::new(),
                    duration_secs: None,
                    subject: format!("crate:{}{g}", cratarr_rules::crates::GENRE),
                    title: g.clone(),
                    sub: match count {
                        1 => "1 track".to_string(),
                        c => format!("{c} tracks"),
                    },
                    cover: None,
                    track: None,
                    artist: None,
                    bandcamp: None,
                    known: Vec::new(),
                    composers: Vec::new(),
                    id: None,
                    request: None,
                    // By its name or an alias (0.12: one matcher, genre aliases).
                    score: cratarr_core::search::rank_name(&cratarr_core::search::genre_name(g), &w, i, n),
                    matched: matched_name(g),
                })
                .collect(),
        );
    }
    laps.lap("library");
    // SCENARIOS-DC3 LBL.3 (T-DC3-11): the Labels are label entities, each opening its page (`label:la-<n>`), and Listed labels the
    // house's facts name by a reference no label here holds (`label-open:<source>/<id>`, opened through `POST /api/labels/open`): from
    // the labels and the kept facts, by bare key, never the crates' word index; counted and listed by the viewer's set; nothing made.
    if wants(SearchKind::Label)
        && let Some(served) = app.served().clone()
    {
        let off = app.library().folders_off(without);
        let (q, words_) = (q.to_string(), w.clone());
        match cratarr_core::run::spawn_blocking(move || label_items(&served, &q, &words_, &off)).await? {
            Ok(items) => {
                totals.insert(SearchKind::Label, items.len());
                groups.insert(SearchKind::Label, items);
            }
            Err(e) => tracing::debug!("search: the labels not read: {e:#}"),
        }
    }
    laps.lap("labels");
    // The library's words (0.9.7, `app::words`): a group per kind, each word opening its crate (`crate:<kind>:<word>`),
    // by how many albums carry it among equals. In place of the library's genres where they can be read.
    if cratarr_base::app::words::KINDS.iter().filter_map(|k| SearchKind::named(k)).any(wants)
        && let Some(served) = app.served().clone()
    {
        let (s, cat) = (served.clone(), app.library().catalogue());
        let off: std::collections::HashSet<i64> = app.library().folders_off(without).into_iter().collect();
        match cratarr_core::run::spawn_blocking(move || cratarr_base::app::words::search_index(&s, &cat, &off)).await? {
            Ok(index) => {
                for (word_kind, kind) in cratarr_base::app::words::KINDS.into_iter().filter_map(|k| SearchKind::named(k).filter(|&s| wants(s)).map(|s| (k, s))) {
                    let hits = word_hits(&index, word_kind, &w);
                    totals.insert(kind, hits.len());
                    groups.insert(
                        kind,
                        hits.into_iter()
                            .map(|((_, word, albums), score)| Item {
                                editions: None,
                                number: None, picture: None,
                                kind,
                                album: None,
                                album_id: None,
                                album_type: None,
                                album_secondary: Vec::new(),
                                duration_secs: None,
                                subject: format!("crate:{kind}:{word}"),
                                title: word.clone(),
                                sub: match albums {
                                    1 => "1 album".to_string(),
                                    c => format!("{c} albums"),
                                },
                                cover: None,
                                track: None,
                                artist: None,
                                bandcamp: None,
                                known: Vec::new(),
                                composers: Vec::new(),
                                id: None,
                                request: None,
                                score,
                                matched: vec![Matched { on: word_kind, text: word.clone(), count: None }],
                            })
                            .collect(),
                    );
                }
            }
            Err(e) => tracing::debug!("search: the library's words not read: {e:#}"),
        }
    }
    laps.lap("words");
    // Playlists and crates by their names, and by the tracks in them (a track's title, artist or album).
    let deep = if wants(SearchKind::Playlist) || wants(SearchKind::Crate) { found_lines(app.served().clone(), &w).await? } else { HashMap::new() };
    laps.lap("tracks in lists");
    if wants(SearchKind::Playlist) {
        let lines: HashMap<String, Vec<String>> =
            if deep.is_empty() { HashMap::new() } else { app.playlists().visible_lines(acting).await?.into_iter().map(|(id, _, l)| (id, l)).collect() };
        let mut lists: Vec<Item> = Vec::new();
        for p in app.playlists().view(None, acting).await? {
            let (score, matched) = if cratarr_core::search::matches(&p.name, &w) {
                (score(&p.name, &w, 0, 1), matched_name(&p.name))
            } else if let Some((count, e)) = lines.get(&p.id).and_then(|l| holding(l, &deep)) {
                by_tracks(count, e)
            } else {
                continue;
            };
            lists.push(Item {
                editions: None,
                number: None, picture: None,
                kind: SearchKind::Playlist,
                album: None,
                album_id: None,
                album_type: None,
                album_secondary: Vec::new(),
                duration_secs: None,
                subject: format!("playlist:{}", p.id),
                sub: match p.count {
                    1 => "1 track".to_string(),
                    c => format!("{c} tracks"),
                },
                cover: None,
                track: None,
                artist: None,
                bandcamp: None,
                known: Vec::new(),
                composers: Vec::new(),
                id: None,
                request: None,
                score,
                matched,
                title: p.name,
            });
        }
        lists.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
        groups.insert(SearchKind::Playlist, lists);
    }
    laps.lap("playlists");
    if wants(SearchKind::Crate) {
        // By name from the names alone; by tracks only where a track was found (making every crate is not cheap).
        let members = if deep.is_empty() { None } else { Some(crate_members(app, without, acting).await?) };
        let names = match &members {
            Some(m) => m.iter().map(|(id, name, _)| (id.clone(), name.clone())).collect(),
            None => app.crates().crate_names(acting).await?,
        };
        let mut found: Vec<Item> = Vec::new();
        for (id, name) in names {
            let (score, matched) = if cratarr_core::search::matches(&name, &w) {
                (score(&name, &w, 0, 1), matched_name(&name))
            } else if let Some((count, e)) = members.as_ref().and_then(|m| m.iter().find(|x| x.0 == id)).and_then(|x| holding(&x.2, &deep)) {
                by_tracks(count, e)
            } else {
                continue;
            };
            found.push(Item { editions: None, number: None, picture: None, kind: SearchKind::Crate, album: None, album_id: None, album_type: None, album_secondary: Vec::new(), duration_secs: None, subject: format!("crate:{id}"), sub: String::new(), cover: None, track: None, artist: None, bandcamp: None, request: None, known: Vec::new(), composers: Vec::new(), id: None, score, matched, title: name });
        }
        found.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
        groups.insert(SearchKind::Crate, found);
    }
    laps.lap("crates");
    // What is not in the library (point 7): only from Cratarr's own library; the exclusions an account's own.
    if let Some(served) = app.served().clone() {
        if wants(SearchKind::Missing) {
            let marks = app.request_marks(&served).await.inspect_err(|e| tracing::debug!("search: the requests' marks not read: {e:#}")).ok();
            groups.insert(SearchKind::Missing, missing_items(&all_missing(app).await?, &w, marks.as_deref()));
        }
        if wants(SearchKind::Excluded)
            && let Some(account) = served.account_for(acting)
        {
            let s = served.clone();
            let (albums, artists, everywhere) = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<_> {
                let (albums, artists) = cratarr_records::app::discover::exclusions(&s, account.as_str())?;
                Ok((albums, artists, cratarr_crates::app::crates::out::named_list(&s, account.as_str())?))
            })
            .await??;
            groups.insert(SearchKind::Excluded, excluded_items(&albums, &artists, &everywhere, &w));
        }
        // The rest of the indexed universe (0076): the account's requests, its Spotify lists, Discover's suggestions.
        if let Some(account) = served.account_for(acting)
            && (wants(SearchKind::Requested) || wants(SearchKind::Spotify) || wants(SearchKind::Suggested))
        {
            let marks = app.request_marks(&served).await.ok();
            if wants(SearchKind::Requested) {
                let (s, a) = (served.clone(), account.clone());
                let open: Vec<cratarr_store::userdata::Request> = cratarr_core::run::spawn_blocking(move || s.userdata.requests(Some(&a), None, 1000))
                    .await??
                    .into_iter()
                    .filter(|r| r.status == cratarr_requests::app::requests::PENDING || r.status == cratarr_requests::app::requests::APPROVED)
                    .collect();
                // One in the library is the library's now: requested only on the Requests page.
                let open = cratarr_requests::app::requests::not_in_library(&served, open).await;
                let n = open.len();
                let items = open
                    .iter()
                    .enumerate()
                    .filter_map(|(i, r)| requested_item(r, &w, i, n))
                    .collect();
                groups.insert(SearchKind::Requested, items);
            }
            if wants(SearchKind::Spotify)
                && let Some(sp) = app.spotify().cloned()
            {
                let a = account.clone();
                let albums = cratarr_core::run::spawn_blocking(move || cratarr_requests::app::spotify::albums(&sp, a.as_str(), None, &[], None)).await?.unwrap_or_default();
                let albums: Vec<_> = albums.into_iter().filter(|x| x.status != cratarr_requests::app::spotify::marks::IN).collect();
                let n = albums.len();
                let items = albums
                    .iter()
                    .enumerate()
                    .filter_map(|(i, x)| {
                        let mut item = known_item(SearchKind::Spotify, x.release_group.clone().unwrap_or_else(|| x.id.clone()), &x.title, &x.artist, x.year, x.cover.clone(), "On your Spotify", &w, i, n)?;
                        item.request = marks.as_deref().and_then(|k| cratarr_base::app::requests_base::mark_of(k, x.release_group.as_deref(), &x.artist, &x.title));
                        Some(item)
                    })
                    .collect();
                groups.insert(SearchKind::Spotify, items);
            }
            if wants(SearchKind::Suggested) {
                let (s, a) = (served.clone(), account.clone());
                let found = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::kept(&s, a.as_str())).await?.ok().flatten();
                let albums = found.map(|f| f.albums).unwrap_or_default();
                let n = albums.len();
                let items = albums
                    .iter()
                    .enumerate()
                    .filter_map(|(i, x)| {
                        let mut item = known_item(SearchKind::Suggested, x.release_group.clone().unwrap_or_else(|| x.key.as_str().to_string()), &x.album, &x.artist, x.year, x.cover.clone(), "Suggested", &w, i, n)?;
                        item.bandcamp = x.bandcamp.clone();
                        item.request = marks.as_deref().and_then(|k| cratarr_base::app::requests_base::mark_of(k, x.release_group.as_deref(), &x.artist, &x.album));
                        Some(item)
                    })
                    .collect();
                groups.insert(SearchKind::Suggested, items);
            }
        }
    }
    laps.lap("missing, requests, Spotify, suggested");
    once_known(&mut groups);
    // An artist's number for their name (G5), read once for the artists found: the page shows "Name (n)" where it lists two.
    if let Some(artists) = groups.get_mut(&SearchKind::Artist) {
        let ids: Vec<cratarr_domain::ids::ArtistId> =
            artists.iter().filter_map(|i| i.id.as_deref().and_then(cratarr_library::ids::artist_number)).map(cratarr_domain::ids::ArtistId::from_raw).collect();
        let cat = app.library().catalogue();
        if !ids.is_empty()
            && let Ok(Ok(numbers)) = cratarr_core::run::spawn_blocking(move || cat.artist_numbers(&ids)).await
        {
            for i in artists.iter_mut() {
                i.number = i.id.as_deref().and_then(cratarr_library::ids::artist_number).and_then(|a| numbers.get(&a).copied());
            }
        }
    }
    // Each group as asked for; `top` the best of all, weighed by kind.
    let mut top: Vec<Item> = Vec::new();
    for (kind, weight) in KINDS {
        let Some(mut items) = groups.remove(&kind) else { continue };
        let total = totals.get(&kind).copied().unwrap_or(0).max(items.len());
        items.sort_by(|a, b| b.score.total_cmp(&a.score));
        // A page from `offset` (Show all); `top` only on the first.
        items.drain(..offset.min(items.len()));
        items.truncate(limit);
        top.extend(items.iter().take(if offset == 0 { TOP } else { 0 }).cloned().map(|mut i| {
            i.score *= weight;
            i
        }));
        answer.groups.insert(kind, Group { total, items });
    }
    top.sort_by(|a, b| b.score.total_cmp(&a.score));
    top.truncate(TOP);
    answer.top = top;
    laps.lap("the rest");
    laps.said(q);
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use cratarr_domain::ids::AccountId;
    use super::*;
            use cratarr_base::{app::search_base::Item, app::search_base::Matched};

    /// M6 (the review of 1.2): a kept list is served while fresh, served and made again behind once older, and made again inline
    /// past ten minutes only where the last making behind failed (an idle while's first search still served at once); a making that
    /// panics lets go of its mark and counts as failed.
    #[test]
    fn a_search_list_that_keeps_failing_is_made_again_never_served_stale_for_good() {
        let (keep, min) = (Duration::from_secs(60), Duration::from_secs(60));
        assert_eq!(kept_use(Duration::from_secs(10), keep, false), KeptUse::Serve);
        assert_eq!(kept_use(Duration::from_secs(10), keep, true), KeptUse::Serve);
        assert_eq!(kept_use(2 * min, keep, false), KeptUse::Behind);
        assert_eq!(kept_use(2 * min, keep, true), KeptUse::Behind);
        assert_eq!(kept_use(11 * min, keep, false), KeptUse::Behind, "idle, not failing: served at once");
        assert_eq!(kept_use(11 * min, keep, true), KeptUse::Inline, "failing past ten minutes: made inline");
        static MAKING: AtomicBool = AtomicBool::new(true);
        static FAILED: AtomicBool = AtomicBool::new(false);
        let ended = std::panic::catch_unwind(|| {
            let _making = OnDrop(|| {
                if std::thread::panicking() {
                    FAILED.store(true, Ordering::Release);
                }
                MAKING.store(false, Ordering::Release);
            });
            panic!("a making that panics");
        });
        assert!(ended.is_err());
        assert!(!MAKING.load(Ordering::Acquire), "the mark let go of");
        assert!(FAILED.load(Ordering::Acquire), "a panic is a failure");
    }

    /// An artist found by a word with tracks and no album of their own (the owner, testing 0.16.0: "C Cat Trance" said "0
    /// albums") says no count.
    #[test]
    fn an_artist_with_no_album_of_their_own_says_no_count() {
        assert_eq!((artist_line(0).as_str(), artist_line(1).as_str(), artist_line(3).as_str()), ("", "1 album", "3 albums"));
    }

    #[test]
    fn a_classical_record_is_found_by_its_composer_whoever_plays() {
        use cratarr_records::{app::classical::build, app::classical::Inputs};
        use cratarr_records::{
            app::works::Performer, app::works::Person, app::works::Role, app::works::Stored, app::works::TrackWorks,
        };
        use cratarr_store::{serve::read::WorkAlbum, serve::read::WorkArtist};
        let mut i = Inputs::default();
        let album = |id: &str, artist: &str, release: &str| WorkAlbum {
            id: id.into(),
            name: format!("{artist} plays"),
            artist: artist.into(),
            year: Some(1990),
            release: Some(release.into()),
            genres: vec!["Classical".into()],
            artists: vec![WorkArtist { id: format!("ar-{id}"), name: artist.into(), mbid: None }],
            ..Default::default()
        };
        i.albums = vec![album("al-arrau", "Claudio Arrau", "r-1"), album("al-schiff", "András Schiff", "r-2"), album("al-brahms", "Brahms", "r-3")];
        for (r, player) in [("r-1", "Claudio Arrau"), ("r-2", "András Schiff"), ("r-3", "Someone")] {
            let stored = Stored {
                performed: true,
                performers: vec![Performer { name: player.into(), mbid: None, role: Role::Soloist }],
                tracks: vec![TrackWorks { recording: Some(format!("rec-{r}")), disc: 1, position: 1, works: vec!["w-1".into()] }],
                ..Stored::default()
            };
            i.releases.insert(r.into(), stored);
        }
        i.works.insert("w-1".into(), ("Piano Sonata no. 3".into(), vec![Person { mbid: "a-brahms".into(), name: "Johannes Brahms".into(), sort_name: Some("Brahms, Johannes".into()) }]));
        let ix = build(&i);
        // The library's own search found the record named Brahms already; the composer finds the other two.
        let have: std::collections::HashSet<String> = ["al-brahms".to_string()].into();
        let found = by_composer(&ix, &words("brahms"), &have);
        let subjects: Vec<&str> = found.iter().map(|x| x.subject.as_str()).collect();
        assert_eq!(subjects, ["album:cratarr/al-arrau", "album:cratarr/al-schiff"]);
        assert_eq!(found[0].matched, vec![Matched { on: "composer", text: "Johannes Brahms".into(), count: None }]);
        assert_eq!(found[0].composers[0].key, "a-brahms");
        assert!(by_composer(&ix, &words("arrau"), &std::collections::HashSet::new()).is_empty(), "a performer is no composer");
    }

    /// SCENARIOS-PF PF.1-PF.3: a classical record is found by its performer, whoever its album artist is; one found already (by its
    /// name, by its composer) not again; a record that isn't classical not by its credits.
    #[test]
    fn a_classical_record_is_found_by_its_performer_whoever_the_album_artist_is() {
        use cratarr_records::{app::classical::build, app::classical::Inputs};
        use cratarr_records::{
            app::works::Performer, app::works::Person, app::works::Role, app::works::Stored, app::works::TrackWorks,
        };
        use cratarr_store::{serve::read::WorkAlbum, serve::read::WorkArtist};
        let mut i = Inputs::default();
        let album = |id: &str, artist: &str, release: &str, genre: &str| WorkAlbum {
            id: id.into(),
            name: format!("{id} record"),
            artist: artist.into(),
            year: Some(1990),
            release: Some(release.into()),
            genres: vec![genre.into()],
            artists: vec![WorkArtist { id: format!("ar-{id}"), name: artist.into(), mbid: None }],
            ..Default::default()
        };
        i.albums = vec![
            album("al-intermezzi", "Johannes Brahms", "r-1", "Classical"),
            album("al-named", "Wilhelm Kempff", "r-2", "Classical"),
            album("al-sonatas", "Ludwig van Beethoven", "r-3", "Classical"),
            album("al-rock", "Some Band", "r-4", "Rock"),
        ];
        let kempff = |role| Performer { name: "Wilhelm Kempff".into(), mbid: None, role };
        for (r, performers, work) in [
            ("r-1", vec![kempff(Role::Soloist)], Some("w-brahms")),
            ("r-2", vec![kempff(Role::Soloist)], Some("w-brahms")),
            ("r-3", vec![kempff(Role::Soloist), Performer { name: "Berliner Philharmoniker".into(), mbid: None, role: Role::Orchestra }], Some("w-beethoven")),
            ("r-4", vec![kempff(Role::Other)], None),
        ] {
            let works = work.map(|w| vec![w.to_string()]).unwrap_or_default();
            let stored = Stored { performed: true, performers, tracks: vec![TrackWorks { recording: Some(format!("rec-{r}")), disc: 1, position: 1, works }], ..Stored::default() };
            i.releases.insert(r.into(), stored);
        }
        let person = |mbid: &str, name: &str| Person { mbid: mbid.into(), name: name.into(), sort_name: None };
        i.works.insert("w-brahms".into(), ("Fantasien op. 116".into(), vec![person("a-brahms", "Johannes Brahms")]));
        i.works.insert("w-beethoven".into(), ("Piano Concerto no. 5".into(), vec![person("a-beethoven", "Ludwig van Beethoven")]));
        let ix = build(&i);
        assert!(!ix.records["al-rock"].classical, "the rock record is none of Classical's");
        // Found by its name already ("Kempff" names al-named); the others by their performer, in the library's order.
        let have: std::collections::HashSet<String> = ["al-named".to_string()].into();
        let found = by_performer(&ix, &words("kempff"), &have);
        let subjects: Vec<&str> = found.iter().map(|x| x.subject.as_str()).collect();
        assert_eq!(subjects, ["album:cratarr/al-intermezzi", "album:cratarr/al-sonatas"]);
        assert_eq!(found[0].matched, vec![Matched { on: "performer", text: "Wilhelm Kempff".into(), count: None }]);
        assert_eq!(found[0].composers[0].key, "a-brahms");
        assert!(found[0].score < score("Wilhelm Kempff", &words("kempff"), 0, 1) * 0.9, "below a composer's hit");
        // An orchestra is a performer too.
        let orchestra = by_performer(&ix, &words("philharmoniker"), &std::collections::HashSet::new());
        assert_eq!(orchestra.iter().map(|x| x.subject.as_str()).collect::<Vec<_>>(), ["album:cratarr/al-sonatas"]);
        // One the composer's search found is not listed again.
        let by_brahms: std::collections::HashSet<String> = ["al-named".to_string(), "al-intermezzi".to_string()].into();
        assert_eq!(by_performer(&ix, &words("kempff"), &by_brahms).len(), 1);
        // And the search asks it after the composer, with what was found before it.
        let own = cratarr_test_utils::code::production(include_str!("search.rs"));
        assert_eq!(own.matches(["let by = by_perf", "ormer(c, &w, &"].concat().as_str()).count(), 1);
    }

    /// The library of the works' tests (0.12, decision 0086: works reachable): Beethoven's fifth as two movements on
    /// two records, the Goldberg Variations and Bach's second partita on two, his first partita and a Brahms sonata
    /// (no catalogue number) on one.
    fn works_index() -> cratarr_records::app::classical::Index {
        use cratarr_records::{app::classical::build, app::classical::Inputs};
        use cratarr_records::{
            app::works::Performer, app::works::Person, app::works::Role, app::works::Stored, app::works::TrackWorks,
        };
        use cratarr_store::{serve::read::WorkAlbum, serve::read::WorkArtist, serve::read::WorkSong};
        let mut i = Inputs::default();
        let records: [(&str, u32, &[&str]); 3] =
            [("al-one", 1990, &["w-s5-1", "w-s5-2", "w-goldberg", "w-p2"]), ("al-two", 1975, &["w-s5-1", "w-p2"]), ("al-three", 2001, &["w-goldberg", "w-p1", "w-sonata"])];
        for (id, year, works) in records {
            i.albums.push(WorkAlbum {
                id: id.into(),
                name: format!("{id} record"),
                artist: "Someone".into(),
                year: Some(year),
                release: Some(format!("r-{id}")),
                genres: vec!["Classical".into()],
                artists: vec![WorkArtist { id: format!("ar-{id}"), name: "Someone".into(), mbid: None }],
                ..Default::default()
            });
            let tracks: Vec<TrackWorks> =
                works.iter().enumerate().map(|(n, w)| TrackWorks { recording: Some(format!("rec-{id}-{n}")), disc: 1, position: n as u32 + 1, works: vec![w.to_string()] }).collect();
            for (n, _) in works.iter().enumerate() {
                i.songs.push(WorkSong { id: format!("so-{id}-{n}"), album: id.into(), recording: Some(format!("rec-{id}-{n}")), track: Some(n as u32 + 1), ..WorkSong::default() });
            }
            i.releases.insert(format!("r-{id}"), Stored { performed: true, performers: vec![Performer { name: "Someone".into(), mbid: None, role: Role::Soloist }], tracks, ..Stored::default() });
        }
        let person = |mbid: &str, name: &str| Person { mbid: mbid.into(), name: name.into(), sort_name: None };
        let (bach, beethoven, brahms) = (person("a-bach", "Johann Sebastian Bach"), person("a-beethoven", "Ludwig van Beethoven"), person("a-brahms", "Johannes Brahms"));
        let fifth = "Symphony no. 5 in C minor, op. 67";
        for (n, name) in [(1, "I. Allegro con brio"), (2, "II. Andante con moto")] {
            let id = format!("w-s5-{n}");
            i.works.insert(id.clone(), (format!("{fifth}: {name}"), vec![beethoven.clone()]));
            i.parents.insert(id, ("w-s5".into(), fifth.into(), Some(n)));
        }
        for (id, title, by) in [("w-goldberg", "Goldberg Variations, BWV 988", &bach), ("w-p1", "Partita no. 1, BWV 825", &bach), ("w-p2", "Partita no. 2, BWV 826", &bach), ("w-sonata", "Piano Sonata no. 3", &brahms)] {
            i.works.insert(id.into(), (title.into(), vec![by.clone()]));
        }
        build(&i)
    }

    #[test]
    fn a_work_is_found_by_its_title_its_catalogue_number_and_its_composers() {
        let ix = works_index();
        // Top-level works only (the fifth, not its movements), the most recorded first, then by title.
        let listed: Vec<(&str, usize)> = ix.top_works().iter().map(|x| (x.mbid.as_str(), x.recordings)).collect();
        assert_eq!(listed, [("w-goldberg", 2), ("w-p2", 2), ("w-s5", 2), ("w-p1", 1), ("w-sonata", 1)]);
        let subjects = |q: &str| work_items(&ix, &words(q)).into_iter().map(|x| x.subject).collect::<Vec<_>>();
        // The title and the composer's name together.
        let found = work_items(&ix, &words("goldberg bach"));
        assert_eq!(found[0].subject, "work:w-goldberg");
        let v = serde_json::to_value(&found[0]).unwrap();
        assert_eq!(v["kind"], "work");
        assert_eq!(v["title"], "Goldberg Variations, BWV 988");
        assert_eq!(v["sub"], "BWV 988 · 2 recordings");
        assert_eq!(v["composers"], serde_json::json!([{ "key": "a-bach", "name": "Johann Sebastian Bach" }]));
        assert_eq!(v["cover"], "/api/albums/cratarr/al-one/cover", "the oldest recording's record");
        assert_eq!(v["matched"], serde_json::json!([{ "on": "name", "text": "Goldberg Variations, BWV 988" }]));
        for absent in ["track", "artist", "bandcamp", "request", "known", "id"] {
            assert!(v.get(absent).is_none(), "{absent}");
        }
        // The catalogue number however it is written; the fifth's oldest recording is the 1975 record.
        for q in ["op 67", "op. 67", "Op.67"] {
            assert_eq!(subjects(q).first().map(String::as_str), Some("work:w-s5"), "{q}");
        }
        let fifth = &work_items(&ix, &words("op 67"))[0];
        assert_eq!((fifth.title.as_str(), fifth.sub.as_str(), fifth.cover.as_deref()), ("Symphony no. 5 in C minor, op. 67", "op. 67 · 2 recordings", Some("/api/albums/cratarr/al-two/cover")));
        assert_eq!(subjects("bwv 988").first().map(String::as_str), Some("work:w-goldberg"));
        // By the composer alone: said so; no catalogue number, one recording.
        let found = work_items(&ix, &words("brahms"));
        assert_eq!(found.iter().map(|x| x.subject.as_str()).collect::<Vec<_>>(), ["work:w-sonata"]);
        assert_eq!(found[0].sub, "1 recording");
        assert_eq!(found[0].matched, vec![Matched { on: "composer", text: "Johannes Brahms".into(), count: None }]);
        // Equal otherwise, the most recorded first (the second partita, on two records, before the first).
        assert_eq!(&subjects("partita")[..2], ["work:w-p2", "work:w-p1"]);
        assert_eq!(&subjects("partita bach")[..2], ["work:w-p2", "work:w-p1"]);
        assert!(subjects("schubert").is_empty());
    }

    #[test]
    fn a_genre_word_is_found_by_its_aliases_and_a_tag_only_by_its_name() {
        // 0.12: one matcher, genre aliases (the rules crate's hand-kept list).
        let index: Vec<(&'static str, String, usize)> =
            vec![("genre", "Dub".into(), 9), ("genre", "Drum and Bass".into(), 3), ("style", "R&B".into(), 2), ("tag", "Drum and Bass".into(), 5), ("tag", "dnb tapes".into(), 1)];
        let w = words("dnb");
        let genres: Vec<&str> = word_hits(&index, "genre", &w).into_iter().map(|(e, _)| e.1.as_str()).collect();
        assert_eq!(genres, ["Drum and Bass"]);
        let tags: Vec<&str> = word_hits(&index, "tag", &w).into_iter().map(|(e, _)| e.1.as_str()).collect();
        assert_eq!(tags, ["dnb tapes"], "a tag by its own name only");
        let (_, s) = word_hits(&index, "genre", &w)[0];
        assert!(s > word_hits(&index, "tag", &w)[0].1, "the alias, all of it, above a start: {s}");
        assert_eq!(word_hits(&index, "style", &words("rnb")).len(), 1);
        assert!(word_hits(&index, "genre", &words("jungle")).is_empty());
    }

    #[test]
    fn a_whole_name_scores_above_a_start_and_the_library_s_order_within() {
        let w = words("air");
        assert!(score("Air", &w, 3, 10) > score("Air Supply", &w, 0, 10));
        assert!(score("Air Supply", &w, 0, 10) > score("Airbag", &w, 0, 10));
        assert!(score("Airbag", &w, 0, 10) > score("Airbag", &w, 5, 10));
    }

    /// A record of an artist's the library has none of, as Discover's list holds it.
    fn missing(record: i64, title: &str, artist: &str, year: Option<i32>) -> cratarr_records::app::discover::Missing {
        cratarr_records::app::discover::Missing {
            record: Some(cratarr_library::ids::record(record)),
            title: title.into(),
            artist: artist.into(),
            year,
            kind: None,
            cover: "c".into(),
            release_group: None,
            discogs_master: None,
            discogs_release: None,
            bandcamp: None,
            request: None,
            was_until: None,
            of: None,
            released: None,
            versions: Vec::new(),
        }
    }

    /// C53b: a missing record is listed once, by its record (`album:cratarr/al-<n>`), though it is requested too under other names:
    /// the reasons of both on the one row.
    #[test]
    fn search_lists_a_missing_record_once() {
        let w = words("somersault");
        let mut groups: BTreeMap<SearchKind, Vec<Item>> = BTreeMap::new();
        groups.insert(SearchKind::Missing, missing_items(&[missing(7, "Somersault", "Jacco Gardner", Some(2023))], &w, None));
        let asked = cratarr_store::userdata::Request {
            id: 3,
            user: AccountId::from_raw("bob"),
            album_key: cratarr_domain::ids::AlbumKey::from_raw("k"),
            artist_key: "a".into(),
            release_group: None,
            album: "Somersault (Deluxe Edition)".into(),
            artist: "Jacco Gardner & Friends".into(),
            year: None,
            cover: None,
            at: 1,
            status: "approved".into(),
            reason: None,
            decided_by: None,
            decided_at: None,
            fetched: None,
            record: Some(7),
        };
        groups.insert(SearchKind::Requested, requested_item(&asked, &w, 0, 1).into_iter().collect());
        once_known(&mut groups);
        let rows: Vec<&Item> = groups.values().flatten().collect();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!((rows[0].subject.as_str(), rows[0].known.len()), ("album:cratarr/al-7", 2));
    }

    #[test]
    fn albums_not_in_the_library_are_found_by_their_name_or_artist_with_the_artist_apart() {
        use cratarr_records::{app::discover::Excluded, app::discover::LeftOutArtist};
        let list = [missing(1, "Somersault", "Jacco Gardner", Some(2023)), missing(2, "Hypnophobia", "Jacco Gardner", Some(2015)), missing(3, "Moon Safari", "Air", Some(1998))];
        let found = missing_items(&list, &words("gardner"), None);
        assert_eq!(found.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["Somersault", "Hypnophobia"]);
        assert_eq!((found[0].subject.as_str(), found[0].sub.as_str(), found[0].artist.as_deref()), ("album:cratarr/al-1", "Jacco Gardner · 2023", Some("Jacco Gardner")));
        assert_eq!(found[0].matched, vec![Matched { on: "artist", text: "Jacco Gardner".into(), count: None }]);
        let found = missing_items(&list, &words("hypno gardner"), None);
        assert_eq!((found.len(), found[0].matched[0].on), (1, "name"));
        let x = |k: &str, al: &str, ar: &str, how: &str| Excluded { key: k.into(), album: al.into(), artist: ar.into(), year: None, cover: None, how: how.into(), at: 0 };
        let found = excluded_items(
            &[x("k1", "Talkie Walkie", "Air", "no"), x("k2", "Pocket Symphony", "Air", "hidden")],
            &[LeftOutArtist { artist: "Airbag".into(), key: "airbag".into(), at: 0 }],
            &[],
            &words("air"),
        );
        let got: Vec<_> = found.iter().map(|i| (i.subject.as_str(), i.sub.as_str())).collect();
        assert_eq!(got, [("excluded:k1", "Not interested"), ("excluded:k2", "Hidden"), ("excluded-artist:airbag", "Artist left out")]);
        // The artists excluded everywhere (decision 0083): a kind of their own beside Discover's.
        let everywhere = [cratarr_store::userdata::ExcludedArtist { key: "airsupply".into(), name: "Air Supply".into(), at: 0, records: None }];
        let found = excluded_items(&[], &[LeftOutArtist { artist: "Airbag".into(), key: "airbag".into(), at: 0 }], &everywhere, &words("air supply"));
        let got: Vec<_> = found.iter().map(|i| (i.subject.as_str(), i.sub.as_str())).collect();
        assert_eq!(got, [("excluded-everywhere:airsupply", "Excluded everywhere")]);
    }

    #[test]
    fn a_track_is_found_by_its_title_first_then_its_artist_then_its_album() {
        let w = words("gardner");
        let e = entry("Clear the Air".into(), "Jacco Gardner".into(), "Cabinet of Curiosities".into(), &w);
        assert_eq!((e.on, e.text.as_str()), ("artist", "Jacco Gardner"));
        let e = entry("Gardner's Song".into(), "Jacco Gardner".into(), "X".into(), &w);
        assert_eq!((e.on, e.text.as_str()), ("track", "Gardner's Song"));
        let e = entry("Help".into(), "Someone".into(), "The Gardner Tapes".into(), &w);
        assert_eq!(e.on, "album");
        // The words spread over its fields: its title.
        let e = entry("Clear the Air".into(), "Jacco Gardner".into(), "X".into(), &words("gardner clear"));
        assert_eq!((e.on, e.text.as_str(), e.rank.0), ("track", "Clear the Air", 0));
    }

    #[test]
    fn a_list_found_by_its_tracks_counts_them_names_the_best_and_stays_below_a_name() {
        let w = words("gardner");
        let deep: HashMap<String, Entry> = [
            ("a/1.flac", entry("Clear the Air".into(), "Jacco Gardner".into(), "Cabinet".into(), &w)),
            ("a/2.flac", entry("Gardner's Song".into(), "Jacco Gardner".into(), "Cabinet".into(), &w)),
        ]
        .into_iter()
        .map(|(l, e)| (l.to_string(), e))
        .collect();
        let lines: Vec<String> = ["b/9.flac", "a/1.flac", "a/2.flac"].into_iter().map(str::to_string).collect();
        let (count, best) = holding(&lines, &deep).unwrap();
        assert_eq!((count, best.on, best.text.as_str()), (2, "track", "Gardner's Song"));
        assert_eq!(holding(&lines[..1], &deep), None);
        let (s, m) = by_tracks(count, best);
        assert_eq!(m, vec![Matched { on: "track", text: "Gardner's Song".into(), count: Some(2) }]);
        assert!(by_tracks(500, deep["a/1.flac"].clone()).0 < score("Gardner", &w, 9, 10).min(score("Gardners", &w, 9, 10)));
        assert!(s > by_tracks(1, deep["a/1.flac"].clone()).0);
    }
}
