//! SCENARIOS-S3 OS3: nothing asks an outside source beside the gate (`app::outside`, OS1). A question goes out through `reach::Sent`;
//! in the server's production code (`cratarr_test_utils::code::walk`: no test's, whatever its file or gate), not in comments, only
//! the gate and `reach` itself send one. Every other sender goes through the gate's `ask`, `ask_with`, `begin` and `sent`, `picture`
//! or `stream`. The scan fails on a sender beside them, and on a file listed that sends no more.
//!
//! OS2: who asks is a job's (`By::job`, `By::background`) or a page's (`By::listed_page`). A page asks only from the files listed here,
//! each with its reason; the scan fails on a page's question from a file not listed, and on a file listed that asks as one no more.

use std::collections::BTreeSet;
use std::path::Path;

/// Where a question may go out, each with its reason.
const GATES: [(&str, &str); 2] = [
    ("crates/outside/src/app/outside.rs", "the gate (OS1): every outside source's switch, pause, turn and answer"),
    ("crates/store/src/app/reach.rs", "`Sent` itself, and a person's pasted link fetched (`fetched`): any public address, no source's"),
];

/// Where a page asks while its person waits (OS2), each with its reason.
const PAGES: [(&str, &str); 10] = [
    ("crates/outside/src/app/outside.rs", "`By::listed_page` itself"),
    ("crates/api/src/api/common.rs", "a Bandcamp track relayed to the page that plays it"),
    ("crates/api/src/api/incoming.rs", "intake's pages: a track's search, a file's fetch, a fix plan applied"),
    ("crates/api/src/api/listening.rs", "a listening service's sign-in and now playing, and a Spotify cover shown"),
    ("crates/api/src/api/playing.rs", "a Bandcamp album or artist previewed"),
    ("crates/api/src/api/records.rs", "a record's covers, references and release, opened or looked at"),
    ("crates/app/src/app/filter.rs", "an artist's records not had, judged by their list's filter: the stored lists only, no source asked"),
    ("crates/api/src/serve/along.rs", "a track asked for on a player another account leads"),
    ("crates/api/src/serve/guest.rs", "a guest's track asked for on the player that let them in"),
    ("crates/playing/src/app/playon.rs", "a player's command: a Bandcamp album played or named"),
];

/// O2's ratchet: where an HTTP client is built or held outside `outside` (`reqwest::Client`, `reqwest::ClientBuilder`,
/// `reach::client(`), each with its reason. It only shrinks. Since O5 every outside source's client is its service's, kept in
/// `outside::SERVICES`: what stays is where every client is made and the LAN's servers (no outside source: their own lanes).
const CLIENTS: [(&str, &str); 6] = [
    ("crates/store/src/app/reach.rs", "where every client is made, by its purpose (`client`, `lan_client`)"),
    ("crates/fetchers/src/lidarr.rs", "a LAN server's client (Lidarr): no outside source"),
    ("crates/fetchers/src/slskd.rs", "a LAN server's client (slskd): no outside source"),
    ("crates/sources/src/jellyfin.rs", "a LAN server's client (Jellyfin): no outside source"),
    ("crates/sources/src/source/subsonic.rs", "a LAN server's client (a Subsonic server): no outside source"),
    ("crates/playing/src/app/kodi.rs", "a LAN player's client (Kodi): no outside source"),
];

/// A file's production code's lines, but its comments.
fn code(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if line.trim_start().starts_with("//") {
            out.push('\n');
            continue;
        }
        out.push_str(line.split(" // ").next().unwrap_or(line));
        out.push('\n');
    }
    out
}

/// Whether a file's code sends a question out through `reach::Sent`: it brings the trait in (`reach::Sent`, which a `.sent()` of its
/// needs), calls it by its path (`Sent::sent(`), or awaits a `.sent()` (on its line or the next). A `.sent()` not awaited, with no
/// `Sent` in scope, is another type's (`ChangeAt::sent`).
fn sends(code: &str) -> bool {
    let squeezed: String = code.split_whitespace().collect();
    squeezed.contains("reach::Sent") || squeezed.contains(".sent().await") || squeezed.contains("Sent::sent(")
}

#[test]
fn nothing_asks_an_outside_source_beside_the_gate() {
    let server = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = BTreeSet::new();
    for root in [server.join("crates"), server.join("src")] {
        for (path, text) in cratarr_test_utils::code::walk(&root).unwrap() {
            if sends(&code(&text)) {
                found.insert(path.strip_prefix(&server).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let listed: BTreeSet<String> = GATES.iter().map(|(f, _)| f.to_string()).collect();
    let unlisted: Vec<_> = found.difference(&listed).collect();
    let gone: Vec<_> = listed.difference(&found).collect();
    assert!(unlisted.is_empty(), "asking an outside source beside the gate (`app::outside`): {unlisted:?}");
    assert!(gone.is_empty(), "listed but sending no more (take them off the list): {gone:?}");
}

#[test]
fn only_the_listed_pages_ask_as_a_page() {
    let server = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = BTreeSet::new();
    for root in [server.join("crates"), server.join("src")] {
        for (path, text) in cratarr_test_utils::code::walk(&root).unwrap() {
            let squeezed: String = code(&text).split_whitespace().collect();
            if squeezed.contains("By::listed_page(") || squeezed.contains("Page::listed(") {
                found.insert(path.strip_prefix(&server).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let listed: BTreeSet<String> = PAGES.iter().map(|(f, _)| f.to_string()).collect();
    let unlisted: Vec<_> = found.difference(&listed).collect();
    let gone: Vec<_> = listed.difference(&found).collect();
    assert!(unlisted.is_empty(), "a page's question from a file not listed (thread its caller's `By`): {unlisted:?}");
    assert!(gone.is_empty(), "listed but asking as a page no more (take them off the list): {gone:?}");
}

/// O2: no HTTP client is built or held beside `outside` but where `CLIENTS` lists it, each with its reason; a file listed that
/// builds or holds none fails too, so the list only shrinks.
#[test]
fn no_client_is_built_beside_outside_but_the_listed() {
    let server = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = BTreeSet::new();
    for root in [server.join("crates"), server.join("src")] {
        for (path, text) in cratarr_test_utils::code::walk(&root).unwrap() {
            let file = path.strip_prefix(&server).unwrap().to_string_lossy().replace('\\', "/");
            if file.starts_with("crates/outside/") {
                continue;
            }
            let code = code(&text);
            if ["reqwest::Client", "reach::client("].iter().any(|w| code.contains(w)) {
                found.insert(file);
            }
        }
    }
    let listed: BTreeSet<String> = CLIENTS.iter().map(|(f, _)| f.to_string()).collect();
    let unlisted: Vec<_> = found.difference(&listed).collect();
    let gone: Vec<_> = listed.difference(&found).collect();
    assert!(unlisted.is_empty(), "an HTTP client built or held beside `outside` (O2: ask through the gate, its client the service's): {unlisted:?}");
    assert!(gone.is_empty(), "listed but building or holding no client now (take them off the list): {gone:?}");
}
