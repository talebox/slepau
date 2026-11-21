use argon2::{
	Argon2,
	password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use common::utils::{
	DbError, REGEX_PASSWORD, REGEX_PASSWORD_HUMAN, REGEX_USERNAME, REGEX_USERNAME_HUMAN,
};

use super::{Device, Push, SESSIONS_MAX, Session, User, blacklist::BLACKLIST};
use crate::device::DEVICES_MAX;

#[allow(dead_code)]
impl User {
	pub fn verify_login(&self, pass: &str) -> Result<(), DbError> {
		if !self.active {
			return Err(DbError::AuthError);
		}
		// A stored hash that doesn't parse is a bug, not a wrong password —
		// stay loud about it like before.
		PasswordHash::new(&self.pass).expect("Error parsing existing password field");

		Argon2::default()
			.verify_password(pass.as_bytes(), self.pass.as_str())
			.map_err(|_| DbError::AuthError)
	}
	fn hash(pass: &str) -> Result<String, DbError> {
		if !REGEX_PASSWORD.is_match(pass) {
			return Err(DbError::InvalidPassword(REGEX_PASSWORD_HUMAN.as_str()));
		}

		Ok(
			crate::hasher()
				.hash_password(pass.as_bytes())
				.unwrap()
				.to_string(),
		)
	}
	pub fn new(user: &str, pass: &str) -> Result<Self, DbError> {
		if !REGEX_USERNAME.is_match(user) {
			return Err(DbError::InvalidUsername(REGEX_USERNAME_HUMAN.as_str()));
		}
		// Substring-match longer entries (catches 'assphalt', 'tits_44'),
		// but exact-match shorter ones so common fragments like 'is'
		// don't reject legit names ('isa')
		if BLACKLIST.iter().any(|v| {
			if v.len() >= 3 {
				user.contains(v)
			} else {
				user == *v
			}
		}) {
			return Err(DbError::InvalidUsername("Username blacklisted... :|"));
		}

		Ok(Self {
			user: user.into(),
			pass: Self::hash(pass)?,
			active: true,
			role: Default::default(),
			claims: Default::default(),
			revoked_at: 0,
			sessions: Default::default(),
			devices: Default::default(),
		})
	}

	/// **The empty record a fold starts from** — a name, and nothing else.
	///
	/// `Default` deliberately is not derived: a record with every field
	/// resting reads as an active member, and a fold accumulator that fell
	/// back to it would mint a login for a person no fact ever created.
	pub(crate) fn blank(user: &str) -> Self {
		Self {
			user: user.into(),
			pass: String::new(),
			active: false,
			role: Default::default(),
			claims: Default::default(),
			revoked_at: 0,
			sessions: Default::default(),
			devices: Default::default(),
		}
	}

	/// Sets the password hash a fact carried. Crate-visible because the fold
	/// copies a hash a door already computed; it never hashes and never
	/// validates — the op's door did both before the fact existed.
	pub(crate) fn set_pass_hash(&mut self, hash: &str) { self.pass = hash.to_owned(); }

	/// The stored hash, as the fold copies it between records. Never a
	/// verification path: [`User::verify_login`] is.
	pub(crate) fn pass_hash(&self) -> &str { &self.pass }

	/// The tokens we handed out that would still verify at `now`.
	pub fn sessions_live(&self, now: u64) -> Vec<Session> {
		self
			.sessions
			.iter()
			.filter(|s| s.exp > now && s.at > self.revoked_at)
			.cloned()
			.collect()
	}

	/// Records a token we just handed out, dropping the ones that no longer
	/// verify and keeping at most [`SESSIONS_MAX`] of the rest.
	pub fn session_new(&mut self, at: u64, exp: u64, ip: &str, device: &str) {
		self.sessions = self.sessions_live(at);
		self.sessions.push(Session {
			at,
			exp,
			ip: ip.into(),
			device: device.into(),
		});
		let extra = self.sessions.len().saturating_sub(SESSIONS_MAX);
		self.sessions.drain(..extra);
	}

	/// **Forget one of this member's devices** — the roster half of *Forget this
	/// screen* (`docs/vidni.md` §7.9). Returns whether the key was here; a key
	/// this record never held is already forgotten, not an error.
	///
	/// The device's session token names it (`crate::ends::mint_for`), and
	/// `crate::session::resolve` refuses a token whose device is not enrolled —
	/// so removing the row is an immediate revocation for that device alone.
	pub fn device_forget(&mut self, key: &str) -> bool {
		let before = self.devices.len();
		self.devices.retain(|device| device.key != key);
		before != self.devices.len()
	}

	/// Records a device that just enrolled, or refreshes one we know.
	///
	/// Returns whether this is a key we hadn't seen — a login re-enrolling
	/// the same phone is a heartbeat, not news. At most [`DEVICES_MAX`]
	/// keys, oldest out first.
	///
	/// `push` is taken as given every time, because a login is the one moment
	/// a device gets to change its mind: a fresh endpoint replaces the one we
	/// had, and `None` — no field, or an explicit null — is how it withdraws.
	/// Anything else and a phone that turned notifications off would keep
	/// being rung until somebody revoked it.
	pub fn device_new(&mut self, key: &str, push: Option<Push>, now: u64) -> bool {
		if let Some(device) = self.devices.iter_mut().find(|d| d.key == key) {
			device.seen = now;
			device.push = push;
			return false;
		}
		self.devices.push(Device {
			key: key.to_owned(),
			at: now,
			seen: now,
			push,
		});
		let extra = self.devices.len().saturating_sub(DEVICES_MAX);
		self.devices.drain(..extra);
		true
	}

	/// Refuses every token handed out so far, **and every signature**.
	///
	/// A login landing in the very same second as the revocation is refused
	/// too (the comparison is `iat > revoked_at`); the member logs in again
	/// a second later. Erring that way keeps revocation the strict winner.
	///
	/// The devices go with the tokens, and that is the whole answer to "a
	/// stolen phone can sign as itself until revoked in auth": revoking is
	/// what stops it. The member's own devices enrol again at their next
	/// login, which is the round trip a revocation already costs them.
	pub fn revoke(&mut self, now: u64) {
		self.revoked_at = now;
		self.sessions.clear();
		self.devices.clear();
	}

	pub fn reset_pass(
		&mut self,
		old_pass: Option<&str>,
		pass: &str,
	) -> Result<(), DbError> {
		if let Some(old_pass) = old_pass {
			self.verify_login(old_pass)?;
		}
		self.pass = Self::hash(pass)?;

		Ok(())
	}
}
