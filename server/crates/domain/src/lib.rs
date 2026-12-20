//! Cratarr's domain rules, pure (DOMAIN-CORE §14): who may do what with a record, its copies and its arrivals, the arrival's
//! machine, the places a record is seen from and its sheet's when-table, the record's words, and the record as one object (its
//! entity, card, row and chip: OBJECT-MAP-2 §2.1), the request's and the Soulseek item's machines and their one wording table
//! (DOMAIN-CORE §4.1, §4.2, §4.5). No I/O, no clock, no async: it reads only the facts it is handed, and depends
//! on nothing but the rules crate and serde (and ts-rs, for the page's generated types, in tests and the `ts` feature alone).

pub mod arrival;
pub mod artist;
pub mod artist_reads;
pub mod artist_rows;
pub mod can;
pub mod change;
pub mod credited;
pub mod credits;
pub mod discogs_sides;
pub mod editions;
pub mod event_reads;
pub mod facts;
pub mod failures;
pub mod facts_due;
pub mod hold;
pub mod identity;
pub mod joined_artists;
pub mod ids;
pub mod issues;
pub mod label;
pub mod list_values;
pub mod live;
pub mod lookups;
pub mod owners;
pub mod pace;
pub mod picture;
pub mod preview;
pub mod record;
pub mod relations;
pub mod release_match;
pub mod request;
pub mod rounds;
pub mod scrobble;
pub mod sheet;
pub mod soulseek;
pub mod steps;
pub mod store;
pub mod titles;
pub mod twin;
pub mod upgrade;
pub mod upgrade_signals;
pub mod view;
pub mod waits;
pub mod walk;
pub mod writability;
pub mod timestamp;
pub mod track_place;
pub mod whats_new;
pub mod when;
pub mod which_release;
pub mod wording;
pub mod words;
pub mod year;
