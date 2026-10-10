//! **The views, live under `kurji/`** (docs/anchor.md M4 "the mount",
//! docs/kurji.md seam 4): a real kurji view — membership + layout,
//! `docs/kurji.md`'s own unit of organization — rendered kernel-free
//! through `dacru::kurji::KurjiRoom`'s views tier, the way `kurji/`'s own
//! fallback chain reaches it (`dacru/src/fs.rs`: a real record's name
//! wins, then a facet room's, then a view's). The library's derived
//! views (`by-date`, `by-kind`, `docs/lanli.md`'s "the doors keep their
//! names for now") render beside it off `dacru::facets::FacetRooms`, the
//! same split every mount suite uses (the fuser glue above this surface
//! is one `if` per syscall) — and a leaf faulting its bytes in through
//! the shared blob cache off kurji's real blob door.
//!
//! The other half of the gate is the graceful path: **the rooms answer off
//! the box's own store, and there is no lanli process to take them with
//! it.** Since `docs/lanli_plan.md` §5.2/§5.3 the facet rooms are kurji's,
//! answered off the store the loop filled — the loop itself being a kurji
//! task — so a fresh session walks the very same leaves with no error, no
//! model and nothing un-derived, while the hosts room beside it keeps
//! reading the very same attic, and
//! — the honesty rule at the filesystem layer (`docs/kurji.md`,
//! "Honesty") — a kurji view built on kurji's own facts (kind, arrival,
//! date) needs no librarian at all: it renders on, model or no model,
//! because kurji keeps the records and only a meaning filter (label,
//! person, event, text) would ever need a placard.
//!
//! **Rewritten 2026-10 (`docs/lanli_plan.md` §5.3).** There is no lanli
//! child beside the box any more — no `lanli::serve`, no `LANLI_SOCKET`,
//! and no `/lanli/*` route — so the second half no longer kills one: the
//! claim is the literal one, a box with no lanli anywhere renders its
//! rooms. (The name was `the_rooms_render_the_librarys_views_and_outlive_
//! lanli`; nothing outlives what never lived, so it says what it means.)

use std::{
	fs,
	sync::{Arc, Mutex},
	time::Duration,
};

use client::blobs::BlobCache;
use dacru::{
	facets::{FacetRooms, NodeFacets},
	hosts::{HOSTS_ROOT_INO, HostsRoom},
	kurji::KurjiRoom,
};
use serde_json::json;

use crate::{
	ingest::{dacru_at, hostname, put, sign_in},
	lanli::{ask, tiff_with_taken},
	mount_hosts::door_config,
	node::{self, Node, Spawn, poll, request},
	tmp::TmpDir,
};

/// The pipeline's settle bound — ingest, probe pass, a sweep or two.
const SETTLE: Duration = Duration::from_secs(120);

/// Facet rooms over the shared cache, like `mount()` assembles them.
/// The library's wire is the **front door's** URL with [`client::facets::STREAM`]
/// (the way `dacru/src/main.rs` builds it) — the routing decision,
/// exercised where it lives; the constructor is `node::door_config`, which
/// retired the local `lanli_config` copy (docs/dedup_2026-08-30.md 2.17).
fn rooms_at(box_: &Node, cookie: &str, cache: Arc<Mutex<BlobCache>>) -> FacetRooms {
	let wire = NodeFacets::new(
		node::door_config(box_, client::facets::STREAM),
		door_config(box_),
		Some(node::token_of(cookie).into()),
	)
	.expect("a facet wire");
	FacetRooms::new(Box::new(wire), cache)
}

/// A media room over the shared cache, exactly the shape `mount()`
/// assembles: one courier of its own, dialing kurji's real `/kurji/stream`
/// (`door_config`, the same door the flat counter and the views tier both
/// ride). `data` is a scratch dir of its own for the dock's journal/spool
/// — unused by this suite (nothing here drops a file into the counter),
/// kept only because `KurjiRoom::new` needs somewhere to put it.
fn media_room_at(
	box_: &Node,
	cookie: &str,
	cache: Arc<Mutex<BlobCache>>,
	data: &std::path::Path,
) -> KurjiRoom {
	fs::create_dir_all(data).unwrap();
	KurjiRoom::new(
		door_config(box_),
		Some(node::token_of(cookie).into()),
		cache,
		data,
	)
	.expect("a media room")
}

#[test]
fn the_rooms_render_the_librarys_views_with_no_lanli_anywhere() {
	let box_ = Spawn::new("mount_facets", "rooms")
		// The loop is kurji's own task; wind its cadence down to seconds so
		// the derivation lands inside this cell.
		.env("DERIVE_SECS", "2")
		.start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("mount_facets", "rooms_home");

	// One EXIF-dated photo and one text note — a by-date leaf only the
	// probe pass can have filed, and two kinds for by-kind
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	let tif = tiff_with_taken("2019:07:04 12:30:00");
	put(&root, "camera/shot.tif", &tif);
	put(&root, "docs/notes.txt", b"the note beside the photo\n");
	let root = root.canonicalize().unwrap();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// A real kurji view — membership + layout, the doc's own unit of
	// organization — over kurji's own real door. `kind: image` is
	// `Filter::is_local`: media judges it off the probe alone, no meaning
	// round trip at all, so this view's own rendering below never depends
	// on a model, a placard, or any second process.
	let (status, created) = request(
		box_.ports.kurji,
		"POST",
		"/views",
		Some(
			&json!({
				"name": "photos",
				"membership": {
					"all_of": [{ "type": "kind", "value": "image" }],
					"any_of": [], "none_of": [], "folders": [],
				},
				"layout": { "shape": "flat", "name": "given" },
			})
			.to_string(),
		),
		Some(&cookie),
	);
	assert_eq!(status, 200, "the view is created: {created}");
	let view_name = node::json(&created)["name"].as_str().unwrap().to_string();

	// Let the loop derive first (through kurji's own socket), so the rooms
	// below assert rendering, not timing
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let settled = poll(SETTLE, Duration::from_millis(500), || {
		let july = ask(&rt, box_.ports.kurji, &cookie, "facets/date/2019/07").ok()?;
		july["files"]
			.as_array()?
			.iter()
			.any(|f| f["name"] == "shot.tif")
			.then_some(())
	});
	if settled.is_none() {
		panic!("the loop never derived.\n— the box said —\n{}", box_.output());
	}

	// The rooms under `kurji/` (docs/kurji.md seam 4 moved them off the
	// mount root; `FacetRooms` itself doesn't know or care where `fs.rs`
	// nests it — that's exactly the point of driving it kernel-free here),
	// straight off the box's own store
	let cache = Arc::new(Mutex::new(
		BlobCache::open(scratch.join("blobcache"), 64 * 1024 * 1024)
			.expect("a blob cache dir"),
	));
	let mut rooms = rooms_at(&box_, &cookie, cache.clone());
	let names: Vec<String> = rooms.rooms().into_iter().map(|e| e.name).collect();
	assert!(
		names.contains(&"by-date".to_string()) && names.contains(&"by-kind".to_string()),
		"the derived rooms wear their names under kurji/: {names:?}"
	);

	// Walk by-date/2019/07/shot.tif the way a kernel would — one lookup
	// per component, metadata only
	let by_date = rooms.lookup_room("by-date").expect("by-date stats");
	let y2019 = rooms.lookup(by_date.ino, "2019").expect("the year renders");
	let july = rooms.lookup(y2019.ino, "07").expect("the month renders");
	let shot = rooms
		.lookup(july.ino, "shot.tif")
		.expect("the leaf renders");
	assert!(!shot.is_dir);
	assert_eq!(shot.size, tif.len() as u64, "the leaf wears its st_size");
	assert!(
		rooms.is_placeholder(shot.ino),
		"a crawler earned metadata only — no payload moved"
	);

	// …and by-kind agrees about the note
	let by_kind = rooms.lookup_room("by-kind").expect("by-kind stats");
	let text = rooms.lookup(by_kind.ino, "text").expect("the kind renders");
	let listed: Vec<String> = rooms
		.readdir(text.ino)
		.expect("a kind dir lists")
		.into_iter()
		.map(|e| e.name)
		.collect();
	assert_eq!(listed, ["notes.txt"]);

	// open() is the gesture that moves bytes: the leaf faults in through
	// the shared blob cache, byte for byte — and a derived view is
	// nobody's to write
	assert_eq!(rooms.open(shot.ino, true), Err(libc::EROFS));
	rooms.open(shot.ino, false).expect("a read-open faults in");
	assert_eq!(rooms.read(shot.ino, 0, 1 << 20).unwrap(), tif);
	rooms.release(shot.ino);
	assert!(
		!rooms.is_placeholder(shot.ino),
		"the cache holds the bytes now"
	);

	// The view itself, under `kurji/`'s own fallback chain (past real
	// records and facet rooms — `dacru/src/fs.rs`), driven kernel-free the
	// same way: one lookup, one readdir, one open — never a fake wire.
	let mut media_room =
		media_room_at(&box_, &cookie, cache.clone(), &scratch.join("media_room"));
	let view_root = poll(SETTLE, Duration::from_millis(300), || {
		media_room.root_view_lookup(&view_name).ok()
	})
	.expect("the view's own root renders under kurji/");
	assert!(view_root.is_dir);
	let members = poll(SETTLE, Duration::from_millis(300), || {
		media_room.readdir(view_root.ino).ok()
	})
	.expect("the view's content lands");
	// Just the one real member beside the view's own two synthetic files
	// (`.librarian`, `.status`) — anchor-ingested content wears no name of
	// its own in kurji's counter (that's lanli's own provenance knowledge,
	// not kurji's `Media.name`), so `NameScheme::Given` renders it by id;
	// the point here is the *content*, proven by the open below, not the
	// dirname an unnamed record happens to wear.
	let real: Vec<&dacru::hosts::Entry> = members
		.iter()
		.filter(|e| !e.name.starts_with('.'))
		.collect();
	assert_eq!(
		real.len(),
		1,
		"the kind filter alone finds the one photo, no model, no lanli: {:?}",
		members.iter().map(|e| &e.name).collect::<Vec<_>>()
	);
	let leaf_name = real[0].name.clone();
	let leaf = media_room
		.lookup(view_root.ino, &leaf_name)
		.expect("the leaf renders inside the view");
	// (Not asserting `is_placeholder` here: the blob cache is shared with
	// the facet rooms above, `docs/dacru.md`'s real-mount shape, and the
	// identical content already faulted in through `by-date/`'s own leaf —
	// so this open reads the shared cache, the same content once, never
	// twice, which is the point.)
	media_room
		.open(leaf.ino, false, false)
		.expect("a read-open faults in");
	assert_eq!(
		media_room.read(leaf.ino, 0, 1 << 20).unwrap(),
		tif,
		"the view's own bytes, byte for byte, off the same blob cache the facet rooms share"
	);
	media_room.release(leaf.ino).ok();

	// The graceful path — and the new shape's own statement of it. There is
	// no lanli child to kill any more: the rooms are kurji's, answered off
	// the store its own loop filled, so a **fresh session** walks the very
	// same leaves with no error and no model. Nothing un-derives what is
	// filed, and nothing beside the box ever held it.
	let mut fresh = rooms_at(&box_, &cookie, cache.clone());
	let fresh_names: Vec<String> = fresh.rooms().into_iter().map(|e| e.name).collect();
	assert!(
		fresh_names.contains(&"by-date".to_string())
			&& fresh_names.contains(&"by-kind".to_string()),
		"with no lanli anywhere, still the rooms — kurji answers them: {fresh_names:?}"
	);
	let fresh_by_date = fresh.lookup_room("by-date").expect("by-date still stats");
	let fresh_y2019 = fresh
		.lookup(fresh_by_date.ino, "2019")
		.expect("the year still renders");
	let fresh_july = fresh
		.lookup(fresh_y2019.ino, "07")
		.expect("the month still renders");
	let fresh_shot = fresh
		.lookup(fresh_july.ino, "shot.tif")
		.expect("the leaf still renders");
	assert!(!fresh_shot.is_dir);
	assert_eq!(
		fresh_shot.size,
		tif.len() as u64,
		"the leaf still wears its st_size, off the store the deriver filled"
	);

	// **The honesty rule at the filesystem layer** (`docs/kurji.md`,
	// "Honesty"): kurji's own view never needed a librarian to begin
	// with, so it renders on exactly as before — a `kind` filter is
	// kurji's own fact, never a placard lanli would have to write.
	let mut still =
		media_room_at(&box_, &cookie, cache.clone(), &scratch.join("media_room_2"));
	let still_root = poll(SETTLE, Duration::from_millis(300), || {
		still.root_view_lookup(&view_name).ok()
	})
	.expect("a local-only view needs nothing derived");
	let still_names: Vec<String> = poll(SETTLE, Duration::from_millis(300), || {
		still.readdir(still_root.ino).ok()
	})
	.expect("…and still lists its member")
	.into_iter()
	.map(|e| e.name)
	.filter(|n| !n.starts_with('.'))
	.collect();
	assert_eq!(still_names, [leaf_name]);

	let mut hosts = HostsRoom::new(
		door_config(&box_),
		Some(node::token_of(&cookie).into()),
		cache,
	)
	.expect("a hosts room");
	let mut meta = hosts.attr(HOSTS_ROOT_INO).expect("hosts/ always stats");
	for comp in std::iter::once(hostname())
		.chain(root.components().filter_map(|c| match c {
			std::path::Component::Normal(v) => Some(v.to_string_lossy().into_owned()),
			_ => None,
		}))
		.chain(["camera".to_string(), "shot.tif".to_string()])
	{
		meta = hosts
			.lookup(meta.ino, &comp)
			.unwrap_or_else(|e| panic!("'{comp}' answered errno {e}"));
	}
	assert_eq!(
		meta.size,
		tif.len() as u64,
		"the mount is otherwise fine — the attic reads on with no lanli anywhere"
	);
}
