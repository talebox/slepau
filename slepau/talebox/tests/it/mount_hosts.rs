//! **M2's gate** (docs/anchor.md, "the union, mounted"): *grep the old
//! laptop from the new one; a file manager browses 100k-file dirs without
//! stutter.*
//!
//! The thing under test is `dacru::hosts::HostsRoom` — the mount's
//! FUSE-agnostic syscall surface (the same split `world.rs` has; the
//! fuser glue above it is one `if` per syscall) — driven directly against
//! a real node: real auth minting the token, real media answering the
//! tree and blob doors through the front door. No kernel in the loop, so
//! the suite runs anywhere; a real `fusermount` smoke stays a manual
//! `dacru mount` for now.
//!
//! The two rules this suite pins by name (docs/dacru.md):
//! - **a crawler earns metadata only** — `readdir`/`lookup`/`stat` never
//!   move a payload; `open()` is the gesture that does;
//! - **the attic is read-only** — a write-open answers `EROFS`.

use std::{
	collections::BTreeMap,
	fs,
	path::Path,
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use client::{batch, blobs::BlobCache, conn::Config};
use dacru::hosts::{HOSTS_ROOT_INO, HostsRoom, Meta};

use crate::{
	ingest,
	node::{self, Node, Spawn},
	tmp::TmpDir,
};

/// A kurji-door config at the box's front door — the URL a `dacru login`
/// would have saved, on the one constructor (`node::door_config`,
/// docs/dedup_2026-08-30.md 2.17). Shared with `mount_tree`, `mount_facets`
/// and `filing`, which write and read where this suite reads.
pub(crate) fn door_config(box_: &Node) -> Config {
	node::door_config(box_, "/kurji/stream")
}

/// A hosts room the way `dacru mount` builds one: the door, the token,
/// a blob cache under the data dir (shared with the tree room in the
/// real mount — here it stands alone).
fn room_at(box_: &Node, cookie: &str, cache_dir: &Path, quota: u64) -> HostsRoom {
	let cache = Arc::new(Mutex::new(
		BlobCache::open(cache_dir, quota).expect("a blob cache dir"),
	));
	HostsRoom::new(
		door_config(box_),
		Some(node::token_of(cookie).into()),
		cache,
	)
	.expect("a hosts room")
}

/// Walks a `/`-separated path down from `hosts/`, one lookup per
/// component — exactly what the kernel does with a path.
fn walk(room: &mut HostsRoom, rel: &str) -> Meta {
	let mut meta = room.attr(HOSTS_ROOT_INO).expect("hosts/ always stats");
	for comp in rel.split('/').filter(|c| !c.is_empty()) {
		meta = room
			.lookup(meta.ino, comp)
			.unwrap_or_else(|e| panic!("'{comp}' of '{rel}' answered errno {e}"));
	}
	meta
}

/// Where an ingested `root` hangs in the room: `<host>/<root's own path>`.
fn base_rel(root: &Path) -> String {
	let mut rel = ingest::hostname();
	for comp in root.components() {
		if let std::path::Component::Normal(v) = comp {
			rel.push('/');
			rel.push_str(&v.to_string_lossy());
		}
	}
	rel
}

/// The gate's first sentence: ingest a dir, then read it back through the
/// room — shape, sizes, bytes — with the crawler rule and the read-only
/// rule held the whole way.
#[test]
fn the_old_laptop_reads_back_and_a_crawler_earns_metadata_only() {
	let box_ = Spawn::new("mount_hosts", "read").start();
	let cookie = node::super_cookie(&box_);

	let scratch = TmpDir::new("mount_hosts", "read_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	let mut files: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
	files.insert(
		"docs/lease.txt",
		b"the lease clause everyone greps for\n".repeat(40).to_vec(),
	);
	files.insert("docs/deep/note.md", b"# a note, deeper down\n".to_vec());
	files.insert("top.bin", vec![0u8, 255, 13, 10, 7, 0, 42]);
	for (rel, bytes) in &files {
		ingest::put(&root, rel, bytes);
	}
	let root = root.canonicalize().unwrap();
	let data = scratch.join("dacru");
	ingest::sign_in(&data, &box_, &cookie);
	assert_eq!(
		dacru::ingest::run(&data, &root, &dacru::ingest::Options::default()),
		0,
		"the ingest lands"
	);

	let cache_dir = scratch.join("blobcache");
	let mut room = room_at(&box_, &cookie, &cache_dir, 64 * 1024 * 1024);
	let base_rel = base_rel(&root);

	// The tree's shape, through the room: the base lists exactly the
	// fixture's top level, sorted
	let base = walk(&mut room, &base_rel);
	assert!(base.is_dir);
	let names: Vec<String> = room
		.readdir(base.ino)
		.unwrap()
		.into_iter()
		.map(|e| e.name)
		.collect();
	assert_eq!(names, ["docs", "top.bin"]);

	// Placeholders carry correct sizes — what makes the attic browsable
	// before a byte moves
	for (rel, bytes) in &files {
		let meta = walk(&mut room, &format!("{base_rel}/{rel}"));
		assert!(!meta.is_dir, "{rel}");
		assert_eq!(meta.size, bytes.len() as u64, "{rel} wears its st_size");
	}
	// The crawler rule: all of that walking moved zero payload bytes
	assert_eq!(room.cached_bytes(), 0, "a crawler earns metadata only");

	// open() is the human gesture: the bytes arrive, byte for byte,
	// offsets included — one blob fetch, reads served locally
	let lease = walk(&mut room, &format!("{base_rel}/docs/lease.txt"));
	let want = &files["docs/lease.txt"];
	let calls = room.wire_calls();
	room.open(lease.ino, false).unwrap();
	assert_eq!(&room.read(lease.ino, 0, 1 << 20).unwrap(), want);
	assert_eq!(room.read(lease.ino, 4, 9).unwrap(), want[4..13]);
	assert_eq!(
		room.wire_calls(),
		calls + 1,
		"one fetch on open, reads are local"
	);
	assert!(room.cached_bytes() > 0, "…and the cache holds them now");
	room.release(lease.ino);

	// A re-open is a cache hit; so is a whole fresh session over the same
	// cache dir — the second machine's trick, at read scale
	room.open(lease.ino, false).unwrap();
	assert_eq!(room.wire_calls(), calls + 1, "a re-open asks nobody");
	room.release(lease.ino);
	let mut fresh = room_at(&box_, &cookie, &cache_dir, 64 * 1024 * 1024);
	let lease = walk(&mut fresh, &format!("{base_rel}/docs/lease.txt"));
	let calls = fresh.wire_calls();
	fresh.open(lease.ino, false).unwrap();
	assert_eq!(&fresh.read(lease.ino, 0, 1 << 20).unwrap(), want);
	assert_eq!(fresh.wire_calls(), calls, "the bytes were already home");

	// The other fixture reads whole too — the binary one, control bytes
	// and all
	let top = walk(&mut room, &format!("{base_rel}/top.bin"));
	room.open(top.ino, false).unwrap();
	assert_eq!(&room.read(top.ino, 0, 1 << 20).unwrap(), &files["top.bin"]);

	// The attic is read-only: a write-open refuses with the error every
	// program already handles
	assert_eq!(room.open(lease.ino, true), Err(libc::EROFS));
}

/// The gate's second sentence, at suite scale: a 15k-file dir journaled
/// straight through the ingest door (the shape is what's under test — no
/// bytes needed), then listed through the room within a generous bound and
/// a *counted* number of wire calls — that's the honest assertion.
///
/// 15k, not 100k: the push is the test's cost (the listing is under a
/// second) and it is linear-plus-quadratic in N — every entry is its own
/// signed fact, and the spine re-reads its log per commit. The page-size
/// property is what the name is for, and 15k is two pages of 10k, which
/// proves exactly the same thing (docs/testing.md). The lookup below also
/// pins a floor: `f_012345` has to exist, so N must stay above 12,345.
#[test]
fn a_15k_file_dir_lists_in_a_few_calls() {
	let box_ = Spawn::new("mount_hosts", "wide").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("mount_hosts", "wide_cache");
	let token = node::token_of(&cookie);
	let cfg = door_config(&box_);

	const N: usize = 15_000;
	let entries: Vec<batch::TreeEntry> = (0..N)
		.map(|i| batch::TreeEntry {
			path: format!("wide/f_{i:06}"),
			kind: "file".into(),
			size: i as u64,
			mtime: 7,
			blake3: None,
		})
		.collect();
	let rt = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.unwrap();
	let (created, _) = rt
		.block_on(batch::tree(
			&cfg,
			Some(token),
			batch::Run::default(),
			&batch::Machine::named("wide-host"),
			"/",
			&entries,
		))
		.expect("the journal takes the batch");
	assert_eq!(created as usize, N);

	let mut room = room_at(&box_, &cookie, &scratch.join("blobcache"), 1024);
	let dir = walk(&mut room, "wide-host/wide");
	let before = room.wire_calls();
	let t0 = Instant::now();
	let rows = room.readdir(dir.ino).unwrap();
	let took = t0.elapsed();
	assert_eq!(rows.len(), N);
	let calls = room.wire_calls() - before;
	assert!(
		calls <= N as u64 / 10_000 + 2,
		"a {N}-row dir is pages, not chatter: {calls} calls"
	);
	assert!(
		took < Duration::from_secs(30),
		"…and it lists without stutter: {took:?}"
	);
	assert!(
		rows.windows(2).all(|w| w[0].name < w[1].name),
		"sorted, seamlessly across pages"
	);

	// A file manager stats what it just listed: the listing answers, the
	// wire stays quiet — and lookups by name ride the same cache
	let after_list = room.wire_calls();
	for row in rows.iter().step_by(997) {
		let meta = room.attr(row.ino).unwrap();
		assert!(!meta.is_dir);
	}
	assert_eq!(room.lookup(dir.ino, "f_012345").unwrap().size, 12345);
	room.readdir(dir.ino).unwrap();
	assert_eq!(
		room.wire_calls(),
		after_list,
		"stats, lookups and re-lists ride the listing"
	);
	assert_eq!(room.cached_bytes(), 0, "and none of it moved a payload");
}
