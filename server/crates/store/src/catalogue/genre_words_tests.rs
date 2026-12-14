//! A file's genres as its readers outside the crates' facts read them (`genres_of_file`, and through it `genres_of_ids`): an
//! album's genres (album_view), a track's sheet, the analysis' tempo rules. Each value split by the one split, by its
//! folder's library encoding, as the crates' facts split them (0.18.4: the owner 2026-12-02 saw one chip "Hip Hop;Hardcore Hip
//! Hop;Chipmunk Soul" beside the three, on a record whose files hold one TCON frame; the raw value was read unsplit since
//! 2026-10-15, and a slow genre inside such a value never halved a tempo).

use std::collections::BTreeMap;

use rusqlite::params;

use super::Catalogue;
use cratarr_domain::{list_values::Encoding, list_values::Rules};
use super::normalise::FolderRules;

fn tagged(cat: &Catalogue, folder: i64, rel: &str, genres: &[&str]) {
    let db = cat.db();
    for (n, g) in genres.iter().enumerate() {
        db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (?1, ?2, ?3, 'GENRE', 'genre', ?4)", params![folder, rel, n as i64, g]).unwrap();
    }
}

#[test]
fn a_files_genres_are_split_by_its_librarys_encoding() {
    let cat = Catalogue::open(None, Vec::new()).unwrap();
    let only_slash = Encoding { genre_separators: vec!["/".into()], genre_keep: vec!["Drum & Bass/Jungle".into()], ..Encoding::default() };
    cat.set_folder_rules(FolderRules::new(Rules::default(), BTreeMap::from([(1, Encoding::default()), (2, only_slash)])));

    tagged(&cat, 1, "Covert Coup/01.flac", &["Hip Hop;Hardcore Hip Hop;Chipmunk Soul"]);
    assert_eq!(cat.genres_of_file(cratarr_domain::ids::FolderKey::of_row(1), "Covert Coup/01.flac"), ["Hip Hop", "Hardcore Hip Hop", "Chipmunk Soul"], "one frame holding three");

    tagged(&cat, 1, "Frames/01.flac", &["Reggae", "Dub, reggae"]);
    assert_eq!(cat.genres_of_file(cratarr_domain::ids::FolderKey::of_row(1), "Frames/01.flac"), ["Reggae", "Dub"], "a frame each and a list in one: each once, as first met");

    tagged(&cat, 2, "Other/01.flac", &["Drum & Bass/Jungle", "Dub;Reggae / Ska"]);
    assert_eq!(cat.genres_of_file(cratarr_domain::ids::FolderKey::of_row(2), "Other/01.flac"), ["Drum & Bass/Jungle", "Dub;Reggae", "Ska"], "its own library's separators and keep list");

    tagged(&cat, 7, "Own/01.flac", &["Jazz;Soul"]);
    assert_eq!(cat.genres_of_file(cratarr_domain::ids::FolderKey::of_row(7), "Own/01.flac"), ["Jazz", "Soul"], "a folder no library holds: the install's default");
}
