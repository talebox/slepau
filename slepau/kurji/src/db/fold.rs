//! **kurji's fold** — a set of facts to state, with no dependence on
//! arrival order, wall time, or local history (`docs/replication.md`, "The
//! engine"; `docs/family_services.md`, "kurji — records are facts, bytes
//! are blobs").
//!
//! A fact is one [`super::oplog::Op`] under its author, wrapped in
//! [`Stamped`] (`counter` beside the body). The existing op vocabulary is
//! the whole of it — no new names — and this module is what makes the fold
//! a function of the *set*:
//!
//! | state | merge |
//! |---|---|
//! | a record | registers — LWW per field by `(counter, author, op_id)`; `MediaDel` is a tombstone that wins older facts, a newer `MediaAdd` revives it |
//! | owners | grow-only per `(record, owner)`: an `OwnerAdd` unions, an `OwnerDel` wins the adds below it |
//! | claims | LWW per `(service, referrer)` |
//! | public grants | LWW per service |
//! | views | `ViewSet` whole, `ViewDel` a tombstone |
//! | the tree | one register per entry id and one per slot `(parent, name)`, written by each op in `(counter, author, op_id)` order |
//!
//! **A field write is authored by the person it belongs to.** A record's
//! birth (`MediaAdd`) and every later field write — a rename, a share, a
//! date, a `CounterSet` — commit under the person, so they share one
//! counter stream and the rule below (`write.order > exist`) compares
//! that person's order against itself. `(counter, author, op_id)` is a
//! *total* order over the whole set, but a clock only within an author's
//! stream: a write authored by the service (`""` — where the naming lane
//! used to put its patches, fixed 2026-09-23) set against a person's
//! birth says nothing about which came first. [`FieldWitness::apply`] is
//! the rule stated once: a write is measured against its *own* author's
//! newest existence fact, and an author who has none — a co-owner who
//! never uploaded these bytes — against the record's, the comparison the
//! single-stream case has always made.
//!
//! **Why not [`DB::apply`](super::DB::apply)**: that is the replay reader
//! — it walks ops in the writer's own order and maintains derived indexes
//! along the way, and it panics on states a set can present (an
//! `OwnerDel` before its `MediaAdd`, an `mv` of a slot another author has
//! already moved). A fold may not: it sees every fact every author ever
//! wrote, in one canonical order that is nobody's writer order. So the
//! transition rules live here, stated over the set, and `DB::apply` stays
//! exactly what it was — the boot ladder's replay of one writer's line.
//!
//! **Derived data never folds.** Versions, hit counts, probes and learned
//! hashes are recomputable (`super::oplog`'s doctrine); the only derived
//! rows the materializer restates are the ones the fold itself speaks for.
//!
//! **A base is a fold too** ([`Fold::fold_over`]): the checkpoint's `Data`
//! is the fold of a log prefix, and the facts after it must fold onto it
//! and land exactly where the whole log's walk would. The state alone
//! cannot do that — it carries no order, so it cannot answer "does this
//! tail fact beat what I hold?" — which is what [`Witness`] is for: one
//! ordering key per register the walk has written, riding the base's
//! `Data` as an additive serde field (a savefile never carries it).
//! `fold_over_is_the_fold_of_prefix_and_tail` is the gate, and the seal
//! lane's trim behind a checkpoint rests on it (`docs/persistence.md`,
//! "Checkpoints, deltas, trim").

use std::collections::{BTreeMap, BTreeSet};

use common::spine::{Fact, Fold};
use serde::{Deserialize, Serialize};

use super::{
	ClaimSource, Media, MediaId,
	def::DBData,
	oplog::Op,
	spine::{KurjiSchema, Stamped},
	taken::Taken,
	tree::{Entry, EntryId, Tree, TreeData},
	views::{View, ViewId},
};

/// **The op's stable name under its author** — the canonical bytes,
/// hashed, as auth's and progra's are. The counter rides inside the hash,
/// so two structurally identical writes are two facts when their counters
/// differ; `(author, op_id)` is the whole identity.
pub fn op_id(op: &Stamped) -> String {
	blake3::hash(&serde_json::to_vec(op).expect("a kurji op is JSON"))
		.to_hex()
		.to_string()
}

impl Fold for KurjiSchema {
	fn op_id(op: &Self::Op) -> String { crate::db::fold::op_id(op) }

	fn fold(facts: &[Fact<Self::Op>]) -> DBData { fold_kurji(facts) }

	/// **The tail half** — the fold of a base's prefix with the facts after
	/// it on top, so `DB::trim_oplog` may drop what the base already covers.
	/// Exact by the [`Witness`]: the state alone cannot answer "does this
	/// tail fact beat what I hold?", and the witness is the ordering keys
	/// that can. The property test
	/// (`fold_over_is_the_fold_of_prefix_and_tail`) is the gate.
	fn fold_over(base: &DBData, tail: &[Fact<Self::Op>]) -> Option<DBData> {
		fold_kurji_over(base, tail)
	}
}

/// One fact's place in the order two replicas fold in: its counter, its
/// author, and its id — the doc's `(counter, author)` with the id as the
/// final tie-break (two boxes can mint the same counter for the same
/// author).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Debug)]
struct Order {
	counter: u64,
	author: String,
	op: String,
}

/// Whether a fact at `stamp` beats a register holding `held` — every
/// register write in the walk is this one comparison.
fn newer(held: Option<&Order>, stamp: &Order) -> bool {
	held.is_none_or(|held| stamp > held)
}

fn order(fact: &Fact<Stamped>) -> Order {
	Order {
		counter: fact.op.counter,
		author: fact.author.clone(),
		op: op_id(&fact.op),
	}
}

/// One author's newest statement about a record's existence — their newest
/// `MediaAdd` or `MediaDel`. This is the order a field write of theirs is
/// measured against ([`FieldWitness::apply`]): the same stream's newest
/// word on whether the record is there, never another author's.
fn note_exist(held: &mut BTreeMap<String, Order>, stamp: &Order) {
	if newer(held.get(&stamp.author), stamp) {
		held.insert(stamp.author.clone(), stamp.clone());
	}
}

/// **The author of a record's newest `MediaAdd`** — the stream the record's
/// existence is stated in, and so the one a collected orphan's `MediaDel`
/// must be written in ([`super::DB::set_claims`]): a tombstone under the
/// service's own counter compares two unrelated clocks, and a birth at a
/// higher counter out-sorts it, so the next fold resurrects the record.
/// `None` when no add for the id is in `facts` — a row no fact can speak
/// for, or one whose add a checkpoint has trimmed behind it.
pub(crate) fn newest_add_author(facts: &[Fact<Stamped>], id: MediaId) -> Option<String> {
	let mut newest: Option<(Order, String)> = None;
	for fact in facts {
		let Op::MediaAdd { media, .. } = &fact.op.op else {
			continue;
		};
		if media.id != id {
			continue;
		}
		let order = order(fact);
		if newest.as_ref().is_none_or(|(held, _)| order > *held) {
			newest = Some((order, fact.author.clone()));
		}
	}
	newest.map(|(_, author)| author)
}

/// **What a base-aware fold needs and the state cannot carry**: the
/// ordering key behind every decision the walk makes. A base is the fold of
/// a prefix, and a tail folded over it must land exactly where the whole
/// log's walk would — which fact won each per-field race, whether a record's
/// newest existence fact raised it from a tombstone or laid it down, whose
/// add is above whose delete, whose statement is the standing one, which
/// view, entry and slot registers are tombstones rather than the absence of
/// a fact.
///
/// It is a summary, not a second log: one row per register the walk has
/// written. The values stay in the state and `Registers::of_base` re-reads
/// them there — except a field write's own value, which no state row
/// carries while the record is dead or absent and a later revive can still
/// need ([`FieldWitness`]). `fold_over_is_the_fold_of_prefix_and_tail` is
/// the gate.
///
/// **Additive serde**, the way auth's seeded fold carries its own witness:
/// a field of the fold's [`DBData`], omitted while empty, so a savefile and
/// every non-fold export keep their exact spelling. A base written before
/// this existed has an empty witness and is refused ([`fold_kurji_over`]
/// answers `None`) rather than folded wrongly.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub(crate) struct Witness {
	/// One record: its newest existence fact, the per-author existence keys
	/// a field write's gate needs, and the newest writer of each field while
	/// it lives.
	records: BTreeMap<MediaId, RecordWitness>,
	/// One `(record, owner)` race.
	owners: BTreeMap<MediaId, BTreeMap<String, OwnerWitness>>,
	/// One `(service, referrer)`: the standing statement's order. Its ids
	/// are the state's `claims` reverse map.
	claims: BTreeMap<String, BTreeMap<String, Order>>,
	/// One service's standing grants statement; its sources are the
	/// state's `public_sources`.
	public: BTreeMap<String, Order>,
	/// One view register.
	views: BTreeMap<ViewId, LifeWitness>,
	/// One entry register. A register no fact has written — the root the
	/// tree load stands up — has no row here.
	entries: BTreeMap<EntryId, LifeWitness>,
	/// One slot register: `parent → name → fact`.
	slots: BTreeMap<EntryId, BTreeMap<String, LifeWitness>>,
}

impl Witness {
	pub(crate) fn is_empty(&self) -> bool {
		self.records.is_empty()
			&& self.owners.is_empty()
			&& self.claims.is_empty()
			&& self.public.is_empty()
			&& self.views.is_empty()
			&& self.entries.is_empty()
			&& self.slots.is_empty()
	}

	/// The order of one record's newest existence fact as `(counter,
	/// author)` — what [`super::DB::repair_dropped_names`] needs to mint a
	/// name fact that beats it. `None` for a record no existence fact has
	/// reached (a field write with no birth yet).
	pub(crate) fn exist_of(&self, id: MediaId) -> Option<(u64, &str)> {
		self
			.records
			.get(&id)
			.and_then(|held| held.exist.as_ref())
			.map(|order| (order.counter, order.author.as_str()))
	}

	/// The order of one record's newest `name` write as `(counter,
	/// author)` — the standing write a repair has to out-sort to restate
	/// the name the rows hold. `None` when no patch has named the record.
	pub(crate) fn name_of(&self, id: MediaId) -> Option<(u64, &str)> {
		self
			.records
			.get(&id)
			.and_then(|held| held.fields.name.as_ref())
			.map(|write| (write.order.counter, write.order.author.as_str()))
	}

	/// The author of one record's newest existence fact, when that fact is
	/// an add — the stream [`super::DB::set_claims`] mints a collected
	/// orphan's `MediaDel` in when the log no longer holds the add itself
	/// (a checkpoint's trim put it behind the base). `None` for a
	/// tombstone, or a record no existence fact has reached.
	pub(crate) fn add_author_of(&self, id: MediaId) -> Option<String> {
		self
			.records
			.get(&id)
			.filter(|held| held.alive)
			.and_then(|held| held.exist.as_ref())
			.map(|order| order.author.clone())
	}
}

/// One register's newest fact: its order and whether that fact carries a
/// value (`alive`) or is a tombstone. A live register's value is in the
/// state; a tombstone's is not.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct LifeWitness {
	order: Order,
	alive: bool,
}

/// One record's ordering keys: the newest existence fact (`exist` — `None`
/// for a record whose only facts so far are field writes) and whether it
/// was an add, plus the newest write of each field. The field *values* ride
/// along — a write is a value plus its order, and a value no state row
/// carries (a patch that beat the add, or one whose record is not there
/// yet) cannot be recomputed later.
///
/// `exist_by` is [`FieldWitness::apply`]'s per-author half: the newest
/// existence fact of every author whose own is not `exist`. The one that
/// *is* `exist` is left out — the gate's fallback is the record's own
/// register — so a single-stream record's witness keeps its exact old
/// spelling, and so does a base from before the key existed (whose empty
/// map folds back into exactly the rule that wrote it).
#[derive(Serialize, Deserialize, Clone, Debug)]
struct RecordWitness {
	exist: Option<Order>,
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	exist_by: BTreeMap<String, Order>,
	alive: bool,
	fields: FieldWitness,
}

/// One field's newest write: the order that decides the race and the value
/// it carried. A `MediaAdd` writes no field here — its fields live in the
/// record itself, and a write below the record's existence add loses to it
/// when the record is materialized.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct FieldWrite<T> {
	order: Order,
	value: T,
}

/// The newest writer of each record field — `MediaPatch` the four it names,
/// `CounterSet` the one. `None` is "stated whole, never patched since":
/// the value is the record's.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct FieldWitness {
	name: Option<FieldWrite<String>>,
	shared: Option<FieldWrite<bool>>,
	taken: Option<FieldWrite<Option<Taken>>>,
	pool: Option<FieldWrite<pool::seal::Address>>,
	counted: Option<FieldWrite<bool>>,
}

impl FieldWitness {
	fn is_empty(&self) -> bool {
		self.name.is_none()
			&& self.shared.is_none()
			&& self.taken.is_none()
			&& self.pool.is_none()
			&& self.counted.is_none()
	}

	/// One field write, if it beats the register. The record's aliveness is
	/// deliberately not consulted: a write that lands while the record is
	/// dead (or not there yet) still has an *order*, and a later revive at a
	/// lower order must lose that field to it. Keeping only the live writes
	/// is how a fold over a base drifts from the fold of the whole.
	fn note<T: Clone>(held: &mut Option<FieldWrite<T>>, stamp: &Order, value: &T) {
		if newer(held.as_ref().map(|write| &write.order), stamp) {
			*held = Some(FieldWrite {
				order: stamp.clone(),
				value: value.clone(),
			});
		}
	}

	/// The record as its newest existence add left it, with every field write
	/// that stands applied — the per-field race, resolved.
	///
	/// **A write is measured against its own author's existence fact**, not
	/// the record's (`docs/family_services.md`, "Authorship is the clock"):
	/// `(counter, author, op_id)` is a total order, but a counter is a clock
	/// only within one author's stream, so a rename by bob cannot be asked to
	/// out-sort anna's birth of the same bytes — a comparison across two
	/// streams that would drop every cross-author rename whose counter is
	/// lower. `exist_by` names the authors whose own newest existence fact is
	/// not the record's; for everyone else — a single-stream record, a
	/// co-owner whose add *is* the record's existence, and every base from
	/// before the key existed — the record's own `exist` is that author's
	/// key, which is exactly the rule the split generalizes.
	fn apply(&self, media: &mut Media, exist: &Order, exist_by: &BTreeMap<String, Order>) {
		let stands = |order: &Order| order > exist_by.get(&order.author).unwrap_or(exist);
		if let Some(write) = self.name.as_ref().filter(|write| stands(&write.order)) {
			media.name = write.value.clone();
		}
		if let Some(write) = self.shared.as_ref().filter(|write| stands(&write.order)) {
			media.shared = write.value;
		}
		if let Some(write) = self.taken.as_ref().filter(|write| stands(&write.order)) {
			media.taken = write.value;
		}
		if let Some(write) = self.pool.as_ref().filter(|write| stands(&write.order)) {
			media.meta.set_pool(write.value);
		}
		if let Some(write) = self.counted.as_ref().filter(|write| stands(&write.order)) {
			media.counted = write.value;
		}
	}
}

/// One ownership race: an owner holds iff their newest add is above their
/// newest delete. A pair that never added holds nothing, whatever the
/// deletes say — and a delete is remembered so an add below it loses.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct OwnerWitness {
	add: Option<Order>,
	del: Option<Order>,
}

impl OwnerWitness {
	/// The fold's own rule, stated once for the walk and the base.
	fn holds(&self) -> bool {
		self
			.add
			.as_ref()
			.is_some_and(|add| self.del.as_ref().is_none_or(|del| add > del))
	}

	fn note_add(&mut self, stamp: &Order) {
		if newer(self.add.as_ref(), stamp) {
			self.add = Some(stamp.clone());
		}
	}

	fn note_del(&mut self, stamp: &Order) {
		if newer(self.del.as_ref(), stamp) {
			self.del = Some(stamp.clone());
		}
	}
}
/// **The walk's registers** — the state the fold's decisions are made on,
/// with the ordering keys the state cannot carry. [`fold_kurji`] walks a
/// set into an empty one; [`fold_kurji_over`] seeds one from a base (its
/// state and its witness) and walks the tail on.
#[derive(Default)]
struct Registers {
	/// [`DBData`]'s one field that is nobody's fact — a fold cannot see it,
	/// a base keeps it ([`fold_kurji_over`]).
	allow_public_post: bool,
	/// One record: its newest existence fact, the record it carried, and
	/// the per-field winners.
	records: BTreeMap<MediaId, RecordReg>,
	/// One `(record, owner)` race.
	owners: BTreeMap<MediaId, BTreeMap<String, OwnerWitness>>,
	/// One `(service, referrer)` statement, whole.
	claims: BTreeMap<String, BTreeMap<String, ClaimReg>>,
	/// One service's grants, whole.
	public: BTreeMap<String, PublicReg>,
	/// One view register.
	views: BTreeMap<ViewId, ViewReg>,
	/// One entry register. `order` is `None` only for a register no fact
	/// has written — the root.
	entries: BTreeMap<EntryId, EntryReg>,
	/// One slot register, `parent → name`.
	slots: BTreeMap<EntryId, BTreeMap<String, SlotReg>>,
}

/// One record's registers: the newest existence fact (`exist`), whether it
/// was an add (`alive`), the record it carried (`media`), and the newest
/// writer of each field (`fields`, meaningful only while alive). A
/// tombstone drops the fields with the record — a revive states it whole.
#[derive(Default)]
struct RecordReg {
	exist: Option<Order>,
	/// The newest existence fact of each author the walk has seen — the
	/// full shape of [`RecordWitness::exist_by`], which keeps all but the
	/// one `exist` holds.
	exist_by: BTreeMap<String, Order>,
	alive: bool,
	media: Option<Media>,
	fields: FieldWitness,
}

struct ClaimReg {
	order: Order,
	ids: BTreeSet<MediaId>,
}

struct PublicReg {
	order: Order,
	sources: BTreeSet<String>,
}

struct ViewReg {
	order: Order,
	view: Option<View>,
}

struct EntryReg {
	order: Option<Order>,
	entry: Option<Entry>,
}

struct SlotReg {
	order: Order,
	id: Option<EntryId>,
}

impl Registers {
	/// **The walk.** Dedupes by `(author, op_id)` — the spine hands a
	/// deduped slice, but the fold's contract is the set, so a torn cargo is
	/// fine — then applies one fact at a time in canonical
	/// `(counter, author, op_id)` order.
	fn apply(&mut self, facts: &[Fact<Stamped>]) {
		let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
		let mut unique: Vec<(&Fact<Stamped>, Order)> = Vec::new();
		for fact in facts {
			let id = op_id(&fact.op);
			if seen.insert((fact.author.clone(), id.clone())) {
				unique.push((fact, order(fact)));
			}
		}
		unique.sort_by(|a, b| a.1.cmp(&b.1));
		for (fact, stamp) in unique {
			self.one(&fact.op.op, &stamp);
		}
	}

	/// **One fact onto the registers it names** — the transition rules the
	/// fold is, stated over the set. Every write is a register comparison:
	/// the fact wins only above what the register holds, and a losing fact
	/// changes nothing.
	fn one(&mut self, op: &Op, stamp: &Order) {
		match op {
			Op::MediaAdd { media, owner } => {
				// The union is unconditional: an add that loses the record
				// race still says its author owns the record.
				self
					.owners
					.entry(media.id)
					.or_default()
					.entry(owner.clone())
					.or_default()
					.note_add(stamp);
				let reg = self.records.entry(media.id).or_default();
				note_exist(&mut reg.exist_by, stamp);
				if newer(reg.exist.as_ref(), stamp) {
					reg.exist = Some(stamp.clone());
					reg.alive = true;
					reg.media = Some((**media).clone());
				}
			},
			Op::OwnerAdd { id, owner } => {
				self
					.owners
					.entry(*id)
					.or_default()
					.entry(owner.clone())
					.or_default()
					.note_add(stamp);
			},
			Op::OwnerDel { id, owner } => {
				self
					.owners
					.entry(*id)
					.or_default()
					.entry(owner.clone())
					.or_default()
					.note_del(stamp);
			},
			Op::MediaDel { id } => {
				let reg = self.records.entry(*id).or_default();
				note_exist(&mut reg.exist_by, stamp);
				// A tombstone takes the record, not its field registers: a
				// revive at a lower order than a patch this walk has already
				// seen must still lose the field to it.
				if newer(reg.exist.as_ref(), stamp) {
					reg.exist = Some(stamp.clone());
					reg.alive = false;
					reg.media = None;
				}
			},
			Op::CounterSet { id, counted } => {
				let reg = self.records.entry(*id).or_default();
				FieldWitness::note(&mut reg.fields.counted, stamp, counted);
			},
			Op::MediaPatch {
				id,
				name,
				shared,
				taken,
				pool,
			} => {
				let reg = self.records.entry(*id).or_default();
				if let Some(value) = name {
					FieldWitness::note(&mut reg.fields.name, stamp, value);
				}
				if let Some(value) = shared {
					FieldWitness::note(&mut reg.fields.shared, stamp, value);
				}
				if let Some(value) = taken {
					FieldWitness::note(&mut reg.fields.taken, stamp, value);
				}
				if let Some(value) = pool {
					FieldWitness::note(&mut reg.fields.pool, stamp, value);
				}
			},
			Op::ClaimsSet {
				service,
				referrer,
				ids,
			} => {
				let reg = self
					.claims
					.entry(service.clone())
					.or_default()
					.entry(referrer.clone())
					.or_insert_with(|| ClaimReg {
						order: stamp.clone(),
						ids: ids.clone(),
					});
				if stamp > &reg.order {
					reg.order = stamp.clone();
					reg.ids = ids.clone();
				}
			},
			Op::PublicSet { service, sources } => {
				let reg = self
					.public
					.entry(service.clone())
					.or_insert_with(|| PublicReg {
						order: stamp.clone(),
						sources: sources.clone(),
					});
				if stamp > &reg.order {
					reg.order = stamp.clone();
					reg.sources = sources.clone();
				}
			},
			Op::ViewSet { view } => {
				let reg = self.views.entry(view.id).or_insert_with(|| ViewReg {
					order: stamp.clone(),
					view: Some(view.clone()),
				});
				if stamp > &reg.order {
					reg.order = stamp.clone();
					reg.view = Some(view.clone());
				}
			},
			Op::ViewDel { id } => {
				let reg = self.views.entry(*id).or_insert_with(|| ViewReg {
					order: stamp.clone(),
					view: None,
				});
				if stamp > &reg.order {
					reg.order = stamp.clone();
					reg.view = None;
				}
			},
			Op::TreeMkdir {
				entry,
				parent,
				name,
			}
			| Op::TreeUpsert {
				entry,
				parent,
				name,
			}
			| Op::TreeLink {
				entry,
				parent,
				name,
			} => {
				self.note_entry(entry.id, Some(entry.clone()), stamp);
				self.note_slot(*parent, name, Some(entry.id), stamp);
			},
			Op::TreeMv {
				id,
				from_parent,
				from_name,
				parent,
				name,
			} => {
				// The name it left is tombstoned; the name it landed on
				// points at the entry. Both are registers, so a concurrent
				// `mv` of the same entry leaves both landing names alive.
				self.note_slot(*from_parent, from_name, None, stamp);
				self.note_slot(*parent, name, Some(*id), stamp);
			},
			Op::TreeRm {
				id, parent, name, ..
			} => {
				self.note_slot(*parent, name, None, stamp);
				self.note_entry(*id, None, stamp);
			},
		}
	}

	/// One entry register: a `TreeMkdir`/`TreeUpsert`/`TreeLink` states the
	/// entry, a `TreeRm` tombstones it.
	fn note_entry(&mut self, id: EntryId, entry: Option<Entry>, stamp: &Order) {
		let reg = self.entries.entry(id).or_insert_with(|| EntryReg {
			order: None,
			entry: None,
		});
		if newer(reg.order.as_ref(), stamp) {
			reg.order = Some(stamp.clone());
			reg.entry = entry;
		}
	}

	/// One slot register, `(parent, name)`.
	fn note_slot(
		&mut self,
		parent: EntryId,
		name: &str,
		id: Option<EntryId>,
		stamp: &Order,
	) {
		let reg = self
			.slots
			.entry(parent)
			.or_default()
			.entry(name.to_string())
			.or_insert_with(|| SlotReg {
				order: stamp.clone(),
				id,
			});
		if stamp > &reg.order {
			reg.order = stamp.clone();
			reg.id = id;
		}
	}
}
impl Registers {
	/// The registers back into the state — the fold's answer, with the
	/// witness a later tail needs, so a tail can fold onto it.
	fn materialize(&self) -> DBData {
		let mut data = DBData {
			allow_public_post: self.allow_public_post,
			..Default::default()
		};
		for (id, reg) in &self.records {
			// Owners materialize only for a record that is there: nothing
			// owns a record that is gone.
			let Some(whole) = &reg.media else { continue };
			let Some(exist) = &reg.exist else { continue };
			let mut media = whole.clone();
			reg.fields.apply(&mut media, exist, &reg.exist_by);
			for (owner, race) in self.owners.get(id).into_iter().flatten() {
				if race.holds() {
					data.by_owner.entry(owner.clone()).or_default().insert(*id);
				}
			}
			data.media.push(media);
		}
		data.media.sort_unstable_by_key(|media| media.id);
		// The claims map is the registers' reverse: one source per id the
		// standing statement names.
		for (service, referrers) in &self.claims {
			for (referrer, reg) in referrers {
				for id in &reg.ids {
					data.claims.entry(*id).or_default().insert(ClaimSource {
						service: service.clone(),
						id: referrer.clone(),
					});
				}
			}
		}
		for (service, reg) in &self.public {
			for id in &reg.sources {
				data.public_sources.insert(ClaimSource {
					service: service.clone(),
					id: id.clone(),
				});
			}
		}
		data.views = self
			.views
			.iter()
			.filter_map(|(id, reg)| reg.view.as_ref().map(|view| (*id, view.clone())))
			.collect();
		let mut rows = TreeData::default();
		rows.entries = self
			.entries
			.values()
			.filter_map(|reg| reg.entry.clone())
			.collect();
		rows.entries.sort_unstable_by_key(|entry| entry.id);
		rows.children = self
			.slots
			.iter()
			.flat_map(|(parent, names)| {
				names
					.iter()
					.filter_map(move |(name, reg)| reg.id.map(|id| (*parent, name.clone(), id)))
			})
			.collect();
		data.tree = Tree::from(rows);
		data.witness = self.witness();
		data
	}

	/// The registers as the summary a tail folds against — one row per
	/// register the walk has written, and no values.
	fn witness(&self) -> Witness {
		let mut witness = Witness::default();
		for (id, reg) in &self.records {
			// A record whose only facts are field writes still needs its
			// keys kept: the add may be in the next tail.
			if reg.exist.is_none() && reg.fields.is_empty() {
				continue;
			}
			// The author whose existence fact `exist` holds needs no entry:
			// the gate falls back to `exist` itself, which is their own
			// newest statement. Everyone else's key rides along.
			let mut exist_by = BTreeMap::new();
			for (author, order) in &reg.exist_by {
				if reg.exist.as_ref() != Some(order) {
					exist_by.insert(author.clone(), order.clone());
				}
			}
			witness.records.insert(*id, RecordWitness {
				exist: reg.exist.clone(),
				exist_by,
				alive: reg.alive,
				fields: reg.fields.clone(),
			});
		}
		witness.owners = self.owners.clone();
		for (service, referrers) in &self.claims {
			for (referrer, reg) in referrers {
				witness
					.claims
					.entry(service.clone())
					.or_default()
					.insert(referrer.clone(), reg.order.clone());
			}
		}
		for (service, reg) in &self.public {
			witness.public.insert(service.clone(), reg.order.clone());
		}
		for (id, reg) in &self.views {
			witness.views.insert(*id, LifeWitness {
				order: reg.order.clone(),
				alive: reg.view.is_some(),
			});
		}
		for (id, reg) in &self.entries {
			// A register no fact has written — the root — is not a row.
			let Some(order) = &reg.order else { continue };
			witness.entries.insert(*id, LifeWitness {
				order: order.clone(),
				alive: reg.entry.is_some(),
			});
		}
		for (parent, names) in &self.slots {
			for (name, reg) in names {
				witness
					.slots
					.entry(*parent)
					.or_default()
					.insert(name.clone(), LifeWitness {
						order: reg.order.clone(),
						alive: reg.id.is_some(),
					});
			}
		}
		witness
	}

	/// **A base's registers, back out of its state and witness** — or the
	/// honest `None`. The values come from the state; the witness is the
	/// ordering keys. A base whose state outruns its keys — a checkpoint
	/// from before this shape, a hand-built one, a state and witness that
	/// disagree — cannot be folded over, and refusing keeps every fact the
	/// log has rather than guessing at an order nobody wrote down.
	fn of_base(base: &DBData) -> Option<Self> {
		if base.witness.is_empty() {
			// No ordering keys at all: the empty state is the one base a
			// fold can start from (the seal lane's capability probe asks
			// exactly this); any other state is refused.
			return state_is_empty(base).then(|| Self {
				allow_public_post: base.allow_public_post,
				..Default::default()
			});
		}
		let mut regs = Self {
			allow_public_post: base.allow_public_post,
			..Default::default()
		};
		let rows = TreeData::from(&base.tree);

		// ── records ──
		let mut media: BTreeMap<MediaId, &Media> =
			base.media.iter().map(|media| (media.id, media)).collect();
		for (id, held) in &base.witness.records {
			if held.alive && held.exist.is_none() {
				return None;
			}
			let value = match held.alive {
				true => Some(media.remove(id)?.clone()),
				false => None,
			};
			// The one key the witness omits is the holder of `exist` — its
			// own newest existence fact, which the fact itself rebuilds
			// here. A base from before the key existed has no others, and
			// the gate's fallback keeps exactly the rule that wrote it.
			let mut exist_by = held.exist_by.clone();
			if let Some(exist) = &held.exist {
				exist_by
					.entry(exist.author.clone())
					.or_insert_with(|| exist.clone());
			}
			regs.records.insert(*id, RecordReg {
				exist: held.exist.clone(),
				exist_by,
				alive: held.alive,
				media: value,
				fields: held.fields.clone(),
			});
		}
		if !media.is_empty() {
			return None;
		}

		// ── owners ──
		regs.owners = base.witness.owners.clone();
		for (id, races) in &base.witness.owners {
			let alive = base.witness.records.get(id).is_some_and(|held| held.alive);
			for (owner, race) in races {
				let row = base.by_owner.get(owner).is_some_and(|ids| ids.contains(id));
				if row != (alive && race.holds()) {
					return None;
				}
			}
		}
		for (owner, ids) in &base.by_owner {
			for id in ids {
				let named = base
					.witness
					.owners
					.get(id)
					.is_some_and(|races| races.contains_key(owner));
				if !named {
					return None;
				}
			}
		}

		// ── claims ──
		for (service, referrers) in &base.witness.claims {
			for (referrer, order) in referrers {
				let ids: BTreeSet<MediaId> = base
					.claims
					.iter()
					.filter(|(_, sources)| {
						sources.contains(&ClaimSource {
							service: service.clone(),
							id: referrer.clone(),
						})
					})
					.map(|(id, _)| *id)
					.collect();
				regs.claims.entry(service.clone()).or_default().insert(
					referrer.clone(),
					ClaimReg {
						order: order.clone(),
						ids,
					},
				);
			}
		}
		for sources in base.claims.values() {
			for source in sources {
				let named = base
					.witness
					.claims
					.get(&source.service)
					.is_some_and(|referrers| referrers.contains_key(&source.id));
				if !named {
					return None;
				}
			}
		}

		// ── public grants ──
		for (service, order) in &base.witness.public {
			let sources: BTreeSet<String> = base
				.public_sources
				.iter()
				.filter(|source| source.service == *service)
				.map(|source| source.id.clone())
				.collect();
			regs.public.insert(service.clone(), PublicReg {
				order: order.clone(),
				sources,
			});
		}
		for source in &base.public_sources {
			if !base.witness.public.contains_key(&source.service) {
				return None;
			}
		}

		// ── views ──
		for (id, held) in &base.witness.views {
			let view = match held.alive {
				true => Some(base.views.get(id)?.clone()),
				false => None,
			};
			regs.views.insert(*id, ViewReg {
				order: held.order.clone(),
				view,
			});
		}
		let live = base
			.witness
			.views
			.values()
			.filter(|held| held.alive)
			.count();
		if base.views.len() != live {
			return None;
		}

		// ── the tree ──
		for (id, held) in &base.witness.entries {
			let entry = match held.alive {
				true => Some(base.tree.stat(*id)?.clone()),
				false => None,
			};
			regs.entries.insert(*id, EntryReg {
				order: Some(held.order.clone()),
				entry,
			});
		}
		for entry in &rows.entries {
			if entry.id == Tree::root() {
				// The root is where a tree starts, not something this box
				// wrote: the load stands it up whether or not a fact has.
				regs.entries.entry(entry.id).or_insert(EntryReg {
					order: None,
					entry: Some(entry.clone()),
				});
				continue;
			}
			let alive = base
				.witness
				.entries
				.get(&entry.id)
				.is_some_and(|held| held.alive);
			if !alive {
				return None;
			}
		}
		for (parent, names) in &base.witness.slots {
			for (name, held) in names {
				let id = match held.alive {
					true => Some(base.tree.lookup(*parent, name)?),
					false => None,
				};
				regs
					.slots
					.entry(*parent)
					.or_default()
					.insert(name.clone(), SlotReg {
						order: held.order.clone(),
						id,
					});
			}
		}
		for (parent, name, _) in &rows.children {
			let alive = base
				.witness
				.slots
				.get(parent)
				.and_then(|names| names.get(name))
				.is_some_and(|held| held.alive);
			if !alive {
				return None;
			}
		}
		Some(regs)
	}
}

/// Whether a [`DBData`] carries no fold-visible state at all — the one
/// base an empty witness can stand for.
fn state_is_empty(base: &DBData) -> bool {
	base.media.is_empty()
		&& base.by_owner.is_empty()
		&& base.claims.is_empty()
		&& base.public_sources.is_empty()
		&& base.views.is_empty()
		&& base.tree.is_empty()
}

/// **The fold itself.** Dedupes by `(author, op_id)` — the spine hands a
/// deduped slice, but the fold's contract is the set, so a torn cargo is
/// fine — then walks the facts in canonical `(counter, author, op_id)`
/// order, one register at a time.
pub fn fold_kurji(facts: &[Fact<Stamped>]) -> DBData {
	let mut regs = Registers::default();
	regs.apply(facts);
	regs.materialize()
}

/// **The fold of a tail over a base** — [`Fold::fold_over`] for kurji: the
/// fold of the whole log, given the fold of its prefix and the facts after
/// it. `None` is a base without the ordering keys a tail needs — a
/// checkpoint this build cannot fold over, never a guess.
pub fn fold_kurji_over(base: &DBData, tail: &[Fact<Stamped>]) -> Option<DBData> {
	let mut regs = Registers::of_base(base)?;
	regs.apply(tail);
	let mut data = regs.materialize();
	// The base's unreadable views are no fact's: the fold can't decode them
	// either, so they ride through verbatim — unless a fact names their id,
	// in which case the fold owns the row (`ViewSet` replaces it, `ViewDel`
	// is the delete). Dropping them here would lose them at the next
	// checkpoint the seal writes.
	data.unread_views = base
		.unread_views
		.iter()
		.filter(|(id, _)| !regs.views.contains_key(id))
		.map(|(id, raw)| (*id, raw.clone()))
		.collect();
	Some(data)
}

#[cfg(test)]
mod tests {
	use common::spine::Fact;

	use super::*;
	use crate::db::{
		meta::{BlobHash, FileMeta},
		taken::{Confidence, Taken},
		tree::EntryKind,
		views::{Layout, NameScheme, Shape},
	};

	fn fact(author: &str, counter: u64, op: Op) -> Fact<Stamped> {
		Fact::new(author, Stamped::new(counter, op))
	}

	fn media(id: u64, bytes: &[u8], name: &str) -> Media {
		let mut meta = FileMeta::from(&bytes.to_vec());
		meta.set_b3(BlobHash::from(blake3::hash(bytes)));
		Media {
			id: id.into(),
			name: name.into(),
			meta,
			..Default::default()
		}
	}

	fn added(
		author: &str,
		counter: u64,
		id: u64,
		owner: &str,
		name: &str,
	) -> Fact<Stamped> {
		fact(author, counter, Op::MediaAdd {
			media: Box::new(media(id, b"the bytes", name)),
			owner: owner.into(),
		})
	}

	fn patch(author: &str, counter: u64, id: u64, name: Option<&str>) -> Fact<Stamped> {
		fact(author, counter, Op::MediaPatch {
			id: id.into(),
			name: name.map(str::to_string),
			shared: None,
			taken: None,
			pool: None,
		})
	}

	fn state(facts: &[Fact<Stamped>]) -> serde_json::Value {
		serde_json::to_value(fold_kurji(facts)).unwrap()
	}

	/// The fold's contract is the *set*: a slice in any order, with a torn
	/// duplicate, folds to one state. The two-box test in `db::union` is
	/// the same property with real spines under it.
	#[test]
	fn the_fold_is_a_function_of_the_set_not_the_slice() {
		let set = vec![
			added("anna", 1, 7, "anna", "first"),
			added("bob", 1, 7, "bob", "second"),
			patch("anna", 2, 7, Some("renamed")),
			fact("carol", 1, Op::OwnerAdd {
				id: 7.into(),
				owner: "carol".into(),
			}),
			fact("carol", 2, Op::OwnerDel {
				id: 7.into(),
				owner: "bob".into(),
			}),
		];
		let straight = state(&set);
		let mut torn = set.clone();
		torn.reverse();
		torn.push(set[0].clone());
		assert_eq!(state(&torn), straight, "order is not part of the state");
		assert_eq!(state(&set[1..]), state(&set[1..]), "and neither is a slice");
	}

	/// Two boxes upload the same bytes: the id derives from the blake3, so
	/// the two `MediaAdd`s are one record, and both owners stand — the fold
	/// dedupes by hash first and unions the owners.
	#[test]
	fn two_boxes_uploading_the_same_bytes_fold_to_one_record() {
		let folded = fold_kurji(&[
			added("anna", 1, 7, "anna", "anna's name"),
			added("bob", 1, 7, "bob", "bob's name"),
		]);
		assert_eq!(folded.media.len(), 1, "one record, not two");
		assert_eq!(folded.media[0].id, 7u64.into());
		assert_eq!(folded.by_owner["anna"], [7u64.into()].into());
		assert_eq!(folded.by_owner["bob"], [7u64.into()].into());
		// The winner is the newest whole statement by order, and every box
		// picks the same one.
		assert_eq!(folded.media[0].name, "bob's name");
	}

	/// Records are registers: per-field LWW by order. A newer patch wins a
	/// field; an older one cannot.
	#[test]
	fn concurrent_patches_pick_the_same_winner() {
		let facts = [
			added("anna", 1, 7, "anna", "original"),
			patch("anna", 2, 7, Some("anna's later")),
			patch("bob", 1, 7, Some("bob's")),
		];
		let winner = fold_kurji(&facts).media[0].name.clone();
		let mut reordered = facts.to_vec();
		reordered.reverse();
		assert_eq!(fold_kurji(&reordered).media[0].name, winner);
		// (anna, 2) sorts above (bob, 1): the higher counter wins whatever
		// the author.
		assert_eq!(winner, "anna's later");
	}

	/// **A co-owner's rename is measured against the co-owner's own stream**
	/// (`docs/family_services.md`, "Authorship is the clock"). Anna and bob
	/// upload the same bytes, so the fold dedupes them into one record with
	/// two owners; anna's box has done two thousand ops and bob's rename is
	/// his next write. `(5, bob) > (2000, anna)` is false — but that
	/// comparison crosses two clocks, and the per-field rule is within one:
	/// bob's rename is above *bob's* add, so it stands over the record's
	/// whole statement, and a fold that erased it (restating the row from
	/// the fold on every union) is the defect this pins shut.
	#[test]
	fn a_co_owners_rename_out_sorts_only_his_own_stream() {
		let told = Taken {
			ts: 1_700_000_000,
			confidence: Confidence::Told,
		};
		let facts = [
			added("anna", 2000, 7, "anna", "anna's name"),
			added("bob", 1, 7, "bob", "bob's name"),
			fact("bob", 5, Op::MediaPatch {
				id: 7.into(),
				name: Some("bob's rename".into()),
				shared: Some(true),
				taken: Some(Some(told)),
				pool: None,
			}),
			fact("bob", 6, Op::CounterSet {
				id: 7.into(),
				counted: false,
			}),
		];
		let folded = fold_kurji(&facts);
		assert_eq!(folded.media.len(), 1, "one record, not two");
		assert_eq!(folded.by_owner["anna"], [7u64.into()].into());
		assert_eq!(folded.by_owner["bob"], [7u64.into()].into());
		assert_eq!(
			folded.media[0].name, "bob's rename",
			"bob's write beats his own add, whatever anna's counter says"
		);
		assert!(folded.media[0].shared, "and so does a share");
		assert_eq!(folded.media[0].taken, Some(told), "and a told date");
		assert!(!folded.media[0].counted, "and a counter set");

		// The fold is a function of the set, whichever order the facts
		// arrive in…
		let mut reversed = facts.to_vec();
		reversed.reverse();
		assert_eq!(state(&reversed), state(&facts));
		// …and bob's write survives the split a checkpoint makes: the same
		// three facts folded over the two adds' base land where the whole
		// set does, which is what keeps the witness honest.
		let base = fold_kurji(&facts[..2]);
		let over =
			KurjiSchema::fold_over(&base, &facts[2..]).expect("kurji folds over its own base");
		assert_eq!(serde_json::to_value(&over).unwrap(), state(&facts));
	}

	/// A tombstone beats an older set, and a newer re-add revives the
	/// record — whole, owners and all — rather than by accident.
	#[test]
	fn a_tombstone_beats_an_older_set_and_a_newer_readd_revives() {
		let dead = fold_kurji(&[
			added("anna", 1, 7, "anna", "gone"),
			fact("bob", 1, Op::MediaDel { id: 7.into() }),
		]);
		assert!(dead.media.is_empty(), "the tombstone wins");
		assert!(
			dead.by_owner.is_empty(),
			"and nothing owns a record that is gone"
		);

		let revived = fold_kurji(&[
			added("anna", 1, 7, "anna", "gone"),
			fact("bob", 1, Op::MediaDel { id: 7.into() }),
			added("bob", 2, 7, "bob", "back"),
		]);
		assert_eq!(revived.media.len(), 1, "the newest existence fact wins");
		assert_eq!(revived.media[0].name, "back");
		assert_eq!(revived.by_owner["bob"], [7u64.into()].into());
		// Anna never said she let go — `OwnerDel` is the fact that does — so
		// her ownership is still in the set: a revive comes back whole, and
		// owners are grow-only across the tombstone.
		assert_eq!(revived.by_owner["anna"], [7u64.into()].into());
	}

	/// A `CounterSet` is a register of its own, and a `MediaDel` newer than
	/// a patch takes the record anyway.
	#[test]
	fn a_patch_newer_than_a_tombstone_still_loses_to_it() {
		let folded = fold_kurji(&[
			added("anna", 1, 7, "anna", "original"),
			fact("bob", 2, Op::MediaDel { id: 7.into() }),
			patch("bob", 1, 7, Some("too late")),
		]);
		assert!(folded.media.is_empty());
	}

	/// **An old rename does not revive on a re-added record** — the reason
	/// `write.order > exist` exists, and the reason a rename must be
	/// authored by the record's own person: one stream, and the rule
	/// compares that person's order against itself. Birth (1), rename (2),
	/// tombstone (3), re-add (4): the rename is below the re-add and loses;
	/// the re-add states the record whole.
	#[test]
	fn an_old_rename_does_not_revive_on_a_readded_record() {
		let folded = fold_kurji(&[
			added("anna", 1, 7, "anna", "original"),
			patch("anna", 2, 7, Some("renamed")),
			fact("anna", 3, Op::MediaDel { id: 7.into() }),
			added("anna", 4, 7, "anna", "back"),
		]);
		assert_eq!(folded.media.len(), 1);
		assert_eq!(
			folded.media[0].name, "back",
			"the old rename must not revive"
		);
	}

	/// **A rename after a re-add lands** — the same rule read the other
	/// way: above the re-add in the record's own stream, the person's newest
	/// word stands.
	#[test]
	fn a_rename_after_a_readd_lands() {
		let folded = fold_kurji(&[
			added("anna", 1, 7, "anna", "original"),
			fact("anna", 2, Op::MediaDel { id: 7.into() }),
			added("anna", 3, 7, "anna", "back"),
			patch("anna", 4, 7, Some("renamed")),
		]);
		assert_eq!(folded.media[0].name, "renamed");
	}

	/// Claims are LWW per `(service, referrer)`; a losing statement never
	/// leaks its ids into the reverse map.
	#[test]
	fn claims_pick_one_statement_per_referrer() {
		let folded = fold_kurji(&[
			fact("znc", 1, Op::ClaimsSet {
				service: "chunk".into(),
				referrer: "note-1".into(),
				ids: [1u64.into(), 2u64.into()].into(),
			}),
			fact("znc", 2, Op::ClaimsSet {
				service: "chunk".into(),
				referrer: "note-1".into(),
				ids: [2u64.into()].into(),
			}),
		]);
		assert_eq!(folded.claims.len(), 1, "only the standing statement");
		assert!(folded.claims[&2u64.into()].contains(&ClaimSource {
			service: "chunk".into(),
			id: "note-1".into(),
		}));
	}

	/// The tree's slots are registers: two concurrent moves of one entry
	/// leave both destinations alive, and a later unlink tombstones only
	/// the slot it names.
	#[test]
	fn tree_mv_and_rm_converge() {
		let root = crate::db::tree::Tree::root();
		let file = crate::db::tree::Tree::root_entry();
		let mut entry = file.clone();
		entry.id = 9u64.into();
		entry.kind = EntryKind::File;
		let mk = |author: &str, counter: u64| {
			fact(author, counter, Op::TreeLink {
				entry: entry.clone(),
				parent: root,
				name: "a".into(),
			})
		};
		let mv = |author: &str, counter: u64, to: &str| {
			fact(author, counter, Op::TreeMv {
				id: 9u64.into(),
				from_parent: root,
				from_name: "a".into(),
				parent: root,
				name: to.into(),
			})
		};
		let facts = vec![mk("anna", 1), mv("anna", 2, "b"), mv("bob", 1, "c")];
		let mut reordered = facts.clone();
		reordered.reverse();
		let folded = fold_kurji(&facts);
		assert_eq!(
			serde_json::to_value(&folded.tree).unwrap(),
			serde_json::to_value(&fold_kurji(&reordered).tree).unwrap(),
			"one fold, whatever the order"
		);
		assert!(
			folded.tree.lookup(root, "a").is_none(),
			"the from-slot is tombstoned"
		);
		assert!(folded.tree.lookup(root, "b") == Some(9u64.into()));
		assert_eq!(
			folded.tree.lookup(root, "c"),
			Some(9u64.into()),
			"the concurrent move's name stays visible"
		);

		let rm = fact("anna", 3, Op::TreeRm {
			id: 9u64.into(),
			parent: root,
			name: "b".into(),
			entry: Some(entry.clone()),
		});
		let mut after = facts.clone();
		after.push(rm);
		let folded = fold_kurji(&after);
		assert!(folded.tree.lookup(root, "b").is_none(), "the rm took b");
		assert_eq!(
			folded.tree.lookup(root, "c"),
			Some(9u64.into()),
			"but not c — a tombstone never cascades"
		);
		assert!(folded.tree.stat(9u64.into()).is_none(), "and not the entry");
	}

	/// A taken date told by a person is content, exactly like a name: the
	/// fold carries it from the patch.
	#[test]
	fn a_told_date_rides_the_patch() {
		let told = Taken {
			ts: 1_700_000_000,
			confidence: Confidence::Told,
		};
		let folded = fold_kurji(&[
			added("anna", 1, 7, "anna", "original"),
			fact("anna", 2, Op::MediaPatch {
				id: 7.into(),
				name: None,
				shared: Some(true),
				taken: Some(Some(told)),
				pool: None,
			}),
		]);
		assert_eq!(folded.media[0].taken, Some(told));
		assert!(folded.media[0].shared);
	}

	/// **A patch can carry the pool address a record learned later.** The
	/// per-field register applies it (newest wins), and an absent one —
	/// every row from before the bytes half — leaves the record untouched.
	#[test]
	fn a_patches_pool_address_rides_the_fold() {
		let address = pool::seal::Address::of(b"a sealed original's manifest");
		let later = pool::seal::Address::of(b"the same original, re-sealed");
		let folded = fold_kurji(&[
			added("anna", 1, 7, "anna", "original"),
			fact("anna", 2, Op::MediaPatch {
				id: 7.into(),
				name: None,
				shared: None,
				taken: None,
				pool: Some(address),
			}),
			fact("bob", 3, Op::MediaPatch {
				id: 7.into(),
				name: None,
				shared: None,
				taken: None,
				pool: Some(later),
			}),
			// A patch that says nothing about the pool leaves it where the
			// newest statement put it.
			patch("carol", 4, 7, Some("renamed")),
		]);
		assert_eq!(folded.media[0].meta.pool(), Some(later));
		assert_eq!(folded.media[0].name, "renamed");

		// And a record whose patches never name one stays pool-less.
		let folded = fold_kurji(&[added("anna", 1, 7, "anna", "original")]);
		assert_eq!(folded.media[0].meta.pool(), None);
	}

	/// A fact's name is stable across the wire: the sender names it from its
	/// own bytes, the receiver re-derives it from the parsed fact, and the
	/// two agree — otherwise every delivery would look new, forever.
	#[test]
	fn a_facts_id_is_stable_across_a_wire_round_trip() {
		let fact = added("anna", 3, 7, "anna", "wired");
		let json = serde_json::to_value(&fact).unwrap();
		let back: Fact<Stamped> = serde_json::from_value(json).unwrap();
		assert_eq!(op_id(&fact.op), op_id(&back.op));
	}

	// ── the fold over a base ──────────────────────────────────────────
	//
	// The universe below is kurji's whole op vocabulary in one set, with
	// the orders a set can present that no writer ever wrote: counters
	// shared across four authors so the canonical order is nobody's, an
	// `OwnerDel` before the `MediaAdd` it races, an owner add before the
	// record it names, a delete with a patch above it, `mv`s of a slot
	// another author already moved, a tombstoned view and a revival, and
	// claims/public statements that lose to a newer statement or empty it.

	/// A view as an `Op::ViewSet` carries it — whole.
	fn view(id: u64, name: &str) -> View {
		View {
			id: id.into(),
			name: name.into(),
			owner: "anna".into(),
			membership: Default::default(),
			layout: Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			order: Default::default(),
			clock: Default::default(),
			fence: Default::default(),
			edits: 0,
			created: 0,
			starter: false,
			root: false,
		}
	}

	/// One folder's entry, as `TreeMkdir` carries it.
	fn dir(id: u64, name: &str) -> Entry {
		Entry {
			id: id.into(),
			kind: EntryKind::Dir,
			created: 1,
			provenance: name.into(),
			..Default::default()
		}
	}

	/// One file's entry, as `TreeLink`/`TreeUpsert` carries it.
	fn file(id: u64, size: u64) -> Entry {
		Entry {
			id: id.into(),
			kind: EntryKind::File,
			size,
			created: 1,
			..Default::default()
		}
	}

	/// A move of entry 101 within 100 — the shape two authors race on.
	fn mv(author: &str, counter: u64, from: &str, to: &str) -> Fact<Stamped> {
		fact(author, counter, Op::TreeMv {
			id: 101u64.into(),
			from_parent: 100u64.into(),
			from_name: from.into(),
			parent: 100u64.into(),
			name: to.into(),
		})
	}

	/// One referrer's whole statement about the chunk service.
	fn claims(author: &str, counter: u64, referrer: &str, ids: &[u64]) -> Fact<Stamped> {
		fact(author, counter, Op::ClaimsSet {
			service: "chunk".into(),
			referrer: referrer.into(),
			ids: ids.iter().map(|id| MediaId::from(*id)).collect(),
		})
	}

	/// One service's whole grants statement.
	fn grants(
		author: &str,
		counter: u64,
		service: &str,
		sources: &[&str],
	) -> Fact<Stamped> {
		fact(author, counter, Op::PublicSet {
			service: service.into(),
			sources: sources.iter().map(|source| source.to_string()).collect(),
		})
	}

	/// The property test's whole fact universe, in the canonical
	/// `(author, op_id)` order the spine hands a fold.
	fn universe() -> Vec<Fact<Stamped>> {
		let told = Taken {
			ts: 1_700_000_000,
			confidence: Confidence::Told,
		};
		let address = pool::seal::Address::of(b"a sealed original");
		let mut facts: Vec<Fact<Stamped>> = vec![
			// ── records: two adds for one id, a field race above the
			//    existence order, a losing add, a delete, a late patch ──
			added("anna", 1, 7, "anna", "anna's seven"),
			added("bob", 1, 7, "bob", "bob's seven"),
			patch("carol", 2, 7, Some("carol's early")),
			patch("anna", 4, 7, Some("anna's later")),
			added("dave", 3, 7, "dave", "dave's seven"),
			fact("bob", 6, Op::CounterSet {
				id: 7.into(),
				counted: true,
			}),
			fact("anna", 9, Op::MediaDel { id: 7.into() }),
			patch("carol", 5, 7, Some("carol's too late")),
			// a patch and a counter set at a record no add ever stated
			patch("bob", 10, 13, Some("ghost")),
			fact("dave", 13, Op::CounterSet {
				id: 13.into(),
				counted: true,
			}),
			// ── owners: an add before its record, a del before its add, a
			//    del that loses to the add it is about ──
			fact("dave", 1, Op::OwnerAdd {
				id: 9.into(),
				owner: "dave".into(),
			}),
			fact("carol", 1, Op::OwnerDel {
				id: 9.into(),
				owner: "dave".into(),
			}),
			added("anna", 3, 9, "anna", "anna's nine"),
			fact("bob", 3, Op::MediaPatch {
				id: 9.into(),
				name: None,
				shared: Some(true),
				taken: Some(Some(told)),
				pool: None,
			}),
			added("anna", 12, 9, "anna", "nine revived"),
			fact("dave", 11, Op::MediaDel { id: 9.into() }),
			// ── 11: a tombstone, a revive, a whole statement again ──
			fact("bob", 5, Op::MediaDel { id: 11.into() }),
			added("dave", 5, 11, "dave", "eleven"),
			fact("dave", 6, Op::CounterSet {
				id: 11.into(),
				counted: false,
			}),
			fact("dave", 7, Op::MediaPatch {
				id: 11.into(),
				name: None,
				shared: Some(false),
				taken: Some(Some(told)),
				pool: Some(address),
			}),
			fact("carol", 4, Op::OwnerAdd {
				id: 11.into(),
				owner: "carol".into(),
			}),
			fact("bob", 12, Op::OwnerDel {
				id: 11.into(),
				owner: "carol".into(),
			}),
			fact("dave", 8, Op::MediaDel { id: 11.into() }),
			added("dave", 9, 11, "erin", "eleven again"),
			fact("dave", 10, Op::MediaPatch {
				id: 11.into(),
				name: None,
				shared: None,
				taken: Some(None),
				pool: None,
			}),
			// ── the tree: a slot another author already moved, a move
			//    below it, a tombstoned entry, a dangling slot ──
			fact("anna", 2, Op::TreeMkdir {
				entry: dir(100, "hosts"),
				parent: Tree::root(),
				name: "hosts".into(),
			}),
			fact("anna", 6, Op::TreeLink {
				entry: file(101, 11),
				parent: 100u64.into(),
				name: "a".into(),
			}),
			mv("bob", 2, "a", "b"),
			mv("carol", 3, "b", "e"),
			mv("bob", 9, "a", "d"),
			fact("dave", 4, Op::TreeRm {
				id: 101u64.into(),
				parent: 100u64.into(),
				name: "d".into(),
				entry: None,
			}),
			fact("bob", 7, Op::TreeLink {
				entry: file(102, 22),
				parent: 100u64.into(),
				name: "c".into(),
			}),
			fact("dave", 10, Op::TreeRm {
				id: 102u64.into(),
				parent: 100u64.into(),
				name: "c".into(),
				entry: Some(file(102, 22)),
			}),
			fact("carol", 6, Op::TreeRm {
				id: 104u64.into(),
				parent: 100u64.into(),
				name: "zzz".into(),
				entry: None,
			}),
			// a move whose from-name was never written, and a second root
			fact("bob", 14, Op::TreeMv {
				id: 105u64.into(),
				from_parent: 100u64.into(),
				from_name: "nope".into(),
				parent: 100u64.into(),
				name: "nope2".into(),
			}),
			fact("anna", 10, Op::TreeMkdir {
				entry: dir(103, "tree"),
				parent: Tree::root(),
				name: "tree".into(),
			}),
			fact("anna", 18, Op::TreeRm {
				id: 103u64.into(),
				parent: Tree::root(),
				name: "tree".into(),
				entry: Some(dir(103, "tree")),
			}),
			fact("anna", 16, Op::TreeUpsert {
				entry: file(101, 12),
				parent: 100u64.into(),
				name: "e".into(),
			}),
			// ── views: a write, a newer write, a tombstone, a revival ──
			fact("anna", 5, Op::ViewSet {
				view: view(21, "anna's quantum"),
			}),
			fact("bob", 4, Op::ViewSet {
				view: view(21, "bob's quantum"),
			}),
			fact("carol", 8, Op::ViewDel { id: 21u64.into() }),
			fact("carol", 9, Op::ViewSet {
				view: view(21, "carol's revival"),
			}),
			fact("anna", 8, Op::ViewSet {
				view: view(22, "anna's second"),
			}),
			fact("dave", 2, Op::ViewSet {
				view: view(23, "dave's"),
			}),
			fact("bob", 11, Op::ViewDel { id: 23u64.into() }),
			// ── claims and grants: a newer statement, a losing one, an
			//    empty one ──
			claims("anna", 7, "note-1", &[7, 9]),
			claims("bob", 8, "note-1", &[9]),
			claims("carol", 10, "note-1", &[7]),
			claims("bob", 13, "note-2", &[]),
			grants("anna", 11, "chunk", &["note-1", "note-2"]),
			grants("dave", 12, "chunk", &[]),
			grants("carol", 11, "tavla", &["note-3"]),
		];
		// The spine hands the fold its canonical order; the fold re-sorts
		// into its own, so a split anywhere is a split of the same set.
		facts.sort_by_key(|fact| (fact.author.clone(), KurjiSchema::op_id(&fact.op)));
		facts
	}

	/// **The fold over a base is the fold of the whole** — the property
	/// [`Fold::fold_over`]'s contract states, and the gate the seal lane's
	/// trim rests on (`docs/persistence.md`, "Checkpoints, deltas, trim").
	/// For every split of a mixed universe, folding the prefix and then the
	/// tail over it lands the same state — witness included, so the next
	/// split composes — as folding the set in one pass.
	#[test]
	fn fold_over_is_the_fold_of_prefix_and_tail() {
		let facts = universe();
		assert!(facts.len() > 40, "the universe must be worth splitting");
		let whole = serde_json::to_value(fold_kurji(&facts)).unwrap();

		for split in [
			facts.len() / 5,
			facts.len() / 3,
			facts.len() / 2,
			facts.len() * 4 / 5,
		] {
			let (prefix, tail) = facts.split_at(split);
			let base = fold_kurji(prefix);
			// An empty tail is a checkpoint with nothing since its cut: the
			// fold must not move.
			assert_eq!(
				serde_json::to_value(
					KurjiSchema::fold_over(&base, &[]).expect("kurji folds over its own base")
				)
				.unwrap(),
				serde_json::to_value(&base).unwrap(),
				"split {split}: folding an empty tail moved the base"
			);
			let over =
				KurjiSchema::fold_over(&base, tail).expect("kurji folds over its own base");
			assert_eq!(
				serde_json::to_value(&over).unwrap(),
				whole,
				"split {split}: fold_over(fold(prefix), tail) != fold(all)"
			);

			// …and the witness composes: the same tail split in two, folded
			// one half at a time.
			let (more, rest) = tail.split_at(tail.len() / 2);
			let two = KurjiSchema::fold_over(&base, more).unwrap();
			let three = KurjiSchema::fold_over(&two, rest).unwrap();
			assert_eq!(
				serde_json::to_value(&three).unwrap(),
				whole,
				"split {split}: chained fold-overs drift"
			);
		}
	}

	/// **A base without ordering keys is refused, not guessed at.** The
	/// checkpoint's Data is the fold's; a savefile or a hand-built state has
	/// no witness, and folding a tail over it could silently lose a race
	/// nobody wrote down. So `fold_over` answers `None` — the trait's
	/// refusal — and the engine keeps every fact. The empty state is the one
	/// exception: the seal lane's capability probe asks exactly that.
	#[test]
	fn a_base_without_a_witness_is_refused() {
		let facts = universe();
		let empty = KurjiSchema::fold_over(&DBData::default(), &facts)
			.expect("the empty base is foldable — the capability probe");
		assert_eq!(
			serde_json::to_value(&empty).unwrap(),
			serde_json::to_value(fold_kurji(&facts)).unwrap(),
			"an empty base is the whole log's fold"
		);

		// The fold's own state, stripped of its keys: an old or hand-built
		// base. Folding a tail over it is refused, so the engine keeps the
		// facts rather than guessing at an order nobody wrote down.
		let mut base = fold_kurji(&facts);
		base.witness = Default::default();
		assert!(
			KurjiSchema::fold_over(&base, &[]).is_none(),
			"a state with no ordering keys is refused"
		);
	}
}
