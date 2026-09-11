//! **chunk's fold** — a set of facts to state, with no dependence on
//! arrival order, wall time, or local history (`docs/replication.md`, "The
//! engine"; `docs/family_implementation.md`, Wave 3a).
//!
//! A fact is one [`super::spine::Op`] under its author. The same log
//! unions between boxes, and this module is what makes two boxes that hold
//! the same facts land on the same rows:
//!
//! | | |
//! |---|---|
//! | a write | `ChunkSet { chunk, op_id, base }` — the record whole, the author's op id, the `value_hash` it was written against (`None` = a create) |
//! | a delete | `ChunkDel { id, op_id, base }` — a tombstone, a fact and not an absence |
//! | the fold | [fold_chunks] — base-matching applies; concurrent entries ordered by `(op, author)`; the losers become conflict copies named by [conflict::conflict_id] |
//!
//! ## The walk
//!
//! Per note, oldest ground first: a fact with no op id (one written before
//! op ids rode the log) applies in its own content order — its writer never
//! had another. Then the modern facts, one at a time: of everything whose
//! `base` names the value standing there now, the least `(op, author)` —
//! a tombstone first, so a delete keeps its word — applies and moves the
//! line; when nothing applies, whatever is left is a loser, and every loser
//! with words becomes one copy under an id derived from its own op. That
//! repetition, rather than a single sorted pass, is what carries a chain
//! longer than one edit: a write based on a version can only stand once
//! that version does.
//!
//! ## What is deliberately not here
//!
//! No clock, no `seq`, no rows: [`Fold::fold`] sees only the facts. The
//! history a write leaves is derived from the same walk, with the record's
//! own `modified` (or a delete's `at`) as the step's time and the fact's
//! author as its `by`, so a seal can carry it back exactly. The ring is
//! replayed from the [`super::spine::Op::RingRecord`] facts in op-id order;
//! its window keeps the same size it always did.

use std::collections::{BTreeMap, BTreeSet};

use common::{
	spine::{Fact, Fold},
	utils::fnv1a,
};

use super::{
	chunk::{Chunk, ChunkId},
	conflict,
	def::DBData,
	history::History,
	ops::OpOutcome,
	spine::{ChunkSchema, Op},
};

/// **The op's stable name under its author** — what idempotence keys on
/// (`(author, op_id)`). A modern op answers with the author's own id,
/// namespaced by kind so a `ChunkSet` and the `RingRecord` for the same
/// client op stay two facts; an op from before op ids existed is named by
/// the hash of its canonical bytes, which every replica computes alike.
pub fn op_id(op: &Op) -> String {
	match op {
		Op::ChunkSet { op_id, .. } if !op_id.is_empty() => format!("set:{op_id}"),
		Op::ChunkSet { .. } => format!("set@{}", legacy_name(op)),
		Op::ChunkDel { op_id, .. } if !op_id.is_empty() => format!("del:{op_id}"),
		Op::ChunkDel { .. } => format!("del@{}", legacy_name(op)),
		Op::RingRecord { op_id, .. } => format!("ring:{op_id}"),
	}
}

/// The name an op that predates op ids gets: its canonical bytes through
/// this workspace's own hash. Stable across replicas, which is the whole
/// requirement — two boxes that hold the same old entry must call it the
/// same thing.
fn legacy_name(op: &Op) -> String {
	let bytes = serde_json::to_vec(op).unwrap_or_default();
	format!("{:016x}", fnv1a(&String::from_utf8_lossy(&bytes)))
}

impl Fold for ChunkSchema {
	fn op_id(op: &Self::Op) -> String { crate::db::fold::op_id(op) }

	fn fold(facts: &[Fact<Self::Op>]) -> DBData { fold_chunks(facts) }
}

/// One fact, as the per-note walk needs it.
struct Write<'a> {
	fact: &'a Fact<Op>,
	/// The fact's op id — what orders one candidate against another when
	/// both stand on the same value.
	id: &'a str,
	/// The record when this is a write; `None` is a tombstone.
	set: Option<&'a Chunk>,
	/// The `value_hash` the write was made against; `None` is a create —
	/// or an op from before bases rode the log.
	base: Option<&'a str>,
	/// The author's own name for the write, what a copy's title says.
	name: String,
	/// Sets carry `modified`, deletes carry `at`: the only order a fact
	/// without an op id has.
	time: u64,
	/// An op from before op ids rode the log.
	legacy: bool,
}

/// **The fold itself.** See the module docs for the walk; the result is a
/// function of the *set*: facts are deduped by `(author, op_id)` first, and
/// every sort in here is over content.
pub fn fold_chunks(facts: &[Fact<Op>]) -> DBData {
	// A fact is its `(author, op_id)`. The spine hands a deduped slice, but
	// the fold's contract is the set — a caller may hand it a torn cargo.
	let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
	let mut unique: Vec<(&Fact<Op>, String)> = Vec::new();
	for fact in facts {
		let id = op_id(&fact.op);
		if seen.insert((fact.author.clone(), id.clone())) {
			unique.push((fact, id));
		}
	}

	let mut data = DBData::default();
	rings(&unique, &mut data);

	let mut groups: BTreeMap<ChunkId, Vec<Write<'_>>> = BTreeMap::new();
	for (fact, id) in &unique {
		let (target, write) = match &fact.op {
			Op::ChunkSet { chunk, op_id, base } => (chunk.id, Write {
				fact,
				id,
				set: Some(chunk),
				base: base.as_deref(),
				name: if op_id.is_empty() {
					id.clone()
				} else {
					op_id.clone()
				},
				time: chunk.modified,
				legacy: op_id.is_empty(),
			}),
			Op::ChunkDel {
				id: target,
				op_id,
				at,
				base,
				..
			} => (*target, Write {
				fact,
				id,
				set: None,
				base: base.as_deref(),
				name: if op_id.is_empty() {
					id.clone()
				} else {
					op_id.clone()
				},
				time: *at,
				legacy: op_id.is_empty(),
			}),
			Op::RingRecord { .. } => continue,
		};
		groups.entry(target).or_default().push(write);
	}

	let mut chunks: Vec<Chunk> = Vec::new();
	for (_id, mut writes) in groups {
		// Before op ids, the writer's own order was the only order there
		// was — and it is a single writer's, so the record's clock is that
		// order's shadow. New facts never come here.
		writes.sort_by(|a, b| {
			(a.time, a.id, a.fact.author.as_str()).cmp(&(b.time, b.id, b.fact.author.as_str()))
		});
		let mut line: Option<Chunk> = None;
		let mut modern: Vec<Write<'_>> = Vec::new();
		for write in writes {
			if write.legacy {
				land(&write, &mut line, &mut data.history);
			} else {
				modern.push(write);
			}
		}
		while let Some(i) = pick(&modern, &line) {
			let write = modern.remove(i);
			land(&write, &mut line, &mut data.history);
		}
		// Everything left lost: one copy each, under the loser's own op.
		for write in &modern {
			if let Some(chunk) = write.set {
				chunks.push(conflict::copy_of(chunk, &write.fact.author, &write.name));
			}
		}
		if let Some(chunk) = line {
			chunks.push(chunk);
		}
	}
	chunks.sort_by_key(|c| c.id.inner());
	data.chunks = chunks;
	data
}

/// The dedupe ring, from its facts: one user's recorded outcomes replayed
/// through the same append-and-trim a write runs. Ordered by `(op id,
/// author)` — a set, not a history, so the order must be content's.
fn rings(unique: &[(&Fact<Op>, String)], data: &mut DBData) {
	let mut records: BTreeMap<&str, Vec<(&str, &str, &OpOutcome)>> = BTreeMap::new();
	for (fact, _) in unique {
		if let Op::RingRecord {
			user,
			op_id,
			outcome,
		} = &fact.op
		{
			records.entry(user.as_str()).or_default().push((
				op_id.as_str(),
				fact.author.as_str(),
				outcome,
			));
		}
	}
	for (user, mut records) in records {
		records.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
		for (op, _, outcome) in records {
			data.ops.record(user, op, outcome.clone());
		}
	}
}

/// One write onto the line: a set replaces the words, a tombstone takes
/// them, and history records the move the same way a replay always has.
fn land(write: &Write<'_>, line: &mut Option<Chunk>, history: &mut History) {
	match write.set {
		Some(chunk) => {
			if let Some(was) = line.replace(chunk.clone()) {
				history.supersede(was, chunk, &write.fact.author);
			}
		},
		None => {
			if let Some(was) = line.take() {
				history.delete(was, write.time, &write.fact.author);
				// The same sweep a replayed delete runs: the window lets go
				// where the op's own clock says it should, never "now".
				history.sweep(write.time);
			}
		},
	}
}

/// May this write stand on the line as it is?
fn applies(write: &Write<'_>, line: &Option<Chunk>) -> bool {
	match (write.set, write.base) {
		// A create stands on nothing.
		(Some(_), None) => line.is_none(),
		// An edit stands on the words it names.
		(Some(_), Some(base)) => on_value(line, base),
		// A delete stands on the words it takes.
		(None, Some(base)) => on_value(line, base),
		// A delete that names no words takes whatever stands.
		(None, None) => line.is_some(),
	}
}

fn on_value(line: &Option<Chunk>, base: &str) -> bool {
	line
		.as_ref()
		.is_some_and(|chunk| fnv1a(&chunk.value).to_string() == base)
}

/// The one write that moves next: least `(op, author)` among those that
/// stand — a tombstone before a set at the same coordinates, so a delete
/// keeps its word — or `None` when the line has come to rest.
fn pick(writes: &[Write<'_>], line: &Option<Chunk>) -> Option<usize> {
	writes
		.iter()
		.enumerate()
		.filter(|(_, write)| applies(write, line))
		.min_by(|(_, a), (_, b)| {
			(a.set.is_some(), a.id, a.fact.author.as_str()).cmp(&(
				b.set.is_some(),
				b.id,
				b.fact.author.as_str(),
			))
		})
		.map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::db::{dbchunk::DBChunk, view::CONFLICT_OF};

	fn base(value: &str) -> String { fnv1a(value).to_string() }

	fn set(
		author: &str,
		op: &str,
		id: ChunkId,
		value: &str,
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

	fn del(author: &str, op: &str, id: ChunkId, value: &str, at: u64) -> Fact<Op> {
		Fact::new(author, Op::ChunkDel {
			id,
			owner: author.into(),
			at,
			op_id: op.into(),
			base: Some(base(value)),
		})
	}

	/// An op from before op ids existed: no op id, no base.
	fn old(author: &str, value: &str, id: ChunkId, modified: u64) -> Fact<Op> {
		Fact::new(author, Op::ChunkSet {
			chunk: Box::new(Chunk {
				id,
				value: value.into(),
				owner: author.into(),
				created: 1,
				modified,
			}),
			op_id: String::new(),
			base: None,
		})
	}

	/// The fold of a set, comparable.
	fn folded(facts: &[Fact<Op>]) -> serde_json::Value {
		serde_json::to_value(ChunkSchema::fold(facts)).unwrap()
	}

	fn copy_ids(data: &DBData, original: ChunkId) -> Vec<ChunkId> {
		data
			.chunks
			.iter()
			.filter(|c| {
				DBChunk::from((*c).clone())
					.get_prop::<String>(CONFLICT_OF)
					.as_deref()
					== Some(original.to_quint().as_str())
			})
			.map(|c| c.id)
			.collect()
	}

	/// **A base-matching edit applies; a concurrent one becomes exactly one
	/// copy under the loser's own op.**
	#[test]
	fn a_base_matching_edit_applies_and_a_concurrent_one_becomes_a_copy() {
		let id: ChunkId = "lusab_babad".parse().unwrap();
		let seed = set("anna", "babab_babab", id, "# Notes\nseed", None);
		let anna = set(
			"anna",
			"kajad_babab",
			id,
			"# Notes\nanna's",
			Some(base("# Notes\nseed")),
		);
		let john = set(
			"john",
			"lusab_babad",
			id,
			"# Notes\njohn's",
			Some(base("# Notes\nseed")),
		);
		let data = ChunkSchema::fold(&[seed, anna.clone(), john.clone()]);

		assert_eq!(copy_ids(&data, id).len(), 1, "exactly one copy");
		let main = data.chunks.iter().find(|c| c.id == id).unwrap();
		assert_eq!(
			main.value, "# Notes\nanna's",
			"`kajad` sorts before `lusab`"
		);
		let copy = data.chunks.iter().find(|c| c.id != id).unwrap();
		assert_eq!(
			copy.id,
			conflict::conflict_id(id, "john", "lusab_babad"),
			"the copy is named by the losing op"
		);
		assert!(copy.value.contains("john's"));
		assert!(copy.value.contains("(lusab_babad)"));
	}

	/// **The fold is a function of the set, not of the slice** — every
	/// rotation of the same facts folds the same, duplicates included.
	#[test]
	fn the_fold_is_a_function_of_the_set_not_the_slice() {
		let id: ChunkId = "lusab_babad".parse().unwrap();
		let facts = [
			set("anna", "babab_babab", id, "# Notes\nseed", None),
			set(
				"anna",
				"babab_dabab",
				id,
				"# Notes\nanna's",
				Some(base("# Notes\nseed")),
			),
			set(
				"john",
				"kajad_babab",
				id,
				"# Notes\njohn's",
				Some(base("# Notes\nseed")),
			),
		];
		let expected = folded(&facts);
		for order in [[2, 0, 1], [1, 2, 0], [2, 1, 0], [1, 0, 2]] {
			let shuffled: Vec<Fact<Op>> = order.iter().map(|i| facts[*i].clone()).collect();
			assert_eq!(folded(&shuffled), expected, "delivery order {order:?}");
		}
		// A torn cargo re-delivered whole: the same state, unchanged.
		let doubled: Vec<Fact<Op>> = facts.iter().chain(facts.iter()).cloned().collect();
		assert_eq!(folded(&doubled), expected, "re-applying changes nothing");
	}

	/// **A chain longer than one edit survives the walk.** Each write names
	/// the version before it, and the fold carries the line forward one
	/// step at a time — no sorted pass can scramble it.
	#[test]
	fn a_chain_of_edits_lands_whole() {
		let id: ChunkId = "lusab_babad".parse().unwrap();
		let facts = [
			set("anna", "babab_babab", id, "one", None),
			set("anna", "babab_dabab", id, "two", Some(base("one"))),
			set("john", "kajad_babab", id, "three", Some(base("two"))),
			set("anna", "lusab_babad", id, "four", Some(base("three"))),
		];
		let data = ChunkSchema::fold(&facts);
		assert_eq!(
			data.chunks.iter().find(|c| c.id == id).unwrap().value,
			"four"
		);
		assert!(copy_ids(&data, id).is_empty(), "nobody raced anybody");
	}

	/// **A tombstone is a fact and wins.** A stale edit based on the deleted
	/// words becomes a copy, never a resurrection; the trash keeps the
	/// version the delete took; a restore — a create standing on nothing —
	/// brings the note back.
	#[test]
	fn a_tombstone_wins_and_a_restore_still_stands_on_it() {
		let id: ChunkId = "lusab_babad".parse().unwrap();
		let seed = set("anna", "babab_babab", id, "# Notes\nseed", None);
		let stored = set(
			"anna",
			"babab_dabab",
			id,
			"# Notes\nstored",
			Some(base("# Notes\nseed")),
		);
		let doomed = del("anna", "kajad_babab", id, "# Notes\nstored", 40);
		let stale = set(
			"john",
			"lusab_babad",
			id,
			"# Notes\nstale",
			Some(base("# Notes\nstored")),
		);
		let data =
			ChunkSchema::fold(&[seed.clone(), stored.clone(), doomed.clone(), stale.clone()]);
		assert!(
			data.chunks.iter().all(|c| c.id != id),
			"the note is gone, and not an absence: its fact is the tombstone"
		);
		assert_eq!(copy_ids(&data, id).len(), 1, "the stale edit is a copy");
		let steps: Vec<_> = data.history.steps(id).collect();
		assert_eq!(
			steps.len(),
			2,
			"the edit's step and the delete's trash entry"
		);
		assert_eq!(
			steps[0].was.value, "# Notes\nstored",
			"the newest step is the trash"
		);
		assert_eq!(steps[0].by, "anna");

		// A restore: the owner writes the old words back under a fresh op.
		// (The words differ from the deleted ones on purpose: a restore of
		// the *same* words re-arms every stale edit based on them — the
		// version is the words, and the fold says so.)
		let back = set("anna", "dabab_babab", id, "# Notes\nback again", None);
		let data = ChunkSchema::fold(&[seed, stored, doomed, stale, back]);
		assert_eq!(
			data.chunks.iter().find(|c| c.id == id).unwrap().value,
			"# Notes\nback again"
		);
	}

	/// **A delete beats a concurrent edit at the same base.** The tombstone
	/// "wins over anything older": the edit's words are kept, as a copy.
	#[test]
	fn a_concurrent_edit_loses_to_the_tombstone() {
		let id: ChunkId = "lusab_babad".parse().unwrap();
		let seed = set("anna", "babab_babab", id, "seed", None);
		let edit = set("john", "aaaad_babab", id, "john's", Some(base("seed")));
		let doomed = del("anna", "zzzzz_babab", id, "seed", 9);
		let data = ChunkSchema::fold(&[seed, edit, doomed]);
		assert!(data.chunks.iter().all(|c| c.id != id), "the delete stands");
		assert_eq!(copy_ids(&data, id).len(), 1, "the edit's words survive");
	}

	/// **Ops from before op ids fold in their own order**, so a log that
	/// came up from an old build still reads.
	#[test]
	fn legacy_ops_fold_in_their_own_order() {
		let id: ChunkId = "lusab_babad".parse().unwrap();
		let facts = [
			old("john", "first", id, 10),
			old("john", "second", id, 20),
			old("john", "third", id, 30),
		];
		let data = ChunkSchema::fold(&facts);
		assert_eq!(
			data.chunks.iter().find(|c| c.id == id).unwrap().value,
			"third"
		);
	}

	/// **A modern create stands on the old value too**: an edit from an
	/// upgraded box whose base names the words a legacy write left.
	#[test]
	fn a_modern_edit_stands_on_a_legacy_value() {
		let id: ChunkId = "lusab_babad".parse().unwrap();
		let mut legacy = old("john", "old words", id, 10);
		if let Op::ChunkSet { chunk, .. } = &mut legacy.op {
			chunk.value = "# Notes\nold words".into();
		}
		let edit = set(
			"nina",
			"babab_dabab",
			id,
			"# Notes\nnew words",
			Some(base("# Notes\nold words")),
		);
		let data = ChunkSchema::fold(&[legacy, edit]);
		assert_eq!(
			data.chunks.iter().find(|c| c.id == id).unwrap().value,
			"# Notes\nnew words"
		);
		assert!(copy_ids(&data, id).is_empty());
	}

	// ── the property: arbitrary interleavings ────────────────────────────
	//
	// Seeds are a fixed list, so a red run reproduces by re-running. The
	// generator is the shape, the seed picks the names; the shuffle is the
	// delivery order, and nothing about it may reach the state.

	const SEEDS: [u64; 8] = [1, 2, 3, 5, 8, 13, 21, 34];

	/// xorshift64 — small, deterministic, no dependency. `0` is a fixed
	/// point, hence the `| 1`.
	struct Rng(u64);

	impl Rng {
		fn new(seed: u64) -> Self { Self(seed | 1) }

		fn next(&mut self) -> u64 {
			let mut x = self.0;
			x ^= x << 13;
			x ^= x >> 7;
			x ^= x << 17;
			self.0 = x;
			x
		}

		fn below(&mut self, n: u64) -> u64 { self.next() % n }

		fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
			&xs[self.below(xs.len() as u64) as usize]
		}
	}

	fn shuffle<T>(xs: &mut [T], rng: &mut Rng) {
		for i in (1..xs.len()).rev() {
			let j = rng.below((i + 1) as u64) as usize;
			xs.swap(i, j);
		}
	}

	/// What one generated note is promised to fold to: the value on the
	/// main line (or none, tombstoned), and the losing `(author, op)` pairs
	/// whose words must survive as copies under derived ids.
	struct Expected {
		id: ChunkId,
		main: Option<String>,
		copies: Vec<(String, String)>,
	}

	/// Op names are born ordered so the *shape* fixes the outcome: chain
	/// writes start `a`, a race's two entries are `b` and `c` (so `b` holds
	/// the line), and a stale edit starts `z`. The seed still varies authors,
	/// values and interleaving.
	fn race_note(rng: &mut Rng, id: ChunkId, n: &mut u64) -> (Vec<Fact<Op>>, Expected) {
		let authors = ["anna", "john", "nina"];
		let mut facts = Vec::new();
		let seed_value = format!("seed-{}", id.inner());
		facts.push(set("anna", &op_name(n, 'a'), id, &seed_value, None));

		let a = rng.pick(&authors).to_string();
		let b = loop {
			let b = rng.pick(&authors).to_string();
			if b != a {
				break b;
			}
		};
		let (ao, bo) = (op_name(n, 'b'), op_name(n, 'c'));
		let (av, bv) = (format!("{a}-edit"), format!("{b}-edit"));
		facts.push(set(&a, &ao, id, &av, Some(base(&seed_value))));
		facts.push(set(&b, &bo, id, &bv, Some(base(&seed_value))));
		// `b…` sorts before `c…`, so a's write holds the line and b's wins.
		let mut current = av;
		for _ in 0..2 {
			let author = rng.pick(&authors).to_string();
			let op = op_name(n, 'a');
			let value = format!("{author}-chain-{op}");
			facts.push(set(&author, &op, id, &value, Some(base(&current))));
			current = value;
		}
		(facts, Expected {
			id,
			main: Some(current),
			copies: vec![(b, bo)],
		})
	}

	fn chain_note(rng: &mut Rng, id: ChunkId, n: &mut u64) -> (Vec<Fact<Op>>, Expected) {
		let authors = ["anna", "john", "nina"];
		let mut facts = Vec::new();
		let mut current = format!("seed-{}", id.inner());
		facts.push(set("john", &op_name(n, 'a'), id, &current, None));
		for _ in 0..3 {
			let author = rng.pick(&authors).to_string();
			let op = op_name(n, 'a');
			let value = format!("{author}-chain-{op}");
			facts.push(set(&author, &op, id, &value, Some(base(&current))));
			current = value;
		}
		(facts, Expected {
			id,
			main: Some(current),
			copies: Vec::new(),
		})
	}

	fn tombstone_note(
		rng: &mut Rng,
		id: ChunkId,
		n: &mut u64,
	) -> (Vec<Fact<Op>>, Expected) {
		let authors = ["anna", "john", "nina"];
		let mut facts = Vec::new();
		let seed_value = format!("seed-{}", id.inner());
		facts.push(set("nina", &op_name(n, 'a'), id, &seed_value, None));
		// One edit moves the line, then a delete takes it.
		let stored = format!("stored-{}", id.inner());
		let edit_op = op_name(n, 'a');
		facts.push(set("nina", &edit_op, id, &stored, Some(base(&seed_value))));
		facts.push(del("nina", &op_name(n, 'a'), id, &stored, 40));
		// A stale edit based on the very first words: words, not a
		// resurrection.
		let stale = rng.pick(&authors).to_string();
		let stale_op = op_name(n, 'z');
		facts.push(set(
			&stale,
			&stale_op,
			id,
			&format!("{stale}-stale"),
			Some(base(&seed_value)),
		));
		// …and a restore, the owner writing the old words back.
		let restored = format!("restored-{}", id.inner());
		facts.push(set("nina", &op_name(n, 'a'), id, &restored, None));
		(facts, Expected {
			id,
			main: Some(restored),
			copies: vec![(stale, stale_op)],
		})
	}

	/// The next op's name: a letter that fixes its branch, then a counter.
	fn op_name(n: &mut u64, branch: char) -> String {
		*n += 1;
		format!("{branch}{n:04}")
	}

	/// One generated world: two notes, and the shape each one promises.
	fn a_world(seed: u64) -> (Vec<Fact<Op>>, Vec<Expected>) {
		let mut rng = Rng::new(seed);
		let mut n = 0;
		let mut facts = Vec::new();
		let mut expected = Vec::new();
		for note in 0..3u32 {
			let id = ChunkId::from(0x4000_0000 | (seed as u32 & 0x00ff_ffff) << 4 | note);
			let (mut fs, ex) = match rng.below(3) {
				0 => chain_note(&mut rng, id, &mut n),
				1 => race_note(&mut rng, id, &mut n),
				_ => tombstone_note(&mut rng, id, &mut n),
			};
			facts.append(&mut fs);
			expected.push(ex);
		}
		(facts, expected)
	}

	/// **The property.** Random worlds, random delivery orders: the fold is
	/// the same state every time; every fact re-delivered changes nothing;
	/// every concurrent edit's loser is exactly one copy under an id derived
	/// from its own op; and no two chunks ever share an id.
	#[test]
	fn arbitrary_interleavings_fold_to_one_state() {
		for seed in SEEDS {
			let (facts, expected) = a_world(seed);
			let want = folded(&facts);
			for round in 0..8u64 {
				let mut rng = Rng::new(seed.wrapping_mul(31).wrapping_add(round));
				let mut shuffled = facts.clone();
				shuffle(&mut shuffled, &mut rng);
				assert_eq!(folded(&shuffled), want, "seed {seed}, delivery {round}");

				// A torn cargo re-sent whole: nothing new lands.
				let mut torn = shuffled.clone();
				torn.extend(facts.clone());
				shuffle(&mut torn, &mut rng);
				assert_eq!(folded(&torn), want, "seed {seed}, duplicate delivery");
			}

			// The shapes, read off the folded state itself.
			let data = ChunkSchema::fold(&facts);
			let mut ids = std::collections::BTreeSet::new();
			for chunk in &data.chunks {
				assert!(
					ids.insert(chunk.id),
					"seed {seed}: two chunks named {}",
					chunk.id
				);
			}
			for ex in &expected {
				let copies = copy_ids(&data, ex.id);
				assert_eq!(copies.len(), ex.copies.len(), "seed {seed}: copy count");
				for (author, op) in &ex.copies {
					let want_id = conflict::conflict_id(ex.id, author, op);
					assert!(
						copies.contains(&want_id),
						"seed {seed}: the copy is named by ({author}, {op})"
					);
					let copy = data.chunks.iter().find(|c| c.id == want_id).unwrap();
					assert!(
						copy.value.contains(&format!("({op})")),
						"seed {seed}: the copy says which op it was"
					);
				}
				match &ex.main {
					Some(value) => {
						let main: Vec<_> = data.chunks.iter().filter(|c| c.id == ex.id).collect();
						assert_eq!(main.len(), 1, "seed {seed}: one main line");
						assert_eq!(&main[0].value, value, "seed {seed}: the line walked whole");
					},
					None => assert!(
						data.chunks.iter().all(|c| c.id != ex.id),
						"seed {seed}: tombstoned"
					),
				}
			}
		}
	}
}
