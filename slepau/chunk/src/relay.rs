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
//!
//! ## The facts face
//!
//! On a fold-lane dataset (`docs/replication.md`, "Facts and union") the pen stops
//! being one box: every member holds the whole log, offers the names it
//! has, and adopts what it lacks. This is where a cargo of facts lands:
//! parse each as a [`Fact`] of chunk's [`Op`], verify a proof when one
//! rides with it and check its signer against the record in force, then
//! `db::spine::adopt_facts` — facts, fold and rows in **one** transaction —
//! and swap the in-memory state. A proof-free fact is left to the spine's
//! own admission: it refuses one on a signing spine and takes it on a
//! keyless test spine, and that rule has one home, not two.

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
	node::{Intake, Plane},
	socket::{ResourceMessage, ResourceSender, SocketCtx},
	spine::{Fact, admit_fact, cargo_json},
	utils::LockedAtomic,
	vreji::log_actor_id,
};
use log::{info, warn};

use crate::{
	db::{self, DB, chunk::ChunkId, ops::Outcome, spine::Op},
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
				// A carried entry is a whole value: a patch would have to be
				// assembled where the note lives, and that is the pen's own
				// door (`crate::db::dbchunk::Patch`).
				applied: None,
				op: Some(entry.op.clone()),
				base: entry.base.clone(),
				// A carried entry is a whole value, so its base is on the entry
				// and the two are one.
				signed_base: entry.base.clone(),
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

	/// The fold-lane answer to [`Relay::seen`]: the whole log, as union
	/// names. `None` is "this box has no spine and can't fold" — it is the
	/// only shape that gets one, so `Some(vec![])` stays what it means
	/// elsewhere: a real log with nothing in it yet.
	fn facts_held(&self) -> Option<Vec<Held>> { Some(db::read(&self.db).spine()?.held()) }

	/// The facts `want` names, as JSON `Fact<Op>` values — the carriage
	/// half. A fact that doesn't serialize drops the whole answer rather
	/// than riding half-formed: the caller keeps every one it already had
	/// and asks again next tick.
	fn facts_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		let spine = db::read(&self.db).spine()?;
		cargo_json(spine.cargo(want))
	}

	/// **Parse, verify, adopt, fold, materialize** — the receiver's one
	/// call for a whole cargo, refused whole when anything in it is wrong.
	fn adopt_facts(
		&self,
		facts: &[serde_json::Value],
	) -> Result<usize, common::error::Error> {
		if facts.is_empty() {
			return Ok(0);
		}
		// Parse and verify the whole cargo before a single row is written: a
		// malformed or forged fact refuses the cargo, not just itself. The
		// record in force is asked once, for the whole cargo: enrollment is
		// the record's question, and only a record can answer it — a box with
		// no doc in force, or no plane at all, cannot say who may sign, and
		// guessing yes is the one answer that would take a stranger's fact.
		let doc = Plane::current().and_then(|plane| plane.doc());
		let mut cargo = Vec::with_capacity(facts.len());
		for value in facts {
			let fact: Fact<Op> = serde_json::from_value(value.clone()).map_err(|err| {
				common::error::Error::invalid(format!(
					"A fact for chunk's spine didn't parse: {err}"
				))
			})?;
			admit_fact(&fact, doc.as_deref())?;
			cargo.push(fact);
		}

		// One guard for the whole adoption, the same one `write_journaled`
		// takes: a socket write that slipped between the transaction and the
		// state swap would otherwise be overwritten by the swap. The parse
		// above needs no guard and holds none.
		let mut guard = db::write(&self.db);
		let spine = guard.spine().ok_or_else(|| {
			common::error::Error::refused(
				"This box has no spine, so there is nowhere to fold those facts.",
			)
		})?;
		// One transaction for facts, fold and rows (`Spine::union_facts_with`),
		// so a crash cannot leave the rows behind the log boot trusts.
		let (landed, _) =
			db::spine::adopt_facts(&spine, &cargo).map_err(common::error::Error::invalid)?;
		if landed == 0 {
			// A replay: nothing new to read back and nobody to tell.
			return Ok(0);
		}
		// The state the transaction left in the rows, whole — including a row
		// no fact can speak for, which the fold alone doesn't hold.
		*guard = db::spine::reload(&spine).map_err(common::error::Error::internal)?;
		drop(guard);
		// One ping for the whole cargo: the views that re-request off it see
		// everything the transaction landed, and a replay returned above.
		let _ = self.tx_resource.send(ResourceMessage::from("chunks"));
		Ok(landed)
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
		spine::{FactKey, Proof},
		test_env::TmpDir,
		utils::{LockRecover, fnv1a},
	};
	use tokio::sync::broadcast;

	use super::*;
	use crate::test_env::note;

	/// The owner's box: one chunk owned by john, readable by nina, and a
	/// relay in front of it.
	fn owner() -> (LockedAtomic<DB>, Relay) {
		crate::test_env::own_home();

		let (tx_resource, _rx) = broadcast::channel::<ResourceMessage>(16);
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		db.wlock()
			.set_chunk(note("Notes").share("nina r").chunk("john"), "john")
			.unwrap();
		let relay = Relay::new(db.clone(), tx_resource);
		(db, relay)
	}

	/// The note the seeded chunk becomes, in the format of record
	/// ([`crate::test_env::note`]): a different body, the same claim and share
	fn edit(id: ChunkId, title: &str, body: &str, share: &str) -> String {
		note(title).under(id).body(body).share(share).value()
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
					&edit(id, "Notes", "tent\n", "nina r"),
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
			&edit(id, "Notes", "tent\n", "nina r"),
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
			&edit(id, "Notes", "tent\n", "nina r"),
			"babab_dabab",
			Some(&base_of(&db, id)),
			&key,
		);
		// Somebody rewrites the note in the pocket it was riding in.
		queued.value = edit(id, "Notes", "no tent\n", "nina r");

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
					&edit(id, "Notes", "tent\n", "nina r"),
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
					&edit(id, "Notes", "tent\n", "nina r"),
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
					&edit(id, "Notes", "stove\n", "nina r"),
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
					&edit(id, "Notes", "tent\n", "nina r"),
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

	// ── the facts face: the fold lane ─────────────────────────────────

	/// A box with a real, keyless spine behind its relay, plus the
	/// receiving end of its resource fanout so a ping can be counted.
	fn spined(
		test: &str,
	) -> (
		LockedAtomic<DB>,
		Relay,
		broadcast::Receiver<ResourceMessage>,
		TmpDir,
	) {
		crate::test_env::own_home();
		let dir = TmpDir::new("chunk_relay_facts", test);
		let spine = crate::db::spine::Spine::open(&dir.join("chunk.spine.redb")).unwrap();
		spine.import(&crate::db::def::DBData::default()).unwrap();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(crate::db::spine::load(spine)));
		let (tx_resource, rx) = broadcast::channel::<ResourceMessage>(16);
		let relay = Relay::new(db.clone(), tx_resource);
		(db, relay, rx, dir)
	}

	/// The facts face reads the log the spine keeps: `held` is what the
	/// spine holds, `cargo` hands those facts back as JSON, and an empty log
	/// is an answer — not "I don't fold".
	#[test]
	fn the_facts_face_speaks_the_log() {
		let (db, relay, _rx, _dir) = spined("face");
		assert_eq!(
			relay.facts_held(),
			Some(vec![]),
			"an empty log is a real answer: this box folds, and holds nothing yet"
		);
		assert_eq!(relay.facts_cargo(&[]), Some(vec![]));

		db.wlock()
			.set_chunk(note("Notes").share("nina r").chunk("john"), "john")
			.unwrap();
		let spine = db.rlock().spine().expect("the helper attached one");
		let held = relay.facts_held().unwrap();
		assert_eq!(held, spine.held());
		assert!(!held.is_empty(), "a committed write is a fact");
		let cargo = relay.facts_cargo(&held).unwrap();
		assert_eq!(cargo.len(), held.len());
		for (value, name) in cargo.iter().zip(&held) {
			let fact: Fact<Op> = serde_json::from_value(value.clone()).unwrap();
			assert_eq!(fact.author, name.user, "the JSON names its author");
		}
	}

	/// A DB with no spine is not a fold: "I can't read this dataset", the
	/// one answer the beacon sweep skips without a request.
	#[test]
	fn a_box_with_no_spine_doesnt_fold() {
		let (tx_resource, _rx) = broadcast::channel::<ResourceMessage>(4);
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let relay = Relay::new(db, tx_resource);
		assert_eq!(relay.facts_held(), None);
		assert_eq!(relay.facts_cargo(&[]), None);
	}

	/// Two boxes, one fact: committed at A, carried as JSON and adopted at B
	/// through the adapter's own call. The union converges, the replay is a
	/// no-op, and each landing wakes the views exactly once.
	///
	/// Both spines are keyless — this test process carries no record, and a
	/// proofed fact is refused without one ([`a_signed_fact_with_no_record_is_refused`]);
	/// the proofed crossing is the matrix's `receiver` cell.
	#[test]
	fn two_boxes_converge_and_a_replay_lands_nothing() {
		let (db_a, relay_a, _rx_a, _dir_a) = spined("converge_a");
		let (db_b, relay_b, mut rx_b, _dir_b) = spined("converge_b");

		db_a
			.wlock()
			.set_chunk(note("Packing list").share("nina r").chunk("john"), "john")
			.unwrap();
		let held = relay_a.facts_held().unwrap();
		assert_eq!(held.len(), 1, "one commit, one fact");
		let cargo = relay_a.facts_cargo(&held).unwrap();

		assert_eq!(relay_b.adopt_facts(&cargo).unwrap(), 1);
		assert_eq!(relay_b.facts_held().unwrap(), held, "the union moved");
		assert_eq!(
			serde_json::to_value(db_b.rlock().spine().unwrap().export().unwrap()).unwrap(),
			serde_json::to_value(db_a.rlock().spine().unwrap().export().unwrap()).unwrap(),
			"two boxes, one fold — the rows agree"
		);
		assert!(rx_b.try_recv().is_ok(), "a landed cargo wakes the views");
		assert!(
			matches!(rx_b.try_recv(), Err(broadcast::error::TryRecvError::Empty)),
			"once, not once per fact"
		);

		// The carrier offers the same cargo again: every fact is held, so
		// nothing lands and nobody is woken.
		let before = db_b.rlock().spine().unwrap().oplog_end();
		assert_eq!(relay_b.adopt_facts(&cargo).unwrap(), 0);
		assert_eq!(db_b.rlock().spine().unwrap().oplog_end(), before);
		assert_eq!(relay_b.facts_held().unwrap(), held);
		assert!(
			matches!(rx_b.try_recv(), Err(broadcast::error::TryRecvError::Empty)),
			"a replay is not news"
		);
	}

	/// **A proofed fact from a box no record enrolls is refused**, whole
	/// cargo, nothing landed. A signature that verifies says who signed; the
	/// record is the only thing that says they may, and this box has none —
	/// the same `Refused` a live box gives before its first doc arrives.
	#[test]
	fn a_signed_fact_with_no_record_is_refused() {
		let (db_a, relay_a, _rx_a, _dir_a) = spined("enroll_a");
		let (_db_b, relay_b, mut rx_b, _dir_b) = spined("enroll_b");
		db_a
			.rlock()
			.spine()
			.unwrap()
			.sign_facts_with(FactKey::from_bytes([5u8; 32]));

		db_a
			.wlock()
			.set_chunk(note("Notes").share("nina r").chunk("john"), "john")
			.unwrap();
		let cargo = relay_a.facts_cargo(&relay_a.facts_held().unwrap()).unwrap();
		// The proof itself is good: it verifies over the fact it rode with.
		let fact: Fact<Op> = serde_json::from_value(cargo[0].clone()).unwrap();
		fact
			.proof
			.as_ref()
			.unwrap()
			.verify(&fact.author, &fact.op)
			.unwrap();

		let err = relay_b.adopt_facts(&cargo).unwrap_err();
		assert_eq!(err.kind(), common::error::Kind::Refused, "{err}");
		assert_eq!(relay_b.facts_held(), Some(vec![]), "nothing landed");
		assert!(rx_b.try_recv().is_err(), "and nobody was woken");
	}

	/// One forged fact refuses the whole cargo — the genuine fact riding
	/// beside it does not land either, and nobody is woken.
	#[test]
	fn a_forged_fact_refuses_the_whole_cargo() {
		let (db_a, relay_a, _rx_a, _dir_a) = spined("forge_a");
		let (_db_b, relay_b, mut rx_b, _dir_b) = spined("forge_b");
		db_a
			.wlock()
			.set_chunk(note("Notes").share("nina r").chunk("john"), "john")
			.unwrap();
		let held = relay_a.facts_held().unwrap();
		let genuine = relay_a.facts_cargo(&held).unwrap().pop().unwrap();

		// A proof that doesn't cover the fact it rides with: signed for
		// somebody else's name, the way a carrier relabelling a fact would.
		let mut forged: Fact<Op> = serde_json::from_value(genuine.clone()).unwrap();
		let stranger = FactKey::from_bytes([9u8; 32]);
		forged.proof = Some(Proof::sign(&stranger, "not-the-author", &forged.op).unwrap());
		let cargo = vec![genuine, serde_json::to_value(forged).unwrap()];

		let err = relay_b.adopt_facts(&cargo).unwrap_err();
		assert_eq!(err.kind(), common::error::Kind::Invalid, "{err}");
		assert_eq!(
			relay_b.facts_held(),
			Some(vec![]),
			"the whole cargo refused: the good fact didn't land either"
		);
		assert!(rx_b.try_recv().is_err(), "nothing landed, nobody was woken");
	}

	/// A signing spine refuses an unsigned fact, and the refusal is the
	/// spine's own admission rule — the adapter does not re-implement it.
	#[test]
	fn an_unsigned_fact_refuses_a_signing_spine() {
		let (db_a, relay_a, _rx_a, _dir_a) = spined("unsigned_a");
		let (db_b, relay_b, mut rx_b, _dir_b) = spined("unsigned_b");
		db_b
			.rlock()
			.spine()
			.unwrap()
			.sign_facts_with(FactKey::from_bytes([7u8; 32]));

		db_a
			.wlock()
			.set_chunk(note("Notes").share("nina r").chunk("john"), "john")
			.unwrap();
		let cargo = relay_a.facts_cargo(&relay_a.facts_held().unwrap()).unwrap();

		let err = relay_b.adopt_facts(&cargo).unwrap_err();
		assert_eq!(err.kind(), common::error::Kind::Invalid, "{err}");
		assert_eq!(relay_b.facts_held(), Some(vec![]), "nothing landed");
		assert!(rx_b.try_recv().is_err(), "and nobody was woken");
	}

	/// A row no fact can speak for — a pool-head import — survives an
	/// adoption in memory, the way `materialize` makes it survive on disk.
	/// The fold alone doesn't hold it, which is why the state swap re-reads
	/// the rows rather than building the graph from the fold.
	#[test]
	fn an_adoption_keeps_a_row_no_fact_can_speak_for() {
		let (db_a, relay_a, _rx_a, _dir_a) = spined("factless_a");
		let dir_b = TmpDir::new("chunk_relay_facts", "factless_b");
		let spine_b = crate::db::spine::Spine::open(&dir_b.join("chunk.spine.redb")).unwrap();
		let factless: ChunkId = "dabab_babab".parse().unwrap();
		let mut old = crate::db::def::DBData::default();
		old.chunks.push(crate::db::chunk::Chunk {
			id: factless,
			value: note("Untouched").under(factless).value(),
			owner: "john".into(),
			created: 1,
			modified: 1,
		});
		spine_b.import(&old).unwrap();
		let db_b: LockedAtomic<DB> = Arc::new(RwLock::new(crate::db::spine::load(spine_b)));
		let (tx_resource, _rx) = broadcast::channel::<ResourceMessage>(16);
		let relay_b = Relay::new(db_b.clone(), tx_resource);

		db_a
			.wlock()
			.set_chunk(note("Notes").share("nina r").chunk("john"), "john")
			.unwrap();
		let held = relay_a.facts_held().unwrap();
		let cargo = relay_a.facts_cargo(&held).unwrap();
		assert_eq!(relay_b.adopt_facts(&cargo).unwrap(), 1);

		let db_b = db_b.rlock();
		assert!(
			db_b.get_chunk_(factless).is_some(),
			"the row no fact can speak for stayed in memory"
		);
		assert!(
			db_b
				.get_chunks("john")
				.iter()
				.any(|c| c.chunk().value.contains("nina")),
			"and the adopted fact is here too"
		);
	}
}
