//! GEN's tests on the whole app (SCENARIOS-GEN, GEN steps 2–5): Bandcamp's tags kept from every read of a record's own Bandcamp
//! page, never from a candidate page, never fetched for themselves (GEN.60); the services' and the typed words split by their
//! own rules on their paths (GEN.7's two paths that GEN C1 left: GEN.4, GEN.25); one link function (GEN.22).

use std::path::Path;

use super::App;
use cratarr_store::catalogue::records::Ref;

const QUAY: &str = "https://quaylights.bandcamp.com/album/quay-lights";
const CANDIDATE: &str = "https://ferryman.bandcamp.com/album/night-ferry";

/// A fake Bandcamp's album page as its schema.org description lists its keywords, read by the client's own parser and kept as if
/// just read: every read below is served it, and none asks Bandcamp.
fn page(url: &str, keywords: &[&str]) -> cratarr_outside::bandcamp::Album {
    let data = r#"{"artist":"Quay","current":{"title":"Quay Lights"},"trackinfo":[{"track_num":1,"title":"One","duration":100.0}]}"#;
    let esc = data.replace('"', "&quot;");
    let ld = serde_json::json!({ "@type": "MusicAlbum", "keywords": keywords }).to_string();
    let html = format!(r#"<script type="application/ld+json">{ld}</script><script data-tralbum="{esc}"></script>"#);
    cratarr_outside::bandcamp::parse_album(&html, url).unwrap()
}

/// Every row Bandcamp has in the stored words: (subject, word, kind, weight).
fn bandcamp_rows(c: &super::every_copy::Copies) -> Vec<(String, String, String, f64)> {
    let mut rows: Vec<_> = c.serve.userdata.all_words().unwrap().into_iter().filter(|r| r.1 == "bandcamp").map(|(s, _, w, k, x)| (s, w, k, x)).collect();
    rows.sort_by(|a, b| a.1.cmp(&b.1));
    rows
}

/// GEN.60 (OQ-GEN-25): each of Cratarr's own reads of a record's own Bandcamp page keeps its tags as that record's words (source
/// "bandcamp", kind tag, 1.0 each, as the page lists them); a candidate page keeps nothing for any record; nothing is fetched for
/// the tags; with Bandcamp switched off nothing new is kept.
#[tokio::test(flavor = "multi_thread")]
async fn bandcamps_tags_are_kept_from_every_read_of_the_records_own_page() {
    let state = cratarr_records::app::references::TestState::set().await;
    let c = super::every_copy::two_copies("bandcamp-tags", false);
    // The server's fake (G4): every outside question its reads ask answered and counted there, none answered (404).
    let fake = cratarr_outside::app::fake::Fake::new(std::sync::Arc::new(|_: &cratarr_outside::app::fake::Asked| Some((404, String::new()))));
    assert!(c.serve.attach_outside(cratarr_outside::app::outside::Outside::faked(fake.clone())), "the fake attached before their first use");
    let by = cratarr_outside::app::outside::By::job(&c.serve.outside(), &cratarr_core::run::job::Job::for_tests());
    let quay = c.album.clone();
    assert!(cratarr_library::ids::record_number(&quay).is_some(), "{quay}: a record of the catalogue");
    c.serve.catalogue().set_reference(&quay, &Ref::new("bandcamp", "album", QUAY), "hand").unwrap();
    cratarr_outside::bandcamp::Bandcamp::get().keep(page(QUAY, &["electronic", "Electronic", "downtempo", " Paris "]));
    cratarr_outside::bandcamp::Bandcamp::get().keep(page(CANDIDATE, &["ambient", "Oslo"]));
    let d = cratarr_catalogue::tags::fixtures::dir("gen-words-app");
    std::fs::create_dir_all(d.join(cratarr_store::playlists::PLAYLIST_DIR)).unwrap();
    let cfg = cratarr_core::config::Config::from_lookup(|_| None).unwrap();
    let saved = cratarr_store::settings::Saved { music_folder: Some(d.to_string_lossy().into_owned()), ..Default::default() };
    let app = App::new(cfg, saved, cratarr_store::settings::Origin::Env, Some(c.serve.clone())).await.unwrap();
    let subject = format!("album:{quay}");
    let want: Vec<(String, String, String, f64)> = ["Paris", "downtempo", "electronic"].iter().map(|w| (subject.clone(), w.to_string(), "tag".to_string(), 1.0)).collect();
    let forget = || c.serve.userdata.set_words(&subject, "bandcamp", &[], true, 1).unwrap();
    // (1) The References GET keeps nothing (LK.A2, changed by design: GEN.60's keeping under GETs moved into `record:read`); the
    // record's open does, its job reading its own page by its link.
    cratarr_records::app::references::of(&app, &quay).await.unwrap();
    assert_eq!(bandcamp_rows(&c), [], "LK.A2: the References GET keeps nothing");
    let record = cratarr_library::ids::record_number(&quay).unwrap();
    cratarr_records::app::references::begin_read(c.serve.clone(), record, by.clone()).await;
    for _ in 0..500 {
        if !bandcamp_rows(&c).is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(bandcamp_rows(&c), want, "the record's open: its job");
    forget();
    // (1) The list reading, through the reader the record's page and Soulseek read with.
    let read = cratarr_records::app::references::read_reference_kept(Some(c.serve.clone()), by.clone());
    read(Ref::new("bandcamp", "album", QUAY)).await.unwrap().expect("its list");
    assert_eq!(bandcamp_rows(&c), want, "the list reading");
    // Read again: nothing written again (the store isn't built again for it).
    let stamp = c.serve.userdata.words_stamp().unwrap();
    read(Ref::new("bandcamp", "album", QUAY)).await.unwrap();
    assert_eq!(c.serve.userdata.words_stamp().unwrap(), stamp, "kept already: not written again");
    forget();
    // (2) The panel's and a preview's reads keep through the same keeper, by the page they read.
    let a = cratarr_outside::bandcamp::Bandcamp::get().album(QUAY, by.clone()).await.unwrap();
    assert!(cratarr_base::app::words::keep_bandcamp(&c.serve, &a.url, &a.tags).unwrap());
    assert_eq!(bandcamp_rows(&c), want, "the panel's and a preview's read");
    forget();
    // (3) A candidate page (a request's listing, a search): read, and kept for no record.
    let a = cratarr_outside::bandcamp::Bandcamp::get().album(CANDIDATE, by.clone()).await.unwrap();
    assert!(!cratarr_base::app::words::keep_bandcamp(&c.serve, &a.url, &a.tags).unwrap());
    assert_eq!(bandcamp_rows(&c), [], "a candidate page keeps nothing");
    // Bandcamp switched off: the reads make no request and keep nothing new.
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BANDCAMP, false);
    cratarr_records::app::references::of(&app, &quay).await.unwrap();
    assert!(read(Ref::new("bandcamp", "album", QUAY)).await.is_err(), "switched off");
    assert!(!cratarr_base::app::words::keep_bandcamp(&c.serve, QUAY, &["electronic".to_string()]).unwrap());
    assert_eq!(bandcamp_rows(&c), [], "Bandcamp off: nothing new");
    // Never a page fetched for its tags: every read above was served the kept pages.
    let asked: Vec<String> = fake.asked().iter().filter(|a| a.source == "bandcamp").map(|a| format!("https://{}{}", a.host, a.path)).collect();
    assert!(!asked.iter().any(|p| p == QUAY || p == CANDIDATE), "{asked:?}");
    drop(state);
    std::fs::remove_dir_all(&d).ok();
}

/// LK.A2 (GEN.60's words under GETs moved into `record:read`; rows 1 and 25 of INVENTORY-GET-LOOKUPS): a record's own Bandcamp
/// page's tags are kept by the record's job alone. `al-n`, not had, holds its page by a link: the record page's GET and the
/// References GET keep nothing; its open answers with the read's task and its job reads the page by its link and keeps its tags
/// as the record's Bandcamp words. A page no record holds keeps nothing (GEN.60's test). Rows 2 and 3 (the panel's and the
/// details' GETs) and P2 (describe) wait for DC3, with LK.D1 and LK.P2. Red first: the record page's GET kept them (`page_at`
/// with `read_reference_kept`), and so did the References' build.
#[tokio::test(flavor = "multi_thread")]
async fn bandcamp_words_are_kept_by_the_records_job_only() {
    // The rows DC3 makes green (LK.D1, LK.P2): their GETs keep GEN.60's words until then.
    const WAITING: [&str; 3] = ["GET /api/albums/bandcamp/{album} (row 2)", "a track's details' GET (row 3)", "describe (P2)"];
    let state = cratarr_records::app::references::TestState::set().await;
    let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
    serve.attach_catalogue(std::sync::Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
    let cat = serve.catalogue().clone();
    let record = cat.record_for_tests("Quay Lights", 0);
    let album = cratarr_library::ids::record(record);
    cat.set_reference(&album, &Ref::new("bandcamp", "album", QUAY), "link").unwrap();
    cratarr_outside::bandcamp::Bandcamp::get().keep(page(QUAY, &["electronic", "downtempo"]));
    let d = cratarr_catalogue::tags::fixtures::dir("lk-a2");
    std::fs::create_dir_all(d.join(cratarr_store::playlists::PLAYLIST_DIR)).unwrap();
    let cfg = cratarr_core::config::Config::from_lookup(|_| None).unwrap();
    let saved = cratarr_store::settings::Saved { music_folder: Some(d.to_string_lossy().into_owned()), ..Default::default() };
    let app = App::new(cfg, saved, cratarr_store::settings::Origin::Env, Some(serve.clone())).await.unwrap();
    let subject = format!("album:{album}");
    let words = || -> Vec<String> {
        serve.userdata.all_words().unwrap().into_iter().filter(|r| r.1 == "bandcamp" && r.0 == subject).map(|r| r.2).collect()
    };
    // (a) Its GETs: the record page's (row 1) and its References (row 25).
    app.playing.record_view(&album, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    cratarr_records::app::references::of(&app, &album).await.unwrap();
    assert!(words().is_empty(), "(a) no GET keeps a word: {:?}", words());
    // (b) Its open: the task answered at once, the job reading its own page by its link.
    let task = cratarr_records::app::references::begin_read(serve.clone(), record, cratarr_outside::app::outside::By::for_tests()).await;
    assert_eq!(serde_json::to_value(task).unwrap(), serde_json::json!({ "kind": "record:read", "key": album }));
    for _ in 0..3000 {
        if !words().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let mut kept = words();
    kept.sort();
    let lists: Vec<String> = cat.lists_kept(record).unwrap().iter().map(|l| format!("{}:{}", l.reference.source, l.tracks.len())).collect();
    let page = cratarr_records::app::references::page_read_now(&cat, &cratarr_outside::app::outside::Outside::for_tests(), record, cratarr_store::app::moment::now_secs());
    assert_eq!(kept, ["downtempo", "electronic"], "(b) kept by the record's job; lists {lists:?}, the page's read {page:?}");
    assert_eq!(WAITING.len(), 3, "rows 2, 3 and P2 wait for DC3");
    drop(state);
    std::fs::remove_dir_all(&d).ok();
}

/// GEN.60 (4) and its Never, on the code: the harvest asks Bandcamp nothing; the paths that read a record's own page keep its tags
/// through the one keeper; no candidate's read does. (The panel's and a preview's routes in-process wait for TS item 5's harness.)
#[test]
fn only_a_records_own_bandcamp_page_keeps_its_tags() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let read = |file: &str| cratarr_test_utils::code::module(root.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    assert!(!read("incoming/src/app/harvest.rs").to_lowercase().contains("bandcamp"), "the harvest asks Bandcamp nothing");
    for (file, keeps) in [
        ("records/src/app/references.rs", 2),
        ("api/src/api.rs", 2),
        ("base/src/app/describe.rs", 1),
    ] {
        let text = read(file);
        let n = text.matches("words::keep_bandcamp(").count() + text.matches("words::keep_bandcamp_read(").count() + text.matches("references::read_reference_kept(").count();
        assert!(n >= keeps, "{file}: {n} of {keeps} reads keep the record's own page's tags");
    }
    // LK.A2 (changed by design): the record page's GET keeps nothing; its open's job does (`references::begin_read`).
    assert!(!read("playing/src/app/playing.rs").contains("read_reference_kept("), "the record page's GET keeps nothing");
    for file in ["requests/src/app/requests.rs", "requests/src/app/soulseek.rs", "records/src/app/discover.rs", "playing/src/app/radio.rs", "playing/src/app/playon.rs", "records/src/app/related.rs"] {
        assert!(!read(file).contains("keep_bandcamp"), "{file}: a candidate's or another page's read keeps nothing");
    }
}

/// GEN.22 (kind 6): one link function gives a kind's genres from its genre words and its style words, each style linked to
/// exactly one genre giving it, a blend none (GEN.64), and the record's genres and every track's come from it; the links are read
/// nowhere else.
#[test]
fn one_link_function() {
    let code = super::tag_rules_tests::sources();
    const STORE: &str = "base/src/app/words/store.rs";
    let store = &code.iter().find(|(f, _)| f == STORE).unwrap_or_else(|| panic!("{STORE}")).1;
    assert_eq!(store.matches("fn with_links(").count(), 1, "one link function");
    assert!(store.contains("fn with_links(lib: &Library, genres: KindWords, styles: &[Word]) -> KindWords"), "a kind's genres from its genre words and its style words, a blend giving none (GEN.64)");
    assert_eq!(store.matches(".genres_of(").count(), 1, "the links read in it alone");
    assert_eq!(
        store.matches("with_links(lib, ").count(),
        3,
        "its three callers: whether a record has a genre without AudioMuse's (FINDINGS-SF, Q-SF-c), the record's genres and each track's"
    );
    for (file, text) in &code {
        if file != STORE {
            assert!(!text.contains(".genres_of(") && !text.contains("shipped().links()"), "{file} reads the links itself");
        }
    }
    // The rules crate looks a style's link up by its key, once.
    let genres = cratarr_test_utils::code::file(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rules/src/genres.rs")).unwrap();
    assert_eq!(genres.matches("pub fn genres_of(&self, style: &str) -> &[String]").count(), 1);
}
