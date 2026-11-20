//! **vidni — the device fact** (`docs/vidni.md` §1).
//!
//! Which device is a screen is a **device fact**, never a family fact: it
//! describes this box's hardware, replicates to nobody, and is not the
//! family's business. So the leaf lives beside `device.key` — the one file in
//! the store that is device-wide (`Store::device_key_path`) and therefore the
//! only one readable before a family exists, which is what lets a television
//! on a stranger's wall open as a television instead of a first-run screen.
//!
//! **What is stored is the member's word, not the answer** (`{"pose": "auto"}`,
//! default `auto`). A stored answer could never change when the hardware does,
//! and `auto` must be free to answer again next boot. The answer is
//! [`resolve`]: one pure function, tested with no device in the room.
//!
//! The two halves have one owner each. Kotlin reads the hardware once per boot
//! (`Vidni.kt`: `UiModeManager`'s mode and `FEATURE_TOUCHSCREEN`, the way
//! `Scanner.kt` reads the camera); Rust owns the word on disk and this
//! function. The page decides nothing — `commands::shell_state` hands it the
//! resolved pose and it obeys.

use std::path::Path;

use client::family::store::write_atomic;
use serde::{Deserialize, Serialize};

/// The member's word about this device: what the settings row offers. Stored,
/// because it is the one thing the hardware cannot answer for itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Word {
	/// Let the hardware answer (the default, and a fresh install's word).
	Auto,
	/// Be a screen, whatever the hardware says.
	Screen,
	/// Be a hand — unless there is no touchscreen, where the pose is forced.
	Hand,
}

impl Word {
	pub fn as_str(self) -> &'static str {
		match self {
			Word::Auto => "auto",
			Word::Screen => "screen",
			Word::Hand => "hand",
		}
	}

	/// A word from the page, or `None` — a word this build doesn't know is
	/// refused rather than silently read as `auto`.
	pub fn parse(raw: &str) -> Option<Self> {
		match raw {
			"auto" => Some(Word::Auto),
			"screen" => Some(Word::Screen),
			"hand" => Some(Word::Hand),
			_ => None,
		}
	}
}

/// The hardware half, as Kotlin answers it. `ui_mode` is Android's
/// `Configuration.UI_MODE_TYPE_*`; `touch` is `FEATURE_TOUCHSCREEN`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hardware {
	pub ui_mode: UiMode,
	pub touch: bool,
}

impl Hardware {
	/// **Only Android can answer**, and a desktop's window is driven by a
	/// keyboard and a mouse — a hand, in this file's words. So the answer where
	/// no `UiModeManager` exists is a normal, hand-driven box; inventing a
	/// television there would put the desktop behind a UI nobody chose.
	pub fn desktop() -> Self {
		Self {
			ui_mode: UiMode::Normal,
			touch: true,
		}
	}
}

/// The three shapes this file cares about, from Android's own numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UiMode {
	#[default]
	Normal,
	/// `UI_MODE_TYPE_TELEVISION`.
	Television,
	/// `UI_MODE_TYPE_APPLIANCE` — a tabletop, a Google-Home-shaped box.
	Appliance,
}

impl UiMode {
	/// `Configuration.UI_MODE_TYPE_*`, read from the number Kotlin answers.
	pub fn from_android(value: i32) -> Self {
		match value {
			4 => UiMode::Television,
			5 => UiMode::Appliance,
			_ => UiMode::Normal,
		}
	}
}

/// What the shell draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
	Screen,
	Hand,
}

impl Pose {
	pub fn as_str(self) -> &'static str {
		match self {
			Pose::Screen => "screen",
			Pose::Hand => "hand",
		}
	}
}

/// **The one rule** (`docs/vidni.md` §1's table). A member's word cannot beat
/// the hardware when the hardware says there is no hand: a hand's whole UI is
/// hands — taps, a drawer, a keyboard — so a screen that became one is a member
/// UI nobody in the room can drive, and the one device you cannot walk over to
/// fix.
///
/// | hardware | `auto` answers | the row |
/// |---|---|---|
/// | no touchscreen | screen, always | a sentence, not a switch |
/// | a television | screen | a sentence |
/// | an appliance (tabletop), touch | screen | offered |
/// | every other touch device | hand | offered |
pub fn resolve(word: Word, hardware: Hardware) -> Pose {
	if !hardware.touch {
		// A one-way door: the word cannot open it from this side.
		return Pose::Screen;
	}
	match word {
		Word::Screen => Pose::Screen,
		// *Told* to be a hand, and there is a hand to drive it with.
		Word::Hand => Pose::Hand,
		Word::Auto => match hardware.ui_mode {
			// A screen worth casting to: the room is meant to watch it.
			UiMode::Television | UiMode::Appliance => Pose::Screen,
			// A phone, a tablet, a laptop — the app as you know it.
			UiMode::Normal => Pose::Hand,
		},
	}
}

/// The file's shape: the member's word and nothing else. The resolved pose is
/// deliberately absent — it is [`resolve`]'s answer for *this* boot.
#[derive(Serialize, Deserialize)]
struct Leaf {
	pose: Word,
}

/// The leaf beside `device.key`, under the data dir.
fn path(data: &Path) -> std::path::PathBuf { data.join("device.json") }

/// The word this device was last told to be. A missing, unreadable or torn
/// file is a device that never said: `auto`, which lets the hardware speak.
/// It is *named* when it won't parse, never read as somebody's answer.
pub fn read_word(data: &Path) -> Word {
	let raw = match std::fs::read_to_string(path(data)) {
		Ok(raw) => raw,
		Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
			log::warn!(
				"{} is unreadable ({err}); the pose is auto.",
				path(data).display()
			);
			return Word::Auto;
		},
		Err(_) => return Word::Auto,
	};
	match serde_json::from_str::<Leaf>(&raw) {
		Ok(leaf) => leaf.pose,
		Err(err) => {
			log::warn!(
				"{} won't parse ({err}); the pose is auto.",
				path(data).display()
			);
			Word::Auto
		},
	}
}

/// Keep the member's word, through the house write (`tmp` + rename) so a kill
/// mid-write cannot leave a torn leaf — the same write the deletes and the
/// outbox keep.
pub fn write_word(data: &Path, word: Word) -> Result<(), String> {
	let text =
		serde_json::to_string(&Leaf { pose: word }).map_err(|err| err.to_string())?;
	write_atomic(&path(data), text.as_bytes()).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Every pair the table has: three words × three modes × touch on/off.
	/// One cell per row, so a change to the rule cannot pass by silence.
	#[test]
	fn every_word_meets_every_hardware_the_way_the_table_says() {
		use UiMode::{Appliance, Normal, Television};
		use Word::{Auto, Hand, Screen};
		let cases = [
			// no touchscreen: screen, always — the word cannot open the door
			(Word::Auto, UiMode::Normal, false, Pose::Screen),
			(Word::Screen, UiMode::Normal, false, Pose::Screen),
			(Word::Hand, UiMode::Normal, false, Pose::Screen),
			(Word::Auto, UiMode::Television, false, Pose::Screen),
			(Word::Screen, UiMode::Television, false, Pose::Screen),
			(Word::Hand, UiMode::Television, false, Pose::Screen),
			(Word::Auto, UiMode::Appliance, false, Pose::Screen),
			(Word::Screen, UiMode::Appliance, false, Pose::Screen),
			(Word::Hand, UiMode::Appliance, false, Pose::Screen),
			// a touchscreen: the word is the member's
			(Word::Auto, UiMode::Normal, true, Pose::Hand),
			(Word::Screen, UiMode::Normal, true, Pose::Screen),
			(Word::Hand, UiMode::Normal, true, Pose::Hand),
			(Word::Auto, UiMode::Television, true, Pose::Screen),
			(Word::Screen, UiMode::Television, true, Pose::Screen),
			(Word::Hand, UiMode::Television, true, Pose::Hand),
			(Word::Auto, UiMode::Appliance, true, Pose::Screen),
			(Word::Screen, UiMode::Appliance, true, Pose::Screen),
			(Word::Hand, UiMode::Appliance, true, Pose::Hand),
		];
		for (word, mode, touch, want) in cases {
			assert_eq!(
				resolve(word, Hardware {
					ui_mode: mode,
					touch
				}),
				want,
				"{word:?} on {mode:?} with touch {touch}"
			);
		}
	}

	#[test]
	fn the_desktop_is_a_hand_until_android_says_otherwise() {
		assert_eq!(resolve(Word::Auto, Hardware::desktop()), Pose::Hand);
	}

	#[test]
	fn android_answers_its_own_numbers() {
		assert_eq!(UiMode::from_android(4), UiMode::Television);
		assert_eq!(UiMode::from_android(5), UiMode::Appliance);
		assert_eq!(UiMode::from_android(1), UiMode::Normal);
	}

	#[test]
	fn a_missing_or_torn_leaf_is_auto_and_a_written_word_comes_back() {
		let dir = std::env::temp_dir().join(format!("talebox-vidni-{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let _ = std::fs::remove_file(path(&dir));
		assert_eq!(read_word(&dir), Word::Auto);
		write_word(&dir, Word::Screen).unwrap();
		assert_eq!(read_word(&dir), Word::Screen);
		std::fs::write(path(&dir), "{ not json").unwrap();
		assert_eq!(read_word(&dir), Word::Auto);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn a_word_is_spelled_and_parsed_once() {
		for word in [Word::Auto, Word::Screen, Word::Hand] {
			assert_eq!(Word::parse(word.as_str()), Some(word));
		}
		assert_eq!(Word::parse("tv"), None);
	}
}
