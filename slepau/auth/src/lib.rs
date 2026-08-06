// `ends` and `serve` came out of `main.rs` so the `talebox` bin can build
// auth's router; they say `use auth::…` throughout, which inside the
// crate resolves only through this alias.
extern crate self as auth;

use std::collections::BTreeSet;

use pasetors::claims::Claims;
use serde::{Deserialize, Serialize};
use serde_json::Value;

// use serde_json::json;

fn is_false(v: &bool) -> bool { !(*v) }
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
/// "how many households, sites, users, invites" and nothing else.
///
/// The two future customers of the same mechanism, named so nobody
/// wonders what a capability is for: lanli's read-only-everything
/// (`lanli:read`) and tavla's tool whitelist (`tavla:tool:<name>`).
pub const CAP_STATUS_READ: &str = "status:read";

/// Reads a `caps` claim value into a set.
///
/// Site and user claims are hand-edited JSON in auth's admin, so both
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

#[derive(Clone, Deserialize, Serialize, Default)]
#[serde(default)]
pub struct UserClaims {
	pub user: String,

	#[serde(skip_serializing_if = "String::is_empty")]
	pub photo: String,

	#[serde(skip_serializing_if = "is_false")]
	pub admin: bool,
	#[serde(rename = "super", skip_serializing_if = "is_false")]
	pub _super: bool,

	/// Capability grants, `domain:verb` strings (see [`CAP_STATUS_READ`]).
	///
	/// A `BTreeSet`, not a `Vec`: membership is the only question ever
	/// asked of it, duplicates are meaningless, and sorting makes the
	/// claim a function of the grant rather than of the map iteration
	/// that built it. That last part matters because the DB is written
	/// pretty in debug and compact in release (`style.md`, "Debug vs
	/// Release Serialization"), so the same grant has to mint the same
	/// claim under both. Empty is skipped on the way out and defaulted
	/// on the way in, exactly like `admin`/`super`, so every token,
	/// record and DB entry minted before this existed still reads.
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub caps: BTreeSet<String>,

	/// Media limit, in bytes
	#[serde(skip_serializing_if = "is_zero")]
	pub media_limit: u64,

	/// RFC3339 issue time. The per-user revocation watermark compares
	/// against it, so it has to survive the trip into [`UserClaims`].
	pub iat: String,

	pub exp: String,
}
impl From<&Claims> for UserClaims {
	fn from(claims: &Claims) -> Self {
		serde_json::from_str(claims.to_string().unwrap().as_str()).unwrap()
	}
}
impl UserClaims {
	/// Does this token carry `cap`?
	///
	/// Admins and supers short-circuit true, the same way `only_admins`
	/// and every other gate in the codebase treats them.
	pub fn can(&self, cap: &str) -> bool {
		self.admin || self._super || self.caps.contains(cap)
	}
}

pub mod db;
pub mod ends;
pub mod keys;
pub mod revoke;
pub mod serve;
pub mod user;
pub mod validate;

#[cfg(test)]
pub(crate) mod test_env;
