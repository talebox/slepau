//! **The room's state** — `stage/{device}` — and the one intent beside it,
//! `pose/{device}` (`docs/vidni.md` §7.1).
//!
//! The wire is **state, not verbs**. A screen's row says what the room *is*: the
//! `name` a hand gave it (§7.4), the `idle` it falls back to (§7.5), the `bed` it
//! plays through, the `show` up over the bed (§7.3), the `pose` the device holds
//! (§7.10) and the `error` it last refused something with (§7.6). Every write is
//! an **act** — `{at, by, …only the groups it changes}` — and the groups are
//! `bed`, `show`, `idle` and `name`.
//!
//! **The merge rule, and it is the whole law** ([`Cues::apply`]). The box applies
//! each named group **wholesale**, replaces that group's stored copy, and
//! remembers **that group's own `at`**. An act whose `at` is older than a group's
//! stored `at` loses **for that group alone** and touches nothing else; an act
//! naming two groups lands whole, so a reader never sees a new song under a dead
//! picture; and a redelivered act is idempotent — same `at`, same words, the same
//! row — which is the whole of what replaced §7.2.1's execution-key dance. There
//! are no verbs here, so nothing is *executed* and nothing can be executed twice.
//!
//! **A list is a reference, never a copy.** A `bed` names its album's or
//! playlist's own key (`{kind, source}`) and a `show` names a reel's
//! (`{kind: "reel", source}`); the list itself — its items, their titles, their
//! artists — stays with the service that owns it (kurji, rilti). The box
//! therefore holds no catalogue and bounds no item count: it cannot say what item
//! three of an album is, and that is the point — one copy of a list, at the end
//! that owns it, so a hand's bar cannot be drawn from a stale copy the box kept.
//!
//! **`pose` is not a room state.** A hand asking a device to become a hand says
//! so on a row of its own, `pose/{device}` = `{word, at, by}` — the one intent
//! left on the wire, later wins by `(at, by)` — and the device answers by writing
//! its own `pose` word onto its own row. A refusal is not a row verb either: a
//! device that cannot draw what it is told does not apply it and says why in
//! [`ERRORS`]' own word on its row, and a hand reads that.
//!
//! **Neither row is a record.** They never enter the graph, the journal or a
//! backup, and nothing replicates them: they are the live word about a room, and
//! a box that restarted owes nobody a replay (a screen re-echoes on boot and a
//! hand re-casts). `DBData` — the shape a backup and a pool snapshot carry —
//! deliberately has no field for either, and [`DB::stage_act`]/[`DB::pose_apply`]
//! touch one map and nothing else.
//!
//! **The picker is the fresh rows and nothing else** ([`Cues::up`], judged by
//! [`STAGE_FRESH_MS`]), and a write pings the **roster** only when that list's
//! answer moved ([`StageWrite`]): the device set, a `name`, `playing` or `idle`.
//! **Neither map is an archive** ([`Cues::apply`]'s prune): a row nothing could
//! list, and a pose nothing could obey or hold by, are dropped by the next write
//! — a private-mode browser minting a device id a load cannot grow the box
//! forever. Both windows carry the skew a write arm allows ([`clock_skew`]),
//! so pruning never takes a row a reader could still want.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::DB;

/// **The three pose words** a `pose/{device}` row may carry (`docs/vidni.md` §1,
/// §7.10): the member's word for this device, and nothing else. The resolution
/// table is Rust's own (`core::vidni`); this is only the wire's closed
/// vocabulary — a word outside it is refused where the row is parsed, so the
/// vocabulary is closed on both sides.
pub const POSE_WORDS: [&str; 3] = ["auto", "screen", "hand"];

/// **How long a `stage` row is fresh**, ms. A screen's own beat ([`STAGE_BEAT_MS`])
/// keeps it fresh; three beats are a screen that went away, and a picker that
/// still offered it would be offering a black rectangle.
pub const STAGE_FRESH_MS: u64 = 45_000;

/// **How often a screen beats its own row**, ms — one beat for a playing screen
/// and an idle one alike (`web/apps/talebox/cue.js::STAGE_BEAT_MS`). The one
/// number both sides share.
///
/// **The wire carries samples for liveness; the page carries the clock**: a bed's
/// `position` is the element's reading at the row's own `at`, and a hand's bar
/// ticks between beats on its own arithmetic (`web/apps/talebox/session.js::bar_at`).
/// The beat's one job is to keep a screen provably up inside [`STAGE_FRESH_MS`].
pub const STAGE_BEAT_MS: u64 = 15_000;

/// **How old a row may be and still be state a woken screen adopts**, ms
/// (`docs/vidni.md` §7.6): a screen that wakes takes the room as it stands rather
/// than starting a ten-minute-old film to an empty room. Two minutes — long
/// enough that a cast a rebooting screen (or a dropped socket, §2) missed is
/// still the room's, short enough that nobody comes home to something nobody
/// started this hour.
///
/// It is one law with two ends, and they are not two judges: the **screen**
/// judges at adopt-time (`Stage::stale`, `web/apps/talebox/cue.js::stale`),
/// because that is the only moment the room is drawn; the box carries the same
/// number and the same edge ([`Cues::fresh`]), so a window is never spelled
/// twice. The box keeps a row past it while the hand that wrote it still holds
/// the screen (§7.4, [`AUTHORITY_MS`]), and prunes it once nothing can read it.
pub const CUE_STALE_MS: u64 = 2 * 60 * 1000;

/// **The closed set of words a row's `error` may carry** (`docs/vidni.md` §7.6) —
/// a refused thing's *name*, never a stack. Both are words the tree already
/// speaks:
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
/// owed. An **empty** `error` is the ordinary row: nothing to say.
pub const ERRORS: [&str; 2] = ["media", "unknown"];

/// **How long a hand's authority lasts**, ms (`docs/vidni.md` §7.4): 30 minutes
/// after the last act, any hand may take the screen without a fight. It is the
/// box's own judgement of the `at` on the row it already holds, not a clock a
/// hand keeps — a row outlives the page session a hand's timer dies with. The
/// box's use of the number is [`Cues::apply`]'s prune: a row is kept while it
/// can still be obeyed ([`CUE_STALE_MS`]) or held by ([`AUTHORITY_MS`]), and
/// dropped after both.
pub const AUTHORITY_MS: u64 = 30 * 60 * 1000;

/// **A clock more than [`CUE_STALE_MS`] away from the box's is a refusal, and the
/// guard is symmetric** — the box's own end of the skew both readers already
/// clamp (`Stage::stale`, `Stage::held_at`). A group's merge clock only ever
/// moves forward, so a row from the future could never be superseded and one
/// device an hour fast would freeze its own row while every later act answered
/// `Ok` with the row that stood — silently, because a losing act is not a
/// refusal.
///
/// A clock *behind* the box is the same silence the other way: a device ten
/// minutes slow still sees its own echoes land (its group clocks are
/// consistent), but [`Cues::up`] judges the row by its own `at`, so the screen
/// never appears in any picker; and on boot the client's `stale()` branch sends
/// it to its idle instead of the room it was playing. So a row an hour behind
/// is refused in the same sentence, naming the skew, because fixing the clock
/// is the repair. An act a couple of seconds either way is ordinary jitter and
/// stands; the *within*-window rule — a stale act loses for its group alone
/// ([`Cues::land`]) — is untouched.
///
/// Both write arms (an act at `stage/{device}` and a `pose/{device}` ask) ask
/// this before storing one.
pub fn clock_skew(at: u64, now: u64) -> Option<String> {
	if at > now.saturating_add(CUE_STALE_MS) {
		let ahead = at - now;
		return Some(format!(
			"This device's clock is {} s ahead of the box; a row may stand at most {} s ahead. Fix its clock and send again.",
			ahead.div_ceil(1000),
			CUE_STALE_MS / 1000
		));
	}
	if now > at.saturating_add(CUE_STALE_MS) {
		let behind = now - at;
		return Some(format!(
			"This device's clock is {} s behind the box; a row may stand at most {} s behind. Fix its clock and send again.",
			behind.div_ceil(1000),
			CUE_STALE_MS / 1000
		));
	}
	None
}

/// The one word the gear is said with (`docs/vidni.md` §7.5) — an `idle` that
/// pins nothing.
fn gear() -> Value { Value::String("gear".into()) }

/// **What a screen's `idle` is** (`docs/vidni.md` §7.5): what it shows at rest.
/// The gear — nothing pinned — a **list** it plays through (a photo frame's reel,
/// named by its owner's key) or **one record** (a fridge's shopping list, a
/// frame's one picture). A pin is *what a screen does when nobody is casting*,
/// nothing more.
///
/// The wire is [`Idle::parse`]'s and [`Idle::to_json`]'s — three shapes, one word
/// and two objects — because the refusal sentences are what a hand reads when it
/// writes one wrong.
#[derive(Clone, Debug, PartialEq)]
pub enum Idle {
	/// Nothing pinned: the screen's own nothing.
	Gear,
	/// A pin to a list, by the key its owner resolves (`{kind, source}`).
	List { kind: String, source: String },
	/// A pin to one record: a note (a fridge's list), a picture (a frame).
	Record { record: String, kind: String },
}

impl Idle {
	/// The idle a JSON value claims to be — **refused in a sentence** when it is
	/// not one. A pin holds exactly one thing, a list or a record and never both;
	/// the list is a **reference** (`kind`, `source`) and never a copy, so a value
	/// carrying its own `items` is stripped of them rather than trusted — the box
	/// has no catalogue to check them against, and a pin's truth is its owner's.
	pub fn parse(value: &Value) -> Result<Idle, String> {
		match value {
			Value::String(word) if word == "gear" => Ok(Idle::Gear),
			Value::String(word) => Err(format!(
				"'{word}' is not an idle; a screen's idle is the gear or a pin."
			)),
			Value::Object(pin) => {
				let word = |key: &str| {
					pin
						.get(key)
						.and_then(Value::as_str)
						.unwrap_or("")
						.trim()
						.to_owned()
				};
				let (record, source, kind) = (word("record"), word("source"), word("kind"));
				if !record.is_empty() && !source.is_empty() {
					return Err("A pin is a list (kind + source) or a record, not both.".into());
				}
				if !record.is_empty() {
					return Ok(Idle::Record { record, kind });
				}
				if !source.is_empty() {
					if kind.is_empty() {
						return Err("A pinned list says what kind of list it is ('kind') and the key its owner resolves ('source').".into());
					}
					return Ok(Idle::List { kind, source });
				}
				Err(
					"A pin carries the record it holds ('record') or the list it plays ('source', with its 'kind')."
						.into(),
				)
			},
			_ => Err(
				"An idle is the gear, a list {kind, source} or a record {record, kind?}.".into(),
			),
		}
	}

	/// The idle as the JSON the wire carries: the gear as the one word, a list as
	/// `{kind, source}`, a record as `{record, kind?}` — the field's absence
	/// rather than an empty word, so a reader never has to tell `""` from nothing.
	pub fn to_json(&self) -> Value {
		match self {
			Idle::Gear => gear(),
			Idle::List { kind, source } => {
				let mut pin = Map::new();
				pin.insert("kind".into(), Value::String(kind.clone()));
				pin.insert("source".into(), Value::String(source.clone()));
				Value::Object(pin)
			},
			Idle::Record { record, kind } => {
				let mut pin = Map::new();
				pin.insert("record".into(), Value::String(record.clone()));
				if !kind.is_empty() {
					pin.insert("kind".into(), Value::String(kind.clone()));
				}
				Value::Object(pin)
			},
		}
	}
}

/// **What is playing through a screen** (`docs/vidni.md` §7.1): the list it is on
/// (or the one record it holds) and the **device's own clock** — `position`,
/// `duration`, `playing` are the element's readings, and the device is their one
/// writer. `at` is the clock act's own time, so a bar knows what second the
/// sample belongs to.
///
/// The list is a **reference**: `kind` (`album` | `playlist`) and `source` are
/// the key its owner resolves, and the box holds no items — it never says what
/// track 4 is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bed {
	/// The list's kind (`album` | `playlist`); absent with `source` means the bed
	/// is a lone record.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub kind: String,
	/// The list's key, resolved by **its own owner** (kurji's album key, rilti's
	/// playlist key).
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub source: String,
	/// A lone record's id — no list at all.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub record: String,
	/// Which item of the list.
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
	/// The clock act's own time, ms.
	#[serde(default)]
	pub at: u64,
}

impl Bed {
	/// A bed is a place a strip can draw, or it is refused in a sentence: a
	/// position or a duration that is not a finite, non-negative number would
	/// draw `NaN:NaN`, and a bed that names a list and a lone record at once is
	/// one nobody can resolve.
	pub fn validate(&self) -> Result<(), String> {
		if !self.position.is_finite() || self.position < 0.0 {
			return Err(format!(
				"A bed's position is seconds, and this one is {}",
				self.position
			));
		}
		if !self.duration.is_finite() || self.duration < 0.0 {
			return Err(format!(
				"A bed's duration is seconds, and this one is {}",
				self.duration
			));
		}
		if !self.source.is_empty() && !self.record.is_empty() {
			return Err("A bed is a list (kind + source) or a lone record, not both.".into());
		}
		if !self.source.is_empty() && self.kind.is_empty() {
			return Err(
				"A bed on a list says what kind of list it is ('kind': album | playlist) and the key its owner resolves ('source')."
					.into(),
			);
		}
		Ok(())
	}
}

/// **The list a `show` steps through** (`docs/vidni.md` §7.3): a reel, named by a
/// key its own owner resolves. The items stay where they live.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct List {
	/// `reel` — a slideshow, one item at a time. The one kind a show has today.
	#[serde(default)]
	pub kind: String,
	/// The list's key, resolved by its owner.
	#[serde(default)]
	pub source: String,
}

/// **What is SHOWN over the bed** (`docs/vidni.md` §7.3): one record (a note, a
/// picture, a film) or a reel of them, its own index, a film's clock, and — while
/// a stepped list's item is up — its `until`. `at` is the act's own time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Show {
	/// A single record's id.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub record: String,
	/// The kind the writer believed (`note` | `raster` | `video`…): **a hint,
	/// never the truth** (§4) — the screen draws by the record's own probe.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub kind: String,
	/// A slideshow's list, by reference.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub list: Option<List>,
	/// Which item of the list is up.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub index: Option<u64>,
	/// A film's clock, seconds — the device's own reading.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub position: Option<f64>,
	/// A film's length, seconds.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub duration: Option<f64>,
	/// A film's `playing` — the device writes it.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub playing: Option<bool>,
	/// The act's own time, ms.
	#[serde(default)]
	pub at: u64,
	/// When the item that is up is due to move on — **only while a stepped
	/// list's item is up**. A cast has no end by itself.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub until: Option<u64>,
}

impl Show {
	/// A show is one thing: a record **or** a list, and a reel is the one kind of
	/// list a show has. A film's clock is seconds like a bed's.
	pub fn validate(&self) -> Result<(), String> {
		if !self.record.is_empty() && self.list.is_some() {
			return Err("A show is a record or a list, not both.".into());
		}
		if self.record.is_empty() && self.list.is_none() {
			return Err("A show names the record it shows ('record') or the list it steps through ('list').".into());
		}
		if let Some(list) = &self.list {
			if list.kind != "reel" {
				return Err(format!(
					"A show's list is a reel ('kind': 'reel'), not '{}'.",
					list.kind
				));
			}
			if list.source.trim().is_empty() {
				return Err("A reel says the key its owner resolves ('source').".into());
			}
		}
		for (field, value) in [("position", self.position), ("duration", self.duration)] {
			if let Some(secs) = value.filter(|secs| !secs.is_finite() || *secs < 0.0) {
				return Err(format!(
					"A show's {field} is seconds, and this one is {secs}."
				));
			}
		}
		if let Some(until) = self.until.filter(|until| *until < self.at) {
			return Err(format!(
				"A show that ends before it began: at {}, until {until}.",
				self.at
			));
		}
		Ok(())
	}
}

/// **A patch at the bed** (`docs/vidni.md` §7.2): the fields an act names, and
/// nothing else — so a `skip` is `{index, position, playing}` and the list it is
/// skipping inside of keeps its `kind`, its `source` and its `duration`. A field
/// named as **`null` is cleared** (a lone record becomes a list by naming
/// `source` and `record: null` in one act), and a field the patch does not name
/// is not touched at all.
///
/// A patch that names every field *is* a wholesale replacement, which is what a
/// device's beat and a `load` are — the box keeps no second path for them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BedPatch {
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub kind: Option<Option<String>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub source: Option<Option<String>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub record: Option<Option<String>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub index: Option<Option<u64>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub position: Option<Option<f64>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub duration: Option<Option<f64>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub playing: Option<Option<bool>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub at: Option<Option<u64>>,
}

/// **A patch at the show** (`docs/vidni.md` §7.2, §7.3), the same rule as
/// [`BedPatch`]: a hand's `present` names a `record` and a `kind` and nothing
/// else, and a reel's own `index` arrives on its own. `list: null` steps back
/// from a slideshow to one record.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShowPatch {
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub record: Option<Option<String>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub kind: Option<Option<String>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub list: Option<Option<List>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub index: Option<Option<u64>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub position: Option<Option<f64>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub duration: Option<Option<f64>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub playing: Option<Option<bool>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub at: Option<Option<u64>>,
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub until: Option<Option<u64>>,
}

/// `"field": null` and `"field"` absent are two different words — `Option<Option<…>>`
/// keeps them apart (absent is "leave it", null is "clear it"), and this is the
/// deserializer that does it.
fn patch<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
	D: serde::Deserializer<'de>,
	T: Deserialize<'de>,
{
	Ok(Some(Option::<T>::deserialize(deserializer)?))
}

impl BedPatch {
	/// Fold the patch into the bed that stands: a named field is set, a field named
	/// `null` is cleared to the bed's own "nothing" (an empty word, a zero), and a
	/// field the patch does not name keeps what it had.
	fn onto(&self, bed: &mut Bed) {
		if let Some(kind) = &self.kind {
			bed.kind = kind.clone().unwrap_or_default();
		}
		if let Some(source) = &self.source {
			bed.source = source.clone().unwrap_or_default();
		}
		if let Some(record) = &self.record {
			bed.record = record.clone().unwrap_or_default();
		}
		if let Some(index) = self.index {
			bed.index = index.unwrap_or_default();
		}
		if let Some(position) = self.position {
			bed.position = position.unwrap_or_default();
		}
		if let Some(duration) = self.duration {
			bed.duration = duration.unwrap_or_default();
		}
		if let Some(playing) = self.playing {
			bed.playing = playing.unwrap_or_default();
		}
		if let Some(at) = self.at {
			bed.at = at.unwrap_or_default();
		}
	}

	/// The seconds a patch names are real seconds: a strip that drew `NaN:NaN`
	/// would be worse than a screen that said nothing.
	fn validate(&self) -> Result<(), String> {
		for (field, value) in [("position", self.position), ("duration", self.duration)] {
			if let Some(secs) = value
				.flatten()
				.filter(|secs| !secs.is_finite() || *secs < 0.0)
			{
				return Err(format!(
					"A bed's {field} is seconds, and this one is {secs}"
				));
			}
		}
		Ok(())
	}
}

impl ShowPatch {
	/// Fold the patch into the show that stands, by [`BedPatch::onto`]'s rule.
	fn onto(&self, show: &mut Show) {
		if let Some(record) = &self.record {
			show.record = record.clone().unwrap_or_default();
		}
		if let Some(kind) = &self.kind {
			show.kind = kind.clone().unwrap_or_default();
		}
		if let Some(list) = &self.list {
			show.list = list.clone();
		}
		if let Some(index) = self.index {
			show.index = index;
		}
		if let Some(position) = self.position {
			show.position = position;
		}
		if let Some(duration) = self.duration {
			show.duration = duration;
		}
		if let Some(playing) = self.playing {
			show.playing = playing;
		}
		if let Some(at) = self.at {
			show.at = at.unwrap_or_default();
		}
		if let Some(until) = self.until {
			show.until = until;
		}
	}

	/// A film's clock is seconds, like a bed's.
	fn validate(&self) -> Result<(), String> {
		for (field, value) in [("position", self.position), ("duration", self.duration)] {
			if let Some(secs) = value
				.flatten()
				.filter(|secs| !secs.is_finite() || *secs < 0.0)
			{
				return Err(format!(
					"A show's {field} is seconds, and this one is {secs}."
				));
			}
		}
		Ok(())
	}
}

/// **One act at a screen** — `{at, by, …only the groups it changes}`
/// (`docs/vidni.md` §7.1). The groups are `bed`, `show`, `idle` and `name`; the
/// two facts only a device can know, its `pose` (§7.10) and its `error` (§7.6),
/// ride the same row when the device writes it.
///
/// **`bed` and `show` are patches**, not whole values: a field the act does not
/// name keeps what it had, and a field it names as `null` is cleared (§7.2).
/// `show: null` — the group itself — is "nothing up". A group that is **absent**
/// is not changed at all; `name: null` (or `""`) is a screen with no name again;
/// `error: ""` is nothing to say.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Act {
	/// The author's own clock, ms since the epoch — what each group's merge is
	/// judged by.
	pub at: u64,
	/// Who wrote it: the device that echoed, or the hand's id.
	pub by: String,
	/// The screen's name, a hand's word (§7.4). `null` or blank clears it.
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub name: Option<Option<String>>,
	/// What the screen shows at rest (§7.5), whole: an idle is one of three shapes,
	/// so there is nothing to patch field by field.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub idle: Option<Value>,
	/// The bed, as a patch.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub bed: Option<BedPatch>,
	/// The show, as a patch. `null` is "nothing up", which is a change like any
	/// other.
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub show: Option<Option<ShowPatch>>,
	/// §7.10's word the device holds — the device's own to write, one of
	/// [`POSE_WORDS`]. `null` is the field's absence.
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub pose: Option<Option<String>>,
	/// A refusal's name, one of [`ERRORS`]; `""` or `null` is "nothing wrong".
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub error: Option<Option<String>>,
}

impl Act {
	/// Does this act carry `group`? An act names only the groups it changes
	/// (`docs/vidni.md` §7.1), so these are the only groups a landing can speak
	/// for — the hand label in [`Cues::apply`] must not name a group an earlier
	/// act wrote in the same millisecond.
	fn names(&self, group: Group) -> bool {
		match group {
			Group::Name => self.name.is_some(),
			Group::Idle => self.idle.is_some(),
			Group::Bed => self.bed.is_some(),
			Group::Show => self.show.is_some(),
			Group::Pose => self.pose.is_some(),
			Group::Error => self.error.is_some(),
		}
	}

	/// The act a `value` claims to be — **refused in a sentence** when it is not
	/// one, and normalised as it is read: a group's own `at` that a writer left
	/// off is the act's `at` (a clock is never zero), and an `idle` is stored as
	/// the shape [`Idle`] reads rather than the words it arrived in.
	pub fn parse(raw: &str) -> Result<Self, String> {
		let mut act: Act = serde_json::from_str(raw).map_err(|err| {
			format!("An act is {{at, by, bed?, show?, idle?, name?, pose?, error?}}: {err}")
		})?;
		let at = act.at;
		if at == 0 {
			return Err("An act carries its own clock ('at'), and it is not zero.".into());
		}
		if act.by.trim().is_empty() {
			return Err("An act names who wrote it ('by').".into());
		}
		// **There are no verbs**: an act that names no group is a row asking for
		// nothing, and storing it would make a room out of a word.
		if act.name.is_none()
			&& act.idle.is_none()
			&& act.bed.is_none()
			&& act.show.is_none()
			&& act.pose.is_none()
			&& act.error.is_none()
		{
			return Err(
				"An act changes at least one of bed, show, idle or name; this one changes none — the wire is state, not verbs."
					.into(),
			);
		}
		if let Some(idle) = &act.idle {
			act.idle = Some(Idle::parse(idle)?.to_json());
		}
		if let Some(bed) = &act.bed {
			bed.validate()?;
		}
		if let Some(Some(show)) = &act.show {
			show.validate()?;
		}
		// **§7.10's closed vocabulary**, and the device's own word: a hand only
		// asks (on `pose/{device}`), and the row carries the word the device took.
		if let Some(word) = act
			.pose
			.as_ref()
			.and_then(|word| word.as_deref())
			.filter(|word| !POSE_WORDS.contains(word))
		{
			return Err(format!(
				"'{}' is not a pose; a pose is one of {}",
				word,
				POSE_WORDS.join(" | ")
			));
		}
		// **§7.6's closed vocabulary**: a refused thing's name, never a stack.
		if let Some(error) = act
			.error
			.as_ref()
			.and_then(|word| word.as_deref())
			.filter(|word| !word.is_empty() && !ERRORS.contains(word))
		{
			return Err(format!(
				"An act's error is one of {} (or empty for none) — a refused thing's name, never a stack; this one is '{error}'.",
				ERRORS.join(" | ")
			));
		}
		Ok(act)
	}

	/// The act as a JSON value, for the reply a write gets back.
	pub fn to_json(&self) -> Value { serde_json::to_value(self).unwrap_or(Value::Null) }
}

/// **One screen's row**, exactly as it rides the wire (`docs/vidni.md` §7.1):
/// `{at, by, name?, idle, bed, show, pose?, error?}`. It is the room's state, so
/// a reader takes it whole; `bed`'s `position`/`duration`/`playing` are the
/// device's readings at `bed.at`, and a hand's bar ticks between them on the
/// page's own arithmetic.
///
/// **The row's own `at`/`by` are the last act's, and they are not authority.**
/// Each group's writer is the box's own record ([`Cues::writ`], [`Cues::hand`]),
/// because a device's beat is an act too and would otherwise sign every row it
/// keeps alive. **Who may write what is a client rule, not this box's**: the box
/// merges what it is told and remembers who told it, so a device that echoes a
/// group it does not own (`show`, `idle`) will overwrite a hand's act with its
/// own older idea of it — a beat names the bed it is playing and no more.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stage {
	/// The last act's own clock, ms since the epoch — what freshness is judged by.
	pub at: u64,
	/// Who wrote the last act.
	#[serde(default)]
	pub by: String,
	/// The name a hand gave it (§7.4) — a hand's word, on the screen's row
	/// because the row is what the picker and the room read.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub name: Option<String>,
	/// What the screen shows at rest (§7.5) — the gear, a list or a record.
	#[serde(default = "gear")]
	pub idle: Value,
	/// What is playing through it.
	#[serde(default)]
	pub bed: Bed,
	/// What is up over the bed. `null` is nothing up, and it is said by the
	/// field being there — a reader never has to tell absence from silence.
	#[serde(default)]
	pub show: Option<Show>,
	/// §7.10's word the device holds.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub pose: Option<String>,
	/// A refusal's name (§7.6), absent when nothing went wrong.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub error: Option<String>,
}

impl Default for Stage {
	fn default() -> Self {
		Stage {
			at: 0,
			by: String::new(),
			name: None,
			idle: gear(),
			bed: Bed::default(),
			show: None,
			pose: None,
			error: None,
		}
	}
}

impl Stage {
	/// **Is this row too old to be the state a screen adopts at `now`?**
	/// (`docs/vidni.md` §7.6) — the screen's own question when it wakes, and the
	/// box's when it is asked ([`Cues::fresh`]). The boundary is exact and is a
	/// cell: at [`CUE_STALE_MS`] old it is stale, one millisecond short is not.
	/// `saturating_sub` because a row whose clock is *ahead* of the reader's is
	/// skew, and skew is not age — the same clamp [`Cues::held_at`] uses.
	pub fn stale(&self, now: u64) -> bool { now.saturating_sub(self.at) >= CUE_STALE_MS }

	/// Is anything on this screen playing — the bed, or a film up over it? The
	/// fact the picker draws, and the one a clock tick cannot change.
	pub fn playing(&self) -> bool {
		self.bed.playing || self.show.as_ref().and_then(|s| s.playing).unwrap_or(false)
	}

	/// The row as a JSON value, for the reply a write gets back.
	pub fn to_json(&self) -> Value { serde_json::to_value(self).unwrap_or(Value::Null) }
}

/// **One hand asking a device to become a hand** — `pose/{device}` =
/// `{word, at, by}` (`docs/vidni.md` §7.10), the one intent left on the wire. A
/// hand only asks; the named device writes its own `pose` word onto its row when
/// it hears this one, which is where the rest of the room reads it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
	/// One of [`POSE_WORDS`].
	pub word: String,
	/// The asker's own clock, ms.
	pub at: u64,
	/// The hand that asked.
	#[serde(default)]
	pub by: String,
}

impl Pose {
	/// The row a value claims to be — refused in a sentence when it is not one.
	pub fn parse(raw: &str) -> Result<Self, String> {
		let pose: Pose = serde_json::from_str(raw)
			.map_err(|err| format!("A pose is {{word, at, by}}: {err}"))?;
		if !POSE_WORDS.contains(&pose.word.as_str()) {
			return Err(format!(
				"'{}' is not a pose; a pose is one of {}",
				pose.word,
				POSE_WORDS.join(" | ")
			));
		}
		if pose.at == 0 {
			return Err("A pose carries the asker's clock ('at'), and it is not zero.".into());
		}
		if pose.by.trim().is_empty() {
			return Err("A pose names the hand that asked ('by').".into());
		}
		Ok(pose)
	}

	/// **Later wins, by `(at, by)`** — the device id breaks an equal second, so
	/// two hands asking in one millisecond fold to the one that sorts later
	/// rather than to whichever message arrived last.
	pub fn later_than(&self, held: &Pose) -> bool {
		(self.at, &self.by) > (held.at, &held.by)
	}
}

/// **What one write did** (`docs/vidni.md` §7.1). The row pings when it moved;
/// the **roster** (`stage`, the list a picker draws) is pinged only when its
/// answer changed, because a position tick cannot change it and a hand that
/// re-read the whole list every beat was reading for the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageWrite {
	/// The stored row moved — a group landed with a word that differs from the
	/// one that stood, or the device appeared in the map at all. A redelivered act
	/// does not move it, and is therefore silent.
	pub applied: bool,
	/// The picker's list changed — a screen appeared in it (or came back inside
	/// [`STAGE_FRESH_MS`]), or one already in it changed its `name`, `playing` or
	/// `idle`. A tick of the clock, a seek, a new item or a `show` does not: none
	/// of those is drawn by the picker.
	pub listed: bool,
}

/// **What one listed screen contributes to the picker's answer** — the device,
/// its `name`, whether it is `playing`, and its `idle`. `at`, the bed's clock, the
/// index, the record and the `show` all move on a position-only write, and none
/// of them is a change a picker draws.
pub type ListedRow = (String, Option<String>, bool, Value);

/// **The merge clock of one group** (`docs/vidni.md` §7.2) — the `at` of the last
/// act that landed on it, **and the author who wrote it**. Both are stored per
/// group and neither is on the wire: the row carries one `at`/`by`, and a row's
/// `by` is whoever wrote last, which after one beat is the device itself.
///
/// `at == 0` is "nothing has ever been said about this group", and an act's `at`
/// is never zero, so the first act about a group always lands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Writ {
	pub at: u64,
	pub by: String,
}

impl Writ {
	/// Is this a group nobody has written?
	pub fn quiet(&self) -> bool { self.at == 0 }
}

/// **Which group a reader is asking about** (`docs/vidni.md` §7.1) — the four an
/// act names, and the device's own two words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
	Name,
	Idle,
	Bed,
	Show,
	Pose,
	Error,
}

impl Group {
	/// Every group, for a reader that has to ask about all of them ([`Cues::hand`]).
	pub const ALL: [Group; 6] = [
		Group::Name,
		Group::Idle,
		Group::Bed,
		Group::Show,
		Group::Pose,
		Group::Error,
	];
}

/// **The six groups' merge clocks**, one [`Writ`] each — the box's own record of
/// which word stands and whose it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Writes {
	name: Writ,
	idle: Writ,
	bed: Writ,
	show: Writ,
	pose: Writ,
	error: Writ,
}

impl Writes {
	fn of(&self, group: Group) -> &Writ {
		match group {
			Group::Name => &self.name,
			Group::Idle => &self.idle,
			Group::Bed => &self.bed,
			Group::Show => &self.show,
			Group::Pose => &self.pose,
			Group::Error => &self.error,
		}
	}
}

/// **One screen as the box holds it**: the row a reader is handed, the merge
/// clocks beside it, and **the last act a hand wrote** — the newest act whose
/// author is not the device itself, with the group it named (§7.4). Only the row
/// is the wire.
#[derive(Clone, Debug, Default, PartialEq)]
struct Held {
	stage: Stage,
	writes: Writes,
	hand: Option<(Group, Writ)>,
}

impl DB {
	/// **One screen's row** — what a hand's strip reads, and what the picker
	/// lists.
	pub fn stage(&self, device: &str) -> Option<&Stage> { self.cues.stage(device) }

	/// **Fold one act in**, group by group, and answer what moved
	/// ([`StageWrite`]) — the write arm pings the row off `applied` and the
	/// roster off `listed`, not off the clock. A patch that would leave a group
	/// nobody could draw is refused here, with the row untouched.
	pub fn stage_act(&mut self, device: &str, act: Act) -> Result<StageWrite, String> {
		self.cues.apply(device, act)
	}

	/// **Who last wrote one group, and when** (§7.2) — the box's own per-group
	/// record, which is where a picker's `held by` is read from now that the row's
	/// `by` is the last act's (a device's beat signs itself).
	pub fn writ(&self, device: &str, group: Group) -> Option<&Writ> {
		self.cues.writ(device, group)
	}

	/// **The group a hand last wrote at this device** (§7.4).
	pub fn hand(&self, device: &str) -> Option<(Group, &Writ)> { self.cues.hand(device) }

	/// **Does a hand still hold this screen at `now`?** (§7.4) — judged on the
	/// group the hand last wrote, not on the row's last act.
	pub fn held_at(&self, device: &str, now: u64) -> bool { self.cues.held_at(device, now) }

	/// **One pose ask** — the row a device reads to learn it should become a hand.
	pub fn pose(&self, device: &str) -> Option<&Pose> { self.cues.pose(device) }

	/// **Fold a hand's pose ask in**, answering whether it was the later word
	/// ([`Pose::later_than`]). A losing ask is not a refusal: the loser is handed
	/// the row that won.
	pub fn pose_apply(&mut self, device: &str, pose: Pose) -> bool {
		self.cues.pose_apply(device, pose)
	}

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

/// Every screen's row and every pose ask the box holds: one map each, and the
/// last word per device in each. **Two maps and not one** is the whole fix
/// (`docs/vidni.md` §7.1): a write to either can only ever reach its own map, so
/// a hand's ask cannot land on a room's state.
#[derive(Default)]
pub struct Cues {
	stages: BTreeMap<String, Held>,
	poses: BTreeMap<String, Pose>,
}

impl Cues {
	/// **One group lands**: the act's `(at, by)` is not behind the group's stored
	/// `(at, by)`, so the clock moves to it — with the author who wrote it — and
	/// the caller's next value is stored. Ordering by the pair, not by `at`
	/// alone, is the rule the merge is documented with: two writers in one
	/// millisecond fold to the one that sorts later by its hand, whichever
	/// message arrived first (`Pose::later_than` is the same law). The whole of
	/// the merge rule is this function, called once per group an act names: a
	/// stale act loses for the groups it names and touches nothing else. The
	/// loser is neither told nor paged — it is handed the row that won.
	fn land<T>(writ: &mut Writ, at: u64, by: &str, group: &mut T, next: T) -> bool {
		if (at, by) < (writ.at, writ.by.as_str()) {
			return false;
		}
		*writ = Writ {
			at,
			by: by.to_owned(),
		};
		*group = next;
		true
	}

	/// The row this device last wrote.
	pub fn stage(&self, device: &str) -> Option<&Stage> {
		self.stages.get(device).map(|held| &held.stage)
	}

	/// **Who last wrote one group, and when** (`docs/vidni.md` §7.2) — the box's own
	/// record, kept per group because a row's `by` is whoever wrote last and after
	/// one beat that is the device itself. `None` for a group nobody has written.
	pub fn writ(&self, device: &str, group: Group) -> Option<&Writ> {
		self
			.stages
			.get(device)
			.map(|held| held.writes.of(group))
			.filter(|writ| !writ.quiet())
	}

	/// **The group a hand last wrote at this device** (§7.4): the last act whose
	/// author was *not* the device itself, and the group it named (the last of
	/// them, when it named several). `None` when only the device has spoken — a
	/// beat is not a hand's act, and the row's own `by` cannot tell the two apart.
	pub fn hand(&self, device: &str) -> Option<(Group, &Writ)> {
		self
			.stages
			.get(device)
			.and_then(|held| held.hand.as_ref())
			.map(|(group, writ)| (*group, writ))
	}

	/// **Does a hand still hold this screen at `now`?** (§7.4) — judged on the group
	/// the hand last wrote, [`AUTHORITY_MS`] after it was written; from then on any
	/// hand may take the screen without a fight. `saturating_sub` because a row
	/// whose clock is ahead of the box's is skew, and skew is not a takeover.
	pub fn held_at(&self, device: &str, now: u64) -> bool {
		self
			.hand(device)
			.is_some_and(|(_, writ)| now.saturating_sub(writ.at) < AUTHORITY_MS)
	}

	/// **Fold one act in** — the merge rule, in one place.
	///
	/// Each group the act names lands when the act's `(at, by)` is not behind that
	/// group's stored `(at, by)` — equal is a redelivery, and the same words make
	/// the same row — and a group it does not name is not touched at all. `bed` and `show`
	/// land as **patches**: a field the act names is set, a field it names as `null`
	/// is cleared, a field it leaves alone keeps what it had. So a `skip` keeps the
	/// list it is skipping inside of, a stale act loses for the groups it names and
	/// nothing else, an act naming two groups lands whole, and a redelivered act
	/// changes nothing — which is what [`StageWrite::applied`] says, and why it is a
	/// comparison of the row rather than a flag per group.
	///
	/// The row's own `at`/`by` are the last act's, and move only when something did:
	/// an act that lost every group it named carries no news. A patch that merges
	/// into a group nobody could draw (a show with neither a record nor a list) is
	/// **refused**, and the box keeps the row it had.
	pub fn apply(&mut self, device: &str, act: Act) -> Result<StageWrite, String> {
		// The picker's answer is judged at the incoming act's own clock: that is
		// the moment the box is being told about, and it is the same `now` every
		// reader of this write would use (`up` lists by the row's own `at`).
		let now = act.at;
		let before = self.listed(now);
		let existed = self.stages.contains_key(device);
		// Worked on a copy: a patch that cannot be merged leaves the box exactly as
		// it was, and a group that loses is never even checked.
		let mut held = self.stages.get(device).cloned().unwrap_or_default();
		let stood = held.stage.clone();
		let at = act.at;
		let by = act.by.as_str();
		let mut landed = false;

		if let Some(name) = &act.name {
			let name = name.clone().filter(|name| !name.trim().is_empty());
			landed |= Self::land(&mut held.writes.name, at, by, &mut held.stage.name, name);
		}
		if let Some(idle) = &act.idle {
			landed |= Self::land(
				&mut held.writes.idle,
				at,
				by,
				&mut held.stage.idle,
				idle.clone(),
			);
		}
		if let Some(bed) = &act.bed
			&& at >= held.writes.bed.at
		{
			let mut next = held.stage.bed.clone();
			bed.onto(&mut next);
			// A group's own clock is the act's, unless the patch names one: a
			// patch that moves a position without a sample of its own would
			// otherwise leave a bar extrapolating from the old second.
			next.at = bed.at.flatten().unwrap_or(at);
			next.validate()?;
			landed |= Self::land(&mut held.writes.bed, at, by, &mut held.stage.bed, next);
		}
		if let Some(show) = &act.show
			&& at >= held.writes.show.at
		{
			let next = match show {
				None => None,
				Some(patch) => {
					let mut next = held.stage.show.clone().unwrap_or_default();
					patch.onto(&mut next);
					next.at = patch.at.flatten().unwrap_or(at);
					Some(next)
				},
			};
			if let Some(next) = &next {
				next.validate()?;
			}
			landed |= Self::land(&mut held.writes.show, at, by, &mut held.stage.show, next);
		}
		if let Some(pose) = &act.pose {
			landed |= Self::land(
				&mut held.writes.pose,
				at,
				by,
				&mut held.stage.pose,
				pose.clone(),
			);
		}
		if let Some(error) = &act.error {
			let error = error.clone().filter(|word| !word.is_empty());
			landed |= Self::land(&mut held.writes.error, at, by, &mut held.stage.error, error);
		}
		if !landed {
			return Ok(StageWrite {
				applied: false,
				listed: false,
			});
		}

		// **A row nothing could list is not kept** (§7.1): judged against this
		// act's own clock, plus the skew the write arm already allows
		// ([`clock_skew`]), so a fast screen cannot prune a row `up(now)`
		// would still list. A browser minting a fresh device id a load therefore
		// grows the map by a few minutes' reloads, not by every reload ever.
		let window = STAGE_FRESH_MS + CUE_STALE_MS;
		self
			.stages
			.retain(|_, held| at.saturating_sub(held.stage.at) <= window);

		let applied = !existed || held.stage != stood;
		if applied {
			held.stage.at = at;
			held.stage.by = act.by.clone();
		}
		// **The hand's own last act** (§7.4): the groups that landed are the ones
		// whose clock is this act's, and an act by anyone but the device is what a
		// picker's `held by` and its thirty minutes are about.
		if by != device {
			// **Only the groups this act carried** — not the whole set: two
			// hand acts in one millisecond leave several groups stamped with
			// the same `(at, by)`, and a search over all of them labels the
			// newest act with a group an earlier one wrote.
			let named = Group::ALL.iter().copied().rfind(|group| {
				let writ = held.writes.of(*group);
				act.names(*group) && writ.at == at && writ.by == by
			});
			if let Some(group) = named {
				held.hand = Some((group, Writ {
					at,
					by: by.to_owned(),
				}));
			}
		}
		self.stages.insert(device.to_owned(), held);
		Ok(StageWrite {
			applied,
			listed: applied && before != self.listed(now),
		})
	}

	/// **The row a screen may adopt at `now`** (`docs/vidni.md` §7.6): the row
	/// that stands, unless it is too old to say what the room is
	/// ([`Stage::stale`]). A later act replaces an older group by
	/// [`Cues::apply`]'s own law, so this is the standing row and nothing else.
	pub fn fresh(&self, device: &str, now: u64) -> Option<&Stage> {
		self.stage(device).filter(|stage| !stage.stale(now))
	}

	/// The pose ask this device last heard.
	pub fn pose(&self, device: &str) -> Option<&Pose> { self.poses.get(device) }

	/// **Fold a hand's pose ask in**: keep it when it is later than what stood,
	/// and answer whether it was kept. A losing ask is not an error — the asker is
	/// handed the row that won instead.
	pub fn pose_apply(&mut self, device: &str, pose: Pose) -> bool {
		match self.poses.get(device) {
			Some(held) if !pose.later_than(held) => false,
			_ => {
				// **A row nothing could obey or hold by is not kept** (§7.6, §7.4):
				// the window is [`Stage::stale`]'s edge plus [`AUTHORITY_MS`], plus the
				// skew [`clock_skew`] allows, so a row any reader could still
				// want is never pruned.
				let window = CUE_STALE_MS + AUTHORITY_MS;
				self
					.poses
					.retain(|_, held| pose.at.saturating_sub(held.at) <= window);
				self.poses.insert(device.to_owned(), pose);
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
			.filter(|(_, held)| now.saturating_sub(held.stage.at) <= STAGE_FRESH_MS)
			.map(|(device, held)| {
				let stage = &held.stage;
				(
					device.clone(),
					stage.name.clone(),
					stage.playing(),
					stage.idle.clone(),
				)
			})
			.collect();
		rows.sort_by(|a, b| a.0.cmp(&b.0));
		rows
	}

	/// **The screens that are up, right now**: rows whose own `at` is fresh
	/// ([`STAGE_FRESH_MS`]), newest first. This is the picker's whole directory —
	/// there is no other device list on the box, and a `pose` row is a hand's ask,
	/// never a screen saying it is up (`docs/vidni.md` §7.1, §7.4).
	pub fn up(&self, now: u64) -> Vec<(&str, &Stage)> {
		let mut rows: Vec<(&str, &Stage)> = self
			.stages
			.iter()
			.filter(|(_, held)| now.saturating_sub(held.stage.at) <= STAGE_FRESH_MS)
			.map(|(device, held)| (device.as_str(), &held.stage))
			.collect();
		rows.sort_by_key(|(_, stage)| std::cmp::Reverse(stage.at));
		rows
	}

	/// How many rows of each kind the box holds, for the "is this a record?"
	/// tests — neither row may leak into a listing.
	#[cfg(test)]
	pub fn counts(&self) -> (usize, usize) { (self.stages.len(), self.poses.len()) }
}
#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	/// A patch naming every field of a bed on an album — what a device's beat and
	/// a `load` send, and what the box calls a wholesale replacement.
	fn bed(at: u64, position: f64, playing: bool) -> BedPatch {
		BedPatch {
			kind: Some(Some("album".into())),
			source: Some(Some("[\"Mira Vane\",\"Night Ferry\"]".into())),
			record: Some(None),
			index: Some(Some(1)),
			position: Some(Some(position)),
			duration: Some(Some(242.0)),
			playing: Some(Some(playing)),
			at: Some(Some(at)),
		}
	}

	/// A bed on one record, as a patch (the list's two fields cleared).
	fn lone(record: &str, at: u64) -> BedPatch {
		BedPatch {
			record: Some(Some(record.into())),
			kind: Some(None),
			source: Some(None),
			playing: Some(Some(true)),
			at: Some(Some(at)),
			..BedPatch::default()
		}
	}

	/// An act that names nothing yet — the base every cell builds its own on.
	fn act(at: u64, by: &str) -> Act {
		Act {
			at,
			by: by.into(),
			name: None,
			idle: None,
			bed: None,
			show: None,
			pose: None,
			error: None,
		}
	}

	/// An act read back off the wire, as the socket arm reads one.
	fn round(at: &Act) -> Result<Act, String> {
		Act::parse(&serde_json::to_string(at).unwrap_or_default())
	}

	/// A hand's `skip`: three fields of the bed, and nothing else — the shape the
	/// amendment is about.
	fn skip(at: u64, by: &str, index: u64) -> Act {
		Act {
			bed: Some(BedPatch {
				index: Some(Some(index)),
				position: Some(Some(0.0)),
				playing: Some(Some(true)),
				..BedPatch::default()
			}),
			..act(at, by)
		}
	}

	/// A hand's `present`: one record up over the bed.
	fn present(at: u64, by: &str, record: &str, kind: &str) -> Act {
		Act {
			show: Some(Some(ShowPatch {
				record: Some(Some(record.into())),
				kind: Some(Some(kind.into())),
				at: Some(Some(at)),
				..ShowPatch::default()
			})),
			..act(at, by)
		}
	}

	/// **The wire is state, and an act names only the groups it changes**
	/// (`docs/vidni.md` §7.1): `skip` is a few fields of a bed, `present` a
	/// `show`, `load` one act naming both — no verb anywhere in any of them.
	#[test]
	fn an_act_names_only_the_groups_it_changes() {
		let said = round(&skip(5, "phone", 2)).unwrap();
		assert_eq!(said.bed.as_ref().unwrap().index, Some(Some(2)));
		assert!(said.show.is_none(), "a skip says nothing about what is up");
		assert!(
			said.name.is_none() && said.idle.is_none(),
			"…nor about the name or the idle"
		);

		// the wire carries exactly those groups, no verb and no room for one
		let wire = said.to_json();
		assert_eq!(wire["bed"]["index"], json!(2));
		assert!(wire.get("verb").is_none(), "there are no verbs: {wire}");
		assert!(
			wire["bed"].get("kind").is_none(),
			"a field the patch does not name is not written: {wire}"
		);
		assert!(wire.get("show").is_none(), "{wire}");

		// `show: null` is a *change* — nothing up — and says so on the wire
		let down = Act {
			show: Some(None),
			..act(6, "phone")
		};
		assert_eq!(
			round(&down).unwrap().show,
			Some(None),
			"null survives the wire as null"
		);
		assert_eq!(down.to_json()["show"], Value::Null);

		// a name, and its clearing
		let named = Act {
			name: Some(Some("Kitchen".into())),
			..act(7, "phone")
		};
		assert_eq!(
			round(&named).unwrap().name,
			Some(Some("Kitchen".into())),
			"a name rides its own group"
		);
		let blank = Act {
			name: Some(Some("  ".into())),
			..act(8, "phone")
		};
		let mut cues = Cues::default();
		cues.apply("tv", act(8, "phone")).unwrap();
		cues.apply("tv", named).unwrap();
		assert_eq!(cues.stage("tv").unwrap().name.as_deref(), Some("Kitchen"));
		cues.apply("tv", blank).unwrap();
		assert_eq!(
			cues.stage("tv").unwrap().name,
			None,
			"a blank name is a screen with none"
		);
		// …and `null` is the same word, said the other way
		assert!(
			cues
				.apply("tv", Act {
					name: Some(Some("Kitchen".into())),
					..act(9, "phone")
				})
				.unwrap()
				.applied
		);
		assert!(
			cues
				.apply("tv", Act {
					name: Some(None),
					..act(10, "phone")
				})
				.unwrap()
				.applied
		);
		assert_eq!(
			cues.stage("tv").unwrap().name,
			None,
			"`name: null` un-names"
		);

		// a row that names nothing is not an act: there are no verbs to fall back on
		let why = Act::parse(r#"{"at":5,"by":"phone"}"#).unwrap_err();
		assert!(why.contains("state, not verbs"), "{why}");
		for gone in [
			"play", "pause", "skip", "load", "present", "dismiss", "pin", "release", "refused",
		] {
			let why = Act::parse(&json!({"at": 5, "by": "phone", "verb": gone}).to_string())
				.unwrap_err();
			assert!(
				why.contains("state, not verbs"),
				"'{gone}' is no longer a word: {why}"
			);
		}
	}

	/// **A patch leaves the fields it does not name** (`docs/vidni.md` §7.2) — the
	/// amendment that made the wire a patch and not a wholesale write. A `skip`
	/// moves the item and the clock and keeps the list it is skipping inside of; a
	/// `pause` keeps the list too; and a `null` clears exactly the one field named.
	#[test]
	fn a_patch_leaves_the_fields_it_does_not_name() {
		let mut cues = Cues::default();
		cues
			.apply("tv", Act {
				bed: Some(bed(1_000, 12.5, true)),
				..act(1_000, "tv")
			})
			.unwrap();
		let whole = cues.stage("tv").unwrap().bed.clone();
		assert_eq!(whole.kind, "album");
		assert_eq!(whole.duration, 242.0);

		// **the amendment's own example**: a hand's skip names three fields
		assert!(cues.apply("tv", skip(1_001, "phone", 2)).unwrap().applied);
		let held = cues.stage("tv").unwrap().bed.clone();
		assert_eq!(
			(held.index, held.position, held.playing),
			(2, 0.0, true),
			"the skip landed"
		);
		assert_eq!(
			held.kind, "album",
			"the list's kind is still the one that stood"
		);
		assert_eq!(
			held.source, "[\"Mira Vane\",\"Night Ferry\"]",
			"…and its key"
		);
		assert_eq!(held.duration, 242.0, "…and the item's length");
		assert_eq!(
			held.record, "",
			"a bed on a list still names no lone record"
		);
		assert_eq!(
			held.at, 1_001,
			"and the group's clock is the act that moved it"
		);

		// a pause is `{playing, position}` and leaves the list standing too
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(BedPatch {
						playing: Some(Some(false)),
						position: Some(Some(61.5)),
						..BedPatch::default()
					}),
					..act(1_002, "phone")
				})
				.unwrap()
				.applied
		);
		let held = cues.stage("tv").unwrap().bed.clone();
		assert_eq!((held.playing, held.position), (false, 61.5));
		assert_eq!(
			(held.index, held.source.as_str()),
			(2, "[\"Mira Vane\",\"Night Ferry\"]"),
			"the list is untouched"
		);
		assert_eq!(held.duration, 242.0);

		// **a lone record becomes a list**: `record: null`, its inverse clears the key
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(lone("babab_dabab", 1_003)),
					..act(1_003, "phone")
				})
				.unwrap()
				.applied
		);
		let held = cues.stage("tv").unwrap().bed.clone();
		assert_eq!(
			(held.record.as_str(), held.source.as_str()),
			("babab_dabab", ""),
			"one record, no list"
		);
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(BedPatch {
						record: Some(None),
						source: Some(Some("playlist:night".into())),
						kind: Some(Some("playlist".into())),
						..BedPatch::default()
					}),
					..act(1_004, "phone")
				})
				.unwrap()
				.applied
		);
		let held = cues.stage("tv").unwrap().bed.clone();
		assert_eq!(
			(held.record.as_str(), held.source.as_str()),
			("", "playlist:night"),
			"`record: null` is a list"
		);
		assert_eq!(held.kind, "playlist");
		// …and its inverse
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(BedPatch {
						record: Some(Some("babab_daccc".into())),
						source: Some(None),
						..BedPatch::default()
					}),
					..act(1_005, "phone")
				})
				.unwrap()
				.applied
		);
		let held = cues.stage("tv").unwrap().bed.clone();
		assert_eq!(
			(held.record.as_str(), held.source.as_str()),
			("babab_daccc", ""),
			"`source: null` is a lone record"
		);

		// a show patches field by field the same way: a film's clock moves under it
		assert!(
			cues
				.apply("tv", present(1_006, "phone", "babab_dafilm", "video"))
				.unwrap()
				.applied
		);
		assert!(
			cues
				.apply("tv", Act {
					show: Some(Some(ShowPatch {
						position: Some(Some(31.5)),
						playing: Some(Some(true)),
						..ShowPatch::default()
					})),
					..act(1_007, "tv")
				})
				.unwrap()
				.applied
		);
		let show = cues.stage("tv").unwrap().show.clone().unwrap();
		assert_eq!(
			(show.position, show.playing),
			(Some(31.5), Some(true)),
			"the film's clock moved"
		);
		assert_eq!(
			show.record, "babab_dafilm",
			"…and what is up is what was up"
		);
		assert_eq!(show.kind, "video");

		// **a patch that leaves nothing a reader could draw is refused**, and the
		// row is exactly as it stood
		let why = cues
			.apply("tv", Act {
				show: Some(Some(ShowPatch {
					record: Some(None),
					..ShowPatch::default()
				})),
				..act(1_008, "phone")
			})
			.unwrap_err();
		assert!(why.contains("names the record it shows"), "{why}");
		assert_eq!(
			cues.stage("tv").unwrap().show.clone().unwrap().record,
			"babab_dafilm",
			"nothing moved"
		);
	}

	/// **A stale group loses alone** (`docs/vidni.md` §7.1): an act older than the
	/// group it names does not land — and it takes nothing else with it.
	#[test]
	fn a_stale_group_loses_alone() {
		let mut cues = Cues::default();
		let load = Act {
			bed: Some(bed(1_000, 0.0, true)),
			show: Some(None),
			..act(1_000, "phone")
		};
		assert!(cues.apply("tv", load).unwrap().applied);

		// a `present` at 999 — older than the row — loses for `show` and nothing else
		let stale = present(999, "tablet", "babab_daccc", "note");
		let wrote = cues.apply("tv", stale).unwrap();
		assert!(!wrote.applied, "nothing landed, so nothing moved");
		assert!(!wrote.listed);
		assert!(
			cues.stage("tv").unwrap().show.is_none(),
			"the show is exactly as it stood"
		);

		// a `skip` at 998 loses for `bed` alone, after a `present` at 1_001 landed
		assert!(
			cues
				.apply("tv", present(1_001, "tablet", "babab_daccc", "note"))
				.unwrap()
				.applied
		);
		let wrote = cues.apply("tv", skip(998, "phone", 3)).unwrap();
		assert!(!wrote.applied);
		let held = cues.stage("tv").unwrap();
		assert_eq!(held.bed.index, 1, "the bed kept its item");
		assert_eq!(
			held.show.as_ref().unwrap().record,
			"babab_daccc",
			"and the note is still up"
		);

		// an act newer for `bed` lands there and leaves the note alone
		assert!(cues.apply("tv", skip(1_002, "phone", 3)).unwrap().applied);
		let held = cues.stage("tv").unwrap();
		assert_eq!(held.bed.index, 3, "the hand's skip landed");
		assert_eq!(
			held.show.as_ref().unwrap().record,
			"babab_daccc",
			"and the note stayed up"
		);
		assert_eq!(held.at, 1_002, "the row is the last act's");
		assert_eq!(held.by, "phone");
	}

	/// **Two writers in one millisecond fold by `(at, by)`** — the rule the
	/// merge is documented with, and the one [`Pose::later_than`] already keeps.
	/// Arrival order is not an input: an act whose hand sorts earlier loses even
	/// when it arrived last, and the loser is handed the row that won (a losing
	/// act is not a refusal, and nothing is paged). The same hand at the same
	/// millisecond is a redelivery, and changes nothing.
	#[test]
	fn two_acts_in_one_millisecond_order_by_at_then_hand() {
		let mut cues = Cues::default();
		let t = 5_000;
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(bed(t, 0.0, true)),
					..act(t, "zoe")
				})
				.unwrap()
				.applied
		);
		// Amy's act is the same millisecond and arrived later, but her hand
		// sorts earlier — so it loses, rather than taking the row by arrival.
		let wrote = cues
			.apply("tv", Act {
				bed: Some(bed(t, 9.0, true)),
				..act(t, "amy")
			})
			.unwrap();
		assert!(!wrote.applied, "amy's act sorts earlier, so it loses");
		let held = cues.stage("tv").unwrap();
		assert_eq!(held.bed.position, 0.0, "zoe's bed still stands");
		assert_eq!(held.by, "zoe");

		// The same hand at the same millisecond is the same words again.
		let again = cues
			.apply("tv", Act {
				bed: Some(bed(t, 0.0, true)),
				..act(t, "zoe")
			})
			.unwrap();
		assert!(!again.applied, "a redelivery changes nothing");
	}

	/// **The hand label names a group its own act wrote.** Two hand acts in one
	/// millisecond are two writes: when the second names the `idle` alone, the
	/// label must say `Idle` — a search over every group carrying the same
	/// `(at, by)` would pick the highest-ordered one the *first* act wrote
	/// (`Bed`), and the picker's `held by` would name the wrong group. Authority
	/// is still by `at`; this is only the label.
	#[test]
	fn the_hand_label_names_the_group_its_own_act_wrote() {
		let mut cues = Cues::default();
		let t = 7_000;
		cues
			.apply("tv", Act {
				name: Some(Some("Kitchen".into())),
				bed: Some(bed(t, 0.0, true)),
				..act(t, "phone")
			})
			.unwrap();
		assert_eq!(
			cues.hand("tv").map(|(group, _)| group),
			Some(Group::Bed),
			"the first act named two groups; the label is the last of them"
		);

		// The same hand, the same millisecond, names the idle alone.
		cues
			.apply("tv", Act {
				idle: Some(json!("gear")),
				..act(t, "phone")
			})
			.unwrap();
		assert_eq!(
			cues
				.hand("tv")
				.map(|(group, writ)| (group, writ.at, writ.by.clone())),
			Some((Group::Idle, t, "phone".to_string())),
			"the label is the group this act wrote, not an older one's stamp"
		);
	}

	/// **An act naming two groups lands whole** (`docs/vidni.md` §7.1): a `load`
	/// is `{bed, show: null}` in one act, so a reader never sees a new song under
	/// a dead picture — and a half-landed act is impossible by construction.
	#[test]
	fn an_act_naming_two_groups_lands_whole() {
		let mut cues = Cues::default();
		cues
			.apply("tv", present(500, "phone", "babab_daccc", "note"))
			.unwrap();
		cues
			.apply("tv", Act {
				bed: Some(bed(500, 12.5, true)),
				..act(500, "phone")
			})
			.unwrap();
		assert!(
			cues.stage("tv").unwrap().show.is_some(),
			"a note is up over the bed"
		);

		// the load: both groups, one clock, one write
		let load = Act {
			bed: Some(bed(1_000, 0.0, true)),
			show: Some(None),
			..act(1_000, "tablet")
		};
		let wrote = cues.apply("tv", load.clone()).unwrap();
		assert!(wrote.applied);
		let held = cues.stage("tv").unwrap();
		assert_eq!(held.bed.source, "[\"Mira Vane\",\"Night Ferry\"]");
		assert_eq!((held.bed.position, held.bed.playing), (0.0, true));
		assert!(
			held.show.is_none(),
			"the note came down in the same breath as the new bed"
		);

		// and a `load` that names only its bed is a *bed* act: the note it does not
		// name is the note that stays (which is why the two-group act exists)
		assert!(
			cues
				.apply("tv", present(1_001, "phone", "babab_daccc", "note"))
				.unwrap()
				.applied
		);
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(bed(1_002, 3.0, true)),
					..act(1_002, "phone")
				})
				.unwrap()
				.applied
		);
		assert!(
			cues.stage("tv").unwrap().show.is_some(),
			"a bed-only act leaves the note up"
		);

		// the wire is one object: nothing about it is two writes glued together
		let wire = load.to_json();
		assert_eq!(wire["bed"]["position"], json!(0.0));
		assert_eq!(wire["show"], Value::Null);
	}

	/// **A redelivered act changes nothing** (`docs/vidni.md` §7.1 — this is where
	/// §7.2.1's at-most-once dance went): the same act twice is the same row, and
	/// the second is silent, so a re-subscribe or a focus re-read cannot move the
	/// room.
	#[test]
	fn a_redelivered_act_changes_nothing() {
		let mut cues = Cues::default();
		let one = skip(1_000, "phone", 4);
		assert!(cues.apply("tv", one.clone()).unwrap().applied);
		let stood = cues.stage("tv").unwrap().clone();

		let again = cues
			.apply("tv", Act::parse(&one.to_json().to_string()).unwrap())
			.unwrap();
		assert!(!again.applied, "the same words are not news");
		assert!(!again.listed);
		assert_eq!(
			cues.stage("tv").unwrap(),
			&stood,
			"and the row is the very same row"
		);

		// **the edge is the clock, not memory**: an act at the *same* millisecond with
		// different words is a second press, and it lands — the merge compares `at`,
		// so equality is a redelivery's shape and a same-millisecond race alike, and
		// the words are what tell them apart
		assert!(
			cues.apply("tv", skip(1_000, "tablet", 7)).unwrap().applied,
			"the same clock, another word"
		);
		assert_eq!(cues.stage("tv").unwrap().bed.index, 7);
		assert_eq!(
			cues.stage("tv").unwrap().by,
			"tablet",
			"and the row names who said it last"
		);
	}

	/// **The exact row on the wire** — the frozen shape of `stage/{device}`
	/// (`docs/vidni.md` §7.1), key by key, after one act that names every group.
	/// This is the cell to read when a client and the box stop agreeing: it is the
	/// only place the whole shape is written down as one object.
	#[test]
	fn the_row_is_the_frozen_shape() {
		let mut cues = Cues::default();
		let all = Act {
			at: 1_000,
			by: "hahad_bodok".into(),
			name: Some(Some("Kitchen".into())),
			idle: Some(json!({"kind": "reel", "source": "reel:ferry"})),
			bed: Some(bed(1_000, 12.5, true)),
			show: Some(Some(ShowPatch {
				record: Some(Some("babab_daccc".into())),
				kind: Some(Some("note".into())),
				at: Some(Some(1_000)),
				..ShowPatch::default()
			})),
			pose: Some(Some("screen".into())),
			error: Some(Some("media".into())),
		};
		assert!(cues.apply("tv", all).unwrap().applied);
		assert_eq!(
			cues.stage("tv").unwrap().to_json(),
			json!({
				"at": 1_000,
				"by": "hahad_bodok",
				"name": "Kitchen",
				"idle": {"kind": "reel", "source": "reel:ferry"},
				"bed": {
					"kind": "album",
					"source": "[\"Mira Vane\",\"Night Ferry\"]",
					"index": 1,
					"position": 12.5,
					"duration": 242.0,
					"playing": true,
					"at": 1_000,
				},
				"show": {"record": "babab_daccc", "kind": "note", "at": 1_000},
				"pose": "screen",
				"error": "media",
			})
		);

		// a resting screen is the same shape with the empty words said the one way:
		// no name, no pose, no error, the gear, a bed of nothing
		let mut quiet = Cues::default();
		quiet
			.apply("phone", Act {
				idle: Some(json!("gear")),
				..act(7, "phone")
			})
			.unwrap();
		assert_eq!(
			quiet.stage("phone").unwrap().to_json(),
			json!({
				"at": 7,
				"by": "phone",
				"idle": "gear",
				"bed": {"index": 0, "position": 0.0, "duration": 0.0, "playing": false, "at": 0},
				"show": null,
			})
		);
		// …and a bed on one record is the list's absence, said by leaving it off
		let mut one = Cues::default();
		one
			.apply("tv", Act {
				bed: Some(lone("babab_dabab", 9)),
				..act(9, "phone")
			})
			.unwrap();
		let wire = one.stage("tv").unwrap().to_json();
		assert_eq!(wire["bed"]["record"], "babab_dabab");
		assert!(
			wire["bed"].get("kind").is_none() && wire["bed"].get("source").is_none(),
			"no list, no key: {wire}"
		);
	}

	/// **A hand and a device hold different groups at the same time**
	/// (`docs/vidni.md` §7.1): the device owns the bed's clock and a hand owns what
	/// is shown over it, so a note stays up across the device's beats and a beat
	/// stays off the note's clock. This is the whole reason the row is groups.
	#[test]
	fn a_hand_and_a_device_hold_different_groups() {
		let mut cues = Cues::default();
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(bed(1_000, 12.0, true)),
					..act(1_000, "tv")
				})
				.unwrap()
				.applied
		);
		// a hand puts a note up at its own clock
		assert!(
			cues
				.apply("tv", present(1_001, "phone", "babab_daccc", "note"))
				.unwrap()
				.applied
		);
		// a late sample of the old bed loses to the bed that stands, and the note is
		// not its business either way
		assert!(
			!cues
				.apply("tv", Act {
					bed: Some(bed(999, 20.0, true)),
					..act(999, "tv")
				})
				.unwrap()
				.applied
		);
		let held = cues.stage("tv").unwrap();
		assert_eq!(held.bed.position, 12.0);
		assert_eq!(held.show.as_ref().unwrap().record, "babab_daccc");

		// the device's next beat lands on the bed and leaves the note exactly as it is
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(bed(1_002, 15.0, true)),
					..act(1_002, "tv")
				})
				.unwrap()
				.applied
		);
		let held = cues.stage("tv").unwrap();
		assert_eq!(
			(held.bed.position, held.bed.at),
			(15.0, 1_002),
			"the device's clock moved"
		);
		assert_eq!(
			held.show.as_ref().unwrap().at,
			1_001,
			"the note's own clock did not"
		);

		// and the hand's dismiss comes down over the bed, leaving the bed playing
		assert!(
			cues
				.apply("tv", Act {
					show: Some(None),
					..act(1_003, "phone")
				})
				.unwrap()
				.applied
		);
		let held = cues.stage("tv").unwrap();
		assert!(held.show.is_none());
		assert_eq!(
			(held.bed.position, held.bed.playing),
			(15.0, true),
			"the music kept playing under it"
		);

		// **and the box remembers who wrote each group** (§7.2), which the row's own
		// `by` cannot say: the last act was the hand's, but the beat before it was the
		// device's, and the bed is the device's group.
		assert_eq!(cues.writ("tv", Group::Show).unwrap().by, "phone");
		assert_eq!(cues.writ("tv", Group::Bed).unwrap().by, "tv");
		assert_eq!(cues.writ("tv", Group::Name), None, "a group nobody wrote");
	}

	/// **The picker's answer is the device and the facts a tick cannot change**
	/// (`docs/vidni.md` §7.1): the comparison a write makes before it pings the
	/// roster ([`StageWrite::listed`]). The device appearing, its `name`, its
	/// `playing` and its `idle` are the answer; a position, an index, a record and
	/// a `show` are not.
	#[test]
	fn the_pickers_answer_is_the_device_and_the_facts_a_tick_cannot_change() {
		let mut cues = Cues::default();
		let first = Act {
			bed: Some(bed(1_000, 0.0, true)),
			..act(1_000, "tv")
		};
		assert!(
			cues.apply("tv", first).unwrap().listed,
			"a screen appearing moves the list"
		);
		let before = cues.listed(1_000);
		assert_eq!(
			before,
			vec![("tv".into(), None, true, json!("gear"))],
			"the device, playing, the gear for an idle"
		);

		// a position tick: the row moves, the list does not
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(bed(2_000, 1.5, true)),
					..act(2_000, "tv")
				})
				.unwrap()
				.applied
		);
		assert_eq!(
			cues.listed(2_000),
			before,
			"a tick is not a picker's change"
		);

		// a show coming up is a row, not a list
		assert!(
			!cues
				.apply("tv", present(3_000, "phone", "babab_daccc", "note"))
				.unwrap()
				.listed
		);
		// playing is
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(bed(4_000, 1.5, false)),
					..act(4_000, "tv")
				})
				.unwrap()
				.listed
		);
		// a name is
		assert!(
			cues
				.apply("tv", Act {
					name: Some(Some("the kitchen".into())),
					..act(5_000, "phone")
				})
				.unwrap()
				.listed
		);
		let named = cues.listed(5_000);
		// an idle is
		let pinned = Act {
			idle: Some(json!({"record": "babab_dabab", "kind": "audio"})),
			..act(6_000, "phone")
		};
		assert!(cues.apply("tv", pinned).unwrap().listed);
		assert_ne!(cues.listed(6_000), named);

		// a film's playing is the screen playing, even with the bed stopped
		let film = Act {
			show: Some(Some(ShowPatch {
				record: Some(Some("babab_dafilm".into())),
				kind: Some(Some("video".into())),
				playing: Some(Some(true)),
				at: Some(Some(7_000)),
				..ShowPatch::default()
			})),
			..act(7_000, "tv")
		};
		assert!(
			cues.apply("tv", film).unwrap().listed,
			"a playing film is drawn by the picker too"
		);

		// and the list is a set: a device appearing, and no row past the window
		assert!(
			cues
				.apply("phone", Act {
					bed: Some(bed(7_000, 0.0, false)),
					..act(7_000, "phone")
				})
				.unwrap()
				.listed
		);
		assert_eq!(cues.listed(7_000).len(), 2, "a second screen appears");
		assert_eq!(
			cues.listed(7_000 + STAGE_FRESH_MS + 1),
			Vec::new(),
			"quiet past the window is not up"
		);
	}

	/// **The picker is the fresh rows and nothing else.**
	#[test]
	fn only_a_fresh_row_is_a_screen_that_is_up() {
		let mut cues = Cues::default();
		cues
			.apply("tv", Act {
				bed: Some(bed(1_000, 0.0, false)),
				..act(1_000, "tv")
			})
			.unwrap();
		// a pose ask against a device that never echoed is not a screen that is up
		cues.pose_apply("phone", Pose {
			word: "hand".into(),
			at: 2_000,
			by: "phone".into(),
		});
		let now = 1_000 + STAGE_FRESH_MS;
		let up = cues.up(now);
		assert_eq!(up.len(), 1, "one fresh row, and a pose is not a screen");
		assert_eq!(up[0].0, "tv");
		assert!(
			cues.up(now + 1).is_empty(),
			"past the window the screen is not offered"
		);
	}

	/// **A stale row drops out of the picker and hands the room to its idle** —
	/// the screen went quiet, so nothing says what it is doing; the row is still
	/// held while a hand may hold it by (§7.4, §7.6).
	#[test]
	fn a_stale_row_drops_out_and_is_held_while_it_is_authority() {
		let mut cues = Cues::default();
		cues
			.apply("tv", Act {
				bed: Some(bed(1_000, 0.0, true)),
				..act(1_000, "phone")
			})
			.unwrap();
		assert_eq!(cues.up(1_000 + STAGE_FRESH_MS).len(), 1);
		assert!(
			cues.up(1_000 + STAGE_FRESH_MS + 1).is_empty(),
			"the row went stale"
		);
		assert!(
			cues.stage("tv").is_some(),
			"…and the row is still there to be held by"
		);
		assert!(
			cues.fresh("tv", 1_000 + CUE_STALE_MS - 1).is_some(),
			"one millisecond short: a row to adopt"
		);
		assert!(
			cues.fresh("tv", 1_000 + CUE_STALE_MS).is_none(),
			"at two minutes it is not one"
		);
		assert!(
			cues.fresh("nobody", 1_000).is_none(),
			"a device nobody spoke about has no row"
		);
		assert_eq!(cues.counts(), (1, 0));
	}

	/// **An idle is the gear, a list or one record — and the list is a reference**
	/// (`docs/vidni.md` §7.5): a pin names the key its owner resolves, and the box
	/// stores no items of its own, so a pin carrying a catalogue is stripped to the
	/// key rather than trusted.
	#[test]
	fn an_idle_is_the_gear_a_list_or_a_record() {
		let read = |idle: Value| Idle::parse(&idle);
		assert_eq!(read(json!("gear")).unwrap(), Idle::Gear);
		assert_eq!(
			read(json!({"kind": "album", "source": "[\"Mira Vane\",\"Night Ferry\"]"}))
				.unwrap(),
			Idle::List {
				kind: "album".into(),
				source: "[\"Mira Vane\",\"Night Ferry\"]".into()
			}
		);
		assert_eq!(
			read(json!({"record": "babab_dabab", "kind": "note"})).unwrap(),
			Idle::Record {
				record: "babab_dabab".into(),
				kind: "note".into()
			}
		);
		// a pinned reel and an album are the same shape: a key, resolved by its owner
		for kind in ["reel", "playlist", "album"] {
			let pin = json!({"kind": kind, "source": "playlist:night"});
			assert_eq!(read(pin.clone()).unwrap(), Idle::List {
				kind: kind.into(),
				source: "playlist:night".into()
			});
		}

		// **a list is a reference**: items on a pin are not the box's to keep
		let fat = json!({"kind": "reel", "source": "reel:ferry",
			"items": [{"id": "babab_dabab", "title": "Windward"}, {"id": "babab_dabad"}]});
		let said = Idle::parse(&fat).expect("the key is what the pin is");
		assert_eq!(said, Idle::List {
			kind: "reel".into(),
			source: "reel:ferry".into()
		});
		assert!(
			!said.to_json().to_string().contains("items"),
			"the catalogue stays with its owner"
		);

		// a pin holds one thing; and a word that is not one is refused by name
		for (pin, wanted) in [
			(
				json!({"record": "babab_dabab", "source": "reel:ferry"}),
				"not both",
			),
			(json!({}), "the record it holds"),
			(json!({"source": "  "}), "the record it holds"),
			(json!({"source": "reel:ferry"}), "what kind of list"),
			(json!("mantelpiece"), "is not an idle"),
			(json!(7), "An idle is the gear"),
		] {
			let err = read(pin.clone())
				.err()
				.unwrap_or_else(|| panic!("{pin} is no idle"));
			assert!(err.contains(wanted), "{pin}: {err}");
		}

		// and it rides an act, validated and normalised, and the row keeps it
		let mut cues = Cues::default();
		let pinned = Act {
			idle: Some(json!({"record": "babab_dabab", "kind": "note"})),
			..act(1_000, "phone")
		};
		assert!(cues.apply("tv", pinned).unwrap().applied);
		assert_eq!(
			cues.stage("tv").unwrap().idle,
			json!({"record": "babab_dabab", "kind": "note"})
		);
		// the gear is one word, which is the way back to "no pin"
		assert!(
			cues
				.apply("tv", Act {
					idle: Some(json!("gear")),
					..act(1_001, "phone")
				})
				.unwrap()
				.applied
		);
		assert_eq!(cues.stage("tv").unwrap().idle, json!("gear"));
	}

	/// **A show is one record or a reel, and `null` is nothing up**
	/// (`docs/vidni.md` §7.3): a hand's `present` names which record; a film
	/// carries the device's clock; a reel carries its own index and `until`; and a
	/// show that names both, neither, or a list that is not a reel is refused.
	#[test]
	fn a_show_is_a_record_or_a_reel_and_null_is_nothing_up() {
		let said = round(&present(5, "phone", "babab_dabab", "note")).unwrap();
		let up = said.show.clone().unwrap().unwrap();
		assert_eq!(up.record, Some(Some("babab_dabab".into())));
		assert_eq!(up.at, Some(Some(5)), "the act's clock is the group's");
		assert_eq!(up.until, None, "a cast ends when a hand says so");

		// a reel's own clock and its own index
		let reel = Act {
			show: Some(Some(ShowPatch {
				list: Some(Some(List {
					kind: "reel".into(),
					source: "reel:ferry".into(),
				})),
				index: Some(Some(3)),
				at: Some(Some(10)),
				until: Some(Some(13_000)),
				..ShowPatch::default()
			})),
			..act(10, "phone")
		};
		let held = round(&reel).unwrap().show.unwrap().unwrap();
		assert_eq!(held.list.clone().unwrap().unwrap().source, "reel:ferry");
		assert_eq!(
			(held.index, held.until),
			(Some(Some(3)), Some(Some(13_000)))
		);

		// a film's clock is the device's reading
		let film = ShowPatch {
			record: Some(Some("babab_dafilm".into())),
			kind: Some(Some("video".into())),
			position: Some(Some(31.5)),
			duration: Some(Some(600.0)),
			playing: Some(Some(true)),
			at: Some(Some(11)),
			..ShowPatch::default()
		};
		let held = round(&Act {
			show: Some(Some(film)),
			..act(11, "phone")
		})
		.unwrap()
		.show
		.unwrap()
		.unwrap();
		assert_eq!(
			(held.position, held.duration, held.playing),
			(Some(Some(31.5)), Some(Some(600.0)), Some(Some(true)))
		);

		// **a patch's own seconds are checked where it is parsed**, because they do
		// not depend on what stands
		for (show, wanted) in [
			(
				json!({"record": "a", "at": 5, "position": -1.0}),
				"position is seconds",
			),
			(
				json!({"record": "a", "at": 5, "duration": -2.0}),
				"duration is seconds",
			),
		] {
			let bad = Act {
				show: Some(None),
				..act(5, "phone")
			};
			let mut wire = bad.to_json();
			wire["show"] = show.clone();
			let err = Act::parse(&wire.to_string())
				.err()
				.unwrap_or_else(|| panic!("{show} is no show"));
			assert!(err.contains(wanted), "{show}: {err}");
		}

		// a cleared show is the field's own null — there, and empty
		let mut cues = Cues::default();
		cues
			.apply("tv", present(1_000, "phone", "babab_daccc", "note"))
			.unwrap();

		// **the shapes that are no show once a show stands**, refused on the merged
		// group and not on the patch's words
		for (patch, wanted) in [
			(json!({"list": {"kind": "reel", "source": "s"}}), "not both"),
			(json!({"record": null}), "names the record it shows"),
			(
				json!({"record": null, "list": {"kind": "album", "source": "s"}}),
				"is a reel",
			),
			(
				json!({"record": null, "list": {"kind": "reel", "source": " "}}),
				"the key its owner resolves",
			),
			(json!({"until": 5}), "ends before it began"),
		] {
			let mut wire = Act {
				show: Some(None),
				..act(1_002, "phone")
			}
			.to_json();
			wire["show"] = patch.clone();
			let err = Act::parse(&wire.to_string())
				.and_then(|act| cues.apply("tv", act).map(|_| ()))
				.err()
				.unwrap_or_else(|| panic!("{patch} is no show"));
			assert!(err.contains(wanted), "{patch}: {err}");
		}
		assert_eq!(
			cues.stage("tv").unwrap().show.as_ref().unwrap().record,
			"babab_daccc",
			"a refused patch leaves the row exactly as it stood"
		);

		// a show comes down wholesale with `show: null`
		cues
			.apply("tv", Act {
				show: Some(None),
				..act(1_001, "phone")
			})
			.unwrap();
		assert!(cues.stage("tv").unwrap().show.is_none());
		assert_eq!(
			cues.stage("tv").unwrap().to_json()["show"],
			Value::Null,
			"said by null, not by absence"
		);

		// a show that ends before it *begins* is judged on the merged clock, not on
		// the patch's own words
		assert!(
			cues
				.apply("tv", Act {
					show: Some(Some(ShowPatch {
						until: Some(Some(5)),
						..ShowPatch::default()
					})),
					..act(1_002, "phone")
				},)
				.is_err(),
			"an until before the show's own at is no show"
		);
	}

	/// **A bed names a list or a lone record, and bad seconds are refused**
	/// (`docs/vidni.md` §7.1): a strip that drew `NaN:NaN` would be worse than a
	/// screen that said nothing, and a bed cannot be on a list and on a record at
	/// once.
	#[test]
	fn a_bed_names_a_list_or_a_lone_record_and_bad_seconds_are_refused() {
		let mut cues = Cues::default();
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(lone("babab_dabab", 5)),
					..act(5, "phone")
				})
				.unwrap()
				.applied
		);
		assert_eq!(cues.stage("tv").unwrap().bed.record, "babab_dabab");

		for (bad, wanted) in [
			(
				BedPatch {
					position: Some(Some(-1.0)),
					..bed(5, 0.0, true)
				},
				"position is seconds",
			),
			(
				BedPatch {
					duration: Some(Some(-0.5)),
					..bed(5, 0.0, true)
				},
				"duration is seconds",
			),
			// a bed that names a list and a lone record at once is one nobody can resolve
			(
				BedPatch {
					record: Some(Some("babab_dabab".into())),
					..bed(5, 0.0, true)
				},
				"not both",
			),
			(
				BedPatch {
					kind: Some(None),
					..bed(5, 0.0, true)
				},
				"what kind of list",
			),
		] {
			let err = cues
				.apply("tv", Act {
					bed: Some(bad.clone()),
					..act(6_000, "phone")
				})
				.err()
				.unwrap_or_else(|| panic!("{bad:?} is no bed"));
			assert!(err.contains(wanted), "{bad:?}: {err}");
		}
		// a clock that is not a number at all cannot even be written as JSON, but a
		// patch built in the box's own memory can carry one: validate refuses it there
		// too, before a strip is ever handed it
		for bad in [f64::NAN, f64::INFINITY] {
			let err = BedPatch {
				position: Some(Some(bad)),
				..bed(5, 0.0, true)
			}
			.validate()
			.unwrap_err();
			assert!(err.contains("position is seconds"), "{bad}: {err}");
		}
		// a bed's own clock is filled in from the act when a hand leaves it off —
		// `pause` is `{bed: {playing: false, position: p}}` and nothing else
		assert!(
			cues
				.apply("tv", Act {
					bed: Some(BedPatch {
						playing: Some(Some(false)),
						position: Some(Some(61.5)),
						..BedPatch::default()
					}),
					..act(7_000, "phone")
				},)
				.unwrap()
				.applied
		);
		let held = cues.stage("tv").unwrap().bed.clone();
		assert_eq!(held.at, 7_000, "the clock act's own time");
		assert_eq!((held.playing, held.position), (false, 61.5));
	}

	/// **The verbs are gone and the words that were a verb's payload are a group's
	/// own fields** (`docs/vidni.md` §7.2): the acts a hand presses most — `skip`,
	/// `pause`, `seek` — as they ride the wire, and the closed words that remain
	/// closed (`pose`, `error`).
	#[test]
	fn the_built_acts_are_state_and_the_closed_words_still_refuse() {
		// skip: the next item, at zero, playing
		let next = Act {
			bed: Some(BedPatch {
				index: Some(Some(5)),
				position: Some(Some(0.0)),
				playing: Some(Some(true)),
				..BedPatch::default()
			}),
			..act(5, "phone")
		};
		let wire = round(&next).unwrap().bed.unwrap();
		assert_eq!(
			(wire.index, wire.position, wire.playing),
			(Some(Some(5)), Some(Some(0.0)), Some(Some(true)))
		);

		// pause: the clock stops where the hand saw it
		let paused = round(&Act {
			bed: Some(BedPatch {
				playing: Some(Some(false)),
				position: Some(Some(61.5)),
				..BedPatch::default()
			}),
			..act(5, "phone")
		})
		.unwrap()
		.bed
		.unwrap();
		assert_eq!(
			(paused.playing, paused.position),
			(Some(Some(false)), Some(Some(61.5)))
		);

		// pose: a closed word, and the device's own to write
		for word in POSE_WORDS {
			assert!(
				round(&Act {
					pose: Some(Some(word.into())),
					..act(5, "tv")
				})
				.is_ok()
			);
		}
		for bad in ["square", "SCREEN", "hand ", ""] {
			let err = round(&Act {
				pose: Some(Some(bad.into())),
				..act(5, "tv")
			})
			.err()
			.unwrap_or_else(|| panic!("'{bad}' is no pose word"));
			assert!(
				err.contains("auto | screen | hand"),
				"the refusal names the three: {err}"
			);
		}

		// error: a closed word, and a cleared word
		for word in ERRORS {
			assert_eq!(
				round(&Act {
					error: Some(Some(word.into())),
					..act(5, "tv")
				})
				.unwrap()
				.error,
				Some(Some(word.into()))
			);
		}
		assert_eq!(
			round(&Act {
				error: Some(Some(String::new())),
				..act(5, "tv")
			})
			.unwrap()
			.error,
			Some(Some(String::new()))
		);
		let why = round(&Act {
			error: Some(Some("TypeError: cannot read properties".into())),
			..act(5, "tv")
		})
		.unwrap_err();
		assert!(
			why.contains("one of") && why.contains("media"),
			"a stack is not a reason: {why}"
		);

		// and the clock and the author are not optional
		assert!(Act::parse(r#"{"at":1,"by":"a","show":null}"#).is_ok());
		assert!(
			Act::parse(r#"{"by":"a","show":null}"#).is_err(),
			"no clock, no order"
		);
		assert!(
			Act::parse(r#"{"at":1,"show":null}"#).is_err(),
			"no by, no author"
		);
		assert!(
			Act::parse(r#"{"at":0,"by":"a","show":null}"#).is_err(),
			"zero is not a clock"
		);
	}

	/// **The echo's `error` is a closed word, and an older act cannot resurrect
	/// one** (`docs/vidni.md` §7.6): the device writes why it refused something,
	/// clears it when the next thing plays, and a late sample of an older row
	/// loses to the clearing.
	#[test]
	fn the_echoes_error_is_a_closed_word_and_a_clear_is_a_clear() {
		let mut cues = Cues::default();
		assert!(
			cues
				.apply("tv", Act {
					error: Some(Some("media".into())),
					..act(2_000, "tv")
				})
				.unwrap()
				.applied
		);
		assert_eq!(cues.stage("tv").unwrap().error.as_deref(), Some("media"));
		assert_eq!(cues.stage("tv").unwrap().to_json()["error"], json!("media"));

		// the next thing plays: the word is cleared, and the wire says nothing
		assert!(
			cues
				.apply("tv", Act {
					error: Some(Some(String::new())),
					..act(2_001, "tv")
				})
				.unwrap()
				.applied
		);
		assert_eq!(cues.stage("tv").unwrap().error, None);
		assert!(
			cues.stage("tv").unwrap().to_json().get("error").is_none(),
			"absent, not empty"
		);

		// `null` is the same word as `""`, and an older row carrying the old error
		// loses: an error does not come back
		assert!(
			!cues
				.apply("tv", Act {
					error: Some(Some("media".into())),
					..act(1_999, "tv")
				})
				.unwrap()
				.applied
		);
		assert_eq!(cues.stage("tv").unwrap().error, None);
		assert!(
			cues
				.apply("tv", Act {
					error: Some(Some("unknown".into())),
					..act(2_002, "tv")
				})
				.unwrap()
				.applied
		);
		assert!(
			cues
				.apply("tv", Act {
					error: Some(None),
					..act(2_003, "tv")
				})
				.unwrap()
				.applied
		);
		assert_eq!(
			cues.stage("tv").unwrap().error,
			None,
			"`error: null` clears it too"
		);
	}

	/// **Authority is the group a hand last wrote** (`docs/vidni.md` §7.4), and it
	/// expires thirty minutes after *that*, not after the row's last act — a
	/// device's beat is an act too and must not keep a screen held by nobody. The
	/// box records the author per group (§7.2); the row's own `by` cannot answer
	/// this, and the cell says so.
	#[test]
	fn authority_is_the_group_a_hand_last_wrote() {
		assert_eq!(
			AUTHORITY_MS, 1_800_000,
			"thirty minutes, in the file's own ms"
		);
		let mut cues = Cues::default();
		cues
			.apply("tv", Act {
				bed: Some(bed(1_000, 0.0, true)),
				..act(1_000, "phone")
			})
			.unwrap();
		// the device keeps beating, and its own clock is the newest act in the row
		for beat in [1_015, 1_030, 1_045] {
			cues
				.apply("tv", Act {
					bed: Some(bed(beat, 1.0, true)),
					..act(beat, "tv")
				})
				.unwrap();
		}
		let held = cues.stage("tv").unwrap();
		assert_eq!(held.at, 1_045, "the row's own clock is the device's");
		assert_eq!(
			held.by, "tv",
			"…and its `by`, which is why it cannot say `held by`"
		);
		assert_eq!(
			cues
				.hand("tv")
				.map(|(group, writ)| (group, writ.at, writ.by.as_str())),
			Some((Group::Bed, 1_000, "phone")),
			"the box remembers the hand's own group"
		);

		// the edge is the hand's act, not the beat's
		assert!(
			cues.held_at("tv", 1_000),
			"the hand that just acted holds the screen"
		);
		assert!(
			cues.held_at("tv", 1_000 + AUTHORITY_MS - 1),
			"…and right up to the edge"
		);
		assert!(
			!cues.held_at("tv", 1_000 + AUTHORITY_MS),
			"at thirty minutes it is any hand's"
		);
		assert!(
			!cues.held_at("tv", 1_000 + AUTHORITY_MS * 2),
			"and after it, nobody's by right"
		);
		assert!(
			cues.held_at("tv", 995),
			"a box clock behind the row hands nobody the screen"
		);
		assert!(
			!cues.held_at("nobody", 1_000),
			"a device nobody has written is nobody's"
		);

		// a device that has only ever spoken for itself holds nothing by right
		let mut alone = Cues::default();
		alone
			.apply("tv", Act {
				bed: Some(bed(1_000, 0.0, true)),
				..act(1_000, "tv")
			})
			.unwrap();
		assert_eq!(alone.hand("tv"), None, "a beat is not a hand's act");
		assert!(!alone.held_at("tv", 1_000));
	}

	/// **A row older than two minutes is not state a woken screen adopts**
	/// (`docs/vidni.md` §7.6), and the boundary is exact: two minutes old is stale,
	/// two minutes less a millisecond is not. A row whose clock is ahead of the
	/// reader's is skew, never age.
	#[test]
	fn a_row_older_than_two_minutes_is_no_state_to_adopt() {
		assert_eq!(CUE_STALE_MS, 120_000, "two minutes, in the file's own ms");
		let mut cues = Cues::default();
		cues.apply("tv", skip(1_000_000, "phone", 1)).unwrap();
		let held = cues.stage("tv").unwrap().clone();
		assert!(
			!held.stale(1_000_000),
			"the instant it was written, a row is the room"
		);
		assert!(
			!held.stale(1_000_000 + CUE_STALE_MS - 1),
			"one millisecond short it still is"
		);
		assert!(
			held.stale(1_000_000 + CUE_STALE_MS),
			"at exactly two minutes it is not"
		);
		assert!(
			!held.stale(1_000_000 - 60_000),
			"a clock ahead of the row's is skew, not age"
		);
	}

	/// **`pose/{device}` is the one intent left on the wire, and it never touches
	/// the room's row** (`docs/vidni.md` §7.10): `{word, at, by}`, later wins by
	/// `(at, by)`, and a word that is not a pose is refused rather than stored.
	#[test]
	fn a_pose_is_the_one_intent_left_and_it_stays_out_of_the_row() {
		let ask = |word: &str, at: u64, by: &str| {
			Pose::parse(&json!({"word": word, "at": at, "by": by}).to_string())
		};
		for word in POSE_WORDS {
			assert_eq!(ask(word, 5, "phone").unwrap().word, word);
		}
		for bad in ["square", "SCREEN", "hand ", ""] {
			let err = ask(bad, 5, "phone")
				.err()
				.unwrap_or_else(|| panic!("'{bad}' is no pose"));
			assert!(err.contains("auto | screen | hand"), "{err}");
		}
		assert!(
			Pose::parse(r#"{"word":"hand","at":5}"#).is_err(),
			"no by, no asker"
		);
		assert!(
			Pose::parse(r#"{"word":"hand","by":"a"}"#).is_err(),
			"no clock, no order"
		);

		// later wins, and the device id breaks an equal second
		let mut cues = Cues::default();
		assert!(cues.pose_apply("tv", ask("hand", 100, "phone").unwrap()));
		assert!(
			!cues.pose_apply("tv", ask("screen", 99, "tablet").unwrap()),
			"an earlier clock loses"
		);
		assert_eq!(cues.pose("tv").unwrap().word, "hand");
		assert!(
			cues.pose_apply("tv", ask("screen", 100, "tablet").unwrap()),
			"the same second: the later id wins"
		);
		assert_eq!(cues.pose("tv").unwrap().word, "screen");
		assert!(
			!cues.pose_apply("tv", ask("auto", 100, "phone").unwrap()),
			"…and the earlier id loses it again"
		);

		// the pose ask is not the room: the stage row is untouched, and neither map
		// can clear the other
		cues
			.apply("tv", Act {
				bed: Some(bed(100, 0.0, true)),
				..act(100, "tv")
			})
			.unwrap();
		assert_eq!(cues.counts(), (1, 1), "one row and one ask");
		assert_eq!(cues.stage("tv").unwrap().bed.position, 0.0);
		// the device answers by writing its own word onto its row
		assert!(
			cues
				.apply("tv", Act {
					pose: Some(Some("screen".into())),
					..act(101, "tv")
				})
				.unwrap()
				.applied
		);
		assert_eq!(
			cues.stage("tv").unwrap().pose.as_deref(),
			Some("screen"),
			"the device's own word"
		);
		assert_eq!(
			cues.pose("tv").unwrap().word,
			"screen",
			"…and the ask is where it was"
		);
	}

	/// **A row from the future is a device whose clock is wrong, and the box says
	/// so** (`docs/vidni.md` §7.6): a group's clock only moves forward, so a row
	/// ahead of the box's could never be superseded — the writer would be frozen
	/// behind its own skew, silently. A couple of seconds ahead is jitter and
	/// stands.
	#[test]
	fn a_row_more_than_two_minutes_ahead_is_refused_by_name() {
		let now = 1_000_000;
		assert!(clock_skew(now, now).is_none(), "now is not ahead");
		assert!(
			clock_skew(now + 2_000, now).is_none(),
			"a couple of seconds is jitter"
		);
		assert!(
			clock_skew(now + CUE_STALE_MS, now).is_none(),
			"the edge itself stands"
		);
		let why = clock_skew(now + CUE_STALE_MS + 1, now)
			.expect("a millisecond past the edge is a device whose clock is wrong");
		assert!(why.contains("ahead of the box"), "{why}");
		let why = clock_skew(now + 3_600_000, now).expect("an hour is an hour");
		assert!(
			why.contains("3600 s ahead"),
			"the sentence names the skew: {why}"
		);
		assert!(why.contains("at most 120 s"), "and the window: {why}");
	}

	/// **…and a clock *behind* the box is the same refusal** (`docs/vidni.md`
	/// §7.6; the audit's one-sided guard): a device ten minutes slow sees its
	/// own echoes land — its group clocks are consistent — but [`Cues::up`]
	/// judges the row by its own `at`, so the screen never appears in any
	/// picker, and the client's boot-time `stale()` sends it to its idle
	/// instead of the room it was playing. Silence either way, so the box says
	/// the skew out loud. A few seconds behind is jitter and stands; the
	/// *within*-window rule ([`Cues::land`]'s stale act loses for its group
	/// alone) is untouched.
	#[test]
	fn a_row_more_than_two_minutes_behind_is_refused_by_name() {
		let now = 1_000_000;
		assert!(clock_skew(now, now).is_none(), "now is not behind");
		assert!(
			clock_skew(now - 2_000, now).is_none(),
			"a couple of seconds late is jitter"
		);
		assert!(
			clock_skew(now - CUE_STALE_MS, now).is_none(),
			"the edge itself stands"
		);
		let why = clock_skew(now - CUE_STALE_MS - 1, now)
			.expect("a millisecond past the edge is a clock behind the box");
		assert!(why.contains("behind the box"), "{why}");
		let why = clock_skew(now - 600_000, now).expect("ten minutes is ten minutes");
		assert!(
			why.contains("600 s behind"),
			"the sentence names the skew: {why}"
		);
		assert!(why.contains("at most 120 s"), "and the window: {why}");
	}

	/// **Neither map is an archive** (`docs/vidni.md` §7.1): a row the picker could
	/// no longer list, and a pose ask nothing can obey or hold by, are dropped by
	/// the next write — a private-mode browser minting a device id a load cannot
	/// grow the box forever. Both windows carry the skew a write arm allows, so
	/// pruning never takes a row a reader could still want.
	#[test]
	fn neither_map_keeps_a_row_nothing_reads() {
		let t = 10_000_000;
		let mut stages = Cues::default();
		for (i, device) in ["a", "b", "c"].iter().enumerate() {
			let at = t + i as u64;
			assert!(
				stages
					.apply(device, Act {
						bed: Some(bed(at, 0.0, false)),
						..act(at, device)
					})
					.unwrap()
					.applied
			);
		}
		// a newer screen — one a reload minted — drops the three the picker would
		// no longer list (past the fresh window plus the skew a write may carry)
		let newer = t + STAGE_FRESH_MS + CUE_STALE_MS + 10;
		assert!(
			stages
				.apply("d", Act {
					bed: Some(bed(newer, 0.0, false)),
					..act(newer, "d")
				})
				.unwrap()
				.applied
		);
		assert_eq!(
			stages.counts(),
			(1, 0),
			"one fresh screen and none of the old ones"
		);
		assert!(stages.stage("d").is_some());
		assert!(stages.up(newer).iter().all(|(device, _)| *device == "d"));

		// a row the picker would still list survives a screen whose own clock is
		// the whole skew allowance ahead: the window is fresh plus that skew
		let mut stages = Cues::default();
		assert!(
			stages
				.apply("slow", Act {
					bed: Some(bed(t, 0.0, false)),
					..act(t, "slow")
				})
				.unwrap()
				.applied
		);
		assert!(
			stages
				.apply("fast", Act {
					bed: Some(bed(t + CUE_STALE_MS, 0.0, false)),
					..act(t + CUE_STALE_MS, "fast")
				})
				.unwrap()
				.applied
		);
		assert!(
			stages.stage("slow").is_some(),
			"a fast act must not prune a row up(now) lists"
		);

		// poses: kept while obeyable or holdable, dropped past both windows
		let ask = |at: u64| Pose {
			word: "hand".into(),
			at,
			by: "phone".into(),
		};
		let mut cues = Cues::default();
		assert!(cues.pose_apply("a", ask(t)));
		assert!(cues.pose_apply("b", ask(t + AUTHORITY_MS + 60_000)));
		assert!(
			cues.pose("a").is_some(),
			"a row 31 minutes old to this write may still be authority on the box's clock"
		);
		assert!(cues.pose_apply("c", ask(t + CUE_STALE_MS + AUTHORITY_MS + 1)));
		assert!(
			cues.pose("a").is_none(),
			"past both windows nothing reads it"
		);
		assert!(cues.pose("b").is_some());
		assert_eq!(
			cues.counts(),
			(0, 2),
			"the two a reader may still want, and no more"
		);
	}
}
