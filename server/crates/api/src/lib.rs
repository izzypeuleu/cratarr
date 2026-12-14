//! The API: the page's routes, serve's HTTP files (routes, accounts, queues, review, the library's API, the sign-in
//! check, import), the MCP server, listening along and the guest portal. Depends on the app crate and everything below
//! it; only the server's binary is above it (split from the server crate: SPLIT-PLAN.md, SP2-MOVE-NIGHT.md).


pub mod api;
pub mod ctx;
pub mod idempotent;
// Cratarr as an MCP server (0.13).
pub mod mcp;
// A page's own errors in the server's log (SCENARIOS-LOG LOG.2).
mod page_errors;
pub mod serve;

#[cfg(test)]
mod moved_tests;
