//! **The box's settings** — the knobs a keeper turns, and how every service
//! reads one (`docs/auth_super.md`, §9).
//!
//! Three files, and the whole design is which is which:
//!
//! - **`config/knobs.toml`** is the *list of what is a setting*: name, group,
//!   kind, one sentence, the installer spellings it shadows, and **the
//!   default, written there and nowhere else**. Baked in at build, the way
//!   `config/regex.toml` already crosses Rust and JS. A name not in it is not
//!   a setting — plumbing stays env, through [`crate::conf::Conf::var`],
//!   untouched.
//! - **`knobs.json`** holds the turned values, one file per box. Every
//!   service reads it the way it reads `keys/` — a fact on the disk,
//!   mtime-checked, no HTTP between services for config — so both lanes (the
//!   one binary, and the dev lane's separate processes) read the same file.
//!   **Auth is the only writer**, and it seals what it writes as the `knobs`
//!   dataset in the pool, because the eight things a keeper set up on a
//!   Sunday should survive a restore.
//! - **`knobs.state.json`** is its sibling: what happened last time each
//!   address was dialled, written by whoever dialled it and never sealed. The
//!   settings page reports *that* rather than a fresh ping, so there is no
//!   probe door, nothing to SSRF, and the answer is about the box's real
//!   traffic.
//!
//! ```text
//! knobs.json row  →  env, each spelling in `env` order  →  knobs.toml default
//! ```
//!
//! A row beats env, so the phone wins over what the installer shipped; *back
//! to default* drops the row, and the env is what is underneath. That is law
//! 4 (`docs/persistence.md`) with one amendment this file makes: a knob is a
//! row only while it is turned, and knobs are the box's **choices** — neither
//! policy nor data — so they are sealed and they come back with a restore.
//!
//! **Code reads a setting by its knob name**, never by an env spelling:
//! [`secs`]`("signin.lasts")`, [`flag`]`("assistant.shell")` — and a model
//! never by an address at all, but through [`crate::models::ask`], which is
//! the one reader that knows what a binding falls back to. The env names live
//! on only as installers' aliases.

use std::{collections::BTreeMap, env, fs, sync::RwLock, time::SystemTime};

use lazy_static::lazy_static;
use log::error;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::utils::{LockRecover, POOL_FOLDER, get_secs};

/// The schema, baked in at build. One copy, in the repo, read by both sides.
const SCHEMA_TOML: &str = include_str!("../../config/knobs.toml");

/// A file beside the pool — `node/knobs.json` for `node/pool`.
///
/// Resolved rather than spelled with a `..`, because the parent is what gets
/// created: `create_dir_all` on a path with a `..` component in it does not
/// reliably make the folder a write then lands in.
fn beside_the_pool(name: &str) -> String {
	std::path::Path::new(POOL_FOLDER.as_str())
		.parent()
		.unwrap_or_else(|| std::path::Path::new("."))
		.join(name)
		.to_string_lossy()
		.into_owned()
}

lazy_static! {
	/// Where the turned values live. Beside the pool, because they are the
	/// box's own choices and travel with it.
	pub static ref KNOBS_PATH: String =
		env::var("KNOBS_PATH").unwrap_or_else(|_| beside_the_pool("knobs.json"));
	/// …and what happened last time each address was dialled. Never sealed:
	/// it is about this box's traffic, not about anybody's choices.
	pub static ref STATE_PATH: String =
		env::var("KNOBS_STATE_PATH").unwrap_or_else(|_| beside_the_pool("knobs.state.json"));
}

// ── the schema ──────────────────────────────────────────────────────────────

/// What kind of control a knob is — and, for a reader, what its value means.
///
/// One word per shape, so the page draws one control per kind and this module
/// coerces an env string into the right JSON exactly once.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
	Text,
	TextLong,
	/// **A zone name, picked and never typed.** The list is not in the table —
	/// it is the tz database this box was built with
	/// (`crate::household::zones`), because the box is what has to *honour* a
	/// name and a table listing its own spelling of the world's zones is a
	/// second copy of a database that ships with the compiler. Empty means the
	/// machine's own zone, which is the documented default of
	/// `household.zone`.
	Zone,
	/// Write-only. The schema and the values door say `set` or `not set`, and
	/// the value itself only ever leaves this box towards the thing it
	/// authenticates against. **No knob in the table wears it any more** — the
	/// one secret was an old name, and the models list's keys ride inside a
	/// `catalogue` row (`models::shown` answers `key_set`) — so the page draws
	/// no control for it, and the door's own reader is what keeps the promise.
	Secret,
	Secs,
	Bytes,
	Count,
	Bool,
	OneOf,
	/// Empty means *all of them* — a tool defaults to yes and is taken away.
	SetOf,
	Claims,
	/// A list of model rows — `{ name, url, key?, caps }` each. The rows are a
	/// shape `common::models` reads, because a catalogue is only ever about
	/// models and nothing else in the box has one.
	Catalogue,
	/// The name of one of a `catalogue` knob's rows: which model does this job.
	/// Empty means *the thinking model* — the rule is `common::models::ask`'s,
	/// not the control's.
	Binding,
}

impl Kind {
	/// Is this a value no screen may read back?
	pub fn is_secret(&self) -> bool { *self == Self::Secret }
}

/// One option of a [`Kind::OneOf`] or [`Kind::SetOf`], with the sentence that
/// says what picking it means. A `[[cap]]` row wears the same two fields: the
/// `name` is the `input>output` token, and the `sentence` is a fragment — a
/// chip reads `draw pictures`, and a refusal says `… can't draw pictures`.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Option_ {
	pub name: String,
	#[serde(default)]
	pub sentence: String,
}

/// One knob, as `config/knobs.toml` writes it down.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Knob {
	/// Dotted, and the one name code ever says: `assistant.tools`.
	pub name: String,
	/// Which [`Group`] draws it.
	pub group: String,
	/// The human name, on the page.
	pub title: String,
	pub kind: Kind,
	/// **The default, written here and nowhere else.**
	pub default: Value,
	pub sentence: String,
	/// The installer spellings this knob shadows, in the order they are
	/// tried. Literal env names — `Conf::var`'s prefix rule is already spelled
	/// out here, so a reader can see exactly what wins.
	#[serde(default)]
	pub env: Vec<String>,
	#[serde(default)]
	pub options: Vec<Option_>,
	/// The `caps` token a [`Kind::Binding`]'s row must carry — `text>text`.
	/// Written on the binding because that is where the requirement lives: the
	/// reader holds the row to it, and the page greys every row that can't.
	#[serde(default)]
	pub cap: String,
}

/// A band on the settings page: what a handful of knobs are *about*.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Group {
	pub name: String,
	pub title: String,
	#[serde(default)]
	pub sentence: String,
}

/// The whole schema, in the order the page draws it.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Schema {
	#[serde(default, rename = "group")]
	pub groups: Vec<Group>,
	#[serde(default, rename = "knob")]
	pub knobs: Vec<Knob>,
	/// **The box's whole model vocabulary** — every `input>output` pair a row's
	/// `caps` may name, and every `cap` a binding may require. Fixed and
	/// written down here for the same reason the knobs are: a reader refuses a
	/// token nobody declared with a sentence, and the page offers these as
	/// chips, so nobody has to know a spelling that isn't in the table.
	#[serde(default, rename = "cap")]
	pub caps: Vec<Option_>,
}

impl Schema {
	pub fn of(&self, name: &str) -> Option<&Knob> {
		self.knobs.iter().find(|k| k.name == name)
	}

	/// Is this one of the caps the box knows? The door's check and the
	/// readers' — one function, so a token can't be legal at one and nonsense
	/// at the other.
	pub fn knows_cap(&self, cap: &str) -> bool { self.caps.iter().any(|c| c.name == cap) }
}

lazy_static! {
	static ref SCHEMA: Schema = parse_schema(SCHEMA_TOML);
}

/// Panics on a malformed schema, and that is the point: a build whose
/// settings table doesn't parse is a build whose every default is a guess.
fn parse_schema(text: &str) -> Schema {
	toml::from_str(text).expect("config/knobs.toml is the settings table; it must parse")
}

/// The settings table this build was compiled with.
pub fn schema() -> &'static Schema { &SCHEMA }

// ── the scope of a row ──────────────────────────────────────────────────────

/// **Which box a turned row is for** — the one word that decides whether a
/// value replicates (`docs/replication.md` step 6, `docs/family_services.md`,
/// "knobs").
///
/// A knob is a register, not a blob: `Family` rows are facts every member box
/// folds, `Box` rows are one box's own — a value that never leaves it, and the
/// divergence the settings page shows against the family's word. The union
/// face withholds a `Box` row from every offer and cargo, and materialization
/// writes it into exactly the file it names; this type is the vocabulary both
/// sides read.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
	/// Every member box folds it — a family word.
	Family,
	/// This box's own row: `node` names the box whose file it belongs in.
	Box { node: String },
}

impl Scope {
	/// Is this the family's row — the only scope a union cargo may carry?
	pub fn is_family(&self) -> bool { matches!(self, Self::Family) }

	/// Is this exactly `node`'s own row?
	pub fn is_for(&self, node: &str) -> bool {
		matches!(self, Self::Box { node: n } if n == node)
	}

	/// The one key a register lives under, in the spine's rows and any map:
	/// `family/<name>`, or `box/<node>/<name>`. Node names are proquints and
	/// knob names are dotted, so neither carries a `/` and the two can never
	/// fold together.
	pub fn key(&self, name: &str) -> String {
		match self {
			Self::Family => format!("family/{name}"),
			Self::Box { node } => format!("box/{node}/{name}"),
		}
	}
}

// ── the turned values ───────────────────────────────────────────────────────

/// The turned rows, mtime-checked at most once a second — which bounds how
/// stale a reader can be at one second, exactly like [`crate::push`]'s
/// registry.
#[derive(Default)]
struct Cache {
	checked: u64,
	mtime: Option<SystemTime>,
	rows: BTreeMap<String, Value>,
}

lazy_static! {
	static ref TURNED: RwLock<Cache> = RwLock::new(Cache::default());
	/// knob -> (second, answered) of the last outcome we actually wrote.
	static ref WROTE: RwLock<BTreeMap<String, (u64, bool)>> = Default::default();
}

/// How long an unchanged outcome is allowed to go unwritten.
///
/// The page says `answered 3 min ago`, so a minute of staleness is under the
/// resolution anybody reads — and the alternative is a whole-file write on
/// every upstream call, which for an assistant mid-turn is one per tool
/// iteration, on the runtime.
const OUTCOME_FLOOR_SECS: u64 = 60;

fn reload(cache: &mut Cache, path: &str, now: u64) {
	cache.checked = now;
	let mtime = fs::metadata(path).and_then(|m| m.modified()).ok();
	if mtime == cache.mtime {
		return;
	}
	match fs::read(path) {
		Ok(bytes) => match serde_json::from_slice::<BTreeMap<String, Value>>(&bytes) {
			Ok(rows) => {
				cache.mtime = mtime;
				cache.rows = rows;
			},
			// Keep what we knew and retry on the next change: a half-written
			// file must not silently un-turn every setting on the box.
			Err(err) => error!("Parsing {path}: {err}"),
		},
		// No file is the ordinary state of a box nobody has turned anything
		// on, and it behaves exactly as it did before there were any knobs:
		// env, then the defaults.
		Err(_) => {
			cache.mtime = mtime;
			cache.rows.clear();
		},
	}
}

/// Every turned row, off the mtime cache.
pub fn turned() -> BTreeMap<String, Value> {
	let now = get_secs();
	{
		let cache = TURNED.rlock();
		if cache.checked == now {
			return cache.rows.clone();
		}
	}
	let mut cache = TURNED.wlock();
	reload(&mut cache, KNOBS_PATH.as_str(), now);
	cache.rows.clone()
}

/// Forgets the cached file, so the very next read goes to disk.
///
/// The writer calls it after it writes: mtime has one-second resolution, and
/// a save followed immediately by a read is exactly what the settings page
/// does.
pub fn forget() {
	let mut cache = TURNED.wlock();
	*cache = Cache::default();
}

// ── resolution ──────────────────────────────────────────────────────────────

/// Where a knob's value came from — the three states every control shows, so
/// nobody has to remember whether they changed something.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case", tag = "from")]
pub enum Origin {
	/// Nobody has said: the schema's own answer.
	Default,
	/// What the installer shipped, under this spelling.
	Env { name: String },
	/// Turned here, on this box, by a keeper.
	Set,
}

/// **The whole rule**, for one knob: the row, then each env spelling in
/// order, then the schema's default.
///
/// An unknown name resolves to `Null` from [`Origin::Default`] rather than
/// panicking: a service asking for a knob this build's table doesn't have is
/// a service that should degrade, not a box that won't boot.
pub fn resolve(name: &str) -> (Value, Origin) {
	resolve_from(name, &turned(), |key| env::var(key).ok())
}

/// [`resolve`]'s rule over a file and an environment given explicitly.
///
/// Separable for the same reason [`crate::conf::Conf::var_from`] is: the rule
/// is the thing worth pinning, and a test that had to `set_var` to ask would
/// be a test racing every other test in the process.
pub fn resolve_from(
	name: &str,
	rows: &BTreeMap<String, Value>,
	get: impl Fn(&str) -> Option<String>,
) -> (Value, Origin) {
	let Some(knob) = SCHEMA.of(name) else {
		return (Value::Null, Origin::Default);
	};
	if let Some(v) = rows.get(name) {
		return (v.clone(), Origin::Set);
	}
	for spelling in &knob.env {
		if let Some(raw) = get(spelling).filter(|v| !v.is_empty()) {
			return (coerce(knob.kind, &raw), Origin::Env {
				name: spelling.clone(),
			});
		}
	}
	(knob.default.clone(), Origin::Default)
}

/// An env string is one string; a knob has a shape. This is the one place
/// the two meet, so `TOOL_WHITELIST=weather,about` and a saved
/// `["weather","about"]` are the same value by the time anybody reads it.
fn coerce(kind: Kind, raw: &str) -> Value {
	match kind {
		Kind::Bool => Value::Bool(!matches!(
			raw.trim().to_ascii_lowercase().as_str(),
			"0" | "false" | "no" | "off" | ""
		)),
		Kind::Secs | Kind::Bytes | Kind::Count => raw
			.trim()
			.parse::<u64>()
			.map(|v| Value::Number(v.into()))
			.unwrap_or(Value::Null),
		Kind::SetOf => Value::Array(
			raw
				.split(',')
				.map(str::trim)
				.filter(|v| !v.is_empty())
				.map(|v| Value::String(v.to_owned()))
				.collect(),
		),
		// A catalogue arrives as JSON (`talebox settings models.catalogue
		// '[{"name":…}]'`) or not at all: no installer ever shipped one, so
		// there is no comma-separated spelling to forgive.
		Kind::Catalogue => serde_json::from_str(raw).unwrap_or(Value::Array(vec![])),
		_ => Value::String(raw.to_owned()),
	}
}

/// **What a kind's value has to be — the one rule, asked by every door that
/// takes typing.**
///
/// Both writers hold it: the settings page (`auth::knobs::save`) and the CLI
/// (`talebox::settings`). The file underneath is what every reader on the box
/// trusts, and a `secs` row holding `"1d"` reads as zero — the binary's own
/// answer — while the page prints `undefined`: the setting looks turned and
/// means nothing, and nothing anywhere fails. A row a *head* or a family
/// register carries is not asked this, on purpose: it came through a door that
/// did, and a restore must not be blocked by a row this box would never write.
///
/// The sentence says what the knob takes, in the house's voice.
pub fn holds(knob: &Knob, given: &Value) -> Result<(), String> {
	let takes = match knob.kind {
		Kind::Secs if given.is_u64() => None,
		Kind::Secs => Some("a number of seconds"),
		Kind::Bytes if given.is_u64() => None,
		Kind::Bytes => Some("a number of bytes"),
		Kind::Count if given.is_u64() => None,
		Kind::Count => Some("a whole number"),
		Kind::Bool if given.is_boolean() => None,
		Kind::Bool => Some("on or off"),
		Kind::Text | Kind::TextLong if given.is_string() => None,
		Kind::Text | Kind::TextLong => Some("words"),
		// Empty is *the machine's own* — the shipped default — and every other
		// name is held to the database this box carries
		// (`crate::household::knows`), which is the same parse the reader of the
		// knob does. A name it doesn't know is a clock the box would silently
		// not be on, so it is refused here rather than logged later.
		Kind::Zone
			if given
				.as_str()
				.is_some_and(|v| v.is_empty() || crate::household::knows(v)) =>
		{
			None
		},
		Kind::Zone => Some("a zone name this box knows"),
		Kind::Secret if given.is_string() => None,
		Kind::Secret => Some("a key, as text"),
		Kind::Claims if given.is_object() => None,
		Kind::Claims => Some("a map of claims"),
		Kind::OneOf
			if given
				.as_str()
				.is_some_and(|v| knob.options.iter().any(|o| o.name == v)) =>
		{
			None
		},
		Kind::OneOf => Some("one of its own choices"),
		Kind::SetOf
			if given
				.as_array()
				.is_some_and(|a| a.iter().all(Value::is_string)) =>
		{
			None
		},
		Kind::SetOf => Some("a list of names"),
		// The two with a shape of their own: `models::saved` checks a catalogue
		// row by row and names the row it refused, which is a better sentence
		// than `a list`.
		Kind::Catalogue | Kind::Binding => None,
	};
	match takes {
		Some(what) => Err(format!("'{}' takes {what}.", knob.name)),
		None => Ok(()),
	}
}

/// The value in force, whoever set it.
pub fn value(name: &str) -> Value { resolve(name).0 }

/// A text setting, empty when nobody has said.
pub fn text(name: &str) -> String { value(name).as_str().unwrap_or_default().to_owned() }

/// An address, or `None` when there isn't one — which every caller must treat
/// as "this box has no such thing", not as an error.
pub fn url(name: &str) -> Option<String> { Some(text(name)).filter(|v| !v.is_empty()) }

/// A count of seconds, bytes or things. `0` is the resting value everywhere
/// it appears, and each caller says what zero means for it (forever, the
/// binary's own, unlimited).
pub fn number(name: &str) -> u64 { value(name).as_u64().unwrap_or_default() }

/// Seconds. See [`number`].
pub fn secs(name: &str) -> u64 { number(name) }

/// Bytes. See [`number`].
pub fn bytes(name: &str) -> u64 { number(name) }

/// A count. See [`number`].
pub fn count(name: &str) -> u64 { number(name) }

/// A toggle.
pub fn flag(name: &str) -> bool { value(name).as_bool().unwrap_or_default() }

/// A [`Kind::SetOf`]'s members. **Empty means all of them** — a tool defaults
/// to yes and is taken away — so a caller filters with [`allows`] rather than
/// treating this as the list.
pub fn list(name: &str) -> Vec<String> {
	match value(name) {
		Value::Array(a) => a
			.iter()
			.filter_map(|v| v.as_str().map(str::to_owned))
			.collect(),
		Value::String(s) => s
			.split(',')
			.map(str::trim)
			.filter(|v| !v.is_empty())
			.map(str::to_owned)
			.collect(),
		_ => vec![],
	}
}

/// Does this `set_of` knob allow `member`? Empty allows everything.
pub fn allows(name: &str, member: &str) -> bool {
	let set = list(name);
	set.is_empty() || set.iter().any(|v| v == member)
}

// ── writing (auth only) ─────────────────────────────────────────────────────

/// Writes the turned rows, whole, and forgets the cache.
///
/// **Auth is the only caller.** One writer means the file needs no lock
/// protocol beyond the atomic rename below, and it is what makes "the page
/// saves one group at a time" safe: auth reads, merges that group, writes.
pub fn write(rows: &BTreeMap<String, Value>) -> std::io::Result<()> {
	let path = KNOBS_PATH.as_str();
	if let Some(parent) = std::path::Path::new(path).parent() {
		fs::create_dir_all(parent)?;
	}
	// Rename, not truncate-and-write: a reader that catches the box
	// mid-save would otherwise parse half a file and log a settings box as
	// broken. `reload` survives that anyway; this makes it impossible.
	let tmp = format!("{path}.part");
	fs::write(&tmp, serde_json::to_vec_pretty(rows)?)?;
	fs::rename(&tmp, path)?;
	forget();
	Ok(())
}

/// A knob back to its default: the row goes, and whatever env said is what is
/// underneath again (law 4 — a knob is a row only while it is turned).
pub fn unset(rows: &mut BTreeMap<String, Value>, name: &str) { rows.remove(name); }

// ── what happened last time ─────────────────────────────────────────────────

/// The last thing an address said, as the page reports it.
///
/// Written by whoever dialled, read by the settings page, never sealed: it is
/// a fact about this box's traffic. The page shows it **instead of** a fresh
/// ping, which is why there is no probe door on any of these services.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
	/// The knob whose address was dialled — `models.thinking`. A model is
	/// asked through a *binding*, so the outcome rides the binding's name and
	/// the page draws it under the dropdown that dialled it.
	pub knob: String,
	/// Second it happened.
	pub at: u64,
	/// `true` if it answered at all. A 500 from a model that is *there* is
	/// still an answer; a refused connection is not.
	pub answered: bool,
	/// What it said, in one line, when it didn't answer.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub why: String,
}

/// Records what an address just said. Best-effort by construction: a box that
/// cannot write this still works, and the page says `never tried`.
///
/// **A change is always written; sameness is written at most once a minute.**
/// An address that has been answering for an hour is one fact, and writing it
/// on every call would put a file write on the runtime once per tool
/// iteration; an address that has just *stopped* answering is news, and news
/// goes to disk immediately.
pub fn record(knob: &str, answered: bool, why: &str) {
	let now = get_secs();
	{
		let wrote = WROTE.rlock();
		if let Some((at, said)) = wrote.get(knob)
			&& *said == answered
			&& now.saturating_sub(*at) < OUTCOME_FLOOR_SECS
		{
			return;
		}
	}
	WROTE.wlock().insert(knob.to_owned(), (now, answered));

	let mut all = outcomes();
	all.insert(knob.to_owned(), Outcome {
		knob: knob.to_owned(),
		at: now,
		answered,
		why: why.chars().take(160).collect(),
	});
	let path = STATE_PATH.as_str();
	if let Some(parent) = std::path::Path::new(path).parent() {
		let _ = fs::create_dir_all(parent);
	}
	if let Ok(bytes) = serde_json::to_vec_pretty(&all) {
		let _ = fs::write(path, bytes);
	}
}

/// Every address's last word. Empty is a box that has dialled nothing yet.
pub fn outcomes() -> BTreeMap<String, Outcome> {
	fs::read(STATE_PATH.as_str())
		.ok()
		.and_then(|b| serde_json::from_slice(&b).ok())
		.unwrap_or_default()
}

#[cfg(test)]
mod tests;
