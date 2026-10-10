//! **The fresh blind hunt over the reshaped librarian and its views**
//! (AGENTS.md, "The blind rule"; phase 7's gate asks for it by name).
//!
//! Authored against the contract and nothing else: `docs/kurji.md`,
//! `docs/lanli.md`, `docs/dacru.md`, the ratified view contract, and the
//! `node` harness. No line of `slepau/kurji/src`, `slepau/lanli/src`,
//! `dacru/src` or any existing cell was read while writing this file —
//! *"an author who has read `accept_locked` can only re-derive
//! `accept_locked`."*
//!
//! So every assertion below is what the docs **promise**, in their own
//! words, quoted above the cell that asserts it. A red cell is the
//! deliverable: it is a finding to be judged bug-vs-doc, never something to
//! be talked down by weakening the assertion.
//!
//! The doors under test are kurji's view doors (`/views*`, `/kurji`) at
//! the box's own media port. **Since `docs/lanli_plan.md` §5.3 there is no
//! lanli child beside the box**: the loop that derives and the store the
//! meaning half resolves from are kurji's own, so a cell that needs any
//! meaning boots a box whose derive cadence is wound down and asks kurji's
//! own doors. Nothing here re-execs a librarian.

#![allow(dead_code)]

use std::{
	io::{Read, Write},
	net::TcpStream,
	path::Path,
	time::Duration,
};

use serde_json::{Value, json as j};

use crate::{
	ingest::{dacru_at, put, sign_in},
	lanli::{PNG, magic},
	node::{self, GRANDMA, Node, Spawn, json, poll, request, until},
	tmp::TmpDir,
};

/// How long a view door may take to agree with a write. Everything here is
/// one process on loopback; the slack is for the probe pass that decides a
/// record's `kind`, not for the wire.
const SOON: Duration = Duration::from_secs(20);

/// A real, decodable one-pixel PNG — the same bytes `lanli`'s fixture and
/// `exit_readable`'s gate use. A conversion of this one *could* succeed,
/// which is what makes "zero conversions" a claim about discipline rather
/// than about junk that never decodes.
const PIXEL: &[u8] = &[
	0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
	0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
	0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
	0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
	0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// The same picture, with a different content address: bytes past `IEND`
/// are not part of the image, so this still decodes while deduplicating as
/// its own content. A corpus of identical files is one record, and a cell
/// counting records has to say what it means.
fn pixel(salt: &str) -> Vec<u8> {
	let mut bytes = PIXEL.to_vec();
	bytes.extend(format!("\n{salt}\n").as_bytes());
	bytes
}

/// A PDF as far as any sniffer is concerned — the `kind: document` half of
/// the write-semantics table's "That's a PDF and this view is photos."
fn pdf(salt: &str) -> Vec<u8> { magic(b"%PDF-1.7\n", salt) }

/// A date range a cell can reason about without a clock: one November day.
const DAY_FROM: u64 = 1_700_000_000;
const DAY_TO: u64 = 1_700_086_400;
/// Inside the range.
const INSIDE: u64 = 1_700_040_000;
/// Two days past the far bound — *"a date range's band is real days past
/// either bound (a week, today)"*, so this one is a near-miss.
const TWO_DAYS_OUT: u64 = DAY_TO + 2 * 86_400;
/// Sixty days past it — outside any band anyone would call a band.
const FAR_OUT: u64 = DAY_TO + 60 * 86_400;

// ── the doors, as a suite speaks them ───────────────────────────────────

/// A box with its super signed in.
///
/// The derive cadence is wound down to seconds: since
/// `docs/lanli_plan.md` §5.3 the loop is kurji's own task and a fresh
/// upload is not a nudge, so a record is only in the store once a round has
/// run. Every cell in this suite that asks `/about`, `/correct` or a
/// meaning filter needs that inside [`SOON`]; the cells that don't are no
/// worse off for a cheap sweep.
fn box_with_super(test: &str) -> (Node, String) {
	let box_ = Spawn::new("blind_views", test)
		.env("DERIVE_SECS", "2")
		.start();
	box_.waits_up();
	let cookie = node::super_cookie(&box_);
	(box_, cookie)
}

/// A second member of the same household, with nothing of her own — the
/// account the scoping invariant is measured against.
fn second_member(box_: &Node, admin: &str) -> String {
	node::new_member(box_, admin, GRANDMA.0, GRANDMA.1);
	node::login(box_, GRANDMA.0, GRANDMA.1)
}

fn media_json(
	box_: &Node,
	cookie: &str,
	method: &str,
	path: &str,
	body: Option<&str>,
) -> (u16, Value) {
	let (status, res) = request(box_.ports.kurji, method, path, body, Some(cookie));
	(status, json(&res))
}

fn get(box_: &Node, cookie: &str, path: &str) -> (u16, Value) {
	media_json(box_, cookie, "GET", path, None)
}

/// `POST /kurji` the way the web's uploader does it
/// (`web/common/stores/media.ts`): the bytes raw, the filename in a
/// `Content-Disposition`, a drop's id in `X-Batch`. The harness's own
/// `request` pins `Content-Type: application/json` and carries no extra
/// headers, so this suite writes its own request line for exactly this
/// door and reuses the harness everywhere else.
fn post_media(
	port: u16,
	cookie: &str,
	name: &str,
	bytes: &[u8],
	batch: Option<&str>,
) -> (u16, Value) {
	let mut stream = poll(Duration::from_secs(30), Duration::from_millis(100), || {
		TcpStream::connect(("127.0.0.1", port)).ok()
	})
	.expect("media to be listening");
	stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
	let batch = batch
		.map(|v| format!("X-Batch: {v}\r\n"))
		.unwrap_or_default();
	let head = format!(
		"POST /kurji HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
		 X-Real-IP: 127.0.0.1\r\nCookie: {cookie}\r\n\
		 Content-Disposition: attachment; filename*=UTF-8''{name}\r\n{batch}\
		 Content-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
		bytes.len()
	);
	stream.write_all(head.as_bytes()).unwrap();
	stream.write_all(bytes).unwrap();
	stream.flush().unwrap();
	let mut out = Vec::new();
	stream.read_to_end(&mut out).ok();
	let text = String::from_utf8_lossy(&out).into_owned();
	let status = text
		.split_whitespace()
		.nth(1)
		.and_then(|v| v.parse().ok())
		.unwrap_or(0);
	(status, json(&text))
}

/// One upload, answering the record's id. `POST /kurji` answers the whole
/// record (`ends::media_post`), so its `id` is the id; an answer without
/// one is a shape this suite cannot speak and says so.
fn upload(box_: &Node, cookie: &str, name: &str, bytes: &[u8]) -> String {
	let (status, body) = post_media(box_.ports.kurji, cookie, name, bytes, None);
	assert!(
		(200..300).contains(&status),
		"uploading {name}: {status}\n{body}"
	);
	body["id"]
		.as_str()
		.or_else(|| body.as_str())
		.map(str::to_owned)
		.unwrap_or_else(|| panic!("uploading {name} answered no record id: {body}"))
}

/// One record, whole — kurji's own socket resource `media/{id}`, the read
/// the island does. `GET /kurji/{id}` serves bytes, so this is the only
/// door that answers a record whole, ingested records included.
fn record(rt: &tokio::runtime::Runtime, box_: &Node, cookie: &str, id: &str) -> Value {
	crate::lanli::ask(rt, box_.ports.kurji, cookie, &format!("media/{id}"))
		.unwrap_or_else(|why| panic!("reading the record {id}: {why}"))
}

fn membership(all_of: Value, none_of: Value, folders: Value) -> Value {
	j!({ "all_of": all_of, "any_of": [], "none_of": none_of, "folders": folders })
}

fn blank_membership() -> Value { membership(j!([]), j!([]), j!([])) }

fn flat() -> Value { j!({ "shape": "flat", "name": "given" }) }

/// `POST /kurji/views` — `{name, membership, layout}` (the view contract's
/// own table).
fn make_view(box_: &Node, cookie: &str, name: &str, membership: Value) -> String {
	let body = j!({ "name": name, "membership": membership, "layout": flat() });
	let (status, view) =
		media_json(box_, cookie, "POST", "/views", Some(&body.to_string()));
	assert!(
		(200..300).contains(&status),
		"creating the view {name:?}: {status}\n{view}"
	);
	view["id"]
		.as_str()
		.map(str::to_owned)
		.or_else(|| view.as_str().map(str::to_owned))
		.unwrap_or_else(|| panic!("a created view answers its id, got: {view}"))
}

fn view_of(box_: &Node, cookie: &str, id: &str) -> Value {
	let (status, view) = get(box_, cookie, &format!("/views/{id}"));
	assert!(
		(200..300).contains(&status),
		"reading the view {id}: {status}\n{view}"
	);
	view
}

/// A view's members, as ids — `GET /kurji/views/{id}`'s `members` page.
fn members_of(box_: &Node, cookie: &str, id: &str) -> Vec<String> {
	member_ids(&view_of(box_, cookie, id))
}

fn member_ids(view: &Value) -> Vec<String> {
	view["members"]
		.as_array()
		.map(|rows| {
			rows
				.iter()
				.map(|row| {
					row
						.as_str()
						.map(str::to_owned)
						.or_else(|| row["id"].as_str().map(str::to_owned))
						.unwrap_or_default()
				})
				.collect()
		})
		.unwrap_or_default()
}

/// `POST /kurji/views/{id}/fence {in: [id], out: [id]}` — the two verbs.
fn fence(box_: &Node, cookie: &str, id: &str, body: Value) -> (u16, Value) {
	media_json(
		box_,
		cookie,
		"POST",
		&format!("/views/{id}/fence"),
		Some(&body.to_string()),
	)
}

fn drag_out(box_: &Node, cookie: &str, view: &str, media: &str) -> (u16, Value) {
	fence(box_, cookie, view, j!({ "out": [media] }))
}

fn drop_in(box_: &Node, cookie: &str, view: &str, media: &str) -> (u16, Value) {
	fence(box_, cookie, view, j!({ "in": [media] }))
}

/// Every refusal sentence a fence answer carries, per id.
fn refusals(answer: &Value) -> Vec<String> {
	answer["refused"]
		.as_array()
		.map(|rows| {
			rows
				.iter()
				.map(|row| {
					row["why"]
						.as_str()
						.or_else(|| row.as_str())
						.unwrap_or("")
						.to_owned()
				})
				.collect()
		})
		.unwrap_or_default()
}

fn patch_media(box_: &Node, cookie: &str, id: &str, patch: Value) -> (u16, Value) {
	media_json(
		box_,
		cookie,
		"PATCH",
		&format!("/kurji/{id}"),
		Some(&patch.to_string()),
	)
}

/// The same door, read the way a person actually reads it: the **raw**
/// body, not `json()`'s parse of it. A refusal in the house voice is one
/// bare sentence — `web/common/utils/network.ts`'s `fetchE` renders
/// `${status} ${body}` straight onto the page — and a bare sentence is
/// not JSON, so measuring it through the parser measures the parser.
/// (The fixer's one edit to this file: the cell below asked for a
/// sentence and got one, but through `media_json`, which turns every
/// non-JSON body into `null`. The promise it asserts is unchanged.)
fn patch_media_raw(box_: &Node, cookie: &str, id: &str, patch: Value) -> (u16, String) {
	let (status, raw) = request(
		box_.ports.kurji,
		"PATCH",
		&format!("/kurji/{id}"),
		Some(&patch.to_string()),
		Some(cookie),
	);
	let body = raw
		.split_once("\r\n\r\n")
		.map(|(_, b)| b)
		.unwrap_or_default()
		.to_owned();
	(status, body)
}

/// The one thing every refusal in the write-semantics table has to be: a
/// sentence a person can act on, never a machine word. *"A refusal names
/// the door that works, never 'unsupported filter'"* (`docs/kurji.md`).
fn is_a_sentence_a_person_can_act_on(why: &str) -> bool {
	let lower = why.to_ascii_lowercase();
	!why.trim().is_empty()
		&& why.trim().len() >= 12
		&& why.chars().any(|c| c == '.' || c == '?' || c == '!')
		&& !lower.contains("unsupported")
		&& !lower.contains("not supported")
		&& !lower.contains("filter::")
		&& !lower.contains("einval")
		&& !lower.contains("eperm")
		&& !lower.contains("unimplemented")
		&& !lower.contains("todo")
}

// ── scoping — every answer is the asker's own ───────────────────────────

/// `docs/kurji.md`, the view contract: *"`owner: UserId` — views are one
/// person's; the scoping invariant holds"*, and `docs/lanli.md`, §The
/// shape: *"every answer is scoped at query time to what the asker's own
/// token can read."*
#[test]
fn a_second_member_sees_none_of_the_firsts_views() {
	let (box_, admin) = box_with_super("scope_list");
	let hers = second_member(&box_, &admin);

	let id = make_view(&box_, &admin, "wedding", blank_membership());

	let (status, list) = get(&box_, &hers, "/views");
	assert!(
		(200..300).contains(&status),
		"a member may ask for her own views: {status}\n{list}"
	);
	let text = list.to_string();
	assert!(
		!text.contains(&id) && !text.contains("wedding"),
		"a second member's view list carries the first's view:\n{list}"
	);

	let (status, view) = get(&box_, &hers, &format!("/views/{id}"));
	assert!(
		!(200..300).contains(&status),
		"a second member read the first's view straight off its id: \
		 {status}\n{view}"
	);
}

/// The same invariant, on the writing half — a view is *one person's*, so
/// nobody else may rename it, fence it or delete it
/// (the view contract's record: `owner: UserId`).
#[test]
fn a_second_member_can_neither_edit_nor_fence_nor_delete_the_firsts_view() {
	let (box_, admin) = box_with_super("scope_write");
	let hers = second_member(&box_, &admin);
	let picture = upload(&box_, &admin, "mine.png", PIXEL);
	let id = make_view(&box_, &admin, "wedding", blank_membership());

	let (patched, body) = media_json(
		&box_,
		&hers,
		"PATCH",
		&format!("/views/{id}"),
		Some(&j!({ "name": "hers" }).to_string()),
	);
	assert!(
		!(200..300).contains(&patched),
		"a second member renamed the first's view: {patched}\n{body}"
	);

	let (fenced, body) = drag_out(&box_, &hers, &id, &picture);
	assert!(
		!(200..300).contains(&fenced),
		"a second member fenced the first's view: {fenced}\n{body}"
	);

	let (deleted, body) = media_json(&box_, &hers, "DELETE", &format!("/views/{id}"), None);
	assert!(
		!(200..300).contains(&deleted),
		"a second member deleted the first's view: {deleted}\n{body}"
	);

	let mine = view_of(&box_, &admin, &id);
	assert_eq!(
		mine["name"].as_str(),
		Some("wedding"),
		"the first's view survived none of that:\n{mine}"
	);
	assert!(
		members_of(&box_, &admin, &id).contains(&picture),
		"the second member's drag-out took effect anyway:\n{mine}"
	);
}

/// The view contract, §The starter set: a person's first ask answers
/// exactly three views — the room's own `library` (`root: true`, the one
/// view a delete will not take) and the two worked examples, `added` and
/// `recent` — and no view carries a mark of "worked example": `root` is
/// the only thing special a view can be. Nothing upgrades anything: a
/// second ask answers the same three, and each of them is deletable
/// except the home view.
#[test]
fn asking_for_views_the_first_time_mints_the_starter_set() {
	let (box_, admin) = box_with_super("starters");

	let (status, list) = get(&box_, &admin, "/views");
	assert!(
		(200..300).contains(&status),
		"the view list is a door: {status}\n{list}"
	);
	let views = list.as_array().cloned().unwrap_or_default();
	assert_eq!(
		views.len(),
		3,
		"the library and the two worked examples, and nothing else:\n{list}"
	);
	assert!(
		views.iter().all(|v| v.get("starter").is_none()),
		"a view is a view: nothing marks a worked example on the wire:\n{list}"
	);
	for name in ["library", "added", "recent"] {
		assert_eq!(
			views
				.iter()
				.filter(|v| v["name"].as_str() == Some(name))
				.count(),
			1,
			"docs/kurji.md names `{name}` in the starter set:\n{list}"
		);
	}
	assert!(
		!views.iter().any(|v| v["name"].as_str() == Some("timeline")),
		"the retired starter is never minted for a fresh box:\n{list}"
	);
	let home: Vec<&Value> = views.iter().filter(|v| v["root"] == j!(true)).collect();
	assert_eq!(
		home.len(),
		1,
		"exactly one home view, and it rides the wire:\n{list}"
	);
	assert_eq!(home[0]["name"].as_str(), Some("library"));

	// Once: the second ask answers the same three views, no more.
	let (status, again) = get(&box_, &admin, "/views");
	assert!((200..300).contains(&status), "the list is a door: {status}");
	let again = again.as_array().cloned().unwrap_or_default();
	assert_eq!(again.len(), 3, "asking again mints nothing:\n{again:?}");
	for v in &views {
		assert!(
			again.iter().any(|a| a["id"] == v["id"]),
			"the same view set, whole:\n{again:?}"
		);
	}

	// "Delete them and nothing breaks" — a worked example deletes like any
	// other view.
	let first = views
		.iter()
		.find(|v| v["name"].as_str() == Some("added"))
		.expect("the added view")["id"]
		.as_str()
		.expect("a view has an id");
	let (status, body) =
		media_json(&box_, &admin, "DELETE", &format!("/views/{first}"), None);
	assert!(
		(200..300).contains(&status),
		"a worked example deletes like any other view: {status}\n{body}"
	);

	// The library is the one view that stays, and the refusal says so:
	// a `409`, never a `404` about a view this same suite can list.
	let home_id = home[0]["id"].as_str().expect("the library has an id");
	let (status, body) =
		media_json(&box_, &admin, "DELETE", &format!("/views/{home_id}"), None);
	assert_eq!(
		status, 409,
		"the library's delete is a conflict, not a missing view: {body}"
	);
	let (status, after) = get(&box_, &admin, &format!("/views/{home_id}"));
	assert!(
		(200..300).contains(&status),
		"and the refused delete left it there: {status}\n{after}"
	);
}

// ── membership — vacuous only when nothing has been said ────────────────

/// `docs/kurji.md`, Views: *"an entirely blank membership (no groups, no
/// folders …) means **everything**; the moment anything is set, the filter
/// groups stop being vacuously true and answer only what they actually
/// say."*
#[test]
fn a_blank_membership_means_everything_and_one_filter_stops_being_vacuous() {
	let (box_, admin) = box_with_super("blank_membership");
	let picture = upload(&box_, &admin, "one.png", PIXEL);
	let paper = upload(&box_, &admin, "two.pdf", &pdf("two"));

	let everything = make_view(&box_, &admin, "everything", blank_membership());
	assert!(
		until(SOON, || {
			let ids = members_of(&box_, &admin, &everything);
			ids.contains(&picture) && ids.contains(&paper)
		}),
		"a blank membership means everything, and this one is missing one of \
		 the two:\n{:?}",
		view_of(&box_, &admin, &everything)
	);

	let papers = make_view(
		&box_,
		&admin,
		"papers",
		membership(
			j!([{ "type": "kind", "value": "document" }]),
			j!([]),
			j!([]),
		),
	);
	assert!(
		until(SOON, || {
			let ids = members_of(&box_, &admin, &papers);
			ids == vec![paper.clone()]
		}),
		"a view that says `kind: document` answered something else:\n{:?}",
		view_of(&box_, &admin, &papers)
	);
	let view = view_of(&box_, &admin, &papers);
	assert_eq!(
		view["count"].as_u64(),
		Some(1),
		"a view media can resolve alone still counted wrong:\n{view}"
	);
}

// ── the fence ───────────────────────────────────────────────────────────

/// `docs/kurji.md`, The fence: *"**a drag-out always works** — every kind's
/// negative told is legal, for every member, always, because a view the
/// user can't take something out of is a view that lies"*, and the view
/// contract: *"`out` is view-owned and survives a re-sweep by
/// construction."*
#[test]
fn a_drag_out_always_works_for_every_filter_kind_and_survives_a_re_read() {
	let (box_, admin) = box_with_super("drag_out");
	let picture = upload(&box_, &admin, "one.png", PIXEL);
	upload(&box_, &admin, "two.png", &magic(PNG, "two"));
	patch_media(&box_, &admin, &picture, j!({ "taken": { "ts": INSIDE } }));

	let views = [
		("everything", blank_membership()),
		(
			"photos",
			membership(j!([{ "type": "kind", "value": "image" }]), j!([]), j!([])),
		),
		(
			"that day",
			membership(
				j!([{ "type": "date_range", "value": { "from": DAY_FROM, "to": DAY_TO } }]),
				j!([]),
				j!([]),
			),
		),
		(
			"by hand",
			membership(j!([{ "type": "arrival", "value": "drop" }]), j!([]), j!([])),
		),
	];

	for (name, shape) in views {
		let id = make_view(&box_, &admin, name, shape);
		assert!(
			until(SOON, || members_of(&box_, &admin, &id).contains(&picture)),
			"{name}: the picture never joined, so the drag-out proves nothing:\n{:?}",
			view_of(&box_, &admin, &id)
		);

		let (status, answer) = drag_out(&box_, &admin, &id, &picture);
		assert!(
			(200..300).contains(&status),
			"{name}: a drag-out must always work, and this one answered \
			 {status}:\n{answer}"
		);
		assert!(
			!members_of(&box_, &admin, &id).contains(&picture),
			"{name}: the dragged-out picture is still a member:\n{:?}",
			view_of(&box_, &admin, &id)
		);

		// The re-sweep: a fresh upload re-resolves the membership underneath
		// the view. The exception has to outlive it.
		upload(
			&box_,
			&admin,
			&format!("after_{name}.png"),
			&magic(PNG, name),
		);
		assert!(
			!until(Duration::from_secs(3), || members_of(&box_, &admin, &id)
				.contains(&picture)),
			"{name}: the drag-out did not survive a re-sweep:\n{:?}",
			view_of(&box_, &admin, &id)
		);
	}
}

/// `docs/kurji.md`'s write-semantics table — *kind*: "**not** invertible —
/// a drop can't change what a file is … refuse plainly"; *arrival*:
/// "**not** invertible — provenance is a fact kurji keeps"; and the view
/// contract: *"the drop **refuses with one sentence that names the door
/// that works**, and nothing is written."*
#[test]
fn a_drop_a_told_cannot_make_true_refuses_with_a_sentence_and_writes_nothing() {
	let (box_, admin) = box_with_super("drop_refusals");
	let paper = upload(&box_, &admin, "lease.pdf", &pdf("lease"));

	let photos = make_view(
		&box_,
		&admin,
		"photos",
		membership(j!([{ "type": "kind", "value": "image" }]), j!([]), j!([])),
	);
	let ingested = make_view(
		&box_,
		&admin,
		"ingested",
		membership(
			j!([{ "type": "arrival", "value": "ingest" }]),
			j!([]),
			j!([]),
		),
	);

	for (what, view) in [("kind", &photos), ("arrival", &ingested)] {
		let (status, answer) = drop_in(&box_, &admin, view, &paper);
		assert!(
			(200..300).contains(&status),
			"{what}: a refusal is one entry in `refused`, not a thrown \
			 error — got {status}:\n{answer}"
		);
		let why = refusals(&answer);
		assert_eq!(
			why.len(),
			1,
			"{what}: a drop that can't be made true refuses, one sentence \
			 per id:\n{answer}"
		);
		assert!(
			is_a_sentence_a_person_can_act_on(&why[0]),
			"{what}: the refusal is not a sentence a person can act on: \
			 {:?}",
			why[0]
		);
		assert!(
			!members_of(&box_, &admin, view).contains(&paper),
			"{what}: the refused drop got in anyway:\n{:?}",
			view_of(&box_, &admin, view)
		);
		let after = view_of(&box_, &admin, view);
		let fence_in = after["fence"]["in"].to_string();
		assert!(
			after["fence"]["in"].is_array() && !fence_in.contains(&paper),
			"{what}: nothing may be written by a refusal, and the fence took \
			 it:\n{after}"
		);
	}
}

/// `docs/kurji.md`'s write-semantics table — *date range*: "only via a real
/// date — EXIF, or the person typing one … refuse with the field: *I don't
/// know when this is from. Give it a date and it lands.*" Both halves: the
/// refusal, and that a real date does land it.
#[test]
fn an_undated_drop_into_a_date_range_view_refuses_and_a_real_date_lands_it() {
	let (box_, admin) = box_with_super("undated_drop");
	let picture = upload(&box_, &admin, "undated.png", PIXEL);
	let day = make_view(
		&box_,
		&admin,
		"that day",
		membership(
			j!([{ "type": "date_range", "value": { "from": DAY_FROM, "to": DAY_TO } }]),
			j!([]),
			j!([]),
		),
	);

	let (status, answer) = drop_in(&box_, &admin, &day, &picture);
	assert!(
		(200..300).contains(&status),
		"a refusal rides a 200 with a sentence: {status}\n{answer}"
	);
	let why = refusals(&answer);
	assert_eq!(
		why.len(),
		1,
		"an undated drop into a date range refuses:\n{answer}"
	);
	assert!(
		is_a_sentence_a_person_can_act_on(&why[0]),
		"the refusal is not a sentence a person can act on: {:?}",
		why[0]
	);
	assert!(
		why[0].to_ascii_lowercase().contains("date"),
		"the refusal must name the field that would work — a date: {:?}",
		why[0]
	);
	assert!(
		!members_of(&box_, &admin, &day).contains(&picture),
		"the undated picture joined the dated view anyway"
	);

	// "Give it a date and it lands" — the person's own PATCH, and the
	// membership is true without any fence at all.
	let (status, body) =
		patch_media(&box_, &admin, &picture, j!({ "taken": { "ts": INSIDE } }));
	assert!(
		(200..300).contains(&status),
		"the person dates their own picture: {status}\n{body}"
	);
	assert!(
		until(SOON, || members_of(&box_, &admin, &day).contains(&picture)),
		"a real date did not land the picture in the range it falls in:\n{:?}",
		view_of(&box_, &admin, &day)
	);
}

// ── honesty ─────────────────────────────────────────────────────────────

/// `docs/kurji.md`'s door table: `GET` one answers the view + `count`
/// (**`null`, never 0, when a meaning filter can't resolve**); and the view
/// contract's "What must not happen": *"A view that cannot resolve its
/// meaning half says so … it never renders a plausible subset silently."*
///
/// **Re-anchored 2026-10 (`docs/lanli_plan.md` §5.2/§5.3), and not
/// weakened.** The old premise — "a box with no librarian answering" — is
/// gone: meaning is answered from the box's own store, so a clause the box
/// *can* read always resolves, if only to nothing (`count: 0`, which is
/// honest, and is what the old cell actually got on the stage-2 tree: it
/// was red before this rewrite). What the doc's `null` is really about is a
/// clause this build **cannot read at all** — a newer box's `type`,
/// `Filter::Unknown`, which [`Filter::unreadable`] says out loud and
/// `DB::resolve_membership` checks before a single record is looked at.
/// Every assertion is the same one; only the clause that triggers it
/// changed.
#[test]
fn a_view_whose_meaning_half_cannot_resolve_counts_null_and_never_a_subset() {
	let (box_, admin) = box_with_super("honest_absent");
	let one = upload(&box_, &admin, "one.png", PIXEL);
	let two = upload(&box_, &admin, "two.png", &magic(PNG, "two"));

	// A clause from a box this one can't read: `Filter::Unknown`, the first
	// thing `unreadable()` names. Nothing here is a lanli that is missing.
	let newer = || j!([{ "type": "hologram", "value": 7 }]);
	let labelled = make_view(&box_, &admin, "wedding", membership(newer(), j!([]), j!([])));
	let view = view_of(&box_, &admin, &labelled);
	assert!(
		view["count"].is_null(),
		"a meaning filter nobody can resolve must count `null`, never a \
		 number:\n{view}"
	);
	assert!(
		member_ids(&view).is_empty(),
		"a view that can't resolve its meaning half listed members \
		 anyway:\n{view}"
	);

	// Half local, half meaning: the local half must not be served as if it
	// were the answer.
	let mixed = make_view(
		&box_,
		&admin,
		"wedding photos",
		membership(
			j!([
				{ "type": "kind", "value": "image" },
				{ "type": "hologram", "value": 7 },
			]),
			j!([]),
			j!([]),
		),
	);
	let view = view_of(&box_, &admin, &mixed);
	assert!(
		view["count"].is_null(),
		"half a view is not a count:\n{view}"
	);
	let ids = member_ids(&view);
	assert!(
		!ids.contains(&one) && !ids.contains(&two),
		"the plausible subset — every image, as if the label had said yes — \
		 was served as the view's members:\n{view}"
	);
}

/// `docs/kurji.md`, Honesty: `GET /kurji/views/{id}/edge` answers
/// `{in, close, near}`; *"Kind, arrival and batch carry no band at all"*,
/// while *"a date range's band is real days past either bound (a week,
/// today)"*.
#[test]
fn the_edge_carries_no_band_for_a_kind_view_and_real_days_for_a_date_range() {
	let (box_, admin) = box_with_super("edge");
	let inside = upload(&box_, &admin, "inside.png", PIXEL);
	let two_days = upload(&box_, &admin, "two_days.png", &magic(PNG, "two"));
	let far = upload(&box_, &admin, "far.png", &magic(PNG, "far"));
	patch_media(&box_, &admin, &inside, j!({ "taken": { "ts": INSIDE } }));
	patch_media(
		&box_,
		&admin,
		&two_days,
		j!({ "taken": { "ts": TWO_DAYS_OUT } }),
	);
	patch_media(&box_, &admin, &far, j!({ "taken": { "ts": FAR_OUT } }));

	let photos = make_view(
		&box_,
		&admin,
		"photos",
		membership(j!([{ "type": "kind", "value": "image" }]), j!([]), j!([])),
	);
	let (status, edge) = get(&box_, &admin, &format!("/views/{photos}/edge"));
	assert!(
		(200..300).contains(&status),
		"the honesty line is a door: {status}\n{edge}"
	);
	assert!(
		edge["in"].is_number(),
		"the edge says how many are in:\n{edge}"
	);
	assert_eq!(
		edge["close"].as_u64(),
		Some(0),
		"'almost a photo' isn't a thing — a kind view carries no band:\n{edge}"
	);
	assert!(
		edge["near"]
			.as_array()
			.map(|v| v.is_empty())
			.unwrap_or(true),
		"a kind view named near-misses:\n{edge}"
	);

	let day = make_view(
		&box_,
		&admin,
		"that day",
		membership(
			j!([{ "type": "date_range", "value": { "from": DAY_FROM, "to": DAY_TO } }]),
			j!([]),
			j!([]),
		),
	);
	assert!(
		until(SOON, || members_of(&box_, &admin, &day).contains(&inside)),
		"the dated picture never joined its own range"
	);
	let (status, edge) = get(&box_, &admin, &format!("/views/{day}/edge"));
	assert!(
		(200..300).contains(&status),
		"the honesty line is a door: {status}\n{edge}"
	);
	let near: Vec<String> = edge["near"]
		.as_array()
		.map(|v| {
			v.iter()
				.filter_map(|row| {
					row
						.as_str()
						.map(str::to_owned)
						.or_else(|| row["id"].as_str().map(str::to_owned))
				})
				.collect()
		})
		.unwrap_or_default();
	assert!(
		near.contains(&two_days),
		"two days past the bound is inside a week — it should look close:\n{edge}"
	);
	assert!(
		!near.contains(&far),
		"sixty days past the bound is a different trip, not a near-miss:\n{edge}"
	);
	assert!(
		!members_of(&box_, &admin, &day).contains(&two_days),
		"a near-miss is not a member — the view would be lying about its \
		 own filter"
	);
	assert_eq!(
		edge["close"].as_u64(),
		Some(near.len() as u64),
		"`close` is the count of `near`:\n{edge}"
	);
}

// ── the corpus widens, and stays honest about what it owns ──────────────

/// `docs/anchor.md`, Tiers: *"`shared` is unreachable on `kept` —
/// type-level, not convention"*, and `docs/kurji.md`: *"Curation is a bit
/// flip"* — the attic is unpublishable **until a hand puts it out**.
#[test]
fn the_attic_stays_unpublishable_until_a_hand_puts_it_out() {
	let (box_, admin) = box_with_super("attic_wall");
	let rt = tokio::runtime::Runtime::new().unwrap();
	let id = one_ingested_paper(&box_, &admin, &rt, "attic_wall");

	let (status, body) = patch_media(&box_, &admin, &id, j!({ "shared": true }));
	let after = record(&rt, &box_, &admin, &id);
	assert_ne!(
		after["shared"],
		j!(true),
		"an ingested record went public without a hand putting it out \
		 ({status}):\n{body}\n{after}"
	);

	// The hand: the counter's own word. Then, and only then, sharing works.
	let (status, body) = patch_media(&box_, &admin, &id, j!({ "counted": true }));
	assert!(
		(200..300).contains(&status),
		"a person may put their own thing on the counter: {status}\n{body}"
	);
	let (status, body) = patch_media(&box_, &admin, &id, j!({ "shared": true }));
	assert!(
		(200..300).contains(&status),
		"once a hand put it out, sharing is a bit flip: {status}\n{body}"
	);
	let after = record(&rt, &box_, &admin, &id);
	assert_eq!(
		after["shared"],
		j!(true),
		"the promotion did not make sharing possible:\n{after}"
	);
}

/// AGENTS.md, §"User-facing strings": *"A refusal is one sentence that says
/// what to do instead — never a stack of jargon"* — and the wall above is a
/// refusal, not a fault. A 5xx says *we broke*; the household is owed *no,
/// and here is the verb that works* (`docs/kurji.md`: "Curation is a bit
/// flip").
#[test]
fn the_attic_wall_refuses_like_a_refusal_and_not_like_a_crash() {
	let (box_, admin) = box_with_super("attic_refusal");
	let rt = tokio::runtime::Runtime::new().unwrap();
	let id = one_ingested_paper(&box_, &admin, &rt, "attic_refusal");

	let (status, body) = patch_media_raw(&box_, &admin, &id, j!({ "shared": true }));
	assert!(
		(400..500).contains(&status),
		"sharing something off the counter is a refusal the person can act \
		 on, not a server fault — got {status}:\n{body}"
	);
	assert!(
		is_a_sentence_a_person_can_act_on(&body),
		"the refusal carries no sentence at all: {status}\n{body}"
	);
}

/// One ingested (attic) record: a whole-home `dacru ingest` of one paper,
/// found through a view because the counter's own listing deliberately
/// never sees the attic.
fn one_ingested_paper(
	box_: &Node,
	admin: &str,
	rt: &tokio::runtime::Runtime,
	test: &str,
) -> String {
	let home = TmpDir::new("blind_views_home", test);
	let data = TmpDir::new("blind_views_data", test);
	put(&home, "papers/lease.pdf", &pdf("lease"));
	sign_in(&data, box_, admin);
	let (ok, said) = dacru_at(&data, &home).wait_out();
	assert!(ok, "the ingest should have run:\n{said}");

	let all = make_view(box_, admin, "all", blank_membership());
	poll(SOON, Duration::from_millis(250), || {
		members_of(box_, admin, &all).into_iter().find(|id| {
			let row = record(rt, box_, admin, id);
			row["meta"]["type"].as_str() == Some("application/pdf")
				&& row["arrival"]["how"].as_str() == Some("ingest")
		})
	})
	.unwrap_or_else(|| {
		panic!(
			"the ingested paper never reached a view over everything kurji \
			 keeps:\n{:?}",
			view_of(box_, admin, &all)
		)
	})
}

/// `docs/kurji.md`, seam 1's gate: *"a whole-home ingest leaves the gallery
/// view identical and mints zero thumbs until a view or mount asks"* —
/// conversions follow **visibility**, never arrival.
#[test]
fn a_whole_home_ingest_mints_zero_conversions_and_leaves_the_gallery_alone() {
	let (box_, admin) = box_with_super("ingest_costs_nothing");
	let dropped = upload(&box_, &admin, "by_hand.png", PIXEL);

	// `added` — the question that reproduces the old curated wing exactly
	// (`docs/kurji.md`, "The tier's two jobs"); the starter of that name
	// carries it too.
	let gallery = make_view(
		&box_,
		&admin,
		"added",
		membership(j!([{ "type": "arrival", "value": "drop" }]), j!([]), j!([])),
	);
	assert!(
		until(SOON, || members_of(&box_, &admin, &gallery)
			.contains(&dropped)),
		"the hand-added picture belongs to the gallery view"
	);

	// The drop is its own demand signal (`docs/kurji.md`, seam 1's
	// amendment: "a drop is its own demand signal"): `media_post` queues
	// the record's own policy rungs on the conversion service, in the
	// background. So the baseline below has to wait for that work first —
	// otherwise the artifact the drop's own arrival minted lands inside the
	// window below and the ingest is blamed for it. `tasks` is the box's
	// own count of queued-but-not-landed conversions — the number the
	// room's cells watch to know a tile is warm.
	let rt = tokio::runtime::Runtime::new().unwrap();
	assert!(
		until(SOON, || pending(&rt, &box_, &admin) == Some(0)),
		"the drop's own conversions never landed: {:?}",
		pending(&rt, &box_, &admin)
	);

	// What the cache holds *before* the ingest. Anything the drop above
	// earned by being rendered is legitimate — the gate is about what
	// arrival alone costs.
	let before = cache_of(&box_);

	let home = TmpDir::new("blind_views_home", "ingest_costs_nothing");
	let data = TmpDir::new("blind_views_data", "ingest_costs_nothing");
	for n in 0..6 {
		put(
			&home,
			&format!("photos/pic_{n}.png"),
			&pixel(&format!("pic {n}")),
		);
	}
	sign_in(&data, &box_, &admin);
	let (ok, said) = dacru_at(&data, &home).wait_out();
	assert!(ok, "the ingest should have run:\n{said}");

	// Nothing here has asked a view or faulted a mount, so nothing may be
	// built. Watched for a beat, because a pre-warm would be a background
	// task, not a synchronous one.
	assert!(
		!until(Duration::from_secs(4), || cache_of(&box_) != before),
		"a whole-home ingest minted conversions nobody asked for: {:?}",
		cache_of(&box_)
			.into_iter()
			.filter(|v| !before.contains(v))
			.collect::<Vec<_>>()
	);

	// …and the ingest really did land, so the silence above means
	// discipline rather than an empty box.
	let all = make_view(&box_, &admin, "all", blank_membership());
	assert!(
		until(SOON, || view_of(&box_, &admin, &all)["count"].as_u64()
			>= Some(7)),
		"the ingest should have widened the corpus:\n{:?}",
		view_of(&box_, &admin, &all)
	);

	assert_eq!(
		members_of(&box_, &admin, &gallery),
		vec![dropped.clone()],
		"a whole-home ingest changed the gallery view:\n{:?}",
		view_of(&box_, &admin, &gallery)
	);
}

/// How many conversions the box has queued but not yet landed — kurji's
/// `tasks` socket resource (`kurji/src/socket.rs`'s dispatcher), the same
/// count the room's own cells watch to know a tile is warm. `None` when
/// the box doesn't answer at all, so a caller has to say so rather than
/// read silence as "done".
fn pending(rt: &tokio::runtime::Runtime, box_: &Node, cookie: &str) -> Option<u64> {
	crate::lanli::ask(rt, box_.ports.kurji, cookie, "tasks")
		.ok()
		.and_then(|v| v.as_u64())
}

/// Everything under the box's conversion cache, sorted.
fn cache_of(box_: &Node) -> Vec<String> {
	let mut cached = Vec::new();
	node::visit(&box_.file("cache/kurji"), &mut |path: &Path| {
		cached.push(path.to_string_lossy().into_owned())
	});
	cached.sort();
	cached
}

// ── the meaning half, answered by the box itself ────────────────────────

/// A box that can answer meaning — the shape the view contract describes:
/// *"media then intersects/unions per the group … meaning filters are
/// resolved"*, and since `docs/lanli_plan.md` §5.2/§5.3 the box (kurji)
/// resolves them **in-process**, out of the store its own derive loop fills
/// — no hop, no sibling, no forwarded cookie. The cadence is wound down so
/// the loop has swept a fresh upload inside [`SOON`]; no model is bound,
/// which is the ordinary *no model, no problem*: the look and the judgments
/// idle, and what this suite asks meaning of is what a person **told**
/// (`/correct`, a `label`) or what a filter says outright.
fn box_with_meaning(test: &str) -> (Node, String) { box_with_super(test) }

/// Waits until the box's own store has met `b3` at all.
fn librarian_knows(box_: &Node, cookie: &str, b3: &str) -> bool {
	until(SOON, || {
		let (status, _) = lanli_get(box_, cookie, &format!("/about?b3={b3}"));
		(200..300).contains(&status)
	})
}

fn lanli_get(box_: &Node, cookie: &str, path: &str) -> (u16, Value) {
	let (status, res) = request(
		box_.ports.kurji,
		"GET",
		&format!("/kurji{path}"),
		None,
		Some(cookie),
	);
	(status, json(&res))
}

fn lanli_post(box_: &Node, cookie: &str, path: &str, body: Value) -> (u16, Value) {
	let (status, res) = request(
		box_.ports.kurji,
		"POST",
		&format!("/kurji{path}"),
		Some(&body.to_string()),
		Some(cookie),
	);
	(status, json(&res))
}

/// `docs/lanli.md`, the refusals: *"**Never writes.** Not the tree, not a
/// date, not anyone's dataset: lanli holds zero write capabilities. A
/// correction that changes a fact (a date) is run by the *client as the
/// person* … lanli only remembers the word."* — and §Corrections: *"date
/// and label changes ride back to the caller as `members` to PATCH, never
/// applied here."*
#[test]
fn the_librarian_holds_no_pen_over_a_dated_correction() {
	let (box_, admin) = box_with_super("no_pen");

	let id = upload(&box_, &admin, "scan.png", PIXEL);
	let b3 = blake3::hash(PIXEL).to_hex().to_string();

	// Wait for the box's own store to have met the content at all.
	assert!(
		until(SOON, || {
			let (status, _) = lanli_get(&box_, &admin, &format!("/about?b3={b3}"));
			(200..300).contains(&status)
		}),
		"the box never met the upload"
	);

	let (status, answer) = lanli_post(
		&box_,
		&admin,
		"/correct",
		j!({ "b3s": [b3], "text": "summer 1999 at the lake" }),
	);
	assert!(
		(200..300).contains(&status),
		"a correction is a door a person may use: {status}\n{answer}"
	);
	assert!(
		answer["members"].is_array(),
		"a correction hands the caller the members to PATCH:\n{answer}"
	);

	// The pen stays with the person: kurji's record must be untouched until
	// *the client* patches it. Read whole off the socket for five seconds,
	// the record must never grow a `taken`.
	let rt = tokio::runtime::Runtime::new().unwrap();
	let dated = poll(Duration::from_secs(5), Duration::from_millis(500), || {
		(!record(&rt, &box_, &admin, &id)["taken"].is_null()).then_some(())
	});
	assert!(
		dated.is_none(),
		"the librarian dated a record itself — it holds no pen"
	);
}

/// The view contract, §Who resolves what: *"Meaning filters (label, person,
/// event, text) are **resolved by lanli** … and come back as a set of ids
/// scoped to the asker. media then intersects/unions per the group and
/// applies the fence."* With the loop deriving and the store in the box, a
/// view over words a person actually said must resolve — a `count: null` is
/// the honest answer only while nobody can answer at all.
#[test]
fn a_view_with_a_meaning_filter_resolves_when_the_librarian_is_up() {
	let (box_, admin) = box_with_meaning("meaning_up");

	let id = upload(&box_, &admin, "scan.png", PIXEL);
	let b3 = blake3::hash(PIXEL).to_hex().to_string();
	assert!(
		librarian_knows(&box_, &admin, &b3),
		"the librarian never saw it"
	);

	let (status, told) = lanli_post(
		&box_,
		&admin,
		"/correct",
		j!({ "b3s": [b3], "text": "the lake house lease" }),
	);
	assert!(
		(200..300).contains(&status),
		"telling the librarian: {status}\n{told}"
	);
	// The librarian's own door agrees, so anything media answers below is
	// kurji's half of the deal, not a missing told.
	let (status, resolved) = lanli_post(
		&box_,
		&admin,
		"/resolve",
		j!({ "filters": [{ "text": "lake house" }] }),
	);
	assert!(
		(200..300).contains(&status) && resolved["ids"].to_string().contains(&id),
		"the librarian must resolve what it was just told: {status}\n{resolved}"
	);

	let words = make_view(
		&box_,
		&admin,
		"lake house",
		membership(
			j!([{ "type": "text", "value": "lake house" }]),
			j!([]),
			j!([]),
		),
	);
	assert!(
		until(SOON, || {
			let (status, view) = get(&box_, &admin, &format!("/views/{words}"));
			(200..300).contains(&status) && member_ids(&view).contains(&id)
		}),
		"a view over words the librarian can resolve answered {:?}",
		get(&box_, &admin, &format!("/views/{words}"))
	);
	let (status, edge) = get(&box_, &admin, &format!("/views/{words}/edge"));
	assert!(
		(200..300).contains(&status) && edge["in"].is_number(),
		"the honesty line must be honest, not absent, once it can be: \
		 {status}\n{edge}"
	);
}

/// `docs/kurji.md`'s write-semantics table, first row — *label / tag: a drop
/// in means a told: this wears that label … **always invertible**"*, and the
/// view contract: *"It appends to `fence.in_` **and** writes the told that
/// makes it true."*
#[test]
fn a_label_drop_in_is_always_invertible() {
	let (box_, admin) = box_with_meaning("label_drop");

	let id = upload(&box_, &admin, "scan.png", PIXEL);
	let b3 = blake3::hash(PIXEL).to_hex().to_string();
	assert!(librarian_knows(&box_, &admin, &b3), "the box never met it");

	let wedding = make_view(
		&box_,
		&admin,
		"wedding",
		membership(
			j!([{ "type": "label", "value": "wedding" }]),
			j!([]),
			j!([]),
		),
	);
	let (status, answer) = drop_in(&box_, &admin, &wedding, &id);
	assert!(
		(200..300).contains(&status),
		"the fence is a door: {status}\n{answer}"
	);
	assert!(
		refusals(&answer).is_empty(),
		"a label is always invertible — nothing here may refuse: {:?}",
		refusals(&answer)
	);
	assert!(
		answer["added"].to_string().contains(&id),
		"the drop-in must join the fence at once — the user's hands are \
		 authoritative and instant:\n{answer}"
	);
	assert!(
		until(SOON, || members_of(&box_, &admin, &wedding).contains(&id)),
		"the dropped record is not in its own view:\n{:?}",
		get(&box_, &admin, &format!("/views/{wedding}"))
	);

	// "…and the told is what carries the meaning everywhere else."
	let (status, resolved) = lanli_post(
		&box_,
		&admin,
		"/resolve",
		j!({ "filters": [{ "label": "wedding" }] }),
	);
	assert!(
		(200..300).contains(&status) && resolved["ids"].to_string().contains(&id),
		"a drop-in must write the told that makes the membership true, not \
		 bypass it: {status}\n{resolved}"
	);
}

/// One box and one word said about one picture — the setup the two told
/// cells share. Answers `(b3, told id)`.
fn one_word_said(box_: &Node, admin: &str, _dir: &Path) -> (String, String) {
	upload(box_, admin, "scan.png", PIXEL);
	let b3 = blake3::hash(PIXEL).to_hex().to_string();
	assert!(
		librarian_knows(box_, admin, &b3),
		"the box never met it"
	);
	let (status, told) = lanli_post(
		box_,
		admin,
		"/correct",
		j!({ "b3s": [b3], "text": "the lake house lease" }),
	);
	assert!(
		(200..300).contains(&status),
		"telling the box: {status}\n{told}"
	);
	let id = told["id"]
		.as_str()
		.expect("a told answers its id")
		.to_owned();
	(b3, id)
}

/// `docs/lanli.md`, §Memory: *"**Told** stays the one dataset nobody can
/// re-derive, sealed with the savefile whole; scoped to what you own"* —
/// one table, and the doors are `GET/POST /told` over it. The author's own
/// words have to come back out of it, or nothing can show a person what
/// they said, and nothing can find the id `DELETE /told/{id}` wants.
#[test]
fn the_told_table_answers_the_author_their_own_words() {
	let (box_, admin) = box_with_super("told_table");
	let dir = TmpDir::new("blind_views_lanli", "told_table");
	let (b3, _told_id) = one_word_said(&box_, &admin, &dir);

	let (status, table) = lanli_get(&box_, &admin, "/told");
	assert!(
		(200..300).contains(&status),
		"the told table is a door: {status}\n{table}"
	);
	assert!(
		table.to_string().contains("lake house"),
		"the told table must answer the author their own words.\n\
		 GET /told          -> {table}\n\
		 GET /told?b3=<b3>  -> {:?}",
		lanli_get(&box_, &admin, &format!("/told?b3={b3}"))
	);
}

/// `docs/lanli.md`, §Memory: *"`DELETE /told/{id}` (the author only) takes
/// a word back and the next render forgets it."*
#[test]
fn taking_a_told_back_makes_the_next_render_forget_it() {
	let (box_, admin) = box_with_super("told_delete");
	let dir = TmpDir::new("blind_views_lanli", "told_delete");
	let (_b3, told_id) = one_word_said(&box_, &admin, &dir);

	// It is there to begin with, or the forgetting proves nothing.
	let (_, before) = lanli_post(
		&box_,
		&admin,
		"/resolve",
		j!({ "filters": [{ "text": "lake house" }] }),
	);
	assert!(
		!before["ids"]
			.as_array()
			.map(|v| v.is_empty())
			.unwrap_or(true),
		"the word was never remembered, so forgetting it proves \
		 nothing:\n{before}"
	);

	let (status, gone) = request(
		box_.ports.kurji,
		"DELETE",
		&format!("/kurji/told/{told_id}"),
		None,
		Some(&admin),
	);
	assert!(
		(200..300).contains(&status),
		"the author takes their own word back: {status}\n{gone}"
	);
	let (_, resolved) = lanli_post(
		&box_,
		&admin,
		"/resolve",
		j!({ "filters": [{ "text": "lake house" }] }),
	);
	assert!(
		resolved["ids"]
			.as_array()
			.map(|v| v.is_empty())
			.unwrap_or(true),
		"the next render still remembers a word taken back:\n{resolved}"
	);
}

/// `docs/lanli.md`, §Memory: *"`DELETE /told/{id}` (**the author only**)"* —
/// somebody else's word is not yours to take back.
#[test]
fn a_told_is_only_the_authors_to_take_back() {
	let (box_, admin) = box_with_super("told_author");
	let hers = second_member(&box_, &admin);
	let dir = TmpDir::new("blind_views_lanli", "told_author");
	let (_b3, told_id) = one_word_said(&box_, &admin, &dir);

	let (status, tried) = request(
		box_.ports.kurji,
		"DELETE",
		&format!("/kurji/told/{told_id}"),
		None,
		Some(&hers),
	);
	assert!(
		!(200..300).contains(&status),
		"a second member took back a word she never said: {status}\n{tried}"
	);
	let (_, still) = lanli_post(
		&box_,
		&admin,
		"/resolve",
		j!({ "filters": [{ "text": "lake house" }] }),
	);
	assert!(
		!still["ids"]
			.as_array()
			.map(|v| v.is_empty())
			.unwrap_or(true),
		"the first member's word is gone anyway:\n{still}"
	);
}

/// `docs/lanli.md`, §The shape: *"**The scoping invariant:** the index is
/// built with the read-everything account; every answer is scoped at query
/// time to what the asker's own token can read"*, applied to every door
/// the reshape added (`docs/kurji.md`'s profiles seam and the view
/// contract's `POST /resolve`).
#[test]
fn a_second_member_gets_nothing_of_the_firsts_from_the_librarians_new_doors() {
	let (box_, admin) = box_with_super("lanli_scope");
	let hers = second_member(&box_, &admin);

	upload(&box_, &admin, "his_secret_lease.png", PIXEL);
	let b3 = blake3::hash(PIXEL).to_hex().to_string();
	assert!(
		until(SOON, || {
			let (status, _) = lanli_get(&box_, &admin, &format!("/about?b3={b3}"));
			(200..300).contains(&status)
		}),
		"the box never met the upload"
	);

	// A word of his own, and a word about himself.
	let (status, told) = lanli_post(
		&box_,
		&admin,
		"/correct",
		j!({ "b3s": [b3], "text": "the lake house lease", "label": "finances" }),
	);
	assert!(
		(200..300).contains(&status),
		"the first member tells the box something: {status}\n{told}"
	);
	let (status, profile) =
		lanli_post(&box_, &admin, "/profile", j!({ "text": "I file by year" }));
	assert!(
		(200..300).contains(&status),
		"a person may say something about themselves: {status}\n{profile}"
	);

	// The positive control: the first member *can* see his own word through
	// the door the second member is about to be refused at. Without this the
	// absences below would pass on a box that answers nobody anything.
	let (status, his) = lanli_get(&box_, &admin, &format!("/about?b3={b3}"));
	assert!(
		(200..300).contains(&status) && his.to_string().contains("lease"),
		"the first member must see his own word, or the scoping assertions \
		 below prove nothing: {status}\n{his}"
	);

	for door in [
		"/search?q=lease",
		&format!("/about?b3={b3}"),
		"/arrivals",
		"/devices",
		"/vocabulary",
		"/told",
		"/profile",
	] {
		let (status, body) = lanli_get(&box_, &hers, door);
		let text = body.to_string();
		assert!(
			!text.contains("lease")
				&& !text.contains(&b3)
				&& !text.contains("finances")
				&& !text.contains("I file by year"),
			"{door} handed a second member the first's things ({status}):\n{body}"
		);
	}

	let (status, resolved) = lanli_post(
		&box_,
		&hers,
		"/resolve",
		j!({ "filters": [{ "label": "finances" }] }),
	);
	assert!(
		(200..300).contains(&status),
		"resolve answers everyone, scoped: {status}\n{resolved}"
	);
	assert!(
		resolved["ids"]
			.as_array()
			.map(|v| v.is_empty())
			.unwrap_or(true),
		"resolve handed a second member ids she may not read:\n{resolved}"
	);

	let (status, guesses) = lanli_post(&box_, &hers, "/guesses", j!({ "b3s": [b3] }));
	assert!(
		(200..300).contains(&status),
		"`POST /guesses`: absent is no guess, never an error — got \
		 {status}:\n{guesses}"
	);
	assert!(
		guesses.get(&b3).is_none(),
		"a second member got a guess about content she can't read:\n{guesses}"
	);
}
