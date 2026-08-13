use std::{collections::BTreeMap, sync::Arc};

use common::{
	proquint::Proquint,
	utils::{get_secs, DbError},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{
	site::{AdminSet, SiteId, SiteSet},
	DBAuth,
};
use crate::user::UserSet;

impl DBAuth {
	pub fn mod_site(
		&mut self,
		admin: &str,
		site_id: SiteId,
		v: SiteSet,
	) -> Result<(), DbError> {
		// Figure out if site belongs to user in question, or we're super admins
		let admin = self.admins.get(admin).ok_or(DbError::AuthError)?;
		{
			let admin = admin.read().unwrap();
			self.assert_site_access(&admin, site_id)?;
		}

		let site = self.sites.get(&site_id).ok_or(DbError::NotFound)?;
		let site_weak = Arc::downgrade(site);
		// Remove all hosts that point to the site
		self.hosts.retain(|_, s| !s.ptr_eq(&site_weak));
		// Add new hosts
		self
			.hosts
			.extend(v.hosts.into_iter().map(|h| (h, site_weak.to_owned())));

		// Parse claims
		let claims = parse_claims(v.claims)?;

		// Modify site
		{
			let mut site = site.write().unwrap();
			site.max_age = v.max_age;
			site.name = v.name;
			site.claims = claims;
		}
		Ok(())
	}
	pub fn mod_admin(
		&mut self,
		super_admin: &str,
		admin: &str,
		v: AdminSet,
	) -> Result<(), DbError> {
		// Figure out if it's a super admin
		self.assert_super(super_admin)?;
		// An admin's claims aren't run through `parse_claims` (they arrive as
		// JSON values already), but they are still claims and still mint
		// tokens, so they meet the same refusals.
		check_claims(&v.claims)?;

		// Find admin
		let admin = self.admins.get(admin).ok_or(DbError::AuthError)?;

		let sites = v
			.sites
			.into_iter()
			.map(|site_id| self.sites.get(&site_id).map(Arc::downgrade))
			.collect::<Vec<_>>();
		// If you couldn't find a site, return an error
		if sites.iter().any(|v| v.is_none()) {
			return Err(DbError::InvalidSite(
				"Site not found. Make sure the site id's are correct.",
			));
		}

		// Last minute checks
		{
			let admin = admin.read().unwrap();
			let changing_themselves = super_admin == admin.user.user;
			let turning_off_super = admin._super && !v._super;
			let making_inactive = admin.user.active && !v.active;
			if changing_themselves {
				if turning_off_super {
					return Err("You can't get rid of your powers.".into());
				}
				if making_inactive {
					return Err("Your power is too strong to be disabled.".into());
				}
			}
		}

		// Modify admin
		{
			let mut admin = admin.write().unwrap();

			admin.user.active = v.active;
			admin.user.claims = v.claims.clone();
			admin.sites = sites
				.into_iter()
				.map(|v| v.expect("Site should be good, we checked ^"))
				.collect();
			admin._super = v._super;
		}

		Ok(())
	}
	pub fn mod_user(
		&mut self,
		admin: &str,
		site_id: SiteId,
		user: &str,
		v: UserSet,
	) -> Result<(), DbError> {
		// Find admin
		let admin = self.admins.get(admin).ok_or(DbError::AuthError)?;
		let admin = admin.read().unwrap();
		// Find site
		let site = Self::find_admin_site(&admin, site_id).ok_or(DbError::NotFound)?;

		// Modify user
		let mut revoked = false;
		{
			let mut site = site.write().unwrap();
			let target = site.users.get_mut(user).ok_or(DbError::NotFound)?;
			if let Some(active) = v.active {
				target.active = active;
			}
			if let Some(claims) = v.claims {
				target.claims = parse_claims(claims)?;
			}
			if let Some(pass) = v.pass {
				target.reset_pass(None, &pass)?;
				// The help desk's password reset is a revocation: the sessions
				// the old password opened stop, here and on the wire.
				target.revoke(get_secs());
				revoked = true;
			}
		}
		// Outside every guard above: `revocations()` reads each site, and the
		// admin whose lock got us here is one of the readers.
		drop(admin);
		if revoked {
			self.revoked(user);
		}

		Ok(())
	}
	/// Allows a user to modify certain fields of themselves
	pub fn mod_user_self(
		&mut self,
		site_id: Option<SiteId>,
		user: &str,
		v: Value,
	) -> Result<(), DbError> {
		let claims: ClaimPatch = serde_json::from_value(v).map_err(|_| DbError::AuthError)?;

		if let Some(site_id) = site_id {
			let site = self.sites.get(&site_id).ok_or(DbError::AuthError)?;
			let mut site = site.write().unwrap();
			let user = site.users.get_mut(user).ok_or(DbError::AuthError)?;
			user
				.claims
				.extend(json!(claims).as_object().unwrap().clone());
		} else {
			let admin = self.admins.get_mut(user).ok_or(DbError::AuthError)?;
			let user = &mut admin.write().unwrap().user;
			user
				.claims
				.extend(json!(claims).as_object().unwrap().clone());
		}

		Ok(())
	}
}

#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
pub struct ClaimPatch {
	#[serde(skip_serializing_if = "Option::is_none")]
	photo: Option<Proquint<u64>>,
	/// A free-form birthdate string the clock parses with chrono-node. Rides
	/// the token so it follows the member across devices.
	#[serde(skip_serializing_if = "Option::is_none")]
	birthday: Option<String>,
}

/// Try parsing string claims as JSON values, keep them as-is otherwise,
/// then refuse the ones a login couldn't act on.
pub(crate) fn parse_claims(
	claims: BTreeMap<String, Value>,
) -> Result<BTreeMap<String, Value>, DbError> {
	let claims: BTreeMap<String, Value> = claims
		.into_iter()
		.map(|(k, v)| {
			(
				k,
				if let Value::String(s) = &v {
					serde_json::from_str(s).unwrap_or(v)
				} else {
					v
				},
			)
		})
		.collect();
	check_claims(&claims)?;
	Ok(claims)
}

/// The few claims auth knows the shape of. Everything else stays opaque —
/// `claims` is an open map and the point of an open map is that services
/// add meanings without auth learning them.
///
/// `home` is checked *here*, at the write, and not at login: a value that
/// isn't a node name is silently dropped on the way into a token
/// ([`crate::home_parse`]), so an admin who fat-fingers it would otherwise
/// see a saved claim, a green tick, and a member who mints nothing routable
/// — with the refusal arriving days later at somebody else's front door.
pub(crate) fn check_claims(claims: &BTreeMap<String, Value>) -> Result<(), DbError> {
	if let Some(v) = claims.get(crate::CLAIM_HOME) {
		let name = v.as_str().unwrap_or_default();
		if !crate::is_node_name(name) {
			return Err(DbError::Custom(format!(
				"'home' is a node name \u{2014} one proquint like 'lusab', which becomes \
				 the first quint of every id this member mints. '{name}' isn't one."
			)));
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	#[test]
	fn claims_strings_parsed_as_json() {
		let claims = parse_claims(
			[
				("num".into(), json!("123")),
				("str".into(), json!("hi")),
				("raw".into(), json!(5)),
			]
			.into_iter()
			.collect(),
		)
		.unwrap();
		// JSON-looking strings are parsed
		assert_eq!(claims.get("num"), Some(&json!(123)));
		// Plain strings are kept as-is
		assert_eq!(claims.get("str"), Some(&json!("hi")));
		// Non-strings are kept as-is
		assert_eq!(claims.get("raw"), Some(&json!(5)));
	}
}
