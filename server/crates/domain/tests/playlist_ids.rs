//! A playlist's id is a type of its own (0.19's first half, SCENARIOS-S3 I6): `PlaylistId` (`ids.rs`), `pl-` and 12 hex digits,
//! its row's, kept through a rename (decision 0101). What else names a playlist is not one:
//! - the store's playlists (`store/src/playlists.rs`) are reached by their name: no function's parameter there is called `id`
//!   and typed as text (the sync's own `Keys` keeps its text: it is the sync's);
//! - the database reaches a row by its id: no public function of `userdata/playlists.rs` takes a parameter called `id` as text,
//!   and the id a name leads to is a `PlaylistId`;
//! - a key (`Store::key`) is the id, or the name of one never made: a `PlaylistKey` that says which;
//! - what is asked of the playlists (a `pl-` id, a name, `owner/name`) is a `PlaylistRef`, read once where it is reached.

use std::path::{Path, PathBuf};

fn server() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn production(file: &str) -> String {
    cratarr_test_utils::code::production(&cratarr_test_utils::code::whole(server().join(file)).unwrap())
}

/// A playlist's id taken as text in `code`'s functions' parameters.
fn bare(code: &str) -> Vec<String> {
    cratarr_test_utils::code::parameters(code).into_iter().flat_map(|p| cratarr_test_utils::code::bare_strings(&format!("{p},"), &["id"])).collect()
}

/// `code`'s public functions' signatures: from each `pub fn ` to its body.
fn public(code: &str) -> String {
    code.match_indices("pub fn ").map(|(at, _)| &code[at..at + code[at..].find('{').unwrap_or(code.len() - at)]).collect::<Vec<_>>().join("\n")
}

/// `code` without the sync's `Keys` as the store's owner gives them (the sync's trait, which keeps its text).
fn without_sync_keys(code: &str) -> String {
    let at = code.find("impl crate::sync_state::Keys for OwnerKeys").expect("the owner's keys");
    let end = at + code[at..].find("\n}\n").expect("their end") + 3;
    format!("{}{}", &code[..at], &code[end..])
}

#[test]
fn the_store_reaches_its_playlists_by_name() {
    let left = bare(&without_sync_keys(&production("store/src/playlists.rs")));
    assert!(left.is_empty(), "a name called an id: {left:?}");
}

#[test]
fn the_database_reaches_a_row_by_its_id() {
    let code = production("store/src/userdata/playlists.rs");
    let left = bare(&public(&code));
    assert!(left.is_empty(), "a row's id taken as text: {left:?}");
    assert!(code.contains("pub fn playlist_id(&self, owner: &AccountId, name: &str) -> Result<Option<PlaylistId>>"), "the id a name leads to");
}

#[test]
fn a_key_says_whether_its_playlist_was_made() {
    assert!(production("store/src/playlists.rs").contains("pub fn key(&self, name: &str) -> PlaylistKey {"));
}

#[test]
fn what_is_asked_is_read_once() {
    let code = production("playlists/src/app/playlists.rs");
    assert!(!code.contains("is_id("), "an id's shape read again");
    assert_eq!(code.matches("PlaylistRef::parse(").count(), 1, "read where it is reached");
}

#[test]
fn a_public_functions_parameters_are_read() {
    let code = "fn inner(id: &str) {}\npub fn outer(&self, id: &str, n: i64) -> bool {\n    true\n}\npub fn typed(id: &PlaylistId) {}";
    assert_eq!(bare(&public(code)), ["id: &str"]);
}
