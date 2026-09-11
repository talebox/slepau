//! **vreji's end of the fold lane** — where a box's own facts land.
//!
//! `docs/family_services.md`, "vreji — the box's own record": the
//! vocabulary ([`crate::db::spine`]) and the fold ship, and *the policy is
//! box-local*. The activity log is the box's own — observations of this
//! box's traffic, read by this box's safety screen — it gets no
//! `[datasets.vreji]` row, and the union verb never offers it, exactly as
//! `/var/log` is not family data.
//!
//! ## Not registered, on purpose
//!
//! [`Intake`] is the node's facts face, and registration *is* the offer:
//! `deliver_facts` walks `Plane::intakes()` and offers each one's
//! `facts_held` to every live member on the beacon tick. Registering this
//! type would therefore put the box's own activity log on the union ride —
//! which is the design change the plan stops at, not a wiring detail. So
//! `serve` deliberately does not call `register_intake` for vreji; the type
//! exists and is tested directly, so a restore of the box's own log has a
//! shape to stand on, and the day the family decides its log must be
//! answerable at any member box, this is the file that changes and the
//! record that gains its row. Until then: no row, no registration, no
//! offer.
//!
//! ## What an adoption leaves behind
//!
//! [`Relay::absorb_facts`] lands the log and the fold in one redb
//! transaction, reading the fresh set out of that same transaction, then
//! materializes exactly that set into sonnerie as one `CreateTx` — the
//! order [`crate::db`] explains at length. A replay lands nothing and
//! materializes nothing. The fold's own answer is
//! `spine.fold()`, never a swap of in-memory state: the readers of this
//! log are sonnerie's, and the relay adds no second copy of the series to
//! keep in step.

use std::{path::PathBuf, sync::Arc};

use client::{
	journal::Entry,
	union::{Held, Took},
};
use common::{
	error::Error,
	node::{Intake, Plane},
	spine::Fact,
	utils::{LockRecover, LockedAtomic},
};
use log::error;

use crate::db::{
	self,
	spine::{Spine, Stamped},
};

/// The fold lane's end of the union verb, holding exactly what an adoption
/// needs: the spine the facts land in, and the sonnerie folder the fresh
/// batch is materialized into (`None` is a fold-only test box).
///
/// The spine sits behind one write lock held across adopt-and-materialize,
/// for the reason chunk's relay holds its DB across its transaction: two
/// concurrent cargoes must not interleave their sonnerie writes, or the
/// second's earlier time under one key would be refused by sonnerie's own
/// ordering rule. Reads (`facts_held`, `facts_cargo`) take the read lock and
/// see whole commits.
pub struct Relay {
	spine: LockedAtomic<Arc<Spine>>,
	log: Option<PathBuf>,
}

impl Relay {
	pub fn new(spine: Arc<Spine>, log: Option<PathBuf>) -> Self {
		Self {
			spine: Arc::new(std::sync::RwLock::new(spine)),
			log,
		}
	}

	/// **Adopts foreign facts, folds, and materializes — one cargo, all or
	/// nothing.**
	///
	/// The facts land in one redb transaction together with the fold
	/// ([`common::spine::Spine::union_facts_with`]); the fresh set is read
	/// out of that same transaction, so a fact another cargo landed between
	/// the check and the commit can never be materialized twice. Then one
	/// sonnerie transaction writes the fresh batch. Answers how many facts
	/// were new; a replay is `Ok(0)` and writes nothing anywhere.
	///
	/// A materialization that fails is logged and *not* turned into a
	/// refusal: the log is the truth and it landed — the series is a
	/// derived cache, and [`db::materialize`] is the repair entry point.
	pub fn absorb_facts(&self, facts: &[Fact<Stamped>]) -> Result<usize, String> {
		let spine = self.spine.wlock();
		let mut fresh: Vec<Fact<Stamped>> = Vec::new();
		let (landed, _series) = spine.union_facts_with(facts, |_txn, new, _data| {
			fresh = new.to_vec();
			Ok(())
		})?;
		if landed == 0 {
			return Ok(0);
		}
		if let Some(dir) = &self.log
			&& let Err(why) = db::materialize(&fresh, dir)
		{
			error!(
				"Couldn't materialize {} record(s) into {dir:?}: {why}",
				fresh.len()
			);
		}
		Ok(landed)
	}
}

/// **May this fact enter vreji's log?** The two checks that need the record:
/// the proof must verify over the fact's own `(author, op)`, and the node
/// that signed must be enrolled in the record in force. An unsigned fact is
/// left to the spine's own admission — a keyless test spine takes it, a
/// signing spine refuses it — because whether this log signs is a property
/// of the log.
fn admit(fact: &Fact<Stamped>) -> Result<(), Error> {
	let Some(proof) = &fact.proof else {
		return Ok(());
	};
	proof
		.verify(&fact.author, &fact.op)
		.map_err(Error::invalid)?;
	let enrolled = Plane::current()
		.and_then(|plane| plane.doc())
		.is_some_and(|doc| doc.node_by_key(&proof.node).is_some());
	if !enrolled {
		return Err(Error::refused(format!(
			"The fact from '{}' is signed by a node this box's record doesn't name, \
			 so this box won't write it down.",
			fact.author
		)));
	}
	Ok(())
}

impl Intake for Relay {
	/// **False, on purpose.** This is the mailbox lane's dedupe question;
	/// vreji's log is a fold lane, its offer is answered out of
	/// [`Intake::facts_held`], and there is no ring of relayed entries here
	/// to be in.
	fn seen(&self, _user: &str, _op: &str) -> bool { false }

	/// **The polite no.** A fold lane has no pen for a carried entry: a
	/// record is a fact, and a `Cargo<Entry>` for this dataset is a carrier
	/// that read the lane wrong. Nothing is changed, and the carrier keeps
	/// the entry like every refusal.
	fn take(&self, _from: &str, _user: &str, _entry: &Entry) -> Result<Took, Error> {
		Err(Error::refused(
			"Vreji's records arrive as facts, not as relayed entries — there is \
			 nothing here to take one into.",
		))
	}

	/// This box's whole log, named the way the union verb names a fact.
	fn facts_held(&self) -> Option<Vec<Held>> { Some(self.spine.rlock().held()) }

	/// The facts `want` named, as the JSON `Fact<Stamped>` values a carrier
	/// rides — built by [`common::spine::Spine::cargo`], so a proof can't be
	/// dropped on one path and kept on another.
	fn facts_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		Some(
			self
				.spine
				.rlock()
				.cargo(want)
				.into_iter()
				.map(|fact| serde_json::to_value(fact).expect("a fact is JSON"))
				.collect(),
		)
	}

	/// **Parse, verify, adopt, fold, materialize — one cargo, all or
	/// nothing.** Every fact is parsed and admitted before a single row is
	/// written, so one malformed or forged fact refuses the whole cargo;
	/// [`Relay::absorb_facts`] then lands it.
	fn adopt_facts(&self, facts: &[serde_json::Value]) -> Result<usize, Error> {
		if facts.is_empty() {
			return Ok(0);
		}
		let mut cargo = Vec::with_capacity(facts.len());
		for value in facts {
			let fact: Fact<Stamped> = serde_json::from_value(value.clone()).map_err(|err| {
				Error::invalid(format!(
					"A fact in this cargo doesn't read as vreji's: {err}"
				))
			})?;
			admit(&fact)?;
			cargo.push(fact);
		}
		self.absorb_facts(&cargo).map_err(Error::invalid)
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeSet;

	use client::union::{Offer, wanted};
	use common::{error::Kind, spine::FactKey, test_env::TmpDir};
	use sonnerie::DatabaseReader;

	use super::*;
	use crate::db::spine::{LogRecord, Stamped};

	fn box_at(test: &str) -> (TmpDir, TmpDir, Arc<Spine>, Relay) {
		let spine_dir = TmpDir::new("vreji_relay", &format!("{test}_spine"));
		let log = TmpDir::new("vreji_relay", &format!("{test}_log"));
		std::fs::write(log.join("main"), "").unwrap();
		let spine = Arc::new(Spine::open(&spine_dir.join("vreji.spine.redb")).unwrap());
		let relay = Relay::new(spine.clone(), Some(log.path().to_path_buf()));
		(spine_dir, log, spine, relay)
	}

	fn record(key: &str, at: u64) -> LogRecord {
		LogRecord {
			key: key.into(),
			at,
			ip: "10.0.0.1".into(),
			user: Some("john12".into()),
			id: None,
			bytes: None,
			subject: None,
		}
	}

	fn fact(author: &str, counter: u64, key: &str, at: u64) -> Fact<Stamped> {
		Fact::new(author, Stamped::new(counter, record(key, at)))
	}

	/// The fold lane's four messages, no socket — auth's helper shape:
	/// `from` offers what it holds, `to` answers the want off its own log,
	/// and the cargo comes back as the JSON the union endpoint carries.
	fn union(from: &Relay, to: &Relay) -> Vec<serde_json::Value> {
		let offer = Offer {
			dataset: "vreji".into(),
			held: from.facts_held().expect("a spine"),
		};
		let known: BTreeSet<Held> = to.facts_held().expect("a spine").into_iter().collect();
		let want = wanted(&offer, |held| known.contains(held));
		from.facts_cargo(&want.want).expect("a spine")
	}

	fn rows(log: &std::path::Path, key: &str) -> Vec<sonnerie::Record> {
		DatabaseReader::new(log)
			.unwrap()
			.get(key)
			.into_iter()
			.collect()
	}

	/// **Two boxes converge, and a replay lands nothing.** Each box observed
	/// its own traffic, they hear each other once, and both folds are the
	/// same series; offering the same cargo again writes no fact and no
	/// record.
	#[test]
	fn two_boxes_converge_and_a_replay_lands_nothing() {
		let (_sa, _la, spine_a, relay_a) = box_at("converge_a");
		let (_sb, log_b, spine_b, relay_b) = box_at("converge_b");
		spine_a
			.apply_facts(&[
				fact("north", 1, "auth_login", 100),
				fact("north", 2, "chunk_write", 120),
			])
			.unwrap();
		spine_b
			.apply_facts(&[fact("south", 1, "auth_login", 110)])
			.unwrap();

		let b_to_a = union(&relay_b, &relay_a);
		assert_eq!(relay_a.adopt_facts(&b_to_a).unwrap(), 1);
		let a_to_b = union(&relay_a, &relay_b);
		assert_eq!(relay_b.adopt_facts(&a_to_b).unwrap(), 2);

		assert_eq!(spine_a.fold(), spine_b.fold(), "one fold, two boxes");
		assert_eq!(spine_a.held().len(), 3, "three facts, no duplicates");

		// Re-delivery: the same cargo lands nothing, the log does not move,
		// and the series does not grow.
		let before = rows(&log_b, "auth_login").len() + rows(&log_b, "chunk_write").len();
		assert_eq!(relay_b.adopt_facts(&a_to_b).unwrap(), 0, "nothing was new");
		assert_eq!(spine_b.held().len(), 3, "the log did not move");
		let after = rows(&log_b, "auth_login").len() + rows(&log_b, "chunk_write").len();
		assert_eq!(after, before, "nor did the series");
	}

	/// **The delivery order never moves the series.** Two receivers take
	/// the same cargo in opposite orders; both fold to the same `Series`,
	/// row for row.
	#[test]
	fn the_delivery_order_never_moves_the_series() {
		let (_sa, _la, spine_a, relay_a) = box_at("order_a");
		let (_sb, _lb, spine_b, relay_b) = box_at("order_b");
		let cargo: Vec<serde_json::Value> = [
			fact("north", 1, "auth_login", 100),
			fact("north", 2, "chunk_write", 90),
			fact("south", 1, "auth_login", 95),
		]
		.iter()
		.map(|fact| serde_json::to_value(fact).unwrap())
		.collect();

		assert_eq!(relay_a.adopt_facts(&cargo).unwrap(), 3);
		let reversed: Vec<serde_json::Value> = cargo.iter().rev().cloned().collect();
		assert_eq!(relay_b.adopt_facts(&reversed).unwrap(), 3);
		assert_eq!(spine_a.fold(), spine_b.fold());
	}

	/// **A materialized row is the fact, and no typed reader can parse it
	/// verbatim.** Adopting through the JSON face writes one `s` row under
	/// the record's key carrying the fact whole — proof included — while
	/// `RecordValues::parse` refuses it, so the ip-log readers never
	/// mistake a restored fact for an original observation.
	#[test]
	fn a_materialized_row_is_the_fact_and_not_a_typed_observation() {
		let (_sa, _la, spine_a, relay_a) = box_at("materialize_a");
		let (_sb, log_b, _spine_b, relay_b) = box_at("materialize_b");
		let observed = fact("north", 1, "auth_login", 100);
		spine_a.apply_facts(&[observed.clone()]).unwrap();

		let cargo = union(&relay_a, &relay_b);
		assert_eq!(relay_b.adopt_facts(&cargo).unwrap(), 1);

		let rows = rows(&log_b, "auth_login");
		assert_eq!(rows.len(), 1);
		assert!(
			common::vreji::RecordValues::parse(&rows[0]).is_none(),
			"VREJI-3: a fact row is skipped by the typed reader, never parsed as one"
		);
		let back: Fact<Stamped> = serde_json::from_str(&rows[0].get::<String>(0)).unwrap();
		assert_eq!(back, observed, "the row carries the fact whole");
	}

	/// **A forged proof refuses the whole cargo** — the signature no longer
	/// covers the op it rode with — and the box logs nothing, good facts
	/// included.
	#[test]
	fn a_forged_fact_refuses_the_whole_cargo_and_lands_nothing() {
		let (_sa, _la, spine_a, relay_a) = box_at("forged_a");
		let (_sb, _lb, _spine_b, relay_b) = box_at("forged_b");
		spine_a.sign_facts_with(FactKey::from_bytes([7; 32]));
		spine_a
			.try_commit(
				(),
				vec![Stamped::new(1, record("auth_login", 100))],
				"north",
				true,
			)
			.unwrap();

		let held = relay_a.facts_held().expect("a spine");
		let cargo = relay_a.facts_cargo(&held).expect("a spine");
		let mut fact: Fact<Stamped> = serde_json::from_value(cargo[0].clone()).unwrap();
		fact.op.counter += 1;

		let err = relay_b
			.adopt_facts(&[serde_json::to_value(&fact).unwrap()])
			.expect_err("a forged fact is refused");
		assert_eq!(err.kind(), Kind::Invalid);
		assert!(relay_b.facts_held().unwrap().is_empty(), "nothing landed");
	}

	/// **An unsigned fact on a signing box refuses the whole cargo.** The
	/// relay lets it through — the spine is the judge of whether this log
	/// signs — and the signing spine answers no before its transaction
	/// opens.
	#[test]
	fn an_unsigned_fact_is_refused_by_a_signing_spine() {
		let (_sa, _la, spine_a, relay_a) = box_at("unsigned_a");
		let (_sb, _lb, spine_b, relay_b) = box_at("unsigned_b");
		spine_a
			.apply_facts(&[fact("north", 1, "auth_login", 100)])
			.unwrap();
		spine_b.sign_facts_with(FactKey::from_bytes([9; 32]));

		let cargo = union(&relay_a, &relay_b);
		assert!(!cargo.is_empty(), "the unsigned fact is what rode");
		let err = relay_b
			.adopt_facts(&cargo)
			.expect_err("the signing spine refuses it");
		assert_eq!(err.kind(), Kind::Invalid);
		assert!(relay_b.facts_held().unwrap().is_empty(), "nothing landed");
	}

	/// **A proof from a node no record enrolls is refused.** The signature
	/// is good; the record is what says who may write, and this test process
	/// carries no plane and so no record — the same answer a box that has
	/// never been handed one gives.
	#[test]
	fn a_proof_from_an_unenrolled_node_is_refused() {
		let (_sa, _la, spine_a, relay_a) = box_at("enrolled_a");
		let (_sb, _lb, _spine_b, relay_b) = box_at("enrolled_b");
		spine_a.sign_facts_with(FactKey::from_bytes([5; 32]));
		spine_a
			.try_commit(
				(),
				vec![Stamped::new(1, record("auth_login", 100))],
				"north",
				true,
			)
			.unwrap();

		let cargo = union(&relay_a, &relay_b);
		let err = relay_b
			.adopt_facts(&cargo)
			.expect_err("nobody is enrolled here");
		assert_eq!(err.kind(), Kind::Refused);
		assert!(relay_b.facts_held().unwrap().is_empty(), "nothing landed");
	}
}
