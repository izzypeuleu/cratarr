//! `--sizes <key file>` (the owner 2026-11-29, "sizing harness"): every whole-library build alone, on the data folder as the server
//! opens it, its memory step by step (`memwatch::Steps`): what is resident after the open, the library's build, the crate facts'
//! build, then each whole-library request through the server's own router, twice (built, then as kept). No background work runs:
//! the start's loops, the catalogue's pass and the listener are left out, so each figure is that work's own. For a copy of a data
//! folder only: it builds and settles as a start would. The key file is a control key `--new-api-key` made in that copy; what is
//! the administrators' alone (`ADMINS`) is asked signed in as the owner, as a key never administers.
//!
//! One line a work, `SIZE` first: what, its status and bytes where a request, its milliseconds, and its steps.

use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use cratarr_core::memwatch;
use tower::ServiceExt;

/// The requests that read the whole library (`domain::pace::WHOLE_READS`, and the heavy ones beside them), with a body where posted.
const REQUESTS: [(&str, &str, Option<&str>); 17] = [
    ("GET", "/api/index", None),
    ("GET", "/api/index/sounds", None),
    ("GET", "/api/index/own", None),
    ("GET", "/api/insights", None),
    ("GET", "/api/albums", None),
    ("GET", "/api/crates", None),
    ("GET", "/api/home/week", None),
    ("GET", "/api/home/moment", None),
    ("GET", "/api/home/digging", None),
    ("GET", "/api/home/new", None),
    ("GET", "/api/home/back", None),
    ("GET", "/api/health/report", None),
    ("GET", "/api/crates/second-chance/rows", None),
    ("GET", "/api/crates/unlisted/rows", None),
    ("GET", "/api/crates/second-chance/similar", None),
    ("POST", "/api/filter", Some(r#"{"list":{"kind":"library"}}"#)),
    ("POST", "/api/filter", Some(r#"{"list":{"kind":"crate","id":"second-chance"}}"#)),
];

/// The album folders S4.19 builds again (the gate's catch-up built 20-57 at a time).
const PICKED: usize = 40;

/// The requests only an administrator signed in may make (`access::admin`).
const ADMINS: [&str; 1] = ["/api/health/report"];

fn say(what: &str, rest: &str, took: Instant, steps: &memwatch::Steps) {
    println!("SIZE\t{what}\t{rest}\t{} ms\tgrew {} MB\t{}", took.elapsed().as_millis(), steps.grew_mb(), steps.line());
}

/// `steps` closed: what the work left, then what is left once the allocator hands back what it let go.
fn closed(mut steps: memwatch::Steps) -> memwatch::Steps {
    steps.at("done");
    memwatch::give_back();
    steps.at("given back");
    steps
}

/// Each work in its turn, as the module says. Blocking works on the blocking pool, as the server runs them.
/// The values the crate facts work out in memory today, written to a SQLite file of their own (`--resolved <file>`, the early SQL
/// measurement, SCENARIOS-S3 "J1's store"): the shape a job would keep them in, for the measurement's probe to join. Measurement only:
/// nothing reads it but the probe. Made anew; the rows it wrote.
fn export_resolved(facts: &[cratarr_rules::crates::Facts], out: &str) -> Result<usize> {
    let _ = std::fs::remove_file(out);
    let mut db = rusqlite::Connection::open(out).with_context(|| format!("cannot make {out}"))?;
    db.execute_batch(
        "CREATE TABLE file_words (rel TEXT NOT NULL, track INTEGER, kind TEXT NOT NULL, word TEXT NOT NULL COLLATE NOCASE);
         CREATE TABLE file_labels (rel TEXT NOT NULL, track INTEGER, label_id TEXT, label TEXT COLLATE NOCASE);
         CREATE TABLE file_one (rel TEXT PRIMARY KEY, track INTEGER, key TEXT, year REAL, classical INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE file_types (rel TEXT NOT NULL, track INTEGER, type TEXT NOT NULL);",
    )?;
    let tx = db.transaction()?;
    let mut rows = 0;
    {
        let mut one = tx.prepare("INSERT OR IGNORE INTO file_one (rel, track, key, year, classical) VALUES (?1, ?2, ?3, ?4, ?5)")?;
        let mut word = tx.prepare("INSERT INTO file_words (rel, track, kind, word) VALUES (?1, ?2, ?3, ?4)")?;
        let mut label = tx.prepare("INSERT INTO file_labels (rel, track, label_id, label) VALUES (?1, ?2, ?3, ?4)")?;
        let mut kind = tx.prepare("INSERT INTO file_types (rel, track, type) VALUES (?1, ?2, ?3)")?;
        for f in facts {
            // As `classical::add_kind` writes it: the one spelling.
            let classical = f.release_types.iter().any(|t| &**t == cratarr_rules::crates::CLASSICAL);
            rows += one.execute(rusqlite::params![f.rel, f.track, f.key, f.year, classical])?;
            for (k, words) in [("genre", &f.genres), ("style", &f.styles), ("mood", &f.moods), ("tag", &f.tags)] {
                for w in words {
                    rows += word.execute(rusqlite::params![f.rel, f.track, k, w])?;
                }
            }
            // Ids and names as the facts hold them: one row each (`label_is` matches either).
            for id in &f.label_ids {
                rows += label.execute(rusqlite::params![f.rel, f.track, id, Option::<&str>::None])?;
            }
            for name in &f.labels {
                rows += label.execute(rusqlite::params![f.rel, f.track, Option::<&str>::None, name])?;
            }
            for t in &f.release_types {
                rows += kind.execute(rusqlite::params![f.rel, f.track, t])?;
            }
        }
    }
    tx.commit()?;
    db.execute_batch(
        "CREATE INDEX file_words_word ON file_words (kind, word); CREATE INDEX file_words_rel ON file_words (rel);
         CREATE INDEX file_labels_rel ON file_labels (rel); CREATE INDEX file_types_rel ON file_types (rel);",
    )?;
    Ok(rows)
}

pub async fn run(served: Arc<cratarr_served::serve::Serve>, routes: axum::Router, key_file: &str, resolved: Option<&str>) -> Result<()> {
    let key = std::fs::read_to_string(key_file).with_context(|| format!("cannot read the key file {key_file}"))?.trim().to_string();
    let owner = served.users.owner().context("no account to sign in as")?;
    let sessions = served.sessions.clone();
    let (session, _) = cratarr_core::run::spawn_blocking(move || sessions.create(&owner, "sizes", cratarr_served::serve::now())).await.context("the owner's session")??;
    let took = Instant::now();
    say("open", "", took, &closed(memwatch::Steps::begin()));

    let (took, steps, s) = (Instant::now(), memwatch::Steps::begin(), served.clone());
    let built = cratarr_core::run::spawn_blocking(move || s.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::of_the_runner()))).await.context("the library build")??;
    say("library build", if built { "built" } else { "nothing changed" }, took, &closed(steps));

    let (took, steps, cat) = (Instant::now(), memwatch::Steps::begin(), served.catalogue().clone());
    // The sizing tool builds as a job would (H2): it is no request.
    let job = cratarr_core::run::job::Job::of_the_runner();
    let facts = cratarr_core::run::spawn_blocking(move || cat.build_crate_facts(&job, cratarr_domain::facts_due::Why::ByHand)).await.context("the crate facts")??;
    say("crate facts build", &format!("{} files", facts.len()), took, &closed(steps));
    if let Some(out) = resolved {
        let (took, out) = (Instant::now(), out.to_string());
        let written = {
            let facts = facts.clone();
            cratarr_core::run::spawn_blocking(move || export_resolved(&facts, &out)).await.context("the resolved export")??
        };
        say("resolved export", &format!("{written} rows"), took, &closed(memwatch::Steps::begin()));
    }
    drop(facts);

    // S4.19: the library built again where it changed, as the gate's catch-up builds it every minute or so (20-57 folders): these
    // folders' files marked as built from something else, so the build finds them changed and builds them alone.
    let (took, steps, s) = (Instant::now(), memwatch::Steps::begin(), served.clone());
    let (marked, (whole, dirs), from_marks) = cratarr_core::run::spawn_blocking(move || -> Result<(usize, (bool, usize), bool)> {
        // Marked both ways: as built from something else (what comparing every row finds) and in the catalogue's marks (S4.14).
        let picked = s.library.mark_first_folders_changed(PICKED)?;
        let marked = s.catalogue().mark_changed_in(&picked)?;
        let before = s.library.marked_builds();
        let built = s.library.build_again(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::of_the_runner()), s.catalogue(), &s.rules())?;
        Ok((marked, built, s.library.marked_builds() > before))
    })
    .await
    .context("the library built where it changed")??;
    let how = if whole { "built whole" } else if from_marks { "where it changed, from the marks" } else { "where it changed, every row compared" };
    say("library build again", &format!("{how}: {dirs} folders, {marked} files marked"), took, &closed(steps));

    for round in ["built", "kept"] {
        for (method, path, body) in REQUESTS {
            let (name, value) = if ADMINS.contains(&path) {
                ("cookie", format!("{}={session}", cratarr_served::serve::signin::COOKIE))
            } else {
                ("authorization", format!("Bearer {key}"))
            };
            let request = axum::http::Request::builder()
                .method(method)
                .uri(path)
                .header(name, value)
                .header("accept-encoding", "gzip")
                .header("content-type", "application/json")
                .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 0))))
                .body(axum::body::Body::from(body.unwrap_or_default()))?;
            let (took, steps) = (Instant::now(), memwatch::Steps::begin());
            let answer = routes.clone().oneshot(request).await.context("the router")?;
            let status = answer.status();
            let bytes = axum::body::to_bytes(answer.into_body(), usize::MAX).await.context("the answer's body")?;
            let what = format!("{method} {path}{}", body.map(|b| format!(" {b}")).unwrap_or_default());
            say(&what, &format!("{round} {status} {} KB", bytes.len() >> 10), took, &closed(steps));
        }
    }

    // Every account in its turn (speed-9's gate, 2026-11-30: six accounts walking raised the floor 410 -> 617 MB, which one key never
    // shows): each signed in, asking each request once, its own kept results what it leaves; the round's whole growth said last.
    let (round_took, round) = (Instant::now(), memwatch::Steps::begin());
    for user in served.users.all().into_iter().filter(|u| u.active) {
        let (sessions, name) = (served.sessions.clone(), user.name.clone());
        let (session, _) = cratarr_core::run::spawn_blocking(move || sessions.create(&name, "sizes", cratarr_served::serve::now())).await.context("an account's session")??;
        let (took, steps) = (Instant::now(), memwatch::Steps::begin());
        for (method, path, body) in REQUESTS {
            if ADMINS.contains(&path) && !user.admin {
                continue;
            }
            let request = axum::http::Request::builder()
                .method(method)
                .uri(path)
                .header("cookie", format!("{}={session}", cratarr_served::serve::signin::COOKIE))
                .header("accept-encoding", "gzip")
                .header("content-type", "application/json")
                .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 0))))
                .body(axum::body::Body::from(body.unwrap_or_default()))?;
            let answer = routes.clone().oneshot(request).await.context("the router")?;
            axum::body::to_bytes(answer.into_body(), usize::MAX).await.context("the answer's body")?;
        }
        say("account", &format!("{} ({} requests)", user.name, REQUESTS.len()), took, &closed(steps));
    }
    say("every account", "", round_took, &closed(round));
    Ok(())
}
