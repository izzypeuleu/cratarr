//! The top: the App struct and its wiring of every area (App::new, the background pass, the hosts each area reads it
//! through), first start's runtime, the capabilities, the page aggregators and the fixtures. Depends on health and search
//! and everything below them; only the API is above it (split from the server crate: SPLIT-PLAN.md, SP2-MOVE-NIGHT.md).


pub mod app;
pub mod fixtures;

#[cfg(test)]
mod moved_tests;

/// Its tests count what they hold (`cratarr_test_utils::held`).
#[cfg(test)]
#[global_allocator]
static COUNTED: cratarr_test_utils::held::Counted = cratarr_test_utils::held::Counted;
