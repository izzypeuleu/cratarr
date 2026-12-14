//! The record as one object, read (SCENARIOS-DC1 RV1-RV4, HD13, HD14, CN4, CN6, LV2, RS4, RS5; OBJECT-MAP-2 §2.1): what the
//! stores hold of a record, read once, for the domain's entity, card, row and chip (`cratarr_domain::record`) to work out.
//!
//! - **The rev first** (LV2): the change log's newest rev is read before any of the record's rows, so a change after the read
//!   always carries a higher rev, and the page reads again.
//! - **One read** (HD14): the record, its credits and labels, its copies by the present rule (the holding's), their quality and
//!   its Bandcamp page come from one reader transaction (`Catalogue::record_read`): a version line never names a copy the holding
//!   counts gone.
//! - **A merged record answers as the one it went into** (RV3); a forgotten or never made one is none (RV4).
//! - **The copy that plays** is `copy_opened`'s, over the place's set (CN4): the one here, else any present copy.

use cratarr_domain::ids::FolderKey;
use std::collections::HashMap;

use anyhow::Result;
use cratarr_domain::arrival::Arrival;
use cratarr_domain::ids::FolderId;
use cratarr_domain::can::{ArrivalFacts, Viewer};
use cratarr_rules::{holding::Fetcher, holding::Library};
use cratarr_domain::record::{CopyOf, EditionOf, LibraryOf, RecordFacts, Seen, entity};
use cratarr_domain::view::{Entity, Named, RecordProperties};
use cratarr_domain::when::{Place, library_set};
use cratarr_domain::words::quality;

use cratarr_served::serve::Serve;
use cratarr_store::{serve::copies::Copy, serve::copies::copy_opened, serve::copies::Kind};

/// What a record's view is read with, beside the record: the libraries as the viewer names them, each library's kind in the
/// libraries' order, the conversions at work (by catalogue folder), and who asked for an arrival (`requests::requesters`).
#[derive(Debug, Clone, Default)]
pub struct Around {
    pub libraries: Vec<LibraryOf>,
    pub kinds: Vec<(i64, Kind)>,
    pub jobs: HashMap<i64, u64>,
    pub asked: HashMap<i64, cratarr_served::serve::requests_kept::Requester>,
    /// The open requests of the record: each asker and the request's number.
    pub requests: Vec<(String, i64)>,
    pub editions: Vec<EditionOf>,
}

/// A record's view, read: the rev it was read at and its facts. None: no such record, or one forgotten (RV4).
pub fn read(serve: &Serve, id: i64, around: &Around, viewer: &Viewer, place: &Place, off: &[i64]) -> Result<Option<(i64, RecordFacts)>> {
    let rev = serve.userdata.change_rev()?;
    let library_of = |folder: i64| around.libraries.iter().find(|l| l.folder == FolderId::from_raw(folder)).map_or(Library::Main, |l| l.library.clone());
    let Some(read) = serve.catalogue().record_read(id, &library_of)? else { return Ok(None) };
    let row = &read.row;
    let shortest = read.copies.shortest;
    // When each copy came, as the library first saw it (the Library list's `added`, which a request's say over an arrival goes by,
    // R32): the built library's, by its catalogue folder; else the earliest file time.
    let mut came: HashMap<i64, i64> = HashMap::new();
    for c in serve.library.copies_of(&cratarr_library::ids::record(row.id)).unwrap_or_default() {
        if let Some(added) = c.added {
            let first = came.entry(c.folder.number()).or_insert(added);
            *first = (*first).min(added);
        }
    }
    let copies: Vec<CopyOf> = read
        .copies
        .copies
        .iter()
        .map(|facts| {
            let q = read.quality.get(&facts.folder).cloned().unwrap_or_default();
            let added = came.get(&facts.folder).copied().or(q.added);
            let arrival = matches!(facts.library, Library::Incoming { .. }).then(|| ArrivalFacts {
                state: Arrival::Waiting,
                asked_by: around.asked.get(&row.id).filter(|r| r.of_copy(added)).map(|r| vec![r.user.clone()]).unwrap_or_default(),
                by: None,
            });
            CopyOf {
                facts: facts.clone(),
                quality: (facts.present > 0).then(|| quality(q.format.as_deref(), q.min_kbps)),
                added: added.unwrap_or(0),
                job: around.jobs.get(&facts.folder).copied(),
                arrival,
            }
        })
        .collect();
    // The copy that plays here: `copy_for` over the present copies in the place's set, whoever asks (a viewer).
    let on = library_set(place, off);
    let choosing: Vec<Copy> = copies
        .iter()
        .filter(|c| c.facts.present > 0)
        .map(|c| {
            let q = read.quality.get(&c.facts.folder).cloned().unwrap_or_default();
            let (kind, order) = cratarr_store::serve::library::kind_in(&around.kinds, FolderKey::of_row(c.facts.folder));
            Copy {
                folder: FolderKey::of_row(c.facts.folder),
                dir: String::new(),
                kind,
                order,
                format: q.format,
                min_kbps: q.min_kbps,
                bits: None,
                rate: None,
                short: shortest.is_some_and(|of| c.facts.paired < of),
                added: q.added,
            }
        })
        .collect();
    // CN4: the copy here, else any present copy; the album view reads the same rule, so Play and a track's tap play one copy.
    let plays = copy_opened(&choosing, Some(&cratarr_store::serve::copies::Viewer::default()), &on.without)
        .map(|c| FolderId::from_raw(c.folder.number()));
    // What Replace in may put in a main library's place (RS4, RS7; the Library's rules, `copies::replace_offers` and `against`):
    // someone's own better copy (RY01), and an arrival better than the copy that plays (RS13's `against`), by folder.
    let mut replacing: Vec<(FolderId, FolderId)> =
        cratarr_store::serve::copies::replace_offers(&choosing, &on.without).into_iter().map(|(own, main)| (FolderId::from_raw(own.folder.number()), FolderId::from_raw(main.folder.number()))).collect();
    for arrival in choosing.iter().filter(|c| c.kind == Kind::Incoming) {
        if let Some((true, row)) = cratarr_store::serve::copies::against(&choosing, arrival)
            && row.kind == Kind::Main
        {
            replacing.push((FolderId::from_raw(arrival.folder.number()), FolderId::from_raw(row.folder.number())));
        }
    }
    // A had record's type is the one its copy was built with (the release type rule over its deciding copy, RF1), as the Library
    // list and the device's index serve it: one rule for the Head, the rows and the index (VR39); else the record's own.
    let album = cratarr_library::ids::record(row.id);
    let built = if row.had { serve.record_types(std::slice::from_ref(&album)).remove(&album).and_then(|(kind, _)| kind) } else { None };
    // VR49: its secondaries' sources: the hand's list (final for its kind), each service's per reference (a guess's counting nowhere),
    // and the rule's, as the build heard them for a record you have.
    let set = serve.userdata.overrides_of(&album)?;
    let hand_secondary = set.secondary.clone();
    let heard = if row.had { serve.library.secondaries_heard(&album)? } else { None };
    let mut secondaries = secondaries_said(&read);
    if let Some(h) = &heard {
        let reference = h.mbid.as_deref().map(|m| cratarr_domain::facts::Reference::new("musicbrainz", "release", m));
        let guessed = reference.as_ref().is_some_and(|r| read.guesses.contains(r));
        secondaries.extend(h.musicbrainz.clone().map(|words| cratarr_domain::facts::Said { reference, source: "musicbrainz".into(), value: Some(words), guessed }));
        secondaries.extend(h.discogs.clone().map(|words| cratarr_domain::facts::Said { reference: None, source: "discogs".into(), value: Some(words), guessed: false }));
    }
    let silent = serve.catalogue().silent_bandcamp_pages(read.bandcamp.as_deref())?;
    let facts = RecordFacts {
        id: row.id,
        // COU.13 (d): a title set by hand wins, with Reset.
        title: set.title.clone().unwrap_or_else(|| row.title.clone()),
        kind: built.or_else(|| row.kind.clone()),
        secondary: hand_secondary.clone().unwrap_or_default(),
        // A had record's year is its files' by the one rule, read now (FINDINGS-SF: never stored); one not had keeps the one it
        // was born with.
        year: if row.had { serve.library.album_years(&album)?.and_then(|y| y.shown).map(|y| y as i32).or(row.year) } else { row.year },
        // NAMES.10, NAMES.1 (DC3a 3a-2): each credited artist by its id, named by its one name, the name fact's (the hand's, else its
        // files' beside its own id, else a service's), never the record's files' string. Its picture is the route's to add (ENT.12).
        artists: read.artists.iter().map(|(id, name)| Named { id: cratarr_library::ids::artist(*id), name: name.clone(), catno: None, picture: None }).collect(),
        labels: labels_of(&read.labels),
        // RLB.3 (a): what its labels are by, each tie's source (the files', a source's answer its open's job read).
        labels_by: labels_by(&read.labels),
        // LBL.4: the labels its kept facts name by a reference no label of it holds: Go to opens them by it.
        label_refs: label_refs(serve, &album, &read.labels)?,
        // A had record's genres are its words store's, as its album's (FINDINGS-SF, Q-SF-c: "Go to genre" offers what the list
        // shows); one not had keeps those it was born with.
        genres: if row.had {
            serve.library.album(&album)?.map_or_else(|| row.genres.clone(), |a| a.genres.into_iter().map(|g| g.name).collect())
        } else {
            row.genres.clone()
        },
        cover: row.cover.clone(),
        hand: hand_secondary.iter().map(|_| "secondary").chain(set.title.iter().map(|_| "title")).map(str::to_string).collect(),
        copies,
        shortest,
        only_guesses: read.copies.only_guesses,
        picked: read.copies.picked,
        lists: read.lists.clone(),
        pick: read.pick.clone(),
        years: read.said_of("year"),
        types: read.said_of("type"),
        secondaries,
        rule_secondary: heard.map(|h| h.rule).unwrap_or_default(),
        // The release type rule over the picked list's titles and lengths (VR39, M10): the one rule the build types an album by.
        picked_kind: read.pick.as_ref().and_then(|p| read.lists.iter().find(|l| &l.reference == p)).and_then(|l| {
            let lengths: Vec<Option<u64>> = l.tracks.iter().map(|t| t.length_ms.and_then(|ms| u64::try_from(ms).ok())).collect();
            let titles: Vec<&str> = l.tracks.iter().map(|t| t.title.as_str()).collect();
            cratarr_store::serve::library::type_by_files(&row.title, &titles, &lengths)
        }),
        plays,
        // The preview's album as the page's Bandcamp album view asks it: its `bc.` id (PAGE3-REPORT), never the page's address.
        // None where its page's last read had no track to hear (CN4): its Play cannot play.
        // CN4: its page read with nothing to hear offers no preview (`bandcamp_pages`, every view's one count).
        preview: read.bandcamp.as_deref().filter(|page| !silent.contains(*page)).map(|page| cratarr_outside::bandcamp::track_id(page, 0)),
        requests: around.requests.iter().map(|(asker, n)| (asker.clone(), n.to_string())).collect(),
        replacing,
        editions: around.editions.clone(),
        libraries: around.libraries.clone(),
        credits: credits_of(serve.catalogue().credits_read(row.id, &library_of)?, around),
        artist_phrases: read.phrases.clone(),
        printed: read
            .extras
            .iter()
            .map(|x| cratarr_domain::credited::Printed {
                after: usize::try_from(x.after).unwrap_or(0),
                role: x.role.clone(),
                artist: x.artist.map(|a| a.served()),
                listed: x.reference.as_deref().and_then(|r| r.split_once(':')).map(|(source, id)| cratarr_domain::credits::Listed { source: source.into(), id: id.into() }),
                name: x.name.clone(),
                phrase: x.phrase.clone(),
            })
            .collect(),
        credit_by: read.credit_by.clone(),
        sources: Vec::new(),
        discogs: None,
        placed: read.placed,
        read_at: cratarr_store::app::moment::now_secs(),
    };
    let _ = viewer;
    let mut facts = facts;
    // About's Sources row (F7, F19; DL2 (a)): its references as pages, the Discogs page About's lookup kept.
    let had = facts.had();
    facts.sources = cratarr_playing::app::playing::source_refs(serve.catalogue(), row.id, had)?
        .into_iter()
        .map(|s| cratarr_domain::record::SourceRef { source: s.source.into(), kind: s.kind.into(), url: s.url, tracks: s.tracks })
        .collect();
    facts.discogs = cratarr_records::app::discogs_facts::album_kept(serve, &album)?.and_then(|f| f.url);
    Ok(Some((rev, facts)))
}

/// What a record's credits are worked out from, as the view names them (SCENARIOS-CRED): the files' source by its library's id
/// (`files@<library>`, the same for every viewer). An artist here is named by the catalogue's name for them, never a source's
/// spelling (the name fact, NAMES.1, is DC3a's).
fn credits_of(mut c: cratarr_domain::credits::Credits, around: &Around) -> cratarr_domain::credits::Credits {
    for s in &mut c.said {
        if let Some(folder) = s.source.strip_prefix("files@").and_then(|f| f.parse::<i64>().ok()) {
            let library = around.libraries.iter().find(|l| l.folder == FolderId::from_raw(folder)).map_or_else(|| folder.to_string(), |l| l.id.clone());
            s.source = format!("files@{library}");
        }
    }
    c
}

/// Each source's secondary types of a record kept in the facts layer (`secondary`, a JSON list of words), per reference, each a
/// guess's where its reference is one (VR49, VR8). A value that does not read as a list is none.
fn secondaries_said(read: &cratarr_store::catalogue::holding::RecordRead) -> Vec<cratarr_domain::facts::Said<Vec<String>>> {
    read.said
        .iter()
        .filter(|s| s.fact == "secondary")
        .map(|s| {
            let reference = s.of.split_once(':').map(|(kind, value)| cratarr_domain::facts::Reference::new(&s.source, kind, value));
            let guessed = reference.as_ref().is_some_and(|r| read.guesses.contains(r));
            let value = s.value.as_deref().and_then(|v| serde_json::from_str::<Vec<String>>(v).ok());
            cratarr_domain::facts::Said { reference, source: s.source.clone(), value, guessed }
        })
        .collect()
}

/// What a record's labels are by (RLB.3 (a)): each tie's ways, once: `files` (the record pass's), `listing` (a label's row opened), or
/// the sources whose answers its open's job read (`musicbrainz`, `discogs`: a tie two answers name keeps both, comma-joined).
fn labels_by(labels: &[(i64, String, String, String)]) -> Vec<String> {
    let hows: Vec<String> = labels.iter().map(|(.., how)| how.clone()).collect();
    cratarr_domain::label::labels_by(&hows)
}

/// The labels a record's kept facts name by a reference (LBL.4, L12), as the domain's `go_by_reference` decides from what is read
/// here: Discogs' with their ids, MusicBrainz's beside them, each with the label holding it. Each (source, id, name), opened by its
/// reference (`POST /api/labels/open`), never by its name. Blocking.
fn label_refs(serve: &Serve, album: &str, tied: &[(i64, String, String, String)]) -> Result<Vec<(String, String, String)>> {
    let mut named: Vec<(String, String, String)> =
        cratarr_records::app::discogs_facts::album_labels(serve, album)?.into_iter().filter_map(|l| Some(("discogs".to_string(), l.id?.to_string(), l.name))).collect();
    named.extend(cratarr_records::app::discogs_facts::musicbrainz_labels(serve, album)?.into_iter().map(|l| ("musicbrainz".to_string(), l.mbid, l.name)));
    let asked: Vec<(Option<cratarr_store::catalogue::records::Ref>, String)> = named.iter().map(|(s, id, _)| (Some(cratarr_store::catalogue::records::Ref::new(s, "label", id)), String::new())).collect();
    let held = serve.catalogue().labels_shown(&asked)?;
    let facts: Vec<cratarr_domain::label::FactLabel> =
        named.into_iter().zip(held).map(|((source, id, name), holder)| cratarr_domain::label::FactLabel { source, id, name, holder }).collect();
    let tied: Vec<(i64, String)> = tied.iter().map(|(id, name, ..)| (*id, name.clone())).collect();
    Ok(cratarr_domain::label::go_by_reference(&facts, &tied))
}

/// A record's labels as its view names them (A2.5): one a label, its catalogue numbers joined.
fn labels_of(labels: &[(i64, String, String, String)]) -> Vec<Named> {
    let mut out: Vec<Named> = Vec::new();
    for (id, name, catno, _) in labels {
        let id = cratarr_library::ids::label(*id);
        match out.iter_mut().find(|l| l.id == id) {
            Some(shown) if !catno.is_empty() => {
                let joined = shown.catno.take().map_or_else(|| catno.clone(), |c| format!("{c}, {catno}"));
                shown.catno = Some(joined);
            }
            Some(_) => {}
            None => out.push(Named { id, name: name.clone(), catno: Some(catno.clone()).filter(|c| !c.is_empty()), picture: None }),
        }
    }
    out
}

/// The record's entity for this viewer here (RV1): read, then worked out. None: no such record (RV4).
pub fn record_entity(serve: &Serve, id: i64, around: &Around, viewer: &Viewer, place: &Place, off: &[i64]) -> Result<Option<Entity<RecordProperties>>> {
    let Some((rev, facts)) = read(serve, id, around, viewer, place, off)? else { return Ok(None) };
    Ok(Some(entity(&facts, &Seen { viewer, place, off, rev })))
}

/// Each library as the viewer names it, by its catalogue folder (`Serve::folder_of_library`): their own music "Your music",
/// another's by its name, the holding's kind of each (an Incoming one with its fetcher).
pub fn libraries_of(serve: &Serve, used: &[(String, String, cratarr_store::settings::LibraryKind, Option<String>, Option<String>)], viewer: &str) -> Vec<LibraryOf> {
    used.iter()
        .filter_map(|(id, name, kind, owner, fetcher)| {
            let folder = serve.folder_of_library(id)?;
            let mine = owner.as_deref() == Some(viewer) && !viewer.is_empty();
            let library = match kind {
                cratarr_store::settings::LibraryKind::Main => Library::Main,
                cratarr_store::settings::LibraryKind::Incoming => Library::Incoming {
                    fetcher: match fetcher.as_deref() {
                        Some("soulseek") => Fetcher::Soulseek,
                        Some("uploads") => Fetcher::Uploads,
                        _ => Fetcher::Lidarr,
                    },
                    uploader: None,
                },
                cratarr_store::settings::LibraryKind::Own => Library::Own(owner.clone().unwrap_or_default()),
            };
            let name = if mine { cratarr_store::settings::YOUR_MUSIC.to_string() } else { name.clone() };
            Some(LibraryOf { folder: FolderId::from_raw(folder), id: id.clone(), name, library })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratarr_domain::list_values::Rules;
    use cratarr_domain::can::May;
    use cratarr_domain::view::{Is, Section};

    const MUSIC: i64 = 0;
    const IN: i64 = 1;
    const OWN_A: i64 = 2;
    const MORE: i64 = 4;
    const ALL: May = May { request: true, offline: true, playlists: true, share: true };

    fn root() -> Viewer {
        Viewer::new("root", true, None, May::default(), None)
    }

    fn alice() -> Viewer {
        Viewer::new("alice", false, None, ALL, Some(FolderId::from_raw(OWN_A)))
    }

    /// The fixture's libraries: MUSIC and MORE main, IN Lidarr's Incoming, OWN-A alice's own music.
    fn around(viewer: &str) -> Around {
        let lib = |folder: i64, id: &str, name: &str, library: Library| LibraryOf { folder: FolderId::from_raw(folder), id: id.into(), name: name.into(), library };
        let own_name = if viewer == "alice" { "Your music" } else { "alice's music" };
        Around {
            libraries: vec![
                lib(MUSIC, "/music/MUSIC", "MUSIC", Library::Main),
                lib(IN, "/music/IN", "IN", Library::Incoming { fetcher: Fetcher::Lidarr, uploader: None }),
                lib(OWN_A, "/music/own/alice", own_name, Library::Own("alice".into())),
                lib(MORE, "/music/MORE", "MORE", Library::Main),
            ],
            kinds: vec![(MUSIC, Kind::Main), (IN, Kind::Incoming), (OWN_A, Kind::Own), (MORE, Kind::Main)],
            ..Around::default()
        }
    }

    /// Night Ferry `al-<n>`: ten tracks, a copy in each folder named, the files' format and bitrate as given.
    fn night_ferry(serve: &Serve, copies: &[(i64, &str, i64)]) -> i64 {
        let cat = serve.catalogue();
        let record = cat.record_for_tests("Night Ferry", 10);
        for (folder, format, kbps) in copies {
            cat.copy_for_tests(record, cratarr_domain::ids::FolderKey::of_row(*folder));
            cat.db_for_tests()
                .execute("UPDATE files SET format = ?2, bitrate = ?3 WHERE folder = ?1 AND rel LIKE 'copy-' || ?4 || '/%'", rusqlite::params![folder, format, kbps, record])
                .unwrap();
        }
        record
    }

    fn served() -> std::sync::Arc<Serve> {
        let serve = Serve::open(None, Rules::default(), &|_| None).unwrap();
        serve.attach_catalogue(std::sync::Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        serve
    }

    fn answer(serve: &Serve, id: i64, viewer: &Viewer, place: &Place, off: &[i64]) -> Entity<RecordProperties> {
        record_entity(serve, id, &around(&viewer.account), viewer, place, off).unwrap().expect("the record answers")
    }

    fn names(e: &Entity<RecordProperties>) -> Vec<String> {
        e.actions.iter().map(|a| a.name.clone()).collect()
    }

    /// RV1: one answer for a record: its class, id, the rev it was read at, its epoch, its properties, its state, its actions with
    /// their addresses, its sections in the Library's order, its two versions, and where it goes. Never a field of the old shapes
    /// (`not_had`, `have`, `album`, `subject`, `record`). Red first: no record entity (the record's answer is `AlbumView`'s, its
    /// state worked out on the page).
    #[test]
    fn a_record_is_one_entity() {
        let serve = served();
        let id = night_ferry(&serve, &[(MUSIC, "MP3", 320), (IN, "FLAC", 900)]);
        let before = serve.userdata.change_rev().unwrap();
        let e = answer(&serve, id, &alice(), &Place::Library, &[]);
        assert_eq!((e.class.as_str(), e.id.as_str()), ("record", format!("al-{id}").as_str()));
        assert_eq!(e.rev, before, "the change log's newest rev, read before the rows");
        assert!(!e.epoch.is_empty());
        assert_eq!((e.state.is, e.state.words.as_str()), (Is::Had, "In your library"));
        assert_eq!(e.properties.title.value, "Night Ferry");
        assert_eq!(e.sections.first(), Some(&Section::Head));
        assert_eq!(e.sections.get(1), Some(&Section::Play), "the Library's: the Play row right after the head");
        assert_eq!(e.entities.len(), 2, "MUSIC's copy and IN's: two versions");
        assert!(e.actions.iter().all(|a| a.href.starts_with("/api/")), "each action's address");
        let json = serde_json::to_value(&e).unwrap();
        let keys: Vec<&str> = json.as_object().unwrap().keys().map(String::as_str).collect();
        for key in ["class", "id", "rev", "epoch", "properties", "state", "actions", "sections", "entities", "links"] {
            assert!(keys.contains(&key), "{key}");
        }
        let text = json.to_string();
        for never in ["\"not_had\"", "\"have\"", "\"album\":", "\"subject\"", "\"record\":{"] {
            assert!(!text.contains(never), "{never} in {text}");
        }
    }

    /// NAMES.10 (Q1 (a)): the record's credits by id; its line and chips read each credited artist's one name, the spelling credited
    /// most beside its id ("The Jimi Hendrix Experience" for `ar-202`, though the record's own files say "Jimi Hendrix"), joined by the
    /// one formatter. Red first: the line read the record's files' string and the catalogue's birth name. (DC3a 3a-2: the name fact
    /// takes the served row's place, as NAMES.10 says, so the box set's forty files are given as the record pass keeps them, its
    /// spellings beside the id, where DC1a wrote the served row by hand; the asserts stay.)
    #[test]
    fn a_records_artist_line_reads_its_artists_names() {
        let serve = served();
        let id = night_ferry(&serve, &[(MUSIC, "FLAC", 900)]);
        let cat = serve.catalogue();
        let (person, group) = (cat.artist_for("Jimi Hendrix").unwrap(), cat.artist_for("Glass Harbour").unwrap());
        cat.db_for_tests().execute("UPDATE records SET artist = 'Jimi Hendrix' WHERE id = ?1", [id]).unwrap();
        for (position, artist) in [group, person].iter().enumerate() {
            cat.db_for_tests().execute("INSERT INTO record_artists (record, artist, position, how) VALUES (?1, ?2, ?3, 'files')", rusqlite::params![id, artist, position as i64]).unwrap();
        }
        let line = |serve: &Serve| {
            let e = answer(serve, id, &alice(), &Place::Library, &[]);
            let named: Vec<(String, String)> = e.properties.artists.value.iter().map(|n| (n.id.clone(), n.name.clone())).collect();
            (named, e.properties.credit.clone())
        };
        let ids = (cratarr_library::ids::artist(group), cratarr_library::ids::artist(person));
        assert_eq!(line(&serve), (vec![(ids.0.clone(), "Glass Harbour".into()), (ids.1.clone(), "Jimi Hendrix".into())], "Glass Harbour & Jimi Hendrix".to_string()), "no served row: its own name");
        // The group's id spelled most by its files beside it (a box set's forty files to this record's seventeen), as the record pass
        // keeps each record's spelling of each artist it credits; the names worked out as a pass ends.
        let box_set = cat.record_for_tests("Live at Monterey", 2);
        cat.db_for_tests()
            .execute(
                "INSERT INTO record_artists (record, artist, position, how, spelled, spelled_key, files, folder, rank) VALUES (?1, ?2, 0, 'files', 'The Jimi Hendrix Experience', 'the jimi hendrix experience', 40, 0, 2)",
                rusqlite::params![box_set, person],
            )
            .unwrap();
        cat.db_for_tests()
            .execute("UPDATE record_artists SET spelled = 'Jimi Hendrix', spelled_key = 'jimi hendrix', files = 17, folder = 0, rank = 2 WHERE record = ?1 AND artist = ?2", rusqlite::params![id, person])
            .unwrap();
        cat.names_again_for_tests();
        let (named, credit) = line(&serve);
        assert_eq!(named[1], (ids.1.clone(), "The Jimi Hendrix Experience".to_string()), "by its id, its one name");
        assert_eq!(credit, "Glass Harbour & The Jimi Hendrix Experience", "never the files' string");
    }

    /// NAMES.15's DC1a half, a guard: the record's sheet offers no files line, plan or run for a name or a credit (OQ-NAMES-2 (a),
    /// OQ-NAMES-6 (a): writing is 0.19's), whoever opens it, whatever its files say beside its credit.
    #[test]
    fn names_write_nothing_in_018() {
        let serve = served();
        let id = night_ferry(&serve, &[(MUSIC, "FLAC", 900)]);
        let cat = serve.catalogue();
        let group = cat.artist_for("The Jimi Hendrix Experience").unwrap();
        cat.db_for_tests().execute("INSERT INTO record_artists (record, artist, position, how) VALUES (?1, ?2, 0, 'files')", rusqlite::params![id, group]).unwrap();
        for viewer in [root(), alice()] {
            let e = answer(&serve, id, &viewer, &Place::Library, &[]);
            for a in &e.actions {
                let said = format!("{} {} {}", a.name, a.title, a.href).to_lowercase();
                assert!(!["write", "retag", "tags", "rename", "credit"].iter().any(|w| said.contains(w)), "{said}");
            }
        }
    }

    /// RV2: a record not had has the same shape, its state saying what it is; no action that needs a copy.
    #[test]
    fn a_record_not_had_is_the_same_entity_with_its_own_state() {
        let serve = served();
        let had = night_ferry(&serve, &[(MUSIC, "FLAC", 900)]);
        let answered = serve.catalogue().record_for_tests("Answered", 0);
        let (a, b) = (answer(&serve, had, &alice(), &Place::Search, &[]), answer(&serve, answered, &alice(), &Place::Search, &[]));
        let keys = |e: &Entity<RecordProperties>| serde_json::to_value(&e.properties).unwrap().as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys(&a), keys(&b), "the same keys in both");
        assert_eq!((b.state.is, b.state.words.as_str()), (Is::NotHad, "Not in your library"));
        assert!(b.entities.is_empty());
        let offered = names(&b);
        assert!(offered.contains(&"want".to_string()));
        for never in ["favourite", "rating", "download", "sync", "delete", "edit", "play"] {
            assert!(!offered.iter().any(|n| n == never), "{never} on a record not had, no preview: {offered:?}");
        }
    }

    /// RV3: a merged record answers as the one it went into; its actions act on that one.
    #[test]
    fn a_merged_record_answers_as_the_one_it_went_into() {
        let serve = served();
        let into = night_ferry(&serve, &[(MUSIC, "FLAC", 900)]);
        let merged = serve.catalogue().record_for_tests("Night Ferry", 0);
        serve.catalogue().db_for_tests().execute("UPDATE records SET merged_into = ?2 WHERE id = ?1", [merged, into]).unwrap();
        let e = answer(&serve, merged, &alice(), &Place::Library, &[]);
        assert_eq!(e.id, format!("al-{into}"));
        assert!(e.actions.iter().all(|a| !a.href.contains(&format!("al-{merged}"))), "no address names the merged id");
        assert!(record_entity(&serve, 999_999, &around("alice"), &alice(), &Place::Library, &[]).unwrap().is_none(), "never made: none");
    }

    /// HD13: a copy goes while it is shown: the build marks every file gone, the log gets the record at a new rev, and its sheet
    /// says "Was in MUSIC until …", with no Play row and no Library section.
    #[test]
    fn a_copy_gone_logs_its_record() {
        let serve = served();
        let id = night_ferry(&serve, &[(MUSIC, "FLAC", 900)]);
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let shown = answer(&serve, id, &root(), &Place::Library, &[]);
        assert!(names(&shown).contains(&"play".to_string()));
        serve.catalogue().db_for_tests().execute("UPDATE files SET gone_at = 1000", []).unwrap();
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let after = answer(&serve, id, &root(), &Place::Library, &[]);
        assert!(after.rev > shown.rev, "logged at a new rev: {} then {}", shown.rev, after.rev);
        assert_eq!((after.state.is, after.state.words.as_str(), after.state.at), (Is::Retired, "Was in MUSIC until", Some(1000)));
        assert!(!names(&after).contains(&"play".to_string()), "never Play on a copy gone");
        assert!(!after.sections.contains(&Section::Library));
    }

    /// HD14: one read for one view: the holding, the versions and the Library section agree with themselves, a writer between the
    /// rev and the rows notwithstanding: the rev is read first, so the rows can only be newer than it says.
    #[test]
    fn a_view_reads_its_copies_once() {
        let serve = served();
        let id = night_ferry(&serve, &[(MUSIC, "FLAC", 900), (MORE, "MP3", 320)]);
        let e = answer(&serve, id, &root(), &Place::Library, &[]);
        assert_eq!(e.entities.len(), 2);
        // MORE's copy goes: the next read's holding, versions and Library section all lose it at once.
        serve.catalogue().db_for_tests().execute("UPDATE files SET gone_at = 1000 WHERE folder = ?1", [MORE]).unwrap();
        let after = answer(&serve, id, &root(), &Place::Library, &[]);
        assert!(after.entities.is_empty(), "one version left: no Versions section");
        assert!(after.actions.iter().all(|a| !a.title.contains("MORE") || a.title.starts_with("Move to MORE")), "no action of MORE's copy");
        assert_eq!(after.state.is, Is::Had);
    }

    /// CN4: the Play row is offered where a copy plays here, or a preview: with MUSIC off an Incoming copy does not play by itself
    /// (Play from IN in the Library section); with MUSIC and IN off, none; a record not had with a Bandcamp page, the preview's Play;
    /// without, none. The reading key plays too.
    #[test]
    fn the_play_row_is_offered_where_a_copy_plays_or_a_preview() {
        let serve = served();
        let id = night_ferry(&serve, &[(MUSIC, "MP3", 320), (IN, "FLAC", 900)]);
        let (alice, key) = (alice(), Viewer::new("root", true, Some(cratarr_domain::can::Scope::Read), May::default(), None));
        let all = answer(&serve, id, &alice, &Place::Library, &[]);
        assert!(names(&all).contains(&"play".to_string()));
        // Changed by design (the owner: a record opened plays its own files, a switch only hides): with MUSIC off, or MUSIC and IN,
        // its Play still plays a present copy.
        let music_off = answer(&serve, id, &alice, &Place::Library, &[MUSIC]);
        assert!(names(&music_off).contains(&"play".to_string()), "a present copy plays, its library off here: {:?}", names(&music_off));
        let both_off = answer(&serve, id, &alice, &Place::Library, &[MUSIC, IN]);
        assert!(names(&both_off).contains(&"play".to_string()), "every library off here: a present copy still plays");
        assert!(names(&answer(&serve, id, &key, &Place::Library, &[])).contains(&"play".to_string()), "the reading key plays");
        let answered = serve.catalogue().record_for_tests("Answered", 0);
        assert!(!names(&answer(&serve, answered, &alice, &Place::Search, &[])).contains(&"play".to_string()), "no preview, no Play");
        let page = "https://kitetheory.example.org/album/answered";
        serve.catalogue().set_reference(&format!("al-{answered}"), &cratarr_store::catalogue::identity::Ref::new("bandcamp", "album", page), "hand").unwrap();
        let previewed = answer(&serve, answered, &alice, &Place::Search, &[]);
        let play = previewed.actions.iter().find(|a| a.name == "play").expect("the preview's Play row");
        assert!(play.href.starts_with("/api/albums/bandcamp/"), "the preview's album view: {}", play.href);
    }

    /// CN4: a record not had whose Bandcamp page was read with no track Bandcamp lets be heard (its page's count 0, `bandcamp_pages`)
    /// offers no Play: its preview cannot play. Not read yet, or with a track to hear, its preview's Play stays.
    #[test]
    fn a_bandcamp_page_with_nothing_to_hear_offers_no_play() {
        let serve = served();
        let alice = alice();
        let answered = serve.catalogue().record_for_tests("In A Garden", 0);
        let page = "https://gardens.bandcamp.com/album/in-a-garden";
        serve.catalogue().set_reference(&format!("al-{answered}"), &cratarr_store::catalogue::identity::Ref::new("bandcamp", "album", page), "hand").unwrap();
        assert!(names(&answer(&serve, answered, &alice, &Place::Search, &[])).contains(&"play".to_string()), "not read yet: its Play");
        serve.catalogue().keep_bandcamp_page(page, 0, 1).unwrap();
        let none = answer(&serve, answered, &alice, &Place::Search, &[]);
        for never in ["play", "shuffle", "play_next", "add_to_queue"] {
            assert!(!names(&none).iter().any(|n| n == never), "{never}: nothing to hear: {:?}", names(&none));
        }
        assert!(names(&none).contains(&"want".to_string()), "Want stays");
        serve.catalogue().keep_bandcamp_page(page, 2, 2).unwrap();
        assert!(names(&answer(&serve, answered, &alice, &Place::Search, &[])).contains(&"play".to_string()), "a track to hear: its Play");
    }

    /// CN4 (the owner, Papillon: its header's Play played Bandcamp's preview while its tracks played its files): a record whose only
    /// copy is an Incoming arrival plays that copy from Play, Shuffle, Play next and Add to queue, its library switched off here or
    /// not; its Bandcamp page is never its Play while a copy is present anywhere.
    #[test]
    fn a_record_with_a_present_copy_never_plays_its_preview() {
        let serve = served();
        let id = night_ferry(&serve, &[(IN, "FLAC", 900)]);
        let page = "https://flashbulb.example.org/album/papillon";
        serve.catalogue().set_reference(&format!("al-{id}"), &cratarr_store::catalogue::identity::Ref::new("bandcamp", "album", page), "link").unwrap();
        let alice = alice();
        for off in [&[][..], &[IN][..]] {
            let e = answer(&serve, id, &alice, &Place::Library, off);
            let play = e.actions.iter().find(|a| a.name == "play").unwrap_or_else(|| panic!("Play, off {off:?}: {:?}", names(&e)));
            assert_eq!(play.href, format!("/api/albums/cratarr/al-{id}"), "its own album, off {off:?}");
            assert!(e.actions.iter().all(|a| !a.href.contains("/api/albums/bandcamp/")), "no preview beside a copy, off {off:?}");
            for queued in ["shuffle", "play_next", "add_to_queue"] {
                assert!(names(&e).iter().any(|n| n == queued), "{queued}, off {off:?}: {:?}", names(&e));
            }
        }
    }

    /// LV2: a view's version is the rev it was read at: a copy deleted after the read is logged above it, so the cached view is
    /// stale and read again, MUSIC's alone then.
    #[test]
    fn a_view_is_versioned_by_the_log_it_was_read_at() {
        let serve = served();
        let id = night_ferry(&serve, &[(MUSIC, "FLAC", 900), (IN, "MP3", 320)]);
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let first = answer(&serve, id, &alice(), &Place::Library, &[]);
        assert_eq!(first.rev, serve.userdata.change_rev().unwrap());
        serve.catalogue().db_for_tests().execute("UPDATE files SET gone_at = 1000 WHERE folder = ?1", [IN]).unwrap();
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let logged = serve.userdata.change_rev().unwrap();
        assert!(logged > first.rev, "the delete is logged above the read: {logged} > {}", first.rev);
        let again = answer(&serve, id, &alice(), &Place::Library, &[]);
        assert!(again.rev >= logged);
        assert!(again.entities.is_empty(), "MUSIC's alone");
    }

    /// A record's sources' lists and facts as a read keeps them, on its references.
    fn tracks(n: u32, ms: i64) -> Vec<cratarr_domain::facts::RefTrack> {
        (1..=n).map(|p| cratarr_domain::facts::RefTrack { side: None, disc: 1, position: p, title: format!("Track {p}"), length_ms: Some(ms), recording: None }).collect()
    }

    fn held(serve: &Serve, record: i64, refs: &[(&str, &str, &str, &str)]) {
        for (source, kind, value, how) in refs {
            serve.catalogue().set_reference(&cratarr_library::ids::record(record), &cratarr_store::catalogue::records::Ref::new(source, kind, value), how).unwrap();
        }
    }

    fn says(serve: &Serve, record: i64, fact: &str, source: &str, kind: &str, value: &str, said: &str) {
        let of = cratarr_store::catalogue::facts::of_ref(kind, value);
        serve.catalogue().said(record, fact, source, &of, Some(said), 1).unwrap();
    }

    /// VR39 (FA13, M10, OQ-VR-9 (c); the entity's half of the domain's `resolve_year`/`resolve_type`): Salt Lines, not had,
    /// MusicBrainz 2014 on `G70`, Discogs 2015 on `M70`: its year two versions, none chosen, and the Head none; Bandcamp's 2014 on
    /// `P70` joins MusicBrainz's version; a guess's year (`R70s`, found by its names) counts in nothing. Its type: none while its
    /// sources differ ("Album" twice beside Bandcamp's "EP"), theirs once all agree, its why said (revised by the owner, 2026-11-21
    /// 13:59: no majority). Low Ceiling, one each: no type until root picks Discogs' list
    /// (11 tracks, 52:00), then the release type rule's over it, "by the picked list", and the picked release's year. A had record's
    /// year is its files', its type the rule's. Red first: the year one value with no versions, the type the record's own column.
    /// VR49 (the entity's half; the domain's `a_records_secondaries_are_one_set_naming_their_sources`): (c) Salt Lines, not had:
    /// MusicBrainz's Live on `G70`, Discogs' Live and Remix on `M70`: one set, each word naming its sources; (e) Thin Walls: its only
    /// reference a guess saying Live: none; (d) Low Ceiling: Discogs' Compilation; root's Live by hand, alone; after Reset,
    /// Compilation [discogs]. Red first: the view carried no secondaries.
    #[test]
    fn a_records_secondaries_name_their_sources_on_its_view() {
        let serve = served();
        let words = |e: &Entity<RecordProperties>| e.properties.secondary.iter().flatten().map(|v| (v.value.clone(), v.by.join(","))).collect::<Vec<_>>();
        let pairs = |p: &[(&str, &str)]| p.iter().map(|(w, by)| (w.to_string(), by.to_string())).collect::<Vec<_>>();
        let salt = serve.catalogue().record_for_tests("Salt Lines", 0);
        held(&serve, salt, &[("musicbrainz", "release-group", "G70", "link"), ("discogs", "master", "M70", "link")]);
        says(&serve, salt, "secondary", "musicbrainz", "release-group", "G70", r#"["live"]"#);
        says(&serve, salt, "secondary", "discogs", "master", "M70", r#"["live","remix"]"#);
        let e = answer(&serve, salt, &alice(), &Place::Search, &[]);
        assert_eq!(words(&e), pairs(&[("live", "musicbrainz,discogs"), ("remix", "discogs")]), "(c)");
        let thin = serve.catalogue().record_for_tests("Thin Walls", 0);
        held(&serve, thin, &[("musicbrainz", "release", "R80s", "search")]);
        says(&serve, thin, "secondary", "musicbrainz", "release", "R80s", r#"["live"]"#);
        assert!(words(&answer(&serve, thin, &alice(), &Place::Search, &[])).is_empty(), "(e) a guess counts nowhere");
        let low = serve.catalogue().record_for_tests("Low Ceiling", 0);
        held(&serve, low, &[("discogs", "release", "D72", "link")]);
        says(&serve, low, "secondary", "discogs", "release", "D72", r#"["compilation"]"#);
        let album = cratarr_library::ids::record(low);
        serve.userdata.set_overrides(std::slice::from_ref(&album), &[("secondary".to_string(), Some(serde_json::json!(["live"])))], 1).unwrap();
        assert_eq!(words(&answer(&serve, low, &root(), &Place::Search, &[])), pairs(&[("live", "hand")]), "(d) the hand's list, final");
        serve.userdata.set_overrides(std::slice::from_ref(&album), &[("secondary".to_string(), None)], 2).unwrap();
        assert_eq!(words(&answer(&serve, low, &root(), &Place::Search, &[])), pairs(&[("compilation", "discogs")]), "(d) after Reset");
    }

    #[test]
    fn a_records_year_and_type_are_resolved_none_chosen() {
        let serve = served();
        let salt = serve.catalogue().record_for_tests("Salt Lines", 0);
        held(&serve, salt, &[("musicbrainz", "release-group", "G70", "link"), ("discogs", "master", "M70", "link"), ("bandcamp", "album", "P70", "link"), ("musicbrainz", "release", "R70s", "search")]);
        says(&serve, salt, "year", "musicbrainz", "release-group", "G70", "2014");
        says(&serve, salt, "year", "discogs", "master", "M70", "2015");
        says(&serve, salt, "year", "musicbrainz", "release", "R70s", "1999");
        let versions = |e: &Entity<RecordProperties>| e.properties.year.versions.iter().map(|v| (v.value, v.by.join(","))).collect::<Vec<_>>();
        let e = answer(&serve, salt, &alice(), &Place::Search, &[]);
        assert_eq!(e.properties.year.value, None, "the Head shows no year until a hand picks");
        assert_eq!(versions(&e), [(Some(2014), "musicbrainz".to_string()), (Some(2015), "discogs".to_string())], "a guess's 1999 is none");
        says(&serve, salt, "year", "bandcamp", "album", "P70", "2014");
        let e = answer(&serve, salt, &alice(), &Place::Search, &[]);
        assert_eq!(versions(&e), [(Some(2014), "musicbrainz,bandcamp".to_string()), (Some(2015), "discogs".to_string())]);
        for (source, kind, value, said) in [("musicbrainz", "release-group", "G70", "Album"), ("discogs", "master", "M70", "Album"), ("bandcamp", "album", "P70", "EP")] {
            says(&serve, salt, "type", source, kind, value, said);
        }
        let e = answer(&serve, salt, &alice(), &Place::Search, &[]);
        assert_eq!((e.properties.kind.value.clone(), e.properties.type_why.as_str()), (None, ""), "Album, Album, EP: none until a hand picks");
        says(&serve, salt, "type", "bandcamp", "album", "P70", "Album");
        let e = answer(&serve, salt, &alice(), &Place::Search, &[]);
        assert_eq!((e.properties.kind.value.as_deref(), e.properties.type_why.as_str()), (Some("Album"), "by its sources"), "all agree");
        let low = serve.catalogue().record_for_tests("Low Ceiling", 0);
        held(&serve, low, &[("musicbrainz", "release-group", "G72", "link"), ("discogs", "release", "D72", "link")]);
        says(&serve, low, "type", "musicbrainz", "release-group", "G72", "EP");
        says(&serve, low, "type", "discogs", "release", "D72", "Album");
        says(&serve, low, "year", "musicbrainz", "release-group", "G72", "2015");
        says(&serve, low, "year", "discogs", "release", "D72", "2016");
        let e = answer(&serve, low, &alice(), &Place::Search, &[]);
        assert_eq!((e.properties.kind.value.clone(), e.properties.type_why.as_str()), (None, ""), "one each: no tie broken by a source's name");
        let discogs = cratarr_domain::facts::Reference::new("discogs", "release", "D72");
        serve.catalogue().keep_list(low, &discogs, &tracks(11, 52 * 60_000 / 11), 1).unwrap();
        serve.catalogue().pick_list(low, Some(&discogs)).unwrap();
        let e = answer(&serve, low, &root(), &Place::Search, &[]);
        assert_eq!((e.properties.kind.value.as_deref(), e.properties.type_why.as_str()), (Some("album"), "by the picked list"));
        assert_eq!((e.properties.year.value, e.properties.year.versions.len()), (Some(2016), 2), "the picked release's year, the versions still said");
        let had = night_ferry(&serve, &[(MUSIC, "FLAC", 900)]);
        serve.catalogue().db_for_tests().execute("UPDATE records SET year = 2014, kind = 'album' WHERE id = ?1", [had]).unwrap();
        says(&serve, had, "year", "discogs", "release", "D42", "2015");
        let e = answer(&serve, had, &alice(), &Place::Library, &[]);
        assert_eq!((e.properties.year.value, e.properties.year.by.first().map(String::as_str)), (Some(2014), Some("files")), "FA1: the files decide");
        assert!(e.properties.year.versions.is_empty(), "Discogs' 2015 no version of a had record");
        assert_eq!(e.properties.type_why, "by the release type rule");
    }

    /// VR6 and FA7 (twins, one test; the record entity's half): Answered, not had, shows MusicBrainz's 9 alone, one version, no
    /// Versions section; (a) Bandcamp's 9 agreeing joins it, still one; (b) Discogs' 11 makes two versions, none marked; (c)
    /// MusicBrainz's re-read of the same release gives 10, that reference's row replaced (one row a reference): three, "9 tracks ·
    /// Bandcamp", "10 tracks · MusicBrainz", "11 tracks · Discogs"; (d) Discogs switched off: its row kept with its `at`, still a
    /// version (the entity reads what is kept, never a source). Each step logged (LV1). Never the first list keeping its mark
    /// because it came first. Red first: no Tracklist lines (part 1: copies and editions alone).
    #[test]
    fn a_later_list_joins_or_splits_the_versions() {
        let serve = served();
        let cat = serve.catalogue().clone();
        let answered = cat.record_for_tests("Answered", 0);
        let (mb, bc, dc) = (
            cratarr_domain::facts::Reference::new("musicbrainz", "release", "R7"),
            cratarr_domain::facts::Reference::new("bandcamp", "album", "P7"),
            cratarr_domain::facts::Reference::new("discogs", "release", "D7"),
        );
        let lines = || -> Vec<(Option<u16>, String, bool)> {
            answer(&serve, answered, &root(), &Place::Search, &[]).entities.iter().map(|v| (v.tracks, v.sources.join(", "), v.plays)).collect()
        };
        let logged = |before: i64| {
            serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
            let now = serve.userdata.change_rev().unwrap();
            assert!(now > before, "each step one change row (LV1): {now} > {before}");
            now
        };
        let rev = serve.userdata.change_rev().unwrap();
        cat.keep_list(answered, &mb, &tracks(9, 200_000), 1).unwrap();
        let rev = logged(rev);
        assert!(lines().is_empty(), "one version: no Versions section");
        cat.keep_list(answered, &bc, &tracks(9, 200_000), 2).unwrap();
        let rev = logged(rev);
        assert!(lines().is_empty(), "(a) Bandcamp's agreeing list joins it: one version");
        cat.keep_list(answered, &dc, &tracks(11, 200_000), 3).unwrap();
        let rev = logged(rev);
        assert_eq!(lines(), [(Some(9), "MusicBrainz, Bandcamp".to_string(), false), (Some(11), "Discogs".to_string(), false)], "(b) two, none marked");
        cat.keep_list(answered, &mb, &tracks(10, 200_000), 4).unwrap();
        logged(rev);
        let three = [(Some(9), "Bandcamp".to_string(), false), (Some(10), "MusicBrainz".to_string(), false), (Some(11), "Discogs".to_string(), false)];
        assert_eq!(lines(), three, "(c) the release's row replaced: three");
        assert_eq!(cat.lists_kept(answered).unwrap().iter().filter(|l| l.reference == mb).count(), 1, "(c) one row a reference");
        let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
        let lines_off = lines();
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
        assert_eq!(lines_off, three, "(d) switched off: Discogs' list still a version");
        assert_eq!(cat.lists_kept(answered).unwrap().iter().find(|l| l.reference == dc).map(|l| l.at), Some(3), "(d) kept with its at");
    }

    /// RS4: copies and editions are one Versions list, the copy that plays first and marked, the others to play from; a record of
    /// one version has none. RS5: the list follows the place's set: with MUSIC off from the Library, MUSIC's line goes and IN's is
    /// not marked; from a playlist the same (it follows the switch since 21:37).
    #[test]
    fn copies_and_editions_are_one_versions_list() {
        let serve = served();
        let id = night_ferry(&serve, &[(MUSIC, "MP3", 320), (IN, "FLAC", 900)]);
        let e = answer(&serve, id, &alice(), &Place::Library, &[]);
        let lines: Vec<(Option<String>, Option<String>, bool)> = e.entities.iter().map(|v| (v.library.clone(), v.quality.clone(), v.plays)).collect();
        assert_eq!(lines, [(Some("MUSIC".into()), Some("MP3 320 kbps".into()), true), (Some("IN".into()), Some("FLAC".into()), false)]);
        assert_eq!(e.entities.iter().filter(|v| v.plays).count(), 1, "one line plays");
        assert!(e.entities[0].action.is_none(), "the line that plays has no tap");
        let one = night_ferry(&serve, &[(MORE, "FLAC", 900)]);
        assert!(answer(&serve, one, &alice(), &Place::Library, &[]).entities.is_empty(), "one version: no section");
    }

    /// CHECK-DC1's ruling 6 (the cost): the copy reader reads every file's tags of the records it is asked (34k files, 670k tag rows on
    /// production, under 768 MB), so no list may call it once per row: each caller reads once for a whole list, or one record for one
    /// view, story or handler. Every caller is named here with its shape; a new one is added only with its own.
    #[test]
    fn the_copy_reader_is_read_once_per_list() {
        const READERS: [&str; 5] = ["catalogue().copies_of(", "cat.copies_of(", ".copies_held(", ".requested_held(", ".record_read("];
        // (file, calls): what each reads.
        let allowed: [(&str, usize, &str); 8] = [
            ("requests/src/app/intake_card.rs", 1, "one arrival's \"Which release\" row (F53: `which_release_row`)"),
            ("app/src/app/core/records.rs", 1, "one record: its view, or the handler deciding (`decided`)"),
            ("store/src/catalogue/adding.rs", 1, "one record: the copy the gate places, named from its facts (COU.15)"),
            ("incoming/src/app/albums.rs", 1, "one record's copies judged for copying (`judged_copies`: VR28, by the holding's pairs)"),
            ("playing/src/app/device_index.rs", 1, "every record of the index at once, at its build"),
            ("requests/src/app/requests.rs", 2, "every open request's record at once (`records_held`); one request's story (`held_for`)"),
            ("requests/src/app/had_vectors.rs", 1, "the vectors' records at once (a test)"),
            ("store/src/catalogue/holding.rs", 0, "the readers themselves"),
        ];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut found: Vec<(String, usize)> = Vec::new();
        // Every crate's production code (`code::walk`: no test's, whatever its file or gate); the readers themselves read as they like.
        for (path, code) in cratarr_test_utils::code::walk(&root).unwrap() {
            if path.ends_with("store/src/catalogue/holding.rs") {
                continue;
            }
            let calls: usize = READERS.iter().map(|r| code.matches(r).count()).sum::<usize>();
            if calls > 0 {
                found.push((path.strip_prefix(&root).unwrap().to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/"), calls));
            }
        }
        for (file, calls) in &found {
            let named = allowed.iter().find(|(f, _, _)| f == file).unwrap_or_else(|| panic!("{file} reads a record's copies ({calls}): name it here, read once per list"));
            assert!(*calls <= named.1, "{file}: {calls} reads of a record's copies, {} named ({})", named.1, named.2);
        }
    }

    #[test]
    fn versions_follow_the_places_library_set() {
        let serve = served();
        let id = night_ferry(&serve, &[(MUSIC, "MP3", 320), (IN, "FLAC", 900), (MORE, "FLAC", 900)]);
        let off = answer(&serve, id, &alice(), &Place::Library, &[MUSIC]);
        let libraries: Vec<Option<String>> = off.entities.iter().map(|v| v.library.clone()).collect();
        assert_eq!(libraries, [Some("MORE".into()), Some("IN".into())], "MUSIC's gone; MORE plays, IN after it");
        assert!(off.entities.iter().all(|v| v.library.as_deref() != Some("IN") || !v.plays), "IN's never marked plays");
        let every = answer(&serve, id, &alice(), &Place::Work, &[MUSIC]);
        assert_eq!(every.entities.len(), 3, "a work counts every library");
    }

    /// The record's "Go to" links for labels, as its sheet offers them: (title, href).
    fn go_labels(e: &Entity<RecordProperties>) -> Vec<(String, String)> {
        e.links.iter().filter(|l| l.name == "go_label").map(|l| (l.title.clone(), l.href.clone())).collect()
    }

    /// SCENARIOS-DC3 LBL.4 (L12): every Go to opens the label's page. `al-331`, tied to `la-301` (its files' "Warp"; Discogs' "Warp
    /// Records" `dc:L23`, one label by bare key) and to `la-304`: one "Go to" a label of the record, by its id, from the record's `labels`
    /// (each `{ id, name, catno }`); `al-361`, whose house's Discogs facts name "Mo Wax" `dc:L9` with no label row: "Go to Mo Wax" opens
    /// through `POST /api/labels/open` by `dc:L9`; `al-351`, "Not On Label": no Go to. Never a Go to by a name; the chips' order worked
    /// out on the page. Red first: no "Go to label" anywhere.
    #[test]
    fn every_go_to_label_opens_its_page() {
        let serve = served();
        let cat = serve.catalogue();
        let warp = cat.open_label(&cratarr_store::catalogue::records::Ref::new("discogs", "label", "23"), "Warp", true).unwrap();
        let leaving = cat.label_for("Leaving Records").unwrap();
        let selected = night_ferry(&serve, &[(MUSIC, "FLAC", 900)]);
        cat.tie_label(selected, warp, "WARP LP 21").unwrap();
        cat.tie_label(selected, leaving, "").unwrap();
        let e = answer(&serve, selected, &alice(), &Place::Library, &[]);
        let labels: Vec<(String, String, Option<String>)> = e.properties.labels.value.iter().map(|l| (l.id.clone(), l.name.clone(), l.catno.clone())).collect();
        assert_eq!(labels, [(format!("la-{warp}"), "Warp".to_string(), Some("WARP LP 21".to_string())), (format!("la-{leaving}"), "Leaving Records".to_string(), None)]);
        assert_eq!(go_labels(&e), [("Go to Warp".to_string(), format!("label:la-{warp}")), ("Go to Leaving Records".to_string(), format!("label:la-{leaving}"))], "one a label, by its id");
        // A label the house's Discogs facts name, no row: through the open, by its reference.
        let mo_wax = night_ferry(&serve, &[(MUSIC, "FLAC", 900)]);
        let facts = serde_json::json!({ "labels": [{ "name": "Mo Wax", "catno": "MW 059", "id": 9 }] });
        serve.userdata.set_discogs_facts(&format!("album:al-{mo_wax}"), Some(&facts.to_string()), 1).unwrap();
        let e = answer(&serve, mo_wax, &alice(), &Place::Library, &[]);
        assert_eq!(go_labels(&e), [("Go to Mo Wax".to_string(), "label-open:discogs/9".to_string())], "by its reference, never its name");
        // "Not On Label": no label, no Go to.
        let self_released = night_ferry(&serve, &[(MUSIC, "FLAC", 900)]);
        let facts = serde_json::json!({ "labels": [{ "name": "Not On Label", "catno": "none", "id": 1818 }] });
        serve.userdata.set_discogs_facts(&format!("album:al-{self_released}"), Some(&facts.to_string()), 1).unwrap();
        assert!(go_labels(&answer(&serve, self_released, &alice(), &Place::Library, &[])).is_empty(), "Not On Label: none");
    }
}
