//! **The replica's door**: adopting another box's facts and reading the
//! roster back out (`docs/replication.md`, "The engine"; "Identity under
//! replication").
//!
//! A union receiver does three things and nothing else: the cargo's facts
//! land in the spine, idempotent by `(author, op id)`; the whole log folds
//! (`AuthSchema`'s `Fold`); and the fold is written back into the state
//! tables — the rows are the fold's cache, not a second truth. The first
//! two and the write-back are one transaction ([`Self::absorb_facts`]). The
//! in-memory [`DBAuth`] then becomes that fold, minus the box's own policy
//! (`max_age`, household claims), which is `knobs.json`'s and never a
//! fact's.
//!
//! What this module deliberately does not do: publish the revocation
//! watermark file. [`DBAuth::refuses`] is the fold's own answer, off the
//! facts alone; projecting it onto `revoked.json` — `revoke::merge` — is
//! the running box's step, next to the boot that already does it, so a
//! reader that only wants the state (a test, a replica mid-union) never
//! touches a process-wide file.

use std::collections::BTreeSet;

use client::union::Held;
use common::spine::{Fact, Fold};

use super::{
	DBAuth,
	spine::{AuthData, AuthSchema, Rows, Spine, Stamped, union_facts},
};

impl DBAuth {
	/// **Adopts foreign facts, folds, and writes the row diff — one durable
	/// transaction** ([`Spine::union_facts_with`], `docs/family_cutover.md`
	/// §4). Answers how many facts were new; a set already held lands nothing
	/// and leaves every table (and therefore every answer) exactly where it
	/// was.
	///
	/// The facts carry their authors' own counters, so they keep their
	/// place in the merge order no matter whose box they reach. This box's
	/// next commit mints above whatever it has seen of that author
	/// ([`Spine::next_counter`]).
	pub fn absorb_facts(&mut self, facts: &[Fact<Stamped>]) -> Result<usize, String> {
		let Some(spine) = self.spine.clone() else {
			return Err(
				"This DB has no spine, so there is nowhere to union facts into.".into(),
			);
		};
		let (landed, data) = spine.union_facts_with(facts, |_txn, _fresh, data| {
			Ok::<Rows, String>(self.rows_against(data))
		})?;
		if !facts.is_empty() {
			self.rebase(data, &spine);
		}
		Ok(landed)
	}

	/// [`DBAuth::absorb_facts`], under the name the matrix roster cell and
	/// the pre-C2 union door already call it by. One body, so the two cannot
	/// drift.
	pub fn absorb(&mut self, facts: &[Fact<Stamped>]) -> Result<usize, String> {
		self.absorb_facts(facts)
	}

	/// **Re-reads the whole log's fold** into the in-memory DB and the
	/// state tables — the repair entry point for the day the rows and the
	/// log disagree.
	pub fn refold(&mut self) -> Result<(), String> {
		let Some(spine) = self.spine.clone() else {
			return Err("This DB has no spine to fold.".into());
		};
		self.refold_from(&spine)
	}

	fn refold_from(&mut self, spine: &std::sync::Arc<Spine>) -> Result<(), String> {
		let data = spine.fold();
		let rows = self.rows_against(&data);
		if !rows.is_empty() {
			spine.try_commit(rows, Vec::new(), "", true)?;
		}
		self.rebase(data, spine);
		Ok(())
	}

	/// **The facts this box offers the family**, as union names — everything
	/// its log holds except the rows that are this box's own
	/// ([`Stamped::crosses`]: a box-scoped knob, a secret).
	///
	/// This and [`DBAuth::union_cargo`] are the *only* union-shaped reads of
	/// auth's log, and both build from [`union_facts`] — so the box-local
	/// rule is applied where an offer is made, not left to a caller who could
	/// forget it. `None` is a DB that never had a spine, a test shape.
	pub fn union_held(&self) -> Option<Vec<Held>> {
		let spine = self.spine()?;
		Some(
			union_facts(&spine)
				.into_iter()
				.map(|fact| Held::new(fact.author, AuthSchema::op_id(&fact.op)))
				.collect(),
		)
	}

	/// The facts `want` names, as the JSON `Fact<Stamped>` values the hop
	/// carries — read through the same [`union_facts`] the offer was, so a
	/// want can never name a row the offer withheld, and a cargo can never
	/// carry one even if a caller handed this an offer that did.
	pub fn union_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		let spine = self.spine()?;
		let wanted: BTreeSet<Held> = want.iter().cloned().collect();
		Some(
			union_facts(&spine)
				.into_iter()
				.filter(|fact| {
					wanted.contains(&Held::new(fact.author.clone(), AuthSchema::op_id(&fact.op)))
				})
				.map(|fact| serde_json::to_value(fact).expect("a fact is JSON"))
				.collect(),
		)
	}

	/// **The in-memory half of a fold**: everything the fold speaks for is
	/// replaced, while the box's own policy survives — settings are
	/// `knobs.json`'s now, and a peer's old `SettingsSet` fact must not
	/// retune this box — and the spine is put back on the new DB.
	fn rebase(&mut self, data: AuthData, spine: &std::sync::Arc<Spine>) {
		let (max_age, claims) = (self.max_age, self.claims.clone());
		*self = DBAuth::from(data);
		self.max_age = max_age;
		self.claims = claims;
		self.spine = Some(std::sync::Arc::clone(spine));
	}

	/// The row diff between what this box holds and what the fold says —
	/// deletes first, then puts, exactly the shape [`Rows`] applies.
	fn rows_against(&self, data: &AuthData) -> Rows {
		let users: BTreeSet<&str> =
			data.roster.users.iter().map(|u| u.user.as_str()).collect();
		let invites: BTreeSet<u32> =
			data.roster.invites.iter().map(|i| i.id.inner()).collect();
		let joins: BTreeSet<u32> = data.roster.joins.iter().map(|j| j.id.inner()).collect();
		Rows {
			users_put: data.roster.users.clone(),
			users_del: self
				.users
				.keys()
				.filter(|name| !users.contains(name.as_str()))
				.cloned()
				.collect(),
			invites_put: data.roster.invites.clone(),
			invites_del: self
				.invites
				.keys()
				.filter(|id| !invites.contains(&id.inner()))
				.copied()
				.collect(),
			joins_put: data.roster.joins.clone(),
			joins_del: self
				.joins
				.keys()
				.filter(|id| !joins.contains(&id.inner()))
				.copied()
				.collect(),
			departed_put: data
				.roster
				.departed
				.iter()
				.map(|(name, at)| (name.clone(), *at))
				.collect(),
			departed_del: self
				.departed
				.keys()
				.filter(|name| !data.roster.departed.contains_key(*name))
				.cloned()
				.collect(),
			// The knob registers the fold holds, whole: a set or a tombstone,
			// upserted by key. There are no deletes because a register never
			// leaves a full log — an unset is a row (`value: None`), not an
			// absence.
			knobs_put: data.knobs.clone(),
			..Default::default()
		}
	}

	/// **Would this box refuse a token for `user` issued at `iat`, on its
	/// roster alone?** The watermark is max-merged into the fold, so a
	/// revocation made at any box reaches this answer through facts —
	/// before (and independently of) the published `revoked.json` every
	/// slepau's middleware reads.
	pub fn refuses(&self, user: &str, iat: u64) -> bool {
		self
			.revocations()
			.get(user)
			.is_some_and(|mark| iat <= *mark)
	}
}

#[cfg(test)]
mod tests {
	use std::path::Path;

	use client::union::{Cargo, Carried, Offer, wanted};
	use common::{
		spine::facts::Fact,
		test_env::TmpDir,
		utils::{LockRecover, get_secs},
	};

	use super::*;
	use crate::{
		db::{
			data::DBAuthData,
			invite::InviteSet,
			spine::{Op, adopt},
		},
		ends, test_env,
		user::Role,
	};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("auth_union", test) }

	fn spine_at(dir: &Path) -> Spine { Spine::open(&dir.join("auth.spine.redb")).unwrap() }

	/// A fresh box with a spine attached — the shape a boot builds.
	fn box_at(test: &str) -> (TmpDir, DBAuth) {
		let dir = tmp(test);
		let mut db = DBAuth::default();
		adopt(&mut db, spine_at(&dir));
		(dir, db)
	}

	/// The union verb's four messages, no socket: `from` offers, `to` asks
	/// for what it lacks, the facts ride a `Cargo<Stamped>`, and the caller
	/// lands them with [`DBAuth::absorb`]. Answers the cargo.
	fn union(from: &Spine, to: &Spine) -> Vec<Fact<Stamped>> {
		let offer = Offer {
			dataset: "auth".into(),
			held: from.held(),
		};
		let want = wanted(&offer, |held| to.has_fact(&held.user, &held.op));
		let cargo: Cargo<Stamped> = Cargo {
			dataset: "auth".into(),
			entries: from
				.cargo(&want.want)
				.into_iter()
				.map(|fact| Carried {
					user: fact.author,
					entry: fact.op,
				})
				.collect(),
		};
		assert_eq!(
			cargo.entries.len(),
			want.want.len(),
			"the cargo answers the want"
		);
		cargo
			.entries
			.iter()
			.map(|carried| Fact::new(carried.user.clone(), carried.entry.clone()))
			.collect()
	}

	/// The whole state as one comparable value — the savefile shape, which
	/// is what both boxes must agree on.
	fn canonical(db: &DBAuth) -> serde_json::Value {
		serde_json::to_value(DBAuthData::from(db)).unwrap()
	}

	/// One person made at a box, unioned: the box that receives the fact
	/// logs that person in, with the same password.
	#[test]
	fn a_user_made_at_one_box_logs_in_at_the_other() {
		let (_dir_a, mut a) = box_at("login_a");
		let (_dir_b, mut b) = box_at("login_b");
		a.new_user("john12", "john12", Role::Super).unwrap();
		a.new_user("sara", "sara's pass", Role::Member).unwrap();

		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		assert_eq!(facts.len(), 2, "both facts ride");
		assert_eq!(b.absorb_facts(&facts).unwrap(), 2);

		let (user, max_age) = b
			.login("sara", "sara's pass")
			.expect("sara logs in at the box that only heard about her");
		assert_eq!(user.user, "sara");
		assert!(max_age > 0);
		b.login("sara", "wrong").expect_err("the password rode too");
		assert_eq!(
			canonical(&a),
			canonical(&b),
			"both boxes read the same roster"
		);
	}

	/// A revocation at one box, unioned: the other refuses the token. The
	/// refusal is the same comparison `revoke::accepts` makes, and the
	/// published watermark follows the fold once it is projected.
	#[test]
	fn a_revocation_at_one_box_refuses_a_token_at_the_other() {
		let _revoked = test_env::revoked_guard();
		let _devices = test_env::devices_guard();
		crate::revoke::publish(Default::default());
		crate::device::publish(Default::default());
		let (_dir_a, mut a) = box_at("revoke_a");
		let (_dir_b, mut b) = box_at("revoke_b");
		a.new_user("john12", "john12", Role::Super).unwrap();
		a.new_user("sara", "sara's pass", Role::Member).unwrap();
		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&facts).unwrap();

		// The token sara holds, minted at b before the revocation. The
		// process's test record is the CA: `ends::mint` signs with the box
		// key that record names, and `resolve` reads the same record.
		let doc = test_env::doc().expect("the test process's record");
		let user = b.users.get("sara").unwrap().rlock().clone();
		let minted = ends::mint(&user, &Default::default(), Role::Member, 3600);
		assert!(
			crate::session::resolve(&minted.token, Some(doc.as_ref()))
				.unwrap()
				.is_some(),
			"sara's token verifies before anyone revokes her"
		);

		// The revocation, as a replica makes it: the record's watermark
		// raised and the fact committed — no door, no process-wide file.
		let post = {
			let held = a.users.get("sara").unwrap();
			let mut guard = held.wlock();
			guard.revoke(get_secs());
			guard.clone()
		};
		a.commit_op(
			Rows::user(post.clone()),
			Op::Revoke { user: post.into() },
			"john12",
		);

		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		assert_eq!(facts.len(), 1, "one revocation fact crosses");
		assert_eq!(b.absorb_facts(&facts).unwrap(), 1);

		assert!(
			b.refuses("sara", minted.at),
			"the fold itself refuses a token issued at the mark"
		);

		// The projection every slepau's middleware reads follows the fold,
		// and then the door's own check refuses the very same token.
		crate::revoke::merge(b.revocations());
		assert!(
			crate::session::resolve(&minted.token, Some(doc.as_ref()))
				.unwrap()
				.is_none(),
			"and so does the door's own check"
		);
		assert!(!crate::revoke::accepts("sara", &ends::rfc3339(minted.at)));
		assert_eq!(canonical(&a), canonical(&b));

		crate::revoke::publish(Default::default());
	}

	/// Re-offering the same facts changes nothing: the op id is the fact's
	/// identity, the log does not grow, and the fold does not move.
	#[test]
	fn a_replayed_fact_changes_nothing() {
		let (_dir_a, mut a) = box_at("replay_a");
		let (_dir_b, mut b) = box_at("replay_b");
		a.new_user("john12", "john12", Role::Super).unwrap();
		a.new_user("sara", "sara's pass", Role::Member).unwrap();
		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&facts).unwrap();

		let before = canonical(&b);
		let log = b.spine().unwrap().facts().len();
		assert_eq!(b.absorb_facts(&facts).unwrap(), 0, "nothing was new");
		assert_eq!(
			b.spine().unwrap().facts().len(),
			log,
			"the log did not move"
		);
		assert_eq!(canonical(&b), before, "and neither did the state");
	}

	/// An invite is a fact before it is a link: minted at one box, unioned
	/// to the other, and redeemed **there** — no return trip, no single-use
	/// race with the minting box.
	#[test]
	fn an_invite_minted_at_one_box_redeems_at_the_other() {
		let (_dir_a, mut a) = box_at("invite_a");
		let (_dir_b, mut b) = box_at("invite_b");
		a.new_user("john12", "john12", Role::Super).unwrap();
		let out = a
			.new_invite("john12", InviteSet {
				user: "nina".into(),
				..Default::default()
			})
			.unwrap();

		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&facts).unwrap();
		assert_eq!(
			b.peek_invite(out.id, &out.secret).unwrap().user,
			"nina",
			"the link itself replicated"
		);
		let (user, _) = b
			.redeem_invite(out.id, &out.secret, "", "nina's pass")
			.expect("redeemed at the box that only holds the fact");
		assert_eq!(user.user, "nina");
		assert!(b.login("nina", "nina's pass").is_ok());

		// …and the redemption is a fact like any other, so the minting box
		// learns it and the two rosters converge on the name.
		let facts = union(&b.spine().unwrap(), &a.spine().unwrap());
		assert!(
			facts
				.iter()
				.any(|fact| matches!(fact.op.op, Op::InviteRedeem { .. }))
		);
		a.absorb_facts(&facts).unwrap();
		assert!(a.login("nina", "nina's pass").is_ok());
		assert_eq!(canonical(&a), canonical(&b));
	}

	/// **Two boxes redeem the same link at once — no single-use race to
	/// lose.** Both hold the invite fact; each redeems with a different
	/// password; the two facts union both ways. Both rosters fold to the
	/// same member with exactly one of the two passwords standing, and both
	/// boxes agree on which. The link itself is gone on both, as the fold's
	/// newest word about it.
	#[test]
	fn two_concurrent_redemptions_converge_to_one_member() {
		let (_dir_a, mut a) = box_at("race_a");
		let (_dir_b, mut b) = box_at("race_b");
		a.new_user("john12", "john12", Role::Super).unwrap();
		let out = a
			.new_invite("john12", InviteSet {
				user: "nina".into(),
				..Default::default()
			})
			.unwrap();
		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&facts).unwrap();

		// The race: both boxes redeem before either hears the other.
		a.redeem_invite(out.id, &out.secret, "", "anna's chosen pass")
			.unwrap();
		b.redeem_invite(out.id, &out.secret, "", "bob's chosen pass")
			.unwrap();

		// Both deliveries, both directions — then the two rosters.
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		assert_eq!(a.absorb_facts(&b_to_a).unwrap(), b_to_a.len());
		assert_eq!(b.absorb_facts(&a_to_b).unwrap(), a_to_b.len());
		assert_eq!(canonical(&a), canonical(&b), "one fold, two boxes");

		// Exactly one password stands, and the two boxes agree on which.
		let (a_first, b_first) = (
			a.login("nina", "anna's chosen pass").is_ok(),
			b.login("nina", "anna's chosen pass").is_ok(),
		);
		assert_eq!(a_first, b_first, "both boxes pick the same winner");
		assert_ne!(
			a.login("nina", "bob's chosen pass").is_ok(),
			a_first,
			"and exactly one of the two passwords works"
		);
		assert!(
			a.invites.is_empty() && b.invites.is_empty(),
			"the link is burned on both"
		);
	}

	/// The counter is the author's own, and a receiver's next write sorts
	/// after everything it has seen: [`Spine::next_counter`] on b, which
	/// holds a's facts, mints above them.
	#[test]
	fn a_receivers_next_counter_is_above_every_fact_it_has_seen() {
		let (_dir_a, mut a) = box_at("counter_a");
		let (_dir_b, mut b) = box_at("counter_b");
		a.new_user("john12", "john12", Role::Super).unwrap();
		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&facts).unwrap();

		// `new_user` commits under the empty actor — the fact is counter 1,
		// so the next one is 2.
		assert_eq!(b.spine().unwrap().next_counter(""), 2);
		b.commit_op(
			Rows::default(),
			Op::SettingsSet {
				max_age: 1,
				claims: Default::default(),
			},
			"",
		);
		let top = b
			.spine()
			.unwrap()
			.facts()
			.into_iter()
			.filter(|fact| fact.author.is_empty())
			.map(|fact| fact.op.counter)
			.max();
		assert_eq!(top, Some(2), "the new fact mints above every seen one");
	}
}
