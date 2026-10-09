//! The date ladder: every owned record may carry one capture date
//! (`Media::taken`), with the confidence of the rung it came off.
//!
//! The ladder, in order:
//! 0. **Somebody said so** — a date set by hand through the patch door
//!    (`{"taken": {"ts": …}}`, [`Confidence::Told`]), or handed in by the
//!    uploader at the door itself (`X-Taken`, [`from_headers`]: a record that
//!    was *made* rather than taken has no capture date to find). Nothing below
//!    it ever overwrites it: not a probe, not a rename, not the backfill.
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

use common::utils::{LockRecover, LockedAtomic, get_secs};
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
	/// Somebody said it — a person, or the service that made the picture.
	/// Outranks everything the bytes or the name say.
	Told,
	/// Capture metadata: EXIF `DateTimeOriginal`, or a video container's
	/// creation time.
	Exif,
	/// A date pattern in the filename.
	Name,
}

/// 1990-01-01, seconds since epoch. The same floor
/// [`smuni::rules::NAME_DATE_FLOOR_SECS`] holds a name to — spelled out
/// here too because this one also bounds a clock's word, and the two are
/// pinned equal by test.
const YEAR_1990_SECS: u64 = 631_152_000;

/// The sanity bounds a *clock's* word passes through: 1990-01-01 through
/// a year from now. A camera with an unset battery says 1970, a person
/// mistyping a year means this decade, and neither that nor a far-future
/// date is a fact worth indexing.
///
/// Not the name rung's window ([`from_name`]) — that one is
/// [`smuni::rules::name_date_plausible`], because lanli reads names for
/// dates too and a record dated by one service and undated by the other
/// is worse than either bound.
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

/// **The uploader's own word about the date** — the `X-Taken` header, seconds
/// since epoch, read through [`told`]'s bounds and stored at [`told`]'s rung
/// (the same fact a person's pick writes through `PATCH`).
///
/// It exists because some bytes have no date to *find*. A picture that was
/// **made** rather than taken was never a camera's: EXIF has nothing to say and
/// a generated name carries no pattern, so the viewer could only caption it
/// *no date* (the owner's report, 2026-10-04: *i opened it in the viewer but it
/// says that no date was set*). The maker knows the moment and says so at the
/// door ([`crate::ends::media_post`]); **nobody else may** — a browser's `File`
/// carries its `lastModified`, which is the *copy's* clock, and handing that
/// over is exactly the forged memory rung 3 refuses.
///
/// Unreadable, unparseable or out of bounds is `None`, and the ladder runs as
/// it always did: a header cannot fail an upload.
pub fn from_headers(headers: &axum::http::HeaderMap) -> Option<Taken> {
	let raw = headers.get("x-taken")?.to_str().ok()?;
	told(raw.trim().parse::<i64>().ok()?)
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
/// is in it. Bounded by the civil calendar — `86532110_2534.jpg` is a
/// number, not a date — and by
/// [`smuni::rules::name_date_plausible`]'s window.
///
/// **The window is smuni's and not this module's on purpose.** lanli
/// reads a name for a date too (`smuni::rules::name_date`, its tier 0),
/// and until it shared this window the two services answered different
/// questions about the same file: `19750304.dat` was undated here and
/// filed under `date/1975/03` over there, `20991231.dat` the same at the
/// other end. A record `DB::confident` calls dated is a record tier 2
/// never looks at again, so the disagreement was not cosmetic. The
/// clock's own rungs above ([`ts_ok`]) keep their tighter, now-relative
/// cap: kurji holds a clock and smuni deliberately doesn't.
pub fn from_name(name: &str) -> Option<i64> {
	let ok = smuni::rules::name_date_plausible;
	let num =
		|c: &regex::Captures, i: usize| c.get(i).unwrap().as_str().parse::<i64>().unwrap();
	if let Some(c) = NAME_DATETIME.captures(name)
		&& let Some(day) = civil_secs(num(&c, 1), num(&c, 2), num(&c, 3))
	{
		let (h, m, s) = (num(&c, 4), num(&c, 5), num(&c, 6));
		if h < 24 && m < 60 && s < 60 {
			let ts = day + (h * 3600 + m * 60 + s) as u64;
			if ok(ts) {
				return Some(ts as i64);
			}
		}
	}
	for re in [&*NAME_DATE, &*NAME_ISO] {
		if let Some(c) = re.captures(name)
			&& let Some(ts) =
				civil_secs(num(&c, 1), num(&c, 2), num(&c, 3)).filter(|ts| ok(*ts))
		{
			return Some(ts as i64);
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
		let Some(m) = db.rlock().get(id) else {
			return;
		};
		let m = m.rlock();
		if m.taken.is_none() {
			derive(&m.meta, &m.name)
		} else {
			None
		}
	};
	if derived.is_some() {
		db.wlock().set_taken(id, derived);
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
		let db = db.rlock();
		let mut pending = Vec::new();
		let mut undated = Vec::new();
		db.for_each_record_lossy(|m| match m.taken {
			None => {
				if let Some(t) = derive(&m.meta, &m.name) {
					pending.push((m.id, t));
				}
			},
			// An audio file's container time was never a taking (a
			// track's tag is its encoding); one the sweep stamped that
			// way, before the probe knew better, comes off here. A
			// person's own date is a `Told` and stays.
			Some(t) if t.confidence == Confidence::Exif && KindFacet::Audio.matches(m) => {
				undated.push(m.id);
			},
			Some(_) => {},
		});
		(pending, undated)
	};
	if pending.is_empty() && undated.is_empty() {
		return;
	}
	let (count, cleared) = (pending.len(), undated.len());
	let mut db = db.wlock();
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

	/// **The uploader's word** — rung 0, where a person's pick also writes: the
	/// maker of a picture has no other way to date it, and what a header may say
	/// is `told`'s own bound, not a second set of rules.
	#[test]
	fn an_uploader_may_say_when_it_made_the_file() {
		let with = |v: &str| {
			let mut headers = axum::http::HeaderMap::new();
			headers.insert("x-taken", v.parse().unwrap());
			headers
		};
		let dated = from_headers(&with("1791072016")).expect("the header's own second");
		assert_eq!(dated.ts, 1_791_072_016);
		assert_eq!(dated.confidence, Confidence::Told, "the person's rung");
		assert_eq!(
			from_headers(&with("1791072016")),
			told(1_791_072_016),
			"a header and a pick are one fact"
		);
		// Nothing said, nothing parseable, nothing believable: the ladder runs as
		// it always did — a header never fails an upload, it just says nothing.
		assert_eq!(from_headers(&axum::http::HeaderMap::new()), None);
		assert_eq!(from_headers(&with("yesterday")), None);
		assert_eq!(from_headers(&with("86400")), None, "before 1990 is no date");
	}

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

	/// **Two services, one window.** kurji's name rung and lanli's read
	/// the same eight digits, and until they shared
	/// [`smuni::rules::name_date_plausible`] they answered differently at
	/// both ends of it: `19750304.dat` was undated here and filed under
	/// `date/1975/03` over there. `DB::confident` is true for a dated
	/// record, so a record dated off a bogus year is a record tier 2
	/// never looks at — the disagreement hid things, it didn't just look
	/// untidy.
	///
	/// Whether a name *has* a date is the claim that has to match. The
	/// two parsers still differ in precision on purpose: kurji reads the
	/// time of day out of `20190712_183000` and smuni files the day.
	#[test]
	fn the_name_rung_agrees_with_smuni_about_what_is_a_date() {
		for name in [
			"19750304.dat",
			"20991231.dat",
			"1989-12-31.jpg",
			"2050-01-01.jpg",
			"IMG-20190712-WA0001.jpg",
			"20190712_183000.jpg",
			"2019-07-12 dinner at the lake.jpg",
			"1990-01-01 the floor.jpg",
			"2049-12-31 the last one.jpg",
			"holiday.jpg",
			"IMG_9999.jpg",
			"86532110_2534.jpg",
		] {
			assert_eq!(
				from_name(name).is_some(),
				smuni::rules::name_date(name).is_some(),
				"kurji and lanli must agree about whether '{name}' carries a date"
			);
		}
		// The bounds themselves, at the seam.
		assert_eq!(YEAR_1990_SECS, smuni::rules::NAME_DATE_FLOOR_SECS);
		assert_eq!(from_name("19750304.dat"), None);
		assert_eq!(from_name("20991231.dat"), None);
	}

	#[test]
	fn capture_metadata_outranks_the_name_and_mtime_never_speaks() {
		let mut meta = FileMeta::default();
		meta.probe = Some(Box::new(Probe {
			taken: Some(1_562_889_600),
			..Default::default()
		}));
		let t = derive(&meta, "20010101_000000.jpg").unwrap();
		assert_eq!((t.ts, t.confidence), (1_562_889_600, Confidence::Exif));

		// An empty probe defers to the name
		meta.probe = Some(Box::new(Probe::default()));
		let t = derive(&meta, "20010101_000000.jpg").unwrap();
		assert_eq!(t.confidence, Confidence::Name);

		// No metadata, no pattern: undated — never mtime, never ingest time
		assert_eq!(derive(&meta, "holiday.jpg"), None);

		// A pre-1990 metadata date is a broken clock, not a fact
		meta.probe = Some(Box::new(Probe {
			taken: Some(100),
			..Default::default()
		}));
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
		media.meta.probe = Some(Box::new(Probe {
			taken: Some(1_562_889_600),
			..Default::default()
		}));
		media.taken = derive(&media.meta, &media.name);
		assert_eq!(media.taken.unwrap().confidence, Confidence::Exif);
		db.wlock().add(media, "john".into());
		let get = || db.rlock().get(1u64.into()).unwrap().rlock().taken;

		// Told, and the index follows the person
		let by_hand = told(1_700_000_000).unwrap();
		assert_eq!(by_hand.confidence, Confidence::Told);
		db.wlock().set_taken(1u64.into(), Some(by_hand));
		assert_eq!(get(), Some(by_hand));
		let dated: Vec<i64> = db
			.rlock()
			.dated_desc("john", None)
			.map(|m| m.rlock().taken.unwrap().ts)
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
		media.meta.probe = Some(Box::new(Probe {
			taken: Some(1_600_000_000),
			..Default::default()
		}));
		db.wlock().add(media, "john".into());
		let get = || db.rlock().get(1u64.into()).unwrap().rlock().taken;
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
		db.wlock().set_taken(1u64.into(), Some(name_dated));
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
				media.meta.probe = Some(Box::new(Probe {
					taken,
					..Default::default()
				}));
			}
			db.wlock().add(media, "john".into());
		};
		add(1, "IMG-20190712-WA0001.jpg", None); // name rung
		add(2, "beach.jpg", Some(1_600_000_000)); // stored probe rung
		add(3, "beach2.jpg", None); // undated, honestly

		backfill(&db);

		let db = db.rlock();
		let dated: Vec<(MediaId, i64)> = db
			.dated_desc("john", None)
			.map(|m| {
				let m = m.rlock();
				(m.id, m.taken.unwrap().ts)
			})
			.collect();
		assert_eq!(dated, vec![
			(2u64.into(), 1_600_000_000),
			(1u64.into(), 1_562_889_600)
		]);
		// The cursor is exclusive
		let page: Vec<MediaId> = db
			.dated_desc("john", Some((1_600_000_000, None)))
			.map(|m| m.rlock().id)
			.collect();
		assert_eq!(page, vec![1u64.into()]);
		assert_eq!(
			db.get(3u64.into()).unwrap().rlock().taken,
			None,
			"no rung answered: undated, never mtime"
		);
	}
}
