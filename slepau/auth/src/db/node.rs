//! **The join ceremony, DB half.** Node invites and the joins they become.
//!
//! Three steps, and each one is a different person doing a different thing:
//!
//! ```text
//! 1. mint     a human holding root hands out a link  → Invite{kind: Node}
//! 2. redeem   the joining box presents it, with the  → Join (secret burned)
//!             node key it minted for itself
//! 3. approve  a human holding root signs epoch+1     → the doc  (crate::fed)
//! ```
//!
//! Only step 3 touches the placement doc, and it lives in [`crate::fed`]
//! with the root key. Everything here is bookkeeping — deliberately, because
//! a redemption that *also* enrolled a node would mean whoever holds the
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
//! [`Join::name`] is derived from the node key with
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
	invite::{Invite, InviteId, InviteKind, NodeGrant, invite_age, mint_secret},
	spine::{Op, Rows},
};

/// Most addresses a joining box may list, and the longest each may be.
///
/// Bounded because these land in the placement doc, which crosses the wire
/// whole and has a size ceiling (`common::wire::WIRE_MAX_BYTES`): a box that
/// could list a hundred addresses could make the doc undeliverable to
/// everyone else.
const ADDRS_MAX: usize = 4;
const ADDR_LEN_MAX: usize = 200;

/// What the keeper posts to mint a node invite.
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

/// What listing a node invite shows. Never the secret, not even its hash.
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
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct JoinRequest {
	pub id: InviteId,
	pub secret: String,
	/// The public half of the node key the box minted for itself. It never
	/// sends the secret half, and this node never asks for one.
	pub node_pk: String,
	/// Where to dial it back. May be empty: a box behind NAT is reached
	/// through its lasna address or not at all, and the doc says so by
	/// listing nothing.
	pub addrs: Vec<String>,
}

/// A box that presented a valid enrollment secret and is waiting for a
/// human holding root to sign it into the doc.
///
/// A record, not a doc change: nothing here has moved a pen, joined a
/// federation, or handed over a key.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Join {
	/// The invite's id, so the quint on the approver's screen is the quint
	/// on the link they handed out.
	pub id: InviteId,
	/// One quint, derived from the node key. See the module docs.
	pub name: String,
	#[serde(with = "hex::serde")]
	pub node_pk: [u8; 32],
	pub addrs: Vec<String>,
	/// The tier the invite offered, carried forward unchanged.
	pub grant: NodeGrant,
	/// Admin that minted the invite, for the audit trail.
	pub issuer: String,
	/// Second the box redeemed. A join nobody has looked at in a week is
	/// worth noticing on the screen.
	pub at: u64,
}

impl DBAuth {
	/// Mints a single-use node enrollment link.
	///
	/// The household is required rather than defaulted: `spread` counts
	/// households, so a node without one is a node the pool cannot honestly
	/// place a second copy away from — and `Doc::check` would refuse the
	/// signature later, after the link had already been handed out.
	pub fn new_node_invite(
		&mut self,
		keeper: &str,
		v: NodeInviteSet,
	) -> Result<NodeInviteSecret, DbError> {
		self.assert_super(keeper)?;
		let household = v.grant.household.trim().to_owned();
		if household.is_empty() {
			return Err(DbError::Custom(
				"A node needs a household \u{2014} the unit `spread` counts. Two copies \
				 in one house are one fire, so a box with no house can't be counted \
				 away from another."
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
			.filter(|i| i.kind == InviteKind::Node && !i.expired(now));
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

	/// **Burns the link and records the join.** The public door's whole job.
	///
	/// One `&mut self` call, exactly like [`DBAuth::redeem_invite`], so two
	/// boxes racing the same link produce one join and one refusal rather
	/// than two nodes claiming one invite's tier.
	pub fn redeem_node_invite(&mut self, v: JoinRequest) -> Result<Join, DbError> {
		let now = get_secs();
		let node_pk = parse_node_pk(&v.node_pk)?;
		let addrs = clean_addrs(v.addrs)?;

		let (grant, issuer) = {
			let invite = self.invites.get(&v.id).ok_or(DbError::NotFound)?;
			if invite.expired(now) || invite.kind != InviteKind::Node {
				return Err(DbError::NotFound);
			}
			invite.verify(&v.secret)?;
			(invite.node.clone(), invite.issuer.to_owned())
		};

		let join = Join {
			id: v.id,
			name: Doc::node_name(&node_pk),
			node_pk,
			addrs,
			grant,
			issuer,
			at: now,
		};

		// Burned. Same write lock as the verify above it.
		self.invites.remove(&v.id);
		self.joins.insert(join.id, join.clone());
		self.commit(
			Rows {
				invites_del: vec![v.id],
				joins_put: vec![join.clone()],
				..Default::default()
			},
			vec![Op::NodeInviteRedeem {
				id: v.id,
				join: Box::new(join.clone()),
			}],
			&join.name,
		);
		Ok(join)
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

	/// **Is this join still booked?** Nobody's cookie, and no record either —
	/// the answer is one bit.
	///
	/// The joining box has no account, so it cannot ask [`Self::get_join`];
	/// and until it can ask *something*, a decline and a keeper who hasn't
	/// clicked yet are the same 404 on `/fed/doc`. Existence is all it needs
	/// to tell those apart, and existence is all this gives: the id was minted
	/// onto a link that already travelled by text message, and the secret
	/// burned at redemption.
	pub fn join_pending(&self, id: InviteId) -> bool { self.joins.contains_key(&id) }

	/// Forgets a join — after it was signed into the doc, or because a human
	/// declined it. Either way the secret is already gone.
	pub fn del_join(&mut self, keeper: &str, id: InviteId) -> Result<(), DbError> {
		self.assert_super(keeper)?;
		self.joins.remove(&id).ok_or(DbError::NotFound)?;
		self.commit(
			Rows {
				joins_del: vec![id],
				..Default::default()
			},
			vec![Op::JoinDel { id }],
			keeper,
		);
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
			"A node key is 32 bytes of hex \u{2014} the public half the joining box \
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
