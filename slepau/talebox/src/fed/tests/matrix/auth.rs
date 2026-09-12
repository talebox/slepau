//! Floor A, auth's engine cell: the roster folds, sessions verify at any
//! box, and the revocation watermark only grows
//! (`docs/replication.md`, "Identity under replication";
//! `docs/family_implementation.md`, Wave 3b).
//!
//! This module is auth's landing spot. The shared scaffolding is
//! [`super`]'s (`Box_`, `mesh`, `doc_of`, `converged`); a cell here should
//! prove the identity fold — a fact minted at one in-process box, unioned
//! to the other, and read the same on both; a revocation at one box
//! refusing a token at the other.
//!
//! Two in-process auth spines stand in for two boxes: the cell speaks the
//! union verb directly (offer → want → cargo → land, no socket), and the
//! session leg builds the record by hand — a box key each — rather than
//! dragging a pool and a wire in. The published `revoked.json` projection
//! is pinned in auth's own two-box test; here the refusal is read off the
//! fold, which is where the fact lands first.

use ::auth::{
	db::{
		DBAuth,
		invite::{InviteSet, NodeGrant},
		node::{JoinRequest, NodeInviteSet},
		spine::{Op, Rows, Spine as AuthSpine, Stamped, adopt},
	},
	ends,
	session::{self, Signer},
	user::Role,
};
use client::union::{Cargo, Carried, Offer, wanted};
use common::{
	federation::{BoxEntry, Doc, Tier},
	spine::{Fact, seal::Sealer},
	utils::LockRecover,
};
use pool::head::Applied;

use super::*;

fn box_entry(key: [u8; 32], root: bool) -> BoxEntry {
	BoxEntry {
		key,
		household: "house".into(),
		share: 1,
		at: vec![],
		root,
		blind: false,
		mobile: false,
		pin: vec![],
	}
}

/// A record naming two boxes, `north` and `south`, by their real public
/// halves — what both session signers are looked up in.
fn two_box_doc(pk_north: [u8; 32], pk_south: [u8; 32]) -> Doc {
	let north = Doc::node_name(&pk_north);
	let south = Doc::node_name(&pk_south);
	let mut doc = Doc {
		epoch: 1,
		..Doc::bootstrap(&north, pk_north, "house")
	};
	doc.boxes.insert(north, box_entry(pk_north, true));
	doc.boxes.insert(south, box_entry(pk_south, false));
	doc
}

/// A fresh in-process box: a temp dir, a spine, and the DB over it.
fn box_at(what: &str) -> (TmpDir, DBAuth) {
	let dir = TmpDir::new(what);
	let mut db = DBAuth::default();
	adopt(
		&mut db,
		AuthSpine::open(&dir.0.join("auth.spine.redb")).unwrap(),
	);
	(dir, db)
}

/// The union verb's four messages, no socket: `from` offers, `to` asks for
/// what it lacks, the facts ride a `Cargo<Stamped>`, and the caller lands
/// them with [`DBAuth::absorb`].
fn union(from: &AuthSpine, to: &AuthSpine) -> Vec<Fact<Stamped>> {
	let offer = Offer {
		dataset: "auth".into(),
		held: from.held(),
	};
	let want = wanted(&offer, |held| to.has_fact(&held.user, &held.op));
	let cargo: Cargo<Stamped> = Cargo {
		dataset: "auth".into(),
		entries: from
			.cargo(&want.want)
			.into_iter()
			.map(|fact| Carried {
				user: fact.author,
				entry: fact.op,
			})
			.collect(),
	};
	cargo
		.entries
		.iter()
		.map(|carried| Fact::new(carried.user.clone(), carried.entry.clone()))
		.collect()
}

/// The whole roster as one comparable value — the savefile shape, with the
/// `HashMap`-fed arrays (`invites`, `joins`) sorted so two boxes are compared
/// on content, not on insertion order.
fn roster(db: &DBAuth) -> serde_json::Value {
	let mut v = serde_json::to_value(::auth::db::data::DBAuthData::from(db)).unwrap();
	for key in ["invites", "joins", "users"] {
		if let Some(arr) = v.get_mut(key).and_then(serde_json::Value::as_array_mut) {
			arr.sort_by_key(|i| {
				i.get("id")
					.or_else(|| i.get("user"))
					.and_then(serde_json::Value::as_str)
					.map(str::to_owned)
			});
		}
	}
	v
}

/// **The invite is a fold, redeemable at any box** (W6,
/// `docs/family_directory.md`): an admin creates a pending user (or a box
/// grant) at one box; the fact unions to the other; redeeming **there** —
/// no return trip — sets a claim, and the claim plus what it booked folds
/// back. One link, two boxes, one answer: who it named.
#[test]
fn invite_any_box() {
	let (_dir_a, mut a) = box_at("invite_any_a");
	let (_dir_b, mut b) = box_at("invite_any_b");
	a.new_user("john12", "john12", Role::Super).unwrap();

	// ── a person: minted at north, redeemed at south ──
	let member = a
		.new_invite("john12", InviteSet {
			user: "nina".into(),
			..Default::default()
		})
		.unwrap();
	let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
	b.absorb(&facts).unwrap();
	b.redeem_invite(member.id, &member.secret, "", "nina's pass")
		.expect("the box that only holds the fact redeems it");
	assert!(b.login("nina", "nina's pass").is_ok());

	let facts = union(&b.spine().unwrap(), &a.spine().unwrap());
	a.absorb(&facts).unwrap();
	assert!(a.login("nina", "nina's pass").is_ok());
	assert_eq!(
		a.invites[&member.id].claim.as_ref().map(|c| c.by.clone()),
		Some("nina".to_owned()),
		"north folds the claim south made"
	);
	assert_eq!(roster(&a), roster(&b), "one fold, two boxes");

	// ── a box: minted at north, claimed at south, approved at north ──
	let node = a
		.new_node_invite("john12", NodeInviteSet {
			grant: NodeGrant {
				tier: Tier::Member,
				household: "south".into(),
				..Default::default()
			},
			max_age: 0,
		})
		.unwrap();
	let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
	b.absorb(&facts).unwrap();
	let pk = [11u8; 32];
	let join = b
		.redeem_node_invite(JoinRequest {
			secret: node.secret.clone(),
			node_pk: hex::encode(pk),
			household: "east".into(),
			..Default::default()
		})
		.expect("the box that only holds the fact claims it");
	let facts = union(&b.spine().unwrap(), &a.spine().unwrap());
	a.absorb(&facts).unwrap();
	let waiting = a.get_joins("john12").unwrap();
	assert_eq!(waiting.len(), 1, "north has the booking south took");
	assert_eq!(waiting[0].name, join.name);
	assert_eq!(
		a.invites[&node.id].claim.as_ref().map(|c| c.by.clone()),
		Some(hex::encode(pk)),
		"and the link north minted now names that box's key"
	);
	assert_eq!(roster(&a), roster(&b));

	// A replayed offer lands nothing new: the claim is a fact like any other.
	let before = roster(&b);
	assert_eq!(b.absorb(&facts).unwrap(), 0);
	assert_eq!(roster(&b), before);
}

/// **The trim keeps the fold** (W6's residual; `docs/family_cutover.md`
/// §5, the snapshot road). Two in-process boxes and real `Heads`: A founds
/// the household and B learns and seals its facts, A checkpoints with B's
/// floor — dropping the founder from A's log — and then A adopts the claim
/// B made after. The admin is still in A's roster, the booking answers,
/// and A's fold is the fold of every fact.
#[tokio::test(start_paused = true)]
async fn trim_keeps_the_fold() {
	let (mut a, mut b) = (Box_::new("trim_a"), Box_::new("trim_b"));
	// A member-writable auth dataset, so B's own seal is a head A may believe.
	let signed = {
		let seats = vec![
			Seat {
				box_: &a,
				household: "north",
				addr: Some("http://north.trim.test"),
				root: true,
			},
			Seat {
				box_: &b,
				household: "south",
				addr: None,
				root: false,
			},
		];
		let mut doc: Doc = mesh(&seats, 1).parse().unwrap();
		doc.datasets.insert("auth".into(), DatasetEntry {
			write: Some(Write::Member),
			..Default::default()
		});
		SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap()
	};
	b.open(&signed);
	a.open(&signed);

	// The two boxes' auth spines, each in its own home.
	let mut db_a = DBAuth::default();
	adopt(
		&mut db_a,
		AuthSpine::open(&a.dir.join("auth.spine.redb")).unwrap(),
	);
	let mut db_b = DBAuth::default();
	adopt(
		&mut db_b,
		AuthSpine::open(&b.dir.join("auth.spine.redb")).unwrap(),
	);
	let sa = db_a.spine().unwrap();
	let sb = db_b.spine().unwrap();

	// North founds: an admin, and a link south can redeem.
	db_a.new_user("john12", "john12", Role::Super).unwrap();
	let node = db_a
		.new_node_invite("john12", NodeInviteSet {
			grant: NodeGrant {
				tier: Tier::Member,
				household: "south".into(),
				..Default::default()
			},
			max_age: 0,
		})
		.unwrap();

	// South learns the founder's facts and seals them; north believes the head.
	let facts = union(&sa, &sb);
	db_b.absorb(&facts).unwrap();
	let b_head = b.head_saying("auth", 1, Applied::default().with_marks(sb.marks()));
	a.node
		.as_ref()
		.unwrap()
		.heads
		.accept(&b_head)
		.expect("B's seal lands on A");
	let live = a
		.node
		.as_ref()
		.unwrap()
		.heads
		.live_marks("auth", &[b.node_pk])
		.unwrap();
	assert!(live.complete, "B's head is believable");

	// The checkpoint: the base covers the founder, the floor proves them, the
	// log behind the cut goes.
	let mut sealer = Sealer::new(sa.clone());
	sealer.set_floor(Some(live.floor));
	sealer
		.checkpoint(common::utils::get_secs())
		.expect("a checkpoint");
	assert!(
		sa.held().is_empty(),
		"the founder's facts are gone from north's log"
	);

	// South redeems after the trim; north adopts the claim it never held.
	db_b
		.redeem_node_invite(JoinRequest {
			secret: node.secret.clone(),
			node_pk: hex::encode([11u8; 32]),
			household: "south".into(),
			..Default::default()
		})
		.expect("the box that learned the link redeems it");
	let claim = union(&sb, &sa);
	assert!(!claim.is_empty(), "the redemption is fresh to north");
	assert_eq!(db_a.absorb(&claim).unwrap(), claim.len());

	// North's roster survived the trim, its booking answers, and both boxes
	// fold the same whole.
	assert!(
		db_a.users.contains_key("john12"),
		"the founder is still in north's roster"
	);
	assert_eq!(
		db_a.get_joins("john12").unwrap().len(),
		1,
		"the booking south made answers at north"
	);
	assert_eq!(
		serde_json::to_value(sa.fold()).unwrap(),
		serde_json::to_value(sb.fold()).unwrap(),
		"one fold, two boxes, one of them trimmed"
	);
}

/// **One roster, two boxes, one fold.** A person created at north, unioned
/// to south, logs in at south; the two folds read identical. Then the two
/// per-box halves of identity: a session north signed verifies on south
/// because the record names north's key, and dies the epoch that record
/// drops it; and a revocation north made reaches south as a fact and
/// refuses a token issued at or before the mark.
#[test]
fn a_roster_folds_identically_on_both_boxes_and_a_revocation_travels() {
	let (_dir_a, mut a) = box_at("auth_roster_a");
	let (_dir_b, mut b) = box_at("auth_roster_b");
	a.new_user("john12", "john12", Role::Super).unwrap();
	a.new_user("nina", "nina's pass", Role::Member).unwrap();

	// The fact crosses; both boxes read the same roster, and south's door
	// says so with a login.
	let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
	assert_eq!(facts.len(), 2, "both facts ride the cargo");
	assert_eq!(b.absorb(&facts).unwrap(), 2, "both are new to south");
	assert_eq!(roster(&a), roster(&b), "one fold, two boxes");
	let (sara, _) = b
		.login("nina", "nina's pass")
		.expect("south logs in a person it only heard about");
	assert_eq!(sara.user, "nina");

	// ── sessions: one key per box, the record is the CA ──
	let (seed_north, seed_south) = ([21u8; 32], [22u8; 32]);
	let pk_north = common::wire::WireKey::from_bytes(seed_north).public();
	let pk_south = common::wire::WireKey::from_bytes(seed_south).public();
	let doc = two_box_doc(pk_north, pk_south);
	let north = Signer::from_doc(&doc, seed_north).expect("north is in the record");
	let minted =
		ends::mint_with(&sara, &Default::default(), Role::Member, 3600, Some(&north))
			.expect("north is in the record");
	assert_eq!(
		session::resolve(&minted.token, Some(&doc))
			.unwrap()
			.expect("south verifies north's session")
			.0
			.user,
		"nina",
		"a session minted at one box verifies at the other"
	);
	// Evicting north — one epoch that drops its key — kills every token it
	// ever minted, with no shared secret to rotate.
	let mut after = doc.clone();
	after.epoch = 2;
	after.boxes.remove(&Doc::node_name(&pk_north));
	assert!(
		session::resolve(&minted.token, Some(&after))
			.unwrap()
			.is_none(),
		"an evicted box's sessions are refused"
	);

	// ── the revocation watermark, through the fact lane ──
	let at = common::utils::get_secs();
	let post = {
		let held = a.users.get("nina").unwrap();
		let mut guard = held.wlock();
		guard.revoke(at);
		guard.clone()
	};
	a.commit_op(
		Rows::user(post.clone()),
		Op::Revoke { user: post.into() },
		"john12",
	);
	let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
	assert_eq!(facts.len(), 1, "one revocation fact crosses");
	assert_eq!(b.absorb(&facts).unwrap(), 1);
	assert!(
		b.refuses("nina", at),
		"south refuses a token issued at the mark it just learned"
	);
	assert!(
		!b.refuses("nina", at + 1),
		"and a token past it still stands"
	);

	// A replay is a no-op: the fact is its own name, the log does not grow,
	// the fold does not move.
	let before = roster(&b);
	assert_eq!(b.absorb(&facts).unwrap(), 0);
	assert_eq!(roster(&b), before);
}
