//! The retention sweep (docs/persistence.md, "Retention"): one
//! implementation, a policy per dataset.
//!
//! Sonnerie keeps what it's given forever — neither store does retention
//! on its own — so this owns it, once, for both tenants of the box's log:
//!
//! - **vreji**, the activity records, keeps everything by default; a
//!   window (`LOG_RETENTION_DAYS`) drops rows older than it.
//! - **samn**, the radio readings, keeps a year raw and folds older rows
//!   into 5-minute means — one reading per limb per bucket, stamped at
//!   the bucket's start. Raw cadence matters for a week of debugging, not
//!   for last spring's temperature graph.
//!
//! **How a fold lands.** Sonnerie is append-only with delete *markers*: a
//! marker hides the rows of every transaction file sorted before it, and
//! nothing after. So the means are committed first, under a name that
//! sorts *after* the markers, and the markers last — a crash between the
//! two leaves raws and means side by side, and the next sweep folds from
//! the raws again rather than losing either. The next major compaction
//! (the same loop, right after) rewrites `main` without the hidden rows
//! and drops the markers.
//!
//! **Idempotent, and it folds only what it understands.** A bucket
//! holding exactly one row stamped at its start is a mean already; a
//! sweep that finds nothing else writes nothing. A row it can't read — a
//! format it doesn't know, a payload that won't decode — is carried
//! verbatim, never dropped.

use std::{
	fs, io,
	ops::Bound,
	path::{Path, PathBuf},
	time::Duration,
};

use base64::prelude::*;
use log::warn;
use samn_common::node::{Actuator, Limb, LimbType, NodeInfo, Sensor};
use serde::de::DeserializeOwned;
use sonnerie::{CreateTx, DatabaseReader, Record, record};

use crate::{
	samn::{PREFIX, encode_binary_base64, parse_key},
	utils::SECS_IN_DAY,
};

/// What a dataset keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Policy {
	/// Everything, forever — vreji's default.
	Keep,
	/// Rows older than `keep` go. Never under a day: a window that short
	/// is nobody's intent, and it would let a sweep hide every row of a
	/// quiet box between two compactions.
	Window { keep: Duration },
	/// Rows older than `raw_for` fold into `bucket`-wide means; newer rows
	/// stay raw — samn's.
	Downsample { raw_for: Duration, bucket: Duration },
}

impl Policy {
	/// vreji's knob, as the environment spells it: unset, empty or `0`
	/// keeps everything; `N` keeps the last N days. Garbage keeps
	/// everything too — and says so, once, at boot.
	pub fn window_days(text: Option<String>) -> Policy {
		let text = text.unwrap_or_default();
		let text = text.trim();
		if text.is_empty() {
			return Policy::Keep;
		}
		match text.parse::<u64>() {
			Ok(0) => Policy::Keep,
			Ok(days) => Policy::Window {
				keep: Duration::from_secs(days * SECS_IN_DAY),
			},
			Err(_) => {
				warn!(
					"LOG_RETENTION_DAYS is '{text}', not a number of days — keeping everything."
				);
				Policy::Keep
			},
		}
	}
}

/// Whose rows: the log is one database for the whole box, so a dataset
/// is a set of key ranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dataset {
	/// `samn_%` — every radio reading.
	Samn,
	/// Everything else — what every other slepau records.
	Vreji,
}

impl Dataset {
	/// The key ranges, first inclusive and last exclusive, `""` for
	/// unbounded — the shape both the reader and a delete marker take.
	fn ranges(self) -> Vec<(String, String)> {
		let samn = format!("{PREFIX}_");
		let past_samn = after_prefix(&samn);
		match self {
			Dataset::Samn => vec![(samn, past_samn)],
			Dataset::Vreji => vec![(String::new(), samn), (past_samn, String::new())],
		}
	}
}

/// The first key past every key that starts with `prefix`: its last byte
/// bumped by one (`samn_` → `` samn` ``). Keys are ASCII, so the bump is a
/// character.
fn after_prefix(prefix: &str) -> String {
	let mut bytes = prefix.as_bytes().to_vec();
	if let Some(last) = bytes.last_mut() {
		*last += 1;
	}
	String::from_utf8(bytes).expect("an ASCII prefix bumped by one is still ASCII")
}

/// One dataset and what it keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sweep {
	pub dataset: Dataset,
	pub policy: Policy,
}

/// What a sweep did — all zero when there was nothing to do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Swept {
	/// Rows dropped for good: a window's expiry.
	pub dropped: u64,
	/// Raw rows folded into means.
	pub folded: u64,
	/// Mean rows written.
	pub means: u64,
	/// Rows inside a fold window the sweep couldn't read, carried verbatim.
	pub carried: u64,
}

impl Swept {
	pub fn is_nothing(&self) -> bool { *self == Self::default() }
}

impl std::fmt::Display for Swept {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		let mut parts = Vec::new();
		if self.dropped > 0 {
			parts.push(format!("dropped {} row(s)", self.dropped));
		}
		if self.means > 0 {
			parts.push(format!(
				"folded {} row(s) into {} mean(s)",
				self.folded, self.means
			));
		}
		if self.carried > 0 {
			parts.push(format!("carried {} row(s) it couldn't read", self.carried));
		}
		if parts.is_empty() {
			parts.push("nothing to do".into());
		}
		write!(f, "{}", parts.join(", "))
	}
}

impl Sweep {
	/// samn's: a year raw, then 5-minute means.
	pub fn samn() -> Self {
		Self {
			dataset: Dataset::Samn,
			policy: Policy::Downsample {
				raw_for: Duration::from_secs(365 * SECS_IN_DAY),
				bucket: Duration::from_secs(5 * 60),
			},
		}
	}

	/// vreji's, on its knob (see [`Policy::window_days`]).
	pub fn vreji(policy: Policy) -> Self {
		Self {
			dataset: Dataset::Vreji,
			policy,
		}
	}

	/// One pass over the log at `dir`, as of `now` (seconds).
	pub fn run(&self, dir: &Path, now: u64) -> io::Result<Swept> {
		match &self.policy {
			Policy::Keep => Ok(Swept::default()),
			Policy::Window { keep } => {
				let keep = keep.as_secs().max(SECS_IN_DAY);
				expire(dir, &self.dataset.ranges(), now.saturating_sub(keep))
			},
			Policy::Downsample { raw_for, bucket } => {
				let bucket = bucket.as_secs().max(1);
				// Aligned down to a bucket, so no bucket ever straddles the
				// cutoff — half folded now, half raw until the next sweep
				let cutoff = now.saturating_sub(raw_for.as_secs()) / bucket * bucket;
				downsample(dir, &self.dataset.ranges(), cutoff, bucket)
			},
		}
	}
}

const NANOS: u64 = 1_000_000_000;

fn bounds<'a>(first: &'a str, last: &'a str) -> (Bound<&'a str>, Bound<&'a str>) {
	let lo = if first.is_empty() {
		Bound::Unbounded
	} else {
		Bound::Included(first)
	};
	let hi = if last.is_empty() {
		Bound::Unbounded
	} else {
		Bound::Excluded(last)
	};
	(lo, hi)
}

fn write_err(e: sonnerie::WriteFailure) -> io::Error {
	io::Error::other(format!("{e:?}"))
}

/// The window policy: one delete marker per key range that still holds a
/// row older than `cutoff` (seconds). Counted first, so the marker is only
/// ever written over something — and the log line is honest.
fn expire(dir: &Path, ranges: &[(String, String)], cutoff: u64) -> io::Result<Swept> {
	let db = DatabaseReader::new(dir)?;
	let cutoff_ns = cutoff * NANOS;
	let mut swept = Swept::default();
	for (first, last) in ranges {
		let old = db
			.get_range(bounds(first, last))
			.into_iter()
			.filter(|r| r.timestamp_nanos() < cutoff_ns)
			.count() as u64;
		if old == 0 {
			continue;
		}
		let mut tx = CreateTx::new(dir)?;
		tx.delete(first, last, 0, cutoff_ns, "%")
			.map_err(write_err)?;
		tx.commit()?;
		swept.dropped += old;
	}
	Ok(swept)
}

/// One row as the fold sees it: its stamp, its bytes, and — when the
/// sweep could read it — its reading.
struct Row {
	nanos: u64,
	format: String,
	raw: Vec<u8>,
	reading: Option<Reading>,
}

enum Reading {
	Limb(Limb),
	Info(NodeInfo),
}

impl Row {
	fn read(r: &Record, is_limb: bool) -> Self {
		let reading = (r.format() == "s")
			.then(|| r.get_checked::<&str>(0).ok())
			.flatten()
			.and_then(|text| {
				if is_limb {
					decode::<Limb>(text).map(Reading::Limb)
				} else {
					decode::<NodeInfo>(text).map(Reading::Info)
				}
			});
		Self {
			nanos: r.timestamp_nanos(),
			format: r.format().to_owned(),
			raw: r.raw().to_vec(),
			reading,
		}
	}
}

/// samn's base64 postcard, read without panicking — the one in
/// [`crate::samn`] unwraps, which is right for the radio loop's own bytes
/// and wrong for a sweep over years of somebody's disk.
fn decode<T: DeserializeOwned>(text: &str) -> Option<T> {
	let bytes = BASE64_STANDARD.decode(text).ok()?;
	postcard::from_bytes(&bytes).ok()
}

/// The fold's per-key state: the bucket being gathered and, once a bucket
/// needed work, where this key's delete window opens.
struct KeyFold {
	key: String,
	is_limb: bool,
	/// The rest of this key is past the cutoff, or the key isn't samn's.
	done: bool,
	window_from: Option<u64>,
	bucket: Option<(u64, Vec<Row>)>,
}

/// The downsample policy, streamed key by key in the reader's order: rows
/// older than `cutoff` (seconds, bucket-aligned) fold into one mean per
/// `bucket` (seconds), stamped at the bucket's start.
fn downsample(
	dir: &Path,
	ranges: &[(String, String)],
	cutoff: u64,
	bucket: u64,
) -> io::Result<Swept> {
	let db = DatabaseReader::new(dir)?;
	let cutoff_ns = cutoff * NANOS;
	let bucket_ns = bucket * NANOS;
	let mut fold = CreateTx::new(dir)?;
	// (key, from nanos): the delete windows, one per key that folded
	let mut deletes: Vec<(String, u64)> = Vec::new();
	let mut swept = Swept::default();

	for (first, last) in ranges {
		let mut cur: Option<KeyFold> = None;
		for r in db.get_range(bounds(first, last)) {
			if cur.as_ref().is_none_or(|k| k.key != r.key()) {
				if let Some(k) = cur.take() {
					finish_key(k, &mut fold, &mut deletes, &mut swept)?;
				}
				let parsed = parse_key(r.key());
				cur = Some(KeyFold {
					key: r.key().to_owned(),
					is_limb: parsed.is_some_and(|(_, limb)| limb.is_some()),
					done: parsed.is_none(),
					window_from: None,
					bucket: None,
				});
			}
			let k = cur.as_mut().expect("just set");
			if k.done {
				continue;
			}
			if r.timestamp_nanos() >= cutoff_ns {
				// Sorted by time within a key: everything after is recent
				flush_bucket(k, &mut fold, &mut swept)?;
				k.done = true;
				continue;
			}
			let start = r.timestamp_nanos() / bucket_ns * bucket_ns;
			if k.bucket.as_ref().is_some_and(|(s, _)| *s != start) {
				flush_bucket(k, &mut fold, &mut swept)?;
			}
			let is_limb = k.is_limb;
			k.bucket
				.get_or_insert_with(|| (start, Vec::new()))
				.1
				.push(Row::read(&r, is_limb));
		}
		if let Some(k) = cur.take() {
			finish_key(k, &mut fold, &mut deletes, &mut swept)?;
		}
	}
	drop(db);

	if deletes.is_empty() {
		// Nothing folded: the transaction rolls back with its tmp file
		return Ok(swept);
	}
	// The means first, under the name that sorts last; then the markers.
	// A crash in between leaves both raws and means — see the module doc.
	let names = reserve(dir, deletes.len() + 1)?;
	let land = || -> io::Result<()> {
		fold.commit_to(&names[deletes.len()])?;
		for ((key, from), name) in deletes.iter().zip(&names) {
			let mut tx = CreateTx::new(dir)?;
			tx.delete(key, "", *from, cutoff_ns, key)
				.map_err(write_err)?;
			tx.commit_to(name)?;
		}
		Ok(())
	};
	if let Err(e) = land() {
		for name in &names {
			if fs::metadata(name).is_ok_and(|m| m.len() == 0) {
				fs::remove_file(name).ok();
			}
		}
		return Err(e);
	}
	Ok(swept)
}

/// A key's last bucket, then its delete window if one opened.
fn finish_key(
	mut k: KeyFold,
	fold: &mut CreateTx,
	deletes: &mut Vec<(String, u64)>,
	swept: &mut Swept,
) -> io::Result<()> {
	flush_bucket(&mut k, fold, swept)?;
	if let Some(from) = k.window_from {
		deletes.push((k.key, from));
	}
	Ok(())
}

/// One bucket decided: a lone row at the start is a mean already, readable
/// rows fold into one, and whatever else is in a window rides through
/// verbatim.
fn flush_bucket(
	k: &mut KeyFold,
	fold: &mut CreateTx,
	swept: &mut Swept,
) -> io::Result<()> {
	let Some((start, rows)) = k.bucket.take() else {
		return Ok(());
	};
	let readable = rows.iter().filter(|r| r.reading.is_some()).count();
	let already_a_mean = rows.len() == 1 && readable == 1 && rows[0].nanos == start;
	let nothing_to_fold = readable == 0;
	if already_a_mean || nothing_to_fold {
		if k.window_from.is_some() {
			// Inside this key's delete window: it has to ride through
			for row in &rows {
				fold
					.add_record_raw(&k.key, &row.format, &row.raw)
					.map_err(write_err)?;
				swept.carried += 1;
			}
		}
		return Ok(());
	}

	// A prior mean sits at the bucket's start only when a sweep crashed
	// between its means and its markers; the raws beside it are the truth
	let raws: Vec<&Row> = rows
		.iter()
		.filter(|r| r.reading.is_some() && r.nanos != start)
		.collect();
	let readings: Vec<&Reading> = if raws.is_empty() {
		rows.iter().filter_map(|r| r.reading.as_ref()).collect()
	} else {
		raws.iter().filter_map(|r| r.reading.as_ref()).collect()
	};
	let mean = fold_readings(&readings);
	let at =
		chrono::DateTime::from_timestamp((start / NANOS) as i64, (start % NANOS) as u32)
			.expect("a bucket start is a real instant")
			.naive_utc();
	fold
		.add_record(&k.key, at, record(mean))
		.map_err(write_err)?;
	swept.folded +=
		rows.len() as u64 - rows.iter().filter(|r| r.reading.is_none()).count() as u64;
	swept.means += 1;
	for row in rows.iter().filter(|r| r.reading.is_none()) {
		fold
			.add_record_raw(&k.key, &row.format, &row.raw)
			.map_err(write_err)?;
		swept.carried += 1;
	}
	k.window_from.get_or_insert(start);
	Ok(())
}

/// The mean of a bucket's readings, in the wire's own base64 postcard.
fn fold_readings(readings: &[&Reading]) -> String {
	let last = readings
		.last()
		.expect("a bucket folds at least one reading");
	match last {
		// A node's info (board, heartbeat) is a fact, not a series: the last
		Reading::Info(info) => encode_binary_base64(info),
		Reading::Limb(last) => {
			let limbs: Vec<&Limb> = readings
				.iter()
				.filter_map(|r| match r {
					Reading::Limb(l) => Some(l),
					Reading::Info(_) => None,
				})
				.collect();
			encode_binary_base64(&Limb(last.0, mean_limb(&limbs, &last.1)))
		},
	}
}

/// The bucket's mean for one limb: sensors average, a light is on if it
/// was on at all (the UI's own rule for a period), and a bucket whose
/// readings don't agree on what the limb is keeps the last.
fn mean_limb(limbs: &[&Limb], last: &LimbType) -> LimbType {
	match last {
		LimbType::Sensor {
			report_interval,
			data: last_data,
		} => {
			let data: Vec<&Sensor> = limbs
				.iter()
				.filter_map(|l| match &l.1 {
					LimbType::Sensor { data, .. } => data.as_ref(),
					LimbType::Actuator(_) => None,
				})
				.collect();
			LimbType::Sensor {
				report_interval: *report_interval,
				data: mean_sensor(&data).or_else(|| last_data.clone()),
			}
		},
		LimbType::Actuator(Actuator::Light(last_on)) => {
			let any_on = limbs
				.iter()
				.any(|l| matches!(l.1, LimbType::Actuator(Actuator::Light(true))));
			LimbType::Actuator(Actuator::Light(any_on || *last_on))
		},
	}
}

/// The arithmetic mean of readings of one kind; `None` when there are
/// none, and the last reading when the kinds disagree.
fn mean_sensor(data: &[&Sensor]) -> Option<Sensor> {
	let last = *data.last()?;
	let n = data.len() as f64;
	let mean = |sum: f64| (sum / n).round();
	match last {
		Sensor::Battery(_) => {
			let sum: f64 = data
				.iter()
				.map(|s| match s {
					Sensor::Battery(v) => *v as f64,
					_ => return f64::NAN,
				})
				.sum();
			(!sum.is_nan()).then(|| Sensor::Battery(mean(sum) as u8))
		},
		Sensor::TempHum(_) => {
			let (temp, hum): (f64, f64) = data
				.iter()
				.map(|s| match s {
					Sensor::TempHum((t, h)) => (*t as f64, *h as f64),
					_ => (f64::NAN, f64::NAN),
				})
				.fold((0.0, 0.0), |(t, h), (t1, h1)| (t + t1, h + h1));
			(!temp.is_nan()).then(|| Sensor::TempHum((mean(temp) as i16, mean(hum) as u8)))
		},
		Sensor::Current(_) => {
			let sum: f64 = data
				.iter()
				.map(|s| match s {
					Sensor::Current(v) => *v as f64,
					_ => return f64::NAN,
				})
				.sum();
			(!sum.is_nan()).then(|| Sensor::Current(mean(sum) as u16))
		},
	}
	.or(Some(last.clone()))
}

/// `n` consecutive transaction names, claimed now so they sort after
/// every file already there and before anything written later — the
/// order that makes the means outlive the markers.
fn reserve(dir: &Path, n: usize) -> io::Result<Vec<PathBuf>> {
	let mut t = std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map_err(io::Error::other)?
		.as_nanos() as u64;
	loop {
		let names: Vec<PathBuf> = (0..n as u64)
			.map(|i| dir.join(format!("tx.{:016x}", t + i)))
			.collect();
		let mut claimed = Vec::with_capacity(n);
		for name in &names {
			match fs::OpenOptions::new()
				.write(true)
				.create_new(true)
				.open(name)
			{
				Ok(_) => claimed.push(name),
				Err(e) if e.kind() == io::ErrorKind::AlreadyExists => break,
				Err(e) => return Err(e),
			}
		}
		if claimed.len() == n {
			return Ok(names);
		}
		// Somebody holds one of them: let go and try the next stretch
		for name in claimed {
			fs::remove_file(name).ok();
		}
		t += n as u64;
	}
}

#[cfg(test)]
mod tests {
	use chrono::NaiveDateTime;
	use samn_common::node::Board;
	use sonnerie::record;

	use super::*;
	use crate::{
		samn::{limb_key, node_key},
		test_env::TmpDir,
	};

	const NOW: u64 = 1_800_000_000;
	const DAY: u64 = SECS_IN_DAY;
	const NODE: u32 = 0x1234_5678;

	fn at(secs: u64) -> NaiveDateTime {
		chrono::DateTime::from_timestamp(secs as i64, 0)
			.unwrap()
			.naive_utc()
	}

	fn temp(t: i16, h: u8) -> String {
		encode_binary_base64(&Limb(1, LimbType::Sensor {
			report_interval: 60,
			data: Some(Sensor::TempHum((t, h))),
		}))
	}

	fn light(on: bool) -> String {
		encode_binary_base64(&Limb(2, LimbType::Actuator(Actuator::Light(on))))
	}

	fn info(heartbeat: u16) -> String {
		encode_binary_base64(&NodeInfo {
			board: Board::SamnV9,
			heartbeat_interval: heartbeat,
		})
	}

	/// A log folder with an empty `main`, the way [`crate::sonnerie::init`]
	/// leaves one.
	fn log(test: &str) -> TmpDir {
		let dir = TmpDir::new("retention", test);
		fs::write(dir.join("main"), "").unwrap();
		dir
	}

	/// Every row as `(key, seconds, payload)` — the whole log, comparable.
	fn rows(dir: &Path) -> Vec<(String, u64, String)> {
		DatabaseReader::new(dir)
			.unwrap()
			.get_range(..)
			.into_iter()
			.map(|r| {
				let payload = match r.format() {
					"s" => r.get::<String>(0),
					"ss" => format!("{} {}", r.get::<String>(0), r.get::<String>(1)),
					f => format!("<{f}>"),
				};
				(r.key().to_owned(), r.timestamp_nanos() / NANOS, payload)
			})
			.collect()
	}

	/// One transaction of `(key, seconds, string column)` rows, sorted the
	/// way sonnerie wants them.
	fn write(dir: &Path, mut entries: Vec<(String, u64, String)>) {
		entries.sort();
		let mut t = CreateTx::new(dir).unwrap();
		for (key, secs, value) in entries {
			t.add_record(&key, at(secs), record(value)).unwrap();
		}
		t.commit().unwrap();
	}

	/// The mixed log every vreji test starts from: activity rows on either
	/// side of samn's keys, old and recent, plus a samn row of each age.
	fn mixed(dir: &Path) {
		let mut t = CreateTx::new(dir).unwrap();
		let old = NOW - 400 * DAY;
		let recent = NOW - DAY;
		t.add_record("auth_login", at(old), record("1.2.3.4").add("grandma"))
			.unwrap();
		t.add_record("auth_login", at(recent), record("1.2.3.4").add("grandma"))
			.unwrap();
		t.add_record(&limb_key(NODE, 1), at(old), record(temp(2000, 50)))
			.unwrap();
		t.add_record(&limb_key(NODE, 1), at(recent), record(temp(2000, 50)))
			.unwrap();
		t.add_record("zarci_sale", at(old), record("1.2.3.4").add("john12"))
			.unwrap();
		t.add_record("zarci_sale", at(recent), record("1.2.3.4").add("john12"))
			.unwrap();
		t.commit().unwrap();
	}

	/// vreji's default: indefinite. Old rows are the ones people grep.
	#[test]
	fn vrejis_default_keeps_every_record() {
		let dir = log("keep");
		mixed(&dir);
		let before = rows(&dir);
		assert_eq!(before.len(), 6);

		let swept = Sweep::vreji(Policy::window_days(None))
			.run(&dir, NOW)
			.unwrap();
		assert!(swept.is_nothing(), "{swept}");
		assert_eq!(rows(&dir), before);
		assert_eq!(Policy::window_days(Some("0".into())), Policy::Keep);
		assert_eq!(Policy::window_days(Some("nope".into())), Policy::Keep);
	}

	/// A configured window drops the rows older than it — on both sides
	/// of samn's keys, and never samn's own — and a major compaction
	/// afterwards agrees with the reader.
	#[test]
	fn a_configured_window_drops_the_older_rows_and_leaves_samns_alone() {
		let dir = log("window");
		mixed(&dir);

		let sweep = Sweep::vreji(Policy::window_days(Some("90".into())));
		let swept = sweep.run(&dir, NOW).unwrap();
		assert_eq!(swept, Swept {
			dropped: 2,
			..Default::default()
		});
		let keys: Vec<(String, u64)> =
			rows(&dir).into_iter().map(|(k, s, _)| (k, s)).collect();
		assert_eq!(keys, vec![
			("auth_login".to_string(), NOW - DAY),
			(limb_key(NODE, 1), NOW - 400 * DAY),
			(limb_key(NODE, 1), NOW - DAY),
			("zarci_sale".to_string(), NOW - DAY),
		]);

		// Idempotent: a second pass finds nothing older than the window
		assert!(sweep.run(&dir, NOW).unwrap().is_nothing());
		let after = rows(&dir);
		sonnerie::compact(&dir, true).unwrap();
		assert_eq!(
			rows(&dir),
			after,
			"the compaction kept exactly what the reader showed"
		);
	}

	/// samn's: a year raw, then one mean per 5 minutes per limb, stamped
	/// at the bucket's start — sensors average, a light is on if it was on,
	/// a node's info keeps its last word — and recent rows stay raw.
	#[test]
	fn samns_year_old_rows_become_five_minute_means_and_recent_rows_stay_raw() {
		let dir = log("downsample");
		let old = (NOW - 400 * DAY) / 300 * 300; // a bucket start, 400 days back
		let recent = NOW - DAY;
		write(&dir, vec![
			(limb_key(NODE, 1), old + 10, temp(2000, 50)),
			(limb_key(NODE, 1), old + 70, temp(2200, 60)),
			(limb_key(NODE, 1), old + 130, temp(2100, 40)),
			(limb_key(NODE, 2), old + 20, light(false)),
			(limb_key(NODE, 2), old + 80, light(true)),
			(limb_key(NODE, 2), old + 140, light(false)),
			(node_key(NODE), old + 30, info(60)),
			(node_key(NODE), old + 90, info(120)),
			(limb_key(NODE, 1), recent, temp(1900, 55)),
			(limb_key(NODE, 1), recent + 60, temp(1950, 56)),
			(limb_key(NODE, 1), recent + 120, temp(2000, 57)),
		]);

		let swept = Sweep::samn().run(&dir, NOW).unwrap();
		assert_eq!(swept, Swept {
			folded: 8,
			means: 3,
			..Default::default()
		});
		assert_eq!(rows(&dir), vec![
			(node_key(NODE), old, info(120)),
			(limb_key(NODE, 1), old, temp(2100, 50)),
			(limb_key(NODE, 1), recent, temp(1900, 55)),
			(limb_key(NODE, 1), recent + 60, temp(1950, 56)),
			(limb_key(NODE, 1), recent + 120, temp(2000, 57)),
			(limb_key(NODE, 2), old, light(true)),
		]);
	}

	/// A second sweep over a folded log writes nothing, and the log reads
	/// the same before and after the compaction that applies the markers.
	#[test]
	fn the_sweep_is_idempotent() {
		let dir = log("idempotent");
		let old = (NOW - 400 * DAY) / 300 * 300;
		write(&dir, vec![
			(limb_key(NODE, 1), old + 10, temp(2000, 50)),
			(limb_key(NODE, 1), old + 70, temp(2200, 60)),
			(limb_key(NODE, 1), old + 310, temp(1000, 10)),
			(limb_key(NODE, 1), NOW - DAY, temp(1900, 55)),
		]);
		let sweep = Sweep::samn();
		assert_eq!(sweep.run(&dir, NOW).unwrap().means, 2);
		let once = rows(&dir);
		assert_eq!(once.len(), 3);

		let again = sweep.run(&dir, NOW).unwrap();
		assert!(again.is_nothing(), "{again}");
		assert_eq!(rows(&dir), once);

		sonnerie::compact(&dir, true).unwrap();
		assert_eq!(
			rows(&dir),
			once,
			"compaction kept the means and lost the raws"
		);
		assert!(sweep.run(&dir, NOW).unwrap().is_nothing());
		assert_eq!(rows(&dir), once);

		// Time passes: the next bucket ages past the year and folds alone
		let later = sweep.run(&dir, NOW + 2 * DAY).unwrap();
		assert_eq!(later.means, 0, "nothing else crossed the line: {later}");
	}

	/// A row the sweep can't read — a payload that won't decode, a
	/// format it doesn't know — rides through a fold verbatim.
	#[test]
	fn a_row_the_sweep_cant_read_is_carried_not_lost() {
		let dir = log("carry");
		let old = (NOW - 400 * DAY) / 300 * 300;
		let key = limb_key(NODE, 1);
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record(&key, at(old + 10), record(temp(2000, 50)))
			.unwrap();
		t.add_record(&key, at(old + 40), record("not base64 at all!"))
			.unwrap();
		t.add_record(&key, at(old + 70), record(2000_u64).add(50_u64))
			.unwrap();
		t.add_record(&key, at(old + 130), record(temp(2200, 60)))
			.unwrap();
		t.commit().unwrap();

		let swept = Sweep::samn().run(&dir, NOW).unwrap();
		assert_eq!(swept, Swept {
			folded: 2,
			means: 1,
			carried: 2,
			..Default::default()
		});
		assert_eq!(rows(&dir), vec![
			(key.clone(), old, temp(2100, 55)),
			(key.clone(), old + 40, "not base64 at all!".to_string()),
			(key.clone(), old + 70, "<UU>".to_string()),
		]);
		sonnerie::compact(&dir, true).unwrap();
		assert_eq!(rows(&dir).len(), 3);
	}

	/// The order of the two commits is the promise: a crash between the
	/// means and the markers leaves raws and means side by side, and the
	/// next sweep folds from the raws — the same mean, nothing lost,
	/// nothing counted twice.
	#[test]
	fn a_crash_between_the_means_and_the_markers_folds_again_from_the_raws() {
		let dir = log("crash");
		let old = (NOW - 400 * DAY) / 300 * 300;
		let key = limb_key(NODE, 1);
		write(&dir, vec![
			(key.clone(), old + 10, temp(2000, 50)),
			(key.clone(), old + 70, temp(2200, 60)),
		]);
		let sweep = Sweep::samn();
		sweep.run(&dir, NOW).unwrap();
		let folded = rows(&dir);
		assert_eq!(folded, vec![(key.clone(), old, temp(2100, 55))]);

		// The crash: the markers never landed, the means did
		let db = DatabaseReader::new(&dir).unwrap();
		let markers: Vec<PathBuf> = db.delete_txes_paths().map(Path::to_path_buf).collect();
		drop(db);
		assert_eq!(markers.len(), 1);
		fs::remove_file(&markers[0]).unwrap();
		assert_eq!(rows(&dir).len(), 3, "raws and the mean, side by side");

		let swept = sweep.run(&dir, NOW).unwrap();
		assert_eq!(swept.means, 1);
		assert_eq!(
			rows(&dir),
			folded,
			"the raws are the truth; the mean is the same"
		);
	}
}
