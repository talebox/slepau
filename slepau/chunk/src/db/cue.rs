//! **The room's state** — `stage/{device}` — and the one intent beside it,
//! `pose/{device}` (`docs/vidni.md` §7.1).
//!
//! The wire is **state, not verbs**. A screen's row says what the room *is*: the
//! `name` a hand gave it (§7.4), the `idle` it falls back to (§7.5), the `bed` it
//! plays through, the `show` up over the bed (§7.3) and the `error` it last
//! refused something with (§7.6). Every write is an **act** —
//! `{at, by, …only the groups it changes}` — and the groups are `bed`, `show`,
//! `idle` and `name`, with the device's own `error` beside them.
//!
//! **The merge rule, and it is the whole law** ([`Cues::apply`]). The box applies
//! each named group **wholesale**, replaces that group's stored copy, and
//! **stamps it with its own clock** — the writer's `at` is the act's identity
//! (and its retriability), never an order the box compares. So the box is the one
//! clock authority: the **merge stamp** (`bed.at`, `show.at`, the row's `at`) is
//! the box's own ms at accept, the **sample anchor** (`bed.sampled_at`,
//! `show.sampled_at`) is the device's own clock beside the seconds it read, and
//! **freshness is an age** the box computes (`age_ms`), never a difference of two
//! machines' clocks (§7.6). An act naming two groups lands whole, so a reader
//! never sees a new song under a dead picture; and a redelivered act is
//! idempotent — the box remembers the acts it accepted for a row and a replay
//! changes nothing — which is the whole of what replaced §7.2.1's execution-key
//! dance. There are no verbs here, so nothing is *executed* and nothing can be
//! executed twice.
//!
//! **A list is a reference, never a copy.** A `bed` names its album's or
//! playlist's own key (`{kind, source}`) and a `show` names a reel's
//! (`{kind: "reel", source}`); the list itself — its items, their titles, their
//! artists — stays with the service that owns it (kurji, rilti). The box
//! therefore holds no catalogue and bounds no item count: it cannot say what item
//! three of an album is, and that is the point — one copy of a list, at the end
//! that owns it, so a hand's bar cannot be drawn from a stale copy the box kept.
//!
//! **`pose` is not a room state, and the row has no field for it.** A device's
//! own word about its hardware says so on a row of its own, `pose/{device}` =
//! `{word, at, by}` — **the device is its one author and its one reader**, later
//! wins by `(at, by)` — and **that row is the one home of the pose**: [`Stage`]
//! carries no `pose` field, so there is no second, writable copy for a hand to
//! fill and none for a reader to trust. **A hand cannot change *another* device's
//! pose** (`docs/vidni.md` §1; its own is changed from its own settings row, and
//! the act is the device's): a write naming any other author is refused. A
//! refusal is not a row verb either: a device that cannot draw what it is told
//! does not apply it and says why in [`ERRORS`]' own word on its row, and a hand
//! reads that.
//!
//! **Neither row is a record**, but two of its fields are facts. The **live**
//! row — `bed`, `show`, `error` and the stamps — never enters the graph or the
//! journal, and nothing replicates it: a box that restarted owes nobody a replay
//! (a screen re-echoes on boot and a hand re-casts). **`name` and `idle` are
//! different**: a hand's rename and a fridge's pin are words about the *device*,
//! and the kitchen should not have to say them again after a restart, so they are
//! durable facts of their own ([`device::Device`]) — written through the spine in
//! the transaction that accepts the act, and loaded back at boot. `DBData` — the
//! shape a backup and a pool snapshot carry — still has no field for the live
//! row or the pose, and carries the device facts beside the member's marks and
//! reads.
//!
//! **Freshness is the live row's and stays so** (§7.1): a durable name does not
//! make a screen live. A silent screen still leaves the roster, and a fact left
//! in the map after the row was pruned or the box restarted is not listed until
//! the device echoes again — at which point its row comes back carrying the name
//! a hand gave it and the idle it was showing.
//!
//! **The picker is the fresh rows and nothing else** ([`Cues::up`], judged by
//! [`STAGE_FRESH_MS`]), and a write notices the **roster**, carrying the list,
//! when the list a picker *draws* moved ([`StageWrite::listed`]): the device set,
//! a `name`, `idle`, what the bed plays, whether it is playing, a `show` — and
//! the row's **clock**, which a picker draws on every tick, so a beat and a seek
//! re-list it too (and one notice a beat per screen is also what keeps a screen
//! inside the hand's fresh window, since a picker ages each row by the box's
//! `age_ms`). **No bucket and no stamp**: the fold is the row minus the box's own
//! `at`/`by`, so a write that changed nothing a person can see is silent.
//! **Neither map is an archive**
//! ([`Cues::apply`]'s prune): a row nothing could list, and a pose nothing could
//! obey, are dropped by the next write — a private-mode browser minting a device
//! id a load cannot grow the box forever.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{
	DB,
	device::{Device, Devices, Writ},
	spine::Rows,
};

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
/// `position` is the element's reading at `bed.sampled_at` — the *device's* own
/// clock — and a hand's bar ticks between beats on its own arithmetic
/// (`web/apps/talebox/session.js::bar_at`). The beat's one job is to keep a
/// screen provably up inside [`STAGE_FRESH_MS`], and its sample is a fact a
/// picker draws, so it re-lists the roster ([`ListedRow`]) — never to restate a
/// hand's intent (`docs/vidni.md` §7.1: the device owns the clock, the hand owns
/// intent).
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
/// twice. The box keeps a row for a while past it ([`STAGE_FRESH_MS`] +
/// [`CUE_STALE_MS`] after its last act), and prunes it once nothing can read it.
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

/// **How long a device's word outlives the page that said it**, ms: the box
/// keeps a `pose/{device}` row while it can still mean something, and
/// [`Cues::pose_apply`]'s prune drops one nothing could read within
/// [`CUE_STALE_MS`] + [`AUTHORITY_MS`] of the word that replaced it.
pub const AUTHORITY_MS: u64 = 30 * 60 * 1000;

/// **There is no clock-skew refusal any more, and that is the point of the
/// one-clock pass** (`docs/vidni.md` §6): the box stamps every group it accepts
/// with its own clock ([`Cues::apply`]), freshness is the box's own `age_ms`
/// (`[`STAGE_FRESH_MS`]`), and the only writer clock left on the wire is a
/// device's `sampled_at`, a *sample anchor* read beside its own seconds and never
/// compared with anyone's clock. So a screen whose clock is an hour wrong still
/// reports, still beats, and still appears in every picker: its press cannot lose
/// to a faster machine and its row cannot age out by skew. Refusing it would be
/// refusing a fact the box no longer needs. The device's own word, `pose/{device}`,
/// is ordered by that device's own clock ([`Pose::later_than`]) — a word about
/// its own hardware, not a room's state.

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

/// **Which body a clock was read from** (`docs/vidni.md` §7.1) — the one word a
/// device's sample was missing.
///
/// `position`, `duration` and `sampled_at` are a *reading of a body*, and the
/// body is not on the row the sample lands on: arrival is the order (§7.2), so a
/// sample composed while the row named item 0 is folded onto item 1 after a
/// hand's `skip`, and the new track starts at the old one's second — the
/// end-of-track jump `web/common/stores/room_race.test.js` pins. So a patch that
/// names a clock also names the body it was read from, and the box compares it
/// with the body that stands: on a mismatch the clock fields are **left aside**,
/// which is not an `Err` — a stale sample is not the writer's fault, and the row
/// that stands is the answer.
///
/// **It is a guard, never a value**: nothing stores a `Body`, no row serves one,
/// and a writer that does not send it (every client before this field) has its
/// clock applied exactly as before. A body is a list — its `kind`, its `source`
/// and its `index` — or a lone record; the half a shape does not use is empty, so
/// two spellings of one body compare equal ([`Body::same`]). The item's *record
/// id* is the client's (resolved from the list) and means nothing here: the box
/// only knows the list and the index.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Body {
	/// The list's kind (`album` | `playlist` | `reel`), or empty for a lone body.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub kind: String,
	/// The list's key, as its own owner resolves it — empty for a lone body.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub source: String,
	/// Which item of the list; `0` for a lone body.
	#[serde(default)]
	pub index: u64,
	/// A lone body's record id — empty when the body is a list.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub record: String,
}

impl Body {
	/// **A body in its one spelling**: a list is its kind, its source and its
	/// index; a lone body is its record. The fields the shape does not use are
	/// empty/zero, so an index a merged row left on a lone record cannot make one
	/// body read as two.
	fn plain(&self) -> Body {
		if self.source.is_empty() {
			Body {
				kind: String::new(),
				source: String::new(),
				index: 0,
				record: self.record.clone(),
			}
		} else {
			Body {
				kind: self.kind.clone(),
				source: self.source.clone(),
				index: self.index,
				record: String::new(),
			}
		}
	}

	/// **Is this the body that stands?** Both sides spelled one way ([`Body::plain`]).
	fn same(&self, other: &Body) -> bool { self.plain() == other.plain() }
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
	/// **The merge stamp**: the box's own clock (ms) when it accepted the last act
	/// that landed on this group. Never the writer's — the box owns the merge
	/// (`Cues::apply`), so a fast or slow writer cannot freeze the room.
	#[serde(default)]
	pub at: u64,
	/// **The sample anchor**: the *device's* own clock (ms) at which `position`
	/// and `duration` were read. `0` is an intent, not a sample — a hand's `seek`
	/// or a `skip` names a second without one — and an intent never ticks
	/// (`web/apps/talebox/session.js::expected_at`). Only the device writes it.
	#[serde(default)]
	pub sampled_at: u64,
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

	/// **The body this bed holds** — the identity a device's clock sample is about
	/// ([`Body`]): the list and its item, or the lone record.
	fn body(&self) -> Body {
		Body {
			kind: self.kind.clone(),
			source: self.source.clone(),
			index: self.index,
			record: self.record.clone(),
		}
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
	/// **The merge stamp**: the box's own clock (ms) when it accepted the act that
	/// landed on this group — never the writer's.
	#[serde(default)]
	pub at: u64,
	/// **The sample anchor**: the device's own clock (ms) at which a film's
	/// `position`/`duration` were read; absent for an intent (a hand's step) that
	/// carries a second but no sample, and such a second never ticks.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub sampled_at: Option<u64>,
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
		if let Some(until) = self.until.filter(|until| *until < self.sampled_at.unwrap_or(self.at)) {
			return Err(format!(
				"A show that ends before it began: at {}, until {until}.",
				self.at
			));
		}
		Ok(())
	}

	/// **The body this show holds** — the film's record, or the reel and the item it
	/// is on ([`Body`], the same guard a bed's clock carries).
	fn body(&self) -> Body {
		match &self.list {
			Some(list) => Body {
				kind: list.kind.clone(),
				source: list.source.clone(),
				index: self.index.unwrap_or(0),
				record: String::new(),
			},
			None => Body {
				record: self.record.clone(),
				..Body::default()
			},
		}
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
	/// **The device's clock beside `position`** — the sample anchor. A patch that
	/// names a position and no anchor is an *intent*, and the box clears the
	/// anchor with it so a bar cannot extrapolate an old second into a new one
	/// ([`BedPatch::onto`]'s own rule below).
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub sampled_at: Option<Option<u64>>,
	/// **The body the clock beside it was read from** ([`Body`]) — a guard, never
	/// a value: a patch naming a body the bed no longer holds has its
	/// `position`/`duration`/`playing`/`sampled_at` left aside, so a sample of the
	/// track a `skip` just left cannot become the new item's second.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub body: Option<Body>,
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
	pub sampled_at: Option<Option<u64>>,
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
	/// **The body the film's clock was read from** ([`Body`]) — [`BedPatch::body`]'s
	/// guard for the top channel: a film's second can land after a hand replaced
	/// or dismissed the film it belongs to.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub body: Option<Body>,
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
		if let Some(sampled) = self.sampled_at {
			bed.sampled_at = sampled.unwrap_or_default();
		}
		// **a second with no sample anchor is an intent, and it does not tick**:
		// a hand's `seek` names where the room should go, not when the device read
		// it, so the anchor it did not write is cleared rather than left to
		// extrapolate the old body's sample into the new second
		if self.position.is_some() && self.sampled_at.is_none() {
			bed.sampled_at = 0;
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

	/// **This patch with its clock fields left aside**, when `body` names a body
	/// the bed no longer holds ([`Body`]) — `None` when the clock is about the
	/// standing body, or the patch names no body at all (a client that does not
	/// know the field: its clock applies exactly as before the guard existed).
	/// `playing` is left aside with the seconds: it is the element's reading of
	/// *that* body, and a `playing: false` about the track a `skip` just left is
	/// no word about the item that stands.
	fn about_another(&self, bed: &Bed) -> Option<BedPatch> {
		let body = self.body.as_ref()?;
		if body.same(&bed.body()) {
			return None;
		}
		Some(BedPatch {
			body: None,
			position: None,
			duration: None,
			playing: None,
			sampled_at: None,
			..self.clone()
		})
	}

	/// **Does this patch name no field of the bed at all?** A stale clock left as
	/// an empty patch is nothing to land: the group is not stamped, so a sample
	/// about another body is a complete no-op and the row keeps its own second.
	fn empty(&self) -> bool {
		self.kind.is_none()
			&& self.source.is_none()
			&& self.record.is_none()
			&& self.index.is_none()
			&& self.position.is_none()
			&& self.duration.is_none()
			&& self.playing.is_none()
			&& self.sampled_at.is_none()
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
		if let Some(sampled) = self.sampled_at {
			show.sampled_at = sampled;
		}
		// a film's second with no anchor is an intent (`BedPatch::onto`'s rule)
		if self.position.is_some() && self.sampled_at.is_none() {
			show.sampled_at = None;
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

	/// **This patch with its clock fields left aside**, when `body` names a film
	/// the show no longer holds — [`BedPatch::about_another`]'s rule for the top
	/// channel.
	fn about_another(&self, show: Option<&Show>) -> Option<ShowPatch> {
		let body = self.body.as_ref()?;
		let standing = show.map(Show::body).unwrap_or_default();
		if body.same(&standing) {
			return None;
		}
		Some(ShowPatch {
			body: None,
			position: None,
			duration: None,
			playing: None,
			sampled_at: None,
			..self.clone()
		})
	}

	/// **Does this patch name no field of the show at all?** —
	/// [`BedPatch::empty`]'s rule: a stale film clock lands nothing, so a sample
	/// that arrives after its film was dismissed is not an `Err` about a show
	/// nobody named.
	fn empty(&self) -> bool {
		self.record.is_none()
			&& self.kind.is_none()
			&& self.list.is_none()
			&& self.index.is_none()
			&& self.position.is_none()
			&& self.duration.is_none()
			&& self.playing.is_none()
			&& self.sampled_at.is_none()
			&& self.at.is_none()
			&& self.until.is_none()
	}
}

/// **One act at a screen** — `{at, by, …only the groups it changes}`
/// (`docs/vidni.md` §7.1). The groups are `bed`, `show`, `idle` and `name`; the
/// one fact only a device can know is the `error` (§7.6) it refused something
/// with, and it rides the same row. A `pose` is **not** one of them: it has a row
/// of its own (§7.10, [`Pose`]), so an act naming only a `pose` names no group
/// and is refused.
///
/// **`bed` and `show` are patches**, not whole values: a field the act does not
/// name keeps what it had, and a field it names as `null` is cleared (§7.2).
/// `show: null` — the group itself — is "nothing up". A group that is **absent**
/// is not changed at all; `name: null` (or `""`) is a screen with no name again;
/// `error: ""` is nothing to say.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Act {
	/// The author's own clock, ms since the epoch — the act's **identity**, never
	/// the merge's order: the box stamps each group it accepts with its own clock
	/// (`Cues::apply`), so two machines' clocks are never compared. (A redelivered
	/// act is recognised by this clock, its author and its words.)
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
	/// A refusal's name, one of [`ERRORS`]; `""` or `null` is "nothing wrong".
	#[serde(
		default,
		deserialize_with = "patch",
		skip_serializing_if = "Option::is_none"
	)]
	pub error: Option<Option<String>>,
}

impl Act {
	/// The act a `value` claims to be — **refused in a sentence** when it is not
	/// one, and normalised as it is read: a group's own `at` that a writer left
	/// off is the act's `at` (a clock is never zero), and an `idle` is stored as
	/// the shape [`Idle`] reads rather than the words it arrived in.
	pub fn parse(raw: &str) -> Result<Self, String> {
		let mut act: Act = serde_json::from_str(raw).map_err(|err| {
			format!("An act is {{at, by, bed?, show?, idle?, name?, error?}}: {err}")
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
/// `{at, by, name?, idle, bed, show, error?}`. It is the room's state, so
/// a reader takes it whole; `bed`'s `position`/`duration`/`playing` are the
/// device's readings at `bed.at`, and a hand's bar ticks between them on the
/// page's own arithmetic.
///
/// **The row's own `at`/`by` are the last act's, and they are not authority.**
/// The box merges each group by its own `{at, by}`, but only the row's one `by`
/// is published: a device's beat is an act too and would otherwise sign every
/// row it keeps alive. **Who may write what is a client rule, not this box's**:
/// the box merges what it is told and remembers who told it, so a device that
/// echoes a group it does not own (`show`, `idle`) will overwrite a hand's act
/// with its own older idea of it — a beat names the bed it is playing and no
/// more.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stage {
	/// **The merge stamp**: the box's own clock (ms) when it accepted the last act
	/// that landed on this row. It is what freshness is measured from — by the box
	/// when it lists a row, and on the wire as `age_ms` (`Stage::json_at`) — so a
	/// reader never subtracts its own clock from a writer's.
	pub at: u64,
	/// Who wrote the last act.
	#[serde(default)]
	pub by: String,
	/// The name a hand gave it (§7.4) — a hand's word, on the screen's row
	/// because the row is what the picker and the room read. It is the device's
	/// durable fact, folded in when the row is answered
	/// ([`device::Device::name`]), never a second copy the live row keeps.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub name: Option<String>,
	/// What the screen shows at rest (§7.5) — the gear, a list or a record. The
	/// device's durable fact, folded in when the row is answered; absent reads as
	/// the gear.
	#[serde(default = "gear")]
	pub idle: Value,
	/// What is playing through it.
	#[serde(default)]
	pub bed: Bed,
	/// What is up over the bed. `null` is nothing up, and it is said by the
	/// field being there — a reader never has to tell absence from silence.
	#[serde(default)]
	pub show: Option<Show>,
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
			error: None,
		}
	}
}

impl Stage {
	/// **Is this row too old to be the state a screen adopts at `now`?**
	/// (`docs/vidni.md` §7.6) — the screen's own question when it wakes, and the
	/// box's when it is asked ([`Cues::fresh`]). The boundary is exact and is a
	/// cell: at [`CUE_STALE_MS`] old it is stale, one millisecond short is not.
	/// `now` is the box's clock on both ends: `at` is the box's own stamp, so this
	/// is an age and never a difference of two machines' clocks.
	pub fn stale(&self, now: u64) -> bool { now.saturating_sub(self.at) >= CUE_STALE_MS }

	/// **The row as a reader is served it**: the wire's shape, with **`age_ms`** —
	/// how old the row is on the box's own clock — folded in. This is the one fact
	/// freshness is judged by across machines (`web/apps/talebox/cue.js::age_of`),
	/// so every door that hands a row out (the listing, a read, a write's answer)
	/// serves it (`docs/vidni.md` §7.1, §7.6).
	pub fn json_at(&self, now: u64) -> Value {
		let mut row = self.to_json();
		if let Value::Object(row) = &mut row {
			row.insert(
				"age_ms".into(),
				Value::Number(now.saturating_sub(self.at).into()),
			);
		}
		row
	}

	/// The row as a JSON value, for the reply a write gets back.
	pub fn to_json(&self) -> Value { serde_json::to_value(self).unwrap_or(Value::Null) }
}

/// **One device's word about its own hardware** — `pose/{device}` =
/// `{word, at, by}` (`docs/vidni.md` §1, §7.10), the one home of the pose.
/// **The device is its one author**: a hand cannot change *another* device's
/// pose, so `by` must be the device the row belongs to and the box refuses
/// anything else
/// (`socket.rs`'s `Pose` arm, [`Cues::pose_apply`]'s guard). [`Stage`] carries no
/// `pose` field, so there is no second, writable copy to disagree with this one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
	/// One of [`POSE_WORDS`].
	pub word: String,
	/// The device's own clock, ms.
	pub at: u64,
	/// The device the row belongs to — the only author a pose may have.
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
			return Err(
				"A pose carries the device's own clock ('at'), and it is not zero.".into(),
			);
		}
		if pose.by.trim().is_empty() {
			return Err("A pose names the device it belongs to ('by').".into());
		}
		Ok(pose)
	}

	/// **Later wins, by `(at, by)`** — one device is the only author a row can
	/// have, so this is its own clock's order; `by` only makes a redelivery in the
	/// same millisecond a no-op rather than a second word.
	pub fn later_than(&self, held: &Pose) -> bool {
		(self.at, &self.by) > (held.at, &held.by)
	}
}

/// **What one write did** (`docs/vidni.md` §7.1). The row is noticed when it
/// moved, carrying its row; the **roster** (`stage`, the list a picker draws) is
/// noticed, carrying the list, when the row a picker *draws* changed — and
/// nothing else, no timer and no budget decides it (`StageWrite::listed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageWrite {
	/// The stored row moved — a group landed with a word that differs from the
	/// one that stood, or the device appeared in the map at all. A redelivered act
	/// does not move it, and is therefore silent — and neither does a **sample
	/// about a body the row does not hold** (`Body`): its clock fields are left
	/// aside, so a beat that arrived after a `skip` writes nothing and the row
	/// keeps the second the `skip` named.
	pub applied: bool,
	/// The picker's list changed — **the row a picker draws moved**: a screen
	/// appeared in it (or came back inside [`STAGE_FRESH_MS`]), or one already in
	/// it changed its `name`, `idle`, what it plays, whether it is playing, its
	/// **clock** (a beat's sample, a hand's seek) or its `show` — the whole of
	/// [`ListedRow`]'s comparison. **The box's own stamps are not in it** (the
	/// row's `at`/`by`, a group's `at`), so a write that only re-stamped a group
	/// is silent even though it `applied`; and a **beat** does re-list, because a
	/// picker draws the row's second and one ping a beat per screen is also what
	/// keeps a screen inside the hand's fresh window (a picker ages each row by
	/// the served `age_ms`, and a playing screen the box stopped re-saying fell
	/// out of the hand's list mid-song).
	pub listed: bool,
}

/// **What one listed screen contributes to the picker's answer** — the device,
/// and **the row as the picker draws it** ([`drawn`]), with the box's own stamps
/// left out.
///
/// The row *is* what a picker reads: its `name`, its `idle`, the bed it plays
/// (the list and the item, the device's seconds, the `sampled_at` anchor a bar
/// ticks from, whether it is playing) and the `show` over it. **The clock is a
/// fact a picker draws** — the words are drawn once, the second on every tick —
/// so a beat or a seek that moves it must re-list, and the beat's ping is also
/// what keeps a *playing* or *idle* screen inside [`STAGE_FRESH_MS`] on a hand
/// that ages each row by the served `age_ms` (the owner: *"attaching and
/// detaching multiple times … leaves it in a state where i don't see a button
/// anymore … while the song on the screen is still playing"*, 2026-11-27).
///
/// **What is deliberately absent is every stamp**: the row's `at` and `by` and
/// each group's `at` say *when* and *who*, not *what*, and every accepted act
/// rewrites them — a fold that compared one would re-list the roster for a write
/// that changed nothing a person can see. `age_ms` is not even a field of
/// [`Stage`] (it is [`Stage::json_at`]'s arithmetic on `at`), and a fold built
/// from a *served* row would compare a new number on every answer: the same
/// mistake, as a steady stream.
pub type ListedRow = (String, Value);

/// **The row a reader is answered** — the live half the box holds and the
/// device's durable facts in one shape (`docs/vidni.md` §7.1). `name` and `idle`
/// are the device's own record ([`Device`]); absent facts are a screen with no
/// name and the gear, which is also what a device that never wrote either
/// answers. This is the one place the two halves meet, so neither is a copy of
/// the other.
fn answered(held: &Held, facts: Option<&Device>) -> Stage {
	Stage {
		at: held.at,
		by: held.by.clone(),
		name: facts.and_then(|facts| facts.name().map(str::to_owned)),
		idle: facts.and_then(Device::idle).cloned().unwrap_or_else(gear),
		bed: held.bed.clone(),
		show: held.show.clone(),
		error: held.error.clone(),
	}
}

/// **The row as a picker draws it** — [`Cues::listed`]'s fold, one spelling for
/// "the content a picker reads". Every field the row carries is in, and the
/// box's own stamps are out: the row's `at` and `by` and each group's `at`
/// ([`Stage::to_json`] never carries `age_ms` — only [`Stage::json_at`] adds it,
/// and it must never be compared).
fn drawn(stage: &Stage) -> Value {
	let mut row = stage.to_json();
	if let Value::Object(row) = &mut row {
		row.remove("at");
		row.remove("by");
		for group in ["bed", "show"] {
			if let Some(Value::Object(group)) = row.get_mut(group) {
				group.remove("at");
			}
		}
	}
	row
}

/// **The merge clock of one group** (`docs/vidni.md` §7.2) — **the box's own
/// clock** (ms) when it accepted the last act that landed on it, **and the author
/// who wrote it**. The writer's `at` is not stored here: it is the act's identity
/// (`Held::said`), and the box is the one clock authority. A group's own `at` is
/// also on the wire (`bed.at`, `show.at`); the group's author is the box's own
/// record, because the row carries only one `by` — the last act's — and after one
/// beat that is the device itself.
///
/// `name` and `idle` have no [`Stamp`] here: they are durable facts with a
/// [`Writ`] of their own ([`device::Device`]), one field each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Stamp {
	at: u64,
	by: String,
}

/// **The live groups' merge clocks**, one [`Stamp`] each — the box's own record
/// of which word stands and whose it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Stamps {
	bed: Stamp,
	show: Stamp,
	error: Stamp,
}

/// **One screen as the box holds it**: the live half of the row, the merge
/// clocks beside it, and the acts the box has accepted for it (a redelivery's
/// memory).
///
/// **`name` and `idle` are not here.** They are the device's durable facts
/// ([`device::Device`]), read when the row is answered ([`answered`]) — one home
/// for each, so a device's boot `idle` cannot clobber a hand's `name` by holding
/// a stale copy of it, and neither map can drift from the other.
#[derive(Clone, Debug, Default, PartialEq)]
struct Held {
	/// The row's own merge stamp: the box's clock (ms) of the last accepted act
	/// that landed on this row ([`Stage::at`]'s stored half).
	at: u64,
	/// Who wrote the last accepted act ([`Stage::by`]'s stored half).
	by: String,
	bed: Bed,
	show: Option<Show>,
	error: Option<String>,
	stamps: Stamps,
	/// **The acts this box has accepted for this row**, newest last — the memory a
	/// redelivery is a no-op against (`docs/vidni.md` §7.2's idempotence). Bounded:
	/// the replay a reconnect carries is the last act or two, and an archive of
	/// every press is not a thing a live row needs.
	said: Vec<ActId>,
}

/// One accepted act's identity: its writer's clock, its author and its words.
/// Two presses in one millisecond with *different* words are two acts (the edge
/// §7.2 documents), so the words are part of the identity.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ActId {
	at: u64,
	by: String,
	words: u64,
}

impl ActId {
	fn of(act: &Act) -> Self {
		use std::hash::{Hash, Hasher};
		let mut hasher = std::collections::hash_map::DefaultHasher::new();
		serde_json::to_string(act).unwrap_or_default().hash(&mut hasher);
		ActId {
			at: act.at,
			by: act.by.clone(),
			words: hasher.finish(),
		}
	}
}

/// How many acts a row remembers, so a replay after a reconnect is silent. Small
/// on pourpose: this is not a journal, only the tail a resend retries.
const SAID_KEEP: usize = 8;

impl DB {
	/// **One screen's row** — what a hand's strip reads, and what the picker
	/// lists: the live half the box holds plus the device's durable facts. Owned,
	/// not borrowed: `name`/`idle` live in the fact map, so a row is built when it
	/// is asked for rather than kept in two places.
	pub fn stage(&self, device: &str) -> Option<Stage> { self.cues.stage(device) }

	/// **Fold one act in**, group by group, and answer what moved
	/// ([`StageWrite`]) — the write arm pings the row off `applied` and the
	/// roster off `listed`, not off the clock. `now` is the **box's** clock: it is
	/// the stamp every group the act lands gets, and the clock the picker is
	/// judged on. A patch that would leave a group nobody could draw is refused
	/// here, with the row untouched.
	pub fn stage_act(
		&mut self,
		device: &str,
		act: Act,
		now: u64,
	) -> Result<StageWrite, String> {
		// **The fact is durable before the write is answered** (`docs/persistence.md`,
		// law 2): an act that names `name` or `idle` lands its device row in the
		// spine's `devices` table in one transaction, exactly as a mark or a read
		// does. The live row's own groups are not records and are not written.
		let durable = act.name.is_some() || act.idle.is_some();
		let by = act.by.clone();
		let was = self.cues.device(device).cloned();
		let wrote = self.cues.apply(device, act, now)?;
		if wrote.applied && durable && self.cues.device(device) != was.as_ref() {
			let facts = self.cues.device(device).cloned().unwrap_or_default();
			let mut rows = Rows::default();
			rows.device_put.push((device.to_owned(), facts));
			self.commit(rows, vec![], &by);
		}
		Ok(wrote)
	}

	/// **One pose word** — the row a device reads to learn what it is.
	pub fn pose(&self, device: &str) -> Option<&Pose> { self.cues.pose(device) }

	/// **Fold a device's own word in**, answering whether it was the later one
	/// ([`Pose::later_than`]). A losing word is not a refusal: the writer is handed
	/// the row that stands.
	pub fn pose_apply(&mut self, device: &str, pose: Pose) -> bool {
		self.cues.pose_apply(device, pose)
	}

	/// The screens that are up at `now`, newest first — the picker's list.
	pub fn screens_up(&self, now: u64) -> Vec<(&str, Stage)> { self.cues.up(now) }

	/// **The picker's answer at `now`**, as comparable values ([`ListedRow`]):
	/// the screens that are up, each by **the row a picker draws**. Sorted by
	/// device, because the list's order is a readable convenience and not a change
	/// a write can make. `now` is the box's own clock.
	pub fn listed(&self, now: u64) -> Vec<ListedRow> { self.cues.listed(now) }

	/// How many rows of each kind the box holds, for the "is this a record?"
	/// tests — neither row may leak into a listing.
	#[cfg(test)]
	pub fn counts(&self) -> (usize, usize) { self.cues.counts() }
}

/// Every screen's live row, every pose word, and every device's two facts: one
/// map each, and the last word per device in each. **Two live maps and not one**
/// is the whole fix (`docs/vidni.md` §7.1): a write to either can only ever
/// reach its own map, so a device's word cannot land on a room's state. The third
/// map is the durable half ([`Devices`]) — what a restart keeps — and it is
/// written by the same [`Cues::apply`] and read only when a row is answered.
#[derive(Default)]
pub struct Cues {
	stages: BTreeMap<String, Held>,
	poses: BTreeMap<String, Pose>,
	/// **What outlives the live row** ([`Devices`]): the `name` a hand gave a
	/// device and the `idle` it was pinned to, durable and per device.
	devices: Devices,
}

impl Cues {
	/// **One group lands** (`docs/vidni.md` §7.2): the box accepts the act and
	/// **stamps the group with its own clock**, with the author who wrote it. The
	/// writer's `at` is not compared with anything — that comparison was two
	/// machines' clocks pretending to be one, and it lost a hand's press whenever
	/// the group's last writer was ahead of the press's own lateness. Arrival is the
	/// order; `now` is the box's.
	fn land<T>(stamp: &mut Stamp, now: u64, by: &str, group: &mut T, next: T) {
		*stamp = Stamp {
			at: now,
			by: by.to_owned(),
		};
		*group = next;
	}

	/// **The row a device is answered with** — the live half plus its durable
	/// facts, or `None` when the device has never written a live act.
	///
	/// The fact map is never copied into the live row: [`answered`] is the one
	/// place the two halves meet, so a device's boot `idle` and a hand's `name`
	/// cannot overwrite one another through a stale copy.
	pub fn stage(&self, device: &str) -> Option<Stage> {
		self
			.stages
			.get(device)
			.map(|held| answered(held, self.devices.get(device)))
	}

	/// One device's durable facts, as the spine stores them.
	pub fn device(&self, device: &str) -> Option<&Device> { self.devices.get(device) }

	/// Every device's facts, for [`super::def::DBData`].
	pub fn devices(&self) -> &Devices { &self.devices }

	/// The facts a boot loaded, with no live row beside them yet — a box that
	/// restarted knows the names and the pins, and owes nobody a screen until one
	/// echoes (`docs/vidni.md` §7.1).
	pub fn with_devices(devices: Devices) -> Self {
		Cues {
			devices,
			..Default::default()
		}
	}

	/// **Fold one act in** — the merge rule, in one place (`docs/vidni.md` §7.2).
	///
	/// Each group the act names is patched and **stamped with the box's own
	/// clock**: `now` is the one order this room has. The writer's `at` is the
	/// act's identity, not a clock the box compares — so a hand's press cannot lose
	/// to a faster group's writer, and a device an hour fast cannot freeze its own
	/// row. `bed` and `show` land as **patches**: a field the act names is set, a
	/// field it names as `null` is cleared, a field it leaves alone keeps what it
	/// had. **`name` and `idle` are the device's durable facts** rather than live
	/// state ([`super::device::Device`]), and they land one field each: an act that
	/// names only one leaves the other exactly as it stood, so a device's boot
	/// `idle` cannot clobber a hand's `name` and a hand's rename cannot clear the
	/// idle the screen was showing. A fact whose value did not move is not
	/// rewritten at all, so its stamp and its spine row stay where they were.
	/// An act naming two groups lands whole; a **redelivered** act (the same
	/// clock, author and words this row has already accepted) changes nothing.
	///
	/// The row's own `at`/`by` are the box's stamp of the last accepted act and its
	/// author. A patch that merges into a group nobody could draw (a show with
	/// neither a record nor a list) is **refused**, and the box keeps the row it
	/// had.
	pub fn apply(
		&mut self,
		device: &str,
		act: Act,
		now: u64,
	) -> Result<StageWrite, String> {
		let before = self.listed(now);
		let existed = self.stages.contains_key(device);
		// Worked on a copy: a patch that cannot be merged leaves the box exactly as
		// it was.
		let mut held = self.stages.get(device).cloned().unwrap_or_default();
		// **A redelivery is the same words again**: a reconnect's replay (or a
		// focus re-read) must not re-stamp the row, because a re-stamp is a new
		// `at` and a new `at` is a ping — an idle page repeating itself forever.
		let said = ActId::of(&act);
		if held.said.contains(&said) {
			return Ok(StageWrite {
				applied: false,
				listed: false,
			});
		}
		let stood = self.stage(device);
		let by = act.by.as_str();
		// The durable facts are worked on a copy too: a bed or show patch refused
		// below must leave the device row exactly as it was, name and idle included.
		let mut facts = self.devices.get(device).cloned().unwrap_or_default();
		let held_facts = facts.clone();

		if let Some(name) = &act.name {
			// a blank name is a screen with no name, the same word `null` says
			let name = name.clone().filter(|name| !name.trim().is_empty());
			if facts.name().map(str::to_owned) != name {
				facts.name = name.map(|value| Writ {
					value,
					at: now,
					by: by.to_owned(),
				});
			}
		}
		if let Some(idle) = &act.idle
			&& facts.idle() != Some(idle)
		{
			facts.idle = Some(Writ {
				value: idle.clone(),
				at: now,
				by: by.to_owned(),
			});
		}
		if let Some(bed) = &act.bed {
			let mut next = held.bed.clone();
			// **a clock sample names the body it was read from** ([`Body`], §7.1): a
			// sample of the track a `skip` just left is no word about the item that
			// stands, so its seconds, its length, its `playing` and its anchor are
			// left aside and the row keeps its own second. A stale sample is not the
			// writer's fault, so this is not an `Err`: the row that stands is the
			// answer.
			let quiet = bed.about_another(&next);
			let patch = quiet.as_ref().unwrap_or(bed);
			if !patch.empty() {
				patch.onto(&mut next);
				// the merge stamp is the box's; the sample anchor rode the patch
				next.at = now;
				next.validate()?;
				self::Cues::land(&mut held.stamps.bed, now, by, &mut held.bed, next);
			}
		}
		if let Some(show) = &act.show {
			match show {
				None => {
					self::Cues::land(&mut held.stamps.show, now, by, &mut held.show, None);
				},
				Some(original) => {
					// a film's clock carries its film's body too ([`Body`]): a sample
					// of the film a hand just replaced or dismissed is not the new
					// picture's second, and it is no `Err` either — nothing to land
					let quiet = original.about_another(held.show.as_ref());
					let patch = quiet.as_ref().unwrap_or(original);
					if !patch.empty() {
						let mut next = held.show.clone().unwrap_or_default();
						patch.onto(&mut next);
						next.at = now;
						next.validate()?;
						self::Cues::land(&mut held.stamps.show, now, by, &mut held.show, Some(next));
					}
				},
			}
		}
		if let Some(error) = &act.error {
			let error = error.clone().filter(|word| !word.is_empty());
			self::Cues::land(&mut held.stamps.error, now, by, &mut held.error, error);
		}

		// **A row nothing could list is not kept** (§7.1): judged against the box's
		// own clock, so a browser minting a fresh device id a load grows the map by
		// a few minutes' reloads, not by every reload ever. The device's facts are
		// not pruned with it: they are what survives a quiet screen and a restart.
		let window = STAGE_FRESH_MS + CUE_STALE_MS;
		self
			.stages
			.retain(|_, held| now.saturating_sub(held.at) <= window);

		// **The row is compared as a reader sees it**: the live half and the facts,
		// never the box's stamps (the row's own are set below and a group's never
		// ride the answered row). A fact whose value did not move is not rewritten,
		// so its stamp and its spine row stay where they were.
		let next = answered(&held, Some(&facts));
		let applied = !existed || stood.as_ref() != Some(&next);
		let facts_moved = facts != held_facts;
		if applied {
			held.at = now;
			held.by = act.by.clone();
		}
		held.said.push(said);
		if held.said.len() > SAID_KEEP {
			held.said.remove(0);
		}
		self.stages.insert(device.to_owned(), held);
		if facts_moved {
			self.devices.put(device, facts);
		}
		// **The roster is a list, not a clock** (§7.1): it re-lists exactly when the
		// row a picker draws moved (`ListedRow` — the row without the box's stamps),
		// so a beat's clock and a hand's seek both re-list it, and a write that only
		// re-stamped a group does not. No budget, no bucket: a timer that expired is
		// not a change a person can see.
		let listed = before != self.listed(now);
		Ok(StageWrite { applied, listed })
	}

	/// **The row a screen may adopt at `now`** (`docs/vidni.md` §7.6): the row
	/// that stands, unless it is too old to say what the room is
	/// ([`Stage::stale`]). A later act replaces an older group by
	/// [`Cues::apply`]'s own law, so this is the standing row and nothing else.
	pub fn fresh(&self, device: &str, now: u64) -> Option<Stage> {
		self.stage(device).filter(|stage| !stage.stale(now))
	}

	/// The pose word this device last wrote.
	pub fn pose(&self, device: &str) -> Option<&Pose> { self.poses.get(device) }

	/// **Fold a device's own word in**: keep it when it is later than what stood,
	/// and answer whether it was kept. A losing word is not an error — the writer
	/// is handed the row that won instead. **A hand cannot pose a device**
	/// (`docs/vidni.md` §1): a row whose author is not the device it addresses is
	/// never kept, so the map has no foreign word in it even if a caller forgets
	/// the door's own check.
	pub fn pose_apply(&mut self, device: &str, pose: Pose) -> bool {
		if pose.by != device {
			return false;
		}
		match self.poses.get(device) {
			Some(held) if !pose.later_than(held) => false,
			_ => {
				// **A row nothing could read is not kept** (§7.6): the window is
				// [`Stage::stale`]'s edge plus [`AUTHORITY_MS`]. The pose is the device's
				// own word, so its clock is that device's — nothing here is a room's
				// freshness.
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
	/// screen that is up, by its device and **the row a picker draws**
	/// ([`ListedRow`] — the row with the box's stamps left out). Sorted by device —
	/// the drawn order is the newest-first of [`Cues::up`], which is a convenience
	/// of reading and not a change a write can make. `now` is the box's clock, the
	/// only clock this filter and the row's own `at` are compared on.
	pub fn listed(&self, now: u64) -> Vec<ListedRow> {
		let mut rows: Vec<ListedRow> = self
			.stages
			.iter()
			.filter(|(_, held)| now.saturating_sub(held.at) <= STAGE_FRESH_MS)
			.map(|(device, held)| {
				(
					device.clone(),
					drawn(&answered(held, self.devices.get(device))),
				)
			})
			.collect();
		rows.sort_by(|a, b| a.0.cmp(&b.0));
		rows
	}

	/// **The screens that are up, right now**: rows whose own `at` — the box's
	/// stamp of the last accepted act — is fresh ([`STAGE_FRESH_MS`]), newest
	/// first. This is the picker's whole directory — there is no other device list
	/// on the box, and a `pose` row is a device's own word, never a screen saying it is
	/// (`docs/vidni.md` §7.1, §7.4). **A durable fact is not a row here**: a box
	/// that restarted holds the names and the pins and lists no screen until one
	/// echoes again.
	pub fn up(&self, now: u64) -> Vec<(&str, Stage)> {
		let mut rows: Vec<(&str, Stage)> = self
			.stages
			.iter()
			.filter(|(_, held)| now.saturating_sub(held.at) <= STAGE_FRESH_MS)
			.map(|(device, held)| (device.as_str(), answered(held, self.devices.get(device))))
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
	use std::path::Path;

	use common::test_env::TmpDir;
	use serde_json::json;

	use super::*;
	use crate::db::spine::{Spine, adopt, load};

	/// A temp spine and the door that opens it — the shape `db::spine`'s own
	/// tests use, because `DB::default()` has no spine and a restart needs one.
	fn tmp(test: &str) -> TmpDir { TmpDir::new("chunk_cue_facts", test) }

	fn spine_at(dir: &Path) -> Spine { Spine::open(&dir.join("chunk.spine.redb")).unwrap() }

	/// **The box's clock for a cell that is not about the clock**: the act's own
	/// clock, i.e. the instant the box would accept it with nothing else in
	/// flight. Cells that *are* about the clock call `apply` with an explicit
	/// `now` (the box's) instead — that is the whole of what the stamp separates.
	impl Cues {
		fn tell(&mut self, device: &str, act: Act) -> Result<StageWrite, String> {
			let now = act.at;
			self.apply(device, act, now)
		}
	}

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
			sampled_at: Some(Some(at)),
			body: None,
		}
	}

	/// A bed on one record, as a patch (the list's two fields cleared).
	fn lone(record: &str, at: u64) -> BedPatch {
		BedPatch {
			record: Some(Some(record.into())),
			kind: Some(None),
			source: Some(None),
			playing: Some(Some(true)),
			sampled_at: Some(Some(at)),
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
				sampled_at: Some(Some(at)),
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
		cues.tell("tv", act(8, "phone")).unwrap();
		cues.tell("tv", named).unwrap();
		assert_eq!(cues.stage("tv").unwrap().name.as_deref(), Some("Kitchen"));
		cues.tell("tv", blank).unwrap();
		assert_eq!(
			cues.stage("tv").unwrap().name,
			None,
			"a blank name is a screen with none"
		);
		// …and `null` is the same word, said the other way
		assert!(
			cues
				.tell("tv", Act {
					name: Some(Some("Kitchen".into())),
					..act(9, "phone")
				})
				.unwrap()
				.applied
		);
		assert!(
			cues
				.tell("tv", Act {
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
			.tell("tv", Act {
				bed: Some(bed(1_000, 12.5, true)),
				..act(1_000, "tv")
			})
			.unwrap();
		let whole = cues.stage("tv").unwrap().bed.clone();
		assert_eq!(whole.kind, "album");
		assert_eq!(whole.duration, 242.0);

		// **the amendment's own example**: a hand's skip names three fields
		assert!(cues.tell("tv", skip(1_001, "phone", 2)).unwrap().applied);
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
				.tell("tv", Act {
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
				.tell("tv", Act {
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
				.tell("tv", Act {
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
				.tell("tv", Act {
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
				.tell("tv", present(1_006, "phone", "babab_dafilm", "video"))
				.unwrap()
				.applied
		);
		assert!(
			cues
				.tell("tv", Act {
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
			.tell("tv", Act {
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

	/// **A later arrival is the later word, for its own group only**
	/// (`docs/vidni.md` §7.2, the one-clock pass): the box owns the merge, so an
	/// act whose *writer's* clock is behind the group's still lands — that
	/// comparison was two machines' clocks pretending to be one, and it lost a
	/// hand's press whenever the group's last writer was ahead. What a group keeps
	/// is that an act naming one group touches nothing else.
	#[test]
	fn a_later_arrival_is_the_later_word_for_its_own_group_only() {
		let mut cues = Cues::default();
		let load = Act {
			bed: Some(bed(1_000, 0.0, true)),
			show: Some(None),
			..act(1_000, "phone")
		};
		assert!(cues.tell("tv", load).unwrap().applied);

		// a `present` at 999 — behind the bed's own writer's clock — lands anyway:
		// the box, not that clock, is the order (`a_skewed_writer_lands_and_the_box_
		// stamps_its_own_clock` is the same law from the other side)
		let wrote = cues.tell("tv", present(999, "tablet", "babab_daccc", "note")).unwrap();
		assert!(wrote.applied, "arrival is the order, not the writer's clock");
		assert!(cues.stage("tv").unwrap().show.is_some());

		// a `skip` that arrives next lands on the bed alone, and the note stays up
		assert!(cues.tell("tv", skip(998, "phone", 3)).unwrap().applied);
		let held = cues.stage("tv").unwrap();
		assert_eq!(held.bed.index, 3, "the hand's skip landed");
		assert_eq!(
			held.show.as_ref().unwrap().record,
			"babab_daccc",
			"and the note stayed up"
		);
		assert_eq!(held.at, 998, "the row is the box's stamp of the last act");
		assert_eq!(held.by, "phone");
	}

	/// **Two writers in one millisecond both land, and arrival is the order** —
	/// the rule the box owns (`docs/vidni.md` §7.2): the writer's `at` is the act's
	/// identity, not a clock the box compares, so two presses at one millisecond
	/// are two acts and the later arrival is the later word. The same act again is
	/// a redelivery and changes nothing.
	#[test]
	fn arrival_is_the_order_and_the_same_act_again_is_the_same_row() {
		let mut cues = Cues::default();
		let t = 5_000;
		assert!(
			cues
				.tell("tv", Act {
					bed: Some(bed(t, 0.0, true)),
					..act(t, "zoe")
				})
				.unwrap()
				.applied
		);
		// Amy's act is the same millisecond and arrives later, so it lands — the
		// box is the one order, and it does not sort the two hands' clocks
		let wrote = cues
			.tell("tv", Act {
				bed: Some(bed(t, 9.0, true)),
				..act(t, "amy")
			})
			.unwrap();
		assert!(wrote.applied, "the later arrival is the later word");
		let held = cues.stage("tv").unwrap();
		assert_eq!(held.bed.position, 9.0, "amy's bed stands");
		assert_eq!(held.by, "amy");

		// The same hand at the same millisecond is the same words again.
		let again = cues
			.tell("tv", Act {
				bed: Some(bed(t, 9.0, true)),
				..act(t, "amy")
			})
			.unwrap();
		assert!(!again.applied, "a redelivery changes nothing");
		assert!(!again.listed, "…and pings nothing");
	}

	/// **An act naming two groups lands whole** (`docs/vidni.md` §7.1): a `load`
	/// is `{bed, show: null}` in one act, so a reader never sees a new song under
	/// a dead picture — and a half-landed act is impossible by construction.
	#[test]
	fn an_act_naming_two_groups_lands_whole() {
		let mut cues = Cues::default();
		cues
			.tell("tv", present(500, "phone", "babab_daccc", "note"))
			.unwrap();
		cues
			.tell("tv", Act {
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
		let wrote = cues.tell("tv", load.clone()).unwrap();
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
				.tell("tv", present(1_001, "phone", "babab_daccc", "note"))
				.unwrap()
				.applied
		);
		assert!(
			cues
				.tell("tv", Act {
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
		assert!(cues.tell("tv", one.clone()).unwrap().applied);
		let stood = cues.stage("tv").unwrap().clone();

		let again = cues
			.tell("tv", Act::parse(&one.to_json().to_string()).unwrap())
			.unwrap();
		assert!(!again.applied, "the same words are not news");
		assert!(!again.listed);
		assert_eq!(
			cues.stage("tv").unwrap(),
			stood,
			"and the row is the very same row"
		);

		// **the edge is the clock, not memory**: an act at the *same* millisecond with
		// different words is a second press, and it lands — the merge compares `at`,
		// so equality is a redelivery's shape and a same-millisecond race alike, and
		// the words are what tell them apart
		assert!(
			cues.tell("tv", skip(1_000, "tablet", 7)).unwrap().applied,
			"the same clock, another word"
		);
		assert_eq!(cues.stage("tv").unwrap().bed.index, 7);
		assert_eq!(
			cues.stage("tv").unwrap().by,
			"tablet",
			"and the row names who said it last"
		);
	}

	/// **The three merge laws a page's room fake must keep** (`docs/vidni.md` §7.2;
	/// `docs/vidni.reaudit.md` §2.2, where the fake in `web/common/stores/room.js`
	/// had already drifted on two of them). A JS cell names the same three
	/// statements; this is the box they are checked against.
	#[test]
	fn the_three_merge_laws_a_page_must_keep() {
		// **1. an `until` change re-lists**: a hold re-stamps the row *and* moves a
		// fact a picker draws (the `show`'s `until` is in `ListedRow`'s fold)
		let mut cues = Cues::default();
		let cast = present(1_000, "phone", "babab_daccc", "note");
		assert!(cues.apply("tv", cast, 1_000).unwrap().applied);
		assert_eq!(cues.stage("tv").unwrap().show.as_ref().unwrap().until, None);
		let hold = Act {
			show: Some(Some(ShowPatch {
				until: Some(Some(2_000)),
				..ShowPatch::default()
			})),
			..act(2_000, "phone")
		};
		assert_eq!(
			cues.apply("tv", hold, 2_000).unwrap(),
			StageWrite {
				applied: true,
				listed: true,
			},
			"a hold is a press, not a clock sample"
		);
		assert_eq!(
			cues.stage("tv").unwrap().show.as_ref().unwrap().until,
			Some(2_000)
		);
		assert_eq!(cues.stage("tv").unwrap().at, 2_000, "the box's own stamp");

		// **2. a refused act stamps nothing and does not advance the clock**: the
		// post-merge show names no body, so the act is refused and the row that
		// stands is the whole answer
		let mut cues = Cues::default();
		assert!(
			cues
				.apply("tv", present(1_000, "phone", "babab_daccc", "note"), 1_000)
				.unwrap()
				.applied
		);
		let stood = cues.stage("tv").unwrap().clone();
		let why = cues
			.apply(
				"tv",
				Act {
					show: Some(Some(ShowPatch {
						record: Some(None),
						..ShowPatch::default()
					})),
					..act(2_000, "phone")
				},
				2_000,
			)
			.unwrap_err();
		assert!(
			why.contains("record"),
			"the merged show names nothing: {why}"
		);
		assert_eq!(
			cues.stage("tv").unwrap().at,
			stood.at,
			"a refused act is not a stamp"
		);
		assert_eq!(
			cues.stage("tv").unwrap(),
			stood,
			"…and every field is exactly what stood"
		);
		// …and a good act after it lands with the later `now`, not the refused one's
		assert!(
			cues
				.apply("tv", present(3_000, "phone", "babab_dadad", "note"), 4_000)
				.unwrap()
				.applied
		);
		assert_eq!(
			cues.stage("tv").unwrap().at,
			4_000,
			"the refusal left the clock where it was"
		);
		assert_eq!(
			cues.stage("tv").unwrap().show.as_ref().unwrap().record,
			"babab_dadad"
		);

		// **3. a redelivery does not re-stamp**: the same words again, with the
		// box's clock a good deal later, is silent and keeps the first stamp
		let mut cues = Cues::default();
		let cast = present(1_000, "phone", "babab_daccc", "note");
		assert!(cues.apply("tv", cast.clone(), 1_000).unwrap().applied);
		let stood = cues.stage("tv").unwrap().clone();
		assert_eq!(
			cues.apply("tv", cast, 9_000).unwrap(),
			StageWrite {
				applied: false,
				listed: false,
			},
			"the same words are not news, however late they arrive"
		);
		assert_eq!(
			cues.stage("tv").unwrap().at,
			1_000,
			"the first stamp stands"
		);
		assert_eq!(
			cues.stage("tv").unwrap(),
			stood,
			"…and the row did not move"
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
				sampled_at: Some(Some(1_000)),
				..ShowPatch::default()
			})),
			error: Some(Some("media".into())),
		};
		assert!(cues.tell("tv", all).unwrap().applied);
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
					"sampled_at": 1_000,
				},
				"show": {"record": "babab_daccc", "kind": "note", "at": 1_000, "sampled_at": 1_000},
				"error": "media",
			})
		);

		// a resting screen is the same shape with the empty words said the one way:
		// no name, no error, the gear, a bed of nothing
		let mut quiet = Cues::default();
		quiet
			.tell("phone", Act {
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
				"bed": {"index": 0, "position": 0.0, "duration": 0.0, "playing": false, "at": 0, "sampled_at": 0},
				"show": null,
			})
		);
		// …and a bed on one record is the list's absence, said by leaving it off
		let mut one = Cues::default();
		one
			.tell("tv", Act {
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
				.tell("tv", Act {
					bed: Some(bed(1_000, 12.0, true)),
					..act(1_000, "tv")
				})
				.unwrap()
				.applied
		);
		// a hand puts a note up at its own clock
		assert!(
			cues
				.tell("tv", present(1_001, "phone", "babab_daccc", "note"))
				.unwrap()
				.applied
		);
		// **a late sample of the old bed lands too** — the box owns the order, and a
		// device's own stream is ordered, so what a hand's note must survive is the
		// *beat*, not a stale clock (the note's own group is not named by it)
		assert!(
			cues
				.tell("tv", Act {
					bed: Some(bed(999, 20.0, true)),
					..act(999, "tv")
				})
				.unwrap()
				.applied,
			"the box's arrival is the order"
		);
		let held = cues.stage("tv").unwrap();
		assert_eq!(held.bed.position, 20.0);
		assert_eq!(held.show.as_ref().unwrap().record, "babab_daccc");

		// the device's next beat lands on the bed and leaves the note exactly as it is
		assert!(
			cues
				.tell("tv", Act {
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
				.tell("tv", Act {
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
	}

	/// **The picker's answer is the row a picker draws, minus the box's stamps**
	/// (`docs/vidni.md` §7.1): the comparison a write makes before it pings the
	/// roster ([`StageWrite::listed`]). Everything the row *says* is in it — the
	/// device, its `name`, its `idle`, what the bed plays, its clock and anchor,
	/// whether it is playing, the `show` over it — and everything the box *stamps*
	/// is out: the row's `at`/`by` and each group's `at`, which every accepted act
	/// rewrites, and `age_ms`, which is recomputed on every answer.
	///
	/// Three statements, and the third is the one a tempting shortcut gets wrong:
	/// **a clock that moved re-lists** (a beat's sample is a fact a picker draws,
	/// and one ping a beat per screen is also what keeps a screen inside the hand's
	/// fresh window); **a write that changed nothing a picker draws is silent**,
	/// though the box stamped it; and **the fold does not move with the clock or
	/// the answer** — a comparison that carried `age_ms` would re-list on every
	/// write, and a bucket on it would re-list on a timer.
	#[test]
	fn the_pickers_answer_is_the_row_it_draws_and_not_the_boxs_stamps() {
		let mut cues = Cues::default();
		assert!(
			cues
				.tell("tv", Act {
					bed: Some(bed(1_000, 0.0, true)),
					..act(1_000, "tv")
				})
				.unwrap()
				.listed,
			"a screen appearing moves the list"
		);
		let before = cues.listed(1_000);
		let (device, row) = &before[0];
		assert_eq!(device, "tv");
		assert_eq!(row["bed"]["position"], json!(0.0));
		assert_eq!(row["bed"]["playing"], json!(true));
		assert_eq!(row["idle"], json!("gear"));
		assert_eq!(
			row["bed"]["sampled_at"],
			json!(1_000),
			"the anchor a picker ticks its bar from is drawn"
		);
		assert!(row.get("at").is_none(), "the row's stamp is not a drawing");
		assert!(row.get("by").is_none(), "…nor is the author who stamped it");
		assert!(row["bed"].get("at").is_none(), "…nor the group's stamp");
		assert!(
			row.get("age_ms").is_none(),
			"and no answer's arithmetic is in the fold"
		);

		// **a clock that moved is a picker's change.** A beat says where the
		// element is; a picker draws its second from `position`/`sampled_at`, and
		// the same ping is what keeps a playing screen inside `STAGE_FRESH_MS` on
		// the hand (`cue.js::fresh_rows` ages a row by its own `age_ms`), so a beat
		// is a change the roster must say.
		assert!(
			cues
				.tell("tv", Act {
					bed: Some(bed(2_000, 1.5, true)),
					..act(2_000, "tv")
				})
				.unwrap()
				.listed,
			"a beat's sample re-lists: the clock is drawn"
		);
		assert_ne!(cues.listed(2_000), before);

		// **a hand's seek re-lists too** — the reason the page's old shortcut
		// existed: an intent names a second and no anchor, and the picker's clock
		// jumps to it.
		assert!(
			cues
				.tell("tv", Act {
					bed: Some(BedPatch {
						position: Some(Some(42.0)),
						..BedPatch::default()
					}),
					..act(2_500, "phone")
				})
				.unwrap()
				.listed,
			"a seek moves a fact the picker draws"
		);
		assert_eq!(cues.stage("tv").unwrap().bed.position, 42.0);

		// **a write that changed nothing a picker draws is silent** — the same
		// words again under a new stamp. `applied` is true (the box stamped the
		// group and the row); `listed` must be false: a fold that compared `at`, a
		// group's `at` or the served `age_ms` would say the list moved here, which
		// is the mistake this rule exists to not make.
		let stood = cues.stage("tv").unwrap().bed.clone();
		let again = cues
			.tell("tv", Act {
				bed: Some(BedPatch {
					position: Some(Some(stood.position)),
					duration: Some(Some(stood.duration)),
					playing: Some(Some(stood.playing)),
					sampled_at: Some(Some(stood.sampled_at)),
					..BedPatch::default()
				}),
				..act(3_000, "tv")
			})
			.unwrap();
		assert!(again.applied, "the group was stamped again");
		assert!(!again.listed, "and no picker could see it");

		// **and the fold does not move with the clock**: `listed` is a function of
		// the rows, not of the `now` it is asked at, so the same rows compare equal
		// a good while later (inside the fresh window, so the filter is not what is
		// being read)
		assert_eq!(cues.listed(3_000), cues.listed(30_000), "no age in the fold");

		// **a press that chose something re-lists** (`docs/vidni.md` §7.1): the
		// roster row is the whole row a picker draws its words from, so a show
		// coming up must reach every picker's copy at once — a picker that only heard
		// about `name`/`playing`/`idle` would carry the old still until the next beat
		assert!(
			cues
				.tell("tv", present(17_000, "phone", "babab_daccc", "note"))
				.unwrap()
				.listed,
			"a show is a press that chose something"
		);
		// playing is
		assert!(
			cues
				.tell("tv", Act {
					bed: Some(bed(17_500, 1.5, false)),
					..act(17_500, "tv")
				})
				.unwrap()
				.listed
		);
		// a name is
		assert!(
			cues
				.tell("tv", Act {
					name: Some(Some("the kitchen".into())),
					..act(18_000, "phone")
				})
				.unwrap()
				.listed
		);
		let named = cues.listed(18_000);
		// an idle is
		let pinned = Act {
			idle: Some(json!({"record": "babab_dabab", "kind": "audio"})),
			..act(18_500, "phone")
		};
		assert!(cues.tell("tv", pinned).unwrap().listed);
		assert_ne!(cues.listed(18_500), named);

		// a film's playing is the screen playing, even with the bed stopped
		let film = Act {
			show: Some(Some(ShowPatch {
				record: Some(Some("babab_dafilm".into())),
				kind: Some(Some("video".into())),
				playing: Some(Some(true)),
				sampled_at: Some(Some(19_000)),
				..ShowPatch::default()
			})),
			..act(19_000, "tv")
		};
		assert!(
			cues.tell("tv", film).unwrap().listed,
			"a playing film is drawn by the picker too"
		);

		// and the list is a set: a device appearing, and no row past the window
		assert!(
			cues
				.tell("phone", Act {
					bed: Some(bed(19_000, 0.0, false)),
					..act(19_000, "phone")
				})
				.unwrap()
				.listed
		);
		assert_eq!(cues.listed(19_000).len(), 2, "a second screen appears");
		assert_eq!(
			cues.listed(19_000 + STAGE_FRESH_MS + 1),
			Vec::new(),
			"quiet past the window is not up"
		);
	}

	/// **The picker is the fresh rows and nothing else.**
	#[test]
	fn only_a_fresh_row_is_a_screen_that_is_up() {
		let mut cues = Cues::default();
		cues
			.tell("tv", Act {
				bed: Some(bed(1_000, 0.0, false)),
				..act(1_000, "tv")
			})
			.unwrap();
		// a pose word against a device that never echoed is not a screen that is up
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

	/// **A stale row drops out of the picker but is still there for a while** —
	/// the screen went quiet, so nothing says what it is doing; the box keeps the
	/// row until its prune window (§7.6), so a reader may still re-read it.
	#[test]
	fn a_stale_row_drops_out_but_is_still_there() {
		let mut cues = Cues::default();
		cues
			.tell("tv", Act {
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
			"…and the row is still there to be re-read"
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
		assert!(cues.tell("tv", pinned).unwrap().applied);
		assert_eq!(
			cues.stage("tv").unwrap().idle,
			json!({"record": "babab_dabab", "kind": "note"})
		);
		// the gear is one word, which is the way back to "no pin"
		assert!(
			cues
				.tell("tv", Act {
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
		assert_eq!(
			up.sampled_at,
			Some(Some(5)),
			"the writer's clock rides as the sample anchor beside its seconds"
		);
		assert_eq!(up.until, None, "a cast ends when a hand says so");

		// a reel's own clock and its own index
		let reel = Act {
			show: Some(Some(ShowPatch {
				list: Some(Some(List {
					kind: "reel".into(),
					source: "reel:ferry".into(),
				})),
				index: Some(Some(3)),
				sampled_at: Some(Some(10)),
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
			sampled_at: Some(Some(11)),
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
			.tell("tv", present(1_000, "phone", "babab_daccc", "note"))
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
				.and_then(|act| cues.tell("tv", act).map(|_| ()))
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
			.tell("tv", Act {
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
				.tell("tv", Act {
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
				.tell("tv", Act {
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
				.tell("tv", Act {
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
				.tell("tv", Act {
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
	/// `pause`, `seek` — as they ride the wire, and the closed word that remains
	/// closed (`error`). A `pose` is no stage group at all: it has a row of its own
	/// (§7.10), and its words are closed there instead.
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
				.tell("tv", Act {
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
				.tell("tv", Act {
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

		// **a replay is recognised and silent**: a device's queue retries the last
		// act after a reconnect, and the box's memory of what it accepted for this
		// row is what keeps the refusal from coming back (`Cues::apply`'s dedup)
		assert!(
			!cues
				.tell("tv", Act {
					error: Some(Some("media".into())),
					..act(2_000, "tv")
				})
				.unwrap()
				.applied
		);
		assert_eq!(cues.stage("tv").unwrap().error, None, "the clear stands");
		// a *later* act is the later word: who may write this group is a client
		// rule (`docs/vidni.md` §7.1), and the one writer's stream is ordered
		assert!(
			cues
				.tell("tv", Act {
					error: Some(Some("unknown".into())),
					..act(2_002, "tv")
				})
				.unwrap()
				.applied
		);
		assert!(
			cues
				.tell("tv", Act {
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

	/// **A row older than two minutes is not state a woken screen adopts**
	/// (`docs/vidni.md` §7.6), and the boundary is exact: two minutes old is stale,
	/// two minutes less a millisecond is not. A row whose clock is ahead of the
	/// reader's is skew, never age.
	#[test]
	fn a_row_older_than_two_minutes_is_no_state_to_adopt() {
		assert_eq!(CUE_STALE_MS, 120_000, "two minutes, in the file's own ms");
		let mut cues = Cues::default();
		cues.tell("tv", skip(1_000_000, "phone", 1)).unwrap();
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
			"the box's clock does not run back: a stamp ahead of `now` is no age"
		);
	}

	/// **`pose/{device}` is the device's own word, and it never touches the
	/// room's row** (`docs/vidni.md` §1, §7.10): `{word, at, by}`, later wins by
	/// `(at, by)` on the device's own clock, a write naming any other author is
	/// never kept, and a word that is not a pose is refused rather than stored.
	#[test]
	fn a_pose_is_the_devices_own_word_and_it_stays_out_of_the_row() {
		let word_of = |word: &str, at: u64, by: &str| {
			Pose::parse(&json!({"word": word, "at": at, "by": by}).to_string())
		};
		for word in POSE_WORDS {
			assert_eq!(word_of(word, 5, "phone").unwrap().word, word);
		}
		for bad in ["square", "SCREEN", "hand ", ""] {
			let err = word_of(bad, 5, "phone")
				.err()
				.unwrap_or_else(|| panic!("'{bad}' is no pose"));
			assert!(err.contains("auto | screen | hand"), "{err}");
		}
		assert!(
			Pose::parse(r#"{"word":"hand","at":5}"#).is_err(),
			"no author, no word"
		);
		assert!(
			Pose::parse(r#"{"word":"hand","by":"a"}"#).is_err(),
			"no clock, no order"
		);

		// later wins — the device's own clock, and a redelivery in the same
		// millisecond is not a second word
		let mut cues = Cues::default();
		assert!(cues.pose_apply("tv", word_of("hand", 100, "tv").unwrap()));
		assert!(
			!cues.pose_apply("tv", word_of("screen", 99, "tv").unwrap()),
			"an earlier clock loses"
		);
		assert_eq!(cues.pose("tv").unwrap().word, "hand");
		assert!(
			cues.pose_apply("tv", word_of("screen", 101, "tv").unwrap()),
			"a later clock wins"
		);
		assert_eq!(cues.pose("tv").unwrap().word, "screen");
		assert!(
			!cues.pose_apply("tv", word_of("screen", 101, "tv").unwrap()),
			"a redelivered word is no second word"
		);
		// **a hand cannot pose a device** (§1): a row naming any other author is
		// never kept, and the word that stood stands
		assert!(
			!cues.pose_apply("tv", word_of("auto", 102, "phone").unwrap()),
			"a foreign author is no pose"
		);
		assert_eq!(
			cues.pose("tv").unwrap().word,
			"screen",
			"…and stores nothing"
		);

		// the pose word is not the room: the stage row is untouched, and neither map
		// can clear the other
		cues
			.tell("tv", Act {
				bed: Some(bed(100, 0.0, true)),
				..act(100, "tv")
			})
			.unwrap();
		assert_eq!(cues.counts(), (1, 1), "one row and one word");
		assert_eq!(cues.stage("tv").unwrap().bed.position, 0.0);
		assert_eq!(
			cues.pose("tv").unwrap().word,
			"screen",
			"…and the word is the whole of the pose"
		);
	}

	/// **The stage row carries no `pose`, and that is the deletion the re-audit
	/// asked for** (`docs/vidni.reaudit.md` §1's *two homes, one dead*):
	/// `pose/{device}` is the one home of the pose, so a stage act that names only a
	/// `pose` names no group at all and is refused, and a served row has no `pose`
	/// key for a hand to fill or a reader to trust.
	#[test]
	fn a_stage_row_carries_no_pose_and_an_act_naming_only_one_is_refused() {
		// **whatever the word**, a pose alone is not an act: it names no group
		for word in POSE_WORDS {
			let why = Act::parse(&json!({"at": 200, "by": "tv", "pose": word}).to_string())
				.err()
				.unwrap_or_else(|| panic!("a pose alone is no act ('{word}')"));
			assert!(why.contains("state, not verbs"), "{why}");
		}

		// **and it is not a group beside a real one either**: the field the wire
		// carries is dropped, because there is nowhere to land it
		assert_eq!(
			Act::parse(
				&json!({"at": 201, "by": "tv", "pose": "hand", "name": "Kitchen"}).to_string()
			)
			.unwrap(),
			Act {
				name: Some(Some("Kitchen".into())),
				..act(201, "tv")
			},
			"a pose rides nothing"
		);

		// **the served row has no `pose` key**, and its frozen shape is the rest
		let mut cues = Cues::default();
		assert!(
			cues
				.tell("tv", Act {
					bed: Some(bed(100, 0.0, true)),
					..act(100, "tv")
				})
				.unwrap()
				.applied
		);
		let served = cues.stage("tv").unwrap().to_json();
		let keys: Vec<String> = served
			.as_object()
			.map(|row| row.keys().cloned().collect())
			.unwrap_or_default();
		assert_eq!(
			keys,
			["at", "bed", "by", "idle", "show"],
			"the frozen shape, and a pose is not in it: {served}"
		);
		assert!(
			served.get("pose").is_none(),
			"no second home on the wire: {served}"
		);
	}

	/// **Two machines' clocks are no longer compared, so a skewed writer lands**
	/// (`docs/vidni.md` §6, the one-clock pass): a press from a hand an hour ahead
	/// of the box, and one an hour behind, both land — the box stamps the group it
	/// moved with **its own** clock (`b.at`), and the row stays fresh because age is
	/// the box's. The old refusal (`clock_skew`) is gone with the comparison: it
	/// used to make a device whose clock was wrong unable to say anything at all.
	#[test]
	fn a_skewed_writer_lands_and_the_box_stamps_its_own_clock() {
		let box_now = 4_000_000_000u64;
		let mut cues = Cues::default();
		// an hour ahead, and an hour behind: arrival is the order, not the clock
		assert!(
			cues
				.apply(
					"fast",
					Act {
						bed: Some(bed(box_now + 3_600_000, 0.0, true)),
						..act(box_now + 3_600_000, "fast")
					},
					box_now
				)
				.unwrap()
				.applied
		);
		assert!(
			cues
				.apply(
					"slow",
					Act {
						bed: Some(bed(box_now - 3_600_000, 0.0, true)),
						..act(box_now - 3_600_000, "slow")
					},
					box_now
				)
				.unwrap()
				.applied
		);
		for (device, sampled) in [("fast", box_now + 3_600_000), ("slow", box_now - 3_600_000)] {
			let held = cues.stage(device).unwrap();
			assert_eq!(held.at, box_now, "the row is stamped by the box's clock");
			assert_eq!(held.bed.at, box_now, "…and so is the group it moved");
			assert_eq!(
				held.bed.sampled_at, sampled,
				"…while the sample anchor is the writer's own clock beside its seconds"
			);
		}
		// …and a screen whose clock is an hour behind still appears in the picker
		assert!(
			cues.up(box_now).iter().any(|(device, _)| *device == "slow"),
			"a device's own clock never decides whether it is up"
		);

		// **a hand's press with a clock behind the group's writer's still lands**:
		// the audit's *"a hand's press loses silently whenever it lands while the
		// group's writer clock is ahead"* cannot happen, because nothing compares
		// the two. The box's now is between them and is the only order.
		let later = box_now + 1_000;
		assert!(
			cues
				.apply(
					"fast",
					Act {
						bed: Some(BedPatch {
							playing: Some(Some(false)),
							..BedPatch::default()
						}),
						..act(box_now - 3_600_000, "phone")
					},
					later
				)
				.unwrap()
				.applied,
			"a hand an hour slow pauses the room"
		);
		assert!(!cues.stage("fast").unwrap().bed.playing);
		assert_eq!(cues.stage("fast").unwrap().bed.at, later, "the box stamped it");
	}

	/// **The row is served with the box's own age, and a position with no sample
	/// anchor does not tick** (`docs/vidni.md` §7.1, §7.2): `json_at` folds `age_ms`
	/// into the wire shape — the one freshness fact a reader can use without ever
	/// subtracting its own clock from a writer's — and a hand's `seek` (a second
	/// without a device sample) clears the anchor so a bar cannot extrapolate the
	/// old body's sample into the new second. The device's next beat re-anchors it.
	#[test]
	fn the_served_row_carries_the_boxs_age_and_an_intent_carries_no_anchor() {
		let box_now = 4_000_000u64;
		let mut cues = Cues::default();
		let mut whole = bed(box_now - 3_000, 12.0, true);
		whole.index = Some(Some(2));
		assert!(
			cues
				.apply(
					"tv",
					Act {
						bed: Some(whole),
						..act(box_now, "tv")
					},
					box_now
				)
				.unwrap()
				.applied
		);
		// the row's age is the box's own, not the writer's clock's difference
		let wire = cues.stage("tv").unwrap().json_at(box_now + 500);
		assert_eq!(wire["age_ms"], json!(500));
		assert_eq!(wire["bed"]["sampled_at"], json!(box_now - 3_000));
		assert_eq!(wire["bed"]["at"], json!(box_now));

		// **a hand's seek**: a second with no anchor is an intent, and it does not
		// tick — the box clears the anchor with it
		assert!(
			cues
				.apply(
					"tv",
					Act {
						bed: Some(BedPatch {
							position: Some(Some(30.0)),
							..BedPatch::default()
						}),
						..act(box_now - 1, "phone")
					},
					box_now + 1
				)
				.unwrap()
				.applied
		);
		let held = cues.stage("tv").unwrap();
		assert_eq!(held.bed.position, 30.0, "the hand's second landed");
		assert_eq!(held.bed.sampled_at, 0, "and it carries no sample anchor");

		// the device's next beat re-anchors it, and the box stamps the group again
		let mut beat = bed(box_now, 31.0, true);
		beat.index = Some(None);
		assert!(
			cues
				.apply(
					"tv",
					Act {
						bed: Some(beat),
						..act(box_now, "tv")
					},
					box_now + 2
				)
				.unwrap()
				.applied
		);
		let held = cues.stage("tv").unwrap();
		assert_eq!((held.bed.position, held.bed.sampled_at), (31.0, box_now));
		assert_eq!(held.bed.at, box_now + 2, "the box stamped the beat");
	}

	/// **One `Body`, one spelling, and it is the page's** (`docs/vidni.md` §7.1) —
	/// the Rust half of the body identity the re-audit found written five ways
	/// (`docs/vidni.reaudit.md` §2.1). The browser sends `wire_body`
	/// (`web/common/stores/screen.js`): `{kind, source, index, record}`, with the
	/// half a shape does not use said empty. The box parses **that** into [`Body`]
	/// and compares one spelling ([`Body::plain`], [`Body::same`]). This cell goes
	/// red when either end renames a field, or shifts which half is zeroed.
	#[test]
	fn body_is_the_one_spelling_the_page_sends() {
		// **the page's four names, and no fifth**: a body with every half said
		let list = Body {
			kind: "album".into(),
			source: "[\"Mira Vane\",\"Night Ferry\"]".into(),
			index: 2,
			record: String::new(),
		};
		let wire = serde_json::to_value(Body {
			record: "babab_dabab".into(),
			..list.clone()
		})
		.unwrap();
		let mut keys: Vec<&str> = wire
			.as_object()
			.map(|one| one.keys().map(String::as_str).collect())
			.unwrap_or_default();
		keys.sort_unstable();
		assert_eq!(
			keys,
			["index", "kind", "record", "source"],
			"the page's four fields and nothing else: {wire}"
		);

		// the empty words are left off the wire (and parse back as empty), so a
		// body with nothing said is one key
		assert_eq!(
			serde_json::to_value(Body::default()).unwrap(),
			json!({"index": 0}),
			"nothing said is not `kind: \"\"` on the wire"
		);

		// **a list's plain form is its kind, its source and its index**: a stale
		// record left beside them is not a second body
		let stale_record = Body {
			record: "babab_dabab".into(),
			..list.clone()
		};
		assert_eq!(stale_record.plain(), list, "the list, without the record");
		assert!(
			stale_record.same(&list) && list.same(&stale_record),
			"…and `same` is that comparison both ways"
		);

		// **a lone record's plain form is the record**: a stale index beside it is
		// not a list
		let lone = Body {
			record: "babab_dabab".into(),
			..Body::default()
		};
		let stale_index = Body {
			index: 7,
			..lone.clone()
		};
		assert_eq!(stale_index.plain(), lone, "the record, without the index");
		assert!(
			stale_index.same(&lone) && lone.same(&stale_index),
			"…both ways for a lone body too"
		);

		// **the client's spelling parses to the box's one shape**
		let said: Body =
			serde_json::from_str(r#"{"kind":"album","source":"s","index":2,"record":""}"#)
				.expect("the page's body is a body");
		assert_eq!(said.plain(), Body {
			kind: "album".into(),
			source: "s".into(),
			index: 2,
			record: String::new(),
		});
		assert_eq!(
			serde_json::to_value(&said).unwrap(),
			json!({"kind": "album", "source": "s", "index": 2}),
			"and back out it is the same four names"
		);
	}

	/// **A clock sample names the body it was read from** (`docs/vidni.md` §7.1): a
	/// sample is folded onto whatever row stands, so a beat composed while the row
	/// named item 0 and delivered after a hand's `skip` must not become item 1's
	/// second. The body is the box's own identity (the list and its index, or the
	/// lone record) — never an item's record id, which the client resolved and the
	/// box has never heard of.
	#[test]
	fn a_clock_sample_names_the_body_it_was_read_from() {
		let list = |index: u64| Body {
			kind: "album".into(),
			source: "[\"Mira Vane\",\"Night Ferry\"]".into(),
			index,
			..Body::default()
		};
		let mut cues = Cues::default();
		// a screen is playing item 0, and the box is the second the sample says
		let mut first = bed(1_000, 0.0, true);
		first.index = Some(Some(0));
		assert!(
			cues
				.tell("tv", Act {
					bed: Some(first),
					..act(1_000, "tv")
				})
				.unwrap()
				.applied
		);
		cues.tell("tv", skip(2_000, "phone", 1)).unwrap();
		assert_eq!(cues.stage("tv").unwrap().bed.index, 1, "the skip stands");

		// **the device's beat was composed before the skip's answer** and lands after
		// it: it names item 0, so its second is not item 1's — and it is not an error
		let stale = BedPatch {
			position: Some(Some(185.0)),
			duration: Some(Some(190.0)),
			playing: Some(Some(false)),
			sampled_at: Some(Some(2_500)),
			body: Some(list(0)),
			..BedPatch::default()
		};
		let wrote = cues
			.apply("tv", Act { bed: Some(stale), ..act(2_500, "tv") }, 2_500)
			.unwrap();
		let held = cues.stage("tv").unwrap().bed.clone();
		assert_eq!(
			(held.index, held.position, held.playing),
			(1, 0.0, true),
			"the row keeps the skip's own second, and nothing of a body it left"
		);
		assert_eq!(held.duration, 242.0, "and the length the skip did not name");
		assert_eq!(held.sampled_at, 0, "no stale anchor: the intent stands");
		assert!(!wrote.applied, "a sample about another body applies nothing");
		assert!(!wrote.listed, "…not even a beat of the roster");

		// **the same sample about the body that stands is applied** — the guard is
		// about identity, never about the clock being a beat
		let fresh = BedPatch {
			position: Some(Some(3.0)),
			duration: Some(Some(200.0)),
			playing: Some(Some(true)),
			sampled_at: Some(Some(3_500)),
			body: Some(list(1)),
			..BedPatch::default()
		};
		let wrote = cues
			.apply("tv", Act { bed: Some(fresh), ..act(3_500, "tv") }, 3_500)
			.unwrap();
		assert!(wrote.applied, "a sample of the item that stands lands");
		let held = cues.stage("tv").unwrap().bed.clone();
		assert_eq!((held.position, held.duration), (3.0, 200.0));
		assert_eq!(held.sampled_at, 3_500, "and it carries the device's anchor");

		// **a hand's `seek` names an intent and no body at all** — its path is
		// unchanged: the second lands and the anchor is cleared with it
		let wrote = cues
			.apply(
				"tv",
				Act {
					bed: Some(BedPatch {
						position: Some(Some(61.0)),
						..BedPatch::default()
					}),
					..act(4_000, "phone")
				},
				4_000,
			)
			.unwrap();
		assert!(wrote.applied, "a hand's second still lands");
		let held = cues.stage("tv").unwrap().bed.clone();
		assert_eq!((held.position, held.sampled_at), (61.0, 0));

		// **a writer that does not know the field keeps working**: a patch naming no
		// body is a clock exactly as it was before `body` existed — the guard is
		// opt-in, never a gate on an old client's beat
		let old = BedPatch {
			position: Some(Some(9.0)),
			duration: Some(Some(200.0)),
			playing: Some(Some(true)),
			sampled_at: Some(Some(5_000)),
			..BedPatch::default()
		};
		assert!(
			cues
				.apply("tv", Act { bed: Some(old), ..act(5_000, "tv") }, 5_000)
				.unwrap()
				.applied
		);
		assert_eq!(cues.stage("tv").unwrap().bed.position, 9.0);
	}

	/// **A film's clock names the film it was read from** — [`Body`]'s guard on the
	/// top channel (`docs/vidni.md` §7.1, §7.3): a film's second can land after a
	/// hand replaced the film or dismissed it, and it is neither the new picture's
	/// second nor an `Err` about a show nobody named.
	#[test]
	fn a_films_clock_names_the_film_it_was_read_from() {
		let mut cues = Cues::default();
		assert!(
			cues
				.tell("tv", Act {
					show: Some(Some(ShowPatch {
						record: Some(Some("film_a".into())),
						kind: Some(Some("video".into())),
						position: Some(Some(31.5)),
						duration: Some(Some(600.0)),
						playing: Some(Some(true)),
						sampled_at: Some(Some(1_000)),
						..ShowPatch::default()
					})),
					..act(1_000, "tv")
				})
				.unwrap()
				.applied
		);
		// a hand casts the next film over it, and the standing show is `film_b`
		cues
			.tell("tv", Act {
				show: Some(Some(ShowPatch {
					record: Some(Some("film_b".into())),
					kind: Some(Some("video".into())),
					list: Some(None),
					until: Some(None),
					..ShowPatch::default()
				})),
				..act(2_000, "phone")
			})
			.unwrap();

		// the film's own beat, composed before that answer: it names `film_a`
		let stale = ShowPatch {
			position: Some(Some(120.0)),
			duration: Some(Some(600.0)),
			playing: Some(Some(false)),
			sampled_at: Some(Some(2_500)),
			body: Some(Body {
				record: "film_a".into(),
				..Body::default()
			}),
			..ShowPatch::default()
		};
		let wrote = cues
			.apply("tv", Act { show: Some(Some(stale)), ..act(2_500, "tv") }, 2_500)
			.unwrap();
		let held = cues.stage("tv").unwrap().show.clone().unwrap();
		assert_eq!(held.record, "film_b");
		assert_eq!(
			(held.position, held.playing),
			(Some(31.5), Some(true)),
			"the second and the play state belong to the film nobody is watching"
		);
		assert!(!wrote.applied, "a sample about another film applies nothing");

		// **a sample of the film that stands lands**
		let fresh = ShowPatch {
			position: Some(Some(40.0)),
			sampled_at: Some(Some(3_000)),
			body: Some(Body {
				record: "film_b".into(),
				..Body::default()
			}),
			..ShowPatch::default()
		};
		assert!(
			cues
				.apply("tv", Act { show: Some(Some(fresh)), ..act(3_000, "tv") }, 3_000)
				.unwrap()
				.applied
		);
		assert_eq!(
			cues.stage("tv").unwrap().show.as_ref().unwrap().position,
			Some(40.0)
		);

		// **a dismissed film's last sample is no error** and puts nothing back up
		cues
			.tell("tv", Act {
				show: Some(None),
				..act(4_000, "phone")
			})
			.unwrap();
		let late = ShowPatch {
			position: Some(Some(599.0)),
			sampled_at: Some(Some(4_500)),
			body: Some(Body {
				record: "film_b".into(),
				..Body::default()
			}),
			..ShowPatch::default()
		};
		cues
			.apply("tv", Act { show: Some(Some(late)), ..act(4_500, "tv") }, 4_500)
			.unwrap();
		assert!(
			cues.stage("tv").unwrap().show.is_none(),
			"nothing is up, and a stale clock does not raise a show"
		);
	}

	/// **Neither map is an archive** (`docs/vidni.md` §7.1): a row the picker could
	/// no longer list, and a pose word nothing can read, are dropped by
	/// the next write — a private-mode browser minting a device id a load cannot
	/// grow the box forever. Both windows are the box's own clocks.
	#[test]
	fn neither_map_keeps_a_row_nothing_reads() {
		let t = 10_000_000;
		let mut stages = Cues::default();
		for (i, device) in ["a", "b", "c"].iter().enumerate() {
			let at = t + i as u64;
			assert!(
				stages
					.tell(device, Act {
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
				.tell("d", Act {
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
				.tell("slow", Act {
					bed: Some(bed(t, 0.0, false)),
					..act(t, "slow")
				})
				.unwrap()
				.applied
		);
		assert!(
			stages
				.tell("fast", Act {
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

		// poses: kept while readable, dropped past both windows — every word
		// its own device's (§1)
		let word_of = |device: &str, at: u64| Pose {
			word: "hand".into(),
			at,
			by: device.into(),
		};
		let mut cues = Cues::default();
		assert!(cues.pose_apply("a", word_of("a", t)));
		assert!(cues.pose_apply("b", word_of("b", t + AUTHORITY_MS + 60_000)));
		assert!(
			cues.pose("a").is_some(),
			"a row 31 minutes old to this write may still be read on the box's clock"
		);
		assert!(cues.pose_apply("c", word_of("c", t + CUE_STALE_MS + AUTHORITY_MS + 1)));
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

	/// **A hand's name and a device's idle are durable facts** (`docs/vidni.md`
	/// §7.4, §7.5; `docs/persistence.md`, "The room's durable facts"): the live
	/// row is the box's to forget when it restarts, but the fridge is still the
	/// kitchen's fridge — it comes back named, and still showing what it was
	/// pinned to, the moment it echoes.
	#[test]
	fn a_name_and_an_idle_are_facts_that_outlive_the_box() {
		let dir = tmp("facts_restart");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));

		let named = Act {
			name: Some(Some("the kitchen".into())),
			..act(1_000, "phone")
		};
		assert!(db.stage_act("fridge", named, 1_000).unwrap().applied);
		let pinned = Act {
			idle: Some(json!({"record": "babab_dabab", "kind": "note"})),
			..act(1_001, "fridge")
		};
		assert!(db.stage_act("fridge", pinned, 1_001).unwrap().applied);

		// the live row answers both while the box is up
		let row = db.stage("fridge").unwrap();
		assert_eq!(row.name.as_deref(), Some("the kitchen"));
		assert_eq!(row.idle, json!({"record": "babab_dabab", "kind": "note"}));

		// **the box stops** — the live row owed nobody a replay…
		drop(db);
		let mut db = load(spine_at(&dir));
		assert!(
			db.stage("fridge").is_none(),
			"a live row is not a record: it does not survive the restart"
		);
		// …but the two facts are, and an echo brings its row back carrying them
		let echo = Act {
			bed: Some(bed(1_002, 0.0, false)),
			..act(1_002, "fridge")
		};
		assert!(db.stage_act("fridge", echo, 1_002).unwrap().applied);
		let row = db.stage("fridge").unwrap();
		assert_eq!(
			row.name.as_deref(),
			Some("the kitchen"),
			"a hand's rename outlived the restart"
		);
		assert_eq!(
			row.idle,
			json!({"record": "babab_dabab", "kind": "note"}),
			"and the screen still shows its idle"
		);
	}

	/// **One stamp per field, because the authors differ** (`docs/vidni.md` §7.4,
	/// §7.5): a device rebooting says its own `idle` and leaves a hand's `name`
	/// alone; a hand renaming says its own `name` and leaves the idle the fridge
	/// was showing alone. The device's record names whose word each field is, so
	/// the next reader does not have to guess.
	#[test]
	fn a_hand_and_a_device_write_their_own_fact_and_not_the_others() {
		let pin = json!({"record": "babab_dabab", "kind": "note"});
		let mut cues = Cues::default();

		// a hand names the screen, then the screen reboots and says its idle
		assert!(
			cues
				.tell("fridge", Act {
					name: Some(Some("the kitchen".into())),
					..act(1_000, "phone")
				})
				.unwrap()
				.applied
		);
		assert!(
			cues
				.tell("fridge", Act {
					idle: Some(pin.clone()),
					..act(1_001, "fridge")
				})
				.unwrap()
				.applied
		);
		assert_eq!(
			cues.stage("fridge").unwrap().name.as_deref(),
			Some("the kitchen"),
			"the device's idle did not clobber the hand's name"
		);
		assert_eq!(cues.stage("fridge").unwrap().idle, pin);

		// …and the hand renames again, leaving the idle alone
		assert!(
			cues
				.tell("fridge", Act {
					name: Some(Some("the larder".into())),
					..act(1_002, "phone")
				})
				.unwrap()
				.applied
		);
		let row = cues.stage("fridge").unwrap();
		assert_eq!(row.name.as_deref(), Some("the larder"));
		assert_eq!(row.idle, pin, "the hand's rename did not clear the idle");

		// the record says whose word each field is, one stamp each
		let facts = cues.device("fridge").unwrap();
		assert_eq!(facts.name.as_ref().unwrap().by, "phone");
		assert_eq!(facts.idle.as_ref().unwrap().by, "fridge");
		assert_eq!(facts.name.as_ref().unwrap().at, 1_002, "the box stamped it");
		assert_eq!(facts.idle.as_ref().unwrap().at, 1_001, "and left it alone");

		// the stored row is the values plus the box's stamps — what the `devices`
		// table carries, and nothing the served `stage` row draws
		let stored = serde_json::to_value(facts).unwrap();
		assert_eq!(stored["name"]["value"], json!("the larder"));
		assert_eq!(stored["name"]["by"], json!("phone"));
		assert_eq!(stored["idle"]["value"], pin);
		assert_eq!(stored["idle"]["by"], json!("fridge"));
	}

	/// **`name: null` is a clear, and a clear is a fact too** (`docs/vidni.md`
	/// §7.4): it un-names the screen without touching the idle, and it survives a
	/// reopen — the row is restated with no name, not deleted, so the next echo
	/// knows the silence was a hand's word.
	#[test]
	fn a_null_name_is_a_clear_that_outlives_a_reopen() {
		let dir = tmp("facts_clear");
		let pin = json!({"record": "babab_dabab", "kind": "note"});
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));

		assert!(
			db.stage_act(
				"fridge",
				Act {
					name: Some(Some("the kitchen".into())),
					..act(1_000, "phone")
				},
				1_000
			)
			.unwrap()
			.applied
		);
		assert!(
			db.stage_act(
				"fridge",
				Act {
					idle: Some(pin.clone()),
					..act(1_001, "fridge")
				},
				1_001
			)
			.unwrap()
			.applied
		);
		assert!(
			db.stage_act(
				"fridge",
				Act {
					name: Some(None),
					..act(1_002, "phone")
				},
				1_002
			)
			.unwrap()
			.applied
		);
		let row = db.stage("fridge").unwrap();
		assert_eq!(row.name, None, "`name: null` un-names");
		assert_eq!(row.idle, pin, "and names no other field");

		// the clear rode the spine: a reopen still knows the screen has no name
		drop(db);
		let mut db = load(spine_at(&dir));
		let echo = Act {
			bed: Some(bed(1_003, 0.0, false)),
			..act(1_003, "fridge")
		};
		db.stage_act("fridge", echo, 1_003).unwrap();
		let row = db.stage("fridge").unwrap();
		assert_eq!(row.name, None, "the clear is the fact that stands");
		assert_eq!(row.idle, pin, "and the idle it did not name rode too");
	}

	/// **A fact is not a screen that is up** (`docs/vidni.md` §7.1): after a
	/// restart the box knows a name and an idle and lists nothing until the device
	/// echoes; an echo lands on the live row's own freshness window, and past it a
	/// silent screen is still dropped — the facts wait for the next echo.
	#[test]
	fn a_fact_is_not_a_screen_that_is_up() {
		let dir = tmp("facts_fresh");
		let pin = json!({"record": "babab_dabab", "kind": "note"});
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));

		db.stage_act(
			"fridge",
			Act {
				name: Some(Some("the kitchen".into())),
				..act(1_000, "phone")
			},
			1_000,
		)
		.unwrap();
		db.stage_act(
			"fridge",
			Act {
				idle: Some(pin.clone()),
				..act(1_001, "fridge")
			},
			1_001,
		)
		.unwrap();
		drop(db);

		// a restart: the names are here, the screens are not
		let mut db = load(spine_at(&dir));
		assert!(db.screens_up(2_000).is_empty(), "no live row, no screen");
		assert!(db.listed(2_000).is_empty(), "and nothing for the picker");

		// the echo is the screen coming back, named and idling
		let echo = Act {
			bed: Some(bed(2_000, 0.0, false)),
			..act(2_000, "fridge")
		};
		assert!(db.stage_act("fridge", echo, 2_000).unwrap().listed);
		assert_eq!(db.screens_up(2_000).len(), 1);
		assert_eq!(
			db.stage("fridge").unwrap().name.as_deref(),
			Some("the kitchen"),
			"the echo is answered with the fact"
		);

		// **freshness is the live row's**: a quiet screen leaves the roster even
		// though its facts are perfectly safe
		assert!(
			db.screens_up(2_000 + STAGE_FRESH_MS + 1).is_empty(),
			"a silent screen leaves the roster"
		);
		// …and once the next write prunes the row, the facts still answer an echo
		let later = 2_000 + STAGE_FRESH_MS + CUE_STALE_MS + 1;
		db.stage_act(
			"tablet",
			Act {
				bed: Some(bed(later, 0.0, false)),
				..act(later, "tablet")
			},
			later,
		)
		.unwrap();
		assert!(db.stage("fridge").is_none(), "the quiet row is pruned");
		db.stage_act(
			"fridge",
			Act {
				bed: Some(bed(later + 1, 0.0, false)),
				..act(later + 1, "fridge")
			},
			later + 1,
		)
		.unwrap();
		let row = db.stage("fridge").unwrap();
		assert_eq!(row.name.as_deref(), Some("the kitchen"));
		assert_eq!(row.idle, pin);
	}
}
