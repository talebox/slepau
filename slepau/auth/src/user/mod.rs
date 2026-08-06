use std::collections::BTreeMap;

// use common::utils::get_secs;
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod blacklist;
mod src;

fn is_zero(v: &u64) -> bool { *v == 0 }

/// A token we handed out that hasn't expired or been revoked yet.
///
/// Deliberately *not* a device list: a stateless token leaves no trace when
/// a browser throws it away, so all we can honestly say is "this signature
/// would still verify". Entries are dropped the moment that stops being
/// true, which makes the list exactly "tokens auth would still accept".
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Session {
	/// Second it was issued, matching the token's `iat`.
	pub at: u64,
	/// Second it stops verifying on its own.
	pub exp: u64,
	pub ip: String,
}

/// Most outstanding tokens we keep per user, so a login loop can't grow
/// the DB without bound. Older ones fall off the front.
pub const SESSIONS_MAX: usize = 8;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct User {
	pub user: String,
	pass: String,
	pub active: bool,
	pub claims: BTreeMap<String, Value>,

	/// Tokens issued at or before this second are refused, see
	/// [`crate::revoke`]. Defaulted + skipped so DB records written
	/// before sessions existed still read.
	#[serde(default, skip_serializing_if = "is_zero")]
	pub revoked_at: u64,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub sessions: Vec<Session>,
}
#[derive(Serialize, Clone, Debug)]
pub struct UserView {
	user: String,
	active: bool,
	claims: BTreeMap<String, String>,
	sessions: Vec<Session>,
	revoked_at: u64,
}
#[allow(dead_code)]
#[derive(Deserialize)]
pub struct UserSet {
	pub active: Option<bool>,
	pub claims: Option<BTreeMap<String, Value>>,
	pub pass: Option<String>,
}

impl From<&User> for UserView {
	fn from(value: &User) -> Self {
		Self {
			user: value.user.to_owned(),
			active: value.active,
			claims: value
				.claims
				.iter()
				.map(|(k, v)| (k.to_owned(), serde_json::to_string(&v).unwrap()))
				.collect(),
			sessions: value.sessions_live(common::utils::get_secs()),
			revoked_at: value.revoked_at,
		}
	}
}
