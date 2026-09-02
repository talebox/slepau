//! **chunk's DB, read back out of a sealed snapshot as canon.**
//!
//! The other half of `talebox::canon`: that module finds the newest head
//! the placement doc's owner signed and reassembles the plaintext behind it
//! (head → manifest → chunks → plaintext, the recovery path, reused); this
//! turns those bytes into the two answers [`client::demote::plan`] wants —
//! *what version does the owner hold for this resource*, and *has its pen
//! already absorbed this op*.
//!
//! It lives here, and it has to. A snapshot's plaintext is one slepau's
//! whole DB as JSON (`common::init::backup`), so "which resources are in
//! there and what is each one's version" is chunk's arithmetic and nobody
//! else's: a resource is `chunks/<id>/value` and its version is
//! [`fnv1a`] of the **raw** value — the very string `write_journaled`'s
//! rule 4 compares a write's `base`
//! against. Two implementations of that comparison is one of them being
//! wrong on the day it matters, so the reader that produces the forecast
//! reads the same field the pen decides on, out of the same struct
//! ([`DBData`], not a copy of its shape).
//!
//! ## Why a snapshot is a safe thing to plan against
//!
//! It is *old* — up to a seal interval behind the owner's live DB. That
//! costs nothing, because the plan was never the decision: the owner re-runs
//! rules 4 and 5 when the write arrives and answers `conflict` where the
//! forecast said `applied`, which is `client::demote`'s "planner predicts,
//! owner decides" verbatim. Staleness moves the *number a human reads
//! beforehand*, never what lands.
//!
//! The dedupe ring is stale in the one safe direction too: every op it names
//! was genuinely applied by the pen that sealed it, and an op applied
//! *after* the seal is simply missing — so it rides again and comes back
//! `duplicate`. Under-reporting costs a round trip; over-reporting would ack
//! a write nobody applied out of somebody's queue, which is the silent loss
//! promise 2 refuses.

use client::demote::{CanonSnapshot, CanonView};
use common::utils::fnv1a;
use log::warn;

use crate::db::spine::ChunkSchema;

/// One sealed snapshot of chunk's DB, as canon.
///
/// `None` when the bytes won't read as a chunk DB at all — a snapshot of
/// some other slepau, a truncated blob, a format from the future. The caller
/// degrades to "I don't know", which is the answer this box gave before it
/// could read a head at all.
///
/// The bytes are whatever the seal lane wrote: a spine-seal envelope —
/// `{"spine_seal":1, "data": <DBData>, "ops": […]}`, checkpoint plus
/// ops-since, folded here by the same [`DBData::apply`] the boot ladder
/// replays through — or a legacy head, plain [`DBData`] JSON with no ops.
/// [`common::spine::seal::from_pool_head`] tells them apart.
///
/// [`DBData`] and not [`crate::db::DB`] on purpose: this wants the *stored*
/// shape, and building the live one would link every parent and child of
/// every note to answer a question about values.
///
/// [`DBData`]: crate::db::def::DBData
/// [`DBData::apply`]: crate::db::def::DBData::apply
pub fn read(snapshot: &[u8]) -> Option<CanonSnapshot> {
	let (mut data, ops) = common::spine::seal::from_pool_head::<ChunkSchema>(snapshot)
		.map_err(|err| {
			warn!(
				"A sealed snapshot of {} bytes doesn't read as a chunk DB ({err}), so \
				 nothing here can say what the owner holds. Plans forecast a visible \
				 copy, which is what they did before.",
				snapshot.len()
			);
		})
		.ok()?;
	// An envelope's delta, folded: base + ops = the state the writer sealed
	for entry in &ops {
		data.apply(&entry.op, &entry.actor);
	}

	let mut holds = CanonView::new();
	for chunk in &data.chunks {
		// The owner is who a conflict copy's badge names. It is who *owns* the
		// note rather than who touched it last, because that is the only
		// authorship a chunk records — and "ridif, while you were down" is still
		// an explanation where "someone" is a mystery file.
		holds = holds.holds(
			&format!("chunks/{}/value", chunk.id),
			&fnv1a(&chunk.value).to_string(),
			Some(&chunk.owner),
		);
	}

	// Through `applied`, never over the ring directly: that is where staged
	// outcomes are filtered out, and a staged write is one this box took for
	// an owner it could not reach. No pen has seen it, so canon has not
	// absorbed it, and saying otherwise would ack it out of a queue.
	let mut canon = CanonSnapshot::new(holds);
	for held in data.ops.applied() {
		canon = canon.took(&held.user, &held.op);
	}
	Some(canon)
}

#[cfg(test)]
mod tests {
	//! What a head says the owner holds, off the bytes it points at.

	use client::demote::Canon;

	use super::*;
	use crate::db::{
		DB,
		chunk::ChunkId,
		ops::{OpOutcome, Outcome},
	};

	fn outcome() -> OpOutcome {
		OpOutcome {
			outcome: Outcome::Applied,
			id: "lusab_babad".parse().unwrap(),
			conflict_id: None,
			seq: Some(7),
			staged: false,
		}
	}

	/// A DB with two notes and a ring, sealed the way `backup::seal` seals it:
	/// `serde_json` over the whole thing.
	fn sealed() -> (Vec<u8>, Vec<(ChunkId, String)>) {
		let mut db = DB::default();
		let mut notes: Vec<(ChunkId, String)> = vec![];
		for value in ["# Packing list\ntent", "# Notes\nshare: nina r"] {
			db.set_chunk(value.into(), "john").unwrap();
			let id = db
				.get_chunks("john")
				.iter()
				.map(|c| c.read().unwrap().chunk().id)
				.find(|id| !notes.iter().any(|(seen, _)| seen == id))
				.unwrap();
			notes.push((id, value.to_owned()));
		}
		db.op_record("anna", "babab_dabab", outcome());
		db.op_record("john", "lusab_babad", outcome());
		(serde_json::to_vec(&db).unwrap(), notes)
	}

	/// **A snapshot is canon, and its versions are the pen's own arithmetic.**
	///
	/// The number this produces has to be the number rule 4 compares against,
	/// or the forecast and the verdict are two different comparisons wearing
	/// one name.
	#[test]
	fn a_snapshot_holds_every_note_at_the_hash_the_pen_compares() {
		let (snapshot, notes) = sealed();
		let canon = read(&snapshot).expect("a chunk DB reads as canon");
		let canon = canon.of("anna");

		for (id, value) in &notes {
			let resource = format!("chunks/{id}/value");
			assert_eq!(
				canon.version(&resource),
				Some(fnv1a(value).to_string().as_str()),
				"a resource's version is fnv1a of its raw value, and nothing else"
			);
			assert_eq!(
				canon.writer(&resource),
				Some("john"),
				"so a conflict copy's badge can name somebody"
			);
		}
		assert_eq!(
			canon.version("chunks/babab_dabab/value"),
			None,
			"a note canon has never heard of stays 'I don't know'"
		);
	}

	/// **`absorbed` answers off the dedupe ring, and per camper.**
	///
	/// An op id is 32 bits minted on a phone and an `absorbed` is an entry
	/// acked out of a queue, so anna's id landing must never empty john's.
	#[test]
	fn absorbed_answers_from_the_ring_and_never_across_campers() {
		let (snapshot, _) = sealed();
		let canon = read(&snapshot).expect("a chunk DB reads as canon");

		assert!(canon.of("anna").absorbed("babab_dabab"));
		assert!(canon.of("john").absorbed("lusab_babad"));
		assert!(
			!canon.of("john").absorbed("babab_dabab"),
			"that op is anna's; john's identically-named write is a different \
			 write, and acking it would be silent loss"
		);
		assert!(!canon.of("nina").absorbed("babab_dabab"));
		assert!(!canon.of("anna").absorbed("dabab_babab"));
	}

	/// **A staged write is never canon's**, because no pen has seen it. The
	/// filter is `OpRing::applied`'s, and this pins that canon reads *through*
	/// it rather than around it.
	#[test]
	fn a_staged_op_is_not_something_canon_absorbed() {
		let mut db = DB::default();
		db.op_record("anna", "landed", outcome());
		db.op_record("anna", "held", OpOutcome {
			seq: None,
			staged: true,
			..outcome()
		});
		let canon = read(&serde_json::to_vec(&db).unwrap()).unwrap();
		assert!(canon.of("anna").absorbed("landed"));
		assert!(
			!canon.of("anna").absorbed("held"),
			"a write this box took for an owner it couldn't reach is nobody's canon"
		);
	}

	/// **A spine-seal envelope reads as canon too** — checkpoint plus
	/// ops-since, folded, so the versions and the ring are the writer's
	/// state at seal time, not the checkpoint's. This is what chunk's seal
	/// lane writes now (persistence.md step 3); the plain-DBData tests
	/// above pin that legacy heads keep parsing.
	#[test]
	fn a_spine_envelope_folds_to_the_writers_state() {
		use common::{spine::seal::Sealer, test_env::TmpDir, utils::get_secs};

		use crate::db::spine::{Spine, adopt};

		let dir = TmpDir::new("chunk_canon", "envelope");
		let mut db = DB::default();
		adopt(&mut db, Spine::open(&dir.join("chunk.spine.redb")).unwrap());

		// The base: one note, one ring entry, checkpointed
		db.set_chunk("# Packing list\ntent".into(), "john").unwrap();
		let id = db.get_chunks("john")[0].read().unwrap().chunk().id;
		db.op_record("anna", "babab_dabab", outcome());
		let mut sealer = Sealer::new(db.spine().unwrap());
		sealer.checkpoint(get_secs()).unwrap();

		// The delta: an edit and another ring entry ride as ops-since
		let value = "# Packing list\ntent and stove";
		db.set_chunk((id, value).into(), "john").unwrap();
		db.op_record("john", "lusab_babad", outcome());
		let bytes = sealer.envelope(get_secs()).unwrap();
		assert!(bytes.windows(12).any(|w| w == b"\"spine_seal\""));

		let canon = read(&bytes).expect("an envelope reads as canon");
		let resource = format!("chunks/{id}/value");
		assert_eq!(
			canon.of("anna").version(&resource),
			Some(fnv1a(value).to_string().as_str()),
			"the delta folded — the version is the writer's, not the checkpoint's"
		);
		assert!(canon.of("anna").absorbed("babab_dabab"));
		assert!(
			canon.of("john").absorbed("lusab_babad"),
			"a ring entry that rode as an op is absorbed too"
		);
	}

	/// **Bytes that are not a chunk DB are 'I don't know', never a guess.**
	#[test]
	fn a_snapshot_that_wont_parse_reads_as_unknown() {
		assert!(read(b"not json at all").is_none());
		assert!(read(&[]).is_none());
		// …and an empty DB parses and holds nothing, which is a different fact
		// and a true one.
		let empty = read(br#"{"chunks":[]}"#).expect("an empty DB is still a DB");
		assert!(empty.is_empty());
	}
}
