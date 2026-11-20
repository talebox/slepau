//! **The cue** — one row per screen, and the last word about what it shows
//! (`docs/vidni.md` §2, §5.7).
//!
//! A hand says "play this over there"; the screen reads its own row and
//! obeys. The row is **family state on the one service every hand and every
//! screen already holds a socket to**, so it lives here rather than in a
//! push payload: `common::push` carries nothing (`common/src/push.rs`'s
//! header), and a wake resolves to a *user's* endpoints, never a device's.
//!
//! Three rules, and no fourth:
//!
//! - **The verb is a closed word**: `play | pause | skip | stop | here |
//!   refused`. A row that names anything else is not a cue and is refused by
//!   [`Cue::parse`] — the closedness is the point, not a spelling test.
//! - **Later wins**, by `(at, from)`: no queue and no merge, because a cue is
//!   a hand's act and not a value to reconcile. `from` is the *device* that
//!   wrote it, so a second hand is told apart from the first and the row is
//!   the one place "who has the screen" is written down.
//! - **`here` is the screen saying it is up**, and carries what it is
//!   showing. It is what makes a screen pickable ([`Cues::up`]): a hand can
//!   only cast to a device that said so recently.
//!
//! **The row is no record.** It never enters the graph, the journal or a
//! history: it is the live word about a room, and a box that restarted has
//! nothing worth replaying (a screen re-announces `here` on boot and a hand
//! re-casts). [`DB::cue_apply`] touches one map and nothing else.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::DB;

/// The closed verb list (`docs/vidni.md` §2). `play` names a record, `pause`
/// and `skip` are the two things a hand may do to what plays, `stop` is "take
/// it back", `here` is the screen itself and `refused` its answer to a row it
/// cannot obey.
pub const VERBS: [&str; 6] = ["play", "pause", "skip", "stop", "here", "refused"];

/// **How long a `here` is fresh**, ms. A screen heartbeats its `here` every
/// [`HEARTBEAT_MS`]; three missed beats is a screen that went away, and a
/// picker that still offered it would be offering a black rectangle.
pub const HERE_FRESH_MS: u64 = 45_000;

/// How often a screen says `here` (`web/common/stores/screens.js`). The one
/// number both sides share: the freshness window above is three of these.
pub const HEARTBEAT_MS: u64 = 15_000;

/// **One screen's row**, exactly as it rides the wire (`docs/vidni.md` §2):
/// `{verb, record?, kind?, at, from}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cue {
	/// One of [`VERBS`].
	pub verb: String,
	/// The record a `play` names — a kurji media id or a chunk note id.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub record: Option<String>,
	/// The kind the sender *believed* it was (`media.js::kind_of`'s word, or
	/// `note`). **A hint, never the truth** (`docs/vidni.md` §4): the screen
	/// draws by the record's fetched probe and a hint that disagrees draws
	/// nothing.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub kind: Option<String>,
	/// The author's own clock, ms since the epoch — when the words were said.
	/// LWW compares this, and it is the only clock a row carries.
	pub at: u64,
	/// The device that wrote it (the hand's id, or the screen's own for
	/// `here`/`refused`). A cue is family state, and this is who holds the
	/// pen — the hand a second hand supersedes, and the screen's answer.
	pub from: String,
}

impl Cue {
	/// The row a `value` claims to be — **refused in a sentence** when it is
	/// not one. The verb is the only closed part: `record`/`kind` are a
	/// sender's words and the screen gates them against the bytes.
	pub fn parse(raw: &str) -> Result<Self, String> {
		let cue: Cue = serde_json::from_str(raw)
			.map_err(|err| format!("A cue is {{verb, record?, kind?, at, from}}: {err}"))?;
		if !VERBS.contains(&cue.verb.as_str()) {
			return Err(format!(
				"'{}' is not a cue's verb; the screen answers {}",
				cue.verb,
				VERBS.join(" | ")
			));
		}
		if cue.from.is_empty() {
			return Err("A cue names the device that wrote it ('from').".into());
		}
		if cue.at == 0 {
			return Err("A cue carries the author's clock ('at'), and it is not zero.".into());
		}
		Ok(cue)
	}

	/// Is this row later than `held`? **Later wins, by `(at, from)`** — the
	/// device id breaks an equal second, so two hands writing in one
	/// millisecond still fold to the one that sorts later rather than to
	/// whichever message arrived last.
	pub fn later_than(&self, held: &Cue) -> bool { (self.at, &self.from) > (held.at, &held.from) }

	/// A `here` for a screen that is up and showing `record` — the row a
	/// screen writes on boot, on a change, and on its heartbeat.
	pub fn here(device: &str, at: u64, record: Option<&str>, kind: Option<&str>) -> Self {
		Self {
			verb: "here".into(),
			record: record.map(str::to_owned),
			kind: kind.map(str::to_owned),
			at,
			from: device.into(),
		}
	}

	/// The row as a JSON value, for the reply a write gets back.
	pub fn to_json(&self) -> Value { serde_json::to_value(self).unwrap_or(Value::Null) }
}

impl DB {
	/// **One screen's row** — what the screen reads on every ping, and what a
	/// hand's picker shows about a device it just cast to.
	pub fn cue(&self, device: &str) -> Option<&Cue> { self.cues.get(device) }

	/// **Fold a hand's write into the box's row for `device`**, answering
	/// whether it was the later word ([`Cue::later_than`]). A losing write is
	/// not a refusal: the loser is handed the row that won.
	///
	/// The row is *not* committed anywhere — no graph, no op ring, no spine
	/// (module doc): it is the live word about a room, and `db::write`'s own
	/// guard is all the durability it needs.
	pub fn cue_apply(&mut self, device: &str, cue: Cue) -> bool { self.cues.apply(device, cue) }

	/// The screens that are up at `now`, newest first — the picker's list.
	pub fn screens_up(&self, now: u64) -> Vec<(&str, &Cue)> { self.cues.up(now) }
}

/// Every screen's row the box holds — one map, and the last word per device.
#[derive(Default)]
pub struct Cues(BTreeMap<String, Cue>);

impl Cues {
	/// The row this device last wrote.
	pub fn get(&self, device: &str) -> Option<&Cue> { self.0.get(device) }

	/// **Fold a write in**: keep it when it is later than what stood, and
	/// answer whether it was kept. A losing write is not an error — the
	/// sender is handed the row that won instead.
	pub fn apply(&mut self, device: &str, cue: Cue) -> bool {
		match self.0.get(device) {
			Some(held) if !cue.later_than(held) => false,
			_ => {
				self.0.insert(device.to_owned(), cue);
				true
			},
		}
	}

	/// **The screens that are up, right now**: rows whose last word is `here`
	/// and whose clock is fresh ([`HERE_FRESH_MS`]), newest first. This is the
	/// picker's whole directory — there is no other device list on the box
	/// (`docs/vidni.md` §2, §7.3).
	pub fn up(&self, now: u64) -> Vec<(&str, &Cue)> {
		let mut rows: Vec<(&str, &Cue)> = self
			.0
			.iter()
			.filter(|(_, cue)| {
				cue.verb == "here" && now.saturating_sub(cue.at) <= HERE_FRESH_MS
			})
			.map(|(device, cue)| (device.as_str(), cue))
			.collect();
		rows.sort_by(|(_, a), (_, b)| b.at.cmp(&a.at));
		rows
	}

	/// Every row the box holds, for the "is this a record?" test — a cue must
	/// never leak into a listing.
	#[cfg(test)]
	pub fn len(&self) -> usize { self.0.len() }
}

#[cfg(test)]
mod tests {
	use super::*;

	fn cue(verb: &str, at: u64, from: &str) -> Cue {
		Cue {
			verb: verb.into(),
			record: Some("babab_dabab".into()),
			kind: Some("audio".into()),
			at,
			from: from.into(),
		}
	}

	#[test]
	fn the_verb_is_a_closed_word() {
		assert_eq!(Cue::parse(&cue("play", 1, "a").to_json().to_string()).unwrap().verb, "play");
		for bad in ["", "PLAY", "cast", "seek"] {
			let raw = cue(bad, 1, "a").to_json().to_string();
			assert!(Cue::parse(&raw).is_err(), "'{bad}' is no cue's verb");
		}
		assert!(Cue::parse(r#"{"verb":"play","at":1}"#).is_err(), "no from, no author");
		assert!(Cue::parse(r#"{"verb":"play","from":"a"}"#).is_err(), "no clock, no order");
	}

	#[test]
	fn later_wins_by_clock_then_by_device() {
		let mut cues = Cues::default();
		assert!(cues.apply("tv", cue("play", 100, "phone")));
		assert!(!cues.apply("tv", cue("pause", 99, "tablet")), "an earlier clock loses");
		assert_eq!(cues.get("tv").unwrap().verb, "play");
		assert!(cues.apply("tv", cue("pause", 100, "tablet")), "the same second: the later id wins");
		assert_eq!(cues.get("tv").unwrap().verb, "pause");
		assert!(!cues.apply("tv", cue("play", 100, "phone")), "…and the earlier id loses it again");
	}

	#[test]
	fn only_a_fresh_here_is_a_screen_that_is_up() {
		let mut cues = Cues::default();
		cues.apply("tv", Cue::here("tv", 1_000, Some("babab_dabab"), Some("audio")));
		cues.apply("phone", cue("play", 2_000, "phone"));
		let now = 1_000 + HERE_FRESH_MS;
		assert_eq!(cues.up(now).len(), 1, "a play row is a hand's act, not a screen saying it is up");
		assert_eq!(cues.up(now)[0].0, "tv");
		assert!(cues.up(now + 1).is_empty(), "past the window the screen is not offered");
	}
}
