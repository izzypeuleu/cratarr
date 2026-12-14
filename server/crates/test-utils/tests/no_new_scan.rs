//! K's no-new-scan ratchet (SCENARIOS-S3 K7, its slice 1): every check that reads Cratarr's code as text is listed here, by its file
//! and the function standing in it ([`cratarr_test_utils::scans::readers`] over every .rs of the server's workspace, read through
//! [`cratarr_test_utils::code`]), with `tests/name_compares.txt` (the name compares' list, a scan's data). Red when a function
//! reads the code and is not listed (a new scan: give the check a type instead, K1-K6), or is listed and reads it no more (take
//! it off: the list only falls). [`MOST`] is the list's length, lowered as each slice removes its scans; it is never raised.
//!
//! The list ends empty but for [`KEPT`], H5's list of async locks held across an `.await`, its one named exception (no type and no
//! Clippy lint says "held across an await by intent" for a tokio lock). On this tree H5's list is no scan: it is Clippy's
//! `await_holding_invalid_type` over `clippy.toml`'s `await-holding-invalid-types`, each deliberate hold an `#[allow]` beside it,
//! so it reads no source and stands on this list as words only.
//!
//! This crate's own `src` (the readers themselves), `tests/guard.rs` (that every read goes through them) and this file are the
//! mechanism, not scans; the rules' FFI crate is its own workspace, as for the guard.

use std::collections::BTreeSet;
use std::path::Path;

/// The scans on this tree, `<file from server/>::<function>`, sorted. Each goes in the K slice that gives its check a type.
const LIST: [&str; 92] = [
    "crates/api/src/api.rs::a_cover_not_read_now_is_asked_again_never_no_cover",
    "crates/api/src/api.rs::a_users_bandcamp_failure_is_plain_on_every_route",
    "crates/api/src/api.rs::no_approval_words_remain",
    "crates/api/src/api.rs::no_path_and_method_is_routed_twice",
    "crates/api/src/mcp.rs::every_tool_asks_as_the_keys_account_never_as_cratarr",
    "crates/api/src/serve/views/record.rs::every_record_handler_decides_first",
    "crates/api/src/serve/views/record.rs::routes",
    "crates/api/src/serve/views/sheets.rs::no_dead_list_path",
    "crates/api/tests/health_reads_no_store.rs::body",
    "crates/app/src/app/core/records.rs::the_copy_reader_is_read_once_per_list",
    "crates/app/src/app/filter.rs::one_record_on_rule",
    "crates/app/src/app/filter.rs::source",
    "crates/app/src/app/gen_words_tests.rs::one_link_function",
    "crates/app/src/app/gen_words_tests.rs::only_a_records_own_bandcamp_page_keeps_its_tags",
    "crates/app/src/app/hs01_issues_tests.rs::every_subjects_issue_is_decided_by_the_one_rule",
    "crates/app/src/app/hs01_issues_tests.rs::health_and_the_sheet_read_one_rule",
    "crates/app/src/app/lookups_schedules.rs::loops_text",
    "crates/app/src/app/tag_rules_tests.rs::sources",
    "crates/app/src/app/tag_rules_tests.rs::words_fields_have_one_splitter_given_its_rule",
    "crates/core/src/run/join.rs::the_fit_and_similar_asks_join_too",
    "crates/crates/src/app/crates.rs::a_crates_selection_never_holds_an_async_worker",
    "crates/domain/src/can.rs::the_role_is_decided_once",
    "crates/domain/tests/album_groups.rs::an_album_groups_makers_give_the_type",
    "crates/domain/tests/album_groups.rs::no_crate_names_an_album_group_as_text",
    "crates/domain/tests/album_keys.rs::no_crate_names_an_album_key_as_text",
    "crates/domain/tests/album_keys.rs::one_maker_writes_an_album_key",
    "crates/domain/tests/album_keys.rs::sources",
    "crates/domain/tests/artist_ids.rs::no_crate_names_an_artist_as_a_number",
    "crates/domain/tests/crate_ids.rs::crates_code",
    "crates/domain/tests/domain.rs::the_policy_table_holds_tracks_playlists_and_crates",
    "crates/domain/tests/file_access.rs::sites",
    "crates/domain/tests/folder_ids.rs::no_crate_names_a_folder_as_a_number",
    "crates/domain/tests/folder_ids.rs::sources",
    "crates/domain/tests/job_makers.rs::makers",
    "crates/domain/tests/link_sites.rs::sites",
    "crates/domain/tests/names.rs::sites",
    "crates/domain/tests/playlist_ids.rs::production",
    "crates/domain/tests/pure.rs::the_domain_reads_no_file_no_clock_and_no_network",
    "crates/domain/tests/raw_tags.rs::a_site_that_splits_calls_the_one_rule",
    "crates/domain/tests/raw_tags.rs::sites",
    "crates/domain/tests/store_on_worker.rs::blocking_methods",
    "crates/domain/tests/store_on_worker.rs::sites",
    "crates/domain/tests/ts_gates.rs::a_types_typescript_is_the_same_whatever_is_built",
    "crates/domain/tests/ts_gates.rs::every_typescript_name_is_one_types",
    "crates/incoming/src/app/albums.rs::a_bulk_approve_reads_one_listing_per_want",
    "crates/incoming/src/app/albums.rs::a_copy_into_incoming_is_refused",
    "crates/incoming/src/app/analysis_an1_tests.rs::the_look_ahead_is_never_paced",
    "crates/incoming/src/app/incoming.rs::incoming_is_no_destination",
    "crates/incoming/src/app/incoming/queue.rs::queued_as_cratarrs_own_for_its_queuer",
    "crates/incoming/src/app/incomplete.rs::a_missing_tracks_row_that_no_longer_fits_is_not_read",
    "crates/incoming/src/app/step_018.rs::the_old_queue_file_is_kept_and_never_read",
    "crates/listening/src/app/lastfm.rs::every_read_path_asks_the_gate",
    "crates/listening/src/app/listenbrainz.rs::loved_feedback_becomes_the_imports_stars",
    "crates/listening/src/app/scrobble.rs::a_scrobble_says_the_shown_title",
    "crates/outside/tests/outside_gate.rs::no_client_is_built_beside_outside_but_the_listed",
    "crates/outside/tests/outside_gate.rs::nothing_asks_an_outside_source_beside_the_gate",
    "crates/outside/tests/outside_gate.rs::only_the_listed_pages_ask_as_a_page",
    "crates/playing/src/app/playon.rs::a_webhook_is_logged_without_its_id",
    "crates/records/src/app/discover.rs::listeners_come_from_listenbrainz_in_one_batch",
    "crates/records/src/app/discover.rs::similar_artists_come_from_listenbrainz_by_id",
    "crates/records/src/app/editions.rs::an_album_page_lists_the_editions_the_viewer_sees",
    "crates/records/src/app/references_door.rs::server_sources",
    "crates/requests/src/app/room.rs::room_reads_its_own_rule_not_the_backups",
    "crates/requests/src/app/soulseek.rs::a_placed_album_has_no_file_beside_its_files",
    "crates/requests/src/app/soulseek.rs::soulseek_reads_a_files_name_through_the_one_reader",
    "crates/requests/src/app/step_017.rs::the_credits_part_reads_no_shape",
    "crates/runner/src/jobs.rs::every_task_runs_on_the_runner",
    "crates/runner/src/resource.rs::memory_has_one_reading",
    "crates/runner/src/resource.rs::sources",
    "crates/runner/tests/loops.rs::sources",
    "crates/search/src/app/search.rs::a_classical_record_is_found_by_its_performer_whoever_the_album_artist_is",
    "crates/served/src/serve/mod.rs::no_track_answer_is_missed",
    "crates/served/src/serve/mod.rs::the_library_list_and_its_tracks_say_one_type",
    "crates/served/src/serve/users.rs::page_files",
    "crates/store/src/catalogue/holding.rs::play_history_moves_by_incoming_pair",
    "crates/store/src/catalogue/judging_tests.rs::counting_is_written_by_a_hand_alone",
    "crates/store/src/catalogue/mod.rs::the_shared_rule_is_one",
    "crates/store/src/catalogue/record_log.rs::no_record_writer_logs_by_hand",
    "crates/store/src/catalogue/records.rs::the_untagged_record_is_classed_by_the_release_type_rule",
    "crates/store/src/catalogue/signals.rs::no_statement_reads_or_writes_bands",
    "crates/store/src/catalogue/wm_tests.rs::fact_fields_are_read_through_one_rule",
    "crates/store/src/serve/library.rs::a_service_type_never_decides_a_record_you_have",
    "crates/store/src/serve/library.rs::every_song_title_is_the_shown_title",
    "crates/store/src/serve/library.rs::the_had_rule_and_the_build_type_versions_alike",
    "crates/store/src/serve/library.rs::the_versions_rule_comes_after_the_title_and_incomplete",
    "rules/tests/player_copies.rs::files",
    "rules/tests/pure.rs::the_rules_read_no_file_no_clock_and_no_network",
    "src/credits_dc3c.rs::the_step_parts_run_in_order_credits_last",
    "src/lookups_scan.rs::registered",
    "src/lookups_scan.rs::subsonic_methods",
    "src/rights_dc1b.rs::every_playlist_writer_decides_first",
    "src/whole_router.rs::named_routes",
];

/// The scans' data files: a list a scan reads beside the code, which goes with its scan (K1's last step, identity's `NameKey`).
const DATA: [&str; 1] = ["tests/name_compares.txt"];

/// The list's length today; lowered with it, never raised.
const MOST: usize = 92;

/// H5's async-lock list: the one entry allowed to stay when the rest are gone.
const KEPT: &str = "H5: the async locks held across an .await (clippy.toml's await-holding-invalid-types, each hold's #[allow])";

/// What reads no source as a scan: the readers, the guard, this ratchet, and the FFI crate's own workspace.
fn mechanism(name: &str) -> bool {
    name.starts_with("crates/test-utils/src/")
        || name == "crates/test-utils/tests/guard.rs"
        || name == "crates/test-utils/tests/no_new_scan.rs"
        || name.split('/').any(|part| part == "rules-ffi")
}

#[test]
fn no_new_scan_and_the_list_only_falls() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let server = here.join("../..").canonicalize().unwrap();
    let mut found = BTreeSet::new();
    for path in cratarr_test_utils::code::rust_files(&server).unwrap() {
        let name = path.strip_prefix(&server).unwrap_or(&path).display().to_string().replace('\\', "/");
        if mechanism(&name) {
            continue;
        }
        let text = cratarr_test_utils::code::whole(&path).unwrap();
        for f in cratarr_test_utils::scans::readers(&text) {
            found.insert(format!("{name}::{f}"));
        }
    }
    let listed: BTreeSet<String> = LIST.iter().map(|s| (*s).to_string()).collect();
    let new: Vec<&String> = found.difference(&listed).collect();
    let gone: Vec<&String> = listed.difference(&found).collect();
    assert!(new.is_empty(), "{} new scans (a check reading the code as text; give it a type, K1-K6; {KEPT} is the only exception):\n{}", new.len(), new.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n"));
    assert!(gone.is_empty(), "{} listed scans read the code no more: take them off LIST and lower MOST:\n{}", gone.len(), gone.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n"));
    for data in DATA {
        assert!(server.join(data).is_file(), "{data} is gone: take it off DATA");
    }
    assert!(LIST.len() <= MOST, "the list only falls: {} listed, at most {MOST}", LIST.len());
    assert!(LIST.windows(2).all(|w| w[0] < w[1]), "LIST sorted, each once");
}
