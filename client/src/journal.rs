//! The write journal: every write lands here first, always. Online is
//! just a journal that drains instantly.
//!
//! Append-only files, one JSON record per line, fsync'd after **every**
//! append — real files, real fsync, so the browser-storage eviction
//! problem never gets to exist.
//!
//! Record kinds: a full [`Entry`] (`Put`), a tombstone (`Ack`, carrying
//! the op + [`Outcome`]), and the two the awaiting-durable tail needs
//! (`Durable`, `Sealed`). Replay is "last `Put` per op wins, an `Ack`
//! removes that op", which is what makes a coalescing push just another
//! `Put` under the same op id.
//!
//! # One struct, four situations
//!
//! A [`Journal`] is a **directory** of those files, one per author: a
//! private `Log` for what this device queued itself, and one for each
//! other person whose writes it is holding. Stage, client outbox, ex-owner
//! and owner intake stop being roles — they are this one struct with a
//! different mix of the two (`docs/talebox_implementation.md`,
//! Abstraction 1). A phone has only its own; a Pi in a glovebox at a
//! campsite has only other people's; a node that lost a pen has the tail it
//! owes whoever took it; a pocket carrying a friend's note home has both.
//!
//! The two halves never mix, and that is structural rather than checked:
//! coalescing folds a resource's run and **re-signs** it as this device,
//! which is right for forty keystrokes on one note and is forgery on
//! anybody else's write. Only `mine` is ever coalesced into; a carried
//! entry arrives whole through [`Journal::accept`], keeps its author's
//! proof verbatim or none at all, and is counted apart
//! ([`Journal::carried_count`], never [`Journal::pending_count`]) because a
//! write John is carrying for Anna is not John's promise.
//!
//! # The awaiting-durable tail
//!
//! An owner's `Ok` outcome can carry a **sequence**: the snapshot the
//! write will be sealed under (`common::init::backup::pending_seq`).
//! When it does, the entry doesn't vanish at ack — it moves to the tail
//! and leaves when [`Journal::sealed`] is told the node reached that
//! sequence. An outcome with no sequence clears at once, exactly as it
//! always did: a node that doesn't seal has nothing to wait for.
//!
//! None of this changes the UX. [`Journal::pending_count`] and
//! [`Journal::pending_resources`] count the *queue* only, so the grey
//! check still fills at ack; the tail is the honesty behind it.
//!
//! Re-draining the tail after a crash is harmless while chunk still
//! remembers the ops: they go back over the wire, its op-id dedupe answers
//! `duplicate` with the sequence it recorded the first time, and the tail
//! clears when that sequence seals. [`Journal::next_redrain`] hands out
//! only the entries this process read off disk, so a live reconnect
//! doesn't re-send what it already knows about — and names the window
//! where the dedupe has already forgotten them.
//!
//! # Coming home
//!
//! [`Journal::drain`] is [`crate::demote::plan`] and
//! `demote::execute` over one author's log. A returning corpse and
//! a returning stage are the same problem seen twice: a tail of writes made
//! while somebody else held the pen, replayed FIFO with per-resource
//! coalescing, landing as fast-forwards or as at most one conflict copy per
//! resource. What a directory adds is the one thing `demote` said it would
//! need — *whose* writes are in the tail.
//!
//! The plan is against the truth, not against a shrug: canon is
//! `talebox::canon`, built from the newest head the placement doc's owner
//! signed and reassembled through the pool's own recovery path, so a run
//! the owner will take cleanly is forecast as a fast-forward instead of as
//! the conflict copy every run used to be. Where that can't be read — no
//! doc, no head, or a blob this box doesn't hold — it degrades to "I don't
//! know" and forecasts the copy, which is the safe direction. The owner
//! decides either way: a forecast of a conflict copy that the owner answers
//! as a fast-forward costs a plan, not a note.
//!
//! # And then it is delivered
//!
//! [`Journal::held`], [`Journal::cargo`] and [`Journal::land`] are this
//! journal's end of [`crate::union`] — the one verb that moves entries
//! *between* journals. The carrier offers every (user, op) it holds, the
//! owner names what it lacks, the entries ride over, and the owner's
//! answers ack them off exactly as the author's own socket would. The
//! transport is `talebox::union`, and it is the *general* verb rather than
//! a stage-shaped pipe, which is the whole point (D2).
//!
//! **And not to everybody.** [`Journal::held_for`] and
//! [`Journal::cargo_for`] are the same two verbs asked by somebody who is
//! not the pen — a phone, at the campsite, offering to carry. A queue is
//! every camper's plaintext, so what it offers *that* asker is their own
//! entries plus the ones they may read, and the reading is answered by the
//! slepau that owns the pen (`common::node::Intake::readable`), never here.
//! Anna's private note does not ride John's pocket; it waits for the Pi.
//!
//! [`Journal::landed`] and [`Journal::sealed`] are the same journal's end
//! of the *other* direction, and they need no connection at all: the
//! owner's signed head says which ops it applied and how far it has sealed,
//! so a queue empties on news that arrived by any path — D3. A camper who
//! came home through another door clears the campsite's copy of their write
//! without the two boxes ever meeting.

use std::{
	collections::{BTreeMap, HashSet},
	fs::{self, File, OpenOptions},
	io::{self, BufRead, BufReader, Write},
	path::{Path, PathBuf},
	sync::Arc,
	time::{SystemTime, UNIX_EPOCH},
};

use log::{debug, info, warn};
use serde::{Deserialize, Serialize};

use crate::{
	demote::{self, Canon, Replay, Replayed},
	proto::mint_op,
	secret::{self, DeviceKey},
	union::{Carried, Held, Landing, duplicates},
};

/// Dead records have to outnumber the live ones *and* pass this before we
/// rewrite the file. "More than a handful": small enough that a phone's
/// journal never carries much garbage, big enough that a drain of a few
/// writes doesn't rewrite anything.
const COMPACT_MIN_DEAD: usize = 8;

/// How many acked ops may sit in the awaiting-durable tail.
///
/// The tail drains on every seal (seconds, on a node that pools), so this
/// is a bound on pathology, not on normal life: a client writing hard
/// against a node whose seal loop has died. Dropping the oldest costs
/// nothing anybody can see — the write itself landed and was acked; all
/// that is lost is our wait for the confirmation it was sealed.
///
/// The cap holds on disk too: [`replay`] trims the tail per record, the
/// same drop in the same order the running log made, so a reopen never
/// rebuilds a tail past it and never re-drains what was let go. No record
/// says "trimmed" — one could tear, or never be written between the trim
/// and a crash, and the cap would be back to a rumour (CLIENT-3).
///
/// Chunk's dedupe ring is the same 256 per user (`chunk::db::ops::RING_SIZE`);
/// the two are coupled — see [`Journal::next_redrain`].
const AWAITING_MAX: usize = 256;

/// What an entry signature covers, prefixed to the fields so these bytes
/// can never verify as a head, a doc, a release, a blob or a wire
/// handshake. Same shape as every other signature in the tree
/// (`pool::head::Head::signing_payload`): domain string, then each field
/// length-prefixed so no two different entries can produce the same bytes
/// by concatenation.
pub const ENTRY_DOMAIN: &[u8] = b"talebox-entry-v1";

/// One queued write.
///
/// Immutable, op-id'd, and — once a device has a key — **self-verifying**:
/// the entry says which device wrote it and proves it, so it no longer
/// needs the socket it arrived on to vouch for it. That is the whole
/// point: a fact anyone may carry (`docs/talebox_implementation.md`, D1).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Entry {
	/// Client-minted op id (see `proto::mint_op`)
	pub op: String,
	/// e.g. "chunks/babab_dabab/value"
	pub resource: String,
	pub value: String,
	/// The `value_hash` this write was made against; `None` = a create
	pub base: Option<String>,
	/// Unix seconds
	pub queued_at: u64,

	/// The public half of the [`DeviceKey`] that signed this, hex.
	///
	/// Absent on everything queued before this device had a key, and on
	/// every replayed entry whose value has since been folded — a signature
	/// covers a value, so a coalesced run is not the thing that was signed.
	/// Defaulted and skipped, so a journal written by either build reads in
	/// the other.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub device: Option<String>,
	/// The signature over [`Entry::signing_payload`], hex.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub sig: Option<String>,
}

impl Entry {
	/// `talebox-entry-v1 ‖ device ‖ op ‖ resource ‖ value ‖ base ‖ queued_at`,
	/// each string length-prefixed.
	///
	/// The device is *in* the payload, so a signature can't be lifted onto
	/// another device's name; `base` carries a presence byte, because "a
	/// create" and "an edit against the empty version" are different writes.
	pub fn signing_payload(&self, device: &str) -> Vec<u8> {
		let mut out = Vec::with_capacity(
			ENTRY_DOMAIN.len() + 64 + self.resource.len() + self.value.len(),
		);
		out.extend_from_slice(ENTRY_DOMAIN);
		let mut push = |v: &str| {
			out.extend_from_slice(&(v.len() as u32).to_le_bytes());
			out.extend_from_slice(v.as_bytes());
		};
		push(device);
		push(&self.op);
		push(&self.resource);
		push(&self.value);
		match &self.base {
			Some(base) => {
				out.push(1);
				out.extend_from_slice(&(base.len() as u32).to_le_bytes());
				out.extend_from_slice(base.as_bytes());
			},
			None => out.push(0),
		}
		out.extend_from_slice(&self.queued_at.to_le_bytes());
		out
	}

	/// Signs this entry as `key`'s device, replacing whatever was there.
	pub fn sign(&mut self, key: &DeviceKey) {
		let sig = key.sign(&self.signing_payload(key.public()));
		self.device = Some(key.public().to_owned());
		self.sig = Some(sig);
	}

	/// Drops the signature: what a caller does when it changes the value
	/// under someone else's name (a stage folding a run, a replay rewriting
	/// a resource). An entry with a signature that doesn't cover it would be
	/// worse than an unsigned one.
	pub fn unsign(&mut self) {
		self.device = None;
		self.sig = None;
	}

	/// **The device that wrote this, if the entry proves it.**
	///
	/// The one question a reader of a carried entry asks. Unsigned is
	/// `None`; so is a signature that doesn't verify — there is no third
	/// answer, and no error to log-and-continue past. Who that device
	/// *belongs* to is auth's registry to say, never this crate's.
	pub fn signed_by(&self) -> Option<&str> {
		let (device, sig) = (self.device.as_deref()?, self.sig.as_deref()?);
		secret::verify(device, &self.signing_payload(device), sig).then_some(device)
	}
}

/// What the owner did with a queued write. Every variant is the write
/// *landing* — a conflict copy is the write landing, as a copy.
///
/// What decides how long the entry stays is the **sequence** beside it,
/// not the variant (see [`Journal::ack`]): chapter 2 upgrades the meaning
/// of that sequence from "sealed locally" to "K replicas hold it" and
/// nothing here moves.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
	Applied,
	Created,
	Conflict,
	Duplicate,
	/// Client-side only, never sent by an owner: the entry left the queue
	/// without landing under *this* op — the client re-minted a taken id and
	/// re-queued the write under a fresh one, a reunion folded it into the
	/// head of its run ([`Journal::drain`]), or a carrier let it go for room.
	Dropped,
}

/// A line of the journal file.
#[derive(Serialize, Deserialize, Clone, Debug)]
enum Record {
	/// A queued write; supersedes any earlier `Put` with the same op
	Put(Entry),
	/// The owner spoke and had nothing durable to promise, so the op
	/// leaves for good — whatever the outcome
	Ack { op: String, outcome: Outcome },
	/// The owner acked under a snapshot sequence: the op leaves the queue
	/// for the awaiting-durable tail. Repeats keep the highest sequence.
	Durable { op: String, seq: u64 },
	/// The node sealed up to here; everything in the tail at or below it
	/// is durable and gone.
	Sealed { seq: u64 },
}

/// One op in the awaiting-durable tail.
struct Waiting {
	/// Kept whole so a restart can re-drain it. Compaction writes one
	/// record per op, and [`AWAITING_MAX`] bounds how many there are.
	entry: Entry,
	/// The highest sequence the owner has acked this op under
	seq: u64,
	/// Read off disk rather than acked in this process's lifetime, so
	/// nobody here has seen the owner say so. Runtime only, like
	/// [`Journal::sent`]: re-draining is a crash-recovery move.
	redrain: bool,
}

/// What an [`Journal::ack`] did with the op — the caller decides what to
/// tell the app from this, and an entry that only moved along the tail is
/// not news.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acked {
	/// Not ours: a duplicate ack, or an op we never queued
	Unknown,
	/// The op left the journal for good
	Cleared,
	/// The op left the queue for the awaiting-durable tail, at this
	/// sequence
	Awaiting(u64),
	/// The op was already in the tail (a re-drain being answered); its
	/// sequence is now this
	StillAwaiting(u64),
}

impl Acked {
	/// Whether this ack is the one the app should hear about: the op left
	/// the queue, so a grey check somewhere just filled.
	pub fn left_the_queue(&self) -> bool {
		matches!(self, Self::Cleared | Self::Awaiting(_))
	}
}

/// **Everything that stores writes is a Journal** — a directory of `Log`s,
/// one per author, in the four situations the module docs list.
///
/// Opening it *is* the recovery path: a campsite Pi that lost power finds
/// its writes by construction, because nothing has to remember to call one.
pub struct Journal {
	dir: PathBuf,
	/// Signs what this device queues. `None` on a box that mints nothing.
	device: Option<Arc<DeviceKey>>,
	/// The one storage knob (D7 of the ladder — see [`Self::with_quota`]).
	/// `None` is unlimited, which is every server and every test that
	/// doesn't ask.
	quota: Option<u64>,
	/// This device's own queue. `None` on a box that only ever holds other
	/// people's writes — a shared stage, an ex-owner's tail.
	///
	/// **Apart from `theirs` structurally, and that is the whole of it.**
	/// [`Log::push_at`] coalesces on `resource` alone and re-signs what it
	/// folds, so if a carried entry could share this queue, John typing on a
	/// note Anna also edited would silently rewrite her write and sign it as
	/// his. Keeping the two apart is what makes that unrepresentable rather
	/// than checked.
	mine: Option<Log>,
	/// Who `mine`'s entries belong to, when this device knows. Learned at
	/// login, so it can be `None` while the queue is not.
	me: Option<String>,
	/// Everybody else's, by author.
	///
	/// **Per author, because a file name is the honest place for it.** An
	/// [`Entry`] carries op id, base, resource, value and queued-at —
	/// everything a replay needs except *whose* write it is. Widening it
	/// would change a format four other things read; a directory listing
	/// costs nothing and reads the same after a reboot.
	theirs: BTreeMap<String, Log>,
}

/// The extension a carried author's log wears, so [`Journal::open`] can
/// tell its own files from a `.tmp` a killed compaction left behind.
const SUFFIX: &str = ".journal";

/// This device's own queue, whatever its user turns out to be called.
///
/// A fixed name because a device has to queue its own writes before it
/// knows whose they are — offline first boot, with the name arriving at
/// login — and a queue that waited for a name would be a write lost to a
/// lock screen. The leading dot is what keeps it safe: [`safe_name`]
/// refuses it, so no camper's file can ever be this one.
const MINE: &str = ".mine.journal";

impl Journal {
	/// Opens (or creates) the directory, replaying every log already in it.
	pub fn open(dir: impl Into<PathBuf>) -> io::Result<Self> {
		let dir = dir.into();
		fs::create_dir_all(&dir)?;
		let (mut mine, mut theirs) = (None, BTreeMap::new());
		for entry in fs::read_dir(&dir)? {
			let path = entry?.path();
			let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
				continue;
			};
			if name == MINE {
				mine = Some(Log::open(&path)?);
				continue;
			}
			let Some(user) = name.strip_suffix(SUFFIX) else {
				continue;
			};
			if !safe_name(user) {
				warn!("Journal '{name}' isn't a user name; leaving it alone.");
				continue;
			}
			theirs.insert(user.to_owned(), Log::open(&path)?);
		}
		let journal = Self {
			dir,
			device: None,
			quota: None,
			mine,
			me: None,
			theirs,
		};
		let held = journal.carried_count();
		if held > 0 {
			info!(
				"Journal '{}': {held} write(s) held for {} other author(s), waiting \
				 for an owner to come back.",
				journal.dir.display(),
				journal.theirs.len()
			);
		}
		Ok(journal)
	}

	/// Signs everything this device queues from here on.
	///
	/// Builder form, for the one line an app writes at startup:
	/// `Journal::open(dir)?.signed_by(device)`.
	pub fn signed_by(mut self, device: Arc<DeviceKey>) -> Self {
		self.device = Some(device);
		self
	}

	/// Whose the writes in `mine` are. Not a constructor argument: the name
	/// arrives at login, which is after the queue.
	pub fn as_user(mut self, me: impl Into<String>) -> Self {
		self.name(me);
		self
	}

	/// The same fact, on a journal that is already running. The session owns
	/// it by the time whoami answers, and a name is no reason to reopen a
	/// directory.
	pub fn name(&mut self, me: impl Into<String>) { self.me = Some(me.into()); }

	/// **The eviction ladder's one knob**: how many bytes of queued writes
	/// this journal may hold, across every author.
	///
	/// The ladder is structural, not weighted ("the day an eviction
	/// heuristic can outbid an unacked write is the day promise 2 dies"):
	///
	/// - **own unacked writes are never evicted** — nothing here walks
	///   `mine` to make room. Quota pressure refuses *new* writes instead,
	///   visibly, with an error a grey check can explain;
	/// - **carried entries evict first**, oldest first — best-effort by
	///   contract, and they never counted toward anyone's durability;
	/// - the awaiting-durable tail stays bounded by [`AWAITING_MAX`], as
	///   it always was.
	pub fn with_quota(mut self, bytes: u64) -> Self {
		self.quota = Some(bytes);
		self
	}

	/// The device this journal signs as, if any (hex public key).
	pub fn device(&self) -> Option<&str> { self.device.as_deref().map(DeviceKey::public) }

	/// The device key itself, for the one caller that has to open envelopes
	/// addressed to it ([`crate::pocket::Pocket::open_mine`]).
	pub fn device_key(&self) -> Option<&Arc<DeviceKey>> { self.device.as_ref() }

	/// Who `mine` belongs to, if this device has been told.
	pub fn me(&self) -> Option<&str> { self.me.as_deref() }

	/// This device's own queue, opened on first use.
	pub(crate) fn mine(&mut self) -> io::Result<&mut Log> {
		if self.mine.is_none() {
			self.mine = Some(Log::open(self.dir.join(MINE))?);
		}
		Ok(self.mine.as_mut().expect("just opened"))
	}

	/// `user`'s log, opened on first use — `mine`, when that user is us and
	/// nothing was already carried under their name.
	///
	/// A name that couldn't be a file name is an error, never a silent
	/// normalization: two users sharing one log because their names collided
	/// after sanitizing would be one camper's notes replaying as another's.
	pub(crate) fn log(&mut self, user: &str) -> io::Result<&mut Log> {
		if self.me.as_deref() == Some(user) && !self.theirs.contains_key(user) {
			return self.mine();
		}
		if !self.theirs.contains_key(user) {
			if !safe_name(user) {
				return Err(io::Error::new(
					io::ErrorKind::InvalidInput,
					format!("'{user}' can't name a journal file"),
				));
			}
			let log = Log::open(self.dir.join(format!("{user}{SUFFIX}")))?;
			self.theirs.insert(user.to_owned(), log);
		}
		Ok(self.theirs.get_mut(user).expect("just inserted"))
	}

	/// The same to read, and `None` rather than an error: a question about a
	/// user who never wrote here has an answer, and it is "nothing".
	fn log_of(&self, user: &str) -> Option<&Log> {
		match self.theirs.get(user) {
			Some(log) => Some(log),
			None if self.me.as_deref() == Some(user) => self.mine.as_ref(),
			None => None,
		}
	}

	/// Every log here under the name its entries belong to, in name order —
	/// because [`Self::held`] and [`Self::cargo`] both walk this and
	/// [`crate::union::wanted`] caps a want list by taking the front of it, so
	/// an offer that reordered a queue would hand the owner the middle of
	/// somebody's run.
	///
	/// **A device that hasn't been told its name offers nothing of its own.**
	/// Those writes go home the way they always have, down an authenticated
	/// socket that attributes them from the token; an entry offered under a
	/// name nobody vouched for is one the owner would have to guess about.
	fn logs(&self) -> Vec<(&str, &Log)> {
		let mut logs: Vec<(&str, &Log)> = self
			.theirs
			.iter()
			.map(|(user, log)| (user.as_str(), log))
			.collect();
		if let (Some(me), Some(mine)) = (self.me.as_deref(), self.mine.as_ref()) {
			logs.insert(logs.partition_point(|(user, _)| *user < me), (me, mine));
		}
		logs
	}

	/// Every entry here, once, in the one order the offer and the cargo both
	/// walk: FIFO within an author, authors in name order. One traversal for
	/// both halves, so they cannot drift.
	fn entries(&self) -> impl Iterator<Item = (&str, &Entry)> {
		self
			.logs()
			.into_iter()
			.flat_map(|(user, log)| log.iter().map(move |entry| (user, entry)))
	}

	// ── what this device queued itself ───────────────────────────────────

	/// Queues a write, coalescing with a pending, not-yet-sent entry for the
	/// same resource. Returns the op id the write will travel under.
	pub fn push(
		&mut self,
		resource: &str,
		value: &str,
		base: Option<&str>,
	) -> io::Result<String> {
		let now = self.mine()?.now();
		self.push_at(resource, value, base, now)
	}

	/// [`Self::push`] with the clock supplied, for callers (and tests) that
	/// need a deterministic `queued_at`.
	pub fn push_at(
		&mut self,
		resource: &str,
		value: &str,
		base: Option<&str>,
		queued_at: u64,
	) -> io::Result<String> {
		// The quota, before the disk: a coalescing edit replaces its pending
		// entry, so what it *adds* is the difference — charging the full cost
		// would refuse the one write a full queue can always afford, editing
		// what is already in it.
		if let Some(quota) = self.quota {
			let replacing = self
				.mine
				.as_ref()
				.map_or(0, |mine| mine.queued_cost(resource));
			let adding = entry_cost_of(resource, value).saturating_sub(replacing);
			let over = (self.held_bytes() + adding).saturating_sub(quota);
			if over > 0 {
				// Carried entries go first — best-effort by contract — and this
				// device's own queue is refused, never trimmed.
				self.evict_carried(over)?;
			}
			if self.held_bytes() + adding > quota {
				// `StorageFull`, not `Other`: this is *no room*, and a caller
				// has to be able to tell it from a disk that broke. dacru's
				// mount turns a refusal here into an errno for the kernel, and
				// while this came back as a plain `Other` the only way to catch
				// it was to call every `Other` from anywhere ENOSPC — so an
				// unrelated IO error was reported to the program as "disk full".
				return Err(io::Error::new(
					io::ErrorKind::StorageFull,
					"Your queue is full. Nothing was written \u{2014} reconnect so it \
					 can drain, or raise the budget.",
				));
			}
		}
		// Cloned out first so the log below can be borrowed mutably; an `Arc`
		// clone, not a key copy.
		let device = self.device.clone();
		self
			.mine()?
			.push_at(resource, value, base, queued_at, device.as_ref())
	}

	/// One of this device's own writes under an op id it already holds —
	/// `Log::push_op`. Somebody else's is [`Self::accept`].
	pub fn push_op(&mut self, entry: &Entry) -> io::Result<bool> {
		self.mine()?.push_op(entry)
	}

	pub fn iter(&self) -> impl Iterator<Item = &Entry> {
		self.mine.iter().flat_map(Log::iter)
	}

	pub fn next_unsent(&self) -> Option<&Entry> { self.mine.as_ref()?.next_unsent() }

	pub fn mark_sent(&mut self, op: &str) {
		if let Some(mine) = &mut self.mine {
			mine.mark_sent(op);
		}
	}

	pub fn reset_sent(&mut self) {
		if let Some(mine) = &mut self.mine {
			mine.reset_sent();
		}
	}

	/// Un-marks one op: its reply never came, so it goes again.
	pub fn clear_sent(&mut self, op: &str) {
		if let Some(mine) = &mut self.mine {
			mine.clear_sent(op);
		}
	}

	pub fn is_sent(&self, op: &str) -> bool {
		self.mine.as_ref().is_some_and(|l| l.is_sent(op))
	}

	/// The owner spoke about one of this device's own ops. A device that has
	/// queued nothing has nothing to ack, which is [`Acked::Unknown`].
	pub fn ack(
		&mut self,
		op: &str,
		outcome: Outcome,
		seq: Option<u64>,
	) -> io::Result<Acked> {
		match &mut self.mine {
			Some(mine) => mine.ack(op, outcome, seq),
			None => Ok(Acked::Unknown),
		}
	}

	pub fn awaiting_count(&self) -> usize {
		self.mine.as_ref().map_or(0, Log::awaiting_count)
	}

	pub fn awaiting_seq(&self) -> Option<u64> { self.mine.as_ref()?.awaiting_seq() }

	pub fn awaiting(&self) -> impl Iterator<Item = &Entry> {
		self.mine.iter().flat_map(Log::awaiting)
	}

	/// The oldest tail entry this process read off disk and hasn't sent —
	/// what a crash left acked but not yet known to be sealed, going back
	/// over the wire for the owner's op-id dedupe to answer `duplicate`
	/// with the sequence it recorded.
	///
	/// **While the owner still remembers the op.** That dedupe is chunk's
	/// ring of the last 256 ops per *user* (`chunk::db::ops::RING_SIZE`),
	/// not per device, and [`AWAITING_MAX`] is the same 256: a tail this
	/// full plus one write from this person's other phone has already
	/// pushed the oldest tail op out of the ring, and so has any stretch of
	/// 256 writes of theirs between the ack and the re-drain. A resend the
	/// owner has forgotten lands as a fresh write: a create meets `IdTaken`
	/// and stays in the tail unanswered (`conn::remint` re-queues from the
	/// queue, not from here), an edit's base is stale and mints a conflict
	/// copy of content that already landed. Visible, never a silent loss —
	/// but a double landing (CLIENT-7), named rather than redesigned; the
	/// `redrain_past_the_ring` cell in docs/matrix.md pins each half.
	pub fn next_redrain(&self) -> Option<&Entry> { self.mine.as_ref()?.next_redrain() }

	/// **How many writes of this device's own are still queued.**
	///
	/// The grey check on somebody's screen, and it counts `mine` and nothing
	/// else — a write John is carrying for Anna is not John's promise, and
	/// inflating his count with it would be a lie his own phone told him.
	/// [`Self::carried_count`] is where those are counted, and so are
	/// [`Self::is_pending`] and [`Self::pending_resources`].
	pub fn pending_count(&self) -> usize {
		self.mine.as_ref().map_or(0, Log::pending_count)
	}

	pub fn is_pending(&self, resource: &str) -> bool {
		self.mine.as_ref().is_some_and(|l| l.is_pending(resource))
	}

	pub fn pending_resources(&self) -> Vec<String> {
		self
			.mine
			.as_ref()
			.map(Log::pending_resources)
			.unwrap_or_default()
	}

	/// Whether **anything** is queued here, ours or anybody's. The
	/// awaiting-durable tail is not part of it: those writes landed, and the
	/// UI already said so.
	pub fn is_empty(&self) -> bool {
		self
			.mine
			.iter()
			.chain(self.theirs.values())
			.all(Log::is_empty)
	}

	// ── what it holds for other people ───────────────────────────────────

	/// **How many writes this box is holding for other people.** Not a
	/// promise this device made — a promise it is carrying.
	pub fn carried_count(&self) -> usize {
		self.theirs.values().map(Log::pending_count).sum()
	}

	/// Queued bytes across every author here — what the quota compares
	/// against. The awaiting-durable tail isn't in it: those writes landed,
	/// and [`AWAITING_MAX`] already bounds them.
	pub fn held_bytes(&self) -> u64 {
		self
			.mine
			.iter()
			.chain(self.theirs.values())
			.map(Log::pending_bytes)
			.sum()
	}

	/// Drops carried entries, oldest first, until `need` bytes are freed or
	/// there is nothing carried left to drop. Only `theirs` — by the shape
	/// of the loop, this device's own queue cannot be evicted.
	fn evict_carried(&mut self, need: u64) -> io::Result<()> {
		let mut oldest: Vec<(u64, String, String, u64)> = self
			.theirs
			.iter()
			.flat_map(|(user, log)| {
				log.iter().map(move |entry| {
					(
						entry.queued_at,
						user.clone(),
						entry.op.clone(),
						entry_cost(entry),
					)
				})
			})
			.collect();
		oldest.sort();
		let mut freed = 0;
		for (_, user, op, cost) in oldest {
			if freed >= need {
				break;
			}
			warn!(
				"Dropping {user}'s carried write {op} for room. Best-effort by \
				 contract: it never counted toward their durability, and it still \
				 exists wherever it was picked up from."
			);
			self.log(&user)?.ack(&op, Outcome::Dropped, None)?;
			freed += cost;
		}
		Ok(())
	}

	/// Whether a write is held for `user` on `resource` — what a read at a
	/// stage consults to badge an entry as provisional.
	pub fn carries(&self, user: &str, resource: &str) -> bool {
		self.log_of(user).is_some_and(|l| l.is_pending(resource))
	}

	/// Every resource `user` has a write held on here, for a view that badges
	/// a whole list in one pass.
	pub fn carried(&self, user: &str) -> Vec<String> {
		self
			.log_of(user)
			.map(Log::pending_resources)
			.unwrap_or_default()
	}

	/// Everyone with a log here, in name order.
	pub fn users(&self) -> Vec<&str> {
		self.logs().into_iter().map(|(user, _)| user).collect()
	}

	/// One user's tail, FIFO across resources — the input [`demote::plan`]
	/// takes.
	pub fn tail(&self, user: &str) -> Vec<Entry> {
		self
			.log_of(user)
			.map(|l| l.iter().cloned().collect())
			.unwrap_or_default()
	}

	/// Takes one write on somebody else's behalf, as it arrived.
	///
	/// `entry.op` is the author's, never minted here. A carrier that mints
	/// ids of its own has broken the only thing that makes a retried reunion
	/// produce one note instead of two — and the same goes for the author's
	/// signature, which is held verbatim or not at all: a stage signs
	/// nothing, because a stage wrote nothing.
	///
	/// A quota'd journal that is full **refuses** a carried entry rather
	/// than evicting anything for it: carrying is best-effort, and churning
	/// one camper's write out for another's is motion, not room. The entry
	/// stays wherever it was offered from — refusal at this rung never
	/// loses anything, by the same contract as a pen's.
	pub fn accept(&mut self, user: &str, entry: &Entry) -> io::Result<()> {
		if let Some(quota) = self.quota {
			if self.held_bytes() + entry_cost(entry) > quota {
				// No room, and typed as such — the same no [`Self::push_at`]
				// raises, so a caller has one kind to recognise
				return Err(io::Error::new(
					io::ErrorKind::StorageFull,
					"The pocket is full; carrying no more. Nothing was taken.",
				));
			}
		}
		self.log(user)?.push_op(entry)?;
		Ok(())
	}

	/// [`Self::accept`] from loose fields, stamping the arrival time — what a
	/// door has when a write comes off a socket.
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
		self.accept(user, &Entry {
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

	/// The owner spoke about a write held for `user`: the entry leaves,
	/// exactly as it does in this device's own queue.
	pub fn ack_for(
		&mut self,
		user: &str,
		op: &str,
		outcome: Outcome,
		seq: Option<u64>,
	) -> io::Result<()> {
		self.log(user)?.ack(op, outcome, seq)?;
		Ok(())
	}

	// ── coming home ──────────────────────────────────────────────────────

	/// What coming home would do, without doing any of it.
	///
	/// The screen that says "returning will make 3 conflict copies" reads
	/// this; so does the test that pins re-drain as [`Replay::Duplicate`].
	pub fn plan<C: Canon + ?Sized>(&self, user: &str, canon: &C) -> Vec<Replay> {
		demote::plan(&self.tail(user), canon)
	}

	/// Coming home, for one user.
	///
	/// `demote::execute` against that user's own log, which is both the
	/// tail and the queue: a run folds its resource's ops into the one write
	/// that carries them, under the *first* op's id and base, and the entry
	/// it rewrites is the entry it read. Running it twice queues one write,
	/// not two.
	///
	/// **The drafts under a head leave with it.** The fold rewrote the head;
	/// the ops it covers are still in the queue as the entries they arrived
	/// as, and a queue ships everything it holds. Sent behind the head, each
	/// draft lands against a version the head just moved past — one conflict
	/// copy per keystroke, the paper-cut generator `demote` folds runs to
	/// avoid. They are acked out here as [`Outcome::Dropped`]: their content
	/// landed under the head's op, not their own.
	///
	/// A [`Replay::Duplicate`] is acked out of the log here rather than left
	/// in it. Canon has the op — it said so — and an entry the drain will
	/// keep re-planning as a duplicate is a queue that never empties. That is
	/// the named test: **the journal drains as `duplicate` on re-drain.**
	pub fn drain<C: Canon + ?Sized>(
		&mut self,
		user: &str,
		canon: &C,
	) -> io::Result<Replayed> {
		let plan = self.plan(user, canon);
		let log = self.log(user)?;
		let done = demote::execute(&plan, log)?;
		for step in &plan {
			match step {
				Replay::Duplicate(op) => {
					log.ack(op, Outcome::Duplicate, None)?;
				},
				Replay::FastForward(run) | Replay::ConflictCopy { run, .. } => {
					for op in &run.covers[1..] {
						log.ack(op, Outcome::Dropped, None)?;
					}
				},
			}
		}
		Ok(done)
	}

	// ── the union verb, this journal's end ───────────────────────────────

	/// **Every entry this journal holds, as (user, op)** — the offer, to an
	/// asker entitled to all of it.
	///
	/// **Unfiltered, and that is the node-to-node path on purpose.** The
	/// asker here is not a person: it is the doc-enrolled node that holds
	/// this dataset's pen, come to collect writes it is about to *apply*.
	/// There is no user to be the asker, so a per-user read-rights predicate
	/// has nothing to say — the authority check on that path is the doc's
	/// (`talebox::union` asks `pen_key` before it offers anything), and it
	/// happens before this is called. Making the filter mandatory would mean
	/// inventing a user for the pen and passing a predicate whose only honest
	/// production value is "yes", which is a checkbox rather than a check —
	/// and a checkbox is what people tick without reading.
	///
	/// **Anything whose asker is a person calls [`Self::held_for`].** That is
	/// the whole of the rule: a pocket is a person, the wire is the pen.
	pub fn held(&self) -> Vec<Held> {
		self
			.entries()
			.map(|(user, entry)| Held::new(user, &entry.op))
			.collect()
	}

	/// **The offer, filtered to what `asker` may be handed** — the same queue
	/// [`Self::held`] returns, minus everybody else's business.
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
	/// answer belongs to the slepau that owns the pen —
	/// `common::node::Intake::readable` is the seam, `chunk::relay` is today's
	/// only implementor — and a carrier that learned what a
	/// `chunks/<id>/value` is would be a second opinion about who may read
	/// one. It also means this filter is testable with a closure and no
	/// database, which is why the tests below exist at all.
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
	/// Built by walking the logs and keeping what was wanted, never by
	/// looking each want up in turn: a queue's order *is* the run, and a
	/// cargo assembled in the order somebody asked would arrive with Anna's
	/// third edit in front of her first. See [`crate::union`] on why the
	/// filter cannot tear a run — the only thing it removes is an op the
	/// owner has already applied.
	pub fn cargo(&self, want: &[Held]) -> Vec<Carried<Entry>> {
		self.shipping(want, |_, _| true)
	}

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
	) -> Vec<Carried<Entry>> {
		self.shipping(want, |user, entry| offerable(asker, user, entry, &may_read))
	}

	/// The cargo both halves ship, walked once: queue order, wanted, and
	/// offerable.
	fn shipping(
		&self,
		want: &[Held],
		offer: impl Fn(&str, &Entry) -> bool,
	) -> Vec<Carried<Entry>> {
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
	/// One [`Landing`] with an outcome is [`Self::ack_for`] — the entry
	/// leaves, with or without a sequence to wait on, exactly as it does in a
	/// phone's own queue. A landing with *no* outcome is a refusal, and it
	/// clears nothing: the write stays on this box's disk and in this box's
	/// counts, where a human can see it. Dropping a camper's note because one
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
				.log(&landing.user)?
				.ack(&landing.op, outcome, landing.seq)?
				.left_the_queue()
			{
				cleared += 1;
			}
		}
		Ok(cleared)
	}

	/// **A head is an ack.** Clears every entry this journal holds that the
	/// owner's signed head says it already applied, and returns how many
	/// left.
	///
	/// The other half of D3, and the half with no round trip in it: the ops
	/// come off `pool::head::Applied`, which the owner signed and this box
	/// verified before it ever got here, so a camper's write clears on a
	/// signature rather than on a pocket's say-so. `Duplicate` and no
	/// sequence, because that is what "the pen already had this" *is* — the
	/// same word [`crate::union::duplicates`] uses for the same fact, so
	/// there is one path out of a journal and not two.
	///
	/// **Only ops we actually hold.** A head names what the pen applied for
	/// everybody, and most of those were never staged here; landing them
	/// blind would open a log for every user in the family on every head that
	/// arrives.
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

	/// **The node sealed up to `seq`.** Retires everything at or below it in
	/// every log here; returns how many entries left.
	///
	/// Every author's tail and not just ours: a seal is a fact about the
	/// dataset, and the logs under one directory are all one dataset's. A
	/// carried tail had no other way to empty — an entry acked with a
	/// sequence leaves the queue and waits for the seal that covers it, and
	/// until D3 the only thing that ever said "sealed" was the *author's own
	/// socket* to the owner. A signed head is that sentence, from the one box
	/// entitled to say it, arriving on whatever path it arrived on.
	pub fn sealed(&mut self, seq: u64) -> io::Result<usize> {
		let mut gone = 0;
		for log in self.mine.iter_mut().chain(self.theirs.values_mut()) {
			gone += log.sealed(seq)?;
		}
		Ok(gone)
	}
}

/// What one queued entry costs the quota: its two variable-length fields,
/// plus a flat allowance for the rest of the record. Approximate on
/// purpose — this is a budget, not accounting — and always a little over,
/// never under.
fn entry_cost(entry: &Entry) -> u64 { entry_cost_of(&entry.resource, &entry.value) }

fn entry_cost_of(resource: &str, value: &str) -> u64 {
	(resource.len() + value.len() + 256) as u64
}

/// **Whether one entry may be handed to one asker.** The rule
/// [`Journal::held_for`] states in prose, and the only expression of it —
/// the offer and the cargo call this same line, so the queue an asker is
/// shown and the queue they can collect cannot come apart.
fn offerable(
	asker: &str,
	user: &str,
	entry: &Entry,
	may_read: &impl Fn(&str) -> bool,
) -> bool {
	user == asker || may_read(&entry.resource)
}

/// A user name that is also a safe file name — the grammar `REGEX_USERNAME`
/// already enforces, checked here so this crate doesn't depend on a regex
/// compiled from `config/regex.toml` to stay safe on disk.
fn safe_name(user: &str) -> bool {
	(1..=32).contains(&user.len())
		&& user
			.bytes()
			.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// **One author's log**, and the whole of the file format.
///
/// Private, and the public [`Journal`] is a fan over a directory of them.
/// Every method here is the one the single-file journal always had: a
/// queue, a tail, an fsync per append and a compaction. What decides
/// *whose* writes are in it is the file name, one level up.
pub(crate) struct Log {
	path: PathBuf,
	/// Open in append mode for the life of the log
	file: File,
	/// Queue order, oldest first. FIFO across resources.
	entries: Vec<Entry>,
	/// Acked under a sequence, waiting for the node to seal it. Not part
	/// of the queue: nothing here is pending, it all landed.
	awaiting: Vec<Waiting>,
	/// Ops handed to the connection. Runtime only: nothing is in flight
	/// after a restart, so this is deliberately never persisted.
	sent: HashSet<String>,
	/// Records currently in the file; anything beyond what the live set
	/// needs is dead
	records: usize,
}

impl Log {
	/// Opens (or creates) the log at `path`, replaying what's there.
	/// A torn final record from a kill -9 is discarded, not fatal.
	pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
		let path = path.into();
		let (entries, awaiting, records) = replay(&path)?;
		let file = OpenOptions::new().append(true).create(true).open(&path)?;
		let mut log = Self {
			path,
			file,
			entries,
			awaiting,
			sent: HashSet::new(),
			records,
		};
		debug!(
			"Journal '{}': {} pending, {} awaiting durable, {} records.",
			log.path.display(),
			log.entries.len(),
			log.awaiting.len(),
			log.records
		);
		log.maybe_compact()?;
		Ok(log)
	}

	/// Queues a write, coalescing with a pending, not-yet-sent entry for
	/// the same resource. Returns the op id the write will travel under.
	///
	/// `device` signs what it folds, so it is handed in rather than held:
	/// only [`Journal::mine`] ever passes one, and that is what makes
	/// "nothing carried is ever re-signed as ours" a fact about the shape.
	pub fn push_at(
		&mut self,
		resource: &str,
		value: &str,
		base: Option<&str>,
		queued_at: u64,
		device: Option<&Arc<DeviceKey>>,
	) -> io::Result<String> {
		// Coalesce into the accumulating entry for this resource, if any.
		// An already-sent entry is untouchable: the server may have
		// recorded that op, and mutating it would break op-id dedupe — so
		// a resource holds at most one in-flight plus one accumulating
		// entry.
		let pending = self
			.entries
			.iter()
			.position(|e| e.resource == resource && !self.sent.contains(&e.op));
		let entry = if let Some(i) = pending {
			let entry = &mut self.entries[i];
			// Net effect wins, but the *oldest* base stays: the version
			// the first of these edits was made against, so a reunion
			// produces at most one conflict copy per resource. A create
			// (`base == None`) stays a create — `base` never appears on an
			// entry that started as one. Op id and queue position are the
			// original's; nobody has seen either yet.
			entry.value = value.into();
			// The signature covers the value, so the fold re-signs: it is this
			// device's own write either way, under the id nobody has seen yet.
			match device {
				Some(key) => entry.sign(key),
				None => entry.unsign(),
			}
			entry.clone()
		} else {
			let mut entry = Entry {
				op: mint_op(),
				resource: resource.into(),
				value: value.into(),
				base: base.map(Into::into),
				queued_at,
				..Default::default()
			};
			if let Some(key) = device {
				entry.sign(key);
			}
			self.entries.push(entry.clone());
			entry
		};
		let op = entry.op.clone();
		self.append(Record::Put(entry))?;
		self.maybe_compact()?;
		Ok(op)
	}

	/// Queues a write under an **op id the caller already holds**, folding
	/// it into nothing and minting nothing.
	///
	/// [`Journal::push`] mints an id and coalesces into whatever is
	/// accumulating for the resource, which is right for a human typing. A
	/// replay is the other case: [`crate::demote`] hands over ops that
	/// already exist, and the owner's op-id dedupe is the only thing between
	/// a retried reunion and a second conflict copy. Mint a fresh id here
	/// and that dedupe has nothing to match on.
	///
	/// Returns whether the queue now carries the op. `false` means it landed
	/// before and is only waiting to be sealed, so re-queuing it would ask
	/// the owner about a write it has already answered.
	///
	/// **The op id is the write's identity.** An op already queued is *this*
	/// write restated — whatever changed, changed: the value a fold carried,
	/// the resource and base a `Fresh` landing re-homed it to — and only its
	/// queue position stays. That is the rule the disk already keeps
	/// ([`replay`]: last `Put` per op wins, in place), and it is what lets
	/// [`Journal::drain`] plan from the log and push back into it: running
	/// the same replay twice queues one write, not two. A version that kept
	/// the old resource shipped a re-homed copy as an edit to a note the
	/// owner didn't hold — refused, and queued forever. An op already **in
	/// flight** is untouchable for the same reason it is in
	/// [`Journal::push`]: the owner may have recorded it under that id
	/// already.
	///
	/// It takes a whole [`Entry`] because an entry may carry its author's
	/// signature, and a signature is only worth anything travelling *with*
	/// the fields it covers. Nothing signs here: what a stage or a returning
	/// node replays is somebody else's write, and a box that signed those as
	/// itself would be inventing provenance. What arrives unsigned, or
	/// signed over something else, is stored unsigned — see [`Self::store`].
	pub fn push_op(&mut self, entry: &Entry) -> io::Result<bool> {
		let op = entry.op.as_str();
		if self.awaiting.iter().any(|w| w.entry.op == op) {
			debug!("Op {op} already landed; not re-queuing it.");
			return Ok(false);
		}
		let stored = match self.entries.iter().position(|e| e.op == op) {
			Some(_) if self.sent.contains(op) => return Ok(true),
			Some(i) => {
				let mut stored = entry.clone();
				Self::store(&mut stored);
				self.entries[i] = stored.clone();
				stored
			},
			None => {
				let mut fresh = entry.clone();
				Self::store(&mut fresh);
				self.entries.push(fresh.clone());
				fresh
			},
		};
		self.append(Record::Put(stored))?;
		self.maybe_compact()?;
		Ok(true)
	}

	/// Drops a signature that doesn't cover the entry it is on.
	///
	/// One rule instead of a case per caller: a replay that re-mints a
	/// resource, a stage that folds a run, an entry that arrived with a
	/// forged signature — all of them are "the proof doesn't match the
	/// fields", and all of them end up honestly unsigned rather than
	/// carrying a lie a later carrier would be blamed for.
	fn store(entry: &mut Entry) {
		if entry.device.is_some() && entry.signed_by().is_none() {
			warn!(
				"Entry {} came with a signature that doesn't cover it; storing it \
				 unsigned.",
				entry.op
			);
			entry.unsign();
		}
	}

	/// FIFO across resources: entries in queue order, oldest first.
	pub fn iter(&self) -> impl Iterator<Item = &Entry> { self.entries.iter() }

	/// The oldest entry not yet marked sent, if any.
	pub fn next_unsent(&self) -> Option<&Entry> {
		self.entries.iter().find(|e| !self.sent.contains(&e.op))
	}

	/// Marks an op as in flight (runtime only — nothing is in flight
	/// after a restart, so this is deliberately not persisted).
	pub fn mark_sent(&mut self, op: &str) { self.sent.insert(op.into()); }

	/// Un-marks everything: called when the connection drops, so the
	/// whole queue is eligible again on reconnect.
	pub fn reset_sent(&mut self) { self.sent.clear(); }

	/// Un-marks one op — a reply that timed out on a live wire, so it is
	/// eligible again without waiting for a reconnect.
	pub fn clear_sent(&mut self, op: &str) { self.sent.remove(op); }

	pub fn is_sent(&self, op: &str) -> bool { self.sent.contains(op) }

	/// The owner spoke about `op`.
	///
	/// `seq` is the snapshot sequence the write will be sealed under, when
	/// the owner pools. With one, the entry moves to the awaiting-durable
	/// tail and leaves at [`Self::sealed`]; without one there is nothing
	/// to wait for and it clears here, as every outcome always did.
	///
	/// The *field* decides, not the [`Outcome`]: an owner that seals
	/// conflicts and creates alike says so by sending a sequence for both,
	/// and a refusal never reaches this function at all.
	pub fn ack(
		&mut self,
		op: &str,
		outcome: Outcome,
		seq: Option<u64>,
	) -> io::Result<Acked> {
		if let Some(w) = self.awaiting.iter_mut().find(|w| w.entry.op == op) {
			// A re-drained op being answered. It already landed; all this
			// changes is which seal we're waiting for.
			w.redrain = false;
			self.sent.remove(op);
			let Some(seq) = seq else {
				// The owner stopped pooling: nothing will ever seal it
				return self.forget(op, outcome).map(|_| Acked::Cleared);
			};
			w.seq = w.seq.max(seq);
			let seq = w.seq;
			self.append(Record::Durable { op: op.into(), seq })?;
			self.maybe_compact()?;
			return Ok(Acked::StillAwaiting(seq));
		}

		let Some(i) = self.entries.iter().position(|e| e.op == op) else {
			warn!("Journal ack for unknown op '{op}' ({outcome:?}), ignoring.");
			return Ok(Acked::Unknown);
		};
		self.sent.remove(op);
		let Some(seq) = seq else {
			self.entries.remove(i);
			self.append(Record::Ack {
				op: op.into(),
				outcome,
			})?;
			self.maybe_compact()?;
			return Ok(Acked::Cleared);
		};
		let entry = self.entries.remove(i);
		self.awaiting.push(Waiting {
			entry,
			seq,
			redrain: false,
		});
		self.append(Record::Durable { op: op.into(), seq })?;
		self.trim_awaiting();
		self.maybe_compact()?;
		Ok(Acked::Awaiting(seq))
	}

	/// The node sealed up to `seq`: everything the tail was waiting on at
	/// or below it is durable. Returns how many entries left.
	pub fn sealed(&mut self, seq: u64) -> io::Result<usize> {
		let before = self.awaiting.len();
		self.awaiting.retain(|w| w.seq > seq);
		let gone = before - self.awaiting.len();
		if gone == 0 {
			return Ok(0);
		}
		self.append(Record::Sealed { seq })?;
		self.maybe_compact()?;
		debug!("Seal {seq} retired {gone} awaiting-durable op(s).");
		Ok(gone)
	}

	/// Ops acked but not yet known to be sealed.
	pub fn awaiting_count(&self) -> usize { self.awaiting.len() }

	/// The highest sequence the tail is waiting on, i.e. the seal that
	/// would empty it.
	pub fn awaiting_seq(&self) -> Option<u64> { self.awaiting.iter().map(|w| w.seq).max() }

	pub fn awaiting(&self) -> impl Iterator<Item = &Entry> {
		self.awaiting.iter().map(|w| &w.entry)
	}

	/// The oldest tail entry this process read off disk and hasn't sent.
	///
	/// Only those: an op acked in *this* session is one whose sequence we
	/// already have, and re-sending it would buy nothing. After a crash we
	/// have no such luck, so they go back over the wire and the owner's
	/// op-id dedupe answers `duplicate` with the sequence it recorded —
	/// while it still has the op; [`Journal::next_redrain`] names the
	/// window where it doesn't.
	pub fn next_redrain(&self) -> Option<&Entry> {
		self
			.awaiting
			.iter()
			.find(|w| w.redrain && !self.sent.contains(&w.entry.op))
			.map(|w| &w.entry)
	}

	/// Drops the op from wherever it is, for good.
	fn forget(&mut self, op: &str, outcome: Outcome) -> io::Result<()> {
		self.entries.retain(|e| e.op != op);
		self.awaiting.retain(|w| w.entry.op != op);
		self.sent.remove(op);
		self.append(Record::Ack {
			op: op.into(),
			outcome,
		})?;
		self.maybe_compact()
	}

	/// Keeps the tail under [`AWAITING_MAX`], oldest out first.
	fn trim_awaiting(&mut self) {
		let over = trim_tail(&mut self.awaiting);
		if over > 0 {
			warn!(
				"Journal '{}': {over} acked op(s) waited too long to be sealed; \
				they landed, we just stopped watching.",
				self.path.display()
			);
		}
	}

	pub fn pending_count(&self) -> usize { self.entries.len() }

	/// Queued bytes, by [`entry_cost`]'s arithmetic.
	pub fn pending_bytes(&self) -> u64 { self.entries.iter().map(entry_cost).sum() }

	/// What a coalescing push to `resource` would replace: the cost of its
	/// pending, not-yet-sent entry, or nothing.
	pub fn queued_cost(&self, resource: &str) -> u64 {
		self
			.entries
			.iter()
			.find(|e| e.resource == resource && !self.sent.contains(&e.op))
			.map(entry_cost)
			.unwrap_or(0)
	}

	pub fn is_pending(&self, resource: &str) -> bool {
		self.entries.iter().any(|e| e.resource == resource)
	}

	pub fn pending_resources(&self) -> Vec<String> {
		let mut seen = HashSet::new();
		self
			.entries
			.iter()
			.filter(|e| seen.insert(&e.resource))
			.map(|e| e.resource.clone())
			.collect()
	}

	pub fn is_empty(&self) -> bool { self.entries.is_empty() }

	/// Unix seconds, never going backwards on us: a phone's clock can
	/// jump, and queue order is the truth we care about.
	fn now(&self) -> u64 {
		now_secs().max(self.entries.last().map(|e| e.queued_at).unwrap_or(0))
	}

	fn append(&mut self, record: Record) -> io::Result<()> {
		let mut line = serde_json::to_string(&record).expect("record serializes");
		line.push('\n');
		self.file.write_all(line.as_bytes())?;
		self.file.sync_data()?;
		self.records += 1;
		Ok(())
	}

	/// What a compacted file would hold: one `Put` per queued entry, plus
	/// a `Put` and a `Durable` for each op in the awaiting-durable tail.
	fn live(&self) -> usize { self.entries.len() + self.awaiting.len() * 2 }

	/// Rewrites the file when dead records outnumber the live ones and
	/// pass [`COMPACT_MIN_DEAD`], and whenever the journal has just
	/// emptied — an empty journal should be an empty file.
	fn maybe_compact(&mut self) -> io::Result<()> {
		let live = self.live();
		let dead = self.records.saturating_sub(live);
		if dead == 0 {
			return Ok(());
		}
		if live == 0 || (dead > live && dead > COMPACT_MIN_DEAD) {
			self.compact()?;
		}
		Ok(())
	}

	/// Atomically: temp file in the same directory, fsync, rename over
	/// the original, fsync the directory if the platform lets us.
	fn compact(&mut self) -> io::Result<()> {
		let tmp = tmp_path(&self.path);
		{
			let mut file = File::create(&tmp)?;
			let mut write = |record: Record| -> io::Result<()> {
				let mut line = serde_json::to_string(&record).expect("record serializes");
				line.push('\n');
				file.write_all(line.as_bytes())
			};
			for entry in &self.entries {
				write(Record::Put(entry.clone()))?;
			}
			// The tail keeps its entries so a restart can re-drain them, and
			// exactly one sequence each — the highest it has been acked under
			for w in &self.awaiting {
				write(Record::Put(w.entry.clone()))?;
				write(Record::Durable {
					op: w.entry.op.clone(),
					seq: w.seq,
				})?;
			}
			file.sync_all()?;
		}
		fs::rename(&tmp, &self.path)?;
		if let Some(dir) = self.path.parent() {
			if let Ok(dir) = File::open(dir) {
				dir.sync_all().ok();
			}
		}
		self.file = OpenOptions::new()
			.append(true)
			.create(true)
			.open(&self.path)?;
		self.records = self.live();
		debug!(
			"Journal '{}' compacted to {} records.",
			self.path.display(),
			self.records
		);
		Ok(())
	}
}

pub(crate) fn now_secs() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0)
}

/// Keeps a tail under [`AWAITING_MAX`], oldest out first: how many left.
/// The one drop both the running log and [`replay`] make, so a reopen
/// lands on the tail the process that died was holding.
fn trim_tail(awaiting: &mut Vec<Waiting>) -> usize {
	let over = awaiting.len().saturating_sub(AWAITING_MAX);
	awaiting.drain(..over);
	over
}

/// `<name>.tmp`, a sibling so the rename stays inside one filesystem.
fn tmp_path(path: &Path) -> PathBuf {
	let mut name = path.file_name().unwrap_or_default().to_os_string();
	name.push(".tmp");
	path.with_file_name(name)
}

/// **What a journal directory is still holding, without opening it.**
///
/// [`Journal::open`] is a writer's door: it makes the directory, and it
/// may compact a log — rename a fresh file over one a mount is holding
/// open and appending to, whose fd would then be writing to an inode
/// nothing will ever read again. A reader that only wants to *count* must
/// do neither, because it is a poll: `dacru status --json`, the app's
/// widget, whatever a person wires up. A question may not create the
/// directory it asks about, and it may not rewrite the file it reads.
///
/// So this replays the very records [`Journal::open`] replays, from the
/// same file, under the same rule — the last `Put` per op wins, an `Ack`
/// or a `Durable` takes it back out (a durable-acked write has left the
/// queue for the tail; it isn't waiting for anybody) — and stops there.
/// Nothing is made, nothing is compacted, nothing is held open.
///
/// It answers for **this device's own queue**, which is what
/// [`Journal::pending_count`] counts; the writes this device is only
/// carrying for other authors are somebody else's promise, and never in
/// the number a person is shown. A directory that was never made is
/// nothing waiting, not an error.
pub fn pending_in(dir: &Path) -> io::Result<Vec<Entry>> {
	let (entries, _tail, _records) = replay(&dir.join(MINE))?;
	Ok(entries)
}

/// Replays the file into the queue and the awaiting-durable tail,
/// returning both plus how many records were read. Unparseable lines (a
/// torn tail from a kill -9, most likely) are warned about and skipped;
/// nothing here panics.
fn replay(path: &Path) -> io::Result<(Vec<Entry>, Vec<Waiting>, usize)> {
	let file = match File::open(path) {
		Ok(file) => file,
		Err(err) if err.kind() == io::ErrorKind::NotFound => {
			return Ok((Vec::new(), Vec::new(), 0));
		},
		Err(err) => return Err(err),
	};
	let mut entries: Vec<Entry> = Vec::new();
	let mut awaiting: Vec<Waiting> = Vec::new();
	let mut records = 0;
	let mut trimmed = 0;
	for (n, line) in BufReader::new(file).lines().enumerate() {
		let line = line?;
		if line.trim().is_empty() {
			continue;
		}
		let Ok(record) = serde_json::from_str::<Record>(&line) else {
			warn!(
				"Journal '{}' line {}: unparseable, skipping.",
				path.display(),
				n + 1
			);
			continue;
		};
		records += 1;
		match record {
			// Last Put per op wins, and keeps its queue position
			Record::Put(entry) => match entries.iter().position(|e| e.op == entry.op) {
				Some(i) => entries[i] = entry,
				None => entries.push(entry),
			},
			Record::Ack { op, .. } => {
				entries.retain(|e| e.op != op);
				awaiting.retain(|w| w.entry.op != op);
			},
			// The queue entry becomes a tail entry, at the highest sequence
			// anybody has acked it under — and the tail is capped here, per
			// record, exactly as `ack` capped it live: the same drop in the
			// same order, from the records alone, so the cap needs no record
			// of its own that could tear or go unwritten (CLIENT-3)
			Record::Durable { op, seq } => {
				if let Some(w) = awaiting.iter_mut().find(|w| w.entry.op == op) {
					w.seq = w.seq.max(seq);
				} else if let Some(i) = entries.iter().position(|e| e.op == op) {
					awaiting.push(Waiting {
						entry: entries.remove(i),
						seq,
						// Nobody in *this* process saw the owner say so
						redrain: true,
					});
					trimmed += trim_tail(&mut awaiting);
				}
			},
			Record::Sealed { seq } => awaiting.retain(|w| w.seq > seq),
		}
	}
	if trimmed > 0 {
		warn!(
			"Journal '{}': {trimmed} acked op(s) waited too long to be sealed; \
			they landed, we just stopped watching.",
			path.display()
		);
	}
	Ok((entries, awaiting, records))
}

#[cfg(test)]
mod tests;
