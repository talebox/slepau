//! The queue, as assertions: what a device promises about its own
//! writes, and what it promises about the ones it is only carrying.

use super::*;
// `Landing` explicitly, because the glob above brings in `union`'s: two
// different answers to "what happened to this write" — one is what a plan
// forecasts, one is what the owner said — and the day they share a name in
// one file is the day a test asserts the wrong one.
use crate::{
	demote::{CanonView, Landing},
	test_env::TmpDir,
};

/// A directory of our own under the OS temp dir, emptied first so a
/// panicking run doesn't poison the next one, and taken away again when
/// the test passes.
fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("client_journal", test) }

fn ops(journal: &Journal) -> Vec<&str> { journal.iter().map(|e| e.op.as_str()).collect() }

/// The file this device's own writes are in, for the handful of
/// assertions that are about bytes on a disk rather than about a queue.
fn mine(dir: &Path) -> PathBuf { dir.join(MINE) }

#[test]
fn fifo_across_resources() {
	let dir = tmp_dir("fifo");
	let mut j = Journal::open(dir.join("j")).unwrap();
	let a = j.push("chunks/a/value", "1", Some("h1")).unwrap();
	let b = j.push("chunks/b/value", "2", None).unwrap();
	let c = j.push("chunks/c/value", "3", Some("h3")).unwrap();
	assert_eq!(
		ops(&j),
		[a.as_str(), b.as_str(), c.as_str()],
		"queue order, oldest first"
	);
	assert_eq!(j.next_unsent().unwrap().op, a);
	j.mark_sent(&a);
	assert_eq!(j.next_unsent().unwrap().op, b, "sent entries are skipped");
	j.reset_sent();
	assert_eq!(
		j.next_unsent().unwrap().op,
		a,
		"a drop makes everything eligible"
	);
}

#[test]
fn edits_to_a_resource_coalesce() {
	let dir = tmp_dir("coalesce");
	let mut j = Journal::open(dir.join("j")).unwrap();
	let a = j
		.push_at("chunks/a/value", "1", Some("base_1"), 100)
		.unwrap();
	let other = j
		.push_at("chunks/b/value", "x", Some("base_b"), 101)
		.unwrap();
	let second = j
		.push_at("chunks/a/value", "2", Some("base_2"), 102)
		.unwrap();
	let third = j
		.push_at("chunks/a/value", "3", Some("base_3"), 103)
		.unwrap();
	assert_eq!(second, a, "the op nobody has seen is kept");
	assert_eq!(third, a);
	assert_eq!(j.pending_count(), 2, "three edits, one net write");
	assert_eq!(ops(&j), [a.as_str(), other.as_str()], "position preserved");
	let e = j.iter().next().unwrap();
	assert_eq!(e.value, "3", "newest value: the net effect");
	assert_eq!(
		e.base.as_deref(),
		Some("base_1"),
		"oldest base: one conflict copy"
	);
	assert_eq!(e.queued_at, 100, "queue position is the original's");
}

#[test]
fn creates_coalesce_into_one_create() {
	let dir = tmp_dir("create");
	let mut j = Journal::open(dir.join("j")).unwrap();
	// A create, then edits to the same brand new id. `base` is what
	// the *later* edits were made against, and must not stick.
	let op = j.push("chunks/new/value", "draft", None).unwrap();
	assert_eq!(
		j.push("chunks/new/value", "draft 2", Some("h1")).unwrap(),
		op
	);
	assert_eq!(j.push("chunks/new/value", "final", Some("h2")).unwrap(), op);
	assert_eq!(j.pending_count(), 1);
	let e = j.iter().next().unwrap();
	assert_eq!(e.value, "final");
	assert_eq!(e.base, None, "a create stays a create");
	// And it survives a restart as one create
	drop(j);
	let j = Journal::open(dir.join("j")).unwrap();
	assert_eq!(j.iter().next().unwrap().base, None);
	assert_eq!(j.iter().next().unwrap().value, "final");
}

#[test]
fn a_sent_entry_is_never_mutated() {
	let dir = tmp_dir("sent");
	let mut j = Journal::open(dir.join("j")).unwrap();
	let first = j.push("chunks/a/value", "1", Some("h1")).unwrap();
	j.mark_sent(&first);
	let second = j.push("chunks/a/value", "2", Some("h2")).unwrap();
	assert_ne!(second, first, "in flight: a new op, not a mutation");
	assert_eq!(j.pending_count(), 2, "one in flight + one accumulating");
	let e: Vec<_> = j.iter().collect();
	assert_eq!(
		(e[0].op.as_str(), e[0].value.as_str()),
		(first.as_str(), "1")
	);
	assert_eq!(
		(e[1].op.as_str(), e[1].value.as_str()),
		(second.as_str(), "2")
	);
	// The accumulating one still coalesces
	assert_eq!(j.push("chunks/a/value", "3", Some("h3")).unwrap(), second);
	assert_eq!(j.pending_count(), 2);
	assert_eq!(j.iter().last().unwrap().value, "3");
}

#[test]
fn an_outcome_without_a_sequence_clears() {
	// A node that doesn't seal has nothing to promise, so an ack is the
	// end of the entry — exactly what every outcome used to do
	let dir = tmp_dir("ack");
	let path = dir.join("j");
	for outcome in [
		Outcome::Applied,
		Outcome::Created,
		Outcome::Conflict,
		Outcome::Duplicate,
	] {
		let mut j = Journal::open(&path).unwrap();
		let op = j.push("chunks/a/value", "1", None).unwrap();
		j.mark_sent(&op);
		assert_eq!(
			j.ack(&op, outcome, None).unwrap(),
			Acked::Cleared,
			"{outcome:?} clears"
		);
		assert!(j.is_empty(), "{outcome:?} leaves nothing pending");
		assert_eq!(j.awaiting_count(), 0, "and nothing awaiting durable");
		assert!(!j.is_sent(&op));
		assert_eq!(
			j.ack(&op, outcome, None).unwrap(),
			Acked::Unknown,
			"a duplicate ack isn't ours"
		);
		assert_eq!(j.ack("babab_babab", outcome, None).unwrap(), Acked::Unknown);
		// Cleared for good, across a restart
		drop(j);
		assert!(Journal::open(&path).unwrap().is_empty());
	}
}

#[test]
fn an_acked_write_waits_for_the_seal_that_covers_it() {
	let dir = tmp_dir("durable");
	let path = dir.join("j");
	let mut j = Journal::open(&path).unwrap();
	let a = j.push("chunks/a/value", "1", None).unwrap();
	let b = j.push("chunks/b/value", "2", None).unwrap();
	j.mark_sent(&a);
	j.mark_sent(&b);

	assert_eq!(
		j.ack(&a, Outcome::Created, Some(4)).unwrap(),
		Acked::Awaiting(4)
	);
	assert_eq!(
		j.ack(&b, Outcome::Applied, Some(5)).unwrap(),
		Acked::Awaiting(5)
	);
	// The grey check still fills at ack: the queue is empty, the tail is
	// where the honesty lives
	assert!(j.is_empty() && j.pending_count() == 0);
	assert!(j.pending_resources().is_empty());
	assert_eq!(j.awaiting_count(), 2);
	assert_eq!(j.awaiting_seq(), Some(5));

	// A seal that doesn't reach them changes nothing
	assert_eq!(j.sealed(3).unwrap(), 0);
	assert_eq!(j.awaiting_count(), 2);
	// One that reaches the first retires exactly it
	assert_eq!(j.sealed(4).unwrap(), 1);
	assert_eq!(
		j.awaiting().map(|e| e.op.clone()).collect::<Vec<_>>(),
		vec![b.clone()]
	);
	assert_eq!(j.sealed(9).unwrap(), 1, "a later seal covers the rest");
	assert_eq!(j.awaiting_count(), 0);

	// Drained empty means an empty file, tail included
	assert_eq!(fs::metadata(mine(&path)).unwrap().len(), 0);
	drop(j);
	let j = Journal::open(&path).unwrap();
	assert!(j.is_empty() && j.awaiting_count() == 0);
}

#[test]
fn the_tail_redrains_as_duplicate_after_a_kill() {
	let dir = tmp_dir("redrain");
	let path = dir.join("j");
	let value = {
		let mut j = Journal::open(&path).unwrap();
		let op = j.push("chunks/a/value", "# On the train\n", None).unwrap();
		j.mark_sent(&op);
		j.ack(&op, Outcome::Created, Some(7)).unwrap();
		// Nothing to re-drain: this process watched the owner ack it
		assert!(j.next_redrain().is_none());
		let value = j.awaiting().next().unwrap().value.clone();
		value
	};

	// kill -9 is just a drop with no goodbyes. The write landed, but
	// this process never learned whether the seal did.
	let mut j = Journal::open(&path).unwrap();
	assert!(
		j.is_empty(),
		"nothing pending: it was acked before the kill"
	);
	assert_eq!(j.awaiting_count(), 1, "the tail survived");
	let entry = j.next_redrain().cloned().expect("a tail to re-drain");
	assert_eq!(entry.value, value, "whole enough to send again");
	assert_eq!(entry.resource, "chunks/a/value");

	// Re-drained: the owner's op-id dedupe answers `duplicate`, carrying
	// the sequence it recorded the first time. Harmless — nothing
	// applies twice and nothing leaves the queue, because it already had.
	j.mark_sent(&entry.op);
	assert!(j.next_redrain().is_none(), "one at a time");
	let acked = j.ack(&entry.op, Outcome::Duplicate, Some(7)).unwrap();
	assert_eq!(acked, Acked::StillAwaiting(7));
	assert!(!acked.left_the_queue(), "the app hears nothing new");
	assert!(j.next_redrain().is_none(), "answered, so not again");
	assert!(j.is_empty() && j.awaiting_count() == 1);

	// And the seal it was waiting for clears it
	assert_eq!(j.sealed(7).unwrap(), 1);
	assert_eq!(j.awaiting_count(), 0);
	drop(j);
	let j = Journal::open(&path).unwrap();
	assert!(j.is_empty() && j.awaiting_count() == 0, "cleared for good");
}

#[test]
fn a_node_that_stops_sealing_doesnt_strand_the_tail() {
	let dir = tmp_dir("unsealed");
	let path = dir.join("j");
	let mut j = Journal::open(&path).unwrap();
	let op = j.push("chunks/a/value", "1", None).unwrap();
	j.ack(&op, Outcome::Created, Some(2)).unwrap();
	drop(j);

	// The re-drain comes back from a node with no pool any more: there
	// will never be a seal to wait for, so stop waiting
	let mut j = Journal::open(&path).unwrap();
	let entry = j.next_redrain().cloned().unwrap();
	assert_eq!(
		j.ack(&entry.op, Outcome::Duplicate, None).unwrap(),
		Acked::Cleared
	);
	assert_eq!(j.awaiting_count(), 0);
}

#[test]
fn the_tail_is_bounded() {
	let dir = tmp_dir("bounded");
	let path = dir.join("j");
	let mut j = Journal::open(&path).unwrap();
	// A node whose seal loop has died: acks keep coming, seals never do
	for i in 0..(AWAITING_MAX + 50) {
		let op = j.push(&format!("chunks/{i}/value"), "v", None).unwrap();
		j.ack(&op, Outcome::Created, Some(1)).unwrap();
	}
	assert_eq!(j.awaiting_count(), AWAITING_MAX);
	assert!(j.is_empty(), "and the queue never grew at all");
	let size = fs::metadata(mine(&path)).unwrap().len();
	assert!(
		size < 64 * 1024,
		"the file stays near the live set, got {size}"
	);
}

#[test]
fn the_tail_stays_bounded_across_a_reopen_and_what_was_let_go_never_goes_again() {
	let dir = tmp_dir("bounded_reopen");
	let path = dir.join("j");
	let ops: Vec<String> = {
		let mut j = Journal::open(&path).unwrap();
		// The same dead seal loop as `the_tail_is_bounded`, but not by enough
		// for compaction to have tidied the file: every trimmed op's `Put`
		// and `Durable` are still on disk when the process dies
		(0..(AWAITING_MAX + 50))
			.map(|i| {
				let op = j.push(&format!("chunks/{i}/value"), "v", None).unwrap();
				j.mark_sent(&op);
				j.ack(&op, Outcome::Created, Some(1)).unwrap();
				op
			})
			.collect()
	};
	let kept: Vec<&str> = ops[50..].iter().map(String::as_str).collect();

	// kill -9, and the morning after
	let mut j = Journal::open(&path).unwrap();
	assert_eq!(
		j.awaiting_count(),
		AWAITING_MAX,
		"the cap holds across a restart"
	);
	assert_eq!(
		j.awaiting().map(|e| e.op.as_str()).collect::<Vec<_>>(),
		kept,
		"and what it kept is the newest"
	);
	// The re-drain hands out exactly what was kept, and never what was let
	// go: those landed, and nobody is waiting on them any more
	let mut redrained = Vec::new();
	while let Some(entry) = j.next_redrain().cloned() {
		j.mark_sent(&entry.op);
		redrained.push(entry.op);
	}
	assert_eq!(redrained, kept);
}

#[test]
fn survives_a_kill_mid_queue() {
	let dir = tmp_dir("crash");
	let path = dir.join("j");
	let (before, acked) = {
		let mut j = Journal::open(&path).unwrap();
		j.push("chunks/a/value", "1", Some("h1")).unwrap();
		j.push("chunks/b/value", "2", None).unwrap();
		let acked = j.push("chunks/c/value", "3", Some("h3")).unwrap();
		j.push("chunks/a/value", "1 edited", Some("h9")).unwrap();
		j.mark_sent(&acked);
		j.ack(&acked, Outcome::Applied, None).unwrap();
		(j.iter().cloned().collect::<Vec<_>>(), acked)
	};
	// kill -9 is just a drop with no goodbyes
	let j = Journal::open(&path).unwrap();
	assert_eq!(
		j.iter().cloned().collect::<Vec<_>>(),
		before,
		"nothing lost"
	);
	assert_eq!(
		j.pending_count(),
		2,
		"nothing doubled: the coalesced pair is one"
	);
	assert!(j.iter().all(|e| e.op != acked), "an acked op stays gone");
	drop(j);

	// Now a torn final record, as a kill mid-append leaves behind
	let mut file = OpenOptions::new().append(true).open(mine(&path)).unwrap();
	file
		.write_all(b"{\"Put\":{\"op\":\"lusab_babad\",\"resource\":\"chunks/z/v")
		.unwrap();
	file.sync_data().unwrap();
	drop(file);
	let j = Journal::open(&path).unwrap();
	assert_eq!(
		j.iter().cloned().collect::<Vec<_>>(),
		before,
		"torn tail dropped"
	);
	assert!(!j.is_pending("chunks/z/value"));
}

#[test]
fn compaction_bounds_the_file() {
	let dir = tmp_dir("compact");
	let path = dir.join("j");
	let mut j = Journal::open(&path).unwrap();
	// A long drain: push/ack cycles, plus a resource being edited over
	// and over (each coalescing push appends a record too).
	for i in 0..200 {
		let op = j
			.push(&format!("chunks/{i}/value"), "v", Some("h"))
			.unwrap();
		j.mark_sent(&op);
		j.push("chunks/hot/value", &format!("v{i}"), Some("h"))
			.unwrap();
		j.ack(&op, Outcome::Applied, None).unwrap();
	}
	let size = fs::metadata(mine(&path)).unwrap().len();
	assert!(
		size < 4096,
		"file stays near the live set, got {size} bytes"
	);
	assert_eq!(j.pending_count(), 1);

	// Drained empty means an empty file
	let hot = j.iter().next().unwrap().op.clone();
	j.ack(&hot, Outcome::Conflict, None).unwrap();
	assert_eq!(
		fs::metadata(mine(&path)).unwrap().len(),
		0,
		"empty journal, empty file"
	);

	// And a reopen after all that still gives the right queue
	let a = j.push("chunks/a/value", "1", Some("h1")).unwrap();
	let b = j.push("chunks/b/value", "2", None).unwrap();
	let expect = j.iter().cloned().collect::<Vec<_>>();
	drop(j);
	let j = Journal::open(&path).unwrap();
	assert_eq!(j.iter().cloned().collect::<Vec<_>>(), expect);
	assert_eq!(ops(&j), [a.as_str(), b.as_str()]);
}

#[test]
fn pending_state_for_the_ui() {
	let dir = tmp_dir("pending");
	// A fresh path in a directory that doesn't exist yet
	let path = dir.join("nested/deeper/j.jsonl");
	let mut j = Journal::open(&path).unwrap();
	assert!(j.is_empty() && j.pending_count() == 0);
	assert!(j.pending_resources().is_empty());
	j.push("chunks/a/value", "1", Some("h1")).unwrap();
	let b = j.push("chunks/b/value", "2", None).unwrap();
	j.push("chunks/a/value", "1 again", Some("h1")).unwrap();
	assert_eq!(j.pending_count(), 2);
	assert!(j.is_pending("chunks/a/value") && j.is_pending("chunks/b/value"));
	assert!(!j.is_pending("chunks/c/value"));
	assert_eq!(
		j.pending_resources(),
		vec!["chunks/a/value".to_string(), "chunks/b/value".to_string()],
		"deduped, in queue order"
	);
	j.ack(&b, Outcome::Duplicate, None).unwrap();
	assert_eq!(j.pending_resources(), vec!["chunks/a/value".to_string()]);
}

// ── signed entries (D1) ───────────────────────────────────────────

fn device() -> Arc<DeviceKey> { Arc::new(DeviceKey::mint()) }

#[test]
fn a_signed_entry_says_who_wrote_it_after_a_restart() {
	let dir = tmp_dir("signed");
	let path = dir.join("j");
	let key = device();
	{
		let mut j = Journal::open(&path).unwrap().signed_by(key.clone());
		assert_eq!(j.device(), Some(key.public()));
		j.push("chunks/a/value", "# Packing list\n", None).unwrap();
		j.push("chunks/b/value", "# Firewood\n", Some("h1"))
			.unwrap();
	}
	// The proof is on disk, not in the process that made it: a phone that
	// reboots at the campsite still has writes anyone can attribute
	let j = Journal::open(&path).unwrap();
	for entry in j.iter() {
		assert_eq!(entry.signed_by(), Some(key.public()));
	}
}

#[test]
fn a_fold_re_signs_what_it_folded() {
	let dir = tmp_dir("signed_fold");
	let key = device();
	let mut j = Journal::open(dir.join("j")).unwrap().signed_by(key.clone());
	j.push("chunks/a/value", "v1", Some("h1")).unwrap();
	j.push("chunks/a/value", "v2", Some("h1")).unwrap();
	let entry = j.iter().next().unwrap();
	assert_eq!(entry.value, "v2");
	assert_eq!(
		entry.signed_by(),
		Some(key.public()),
		"forty edits are one write, and the one write is signed"
	);
}

#[test]
fn a_journal_with_no_key_writes_exactly_what_it_always_did() {
	let dir = tmp_dir("unsigned");
	let mut j = Journal::open(dir.join("j")).unwrap();
	j.push("chunks/a/value", "1", None).unwrap();
	let entry = j.iter().next().unwrap();
	assert_eq!(j.device(), None);
	assert_eq!(
		(entry.device.as_deref(), entry.sig.as_deref()),
		(None, None)
	);
	assert_eq!(entry.signed_by(), None);
}

#[test]
fn an_entry_signature_lives_on_its_own_plane() {
	let key = DeviceKey::mint();
	let payload = Entry {
		op: "lusab_babad".into(),
		resource: "chunks/a/value".into(),
		value: "1".into(),
		..Default::default()
	}
	.signing_payload(key.public());
	assert!(payload.starts_with(ENTRY_DOMAIN));
	// A device key is not a node key, and these bytes must never verify as
	// anything a node signs — the domain string is what makes that true by
	// construction rather than by everyone remembering.
	for other in [
		&b"talebox-head-v1"[..],
		b"talebox-doc-v1",
		b"talebox-release-v1",
		b"talebox-wire-v1",
		b"talebox-blob-v1",
	] {
		assert!(!payload.starts_with(other));
	}
}

#[test]
fn two_different_writes_can_never_share_a_payload() {
	// The length prefixes are the reason: without them "ab"+"c" and
	// "a"+"bc" are the same bytes, and one signature covers two writes.
	let key = DeviceKey::mint();
	let of = |resource: &str, value: &str| {
		Entry {
			op: "lusab_babad".into(),
			resource: resource.into(),
			value: value.into(),
			..Default::default()
		}
		.signing_payload(key.public())
	};
	assert_ne!(of("chunks/ab/value", "c"), of("chunks/a/value", "bc"));

	// And a create is not an edit against nothing
	let create = Entry {
		op: "lusab_babad".into(),
		base: None,
		..Default::default()
	};
	let edit = Entry {
		base: Some(String::new()),
		..create.clone()
	};
	assert_ne!(
		create.signing_payload(key.public()),
		edit.signing_payload(key.public())
	);
}

#[test]
fn a_carried_entry_keeps_its_authors_proof_and_never_gains_ours() {
	let dir = tmp_dir("carried");
	let anna = DeviceKey::mint();
	let mut entry = Entry {
		op: "lusab_babad".into(),
		resource: "chunks/a/value".into(),
		value: "# Firewood\n".into(),
		base: None,
		queued_at: 1_700_000_000,
		..Default::default()
	};
	entry.sign(&anna);

	// The Pi has a key of its own, and it is nobody's alibi
	let mut j = Journal::open(dir.join("j")).unwrap().signed_by(device());
	assert!(j.push_op(&entry).unwrap());
	assert_eq!(j.iter().next().unwrap().signed_by(), Some(anna.public()));

	// A forged proof is stored as no proof at all, never as a proof
	let mut forged = entry.clone();
	forged.op = "babab_babab".into();
	forged.value = "# Firewood, and take the car\n".into();
	assert!(j.push_op(&forged).unwrap());
	let stored = j.iter().find(|e| e.op == "babab_babab").unwrap();
	assert_eq!(stored.signed_by(), None);
	assert_eq!(stored.device, None, "an unproven claim isn't kept either");
	assert_eq!(stored.value, "# Firewood, and take the car\n");
}
// ── writes held for other people ────────────────────────────────────

/// One camper's write, arriving at a stage the way it arrives off a
/// socket: whose it is, the id its author minted, and no proof.
fn wrote(journal: &mut Journal, user: &str, op: &str, id: &str, value: &str) {
	journal
		.accept_write(
			user,
			op,
			&format!("chunks/{id}/value"),
			value,
			None,
			None,
			None,
			None,
		)
		.unwrap();
}

#[test]
fn a_staged_write_survives_a_reboot_at_the_campsite() {
	let dir = tmp_dir("reboot");
	{
		let mut journal = Journal::open(&*dir).unwrap();
		wrote(
			&mut journal,
			"john",
			"babab",
			"babab-babab",
			"# Packing list\n",
		);
		wrote(&mut journal, "nina", "dabab", "dabab-dabab", "# Firewood\n");
	}
	// The power bank dies. Nobody calls a recovery path, because opening
	// the directory *is* the recovery path.
	let journal = Journal::open(&*dir).unwrap();
	assert_eq!(journal.users(), vec!["john", "nina"]);
	assert_eq!(journal.carried_count(), 2);
	assert!(journal.carries("john", "chunks/babab-babab/value"));
	assert!(!journal.carries("john", "chunks/dabab-dabab/value"));
	assert_eq!(journal.tail("john")[0].value, "# Packing list\n");
}

#[test]
fn one_journal_per_camper() {
	let dir = tmp_dir("campers");
	let mut journal = Journal::open(&*dir).unwrap();
	wrote(&mut journal, "john", "babab", "babab-babab", "hi");
	wrote(&mut journal, "nina", "dabab", "dabab-dabab", "hi");
	assert!(dir.join("john.journal").is_file());
	assert!(dir.join("nina.journal").is_file());
	assert_eq!(
		journal.carried("john"),
		vec!["chunks/babab-babab/value".to_string()],
		"a camper's tail is theirs; a replay under someone else's name would \
		 be one camper's notes landing as another's"
	);
}

#[test]
fn a_name_that_cannot_be_a_file_is_an_error_not_a_normalization() {
	let dir = tmp_dir("names");
	let mut journal = Journal::open(&*dir).unwrap();
	for bad in ["../root", "a/b", "John", ""] {
		assert!(
			journal
				.accept_write(bad, "babab", "chunks/x/value", "hi", None, None, None, None)
				.is_err(),
			"'{bad}' silently becoming another user's journal is one camper's \
			 notes replaying as another's"
		);
	}
}

#[test]
fn forty_edits_to_one_note_are_one_write_home() {
	let dir = tmp_dir("coalesce");
	let mut journal = Journal::open(&*dir).unwrap();
	for i in 0..40 {
		wrote(
			&mut journal,
			"john",
			&format!("op{i:03}"),
			"babab-babab",
			&format!("v{i}"),
		);
	}
	let plan = journal.plan("john", &CanonView::new());
	assert_eq!(
		plan.len(),
		1,
		"at most one conflict copy per resource per reunion"
	);
	let Replay::FastForward(run) = &plan[0] else {
		panic!("canon never moved, so it fast-forwards: {plan:?}");
	};
	assert_eq!(run.op.value, "v39", "the net effect rides home");
	assert_eq!(run.op.op, "op000", "under the id a retry will dedupe on");
	assert_eq!(
		run.covers.len(),
		40,
		"and it accounts for every one of them"
	);
}

#[test]
fn a_note_home_moved_lands_beside_it_never_on_it() {
	let dir = tmp_dir("conflict");
	let mut journal = Journal::open(&*dir).unwrap();
	journal
		.accept_write(
			"john",
			"babab",
			"chunks/babab-babab/value",
			"ours",
			Some("v0"),
			None,
			None,
			None,
		)
		.unwrap();
	let canon = CanonView::new().holds("chunks/babab-babab/value", "v1", Some("kilim"));
	let plan = journal.plan("john", &canon);
	let Replay::ConflictCopy {
		landing, because, ..
	} = &plan[0]
	else {
		panic!("home moved: {plan:?}");
	};
	assert_eq!(*landing, Landing::Fork);
	assert_eq!(because.writer.as_deref(), Some("kilim"));
	assert!(
		because.to_string().contains("v1"),
		"a conflict copy a human can't account for is a mystery file: {because}"
	);
}

/// **CLIENT-1.** A `Fresh` landing re-homes the entry that is *already in
/// the log* — `drain` plans from the log and pushes back into it under
/// the same op id, so a `push_op` that kept the old resource would ship an
/// edit to a note the owner doesn't hold: refused as `NotFound`, queued
/// forever, and `renamed` reporting a rename that never happened.
#[test]
fn a_note_the_owner_never_heard_of_is_re_homed_in_the_log_it_drains_from() {
	let dir = tmp_dir("fresh_rehome");
	let mut journal = Journal::open(&*dir).unwrap();
	// John's edit to a note the owner deleted (or never replicated), held at
	// the campsite exactly as it arrived: an edit, with a base
	journal
		.accept_write(
			"john",
			"babab",
			"chunks/babab_dabab/value",
			"my work",
			Some("h_old"),
			None,
			None,
			None,
		)
		.unwrap();

	let done = journal.drain("john", &CanonView::new()).unwrap();
	assert_eq!(done.conflict_copies, 1);
	let [(was, now)] = done.renamed.as_slice() else {
		panic!("one rename: {:?}", done.renamed);
	};
	assert_eq!(was, "chunks/babab_dabab/value");
	assert_ne!(now, was);

	// The queue entry — the thing that will ride the wire — is the copy
	let tail = journal.tail("john");
	assert_eq!(tail.len(), 1, "one write, not the old one and the copy");
	let e = &tail[0];
	assert_eq!(
		&e.resource, now,
		"a rename `renamed` reports has to have happened in the queue"
	);
	assert_eq!(
		e.base, None,
		"a create: nothing at the owner to claim it edited"
	);
	assert_eq!(e.op, "babab", "under the tail's op id, so a retry dedupes");
	// And the value moves with it (`docs/notes.md` §Identity): a copy
	// re-homed under a fresh id that went on claiming the old one is a write
	// the owner refuses, every time it is sent.
	let id = now.split('/').nth(1).expect("an id to land under");
	assert_eq!(e.value, format!("my work\n\nid: {id}\n"));
	assert!(journal.carries("john", now));
	assert!(!journal.carries("john", was));

	// Run again before the owner answers — a tick, a dropped WAN — and the
	// entry is a create the owner never heard of: it fast-forwards, and
	// nothing is minted twice
	let again = journal.drain("john", &CanonView::new()).unwrap();
	assert_eq!((again.fast_forwards, again.conflict_copies), (1, 0));
	assert!(again.renamed.is_empty(), "minted once");
	assert_eq!(&journal.tail("john")[0].resource, now);

	// The re-home is on disk, not just in this process
	drop(journal);
	let mut journal = Journal::open(&*dir).unwrap();
	assert_eq!(&journal.tail("john")[0].resource, now);

	// The owner took it; the next drain clears it
	let last = journal
		.drain("john", &CanonView::new().took("babab"))
		.unwrap();
	assert_eq!(last.duplicates, 1);
	assert!(journal.is_empty());
}

/// The other `Fresh` arm, on the same path: a create whose id the owner
/// has since taken.
#[test]
fn a_create_whose_id_the_owner_took_is_re_homed_in_the_log_too() {
	let dir = tmp_dir("fresh_rehome_taken");
	let mut journal = Journal::open(&*dir).unwrap();
	wrote(&mut journal, "john", "babab", "babab_dabab", "mine");
	let canon = CanonView::new().holds("chunks/babab_dabab/value", "theirs", Some("ridif"));

	let done = journal.drain("john", &canon).unwrap();
	let (was, now) = &done.renamed[0];
	let e = &journal.tail("john")[0];
	assert_eq!((&e.resource, &e.base, e.op.as_str()), (now, &None, "babab"));
	assert!(!journal.carries("john", was));

	let again = journal.drain("john", &canon).unwrap();
	assert_eq!((again.fast_forwards, again.conflict_copies), (1, 0));
	assert!(again.renamed.is_empty(), "minted once");
	assert_eq!(journal.carried_count(), 1);
}

/// **CLIENT-8.** A run's drafts leave the queue when its head drains. The
/// head carries the net effect under the first op's id and base; the ops
/// under it are the same author's keystrokes, already folded — sent too,
/// each lands with a stale base and mints a conflict copy per draft.
#[test]
fn a_runs_drafts_leave_the_queue_when_its_head_drains() {
	let dir = tmp_dir("covers");
	let mut journal = Journal::open(&*dir).unwrap();
	// Forty successive edits to one note, as a phone drained them to the
	// campsite: each against the version the one before it made
	let kept = "chunks/babab_dabab/value";
	for i in 0..40 {
		journal
			.accept_write(
				"john",
				&format!("op{i:02}"),
				kept,
				&format!("v{i}"),
				Some(&format!("h{i}")),
				None,
				None,
				None,
			)
			.unwrap();
	}
	// And three to a note the owner moved past meanwhile
	let moved = "chunks/lusab_babad/value";
	for i in 0..3 {
		journal
			.accept_write(
				"john",
				&format!("mv{i}"),
				moved,
				&format!("m{i}"),
				Some(&format!("k{i}")),
				None,
				None,
				None,
			)
			.unwrap();
	}
	let canon =
		CanonView::new()
			.holds(kept, "h0", None)
			.holds(moved, "k_theirs", Some("ridif"));

	let done = journal.drain("john", &canon).unwrap();
	assert_eq!((done.fast_forwards, done.conflict_copies), (1, 1));
	assert_eq!(done.queued, ["op00", "mv0"]);

	// One write home per note, not forty-three
	let tail = journal.tail("john");
	let heads: Vec<(&str, &str, Option<&str>)> = tail
		.iter()
		.map(|e| (e.op.as_str(), e.value.as_str(), e.base.as_deref()))
		.collect();
	assert_eq!(
		heads,
		[("op00", "v39", Some("h0")), ("mv0", "m2", Some("k0"))],
		"the head carries the net effect; the drafts under it are folded, \
		 not queued behind it"
	);

	// Only the heads ship
	let cargo = journal.cargo(&journal.held());
	let shipped: Vec<&str> = cargo.iter().map(|c| c.entry.op.as_str()).collect();
	assert_eq!(shipped, ["op00", "mv0"]);

	// And the disk agrees
	drop(journal);
	let journal = Journal::open(&*dir).unwrap();
	assert_eq!(journal.carried_count(), 2);
	assert_eq!(
		journal
			.tail("john")
			.iter()
			.map(|e| e.op.clone())
			.collect::<Vec<_>>(),
		["op00", "mv0"]
	);
}

/// **The named test.** The stage's journal drains as `duplicate` on
/// re-drain, and the queue converges instead of replaying forever.
#[test]
fn the_journal_drains_as_duplicate_on_re_drain() {
	// The tail test above this file calls its own directory "redrain" too —
	// one process, one tmp dir name, or two parallel tests stomp each other.
	let dir = tmp_dir("drain_again");
	let mut journal = Journal::open(&*dir).unwrap();
	wrote(
		&mut journal,
		"john",
		"babab",
		"babab-babab",
		"# Packing list\n",
	);
	wrote(&mut journal, "john", "dabab", "dabab-dabab", "# Firewood\n");

	// The drive home: two writes, neither of which home has seen.
	let first = journal.drain("john", &CanonView::new()).unwrap();
	assert_eq!(first.fast_forwards, 2);
	assert_eq!(first.duplicates, 0);
	assert_eq!(
		journal.carried_count(),
		2,
		"still queued until home answers"
	);

	// The reunion is interrupted — a dropped WAN, a reboot, a retry — and
	// runs again. Home's op-id dedupe has both ops now.
	let canon = CanonView::new().took("babab").took("dabab");
	let again = journal.drain("john", &canon).unwrap();
	assert_eq!(
		again.duplicates, 2,
		"doing anything at all here is how an interrupted reunion turns into \
		 two copies of one note"
	);
	assert_eq!(again.fast_forwards, 0);
	assert_eq!(again.conflict_copies, 0);
	assert!(
		journal.is_empty(),
		"an entry the drain keeps re-planning as a duplicate is a queue that \
		 never empties"
	);

	// And the emptiness is on disk, not just in this process.
	let reopened = Journal::open(&*dir).unwrap();
	assert!(reopened.is_empty());
}

#[test]
fn a_drained_write_leaves_when_home_acks_it() {
	let dir = tmp_dir("ack");
	let mut journal = Journal::open(&*dir).unwrap();
	wrote(&mut journal, "john", "babab", "babab-babab", "hi");
	journal.drain("john", &CanonView::new()).unwrap();
	journal
		.ack_for("john", "babab", Outcome::Applied, None)
		.unwrap();
	assert!(journal.is_empty());
	assert!(!journal.carries("john", "chunks/babab-babab/value"));
}

/// A stage holds the camper's proof verbatim and signs nothing as itself.
#[test]
fn a_staged_write_keeps_the_phones_proof_across_a_reboot() {
	let dir = tmp_dir("proof");
	let phone = DeviceKey::mint();
	let mut entry = Entry {
		op: "lusab_babad".into(),
		resource: "chunks/babab-babab/value".into(),
		value: "# Packing list\n".into(),
		base: None,
		queued_at: 1_700_000_000,
		..Default::default()
	};
	entry.sign(&phone);
	{
		let mut journal = Journal::open(&*dir).unwrap();
		journal.accept("john", &entry).unwrap();
	}

	// The power bank dies, and what comes back off the disk is still john's
	// phone's word — not the Pi's. A stage that re-signed what it relayed
	// would be inventing provenance for a write it never made, and the owner
	// would have no way to tell the two apart.
	let journal = Journal::open(&*dir).unwrap();
	let held = &journal.tail("john")[0];
	assert_eq!(held.signed_by(), Some(phone.public()));
	assert_eq!(
		held.queued_at, 1_700_000_000,
		"the signature covers the author's clock, so stamping ours here would \
		 make the proof stop verifying"
	);
}

// ── the union verb ──────────────────────────────────────────────────
//
// `crate::union` pins the verb's arithmetic; these pin *this journal's*
// end of it — the half that reads and writes a disk, and the half that
// decides what a camper still owns after the owner has spoken.

// `Landed`, because `crate::demote::Landing` is already `Landing` up
// there. Two different answers to "what happened to this write" — one is
// what a plan forecasts, one is what the owner said — and the day they
// share a name in one file is the day a test asserts the wrong one.
use crate::union::{Landing as Landed, Offer, Took, wanted};

#[test]
fn the_offer_is_every_campers_queue_in_the_order_it_will_ship() {
	let dir = tmp_dir("offer");
	let mut journal = Journal::open(&*dir).unwrap();
	wrote(
		&mut journal,
		"john",
		"babab",
		"babab-babab",
		"# Packing list\n",
	);
	wrote(&mut journal, "john", "dabab", "dabab-dabab", "# Firewood\n");
	wrote(&mut journal, "nina", "gutuk", "gutuk-gutuk", "# Tides\n");

	assert_eq!(journal.held(), vec![
		Held::new("john", "babab"),
		Held::new("john", "dabab"),
		Held::new("nina", "gutuk"),
	]);
}

#[test]
fn a_cargo_ships_in_the_queues_order_and_never_in_the_askers() {
	let dir = tmp_dir("cargo");
	let mut journal = Journal::open(&*dir).unwrap();
	wrote(&mut journal, "john", "babab", "babab-babab", "first");
	wrote(&mut journal, "john", "dabab", "babab-babab", "second");

	// The owner asks for them backwards. Queue order *is* the run — the
	// second write is based on the value the first produced — so a cargo
	// assembled in the order somebody asked would arrive inside out.
	let cargo = journal.cargo(&[Held::new("john", "dabab"), Held::new("john", "babab")]);
	assert_eq!(
		cargo
			.iter()
			.map(|c| c.entry.op.as_str())
			.collect::<Vec<_>>(),
		vec!["babab", "dabab"]
	);
	assert!(cargo.iter().all(|c| c.user == "john"));

	// And an op nobody asked for stays home.
	assert!(
		journal.cargo(&[Held::new("nina", "babab")]).is_empty(),
		"one camper's op id is not another's"
	);
}

/// **The round trip, end to end.** What the owner already had clears with
/// nothing crossing; what it lacked rides over and lands.
#[test]
fn a_union_empties_the_queue_and_the_free_half_costs_no_entries() {
	let dir = tmp_dir("union");
	let mut journal = Journal::open(&*dir).unwrap();
	wrote(
		&mut journal,
		"john",
		"babab",
		"babab-babab",
		"# Packing list\n",
	);
	wrote(&mut journal, "nina", "gutuk", "gutuk-gutuk", "# Tides\n");

	// John came home through another door last week, so the owner's dedupe
	// ring already holds his op.
	let offer = Offer {
		dataset: "home/chunk".into(),
		held: journal.held(),
	};
	let want = wanted(&offer, |held| held.op == "babab");
	assert_eq!(want.known, vec![Held::new("john", "babab")]);
	assert_eq!(want.want, vec![Held::new("nina", "gutuk")]);

	// The free half: one proquint crossed, and a camper's queue is shorter.
	assert_eq!(journal.land(&duplicates(&want.known)).unwrap(), 1);
	assert!(!journal.carries("john", "chunks/babab-babab/value"));

	// The other half: the entry itself rides, and the owner's answer clears
	// it — without the author's socket, which is the whole point.
	let cargo = journal.cargo(&want.want);
	assert_eq!(cargo.len(), 1);
	let landed = Landed::landed(
		&Held::new("nina", "gutuk"),
		Took::new(Outcome::Applied, None),
	);
	assert_eq!(journal.land(&[landed]).unwrap(), 1);
	assert!(journal.is_empty());

	// On disk, not just in this process: the power bank may die next.
	assert!(Journal::open(&*dir).unwrap().is_empty());
}

#[test]
fn a_write_the_owner_refused_is_still_the_campers_write() {
	let dir = tmp_dir("refused");
	let mut journal = Journal::open(&*dir).unwrap();
	wrote(
		&mut journal,
		"john",
		"babab",
		"babab-babab",
		"# Packing list\n",
	);

	let refused = Landed::refused(&Held::new("john", "babab"), "not a chunk id");
	assert_eq!(journal.land(&[refused]).unwrap(), 0);
	assert_eq!(
		journal.carried_count(),
		1,
		"dropping somebody's note on the strength of one error string is the \
		 silent loss promise 2 refuses \u{2014} and on disk it would look exactly \
		 like having delivered it"
	);
	assert!(journal.carries("john", "chunks/babab-babab/value"));
}

#[test]
fn a_write_acked_under_a_sequence_waits_for_the_seal_that_covers_it() {
	let dir = tmp_dir("sealed");
	let mut journal = Journal::open(&*dir).unwrap();
	wrote(&mut journal, "john", "babab", "babab-babab", "hi");

	// The owner's sequence rides the landing unchanged, so a relayed write
	// keeps the same durable-ack story a write off a socket has.
	let landed = Landed::landed(
		&Held::new("john", "babab"),
		Took::new(Outcome::Created, Some(9)),
	);
	assert_eq!(journal.land(&[landed]).unwrap(), 1);
	assert!(journal.is_empty(), "the queue is what a grey check reads");
}

// ── what a head says (D3) ─────────────────────────────────────────

/// **The ack with no round trip in it.** John drove home and drained his
/// own write there; the campsite's copy of it clears off the owner's next
/// head, with the two boxes never speaking about it.
#[test]
fn a_head_clears_what_the_owner_already_applied() {
	let dir = tmp_dir("landed");
	let mut journal = Journal::open(&*dir).unwrap();
	wrote(
		&mut journal,
		"john",
		"babab",
		"babab-babab",
		"# Packing list\n",
	);
	wrote(&mut journal, "nina", "gutuk", "gutuk-gutuk", "# Tides\n");

	// What the owner's head names: john's op, and a stranger's the pen also
	// applied for somebody who never staged anything here.
	let applied = [Held::new("john", "babab"), Held::new("anna", "lusab")];
	assert_eq!(journal.landed(&applied).unwrap(), 1);
	assert!(!journal.carries("john", "chunks/babab-babab/value"));
	assert_eq!(
		journal.carried_count(),
		1,
		"nina's write is not news yet, and a head that didn't mention it says \
		 nothing about it"
	);
	assert_eq!(
		journal.users(),
		vec!["john", "nina"],
		"a head names what the pen applied for the whole family; opening a \
		 journal file for every one of them is how a stage grows a queue \
		 nobody ever wrote to"
	);

	// On disk, not just in this process: the power bank may die next.
	assert_eq!(Journal::open(&*dir).unwrap().carried_count(), 1);
}

/// **A head is also the seal.** An entry acked under a sequence leaves the
/// queue and waits; until D3 the only thing that could ever say "sealed"
/// was the author's own socket to the owner, which a stage does not have.
#[test]
fn a_head_retires_the_tail_the_stage_had_no_other_way_to_empty() {
	let dir = tmp_dir("head_sealed");
	let mut journal = Journal::open(&*dir).unwrap();
	wrote(&mut journal, "john", "babab", "babab-babab", "hi");
	wrote(&mut journal, "nina", "gutuk", "gutuk-gutuk", "tides");
	for (user, op, seq) in [("john", "babab", 9), ("nina", "gutuk", 11)] {
		journal
			.land(&[Landed::landed(
				&Held::new(user, op),
				Took::new(Outcome::Applied, Some(seq)),
			)])
			.unwrap();
	}
	assert!(journal.is_empty(), "the queue is what a grey check reads");

	// The owner's heads, arriving as they do — the one before it covers
	// nothing, the one that covers it retires it, and saying so twice is free.
	// Every camper's tail, not the first one's: a seal is a fact about the
	// dataset, and the journals under this directory are all one dataset's.
	assert_eq!(journal.sealed(8).unwrap(), 0);
	assert_eq!(journal.sealed(9).unwrap(), 1);
	assert_eq!(journal.sealed(9).unwrap(), 0);
	assert_eq!(journal.sealed(12).unwrap(), 1);
}

// ── who may be handed somebody else's write ─────────────────────────
//
// The offer above answers the pen, which is entitled to the whole queue.
// These answer a *phone*, which is entitled to its owner's writes and to
// whatever the pen says its owner may read — `held_for`/`cargo_for`, the
// filter the mesh's second edge hangs on
// (`docs/talebox_implementation.md`, "What this spends").
//
// Pure closures, no database: the predicate is the pen's answer
// (`common::node::Intake::readable`, `chunk::relay`'s `DB::get_chunk`),
// and this crate must be able to pin the *rule* without owning any of it.

/// Anna's private note and john's packing list, at the same campsite.
fn campers(journal: &mut Journal) {
	wrote(journal, "anna", "gutuk", "gutuk-gutuk", "# Therapy\n");
	wrote(journal, "john", "babab", "babab-babab", "# Packing list\n");
}

/// What `chunk` answers for a resource this asker has no rights to — and
/// what it answers for a create, whose chunk does not exist yet.
fn nothing(_resource: &str) -> bool { false }

/// **The line the whole feature is about.** John offers to carry, and what
/// he is offered is his own writing.
#[test]
fn annas_private_note_never_rides_johns_pocket() {
	let dir = tmp_dir("private");
	let mut journal = Journal::open(&*dir).unwrap();
	campers(&mut journal);

	let offer = journal.held_for("john", nothing);
	assert_eq!(offer, vec![Held::new("john", "babab")]);

	// And byte for byte the offer he would have got if anna had never
	// written at all — not a shortened list with a hole in it, which would
	// still say "somebody else wrote something here".
	let alone = tmp_dir("private_alone");
	let mut only_john = Journal::open(&*alone).unwrap();
	wrote(
		&mut only_john,
		"john",
		"babab",
		"babab-babab",
		"# Packing list\n",
	);
	assert_eq!(offer, only_john.held_for("john", nothing));
	assert_eq!(
		journal.cargo_for("john", &offer, nothing),
		only_john.cargo_for("john", &offer, nothing),
		"the cargo too \u{2014} the filter is on the entry, where the plaintext is"
	);

	// The pen's own path is untouched: an owner collecting writes it is
	// about to apply still gets every camper's queue.
	assert_eq!(journal.held().len(), 2);
}

/// Not its name, not its op id, not a count of it. A leak does not have to
/// be a value to be a leak.
#[test]
fn nothing_of_annas_note_appears_in_what_john_is_offered() {
	let dir = tmp_dir("private_trace");
	let mut journal = Journal::open(&*dir).unwrap();
	campers(&mut journal);

	let offer = journal.held_for("john", nothing);
	let cargo = journal.cargo_for("john", &journal.held(), nothing);
	let said = format!("{offer:?}{cargo:?}");
	for secret in ["gutuk", "anna", "Therapy"] {
		assert!(
			!said.contains(secret),
			"'{secret}' reached john's pocket: {said}"
		);
	}
}

/// The pen says john may read it, so it rides — value and all. Read rights
/// are the whole of the question; nothing else about the entry changes.
#[test]
fn a_note_anna_shared_is_offered_to_john() {
	let dir = tmp_dir("shared");
	let mut journal = Journal::open(&*dir).unwrap();
	campers(&mut journal);
	wrote(&mut journal, "anna", "lusab", "lusab-babad", "# Firewood\n");

	let shared = |resource: &str| resource == "chunks/lusab-babad/value";
	let offer = journal.held_for("john", shared);
	assert_eq!(offer, vec![
		Held::new("anna", "lusab"),
		Held::new("john", "babab"),
	]);

	let cargo = journal.cargo_for("john", &offer, shared);
	assert_eq!(cargo.len(), 2);
	assert_eq!(cargo[0].user, "anna", "whose write it is rides beside it");
	assert_eq!(cargo[0].entry.value, "# Firewood\n");
	assert_eq!(
		cargo[0].entry,
		journal.tail("anna")[1],
		"the entry a phone carries is the entry the author queued, unedited"
	);
}

/// **The sharp edge.** A create names a resource nothing holds yet, so a
/// predicate built out of a real read says `false` about it — correctly.
/// The own-entries clause is what keeps a camper's new note carryable, and
/// it is not an accident.
#[test]
fn a_camper_is_offered_their_own_including_a_create_nothing_holds_yet() {
	let dir = tmp_dir("create");
	let mut journal = Journal::open(&*dir).unwrap();
	campers(&mut journal);

	assert_eq!(
		journal.tail("anna")[0].base,
		None,
		"a create: there is nothing to have rights over, and `nothing` says so"
	);
	let offer = journal.held_for("anna", nothing);
	assert_eq!(offer, vec![Held::new("anna", "gutuk")]);
	assert_eq!(
		journal.cargo_for("anna", &offer, nothing)[0].entry.value,
		"# Therapy\n",
		"anna's own phone carries anna's own new note, or the first write to \
		 every note is the one write that can never leave the campsite"
	);
}

/// A pen with no answer at all — `Intake::readable`'s default — still
/// delivers. It costs relay, never delivery.
#[test]
fn a_predicate_that_refuses_everything_offers_a_camper_exactly_their_own() {
	let dir = tmp_dir("refuse_all");
	let mut journal = Journal::open(&*dir).unwrap();
	campers(&mut journal);
	wrote(
		&mut journal,
		"john",
		"dabab",
		"babab-babab",
		"# Packing list\ntent",
	);

	assert_eq!(journal.held_for("anna", nothing), vec![Held::new(
		"anna", "gutuk"
	)]);
	assert_eq!(journal.held_for("john", nothing), vec![
		Held::new("john", "babab"),
		Held::new("john", "dabab"),
	]);
	assert_eq!(
		journal.held_for("nina", nothing),
		vec![],
		"and a camper who wrote nothing carries nothing, rather than everything"
	);
}

/// The want list is the asker's sentence, so the cargo asks the rule again
/// rather than trusting the offer it handed out.
#[test]
fn a_want_list_cannot_ask_past_the_filter() {
	let dir = tmp_dir("want_past");
	let mut journal = Journal::open(&*dir).unwrap();
	campers(&mut journal);

	// John's phone asks for an op it was never offered. It knows the id
	// because it made one up; op ids are 32 bits.
	let want = [Held::new("anna", "gutuk")];
	assert!(journal.cargo_for("john", &want, nothing).is_empty());
	assert_eq!(
		journal.cargo(&want).len(),
		1,
		"and it is the filter refusing it, not the queue lacking it"
	);
}

/// The cargo is the author's entry, byte for byte — a proof that arrived
/// at the owner covering anything else is a proof the owner refuses.
#[test]
fn what_rides_home_is_what_the_phone_signed() {
	let dir = tmp_dir("cargo_proof");
	let phone = DeviceKey::mint();
	let mut entry = Entry {
		op: "lusab_babad".into(),
		resource: "chunks/babab-babab/value".into(),
		value: "# Packing list\n".into(),
		base: None,
		queued_at: 1_700_000_000,
		..Default::default()
	};
	entry.sign(&phone);
	let mut journal = Journal::open(&*dir).unwrap();
	journal.accept("john", &entry).unwrap();

	let cargo = journal.cargo(&journal.held());
	assert_eq!(cargo[0].entry, entry);
	assert_eq!(cargo[0].entry.signed_by(), Some(phone.public()));
	assert_eq!(
		cargo[0].user, "john",
		"whose write it is rides beside the entry, because that is where the \
		 file name already kept it"
	);
}

// ── mine and theirs, in one directory ───────────────────────────────

/// **The offline first boot.** A phone queues before it knows whose the
/// writes are, into a file no camper could ever be given.
#[test]
fn a_device_that_doesnt_know_its_user_still_queues_its_own_writes() {
	let dir = tmp_dir("nameless");
	let mut j = Journal::open(&*dir).unwrap();
	assert_eq!(j.me(), None);
	let op = j.push("chunks/a/value", "# On the train\n", None).unwrap();
	assert_eq!(j.pending_count(), 1);
	assert!(dir.join(MINE).is_file());
	assert!(
		!safe_name(MINE.trim_end_matches(SUFFIX)),
		"a name a user could hold is a queue two people could share"
	);

	// Offered to nobody, and that is honest rather than a gap: an entry
	// offered under a name nobody vouched for is one the owner would have
	// to guess about. It goes home down the socket, as it always has.
	assert!(j.held().is_empty());
	assert!(j.users().is_empty());

	// The name arrives at login, and the queue was never waiting for it.
	let j = j.as_user("john");
	assert_eq!(j.held(), vec![Held::new("john", &op)]);
	assert_eq!(j.tail("john")[0].value, "# On the train\n");
}

/// A camper's write and this device's own, in one directory, counted
/// apart: a grey check is about the promises *this* device made.
#[test]
fn a_write_being_carried_is_not_a_write_this_device_owes() {
	let dir = tmp_dir("carried_count");
	let mut j = Journal::open(&*dir).unwrap().as_user("john");
	let op = j
		.push("chunks/babab-babab/value", "# Packing list\n", None)
		.unwrap();
	wrote(&mut j, "anna", "gutuk", "gutuk-gutuk", "# Therapy\n");

	assert_eq!(j.pending_count(), 1, "his own");
	assert_eq!(j.carried_count(), 1, "hers, and never his");
	assert_eq!(j.pending_resources(), vec![
		"chunks/babab-babab/value".to_string()
	]);
	assert!(
		!j.is_pending("chunks/gutuk-gutuk/value"),
		"her note is not his promise, and a count that said so would be a lie \
		 his own phone told him"
	);
	assert!(j.carries("anna", "chunks/gutuk-gutuk/value"));
	assert!(!j.is_empty());
	assert_eq!(j.held(), vec![
		Held::new("anna", "gutuk"),
		Held::new("john", &op),
	]);

	// And his own write coming back off a stage is his own queue, not a
	// second file under his own name.
	j.accept("john", &Entry {
		op: "lusab_babad".into(),
		resource: "chunks/dabab-dabab/value".into(),
		value: "# Firewood\n".into(),
		queued_at: 1_700_000_000,
		..Default::default()
	})
	.unwrap();
	assert_eq!(j.pending_count(), 2);
	assert_eq!(j.carried_count(), 1);
	assert!(!dir.join("john.journal").exists());
}

/// **The fold is why the two are apart.** Coalescing rewrites a
/// resource's pending entry and re-signs it as this device, which is right
/// for forty keystrokes on one note and is forgery on anybody else's.
#[test]
fn typing_on_a_note_a_camper_also_edited_never_touches_their_entry() {
	let dir = tmp_dir("no_fold");
	let anna = DeviceKey::mint();
	let mut hers = Entry {
		op: "gutuk_gutuk".into(),
		resource: "chunks/babab-babab/value".into(),
		value: "# Firewood\n".into(),
		base: None,
		queued_at: 1_700_000_000,
		..Default::default()
	};
	hers.sign(&anna);
	let mut j = Journal::open(&*dir)
		.unwrap()
		.as_user("john")
		.signed_by(device());
	j.accept("anna", &hers).unwrap();
	j.push(
		"chunks/babab-babab/value",
		"# Firewood, and the car\n",
		None,
	)
	.unwrap();

	assert_eq!(j.tail("anna"), vec![hers.clone()], "hers, byte for byte");
	assert_eq!(j.tail("anna")[0].signed_by(), Some(anna.public()));
	assert_eq!(
		(j.pending_count(), j.carried_count()),
		(1, 1),
		"two entries on one resource, and neither ate the other"
	);
}

// ── the read-only door (P12) ───────────────────────────────────────

/// **A question may not be a write.** `pending_in` answers exactly what
/// the journal itself would — the same ops, the same resources, its own
/// queue and nobody else's — and leaves the walls as it found them: no
/// directory made, no log compacted, no file held open.
///
/// This is the pin that lets a polled reader (`dacru status --json`, four
/// journals per poll) stop carrying a hand-rolled copy of the record
/// format around.
#[test]
fn the_read_only_count_is_the_journals_own() {
	let dir = tmp_dir("pending_in");
	let at = dir.join("j");
	let mut j = Journal::open(&at).unwrap();
	let a = j.push("chunks/babab/value", "# one\n", None).unwrap();
	let b = j.push("chunks/dabab/value", "# two\n", None).unwrap();
	j.push("chunks/fabab/value", "# three\n", None).unwrap();
	// One answered for good, one acked under a sequence and waiting to be
	// sealed — neither is waiting for the owner any more
	j.ack(&a, Outcome::Applied, None).unwrap();
	j.ack(&b, Outcome::Applied, Some(7)).unwrap();
	// …and a write this device is only carrying for somebody else, which is
	// never our promise
	j.accept("john", &carried("gabab", 100)).unwrap();
	let pending = j.pending_count();
	let resources = j.pending_resources();
	drop(j);

	let shallow = pending_in(&at).unwrap();
	assert_eq!(shallow.len(), pending, "{shallow:?} vs {pending} pending");
	let named: Vec<&str> = shallow.iter().map(|e| e.resource.as_str()).collect();
	assert_eq!(named, resources, "and it names the same one");
	assert_eq!(shallow[0].value, "# three\n", "with its value on it");

	// A directory that was never made is nothing waiting, not an error —
	// and asking doesn't make one
	let never = dir.join("never");
	assert!(pending_in(&never).unwrap().is_empty());
	assert!(!never.exists(), "a reader creates nothing");
}

/// The other half: reading a journal whose records have gone mostly dead
/// — exactly the state `Journal::open` would compact — leaves the file
/// byte for byte as it was. A poll runs against a mount that holds this
/// file open and appends to it.
#[test]
fn a_read_only_count_never_rewrites_what_it_reads() {
	let dir = tmp_dir("pending_in_read_only");
	let at = dir.join("j");
	let mut j = Journal::open(&at).unwrap();
	let ops: Vec<String> = (0..12)
		.map(|i| {
			j.push(&format!("chunks/note{i}/value"), "# hi\n", None)
				.unwrap()
		})
		.collect();
	drop(j);
	// Eleven answers, appended the way the writer appends them, to a log
	// nobody was holding: the file is now mostly dead records and nobody
	// has had the chance to tidy it. That is the state a mount's own file
	// is in between compactions, and the state a poll must not "help" with.
	{
		let mut file = fs::OpenOptions::new()
			.append(true)
			.open(at.join(MINE))
			.unwrap();
		for op in &ops[..11] {
			let line = serde_json::to_string(&Record::Ack {
				op: op.clone(),
				outcome: Outcome::Applied,
			})
			.unwrap();
			writeln!(file, "{line}").unwrap();
		}
	}
	let before = std::fs::read(at.join(MINE)).unwrap();

	assert_eq!(pending_in(&at).unwrap().len(), 1);
	assert_eq!(
		std::fs::read(at.join(MINE)).unwrap(),
		before,
		"dead records and all: the writer owns this file, not the reader"
	);
	// …while the writer's own door is welcome to tidy it
	let j = Journal::open(&at).unwrap();
	assert_eq!(j.pending_count(), 1);
	assert!(
		std::fs::read(at.join(MINE)).unwrap().len() < before.len(),
		"which is what makes the reader's restraint worth pinning"
	);
}

// ── the quota: one knob, a ladder of types ─────────────────────────

fn carried(op: &str, queued_at: u64) -> Entry {
	Entry {
		op: op.into(),
		resource: format!("chunks/{op}/value"),
		value: "# Somebody's note\n".into(),
		queued_at,
		..Default::default()
	}
}

#[test]
fn quota_pressure_refuses_own_writes_visibly_and_never_trims_them() {
	let dir = tmp_dir("quota_own");
	// Room for roughly two entries and no more.
	let mut j = Journal::open(dir.join("j")).unwrap().with_quota(700);
	j.push("chunks/a/value", "1", None).unwrap();
	j.push("chunks/b/value", "2", None).unwrap();
	let refused = j.push("chunks/c/value", "3", None);
	assert!(refused.is_err(), "backpressure, not a silent queue");
	let refused = refused.unwrap_err();
	assert!(refused.to_string().contains("full"));
	// …and it says so in a *type*, not only in a sentence. A caller can't
	// read prose: dacru's mount has to turn this into an errno, and while
	// the refusal came back as a plain `Other` the only way to catch it was
	// to call every `Other` from anywhere "the disk is full" — so a broken
	// read somewhere else was reported to the kernel as `ENOSPC` too.
	assert_eq!(
		refused.kind(),
		io::ErrorKind::StorageFull,
		"a full queue is no room, and nothing else is"
	);
	// Nothing already queued moved: promise 2's floor.
	assert_eq!(j.pending_count(), 2);
	// The write a full queue can always afford: editing what is in it.
	j.push("chunks/a/value", "1, longer now", None).unwrap();
	assert_eq!(j.pending_count(), 2);
}

#[test]
fn carried_entries_evict_first_and_own_never_do() {
	let dir = tmp_dir("quota_ladder");
	let mut j = Journal::open(dir.join("j"))
		.unwrap()
		.as_user("john")
		.with_quota(700);
	j.accept("anna", &carried("babab", 100)).unwrap();
	j.accept("anna", &carried("dabab", 200)).unwrap();
	assert_eq!(j.carried_count(), 2);
	// John's own write arrives at a full journal: Anna's oldest carried
	// entry makes room. Best-effort by contract — it still exists wherever
	// it was picked up from.
	j.push("chunks/own/value", "mine", None).unwrap();
	assert_eq!(j.pending_count(), 1);
	assert_eq!(j.carried_count(), 1);
	assert!(
		!j.carries("anna", "chunks/babab/value"),
		"oldest went first"
	);
	assert!(j.carries("anna", "chunks/dabab/value"));
	// A further carried entry is refused, not churned in: evicting one
	// camper's write for another's is motion, not room.
	let refused = j.accept("anna", &carried("fabab", 300)).unwrap_err();
	assert_eq!(refused.kind(), io::ErrorKind::StorageFull, "the same no");
	assert_eq!((j.pending_count(), j.carried_count()), (1, 1));
}

#[test]
fn a_journal_without_the_knob_is_the_journal_it_always_was() {
	let dir = tmp_dir("quota_none");
	let mut j = Journal::open(dir.join("j")).unwrap();
	for i in 0..50 {
		j.push(&format!("chunks/{i}/value"), "x", None).unwrap();
	}
	assert_eq!(j.pending_count(), 50);
	assert!(j.held_bytes() > 0);
}
