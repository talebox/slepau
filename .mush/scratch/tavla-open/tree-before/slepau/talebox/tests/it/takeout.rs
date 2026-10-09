//! **Promise 9's Takeout shape, read back from a real door.**
//!
//! `docs/promises.toml`'s pending for promise 9 names exactly this cell:
//! the importer's *carry* already runs against a real node (`test drill`'s
//! takeout leg), but what no lane asserted against the real door was the
//! *shape* it files — `arrival.path`, the told rung and the `by_hash` join
//! were still only the scripted fake's promises (`dacru/src/takeout/mod.rs`'s
//! own tests, which answer as a fake node), because nothing read a landed
//! record's fields back over HTTP. The module is a library for exactly this,
//! so here the real `dacru::takeout::run` is driven against a real `talebox`
//! node's front door, and the landed records are read back the way the
//! gallery reads them.
//!
//! What the door lets this pin, and where it says so:
//!
//! - **`arrival.path` is the album** — `Takeout/Google Photos/Beach 2019`
//!   shaved to `Beach 2019` by the plan, tidied by the door's `X-Path`
//!   rule. `arrival.how` is the drop it is, and `arrival.batch` is one
//!   `takeout_…` run: one import is one `X-Batch`, what "came in together"
//!   means to the librarian.
//! - **the told rung** — the sidecar's `photoTakenTime` lands as
//!   `taken { ts, confidence: "told" }`, the one rung nothing below can
//!   overwrite.
//! - **the `by_hash` join** — a second run that remembers nothing (a fresh
//!   data dir, so no manifest can skip the wire) posts the same bytes
//!   again, the drop door answers with the record it already had, and the
//!   owner's facts still show one record per blob, under the first run's
//!   ids.
//!
//! The read-back door is `GET /kurji/facts/mine` (`docs/room.md` §2), the
//! owner-scoped snapshot: a landed `Media` record has no HTTP read of its
//! own — `GET /kurji/{id}` serves bytes — so the subset here is what the
//! gallery's engine already evaluates filters over. The full record (the
//! version table, `shared`, the raw probe) has no read door, and none of
//! promise 9's shape needs one.

use std::{fs, path::Path};

use serde_json::Value;

use crate::{
	ingest::sign_in,
	node::{self, Node, Spawn, json, request},
	tmp::TmpDir,
};

/// The sidecar's capture date — 2019-06-08T10:40:00Z, inside the ladder's
/// 1990..=next-year bounds, so the told rung accepts it.
const TAKEN: i64 = 1_560_000_000;

/// The album the export's scaffold shaves down to (`plan::album_of`): the
/// leading `Takeout/Google Photos` never becomes part of a group.
const ALBUM: &str = "Beach 2019";

/// The owner's own snapshot on the box's real front door: the HTTP shape a
/// landed record has.
fn facts_mine(box_: &Node, cookie: &str) -> Vec<Value> {
	let (status, res) = request(
		box_.ports.web,
		"GET",
		"/kurji/facts/mine",
		None,
		Some(cookie),
	);
	assert_eq!(status, 200, "the owner reads their own facts:\n{res}");
	let page = json(&res);
	assert_eq!(page["more"], false, "one page holds two photos: {page}");
	assert_eq!(
		page["arriving"].as_u64(),
		Some(0),
		"a drop names its record on the door, so nothing is still crossing: {page}"
	);
	page["rows"].as_array().expect("rows").to_vec()
}

/// The one landed record named `name`, or a panic with the whole page.
fn named<'a>(rows: &'a [Value], name: &str) -> &'a Value {
	rows
		.iter()
		.find(|r| r["name"] == name)
		.unwrap_or_else(|| panic!("no record named {name}: {rows:#?}"))
}

/// The manifest a run wrote under its own `dacru/takeout/<out_key>/`.
fn manifest(data: &Path) -> Vec<Value> {
	let runs = fs::read_dir(data.join("takeout")).expect("the run's own folder");
	let dir = runs
		.filter_map(Result::ok)
		.find(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
		.expect("one takeout run dir")
		.path();
	fs::read_to_string(dir.join("manifest.jsonl"))
		.expect("the run's manifest")
		.lines()
		.filter(|l| !l.trim().is_empty())
		.map(|l| serde_json::from_str(l).expect("a manifest line"))
		.collect()
}

/// The content address a record's `b3` names.
fn hex(bytes: &[u8]) -> String { blake3::hash(bytes).to_hex().to_string() }

#[test]
fn a_takeout_landed_at_the_real_door_files_its_album_a_told_date_and_joins_by_hash() {
	let box_ = Spawn::new("takeout", "shape").start();
	let cookie = node::super_cookie(&box_);

	// A Google export in miniature: the scaffold, the album, and two photos
	// with known bytes — one with the sidecar that dates it, one without.
	let scratch = TmpDir::new("takeout", "library");
	let library = scratch.join("library");
	let album = library.join("Takeout/Google Photos/Beach 2019");
	fs::create_dir_all(&album).expect("the export's album");
	let dated = b"IMG_0001: the bytes a sidecar dates".to_vec();
	let undated = b"IMG_0002: bytes nobody dated".to_vec();
	fs::write(album.join("IMG_0001.jpg"), &dated).expect("the dated photo");
	fs::write(
		album.join("IMG_0001.jpg.json"),
		format!(r#"{{"photoTakenTime":{{"timestamp":"{TAKEN}"}}}}"#),
	)
	.expect("its sidecar");
	fs::write(album.join("IMG_0002.jpg"), &undated).expect("the undated photo");

	// What `dacru login` leaves behind: the front door, and auth's session.
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);

	// The carry, in this process — the library was shaped for this, and the
	// shape needs no killable child to prove itself.
	assert_eq!(
		dacru::takeout::run(&data, &library),
		0,
		"the first takeout lands clean"
	);

	// Read the records back over the real front door. Everything the plan
	// decided — name, album, date — has to be on the record the door holds.
	let landed = facts_mine(&box_, &cookie);
	assert_eq!(landed.len(), 2, "one record per photo: {landed:#?}");

	let one = named(&landed, "IMG_0001.jpg");
	assert_eq!(
		one["name"], "IMG_0001.jpg",
		"the name it crossed under: {one}"
	);
	assert_eq!(
		one["b3"].as_str(),
		Some(hex(&dated).as_str()),
		"the record names its bytes: {one}"
	);
	assert_eq!(
		one["counted"], true,
		"a Takeout belongs in the gallery: {one}"
	);
	assert_eq!(
		one["arrival"]["how"], "drop",
		"one folder drop, not an ingest: {one}"
	);
	assert_eq!(
		one["arrival"]["path"], ALBUM,
		"the album is the folder it sat in, scaffold shaved: {one}"
	);
	assert!(
		one["arrival"]["batch"]
			.as_str()
			.is_some_and(|b| b.starts_with("takeout_")),
		"one import is one run — the batch the librarian groups by: {one}"
	);
	assert_eq!(
		one["taken"]["ts"].as_i64(),
		Some(TAKEN),
		"the sidecar's date landed on the record: {one}"
	);
	assert_eq!(
		one["taken"]["confidence"], "told",
		"and on the hand-set rung nothing below can overwrite: {one}"
	);

	let two = named(&landed, "IMG_0002.jpg");
	assert_eq!(
		two["b3"].as_str(),
		Some(hex(&undated).as_str()),
		"the undated photo is its own record: {two}"
	);
	assert_eq!(two["arrival"]["path"], ALBUM, "in the same album: {two}");
	assert!(
		two["taken"].is_null(),
		"no sidecar means undated — never mtime, never now: {two}"
	);

	let first_ids: Vec<&str> = landed
		.iter()
		.map(|r| r["id"].as_str().expect("a record id"))
		.collect();
	let one_id = one["id"].as_str().expect("the dated photo's id").to_owned();

	// A run that remembers nothing — a fresh data dir, so no manifest can
	// skip the wire. The same bytes go out again; the drop door's `by_hash`
	// is what must answer, with the record it already had.
	let data2 = scratch.join("dacru2");
	sign_in(&data2, &box_, &cookie);
	assert_eq!(
		dacru::takeout::run(&data2, &library),
		0,
		"the second takeout lands clean"
	);

	let again = facts_mine(&box_, &cookie);
	let again_ids: Vec<&str> = again
		.iter()
		.map(|r| r["id"].as_str().expect("a record id"))
		.collect();
	assert_eq!(
		again_ids, first_ids,
		"the second run joined by hash: the same records, no copies"
	);
	assert_eq!(again.len(), 2, "still one record per blob: {again:#?}");

	// …and the join was the wire's, not a skip: the fresh manifest never
	// saw the first run, so the id on the re-posted photo's line could only
	// be the door's `by_hash` answer — the record it already had.
	let lines = manifest(&data2);
	let kept = lines
		.iter()
		.find(|l| l["path"] == "Takeout/Google Photos/Beach 2019/IMG_0001.jpg")
		.unwrap_or_else(|| panic!("the re-posted photo's manifest line: {lines:#?}"));
	assert_eq!(
		kept["id"].as_str(),
		Some(one_id.as_str()),
		"the drop door answered with the record these bytes already had"
	);
}
