//! Just enough clock for a receipt: unix seconds → a civil date (UTC),
//! no chrono in the tree. Howard Hinnant's civil-from-days, verbatim.
//!
//! It is also where "what time is it" is *defined*. Five copies of
//! `SystemTime::now().duration_since(UNIX_EPOCH)` had grown across the
//! crate (D11) — two in seconds, three in nanoseconds, each with its own
//! `unwrap_or(0)` — and a clock nobody agrees on is a clock that shows up
//! in a receipt as one time and in an mtime as another. Call sites move
//! onto these when their own file is next open.

use std::time::{SystemTime, UNIX_EPOCH};

/// Unix seconds. A clock before 1970 (or a clock that refuses to answer)
/// reads as the epoch rather than panicking: a receipt with a wrong date is
/// worth more than no receipt.
pub fn now_secs() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0)
}

/// Unix nanoseconds, which is what an mtime is on the wire and in a
/// manifest row. Truncated to 64 bits — the same arithmetic every copy of
/// this did, and good until the year 2554.
pub fn now_ns() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_nanos() as u64)
		.unwrap_or(0)
}

/// `(year, month, day, hour, minute, second)`, UTC.
pub fn civil(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
	let days = (secs / 86_400) as i64;
	let rem = secs % 86_400;
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let doe = z.rem_euclid(146_097) as u64;
	let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
	let y = yoe as i64 + era * 400;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
	let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
	let y = if m <= 2 { y + 1 } else { y };
	(
		y,
		m,
		d,
		(rem / 3_600) as u32,
		(rem % 3_600 / 60) as u32,
		(rem % 60) as u32,
	)
}

/// `2026-08-30` — the receipt's day, and the "today" of "14 files today".
pub fn day(secs: u64) -> String {
	let (y, m, d, ..) = civil(secs);
	format!("{y:04}-{m:02}-{d:02}")
}

/// `2026-08-30 11:42:33` — a dated receipt line.
pub fn date_time(secs: u64) -> String {
	let (y, m, d, h, min, s) = civil(secs);
	format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}")
}

/// `20260830-114233` — a trash entry's stamp: named, dated, sortable.
pub fn stamp(secs: u64) -> String {
	let (y, m, d, h, min, s) = civil(secs);
	format!("{y:04}{m:02}{d:02}-{h:02}{min:02}{s:02}")
}

/// The inverse of [`stamp`]: `20260830-114233` → unix seconds. `None` is
/// "not that spelling", never a guess — the rewind's `@<when>` pin is
/// exactly what `stamp` prints, and a filename that merely looks like one
/// stays a filename.
pub fn parse_stamp(s: &str) -> Option<u64> {
	if s.len() != 15 || s.as_bytes().get(8) != Some(&b'-') {
		return None;
	}
	let num = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
	let (y, m, d) = (num(0, 4)?, num(4, 6)?, num(6, 8)?);
	let (h, min, sec) = (num(9, 11)?, num(11, 13)?, num(13, 15)?);
	if !(1..=12).contains(&m)
		|| !(1..=31).contains(&d)
		|| !(0..=23).contains(&h)
		|| !(0..=59).contains(&min)
		|| !(0..=59).contains(&sec)
	{
		return None;
	}
	// Days from civil (Hinnant, the inverse of [`civil`])
	let y = if m <= 2 { y - 1 } else { y };
	let era = y.div_euclid(400);
	let yoe = y - era * 400;
	let mp = (m + 9) % 12;
	let doy = (153 * mp + 2) / 5 + d - 1;
	let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
	let days = era * 146_097 + doe - 719_468;
	let secs = days.checked_mul(86_400)? + h * 3_600 + min * 60 + sec;
	u64::try_from(secs).ok()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_civil_clock_reads_known_moments() {
		// 2004-02-29 (a leap day) 12:00:00 UTC
		assert_eq!(civil(1_078_056_000), (2004, 2, 29, 12, 0, 0));
		assert_eq!(day(0), "1970-01-01");
		assert_eq!(date_time(1_562_198_400), "2019-07-04 00:00:00");
		assert_eq!(stamp(1_562_198_461), "20190704-000101");
	}

	/// The rewind's `@<when>` pin is `stamp` read back — exactly, and only
	/// for that spelling.
	#[test]
	fn a_stamp_parses_back_to_the_second_it_printed() {
		for secs in [0, 1, 1_562_198_461, 1_078_056_000, 1_782_501_600] {
			assert_eq!(parse_stamp(&stamp(secs)), Some(secs), "{secs}");
		}
		for not in [
			"20260830-11423",
			"20260830114233",
			"2026-08-30-114233",
			"20261330-114233",
			"20260830-254233",
			"aaaaaaaa-aaaaaa",
			"",
		] {
			assert_eq!(parse_stamp(not), None, "{not:?} isn't a stamp");
		}
	}

	/// The twins these replace all read the same wall clock, and the
	/// nanosecond one is the second one times a billion — within the tick
	/// it takes to ask twice.
	#[test]
	fn the_two_nows_agree_with_each_other() {
		let secs = now_secs();
		let ns = now_ns();
		assert!(secs > 1_700_000_000, "a real clock, not the epoch");
		let from_ns = ns / 1_000_000_000;
		assert!(
			from_ns.abs_diff(secs) <= 1,
			"{from_ns} vs {secs} — one clock, two units"
		);
	}
}
