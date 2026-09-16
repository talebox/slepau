//! **Ex-owner demotion replay** — failure walkthrough 4, the whole of it.
//!
//! A node owned a dataset. It died. A human flipped the pen to another
//! node with `--dead` (epoch+1, a human attesting death, because flipping
//! away from a corpse can't split a brain that isn't there). The corpse
//! was in fact merely asleep, and it comes back holding writes the new
//! owner never saw.
//!
//! Three things happen on return, in this order:
//!
//! 1. It sees the higher doc epoch and **fences**. That is
//!    `common::fenced`, `common::federation::Doc::writable_by` and the
//!    wire's `fence_by_delivery`, and it is already built.
//! 2. It **demotes**: it stops being an owner and becomes a client of the
//!    new owner. Nothing here does that either — losing the pen is what
//!    the doc says, and the doc has already said it.
//! 3. It **replays its divergent tail** through the journal. That is this
//!    module, and it is the reason the journal was written once in Rust
//!    rather than twice in TypeScript.
//!
//! The first draft of the design discarded this tail. That is the silent
//! loss promise 2 refuses: *nothing durable-acked is ever lost;
//! disconnection costs at most a visible conflict copy — never a silent
//! merge, never silent loss.* A node that acked a write to a phone and
//! then lost its pen is holding a promise it made in the family's name.
//! Dropping the tail would break that promise quietly, which is the only
//! way it is ever really broken.
//!
//! # What a replay is allowed to do
//!
//! Exactly two things, per resource:
//!
//! - **Fast-forward** — canon has not touched the resource since the run
//!   forked from it, so the run applies cleanly and canon ends up where
//!   this node already was.
//! - **Conflict copy** — canon moved. The run's content lands *beside*
//!   canon as a new, badged resource; canon's value is not touched, not
//!   merged into, and not overwritten.
//!
//! Plus one non-thing: **duplicate**. An op canon already absorbed
//! (matched by op id) is a no-op. Without that, a reunion interrupted
//! halfway and retried would leave two copies of the same note, and the
//! second one would look to a human exactly like data corruption.
//!
//! It is never allowed to merge, and it never claims the pen back. A
//! demoted node is a client; a second pen is the one failure this whole
//! design exists to make impossible.
//!
//! # Planner predicts, owner decides
//!
//! [`plan`] is pure and offline: it compares each run's base against the
//! version canon holds *right now* and says what it expects. The owner
//! makes the real decision when the write arrives, by the same
//! comparison (`chunk`'s `write_journaled`, rules 4 and 5). They agree
//! because they are the same arithmetic on the same two strings.
//!
//! When they disagree — canon moved again between planning and draining —
//! the *owner* wins and answers `conflict` where we predicted `applied`.
//! That is still inside the promise: a write we thought would fast-forward
//! becomes a visible copy instead. The plan is therefore a truthful
//! forecast for the human ("this reunion will make 3 copies") and an
//! ordering instruction for the executor, never an authority.
//!
//! # Coalescing, and why it is not loss
//!
//! Forty edits to one note during the divergence window are forty ops in
//! the tail and **one** write on the wire: the run's first `base` (the
//! version it forked from) carrying the run's last value (the net
//! effect). This is the journal's existing coalescing rule, applied to a
//! tail that was journaled somewhere else.
//!
//! The alternative — replaying all forty — makes forty conflict copies of
//! one note, thirty-nine of which are drafts of the fortieth. That is not
//! forty writes preserved, it is a paper-cut generator, and a human would
//! delete all forty rather than read them. Intermediate values are one
//! author's successive keystrokes on one document, not independent
//! writes; the final state is the write. The acceptance checklist says
//! this out loud: *at most one conflict copy per resource per reunion*.
//!
//! # The seam for shared-stage mode
//!
//! The Pi at the campsite (workstream E item 3) has the same problem with
//! a friendlier name: a journal of writes taken on behalf of an owner
//! that couldn't be reached, replayed FIFO with per-resource coalescing
//! when it can be. That is [`plan`] and `execute` unchanged — a stage
//! differs from a returning corpse only in never having held the pen, and
//! neither this module nor the journal ever asks.
//!
//! It landed, and it does call these:
//! [`Journal::drain`](crate::journal::Journal::drain) is [`plan`] then
//! `execute` against one author's log, plus one thing a returning corpse
//! has no use for — a [`Replay::Duplicate`] is acked out of the queue
//! there, because a stage's tail *is* its queue and an entry that re-plans
//! as a duplicate forever is a drain that never finishes. The only other
//! thing it added is the one this paragraph predicted: *whose* writes are
//! in the tail, which the journal spells as one file per author.
//!
//! # Where this is called from
//!
//! `talebox::fed::Node::demote`, off `Node::take_doc`: after
//! `fed.accept(signed)` succeeds, for every dataset where the old doc said
//! `owner_of(d) == me` and the new one does not, that node just lost a pen
//! it held, and it replays the tail it owes the new owner through a
//! journal pointed at that owner.
//!
//! One half of that site is honestly incomplete and is named there rather
//! than here: the **tail**. A node's own accepted writes are not journaled
//! anywhere a demotion can read them, so the tail is whatever was put in
//! `<pool>/demote/<owner>/`.
//!
//! The other half — **canon** — arrived: `talebox::canon` builds a
//! [`CanonSnapshot`] out of the newest head the record's owner
//! signed, reassembled through the pool's own recovery path, and each
//! user's drain reads it through [`CanonSnapshot::of`]. When any of that is
//! missing — no doc, no owner, no head, a blob this box doesn't hold — it
//! degrades to the empty snapshot, which answers "I don't know" to every
//! question exactly as the old `talebox::fed::Unread` did. [`plan`] turns
//! that into conflict copies, which is the safe direction: a copy is
//! visible and loses nothing, where a wrong fast-forward silently
//! overwrites.

use std::{
	collections::{HashMap, HashSet},
	fmt, io,
};

use log::{debug, info, warn};

/// One write out of the divergent tail.
///
/// The journal's own [`Entry`](crate::journal::Entry) under the name the
/// walkthrough uses. Same type on purpose: the tail a returning owner
/// reconstructs and the tail a client already has queued are the same
/// thing, and a second struct would be two definitions of "a write" to
/// keep in step.
pub use crate::journal::Entry as Op;
use crate::{journal::Log, proto::remint};

/// What the new owner holds, as far as the returning node can tell.
///
/// A trait rather than a concrete reader because canon lives on the other
/// side of a socket that this crate deliberately doesn't know about (no
/// axum, no DB, this builds for Android). The caller — the node that just
/// fenced — has already read the new owner's values to get here; it
/// answers three questions and keeps the planner testable against a
/// hand-built fake.
pub trait Canon {
	/// Canon's current version of `resource`: the same string a write's
	/// `base` carries, which for chunk is `fnv1a` of the **raw** value.
	/// `None` means canon has never heard of it — deleted, or never
	/// replicated this far.
	fn version(&self, resource: &str) -> Option<&str>;

	/// Who moved it last, when canon can say. Only ever used to make a
	/// conflict copy's badge truthful: "someone" is a mystery file,
	/// "ridif, while you were down" is an explanation.
	fn writer(&self, resource: &str) -> Option<&str> {
		let _ = resource;
		None
	}

	/// Whether canon's op-id dedupe already holds this op.
	///
	/// The same ring `chunk`'s `op_seen` keeps, which is what makes every
	/// re-drain in this stack idempotent. A node that can't answer says
	/// `false` and pays for it with a conflict copy — visible, and inside
	/// the promise.
	fn absorbed(&self, op: &str) -> bool {
		let _ = op;
		false
	}
}

/// A plain snapshot of canon, for callers that have already read it and
/// for tests that need to invent one.
#[derive(Default, Clone, Debug)]
pub struct CanonView {
	holds: HashMap<String, Held>,
	took: HashSet<String>,
}

#[derive(Clone, Debug)]
struct Held {
	version: String,
	writer: Option<String>,
}

impl CanonView {
	pub fn new() -> Self { Self::default() }

	/// Canon holds `resource` at `version`, last written by `writer`.
	pub fn holds(mut self, resource: &str, version: &str, writer: Option<&str>) -> Self {
		self.holds.insert(resource.into(), Held {
			version: version.into(),
			writer: writer.map(Into::into),
		});
		self
	}

	/// Canon's dedupe already holds this op id.
	pub fn took(mut self, op: &str) -> Self {
		self.took.insert(op.into());
		self
	}
}

impl Canon for CanonView {
	fn version(&self, resource: &str) -> Option<&str> {
		self.holds.get(resource).map(|h| h.version.as_str())
	}
	fn writer(&self, resource: &str) -> Option<&str> {
		self.holds.get(resource).and_then(|h| h.writer.as_deref())
	}
	fn absorbed(&self, op: &str) -> bool { self.took.contains(op) }
}

/// **Canon as one snapshot of the owner's DB holds it** — every resource's
/// version, plus the ops its pen absorbed, still keyed by the camper who
/// wrote them.
///
/// A [`Canon`] is asked per journal and a journal is per user
/// (`common::stage`), so this is what a *reader* of somebody's snapshot
/// produces and [`CanonSnapshot::of`] is how each user's drain gets its own
/// view of it. That keying is the entire reason this exists rather than a
/// bare [`CanonView`]: an op id is a 32-bit proquint minted on a phone, and
/// [`Canon::absorbed`] turns into "ack this out of the queue" — so two
/// campers colliding on one id would make one of their writes disappear
/// without a line anywhere. It is the same reason
/// `common::node::Intake::seen` takes a user and not just an op.
///
/// Empty is the honest answer, and it is the *old* answer: a snapshot that
/// couldn't be read at all answers `None` to every version and `false` to
/// every op, which is what `talebox::fed::Unread` used to be. Losing canon
/// costs a pessimistic forecast; it can never cost a wrong fast-forward.
#[derive(Default, Clone, Debug)]
pub struct CanonSnapshot {
	/// What canon holds, the same for everybody who reads it.
	holds: CanonView,
	/// The pen's dedupe ring: user → the ops it remembers applying.
	took: HashMap<String, HashSet<String>>,
}

impl CanonSnapshot {
	/// The versions canon holds, with nothing absorbed yet.
	pub fn new(holds: CanonView) -> Self {
		Self {
			holds,
			took: HashMap::new(),
		}
	}

	/// Canon's dedupe already holds `user`'s `op`.
	pub fn took(mut self, user: &str, op: &str) -> Self {
		self
			.took
			.entry(user.to_owned())
			.or_default()
			.insert(op.into());
		self
	}

	/// **Canon as `user`'s drain must read it.** Borrows rather than clones:
	/// the versions are shared by everybody with a journal here, and only the
	/// absorbed set is theirs alone.
	pub fn of<'a>(&'a self, user: &'a str) -> CanonOf<'a> {
		CanonOf {
			holds: &self.holds,
			took: self.took.get(user),
		}
	}

	/// Whether anything was read at all — for the caller that wants to say
	/// "canon is unread" in a log line rather than only behave like it.
	pub fn is_empty(&self) -> bool { self.holds.holds.is_empty() && self.took.is_empty() }
}

/// One camper's view of a [`CanonSnapshot`], and the [`Canon`] a plan is
/// actually handed.
pub struct CanonOf<'a> {
	holds: &'a CanonView,
	took: Option<&'a HashSet<String>>,
}

impl Canon for CanonOf<'_> {
	fn version(&self, resource: &str) -> Option<&str> { self.holds.version(resource) }
	fn writer(&self, resource: &str) -> Option<&str> { self.holds.writer(resource) }
	fn absorbed(&self, op: &str) -> bool { self.took.is_some_and(|took| took.contains(op)) }
}

/// A run of tail ops on one resource, folded into the single write that
/// carries them.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
	/// The write to put on the wire: the run's **first** op id and base,
	/// the run's **last** value. The id is the first one's because it is
	/// the id canon will dedupe on if this reunion is retried.
	pub op: Op,
	/// Every tail op this one write accounts for, in tail order. The
	/// head's own id is `covers[0]`.
	pub covers: Vec<String>,
}

/// How a conflict copy has to be made, because canon can only fork what
/// it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
	/// Canon holds the resource at another version, so the run rides the
	/// wire with its original (now stale) `base` and **canon forks the
	/// copy itself** — `chunk`'s rule 5. Doing it that way rather than
	/// building the copy here is not politeness: the owner is the only
	/// process that knows canon's current value at the instant the write
	/// arrives, and the copy's whole job is to name what it forked from.
	Fork,
	/// Canon has nothing to fork: either it never heard of the resource
	/// (deleted at canon, or never replicated), or the run began as a
	/// create whose id canon has since taken. Either way an edit would be
	/// refused (`NotFound`/`IdTaken`) and sit in the queue forever, so the
	/// run lands as a **create under a freshly minted id** instead. Its op
	/// id is unchanged, so canon's dedupe still recognizes a retry.
	Fresh,
}

/// Why a run had to become a copy, in enough detail that the badge on it
/// is an explanation rather than a shrug.
///
/// A conflict copy a human can't account for is a mystery file, and a
/// mystery file is indistinguishable from a bug. These are the four facts
/// that make it accountable: what we forked from, where canon went, who
/// took it there, and how much of our own work is in here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Because {
	pub resource: String,
	/// The version this run was written on top of. `None` = it began as a
	/// create, so it was written on top of nothing.
	pub base: Option<String>,
	/// Canon's version at planning time. `None` = canon holds no such
	/// resource.
	pub canon: Option<String>,
	/// Who canon says moved it, when canon can say.
	pub writer: Option<String>,
	/// How many tail ops this copy carries.
	pub ops: usize,
}

impl fmt::Display for Because {
	/// The badge, as one sentence. The UI is welcome to lay the fields out
	/// itself; this is the fallback that must never be wrong.
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		let by = match &self.writer {
			Some(w) => format!(", last written by {w}"),
			None => String::new(),
		};
		let n = self.ops;
		match (&self.base, &self.canon) {
			(Some(base), Some(canon)) => write!(
				f,
				"{} moved on to {canon}{by} while this node was away; \
				 the {n} edit(s) here were made on top of {base}.",
				self.resource
			),
			(Some(base), None) => write!(
				f,
				"The new owner holds no {}, so there was nothing to fork; \
				 the {n} edit(s) here were made on top of {base}.",
				self.resource
			),
			(None, Some(canon)) => write!(
				f,
				"The new owner already holds {} at {canon}{by}; \
				 the {n} edit(s) here were created separately, while this node \
				 was away.",
				self.resource
			),
			// A create canon has never heard of fast-forwards, so this
			// sentence names a copy nobody should be able to make
			(None, None) => write!(
				f,
				"{} was created while this node was away, and copied rather \
				 than applied.",
				self.resource
			),
		}
	}
}

/// One step of a reunion.
#[derive(Clone, Debug, PartialEq)]
pub enum Replay {
	/// Canon has not touched this resource since the run forked, so the
	/// run applies and canon catches up to where this node already was.
	FastForward(Run),
	/// Canon moved. The run lands beside it, badged with [`Because`].
	ConflictCopy {
		run: Run,
		landing: Landing,
		because: Because,
	},
	/// Canon already absorbed this op. Doing anything at all here is how
	/// an interrupted reunion turns into two copies of one note.
	Duplicate(String),
}

impl Replay {
	/// Every tail op this step accounts for. The union of these over a
	/// whole plan is the whole tail — that is the accounting invariant the
	/// property test pins, and it is what "never a lost write" means when
	/// runs coalesce.
	pub fn covers(&self) -> &[String] {
		match self {
			Self::FastForward(run) | Self::ConflictCopy { run, .. } => &run.covers,
			Self::Duplicate(op) => std::slice::from_ref(op),
		}
	}

	/// The resource the step is about, or `None` for a duplicate — which
	/// is about an op, not a resource.
	pub fn resource(&self) -> Option<&str> {
		match self {
			Self::FastForward(run) | Self::ConflictCopy { run, .. } => Some(&run.op.resource),
			Self::Duplicate(_) => None,
		}
	}
}

/// Turns a divergent tail plus canon into a reunion plan. Pure: no
/// socket, no clock, no journal, no randomness — hand it the same two
/// arguments and it gives the same answer, which is the only reason the
/// property test below can say anything.
///
/// Order is the tail's own, by first appearance of each resource. Runs on
/// different resources have no ordering between them (each resource is
/// its own document, and canon serializes them independently), so folding
/// a resource's later ops forward to its first position is the same
/// reordering the journal does every time a user types.
///
/// A run whose **head** op canon already absorbed is wholly duplicate:
/// the head is the id a previous attempt would have sent, and it carried
/// the run's whole net effect with it. An absorbed op in the *middle* of
/// a run is not special-cased — canon moved, so the run conflicts, and
/// the copy holds that op's content along with everything else. Visible,
/// and inside the promise.
pub fn plan<C: Canon + ?Sized>(tail: &[Op], canon: &C) -> Vec<Replay> {
	let mut order: Vec<&str> = Vec::new();
	let mut runs: HashMap<&str, Vec<&Op>> = HashMap::new();
	for op in tail {
		runs
			.entry(op.resource.as_str())
			.or_insert_with(|| {
				order.push(op.resource.as_str());
				Vec::new()
			})
			.push(op);
	}

	let mut plan = Vec::with_capacity(order.len());
	for resource in order {
		let run = &runs[resource];
		let (head, last) = (run[0], run[run.len() - 1]);

		if canon.absorbed(&head.op) {
			plan.extend(run.iter().map(|o| Replay::Duplicate(o.op.clone())));
			continue;
		}

		// The first op's base, the last op's value: the version we forked
		// from carrying the net effect. Exactly the journal's coalescing
		// rule, and exactly what makes forty edits one copy.
		//
		// A run of one *is* its op, signature and all. A fold of several is a
		// write nobody signed — the head's id and base, the last one's value —
		// so it travels unsigned rather than wearing a proof of something
		// else. (Relaying a run whole, so the proofs survive the fold, is D4;
		// the journal refuses the lie in the meantime.)
		let signed = (run.len() == 1).then(|| (head.device.clone(), head.sig.clone()));
		let (device, sig) = signed.unwrap_or_default();
		let folded = Run {
			op: Op {
				op: head.op.clone(),
				resource: resource.to_owned(),
				value: last.value.clone(),
				base: head.base.clone(),
				queued_at: head.queued_at,
				device,
				sig,
			},
			covers: run.iter().map(|o| o.op.clone()).collect(),
		};

		let at = canon.version(resource);
		if at == head.base.as_deref() {
			plan.push(Replay::FastForward(folded));
			continue;
		}
		plan.push(Replay::ConflictCopy {
			landing: match (head.base.as_deref(), at) {
				// Canon holds it, at something else: it forks
				(Some(_), Some(_)) => Landing::Fork,
				// Nothing at canon to fork from, or a create whose id is
				// taken. Both are refusals on the wire, so neither goes there
				_ => Landing::Fresh,
			},
			because: Because {
				resource: resource.to_owned(),
				base: head.base.clone(),
				canon: at.map(str::to_owned),
				writer: canon.writer(resource).map(str::to_owned),
				ops: run.len(),
			},
			run: folded,
		});
	}
	plan
}

/// What a reunion did, for the log line and the screen that shows it.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Replayed {
	pub fast_forwards: usize,
	pub conflict_copies: usize,
	pub duplicates: usize,
	/// Op ids put on the queue, in the order they'll drain.
	pub queued: Vec<String>,
	/// Conflict copies that had to land under a fresh id: (was, now).
	/// A human looking for a note by its old id needs this mapping, and
	/// the returning node is the only thing that ever holds it.
	pub renamed: Vec<(String, String)>,
}

/// Walks a [`plan`] into one author's log, in plan order, and nothing
/// else.
///
/// Thin on purpose: every decision was made above, so this can't disagree
/// with the forecast the human was shown. What it adds is the one thing a
/// pure function can't do — minting the fresh id a [`Landing::Fresh`]
/// copy needs.
///
/// The queue is the only side effect. Draining it is the connection's
/// job, unchanged: these are ordinary journal entries carrying ordinary
/// op ids and ordinary bases, and the owner answers them with ordinary
/// outcomes. A reunion is not a protocol.
///
/// One log and not a whole [`Journal`](crate::journal::Journal), because
/// *whose* tail this is was decided before the plan was: a replay that
/// could pick a queue would be a replay that could put one camper's notes
/// in another's. [`Journal::drain`](crate::journal::Journal::drain) is the
/// one caller, and it names the user once.
pub(crate) fn execute(plan: &[Replay], journal: &mut Log) -> io::Result<Replayed> {
	let mut done = Replayed::default();
	for step in plan {
		match step {
			Replay::Duplicate(op) => {
				done.duplicates += 1;
				debug!("Reunion: {op} is already at the new owner, skipping.");
			},
			Replay::FastForward(run) => {
				let queued = journal.push_op(&run.op)?;
				done.fast_forwards += 1;
				if queued {
					done.queued.push(run.op.op.clone());
				}
				debug!(
					"Reunion: {} fast-forwards ({} op(s), one write).",
					run.op.resource,
					run.covers.len()
				);
			},
			Replay::ConflictCopy {
				run,
				landing,
				because,
			} => {
				// A `Fresh` landing on a resource with no id to re-mint has
				// nowhere to go. Send it as it stands: the owner refuses it,
				// the entry stays queued and the app is told — which is ugly,
				// and is still not silence.
				//
				// Where there *is* an id, the path and the note's own `id:` line
				// move together (`docs/notes.md` §Identity; `proto::remint`): a
				// copy re-homed under a fresh id must not go on claiming the old
				// one, because the owner refuses that and would refuse it every
				// time.
				let fresh = match landing {
					Landing::Fork => None,
					Landing::Fresh => match remint(&run.op.resource, &run.op.value) {
						Some(fresh) => Some(fresh),
						None => {
							warn!(
								"Reunion: '{}' has no id to re-mint; it goes as it stands.",
								run.op.resource
							);
							None
						},
					},
				};
				// A fresh landing is a create, so it carries no base: there is
				// nothing at canon for it to claim it was edited from. Both edits
				// move the entry out from under its author's signature, and
				// the journal's `push_op` drops it for exactly that reason.
				let mut copy = run.op.clone();
				if let Some((fresh, value)) = &fresh {
					copy.resource = fresh.clone();
					copy.value = value.clone();
					copy.base = None;
				}
				let queued = journal.push_op(&copy)?;
				done.conflict_copies += 1;
				if queued {
					done.queued.push(run.op.op.clone());
				}
				if let Some((fresh, _)) = fresh {
					done.renamed.push((run.op.resource.clone(), fresh));
				}
				info!("Reunion: conflict copy of {}. {because}", run.op.resource);
			},
		}
	}
	info!(
		"Reunion replayed: {} fast-forward(s), {} conflict copy(ies), \
		 {} already at the new owner.",
		done.fast_forwards, done.conflict_copies, done.duplicates
	);
	Ok(done)
}

#[cfg(test)]
mod tests;
