//! **M0b's boot-migration gate** (docs/anchor.md, "the spine transplant"),
//! end to end: a box carrying a savefile from the savefile era boots,
//! imports it into the spine (`media_/spine.redb`) exactly once, and
//! serves the old record through the same door as ever. Then the savefile
//! is deleted outright and the box boots again — redb is the truth, the
//! import never re-runs, nothing was lost with the file.
//!
//! The fixture record is deliberately *pre-fanout* (no `b3`, its original
//! flat under its id), so the boot also exercises M0a's one-time
//! migration writing through to the spine: the learned hash must survive
//! the reboot without a savefile to carry it.

use std::fs;

use serde_json::json;

use crate::node::{self, Spawn, request};

#[test]
fn a_savefile_boots_into_the_spine_and_the_second_boot_never_reads_it() {
	let spawn = Spawn::new("media_spine", "migrate");

	// The old world: one record, savefile-shaped, its original flat in
	// MEDIA_FOLDER under its id — exactly what a savefile-era box left
	let id = media::db::MediaId::from(42u64).to_quint();
	fs::write(spawn.path(&format!("media/{id}")), b"hello spine").unwrap();
	fs::write(
		spawn.path("media.db.json"),
		json!({
			"media": [{ "id": id, "name": "hello.txt" }],
			"by_owner": { "john12": [&id] },
		})
		.to_string(),
	)
	.unwrap();

	// First boot: the ladder reads the savefile, the spine imports it
	let mut box_ = spawn.start();
	let cookie = node::super_admin(&box_, "john12", "john12");
	let (status, body) = request(
		box_.ports.media,
		"GET",
		&format!("/{id}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "the imported record serves: {body}");
	assert!(body.contains("hello spine"), "the original's bytes: {body}");
	box_.shut_down();
	assert!(
		box_.file("media/spine.redb").is_file(),
		"redb is the truth now, and the marker rode the import"
	);
	assert!(
		box_.file("media.db.json.imported").is_file(),
		"the savefile was set aside, not deleted — the pre-transplant original survives"
	);

	// Both savefile-shaped files go away entirely. If the second boot
	// re-imported (or still read either at all), the record would be gone
	// with them.
	fs::remove_file(box_.file("media.db.json")).ok();
	fs::remove_file(box_.file("media.db.json.imported")).unwrap();

	let mut box_ = Spawn::again(&box_).start();
	// The reboot minted fresh PASETO keys, so sign in again
	let cookie = node::login(&box_, "john12", "john12");
	let (status, body) = request(
		box_.ports.media,
		"GET",
		&format!("/{id}"),
		None,
		Some(&cookie),
	);
	assert_eq!(
		status, 200,
		"the second boot reads the spine, never a savefile: {body}"
	);
	assert!(body.contains("hello spine"));
	box_.shut_down();
}
