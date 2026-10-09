//! **M3's gate** (docs/anchor.md, "the canonical tree, writable"): *the
//! mv-torture script; two machines see one edit.*
//!
//! The thing under test is `dacru::canon::TreeRoom` — the writable `tree/`
//! room's FUSE-agnostic syscall surface — driven kernel-free against a
//! real node: real auth minting the token, real media answering the tree
//! doors through the front door. Every write rides the room's journal
//! (spool → journal → drain → ack), so what these tests exercise is the
//! same path an offline mount drains later.
//!
//! Two suites:
//! - the **mv-torture**: nested dirs, a storm of mkdir/mv/rename/rm/births
//!   (rename-a-full-dir with O(1)-ish assertions, move-into-moved-dir,
//!   collisions, rm-then-recreate), mirrored against a straight-replay
//!   model — and at the end the mount's view, the model, and kurji's own
//!   tree agree exactly.
//! - **two machines, one edit**: two rooms over two data dirs, one node.
//!   A `mv`s; B's next readdir sees it within the room's freshness bound
//!   (dialed to a second here; the shipped ten is pinned in dacru), and
//!   `forget()` (the nudge a resource ping will ride) sees it at once.

use std::{
	collections::BTreeMap,
	path::Path,
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use client::{blobs::BlobCache, hosts as wire};
use dacru::canon::{TREE_ROOT_INO, TreeRoom};

use crate::{
	mount_hosts::door_config,
	node::{self, Node, Spawn},
	tmp::TmpDir,
};

/// The freshness bound the two-machine gate asserts against: the room's
/// own TTL plus wire slack. The room is built with `DACRU_FRESH_MS=1000`,
/// so if that env read stops working this catches the shipped ten-second
/// default — which is the point.
const SEEN_WITHIN: Duration = Duration::from_secs(3);

/// A tree room the way `dacru mount` builds one: the door, the token, its
/// own journal + spool + blob cache under `data`.
fn room_at(box_: &Node, cookie: &str, data: &Path) -> TreeRoom {
	let cache = Arc::new(Mutex::new(
		BlobCache::open(data.join("blobs"), 64 * 1024 * 1024).expect("a blob cache dir"),
	));
	TreeRoom::new(
		door_config(box_),
		Some(node::token_of(cookie).into()),
		cache,
		data,
		None,
	)
	.expect("a tree room")
}

/// What the model says a path holds.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Want {
	Dir,
	File(Vec<u8>),
}

/// The straight-replay model: every op the torture makes is applied here
/// too, by hand, and the end state is what both sides must equal.
type Model = BTreeMap<String, Want>;

fn model_mv(model: &mut Model, from: &str, to: &str) {
	let moved: Vec<(String, Want)> = model
		.iter()
		.filter(|(p, _)| *p == from || p.starts_with(&format!("{from}/")))
		.map(|(p, w)| (format!("{to}{}", &p[from.len()..]), w.clone()))
		.collect();
	model.retain(|p, _| p != from && !p.starts_with(&format!("{from}/")));
	model.extend(moved);
}

/// Walks a `/`-path down from `tree/`, one lookup per component.
fn ino_of(room: &mut TreeRoom, path: &str) -> u64 {
	let mut ino = TREE_ROOT_INO;
	for comp in path.split('/').filter(|c| !c.is_empty()) {
		ino = room
			.lookup(ino, comp)
			.unwrap_or_else(|e| panic!("'{comp}' of '{path}' answered errno {e}"))
			.ino;
	}
	ino
}

fn parent_and_name(path: &str) -> (String, String) {
	match path.rsplit_once('/') {
		Some((p, n)) => (p.to_string(), n.to_string()),
		None => (String::new(), path.to_string()),
	}
}

/// The mount's whole view, flattened: path → what it holds (files carry
/// their size; content is asserted separately through `read`).
fn walk_room(room: &mut TreeRoom) -> BTreeMap<String, (bool, u64)> {
	let mut out = BTreeMap::new();
	let mut stack: Vec<(u64, String)> = vec![(TREE_ROOT_INO, String::new())];
	while let Some((ino, at)) = stack.pop() {
		for e in room.readdir(ino).expect("a dir lists") {
			let path = if at.is_empty() {
				e.name.clone()
			} else {
				format!("{at}/{}", e.name)
			};
			let meta = room.attr(e.ino).expect("a listed entry stats");
			out.insert(
				path.clone(),
				(e.is_dir, if e.is_dir { 0 } else { meta.size }),
			);
			if e.is_dir {
				stack.push((e.ino, path));
			}
		}
	}
	out
}

/// Media's own view of `tree/`, straight through the read doors: path →
/// (is_dir, size, blake3). What the node believes, no room in between.
fn walk_media(
	box_: &Node,
	cookie: &str,
) -> BTreeMap<String, (bool, u64, Option<String>)> {
	let token = node::token_of(cookie);
	let cfg = door_config(box_);
	let rt = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.unwrap();
	let mut out = BTreeMap::new();
	let Some(base) = rt
		.block_on(wire::lookup(&cfg, Some(token), wire::ROOT, "tree"))
		.expect("the node answers")
	else {
		return out;
	};
	let mut stack: Vec<(String, String)> = vec![(base.id, String::new())];
	while let Some((dir_id, at)) = stack.pop() {
		let mut after = String::new();
		loop {
			let page = rt
				.block_on(wire::list_page(&cfg, Some(token), &dir_id, &after, 10_000))
				.expect("the node answers")
				.expect("a listed dir exists");
			for row in &page.entries {
				let path = if at.is_empty() {
					row.name.clone()
				} else {
					format!("{at}/{}", row.name)
				};
				out.insert(path.clone(), (row.is_dir(), row.size, row.blake3.clone()));
				if row.is_dir() {
					stack.push((row.id.clone(), path));
				}
			}
			match (page.more, page.entries.last()) {
				(true, Some(last)) => after = last.name.clone(),
				_ => break,
			}
		}
	}
	out
}

/// The torture's verbs — each one drives the room *and* the model, so the
/// final comparison is against a straight replay by construction.
struct Torture {
	room: TreeRoom,
	model: Model,
}

impl Torture {
	fn mkdir(&mut self, path: &str) {
		let (parent, name) = parent_and_name(path);
		let ino = ino_of(&mut self.room, &parent);
		self
			.room
			.mkdir(ino, &name)
			.unwrap_or_else(|e| panic!("mkdir {path} answered errno {e}"));
		self.model.insert(path.into(), Want::Dir);
	}

	/// A dropped file: create, write, close — the birth.
	fn birth(&mut self, path: &str, bytes: &[u8]) {
		let (parent, name) = parent_and_name(path);
		let ino = ino_of(&mut self.room, &parent);
		let meta = self
			.room
			.create(ino, &name)
			.unwrap_or_else(|e| panic!("create {path} answered errno {e}"));
		self.room.write(meta.ino, 0, bytes).unwrap();
		self.room.release(meta.ino).unwrap();
		self.model.insert(path.into(), Want::File(bytes.to_vec()));
	}

	fn mv(&mut self, from: &str, to: &str) {
		let (fp, fname) = parent_and_name(from);
		let (tp, tname) = parent_and_name(to);
		let fino = ino_of(&mut self.room, &fp);
		let tino = ino_of(&mut self.room, &tp);
		self
			.room
			.rename(fino, &fname, tino, &tname)
			.unwrap_or_else(|e| panic!("mv {from} -> {to} answered errno {e}"));
		model_mv(&mut self.model, from, to);
	}

	fn rm(&mut self, path: &str) {
		let (parent, name) = parent_and_name(path);
		let ino = ino_of(&mut self.room, &parent);
		match self.model.get(path) {
			Some(Want::Dir) => self.room.rmdir(ino, &name).unwrap(),
			Some(Want::File(_)) => self.room.unlink(ino, &name).unwrap(),
			None => panic!("the model never held {path}"),
		}
		self.model.remove(path);
	}
}

/// The mv-torture: the storm, then three-way agreement — the room, the
/// straight-replay model, and kurji's own tree.
#[test]
fn the_mv_torture_ends_where_a_straight_replay_says() {
	let box_ = Spawn::new("mount_tree", "torture").start();
	let cookie = node::super_cookie(&box_);
	// The room dials the front door with no retry of its own (a mount must
	// not stall), so wait until the door *answers* — `waits_up`, not the
	// bare TCP connect this used to be: a box that accepts-then-panics
	// connects fine (docs/dedup_2026-08-30.md 2.18).
	box_.waits_up();
	let scratch = TmpDir::new("mount_tree", "torture");
	let mut t = Torture {
		room: room_at(&box_, &cookie, &scratch.join("dacru")),
		model: Model::new(),
	};

	// A nested tree with some content in it
	t.mkdir("docs");
	t.mkdir("docs/2023");
	t.mkdir("docs/2024");
	t.mkdir("photos");
	t.birth(
		"docs/2023/lease.txt",
		b"the lease clause everyone greps for\n",
	);
	t.birth("docs/2024/notes.md", b"# notes, again\n");
	t.birth("photos/img_0001.jpg", &[0xffu8, 0xd8, 13, 10, 0, 7, 42]);

	// A directory with many children, then the O(1) rename: the children's
	// rows didn't rewrite — their server ids are untouched and the rename
	// itself costs one wire call, however many children there are
	t.mkdir("wide");
	for i in 0..24 {
		t.mkdir(&format!("wide/d_{i:03}"));
	}
	let wide = ino_of(&mut t.room, "wide");
	// An op answers once its line is down; the drain is the courier's (D9),
	// so the ids arrive when it has landed them — wait for that here
	t.room.drain();
	let before: BTreeMap<String, String> = t
		.room
		.readdir(wide)
		.unwrap()
		.into_iter()
		.map(|e| {
			(
				e.name.clone(),
				t.room.id_of(e.ino).expect("acked children have ids"),
			)
		})
		.collect();
	assert_eq!(before.len(), 24);
	let calls = t.room.wire_calls();
	t.mv("wide", "wider");
	t.room.drain();
	assert!(
		t.room.wire_calls() - calls <= 2,
		"a 24-child rename is one row, not a rewrite: {} calls",
		t.room.wire_calls() - calls
	);
	let wider = ino_of(&mut t.room, "wider");
	assert_eq!(wider, wide, "the inode is stable across the rename");
	let after: BTreeMap<String, String> = t
		.room
		.readdir(wider)
		.unwrap()
		.into_iter()
		.map(|e| (e.name.clone(), t.room.id_of(e.ino).unwrap()))
		.collect();
	assert_eq!(before, after, "every child kept its id — no rows rewrote");

	// Move-into-moved-dir: a moves under b, then b moves — a rides along
	t.mkdir("a");
	t.mkdir("b");
	t.mv("a", "b/a");
	t.mv("b", "docs/2024/b");
	t.birth("docs/2024/b/a/deep.txt", b"born under two moves\n");

	// Name collisions refuse and clobber nothing
	{
		let root = TREE_ROOT_INO;
		assert_eq!(t.room.mkdir(root, "docs"), Err(libc::EEXIST));
		let (p, n) = (ino_of(&mut t.room, "docs"), "2023");
		assert_eq!(
			t.room.rename(p, n, p, "2024"),
			Err(libc::EEXIST),
			"a rename onto a taken name refuses"
		);
		// …and a folder can't move into itself
		let docs = ino_of(&mut t.room, "docs");
		let y2023 = ino_of(&mut t.room, "docs/2023");
		assert_eq!(
			t.room.rename(root, "docs", y2023, "docs"),
			Err(libc::EINVAL)
		);
		let _ = docs;
	}

	// rm-then-recreate: the name comes back holding fresh content
	t.rm("docs/2024/notes.md");
	t.birth("docs/2024/notes.md", b"# recreated, different bytes\n");
	// …and an rm'd dir frees its name too
	t.rm("photos/img_0001.jpg");
	t.rm("photos");
	t.mkdir("photos");
	t.birth("photos/img_0002.jpg", &[0x89u8, 0x50, 0x4e, 0x47]);

	// Everything drained — the journal owes nobody anything
	t.room.drain();
	assert_eq!(t.room.pending_count(), 0, "every op landed and acked");

	// The three-way agreement. Mount-side first, against the model:
	let want_flat: BTreeMap<String, (bool, u64)> = t
		.model
		.iter()
		.map(|(p, w)| {
			(p.clone(), match w {
				Want::Dir => (true, 0),
				Want::File(bytes) => (false, bytes.len() as u64),
			})
		})
		.collect();
	t.room.forget(); // ask the node, not the local overlay
	assert_eq!(
		walk_room(&mut t.room),
		want_flat,
		"the mount agrees with the replay"
	);

	// Media-side, against the same model — shapes, sizes and hashes:
	let media = walk_media(&box_, &cookie);
	assert_eq!(media.len(), t.model.len());
	for (path, want) in &t.model {
		let (is_dir, size, b3) = media
			.get(path)
			.unwrap_or_else(|| panic!("media lost {path}"));
		match want {
			Want::Dir => assert!(is_dir, "{path}"),
			Want::File(bytes) => {
				assert!(!is_dir, "{path}");
				assert_eq!(*size, bytes.len() as u64, "{path}");
				assert_eq!(
					b3.as_deref(),
					Some(blake3::hash(bytes).to_hex().as_str()),
					"{path} names its exact bytes"
				);
			},
		}
	}

	// And the bytes read back — through a *fresh* room over an empty
	// cache, which is every other machine's first open
	let mut fresh = room_at(&box_, &cookie, &scratch.join("dacru2"));
	let ino = ino_of(&mut fresh, "docs/2024/b/a/deep.txt");
	fresh.open(ino, false, false).unwrap();
	assert_eq!(
		fresh.read(ino, 0, 1 << 20).unwrap(),
		b"born under two moves\n"
	);
}

/// Two dacru worlds, one node: machine A edits, machine B sees it — by
/// the freshness bound on its own, and instantly on the nudge.
#[test]
fn two_machines_see_one_edit() {
	let box_ = Spawn::new("mount_tree", "two").start();
	let cookie = node::super_cookie(&box_);
	box_.waits_up();
	// The room's listing TTL is the shipped ten seconds — too long to wait
	// out here. nextest gives each test a process of its own, so this knob
	// stays this test's; the shipped default is pinned in `dacru::room`.
	// FIXME: Audit that the environment access only happens in single-threaded code.
	unsafe { std::env::set_var("DACRU_FRESH_MS", "1000") };
	let scratch = TmpDir::new("mount_tree", "two");
	let mut a = room_at(&box_, &cookie, &scratch.join("machine_a"));
	let mut b = room_at(&box_, &cookie, &scratch.join("machine_b"));

	// A organizes; B walks in cold and sees it all
	let shared = a.mkdir(TREE_ROOT_INO, "shared").unwrap();
	let note = a.create(shared.ino, "note.txt").unwrap();
	let text = b"what A wrote, B reads\n";
	a.write(note.ino, 0, text).unwrap();
	a.release(note.ino).unwrap();
	// The close answered once the line was down; the drain is the
	// courier's (D9) — wait for it before B looks
	a.drain();
	assert_eq!(a.pending_count(), 0, "A's edits are home");

	let b_shared = b.lookup(TREE_ROOT_INO, "shared").expect("B sees A's dir");
	let b_note = b.lookup(b_shared.ino, "note.txt").expect("…and the file");
	assert_eq!(b_note.size, text.len() as u64, "with its honest size");
	b.open(b_note.ino, false, false).unwrap();
	assert_eq!(&b.read(b_note.ino, 0, 1 << 20).unwrap(), text);
	b.release(b_note.ino).unwrap();

	// The gate's sentence: A mvs, B's next readdir sees it. B's listing is
	// fresh right now, so this measures the honest mechanism — the TTL —
	// and asserts it within the bound.
	let a_shared = ino_of(&mut a, "shared");
	a.rename(a_shared, "note.txt", a_shared, "renamed.txt")
		.unwrap();
	a.drain();
	assert_eq!(a.pending_count(), 0);
	let t0 = Instant::now();
	let seen = loop {
		let names: Vec<String> = b
			.readdir(b_shared.ino)
			.unwrap()
			.into_iter()
			.map(|e| e.name)
			.collect();
		if names == ["renamed.txt"] {
			break t0.elapsed();
		}
		assert!(
			t0.elapsed() < Duration::from_secs(5),
			"B never saw the rename; it still lists {names:?}"
		);
		std::thread::sleep(Duration::from_millis(500));
	};
	assert!(
		seen <= SEEN_WITHIN,
		"the TTL is the bound, and it held: {seen:?}"
	);
	// The same inode, before and after — B's open fd would have survived
	assert_eq!(
		b.lookup(b_shared.ino, "renamed.txt").unwrap().ino,
		b_note.ino
	);

	// The nudge (what a resource ping will ride): forget, see instantly
	a.mkdir(a_shared, "sub").unwrap();
	a.drain();
	b.forget();
	assert!(
		b.lookup(b_shared.ino, "sub").is_ok(),
		"a nudged room asks the node now, not in ten seconds"
	);
}
