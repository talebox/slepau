//! The spine (docs/persistence.md, migration step 1): redb is auth's
//! truth on disk, behind the *existing* [`DBAuth`] API — auth's
//! [`Schema`] over the generic core ([`common::spine`], proven by media).
//!
//! **The shape is write-through, and everything is precious.** Auth's
//! volume is tiny — logins, invites, the occasional role change — so every
//! commit is durable: the login that just got its cookie survives a
//! `kill -9` one millisecond later.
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
//! `claims` are the box's choices in `knobs.json`, beside the pool, not
//! fields frozen onto a blob by whichever binary wrote it. A value is a
//! row; the default is *no row*, so a retuned default reaches every box
//! nobody configured. `Data` carries neither, on disk or in a pool head:
//! the in-memory [`DBAuth`] holds them for the mint path, and a box
//! restored from the pool comes back on the code default ([`crate::knobs::materialize`]
//! brings a restored box's own choices back at boot, and the knob is a CLI
//! away).
//!
//! **Boot.** [`boot`] opens the spine beside the savefile. Initialized →
//! it is the truth and the savefile is ignored. Not yet → the recovery
//! ladder (savefile, pool head) is read and imported in a single
//! transaction; a crash mid-import leaves no marker and the next boot
//! simply imports again. The ladder itself lives in
//! [`common::spine::boot::ladder`], envelope-aware — a checkpoint+ops
//! head folds by replay ([`DBAuth::apply`]).

use std::{
	collections::{BTreeMap, BTreeSet},
	path::{Path, PathBuf},
	sync::{Arc, RwLock},
};

use common::{
	conf::Conf,
	knobs::Scope,
	spine::{
		Schema,
		facts::{Fact, FactKey, Fold},
		json,
	},
	utils::LockRecover,
};
use log::info;
use pool::head::Marks;
use redb::{ReadTransaction, ReadableTableMetadata, TableDefinition, WriteTransaction};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
	DBAuth,
	data::DBAuthData,
	invite::{Claim, Invite, InviteId, InviteKind},
	node::Join,
};
use crate::user::{Device, Session, User};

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
/// `register key → KnobRow` (JSON) — one row per `(scope, name)`, the fold's
/// cache of the knob facts: a set value or its tombstone. Box-scoped rows
/// live here too — this box folds its own; they are withheld from every
/// union cargo by [`Stamped::crosses`].
const KNOBS: TableDefinition<&str, &[u8]> = TableDefinition::new("knobs");

/// Where the spine lives: [`common::home::spine`], i.e.
/// `<home>/auth.spine.redb` — flat in the box's home, where the box's live
/// truth sits beside every other service's and the backup story is one line.
pub fn path(conf: &Conf) -> PathBuf { conf.spine_path.clone() }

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
	/// The knob registers this batch states — whole rows, a tombstone being
	/// one with `value: None`. Upserts by [`KnobRow::key`], so a set and a
	/// later unset are one slot, exactly as the fold treats them.
	pub knobs_put: Vec<KnobRow>,
}

impl Rows {
	/// The commonest batch: one person's record, whole.
	pub fn user(user: User) -> Self {
		Self {
			users_put: vec![user],
			..Default::default()
		}
	}

	/// `true` when this batch says nothing at all — what lets [`super::union`]
	/// skip a write-back of a fold that already matches the rows.
	pub(crate) fn is_empty(&self) -> bool {
		self.users_put.is_empty()
			&& self.users_del.is_empty()
			&& self.invites_put.is_empty()
			&& self.invites_del.is_empty()
			&& self.joins_put.is_empty()
			&& self.joins_del.is_empty()
			&& self.departed_put.is_empty()
			&& self.departed_del.is_empty()
			&& self.knobs_put.is_empty()
	}
}

// ── the knobs ───────────────────────────────────────────────────────────────

/// One knob register as the fold leaves it: the newest word about a
/// `(scope, name)`, with `value: None` the tombstone — *back to default*.
///
/// A box-scoped row folds here like any other and is materialized only by the
/// box it names (`crate::knobs::publish`). A secret never appears: a secret is
/// a file row and never a fact (`docs/family_services.md`, "knobs").
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct KnobRow {
	pub scope: Scope,
	pub name: String,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub value: Option<Value>,
}

impl KnobRow {
	/// The one key this register lives under, in the knobs table and any map:
	/// [`Scope::key`].
	pub fn key(&self) -> String { self.scope.key(&self.name) }
}

/// **Auth's fold output**: the roster plus the knob registers.
///
/// The roster half is [`DBAuthData`] **flattened**, so the JSON a savefile,
/// a pool head's checkpoint or `spine cat` carries spells the roster flat
/// and picks up `knobs` only when there are registers to carry.
#[derive(Serialize, Deserialize, Default)]
pub struct AuthData {
	#[serde(flatten)]
	pub roster: DBAuthData,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub knobs: Vec<KnobRow>,
	/// The ordering keys a fold over this Data needs — see [`Witness`]. The
	/// rows never carry it ([`AuthSchema::import`]/[`AuthSchema::export`]
	/// ignore it), so a savefile and a head keep their exact spelling;
	/// the seal lane's base does, because only the base folds over itself.
	#[serde(default, skip_serializing_if = "Witness::is_empty")]
	pub witness: Witness,
}

/// **What a base-aware fold needs and the roster cannot carry**: the
/// ordering keys behind every decision `fold_auth` makes. A base is the
/// fold of a prefix, and a tail folded over it must land exactly where the
/// whole log's walk would — which facts won each per-field race, which
/// raised the revocation watermark and when, whether a link's newest word
/// was a record or a tombstone, who claimed first.
///
/// It is a summary, not a second log: per user the newest writer of each
/// field (with the record it carried), the watermark-raise step function,
/// and the aliveness orders; per invite the newest link order and every
/// claimant's min/latest with their values; the closed ids; the knob
/// orders. The property test
/// (`fold_over_is_the_fold_of_prefix_and_tail`) is the gate.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Witness {
	users: BTreeMap<String, UserWitness>,
	invites: BTreeMap<u32, InviteWitness>,
	closed: BTreeSet<u32>,
	knobs: BTreeMap<String, Order>,
}

impl Witness {
	fn is_empty(&self) -> bool {
		self.users.is_empty()
			&& self.invites.is_empty()
			&& self.closed.is_empty()
			&& self.knobs.is_empty()
	}
}

/// One person's ordering keys, whole enough to fold a tail over.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct UserWitness {
	/// The record the base's facts left — kept for a departed name too, so
	/// a later reclaim folds over the same fields. `revoked_at` here is the
	/// max-merged watermark; the fields below are the winners' values.
	record: User,
	newest_record: Option<Order>,
	newest_tombstone: Option<Order>,
	deleted_at: Option<u64>,
	/// The newest fact of each [`Fields`] group, with the record it carried:
	/// a tail fact's field write resolves against the winner of that field.
	groups: BTreeMap<Fields, GroupWriter>,
	/// Every raise of the revocation watermark, in order — the step
	/// function a tail fact's own raise is judged against. Each carries the
	/// sessions and devices its clear wrote.
	raises: Vec<RaiseEvent>,
}

impl Default for UserWitness {
	fn default() -> Self {
		Self {
			record: User::blank(""),
			newest_record: None,
			newest_tombstone: None,
			deleted_at: None,
			groups: BTreeMap::new(),
			raises: Vec::new(),
		}
	}
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct GroupWriter {
	order: Order,
	record: User,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct RaiseEvent {
	order: Order,
	value: u64,
	sessions: Vec<Session>,
	devices: Vec<Device>,
}

/// One invite's ordering keys: the newest word about the link itself, and
/// per claimant the earliest and latest claim (the earliest claimant wins,
/// their latest word is the value).
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct InviteWitness {
	/// `(order, the invite it carried)` — `None` is a tombstone, a delete or
	/// a prune.
	newest: Option<(Order, Option<Box<Invite>>)>,
	claims: BTreeMap<String, ClaimWitness>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ClaimWitness {
	first: Order,
	latest: Order,
	claim: Claim,
	join: Option<Box<Join>>,
}

/// The fields one fact writes of a person — the fields its op kind owns. A field
/// a fact does not own is left at whatever a lower-key fact said, and
/// `revoked_at` is owned by nobody: it is max-merged from every fact, so a
/// revocation can only ever grow.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Fields {
	/// Every field: a creation, a reclaim, or the record an invite redeemed.
	All,
	/// The admin door's fields — `UserSet`'s four.
	Mod,
	/// A member editing their own whitelisted claims.
	Claims,
	Pass,
	Sessions,
	Devices,
	/// A revocation clears tokens and devices, and raises the watermark.
	Revoke,
}

/// One field of a record, as the fold resolves them one by one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
	Pass,
	Active,
	Role,
	Claims,
	Sessions,
	Devices,
}

/// The fields one op kind writes, or `None` for an op that touches no
/// person.
fn fields_of(op: &Op) -> Option<(&User, Fields)> {
	Some(match op {
		Op::UserNew { user } | Op::NameReclaim { user } => (user, Fields::All),
		Op::InviteClaim {
			user: Some(user), ..
		} => (user, Fields::All),
		Op::UserMod { user } => (user, Fields::Mod),
		Op::UserSelfMod { user } => (user, Fields::Claims),
		Op::PassReset { user } => (user, Fields::Pass),
		Op::SessionNew { user } => (user, Fields::Sessions),
		Op::Revoke { user } => (user, Fields::Revoke),
		Op::DeviceEnroll { user } => (user, Fields::Devices),
		_ => return None,
	})
}

/// Whether a group's write covers one field — `absorb_fields`'s table,
/// stated once so the fold and its witness cannot disagree.
fn owns(group: Fields, field: Field) -> bool {
	match field {
		Field::Pass => matches!(group, Fields::All | Fields::Mod | Fields::Pass),
		Field::Active | Field::Role => matches!(group, Fields::All | Fields::Mod),
		Field::Claims => matches!(group, Fields::All | Fields::Mod | Fields::Claims),
		Field::Sessions | Field::Devices => matches!(
			group,
			Fields::All | Fields::Sessions | Fields::Devices | Fields::Revoke
		),
	}
}

/// One field from a carried record onto the record being rebuilt.
fn copy_field(acc: &mut User, field: Field, carried: &User) {
	match field {
		Field::Pass => acc.set_pass_hash(carried.pass_hash()),
		Field::Active => acc.active = carried.active,
		Field::Role => acc.role = carried.role,
		Field::Claims => acc.claims = carried.claims.clone(),
		Field::Sessions => acc.sessions = carried.sessions.clone(),
		Field::Devices => acc.devices = carried.devices.clone(),
	}
}

/// One fact's place in the order two replicas fold in: its counter, its
/// author, and its id — the doc's `(counter, author)` with the id as the
/// final tie-break (two boxes can mint the same counter for the same
/// author).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Order {
	counter: u64,
	author: String,
	op: String,
}

impl Order {
	/// A base row whose witness predates this shape: everything real beats it.
	fn zero() -> Self {
		Self {
			counter: 0,
			author: String::new(),
			op: String::new(),
		}
	}
}

fn order(fact: &Fact<Stamped>) -> Order {
	Order {
		counter: fact.op.counter,
		author: fact.author.clone(),
		op: AuthSchema::op_id(&fact.op),
	}
}

/// The roster half into a DB; the knob rows are the spine's to materialize
/// (`crate::knobs::publish`), not the in-memory roster's.
impl From<AuthData> for DBAuth {
	fn from(value: AuthData) -> Self { DBAuth::from(value.roster) }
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
	/// **The box settings a keeper saved** — the audit entry, not the
	/// store: the values live in `knobs.json` (law 4), and the fold lands
	/// nothing from this op.
	SettingsSet {
		max_age: usize,
		claims: BTreeMap<String, Value>,
	},
	/// **A knob turned.** `scope` says which box the row is for: a `Family`
	/// register every member folds, or a `Box` row that folds here and
	/// materializes only in the file it names. LWW per `(scope, name)`,
	/// ordered by [`Stamped::counter`]; a secret is never this op.
	KnobSet {
		scope: Scope,
		name: String,
		value: Value,
	},
	/// **Back to default**: the row goes, a tombstone that beats anything
	/// older and is beaten by a newer set — a knob is a row only while it is
	/// turned (docs/persistence.md, law 4).
	KnobUnset {
		scope: Scope,
		name: String,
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
	/// **A link redeemed (W6).** Not a burn: the invite's post-state carries
	/// the [`Claim`] the redemption named, the person is the member it left
	/// behind, and the join is the booking a box made. The claim is a
	/// register — the earliest claimant wins by `(counter, author)` — so a
	/// second claimant loses to the one the secret already names. Closed by
	/// [`Op::JoinDel`], which is both the decline and the after-approval
	/// cleanup.
	InviteClaim {
		invite: Box<Invite>,
		/// A person redeemed: the member it created or re-passworded.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		user: Option<Box<User>>,
		/// A box redeemed: the join it booked.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		join: Option<Box<Join>>,
	},
	NodeInviteNew {
		invite: Box<Invite>,
	},
	NodeInviteDel {
		id: InviteId,
	},
	/// A join closed: a human declined it, or the approval signed it in.
	/// The register it claimed closes with it — the link is spent either way.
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

/// **One fact's counter, beside its body.**
///
/// The roster's fold orders writers by `(counter, author)`, and the counter
/// is the author's own: the ordinal of the fact in the sequence *they*
/// minted, never a wall clock and never an arrival order. A box derives its
/// next counter from every fact of that author its log already holds
/// ([`Spine::next_counter`]), so a write made after seeing a peer's fact
/// sorts after it, and two boxes that wrote concurrently tie — broken by the
/// author's name, then by the fact's own id.
///
/// **The body is flattened**, so the JSON an entry has always been keeps its
/// spelling: `op` is the tag and the body sits beside it at the top level.
///
/// **An entry written before counters existed reads at zero, not as an
/// error.** The counter arrived with the fold, and every op-log row a box
/// wrote before that is still its own audit truth — a missing key means
/// "a fact from before this author had an ordinal", which sorts first among
/// that author's facts and is told from them by author and [`Fold::op_id`],
/// exactly the order the release that wrote it folded in. Refusing it made a
/// healthy box's op-log unreadable to the build that replaced the one that
/// wrote it.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Stamped {
	/// The author's ordinal for this fact; `0` on a fact written before the
	/// ordinal existed (see above).
	#[serde(default)]
	pub counter: u64,
	#[serde(flatten)]
	pub op: Op,
}

impl Stamped {
	pub fn new(counter: u64, op: Op) -> Self { Self { counter, op } }

	/// **May this fact leave the box on a union cargo?**
	///
	/// This is the sender's half of the box-local rule, and it is applied in
	/// exactly one place: [`DBAuth::union_held`] and [`DBAuth::union_cargo`]
	/// (`super::union`) are the only shapes auth's union face can be built
	/// from, and both run every fact through here. A new op that belongs to
	/// one box adds its arm *beside the variant it withholds* — there is no
	/// other door to a cargo to remember.
	///
	/// Two kinds are withheld:
	///
	/// - **A box-scoped knob** is this box's own row; it folds and
	///   materializes here and goes nowhere.
	/// - **A secret**, whatever scope claims it: facts are plaintext at rest
	///   on every member box, and the page's "the value only ever leaves this
	///   box" cannot survive that. The door refuses to mint one; this is the
	///   second lock.
	pub fn crosses(&self) -> bool {
		match &self.op {
			Op::KnobSet {
				scope: Scope::Box { .. },
				..
			}
			| Op::KnobUnset {
				scope: Scope::Box { .. },
				..
			} => false,
			Op::KnobSet { name, value, .. } => !secret(name, Some(value)),
			Op::KnobUnset { name, .. } => !secret(name, None),
			_ => true,
		}
	}
}

/// **Auth's fact lane** (`docs/replication.md`, "Identity under
/// replication"): the roster as a set of facts, folded the same on every
/// box.
///
/// The fold is a pure function of the set — no wall clock, no arrival
/// order, no local history. Where a fact's own kind is the field it owns
/// (`UserMod` writes the admin's fields, `SessionNew` the sessions, a
/// `Revoke` the watermark), the fold applies exactly those fields, last
/// writer per field by `(counter, author, op_id)`.
///
/// **[`Fold::fold_over`] is exact**: the Data carries a [`Witness`] of the
/// ordering keys a tail needs, the property test is the gate, and the seal
/// lane only installs a base it can fold (a checkpoint's trim drops facts
/// only inside one).
impl Fold for AuthSchema {
	/// A fact is named by its canonical bytes, hashed — stable across every
	/// replica, and distinct per fact even when two boxes mint the same
	/// counter for one author (a counter alone would collapse them into one
	/// id).
	fn op_id(op: &Stamped) -> String {
		blake3::hash(&serde_json::to_vec(op).expect("an op is JSON"))
			.to_hex()
			.to_string()
	}

	fn fold(facts: &[Fact<Stamped>]) -> AuthData {
		fold_seeded(&AuthData::default(), facts)
	}

	fn fold_over(base: &AuthData, tail: &[Fact<Stamped>]) -> Option<AuthData> {
		Some(fold_seeded(base, tail))
	}
}

/// The per-user half of a base, and what a tail folds onto it.
impl UserWitness {
	/// One record fact onto the summary: max-merge the watermark, and keep
	/// the newest fact of its group — [`absorb_fields`]'s table, with the
	/// carried record kept whole so fields resolve one by one later.
	fn absorb(&mut self, order: Order, op: &Op) {
		let Some((carried, group)) = fields_of(op) else {
			return;
		};
		self.record.revoked_at = self.record.revoked_at.max(carried.revoked_at);
		let newer = self
			.groups
			.get(&group)
			.is_none_or(|held| order > held.order);
		if newer {
			self.groups.insert(group, GroupWriter {
				order,
				record: carried.clone(),
			});
		}
	}

	/// Folds one person's tail facts in, in `(counter, author, op_id)`
	/// order — the summary's half of the merged walk.
	fn merge_tail(&mut self, tail: &[(Order, &Fact<Stamped>)]) {
		// The base's raise step function, walked alongside: at any tail
		// order the running watermark is the last base raise below it, then
		// the tail's own.
		let mut cursor = 0usize;
		let mut running = 0u64;
		let mut raised: Vec<RaiseEvent> = Vec::new();
		for (order, fact) in tail {
			while let Some(event) = self.raises.get(cursor) {
				if event.order >= *order {
					break;
				}
				running = running.max(event.value);
				cursor += 1;
			}
			match &fact.op.op {
				Op::UserDel { at, .. } => {
					self.deleted_at = Some(self.deleted_at.map_or(*at, |v| v.max(*at)));
					if self.newest_tombstone.as_ref().is_none_or(|t| order > t) {
						self.newest_tombstone = Some(order.clone());
					}
				},
				op => {
					if self.newest_record.as_ref().is_none_or(|n| order > n) {
						self.newest_record = Some(order.clone());
					}
					self.absorb(order.clone(), op);
					if let Some((carried, _)) = fields_of(op)
						&& carried.revoked_at > running
					{
						running = carried.revoked_at;
						raised.push(RaiseEvent {
							order: order.clone(),
							value: carried.revoked_at,
							sessions: carried.sessions.clone(),
							devices: carried.devices.clone(),
						});
					}
				},
			}
		}
		// A base raise is active in the merged walk unless a tail fact before
		// it already carried as much: that tail fact raised the running max
		// past the base's step, so the step never happens.
		let mut active: Vec<RaiseEvent> = self
			.raises
			.iter()
			.filter(|event| {
				!tail.iter().any(|(order, fact)| {
					order < &event.order
						&& fields_of(&fact.op.op)
							.is_some_and(|(carried, _)| carried.revoked_at >= event.value)
				})
			})
			.cloned()
			.collect();
		active.extend(raised);
		active.sort_by(|a, b| a.order.cmp(&b.order));
		self.raises = active;
	}

	/// The newest group writer of one field, if any.
	fn best(&self, field: Field) -> Option<&GroupWriter> {
		self
			.groups
			.iter()
			.filter(|(group, _)| owns(**group, field))
			.map(|(_, writer)| writer)
			.max_by(|a, b| a.order.cmp(&b.order))
	}

	/// The record this summary folds to: per field, the value carried by the
	/// highest-order writer — a group fact, or a watermark raise (which
	/// clears sessions and devices whatever kind it is).
	fn resolve(&self, name: &str) -> User {
		let mut record = User::blank(name);
		record.revoked_at = self.record.revoked_at;
		for field in [Field::Pass, Field::Active, Field::Role, Field::Claims] {
			if let Some(writer) = self.best(field) {
				copy_field(&mut record, field, &writer.record);
			}
		}
		for field in [Field::Sessions, Field::Devices] {
			let group = self.best(field);
			let event = self.raises.last();
			let raised = match (group, event) {
				(Some(writer), Some(event)) => event.order > writer.order,
				(None, Some(_)) => true,
				_ => false,
			};
			if raised {
				if let Some(event) = event {
					if field == Field::Sessions {
						record.sessions = event.sessions.clone();
					} else {
						record.devices = event.devices.clone();
					}
				}
			} else if let Some(writer) = group {
				copy_field(&mut record, field, &writer.record);
			}
		}
		record
	}
}

/// **The fold itself** — the set of facts to state, with no dependence on
/// arrival order, wall time or local history (`docs/replication.md`).
///
/// For each person: a tombstone (`UserDel`) wins over every fact older than
/// it; a newer record fact revives the name (that is what `NameReclaim`
/// is), and every fact's `revoked_at` is max-merged so the watermark only
/// grows. For each invite: the newest fact decides whether the link lives,
/// and its claim is the earliest claimant — one link, one name. A join is
/// the winning claim's booking, unless a [`Op::JoinDel`] closed the
/// register. A `JoinDel` cannot be undone by a later claim: the declined (or
/// already-signed-in) claimant is still the earliest, so no later claimant
/// can win, and a re-post earns a sentence rather than a booking.
///
/// The per-user fields are the winners of their per-field races — the same
/// state a walk in `(counter, author, op_id)` order leaves, stated so a
/// base can hold it.
pub fn fold_auth(facts: &[Fact<Stamped>]) -> DBAuthData {
	fold_seeded(&AuthData::default(), facts).roster
}

/// [`fold_auth`] seeded with a base: the witness is the ordering keys of
/// everything the base folded, and the answer carries the witness a later
/// tail needs. The property test is the gate on exactness.
pub fn fold_seeded(base: &AuthData, facts: &[Fact<Stamped>]) -> AuthData {
	let (roster, mut witness) = fold_roster(&base.roster, &base.witness, facts);
	let (knobs, orders) = fold_knob_rows(&base.knobs, &base.witness.knobs, facts);
	witness.knobs = orders;
	AuthData {
		roster,
		knobs,
		witness,
	}
}

/// The roster half of [`fold_seeded`], witness included.
fn fold_roster(
	base: &DBAuthData,
	witness: &Witness,
	facts: &[Fact<Stamped>],
) -> (DBAuthData, Witness) {
	let mut data = DBAuthData {
		departed: base.departed.clone(),
		..Default::default()
	};

	// ── people ──
	let mut tail: BTreeMap<&str, Vec<(Order, &Fact<Stamped>)>> = BTreeMap::new();
	for fact in facts {
		let name = match &fact.op.op {
			// A tombstone touches the person without carrying a record.
			Op::UserDel { user, .. } => Some(user.as_str()),
			op => fields_of(op).map(|(user, _)| user.user.as_str()),
		};
		if let Some(name) = name {
			tail.entry(name).or_default().push((order(fact), fact));
		}
	}
	let mut names: BTreeSet<String> = witness.users.keys().cloned().collect();
	names.extend(base.users.iter().map(|user| user.user.clone()));
	names.extend(base.departed.keys().cloned());
	names.extend(tail.keys().map(|name| (*name).to_owned()));

	let mut users: BTreeMap<String, UserWitness> = BTreeMap::new();
	let mut kept: Vec<User> = Vec::new();
	for name in names {
		let mut person = witness.users.get(&name).cloned().unwrap_or_default();
		if person.record.user.is_empty() {
			// A base whose witness predates this shape: stand the roster
			// row up as the record, with no ordering keys to offer.
			person.record = base
				.users
				.iter()
				.find(|user| user.user == name)
				.cloned()
				.unwrap_or_else(|| User::blank(&name));
		}
		if let Some(mut said) = tail.remove(name.as_str()) {
			// `merge_tail` is a walk, not a max: it needs the order the full
			// fold's walk would use.
			said.sort_by(|a, b| a.0.cmp(&b.0));
			person.merge_tail(&said);
		}
		let alive = match (&person.newest_record, &person.newest_tombstone) {
			(Some(record), Some(tombstone)) => record > tombstone,
			(Some(_), None) => true,
			_ => false,
		};
		if alive {
			kept.push(person.resolve(&name));
			data.departed.remove(&name);
		} else if let Some(at) = person.deleted_at {
			data.departed.insert(name.clone(), at);
		}
		users.insert(name, person);
	}
	data.users = kept;

	// ── invites ──
	// The link's own life: insert, tombstone, prune — newest fact wins per
	// id. A claim is *not* a tombstone (W6): the pending fact stays, and the
	// claim is what changed.
	let mut links = witness.invites.clone();
	let mut closed = witness.closed.clone();
	for fact in facts {
		let order = order(fact);
		match &fact.op.op {
			Op::InviteNew { invite } | Op::NodeInviteNew { invite } => {
				link(&mut links, invite.id.inner(), order, Some(invite.clone()));
			},
			Op::InviteDel { id } | Op::NodeInviteDel { id } => {
				link(&mut links, id.inner(), order, None);
			},
			Op::InvitePrune { ids } => {
				for id in ids {
					link(&mut links, id.inner(), order.clone(), None);
				}
			},
			Op::InviteClaim { invite, join, .. } => {
				// Grouped by claimant; the earliest claimant wins by
				// `(counter, author, op)`, and that claimant's newest fact is
				// the value — a box re-claiming with a newer address updates
				// itself, never loses to itself.
				let Some(claim) = &invite.claim else { continue };
				let held = links.entry(invite.id.inner()).or_default();
				match held.claims.get_mut(claim.by.as_str()) {
					Some(said) => {
						if order < said.first {
							said.first = order.clone();
						}
						if order > said.latest {
							said.latest = order.clone();
							said.claim = claim.clone();
							said.join = join.clone();
						}
					},
					None => {
						held.claims.insert(claim.by.clone(), ClaimWitness {
							first: order.clone(),
							latest: order,
							claim: claim.clone(),
							join: join.clone(),
						});
					},
				}
			},
			Op::JoinDel { id } => {
				closed.insert(id.inner());
			},
			_ => {},
		}
	}
	// One winner per link: the earliest claimant, with that claimant's
	// newest word.
	for (id, held) in &links {
		if let Some((_, Some(invite))) = &held.newest {
			let mut row = (**invite).clone();
			if let Some((_, winner)) = winner(&held.claims) {
				let mut claim = winner.claim.clone();
				claim.declined = closed.contains(id);
				row.claim = Some(claim);
			}
			data.invites.push(row);
		}
	}
	// The winning claim's booking, unless the register was closed. Nothing
	// else is a join: a claim names the link, so a second claimant's booking
	// loses with it.
	for (id, held) in &links {
		if closed.contains(id) {
			continue;
		}
		if let Some((_, winner)) = winner(&held.claims)
			&& let Some(join) = &winner.join
		{
			data.joins.push((**join).clone());
		}
	}

	// The box settings are `knobs.json`'s (law 4): a `SettingsSet` fact is
	// the audit entry for a save, never a value this fold lands.
	(data, Witness {
		users,
		invites: links,
		closed,
		knobs: BTreeMap::new(),
	})
}

/// The newest word about one link: a record (`Some`) or a tombstone
/// (`None`), whichever order is later.
fn link(
	links: &mut BTreeMap<u32, InviteWitness>,
	id: u32,
	order: Order,
	invite: Option<Box<Invite>>,
) {
	let held = links.entry(id).or_default();
	if held.newest.as_ref().is_none_or(|(o, _)| order > *o) {
		held.newest = Some((order, invite));
	}
}

/// The earliest claimant of one link — the winner, whose latest word is the
/// value.
fn winner(claims: &BTreeMap<String, ClaimWitness>) -> Option<(&str, &ClaimWitness)> {
	claims
		.iter()
		.min_by(|a, b| a.1.first.cmp(&b.1.first))
		.map(|(by, said)| (by.as_str(), said))
}

/// **The knob fold**: one register per `(scope, name)`, the newest fact by
/// `(counter, author, op_id)` — LWW, with a `KnobUnset` a tombstone that
/// beats what it is newer than (`docs/replication.md` step 6). Rows of every
/// scope fold here; which of them may travel is [`Stamped::crosses`]'s
/// question, and which of them land in a file is the materializer's.
///
/// A secret is skipped whatever claims it: facts are plaintext at rest on
/// every box, so the one value that must never leave its box never becomes a
/// register — not even from a hand-built op.
pub fn fold_knobs(facts: &[Fact<Stamped>]) -> Vec<KnobRow> {
	fold_knob_rows(&[], &BTreeMap::new(), facts).0
}

/// [`fold_knobs`] seeded with a base's rows and their ordering keys.
fn fold_knob_rows(
	base: &[KnobRow],
	orders: &BTreeMap<String, Order>,
	facts: &[Fact<Stamped>],
) -> (Vec<KnobRow>, BTreeMap<String, Order>) {
	let mut registers: BTreeMap<(Scope, String), (Order, Option<Value>)> = BTreeMap::new();
	for row in base {
		let order = orders.get(&row.key()).cloned().unwrap_or_else(Order::zero);
		registers.insert(
			(row.scope.clone(), row.name.clone()),
			(order, row.value.clone()),
		);
	}
	for fact in facts {
		let (scope, name, value) = match &fact.op.op {
			Op::KnobSet { scope, name, value } => (scope, name, Some(value.clone())),
			Op::KnobUnset { scope, name } => (scope, name, None),
			_ => continue,
		};
		if secret(name, value.as_ref()) {
			continue;
		}
		let order = order(fact);
		let held = registers
			.entry((scope.clone(), name.clone()))
			.or_insert_with(|| (order.clone(), value.clone()));
		if order > held.0 {
			*held = (order, value);
		}
	}
	let orders = registers
		.iter()
		.map(|((scope, name), (order, _))| {
			(
				KnobRow {
					scope: scope.clone(),
					name: name.clone(),
					value: None,
				}
				.key(),
				order.clone(),
			)
		})
		.collect();
	let rows = registers
		.into_iter()
		.map(|((scope, name), (_, value))| KnobRow { scope, name, value })
		.collect();
	(rows, orders)
}

/// Whether a knob's value may never fold into a register — the write a peer
/// would read in plaintext, and the thing no hand-built op may smuggle in.
///
/// A `secret` kind is one, whatever it says; **and so is a catalogue holding a
/// row's bearer token** (`common::models::holds_a_key`), which is the same
/// promise wearing a list.
fn secret(name: &str, value: Option<&Value>) -> bool {
	common::knobs::schema()
		.of(name)
		.is_some_and(|knob| knob.kind.is_secret())
		|| value.is_some_and(common::models::holds_a_key)
}

/// **The facts this box offers a peer** — its whole log minus the rows that
/// are this box's own ([`Stamped::crosses`]).
///
/// This is the one source [`DBAuth::union_held`] and [`DBAuth::union_cargo`]
/// build from, and the relay has no other way to name a union shape — so a
/// box-scoped row or a secret is withheld by construction at the only door a
/// cargo has.
pub fn union_facts(spine: &Spine) -> Vec<Fact<Stamped>> {
	spine
		.facts()
		.into_iter()
		.filter(|fact| fact.op.crosses())
		.collect()
}

impl DBAuth {
	/// The write-through: one durable transaction of row changes plus
	/// their ops. A no-op without a spine — the unit tests' DBAuth, and
	/// the CLI's before a spine has been imported.
	///
	/// **Every op is stamped with the author's next counter here** — the
	/// one place a fact is minted, so no caller has to remember to. The
	/// counter is the spine's own ([`Spine::next_counter`]: one above every
	/// fact of that author this log holds). Facts adopted from a peer keep
	/// the counter their author gave them ([`DBAuth::absorb_facts`]); this
	/// only numbers what *this* box writes.
	pub(crate) fn commit(&self, rows: Rows, ops: Vec<Op>, actor: &str) {
		if let Some(spine) = &self.spine {
			let mut counter = spine.next_counter(actor);
			let stamped: Vec<Stamped> = ops
				.into_iter()
				.map(|op| {
					let stamped = Stamped::new(counter, op);
					counter += 1;
					stamped
				})
				.collect();
			spine.commit(rows, stamped, actor, true);
		}
	}

	/// **Mints one fact from this box**, rows and all — the smallest public
	/// door that authors a fact without a ceremony around it. The replica
	/// lanes and the tests use it where a door's method would also publish
	/// the process-wide projections (a revocation, a device registry) that
	/// those callers don't want.
	pub fn commit_op(&self, rows: Rows, op: Op, actor: &str) -> Vec<u64> {
		let Some(spine) = &self.spine else {
			return Vec::new();
		};
		let counter = spine.next_counter(actor);
		spine.commit(rows, vec![Stamped::new(counter, op)], actor, true)
	}

	/// **Turns one knob register** — the fact, and the row its fold will
	/// cache, in one durable commit. `value: None` is *back to default*: a
	/// tombstone, not an absence.
	///
	/// The scope decides where the fact may go: a `Family` register rides the
	/// union, a `Box` row ([`Stamped::crosses`]) never does. **A secret is
	/// refused here**: it is a file row and never a fact, because facts are
	/// plaintext at rest on every member box — and a catalogue holding a row's
	/// key is refused with it. The settings door still saves the file directly
	/// while scope reaches the page; this is the write both paths will share.
	pub fn turn_knob(&self, keeper: &str, scope: Scope, name: &str, value: Option<Value>) {
		if secret(name, value.as_ref()) {
			return;
		}
		let row = KnobRow {
			scope: scope.clone(),
			name: name.to_owned(),
			value: value.clone(),
		};
		let op = match value {
			Some(value) => Op::KnobSet {
				scope,
				name: name.to_owned(),
				value,
			},
			None => Op::KnobUnset {
				scope,
				name: name.to_owned(),
			},
		};
		self.commit(
			Rows {
				knobs_put: vec![row],
				..Default::default()
			},
			vec![op],
			keeper,
		);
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
			// Knob registers live in the spine's rows and this box's file,
			// not in this in-memory roster — there is nothing here to apply.
			Op::KnobSet { .. } | Op::KnobUnset { .. } => {},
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
			Op::InviteClaim { invite, user, join } => {
				self.invites.insert(invite.id, (**invite).clone());
				if let Some(user) = user {
					self.upsert_user(user);
				}
				if let Some(join) = join {
					self.joins.insert(join.id, (**join).clone());
				}
			},
			Op::JoinDel { id } => {
				self.joins.remove(id);
				if let Some(invite) = self.invites.get_mut(id)
					&& let Some(claim) = &mut invite.claim
				{
					claim.declined = true;
				}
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

/// **A table this build knows and the spine doesn't hold yet is empty.**
///
/// Every read below opens the tables *this* build writes. A spine written by
/// an older release holds only the tables that existed then — `knobs`
/// arrived with the settings fold — and one missing table used to fail the
/// whole read (`Table 'knobs' does not exist`), taking `spine auth ls`,
/// `... export` and, through [`load`], the box's own boot with it. A read
/// that finds no table has zero rows to read, which is what the older
/// release's write path left: the rows are absent, not hidden, and the
/// knob's default is what a box nobody configured runs on anyway.
///
/// This is the same thing redb means on the write side: `open_table` in a
/// write transaction *creates* what isn't there ([`AuthSchema::apply_rows`]
/// and [`AuthSchema::import`] both rely on it), so a box that upgrades in
/// place grows the table on its first commit and this stays a read-side
/// rule.
fn table_or_empty<K, V>(
	txn: &ReadTransaction,
	def: TableDefinition<K, V>,
) -> Result<Option<redb::ReadOnlyTable<K, V>>, String>
where
	K: redb::Key + 'static,
	V: redb::Value + 'static,
{
	match txn.open_table(def) {
		Ok(table) => Ok(Some(table)),
		Err(redb::TableError::TableDoesNotExist(_)) => Ok(None),
		Err(e) => Err(e.to_string()),
	}
}

/// [`AuthSchema::table_len`] for one table: its rows, `0` when the table
/// isn't there ([`table_or_empty`]) — the row count an older release's
/// write path left behind.
fn row_count<K, V>(
	txn: &ReadTransaction,
	def: TableDefinition<K, V>,
) -> Result<u64, String>
where
	K: redb::Key + 'static,
	V: redb::Value + 'static,
{
	match table_or_empty(txn, def)? {
		Some(table) => table.len().map_err(|e| e.to_string()),
		None => Ok(0),
	}
}

/// Auth's [`Schema`]: five state tables, the roster ([`AuthData`]) plus
/// the knob registers, the [`Op`] vocabulary above.
pub struct AuthSchema;

impl Schema for AuthSchema {
	const SERVICE: &'static str = "auth";
	type Data = AuthData;
	type Op = Stamped;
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
		// The knob registers, by their one key: a tombstone is a row too
		// (`value: None`), so *back to default* survives a reboot as the
		// fact it is rather than as an absence.
		let mut knobs = txn.open_table(KNOBS).map_err(|e| err(&e))?;
		for row in &rows.knobs_put {
			let key = row.key();
			knobs
				.insert(key.as_str(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		Ok(())
	}

	/// The one-time import: every state table written from the ladder's
	/// data, counts verified before returning. A count that doesn't
	/// match aborts the whole transaction — no marker, nothing
	/// half-adopted, the savefile intact.
	fn import(txn: &WriteTransaction, full: &AuthData) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let data = &full.roster;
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
		let mut knobs = txn.open_table(KNOBS).map_err(|e| err(&e))?;
		for row in &full.knobs {
			let key = row.key();
			knobs
				.insert(key.as_str(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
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
			("knobs", knobs.len().map_err(|e| err(&e))?, full.knobs.len()),
		];
		for (table, got, expected) in verify {
			if got != expected as u64 {
				return Err(format!(
					"The import lost rows: {table} holds {got}, the ladder said {expected}."
				));
			}
		}
		Ok(())
	}

	/// Everything back out, savefile-shaped — one range scan per table.
	/// `DBAuth::from` then rebuilds exactly as a savefile load always has;
	/// the knob rows are the file's to materialize (`crate::knobs::publish`).
	///
	/// A table this build knows and the spine doesn't hold is read as empty
	/// ([`table_or_empty`]), so the export of a spine written before that
	/// table existed is the record it always was — and the box that reads it
	/// boots.
	fn export(txn: &ReadTransaction) -> Result<AuthData, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		// The version this build writes: `DBAuth::from` refuses any other,
		// and a spine is this build's own.
		let mut data = DBAuthData::default();

		if let Some(users) = table_or_empty(txn, USERS)? {
			for row in users.range::<&str>(..).map_err(|e| err(&e))? {
				let (_, v) = row.map_err(|e| err(&e))?;
				data
					.users
					.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
			}
		}
		if let Some(invites) = table_or_empty(txn, INVITES)? {
			for row in invites.range::<u32>(..).map_err(|e| err(&e))? {
				let (_, v) = row.map_err(|e| err(&e))?;
				data
					.invites
					.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
			}
		}
		if let Some(joins) = table_or_empty(txn, JOINS)? {
			for row in joins.range::<u32>(..).map_err(|e| err(&e))? {
				let (_, v) = row.map_err(|e| err(&e))?;
				data
					.joins
					.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
			}
		}
		if let Some(departed) = table_or_empty(txn, DEPARTED)? {
			for row in departed.range::<&str>(..).map_err(|e| err(&e))? {
				let (k, v) = row.map_err(|e| err(&e))?;
				data.departed.insert(k.value().to_owned(), v.value());
			}
		}
		let mut knobs: Vec<KnobRow> = Vec::new();
		if let Some(table) = table_or_empty(txn, KNOBS)? {
			for row in table.range::<&str>(..).map_err(|e| err(&e))? {
				let (_, v) = row.map_err(|e| err(&e))?;
				knobs.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
			}
		}
		knobs.sort_by(|a, b| (&a.scope, &a.name).cmp(&(&b.scope, &b.name)));
		Ok(AuthData {
			roster: data,
			knobs,
			witness: Default::default(),
		})
	}

	fn tables() -> &'static [&'static str] {
		&["users", "invites", "joins", "departed", "knobs"]
	}

	/// A table this build knows and the spine doesn't hold counts as empty
	/// ([`row_count`]): `spine auth ls` shows it at `0` rather than refusing
	/// the whole list, which is what an in-place upgrade of an older box's
	/// spine asks for.
	fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		match name {
			"users" => row_count(txn, USERS),
			"invites" => row_count(txn, INVITES),
			"joins" => row_count(txn, JOINS),
			"departed" => row_count(txn, DEPARTED),
			"knobs" => row_count(txn, KNOBS),
			_ => Err(format!("auth has no table named '{name}'")),
		}
	}

	/// `cat <id>`: a person by name, else an invite or join by its quint —
	/// the things a human asks a stopped box about.
	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		if let Some(users) = table_or_empty(txn, USERS)?
			&& let Some(row) = users.get(id).map_err(|e| err(&e))?
		{
			return serde_json::from_slice(row.value())
				.map(Some)
				.map_err(|e| err(&e));
		}
		if let Ok(quint) = id.parse::<InviteId>() {
			if let Some(invites) = table_or_empty(txn, INVITES)?
				&& let Some(row) = invites.get(quint.inner()).map_err(|e| err(&e))?
			{
				return serde_json::from_slice(row.value())
					.map(Some)
					.map_err(|e| err(&e));
			}
			if let Some(joins) = table_or_empty(txn, JOINS)?
				&& let Some(row) = joins.get(quint.inner()).map_err(|e| err(&e))?
			{
				return serde_json::from_slice(row.value())
					.map(Some)
					.map_err(|e| err(&e));
			}
		}
		Ok(None)
	}
}

/// The whole spine as savefile-shaped JSON — a stopped box's state, the
/// CLI's break-glass export. Needs the box stopped: redb holds its file
/// exclusively.
pub fn export_json(path: &Path) -> Result<serde_json::Value, String> {
	common::spine::export_json::<AuthSchema>(path)
}

/// auth's boot: the spine when it's the truth, the recovery ladder
/// (savefile → pool head) imported once when it isn't.
pub fn boot(conf: &'static Conf) -> DBAuth {
	let path = path(conf);
	let spine = Spine::open(&path).unwrap_or_else(|e| {
		// An auth that can't open its truth must not serve and quietly
		// rebuild an empty world over it
		panic!("Couldn't open the spine at {path:?}: {e}");
	});
	// **The box key, when there is one**: from here every fact this spine
	// commits carries a proof, and an unsigned fact off a peer is refused.
	// Tests open keyless spines directly and stay as they were; a box with
	// no `<home>/node.k` stays keyless rather than inventing an identity the
	// fact lane doesn't own.
	if let Ok(key) = FactKey::load(&common::home::file("node.k")) {
		spine.sign_facts_with(key);
	}
	if spine.initialized() {
		load(spine)
	} else {
		let (mut db, knobs, marks) = ladder(conf);
		adopt_data(&mut db, spine, knobs, marks);
		// The savefile is imported and verified — set it aside rather than
		// delete it, so the pre-transplant original survives verbatim.
		common::spine::set_aside_savefile(&conf.db_path);
		db
	}
}

/// Second boot onward: the spine is the truth, loaded whole into the same
/// in-memory shape a load always built. `max_age`/`claims` are read from
/// `knobs.json` by the door (`crate::knobs`), never from here.
pub fn load(spine: Spine) -> DBAuth {
	let data = spine
		.export()
		.unwrap_or_else(|e| panic!("Couldn't read the spine back: {e}"));
	info!(
		"The spine is the truth: {} user(s), op-log at seq {}.",
		data.roster.users.len(),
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
	adopt_data(db, spine, Vec::new(), Marks::default());
}

/// [`adopt`] with the knob registers a pool head's checkpoint carried: they
/// ride into the spine's table with the roster, so a restored box's family
/// choices come back as facts. The roster is always the DB's own — in the
/// boot path the ladder's ops-since have already been applied to it.
///
/// **The import becomes facts, not just rows.** A row with no fact behind it
/// is a row this box's own union receiver deletes the first time it adopts a
/// peer's facts ([`DBAuth::absorb_facts`] rebuilds the in-memory DB from the
/// fold), so an imported roster would erase itself the moment the live
/// receiver ran. Every row the ladder carried gets the fact it should
/// always have had; a box that wrote its roster at a door has had those
/// facts all along.
///
/// **The head's marks are the last step.** A pool head advertises how far
/// each author was covered when it was sealed; the facts this import mints
/// are a fresh count, often lower than the head's. Seeding the difference
/// ([`Spine::seed_marks`]) keeps [`Spine::marks`] at least where the head
/// left it, so this box's own next seal is not refused as a rewind.
fn adopt_data(db: &mut DBAuth, spine: Spine, knobs: Vec<KnobRow>, marks: Marks) {
	let data = AuthData {
		roster: DBAuthData::from(&*db),
		knobs,
		witness: Default::default(),
	};
	spine
		.import(&data)
		.unwrap_or_else(|e| panic!("Couldn't import the ladder's data into the spine: {e}"));
	info!(
		"Imported the ladder's data into the spine ({} user(s), {} knob row(s), counts \
		 verified) — redb is the truth now.",
		db.users.len(),
		data.knobs.len()
	);
	db.spine = Some(Arc::new(spine));
	for (actor, ops) in import_ops(&data.roster) {
		db.commit(Rows::default(), ops, &actor);
	}
	if !marks.is_empty() {
		let spine = db.spine().expect("just attached the spine");
		spine
			.seed_marks(&marks)
			.unwrap_or_else(|e| panic!("Couldn't seed the restored marks: {e}"));
	}
}

/// The facts an imported roster never had, batched per author.
///
/// Users and tombstones are authored the way their doors author them today
/// (the empty actor, [`DBAuth::new_user`] and [`DBAuth::del_user`]); an
/// invite is its issuer's; a join is the joining box's. A join whose invite
/// is still on the roster claims *that* row — so the fold lands on the same
/// state the rows hold — while a join whose link is gone (deleted or pruned
/// since) gets a synthesized one: the secret is spent, so no hash can
/// verify, and the claim names the box the join already named.
fn import_ops(roster: &DBAuthData) -> Vec<(String, Vec<Op>)> {
	let mut batches: BTreeMap<String, Vec<Op>> = BTreeMap::new();
	let mut anyone = |actor: &str, op: Op| {
		batches.entry(actor.to_owned()).or_default().push(op);
	};
	for user in &roster.users {
		anyone("", Op::UserNew {
			user: Box::new(user.clone()),
		});
	}
	for (user, at) in &roster.departed {
		anyone("", Op::UserDel {
			user: user.clone(),
			at: *at,
		});
	}
	for invite in &roster.invites {
		let op = match invite.kind {
			InviteKind::Node => Op::NodeInviteNew {
				invite: Box::new(invite.clone()),
			},
			_ => Op::InviteNew {
				invite: Box::new(invite.clone()),
			},
		};
		anyone(&invite.issuer, op);
	}
	for join in &roster.joins {
		let held = roster.invites.iter().find(|i| i.id == join.id);
		let invite = match held {
			Some(invite) => invite.clone(),
			None => Invite {
				id: join.id,
				secret: String::new(),
				kind: InviteKind::Node,
				user: String::new(),
				claims: Default::default(),
				node: join.grant.clone(),
				issuer: join.issuer.clone(),
				created: join.at,
				expires: join.at,
				claim: Some(Claim {
					by: hex::encode(join.node_pk),
					at: join.at,
					declined: false,
				}),
			},
		};
		if held.is_none() {
			anyone(&join.name, Op::NodeInviteNew {
				invite: Box::new(invite.clone()),
			});
		}
		anyone(&join.name, Op::InviteClaim {
			invite: Box::new(invite),
			user: None,
			join: Some(Box::new(join.clone())),
		});
	}
	batches.into_iter().collect()
}

/// The recovery ladder ([`common::spine::boot::ladder`]), auth-shaped:
/// whatever Data it found folds into a [`DBAuth`], and an envelope head's
/// ops-since replay through [`DBAuth::apply`].
///
/// The knobs among the ops-since fold back over the checkpoint's rows — an
/// op that rode past the checkpoint is newer by construction, so it
/// supersedes a checkpoint register of the same key and no counter needs to
/// be carried on the row (`docs/persistence.md`, "Checkpoints, deltas, trim").
fn ladder(conf: &'static Conf) -> (DBAuth, Vec<KnobRow>, Marks) {
	let (data, ops, marks) = common::spine::boot::ladder_with_marks::<AuthSchema>(conf);
	let AuthData {
		roster, mut knobs, ..
	} = data;
	let mut db = DBAuth::from(roster);
	for entry in &ops {
		db.apply(&entry.op.op);
	}
	let tail: Vec<Fact<Stamped>> = ops
		.iter()
		.map(|entry| Fact::new(entry.actor.clone(), entry.op.clone()))
		.collect();
	merge_knobs(&mut knobs, &tail);
	(db, knobs, marks)
}

/// The checkpoint's knob rows with the ops-since folded over them: a key the
/// tail speaks for is the tail's newest word, and every other checkpoint row
/// stands.
fn merge_knobs(rows: &mut Vec<KnobRow>, tail: &[Fact<Stamped>]) {
	let later = fold_knobs(tail);
	if later.is_empty() {
		return;
	}
	let keys: std::collections::BTreeSet<String> = later.iter().map(KnobRow::key).collect();
	rows.retain(|row| !keys.contains(&row.key()));
	rows.extend(later);
	rows.sort_by(|a, b| (&a.scope, &a.name).cmp(&(&b.scope, &b.name)));
}

#[cfg(test)]
mod tests {
	use common::{spine::OpEntry, test_env::TmpDir, utils::get_secs};
	use serde_json::{Value, json};

	use super::*;
	use crate::{
		db::{
			MAX_AGE_DEFAULT,
			invite::{Invite, InviteKind, InviteSet, NodeGrant},
			node::{JoinRequest, NodeInviteSet},
		},
		test_env,
		user::{Role, Session, UserSet},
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

	/// The boot gate, in-crate: the ladder's find imports on first boot;
	/// the marker says redb is the truth; the second boot reads the spine
	/// and never the ladder again.
	#[test]
	fn a_first_boot_imports_once_then_the_spine_is_the_truth() {
		let _knobs = test_env::knobs_guard();
		let _revoked = test_env::revoked_guard();
		let _devices = test_env::devices_guard();
		let dir = tmp("import");

		// What the ladder finds on a box's first boot: people, a member
		// link, a booked node link, a tombstone.
		let mut found = DBAuth::default();
		found.new_user("john12", "john12", Role::Super).unwrap();
		found
			.new_user("grandma", "grandma's pass", Role::Member)
			.unwrap();
		found.new_invite("john12", InviteSet::default()).unwrap();
		let minted = found
			.new_node_invite("john12", NodeInviteSet {
				grant: NodeGrant {
					household: "south".into(),
					..Default::default()
				},
				max_age: 0,
			})
			.unwrap();
		found
			.redeem_node_invite(JoinRequest {
				secret: minted.secret,
				node_pk: node_key(7),
				household: "cousins".into(),
				..Default::default()
			})
			.unwrap();
		found.new_user("nina", "nina's pass", Role::Member).unwrap();
		found.del_user("john12", "nina").unwrap();

		// First boot: the ladder's find, imported whole
		let spine = spine_at(&dir);
		assert!(!spine.initialized(), "a fresh spine has no marker");
		adopt(&mut found, spine);
		let before = canonical(&found);
		// redb holds its file exclusively — the reboot needs it back
		drop(found);

		// Second boot: the marker is what skips the import
		let spine = spine_at(&dir);
		assert!(spine.initialized(), "redb is the truth now, and says so");
		let db = load(spine);
		assert_eq!(canonical(&db), before, "everything rode the transplant");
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

	/// The core's op-log table, spelled for the fixture below: an older
	/// release's file *is* this layout, and `common::spine` keeps the name
	/// private. Nothing but the fixture writes through it.
	const OPLOG: TableDefinition<u64, &[u8]> = TableDefinition::new("oplog");

	/// **A table the code arrived with, that the spine was written without,
	/// is an empty table — not a refusal.**
	///
	/// The audit's box in one cell: a healthy `auth.spine.redb` written by an
	/// older release, whose `knobs` table did not exist yet. Today's build
	/// must list it, cat a record off it, read its op-log, export it and boot
	/// on it — the knob falling to its default, because no row says otherwise
	/// — and an op-log entry from before facts carried counters must decode
	/// ([`Stamped::counter`]). Built with redb's own writer and this crate's
	/// own table names ([`USERS`] … [`DEPARTED`]), so the fixture *is* the old
	/// layout rather than a redb file checked into the tree that redb's next
	/// format would strand.
	#[test]
	fn a_spine_from_before_a_table_existed_is_listed_exported_and_booted() {
		let _knobs = test_env::knobs_guard();
		let dir = tmp("old_layout");
		let path = dir.join("auth.spine.redb");
		let grandma = User::new("grandma", "grandma's pass").unwrap();

		// The older release's file: the four state tables that existed then,
		// and one op-log entry from before `counter` was a field.
		{
			let db = redb::Database::create(&path).unwrap();
			let txn = db.begin_write().unwrap();
			{
				let mut users = txn.open_table(USERS).unwrap();
				users
					.insert(grandma.user.as_str(), json(&grandma).unwrap().as_slice())
					.unwrap();
				txn.open_table(INVITES).unwrap();
				txn.open_table(JOINS).unwrap();
				txn.open_table(DEPARTED).unwrap();

				// Today's entry bytes with the counter key taken out — exactly
				// what the release that wrote this box produced.
				let mut entry = serde_json::to_value(OpEntry {
					seq: 1,
					time: 1,
					actor: String::new(),
					proof: None,
					op: Stamped::new(0, Op::UserNew {
						user: Box::new(grandma.clone()),
					}),
				})
				.unwrap();
				assert!(
					entry.as_object_mut().unwrap().remove("counter").is_some(),
					"the fixture has to drop the field it is here to test"
				);
				let mut oplog = txn.open_table(OPLOG).unwrap();
				oplog
					.insert(1u64, serde_json::to_vec(&entry).unwrap().as_slice())
					.unwrap();
			}
			txn.commit().unwrap();
		}
		// The core's own rows ride this file too — the import marker the older
		// release set, and its op-log cursor — written through the crate's own
		// accessor, so the fixture doesn't spell the core's layout by hand.
		{
			let spine = Spine::open(&path).unwrap();
			spine.config_put("initialized", &true).unwrap();
			spine.config_put("oplog_next_seq", &2u64).unwrap();
			assert!(spine.initialized());
		}

		// List: every table current, `knobs` at zero — no refusal.
		let spine = Spine::open(&path).unwrap();
		let ls: BTreeMap<String, u64> = spine.ls().unwrap().into_iter().collect();
		assert_eq!(ls.get("users"), Some(&1));
		assert_eq!(ls.get("knobs"), Some(&0), "the table that isn't there");
		assert_eq!(ls.get("oplog"), Some(&1));

		// Cat: the rows are there, and always were.
		assert_eq!(
			spine.cat("grandma").unwrap().unwrap()["user"],
			json!("grandma")
		);

		// The op-log: an entry from before counters existed decodes.
		let tail = spine.oplog_tail(1);
		assert_eq!(tail.len(), 1, "the old row is read, not skipped");
		assert_eq!(tail[0].op.counter, 0);
		assert!(matches!(tail[0].op.op, Op::UserNew { .. }));

		// Export: the whole record, savefile-shaped, with no knob rows.
		let data = spine.export().unwrap();
		assert_eq!(data.roster.users.len(), 1);
		assert!(
			data.knobs.is_empty(),
			"a table that isn't there has no rows"
		);

		// Boot: the marker makes the spine the truth and `load` rebuilds the
		// house. No knob row exists, so the door's own default stands.
		let mut db = load(spine);
		assert!(db.users.contains_key("grandma"), "the house came back");
		db.read_settings();
		assert_eq!(db.max_age, MAX_AGE_DEFAULT);
		assert!(db.claims.is_empty());
	}

	/// **The import is a fold, not a pile of rows.** Every row the ladder's
	/// data carries gets the fact it should always have had, so the log left
	/// behind folds to the very state that was imported — which is what keeps
	/// [`DBAuth::absorb_facts`] (a rebuild from the fold) from deleting a
	/// founder the first time the live receiver runs on its own box.
	#[test]
	fn an_imported_roster_folds_from_its_own_log() {
		let _knobs = test_env::knobs_guard();
		let _revoked = test_env::revoked_guard();
		let _devices = test_env::devices_guard();
		let dir = tmp("import_fold");

		// An imported roster of every kind: users, a departed name, a
		// claimed member link, a node link with a booked join.
		let mut db = DBAuth::default();
		db.new_user("john12", "john12", Role::Super).unwrap();
		db.new_user("grandma", "grandma's pass", Role::Member)
			.unwrap();
		db.new_invite("john12", InviteSet {
			user: "nina".into(),
			..Default::default()
		})
		.unwrap();
		let node = db
			.new_node_invite("john12", NodeInviteSet {
				grant: NodeGrant {
					household: "south".into(),
					..Default::default()
				},
				max_age: 0,
			})
			.unwrap();
		db.redeem_node_invite(JoinRequest {
			secret: node.secret,
			node_pk: node_key(9),
			household: "cousins".into(),
			..Default::default()
		})
		.unwrap();
		db.new_user("bob", "bob's pass", Role::Member).unwrap();
		db.del_user("john12", "bob").unwrap();

		let before = canonical(&db);
		let spine = spine_at(&dir);
		adopt(&mut db, spine);
		assert_eq!(canonical(&db), before, "the import itself changed nothing");

		// The property the live receiver rests on: the log this spine now
		// holds, folded alone, is the state the rows hold.
		let facts = db.spine().unwrap().facts();
		let folded = DBAuth::from(fold_auth(&facts));
		assert_eq!(
			canonical(&folded),
			before,
			"the imported roster has to fold from its own log"
		);
		assert!(
			folded.login("john12", "john12").is_ok(),
			"the founder especially: a row-only founder unions itself away"
		);

		// And so does the audit trail: an op per imported row.
		let ops = db.spine().unwrap().oplog_since(0, usize::MAX);
		assert!(
			ops
				.iter()
				.any(|e| matches!(e.op.op, Op::UserNew { ref user } if user.user == "john12")),
			"the founder's creation is a fact"
		);
		assert!(
			ops
				.iter()
				.any(|e| matches!(e.op.op, Op::InviteClaim { join: Some(_), .. })),
			"and the booked join is one too"
		);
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
			fresh.apply(&entry.op.op);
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
	/// in the one settings store the keeper's door writes — `knobs.json`,
	/// one file beside the pool that every service reads and only auth
	/// writes — and a reload reads them back. The spine's export never
	/// carries them, and no settings row is written beside them.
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
			"and not on the spine at all — one store, not two"
		);
		assert_eq!(spine.config_get::<Value>("claims"), None);
		assert!(
			spine
				.oplog_since(0, usize::MAX)
				.iter()
				.any(|e| matches!(e.op.op, Op::SettingsSet { max_age: 3600, .. })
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
			"a settings row would freeze the default; there is none"
		);
		assert_eq!(spine.config_get::<Value>("claims"), None);
		drop(spine);
		drop(db);

		let db = load(spine_at(&dir));
		assert_eq!(db.max_age, MAX_AGE_DEFAULT);
		assert!(db.claims.is_empty());
	}

	/// **The clean cut**: a `max_age` config row on the spine — the store
	/// the settings lived in before `knobs.json` — is not read. The field
	/// comes off the one store (`read_settings`), and with nothing turned
	/// there it is the binary's own default.
	#[test]
	fn a_stale_settings_row_on_the_spine_is_not_read() {
		let _knobs = test_env::knobs_guard();
		let dir = tmp("stale_settings");
		let db = household(&dir);
		db.spine()
			.unwrap()
			.config_put("max_age", &3600usize)
			.unwrap();
		drop(db);

		let db = load(spine_at(&dir));
		assert_eq!(db.max_age, MAX_AGE_DEFAULT, "the row is not read");
		assert!(db.claims.is_empty());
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

	// ── the fold's own rules ─────────────────────────────────────────────

	fn fact(author: &str, counter: u64, op: Op) -> Fact<Stamped> {
		Fact::new(author, Stamped::new(counter, op))
	}

	fn record(
		name: &str,
		pass: &str,
		role: Role,
		counter: u64,
		author: &str,
	) -> Fact<Stamped> {
		let mut user = User::new(name, pass).unwrap();
		user.role = role;
		fact(author, counter, Op::UserNew {
			user: Box::new(user),
		})
	}

	fn canonical_data(data: &DBAuthData) -> Value { serde_json::to_value(data).unwrap() }

	/// **The entry keeps the spelling it always had.** The counter rides
	/// *beside* the op, flattened into the same top-level map — `op` is
	/// still the tag and the body is still beside it — and that JSON is what
	/// [`AuthSchema::op_id`] hashes, so its shape is part of every fact's
	/// name. An entry with no counter at all is a row an older release wrote,
	/// and it reads at zero ([`Stamped::counter`]).
	#[test]
	fn an_entry_keeps_its_spelling_and_a_missing_counter_reads_at_zero() {
		let user = User::new("sara", "sara's pass").unwrap();
		let stamped = Stamped::new(7, Op::UserNew {
			user: Box::new(user),
		});
		let value = serde_json::to_value(&stamped).unwrap();
		assert_eq!(value["counter"], json!(7));
		assert_eq!(
			value["op"],
			json!("user_new"),
			"the tag is still at the top"
		);
		assert!(value.get("user").is_some(), "and the body is beside it");

		// The same map reads back as the same fact.
		let back: Stamped = serde_json::from_value(value).unwrap();
		assert_eq!(back.counter, 7);
		assert!(matches!(back.op, Op::UserNew { .. }));

		// A row with no counter at all is one an older release wrote before
		// the ordinal existed, and it is still that box's own truth: read at
		// zero — first among this author's facts — rather than refused, which
		// would leave the op-log unreadable to the build that replaced it.
		let old: Stamped = serde_json::from_value(json!({
			"op": "user_del",
			"user": "sara",
			"at": 500,
		}))
		.expect("a counter-less row is a fact, not an error");
		assert_eq!(old.counter, 0);
		assert!(matches!(old.op, Op::UserDel { .. }));
	}

	/// A tombstone wins over everything older; a newer reclaim revives the
	/// name, and the watermark the tombstone carried does not have to be
	/// repeated by the reclaim — the fold max-merges it from the facts.
	#[test]
	fn a_tombstone_wins_over_older_facts_and_a_newer_reclaim_revives() {
		let dead = vec![
			record("sara", "sara's pass", Role::Member, 1, "anna"),
			fact("john", 2, Op::UserDel {
				user: "sara".into(),
				at: 500,
			}),
		];
		let folded = fold_auth(&dead);
		assert!(folded.users.is_empty(), "the tombstone stands");
		assert_eq!(folded.departed.get("sara"), Some(&500));

		let mut revived = User::new("sara", "sara's pass").unwrap();
		revived.revoked_at = 500; // the reclaim keeps the old watermark
		let mut after = dead;
		after.push(fact("kim", 3, Op::NameReclaim {
			user: Box::new(revived),
		}));
		let folded = fold_auth(&after);
		assert_eq!(folded.users.len(), 1, "the reclaim is newer");
		assert!(!folded.departed.contains_key("sara"));
		assert_eq!(
			folded.users[0].revoked_at, 500,
			"and the old watermark survives the revival"
		);
	}

	/// The revocation watermark is max-merged across every fact, whatever
	/// else the fact was about: a later `SessionNew` whose record still said
	/// `revoked_at: 0` cannot lower it, and the session it carried still
	/// lands — one field's winner is not the record's.
	#[test]
	fn the_watermark_only_grows_and_fields_merge_independently() {
		let mut revoked = User::new("sara", "sara's pass").unwrap();
		revoked.revoked_at = 500;
		let mut later = User::new("sara", "sara's pass").unwrap();
		later.sessions.push(Session {
			at: 600,
			exp: 900,
			ip: "10.0.0.1".into(),
			device: "Firefox".into(),
		});
		let folded = fold_auth(&[
			fact("anna", 1, Op::Revoke {
				user: Box::new(revoked),
			}),
			fact("john", 5, Op::SessionNew {
				user: Box::new(later),
			}),
		]);
		assert_eq!(folded.users.len(), 1);
		assert_eq!(
			folded.users[0].revoked_at, 500,
			"a later fact cannot un-revoke"
		);
		assert_eq!(folded.users[0].sessions.len(), 1, "the session still lands");
	}

	/// A fact that raises the watermark clears tokens and devices, whatever
	/// kind of fact it is: a demotion's `UserMod` carries the cleared
	/// post-state, and the fold has to land it.
	#[test]
	fn a_fact_that_raises_the_watermark_lands_the_clears() {
		let mut before = User::new("sara", "sara's pass").unwrap();
		before.session_new(100, 9000, "10.0.0.1", "Firefox");
		before.device_new(&"ab".repeat(32), None, 100);
		let mut revoking = before.clone();
		revoking.revoke(500);
		let folded = fold_auth(&[
			fact("anna", 1, Op::UserNew {
				user: Box::new(before),
			}),
			fact("john", 9, Op::UserMod {
				user: Box::new(revoking),
			}),
		]);
		assert_eq!(folded.users[0].revoked_at, 500);
		assert!(
			folded.users[0].sessions.is_empty(),
			"the tokens went with the watermark"
		);
		assert!(
			folded.users[0].devices.is_empty(),
			"…and so did the devices"
		);
	}

	/// Per-field last-writer-wins: the admin's `UserMod` owns the role, the
	/// member's `UserSelfMod` owns the claims, and neither clobbers the
	/// other even though both facts carry a whole record.
	#[test]
	fn each_fact_writes_only_the_fields_it_owns() {
		let mut promoted = User::new("sara", "sara's pass").unwrap();
		promoted.role = Role::Admin;
		let mut edited = User::new("sara", "sara's pass").unwrap();
		edited
			.claims
			.insert("birthday".into(), json!("the ninth of may"));
		let folded = fold_auth(&[
			fact("john", 5, Op::UserMod {
				user: Box::new(promoted),
			}),
			fact("sara", 6, Op::UserSelfMod {
				user: Box::new(edited),
			}),
		]);
		assert!(folded.users[0].role.is_admin(), "the admin's field stands");
		assert_eq!(
			folded.users[0].claims.get("birthday"),
			Some(&json!("the ninth of may")),
			"and the member's own edit survives it"
		);
	}

	/// The fold is a function of the set: the same facts in any order (and
	/// with a duplicate) fold to the same state, links and joins included.
	#[test]
	fn the_fold_never_reads_the_slice_order() {
		let mut invite = Invite {
			id: Default::default(),
			secret: "$argon2id$not a real hash".into(),
			kind: InviteKind::Enroll,
			user: "nina".into(),
			claims: Default::default(),
			node: Default::default(),
			issuer: "john12".into(),
			created: 10,
			expires: 20,
			claim: None,
		};
		let facts = vec![
			record("sara", "sara's pass", Role::Member, 1, "anna"),
			fact("john", 4, Op::InviteNew {
				invite: Box::new(invite.clone()),
			}),
			fact("john", 5, Op::InviteDel { id: invite.id }),
		];
		let expected = canonical_data(&fold_auth(&facts));
		let mut shuffled = facts.clone();
		shuffled.reverse();
		shuffled.push(facts[0].clone());
		assert_eq!(canonical_data(&fold_auth(&shuffled)), expected);
		// The delete is the newest word about that link.
		assert!(fold_auth(&facts).invites.is_empty());

		// And an insert *after* the delete re-adds it.
		invite.expires = 30;
		let mut later = facts;
		later.push(fact("john", 6, Op::InviteNew {
			invite: Box::new(invite),
		}));
		assert_eq!(fold_auth(&later).invites.len(), 1);
	}

	// ── the knobs' own rules ─────────────────────────────────────────────

	fn knob(scope: Scope, name: &str, value: Option<&str>) -> Op {
		match value {
			Some(value) => Op::KnobSet {
				scope,
				name: name.into(),
				value: json!(value),
			},
			None => Op::KnobUnset {
				scope,
				name: name.into(),
			},
		}
	}

	fn boxed(node: &str) -> Scope { Scope::Box { node: node.into() } }

	/// A catalogue value as a fact would carry it: rows, one of them holding a
	/// bearer token. The second thing that may never become a register
	/// (`common::models::holds_a_key`).
	fn keyed(key: &str) -> Value {
		json!([{
			"name": "attic",
			"url": "http://attic:9000",
			"key": key,
			"caps": ["text>text"],
		}])
	}

	/// [`knob`] for a value that is not one string.
	fn knob_value(scope: Scope, name: &str, value: Value) -> Op {
		Op::KnobSet {
			scope,
			name: name.into(),
			value,
		}
	}

	/// **The knob half of the fold is a function of the set too**: the same
	/// facts in any order — with a duplicate — fold to the same registers.
	/// LWW is `(counter, author, op_id)`, so a newer unset beats an older set,
	/// and the two scopes are two registers that cannot shadow each other in
	/// the fold (only at materialization).
	#[test]
	fn the_knob_fold_never_reads_the_slice_order() {
		let facts = vec![
			fact(
				"john",
				1,
				knob(Scope::Family, "models.big", Some("http://one")),
			),
			fact(
				"anna",
				1,
				knob(Scope::Family, "models.big", Some("http://two")),
			),
			fact("john", 2, knob(Scope::Family, "models.big", None)),
			fact(
				"john",
				1,
				knob(boxed("lusab"), "assistant.name", Some("Ada")),
			),
		];

		let folded = fold_knobs(&facts);
		assert_eq!(folded.len(), 2, "two registers, not three");
		assert!(
			folded.iter().any(|row| row.scope.is_family()
				&& row.name == "models.big"
				&& row.value.is_none()),
			"john's later unset is the newest word"
		);
		assert!(
			folded
				.iter()
				.any(|row| row.scope.is_for("lusab") && row.value == Some(json!("Ada"))),
			"the box register is its own"
		);

		let expected = serde_json::to_value(AuthSchema::fold(&facts)).unwrap();
		let mut shuffled = facts.clone();
		shuffled.reverse();
		shuffled.push(facts[0].clone());
		assert_eq!(
			serde_json::to_value(AuthSchema::fold(&shuffled)).unwrap(),
			expected,
			"delivery order and re-delivery change nothing"
		);
	}

	/// **A key never folds, whatever scope claims it** — a `secret` kind, and a
	/// catalogue carrying a row's bearer token, which is the same promise wearing
	/// a list (`common::models::holds_a_key`). A hand-built op cannot put one in
	/// a file, and the row a checkpoint carries can never be one.
	#[test]
	fn a_secret_never_folds_into_a_register() {
		let facts = vec![fact(
			"john",
			1,
			knob_value(Scope::Family, "models.catalogue", keyed("sk-real")),
		)];
		assert!(fold_knobs(&facts).is_empty());
		assert!(
			AuthSchema::fold(&facts).knobs.is_empty(),
			"not in the fold's data either"
		);
	}

	/// **The ladder's knob merge**: an op-since supersedes a checkpoint row of
	/// the same key — it is newer by construction — and every row it does not
	/// speak for stands.
	#[test]
	fn the_ladder_tail_supersedes_a_checkpoint_register_and_keeps_the_rest() {
		let mut rows = vec![
			KnobRow {
				scope: Scope::Family,
				name: "models.big".into(),
				value: Some(json!("http://old")),
			},
			KnobRow {
				scope: Scope::Family,
				name: "assistant.name".into(),
				value: Some(json!("Ada")),
			},
		];
		let tail = vec![fact(
			"john",
			7,
			knob(Scope::Family, "models.big", Some("http://new")),
		)];
		merge_knobs(&mut rows, &tail);
		assert_eq!(rows.len(), 2);
		assert!(
			rows
				.iter()
				.any(|row| row.name == "models.big" && row.value == Some(json!("http://new")))
		);
		assert!(
			rows
				.iter()
				.any(|row| row.name == "assistant.name" && row.value == Some(json!("Ada"))),
			"a row the tail does not speak for stands"
		);
	}

	/// **What may leave the box**: a box-scoped row and a secret never join an
	/// offer, and every roster fact does. This is the sender half of the
	/// promise the two-box knobs tests pin end to end.
	#[test]
	fn a_box_row_and_a_secret_are_withheld_from_every_offering() {
		let family = fact("john", 1, knob(Scope::Family, "models.big", Some("x")));
		let local = fact("john", 2, knob(boxed("lusab"), "models.big", Some("y")));
		let local_unset = fact("john", 3, knob(boxed("lusab"), "models.big", None));
		let secret = fact(
			"john",
			4,
			knob_value(Scope::Family, "models.catalogue", keyed("sk")),
		);
		let roster = record("sara", "sara's pass", Role::Member, 1, "anna");

		assert!(family.op.crosses(), "a family register rides");
		assert!(roster.op.crosses(), "and so does the roster");
		assert!(!local.op.crosses(), "a box row stays home");
		assert!(!local_unset.op.crosses(), "an unset of one too");
		assert!(!secret.op.crosses(), "a secret never rides");
	}

	/// **A reboot keeps every register.** The knobs table is the fold's cache:
	/// a set, a box row and a tombstone ride `export` into a fresh spine's
	/// `import`, so materialization after a reboot has the same words.
	#[test]
	fn the_knob_registers_ride_a_reboot_through_the_export() {
		let _knobs = test_env::knobs_guard();
		let dir = tmp("knob_reboot");
		let db = household(&dir);
		db.turn_knob(
			"john12",
			Scope::Family,
			"models.big",
			Some(json!("http://attic")),
		);
		db.turn_knob(
			"john12",
			boxed("lusab"),
			"models.big",
			Some(json!("http://local")),
		);
		db.turn_knob("john12", Scope::Family, "assistant.name", None);

		let exported = db.spine().unwrap().export().unwrap();
		assert_eq!(exported.knobs.len(), 3, "a set, a box row, a tombstone");
		drop(db);

		let db = load(spine_at(&dir));
		let rows = db.spine().unwrap().export().unwrap().knobs;
		assert_eq!(rows.len(), 3, "the reboot kept every register");
		assert!(rows.iter().any(|row| row.scope.is_family()
			&& row.name == "models.big"
			&& row.value == Some(json!("http://attic"))));
		assert!(
			rows
				.iter()
				.any(|row| row.scope.is_for("lusab") && row.value == Some(json!("http://local")))
		);
		assert!(
			rows.iter().any(|row| row.scope.is_family()
				&& row.name == "assistant.name"
				&& row.value.is_none()),
			"the tombstone is a row, not an absence"
		);
	}

	/// **The Data spelling.** The roster is flattened, so a savefile or a
	/// pool head spells the people and links at the top level — and the knob
	/// rows ride beside it, omitted while there are none.
	#[test]
	fn the_fold_data_keeps_the_roster_spelling_and_carries_the_knobs() {
		let mut db = DBAuth::default();
		db.new_user("sara", "sara's pass", Role::Member).unwrap();
		let data = AuthData {
			roster: DBAuthData::from(&db),
			knobs: vec![KnobRow {
				scope: Scope::Family,
				name: "models.big".into(),
				value: Some(json!("http://attic")),
			}],
			witness: Default::default(),
		};
		let value = serde_json::to_value(&data).unwrap();
		assert!(
			value.get("users").is_some(),
			"the roster's spelling is flat"
		);
		assert_eq!(value["knobs"][0]["name"], json!("models.big"));

		// A blob with no registers to carry — no `knobs` key — still reads.
		let bare = serde_json::to_value(DBAuthData::from(&db)).unwrap();
		assert!(bare.get("knobs").is_none(), "nothing turned, no key");
		let back: AuthData = serde_json::from_value(bare).unwrap();
		assert_eq!(back.roster.users.len(), 1);
		assert!(back.knobs.is_empty());

		// …and this build's blob round-trips whole.
		let back: AuthData = serde_json::from_value(value).unwrap();
		assert_eq!(back.knobs, data.knobs);
	}

	// ── the fold over a base ─────────────────────────────────────────────

	/// A deterministic little generator — enough entropy to lay facts from
	/// several authors over each other, no dependency.
	struct Rng(u64);

	impl Rng {
		fn next(&mut self) -> u64 {
			self.0 ^= self.0 << 13;
			self.0 ^= self.0 >> 7;
			self.0 ^= self.0 << 17;
			self.0
		}
	}

	/// A record with every field a fact can carry, drawn small so equal
	/// counters and equal watermarks really happen.
	fn fuzz_user(name: &str, r: u64) -> User {
		let mut user = User::new(name, "fuzz pass").unwrap();
		user.active = !r.is_multiple_of(3);
		user.role = match (r >> 4) % 3 {
			0 => Role::Member,
			1 => Role::Admin,
			_ => Role::Super,
		};
		user.claims.insert("birthday".into(), json!(r % 97));
		user.revoked_at = (r >> 6) % 4 * 100;
		if r.is_multiple_of(2) {
			user.sessions.push(Session {
				at: r % 900,
				exp: r % 900 + 10,
				ip: "10.0.0.1".into(),
				device: "Fuzz".into(),
			});
		}
		if r.is_multiple_of(5) {
			user.devices.push(Device {
				key: "ab".repeat(32),
				at: r % 500,
				seen: r % 700,
				push: None,
			});
		}
		user
	}

	fn fuzz_invite(id: u32, r: u64) -> Invite {
		Invite {
			id: InviteId::from(id),
			secret: "$argon2id$fuzz".into(),
			kind: if r.is_multiple_of(3) {
				InviteKind::Node
			} else {
				InviteKind::Enroll
			},
			user: "nina".into(),
			claims: Default::default(),
			node: NodeGrant::default(),
			issuer: "anna".into(),
			created: r % 100,
			expires: r % 100 + 50,
			claim: None,
		}
	}

	fn fuzz_join(id: InviteId, r: u64) -> Join {
		Join {
			id,
			name: format!("box{}", r % 9),
			node_pk: [r as u8; 32],
			addrs: Vec::new(),
			household: "fuzz".into(),
			grant: NodeGrant::default(),
			issuer: "anna".into(),
			at: r % 1000,
		}
	}

	/// A mixed fact universe: every roster kind, tombstones and reclaims,
	/// invites minted, claimed and closed, settings and knobs (a secret
	/// included), with repeated counters and watermarks on purpose.
	fn fuzz_facts(seed: u64) -> Vec<Fact<Stamped>> {
		let names = ["anna", "john", "sara", "kim", "nina", "omar"];
		let mut rng = Rng(seed | 1);
		let mut facts = Vec::new();
		let mut next_invite = 1u32;
		for _ in 0..320 {
			let r = rng.next();
			let author = names[(r % 6) as usize];
			let counter = (r >> 8) % 25 + 1;
			let subject = names[((r >> 16) % 6) as usize];
			let op = match (r >> 24) % 15 {
				0 => Op::UserNew {
					user: Box::new(fuzz_user(subject, r)),
				},
				1 => Op::UserMod {
					user: Box::new(fuzz_user(subject, r)),
				},
				2 => Op::UserSelfMod {
					user: Box::new(fuzz_user(subject, r)),
				},
				3 => Op::PassReset {
					user: Box::new(fuzz_user(subject, r)),
				},
				4 => Op::SessionNew {
					user: Box::new(fuzz_user(subject, r)),
				},
				5 => Op::Revoke {
					user: Box::new(fuzz_user(subject, r)),
				},
				6 => Op::DeviceEnroll {
					user: Box::new(fuzz_user(subject, r)),
				},
				7 => Op::UserDel {
					user: subject.into(),
					at: r % 1000,
				},
				8 => Op::NameReclaim {
					user: Box::new(fuzz_user(subject, r)),
				},
				9 => {
					let id = next_invite % 40 + 1;
					next_invite += 1;
					Op::InviteNew {
						invite: Box::new(fuzz_invite(id, r)),
					}
				},
				10 | 11 => {
					let id = next_invite % 40 + 1;
					next_invite += 1;
					let mut invite = fuzz_invite(id, r);
					invite.claim = Some(Claim {
						by: names[((r >> 32) % 6) as usize].into(),
						at: r % 100,
						declined: false,
					});
					if (r >> 40).is_multiple_of(2) {
						Op::InviteClaim {
							invite: Box::new(invite),
							user: Some(Box::new(fuzz_user(subject, r))),
							join: None,
						}
					} else {
						Op::InviteClaim {
							invite: Box::new(invite),
							user: None,
							join: Some(Box::new(fuzz_join(InviteId::from(id), r))),
						}
					}
				},
				12 => Op::InviteDel {
					id: InviteId::from(next_invite % 40 + 1),
				},
				13 => Op::JoinDel {
					id: InviteId::from(next_invite % 40 + 1),
				},
				_ => Op::SettingsSet {
					max_age: (r % 5000) as usize,
					claims: Default::default(),
				},
			};
			facts.push(Fact::new(author, Stamped::new(counter, op)));
		}
		// Knobs: a family set, an unset, and a secret that must never fold.
		facts.push(fact(
			"anna",
			1,
			knob(Scope::Family, "models.big", Some("x")),
		));
		facts.push(fact("john", 2, knob(Scope::Family, "models.big", None)));
		facts.push(fact(
			"sara",
			3,
			knob_value(Scope::Family, "models.catalogue", keyed("sk")),
		));
		facts.push(fact(
			"kim",
			4,
			knob(Scope::Family, "assistant.name", Some("Ada")),
		));
		facts
	}
	/// The property test's whole fact universe, deduped and canonical — what
	/// the spine would hand a fold.
	fn fuzz_universe() -> Vec<Fact<Stamped>> {
		let mut facts: Vec<Fact<Stamped>> = Vec::new();
		let mut seen = std::collections::BTreeSet::new();
		for seed in [1u64, 7, 31, 99, 20260911] {
			for fact in fuzz_facts(seed) {
				if seen.insert((fact.author.clone(), AuthSchema::op_id(&fact.op))) {
					facts.push(fact);
				}
			}
		}
		facts.sort_by_key(|fact| (fact.author.clone(), AuthSchema::op_id(&fact.op)));
		facts
	}

	/// **The fold over a base is the fold of the whole** — fuzzed. For every
	/// split of a mixed universe, folding the prefix and then the tail over
	/// it lands the same state (witness included, so the next split composes)
	/// as folding the set in one pass. This is the gate the seal lane's trim
	/// rests on: a trim drops facts only inside a base this property proves
	/// exact.
	#[test]
	fn fold_over_is_the_fold_of_prefix_and_tail() {
		let facts = fuzz_universe();
		assert!(facts.len() > 300, "the universe must be worth splitting");
		let whole = serde_json::to_value(AuthSchema::fold(&facts)).unwrap();

		for split in [
			facts.len() / 5,
			facts.len() / 3,
			facts.len() / 2,
			facts.len() * 4 / 5,
		] {
			let (prefix, tail) = facts.split_at(split);
			let base = AuthSchema::fold(prefix);
			let over =
				AuthSchema::fold_over(&base, tail).expect("auth folds over its own base");
			assert_eq!(
				serde_json::to_value(&over).unwrap(),
				whole,
				"split {split}: fold_over(fold(prefix), tail) != fold(all)"
			);

			// …and the witness composes: the same tail split in two, folded
			// one half at a time.
			let (more, rest) = tail.split_at(tail.len() / 2);
			let two = AuthSchema::fold_over(&base, more).unwrap();
			let three = AuthSchema::fold_over(&two, rest).unwrap();
			assert_eq!(
				serde_json::to_value(&three).unwrap(),
				whole,
				"split {split}: chained fold-overs drift"
			);
		}
	}

	/// **The control cell for Q2** (`the 2026-09-11 review`): a box
	/// restores from a pool head, keeps that pool's `high.json`, commits one
	/// fact and seals. Auth seeds the head's marks in `adopt_data`, so its
	/// seal lands where the other services' did not — the asymmetry the
	/// review named, pinned.
	#[test]
	fn a_restored_box_seals_over_the_head_it_came_from() {
		use common::spine::seal::Sealer;
		use pool::{Budget, Pool, head::Applied};

		let dir = tmp("restore_seal");
		let pool =
			Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k"))
				.unwrap();

		// The world that gets restored: two users, sealed with the empty
		// actor's marks (`new_user`'s author).
		{
			let mut writer = DBAuth::default();
			adopt(&mut writer, Spine::open(&dir.join("writer.redb")).unwrap());
			writer.new_user("john12", "john12", Role::Super).unwrap();
			writer
				.new_user("grandma", "grandma's pass", Role::Member)
				.unwrap();
			let mut sealer = Sealer::new(writer.spine().unwrap());
			let marks = sealer.marks();
			assert_eq!(marks.get(""), 2, "two users, one author");
			pool
				.snapshot_with(
					"auth",
					&sealer.envelope(get_secs()).unwrap(),
					&Budget::default(),
					Applied::default().with_marks(marks),
				)
				.unwrap();
		}

		// The restore, the shape the ladder takes: the head's fold, then the
		// marks the head carried — the seed step under test.
		let head = pool
			.latest_head("auth")
			.unwrap()
			.expect("the head just sealed");
		let plain = pool.restore_head(&head).unwrap();
		let (data, ops, _) =
			common::spine::seal::fold_pool_head::<AuthSchema>(&plain).unwrap();
		let marks = head.head.applied.marks().clone();
		let mut restored = DBAuth::from(data.roster);
		for entry in &ops {
			restored.apply(&entry.op.op);
		}
		adopt_data(
			&mut restored,
			Spine::open(&dir.join("auth.spine.redb")).unwrap(),
			data.knobs,
			marks,
		);

		// One new fact, sealed under the same high-water: accepted, not a rewind.
		restored
			.new_user("nina", "nina's pass", Role::Member)
			.unwrap();
		let spine = restored.spine().unwrap();
		let mut sealer = Sealer::new(spine.clone());
		let marks = sealer.marks();
		pool
			.snapshot_with(
				"auth",
				&sealer.envelope(get_secs()).unwrap(),
				&Budget::default(),
				Applied::default().with_marks(marks.clone()),
			)
			.expect("the restored box's own seal must not be refused as a rewind");
		assert_eq!(
			marks.get(""),
			3,
			"the head's two users, then the one this box committed"
		);
	}
}
