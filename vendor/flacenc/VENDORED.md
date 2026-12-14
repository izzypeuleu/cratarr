# flacenc, vendored

flacenc 0.5.1 as published on crates.io (Apache-2.0, https://github.com/yotarok/flacenc-rs), with upstream pull request #264
("Update heapless to 0.9.4", open): heapless 0.8 to 0.9.4 in `Cargo.toml`, and its two `map_err(|()| ...)` in
`src/component/datatype.rs` as `map_err(|_| ...)`. heapless 0.8 is unsound (RUSTSEC-2026-0574 to -0582); no flacenc release
takes 0.9 yet. Besides that patch, `Cargo.toml` leaves out `[profile.release]` (a dependency's profile is never read) and its
`[dev-dependencies]` (its own tests are not run here; a path dependency's would join the workspace's lock). It lives at the repository's
`vendor/`, beside `server/`, not under it: cargo makes a path dependency inside the workspace's folder a member whatever
`exclude` says, and `cargo test --workspace <filter>` then built its own tests without their dev-dependencies.

The package's own files kept: `Cargo.toml` (crates.io's normalised one), `build.rs`, `src/`, `LICENSE`, `README.md`,
`CHANGELOG.md`. Dropped, with the path in the workspace's `Cargo.toml`, as soon as a flacenc release is on heapless 0.9.
