//! SCENARIOS-ST1.6: a ratchet keeps the stores' locks off the async workers. Every call to a store's blocking method made from an
//! `async fn` (where the call is not inside `spawn_blocking`, a crate's own `blocking(…)`, or one of `Store`'s two calls, `read`
//! and `write`) is on `server/tests/store_on_worker.txt`, one line per file, function and store with its count. The count
//! only falls: a new line fails, and so does a line gone until the list loses it. The four stores moved in 0.18 (ST1.5: catalogue,
//! library, userdata, sessions) are never listed: a call of theirs on a worker fails whatever the list says.
//!
//! What it reads, and what it does not (a lexical scan, as `names.rs`):
//! - A store's blocking methods are read from its own impls: a method that takes its lock (`self.db()`, `self.db.lock`,
//!   `self.reader(`, `self.store.`), or calls one that does.
//! - A store is known at a call by its name: the field or accessor (`userdata`, `sessions`, `library`, `catalogue()`,
//!   `journal`), a `let` bound to one, or a parameter of its type.
//! - The server's production code (`cratarr_test_utils::code::walk`: no test's, whatever its file or gate), but a `#[test]`'s,
//!   comments and strings.
//! - Not seen: a store reached through a trait object or a service (diagnostics, artist-info, playlist-sync and spotify are,
//!   and wait for 0.19's seam), and an `async` block in a plain fn.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A store the scan knows: its name on the list, its type, the names it is reached by, and where its impls are.
struct Kind {
    store: &'static str,
    ty: &'static str,
    by: &'static str,
    impls: &'static str,
}

const KINDS: [Kind; 5] = [
    Kind { store: "catalogue", ty: "Catalogue", by: "catalogue", impls: "crates/store/src/catalogue" },
    Kind { store: "library", ty: "Library", by: "library", impls: "crates/store/src/serve/library.rs" },
    Kind { store: "userdata", ty: "UserData", by: "userdata", impls: "crates/store/src/userdata" },
    Kind { store: "sessions", ty: "Sessions", by: "sessions", impls: "crates/library/src/sessions.rs" },
    Kind { store: "journal", ty: "Journal", by: "journal", impls: "crates/store/src/journal.rs" },
];

/// ST1.5: moved in 0.18, so never on a worker and never on the list.
const MOVED: [&str; 4] = ["catalogue", "library", "userdata", "sessions"];

/// What in a method's body takes its store's lock.
const LOCKS: [&str; 5] = ["self.db()", "self.db.lock", "self.reader(", "self.store.", "self.db_for_tests("];

/// The calls whose closure runs off the workers.
const OFF: [&str; 4] = ["spawn_blocking(", "blocking(", ".read(", ".write("];

fn server() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The index after the bracket that closes the one at `i`.
fn close(s: &[u8], i: usize) -> usize {
    let (open, shut) = (s[i], match s[i] {
        b'(' => b')',
        b'[' => b']',
        _ => b'}',
    });
    let mut depth = 0usize;
    for (j, &c) in s.iter().enumerate().skip(i) {
        if c == open {
            depth += 1;
        } else if c == shut {
            depth -= 1;
            if depth == 0 {
                return j + 1;
            }
        }
    }
    s.len()
}

fn blank(s: &mut [u8], from: usize, to: usize) {
    let to = to.min(s.len());
    for c in &mut s[from..to] {
        if *c != b'\n' {
            *c = b' ';
        }
    }
}

/// The source with its comments, strings and chars blanked (lengths kept), and a test's items: whatever `#[cfg(…test…)]` marks
/// (not `not(test)`), and every `#[test]` or `#[tokio::test]` fn.
fn strip(text: &str) -> Vec<u8> {
    let mut s = text.as_bytes().to_vec();
    let n = s.len();
    let mut i = 0;
    while i < n {
        if s[i..].starts_with(b"//") {
            let j = s[i..].iter().position(|&c| c == b'\n').map_or(n, |k| i + k);
            blank(&mut s, i, j);
            i = j;
        } else if s[i..].starts_with(b"/*") {
            let j = s[i + 2..].windows(2).position(|w| w == b"*/").map_or(n, |k| i + 2 + k + 2);
            blank(&mut s, i, j);
            i = j;
        } else if s[i] == b'r' && (i == 0 || !ident(s[i - 1])) && matches!(s.get(i + 1), Some(b'"' | b'#')) {
            let hashes = s[i + 1..].iter().take_while(|&&c| c == b'#').count();
            if s.get(i + 1 + hashes) != Some(&b'"') {
                i += 1;
                continue;
            }
            let mut end = vec![b'"'];
            end.extend(std::iter::repeat_n(b'#', hashes));
            let from = i + 2 + hashes;
            let j = s[from..].windows(end.len()).position(|w| w == end.as_slice()).map_or(n, |k| from + k + end.len());
            blank(&mut s, i, j);
            i = j;
        } else if s[i] == b'"' {
            let mut j = i + 1;
            while j < n && s[j] != b'"' {
                j += if s[j] == b'\\' { 2 } else { 1 };
            }
            let j = (j + 1).min(n);
            blank(&mut s, i, j);
            i = j;
        } else if s[i] == b'\'' {
            // A char ('x', '\n', '\u{..}'), not a lifetime ('a).
            let len = if s.get(i + 1) == Some(&b'\\') {
                s[i + 2..].iter().position(|&c| c == b'\'').map(|k| k + 3)
            } else if s.get(i + 2) == Some(&b'\'') {
                Some(3)
            } else {
                std::str::from_utf8(&s[i + 1..(i + 6).min(n)])
                    .ok()
                    .or_else(|| std::str::from_utf8(&s[i + 1..(i + 5).min(n)]).ok())
                    .and_then(|t| t.chars().next().filter(|c| c.len_utf8() > 1).map(|c| c.len_utf8()))
                    .filter(|l| s.get(i + 1 + l) == Some(&b'\''))
                    .map(|l| l + 2)
            };
            match len {
                Some(l) if l <= 12 => {
                    blank(&mut s, i, i + l);
                    i += l;
                }
                _ => i += 1,
            }
        } else {
            i += 1;
        }
    }
    let text = String::from_utf8_lossy(&s).to_string();
    let b = text.as_bytes();
    let mut out = s.clone();
    let mut at = 0;
    while let Some(k) = text[at..].find("#[") {
        let a = at + k;
        let end = close(b, a + 1);
        let attr = &text[a + 2..end - 1];
        at = end;
        let test = attr == "test"
            || attr.starts_with("tokio::test")
            || (attr.starts_with("cfg(") && attr.contains("test") && !attr.contains("not("));
        if !test {
            continue;
        }
        // The item: to its first `;` or its body's end, at depth 0.
        let mut j = end;
        let mut depth = 0i32;
        while j < b.len() {
            match b[j] {
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                b';' if depth == 0 => {
                    j += 1;
                    break;
                }
                b'{' if depth == 0 => {
                    j = close(b, j);
                    break;
                }
                _ => {}
            }
            j += 1;
        }
        blank(&mut out, a, j);
        at = j.max(at);
    }
    out
}

/// A fn in the stripped source: its name, whether it is async, where its signature starts, and its body.
struct Func {
    name: String,
    asynchronous: bool,
    sig: usize,
    body: (usize, usize),
}

fn fns(s: &[u8]) -> Vec<Func> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < s.len() {
        if !(s[i..].starts_with(b"fn ") && (i == 0 || !ident(s[i - 1]))) {
            i += 1;
            continue;
        }
        let name_at = i + 3 + s[i + 3..].iter().take_while(|c| c.is_ascii_whitespace()).count();
        let name_len = s[name_at..].iter().take_while(|&&c| ident(c)).count();
        let name = String::from_utf8_lossy(&s[name_at..name_at + name_len]).to_string();
        // `async` (and `unsafe`, `pub`, `const`) before it.
        let before = String::from_utf8_lossy(&s[i.saturating_sub(40)..i]).to_string();
        let words: Vec<&str> = before.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).collect();
        let asynchronous = words.iter().rev().take_while(|w| ["async", "unsafe", "const", "pub", "crate", "super", "extern"].contains(w)).any(|w| *w == "async");
        let mut j = name_at + name_len;
        let mut depth = 0i32;
        let mut body = None;
        while j < s.len() {
            match s[j] {
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                b';' if depth == 0 => break,
                b'{' if depth == 0 => {
                    body = Some((j, close(s, j)));
                    break;
                }
                _ => {}
            }
            j += 1;
        }
        if let Some(body) = body {
            out.push(Func { name, asynchronous, sig: i, body });
        }
        i = name_at + name_len;
    }
    out
}

/// The blocking methods of a store's type, from its impls.
fn blocking_methods(kind: &Kind) -> BTreeSet<String> {
    // Its impls' production code: a file's, or every file of a folder's (`code`).
    let at = server().join(kind.impls);
    let texts: Vec<String> = if at.is_file() { vec![cratarr_test_utils::code::file(&at).unwrap()] } else { cratarr_test_utils::code::walk(&at).unwrap().into_iter().map(|(_, code)| code).collect() };
    let mut bodies: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for text in texts {
        let s = strip(&text);
        let text = String::from_utf8_lossy(&s).to_string();
        let mut at = 0;
        while let Some(k) = text[at..].find("\nimpl") {
            let a = at + k + 5;
            at = a;
            let rest = &text[a..];
            let generics = if rest.starts_with('<') { close(rest.as_bytes(), 0) } else { 0 };
            let head = rest[generics..].trim_start();
            if !(head.starts_with(kind.ty) && head[kind.ty.len()..].trim_start().starts_with('{')) {
                continue;
            }
            let open = a + generics + (rest[generics..].len() - head.len()) + kind.ty.len() + head[kind.ty.len()..].find('{').unwrap();
            let end = close(text.as_bytes(), open);
            let block = &s[open..end];
            for f in fns(block) {
                bodies.entry(f.name).or_default().push(String::from_utf8_lossy(&block[f.body.0..f.body.1]).to_string());
            }
            at = end;
        }
    }
    let mut blocking: BTreeSet<String> =
        bodies.iter().filter(|(_, bs)| bs.iter().any(|b| LOCKS.iter().any(|l| b.contains(l)))).map(|(n, _)| n.clone()).collect();
    loop {
        let more: Vec<String> = bodies
            .iter()
            .filter(|(n, bs)| !blocking.contains(*n) && bs.iter().any(|b| blocking.iter().any(|m| b.contains(&format!("self.{m}(")))))
            .map(|(n, _)| n.clone())
            .collect();
        if more.is_empty() {
            return blocking;
        }
        blocking.extend(more);
    }
}

/// The body with what runs off the workers blanked: the closures given to `spawn_blocking`, `blocking` and `Store`'s calls.
fn on_the_worker(body: &[u8]) -> Vec<u8> {
    let mut out = body.to_vec();
    for off in OFF {
        let mut at = 0;
        while let Some(k) = find(body, off.as_bytes(), at) {
            at = k + off.len();
            if off.as_bytes()[0] != b'.' && k > 0 && ident(body[k - 1]) {
                continue;
            }
            let open = k + off.len() - 1;
            blank(&mut out, open, close(body, open));
        }
    }
    out
}

fn find(s: &[u8], what: &[u8], from: usize) -> Option<usize> {
    s.get(from..)?.windows(what.len()).position(|w| w == what).map(|k| from + k)
}

/// The names a store is reached by in this fn: its own, a `let` bound to it, a parameter of its type.
fn names(kind: &Kind, sig: &str, body: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::from([kind.by.to_string()]);
    let mut at = 0;
    while let Some(k) = body[at..].find("let ") {
        let a = at + k;
        at = a + 4;
        if a > 0 && ident(body.as_bytes()[a - 1]) {
            continue;
        }
        let rest = body[a + 4..].trim_start();
        let rest = rest.strip_prefix("mut ").unwrap_or(rest).trim_start();
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        let Some(semi) = rest.find(';') else { continue };
        let Some(eq) = rest[..semi].find('=') else { continue };
        if name.is_empty() || rest[..semi].as_bytes().get(eq + 1) == Some(&b'=') {
            continue;
        }
        let mut e = rest[eq + 1..semi].trim();
        // `Arc::clone(&s.userdata)`: its closing paren, not one of the store's.
        if e.matches(')').count() > e.matches('(').count() || (e.ends_with(')') && e.contains("::clone(")) {
            e = e.strip_suffix(')').map_or(e, str::trim_end);
        }
        e = e.strip_suffix(".clone()").unwrap_or(e);
        e = e.strip_suffix("()").unwrap_or(e);
        let by_name = e.ends_with(kind.by) && e.len() > kind.by.len() && !ident(e.as_bytes()[e.len() - kind.by.len() - 1]);
        if by_name || e == kind.by || e.contains(&format!("{}::open", kind.ty)) {
            out.insert(name);
        }
    }
    // A parameter of the store's type: `name: &Ty`, `name: Arc<Ty>`, `name: &path::Ty`.
    let mut at = 0;
    while let Some(k) = sig[at..].find(kind.ty) {
        let a = at + k;
        at = a + kind.ty.len();
        let after = sig.as_bytes().get(at).copied().unwrap_or(b' ');
        if ident(after) || (a > 0 && ident(sig.as_bytes()[a - 1]) && !sig[..a].ends_with("::")) {
            continue;
        }
        let mut before = &sig[..a];
        while let Some(b) = before.strip_suffix("::") {
            before = b.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_');
        }
        let before = before.trim_end();
        let before = before.strip_suffix("Arc<").unwrap_or(before).trim_end();
        let before = before.strip_suffix('&').unwrap_or(before).trim_end();
        if let Some(b) = before.strip_suffix(':') {
            let name: String = b.trim_end().chars().rev().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<String>().chars().rev().collect();
            if !name.is_empty() {
                out.insert(name);
            }
        }
    }
    out
}

/// The calls of a store's blocking methods on a name it is reached by: `name.method(`, `name().method(`, across lines.
fn calls(body: &str, names: &BTreeSet<String>, blocking: &BTreeSet<String>) -> usize {
    let b = body.as_bytes();
    let mut n = 0;
    for name in names {
        let mut at = 0;
        while let Some(k) = body[at..].find(name.as_str()) {
            let a = at + k;
            at = a + name.len();
            if (a > 0 && ident(b[a - 1])) || b.get(at).is_some_and(|&c| ident(c)) {
                continue;
            }
            let mut j = at;
            if body[j..].starts_with("()") {
                j += 2;
            }
            let rest = body[j..].trim_start();
            let Some(rest) = rest.strip_prefix('.') else { continue };
            let rest = rest.trim_start();
            let method: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let after = rest[method.len()..].trim_start();
            if (after.starts_with('(') || after.starts_with("::<")) && blocking.contains(&method) {
                n += 1;
            }
        }
    }
    n
}

/// The scan of one file's source: (function, store) → calls on the worker.
fn scan_source(text: &str, kinds: &[(&Kind, BTreeSet<String>)]) -> BTreeMap<(String, String), usize> {
    let s = strip(text);
    let mut out = BTreeMap::new();
    for f in fns(&s).into_iter().filter(|f| f.asynchronous) {
        let body = String::from_utf8_lossy(&on_the_worker(&s[f.body.0..f.body.1])).to_string();
        let sig = String::from_utf8_lossy(&s[f.sig..f.body.0]).to_string();
        for (kind, blocking) in kinds {
            let n = calls(&body, &names(kind, &sig, &body), blocking);
            if n > 0 {
                *out.entry((f.name.clone(), kind.store.to_string())).or_insert(0) += n;
            }
        }
    }
    out
}

/// Every call on a worker in the server's sources: (file, function, store) → count.
fn sites() -> BTreeMap<(String, String, String), usize> {
    let root = server();
    let kinds: Vec<(&Kind, BTreeSet<String>)> = KINDS.iter().map(|k| (k, blocking_methods(k))).collect();
    for (k, b) in &kinds {
        assert!(!b.is_empty(), "no blocking method read for {} (its impls moved from {}?)", k.store, k.impls);
    }
    // The production code of every crate and the binary (`code::walk`: no test's, whatever its file or gate).
    let mut files = cratarr_test_utils::code::walk(root.join("crates")).unwrap();
    files.extend(cratarr_test_utils::code::walk(root.join("src")).unwrap());
    files.sort();
    let mut out = BTreeMap::new();
    for (f, text) in files {
        let rel = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if rel.starts_with("crates/domain/") {
            continue;
        }
        for ((func, store), n) in scan_source(&text, &kinds) {
            *out.entry((rel.clone(), func, store)).or_insert(0) += n;
        }
    }
    out
}

fn listed() -> BTreeMap<(String, String, String), usize> {
    let text = std::fs::read_to_string(server().join("tests/store_on_worker.txt")).unwrap();
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split(" | ").map(str::trim).collect();
        assert_eq!(parts.len(), 4, "store_on_worker.txt:{}: FILE | FUNCTION | STORE | COUNT", n + 1);
        let count: usize = parts[3].parse().unwrap_or_else(|_| panic!("store_on_worker.txt:{}: a count", n + 1));
        let key = (parts[0].to_string(), parts[1].to_string(), parts[2].to_string());
        assert!(out.insert(key, count).is_none(), "store_on_worker.txt:{}: listed twice", n + 1);
    }
    out
}

/// ST1.6 (red first): no call of a store's lock on an async worker but the 0.19 stores' listed ones, and those only fall.
#[test]
fn no_store_lock_on_an_async_worker() {
    let (now, list) = (sites(), listed());
    let mut wrong: Vec<String> = Vec::new();
    for ((file, func, store), n) in &now {
        let key = (file.clone(), func.clone(), store.clone());
        if MOVED.contains(&store.as_str()) {
            wrong.push(format!("on a worker: {file} | {func} | {store} | {n} (a store moved in 0.18: through spawn_blocking or its Store's calls)"));
            continue;
        }
        match list.get(&key) {
            None => wrong.push(format!("new: {file} | {func} | {store} | {n} (off the worker, never onto the list)")),
            Some(listed) if listed < n => wrong.push(format!("more: {file} | {func} | {store} | {n}, listed {listed}")),
            Some(listed) if listed > n => wrong.push(format!("fewer: {file} | {func} | {store} | {n}, listed {listed}: lower the list")),
            _ => {}
        }
    }
    for ((file, func, store), listed) in &list {
        if MOVED.contains(&store.as_str()) {
            wrong.push(format!("listed: {file} | {func} | {store}: a store moved in 0.18 is never on the list"));
        } else if !now.contains_key(&(file.clone(), func.clone(), store.clone())) {
            wrong.push(format!("gone: {file} | {func} | {store}, listed {listed}: take it off the list"));
        }
    }
    let total: usize = list.values().sum();
    assert!(wrong.is_empty(), "the stores on the workers (server/tests/store_on_worker.txt, {total} calls) and the sources disagree:\n{}", wrong.join("\n"));
}

/// The scan itself, on hand-written sources: what it counts on a worker, and what it does not.
#[test]
fn the_scan_counts_a_store_call_on_a_worker_and_nothing_else() {
    let kind = &KINDS[2];
    let blocking = BTreeSet::from(["meta".to_string(), "set_meta".to_string()]);
    let kinds = [(kind, blocking)];
    let one = |src: &str| scan_source(src, &kinds).values().sum::<usize>();
    let rows: [(&str, &str, usize); 13] = [
        ("a direct call", "async fn h(s: Arc<Serve>) { s.userdata.meta(\"k\"); }", 1),
        ("across lines", "async fn h(s: Arc<Serve>) { s\n    .userdata\n    .set_meta(\"k\", \"v\"); }", 1),
        ("a let bound to it", "async fn h(s: Arc<Serve>) { let ud = &s.userdata; ud.meta(\"k\"); }", 1),
        ("a let of a clone", "async fn h(s: Arc<Serve>) { let ud = s.userdata.clone(); ud.meta(\"k\"); }", 1),
        ("a parameter of its type", "async fn h(ud: &UserData) { ud.meta(\"k\"); }", 1),
        ("in spawn_blocking", "async fn h(s: Arc<Serve>) { run::spawn_blocking(move || s.userdata.meta(\"k\")).await; }", 0),
        ("in the store's blocking", "async fn h(s: Arc<Serve>) { s.userdata.blocking(move |ud| ud.meta(\"k\")).await; }", 0),
        ("in a crate's blocking", "async fn h(s: Arc<Serve>) { blocking(move || s.userdata.meta(\"k\")).await; }", 0),
        ("in a Store's read", "async fn h(s: Arc<Serve>) { s.store.read(\"x\", move |c| s.userdata.meta(\"k\")).await; }", 0),
        ("a plain fn", "fn h(s: &Serve) { s.userdata.meta(\"k\"); }", 0),
        ("a method not blocking", "async fn h(s: Arc<Serve>) { s.userdata.short_kept(); }", 0),
        ("a test", "#[tokio::test]\nasync fn h(s: Arc<Serve>) { s.userdata.meta(\"k\"); }", 0),
        ("in a comment or a string", "async fn h() { // s.userdata.meta(\nlet x = \"s.userdata.meta(\"; }", 0),
    ];
    for (row, src, n) in rows {
        assert_eq!(one(src), n, "{row}: {src}");
    }
}
