//! Cratarr's file gate: writing tags, moving files, the trash (split from the server crate: SPLIT-PLAN.md).


pub mod covers_inside;
pub mod moves;
pub mod ports;
pub mod retag;
pub mod trash;
pub mod turn;

#[cfg(test)]
mod moved_tests;
