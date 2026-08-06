//! Scrub, retention, and the mark-from-heads sweep.
//!
//! Every result here is a plain data struct rather than a log line: the pool
//! doesn't know vreji exists, and the caller writes `pool_scrub` / `pool_gc`
//! records straight off these fields.

use std::{collections::HashSet, fmt, str::FromStr};

use chrono::DateTime;
use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

use crate::{seal::Address, store::Store, PoolError, PoolResult};

/// How long a head may be older than *now* before the sweep refuses to run.
/// One day: comfortably longer than the 2-hourly seal cadence, short enough
/// that a wedged owner is noticed within a day.
pub const GC_GRACE_SECS: u64 = crate::SECS_IN_DAY;

/// What a scrub pass found. `corrupt` is the point of the whole exercise —
/// operating even one pool blind is how data dies silently.
#[derive(Serialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct ScrubResult {
	pub checked: usize,
	pub bytes: u64,
	pub corrupt: Vec<Address>,
	pub secs: u64,
}

impl ScrubResult {
	pub fn is_clean(&self) -> bool { self.corrupt.is_empty() }
}

/// Re-hashes every blob. No keys needed — that is the whole reason the
/// address is over the ciphertext.
pub fn scrub(store: &Store) -> PoolResult<ScrubResult> {
	let mut result = ScrubResult {
		secs: crate::now_secs(),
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
			let (count, unit) = term.split_at(term.len() - 1);
			let count: u32 = count
				.parse()
				.map_err(|_| PoolError::Format(format!("Bad retention term '{term}'")))?;
			match unit {
				"d" => out.daily = count,
				"m" => out.monthly = count,
				_ => {
					return Err(PoolError::Format(format!(
						"Bad retention unit '{unit}' in '{term}', want 'd' or 'm'"
					)))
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
	pub heads_kept: usize,
	pub heads_dropped: usize,
	/// Blobs reachable from the kept heads.
	pub marked: usize,
	pub swept: usize,
	pub bytes_freed: u64,
	/// `Some` means nothing was deleted and why.
	pub skipped: Option<GcSkipped>,
}

/// The freshness gate, sharp edge #2: deletion runs only while *every*
/// owner's head is younger than the grace window. Trivial with one owner —
/// which is exactly why it is written now and not during a partition.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct GcSkipped {
	pub dataset: String,
	/// `None` when the dataset has no head this pool can verify at all —
	/// unknown freshness is stale freshness.
	pub head_age_secs: Option<u64>,
	pub grace_secs: u64,
}

impl fmt::Display for GcSkipped {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		write!(f, "skipped, stale head: '{}' last sealed ", self.dataset)?;
		match self.head_age_secs {
			Some(age) => write!(f, "{age}s ago")?,
			None => write!(f, "never")?,
		}
		write!(f, " (grace {}s)", self.grace_secs)
	}
}
