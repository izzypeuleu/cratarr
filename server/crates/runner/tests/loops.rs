//! SCENARIOS-RN2 RN2.1's scan: no repeating work outside the runner. Every repeating lookup or background pass is a schedule on the
//! runner (`Runner::every`), so a feature never begins a loop of its own. What counts as one, in the server's production code
//! (`cratarr_test_utils::code::walk`: no test's, whatever its file or gate) but the runner crate's, and not in comments:
//! - a `tokio::time::interval` or `interval_at`;
//! - a `loop` that sleeps or ticks inside a spawned task (`tokio::spawn`, `run::spawn`, `task::spawn`) or a `std::thread::spawn`.
//!
//! One-off spawns are no repeating work and pass. Each loop found is named by its file and the function it is in. It is one of the
//! named exceptions (each with its reason beside it: the core loops woken by events, the owner's "keep them named exceptions",
//! 2026-11-22), or on the list to move, which may only shrink: the scan fails on a loop on neither list, and on a name either list
//! keeps that is no longer found, so each move onto the runner takes its line off (lane D's RN2.1 moves empty it).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The named exceptions (RN2.1's Then), each with its reason: woken by events, never lookups (the owner's ruling, 2026-11-22).
const EXCEPTIONS: [(&str, &str); 14] = [
    ("crates/store/src/catalogue/parts/folders.rs::run", "the catalogue's pass (`Catalogue::run`), woken by its Notify or its period: the owner keeps it outside the runner in 0.18"),
    ("crates/served/src/serve/mod.rs::follow", "the served library's check (`refresh`): keeps the library in step with the catalogue, a core loop woken by its changes"),
    ("crates/core/src/memwatch.rs::start", "memwatch: the process's own memory, read below every job (the runner's memory gate waits on it)"),
    ("crates/api/src/api/playing.rs::player_connect", "the players' sockets: a page that plays is a player while its socket is open"),
    ("crates/playing/src/app/kodi.rs::drive", "the players' sockets: one Kodi driven over its connection for as long as it is set"),
    ("crates/playing/src/snapcast/listen.rs::listen", "Snapcast: its clients' sockets, the sound's own timing"),
    ("crates/playing/src/snapcast/mod.rs::client", "Snapcast: one client's socket"),
    ("crates/playing/src/snapcast/mod.rs::stream", "Snapcast: the stream it feeds, the sound's own timing"),
    // Added under the same ruling (SCENARIOS-RN2 RN2.1, 19:07): the live channels and the player's debouncers.
    ("crates/api/src/api/playing.rs::events", "the live channel: a page's events told while its connection is open, its keep-alive the connection's own"),
    ("crates/api/src/api/playing.rs::players_events", "the live channel: the players' events told while a page's connection is open"),
    ("crates/app/src/app/events.rs::connect", "the live channel: what changed told to a page's connection while it is open"),
    ("crates/playing/src/app/playon.rs::keep_queues", "the player's debouncer: its queues kept a moment after they change, woken by the change (the player's objects are 0.21)"),
    ("crates/playing/src/app/playon.rs::tell_webhooks", "the player's debouncer: its webhooks told a moment after it changes, woken by the change (the player's objects are 0.21)"),
    ("crates/playing/src/app/playon/along.rs::tell_leader", "the player's debouncer: a follower's leader told a moment after it changes, woken by the change (the player's objects are 0.21)"),
];

/// The loops still bare: each moved onto the runner as a schedule (`Runner::every_with`, SCENARIOS-RN2 RN2.1, lane D's moves), and
/// its line went with it. The list may only shrink: it is empty.
const TO_MOVE: [&str; 0] = [];

/// The server's production code the scan reads, each file's (`code::walk`): every crate but the runner, the rules crate and the
/// binary's.
fn sources() -> Vec<(PathBuf, String)> {
    let server = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let runner = server.join("crates/runner");
    let mut out = Vec::new();
    for root in [server.join("rules/src"), server.join("rules-ffi/src"), server.join("src"), server.join("crates")] {
        out.extend(cratarr_test_utils::code::walk(&root).unwrap().into_iter().filter(|(path, _)| !path.starts_with(&runner)));
    }
    out.sort();
    out
}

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

/// The text of the parenthesised arguments that open at `open` (the byte after `(`), to their matching `)`.
fn argument(code: &str, open: usize) -> &str {
    let mut depth = 1usize;
    for (i, b) in code.as_bytes()[open..].iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return &code[open..open + i];
                }
            }
            _ => {}
        }
    }
    &code[open..]
}

/// The name of the function `at` is in: the last `fn name` before it.
fn function_at(code: &str, at: usize) -> String {
    code[..at].rfind("fn ").map_or_else(|| "(top)".to_string(), |f| code[f + 3..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect())
}

/// Whether `word` stands at `i` as a whole word (no letter, digit or `_` either side).
fn whole(code: &str, i: usize, word: &str) -> bool {
    let b = code.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    (i == 0 || !ident(b[i - 1])) && b.get(i + word.len()).is_none_or(|c| !ident(*c))
}

/// Whether a stretch of code holds a `loop` that sleeps or ticks.
fn waits_in_a_loop(text: &str) -> bool {
    let loops = text.match_indices("loop").any(|(j, _)| whole(text, j, "loop") && text[j + 4..].trim_start().starts_with('{'));
    loops && ["sleep", ".tick()", "recv_timeout"].iter().any(|w| text.contains(w))
}

/// Each spawned task's or thread's text in a file's code: `tokio::spawn(…)`, `run::spawn(…)`, `task::spawn(…)`, `thread::spawn(…)`, a
/// thread `Builder`'s `.spawn(…)`, and background work begun by `job::background(…)` or `job::background_blocking(…)` (H2: a task
/// spawned with its `Job`, outside the runner all the same); with where it starts.
fn spawned(code: &str) -> Vec<(usize, &str)> {
    let mut out: Vec<(usize, &str)> = code
        .match_indices("spawn(")
        .filter(|(i, _)| ["tokio::", "run::", "task::", "thread::", "."].iter().any(|p| code[..*i].trim_end().ends_with(p)))
        .map(|(i, _)| (i, argument(code, i + "spawn(".len())))
        .collect();
    for call in ["background(", "background_blocking("] {
        out.extend(code.match_indices(call).filter(|(i, _)| code[..*i].ends_with("job::")).map(|(i, _)| (i, argument(code, i + call.len()))));
    }
    out.sort_by_key(|(i, _)| *i);
    out
}

/// The functions of a file's code: each name and its body.
fn functions(code: &str) -> Vec<(String, &str)> {
    let mut out = Vec::new();
    for (i, _) in code.match_indices("fn ") {
        if !whole(code, i, "fn") {
            continue;
        }
        let name: String = code[i + 3..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        let Some(open) = code[i..].find(['{', ';']).map(|o| i + o) else { continue };
        if code.as_bytes()[open] != b'{' {
            continue;
        }
        let mut depth = 0usize;
        let mut end = code.len();
        for (k, b) in code.as_bytes()[open..].iter().enumerate() {
            match b {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + k;
                        break;
                    }
                }
                _ => {}
            }
        }
        out.push((name, &code[open..end]));
    }
    out
}

/// The functions a spawned task calls by name: each identifier before a `(` in its text, with the module that qualifies it
/// (`catalogue::run(`: "catalogue"; none for a bare call).
fn called(task: &str) -> BTreeSet<(Option<String>, String)> {
    let b = task.as_bytes();
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = BTreeSet::new();
    for (i, _) in task.match_indices('(') {
        let start = task[..i].rfind(|c: char| !ident(c)).map_or(0, |s| s + 1);
        if start >= i || b[start].is_ascii_digit() {
            continue;
        }
        let module = task[..start].strip_suffix("::").map(|q| q[q.rfind(|c: char| !ident(c)).map_or(0, |s| s + 1)..].to_string());
        out.insert((module, task[start..i].to_string()));
    }
    out
}

/// The modules a file answers to: its stem, or its folder's name for a `mod.rs`; and for a file of a split family (F2b v3, as
/// `read_source` reads them) the module it was split from: a file under `<module>/parts/` is `<module>`'s (the catalogue's, the
/// user data's), a file of the api crate's `api/` is `api`'s.
fn modules_of(path: &str) -> Vec<&str> {
    let mut parts = path.rsplit('/');
    let file = parts.next().unwrap_or(path).trim_end_matches(".rs");
    let (folder, above) = (parts.next(), parts.next());
    let mut out = vec![if file == "mod" { folder.unwrap_or(file) } else { file }];
    if file != "mod" {
        match (folder, above) {
            (Some("parts"), Some(module)) => out.push(module),
            (Some("api"), Some("src")) => out.push("api"),
            _ => {}
        }
    }
    out
}

/// Each repeating loop in the files given (path, code), named `<path>::<function>`: an interval; a spawned task or thread whose own
/// text loops and waits; or a function that loops and waits, called by name from a spawned task among them.
fn loops_in_crate(files: &[(String, String)]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    // (the file of the spawn, the qualifying module, the name).
    let mut calls: Vec<(&str, Option<String>, String)> = Vec::new();
    for (path, code) in files {
        for word in ["interval(", "interval_at("] {
            for (i, _) in code.match_indices(word) {
                if whole(code, i, &word[..word.len() - 1]) && !code[..i].ends_with("fn ") {
                    found.insert(format!("{path}::{}", function_at(code, i)));
                }
            }
        }
        for (i, task) in spawned(code) {
            if waits_in_a_loop(task) {
                found.insert(format!("{path}::{}", function_at(code, i)));
            }
            calls.extend(called(task).into_iter().map(|(module, name)| (path.as_str(), module, name)));
        }
    }
    for (path, code) in files {
        for (name, body) in functions(code) {
            // Called from a spawn in its own file (bare, `self::`, `Self::`), or qualified by its own module from anywhere.
            let spawned_here = calls.iter().any(|(from, module, n)| {
                *n == name && ((from == path && module.as_deref().is_none_or(|m| m == "self" || m == "Self")) || module.as_deref().is_some_and(|m| modules_of(path).contains(&m)))
            });
            if spawned_here && waits_in_a_loop(body) {
                found.insert(format!("{path}::{name}"));
            }
        }
    }
    found
}

/// `loops_in_crate` of one file.
fn loops_in(path: &str, code: &str) -> BTreeSet<String> {
    loops_in_crate(&[(path.to_string(), code.to_string())])
}

/// RN2.1 (red first): every repeating loop outside the runner is a named exception with its reason, or on the list to move; neither
/// list keeps a name no longer found.
#[test]
fn no_loop_runs_outside_the_runner() {
    let server = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let mut crates: std::collections::BTreeMap<String, Vec<(String, String)>> = Default::default();
    for (file, text) in sources() {
        let path = file.canonicalize().unwrap();
        let rel = path.strip_prefix(&server).unwrap().to_string_lossy().replace('\\', "/");
        let krate = rel.split('/').take(if rel.starts_with("crates/") { 2 } else { 1 }).collect::<Vec<_>>().join("/");
        crates.entry(krate).or_default().push((rel, code(&text)));
    }
    // One set: a function spawned by name may be another crate's (the binary spawns the catalogue's `run`).
    let all: Vec<(String, String)> = crates.into_values().flatten().collect();
    let found = loops_in_crate(&all);
    for (name, why) in EXCEPTIONS {
        assert!(!why.trim().is_empty(), "{name}: an exception without its reason");
    }
    let known: BTreeSet<String> = EXCEPTIONS.iter().map(|(n, _)| n.to_string()).chain(TO_MOVE.iter().map(|n| n.to_string())).collect();
    let new: Vec<&String> = found.difference(&known).collect();
    let gone: Vec<&String> = known.difference(&found).collect();
    assert!(new.is_empty(), "loops outside the runner, on neither list (begin a schedule on the runner instead): {new:#?}");
    assert!(gone.is_empty(), "named but no longer found (take them off their list): {gone:#?}");
}

/// The scan's own reading: what is a loop and what is not.
#[test]
fn the_scan_tells_a_loop_from_a_one_off() {
    let code = code(
        "fn every() { crate::run::spawn(async move { loop { tokio::time::sleep(D).await; } }); }\n\
         fn once() { crate::run::spawn(async move { work().await }); }\n\
         fn ticks() { let mut t = tokio::time::interval(D); }\n\
         fn thread() { std::thread::spawn(move || loop { std::thread::sleep(D); }); }\n\
         fn woken() { tokio::spawn(async move { loop { notify.notified().await; } }); }\n\
         fn named() { tokio::spawn(pass(cat)); }\n\
         async fn pass(cat: C) { loop { work(); tokio::time::sleep(D).await; } }\n\
         fn built() { std::thread::Builder::new().name(n).spawn(|| { loop { std::thread::sleep(D); } }); }\n\
         fn child() { Command::new(x).spawn(); }\n\
         // fn said() { tokio::spawn(async { loop { sleep(D).await } }); }\n",
    );
    let found: Vec<String> = loops_in("f.rs", &code).into_iter().collect();
    assert_eq!(
        found,
        ["f.rs::built", "f.rs::every", "f.rs::pass", "f.rs::thread", "f.rs::ticks"],
        "a one-off spawn, a loop woken only by an event, a child process and a comment pass; a loop called by name is found where it is"
    );
    // A split file (F2b v3): `catalogue::run(` reaches `run` in the catalogue's parts/, as it reached it in the catalogue's
    // mod.rs; a file of another folder by that name does not answer to `catalogue::`.
    let main = ("src/main.rs".to_string(), self::code("fn start() { tokio::spawn(catalogue::run(cat)); }\n"));
    let pass = self::code("pub async fn run(cat: C) { loop { work(); tokio::time::sleep(D).await; } }\n");
    let split = loops_in_crate(&[main.clone(), ("crates/store/src/catalogue/parts/folders.rs".to_string(), pass.clone())]);
    assert_eq!(split.into_iter().collect::<Vec<_>>(), ["crates/store/src/catalogue/parts/folders.rs::run"], "a parts file answers to its module");
    let apart = loops_in_crate(&[main, ("crates/store/src/elsewhere/folders.rs".to_string(), pass)]);
    assert!(apart.is_empty(), "a file of another folder by that name does not: {apart:?}");
}
