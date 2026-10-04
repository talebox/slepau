//! **M0b's boot-migration gate** (docs/anchor.md, "the spine transplant"),
//! end to end: a box carrying a savefile from the savefile era boots,
//! imports it into the spine (`<home>/kurji.spine.redb`) exactly once, and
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
	let spawn = Spawn::new("kurji_spine", "migrate");

	// The old world: one record, savefile-shaped, its original flat in
	// kurji's originals folder under its id — exactly what a savefile-era box
	// left, in the home this box has now
	let id = kurji::db::MediaId::from(42u64).to_quint();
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

	// First boot: the ladder reads the savefile, the spine imports it
	let mut box_ = spawn.start();
	let cookie = node::super_admin(&box_, "john12", "john12");
	let (status, body) = request(
		box_.ports.kurji,
		"GET",
		&format!("/{id}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "the imported record serves: {body}");
	assert!(body.contains("hello spine"), "the original's bytes: {body}");
	box_.shut_down();
	assert!(
		box_.file("kurji.spine.redb").is_file(),
		"redb is the truth now, and the marker rode the import"
	);
	assert!(
		box_.file("kurji.db.json.imported").is_file(),
		"the savefile was set aside, not deleted — the pre-transplant original survives"
	);

	// Both savefile-shaped files go away entirely. If the second boot
	// re-imported (or still read either at all), the record would be gone
	// with them.
	fs::remove_file(box_.file("kurji.db.json")).ok();
	fs::remove_file(box_.file("kurji.db.json.imported")).unwrap();

	let mut box_ = Spawn::again(&box_).start();
	// The reboot minted fresh PASETO keys, so sign in again
	let cookie = node::login(&box_, "john12", "john12");
	let (status, body) = request(
		box_.ports.kurji,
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

/// `docs/kurji.md`'s seam 1, migration half: a savefile from before the
/// tier retired — `tier: "curated"|"kept"` plus curated-only `shared` —
/// still loads, and the gallery it renders is unchanged. `curated` folds
/// to on the counter, `kept` off; the old wall's absence of a `shared` key
/// on `kept` folds to `false`, same as the field always defaulted.
#[test]
fn an_old_tier_field_folds_and_the_counter_stays_the_same() {
	let spawn = Spawn::new("kurji_spine", "tier_fold");

	let curated_id = kurji::db::MediaId::from(43u64).to_quint();
	let kept_id = kurji::db::MediaId::from(44u64).to_quint();
	fs::write(
		spawn.path(&format!("kurji/{curated_id}")),
		b"on the counter",
	)
	.unwrap();
	fs::write(spawn.path(&format!("kurji/{kept_id}")), b"off the counter").unwrap();
	fs::write(
		spawn.path("kurji.db.json"),
		json!({
			"media": [
				{
					"id": curated_id,
					"name": "gallery.png",
					"tier": "curated",
					"shared": true,
					"meta": { "type": "image/png" },
				},
				{
					"id": kept_id,
					"name": "attic.png",
					"tier": "kept",
					"meta": { "type": "image/png" },
				},
			],
			"by_owner": { "john12": [&curated_id, &kept_id] },
		})
		.to_string(),
	)
	.unwrap();

	let mut box_ = spawn.start();
	let cookie = node::super_admin(&box_, "john12", "john12");

	// The counter's own facts, as the owner sees them (`counted` is the
	// hand-fact half of `DB::on_the_counter`): the old `curated` record is
	// still on the counter, the old `kept` one still isn't. `facts/mine`
	// answers every owned record — both wings — with the record's own
	// fact.
	let (status, body) =
		request(box_.ports.kurji, "GET", "/facts/mine", None, Some(&cookie));
	assert_eq!(status, 200, "{body}");
	let page: serde_json::Value =
		serde_json::from_str(body.split_once("\r\n\r\n").unwrap().1).expect("a json body");
	let rows = page["rows"].as_array().expect("rows");
	let on_counter = |id: &str| {
		rows
			.iter()
			.find(|r| r["id"] == id)
			.unwrap_or_else(|| panic!("{id} missing from facts/mine: {rows:?}"))["counted"]
			.as_bool()
			.unwrap()
	};
	assert!(
		on_counter(&curated_id),
		"the old curated record is on the counter still"
	);
	assert!(!on_counter(&kept_id), "the old kept record is still off it");

	// The old `shared` bit survived the fold onto the new plain field too
	let (status, body) = request(
		box_.ports.kurji,
		"GET",
		&format!("/{curated_id}?raw=true"),
		None,
		None,
	);
	assert_eq!(
		status, 200,
		"the shared record reads out logged-out: {body}"
	);

	box_.shut_down();
}
