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

use common::{
	household,
	knobs::{self, Kind, Origin, Outcome},
	models,
	utils::DbError,
};
use log::{error, info};
use pool::Pool;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::DBAuth;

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
	/// The `caps` token a `binding`'s row must carry — `text>text`. On the
	/// binding because that is where the requirement lives: the page greys
	/// every row that can't do the job, and the reader refuses one by name.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub cap: String,
	/// In force. **A secret answers `true`/`false`, never the value**, and a
	/// `catalogue` answers its rows with each key turned into `key_set`: the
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
	/// **The box's whole model vocabulary** — every `input>output` a row's
	/// `caps` may name, with the fragment the chips show. Rides this answer
	/// because this is the one page that draws a model row.
	pub caps: Vec<knobs::Option_>,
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
///
/// **Every knob in the table crosses this wire**, because every name in it is
/// a setting: the old model rows left the table with the bridge that read them
/// (`config/knobs.toml`, `common::models`), so what the page is handed and
/// what a keeper may turn are one list.
pub fn view() -> SettingsView {
	let schema = knobs::schema();
	let outcomes = knobs::outcomes();
	SettingsView {
		groups: schema.groups.clone(),
		caps: schema.caps.clone(),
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
					options: choices_of(knob),
					cap: knob.cap.clone(),
					value: page_says(knob, value),
					origin,
					outcome: outcomes.get(&knob.name).cloned(),
				}
			})
			.collect(),
	}
}

/// **What a knob offers to pick**, which for one kind is not the table's.
///
/// A `zone` row carries no `options` in `config/knobs.toml` and never can: the
/// list is the tz database this box was built with (`common::household::zones`),
/// and a table spelling the world's zones out by hand would be a copy that
/// drifts from the one the box actually parses. Empty sentences, deliberately —
/// a zone name is its own description, and its region rides the name's own
/// first segment (the page's `<optgroup>`).
fn choices_of(knob: &knobs::Knob) -> Vec<knobs::Option_> {
	match knob.kind {
		Kind::Zone => household::zones()
			.into_iter()
			.map(|name| knobs::Option_ {
				name: name.to_owned(),
				sentence: String::new(),
			})
			.collect(),
		_ => knob.options.clone(),
	}
}

/// **What the page draws for one knob**, which is not always what the file
/// holds — the three kinds that answer in the shape of the thing:
///
/// - a `secret` is `set` / `not set`, never a value;
/// - a `catalogue` is the rows **in force** — what the keeper wrote
///   (`common::models::catalogue`) — each with its key turned into `key_set`;
/// - a `binding` is the **name of the row in force**, the effective one, which
///   is the thinking row's while the binding itself is empty: a dropdown
///   showing an empty box on a box that is asking a model would be a screen
///   lying about what the box does.
fn page_says(knob: &knobs::Knob, value: Value) -> Value {
	match knob.kind {
		Kind::Secret => Value::Bool(value.as_str().is_some_and(|v| !v.is_empty())),
		Kind::Catalogue => models::catalogue().iter().map(models::shown).collect(),
		Kind::Binding => Value::String(models::chosen(&knob.name)),
		_ => value,
	}
}

/// Saves one group and hands back what the file now holds.
///
/// Refuses a knob outside the named group, and a name the table doesn't have:
/// a save that quietly wrote a row nothing reads would be a setting that
/// looks turned and does nothing. Two kinds are checked in their own shape
/// first, because this is the keyboard — a `catalogue` through
/// [`models::saved`] (an unknown cap and two rows with one name are sentences
/// the page shows), a `binding` as the name it claims to hold.
///
/// **Everything refused here is the keyboard, and answers as one.**
/// [`DbError::Refused`] is the house's *no, and here is what to do instead* —
/// a 403 whose whole body is the sentence, which is what the page shows a
/// keeper. `Custom` is the other half and means *we* broke: the only failure
/// in here that is ours is the file write at the end.
pub fn save(set: &GroupSet) -> Result<BTreeMap<String, Value>, DbError> {
	let schema = knobs::schema();
	if !schema.groups.iter().any(|g| g.name == set.group) {
		return Err(DbError::Refused(format!(
			"'{}' isn't a group of settings.",
			set.group
		)));
	}
	for name in set.values.keys() {
		let Some(knob) = schema.of(name) else {
			return Err(DbError::Refused(format!(
				"'{name}' isn't a setting this box has."
			)));
		};
		if knob.group != set.group {
			return Err(DbError::Refused(format!(
				"'{name}' is a {} setting, and this is saving {}.",
				knob.group, set.group
			)));
		}
	}

	let mut rows = knobs::turned();
	for (name, given) in &set.values {
		let knob = schema.of(name).expect("checked above");
		// **A `null` is *back to default* for every kind, and is never put
		// through a kind's own shape-check.** It is what a `×` sends, and it
		// means the row goes: handed to `models::saved` instead, it was
		// refused by the check that guards typed rows — *back to default* on
		// the models list answered `A list of models is what goes here`.
		let v = if given.is_null() {
			given.clone()
		} else {
			// **The kind's own shape first** — a `secs` knob holds a number of
			// seconds and not the string `1d` (`common::knobs::holds`).
			knobs::holds(knob, given).map_err(DbError::Refused)?;
			// What actually goes in the file. A catalogue is cleaned and merged
			// with the keys the rows in force already hold — a row the page
			// never had a key for keeps the one it has, which is what carries a
			// key the page never held across the day the keeper saves the list
			// (`models::saved`) — and a binding holds a model's name and
			// nothing else.
			match knob.kind {
				Kind::Catalogue => {
					models::saved(given, &models::catalogue()).map_err(DbError::Refused)?
				},
				Kind::Binding if !given.is_string() => {
					return Err(DbError::Refused(format!(
						"'{name}' holds the name of a model, not a number."
					)));
				},
				_ => given.clone(),
			}
		};
		// A secret left out is left alone — the page never had it to send
		// back — and an empty string is how you take one away. Both mean
		// the row goes.
		let take_away =
			v.is_null() || (knob.kind.is_secret() && v.as_str().is_some_and(str::is_empty));
		if take_away {
			knobs::unset(&mut rows, name);
		} else {
			rows.insert(name.clone(), v);
		}
	}
	knobs::write(&rows)
		.map_err(|e| DbError::Custom(format!("Couldn't save the settings: {e}")))?;
	Ok(rows)
}

/// Seals the turned values into the pool as `knobs`.
///
/// A few hundred bytes, placed like any other dataset. Sealed **on the write**
/// rather than on a lane of its own: settings change rarely, and the write is
/// the moment they changed — a periodic sealer would be a timer that mostly
/// re-seals a file nobody touched.
///
/// `node` is this box's name: the dataset name is bare and ownership is the
/// record's `write`. An empty one means "no record yet", and such a box
/// seals nothing (the test-only `set_settings` path passes none for exactly
/// that reason).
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

/// **The fold into the file.** The family registers auth's log holds — the
/// choices every member box folded through the union — become this box's
/// `knobs.json` in one atomic write, exactly as a reboot onto the same log
/// would. The box's own rows are already in the file (the door wrote them
/// there), and anything the log cannot speak for — a secret among them — is
/// left alone: the file's other rows survive.
///
/// A `Box` register is applied **only by the box it names**, so a peer's
/// untravelling row could not land here even if some other road (a restored
/// head, a hand-built op) carried it — the sender withholds it
/// ([`Stamped::crosses`](crate::db::spine::Stamped::crosses)) and the file
/// selects it; the promise has two halves.
///
/// Called at boot and by [`AuthRelay::project`](crate::relay::AuthRelay)
/// after a live adoption, the two moments the fold can have moved. A no-op
/// with nothing turned anywhere — no file write, no mtime churn for a box
/// whose settings never left home.
pub fn publish(db: &DBAuth, node: &str) {
	let Some(spine) = db.spine() else { return };
	let Ok(data) = spine.export() else { return };
	if data.knobs.is_empty() {
		return;
	}
	let mut rows = knobs::turned();
	let mut moved = false;
	// The family's word first, this box's own overrides second — so a `Box`
	// row shadows the family value in the file, which is the divergence the
	// page reads off the same map. Explicit passes, not the vec's order: the
	// shadowing must not depend on how `export` happened to sort.
	for row in data.knobs.iter().filter(|row| row.scope.is_family()) {
		moved |= apply(&mut rows, row);
	}
	for row in data.knobs.iter().filter(|row| row.scope.is_for(node)) {
		moved |= apply(&mut rows, row);
	}
	if !moved {
		return;
	}
	if let Err(err) = knobs::write(&rows) {
		error!("Couldn't write the folded settings: {err}");
	}
}

/// One register onto the file's rows: a set writes, a tombstone removes, and
/// the answer says whether the file changed at all.
///
/// **A key is never applied**, whatever a row claims: facts are plaintext on
/// every member box, so no fact — and no row a hand-built op left in the
/// table — may put a key where a peer could have read it. A `secret` is one,
/// and a `catalogue` holding a row's bearer token is the same promise wearing
/// a list. The door refuses to mint one, [`crate::db::spine::fold_knobs`]
/// refuses to register one, and this is the last lock in front of the file.
fn apply(rows: &mut BTreeMap<String, Value>, row: &crate::db::spine::KnobRow) -> bool {
	if common::knobs::schema()
		.of(&row.name)
		.is_some_and(|knob| knob.kind.is_secret())
		|| row.value.as_ref().is_some_and(models::holds_a_key)
	{
		return false;
	}
	match &row.value {
		Some(value) if rows.get(&row.name) != Some(value) => {
			rows.insert(row.name.clone(), value.clone());
			true
		},
		None => rows.remove(&row.name).is_some(),
		_ => false,
	}
}

#[cfg(test)]
mod tests;
