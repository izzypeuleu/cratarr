//! Cratarr's test utilities: what only tests use, shared by every package's tests. Every package names this crate in its
//! `[dev-dependencies]` alone, so no release build reaches it; it depends on nothing. Each utility is a module of its own:
//!
//! - [`code`]: Cratarr's own code read as text, the one way a check does (its production code alone, found by the module tree).
//! - [`graph`]: the workspace's crate graph from its manifests: its levels and its heaviest chain (the crate graph's ratchet).
//! - [`held`]: what a piece of work holds in memory, counted by the thread that does it.
//! - [`scans`]: which functions read the code as text ([`code`]'s readers), for K's ratchet (`tests/no_new_scan.rs`).

pub mod code;
pub mod graph;
pub mod held;
pub mod scans;
