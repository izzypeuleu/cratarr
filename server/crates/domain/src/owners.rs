//! Each table has one owner (SCENARIOS-S3 SE2's first part): the crate that holds its schema and every statement naming it.
//! Pure: which owner owns which table, and whether a statement made as an owner may touch a table. The store's check
//! (`cratarr_core::db::owned`, tests only) asks it of every statement as SQLite prepares it.
//!
//! The rule (SE2's ruling Q1): a statement writes only its owner's tables, and reads a lower owner's tables only where its owner
//! declares them. A table no owner claims yet is anyone's: the owners claim theirs slice by slice (SE's slice 5). While SE2 is
//! under way (the owner's ruling), code not yet moved, made as no owner, reads a claimed table and never writes it; SE2's last
//! slice ends that.
//!
//! A claim names a table, or `file.table` where two files have a table of that name (`artists`: the library's and the
//! catalogue's): a bare name is the table of that name in every file.

use crate::store::StoreName;

/// The owners, lowest first, as their crates stand on one another: an owner reads only the tables of those before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Owner {
    Core,
    Media,
    Catalogue,
    Store,
    Runner,
    Served,
    Base,
    Listening,
    Records,
    Playlists,
    Crates,
    Playing,
    Requests,
    Incoming,
    Api,
}

/// A statement's use of a table: reading it, or changing its rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
}

/// What the owners claim: the tables each owns, and the lower owners' tables each reads (declared, Q1).
#[derive(Debug, Clone, Copy)]
pub struct Claims<'a> {
    pub owned: &'a [(Owner, &'a [&'a str])],
    pub reads: &'a [(Owner, &'a [&'a str])],
}

/// The claims as the slices have made them; each owner's slice adds its own.
pub const CLAIMS: Claims<'static> = Claims {
    owned: &[
        // The core's: every file's step receipts, and the diagnostics' events and device lines held.
        (Owner::Core, &["diagnostics.events", "lines_held", "step_receipts"]),
        (Owner::Media, &["analysis", "analysis_band_wave", "analysis_failed", "analysis_shape", "audiomuse", "beat_this", "signals"]),
        (
            Owner::Catalogue,
            &[
                "added", "album_moved", "album_tags", "changed_files", "cover_files", "files", "folders", "forgotten", "handovers",
                "index_floor", "index_log", "index_prints", "placements", "places", "source_ids", "tags", "tags_due", "track_moved", "tracks",
                "catalogue.meta",
            ],
        ),
        // The store's: the user data's meta, the file's own marks.
        (Owner::Store, &["userdata.meta"]),
        // The runner's jobs, the journal's file's alone.
        (Owner::Runner, &["journal.jobs"]),
        (
            Owner::Served,
            &[
                "album_artists", "album_extras", "albums", "albums_fts", "albums_tri_fts", "albums_vocab", "api_keys", "artist_aliases",
                "artists_fts", "artists_tri_fts", "artists_vocab", "change_at", "change_log", "change_log_floor", "change_log_kind_floor",
                "copies", "copy_files", "genres", "library.artists", "library.meta", "preference", "sessions", "settings", "song_artists",
                "songs", "songs_fts", "songs_tri_fts", "songs_vocab", "user_settings",
            ],
        ),
        // The base's: the library's words by source and who was asked, a track's own words, the first start's report; the
        // journal's table of Changes and its steps, its album events, what handled them, and the changes kept for Undo.
        (
            Owner::Base,
            &[
                "journal.change_steps", "journal.changes", "journal.entries", "journal.events", "journal.handled", "migration_report",
                "track_words", "words", "words_asked",
            ],
        ),
        // The listening's: the plays heard and told, what imports brought in, and each item's plays, rating and star.
        (
            Owner::Listening,
            &["annotation", "import_choices", "imported", "play_seen", "plays", "scrobble_queue", "scrobble_seen", "scrobble_target"],
        ),
        (
            Owner::Records,
            &[
                "artist_joins", "artist_moved", "artist_numbers", "artist_numbers_given", "artist_owed", "artists_bare", "artists_kept_apart", "catalogue.artists",
                "classical_marks", "credit_hands", "edition_links", "expected", "joined_by_names", "label_joins", "label_numbers",
                "label_numbers_given", "label_owed", "labels", "labels_bare", "record_artists", "record_credit_extra", "record_credit_files",
                "record_credit_hand", "record_labels", "record_overrides", "record_owed", "records", "shared_name_records",
                // Their answers and rows: references, facts, credits, the artists' and labels' rows, the lists and covers (the
                // catalogue's file); what MusicBrainz and Discogs answered (the user data's); the artist-info file whole.
                "album_matches", "artist_facts", "artist_list_ids", "artist_list_reads", "artist_marks", "artist_master_rows",
                "artist_person", "artist_photos", "artist_relations", "artist_rows", "artist_said", "bandcamp_credits", "bandcamp_pages", "composer_keys",
                "cover_candidates",
                "credits", "discogs_facts", "discogs_genres", "discogs_link_genres", "discogs_master_types", "discogs_masters",
                "discogs_names", "facts", "label_reads", "label_rows", "label_said", "list_reread", "lists_to_read", "mb_releases",
                "mb_work_parents", "mb_works", "original_years", "record_covers", "record_references", "reference_tracks", "references",
                "related_artists", "release_types", "renumber_matched", "rg_covers", "work_titles",
            ],
        ),
        // The playlists': the lists, their lines, imports, moves and ops, and the whole playlist-sync file.
        (
            Owner::Playlists,
            &[
                "left_by", "links", "playlist", "playlist-sync.meta", "playlist_import", "playlist_item", "playlist_moved", "playlist_op",
                "retire", "retired", "spoken", "targets",
            ],
        ),
        // The crates': the artists and labels each account keeps Out.
        (Owner::Crates, &["excluded_artist", "excluded_label"]),
        // The playing's: the apps' saved queues, the old play queues, the bookmarks, and the visuals' choices.
        (Owner::Playing, &["app_queue", "bookmark", "play_queue", "visual_limits", "visual_rating", "visual_snapshot", "visual_thumb"]),
        // The requests': the requests and refusals, Discover's asks and answers, the discographies and Bandcamp pages found; the
        // journal's saved fetch queues, their marks and the sources' pauses; the Spotify accounts' whole file.
        (
            Owner::Requests,
            &[
                "bandcamp_found", "discography", "discover_answer", "discover_around", "discover_found", "journal.intake_items",
                "journal.intake_marks", "journal.intake_steps", "journal.source_pauses", "refusals", "request", "spotify.accounts",
                "spotify.lists", "spotify.mb",
            ],
        ),
        // The incoming's: each album's review and how complete it is, what was heard of a copy, and the file runs.
        (Owner::Incoming, &["album_complete", "album_review", "file_runs", "intake_heard"]),
        // The API's: a change's first answer, kept for a device's retry of it.
        (Owner::Api, &["kept_answer"]),
    ],
    reads: &[
        (Owner::Catalogue, &["analysis", "analysis_band_wave", "analysis_failed", "analysis_shape", "audiomuse", "beat_this"]),
        // The records read what holds them: the tracks and files, where they lie and came, what was placed for them, their tags
        // and covers; and a track's analysis.
        // The listening reads an account's settings (whether it keeps its play history).
        (Owner::Listening, &["user_settings"]),
        (
            Owner::Records,
            &[
                "added", "album_moved", "analysis", "changed_files", "cover_files", "files", "folders", "forgotten", "index_log", "placements",
                "signals", "source_ids", "tags", "tags_due", "track_moved", "tracks",
            ],
        ),
        // The playlists read the served's change log (whether a playlist's deletion is already told) and the listening's
        // annotations (the hearts and playlist stars the 0.16 import counts).
        (Owner::Playlists, &["annotation", "change_log"]),
        // The records' served fingerprint reads the catalogue's names step mark.
        (Owner::Records, &["catalogue.meta"]),
        // The crates read the listening's annotations: a label's or artist's Out kept with the stars and plays it touched, and
        // a radio crate's recent plays.
        (Owner::Crates, &["annotation"]),
        // The radio's index, over its own read-only connections (checked from 0.20): the listening's hearts it favours, the
        // library's songs, their artists and built version, and the catalogue's album tags.
        (Owner::Playing, &["album_tags", "annotation", "library.meta", "song_artists", "songs"]),
    ],
};

/// A claim's file, where it names one, and its table.
fn split(entry: &str) -> (Option<&str>, &str) {
    match entry.split_once('.') {
        Some((file, table)) => (Some(file), table),
        None => (None, entry),
    }
}

/// Whether the claim `entry` names `table` in `file`: a bare name in every file, `file.table` in that file alone (SQLite's names
/// are not case-sensitive).
fn names_one(entry: &str, file: StoreName, table: &str) -> bool {
    let (of, name) = split(entry);
    name.eq_ignore_ascii_case(table) && of.is_none_or(|of| of.eq_ignore_ascii_case(file.as_str()))
}

/// Whether `list` names `table` in `file`.
fn names_in(list: &[&str], file: StoreName, table: &str) -> bool {
    list.iter().any(|t| names_one(t, file, table))
}

/// Whether two claims name one table in some file: the same name, and a file in common (a bare name is every file's).
fn meet(a: &str, b: &str) -> bool {
    let ((af, an), (bf, bn)) = (split(a), split(b));
    an.eq_ignore_ascii_case(bn) && match (af, bf) {
        (Some(af), Some(bf)) => af.eq_ignore_ascii_case(bf),
        _ => true,
    }
}

impl Claims<'_> {
    /// The owner of `table` whatever its file, if one claims it: none where its files' owners differ (only the file says which).
    pub fn owner_of(&self, table: &str) -> Option<Owner> {
        let mut owners = self.owned.iter().filter(|(_, tables)| tables.iter().any(|t| split(t).1.eq_ignore_ascii_case(table))).map(|(o, _)| *o);
        let first = owners.next()?;
        owners.all(|o| o == first).then_some(first)
    }

    /// The owner of the table a claim names (`file.table` or a bare name).
    fn owner_of_claim(&self, entry: &str) -> Option<Owner> {
        self.owned.iter().find(|(_, tables)| tables.iter().any(|t| meet(t, entry))).map(|(o, _)| *o)
    }

    /// The owner of `table` in `file`, if one claims it.
    pub fn owner_in(&self, file: StoreName, table: &str) -> Option<Owner> {
        self.owned.iter().find(|(_, tables)| names_in(tables, file, table)).map(|(o, _)| *o)
    }

    /// Whether `owner` declares that it reads `table` in `file`.
    fn declares(&self, owner: Owner, file: StoreName, table: &str) -> bool {
        self.reads.iter().any(|(o, tables)| *o == owner && names_in(tables, file, table))
    }

    /// Whether a statement made as `acting` (none: made as no owner) may use `table` of `file` so (Q1): a table no one claims,
    /// anyone; its owner, always; a higher owner, to read it where it declares so; no owner, to read it while SE2 is under way;
    /// anyone else, never.
    pub fn may(&self, acting: Option<Owner>, file: StoreName, table: &str, access: Access) -> bool {
        let Some(owner) = self.owner_in(file, table) else { return true };
        match acting {
            Some(a) if a == owner => true,
            Some(a) => access == Access::Read && a > owner && self.declares(a, file, table),
            None => access == Access::Read,
        }
    }

    /// What breaks the claims' own rules, said: a table claimed by two owners, and a declared read of a table no one claims, of
    /// the owner's own, or of a higher owner's.
    pub fn faults(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (i, (owner, tables)) in self.owned.iter().enumerate() {
            for t in *tables {
                for (other, theirs) in &self.owned[i + 1..] {
                    for u in theirs.iter().filter(|u| meet(t, u)) {
                        // Said by the file's name where one names it.
                        let named = if t.contains('.') { t } else { u };
                        out.push(format!("{named}: claimed by {owner:?} and {other:?}"));
                    }
                }
            }
        }
        for (reader, tables) in self.reads {
            for t in *tables {
                match self.owner_of_claim(t) {
                    None => out.push(format!("{t}: read by {reader:?}, owned by no one")),
                    Some(o) if o >= *reader => out.push(format!("{t}: read by {reader:?}, owned by {o:?}, not below it")),
                    Some(_) => {}
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNED: &[(Owner, &[&str])] = &[(Owner::Catalogue, &["tracks", "files"]), (Owner::Records, &["records"]), (Owner::Media, &["analysis"])];
    const READS: &[(Owner, &[&str])] = &[(Owner::Records, &["tracks"]), (Owner::Catalogue, &["analysis"])];
    const SOME: Claims<'static> = Claims { owned: OWNED, reads: READS };

    #[test]
    fn a_table_no_one_claims_is_anyones() {
        for acting in [None, Some(Owner::Core), Some(Owner::Api)] {
            for access in [Access::Read, Access::Write] {
                assert!(SOME.may(acting, StoreName::Catalogue, "notes", access), "{acting:?} {access:?}");
                assert!(CLAIMS.may(acting, StoreName::Catalogue, "notes", access), "a table no one claims: {acting:?} {access:?}");
            }
        }
    }

    #[test]
    fn an_owner_writes_its_own_and_reads_below_where_it_says() {
        assert!(SOME.may(Some(Owner::Catalogue), StoreName::Catalogue, "tracks", Access::Write));
        assert!(SOME.may(Some(Owner::Catalogue), StoreName::Catalogue, "TRACKS", Access::Write), "names as SQLite takes them");
        assert!(SOME.may(Some(Owner::Records), StoreName::Catalogue, "tracks", Access::Read), "declared, below");
        assert!(!SOME.may(Some(Owner::Records), StoreName::Catalogue, "tracks", Access::Write), "a read declared is no write");
        assert!(!SOME.may(Some(Owner::Records), StoreName::Catalogue, "files", Access::Read), "below, not declared");
        assert!(!SOME.may(Some(Owner::Media), StoreName::Catalogue, "tracks", Access::Read), "above it, not below");
        assert!(SOME.may(Some(Owner::Catalogue), StoreName::Catalogue, "analysis", Access::Read));
        assert!(!SOME.may(None, StoreName::Catalogue, "records", Access::Write), "made as no owner");
        assert_eq!(SOME.owner_of("Files"), Some(Owner::Catalogue));
    }

    /// While SE2 is under way (the owner's ruling): code not yet moved, made as no owner, reads a claimed table and never writes it.
    #[test]
    fn while_the_split_is_under_way_no_owner_reads_and_never_writes() {
        assert!(SOME.may(None, StoreName::Catalogue, "tracks", Access::Read));
        assert!(!SOME.may(None, StoreName::Catalogue, "tracks", Access::Write));
        assert!(!SOME.may(Some(Owner::Media), StoreName::Catalogue, "tracks", Access::Read), "an owner reads only what it says");
    }

    /// SE2's slice for the catalogue: its nineteen tables are its own.
    #[test]
    fn the_catalogue_claims_its_tables() {
        for table in [
            "added", "album_moved", "album_tags", "changed_files", "cover_files", "files", "folders", "forgotten", "handovers", "index_floor",
            "index_log", "index_prints", "placements", "places", "source_ids", "tags", "tags_due", "track_moved", "tracks",
        ] {
            assert_eq!(CLAIMS.owner_of(table), Some(Owner::Catalogue), "{table}");
        }
    }

    /// SE2's slice for the media: its seven tables are its own (an analysis's, its signals', AudioMuse's).
    #[test]
    fn the_media_claims_its_tables() {
        for table in ["analysis", "analysis_band_wave", "analysis_failed", "analysis_shape", "audiomuse", "beat_this", "signals"] {
            assert_eq!(CLAIMS.owner_of(table), Some(Owner::Media), "{table}");
        }
    }

    /// SE2 (Q1): the catalogue reads the media's tables it joins (a served row's analysis, a file's beats), and writes none.
    #[test]
    fn the_catalogue_reads_the_media_it_joins() {
        for table in ["analysis", "analysis_band_wave", "analysis_failed", "analysis_shape", "audiomuse", "beat_this"] {
            assert!(CLAIMS.may(Some(Owner::Catalogue), StoreName::Catalogue, table, Access::Read), "{table} read");
            assert!(!CLAIMS.may(Some(Owner::Catalogue), StoreName::Catalogue, table, Access::Write), "{table} written");
        }
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for the served: the library it serves (songs, albums, copies, their search), what devices sync from (the
    /// change log), the accounts' preferences and settings, and the sessions and keys. The library's `artists` is not among them:
    /// the catalogue's file has a table of that name too, the records'.
    #[test]
    fn the_served_claims_its_tables() {
        for table in [
            "album_artists", "album_extras", "albums", "albums_fts", "albums_tri_fts", "albums_vocab", "api_keys", "artist_aliases", "artists_fts",
            "artists_tri_fts", "artists_vocab", "change_at", "change_log", "change_log_floor", "change_log_kind_floor", "copies", "copy_files",
            "genres", "preference", "sessions", "settings", "song_artists", "songs", "songs_fts", "songs_tri_fts", "songs_vocab", "user_settings",
        ] {
            assert_eq!(CLAIMS.owner_of(table), Some(Owner::Served), "{table}");
        }
        assert_eq!(CLAIMS.owner_of("artists"), None, "two files' artists");
    }

    /// SE2's slice for the records: the records and what they are made of (their artists, labels, credits, editions and
    /// links, the numbers given and owed, the joins and moves), and the accounts' own over them (overrides, classical marks).
    /// The catalogue's file's `artists` is theirs; the library's, the served's.
    #[test]
    fn the_records_claim_their_tables() {
        for table in [
            "artist_joins", "artist_moved", "artist_numbers", "artist_numbers_given", "artist_owed", "artists_bare", "artists_kept_apart", "classical_marks",
            "credit_hands", "edition_links", "expected", "joined_by_names", "label_joins", "label_numbers", "label_numbers_given", "label_owed",
            "labels", "labels_bare", "record_artists", "record_credit_extra", "record_credit_files", "record_credit_hand", "record_labels",
            "record_overrides", "record_owed", "records", "shared_name_records",
        ] {
            assert_eq!(CLAIMS.owner_of(table), Some(Owner::Records), "{table}");
        }
        assert_eq!(CLAIMS.owner_in(StoreName::Catalogue, "artists"), Some(Owner::Records), "the catalogue's file's");
        assert_eq!(CLAIMS.owner_in(StoreName::Library, "artists"), Some(Owner::Served), "the library's");
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for the runner: its jobs' rows, in the journal's file (RN R7: a job's progress stays in memory). The queues
    /// beside them in that file are the requests' and the arrivals'.
    #[test]
    fn the_runner_claims_its_jobs() {
        assert_eq!(CLAIMS.owner_in(StoreName::Journal, "jobs"), Some(Owner::Runner), "the journal's jobs");
        assert_eq!(CLAIMS.owner_in(StoreName::Userdata, "jobs"), None, "the journal's file's alone");
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for listening: the plays (each play, the players' ids of those counted, the scrobble queue and its targets,
    /// the other servers' plays a device handed over) and what imports brought in, with each source's import choice.
    #[test]
    fn the_listening_claims_its_plays_and_imports() {
        for table in ["import_choices", "imported", "play_seen", "plays", "scrobble_queue", "scrobble_seen", "scrobble_target"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Userdata, table), Some(Owner::Listening), "{table}");
        }
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for the playlists: the playlists, their lines, imports, moves and ops in the user data's file, and the whole
    /// playlist-sync file (the links to other servers' lists, their targets, what was retired and said, and its own `meta`).
    /// The other files' `meta` is not theirs.
    #[test]
    fn the_playlists_claim_their_lists_and_their_sync() {
        for table in ["playlist", "playlist_import", "playlist_item", "playlist_moved", "playlist_op"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Userdata, table), Some(Owner::Playlists), "{table}");
        }
        for table in ["left_by", "links", "meta", "retire", "retired", "spoken", "targets"] {
            assert_eq!(CLAIMS.owner_in(StoreName::PlaylistSync, table), Some(Owner::Playlists), "{table}");
        }
        for file in [StoreName::Catalogue, StoreName::Library, StoreName::Userdata] {
            assert_ne!(CLAIMS.owner_in(file, "meta"), Some(Owner::Playlists), "{file:?}'s meta, its own owner's");
        }
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's follow-up for listening: a song's, album's, artist's or label's plays, last play, rating and star.
    #[test]
    fn the_listening_claims_the_annotations() {
        assert_eq!(CLAIMS.owner_in(StoreName::Userdata, "annotation"), Some(Owner::Listening));
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for playing: the apps' saved queues, the old play queues they came from, and the bookmarks (a place in a
    /// track to come back to).
    #[test]
    fn the_playing_claims_its_queues_and_bookmarks() {
        for table in ["app_queue", "bookmark", "play_queue"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Userdata, table), Some(Owner::Playing), "{table}");
        }
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for incoming: each album's review and how complete it is, what was heard of a copy, and the file runs
    /// (what one run of filing did, for its undo).
    #[test]
    fn the_incoming_claims_its_reviews_and_runs() {
        for table in ["album_complete", "album_review", "intake_heard"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Userdata, table), Some(Owner::Incoming), "{table}");
        }
        assert_eq!(CLAIMS.owner_in(StoreName::Journal, "file_runs"), Some(Owner::Incoming));
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for the API: the answers kept for a device's retry of the same request.
    #[test]
    fn the_api_claims_its_kept_answers() {
        assert_eq!(CLAIMS.owner_in(StoreName::Userdata, "kept_answer"), Some(Owner::Api));
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's follow-up for playing: the visuals' choices (what was learned of their limits, their ratings, the saved snapshots
    /// and their thumbnails).
    #[test]
    fn the_playing_claims_the_visuals_choices() {
        for table in ["visual_limits", "visual_rating", "visual_snapshot", "visual_thumb"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Userdata, table), Some(Owner::Playing), "{table}");
        }
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's second slice for the records: their references and facts, credits, the artists' and labels' rows and what was said
    /// of them, the lists to read and the covers in the catalogue; what MusicBrainz and Discogs answered of releases, works,
    /// people and genres in the user data; and the artist-info file whole.
    #[test]
    fn the_records_claim_their_answers_and_rows() {
        let catalogue = [
            "artist_list_ids", "artist_list_reads", "artist_master_rows", "artist_relations", "artist_rows", "artist_said",
            "bandcamp_credits", "bandcamp_pages", "cover_candidates", "credits", "discogs_master_types", "discogs_masters", "facts", "label_reads", "label_rows", "label_said",
            "list_reread", "lists_to_read", "record_covers", "reference_tracks", "references",
        ];
        let userdata = [
            "album_matches", "artist_person", "composer_keys", "discogs_facts", "discogs_genres", "discogs_link_genres", "discogs_names",
            "mb_releases", "mb_work_parents", "mb_works", "original_years", "record_references", "related_artists", "release_types",
            "renumber_matched", "rg_covers", "work_titles",
        ];
        for (file, tables) in [(StoreName::Catalogue, &catalogue[..]), (StoreName::Userdata, &userdata[..])] {
            for table in tables {
                assert_eq!(CLAIMS.owner_in(file, table), Some(Owner::Records), "{file:?} {table}");
            }
        }
        for table in ["artist_facts", "artist_marks", "artist_photos"] {
            assert_eq!(CLAIMS.owner_in(StoreName::ArtistInfo, table), Some(Owner::Records), "{table}");
        }
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for the files' `meta`: each file's its owner's (the catalogue's the catalogue's, the library's the served's,
    /// the user data's the store's, the playlist sync's the playlists'), its other users made as that owner or reading it as
    /// declared (the records' served fingerprint, the radio's built library).
    #[test]
    fn each_files_meta_is_its_owners() {
        let owners = [
            (StoreName::Catalogue, Owner::Catalogue),
            (StoreName::Library, Owner::Served),
            (StoreName::Userdata, Owner::Store),
            (StoreName::PlaylistSync, Owner::Playlists),
        ];
        for (file, owner) in owners {
            assert_eq!(CLAIMS.owner_in(file, "meta"), Some(owner), "{file:?}");
        }
        assert!(CLAIMS.may(Some(Owner::Records), StoreName::Catalogue, "meta", Access::Read), "the records' served fingerprint");
        assert!(CLAIMS.may(Some(Owner::Playing), StoreName::Library, "meta", Access::Read), "the radio's built library");
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for the core: every file's step receipts (`Store::write_step`), and the diagnostics' file, its events and the
    /// last device line each log sent. The journal's `events` is another table, not the core's.
    #[test]
    fn the_core_claims_its_receipts_and_diagnostics() {
        for file in [StoreName::Catalogue, StoreName::Library, StoreName::Userdata, StoreName::Journal, StoreName::Spotify] {
            assert_eq!(CLAIMS.owner_in(file, "step_receipts"), Some(Owner::Core), "{file:?}");
        }
        for table in ["events", "lines_held"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Diagnostics, table), Some(Owner::Core), "{table}");
        }
        assert_ne!(CLAIMS.owner_in(StoreName::Journal, "events"), Some(Owner::Core), "the journal's own");
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for the crates: the artists and labels each account keeps Out (what a crate leaves out).
    #[test]
    fn the_crates_claim_what_is_out() {
        for table in ["excluded_artist", "excluded_label"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Userdata, table), Some(Owner::Crates), "{table}");
        }
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for the base: the library's words by source and who was asked, a track's own words, the first start's report,
    /// the table of Changes and its steps, and the journal's album events, what handled them and the changes kept for Undo. The
    /// diagnostics' `events` is another table, not the base's.
    #[test]
    fn the_base_claims_its_words_changes_and_events() {
        for table in ["migration_report", "track_words", "words", "words_asked"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Userdata, table), Some(Owner::Base), "{table}");
        }
        for table in ["change_steps", "changes", "entries", "events", "handled"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Journal, table), Some(Owner::Base), "{table}");
        }
        assert_ne!(CLAIMS.owner_in(StoreName::Diagnostics, "events"), Some(Owner::Base), "the diagnostics' own");
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// SE2's slice for the requests: the requests and refusals, what Discover asked and was answered, the discographies and
    /// Bandcamp pages found, the saved queues of what is fetched and the sources' pauses, and the Spotify accounts' file.
    #[test]
    fn the_requests_claim_their_asks_and_queues() {
        for table in ["bandcamp_found", "discography", "discover_answer", "discover_around", "discover_found", "refusals", "request"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Userdata, table), Some(Owner::Requests), "{table}");
        }
        for table in ["intake_items", "intake_marks", "intake_steps", "source_pauses"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Journal, table), Some(Owner::Requests), "{table}");
        }
        for table in ["accounts", "lists", "mb"] {
            assert_eq!(CLAIMS.owner_in(StoreName::Spotify, table), Some(Owner::Requests), "{table}");
        }
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }

    /// A table's name in two files: a claim names its file (`file.table`), and a bare name is every file's. A table's owner
    /// without its file is said only where every file's is the same owner.
    #[test]
    fn a_claim_may_name_its_file() {
        const TWO: Claims<'static> = Claims { owned: &[(Owner::Served, &["library.artists"]), (Owner::Records, &["catalogue.artists", "records"])], reads: &[] };
        assert_eq!(TWO.owner_in(StoreName::Library, "artists"), Some(Owner::Served));
        assert_eq!(TWO.owner_in(StoreName::Catalogue, "Artists"), Some(Owner::Records), "names as SQLite takes them");
        assert_eq!(TWO.owner_in(StoreName::Userdata, "artists"), None, "a file neither names");
        assert_eq!(TWO.owner_in(StoreName::Userdata, "records"), Some(Owner::Records), "a bare name, every file's");
        assert_eq!(TWO.owner_of("artists"), None, "two owners: only the file says which");
        assert_eq!(TWO.owner_of("records"), Some(Owner::Records));
        assert!(TWO.may(Some(Owner::Served), StoreName::Library, "artists", Access::Write));
        assert!(!TWO.may(Some(Owner::Served), StoreName::Catalogue, "artists", Access::Write));
        assert!(TWO.faults().is_empty(), "{:?}", TWO.faults());
        let bad = Claims { owned: &[(Owner::Served, &["artists"]), (Owner::Records, &["catalogue.artists"])], reads: &[] };
        assert_eq!(bad.faults(), ["catalogue.artists: claimed by Served and Records"], "a bare name is every file's: it meets the file's");
    }

    #[test]
    fn the_claims_say_what_breaks_their_rules() {
        assert!(SOME.faults().is_empty(), "{:?}", SOME.faults());
        let bad = Claims {
            owned: &[(Owner::Catalogue, &["tracks"]), (Owner::Records, &["tracks", "records"])],
            reads: &[(Owner::Catalogue, &["records", "notes"]), (Owner::Records, &["records"])],
        };
        assert_eq!(
            bad.faults(),
            [
                "tracks: claimed by Catalogue and Records",
                "records: read by Catalogue, owned by Records, not below it",
                "notes: read by Catalogue, owned by no one",
                "records: read by Records, owned by Records, not below it",
            ]
        );
        assert!(CLAIMS.faults().is_empty(), "{:?}", CLAIMS.faults());
    }
}
