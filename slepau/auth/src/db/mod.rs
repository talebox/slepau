use std::collections::{BTreeMap, HashMap};

use common::utils::{get_secs, hostname_normalize, DbError, LockedAtomic, LockedWeak};
use serde_json::Value;

use self::{
	invite::{Invite, InviteId},
	node::Join,
	site::{Admin, Site, SiteId},
};
use crate::user::{SessionsView, User};
pub mod data;
pub mod invite;
pub mod node;
pub mod site;
pub mod stats;

pub mod delete;
pub mod get;
pub mod modify;
pub mod new;

#[derive(Default)]
pub struct DBAuth {
	/// Site Id -> Site
	pub sites: HashMap<SiteId, LockedAtomic<Site>>,
	/// Host -> Site
	pub hosts: HashMap<String, LockedWeak<Site>>,
	/// UserName -> Admin
	pub admins: HashMap<String, LockedAtomic<Admin>>,
	/// Invite Id -> outstanding single-use enrollment link. Members *and*
	/// nodes: one record, one secret mechanism, one burn (see
	/// [`invite::InviteKind`]).
	pub invites: HashMap<InviteId, Invite>,
	/// Invite Id -> a node that redeemed its secret and is waiting for a
	/// human holding root to sign it into the placement doc.
	///
	/// Ordered, unlike the invites: this is a list a person approves from,
	/// and a list that reshuffles between two page loads is a list somebody
	/// eventually clicks the wrong row in.
	pub joins: BTreeMap<InviteId, Join>,
}

impl DBAuth {
	/// Make sure the given user is a super admin
	pub(crate) fn assert_super(&self, admin: &str) -> Result<(), DbError> {
		self
			.admins
			.get(admin)
			.filter(|v| v.read().unwrap()._super)
			.map(|_| ())
			.ok_or(DbError::AuthError)
	}

	/// Find a site in the admin's site list
	pub(crate) fn find_admin_site(
		admin: &Admin,
		site_id: SiteId,
	) -> Option<LockedAtomic<Site>> {
		admin
			.sites
			.iter()
			.filter_map(|v| v.upgrade())
			.find(|v| v.read().unwrap().id == site_id)
	}

	/// Check the admin owns the site, or is super
	pub(crate) fn assert_site_access(
		&self,
		admin: &Admin,
		site_id: SiteId,
	) -> Result<(), DbError> {
		if admin._super || Self::find_admin_site(admin, site_id).is_some() {
			Ok(())
		} else {
			Err(DbError::AuthError)
		}
	}

	pub fn host_to_site_id(&self, host: &str) -> (String, Option<SiteId>) {
		let host = hostname_normalize(host);
		(
			host.into(),
			self
				.hosts
				.get(host)
				.or_else(|| self.hosts.get("any"))
				.and_then(|s| s.upgrade().map(|s| s.read().unwrap().id)),
		)
	}

	pub fn login(
		&self,
		user: &str,
		pass: &str,
		site: Option<SiteId>,
	) -> Result<(User, Option<Site>, bool, bool, usize), DbError> {
		if let Some(site) = site {
			let site = self
				.sites
				.get(&site)
				.ok_or(DbError::InvalidSite("No site found."))?;
			let site = site.read().unwrap();
			let user = site.users.get(user).ok_or(DbError::AuthError)?;
			user.verify_login(pass)?;
			Ok((user.clone(), Some(site.clone()), false, false, site.max_age))
		} else {
			let admin = self.admins.get(user).ok_or(DbError::AuthError)?;
			let admin = admin.read().unwrap();
			let user = &admin.user;
			user.verify_login(pass)?;
			Ok((user.clone(), None, true, admin._super, 60 * 60 * 24))
		}
	}
	/// Reset a user password
	/// Admins should call with no old_pass to skip password check.
	///
	/// **A new password is a revocation.** Whoever is holding a token minted
	/// against the old one has to stop reading, or the reset a family performs
	/// *because* a phone went missing leaves the thief connected until TTL.
	pub fn reset(
		&mut self,
		user: &str,
		pass: &str,
		old_pass: Option<&str>,
		site: Option<SiteId>,
	) -> Result<(), DbError> {
		if let Some(site) = site {
			let mut site = self
				.sites
				.get(&site)
				.ok_or(DbError::NotFound)?
				.write()
				.unwrap();
			let target = site.users.get_mut(user).ok_or(DbError::AuthError)?;
			target.reset_pass(old_pass, pass)?;
			target.revoke(get_secs());
		} else {
			let admin = self.admins.get(user).ok_or(DbError::AuthError)?;
			let mut admin = admin.write().unwrap();
			admin.user.reset_pass(old_pass, pass)?;
			admin.user.revoke(get_secs());
		}
		self.revoked(user);
		Ok(())
	}
	/// Records a token we just handed out, so auth's admin can list and
	/// revoke it. Best-effort: a login is not worth failing over a name
	/// that vanished between the check and here.
	///
	/// Takes `&self` — the user lives behind its own lock, so this doesn't
	/// need the DB's write lock and logins stay concurrent.
	pub fn record_session(
		&self,
		user: &str,
		site: Option<SiteId>,
		at: u64,
		exp: u64,
		ip: &str,
	) {
		if let Some(site) = site.and_then(|s| self.sites.get(&s)) {
			if let Some(user) = site.write().unwrap().users.get_mut(user) {
				user.session_new(at, exp, ip);
			}
		} else if let Some(admin) = self.admins.get(user) {
			admin.write().unwrap().user.session_new(at, exp, ip);
		}
	}

	/// Refuses every token already handed out to `user`.
	///
	/// `site` picks the member — owned by `admin`, as `mod_user` requires;
	/// `None` means the admin of that name, which only a super may do.
	pub fn revoke(
		&self,
		admin: &str,
		user: &str,
		site: Option<SiteId>,
	) -> Result<(), DbError> {
		let now = get_secs();
		if let Some(site_id) = site {
			let admin = self.admins.get(admin).ok_or(DbError::AuthError)?;
			let admin = admin.read().unwrap();
			let site = Self::find_admin_site(&admin, site_id).ok_or(DbError::NotFound)?;
			let mut site = site.write().unwrap();
			site
				.users
				.get_mut(user)
				.ok_or(DbError::NotFound)?
				.revoke(now);
		} else {
			self.assert_super(admin)?;
			let target = self.admins.get(user).ok_or(DbError::NotFound)?;
			target.write().unwrap().user.revoke(now);
		}
		self.revoked(user);
		Ok(())
	}

	/// **Your own outstanding tokens.**
	///
	/// Self-scoped, and it takes no admin for that reason: the token doing the
	/// asking is the only thing that decides whose sessions these are. The
	/// admin-facing twin is [`UserView::sessions`](crate::user::UserView),
	/// which is the same list read off somebody else's record.
	pub fn user_sessions(
		&self,
		user: &str,
		site: Option<SiteId>,
	) -> Result<SessionsView, DbError> {
		let now = get_secs();
		let read = |u: &User| SessionsView {
			sessions: u.sessions_live(now),
			revoked_at: u.revoked_at,
		};
		if let Some(site) = site.and_then(|s| self.sites.get(&s)) {
			let site = site.read().unwrap();
			return Ok(read(site.users.get(user).ok_or(DbError::NotFound)?));
		}
		let admin = self.admins.get(user).ok_or(DbError::NotFound)?;
		let admin = admin.read().unwrap();
		Ok(read(&admin.user))
	}

	/// **Sign out everywhere** — a member revoking themselves.
	///
	/// [`Self::revoke`] with nobody to authorise it, because there is nobody
	/// to authorise: refusing your own tokens is the one revocation that needs
	/// no permission. Same watermark, same published file, same dropped
	/// sockets — including the one the browser asking this is holding, which
	/// is what "everywhere" has to mean or it means nothing.
	pub fn revoke_self(&self, user: &str, site: Option<SiteId>) -> Result<(), DbError> {
		let now = get_secs();
		if let Some(site) = site.and_then(|s| self.sites.get(&s)) {
			site
				.write()
				.unwrap()
				.users
				.get_mut(user)
				.ok_or(DbError::NotFound)?
				.revoke(now);
		} else {
			self
				.admins
				.get(user)
				.ok_or(DbError::NotFound)?
				.write()
				.unwrap()
				.user
				.revoke(now);
		}
		self.revoked(user);
		Ok(())
	}

	/// Records the device `user` just enrolled and publishes the registry.
	///
	/// Takes `&self` for the same reason [`Self::record_session`] does: the
	/// user lives behind its own lock, so a login doesn't need the DB's.
	///
	/// A key that isn't one is refused rather than stored — a registry row
	/// nothing can ever verify against is a row that only confuses the
	/// screen showing it.
	pub fn enroll_device(
		&self,
		user: &str,
		site: Option<SiteId>,
		key: &str,
	) -> Result<bool, DbError> {
		if !crate::device::is_key(key) {
			return Err(DbError::InvalidUsername("That isn't a device key."));
		}
		let now = get_secs();
		let fresh = if let Some(site) = site.and_then(|s| self.sites.get(&s)) {
			let mut site = site.write().unwrap();
			let user = site.users.get_mut(user).ok_or(DbError::NotFound)?;
			user.device_new(key, now)
		} else {
			let admin = self.admins.get(user).ok_or(DbError::NotFound)?;
			let mut admin = admin.write().unwrap();
			admin.user.device_new(key, now)
		};
		crate::device::publish(self.devices());
		Ok(fresh)
	}

	/// Every enrolled device in the DB, keyed by its public half.
	///
	/// The projection [`crate::device`] serves to every other slepau. A key
	/// enrolled under two names is a contradiction the *table* can't hold,
	/// so it resolves the way a signature would want: last writer wins and
	/// the collision is logged. In practice it cannot happen — a device
	/// mints its key once and only ever enrols as itself.
	pub fn devices(&self) -> BTreeMap<String, String> {
		let mut out: BTreeMap<String, String> = Default::default();
		let mut add = |user: &User| {
			for device in &user.devices {
				if let Some(other) = out.insert(device.key.clone(), user.user.clone()) {
					if other != user.user {
						log::warn!(
							"Device {} is enrolled to both '{other}' and '{}'; the latter \
							 wins.",
							device.id(),
							user.user
						);
					}
				}
			}
		};
		for admin in self.admins.values() {
			add(&admin.read().unwrap().user);
		}
		for site in self.sites.values() {
			for user in site.read().unwrap().users.values() {
				add(user);
			}
		}
		out
	}

	/// Publishes the watermark and drops the sockets `user` is holding.
	///
	/// The two halves of one event, so no caller gets to do half of it. The
	/// file is what every slepau's [`authenticate`](crate::validate::
	/// authenticate) reads at the *next* request; the close is what reaches
	/// the stream a device is holding open right now.
	pub(crate) fn revoked(&self, user: &str) {
		crate::revoke::publish(self.revocations());
		// A revocation clears the member's devices too, so the registry every
		// other slepau reads has to hear about it in the same breath.
		crate::device::publish(self.devices());
		common::node::close_sessions([user.to_owned()].into());
	}

	/// Every non-zero watermark in the DB, keyed by username.
	///
	/// A name that is both an admin and a member of some site collapses to
	/// the strictest of the two, because a token only carries the name.
	pub fn revocations(&self) -> BTreeMap<String, u64> {
		let mut out: BTreeMap<String, u64> = Default::default();
		let mut add = |user: &User| {
			if user.revoked_at > 0 {
				let v = out.entry(user.user.to_owned()).or_default();
				*v = (*v).max(user.revoked_at);
			}
		};
		for admin in self.admins.values() {
			add(&admin.read().unwrap().user);
		}
		for site in self.sites.values() {
			for user in site.read().unwrap().users.values() {
				add(user);
			}
		}
		out
	}

	/// **Which node's prefix do this member's fresh ids carry?**
	///
	/// The DB-side twin of [`crate::UserClaims::home_node`], which is the
	/// same answer read off a token. Site claim first, the member's own on
	/// top — the exact layering [`crate::ends`]'s `mint` does, so what this
	/// says and what a token carries can never disagree.
	///
	/// `None` is the honest answer for a federation of one, and every caller
	/// has to treat it as "local": home names where IDs are *validated at
	/// replay*, not where they are made, so a member with no home mints
	/// exactly as they did in chapter 2.
	pub fn user_home(&self, user: &str, site: Option<SiteId>) -> Option<String> {
		let mut home = None;
		let mut layer = |claims: &BTreeMap<String, Value>| {
			if let Some(v) = claims.get(crate::CLAIM_HOME).and_then(crate::home_parse) {
				home = Some(v);
			}
		};
		if let Some(site) = site.and_then(|s| self.sites.get(&s)) {
			let site = site.read().unwrap();
			layer(&site.claims);
			if let Some(user) = site.users.get(user) {
				layer(&user.claims);
			}
		} else if let Some(admin) = self.admins.get(user) {
			layer(&admin.read().unwrap().user.claims);
		}
		home
	}

	/// Try finding user photo in users from provided site
	/// if none are found, search admin users instead
	pub fn user_photo(&self, user: &str, site: Option<SiteId>) -> Result<String, DbError> {
		site
			.and_then(|s| self.sites.get(&s))
			.and_then(|s| s.read().unwrap().users.get(user).map(|u| u.claims.clone()))
			.or_else(|| {
				self
					.admins
					.get(user)
					.map(|a| a.read().unwrap().user.claims.clone())
			})
			.and_then(|c| Some(c.get("photo")?.as_str()?.to_string()))
			.ok_or(DbError::NotFound)
	}
}

#[cfg(test)]
mod tests;
