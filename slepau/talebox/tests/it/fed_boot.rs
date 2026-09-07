//! **A doc that can't be read never boots the box as a federation of zero.**
//!
//! FED-2 (robustness 2026-09-06). `serve.rs` used to answer *any* failure
//! to open the wire with "No federation wire" and `node = None` — so an
//! ex-owner whose `doc.json` rotted came back with every fence `Ok`, acking
//! writes into datasets it had signed away. `DocSource` already had the
//! right philosophy for the same bytes at runtime: bad bytes never widen who
//! may write. Boot now takes it too: a box that demonstrably *held* a doc
//! and can't verify what is on disk boots **fenced** — reads served, every
//! write refused with the reason — until a human puts a doc back. A box that
//! never held one is still a federation of zero, exactly as before.

use std::fs;

use serde_json::json;

use crate::node::{self, Spawn};

#[test]
fn a_doc_that_cant_be_read_boots_the_box_fenced_not_solo() {
	let mut box_ = node::founded("fed_boot", "torn_doc", &[]);
	let cookie = node::login_super(&box_);
	node::write_note(&box_, &cookie, "written while the doc was whole");
	box_.shut_down();

	// The rot: half an envelope. The fence file beside it still says epoch 1,
	// so this box demonstrably *was* in a federation.
	let doc = box_.file("pool/fed/doc.json");
	let whole = fs::read_to_string(&doc).unwrap();
	fs::write(&doc, &whole[..whole.len() / 2]).unwrap();
	assert_eq!(box_.epoch(), Some(1), "the fence remembers the doc");

	let mut box_ = Spawn::again(&box_).start();
	box_.waits_up();
	// The reboot minted fresh PASETO keys, so sign in again — auth carries no
	// fence, and a box you can't sign in to is not "read-only", it is down.
	let cookie = node::login_super(&box_);

	let (status, res) = node::chunk_read(&box_, &cookie, "whole");
	assert_eq!(
		status,
		200,
		"reads are still served — the replica is whole, only the doc isn't: {res}\n\
		 — the box said —\n{}",
		box_.output()
	);

	let (status, res) = node::request(
		box_.ports.chunk,
		"PUT",
		"/chunks",
		Some(&json!({ "value": "written over a doc nobody can read" }).to_string()),
		Some(&cookie),
	);
	assert_eq!(
		status,
		409,
		"a write on a box whose doc can't be read is refused, never acked: {res}\n\
		 — the box said —\n{}",
		box_.output()
	);
	assert!(
		res.contains("can't be read"),
		"the refusal says why, so the app can show it: {res}"
	);
	assert!(
		box_.output().contains("can't be read"),
		"and the log says it once, loudly, at boot:\n{}",
		box_.output()
	);
	box_.shut_down();
}
