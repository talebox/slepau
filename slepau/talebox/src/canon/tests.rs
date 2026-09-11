//! One pool, two keys, and the question "whose word is canon".
//!
//! Everything here is real except the slepau: a real [`Pool`] with real
//! sealed blobs, real heads signed by two different node keys, a real
//! placement doc, and [`read`] walking head → manifest → chunks → plaintext
//! exactly as recovery does. What stands in for a service is a [`Reader`],
//! because *which* bytes a slepau turns into which versions is that
//! slepau's own suite (`chunk::canon`), and what is under test here is which
//! bytes it is handed at all.
//!
//! The reader is registered under one service for every test in this file
//! and that is safe where `union::tests`'s pens are not: it holds no state,
//! it is a pure decode, and two tests running at once cannot hand each other
//! anything.

use std::{path::Path, sync::Arc};

use client::{
	demote::{Canon, CanonSnapshot, CanonView},
	journal::{Entry, Journal},
	union::Took,
};
use common::{
	federation::{BoxEntry, DatasetEntry, Doc, Write},
	node::{Intake, Plane as NodePlane},
};
use pool::{
	Budget, Pool,
	head::{Applied, HEAD_FORMAT, Head, NodeKey, SignedHead},
	seal::write_key32,
};

use super::*;

/// The slepau these tests borrow a name from. One that no other suite in
/// this binary registers an intake for — [`NodePlane`] is one per process.
const SERVICE: &str = "samn";

/// A carried dataset nobody's `write` names, for the no-owner case: the
/// same reader, a second name, so "unowned" is not also "no slepau".
const LOOSE: &str = "lanli";

/// A scratch folder that takes itself away again, unless the test failed —
/// in which case the pool at the moment of the assertion is the post-mortem.
/// The guard is the workspace's one (`common::test_env::TmpDir`,
/// docs/dedup_2026-08-30.md 2.16); this shim only keeps the module's
/// one-argument call shape.
struct TmpDir(common::test_env::TmpDir);

impl TmpDir {
	fn new(test: &str) -> Self {
		Self(common::test_env::TmpDir::new("talebox_canon", test))
	}
}

impl std::ops::Deref for TmpDir {
	type Target = Path;
	fn deref(&self) -> &Path { &self.0 }
}

// ── the slepau that isn't ──────────────────────────────────────────────

/// An [`Intake`] that only answers the third question: bytes → canon.
///
/// Its "DB" is `{"<resource>": "<version>"}`, which is enough to prove that
/// the plaintext behind a particular head is what reached the seam.
struct Reader;

impl Intake for Reader {
	fn seen(&self, _user: &str, _op: &str) -> bool { false }

	fn take(
		&self,
		_from: &str,
		_user: &str,
		_entry: &Entry,
	) -> Result<Took, common::error::Error> {
		Err(common::error::Error::refused("this reader holds no pen"))
	}

	fn canon(&self, snapshot: &[u8]) -> Option<CanonSnapshot> {
		let holds: std::collections::BTreeMap<String, String> =
			serde_json::from_slice(snapshot).ok()?;
		let mut view = CanonView::new();
		for (resource, version) in &holds {
			view = view.holds(resource, version, Some("ridif"));
		}
		Some(CanonSnapshot::new(view))
	}
}

/// This binary's one plane, with the reader on it. Idempotent, so every test
/// may call it.
///
/// It goes through [`crate::fed::tests::plane`] rather than installing one
/// of its own, and that is not politeness: [`NodePlane::install`] keeps the
/// *first* plane, its fanout is per-[`common::wire::WireHandle`], and a
/// second installer racing the first would leave `fed::tests`' handle joined
/// to nothing — which shows up as one of its ping tests failing, in another
/// file, on some runs.
fn reader() {
	crate::fed::tests::plane();
	let plane = NodePlane::current().expect("the one plane");
	plane.register_intake(SERVICE, Arc::new(Reader));
	plane.register_intake(LOOSE, Arc::new(Reader));
}

// ── one box, and the box that holds the pen ────────────────────────────

/// This box's pool, plus a second node key standing in for the owner.
struct Box_ {
	_dir: TmpDir,
	pool: Pool,
	owner: NodeKey,
	/// The doc both boxes are in, with one `[datasets.*]` line naming the
	/// owner for the dataset under test — ownership is the record's `write`.
	doc: Doc,
}

impl Box_ {
	fn new(test: &str) -> Self {
		reader();
		let dir = TmpDir::new(test);
		// Pinned rather than minted, so the two keys can never collide on the
		// two bytes a node name is made of.
		write_key32(&dir.0.join("owner.k"), &[9u8; 32]).unwrap();
		let owner = NodeKey::load_or_mint(&dir.0.join("owner.k")).unwrap();
		let pool = Pool::open_at(
			dir.0.join("pool"),
			&dir.0.join("family.k"),
			&dir.0.join("node.k"),
		)
		.unwrap();

		let me = Doc::node_name(&pool.node_public());
		let owner_name = Doc::node_name(&owner.public());
		let mut doc = Doc::bootstrap(&me, pool.node_public(), "here");
		doc.boxes.insert(owner_name.clone(), BoxEntry {
			key: owner.public(),
			household: "there".into(),
			share: 1,
			at: vec![],
			root: false,
			blind: false,
			mobile: false,
			pin: vec![],
		});
		// One `write` naming the owner, so the pen is the record's word and
		// nothing a name happens to spell.
		doc.datasets.insert(SERVICE.into(), DatasetEntry {
			write: Some(Write::Boxes(vec![owner_name])),
			..Default::default()
		});
		// A head the doc's owner signed is only readable here once this pool
		// trusts that key — the same `enroll` a doc delivery does, owner
		// binding included.
		pool.enroll(doc.enrolled());
		let (keys, overrides) = doc.owner_maps();
		pool.bind_owners(keys, overrides);
		Self {
			_dir: dir,
			pool,
			owner,
			doc,
		}
	}

	/// The dataset the owner holds the pen for: the doc's one `write`.
	fn dataset(&self, service: &str) -> String { service.to_owned() }

	/// Seals `plain` into this pool and returns the manifest it landed under.
	///
	/// The head this makes is signed by **this** box — it is how the bytes get
	/// into the store, and it is also, conveniently, a holder's perfectly
	/// legal head over somebody else's dataset.
	fn seal(&self, dataset: &str, plain: &str) -> SignedHead {
		self
			.pool
			.snapshot(dataset, plain.as_bytes(), &Budget::unlimited())
			.unwrap()
			.0
	}

	/// The owner's word: the same manifest, signed by the owner's key at the
	/// next sequence, accepted like any head off the wire.
	fn owner_says(&self, holder: &SignedHead) -> SignedHead {
		let seq = self.pool.high_water(&holder.head.dataset).unwrap().seq + 1;
		let signed = self.owner.sign(Head {
			format: HEAD_FORMAT,
			dataset: holder.head.dataset.clone(),
			manifest: holder.head.manifest,
			seq,
			secs: pool::now_secs(),
			key_epoch: 0,
			applied: Applied::default(),
		});
		self.pool.heads().accept(&signed).unwrap();
		signed
	}
}

/// A snapshot of the fake slepau's DB: `resource -> version`.
fn db(holds: &[(&str, &str)]) -> String {
	let body: Vec<String> = holds
		.iter()
		.map(|(resource, version)| format!("\"{resource}\":\"{version}\""))
		.collect();
	format!("{{{}}}", body.join(","))
}

// ── whose word is canon ────────────────────────────────────────────────

/// **Canon is the owner's newest head, not this box's newest head.**
///
/// Chapter 2 lets any holder seal its own snapshot of somebody else's
/// dataset, so a replica's head is legal and can easily sit *higher* than
/// the owner's — it seals on its own schedule. Legal is not authoritative:
/// a replica's snapshot is a replica's view, and planning a camper's writes
/// against it would be taking a bystander's word for what the pen did.
#[test]
fn canon_is_the_owners_head_and_never_merely_the_newest_one() {
	let b = Box_::new("owners_head");
	let dataset = b.dataset(SERVICE);
	let note = "chunks/babab_dabab/value";

	// The owner sealed the truth…
	let sealed = b.seal(&dataset, &db(&[(note, "the owner's version")]));
	b.owner_says(&sealed);
	// …and this box, a holder, sealed its own later snapshot of the same
	// dataset. Higher sequence, its own key, entirely legal.
	let holder = b.seal(&dataset, &db(&[(note, "a holder's version")]));
	assert!(
		holder.head.seq
			> b
				.pool
				.latest_head_by(&dataset, &b.owner.public())
				.unwrap()
				.unwrap()
				.head
				.seq,
		"the holder's head has to be the newer one, or this proves nothing"
	);

	let canon = read(&b.doc, &b.pool, &dataset);
	assert_eq!(
		canon.of("anna").version(note),
		Some("the owner's version"),
		"the pen's word, selected by key \u{2014} a name is sixteen bits and this \
		 decision forecasts what happens to somebody's notes"
	);
}

/// **A head signed by a box that doesn't hold the pen is not canon at all.**
///
/// The same refusal with nothing to fall back on: the only head here is a
/// holder's, it verifies, its bytes are in the store, and canon is still
/// "I don't know". Refusing the wrong answer is not the same as having none,
/// and this pins that the code does the first rather than settling for the
/// second.
#[test]
fn a_head_from_a_box_that_doesnt_hold_the_pen_is_not_canon() {
	let b = Box_::new("not_the_pen");
	let dataset = b.dataset(SERVICE);
	let note = "chunks/babab_dabab/value";
	let holder = b.seal(&dataset, &db(&[(note, "a holder's version")]));

	assert!(
		b.pool.restore_head(&holder).is_ok(),
		"the holder's head is legal, verifiable and its bytes are right here"
	);
	assert!(
		read(&b.doc, &b.pool, &dataset).is_empty(),
		"and none of that makes it the pen's word"
	);
}

// ── the honest degradations ────────────────────────────────────────────

/// **A blob this box doesn't hold is a fallback, and says so.**
///
/// Heads reach everybody; blobs are placed. A box holding the owner's head
/// and not its bytes is ordinary, and the answer is the same "I don't know"
/// it gave before step 4 — never a fetch, and never a guess. Pulling the
/// manifest's chunks over HTTP to answer a *forecast* is D6's business.
#[test]
fn a_blob_this_box_doesnt_hold_is_a_fallback_and_never_a_guess() {
	let b = Box_::new("missing_blob");
	let dataset = b.dataset(SERVICE);
	let note = "chunks/babab_dabab/value";
	let sealed = b.seal(&dataset, &db(&[(note, "the owner's version")]));
	let head = b.owner_says(&sealed);
	assert!(
		!read(&b.doc, &b.pool, &dataset).is_empty(),
		"readable first"
	);

	// One byte of it leaves the disk — a scrub that hasn't healed yet, or a
	// dataset this box was never a holder of.
	let manifest = b.pool.manifest_of(&head).unwrap();
	b.pool.store().delete(&manifest.chunks[0]).unwrap();

	assert!(
		read(&b.doc, &b.pool, &dataset).is_empty(),
		"canon is unread, and a plan forecasts the visible copy it always did"
	);
}

/// **Every other way of having nothing lands on the same answer.**
///
/// No owner, no slepau, no head from the owner — one shrug each, because the
/// alternative to "I don't know" is a version somebody invented, and a wrong
/// fast-forward overwrites what the owner wrote while we were away.
#[test]
fn no_owner_no_slepau_and_no_head_all_read_as_i_dont_know() {
	let b = Box_::new("degrades");

	// An unowned dataset: writable everywhere by the doc's own rule, so there
	// is no single box whose head could be canon.
	assert!(read(&b.doc, &b.pool, LOOSE).is_empty());

	// A dataset that names no slepau this box carries: nothing here knows how
	// to read those bytes, whoever signed them.
	assert!(read(&b.doc, &b.pool, "nothing").is_empty());

	// And the ordinary one on a box that has just joined: the owner is named,
	// the slepau is carried, and no head of theirs has arrived yet.
	assert!(read(&b.doc, &b.pool, &b.dataset(SERVICE)).is_empty());
}

/// **Bytes the slepau can't read are the same shrug**, and the seam is what
/// says so — `common` and `client` never learn a DB's shape.
#[test]
fn a_snapshot_the_slepau_cant_read_is_unread_too() {
	let b = Box_::new("unreadable");
	let dataset = b.dataset(SERVICE);
	let sealed = b.seal(&dataset, "this is not that slepau's db");
	b.owner_says(&sealed);

	assert!(read(&b.doc, &b.pool, &dataset).is_empty());
}

// ── what it buys, on a real queue ────────────────────────────────

/// **Step 4's whole payment, on the journal it changes.**
///
/// One camper, two held writes: one based on the version the owner still
/// holds, one forked from something the owner moved past. Before canon could
/// be read, both were forecast as conflict copies — the plan told a human two
/// copies were coming and one of them never was. Now the first fast-forwards
/// and the second is still, correctly, a copy.
///
/// Both halves matter, and the second one more: over-forecasting is a bad
/// number on a screen, and *under*-forecasting would be this box telling a
/// human a write is safe on its way home when what is coming is a fork.
#[test]
fn a_matching_base_fast_forwards_and_a_forked_one_is_still_a_copy() {
	let b = Box_::new("drain");
	let dataset = b.dataset(SERVICE);
	let (kept, moved) = ("chunks/babab_dabab/value", "chunks/lusab_babad/value");
	let sealed = b.seal(
		&dataset,
		&db(&[(kept, "where nina left it"), (moved, "the owner moved on")]),
	);
	b.owner_says(&sealed);
	let canon = read(&b.doc, &b.pool, &dataset);

	let dir = TmpDir::new("drain_journal");
	let mut journal = Journal::open(&*dir.0).unwrap();
	for (op, resource, base) in [
		("babab_dabab", kept, "where nina left it"),
		("lusab_babad", moved, "where nina left that one"),
	] {
		journal
			.accept_write(
				"nina",
				op,
				resource,
				"# Packing list",
				Some(base),
				None,
				None,
				None,
			)
			.unwrap();
	}

	let done = journal.drain("nina", &canon.of("nina")).unwrap();
	assert_eq!(
		(done.fast_forwards, done.conflict_copies),
		(1, 1),
		"the run the owner will take cleanly is forecast as the fast-forward it \
		 is; the one it moved past is still a visible copy"
	);
	assert_eq!(done.renamed.len(), 0, "and neither had to be re-minted");
}
