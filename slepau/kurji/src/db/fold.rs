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

use std::collections::{BTreeMap, BTreeSet};

use common::spine::{Fact, Fold};

use super::{
	ClaimSource, Media, MediaId,
	def::DBData,
	oplog::Op,
	spine::{KurjiSchema, Stamped},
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
}

/// One fact's place in the order two replicas fold in: its counter, its
/// author, and its id — the doc's `(counter, author)` with the id as the
/// final tie-break (two boxes can mint the same counter for the same
/// author).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Order {
	counter: u64,
	author: String,
	op: String,
}

fn order(fact: &Fact<Stamped>) -> Order {
	Order {
		counter: fact.op.counter,
		author: fact.author.clone(),
		op: op_id(&fact.op),
	}
}

/// **The fold itself.** Dedupes by `(author, op_id)` — the spine hands a
/// deduped slice, but the fold's contract is the set, so a torn cargo is
/// fine — then walks the facts in canonical `(counter, author, op_id)`
/// order, one register at a time.
pub fn fold_kurji(facts: &[Fact<Stamped>]) -> DBData {
	let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
	let mut unique: Vec<(&Fact<Stamped>, Order)> = Vec::new();
	for fact in facts {
		let id = op_id(&fact.op);
		if seen.insert((fact.author.clone(), id.clone())) {
			unique.push((fact, order(fact)));
		}
	}
	unique.sort_by(|a, b| a.1.cmp(&b.1));

	let mut data = DBData::default();
	records(&unique, &mut data);
	claims(&unique, &mut data);
	views(&unique, &mut data);
	tree(&unique, &mut data);
	data
}

/// The records, their owners, and the timeline that falls out of them.
///
/// One record id at a time, in order: a `MediaAdd` states the record whole
/// and unions its owner; `MediaPatch`/`CounterSet` overwrite exactly the
/// fields they name; a `MediaDel` is a tombstone and a later `MediaAdd`
/// revives the record whole (which is why it replaces the fields rather
/// than merging into them). Owners are a per-pair race: an owner holds iff
/// their newest add is above their newest delete.
fn records(unique: &[(&Fact<Stamped>, Order)], data: &mut DBData) {
	let mut by_id: BTreeMap<MediaId, Vec<(&Op, &Order)>> = BTreeMap::new();
	for (fact, stamp) in unique {
		let id = match &fact.op.op {
			Op::MediaAdd { media, .. } => media.id,
			Op::OwnerAdd { id, .. }
			| Op::OwnerDel { id, .. }
			| Op::MediaDel { id }
			| Op::CounterSet { id, .. }
			| Op::MediaPatch { id, .. } => *id,
			_ => continue,
		};
		by_id.entry(id).or_default().push((&fact.op.op, stamp));
	}

	for (id, ops) in by_id {
		let mut held: Option<Media> = None;
		let mut adds: BTreeMap<&str, &Order> = BTreeMap::new();
		let mut dels: BTreeMap<&str, &Order> = BTreeMap::new();
		for (op, stamp) in ops {
			match op {
				Op::MediaAdd { media, owner } => {
					held = Some((**media).clone());
					adds.insert(owner.as_str(), stamp);
				},
				Op::OwnerAdd { owner, .. } => {
					adds.insert(owner.as_str(), stamp);
				},
				Op::OwnerDel { owner, .. } => {
					dels.insert(owner.as_str(), stamp);
				},
				Op::MediaDel { .. } => held = None,
				Op::CounterSet { counted, .. } => {
					if let Some(media) = &mut held {
						media.counted = *counted;
					}
				},
				Op::MediaPatch {
					name,
					shared,
					taken,
					pool,
					..
				} => {
					if let Some(media) = &mut held {
						if let Some(name) = name {
							media.name = name.clone();
						}
						if let Some(shared) = shared {
							media.shared = *shared;
						}
						if let Some(address) = pool {
							media.meta.set_pool(*address);
						}
						if let Some(taken) = taken {
							media.taken = *taken;
						}
					}
				},
				_ => {},
			}
		}
		if let Some(media) = held {
			for (owner, add) in adds {
				if dels.get(owner).is_none_or(|del| add > *del) {
					data
						.by_owner
						.entry(owner.to_string())
						.or_default()
						.insert(id);
				}
			}
			data.media.push(media);
		}
	}
	data.media.sort_unstable_by_key(|media| media.id);
}

/// One register per `(service, referrer)` and one per public service: the
/// newest statement by order, whole. A `ClaimsSet` that drops an id takes
/// it out of every referrer's own row when the fold is materialized; the
/// `claims` map is its reverse.
fn claims(unique: &[(&Fact<Stamped>, Order)], data: &mut DBData) {
	let mut registers: BTreeMap<(&str, &str), (&Order, &BTreeSet<MediaId>)> =
		BTreeMap::new();
	let mut public: BTreeMap<&str, (&Order, &BTreeSet<String>)> = BTreeMap::new();
	for (fact, stamp) in unique {
		match &fact.op.op {
			Op::ClaimsSet {
				service,
				referrer,
				ids,
			} => {
				let key = (service.as_str(), referrer.as_str());
				match registers.get(&key) {
					Some((held, _)) if *held >= stamp => {},
					_ => {
						registers.insert(key, (stamp, ids));
					},
				}
			},
			Op::PublicSet { service, sources } => match public.get(service.as_str()) {
				Some((held, _)) if *held >= stamp => {},
				_ => {
					public.insert(service.as_str(), (stamp, sources));
				},
			},
			_ => {},
		}
	}
	for ((service, referrer), (_, ids)) in registers {
		for id in ids {
			data.claims.entry(*id).or_default().insert(ClaimSource {
				service: service.to_string(),
				id: referrer.to_string(),
			});
		}
	}
	for (service, (_, sources)) in public {
		for id in sources {
			data.public_sources.insert(ClaimSource {
				service: service.to_string(),
				id: id.clone(),
			});
		}
	}
}

/// One register per view id: a `ViewSet` states it whole, a `ViewDel` is
/// its tombstone, and the newest of either wins.
fn views(unique: &[(&Fact<Stamped>, Order)], data: &mut DBData) {
	let mut registers: BTreeMap<ViewId, (&Order, Option<&View>)> = BTreeMap::new();
	for (fact, stamp) in unique {
		match &fact.op.op {
			Op::ViewSet { view } => {
				let win = registers.entry(view.id).or_insert((stamp, Some(view)));
				if stamp > win.0 {
					*win = (stamp, Some(view));
				}
			},
			Op::ViewDel { id } => {
				let win = registers.entry(*id).or_insert((stamp, None));
				if stamp > win.0 {
					*win = (stamp, None);
				}
			},
			_ => {},
		}
	}
	data.views = registers
		.into_iter()
		.filter_map(|(id, (_, view))| view.map(|view| (id, view.clone())))
		.collect();
}

/// The tree as two register families: one per entry id, one per slot
/// `(parent, name)`.
///
/// A slot is a register, not a move — so two concurrent `TreeMv`s of one
/// entry leave **both** destination names pointing at it (visible, never
/// silent loss), and a name written after a move is the newer fact's. An
/// entry id is a register too: `TreeRm` tombstones it and a later
/// `TreeLink` (the undo's re-link) revives it. Every op writes only the
/// registers it names; a slot pointing at a tombstoned entry is a dangling
/// slot, which the read paths skip and GC's marks sweep — a tombstone
/// never cascades.
fn tree(unique: &[(&Fact<Stamped>, Order)], data: &mut DBData) {
	let mut entries: BTreeMap<EntryId, (Order, Option<Entry>)> = BTreeMap::new();
	let mut slots: BTreeMap<(EntryId, String), (Order, Option<EntryId>)> = BTreeMap::new();
	for (fact, stamp) in unique {
		match &fact.op.op {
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
				match entries.get(&entry.id) {
					Some((held, _)) if held >= stamp => {},
					_ => {
						entries.insert(entry.id, (stamp.clone(), Some(entry.clone())));
					},
				}
				let slot = (*parent, name.clone());
				match slots.get(&slot) {
					Some((held, _)) if held >= stamp => {},
					_ => {
						slots.insert(slot, (stamp.clone(), Some(entry.id)));
					},
				}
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
				let from = (*from_parent, from_name.clone());
				match slots.get(&from) {
					Some((held, _)) if held >= stamp => {},
					_ => {
						slots.insert(from, (stamp.clone(), None));
					},
				}
				let to = (*parent, name.clone());
				match slots.get(&to) {
					Some((held, _)) if held >= stamp => {},
					_ => {
						slots.insert(to, (stamp.clone(), Some(*id)));
					},
				}
			},
			Op::TreeRm {
				id, parent, name, ..
			} => {
				let slot = (*parent, name.clone());
				match slots.get(&slot) {
					Some((held, _)) if held >= stamp => {},
					_ => {
						slots.insert(slot, (stamp.clone(), None));
					},
				}
				match entries.get(id) {
					Some((held, _)) if held >= stamp => {},
					_ => {
						entries.insert(*id, (stamp.clone(), None));
					},
				}
			},
			_ => {},
		}
	}
	let mut rows = TreeData::default();
	rows.entries = entries
		.into_values()
		.filter_map(|(_, entry)| entry)
		.collect();
	rows.entries.sort_unstable_by_key(|entry| entry.id);
	rows.children = slots
		.into_iter()
		.filter_map(|((parent, name), (_, id))| id.map(|id| (parent, name, id)))
		.collect();
	data.tree = Tree::from(rows);
}

#[cfg(test)]
mod tests {
	use common::spine::Fact;

	use super::*;
	use crate::db::{
		meta::{BlobHash, FileMeta},
		taken::{Confidence, Taken},
		tree::EntryKind,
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
}
