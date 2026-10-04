// `ends` and `serve` came out of `main.rs` so the `talebox` bin can build
// auth's router; they say `use auth::…` throughout, which inside the
// crate resolves only through this alias.
extern crate self as auth;

use std::collections::BTreeSet;

use pasetors::claims::Claims;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::user::Role;

// use serde_json::json;

fn is_zero(v: &u64) -> bool { *v == 0 }

/// Upper bound on a minted token's lifetime, in seconds (7 days).
///
/// The TTL *is* the revocation latency: chosen, bounded, visible.
pub const TOKEN_MAX_AGE_CAP: usize = 60 * 60 * 24 * 7;

/// Clamps a site's configured `max_age` with [`TOKEN_MAX_AGE_CAP`],
/// so no site can mint a month-long token.
pub fn token_max_age(site_max_age: usize) -> usize { site_max_age.min(TOKEN_MAX_AGE_CAP) }

/// Read-only access to a slepau's status/stats.
///
/// Held today by the safety screen's service account, which asks auth
/// "how many households, sites, users, invites" and nothing else — and by
/// the keeper of the box, since [`UserClaims::can`] short-circuits for a
/// super and no longer for an admin (docs/auth_super.md, Decision 2).
///
/// This comment used to name tavla's tool whitelist as the next customer of
/// the same mechanism (`tavla:tool:<name>`). **It isn't one** — that is
/// [`UserClaims::tools`], a claim (docs/auth_super.md, §11). The two have
/// opposite defaults: a grant defaults to *no* and short-circuits to *yes*
/// for a super, while a tool defaults to *yes* for everyone and is taken
/// away. Two shapes, two defaults; forcing one through the other would make
/// every toggle on the screen lie about what it does.
pub const CAP_STATUS_READ: &str = "status:read";

/// Read-only access to kurji's facts — the tree walk and the records'
/// meta — for the librarian (`docs/lanli.md`, ask #1).
///
/// Held by lanli, which builds its index with this and **never** gets a
/// write: facts flow kurji → lanli, judgments flow back as lanli's own
/// views, and every facet answer is re-scoped at query time to what the
/// asker's own token can read. In the interim lanli proves itself with a
/// service token ([`service::mint`]`("lanli")`), which kurji reads as
/// carrying exactly this cap; a user granted `lanli:read` in their claims
/// gets the same doors.
pub const CAP_LANLI_READ: &str = "lanli:read";

/// Reads a `caps` claim value into a set.
///
/// User claims are hand-edited JSON in auth's admin, so both
/// `["a","b"]` and the single-string `"a"` are accepted; anything else
/// contributes nothing rather than failing a login.
pub fn caps_parse(v: &Value) -> BTreeSet<String> {
	match v {
		Value::String(s) => [s.to_owned()].into(),
		Value::Array(a) => a
			.iter()
			.filter_map(|v| v.as_str().map(|v| v.to_owned()))
			.collect(),
		_ => Default::default(),
	}
}

/// **Would this claim read back into [`UserClaims`]?** `Ok`, or the
/// sentence that says why not, with the claim's name in it.
///
/// One table for the whole life of a token, because a claim is written
/// once and read at every door of every slepau. The edit doors
/// (`db::modify::check_claims`) refuse a value here so an admin sees the
/// refusal at the keyboard; mint keeps one that got past them — a peer's
/// fact, a hand-edited row — out of the token; and the verify door
/// ([`UserClaims::try_from`]) answers a token that carries one anyway with
/// this sentence, never a panic. Claims the table doesn't name are the
/// services' business: `claims` is an open map, and the point of an open
/// map is that a service adds a meaning without auth learning it.
///
/// **The table is `config/claims.toml`** (docs/auth_super.md, §11), lifted
/// out of the `match` that used to be here so both sides read it — and so
/// every claim has a *control* on the screens instead of a JSON box somebody
/// has to know the grammar of. This stays as the one name every slepau
/// already calls; [`claims::shape`] is the rule.
pub fn claim_shape(name: &str, v: &Value) -> Result<(), String> { claims::shape(name, v) }

#[derive(Clone, Deserialize, Serialize, Default)]
#[serde(default)]
pub struct UserClaims {
	pub user: String,

	#[serde(skip_serializing_if = "String::is_empty")]
	pub photo: String,

	/// A free-form birthdate string, set on your account and parsed by the
	/// clock. A fact about *you*, not about a box, so it rides the token the
	/// same way `photo` does — and, like `photo`, it has to be named here or
	/// the round trip through this struct silently drops it: `mint` writes it
	/// into the token, but `/auth/user` answers with a `UserClaims`, and a
	/// claim this struct doesn't know is a claim nobody downstream ever sees.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub birthday: String,

	/// **What this person is to the household** — the one standing, carried
	/// as a word (`member` · `admin` · `super`) instead of the two
	/// bools it replaces (docs/auth_super.md, Decision 1).
	///
	/// One field because there is one ladder: two bools could say
	/// "super but not admin", which the record can't mean and no door
	/// wanted to read. Skipped when it is `member` and defaulted on the way
	/// in, so a member's token carries no role field and one that omits it
	/// reads back as a member. A promotion waits for the holder's next
	/// login — deliberate, and cheap: the TTL is the revocation latency
	/// everywhere else too.
	#[serde(skip_serializing_if = "Role::is_member")]
	pub role: Role,

	/// Capability grants, `domain:verb` strings (see [`CAP_STATUS_READ`]).
	///
	/// A `BTreeSet`, not a `Vec`: membership is the only question ever
	/// asked of it, duplicates are meaningless, and sorting makes the
	/// claim a function of the grant rather than of the map iteration
	/// that built it. That last part matters because the DB is written
	/// pretty in debug and compact in release (`style.md`, "Debug vs
	/// Release Serialization"), so the same grant has to mint the same
	/// claim under both. Empty is skipped on the way out and defaulted on
	/// the way in, exactly like `role`, so a grant-less token, record or DB
	/// entry omits it and reads back empty.
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub caps: BTreeSet<String>,

	/// **The assistant's tools, for this person** — within the box's own
	/// ceiling (`assistant.tools`, docs/auth_super.md §10): tavla allows a
	/// tool only when box **and** person do.
	///
	/// Empty is *the box's list*, not *none* — a tool defaults to yes and is
	/// taken away, which is the opposite default from a grant and the whole
	/// reason this is a claim and not a `tavla:tool:<name>` cap. `can()`
	/// short-circuits to yes for a super, and a grant defaults to no; forcing
	/// one of these shapes through the other makes the toggles lie.
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub tools: BTreeSet<String>,

	/// **The picture styles this person may ask for** — the `style` claim
	/// (`config/claims.toml`'s row of the same name, today the one option
	/// `woman`), read by tavla's `gen_image` gate (`tools::Asker::may_style`):
	/// the schema offers the model the style only where this holds it, and the
	/// runner asks the same question again before the NSFW LoRAs are reached.
	///
	/// **The grant is the person's; the room is tavla's second half of it**
	/// (`docs/auth_super.md` §11): the token says what they may ask for, and
	/// `Asker::may_style` honours it in a chat of their own with her and
	/// nowhere else, because the picture lands in everybody's log.
	///
	/// **The `caps` default, not the `tools` one**: empty is *none*. A style
	/// is given to somebody (an admin sets it on a member, a super on
	/// anybody), where a tool is taken away from everybody by the household
	/// list — and a claim this struct doesn't name is a claim nobody
	/// downstream ever sees (the `birthday` note above), so it has to be
	/// named here to ride the token at all.
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub style: BTreeSet<String>,

	/// Media limit, in bytes
	#[serde(skip_serializing_if = "is_zero")]
	pub media_limit: u64,

	/// RFC3339 issue time. The per-user revocation watermark compares
	/// against it, so it has to survive the trip into [`UserClaims`].
	pub iat: String,

	pub exp: String,
}
/// A verified token's claims, read into the shape every slepau acts on —
/// or the sentence saying which claim can't be.
///
/// `TryFrom` and not `From`, on purpose: this runs inside every service's
/// middleware, on every request, and the one thing it must never do is
/// panic there. A token that verifies but doesn't fit is a box whose admin
/// typed `media_limit: "10gb"` into the settings — and used to be a box
/// nobody could log in to, revocation included, until the token aged out.
impl TryFrom<&Claims> for UserClaims {
	type Error = String;

	fn try_from(claims: &Claims) -> Result<Self, String> {
		let map: serde_json::Map<String, Value> = claims
			.to_string()
			.ok()
			.and_then(|text| serde_json::from_str(&text).ok())
			.ok_or_else(|| "the claims aren't JSON".to_owned())?;
		for (name, v) in &map {
			claim_shape(name, v)?;
		}
		// The table above is the sentence; this is the guarantee. A field
		// added to the struct and not to the table still can't panic a door.
		serde_json::from_value(Value::Object(map)).map_err(|err| err.to_string())
	}
}
impl UserClaims {
	/// **Is this an admin (or a super)?** The ladder is ordered, so an
	/// admin's door opens for a super too.
	pub fn is_admin(&self) -> bool { self.role.is_admin() }

	/// **Is this the keeper of the box?**
	pub fn is_super(&self) -> bool { self.role.is_super() }

	/// **May the assistant use `tool` for this person?**
	///
	/// The person's half of `box ∩ person`; tavla asks its own knob for the
	/// other half. Empty means the box's list, so a member nobody has
	/// narrowed gets exactly what the household allows.
	pub fn may_use(&self, tool: &str) -> bool {
		self.tools.is_empty() || self.tools.iter().any(|t| t == tool)
	}

	/// Does this token carry `cap`?
	///
	/// **A super short-circuits true; an admin does not** (docs/auth_super.md,
	/// Decision 2). The owner of the box holds every grant — anything a
	/// grant opens, a shell on the machine opens anyway — while an admin
	/// holds their role's doors plus exactly the grants somebody wrote down.
	/// The two that changed hands here are `status:read` (the safety screen)
	/// and `lanli:read` (media's librarian): both are the box's business, not
	/// the roster's.
	pub fn can(&self, cap: &str) -> bool { self.role.is_super() || self.caps.contains(cap) }
}

/// The argon2 auth hashes *with*, wherever it makes a new one — a
/// password ([`user::User::hash`]) or an invite secret
/// ([`db::invite::mint_secret`]).
///
/// `Argon2::default()` is the shipped answer. Two things — both test
/// lanes, never production — pick the cheap branch instead:
///
/// - `cfg!(test)`, this crate's own unit tests: they mint users and
///   invites constantly, and at production cost the suite is argon2, not
///   auth (~20 s of wall for 91 tests, all of it hashing).
/// - [`pool::escrow::argon2_light`]: an integration test that boots
///   twenty-five real boxes pays two to four production-cost hashes per
///   box to reach a subject that is about sockets or routing. The knob is
///   set by the test harness and by nothing else — `tests/it/config_audit.rs`
///   fails if any shipped config so much as names it.
///
/// Verifying takes no equivalent: a PHC string carries the parameters it
/// was made with, so `verify_password` is as cheap or as dear as the hash
/// in front of it, whatever this says today.
pub(crate) fn hasher() -> argon2::Argon2<'static> {
	hasher_costed(cfg!(test) || pool::escrow::argon2_light())
}

/// The two costs [`hasher`] chooses between, split out so a test can pin
/// the strong branch without being able to take it.
fn hasher_costed(light: bool) -> argon2::Argon2<'static> {
	if !light {
		return argon2::Argon2::default();
	}
	argon2::Argon2::new(
		argon2::Algorithm::Argon2id,
		argon2::Version::V0x13,
		argon2::Params::new(
			argon2::Params::MIN_M_COST,
			argon2::Params::MIN_T_COST,
			argon2::Params::MIN_P_COST,
			None,
		)
		.expect("argon2's own minimums are legal parameters"),
	)
}

pub mod claims;
pub mod db;
pub mod device;
pub mod ends;
pub mod fed;
pub mod keys;
pub mod knobs;
pub mod push;
pub mod refresh;
pub mod relay;
pub mod revoke;
pub mod serve;
pub mod service;
pub mod session;
pub mod user;
pub mod validate;

#[cfg(test)]
pub(crate) mod test_env;

#[cfg(test)]
mod tests {
	/// What every real boot hashes with. `cfg!(test)` and `ARGON2_LIGHT`
	/// only ever weaken hashes made *inside a test process*; the strong
	/// branch has to stay [`argon2::Argon2::default`]-grade — OWASP's
	/// recommended parameters — and a dependency bump that quietly lowered
	/// them should fail here, not in production.
	#[test]
	fn shipped_hasher_params_stay_strong() {
		assert!(
			!pool::escrow::argon2_light(),
			"nothing shipped may set ARGON2_LIGHT"
		);
		let strong = super::hasher_costed(false);
		let params = strong.params();
		assert!(
			params.m_cost() >= 19 * 1024,
			"memory cost fell below 19 MiB: {}",
			params.m_cost()
		);
		assert!(
			params.t_cost() >= 2,
			"passes fell below 2: {}",
			params.t_cost()
		);
		assert!(params.p_cost() >= 1);
	}
}
