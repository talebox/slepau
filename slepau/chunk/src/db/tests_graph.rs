//! The graph under contention, and the graph with a loop in it —
//! CHUNK-1, CHUNK-2 and CHUNK-4 (`docs/robustness_2026-09-06.md` §3.5,
//! decided §5-D2).
//!
//! These assert the promise, not the mechanism: a listing built while
//! someone else saves never panics and never poisons the DB; two walks in
//! opposite directions always finish; a loop in the data is refused at the
//! door and, if it is already on disk, survives boot as a dangling link.

use std::{
	collections::HashSet,
	sync::{
		Arc, RwLock,
		atomic::{AtomicBool, Ordering},
		mpsc,
	},
	thread,
	time::{Duration, Instant},
};

use common::utils::LockRecover;
use serde_json::json;

use super::{DB, def::DBData, graph::Graph};
use crate::{
	db::{
		chunk::{Chunk, ChunkId},
		mark::{ReadState, Reads},
		user_access::UserAccess,
		view::{ChunkView, ViewType},
	},
	test_env::{Fixture, note},
};

/// A note in the DB, built by the format's own door
/// ([`crate::test_env::note`]): parents in the block, a claim in the tail.
fn seed(db: &mut DB, fixture: &Fixture) -> ChunkId {
	let id = fixture.id();
	db.set_chunk(fixture.chunk("john"), "john").unwrap();
	id
}

/// A value for a note that already exists, in the format of record
fn edit(id: ChunkId, title: &str) -> Fixture { note(title).under(id) }

/// Runs `f` on its own thread and says whether it finished inside
/// `deadline` — the shape that turns a deadlock into a failed assertion
/// instead of a hung test binary.
fn within(deadline: Duration, f: impl FnOnce() + Send + 'static) -> bool {
	let (tx, rx) = mpsc::channel();
	thread::spawn(move || {
		f();
		tx.send(()).ok();
	});
	rx.recv_timeout(deadline).is_ok()
}

/// **CHUNK-1: a save under a listing is an ordinary moment, not a
/// service death.** One writer keeps re-parenting a note while several
/// readers build the parent's views the way the socket does — the list
/// fetched under the DB guard, every view built after it is dropped. Not
/// one panic, the DB is not poisoned afterwards, and every subtree a
/// reader got is consistent with itself.
#[test]
fn a_writer_relinking_under_a_listing_never_panics() {
	let mut db = DB::default();
	let id_p = seed(&mut db, &note("Parent"));
	let id_q = seed(&mut db, &note("Other parent"));
	for i in 0..4 {
		seed(&mut db, &note(&format!("Child {i}")).parent(id_p));
	}
	let id_c = seed(&mut db, &note("Moving child").parent(id_p));
	let db = Arc::new(RwLock::new(db));
	let stop = Arc::new(AtomicBool::new(false));

	let writer = {
		let (db, stop) = (db.clone(), stop.clone());
		thread::spawn(move || {
			let mut n = 0u32;
			while !stop.load(Ordering::Relaxed) {
				let target = if n.is_multiple_of(2) { id_p } else { id_q };
				n += 1;
				db.wlock()
					.set_chunk(
						edit(id_c, "Moving child")
							.parent(target)
							.body(&format!("save {n}\n"))
							.chunk("john"),
						"john",
					)
					.unwrap();
			}
		})
	};
	let readers: Vec<_> = (0..4)
		.map(|_| {
			let (db, stop) = (db.clone(), stop.clone());
			thread::spawn(move || {
				while !stop.load(Ordering::Relaxed) {
					// The notes listing: the snapshot under the guard, views after it
					let snap = db.rlock().snapshot();
					let views: Vec<ChunkView> = snap
						.get_chunks("john")
						.iter()
						.map(|v| ChunkView::from((&*snap, v, "john", ViewType::Well)))
						.collect();
					assert!(views.len() >= 6);
					// The well: the parent's subtree, one level down
					let snap = db.rlock().snapshot();
					let root = snap.get_chunk(id_p, "john").unwrap();
					let tree = snap.subtree(
						Some(&root),
						&"john".into(),
						&|v| v,
						&|v| json!(ChunkView::from((&*snap, v, "john", ViewType::Well))),
						1,
					);
					let listed = tree.1.as_ref().map(|c| c.len()).unwrap_or(0);
					assert_eq!(
						tree.0["children"].as_u64().map(|n| n as usize),
						Some(listed),
						"the root's child count and the children listed under it disagree: {tree:?}"
					);
					assert!(
						(4..=5).contains(&listed),
						"{listed} children under the parent"
					);
				}
			})
		})
		.collect();

	thread::sleep(Duration::from_millis(700));
	stop.store(true, Ordering::Relaxed);
	let writer = writer.join();
	let readers: Vec<_> = readers.into_iter().map(|r| r.join()).collect();
	assert!(writer.is_ok(), "the writer panicked");
	assert!(
		readers.iter().all(|r| r.is_ok()),
		"{} reader(s) panicked",
		readers.iter().filter(|r| r.is_err()).count()
	);
	assert!(
		db.read().is_ok(),
		"the DB lock is poisoned — every handler dies"
	);
	assert!(db.write().is_ok());
}

/// **CHUNK-2: two walks in opposite directions always finish.** A save on
/// the bottom of an `X -> C -> P` chain climbs to its parents while a
/// view of the top descends to its children. With a lock per note that
/// was an ABBA deadlock waiting for its moment; under a snapshot there is
/// nothing to wait on, and this pins that with a deadline.
#[test]
fn an_edit_climbing_against_a_view_descending_completes() {
	let mut db = DB::default();
	let id_p = seed(&mut db, &note("P"));
	let id_c = seed(&mut db, &note("C").parent(id_p));
	let id_x = seed(&mut db, &note("X").parent(id_c));
	let db = Arc::new(RwLock::new(db));

	let finished = within(Duration::from_secs(5), move || {
		let started = Instant::now();
		let run_for = Duration::from_millis(500);
		let up = {
			let db = db.clone();
			thread::spawn(move || {
				let mut n = 0u32;
				while started.elapsed() < run_for {
					n += 1;
					db.wlock()
						.set_chunk(
							edit(id_x, "X")
								.parent(id_c)
								.body(&format!("save {n}\n"))
								.chunk("john"),
							"john",
						)
						.unwrap();
				}
			})
		};
		let down = {
			let db = db.clone();
			thread::spawn(move || {
				while started.elapsed() < run_for {
					let snap = db.rlock().snapshot();
					let p = snap.get_chunk(id_p, "john").unwrap();
					let view = ChunkView::from((&*snap, &p, "john", ViewType::Well));
					assert_eq!(view.children, Some(1));
				}
			})
		};
		up.join().unwrap();
		down.join().unwrap();
	});
	assert!(finished, "the climb and the descent waited on each other");
}

/// **CHUNK-4: a loop is refused at the door, and both notes live on.**
/// The reachable shape: a note names a parent that doesn't exist yet (a
/// client-minted id, a journal replayed out of order, a restore), the
/// parent arrives, and then the parent is pointed back at the child.
/// `A -> B` on top of `B -> A` is refused with an error — not accepted and
/// left for the next boot to choke on. What was saved still reboots.
#[test]
fn a_loop_is_refused_and_both_notes_survive() {
	let mut db = DB::default();
	let id_a = ChunkId::default();
	let b_fixture = note("B").parent(id_a);
	let id_b = seed(&mut db, &b_fixture);
	// A arrives after the note that names it, and the link resolves then —
	// not on the next boot
	db.set_chunk(note("A").under(id_a).chunk("john"), "john")
		.unwrap();
	let b = db.get_chunk(id_b, "john").unwrap();
	assert_eq!(
		ChunkView::from((&*db, &b, "john", ViewType::Edit)).parents,
		Some(1),
		"B's link to A works the moment A exists"
	);

	let refused = db.set_chunk(edit(id_a, "A").parent(id_b).chunk("john"), "john");
	assert!(
		refused.is_err(),
		"A -> B closes a loop with B -> A and must be refused"
	);

	// Nothing was lost on either side
	assert_eq!(
		db.get_chunk(id_a, "john").unwrap().chunk().value,
		note("A").under(id_a).value()
	);
	assert_eq!(
		db.get_chunk(id_b, "john").unwrap().chunk().value,
		b_fixture.value()
	);
	// A one-level loop is refused the same way
	assert!(
		db.set_chunk(edit(id_b, "B").parent(id_b).chunk("john"), "john")
			.is_err()
	);

	// And the box comes back up from what it saved
	let saved = serde_json::to_string(&db).unwrap();
	let again: DB = serde_json::from_str(&saved).unwrap();
	assert_eq!(again.get_chunks("john").len(), 2);
	let b = again.get_chunk(id_b, "john").unwrap();
	assert_eq!(
		ChunkView::from((&*again, &b, "john", ViewType::Edit)).parents,
		Some(1),
		"B -> A survived the reboot"
	);
	let (_, cut) = Graph::build(DBData::from(&again).chunks);
	assert!(cut.is_empty(), "nothing to cut: the loop never landed");
}

/// **CHUNK-4: a loop already on disk boots.** Old data — or two boxes
/// merging — can hold `A -> B` and `B -> A`. Boot keeps every note's words
/// verbatim, cuts exactly one link so the graph is a tree again, and says
/// so in vreji. Never a panic, never a refusal to boot.
#[test]
fn a_persisted_loop_boots_with_one_link_cut_and_a_record() {
	let since = common::test_env::own_home_since();
	let (a, b, c) = (
		ChunkId::from(101u32),
		ChunkId::from(102u32),
		ChunkId::from(103u32),
	);
	let record = |id: ChunkId, value: String| json!({"id": id.to_quint(), "value": value, "owner": "john", "created": 1, "modified": 1});
	let fixture = json!({
		"chunks": [
			record(a, note("A").under(a).parent(b).value()),
			record(b, note("B").under(b).parent(a).value()),
			// A note naming itself: the other loop stored data can hold
			record(c, note("C").under(c).parent(c).value()),
		]
	})
	.to_string();

	let db: DB = serde_json::from_str(&fixture).unwrap();

	// Every word is where it was
	let value = |id: ChunkId| db.get_chunk(id, "john").unwrap().chunk().value.clone();
	assert_eq!(value(a), note("A").under(a).parent(b).value());
	assert_eq!(value(b), note("B").under(b).parent(a).value());
	assert_eq!(value(c), note("C").under(c).parent(c).value());

	// One link of the pair is cut, the other stands; the self-link is
	// dangling
	let parents = |id: ChunkId| {
		let chunk = db.get_chunk(id, "john").unwrap();
		ChunkView::from((&*db, &chunk, "john", ViewType::Edit))
			.parents
			.unwrap()
	};
	assert_eq!(
		parents(a) + parents(b),
		1,
		"exactly one side of the loop stands"
	);
	assert_eq!(parents(c), 0);
	let records = || serde_json::from_str::<DBData>(&fixture).unwrap().chunks;
	let (_, cut) = Graph::build(records());
	assert_eq!(cut.len(), 2, "one cut per loop: {cut:?}");
	// The same data cuts the same link every boot
	assert_eq!(Graph::build(records()).1, cut);

	// A listing walks it without looping
	let tree = db.subtree(
		None,
		&"john".into(),
		&|v| v,
		&|v| json!(ChunkView::from((&*db, v, "john", ViewType::Well))),
		3,
	);
	let roots = tree.1.unwrap();
	assert_eq!(
		roots.len(),
		2,
		"the surviving parent and the self-linker are roots"
	);

	// And the box said so
	let cuts = common::test_env::node_logged_since("chunk_cycle_cut", since);
	assert!(
		cuts.len() >= 2,
		"one record per cut link (the pair and the self-link): {cuts:?}"
	);
	let named: HashSet<u64> = cuts.iter().map(|r| r[0]).collect();
	assert!(named.contains(&u64::from(c.inner())));

	// Nothing was rewritten on the way in: the shape it would write back is
	// the one it read
	let back = serde_json::to_value(&db).unwrap();
	assert_eq!(back["chunks"].as_array().unwrap().len(), 3);
}

/// **A loop already on disk doesn't hold its notes hostage.** Boot cut one
/// side. A body edit on either side lands and moves no link — cut ones
/// included, since a save that leaves line 1's parents alone made no new
/// link. A restore lands, the older name still dangling. The moment one
/// side lets go, the other's name resolves without a reboot. And the loop
/// can't be rebuilt the long way round through the dangling name.
#[test]
fn a_cut_loop_lets_body_edits_and_restores_land_and_stays_cut() {
	let (a, b) = (ChunkId::from(111u32), ChunkId::from(112u32));
	let record = |id: ChunkId, value: String| json!({"id": id.to_quint(), "value": value, "owner": "john", "created": 1, "modified": 1});
	let fixture = json!({
		"chunks": [
			record(a, note("A").under(a).parent(b).value()),
			record(b, note("B").under(b).parent(a).value()),
		]
	})
	.to_string();
	let mut db: DB = serde_json::from_str(&fixture).unwrap();
	let parents = |db: &DB, id: ChunkId| {
		let chunk = db.get_chunk(id, "john").unwrap();
		ChunkView::from((&**db, &chunk, "john", ViewType::Edit))
			.parents
			.unwrap()
	};
	assert_eq!(
		(parents(&db, a), parents(&db, b)),
		(1, 0),
		"boot cut B's side"
	);

	// Body edits on both sides land, and move no link
	db.set_chunk(
		edit(a, "A").parent(b).body("more words\n").chunk("john"),
		"john",
	)
	.unwrap();
	db.set_chunk(
		edit(b, "B").parent(a).body("more words\n").chunk("john"),
		"john",
	)
	.expect("a body edit never trips on a loop it didn't make");
	assert_eq!((parents(&db, a), parents(&db, b)), (1, 0));

	// A restore lands, the older name still dangling
	db.del_chunk(HashSet::from([a]), "john").unwrap();
	assert_eq!(parents(&db, b), 0);
	db.restore_chunk(a, 0, "john")
		.expect("a restore lands even where the pair loops");
	assert_eq!((parents(&db, a), parents(&db, b)), (1, 0));

	// A lets go: B's name resolves at once, no reboot
	db.set_chunk(note("A").under(a).chunk("john"), "john")
		.unwrap();
	assert_eq!((parents(&db, a), parents(&db, b)), (0, 1));

	// …and the loop can't come back the long way round: A -> N -> B while
	// B names A
	let id_n = seed(&mut db, &note("N").parent(b));
	assert!(
		db.set_chunk(edit(a, "A").parent(id_n).chunk("john"), "john")
			.is_err(),
		"A -> N -> B -> A is a loop"
	);
	assert_eq!(
		(parents(&db, a), parents(&db, b)),
		(0, 1),
		"the refusal changed nothing"
	);
}

// ── the read is per note (docs/notes.md, "What is new for me") ──────────
//
// The rule the owner's ruling pins: listing a note is not reading it, only
// opening it is, and a note is judged by its own id against the second that
// member saw of *that* note — never against one island-wide watermark.

/// A note with a hand-set clock and owner — the fixture reads `get_secs()`
/// once at birth, and these cells need two notes in one second, an edit
/// after a read, and a note a member may not read.
fn stamped(
	id: ChunkId,
	title: &str,
	modified: u64,
	owner: &str,
	parents: &[ChunkId],
) -> Chunk {
	let fixture = note(title).under(id).parents(parents);
	Chunk {
		id,
		value: fixture.value(),
		owner: owner.into(),
		created: modified,
		modified,
	}
}

/// A DB holding exactly those notes.
fn world(chunks: Vec<Chunk>) -> DB {
	DB::from(DBData {
		chunks,
		..Default::default()
	})
}

/// One row as the socket builds it, with `reads` riding.
fn row(db: &DB, id: ChunkId, user: &str, kind: ViewType, reads: &ReadState) -> ChunkView {
	ChunkView::from((
		&**db,
		&db.get_chunk(id, user).unwrap(),
		user,
		kind,
		Some(reads),
	))
}

/// **The owner's exact scenario, closed**: two notes shared in one second,
/// and reading one no longer hides the other. A whole-island `u64` mark
/// could name only one second, so opening the newer raised the place past
/// its sibling and the sibling was missed for ever.
#[test]
fn two_notes_in_one_second_read_one_leaves_the_other_unread() {
	let (p, a, b) = (
		ChunkId::from(201u32),
		ChunkId::from(202u32),
		ChunkId::from(203u32),
	);
	let db = world(vec![
		stamped(p, "P", 100, "john", &[]),
		stamped(a, "A", 100, "john", &[p]),
		stamped(b, "B", 100, "john", &[p]),
	]);
	let ua: UserAccess = "john".into();
	let mut reads = Reads::default();
	assert!(
		reads.raise("john", a, 100),
		"john opened A, at the second both share"
	);
	let state = reads.state("john", None);
	assert!(!db.unread(a, &ua, &state), "the note john opened is read");
	assert!(
		db.unread(b, &ua, &state),
		"the one he did not is still unread — the own-island second can't hide it"
	);
	assert!(
		db.unread(p, &ua, &state),
		"the parent still reports an unread descendant"
	);
}

/// **Listing a note is not reading it.** Opening the parent leaves every
/// child it drew unread, and only opening the child clears it — the other
/// half of the owner's ruling.
#[test]
fn opening_the_parent_leaves_the_child_unread_and_opening_the_child_clears_it() {
	let (p, c) = (ChunkId::from(211u32), ChunkId::from(212u32));
	let db = world(vec![
		stamped(p, "P", 50, "john", &[]),
		stamped(c, "C", 100, "john", &[p]),
	]);
	let ua: UserAccess = "john".into();
	let mut reads = Reads::default();
	assert!(reads.raise("john", p, 50), "the parent was opened");
	let state = reads.state("john", None);
	assert!(
		db.unread(c, &ua, &state),
		"the child is still unread after the parent was opened"
	);
	assert!(db.unread(p, &ua, &state), "and the parent's row says so");
	assert!(reads.raise("john", c, 100), "the child was opened");
	let state = reads.state("john", None);
	assert!(!db.unread(c, &ua, &state));
	assert!(!db.unread(p, &ua, &state), "the subtree is clean now");
}

/// **A note edited after being read is unread again** — the whole reason a
/// read's value is the second seen and not the id alone: a chunk note is
/// edited in place, where a tavla node is immutable.
#[test]
fn a_note_edited_after_being_read_is_unread_again() {
	let x = ChunkId::from(221u32);
	let ua: UserAccess = "john".into();
	let mut reads = Reads::default();
	reads.raise("john", x, 100);
	let state = reads.state("john", None);
	let before = world(vec![stamped(x, "X", 100, "john", &[])]);
	assert!(!before.unread(x, &ua, &state), "read at the second seen");
	let after = world(vec![stamped(x, "X", 200, "john", &[])]);
	assert!(
		after.unread(x, &ua, &state),
		"an edit after the read bolds it again"
	);
}

/// **The `well`/`notes` row answers for its whole subtree** — `true` for a
/// parent with an unread descendant, `false` for a clean one — and absent
/// when no member's read state rides the view (a shared echo).
#[test]
fn a_row_is_unread_for_a_parent_with_an_unread_descendant() {
	let (p, c) = (ChunkId::from(231u32), ChunkId::from(232u32));
	let db = world(vec![
		stamped(p, "P", 50, "john", &[]),
		stamped(c, "C", 100, "john", &[p]),
	]);
	let mut reads = Reads::default();
	reads.raise("john", p, 50);
	let state = reads.state("john", None);
	assert_eq!(
		row(&db, p, "john", ViewType::Well, &state).unread,
		Some(true),
		"the well row has news below it"
	);
	assert_eq!(
		row(&db, p, "john", ViewType::Notes, &state).unread,
		Some(true),
		"and so does the notes row home's gear folds"
	);
	assert_eq!(
		row(&db, c, "john", ViewType::Well, &state).unread,
		Some(true),
		"the child itself is unread"
	);
	assert_eq!(
		row(&db, c, "john", ViewType::Edit, &state).unread,
		Some(true),
		"opening it is what clears it, so the editor row says unread"
	);

	reads.raise("john", c, 100);
	let state = reads.state("john", None);
	assert_eq!(
		row(&db, p, "john", ViewType::Well, &state).unread,
		Some(false),
		"a clean subtree is false"
	);
	assert_eq!(
		row(&db, c, "john", ViewType::Notes, &state).unread,
		Some(false)
	);
	// No read state rides a shared echo: absent, not `false`.
	assert_eq!(
		ChunkView::from((
			&*db,
			&db.get_chunk(p, "john").unwrap(),
			"john",
			ViewType::Well,
		))
		.unread,
		None
	);
}

/// **A note the member may not read is never counted** — the walk is
/// permission-filtered like every other view field, so an unreadable
/// descendant cannot make its parent look unread, and the note itself
/// answers `false` asked of a member who cannot open it.
#[test]
fn a_note_the_member_may_not_read_is_never_counted() {
	let (p, c) = (ChunkId::from(241u32), ChunkId::from(242u32));
	// C is anna's, shared with nobody; p is john's and names C as a child.
	let db = world(vec![
		stamped(p, "P", 50, "john", &[]),
		stamped(c, "C", 9999, "anna", &[p]),
	]);
	let ua: UserAccess = "john".into();
	// john has opened p, so p itself is read; only the filtered child could
	// make it look unread, and it must not.
	let mut reads = Reads::default();
	reads.raise("john", p, 50);
	let state = reads.state("john", None);
	assert!(
		!db.unread(p, &ua, &state),
		"a descendant john may not read is not counted"
	);
	assert!(
		!db.unread(c, &ua, &state),
		"nor is the note itself, asked of john"
	);
}
