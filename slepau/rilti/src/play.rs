//! **A play is a fact** (`docs/rilti.md` §1, slice 2).
//!
//! A play says which record it is about, when the hand started it, how far it
//! got, and how it ended. A skip is not a second shape — it is
//! `ended: skip` with `heard_ms` saying where the hand landed on the bar.
//!
//! [`Op`] is **the spine's one op vocabulary** ([`crate::spine`]): the play's
//! shape here and the playlist's beside it ([`crate::playlist`]), because one
//! spine folds one log. [`Log`] is the fold of a whole log — `fold(facts) ->
//! Log` is the pure function `docs/replication.md` requires — and
//! [`History`] is one member's listening, which is what a door answers: the
//! fold keys every play read by the fact's author
//! (`common/src/spine/facts.rs`), so one member's plays can never fold into
//! another's. A playlist is the family's, not one member's: it folds by the
//! playlist id and keeps the author of its winning change
//! ([`crate::playlist::Playlists`]).
//!
//! **Order is the author's, never arrival's.** Plays are append-only union by
//! construction, ordered by `(author, counter, op_id)`; `counter` is the
//! author's own ordinal (`Spine::next_counter`), so two replicas that hold
//! the same facts fold the same [`History`], whatever order the cargo
//! arrived in.

use std::collections::BTreeMap;

use common::spine::{Fact, Fold};
use serde::{Deserialize, Serialize};

use crate::playlist::{Change, Playlists};

/// How a play ended (`docs/rilti.md` §1).
///
/// A track that ran out is `done`; one the hand left is `skip`, and
/// `heard_ms` says where; one the album's own stop cut short is `stop`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Ended {
	Done,
	Skip,
	Stop,
}

/// **The spine's one op vocabulary**: a play, or a change to a playlist.
///
/// A play's shape is §1's own — `{at, heard_ms, ended}` about the record the
/// resource names — spelled as one op because a spine's fact carries its
/// subject beside its value. `id` is the record's id as kurji and the shelf
/// spell it (`slepau/rilti/src/shelf.rs`'s `Track::id`), a bare string
/// nothing here parses. The playlist's shape is [`crate::playlist::Change`],
/// one op per create, rename, reorder or delete; the dispatch tag is the
/// only thing the two share.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
	Played {
		/// The record it is about — the shelf's `id`, kurji's media id.
		id: String,
		/// When the listener started it, unix seconds, as their hand said.
		at: u64,
		/// How far it got, milliseconds: the position the hand left it at.
		heard_ms: u64,
		ended: Ended,
	},
	/// One change to one playlist (slice 4, `docs/rilti.md` §1).
	Playlist(Change),
}

/// **One fact's counter, beside its body**, as every facts service's
/// `Stamped` is (`docs/family_services.md`, zarci and progra).
///
/// The counter is the author's own ordinal — never a wall clock and never an
/// arrival order — so a play made after seeing a peer's sorts after it, and
/// two identical plays are still two facts (`op_id` hashes the counter
/// inside the op, so the pair `(author, op_id)` stays the identity).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Stamped {
	pub counter: u64,
	#[serde(flatten)]
	pub op: Op,
}

impl Stamped {
	pub fn new(counter: u64, op: Op) -> Self { Self { counter, op } }
}

/// One play, read back: the fact's value without the dispatch tag — what a
/// history answers and what the ranker reads (`docs/rilti.md` §3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Play {
	pub id: String,
	pub at: u64,
	pub heard_ms: u64,
	pub ended: Ended,
}

/// **One member's listening**, in the order they heard it — `GET
/// /rilti/history`'s answer, and the `history` a ranker is handed.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
	pub plays: Vec<Play>,
}

impl History {
	pub fn len(&self) -> usize { self.plays.len() }

	pub fn is_empty(&self) -> bool { self.plays.is_empty() }
}

/// **The whole log, folded**: one author's run per member, and the family's
/// playlists.
///
/// `Data` for the spine's [`Fold`] — a function of the fact *set* and
/// nothing else. The door scopes a play read to its asker ([`Log::of`]); the
/// fold itself never guesses who is asking. A playlist is the family's list,
/// so it is not scoped to one member: [`Playlists`] keys by playlist id and
/// names the hand that wrote the winning change.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Log {
	/// Author → their plays, in the order they heard them.
	pub plays: BTreeMap<String, Vec<Play>>,
	/// The playlists, folded LWW and newest first (slice 4). `default` keeps a
	/// spine written before playlists still reading.
	#[serde(default)]
	pub playlists: Playlists,
}

impl Log {
	/// One member's history — the author is the identity (`docs/rilti.md`
	/// §1), so a read by anybody else is simply empty.
	pub fn of(&self, author: &str) -> History {
		History {
			plays: self.plays.get(author).cloned().unwrap_or_default(),
		}
	}

	/// The fold: every play under its author, ordered by
	/// `(counter, op_id)` — the canonical order within one author's run,
	/// with the op id breaking a counter two parted boxes both minted.
	///
	/// The spine hands [`Fold::fold`] the set sorted by `(author, op_id)`;
	/// a schema that needs another order re-sorts its own copy, which is
	/// exactly this (`common/src/spine/facts.rs`, "The fold is pure").
	pub fn fold(facts: &[Fact<Stamped>]) -> Log {
		// Keyed by `(counter, op_id)` while it sorts: a re-delivered fact
		// lands under the same key and is folded once, and the counter's
		// order is the order plays are read in.
		let mut rows: BTreeMap<&str, BTreeMap<(u64, String), Play>> = BTreeMap::new();
		for fact in facts {
			let Op::Played {
				id,
				at,
				heard_ms,
				ended,
			} = &fact.op.op
			else {
				// A playlist change is the other shape's to fold.
				continue;
			};
			rows.entry(fact.author.as_str()).or_default().insert(
				(
					fact.op.counter,
					<crate::spine::RiltiSchema as Fold>::op_id(&fact.op),
				),
				Play {
					id: id.clone(),
					at: *at,
					heard_ms: *heard_ms,
					ended: *ended,
				},
			);
		}
		Log {
			plays: rows
				.into_iter()
				.map(|(author, run)| (author.to_string(), run.into_values().collect()))
				.collect(),
			playlists: Playlists::fold(facts),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn played(author: &str, counter: u64, id: &str, ended: Ended) -> Fact<Stamped> {
		Fact::new(
			author,
			Stamped::new(counter, Op::Played {
				id: id.into(),
				at: 1_700_000_000 + counter,
				heard_ms: counter * 1000,
				ended,
			}),
		)
	}

	/// The fold keys every read by the fact's author: a member's plays are
	/// their own, and one member's listening never folds into another's.
	#[test]
	fn a_read_is_scoped_to_its_author() {
		let facts = vec![
			played("anna", 1, "one", Ended::Done),
			played("bob", 1, "two", Ended::Skip),
			played("anna", 2, "three", Ended::Stop),
		];
		let log = Log::fold(&facts);
		assert_eq!(
			log
				.of("anna")
				.plays
				.iter()
				.map(|p| p.id.as_str())
				.collect::<Vec<_>>(),
			["one", "three"],
			"anna's own run, in her own order"
		);
		assert_eq!(log.of("bob").plays, vec![Play {
			id: "two".into(),
			at: 1_700_000_001,
			heard_ms: 1000,
			ended: Ended::Skip,
		}]);
		assert!(log.of("mallory").is_empty(), "no plays of her own");
	}

	/// **The fold is order-independent and commutative** — the same set in
	/// any order, one `History`. Two plays with one counter (two parted
	/// boxes, one author) tie-break on the op id, so both survive and both
	/// boxes keep them in the same order.
	#[test]
	fn the_fold_is_a_function_of_the_set_alone() {
		let facts = vec![
			played("anna", 1, "one", Ended::Done),
			played("anna", 3, "three", Ended::Done),
			// The same ordinal, two boxes: one counter, two op ids.
			played("anna", 2, "two_a", Ended::Skip),
			played("anna", 2, "two_b", Ended::Skip),
			played("bob", 1, "bob_one", Ended::Stop),
		];
		let forward = Log::fold(&facts);
		let mut backward = facts.clone();
		backward.reverse();
		backward.push(facts[0].clone()); // a torn cargo re-offers one fact
		assert_eq!(forward, Log::fold(&backward));
		assert_eq!(
			forward.of("anna").len(),
			4,
			"a tie keeps both plays, in one order on both boxes"
		);
	}
}
