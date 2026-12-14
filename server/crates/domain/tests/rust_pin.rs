//! One Rust builds everything (0.19's crates' dependency gate, docs/versions/0.19.md): `rust-toolchain.toml` pins the
//! compiler, and the Dockerfile's rust image is that same version, so a release is built by the Rust the tests ran on.

use std::path::{Path, PathBuf};

/// The repository: the Dockerfile and the toolchain file beside `server/`.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The version `rust-toolchain.toml`'s `channel` names; none without the key.
fn pinned(text: &str) -> Option<String> {
    text.lines().map(str::trim).find_map(|line| {
        let value = line.strip_prefix("channel")?.trim_start().strip_prefix('=')?.trim();
        Some(value.strip_prefix('"')?.strip_suffix('"')?.to_string())
    })
}

/// The version each `FROM rust:<version>-…` stage names.
fn images(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("FROM rust:"))
        .map(|rest| rest.split(['-', '@', ' ']).next().unwrap_or_default().to_string())
        .collect()
}

#[test]
fn the_dockerfiles_rust_is_the_pinned_toolchain() {
    let pin = std::fs::read_to_string(repo().join("rust-toolchain.toml")).ok().as_deref().and_then(pinned);
    let docker = std::fs::read_to_string(repo().join("Dockerfile")).unwrap();
    let images = images(&docker);
    assert!(!images.is_empty(), "the Dockerfile builds on a rust image");
    for image in &images {
        assert_eq!(Some(image.as_str()), pin.as_deref(), "the Dockerfile's rust image is rust-toolchain.toml's channel");
    }
}

#[test]
fn a_pin_and_an_image_are_read() {
    assert_eq!(pinned("[toolchain]\nchannel = \"1.100.1\"\n").as_deref(), Some("1.100.1"));
    assert_eq!(pinned("[toolchain]\nprofile = \"minimal\"\n"), None);
    assert_eq!(images("FROM node:24 AS web\nFROM rust:1.100.1-alpine@sha256:ab AS source\nFROM source AS test\n"), ["1.100.1"]);
}
