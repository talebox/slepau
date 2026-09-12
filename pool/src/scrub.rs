//! Scrub, retention, and the mark-from-heads sweep.
//!
//! Every result here is a plain data struct rather than a log line: the pool
//! doesn't know vreji exists, and the caller writes `pool_scrub` / `pool_gc`
//! records straight off these fields.

use std::{
	collections::{BTreeMap, HashSet},
	fmt, fs,
	path::Path,
	str::FromStr,
};

use chrono::DateTime;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::{Budget, PoolError, PoolResult, seal::Address, store::Store};

/// How long a head may be older than the pool's reference clock before the
/// sweep refuses to run. One day: comfortably longer than the 2-hourly seal
/// cadence, short enough that a wedged owner is noticed within a day.
pub const GC_GRACE_SECS: u64 = crate::SECS_IN_DAY;

/// How long a blob must have been *seen* short before heal copies anything.
/// One hour: longer than any reboot, shorter than a working day, so a node
/// that comes back up does not re-replicate terabytes to answer a question
/// that answers itself the moment its peers are reachable again.
pub const HEAL_MISSING_FOR_SECS: u64 = 60 * 60;

/// `<pool>/heal.json` — the observation ledger [`HEAL_MISSING_FOR_SECS`]
/// is measured against. Beside the blobs rather than inside `fed/`, because
/// hysteresis is the pool's own bookkeeping and `fed/` is the placement
/// doc's room.
pub const HEAL_FILE: &str = "heal.json";

/// What a scrub pass found. `corrupt` is the point of the whole exercise —
/// operating even one pool blind is how data dies silently.
#[derive(Serialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct ScrubResult {
	pub checked: usize,
	pub bytes: u64,
	pub corrupt: Vec<Address>,
	/// Reachable from a head but not on disk — the loss a re-hash can't
	/// see, because a deleted blob is nothing to re-hash. Filled by
	/// [`crate::Pool::scrub`]; the keyless [`scrub`] can't know.
	pub missing: Vec<Address>,
	/// Heads the reachability walk had to skip — `missing` is only as
	/// complete as this is zero.
	pub unreadable_heads: usize,
	/// When the pass began — a timestamp, not a duration.
	pub started_secs: u64,
}

impl ScrubResult {
	pub fn is_clean(&self) -> bool {
		self.corrupt.is_empty() && self.missing.is_empty() && self.unreadable_heads == 0
	}
}

/// Re-hashes every blob. No keys needed — that is the whole reason the
/// address is over the ciphertext.
pub fn scrub(store: &Store) -> PoolResult<ScrubResult> {
	let mut result = ScrubResult {
		started_secs: crate::now_secs(),
		..Default::default()
	};
	for address in store.addresses()? {
		result.checked += 1;
		result.bytes += store.size_of(&address).unwrap_or(0);
		match store.get(&address) {
			Ok(_) => {},
			// `get` re-hashes; anything it refuses is a blob we can't trust
			Err(_) => result.corrupt.push(address),
		}
	}
	Ok(result)
}

/// `keep = "90d,12m"` — N daily snapshots, M monthly ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retention {
	pub daily: u32,
	pub monthly: u32,
}

impl Default for Retention {
	fn default() -> Self {
		Self {
			daily: 90,
			monthly: 12,
		}
	}
}

impl FromStr for Retention {
	type Err = PoolError;
	fn from_str(v: &str) -> PoolResult<Self> {
		let mut out = Retention {
			daily: 0,
			monthly: 0,
		};
		for term in v.split(',').map(str::trim).filter(|t| !t.is_empty()) {
			// By char, not by byte: this parses a config field and a placement
			// doc, and a multi-byte last character must be a refusal, not a
			// char-boundary panic.
			let (idx, unit) = term
				.char_indices()
				.last()
				.expect("terms are non-empty, filtered above");
			let count: u32 = term[..idx]
				.parse()
				.map_err(|_| PoolError::Format(format!("Bad retention term '{term}'")))?;
			match unit {
				'd' => out.daily = count,
				'm' => out.monthly = count,
				_ => {
					return Err(PoolError::Format(format!(
						"Bad retention unit '{unit}' in '{term}', want 'd' or 'm'"
					)));
				},
			}
		}
		if out.daily == 0 && out.monthly == 0 {
			return Err(PoolError::Format(format!("Retention '{v}' keeps nothing")));
		}
		Ok(out)
	}
}

impl fmt::Display for Retention {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		write!(f, "{}d,{}m", self.daily, self.monthly)
	}
}
impl Serialize for Retention {
	fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
		s.serialize_str(&self.to_string())
	}
}
impl<'de> Deserialize<'de> for Retention {
	fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		let v = String::deserialize(d)?;
		v.parse().map_err(de::Error::custom)
	}
}

impl Retention {
	/// Of `(seq, secs)` pairs, which sequences survive: the newest head in
	/// each of the last `daily` calendar days, the newest in each of the last
	/// `monthly` calendar months, and always the newest head overall (a pool
	/// that has been idle longer than the whole window still knows its state).
	pub fn select(&self, heads: &[(u64, u64)]) -> HashSet<u64> {
		let mut heads = heads.to_vec();
		heads.sort_by_key(|(seq, secs)| (*secs, *seq));
		let mut keep = HashSet::new();
		if let Some((seq, _)) = heads.last() {
			keep.insert(*seq);
		}
		let mut days: HashSet<String> = HashSet::new();
		let mut months: HashSet<String> = HashSet::new();
		for (seq, secs) in heads.iter().rev() {
			let (day, month) = buckets(*secs);
			if days.len() < self.daily as usize && days.insert(day) {
				keep.insert(*seq);
			}
			if months.len() < self.monthly as usize && months.insert(month) {
				keep.insert(*seq);
			}
		}
		keep
	}
}

/// Calendar day and month a timestamp falls in. Calendar, not "every 30
/// days": "12m" should mean twelve months a human can point at.
fn buckets(secs: u64) -> (String, String) {
	let t = DateTime::from_timestamp(secs as i64, 0).unwrap_or_default();
	(
		t.format("%Y-%m-%d").to_string(),
		t.format("%Y-%m").to_string(),
	)
}

/// What a GC pass did — or, when `skipped` is set, deliberately didn't.
#[derive(Serialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct GcResult {
	/// Heads that survived the pass. A *skipped* pass keeps every one of
	/// them: retiring a head is a deletion, and a partition pauses those.
	pub heads_kept: usize,
	pub heads_dropped: usize,
	/// Blobs reachable from the kept heads — counted even when the pass is
	/// skipped, because a partition pauses the sweep, not the looking.
	pub marked: usize,
	pub swept: usize,
	pub bytes_freed: u64,
	/// Carrier-signed channel heads the mark couldn't follow to their blobs
	/// — junk with a made-up manifest, or a release whose blobs haven't
	/// arrived yet. Skipped, never a freeze; counted here so the caller can
	/// say so out loud. Once one has sat unresolvable for a whole grace
	/// window it is forgotten, and counts in `heads_dropped` too.
	pub unresolvable: usize,
	/// Owner heads on disk this box couldn't believe — bad bytes, a bad
	/// signature, a key nothing ever enrolled. Each one is a snapshot whose
	/// blobs the mark can't reach, so the first of them holds every
	/// deletion ([`GcSkipped::UnbelievableHead`]) until a human puts the
	/// file right or takes it away (POOL-5).
	pub unbelievable: usize,
	/// `Some` means nothing was deleted and why.
	pub skipped: Option<GcSkipped>,
}

/// Why a GC pass deleted nothing. Four gates, one behaviour: marking
/// still runs, deletion waits.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub enum GcSkipped {
	/// The freshness gate, sharp edge #2: deletion runs only while *every*
	/// owner's head is younger than the grace window. Trivial with one
	/// owner — which is exactly why it is written now and not during a
	/// partition.
	StaleHead {
		dataset: String,
		/// `None` when the dataset has no head this pool can verify at all —
		/// unknown freshness is stale freshness.
		head_age_secs: Option<u64>,
		grace_secs: u64,
	},
	/// The boot-order fence: a placement doc sits on disk
	/// ([`crate::FED_DOC_FILE`]) and nothing has applied it to this handle
	/// yet ([`crate::Pool::enroll`]). A peer's head this box hasn't been
	/// told to believe would hold the sweep anyway ([`Self::UnbelievableHead`]);
	/// this says the real reason first.
	DocUnapplied,
	/// An owner head file this box can't believe: it parses as no head, or
	/// its signature doesn't verify against any key that was ever enrolled
	/// here. Its blobs can't be marked, so nothing may be swept — the
	/// strict twin of the mark's refusal on a manifest it can't read, and
	/// the opposite of quietly forfeiting the snapshot (POOL-5).
	UnbelievableHead {
		dataset: String,
		seq: u64,
		why: String,
	},
	/// The registered [`crate::MarkSource`] couldn't be read, so the mark
	/// set is partial and deletion would be guesswork. Live originals no
	/// head reaches live behind it (kurji's uploads): a source that won't
	/// read holds the sweep exactly as an unreadable owner manifest does,
	/// and says so instead of silently forgetting the bytes.
	Marks { why: String },
}

impl fmt::Display for GcSkipped {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::StaleHead {
				dataset,
				head_age_secs,
				grace_secs,
			} => {
				write!(f, "skipped, stale head: '{dataset}' last sealed ")?;
				match head_age_secs {
					Some(age) => write!(f, "{age}s ago")?,
					None => write!(f, "never")?,
				}
				write!(f, " (grace {grace_secs}s)")
			},
			Self::DocUnapplied => write!(
				f,
				"skipped, the placement doc hasn't been applied yet — heads its \
				 peers signed would read as strangers', so nothing is deleted until \
				 it is"
			),
			Self::UnbelievableHead { dataset, seq, why } => write!(
				f,
				"skipped, can't believe heads/{dataset}/{seq:020}.json ({why}) — \
				 nothing is deleted until it's put right or taken away"
			),
			Self::Marks { why } => write!(
				f,
				"skipped, the registered mark source couldn't be read ({why}) — \
				 its live originals can't be marked, so nothing is deleted until it \
				 can"
			),
		}
	}
}

/// What one heal pass may spend, and how patient it is before it spends it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HealOpts {
	/// A blob must have been observed short for at least this long before a
	/// single byte is copied. `0` repairs on sight, which is what a test or
	/// a human draining a node on purpose wants and what a scheduled pass
	/// must never be given.
	pub missing_for_secs: u64,
	/// The same [`Budget`] a seal takes, for the same reason: onboarding a
	/// node means dragging the whole pool across a domestic uplink, and the
	/// box has to keep answering HTTP while it happens.
	pub budget: Budget,
}

impl Default for HealOpts {
	fn default() -> Self {
		Self {
			missing_for_secs: HEAL_MISSING_FOR_SECS,
			budget: Budget::unlimited(),
		}
	}
}

/// What one heal pass did. Everything a `fed_heal` vreji record wants, and
/// nothing that knows vreji exists.
#[derive(Serialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct HealResult {
	pub checked: usize,
	/// Blobs found below their policy — before hysteresis has any say.
	pub short: usize,
	/// The fewest households any one checked blob was down to, *after*
	/// whatever this pass managed to repair.
	///
	/// A household, not a machine: the census dedups roofs. The one number
	/// that separates "seven blobs are a household short" from "one blob is
	/// down to one household", which are the same `short` count and very
	/// different evenings. Only meaningful when `checked > 0`: a pass that
	/// looked at nothing didn't say, and a `0` from a pass that *did* look
	/// means a blob is at zero copies — the loudest number there is, never
	/// one to stay quiet about.
	pub worst_copies: usize,
	/// Copies actually placed, which is not the same as blobs made whole: a
	/// blob two households short and repaired once counts one here and stays
	/// short.
	pub repaired: usize,
	pub bytes_copied: u64,
	/// Short, but not for long enough yet. A first sighting always lands
	/// here — that is the whole point of the ledger.
	pub deferred: usize,
	/// The [`Budget`] ran out with blobs left to check. A pause, not a
	/// failure: the ledger remembers, so the next pass picks up where this
	/// one stopped.
	pub budget_exhausted: bool,
	/// Heads the pass had to skip (unreadable, unbelievable) — those
	/// datasets were tended only as far as their readable heads reach.
	pub unreadable_heads: usize,
	/// When the pass began — a timestamp, not a duration.
	pub started_secs: u64,
}

/// When each address was first *seen* short, so that "missing" can mean
/// missing rather than "missing since the last time this process started".
///
/// Without this on disk, hysteresis resets on every boot and a node that
/// restarts hourly repairs nothing, ever — or, with the window turned down
/// to compensate, repairs everything on every restart. The file is small
/// (one line per blob that is currently short, pruned on every complete
/// pass), and losing it costs one window's delay and nothing else.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
#[serde(default)]
pub struct HealLedger {
	/// Address → UNIX seconds of the first sighting.
	pub since: BTreeMap<Address, u64>,
}

impl HealLedger {
	/// Reads the ledger, or an empty one.
	///
	/// A ledger that won't parse is discarded rather than fatal — unlike the
	/// boot state ([`crate::release::Boots::read`]), which remembers poisoned
	/// builds and refuses. This file only *delays* repairs: losing it costs
	/// one window, and the file whose job is to delay must not be the one
	/// that stops a pool maintaining itself.
	pub fn read(path: &Path) -> Self {
		let Ok(text) = fs::read(path) else {
			return Self::default();
		};
		serde_json::from_slice(&text).unwrap_or_else(|e| {
			log::warn!("Ignoring unreadable heal ledger {path:?}: {e}");
			Self::default()
		})
	}

	/// `.part`-then-rename, like every other small file here.
	pub fn write(&self, path: &Path) -> PoolResult<()> {
		let text = serde_json::to_vec(self)
			.map_err(|e| PoolError::Format(format!("{path:?}: {e}")))?;
		crate::store::write_atomic(path, &text)
	}
}
