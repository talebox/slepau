//! **What a person's token may carry** — the claims table, and the control
//! that turns each one (`docs/auth_super.md`, §11).
//!
//! `config/claims.toml` is the list. It was [`crate::claim_shape`]'s `match`,
//! which knew four claims and described them as JSON because JSON is what the
//! screen asked a human to type; the same editor lived three times (the
//! household's defaults, a person's record, an invite — twice) and had
//! drifted, so only one of them ever grew a real control.
//!
//! **Every claim the box reads is in the table and has its own control; there
//! is no key box, no value box and no "Add."** A person's page shows every
//! control in its resting state — `no limit`, every tool on, every grant off
//! — and the record's map only gains a key where a control was turned. A
//! claim nobody reads has no control because it has no meaning.
//!
//! The map stays open for **services**, not for keyboards: a service that
//! reads a new claim adds it here with a sentence and a control, and that is
//! the contract. Anything already on a record that the table doesn't name is
//! shown as it is, removable and never addable from a screen.

use std::collections::BTreeMap;

use common::knobs::Option_;
use lazy_static::lazy_static;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The table, baked in at build — one copy, in the repo, read by both sides.
const CLAIMS_TOML: &str = include_str!("../../../config/claims.toml");

/// What kind of control a claim is.
///
/// Deliberately not [`common::knobs::Kind`]: the two tables answer different
/// questions, and most of the settings kinds have no claim that wants them.
/// Sharing the enum would make every future kind of one a kind of the other.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
	/// A size, shown pretty and stored as the `u64` the reader wants.
	Bytes,
	/// A toggle per option. **Empty means all of them** where the thing
	/// defaults to yes (`tools`) and none of them where it defaults to no
	/// (`caps`) — which is why they are two claims and not one.
	SetOf,
	Text,
}

/// What an **empty** [`Kind::SetOf`] means — the whole difference between
/// `tools` and `caps`, said as a field rather than read out of prose.
///
/// A tool defaults to *yes* and is taken away; a grant defaults to *no* and
/// is given. The screens draw the same toggles for both and would flip every
/// one of them if this were inferred from a sentence somebody reworded.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Empty {
	/// Nothing turned means nothing granted.
	#[default]
	None,
	/// Nothing turned means all of them — the resting state is *everything*,
	/// and the first toggle off writes the explicit list.
	All,
}

/// Whose hand turns a claim.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Who {
	/// An admin sets it on a member, a super on anybody.
	Admin,
	/// **The keeper's alone.** A super sets it on anybody — an admin may not
	/// change it on anybody, their own record included, and may not hand it
	/// out on an invite either ([`keeper_only_change`], read by both doors
	/// that write a claims map).
	Super,
	/// Theirs, on their own Account — read-only everywhere else.
	Member,
	/// The box's own. Never shown, and **refused by name** at the edit door.
	Box,
}

/// One claim, as `config/claims.toml` writes it down.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Claim {
	pub name: String,
	pub title: String,
	pub kind: Kind,
	pub who: Who,
	/// The word a control shows when nobody has turned it — `no limit`,
	/// `none`. Not a default value: an untouched claim is *absent* from
	/// the record, which is what keeps a person's map empty until somebody
	/// meant something.
	#[serde(default)]
	pub resting: String,
	/// What an empty list means, for a `set_of`. See [`Empty`].
	#[serde(default)]
	pub empty: Empty,
	/// May the household set it as everyone's default (`everyone.claims`)?
	/// `tools` and `caps` say no: the box's own knob (`assistant.tools`) is
	/// the one tools list on the settings page, and a grant is given to
	/// somebody, not to whoever signs in next. A row a box already holds is
	/// still drawn there, so it can be taken off.
	#[serde(default = "yes")]
	pub everyone: bool,
	pub sentence: String,
	#[serde(default)]
	pub options: Vec<Option_>,
}

fn yes() -> bool { true }

impl Claim {
	/// Is this the box's own — never shown, never written by a person?
	pub fn reserved(&self) -> bool { self.who == Who::Box }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Table {
	#[serde(default, rename = "claim")]
	pub claims: Vec<Claim>,
}

impl Table {
	pub fn of(&self, name: &str) -> Option<&Claim> {
		self.claims.iter().find(|c| c.name == name)
	}
}

lazy_static! {
	static ref TABLE: Table = toml::from_str(CLAIMS_TOML)
		.expect("config/claims.toml is the claims table; it must parse");
}

/// The claims table this build was compiled with.
///
/// Rides the answers the screens already ask for (`GET /auth/users`,
/// `GET /auth/settings`) rather than a door of its own: auth answers 2/s per
/// IP, and the Users page already hits it twice.
pub fn table() -> &'static Table { &TABLE }

/// **Is this a name the box decides?** `user`, `role`, `iat`, `exp`.
///
/// Refused **by name** at the edit door rather than described as "ours and
/// get overwritten": somebody typing `role` should get a sentence, not a
/// saved claim that quietly does nothing at the next login.
pub fn reserved(name: &str) -> bool { TABLE.of(name).is_some_and(Claim::reserved) }

/// The shape rule for one claim, from the table — [`crate::claim_shape`]'s
/// body, with the four-arm `match` replaced by the row.
pub fn shape(name: &str, v: &Value) -> Result<(), String> {
	let Some(claim) = TABLE.of(name) else {
		// Not in the table is a service's business: `claims` is an open map,
		// and the point of an open map is that a service adds a meaning
		// without auth learning it.
		return Ok(());
	};
	let (want, ok) = match claim.kind {
		Kind::Text => ("text in quotes", v.is_string()),
		Kind::Bytes => ("a number of bytes, like 5000000000", v.is_u64()),
		Kind::SetOf => (
			"a list of names",
			v.is_string() || v.as_array().is_some_and(|a| a.iter().all(Value::is_string)),
		),
	};
	if ok {
		Ok(())
	} else {
		Err(format!("'{name}' is {want}. {v} isn't."))
	}
}

/// Reads a `set_of` claim into a list, forgiving about shape the same way
/// [`crate::caps_parse`] is: both `["a","b"]` and the single-string `"a"`
/// are accepted, and anything else contributes nothing rather than failing a
/// login.
pub fn set_parse(v: &Value) -> Vec<String> {
	match v {
		Value::String(s) => vec![s.to_owned()],
		Value::Array(a) => a
			.iter()
			.filter_map(|v| v.as_str().map(str::to_owned))
			.collect(),
		_ => vec![],
	}
}

/// Every claim a *screen* may draw, with its control and its sentence — the
/// table minus the box's own.
pub fn shown() -> Vec<&'static Claim> {
	TABLE.claims.iter().filter(|c| !c.reserved()).collect()
}

/// The claims on a record that the table has never heard of.
///
/// Shown as they are, in `code`, with a `×` — removable, never addable from
/// a screen.
pub fn strangers(claims: &BTreeMap<String, Value>) -> Vec<String> {
	claims
		.keys()
		.filter(|name| TABLE.of(name).is_none())
		.cloned()
		.collect()
}

/// **Is this a claim only the keeper may change?** The table's
/// `who = "super"` — a row an admin may not hand out, on anybody, and not on
/// an invite either.
pub fn keeper_only(claim: &Claim) -> bool { claim.who == Who::Super }

/// **Which of the keeper's claims changed hands** — the first `super` row
/// whose value differs between what a record (or an invite) already holds and
/// what a door was sent.
///
/// **Change and not presence**, because a claims map is written whole
/// (`db::modify::mod_user` replaces it, invites are minted with the whole of
/// theirs): an admin saving a member's page has to send the keeper's grant
/// back exactly as it stands, and sending it back is not touching it. A
/// removal is a change like any other, and so is adding the row to an invite
/// that never carried it (`before` is empty there).
///
/// `None` means nothing the keeper owns was touched, and the door may go on.
pub fn keeper_only_change(
	before: &BTreeMap<String, Value>,
	after: &BTreeMap<String, Value>,
) -> Option<&'static Claim> {
	table()
		.claims
		.iter()
		.find(|c| keeper_only(c) && before.get(&c.name) != after.get(&c.name))
}

/// **What a screen needs beside its own answer to draw a claim.**
///
/// The table, the household's defaults, and the box's tool ceiling — flattened
/// into whatever that screen was already fetching (docs/auth_super.md, §11),
/// because auth answers 2/s per IP and the Users page hits it twice already.
///
/// The defaults ride to an *admin* deliberately: `everyone gets this` is how a
/// person's page says where a value came from, and those claims are in every
/// member's token anyway — seeing them through a person is not the same as
/// setting them, which stays the keeper's (Decision 5).
#[derive(serde::Serialize)]
pub struct WithClaims<T> {
	#[serde(flatten)]
	pub what: T,
	/// The table minus the box's own — `user`, `role`, `iat`, `exp` are never
	/// shown, and refused by name at the write.
	pub claims_shape: Vec<&'static Claim>,
	/// What everyone gets, so a control can say `everyone gets this` and offer
	/// a `×` back to it.
	pub claims_everyone: BTreeMap<String, Value>,
	/// The box's own ceilings, by claim name — today just `tools`, from
	/// `assistant.tools`. A tool the household has off draws disabled here,
	/// `off for the whole box`.
	pub claims_ceiling: BTreeMap<String, Value>,
}

impl<T> WithClaims<T> {
	pub fn of(what: T) -> Self {
		Self {
			what,
			claims_shape: shown(),
			claims_everyone: match common::knobs::value(crate::knobs::EVERYONE) {
				Value::Object(map) => map.into_iter().collect(),
				_ => Default::default(),
			},
			claims_ceiling: [(
				"tools".to_owned(),
				Value::Array(
					common::knobs::list("assistant.tools")
						.into_iter()
						.map(Value::String)
						.collect(),
				),
			)]
			.into(),
		}
	}
}

#[cfg(test)]
mod tests;
