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

/// **Every `.rs` in the workspace**, as `(repo-relative path, text)`.
///
/// For the audits that ask "does anything still do X?" — a question a grep
/// answers in a shell and nothing answers in CI. Skips `target/` and
/// `node_modules/`, which are build output and vendored bytes rather than
/// this workspace's source; the app's own workspace is walked, because its
/// Rust reads this repo's env names like any other reader.
pub(crate) fn rust_sources() -> Vec<(String, String)> {
	fn walk(dir: &PathBuf, root: &PathBuf, out: &mut Vec<(String, String)>) {
		let Ok(entries) = fs::read_dir(dir) else {
			return;
		};
		for entry in entries.flatten() {
			let path = entry.path();
			let name = entry.file_name();
			let name = name.to_string_lossy();
			if path.is_dir() {
				if matches!(name.as_ref(), "target" | ".git" | "node_modules" | ".tmp") {
					continue;
				}
				walk(&path, root, out);
			} else if name.ends_with(".rs")
				&& let Ok(text) = fs::read_to_string(&path)
			{
				let rel = path
					.strip_prefix(root)
					.map(|p| p.to_string_lossy().into_owned())
					.unwrap_or_else(|_| path.to_string_lossy().into_owned());
				out.push((rel, text));
			}
		}
	}
	let root = repo("");
	let mut out = vec![];
	walk(&root, &root, &mut out);
	out
}
