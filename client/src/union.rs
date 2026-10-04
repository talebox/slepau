//! **Entry union** — the one verb that moves writes between journals.
//!
//! Everything that stores writes is a [`Journal`](crate::journal::Journal).
//! Per dataset, exactly one of them also holds the pen. Until now the only
//! way an entry could travel from one journal to another was the socket the
//! author happened to be holding — which is why a shared stage's drain was
//! "a truthful forecast and an unmoved queue", why a demoted node's tail sat
//! on disk, and why every situation wanted a pipe of its own.
//!
//! This is that pipe, once, as a verb:
//!
//! ```text
//! Offer   "here is every (user, op) I hold for this dataset"
//! Want    "send me these; I already had those"
//! Cargo   the entries themselves, FIFO, runs intact
//! Landings what the pen did with each one
//! ```
//!
//! ## Why an id list and not a fingerprint
//!
//! A family's journal holds tens of entries, not millions. Willow-style
//! range fingerprints buy sub-linear reconciliation over a set nobody here
//! has, at the cost of a protocol two people can hold in their heads. The
//! day an id list stops fitting, *this file* changes and its callers don't
//! — which is the only reason the offer is a type rather than a query
//! string.
//!
//! ## Why this is safe to run over any authenticated edge
//!
//! An [`Entry`](crate::journal::Entry) is immutable, op-id'd and — since
//! D1 — self-verifying, so union of two journals is union of two sets of
//! immutable facts: trivially convergent, no clocks, no vector anything.
//! What is *not* here is the interesting half: applying entries stays behind
//! the one pen, where conflict detection is still a single base-version
//! comparison. Union moves entries. It never moves authority.
//!
//! ## Whole runs, and why filtering can't tear one
//!
//! Campsite ordering is already a value-hash chain: Anna's write at the Pi
//! is based on the hash of John's result. A union that shipped entry 3 of a
//! run without entries 1 and 2 would hand the owner a base it has never
//! seen, and the owner would answer `conflict` where the plan said
//! `applied`. [`Cargo`] is therefore built FIFO over the whole journal —
//! and the *only* thing the [`Want`] filter removes is ops the receiver has
//! already applied, which are exactly the ones it does not need to see
//! again. A filter that can only drop already-landed entries cannot tear a
//! run.
//!
//! Even where it did, nothing is lost: the owner would answer `conflict`
//! instead of `applied`, which is "planner predicts, owner decides"
//! verbatim, and the later re-drain is a `duplicate`. Never loss.
//!
//! ## What a refusal means, and why it does not clear anything
//!
//! [`Landing::outcome`] is an `Option`, and `None` is the owner refusing
//! the entry outright — a proof that doesn't cover what it rode with, a
//! resource this pen doesn't serve. Every *outcome* is the write landing
//! (a conflict copy is the write landing, as a copy), so an outcome clears
//! the entry from the carrier's journal. A refusal clears nothing: the
//! carrier keeps holding it, loudly, because dropping somebody's note on
//! the strength of one error string is the silent loss promise 2 refuses.
//! A wedged entry is visible in a pending count; a discarded one is not.

use serde::{Deserialize, Serialize};

use crate::journal::Outcome;

/// How many entries may ride one exchange.
///
/// A bound rather than a page size: a carrier with more than this delivers
/// the rest on the next round, and the round after that, because the thing
/// driving a union is a loop that already runs on a timer. It exists so one
/// journal can never make a peer parse an unbounded body — the same reason
/// [`common::wire::WIRE_MAX_BYTES`] exists on the control plane, arrived at
/// from the other direction.
pub const UNION_MAX: usize = 256;

/// One entry's name: whose write it is, and the op id its author minted.
///
/// The op id alone would nearly do — they are random 32-bit proquints — but
/// "nearly" is doing real work in that sentence, and the owner's dedupe ring
/// is keyed per user anyway (`chunk`'s `op_seen(user, op)`). Two campers
/// colliding on an op id must not make one of them invisible.
#[derive(
	Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
pub struct Held {
	pub user: String,
	pub op: String,
}

impl Held {
	pub fn new(user: impl Into<String>, op: impl Into<String>) -> Self {
		Self {
			user: user.into(),
			op: op.into(),
		}
	}
}

/// **"Here is every (user, op) I hold for this dataset."**
///
/// The dataset is named because the receiver has to know *whose pen* is
/// being asked — a box carries several, and an entry for one of them is not
/// an entry for another.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Offer {
	pub dataset: String,
	pub held: Vec<Held>,
}

/// **"Send me these; I already had those."**
///
/// `known` is spelled out rather than left as the complement of `want`,
/// and that is deliberate: the complement is a subtraction two sides have
/// to agree on, and the day they disagree the carrier clears an entry
/// nobody applied. Said explicitly, a receiver that answers nothing clears
/// nothing.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Want {
	pub want: Vec<Held>,
	pub known: Vec<Held>,
}

/// One entry, with whose write it is.
///
/// The user rides beside the entry rather than inside it because that is
/// where it already lives: a [`crate::journal::Journal`] is one person's
/// queue, and a stage keeps one per user in a directory ([`common::stage`]
/// says what it stores them in). Widening
/// [`Entry`](crate::journal::Entry) would change a format four other things
/// read, to say something the file name says.
///
/// **The payload is generic, and every cargo names it.** The verb is about
/// `(author, op)` names and immutable cargo, not about the client's shape:
/// a box's op-log offers `common::spine` facts through the very same four
/// messages, and `Cargo<NoteOp>` (say) is as much a cargo as `Cargo<Entry>`
/// is. The entry lane spells `Cargo<Entry>`, the fact lane its own op type;
/// the JSON of a payload is the same shape either way.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Carried<E> {
	pub user: String,
	pub entry: E,
}

/// The entries a peer asked for, FIFO, runs intact.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Cargo<E> {
	pub dataset: String,
	pub entries: Vec<Carried<E>>,
}

/// Hand-written, not derived: the derive would put an `E: Default` bound on
/// the struct, and a fact payload need not be default-constructible (only
/// the *cargo* is — serde's `#[serde(default)]` builds an empty one).
impl<E> Default for Cargo<E> {
	fn default() -> Self {
		Self {
			dataset: String::new(),
			entries: Vec::new(),
		}
	}
}

/// What the pen did with one relayed entry.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Landing {
	pub user: String,
	pub op: String,
	/// The write landing. `None` is a **refusal** — see the module docs for
	/// why the two are a different fact and why only one of them clears an
	/// entry.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub outcome: Option<Outcome>,
	/// The snapshot sequence that will seal it, when the owner pools. The
	/// carrier hands this to [`crate::journal::Journal::ack`] unchanged, and
	/// the awaiting-durable tail does the rest.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub seq: Option<u64>,
	/// Why it was refused, in the owner's words. Only ever set beside a
	/// `None` outcome, because that is the only case a human has to read.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub why: Option<String>,
}

impl Landing {
	/// The write landed: applied, created, a conflict copy, or a duplicate
	/// the pen had already seen.
	pub fn landed(held: &Held, took: Took) -> Self {
		Self {
			user: held.user.clone(),
			op: held.op.clone(),
			outcome: Some(took.outcome),
			seq: took.seq,
			why: None,
		}
	}

	/// The pen would not take it, and said why.
	pub fn refused(held: &Held, why: impl Into<String>) -> Self {
		Self {
			user: held.user.clone(),
			op: held.op.clone(),
			outcome: None,
			seq: None,
			why: Some(why.into()),
		}
	}

	/// Either, from what an intake answered.
	///
	/// Generic over the refusal rather than taking a `String`: the owner's
	/// end (`common::node::Intake::take`) answers a kinded error now, and
	/// this crate is the one that must not learn `common`'s types — it
	/// builds for Android and `common` drags a whole server in. `Display`
	/// is all a landing ever wanted from a refusal anyway: [`Landing::why`]
	/// is for a person to read, never for anyone to parse.
	pub fn of<E: std::fmt::Display>(held: &Held, took: Result<Took, E>) -> Self {
		match took {
			Ok(took) => Self::landed(held, took),
			Err(why) => Self::refused(held, why.to_string()),
		}
	}

	pub fn held(&self) -> Held { Held::new(&self.user, &self.op) }
}

/// The answer to a [`Cargo`].
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Landings {
	pub landings: Vec<Landing>,
}

/// What a pen did with one entry, as the pen's own service says it.
///
/// The service answers in these two fields and never builds a [`Landing`]
/// itself: which user and which op it was is the *carrier's* bookkeeping,
/// and a slepau that had to restate them would be a second place for them
/// to be wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Took {
	pub outcome: Outcome,
	pub seq: Option<u64>,
}

impl Took {
	pub fn new(outcome: Outcome, seq: Option<u64>) -> Self { Self { outcome, seq } }
}

/// **The receiving half of an offer: what do I lack?**
///
/// `has` is the pen's own dedupe question, asked once per offered op — for
/// `chunk` that is the ring inside its DB, which already ships with every
/// snapshot. Nothing here reads a journal or touches a disk, which is what
/// makes the whole verb testable without a socket.
///
/// The want list is capped at [`UNION_MAX`]: a carrier holding more gets
/// the oldest of them, in the order it offered them, and the rest on the
/// next round.
pub fn wanted(offer: &Offer, has: impl Fn(&Held) -> bool) -> Want {
	let mut want = Want::default();
	for held in &offer.held {
		if has(held) {
			want.known.push(held.clone());
		} else if want.want.len() < UNION_MAX {
			want.want.push(held.clone());
		}
	}
	want
}

/// The `known` half of a [`Want`], as landings a journal can ack off.
///
/// "The owner already has this op" is a `duplicate` and nothing else — the
/// same word the owner's own dedupe ring answers with when a phone re-sends
/// after an ambiguous failure, so a carrier's journal clears through the
/// one path everything else clears through. No sequence: the write landed
/// in some earlier snapshot, and inventing a number for it would make a
/// carrier wait on a seal its entry was never going to be in.
pub fn duplicates(known: &[Held]) -> Vec<Landing> {
	known
		.iter()
		.map(|held| Landing::landed(held, Took::new(Outcome::Duplicate, None)))
		.collect()
}

/// One exchange, counted — the log line, the screen, and what a test
/// asserts on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unioned {
	/// Entries the carrier offered.
	pub offered: usize,
	/// …of which the pen asked for these.
	pub sent: usize,
	/// …and already had these.
	pub known: usize,
	/// Entries that left the carrier's queue, either way.
	pub cleared: usize,
	/// Entries the pen refused. These stay on the carrier's disk.
	pub refused: usize,
}

impl Unioned {
	pub fn add(&mut self, other: Unioned) {
		self.offered += other.offered;
		self.sent += other.sent;
		self.known += other.known;
		self.cleared += other.cleared;
		self.refused += other.refused;
	}

	/// Whether anything at all happened — what a caller checks before
	/// spending a log line on it.
	pub fn moved(&self) -> bool { self.cleared > 0 || self.refused > 0 }
}

impl std::fmt::Display for Unioned {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(
			f,
			"{} offered, {} sent, {} already there, {} cleared",
			self.offered, self.sent, self.known, self.cleared
		)?;
		if self.refused > 0 {
			write!(f, ", {} REFUSED and still held", self.refused)?;
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::journal::Entry;

	fn held(user: &str, op: &str) -> Held { Held::new(user, op) }

	#[test]
	fn an_offer_splits_into_what_the_pen_lacks_and_what_it_had() {
		let offer = Offer {
			dataset: "north/chunk".into(),
			held: vec![held("anna", "a"), held("john", "b"), held("anna", "c")],
		};
		let want = wanted(&offer, |h| h.op == "b");
		assert_eq!(want.want, vec![held("anna", "a"), held("anna", "c")]);
		assert_eq!(want.known, vec![held("john", "b")]);
	}

	#[test]
	fn one_users_op_is_not_anothers() {
		// The dedupe ring is per user, and so is this: two campers colliding
		// on a 32-bit op id must not make one of them invisible.
		let offer = Offer {
			dataset: "north/chunk".into(),
			held: vec![held("anna", "a"), held("john", "a")],
		};
		let want = wanted(&offer, |h| h.user == "john");
		assert_eq!(want.want, vec![held("anna", "a")]);
		assert_eq!(want.known, vec![held("john", "a")]);
	}

	#[test]
	fn a_want_is_bounded_and_the_rest_waits() {
		let offer = Offer {
			dataset: "north/chunk".into(),
			held: (0..UNION_MAX + 10)
				.map(|i| held("anna", &i.to_string()))
				.collect(),
		};
		let want = wanted(&offer, |_| false);
		assert_eq!(want.want.len(), UNION_MAX);
		// Oldest first, in the order they were offered: a bound must not
		// reorder a queue whose whole meaning is its order.
		assert_eq!(want.want[0], held("anna", "0"));
	}

	#[test]
	fn what_the_pen_already_had_clears_as_a_duplicate_and_waits_for_no_seal() {
		let landings = duplicates(&[held("anna", "a")]);
		assert_eq!(landings, vec![Landing {
			user: "anna".into(),
			op: "a".into(),
			outcome: Some(Outcome::Duplicate),
			seq: None,
			why: None,
		}]);
	}

	#[test]
	fn a_refusal_is_a_different_fact_from_an_outcome() {
		let landed =
			Landing::of::<&str>(&held("anna", "a"), Ok(Took::new(Outcome::Applied, Some(7))));
		let refused = Landing::of(&held("anna", "b"), Err("not a chunk id"));
		assert_eq!(landed.outcome, Some(Outcome::Applied));
		assert_eq!(landed.seq, Some(7));
		assert_eq!(landed.why, None);
		// The one that must never be mistaken for "it landed with no sequence"
		assert_eq!(refused.outcome, None);
		assert_eq!(refused.why.as_deref(), Some("not a chunk id"));
	}

	#[test]
	fn the_wire_format_is_pinned() {
		let offer = Offer {
			dataset: "north/chunk".into(),
			held: vec![held("anna", "lusab_babad")],
		};
		assert_eq!(
			serde_json::to_string(&offer).unwrap(),
			r#"{"dataset":"north/chunk","held":[{"user":"anna","op":"lusab_babad"}]}"#
		);
		// An empty body is a legal offer — a carrier with nothing to say
		// still asks, because the answer is what clears its journal.
		assert_eq!(
			serde_json::from_str::<Offer>("{}").unwrap(),
			Offer::default()
		);
		// A landing carries only what it has: no `seq`, no `why`, no keys.
		assert_eq!(
			serde_json::to_string(&Landing::landed(
				&held("anna", "lusab_babad"),
				Took::new(Outcome::Created, None)
			))
			.unwrap(),
			r#"{"user":"anna","op":"lusab_babad","outcome":"created"}"#
		);
	}

	#[test]
	fn a_cargo_can_carry_anything_immutable_and_named() {
		// The engine spike's shape: a spine's fact is `(author, op)`, and the
		// verb that moves client entries moves it unchanged — the payload is
		// the only difference, and it is a type parameter now.
		#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
		struct Op {
			op: String,
			words: String,
		}
		let cargo: Cargo<Op> = Cargo {
			dataset: "north/notes".into(),
			entries: vec![Carried {
				user: "anna".into(),
				entry: Op {
					op: "lusab_babad".into(),
					words: "# Packing list\n".into(),
				},
			}],
		};
		let json = serde_json::to_string(&cargo).unwrap();
		assert_eq!(
			json,
			r##"{"dataset":"north/notes","entries":[{"user":"anna","entry":{"op":"lusab_babad","words":"# Packing list\n"}}]}"##
		);
		assert_eq!(serde_json::from_str::<Cargo<Op>>(&json).unwrap(), cargo);

		// The entry lane, payload named: the same struct every endpoint in
		// the tree sends.
		let plain: Cargo<Entry> = Cargo {
			dataset: "north/chunk".into(),
			entries: vec![Carried {
				user: "anna".into(),
				entry: Entry {
					op: "lusab_babad".into(),
					..Default::default()
				},
			}],
		};
		assert!(serde_json::to_string(&plain).unwrap().starts_with(
			r#"{"dataset":"north/chunk","entries":[{"user":"anna","entry":{"op":"lusab_babad""#
		));
	}

	#[test]
	fn a_carried_entry_keeps_every_byte_its_author_signed() {
		use crate::secret::DeviceKey;
		let key = DeviceKey::mint();
		let mut entry = Entry {
			op: "lusab_babad".into(),
			resource: "chunks/babab_dabab/value".into(),
			value: "# Packing list\n".into(),
			base: Some("1234".into()),
			queued_at: 1_700_000_000,
			..Default::default()
		};
		entry.sign(&key);
		let cargo = Cargo {
			dataset: "north/chunk".into(),
			entries: vec![Carried {
				user: "anna".into(),
				entry: entry.clone(),
			}],
		};
		let back: Cargo<Entry> =
			serde_json::from_str(&serde_json::to_string(&cargo).unwrap()).unwrap();
		assert_eq!(back, cargo);
		// The whole point of the trip: the owner asks the entry who wrote it
		// rather than asking the pocket that brought it.
		assert_eq!(back.entries[0].entry.signed_by(), Some(key.public()));
	}

	#[test]
	fn the_count_says_when_a_carrier_is_still_holding_something() {
		let mut count = Unioned {
			offered: 3,
			sent: 2,
			known: 1,
			cleared: 2,
			refused: 1,
		};
		assert!(count.to_string().contains("REFUSED"));
		count.add(Unioned {
			cleared: 1,
			..Default::default()
		});
		assert_eq!(count.cleared, 3);
		assert!(!Unioned::default().moved());
	}
}
