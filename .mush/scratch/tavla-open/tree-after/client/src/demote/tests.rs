//! Walkthrough 4, pinned.
//!
//! The load-bearing test is [`no_write_is_lost_over_divergent_tails`]. The
//! rest are the individual sentences of the promise, each stated once so a
//! failure names itself instead of showing up as "the property test broke".
//!
//! There is no property-testing crate in the workspace, and this file
//! doesn't add one: a seeded generator in a plain `#[test]` shrinks to
//! nothing, prints the seed that failed, and costs one struct. `proptest`
//! would buy automatic shrinking of a case that is already three integers
//! wide.

use proquint::Quintable;

use super::*;
use crate::{
	journal::{Journal, Outcome},
	test_env::TmpDir,
};

fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("client_demote", test) }

fn journal(dir: &TmpDir) -> Journal { Journal::open(dir.join("j")).unwrap() }

/// Op ids are proquints everywhere in this stack — including here, where a
/// counter would read as an id nobody could ever have minted.
fn op_id(n: u32) -> String { n.to_quint() }

fn op(n: u32, resource: &str, value: &str, base: Option<&str>) -> Op {
	Op {
		op: op_id(n),
		resource: resource.into(),
		value: value.into(),
		base: base.map(Into::into),
		queued_at: 1_000 + n as u64,
		..Default::default()
	}
}

/// Everything the journal is holding, in queue order.
fn queued(j: &Journal) -> Vec<(String, String, Option<String>)> {
	j.iter()
		.map(|e| (e.resource.clone(), e.value.clone(), e.base.clone()))
		.collect()
}

// ── the two things a replay is allowed to do ───────────────────────────

/// **A fold travels unsigned; a run of one keeps its proof.** A folded
/// run is the head's id and base carrying the last op's value — a write
/// nobody signed — so it must not wear the head author's device, or every
/// door it reaches would refuse it. A run of one is the op itself,
/// signature and all.
#[test]
fn a_folded_run_is_unsigned_and_a_run_of_one_keeps_its_proof() {
	use crate::secret::DeviceKey;
	let key = DeviceKey::mint();
	let mut head = op(1, "chunks/babab_dabab/value", "one", Some("h_a"));
	head.sign(&key);
	let mut second = op(2, "chunks/babab_dabab/value", "two", Some("h_a"));
	second.sign(&key);
	let canon = CanonView::new().holds("chunks/babab_dabab/value", "h_a", Some("ridif"));

	// Two edits on one resource fold into one write — and that write is
	// nobody's, because nobody typed those bytes as they now stand.
	let folded = plan(&[head.clone(), second], &canon);
	let Replay::FastForward(run) = &folded[0] else {
		panic!("expected a fast-forward: {folded:?}")
	};
	assert_eq!(run.covers.len(), 2);
	assert_eq!(run.op.value, "two", "the net effect wins");
	assert_eq!(run.op.device, None, "a folded run is nobody's write");
	assert_eq!(run.op.sig, None);
	assert_eq!(run.op.signed_by(), None);

	// A run of one *is* its op, proof and all.
	let alone = plan(&[head], &canon);
	let Replay::FastForward(run) = &alone[0] else {
		panic!("expected a fast-forward: {alone:?}")
	};
	assert_eq!(run.op.signed_by(), Some(key.public()));
}

#[test]
fn a_tail_canon_never_touched_fast_forwards() {
	let dir = tmp_dir("fast_forward");
	let mut j = journal(&dir);
	// Two notes edited while this node still thought it held the pen; the
	// new owner is exactly where we left it, because nobody wrote to it
	let tail = vec![
		op(1, "chunks/babab_dabab/value", "a note", Some("h_a")),
		op(2, "chunks/lusab_babad/value", "another", Some("h_b")),
	];
	let canon = CanonView::new()
		.holds("chunks/babab_dabab/value", "h_a", Some("ridif"))
		.holds("chunks/lusab_babad/value", "h_b", Some("ridif"));

	let p = plan(&tail, &canon);
	assert!(
		p.iter().all(|s| matches!(s, Replay::FastForward(_))),
		"canon hasn't moved, so nothing has to be copied: {p:?}"
	);

	let done = execute(&plan(&tail, &canon), j.mine().unwrap()).unwrap();
	assert_eq!((done.fast_forwards, done.conflict_copies), (2, 0));
	assert!(done.renamed.is_empty(), "a fast-forward keeps its resource");
	assert_eq!(
		queued(&j),
		[
			(
				"chunks/babab_dabab/value".into(),
				"a note".into(),
				Some("h_a".into())
			),
			(
				"chunks/lusab_babad/value".into(),
				"another".into(),
				Some("h_b".into())
			),
		],
		"ordinary journal entries carrying their original bases"
	);
	// The op ids are the tail's, not fresh ones: that is the entire
	// idempotency story, and it has to survive the executor
	assert_eq!(done.queued, [op_id(1), op_id(2)]);
}

#[test]
fn a_tail_canon_moved_past_becomes_a_conflict_copy() {
	let dir = tmp_dir("conflict");
	let mut j = journal(&dir);
	let tail = vec![op(1, "chunks/babab_dabab/value", "mine", Some("h_old"))];
	// The new owner served the family for a week while this node was down
	let canon = CanonView::new().holds("chunks/babab_dabab/value", "h_new", Some("ridif"));

	let p = plan(&tail, &canon);
	let Replay::ConflictCopy {
		landing, because, ..
	} = &p[0]
	else {
		panic!("canon moved, so this cannot be a fast-forward: {p:?}");
	};
	assert_eq!(*landing, Landing::Fork, "canon holds it, so canon forks it");
	assert_eq!(because.base.as_deref(), Some("h_old"));
	assert_eq!(because.canon.as_deref(), Some("h_new"));
	assert_eq!(because.writer.as_deref(), Some("ridif"));
	assert_eq!(because.ops, 1);

	let done = execute(&plan(&tail, &canon), j.mine().unwrap()).unwrap();
	assert_eq!((done.fast_forwards, done.conflict_copies), (0, 1));
	assert!(
		done.renamed.is_empty(),
		"a fork keeps the resource: the owner makes the copy, having just \
		 read what it forked from"
	);
	// The stale base is what *makes* the copy at the owner (chunk's rule
	// 5). Sending a fresh one would be the silent merge.
	assert_eq!(queued(&j), [(
		"chunks/babab_dabab/value".into(),
		"mine".into(),
		Some("h_old".into())
	)]);
}

#[test]
fn a_mixed_tail_copies_only_what_it_has_to() {
	let tail = vec![
		op(
			1,
			"chunks/babab_dabab/value",
			"untouched at canon",
			Some("h1"),
		),
		op(2, "chunks/lusab_babad/value", "canon moved", Some("h2")),
		op(3, "chunks/dabab_babab/value", "brand new", None),
	];
	let canon = CanonView::new()
		.holds("chunks/babab_dabab/value", "h1", None)
		.holds("chunks/lusab_babad/value", "somewhere else", Some("ridif"));

	let p = plan(&tail, &canon);
	assert!(matches!(p[0], Replay::FastForward(_)));
	assert!(matches!(p[1], Replay::ConflictCopy { .. }));
	assert!(
		matches!(p[2], Replay::FastForward(_)),
		"a create canon has never heard of just lands"
	);
}

#[test]
fn an_empty_tail_is_a_reunion_with_nothing_to_say() {
	let dir = tmp_dir("empty");
	let mut j = journal(&dir);
	assert!(plan(&[], &CanonView::new()).is_empty());
	assert_eq!(
		execute(&plan(&[], &CanonView::new()), j.mine().unwrap()).unwrap(),
		Replayed::default()
	);
	assert!(
		j.is_empty(),
		"a node that diverged by nothing writes nothing"
	);
}

// ── the non-thing: an op canon already has ─────────────────────────────

#[test]
fn an_op_canon_already_absorbed_is_a_duplicate_not_a_second_copy() {
	let dir = tmp_dir("duplicate");
	let mut j = journal(&dir);
	let tail = vec![
		op(1, "chunks/babab_dabab/value", "first", Some("h1")),
		op(2, "chunks/babab_dabab/value", "second", Some("h1b")),
	];
	let canon = CanonView::new().holds("chunks/babab_dabab/value", "h1", None);

	// A reunion that got as far as the wire before the link went again
	let done = execute(&plan(&tail, &canon), j.mine().unwrap()).unwrap();
	assert_eq!(done.queued, [op_id(1)], "two ops, one write");
	for e in j.iter().map(|e| e.op.clone()).collect::<Vec<_>>() {
		j.ack(&e, Outcome::Applied, None).unwrap();
	}
	assert!(j.is_empty());

	// Second attempt: the owner's op-id dedupe now holds the head, which
	// carried the whole run's net effect with it
	let canon = canon.took(&op_id(1));
	let p = plan(&tail, &canon);
	assert_eq!(
		p,
		[Replay::Duplicate(op_id(1)), Replay::Duplicate(op_id(2))],
		"the run is accounted for and nothing is queued again"
	);
	let done = execute(&p, j.mine().unwrap()).unwrap();
	assert_eq!((done.duplicates, done.conflict_copies), (2, 0));
	assert!(
		j.is_empty(),
		"a retried reunion writes nothing \u{2014} two copies of one note is \
		 what data corruption looks like from the kitchen table"
	);
}

#[test]
fn replaying_twice_queues_one_write_per_run() {
	let dir = tmp_dir("twice");
	let mut j = journal(&dir);
	let tail = vec![op(1, "chunks/babab_dabab/value", "mine", Some("h_old"))];
	let canon = CanonView::new().holds("chunks/babab_dabab/value", "h_new", None);

	// The same plan run twice without the owner having spoken at all: the
	// op id is the same, so it is the same queue entry, not a second one
	execute(&plan(&tail, &canon), j.mine().unwrap()).unwrap();
	execute(&plan(&tail, &canon), j.mine().unwrap()).unwrap();
	assert_eq!(j.pending_count(), 1);

	// And once it has landed and is only waiting for a seal, a third
	// attempt doesn't drag it back onto the queue
	j.ack(&op_id(1), Outcome::Conflict, Some(9)).unwrap();
	assert_eq!((j.pending_count(), j.awaiting_count()), (0, 1));
	let done = execute(&plan(&tail, &canon), j.mine().unwrap()).unwrap();
	assert!(done.queued.is_empty());
	assert_eq!((j.pending_count(), j.awaiting_count()), (0, 1));
}

// ── one copy per resource per reunion ──────────────────────────────────

#[test]
fn forty_edits_to_one_note_make_one_conflict_copy() {
	let dir = tmp_dir("coalesce");
	let mut j = journal(&dir);
	// An evening's work on the packing list while the pen was elsewhere
	let tail: Vec<Op> = (0..40)
		.map(|n| {
			let base = if n == 0 {
				"h_fork".to_owned()
			} else {
				format!("h_local_{}", n - 1)
			};
			op(
				n,
				"chunks/babab_dabab/value",
				&format!("draft {n}"),
				Some(&base),
			)
		})
		.collect();
	let canon = CanonView::new().holds("chunks/babab_dabab/value", "h_theirs", None);

	let p = plan(&tail, &canon);
	assert_eq!(p.len(), 1, "one resource, one copy");
	let Replay::ConflictCopy {
		run,
		because,
		landing,
	} = &p[0]
	else {
		panic!("{p:?}");
	};
	assert_eq!(*landing, Landing::Fork);
	assert_eq!(run.op.value, "draft 39", "the copy holds the final state");
	assert_eq!(
		run.op.base.as_deref(),
		Some("h_fork"),
		"the oldest base: the version the run forked from, not the version \
		 the last keystroke happened to sit on"
	);
	assert_eq!(
		run.op.op,
		op_id(0),
		"the head's id is the one canon dedupes"
	);
	assert_eq!(run.covers.len(), 40, "every op is accounted for");
	assert_eq!(because.ops, 40, "and the badge can say so");

	let done = execute(&p, j.mine().unwrap()).unwrap();
	assert_eq!(done.conflict_copies, 1);
	assert_eq!(j.pending_count(), 1);
	assert_eq!(j.iter().next().unwrap().value, "draft 39");
}

#[test]
fn a_run_that_fast_forwards_goes_as_one_write_too() {
	let dir = tmp_dir("ff_coalesce");
	let mut j = journal(&dir);
	let tail = vec![
		op(1, "chunks/babab_dabab/value", "one", Some("h_fork")),
		op(2, "chunks/babab_dabab/value", "two", Some("h_one")),
		op(3, "chunks/babab_dabab/value", "three", Some("h_two")),
	];
	let canon = CanonView::new().holds("chunks/babab_dabab/value", "h_fork", None);
	let done = execute(&plan(&tail, &canon), j.mine().unwrap()).unwrap();
	assert_eq!((done.fast_forwards, done.queued.len()), (1, 1));
	assert_eq!(queued(&j), [(
		"chunks/babab_dabab/value".into(),
		"three".into(),
		Some("h_fork".into())
	)]);
}

// ── the two landings canon can't fork ──────────────────────────────────

#[test]
fn a_run_canon_never_heard_of_lands_as_a_fresh_note() {
	let dir = tmp_dir("orphan");
	let mut j = journal(&dir);
	// Edits to a note the new owner doesn't hold: deleted there, or never
	// replicated this far. An edit would come back `NotFound` and sit in
	// the queue forever, which is loss with extra steps.
	let tail = vec![op(
		1,
		"chunks/babab_dabab/value",
		"# Trip\n\nmy work\n\nid: babab_dabab\n",
		Some("h_old"),
	)];
	let canon = CanonView::new();

	let p = plan(&tail, &canon);
	let Replay::ConflictCopy {
		landing, because, ..
	} = &p[0]
	else {
		panic!("{p:?}");
	};
	assert_eq!(*landing, Landing::Fresh);
	assert_eq!(because.canon, None);

	let done = execute(&p, j.mine().unwrap()).unwrap();
	let (was, now) = &done.renamed[0];
	assert_eq!(was, "chunks/babab_dabab/value");
	assert!(now.starts_with("chunks/") && now.ends_with("/value"));
	assert_ne!(now, was, "a fresh id, so the owner has no opinion about it");
	let id = now.split('/').nth(1).unwrap();
	let e = j.iter().next().unwrap();
	assert_eq!(
		(e.resource.as_str(), e.value.as_str()),
		(
			now.as_str(),
			// The resource and the note's own `id:` line move in the same
			// breath (`docs/notes.md` §Identity): a copy re-homed under a
			// fresh id that went on claiming the old one is a write the
			// owner refuses, every time it is sent.
			&format!("# Trip\n\nmy work\n\nid: {id}\n")[..]
		)
	);
	assert_eq!(
		e.base, None,
		"a create: there is nothing to claim it edited"
	);
	assert_eq!(
		e.op,
		op_id(1),
		"the op id is the tail's, so a retry dedupes"
	);
}

#[test]
fn a_create_whose_id_canon_took_lands_under_a_fresh_one() {
	let dir = tmp_dir("id_taken");
	let mut j = journal(&dir);
	let tail = vec![op(1, "chunks/babab_dabab/value", "mine", None)];
	let canon = CanonView::new().holds("chunks/babab_dabab/value", "theirs", Some("ridif"));

	let p = plan(&tail, &canon);
	let Replay::ConflictCopy {
		landing, because, ..
	} = &p[0]
	else {
		panic!("{p:?}");
	};
	assert_eq!(
		*landing,
		Landing::Fresh,
		"the owner would answer IdTaken; re-mint now rather than a round \
		 trip later, and keep the op id while doing it"
	);
	assert_eq!(because.base, None);

	let done = execute(&p, j.mine().unwrap()).unwrap();
	assert_eq!(done.renamed.len(), 1);
	assert_eq!(j.iter().next().unwrap().base, None);
}

#[test]
fn a_resource_with_no_id_to_remint_goes_as_it_stands() {
	let dir = tmp_dir("no_id");
	let mut j = journal(&dir);
	let tail = vec![op(1, "chunks", "mine", Some("h_old"))];
	let done = execute(&plan(&tail, &CanonView::new()), j.mine().unwrap()).unwrap();
	assert_eq!(done.conflict_copies, 1);
	assert!(done.renamed.is_empty());
	// Refused on arrival, and therefore still in the journal and still on
	// the screen. Ugly beats silent.
	assert_eq!(queued(&j), [(
		"chunks".into(),
		"mine".into(),
		Some("h_old".into())
	)]);
}

// ── order ──────────────────────────────────────────────────────────────

#[test]
fn runs_keep_the_tails_first_appearance_order() {
	let tail = vec![
		op(1, "chunks/babab_dabab/value", "a1", Some("h_a")),
		op(2, "chunks/lusab_babad/value", "b1", Some("h_b")),
		op(3, "chunks/babab_dabab/value", "a2", Some("h_a1")),
		op(4, "chunks/dabab_babab/value", "c1", Some("h_c")),
	];
	let canon = CanonView::new()
		.holds("chunks/babab_dabab/value", "h_a", None)
		.holds("chunks/lusab_babad/value", "h_b", None)
		.holds("chunks/dabab_babab/value", "h_c", None);
	let p = plan(&tail, &canon);
	assert_eq!(
		p.iter().filter_map(Replay::resource).collect::<Vec<_>>(),
		[
			"chunks/babab_dabab/value",
			"chunks/lusab_babad/value",
			"chunks/dabab_babab/value"
		],
		"FIFO by first appearance; a resource's later ops fold forward to \
		 where it first shows up, exactly as Journal::push does"
	);
}

// ── canon is a trait so it can be anything ─────────────────────────────

#[test]
fn canon_can_be_anything_that_answers_three_questions() {
	/// The seam a node implements over its wire connection to the new
	/// owner. This one says "everything is at h_same and I take no ops".
	struct Flat;
	impl Canon for Flat {
		fn version(&self, _: &str) -> Option<&str> { Some("h_same") }
	}
	let tail = vec![op(1, "chunks/babab_dabab/value", "v", Some("h_same"))];
	assert!(matches!(plan(&tail, &Flat)[0], Replay::FastForward(_)));
	// The defaults are the conservative answers: nobody to name, nothing
	// absorbed. Both cost a copy at worst, never a merge.
	assert_eq!(Flat.writer("anything"), None);
	assert!(!Flat.absorbed(&op_id(1)));
}

// ── the badge ──────────────────────────────────────────────────────────

#[test]
fn the_reason_reads_as_a_sentence_a_human_can_act_on() {
	let mut because = Because {
		resource: "chunks/babab_dabab/value".into(),
		base: Some("h_old".into()),
		canon: Some("h_new".into()),
		writer: Some("ridif".into()),
		ops: 4,
	};
	assert_eq!(
		because.to_string(),
		"chunks/babab_dabab/value moved on to h_new, last written by ridif \
		 while this node was away; the 4 edit(s) here were made on top of \
		 h_old."
	);
	because.writer = None;
	assert!(
		!because.to_string().contains("written by"),
		"a canon that can't name the writer says nothing rather than lying"
	);
	because.canon = None;
	assert!(because.to_string().contains("nothing to fork"));
	because.base = None;
	because.canon = Some("h_new".into());
	assert!(because.to_string().contains("already holds"));
}

// ── the property test ──────────────────────────────────────────────────

/// A seeded LCG. Deterministic on purpose: a failure prints its seed and
/// the next run reproduces it exactly.
struct Rng(u64);

impl Rng {
	fn next(&mut self) -> u64 {
		self.0 = self
			.0
			.wrapping_mul(6_364_136_223_846_793_005)
			.wrapping_add(1_442_695_040_888_963_407);
		self.0 >> 33
	}
	fn below(&mut self, n: u64) -> u64 { self.next() % n }
}

/// **Nothing durable-acked is ever lost.**
///
/// Over a few hundred randomly shaped divergent tails, the plan must:
///
/// 1. **account for every op** — each tail op appears exactly once across
///    the plan, either as a [`Replay::Duplicate`] or inside some run's
///    `covers`. An op that appears nowhere is the silent loss this whole
///    module exists to make impossible;
/// 2. **carry every resource's final state** — a resource that isn't
///    wholly duplicate has exactly one surviving step, and it holds the
///    last value the tail wrote there. (Intermediate values are one
///    author's keystrokes on one document, and coalescing them is the
///    journal's existing contract, not loss — see the module docs.);
/// 3. **make at most one conflict copy per resource**;
/// 4. **never merge silently** — a step only fast-forwards when canon's
///    version is *exactly* the version the run forked from.
///
/// And the executor must land all of that in the journal: one entry per
/// surviving run, carrying the final value, under the tail's own op id.
#[test]
fn no_write_is_lost_over_divergent_tails() {
	let dir = tmp_dir("property");
	// A generator that quietly stopped producing conflicts would turn all
	// of the above into a test of the empty set, so it counts what it made
	// and says so at the end
	let (mut ffs, mut forked, mut freshed, mut dups) = (0, 0, 0, 0);
	for seed in 0..300u64 {
		let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xDEAD_BEEF);
		let resources: Vec<String> = (0..1 + rng.below(4))
			.map(|r| format!("chunks/{}/value", ((r + 1) as u32 * 977).to_quint()))
			.collect();

		// The tail: interleaved runs, each chained off its own last value
		// the way a real editor writes them.
		let mut tail: Vec<Op> = Vec::new();
		let mut forks: HashMap<String, Option<String>> = HashMap::new();
		let mut last: HashMap<String, String> = HashMap::new();
		let n = rng.below(41);
		for i in 0..n {
			let resource = resources[rng.below(resources.len() as u64) as usize].clone();
			let base = match last.get(&resource) {
				Some(prev) => Some(prev.clone()),
				// First touch: either an edit of something canon may hold, or
				// a note created entirely inside the divergence window
				None => {
					let fork = (rng.below(4) > 0).then(|| format!("h_fork_{resource}"));
					forks.insert(resource.clone(), fork.clone());
					fork
				},
			};
			let value = format!("v{i}");
			last.insert(resource.clone(), format!("h_{value}_{resource}"));
			tail.push(op(i as u32, &resource, &value, base.as_deref()));
		}

		// Canon: for each resource, still at the fork / moved on / gone.
		// Plus a coin flip on whether it already absorbed the run's head.
		let mut canon = CanonView::new();
		for resource in &resources {
			match rng.below(3) {
				0 => {
					if let Some(Some(fork)) = forks.get(resource) {
						canon = canon.holds(resource, fork, Some("ridif"));
					}
				},
				1 => canon = canon.holds(resource, "h_theirs", Some("ridif")),
				_ => {},
			}
		}
		for o in &tail {
			if rng.below(8) == 0 {
				canon = canon.took(&o.op);
			}
		}

		let p = plan(&tail, &canon);
		let seed = format!("seed {seed}");
		for step in &p {
			match step {
				Replay::FastForward(_) => ffs += 1,
				Replay::ConflictCopy {
					landing: Landing::Fork,
					..
				} => forked += 1,
				Replay::ConflictCopy { .. } => freshed += 1,
				Replay::Duplicate(_) => dups += 1,
			}
		}

		// 1. every op, exactly once
		let mut seen: Vec<&str> = p
			.iter()
			.flat_map(|s| s.covers().iter().map(String::as_str))
			.collect();
		let mut want: Vec<&str> = tail.iter().map(|o| o.op.as_str()).collect();
		seen.sort_unstable();
		want.sort_unstable();
		assert_eq!(seen, want, "{seed}: an op went missing from the plan");

		// 2 & 3. one surviving step per resource, holding the final value
		for resource in &resources {
			let steps: Vec<&Replay> = p
				.iter()
				.filter(|s| s.resource() == Some(resource.as_str()))
				.collect();
			let touched = tail.iter().any(|o| &o.resource == resource);
			let wholly_duplicate = touched
				&& tail
					.iter()
					.find(|o| &o.resource == resource)
					.is_some_and(|head| canon.absorbed(&head.op));
			if !touched || wholly_duplicate {
				assert!(steps.is_empty(), "{seed}: {resource} should be silent");
				continue;
			}
			assert_eq!(steps.len(), 1, "{seed}: {resource} planned more than once");
			let copies = steps
				.iter()
				.filter(|s| matches!(s, Replay::ConflictCopy { .. }))
				.count();
			assert!(copies <= 1, "{seed}: {resource} got {copies} copies");
			let run = match steps[0] {
				Replay::FastForward(run) | Replay::ConflictCopy { run, .. } => run,
				Replay::Duplicate(_) => unreachable!(),
			};
			let final_value = tail.iter().rfind(|o| &o.resource == resource).unwrap();
			assert_eq!(
				run.op.value, final_value.value,
				"{seed}: {resource}'s final state didn't survive"
			);
		}

		// 4. no silent merge
		for step in &p {
			if let Replay::FastForward(run) = step {
				assert_eq!(
					canon.version(&run.op.resource),
					run.op.base.as_deref(),
					"{seed}: fast-forwarded over a canon that had moved"
				);
			}
		}

		// And the executor lands exactly that
		let mut j = journal(&dir);
		let done = execute(&p, j.mine().unwrap()).unwrap();
		let surviving = p.len() - done.duplicates;
		assert_eq!(
			j.pending_count(),
			surviving,
			"{seed}: the journal holds one write per surviving run"
		);
		assert_eq!(done.fast_forwards + done.conflict_copies, surviving);
		for entry in j.iter() {
			let step = p
				.iter()
				.find(|s| match s {
					Replay::FastForward(run) | Replay::ConflictCopy { run, .. } => {
						run.op.op == entry.op
					},
					Replay::Duplicate(_) => false,
				})
				.unwrap_or_else(|| panic!("{seed}: {} came from nowhere", entry.op));
			let (run, fresh) = match step {
				Replay::FastForward(run) => (run, false),
				Replay::ConflictCopy { run, landing, .. } => (run, *landing == Landing::Fresh),
				Replay::Duplicate(_) => unreachable!(),
			};
			// The one step whose bytes are not the tail's own: a Fresh landing
			// re-homes the copy, and the claim moves with it (`docs/notes.md`
			// §Identity). Everything else lands the tail's words untouched.
			let landed = if fresh {
				let id = entry
					.resource
					.split('/')
					.nth(1)
					.expect("an id to land under");
				format!("{}\n\nid: {id}\n", run.op.value)
			} else {
				run.op.value.clone()
			};
			assert_eq!(entry.value, landed, "{seed}: value mangled on the way");
		}
		drop(j);
		std::fs::remove_dir_all(dir.join("j")).unwrap();
	}
	assert!(
		ffs > 50 && forked > 50 && freshed > 50 && dups > 50,
		"the corpus has to contain all four outcomes to have tested \
		 anything: {ffs} fast-forward(s), {forked} fork(s), {freshed} fresh \
		 landing(s), {dups} duplicate(s)"
	);
}
