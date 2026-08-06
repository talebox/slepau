//! Single-use enrollment links.
//!
//! An admin mints one; the link carries the record's proquint id *and* a
//! high-entropy secret. The DB only ever holds an argon2 hash of that
//! secret, so a stolen snapshot can't redeem anything, and the id keeps the
//! lookup O(1) instead of a scan-and-verify over every outstanding invite.
//!
//! Redemption is a single `&mut self` call, which is what makes "single
//! use" true under concurrency: find, verify, create, burn all happen
//! inside one write lock on the DB.

use std::collections::BTreeMap;

use argon2::{
	password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
	Argon2,
};
use common::{
	proquint::Proquint,
	utils::{get_secs, DataSlice, DbError},
};
use rand::distr::{Alphanumeric, SampleString};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
	modify::parse_claims,
	site::{Site, SiteId},
	DBAuth,
};
use crate::user::User;

pub type InviteId = Proquint<u32>;

/// Longest an enrollment link may live, in seconds (7 days).
///
/// Same shape of promise as `TOKEN_MAX_AGE_CAP`: the expiry is the bound on
/// how long a leaked link is worth anything.
pub const INVITE_MAX_AGE: u64 = 60 * 60 * 24 * 7;
/// Life of a link the admin didn't put a number on (1 day).
pub const INVITE_DEFAULT_AGE: u64 = 60 * 60 * 24;

/// Alphanumeric characters of secret, ~256 bits of entropy.
const SECRET_LEN: usize = 43;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InviteKind {
	/// Creates a member; the invitee picks the password.
	#[default]
	Enroll,
	/// Resets an existing member's password, so the help desk never
	/// learns it.
	Reset,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Invite {
	pub id: InviteId,
	/// Argon2 hash of the secret. The secret itself is shown once, at
	/// creation, and never stored.
	pub secret: String,
	pub site: SiteId,
	pub kind: InviteKind,
	/// The username the admin picked. `Enroll` may leave it empty and let
	/// the invitee choose; `Reset` always names its user.
	#[serde(default)]
	pub user: String,
	/// Claims — `caps` included — the redeemed user starts with.
	#[serde(default)]
	pub claims: BTreeMap<String, Value>,
	/// Admin that minted it, for the audit trail.
	pub issuer: String,
	pub created: u64,
	pub expires: u64,
}

impl Invite {
	pub fn expired(&self, now: u64) -> bool { self.expires <= now }

	fn verify(&self, secret: &str) -> Result<(), DbError> {
		let parsed = PasswordHash::new(&self.secret).map_err(|_| DbError::AuthError)?;
		Argon2::default()
			.verify_password(secret.as_bytes(), &parsed)
			.map_err(|_| DbError::AuthError)
	}
}

/// What the admin posts to mint one.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct InviteSet {
	pub user: String,
	pub claims: BTreeMap<String, Value>,
	/// Seconds, clamped by [`INVITE_MAX_AGE`]; 0 means
	/// [`INVITE_DEFAULT_AGE`].
	pub max_age: u64,
	pub kind: InviteKind,
}

/// What the admin gets back once, at creation. The only time the secret
/// leaves this module.
#[derive(Serialize)]
pub struct InviteSecret {
	pub id: InviteId,
	pub secret: String,
	pub user: String,
	pub kind: InviteKind,
	pub expires: u64,
}

/// What listing an invite shows. Never the secret, not even its hash.
#[derive(Serialize)]
pub struct InviteView {
	pub id: InviteId,
	pub site: SiteId,
	pub kind: InviteKind,
	pub user: String,
	pub claims: BTreeMap<String, Value>,
	pub issuer: String,
	pub created: u64,
	pub expires: u64,
}
impl From<&Invite> for InviteView {
	fn from(value: &Invite) -> Self {
		Self {
			id: value.id,
			site: value.site,
			kind: value.kind,
			user: value.user.to_owned(),
			claims: value.claims.to_owned(),
			issuer: value.issuer.to_owned(),
			created: value.created,
			expires: value.expires,
		}
	}
}

/// What the landing page learns before it asks for a password. Costs the
/// secret to read, so it leaks nothing a redeemer doesn't already hold.
#[derive(Serialize)]
pub struct InvitePeek {
	pub kind: InviteKind,
	/// Empty when the invitee gets to pick their own name.
	pub user: String,
	pub site_name: String,
	pub expires: u64,
}

/// What the invitee posts to redeem.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct InviteRedeem {
	pub id: InviteId,
	pub secret: String,
	/// Ignored when the invite already names its user.
	pub user: String,
	pub pass: String,
}

impl DBAuth {
	/// Drops invites nobody can redeem anymore.
	pub fn prune_invites(&mut self, now: u64) {
		let sites = &self.sites;
		self
			.invites
			.retain(|_, i| !i.expired(now) && sites.contains_key(&i.site));
	}

	pub fn new_invite(
		&mut self,
		admin: &str,
		site_id: SiteId,
		v: InviteSet,
	) -> Result<InviteSecret, DbError> {
		{
			let admin = self.admins.get(admin).ok_or(DbError::AuthError)?;
			let admin = admin.read().unwrap();
			self.assert_site_access(&admin, site_id)?;
		}
		let site = self.sites.get(&site_id).ok_or(DbError::NotFound)?;

		// A reset link has to name someone who exists; an enrollment link
		// that names someone must not collide with them.
		{
			let site = site.read().unwrap();
			match v.kind {
				InviteKind::Reset => {
					if !site.users.contains_key(&v.user) {
						return Err(DbError::NotFound);
					}
				},
				InviteKind::Enroll => {
					if !v.user.is_empty() && site.users.contains_key(&v.user) {
						return Err(DbError::UserTaken);
					}
				},
			}
		}

		let now = get_secs();
		let max_age = if v.max_age == 0 {
			INVITE_DEFAULT_AGE
		} else {
			v.max_age.min(INVITE_MAX_AGE)
		};

		let secret = Alphanumeric.sample_string(&mut rand::rng(), SECRET_LEN);
		let salt = SaltString::generate(&mut OsRng);
		let hash = Argon2::default()
			.hash_password(secret.as_bytes(), &salt)
			.map_err(|_| DbError::Custom("Hashing the invite secret failed.".into()))?
			.to_string();

		let invite = Invite {
			id: Default::default(),
			secret: hash,
			site: site_id,
			kind: v.kind,
			user: v.user,
			claims: parse_claims(v.claims),
			issuer: admin.into(),
			created: now,
			expires: now + max_age,
		};
		let out = InviteSecret {
			id: invite.id,
			secret,
			user: invite.user.to_owned(),
			kind: invite.kind,
			expires: invite.expires,
		};

		self.prune_invites(now);
		self.invites.insert(invite.id, invite);
		Ok(out)
	}

	pub fn get_invites(
		&self,
		admin: &str,
		site_id: SiteId,
	) -> Result<DataSlice<InviteView>, DbError> {
		let admin = self.admins.get(admin).ok_or(DbError::AuthError)?;
		let admin = admin.read().unwrap();
		self.assert_site_access(&admin, site_id)?;

		let now = get_secs();
		let invites = self
			.invites
			.values()
			.filter(|i| i.site == site_id && !i.expired(now));

		Ok(DataSlice {
			items: invites.clone().take(10).map(InviteView::from).collect(),
			total: invites.count(),
		})
	}

	pub fn del_invite(
		&mut self,
		admin: &str,
		site_id: SiteId,
		id: InviteId,
	) -> Result<(), DbError> {
		{
			let admin = self.admins.get(admin).ok_or(DbError::AuthError)?;
			let admin = admin.read().unwrap();
			self.assert_site_access(&admin, site_id)?;
		}
		self
			.invites
			.get(&id)
			.filter(|i| i.site == site_id)
			.ok_or(DbError::NotFound)?;
		self.invites.remove(&id);
		Ok(())
	}

	/// What the landing page shows before asking for a password.
	pub fn peek_invite(&self, id: InviteId, secret: &str) -> Result<InvitePeek, DbError> {
		let now = get_secs();
		let invite = self.invites.get(&id).ok_or(DbError::NotFound)?;
		if invite.expired(now) {
			return Err(DbError::NotFound);
		}
		invite.verify(secret)?;

		let site = self.sites.get(&invite.site).ok_or(DbError::NotFound)?;
		Ok(InvitePeek {
			kind: invite.kind,
			user: invite.user.to_owned(),
			site_name: site.read().unwrap().name.to_owned(),
			expires: invite.expires,
		})
	}

	/// Redeems an invite and burns it.
	///
	/// Returns what [`DBAuth::login`] returns so the caller mints the very
	/// same cookie — an invitee lands logged in, indistinguishable from
	/// someone who typed a password into `/login`.
	///
	/// The invite is only burned once the user exists (or the reset went
	/// through): a bad password bounces off it and the link still works.
	pub fn redeem_invite(
		&mut self,
		id: InviteId,
		secret: &str,
		user: &str,
		pass: &str,
	) -> Result<(User, Site, usize), DbError> {
		let now = get_secs();

		let (site_id, kind, user, claims) = {
			let invite = self.invites.get(&id).ok_or(DbError::NotFound)?;
			if invite.expired(now) {
				return Err(DbError::NotFound);
			}
			invite.verify(secret)?;
			(
				invite.site,
				invite.kind,
				if invite.user.is_empty() {
					user.to_owned()
				} else {
					invite.user.to_owned()
				},
				invite.claims.to_owned(),
			)
		};

		match kind {
			InviteKind::Enroll => {
				self.new_user(&user, pass, site_id)?;
				if !claims.is_empty() {
					let site = self.sites.get(&site_id).ok_or(DbError::NotFound)?;
					let mut site = site.write().unwrap();
					let u = site.users.get_mut(&user).ok_or(DbError::NotFound)?;
					u.claims = claims;
				}
			},
			InviteKind::Reset => {
				let site = self.sites.get(&site_id).ok_or(DbError::NotFound)?;
				let mut site = site.write().unwrap();
				let u = site.users.get_mut(&user).ok_or(DbError::NotFound)?;
				u.reset_pass(None, pass)?;
			},
		}

		// Burned. Same write lock as everything above it, so two racing
		// redemptions can't both get here.
		self.invites.remove(&id);

		let site = self.sites.get(&site_id).ok_or(DbError::NotFound)?;
		let site = site.read().unwrap();
		let u = site.users.get(&user).ok_or(DbError::NotFound)?;
		Ok((u.clone(), site.clone(), site.max_age))
	}
}
