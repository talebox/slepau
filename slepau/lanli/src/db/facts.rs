//! `facts` — the deterministic tier's answer, one row per unique content.
//!
//! The table every other module here joins against: a hash-keyed row that
//! transfers across machines, and the walked directory it was found in.
//! Nothing files by name and nothing files by mtime — [`DB::keys_of`] is
//! where that refusal is spelled out.

use std::collections::{BTreeMap, BTreeSet};

use common::household::{self, Tz};
use serde::{Deserialize, Serialize};
use smuni::rules::{DateSource, civil_ymd};

use super::{B3, DB};

/// One unique content, judged by tiers 0–1.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Facts {
	/// image, video, audio, document, text, archive, code, other.
	pub kind: String,
	/// Seconds since epoch; `source` says how much to trust it.
	pub date: u64,
	pub source: DateSource,
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub labels: BTreeSet<String>,
	/// The display name — one of the hash's many names, picked
	/// deterministically (smallest path wins).
	pub name: String,
	/// The tree entry behind `name`, when the content sits in a tree.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub entry: String,
	/// The media record — the route to the bytes (`/file/<id>`).
	pub media: String,
	pub size: u64,
	/// Width × height when media probed a picture — the look's "likely to
	/// matter" order: a 3890×5847 JPEG before a 48×48 icon.
	#[serde(skip_serializing_if = "is_zero")]
	pub pixels: u64,
	/// Nanoseconds since epoch, as the source machine reported it.
	pub mtime: u64,
	/// Who may see this content in a facet answer — kurji's owners,
	/// denormalized. The scoping invariant's join key.
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub owners: BTreeSet<String>,
	/// Provenance: the rule names that fired.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub rules: Vec<String>,
	/// kurji's record creation, seconds — the look's "newest first".
	#[serde(skip_serializing_if = "is_zero")]
	pub created: u64,
	/// kurji's `kept` tier (the attic's bulk) — the look takes curated
	/// content first.
	#[serde(skip_serializing_if = "is_false")]
	pub kept: bool,
	/// How it arrived — `drop` (a person, by hand) or `ingest` — and the
	/// drop it came with (kurji's `X-Batch`): what "came in together"
	/// means. Empty when kurji's record carries no stamp; the clock stands
	/// in.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub arrived: String,
	#[serde(skip_serializing_if = "String::is_empty")]
	pub drop: String,
	/// The folder inside the drop, when a whole folder was dropped (kurji's
	/// `X-Path`, sanitized): a drop is a directory without a path, and this
	/// is the path it has after all.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub drop_path: String,
	/// The ingest run this arrived with (kurji's `X-Batch`, dacru's stamp,
	/// `ingest_<ts>_<rand>`) when `arrived == "ingest"` — the arrivals
	/// shelf's own unit (`crate::arrivals`, seam 7), distinct from the
	/// directory, which stays the judgment unit (`crate::groups`). Empty
	/// when kurji's record carries no stamp; the clock chain stands in.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub ingest: String,
	/// What the file says about itself: an audio track's tags, as one
	/// line ("Title — Artist · Album"). A fact from media, not a look.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub tagged: String,
	/// The listen (`crate::hear`): the words in the first minute, from
	/// the judgment cache like the look. Empty until a transcriber heard it.
	/// **Also the sound read's key** ([`crate::look::key_of`]): a track's
	/// read is of these words, so a re-hear that moves them asks the small
	/// model again.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub heard: String,
	// ── the look (`crate::look`) — filled from the judgment cache on every
	// derive, so a re-sweep rebuilds them; empty until the model has seen it
	#[serde(skip_serializing_if = "String::is_empty")]
	pub caption: String,
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub tags: Vec<String>,
	/// Readable text in the picture, or the head of a document — never a
	/// track's: a song's words are what was *heard* (`heard`), so a read of
	/// sound leaves this empty (`crate::look::no_readable_text`).
	#[serde(skip_serializing_if = "String::is_empty")]
	pub seen_text: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub people: Option<u32>,
	/// `YYYY` or `YYYYs`, from visual cues alone — a guess, named as one.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub when_guess: String,
	/// photo, screenshot, document, scan, art, other — what the model saw.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub look_kind: String,
	/// The probe's 64-bit dHash (kurji's `FactsRow::phash`, ask #5) — the
	/// Hamming rung's whole input (`smuni::clusters`, seam 8). `None` for
	/// anything with no raster to hash, or when kurji's probe carries
	/// none; never retried forever, same story as kurji's own `phash_read`.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub phash: Option<u64>,
}

/// Is `date` a day as this library writes one? Noon UTC, in seconds — the hour
/// a *day* is written at, because a day has no clock and noon survives every
/// timezone. The encoding is the web's
/// (`web/apps/kurji/librarian.js::ts_of_day`) and the box's own
/// (`slepau/tavla/src/tools/tell_librarian.rs`), and it is **not changed
/// here**: what changes is which clock reads a date that is *not* one.
pub const NOON: u64 = 12 * 3600;

fn is_zero(v: &u64) -> bool { *v == 0 }
fn is_false(v: &bool) -> bool { !v }

impl Facts {
	/// Fills the look fields from one look, clearing them from `None`.
	pub fn set_look(&mut self, look: Option<&crate::look::Look>) {
		let look = look.cloned().unwrap_or_default();
		self.caption = look.caption;
		self.tags = look.tags;
		self.seen_text = look.text.unwrap_or_default();
		self.people = look.people;
		self.when_guess = look.when.unwrap_or_default();
		self.look_kind = look.kind.unwrap_or_default();
	}

	/// **Is this row's date a *moment*** — a real instant, and not a day or a
	/// wall clock written down?
	///
	/// `DateSource::Told` is the one rung both kinds arrive on: a day somebody
	/// picked, or a box that *told* the librarian, is written at **noon UTC**
	/// ([`NOON`], `web/apps/kurji/librarian.js::ts_of_day`), while the `X-Taken`
	/// header a maker sends is the instant it drew the picture
	/// (`slepau/kurji/src/db/taken.rs::from_headers`) — which is why a made
	/// picture's own day has to be cut like any other instant.
	///
	/// Every other rung is a wall clock and *stays as written*: EXIF carries no
	/// zone and is read as UTC (`slepau/kurji/src/db/probe.rs::exif_taken`), a
	/// name's eight digits are a day at midnight, and a day that is read back in
	/// another zone is a day moved. This is `web/apps/kurji/librarian.js::is_day`
	/// asked the other way round, on the same encoding.
	pub fn is_moment(&self) -> bool {
		self.source == DateSource::Told && self.date % 86_400 != NOON
	}

	/// **The civil day this row belongs to, on the clock that day was written
	/// on**: a moment is the household's (`common::household`), and every wall
	/// clock in here reads as written.
	pub fn day_of(&self, zone: Tz) -> (i64, u32, u32) {
		if !self.is_moment() {
			return civil_ymd(self.date);
		}
		let (year, month, day) = household::civil(zone, self.date);
		(year as i64, month, day)
	}
}

/// One walked directory — derived by every sweep, never persisted.
#[derive(Clone, Debug, Default)]
pub struct DirInfo {
	pub subdirs: u64,
	pub total_files: u64,
	/// Every direct hashed child — a judged label applies to all of them.
	pub files: BTreeSet<B3>,
}

/// Tiers 0–1 placed this content confidently: a date better than mtime,
/// or any label. What's left is what the model's judgment exists for.
pub fn confident(f: &Facts) -> bool {
	f.source != DateSource::Mtime || !f.labels.is_empty()
}

impl DB {
	pub fn facts_len(&self) -> usize { self.facts.len() }

	pub fn get(&self, b3: &B3) -> Option<&Facts> { self.facts.get(b3) }

	/// Every judged content — the cluster ladder's projection.
	pub fn facts_iter(&self) -> impl Iterator<Item = (&B3, &Facts)> { self.facts.iter() }

	/// One sweep's whole answer, diffed in: rows that changed are written,
	/// rows the sweep no longer says are dropped, and the count of both is
	/// returned. Wholesale on purpose — regenerability by construction:
	/// the table always equals the last sweep's derivation, so a wiped
	/// spine and a re-sweep can't disagree.
	///
	/// **The spineless writer.** A running box lands through
	/// [`DB::land_sweep`], which commits each row's `FactSet` fact with it;
	/// this wholesale swap is the unit tests' and the savefile era's, and
	/// it never mints a fact.
	pub fn replace_facts(&mut self, new: BTreeMap<B3, Facts>) -> u64 {
		let changed = self.facts_diff(&new);
		if changed > 0 {
			self.facts = new;
			self.retain_live();
			self.rebuild_index();
			self.regroup();
		}
		changed
	}

	/// How many rows a derivation would write: the ones it says something
	/// new about, plus the ones it no longer says at all. The count both
	/// [`Self::replace_facts`] and [`DB::absorb_sweep`] answer with, in
	/// one place so the two can never disagree about what "changed" is.
	pub(super) fn facts_diff(&self, new: &BTreeMap<B3, Facts>) -> u64 {
		let mut changed = 0;
		for (b3, facts) in new {
			if self.facts.get(b3) != Some(facts) {
				changed += 1;
			}
		}
		changed += self
			.facts
			.keys()
			.filter(|b3| !new.contains_key(*b3))
			.count() as u64;
		changed
	}

	/// The facet keys one row files under. Only a person's word, EXIF, or
	/// a name dates a thing (docs/lanli.md, refusals) — an mtime files
	/// nothing under by-date.
	///
	/// **The month is cut on the household's clock** (`common::household`),
	/// because the box cuts it and the family reads it: a picture made at 20:21
	/// on the 31st was filed under the *next* month — the box's day was already
	/// the 1st on UTC — so the July a family browsed had a hole in it and August
	/// had a stranger. A wall clock files as written, for [`Facts::day_of`]'s
	/// reason. `zone` is handed in rather than read here so the cut is a cell's.
	pub(super) fn keys_of(facts: &Facts, zone: Tz) -> Vec<String> {
		let mut keys = vec![format!("kind/{}", facts.kind)];
		if facts.source != DateSource::Mtime {
			let (year, month, _) = facts.day_of(zone);
			keys.push(format!("date/{year}/{month:02}"));
		}
		keys
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn fact(date: u64, source: DateSource) -> Facts {
		Facts {
			kind: "image".into(),
			date,
			source,
			..Default::default()
		}
	}

	fn zone(name: &str) -> Tz { name.parse().expect("an IANA name") }

	/// **A moment is a real instant, and a wall clock is not.** The rung a
	/// person's word writes (`told`) carries both kinds, and the noon-UTC
	/// encoding is the whole difference — the same test
	/// `web/apps/kurji/librarian.js::is_day` makes on the client.
	#[test]
	fn only_a_told_instant_is_a_moment() {
		assert!(!fact(1_562_198_400, DateSource::Exif).is_moment());
		assert!(!fact(1_562_198_400, DateSource::Name).is_moment());
		assert!(!fact(1_562_198_400, DateSource::Mtime).is_moment());
		assert!(
			fact(1_562_198_400, DateSource::Told).is_moment(),
			"midnight is an instant: only noon means *a day*"
		);
		assert!(
			!fact(1_562_198_400 + NOON, DateSource::Told).is_moment(),
			"noon is"
		);
		assert!(fact(1_562_198_400 + 21 * 3600, DateSource::Told).is_moment());
	}

	/// **The month a picture the box drew at 20:21 local files under is the
	/// family's**, not the next one: `2026-08-01T01:00Z` is still the evening of
	/// the 31st in New York, and the facet key follows the family — a July with
	/// a hole in it and an August with a stranger in it is exactly what the box's
	/// own UTC cut produced. The zone is handed in, so the cell says the same
	/// thing on any machine.
	#[test]
	fn a_moment_files_under_the_households_month() {
		let made = fact(1_785_546_000, DateSource::Told);
		assert_eq!(DB::keys_of(&made, zone("America/New_York")), [
			"kind/image",
			"date/2026/07"
		]);
		assert_eq!(DB::keys_of(&made, zone("UTC")), [
			"kind/image",
			"date/2026/08"
		]);
	}

	/// **A wall clock and a picked day stay as written**, which is what the
	/// doctrine's second rule says and why this is not one flat
	/// `household::civil` over `facts.date`: a camera's `DateTimeOriginal` carries
	/// no zone and is stored read as UTC
	/// (`slepau/kurji/src/db/probe.rs::exif_taken`), so cutting it on a −4 clock
	/// would move a photograph taken at 00:30 on the 1st into June; and a day
	/// somebody picked is written at noon UTC so that the day survives every
	/// zone — even the ones past the date line.
	#[test]
	fn a_wall_clock_and_a_picked_day_stay_as_written() {
		let camera = fact(1_561_941_000, DateSource::Exif);
		assert_eq!(DB::keys_of(&camera, zone("America/New_York")), [
			"kind/image",
			"date/2019/07"
		]);
		let picked = fact(1_564_574_400, DateSource::Told); // noon UTC, 31 July
		assert_eq!(
			DB::keys_of(&picked, zone("Pacific/Kiritimati")),
			["kind/image", "date/2019/07"],
			"a day is a day, +14 or not"
		);
	}

	/// An mtime dates nothing, as it always did — the refusal is the by-date
	/// facet's own (`docs/lanli.md`).
	#[test]
	fn an_mtime_still_files_nowhere_by_date() {
		assert_eq!(
			DB::keys_of(&fact(1_785_546_000, DateSource::Mtime), zone("UTC")),
			["kind/image"]
		);
	}
}
