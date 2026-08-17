//! Single-use enrollment links — for members, and for **nodes**.
//!
//! An admin mints one; the link carries the record's proquint id *and* a
//! high-entropy secret. The DB only ever holds an argon2 hash of that
//! secret, so a stolen snapshot can't redeem anything, and the id keeps the
//! lookup O(1) instead of a scan-and-verify over every outstanding invite.
//!
//! Redemption is a single `&mut self` call, which is what makes "single
//! use" true under concurrency: find, verify, create, burn all happen
//! inside one write lock on the DB.
//!
//! ## One mechanism, two things it enrolls
//!
//! The join ceremony ([`super::node`]) wanted exactly this shape, so it got
//! *this* one rather than a second: [`InviteKind::Node`] is a third kind in
//! the same record, in the same map, minted by the same [`mint_secret`] and
//! burned by the same `remove`. A parallel implementation would have been
//! two places for "single use" to stop being true, and only one of them
//! would have had the concurrency test.
//!
//! What differs is only what the invite *carries*: a member invite names a
//! site and the claims the member starts with; a node invite names no site
//! at all (a node joins the federation, not a site) and carries a
//! [`NodeGrant`] — the tier the human is offering.

use std::collections::{BTreeMap, BTreeSet};

use argon2::{
	password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
	Argon2,
};
use common::{
	federation::{Tier, CAP_MOBILE},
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
	/// Enrolls a **box**, at a tier. Redeemed by the joining node with the
	/// node key it minted itself, not by a browser with a password — see
	/// [`super::node`].
	Node,
}

/// What a node invite offers the box that redeems it.
///
/// Held on the *invite* rather than decided at approval time, on purpose:
/// the tier a human offered when they handed out the link is the tier they
/// are later asked to sign. An invite that says "blind holder" and approves
/// as a member is the custody line breaking quietly, in the one place
/// nobody re-reads.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct NodeGrant {
	/// Key possession, and nothing else.
	pub tier: Tier,
	/// The unit `spread` counts. Two copies in one house are one fire.
	pub household: String,
	/// Relative share of new blobs. `0` enrolls a box and gives it none.
	pub weight: u32,
	/// Drives away. Excluded from placement entirely: **pins hold, never
	/// count**.
	pub mobile: bool,
}

impl Default for NodeGrant {
	/// **Blind.** The answer to "I'm not sure" has to be the safe one, and
	/// the safe one is a box that holds ciphertext and can read none of it.
	/// A default that leaked the family key would be a default nobody
	/// noticed until the albums were already at the cousin's.
	fn default() -> Self {
		Self {
			tier: Tier::Blind,
			household: String::new(),
			weight: 1,
			mobile: false,
		}
	}
}

impl NodeGrant {
	pub(crate) fn is_default(&self) -> bool { *self == Self::default() }

	/// The doc caps this grant becomes.
	///
	/// Exactly one tier cap, never a union: `NodeEntry::tier` reads the
	/// highest cap present, so root implies member implies blind by
	/// *reading*, and writing them all would only give a later editor a way
	/// to strip one and change the tier. A blind holder therefore never
	/// carries `member`, which is the single thing this function exists to
	/// make hard to get wrong.
	pub fn caps(&self) -> BTreeSet<String> {
		let mut caps: BTreeSet<String> = [self.tier.as_str().to_owned()].into();
		if self.mobile {
			caps.insert(CAP_MOBILE.to_owned());
		}
		caps
	}
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Invite {
	pub id: InviteId,
	/// Argon2 hash of the secret. The secret itself is shown once, at
	/// creation, and never stored.
	pub secret: String,
	/// The site a member invite enrolls into. `None` for a node invite: a
	/// node joins the federation, and the federation has no site.
	///
	/// Defaulted so every invite written before nodes existed — all of which
	/// carry a site — reads back unchanged.
	#[serde(default)]
	pub site: Option<SiteId>,
	pub kind: InviteKind,
	/// The username the admin picked. `Enroll` may leave it empty and let
	/// the invitee choose; `Reset` always names its user.
	#[serde(default)]
	pub user: String,
	/// Claims — `caps` and `home` included — the redeemed user starts with.
	#[serde(default)]
	pub claims: BTreeMap<String, Value>,
	/// What a node invite offers. Skipped when it is the default, so a
	/// member invite still serializes to exactly the bytes it always did.
	#[serde(default, skip_serializing_if = "NodeGrant::is_default")]
	pub node: NodeGrant,
	/// Admin that minted it, for the audit trail.
	pub issuer: String,
	pub created: u64,
	pub expires: u64,
}

impl Invite {
	pub fn expired(&self, now: u64) -> bool { self.expires <= now }

	pub(crate) fn verify(&self, secret: &str) -> Result<(), DbError> {
		let parsed = PasswordHash::new(&self.secret).map_err(|_| DbError::AuthError)?;
		Argon2::default()
			.verify_password(secret.as_bytes(), &parsed)
			.map_err(|_| DbError::AuthError)
	}
}

/// The half every invite shares: a high-entropy secret, and the argon2 hash
/// that is all the DB ever keeps of it.
///
/// One implementation because "single use" is a property of this pair — a
/// second mint-and-verify grown for nodes would be a second place for it to
/// stop being true, and only one of the two would have had the racing test.
pub(crate) fn mint_secret() -> Result<(String, String), DbError> {
	let secret = Alphanumeric.sample_string(&mut rand::rng(), SECRET_LEN);
	let salt = SaltString::generate(&mut OsRng);
	let hash = crate::hasher()
		.hash_password(secret.as_bytes(), &salt)
		.map_err(|_| DbError::Custom("Hashing the invite secret failed.".into()))?
		.to_string();
	Ok((secret, hash))
}

/// Clamps a requested lifetime with [`INVITE_MAX_AGE`], defaulting an
/// unset one to [`INVITE_DEFAULT_AGE`]. Shared by both kinds: the bound on
/// how long a leaked link is worth anything doesn't depend on what it
/// enrolls.
pub(crate) fn invite_age(max_age: u64) -> u64 {
	if max_age == 0 {
		INVITE_DEFAULT_AGE
	} else {
		max_age.min(INVITE_MAX_AGE)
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
	pub site: Option<SiteId>,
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

/// One live link, of either kind, shaped for the front desk's **Expiring**
/// band (docs/ui/auth.md).
///
/// Both kinds in one row because the desk's question is *what promises are
/// burning down*, and a fuse doesn't care what it enrols. What a row says
/// about its target does differ — a member invite names a site and maybe a
/// name, a node invite names the tier and household it offers — so both are
/// here and the absent one is the answer for the other kind.
#[derive(Serialize)]
pub struct DeskInvite {
	pub id: InviteId,
	pub kind: InviteKind,
	pub site: Option<SiteId>,
	/// The site's human name, so a row never makes a reader look a quint up.
	pub site_name: String,
	/// The name the admin picked, when they picked one.
	pub user: String,
	/// What a node invite offers. Absent on a member invite.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub grant: Option<NodeGrant>,
	pub issuer: String,
	pub created: u64,
	pub expires: u64,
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
		// A node invite has no site to outlive, so `None` survives — the
		// alternative silently deletes the federation's join links the first
		// time anybody mints anything.
		self
			.invites
			.retain(|_, i| !i.expired(now) && i.site.map_or(true, |s| sites.contains_key(&s)));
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
				InviteKind::Node => {
					return Err(DbError::Custom(
						"A node invite enrolls a box in the federation, not a member in a \
						 site. Mint it from the federation screen."
							.into(),
					))
				},
			}
		}

		let now = get_secs();
		let (secret, hash) = mint_secret()?;

		let invite = Invite {
			id: Default::default(),
			secret: hash,
			site: Some(site_id),
			kind: v.kind,
			user: v.user,
			claims: parse_claims(v.claims)?,
			node: Default::default(),
			issuer: admin.into(),
			created: now,
			expires: now + invite_age(v.max_age),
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
			.filter(|i| i.site == Some(site_id) && !i.expired(now));

		Ok(DataSlice {
			items: invites.clone().take(10).map(InviteView::from).collect(),
			total: invites.count(),
		})
	}

	/// **Every live link this admin may see**, soonest to lapse first.
	///
	/// The desk's aggregate, and the one view that crosses the two kinds:
	/// until now an invite was only reachable per-site, which is a fine shape
	/// for the site's own screen and no shape at all for "what is burning
	/// down". Member invites are a site's, so an admin sees the ones for sites
	/// they hold; node invites are the federation's, and every admin already
	/// mints and revokes those ([`DBAuth::get_node_invites`]).
	///
	/// Sorted here rather than on the screen, because the desk polls: a list
	/// that reshuffles between two answers is a list somebody eventually
	/// revokes the wrong row of. The id breaks ties for the same reason —
	/// `invites` is a `HashMap`, so equal expiries would otherwise come back
	/// in whatever order the map felt like.
	pub fn get_all_invites(&self, admin: &str) -> Result<Vec<DeskInvite>, DbError> {
		let record = self.admins.get(admin).ok_or(DbError::AuthError)?;
		let record = record.read().unwrap();
		let now = get_secs();

		let mut out: Vec<DeskInvite> = self
			.invites
			.values()
			.filter(|i| !i.expired(now))
			.filter(|i| match i.site {
				Some(site) => self.assert_site_access(&record, site).is_ok(),
				None => i.kind == InviteKind::Node,
			})
			.map(|i| DeskInvite {
				id: i.id,
				kind: i.kind,
				site: i.site,
				site_name: i
					.site
					.and_then(|s| self.sites.get(&s))
					.map(|s| s.read().unwrap().name.to_owned())
					.unwrap_or_default(),
				user: i.user.to_owned(),
				grant: (i.kind == InviteKind::Node).then(|| i.node.clone()),
				issuer: i.issuer.to_owned(),
				created: i.created,
				expires: i.expires,
			})
			.collect();
		out.sort_by_key(|i| (i.expires, i.id));
		Ok(out)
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
			.filter(|i| i.site == Some(site_id))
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

		let site = invite
			.site
			.and_then(|s| self.sites.get(&s))
			.ok_or(DbError::NotFound)?;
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
				invite.site.ok_or(DbError::NotFound)?,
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
			// Unreachable through the public door (a node invite carries no
			// site, so the `ok_or` above already refused), and spelled out
			// anyway: a box does not enrol by picking a password.
			InviteKind::Node => return Err(DbError::NotFound),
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
