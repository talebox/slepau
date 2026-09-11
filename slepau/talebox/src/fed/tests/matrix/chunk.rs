//! Floor A, chunk's engine cell: several writers fold the same facts to the
//! same state (`docs/replication.md`, "The engine";
//! `docs/family_implementation.md`, Wave 3a).
//!
//! This module is chunk's landing spot. The shared scaffolding is
//! [`super`]'s (`Box_`, `mesh`, `doc_of`, `converged`); a cell here should
//! prove a *service* fold — two in-process boxes, one dataset, a partition
//! with concurrent edits, union both ways, identical state and exactly one
//! conflict copy, deterministically in either delivery order.
//!
//! The cell works where cell 6 works: real [`Box_`]es with real pools, a
//! real signed doc (member-writable by default — this *is* the several
//! writers wave), and two real chunk spines on disk. No sockets: the verb
//! is [`super::union`], the same `Offer`/`Want`/`Cargo`/`Landings`
//! arithmetic the wire hop carries, and the state is read back out of the
//! spines through [`materialize`] — the fold made rows.

use ::chunk::db::{
	chunk::{Chunk, ChunkId},
	conflict::conflict_id,
	def::DBData,
	spine::{Op, Spine, materialize},
};
use common::utils::fnv1a;
use serde_json::Value;

use super::*;

/// One chunk fact: the record whole, the author's op and the value hash it
/// was written against (`base: None` = a create).
fn set(
	author: &str,
	id: ChunkId,
	value: &str,
	op: &str,
	base: Option<String>,
) -> Fact<Op> {
	Fact::new(author, Op::ChunkSet {
		chunk: Box::new(Chunk {
			id,
			value: value.into(),
			owner: author.into(),
			created: 1,
			modified: 2,
		}),
		op_id: op.into(),
		base,
	})
}

/// The two spines' state as one comparable value — savefile-shaped JSON,
/// key order and all, so `==` is row-for-row.
fn rows(spine: &Spine) -> Value { serde_json::to_value(spine.export().unwrap()).unwrap() }

/// The copy the fold left for `original`, if any: the one row whose value
/// carries the `conflict_of:` marker.
fn copies(state: &Value, original: ChunkId) -> Vec<Value> {
	let marker = format!("conflict_of: {}", original.to_quint());
	state["chunks"]
		.as_array()
		.into_iter()
		.flatten()
		.filter(|chunk| {
			chunk["value"]
				.as_str()
				.is_some_and(|v| v.lines().any(|line| line.trim() == marker))
		})
		.cloned()
		.collect()
}

/// One run of the cell: two boxes, one dataset, a common base, a partition
/// with one concurrent edit each, then the two deliveries in the order the
/// flag picks. Answers both boxes' rows — the caller compares them across
/// boxes and across orders.
async fn chunk_converge(first_is_a: bool) -> (Value, Value) {
	let (mut a, mut b) = (Box_::new("chunk_a"), Box_::new("chunk_b"));
	// The default dataset policy: `write = member`, so both boxes may fold
	// a fact either one writes. The dataset's name is bare — nothing about
	// a writer hides in it (`docs/family.md`).
	let signed = doc_of(&a, &b, 1, None);
	b.open(&signed);
	a.open(&signed);
	let dataset = "chunk";

	let sa: Spine = Spine::open(&a.dir.join("chunk.spine.redb")).unwrap();
	let sb: Spine = Spine::open(&b.dir.join("chunk.spine.redb")).unwrap();
	sa.import(&DBData::default()).unwrap();
	sb.import(&DBData::default()).unwrap();

	let id: ChunkId = "lusab_babad".parse().unwrap();
	let seed = set("anna", id, "# Notes\nseed", "babab_babab", None);
	sa.apply_facts(&[seed]).unwrap();
	assert_eq!(
		union(&sa, &sb, dataset),
		1,
		"the base crosses, and only the facts do"
	);
	let (mut ha, mut hb) = (sa.held(), sb.held());
	ha.sort();
	hb.sort();
	assert_eq!(ha, hb, "the logs already agree");

	// The partition: one edit each, written against the same words.
	let base = fnv1a("# Notes\nseed").to_string();
	let anna = set(
		"anna",
		id,
		"# Notes\nanna's",
		"kajad_babab",
		Some(base.clone()),
	);
	let john = set("john", id, "# Notes\njohn's", "lusab_babad", Some(base));
	sa.apply_facts(&[anna]).unwrap();
	sb.apply_facts(&[john]).unwrap();

	// The two deliveries, in this run's order. Neither side is told what
	// the other holds beyond the names the verb exchanges.
	if first_is_a {
		union(&sa, &sb, dataset);
		union(&sb, &sa, dataset);
	} else {
		union(&sb, &sa, dataset);
		union(&sa, &sb, dataset);
	}

	// The rows are the fold: the fold is the authority for replicated
	// state, so each box materializes what the whole log says — arrival
	// order never chose a thing here.
	materialize(&sa, &sa.fold()).unwrap();
	materialize(&sb, &sb.fold()).unwrap();

	let (ra, rb) = (rows(&sa), rows(&sb));
	assert_eq!(ra, rb, "the boxes hold the same rows");

	// Idempotence, twice over: re-offering every fact lands nothing, and
	// materializing the same fold again moves nothing.
	let before = sa.oplog_end();
	assert_eq!(union(&sa, &sb, dataset), 0, "a re-delivery is a no-op");
	assert_eq!(sa.oplog_end(), before, "and appends nothing");
	materialize(&sa, &sa.fold()).unwrap();
	assert_eq!(rows(&sa), ra, "re-materializing changes nothing");

	(ra, rb)
}

/// **The chunk cell — several writers, one state.** Two in-process boxes,
/// one member-writable `chunk` dataset. A common base unions first; then a
/// partition, one concurrent edit on each side; then the pair exchanges in
/// one order, and the whole cell runs again in the other.
///
/// The assertions are `docs/replication.md`'s engine, verbatim:
///
/// - both logs hold the same facts after the union, whichever side moved
///   first;
/// - both boxes materialize identical rows — the fold is a function of the
///   fact *set*, not of arrival order;
/// - the concurrent edit lands as **exactly one conflict copy**, under an
///   id derived from the losing op, the same copy computed on both boxes
///   and in both delivery orders.
#[tokio::test(start_paused = true)]
async fn a_partitioned_pair_converges_to_one_state_and_one_conflict_copy() {
	let (a_to_b, b_to_a) = chunk_converge(true).await;
	assert_eq!(a_to_b, b_to_a, "the two boxes in one run agree");

	// The same coordinates, the deliveries swapped: twice as much engine,
	// and order provably not part of the answer.
	let (b_then_a, a_then_b) = chunk_converge(false).await;
	assert_eq!(b_then_a, a_then_b, "the two boxes in the other run agree");
	assert_eq!(a_to_b, b_then_a, "the delivery order never chose the state");

	// And the state itself: the main line plus exactly one copy, named by
	// the loser — `kajad_babab` (anna's) sorts before `lusab_babad`
	// (john's), so anna's edit holds the main line and john's is the copy.
	let id: ChunkId = "lusab_babad".parse().unwrap();
	let chunks = a_to_b["chunks"].as_array().unwrap();
	let main = chunks.iter().find(|c| c["id"] == id.to_quint()).unwrap();
	assert!(
		main["value"].as_str().unwrap().contains("anna's"),
		"the least op holds the line: {main}"
	);
	let copies = copies(&a_to_b, id);
	assert_eq!(copies.len(), 1, "exactly one conflict copy");
	assert_eq!(
		copies[0]["id"],
		conflict_id(id, "john", "lusab_babad").to_quint(),
		"the copy is named by the losing op"
	);
	assert!(
		copies[0]["value"].as_str().unwrap().contains("john's"),
		"and carries the loser's words: {}",
		copies[0]["value"]
	);
}
