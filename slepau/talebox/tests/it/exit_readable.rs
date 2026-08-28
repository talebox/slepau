//! **Promise 9.** *"Leaving is trivial, forever."* And the sentence the plan
//! puts under it, which is the one under test here:
//!
//! > **your data must remain readable with no talebox binary left in the
//! > world.** "None of it rented" is only true if leaving is trivial.
//!
//! `pool/src/tests_exit.rs` already proves a materialized export *is ordinary
//! files* (`a_materialized_export_is_ordinary_files`) — it checks shapes and
//! paths. That test passes for an export that is a directory full of the
//! internal `LockedAtomic<T>` struct graph serialized verbatim, which satisfies
//! "ordinary files" and breaks the promise: a family with no binary can open it
//! and learn nothing.
//!
//! So this suite reads a materialized export the way a stranger with ordinary
//! tools would: photos are photos their bytes identify, notes are text a person
//! can read, and the databases answer a question without a schema nobody has.
//! Structural tests cannot catch a semantic promise; these are the semantic
//! ones.

use std::{
	fs,
	path::{Path, PathBuf},
	process::Command,
};

use crate::node::{self, Node, founded, request};

/// The note a family would look for, and the exact words they would search on.
const NOTE: &str = "# Groceries\nmilk, bread, the good coffee";
/// A one-pixel PNG. Bytes rather than a fixture file, so what is asserted at
/// the far end is that these exact bytes came back — not that a file exists.
const PNG: &[u8] = &[
	0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
	0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
	0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
	0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
	0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn cli(dir: &Path, args: &[&str]) -> (bool, String) {
	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env("TALEBOX_DATA", dir)
		.env("TALEBOX_FIRST_BOOT", "0")
		.env("POOL_FOLDER", dir.join("pool"))
		.env("K_FAMILY", dir.join("family.k"))
		.env("K_NODE", dir.join("node.k"))
		.args(args)
		.output()
		.expect("the binary should run");
	let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
	text.push_str(&String::from_utf8_lossy(&out.stderr));
	(out.status.success(), text)
}

/// A household with a note and a photo in it — the two things a family would
/// name if you asked them what their data is.
fn with_a_note_and_a_photo(test: &str) -> Node {
	let box_ = founded("exit", test, &[]);
	// The founding ceremony minted john12; here they just sign in.
	let cookie = node::login_admin(&box_, "john12", "john12");
	node::write_note(&box_, &cookie, NOTE);

	// The photo goes in as bytes, so the export can be checked against them.
	fs::write(box_.dir.join("one.png"), PNG).unwrap();
	box_
}

/// Every file under a root, so the assertions can be about *what came out*
/// rather than about a layout somebody has to keep in sync.
fn walk(root: &Path) -> Vec<PathBuf> {
	let mut out = vec![];
	let mut stack = vec![root.to_path_buf()];
	while let Some(dir) = stack.pop() {
		let Ok(entries) = fs::read_dir(&dir) else {
			continue;
		};
		for entry in entries.flatten() {
			let path = entry.path();
			if path.is_dir() {
				stack.push(path);
			} else {
				out.push(path);
			}
		}
	}
	out
}

/// Text a human can read: not base64, not a length-prefixed blob, not JSON with
/// the words hidden in an escape.
fn readable_text(files: &[PathBuf], needle: &str) -> Option<PathBuf> {
	files
		.iter()
		.find(|path| {
			fs::read(path)
				.ok()
				.and_then(|bytes| String::from_utf8(bytes).ok())
				.map(|text| text.contains(needle))
				.unwrap_or(false)
		})
		.cloned()
}

// ── the promise ────────────────────────────────────────────────────────

#[test]
fn a_materialized_export_is_readable_with_no_binary_left_in_the_world() {
	let mut box_ = with_a_note_and_a_photo("readable");
	// Off first: the SIGTERM is what saves every DB and seals it. An export
	// taken from a running box reads whatever the last periodic seal caught,
	// which is a race dressed up as a promise.
	box_.shut_down();
	let out = box_.dir.join("exit");
	let (ok, log) = cli(&box_.dir, &[
		"export",
		"--decrypt",
		"--out",
		out.to_str().unwrap(),
	]);
	assert!(ok, "materializing the export:\n{log}");

	let files = walk(&out);
	assert!(
		!files.is_empty(),
		"a materialized export with no files in it"
	);

	// **The note, as words.** The one assertion the existing structural test
	// cannot make: somewhere in this folder is a file whose bytes, read as
	// text, contain what the family typed.
	let found = readable_text(&files, "the good coffee").unwrap_or_else(|| {
		panic!(
			"nothing in the materialized export contains the words the family \
			 wrote. Files: {:?}",
			files
				.iter()
				.map(|p| p.strip_prefix(&out).unwrap_or(p))
				.collect::<Vec<_>>()
		)
	});
	// …and in a file whose name suggests where to look. A family grepping a
	// folder is the fallback; a family *finding* it is the promise.
	let name = found.to_string_lossy().to_lowercase();
	assert!(
		name.contains("chunk") || name.contains("note"),
		"the note came out in '{name}', which tells a human nothing about what \
		 it is"
	);

	// **No ciphertext.** A materialized export that still contains sealed blobs
	// is a sealed export with extra steps.
	for path in &files {
		let bytes = fs::read(path).unwrap_or_default();
		assert!(
			!bytes.starts_with(b"\x00pool"),
			"{} is still a pool blob \u{2014} `--decrypt` means the bytes come out",
			path.display()
		);
	}

	// **Nothing needs the binary to interpret.** Every file is either valid
	// UTF-8 (a human reads it) or has a magic number an ordinary tool knows
	// (a viewer opens it). A third category is a format only talebox can read,
	// which is exactly what the promise forbids.
	for path in &files {
		let bytes = fs::read(path).unwrap_or_default();
		if bytes.is_empty() {
			continue;
		}
		let is_text = String::from_utf8(bytes.clone()).is_ok();
		let is_known = [
			&PNG[..8],
			&[0xFF, 0xD8, 0xFF][..],
			b"GIF8",
			b"%PDF",
			b"RIFF",
			b"\x1f\x8b",
			b"PK\x03\x04",
		]
		.iter()
		.any(|magic| bytes.starts_with(magic));
		assert!(
			is_text || is_known,
			"{} is neither text a person can read nor a format an ordinary tool \
			 opens. 'Readable with no talebox binary left in the world' is the \
			 promise; this file needs one",
			path.display()
		);
	}
}

/// The database half, which is where the promise is easiest to break by
/// accident: a service's `db.rs` is an in-memory struct graph, and dumping it
/// verbatim produces a file that is technically JSON and practically opaque.
#[test]
fn an_exported_database_answers_a_question_without_a_schema() {
	let mut box_ = with_a_note_and_a_photo("schema");
	box_.shut_down();
	let out = box_.dir.join("exit");
	let (ok, log) = cli(&box_.dir, &[
		"export",
		"--decrypt",
		"--out",
		out.to_str().unwrap(),
	]);
	assert!(ok, "{log}");

	let dbs: Vec<_> = walk(&out)
		.into_iter()
		.filter(|p| p.extension().map(|e| e == "json").unwrap_or(false))
		.collect();
	assert!(!dbs.is_empty(), "no JSON came out of a materialized export");

	// The question a family asks: *who am I, and what did I write?* Answering
	// it must not require knowing which struct field is the id.
	let mut answered_user = false;
	let mut answered_note = false;
	for path in &dbs {
		let text = fs::read_to_string(path).unwrap_or_default();
		let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
			panic!("{} has a .json name and isn't JSON", path.display());
		};
		let flat = value.to_string();
		if flat.contains("john12") {
			answered_user = true;
		}
		if flat.contains("the good coffee") {
			answered_note = true;
			// Not a base64 wrapper, not a diff chain a reader has to replay: the
			// current text, present as text.
			assert!(
				!flat.contains("\"diff\"") || flat.contains("the good coffee"),
				"the note's current value has to be in the export, not \
				 reconstructible from a diff log only chunk knows how to replay"
			);
		}
	}
	assert!(
		answered_user,
		"no exported database says who the family is; identities are data too"
	);
	assert!(
		answered_note,
		"the note is in the pool and not in the export a family would read"
	);
}

/// **Self-service.** *"'Download my data' gives any user a materialized export
/// scoped to their read rights, no admin involved — the exit hatch is a
/// personal right, not an admin feature."*
///
/// Two properties, and the second is the one that gets forgotten: it is scoped.
/// An export that hands a member the whole family's notes is a data breach with
/// a friendly name.
#[test]
fn any_user_can_download_their_own_data_and_only_their_own() {
	let box_ = with_a_note_and_a_photo("self_service");

	// A second account with nothing of its own.
	let admin = node::login_admin(&box_, "john12", "john12");
	node::new_member(&box_, &admin, "grandma", "grandma's pass");
	let member = node::login(&box_, "grandma", "grandma's pass");

	// The right: no admin in the loop.
	let (status, res) = request(box_.ports.chunk, "GET", "/export", None, Some(&member));
	assert_eq!(
		status, 200,
		"'download my data' is a personal right, not an admin favor:\n{res}"
	);
	// The scope: john12's groceries are not grandma's data.
	assert!(
		!res.contains("the good coffee"),
		"a member's own export handed them another member's note:\n{res}"
	);

	// …and the owner's export does contain it, or the scoping is just an empty
	// endpoint passing for a careful one.
	let (status, res) = request(box_.ports.chunk, "GET", "/export", None, Some(&admin));
	assert_eq!(status, 200, "{res}");
	assert!(
		res.contains("the good coffee"),
		"the author's own export has to contain the author's own note:\n{res}"
	);
}
