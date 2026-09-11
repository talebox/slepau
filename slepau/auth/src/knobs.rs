//! **The settings door** — auth's half of `common::knobs`
//! (`docs/auth_super.md`, §9).
//!
//! Every service on the box *reads* `knobs.json` off the disk. **Auth is the
//! only writer**, which is what makes the whole design cheap: no lock
//! protocol between services, no runtime dependency on auth for config, and
//! no second store to disagree with the first.
//!
//! Auth does three things nobody else does:
//!
//! 1. **Answers the page** — the schema plus what is in force plus where each
//!    value came from ([`view`]). The web computes nothing and asks once.
//! 2. **Saves a group at a time** ([`save`]) — so a phone saving the models
//!    cannot clobber the sign-ins somebody set on the kitchen tablet a minute
//!    ago — and **seals what it wrote** as `knobs` in the pool.
//! 3. **Brings them back** ([`materialize`]): a box restored from a head has
//!    no `knobs.json` on disk, and the eight things a keeper set up on a
//!    Sunday should not have to be set up again.
//!
//! That last one is the amendment to law 4 (`docs/persistence.md`): knobs are
//! neither policy nor data, they are the box's **choices**, and choices
//! survive a restore. `knobs` is a box-local dataset ([`DATASET`]): the head
//! is this box's own snapshot, and a record says the same thing with a
//! single-writer `[datasets.knobs]`, never with a name that carries the box.
//! The dataset pickers leave it out — a pen on another box's choices means
//! nothing.

use std::collections::BTreeMap;

use common::knobs::{self, Kind, Origin, Outcome};
use log::{error, info};
use pool::Pool;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The dataset a box's own choices are sealed under — **bare**, one per
/// pool, because ownership is the record's `write` and never something a
/// name says ([`pool::Heads::check_name`]).
///
/// Box-local: the snapshot is signed by the box whose choices they are,
/// which the pool accepts on the signer's own key. The record can spell the
/// same thing as `[datasets.knobs] write = "<box>"`, but the seal and the
/// restore do not wait on one.
pub const DATASET: &str = "knobs";

/// How long a sign-in lasts — what a site's `max_age` became.
pub const LASTS: &str = "signin.lasts";

/// What every member's token carries before their own record says anything.
pub const EVERYONE: &str = "everyone.claims";

/// One knob, as the page draws it: what it is, what it says, and where that
/// came from.
#[derive(Serialize)]
pub struct KnobView {
	pub name: String,
	pub group: String,
	pub title: String,
	pub kind: Kind,
	pub sentence: String,
	/// The schema's own answer — what *back to default* uncovers.
	pub default: Value,
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub options: Vec<knobs::Option_>,
	/// In force. **A secret answers `true`/`false`, never the value**: the
	/// page says `set` or `not set`, and the key itself only ever leaves this
	/// box towards the thing it authenticates against.
	pub value: Value,
	pub origin: Origin,
	/// What this address said last time somebody dialled it — never a fresh
	/// ping. No probe door, nothing to SSRF, and the answer is about the
	/// box's real traffic.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub outcome: Option<Outcome>,
}

/// The whole settings page, in the order it is drawn.
#[derive(Serialize)]
pub struct SettingsView {
	pub groups: Vec<knobs::Group>,
	pub knobs: Vec<KnobView>,
}

/// One group's worth of turned values — what `PUT /auth/settings` takes.
///
/// A group at a time on purpose: two keepers with two phones open on two
/// bands of the same page must not overwrite each other, and a page that
/// posted the whole table would make every save a last-writer-wins.
#[derive(Deserialize)]
pub struct GroupSet {
	pub group: String,
	/// Knob name → value, or `null` for **back to default**: the row is
	/// dropped and whatever env said is what is underneath again.
	pub values: BTreeMap<String, Value>,
}

/// The schema, what is in force, and where each value came from.
pub fn view() -> SettingsView {
	let schema = knobs::schema();
	let outcomes = knobs::outcomes();
	SettingsView {
		groups: schema.groups.clone(),
		knobs: schema
			.knobs
			.iter()
			.map(|knob| {
				let (value, origin) = knobs::resolve(&knob.name);
				KnobView {
					name: knob.name.clone(),
					group: knob.group.clone(),
					title: knob.title.clone(),
					kind: knob.kind,
					sentence: knob.sentence.clone(),
					default: knob.default.clone(),
					options: knob.options.clone(),
					// The one value that never comes back out.
					value: if knob.kind.is_secret() {
						Value::Bool(value.as_str().is_some_and(|v| !v.is_empty()))
					} else {
						value
					},
					origin,
					outcome: outcomes.get(&knob.name).cloned(),
				}
			})
			.collect(),
	}
}

/// Saves one group and hands back what the file now holds.
///
/// Refuses a knob outside the named group, and a name the table doesn't have:
/// a save that quietly wrote a row nothing reads would be a setting that
/// looks turned and does nothing.
pub fn save(set: &GroupSet) -> Result<BTreeMap<String, Value>, String> {
	let schema = knobs::schema();
	if !schema.groups.iter().any(|g| g.name == set.group) {
		return Err(format!("'{}' isn't a group of settings.", set.group));
	}
	for name in set.values.keys() {
		let Some(knob) = schema.of(name) else {
			return Err(format!("'{name}' isn't a setting this box has."));
		};
		if knob.group != set.group {
			return Err(format!(
				"'{name}' is a {} setting, and this is saving {}.",
				knob.group, set.group
			));
		}
	}

	let mut rows = knobs::turned();
	for (name, v) in &set.values {
		let knob = schema.of(name).expect("checked above");
		// A secret left out is left alone — the page never had it to send
		// back — and an empty string is how you take one away.
		if v.is_null() {
			knobs::unset(&mut rows, name);
		} else if knob.kind.is_secret() && v.as_str().is_some_and(str::is_empty) {
			knobs::unset(&mut rows, name);
		} else {
			rows.insert(name.clone(), v.clone());
		}
	}
	knobs::write(&rows).map_err(|e| format!("Couldn't save the settings: {e}"))?;
	Ok(rows)
}

/// Seals the turned values into the pool as `knobs`.
///
/// A few hundred bytes, placed like any other dataset. Sealed **on the write**
/// rather than on a lane of its own: settings change rarely, and the write is
/// the moment they changed — a periodic sealer would be a timer that mostly
/// re-seals a file nobody touched.
///
/// `node` is this box's name. It is no longer part of the dataset — the name
/// is bare and ownership is the record's `write` — but an empty one still
/// means "no record yet", and such a box seals nothing (the test-only
/// `set_settings` path passes none for exactly that reason).
///
/// Best-effort, and says so out loud when it fails: the file on disk is
/// already the truth for every reader on this box, so a pool that refuses the
/// seal costs a restore, not a setting.
pub fn seal(pool: Option<&'static Pool>, node: &str, rows: &BTreeMap<String, Value>) {
	let Some(pool) = pool else { return };
	if node.is_empty() {
		return;
	}
	let Ok(plain) = serde_json::to_vec(rows) else {
		return;
	};
	match pool.snapshot(DATASET, &plain, &pool::Budget::unlimited()) {
		Ok((head, _)) => info!(
			"Sealed this box's settings as {DATASET} (sequence {}).",
			head.head.seq
		),
		Err(err) => error!("Couldn't seal {DATASET}: {err}"),
	}
}

/// **Brings a restored box's choices back.** Called once at boot, before
/// anything reads a knob.
///
/// Only when the disk has none: a `knobs.json` that is there is the truth,
/// and a boot that overwrote it from a head would undo whatever the keeper
/// did between the last seal and the last restart. Silent when there is no
/// pool, no node name, or no head — all three are ordinary states of a box
/// that has simply never been restored.
pub fn materialize(pool: Option<&'static Pool>, node: &str) {
	if !knobs::turned().is_empty()
		|| std::path::Path::new(knobs::KNOBS_PATH.as_str()).exists()
	{
		return;
	}
	let Some(pool) = pool else { return };
	if node.is_empty() {
		return;
	}
	let Ok(plain) = pool.restore(DATASET) else {
		return;
	};
	let Ok(rows) = serde_json::from_slice::<BTreeMap<String, Value>>(&plain) else {
		error!("{DATASET} came back from the pool unreadable; leaving the settings alone.");
		return;
	};
	if rows.is_empty() {
		return;
	}
	match knobs::write(&rows) {
		Ok(()) => info!(
			"This box's settings came back from the pool — {} of them.",
			rows.len()
		),
		Err(err) => error!("Couldn't write the settings back: {err}"),
	}
}

#[cfg(test)]
mod tests;
