//! **Promise 2.** *"Nothing durable-acked is ever lost. Disconnection costs at
//! most a visible conflict copy — never a silent merge, never silent loss."*
//! And **promise 3**: *"Durability is chosen, then enforced by math."*
//!
//! The two words in "durable-ack" are tested in different crates and never
//! together. `common/src/stage.rs` proves a journal entry clears when home acks
//! it (`a_drained_write_leaves_when_home_acks_it`); `pool/src/tests_place.rs`
//! proves `ensure_durable` reaches K copies. Nothing asserts the ack *waits for*
//! the durability — and if it doesn't, a client clears its journal on a write
//! that exists in exactly one place, which is precisely the silent loss the
//! promise forbids.
//!
//! Single-box here on purpose: `copies = 2` on a federation of one is a
//! permanent shortfall, which makes it the cheapest place to ask whether an ack
//! is honest about one. The multi-box version is `test fed`'s walkthrough 1.

use std::{fs, time::Duration};

use client::proto::mint_op;
use serde_json::json as j;

use crate::node::{self, Node, Spawn, claimed, json, request, safety, until, write_note};
// A box's own log, read the way `release.rs` reads it: the newest row under a
// key, out of the `vreji` folder the process is still writing.
use crate::release::record;

/// A box whose policy asks for more copies than it can possibly have. Every
/// seal it makes is short, so anything it calls durable is a claim it cannot
/// back — which is the state under test rather than an error.
///
/// The cookie is the super admin's: `/safety` is gated on `status:read`, which
/// an admin short-circuits and a member does not.
fn short_of_k(test: &str) -> (Node, String) {
	// No policy override: `Policy::default()` is already `copies: 2` across
	// `households`, which the plan calls "deliberately unsatisfiable on one
	// box". Setting it explicitly would have been a test agreeing with itself.
	// The scrub is daily and never runs at boot (`common::init::backup`):
	// the one eventually in this file has to fit in a test, so the lane asks
	// for it every few seconds — the cadence is the knob, the finding isn't.
	let box_ = Spawn::new("durable", test)
		.env("POOL_SCRUB_EVERY_SECS", "3")
		.start();
	box_.waits_up();
	let admin = node::super_cookie(&box_);
	(box_, admin)
}

/// How many blobs the pool holds — the harness's walker
/// (docs/dedup_2026-08-30.md 3.1).
fn blobs(box_: &Node) -> usize {
	let mut count = 0;
	node::visit(&box_.dir.join("pool/blobs"), &mut |_| count += 1);
	count
}

// ── the promise ────────────────────────────────────────────────────────

/// Promise 2 at its most literal: a write that landed has to be *acked*.
///
/// It wasn't. `chunks_put` broadcast its resource ping with `.unwrap()`, and a
/// broadcast send fails for exactly one reason — nobody is subscribed. So a
/// family member writing a note from anything that isn't holding a live
/// websocket panicked the handler: the write reached the DB and the caller got
/// a closed connection with no response at all, which is indistinguishable
/// from the box being dead and is the one thing a journaling client must never
/// be told, because it retries.
///
/// Every websocket test in the tree passed throughout, because a websocket
/// test has a subscriber by construction.
#[test]
fn a_write_with_nobody_listening_is_still_acked() {
	let (box_, cookie) = short_of_k("no_listener");
	// A birth with no `id` in the request is born under the claim its text
	// carries (`docs/notes.md` §Identity), so the harness's own write mints
	// one — the point here is the *reply*, not what the note says.
	let (status, res) = request(
		box_.ports.chunk,
		"PUT",
		"/chunks",
		Some(&j!({ "value": claimed("# Nobody is watching\n", &mint_op()) }).to_string()),
		Some(&cookie),
	);
	assert_eq!(
		status,
		200,
		"an HTTP-only client holds no socket, which is the ordinary case and \
		 not an error. Status 0 here means the connection closed with no reply \
		 at all:\n{res}\n— the box said —\n{}",
		box_.output()
	);
}

// ── durability ───────────────────────────────────────────────────────

/// The ack itself, and the box saying out loud why it can't back it.
///
/// A write that is acked durable has to be a write the pool can really produce
/// K copies of; a write that cannot be is acked as *pending*. The seam is the
/// *reply*: `common/src/stage.rs` proves a journal entry clears when home acks
/// and `pool/src/tests_place.rs` proves `ensure_durable` reaches K, so what
/// this box must not do is tell a client its one-copy write is safe.
///
/// The safety screen is the same box's other half: a shortfall is *"a state,
/// not an error"*, and it has to be a state the box says out loud. What the
/// screen makes of records is pinned in `vreji::safety`
/// (`amber_is_one_household_and_says_so`); what only a process can say is that
/// this box's own default policy is what writes them.
#[test]
fn an_ack_is_not_durable_until_the_copies_the_policy_asked_for_exist() {
	let (box_, cookie) = short_of_k("ack");
	write_note(&box_, &cookie, "# Is this safe yet\n");
	let id = node::find_note(&box_, &cookie, "is this safe yet");

	// Wait on the row the screen below reads, rather than a blob count: a
	// shortfall on the box's own log is exactly what the amber is about.
	assert!(
		until(Duration::from_secs(60), || {
			record(&box_.dir, "pool_shortfall:chunk").is_some()
		}),
		"nothing was sealed, so there is no durability question to ask yet:\n{}",
		box_.output()
	);

	// Ask the box what it thinks. The reply may not claim K-durability on a box
	// that structurally cannot have it — one household, copies = 2.
	let (status, res) = request(
		box_.ports.chunk,
		"GET",
		&format!("/chunks/{id}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "{res}");
	let flat = json(&res).to_string();
	assert!(
		!flat.contains("\"durable\":true"),
		"this box holds exactly one copy and the policy asked for two, so \
		 nothing here may be flagged durable. A client that believes this clears \
		 its journal and the write exists in one place:\n{flat}"
	);

	// Green/amber/red per dataset, and "one household" is amber by name. A box
	// that cannot reach K and reports green has broken promise 3 in the
	// direction that loses data quietly.
	let flat = safety(&box_, &cookie).to_string();
	assert!(
		flat.contains("Amber") || flat.contains("amber"),
		"a box that is one household deep on copies = 2 must not read green. \
		 The plan puts this in the redundancy policy rather than the fine print: \
		 {flat}"
	);
	assert!(
		flat.contains("household") || flat.contains("heal"),
		"amber has to say *why*, or a family reads a color and learns nothing: \
		 {flat}"
	);
}

/// Promise 3's arithmetic, on the only box that can prove it locally: losing a
/// blob must be survivable to K−1, and a single-household box is therefore
/// *not* safe — which the pool has to notice rather than discover on a read.
///
/// The finding itself is pinned in-process (`pool/src/tests.rs`,
/// `scrub_flags_exactly_the_flipped_blob`) and so is the screen's rendering of
/// it (`vreji::safety`, `red_is_a_corrupt_blob_with_an_honest_remedy`). What
/// only a process can say is that the cadence knob this lane turns actually
/// runs the scrub, on nobody's read.
#[test]
fn a_scrub_finds_the_blob_that_went_missing_rather_than_a_reader_finding_it() {
	let (box_, cookie) = short_of_k("scrub");
	write_note(&box_, &cookie, "# The only copy\n");
	assert!(
		until(Duration::from_secs(60), || blobs(&box_) > 0),
		"a blob to lose"
	);

	// Flip a byte in whatever the pool sealed. A corrupt blob is the one thing
	// the plan calls red rather than amber.
	let mut victim = None;
	let mut stack = vec![box_.dir.join("pool/blobs")];
	while let Some(dir) = stack.pop() {
		for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
			let path = entry.path();
			if path.is_dir() {
				stack.push(path);
			} else if victim.is_none() {
				victim = Some(path);
			}
		}
	}
	let victim = victim.expect("a blob to corrupt");
	let mut bytes = fs::read(&victim).unwrap();
	let last = bytes.len() - 1;
	bytes[last] ^= 0xFF;
	fs::write(&victim, &bytes).unwrap();

	// The scrub is on a cadence, so this is an eventually — but it has to
	// happen without anybody reading the blob, which is the difference between
	// a backup and a hope. The row is the pool's own account of the pass:
	// (checked, bytes, corrupt, seconds, missing).
	assert!(
		until(Duration::from_secs(60), || {
			record(&box_.dir, "pool_scrub").is_some_and(|row| row[2] > 0)
		}),
		"a blob that no longer matches its address is the one red state in the \
		 plan, and the scrub has to find it on its own \u{2014} a family should \
		 never learn about corruption from a photo that won't open:\n{}",
		box_.output()
	);
}
