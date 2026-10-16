//! **The rule, derived here** — one name is one mark, and the shell has it
//! without a webview, a bridge or a file.
//!
//! `web/common/utils/identity.js` is where a name's identity has always been
//! spelled: FNV-1a over the name's UTF-16 code units, the low two bits picking
//! one of four glyphs ([`mark_of`]), and one wheel of hues ([`hue_of`]) with
//! the box's own 240–300 band (and its 10° margins) cut out for her alone.
//! This module is that rule **mirrored in Rust**, so the notification face a
//! wake bakes needs nothing from the page: no Tauri command, no JS wrapper, no
//! cache beside `push.json` and no cold read. `notify.rs` asks [`of`] for a
//! person's name and [`worn`] for a speaker the core calls the box, and gets
//! the same shapes the page draws.
//!
//! **UTF-16, not UTF-8.** `identity.js` hashes `str.charCodeAt(i)` — the UTF-16
//! *code units* — so [`fnv1a`] walks `str::encode_utf16`, never `as_bytes`. A
//! name with any non-ASCII character is where the two spellings part (an emoji
//! is one `char`, two code units, four UTF-8 bytes); hashing bytes would give a
//! different mark and hue for exactly those names. The fixture below pins the
//! spelling — see `a_non_bmp_name_hashes_as_utf16`.
//!
//! **The wheel, mirrored whole.** [`hue_of`] is `(h >>> 2) % 280`, folded so
//! that anything landing in 230–309 jumps up by 80 instead: a wheel of 280
//! hues that simply does not contain the box's band, not a nudge out of it.
//! [`box_hue_of`] is the same hash laid *inside* 240–300, for the box's own
//! *hue* — a room's pane, not her face, which is the lyre ([`worn`]). Neither
//! is `h % 360`.
//!
//! **oklch → sRGB, once.** The disc is painted `oklch(var(--paint-l) 0.16
//! <hue>)` (`web/common/comps/UserImg.svelte`); a notification shade has no
//! CSS, so the hue is folded to bytes here — Oklch → Oklab → linear sRGB →
//! gamma-encoded sRGB, the CSS Color 4 sample code's own matrices. The
//! lightness is the **dark** block's `--paint-l`, 0.72
//! (`web/common/optics/styles/water.css`), because a notification shade is the
//! dark one whatever theme the app shows; the chroma is the 0.16 the disc
//! spells. A cell reads that CSS and refuses a dark value this module does not
//! carry.
//!
//! **Every name with a `who` gets a mark**, so `res/drawable/ic_face.xml` is
//! left for exactly one line: the one that names nobody. There is no cache to
//! miss: [`of`] derives, always, and answers `None` only for the empty name
//! (nobody speaking), which `notify.rs` hands to the phone as no mark at all.
//!
//! **One name is not on the wheel: the box's.** Her face is her lyre
//! (`web/apps/tavla/LyraMark.svelte`), drawn once by hand in the house's own
//! stroke vocabulary — a 24-box, round caps, 1.7, in `currentColor` — and
//! **ink, not a plate**: the owner's ruling (2026-09-28, *can we make lyra's
//! icon not be filled with a color*) took her disc away, and with it the one
//! place a hue stood still while everything around it moved. So a speaker the
//! core judges to be the box does not get [`of`]'s derived disc at all: the
//! rule is [`worn`], which answers [`Mark::Lyre`] for her and the disc for
//! everybody else — and there is no fifth glyph, because the four ids
//! [`mark_of`] picks are people's. [`box_hue_of`] stays what it always was:
//! her *hue* (a room's pane), never her face.

use serde::{Deserialize, Serialize};

/// **What one speaker wears where no picture answered**, in the shape the
/// record carries and `Notices.kt` draws. A person's is a disc: one of the four
/// glyphs ([`mark_of`]) punched out of the name's own hue ([`tint_of`]). The
/// box's is her lyre, and **not a plate at all** — one drawing, two kinds, and
/// the `kind` tag is how the record tells them apart (`Notices.kt::face`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Mark {
	/// A person's: which of the four glyphs, and the `#rrggbb` of the disc it
	/// is punched out of (`web/common/comps/UserImg.svelte` draws them).
	Disc {
		/// `mark_of(name)`: 0 atoms, 1 orbit, 2 gear, 3 wave
		/// (`web/common/comps/UserImg.svelte` draws them).
		mark: u8,
		/// The disc's colour, `#rrggbb`: [`rgb_of`]'s own bytes for the name's hue.
		tint: String,
	},
	/// **The box's own face**: her lyre (`web/apps/tavla/LyraMark.svelte`), a
	/// drawing stroked in ink and never a filled plate. The shade draws it on
	/// its own surface (`Notices.kt::lyre`), and the four glyph ids stay
	/// people's — there is no fifth.
	Lyre,
}

/// **FNV-1a, 32-bit, over the name's UTF-16 code units** — the same walk as
/// `identity.js::fnv1a`'s `str.charCodeAt(i)` loop, `Math.imul`'s 32-bit
/// wrapping multiply and all. A missing name is the empty string's hash, as
/// there.
pub fn fnv1a(name: &str) -> u32 {
	let mut h: u32 = 0x811c_9dc5;
	for unit in name.encode_utf16() {
		h ^= u32::from(unit);
		h = h.wrapping_mul(0x0100_0193);
	}
	h
}

/// The box's own band (`identity.js::BOX_HUES`): her chats and her mark live
/// here, and nobody else's hue may.
pub const BOX_HUES: [u16; 2] = [240, 300];

/// The ten degrees of margin either side of her band — the owner's *<230 and
/// >310*: nobody draws a hue a step away from hers.
const MARGIN: u16 = 10;

/// Where everybody else's wheel ends before the jump: `BOX_HUES[0] - MARGIN`.
const FREE_LOW: u16 = BOX_HUES[0] - MARGIN;

/// How wide that wheel is — 360 less her band and both margins: 280.
const FREE_HUES: u16 = 360 - (BOX_HUES[1] - BOX_HUES[0]) - 2 * MARGIN;

/// One hash, two answers: the low bits pick the mark…
pub fn mark_of(name: &str) -> u8 { (fnv1a(name) & 3) as u8 }

/// …the next ones pick its hue — **never in the box's own band**. The fold is
/// a jump: `(h >>> 2) % 280`, and anything at or above [`FREE_LOW`] (230)
/// moves up by the 80 hues her band and margins take with them.
pub fn hue_of(name: &str) -> u16 {
	let m = (fnv1a(name) >> 2) % u32::from(FREE_HUES);
	let m = m as u16;
	if m < FREE_LOW {
		m
	} else {
		m + (360 - FREE_HUES)
	}
}

/// **The box's own hue** — her mark's: the same hash laid inside 240–300
/// instead of onto the wider wheel.
pub fn box_hue_of(name: &str) -> u16 {
	BOX_HUES[0] + ((fnv1a(name) >> 2) % u32::from(BOX_HUES[1] - BOX_HUES[0])) as u16
}

/// The disc's lightness: the **dark** block's `--paint-l`
/// (`web/common/optics/styles/water.css`), the shade's own whatever theme the
/// app shows.
const TINT_L: f64 = 0.72;

/// The disc's chroma, the same `0.16` `UserImg.svelte` spells.
const TINT_C: f64 = 0.16;

/// **`oklch(TINT_L TINT_C hue)` as an `#rrggbb`** — the bytes the browser's
/// own fold would paint, by the CSS Color 4 sample code: Oklab → LMS (cubed) →
/// XYZ (D65) → linear sRGB, gamma-encoded and rounded. Lowercase, and clamped
/// at both ends. (Chromium's own 8-bit fold agrees with this at every hue
/// except where the true value sits astride a rounding boundary; see
/// `web/common/utils/marks_fixture.mjs`.)
pub fn rgb_of(hue: u16) -> [u8; 3] {
	let h = f64::from(hue).to_radians();
	// oklch → oklab: a = C·cos h, b = C·sin h.
	let (a, b) = (TINT_C * h.cos(), TINT_C * h.sin());
	// oklab → LMS'.
	let lms = [
		(TINT_L + 0.396_337_777_376_174_9 * a + 0.215_803_757_309_913_6 * b).powi(3),
		(TINT_L - 0.105_561_345_815_658_6 * a - 0.063_854_172_825_813_3 * b).powi(3),
		(TINT_L - 0.089_484_177_529_811_9 * a - 1.291_485_548_019_409_2 * b).powi(3),
	];
	// LMS → XYZ (D65).
	let xyz = [
		1.226_879_873_374_155_7 * lms[0] - 0.557_814_996_555_481_3 * lms[1]
			+ 0.281_391_050_177_215_83 * lms[2],
		-0.040_575_762_624_313_72 * lms[0] + 1.112_286_829_397_059_4 * lms[1]
			- 0.071_711_066_661_517_01 * lms[2],
		-0.076_372_949_746_721_42 * lms[0] - 0.421_493_323_962_791_4 * lms[1]
			+ 1.586_924_024_427_241_8 * lms[2],
	];
	// XYZ → linear sRGB.
	let linear = [
		3.240_969_941_904_522_6 * xyz[0]
			- 1.537_383_177_570_094 * xyz[1]
			- 0.498_610_760_293_003_4 * xyz[2],
		-0.969_243_636_280_879_6 * xyz[0]
			+ 1.875_967_501_507_720_2 * xyz[1]
			+ 0.041_555_057_407_175_59 * xyz[2],
		0.055_630_079_696_993_66 * xyz[0] - 0.203_976_958_888_976_52 * xyz[1]
			+ 1.056_971_514_242_878_6 * xyz[2],
	];
	linear.map(channel)
}

/// One linear sRGB channel, gamma-encoded (`≤ 0.0031308` is the linear
/// segment) and rounded to `0..=255`, clamped at both ends.
fn channel(x: f64) -> u8 {
	let encoded = if x <= 0.003_130_8 {
		12.92 * x
	} else {
		1.055 * x.powf(1.0 / 2.4) - 0.055
	};
	(encoded * 255.0).round().clamp(0.0, 255.0) as u8
}

/// The disc's colour as the `#rrggbb` the record carries.
pub fn tint_of(hue: u16) -> String {
	let [r, g, b] = rgb_of(hue);
	format!("#{r:02x}{g:02x}{b:02x}")
}

/// **What a person's name wears.** `Some` for every name that names somebody —
/// no cache, no window, no page to ask — and `None` for the empty name alone: a
/// line nobody spoke is the one the phone must still draw its bundled disc
/// for. The box's own name is not a person here; [`worn`] is the whole rule.
pub fn of(name: &str) -> Option<Mark> {
	if name.is_empty() {
		return None;
	}
	Some(Mark::Disc {
		mark: mark_of(name),
		tint: tint_of(hue_of(name)),
	})
}

/// **What a speaker wears where no picture outranks it** — the box's lyre, or
/// the disc [`of`] derives for a person's name.
///
/// `by_box` is **the core's own judgement, never a second rule here**: a line's
/// comes from the transcript's own role
/// (`slepau/tavla/src/conversation/view.rs::ViewRole::Assistant`, what
/// `AssistantMessage.svelte` draws her words with), and a row's newest
/// speaker's from `notify::Item::by_box` (its `members` tell the box from a
/// person). A name is a name either way — the box is one voice in the room as
/// far as this rule cares, and her face is not on the wheel.
pub fn worn(name: &str, by_box: bool) -> Option<Mark> {
	if by_box {
		return Some(Mark::Lyre);
	}
	of(name)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// **The fixture is the pin.** `web/common/utils/marks.fixture.json`
	/// carries, per name, the hash, mark and hue `identity.js` produces and
	/// the `#rrggbb` a real Chromium fold of the disc's own `oklch(...)` gave
	/// (its regeneration is one command, in the file's own header). A JS cell
	/// reads the same file and asserts `identity.js` still produces the marks
	/// and hues; this cell asserts this module produces all four values. Move
	/// either rule and one of the pair goes red.
	const FIXTURE: &str = include_str!("../../../web/common/utils/marks.fixture.json");

	/// The dark block's `--paint-l`, read out of the web's own CSS so a palette
	/// move cannot leave [`TINT_L`] behind.
	const WATER_CSS: &str = include_str!("../../../web/common/optics/styles/water.css");

	/// One fixture row, as the JSON spells it.
	fn fixture() -> Vec<(String, u32, u8, u16, String)> {
		let doc: serde_json::Value =
			serde_json::from_str(FIXTURE).expect("the fixture is JSON");
		doc["names"]
			.as_object()
			.expect("the fixture has `names`")
			.iter()
			.map(|(name, row)| {
				(
					name.clone(),
					row["h"].as_u64().expect("h") as u32,
					row["mark"].as_u64().expect("mark") as u8,
					row["hue"].as_u64().expect("hue") as u16,
					row["rgb"].as_str().expect("rgb").to_owned(),
				)
			})
			.collect()
	}

	/// **Every fixture name reproduces its fixture row** — the hash, the mark,
	/// the hue and the browser's rgb. Nothing here is derived from this
	/// module's own answer; the numbers are the web's and the engine's.
	#[test]
	fn the_rule_reproduces_the_fixtures_own_names() {
		let rows = fixture();
		assert!(rows.len() >= 12, "a spread of names, not one");
		for (name, h, mark, hue, rgb) in rows {
			assert_eq!(fnv1a(&name), h, "fnv1a({name:?})");
			assert_eq!(mark_of(&name), mark, "mark_of({name:?})");
			assert_eq!(hue_of(&name), hue, "hue_of({name:?})");
			assert_eq!(tint_of(hue), rgb, "tint_of(hue_of({name:?}))");
		}
	}

	/// **The UTF-16 spelling, pinned by a pair.** `"🌊 Sea shanties"` holds a
	/// non-BMP character — one `char`, a surrogate pair in UTF-16, four UTF-8
	/// bytes — so the two spellings part here and nowhere in an ASCII name.
	/// The web's UTF-16 hash gives (mark 3, hue 75); hashing the name's UTF-8
	/// bytes instead gives (0, 188). The fixture holds the web's pair, so a
	/// byte-walking `fnv1a` fails both this cell and the fixture's.
	#[test]
	fn a_non_bmp_name_hashes_as_utf16() {
		let name = "🌊 Sea shanties";
		// The UTF-8 spelling, spelled out, for the contrast the pin rests on.
		let mut utf8: u32 = 0x811c_9dc5;
		for byte in name.as_bytes() {
			utf8 ^= u32::from(*byte);
			utf8 = utf8.wrapping_mul(0x0100_0193);
		}
		assert_ne!(fnv1a(name), utf8, "the two spellings must differ here");
		// The same wheel, applied to each hash, for the pair the pin rests on.
		let wheel = |h: u32| {
			let m = (h >> 2) % u32::from(FREE_HUES);
			if (m as u16) < FREE_LOW {
				m as u16
			} else {
				m as u16 + (360 - FREE_HUES)
			}
		};
		// The web's UTF-16 hash gives (3, 75); a byte-walking one gives (0, 188).
		assert_eq!(
			(mark_of(name), hue_of(name)),
			(3, 75),
			"the web's UTF-16 pair"
		);
		assert_eq!(
			((utf8 & 3) as u8, wheel(utf8)),
			(0, 188),
			"the byte-walking pair"
		);
		assert_ne!(
			(mark_of(name), hue_of(name)),
			((utf8 & 3) as u8, wheel(utf8))
		);
	}

	/// **Every name that names somebody gets a mark; nobody's keeps none.**
	/// There is no cache to be missing, so `ic_face` is left for one line only
	/// — the one that names nobody.
	#[test]
	fn every_name_that_names_somebody_wears_a_mark() {
		for name in ["milo", "rubend", "Renée", "🌊 Sea shanties", " ", "0"] {
			let mark = of(name).unwrap_or_else(|| panic!("{name:?} names somebody"));
			match mark {
				Mark::Disc { mark, tint } => {
					assert!(mark < 4);
					assert!(tint.len() == 7 && tint.starts_with('#'));
				},
				Mark::Lyre => panic!("a person wears a disc, not the box's lyre"),
			}
		}
		assert_eq!(of(""), None, "the empty name is nobody");
	}

	/// **The box wears her lyre and never a disc** ([`worn`]): the owner's
	/// ruling took her plate away, so a speaker the core calls the box answers
	/// her drawing, whatever the name — and the same name as a *person* still
	/// answers the disc [`of`] derives. Nobody speaking is still `None`, and an
	/// unnamed box line is still hers.
	#[test]
	fn the_box_wears_her_lyre_and_not_a_disc() {
		assert_eq!(worn("Lyra", true), Some(Mark::Lyre));
		assert_eq!(
			worn("Lyra", true),
			worn("anything", true),
			"a name is not her face"
		);
		// The very name the old rule drew a plate for:
		assert_eq!(
			worn("Lyra", false),
			Some(Mark::Disc {
				mark: mark_of("Lyra"),
				tint: tint_of(hue_of("Lyra")),
			}),
			"a person of the same name keeps the rule of every person"
		);
		assert_ne!(
			worn("Lyra", true),
			worn("Lyra", false),
			"the box's face is not the disc of her name"
		);
		// Nobody's words are nobody's face — the phone draws its bundled disc —
		// and the box's own line wears her lyre even where the record names her not.
		assert_eq!(worn("", false), None);
		assert_eq!(worn("", true), Some(Mark::Lyre));
	}

	/// **The shade's lightness is the dark block's**, read from the CSS so a
	/// palette move cannot leave [`TINT_L`] on a value the web no longer
	/// draws. `water.css` spells `--paint-l` in the light block, the
	/// `prefers-color-scheme: dark` block and the forced-dark block; a
	/// notification shade is dark whatever the app shows, so [`TINT_L`] must
	/// be the light value's opposite number — every dark spelling.
	#[test]
	fn the_shades_lightness_is_the_csss_dark_value() {
		let values: Vec<&str> = WATER_CSS
			.lines()
			.filter_map(|line| line.trim().strip_prefix("--paint-l:"))
			.map(|value| value.trim().trim_end_matches(';'))
			.collect();
		assert!(values.len() >= 3, "the three blocks spell --paint-l");
		assert_eq!(values[0], "0.55", "the light block");
		for dark in &values[1..] {
			assert_eq!(*dark, TINT_L.to_string(), "a dark block spells TINT_L");
		}
	}

	/// The four glyphs are the web's own numbers, and a hue is a hue.
	#[test]
	fn the_mark_is_one_of_four_and_the_hue_is_on_the_wheel() {
		for name in ["", "milo", "sara", "🌊 Sea shanties", "𐍈 Woden"] {
			assert!(mark_of(name) < 4);
			let h = hue_of(name);
			assert!(h <= 230 || h >= 310, "{name:?} → {h} is in her band");
			let b = box_hue_of(name);
			assert!((BOX_HUES[0]..=BOX_HUES[1]).contains(&b), "{name:?} → {b}");
		}
		// `milo`'s raw hash lands dead centre of her band and is jumped out.
		assert_eq!(hue_of("milo"), 101);
		assert_eq!(box_hue_of("milo"), 261);
	}
}
