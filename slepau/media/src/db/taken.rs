//! The date ladder: every owned record may carry one capture date
//! (`Media::taken`), with the confidence of the rung it came off.
//!
//! The ladder, in order:
//! 0. **A person said so** — a date set by hand through the patch door
//!    (`{"taken": {"ts": …}}`, [`Confidence::Told`]). Nothing below it
//!    ever overwrites it: not a probe, not a rename, not the backfill.
//!    Clearing it (`"taken": null`) puts the record back on the ladder.
//! 1. **Capture metadata** — EXIF `DateTimeOriginal` for images, the
//!    container's creation time for videos. Both ride the probe
//!    ([`super::probe::Probe::taken`]), so anything already probed
//!    backfills without re-reading a byte.
//! 2. **The filename** — the patterns cameras and messengers burn into
//!    names (`IMG-20190712-WA0001.jpg`, `20190712_183000.mp4`,
//!    `2019-07-12 dinner.jpg`), sanity-bounded to 1990..=next year.
//! 3. Nothing. **Never mtime, never ingest time** — a copy or a re-save
//!    would forge a memory, and a fabricated date is worse than none
//!    (design decision, recorded here).

use common::utils::{LockedAtomic, get_secs};
use lazy_static::lazy_static;
use regex::Regex;
use serde::{Deserialize, Serialize};

use super::{DB, MediaId, meta::FileMeta, probe::civil_secs, view::KindFacet};

/// When a record was captured, and how sure we are.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
	/// Seconds since epoch.
	pub ts: i64,
	pub confidence: Confidence,
}

/// Which rung of the ladder a date came off.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
	/// A person set it. Outranks everything the bytes or the name say.
	Told,
	/// Capture metadata: EXIF `DateTimeOriginal`, or a video container's
	/// creation time.
	Exif,
	/// A date pattern in the filename.
	Name,
}

/// 1990-01-01, seconds since epoch.
const YEAR_1990_SECS: u64 = 631_152_000;

/// The sanity bounds every rung passes through: 1990-01-01 through a
/// year from now. A camera with an unset clock says 1970, and neither
/// that nor a far-future date is a fact worth indexing.
fn ts_ok(ts: u64) -> bool { ts >= YEAR_1990_SECS && ts <= get_secs() + 366 * 86400 }

/// The hand-set rung: a date a person typed, held to the same sanity
/// bounds as every other rung. `None` is "I won't believe that one".
pub fn told(ts: i64) -> Option<Taken> {
	u64::try_from(ts)
		.ok()
		.filter(|ts| ts_ok(*ts))
		.map(|_| Taken {
			ts,
			confidence: Confidence::Told,
		})
}

lazy_static! {
	/// `20190712_183000` / `20190712-183000` — the compact datetime
	/// phone cameras burn into names.
	static ref NAME_DATETIME: Regex = Regex::new(
		r"(?:^|[^0-9])(\d{4})(\d{2})(\d{2})[_-](\d{2})(\d{2})(\d{2})(?:[^0-9]|$)"
	)
	.unwrap();
	/// `IMG-20190712-WA0001` and friends — a compact date alone.
	static ref NAME_DATE: Regex =
		Regex::new(r"(?:^|[^0-9])(\d{4})(\d{2})(\d{2})(?:[^0-9]|$)").unwrap();
	/// `2019-07-12 dinner.jpg` — the dashed date.
	static ref NAME_ISO: Regex =
		Regex::new(r"(?:^|[^0-9])(\d{4})-(\d{2})-(\d{2})(?:[^0-9]|$)").unwrap();
}

/// A capture date read out of a filename, when one of the known patterns
/// is in it. Bounded by [`ts_ok`] and the civil calendar —
/// `86532110_2534.jpg` is a number, not a date.
pub fn from_name(name: &str) -> Option<i64> {
	let num =
		|c: &regex::Captures, i: usize| c.get(i).unwrap().as_str().parse::<i64>().unwrap();
	if let Some(c) = NAME_DATETIME.captures(name) {
		if let Some(day) = civil_secs(num(&c, 1), num(&c, 2), num(&c, 3)) {
			let (h, m, s) = (num(&c, 4), num(&c, 5), num(&c, 6));
			if h < 24 && m < 60 && s < 60 {
				let ts = day + (h * 3600 + m * 60 + s) as u64;
				if ts_ok(ts) {
					return Some(ts as i64);
				}
			}
		}
	}
	for re in [&*NAME_DATE, &*NAME_ISO] {
		if let Some(c) = re.captures(name) {
			if let Some(ts) =
				civil_secs(num(&c, 1), num(&c, 2), num(&c, 3)).filter(|ts| ts_ok(*ts))
			{
				return Some(ts as i64);
			}
		}
	}
	None
}

/// The ladder, applied: capture metadata first, the filename second,
/// undated third. `None` is an honest answer — never the file's mtime.
pub fn derive(meta: &FileMeta, name: &str) -> Option<Taken> {
	if let Some(ts) = meta
		.probe
		.as_ref()
		.and_then(|p| p.taken)
		.filter(|ts| ts_ok(*ts))
	{
		return Some(Taken {
			ts: ts as i64,
			confidence: Confidence::Exif,
		});
	}
	from_name(name).map(|ts| Taken {
		ts,
		confidence: Confidence::Name,
	})
}

/// The probe sweep's dating step: a freshly probed record gets the whole
/// ladder — unless a date already sits on it. A told date, or one an
/// earlier rung set, is never overwritten here.
pub fn date_fresh_probe(db: &LockedAtomic<DB>, id: MediaId) {
	// The guards must not live into the write below: `set_taken` takes
	// the write lock, and an `if let` scrutinee's guard survives the
	// then-branch
	let derived = {
		let Some(m) = db.read().unwrap().get(id) else {
			return;
		};
		let m = m.read().unwrap();
		if m.taken.is_none() {
			derive(&m.meta, &m.name)
		} else {
			None
		}
	};
	if derived.is_some() {
		db.write().unwrap().set_taken(id, derived);
	}
}

/// Dates records that don't have one yet, from facts already on the
/// record — the stored probe's date, or the name — so existing spines
/// backfill without re-reading a byte. Records with no probe at all keep
/// their `None` here and get the whole ladder when the probe sweep
/// reaches them. Run at boot, batch lane, one barrier. A record already
/// carrying a date — told, or off any rung — is left alone.
pub fn backfill(db: &LockedAtomic<DB>) {
	let (pending, undated): (Vec<(MediaId, Taken)>, Vec<MediaId>) = {
		let db = db.read().unwrap();
		let mut pending = Vec::new();
		let mut undated = Vec::new();
		for m in db.media.values() {
			let m = m.read().unwrap();
			match m.taken {
				None => {
					if let Some(t) = derive(&m.meta, &m.name) {
						pending.push((m.id, t));
					}
				},
				// An audio file's container time was never a taking (a
				// track's tag is its encoding); one the sweep stamped that
				// way, before the probe knew better, comes off here. A
				// person's own date is a `Told` and stays.
				Some(t) if t.confidence == Confidence::Exif && KindFacet::Audio.matches(&m) => {
					undated.push(m.id);
				},
				Some(_) => {},
			}
		}
		(pending, undated)
	};
	if pending.is_empty() && undated.is_empty() {
		return;
	}
	let (count, cleared) = (pending.len(), undated.len());
	let mut db = db.write().unwrap();
	// Owners once — per-record scans would be quadratic
	let owners = db.owners_map();
	let nobody = vec![];
	for (id, taken) in pending {
		db.set_taken_with(id, Some(taken), owners.get(&id).unwrap_or(&nobody));
	}
	for id in undated {
		db.set_taken_with(id, None, owners.get(&id).unwrap_or(&nobody));
	}
	db.persist_barrier();
	if count > 0 {
		log::info!("Dated {count} record(s) from stored facts.");
	}
	if cleared > 0 {
		log::info!("Undated {cleared} audio record(s) stamped off their container.");
	}
}

#[cfg(test)]
mod test {
	use std::sync::{Arc, RwLock};

	use super::*;
	use crate::db::{Media, probe::Probe};

	#[test]
	fn the_ladder_reads_names_cameras_write() {
		// WhatsApp
		assert_eq!(from_name("IMG-20190712-WA0001.jpg"), Some(1_562_889_600));
		// Android camera: compact date + time
		assert_eq!(from_name("20190712_183000.jpg"), Some(1_562_956_200));
		// A dashed date with a caption
		assert_eq!(
			from_name("2019-07-12 dinner at the lake.jpg"),
			Some(1_562_889_600)
		);
		// Numbers that aren't dates stay numbers
		assert_eq!(from_name("IMG_9999.jpg"), None);
		assert_eq!(from_name("86532110_2534.jpg"), None);
		assert_eq!(from_name("holiday.jpg"), None);
		// The sanity bounds: too old, and not a real month
		assert_eq!(from_name("19891231_120000.jpg"), None);
		assert_eq!(from_name("20191399_120000.jpg"), None);
		// A bad time falls back to the date alone
		assert_eq!(from_name("20190712_990000.jpg"), Some(1_562_889_600));
	}

	#[test]
	fn capture_metadata_outranks_the_name_and_mtime_never_speaks() {
		let mut meta = FileMeta::default();
		meta.probe = Some(Probe {
			taken: Some(1_562_889_600),
			..Default::default()
		});
		let t = derive(&meta, "20010101_000000.jpg").unwrap();
		assert_eq!((t.ts, t.confidence), (1_562_889_600, Confidence::Exif));

		// An empty probe defers to the name
		meta.probe = Some(Probe::default());
		let t = derive(&meta, "20010101_000000.jpg").unwrap();
		assert_eq!(t.confidence, Confidence::Name);

		// No metadata, no pattern: undated — never mtime, never ingest time
		assert_eq!(derive(&meta, "holiday.jpg"), None);

		// A pre-1990 metadata date is a broken clock, not a fact
		meta.probe = Some(Probe {
			taken: Some(100),
			..Default::default()
		});
		assert_eq!(derive(&meta, "x.jpg"), None);
	}

	/// A person's date sits above the whole ladder, is bounded like every
	/// other rung, and neither the backfill nor the sweep touch it.
	#[test]
	fn a_told_date_outranks_exif_and_the_name() {
		let db = Arc::new(RwLock::new(DB::default()));
		let mut media = Media {
			id: 1u64.into(),
			name: "20010101_000000.jpg".into(),
			..Default::default()
		};
		media.meta.probe = Some(Probe {
			taken: Some(1_562_889_600),
			..Default::default()
		});
		media.taken = derive(&media.meta, &media.name);
		assert_eq!(media.taken.unwrap().confidence, Confidence::Exif);
		db.write().unwrap().add(media, "john".into());
		let get = || {
			db.read()
				.unwrap()
				.get(1u64.into())
				.unwrap()
				.read()
				.unwrap()
				.taken
		};

		// Told, and the index follows the person
		let by_hand = told(1_700_000_000).unwrap();
		assert_eq!(by_hand.confidence, Confidence::Told);
		db.write().unwrap().set_taken(1u64.into(), Some(by_hand));
		assert_eq!(get(), Some(by_hand));
		let dated: Vec<i64> = db
			.read()
			.unwrap()
			.dated_desc("john", None)
			.map(|m| m.read().unwrap().taken.unwrap().ts)
			.collect();
		assert_eq!(dated, vec![1_700_000_000]);

		// Neither the boot backfill nor the sweep's dating step touch it
		backfill(&db);
		date_fresh_probe(&db, 1u64.into());
		assert_eq!(get(), Some(by_hand));

		// The sanity bounds hold for a person too: a 1970 clock and a far
		// future are refused, not believed
		assert_eq!(told(100), None);
		assert_eq!(told(-5), None);
		assert_eq!(told((get_secs() + 2 * 366 * 86400) as i64), None);
	}

	/// The sweep's step dates an undated record off the fresh probe, and
	/// leaves a dated one — whichever rung — alone.
	#[test]
	fn a_fresh_probe_dates_only_the_undated() {
		let db = Arc::new(RwLock::new(DB::default()));
		let mut media = Media {
			id: 1u64.into(),
			name: "beach.jpg".into(),
			..Default::default()
		};
		media.meta.probe = Some(Probe {
			taken: Some(1_600_000_000),
			..Default::default()
		});
		db.write().unwrap().add(media, "john".into());
		let get = || {
			db.read()
				.unwrap()
				.get(1u64.into())
				.unwrap()
				.read()
				.unwrap()
				.taken
		};
		date_fresh_probe(&db, 1u64.into());
		assert_eq!(
			get().map(|t| (t.ts, t.confidence)),
			Some((1_600_000_000, Confidence::Exif))
		);
		// A name-dated record keeps its name date when a probe comes by
		let name_dated = Taken {
			ts: 1_562_889_600,
			confidence: Confidence::Name,
		};
		db.write().unwrap().set_taken(1u64.into(), Some(name_dated));
		date_fresh_probe(&db, 1u64.into());
		assert_eq!(get(), Some(name_dated));
	}

	/// The boot backfill dates what it can from stored facts and feeds
	/// the (owner, ts) index the timeline pages on.
	#[test]
	fn backfill_dates_existing_records_and_feeds_the_index() {
		let db = Arc::new(RwLock::new(DB::default()));
		let add = |id: u64, name: &str, taken: Option<u64>| {
			let mut media = Media {
				id: id.into(),
				name: name.into(),
				..Default::default()
			};
			if taken.is_some() {
				media.meta.probe = Some(Probe {
					taken,
					..Default::default()
				});
			}
			db.write().unwrap().add(media, "john".into());
		};
		add(1, "IMG-20190712-WA0001.jpg", None); // name rung
		add(2, "beach.jpg", Some(1_600_000_000)); // stored probe rung
		add(3, "beach2.jpg", None); // undated, honestly

		backfill(&db);

		let db = db.read().unwrap();
		let dated: Vec<(MediaId, i64)> = db
			.dated_desc("john", None)
			.map(|m| {
				let m = m.read().unwrap();
				(m.id, m.taken.unwrap().ts)
			})
			.collect();
		assert_eq!(dated, vec![
			(2u64.into(), 1_600_000_000),
			(1u64.into(), 1_562_889_600)
		]);
		// The cursor is exclusive
		let page: Vec<MediaId> = db
			.dated_desc("john", Some(1_600_000_000))
			.map(|m| m.read().unwrap().id)
			.collect();
		assert_eq!(page, vec![1u64.into()]);
		assert_eq!(
			db.get(3u64.into()).unwrap().read().unwrap().taken,
			None,
			"no rung answered: undated, never mtime"
		);
	}
}
