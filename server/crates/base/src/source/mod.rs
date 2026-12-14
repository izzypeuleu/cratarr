//! Music sources (decision 0005): the plugins and their list here; the types, the `Source` trait and two plugins below, in
//! cratarr-store and cratarr-outside (SPLIT-PLAN 5.2).

use cratarr_store::{source::Kind, source::Source, source::Values};

pub mod cratarr;
pub mod kinds;

pub use kinds::{KINDS, kind};

/// A source made from its settings (`Kind::connect`), Cratarr's own with its server as the caller holds it (`cratarr::connect_served`;
/// SCENARIOS-S3 G2c: a trait object holds what it reads, set where it is made).
pub fn connect_handed(kind: &Kind, values: &Values, partial: bool, served: Option<&std::sync::Arc<cratarr_served::serve::Serve>>) -> anyhow::Result<Box<dyn Source>> {
    if kind.id == cratarr::KIND.id { cratarr::connect_served(values, served) } else { (kind.connect)(values, partial) }
}
