use std::{
	collections::{BTreeMap, HashMap},
	sync::Arc,
};

use common::{
	push::Registration,
	utils::{DbError, LockRecover, LockedAtomic, get_secs},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use self::{
	invite::{Invite, InviteId},
	node::Join,
	spine::{Op, Rows},
};
use crate::user::{Push, Role, SessionsView, User};
pub mod data;
pub mod invite;
pub mod node;
pub mod spine;
pub mod stats;
pub mod union;

pub mod delete;
pub mod get;
pub mod modify;
pub mod new;

/// How long a login token lives when nobody has said otherwise (1 day).
pub const MAX_AGE_DEFAULT: usize = 60 * 60 * 24;

pub struct DBAuth {
	/// UserName -> the person. **One map**: a role is a field, not a second
	/// record (docs/auth_roles.md, Decision 2).
	pub users: BTreeMap<String, LockedAtomic<User>>,
	/// How long a login token lives, in seconds — the box's `signin.lasts`
	/// knob, read into this field by [`Self::read_settings`].
	pub max_age: usize,
	/// Box-wide default claims, layered under each user's own at login —
	/// the household's `everyone` knob, read like `max_age`.
	pub claims: BTreeMap<String, Value>,
	/// Invite Id -> outstanding single-use enrollment link. Members *and*
	/// nodes: one record, one secret mechanism, one burn (see
	/// [`invite::InviteKind`]).
	pub invites: HashMap<InviteId, Invite>,
	/// Invite Id -> a box that redeemed its secret and is waiting for a
	/// human holding root to sign it into the record.
	///
	/// Ordered, unlike the invites: this is a list a person approves from,
	/// and a list that reshuffles between two page loads is a list somebody
	/// eventually clicks the wrong row in.
	pub joins: BTreeMap<InviteId, Join>,
	/// Deleted names -> deleted-at second (docs/auth_roles.md, Decision 5).
	///
	/// Merged into [`Self::revocations`], so deleting an account never
	/// *removes* a watermark — that was the reactivation hole. Pruned after
	/// [`crate::TOKEN_MAX_AGE_CAP`], and a departed name is not reusable
	/// unless a super explicitly reclaims it: data is keyed by name
	/// everywhere, so name reuse is identity reuse.
	pub departed: BTreeMap<String, u64>,
	/// The spine (docs/persistence.md): redb as the truth on disk. Every
	/// mutation commits its rows and its audit op here, durably. `None`
	/// is a DB that lives in memory only — the unit tests' default, and the
	/// CLI's when the spine is not the truth yet.
	pub(crate) spine: Option<Arc<spine::Spine>>,
}

impl Default for DBAuth {
	fn default() -> Self {
		Self {
			users: Default::default(),
			max_age: MAX_AGE_DEFAULT,
			claims: Default::default(),
			invites: Default::default(),
			joins: Default::default(),
			departed: Default::default(),
			spine: None,
		}
	}
}

/// The box settings, for the keeper's screen — the two knobs auth owns,
/// read off `knobs.json` into the fields the mint path uses
/// ([`DBAuth::read_settings`]).
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Settings {
	/// Seconds; `0` is the default — the binary's, not a frozen number.
	pub max_age: usize,
	pub claims: BTreeMap<String, Value>,
}

/// One row of [`DBAuth::wake`] — a device registered to be woken, as the
/// family page reads it.
///
/// No `endpoint` field **by construction**: the capability URL is auth's to
/// dial and the box's home to keep, and a type that cannot hold it is a
/// door that cannot leak it (`docs/notifications.md`).
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct WakeRow {
	pub user: String,
	pub role: String,
	/// `unifiedpush` today; carried as the device said it, never guessed.
	pub kind: String,
	/// The device's short name (`Device::id`), the same a family screen
	/// shows — never its key or its address.
	pub device: String,
	/// Second it first enrolled.
	pub at: u64,
	/// Second it was last heard from — a device re-enrols at every login.
	pub seen: u64,
}

impl DBAuth {
	/// The spine, once [`spine::boot`] attached it — what the seal lane
	/// rides.
	pub fn spine(&self) -> Option<Arc<spine::Spine>> { self.spine.clone() }

	/// Make sure the given user is an active super.
	pub(crate) fn assert_super(&self, user: &str) -> Result<(), DbError> {
		self
			.users
			.get(user)
			.filter(|u| {
				let u = u.rlock();
				u.active && u.role.is_super()
			})
			.map(|_| ())
			.ok_or(DbError::AuthError)
	}

	/// Make sure the given user is an active admin (or super).
	pub(crate) fn assert_admin(&self, user: &str) -> Result<(), DbError> {
		self
			.users
			.get(user)
			.filter(|u| {
				let u = u.rlock();
				u.active && u.role.is_admin()
			})
			.map(|_| ())
			.ok_or(DbError::AuthError)
	}

	/// May `actor` lay hands on a record of `target` standing? Admins manage
	/// members; touching an admin or a super takes a super.
	pub(crate) fn assert_may_manage(
		&self,
		actor: &str,
		target: Role,
	) -> Result<(), DbError> {
		self.assert_admin(actor)?;
		if target > Role::Member {
			self.assert_super(actor)?;
		}
		Ok(())
	}

	/// Is there an active super **other than** `than`? The last-super
	/// invariant asks this before any delete, demotion or deactivation:
	/// no operation may leave the box without one (docs/auth_roles.md,
	/// Decision 4).
	pub(crate) fn another_active_super(&self, than: &str) -> bool {
		self.users.iter().any(|(name, u)| {
			name != than && {
				let u = u.rlock();
				u.active && u.role.is_super()
			}
		})
	}

	/// Does anybody hold the house's keys? The `/register` bootstrap arm and
	/// the first-boot gate both hinge on this: an empty map is an unclaimed
	/// box, and *only* an unclaimed box, because the last super can never be
	/// deleted.
	pub fn has_super(&self) -> bool {
		self.users.values().any(|u| {
			let u = u.rlock();
			u.active && u.role.is_super()
		})
	}

	pub fn login(&self, user: &str, pass: &str) -> Result<(User, usize), DbError> {
		let user = self.users.get(user).ok_or(DbError::AuthError)?;
		let user = user.rlock();
		user.verify_login(pass)?;
		Ok((user.clone(), self.max_age))
	}

	/// Reset a user password. `old_pass` is `None` only off HTTP — the
	/// `reset_pass` bin (possession of the machine is the credential) and a
	/// redeemed reset invite; the `/reset` endpoint always sends it.
	///
	/// **A new password is a revocation.** Whoever is holding a token minted
	/// against the old one has to stop reading, or the reset a family performs
	/// *because* a phone went missing leaves the thief connected until TTL.
	pub fn reset(
		&mut self,
		user: &str,
		pass: &str,
		old_pass: Option<&str>,
	) -> Result<(), DbError> {
		{
			let target = self.users.get(user).ok_or(DbError::AuthError)?;
			let mut target = target.wlock();
			target.reset_pass(old_pass, pass)?;
			target.revoke(get_secs());
			let post = target.clone();
			self.commit(
				Rows::user(post.clone()),
				vec![Op::PassReset { user: post.into() }],
				user,
			);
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
	pub fn record_session(&self, user: &str, at: u64, exp: u64, ip: &str, device: &str) {
		if let Some(held) = self.users.get(user) {
			// The commit rides inside the record's own write guard, so two
			// concurrent logins can't land their rows out of order — and the
			// login that just got its cookie is on disk before the ack.
			let mut guard = held.wlock();
			guard.session_new(at, exp, ip, device);
			let post = guard.clone();
			self.commit(
				Rows::user(post.clone()),
				vec![Op::SessionNew { user: post.into() }],
				user,
			);
		}
	}

	/// Refuses every token already handed out to `user`.
	///
	/// An admin revokes a member; revoking an admin or a super takes a super.
	pub fn revoke(&self, admin: &str, user: &str) -> Result<(), DbError> {
		let target = self.users.get(user).ok_or(DbError::NotFound)?;
		self.assert_may_manage(admin, target.rlock().role)?;
		{
			let mut guard = target.wlock();
			guard.revoke(get_secs());
			let post = guard.clone();
			self.commit(
				Rows::user(post.clone()),
				vec![Op::Revoke { user: post.into() }],
				admin,
			);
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
	pub fn user_sessions(&self, user: &str) -> Result<SessionsView, DbError> {
		let now = get_secs();
		let user = self.users.get(user).ok_or(DbError::NotFound)?;
		let user = user.rlock();
		Ok(SessionsView {
			sessions: user.sessions_live(now),
			revoked_at: user.revoked_at,
		})
	}

	/// **Sign out everywhere** — a member revoking themselves.
	///
	/// [`Self::revoke`] with nobody to authorise it, because there is nobody
	/// to authorise: refusing your own tokens is the one revocation that needs
	/// no permission. Same watermark, same published file, same dropped
	/// sockets — including the one the browser asking this is holding, which
	/// is what "everywhere" has to mean or it means nothing.
	pub fn revoke_self(&self, user: &str) -> Result<(), DbError> {
		{
			let held = self.users.get(user).ok_or(DbError::NotFound)?;
			let mut guard = held.wlock();
			guard.revoke(get_secs());
			let post = guard.clone();
			self.commit(
				Rows::user(post.clone()),
				vec![Op::Revoke { user: post.into() }],
				user,
			);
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
		key: &str,
		push: Option<Push>,
	) -> Result<bool, DbError> {
		if !crate::device::is_key(key) {
			return Err(DbError::InvalidUsername("That isn't a device key."));
		}
		let fresh = {
			let held = self.users.get(user).ok_or(DbError::NotFound)?;
			let mut guard = held.wlock();
			let fresh = guard.device_new(key, push, get_secs());
			let post = guard.clone();
			// A heartbeat writes too: `seen` moved, and the fold has to see it
			self.commit(
				Rows::user(post.clone()),
				vec![Op::DeviceEnroll { user: post.into() }],
				user,
			);
			fresh
		};
		crate::device::publish(self.devices());
		// Both projections or neither: an endpoint that outlived the key it
		// rode in on would ring a phone this box no longer recognises.
		crate::push::publish(self.registrations());
		Ok(fresh)
	}

	/// **Forget one screen** — remove its key from the member it is enrolled
	/// to, and republish both projections (the registry every slepau reads,
	/// and the wake list, which is a view of the same keys).
	///
	/// The caller may forget a device of their own; forgetting somebody
	/// else's is an admin act, and taking an admin's or a super's is a
	/// super's (the roster's ordinary rule). The key is looked up in the
	/// same table the endpoint showed the picker, so "no such device" is one
	/// sentence and not a second lookup.
	///
	/// **The token needs no rewrite.** A paired screen's session names this
	/// key (`crate::ends::mint_for`), and `crate::session::resolve` refuses a
	/// token whose device is no longer enrolled — so this row is an immediate
	/// revocation for that one screen, and nothing else.
	pub fn forget_device(&self, actor: &str, key: &str) -> Result<String, DbError> {
		let owner = self.devices().get(key).cloned().ok_or_else(|| {
			DbError::Refused(
				"That device isn't enrolled here — it may already be forgotten.".into(),
			)
		})?;
		let target = self.users.get(&owner).ok_or(DbError::NotFound)?;
		if actor != owner {
			self.assert_may_manage(actor, target.rlock().role)?;
		}
		{
			let mut guard = target.wlock();
			if !guard.device_forget(key) {
				return Err(DbError::Refused(
					"That device isn't enrolled here — it may already be forgotten.".into(),
				));
			}
			let post = guard.clone();
			self.commit(
				Rows::user(post.clone()),
				vec![Op::DeviceForget { user: post.into() }],
				actor,
			);
		}
		crate::device::publish(self.devices());
		crate::push::publish(self.registrations());
		Ok(owner)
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
		for user in self.users.values() {
			let user = user.rlock();
			for device in &user.devices {
				if let Some(other) = out.insert(device.key.clone(), user.user.clone())
					&& other != user.user
				{
					log::warn!(
						"Device {} is enrolled to both '{other}' and '{}'; the latter \
							 wins.",
						device.id(),
						user.user
					);
				}
			}
		}
		out
	}

	/// Every device that asked to be woken, with the standing of whoever
	/// holds it — the registry [`common::push`] resolves an audience against.
	///
	/// The word and not a bool: an audience of supers and an audience of
	/// admins are two different rows to pick, and `common` cannot see
	/// [`Role`] — so auth writes the name it serializes under and the
	/// pusher matches on it.
	///
	/// A sibling of [`Self::devices`] and deliberately built the same way:
	/// one walk of the same records, so the two files can never disagree
	/// about which keys exist. No filter for inactive or revoked members,
	/// because there is nothing to filter — a revocation clears the
	/// devices, and deactivating or demoting somebody revokes.
	pub fn registrations(&self) -> Vec<Registration> {
		let mut out = vec![];
		for user in self.users.values() {
			let user = user.rlock();
			for device in &user.devices {
				let Some(push) = &device.push else { continue };
				out.push(Registration {
					user: user.user.clone(),
					role: user.role.name().to_owned(),
					endpoint: push.endpoint.clone(),
					kind: push.kind.clone(),
				});
			}
		}
		out
	}

	/// Every device that asked to be woken, as the keeper's family page shows
	/// it — **without the endpoint**.
	///
	/// The row is deliberately not a [`Registration`]: that one carries the
	/// capability URL the pusher dials, and a screen must never see it
	/// (`docs/notifications.md`). The address is dropped here, at the source,
	/// so there is no field a serializer could leak — the same shape
	/// [`Device::unlisted`](crate::user::Device) takes for a person's own
	/// devices.
	pub fn wake(&self, keeper: &str) -> Result<Vec<WakeRow>, DbError> {
		self.assert_super(keeper)?;
		let mut out = vec![];
		for user in self.users.values() {
			let user = user.rlock();
			for device in &user.devices {
				let Some(push) = &device.push else { continue };
				out.push(WakeRow {
					user: user.user.clone(),
					role: user.role.name().to_owned(),
					kind: push.kind.clone(),
					device: device.id(),
					at: device.at,
					seen: device.seen,
				});
			}
		}
		Ok(out)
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
		// other slepau reads has to hear about it in the same breath — and
		// the endpoints that rode those keys go with them, or a revoked
		// phone keeps being rung.
		crate::device::publish(self.devices());
		crate::push::publish(self.registrations());
		common::node::close_sessions([user.to_owned()].into());
	}

	/// Every non-zero watermark in the DB, keyed by username — the living
	/// and the departed both, so deleting an account never reactivates its
	/// unexpired tokens (docs/auth_roles.md, Decision 5).
	///
	/// A tombstone older than [`crate::TOKEN_MAX_AGE_CAP`] contributes
	/// nothing: its last possible token has expired, and the published file
	/// shouldn't grow a line per person who ever left. The tombstone itself
	/// stays — it also guards the name.
	pub fn revocations(&self) -> BTreeMap<String, u64> {
		let now = get_secs();
		let cap = crate::TOKEN_MAX_AGE_CAP as u64;
		let mut out: BTreeMap<String, u64> = self
			.departed
			.iter()
			.filter(|(_, at)| **at + cap > now)
			.map(|(name, at)| (name.clone(), *at))
			.collect();
		for user in self.users.values() {
			let user = user.rlock();
			if user.revoked_at > 0 {
				let v = out.entry(user.user.to_owned()).or_default();
				*v = (*v).max(user.revoked_at);
			}
		}
		out
	}

	pub fn user_photo(&self, user: &str) -> Result<String, DbError> {
		self
			.users
			.get(user)
			.and_then(|u| Some(u.rlock().claims.get("photo")?.as_str()?.to_string()))
			.ok_or(DbError::NotFound)
	}

	/// The box settings, for the keeper's screen.
	pub fn settings(&self) -> Settings {
		Settings {
			max_age: self.max_age,
			claims: self.claims.clone(),
		}
	}

	/// **Saves one group of the box's settings** — the door's whole write
	/// (docs/auth_super.md, §9).
	///
	/// The values land in `knobs.json`, which every service on this box
	/// reads off the disk; auth is the only writer, and it seals what it
	/// wrote as `knobs` so a restored box comes back with its choices. Two of
	/// the knobs are auth's own — how long a sign-in lasts and what everyone
	/// gets — so this re-reads them into the fields the mint path uses, in
	/// the same breath.
	///
	/// **The keeper's** (Decision 5). Both are box-wide defaults: an admin
	/// who could set `everyone gets media_limit: 0` would be running the box
	/// through the roster's door.
	///
	/// The audit op stays what it always was: a record that a keeper turned
	/// the box's settings, in the log, next to everything else they did.
	pub fn mod_knobs(
		&mut self,
		keeper: &str,
		node: &str,
		set: &crate::knobs::GroupSet,
	) -> Result<(), DbError> {
		self.assert_super(keeper)?;
		// The claims group is the one whose *shape* auth knows, so it is
		// refused at the keyboard rather than at somebody's next login.
		//
		// **What was checked is what is saved.** `parse_claims` both coerces
		// (a `"123"` a form sent becomes `123`) and refuses; validating its
		// output and then storing the caller's own map would let a household
		// default validate green and then be dropped from every member's
		// token at every login, logged and invisible.
		let mut set = crate::knobs::GroupSet {
			group: set.group.clone(),
			values: set.values.clone(),
		};
		if let Some(Value::Object(map)) = set.values.get(crate::knobs::EVERYONE) {
			let parsed = modify::parse_claims(map.clone().into_iter().collect())?;
			set.values.insert(
				crate::knobs::EVERYONE.to_owned(),
				// Nothing left turned is *back to default*, not an empty row: the
				// household page has no × of its own — un-setting the last claim
				// is how a keeper says "nothing", and the row must follow.
				if parsed.is_empty() {
					Value::Null
				} else {
					Value::Object(parsed.into_iter().collect())
				},
			);
		}
		let rows = crate::knobs::save(&set)?;
		self.read_settings();
		crate::knobs::seal(common::init::pool(), node, &rows);
		self.commit(
			Default::default(),
			vec![Op::SettingsSet {
				max_age: self.max_age,
				claims: self.claims.clone(),
			}],
			keeper,
		);
		Ok(())
	}

	/// **Auth's own two knobs, into the fields the mint path reads.**
	///
	/// Kept as fields rather than asked per login because `mint` takes the
	/// household claims by reference and `login` answers with a `max_age`;
	/// re-read here, at boot and after every save, which are the only two
	/// moments they can have changed — auth is the only writer.
	pub(crate) fn read_settings(&mut self) {
		let lasts = common::knobs::secs(crate::knobs::LASTS) as usize;
		self.max_age = if lasts == 0 { MAX_AGE_DEFAULT } else { lasts };
		self.claims = match common::knobs::value(crate::knobs::EVERYONE) {
			Value::Object(map) => map.into_iter().collect(),
			_ => Default::default(),
		};
	}

	/// The two settings a keeper used to set in one call, still set in one
	/// call — through the door, one group at a time, the way the page does.
	///
	/// Tests only: the shipped path is [`Self::mod_knobs`], and a *screen*
	/// that posted both bands at once would be the last-writer-wins that the
	/// group-at-a-time shape exists to prevent.
	#[cfg(test)]
	pub(crate) fn set_settings(
		&mut self,
		keeper: &str,
		max_age: usize,
		claims: BTreeMap<String, Value>,
	) -> Result<(), DbError> {
		use crate::knobs::{EVERYONE, GroupSet, LASTS};
		self.mod_knobs(keeper, "", &GroupSet {
			group: "signin".into(),
			values: [(
				LASTS.to_owned(),
				if max_age == 0 {
					Value::Null
				} else {
					max_age.into()
				},
			)]
			.into(),
		})?;
		self.mod_knobs(keeper, "", &GroupSet {
			group: "everyone".into(),
			values: [(
				EVERYONE.to_owned(),
				if claims.is_empty() {
					Value::Null
				} else {
					Value::Object(claims.into_iter().collect())
				},
			)]
			.into(),
		})
	}
}

#[cfg(test)]
mod tests;
