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
//!   the screen**, every [`STAGE_BEAT_MS`] (the old `here`, now a row of its
//!   own) and at once for every change. Newest wins — one writer needs no
//!   tie-break. **It is what makes a screen pickable**: the picker is the fresh
//!   `stage` rows ([`Cues::up`]), judged by [`STAGE_FRESH_MS`]. **The echo's
//!   `position` is a sample**, and a hand's bar ticks between samples on the
//!   page's own arithmetic — the wire carries liveness, the page the clock.
//!   A write always pings its own row; it pings the **roster** (`stage`) only
//!   when the picker's answer changed ([`StageWrite`], [`Cues::listed`]).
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
//! `playing` and — C's two channels (§7.3) — `present` on the stage, and **E's**
//! `error` (a closed word, [`ERRORS`]); `at`, `from`, `verb`, `record`, `kind`,
//! B's `session`/`index`/`position`/`name`, C's `present` target, §7.10's `pose`
//! word on the cue, and **D's** `pin`/`release` with the `home` both rows now
//! carry (§7.5). **E's expiry** is the law both ends share ([`CUE_STALE_MS`],
//! [`Cue::stale`], [`Cues::fresh`]) — judged on the screen at obey-time, because
//! that is where an act happens; the box carries the number and the edge, keeps
//! the row while it is still a hand's authority (§7.4), prunes it once nothing
//! can read it, and refuses a row whose clock runs far ahead rather than letting
//! one device freeze its own row ([`ahead_of_the_box`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::DB;

/// The closed verb list as slices A–D and §7.10 obey it: **B's** `load` (a
/// session), `seek` (a position) and `name` (a hand naming the screen, §7.4),
/// the built acts (`play`, `pause`, `skip`, `stop`), **C's** `present` and
/// `dismiss` (a record up over the bed, and its end, §7.3), **§7.10's** `pose`
/// (a hand asking a device to become a pose word — the device writes its own
/// word when it hears it), **D's** `pin` (a hand pins a screen to a home, §7.5)
/// and `release` (a hand puts a screen back on the home it has), and the screen's
/// one answer in a hand's row (`refused`). `here` is gone — it is the stage row
/// now (§7.1) — and the list stays closed: a row that names a word outside it is
/// refused, which is the closedness this list is for.
pub const VERBS: [&str; 13] = [
	"load", "play", "pause", "skip", "stop", "seek", "present", "dismiss", "name", "refused", "pose", "pin",
	"release",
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

/// **How long a `stage` row is fresh**, ms. A screen echoes every
/// [`STAGE_BEAT_MS`]; three beats are a screen that went away, and a picker
/// that still offered it would be offering a black rectangle. The window is the
/// old cue's (§7.1 keeps it).
pub const STAGE_FRESH_MS: u64 = 45_000;

/// **How often a screen echoes its stage**, ms — one beat for a playing screen
/// and an idle one alike (`web/apps/talebox/cue.js::STAGE_BEAT_MS`). The one
/// number both sides share.
///
/// **The wire carries samples for liveness; the page carries the clock**
/// (`docs/vidni.md` §7.1): the echo's `position` is the element's reading at the
/// row's own `at`, and a hand's bar ticks between echoes on its own arithmetic
/// (`web/apps/talebox/session.js::bar_at`). The beat's one job is therefore to
/// keep a screen provably up inside [`STAGE_FRESH_MS`] — it is no longer the
/// clock a strip reads, so it does not have to be fast.
pub const STAGE_BEAT_MS: u64 = 15_000;

/// **How old a cue may be and still be obeyed**, ms (`docs/vidni.md` §7.6): a
/// screen that wakes goes to its **home** rather than starting a ten-minute-old
/// video to an empty room. Two minutes — long enough that a hand's cast that a
/// rebooting screen (or a dropped socket, §2) missed is still the room's, short
/// enough that nobody comes home to a film they did not start this hour.
///
/// It is one law with two ends, and they are not two judges: the **screen**
/// judges at obey-time ([`Cue::stale`], `web/apps/talebox/cue.js::stale`),
/// because that is the only moment an act could happen and the only end that can
/// tell a redelivered row from a fresh one (§7.2.1); the box carries the same
/// number and the same edge ([`Cues::fresh`]), so a window is never spelled
/// twice. The box keeps a stale row while it can still be *authority* (§7.4): a
/// hand that paused a screen five minutes ago still holds it, and a picker reads
/// `held by` off exactly this row. Past both windows together ([`AUTHORITY_MS`])
/// nothing can obey it or hold by it, and [`Cues::apply`] prunes it — two maps
/// that only ever grew would be a box a private-mode browser could fill with a
/// device id a reload.
pub const CUE_STALE_MS: u64 = 2 * 60 * 1000;

/// **The closed set of words a stage row's `error` may carry** (`docs/vidni.md`
/// §7.6) — a refused thing's *name*, never a stack. Both are words the tree
/// already speaks:
///
/// - `media` — the element refused the bytes (`web/common/stores/sound.js`'s
///   `refuse_element`: a `404` body, a codec this browser lacks, a truncated
///   file).
/// - `unknown` — the box has no such record: the facts door refused, or the note
///   is not here (`web/common/stores/screens.js::truth_of`'s own word for it,
///   and `media.js::kind_of`'s).
///
/// **`autoplay` is deliberately not one**, though `sound.js` speaks it: the
/// browser's play policy is a refusal of a *gesture*, not of a body — the screen
/// draws that record honestly (a paused cover, the poster, the Play the person
/// needs) and fading it home would take away exactly the control the hand is
/// owed.
pub const ERRORS: [&str; 2] = ["media", "unknown"];

/// **How long a hand's authority lasts**, ms (`docs/vidni.md` §7.4): 30 minutes
/// after a hand's last intent, any hand may take the screen without a fight. It
/// is the box's own judgement of the `at` on the row it already holds, not a
/// clock a hand keeps — a cue row outlives the page session a hand's timer dies
/// with.
pub const AUTHORITY_MS: u64 = 30 * 60 * 1000;

/// **A clock more than [`CUE_STALE_MS`] ahead of the box is a refusal** — the
/// box's own end of the skew both readers already clamp ([`Cue::stale`],
/// [`Cue::held_at`]): a row from the future can never be superseded by
/// [`Cue::later_than`], so accepting one would freeze a device's row for as long
/// as its clock runs fast and answer every later press with the row that stands
/// — silently, because a losing write is not a refusal. Both write arms (a
/// `stage/{device}` echo and a `cue/{device}` intent) ask this before storing
/// one; an `at` a couple of seconds ahead is ordinary jitter and stands. The
/// sentence names the skew, because fixing the clock is the repair.
pub fn ahead_of_the_box(at: u64, now: u64) -> Option<String> {
	let ahead = at.saturating_sub(now);
	(ahead > CUE_STALE_MS).then(|| {
		format!(
			"This device's clock is {} s ahead of the box; a row may stand at most {} s ahead. Fix its clock and send again.",
			ahead.div_ceil(1000),
			CUE_STALE_MS / 1000
		)
	})
}

/// **What is up over the bed** (`docs/vidni.md` §7.3): the presentation's
/// record, the kind the screen drew it as, when it went up, and — a **reel's own
/// clock** — when the item it shows is due to move on. A **cast** has no clock,
/// for any kind: it ends only when a hand dismisses or replaces it, and the old
/// 8 s image hold is gone.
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
/// `{at, name?, home, record?, kind?, session?, index, position, duration,
/// playing, present?, error?}`. `position`/`duration` are seconds, the
/// element's real clock. `record`/`kind` are the **bed's own body** — a screen
/// on a single record (A's act) has no session to name it with, and the record
/// it is holding is the one fact a hand cannot reconstruct (the owner's report,
/// *“Rilti's player still don't show cover for cast music”*).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stage {
	/// The screen's own clock, ms since the epoch — what freshness is judged by.
	pub at: u64,
	/// The name a hand gave it (§7.4) — a `name` cue the screen copies onto its own
	/// echo, where it outlives the page it was given on ([`crate::db::cue`]'s
	/// `boot_read` on the other side of the wire).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub name: Option<String>,
	/// The gear, or a pin (§7.5) — a [`Home`], and the same shape the cue carries:
	/// a screen reports what it goes back to, validated by [`Home::parse`].
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub home: Option<Value>,
	/// **The bed's own record** — the id of the body the screen is holding, so a
	/// hand's bar can wear its picture and ask its name where a session would have
	/// carried them. Absent when the bed is empty (a screen at its gear).
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub record: String,
	/// The bed record's own kind (`audio`) — the word a picture rung is asked by.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub kind: String,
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
	/// `playing`, not "a record is named": a paused screen says so. **Required**
	/// on the wire: the field is what tells a stage row from a cue row
	/// (`web/apps/talebox/cue.js::stage_of` refuses a row without it), so a row
	/// that left it off is not an echo and must not be stored as one.
	pub playing: bool,
	/// **What is up over the bed** (§7.3) — the presentation channel, drawn over
	/// or instead of the bed. `None` is nothing up, and a cleared presentation is
	/// that absence on the wire.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub present: Option<Present>,
	/// A refusal name, never a stack (§7.6). One of [`ERRORS`]; the screen writes
	/// it when a record will not play, and clears it when the next thing plays.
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
			format!(
				"A stage is {{at, home?, record?, kind?, session?, index, position, duration, playing, present?}}: {err}"
			)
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
		// **The echo's home is a real home** (§7.5): a screen reports the home it goes
		// back to, and a pin no hand could have written is refused rather than drawn
		// — one parser for the cue's home and the echo's.
		if let Some(home) = &stage.home {
			Home::parse(home)?;
		}
		// **and its `error` is one of the words the tree speaks** (§7.6): a strip
		// that printed a JavaScript stack would be a hand reading a crash, not a
		// reason — so the vocabulary is closed here, where the row is read.
		if let Some(error) = &stage.error {
			if !ERRORS.contains(&error.as_str()) {
				return Err(format!(
					"A stage's error is one of {} — a refused thing's name, never a stack; this one is '{error}'.",
					ERRORS.join(" | ")
				));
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

/// **What a screen's home is** (`docs/vidni.md` §7.5): the gear — nothing pinned —
/// or a pin. A pin is *what a screen does when nobody is casting*, nothing more:
/// one record (a fridge's shopping list, a frame's one picture) or a session (a
/// photo frame's reel, played item by item — a pinned reel may loop, a cast's may
/// not, and the loop is the screen's rule, not the box's).
#[derive(Clone, Debug, PartialEq)]
pub enum Home {
	/// The gear: nothing pinned — the screen's own nothing.
	Gear,
	/// A pin to one record: a note (a fridge's shopping list), a picture (a frame).
	Record { record: String, kind: String, title: String },
	/// A pin to a session — a photo frame's reel, played item by item.
	Reel { session: Session },
}

impl Home {
	/// The home a JSON value claims to be — **refused in a sentence** when it is not
	/// one. A pin holds exactly one thing, a record or a session and never both; a
	/// pinned session is a session like any other and is played, so it is
	/// [`Session::validate`]'s to refuse. The two display words are never checked:
	/// `kind` is the same hint a cast carries (§4) and `title` is what a hand reads
	/// back.
	pub fn parse(value: &Value) -> Result<Home, String> {
		match value {
			Value::String(word) if word == "gear" => Ok(Home::Gear),
			Value::String(word) => {
				Err(format!("'{word}' is not a home; a screen's home is the gear or a pin."))
			},
			Value::Object(pin) => match (pin.get("record"), pin.get("session")) {
				(Some(_), Some(_)) => Err("A pin is a record or a session, not both.".into()),
				(None, Some(session)) => {
					let session: Session = serde_json::from_value(session.clone()).map_err(|err| {
						format!("A session is {{id, kind, key, title, items, index}}: {err}")
					})?;
					session.validate()?;
					Ok(Home::Reel { session })
				},
				(Some(record), None) => {
					let record = record.as_str().unwrap_or("");
					if record.trim().is_empty() {
						return Err(
							"A pin carries the record it holds ('record') or the reel it plays ('session').".into()
						);
					}
					Ok(Home::Record {
						record: record.to_owned(),
						kind: pin.get("kind").and_then(Value::as_str).unwrap_or("").to_owned(),
						title: pin.get("title").and_then(Value::as_str).unwrap_or("").to_owned(),
					})
				},
				(None, None) => Err(
					"A pin carries the record it holds ('record') or the reel it plays ('session').".into(),
				),
			},
			_ => Err("A home is the gear, a record {record, kind?, title?} or a reel {session}.".into()),
		}
	}

	/// The home as the JSON the wire carries: the gear as the one word, a record as
	/// `{record, kind?, title?}`, a reel as `{session}` — so a cue and an echo say a
	/// home the same way, and an unknown display word is the field's absence rather
	/// than an empty one (the session's own habit).
	pub fn to_json(&self) -> Value {
		match self {
			Home::Gear => Value::String("gear".into()),
			Home::Record { record, kind, title } => {
				let mut pin = serde_json::Map::new();
				pin.insert("record".into(), Value::String(record.clone()));
				for (field, word) in [("kind", kind), ("title", title)] {
					if !word.is_empty() {
						pin.insert(field.into(), Value::String(word.clone()));
					}
				}
				Value::Object(pin)
			},
			Home::Reel { session } => {
				let mut pin = serde_json::Map::new();
				pin.insert("session".into(), serde_json::to_value(session).unwrap_or(Value::Null));
				Value::Object(pin)
			},
		}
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
	/// The home a `pin` sets, and the home in force a `release` restates (§7.5):
	/// required by a `pin`, allowed on a `release` and refused on neither, and
	/// parsed by [`Home::parse`] whatever the verb — a row cannot smuggle a home the
	/// box cannot read.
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
			// **D's home** (§7.5): a `pin` names the home the screen goes back to and
			// carries it — a row without one is a pin to nothing. A `release` names
			// nothing of its own: the home it returns to is the one the screen already
			// has, so a row that carried a second one would be a pin.
			"pin" => {
				if cue.home.is_none() {
					return Err("A pin carries the home it pins the screen to ('home': the gear, a record {record, kind?, title?} or a reel {session}).".into());
				}
			},
			"release" => {
				if cue.record.is_some()
					|| cue.kind.is_some()
					|| cue.present.is_some()
					|| cue.session.is_some()
					|| cue.position.is_some()
				{
					return Err(
						"A release carries nothing: it puts the screen back on the home it has.".into(),
					);
				}
			},
			_ => {}
		}
		if let Some(session) = &cue.session {
			session.validate()?;
		}
		// **Whatever the verb, a home on the row is a home** (§7.5) — the same
		// sentences a screen's echo gets, so neither row can carry one the other
		// could not read.
		if let Some(home) = &cue.home {
			Home::parse(home)?;
		}
		Ok(cue)
	}

	/// Is this row later than `held`? **Later wins, by `(at, from)`** — the
	/// device id breaks an equal second, so two hands writing in one
	/// millisecond still fold to the one that sorts later rather than to
	/// whichever message arrived last.
	pub fn later_than(&self, held: &Cue) -> bool { (self.at, &self.from) > (held.at, &held.from) }

	/// **The hand that wrote this row still holds the screen at `now`** (§7.4):
	/// authority is the last intent, and it expires [`AUTHORITY_MS`] after it was
	/// said — from then on any hand may take the screen without a fight.
	/// `saturating_sub` because a row whose clock is ahead of the box's is skew, and
	/// skew is not a takeover.
	pub fn held_at(&self, now: u64) -> bool { now.saturating_sub(self.at) < AUTHORITY_MS }

	/// **Is this row too old to be a cue at `now`?** (`docs/vidni.md` §7.6) — the
	/// screen's own question at the moment it would obey, and the box's when it is
	/// asked ([`Cues::fresh`]). The boundary is exact and is a cell: at
	/// [`CUE_STALE_MS`] old it is stale, one millisecond short of it is not.
	/// `saturating_sub` because a row whose clock is *ahead* of the reader's is
	/// skew, and skew is not age — the same clamp [`Cue::held_at`] uses.
	pub fn stale(&self, now: u64) -> bool { now.saturating_sub(self.at) >= CUE_STALE_MS }

	/// The row as a JSON value, for the reply a write gets back.
	pub fn to_json(&self) -> Value { serde_json::to_value(self).unwrap_or(Value::Null) }
}

/// **What a `stage` write did to the picker's answer** (`docs/vidni.md` §7.1).
/// The row itself pings on every kept write; the **roster** (`stage`, the list a
/// picker draws) is pinged only when its answer actually changed, because a
/// position tick cannot change it and a hand that re-read the list every beat
/// was reading for the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageWrite {
	/// The row was not older than the one that stood and was kept.
	pub applied: bool,
	/// The picker's list changed — a screen appeared in it (or came back inside
	/// [`STAGE_FRESH_MS`]), or one already in it changed its `name`, `playing`
	/// or `home`. A tick of the clock, a seek, a new item or a presentation does
	/// not: none of those is drawn by the picker.
	pub listed: bool,
}

/// **What one listed screen contributes to the picker's answer** — the device,
/// its `name`, whether it is `playing`, and its `home`. `at`, `position`,
/// `index`, `duration`, the record and the presentation all move on a
/// position-only echo, and none of them is a change a picker draws.
pub type ListedRow = (String, Option<String>, bool, Option<Value>);

impl DB {
	/// **One screen's echo** — what a hand's strip reads, and what the picker
	/// lists.
	pub fn stage(&self, device: &str) -> Option<&Stage> { self.cues.stage(device) }

	/// **Fold the screen's echo in**: the newest `at` wins. The screen is the
	/// row's only writer, so there is no author to break a tie with. Answers
	/// whether the row was kept and whether the **picker's answer** moved
	/// ([`StageWrite`]) — the write arm pings the roster off that, not off the
	/// clock.
	pub fn stage_set(&mut self, device: &str, stage: Stage) -> StageWrite {
		// The picker's answer is judged at the incoming row's own clock: that is
		// the moment the box is being told about, and it is the same `now` every
		// reader of this write would use (`stage.at` is also what `up` lists by).
		let now = stage.at;
		let before = self.cues.listed(now);
		let applied = self.cues.stage_set(device, stage);
		if !applied {
			return StageWrite { applied, listed: false };
		}
		StageWrite { applied, listed: before != self.cues.listed(now) }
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

	/// **The picker's answer at `now`**, as comparable values ([`ListedRow`]):
	/// the screens that are up, each by the facts a picker draws that a clock
	/// tick cannot change. Sorted by device, because the list's order is a
	/// readable convenience and not a change a write can make.
	pub fn listed(&self, now: u64) -> Vec<ListedRow> { self.cues.listed(now) }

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
				// **A row no picker could list is not kept** (§7.1): judged against
				// this write's own clock, plus the skew the write arm already allows
				// ([`ahead_of_the_box`]), so a fast screen cannot prune a row
				// `up(now)` would still list. A browser minting a fresh device id a
				// load therefore grows the map by a few minutes' reloads, not by
				// every reload ever.
				let window = STAGE_FRESH_MS + CUE_STALE_MS;
				self.stages.retain(|_, held| stage.at.saturating_sub(held.at) <= window);
				self.stages.insert(device.to_owned(), stage);
				true
			},
		}
	}

	/// The cue this device last wrote.
	pub fn get(&self, device: &str) -> Option<&Cue> { self.cues.get(device) }

	/// **The cue a screen may obey at `now`** (`docs/vidni.md` §7.6): the row that
	/// stands, unless it is too old to be a cue at all ([`Cue::stale`]). A later
	/// fresh row replaces an older one by [`Cues::apply`]'s own law, so this is the
	/// standing row and nothing else — an old row that a fresh one replaced is not
	/// a second answer waiting to be obeyed. `None` for a device nobody has spoken
	/// to, and for one whose last word is two minutes old or more.
	pub fn fresh(&self, device: &str, now: u64) -> Option<&Cue> {
		self.cues.get(device).filter(|cue| !cue.stale(now))
	}

	/// **Fold a hand's write in**: keep it when it is later than what stood, and
	/// answer whether it was kept. A losing write is not an error — the sender
	/// is handed the row that won instead.
	pub fn apply(&mut self, device: &str, cue: Cue) -> bool {
		match self.cues.get(device) {
			Some(held) if !cue.later_than(held) => false,
			_ => {
				// **A row neither obeyed nor held is not kept** (§7.6, §7.4): the
				// window is [`Cue::stale`]'s edge plus [`Cue::held_at`]'s, plus the
				// skew [`ahead_of_the_box`] allows a hand's clock, so a row any
				// reader could still want is never pruned.
				let window = CUE_STALE_MS + AUTHORITY_MS;
				self.cues.retain(|_, held| cue.at.saturating_sub(held.at) <= window);
				self.cues.insert(device.to_owned(), cue);
				true
			},
		}
	}

	/// **The picker's answer at `now`**, as values a write can compare: each
	/// screen that is up, by the four facts a picker draws that a clock tick
	/// cannot change ([`ListedRow`]). Sorted by device — the drawn order is the
	/// newest-first of [`Cues::up`], which is a convenience of reading and not a
	/// change a write can make.
	pub fn listed(&self, now: u64) -> Vec<ListedRow> {
		let mut rows: Vec<ListedRow> = self
			.stages
			.iter()
			.filter(|(_, stage)| now.saturating_sub(stage.at) <= STAGE_FRESH_MS)
			.map(|(device, stage)| (device.clone(), stage.name.clone(), stage.playing, stage.home.clone()))
			.collect();
		rows.sort_by(|a, b| a.0.cmp(&b.0));
		rows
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
	/// obeyed, and a word the redesign retired (`here`) or has not reached yet
	/// (`takeover`) is refused — a cue is an act, not a hint.
	#[test]
	fn the_verb_is_a_closed_word() {
		assert_eq!(Cue::parse(&cue("play", 1, "a").to_json().to_string()).unwrap().verb, "play");
		// `here` is no cue's verb any more: the screen says it in its stage row
		for bad in ["", "PLAY", "cast", "here", "takeover"] {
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
	/// list is still closed — D's `pin` and `release` are its twelfth and thirteenth
	/// words (their own cell below), `here` is the stage row now, and a word nobody
	/// built is refused in a sentence that names the list this box does obey.
	#[test]
	fn the_closed_words_still_refuse() {
		for bad in ["takeover", "here", "cast", "", "PLAY"] {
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

		// a reel's own clock is the presentation's end — the item it shows moves on
		// at `until`; a cast has no clock at all
		let held = Stage::parse(
			r#"{"at":5,"session":"album:k","index":2,"position":12.5,"duration":242,"playing":true,"present":{"record":"babab_dabab","kind":"image","at":5,"until":13005}}"#,
		)
		.unwrap();
		assert_eq!(held.present.as_ref().unwrap().until, Some(13_005), "the item's end round-trips");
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
		assert_eq!(down.session, up.session, "the bed's session is exactly as it stood");
		assert_eq!((down.index, down.position, down.playing), (up.index, up.position, up.playing));
		assert!(
			!down.to_json().to_string().contains("\"present\""),
			"and the presentation is said by leaving the field off"
		);
	}

	// **A new bed clears the presentation it does not carry** (`docs/vidni.md`
	// §7.3) — and the clearing is not code this crate has: the box stores the
	// screen's echo whole, so the absence of `present` on the new echo is the
	// clear, and the screen is what decides to write that echo
	// (`web/common/stores/screens.js::end_presentation`). The cell that used to
	// live here built `present: None` with a helper and then asserted the JSON had
	// no `present` key — true whatever the box did, since the helper had already
	// set the field to `None`. The box's half is pinned where it can fail instead:
	// `socket.rs`'s `a_later_echo_without_a_present_clears_the_one_before_it`
	// drives a real `stage/{device}` write from a row that *had* a `present` and
	// reads the cleared echo back.

	/// **The echo names the bed's own record** (`docs/vidni.md` §7.1; the owner's
	/// report, *“Rilti's player still don't show cover for cast music”*): a screen
	/// on a single record has no session to name it with, so the row carries the
	/// record and its kind — and the box keeps both, because a field this struct
	/// does not know is a field the box would drop on the way to a hand.
	#[test]
	fn the_echo_names_the_record_the_bed_is_holding() {
		let raw = r#"{"at":5,"home":"gear","record":"babab_dabab","kind":"audio","index":0,"position":1.5,"duration":40,"playing":true}"#;
		let row = Stage::parse(raw).unwrap();
		assert_eq!(row.record, "babab_dabab");
		assert_eq!(row.kind, "audio");
		assert_eq!(row.session, None, "a single record names no session");
		// the wire back out still names it: the box stores what it parsed, so a
		// field the struct forgot would be a field every hand loses
		let said = row.to_json();
		assert_eq!(said["record"], json!("babab_dabab"));
		assert_eq!(said["kind"], json!("audio"));
		assert_eq!(Stage::parse(&said.to_string()).unwrap(), row);
		// …and a screen at its gear says neither (absent, never empty)
		let gear = Stage::parse(
			&json!({"at":5,"position":0,"duration":0,"playing":false}).to_string(),
		)
		.unwrap();
		let json = gear.to_json().to_string();
		assert!(!json.contains("\"record\""), "no bed, no record: {json}");
		assert!(!json.contains("\"kind\""), "…and no kind: {json}");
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

		// **A row that does not say `playing` is not an echo** (§7.1): the field
		// is what tells a stage row from a cue row (`web/apps/talebox/cue.js::stage_of`
		// refuses the same row, "without it this is not an echo"), so it may not
		// default — a hand draws nothing for a row that is neither.
		let silent = Stage::parse(r#"{"at":5,"position":1,"duration":2}"#).unwrap_err();
		assert!(silent.contains("playing"), "the refusal names the missing word: {silent}");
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

	/// **The picker's answer is a list of four facts, and a clock tick moves
	/// none of them** (`docs/vidni.md` §7.1): the comparison a `stage` write
	/// makes before it pings the roster (`StageWrite::listed`). The device
	/// appearing, its `name`, its `playing` and its `home` are the answer;
	/// `at`, `position`, `index`, `duration`, the record and the presentation
	/// are the clock, the item and the layer, and a picker draws none of them.
	#[test]
	fn the_pickers_answer_is_the_device_and_the_four_facts_a_tick_cannot_change() {
		let mut cues = Cues::default();
		cues.stage_set("tv", stage(1_000, 0.0, true));
		let before = cues.listed(1_000);
		assert_eq!(before, vec![("tv".into(), None, true, None)], "the device, playing, home the gear");

		// a position tick: the row moves, the list does not
		cues.stage_set("tv", stage(2_000, 1.5, true));
		assert_eq!(cues.listed(2_000), before, "a tick is not a picker's change");

		// playing, name and home are
		cues.stage_set("tv", stage(3_000, 1.5, false));
		assert_ne!(cues.listed(3_000), before, "playing is drawn by the picker");
		let paused = cues.listed(3_000);
		let mut named = stage(4_000, 1.5, false);
		named.name = Some("the kitchen".into());
		cues.stage_set("tv", named);
		assert_ne!(cues.listed(4_000), paused, "a name is drawn by the picker");
		let named_row = cues.listed(4_000);
		let mut pinned = stage(5_000, 1.5, false);
		pinned.name = Some("the kitchen".into());
		pinned.home = Some(json!({ "record": "babab_dabab", "kind": "audio" }));
		cues.stage_set("tv", pinned);
		assert_ne!(cues.listed(5_000), named_row, "a home is drawn by the picker");

		// and the list is a set: a device appearing, and no row past the window
		cues.stage_set("phone", stage(5_000, 0.0, false));
		let two = cues.listed(5_000);
		assert_eq!(two.len(), 2, "a second screen appears");
		assert_eq!(cues.listed(5_000 + STAGE_FRESH_MS + 1), Vec::new(), "quiet past the window is not up");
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

	/// **D's two verbs, and what each carries** (`docs/vidni.md` §7.5): a `pin` names
	/// the home a screen goes back to — the gear, one record, or a reel — and a row
	/// without one pins nothing; a `release` carries nothing of its own, because the
	/// home it returns to is the one the screen already has.
	#[test]
	fn the_pinned_verbs_carry_their_home() {
		fn read(row: &Cue) -> Home {
			Home::parse(row.home.as_ref().expect("the row carries a home"))
				.expect("a home the box can read")
		}
		fn refused(row: &Cue) -> String {
			Cue::parse(&row.to_json().to_string())
				.err()
				.unwrap_or_else(|| panic!("'{}' is no cue", row.verb))
		}
		/// A verb with no record and no kind — what a `release` may carry.
		fn bare(verb: &str, at: u64) -> Cue {
			let mut row = cue(verb, at, "phone");
			row.record = None;
			row.kind = None;
			row
		}

		let mut reel = session(
			"reel:ferry",
			vec![
				Item { kind: "raster".into(), ..item("babab_dabab", "Windward") },
				item("babab_dabad", "Slack Tide"),
			],
			1,
		);
		reel.kind = "reel".into();
		reel.title = "The ferry".into();
		let reel_wire = serde_json::to_value(&reel).unwrap_or(Value::Null);

		// a note on a fridge: the record, the kind the hand believed, the words
		let mut list = cue("pin", 5, "phone");
		list.home = Some(json!({"record": "babab_dabab", "kind": "note", "title": "Shopping"}));
		let said = Cue::parse(&list.to_json().to_string()).unwrap();
		assert_eq!(said.verb, "pin");
		assert_eq!(
			read(&said),
			Home::Record { record: "babab_dabab".into(), kind: "note".into(), title: "Shopping".into() }
		);
		assert_eq!(
			said.to_json()["home"],
			json!({"record": "babab_dabab", "kind": "note", "title": "Shopping"}),
			"the pin rides the row's own field, exactly as a hand wrote it"
		);

		// a photo frame: the reel round-trips item by item, kinds and all
		let mut frame = cue("pin", 6, "phone");
		frame.home = Some(json!({"session": reel_wire.clone()}));
		let said = Cue::parse(&frame.to_json().to_string()).unwrap();
		assert_eq!(read(&said), Home::Reel { session: reel.clone() }, "the whole reel round-trips");

		// pinning the gear is unpinning: the one word that says nothing is pinned
		let mut gear = cue("pin", 7, "phone");
		gear.home = Some(json!("gear"));
		let said = Cue::parse(&gear.to_json().to_string()).unwrap();
		assert_eq!(read(&said), Home::Gear);
		assert_eq!(said.to_json()["home"], json!("gear"), "the gear is one word, not an empty pin");

		// a pin with no home pins nothing at all
		let err = refused(&cue("pin", 5, "phone"));
		assert!(err.contains("A pin carries the home"), "{err}");

		// a pin holds one thing: both a record and a session is neither
		let mut both = cue("pin", 5, "phone");
		both.home = Some(json!({"record": "babab_dabab", "session": reel_wire.clone()}));
		assert!(refused(&both).contains("not both"));
		// a blank record is a pin to nothing, and so is an empty pin
		let mut blank = cue("pin", 5, "phone");
		blank.home = Some(json!({"record": "  "}));
		assert!(refused(&blank).contains("the record it holds"));
		let mut empty = cue("pin", 5, "phone");
		empty.home = Some(json!({}));
		assert!(refused(&empty).contains("the record it holds"));

		// a pinned reel is a session like any other: it stands on one of its items,
		// and the session's own sentence comes through
		let mut nowhere = reel.clone();
		nowhere.index = 2;
		let mut bad = cue("pin", 5, "phone");
		bad.home = Some(json!({"session": serde_json::to_value(&nowhere).unwrap_or(Value::Null)}));
		assert!(refused(&bad).contains("nowhere"), "{}", refused(&bad));

		// a release carries nothing: who, when, and the home the screen already has
		let said = Cue::parse(&bare("release", 8).to_json().to_string()).unwrap();
		assert_eq!(said.verb, "release");
		assert_eq!(said.home, None, "a release need not restate the home");
		let mut restated = bare("release", 8);
		restated.home = Some(json!("gear"));
		assert_eq!(
			read(&Cue::parse(&restated.to_json().to_string()).unwrap()),
			Home::Gear,
			"the hand's row may restate the home in force"
		);
		for carried in [
			Cue { record: Some("babab_dabab".into()), ..bare("release", 8) },
			Cue { session: Some(reel.clone()), ..bare("release", 8) },
			Cue { present: Some("babab_dabab".into()), ..bare("release", 8) },
			Cue { position: Some(31.0), ..bare("release", 8) },
		] {
			assert!(refused(&carried).contains("carries nothing"), "{carried:?}");
		}
	}

	/// **A home rides the echo** (`docs/vidni.md` §7.5): the stage says what the
	/// screen goes back to — the gear, a record or a reel — and the box reads it with
	/// the same sentences it reads a cue's home with, so a screen cannot report a home
	/// no hand could have pinned.
	#[test]
	fn a_home_rides_the_echo() {
		let mut reel = session(
			"reel:ferry",
			vec![item("babab_dabab", "Windward"), item("babab_dabad", "Slack Tide")],
			0,
		);
		reel.kind = "reel".into();
		let reel = serde_json::to_value(&reel).unwrap_or(Value::Null);

		for home in [
			json!("gear"),
			json!({"record": "babab_dabab", "kind": "raster", "title": "The wall"}),
			json!({"session": reel.clone()}),
		] {
			let raw = json!({"at": 5, "home": home, "position": 0, "duration": 0, "playing": false});
			let said = Stage::parse(&raw.to_string()).unwrap_or_else(|err| panic!("{home}: {err}"));
			assert_eq!(said.home.as_ref(), Some(&home), "the echo keeps the home it reported");
			// and back out to the wire: `to_json` says the same home a cue would carry
			let again = Stage::parse(&said.to_json().to_string()).unwrap();
			assert_eq!(again.home.as_ref(), Some(&home));
			assert_eq!(again.to_json()["home"], home);
		}

		// a home no hand could have pinned is refused, not drawn
		for (home, wanted) in [
			(json!({"record": "", "session": reel.clone()}), "not both"),
			(json!("mantelpiece"), "is not a home"),
			(json!(7), "A home is the gear"),
		] {
			let raw = json!({"at": 5, "home": home, "position": 0, "duration": 0, "playing": false});
			let err = Stage::parse(&raw.to_string()).err().unwrap_or_else(|| panic!("{home} is no home"));
			assert!(err.contains(wanted), "{home}: {err}");
		}
	}

	/// **Authority expires** (`docs/vidni.md` §7.4): the hand that wrote the last
	/// intent holds the screen for thirty minutes and not a millisecond longer. It
	/// is the box's judgement of the row's own `at` — no clock of a hand's — so a
	/// hand whose page session died still holds it; the edge is the no-fight: at
	/// exactly thirty minutes any hand may take the screen without a word.
	#[test]
	fn authority_expires_after_thirty_minutes() {
		assert_eq!(AUTHORITY_MS, 1_800_000, "thirty minutes, in the file's own ms");
		let held = cue("play", 1_000, "phone");
		assert!(held.held_at(1_000), "the hand that just spoke holds the screen");
		assert!(held.held_at(1_000 + AUTHORITY_MS - 1), "…and right up to the edge");
		assert!(!held.held_at(1_000 + AUTHORITY_MS), "at thirty minutes it is any hand's");
		assert!(!held.held_at(1_000 + AUTHORITY_MS * 2), "and after it, nobody's by right");
		// a row whose clock is ahead of the box's is skew, and skew is not a takeover
		assert!(held.held_at(995), "a box clock behind the row hands nobody the screen");
	}

	/// **A cue older than two minutes is not a cue** (`docs/vidni.md` §7.6), and the
	/// boundary is exact: two minutes old is stale, two minutes less a millisecond
	/// is not. It is judged where the act would happen — the screen's own clock
	/// against the row's own `at` — and a row whose clock is ahead of the reader's
	/// is skew, never age.
	#[test]
	fn a_cue_older_than_two_minutes_is_not_a_cue() {
		assert_eq!(CUE_STALE_MS, 120_000, "two minutes, in the file's own ms");
		let row = cue("play", 1_000_000, "hahad_bodok");
		assert!(!row.stale(1_000_000), "the instant it was said, a cue is a cue");
		assert!(!row.stale(1_000_000 + CUE_STALE_MS - 1), "one millisecond short of two minutes it is still one");
		assert!(row.stale(1_000_000 + CUE_STALE_MS), "at exactly two minutes it is stale");
		assert!(row.stale(1_000_000 + 10 * CUE_STALE_MS), "a ten-minute-old cast is no cast");
		assert!(!row.stale(1_000_000 - 60_000), "a clock ahead of the row's is skew, not age");
	}

	/// **The row that stands is the row judged** (`docs/vidni.md` §7.6): an old cue
	/// is not obeyed, and a later fresh one replaces it — so a screen waking to the
	/// second is handed the second, and the stale row it replaced is never a second
	/// answer waiting behind it.
	#[test]
	fn a_later_fresh_cue_replaces_an_old_one() {
		let mut cues = Cues::default();
		assert!(cues.apply("tv", cue("play", 1_000_000, "phone")));
		let old = 1_000_000 + CUE_STALE_MS;
		assert!(cues.fresh("tv", old).is_none(), "two minutes later there is no cue to obey");
		assert_eq!(cues.get("tv").unwrap().verb, "play", "…though the hand's row still stands, and is authority (§7.4)");

		assert!(cues.apply("tv", cue("pause", old, "tablet")));
		let fresh = cues.fresh("tv", old).expect("a later fresh row is a cue again");
		assert_eq!((fresh.verb.as_str(), fresh.from.as_str()), ("pause", "tablet"));
		assert!(cues.fresh("tv", old + CUE_STALE_MS).is_none(), "and it ages like any other");
		assert!(cues.fresh("nobody", old).is_none(), "a device nobody spoke to has no cue");
	}

	/// **The echo's `error` is a closed word** (`docs/vidni.md` §7.6): a refused
	/// thing's name, never a stack — the two the tree already speaks, and a sentence
	/// for anything else.
	#[test]
	fn the_echoes_error_is_a_closed_word() {
		let row = |error: &str| {
			Stage::parse(
				&json!({"at": 5, "position": 0.0, "duration": 0.0, "playing": false, "error": error})
					.to_string(),
			)
		};
		for word in ERRORS {
			let said = row(word).unwrap_or_else(|err| panic!("{word}: {err}"));
			assert_eq!(said.error.as_deref(), Some(word), "the echo keeps the word it reported");
			assert_eq!(said.to_json()["error"], json!(word));
		}
		let why = row("TypeError: cannot read properties of undefined").unwrap_err();
		assert!(why.contains("one of") && why.contains("media"), "a stack is not a reason: {why}");
		// absent is the ordinary screen: an echoing screen with nothing wrong
		let quiet = Stage::parse(&json!({"at": 5, "position": 0.0, "duration": 0.0, "playing": false}).to_string()).unwrap();
		assert!(quiet.error.is_none());
	}

	/// **A row from the future is a device whose clock is wrong, and the box says
	/// so** (`docs/vidni.md` §7.6): the same two-minute window the stale edge uses,
	/// because a row ahead of the box's clock can never be superseded by
	/// [`Cue::later_than`] — accepting one would freeze the device's row and answer
	/// every later press with the standing one, silently.
	#[test]
	fn a_row_more_than_two_minutes_ahead_is_refused_by_name() {
		let now = 1_000_000;
		assert!(ahead_of_the_box(now, now).is_none(), "now is not ahead");
		assert!(ahead_of_the_box(now + 2_000, now).is_none(), "a couple of seconds is jitter");
		assert!(ahead_of_the_box(now + CUE_STALE_MS, now).is_none(), "the edge itself stands");
		let why = ahead_of_the_box(now + CUE_STALE_MS + 1, now)
			.expect("a millisecond past the edge is a device whose clock is wrong");
		assert!(why.contains("ahead of the box"), "{why}");
		let why = ahead_of_the_box(now + 3_600_000, now).expect("an hour is an hour");
		assert!(why.contains("3600 s ahead"), "the sentence names the skew: {why}");
		assert!(why.contains("at most 120 s"), "and the window: {why}");
	}

	/// **Neither map is an archive** (§7.1): a `stage` row the picker could no
	/// longer list, and a `cue` row nothing can obey or hold by, are dropped by the
	/// next write — a private-mode browser minting a device id a load cannot grow
	/// the box forever. Both windows carry the skew a write arm allows, so pruning
	/// never takes a row a reader could still want.
	#[test]
	fn neither_map_keeps_a_row_nothing_reads() {
		let t = 10_000_000;
		let mut stages = Cues::default();
		for (i, device) in ["a", "b", "c"].iter().enumerate() {
			assert!(stages.stage_set(device, stage(t + i as u64, 0.0, false)));
		}
		// a newer screen — one a reload minted — drops the three the picker would
		// no longer list (past the fresh window plus the skew a write may carry)
		let newer = t + STAGE_FRESH_MS + CUE_STALE_MS + 10;
		assert!(stages.stage_set("d", stage(newer, 0.0, false)));
		assert_eq!(stages.counts(), (1, 0), "one fresh screen and none of the old ones");
		assert!(stages.stage("d").is_some());
		assert!(stages.up(newer).iter().all(|(device, _)| *device == "d"));

		// a row the picker would still list survives a screen whose own clock is
		// the whole skew allowance ahead: the window is fresh plus that skew
		let mut stages = Cues::default();
		assert!(stages.stage_set("slow", stage(t, 0.0, false)));
		assert!(stages.stage_set("fast", stage(t + CUE_STALE_MS, 0.0, false)));
		assert!(stages.stage("slow").is_some(), "a fast echo must not prune a row up(now) lists");

		// cues: kept while obeyable or authority, dropped past both windows
		let mut cues = Cues::default();
		assert!(cues.apply("a", cue("play", t, "phone")));
		assert!(cues.apply("b", cue("play", t + AUTHORITY_MS + 60_000, "phone")));
		assert!(
			cues.get("a").is_some(),
			"a row 31 minutes old to this write may still be authority on the box's clock"
		);
		assert!(cues.apply("c", cue("play", t + CUE_STALE_MS + AUTHORITY_MS + 1, "phone")));
		assert!(cues.get("a").is_none(), "past both windows nothing reads it");
		assert!(cues.get("b").is_some());
		assert_eq!(cues.counts(), (0, 2), "the two a reader may still want, and no more");
	}
}
