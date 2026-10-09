//! Floor A, kurji's engine cell: records are facts, and the fold is their
//! authority (`docs/replication.md`, "The engine"; `docs/family_services.md`,
//! kurji's records half).
//!
//! This module is kurji's landing spot. The shared scaffolding is
//! [`super`]'s (`Box_`, `mesh`, `doc_of`, `converged`); a cell here should
//! prove the *service* fold — two in-process boxes, one `media` dataset,
//! the union verb's arithmetic (offer → want → cargo → land, no socket),
//! and the state read back out of the spines through kurji's own fold. The
//! bytes plane stays out — this is the records half's boundary
//! (`docs/family_services.md`) — so the boxes open with real pools and
//! nothing is ever sealed into them.
//!
//! What the cell pins, in that doc's words: records minted for the same b3
//! on both boxes fold to one row; concurrent patches pick the same winner;
//! re-materializing is idempotent.

use ::kurji::db::{
	Media, MediaId,
	def::DBData,
	meta::FileMeta,
	oplog::Op,
	spine::{Spine, Stamped, materialize},
};
use serde_json::Value;

use super::*;

/// One birth fact: the record whole, under its author's own counter, with
/// the id the door derives from the bytes' blake3 (`DB::id_for_hash`: the
/// quint, on a box that holds no record for them yet) — the same id on
/// both boxes.
fn born(author: &str, counter: u64, bytes: &[u8], name: &str) -> Fact<Stamped> {
	let meta = FileMeta::from(&bytes.to_vec());
	let id: MediaId = meta.b3().expect("a file has a blake3").quint();
	Fact::new(
		author,
		Stamped::new(counter, Op::MediaAdd {
			media: Box::new(Media {
				id,
				name: name.into(),
				meta,
				..Default::default()
			}),
			owner: author.into(),
		}),
	)
}

/// One rename fact — the four fields it doesn't name stated as absent.
fn renamed(author: &str, counter: u64, id: MediaId, name: &str) -> Fact<Stamped> {
	Fact::new(
		author,
		Stamped::new(counter, Op::MediaPatch {
			id,
			name: Some(name.into()),
			shared: None,
			taken: None,
			pool: None,
		}),
	)
}

/// The two spines' state as one comparable value — the savefile shape, so
/// `==` is row-for-row.
fn rows(spine: &Spine) -> Value { serde_json::to_value(spine.export().unwrap()).unwrap() }

/// **The kurji cell — records are facts, and the fold is the authority.**
/// Two in-process boxes, one `media` dataset, two real spines on disk. Both
/// boxes mint a record for the same bytes, so both derive the same id; the
/// pair unions both ways and materializes what each whole log folds to. The
/// assertions are the records half as `docs/family_services.md` states it:
///
/// - the same bytes derive one id, so both boxes fold **one record, not
///   two**, each with both owners — and the name is the fold's own pick,
///   identical on both boxes and in either delivery order;
/// - a patch is a field write: the newest `(counter, author, op_id)` wins
///   on both boxes, wherever it was written;
/// - a re-union lands nothing new, and re-materializing the same fold moves
///   nothing.
#[tokio::test(start_paused = true)]
async fn two_boxes_mint_one_record_and_the_fold_agrees() {
	let (mut a, mut b) = (Box_::new("kurji_a"), Box_::new("kurji_b"));
	// The default dataset policy: `write = member`, so both boxes may fold
	// a fact either one writes.
	let signed = doc_of(&a, &b, 1, None);
	b.open(&signed);
	a.open(&signed);
	let dataset = "media";

	let sa: Spine = Spine::open(&a.dir.join("kurji.spine.redb")).unwrap();
	let sb: Spine = Spine::open(&b.dir.join("kurji.spine.redb")).unwrap();
	sa.import(&DBData::default()).unwrap();
	sb.import(&DBData::default()).unwrap();

	// Each box uploads the same bytes under its own name: one blake3, one
	// derived id, two facts.
	let bytes = b"a lake, at dusk";
	let meta = FileMeta::from(&bytes.to_vec());
	let b3 = meta.b3().expect("a file has a blake3");
	let id: MediaId = b3.quint();
	sa.apply_facts(&[born("anna", 1, bytes, "anna's name")])
		.unwrap();
	sb.apply_facts(&[born("bob", 1, bytes, "bob's name")])
		.unwrap();
	assert_eq!(union(&sa, &sb, dataset), 1, "the second birth crosses");
	assert_eq!(union(&sb, &sa, dataset), 1, "and the first crosses back");

	// The union is both ways, so both logs hold the set; each box
	// materializes what its own log folds to.
	materialize(&sa, &sa.fold()).unwrap();
	materialize(&sb, &sb.fold()).unwrap();
	let (ra, rb) = (rows(&sa), rows(&sb));
	assert_eq!(
		ra, rb,
		"one fold, two boxes — arrival order chose nothing: {ra} vs {rb}"
	);

	// One record for the bytes, not two. (The walk's newest existence fact
	// is bob's: the counters tie at 1 and the fold breaks the tie by
	// author, "bob" > "anna".)
	let records: Vec<&Value> = ra["media"]
		.as_array()
		.expect("records")
		.iter()
		.filter(|m| m["id"] == id.to_quint())
		.collect();
	assert_eq!(records.len(), 1, "one record for one blake3: {ra}");
	assert_eq!(
		records[0]["name"], "bob's name",
		"the newest birth's name: {ra}"
	);
	for owner in ["anna", "bob"] {
		assert!(
			ra["by_owner"][owner]
				.as_array()
				.is_some_and(|ids| ids.contains(&Value::String(id.to_quint()))),
			"{owner} owns the one record: {ra}"
		);
	}

	// A patch on each box — anna's first, bob's later under a higher
	// counter — and the fold picks the newest write whichever order the two
	// facts meet in.
	sa.apply_facts(&[renamed("anna", 2, id, "anna's later")])
		.unwrap();
	sb.apply_facts(&[renamed("bob", 3, id, "bob's pick")])
		.unwrap();
	assert_eq!(union(&sa, &sb, dataset), 1, "anna's patch crosses");
	assert_eq!(union(&sb, &sa, dataset), 1, "bob's crosses back");
	materialize(&sa, &sa.fold()).unwrap();
	materialize(&sb, &sb.fold()).unwrap();
	let (ra, rb) = (rows(&sa), rows(&sb));
	assert_eq!(ra, rb, "the field race folds the same on both boxes");
	assert_eq!(
		ra["media"][0]["name"], "bob's pick",
		"the higher counter named it, wherever it was written"
	);

	// Idempotence: a re-delivery lands nothing, and materializing the same
	// fold again moves nothing.
	let before = sa.oplog_end();
	assert_eq!(union(&sa, &sb, dataset), 0, "a re-delivery is a no-op");
	assert_eq!(sa.oplog_end(), before, "and appends nothing");
	materialize(&sa, &sa.fold()).unwrap();
	assert_eq!(rows(&sa), ra, "re-materializing changes nothing");
}
