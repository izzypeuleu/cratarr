//! The server's parts in this crate; the rest are above it (SPLIT-PLAN 5.2).


pub mod api;
pub mod copies;
pub mod index_rows;
pub mod library;
pub mod listener;
pub mod read;
#[cfg(test)]
mod readers_tests;
pub mod view;
