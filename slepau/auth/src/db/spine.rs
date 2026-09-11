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
//! `claims` are config rows the admin door and the CLI's `config` verb
//! turn, not fields frozen into the savefile by whichever binary
//! initialized it. A value is a row; the default is *no row*, so a retuned
//! default reaches every box nobody configured. `Data` carries them in
//! memory only — the import lifts an old savefile's copy into the rows
//! exactly once, the export reads them back for the load — and never on
//! disk or in a pool head: a box restored from the pool comes back on the
//! code default, and the knob is a CLI away.
//!
//! **Boot.** [`boot`] opens the spine beside the savefile. Initialized →
//! it is the truth and the savefile is ignored. Not yet → the recovery
//! ladder (savefile, pool head, legacy backups) is read one last time and
//! imported in a single transaction; a crash mid-import leaves no marker
//! and the next boot simply imports again. The ladder itself lives in
//! [`common::spine::boot::ladder`], envelope-aware — a checkpoint+ops
//! head folds by replay ([`DBAuth::apply`]), a legacy plain head parses
//! as it always did.

use std::{
	collections::BTreeMap,
	path::{Path, PathBuf},
	sync::{Arc, RwLock},
};

use common::{
	conf::Conf,
	spine::{Schema, config::config_del_txn, config_get_txn, config_put_txn, json},
	utils::LockRecover,
};
use log::info;
use redb::{ReadTransaction, ReadableTableMetadata, TableDefinition, WriteTransaction};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
	DBAuth, MAX_AGE_DEFAULT, Settings,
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

/// The two settings rows, written or dropped inside one transaction. A
/// value is a row; the default — `0` at the admin door, or the default's
/// own number — is no row, so the default stays the binary's instead of
/// whichever number was current when the row was written.
fn settings_rows_txn(
	txn: &WriteTransaction,
	max_age: usize,
	claims: &BTreeMap<String, Value>,
) -> Result<(), String> {
	if matches!(max_age, 0 | MAX_AGE_DEFAULT) {
		config_del_txn(txn, K_MAX_AGE)?;
	} else {
		config_put_txn(txn, K_MAX_AGE, &max_age)?;
	}
	if claims.is_empty() {
		config_del_txn(txn, K_CLAIMS)?;
	} else {
		config_put_txn(txn, K_CLAIMS, claims)?;
	}
	Ok(())
}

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
	/// The box settings restated — the `max_age` and `claims` config rows,
	/// as the admin door said them (`max_age: 0` is the default: no row).
	pub settings_put: Option<Settings>,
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
			Some(held) => *held.wlock() = user.clone(),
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
		if let Some(settings) = &rows.settings_put {
			settings_rows_txn(txn, settings.max_age, &settings.claims)?;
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
		// The lift: an old savefile's box settings become config rows in
		// this same transaction — a value a row, the default no row
		settings_rows_txn(txn, data.max_age, &data.claims)?;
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

/// The recovery ladder ([`common::spine::boot::ladder`]), auth-shaped:
/// whatever Data it found folds into a [`DBAuth`], and an envelope head's
/// ops-since replay through [`DBAuth::apply`].
fn ladder(conf: &'static Conf) -> DBAuth {
	let (data, ops) = common::spine::boot::ladder::<AuthSchema>(conf);
	let mut db = DBAuth::from(data);
	for entry in &ops {
		db.apply(&entry.op);
	}
	db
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
		let _knobs = test_env::knobs_guard();
		let _revoked = test_env::revoked_guard();
		let _devices = test_env::devices_guard();
		let dir = tmp("import");

		// The old world, exactly as a savefile-era auth built it
		let mut old = DBAuth::default();
		old.new_user("john12", "john12", Role::Super).unwrap();
		old
			.new_user("grandma", "grandma's pass", Role::Member)
			.unwrap();
		// The settings as a savefile-era auth held them: two fields on the
		// blob. They become config rows at import, and this test is about
		// that transplant — the *door* writes them to the one settings store
		// now (`settings_live_in_the_one_store`), which is a different
		// question.
		old.max_age = 3600;
		old.claims = [("media_limit".into(), json!(1000))].into();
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
				id: Some(minted.id),
				secret: minted.secret,
				node_pk: node_key(7),
				household: "cousins".into(),
				..Default::default()
			})
			.unwrap();
		old.new_user("nina", "nina's pass", Role::Member).unwrap();
		old.del_user("john12", "nina").unwrap();
		// A savefile-era binary wrote the box settings inline; today's
		// serializer doesn't, so the fixture puts them back where they were
		let mut savefile = serde_json::to_value(&old).unwrap();
		savefile["max_age"] = json!(old.max_age);
		savefile["claims"] = json!(old.claims);

		// First boot: the ladder's parse, then the one-time import
		let mut db: DBAuth = serde_json::from_value(savefile).unwrap();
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

		// Leave the process-wide files the way we found them: `del_user`
		// published a watermark for 'nina', and another test's nina logs in
		// without holding the write half of the guard.
		crate::revoke::publish(Default::default());
		crate::device::publish(Default::default());
	}

	/// The op-log's promise: the ops a writer journaled, replayed into a
	/// fresh DB, are the writer's state — what makes a checkpoint+ops
	/// pool head recoverable.
	#[test]
	fn mutations_replay_from_the_op_log_to_the_same_state() {
		let _knobs = test_env::knobs_guard();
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
		db.enroll_device("grandma", phone.public(), None).unwrap();
		db.revoke("john12", "grandma").unwrap();
		db.revoke_self("grandma").unwrap();
		db.reset("grandma", "a third pass", None).unwrap();
		db.set_settings("john12", 120, [("media_limit".into(), json!(9))].into())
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
				id: Some(minted.id),
				secret: minted.secret,
				node_pk: node_key(9),
				household: "cousins".into(),
				..Default::default()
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

		// Leave the process-wide files the way we found them: the revokes and
		// the reset above published a watermark for 'grandma', which refuses
		// every same-second grandma cookie another test is holding.
		crate::revoke::publish(Default::default());
		crate::device::publish(Default::default());
	}

	/// The policy cure (docs/persistence.md, law 4): the box settings live
	/// in the one settings store the keeper's door writes, not in a data blob
	/// frozen at import — and a reload reads them back.
	///
	/// **The store moved** (docs/auth_super.md, §9): they were auth's own
	/// spine config rows, which was the right answer until every *other*
	/// service on the box needed to read a setting too — and the spine's
	/// export deliberately never carries them
	/// ([`the_data_blob_never_carries_the_settings`]), so sealing them there
	/// would have reversed that law for one service. They are `knobs.json`
	/// now: one file, beside the pool, that every service reads and only
	/// auth writes.
	#[test]
	fn settings_live_in_the_one_store() {
		let _knobs = test_env::knobs_guard();
		let dir = tmp("settings");
		let mut db = household(&dir);
		db.set_settings("john12", 3600, [("media_limit".into(), json!(1000))].into())
			.unwrap();

		assert_eq!(common::knobs::secs(crate::knobs::LASTS), 3600);
		assert_eq!(
			common::knobs::value(crate::knobs::EVERYONE),
			json!({ "media_limit": 1000 }),
			"the household's defaults, where every service can read them"
		);
		let spine = db.spine().unwrap();
		assert_eq!(
			spine.config_get::<usize>("max_age"),
			None,
			"and not on the spine any more — one store, not two"
		);
		assert_eq!(spine.config_get::<Value>("claims"), None);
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

		// A reboot reads the one store, the way `serve::build` does.
		let mut db = load(spine_at(&dir));
		db.read_settings();
		assert_eq!(db.max_age, 3600);
		assert_eq!(db.claims.get("media_limit"), Some(&json!(1000)));
	}

	/// Law 4's first half: a box nobody configured runs on the binary's
	/// default, and the spine freezes nothing — no `max_age` row, no
	/// `claims` row — so a retuned default reaches every such box at its
	/// next boot instead of the initializing binary's number, forever.
	#[test]
	fn a_box_nobody_configured_runs_on_the_code_default_and_freezes_nothing() {
		test_env::init();
		let dir = tmp("default");
		let db = household(&dir);
		let spine = db.spine().unwrap();
		assert_eq!(
			spine.config_get::<usize>("max_age"),
			None,
			"the import froze the default into a row"
		);
		assert_eq!(spine.config_get::<Value>("claims"), None);
		drop(spine);
		drop(db);

		let db = load(spine_at(&dir));
		assert_eq!(db.max_age, MAX_AGE_DEFAULT);
		assert!(db.claims.is_empty());
	}

	/// The one-time lift: an old savefile's box settings become config
	/// rows at import — in the import's own transaction — and a reboot
	/// reads them off the rows. The blob is never read again.
	#[test]
	fn an_old_savefiles_settings_are_lifted_once_and_survive_a_reboot() {
		test_env::init();
		let dir = tmp("lift");
		// What a savefile-era binary wrote: people, plus the settings inline
		let mut old = DBAuth::default();
		old.new_user("john12", "john12", Role::Super).unwrap();
		let mut blob = serde_json::to_value(&old).unwrap();
		blob["max_age"] = json!(3600);
		blob["claims"] = json!({ "media_limit": 1000 });

		let mut db: DBAuth = serde_json::from_value(blob).unwrap();
		assert_eq!(
			db.max_age, 3600,
			"the old blob still reads, for this one boot"
		);
		adopt(&mut db, spine_at(&dir));
		drop(db);

		let db = load(spine_at(&dir));
		assert_eq!(db.max_age, 3600, "the setting survived the reboot");
		assert_eq!(db.claims.get("media_limit"), Some(&json!(1000)));
		assert_eq!(
			db.spine().unwrap().config_get::<usize>("max_age"),
			Some(3600),
			"…as a config row, where the knob lives"
		);
	}

	/// Law 4's second half: the data blob — the savefile shape, a pool
	/// head's checkpoint — carries neither setting. People and links ride;
	/// the knob is a config row the admin door and the CLI turn.
	#[test]
	fn the_data_blob_never_carries_the_settings() {
		let _knobs = test_env::knobs_guard();
		test_env::init();
		let dir = tmp("blob");
		let mut db = household(&dir);
		db.set_settings("john12", 3600, [("media_limit".into(), json!(1000))].into())
			.unwrap();

		let blob = serde_json::to_value(DBAuthData::from(&db)).unwrap();
		assert!(blob.get("max_age").is_none(), "{blob}");
		assert!(blob.get("claims").is_none(), "{blob}");
		// …and the spine's own export is the same shape
		let blob = serde_json::to_value(db.spine().unwrap().export().unwrap()).unwrap();
		assert!(blob.get("max_age").is_none(), "{blob}");
		assert!(blob.get("claims").is_none(), "{blob}");
	}

	/// **Back to default is the row going away** — the default stays the
	/// binary's instead of freezing today's number under a new name, and
	/// what is left underneath is whatever the box's own config said (law 4,
	/// docs/auth_super.md §9).
	#[test]
	fn resetting_a_setting_lets_the_default_follow_the_binary() {
		let _knobs = test_env::knobs_guard();
		let dir = tmp("reset");
		let mut db = household(&dir);
		db.set_settings("john12", 3600, [("media_limit".into(), json!(1000))].into())
			.unwrap();
		assert!(common::knobs::turned().contains_key(crate::knobs::LASTS));

		db.set_settings("john12", 0, Default::default()).unwrap();
		let turned = common::knobs::turned();
		assert!(
			!turned.contains_key(crate::knobs::LASTS)
				&& !turned.contains_key(crate::knobs::EVERYONE),
			"a knob is a row only while it is turned: {turned:?}"
		);
		assert_eq!(db.max_age, MAX_AGE_DEFAULT, "…and the field follows it");
		assert!(db.claims.is_empty());
		drop(db);

		// A reboot reads the one store, finds nothing turned, and is the
		// binary's own answer again.
		let mut db = load(spine_at(&dir));
		db.read_settings();
		assert_eq!(db.max_age, MAX_AGE_DEFAULT);
		assert!(db.claims.is_empty());
	}

	/// **Un-setting the last claim is the way back.** The household page has
	/// no × of its own — each claim carries one — so the page's save sends an
	/// empty map, and an empty map must be *back to default*: the row drops,
	/// not an empty object that reads `set here` forever.
	#[test]
	fn an_emptied_household_default_is_back_to_default() {
		let _knobs = test_env::knobs_guard();
		let dir = tmp("emptied");
		let mut db = household(&dir);
		db.set_settings("john12", 0, [("media_limit".into(), json!(1000))].into())
			.unwrap();
		assert!(common::knobs::turned().contains_key(crate::knobs::EVERYONE));

		// The page's own shape: the map with the last claim ×'d off it.
		db.mod_knobs("john12", "", &crate::knobs::GroupSet {
			group: "everyone".into(),
			values: [(crate::knobs::EVERYONE.to_owned(), json!({}))].into(),
		})
		.unwrap();
		assert!(
			!common::knobs::turned().contains_key(crate::knobs::EVERYONE),
			"an empty map is not a turned row"
		);
		assert!(db.claims.is_empty(), "…and the mint path follows it");
	}

	/// **The one-time lift**: a box upgrading has its settings on the spine,
	/// where they lived before every service needed to read one. The first
	/// boot that knows about knobs carries them into the one store and drops
	/// the rows, so nothing is read from two places and nothing is lost.
	#[test]
	fn an_upgrading_boxs_settings_are_carried_into_the_one_store_once() {
		let _knobs = test_env::knobs_guard();
		let dir = tmp("lift_knobs");
		// A pre-knobs box: the settings are config rows, as they were.
		{
			let mut db = household(&dir);
			let spine = db.spine().unwrap();
			spine.config_put("max_age", &3600usize).unwrap();
			spine
				.config_put::<BTreeMap<String, Value>>(
					"claims",
					&[("media_limit".to_owned(), json!(1000))].into(),
				)
				.unwrap();
			drop(spine);
			db.max_age = 3600;
		}

		let mut db = load(spine_at(&dir));
		assert_eq!(db.max_age, 3600, "off the config rows, for this one boot");
		db.lift_settings();
		db.read_settings();

		assert_eq!(
			common::knobs::secs(crate::knobs::LASTS),
			3600,
			"carried into the one store"
		);
		assert_eq!(
			common::knobs::value(crate::knobs::EVERYONE),
			json!({ "media_limit": 1000 })
		);
		let spine = db.spine().unwrap();
		assert_eq!(
			spine.config_get::<usize>("max_age"),
			None,
			"and dropped from the spine in the same breath"
		);
		assert_eq!(db.max_age, 3600, "the box did not lose its setting");

		// Idempotent: a second boot finds the rows gone and the store full,
		// and changes nothing.
		drop(spine);
		db.lift_settings();
		assert_eq!(common::knobs::secs(crate::knobs::LASTS), 3600);
	}

	/// …and a lift never overwrites a keeper who has already turned one
	/// here: they hold the newer answer, and undoing a save would be worse
	/// than leaving a stale row on the spine.
	#[test]
	fn a_lift_never_undoes_a_save() {
		let _knobs = test_env::knobs_guard();
		let dir = tmp("lift_saved");
		let mut db = household(&dir);
		db.set_settings("john12", 120, Default::default()).unwrap();
		// A stale row from before the store moved.
		db.spine()
			.unwrap()
			.config_put("max_age", &3600usize)
			.unwrap();
		db.max_age = 3600;

		db.lift_settings();
		assert_eq!(
			common::knobs::secs(crate::knobs::LASTS),
			120,
			"what the keeper turned, not what the spine remembered"
		);
	}
}
