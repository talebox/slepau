use common::utils::{DbError, get_secs};

use super::{
	DBAuth,
	spine::{Op, Rows},
};
use crate::user::Role;

impl DBAuth {
	/// **Deletion is a revocation plus a tombstone** (docs/auth_roles.md,
	/// Decision 5).
	///
	/// Revoke first — watermark published, sockets closed, devices cleared —
	/// then remove, then remember the name in `departed` so the watermark
	/// outlives the record. Removing a record used to *remove* its
	/// watermark, which let a republish reactivate revoked, unexpired
	/// tokens.
	///
	/// An admin deletes members; deleting an admin or a super takes a super;
	/// and nobody deletes the last active super — that invariant is also
	/// what keeps the `/register` bootstrap arm disarmed forever.
	pub fn del_user(&mut self, actor: &str, user: &str) -> Result<(), DbError> {
		let now = get_secs();
		{
			let target = self.users.get(user).ok_or(DbError::NotFound)?;
			let target_read = target.read().unwrap();
			self.assert_may_manage(actor, target_read.role)?;
			if target_read.role == Role::Super
				&& target_read.active
				&& !self.another_active_super(user)
			{
				return Err(
					"The house keeps at least one active super. Make somebody else super \
					 first."
						.into(),
				);
			}
			drop(target_read);
			target.write().unwrap().revoke(now);
		}
		self.users.remove(user);
		// The tombstone is permanent — a reuse *window* was explicitly
		// rejected (time doesn't make inheriting a name safer). Only its
		// watermark lapses, inside `revocations()`.
		self.departed.insert(user.into(), now);
		self.commit(
			Rows {
				users_del: vec![user.into()],
				departed_put: vec![(user.into(), now)],
				..Default::default()
			},
			vec![Op::UserDel {
				user: user.into(),
				at: now,
			}],
			actor,
		);
		self.revoked(user);
		Ok(())
	}
}
