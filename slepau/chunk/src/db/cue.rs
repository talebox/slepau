//! **The screen's two rows** — `stage/{device}` and `cue/{device}`
//! (`docs/vidni.md` §7.1), each with **one writer**.
//!
//! Before the redesign the screen's `here` heartbeat and a hand's intent were
//! the *same* last-writer-wins row, so every fifteen seconds the screen
//! overwrote "play X" with its own "here" and the row stopped saying what was
//! playing. Two rows, one law each:
//!
//! - **`stage/{device}` — the screen's echo.** `{at, name?, home, session?,
//!   index, position, duration, playing, present?, error?}`. Written **only by
//!   the screen**, every ~[`STAGE_BEAT_MS`] while something plays and every
//!   ~[`IDLE_BEAT_MS`] when it is idle (the old `here`, now a row of its own).
//!   Newest wins — one writer needs no tie-break. **It is what makes a screen
//!   pickable**: the picker is the fresh `stage` rows ([`Cues::up`]), judged by
//!   [`STAGE_FRESH_MS`].
//! - **`cue/{device}` — a hand's intent.** `{at, from, verb, ...}`. Written
//!   **only by a hand**, and **later wins by `(at, from)`** — no queue, no
//!   merge, because it is an act and not a value to reconcile. `from` is the
//!   device that wrote it, so a second hand is told apart from the first.
//!
//! **Neither row is a record.** They never enter the graph, the journal or a
//! backup, and nothing replicates them: they are the live word about a room,
//! and a box that restarted owes nobody a replay (a screen re-echoes on boot
//! and a hand re-casts). `DBData` — the shape a backup and a pool snapshot
//! carry — deliberately has no field for either, and [`DB::cue_apply`]/
//! [`DB::stage_set`] touch one map and nothing else.
//!
//! **What is built**: `at`, `session`, `index`, `position`, `duration`,
//! `playing` and — C's two channels (§7.3) — `present` on the stage; `at`,
//! `from`, `verb`, `record`, `kind`, B's `session`/`index`/`position`/`name`,
//! C's `present` target and §7.10's `pose` word on the cue. Still **declared**
//! and not obeyed: the stage's `name` and `error`, and the cue's `home` (D–E) —
//! it rides the wire so the shape is stable and the run is a parse away
//! (`docs/vidni.md` §7.7).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::DB;

/// The closed verb list as slices A–C and §7.10 obey it: **B's** `load` (a
/// session), `seek` (a position) and `name` (a hand naming the screen, §7.4),
/// the built acts (`play`, `pause`, `skip`, `stop`), **C's** `present` and
/// `dismiss` (a record up over the bed, and its end, §7.3), **§7.10's** `pose`
/// (a hand asking a device to become a pose word — the device writes its own
/// word when it hears it), and the screen's one answer in a hand's row
/// (`refused`). `here` is gone — it is the stage row now (§7.1) — and **D's**
/// `pin` and `release` are still to come; a row that names one today is refused,
/// which is the closedness the verb list is for.
pub const VERBS: [&str; 11] = [
	"load", "play", "pause", "skip", "stop", "seek", "present", "dismiss", "name", "refused", "pose",
];

/// **The three pose words** a `pose` cue may carry (`docs/vidni.md` §1, §7.10):
/// the member's word for this device, and nothing else. The resolution table is
/// Rust's own (`core::vidni`); this is only the wire's closed vocabulary.
pub const POSE_WORDS: [&str; 3] = ["auto", "screen", "hand"];

/// **The most items a session may carry** (`docs/vidni.md` §7.2): a session's
/// items are display fields as well as ids, so the row has to stay small enough
/// to draw a bar without re-resolving a catalogue — and small enough that one
/// cue cannot be a bulk carrier.
pub const SESSION_ITEMS_MAX: usize = 100;

/// **How long a `stage` row is fresh**, ms. A playing screen echoes every
/// [`STAGE_BEAT_MS`]; three idle beats ([`IDLE_BEAT_MS`]) are a screen that
/// went away, and a picker that still offered it would be offering a black
/// rectangle. The window is the old cue's (§7.1 keeps it).
pub const STAGE_FRESH_MS: u64 = 45_000;

/// How often a **playing** screen echoes its stage, ms — the two-second clock a
/// hand's strip reads (`web/common/stores/screens.js`). The one number both
/// sides share.
pub const STAGE_BEAT_MS: u64 = 2_000;

/// How often an **idle** screen echoes, ms — the old `here`'s heartbeat, now
/// the stage row's slow beat.
pub const IDLE_BEAT_MS: u64 = 15_000;

/// **What is up over the bed** (`docs/vidni.md` §7.3): the presentation's
/// record, the kind the screen drew it as, when it went up, and — for an
/// image's 8 s hold — when it ends by itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Present {
	pub record: String,
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub kind: String,
	pub at: u64,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub until: Option<u64>,
}

/// **One screen's echo**, exactly as it rides the wire (`docs/vidni.md` §7.1):
/// `{at, name?, home, session?, index, position, duration, playing, present?,
/// error?}`. `position`/`duration` are seconds, the element's real clock.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stage {
	/// The screen's own clock, ms since the epoch — what freshness is judged by.
	pub at: u64,
	/// The name a hand gave it (§7.4). **Declared**; no hand sets one until D.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub name: Option<String>,
	/// The gear, or a pin (§7.5). **Declared**; slice A's screens are all gear.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub home: Option<Value>,
	/// The **session id** the screen is playing (§7.2) — the cue's session
	/// carries the items; the echo carries which session and which item. `None`
	/// for a screen on a single record.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub session: Option<String>,
	/// Which item of the session — the index a hand reads and corrects around.
	#[serde(default)]
	pub index: u64,
	/// The element's real clock, seconds.
	#[serde(default)]
	pub position: f64,
	/// The item's length, seconds. `0` when nothing is loaded.
	#[serde(default)]
	pub duration: f64,
	/// `playing`, not "a record is named": a paused screen says so.
	#[serde(default)]
	pub playing: bool,
	/// **What is up over the bed** (§7.3) — the presentation channel, drawn over
	/// or instead of the bed. `None` is nothing up, and a cleared presentation is
	/// that absence on the wire.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub present: Option<Present>,
	/// A refusal name, never a stack (§7.6). **Declared**; errors are E.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub error: Option<String>,
}

impl Stage {
	/// The row a `value` claims to be — **refused in a sentence** when it is
	/// not one. A position or a duration that is not a finite, non-negative
	/// number is refused: a strip that drew `NaN:NaN` would be worse than a
	/// screen that said nothing.
	pub fn parse(raw: &str) -> Result<Self, String> {
		let stage: Stage = serde_json::from_str(raw).map_err(|err| {
			format!("A stage is {{at, home?, session?, index, position, duration, playing, present?}}: {err}")
		})?;
		if stage.at == 0 {
			return Err("A stage carries the screen's clock ('at'), and it is not zero.".into());
		}
		if !stage.position.is_finite() || stage.position < 0.0 {
			return Err(format!("A stage's position is seconds, and this one is {}", stage.position));
		}
		if !stage.duration.is_finite() || stage.duration < 0.0 {
			return Err(format!("A stage's duration is seconds, and this one is {}", stage.duration));
		}
		// **The presentation channel is a little row of its own** (§7.3): a target
		// to draw, its own clock, and — for an image's hold — an end.
		if let Some(present) = &stage.present {
			if present.record.trim().is_empty() {
				return Err(
					"A presentation is {record, kind?, at, until?}, and this one names no record.".into()
				);
			}
			if present.at == 0 {
				return Err("A presentation's own clock ('at') is not zero.".into());
			}
			if let Some(until) = present.until {
				if until < present.at {
					return Err(format!(
						"A presentation that ends before it began: at {}, until {until}.",
						present.at
					));
				}
			}
		}
		Ok(stage)
	}

	/// The row as a JSON value, for the reply a write gets back.
	pub fn to_json(&self) -> Value { serde_json::to_value(self).unwrap_or(Value::Null) }
}

/// **One item of a session** (`docs/vidni.md` §7.2): a record id and the display
/// fields a screen's bar draws from, so no device re-resolves a catalogue to
/// say a track's name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
	/// The record (a kurji media id, or a chunk note id).
	pub id: String,
	/// The name the bar draws.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub title: String,
	/// Who made it, for the bar's quiet second line.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub artist: String,
	/// The kind the sender knew the item to be (`audio` | `note` | `raster` |
	/// `raw` | `vector` | `video`, §7.3): **a hint, never the truth** (§4) —
	/// the screen draws by the record's own probe and a hint that disagrees
	/// draws nothing. Empty when the hand did not know one.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub kind: String,
	/// Seconds, when the sender knew — never a guess.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub duration: Option<f64>,
}

/// **A session** (`docs/vidni.md` §7.2): one album, playlist or reel, its items
/// in order, and where in it the screen stands. The hand owns *what* and the
/// screen owns *where*; this is the *what*.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
	/// The session's own name — what the screen echoes and a hand compares.
	pub id: String,
	/// `album | playlist | reel`.
	#[serde(default)]
	pub kind: String,
	/// The shelf's key (an album's `(artist, album)` pair, a playlist's
	/// `playlist:<id>`), so a hand can mark the card that is on.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub key: String,
	/// The album's or list's name.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub title: String,
	/// The items, in play order — display fields included, at most
	/// [`SESSION_ITEMS_MAX`].
	#[serde(default)]
	pub items: Vec<Item>,
	/// Which item the session stands on.
	#[serde(default)]
	pub index: u64,
}

impl Session {
	/// **A session must be playable and bounded** — refused in a sentence when it
	/// is not. An index outside its own items is a session that is nowhere; a
	/// session over [`SESSION_ITEMS_MAX`] is a bulk carrier, not a bar.
	pub fn validate(&self) -> Result<(), String> {
		if self.id.trim().is_empty() {
			return Err("A session carries its own id ('id').".into());
		}
		if !matches!(self.kind.as_str(), "album" | "playlist" | "reel") {
			return Err(format!(
				"A session's kind is album | playlist | reel, not '{}'.",
				self.kind
			));
		}
		if self.items.is_empty() {
			return Err("A session carries at least one item; this one has none.".into());
		}
		if self.items.len() > SESSION_ITEMS_MAX {
			return Err(format!(
				"A session carries at most {SESSION_ITEMS_MAX} items; this one has {}.",
				self.items.len()
			));
		}
		if self.index as usize >= self.items.len() {
			return Err(format!(
				"A session's index is one of its items; index {} of {} is nowhere.",
				self.index,
				self.items.len()
			));
		}
		for item in &self.items {
			if item.id.trim().is_empty() {
				return Err("Every session item names a record ('id').".into());
			}
			if let Some(d) = item.duration {
				if !d.is_finite() || d < 0.0 {
					return Err(format!("An item's duration is seconds, and this one is {d}."));
				}
			}
		}
		Ok(())
	}
}

/// **One hand's intent**, exactly as it rides the wire (`docs/vidni.md` §2,
/// §7.1): `{at, from, verb, record?, kind?, session?, index?, position?,
/// present?, name?, home?}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
	/// The device that wrote it (the hand's id, or the screen's own for a
	/// `refused`). A cue is family state, and this is who holds the pen — the
	/// hand a second hand supersedes, and the screen's answer.
	pub from: String,
	/// The session a `load` names (§7.2): its items and where it stands. **B's**
	/// — a later `load` replaces it whole, never merging items.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub session: Option<Session>,
	/// Which item of it. **Declared**; B sends it.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub index: Option<u64>,
	/// A requested position, seconds (`seek`, §7.2 — the hand's one drift
	/// correction). **B's.**
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub position: Option<f64>,
	/// **The presentation's target** (§7.3) — the record a `present` puts up, or
	/// the id a `dismiss` believes is up (and may leave off, to dismiss whatever
	/// is). A *string*, because **the hand names which**; the screen says *what
	/// and until when* in its stage row's [`Present`].
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub present: Option<String>,
	/// A name a hand gives the screen (`name`, §7.4's first half — **B** carries
	/// it; the screen copies it onto its own `stage` row).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub name: Option<String>,
	/// The home a `pin`/`release` sets (§7.5). **Declared**; D sends it.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub home: Option<Value>,
	/// **§7.10's word the device should become** (`auto` | `screen` | `hand`): a
	/// hand only asks, and the named device writes its own pose word when it
	/// hears it. A row that names anything else is refused — the vocabulary is
	/// [`POSE_WORDS`].
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub pose: Option<String>,
}

impl Cue {
	/// The row a `value` claims to be — **refused in a sentence** when it is
	/// not one. The verb is the only closed part: `record`/`kind` are a
	/// sender's words and the screen gates them against the bytes.
	pub fn parse(raw: &str) -> Result<Self, String> {
		let cue: Cue = serde_json::from_str(raw).map_err(|err| {
			format!("A cue is {{at, from, verb, record?, kind?, …}}: {err}")
		})?;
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
		// **The verb decides what the row must carry** (§7.2, §7.4): a `load`
		// without a session is a screen asked to play nothing, a `seek` without a
		// position is nowhere, and a `name` with no name is no name at all.
		match cue.verb.as_str() {
			"load" => match &cue.session {
				Some(session) => session.validate()?,
				None => return Err("A load carries a session {id, kind, key, title, items, index}.".into()),
			},
			"seek" => match cue.position {
				Some(p) if p.is_finite() && p >= 0.0 => {},
				Some(p) => return Err(format!("A seek's position is seconds, and this one is {p}.")),
				None => return Err("A seek carries the position it seeks to ('position', seconds).".into()),
			},
			"name" => {
				if cue.name.as_deref().unwrap_or("").trim().is_empty() {
					return Err("A name carries the name a hand gives the screen.".into());
				}
			}
			// **§7.10's way out** — a `pose` carries the word the device should
			// become, and the three pose words are the whole vocabulary. The
			// device writes its own word when it hears it; a hand only asks.
			"pose" => match cue.pose.as_deref() {
				Some(word) if POSE_WORDS.contains(&word) => {},
				Some(word) => {
					return Err(format!(
						"'{}' is not a pose; a pose is one of {}",
						word,
						POSE_WORDS.join(" | ")
					));
				},
				None => {
					return Err(format!(
						"A pose carries the word it should become ({}).",
						POSE_WORDS.join(" | ")
					))
				},
			},
			// **C's two channels** (§7.3): a `present` names *which* record goes up,
			// so a blank target shows nothing; a `dismiss` needs no target at all —
			// absent means "whatever is up" — and an id it does carry is only the id
			// the hand believed was up.
			"present" => {
				if cue.present.as_deref().unwrap_or("").trim().is_empty() {
					return Err("A present names the record it shows ('present').".into());
				}
			}
			_ => {}
		}
		if let Some(session) = &cue.session {
			session.validate()?;
		}
		Ok(cue)
	}

	/// Is this row later than `held`? **Later wins, by `(at, from)`** — the
	/// device id breaks an equal second, so two hands writing in one
	/// millisecond still fold to the one that sorts later rather than to
	/// whichever message arrived last.
	pub fn later_than(&self, held: &Cue) -> bool { (self.at, &self.from) > (held.at, &held.from) }

	/// The row as a JSON value, for the reply a write gets back.
	pub fn to_json(&self) -> Value { serde_json::to_value(self).unwrap_or(Value::Null) }
}

impl DB {
	/// **One screen's echo** — what a hand's strip reads, and what the picker
	/// lists.
	pub fn stage(&self, device: &str) -> Option<&Stage> { self.cues.stage(device) }

	/// **Fold the screen's echo in**: the newest `at` wins, and the answer is
	/// whether it was kept. The screen is the row's only writer, so there is no
	/// author to break a tie with.
	pub fn stage_set(&mut self, device: &str, stage: Stage) -> bool {
		self.cues.stage_set(device, stage)
	}

	/// **One screen's cue** — what the screen reads on every ping.
	pub fn cue(&self, device: &str) -> Option<&Cue> { self.cues.get(device) }

	/// **Fold a hand's write into the box's cue for `device`**, answering
	/// whether it was the later word ([`Cue::later_than`]). A losing write is
	/// not a refusal: the loser is handed the row that won.
	///
	/// Neither row is committed anywhere — no graph, no op ring, no spine
	/// (module doc): they are the live word about a room, and `db::write`'s own
	/// guard is all the durability they need.
	pub fn cue_apply(&mut self, device: &str, cue: Cue) -> bool { self.cues.apply(device, cue) }

	/// The screens that are up at `now`, newest first — the picker's list.
	pub fn screens_up(&self, now: u64) -> Vec<(&str, &Stage)> { self.cues.up(now) }

	/// How many rows of each kind the box holds, for the "is this a record?"
	/// tests — neither row may leak into a listing.
	#[cfg(test)]
	pub fn counts(&self) -> (usize, usize) { self.cues.counts() }
}

/// Every screen's two rows the box holds: one map each, and the last word per
/// device in each. **Two maps and not one pair of structs** is the whole fix
/// (`docs/vidni.md` §7.1): a write to either can only ever reach its own map.
#[derive(Default)]
pub struct Cues {
	stages: BTreeMap<String, Stage>,
	cues: BTreeMap<String, Cue>,
}

impl Cues {
	/// The echo this device last wrote.
	pub fn stage(&self, device: &str) -> Option<&Stage> { self.stages.get(device) }

	/// **Fold the screen's echo in**: keep it when it is not older than what
	/// stood. Only the screen writes this map, so an equal clock is a retry of
	/// the same writer and may stand.
	pub fn stage_set(&mut self, device: &str, stage: Stage) -> bool {
		match self.stages.get(device) {
			Some(held) if stage.at < held.at => false,
			_ => {
				self.stages.insert(device.to_owned(), stage);
				true
			},
		}
	}

	/// The cue this device last wrote.
	pub fn get(&self, device: &str) -> Option<&Cue> { self.cues.get(device) }

	/// **Fold a hand's write in**: keep it when it is later than what stood, and
	/// answer whether it was kept. A losing write is not an error — the sender
	/// is handed the row that won instead.
	pub fn apply(&mut self, device: &str, cue: Cue) -> bool {
		match self.cues.get(device) {
			Some(held) if !cue.later_than(held) => false,
			_ => {
				self.cues.insert(device.to_owned(), cue);
				true
			},
		}
	}

	/// **The screens that are up, right now**: `stage` rows whose clock is
	/// fresh ([`STAGE_FRESH_MS`]), newest first. This is the picker's whole
	/// directory — there is no other device list on the box, and a `cue` row is
	/// a hand's act, never a screen saying it is up (`docs/vidni.md` §7.1,
	/// §7.4).
	pub fn up(&self, now: u64) -> Vec<(&str, &Stage)> {
		let mut rows: Vec<(&str, &Stage)> = self
			.stages
			.iter()
			.filter(|(_, stage)| now.saturating_sub(stage.at) <= STAGE_FRESH_MS)
			.map(|(device, stage)| (device.as_str(), stage))
			.collect();
		rows.sort_by(|(_, a), (_, b)| b.at.cmp(&a.at));
		rows
	}

	/// How many rows of each kind the box holds, for the "is this a record?"
	/// tests — neither row may leak into a listing.
	#[cfg(test)]
	pub fn counts(&self) -> (usize, usize) { (self.stages.len(), self.cues.len()) }
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	fn cue(verb: &str, at: u64, from: &str) -> Cue {
		Cue {
			verb: verb.into(),
			record: Some("babab_dabab".into()),
			kind: Some("audio".into()),
			at,
			from: from.into(),
			session: None,
			index: None,
			position: None,
			present: None,
			name: None,
			home: None,
			pose: None,
		}
	}

	fn stage(at: u64, position: f64, playing: bool) -> Stage {
		Stage {
			at,
			position,
			duration: 242.0,
			playing,
			..Stage::default()
		}
	}

	fn item(id: &str, title: &str) -> Item {
		Item {
			id: id.into(),
			title: title.into(),
			artist: "Mira Vane".into(),
			kind: String::new(),
			duration: Some(30.0),
		}
	}

	fn session(id: &str, items: Vec<Item>, index: u64) -> Session {
		Session {
			id: id.into(),
			kind: "album".into(),
			key: "[\"Mira Vane\",\"Night Ferry\"]".into(),
			title: "Night Ferry".into(),
			items,
			index,
		}
	}

	fn load(at: u64, from: &str, s: Session) -> Cue {
		let mut row = cue("load", at, from);
		row.session = Some(s);
		row
	}

	/// A hand putting `target` up over the bed — C's `present` (§7.3).
	fn showing(at: u64, from: &str, target: &str, kind: &str) -> Cue {
		let mut row = cue("present", at, from);
		row.present = Some(target.into());
		row.kind = Some(kind.into());
		row
	}

	/// **B's verbs are the wire's, and each carries what it needs** (§7.2): a
	/// `load` a session, a `seek` a position, a `name` a name — and a row missing
	/// its own payload is refused rather than obeyed as something else.
	#[test]
	fn the_session_verbs_carry_their_own_payload() {
		let two = session("album:k", vec![item("babab_dabad", "First"), item("babab_dabab", "Second")], 1);

		let loaded = Cue::parse(&load(5, "phone", two.clone()).to_json().to_string()).unwrap();
		assert_eq!(loaded.verb, "load");
		assert_eq!(loaded.session.as_ref().unwrap(), &two, "the session round-trips intact");

		let mut seek = cue("seek", 6, "phone");
		seek.position = Some(61.5);
		assert_eq!(Cue::parse(&seek.to_json().to_string()).unwrap().position, Some(61.5));
		let mut nowhere = cue("seek", 6, "phone");
		nowhere.position = None;
		assert!(Cue::parse(&nowhere.to_json().to_string()).is_err(), "a seek with no position");
		let mut behind = cue("seek", 6, "phone");
		behind.position = Some(-1.0);
		assert!(Cue::parse(&behind.to_json().to_string()).is_err(), "a negative seek");

		let mut named = cue("name", 7, "phone");
		named.name = Some("Kitchen".into());
		assert_eq!(Cue::parse(&named.to_json().to_string()).unwrap().name.as_deref(), Some("Kitchen"));
		let mut blank = cue("name", 7, "phone");
		blank.name = Some("  ".into());
		assert!(Cue::parse(&blank.to_json().to_string()).is_err(), "a name with no name");
		assert!(Cue::parse(&cue("name", 7, "phone").to_json().to_string()).is_err());

		// a `load` with no session is a screen asked to play nothing
		assert!(Cue::parse(&cue("load", 5, "phone").to_json().to_string()).is_err());
	}

	/// **A session is one album, bounded and standing on one of its own items**
	/// (§7.2): the wire is a bar's fields, not a bulk carrier.
	#[test]
	fn a_session_is_bounded_and_stands_on_an_item() {
		fn refused(s: Session) -> String {
			let raw = load(5, "phone", s).to_json().to_string();
			Cue::parse(&raw).err().expect("a bad session is refused")
		}

		let one = item("babab_dabad", "First");
		assert!(refused(session("s", vec![], 0)).contains("at least one item"));
		assert!(refused(session("s", vec![one.clone()], 1)).contains("nowhere"));
		assert!(refused(session("", vec![one.clone()], 0)).contains("own id"));
		assert!(refused(session("s", vec![Item { id: "".into(), ..one.clone() }], 0)).contains("names a record"));
		let mut odd = session("s", vec![one.clone()], 0);
		odd.kind = "station".into();
		assert!(refused(odd).contains("album | playlist | reel"));
		let mut long = session("s", vec![one.clone()], 0);
		long.items = (0..=SESSION_ITEMS_MAX).map(|i| item(&format!("babab_{i}"), "x")).collect();
		assert!(refused(long).contains("at most"));
		// exactly the bound is a session
		let mut edge = session("s", vec![one.clone()], 0);
		edge.items = (0..SESSION_ITEMS_MAX).map(|i| item(&format!("babab_{i}"), "x")).collect();
		assert!(Cue::parse(&load(5, "phone", edge).to_json().to_string()).is_ok());
		// a bad item duration is a strip that cannot draw a clock
		let mut bad = session("s", vec![one], 0);
		bad.items[0].duration = Some(-2.0);
		assert!(refused(bad).contains("duration"));
	}

	/// **A reel's items carry their kind** (`docs/vidni.md` §7.3): a session whose
	/// items are pictures and notes as well as tracks says so per item — a hint,
	/// never the truth (§4) — and an item a hand knew no kind for travels with
	/// none. The word is not validated, and the bound is unchanged.
	#[test]
	fn a_reel_carries_each_items_kind() {
		let mut reel = session(
			"reel:ferry",
			vec![
				Item { kind: "raster".into(), ..item("babab_dabab", "Windward") },
				item("babab_dabad", "Slack Tide"),
			],
			0,
		);
		reel.kind = "reel".into();
		reel.key = "reel:ferry".into();
		reel.title = "The ferry".into();

		let said = Cue::parse(&load(5, "phone", reel.clone()).to_json().to_string()).unwrap();
		let held = said.session.as_ref().unwrap();
		assert_eq!(held, &reel, "the whole reel round-trips, kinds and all");
		assert_eq!(held.kind, "reel");
		assert_eq!(held.items[0].kind, "raster", "a picture says what it is, per item");
		assert_eq!(held.items[1].kind, "", "a track the hand left unsaid carries no kind");

		let wire = said.to_json();
		assert_eq!(wire["session"]["items"][0]["kind"], json!("raster"));
		assert!(
			wire["session"]["items"][1].get("kind").is_none(),
			"an unknown kind is the field's absence, not an empty word: {}",
			wire["session"]["items"][1]
		);
	}

	/// **A later cue replaces the session whole** (§7.2): no merging of items,
	/// no union of two albums — the hand asked for one and the screen holds one.
	#[test]
	fn a_later_load_replaces_the_session_whole() {
		let mut cues = Cues::default();
		let first = session(
			"album:one",
			vec![item("babab_dabad", "First"), item("babab_dabab", "Second")],
			0,
		);
		assert!(cues.apply("tv", load(100, "phone", first)));
		assert_eq!(cues.get("tv").unwrap().session.as_ref().unwrap().items.len(), 2);

		let second = session("album:two", vec![item("babab_daccc", "Only")], 0);
		assert!(cues.apply("tv", load(101, "phone", second)));
		let held = cues.get("tv").unwrap().session.as_ref().unwrap();
		assert_eq!(held.id, "album:two");
		assert_eq!(held.items.len(), 1, "the first album's items are gone, not merged");
		assert_eq!(held.items[0].id, "babab_daccc");

		// an earlier load loses, and cannot half-replace what stands
		let stale = session("album:one", vec![item("babab_dabad", "First")], 0);
		assert!(!cues.apply("tv", load(99, "tablet", stale)));
		assert_eq!(cues.get("tv").unwrap().session.as_ref().unwrap().id, "album:two");
	}

	/// **The verb is one of a closed list** (`docs/vidni.md` §7.1): an open word is
	/// obeyed, and a word the redesign retired (`here`) or has not built yet
	/// (`pin`, `release`) is refused — a cue is an act, not a hint.
	#[test]
	fn the_verb_is_a_closed_word() {
		assert_eq!(Cue::parse(&cue("play", 1, "a").to_json().to_string()).unwrap().verb, "play");
		// `here` is no cue's verb any more: the screen says it in its stage row
		for bad in ["", "PLAY", "cast", "here", "pin", "release"] {
			let raw = cue(bad, 1, "a").to_json().to_string();
			assert!(Cue::parse(&raw).is_err(), "'{bad}' is no cue's verb");
		}
		// §7.10 opens `pose`; the row still needs a clock and an author
		let mut asked = cue("pose", 1, "a");
		asked.pose = Some("hand".into());
		assert_eq!(Cue::parse(&asked.to_json().to_string()).unwrap().verb, "pose");
		assert!(Cue::parse(r#"{"verb":"play","at":1}"#).is_err(), "no from, no author");
		assert!(Cue::parse(r#"{"verb":"play","from":"a"}"#).is_err(), "no clock, no order");
	}

	/// **§7.10's `pose` carries the word the device should become** and nothing
	/// else: the three pose words are the whole vocabulary, a missing or foreign
	/// word is refused in a sentence that names the three, and the row is a cue
	/// (the hand asks; the device writes its own word).
	#[test]
	fn a_pose_cue_carries_a_pose_word_and_no_other() {
		for word in POSE_WORDS {
			let mut row = cue("pose", 5, "hahad_bodok");
			row.pose = Some(word.into());
			let said = Cue::parse(&row.to_json().to_string()).unwrap();
			assert_eq!(said.verb, "pose");
			assert_eq!(said.pose.as_deref(), Some(word));
		}
		// a word this tree does not have, in any spelling, is not a pose
		for bad in ["square", "SCREEN", "hand ", ""] {
			let mut row = cue("pose", 5, "hahad_bodok");
			row.pose = Some(bad.into());
			let err = Cue::parse(&row.to_json().to_string())
				.err()
				.unwrap_or_else(|| panic!("'{bad}' is no pose word"));
			assert!(err.contains("pose"), "the refusal says what it wanted: {err}");
			assert!(err.contains("auto | screen | hand"), "and names the three: {err}");
		}
		// no word at all is a cue that asks for nothing
		assert!(Cue::parse(&cue("pose", 5, "hahad_bodok").to_json().to_string()).is_err());
		// a pose row is not a stage row and carries no clock of its own
		let mut row = cue("pose", 5, "hahad_bodok");
		row.pose = Some("hand".into());
		let wire = row.to_json();
		assert_eq!(wire["verb"], json!("pose"));
		assert_eq!(wire["pose"], json!("hand"));
		assert!(wire.get("playing").is_none(), "a cue is never an echo");
	}

	/// **C opens two words and nothing else** (`docs/vidni.md` §7.1, §7.3): the
	/// list is still closed — `pin` and `release` are D's, `here` is the stage row
	/// now, and a word nobody built is refused in a sentence that names the list
	/// this box does obey.
	#[test]
	fn the_closed_words_still_refuse() {
		for bad in ["pin", "release", "takeover", "here", "cast", "", "PLAY"] {
			let raw = cue(bad, 1, "a").to_json().to_string();
			let err = Cue::parse(&raw).err().unwrap_or_else(|| panic!("'{bad}' is no cue's verb"));
			assert!(err.contains("the screen answers"), "'{bad}' is refused in a sentence: {err}");
			assert!(err.contains("present | dismiss"), "the refusal names the open list: {err}");
			assert!(err.contains("pose"), "…and §7.10's word is in it: {err}");
		}
		// and the two words C opened are words this box obeys
		assert_eq!(Cue::parse(&showing(1, "a", "babab_dabab", "note").to_json().to_string()).unwrap().verb, "present");
		assert_eq!(Cue::parse(&cue("dismiss", 1, "a").to_json().to_string()).unwrap().verb, "dismiss");
	}

	/// **C's two verbs, and what each carries** (`docs/vidni.md` §7.3): a `present`
	/// names the record a hand wants shown — non-empty and trimmed — and a `dismiss`
	/// may carry the id the hand believes is up, or nothing at all. **The hand names
	/// *which* (a string); the screen says *what and until when*** (its [`Present`]).
	#[test]
	fn the_presentation_verbs_carry_their_target() {
		let said = Cue::parse(&showing(5, "phone", "babab_dabab", "note").to_json().to_string()).unwrap();
		assert_eq!(said.verb, "present");
		assert_eq!(said.present.as_deref(), Some("babab_dabab"), "the target round-trips");
		assert_eq!(said.kind.as_deref(), Some("note"), "and the kind the sender believed with it");

		let mut no_target = cue("present", 5, "phone");
		no_target.present = None;
		assert!(
			Cue::parse(&no_target.to_json().to_string()).is_err(),
			"a present with no target shows nothing"
		);
		let mut blank = cue("present", 5, "phone");
		blank.present = Some("  \n ".into());
		assert!(
			Cue::parse(&blank.to_json().to_string()).is_err(),
			"a blank target is no record"
		);

		// a dismiss needs nothing: whatever is up comes down
		let mut away = cue("dismiss", 6, "phone");
		away.present = None;
		let said = Cue::parse(&away.to_json().to_string()).unwrap();
		assert_eq!(said.verb, "dismiss");
		assert_eq!(said.present, None, "a dismiss may name nothing, and takes down whatever is up");

		// …and when the hand believes it knows which is up, the id rides along
		let mut believed = cue("dismiss", 6, "phone");
		believed.present = Some("babab_dabab".into());
		assert_eq!(
			Cue::parse(&believed.to_json().to_string()).unwrap().present.as_deref(),
			Some("babab_dabab"),
			"the id the hand believed is up round-trips"
		);
	}

	/// **The stage's two channels share a row, not a value** (`docs/vidni.md`
	/// §7.3): a presentation rides the echo beside a full bed and leaves the bed
	/// exactly as it was — and a cleared presentation is the field's *absence*, not
	/// an empty one.
	#[test]
	fn a_presentation_rides_the_echo_and_leaves_the_bed_alone() {
		let raw = r#"{"at":5,"session":"album:k","index":2,"position":12.5,"duration":242,"playing":true,"present":{"record":"babab_dabab","kind":"note","at":5}}"#;
		let row = Stage::parse(raw).unwrap();
		let up = row.present.as_ref().expect("a note is up");
		assert_eq!(up.record, "babab_dabab");
		assert_eq!(up.kind, "note");
		assert_eq!(up.at, 5);
		assert_eq!(up.until, None, "a note ends when a hand says so, not by itself");
		// the bed under it is untouched
		assert_eq!(row.session.as_deref(), Some("album:k"));
		assert_eq!(row.index, 2);
		assert_eq!(row.position, 12.5);
		assert!(row.playing, "a note keeps the bed playing");

		// an image's 8 s hold is the presentation's own end
		let held = Stage::parse(
			r#"{"at":5,"session":"album:k","index":2,"position":12.5,"duration":242,"playing":true,"present":{"record":"babab_dabab","kind":"image","at":5,"until":13005}}"#,
		)
		.unwrap();
		assert_eq!(held.present.as_ref().unwrap().until, Some(13_005), "the hold round-trips");
		assert_eq!((held.index, held.position, held.playing), (2, 12.5, true), "and the bed is still the bed");

		// a cleared presentation is said by absence: no `present` key at all
		let mut cleared = row.clone();
		cleared.present = None;
		let json = cleared.to_json().to_string();
		assert!(!json.contains("\"present\""), "a cleared presentation is absent, not empty: {json}");
		assert_eq!(cleared.session.as_deref(), Some("album:k"), "the bed survives the clearing");
		assert_eq!((cleared.index, cleared.position, cleared.playing), (2, 12.5, true));

		// and a presentation that names no record, sits on no clock, or ends before it began
		let bed = r#""at":5,"position":0,"duration":0,"playing":false,"#;
		for (present, said) in [
			(r#"{"record":"","at":5}"#, "names no record"),
			(r#"{"kind":"note","at":5}"#, "missing field"),
			(r#"{"record":"x","at":0}"#, "not zero"),
			(r#"{"record":"x","at":9,"until":8}"#, "ends before it began"),
		] {
			let bad = format!("{{{bed}\"present\":{present}}}");
			let err = Stage::parse(&bad).err().unwrap_or_else(|| panic!("'{bad}' is no presentation"));
			assert!(err.contains(said), "'{bad}': {err}");
		}
	}

	/// **A presentation is not a session change** (`docs/vidni.md` §7.3): a bed
	/// action never dismisses a note, and a `dismiss` — the presentation's only end
	/// but a `load` — still carries the bed, so the one LWW row keeps saying what
	/// the bed is playing while the presentation comes down.
	#[test]
	fn a_dismiss_leaves_the_beds_session_and_index_alone() {
		let two = session(
			"album:k",
			vec![item("babab_dabad", "First"), item("babab_dabab", "Second")],
			1,
		);
		let mut away = cue("dismiss", 9, "phone");
		away.session = Some(two.clone());
		away.index = Some(1);
		away.present = None;
		let said = Cue::parse(&away.to_json().to_string()).unwrap();
		assert_eq!(said.verb, "dismiss");
		assert_eq!(said.present, None, "the dismiss names no target: whatever is up comes down");
		assert_eq!(said.session.as_ref().unwrap(), &two, "the bed's session rides the dismiss intact");
		assert_eq!(said.index, Some(1), "and the bed's index with it");

		// the echo that answers it: the presentation is gone and nothing else moved
		let mut up = stage(130, 12.5, true);
		up.session = Some("album:k".into());
		up.index = 1;
		up.present = Some(Present {
			record: "babab_dabab".into(),
			kind: "note".into(),
			at: 120,
			until: None,
		});
		let mut down = up.clone();
		down.present = None;
		down.at = 132;
		assert_eq!(down.present, None);
		assert_eq!(down.session, up.session, "the bed's session is exactly as it stood");
		assert_eq!((down.index, down.position, down.playing), (up.index, up.position, up.playing));
		assert!(
			!down.to_json().to_string().contains("\"present\""),
			"and the presentation is said by leaving the field off"
		);
	}

	/// **A new bed clears the presentation it does not carry** (`docs/vidni.md`
	/// §7.3): asking for a song is asking for the song — a `load` names a session and
	/// no target, and the echo that answers it is the stage with no `present` at
	/// all. The clearing is the field's absence, not a verb of its own.
	#[test]
	fn a_bed_load_clears_the_presentation_it_does_not_carry() {
		let one = session("album:k", vec![item("babab_dabad", "First")], 0);
		let loaded = Cue::parse(&load(20, "phone", one).to_json().to_string()).unwrap();
		assert_eq!(loaded.verb, "load");
		assert_eq!(loaded.present, None, "a load names a session, never a presentation");

		let mut echo = stage(22, 0.0, true);
		echo.session = Some("album:k".into());
		let json = echo.to_json().to_string();
		assert!(!json.contains("\"present\""), "the new bed says nothing is up: {json}");
		assert_eq!(echo.session.as_deref(), Some("album:k"), "and it says which session the bed plays");
		assert_eq!(echo.to_json()["index"], json!(0));
	}

	#[test]
	fn a_stage_is_an_echo_and_a_bad_clock_is_refused() {
		let row = Stage::parse(
			&json!({"at": 5, "session": "s1", "index": 2, "position": 12.5, "duration": 242, "playing": true})
				.to_string(),
		)
		.unwrap();
		assert_eq!(row.position, 12.5);
		assert_eq!(row.duration, 242.0);
		assert!(row.playing);
		assert_eq!(row.index, 2);
		assert_eq!(row.session.as_deref(), Some("s1"));

		for bad in [
			r#"{"position":1,"duration":2,"playing":false}"#,
			r#"{"at":5,"position":-1,"duration":2,"playing":false}"#,
			r#"{"at":5,"position":1,"duration":null,"playing":false}"#,
			r#"{"at":5,"position":1,"duration":2,"playing":"yes"}"#,
		] {
			assert!(Stage::parse(bad).is_err(), "'{bad}' is no stage");
		}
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

	/// **Two rows on one device, and neither can clear the other** — the bug
	/// the redesign removes (`docs/vidni.md` §7.1).
	#[test]
	fn two_rows_per_device_one_writer_each() {
		let mut cues = Cues::default();
		assert!(cues.apply("tv", cue("play", 100, "phone")));
		assert!(cues.stage_set("tv", stage(100, 0.0, true)));
		assert_eq!(cues.counts(), (1, 1), "one echo and one intent, both held");

		// the screen echoes again — the hand's row is untouched
		assert!(cues.stage_set("tv", stage(102, 2.0, true)));
		assert_eq!(cues.get("tv").unwrap().verb, "play");
		assert_eq!(cues.get("tv").unwrap().from, "phone");
		assert_eq!(cues.stage("tv").unwrap().position, 2.0);

		// a hand writes again — the echo is untouched, its clock and all
		assert!(cues.apply("tv", cue("pause", 103, "tablet")));
		assert_eq!(cues.get("tv").unwrap().verb, "pause");
		let echo = cues.stage("tv").unwrap();
		assert_eq!((echo.at, echo.position, echo.playing), (102, 2.0, true));

		// an older echo loses; it does not clear what stands
		assert!(!cues.stage_set("tv", stage(101, 9.0, false)));
		assert_eq!(cues.stage("tv").unwrap().position, 2.0);
		assert_eq!(cues.get("tv").unwrap().verb, "pause");
		assert_eq!(cues.counts(), (1, 1), "still one of each");
	}

	/// **The picker is the fresh `stage` rows and nothing else.**
	#[test]
	fn only_a_fresh_stage_is_a_screen_that_is_up() {
		let mut cues = Cues::default();
		cues.stage_set("tv", stage(1_000, 0.0, false));
		// a hand's act on a screen that never echoed is not a screen that is up
		cues.apply("phone", cue("play", 2_000, "phone"));
		let now = 1_000 + STAGE_FRESH_MS;
		let up = cues.up(now);
		assert_eq!(up.len(), 1, "one fresh stage row, and a cue row is not a screen");
		assert_eq!(up[0].0, "tv");
		assert!(cues.up(now + 1).is_empty(), "past the window the screen is not offered");
	}

	/// **A stale stage drops out of the picker and its cue survives** — the
	/// screen went quiet; the hand's intent is still the row a woken screen
	/// reads (and, in B, decides whether it is too old to obey).
	#[test]
	fn a_stale_stage_drops_out_and_its_cue_survives() {
		let mut cues = Cues::default();
		cues.stage_set("tv", stage(1_000, 0.0, false));
		cues.apply("tv", cue("play", 1_000, "phone"));
		assert_eq!(cues.up(1_000 + STAGE_FRESH_MS).len(), 1);
		assert!(cues.up(1_000 + STAGE_FRESH_MS + 1).is_empty(), "the stage went stale");
		assert_eq!(cues.get("tv").unwrap().verb, "play", "…and the cue is still there");
		assert_eq!(cues.counts(), (1, 1));
	}
}
