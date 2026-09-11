//! **Facts** — the op-log as a set, and the fold as a pure function of it
//! (`docs/replication.md`, "The engine").
//!
//! Under replication the spine's log stops being a private delta stream and
//! becomes the truth a family shares: every member box holds the whole log,
//! every box folds it the same way, and the rows on disk are that fold's
//! cache. This module is the seam that makes the sentence true in code:
//!
//! - [`Fact`] is one immutable write — the author and the op they minted —
//!   with the local bookkeeping (the seq it landed at, this box's clock)
//!   deliberately left out. Facts travel by the union verb
//!   (`client::union`'s `Offer`/`Want`/`Cargo`/`Landings`), whose cargo is
//!   generic over its payload since Wave 2; a spine's cargo is
//!   `Cargo<S::Op>` and no endpoint moved.
//! - [`Fold`] is what a schema teaches this module: the op's own name under
//!   its author ([`Fold::op_id`] — what idempotence keys on), and the fold
//!   itself ([`Fold::fold`] — a *set* of facts to state).
//!
//! ## The contract
//!
//! **A fact is immutable and idempotent by `(author, op)`.** Applying the
//! same set twice appends nothing the second time and folds to the same
//! state. [`Fact`] carries the op itself and the identity is the pair, so a
//! schema whose ops are not self-identifying (two different facts comparing
//! equal) has broken the contract, not found a shortcut.
//!
//! **The fold is pure**: no arrival order, no wall clock, no local history.
//! [`Spine::facts`] returns the log in local order — what a carrier offers —
//! and [`Spine::fold`] hands the schema a **canonical** view of the same
//! set, sorted by `(author, op_id)`, so two replicas that hold the same
//! facts call `fold` with the same slice in the same order. A schema that
//! needs another order (chunk's `(base, op)`) re-sorts its own copy; what it
//! may not do is read the clock or the rows.
//!
//! **Wall time is for humans and logs only.** [`Spine::apply_facts`] stamps
//! each adopted entry with the local clock in [`OpEntry::time`] — that is
//! the log's own bookkeeping, and no [`Fold`] implementation sees it.
//!
//! ## What this deliberately does not do (yet)
//!
//! The *rows* are not rebuilt here. The log is the truth and the fold is
//! how a replica gets state back; writing that state back into the state
//! tables is Wave 3's per-service work, with each service's own row shape.
//! Nor does this module trim: `oplog_trim`/`checkpoint_at` still drop the
//! front of the log, and under replication that is GC, which only the
//! union of live marks may authorize (`docs/replication.md`, "Author
//! marks"). Until that lands, a spine used as a replicated log must not
//! have its front trimmed.

use client::union::Held;
use serde::{Deserialize, Serialize};

use super::{K_NEXT_SEQ, OPLOG, OpEntry, Schema, Spine, json};
use crate::utils::get_secs;

/// **One immutable fact**: an author and the op they minted.
///
/// The seq it landed at on this box and the wall time it arrived are not
/// part of it — those are the local log's court, and a fold that could see
/// them could depend on them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Fact<O> {
	/// The user or service that moved — the op-log's `actor`, and the
	/// union verb's `user`.
	pub author: String,
	/// The write itself. Its [`Fold::op_id`] under its author is the fact's
	/// whole identity.
	pub op: O,
}

impl<O> Fact<O> {
	pub fn new(author: impl Into<String>, op: O) -> Self {
		Self {
			author: author.into(),
			op,
		}
	}
}

/// **What a schema teaches the fact lane.**
///
/// Separate from [`Schema`] on purpose: the four services whose fields this
/// build carries (chunk, auth, kurji, zarci) have not grown a pure fold
/// yet, and a `Schema` method with a default that lies would be worse than
/// a missing bound. Wave 3 implements this for the services whose datasets
/// replicate.
pub trait Fold: Schema {
	/// The op's stable name under its author. `(author, op_id)` is what
	/// idempotence keys on, so two facts a schema considers different must
	/// never carry the same id for one author.
	///
	/// It need not be an author-minted proquint: a schema whose ops don't
	/// carry one yet can name the op by its canonical bytes, as long as the
	/// name is stable across the replicas that must agree.
	fn op_id(op: &Self::Op) -> String;

	/// **The fold**: a set of facts to state, with no dependence on arrival
	/// order, wall time, or local history.
	///
	/// The spine calls this with facts sorted by `(author, op_id)`. A fold
	/// that needs another order (chunk orders concurrent edits by
	/// `(base, op)`) re-sorts its own copy; the result must be a function of
	/// the *set*, and nothing else.
	fn fold(facts: &[Fact<Self::Op>]) -> Self::Data;
}

impl<S: Fold> Spine<S> {
	/// Every fact this spine holds, in the log's own order, deduped by
	/// `(author, op_id)` — the form a union `Offer` is built from.
	///
	/// Local order is *not* canonical: two replicas may hold the same set in
	/// different orders, which is why [`Spine::fold`] re-sorts. What local
	/// order is for is the offer itself: an author's facts go over in the
	/// order their author minted them, and a receiver that wants a missed
	/// prefix can ask for it by name.
	pub fn facts(&self) -> Vec<Fact<S::Op>> {
		let mut seen = std::collections::BTreeSet::new();
		self
			.oplog_since(0, usize::MAX)
			.into_iter()
			.filter_map(|entry| {
				let id = (entry.actor.clone(), S::op_id(&entry.op));
				seen.insert(id).then(|| Fact {
					author: entry.actor,
					op: entry.op,
				})
			})
			.collect()
	}

	/// [`Spine::facts`] as the union verb names them: `(author, op id)`.
	pub fn held(&self) -> Vec<Held> {
		self
			.facts()
			.into_iter()
			.map(|fact| Held::new(fact.author, S::op_id(&fact.op)))
			.collect()
	}

	/// Whether `(author, op_id)` is already in this spine's log.
	pub fn has_fact(&self, author: &str, op_id: &str) -> bool {
		self.fact(author, op_id).is_some()
	}

	/// One fact by its union name, if this log holds it. What a carrier
	/// looks up while building a `Cargo` from a `Want`.
	pub fn fact(&self, author: &str, op_id: &str) -> Option<Fact<S::Op>> {
		self
			.oplog_since(0, usize::MAX)
			.into_iter()
			.find(|entry| entry.actor == author && S::op_id(&entry.op) == op_id)
			.map(|entry| Fact {
				author: entry.actor,
				op: entry.op,
			})
	}

	/// The facts `want` names, in `want`'s order — the `Cargo` half, built
	/// the way [`client::journal::Journal::cargo`] builds the client's.
	pub fn cargo(&self, want: &[Held]) -> Vec<Fact<S::Op>> {
		want
			.iter()
			.filter_map(|held| self.fact(&held.user, &held.op))
			.collect()
	}

	/// **The state this spine's facts fold to** — the fold, pure, over the
	/// canonical order `(author, op_id)`.
	///
	/// This is the whole replicated-read answer: the same fact set on any
	/// box folds to the same `Data`, whatever order the facts arrived in and
	/// whenever they got here.
	pub fn fold(&self) -> S::Data { S::fold(&self.canonical()) }

	/// **Adopts foreign facts.** Every `(author, op_id)` this log does not
	/// already hold is appended as its author's entry, in the order given —
	/// FIFO, so an author's run is not torn — in one durable transaction.
	/// Answers how many were new; a set already held appends nothing and is
	/// a no-op.
	pub fn apply_facts(&self, facts: &[Fact<S::Op>]) -> Result<usize, String> {
		if facts.is_empty() {
			return Ok(0);
		}
		let known: std::collections::BTreeSet<(String, String)> = self
			.facts()
			.into_iter()
			.map(|fact| (fact.author, S::op_id(&fact.op)))
			.collect();
		let mut fresh = Vec::new();
		let mut seen = std::collections::BTreeSet::new();
		for fact in facts {
			let id = (fact.author.clone(), S::op_id(&fact.op));
			if known.contains(&id) || !seen.insert(id) {
				continue;
			}
			fresh.push(fact);
		}
		if fresh.is_empty() {
			return Ok(0);
		}
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let txn = self.db.begin_write().map_err(|e| err(&e))?;
		{
			let mut oplog = txn.open_table(OPLOG).map_err(|e| err(&e))?;
			// The local clock and the local seq: bookkeeping, never fold
			// input. One time per batch, as every commit has.
			let time = get_secs();
			let mut seq = self.next_seq.load(std::sync::atomic::Ordering::Relaxed);
			for fact in &fresh {
				let entry = OpEntry {
					seq,
					time,
					actor: fact.author.clone(),
					op: fact.op.clone(),
				};
				oplog
					.insert(seq, json(&entry)?.as_slice())
					.map_err(|e| err(&e))?;
				seq += 1;
			}
			drop(oplog);
			let mut config = txn.open_table(super::CONFIG).map_err(|e| err(&e))?;
			config
				.insert(K_NEXT_SEQ, json(&seq)?.as_slice())
				.map_err(|e| err(&e))?;
			self
				.next_seq
				.store(seq, std::sync::atomic::Ordering::Relaxed);
		}
		txn.commit().map_err(|e| err(&e))?;
		Ok(fresh.len())
	}

	/// [`Spine::apply_facts`], then the state the whole log folds to — the
	/// one call a union receiver makes per cargo.
	pub fn union_facts(&self, facts: &[Fact<S::Op>]) -> Result<(usize, S::Data), String> {
		let landed = self.apply_facts(facts)?;
		Ok((landed, self.fold()))
	}

	/// **This spine's facts as per-author marks** — the count of each
	/// author's facts the fold includes, which is exactly what a seal puts
	/// in its head (`pool::head::Marks`, `docs/replication.md`).
	///
	/// The count is a mark only because this log only appends: the first `n`
	/// facts of an author here are the first `n` on any replica that holds
	/// them, union shipping an author's run intact.
	pub fn marks(&self) -> pool::head::Marks {
		let mut marks = pool::head::Marks::default();
		for fact in self.facts() {
			let next = marks.get(&fact.author) + 1;
			marks.raise(&fact.author, next);
		}
		marks
	}

	/// [`Spine::facts`] in the canonical order the fold is handed:
	/// sorted by `(author, op_id)`, deduped by the same pair.
	fn canonical(&self) -> Vec<Fact<S::Op>> {
		let mut keyed: Vec<((String, String), Fact<S::Op>)> = self
			.facts()
			.into_iter()
			.map(|fact| ((fact.author.clone(), S::op_id(&fact.op)), fact))
			.collect();
		keyed.sort_by(|a, b| a.0.cmp(&b.0));
		keyed.into_iter().map(|(_, fact)| fact).collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		spine::toy::{Toy, ToyOp},
		test_env::TmpDir,
	};

	type ToySpine = Spine<Toy>;

	fn tmp(test: &str) -> TmpDir { TmpDir::new("common_spine_facts", test) }

	fn spine_at(dir: &std::path::Path) -> ToySpine {
		let spine = Spine::open(&dir.join("spine.redb")).unwrap();
		spine.import(&Default::default()).unwrap();
		spine
	}

	fn put(author: &str, id: u64, text: &str) -> Fact<ToyOp> {
		Fact::new(author, ToyOp::Put {
			id,
			text: text.into(),
		})
	}

	#[test]
	fn facts_come_back_as_the_union_names_them() {
		let dir = tmp("names");
		let spine = spine_at(&dir);
		let seqs = spine.commit(
			Default::default(),
			vec![
				ToyOp::Put {
					id: 1,
					text: "a".into(),
				},
				ToyOp::Del { id: 9 },
			],
			"anna",
			true,
		);
		assert_eq!(seqs.len(), 2);

		let facts = spine.facts();
		assert_eq!(facts.len(), 2);
		assert_eq!(facts[0].author, "anna");
		assert_eq!(facts[1].op, ToyOp::Del { id: 9 });
		assert_eq!(spine.held(), vec![
			Held::new("anna", Toy::op_id(&facts[0].op)),
			Held::new("anna", Toy::op_id(&facts[1].op)),
		]);
		// The names are what a union want is answered by.
		assert!(spine.has_fact("anna", &Toy::op_id(&facts[0].op)));
		assert!(!spine.has_fact("john", &Toy::op_id(&facts[0].op)));
	}

	#[test]
	fn applying_the_same_set_twice_changes_nothing() {
		let (dir_a, dir_b) = (tmp("union_a"), tmp("union_b"));
		let (a, b) = (spine_at(&dir_a), spine_at(&dir_b));
		a.commit(
			Default::default(),
			vec![ToyOp::Put {
				id: 1,
				text: "one".into(),
			}],
			"anna",
			true,
		);
		a.commit(
			Default::default(),
			vec![ToyOp::Put {
				id: 2,
				text: "two".into(),
			}],
			"john",
			true,
		);

		let facts = a.facts();
		let (landed, folded) = b.union_facts(&facts).unwrap();
		assert_eq!(landed, 2, "everything was new");
		assert_eq!(b.facts(), facts, "the logs agree");
		assert_eq!(folded, a.fold(), "and so do the folds");

		let end = b.oplog_end();
		let (again, refolded) = b.union_facts(&facts).unwrap();
		assert_eq!(again, 0, "a fact already held is not appended twice");
		assert_eq!(b.oplog_end(), end, "the log did not move");
		assert_eq!(refolded, folded, "and nothing changed");
	}

	#[test]
	fn the_fold_does_not_depend_on_arrival_order() {
		let (dir_a, dir_b) = (tmp("order_a"), tmp("order_b"));
		let (a, b) = (spine_at(&dir_a), spine_at(&dir_b));
		let f1 = put("anna", 1, "anna's");
		let f2 = put("john", 1, "john's");
		let f3 = put("anna", 2, "anna's later");

		a.apply_facts(&[f1.clone(), f2.clone(), f3.clone()])
			.unwrap();
		b.apply_facts(&[f3, f1, f2]).unwrap();
		assert_eq!(a.fold(), b.fold(), "order is not part of the state");
		assert_eq!(
			b.fold(),
			Toy::fold(&[
				put("anna", 1, "anna's"),
				put("anna", 2, "anna's later"),
				put("john", 1, "john's"),
			]),
			"and the canonical order is `(author, op id)`, the same on every box"
		);
	}
}
