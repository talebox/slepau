//! The DB's disk shape, and the one migration it knows.
//!
//! **Version 1** is the one-map household (docs/auth_roles.md): `users`
//! with a `role` field. **Version 0** — no `version` key — is the old
//! sites+admins shape, folded on read and never written again: admins
//! become `Role::Admin`/`Role::Super` by their `super` flag, site users
//! become `Role::Member`, and the (single, in practice) site's `max_age`
//! and `claims` become the box settings.
//!
//! The box settings themselves — `max_age`, the default `claims` — are
//! **read, never written** (docs/persistence.md, law 4): both versions
//! carried them inline, and a blob that still does hands them to the
//! spine's config rows at import, exactly once. Nothing written today
//! carries them: not the savefile shape, not a pool head's checkpoint.
//!
//! A name held by two of the old records **refuses the boot loudly**, by
//! panicking with both records printed: merging silently would guess at
//! identity, and a serde `Err` would be worse than a panic here —
//! `common::init` treats an unreadable DB file as "try the pool head, then
//! boot empty", and an empty boot over a full house is the one outcome
//! this migration exists to never produce.

use std::{
	collections::BTreeMap,
	sync::{Arc, RwLock},
};

use common::utils::LockRecover;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{DBAuth, MAX_AGE_DEFAULT, invite::Invite, node::Join};
use crate::user::{Role, User};

/// The shape this file writes today.
pub const DB_VERSION: u32 = 1;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DBAuthData {
	/// 1 is the one-map household; absent (0) is the pre-role shape below.
	pub version: u32,
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub users: Vec<User>,
	/// The box settings, in memory only: the import lifts them into the
	/// spine's config rows and the export reads them back out, so the
	/// blob on disk (and the pool head) carries neither. Still *read*, so
	/// a savefile written before that hands its settings over once.
	#[serde(skip_serializing)]
	pub max_age: usize,
	#[serde(skip_serializing)]
	pub claims: BTreeMap<String, Value>,
	/// Defaulted + skipped so a DB written before invites existed still
	/// reads, and one with none written today looks unchanged.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub invites: Vec<Invite>,
	/// Boxes that redeemed a node link and are waiting on a human.
	///
	/// Persisted, because the secret is already burned by the time one of
	/// these exists: losing them on a restart would mean re-inviting a box
	/// that did nothing wrong. Defaulted + skipped for the same reason
	/// `invites` is.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub joins: Vec<Join>,
	/// Deleted names and when — see [`DBAuth::departed`].
	#[serde(skip_serializing_if = "BTreeMap::is_empty")]
	pub departed: BTreeMap<String, u64>,

	// ── the version-0 shape, read for exactly one boot, never written ──
	#[serde(skip_serializing)]
	sites: Vec<OldSite>,
	#[serde(skip_serializing)]
	admins: Vec<OldAdmin>,
	// `hosts` is dropped unread: which door you walked through was always
	// nginx's business, never identity's.
}

/// Just enough of the old `Site` to fold it. `id`, `hosts` and the dead
/// `allow_admin` are dropped unread.
#[derive(Deserialize, Default)]
#[serde(default)]
struct OldSite {
	users: BTreeMap<String, User>,
	max_age: usize,
	claims: BTreeMap<String, Value>,
}

/// Just enough of the old `Admin`. The `sites` ownership list is dropped
/// unread: a household has one admin set.
#[derive(Deserialize)]
struct OldAdmin {
	user: User,
	#[serde(rename = "super", default)]
	_super: bool,
}

impl DBAuthData {
	/// A blank world at the version this build writes — the roster fold's
	/// starting point. A constructor rather than `..Default::default()`
	/// because the version-0 shape's fields are private to this module.
	pub(crate) fn empty() -> Self {
		Self {
			version: DB_VERSION,
			..Default::default()
		}
	}
}

impl From<&DBAuth> for DBAuthData {
	fn from(value: &DBAuth) -> Self {
		Self {
			version: DB_VERSION,
			users: value.users.values().map(|u| u.rlock().to_owned()).collect(),
			max_age: value.max_age,
			claims: value.claims.clone(),
			invites: value.invites.values().cloned().collect(),
			joins: value.joins.values().cloned().collect(),
			departed: value.departed.clone(),
			sites: Default::default(),
			admins: Default::default(),
		}
	}
}
impl From<DBAuthData> for DBAuth {
	fn from(value: DBAuthData) -> Self {
		if value.version > DB_VERSION {
			panic!(
				"Auth refuses to boot: this DB says version {}, and this build only \
				 knows up to {DB_VERSION}. It was written by a newer talebox \u{2014} \
				 update this one instead of letting it rewrite the file.",
				value.version
			);
		}

		let mut users: BTreeMap<String, User> = Default::default();
		let mut add = |user: User| {
			if let Some(held) = users.get(&user.user) {
				panic!(
					"Auth refuses to boot: the name '{}' exists twice in the pre-role \
					 DB \u{2014} one person, one record, and merging would guess at \
					 identity. Rename or delete one of the two in the DB file, then \
					 boot again.\nfirst:  {held:?}\nsecond: {user:?}",
					user.user
				);
			}
			users.insert(user.user.clone(), user);
		};

		let (max_age, claims) = if value.version == 0 {
			// The fold. Admins first, so the collision message reads in the
			// order the old DB held them.
			for admin in value.admins {
				let mut user = admin.user;
				user.role = if admin._super {
					Role::Super
				} else {
					Role::Admin
				};
				add(user);
			}
			// The box settings come off the busiest site — deployments have
			// one site in practice, so "busiest" is "the one".
			let settings = value
				.sites
				.iter()
				.max_by_key(|s| s.users.len())
				.map(|s| (s.max_age, s.claims.clone()));
			for site in value.sites {
				for (_, user) in site.users {
					add(user);
				}
			}
			settings.unwrap_or_default()
		} else {
			for user in value.users {
				add(user);
			}
			(value.max_age, value.claims)
		};

		Self {
			users: users
				.into_iter()
				.map(|(name, user)| (name, Arc::new(RwLock::new(user))))
				.collect(),
			max_age: if max_age == 0 {
				MAX_AGE_DEFAULT
			} else {
				max_age
			},
			claims,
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
