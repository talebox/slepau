//! **The slice's own cell** (`docs/rilti.md`, slice 2): two spines, plays
//! pushed in both orders, one `History` — and a play made on one box visible
//! on another.
//!
//! Two in-process spines, one scratch file each, no sockets: the same shape
//! `slepau/zarci/src/store/fold.rs` and `slepau/progra/src/db/fold.rs` hold
//! their merge rules with, and the one `docs/family_services.md`'s checklist
//! asks for. The carriage is the union verb's own arithmetic — `held`,
//! `cargo`, `union_facts` — in-process, because the tree's it-harness puts two
//! *real* boxes behind a join ceremony (`slepau/talebox/tests/it/join_ceremony.rs`)
//! and no cell here needs a socket to prove the fold.

use common::{spine::Fact, test_env::TmpDir};
use rilti::{
	play::{Ended, Op, Stamped},
	playlist::Change,
	spine,
};

/// One box's spine in its own scratch folder.
fn boxed(test: &str) -> (TmpDir, std::sync::Arc<spine::Spine>) {
	let dir = TmpDir::new("rilti_fold", test);
	let spine = spine::boot_at(&dir.join("rilti.spine.redb"));
	(dir, spine)
}

fn played(
	author: &str,
	counter: u64,
	id: &str,
	at: u64,
	heard_ms: u64,
	ended: Ended,
) -> Fact<Stamped> {
	Fact::new(
		author,
		Stamped::new(counter, Op::Played {
			id: id.into(),
			at,
			heard_ms,
			ended,
		}),
	)
}

fn listed(author: &str, counter: u64, tracks: &[&str], at: u64) -> Fact<Stamped> {
	Fact::new(
		author,
		Stamped::new(
			counter,
			Op::Playlist(Change {
				id: "anna/sunday".into(),
				name: "Sunday".into(),
				tracks: tracks.iter().map(|track| track.to_string()).collect(),
				at,
				deleted: false,
			}),
		),
	)
}

/// **Two spines, plays pushed in both orders, one `History`.**
///
/// The fold is a function of the fact *set*: forward, reversed, and with one
/// fact re-delivered (a torn cargo), both boxes hold one history — one order
/// within each author's run, keyed by the author's own counter, and one
/// member's plays never in another's read.
#[test]
fn two_spines_and_plays_in_both_orders_fold_to_one_history() {
	let (_dir_a, a) = boxed("a");
	let (_dir_b, b) = boxed("b");

	let facts = vec![
		played("anna", 1, "one", 1_700_000_000, 213_000, Ended::Done),
		played("bob", 1, "bob_one", 1_700_000_050, 20_000, Ended::Skip),
		played("anna", 2, "two", 1_700_000_300, 3_000, Ended::Skip),
		// Two parted boxes minted anna's third ordinal: both facts survive,
		// and both boxes keep them in the same order (`op_id` tie-breaks).
		played("anna", 3, "three_a", 1_700_000_600, 200_000, Ended::Done),
		played("anna", 3, "three_b", 1_700_000_700, 0, Ended::Stop),
	];

	assert_eq!(a.union_facts(&facts).unwrap().0, 5);
	let mut reverse = facts.clone();
	reverse.reverse();
	reverse.push(facts[0].clone()); // a torn cargo re-offers one fact
	assert_eq!(b.union_facts(&reverse).unwrap().0, 5);

	assert_eq!(
		a.fold(),
		b.fold(),
		"the same set of plays, one history on both boxes"
	);
	let anna = a.fold().of("anna");
	assert_eq!(
		anna
			.plays
			.iter()
			.map(|p| p.id.as_str())
			.take(2)
			.collect::<Vec<_>>(),
		["one", "two"],
		"anna's own run, in her own order"
	);
	assert_eq!(
		anna.plays.len(),
		4,
		"a counter two boxes both minted keeps both plays, in one order"
	);
	let mut tied: Vec<&str> = anna.plays[2..].iter().map(|p| p.id.as_str()).collect();
	tied.sort();
	assert_eq!(
		tied,
		["three_a", "three_b"],
		"both plays the tie holds survive, in one deterministic order"
	);
	assert_eq!(
		a.fold()
			.of("bob")
			.plays
			.iter()
			.map(|p| p.id.as_str())
			.collect::<Vec<_>>(),
		["bob_one"],
		"and bob's plays are bob's"
	);
}

/// **A play made on one box is visible on another.** One box commits the
/// play; the other is offered what the first holds, wants it, and lands the
/// cargo — the union verb's own three calls — and folds the same history.
#[test]
fn a_play_made_on_one_box_is_visible_on_the_other() {
	let (_dir_a, a) = boxed("carry_a");
	let (_dir_b, b) = boxed("carry_b");

	let play = played("anna", 1, "babab_dabab", 1_700_000_000, 20_000, Ended::Skip);
	assert_eq!(a.union_facts(&[play]).unwrap().0, 1);
	assert!(
		b.fold().of("anna").plays.is_empty(),
		"nothing travelled yet"
	);

	// The offer and the cargo, as the node's door carries them.
	let want = a.held();
	assert_eq!(want.len(), 1, "one play, one fact to want");
	let cargo = a.cargo(&want);
	assert_eq!(b.union_facts(&cargo).unwrap().0, 1, "it lands");

	assert_eq!(
		b.fold().of("anna"),
		a.fold().of("anna"),
		"the play is the same listening on both boxes"
	);
	assert_eq!(
		b.fold().of("anna").plays,
		vec![rilti::play::Play {
			id: "babab_dabab".into(),
			at: 1_700_000_000,
			heard_ms: 20_000,
			ended: Ended::Skip,
		}],
		"with the position the hand left it at"
	);
}

/// **Two spines, two concurrent reorders, one playlist.** Anna's box and her
/// partner's both reorder the same list at the same counter while parted,
/// then the family's union verb carries each box's facts to the other. Both
/// boxes fold one list, in the same order, and the loser's reorder is gone —
/// not merged, not kept as a second list (Q1: LWW, no conflict copies).
#[test]
fn two_spines_and_two_reorders_fold_to_one_playlist() {
	let (_dir_a, a) = boxed("lists_a");
	let (_dir_b, b) = boxed("lists_b");

	let created = listed("anna", 1, &["a", "b", "c"], 100);
	// Two parted boxes, one author, the same next counter — the op id is the
	// only thing that can decide.
	let left = listed("anna", 2, &["b", "a", "c"], 200);
	let right = listed("anna", 2, &["a", "c", "b"], 201);

	a.union_facts(&[created.clone(), left]).unwrap();
	b.union_facts(&[created, right]).unwrap();

	// The union verb's own three calls, each way: the offer, the cargo, the
	// landing — so each box applies the other's fact last.
	let from_a = a.cargo(&a.held());
	let from_b = b.cargo(&b.held());
	assert_eq!(b.union_facts(&from_a).unwrap().0, 1, "a's reorder lands");
	assert_eq!(a.union_facts(&from_b).unwrap().0, 1, "b's reorder lands");

	assert_eq!(a.fold(), b.fold(), "one fold on both boxes");
	let lists = a.fold().playlists.lists;
	assert_eq!(lists.len(), 1, "one list — the loser's copy is gone");
	assert_eq!(lists[0].tracks.len(), 3, "a whole reorder, never a blend");
	assert!(
		lists[0].tracks == ["b", "a", "c"] || lists[0].tracks == ["a", "c", "b"],
		"exactly one hand's order: {:?}",
		lists[0].tracks
	);
}
