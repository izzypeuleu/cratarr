//! The catalogue's own tables (SCENARIOS-S3 SE2's first part): the library's files, where they lie, what their tags say, and the
//! tracks they are; their schema and every statement naming them. Below the store (SE2's ruling on placement): the store opens
//! the catalogue's file and runs what is here in its place, and its code not yet moved calls in.

pub mod changed_files;
pub mod files;
pub mod folders;
mod id3;
pub mod index_log;
pub mod placements;
pub mod schema;
pub mod tags;
pub mod walk;

/// Now, in seconds since 1970, as the catalogue's rows keep time.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// A file's folder within its library folder ("" at its top).
pub fn dir_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(d, _)| d)
}

/// The catalogue's mark: a statement made through `Owned<Mark>` is the catalogue's.
pub struct Mark;

impl cratarr_core::db::Owns for Mark {
    const OWNER: cratarr_domain::owners::Owner = cratarr_domain::owners::Owner::Catalogue;
}
