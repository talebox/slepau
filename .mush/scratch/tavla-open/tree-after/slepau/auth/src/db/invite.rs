//! Pending enrollments — for members, and for **nodes** (W6 of
//! `docs/family_directory.md`; `docs/replication.md`, "Identity under
//! replication").
//!
//! An admin mints one; the DB holds an argon2 hash of a high-entropy
//! secret, and the link names its target: a username for a person, nothing
//! for a box. Redemption **claims** the link — it does not burn it: the
//! pending fact goes with the roster (every box folds it), and the claim is
//! a register merged by `(counter, author)`. The first claim names the
//! link; the same claimant redeeming again is idempotent (one member, one
//! join), and a different claimant is refused because the secret already
//! names someone.
//!
//! So there is no single-use race to lose: two boxes may each redeem the
//! same secret offline, and the fold agrees on the one it named. The claim
//! fixes *who* the link names, the expiry bounds how long it is worth
//! anything, and the admin's withdrawal (a tombstone, [`Op::InviteDel`])
//! ends it early — and after a decline the link is spent for everyone.
//!
//! ## One mechanism, two things it enrolls
//!
//! The join ceremony ([`super::node`]) wanted exactly this shape, so it got
//! *this* one rather than a second: [`InviteKind::Node`] is a third kind in
//! the same record, in the same map, minted by the same [`mint_secret`] and
//! claimed the same way. A parallel implementation would have been two
//! places for "already claimed" to stop being true, and only one of them
//! would have had the concurrency test.
//!
//! What differs is only what the invite *carries*: a member invite names
//! the claims the member starts with; a box invite carries a
//! [`NodeGrant`] — the tier the human is offering.

use std::collections::BTreeMap;

use argon2::{
	Argon2,
	password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use common::{
	federation::Tier,
	proquint::Proquint,
	utils::{DataSlice, DbError, LockRecover, get_secs},
};
use rand::distr::{Alphanumeric, SampleString};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
	DBAuth,
	modify::parse_claims,
	spine::{Op, Rows},
};
use crate::user::{Role, User};

pub type InviteId = Proquint<u32>;

/// Longest an enrollment link may live, in seconds (7 days).
///
/// Same shape of promise as `TOKEN_MAX_AGE_CAP`: the expiry is the bound on
/// how long a leaked link is worth anything.
pub const INVITE_MAX_AGE: u64 = 60 * 60 * 24 * 7;
/// Life of a link the admin didn't put a number on (1 day).
pub const INVITE_DEFAULT_AGE: u64 = 60 * 60 * 24;

/// Alphanumeric characters of secret, ~256 bits of entropy.
const SECRET_LEN: usize = 43;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InviteKind {
	/// Creates a member; the invitee picks the password.
	#[default]
	Enroll,
	/// Resets an existing member's password, so the help desk never
	/// learns it.
	Reset,
	/// Enrolls a **box**, at a tier. Redeemed by the joining box with the
	/// box key it minted itself, not by a browser with a password — see
	/// [`super::node`].
	Node,
}

/// What a box invite offers the box that redeems it.
///
/// Held on the *invite* rather than decided at approval time, on purpose:
/// the tier a human offered when they handed out the link is the tier they
/// are later asked to sign. An invite that says "blind holder" and approves
/// as a member is the custody line breaking quietly, in the one place
/// nobody re-reads. The household is a *suggestion*: the joining box posts
/// its own word with the join, and the approval signs that one.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct NodeGrant {
	/// Key possession, and nothing else.
	pub tier: Tier,
	/// The unit `facts` and `blobs` count. Two copies in one house are one
	/// fire. A suggestion: the box's own posted household wins at approval.
	pub household: String,
	/// Relative share of the address space. `0` enrolls a box and gives it
	/// none.
	pub weight: u32,
	/// Drives away. Excluded from placement entirely: **pins hold, never
	/// count**.
	pub mobile: bool,
}

impl Default for NodeGrant {
	/// **Blind.** The answer to "I'm not sure" has to be the safe one, and
	/// the safe one is a box that holds ciphertext and can read none of it.
	/// A default that leaked the family key would be a default nobody
	/// noticed until the albums were already at the cousin's.
	fn default() -> Self {
		Self {
			tier: Tier::Blind,
			household: String::new(),
			weight: 1,
			mobile: false,
		}
	}
}

impl NodeGrant {
	pub(crate) fn is_default(&self) -> bool { *self == Self::default() }
}

/// **Who a link named**, once someone redeemed it (W6).
///
/// Not a burn: the pending fact keeps its secret hash, target and expiry,
/// and the claim records the one identity the link now names — a username
/// for a person, the 64-hex box key for a box. Claims merge by
/// `(counter, author)` across boxes, and the earliest claimant wins: a
/// second claimant loses because the secret already names someone.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Claim {
	/// The claimant: a username for a person, the box key (hex) for a box.
	pub by: String,
	/// Second the first claim was made.
	pub at: u64,
	/// Closed by a human: the join was declined, or already signed in and
	/// cleaned up. The link is spent — redeeming it again is a refusal with a
	/// sentence, never a re-book.
	pub declined: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Invite {
	pub id: InviteId,
	/// Argon2 hash of the secret. The secret itself is shown once, at
	/// creation, and never stored.
	pub secret: String,
	pub kind: InviteKind,
	/// The username the admin picked. `Enroll` may leave it empty and let
	/// the invitee choose; `Reset` always names its user.
	#[serde(default)]
	pub user: String,
	/// Claims — `caps` and `tools` included — the redeemed user starts with.
	#[serde(default)]
	pub claims: BTreeMap<String, Value>,
	/// What a box invite offers. Skipped when it is the default: a member
	/// invite carries no offer.
	#[serde(default, skip_serializing_if = "NodeGrant::is_default")]
	pub node: NodeGrant,
	/// Admin that minted it, for the audit trail.
	pub issuer: String,
	pub created: u64,
	pub expires: u64,
	/// The redemption this link named, once one has (W6). `None` is an
	/// outstanding link; `Some` is a pending user — or a closed one.
	/// Skipped when `None`, defaulted on the way in: a never-claimed link
	/// serializes without the key and reads back unclaimed.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub claim: Option<Claim>,
}

impl Invite {
	pub fn expired(&self, now: u64) -> bool { self.expires <= now }

	pub(crate) fn verify(&self, secret: &str) -> Result<(), DbError> {
		PasswordHash::new(&self.secret).map_err(|_| DbError::AuthError)?;
		Argon2::default()
			.verify_password(secret.as_bytes(), self.secret.as_str())
			.map_err(|_| DbError::AuthError)
	}
}

/// The half every invite shares: a high-entropy secret, and the argon2 hash
/// that is all the DB ever keeps of it.
///
/// One implementation because "single use" is a property of this pair — a
/// second mint-and-verify grown for nodes would be a second place for it to
/// stop being true, and only one of the two would have had the racing test.
pub(crate) fn mint_secret() -> Result<(String, String), DbError> {
	let secret = Alphanumeric.sample_string(&mut rand::rng(), SECRET_LEN);
	let hash = crate::hasher()
		.hash_password(secret.as_bytes())
		.map_err(|_| DbError::Custom("Hashing the invite secret failed.".into()))?
		.to_string();
	Ok((secret, hash))
}

/// Clamps a requested lifetime with [`INVITE_MAX_AGE`], defaulting an
/// unset one to [`INVITE_DEFAULT_AGE`]. Shared by both kinds: the bound on
/// how long a leaked link is worth anything doesn't depend on what it
/// enrolls.
pub(crate) fn invite_age(max_age: u64) -> u64 {
	if max_age == 0 {
		INVITE_DEFAULT_AGE
	} else {
		max_age.min(INVITE_MAX_AGE)
	}
}

/// What the admin posts to mint one.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct InviteSet {
	pub user: String,
	pub claims: BTreeMap<String, Value>,
	/// Seconds, clamped by [`INVITE_MAX_AGE`]; 0 means
	/// [`INVITE_DEFAULT_AGE`].
	pub max_age: u64,
	pub kind: InviteKind,
}

/// What the admin gets back once, at creation. The only time the secret
/// leaves this module.
#[derive(Serialize)]
pub struct InviteSecret {
	pub id: InviteId,
	pub secret: String,
	pub user: String,
	pub kind: InviteKind,
	pub expires: u64,
}

/// What listing an invite shows. Never the secret, not even its hash.
#[derive(Serialize)]
pub struct InviteView {
	pub id: InviteId,
	pub kind: InviteKind,
	pub user: String,
	pub claims: BTreeMap<String, Value>,
	pub issuer: String,
	pub created: u64,
	pub expires: u64,
}
impl From<&Invite> for InviteView {
	fn from(value: &Invite) -> Self {
		Self {
			id: value.id,
			kind: value.kind,
			user: value.user.to_owned(),
			claims: value.claims.to_owned(),
			issuer: value.issuer.to_owned(),
			created: value.created,
			expires: value.expires,
		}
	}
}

/// One live link, of either kind, shaped for the front desk's **Expiring**
/// band (docs/ui/auth.md).
///
/// Both kinds in one row because the desk's question is *what promises are
/// burning down*, and a fuse doesn't care what it enrols. What a row says
/// about its target does differ — a member invite names maybe a name, a
/// a box invite names the tier and household it offers — so both are here
/// and the absent one is the answer for the other kind.
#[derive(Serialize)]
pub struct DeskInvite {
	pub id: InviteId,
	pub kind: InviteKind,
	/// The name the admin picked, when they picked one.
	pub user: String,
	/// What a box invite offers. Absent on a member invite.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub grant: Option<NodeGrant>,
	pub issuer: String,
	pub created: u64,
	pub expires: u64,
}

/// What the landing page learns before it asks for a password. Costs the
/// secret to read, so it leaks nothing a redeemer doesn't already hold.
#[derive(Serialize)]
pub struct InvitePeek {
	pub kind: InviteKind,
	/// Empty when the invitee gets to pick their own name.
	pub user: String,
	pub expires: u64,
}

/// What the invitee posts to redeem.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct InviteRedeem {
	pub id: InviteId,
	pub secret: String,
	/// Ignored when the invite already names its user.
	pub user: String,
	pub pass: String,
}

impl DBAuth {
	/// Drops invites nobody can redeem anymore.
	pub fn prune_invites(&mut self, now: u64) {
		let expired: Vec<InviteId> = self
			.invites
			.values()
			.filter(|i| i.expired(now))
			.map(|i| i.id)
			.collect();
		if expired.is_empty() {
			return;
		}
		self.invites.retain(|_, i| !i.expired(now));
		self.commit(
			Rows {
				invites_del: expired.clone(),
				..Default::default()
			},
			vec![Op::InvitePrune { ids: expired }],
			"",
		);
	}

	pub fn new_invite(
		&mut self,
		admin: &str,
		v: InviteSet,
	) -> Result<InviteSecret, DbError> {
		self.assert_admin(admin)?;

		// A reset link has to name someone who exists; an enrollment link
		// that names someone must not collide with them — the living or the
		// departed (Decision 5: a departed name is identity, not inventory).
		match v.kind {
			InviteKind::Reset => {
				if !self.users.contains_key(&v.user) {
					return Err(DbError::NotFound);
				}
			},
			InviteKind::Enroll => {
				if !v.user.is_empty() {
					self.assert_name_free(&v.user)?;
				}
			},
			InviteKind::Node => {
				return Err(DbError::Refused(
					"A box invite enrolls a box in the federation, not a person. Mint \
					 it from the federation screen."
						.into(),
				));
			},
		}

		let claims = parse_claims(v.claims)?;
		// **The keeper's claims don't ride an invite from an admin's hand**
		// (the rule `db::modify::mod_user` keeps at the other door that writes
		// a claims map): a link carrying one is refused unless the keeper
		// minted it, so the picture styles can't be handed out sideways.
		if let Some(c) = crate::claims::keeper_only_change(&BTreeMap::new(), &claims) {
			self.assert_super(admin).map_err(|_| {
				DbError::Refused(format!(
					"{} is the keeper's to give: only a super may put it on an invite.",
					c.title
				))
			})?;
		}

		let now = get_secs();
		let (secret, hash) = mint_secret()?;

		let invite = Invite {
			id: Default::default(),
			secret: hash,
			kind: v.kind,
			user: v.user,
			claims,
			node: Default::default(),
			issuer: admin.into(),
			created: now,
			expires: now + invite_age(v.max_age),
			claim: None,
		};
		let out = InviteSecret {
			id: invite.id,
			secret,
			user: invite.user.to_owned(),
			kind: invite.kind,
			expires: invite.expires,
		};

		self.prune_invites(now);
		self.invites.insert(invite.id, invite.clone());
		self.commit(
			Rows {
				invites_put: vec![invite.clone()],
				..Default::default()
			},
			vec![Op::InviteNew {
				invite: invite.into(),
			}],
			admin,
		);
		Ok(out)
	}

	/// The member links — enroll and reset. Node links have their own list
	/// ([`DBAuth::get_node_invites`]), read by a different screen.
	pub fn get_invites(&self, admin: &str) -> Result<DataSlice<InviteView>, DbError> {
		self.assert_admin(admin)?;

		let now = get_secs();
		let invites = self
			.invites
			.values()
			.filter(|i| i.kind != InviteKind::Node && i.claim.is_none() && !i.expired(now));

		Ok(DataSlice {
			items: invites.clone().take(10).map(InviteView::from).collect(),
			total: invites.count(),
		})
	}

	/// **Every live link**, soonest to lapse first.
	///
	/// The desk's aggregate, and the one view that crosses the two kinds: a
	/// household has one list of promises burning down, whatever each one
	/// enrols.
	///
	/// Sorted here rather than on the screen, because the desk polls: a list
	/// that reshuffles between two answers is a list somebody eventually
	/// revokes the wrong row of. The id breaks ties for the same reason —
	/// `invites` is a `HashMap`, so equal expiries would otherwise come back
	/// in whatever order the map felt like.
	///
	/// **A box invite is only in an admin's list if they can revoke it, and
	/// they can't**: enrolling a box is the keeper's (docs/auth_super.md,
	/// Decision 3). The kind is dropped here rather than hidden on the
	/// screen, so no answer this door gives carries a row its caller would
	/// be refused on.
	pub fn get_all_invites(&self, admin: &str) -> Result<Vec<DeskInvite>, DbError> {
		self.assert_admin(admin)?;
		let boxes_too = self.assert_super(admin).is_ok();
		let now = get_secs();

		let mut out: Vec<DeskInvite> = self
			.invites
			.values()
			.filter(|i| i.claim.is_none() && !i.expired(now))
			.filter(|i| boxes_too || i.kind != InviteKind::Node)
			.map(|i| DeskInvite {
				id: i.id,
				kind: i.kind,
				user: i.user.to_owned(),
				grant: (i.kind == InviteKind::Node).then(|| i.node.clone()),
				issuer: i.issuer.to_owned(),
				created: i.created,
				expires: i.expires,
			})
			.collect();
		out.sort_by_key(|i| (i.expires, i.id));
		Ok(out)
	}

	pub fn del_invite(&mut self, admin: &str, id: InviteId) -> Result<(), DbError> {
		self.assert_admin(admin)?;
		self
			.invites
			.get(&id)
			.filter(|i| i.kind != InviteKind::Node)
			.ok_or(DbError::NotFound)?;
		self.invites.remove(&id);
		self.commit(
			Rows {
				invites_del: vec![id],
				..Default::default()
			},
			vec![Op::InviteDel { id }],
			admin,
		);
		Ok(())
	}

	/// What the landing page shows before asking for a password.
	pub fn peek_invite(&self, id: InviteId, secret: &str) -> Result<InvitePeek, DbError> {
		let now = get_secs();
		let invite = self.invites.get(&id).ok_or(DbError::NotFound)?;
		if invite.expired(now) {
			return Err(DbError::NotFound);
		}
		invite.verify(secret)?;
		// A box invite is redeemed by a box on `/fed/join`, never peeked by
		// a browser — the landing page has nothing to say about one.
		if invite.kind == InviteKind::Node {
			return Err(DbError::NotFound);
		}

		Ok(InvitePeek {
			kind: invite.kind,
			user: invite.user.to_owned(),
			expires: invite.expires,
		})
	}

	/// **Claims an invite for a person** — sets a password, enrolls the
	/// device (the session the caller mints), idempotent by username.
	///
	/// Returns what [`DBAuth::login`] returns so the caller mints the very
	/// same cookie — an invitee lands logged in, indistinguishable from
	/// someone who typed a password into `/login`.
	///
	/// The claim is only set once the user exists (or the reset went
	/// through): a bad password bounces off the link and nothing is named.
	/// Redeeming a link that already named **the same person** again is the
	/// same claim — a fresh password, one member, not a second. A different
	/// claimant is refused: the secret already names someone, and no single
	/// race may take a name away from the person it named.
	pub fn redeem_invite(
		&mut self,
		id: InviteId,
		secret: &str,
		user: &str,
		pass: &str,
	) -> Result<(User, usize), DbError> {
		let now = get_secs();

		let invite = self.invites.get(&id).cloned().ok_or(DbError::NotFound)?;
		if invite.expired(now) {
			return Err(DbError::NotFound);
		}
		invite.verify(secret)?;
		if invite.kind == InviteKind::Node {
			// A box does not enrol by picking a password — its door is
			// `/fed/join`.
			return Err(DbError::NotFound);
		}

		// The name the link names: the admin's when they picked one, the
		// invitee's own otherwise.
		let user = if invite.user.is_empty() {
			user.to_owned()
		} else {
			invite.user.to_owned()
		};
		if let Some(claim) = &invite.claim {
			if claim.by != user {
				return Err(DbError::Refused(format!(
					"That invite already named '{}'. Ask the admin for a fresh link.",
					claim.by
				)));
			}
			if claim.declined {
				return Err(DbError::Refused(
					"That invite was used and closed. Ask the admin for a fresh link.".into(),
				));
			}
		}

		// The member the claim leaves behind: a new record, or the same
		// person setting a fresh password (idempotent by username). A taken
		// name still loses to nobody — the one field a link writes is its own
		// named user's password.
		let held = self.users.contains_key(&user);
		match invite.kind {
			InviteKind::Enroll => match &invite.claim {
				// A fresh link. An open link whose name someone already holds
				// is refused (one map makes the name unique), and nothing was
				// named.
				None if held => return Err(DbError::UserTaken),
				// …and a name nobody holds is created, claims and all.
				None => {
					self.insert_user(&user, pass, Role::Member)?;
					if !invite.claims.is_empty() {
						let u = self.users.get(&user).ok_or(DbError::NotFound)?;
						u.wlock().claims = invite.claims.clone();
					}
				},
				// Already named: the same person at another box, or a second
				// run — one record, a fresh password. No revoke: the original
				// reset-link path did not revoke either, and the person
				// redeeming is the person the link names.
				Some(_) if held => {
					let u = self.users.get(&user).ok_or(DbError::NotFound)?;
					u.wlock().reset_pass(None, pass)?;
				},
				// A claim fact whose user fact this box somehow lacks (a repair
				// ahead of the union): create the record the claim names.
				Some(_) => {
					self.insert_user(&user, pass, Role::Member)?;
					if !invite.claims.is_empty() {
						let u = self.users.get(&user).ok_or(DbError::NotFound)?;
						u.wlock().claims = invite.claims.clone();
					}
				},
			},
			InviteKind::Reset => {
				let u = self.users.get(&user).ok_or(DbError::NotFound)?;
				u.wlock().reset_pass(None, pass)?;
			},
			InviteKind::Node => unreachable!("refused above"),
		}

		let post = {
			let u = self.users.get(&user).ok_or(DbError::NotFound)?;
			let u = u.rlock();
			u.clone()
		};
		// The same write lock as everything above it, so two racing
		// redemptions cannot both name the link.
		let mut claimed = invite.clone();
		claimed.claim = Some(Claim {
			by: user.clone(),
			at: invite.claim.as_ref().map_or(now, |c| c.at),
			declined: false,
		});
		self.invites.insert(id, claimed.clone());
		self.commit(
			Rows {
				invites_put: vec![claimed.clone()],
				users_put: vec![post.clone()],
				..Default::default()
			},
			vec![Op::InviteClaim {
				invite: Box::new(claimed),
				user: Some(Box::new(post.clone())),
				join: None,
			}],
			&user,
		);
		Ok((post, self.max_age))
	}
}
