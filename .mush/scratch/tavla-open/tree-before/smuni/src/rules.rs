//! The deterministic floor (`docs/smuni.md`; lanli's tiers 0–1) — a rule
//! list, named, unit-tested and order-independent, dacru's ingest
//! `RULES` being the precedent.
//!
//! Everything here is pure string work over facts the caller already
//! stated: no byte is read, no model is called, no clock is consulted.
//! The rule that fired rides the [`Verdict`] — that provenance is what
//! lets a UI say "date approximate" honestly when the source was mtime.

use std::collections::BTreeSet;

use lazy_static::lazy_static;
use regex::Regex;
use serde::{Deserialize, Serialize};

// The rule names, as `docs/lanli.md`'s table spells them: what a fired
// rule leaves behind in [`Verdict::rules`], and — for the label rules —
// the label itself.

/// The kind rule: something in the funnel named this content's family.
pub const R_KIND: &str = "kind";
/// The date came from EXIF — the one source copying can't move.
pub const R_EXIF_DATE: &str = "exif-date";
/// A person typed the date. Nothing the bytes say outranks it.
pub const R_TOLD_DATE: &str = "told-date";
/// The date was spelled in the name, or in an ancestor's.
pub const R_NAME_DATE: &str = "name-date";
/// A camera's own output: `IMG_`/`DSC`/`PXL_`, or a `DCIM/` ancestor.
pub const R_CAMERA: &str = "camera";
/// A messenger's export: `IMG-…-WA0001`, or a WhatsApp ancestor.
pub const R_WHATSAPP: &str = "whatsapp";
/// A screen capture, by its name or by the folder it sits in.
pub const R_SCREENSHOT: &str = "screenshot";
/// Fetched, not made: an installer or archive under `Downloads/`.
pub const R_DOWNLOAD: &str = "download";

/// Where a date fact came from. Precedence, fixed: **told > EXIF > name >
/// mtime** — copies and ingests reset mtime, so it is the fallback of last
/// resort and this field is what says so.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum DateSource {
	/// A person said so. It rode a wire that used to stamp it `Exif`,
	/// which made a person's word indistinguishable from a camera's —
	/// they are not the same claim, and only one of them can be argued
	/// with.
	Told,
	/// The camera said so — `DateTimeOriginal`, and nothing overrides it.
	Exif,
	/// A date spelled in the leaf's name, or in an ancestor directory's.
	Name,
	/// The tree's own timestamp — true only until someone copies the file.
	#[default]
	Mtime,
}

/// Everything the rules read about one file: the facts a prober stated
/// (mime, probe kind, EXIF) joined with its place in the tree (name,
/// ancestors, mtime).
#[derive(Default, Debug)]
pub struct Input<'a> {
	/// The leaf's name.
	pub name: &'a str,
	/// Ancestor directory names, top-down (`["hosts", "old-laptop", "Camera"]`).
	pub dirs: &'a [String],
	/// Mime type, as the sniffer read it. Often empty — magic bytes can't
	/// see plain text.
	pub mime: &'a str,
	/// The prober's kind (`"raster"`, `"video"`, …), once one has been by.
	pub probe_kind: Option<&'a str>,
	/// EXIF `DateTimeOriginal`, seconds — the probe carries it.
	pub taken: Option<u64>,
	/// Whether that `taken` is a person's word rather than a camera's.
	/// The two arrive on the same wire and are not the same claim.
	pub taken_told: bool,
	/// The tree's mtime, in seconds.
	pub mtime_secs: u64,
}

/// One content judged: what the floor can say, and which rules said it.
#[derive(Debug, PartialEq)]
pub struct Verdict {
	/// image, video, audio, document, text, archive, code, other.
	pub kind: &'static str,
	/// Seconds since epoch; `date_source` says how much to trust it.
	pub date_secs: u64,
	/// Where the date came from — the honesty half of the pair.
	pub date_source: DateSource,
	/// The labels that fired, each one a rule's own name.
	pub labels: BTreeSet<String>,
	/// Provenance: the rule names that fired, sorted.
	pub rules: Vec<String>,
}

/// The whole deterministic tier, one call. Pure: same input, same verdict,
/// on any machine — which is what makes the hash-keyed cache honest.
pub fn judge(input: &Input) -> Verdict {
	let mut rules = Vec::new();

	let kind = kind_of(input);
	if kind != "other" {
		rules.push(R_KIND.to_string());
	}

	let (date_secs, date_source, date_rule) = date_of(input);
	if let Some(rule) = date_rule {
		rules.push(rule.to_string());
	}

	let mut labels = BTreeSet::new();
	for rule in LABELS {
		if (rule.matches)(input) {
			labels.insert(rule.name.to_string());
			rules.push(rule.name.to_string());
		}
	}

	rules.sort_unstable();
	Verdict {
		kind,
		date_secs,
		date_source,
		labels,
		rules,
	}
}

// ── kind ────────────────────────────────────────────────────────────────

/// The `kind` rule: probe > mime > extension. The doc's table names
/// probe/MIME; the extension is the honest third leg, because a
/// magic-byte sniffer sees no mime at all on plain text and code.
///
/// A thin caller of [`kind_of_parts`] — the two can never drift, which is
/// the whole reason the parts version exists.
pub fn kind_of(input: &Input) -> &'static str {
	kind_of_parts(input.probe_kind, input.mime, input.name)
}

/// [`kind_of`] for a caller that has no [`Input`] to build — kurji holds
/// the same three facts on every record (`Media::meta.probe.kind`,
/// `meta._type`, `name`) and has no tree walk to spend building one.
/// `probe` is the prober's own word for it when there is one
/// (`"raster"`, `"video"`, …).
///
/// One of `image video audio document text archive code other` — the
/// eight kinds, and the only place they are decided
/// (`docs/kurji.md`, item 4).
pub fn kind_of_parts(probe: Option<&str>, mime: &str, name: &str) -> &'static str {
	probe
		.and_then(kind_from_probe)
		.or_else(|| kind_from_mime(mime))
		.or_else(|| kind_from_name(name))
		.unwrap_or("other")
}

fn kind_from_probe(kind: &str) -> Option<&'static str> {
	match kind {
		"raster" | "raw" | "vector" => Some("image"),
		"video" => Some("video"),
		"audio" => Some("audio"),
		"document" => Some("document"),
		_ => None,
	}
}

fn kind_from_mime(mime: &str) -> Option<&'static str> {
	if mime.is_empty() {
		return None;
	}
	if mime == "application/pdf"
		|| mime.starts_with("application/msword")
		|| mime.starts_with("application/vnd.openxmlformats")
		|| mime.starts_with("application/vnd.oasis.opendocument")
		|| mime == "application/epub+zip"
	{
		return Some("document");
	}
	if matches!(
		mime,
		"application/zip"
			| "application/x-tar"
			| "application/gzip"
			| "application/x-bzip2"
			| "application/x-xz"
			| "application/x-7z-compressed"
			| "application/vnd.rar"
			| "application/x-rar-compressed"
			| "application/x-iso9660-image"
	) {
		return Some("archive");
	}
	match mime.split('/').next() {
		Some("image") => Some("image"),
		Some("video") => Some("video"),
		Some("audio") => Some("audio"),
		Some("text") => Some("text"),
		_ => None,
	}
}

fn ext_of(name: &str) -> Option<String> {
	let (stem, ext) = name.rsplit_once('.')?;
	(!stem.is_empty() && !ext.is_empty() && ext.len() <= 9).then(|| ext.to_lowercase())
}

fn kind_from_name(name: &str) -> Option<&'static str> {
	let ext = ext_of(name)?;
	let table: &[(&str, &[&str])] = &[
		("image", &[
			"jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "tif", "tiff", "bmp",
			"svg", "cr2", "nef", "dng", "arw",
		]),
		("video", &[
			"mp4", "mkv", "mov", "avi", "webm", "m4v", "mts", "3gp", "wmv", "flv",
		]),
		("audio", &[
			"mp3", "flac", "wav", "ogg", "m4a", "opus", "aac", "wma", "aiff",
		]),
		("document", &[
			"pdf", "doc", "docx", "odt", "xls", "xlsx", "ods", "ppt", "pptx", "odp", "rtf",
			"epub",
		]),
		("text", &[
			"txt", "md", "markdown", "csv", "json", "toml", "yaml", "yml", "log", "ini",
		]),
		("archive", &[
			"zip", "tar", "gz", "tgz", "bz2", "xz", "7z", "rar", "iso", "dmg",
		]),
		("code", &[
			"rs", "py", "js", "ts", "jsx", "tsx", "c", "h", "cpp", "hpp", "java", "go", "rb",
			"php", "sh", "nu", "swift", "kt", "cs", "css", "html", "svelte",
		]),
	];
	table
		.iter()
		.find(|(_, exts)| exts.contains(&ext.as_str()))
		.map(|(kind, _)| *kind)
}

// ── dates ───────────────────────────────────────────────────────────────

lazy_static! {
	/// `2019-07-04`, anywhere in a name, no digit hugging either side.
	static ref DASHED: Regex =
		Regex::new(r"(?:^|[^0-9])((?:19|20)\d{2})-(\d{2})-(\d{2})(?:[^0-9]|$)").unwrap();
	/// `20190704` — the shape inside `IMG-20190704-WA0001`,
	/// `PXL_20210613_…` and `20190704_123456`.
	static ref COMPACT: Regex =
		Regex::new(r"(?:^|[^0-9])((?:19|20)\d{2})(\d{2})(\d{2})(?:[^0-9]|$)").unwrap();
	static ref WHATSAPP_NAME: Regex =
		Regex::new(r"^(?:IMG|VID|AUD|PTT)-\d{8}-WA\d+").unwrap();
}

/// told > EXIF > name > mtime, and which rule (if any) decided.
fn date_of(input: &Input) -> (u64, DateSource, Option<&'static str>) {
	if let Some(taken) = input.taken {
		return if input.taken_told {
			(taken, DateSource::Told, Some(R_TOLD_DATE))
		} else {
			(taken, DateSource::Exif, Some(R_EXIF_DATE))
		};
	}
	// The leaf's own name first, then its ancestors nearest-first — a
	// `2019-07-04/` dirname dates everything a phone dumped inside it
	let named =
		name_date(input.name).or_else(|| input.dirs.iter().rev().find_map(|d| name_date(d)));
	if let Some(secs) = named {
		return (secs, DateSource::Name, Some(R_NAME_DATE));
	}
	(input.mtime_secs, DateSource::Mtime, None)
}

/// 1990-01-01, seconds since epoch — the floor of [`name_date`]'s window.
///
/// A guess about scanned photographs, and kurji's since the date ladder
/// was written: below it the eight digits in a name are an accession
/// number, a serial or a phone's own counter far more often than a
/// memory. Shared rather than guessed twice, because two services that
/// disagree about whether a thing *has* a date is worse than either
/// bound being slightly wrong.
pub const NAME_DATE_FLOOR_SECS: u64 = 631_152_000;

/// 2050-01-01, seconds since epoch — the far edge of [`name_date`]'s
/// window.
///
/// A name claiming a date past it is an id, an amount or a serial, not a
/// capture date. It is **absolute on purpose**: the crate reads no clock
/// (`smuni`'s own refusal list), so "not in the future" has to be spelled
/// as a calendar year rather than as `now + a year`, and the year picked
/// is the century pivot two-digit dates have used since POSIX. When it
/// arrives the rung goes *quiet* — an honest absent date — never wrong,
/// and one constant moves.
pub const NAME_DATE_HORIZON_SECS: u64 = 2_524_608_000;

/// Whether an epoch second is a date a *file name* could plausibly be
/// claiming: `1990-01-01 ..< 2050-01-01`.
///
/// The one window both readers of a name share — this crate's
/// [`name_date`] and kurji's `db::taken::from_name` — so a record can
/// never be dated by one and undated by the other. Only a *name* passes
/// through here: EXIF and a person's own word are bounded against a real
/// clock by whoever holds one, because a camera whose battery died says
/// 1970 and a person mistyping a year is a typo, and neither is the
/// question this window answers.
pub fn name_date_plausible(secs: u64) -> bool {
	(NAME_DATE_FLOOR_SECS..NAME_DATE_HORIZON_SECS).contains(&secs)
}

/// A plausible calendar date spelled inside one name, as epoch seconds —
/// sanity-bounded by [`name_date_plausible`], so `19750304.dat` and
/// `20991231.dat` are numbers rather than dates, and are numbers on
/// **both** sides of the wire.
///
/// **The first *plausible* match wins, not the first match.** A name
/// often carries more than one run of eight digits — `20991231_20190704`
/// is a serial and a date, in that order — and stopping at the first one
/// threw away a real date because a number happened to be spelled first.
/// The scan walks every match of each shape and takes the first that is
/// both a calendar date and inside the window.
pub fn name_date(name: &str) -> Option<u64> {
	for re in [&*DASHED, &*COMPACT] {
		let mut from = 0;
		while let Some(c) = re.captures_at(name, from) {
			// Resume *on* the separator the match just ate, not after it:
			// the trailing `[^0-9]` and the next match's leading one are the
			// same character in `20991231_20190704`, and a plain
			// `captures_iter` would swallow it and miss the second date.
			// Group 3 always exists and always ends past `from`, so this
			// advances.
			from = c.get(3).map_or(name.len(), |g| g.end());
			let num = |i: usize| c[i].parse::<i64>().ok();
			let (Some(y), Some(m), Some(d)) = (num(1), num(2), num(3)) else {
				continue;
			};
			if let Some(secs) = civil_secs(y, m, d).filter(|s| name_date_plausible(*s)) {
				return Some(secs);
			}
		}
	}
	None
}

/// Midnight of a civil date as seconds since epoch (days-from-civil,
/// Hinnant's algorithm). `None` for nonsense and for pre-epoch dates.
///
/// **A date that isn't one gets no answer, not the nearest one.** The
/// algorithm is happy to be handed February 31st and will hand back
/// March 3rd — a date the floor cannot vouch for, spelled with the
/// confidence of one it can. So the seconds are converted back with
/// [`civil_ymd`] and kept only if they still say what was asked. Never
/// wrong, only quiet.
pub fn civil_secs(y: i64, m: i64, d: i64) -> Option<u64> {
	if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
		return None;
	}
	let shifted = if m <= 2 { y - 1 } else { y };
	let era = if shifted >= 0 { shifted } else { shifted - 399 } / 400;
	let yoe = shifted - era * 400;
	let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
	let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
	let days = era * 146097 + doe - 719468;
	u64::try_from(days)
		.ok()
		.and_then(|days| days.checked_mul(86400))
		.filter(|secs| civil_ymd(*secs) == (y, m as u32, d as u32))
}

/// The civil `(year, month, day)` of an epoch second (civil-from-days).
/// Facets file under year/month; tier 2's canonical listing spells the
/// whole date.
pub fn civil_ymd(secs: u64) -> (i64, u32, u32) {
	let z = (secs / 86400) as i64 + 719_468;
	let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
	let doe = z - era * 146_097;
	let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
	let y = yoe + era * 400;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let d = doy - (153 * mp + 2) / 5 + 1;
	let m = if mp < 10 { mp + 3 } else { mp - 9 };
	(if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

/// The `(year, month)` a facet leaf files under.
pub fn year_month(secs: u64) -> (i64, u32) {
	let (y, m, _) = civil_ymd(secs);
	(y, m)
}

// ── labels ──────────────────────────────────────────────────────────────

struct LabelRule {
	name: &'static str,
	matches: fn(&Input) -> bool,
}

/// The label rules — a `const` table, like dacru's ingest `RULES`. Each
/// yields its own name as a label, per the doc's table.
const LABELS: &[LabelRule] = &[
	LabelRule {
		name: R_CAMERA,
		matches: camera,
	},
	LabelRule {
		name: R_WHATSAPP,
		matches: whatsapp,
	},
	LabelRule {
		name: R_SCREENSHOT,
		matches: screenshot,
	},
	LabelRule {
		name: R_DOWNLOAD,
		matches: download,
	},
];

fn has_dir(input: &Input, name: &str) -> bool {
	input.dirs.iter().any(|d| d.eq_ignore_ascii_case(name))
}

/// `IMG_1234`, `DSC…`, `PXL_…`, or a `DCIM/` / `Camera/` ancestor.
fn camera(input: &Input) -> bool {
	input.name.starts_with("IMG_")
		|| input.name.starts_with("DSC")
		|| input.name.starts_with("PXL_")
		|| has_dir(input, "DCIM")
		|| has_dir(input, "Camera")
}

/// `IMG-…-WA0001`, or a `WhatsApp Images/`-ish ancestor.
fn whatsapp(input: &Input) -> bool {
	WHATSAPP_NAME.is_match(input.name)
		|| input
			.dirs
			.iter()
			.any(|d| d.to_lowercase().contains("whatsapp"))
}

/// `Screenshot*`, `Screen Shot…`, or a `Screenshots/` ancestor.
fn screenshot(input: &Input) -> bool {
	let name = input.name.to_lowercase();
	name.starts_with("screenshot")
		|| name.starts_with("screen shot")
		|| has_dir(input, "Screenshots")
}

/// A `Downloads/` ancestor + an installer/archive extension.
fn download(input: &Input) -> bool {
	const EXTS: &[&str] = &[
		"zip", "tar", "gz", "tgz", "bz2", "xz", "7z", "rar", "iso", "dmg", "exe", "msi",
		"deb", "rpm", "apk", "appimage", "pkg",
	];
	has_dir(input, "Downloads")
		&& ext_of(input.name).is_some_and(|ext| EXTS.contains(&ext.as_str()))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn dirs(names: &[&str]) -> Vec<String> { names.iter().map(|s| s.to_string()).collect() }

	fn input<'a>(name: &'a str, dirs: &'a [String]) -> Input<'a> {
		Input {
			name,
			dirs,
			mtime_secs: 1_000_000_000, // 2001-09-09
			..Default::default()
		}
	}

	const JULY4: u64 = 1_562_198_400; // 2019-07-04 00:00 UTC

	#[test]
	fn kind_prefers_probe_then_mime_then_extension() {
		let mut i = input("mystery.bin", &[]);
		assert_eq!(kind_of(&i), "other");
		i.name = "notes.txt";
		assert_eq!(
			kind_of(&i),
			"text",
			"extension speaks when nothing else does"
		);
		i.mime = "application/pdf";
		assert_eq!(kind_of(&i), "document", "mime beats the extension");
		i.probe_kind = Some("raster");
		assert_eq!(kind_of(&i), "image", "the probe beats the lying mime");
		// The families the funnel names
		for (mime, kind) in [
			("video/mp4", "video"),
			("audio/mpeg", "audio"),
			("text/plain", "text"),
			("application/zip", "archive"),
		] {
			let mut i = input("x", &[]);
			i.mime = mime;
			assert_eq!(kind_of(&i), kind);
		}
		for (name, kind) in [
			("main.rs", "code"),
			("song.flac", "audio"),
			("box.tar.gz", "archive"),
			("photo.JPG", "image"),
		] {
			assert_eq!(kind_of(&input(name, &[])), kind, "{name}");
		}
	}

	#[test]
	fn exif_beats_name_beats_mtime_and_says_so() {
		// EXIF wins over a contradicting name
		let d = dirs(&[]);
		let mut i = input("IMG-20010101-WA0001.jpg", &d);
		i.taken = Some(JULY4);
		let v = judge(&i);
		assert_eq!((v.date_secs, v.date_source), (JULY4, DateSource::Exif));
		assert!(v.rules.contains(&R_EXIF_DATE.to_string()));
		assert!(!v.rules.contains(&R_NAME_DATE.to_string()));

		// No EXIF: the name speaks
		i.taken = None;
		let v = judge(&i);
		assert_eq!(v.date_source, DateSource::Name);
		assert!(v.rules.contains(&R_NAME_DATE.to_string()));

		// Nothing: mtime, and the provenance says it was the fallback
		let v = judge(&input("plain.jpg", &d));
		assert_eq!(
			(v.date_secs, v.date_source),
			(1_000_000_000, DateSource::Mtime)
		);
		assert!(!v.rules.iter().any(|r| r.ends_with("-date")));
	}

	/// A person's word is not a camera's, and the wire has to be able to
	/// say which it was. It used to stamp both `Exif`, so "the box read
	/// this off the file" and "somebody typed it" were the same claim —
	/// and only one of them can be argued with.
	#[test]
	fn a_persons_date_is_told_not_exif() {
		let d = dirs(&[]);
		let mut i = input("IMG-20010101-WA0001.jpg", &d);
		i.taken = Some(JULY4);
		i.taken_told = true;
		let v = judge(&i);
		assert_eq!((v.date_secs, v.date_source), (JULY4, DateSource::Told));
		assert!(v.rules.contains(&R_TOLD_DATE.to_string()));
		assert!(!v.rules.contains(&R_EXIF_DATE.to_string()));
		// The same date off the bytes stays the camera's.
		i.taken_told = false;
		assert_eq!(judge(&i).date_source, DateSource::Exif);
		// And the flag alone dates nothing — it says what a date *is*,
		// never that there is one.
		i.taken = None;
		i.taken_told = true;
		assert_eq!(judge(&i).date_source, DateSource::Name);
	}

	/// It wires as the word `told`, which is what lanli's `sweep` reads
	/// back and what `judge`'s listing prints.
	#[test]
	fn told_wires_as_its_own_word() {
		assert_eq!(
			serde_json::to_string(&DateSource::Told).unwrap(),
			"\"told\""
		);
		assert_eq!(
			serde_json::from_str::<DateSource>("\"told\"").unwrap(),
			DateSource::Told
		);
	}

	#[test]
	fn name_dates_parse_the_docs_shapes_and_refuse_nonsense() {
		for name in [
			"2019-07-04 lake.jpg",
			"20190704_123456.jpg",
			"IMG-20190704-WA0001.jpg",
			"PXL_20190704_231657023.jpg",
		] {
			assert_eq!(name_date(name), Some(JULY4), "{name}");
		}
		// A phone dump inside a dated dir takes the dir's date
		let d = dirs(&["hosts", "phone", "2019-07-04"]);
		let v = judge(&input("photo.jpg", &d));
		assert_eq!((v.date_secs, v.date_source), (JULY4, DateSource::Name));

		for name in [
			"IMG_1234.jpg",        // four digits is a counter, not a date
			"12345678.bin",        // no plausible century
			"2019-13-04.jpg",      // month 13
			"20191341_000000.mp4", // nonsense compact
			"phone+15551234567.txt",
		] {
			assert_eq!(name_date(name), None, "{name}");
		}
	}

	/// **The window, and why it is a window.** A name is not a camera: it
	/// carries whatever whoever typed it felt like, so eight digits that
	/// parse as a calendar date are only a date inside the band a memory
	/// can live in. Both rows here were live disagreements — kurji read
	/// the same two names and said "undated", and a record one service
	/// dates and the other doesn't is the whole complaint.
	#[test]
	fn a_name_date_outside_the_window_is_a_number() {
		// The two the integration pass found.
		assert_eq!(name_date("19750304.dat"), None, "before the floor");
		assert_eq!(name_date("20991231.dat"), None, "past the horizon");
		// The edges themselves: the floor is in, the horizon is out.
		assert_eq!(name_date("1990-01-01.jpg"), Some(NAME_DATE_FLOOR_SECS));
		assert_eq!(
			name_date("2049-12-31.jpg"),
			Some(NAME_DATE_HORIZON_SECS - 86_400)
		);
		assert_eq!(name_date("2050-01-01.jpg"), None);
		assert!(!name_date_plausible(NAME_DATE_FLOOR_SECS - 1));
		assert!(name_date_plausible(NAME_DATE_FLOOR_SECS));
		assert!(!name_date_plausible(NAME_DATE_HORIZON_SECS));

		// …and the whole verdict follows: an out-of-window name falls
		// through to mtime, and says so, rather than filing the record
		// under a year nobody was alive for.
		let v = judge(&input("19750304.dat", &[]));
		assert_eq!(
			(v.date_secs, v.date_source),
			(1_000_000_000, DateSource::Mtime),
			"no name date left, so the tree's own word — and it is labelled Mtime"
		);
		assert!(!v.rules.contains(&R_NAME_DATE.to_string()));
	}

	#[test]
	fn labels_fire_on_names_and_ancestors_and_ride_provenance() {
		let d = dirs(&["hosts", "phone", "DCIM", "Camera"]);
		let v = judge(&input("IMG_1234.jpg", &d));
		assert!(v.labels.contains("camera"));
		assert!(v.rules.contains(&R_CAMERA.to_string()));

		let d = dirs(&["hosts", "phone", "WhatsApp Images"]);
		let v = judge(&input("IMG-20190704-WA0001.jpg", &d));
		assert_eq!(v.labels, ["whatsapp".to_string()].into());
		// …and the name alone is enough, no ancestor needed
		assert!(
			judge(&input("VID-20190704-WA0007.mp4", &[]))
				.labels
				.contains("whatsapp")
		);

		let d = dirs(&["hosts", "pc", "Screenshots"]);
		assert!(
			judge(&input("anything.png", &d))
				.labels
				.contains("screenshot")
		);
		assert!(
			judge(&input("Screen Shot 2021-06-13 at 9.15.01.png", &[]))
				.labels
				.contains("screenshot")
		);

		let d = dirs(&["hosts", "pc", "Downloads"]);
		assert!(
			judge(&input("tool-1.2.3.tar.gz", &d))
				.labels
				.contains("download")
		);
		assert!(
			!judge(&input("essay.docx", &d)).labels.contains("download"),
			"a document in Downloads isn't an installer"
		);
		assert!(
			judge(&input("essay.docx", &[])).labels.is_empty(),
			"no signal, no labels"
		);
	}

	#[test]
	fn judging_is_a_pure_function_of_its_input() {
		let d = dirs(&["hosts", "phone", "Camera"]);
		let mut i = input("IMG-20190704-WA0001.jpg", &d);
		i.mime = "image/jpeg";
		let (a, b) = (judge(&i), judge(&i));
		assert_eq!(
			a, b,
			"same input, same judgment — the cache's whole premise"
		);
	}

	/// **A calendar the floor can't vouch for gets no date at all.**
	/// Hinnant's days-from-civil is happy to be handed February 31st and
	/// answers March 3rd — a wrong date wearing a right one's clothes,
	/// which is worse than an absent one: a record `confident` calls
	/// dated is a record tier 2 never looks at again. So every answer is
	/// converted back and has to still say what was asked.
	#[test]
	fn a_day_that_never_happened_is_no_date() {
		for (y, m, d) in [
			(2019, 2, 30),
			(2019, 2, 31),
			(2019, 4, 31),
			(2019, 6, 31),
			(2019, 9, 31),
			(2019, 11, 31),
			(2019, 2, 29), // 2019 is not a leap year
			(1900, 2, 29), // …nor is a century that isn't a fourth one
		] {
			assert_eq!(civil_secs(y, m, d), None, "{y}-{m:02}-{d:02}");
		}
		// The leap days that did happen still answer, and round-trip.
		for (y, m, d) in [(2000, 2, 29), (2016, 2, 29), (2019, 2, 28)] {
			assert_eq!(
				civil_secs(y, m, d).map(civil_ymd),
				Some((y, m as u32, d as u32)),
				"{y}-{m:02}-{d:02}"
			);
		}
		// …and a name spelling one is a number, not a date near it.
		assert_eq!(name_date("2019-02-31 lake.jpg"), None);
		assert_eq!(name_date("20190231_123456.jpg"), None);
	}

	/// **The first *plausible* match wins, not the first match.** Phones
	/// and exporters put a serial in front of the date often enough that
	/// stopping at the first eight digits threw real dates away — and the
	/// two runs share their separator, so the scan has to resume *on* it.
	#[test]
	fn a_name_takes_its_first_plausible_date_not_its_first_number() {
		// A serial past the horizon, then the real date.
		assert_eq!(name_date("20991231_20190704.jpg"), Some(JULY4));
		assert_eq!(name_date("2099-12-31_2019-07-04.jpg"), Some(JULY4));
		// A serial before the floor, then the real date.
		assert_eq!(name_date("19750304-20190704.jpg"), Some(JULY4));
		// A day that never happened, then one that did.
		assert_eq!(name_date("20190231_20190704.jpg"), Some(JULY4));
		// The plausible one first still wins — order is not reversed.
		assert_eq!(name_date("20190704_20991231.jpg"), Some(JULY4));
		// And a name that is only numbers is still only numbers.
		assert_eq!(name_date("20991231_19750304.jpg"), None);
	}

	#[test]
	fn civil_round_trips() {
		assert_eq!(civil_secs(1970, 1, 1), Some(0));
		assert_eq!(civil_secs(2019, 7, 4), Some(JULY4));
		assert_eq!(year_month(JULY4), (2019, 7));
		assert_eq!(year_month(JULY4 + 86399), (2019, 7));
		assert_eq!(civil_secs(2000, 2, 29).map(year_month), Some((2000, 2)));
		assert_eq!(year_month(0), (1970, 1));
		assert_eq!(civil_ymd(JULY4), (2019, 7, 4));
		assert_eq!(civil_ymd(0), (1970, 1, 1));
		assert_eq!(civil_secs(2000, 2, 29).map(civil_ymd), Some((2000, 2, 29)));
		assert_eq!(civil_secs(1969, 12, 31), None, "pre-epoch is no fact");
	}
}
