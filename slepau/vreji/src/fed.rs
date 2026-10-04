//! The `fed/*` record family — what a federated box writes down about the
//! federation, and how the safety screen and `talebox status` read it back.
//!
//! Observability ships *with* the first replica, not after it: operating a
//! replica blind is how families lose data silently. So every sync, every
//! epoch observed, every fenced write, every heal pass and every peer that
//! went quiet is a record here, and the three columns chapter 2 named and
//! deferred ([`crate::safety`]'s K-health, replica currency, build skew) are
//! read back out of exactly these rows and nothing else.
//!
//! ## The schema
//!
//! Five `u64` columns, no ip and no user — the [`log_node`] shape the pool
//! and release lanes already write. Every slot, because a record whose slots
//! aren't documented is a column nobody can ever read back:
//!
//! | key | 0 | 1 | 2 | 3 | 4 |
//! |---|---|---|---|---|---|
//! | `fed_sync` | peer | its doc epoch | messages in | messages out | seconds the wire has been up |
//! | `fed_epoch` | whose doc | epoch observed | epoch we held | accepted (1/0) | — |
//! | `fed_fence` | who owns it now | doc epoch that moved it | writes refused | — | — |
//! | `fed_heal` | blobs checked | blobs short | copies placed | blobs deferred | bytes copied |
//! | `fed_beacon` | peer | its doc epoch | its build | its highest head | free bytes there |
//! | `fed_peer_down` | peer | last beacon heard (unix secs) | seconds silent | its last doc epoch | its last build |
//! | `fed_k_health` | blobs checked | blobs below policy | worst copies held | copies wanted | households enrolled |
//! | `fed_key` | who sent it | its doc epoch | what happened (1 took it, 2 already held, 0 refused) | — | — |
//!
//! One number deserves a caveat before a sentence is built on it:
//! `fed_beacon`'s fourth column is the **highest** head across every log
//! the peer carries, because five columns don't hold a map — the author
//! whose log that mark belongs to is not in the row. Replica currency
//! therefore reads against this box's own `pool_seal:<dataset>` history —
//! every dataset's, because the peer's number is the highest head *across
//! every log it carries* and a ruler of one lane would not be comparable to
//! it — so the one author its sentence can name is this box: "kilim is
//! behind your log".
//! Per-author marks — "this box is behind tuvok's log" — are Wave 2's
//! engine work, not something invented here.
//!
//! A *peer* is a box name — one quint by construction
//! ([`common::federation::Doc::node_name`]), which is 16 bits, so it fits a
//! column exactly ([`node_id`] / [`node_name`]). A *build* is
//! [`version_number`]'s encoding — `major`·10⁶ + `minor`·10³ + `patch`, so
//! `0.4.2` is `4002` — the same one `release_update` already uses.
//!
//! ## Merged logs are safe by construction
//!
//! These series union-merge across boxes like any other, and two boxes
//! writing `fed_beacon` about the same third box land in one series. That
//! is why the peer is a *column* and not part of the key: the readers here
//! fold by peer and keep the newest, so a merged log answers the same
//! questions a single box's does. Foreign schemas under the same key are
//! skipped rather than misread — [`common::vreji::RecordValues::parse`]
//! declines these five-`u64` rows for the same reason [`node_values`]
//! declines an ip-log row.
//!
//! ## vreji does not emit these
//!
//! The writers below are exported for the `talebox` bin's wire task and the
//! services that run the pool loop. vreji reads its own database; it has no
//! peers, no doc and no heal loop of its own, and a screen that wrote the
//! rows it renders would be marking its own homework.

use std::{
	cmp::Ordering,
	collections::{BTreeMap, BTreeSet},
	fmt::{self, Display},
};

use common::{
	proquint::Proquint,
	utils::{SECS_IN_DAY, SECS_IN_HOUR},
	vreji::log_node,
	wire::Beacon,
};
use pool::{
	release::{version_cmp, version_number},
	scrub::HealResult,
};
use serde::Serialize;
use sonnerie::{DatabaseReader, Record, Wildcard};

use crate::safety::{POOL_SEAL, pretty_secs};

/// A wire exchange with a peer that completed.
pub const FED_SYNC: &str = "fed_sync";
/// A doc epoch observed — a peer's, or our own the moment we sign one.
pub const FED_EPOCH: &str = "fed_epoch";
/// A write refused because the pen for that dataset moved elsewhere.
pub const FED_FENCE: &str = "fed_fence";
/// One heal pass, straight off [`HealResult`].
pub const FED_HEAL: &str = "fed_heal";
/// A peer's beacon, as heard here. The raw material of every column below.
pub const FED_BEACON: &str = "fed_beacon";
/// A peer that stopped beaconing for longer than [`PEER_DOWN_SECS`].
pub const FED_PEER_DOWN: &str = "fed_peer_down";
/// The placement policy, actually met or not, as of the last pass.
///
/// Written as `fed_khealth` until 2026-08 (the missing underscore); that
/// spelling is a different key on disk and is not folded in (the
/// compatibility rule, `docs/timeline.md`).
pub const FED_K_HEALTH: &str = "fed_k_health";
/// The household's family key, offered over the wire by the pen: taken,
/// already held, or refused. A refusal is the record that says a member is
/// stranded on a key of its own.
pub const FED_KEY: &str = "fed_key";
/// [`FED_KEY`]'s third column.
pub const KEY_REFUSED: u64 = 0;
pub const KEY_TAKEN: u64 = 1;
pub const KEY_HELD: u64 = 2;

/// How long a peer may be silent before the screen calls it down.
///
/// Beacons ride the socket layer's existing 20s ping cadence, so this is six
/// missed ones. Generous on purpose: a domestic uplink drops for a minute
/// often enough that a tighter window would train a family to ignore the
/// column, which is the one failure mode a liveness signal cannot survive.
pub const PEER_DOWN_SECS: u64 = 120;

/// How far behind a replica may fall before the screen stops calling it
/// current.
///
/// A replica is always a little behind — it is downstream of a seal that
/// happens seconds after a save. An hour is "the wire is working"; more than
/// that and recent changes are, in practice, held in one house.
pub const REPLICA_STALE_SECS: u64 = SECS_IN_HOUR;

// ── columns are numbers: the two encodings ─────────────────────────────

/// A box name as a column.
///
/// Box names are one quint by construction — [`common::federation::Doc::node_name`]
/// derives them from the first two bytes of the box's key precisely so the
/// name is 16 bits and can be the first quint of every ID that box mints.
/// A name that isn't a quint records as `0`; the record refuses those at
/// signing time, so a `0` here means a call site invented a name.
pub fn node_id(name: &str) -> u64 {
	Proquint::<u16>::from_quint(name)
		.map(|q| u64::from(q.inner()))
		.unwrap_or(0)
}

/// The inverse of [`node_id`] — the name a human sees on the screen.
pub fn node_name(id: u64) -> String { Proquint::from(id as u16).to_quint() }

/// The inverse of [`version_number`]: `4002` → `0.4.2`.
///
/// Lossy in the same direction the encoding is — a pre-release suffix never
/// made it into the column — which is right for a screen that answers "are
/// these two boxes running the same thing".
pub fn version_text(n: u64) -> String {
	format!("{}.{}.{}", n / 1_000_000, (n / 1_000) % 1_000, n % 1_000)
}

// ── the writers ────────────────────────────────────────────────────────

/// A completed exchange with `peer`: it answered, and this is what it said
/// it was.
///
/// Written on a clean round rather than on connect, so "last heard from
/// kilim" means the wire carried something both ways — a half-open socket
/// that never errors is exactly the failure a connect-time record would
/// paper over.
pub fn log_sync(peer: &str, their_epoch: u64, msgs_in: u64, msgs_out: u64, up_secs: u64) {
	log_node(FED_SYNC, [
		node_id(peer),
		their_epoch,
		msgs_in,
		msgs_out,
		up_secs,
	]);
}

/// A doc epoch seen, and whether we took it.
///
/// `node` is whose doc it is — a peer's on delivery, our own the moment the
/// root key signs a new one. `accepted` is `0` for a doc the fence refused
/// as not newer, which is the record that makes a replay attempt visible
/// instead of merely unsuccessful.
pub fn log_epoch(node: &str, epoch: u64, previous: u64, accepted: bool) {
	log_node(FED_EPOCH, [
		node_id(node),
		epoch,
		previous,
		u64::from(accepted),
		0,
	]);
}

/// A family key that arrived from `peer` — the pen — sealed to this box.
///
/// `took` is [`KEY_TAKEN`], [`KEY_HELD`] or [`KEY_REFUSED`]. Written by
/// `talebox`'s wire task on every key it opens; the refused row is written
/// once per boot, because the pen re-offers on every beacon and a member
/// stranded on its own key is one fact, not thirty an hour.
pub fn log_key(peer: &str, epoch: u64, took: u64) {
	log_node(FED_KEY, [node_id(peer), epoch, took, 0, 0]);
}

/// Writes refused here because this box no longer owns the dataset.
///
/// `owner` is who holds the pen now, which is the only part of a fence a
/// person can act on ("your app is talking to the wrong box"). The dataset's
/// service half (`chunk`, `media`) is in the log line and not in a column:
/// the prefix *is* the owner, and a `u64` cannot hold a name.
pub fn log_fence(owner: &str, doc_epoch: u64, refused: u64) {
	log_node(FED_FENCE, [node_id(owner), doc_epoch, refused, 0, 0]);
}

/// One heal pass.
///
/// [`HealResult::budget_exhausted`] is deliberately not a column. A pass
/// that ran out of budget stopped with blobs still to check, and the ledger
/// makes the next pass continue where it left off — so what the screen would
/// say either way is "still short", which is the fact a family acts on. The
/// budget is an operator's detail and stays in the log line.
///
/// [`HealResult::secs`] isn't one either: it is the pass's wall clock, and
/// the record already carries its own timestamp. A peer with a wrong clock
/// must not be able to stamp our database.
pub fn log_heal(r: &HealResult) {
	log_node(FED_HEAL, [
		r.checked as u64,
		r.short as u64,
		r.repaired as u64,
		r.deferred as u64,
		r.bytes_copied,
	]);
}

/// A peer's beacon, as heard here.
///
/// Column 3 is the **highest head across every log the peer carries**, not
/// a per-author mark: the beacon has a map, the row doesn't. It is read
/// against this box's own `pool_seal:<dataset>` history, so that is the log
/// replica currency can name — "kilim is behind your log". How far behind
/// *this
/// box* is on tuvok's log needs per-author marks, which Wave 2's engine
/// lands; the screen does not fake it.
///
/// [`Beacon::secs`] is not a column: the record's own timestamp is when *we*
/// heard it, and that is what [`PEER_DOWN_SECS`] must be measured against —
/// a peer with a fast clock must not be able to declare itself alive.
pub fn log_beacon(b: &Beacon) {
	log_node(FED_BEACON, [
		node_id(&b.node),
		b.epoch,
		version_number(&b.build),
		b.heads.values().copied().max().unwrap_or(0),
		b.free_bytes,
	]);
}

/// A peer that has been silent longer than [`PEER_DOWN_SECS`].
///
/// The screen derives down-ness from beacon age on its own, so this record
/// is not what makes a peer down — it is the *account* of when this box
/// noticed, which is what survives into a merged log and answers "how long
/// has north actually been off" after everyone is back.
pub fn log_peer_down(
	peer: &str,
	last_beacon_secs: u64,
	silent_secs: u64,
	epoch: u64,
	build: &str,
) {
	log_node(FED_PEER_DOWN, [
		node_id(peer),
		last_beacon_secs,
		silent_secs,
		epoch,
		version_number(build),
	]);
}

/// The placement policy, actually met or not, as of the last pass.
///
/// The companion of [`log_heal`] — same pass, two records, because a heal
/// says what it *did* and this says where the pool stands. `households` is
/// the count enrolled in the record, not the count holding any one blob:
/// with `blobs = 2` and two households a fire leaves one copy and nowhere
/// to heal into, and the screen can only say so if it knows there is no
/// third house.
///
/// `0` in any slot means "the pass didn't say", never "none" — the readers
/// treat an unknown `wanted` as a column they must stay quiet about rather
/// than a policy of zero copies.
pub fn log_k_health(
	checked: u64,
	below_policy: u64,
	worst_copies: u64,
	wanted: u64,
	households: u64,
) {
	log_node(FED_K_HEALTH, [
		checked,
		below_policy,
		worst_copies,
		wanted,
		households,
	]);
}

// ── the readers ────────────────────────────────────────────────────────

/// One [`log_node`] record as (seconds, five columns), or `None` for a row
/// written under some other schema.
///
/// The check is the whole reason a merged multi-box log is safe: an ip-log
/// row under the same key is skipped rather than read as a sequence number,
/// exactly as [`common::vreji::RecordValues::parse`] skips these.
pub fn node_values(r: &Record) -> Option<(u64, [u64; 5])> {
	if r.format() != "UUUUU" {
		return None;
	}
	Some((r.timestamp_nanos() / 1_000_000_000, [
		r.get::<u64>(0),
		r.get::<u64>(1),
		r.get::<u64>(2),
		r.get::<u64>(3),
		r.get::<u64>(4),
	]))
}

/// How much history the screen holds at once: the seal ruler's window
/// (VREJI-1). The same 90 days media keeps its op-log for.
///
/// Everything else the screen reads is a newest-per-key or a
/// newest-per-box, folded off the stream without holding any of it —
/// sonnerie reads a key oldest-first and has no time index, so the pass
/// is still a pass over the key's whole history, but a year of beacons is
/// never a `Vec` in memory again. A peer further behind than the window
/// reads as at least the window behind, which is the same verdict.
pub const HISTORY_WINDOW_SECS: u64 = SECS_IN_DAY * 90;

/// Every node record under `key`, as the log holds them — that one key,
/// oldest first. Streams, so a year of beacons is never a `Vec` in memory.
///
/// A renamed spelling is a different key on disk and is not folded in (the
/// compatibility rule, `docs/timeline.md`).
fn node_stream<'a>(
	db: &'a DatabaseReader,
	key: &'a str,
) -> impl Iterator<Item = (u64, [u64; 5])> + 'a {
	db.get(key).into_iter().filter_map(|r| node_values(&r))
}

/// The newest node record under `key`: (seconds, five columns). O(1)
/// memory over any history; the later-written of two at one second wins.
pub fn newest_node(db: &DatabaseReader, key: &str) -> Option<(u64, [u64; 5])> {
	node_stream(db, key).fold(None, |best, r| match best {
		Some(b) if b.0 > r.0 => Some(b),
		_ => Some(r),
	})
}

/// A **per-dataset** node-record family — the keys `<record>:<dataset>` a
/// record like [`crate::safety::POOL_SEAL`] is written under, one row per
/// dataset ([`common::init::backup`]).
///
/// The dataset is in the key and not a column because a node record's five
/// columns are all `u64` and a dataset name is not a number. A reader that
/// asks for "the box's seal" must therefore read the *family* — a `get` on
/// the bare `pool_seal` was one of three services' lanes, chosen by sort
/// order — and every row it yields says which dataset it belongs to.
///
/// Holds the [`Wildcard`] because sonnerie's filtered reader borrows its
/// filter for the life of the scan (`sonnerie::DatabaseReader::get_filter`):
/// one built inline would be a local the returned iterator outlives.
pub struct Family {
	filter: Wildcard,
	prefix: String,
}

impl Family {
	/// The family under `key`, which is the record's name with its colon
	/// (`pool_seal:`) — never a whole key, and never without one, so a
	/// sibling key that merely starts the same (`pool_scrub`) is not read
	/// into this family.
	pub fn of(key: &str) -> Self {
		Self {
			filter: Wildcard::new(&format!("{key}%")),
			prefix: key.to_owned(),
		}
	}

	/// Every row of the family, oldest first — `(dataset, seconds, the five
	/// columns)`. The dataset is read back off the key, so a box with three
	/// datasets yields three named lanes and no lane is guessed at.
	pub fn rows<'a>(
		&'a self,
		db: &'a DatabaseReader,
	) -> impl Iterator<Item = (String, u64, [u64; 5])> + 'a {
		let prefix = self.prefix.as_str();
		db.get_filter(&self.filter)
			.into_iter()
			.filter_map(move |r| {
				let (at, values) = node_values(&r)?;
				let dataset = r.key().strip_prefix(prefix)?;
				(!dataset.is_empty()).then(|| (dataset.to_owned(), at, values))
			})
	}

	/// The newest row of the family, whatever dataset it came from — the
	/// later-written of two at one second wins, as [`newest_node`] folds a
	/// tie.
	pub fn newest(&self, db: &DatabaseReader) -> Option<(String, u64, [u64; 5])> {
		self.rows(db).fold(None, |best, row| match best {
			Some((_, at, _)) if at > row.1 => best,
			_ => Some(row),
		})
	}

	/// The family's rows from `since` on, oldest first — a window's worth
	/// ([`HISTORY_WINDOW_SECS`]), never everything ever written.
	pub fn since(&self, db: &DatabaseReader, since: u64) -> Vec<(String, u64, [u64; 5])> {
		let mut rows = self
			.rows(db)
			.filter(|(_, at, _)| *at >= since)
			.collect::<Vec<_>>();
		rows.sort_unstable_by_key(|(_, at, _)| *at);
		rows
	}
}

/// One peer, as the merged log last saw it. The replica currency and build
/// skew columns are rows of these.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Peer {
	/// Its name in the record — one quint.
	pub node: String,
	/// When this box last *heard* it — our clock, never the peer's.
	pub at: u64,
	pub silent_secs: u64,
	/// Silent past [`PEER_DOWN_SECS`], or explicitly written down as gone.
	pub down: bool,
	pub epoch: u64,
	pub build: String,
	/// The highest head it carries, across every log it beacons — one
	/// number, not a map. The row cannot say whose log the mark is from
	/// (see [`log_beacon`]).
	pub seq: u64,
	pub free_bytes: u64,
	/// How old the newest of *this box's* seals it holds is, here. `0` is
	/// current.
	///
	/// The ruler is this box's own `pool_seal:<dataset>` history (every
	/// dataset's, as [`crate::fed::status`] reads it), so the log the gap
	/// is on is this box's — the one author this row can name. A peer at
	/// sequence 12 is as current as this pool was when it sealed 12, which
	/// is a sentence a person can act on; "two sequences behind" is not.
	/// Per-author currency needs per-author marks (Wave 2).
	pub behind_secs: u64,
	/// Holds this box's newest seal — or this box has sealed nothing yet.
	pub current: bool,
	/// When the wire last carried a completed exchange with it.
	pub synced_at: Option<u64>,
}

/// A write this box refused because the pen moved.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Fence {
	pub at: u64,
	pub owner: String,
	pub epoch: u64,
	pub refused: u64,
}

/// Which box runs which build. Accepted at family scale — boxes update one
/// at a time, so skew *is* the release wave working — which is why this is
/// informational and never red.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct BuildSkew {
	/// What this process is running. Not from a record: the binary knows.
	pub local: String,
	/// The newest build anybody, including us, reports.
	pub newest: String,
	/// peer → build, for every peer that has beaconed.
	pub peers: BTreeMap<String, String>,
	/// Peers not on [`Self::newest`].
	pub behind: Vec<String>,
	/// …and whether we are one of them.
	pub local_behind: bool,
}

impl BuildSkew {
	pub fn skewed(&self) -> bool { self.local_behind || !self.behind.is_empty() }

	/// "kilim 0.4.1, this box 0.4.2" — the list a sentence embeds.
	pub fn listed(&self) -> String {
		let mut parts: Vec<String> = self
			.peers
			.iter()
			.map(|(node, build)| format!("{node} {build}"))
			.collect();
		parts.push(format!("this box {}", self.local));
		parts.join(", ")
	}
}

/// Is every dataset's policy actually met?
///
/// Read from `fed_k_health` (where the pool stands) and `fed_heal` (what the
/// last pass did about it). Both absent means a federation of one, where
/// `pool_shortfall` is already the honest answer and this column has nothing
/// to add — so it stays quiet rather than inventing a green.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct KHealth {
	pub at: u64,
	pub checked: u64,
	/// Blobs holding fewer copies than the policy asks for.
	pub short: u64,
	/// The fewest copies any one blob is down to. `0` = the pass didn't say.
	pub worst_copies: u64,
	/// Copies the policy asks for. `0` = the pass didn't say.
	pub wanted: u64,
	/// Households enrolled to spread across — *not* households holding any
	/// one blob. The difference is the whole two-households honesty line.
	pub households: u64,
	pub heal: Option<Heal>,
}

/// The last heal pass, off [`HealResult`].
#[derive(Serialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Heal {
	pub at: u64,
	pub checked: u64,
	pub short: u64,
	pub repaired: u64,
	pub deferred: u64,
	pub bytes_copied: u64,
}

/// What `talebox status` prints, and what the safety screen's federation
/// columns are folded from.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Status {
	pub now: u64,
	/// This box's own head, the newest sequence in its `pool_seal` history.
	pub seq: u64,
	/// The newest doc epoch anybody has been seen operating under.
	pub epoch: u64,
	/// The build this process is running.
	pub build: String,
	/// One row per peer ever heard from, by name.
	pub peers: Vec<Peer>,
	/// The most recent fenced write, if this box has ever lost a pen.
	pub fence: Option<Fence>,
}

impl Status {
	/// The build skew column, or `None` when nobody else has beaconed —
	/// a federation of one cannot skew.
	pub fn builds(&self) -> Option<BuildSkew> {
		if self.peers.is_empty() {
			return None;
		}
		let peers: BTreeMap<String, String> = self
			.peers
			.iter()
			.map(|p| (p.node.clone(), p.build.clone()))
			.collect();
		let newest = peers
			.values()
			.chain(std::iter::once(&self.build))
			.max_by(|a, b| version_cmp(a, b))
			.cloned()
			.unwrap_or_else(|| self.build.clone());
		Some(BuildSkew {
			local_behind: self.build != newest,
			behind: peers
				.iter()
				.filter(|(_, build)| **build != newest)
				.map(|(node, _)| node.clone())
				.collect(),
			peers,
			newest,
			local: self.build.clone(),
		})
	}

	/// Every peer whose copy is not current. The one-line answer to "is my
	/// replica current?" is `stale().is_empty()`.
	pub fn stale(&self) -> Vec<&Peer> { self.peers.iter().filter(|p| !p.current).collect() }

	/// **"Is my replica current?"** — the question, answered in a sentence.
	///
	/// Current is two claims and a screen that makes only one of them lies
	/// by omission: every peer holds what this box has sealed, *and* this box
	/// holds what its peers have. A box two hundred sequences behind its
	/// neighbour would otherwise read as perfectly current, because every
	/// peer is indeed caught up with **it**.
	///
	/// One wording, one place: [`Display`] opens with this line and
	/// `talebox status` prints that, so the command and the safety screen
	/// cannot end up disagreeing about what "current" means.
	pub fn verdict(&self) -> String {
		if self.peers.is_empty() {
			return "No peer has beaconed \u{2014} a federation of one, so there is nothing \
			        to be current with."
				.into();
		}
		let mut said: Vec<String> = vec![];
		for p in &self.peers {
			if p.down {
				said.push(format!(
					"{} has been silent for {}",
					p.node,
					pretty_secs(p.silent_secs)
				));
			} else if !p.current {
				said.push(format!(
					"{} is {} behind your log",
					p.node,
					pretty_secs(p.behind_secs)
				));
			}
			if p.seq > self.seq {
				said.push(format!(
					"this box is {} seq behind the head {} carries",
					p.seq - self.seq,
					p.node
				));
			}
		}
		if said.is_empty() {
			return format!(
				"Current \u{2014} {} peer(s) beaconing, every one of them level with this \
				 box at head {}.",
				self.peers.len(),
				self.seq
			);
		}
		format!("Not current \u{2014} {}.", said.join("; "))
	}
}

impl Display for Status {
	/// The `talebox status` block: what this box is, whether it is current,
	/// and one row per peer with every difference against us spelled out.
	///
	/// The differences are the point. "head 9" means nothing on its own — a
	/// reader has to hold this box's own numbers in their head to subtract,
	/// and a screen somebody has to do arithmetic on is a screen that gets
	/// skimmed. So each column carries the gap beside the value, and only
	/// when there is one.
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		writeln!(
			f,
			"doc epoch {} \u{2022} build {} \u{2022} local head {}",
			self.epoch, self.build, self.seq
		)?;
		writeln!(f, "  {}", self.verdict())?;
		for p in &self.peers {
			let currency = if p.down {
				format!("down, silent {}", pretty_secs(p.silent_secs))
			} else if p.current {
				"current".to_string()
			} else {
				format!("{} behind your log", pretty_secs(p.behind_secs))
			};
			let head = match p.seq.cmp(&self.seq) {
				Ordering::Less => format!("{} (-{})", p.seq, self.seq - p.seq),
				Ordering::Greater => format!("{} (+{})", p.seq, p.seq - self.seq),
				Ordering::Equal => format!("{} (level)", p.seq),
			};
			let build = if p.build == self.build {
				p.build.clone()
			} else {
				format!("{} (ours {})", p.build, self.build)
			};
			let epoch = if p.epoch == self.epoch {
				p.epoch.to_string()
			} else {
				format!("{} (newest {})", p.epoch, self.epoch)
			};
			writeln!(
				f,
				"  {:<8} {:<20} head {:<12} build {:<20} epoch {:<14} {} free",
				p.node,
				currency,
				head,
				build,
				epoch,
				pretty_bytes(p.free_bytes)
			)?;
		}
		// Skew is the wave working, so this is a note and never a warning —
		// but a build column nobody sums up is one an operator has to.
		if let Some(builds) = self.builds().filter(|b| b.skewed()) {
			writeln!(
				f,
				"  builds: {} \u{2014} a release still going round looks exactly like this.",
				builds.listed()
			)?;
		}
		if let Some(fence) = &self.fence {
			writeln!(
				f,
				"  fenced: {} write(s) refused here, {} holds the pen as of epoch {}",
				fence.refused, fence.owner, fence.epoch
			)?;
		}
		Ok(())
	}
}

/// The merged federation view: who is out there, and is our copy current.
///
/// Pure over a [`DatabaseReader`] and a clock so `talebox status` and the
/// safety screen answer the same question the same way, and so both are
/// testable without a wire.
pub fn status(db: &DatabaseReader, now: u64) -> Status {
	// Our own seal history, oldest first: (seq, when) — **every dataset's**,
	// because a peer's beacon number is its highest head across every log it
	// carries ([`log_beacon`]), and a ruler of one lane would be measuring a
	// different thing. This is the ruler every peer's high-water is measured
	// against — a window's worth of it, plus the newest seal whatever its
	// age: the head is the head, and a peer behind a box that hasn't sealed
	// in months is behind by at least that long (`behind` falls back to the
	// oldest rung it has).
	let seals_of = Family::of(POOL_SEAL);
	let newest = seals_of.newest(db);
	let mut seals: Vec<(u64, u64)> = seals_of
		.since(db, now.saturating_sub(HISTORY_WINDOW_SECS))
		.into_iter()
		.map(|(_, at, v)| (v[0], at))
		.collect();
	seals.extend(newest.map(|(_, at, v)| (v[0], at)));
	seals.sort_unstable();
	seals.dedup();
	let seq = seals.last().map(|(seq, _)| *seq).unwrap_or(0);

	let mut beacons: BTreeMap<u64, (u64, [u64; 5])> = BTreeMap::new();
	for (at, v) in node_stream(db, FED_BEACON) {
		// Newest wins; a merged log interleaves two boxes' hearings of the
		// same third box and both are equally true, just not equally recent.
		let e = beacons.entry(v[0]).or_insert((at, v));
		if at >= e.0 {
			*e = (at, v);
		}
	}
	let mut downs: BTreeMap<u64, (u64, [u64; 5])> = BTreeMap::new();
	for (at, v) in node_stream(db, FED_PEER_DOWN) {
		let e = downs.entry(v[0]).or_insert((at, v));
		if at >= e.0 {
			*e = (at, v);
		}
	}
	let mut syncs: BTreeMap<u64, u64> = BTreeMap::new();
	for (at, v) in node_stream(db, FED_SYNC) {
		let e = syncs.entry(v[0]).or_insert(at);
		*e = (*e).max(at);
	}

	let ids: BTreeSet<u64> = beacons.keys().chain(downs.keys()).copied().collect();
	let mut peers: Vec<Peer> = vec![];
	for id in ids {
		let beacon = beacons.get(&id);
		let down = downs.get(&id);
		// A box we only ever wrote down as gone still gets a row: silence is
		// the thing worth seeing, and dropping it would make a dead peer
		// indistinguishable from one that never existed.
		let (at, v) = beacon.copied().unwrap_or_else(|| {
			let (_, d) = *down.expect("in one map or the other");
			(d[1], [d[0], d[3], d[4], 0, 0])
		});
		let peer_seq = v[3];
		let behind_secs = behind(&seals, seq, peer_seq, now);
		let silent_secs = now.saturating_sub(at);
		peers.push(Peer {
			node: node_name(id),
			at,
			silent_secs,
			// Either we noticed since its last beacon, or it has simply been
			// quiet for too long — a box that dies before writing the record
			// must still show as down.
			down: silent_secs > PEER_DOWN_SECS
				|| down.map(|(d_at, _)| *d_at >= at).unwrap_or(false),
			epoch: v[1],
			build: version_text(v[2]),
			seq: peer_seq,
			free_bytes: v[4],
			behind_secs,
			current: behind_secs == 0,
			synced_at: syncs.get(&id).copied(),
		});
	}
	peers.sort_by(|a, b| a.node.cmp(&b.node));

	let epoch = node_stream(db, FED_EPOCH)
		.map(|(_, v)| v[1])
		.chain(peers.iter().map(|p| p.epoch))
		.max()
		.unwrap_or(0);

	let fence = newest_node(db, FED_FENCE).map(|(at, v)| Fence {
		at,
		owner: node_name(v[0]),
		epoch: v[1],
		refused: v[2],
	});

	Status {
		now,
		seq,
		epoch,
		build: env!("CARGO_PKG_VERSION").to_string(),
		peers,
		fence,
	}
}

/// How old, here, the newest of this box's writes a peer holds is.
///
/// A peer at sequence `theirs` holds everything this pool had sealed by the
/// time it reached `theirs` — so the answer is the age of that seal, not a
/// difference between sequence numbers and not the age of its last beacon. A
/// peer that has never fallen behind, and a pool that has never sealed, both
/// answer `0`: current.
///
/// The peer's number is the one aggregate head its beacon records, so whose
/// log the seal is on — this box's — is the only name the row has. See
/// [`log_beacon`].
fn behind(seals: &[(u64, u64)], ours: u64, theirs: u64, now: u64) -> u64 {
	if theirs >= ours {
		return 0;
	}
	let at = seals
		.iter()
		.rev()
		.find(|(seq, _)| *seq <= theirs)
		.or(seals.first())
		.map(|(_, at)| *at);
	at.map(|at| now.saturating_sub(at)).unwrap_or(0)
}

/// The K-health column. See [`KHealth`] for why absence is silence.
pub fn k_health(db: &DatabaseReader) -> Option<KHealth> {
	let heal = newest_node(db, FED_HEAL).map(|(at, v)| Heal {
		at,
		checked: v[0],
		short: v[1],
		repaired: v[2],
		deferred: v[3],
		bytes_copied: v[4],
	});
	let stand = newest_node(db, FED_K_HEALTH);
	match (stand, heal) {
		(Some((at, v)), heal) => Some(KHealth {
			at,
			checked: v[0],
			short: v[1],
			worst_copies: v[2],
			wanted: v[3],
			households: v[4],
			heal,
		}),
		// A heal pass with no standing record still says how many blobs were
		// short; what the policy *wanted* is left at 0, and the readers stay
		// quiet about the parts that were never written down.
		(None, Some(heal)) => Some(KHealth {
			at: heal.at,
			checked: heal.checked,
			short: heal.short,
			worst_copies: 0,
			wanted: 0,
			households: 0,
			heal: Some(heal),
		}),
		(None, None) => None,
	}
}

/// Bytes as something a person reads, for the status block.
fn pretty_bytes(bytes: u64) -> String {
	const UNITS: [(&str, u64); 4] = [
		("TB", 1_000_000_000_000),
		("GB", 1_000_000_000),
		("MB", 1_000_000),
		("kB", 1_000),
	];
	for (unit, scale) in UNITS {
		if bytes >= scale {
			return format!("{:.1} {unit}", bytes as f64 / scale as f64);
		}
	}
	format!("{bytes} B")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_node_name_survives_the_round_trip() {
		// One quint in, the same quint out — the column is the name, not a
		// hash of it, so a merged log reads back as box names.
		let mut key = [0u8; 32];
		key[..2].copy_from_slice(&[0x3d, 0x9f]);
		let name = common::federation::Doc::node_name(&key);
		assert_eq!(node_name(node_id(&name)), name);
	}

	#[test]
	fn a_build_survives_the_round_trip() {
		assert_eq!(version_text(version_number("0.4.2")), "0.4.2");
		assert_eq!(version_number("0.4.2"), 4002);
	}

	#[test]
	fn bytes_read_like_a_person_wrote_them() {
		assert_eq!(pretty_bytes(0), "0 B");
		assert_eq!(pretty_bytes(812_000_000_000), "812.0 GB");
	}

	fn peer(node: &str, seq: u64, behind_secs: u64) -> Peer {
		Peer {
			node: node.into(),
			at: 1_000,
			silent_secs: 5,
			down: false,
			epoch: 48,
			build: "0.4.2".into(),
			seq,
			free_bytes: 812_000_000_000,
			behind_secs,
			current: behind_secs == 0,
			synced_at: Some(1_000),
		}
	}

	fn status_of(seq: u64, peers: Vec<Peer>) -> Status {
		Status {
			now: 1_005,
			seq,
			epoch: 48,
			build: "0.4.2".into(),
			peers,
			fence: None,
		}
	}

	/// The M1 question, both ways round. The second half is the one worth
	/// pinning: a box behind its own peer must not read as current merely
	/// because every peer has caught up with it.
	#[test]
	fn the_verdict_answers_the_question_in_both_directions() {
		let level = status_of(12, vec![peer("kilim", 12, 0)]);
		assert!(
			level.verdict().starts_with("Current"),
			"{}",
			level.verdict()
		);

		let theirs = status_of(12, vec![peer("kilim", 10, 7_200)]);
		assert!(
			theirs
				.verdict()
				.contains("kilim is 2 hour(s) behind your log"),
			"{}",
			theirs.verdict()
		);

		let ours = status_of(10, vec![peer("kilim", 14, 0)]);
		assert!(
			ours
				.verdict()
				.contains("this box is 4 seq behind the head kilim carries"),
			"{}",
			ours.verdict()
		);

		assert!(status_of(0, vec![]).verdict().contains("federation of one"));
	}

	/// Every column reads against ours, so nobody has to subtract.
	#[test]
	fn a_peer_row_carries_the_gap_and_not_just_the_number() {
		let mut behind = peer("kilim", 9, 7_200);
		behind.epoch = 47;
		behind.build = "0.4.1".into();
		let printed = status_of(12, vec![behind]).to_string();
		assert!(printed.contains("head 9 (-3)"), "{printed}");
		assert!(printed.contains("build 0.4.1 (ours 0.4.2)"), "{printed}");
		assert!(printed.contains("epoch 47 (newest 48)"), "{printed}");
		assert!(
			printed.contains("2 hour(s) behind your log"),
			"the gap names the log it is on: {printed}"
		);
		assert!(
			printed.contains("builds: kilim 0.4.1, this box 0.4.2"),
			"{printed}"
		);
	}
}
