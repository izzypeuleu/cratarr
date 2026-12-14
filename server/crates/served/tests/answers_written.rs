//! The answers the apps read, as the server's own types write them (the owner, 2026-12-08: gap 1, no gate held the apps to
//! the server's answers; the desktop app read a field of the health check's that had gone, and nothing failed). Each answer an
//! app reads has its examples in `shared/answers/<answer>.json`, written here from the server's type; the desktop app's and the
//! Android app's tests read the same file, all three in the gate. A change of an answer is written here, the test fails until
//! the file is committed, and an app that no longer reads it fails its own test.

use cratarr_served::serve::Health;
use serde::Serialize;

/// An answer's examples, kept in shared/answers/ in their written form: written where it differs, and the test fails until it is
/// committed (as shared/lists.json).
fn written(file: &str, table: &impl Serialize) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../shared/answers").join(file);
    let json = serde_json::to_string_pretty(table).unwrap() + "\n";
    let kept = std::fs::read_to_string(&path).unwrap_or_default().replace('\r', "");
    if kept != json {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &json).unwrap();
        panic!("shared/answers/{file} was not the answer's written form: written now, commit it");
    }
}

#[derive(Serialize)]
struct Examples<T: Serialize> {
    about: &'static str,
    examples: Vec<Example<T>>,
}

#[derive(Serialize)]
struct Example<T: Serialize> {
    name: &'static str,
    body: T,
}

/// `GET /api/health`, open to anyone: what the desktop app (page.js `healthOf`) and the Android app (`Reach.isCratarr`) know
/// Cratarr and its page's build by.
#[test]
fn the_health_check_as_the_apps_read_it() {
    let instance = || Some("0123456789abcdef0123456789abcdef".to_string());
    written(
        "health.json",
        &Examples {
            about: "GET /api/health as the server's type (cratarr_served::serve::Health) writes it, written by cratarr-served's tests (answers_written.rs). The desktop app's and the Android app's tests read every example: each is Cratarr's.",
            examples: vec![
                Example {
                    name: "today",
                    body: Health {
                        status: "ok",
                        instance: instance(),
                        web: Some(serde_json::json!({ "build": "HCh7UHKhXB6k", "version": "0.19.0" })),
                        short_of_space: false,
                        facts: true,
                    },
                },
                Example {
                    name: "before its page is built, its facts not yet",
                    body: Health { status: "ok", instance: instance(), web: None, short_of_space: true, facts: false },
                },
            ],
        },
    );
}
