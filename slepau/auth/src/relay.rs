//! **auth's end of the fold lane** — where a fact that arrived off the union
//! verb becomes roster.
//!
//! auth is `facts = "everywhere"`, `write = "member"` (`docs/replication.md`,
//! "Identity under replication"): every box folds the same log, and the fold
//! *is* the state. So this is the fold lane's [`Intake`] — the node's union
//! endpoint asks it what this box holds ([`Intake::facts_held`]), hands it
//! the facts a want named ([`Intake::facts_cargo`]), and calls
//! [`Intake::adopt_facts`] when a cargo arrives.
//!
//! The mailbox half of the trait is not auth's shape, and says so: `seen` is
//! false and `take` refuses politely, because a roster write is a fact, never
//! a journaled entry. On a dataset the record gives one writer, the lane is
//! never Fold in the first place, so this file is not asked there.
//!
//! ## What an adoption leaves behind
//!
//! [`DBAuth::absorb_facts`] lands the log and the row diff in one redb
//! transaction (`docs/family_cutover.md` §4), then swaps the in-memory DB for
//! the fold. What is left is the running box's half: the same projections
//! `serve.rs::build` writes at boot ([`AuthRelay::project`]) and one resource
//! ping — so a live adoption leaves the box exactly as a reboot onto the new
//! log would. The knob registers are one of those projections: the folded
//! family rows become `knobs.json` ([`crate::knobs::publish`]), and auth's
//! own two knobs are read back into the fields the mint path uses.

use client::{
	journal::Entry,
	union::{Held, Took},
};
use common::{
	error::Error,
	node::{Intake, Plane},
	socket::ResourceMessage,
	spine::facts::Fact,
	utils::{LockRecover, LockedAtomic},
};

use crate::db::{DBAuth, spine::Stamped};

/// The fold lane's end of the union verb: the one DB this box's doors and
/// the node's door both write, behind the handle boot built — and the box's
/// own name, which decides whose `Box` registers [`Self::project`]
/// materializes.
pub struct AuthRelay {
	db: LockedAtomic<DBAuth>,
	node: String,
}

impl AuthRelay {
	pub fn new(db: LockedAtomic<DBAuth>, node: String) -> Self { Self { db, node } }

	/// **What boot projects, projected after a live adoption.**
	///
	/// `serve.rs::build` reads the same four off the same DB in the same
	/// order once, at boot: the revocation watermarks folded into
	/// `revoked.json` ([`crate::revoke::merge`], never `publish` — a mark
	/// max-merges, it does not replace what gossip carried in), the device
	/// registry, the push rows beside it, and the knob registers into
	/// `knobs.json`. A box that adopted facts without this would answer every
	/// slepau's middleware off stale files until its next reboot, which is
	/// the window this closes — and for the knobs it would answer the whole
	/// settings page off yesterday's word.
	fn project(&self, db: &mut DBAuth) {
		crate::revoke::merge(db.revocations());
		crate::device::publish(db.devices());
		crate::push::publish(db.registrations());
		// The family rows the cargo just folded become this box's file; the
		// box's own rows are already in it, and `crosses()` kept every
		// other box's out of the cargo to begin with.
		crate::knobs::publish(db, &self.node);
		// Auth's own two knobs (`signin.lasts`, `everyone.claims`) are
		// fields the mint path reads, so a live adoption retunes them here
		// exactly as a reboot onto the same log would.
		db.read_settings();
		// One resource ping, the shape every service's write broadcasts.
		// auth carries no socket layer, so `send_to` finds no fanout and
		// stops there — the call is here so the day auth grows one, a live
		// adoption tells it the roster moved.
		if let Some(plane) = Plane::current() {
			plane.send_to(crate::serve::SERVICE, ResourceMessage::from("users"));
		}
	}
}

/// **May this fact enter auth's log?** The two checks that need the record:
/// the proof must verify over the fact's own `(author, op)`, and the node
/// that signed must be enrolled in the record in force.
///
/// An unsigned fact is left to the spine's own admission — a keyless test
/// spine takes it, a signing spine refuses it — because whether this log
/// signs is a property of the log, not of this face.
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

impl Intake for AuthRelay {
	/// **False, on purpose.** This is the mailbox lane's dedupe question, and
	/// auth is a fold lane: the offer is answered out of
	/// [`Intake::facts_held`], and nothing here has a ring of relayed
	/// entries to be in.
	fn seen(&self, _user: &str, _op: &str) -> bool { false }

	/// **The polite no.** A fold lane has no pen for a carried entry: auth's
	/// writes are facts, and a `Cargo<Entry>` for its dataset is a carrier
	/// that read the lane wrong. Nothing is changed, and the carrier keeps
	/// the entry like every refusal.
	fn take(&self, _from: &str, _user: &str, _entry: &Entry) -> Result<Took, Error> {
		Err(Error::refused(
			"Auth's writes arrive as facts, not as relayed entries — this box has \
			 nothing here to take one into.",
		))
	}

	/// This box's whole **offered** log, named the way the union verb names a
	/// fact — [`DBAuth::union_held`], which withholds the rows that are this
	/// box's own: a box-scoped knob and a secret never ride a cargo
	/// ([`Stamped::crosses`]). `None` only for a DB that never had a spine —
	/// a test shape, not a box that carries auth.
	fn facts_held(&self) -> Option<Vec<Held>> { self.db.rlock().union_held() }

	/// The facts `want` named, as the JSON `Fact<Stamped>` values the hop
	/// carries — built through [`DBAuth::union_cargo`], the same offerable set
	/// the [`Intake::facts_held`] answer came from, so a proof can't be
	/// dropped on one path and kept on another, and a withheld row can't
	/// slip into a cargo.
	fn facts_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		self.db.rlock().union_cargo(want)
	}

	/// **Parse, verify, adopt, project — one cargo, all or nothing.**
	///
	/// Every fact is parsed and admitted before the write lock is taken, so
	/// one bad fact refuses the whole cargo and lands nothing — not even the
	/// good ones. [`DBAuth::absorb_facts`] then does the log and the rows in
	/// one transaction, and [`AuthRelay::project`] leaves the box the way a
	/// reboot onto the same log would. The count is how many facts were new;
	/// a replay is `Ok(0)` and projects nothing, because nothing moved.
	fn adopt_facts(&self, facts: &[serde_json::Value]) -> Result<usize, Error> {
		if facts.is_empty() {
			return Ok(0);
		}
		let mut parsed: Vec<Fact<Stamped>> = Vec::with_capacity(facts.len());
		for value in facts {
			let fact: Fact<Stamped> = serde_json::from_value(value.clone()).map_err(|err| {
				Error::invalid(format!(
					"A fact in this cargo doesn't read as auth's: {err}"
				))
			})?;
			admit(&fact)?;
			parsed.push(fact);
		}

		let mut db = self.db.wlock();
		let landed = db
			.absorb_facts(&parsed)
			// After the checks above, what the spine adds is the unsigned
			// fact on a signing box — malformed by this box's rules — or a
			// disk that said no; either way the carrier keeps the cargo.
			.map_err(|why| Error::invalid(why))?;
		if landed > 0 {
			self.project(&mut db);
		}
		Ok(landed)
	}
}

#[cfg(test)]
mod tests {
	use std::{
		collections::BTreeSet,
		path::Path,
		sync::{Arc, MutexGuard, RwLock, RwLockWriteGuard},
	};

	use client::union::{Offer, wanted};
	use common::{error::Kind, spine::facts::FactKey, test_env::TmpDir, utils::get_secs};

	use super::*;
	use crate::{
		db::{
			data::DBAuthData,
			spine::{Op, Rows, Spine, adopt},
		},
		test_env,
		user::Role,
	};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("auth_relay", test) }

	fn spine_at(dir: &Path) -> Spine { Spine::open(&dir.join("auth.spine.redb")).unwrap() }

	/// A fresh box with a spine attached, and the relay boot would register
	/// over the very same handle. The box is named after its test — a `Box`
	/// knob register is materialized only by the box it names.
	fn box_at(test: &str) -> (TmpDir, LockedAtomic<DBAuth>, AuthRelay) {
		let dir = tmp(test);
		let mut db = DBAuth::default();
		adopt(&mut db, spine_at(&dir));
		let db = Arc::new(RwLock::new(db));
		let relay = AuthRelay::new(db.clone(), test.to_owned());
		(dir, db, relay)
	}

	/// Hold the process-wide publication files still, and start them clean:
	/// every adoption projects into `revoked.json`, `devices.json` and
	/// `push.json`, which are one file per test process.
	fn projections() -> (RwLockWriteGuard<'static, ()>, MutexGuard<'static, ()>) {
		let revoked = test_env::revoked_guard();
		let devices = test_env::devices_guard();
		crate::revoke::publish(Default::default());
		crate::device::publish(Default::default());
		crate::push::publish(Default::default());
		(revoked, devices)
	}

	/// The fold lane's four messages, no socket: `from` offers what it holds,
	/// `to` answers the want off its own log, and the cargo comes back as the
	/// JSON the union endpoint would carry. The caller lands it with
	/// [`AuthRelay::adopt_facts`], exactly as `cargo_facts` does.
	fn union(from: &AuthRelay, to: &AuthRelay) -> Vec<serde_json::Value> {
		let offer = Offer {
			dataset: "auth".into(),
			held: from.facts_held().expect("a spine"),
		};
		let known: BTreeSet<Held> = to.facts_held().expect("a spine").into_iter().collect();
		let want = wanted(&offer, |held| known.contains(held));
		from.facts_cargo(&want.want).expect("a spine")
	}

	/// The whole state as one comparable value — the savefile shape, which
	/// is what both boxes must agree on.
	fn canonical(db: &DBAuth) -> serde_json::Value {
		serde_json::to_value(DBAuthData::from(db)).unwrap()
	}

	/// One person made at a box, unioned: the box that receives the fact logs
	/// that person in, with the same password.
	#[test]
	fn a_user_made_at_one_box_logs_in_at_the_other_through_the_relay() {
		let _files = projections();
		let (_dir_a, db_a, relay_a) = box_at("login_a");
		let (_dir_b, db_b, relay_b) = box_at("login_b");
		db_a
			.wlock()
			.new_user("john12", "john12", Role::Super)
			.unwrap();
		db_a
			.wlock()
			.new_user("sara", "sara's pass", Role::Member)
			.unwrap();

		let cargo = union(&relay_a, &relay_b);
		assert_eq!(cargo.len(), 2, "both facts ride");
		assert_eq!(relay_b.adopt_facts(&cargo).unwrap(), 2);

		let (user, max_age) = db_b
			.wlock()
			.login("sara", "sara's pass")
			.expect("sara logs in at the box that only heard about her");
		assert_eq!(user.user, "sara");
		assert!(max_age > 0);
		db_b
			.wlock()
			.login("sara", "wrong")
			.expect_err("the password rode too");
		assert_eq!(
			canonical(&db_a.rlock()),
			canonical(&db_b.rlock()),
			"both boxes read the same roster"
		);
	}

	/// Re-offering the same facts changes nothing: the op id is the fact's
	/// identity, the log does not grow, the state does not move, and the
	/// projection files are not rewritten for a cargo that landed nothing.
	#[test]
	fn a_replay_through_the_relay_is_a_no_op() {
		let _files = projections();
		let (_dir_a, db_a, relay_a) = box_at("replay_a");
		let (_dir_b, db_b, relay_b) = box_at("replay_b");
		db_a
			.wlock()
			.new_user("john12", "john12", Role::Super)
			.unwrap();
		db_a
			.wlock()
			.new_user("sara", "sara's pass", Role::Member)
			.unwrap();
		let cargo = union(&relay_a, &relay_b);
		assert_eq!(relay_b.adopt_facts(&cargo).unwrap(), 2);

		let before = canonical(&db_b.rlock());
		let log = db_b.rlock().spine().unwrap().facts().len();
		assert_eq!(relay_b.adopt_facts(&cargo).unwrap(), 0, "nothing was new");
		assert_eq!(
			db_b.rlock().spine().unwrap().facts().len(),
			log,
			"the log did not move"
		);
		assert_eq!(
			canonical(&db_b.rlock()),
			before,
			"and neither did the state"
		);
	}

	/// **A forged proof refuses the whole cargo.** The signature no longer
	/// covers the op it rode with — the one thing verification exists for —
	/// and the box it reached logs nothing, good facts included.
	#[test]
	fn a_forged_proof_refuses_the_whole_cargo_and_lands_nothing() {
		let _files = projections();
		let (_dir_a, db_a, relay_a) = box_at("forge_a");
		let (_dir_b, _db_b, relay_b) = box_at("forge_b");
		// A signs its facts, so there is a proof worth stealing.
		db_a
			.rlock()
			.spine()
			.unwrap()
			.sign_facts_with(FactKey::from_bytes([7; 32]));
		db_a
			.wlock()
			.new_user("john12", "john12", Role::Super)
			.unwrap();
		let held = relay_a.facts_held().expect("a spine");
		let cargo = relay_a.facts_cargo(&held).expect("a spine");

		let mut fact: Fact<Stamped> = serde_json::from_value(cargo[0].clone()).unwrap();
		fact.op.counter += 1;
		let forged = vec![serde_json::to_value(&fact).unwrap()];

		let err = relay_b
			.adopt_facts(&forged)
			.expect_err("a forged fact is refused");
		assert_eq!(err.kind(), Kind::Invalid);
		assert!(relay_b.facts_held().unwrap().is_empty(), "nothing landed");
	}

	/// **An unsigned fact on a signing box refuses the whole cargo.** The
	/// relay itself lets it through — the spine is the judge of whether this
	/// log signs — and the signing spine answers no, before its transaction
	/// opens.
	#[test]
	fn an_unsigned_fact_is_refused_by_a_signing_spine() {
		let _files = projections();
		let (_dir_a, db_a, relay_a) = box_at("unsigned_a");
		let (_dir_b, db_b, relay_b) = box_at("unsigned_b");
		db_b
			.rlock()
			.spine()
			.unwrap()
			.sign_facts_with(FactKey::from_bytes([9; 32]));
		db_a
			.wlock()
			.new_user("john12", "john12", Role::Super)
			.unwrap();

		let cargo = union(&relay_a, &relay_b);
		assert!(!cargo.is_empty(), "the unsigned fact is what rode");
		let err = relay_b
			.adopt_facts(&cargo)
			.expect_err("the signing spine refuses it");
		assert_eq!(err.kind(), Kind::Invalid);
		assert!(relay_b.facts_held().unwrap().is_empty(), "nothing landed");
	}

	/// **A proof from a node no record enrolls is refused.** The signature
	/// itself is good; the record is what says who may write, and this test
	/// process carries no plane and so no record — the same answer a box
	/// that has never been handed one gives.
	#[test]
	fn a_proof_from_an_unenrolled_node_is_refused() {
		let _files = projections();
		let (_dir_a, db_a, relay_a) = box_at("enroll_a");
		let (_dir_b, _db_b, relay_b) = box_at("enroll_b");
		db_a
			.rlock()
			.spine()
			.unwrap()
			.sign_facts_with(FactKey::from_bytes([5; 32]));
		db_a
			.wlock()
			.new_user("john12", "john12", Role::Super)
			.unwrap();

		let cargo = union(&relay_a, &relay_b);
		let err = relay_b
			.adopt_facts(&cargo)
			.expect_err("nobody is enrolled here");
		assert_eq!(err.kind(), Kind::Refused);
		assert!(relay_b.facts_held().unwrap().is_empty(), "nothing landed");
	}

	/// A revocation at one box, unioned through the relay: the other refuses
	/// the token, because the **projection** followed the fold — no manual
	/// `revoke::merge` in the test, which is exactly what boot does.
	#[test]
	fn a_revocation_still_projects_after_a_relay_adoption() {
		let _files = projections();
		let (_dir_a, db_a, relay_a) = box_at("revoke_a");
		let (_dir_b, db_b, relay_b) = box_at("revoke_b");
		db_a
			.wlock()
			.new_user("john12", "john12", Role::Super)
			.unwrap();
		db_a
			.wlock()
			.new_user("sara", "sara's pass", Role::Member)
			.unwrap();
		relay_b.adopt_facts(&union(&relay_a, &relay_b)).unwrap();

		// The token sara holds, minted at b before the revocation. The
		// process's test record is the CA: `ends::mint` signs with the box
		// key that record names, and `resolve` reads the same record.
		let doc = test_env::doc().expect("the test process's record");
		let user = db_b.rlock().users.get("sara").unwrap().rlock().clone();
		let minted = crate::ends::mint(&user, &Default::default(), Role::Member, 3600);
		assert!(
			crate::session::resolve(&minted.token, Some(doc.as_ref()))
				.unwrap()
				.is_some(),
			"sara's token verifies before anyone revokes her"
		);

		// The revocation, as a replica makes it: the record's watermark
		// raised and the fact committed — no door, no process-wide file.
		let post = {
			let db = db_a.rlock();
			let held = db.users.get("sara").unwrap();
			let mut guard = held.wlock();
			guard.revoke(get_secs());
			guard.clone()
		};
		db_a.rlock().commit_op(
			Rows::user(post.clone()),
			Op::Revoke { user: post.into() },
			"john12",
		);

		let cargo = union(&relay_a, &relay_b);
		assert_eq!(cargo.len(), 1, "one revocation fact crosses");
		assert_eq!(relay_b.adopt_facts(&cargo).unwrap(), 1);

		assert!(
			db_b.rlock().refuses("sara", minted.at),
			"the fold itself refuses a token issued at the mark"
		);
		// The relay projected the fold into the file every slepau's
		// middleware reads — the door's own check needs no second step.
		assert!(!crate::revoke::accepts(
			"sara",
			&crate::ends::rfc3339(minted.at)
		));
		assert!(
			crate::session::resolve(&minted.token, Some(doc.as_ref()))
				.unwrap()
				.is_none(),
			"and so does the door's own check"
		);
		crate::revoke::publish(Default::default());
	}
}
