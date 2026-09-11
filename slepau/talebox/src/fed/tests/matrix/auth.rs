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
		spine::{Op, Rows, Spine as AuthSpine, Stamped, adopt},
	},
	ends,
	session::{self, Signer},
	user::Role,
};
use client::union::{Cargo, Carried, Offer, wanted};
use common::{
	federation::{BoxEntry, Doc},
	spine::Fact,
	utils::LockRecover,
};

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

/// The whole roster as one comparable value — the savefile shape.
fn roster(db: &DBAuth) -> serde_json::Value {
	serde_json::to_value(::auth::db::data::DBAuthData::from(db)).unwrap()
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
		ends::mint_with(&sara, &Default::default(), Role::Member, 3600, Some(&north));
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
