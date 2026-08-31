//! Repo-file access for the audit suites (docs/dedup_2026-08-30.md 2.20).
//!
//! `config_audit`, `promises` and `route_audit` each carried a byte-identical
//! `repo`/`read` pair; this is the one copy. A module of its own rather than
//! `node/mod.rs` on purpose: the audits deliberately boot nothing — they read
//! shipped files and registries — and coupling them to the process harness
//! would blur which files the blind rule fences off for a hunt author.

#![allow(dead_code)]

use std::{fs, path::PathBuf};

/// A path relative to the repo root, from wherever cargo runs the binary.
pub(crate) fn repo(rest: &str) -> PathBuf {
	PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(rest)
}

/// The file's text, with the failure naming the repo-relative path.
pub(crate) fn read(rest: &str) -> String {
	fs::read_to_string(repo(rest))
		.unwrap_or_else(|err| panic!("{rest} should be readable: {err}"))
}
