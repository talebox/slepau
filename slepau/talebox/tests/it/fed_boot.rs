//! **A doc that can't be read never boots the box as a federation of zero.**
//!
//! FED-2 (robustness 2026-09-06). `serve.rs` used to answer *any* failure
//! to open the wire with "No federation wire" and `node = None` — so an
//! ex-owner whose `doc.json` rotted came back with every fence `Ok`, acking
//! writes into datasets it had signed away. `DocSource` already had the
//! right philosophy for the same bytes at runtime: bad bytes never widen who
//! may write. Boot now takes it too: a box that demonstrably *held* a doc
//! and can't verify what is on disk boots **fenced** — the refusal is said at
//! boot, and every write is refused with the reason — until a human puts a
//! doc back. A box that never held one is still a federation of zero,
//! exactly as before.
//!
//! **The session cutover sharpened one sentence.** The record is the session
//! CA now (`auth::session`): a box whose doc can't be read verifies and mints
//! nothing, so "reads still work" (the shared-key era's promise) is not
//! observable through an authenticated door — the whole box is closed to
//! sessions until the record is readable. What survives is the half FED-2
//! was really about: the box does not silently become a solo writer, it says
//! why, and it reopens the moment a doc is back.

use std::fs;

use serde_json::json;

use crate::node::{self, SUPER, Spawn};

#[test]
fn a_doc_that_cant_be_read_boots_the_box_fenced_not_solo() {
	let mut box_ = node::founded("fed_boot", "torn_doc", &[]);
	let cookie = node::login_super(&box_);
	node::write_note(&box_, &cookie, "# Written while the doc was whole\n");
	box_.shut_down();

	// The rot: half an envelope. The fence file beside it still says epoch 1,
	// so this box demonstrably *was* in a federation.
	let doc = box_.file("pool/fed/doc.json");
	let whole = fs::read_to_string(&doc).unwrap();
	fs::write(&doc, &whole[..whole.len() / 2]).unwrap();
	assert_eq!(box_.epoch(), Some(1), "the fence remembers the doc");

	let mut box_ = Spawn::again(&box_).start();
	box_.waits_up();
	assert!(
		box_.output().contains("can't be read"),
		"the box says why it is fenced, once and loudly, at boot:\n{}",
		box_.output()
	);

	// No session authority: a login is refused (the record is the CA), and
	// the cookie minted while the doc was whole resolves to nobody.
	let body = json!({ "user": SUPER.0, "pass": SUPER.1 }).to_string();
	let (status, res) = node::request(box_.ports.auth, "POST", "/login", Some(&body), None);
	assert_ne!(
		status,
		200,
		"a torn record must not mint a session: {res}\n — the box said —\n{}",
		box_.output()
	);
	let (status, res) = node::chunk_read(&box_, &cookie, "whole");
	assert_ne!(
		status, 200,
		"a cookie minted before the tear was accepted over an unreadable \
		 record: {res}"
	);
	box_.shut_down();

	// A human restores the record, and the box is a box again — sessions
	// mint, reads are served, and the note written before the rot is there.
	fs::write(&doc, &whole).unwrap();
	let mut box_ = Spawn::again(&box_).start();
	box_.waits_up();
	let cookie = node::login_super(&box_);
	let (status, res) = node::chunk_read(&box_, &cookie, "whole");
	assert_eq!(
		status,
		200,
		"a restored record reopens the box: {res}\n — the box said —\n{}",
		box_.output()
	);
	box_.shut_down();
}

/// **A boot is not a signature.** The fence is the root's to move, and a box
/// that re-signed its own record on every start would move the family's epoch
/// without anybody deciding anything — every restart one epoch newer, every
/// partition a fork, and `docs/family.md`'s "the record in force" a thing the
/// process rewrites whenever it feels like it. Boot reads the record; signing
/// is a ceremony. A founded box is restarted twice, and the fence file and the
/// bytes must come back exactly as the founding left them.
#[test]
fn a_boot_leaves_the_epoch_alone() {
	let mut box_ = node::founded("fed_boot", "boot_epoch", &[]);
	assert_eq!(box_.epoch(), Some(1), "the founding signs epoch 1");
	let doc = box_.file("pool/fed/doc.json");
	let whole = fs::read(&doc).unwrap();
	box_.shut_down();

	for round in 2..=3 {
		let mut box_ = Spawn::again(&box_).start();
		box_.waits_up();
		assert_eq!(
			box_.epoch(),
			Some(1),
			"boot {round} moved the fence without a signature"
		);
		assert_eq!(
			fs::read(&doc).unwrap(),
			whole,
			"boot {round} rewrote the record; the bytes are the family's"
		);
		box_.shut_down();
	}
}
