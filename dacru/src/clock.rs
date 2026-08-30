//! Just enough clock for a receipt: unix seconds → a civil date (UTC),
//! no chrono in the tree. Howard Hinnant's civil-from-days, verbatim.

use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now_secs() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0)
}

/// `(year, month, day, hour, minute, second)`, UTC.
pub(crate) fn civil(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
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
pub(crate) fn day(secs: u64) -> String {
	let (y, m, d, ..) = civil(secs);
	format!("{y:04}-{m:02}-{d:02}")
}

/// `2026-08-30 11:42:33` — a dated receipt line.
pub(crate) fn date_time(secs: u64) -> String {
	let (y, m, d, h, min, s) = civil(secs);
	format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}")
}

/// `20260830-114233` — a trash entry's stamp: named, dated, sortable.
pub(crate) fn stamp(secs: u64) -> String {
	let (y, m, d, h, min, s) = civil(secs);
	format!("{y:04}{m:02}{d:02}-{h:02}{min:02}{s:02}")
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
}
