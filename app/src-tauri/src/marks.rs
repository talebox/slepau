//! **The household's marks, written down where a cold wake can reach them.**
//!
//! A notification face with no picture is the bundled grey disc
//! (`res/drawable/ic_face.xml`) unless the phone knows who is speaking — and
//! only the webview knows, because the rule that says what a name looks like
//! lives in one place (`web/common/utils/identity.js`: FNV-1a, `mark_of`'s four
//! glyphs, `hue_of`'s wheel) and is **not** re-derived here. The webview
//! computes the marks it already draws — its own rule, in its own engine — and
//! hands the household over the bridge ([`crate::commands::marks`]); this
//! module writes it down.
//!
//! **Why a file at all.** A wake is headless: no window, no webview, nothing
//! that could ask the page what a name looks like ([`crate::wake::once`]). An
//! in-memory map would be empty exactly when a knock arrives, so the cache is a
//! JSON object at the root of the data dir, beside `push.json` and
//! `families.json` — the one directory both the app and the wake already open
//! (`Shell::data`, and the `context.dataDir` Android passes to `Wake.pass`):
//!
//! ```json
//! {"milo": {"mark": 2, "tint": "#c26a3a"}}
//! ```
//!
//! **Nothing here derives anything.** A name the cache does not hold has no
//! mark, a file that cannot be read has none either, and the old disc is the
//! answer in both cases — never an invented one, and never a stopped
//! notification ([`Cache::silence`] is how the wake says which silence it was).
//! That is also why reading is total and validation is strict: a file with one
//! entry no webview would write is a file this app did not write, and it
//! answers *nothing* rather than half-true.

use std::{
	collections::{BTreeMap, HashMap},
	path::{Path, PathBuf},
};

use client::family::store::write_atomic;
use log::warn;
use serde::{Deserialize, Serialize};

/// One name's mark, exactly as the browser computed it
/// (`web/common/utils/identity.js::mark_of`/`hue_of`, the hue resolved to sRGB
/// by `identity.js::tint_of`): which of the four glyphs, and the colour of its
/// disc.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
	/// `mark_of(name)`: 0 atoms, 1 orbit, 2 gear, 3 wave
	/// (`web/common/comps/UserImg.svelte` draws them).
	pub mark: u8,
	/// The disc's colour, `#rrggbb` — the browser's own sRGB for the name's
	/// hue on the shade's dark `--paint-l`.
	pub tint: String,
}

impl Mark {
	/// Is this a mark the phone could draw? The webview is the only writer,
	/// but the file outlives the write: a glyph outside the four, or a tint
	/// that is not `#rrggbb`, is not a mark this app was handed.
	fn sound(&self) -> bool { self.mark < 4 && is_hex_colour(&self.tint) }
}

/// `#rrggbb`, either case — what the browser's own answer is formatted as.
fn is_hex_colour(tint: &str) -> bool {
	let bytes = tint.as_bytes();
	bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

/// Where the cache lives: the data dir's root, beside `push.json`.
pub fn path(data: &Path) -> PathBuf { data.join("marks.json") }

/// Writes the household's marks down — atomically, so an interrupted write
/// leaves the previous cache standing rather than half of one (the file itself
/// is the only thing that must never be torn: a torn cache is
/// [`Cache::Unreadable`], i.e. every face back to the grey disc).
pub fn write(data: &Path, marks: &HashMap<String, Mark>) -> Result<(), String> {
	// A `BTreeMap`, so the same map is always the same bytes and two writes of
	// an unchanged roster are indistinguishable in a diff.
	let ordered: BTreeMap<&str, &Mark> = marks.iter().map(|(n, m)| (n.as_str(), m)).collect();
	let bytes = serde_json::to_vec(&ordered)
		.map_err(|err| format!("the marks didn't serialise: {err}"))?;
	write_atomic(&path(data), &bytes).map_err(|err| format!("the marks didn't write: {err}"))
}

/// What the cache answered. **Absent and unreadable are not the same thing**
/// (the house rule): both answer no mark, and [`Self::silence`] is the one
/// place the two are told apart — for the wake's own log line, never for a
/// face.
pub enum Cache {
	/// The file, and the marks in it.
	Marks(HashMap<String, Mark>),
	/// No file: this phone has never had the webview hand its roster over —
	/// never opened the app for this household, or the app is new here.
	Missing,
	/// The file is there and is not this shape: a write that died, a hand in
	/// it, or a mark no webview would draw.
	Unreadable,
}

impl Cache {
	/// The mark a name wears — **its own and nobody else's**. A name the cache
	/// does not hold answers nothing: no mark is ever invented here, because
	/// the rule that would invent one (`mark_of`) is the webview's and this
	/// module has no hash of its own.
	pub fn get(&self, name: &str) -> Option<&Mark> {
		match self {
			Self::Marks(marks) => marks.get(name),
			Self::Missing | Self::Unreadable => None,
		}
	}

	/// Why there are no marks, in one clause — or `None` when there are. The
	/// wake says this out loud once per look that decorates a bubble: a
	/// silence here is how the all-grey shade hid before.
	pub fn silence(&self) -> Option<&'static str> {
		match self {
			Self::Marks(_) => None,
			Self::Missing => Some("no marks are cached on this phone yet"),
			Self::Unreadable => Some("the cached marks made no sense"),
		}
	}
}

/// Reads the cache. **Never fails**: a missing, empty or malformed file is a
/// [`Cache`] with no marks in it, and a read that cannot tell "absent" from
/// "unreadable" would make the wake lie about which silence it heard.
pub fn read(data: &Path) -> Cache {
	let Ok(text) = std::fs::read_to_string(path(data)) else {
		return Cache::Missing;
	};
	let parsed: HashMap<String, Mark> = match serde_json::from_str(&text) {
		Ok(parsed) => parsed,
		Err(err) => {
			warn!("The cached marks made no sense: {err}");
			return Cache::Unreadable;
		},
	};
	// One entry no webview would write is a file this app did not write — the
	// whole file answers nothing rather than the good half of it.
	if parsed.values().any(|mark| !mark.sound()) {
		warn!("The cached marks hold a mark no webview would draw.");
		return Cache::Unreadable;
	}
	Cache::Marks(parsed)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A scratch dir of this process's own, the way this crate's other tests
	/// take one (`notify::tests`).
	fn scratch(name: &str) -> PathBuf {
		let dir = std::env::temp_dir().join(format!("talebox_marks_{name}_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		dir
	}

	fn mark(glyph: u8, tint: &str) -> Mark {
		Mark {
			mark: glyph,
			tint: tint.to_owned(),
		}
	}

	fn held(marks: &[(&str, Mark)]) -> HashMap<String, Mark> {
		marks
			.iter()
			.map(|(name, m)| ((*name).to_owned(), m.clone()))
			.collect()
	}

	/// **A round trip is the same map, name for name** — what the webview
	/// handed over is what the wake reads back, which is the whole cache.
	#[test]
	fn a_round_trip_is_the_same_map() {
		let dir = scratch("round");
		let marks = held(&[
			("milo", mark(2, "#c26a3a")),
			("rubend", mark(0, "#4ac06c")),
			("anna", mark(3, "#7b74d8")),
		]);
		write(&dir, &marks).expect("the marks write");
		match read(&dir) {
			Cache::Marks(back) => assert_eq!(back, marks),
			Cache::Missing => panic!("the cache we just wrote read as absent"),
			Cache::Unreadable => panic!("the cache we just wrote read as unreadable"),
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A name the cache does not hold answers nothing**: the wake never
	/// invents a mark, so a stranger's line keeps the bundled disc.
	#[test]
	fn a_name_the_cache_does_not_hold_answers_nothing() {
		let dir = scratch("stranger");
		write(&dir, &held(&[("milo", mark(1, "#c26a3a"))])).expect("the marks write");
		let cache = read(&dir);
		assert_eq!(cache.get("milo"), Some(&mark(1, "#c26a3a")));
		assert_eq!(cache.get("nobody"), None);
		// …and an empty name is a name, not a wildcard.
		assert_eq!(cache.get(""), None);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **Absent and unreadable are told apart, and neither answers a mark.**
	/// A cache that cannot be read must never stop a notification — and must
	/// never be half-read either: one bad entry is the whole file answering
	/// nothing.
	#[test]
	fn an_unreadable_or_malformed_file_answers_nothing() {
		let dir = scratch("malformed");
		// No file at all: absent, and said so.
		let missing = read(&dir);
		assert_eq!(missing.get("milo"), None);
		assert!(matches!(missing, Cache::Missing));
		assert!(missing.silence().is_some());
		// A file that isn't JSON, and one whose one entry is not a mark a
		// webview would write — a glyph outside the four, and a tint that is
		// not `#rrggbb`.
		for text in [
			"{oh no",
			"[]",
			r##"{"milo": {"mark": 4, "tint": "#c26a3a"}}"##,
			r#"{"milo": {"mark": 2, "tint": "red"}}"#,
			r##"{"milo": {"mark": 2, "tint": "#c26a3"}}"##,
		] {
			std::fs::create_dir_all(&dir).ok();
			std::fs::write(path(&dir), text).expect("the file writes");
			let cache = read(&dir);
			assert_eq!(cache.get("milo"), None, "{text}");
			assert!(matches!(cache, Cache::Unreadable), "{text}");
			assert!(cache.silence().is_some(), "{text}");
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **An entry is used only for its own name** — one household's two people
	/// never swap discs, and a name that merely starts or ends like another's
	/// is a different name.
	#[test]
	fn an_entry_is_used_only_for_its_own_name() {
		let dir = scratch("ownname");
		write(
			&dir,
			&held(&[
				("milo", mark(0, "#4ac06c")),
				("milord", mark(1, "#c26a3a")),
				(" milo", mark(2, "#7b74d8")),
			]),
		)
		.expect("the marks write");
		let cache = read(&dir);
		assert_eq!(cache.get("milo"), Some(&mark(0, "#4ac06c")));
		assert_eq!(cache.get("milord"), Some(&mark(1, "#c26a3a")));
		assert_eq!(cache.get(" milo"), Some(&mark(2, "#7b74d8")));
		assert_eq!(cache.get("milo "), None);
		std::fs::remove_dir_all(&dir).ok();
	}
}
