//! **S2's floor cell: a record whose bytes live only at the other box opens
//! through a 307.**
//!
//! Two real boxes, one hand-signed record naming both, and one copy of the
//! bytes. South is the family's byte-less member (`share = 0` — "a box with
//! a small disk" in `docs/family.md`'s words), so north's ingest places
//! nothing there by policy, not by accident. South gets the *record*
//! (imported once into its own spine, so this cell is about the read and not
//! about the union), and its own store and pool hold neither the original
//! nor the manifest. The read at south's front door must answer a 307 to
//! north — the one cross-box redirect the family keeps — and north must
//! serve the bytes.
//!
//! Not the ceremony's road on purpose: `join_ceremony.rs` pins joining, and
//! this cell needs two boxes in one family, not the invitation that got
//! them there. The record is signed by the root north minted at its own
//! first boot, and both boxes boot with it.
//!
//! **The true floor-B cell lives in `test fed`** (`docs/matrix.md`: floor B
//! is `test fed`/`test app`-shaped lanes with nginx in front). This is the
//! closest cell the `it` harness can run honestly: the same two real
//! processes, the same record, the same 307 — minus the proxy.

use std::time::Duration;

use common::federation::{BoxEntry, Doc, SignedDoc};
use serde_json::json;

use crate::node::{self, CEREMONY, Node, SUPER, Spawn, poll};

/// A box's record, parsed — the one box it names, read off its own disk.
fn own_doc(box_: &Node) -> Doc {
	let signed: SignedDoc = serde_json::from_value(
		box_
			.signed_doc()
			.expect("a founded box has a record on disk"),
	)
	.expect("the envelope parses");
	Doc::from_toml(&signed.doc).expect("the record parses")
}

/// Overwrites a box's record with `signed`, fence included.
fn adopt(box_: &Node, signed: &SignedDoc) {
	std::fs::write(
		box_.file("pool/fed/doc.json"),
		serde_json::to_string_pretty(signed).unwrap(),
	)
	.unwrap();
	std::fs::write(box_.file("pool/fed/epoch.json"), r#"{"epoch":2}"#).unwrap();
}

#[test]
fn a_record_whose_bytes_live_only_at_the_other_box_opens_through_a_307() {
	// Two held-out boxes, each minting its own keys and record, so the
	// shared record below can name both by key.
	let mut north = Spawn::new("kurji_bytes", "holder").start();
	let mut south = Spawn::new("kurji_bytes", "reader").start();
	north.shut_down();
	south.shut_down();

	// One record, signed by north's root, naming both boxes. South shares
	// no disk: a read there can only be served from elsewhere.
	let root = pool::release::RootKey::load(&north.file("root.k"))
		.unwrap()
		.expect("a founded box holds its root secret");
	let mut doc = own_doc(&north);
	let south_doc = own_doc(&south);
	let south_pk = south_doc.boxes.values().next().unwrap().key;
	let south_name = Doc::node_name(&south_pk);
	doc.epoch = 2;
	doc.boxes.insert(south_name, BoxEntry {
		key: south_pk,
		household: "south".into(),
		share: 0,
		at: vec![south.door()],
		root: false,
		blind: false,
		mobile: false,
		pin: vec![],
	});
	let shared = SignedDoc::sign(&root, &doc).expect("the two-box record signs");
	adopt(&north, &shared);
	adopt(&south, &shared);
	std::fs::copy(north.file("root.pub"), south.file("root.pub"))
		.expect("south verifies the record under north's root");

	// North: founded, logged in, one file uploaded and published. Its
	// ingest seals the original and places it — south is not a candidate.
	let north = Spawn::again(&north).start();
	let cookie = node::super_admin(&north, SUPER.0, SUPER.1);
	let bytes = b"the family's only copy of these bytes".to_vec();
	let up = node::request_bytes(
		north.ports.kurji,
		"POST",
		"/kurji",
		Some(&bytes),
		Some(&cookie),
	);
	assert_eq!(up.status, 200, "the upload lands: {}", up.text());
	let media: serde_json::Value =
		serde_json::from_slice(&up.body).expect("a media record");
	let id = media["id"].as_str().expect("an id").to_owned();
	assert!(
		media["meta"]["pool"].is_string(),
		"the record carries the sealed manifest: {media}"
	);
	let patch = node::request_bytes(
		north.ports.kurji,
		"PATCH",
		&format!("/kurji/{id}"),
		Some(br#"{"shared":true}"#),
		Some(&cookie),
	);
	assert_eq!(patch.status, 200, "publishing it: {}", patch.text());
	let media: serde_json::Value =
		serde_json::from_slice(&patch.body).expect("the patched record");

	// South: the same record, no bytes. South's spine is seeded with the
	// one-time import the ladder used to run, minus the file — a record
	// this box holds, whose bytes it never had.
	{
		let spine = kurji::db::spine::Spine::open(&south.file("kurji.spine.redb"))
			.expect("south's spine is there to seed");
		let data: kurji::db::def::DBData = serde_json::from_value(json!({
			"media": [media],
			"by_owner": { SUPER.0: [id] },
		}))
		.expect("the record row's shape");
		spine
			.import(&data)
			.expect("the record lands in south's spine");
	}
	let south = Spawn::again(&south).start();

	// The read: the record is here, the bytes are not, and the record names
	// exactly one box that can serve them.
	let path = format!("/kurji/{id}?raw=true");
	let res = poll(CEREMONY, Duration::from_millis(250), || {
		let r = node::request_bytes(south.ports.web, "GET", &path, None, None);
		(r.status != 404).then_some(r)
	})
	.unwrap_or_else(|| panic!("south never served the record:\n{}", south.output()));
	assert_eq!(
		res.status,
		307,
		"south's store and pool are empty — the honest answers are a 307 or a 404, \
		 and got {}: {}",
		res.status,
		res.text()
	);
	let want = format!("{}/kurji/{id}?raw=true", north.door());
	assert_eq!(
		res.header("location"),
		Some(want.as_str()),
		"exactly one hop, to the one member the record places the bytes on"
	);

	// …and the hop lands: north holds them and serves them, byte for byte.
	let served = node::request_bytes(
		north.ports.web,
		"GET",
		&format!("/kurji/{id}?raw=true"),
		None,
		None,
	);
	assert_eq!(served.status, 200, "north serves: {}", served.text());
	assert_eq!(served.body, bytes, "the original, byte for byte");
}
