//! **Which model does what** — the box's catalogue, and the six bindings that
//! ask it for one (`config/knobs.toml`'s Models group, `docs/auth_super.md`
//! §10).
//!
//! One list a keeper writes — rows of `{ name, url, key?, caps }` — and six
//! names that say which row does what: `models.thinking` for the chat turns,
//! `quick` for the odd job beside one, `judge`, `embed`, `hear`, `draw`. A
//! binding holds a row's **name**; an empty one means *the thinking model*, and
//! a binding that names a row nobody wrote — or one that can't do the job —
//! answers with a sentence rather than quietly dialling some other endpoint.
//!
//! **A name nobody wrote down is not a model.** The old per-purpose knobs and
//! the rows the box inferred from them are gone (`config/knobs.toml`): a box
//! whose only models were an installer's `TAVLA_UPSTREAM_URL` and its like asks
//! nobody until the keeper picks rows under Models, and every job idles in the
//! meantime rather than dialling an endpoint nobody chose.
//!
//! Three readers live here, and every service that asks a model asks one of
//! them, so tavla and the librarian can never disagree about what is in force:
//!
//! - [`ask`] — the model one job gets, or `None` for *this box has no such
//!   model*, or the sentence a mis-ask answers with.
//! - [`chosen`] — the same decision, as the name the settings page's dropdown
//!   shows: the effective row, not the empty string a fallback would hide.
//! - [`catalogue`] — every row the keeper wrote.
//!
//! Each reader has a `…_from` twin taking the turned rows and an environment
//! given explicitly, for [`crate::knobs::resolve_from`]'s reason: the rule is
//! the thing worth pinning, and a test that had to `set_var` would be a test
//! racing every other test in the process.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::knobs::{self, Kind};

/// The knob holding the catalogue — the one list a keeper writes.
pub const CATALOGUE: &str = "models.catalogue";

/// The binding every empty one falls back to, and the one a chat turn asks.
pub const THINKING: &str = "models.thinking";
/// The odd job beside a turn: `gen_image`'s prompt rewrite.
pub const QUICK: &str = "models.quick";
/// What the librarian thinks hard with.
pub const JUDGE: &str = "models.judge";
/// What turns words into numbers the librarian compares.
pub const EMBED: &str = "models.embed";
/// Where speech becomes words.
pub const HEAR: &str = "models.hear";
/// Where pictures are made.
pub const DRAW: &str = "models.draw";

/// One model the box may ask, as `config/knobs.toml` writes a row down.
#[derive(serde::Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
	/// What the box asks it by — the `model` field of an OpenAI-shaped
	/// request, and what a binding stores. Required of anything a keeper
	/// writes: a row nobody can name is a row nobody can bind.
	pub name: String,
	/// Where it answers. A row may have none — a name in force and nothing to
	/// dial — and [`ask`] answers such a row with *no model*.
	#[serde(default)]
	pub url: String,
	/// A bearer token, when the endpoint wants one. **Never read back**: the
	/// door answers `set`/`not set` ([`shown`]) and the value only ever leaves
	/// this box towards the thing it authenticates against.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub key: String,
	/// What it can do — `input>output` tokens, every one of them a `[[cap]]`
	/// row of the table.
	#[serde(default)]
	pub caps: Vec<String>,
}

impl Row {
	/// Can it do this?
	pub fn has(&self, cap: &str) -> bool { self.caps.iter().any(|c| c == cap) }

	/// The address, when there is one.
	pub fn address(&self) -> Option<&str> {
		Some(self.url.as_str()).filter(|url| !url.is_empty())
	}
}

/// **What asking for the model a job needs came back as.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
	/// Dial it: this row, address and all.
	Model(Row),
	/// This box has no such model — the binding is empty with nothing to fall
	/// back to, or the thinking row can't do this job. Ordinary, and every
	/// caller refuses in its own words: `tavla::proxy::NO_MODEL` at a turn,
	/// `gen_image`'s own "nowhere to draw".
	None,
	/// **A mis-ask**: the keeper named a row nobody wrote, or one that can't
	/// do the job. That sentence is the answer, where the ask happened.
	Refused(String),
}

/// Nothing asked of nobody: a reader that has not looked yet holds *no such
/// model*, which is the resting state of everything that asks for one.
impl Default for Asked {
	fn default() -> Self { Self::None }
}

// ── the readers, over the box's own knobs ───────────────────────────────────

/// **The whole rule**, for one binding: which row answers it, or why none can.
///
/// The binding's own name first; empty means the thinking row ([`THINKING`]),
/// and the row is then held to the *asking* binding's cap — so an untouched
/// `models.draw` asks the thinking model, and gets a row that can draw or
/// nothing at all. Nothing ever falls back to another endpoint behind the
/// keeper's back.
pub fn ask(knob: &str) -> Asked {
	ask_from(knob, &knobs::turned(), |key| std::env::var(key).ok())
}

/// [`ask`] over a file and an environment given explicitly.
pub fn ask_from(
	knob: &str,
	rows: &BTreeMap<String, Value>,
	env: impl Fn(&str) -> Option<String>,
) -> Asked {
	let said = Said { rows, env };
	let Some(binding) = knobs::schema().of(knob).filter(|k| k.kind == Kind::Binding) else {
		return Asked::Refused(format!("'{knob}' isn't one of the box's model jobs."));
	};
	let named = said.text(knob);
	let row = if named.is_empty() {
		fallback(&said, knob)
	} else {
		match by_name(&said, &named) {
			Some(row) => Some(row),
			// The keeper bound this job to a row nobody wrote: a sentence,
			// and never some other endpoint behind their back.
			None => {
				return Asked::Refused(format!(
					"No model called '{named}' — pick one under Models."
				));
			},
		}
	};
	let Some(row) = row else { return Asked::None };
	// A name in force and no address is the same *no model* an accessor
	// answered before there was a catalogue.
	if row.address().is_none() {
		return Asked::None;
	}
	if !row.has(&binding.cap) {
		// The keeper bound this job to a row that can't do it: a sentence. An
		// *empty* binding is no keeper's mistake — it asked the thinking row
		// and that row simply can't do this — so that is the ordinary
		// no-model answer, in the caller's own words.
		return if named.is_empty() {
			Asked::None
		} else {
			Asked::Refused(cannot(&row, &binding.cap))
		};
	}
	Asked::Model(row)
}

/// The row a binding asks, **by name** — what the settings page's dropdown
/// shows: the name the keeper gave, else the thinking row's, so an untouched
/// binding draws what is in force instead of an empty box that lies about it.
pub fn chosen(knob: &str) -> String {
	chosen_from(knob, &knobs::turned(), |key| std::env::var(key).ok())
}

/// [`chosen`] over a file and an environment given explicitly.
pub fn chosen_from(
	knob: &str,
	rows: &BTreeMap<String, Value>,
	env: impl Fn(&str) -> Option<String>,
) -> String {
	if !knobs::schema()
		.of(knob)
		.is_some_and(|k| k.kind == Kind::Binding)
	{
		return String::new();
	}
	let said = Said { rows, env };
	let named = said.text(knob);
	if !named.is_empty() {
		return named;
	}
	fallback(&said, knob)
		.map(|row| row.name)
		.unwrap_or_default()
}

/// Every model this box has: the rows the keeper wrote.
pub fn catalogue() -> Vec<Row> {
	catalogue_from(&knobs::turned(), |key| std::env::var(key).ok())
}

/// [`catalogue`] over a file and an environment given explicitly.
pub fn catalogue_from(
	rows: &BTreeMap<String, Value>,
	env: impl Fn(&str) -> Option<String>,
) -> Vec<Row> {
	cat_in(&Said { rows, env })
}

/// The rows under a `models.catalogue` value — the one reader of the list
/// itself, and what [`cat_in`] asks for it.
pub fn written_from(rows: &BTreeMap<String, Value>) -> Vec<Row> {
	rows_in(&knobs::resolve_from(CATALOGUE, rows, |_| None).0)
}

// ── the readers, over a [`Said`] ────────────────────────────────────────────

/// The turned rows and an environment, given to a reader rather than read off
/// the process — the seam every `…_from` takes.
struct Said<'a, F: Fn(&str) -> Option<String>> {
	rows: &'a BTreeMap<String, Value>,
	env: F,
}

impl<F: Fn(&str) -> Option<String>> Said<'_, F> {
	/// One knob, resolved by [`knobs::resolve_from`]'s own rule.
	fn value(&self, name: &str) -> Value {
		knobs::resolve_from(name, self.rows, |key| (self.env)(key)).0
	}

	fn text(&self, name: &str) -> String {
		self.value(name).as_str().unwrap_or_default().to_owned()
	}
}

/// The rows the keeper wrote, for a reader that already holds a [`Said`].
///
/// **An empty list is a list.** `models.catalogue` absent and `[]` are the
/// same answer — this box has no models — and the keeper who takes every row
/// off has said so with the same words as the box that never had one.
fn cat_in(said: &Said<impl Fn(&str) -> Option<String>>) -> Vec<Row> {
	written_from(said.rows)
}

/// The row called `name`, out of the catalogue in force.
fn by_name(said: &Said<impl Fn(&str) -> Option<String>>, name: &str) -> Option<Row> {
	cat_in(said).into_iter().find(|row| row.name == name)
}

/// The row an empty binding falls back to: **the thinking row**.
///
/// `None` when `models.thinking` is empty itself, or names a row nobody wrote —
/// a box with a list and nothing bound is a box with no model, and saying so is
/// the whole point of the binding.
fn fallback(said: &Said<impl Fn(&str) -> Option<String>>, knob: &str) -> Option<Row> {
	if knob == THINKING {
		return None;
	}
	let named = said.text(THINKING);
	if named.is_empty() {
		return None;
	}
	by_name(said, &named)
}

/// One row off a file, forgivingly: a hand-written file with a row that isn't
/// a row costs that row, not the box's boot.
fn row_of(value: &Value) -> Option<Row> {
	serde_json::from_value(value.clone())
		.ok()
		.filter(|row: &Row| !row.name.is_empty())
}

/// Every row of a catalogue value, read the same forgiving way.
fn rows_in(value: &Value) -> Vec<Row> {
	match value {
		Value::Array(rows) => rows.iter().filter_map(row_of).collect(),
		_ => vec![],
	}
}

/// `household-big can't draw pictures — pick a model that can, under Models.`
///
/// The words after `can't` are the cap's own `sentence`, which is a fragment
/// on purpose — one string is both the chip on the page and this refusal.
fn cannot(row: &Row, cap: &str) -> String {
	let says = knobs::schema()
		.caps
		.iter()
		.find(|c| c.name == cap)
		.map(|c| c.sentence.as_str())
		.unwrap_or("do that");
	format!(
		"{} can't {says} — pick a model that can, under Models.",
		row.name
	)
}

// ── the door's half (auth is the only writer) ───────────────────────────────

/// One row as the door is told it — the shape the settings page sends back.
#[derive(Deserialize, Debug, Clone)]
struct Given {
	name: String,
	#[serde(default)]
	url: String,
	/// A key the keeper typed; `""` is *take it away*; **left out is leave the
	/// one that is there** — the page never had the value to send back, which
	/// is what makes a key write-only, like a `secret`.
	#[serde(default)]
	key: Option<String>,
	#[serde(default)]
	caps: Vec<String>,
}

/// **The catalogue the door is being asked to save**: the rows the page sent,
/// cleaned, each key merged with the one the row already holds. `Err` is the
/// sentence the page shows.
///
/// `was` is the rows **in force** ([`catalogue`]), not just the rows the page
/// sent: a row the page never had a key for keeps the one it holds, so a Save
/// that draws the list cannot drop a key on the floor.
///
/// Checked here rather than at the ask because this is the keyboard: an
/// unknown cap, a nameless row and two rows called the same thing are all
/// cheaper to refuse now than to debug later. What the *reader* still refuses
/// — a binding that names a row that isn't there, or one that can't do the job
/// — is [`ask`]'s.
pub fn saved(value: &Value, was: &[Row]) -> Result<Value, String> {
	let Value::Array(given) = value else {
		return Err("A list of models is what goes here.".to_owned());
	};
	let mut rows: Vec<Row> = Vec::with_capacity(given.len());
	for raw in given {
		let given: Given = serde_json::from_value(raw.clone())
			.map_err(|e| format!("That isn't a model row: {e}"))?;
		let name = given.name.trim().to_owned();
		if name.is_empty() {
			return Err("Every model needs a name — it's what a job asks for.".to_owned());
		}
		if rows.iter().any(|row| row.name == name) {
			return Err(format!(
				"Two models are called '{name}' — a name is how the box says which one."
			));
		}
		if given.caps.is_empty() {
			return Err(format!("'{name}' has to say what it can do."));
		}
		for cap in &given.caps {
			if !knobs::schema().knows_cap(cap) {
				return Err(format!("'{cap}' isn't something a model can do here."));
			}
		}
		// The key that row already holds, unless the keeper said otherwise.
		let key = match given.key {
			Some(key) => key.trim().to_owned(),
			None => was
				.iter()
				.find(|row| row.name == name)
				.map(|row| row.key.clone())
				.unwrap_or_default(),
		};
		rows.push(Row {
			name,
			url: given.url.trim().to_owned(),
			key,
			caps: given.caps,
		});
	}
	serde_json::to_value(rows).map_err(|e| format!("Couldn't save the models: {e}"))
}

/// A row as a screen may read it: everything but the key, which is a fact
/// about the row rather than a value — `set` or `not set`, exactly the promise
/// a `secret` knob makes.
pub fn shown(row: &Row) -> Value {
	json!({
		"name": row.name,
		"url": row.url,
		"caps": row.caps,
		"key_set": !row.key.is_empty(),
	})
}

/// **A whole catalogue value as a screen may read it** — every [`shown`] row
/// of it and never a key, for a reader holding the file's own JSON rather than
/// the rows in force (`talebox settings`, which lists a stopped box's file).
pub fn shown_all(value: &Value) -> Value {
	Value::Array(rows_in(value).iter().map(shown).collect())
}

/// **Does this value carry a key that must never become a fact?** A catalogue's
/// rows carry bearer tokens and facts are plaintext on every member box, so a
/// catalogue is refused a place in a register exactly as a `secret` is.
pub fn holds_a_key(value: &Value) -> bool {
	match value {
		Value::Array(rows) => rows.iter().any(|row| {
			row
				.get("key")
				.and_then(Value::as_str)
				.is_some_and(|key| !key.is_empty())
		}),
		_ => false,
	}
}

#[cfg(test)]
mod tests;
