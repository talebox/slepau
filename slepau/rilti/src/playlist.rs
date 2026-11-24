//! **A playlist is a fact** (`docs/rilti.md` §1, slice 4).
//!
//! The second shape, and the interesting one: a play is append-only union by
//! construction, but a playlist is ordered shared mutable state, and two
//! hands may reorder it at once. v1 folds it **last-writer-wins by
//! `(counter, author, op_id)`**: exactly one change survives, whole, and the
//! loser's list re-renders to the winner. **No conflict copies** — a playlist
//! is a preference, not a document, and Q1's answer is that one hand wins.
//!
//! [`Change`] is the fact's body, one per change (create, rename, reorder,
//! delete — the verb is the difference between two bodies, never a second
//! shape). [`Playlists`] is the fold of a whole log: a pure function of the
//! fact *set*, so two replicas that hold the same facts fold the same lists in
//! the same order whatever order the cargo arrived in.
//!
//! **A delete is a fact, never an absence**: `deleted: true` is a tombstone
//! like every other change, and it wins or loses on the same key. A tombstone
//! that wins removes the list from the fold; a later reorder revives it.
//!
//! **The playlist's id is what the fold groups by**, exactly as `played`'s
//! `id` names the record. The `author` of the winning fact is whose hand wrote
//! it — the session that made the write — and rides the read shape beside the
//! version (`rev`, the winning counter) so the screen can say whose list it
//! is without a second ask.

use std::collections::BTreeMap;

use common::spine::{Fact, Fold};
use serde::{Deserialize, Serialize};

use crate::play::{Op, Stamped};

/// **The fact's body: one change to one playlist.**
///
/// `id` is the playlist's identity, minted by the app that made it; `name`
/// and `tracks` (kurji media ids, in the order a hand put them) are the
/// state; `at` is when the hand wrote the change, unix seconds.
///
/// The verb is not a field: a create carries a name and the tracks, a rename
/// carries the same tracks and another name, a reorder the same name and a
/// reordered list, and a delete carries `deleted: true`. One shape, one door.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Change {
	/// The playlist it is about — the fold's key.
	pub id: String,
	/// The list's name. Empty only on a tombstone.
	#[serde(default)]
	pub name: String,
	/// Kurji record ids, in the order the hand put them.
	#[serde(default)]
	pub tracks: Vec<String>,
	/// When the hand wrote it, unix seconds, as their clock said.
	pub at: u64,
	/// The tombstone: the list was deleted, and this fact says so rather than
	/// leaving a hole in the log.
	#[serde(default, skip_serializing_if = "is_false")]
	pub deleted: bool,
}

/// A create, rename or reorder never spells `deleted: false` on the wire.
fn is_false(flag: &bool) -> bool { !*flag }

/// **A playlist as a read answers it**: the winning change, whole, with the
/// version it won at and the hand that wrote it.
///
/// This is §1's `{name, tracks, rev}` plus the id the fold keys by, the
/// second it was written and the member whose hand it was — everything a tab
/// needs to draw one row and nothing it would have to ask again for.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Listed {
	pub id: String,
	pub name: String,
	pub tracks: Vec<String>,
	pub at: u64,
	/// The winning change's counter — §1's `rev`, the version the list is at.
	pub rev: u64,
	/// The member whose hand wrote the winning change.
	pub author: String,
	/// **The member whose hand made the list** — the author of its earliest
	/// change (`docs/ui/rilti.md` §4.4's *who made it*, audit row 16). `author`
	/// is the last hand on it, so one reorder by bob used to turn anna's list
	/// into `bob · 10 tracks`; this field stays anna's for the list's whole life.
	/// A fold of one change answers the same hand for both.
	pub creator: String,
}

/// **The whole playlist log, folded**: one list per id, newest first.
///
/// `Data`-shaped like [`crate::play::Log`], and folded from the same fact
/// set: a playlist fact is skipped by the play fold and a play by this one,
/// so one spine carries both shapes with no second log.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Playlists {
	/// The live lists — a winning tombstone leaves no row.
	pub lists: Vec<Listed>,
}

/// The last-writer-wins order, spelled once: the counter first (the author's
/// own ordinal), then the author (a counter two members both minted), then
/// the op id (a counter two boxes of one member both minted).
type Rev = (u64, String, String);

impl Playlists {
	/// The fold: every playlist fact, grouped by id, reduced to its greatest
	/// `(counter, author, op_id)`.
	///
	/// A re-delivered fact lands on the same key and changes nothing; a
	/// losing change leaves no copy. The answer is sorted newest first by
	/// `(rev, author, id)`, which is deterministic across replicas — the box
	/// and the app cannot draw the same fold in two orders.
	pub fn fold(facts: &[Fact<Stamped>]) -> Playlists {
		// id → (the winning fact's key, its change, its author)
		let mut winners: BTreeMap<&str, (Rev, &Change, &str)> = BTreeMap::new();
		// id → (its earliest change's `at`, that fact's key, its author) — the
		// hand that made the list, kept beside the winner rather than derived
		// from it (`Listed::creator`)
		let mut makers: BTreeMap<&str, (u64, Rev, &str)> = BTreeMap::new();
		for fact in facts {
			let Op::Playlist(change) = &fact.op.op else {
				continue;
			};
			let rev = (
				fact.op.counter,
				fact.author.clone(),
				<crate::spine::RiltiSchema as Fold>::op_id(&fact.op),
			);
			// the earliest `at` wins, its key the tie-break, so the answer is a
			// function of the fact set like everything else in the fold
			let made = (change.at, rev.clone(), fact.author.as_str());
			match makers.get(change.id.as_str()) {
				Some(best) if *best <= made => {},
				_ => {
					makers.insert(change.id.as_str(), made);
				},
			}
			match winners.get(change.id.as_str()) {
				// `>` not `>=`: a re-delivery of the winner is a no-op, and
				// two facts that tie on the whole key are one fact.
				Some((best, _, _)) if *best >= rev => {},
				_ => {
					winners.insert(change.id.as_str(), (rev, change, fact.author.as_str()));
				},
			}
		}
		let mut lists: Vec<Listed> = winners
			.into_iter()
			.filter(|(_, (_, change, _))| !change.deleted)
			.map(|(id, ((counter, _, _), change, author))| Listed {
				id: change.id.clone(),
				name: change.name.clone(),
				tracks: change.tracks.clone(),
				at: change.at,
				rev: counter,
				author: author.to_string(),
				creator: makers
					.get(id)
					.map_or_else(|| author.to_string(), |(_, _, who)| who.to_string()),
			})
			.collect();
		lists.sort_by(|a, b| {
			b.rev
				.cmp(&a.rev)
				.then_with(|| a.author.cmp(&b.author))
				.then_with(|| a.id.cmp(&b.id))
		});
		Playlists { lists }
	}
}

#[cfg(test)]
mod tests {
	use common::spine::Fact;

	use super::*;
	use crate::play::Stamped;

	fn change(
		author: &str,
		counter: u64,
		id: &str,
		name: &str,
		tracks: &[&str],
		at: u64,
	) -> Fact<Stamped> {
		Fact::new(
			author,
			Stamped::new(
				counter,
				Op::Playlist(Change {
					id: id.into(),
					name: name.into(),
					tracks: tracks.iter().map(|track| track.to_string()).collect(),
					at,
					deleted: false,
				}),
			),
		)
	}

	fn grave(author: &str, counter: u64, id: &str, at: u64) -> Fact<Stamped> {
		Fact::new(
			author,
			Stamped::new(
				counter,
				Op::Playlist(Change {
					id: id.into(),
					name: String::new(),
					tracks: Vec::new(),
					at,
					deleted: true,
				}),
			),
		)
	}

	fn rev(fact: &Fact<Stamped>) -> String {
		<crate::spine::RiltiSchema as Fold>::op_id(&fact.op)
	}

	fn tracks<'a>(lists: &'a Playlists, id: &str) -> Option<&'a [String]> {
		lists
			.lists
			.iter()
			.find(|list| list.id == id)
			.map(|list| list.tracks.as_slice())
	}

	/// **The cell this shape exists for.** Two parted boxes reorder the same
	/// playlist at the same counter, then meet. Both replicas — the facts
	/// applied in either order — fold to one list, and that list is exactly
	/// one of the two reorders: the one whose `op_id` is greatest. The
	/// loser's list is gone, not merged and not kept as a copy.
	#[test]
	fn two_concurrent_reorders_fold_to_one_winner_on_both_replicas() {
		let created = change("anna", 1, "anna/sunday", "Sunday", &["a", "b", "c"], 100);
		let left = change("anna", 2, "anna/sunday", "Sunday", &["b", "a", "c"], 200);
		let right = change("anna", 2, "anna/sunday", "Sunday", &["a", "c", "b"], 201);

		let forward = Playlists::fold(&[created.clone(), left.clone(), right.clone()]);
		let backward = Playlists::fold(&[right.clone(), left.clone(), created.clone()]);
		assert_eq!(
			forward, backward,
			"the same set folds one way on both boxes"
		);
		assert_eq!(forward.lists.len(), 1, "no conflict copies, one list");

		// The key's last term decides, and the test names it as the code does.
		let winner = if rev(&left) > rev(&right) {
			&["b", "a", "c"]
		} else {
			&["a", "c", "b"]
		};
		assert_eq!(
			tracks(&forward, "anna/sunday").unwrap(),
			winner,
			"the greater op id's order wins whole"
		);
	}

	/// When the counters differ, the counter decides and the op id never
	/// enters: a reorder made after seeing a peer's sorts after it.
	#[test]
	fn the_later_counter_wins_whole() {
		let facts = vec![
			change("anna", 1, "anna/sunday", "Sunday", &["a", "b"], 100),
			change("anna", 3, "anna/sunday", "Sunday", &["a"], 300),
			change("anna", 2, "anna/sunday", "Sunday", &["b", "a"], 200),
		];
		let mut reversed = facts.clone();
		reversed.reverse();
		let fold = Playlists::fold(&facts);
		assert_eq!(fold, Playlists::fold(&reversed));
		assert_eq!(
			tracks(&fold, "anna/sunday").unwrap(),
			["a"],
			"counter 3's list, never a blend of the three"
		);
	}

	/// A rename and a reorder made at the same moment: one whole change
	/// survives, name and tracks together — a list that took its name from
	/// one hand and its order from the other would be the conflict copy this
	/// design refuses.
	#[test]
	fn a_concurrent_rename_and_reorder_do_not_blend() {
		let facts = vec![
			change("anna", 1, "anna/sunday", "Sunday", &["a", "b"], 100),
			change("anna", 2, "anna/sunday", "Sunday", &["b", "a"], 200),
			change("anna", 2, "anna/sunday", "Sunday best", &["a", "b"], 201),
		];
		let fold = Playlists::fold(&facts);
		let only = &fold.lists[0];
		assert!(
			(only.name == "Sunday" && only.tracks == ["b", "a"])
				|| (only.name == "Sunday best" && only.tracks == ["a", "b"]),
			"one change, name and order from the same hand: {only:?}"
		);
	}

	/// **A delete is a tombstone, and the same key decides it.** A winning
	/// delete removes the row; a newer reorder revives the list whole.
	#[test]
	fn a_delete_wins_or_loses_but_never_leaves_a_half_list() {
		let created = change("anna", 1, "anna/sunday", "Sunday", &["a", "b"], 100);
		let deleted = grave("anna", 2, "anna/sunday", 200);
		assert!(
			Playlists::fold(&[created.clone(), deleted.clone()])
				.lists
				.is_empty(),
			"the tombstone wins, the list is gone"
		);

		let revived = change("anna", 3, "anna/sunday", "Sunday", &["b"], 300);
		let mut facts = vec![created, deleted, revived];
		let forward = Playlists::fold(&facts);
		facts.reverse();
		assert_eq!(forward, Playlists::fold(&facts));
		assert_eq!(
			tracks(&forward, "anna/sunday").unwrap(),
			["b"],
			"a newer reorder revives it; a tombstone is a change, not a wall"
		);
	}

	/// **Who made it survives the hand that last touched it** (audit row 16):
	/// the read shape carries the creator beside the winner's author — one
	/// reorder by bob does not turn anna's list into bob's.
	#[test]
	fn a_list_keeps_the_hand_that_made_it() {
		let created = change("anna", 1, "anna/sunday", "Sunday", &["a", "b"], 100);
		let added = change("bob", 2, "anna/sunday", "Sunday", &["a", "b", "c"], 200);
		let fold = Playlists::fold(&[created, added]);
		let only = &fold.lists[0];
		assert_eq!(only.author, "bob", "the winning change's hand is bob's");
		assert_eq!(only.creator, "anna", "…and the list is still anna's");
		// a list nobody but its maker has touched answers the same hand twice
		let made = change("anna", 1, "anna/one", "One", &["a"], 100);
		let fold = Playlists::fold(&[made]);
		assert_eq!(fold.lists[0].creator, fold.lists[0].author);
	}

	/// The read order is the fold's own: newest version first, whichever
	/// order the facts arrived in, with the id breaking a tie.
	#[test]
	fn the_lists_answer_newest_first() {
		let facts = vec![
			change("anna", 1, "anna/old", "Old", &["a"], 100),
			change("bob", 3, "bob/new", "New", &["b"], 300),
			change("anna", 2, "anna/mid", "Mid", &["c"], 200),
		];
		let fold = Playlists::fold(&facts);
		assert_eq!(
			fold
				.lists
				.iter()
				.map(|list| list.name.as_str())
				.collect::<Vec<_>>(),
			["New", "Mid", "Old"]
		);
		let mut reversed = facts;
		reversed.reverse();
		assert_eq!(fold, Playlists::fold(&reversed));
	}

	/// The op is one tagged shape on the wire, exactly like `played`: the
	/// counter beside the body, the body flattened, `deleted` defaulting so a
	/// create never carries it.
	#[test]
	fn the_playlist_op_is_one_tagged_shape() {
		let stamped = Stamped::new(
			7,
			Op::Playlist(Change {
				id: "anna/sunday".into(),
				name: "Sunday".into(),
				tracks: vec!["a".into(), "b".into()],
				at: 1_700_000_000,
				deleted: false,
			}),
		);
		let value = serde_json::to_value(&stamped).unwrap();
		assert_eq!(value["counter"], 7);
		assert_eq!(value["op"], "playlist");
		assert_eq!(value["id"], "anna/sunday");
		assert_eq!(value["tracks"][1], "b");
		assert_eq!(value.get("deleted"), None, "a create carries no tombstone");
		let back: Stamped = serde_json::from_value(value).unwrap();
		assert_eq!(back, stamped);
	}
}
