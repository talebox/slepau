//! **The join ceremony, DB half.** Box invites and the joins they become.
//!
//! Three steps, and each one is a different person doing a different thing:
//!
//! ```text
//! 1. mint     a human holding root hands out a link  → Invite{kind: Node}
//! 2. redeem   the joining box presents it, with the  → Join (secret burned)
//!             box key it minted for itself
//! 3. approve  a human holding root signs epoch+1     → the record (crate::fed)
//! ```
//!
//! Only step 3 touches the record, and it lives in [`crate::fed`]
//! with the root key. Everything here is bookkeeping — deliberately, because
//! a redemption that *also* enrolled a box would mean whoever holds the
//! link decides who is in the family, and the link travels by text message.
//!
//! ## The secret burns at step 2, not step 3
//!
//! A [`Join`] exists only after the secret is gone. Approving later, or
//! never, doesn't bring the link back: single use means used, not accepted.
//! A human who declines a join and still wants that box in the family mints
//! another link, which is one more deliberate act and exactly the right
//! number.
//!
//! ## The box doesn't name itself
//!
//! [`Join::name`] is derived from the box key with
//! [`Doc::node_name`] — one quint, and the first quint of every ID that box
//! will ever mint. A box that picked its own name could pick one already
//! minting IDs somewhere else.

use common::{
	federation::Doc,
	utils::{DataSlice, DbError, get_secs},
};
use serde::{Deserialize, Serialize};

use super::{
	DBAuth,
	invite::{Claim, Invite, InviteId, InviteKind, NodeGrant, invite_age, mint_secret},
	spine::{Op, Rows},
};

/// Most addresses a joining box may list, and the longest each may be.
///
/// Bounded because these land in the record, which crosses the wire whole
/// and has a size ceiling (`common::wire::WIRE_MAX_BYTES`): a box that could
/// list a hundred addresses could make the record undeliverable to everyone
/// else.
const ADDRS_MAX: usize = 4;
const ADDR_LEN_MAX: usize = 200;

/// What the keeper posts to mint a box invite.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct NodeInviteSet {
	pub grant: NodeGrant,
	/// Seconds, clamped by `INVITE_MAX_AGE`; 0 means the default.
	pub max_age: u64,
}

/// What the keeper gets back once, at creation. The only time the secret
/// leaves the DB.
#[derive(Serialize)]
pub struct NodeInviteSecret {
	pub id: InviteId,
	pub secret: String,
	pub grant: NodeGrant,
	pub expires: u64,
}

/// What listing a box invite shows. Never the secret, not even its hash.
#[derive(Serialize)]
pub struct NodeInviteView {
	pub id: InviteId,
	pub grant: NodeGrant,
	pub issuer: String,
	pub created: u64,
	pub expires: u64,
}

impl From<&Invite> for NodeInviteView {
	fn from(v: &Invite) -> Self {
		Self {
			id: v.id,
			grant: v.node.clone(),
			issuer: v.issuer.to_owned(),
			created: v.created,
			expires: v.expires,
		}
	}
}

/// What the joining box posts to redeem its link.
///
/// The record's invite is `{root, secret, at?}`: no id, no tier, at most
/// one address. The join body carries the record's spelling of the address,
/// `at`, and nothing else — no id either (W6: the link is found by its
/// secret alone, and the claim it leaves is keyed by the box's own key).
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct JoinRequest {
	pub secret: String,
	/// The public half of the box key it minted for itself. It never sends
	/// the secret half, and this box never asks for one.
	pub node_pk: String,
	/// Where to dial it back, in the record's word. May be empty: a box
	/// behind NAT is reached through its lasna address or not at all, and
	/// the record says so by listing nothing.
	pub at: Vec<String>,
	/// The household the box says it lives in. Empty from an older joiner,
	/// and then the invite's suggested one is the fallback
	/// ([`Join::household`]).
	pub household: String,
}

/// A box that presented a valid enrollment secret and is waiting for a
/// human holding root to sign it into the record.
///
/// A booking, not a record change: nothing here has moved a pen, joined a
/// federation, or handed over a key.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Join {
	/// The invite's id, so the quint on the approver's screen is the quint
	/// on the link they handed out.
	pub id: InviteId,
	/// One quint, derived from the box key. See the module docs.
	pub name: String,
	#[serde(with = "hex::serde")]
	pub node_pk: [u8; 32],
	pub addrs: Vec<String>,
	/// The word the box posted about where it lives. Empty on a join from an
	/// older joiner, or replayed from a log from before the field existed;
	/// [`Join::household`] falls back to the invite's suggestion then.
	#[serde(default)]
	pub household: String,
	/// The tier the invite offered. Its household is the **effective** word:
	/// the box's own when it posted one, otherwise the offer. The approval
	/// screen reads this field, and the click has to sign what the screen
	/// says, so the queue carries the word the record will — never the
	/// suggestion the box overruled.
	pub grant: NodeGrant,
	/// Admin that minted the invite, for the audit trail.
	pub issuer: String,
	/// Second the box redeemed. A join nobody has looked at in a week is
	/// worth noticing on the screen.
	pub at: u64,
}

impl Join {
	/// **The household the record should carry.** The box is the authority
	/// on where it lives; the invite only ever suggested one. A join that
	/// posted none (an older joiner) falls back to the suggestion, which
	/// minting has required to be non-empty since before this field existed.
	pub fn household(&self) -> &str {
		let posted = self.household.trim();
		if posted.is_empty() {
			self.grant.household.trim()
		} else {
			posted
		}
	}
}

impl DBAuth {
	/// Mints a single-use node enrollment link.
	///
	/// The household is required rather than defaulted: `facts` and `blobs`
	/// count households, so a box without one is a box the pool cannot
	/// honestly place a second copy away from — and `Doc::check` would refuse
	/// the signature later, after the link had already been handed out. It is
	/// a *suggestion* now: the joining box posts its own household with its
	/// join, and that is what the approval signs.
	pub fn new_node_invite(
		&mut self,
		keeper: &str,
		v: NodeInviteSet,
	) -> Result<NodeInviteSecret, DbError> {
		self.assert_super(keeper)?;
		let household = v.grant.household.trim().to_owned();
		if household.is_empty() {
			return Err(DbError::Custom(
				"A box needs a household \u{2014} the unit `facts` and `blobs` count. Two \
				 copies in one house are one fire, so a box with no house can't be \
				 counted away from another."
					.into(),
			));
		}

		let now = get_secs();
		let (secret, hash) = mint_secret()?;
		let grant = NodeGrant {
			household,
			..v.grant
		};
		let invite = Invite {
			id: Default::default(),
			secret: hash,
			kind: InviteKind::Node,
			user: Default::default(),
			claims: Default::default(),
			node: grant.clone(),
			issuer: keeper.into(),
			created: now,
			expires: now + invite_age(v.max_age),
			claim: None,
		};
		let out = NodeInviteSecret {
			id: invite.id,
			secret,
			grant,
			expires: invite.expires,
		};

		self.prune_invites(now);
		self.invites.insert(invite.id, invite.clone());
		self.commit(
			Rows {
				invites_put: vec![invite.clone()],
				..Default::default()
			},
			vec![Op::NodeInviteNew {
				invite: invite.into(),
			}],
			keeper,
		);
		Ok(out)
	}

	pub fn get_node_invites(
		&self,
		keeper: &str,
	) -> Result<DataSlice<NodeInviteView>, DbError> {
		self.assert_super(keeper)?;
		let now = get_secs();
		let invites = self
			.invites
			.values()
			.filter(|i| i.kind == InviteKind::Node && i.claim.is_none() && !i.expired(now));
		Ok(DataSlice {
			items: invites.clone().take(20).map(NodeInviteView::from).collect(),
			total: invites.count(),
		})
	}

	pub fn del_node_invite(&mut self, keeper: &str, id: InviteId) -> Result<(), DbError> {
		self.assert_super(keeper)?;
		self
			.invites
			.get(&id)
			.filter(|i| i.kind == InviteKind::Node)
			.ok_or(DbError::NotFound)?;
		self.invites.remove(&id);
		self.commit(
			Rows {
				invites_del: vec![id],
				..Default::default()
			},
			vec![Op::NodeInviteDel { id }],
			keeper,
		);
		Ok(())
	}

	/// **Claims the link and records the join.** The public door's whole job.
	///
	/// One `&mut self` call, exactly like [`DBAuth::redeem_invite`], so two
	/// boxes racing the same link cannot both name it: the first claim names
	/// the link, and the same box re-posting is idempotent — one join, its
	/// own fresh word about where it lives.
	///
	/// The record's `{root, secret, at?}` invite has no id, so the secret is
	/// the lookup ([`DBAuth::node_invite_by_secret`]). A second box with a
	/// different key is refused: the secret already names someone.
	pub fn redeem_node_invite(&mut self, v: JoinRequest) -> Result<Join, DbError> {
		let now = get_secs();
		let node_pk = parse_node_pk(&v.node_pk)?;
		let addrs = clean_addrs(v.at)?;
		let invite = self.node_invite_by_secret(&v.secret, now)?;
		let by = hex::encode(node_pk);

		if let Some(claim) = &invite.claim {
			if claim.declined {
				return Err(DbError::Custom(
					"That invite is closed — the join was declined or already signed in. \
					 Ask the keeper for a fresh link."
						.into(),
				));
			}
			if claim.by != by {
				return Err(DbError::Custom(format!(
					"That invite already named another box ({}…). A fresh link enrolls \
					 this one.",
					&claim.by.get(..8).unwrap_or(&claim.by)
				)));
			}
		}

		let mut join = Join {
			id: invite.id,
			name: Doc::node_name(&node_pk),
			node_pk,
			addrs,
			household: v.household.trim().to_owned(),
			grant: invite.node.clone(),
			issuer: invite.issuer.clone(),
			at: now,
		};
		// **The screen and the click agree.** The approval screen reads
		// `grant.household`, and the click must sign what the screen says. The
		// box's posted word is the authority, so when it posted one it becomes
		// the household the queue carries — the offer it overrides stays only
		// in the mint the admin handed out.
		if !join.household.is_empty() {
			join.grant.household = join.household.clone();
		}

		// The claim. Same write lock as the verify above it.
		let mut claimed = invite;
		claimed.claim = Some(Claim {
			by,
			// A re-claim by the same box keeps the link's first moment.
			at: claimed.claim.as_ref().map_or(now, |c| c.at),
			declined: false,
		});
		self.invites.insert(claimed.id, claimed.clone());
		self.joins.insert(join.id, join.clone());
		self.commit(
			Rows {
				invites_put: vec![claimed.clone()],
				joins_put: vec![join.clone()],
				..Default::default()
			},
			vec![Op::InviteClaim {
				invite: Box::new(claimed),
				user: None,
				join: Some(Box::new(join.clone())),
			}],
			&join.name,
		);
		Ok(join)
	}

	/// **The link a bare secret belongs to** — the record's `{root, secret,
	/// at?}` has no id, so the secret is the lookup.
	///
	/// One argon2 verify per live node link. Minting prunes the dead ones
	/// and a family hands out a handful at a time, so this is the same check
	/// the id path does once, paid per candidate instead of once. Not-found
	/// and wrong-secret are the same answer, deliberately: a bare-secret
	/// redeemer has no id to be wrong about.
	fn node_invite_by_secret(&self, secret: &str, now: u64) -> Result<Invite, DbError> {
		let found = self
			.invites
			.values()
			.filter(|i| i.kind == InviteKind::Node && !i.expired(now))
			.find(|i| i.verify(secret).is_ok());
		match found {
			Some(invite) => Ok(invite.clone()),
			None => Err(DbError::NotFound),
		}
	}

	/// Joins waiting on a human, oldest first — the order a queue is worked.
	///
	/// **The keeper's**, not the roster's: a join enrols a *box*, and boxes
	/// are the super's half of the ladder (docs/auth_super.md, Decision 3).
	/// An admin asking gets the refusal here, at the DB, so the desk's
	/// "waiting" reads zero for them without the screen deciding anything.
	pub fn get_joins(&self, keeper: &str) -> Result<Vec<Join>, DbError> {
		self.assert_super(keeper)?;
		let mut joins: Vec<Join> = self.joins.values().cloned().collect();
		joins.sort_by_key(|j| j.at);
		Ok(joins)
	}

	pub fn get_join(&self, keeper: &str, id: InviteId) -> Result<Join, DbError> {
		self.assert_super(keeper)?;
		self.joins.get(&id).cloned().ok_or(DbError::NotFound)
	}

	/// **Is this box's claim still standing?** Nobody's cookie, and no record
	/// either — the answer is one bit, keyed by the box's own public key.
	///
	/// The joining box has no account, so it cannot ask [`Self::get_join`];
	/// and until it can ask *something*, a decline and a keeper who hasn't
	/// clicked yet are the same 404 on `/fed/doc`. The key is the one name the
	/// box keeps across a reboot ([`Self::redeem_node_invite`] claims by it),
	/// so a resumed wait can tell those apart too. Existence only: the record
	/// names a key, a tier and a household, and none of that is owed to
	/// whoever guesses a key.
	pub fn claim_pending(&self, node_pk: &str) -> bool {
		self.invites.values().any(|i| {
			i.claim
				.as_ref()
				.is_some_and(|c| !c.declined && c.by == node_pk)
		})
	}

	/// Forgets a join — after it was signed into the doc, or because a human
	/// declined it. Either way the link is closed: a re-post books nothing, it
	/// earns the sentence that says why. The link itself is a tombstone only
	/// at expiry or withdrawal — the roster keeps the fact that it named this
	/// box.
	pub fn del_join(&mut self, keeper: &str, id: InviteId) -> Result<(), DbError> {
		self.assert_super(keeper)?;
		self.joins.remove(&id).ok_or(DbError::NotFound)?;
		let mut rows = Rows {
			joins_del: vec![id],
			..Default::default()
		};
		if let Some(mut invite) = self.invites.get(&id).cloned() {
			if let Some(claim) = &mut invite.claim {
				claim.declined = true;
			}
			self.invites.insert(id, invite.clone());
			rows.invites_put.push(invite);
		}
		self.commit(rows, vec![Op::JoinDel { id }], keeper);
		Ok(())
	}
}

/// 32 hex bytes, and not the all-zero key.
///
/// The zero check is not paranoia about Ed25519's small-order points so much
/// as about empty input: a box that failed to mint a key and posted its
/// zeroed buffer would otherwise be enrolled under a name derived from
/// nothing, and the second such box would collide with the first.
fn parse_node_pk(v: &str) -> Result<[u8; 32], DbError> {
	let mut out = [0u8; 32];
	hex::decode_to_slice(v.trim(), &mut out).map_err(|_| {
		DbError::Custom(
			"A box key is 32 bytes of hex \u{2014} the public half the joining box \
			 minted for itself."
				.into(),
		)
	})?;
	if out == [0u8; 32] {
		return Err(DbError::Custom(
			"That node key is all zeroes, which is what an unminted key looks like. \
			 The joining box hasn't got one yet."
				.into(),
		));
	}
	Ok(out)
}

fn clean_addrs(addrs: Vec<String>) -> Result<Vec<String>, DbError> {
	let addrs: Vec<String> = addrs
		.into_iter()
		.map(|a| a.trim().to_owned())
		.filter(|a| !a.is_empty())
		.collect();
	if addrs.len() > ADDRS_MAX || addrs.iter().any(|a| a.len() > ADDR_LEN_MAX) {
		return Err(DbError::Custom(format!(
			"At most {ADDRS_MAX} addresses of {ADDR_LEN_MAX} characters. The doc \
			 crosses the wire whole, so one box's address list is every box's \
			 bandwidth."
		)));
	}
	Ok(addrs)
}
