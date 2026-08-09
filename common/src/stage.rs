//! **Shared-stage mode** — the Pi at the campsite.
//!
//! A family drives to a campsite with a Raspberry Pi in the glovebox. It
//! holds a pinned replica of `tuvok/chunk`; the house box that owns that
//! dataset is two hundred miles away behind a WAN that isn't there. The
//! phones' tokens still verify (`K_PUBLIC` is on every box), so everyone
//! can read. Under [`crate::fenced`] alone, nobody could write for a
//! week — the packing list would be a photograph.
//!
//! This module is the third answer, between "write" and "refuse":
//!
//! ```text
//! owner is me                                  -> Write
//! owner is elsewhere, and reachable            -> Fenced   (go ask it)
//! owner is elsewhere, unreachable, stage off   -> Fenced   (unchanged)
//! owner is elsewhere, unreachable, stage on    -> Staged
//! ```
//!
//! **Staged is not owned.** A stage accepts the write, journals it
//! durably, shows it in the local view with a badge that says *provisional*,
//! and replays it to the real owner when the WAN comes back. It never
//! publishes a head, never merges, and never claims the pen. Authority is
//! what splits brains, and the stage carries none — [`pool::head`] holds
//! the refusal that makes that structural rather than a promise in prose.
//!
//! ## Why a journaled write, and only a journaled write
//!
//! [`Ask::journaled`] is a condition of staging, not a detail of the
//! caller. A write with no client-minted op id cannot be deduplicated by
//! the owner when it is replayed, and a write that cannot be replayed
//! idempotently is a write a stage would either lose or double. Accepting
//! one would be the silent loss promise 2 refuses, dressed up as
//! helpfulness — so a plain `PUT /chunks` at a stage is fenced exactly as
//! it is today, and told where the pen went.
//!
//! That is also what keeps the two doors of [`crate::fenced`] honest. The
//! HTTP layer and the socket guard still ask *one* function; they differ
//! only in an input they genuinely differ in, and the answer for an
//! un-journaled write is byte-for-byte the one they gave before this
//! module existed.
//!
//! ## Opt-in, explicit, and loud
//!
//! [`STAGE_VAR`] — an environment variable, in the shape
//! `TALEBOX_UPDATE`/`TALEBOX_WEB` already use. A box does not start
//! accepting writes it has no authority for because a doc said so: the
//! doc *is* authority, and putting a `caps` entry there would make the
//! stage a thing the federation grants rather than a thing a human at the
//! campsite elected. It is one box's local posture, so it is one box's
//! local config, and [`Stage::from_env`] shouts a `warn!` at boot when it
//! is on.
//!
//! ## Reachability comes from the wire
//!
//! Whether the owner is up is `talebox::fed::Node::down()`'s knowledge,
//! and `common` cannot depend on `talebox`. So it arrives as [`Reach`],
//! injected — and asked *per call*, never cached, for the same reason
//! [`crate::fenced::Fence::me`] re-reads the doc: the WAN coming back is
//! precisely the event that must change the answer without a restart.
//!
//! The injection site is [`crate::node::Plane::reaching`], called by
//! `talebox::serve` on the plane it installs *before any service is
//! built* — `talebox::fed::Node` implements [`Reach`] over its own
//! down-sweep, and every [`crate::node::Plane::fence`] a carried service
//! takes carries it from there.
//!
//! The default is [`Everyone`], which says every node is up, so a stage
//! that was never handed the wire's knowledge stages nothing. Safe is the
//! right way for that wire to be missing, and it is what every dev binary
//! gets, since none of them installs a plane at all.
//!
//! One asymmetry in `Node`'s answer is load-bearing and lives there: a
//! peer that has not been *polled* yet reads as **reachable**, not as
//! down. A freshly rebooted stage that read the other way would journal
//! writes on behalf of an owner sitting there perfectly healthy.
//!
//! ## Where the writes go
//!
//! [`StageJournal`], which is [`client::journal::Journal`] — the same
//! append-only, fsync'd, `.part`-then-rename file the phones have used
//! since chapter 1, one per user. One format, one set of bugs, and a
//! reboot at a campsite with no power finds its writes exactly where a
//! phone finds its own.
//!
//! ## Coming home
//!
//! [`StageJournal::drain`] is [`client::demote::plan`] and
//! [`client::demote::execute`], unchanged. A returning corpse and a
//! returning stage are the same problem seen twice: a tail of writes made
//! while somebody else held the pen, replayed FIFO with per-resource
//! coalescing, landing as fast-forwards or as at most one conflict copy
//! per resource. `demote`'s module docs named this as its next consumer;
//! this is that consumer, and it adds exactly the one thing that module
//! said it would — *whose* writes are in the tail.
//!
//! **The trigger is `talebox::fed`'s**, off the down-sweep: a peer leaving
//! the down set is the WAN coming back, and that is when the drain runs.
//!
//! **And then it is delivered.** [`StageJournal::held`],
//! [`StageJournal::cargo`] and [`StageJournal::land`] are this journal's
//! end of [`client::union`] — the one verb that moves entries between
//! journals. The stage offers every (user, op) it holds, the owner names
//! what it lacks, the entries ride over, and the owner's answers ack them
//! off exactly as a phone's own socket would. That connection is the gap
//! this module used to name here and no longer has; `talebox::union` is
//! the transport, and it is the *general* verb rather than a stage-shaped
//! pipe, which is the whole point (`docs/talebox_implementation.md`, D2).
//!
//! **And not to everybody.** [`StageJournal::held_for`] and
//! [`StageJournal::cargo_for`] are the same two verbs asked by somebody who
//! is not the pen — a phone, at the campsite, offering to carry. A queue is
//! every camper's plaintext, so what it offers *that* asker is their own
//! entries plus the ones they may read, and the reading is answered by the
//! slepau that owns the pen (`common::node::Intake::readable`), never here.
//! Anna's private note does not ride John's pocket; it waits for the Pi.
//!
//! [`StageJournal::landed`] and [`StageJournal::sealed`] are the same
//! journal's end of the *other* direction, and they need no connection at
//! all: the owner's signed head says which ops it applied and how far it
//! has sealed, so a stage's queue empties on news that arrived by any path
//! — D3. A camper who came home through another door clears this box's
//! copy of their write without either of them ever meeting.
//!
//! And the drain plans against the truth: canon is `talebox::canon`, built
//! from the newest head the placement doc's owner signed and reassembled
//! through the pool's own recovery path, so a run the owner will take
//! cleanly is forecast as a fast-forward instead of as the conflict copy
//! every run used to be. Where that can't be read — no doc, no head, or a
//! blob this box doesn't hold — it degrades to "I don't know" and forecasts
//! the copy, which is the safe direction and was the only direction before
//! step 4. The owner decides either way: a forecast of a conflict copy that
//! the owner answers as a fast-forward costs a plan, not a note.

use std::{
	collections::{BTreeMap, HashSet},
	env, fmt, fs, io,
	path::{Path, PathBuf},
	sync::Arc,
	time::{SystemTime, UNIX_EPOCH},
};

use client::{
	demote::{self, Canon, Op, Replay, Replayed},
	journal::{Journal, Outcome},
	union::{duplicates, Carried, Held, Landing},
};
use log::{info, warn};

use crate::{
	federation::Doc,
	fenced::{check, Fenced},
};

/// The one switch. Anything but unset/`0`/`off`/`false`/`no` turns shared-
/// stage mode on, matching `talebox::update::channel_from_env`.
pub const STAGE_VAR: &str = "TALEBOX_STAGE";

// ── the decision ───────────────────────────────────────────────────────

/// What to do with one write. Three-valued, because "yes" and "no" were
/// the two answers that made the camping trip impossible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
	/// This node holds the pen (or nobody does). Chapter 2, byte for byte.
	Write,
	/// Taken on behalf of `owner`, which we cannot reach. Journal it, badge
	/// it, replay it — and do not, under any circumstance, publish a head
	/// for it.
	Staged { owner: String },
	/// Somebody else holds the pen and can be asked. Unchanged.
	Fenced(Fenced),
}

impl Verdict {
	pub fn is_staged(&self) -> bool { matches!(self, Self::Staged { .. }) }

	/// The node whose pen this write is waiting on, when it is waiting on
	/// one — for the journal's log line and the badge's sentence.
	pub fn owner(&self) -> Option<&str> {
		match self {
			Self::Write => None,
			Self::Staged { owner } => Some(owner),
			Self::Fenced(f) => Some(&f.owner),
		}
	}
}

/// Everything the verdict is made of, and nothing else — so [`decide`]
/// stays a function of its arguments and the tests can enumerate the
/// whole space.
pub struct Ask<'a> {
	/// The placement doc in force. `None` is a box that never joined a
	/// federation, and it fences nothing.
	pub doc: Option<&'a Doc>,
	pub dataset: &'a str,
	/// This node's name in that doc.
	pub me: &'a str,
	/// Does this request change anything? A read is served, always, by
	/// every posture — see [`crate::fenced`].
	pub write: bool,
	/// Does the write carry a client-minted op id, so the owner's dedupe
	/// can recognize it on replay? Only such a write can be staged; see
	/// the module docs.
	pub journaled: bool,
	/// Can the owner be reached right now? A reachable owner is asked, not
	/// staged for — staging past a live owner would be inventing a
	/// partition, and two writers on one dataset is the one failure this
	/// design exists to prevent.
	pub owner_reachable: bool,
	/// Has a human at this box elected shared-stage mode?
	pub enabled: bool,
}

/// The one decision. [`crate::fenced::Fence`] is its caller, and
/// [`crate::fenced::check`] is the half of it that predates this module —
/// called here rather than restated, so a stage and a fence can never
/// disagree about who owns what.
pub fn decide(ask: Ask) -> Verdict {
	let Err(fenced) = check(ask.doc, ask.dataset, ask.me, ask.write) else {
		return Verdict::Write;
	};
	if !ask.enabled || !ask.journaled || ask.owner_reachable {
		return Verdict::Fenced(fenced);
	}
	Verdict::Staged {
		owner: fenced.owner,
	}
}

// ── reachability, injected ─────────────────────────────────────────────

/// Who is answering right now. The wire's knowledge, reaching `common`
/// without `common` learning that `talebox` exists.
pub trait Reach: Send + Sync {
	/// Asked once per write, deliberately. Caching this is caching the
	/// partition, and the WAN coming back is the whole event.
	fn reachable(&self, node: &str) -> bool;
}

/// Nobody is down. The default, and what every box that was never handed
/// the wire's knowledge gets: a stage that stages nothing is a fence, and
/// a fence is the safe way to be missing a fact.
pub struct Everyone;

impl Reach for Everyone {
	fn reachable(&self, _node: &str) -> bool { true }
}

/// [`Stage::reaching`]'s wrapper, so a caller can hand over a closure
/// without declaring a type for it.
struct Asking<F>(F);

impl<F: Fn(&str) -> bool + Send + Sync> Reach for Asking<F> {
	fn reachable(&self, node: &str) -> bool { (self.0)(node) }
}

/// A box's standing posture: is it a stage, and who can it reach?
///
/// Cheap to clone and it caches no decision — the same contract
/// [`crate::fenced::Fence`] keeps, and for the same reason.
#[derive(Clone)]
pub struct Stage {
	enabled: bool,
	reach: Arc<dyn Reach>,
}

impl Default for Stage {
	fn default() -> Self { Self::off() }
}

impl fmt::Debug for Stage {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "Stage({})", if self.enabled { "on" } else { "off" })
	}
}

impl Stage {
	/// Not a stage. Every box, unless a human said otherwise.
	pub fn off() -> Self {
		Self {
			enabled: false,
			reach: Arc::new(Everyone),
		}
	}

	/// A stage, for tests and for a caller that already read the switch.
	pub fn on() -> Self {
		Self {
			enabled: true,
			reach: Arc::new(Everyone),
		}
	}

	/// Reads [`STAGE_VAR`], and says so out loud when it is on.
	///
	/// Loud because a box quietly accepting writes it has no authority for
	/// is the one thing about this feature a human must never discover by
	/// surprise. One line in a service's `build`.
	pub fn from_env() -> Self {
		let enabled = on_in_env();
		if enabled {
			warn!(
				"{STAGE_VAR} is on: this box is a SHARED STAGE. It will accept \
				 journaled writes for datasets owned by nodes it cannot reach, hold \
				 them on disk, serve them badged as provisional, and replay them to \
				 the owner on reconnect. It does not own those datasets, it will not \
				 publish heads for them, and nothing here is durable until the owner \
				 says so."
			);
		}
		Self {
			enabled,
			reach: Arc::new(Everyone),
		}
	}

	/// Hands over the wire's knowledge of who is down, as a closure — the
	/// shape a test reaches for.
	///
	/// The production wiring goes through [`Stage::with_reach`] instead,
	/// from [`crate::node::Plane::reaching`]: `talebox::fed::Node` already
	/// tracks who has gone silent, so it implements [`Reach`] itself rather
	/// than being wrapped in a closure that reads it.
	pub fn reaching<F>(mut self, reachable: F) -> Self
	where
		F: Fn(&str) -> bool + Send + Sync + 'static,
	{
		self.reach = Arc::new(Asking(reachable));
		self
	}

	/// The same, for a caller with a type of its own to answer with — which
	/// is what `talebox::fed::Node` is. [`crate::node::Plane::reaching`] is
	/// the one production caller.
	pub fn with_reach(mut self, reach: Arc<dyn Reach>) -> Self {
		self.reach = reach;
		self
	}

	pub fn enabled(&self) -> bool { self.enabled }

	pub fn reachable(&self, node: &str) -> bool { self.reach.reachable(node) }
}

// ── the journal of writes taken on somebody else's behalf ──────────────

/// Where a stage's accepted-on-behalf writes live: one
/// [`client::journal::Journal`] per user, under one directory.
///
/// **Per user, because a filename is the honest place for it.** The
/// journal's [`Op`] carries op id, base, resource, value and received-at
/// — everything the replay needs except *whose* write it is, which is the
/// one thing `client::demote` said a stage would add. Widening [`Op`]
/// would change a format four other things read; a directory listing
/// costs nothing and reads the same after a reboot.
///
/// Durability is the journal's, unchanged: append-only, one JSON record
/// per line, `sync_data` after **every** append, compaction through a
/// sibling temp file and a rename. A campsite Pi losing power mid-write
/// discards a torn final line and keeps the rest.
pub struct StageJournal {
	dir: PathBuf,
	users: BTreeMap<String, Journal>,
}

/// The file extension, so [`StageJournal::open`] can tell its own files
/// from a `.tmp` a killed compaction left behind.
const SUFFIX: &str = ".journal";

impl StageJournal {
	/// Opens the directory, replaying every journal already in it.
	///
	/// Reboot recovery is exactly this: the constructor. Nothing has to
	/// remember to call a recovery path, because there isn't one.
	pub fn open(dir: impl Into<PathBuf>) -> io::Result<Self> {
		let dir = dir.into();
		fs::create_dir_all(&dir)?;
		let mut users = BTreeMap::new();
		for entry in fs::read_dir(&dir)? {
			let path = entry?.path();
			let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
				continue;
			};
			let Some(user) = name.strip_suffix(SUFFIX) else {
				continue;
			};
			if !safe_name(user) {
				warn!("Stage journal '{name}' isn't a user name; leaving it alone.");
				continue;
			}
			users.insert(user.to_owned(), Journal::open(&path)?);
		}
		let held: usize = users.values().map(|j| j.pending_count()).sum();
		if held > 0 {
			info!(
				"Stage journal '{}': {held} write(s) held for {} user(s), waiting for \
				 an owner to come back.",
				dir.display(),
				users.len()
			);
		}
		Ok(Self { dir, users })
	}

	/// Takes one write on the owner's behalf, as it arrived.
	///
	/// `entry.op` is the client's, never minted here. A stage that mints its
	/// own ids has broken the only thing that makes a retried reunion
	/// produce one note instead of two — and the same goes for the author's
	/// signature, which is held verbatim or not at all: a stage signs
	/// nothing, because a stage wrote nothing.
	pub fn accept(&mut self, user: &str, entry: &Op) -> io::Result<()> {
		self.journal(user)?.push_op(entry)?;
		Ok(())
	}

	/// [`Self::accept`] from loose fields, stamping the arrival time — what
	/// a door has when a write comes off a socket.
	#[allow(clippy::too_many_arguments)]
	pub fn accept_write(
		&mut self,
		user: &str,
		op: &str,
		resource: &str,
		value: &str,
		base: Option<&str>,
		device: Option<&str>,
		sig: Option<&str>,
		queued_at: Option<u64>,
	) -> io::Result<()> {
		self.accept(user, &Op {
			op: op.into(),
			resource: resource.into(),
			value: value.into(),
			base: base.map(Into::into),
			// The author's clock when they wrote it, because that is what the
			// signature covers; ours only when nobody signed anything.
			queued_at: queued_at.unwrap_or_else(now_secs),
			device: device.map(Into::into),
			sig: sig.map(Into::into),
		})
	}

	/// Whether a resource has a staged write on it — what a read consults
	/// to badge an entry as provisional.
	pub fn is_pending(&self, user: &str, resource: &str) -> bool {
		self.users.get(user).is_some_and(|j| j.is_pending(resource))
	}

	/// Every resource this user has a staged write on, for a view that
	/// badges a whole list in one pass.
	pub fn pending(&self, user: &str) -> Vec<String> {
		self
			.users
			.get(user)
			.map(|j| j.pending_resources())
			.unwrap_or_default()
	}

	pub fn pending_count(&self) -> usize {
		self.users.values().map(|j| j.pending_count()).sum()
	}

	pub fn is_empty(&self) -> bool { self.pending_count() == 0 }

	/// Everyone with a journal here, in name order.
	pub fn users(&self) -> Vec<&str> { self.users.keys().map(String::as_str).collect() }

	/// One user's tail, FIFO across resources — the input
	/// [`client::demote::plan`] takes.
	pub fn tail(&self, user: &str) -> Vec<Op> {
		self
			.users
			.get(user)
			.map(|j| j.iter().cloned().collect())
			.unwrap_or_default()
	}

	/// What coming home would do, without doing any of it.
	///
	/// The screen that says "returning will make 3 conflict copies" reads
	/// this; so does the test that pins re-drain as
	/// [`Replay::Duplicate`](client::demote::Replay::Duplicate).
	pub fn plan<C: Canon + ?Sized>(&self, user: &str, canon: &C) -> Vec<Replay> {
		demote::plan(&self.tail(user), canon)
	}

	/// Coming home, for one user.
	///
	/// [`client::demote::execute`] against this user's own journal, which
	/// is both the tail and the queue: a run folds its resource's ops into
	/// the one write that carries them, under the *first* op's id and
	/// base, and the entry it rewrites is the entry it read. Running it
	/// twice queues one write, not two.
	///
	/// A [`Replay::Duplicate`](client::demote::Replay::Duplicate) is acked
	/// out of the journal here rather than left in it. Canon has the op —
	/// it said so — and an entry the drain will keep re-planning as a
	/// duplicate is a queue that never empties. That is the named test:
	/// **the stage's journal drains as `duplicate` on re-drain.**
	pub fn drain<C: Canon + ?Sized>(
		&mut self,
		user: &str,
		canon: &C,
	) -> io::Result<Replayed> {
		let plan = self.plan(user, canon);
		let journal = self.journal(user)?;
		let done = demote::execute(&plan, journal)?;
		for step in &plan {
			if let Replay::Duplicate(op) = step {
				journal.ack(op, Outcome::Duplicate, None)?;
			}
		}
		Ok(done)
	}

	// ── the union verb, this journal's end ───────────────────────────────

	/// Every entry under this directory, once, in the one order the offer
	/// and the cargo both walk.
	///
	/// FIFO within a user, users in name order. The order matters twice: it
	/// is the order [`Self::cargo`] will ship the entries in, and
	/// [`client::union::wanted`] caps a want list by taking the front of it,
	/// so an offer that reordered a queue would hand the owner the middle of
	/// somebody's run. One traversal for both halves, so they cannot drift.
	fn entries(&self) -> impl Iterator<Item = (&str, &Op)> {
		self
			.users
			.iter()
			.flat_map(|(user, journal)| journal.iter().map(move |entry| (user.as_str(), entry)))
	}

	/// **Every entry this stage holds, as (user, op)** — the offer, to an
	/// asker entitled to all of it.
	///
	/// **Unfiltered, and that is the node-to-node path on purpose.** The
	/// asker here is not a person: it is the doc-enrolled node that holds
	/// this dataset's pen, come to collect writes it is about to *apply*.
	/// There is no user to be the asker, so a per-user read-rights predicate
	/// has nothing to say — the authority check on that path is the doc's
	/// (`talebox::union` asks `pen_key` before it offers anything), and it
	/// happens before this is called. Making the filter mandatory would mean
	/// inventing a user for the pen and passing a predicate whose only
	/// honest production value is "yes", which is a checkbox rather than a
	/// check — and a checkbox is what people tick without reading.
	///
	/// **Anything whose asker is a person calls [`Self::held_for`].** That is
	/// the whole of the rule: a pocket is a person, the wire is the pen.
	pub fn held(&self) -> Vec<Held> {
		self
			.entries()
			.map(|(user, entry)| Held::new(user, &entry.op))
			.collect()
	}

	/// **The offer, filtered to what `asker` may be handed** — the same
	/// queue [`Self::held`] returns, minus everybody else's business.
	///
	/// The rule, once, and it is the only place it is written:
	///
	/// > An entry is offerable to `asker` **iff** it is `asker`'s own, **or**
	/// > `may_read` says `asker` may read its resource.
	///
	/// **The first clause is not a convenience.** A create carries `base:
	/// None` and names a resource nothing holds yet — it is the write that
	/// will *make* it — so a predicate built out of a real read (`chunk`'s is
	/// `DB::get_chunk(id, user)`) answers `false` for it, correctly, because
	/// there is nothing there to have rights over. Without the first clause a
	/// camper's own new note would be the one thing their own phone couldn't
	/// carry home. Whose write it is has always been a fact this journal keeps
	/// (it is the file name); rights are the question that needs asking.
	///
	/// **`may_read` is a pure closure, and this crate keeps it that way.** The
	/// answer belongs to the slepau that owns the pen — `common::node::Intake::readable`
	/// is the seam, `chunk::relay` is today's only implementor — and a stage
	/// that learned what a `chunks/<id>/value` is would be a second opinion
	/// about who may read one. It also means this filter is testable with a
	/// closure and no database, which is why the tests below exist at all.
	pub fn held_for(&self, asker: &str, may_read: impl Fn(&str) -> bool) -> Vec<Held> {
		self
			.entries()
			.filter(|&(user, entry)| offerable(asker, user, entry, &may_read))
			.map(|(user, entry)| Held::new(user, &entry.op))
			.collect()
	}

	/// **The entries the owner asked for**, in the order [`Self::held`]
	/// offered them.
	///
	/// Built by walking the journals and keeping what was wanted, never by
	/// looking each want up in turn: the queue's order *is* the run, and a
	/// cargo assembled in the order somebody asked would arrive with Anna's
	/// third edit in front of her first. See [`client::union`] on why the
	/// filter cannot tear a run — the only thing it removes is an op the
	/// owner has already applied.
	pub fn cargo(&self, want: &[Held]) -> Vec<Carried> { self.shipping(want, |_, _| true) }

	/// **The entries `asker` asked for, of the ones `asker` may have** — the
	/// cargo half of [`Self::held_for`], filtered by the same rule, again.
	///
	/// Again, and not "already": a want list is the *asker's* sentence, and an
	/// asker that names an op it was never offered must get nothing back. If
	/// this trusted the offer it handed out, the filter would be advice —
	/// enforced against a polite caller and against nobody else.
	///
	/// And it filters **entries**, which is where the plaintext is. A design
	/// that filtered a list of ids and shipped the values beside it would have
	/// leaked Anna's note while looking, in every log and every test, exactly
	/// like this one.
	pub fn cargo_for(
		&self,
		asker: &str,
		want: &[Held],
		may_read: impl Fn(&str) -> bool,
	) -> Vec<Carried> {
		self.shipping(want, |user, entry| offerable(asker, user, entry, &may_read))
	}

	/// The cargo both halves ship, walked once: queue order, wanted, and
	/// offerable.
	fn shipping(&self, want: &[Held], offer: impl Fn(&str, &Op) -> bool) -> Vec<Carried> {
		let wanted: HashSet<&Held> = want.iter().collect();
		self
			.entries()
			.filter(|&(user, entry)| {
				wanted.contains(&Held::new(user, &entry.op)) && offer(user, entry)
			})
			.map(|(user, entry)| Carried {
				user: user.to_owned(),
				entry: entry.clone(),
			})
			.collect()
	}

	/// **The owner spoke about a batch.** Returns how many entries left the
	/// queue.
	///
	/// One [`Landing`] with an outcome is [`Self::ack`] — the entry leaves,
	/// with or without a sequence to wait on, exactly as it does in a phone's
	/// journal. A landing with *no* outcome is a refusal, and it clears
	/// nothing: the write stays on this box's disk and in this box's pending
	/// count, where a human can see it. Dropping a camper's note because one
	/// error string came back is the silent loss promise 2 refuses, and it
	/// would be indistinguishable on disk from having delivered it.
	pub fn land(&mut self, landings: &[Landing]) -> io::Result<usize> {
		let mut cleared = 0;
		for landing in landings {
			let Some(outcome) = landing.outcome else {
				warn!(
					"The owner refused {}'s write {}: {}. It is still held here, \
					 unchanged \u{2014} nothing this box can do to it would be honest.",
					landing.user,
					landing.op,
					landing.why.as_deref().unwrap_or("no reason given")
				);
				continue;
			};
			if self
				.journal(&landing.user)?
				.ack(&landing.op, outcome, landing.seq)?
				.left_the_queue()
			{
				cleared += 1;
			}
		}
		Ok(cleared)
	}

	/// **A head is an ack.** Clears every entry this stage holds that the
	/// owner's signed head says it already applied, and returns how many
	/// left.
	///
	/// The other half of D3, and the half with no round trip in it: the ops
	/// come off `pool::head::Applied`, which the owner signed and this box
	/// verified before it ever got here, so a camper's write clears on a
	/// signature rather than on a pocket's say-so. `Duplicate` and no
	/// sequence, because that is what "the pen already had this" *is* — the
	/// same word [`client::union::duplicates`] uses for the same fact, so
	/// there is one path out of a journal and not two.
	///
	/// **Only ops we actually hold.** A head names what the pen applied for
	/// everybody, and most of those were never staged here; landing them
	/// blind would open a journal file for every user in the family on every
	/// head that arrives.
	pub fn landed(&mut self, applied: &[Held]) -> io::Result<usize> {
		let held: HashSet<Held> = self.held().into_iter().collect();
		let mine: Vec<Held> = applied
			.iter()
			.filter(|h| held.contains(h))
			.cloned()
			.collect();
		if mine.is_empty() {
			return Ok(0);
		}
		self.land(&duplicates(&mine))
	}

	/// **The owner sealed up to `seq`.** Retires everything in every user's
	/// awaiting-durable tail at or below it; returns how many entries left.
	///
	/// A stage's tail had no way to empty before this. An entry acked with a
	/// sequence leaves the queue and waits for the seal that covers it, and
	/// the only thing that ever said "sealed" was the *author's own socket*
	/// to the owner. A signed head is that sentence, from the one box
	/// entitled to say it, arriving on whatever path it arrived on.
	pub fn sealed(&mut self, seq: u64) -> io::Result<usize> {
		let mut gone = 0;
		for journal in self.users.values_mut() {
			gone += journal.sealed(seq)?;
		}
		Ok(gone)
	}

	/// The owner spoke about a staged write while the queue was draining:
	/// the entry leaves, exactly as it does in a phone's journal.
	pub fn ack(
		&mut self,
		user: &str,
		op: &str,
		outcome: Outcome,
		seq: Option<u64>,
	) -> io::Result<()> {
		self.journal(user)?.ack(op, outcome, seq)?;
		Ok(())
	}

	/// This user's journal, opened on first use.
	///
	/// A name that couldn't be a file name is an error, never a silent
	/// normalization: two users sharing one journal because their names
	/// collided after sanitizing would be one camper's notes replaying as
	/// another's.
	fn journal(&mut self, user: &str) -> io::Result<&mut Journal> {
		if !self.users.contains_key(user) {
			if !safe_name(user) {
				return Err(io::Error::new(
					io::ErrorKind::InvalidInput,
					format!("'{user}' can't name a stage journal file"),
				));
			}
			let journal = Journal::open(self.path_of(user))?;
			self.users.insert(user.to_owned(), journal);
		}
		Ok(self.users.get_mut(user).expect("just inserted"))
	}

	fn path_of(&self, user: &str) -> PathBuf { self.dir.join(format!("{user}{SUFFIX}")) }

	pub fn dir(&self) -> &Path { &self.dir }
}

/// **Whether one entry may be handed to one asker.** The rule
/// [`StageJournal::held_for`] states in prose, and the only expression of
/// it — the offer and the cargo call this same line, so the queue an asker
/// is shown and the queue they can collect cannot come apart.
fn offerable(
	asker: &str,
	user: &str,
	entry: &Op,
	may_read: &impl Fn(&str) -> bool,
) -> bool {
	user == asker || may_read(&entry.resource)
}

/// Has a human elected shared-stage mode on this box?
///
/// [`Stage::from_env`] answers the same question and shouts about it; this
/// is for the callers that need the fact without the sermon — chiefly
/// `pool::head::Pen`'s wiring, which sets the pen once per doc delivery and
/// would otherwise reprint the warning every twenty seconds.
pub fn on_in_env() -> bool { enabled_in(env::var(STAGE_VAR).ok().as_deref()) }

/// The switch's grammar, kept apart from the environment so a test can say
/// what it means without racing every other test in the process.
fn enabled_in(set: Option<&str>) -> bool {
	match set {
		Some(v) => !matches!(v.trim(), "" | "0" | "off" | "false" | "no"),
		None => false,
	}
}

/// A user name that is also a safe file name — the grammar `REGEX_USERNAME`
/// already enforces, checked here so this module doesn't depend on a regex
/// compiled from `config/regex.toml` to stay safe on disk.
fn safe_name(user: &str) -> bool {
	(1..=32).contains(&user.len())
		&& user
			.bytes()
			.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn now_secs() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0)
}

#[cfg(test)]
mod tests;
