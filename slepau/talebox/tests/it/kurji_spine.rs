//! **The stray savefile is nobody's input.** The M0b spine transplant is
//! done and its savefile rung is gone, so a box carrying a savefile-era
//! `<home>/kurji.db.json` boots into its spine with the file unread — no
//! import, no `.imported` copy — and the second boot reads the spine just
//! the same. The record an old box held is simply not there, which is the
//! clean-install rule (`docs/family_services.md`).
//!
//! The old tier fold (`tier: "curated"|"kept"` → the counter) is pinned
//! in-crate on the spine now: `kurji::db::def`'s
//! `a_savefile_from_before_the_counter_loads_unchanged`, where the fold
//! belongs.

use std::fs;

use serde_json::json;

use crate::node::{self, Spawn, request};

#[test]
fn a_stray_savefile_is_never_read_and_the_spine_is_the_truth() {
	let spawn = Spawn::new("kurji_spine", "stray");
	let id = kurji::db::MediaId::from(42u64).to_quint();

	// The old world, sitting there unread: one record, savefile-shaped, its
	// original flat under its id — exactly what a savefile-era box left in
	// the home this box has now
	fs::write(spawn.path(&format!("kurji/{id}")), b"hello spine").unwrap();
	fs::write(
		spawn.path("kurji.db.json"),
		json!({
			"media": [{ "id": id, "name": "hello.txt" }],
			"by_owner": { "john12": [&id] },
		})
		.to_string(),
	)
	.unwrap();

	// First boot: nothing imports the file, so the record is not served
	let mut box_ = spawn.start();
	let cookie = node::super_admin(&box_, "john12", "john12");
	let (status, body) = request(
		box_.ports.kurji,
		"GET",
		&format!("/{id}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 404, "the stray savefile is nobody's input: {body}");
	assert!(
		box_.file("kurji.spine.redb").is_file(),
		"the spine is the truth now"
	);
	assert!(
		!box_.file("kurji.db.json.imported").exists(),
		"nothing set the savefile aside — there is no rung left to read one"
	);
	box_.shut_down();

	// The second boot reads the spine and never the file
	let mut box_ = Spawn::again(&box_).start();
	let cookie = node::login(&box_, "john12", "john12");
	let (status, _) = request(
		box_.ports.kurji,
		"GET",
		&format!("/{id}"),
		None,
		Some(&cookie),
	);
	assert_eq!(
		status, 404,
		"the second boot reads the spine, never a savefile"
	);
	box_.shut_down();
}
