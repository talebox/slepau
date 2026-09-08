use std::collections::BTreeMap;

// use common::utils::get_secs;
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod blacklist;
mod src;

fn is_zero(v: &u64) -> bool { *v == 0 }

/// A person's standing in the household — a field, not a second record
/// (docs/auth_roles.md, Decision 2).
///
/// Ordered so "role down" is a comparison: a demotion is `new < old`, and
/// every demotion revokes.
#[derive(
	Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord,
)]
#[serde(rename_all = "lowercase")]
pub enum Role {
	#[default]
	Member,
	Admin,
	Super,
}

impl Role {
	pub fn is_member(&self) -> bool { *self == Self::Member }
	pub fn is_admin(&self) -> bool { *self >= Self::Admin }
	pub fn is_super(&self) -> bool { *self == Self::Super }

	/// The one word a standing is written as, everywhere it leaves Rust —
	/// the token's `role` claim, the push registry's rows, the screens.
	///
	/// Paired with [`Role::named`] and kept beside the `rename_all`
	/// attribute above so the three spellings can never drift: this is the
	/// serde name, said out loud for the places that want a `&str` rather
	/// than a `Value`.
	pub fn name(&self) -> &'static str {
		match self {
			Self::Member => "member",
			Self::Admin => "admin",
			Self::Super => "super",
		}
	}

	/// The word back into a standing, or nothing.
	///
	/// The claim table ([`crate::claim_shape`]) asks this, so the sentence it
	/// refuses with and the set it accepts are one list.
	pub fn named(name: &str) -> Option<Self> {
		match name {
			"member" => Some(Self::Member),
			"admin" => Some(Self::Admin),
			"super" => Some(Self::Super),
			_ => None,
		}
	}
}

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
	/// What the browser said it was (`User-Agent`) when the token was
	/// minted — so "your sessions" can say "Firefox on Linux" instead of
	/// asking a person to recognize an address. Defaulted + skipped so
	/// records written before it existed still read.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub device: String,
}

/// Most outstanding tokens we keep per user, so a login loop can't grow
/// the DB without bound. Older ones fall off the front.
pub const SESSIONS_MAX: usize = 8;

/// Where a device asked to be woken (`docs/notifications.md`).
///
/// A capability URL and the distributor that minted it — anyone holding
/// the URL can ring this phone, and that is all they can do with it: the
/// wake carries nothing, so there is nothing in it to read.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Push {
	/// `unifiedpush` today; `webpush` and `apns` are named in the design and
	/// are not built. Carried as the device said it, never guessed at.
	pub kind: String,
	pub endpoint: String,
}

/// A device that signs this member's writes.
///
/// Unlike a [`Session`], this **is** a device list: a key is a thing that
/// exists on a phone until somebody deletes it, so saying so is honest.
/// It reads nothing and unseals nothing — see [`crate::device`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Device {
	/// Public half, hex. The name auth's registry is keyed by.
	pub key: String,
	/// Second it was first enrolled.
	pub at: u64,
	/// Second we last heard from it — an enrolment is a heartbeat, since a
	/// device re-enrols at every login.
	pub seen: u64,
	/// Where to wake it, when it asked to be woken.
	///
	/// Here rather than in a store of its own, so it is capped with the keys
	/// and falls off with them: a phone whose key was dropped or revoked is a
	/// phone nobody can ring either, and there is no second lifetime to keep
	/// in step. `None` is a device that never registered one, or one that
	/// withdrew — both are the box exactly as it was before push existed.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub push: Option<Push>,
}

impl Device {
	/// The short name a human reads (`babab-dabab`), as the family's screens
	/// and vreji's provenance records show it.
	pub fn id(&self) -> String { client::secret::device_id(&self.key).unwrap_or_default() }

	/// The same device with its wake-up address left behind — what a screen
	/// gets.
	///
	/// An admin listing devices is looking for a phone they don't recognise,
	/// which the key's short name answers. The endpoint is a capability URL,
	/// and `keys/push.json` is the one place it belongs.
	fn unlisted(&self) -> Self {
		Self {
			push: None,
			..self.clone()
		}
	}
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct User {
	pub user: String,
	pass: String,
	pub active: bool,
	/// Member | Admin | Super. Defaulted + skipped so a member record reads
	/// and writes exactly as it did before roles existed.
	#[serde(default, skip_serializing_if = "Role::is_member")]
	pub role: Role,
	pub claims: BTreeMap<String, Value>,

	/// Tokens issued at or before this second are refused, see
	/// [`crate::revoke`]. Defaulted + skipped so DB records written
	/// before sessions existed still read.
	#[serde(default, skip_serializing_if = "is_zero")]
	pub revoked_at: u64,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub sessions: Vec<Session>,

	/// The keys this member's writes are signed with, oldest first.
	/// Defaulted + skipped, like everything added after the DB existed.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub devices: Vec<Device>,
}
#[derive(Serialize, Clone, Debug)]
pub struct UserView {
	user: String,
	active: bool,
	role: Role,
	claims: BTreeMap<String, String>,
	sessions: Vec<Session>,
	revoked_at: u64,
	/// What is signing as this member, so an admin screen can show it — and
	/// so a family can see a phone they don't recognise.
	devices: Vec<Device>,
}
/// **Your own sessions**, for the member's room (docs/ui/auth.md,
/// "Account").
///
/// The same facts [`UserView`] carries, asked by the member about
/// themselves instead of by an admin about a member — and nothing else,
/// because everything else on that screen is the admin's business.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct SessionsView {
	pub sessions: Vec<Session>,
	/// When they last signed themselves out everywhere. Zero is never.
	pub revoked_at: u64,
}

#[allow(dead_code)]
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct UserSet {
	pub active: Option<bool>,
	pub claims: Option<BTreeMap<String, Value>>,
	pub pass: Option<String>,
	/// Only a super may change it, and no change may leave the box without
	/// an active super (docs/auth_roles.md, Decision 4).
	pub role: Option<Role>,
}

impl From<&User> for UserView {
	fn from(value: &User) -> Self {
		Self {
			user: value.user.to_owned(),
			active: value.active,
			role: value.role,
			claims: value
				.claims
				.iter()
				.map(|(k, v)| (k.to_owned(), serde_json::to_string(&v).unwrap()))
				.collect(),
			sessions: value.sessions_live(common::utils::get_secs()),
			revoked_at: value.revoked_at,
			devices: value.devices.iter().map(Device::unlisted).collect(),
		}
	}
}
