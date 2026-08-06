use std::{
	collections::BTreeSet,
	sync::{Arc, RwLock},
};

use common::utils::DbError;
use serde_json::json;

use super::{
	site::{Admin, Site, SiteId},
	DBAuth,
};
use crate::user::User;

impl DBAuth {
	pub fn new_site(&mut self, admin: &str) -> Result<SiteId, DbError> {
		let site = Site::default();
		let id = site.id;
		let site = Arc::new(RwLock::new(site));
		let admin = self.admins.get(admin).ok_or(DbError::NotFound)?;
		let mut admin = admin.write().unwrap();
		// // Remove dangling/this site
		// admin.sites.retain(|v| v.upgrade().and_then(|v| Some(v.read().unwrap().id != id)).unwrap_or(false));
		admin.sites.push(Arc::downgrade(&site));
		self.sites.insert(id, site);
		Ok(id)
	}
	pub fn new_admin(&mut self, user: &str, pass: &str) -> Result<(), DbError> {
		if self.admins.contains_key(user) {
			return Err(DbError::UserTaken);
		}
		let admin = Admin {
			user: User::new(user, pass)?,
			sites: Default::default(),
			_super: self.admins.is_empty(),
		};
		self
			.admins
			.insert(user.into(), Arc::new(RwLock::new(admin)));
		Ok(())
	}
	pub fn new_user(
		&mut self,
		user: &str,
		pass: &str,
		site: SiteId,
	) -> Result<(), DbError> {
		let site = self.sites.get(&site).ok_or(DbError::NotFound)?;
		if site.read().unwrap().users.contains_key(user) {
			return Err(DbError::UserTaken);
		}
		let user_instance = User::new(user, pass)?;
		site
			.write()
			.unwrap()
			.users
			.insert(user.into(), user_instance);
		Ok(())
	}
	/// A service account: a user with caps and nothing interactive about it.
	///
	/// Created in one step so it never exists without its grants — a
	/// capless service account would silently be a member.
	pub fn new_service(
		&mut self,
		admin: &str,
		site_id: SiteId,
		user: &str,
		pass: &str,
		caps: BTreeSet<String>,
	) -> Result<(), DbError> {
		{
			let admin = self.admins.get(admin).ok_or(DbError::AuthError)?;
			let admin = admin.read().unwrap();
			self.assert_site_access(&admin, site_id)?;
		}
		self.new_user(user, pass, site_id)?;

		let site = self.sites.get(&site_id).ok_or(DbError::NotFound)?;
		let mut site = site.write().unwrap();
		site
			.users
			.get_mut(user)
			.ok_or(DbError::NotFound)?
			.claims
			.insert("caps".into(), json!(caps));
		Ok(())
	}
}
