use std::collections::HashSet;

use common::utils::{DbError, fnv1a};
use serde_json::{Value, json};

use super::{DB, GraphView, dbchunk::DBChunk};
use crate::db::{
	chunk::Chunk,
	view::{ChunkId, ChunkView, ViewType},
};

/// What line 1 gives a chunk: `(title, parents)`, straight from `extract`
fn extracted(value: &str) -> (Option<String>, HashSet<String>) {
	let c: DBChunk = value.into();
	(
		c.get_prop::<String>("title"),
		c.get_prop::<HashSet<String>>("parents").unwrap_or_default(),
	)
}

/// The title regex, before and after the hyphen amnesty: everything that
/// parsed keeps parsing to the same two captures.
#[test]
fn extract_unchanged_shapes() {
	// Plain title
	assert_eq!(extracted("# Notes\n"), (Some("Notes".into()), [].into()));
	// The three arrow spellings
	for arrow in ["->", "=>", ">"] {
		assert_eq!(
			extracted(&format!("# Trip {arrow} losab_barub\n")),
			(Some("Trip".into()), ["losab_barub".into()].into()),
			"arrow '{arrow}'"
		);
	}
	// Multi-parent comma list
	assert_eq!(
		extracted("# Trip -> losab_barub, fasib_gonad\n"),
		(
			Some("Trip".into()),
			["losab_barub".into(), "fasib_gonad".into()].into()
		)
	);
	// Trailing spaces never reach the title
	assert_eq!(extracted("# Notes   \n"), (Some("Notes".into()), [].into()));
	// `\w` keeps titles non-empty
	assert_eq!(extracted("#  \n"), (None, [].into()));
}

/// The hyphen amnesty: dashes are title characters now, everywhere short
/// of an actual arrow.
#[test]
fn extract_titles_with_hyphens() {
	assert_eq!(
		extracted("# E-mail drafts\n"),
		(Some("E-mail drafts".into()), [].into())
	);
	assert_eq!(
		extracted("# 2024-08 log\n"),
		(Some("2024-08 log".into()), [].into())
	);
	// A spaced dash is not an arrow
	assert_eq!(extracted("# A - B\n"), (Some("A - B".into()), [].into()));
	// A title may end in punctuation — conflict copies depend on it
	assert_eq!(
		extracted("# Notes (babab_dabab)\n"),
		(Some("Notes (babab_dabab)".into()), [].into())
	);
	// A dashed title with parents keeps both captures
	assert_eq!(
		extracted("# E-mail drafts -> losab_barub\n"),
		(Some("E-mail drafts".into()), ["losab_barub".into()].into())
	);
}

/// Still refused, on purpose: `>` and `=` stay reserved, a trailing dash
/// is not a title, and parents must be proquints.
#[test]
fn extract_still_refuses() {
	// Trailing dash
	assert_eq!(extracted("# Foo -\n"), (None, [].into()));
	// Prose arrows: `>` stays reserved, as does `=`
	assert_eq!(extracted("# A->B notes\n"), (None, [].into()));
	assert_eq!(extracted("# A=>B notes\n"), (None, [].into()));
	// Parents that aren't proquints refuse the whole line
	assert_eq!(extracted("# Trip -> hello\n"), (None, [].into()));
}

#[test]
fn delete() {
	let mut db = DB::default();

	let c_notes: DBChunk = "# Notes\n".into();
	let id_notes = c_notes.chunk().id;
	assert!(db.set_chunk(c_notes, "john").is_ok());
	assert_eq!(
		db.del_chunk([id_notes].into(), "john"),
		Ok(HashSet::from(["john".into()]))
	);
}
#[test]
fn sharing() {
	let mut db = DB::default();

	let c_notes: DBChunk = "# Notes\nshare: poca w, nina a".into();
	println!("{:?}", c_notes.props());
	let id_notes = c_notes.chunk().id;
	assert!(db.set_chunk(c_notes, "john").is_ok());

	assert_eq!(
		db.set_chunk(
			(id_notes, "# Notes\nHello :)\nshare: poca w, nina a").into(),
			"poca"
		),
		Ok(HashSet::default())
	);
	assert!(
		db.set_chunk((id_notes, "# Notes\nshare: poca w, nina r").into(), "poca")
			.is_err()
	);
	// let c_notes: DBChunk = "# Notes\nHello :)\nshare: poca w, nina a".into();
	// println!("{:?}", c_notes.props());
	assert!(
		db.set_chunk(
			(id_notes, "# Notes\nHello :)\nshare: poca w, nina a").into(),
			"nina"
		)
		.is_ok()
	);
	assert!(
		db.set_chunk(
			(id_notes, "# Notes\nHello :)\nshare: nina a").into(),
			"nina"
		)
		.is_ok()
	);
	assert!(
		db.set_chunk(
			(id_notes, "# Notes\nHello :)\nshare: poca rnina a").into(),
			"nina"
		)
		.is_err()
	); // Errors out because nina would be deleting her own admin access
	assert!(
		db.set_chunk(
			(id_notes, "# Notes\nHello :)\nshare: poca r,nina a").into(),
			"nina"
		)
		.is_ok()
	);
	assert!(db.del_chunk(HashSet::from([id_notes]), "nina").is_ok()); // Nina can delete as well
}
// Make sure users can't see public documents in their views
#[test]
fn visibility() {
	let mut db = DB::default();

	// John creates a chunk
	let c_notes: DBChunk = "# Notes\nshare: public a, public r".into();
	let id_notes = c_notes.chunk().id;
	assert!(db.set_chunk(c_notes, "john").is_ok());
	{
		// Test visibility

		assert_eq!(db.get_chunks("nina").len(), 0); // Nina can't see anything
		assert_eq!(db.get_chunks("john").len(), 1); // John can see his own
		assert_eq!(db.get_chunks("public").len(), 0); // Public can't see anything

		assert_eq!(
			db.subtree(
				None,
				&"nina".into(),
				&|v| v,
				&|v| json!(ChunkId::from(v)),
				1
			),
			GraphView(Value::Null, Some(vec![]))
		); // Nina can't see anything
		assert_eq!(
			db.subtree(
				None,
				&"john".into(),
				&|v| v,
				&|v| json!(ChunkId::from(v)),
				1
			),
			GraphView(Value::Null, Some(vec![GraphView(json!(id_notes), None)]))
		); // John can see his own
		assert_eq!(
			db.subtree(
				None,
				&"public".into(),
				&|v| v,
				&|v| json!(ChunkId::from(v)),
				1
			),
			GraphView(Value::Null, None)
		); // Public can't see anything
	}

	// Public tries creating a chunk but is denied
	let c_notes: DBChunk = "# Notes 2\nshare: public a, john a".into();
	assert!(db.set_chunk(c_notes, "public").is_err());
	// Nina creates a chunk, giving john admin access
	let c_notes: DBChunk = "# Notes 2\nshare: public a, john a".into();
	let id_notes2 = c_notes.chunk().id;
	assert!(db.set_chunk(c_notes, "nina").is_ok());

	{
		// Test visibility

		assert_eq!(db.get_chunks("nina").len(), 1);
		assert_eq!(db.get_chunks("john").len(), 2);
		assert_eq!(db.get_chunks("public").len(), 0); // Public can't see anything

		assert_eq!(
			db.subtree(
				None,
				&"nina".into(),
				&|v| v,
				&|v| json!(ChunkId::from(v)),
				1
			),
			GraphView(Value::Null, Some(vec![GraphView(json!(id_notes2), None)]))
		);
		assert_eq!(
			db.subtree(
				None,
				&"john".into(),
				&|v| v,
				&|v| json!(ChunkId::from(v)),
				1
			)
			.1
			.unwrap()
			.len(),
			2
		);
		assert_eq!(
			db.subtree(
				None,
				&"public".into(),
				&|v| v,
				&|v| json!(ChunkId::from(v)),
				1
			),
			GraphView(Value::Null, None)
		); // Public can't see anything
	}

	// Nina creates another chunk, giving john also admin access
	let c_notes: DBChunk = format!("# Notes 3 -> {id_notes2}\nshare: public a, john a")
		.as_str()
		.into();

	let id_notes3 = c_notes.chunk().id;
	assert!(db.set_chunk(c_notes, "nina").is_ok());

	{
		// Test visibility

		assert_eq!(db.get_chunks("nina").len(), 2);
		assert_eq!(db.get_chunks("john").len(), 3);
		assert_eq!(db.get_chunks("public").len(), 0); // Public can't see anything

		assert_eq!(
			db.subtree(
				None,
				&"nina".into(),
				&|v| v,
				&|v| json!(ChunkId::from(v)),
				1
			),
			GraphView(Value::Null, Some(vec![GraphView(json!(id_notes2), None)]))
		);
		assert_eq!(
			db.subtree(
				None,
				&"nina".into(),
				&|v| v,
				&|v| json!(ChunkId::from(v)),
				2
			),
			GraphView(
				Value::Null,
				Some(vec![GraphView(
					json!(id_notes2),
					Some(vec![GraphView(json!(id_notes3), None)])
				)])
			)
		);
		assert_eq!(
			db.subtree(
				None,
				&"john".into(),
				&|v| v,
				&|v| json!(ChunkId::from(v)),
				1
			)
			.1
			.unwrap()
			.len(),
			2
		);
		assert_eq!(
			db.subtree(
				None,
				&"public".into(),
				&|v| v,
				&|v| json!(ChunkId::from(v)),
				1
			),
			GraphView(Value::Null, None)
		); // Public can't see anything
	}
}
/// Create a "Notes"
/// Modify "Notes" 10 sec after
/// Assert that Modify is 10 sec after Created.
#[test]
fn created_modified() {
	let mut db = DB::default();

	let c_notes: DBChunk = "# Notes\n".into();
	let cre_notes = c_notes.chunk().created;

	let id_notes = c_notes.chunk().id;
	db.set_chunk(c_notes, "john").unwrap();

	let mut c_notes: Chunk = (id_notes, "# Notes\n").into();
	c_notes.created += 10;
	c_notes.modified += 10;
	let mod_notes = c_notes.modified;
	db.set_chunk(c_notes.into(), "john").unwrap();

	let notes = db.get_chunk(id_notes, "john").unwrap();
	assert_eq!(notes.chunk().created, cre_notes);
	assert_eq!(notes.chunk().modified, mod_notes);

	let view = ChunkView::from((&*db, &notes, "john", ViewType::Edit));
	assert_eq!(view.created, Some(cre_notes));
	assert_eq!(view.modified, Some(mod_notes));
}
/// Create a "Notes"
/// Create a "Note1 -> Notes" with modified 10 sec after
/// Assert that Dynamic Modified on Notes = Note1's modify time (10 sec after)
#[test]
fn dynamic_modified() {
	let mut db = DB::default();
	let c_notes: DBChunk = "# Notes\n".into();
	let mod_notes = c_notes.chunk().modified;
	let id_notes = c_notes.chunk().id;
	db.set_chunk(c_notes, "john").unwrap();

	let mut chunk_note1: Chunk = format!("# Note 1 -> {}\n", &id_notes).as_str().into();
	let mod_note1 = mod_notes + 10;
	chunk_note1.modified = mod_note1;
	let c_note1 = DBChunk::from(chunk_note1);
	let _id_note1 = c_note1.chunk().id;

	assert!(db.set_chunk(c_note1, "john").is_ok());

	assert_eq!(db.modified_dynamic(id_notes, &"john".into()), mod_note1);
}
#[test]
fn well() {
	let mut db = DB::default();

	let c_notes: DBChunk = "# Notes\n".into();
	let id_notes = c_notes.chunk().id;
	assert_eq!(
		db.set_chunk(c_notes, "john"),
		Ok(HashSet::from(["john".into()])),
		"users_to_notify should be 1 'john'"
	);

	let c_note1 = DBChunk::from(format!("# Note 1 -> {id_notes}\n").as_str());
	let _id_note1 = c_note1.chunk().id;
	assert!(db.set_chunk(c_note1, "john").is_ok());

	let _all: Vec<ChunkView> = db
		.get_chunks("john")
		.iter()
		.map(|v| ChunkView::from((&*db, v, "john")))
		.collect();

	let subtree = db.subtree(
		None,
		&"john".into(),
		&|v| v,
		&|v| json!(ChunkId::from(v)),
		2,
	);
	// println!("{subtree:?}");
	assert_eq!(
		subtree.1.unwrap().len(),
		1,
		"Children should be 1 as john has 1 chunk without parents"
	);

	let subtree = db.subtree(
		db.get_chunk(id_notes, "john").as_ref(),
		&"john".into(),
		&|v| v,
		&|v| json!(ChunkId::from(v)),
		2,
	);
	// println!("{subtree:?}");
	assert_eq!(
		subtree.1.unwrap().len(),
		1,
		"Children should be 1 as x has 1 chunk without parents"
	);
}
#[test]
fn circular() {
	let mut db = DB::default();

	let c_notes: DBChunk = "# Notes\n".into();
	let id_notes = c_notes.chunk().id;
	// Add '# Notes\n' john
	assert!(db.set_chunk(c_notes, "john").is_ok());

	let c_note1 = DBChunk::from(format!("# Note 1 -> {id_notes}\n").as_str());
	let id_note1 = c_note1.chunk().id;
	assert!(db.set_chunk(c_note1, "john").is_ok());

	assert!(
		db.set_chunk(
			(id_notes, &*format!("# Notes -> {}\n", &id_notes)).into(),
			"john"
		)
		.is_err(),
		"Chunk links to itself, A -> A, it should fail."
	);
	assert!(
		db.set_chunk(
			(id_notes, &*format!("# Notes -> {}\n", &id_note1)).into(),
			"john"
		)
		.is_err(),
		"Chunk links circurlarly, A -> B -> A, it should fail."
	);

	let c_note2 = DBChunk::from(format!("# Note 2 -> {id_note1}\n").as_str());
	let id_note2 = c_note2.chunk().id;
	assert!(db.set_chunk(c_note2, "john").is_ok());

	assert!(
		db.set_chunk(
			(id_notes, format!("# Notes -> {id_note2}\n").as_str()).into(),
			"sara"
		)
		.is_err(),
		"Chunk links circurlarly, A -> C -> B -> A, it should fail."
	);
}

/// The public read tier: a link works, and nothing else does.
///
/// `visibility` above pins what `public` can *never* see; this pins the
/// one thing it can, so the two together are the whole rule.
#[test]
fn public_reads_a_shared_chunk_by_id_and_nothing_else() {
	let mut db = DB::default();

	let shared: DBChunk = "# Public\nHello world\nshare: public r".into();
	let id_shared = shared.chunk().id;
	assert!(db.set_chunk(shared, "john").is_ok());

	let private: DBChunk = "# Private\nnot for you".into();
	let id_private = private.chunk().id;
	assert!(db.set_chunk(private, "john").is_ok());

	// The link works
	assert!(
		db.get_chunk(id_shared, "public").is_some(),
		"a chunk shared with public reads logged-out"
	);
	assert!(
		db.get_chunk_public(id_shared).is_some(),
		"and the tier's own function agrees"
	);

	// Everything else doesn't
	assert!(
		db.get_chunk(id_private, "public").is_none(),
		"a private chunk stays private to a logged-out reader"
	);
	assert!(db.get_chunk_public(id_private).is_none());
	assert_eq!(
		db.get_chunks("public").len(),
		0,
		"there is no listing: a public page doesn't put its chunk in a view"
	);
	assert_eq!(
		db.subtree(
			None,
			&"public".into(),
			&|v| v,
			&|v| json!(ChunkId::from(v)),
			1
		),
		GraphView(Value::Null, None),
		"and no graph to walk from it"
	);
}

/// Owning the link is not owning the note.
#[test]
fn public_cannot_write_a_chunk_it_can_read() {
	let mut db = DB::default();

	// `public a` is the most access a chunk can hand out, and it still
	// isn't write access for a logged-out visitor
	let shared: DBChunk = "# Public\nshare: public a".into();
	let id = shared.chunk().id;
	assert!(db.set_chunk(shared, "john").is_ok());
	assert!(db.get_chunk(id, "public").is_some());

	assert!(
		db.set_chunk((id, "# Public\ndefaced\nshare: public a").into(), "public")
			.is_err(),
		"public can't edit a chunk shared with it"
	);
	assert!(
		db.update_chunk((id, "# Public\ndefaced\nshare: public a").into(), "public")
			.is_err(),
		"nor through the socket's update path"
	);
	assert!(
		db.del_chunk([id].into(), "public").is_err(),
		"nor delete it"
	);
	assert!(
		db.set_chunk("# New\nshare: public a".into(), "public")
			.is_err(),
		"nor create one of its own"
	);

	// The note is exactly as john left it
	assert_eq!(
		db.get_chunk(id, "john").unwrap().chunk().value,
		"# Public\nshare: public a"
	);
}

fn init() -> DB {
	let mut db = DB::default();
	let chunk: DBChunk = ("# Todo \n").into();
	let _id = chunk.chunk().id;
	assert!(db.set_chunk(chunk, "nina").is_ok());
	db
}

/// A snapshot is the graph at one moment: a save after it is taken is
/// not in it, and the next snapshot has it.
#[test]
fn a_snapshot_is_one_moment() {
	let mut db = init();
	let before = db.snapshot();
	let id = init_note(&mut db, "# Later\n");
	assert_eq!(before.len(), 1, "the snapshot taken before the save");
	assert!(!before.contains(id));
	assert_eq!(db.snapshot().len(), 2);
	assert!(db.snapshot().contains(id));
}

// extern crate test;
// use test::Bencher;
// #[bench]
// fn size(b: &mut Bencher) {
// 	b.iter(|| {
// 		let mut db = init();
// 		for _ in 0..1_000 {
// 			db.set_chunk(("# Testing \nOh no daniel this is 1_000_000 chunks, there's no way this thing will crash").into(), "john").unwrap();
// 		}
// 	});
// }

// History: the steps back a note keeps, and what restoring one means

use crate::db::chunk::ChunkId as Id;

fn value_of(db: &DB, id: Id, user: &str) -> String {
	db.get_chunk(id, user).unwrap().chunk().value.clone()
}

fn init_note(db: &mut DB, value: &str) -> Id {
	let chunk: DBChunk = value.into();
	let id = chunk.chunk().id;
	db.set_chunk(chunk, "john").unwrap();
	id
}

/// **Restore is a new version, never a rewrite of history.** One sitting
/// leaves one step, back to the version it started from; undo is itself
/// the next step, so undoing the undo lands where you were.
#[test]
fn an_undo_is_a_new_version_and_undoes_itself() {
	let mut db = DB::default();
	let id = init_note(&mut db, "# Notes\none");
	db.set_chunk((id, "# Notes\ntwo").into(), "john").unwrap();
	db.set_chunk((id, "# Notes\nthree").into(), "john").unwrap();

	// Both edits are one person in one sitting, so they fold: the step back
	// is where the sitting started, not where it paused (`History::supersede`)
	let steps = db.history(id, "john").unwrap();
	assert_eq!(steps.len(), 1, "one sitting, one step");
	assert_eq!(steps[0].was.value, "# Notes\none");
	assert_eq!(steps[0].by, "john");

	// Undo: back to "one" — and "three" is now what step 0 remembers. A
	// return is never folded into the run it undoes, or there would be no
	// way forward again
	db.restore_chunk(id, 0, "john").unwrap();
	assert_eq!(value_of(&db, id, "john"), "# Notes\none");
	let steps = db.history(id, "john").unwrap();
	assert_eq!(steps.len(), 2);
	assert_eq!(steps[0].was.value, "# Notes\nthree", "newest first");

	// Undo the undo: forward again, still by adding, never by erasing
	db.restore_chunk(id, 0, "john").unwrap();
	assert_eq!(value_of(&db, id, "john"), "# Notes\nthree");
	assert_eq!(db.history(id, "john").unwrap().len(), 3);

	// A save that changed nothing is not a step
	db.set_chunk((id, "# Notes\nthree").into(), "john").unwrap();
	assert_eq!(db.history(id, "john").unwrap().len(), 3);

	// Reaching past the window is NotFound, not a panic
	assert!(matches!(
		db.restore_chunk(id, 9, "john"),
		Err(DbError::NotFound)
	));
}

/// **A deleted note is a trash entry, not a hole.** It lists for its
/// owner, restores under its old id with its `created` intact, and the
/// restore leaves the trash.
#[test]
fn a_deleted_note_comes_back_from_the_trash_under_its_own_id() {
	let mut db = DB::default();
	let id = init_note(&mut db, "# Packing list\ntent");
	let created = db.get_chunk(id, "john").unwrap().chunk().created;
	assert!(db.trash("john").is_empty());

	db.del_chunk(HashSet::from([id]), "john").unwrap();
	assert!(db.get_chunk(id, "john").is_none());
	let trash = db.trash("john");
	assert_eq!(trash.len(), 1);
	assert_eq!(trash[0].id, id);
	assert_eq!(trash[0].title.as_deref(), Some("Packing list"));
	assert_eq!(trash[0].by, "john");
	assert!(db.trash("nina").is_empty(), "the trash is the owner's own");

	db.restore_chunk(id, 0, "john").unwrap();
	let back = db.get_chunk(id, "john").unwrap();
	assert_eq!(back.chunk().value, "# Packing list\ntent");
	assert_eq!(back.chunk().owner, "john");
	assert_eq!(back.chunk().created, created, "the same note, not a copy");
	assert!(db.trash("john").is_empty(), "back means out of the trash");
	// …and the delete is still a step it remembers
	assert_eq!(db.history(id, "john").unwrap().len(), 1);
}

/// History answers to whoever can read the note; restoring a live note
/// takes write access, and a deleted one only its owner brings back.
#[test]
fn history_keeps_the_notes_access_rules() {
	let mut db = DB::default();
	let id = init_note(&mut db, "# Notes\none\nshare: nina r, anna w");
	db.set_chunk((id, "# Notes\ntwo\nshare: nina r, anna w").into(), "john")
		.unwrap();

	assert!(db.history(id, "nina").is_ok(), "a reader may look");
	assert!(matches!(db.history(id, "poca"), Err(DbError::AuthError)));
	assert!(matches!(db.history(id, "public"), Err(DbError::AuthError)));
	assert!(
		matches!(db.restore_chunk(id, 0, "nina"), Err(DbError::AuthError)),
		"a reader may not restore"
	);
	assert!(db.restore_chunk(id, 0, "anna").is_ok(), "a writer may");
	assert_eq!(
		value_of(&db, id, "anna"),
		"# Notes\none\nshare: nina r, anna w"
	);

	db.del_chunk(HashSet::from([id]), "john").unwrap();
	assert!(
		db.history(id, "nina").is_ok(),
		"the last record still says who could read it"
	);
	assert!(
		matches!(db.restore_chunk(id, 0, "anna"), Err(DbError::AuthError)),
		"but only the owner brings it back"
	);
	assert!(db.restore_chunk(id, 0, "john").is_ok());
}

/// **Two readers walking the graph in opposite directions never
/// deadlock.** A note's view climbs to its parents while a listing
/// descends to its children — with a lock per note, one thread held the
/// child and wanted the parent while the other held the parent and wanted
/// the child, and the service stopped answering. There are no note locks
/// now (`graph`'s module doc); this races the two walks and fails loudly
/// if they ever wait on each other again.
#[test]
fn opposite_walks_do_not_deadlock() {
	use std::{
		sync::{Arc, RwLock, mpsc},
		time::Duration,
	};

	let mut db = DB::default();
	let c_notes: DBChunk = "# Notes\n".into();
	let id_notes = c_notes.chunk().id;
	db.set_chunk(c_notes, "john").unwrap();
	let c_note1: DBChunk = format!("# Note1 -> {id_notes}\n").as_str().into();
	let id_note1 = c_note1.chunk().id;
	db.set_chunk(c_note1, "john").unwrap();
	let db = Arc::new(RwLock::new(db));

	// Up: the child's edit view counts its parents
	let up = {
		let db = db.clone();
		std::thread::spawn(move || {
			for _ in 0..2000 {
				let snap = db.read().unwrap().snapshot();
				let child = snap.get_chunk(id_note1, "john").unwrap();
				let view = ChunkView::from((&*snap, &child, "john", ViewType::Edit));
				assert_eq!(view.parents, Some(1));
			}
		})
	};
	// Down: the parent's subtree lists its children, each as a view
	let down = {
		let db = db.clone();
		std::thread::spawn(move || {
			for _ in 0..2000 {
				let snap = db.read().unwrap().snapshot();
				let root = snap.get_chunk(id_notes, "john");
				snap.subtree(
					root.as_ref(),
					&"john".into(),
					&|v| v,
					&|v| json!(ChunkView::from((&*snap, v, "john", ViewType::Well))),
					1,
				);
			}
		})
	};

	let (tx, rx) = mpsc::channel();
	std::thread::spawn(move || {
		up.join().unwrap();
		down.join().unwrap();
		tx.send(()).ok();
	});
	assert!(
		rx.recv_timeout(Duration::from_secs(20)).is_ok(),
		"the two walks deadlocked on each other's note locks"
	);
}

// Journaled fast-forwards: the base is checked where the value is applied

/// **Two writers from one base: the first lands, the second is stale.**
///
/// The check and the apply are one call under the one `&mut self`. Checked
/// under a read lock and applied under a later write lock, a write landing
/// in between was overwritten with no copy to show for it — the loser
/// survived only in the history ring (CHUNK-3, promises 2 and 6 on a
/// shared note). Driven by hand: both writers hold the same base, one is
/// applied, then the other.
#[test]
fn a_fast_forward_checks_its_base_where_it_applies() {
	let mut db = DB::default();
	let id = init_note(&mut db, "# Notes\nshare: anna w, nina r");
	// John on his laptop and anna on her phone both read this value
	let base = fnv1a(&value_of(&db, id, "john")).to_string();

	// John lands first
	let johns = "# Notes\njohn was here\nshare: anna w, nina r";
	let landed = db
		.fast_forward((id, johns).into(), "john", &base)
		.unwrap()
		.expect("john's base is the current value");
	assert!(
		!landed.diff.is_empty(),
		"a fast-forward reports what changed"
	);
	assert_eq!(landed.chunk.chunk().value, johns);
	assert_eq!(value_of(&db, id, "john"), johns);

	// Anna's base is the value john replaced: nothing applied, nothing
	// touched — the caller takes the conflict path
	let annas = "# Notes\nanna was here\nshare: anna w, nina r";
	assert!(
		db.fast_forward((id, annas).into(), "anna", &base)
			.unwrap()
			.is_none(),
		"a stale base never applies over the write that made it stale"
	);
	assert_eq!(value_of(&db, id, "anna"), johns, "john's write is intact");

	// Rebased on what's there now, she lands like anyone else
	let base = fnv1a(johns).to_string();
	let both = "# Notes\njohn was here\nanna too\nshare: anna w, nina r";
	assert!(
		db.fast_forward((id, both).into(), "anna", &base)
			.unwrap()
			.is_some()
	);
	assert_eq!(value_of(&db, id, "john"), both);

	// A current base is not a pen: a reader is refused, not copied
	let base = fnv1a(both).to_string();
	assert_eq!(
		db.fast_forward(
			(id, "# Notes\nnina\nshare: anna w, nina r").into(),
			"nina",
			&base
		)
		.map(|v| v.is_some()),
		Err(DbError::AuthError)
	);
	assert_eq!(value_of(&db, id, "john"), both);

	// And a note this user can't see is one that isn't there
	assert_eq!(
		db.fast_forward((id, both).into(), "poca", &base)
			.map(|v| v.is_some()),
		Err(DbError::NotFound)
	);
	assert_eq!(
		db.fast_forward((Id::default(), "# Nowhere\n").into(), "john", &base)
			.map(|v| v.is_some()),
		Err(DbError::NotFound)
	);
}

/// **The words already there, sent again from a stale base, are not a
/// conflict.** An acked edit the phone redrains after a crash arrives with
/// the base it was made against — stale now, precisely because it landed —
/// and its op has fallen out of the ring (`ops::RING_SIZE`). A stale base
/// whose value *is* the current value lands as a no-op: nothing touched, no
/// step back, no copy of the note's own content; promise 6 stands, no
/// machine merged anything. Different words from the same stale base are
/// the conflict they always were, and a reader is refused as ever.
#[test]
fn a_stale_base_carrying_the_current_words_is_not_a_conflict() {
	let mut db = DB::default();
	let id = init_note(&mut db, "# Milk\noat, two\nshare: nina r");
	let base = fnv1a(&value_of(&db, id, "john")).to_string();
	let edit = "# Milk\noat, three\nshare: nina r";
	db.fast_forward((id, edit).into(), "john", &base)
		.unwrap()
		.expect("the first attempt lands");
	let steps = db.history(id, "john").unwrap().len();

	// The same edit again, from the base it was made against
	let again = db
		.fast_forward((id, edit).into(), "john", &base)
		.unwrap()
		.expect("the words are already there: applied, not a conflict");
	assert!(again.diff.is_empty(), "nothing changed: {:?}", again.diff);
	assert_eq!(value_of(&db, id, "john"), edit);
	assert_eq!(db.get_chunks("john").len(), 1, "no copy");
	assert_eq!(db.history(id, "john").unwrap().len(), steps, "no step back");

	// Different words from the same stale base: still the conflict path
	assert!(
		db.fast_forward(
			(id, "# Milk\noat, four\nshare: nina r").into(),
			"john",
			&base
		)
		.unwrap()
		.is_none()
	);
	assert_eq!(value_of(&db, id, "john"), edit);

	// The current words from a reader are not a write she gets to make
	assert_eq!(
		db.fast_forward((id, edit).into(), "nina", &base)
			.map(|v| v.is_some()),
		Err(DbError::AuthError)
	);
}

/// **A delete with one bad id changes nothing.** Every id is checked
/// before any is touched: a missing or unreadable id in the set answers
/// with its error and leaves the rest exactly as they were — whichever
/// order the set happens to iterate in.
#[test]
fn a_delete_with_a_bad_id_changes_nothing() {
	for _ in 0..20 {
		let mut db = DB::default();
		let shared = init_note(&mut db, "# Notes\nshare: nina r");
		let hidden = init_note(&mut db, "# Private\n");
		let missing = Id::default();
		assert_eq!(
			db.del_chunk(HashSet::from([shared, missing]), "nina"),
			Err(DbError::NotFound)
		);
		assert!(
			db.get_chunk(shared, "nina").is_some(),
			"nina is still on the note the bad id didn't take"
		);
		assert_eq!(
			db.del_chunk(HashSet::from([shared, hidden]), "nina"),
			Err(DbError::AuthError)
		);
		assert!(db.get_chunk(shared, "nina").is_some());
		assert_eq!(db.get_chunks("john").len(), 2, "john lost nothing either");
	}
}

/// **A create is the check for its own id.** Under one `&mut self`: an id
/// already taken — by anyone — answers "taken", never an update, never a
/// silent overwrite of the same user's note.
#[test]
fn a_create_is_the_check_for_its_own_id() {
	let mut db = DB::default();
	let id = init_note(&mut db, "# Mine\n");
	assert_eq!(
		db.create(DBChunk::from((Some(id), "# Theirs\n", "nina")), "nina"),
		Ok(None),
		"another user's create on a taken id is taken, not an update refused"
	);
	assert_eq!(
		db.create(DBChunk::from((Some(id), "# Over\n", "john")), "john"),
		Ok(None),
		"the same user's is taken too — never an overwrite"
	);
	assert_eq!(value_of(&db, id, "john"), "# Mine\n");
	let fresh = Id::default();
	assert_eq!(
		db.create(DBChunk::from((Some(fresh), "# New\n", "nina")), "nina"),
		Ok(Some(HashSet::from(["nina".into()]))),
		"a fresh id lands, and says who to tell"
	);
	assert!(db.get_chunk(fresh, "nina").is_some());
	assert_eq!(
		db.create(
			DBChunk::from((Some(Id::default()), "# No\n", "public")),
			"public"
		),
		Err(DbError::AuthError)
	);
}

/// **Retyping a heading in somebody's shared note is writing, not a
/// storm.** This is the cell a real box failed: a member with `w` retyped
/// the title of a note shared to them and every save for the next
/// twenty-seven seconds landed as a conflict copy — fourteen of them,
/// owned by the sharee, the original never moving. The first save was
/// refused for the title, which left the client basing every save after
/// it on a value the node had never held.
///
/// So the promise, end to end: a run of saves that walks a heading from
/// one wording to another applies, every one of them, with nothing copied
/// and nothing refused.
#[test]
fn a_write_member_retypes_a_heading_and_every_save_lands() {
	let mut db = DB::default();
	let body = "\nBATHROOM 1\n\n- contact paper\n\nshare: poca w\n";
	let id = init_note(&mut db, &format!("# THINGS TO DO{body}"));
	let mut base = fnv1a(&value_of(&db, id, "poca")).to_string();

	// The heading, typed across a dozen saves the way an editor sends them
	for typed in [
		"# T",
		"# Things",
		"# Things to",
		"# Things to do",
		"# Things befi Gigi",
		"# Things before Gigi",
		"# Things before Gigi&Diego",
	] {
		let value = format!("{typed}{body}");
		assert!(
			db.fast_forward((id, value.as_str()).into(), "poca", &base)
				.expect("a heading is writing, and `w` grants writing")
				.is_some(),
			"'{typed}' applied, so the next save has somewhere to stand"
		);
		base = fnv1a(&value).to_string();
	}
	assert_eq!(
		value_of(&db, id, "poca"),
		format!("# Things before Gigi&Diego{body}"),
		"the note carries what was typed — no copy, no refusal"
	);
}

/// The two halves of line 1 that a `w` member still may not touch: where
/// the note lives in somebody else's tree, and who may see it.
#[test]
fn a_write_member_may_not_move_a_note_or_reshare_it() {
	let mut db = DB::default();
	let parent = "lusab_babad";
	let id = init_note(
		&mut db,
		&format!("# Mine -> {parent}\nbody\nshare: poca w\n"),
	);

	assert_eq!(
		db.set_chunk(
			(id, "# Mine -> dabab_babab\nbody\nshare: poca w\n").into(),
			"poca"
		),
		Err(DbError::AuthError),
		"parents is where the note lives in the owner's tree"
	);
	assert_eq!(
		db.set_chunk(
			(id, "# Mine -> lusab_babad\nbody\nshare: poca a\n").into(),
			"poca"
		),
		Err(DbError::AuthError),
		"and access is permission, not writing"
	);
	// …while the heading above them moves freely, parents kept
	assert!(
		db.set_chunk(
			(id, "# Ours -> lusab_babad\nbody\nshare: poca w\n").into(),
			"poca"
		)
		.is_ok()
	);
}
