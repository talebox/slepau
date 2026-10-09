//! The ceremonies, without a browser: a real root key, a real pool folder,
//! a real signed doc on disk. Nothing here is mocked, because the thing
//! being tested is a signature.

use std::{
	collections::BTreeSet,
	fs,
	path::{Path, PathBuf},
};

use common::{
	federation::{Doc, Fed, Tier},
	wire::{Wire, WireHandle},
};
use pool::{release::RootKey, seal::read_key32};
use tokio::sync::broadcast;

use super::*;
use crate::db::{invite::NodeGrant, node::Join};

/// A folder of our own in the repo's gitignored `.tmp/`, emptied first.
///
/// Fixed rather than per-run for the reason `crate::test_env` spells out:
/// a failed run's doc, epoch file and keys are still there to be looked at,
/// and nothing accumulates in `/tmp` that nobody ever reclaims.
fn tmp(test: &str) -> PathBuf {
	let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.tmp"))
		.join(format!("test_auth_fed_{test}"));
	fs::remove_dir_all(&dir).ok();
	fs::create_dir_all(&dir).unwrap();
	dir
}

/// A node key whose first two bytes — the ones [`Doc::node_name`] reads —
/// are distinct per `n`, so two test nodes never collide on a name.
fn key(n: u8) -> [u8; 32] {
	let mut k = [0u8; 32];
	k[0] = n;
	k[1] = n.wrapping_mul(31).wrapping_add(7);
	k[31] = n;
	k
}

/// A founding box: root key minted, pool folder made, epoch-1 doc signed.
///
/// The founder's own door is written at epoch 1 — `check` refuses a record
/// nobody can dial, and a founding record with no address is exactly that.
fn founded(test: &str, node_pk: [u8; 32]) -> (PathBuf, Ceremony) {
	let dir = tmp(test);
	let secret = dir.join("root.k");
	let public = dir.join("root.pub");
	let root = RootKey::load_or_mint(&secret, &public).unwrap();
	let fed = Fed::open(&dir, root.public()).unwrap();
	let name = Doc::node_name(&node_pk);
	fed
		.sign(
			&root,
			&Doc::bootstrap_at(&name, node_pk, "north", vec![
				"http://north.example:4000".into(),
			]),
		)
		.unwrap();
	(dir.clone(), Ceremony::at(&dir, &public, &secret, node_pk))
}

/// The same box with a transport draining its wire — what the `talebox`
/// bin's [`Ceremony::with_wire`] hands over.
///
/// The receiver comes back because it *is* the wire: a `WireHandle` with
/// nothing subscribed reports itself unwired, which is the honest answer and
/// the one that makes every flip need a death attestation. Dropping it here
/// would silently undo the thing under test.
fn founded_wired(
	test: &str,
	node_pk: [u8; 32],
) -> (PathBuf, Ceremony, broadcast::Receiver<Wire>) {
	let (dir, ceremony) = founded(test, node_pk);
	let wire = WireHandle::new();
	let rx = wire.subscribe();
	(dir, ceremony.with_wire(wire), rx)
}

/// [`founded`] for a box that knows where its own door is — what first boot
/// writes when `TALEBOX_ADDR` (or a bound, non-wildcard front door) says so.
fn founded_at(test: &str, node_pk: [u8; 32], addrs: &[&str]) -> (PathBuf, Ceremony) {
	let dir = tmp(test);
	let secret = dir.join("root.k");
	let public = dir.join("root.pub");
	let root = RootKey::load_or_mint(&secret, &public).unwrap();
	let fed = Fed::open(&dir, root.public()).unwrap();
	let name = Doc::node_name(&node_pk);
	let doc = Doc::bootstrap_at(
		&name,
		node_pk,
		"north",
		addrs.iter().map(|a| a.to_string()).collect(),
	);
	fed.sign(&root, &doc).unwrap();
	(dir.clone(), Ceremony::at(&dir, &public, &secret, node_pk))
}

/// The `talebox` bin at the first approval of a fresh household: a node that
/// can dial (its `Gossip` on the plane — pinned here as the fencer) and a
/// wire nobody is draining yet, because the box being approved has no doc to
/// dial with until this very signature reaches it.
fn with_a_node(ceremony: Ceremony) -> Ceremony {
	ceremony
		.with_wire(WireHandle::new())
		.with_fencer(confirms())
}

fn grant(tier: Tier, household: &str) -> NodeGrant {
	NodeGrant {
		tier,
		household: household.into(),
		..Default::default()
	}
}

/// What the public door produces: a booking, with the secret already burned.
fn join(node_pk: [u8; 32], grant: NodeGrant) -> Join {
	Join {
		id: Default::default(),
		name: Doc::node_name(&node_pk),
		node_pk,
		addrs: vec![],
		household: String::new(),
		grant,
		issuer: "john12".into(),
		at: 0,
	}
}

fn reachable(node_pk: [u8; 32], grant: NodeGrant) -> Join {
	Join {
		addrs: vec!["https://south.example:4000".into()],
		..join(node_pk, grant)
	}
}

/// The doc as a *fresh reader* sees it: read off disk and verified against
/// the root public key, not taken from the cache that just wrote it.
fn as_verified(dir: &Path) -> std::sync::Arc<Doc> {
	let root = read_key32(&dir.join("root.pub")).unwrap().unwrap();
	Fed::open(dir, root)
		.expect("the doc on disk verifies against the root key")
		.doc()
		.expect("a doc in force")
}

/// A node whose old owner answers — the beacon came back with the new
/// epoch — or one whose old owner never does. What the flip does with each
/// word is the subject; the dial itself is `talebox`'s, pinned there.
struct Fencer(Result<&'static str, &'static str>);

impl common::gossip::Gossip for Fencer {
	fn take_doc(&self, _: &str, _: &SignedDoc) -> bool { true }
	fn take_head(&self, _: &str, _: &pool::head::SignedHead) -> bool { true }
	fn fence_owner<'a>(
		&'a self,
		name: &'a str,
		doc: &'a Doc,
		_: &'a SignedDoc,
	) -> std::pin::Pin<
		Box<dyn std::future::Future<Output = Result<String, String>> + Send + 'a>,
	> {
		let word = self
			.0
			.map(|ok| format!("{name} \u{2014} {ok} {}", doc.epoch))
			.map_err(|err| format!("{name} \u{2014} {err}"));
		Box::pin(async move { word })
	}
}

/// The old owner "confirms" — and while it is doing so, an approval lands
/// on this same box through auth's other door: a second face over the same
/// folder, as a click is. Epoch N+1 is taken by the time the flip comes
/// back with its own N+1.
struct RacedByAnApproval(PathBuf);

impl common::gossip::Gossip for RacedByAnApproval {
	fn take_doc(&self, _: &str, _: &SignedDoc) -> bool { true }
	fn take_head(&self, _: &str, _: &pool::head::SignedHead) -> bool { true }
	fn fence_owner<'a>(
		&'a self,
		name: &'a str,
		_: &'a Doc,
		_: &'a SignedDoc,
	) -> std::pin::Pin<
		Box<dyn std::future::Future<Output = Result<String, String>> + Send + 'a>,
	> {
		let dir = &self.0;
		Ceremony::at(dir, &dir.join("root.pub"), &dir.join("root.k"), key(1))
			.approve(&join(key(15), grant(Tier::Member, "east")))
			.expect("the racing approval signs");
		Box::pin(async move { Ok(format!("{name} \u{2014} confirmed")) })
	}
}

/// A node that must never be asked: a flip attested dead has nobody to
/// dial, and dialing anyway is fifteen seconds per address spent on a box
/// a human already said is gone.
struct MustNotDial;

impl common::gossip::Gossip for MustNotDial {
	fn take_doc(&self, _: &str, _: &SignedDoc) -> bool { true }
	fn take_head(&self, _: &str, _: &pool::head::SignedHead) -> bool { true }
	fn fence_owner<'a>(
		&'a self,
		name: &'a str,
		_: &'a Doc,
		_: &'a SignedDoc,
	) -> std::pin::Pin<
		Box<dyn std::future::Future<Output = Result<String, String>> + Send + 'a>,
	> {
		panic!("a flip attested dead dialed '{name}' anyway");
	}
}

fn confirms() -> std::sync::Arc<dyn common::gossip::Gossip> {
	std::sync::Arc::new(Fencer(Ok("confirmed epoch")))
}

fn silent() -> std::sync::Arc<dyn common::gossip::Gossip> {
	std::sync::Arc::new(Fencer(Err(
		"the doc went out and it never beaconed the new epoch back",
	)))
}

#[test]
fn approving_a_join_signs_exactly_one_epoch() {
	let (dir, ceremony) = founded("approve", key(1));
	let before = ceremony.doc().unwrap().epoch;

	let join = join(key(2), grant(Tier::Member, "south"));
	let approved = ceremony.approve(&join).unwrap();

	assert_eq!(approved.epoch, before + 1, "one click, one epoch");
	assert_eq!(approved.tier, Tier::Member);

	let doc = as_verified(&dir);
	assert_eq!(doc.epoch, before + 1);
	let entry = doc.node(&join.name).expect("the new node is in the doc");
	assert_eq!(entry.tier(), Tier::Member, "at the tier its invite offered");
	assert_eq!(entry.household, "south");
	assert_eq!(entry.key, key(2));
	assert_eq!(entry.pin.len(), 0, "a join places no data");
}

#[test]
fn a_blind_holder_invite_never_grants_member_caps() {
	let (dir, ceremony) = founded("blind", key(1));
	let join = join(key(3), grant(Tier::Blind, "east"));
	let approved = ceremony.approve(&join).unwrap();
	assert_eq!(approved.tier, Tier::Blind);

	// And the record entry it became, read back verified.
	let doc = as_verified(&dir);
	let entry = doc.node(&join.name).unwrap();
	assert_eq!(entry.tier(), Tier::Blind);
	assert!(
		entry.blind && !entry.root,
		"blind is exactly the absence of the member's key"
	);
	assert!(
		!entry.serves(),
		"a blind holder never hands a browser plaintext"
	);
	assert!(
		doc.blind_holders().iter().any(|(n, _)| *n == join.name),
		"and it counts as one"
	);

	// The ceremony's own account of what still has to travel says the
	// family key does not — which is the custody line, in a field.
	assert!(
		approved.keys.iter().all(|k| k.key != "family.k"),
		"a blind holder is never promised the key that unseals"
	);
}

/// A founding box with a pool of its own and its node key on disk — what
/// [`Ceremony::open`] hands over in the `talebox` bin, and what lets an
/// approval seal the family key. Leaked, because that is the shape the
/// process pool has (`common::init::pool`).
fn founded_with_keys(
	test: &str,
) -> (PathBuf, Ceremony, broadcast::Receiver<Wire>, &'static Pool) {
	let dir = tmp(test);
	let pool: &'static Pool = Box::leak(Box::new(
		Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k")).unwrap(),
	));
	let secret = dir.join("root.k");
	let public = dir.join("root.pub");
	let root = RootKey::load_or_mint(&secret, &public).unwrap();
	let fed = Fed::open(&dir, root.public()).unwrap();
	let me = pool.node_public();
	fed
		.sign(
			&root,
			&Doc::bootstrap_at(&Doc::node_name(&me), me, "north", vec![
				"http://north.example:4000".into(),
			]),
		)
		.unwrap();
	let wire = WireHandle::new();
	let rx = wire.subscribe();
	let ceremony = Ceremony::at(&dir, &public, &secret, me)
		.with_wire(wire)
		.with_keys(pool, &dir.join("node.k"));
	(dir, ceremony, rx, pool)
}

/// A joiner with a pool of its own: the node key it posts, and the minted
/// family key the household's has to replace.
fn joiner_pool(dir: &Path, name: &str) -> Pool {
	let keys = dir.join(name);
	Pool::open_at(
		keys.join("pool"),
		&keys.join("family.k"),
		&keys.join("node.k"),
	)
	.unwrap()
}

/// Promise 5 at the click: approving a member puts the family key on the
/// wire right behind the doc — sealed to that box's node key, signed by
/// this one, under the epoch just signed — and the screen says so.
#[test]
fn approving_a_member_sends_the_family_key_sealed_to_it() {
	let (dir, ceremony, mut rx, pool) = founded_with_keys("key_member");
	let south = joiner_pool(&dir, "south");
	let approved = ceremony
		.approve(&join(south.node_public(), grant(Tier::Member, "south")))
		.unwrap();
	assert!(
		approved.keys.iter().any(|k| k.key == "family.k"
			&& k.how.contains("wire")
			&& !k.how.contains("by hand")),
		"the screen describes what actually happens: {:?}",
		approved.keys
	);

	let doc = match rx.try_recv().unwrap() {
		Wire::Doc(doc) => doc,
		other => panic!("the doc leaves first, not a {}", other.kind()),
	};
	let key = match rx.try_recv().unwrap() {
		Wire::Key(key) => key,
		other => panic!("then the key, not a {}", other.kind()),
	};
	assert_eq!(key.from, ceremony.me().unwrap());
	assert_eq!(
		key.epoch,
		doc.parse().unwrap().epoch,
		"sealed under the epoch just signed"
	);
	assert_eq!(key.to, south.node_public());
	key
		.verify(&pool.node_public(), &south.node_public())
		.expect("signed by this box's node key");

	assert_ne!(south.family_key_id(), pool.family_key_id());
	assert_eq!(key.open(&south).unwrap(), pool::Installed::Replaced);
	assert_eq!(
		south.family_key_id(),
		pool.family_key_id(),
		"south seals under the household's key"
	);
	assert_eq!(
		fs::read(dir.join("south/family.k")).unwrap(),
		fs::read(dir.join("family.k")).unwrap(),
		"byte for byte"
	);
}

// ── FED-11: the approval says whether a wire will form ──────────────────

/// At the first approval of a fresh household nobody is connected — the
/// joiner has no doc to dial with until this signature reaches it — so "is
/// a peer draining the wire right now" answers *no* for every first join and
/// the screen told a family to copy `doc.json` by hand. The honest question
/// is whether the doc names a road: this box lists an address, so the new
/// box dials it, and the doc and the family key ride that wire.
#[test]
fn an_approval_on_a_box_with_an_address_says_the_wire_will_form() {
	let (_, ceremony) = founded_at("road_mine", key(1), &["http://north.example:4000"]);
	let ceremony = with_a_node(ceremony);
	let approved = ceremony
		.approve(&join(key(2), grant(Tier::Member, "south")))
		.unwrap();
	assert!(
		approved.delivered,
		"this box has an address, so the new box dials it: {}",
		approved.why
	);
	assert!(
		approved.why.contains("north.example"),
		"the sentence names the road: {}",
		approved.why
	);
}

/// The joiner's road is written into the record, not just shown on the
/// approval screen: the join posts it and the next epoch carries it.
#[test]
fn a_joiner_that_lists_an_address_has_it_in_the_record() {
	let (_, ceremony) = founded("road_theirs", key(1));
	let ceremony = with_a_node(ceremony);
	let approved = ceremony
		.approve(&reachable(key(2), grant(Tier::Member, "south")))
		.unwrap();
	assert!(approved.delivered, "{}", approved.why);

	let doc = ceremony.doc().unwrap();
	let peer = doc.node(&approved.node).unwrap();
	assert_eq!(
		peer.at,
		vec!["https://south.example:4000"],
		"the joiner's road is in the record"
	);
	assert!(
		doc.wire_between(&ceremony.me().unwrap(), &approved.node),
		"and a wire can form between the two"
	);
}

/// No road to the joiner: the record names none for it, so the hand-over
/// has to wait for it to dial us — and the answer says so instead of
/// pretending a delivery happened. (A record where *nobody* can be dialed
/// is refused by `check` before a signature exists, so this is the direction
/// that can still be missing: the joiner's.)
#[test]
fn a_joiner_with_no_address_cannot_be_handed_the_doc() {
	let (_, ceremony, _rx) = founded_wired("road_none", key(1));
	let join = join(key(2), grant(Tier::Member, "south"));
	let doc = ceremony.doc().unwrap();
	let deliverable = ceremony.deliverable(&doc, &join.name);
	assert!(
		!deliverable.ok,
		"no address for the joiner: {}",
		deliverable.why
	);
	assert!(
		deliverable.why.contains("no address"),
		"the sentence says what is missing: {}",
		deliverable.why
	);
}

/// A box with no transport at all — the standalone `auth` binary — is the
/// one place "copy doc.json by hand" is still the truth.
#[test]
fn an_approval_on_a_box_with_no_transport_says_the_doc_stays_here() {
	let (_, ceremony) =
		founded_at("road_no_transport", key(1), &["http://north.example:4000"]);
	let approved = ceremony
		.approve(&join(key(2), grant(Tier::Member, "south")))
		.unwrap();
	assert!(!approved.delivered, "{}", approved.why);
	assert!(
		approved.why.contains("doc.json"),
		"a box with nothing to carry a doc says how it travels instead: {}",
		approved.why
	);
}

/// …and approving a blind holder puts nothing but the doc on it. Not a
/// key it couldn't open — no key at all: the tier the signed doc records
/// gates the send, so the message is never built.
#[test]
fn approving_a_blind_holder_sends_no_key_at_all() {
	let (dir, ceremony, mut rx, _pool) = founded_with_keys("key_blind");
	let east = joiner_pool(&dir, "east");
	ceremony
		.approve(&join(east.node_public(), grant(Tier::Blind, "east")))
		.unwrap();
	assert!(matches!(rx.try_recv(), Ok(Wire::Doc(_))));
	assert!(
		matches!(rx.try_recv(), Err(broadcast::error::TryRecvError::Empty)),
		"a blind holder is sent no key"
	);
}

#[test]
fn a_join_is_refused_twice_over() {
	let (_, ceremony) = founded("twice", key(1));
	let join = join(key(4), grant(Tier::Member, "south"));
	ceremony.approve(&join).unwrap();

	let refused = ceremony.approve(&join).unwrap_err();
	assert!(refused.why.contains("already enrolled"), "{refused:?}");
}

#[tokio::test]
async fn a_flip_it_cannot_fence_needs_a_death_attested() {
	let (dir, ceremony) = founded("flip", key(1));
	let me = ceremony.me().unwrap();
	let peer = join(key(5), grant(Tier::Member, "south"));
	ceremony.approve(&peer).unwrap();

	// A dataset the peer owns. Taking it means fencing the peer, and this
	// box has no wire to tell it with.
	let dataset = "tank";
	ceremony.seed_owner(dataset, &peer.name).unwrap();
	let refused = ceremony.flip(dataset, &me, false, false).await.unwrap_err();
	assert!(refused.why.contains("no wire"), "{refused:?}");
	assert!(refused.hint.contains("dead"), "and it names the way out");
	assert_eq!(
		as_verified(&dir).owner_of(dataset),
		Some(peer.name.as_str()),
		"a refused flip signs nothing"
	);

	// The dry run still answers, and answers with the reason the button is
	// dead — a page that can't say why is a page that gets clicked harder.
	let epoch = ceremony.doc().unwrap().epoch;
	let plan = ceremony.flip(dataset, &me, false, true).await.unwrap();
	assert!(!plan.deliverable.ok && !plan.signed);
	assert_eq!(plan.from, peer.name);
	assert_eq!(plan.epoch, epoch, "a dry run doesn't move the epoch");

	// With a human attesting death, it goes through — at epoch+1.
	let plan = ceremony.flip(dataset, &me, true, false).await.unwrap();
	assert!(plan.signed && plan.dead);
	assert_eq!(plan.epoch, epoch + 1);
	assert!(
		plan.fenced.contains("not dialed"),
		"a corpse is not dialed, and the plan says so: {}",
		plan.fenced
	);
	assert_eq!(as_verified(&dir).owner_of(dataset), Some(me.as_str()));
}

#[tokio::test]
async fn checkout_and_return_round_trip() {
	let (dir, ceremony, _wire) = founded_wired("flip_self", key(1));
	let ceremony = ceremony.with_fencer(confirms());
	let me = ceremony.me().unwrap();
	let peer = reachable(key(6), grant(Tier::Member, "south"));
	ceremony.approve(&peer).unwrap();

	// Our own dataset, checked out to the peer. No attestation, and not
	// because of the wire: the node here takes the doc before the request
	// returns, so there is nothing to deliver anywhere.
	let dataset = "tank";
	ceremony.seed_owner(dataset, &me).unwrap();
	let plan = ceremony
		.flip(dataset, &peer.name, false, false)
		.await
		.unwrap();
	assert!(plan.deliverable.ok, "{}", plan.deliverable.why);
	assert!(
		plan.deliverable.why.contains("this box"),
		"{}",
		plan.deliverable.why
	);
	assert_eq!(
		(plan.from.as_str(), plan.to.as_str()),
		(me.as_str(), peer.name.as_str()),
		"the pen moved the way the click said"
	);
	assert_eq!(
		as_verified(&dir).owner_of(dataset),
		Some(peer.name.as_str())
	);

	// Taking it back fences the *peer*, so it needs a deliverable doc — a
	// wire and an address, which this pair has — and the peer's word.
	let plan = ceremony.flip(dataset, &me, false, false).await.unwrap();
	assert!(plan.deliverable.ok, "{}", plan.deliverable.why);
	assert!(plan.fenced.contains("confirmed"), "{}", plan.fenced);
	assert_eq!(
		(plan.from.as_str(), plan.to.as_str()),
		(peer.name.as_str(), me.as_str()),
		"and the way back is a flip like any other"
	);
	let doc = as_verified(&dir);
	assert_eq!(doc.owner_of(dataset), Some(me.as_str()));
	assert_eq!(
		doc.datasets.get(dataset).and_then(|e| e.write.as_ref()),
		Some(&Write::Boxes(vec![me.clone()])),
		"a flip back writes the new owner's name; there is no prefix to fall \
		 back to, so the exception stays and now names us"
	);
}

#[tokio::test]
async fn a_peer_with_no_address_is_not_deliverable_even_over_a_wire() {
	let (_, ceremony, _wire) = founded_wired("flip_no_addr", key(1));
	let me = ceremony.me().unwrap();
	// A box behind NAT that dials us: nothing in the doc to dial back.
	let peer = join(key(10), grant(Tier::Member, "south"));
	ceremony.approve(&peer).unwrap();
	let dataset = "tank";
	ceremony.seed_owner(dataset, &peer.name).unwrap();

	let refused = ceremony.flip(dataset, &me, false, false).await.unwrap_err();
	assert!(refused.why.contains("no address"), "{refused:?}");
}

/// **A flip that raced an approval is refused, not forked.** The flip mints
/// N+1 from the doc it planned on, fences the old owner for up to fifteen
/// seconds, and only then accepts — and an approval that landed meanwhile
/// signed N+1 too. Accepting by epoch alone met the two at the tiebreak:
/// either the flip was refused after the old owner had already taken it,
/// or the flip won by digest and the enrollment vanished. Accepting **from
/// the base the edit was made on** refuses the flip instead, keeps the
/// approval, and says what the old owner is holding.
#[tokio::test]
async fn a_flip_that_raced_an_approval_is_refused_rather_than_forked() {
	let (dir, ceremony, _wire) = founded_wired("flip_raced", key(1));
	let me = ceremony.me().unwrap();
	let peer = reachable(key(14), grant(Tier::Member, "south"));
	ceremony.approve(&peer).unwrap();
	let dataset = "tank";
	ceremony.seed_owner(dataset, &peer.name).unwrap();
	let east = Doc::node_name(&key(15));

	let ceremony = ceremony
		.with_live([peer.name.clone()].into_iter().collect())
		.with_fencer(std::sync::Arc::new(RacedByAnApproval(dir.clone())));
	let refused = ceremony.flip(dataset, &me, false, false).await.unwrap_err();
	assert!(
		refused.why.contains("never took force"),
		"the old owner holds a doc that never took force, and the sentence says so: \
		 {refused:?}"
	);
	assert!(
		refused.hint.contains("again"),
		"and the way out is a flip signed from the doc in force: {refused:?}"
	);

	let doc = as_verified(&dir);
	assert!(
		doc.boxes.contains_key(&east),
		"the approval that landed first stands"
	);
	assert_eq!(
		doc.owner_of(dataset),
		Some(peer.name.as_str()),
		"the flip signed nothing into force"
	);
	assert_eq!(
		doc.epoch, 4,
		"the racing approval's epoch (the seed spent one before it), and the \
		 flip's never took force"
	);
}

/// **A flip attested dead dials nobody.** The ledger said `dead` skips the
/// fence; it skipped only the *refusal* — every address was still dialed,
/// fifteen seconds each, before the human's word was taken. A corpse has
/// nobody to confirm, so the dial is skipped outright and the plan says so.
#[tokio::test]
async fn a_flip_attested_dead_dials_nobody() {
	let (dir, ceremony, _wire) = founded_wired("flip_dead_no_dial", key(1));
	let me = ceremony.me().unwrap();
	let peer = reachable(key(16), grant(Tier::Member, "south"));
	ceremony.approve(&peer).unwrap();
	let dataset = "tank";
	ceremony.seed_owner(dataset, &peer.name).unwrap();

	let plan = ceremony
		.with_live([peer.name.clone()].into_iter().collect())
		.with_fencer(std::sync::Arc::new(MustNotDial))
		.flip(dataset, &me, true, false)
		.await
		.unwrap();
	assert!(plan.signed && plan.dead);
	assert!(
		plan.fenced.contains("dead") && !plan.fenced.contains("never confirmed"),
		"the plan says the old owner was not dialed, not that it failed to answer: {}",
		plan.fenced
	);
	assert_eq!(as_verified(&dir).owner_of(dataset), Some(me.as_str()));
}

/// **A flip whose old owner never confirms opens nobody** (FED-4b).
///
/// Deliverable is the pre-check — a wire, an address, a beacon lately —
/// and it used to be the whole check: the doc went out as a broadcast the
/// wire may drop, and the new owner opened on it whether or not the old
/// one ever read it. The fence is the old owner's own word, and without
/// it nothing is signed into force and nothing reaches the wire.
#[tokio::test]
async fn a_flip_whose_old_owner_never_confirms_signs_nothing() {
	let (dir, ceremony, mut wire) = founded_wired("flip_unconfirmed", key(1));
	let me = ceremony.me().unwrap();
	let peer = reachable(key(13), grant(Tier::Member, "south"));
	ceremony.approve(&peer).unwrap();
	while wire.try_recv().is_ok() {} // the approval's own doc, drained
	let dataset = "tank";
	ceremony.seed_owner(dataset, &peer.name).unwrap();
	let epoch = ceremony.doc().unwrap().epoch;

	let ceremony = ceremony
		.with_live([peer.name.clone()].into_iter().collect())
		.with_fencer(silent());
	let refused = ceremony.flip(dataset, &me, false, false).await.unwrap_err();
	assert!(refused.why.contains("never confirmed"), "{refused:?}");
	assert!(refused.hint.contains("dead"), "and it names the way out");

	let doc = as_verified(&dir);
	assert_eq!(
		doc.owner_of(dataset),
		Some(peer.name.as_str()),
		"nothing signed"
	);
	assert_eq!(doc.epoch, epoch, "no epoch spent");
	assert!(
		wire.try_recv().is_err(),
		"and nothing went out for the new owner to open on"
	);

	// The same flip, once the old owner answers: it takes force, the wire
	// carries it, and the report says what the old owner said.
	let ceremony = ceremony.with_fencer(confirms());
	let plan = ceremony.flip(dataset, &me, false, false).await.unwrap();
	assert!(plan.fenced.contains("confirmed epoch"), "{}", plan.fenced);
	assert_eq!(plan.epoch, epoch + 1);
	assert_eq!(as_verified(&dir).owner_of(dataset), Some(me.as_str()));
	assert!(
		matches!(wire.try_recv(), Ok(Wire::Doc(signed)) if signed.epoch().unwrap() == epoch + 1),
		"the confirmed doc reaches everybody else"
	);
}

/// **A blind holder cannot hold a pen.** Owning means serving reads and
/// taking writes in plaintext, and a blind holder has no key to unseal what
/// it holds — so the screen offers it and the endpoint refuses it, rather
/// than the doc gaining an owner nobody can read.
#[tokio::test]
async fn a_flip_to_a_blind_holder_is_refused() {
	let (_, ceremony, _wire) = founded_wired("flip_blind", key(1));
	let blind = reachable(key(11), grant(Tier::Blind, "east"));
	ceremony.approve(&blind).unwrap();

	// A dry run too: this is a fact about the doc, not about the network, so
	// the preview must say it before the button is ever live.
	for dry_run in [true, false] {
		let refused = ceremony
			.flip("tank", &blind.name, false, dry_run)
			.await
			.unwrap_err();
		assert!(refused.why.contains("blind"), "{refused:?}");
		assert!(refused.hint.contains("member tier"), "{refused:?}");
	}
	// …and not even with a death attested. `--dead` buys past an
	// undeliverable fence, not past a node that cannot be an owner.
	assert!(
		ceremony
			.flip("tank", &blind.name, true, false)
			.await
			.is_err()
	);
}

/// **An address is where a box would answer, not evidence that it does.**
///
/// The flip screen's whole claim is that the ex-owner will read the doc that
/// takes its pen. A peer that has been off for a week still has its address
/// in the doc, so the wire-plus-address test passes and the push goes out
/// into nothing — which is the flip that makes two pens while the page says
/// "delivered".
#[tokio::test]
async fn a_peer_that_stopped_beaconing_is_not_deliverable() {
	let (dir, ceremony, _wire) = founded_wired("flip_silent", key(1));
	let me = ceremony.me().unwrap();
	let peer = reachable(key(12), grant(Tier::Member, "south"));
	ceremony.approve(&peer).unwrap();
	let dataset = "tank";
	ceremony.seed_owner(dataset, &peer.name).unwrap();

	// A second face onto the same box, with the wire up and the doc naming
	// an address — and nobody having heard a beacon from it. `rx` is held
	// for the whole test on purpose: dropping it is what makes a wire look
	// unwired, which would refuse for the wrong reason.
	let wire = WireHandle::new();
	let _rx = wire.subscribe();
	let face = |live: BTreeSet<String>| {
		Ceremony::at(&dir, &dir.join("root.pub"), &dir.join("root.k"), key(1))
			.with_wire(wire.clone())
			.with_live(live)
			.with_fencer(confirms())
	};

	let refused = face(Default::default())
		.flip(dataset, &me, false, false)
		.await
		.unwrap_err();
	assert!(refused.why.contains("not beaconed"), "{refused:?}");
	assert_eq!(
		as_verified(&dir).owner_of(dataset),
		Some(peer.name.as_str()),
		"a refused flip signs nothing"
	);

	// The same box, once it says something: the fence lands and the pen
	// moves with no attestation at all.
	let plan = face([peer.name.clone()].into_iter().collect())
		.flip(dataset, &me, false, false)
		.await
		.unwrap();
	assert!(plan.deliverable.ok, "{}", plan.deliverable.why);
	assert!(plan.deliverable.why.contains("beaconing"), "{plan:?}");
	assert_eq!(as_verified(&dir).owner_of(dataset), Some(me.as_str()));
}

#[tokio::test]
async fn a_flip_needs_a_pen_and_a_node_to_give_it_to() {
	let (_, ceremony) = founded("flip_refusals", key(1));
	let me = ceremony.me().unwrap();

	let refused = ceremony
		.flip("tank", "nobody", false, true)
		.await
		.unwrap_err();
	assert!(refused.why.contains("not a node"), "{refused:?}");

	// `auth` is the deliberately global unprefixed dataset: nobody owns it,
	// so there is no pen to move.
	let refused = ceremony.flip("auth", &me, false, true).await.unwrap_err();
	assert!(refused.why.contains("no owner"), "{refused:?}");

	ceremony.seed_owner("tank", &me).unwrap();
	let refused = ceremony.flip("tank", &me, false, true).await.unwrap_err();
	assert!(refused.why.contains("already holds"), "{refused:?}");
}

/// **The picker's universe** (docs/auth_super.md, §12).
///
/// `datasets` is exceptions only — right for the "pens moved" table, and
/// useless for a screen offering a choice: on a healthy federation it is
/// empty, and the old `<datalist>` guessed `<node>/chunk` and
/// `<node>/media` in the browser. `known` is the box's own answer, so the
/// web computes nothing.
#[test]
fn the_doc_view_offers_every_dataset_a_ceremony_could_name() {
	let (_, ceremony) = founded("known", key(1));
	let peer = join(key(21), grant(Tier::Member, "south"));
	ceremony.approve(&peer).unwrap();

	let view = ceremony.view();

	// Every slepau on the spine, once — a box that has sealed nothing yet
	// still has a pen to give. Names are bare: which box holds the pen is
	// the flip's own `write`, never part of the name.
	for service in common::conf::SEALS {
		assert!(
			view.known.iter().any(|d| d.as_str() == service),
			"{service} is a name a flip could say: {:?}",
			view.known
		);
	}

	// The box's own turned settings are not a pen anybody moves.
	assert!(
		!view.known.iter().any(|d| d == NOT_A_PEN),
		"a pen on another box's choices means nothing: {:?}",
		view.known
	);

	// Sorted and deduplicated: two answers to one screen list the same
	// options in the same order, so a row somebody is about to revoke does
	// not move under their thumb.
	let mut sorted = view.known.clone();
	sorted.sort();
	sorted.dedup();
	assert_eq!(sorted, view.known);

	// And `datasets` stays what it is — exceptions, none of them yet.
	assert!(view.datasets.is_empty());
}

/// A box with no federation offers nothing rather than guessing: there are
/// no nodes to cross, and the screens it feeds don't render either.
#[test]
fn an_unfederated_box_offers_no_datasets_to_pick() {
	let dir = tmp("known_unfederated");
	let ceremony = Ceremony::at(&dir, &dir.join("root.pub"), &dir.join("root.k"), key(1));
	assert!(ceremony.view().known.is_empty());
}

#[test]
fn a_pin_is_a_whole_campsite_by_construction() {
	let (_, ceremony) = founded("pins", key(1));
	let peer = join(key(7), grant(Tier::Blind, "south"));
	ceremony.approve(&peer).unwrap();

	let epoch = ceremony.doc().unwrap().epoch;
	// Bare names: a pin is a dataset name, not a box and a service.
	let wanted = || vec!["chunk".to_string(), "media".to_string(), "samn".to_string()];

	// The dry run first — what the screen shows before the button is live.
	let plan = ceremony.set_pins(&peer.name, wanted(), true).unwrap();
	assert!(
		!plan.signed && plan.epoch == epoch,
		"a dry run signs nothing"
	);
	assert!(plan.changed && plan.adding.len() == 3 && plan.dropping.is_empty());
	assert!(plan.keeping.is_empty(), "nothing was pinned here before");
	assert_eq!(
		ceremony.doc().unwrap().epoch,
		epoch,
		"and the record in force is the one that was"
	);

	let after = ceremony.set_pins(&peer.name, wanted(), false).unwrap();
	assert!(after.signed);
	assert_eq!(
		after.epoch,
		epoch + 1,
		"a pin is a placement line, and an epoch"
	);

	let view = ceremony.view();
	let node = view.nodes.iter().find(|n| n.name == peer.name).unwrap();
	let pins = &node.pins;
	assert_eq!(pins.len(), 3);
	assert!(
		pins.iter().all(|p| p.closure && p.complete),
		"closure is implied now, so every pin is whole by construction"
	);
}

/// **The plan says what changes**, so a click never outruns its consequences.
///
/// The diff is by dataset name: closure is implied, so reordering the list
/// is not a change and neither is re-saving it.
#[test]
fn a_pin_plan_names_what_gains_and_loses_a_copy() {
	let (_, ceremony) = founded("pin_plan", key(1));
	let peer = join(key(7), grant(Tier::Blind, "south"));
	ceremony.approve(&peer).unwrap();

	ceremony
		.set_pins(
			&peer.name,
			vec!["chunk".to_string(), "media".to_string()],
			false,
		)
		.unwrap();
	let epoch = ceremony.doc().unwrap().epoch;

	// Drop the album and take up the clock.
	let plan = ceremony
		.set_pins(
			&peer.name,
			vec!["chunk".to_string(), "samn".to_string()],
			true,
		)
		.unwrap();
	assert_eq!(plan.node, peer.name);
	assert_eq!(plan.adding.len(), 1);
	assert_eq!(plan.adding[0].dataset, "samn");
	assert_eq!(plan.dropping.len(), 1);
	assert_eq!(plan.dropping[0].dataset, "media");
	assert_eq!(plan.keeping.len(), 1);
	assert!(plan.changed && !plan.signed && plan.epoch == epoch);

	// Saving the very same list back changes nothing, and says so.
	let same = ceremony
		.set_pins(
			&peer.name,
			vec!["media".to_string(), "chunk".to_string()],
			true,
		)
		.unwrap();
	assert!(
		!same.changed && same.adding.is_empty() && same.dropping.is_empty(),
		"order isn't a change"
	);
}

#[test]
fn a_hand_over_is_one_signer_before_and_one_after() {
	let (dir, ceremony) = founded("handover", key(1));
	let me = ceremony.me().unwrap();
	let peer = join(key(6), grant(Tier::Member, "south"));
	ceremony.approve(&peer).unwrap();
	let epoch = ceremony.doc().unwrap().epoch;

	// The dry run first: what the screen shows before the button is live.
	let plan = ceremony.handover(&peer.name, false, true).unwrap();
	assert!(
		!plan.signed && plan.epoch == epoch,
		"a dry run signs nothing"
	);
	assert!(plan.stepping_down && !plan.split);
	assert_eq!(plan.from, me);
	assert_eq!(plan.signers_before, vec![me.clone()]);
	assert_eq!(plan.signers_after, vec![peer.name.clone()]);
	assert_eq!(
		as_verified(&dir).node(&peer.name).unwrap().tier(),
		Tier::Member,
		"and the doc on disk is untouched"
	);

	let plan = ceremony.handover(&peer.name, false, false).unwrap();
	assert_eq!(plan.epoch, epoch + 1, "one click, one epoch");
	assert!(
		plan.owed.key == "root.k" && plan.owed.how.contains("never travels"),
		"the half it cannot do is on the screen: {:?}",
		plan.owed
	);

	let doc = as_verified(&dir);
	assert_eq!(doc.node(&peer.name).unwrap().tier(), Tier::Root);
	let mine = doc.node(&me).unwrap();
	assert_eq!(mine.tier(), Tier::Member, "this box stopped signing");
	assert!(
		!mine.blind && !mine.root,
		"and stayed a member — the family key doesn't come back either"
	);
}

#[test]
fn a_second_signer_is_named_as_the_split_it_is() {
	let (dir, ceremony) = founded("handover_split", key(1));
	let me = ceremony.me().unwrap();
	let peer = join(key(7), grant(Tier::Member, "south"));
	ceremony.approve(&peer).unwrap();

	let plan = ceremony.handover(&peer.name, true, false).unwrap();
	assert!(plan.split, "two boxes can sign epoch+1");
	assert!(!plan.stepping_down && plan.from.is_empty());
	assert_eq!(plan.signers_after.len(), 2);

	let doc = as_verified(&dir);
	assert_eq!(doc.node(&me).unwrap().tier(), Tier::Root);
	assert_eq!(doc.node(&peer.name).unwrap().tier(), Tier::Root);

	// Twice is nothing to do, not a third signature.
	let refused = ceremony.handover(&peer.name, true, false).unwrap_err();
	assert!(refused.why.contains("already a signer"), "{refused:?}");
}

#[test]
fn only_a_member_can_be_handed_the_root_key() {
	let (dir, ceremony) = founded("handover_blind", key(1));
	let me = ceremony.me().unwrap();
	let blind = join(key(8), grant(Tier::Blind, "east"));
	ceremony.approve(&blind).unwrap();
	let epoch = ceremony.doc().unwrap().epoch;

	// A blind holder has no family key, so promoting one writes a signer
	// that cannot read what it signs about.
	let refused = ceremony.handover(&blind.name, false, true).unwrap_err();
	assert!(refused.why.contains("ciphertext"), "{refused:?}");
	assert!(refused.hint.contains("five minutes"), "{}", refused.hint);

	// A box that isn't in the doc at all, and the empty taker: a hand-over
	// with nobody to hand to would be the last signer stepping down.
	assert!(
		ceremony
			.handover("lusab", false, true)
			.unwrap_err()
			.why
			.contains("not a node")
	);
	let refused = ceremony.handover("  ", false, true).unwrap_err();
	assert!(refused.why.contains("always at least one"), "{refused:?}");

	let doc = as_verified(&dir);
	assert_eq!(doc.epoch, epoch, "three refusals, no signature");
	assert_eq!(doc.node(&me).unwrap().tier(), Tier::Root);
}

#[test]
fn a_recovery_kit_box_cannot_step_down_from_a_doc_it_is_not_in() {
	let (dir, _) = founded("handover_kit", key(1));
	let root_name = Doc::node_name(&key(1));
	// This box holds the secret but is not the node that signs — the shape a
	// recovery kit produces.
	let ceremony = Ceremony::at(&dir, &dir.join("root.pub"), &dir.join("root.k"), key(9));
	assert!(ceremony.holds_root() && ceremony.me().is_none());

	let peer = join(key(6), grant(Tier::Member, "south"));
	ceremony.approve(&peer).unwrap();

	let refused = ceremony.handover(&peer.name, false, true).unwrap_err();
	assert!(refused.why.contains("recovery kit"), "{refused:?}");
	assert!(
		refused.why.contains(&root_name),
		"it names who signs today: {}",
		refused.why
	);

	// Saying "a second signer" out loud works, and says so.
	let plan = ceremony.handover(&peer.name, true, true).unwrap();
	assert!(plan.split && !plan.stepping_down);
}

#[test]
fn a_box_that_cannot_sign_says_who_can() {
	let (dir, _) = founded("no_root", key(1));
	// The recovery-kit shape: this box verifies docs, and holds no pen.
	fs::remove_file(dir.join("root.k")).unwrap();
	let ceremony = Ceremony::at(&dir, &dir.join("root.pub"), &dir.join("root.k"), key(8));

	assert!(!ceremony.holds_root());
	assert!(
		ceremony.doc().is_some(),
		"it still reads the doc \u{2014} verifying needs only the public half"
	);
	assert_eq!(ceremony.me(), None, "and it isn't in this doc at all");

	let refused = ceremony
		.approve(&join(key(9), grant(Tier::Blind, "west")))
		.unwrap_err();
	assert!(refused.why.contains("no family root key"), "{refused:?}");
	assert!(
		refused.hint.contains(&Doc::node_name(&key(1))),
		"it names the box to walk to: {}",
		refused.hint
	);
}

// ── e. this box's own address ────────────────────────────────────────

/// A super on a box that holds no pen runs the people, not the record, and
/// the refusal says where the pen is — the same sentence every other
/// ceremony gives, because it is the same rule.
#[test]
fn a_box_without_the_pen_cannot_move_its_own_address() {
	let (dir, _) = founded("address_no_root", key(1));
	// This box *is* the record's box, and holds no pen: the shape a box whose
	// root secret lives on another machine (or in a recovery kit) is in.
	fs::remove_file(dir.join("root.k")).unwrap();
	let ceremony = Ceremony::at(&dir, &dir.join("root.pub"), &dir.join("root.k"), key(1));
	assert!(ceremony.me().is_some(), "it is a box, it just can't sign");

	let refused = ceremony
		.set_address("https://north.example:4000", true)
		.unwrap_err();
	assert!(refused.why.contains("no family root key"), "{refused:?}");
	assert!(
		refused.hint.contains(&Doc::node_name(&key(1))),
		"it names the box that holds the pen: {}",
		refused.hint
	);
	// The act refuses the same way — `sign` re-reads the key, so there is no
	// window in which a missing pen signs.
	assert!(
		ceremony
			.set_address("https://north.example:4000", false)
			.is_err()
	);
	assert_eq!(as_verified(&dir).epoch, 1, "no pen, no signature");
}

/// The address ceremony, end to end on disk: a dry run reads what the act
/// would do and signs nothing; the act is epoch+1 with only this box's `at`
/// moved; and signing the same line twice is nothing at all — an address
/// that didn't move is not a new epoch for every peer to re-fetch.
#[test]
fn moving_an_address_is_epoch_plus_one_and_signing_it_twice_is_nothing() {
	let (dir, ceremony) = founded("address_idempotent", key(1));
	let me = ceremony.me().unwrap();

	let plan = ceremony.set_address("192.168.1.5:4000", true).unwrap();
	assert!(plan.changed && !plan.signed, "a dry run changes nothing");
	assert_eq!(plan.before, vec!["http://north.example:4000".to_string()]);
	assert_eq!(
		plan.after,
		vec!["http://192.168.1.5:4000".to_string()],
		"the scheme goes on and the record keeps it"
	);
	assert_eq!(as_verified(&dir).epoch, 1, "a dry run signs nothing");

	let plan = ceremony.set_address("192.168.1.5:4000", false).unwrap();
	assert!(plan.signed);
	assert_eq!(plan.epoch, 2);
	let doc = as_verified(&dir);
	assert_eq!(doc.epoch, 2);
	assert_eq!(
		doc.node(&me).unwrap().at,
		vec!["http://192.168.1.5:4000".to_string()],
		"the landed record carries the new address"
	);

	let plan = ceremony.set_address("192.168.1.5:4000", false).unwrap();
	assert!(!plan.changed && !plan.signed, "the same line is nothing");
	assert_eq!(plan.epoch, 2, "and the epoch did not churn");
	assert_eq!(as_verified(&dir).epoch, 2);
}

/// Two refusals with no signature between them: an address the record's own
/// reader can't dial is refused **by name**, and this box is the record's
/// only dialable box — so emptying its entry would sign away the family's
/// last door, which the record's own rule refuses.
#[test]
fn an_undialable_address_is_refused_by_name_and_the_last_door_cannot_be_signed_away() {
	let (dir, ceremony) = founded("address_refusals", key(1));

	// `ftp://` is not a road, and the sentence carries what was typed.
	let refused = ceremony
		.set_address("ftp://north.example", false)
		.unwrap_err();
	assert!(refused.why.contains("ftp://north.example"), "{refused:?}");

	// A scheme-less `host:port` is fine: it is how a person types a door.
	assert_eq!(
		ceremony
			.set_address("north.example:4000", true)
			.unwrap()
			.after,
		vec!["http://north.example:4000".to_string()]
	);

	let refused = ceremony.set_address("", false).unwrap_err();
	assert!(
		refused.why.contains("one box anyone can dial"),
		"the record's own sentence about a federation of one: {refused:?}"
	);
	// …and the preview refuses too: a dry run is the same reader, so it must
	// not answer "changed: true" for a record `check` would refuse.
	let refused = ceremony.set_address("", true).unwrap_err();
	assert!(
		refused.why.contains("one box anyone can dial"),
		"{refused:?}"
	);
	assert_eq!(as_verified(&dir).epoch, 1, "refusals, no signature");
}

#[tokio::test]
async fn an_unfederated_box_explains_itself_instead_of_failing() {
	let dir = tmp("unfederated");
	// No root.pub anywhere: a dev box that never joined anything.
	let ceremony = Ceremony::at(&dir, &dir.join("root.pub"), &dir.join("root.k"), key(1));

	let view = ceremony.view();
	assert!(!view.federated);
	assert!(view.why.contains("root key"), "{}", view.why);
	assert!(view.nodes.is_empty());

	let refused = ceremony
		.flip("chunk", "lusab", true, false)
		.await
		.unwrap_err();
	assert!(!refused.hint.is_empty(), "a refusal with a next step");
}
