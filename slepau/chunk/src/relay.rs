//! **chunk's end of the union verb** — where an entry that arrived in
//! somebody's pocket becomes a write.
//!
//! `client::union` moves entries; this is the half that turns one into
//! canon. It is [`common::node::Intake`] for `chunk`: the node's door
//! answers an [`Offer`](client::union::Offer) out of [`Relay::seen`] and
//! hands each [`Carried`](client::union::Carried) entry to
//! [`Relay::take`], which is the second step of D2 —
//! `docs/talebox_implementation.md`, "Sequencing": *entry union, stage →
//! owner*.
//!
//! ## This is not a second door
//!
//! A relayed write goes through [`socket::write_journaled`] — **the same
//! five rules, the same op-id dedupe, the same `auth::device::attribute`**
//! — as a write off a client socket. There is no relay-shaped copy of the
//! base-version comparison, no relay-shaped ring, and no relay-shaped
//! attribution, because the day there were two of any of them is the day
//! they disagree and the write they disagree about is the one that got
//! through. What is different here is only *who carried it*.
//!
//! ## What the token used to do, and what does it now
//!
//! On a socket, the token is what says who is writing. On this path there
//! is no token at all: the *claimed* user is vouched for by `from`, the
//! doc-enrolled node that handed the entry over, plus D1's device
//! signature when the entry carries one — and `attribute` still refuses a
//! proof that doesn't cover what it rode with, or a key this box knows is
//! somebody else's. An **unknown** device stays what it has been since D1:
//! not a refusal, because a member writing at a box that has never met
//! their phone is a Saturday at the campsite.
//!
//! That is authorization moving to the edge, which
//! `docs/talebox_implementation.md`'s "What this spends" calls the biggest
//! line on the bill, said out loud in the one file it lands in. The
//! carrying node is trusted to have checked read rights before it offered
//! the entry; this end checks the proof, the rules, and nothing about the
//! pocket.
//!
//! ## The other end of the same bill
//!
//! [`Relay::readable`] is where *this* box does that checking, when it is
//! the one being asked to hand entries over. It is one line, and the line
//! is a call to `DB::get_chunk` — the same lookup a `views/*` request goes
//! through — because "every union answer is computed by the same one
//! function a service's socket already asks" is the sentence that keeps a
//! distributed authorization problem from becoming a distributed
//! authorization *implementation*.

use std::{
	collections::HashSet,
	net::{IpAddr, Ipv4Addr},
};

use client::{
	demote::CanonSnapshot,
	journal::Entry,
	union::{Held, Took},
};
use common::{
	client_ip::ClientIp,
	node::Intake,
	socket::{ResourceSender, SocketCtx},
	utils::LockedAtomic,
	vreji::log_actor_id,
};
use log::{info, warn};

use crate::{
	db::{self, DB, chunk::ChunkId, ops::Outcome},
	socket::{self, Journaled, Write},
};

/// The owner's end of the union verb, holding exactly what a write needs:
/// the DB the pen writes into, and the fanout the rest of the family reads
/// its result off.
pub struct Relay {
	db: LockedAtomic<DB>,
	tx_resource: ResourceSender,
}

impl Relay {
	pub fn new(db: LockedAtomic<DB>, tx_resource: ResourceSender) -> Self {
		Self { db, tx_resource }
	}
}

/// `chunks/<id>/value`, or nothing this pen has an answer for.
///
/// The same three segments `socket::dispatch` splits a write's resource
/// into, checked here because a carried entry's resource was written by
/// somebody else's journal and has crossed a node to get here.
fn chunk_id(resource: &str) -> Result<ChunkId, String> {
	let refuse = || {
		format!(
			"'{resource}' isn't a chunk's value, so there is nothing here to \
			 write it to. Nothing was changed."
		)
	};
	let mut res = resource.split('/');
	if res.next() != Some("chunks") {
		return Err(refuse());
	}
	let id = res
		.next()
		.and_then(|id| id.parse::<ChunkId>().ok())
		.ok_or_else(refuse)?;
	if res.next() != Some("value") || res.next().is_some() {
		return Err(refuse());
	}
	Ok(id)
}

/// **May `user` read `resource`, as this pen answers it** — one function,
/// because there is one question.
///
/// `DB::get_chunk(id, user)` is the socket's own lookup: owner
/// short-circuit, then the `share:` set, then the public tier, all of it in
/// `DBChunk::has_access` where it has always lived. A predicate written
/// anywhere else would be a second opinion about who may read a note, and
/// the day it disagreed with this one would be a privacy leak inside a
/// family rather than a sync glitch — `docs/talebox_implementation.md`,
/// "What this spends". Hence a free function both union edges share:
/// [`Intake::readable`] answers the node-to-node door with it, and
/// `crate::union`'s `union/pickup` answers the client socket with it.
///
/// A resource this pen has no answer for is refused, exactly as
/// [`Intake::take`] refuses to write one. It arrived over a wire, in
/// somebody's pocket, from a journal this box did not write — the one
/// place a guess would be cheapest is the one place it costs the most.
pub(crate) fn readable(db: &LockedAtomic<DB>, user: &str, resource: &str) -> bool {
	let Ok(id) = chunk_id(resource) else {
		return false;
	};
	db::read(db).get_chunk(id, user).is_some()
}

/// chunk's word for what it did, in the word the carrier's journal acks
/// off. One to one, and deliberately exhaustive rather than a blanket
/// conversion: `client::journal::Outcome` has a fifth variant an owner
/// never says (`Dropped`), and a mapping that could grow one silently is
/// how a carrier ends up clearing an entry nobody applied.
fn took(outcome: Outcome) -> client::journal::Outcome {
	match outcome {
		Outcome::Applied => client::journal::Outcome::Applied,
		Outcome::Created => client::journal::Outcome::Created,
		Outcome::Conflict => client::journal::Outcome::Conflict,
		Outcome::Duplicate => client::journal::Outcome::Duplicate,
	}
}

impl Intake for Relay {
	fn seen(&self, user: &str, op: &str) -> bool {
		db::read(&self.db).op_seen(user, op).is_some()
	}

	/// The same ring, read whole instead of one op at a time — what the next
	/// seal puts on the head so a carrier's journal clears with nobody's
	/// socket in the middle (D3).
	fn applied(&self) -> Vec<Held> { db::read(&self.db).applied() }

	/// **The same DB, read the other way round**: not this box's live one but
	/// a snapshot of *the owner's*, which is what a carrier plans against
	/// before it offers anything (`talebox::canon`). Nothing of `self` comes
	/// into it — it is chunk's format, not this box's state — and it is on
	/// this trait because the format is the pen's and so are the other two
	/// questions. See [`crate::canon`].
	fn canon(&self, snapshot: &[u8]) -> Option<CanonSnapshot> {
		crate::canon::read(snapshot)
	}

	/// **What this box will hand a pocket** — read rights, asked of the one
	/// function that already answers them. The body is [`readable`], the free
	/// function the client-socket edge (`crate::union`) calls too: two doors,
	/// one predicate, or the day they disagree is the day a note gets out.
	///
	/// **`false` here is not "this write is stuck".** A chunk that does not
	/// exist yet has nobody with rights over it, so a *create* reads `false`
	/// — and its author still carries it, because
	/// [`client::journal::Journal::held_for`] offers a camper their own
	/// entries without asking. This answers exactly one question: may this
	/// asker be handed *somebody else's* write.
	fn readable(&self, user: &str, resource: &str) -> bool {
		readable(&self.db, user, resource)
	}

	fn take(
		&self,
		from: &str,
		user: &str,
		entry: &Entry,
	) -> Result<Took, common::error::Error> {
		// `Invalid`, not `Refused`: a resource this pen has no shape for is
		// not a state that could change on the next round.
		let id = chunk_id(&entry.resource).map_err(common::error::Error::Invalid)?;
		// A relayed write came off no socket of ours, so there is no echo to
		// suppress: a fresh context notifies everybody, this box included,
		// which is what a write nobody here is holding a connection for
		// wants.
		let ctx = SocketCtx::new(self.tx_resource.clone());
		// The honest ip for a carried write is nobody's — the author was at a
		// campsite days ago and the node that drove it home is not the author.
		// `from` is what names the carrier in the line below, and the record's
		// ip column says "not from an address" rather than a plausible lie.
		let ip = ClientIp(IpAddr::V4(Ipv4Addr::UNSPECIFIED));

		let written = socket::write_journaled(
			Write {
				id,
				// Verbatim, like everything else about the entry: the payload
				// its author signed is these fields, and a resource we tidied
				// would verify against nothing.
				resource: entry.resource.clone(),
				value: entry.value.clone(),
				op: Some(entry.op.clone()),
				base: entry.base.clone(),
				device: entry.device.clone(),
				sig: entry.sig.clone(),
				// The same rule `client::proto::SocketMessage::write` applies on
				// the way out: an unsigned entry says nothing about its clock,
				// because nothing is covering the claim.
				at: entry.sig.is_some().then_some(entry.queued_at),
			},
			&ctx,
			&self.db,
			user,
			ip,
			// Never staged. A box holding somebody else's pen refuses this at
			// the fence long before it gets here; a box holding its own has
			// nothing to hold the write for.
			&None,
			None,
			&HashSet::new(),
		);

		match written {
			Ok(Journaled::Landed(outcome)) => {
				log_actor_id("chunk_relay", ip.0, user, id.inner().into());
				info!(
					"Took {user}'s '{}' from {from}: {:?}.",
					entry.op, outcome.outcome
				);
				Ok(Took::new(took(outcome.outcome), outcome.seq))
			},
			// Either way the carrier keeps the entry, loudly. Dropping
			// somebody's note on the strength of one error string is the silent
			// loss promise 2 refuses.
			Ok(Journaled::Refused(why)) | Err(why) => {
				warn!("Refused {user}'s '{}' from {from}: {why}", entry.op);
				// The pen's own no, in the pen's own words — the same sentence
				// its socket hands a person, unchanged.
				Err(common::error::Error::Refused(why))
			},
		}
	}
}

#[cfg(test)]
mod tests {
	//! The campsite arriving at the owner's door.
	//!
	//! `client::union` pins the verb's arithmetic; these pin what the pen
	//! does with what it delivers — that a relayed entry is its author's
	//! write and not the carrier's, and that the two cheats a carrier could
	//! try are refused here exactly as they are on a socket.

	use std::sync::{Arc, RwLock};

	use client::secret::DeviceKey;
	use common::{
		socket::ResourceMessage,
		utils::{LockRecover, fnv1a},
	};
	use tokio::sync::broadcast;

	use super::*;

	/// The owner's box: one chunk owned by john, readable by nina, and a
	/// relay in front of it.
	fn owner() -> (LockedAtomic<DB>, Relay) {
		crate::test_env::log_db();
		crate::test_env::devices();

		let (tx_resource, _rx) = broadcast::channel::<ResourceMessage>(16);
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		db.wlock()
			.set_chunk("# Notes\nshare: nina r".into(), "john")
			.unwrap();
		let relay = Relay::new(db.clone(), tx_resource);
		(db, relay)
	}

	/// The id of the one seeded chunk
	fn seed_id(db: &LockedAtomic<DB>) -> ChunkId {
		db.rlock().get_chunks("john").first().unwrap().chunk().id
	}

	/// The base marker a client holds for a chunk: its `value_hash`
	fn base_of(db: &LockedAtomic<DB>, id: ChunkId) -> String {
		fnv1a(&value_of(db, id)).to_string()
	}

	fn value_of(db: &LockedAtomic<DB>, id: ChunkId) -> String {
		db.rlock().get_chunk_(id).unwrap().chunk().value.clone()
	}

	/// What a camper queued, signed by the phone that queued it — the whole
	/// of what rides in a pocket.
	fn entry(
		id: ChunkId,
		value: &str,
		op: &str,
		base: Option<&str>,
		key: &DeviceKey,
	) -> Entry {
		let mut entry = Entry {
			op: op.into(),
			resource: format!("chunks/{id}/value"),
			value: value.into(),
			base: base.map(Into::into),
			queued_at: 1_700_000_000,
			..Default::default()
		};
		entry.sign(key);
		entry
	}

	/// A device this box knows is `user`'s
	fn device_of(user: &str) -> DeviceKey {
		let key = DeviceKey::mint();
		auth::device::enroll(key.public(), user);
		key
	}

	#[test]
	fn a_relayed_entry_lands_as_its_authors_write() {
		let (db, relay) = owner();
		let key = device_of("john");
		let id = seed_id(&db);
		let base = base_of(&db, id);

		// The Pi drove it home; john wrote it.
		let took = relay
			.take(
				"babab-dabab",
				"john",
				&entry(
					id,
					"# Notes\ntent\nshare: nina r",
					"babab_dabab",
					Some(&base),
					&key,
				),
			)
			.unwrap();

		assert_eq!(took.outcome, client::journal::Outcome::Applied);
		assert!(value_of(&db, id).contains("tent"));
		let recorded = db.rlock().op_seen("john", "babab_dabab").unwrap();
		assert_eq!(
			recorded.id, id,
			"the ring remembers it under the author's name, not the carrier's"
		);
		assert_eq!(
			took.seq, recorded.seq,
			"the carrier waits on the seal this box promised, never on one the \
			 relay invented"
		);
	}

	#[test]
	fn an_entry_the_ring_already_holds_is_a_duplicate() {
		let (db, relay) = owner();
		let key = device_of("john");
		let id = seed_id(&db);
		let queued = entry(
			id,
			"# Notes\ntent\nshare: nina r",
			"babab_dabab",
			Some(&base_of(&db, id)),
			&key,
		);

		assert!(
			!relay.seen("john", "babab_dabab"),
			"nothing has been carried yet"
		);
		relay.take("babab-dabab", "john", &queued).unwrap();

		// And this is what makes the round trip cheap: the offer is answered
		// out of the ring, so the entry never rides a second time.
		assert!(relay.seen("john", "babab_dabab"));
		let again = relay.take("lusab-babad", "john", &queued).unwrap();
		assert_eq!(again.outcome, client::journal::Outcome::Duplicate);
		assert_eq!(
			value_of(&db, id).matches("tent").count(),
			1,
			"two pockets carrying the same note is one write"
		);
	}

	#[test]
	fn an_entry_whose_signature_doesnt_cover_it_is_refused() {
		let (db, relay) = owner();
		let key = device_of("john");
		let id = seed_id(&db);
		let before = value_of(&db, id);
		let mut queued = entry(
			id,
			"# Notes\ntent\nshare: nina r",
			"babab_dabab",
			Some(&base_of(&db, id)),
			&key,
		);
		// Somebody rewrites the note in the pocket it was riding in.
		queued.value = "# Notes\nno tent\nshare: nina r".into();

		let err = relay.take("babab-dabab", "john", &queued).unwrap_err();
		// A refusal, not a malformed resource: the words are the pen's own
		// and the kind is what a carrier would branch on.
		assert_eq!(err.kind(), common::error::Kind::Refused);
		assert!(err.to_string().contains("prove"), "{err}");
		assert_eq!(value_of(&db, id), before, "nothing was changed");
		assert!(
			!relay.seen("john", "babab_dabab"),
			"and the op is still unspent, so the real entry can still land"
		);
	}

	#[test]
	fn an_entry_signed_by_somebody_elses_device_is_refused() {
		let (db, relay) = owner();
		let key = device_of("nina");
		let id = seed_id(&db);
		let before = value_of(&db, id);

		// Carried as john's, signed by nina's phone. One of the two is lying,
		// and this box doesn't have to guess which to know it isn't taking it.
		let err = relay
			.take(
				"babab-dabab",
				"john",
				&entry(
					id,
					"# Notes\ntent\nshare: nina r",
					"babab_dabab",
					Some(&base_of(&db, id)),
					&key,
				),
			)
			.unwrap_err();
		assert!(err.to_string().contains("nina"), "{err}");
		assert_eq!(value_of(&db, id), before, "nothing was changed");
	}

	#[test]
	fn an_entry_from_a_device_this_box_has_never_met_still_lands() {
		let (db, relay) = owner();
		// Minted, never enrolled here. D1's rule, unmoved: a member writing at
		// a box that has never met their phone is a Saturday at the campsite,
		// and the entry proves itself either way.
		let key = DeviceKey::mint();
		let id = seed_id(&db);

		let took = relay
			.take(
				"babab-dabab",
				"john",
				&entry(
					id,
					"# Notes\ntent\nshare: nina r",
					"babab_dabab",
					Some(&base_of(&db, id)),
					&key,
				),
			)
			.unwrap();
		assert_eq!(took.outcome, client::journal::Outcome::Applied);
		assert!(value_of(&db, id).contains("tent"));
	}

	// ── the offering end: what this box will hand a pocket ─────────────

	/// **`readable` is `get_chunk`, and that is the whole assertion.** Not
	/// "agrees with it on these three users" as a coincidence — the same
	/// call, so the day sharing grows a tier, the union answer grows it too
	/// without anybody remembering to come here.
	#[test]
	fn readable_is_the_answer_the_socket_already_gives() {
		let (db, relay) = owner();
		let id = seed_id(&db);
		let resource = format!("chunks/{id}/value");

		// john wrote it, nina is named in its `share:`, anna is a stranger —
		// and each of them gets the answer their own socket would get.
		for user in ["john", "nina", "anna"] {
			let socket = db.rlock().get_chunk(id, user).is_some();
			assert_eq!(
				relay.readable(user, &resource),
				socket,
				"a second opinion about who may read a note is a privacy leak \
				 inside the family, not a sync glitch — {user}"
			);
		}
		assert!(relay.readable("john", &resource), "the owner");
		assert!(relay.readable("nina", &resource), "shared with, read");
		assert!(
			!relay.readable("anna", &resource),
			"anna's phone offering to carry does not make her a reader"
		);
	}

	#[test]
	fn a_resource_this_pen_has_no_answer_for_is_not_readable() {
		let (db, relay) = owner();
		let id = seed_id(&db);
		for resource in [
			"",
			"chunks",
			&format!("chunks/{id}"),
			&format!("chunks/{id}/value/../../value"),
			&format!("chunks/{id}/props"),
			"chunks/not-an-id/value",
			"media/babab-babab/value",
		] {
			assert!(
				!relay.readable("john", resource),
				"'{resource}' came off a wire in somebody's pocket; the pen has \
				 no rights to look up and no business guessing"
			);
		}
	}

	/// A create names a chunk nothing holds yet, so nobody has rights over
	/// it — including its author. What carries it home is
	/// `Journal::held_for`'s first clause (your own entries are yours),
	/// not this.
	#[test]
	fn a_chunk_that_doesnt_exist_yet_is_readable_by_nobody() {
		let (db, relay) = owner();
		let unmade: ChunkId = "lusab-babad".parse().unwrap();
		assert!(db.rlock().get_chunk_(unmade).is_none());
		assert!(!relay.readable("john", &format!("chunks/{unmade}/value")));
	}

	#[test]
	fn an_entry_against_a_stale_base_makes_a_copy_and_never_a_merge() {
		let (db, relay) = owner();
		let key = device_of("john");
		let id = seed_id(&db);
		let stale = base_of(&db, id);

		// Home moved on while the entry was in a pocket.
		relay
			.take(
				"babab-dabab",
				"john",
				&entry(
					id,
					"# Notes\nstove\nshare: nina r",
					"babab_dabab",
					Some(&stale),
					&key,
				),
			)
			.unwrap();

		let took = relay
			.take(
				"babab-dabab",
				"john",
				&entry(
					id,
					"# Notes\ntent\nshare: nina r",
					"lusab_babad",
					Some(&stale),
					&key,
				),
			)
			.unwrap();
		assert_eq!(took.outcome, client::journal::Outcome::Conflict);

		let landed = value_of(&db, id);
		assert!(landed.contains("stove"), "{landed}");
		assert!(
			!landed.contains("tent"),
			"the original is never touched, and nothing is merged: {landed}"
		);
		let copy = db
			.rlock()
			.op_seen("john", "lusab_babad")
			.unwrap()
			.conflict_id
			.expect("the write landed beside the original, as a copy");
		assert!(value_of(&db, copy).contains("tent"));
	}
}
