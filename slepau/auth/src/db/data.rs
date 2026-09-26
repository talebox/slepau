//! The DB's disk shape — the savefile a first boot writes, a pool head's
//! checkpoint, the CLI's export.
//!
//! **Version 1** is the one-map household (docs/auth_roles.md): `users`
//! with a `role` field. A blob that carries no `version` key is the old
//! sites+admins shape, and this build does not read it: it refuses the
//! boot loudly, by panicking. A serde `Err` would be worse than a panic
//! here — `common::init` treats an unreadable DB file as "try the pool
//! head, then boot empty", and an empty boot over a full house is the one
//! outcome worth stopping for (docs/timeline.md, "The compatibility rule —
//! not yet started": an old shape's data is not read, it is refused).
//!
//! A blob from a *newer* build is refused the same way, in the same place.
//!
//! The box settings — `max_age`, the default `claims` — are **not on this
//! shape at all** (docs/persistence.md, law 4): they live in `knobs.json`
//! beside the pool. The in-memory [`DBAuth`] carries them for the mint
//! path; no blob, and no pool head's checkpoint, carries either.

use std::{
	collections::BTreeMap,
	sync::{Arc, RwLock},
};

use common::utils::LockRecover;
use serde::{Deserialize, Serialize};

use super::{DBAuth, MAX_AGE_DEFAULT, invite::Invite, node::Join};
use crate::user::User;

/// The shape this file writes today.
pub const DB_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
pub struct DBAuthData {
	/// 1 is the one-map household; `0` — or an absent key — is the pre-role
	/// sites+admins shape, refused on the way in (see [`DBAuth`]'s `From`).
	#[serde(default)]
	pub version: u32,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub users: Vec<User>,
	/// Skipped when there are none, so a box with no outstanding links
	/// serializes to the bytes it always did; defaulted on the way in for
	/// the same reason.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub invites: Vec<Invite>,
	/// Boxes that redeemed a node link and are waiting on a human.
	///
	/// Persisted, because the secret is already burned by the time one of
	/// these exists: losing them on a restart would mean re-inviting a box
	/// that did nothing wrong. Skipped and defaulted like `invites`.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub joins: Vec<Join>,
	/// Deleted names and when — see [`DBAuth::departed`].
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub departed: BTreeMap<String, u64>,
}

impl Default for DBAuthData {
	/// A blank world at the version this build writes: the boot ladder's
	/// empty rung and the fold's starting point are both this.
	fn default() -> Self {
		Self {
			version: DB_VERSION,
			users: Vec::new(),
			invites: Vec::new(),
			joins: Vec::new(),
			departed: BTreeMap::new(),
		}
	}
}

impl From<&DBAuth> for DBAuthData {
	fn from(value: &DBAuth) -> Self {
		Self {
			version: DB_VERSION,
			users: value.users.values().map(|u| u.rlock().to_owned()).collect(),
			invites: value.invites.values().cloned().collect(),
			joins: value.joins.values().cloned().collect(),
			departed: value.departed.clone(),
		}
	}
}
impl From<DBAuthData> for DBAuth {
	fn from(value: DBAuthData) -> Self {
		if value.version == 0 {
			panic!(
				"Auth refuses to boot: this DB has no version key (version 0), so it is \
				 the pre-role sites+admins shape \u{2014} a shape written by a build that \
				 is gone, and this one does not read it. Nothing here is migrated, on \
				 purpose (docs/timeline.md, the compatibility rule)."
			);
		}
		if value.version > DB_VERSION {
			panic!(
				"Auth refuses to boot: this DB says version {}, and this build only \
				 knows up to {DB_VERSION}. It was written by a newer talebox \u{2014} \
				 update this one instead of letting it rewrite the file.",
				value.version
			);
		}

		let mut users: BTreeMap<String, User> = Default::default();
		for user in value.users {
			if let Some(held) = users.get(&user.user) {
				panic!(
					"Auth refuses to boot: the name '{}' exists twice in the DB \
					 \u{2014} one person, one record, and merging would guess at \
					 identity. Rename or delete one of the two in the DB file, then \
					 boot again.\nfirst:  {held:?}\nsecond: {user:?}",
					user.user
				);
			}
			users.insert(user.user.clone(), user);
		}

		Self {
			users: users
				.into_iter()
				.map(|(name, user)| (name, Arc::new(RwLock::new(user))))
				.collect(),
			max_age: MAX_AGE_DEFAULT,
			claims: Default::default(),
			invites: value.invites.into_iter().map(|i| (i.id, i)).collect(),
			joins: value.joins.into_iter().map(|j| (j.id, j)).collect(),
			departed: value.departed,
			spine: None,
		}
	}
}
impl Serialize for DBAuth {
	fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
	where
		S: serde::Serializer,
	{
		DBAuthData::from(self).serialize(serializer)
	}
}
impl<'de> Deserialize<'de> for DBAuth {
	fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
	where
		D: serde::Deserializer<'de>,
	{
		DBAuthData::deserialize(deserializer).map(Self::from)
	}
}
