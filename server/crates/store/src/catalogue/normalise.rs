//! Normalising tag values on read (decision 0008): the files keep their tags exactly as they are, and Cratarr reads
//! multi-value fields through per-library rules. Artist fields split on credit-list separators only ("&", ","
//! and "feat." are part of credits, so they stay); genres split on more; whitelisted names are never split, also
//! inside a longer value ("Jazz/Rock/Folk, World, & Country" gives Jazz, Rock and "Folk, World, & Country").
//! Old ID3v1 numeric genres become names; repeats are dropped case-insensitively. Aliases (0.9.7, the owner) name one
//! thing one way: "Hip-Hop" read as "Hip Hop", several names merged into one ("Electronica", "Electronic Music" as
//! "Electronic"); applied to the library, to the harvested words (`app::words`), and offered as fixes for the files
//! (`app::fixes`, written only when an administrator applies them).
//!
//! **Per library (GEN-DESIGN §4, OQ-GEN-22; the owner, 2026-11-20, "Per library in 0.18"):** how a library's files write
//! several values in one tag is that library's ([`Encoding`]: the separators and the never-split lists), since the tagger
//! that built it decided it. What a word means stays the install's: the aliases ([`Rules`], beside the default encoding
//! new libraries and own music start from). A reader finds a file's encoding by its catalogue folder ([`FolderRules`]).
//! Genres, and every words field, split by the one split ([`cratarr_rules::genres::split`]): the owner's exceptions first,
//! then the library's separators and keep list; artists by their own separators, as before.

use cratarr_domain::ids::FolderKey;
use std::collections::BTreeMap;

use serde::Serialize;

// The rule itself, pure, in the core (the 0.19 foundation's "List values split"): its types and functions by their old paths.
use cratarr_domain::{list_values::Encoding, list_values::Rules};

/// Each catalogue folder's tag rules (OQ-GEN-22): the encoding of the library that holds the folder, the install's
/// default for a folder no library of the list holds (own music, a library since removed), and the install's aliases
/// for all. Every reader of a file's tags picks by the file's folder here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FolderRules {
    install: Rules,
    folders: BTreeMap<i64, Encoding>,
    /// SCENARIOS-JA's backings, by artist key (`identity::artist_key`), as the pass that reads files loaded them
    /// (`Catalogue::join_backing`): an artist here tied to a MusicBrainz or Discogs artist (JA.2 (b)), and one credited whole on a
    /// record by more than a track's ARTISTS (JA.2 (c)). Empty where no pass loaded them: then only the files' ids back a join.
    #[serde(skip)]
    tied: std::collections::BTreeSet<String>,
    #[serde(skip)]
    own: std::collections::BTreeSet<String>,
}

impl From<Rules> for FolderRules {
    /// The install's rules alone: every folder by the default.
    fn from(install: Rules) -> Self {
        Self { install, folders: BTreeMap::new(), ..Default::default() }
    }
}

impl FolderRules {
    /// `folders`: each library's catalogue folder with that library's encoding.
    pub fn new(install: Rules, folders: BTreeMap<i64, Encoding>) -> Self {
        Self { install, folders, ..Default::default() }
    }

    /// These rules with SCENARIOS-JA's backings (`tied`, `own`: artist keys, `Catalogue::join_backing`).
    pub fn with_backed(mut self, (tied, own): (std::collections::BTreeSet<String>, std::collections::BTreeSet<String>)) -> Self {
        self.tied = tied;
        self.own = own;
        self
    }

    /// A file's ARTISTS as every reader takes them (SCENARIOS-JA, `cratarr_domain::joined_artists`): each but a value that is others
    /// of them joined and that nothing backs: no MusicBrainz artist id beside it in the files (`ids`, one for one with `names`,
    /// '' none), no tied artist of its name here, no artist of its name credited whole on a record.
    /// `line` the file's ARTIST, which tells an ID3v2.3 list joined by a bare "/" from a name (CRED.24 (p19)-(p22)).
    pub fn artists_listed(&self, names: Vec<String>, ids: &[String], line: &str) -> Vec<String> {
        use cratarr_domain::joined_artists::{Backed, artists_kept};
        // CRED.24 (p19)-(p22): an ID3v2.3 list joined by a bare "/", apart where its ids or its line say a list.
        let names = cratarr_domain::list_values::listed_apart(&names, ids, line);
        let pairs = ids.len() == names.len();
        let values: Vec<(&str, Backed)> = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let key = cratarr_domain::identity::artist_key(name);
                let backed = Backed { id_in_files: pairs && !ids[i].trim().is_empty(), source_tied: self.tied.contains(&key), own_records: self.own.contains(&key) };
                (name.as_str(), backed)
            })
            .collect();
        artists_kept(&values).into_iter().map(str::to_string).collect()
    }

    /// The install's: the default encoding and the aliases. What a value of no file (a request's artist) is read by.
    pub fn install(&self) -> &Rules {
        &self.install
    }

    /// The encoding of the files in catalogue folder `folder`: its library's, else the default.
    pub fn encoding(&self, folder: FolderKey) -> &Encoding {
        self.folders.get(&folder.number()).unwrap_or(&self.install.encoding)
    }

    /// The values of one field of a file in `folder`, split and cleaned by its library's encoding and the install's
    /// aliases (`Rules::values`).
    pub fn values(&self, folder: FolderKey, field: &str, raw: &[String]) -> Vec<String> {
        self.install.values_in(self.encoding(folder), field, raw)
    }
}
