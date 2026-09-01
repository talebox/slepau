//! The spine (docs/persistence.md, migration step 1): redb is auth's
//! truth on disk, behind the *existing* [`DBAuth`] API — auth's
//! [`Schema`] over the generic core ([`common::spine`], proven by media).
//!
//! **The shape is write-through, and everything is precious.** Auth's
//! volume is tiny — logins, invites, the occasional role change — so every
//! commit is durable: the login that just got its cookie survives a
//! `kill -9` one millisecond later, which is the 2-hour window this
//! migration closes.
//!
//! **The op-log is auth's own audit truth**: who minted the invite that
//! admitted this box is auth's record, not vreji's expendable telemetry.
//! Ops carry the record they left behind (post-state), so a pool head —
//! checkpoint + ops-since — folds back to the writer's state by upserting
//! whole records ([`DBAuth::apply`]). Pass hashes and invite-secret hashes
//! ride along exactly as they ride `Data`: both are encrypted in the pool
//! and plaintext only through the break-glass CLI export.
//!
//! **Policy leaves the data** (law 4): `max_age` and the box-default
//! `claims` become config rows the admin door edits, not fields frozen
//! into the savefile by whichever binary initialized it. They still ride
//! `Data` for import/export/seal recovery.
//!
//! **Boot.** [`boot`] opens the spine beside the savefile. Initialized →
//! it is the truth and the savefile is ignored. Not yet → the recovery
//! ladder (savefile, pool head, legacy backups) is read one last time and
//! imported in a single transaction; a crash mid-import leaves no marker
//! and the next boot simply imports again. The pool half is
//! envelope-aware ([`seal::from_pool_head`]) — a checkpoint+ops head folds
//! by replay, a legacy plain head parses as it always did.

use std::{
	collections::BTreeMap,
	path::{Path, PathBuf},
	sync::{Arc, RwLock},
};

use common::{
	conf::Conf,
	spine::{Schema, config_get_txn, config_put_txn, json, seal},
};
use log::{error, info};
use redb::{
	ReadTransaction, ReadableTable, ReadableTableMetadata, TableDefinition,
	WriteTransaction,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
	DBAuth, MAX_AGE_DEFAULT,
	data::{DB_VERSION, DBAuthData},
	invite::{Invite, InviteId},
	node::Join,
};
use crate::user::User;

/// auth's spine: the generic core carrying [`AuthSchema`].
pub type Spine = common::spine::Spine<AuthSchema>;

/// `name → User` (JSON) — the people, whole. Same lexicographic order the
/// in-memory `BTreeMap` keeps.
const USERS: TableDefinition<&str, &[u8]> = TableDefinition::new("users");
/// `id → Invite` (JSON) — outstanding single-use links, members and nodes.
const INVITES: TableDefinition<u32, &[u8]> = TableDefinition::new("invites");
/// `id → Join` (JSON) — boxes waiting on a human holding root.
const JOINS: TableDefinition<u32, &[u8]> = TableDefinition::new("joins");
/// `name → deleted-at second` — the tombstones.
const DEPARTED: TableDefinition<&str, u64> = TableDefinition::new("departed");

/// The box settings, as config rows (docs/persistence.md, law 4): the one
/// knob the old site's `max_age` was for, and the box-default claims.
const K_MAX_AGE: &str = "max_age";
const K_CLAIMS: &str = "claims";

/// Where the spine lives: beside the savefile the box used to write —
/// `AUTH_DB_PATH`'s folder, `auth.spine.redb`.
pub fn path(conf: &Conf) -> PathBuf {
	Path::new(&conf.db_path)
		.parent()
		.unwrap_or_else(|| Path::new(""))
		.join("auth.spine.redb")
}

/// The row-level half of one commit. Deletes apply before puts, per
/// table, so a batch that vacates a slot and refills it lands right.
#[derive(Default)]
pub struct Rows {
	pub users_put: Vec<User>,
	pub users_del: Vec<String>,
	pub invites_put: Vec<Invite>,
	pub invites_del: Vec<InviteId>,
	pub joins_put: Vec<Join>,
	pub joins_del: Vec<InviteId>,
	pub departed_put: Vec<(String, u64)>,
	pub departed_del: Vec<String>,
	/// The box settings restated — the `max_age` and `claims` config rows.
	pub settings_put: Option<(usize, BTreeMap<String, Value>)>,
}

impl Rows {
	/// The commonest batch: one person's record, whole.
	pub fn user(user: User) -> Self {
		Self {
			users_put: vec![user],
			..Default::default()
		}
	}

	fn is_empty(&self) -> bool {
		self.users_put.is_empty()
			&& self.users_del.is_empty()
			&& self.invites_put.is_empty()
			&& self.invites_del.is_empty()
			&& self.joins_put.is_empty()
			&& self.joins_del.is_empty()
			&& self.departed_put.is_empty()
			&& self.departed_del.is_empty()
			&& self.settings_put.is_none()
	}
}

/// The op body — auth's audit truth, one entry per mutation. Ops that
/// change a record carry it whole (post-state), so [`DBAuth::apply`]
/// replays any sequence of these into the state the writer had.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
	/// A person (or service account) created — carried whole.
	UserNew {
		user: Box<User>,
	},
	/// The admin door's edit: role, active, claims, pass — post-state.
	UserMod {
		user: Box<User>,
	},
	/// A member editing their own whitelisted claims.
	UserSelfMod {
		user: Box<User>,
	},
	/// Deletion: a revocation plus a tombstone.
	UserDel {
		user: String,
		at: u64,
	},
	/// A departed name handed to its next holder (super only).
	NameReclaim {
		user: Box<User>,
	},
	/// A password reset — `/reset`, the reset bin, or a redeemed reset link.
	PassReset {
		user: Box<User>,
	},
	/// The box settings, restated.
	SettingsSet {
		max_age: usize,
		claims: BTreeMap<String, Value>,
	},
	/// An enrollment link minted. The record holds the argon2 hash, never
	/// the secret — same exposure as `Data`.
	InviteNew {
		invite: Box<Invite>,
	},
	InviteDel {
		id: InviteId,
	},
	/// Expired links swept on the next mint.
	InvitePrune {
		ids: Vec<InviteId>,
	},
	/// The link burned and the member it left behind.
	InviteRedeem {
		id: InviteId,
		user: Box<User>,
	},
	NodeInviteNew {
		invite: Box<Invite>,
	},
	NodeInviteDel {
		id: InviteId,
	},
	/// The link burned and the join it booked — "who minted the invite
	/// that admitted this box" reads off this entry and its invite's.
	NodeInviteRedeem {
		id: InviteId,
		join: Box<Join>,
	},
	JoinDel {
		id: InviteId,
	},
	/// A token handed out — the record post-state, sessions included.
	SessionNew {
		user: Box<User>,
	},
	/// Every outstanding token refused (admin's, or the member's own).
	Revoke {
		user: Box<User>,
	},
	/// A device enrolled, or a known one heartbeating its `seen`.
	DeviceEnroll {
		user: Box<User>,
	},
}

impl DBAuth {
	/// The write-through: one durable transaction of row changes plus
	/// their ops. A no-op without a spine — the unit tests' DBAuth, and
	/// exactly what a savefile-era DBAuth was.
	pub(crate) fn commit(&self, rows: Rows, ops: Vec<Op>, actor: &str) {
		if let Some(spine) = &self.spine {
			spine.commit(rows, ops, actor, true);
		}
	}

	/// Replays one op — the reader's half of the log. Ops carry
	/// post-state records, so replay is an upsert/remove of whole rows:
	/// folding a pool head's `Data` and then applying its ops in order
	/// reproduces the state the writer sealed.
	///
	/// Never writes through — replay is not a new mutation to journal.
	pub fn apply(&mut self, op: &Op) {
		match op {
			Op::UserNew { user }
			| Op::UserMod { user }
			| Op::UserSelfMod { user }
			| Op::PassReset { user }
			| Op::SessionNew { user }
			| Op::Revoke { user }
			| Op::DeviceEnroll { user } => self.upsert_user(user),
			Op::NameReclaim { user } => {
				self.departed.remove(&user.user);
				self.upsert_user(user);
			},
			Op::UserDel { user, at } => {
				self.users.remove(user);
				self.departed.insert(user.clone(), *at);
			},
			Op::SettingsSet { max_age, claims } => {
				self.max_age = *max_age;
				self.claims = claims.clone();
			},
			Op::InviteNew { invite } | Op::NodeInviteNew { invite } => {
				self.invites.insert(invite.id, (**invite).clone());
			},
			Op::InviteDel { id } | Op::NodeInviteDel { id } => {
				self.invites.remove(id);
			},
			Op::InvitePrune { ids } => {
				for id in ids {
					self.invites.remove(id);
				}
			},
			Op::InviteRedeem { id, user } => {
				self.invites.remove(id);
				self.upsert_user(user);
			},
			Op::NodeInviteRedeem { id, join } => {
				self.invites.remove(id);
				self.joins.insert(join.id, (**join).clone());
			},
			Op::JoinDel { id } => {
				self.joins.remove(id);
			},
		}
	}

	/// One record restated, into the lock it already lives behind or a
	/// fresh one.
	fn upsert_user(&mut self, user: &User) {
		match self.users.get(&user.user) {
			Some(held) => *held.write().unwrap() = user.clone(),
			None => {
				self
					.users
					.insert(user.user.clone(), Arc::new(RwLock::new(user.clone())));
			},
		}
	}
}

/// Auth's [`Schema`]: four state tables, savefile-shaped [`DBAuthData`]
/// (version fold intact), the [`Op`] vocabulary above.
pub struct AuthSchema;

impl Schema for AuthSchema {
	const SERVICE: &'static str = "auth";
	type Data = DBAuthData;
	type Op = Op;
	type Rows = Rows;

	fn rows_empty(rows: &Rows) -> bool { rows.is_empty() }

	fn apply_rows(txn: &WriteTransaction, rows: &Rows) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut users = txn.open_table(USERS).map_err(|e| err(&e))?;
		for name in &rows.users_del {
			users.remove(name.as_str()).map_err(|e| err(&e))?;
		}
		for user in &rows.users_put {
			users
				.insert(user.user.as_str(), json(user)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut invites = txn.open_table(INVITES).map_err(|e| err(&e))?;
		for id in &rows.invites_del {
			invites.remove(id.inner()).map_err(|e| err(&e))?;
		}
		for invite in &rows.invites_put {
			invites
				.insert(invite.id.inner(), json(invite)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut joins = txn.open_table(JOINS).map_err(|e| err(&e))?;
		for id in &rows.joins_del {
			joins.remove(id.inner()).map_err(|e| err(&e))?;
		}
		for join in &rows.joins_put {
			joins
				.insert(join.id.inner(), json(join)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut departed = txn.open_table(DEPARTED).map_err(|e| err(&e))?;
		for name in &rows.departed_del {
			departed.remove(name.as_str()).map_err(|e| err(&e))?;
		}
		for (name, at) in &rows.departed_put {
			departed.insert(name.as_str(), at).map_err(|e| err(&e))?;
		}
		if let Some((max_age, claims)) = &rows.settings_put {
			config_put_txn(txn, K_MAX_AGE, max_age)?;
			config_put_txn(txn, K_CLAIMS, claims)?;
		}
		Ok(())
	}

	/// The one-time import: every state table written from the savefile's
	/// shape, counts verified before returning. A count that doesn't
	/// match aborts the whole transaction — no marker, nothing
	/// half-adopted, the savefile intact.
	fn import(txn: &WriteTransaction, data: &DBAuthData) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut users = txn.open_table(USERS).map_err(|e| err(&e))?;
		for user in &data.users {
			users
				.insert(user.user.as_str(), json(user)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut invites = txn.open_table(INVITES).map_err(|e| err(&e))?;
		for invite in &data.invites {
			invites
				.insert(invite.id.inner(), json(invite)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut joins = txn.open_table(JOINS).map_err(|e| err(&e))?;
		for join in &data.joins {
			joins
				.insert(join.id.inner(), json(join)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut departed = txn.open_table(DEPARTED).map_err(|e| err(&e))?;
		for (name, at) in &data.departed {
			departed.insert(name.as_str(), at).map_err(|e| err(&e))?;
		}
		let verify = [
			("users", users.len().map_err(|e| err(&e))?, data.users.len()),
			(
				"invites",
				invites.len().map_err(|e| err(&e))?,
				data.invites.len(),
			),
			("joins", joins.len().map_err(|e| err(&e))?, data.joins.len()),
			(
				"departed",
				departed.len().map_err(|e| err(&e))?,
				data.departed.len(),
			),
		];
		for (table, got, expected) in verify {
			if got != expected as u64 {
				return Err(format!(
					"The import lost rows: {table} holds {got}, the savefile said {expected}."
				));
			}
		}
		// The box settings become config rows — policy leaves the data
		config_put_txn(txn, K_MAX_AGE, &data.max_age)?;
		config_put_txn(txn, K_CLAIMS, &data.claims)?;
		Ok(())
	}

	/// Everything back out, savefile-shaped — one range scan per table.
	/// `DBAuth::from` then rebuilds exactly as a savefile load always has.
	fn export(txn: &ReadTransaction) -> Result<DBAuthData, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut data = DBAuthData::default();
		// The version this build writes: the fold in `DBAuth::from` reads
		// `users` only on v1 and up
		data.version = DB_VERSION;
		data.max_age = config_get_txn(txn, K_MAX_AGE).unwrap_or(MAX_AGE_DEFAULT);
		data.claims = config_get_txn(txn, K_CLAIMS).unwrap_or_default();

		let users = txn.open_table(USERS).map_err(|e| err(&e))?;
		for row in users.range::<&str>(..).map_err(|e| err(&e))? {
			let (_, v) = row.map_err(|e| err(&e))?;
			data
				.users
				.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
		}
		let invites = txn.open_table(INVITES).map_err(|e| err(&e))?;
		for row in invites.range::<u32>(..).map_err(|e| err(&e))? {
			let (_, v) = row.map_err(|e| err(&e))?;
			data
				.invites
				.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
		}
		let joins = txn.open_table(JOINS).map_err(|e| err(&e))?;
		for row in joins.range::<u32>(..).map_err(|e| err(&e))? {
			let (_, v) = row.map_err(|e| err(&e))?;
			data
				.joins
				.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
		}
		let departed = txn.open_table(DEPARTED).map_err(|e| err(&e))?;
		for row in departed.range::<&str>(..).map_err(|e| err(&e))? {
			let (k, v) = row.map_err(|e| err(&e))?;
			data.departed.insert(k.value().to_owned(), v.value());
		}
		Ok(data)
	}

	fn tables() -> &'static [&'static str] { &["users", "invites", "joins", "departed"] }

	fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		match name {
			"users" => txn.open_table(USERS).map_err(|e| err(&e))?.len(),
			"invites" => txn.open_table(INVITES).map_err(|e| err(&e))?.len(),
			"joins" => txn.open_table(JOINS).map_err(|e| err(&e))?.len(),
			"departed" => txn.open_table(DEPARTED).map_err(|e| err(&e))?.len(),
			_ => return Err(format!("auth has no table named '{name}'")),
		}
		.map_err(|e| err(&e))
	}

	/// `cat <id>`: a person by name, else an invite or join by its quint —
	/// the things a human asks a stopped box about.
	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let users = txn.open_table(USERS).map_err(|e| err(&e))?;
		if let Some(row) = users.get(id).map_err(|e| err(&e))? {
			return serde_json::from_slice(row.value())
				.map(Some)
				.map_err(|e| err(&e));
		}
		drop(users);
		if let Ok(quint) = id.parse::<InviteId>() {
			let invites = txn.open_table(INVITES).map_err(|e| err(&e))?;
			if let Some(row) = invites.get(quint.inner()).map_err(|e| err(&e))? {
				return serde_json::from_slice(row.value())
					.map(Some)
					.map_err(|e| err(&e));
			}
			drop(invites);
			let joins = txn.open_table(JOINS).map_err(|e| err(&e))?;
			if let Some(row) = joins.get(quint.inner()).map_err(|e| err(&e))? {
				return serde_json::from_slice(row.value())
					.map(Some)
					.map_err(|e| err(&e));
			}
		}
		Ok(None)
	}
}

/// The whole spine as savefile-shaped JSON — a stopped box's state, for
/// whoever used to read `auth.db.json`. Needs the box stopped: redb holds
/// its file exclusively.
pub fn export_json(path: &Path) -> Result<serde_json::Value, String> {
	common::spine::export_json::<AuthSchema>(path)
}

/// auth's boot: the spine when it's the truth, the old recovery ladder
/// (savefile → pool head → legacy backups) imported once when it isn't.
pub fn boot(conf: &'static Conf) -> DBAuth {
	let path = path(conf);
	let spine = Spine::open(&path).unwrap_or_else(|e| {
		// An auth that can't open its truth must not serve and quietly
		// rebuild an empty world over it
		panic!("Couldn't open the spine at {path:?}: {e}");
	});
	if spine.initialized() {
		load(spine)
	} else {
		let mut db = ladder(conf);
		adopt(&mut db, spine);
		// The savefile is imported and verified — set it aside rather than
		// delete it, so the pre-transplant original survives verbatim.
		common::spine::set_aside_savefile(&conf.db_path);
		db
	}
}

/// Second boot onward: the spine is the truth, loaded whole into the same
/// in-memory shape a savefile load always built. `max_age`/`claims` come
/// off the config rows via the export.
pub fn load(spine: Spine) -> DBAuth {
	let data = spine
		.export()
		.unwrap_or_else(|e| panic!("Couldn't read the spine back: {e}"));
	info!(
		"The spine is the truth: {} user(s), op-log at seq {}.",
		data.users.len(),
		spine.oplog_end()
	);
	let mut db = DBAuth::from(data);
	db.spine = Some(Arc::new(spine));
	db
}

/// First boot: whatever the ladder found — a real savefile, a pool head,
/// or an empty world — goes into the spine in one transaction, counts
/// verified before the commit, and the savefile is never read again.
pub fn adopt(db: &mut DBAuth, spine: Spine) {
	let data = DBAuthData::from(&*db);
	spine
		.import(&data)
		.unwrap_or_else(|e| panic!("Couldn't import the savefile into the spine: {e}"));
	info!(
		"Imported the savefile into the spine ({} user(s), counts verified) — redb is \
		 the truth now.",
		data.users.len()
	);
	db.spine = Some(Arc::new(spine));
}

/// The recovery ladder, envelope-aware. Same order as `common::init`'s —
/// savefile, pool head, legacy backups, empty — but the pool half goes
/// through [`seal::from_pool_head`]: a checkpoint+ops envelope folds by
/// replay, and must never be handed to `DBAuthData`'s serde (which would
/// quietly read it as an empty world).
fn ladder(conf: &Conf) -> DBAuth {
	if let Some(db) = read_savefile(&conf.db_path) {
		info!("Read {}", conf.db_path);
		return db;
	}
	if let Some(db) = pool_head(conf) {
		return db;
	}
	if let Some(db) = newest_backup(&conf.db_backup_folder) {
		return db;
	}
	info!("Reading {} failed, initializing empty DB", conf.db_path);
	DBAuth::default()
}

/// The savefile, or `None` when it isn't there or doesn't parse.
fn read_savefile(db_path: &str) -> Option<DBAuth> {
	let text = std::fs::read_to_string(db_path).ok()?;
	match serde_json::from_str(&text) {
		Ok(v) => Some(v),
		Err(err) => {
			error!("Failed parsing {db_path}: {err}. Trying the pool head.");
			None
		},
	}
}

/// The dataset's highest verified head: `Data` folded, ops replayed.
///
/// # Panics
///
/// On [`pool::PoolError::FromTheFuture`] — old code never loads a
/// snapshot from the future, and it must not quietly boot empty over one
/// either: an empty DB here would be sealed back over that head within
/// the hour.
fn pool_head(conf: &Conf) -> Option<DBAuth> {
	let pool = common::init::pool()?;
	let dataset = &conf.pool_dataset;
	let head = match pool.latest_head(dataset) {
		Ok(Some(v)) => v,
		Ok(None) => {
			info!("No pool head for '{dataset}' to recover from.");
			return None;
		},
		Err(err) => {
			error!("Couldn't read '{dataset}''s heads: {err}");
			return None;
		},
	};
	let plain = match pool.restore_head(&head) {
		Ok(v) => v,
		Err(err @ pool::PoolError::FromTheFuture { .. }) => {
			let message = format!(
				"Pool dataset '{dataset}' was sealed by a newer build ({err}). Refusing \
				 to boot: starting empty here would overwrite that snapshot within the \
				 hour. Upgrade this node, or point it at another pool."
			);
			error!("{message}");
			panic!("{message}");
		},
		Err(err) => {
			error!("Couldn't restore '{dataset}' seq {}: {err}", head.head.seq);
			return None;
		},
	};
	match seal::from_pool_head::<AuthSchema>(&plain) {
		Ok((data, ops)) => {
			let mut db = DBAuth::from(data);
			for entry in &ops {
				db.apply(&entry.op);
			}
			info!(
				"Recovered '{dataset}' from the pool head at seq {} ({} op(s) replayed).",
				head.head.seq,
				ops.len()
			);
			Some(db)
		},
		Err(err) => {
			error!("The pool head for '{dataset}' doesn't parse: {err}");
			None
		},
	}
}

/// The newest readable legacy plaintext backup, kept readable so the
/// spine is an addition and never a one-way door.
fn newest_backup(folder: &str) -> Option<DBAuth> {
	let mut backups: Vec<(u64, PathBuf)> = std::fs::read_dir(folder)
		.ok()?
		.filter_map(|e| e.ok())
		.filter_map(|e| {
			let name = e.file_name().into_string().ok()?;
			let days: u64 = name.strip_suffix(".json")?.parse().ok()?;
			Some((days, e.path()))
		})
		.collect();
	backups.sort_unstable_by_key(|(days, _)| *days);
	for (_, path) in backups.into_iter().rev() {
		if let Ok(text) = std::fs::read_to_string(&path) {
			if let Ok(db) = serde_json::from_str::<DBAuth>(&text) {
				info!("Recovered DB from backup {path:?}.");
				return Some(db);
			}
		}
	}
	None
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use common::{test_env::TmpDir, utils::get_secs};
	use serde_json::{Value, json};

	use super::*;
	use crate::{
		db::{
			Settings,
			invite::{InviteKind, InviteSet, NodeGrant},
			node::{JoinRequest, NodeInviteSet},
		},
		test_env,
		user::{Role, UserSet},
	};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("auth_spine", test) }

	fn spine_at(dir: &Path) -> Spine { Spine::open(&dir.join("auth.spine.redb")).unwrap() }

	/// A super and a member, adopted into a fresh spine.
	fn household(dir: &Path) -> DBAuth {
		let mut db = DBAuth::default();
		adopt(&mut db, spine_at(dir));
		db.new_user("john12", "john12", Role::Super).unwrap();
		db.new_user("grandma", "grandma's pass", Role::Member)
			.unwrap();
		db
	}

	/// The whole DB as one comparable value: `DBAuthData`'s JSON with its
	/// unordered half (the `HashMap`-fed invites) sorted.
	fn canonical(db: &DBAuth) -> Value {
		let mut v = serde_json::to_value(DBAuthData::from(db)).unwrap();
		for key in ["invites", "joins", "users"] {
			if let Some(arr) = v.get_mut(key).and_then(Value::as_array_mut) {
				arr.sort_by_key(|i| {
					i.get("id")
						.or_else(|| i.get("user"))
						.and_then(Value::as_str)
						.map(str::to_owned)
				});
			}
		}
		v
	}

	fn node_key(fill: u8) -> String { hex::encode([fill; 32]) }

	/// The boot-migration gate, in-crate: a savefile built the old way
	/// imports on first boot; the marker says redb is the truth; the
	/// second boot reads the spine and never the savefile.
	#[test]
	fn a_savefile_imports_once_then_the_spine_is_the_truth() {
		let _revoked = test_env::revoked_guard();
		let _devices = test_env::devices_guard();
		let dir = tmp("import");

		// The old world, exactly as a savefile-era auth built it
		let mut old = DBAuth::default();
		old.new_user("john12", "john12", Role::Super).unwrap();
		old
			.new_user("grandma", "grandma's pass", Role::Member)
			.unwrap();
		old
			.mod_settings("john12", Settings {
				max_age: 3600,
				claims: [("media_limit".into(), json!(1000))].into(),
			})
			.unwrap();
		old.new_invite("john12", InviteSet::default()).unwrap();
		let minted = old
			.new_node_invite("john12", NodeInviteSet {
				grant: NodeGrant {
					household: "south".into(),
					..Default::default()
				},
				max_age: 0,
			})
			.unwrap();
		old
			.redeem_node_invite(JoinRequest {
				id: minted.id,
				secret: minted.secret,
				node_pk: node_key(7),
				addrs: vec![],
			})
			.unwrap();
		old.new_user("nina", "nina's pass", Role::Member).unwrap();
		old.del_user("john12", "nina").unwrap();
		let savefile = serde_json::to_string(&old).unwrap();

		// First boot: the ladder's parse, then the one-time import
		let mut db: DBAuth = serde_json::from_str(&savefile).unwrap();
		let spine = spine_at(&dir);
		assert!(!spine.initialized(), "a fresh spine has no marker");
		adopt(&mut db, spine);
		let before = canonical(&db);
		// redb holds its file exclusively — the reboot needs it back
		drop(db);

		// Second boot: the marker is what skips the import
		let spine = spine_at(&dir);
		assert!(spine.initialized(), "redb is the truth now, and says so");
		let db = load(spine);
		assert_eq!(canonical(&db), before, "everything rode the transplant");
		assert_eq!(db.max_age, 3600, "the settings came off the config rows");
		assert!(db.departed.contains_key("nina"), "the tombstone survived");

		// …and a mutation after the load writes through like any other
		let mut db = db;
		db.new_user("carol1", "carol's pass", Role::Member).unwrap();
		let again = canonical(&db);
		drop(db);
		let reloaded = load(spine_at(&dir));
		assert_eq!(canonical(&reloaded), again);
		assert!(reloaded.users.contains_key("carol1"));
	}

	/// The op-log's promise: the ops a writer journaled, replayed into a
	/// fresh DB, are the writer's state — what makes a checkpoint+ops
	/// pool head recoverable.
	#[test]
	fn mutations_replay_from_the_op_log_to_the_same_state() {
		let _revoked = test_env::revoked_guard();
		let _devices = test_env::devices_guard();
		crate::revoke::publish(Default::default());
		crate::device::publish(Default::default());
		let dir = tmp("replay");
		let mut db = household(&dir);
		let now = get_secs();

		// One of everything the log records
		db.new_service(
			"john12",
			"screen",
			"screen's pass",
			["status:read".into()].into(),
		)
		.unwrap();
		db.mod_user("john12", "grandma", UserSet {
			role: Some(Role::Admin),
			..Default::default()
		})
		.unwrap();
		db.mod_user_self("grandma", json!({"birthday": "next june"}))
			.unwrap();
		db.record_session("grandma", now, now + 60, "1.2.3.4", "Firefox");
		let phone = client::secret::DeviceKey::mint();
		db.enroll_device("grandma", phone.public()).unwrap();
		db.revoke("john12", "grandma").unwrap();
		db.revoke_self("grandma").unwrap();
		db.reset("grandma", "a third pass", None).unwrap();
		db.mod_settings("john12", Settings {
			max_age: 120,
			claims: [("media_limit".into(), json!(9))].into(),
		})
		.unwrap();
		let out = db
			.new_invite("john12", InviteSet {
				user: "nina".into(),
				kind: InviteKind::Enroll,
				..Default::default()
			})
			.unwrap();
		db.redeem_invite(out.id, &out.secret, "", "nina's pass")
			.unwrap();
		let doomed = db.new_invite("john12", InviteSet::default()).unwrap();
		db.del_invite("john12", doomed.id).unwrap();
		let minted = db
			.new_node_invite("john12", NodeInviteSet {
				grant: NodeGrant {
					household: "south".into(),
					..Default::default()
				},
				max_age: 0,
			})
			.unwrap();
		let join = db
			.redeem_node_invite(JoinRequest {
				id: minted.id,
				secret: minted.secret,
				node_pk: node_key(9),
				addrs: vec![],
			})
			.unwrap();
		db.del_join("john12", join.id).unwrap();
		db.new_user("bob", "bob's pass", Role::Member).unwrap();
		db.del_user("john12", "bob").unwrap();
		db.reclaim_name("john12", "bob", "the next bob's pass")
			.unwrap();
		// The sweep: every outstanding link expired and pruned
		db.new_invite("john12", InviteSet::default()).unwrap();
		db.prune_invites(now + crate::db::invite::INVITE_MAX_AGE + 1);

		let ops = db.spine().unwrap().oplog_since(0, usize::MAX);
		assert!(!ops.is_empty());
		assert!(
			ops.iter().any(|e| e.actor == "john12"),
			"actors ride the entries where they were cheap to know"
		);

		let mut fresh = DBAuth::default();
		for entry in &ops {
			fresh.apply(&entry.op);
		}
		assert_eq!(
			canonical(&fresh),
			canonical(&db),
			"the log replays to the writer's state"
		);
	}

	/// The policy cure (docs/persistence.md, law 4): the box settings live
	/// in config rows the admin door writes, not in a data blob frozen at
	/// import — and a reload reads them back.
	#[test]
	fn settings_live_in_config_rows() {
		test_env::init();
		let dir = tmp("settings");
		let mut db = household(&dir);
		db.mod_settings("john12", Settings {
			max_age: 3600,
			claims: [("media_limit".into(), json!(1000))].into(),
		})
		.unwrap();

		let spine = db.spine().unwrap();
		assert_eq!(spine.config_get::<usize>("max_age"), Some(3600));
		assert_eq!(
			spine.config_get::<BTreeMap<String, Value>>("claims"),
			Some([("media_limit".into(), json!(1000))].into()),
			"the claims row holds the box defaults"
		);
		assert!(
			spine
				.oplog_since(0, usize::MAX)
				.iter()
				.any(|e| matches!(e.op, Op::SettingsSet { max_age: 3600, .. })
					&& e.actor == "john12"),
			"the edit is an audit entry too"
		);
		drop(spine);
		drop(db);

		let db = load(spine_at(&dir));
		assert_eq!(db.max_age, 3600);
		assert_eq!(db.claims.get("media_limit"), Some(&json!(1000)));
	}
}
