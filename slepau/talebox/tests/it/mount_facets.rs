//! **The facet rooms, live** (docs/anchor.md M4 "the mount", docs/lanli.md
//! L2): a real lanli serving facet views over its socket **through the
//! front door**, dacru's `FacetRooms` rendering them kernel-free — the
//! same split every mount suite uses (the fuser glue above this surface is
//! one `if` per syscall) — and a leaf faulting its bytes in through the
//! shared blob cache off media's real blob door.
//!
//! The other half of the gate is the graceful path: **lanli absent means
//! the rooms are absent and nothing else changes.** The librarian is
//! killed mid-test and a fresh session finds no rooms, no error — while
//! the hosts room beside it keeps reading the very same attic.

use std::{
	fs,
	sync::{Arc, Mutex},
	time::Duration,
};

use client::{blobs::BlobCache, conn::Config};
use dacru::{
	facets::{FacetRooms, NodeFacets},
	hosts::{HOSTS_ROOT_INO, HostsRoom},
};

use crate::{
	ingest::{dacru_at, hostname, put, sign_in},
	lanli::{ask, lanli_at, tiff_with_taken},
	mount_hosts::door_config,
	node::{self, Node, Spawn, poll},
	tmp::TmpDir,
};

/// The pipeline's settle bound — ingest, probe pass, a sweep or two.
const SETTLE: Duration = Duration::from_secs(120);

/// lanli's wire, the way `dacru mount` builds it (`dacru/src/main.rs`,
/// `lanli_config`): the **front door's** URL with `/lanli/stream` — the
/// routing decision, exercised where it lives.
fn lanli_config(box_: &Node) -> Config {
	Config {
		node: box_.door(),
		stream: client::facets::STREAM.into(),
		brotli: false,
		primary: false,
		pocket: None,
	}
}

/// Facet rooms over the shared cache, like `mount()` assembles them.
fn rooms_at(box_: &Node, cookie: &str, cache: Arc<Mutex<BlobCache>>) -> FacetRooms {
	let token = cookie
		.strip_prefix("auth=")
		.expect("an auth cookie")
		.to_string();
	let wire = NodeFacets::new(lanli_config(box_), door_config(box_), Some(token))
		.expect("a facet wire");
	FacetRooms::new(Box::new(wire), cache)
}

#[test]
fn the_rooms_render_lanlis_views_and_vanish_gracefully_without_it() {
	let lanli_port = node::free_port();
	let box_ = Spawn::new("mount_facets", "rooms")
		.env("LANLI_SOCKET", format!("127.0.0.1:{lanli_port}"))
		.start();
	let cookie = node::super_admin(&box_, "john12", "john12");
	let scratch = TmpDir::new("mount_facets", "rooms_home");
	let mut librarian = lanli_at(&box_, &scratch.join("librarian"), lanli_port, &[]);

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

	// Let lanli settle first (through its own socket), so the rooms below
	// assert rendering, not timing
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let settled = poll(SETTLE, Duration::from_millis(500), || {
		let july = ask(&rt, librarian.port, &cookie, "facets/date/2019/07").ok()?;
		july["files"]
			.as_array()?
			.iter()
			.any(|f| f["name"] == "shot.tif")
			.then_some(())
	});
	if settled.is_none() {
		librarian.child.kill().ok();
		panic!(
			"lanli never settled.\n— lanli said —\n{}\n— the box said —\n{}",
			librarian.out.lock().unwrap(),
			box_.output()
		);
	}

	// The rooms at the mount root, straight off lanli's probe
	let cache = Arc::new(Mutex::new(
		BlobCache::open(&scratch.join("blobcache"), 64 * 1024 * 1024)
			.expect("a blob cache dir"),
	));
	let mut rooms = rooms_at(&box_, &cookie, cache.clone());
	let names: Vec<String> = rooms.rooms().into_iter().map(|e| e.name).collect();
	assert!(
		names.contains(&"by-date".to_string()) && names.contains(&"by-kind".to_string()),
		"the derived rooms wear their names at the mount root: {names:?}"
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

	// The graceful path: the box stops carrying lanli (the child dies; the
	// front door now answers 502 for /lanli/*). A fresh session finds no
	// rooms and no error — and the attic beside them reads on unbothered.
	drop(librarian);
	let mut fresh = rooms_at(&box_, &cookie, cache.clone());
	assert!(
		fresh.rooms().is_empty(),
		"no lanli, no rooms — one debug line, never an error"
	);
	assert!(fresh.lookup_room("by-date").is_none());

	let mut hosts = HostsRoom::new(
		door_config(&box_),
		Some(
			cookie
				.strip_prefix("auth=")
				.expect("an auth cookie")
				.to_string(),
		),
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
		"the mount is otherwise fine — the attic reads on without its librarian"
	);
}
