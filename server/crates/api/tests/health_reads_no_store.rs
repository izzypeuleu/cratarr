//! SCENARIOS-ST1.3: health and the light routes never wait on a store lock. Health's handler, read as source, and what it calls on
//! its way (the room's kept state): they name no store and build no view. What health reads was read at the start (the instance id)
//! or kept in memory by the last read of the disks (whether the server is short of space).

/// What a store read on health's path would name.
const NOT_ON_HEALTHS_PATH: [&str; 12] =
    ["playlists", "catalogue", ".library", ".db(", "journal", "sync_state", "reader(", ".read(", ".write(", "meta(", "spawn_blocking", "short_on("];

/// The source of `name`'s body in `file` (relative to the server's crates), its comments left out.
fn body(file: &str, name: &str) -> String {
    let path = format!("{}/../{file}", env!("CARGO_MANIFEST_DIR"));
    let text = cratarr_test_utils::code::module(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let start = text.find(name).unwrap_or_else(|| panic!("{name} in {file}"));
    let rest = &text[start..];
    // A method (indented in its impl) ends at its own indented brace; a function at the file's.
    let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let close = if text[line_start..start].starts_with("    ") { "\n    }\n" } else { "\n}\n" };
    let end = rest.find(close).expect("its end");
    rest[..end].lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

fn reads_no_store(what: &str, code: &str) {
    for word in NOT_ON_HEALTHS_PATH {
        assert!(!code.contains(word), "{what} names `{word}`:\n{code}");
    }
}

#[test]
fn health_reads_no_store() {
    let health = body("api/src/api.rs", "async fn health(ctx: Ctx)");
    reads_no_store("health", &health);
    assert!(!health.contains("userdata"), "health asks the served data, not the store:\n{health}");
    assert!(health.contains("sessions.instance_id()"), "the instance id, read at the start:\n{health}");
    assert!(health.contains("s.short_of_space()"), "whether it is short of space, as kept:\n{health}");
    assert!(!health.contains("\"playlists\""), "no count of playlists in its answer:\n{health}");
}

/// The room's path from health: the served data's kept state, then the user data's memory.
#[test]
fn the_rooms_path_reads_no_store() {
    let serve = body("served/src/serve/mod.rs", "pub fn short_of_space(&self)");
    reads_no_store("Serve::short_of_space", &serve);
    assert!(serve.contains("userdata.short_kept()"), "{serve}");
    let kept = body("store/src/userdata/mod.rs", "pub fn short_kept(&self)");
    reads_no_store("UserData::short_kept", &kept);
    assert!(kept.contains(".load("), "a load of what was kept:\n{kept}");
    let id = body("library/src/sessions.rs", "pub fn instance_id(&self)");
    reads_no_store("Sessions::instance_id", &id);
}
