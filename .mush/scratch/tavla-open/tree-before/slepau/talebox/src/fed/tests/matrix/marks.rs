//! Floor A, the marks gate: a checkpoint drops an author's facts only down
//! to what every live peer's own seal already covers
//! (`docs/replication.md`, "Author marks, not high-waters";
//! `docs/persistence.md`, "Checkpoints, deltas, trim", C3).
//!
//! The same story the common unit tells (`spine::tests::marks_gate_the_trim`),
//! but the floor is read off **real `Heads`**: two in-process boxes, B's
//! seal accepted into A's pool, and the trim cut through the seal lane's own
//! [`Sealer`] — mark the fold, seal the head, prove the floor, cut the
//! checkpoint, drop only what is proven.
//!
//! The model spine is [`Tally`], the base-capable schema: the cell proves
//! the gate, and a gate that cannot fold its own base would have to keep
//! every fact (an incapable schema's cost is pinned in the common unit).

use std::sync::Arc;

use common::{
	spine::{
		Fact, Spine,
		seal::Sealer,
		tally::{Tally, TallyData, TallyOp},
	},
	utils::get_secs,
};
use pool::head::{Applied, Marks};

use super::*;

/// One fact for the model tally, named by [`Tally::op_id`].
fn tally(author: &str, key: &str, by: i64) -> Fact<TallyOp> {
	Fact::new(author, TallyOp::Add {
		key: key.into(),
		by,
	})
}

fn held(fact: &Fact<TallyOp>) -> Held {
	Held::new(fact.author.clone(), Tally::op_id(&fact.op))
}

/// **Marks gate the trim.** A holds three of anna's facts and one of john's;
/// B holds only anna's first and seals exactly that. A's floor from B's head
/// is `{anna: 1, john: silent}`, so a checkpoint drops anna #1 and keeps
/// anna #2/#3 and john's; A's marks still name all four, so the next seal
/// cannot rewind what its high-water has seen. A key with no believable
/// head withholds everything, and no peers at all (`None`) leaves the
/// checkpoint gate alone.
#[tokio::test(start_paused = true)]
async fn marks_gate_the_trim() {
	let (mut a, mut b) = (Box_::new("marks_a"), Box_::new("marks_b"));
	// A member-writable dataset, so B's own seal is a head A may believe.
	let signed = {
		let seats = vec![
			Seat {
				box_: &a,
				household: "north",
				addr: Some("http://north.marks.test"),
				root: true,
			},
			Seat {
				box_: &b,
				household: "south",
				addr: None,
				root: false,
			},
		];
		let mut doc: Doc = mesh(&seats, 1).parse().unwrap();
		doc.datasets.insert("notes".into(), DatasetEntry {
			write: Some(Write::Member),
			..Default::default()
		});
		SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap()
	};
	b.open(&signed);
	a.open(&signed);

	let sa = Arc::new(Spine::<Tally>::open(&a.dir.join("notes.spine.redb")).unwrap());
	let sb = Arc::new(Spine::<Tally>::open(&b.dir.join("notes.spine.redb")).unwrap());
	sa.import(&TallyData::default()).unwrap();
	sb.import(&TallyData::default()).unwrap();
	let anna1 = tally("anna", "one", 1);
	let anna2 = tally("anna", "two", 2);
	let anna3 = tally("anna", "three", 3);
	let john = tally("john", "john's", 4);
	sa.apply_facts(&[anna1.clone(), anna2.clone(), anna3.clone(), john.clone()])
		.unwrap();
	sb.apply_facts(std::slice::from_ref(&anna1)).unwrap();

	// B seals what it holds; A takes the head and believes it.
	let b_head = b.head_saying("notes", 1, Applied::default().with_marks(sb.marks()));
	a.node
		.as_ref()
		.unwrap()
		.heads
		.accept(&b_head)
		.expect("B's seal lands on A");

	// The live floor: anna is covered to B's mark, john is silent, so no
	// trim may touch him.
	let live = a
		.node
		.as_ref()
		.unwrap()
		.heads
		.live_marks("notes", &[b.node_pk])
		.unwrap();
	assert!(live.complete, "B's head is believable");
	assert_eq!(live.floor.get("anna"), 1);
	assert_eq!(live.floor.get("john"), 0, "silence is not a claim");

	// The seal lane's own cut, with that floor: the base it installs is
	// what makes the drop safe.
	let mut sealer = Sealer::new(sa.clone());
	sealer.set_floor(Some(live.floor.clone()));
	let cp = sealer.checkpoint(get_secs()).expect("a checkpoint");
	assert_eq!(
		sa.held(),
		vec![held(&anna2), held(&anna3), held(&john)],
		"anna #1 went; anna #2/#3 and john's stayed"
	);

	// The dropped count is remembered, so the seal that follows names the
	// whole run and A's high-water cannot call it a rewind.
	let marks = sa.marks();
	assert_eq!(marks.get("anna"), 3);
	assert_eq!(marks.get("john"), 1);
	a.node
		.as_ref()
		.unwrap()
		.heads
		.accept(&a.head_saying("notes", cp.seq, Applied::default().with_marks(marks)))
		.expect("A's seal carries the whole run");
	assert_eq!(
		a.node
			.as_ref()
			.unwrap()
			.heads
			.high_water("notes")
			.unwrap()
			.marks
			.get("anna"),
		3,
		"the seal is the ack: the dropped run landed as one mark"
	);

	// A key with no believable head proves nothing: `complete` is false and
	// an empty floor withholds every author.
	let missing = a
		.node
		.as_ref()
		.unwrap()
		.heads
		.live_marks("notes", &[b.node_pk, [0u8; 32]])
		.unwrap();
	assert!(!missing.complete);
	let trimmed = sa.oplog_trim_marks(cp.seq, Some(&Marks::default()));
	assert_eq!(trimmed.dropped, 0, "an unprovable floor drops nothing");
	assert_eq!(trimmed.withheld, vec![
		("anna".to_string(), 3),
		("john".to_string(), 1)
	]);

	// No peers at all: the checkpoint gate alone applies, and what the base
	// covers goes.
	let trimmed = sa.oplog_trim_marks(cp.seq, None);
	assert_eq!(trimmed.dropped, 3);
	assert!(trimmed.withheld.is_empty());
	assert!(sa.held().is_empty());
	assert_eq!(
		sa.marks().get("anna"),
		3,
		"the marks ledger survives the log"
	);
	// …and the fold is still the whole tally, base and all.
	assert_eq!(
		sa.fold().counts.values().sum::<i64>(),
		10,
		"base + tail is the fold of every fact"
	);
}
