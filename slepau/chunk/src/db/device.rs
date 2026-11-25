//! **A device's own two facts** — the `name` a hand gave it (`docs/vidni.md`
//! §7.4) and the `idle` it falls back to (§7.5) — as one durable row per device
//! in the spine (`docs/persistence.md`, "The room's durable facts").
//!
//! **The room's row is live; these two fields are not** ([`super::cue`]'s module
//! doc). A box that restarted owes nobody a replay of a screen's `bed`, `show`,
//! `error` or stamps: a screen re-echoes its row on boot and a hand re-casts.
//! But a `name` is a hand's *word about the device* and an `idle` is the
//! device's own *word about itself* — the fridge is still the fridge after a
//! restart, so the kitchen should not have to name it again. They are therefore
//! facts, written through the spine exactly as a member's
//! [`Marks`](super::mark::Marks) and [`Reads`](super::mark::Reads) are: one row
//! per device, restated whole in the same transaction as the act that moved one
//! of its fields, and loaded back at boot.
//!
//! **One stamp per field, not one per row**, because the authors differ: `name`
//! is a hand's word, `idle` the device's own. A device rebooting says its idle
//! and must leave a hand's rename alone; a hand renaming must leave what the
//! fridge was showing alone. Each field therefore keeps its own [`Writ`] — the
//! value, and the box's stamp of the act that wrote it — and an act that names
//! one of them never touches the other (`super::cue::Cues::apply`).
//!
//! **A field's absence is a fact too**: `name: null` is a screen with no name,
//! not a missing row, and it stays that way across a restart. The row survives
//! holding whatever the other field says rather than being deleted, so a clear
//! needs no second, delete-shaped word to undo it later.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::DBMap;

/// **One field's durable word** — the value, and the box's own stamp (ms) and
/// author of the act that wrote it.
///
/// The stamp is the box's clock at accept, like every merge stamp in
/// [`super::cue`], and it is never compared with a writer's clock: the act's own
/// `at` is its identity and its retriability, not an order (`docs/vidni.md`
/// §7.2). It rides the fact so the row says *whose* word stands — a hand's or
/// the device's own — without a reader having to guess from the value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Writ<T> {
	/// The field as the wire draws it.
	pub value: T,
	/// The box's own clock when it accepted the act that wrote this value.
	#[serde(default)]
	pub at: u64,
	/// Who wrote it: the device that echoed, or the hand's id.
	#[serde(default)]
	pub by: String,
}

/// **One device's durable facts** — `name` and `idle`, one [`Writ`] each, so a
/// write of either leaves the other exactly as it stood.
///
/// This is the stored shape, not the wire's: the box's stamps stay on this side,
/// and a served row carries the two values and none of the bookkeeping
/// ([`super::cue::Stage`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
	/// A hand's word for the screen (§7.4); `None` is a screen with no name.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub name: Option<Writ<String>>,
	/// What the screen shows at rest (§7.5); `None` is the gear — nothing pinned.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub idle: Option<Writ<Value>>,
}

impl Device {
	/// The name as a reader draws it, when there is one.
	pub fn name(&self) -> Option<&str> {
		self.name.as_ref().map(|writ| writ.value.as_str())
	}

	/// The idle this device pinned itself to, when it ever did.
	pub fn idle(&self) -> Option<&Value> { self.idle.as_ref().map(|writ| &writ.value) }
}

/// **Every device's facts** — one row per device, restated whole when either of
/// its fields moves, like [`Reads`](super::mark::Reads). Keyed by the device's
/// own id: the same key the live row ([`super::cue`]) and the pose ask
/// (`pose/{device}`) use, so the three can never name one screen two ways.
#[derive(Serialize, Deserialize, Default, Debug, Clone)]
#[serde(transparent)]
pub struct Devices(DBMap<String, Device>);

impl Devices {
	pub fn is_empty(&self) -> bool { self.0.is_empty() }

	/// One device's facts, when it has any.
	pub fn get(&self, device: &str) -> Option<&Device> { self.0.get(device) }

	/// Every row, for the spine's import/export.
	pub fn rows(&self) -> &DBMap<String, Device> { &self.0 }

	/// One row, whole, back out of the spine's `devices` table.
	pub fn set_row(&mut self, device: String, facts: Device) {
		self.0.insert(device, facts);
	}

	/// One device's row, restated after an act moved one of its fields.
	pub fn put(&mut self, device: &str, facts: Device) {
		self.0.insert(device.to_owned(), facts);
	}
}
