//! SCENARIOS-S3 I1 (red first): each id a type of its own, read as the server reads it today.

use cratarr_domain::ids::{AccountId, ArtistId, CrateId, FolderId, FolderKey, LabelId, PlaylistId, PlaylistKey, PlaylistRef, RecordId, TrackId};

/// Each served form comes back as the id it was made from, at the edges of what is one for life (1 to 15 digits).
#[test]
fn each_served_form_round_trips() {
    for n in [0, 1, 42, 999_999_999_999_999] {
        assert_eq!(RecordId::of_served(&RecordId::from_raw(n).served()), Some(RecordId::from_raw(n)), "record {n}");
        assert_eq!(ArtistId::of_served(&ArtistId::from_raw(n).served()), Some(ArtistId::from_raw(n)), "artist {n}");
        assert_eq!(LabelId::of_served(&LabelId::from_raw(n).served()), Some(LabelId::from_raw(n)), "label {n}");
        assert_eq!(TrackId::of_served(&TrackId::from_raw(n).served()), Some(TrackId::from_raw(n)), "track {n}");
    }
    assert_eq!(RecordId::from_raw(12).served(), "al-12");
    assert_eq!(ArtistId::from_raw(12).served(), "ar-12");
    assert_eq!(LabelId::from_raw(12).served(), "la-12");
    assert_eq!(TrackId::from_raw(12).served(), "tr-12");
}

/// One kind's id never names another's: `ar-5` is no record, `al-5` no artist.
#[test]
fn one_kind_never_parses_as_another() {
    for id in ["ar-5", "la-5", "tr-5", "pl-0123456789ab", "5"] {
        assert_eq!(RecordId::of_served(id), None, "{id} as a record");
    }
    for id in ["al-5", "la-5", "tr-5", "5"] {
        assert_eq!(ArtistId::of_served(id), None, "{id} as an artist");
    }
    for id in ["al-5", "ar-5", "tr-5"] {
        assert_eq!(LabelId::of_served(id), None, "{id} as a label");
    }
    for id in ["al-5", "ar-5", "la-5", "5"] {
        assert_eq!(TrackId::of_served(id), None, "{id} as a track");
    }
    assert_eq!(PlaylistId::of_served("al-0123456789"), None);
}

/// What today's parsers read, read the same (no answer changes as the types go in): a number for life is 1 to 15 digits and
/// nothing else, a hash from before 0.16 names none; a song's id is any number Rust reads after `tr-` (the rules' `track_of`).
#[test]
fn read_as_the_server_reads_them_today() {
    // `library::ids::record_number` and `artist_number`, through `for_life`.
    assert_eq!(RecordId::of_served("al-"), None, "no digits");
    assert_eq!(RecordId::of_served("al-05"), Some(RecordId::from_raw(5)), "a leading zero is a digit");
    assert_eq!(RecordId::of_served("al-+5"), None, "a sign is no digit");
    assert_eq!(RecordId::of_served("al-1234567890123456"), None, "16 digits");
    assert_eq!(RecordId::of_served("al-1x"), None);
    assert_eq!(ArtistId::of_served("ar-4ZbWjpeRoVlkZGVgOb7T4g"), None, "a hash from before 0.16");
    // The rules' `track_of`: whatever `i64` reads.
    assert_eq!(TrackId::of_served("tr-+5"), Some(TrackId::from_raw(5)));
    assert_eq!(TrackId::of_served("tr-007"), Some(TrackId::from_raw(7)));
    assert_eq!(TrackId::of_served("tr-"), None);
    assert_eq!(TrackId::of_served("tr-5x"), None);
}

/// A folder's id for life and where its rows lie: in use, the same number; parked, a negative row of its own, no folder in use.
#[test]
fn a_parked_folders_rows_lie_apart_from_its_id() {
    let three = FolderId::from_raw(3);
    assert_eq!(FolderKey::in_use(three).folder(), Some(three));
    assert!(!FolderKey::of_row(0).is_parked(), "the first folder is 0");
    let parked = FolderKey::of_row(-2);
    assert!(parked.is_parked());
    assert_eq!(parked.folder(), None, "its id for life is the parked row's `home`, not its key");
}

/// A playlist's id has its shape (`pl-` and 12 hex digits) or is none; an account and a crate are what they are named.
#[test]
fn the_named_ids_keep_their_names() {
    assert_eq!(PlaylistId::of_served("pl-0123456789ab").map(|p| p.as_str().to_string()), Some("pl-0123456789ab".into()));
    assert!(PlaylistId::of_served("pl-0123456789AB").is_some(), "hex either case, as `is_id`");
    assert_eq!(PlaylistId::of_served("pl-0123456789a"), None, "11 digits");
    assert_eq!(PlaylistId::of_served("pl-0123456789ag"), None);
    assert_eq!(AccountId::from_raw("bo").as_str(), "bo");
    assert_eq!(AccountId::from_raw("bo").to_string(), "bo");
    assert_eq!(CrateId::from_raw("second-chance").as_str(), "second-chance");
}

/// I2.0 (red first): an account's JSON is its bare name, as every answer sends one today.
#[test]
fn an_accounts_json_is_its_name() {
    assert_eq!(serde_json::to_string(&AccountId::from_raw("bo")).unwrap(), "\"bo\"");
    assert_eq!(serde_json::from_str::<AccountId>("\"bo\"").unwrap(), AccountId::from_raw("bo"));
}

/// What is asked of the playlists is read as reach read it (I6): an id by its shape, else a name, `owner/name` at the first `/`.
#[test]
fn what_is_asked_of_the_playlists_is_read_as_reach_read_it() {
    assert_eq!(PlaylistRef::parse("pl-0123456789ab"), PlaylistRef::Id(PlaylistId::from_raw("pl-0123456789ab")));
    assert_eq!(PlaylistRef::parse("Evening"), PlaylistRef::Named { owner: None, name: "Evening".into() });
    assert_eq!(PlaylistRef::parse("bo/Evening/2"), PlaylistRef::Named { owner: Some("bo".into()), name: "Evening/2".into() });
    assert_eq!(PlaylistRef::parse("pl-0123"), PlaylistRef::Named { owner: None, name: "pl-0123".into() }, "not an id's shape: a name");
}

/// A key is written as it was: the id, or the name of a playlist never made (I6).
#[test]
fn a_key_is_written_as_it_was() {
    let made = PlaylistKey::Id(PlaylistId::from_raw("pl-0123456789ab"));
    assert_eq!((made.as_str(), made.id().map(PlaylistId::as_str)), ("pl-0123456789ab", Some("pl-0123456789ab")));
    let unmade = PlaylistKey::Unmade("Evening".into());
    assert_eq!((unmade.as_str(), unmade.id()), ("Evening", None));
}
