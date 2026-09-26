//! **The chunk room, and the wire half nothing could reach.**
//!
//! `dacru::world::World` is the mount's whole state — the notes as files,
//! the naming table, the dirty buffers — and `dacru::sync::Syncer` is the
//! one thing that talks to your node about them. Both lived in dacru's
//! *binary* until wave 3 of the restructure, which is why the world had
//! only in-file unit tests and the syncer had none at all: a suite can
//! drive a library, and the binary's modules were reachable from nowhere.
//!
//! So this is that suite. It builds what `dacru mount` builds, minus the
//! kernel — the same [`World`], the same [`Outbox`], the same [`Syncer`]
//! on a runtime of its own, against a real node: real auth minting the
//! token, real chunk answering `views/notes`, `chunks/<id>` and the value
//! doors over a real websocket. No fuser in the loop (the FUSE glue is one
//! `if` per syscall above this), so it runs anywhere.
//!
//! What it pins, in the order a note lives through it:
//!
//! - a note's whole life: born here it reaches the node and the owner's
//!   ack clears it (the outbox empties, the note stops being dirty), and
//!   deleted here it goes from the folder at once and from the node right
//!   after — the one HTTP verb the mount speaks;
//! - an edit here and an edit there converge on **one** note (R9): no
//!   fork, no second file, whoever wrote last;
//! - a cold start serves yesterday's tree from the cache, then resyncs —
//!   the stale note re-fetched, the deleted one swept, nine notes landing
//!   through the resync's window of four (P8);
//! - a mount with no token says so on the wall `dacru status` reads, and
//!   picks up a `dacru login` from another terminal by itself;
//! - a name the wire moves out from under an editor lives on as a grace
//!   name — on disk, across a remount, and gone on the clean way out.

use std::{
	path::Path,
	sync::{Arc, Mutex},
	time::Duration,
};

use client::{
	cache::Cache,
	conn::{self, Handle},
	journal::Journal,
	proto::mint_op,
	secret::{DeviceKey, FileToken, TokenStore},
};
use common::utils::MutexRecover;
use dacru::{
	courier::Courier,
	outbox::Outbox,
	paths, session,
	sync::{self, Syncer},
	world::{Action, ROOT_INO, World},
};
use serde_json::json as j;

use crate::{
	node::{self, Node, Spawn, claimed, json, request, until},
	tmp::TmpDir,
};

/// How long an assertion about the wire waits before it is a failure.
/// Generous on purpose: these are round trips through a real box, and a
/// slow machine is not a broken promise.
const PATIENCE: Duration = Duration::from_secs(45);

/// What `dacru mount` builds, with the kernel left out: the world, the
/// outbox a syscall's decisions land in, and the syncer on its own
/// runtime. Kept in one place because every test here starts this way,
/// and because a drift between this and `main.rs`'s `mount()` would make
/// the whole suite a test of something else.
struct Mount {
	world: Arc<Mutex<World>>,
	outbox: Outbox,
	handle: Handle,
	/// The syncer's own task, so [`Mount::down`] can wait for its last
	/// flush rather than pulling the runtime out from under it.
	wire: tokio::task::JoinHandle<()>,
	/// The wire's runtime — the mount's second thread, in effect. Dropped
	/// last, after [`Mount::down`] has told the core to stop.
	rt: tokio::runtime::Runtime,
}

impl Mount {
	/// `token: None` is the real "mounted before you signed in" case, which
	/// `dacru mount` supports on purpose.
	fn up(box_: &Node, token: Option<String>, data: &Path) -> Mount {
		std::fs::create_dir_all(data).expect("a data dir");
		// A signed-in mount reads its token off the disk and keeps watching
		// that file (another terminal's `dacru login` is how a session
		// arrives), so the file is where a session lives — handing one only
		// to the core would read as "the token changed" on the first poll and
		// drop the session to `public` a moment after it opened.
		if let Some(token) = &token {
			FileToken::new(paths::token(data))
				.set(token)
				.expect("the login writes the token");
		}
		let cfg = session::config(data, Some(box_.door()));
		let cache = Cache::open(paths::cache(data)).expect("a cache");
		let world = Arc::new(Mutex::new(World::new()));
		// The cold-start half: yesterday's tree, before the wire answers
		sync::prime(&world, &cache);
		world.mlock().load_grace(paths::grace(data));
		let (outbox, nudges) = Outbox::open(data).expect("an outbox");
		let device =
			Arc::new(DeviceKey::open(paths::device_key(data)).expect("a device key"));
		let journal = Journal::open(paths::journal(data))
			.expect("a journal")
			.signed_by(device);
		let (courier, errands) = Courier::new(
			session::media_config(cfg.target.base.clone()),
			None,
			token.clone(),
		);

		let rt = tokio::runtime::Runtime::new().expect("a runtime");
		let guard = rt.enter();
		let (handle, events) = conn::spawn(cfg.clone(), token.clone(), journal);
		rt.spawn(errands.run());
		let syncer = Syncer {
			handle: handle.clone(),
			cache,
			world: world.clone(),
			cfg,
			token,
			courier,
			data: data.to_owned(),
			signed_out_since: None,
			waiting: 0,
			outbox: outbox.clone(),
			retry_at: None,
		};
		let store = FileToken::new(paths::token(data));
		let wire = rt.spawn(async move { syncer.run(events, nudges, store).await });
		drop(guard);

		Mount {
			world,
			outbox,
			handle,
			wire,
			rt,
		}
	}

	/// The clean way out: the core stops, which ends the syncer's loop —
	/// and this waits for that loop's last flush of the cache, which is the
	/// only thing that makes the next cold start honest (the loop writes the
	/// cache on a beat, P2, and a mount that goes quiet has nothing to beat
	/// on). `main.rs` does the same three things in the same order since
	/// T4a: shutdown, join the wire thread, then clear the grace names.
	fn down(self) {
		self.handle.shutdown();
		self.world.mlock().clear_grace();
		let waited = self
			.rt
			.block_on(async { tokio::time::timeout(Duration::from_secs(10), self.wire).await });
		assert!(waited.is_ok(), "the syncer never finished its last flush");
		drop(self.rt);
	}

	/// Every note this mount holds, by id.
	fn ids(&self) -> Vec<String> {
		let world = self.world.mlock();
		let mut ids: Vec<String> = world.tree.ids().cloned().collect();
		ids.sort();
		ids
	}

	/// What the root lists, the way a `readdir` would see it.
	fn names(&self) -> Vec<String> {
		let world = self.world.mlock();
		world
			.entries(ROOT_INO)
			.unwrap_or_default()
			.iter()
			.map(|e| e.name.clone())
			.collect()
	}

	/// What the file called `name` holds — the world's own read path.
	fn bytes(&self, name: &str) -> Option<String> {
		let world = self.world.mlock();
		let ino = world.lookup(ROOT_INO, name)?.ino;
		world
			.read_bytes(ino)
			.map(|b| String::from_utf8_lossy(b).into_owned())
	}

	/// A note born the way a syscall makes one: create, write, close — and
	/// the actions ride the outbox, on disk before the "syscall" answers.
	/// Answers the id it was minted under.
	///
	/// The text goes in with no claim on purpose: the door owns that line and
	/// stamps the id it minted (`docs/notes.md` §Identity), which the caller
	/// can then read back off the file. A claim that named *another* note
	/// would be refused here instead — `EPERM`, nothing saved — which is what
	/// `a_save_claiming_another_note_is_refused_and_changes_nothing` pins.
	fn birth(&self, name: &str, text: &str) -> String {
		let actions = {
			let mut world = self.world.mlock();
			let ino = world.create(ROOT_INO, name, true).expect("a create");
			world.write(ino, 0, text.as_bytes()).expect("a write");
			world.release(ino).expect("a birth commits")
		};
		let id = actions
			.iter()
			.find_map(|a| match a {
				Action::Write { resource, .. } => resource.split('/').nth(1),
				Action::Delete { .. } => None,
			})
			.expect("a birth is a write")
			.to_owned();
		self.outbox.push(&actions).expect("the outbox takes it");
		id
	}

	/// An edit to a note that already exists: write, close, ride the outbox.
	fn edit(&self, name: &str, text: &str) {
		let actions = {
			let mut world = self.world.mlock();
			let ino = world
				.lookup(ROOT_INO, name)
				.expect("a note by that name")
				.ino;
			world.truncate(ino, 0).expect("a truncate");
			world.write(ino, 0, text.as_bytes()).expect("a write");
			world.release(ino).expect("an edit commits")
		};
		assert!(!actions.is_empty(), "an edit is a save");
		self.outbox.push(&actions).expect("the outbox takes it");
	}

	/// Everything this device still owes the owner is home.
	fn settled(&self, id: &str) -> bool {
		self.outbox.pending_count() == 0 && !self.world.mlock().is_dirty(id)
	}
}

// ── the same person, on another device ──────────────────────────────────

/// The owner's own edit through the door the app uses — a second device,
/// in effect, with no dacru on it. The text has to carry the claim the
/// owner now checks: the app's writes are field-shaped, and the value the
/// server assembles names the note.
fn owner_writes(box_: &Node, cookie: &str, id: &str, value: &str) {
	let (status, res) = request(
		box_.ports.chunk,
		"PUT",
		"/chunks",
		Some(&j!({ "id": id, "value": value }).to_string()),
		Some(cookie),
	);
	assert_eq!(status, 200, "the owner edits {id}:\n{res}");
}

/// …and the owner's own note, made there rather than here. With no id in
/// the request the claim *is* the birth id — that is what makes a copy back
/// in the same note — so the fixture mints one; nobody answers what it is
/// until the write names it.
fn owner_births(box_: &Node, cookie: &str, value: &str) {
	let value = claimed(value, &mint_op());
	let (status, res) = request(
		box_.ports.chunk,
		"PUT",
		"/chunks",
		Some(&j!({ "value": value }).to_string()),
		Some(cookie),
	);
	assert_eq!(status, 200, "the owner writes a note:\n{res}");
}

/// The true delete — the same door `Action::Delete` uses.
fn owner_deletes(box_: &Node, cookie: &str, id: &str) {
	let (status, res) = request(
		box_.ports.chunk,
		"DELETE",
		"/chunks",
		Some(&j!([id]).to_string()),
		Some(cookie),
	);
	assert!(
		(200..300).contains(&status),
		"the owner deletes {id}:\n{res}"
	);
}

/// What the node itself holds for a note — no mount in between.
fn on_the_node(box_: &Node, cookie: &str, id: &str) -> Option<String> {
	let (status, res) = request(
		box_.ports.chunk,
		"GET",
		&format!("/chunks/{id}"),
		None,
		Some(cookie),
	);
	(status == 200).then(|| json(&res)["value"].as_str().unwrap_or("").to_owned())
}

/// A box, a super admin, and the token a `dacru login` would have saved.
fn a_node(test: &str) -> (Node, String, String) {
	let box_ = Spawn::new("mount_world", test).start();
	box_.waits_up();
	let cookie = node::super_cookie(&box_);
	let token = node::token_of(&cookie).to_owned();
	(box_, cookie, token)
}

// ── the tests ───────────────────────────────────────────────────────────

/// A note made here reaches the node, and the owner's answer clears it.
///
/// Every step of the seam DACRU-3 built: the action is on disk (the
/// outbox) before the syscall answers, the syncer carries it out over the
/// core's journal, the ack comes back on the same socket, and only then
/// does the mount stop calling the note dirty.
///
/// Then the other end of the same life — the true delete, which is the one
/// verb that leaves the socket for an HTTP door.
#[test]
fn a_note_born_here_lands_on_the_node_and_the_ack_clears_it() {
	let (box_, cookie, token) = a_node("born");
	let scratch = TmpDir::new("mount_world", "born");
	let mount = Mount::up(&box_, Some(token), &scratch.join("dacru"));

	let id = mount.birth("trip.md", "# Trip\n\nferry at six\n");
	// The claim the door owns: the file was saved with no `id:` line, and
	// what reads back names the note it became (`docs/notes.md` §Identity —
	// the door is forgiving locally, the owner is not).
	let value = claimed("# Trip\n\nferry at six\n", &id);
	// The optimistic half, before any wire: the file reads back as what was
	// written, plus the line the door owns, under the name line 1 gave it
	assert_eq!(
		mount.bytes("trip.md").as_deref(),
		Some(value.as_str()),
		"a save is readable here the moment it is made"
	);
	assert!(
		until(PATIENCE, || on_the_node(&box_, &cookie, &id).is_some()),
		"the note never reached the node; the box said:\n{}",
		box_.output()
	);
	assert_eq!(
		on_the_node(&box_, &cookie, &id).as_deref(),
		Some(value.as_str()),
		"byte for byte, the text the editor wrote and the claim the door stamped"
	);
	assert!(
		until(PATIENCE, || mount.settled(&id)),
		"the ack never cleared the note (outbox {}, dirty {})",
		mount.outbox.pending_count(),
		mount.world.mlock().is_dirty(&id)
	);
	// One note here, under the name line 1 gave it — and no `until`, which
	// is the point. "Settled" used to be able to go true before the core
	// had even been handed the write: a `user.talebox.pending` list that
	// didn't name the note cleared its dirty flag, and the next resync's
	// sweep then read an id `views/notes` had never heard of as a death.
	// The file came back with the ack, so it healed — but it *went*, and
	// `dacru status` said "nothing waiting" while the owner hadn't
	// answered. A pending list is only proof about a write the core was
	// given.
	assert_eq!(
		mount.ids(),
		std::slice::from_ref(&id),
		"the mount let go of the note it made: {:?}",
		mount.names()
	);
	assert_eq!(mount.names(), [".by-id", "trip.md"]);

	// And the other end of a note's life: `dacru rm` is the true delete —
	// the file goes now, the node hears about it through the outbox, and
	// the one HTTP verb the mount speaks answers 2xx
	// Under one lock, the way a syscall sees it: the kernel gets its answer
	// and the new listing from the same held state, so nothing the wire is
	// doing meanwhile can be read in between
	let (actions, after) = {
		let mut world = mount.world.mlock();
		let actions = world.unlink(ROOT_INO, "trip.md").expect("the true delete");
		let after: Vec<String> = world
			.entries(ROOT_INO)
			.unwrap_or_default()
			.iter()
			.map(|e| e.name.clone())
			.collect();
		(actions, after)
	};
	assert_eq!(actions.len(), 1, "one delete, not a value edit");
	assert_eq!(after, [".by-id"], "the file goes at once");
	mount.outbox.push(&actions).expect("the outbox takes it");
	// From here the file must never come back — not for a beat, which is
	// why this asserts on every turn of the wait rather than at the end of
	// it. `apply_owner_note` guards on the note being dirty, and an
	// unlinked note is not dirty (nothing is owed about it any more), so
	// the owner's copy of it went straight back into the folder: from a
	// fetch already in the air, or from a resync that asked *because* the
	// node still lists a note whose delete is sitting in the outbox. It
	// went again when the DELETE landed — but a file that disappears,
	// reappears and disappears is not a delete anybody would trust.
	assert!(
		until(PATIENCE, || {
			assert_eq!(
				mount.names(),
				[".by-id"],
				"the note came back while its delete was on the wire"
			);
			on_the_node(&box_, &cookie, &id).is_none()
		}),
		"the node still holds a note the mount deleted"
	);
	assert!(
		until(PATIENCE, || mount.outbox.pending_count() == 0),
		"the delete never left the outbox"
	);
	assert_eq!(mount.names(), [".by-id"], "…and it stays gone");
	mount.down();
}

/// **The door's other half of the claim rule.** A save whose text says it is
/// some *other* note is refused where the save happens — `EPERM`, the errno
/// FUSE hands the editor — and nothing moves: not the note's bytes, not the
/// queue, not the wire (`docs/notes.md` §Identity: "dacru … refuses a save
/// that claims a *different* id — that is an alias attempt, and it fails at
/// save with a message, not at sync").
#[test]
fn a_save_claiming_another_note_is_refused_and_changes_nothing() {
	let (box_, cookie, token) = a_node("alias");
	let scratch = TmpDir::new("mount_world", "alias");
	let mount = Mount::up(&box_, Some(token), &scratch.join("dacru"));

	let id = mount.birth("trip.md", "# Trip\n\nferry at six\n");
	let value = claimed("# Trip\n\nferry at six\n", &id);
	assert!(
		until(PATIENCE, || mount.settled(&id)
			&& on_the_node(&box_, &cookie, &id).as_deref()
				== Some(value.as_str())),
		"the birth never landed; the box said:\n{}",
		box_.output()
	);

	// The alias attempt: a save that says it is another note. (Whether the
	// id is real is not the question — `id:` is not a name, and a note's
	// identity is the one it was born under.)
	let errno = {
		let mut world = mount.world.mlock();
		let ino = world
			.lookup(ROOT_INO, "trip.md")
			.expect("the note is a file")
			.ino;
		world.truncate(ino, 0).expect("a truncate");
		world
			.write(ino, 0, b"# Trip\n\nferry at seven\n\nid: lusab_babad\n")
			.expect("a write");
		world
			.release(ino)
			.expect_err("a save claiming another note is refused")
	};
	assert_eq!(errno, libc::EPERM, "the save is where it is refused");

	// Nothing moved. The file's own bytes are its own — read the note, not
	// the buffer, which still holds the refused text the editor was told
	// about — and nothing was queued, so nothing goes to the owner at all.
	let world = mount.world.mlock();
	assert_eq!(
		world
			.tree
			.get(&id)
			.map(|note| note.value.clone())
			.as_deref(),
		Some(value.as_str()),
		"the refused save rewrote the note's bytes"
	);
	assert!(!world.is_dirty(&id), "a refused save queues nothing");
	drop(world);
	assert_eq!(mount.outbox.pending_count(), 0, "…and nothing rode");
	assert_eq!(
		on_the_node(&box_, &cookie, &id).as_deref(),
		Some(value.as_str()),
		"the owner never heard about a save nobody made"
	);

	// The limb that *does* save is untouched by any of it: the same note
	// committed cleanly after the refusal, with the same base it had.
	mount.edit("trip.md", "# Trip\n\nferry at six, then seven\n");
	assert!(
		until(PATIENCE, || mount.settled(&id)
			&& on_the_node(&box_, &cookie, &id).as_deref()
				== Some(
					claimed("# Trip\n\nferry at six, then seven\n", &id).as_str()
				)),
		"the note never took an honest save after the refusal; the box said:\n{}",
		box_.output()
	);
	mount.down();
}

/// **R9, end to end.** A note edited here and edited there ends up as one
/// note holding the last thing written — never two files, never a
/// manufactured fork. The in-crate test proves the world-side guard; this
/// proves the round trip it guards.
#[test]
fn an_edit_here_and_an_edit_there_converge_on_one_note() {
	let (box_, cookie, token) = a_node("converge");
	let scratch = TmpDir::new("mount_world", "converge");
	let mount = Mount::up(&box_, Some(token), &scratch.join("dacru"));

	// Ours first: born here, carried out, acked
	let id = mount.birth("cabin.md", "# Cabin\n\nkey under the mat\n");
	assert!(
		until(PATIENCE, || mount.settled(&id)),
		"the birth never landed; the box said:\n{}",
		box_.output()
	);
	assert_eq!(
		on_the_node(&box_, &cookie, &id).as_deref(),
		Some(claimed("# Cabin\n\nkey under the mat\n", &id).as_str())
	);

	// Theirs next: the same person on another device, same note
	let pot = claimed("# Cabin\n\nkey under the pot\n", &id);
	owner_writes(&box_, &cookie, &id, &pot);
	assert!(
		until(PATIENCE, || mount.bytes("cabin.md").as_deref()
			== Some(pot.as_str())),
		"the owner's edit never arrived; the mount holds {:?}",
		mount.bytes("cabin.md")
	);

	// Ours again, on top of theirs — the base moved, and the save rides the
	// version the mount now holds. The door stamps nothing: the text already
	// names its own note.
	let ferry = claimed("# Cabin\n\nkey under the pot, ferry at six\n", &id);
	mount.edit("cabin.md", "# Cabin\n\nkey under the pot, ferry at six\n");
	assert!(
		until(PATIENCE, || mount.settled(&id)
			&& on_the_node(&box_, &cookie, &id).as_deref()
				== Some(ferry.as_str())),
		"the two never converged: the node holds {:?}, the mount {:?}",
		on_the_node(&box_, &cookie, &id),
		mount.bytes("cabin.md")
	);

	// One note, one file, one id — three edits and nothing forked
	assert_eq!(mount.ids(), [id], "one note, not two");
	assert_eq!(mount.names(), [".by-id", "cabin.md"]);
	mount.down();
}

/// A cold start serves what the cache remembers, then converges on what
/// the node says: the note that moved re-fetched, the note that died swept
/// out of the world *and* the cache, and nine notes' round trips ridden in
/// windows of four (P8) rather than one at a time.
#[test]
fn a_cold_start_serves_the_cache_then_resyncs_what_moved() {
	let (box_, cookie, token) = a_node("cold");
	let scratch = TmpDir::new("mount_world", "cold");
	let data = scratch.join("dacru");

	// Nine notes the owner made elsewhere — more than one resync window
	for i in 0..9 {
		owner_births(&box_, &cookie, &format!("# Note {i}\n\nline for {i}\n"));
	}
	let first = Mount::up(&box_, Some(token.clone()), &data);
	assert!(
		until(PATIENCE, || first.ids().len() == 9),
		"the resync brought {} of 9 notes; the box said:\n{}",
		first.ids().len(),
		box_.output()
	);
	// P12: the resync leaves the count beside the cache, so a polled
	// `dacru status` can answer "how many notes are here" without parsing
	// every note in it. Spelled here the way `status` derives it.
	assert!(
		until(PATIENCE, || std::fs::read_to_string(
			paths::cache(&data).with_extension("count")
		)
		.is_ok_and(|v| v.trim() == "9")),
		"the resync never wrote the notes count beside the cache"
	);
	let by_title = |m: &Mount, title: &str| -> String {
		let world = m.world.mlock();
		world
			.tree
			.ids()
			.find(|id| world.tree.get(id).is_some_and(|n| n.title == title))
			.cloned()
			.unwrap_or_else(|| panic!("no note titled {title}"))
	};
	let moved = by_title(&first, "Note 3");
	let died = by_title(&first, "Note 7");
	first.down();

	// No waiting for the clock to turn over here, which this test used to
	// have to do. The resync asks "did `modified` move", and chunk keeps
	// that in whole seconds — so an edit made inside the same second as the
	// version the mount already holds carries the same number and reads as
	// fresh, forever. The mount now knows when it has that doubt (it landed
	// the note inside its own second) and writes it down beside the cache,
	// which is what makes the doubt survive the unmount below: the window
	// the second-resolution opens is exactly the one where nothing is
	// mounted to watch.

	// While nothing is mounted: one note edited, one deleted
	owner_writes(
		&box_,
		&cookie,
		&moved,
		&claimed("# Note 3\n\nline for 3, rewritten\n", &moved),
	);
	owner_deletes(&box_, &cookie, &died);

	// The cold start itself. Before any wire: what the cache remembers,
	// which is the tree as it stood — including the note that has since
	// died, because nobody has told us yet.
	let cache = Cache::open(paths::cache(&data)).expect("the cache the mount left");
	let yesterday = Arc::new(Mutex::new(World::new()));
	sync::prime(&yesterday, &cache);
	assert_eq!(
		yesterday.mlock().tree.len(),
		9,
		"a cold start serves yesterday's tree before the wire answers"
	);
	drop(cache);

	let second = Mount::up(&box_, Some(token), &data);
	assert!(
		until(PATIENCE, || second.ids().len() == 8),
		"the sweep never dropped the dead note: {} notes",
		second.ids().len()
	);
	assert!(
		!second.ids().contains(&died),
		"a note the node no longer lists is gone from the mount"
	);
	let held = |m: &Mount, id: &str| -> Option<String> {
		let world = m.world.mlock();
		world.tree.get(id).map(|n| n.value.clone())
	};
	assert!(
		until(PATIENCE, || held(&second, &moved)
			.is_some_and(|v| v.contains("rewritten"))),
		"the stale note was never re-asked for: {:?}",
		held(&second, &moved)
	);
	// The eight that are left are the eight the node has, and the mount
	// says so through *its own listing* — which is a second question, not
	// the same one. The sweep drops the dead note from the tree, and until
	// something rebuilds, `readdir` still offers the file: the resync used
	// to leave that gap open across every refresh round trip it had left to
	// make. Nothing is borrowed from the world here on purpose — a lock held
	// while this fails poisons it for the mount's own threads.
	let listed = second.names();
	let still_there = on_the_node(&box_, &cookie, &died).is_some();
	assert_eq!(
		listed.len(),
		9,
		"8 notes and `.by-id`, but the root lists {listed:?} (the dead one is \
		 {died}, which the node {})",
		match still_there {
			true => "still holds",
			false => "no longer holds",
		}
	);
	second.down();
	// Nothing is asserted about the *file* the cache lives in: it is a
	// projection, written on a beat (P2), and the loop that writes it turns
	// on events — a quiet mount can hold the last few seconds indefinitely
	// and lose them to a kill, which costs a colder start and nothing else.
}

/// A mount with no session says so where `dacru status` looks, and picks
/// up a `dacru login` typed in another terminal without a remount.
///
/// Two things nothing could reach before: the marker file and the root's
/// badge (`on_signed_out`), and the token poll that makes a mount notice
/// another process's login (`run`'s select loop).
#[test]
fn a_mount_with_no_session_says_so_and_picks_up_a_login() {
	let (box_, cookie, token) = a_node("login");
	let scratch = TmpDir::new("mount_world", "login");
	let data = scratch.join("dacru");
	owner_births(&box_, &cookie, "# Ferry\n\nsix o'clock\n");

	// Mounted before signing in — which `dacru mount` supports on purpose.
	// The token poll is the shipped 15s; dialed to a quarter second here,
	// on this process alone (nextest gives each test its own), and the
	// default is pinned in `dacru::sync`.
	// FIXME: Audit that the environment access only happens in single-threaded code.
	unsafe { std::env::set_var("DACRU_TOKEN_POLL_MS", "250") };
	let mount = Mount::up(&box_, None, &data);
	assert!(
		until(PATIENCE, || paths::signed_out(&data).exists()),
		"nothing marked the wall `dacru status` reads; the box said:\n{}",
		box_.output()
	);
	assert!(
		mount.world.mlock().signed_out.is_some(),
		"…and the mount itself knows, so the root can wear the badge"
	);
	assert!(
		mount.ids().is_empty(),
		"nobody's notes, because nobody asked"
	);

	// `dacru login <user>` in another terminal writes the token file; the
	// mount is watching it (TOKEN_POLL — dialed to 250ms for this suite,
	// shipped 15s), so this is the wait a person would really have.
	FileToken::new(paths::token(&data))
		.set(&token)
		.expect("the login writes the token");
	assert!(
		until(Duration::from_secs(5), || !paths::signed_out(&data)
			.exists()),
		"the mount never picked up the login"
	);
	assert!(
		until(PATIENCE, || mount.ids().len() == 1),
		"…and never asked for the notes it could suddenly see"
	);
	assert_eq!(
		mount.world.mlock().signed_out,
		None,
		"the badge comes off with the marker"
	);
	mount.down();
}

/// A name the wire moves out from under an open editor keeps resolving —
/// on disk, so it survives a crash, and gone on the clean way out.
///
/// This is the whole grace lifecycle end to end: the retitle arrives over
/// a real socket rather than being written into the tree by hand, the file
/// it leaves behind is read back by a fresh world (which is what a remount
/// after `kill -9` really does), and the clean unmount clears it.
#[test]
fn a_wire_retitle_leaves_a_grace_name_that_outlives_a_crash() {
	let (box_, cookie, token) = a_node("grace");
	let scratch = TmpDir::new("mount_world", "grace");
	let data = scratch.join("dacru");
	let mount = Mount::up(&box_, Some(token), &data);

	let id = mount.birth("trip.md", "# Trip\n\nferry at six\n");
	assert!(
		until(PATIENCE, || mount.settled(&id)),
		"the birth never landed; the box said:\n{}",
		box_.output()
	);
	let ino = mount
		.world
		.mlock()
		.lookup(ROOT_INO, "trip.md")
		.expect("the note is a file")
		.ino;

	// The owner retitles it from another device: line 1 is canon, so the
	// mount's name for it moves — and the old name has to keep working,
	// because somebody may have it open right now.
	owner_writes(
		&box_,
		&cookie,
		&id,
		&claimed("# Cabin\n\nferry at six\n", &id),
	);
	assert!(
		until(PATIENCE, || mount.names().contains(&"cabin.md".to_string())),
		"the retitle never arrived; the root lists {:?}",
		mount.names()
	);
	assert_eq!(
		mount.names(),
		[".by-id", "cabin.md"],
		"a listing shows the truth — the old name isn't in it"
	);
	assert_eq!(
		mount
			.world
			.mlock()
			.lookup(ROOT_INO, "trip.md")
			.map(|e| e.ino),
		Some(ino),
		"…but the editor's next save still finds the same note"
	);
	assert!(
		paths::grace(&data).exists(),
		"a grace name is on disk, or a crash loses every open editor's name"
	);

	// The crash: a fresh world over the same data dir, which is what the
	// next mount does. The name is back before the wire says anything.
	let after_crash = World::new();
	let after_crash = Arc::new(Mutex::new(after_crash));
	{
		let cache = Cache::open(paths::cache(&data)).expect("the cache");
		sync::prime(&after_crash, &cache);
	}
	after_crash.mlock().load_grace(paths::grace(&data));
	after_crash.mlock().rebuild();
	assert!(
		after_crash.mlock().lookup(ROOT_INO, "trip.md").is_some(),
		"the name a crash interrupted still resolves"
	);

	// The clean way out clears them: grace outlives a crash, not an unmount
	mount.down();
	assert!(
		!paths::grace(&data).exists(),
		"an unmount takes the leftover names with it"
	);
}
