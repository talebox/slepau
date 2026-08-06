use std::collections::{BTreeMap, HashMap};

use common::utils::{get_secs, hostname_normalize, DbError, LockedAtomic, LockedWeak};

use self::{
	invite::{Invite, InviteId},
	site::{Admin, Site, SiteId},
};
use crate::user::User;
pub mod data;
pub mod invite;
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
	/// Invite Id -> outstanding single-use enrollment link
	pub invites: HashMap<InviteId, Invite>,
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
			let user = site.users.get_mut(user).ok_or(DbError::AuthError)?;
			user.reset_pass(old_pass, pass)
		} else {
			let admin = self.admins.get(user).ok_or(DbError::AuthError)?;
			admin.write().unwrap().user.reset_pass(old_pass, pass)
		}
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
		crate::revoke::publish(self.revocations());
		Ok(())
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
