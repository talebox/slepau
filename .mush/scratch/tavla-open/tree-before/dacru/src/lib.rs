//! dacru, as a library — **everything except the kernel's own door**.
//!
//! One rule decides what lives here: *can the talebox `it` suite drive it
//! against a real node, in a process it can kill?* Everything can, except
//! `fs.rs` — the fuser glue — which stays binary-side by design: nothing
//! else may drive a FUSE session. So the ingest pipeline is a library
//! (its acceptance, docs/anchor.md M1, is "kill -9 mid-send and resume",
//! and a library is the difference between that suite re-execing a test
//! binary and a nested `cargo build` inside a test), and so are the rooms
//! — [`hosts`] (M2), [`canon`] (M3), [`facets`] (M4's render) — each
//! FUSE-agnostic by design, driven syscall by syscall with no kernel in
//! the loop.
//!
//! [`world`], [`sync`] and their neighbours joined them here: the mount's
//! whole state and its wire half were binary-side for historical reasons
//! only, which left the chunk room's semantics with in-file unit tests
//! and `sync.rs` with none at all. They are the same shape as the rooms —
//! state plus a door, no kernel — so the suite drives them too
//! (`slepau/talebox/tests/it/mount_world.rs`).
//!
//! `main.rs` is the clap surface over this and holds no behaviour of its
//! own: the [`adopt`] ceremony's mechanics (M6), the [`watch`] passes
//! (M7), [`history`] (undo, restore, the trash) and [`session`] (signing
//! in, signing out, `rm`) are all here.
//!
//! The rooms hold no wire (D9): what they can't answer from local state
//! they hand the [`courier`], which owns the sockets, the deadlines, the
//! backoff and the tree room's [`drain`] — on the mount's sync thread, or
//! on a thread of its own for a one-shot consumer.
//!
//! ## The layers
//!
//! Nothing above reaches down past its neighbour, and nothing below ever
//! looks up:
//!
//! - **leaves**: [`paths`] (the data dir as code), [`atomic`] (one
//!   durability policy), [`fmt`] (numbers a person can read), [`clock`],
//!   [`lock`] (a poisoned mutex is not the end of the mount), [`naming`]
//!   (the clash rule), [`rules`] (the skip ladder), [`note`] (a note's
//!   text), [`tree`] (the notes' model);
//! - **the verb spine**: [`manifest`], [`receipt`], [`hashing`], [`git`],
//!   then [`walk`] over them, then the verbs — [`ingest`], [`rehearse`],
//!   [`adopt`], [`watch`], [`takeout`], [`send`];
//! - **the rooms**: [`room`] over `client` + [`courier`]; rooms never
//!   import each other. The chunk room is [`world`] over [`names`] and
//!   [`tree`], with [`outbox`] between it and [`sync`], its wire half.
//!
//! Anything that speaks a wire shape lives in `client`, not here.

pub mod adopt;
pub mod atomic;
pub mod canon;
pub mod clock;
pub mod courier;
#[cfg(test)]
pub(crate) mod door;
pub(crate) mod drain;
pub mod facets;
pub mod fmt;
pub mod git;
pub mod hashing;
pub mod history;
pub mod hosts;
pub mod ingest;
pub mod kurji;
pub mod lock;
pub mod machine;
pub mod machines;
pub mod manifest;
pub mod names;
pub mod naming;
pub mod outbox;
pub mod paths;
pub mod pin;
pub mod receipt;
pub mod rehearse;
pub mod room;
pub mod rules;
pub mod send;
pub mod session;
pub mod status;
pub mod sync;
pub mod takeout;
pub mod tree;
pub mod versions;
pub mod walk;
pub mod watch;
pub mod world;

/// The dev lane's front door — `[lanes.dev]` nginx in `config/routes.toml`.
/// dacru ships to boxes that have no repo to read the table from, so the one
/// dev fallback is written down here, once, named for its source.
const DEV_DOOR: &str = "http://chunk.localhost:8000";

/// The door every verb that only knows the data dir dials: the active
/// family's first road, then the address a legacy `dacru login` saved, then
/// the dev fallback.
///
/// **Key first**: when a family has been booted (`dacru login --family`),
/// its cached record names the boxes, and the first road in record order is
/// what every verb that only knows the data dir should dial. The plan's
/// `last_good` isn't persisted, so this is the record's own order — what a
/// fresh boot would pick. The saved `node` file is the compatibility road
/// for an install that never chose a family (and the fake-node tests'
/// fixture); F7 took the `--node` flag that used to override it, and family
/// login still never writes it (`docs/family_client.md`, retire row 8).
///
/// The saved address is **checked before it is believed** (R19). It used to
/// be written non-atomically, so a crash mid-login could leave half a URL —
/// and every verb afterwards dialled it, with a connection error for a
/// symptom and nothing pointing at the file. A value that doesn't read
/// like a front door is said out loud once and skipped.
pub fn door_url(data: &std::path::Path) -> String {
	family_door(data)
		.or_else(|| saved_door(data))
		.unwrap_or_else(|| DEV_DOOR.into())
}

/// The address a legacy `dacru login` saved, if it still reads like a door.
fn saved_door(data: &std::path::Path) -> Option<String> {
	let at = paths::node(data);
	let saved = std::fs::read_to_string(&at)
		.ok()
		.map(|v| v.trim().to_owned())
		.filter(|v| !v.is_empty())?;
	if !reads_like_a_door(&saved) {
		eprintln!(
			"The node saved in {} isn't a web address — using {DEV_DOOR} instead. \
			 `dacru login <user> --family <key>` sets a family up instead.",
			at.display()
		);
		return None;
	}
	Some(saved)
}

/// The active family's first dialable road, if one is held: the record in
/// force, boxes in their own order, blind and mobile skipped — the same
/// first road `FamilyCell::first_target` would pick.
fn family_door(data: &std::path::Path) -> Option<String> {
	if !data.is_dir() {
		return None;
	}
	let store = client::family::store::Store::open(data).ok()?;
	let entry = store.active()?;
	let cached = store.cached(&entry.root)?;
	for view in cached.record.boxes.values() {
		if view.blind || view.mobile {
			continue;
		}
		if let Some(at) = view
			.at
			.iter()
			.find(|at| client::family::Target::parse(at).is_ok())
		{
			return Some(at.clone());
		}
	}
	None
}

/// `http://host` or `https://host[:port][/path]`, and nothing weird in it.
///
/// Deliberately loose: this is not a URL parser, it is the question "could
/// a person have typed this as the box they signed in to". What it exists
/// to catch is the torn write — half a scheme, a stray NUL, a blank line.
fn reads_like_a_door(v: &str) -> bool {
	let Some(rest) = v
		.strip_prefix("http://")
		.or_else(|| v.strip_prefix("https://"))
	else {
		return false;
	};
	let host = rest.split(['/', '?', '#']).next().unwrap_or("");
	!host.is_empty()
		&& !v
			.chars()
			.any(|c| c.is_control() || c.is_whitespace() || c == '\\')
}

#[cfg(test)]
mod tests {
	use std::path::Path;

	use common::test_env::TmpDir;

	use super::*;

	/// R19: `node` was a plain `fs::write`, so a crash could leave anything
	/// at all in it — and whatever it left became the URL every verb dialled.
	/// Now a broken one is skipped and said out loud.
	#[test]
	fn a_torn_node_file_never_becomes_a_dialled_address() {
		let t = TmpDir::new("dacru_lib", "torn_node");
		let data = t.path();
		for torn in [
			"http://",                    // the scheme landed, the host didn't
			"htt",                        // half a scheme
			"://tale.example",            // no scheme at all
			"http://tale.example\u{0}xx", // a NUL from a short write
			"http://tale example",        // a space where a host should be
			"   ",                        // whitespace, which is no answer
			"tale.example",               // a host with no scheme
			"file:///etc/passwd",         // not a door dacru knows
		] {
			std::fs::write(data.join("node"), torn).unwrap();
			assert_eq!(
				door_url(data),
				DEV_DOOR,
				"{torn:?} should not have been dialled"
			);
		}
	}

	#[test]
	fn a_saved_address_is_the_one_dialled() {
		let t = TmpDir::new("dacru_lib", "saved_node");
		let data = t.path();
		for good in [
			"https://tale.example",
			"http://127.0.0.1:8000",
			"http://chunk.localhost:8000",
			"https://tale.example/behind/a/path",
		] {
			std::fs::write(data.join("node"), format!("{good}\n")).unwrap();
			assert_eq!(door_url(data), good);
		}
	}

	#[test]
	fn no_file_means_the_dev_door() {
		let t = TmpDir::new("dacru_lib", "ladder");
		let data: &Path = t.path();
		assert_eq!(door_url(data), DEV_DOOR, "nothing saved");
	}
}
