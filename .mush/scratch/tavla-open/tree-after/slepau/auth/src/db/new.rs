use std::{
	collections::BTreeSet,
	sync::{Arc, RwLock},
};

use common::utils::{DbError, LockRecover};
use serde_json::json;

use super::{
	DBAuth,
	spine::{Op, Rows},
};
use crate::user::{Role, User};

impl DBAuth {
	/// Is `user` a name nobody holds — living or departed?
	///
	/// The departed half is Decision 5 (docs/auth_roles.md): data is keyed
	/// by name everywhere, so a reused name inherits the old holder's
	/// chunks, media and vreji lines. A super who means exactly that
	/// reclaims the name first ([`DBAuth::reclaim_name`]).
	pub(crate) fn assert_name_free(&self, user: &str) -> Result<(), DbError> {
		if self.users.contains_key(user) {
			return Err(DbError::UserTaken);
		}
		if self.departed.contains_key(user) {
			return Err(DbError::Custom(format!(
				"'{user}' belonged to somebody who left, and their things still carry \
				 the name. A super can hand the name over if that's really what you \
				 want \u{2014} the new {user} inherits the old one's tale."
			)));
		}
		Ok(())
	}

	pub fn new_user(&mut self, user: &str, pass: &str, role: Role) -> Result<(), DbError> {
		let post = self.insert_user(user, pass, role)?;
		self.commit(
			Rows::user(post.clone()),
			vec![Op::UserNew { user: post.into() }],
			"",
		);
		Ok(())
	}

	/// [`DBAuth::new_user`] without the spine commit — for the callers
	/// that finish the record first (a service's caps, an invite's claims)
	/// and commit the whole act as one entry.
	pub(crate) fn insert_user(
		&mut self,
		user: &str,
		pass: &str,
		role: Role,
	) -> Result<User, DbError> {
		self.assert_name_free(user)?;
		let mut instance = User::new(user, pass)?;
		instance.role = role;
		self
			.users
			.insert(user.into(), Arc::new(RwLock::new(instance.clone())));
		Ok(instance)
	}

	/// A service account: a user with caps and nothing interactive about it.
	///
	/// Created in one step so it never exists without its grants — a
	/// capless service account would silently be a member.
	pub fn new_service(
		&mut self,
		admin: &str,
		user: &str,
		pass: &str,
		caps: BTreeSet<String>,
	) -> Result<(), DbError> {
		self.assert_admin(admin)?;
		self.insert_user(user, pass, Role::Member)?;
		let post = {
			let held = self.users.get(user).ok_or(DbError::NotFound)?;
			let mut guard = held.wlock();
			guard.claims.insert("caps".into(), json!(caps));
			guard.clone()
		};
		self.commit(
			Rows::user(post.clone()),
			vec![Op::UserNew { user: post.into() }],
			admin,
		);
		Ok(())
	}

	/// **Hands a departed name over**, by creating its next holder. Super
	/// only, and deliberate: the new `user` inherits everything keyed by the
	/// name — chunks, media, vreji lines.
	///
	/// One act, not two, so the tombstone's watermark can't get lost between
	/// them: the fresh record starts with the departed's `revoked_at`, which
	/// keeps their unexpired tokens refused while the new holder's own —
	/// minted later, so past the watermark — verify fine.
	pub fn reclaim_name(
		&mut self,
		_super: &str,
		user: &str,
		pass: &str,
	) -> Result<(), DbError> {
		self.assert_super(_super)?;
		let at = *self.departed.get(user).ok_or(DbError::NotFound)?;
		if self.users.contains_key(user) {
			return Err(DbError::UserTaken);
		}
		let mut instance = User::new(user, pass)?;
		instance.revoked_at = at;
		self
			.users
			.insert(user.into(), Arc::new(RwLock::new(instance.clone())));
		self.departed.remove(user);
		self.commit(
			Rows {
				users_put: vec![instance.clone()],
				departed_del: vec![user.into()],
				..Default::default()
			},
			vec![Op::NameReclaim {
				user: instance.into(),
			}],
			_super,
		);
		Ok(())
	}
}
