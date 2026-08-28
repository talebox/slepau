use argon2::{
	password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
	Argon2,
};
use common::utils::{
	DbError, REGEX_PASSWORD, REGEX_PASSWORD_HUMAN, REGEX_USERNAME, REGEX_USERNAME_HUMAN,
};
use rand_core::OsRng;

use super::{blacklist::BLACKLIST, Device, Session, User, SESSIONS_MAX};
use crate::device::DEVICES_MAX;

#[allow(dead_code)]
impl User {
	pub fn verify_login(&self, pass: &str) -> Result<(), DbError> {
		if !self.active {
			return Err(DbError::AuthError);
		}
		// PHC string -> PasswordHash.
		let parsed_hash =
			PasswordHash::new(&self.pass).expect("Error parsing existing password field");

		// Compare pass hash vs PasswordHash
		Argon2::default()
			.verify_password(pass.as_bytes(), &parsed_hash)
			.map_err(|_| DbError::AuthError)
	}
	fn hash(pass: &str) -> Result<String, DbError> {
		if !REGEX_PASSWORD.is_match(pass) {
			return Err(DbError::InvalidPassword(REGEX_PASSWORD_HUMAN.as_str()));
		}

		let salt = SaltString::generate(&mut OsRng);
		Ok(
			crate::hasher()
				.hash_password(pass.as_bytes(), &salt)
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
	pub fn session_new(&mut self, at: u64, exp: u64, ip: &str) {
		self.sessions = self.sessions_live(at);
		self.sessions.push(Session {
			at,
			exp,
			ip: ip.into(),
		});
		let extra = self.sessions.len().saturating_sub(SESSIONS_MAX);
		self.sessions.drain(..extra);
	}

	/// Records a device that just enrolled, or refreshes one we know.
	///
	/// Returns whether this is a key we hadn't seen — a login re-enrolling
	/// the same phone is a heartbeat, not news. At most [`DEVICES_MAX`]
	/// keys, oldest out first.
	pub fn device_new(&mut self, key: &str, now: u64) -> bool {
		if let Some(device) = self.devices.iter_mut().find(|d| d.key == key) {
			device.seen = now;
			return false;
		}
		self.devices.push(Device {
			key: key.to_owned(),
			at: now,
			seen: now,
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
