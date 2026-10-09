//! The wire's transport, pinned.
//!
//! `common::wire::tests` pins the *decisions* — the handshake arithmetic,
//! the hop guard, the high-water diff — without a socket. These pin the
//! **transport around them**, which is the half that can be right in a unit
//! test and wrong on a wire: two real nodes, a real websocket, a real
//! record each verifies against, and the failures the plan names by
//! hand.
//!
//! Every socket test builds two whole nodes on disk under `.tmp/`, because
//! the things being asserted (a head landing, a doc epoch moving, a fence)
//! are files. Nothing here touches the developer's `keys/` or pool — but
//! [`Box_::new`] has to take the process's own home first, because
//! `Node::enroll` opens the box's pool through `common::init::pool()`.
//!
//! ## The one plane
//!
//! [`common::node::Plane::install`] is process-global and once-only — by
//! design, because the echo suppression is per-[`WireHandle`] and swapping
//! the handle out from under joined services is the loop it exists to
//! prevent. `cargo test` runs this whole file in one process, so there is
//! exactly one plane here and [`plane`] is how a test gets at it. Tests stay
//! independent because the plane carries no per-test state: it holds a wire
//! handle and one registered `chunk` fanout, and every assertion is made
//! against subscribers the test itself takes.

// `fs` rides along for the submodules' `use super::*`.
use std::{
	collections::{BTreeMap, BTreeSet},
	fs,
	net::SocketAddr,
	path::PathBuf,
	sync::{
		Arc, OnceLock,
		atomic::{AtomicU32, Ordering},
	},
	time::Duration,
};

use client::journal::Journal;
use common::{
	federation::{BoxEntry, DatasetEntry, Doc, Fed, SignedDoc, Tier, Write},
	fenced::Fence,
	node::Plane,
	reach::{ReachCard, SignedReach},
	socket::{PEN_MOVED, ResourceMessage, ResourceSender, SocketMessage},
	stage::{self, Reach},
	utils::LockRecover,
	wire::{Beacon, Ping, SealedKey, WIRE_QUEUE, Wire, WireHandle, WireKey},
};
use pool::{
	Pool, PoolError,
	head::{Applied, HEAD_FORMAT, Head, NodeKey, Pen, SignedHead},
	release::{Gate, RootKey},
	seal::{Address, write_key32},
};
use tokio::{
	sync::{broadcast, watch},
	time,
};
use vreji::fed::PEER_DOWN_SECS;

// `fed.rs` re-exports all three files, so this reaches `node`, `transport`
// and `gate` alike — including the `pub(super)` pieces a test is entitled
// to (`fit`, `should_dial`, `inbound`), which is the visibility they have
// precisely because the split is an internal one.
use super::*;

// ── two nodes on disk ──────────────────────────────────────────────────

/// The one root key every fixture federation is signed by. A constant, not
/// a random: a test that can't say which key it trusted proves nothing.
const ROOT: [u8; 32] = [7u8; 32];

/// A scratch folder that takes itself away again, unless the test failed —
/// in which case the two nodes on disk at the moment of the assertion are
/// exactly what a human needs. On the repo's `.tmp/` because these hold
/// whole nodes — a leftover should cost disk, not RAM. The guard is the
/// workspace's one (`common::test_env::TmpDir`, docs/dedup_2026-08-30.md
/// 2.16); this shim only keeps the module's one-argument call shape and
/// the `.0` its submodules reach.
struct TmpDir(common::test_env::TmpDir);

impl TmpDir {
	fn new(what: &str) -> Self {
		Self(common::test_env::TmpDir::new_disk("test_talebox_fed", what))
	}
}

/// One box: its own pool, its own node key, and the federation's root
/// public half beside it.
struct Box_ {
	_tmp: TmpDir,
	dir: PathBuf,
	node_pk: [u8; 32],
	name: String,
	node: Option<Arc<Node>>,
	shutdown: watch::Sender<()>,
}

impl Box_ {
	fn new(what: &str) -> Self {
		// This process's own home, emptied, before any pool is opened:
		// `Node::enroll` reaches the *production* process-wide pool through
		// `common::init::pool()` ([`common::home::home`]), so without this the
		// fixture would mint `family.k`/`node.k` and write
		// `pool/enrolled.json` into whatever home the shell exported — the
		// developer's dev lane under `cargo test`. One process per test under
		// nextest, so a call per fixture is a home per test.
		common::test_env::own_home();
		let tmp = TmpDir::new(what);
		let dir = tmp.0.to_path_buf();
		// `open_at` mints family.k and node.k, exactly as first boot does.
		let pool =
			Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k"))
				.expect("a pool");
		let node_pk = pool.node_public();
		write_key32(&dir.join("root.pub"), &RootKey::from_bytes(ROOT).public()).unwrap();
		let (shutdown, _) = watch::channel(());
		Self {
			_tmp: tmp,
			dir,
			node_pk,
			name: Doc::node_name(&node_pk),
			node: None,
			shutdown,
		}
	}

	fn pool_root(&self) -> PathBuf { self.dir.join("pool") }
	fn node_key(&self) -> PathBuf { self.dir.join("node.k") }

	/// Accepts a doc and opens the wire's state against it. Split from
	/// [`Box_::new`] because the doc names both boxes, so neither exists
	/// until both keys do.
	fn open(&mut self, signed: &SignedDoc) -> Arc<Node> {
		self.open_with(signed, WireHandle::new())
	}

	/// …with a wire handle of the caller's choosing, which is how a test puts
	/// a node and the installed [`Plane`] on the *same* handle — the shape
	/// `serve.rs` produces, and the one the loop guard depends on.
	fn open_with(&mut self, signed: &SignedDoc, wire: WireHandle) -> Arc<Node> {
		let fed = Fed::open(&self.pool_root(), RootKey::from_bytes(ROOT).public()).unwrap();
		fed.accept(signed).expect("the fixture doc to verify");
		let node = Node::at(
			&self.pool_root(),
			&self.dir.join("root.pub"),
			&self.node_key(),
			wire,
			self.shutdown.subscribe(),
		)
		.unwrap();
		self.node = Some(node.clone());
		node
	}

	/// Signs a head for one of this box's datasets, with this box's own key
	/// — the very key the doc enrolls.
	fn head(&self, dataset: &str, seq: u64) -> SignedHead {
		self.head_saying(dataset, seq, Applied::default())
	}

	/// The same head, with news for whoever is holding writes for it (D3).
	fn head_saying(&self, dataset: &str, seq: u64, applied: Applied) -> SignedHead {
		NodeKey::load_or_mint(&self.node_key()).unwrap().sign(Head {
			format: HEAD_FORMAT,
			dataset: dataset.into(),
			manifest: Address::of(&seq.to_le_bytes()),
			seq,
			secs: 0,
			key_epoch: 0,
			applied,
		})
	}

	/// Gives the open node custody of a pool over this box's folder — a
	/// second `Pool` handle beside the one [`Box_::new`] opened and dropped,
	/// leaked because that is the shape `serve.rs` hands over
	/// (`common::init::pool`). With `pen`, `root.k` is written too, so this
	/// box is the one that hands the family key out.
	fn custody(&self, pen: bool) -> &'static Pool {
		let pool: &'static Pool = Box::leak(Box::new(
			Pool::open_at(
				self.pool_root(),
				&self.dir.join("family.k"),
				&self.node_key(),
			)
			.unwrap(),
		));
		if pen {
			write_key32(&self.dir.join("root.k"), &ROOT).unwrap();
		}
		self
			.node
			.as_ref()
			.expect("open the node first")
			.set_custody(Custody::new(pool, self.dir.join("root.k")));
		pool
	}

	fn family_key(&self) -> Vec<u8> { fs::read(self.dir.join("family.k")).unwrap() }

	fn wire_key(&self) -> WireKey { WireKey::load(&self.node_key()).unwrap() }
}

fn entry(key: [u8; 32], household: &str, addrs: &[String], root: bool) -> BoxEntry {
	BoxEntry {
		key,
		household: household.into(),
		share: 1,
		at: addrs.to_vec(),
		root,
		blind: false,
		mobile: false,
		pin: vec![],
	}
}

/// A doc naming both boxes at `epoch`, with `a`'s address set to `a_addr`.
///
/// A box the record cannot point at is still legal — but a record *nobody*
/// can dial is not, so `None` falls back to a road for the root box.
fn doc_of(a: &Box_, b: &Box_, epoch: u64, a_addr: Option<String>) -> SignedDoc {
	let mut doc = Doc {
		epoch,
		..Doc::bootstrap(&a.name, a.node_pk, "north")
	};
	let a_at = a_addr.map_or_else(|| vec!["http://north.weather.test".into()], |v| vec![v]);
	doc
		.boxes
		.insert(a.name.clone(), entry(a.node_pk, "north", &a_at, true));
	doc
		.boxes
		.insert(b.name.clone(), entry(b.node_pk, "south", &[], false));
	SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap()
}

// ── the one plane ───────────────────────────────────────────────

/// This test binary's installed [`Plane`], and the pieces a test asserts
/// against.
pub(crate) struct Installed {
	/// The handle the plane holds. A [`Node`] opened with this one *is* the
	/// node `serve.rs` would have built.
	wire: WireHandle,
	/// A carried service's fanout, standing in for chunk's.
	chunk: ResourceSender,
	/// The runtime the one fanout task lives on, and the shutdown it is
	/// listening to. Held so neither is dropped: a dropped runtime cancels
	/// its tasks, and this one has to outlive every test.
	_runtime: tokio::runtime::Runtime,
	_shutdown: watch::Sender<()>,
}

/// The one [`Plane`] this binary installs, with **exactly one** `chunk`
/// fanout task on a runtime of its own — and with the session fixture's
/// record for a fed, so `auth::session`'s resolve reads it before any disk
/// fallback (see [`conn_driver::session_fed`] for why that matters in a
/// binary this wide).
///
/// Two facts force this shape, and the second one is the interesting one.
/// [`Plane::install`] is once per process, so the install is a `OnceLock`.
/// And [`Plane::join`] *spawns* the fanout task, which then belongs to the
/// runtime that spawned it — but `#[tokio::test]` builds a fresh runtime per
/// test, so joining from inside a test would leave a dead task behind it and
/// a live one beside the next test's.
///
/// **Two fanout tasks on one channel is not a slower version of one.** Both
/// see the echo of a delivered ping and both ask
/// [`WireHandle::broadcast_ping_from`] about it; the first consumes the
/// remembered id and stops, the second finds nothing and sends it straight
/// back out. That is the loop, reintroduced by the harness. In the one
/// binary there is exactly one fanout per carried service, so the test gets
/// exactly one too — on a runtime that lives as long as the binary does.
///
/// `pub(crate)` because it is the binary's *only* installer: every other
/// suite in here that needs a plane takes this one (`canon/tests.rs` and
/// `union/tests.rs` included), or it wins the install race with a plane
/// holding a different wire handle and this file's fanout assertions start
/// failing at random.
pub(crate) fn plane() -> &'static Installed {
	static INSTALLED: OnceLock<Installed> = OnceLock::new();
	INSTALLED.get_or_init(|| {
		let wire = WireHandle::new();
		let fed = conn_driver::session_fed();
		Plane::install(Plane::new(wire.clone(), Some(fed)));
		let chunk: ResourceSender = broadcast::channel(WIRE_QUEUE).0;
		let (shutdown, shutdown_rx) = watch::channel(());
		let runtime = tokio::runtime::Builder::new_multi_thread()
			.worker_threads(1)
			.enable_all()
			.build()
			.expect("a runtime for the fanout");
		{
			// `join` calls `tokio::spawn`, which lands wherever the current
			// context points — so point it here rather than at the test's own.
			let _guard = runtime.enter();
			Plane::current()
				.unwrap()
				.join("chunk", chunk.clone(), shutdown_rx);
		}
		Installed {
			wire,
			chunk,
			_runtime: runtime,
			_shutdown: shutdown,
		}
	})
}

/// Did a ping for `resource` leave this handle within `ms`?
///
/// **By name, never by emptiness.** Beacons ride the same channel, and the
/// plane's `chunk` fanout is shared by every test in this binary while
/// `cargo test` runs them at once — a test that asserted "nothing came out"
/// would be asserting on its neighbours. Every test below therefore uses a
/// resource name of its own, and asks about that one.
async fn ping_out(
	rx: &mut broadcast::Receiver<Wire>,
	resource: &str,
	ms: u64,
) -> Option<Ping> {
	let deadline = time::Instant::now() + Duration::from_millis(ms);
	while let Ok(Ok(message)) = time::timeout_at(deadline, rx.recv()).await {
		if let Wire::Ping(ping) = message
			&& ping.message.resource == resource
		{
			return Some(ping);
		}
	}
	None
}

/// …and the same question of a service's own fanout: did `resource` reach
/// the clients within `ms`?
async fn heard(
	rx: &mut broadcast::Receiver<ResourceMessage>,
	resource: &str,
	ms: u64,
) -> bool {
	let deadline = time::Instant::now() + Duration::from_millis(ms);
	while let Ok(Ok(message)) = time::timeout_at(deadline, rx.recv()).await {
		if message.message.resource == resource {
			return true;
		}
	}
	false
}

/// …and the sharper question: did a *session close* for `resource` reach
/// the clients?
///
/// **By the close flag, not by the resource name alone.** A broadcast on a
/// carried service's channel is fanned out to the peers as a
/// [`common::wire::Ping`], which does not carry `close_all` — deliberately,
/// because every node works the ownership diff out for itself. So while
/// `cargo test` runs this file's sockets concurrently, one test's close can
/// come back around a neighbour's live wire as a plain nudge under the very
/// same name, and a check that only looked at the name would call that a
/// close. It is the opposite: it is the proof the close stayed home.
async fn closed(
	rx: &mut broadcast::Receiver<ResourceMessage>,
	resource: &str,
	ms: u64,
) -> bool {
	let deadline = time::Instant::now() + Duration::from_millis(ms);
	while let Ok(Ok(message)) = time::timeout_at(deadline, rx.recv()).await {
		if message.message.resource == resource && message.close_all {
			return true;
		}
	}
	false
}

/// The ride the pen-move cells take in turn.
///
/// A pen move reaches a service's fanout only when the dataset's name *is*
/// that service's ([`common::conf::service_of_dataset`]), so all three cells
/// must move `chunk` — and [`closed`] reads the
/// one process-wide fanout by resource name alone, with no per-cell marker
/// to tell the closes apart. Serializing is what keeps one cell from hearing
/// a neighbour's close (or missing its own). Every *other* pen move in this
/// binary therefore moves a name no service answers for, so the serialized
/// three are the only writers of `fed/owner/chunk`.
static PEN_MOVES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The same fixture doc, with one dataset's pen handed to somebody by an
/// explicit `[datasets.*]` line: ownership is the record's `write`, and
/// nothing else names a pen.
fn doc_owning(
	a: &Box_,
	b: &Box_,
	epoch: u64,
	a_addr: Option<String>,
	dataset: &str,
	owner: &str,
) -> SignedDoc {
	let mut doc = doc_of(a, b, epoch, a_addr).parse().unwrap();
	doc.datasets.insert(dataset.to_owned(), DatasetEntry {
		write: Some(Write::Boxes(vec![owner.to_owned()])),
		..Default::default()
	});
	SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap()
}

/// Serves one node's `/fed/stream` on a loopback port and returns its
/// address. The very router the front door merges, with the connect info
/// the handler extracts.
async fn serve_at(node: Arc<Node>, listener: tokio::net::TcpListener) -> SocketAddr {
	let addr = listener.local_addr().unwrap();
	tokio::spawn(async move {
		axum::serve(
			listener,
			routes(Some(node)).into_make_service_with_connect_info::<SocketAddr>(),
		)
		.await
		.ok();
	});
	addr
}

async fn serve(node: Arc<Node>) -> SocketAddr {
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	serve_at(node, listener).await
}

/// Dials `addr` as `node` and runs the session in the background — what
/// [`dialer`] does, without the reconnect loop, so a test can drive the
/// disconnect itself.
async fn wire_to(node: Arc<Node>, addr: SocketAddr) {
	let mut link = dial(&format!("http://{addr}")).await.expect("to dial");
	let doc = node.doc().unwrap();
	let peer = handshake(&mut link, &node.key, &doc)
		.await
		.expect("to prove");
	tokio::spawn(session(node, peer, link));
}

/// Polls until `check` holds, or gives up. Sockets are asynchronous and a
/// fixed sleep is either flaky or slow; this is neither.
async fn until(what: &str, mut check: impl FnMut() -> bool) {
	for _ in 0..400 {
		if check() {
			return;
		}
		time::sleep(Duration::from_millis(25)).await;
	}
	panic!("timed out waiting for: {what}");
}

// ── the handshake ──────────────────────────────────────────────────────

/// **An unenrolled key is refused, however good its signature.**
///
/// The doc is the CA. This runs both halves of a real handshake over a link
/// pair, with a stranger holding a perfectly valid node key that no doc
/// names — which is the only interesting case, because a *bad* signature
/// was never going to work.
#[tokio::test]
async fn the_handshake_refuses_an_unenrolled_key() {
	let (mut a, mut b) = Link::pair();
	let mine = WireKey::from_bytes([1u8; 32]);
	let stranger = WireKey::from_bytes([9u8; 32]);
	let mut doc = Doc::bootstrap(&Doc::node_name(&mine.public()), mine.public(), "north");
	doc.epoch = 3;
	let theirs = doc.clone();

	let (ours, theirs) = tokio::join!(
		handshake(&mut a, &mine, &doc),
		handshake(&mut b, &stranger, &theirs),
	);
	match ours {
		Err(PoolError::Refused(why)) => assert!(
			why.contains("isn't enrolled") && why.contains("join ceremony"),
			"the refusal has to say what would fix it: {why}"
		),
		other => panic!("enrollment is the only way onto this plane, got {other:?}"),
	}
	// The asymmetry is the interesting half: the stranger's own check of *us*
	// passes, because we are in the doc it happens to be holding. Proving
	// yourself and being let in are two different questions, and only the
	// second one is the doc's.
	assert!(
		theirs.is_ok(),
		"a stranger can verify an enrolled node perfectly well; it still \
		 doesn't get on the plane"
	);
}

#[tokio::test]
async fn two_enrolled_nodes_prove_themselves_to_each_other() {
	let (mut link_a, mut link_b) = Link::pair();
	let (ka, kb) = (
		WireKey::from_bytes([1u8; 32]),
		WireKey::from_bytes([2u8; 32]),
	);
	let (na, nb) = (Doc::node_name(&ka.public()), Doc::node_name(&kb.public()));
	let mut doc = Doc::bootstrap(&na, ka.public(), "north");
	doc
		.boxes
		.insert(nb.clone(), entry(kb.public(), "south", &[], false));
	let other = doc.clone();

	let (a, b) = tokio::join!(
		handshake(&mut link_a, &ka, &doc),
		handshake(&mut link_b, &kb, &other),
	);
	assert_eq!(a.unwrap().name, nb, "a saw b");
	assert_eq!(b.unwrap().name, na, "b saw a");
}

// ── who dials whom ─────────────────────────────────────────────────────

/// A card with only the fields `should_dial` reads; the signature is a
/// fixture's, because the dial rule never checks one.
fn a_card(at: &[&str], relay: &str) -> SignedReach {
	SignedReach {
		card: ReachCard {
			key: [0u8; 32],
			at: at.iter().map(|a| (*a).to_string()).collect(),
			relay: relay.to_string(),
			secs: 1,
		},
		sig: [0u8; 64],
	}
}

#[test]
fn exactly_one_side_of_a_pair_dials() {
	let addr = vec!["https://north.example:4000".to_string()];
	let other = vec!["https://south.example:4000".to_string()];
	let card = a_card(&["https://south.moved.example:4000"], "");
	// The lexicographically lower name dials. Both sides compute the same
	// answer from the same file, which is why there is no coordination.
	assert!(should_dial("babab", &addr, "dabab", &other, None));
	assert!(!should_dial("dabab", &other, "babab", &addr, None));

	// A peer with no address can't be dialed: it reaches out, as a client
	// behind NAT does.
	assert!(!should_dial("babab", &addr, "dabab", &[], None));
	// …and if *we* are the unreachable one, the duty is ours whatever the
	// names say, or a NAT'd node with the higher name waits forever.
	assert!(should_dial("dabab", &[], "babab", &addr, None));
	// Two unreachable nodes cannot be wired at all, and neither pretends.
	assert!(!should_dial("babab", &[], "dabab", &[], None));

	// A card counts the way a record address does: a peer whose record
	// entry is empty is dialable while its own word carries a road, and the
	// names still pick exactly one dialer instead of both giving up.
	assert!(should_dial("babab", &addr, "dabab", &[], Some(&card)));
	assert!(!should_dial("dabab", &other, "babab", &[], Some(&card)));
	// A card with nothing on it is no road at all.
	assert!(!should_dial(
		"babab",
		&addr,
		"dabab",
		&[],
		Some(&a_card(&[], ""))
	));
	// …and a relay alone is a road: "someone must be dialable" survives NAT.
	assert!(should_dial(
		"babab",
		&addr,
		"dabab",
		&[],
		Some(&a_card(&[], "https://relay.example"))
	));
}

#[tokio::test]
async fn a_second_connection_to_the_same_peer_is_dropped() {
	let (mut a, mut b) = (Box_::new("dup_a"), Box_::new("dup_b"));
	let signed = doc_of(&a, &b, 1, None);
	let (na, nb) = (a.open(&signed), b.open(&signed));
	let addr = serve(na.clone()).await;

	wire_to(nb.clone(), addr).await;
	until("the first connection", || na.links.holds(&nb.me().unwrap())).await;
	// The registry is the belt to the dial rule's braces: whoever opened
	// the second one, it closes, and the first keeps beaconing.
	wire_to(nb.clone(), addr).await;
	time::sleep(Duration::from_millis(200)).await;
	assert!(
		na.links.holds(&nb.me().unwrap()),
		"the surviving connection is still the one wired"
	);
}

// ── fencing by delivery ────────────────────────────────────────────────

/// **A stale peer is fenced by delivery, over a real socket.**
///
/// `b` holds epoch 1, `a` holds epoch 2. Nobody asks for anything: `b`
/// beacons its epoch, `a` recognizes it as behind and hands it the newer
/// doc. That is the whole propagation mechanism — no gossip round, no
/// anti-entropy pass.
#[tokio::test]
async fn a_stale_peer_is_fenced_by_doc_delivery() {
	let (mut a, mut b) = (Box_::new("fence_a"), Box_::new("fence_b"));
	let old = doc_of(&a, &b, 1, None);
	let new = doc_of(&a, &b, 2, None);
	let (na, nb) = (a.open(&new), b.open(&old));
	assert_eq!(nb.fed.seen_epoch(), 1, "b starts behind");

	let addr = serve(na).await;
	wire_to(nb.clone(), addr).await;

	until("b to take the newer doc", || nb.fed.seen_epoch() == 2).await;
	assert_eq!(
		nb.doc().unwrap().epoch,
		2,
		"and it is the doc in force, not merely a file"
	);
}

/// The fence only ever pushes forward. A node ahead of us is not corrected
/// downward, because this plane resolves nothing by itself.
#[tokio::test]
async fn a_peer_ahead_of_us_is_not_dragged_back() {
	let (mut a, mut b) = (Box_::new("ahead_a"), Box_::new("ahead_b"));
	let (na, nb) = (
		a.open(&doc_of(&a, &b, 1, None)),
		b.open(&doc_of(&a, &b, 4, None)),
	);

	let addr = serve(na.clone()).await;
	wire_to(nb.clone(), addr).await;

	until("a to catch up", || na.fed.seen_epoch() == 4).await;
	assert_eq!(nb.fed.seen_epoch(), 4, "b never moved backwards");
}

// ── a ping never travels two hops ──────────────────────────────────────

/// **End to end, over a real socket pair, across the whole seam.**
///
/// `common::wire` pins the guard at the unit level and `common::node` pins
/// the plane's half. What only a socket can prove is that the *transport*
/// puts a peer's ping onto the very channel whose fanout reads the same
/// [`WireHandle`] the transport sends on. Get that wrong and the guard is
/// armed against a handle nobody uses: every unit test still passes, and
/// two nodes trade one ping until one of them falls over.
///
/// So the node that receives is opened on the plane's handle — which is
/// what `serve.rs` builds — and the assertion is made at the wire itself:
/// the ping lands on the service's channel, and **nothing goes back out**.
///
/// The third step is what gives the second one teeth. "Nothing came out" is
/// only worth asserting beside "and this did": a locally-born broadcast on
/// that same channel *does* reach the peers, so the guard is narrow rather
/// than a wire somebody switched off.
#[tokio::test]
async fn a_ping_never_travels_two_hops_over_the_wire() {
	let p = plane();
	let (mut a, mut b) = (Box_::new("ping_a"), Box_::new("ping_b"));
	let signed = doc_of(&a, &b, 1, None);
	// `b` is the node with the plane on it: its wire handle *is* the one the
	// plane's fanout broadcasts on, exactly as in the one binary.
	let nb = b.open_with(&signed, p.wire.clone());
	let na = a.open(&signed);

	let mut clients = p.chunk.subscribe();
	let mut outbound = p.wire.subscribe();

	let addr = serve(nb.clone()).await;
	wire_to(na.clone(), addr).await;
	until("b to accept the connection", || {
		nb.links.holds(&na.me().unwrap())
	})
	.await;
	// …and for a's *session* to be draining a's handle. A broadcast is not a
	// queue: one sent before the session subscribed reaches nobody, and the
	// far side's link registry is claimed a few instructions earlier than
	// the subscribe that follows it.
	until("a's session to be draining its wire", || na.wire.is_wired()).await;

	// A local broadcast at `a`, tagged with the service it came off, exactly
	// as the plane's fanout would tag it there.
	na.wire
		.broadcast_ping_from("chunk", &ResourceMessage::from("crossed"));

	// 1. It crossed, and it reached the *service's own* channel — the thing
	//    that was missing before `Plane` existed.
	assert!(
		heard(&mut clients, "crossed", 5000).await,
		"a peer's ping has to land on chunk's own fanout, or no client ever \
		 re-requests the view it names"
	);

	// 2. …and it did not come back out. The delivered broadcast reappears on
	//    chunk's channel, the plane's fanout task sees it, and
	//    `broadcast_ping_from` recognizes the id it just minted.
	assert!(
		ping_out(&mut outbound, "crossed", 500).await.is_none(),
		"a delivered ping is terminal; fanning it out again is how two nodes \
		 trade one ping forever"
	);

	// 3. A locally-born broadcast on that same channel still goes out. A
	//    different resource name on purpose: if step 2 had merely been slow
	//    rather than suppressed, this would catch the leak instead of
	//    mistaking it for the new one.
	p.chunk.send(ResourceMessage::from("born-here")).unwrap();
	let out = ping_out(&mut outbound, "born-here", 2000)
		.await
		.expect("a local broadcast still reaches the peers");
	assert_eq!(out.hops, 0);
	assert_eq!(
		out.service, "chunk",
		"tagged, or the far side can't place it"
	);
}

/// A peer that forwards a ping it was handed is refused, not obeyed. The
/// hop count is the belt to the delivered-id braces, and it has to survive
/// the codec.
#[tokio::test]
async fn a_forwarded_ping_is_refused_on_arrival() {
	let p = plane();
	let (mut a, mut b) = (Box_::new("hop_a"), Box_::new("hop_b"));
	let signed = doc_of(&a, &b, 1, None);
	let na = a.open(&signed);
	b.open(&signed);
	let mut clients = p.chunk.subscribe();
	let forwarded = Wire::Ping(Ping {
		hops: 1,
		..Ping::of("chunk", &ResourceMessage::from("two-hops"))
	});
	inbound(&na, &b.name, &forwarded.encode().unwrap());
	assert!(
		!heard(&mut clients, "two-hops", 300).await,
		"a ping that already crossed a wire reaches nobody"
	);
}

/// A ping for a slepau this box doesn't carry is dropped, not guessed at.
/// Normal while a federation is mid-upgrade, and the alternative is waking
/// the wrong app's clients while the right one's ask nothing.
#[tokio::test]
async fn a_ping_for_a_service_we_dont_carry_is_dropped() {
	let p = plane();
	let (mut a, mut b) = (Box_::new("unk_a"), Box_::new("unk_b"));
	let signed = doc_of(&a, &b, 1, None);
	let na = a.open(&signed);
	b.open(&signed);
	let mut clients = p.chunk.subscribe();
	let stranger = Wire::Ping(Ping::of("zarci", &ResourceMessage::from("not-ours")));
	inbound(&na, &b.name, &stranger.encode().unwrap());
	assert!(
		!heard(&mut clients, "not-ours", 300).await,
		"chunk's clients are not woken for a service this box doesn't carry"
	);
}

// ── heads over the wire ────────────────────────────────────────────────

/// **The same high-water refusals as local**, because it is the same
/// `Heads::accept` — not a second implementation that agrees for now.
#[tokio::test]
async fn a_head_over_the_wire_hits_the_same_high_water_refusals() {
	let (mut a, mut b) = (Box_::new("head_a"), Box_::new("head_b"));
	let signed = doc_of(&a, &b, 1, None);
	let (na, nb) = (a.open(&signed), b.open(&signed));
	let dataset = "chunk".to_string();

	// b seals twice; a has never heard of the dataset.
	nb.heads.accept(&b.head(&dataset, 1)).unwrap();
	nb.heads.accept(&b.head(&dataset, 5)).unwrap();

	let addr = serve(na.clone()).await;
	wire_to(nb.clone(), addr).await;

	until("a to learn b's head", || {
		na.heads.high_water(&dataset).unwrap().seq == 5
	})
	.await;

	// A head below the high-water is refused on arrival exactly as it would
	// be locally: same error, same file untouched.
	let stale = b.head(&dataset, 3);
	assert!(matches!(
		na.heads.accept(&stale),
		Err(PoolError::StaleSeq { have: 5, got: 3 })
	));
	na.take_head(&b.name, &stale);
	assert_eq!(
		na.heads.high_water(&dataset).unwrap().seq,
		5,
		"a rollback over the wire is still a rollback"
	);
}

/// **Re-sync is a comparison, not a replay.** `heard` answers a peer's
/// beacon with exactly the heads it is behind on — nothing for the ones it
/// is level with, and nothing at all for a peer that is current.
#[tokio::test]
async fn a_reconnect_asks_for_exactly_what_moved() {
	let (mut a, mut b) = (Box_::new("resync_a"), Box_::new("resync_b"));
	let signed = doc_of(&a, &b, 1, None);
	let na = a.open(&signed);
	b.open(&signed);
	let (moved, still) = ("chunk".to_string(), "media".to_string());
	na.heads.accept(&a.head(&moved, 9)).unwrap();
	na.heads.accept(&a.head(&still, 2)).unwrap();

	// A peer level on one dataset and behind on the other.
	let mut beacon = Beacon::now(&b.name, 1, 0);
	beacon.heads.insert(still.clone(), 2);
	beacon.heads.insert(moved.clone(), 4);
	let answer = na.heard(&b.name, &beacon);
	let sent: Vec<&str> = answer
		.iter()
		.filter_map(|m| match m {
			Wire::Head(h) => Some(h.head.dataset.as_str()),
			_ => None,
		})
		.collect();
	assert_eq!(sent, vec![moved.as_str()], "only what actually moved");

	// …and a peer that is level costs one comparison and no bytes.
	let mut current = Beacon::now(&b.name, 1, 0);
	current.heads.insert(moved, 9);
	current.heads.insert(still, 2);
	assert!(
		na.heard(&b.name, &current)
			.iter()
			.all(|m| !matches!(m, Wire::Head(_))),
		"a quiet minute costs nothing, which is why this is not a replay"
	);
}

/// **A channel head rides the beacon like any other, off one road.** A
/// `release_*` dataset keeps no high-water *floor* — a channel's rollback
/// protection is the root-signed document inside its head, so
/// `Heads::accept_locked`'s channel arm returns before the write — and
/// [`Heads::high_water`] answers it with the **position** it does have: the
/// newest believable head on disk. [`Node::high_waters`] therefore asks the
/// one question of every dataset. A beacon that read `high.json` instead
/// advertised 0 on a fresh pool, dropping the channel from the map
/// entirely, or a stale number a box that ran an older build had left on
/// disk. [`Node::heard`] only answers for the datasets a peer's beacon
/// names, so either way a channel's heads never crossed the wire. This is
/// the re-sync the bug cost.
#[test]
fn a_channel_head_rides_the_beacon_like_any_other() {
	let (mut a, mut b) = (Box_::new("channel_a"), Box_::new("channel_b"));
	let signed = doc_of(&a, &b, 1, None);
	let na = a.open(&signed);
	let nb = b.open(&signed);

	// A believable `release_stable` head on each box, built the way pool's
	// own channel fixture builds one
	// (`pool::tests::a_channel_head_at_a_huge_seq_wedges_nothing`): anyone
	// may *carry* a channel head, and accept takes it at a free sequence.
	let carrier = NodeKey::mint();
	let at = |seq: u64| {
		carrier.sign(Head {
			format: HEAD_FORMAT,
			dataset: "release_stable".into(),
			manifest: Address::of(&seq.to_le_bytes()),
			seq,
			secs: 0,
			key_epoch: 0,
			applied: Applied::default(),
		})
	};
	na.heads.accept(&at(3)).unwrap();
	nb.heads.accept(&at(5)).unwrap();

	// The premise: a channel never keeps a `high.json`, and the pool's
	// number for it is the newest believable head — the same reading the
	// beacon takes, because it is the same call.
	assert_eq!(
		na.heads.high_water("release_stable").unwrap().seq,
		3,
		"a channel's answer is its newest believable head, not a file"
	);
	assert_eq!(
		na.beacon().heads.get("release_stable").copied(),
		Some(3),
		"the beacon advertises the channel's newest head, off the one road"
	);

	// …so a peer ahead on the channel answers with its newer head. Before
	// the fix the channel was absent from `ours`, `datasets_behind` never
	// named it, and nothing was sent at all.
	let ours = na.beacon();
	let answered: Vec<u64> = nb
		.heard(&a.name, &ours)
		.iter()
		.filter_map(|m| match m {
			Wire::Head(h) if h.head.dataset == "release_stable" => Some(h.head.seq),
			_ => None,
		})
		.collect();
	assert_eq!(
		answered,
		vec![5],
		"the peer's newer channel head is exactly what a channel is for"
	);

	// A stale `high.json` a box that ran an older build left behind must not
	// outvote the heads on disk either.
	fs::write(
		a.pool_root().join("heads/release_stable/high.json"),
		br#"{"seq":2}"#,
	)
	.unwrap();
	assert_eq!(
		na.heads.high_water("release_stable").unwrap().seq,
		3,
		"a legacy channel high-water is not the channel's number"
	);
	assert_eq!(
		na.beacon().heads.get("release_stable").copied(),
		Some(3),
		"a legacy channel high-water is not the channel's number"
	);
}

// ── the family key, over the wire ──────────────────────────────────

/// A doc naming `a` as root and the others at `tier`, signed by the fixture
/// root.
fn doc_with(a: &Box_, others: &[(&Box_, Tier)]) -> SignedDoc {
	let mut doc = Doc {
		epoch: 1,
		..Doc::bootstrap_at(&a.name, a.node_pk, "north", vec![
			"http://north.weather.test".into(),
		])
	};
	for (box_, tier) in others {
		doc.boxes.insert(box_.name.clone(), BoxEntry {
			root: *tier == Tier::Root,
			blind: *tier == Tier::Blind,
			..entry(box_.node_pk, "south", &[], false)
		});
	}
	SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap()
}

fn key_in(answer: &[Wire]) -> Option<SealedKey> {
	answer.iter().find_map(|m| match m {
		Wire::Key(key) => Some(key.clone()),
		_ => None,
	})
}

/// **The pen answers a member's beacon with the household's key.** Not at
/// the approval — the joiner isn't on the wire then — but at the *beacon*:
/// a member whose beacon shows a key that isn't the household's is handed
/// it, sealed to its node key, on the connection the beacon came in on. It
/// takes it, answers with a beacon carrying the new id, and the pen has
/// nothing more to say. This is the whole retry (D1, FED-1).
#[test]
fn the_pen_answers_a_members_beacon_with_the_family_key() {
	let (mut a, mut b) = (Box_::new("key_a"), Box_::new("key_b"));
	let signed = doc_with(&a, &[(&b, Tier::Member)]);
	let (na, nb) = (a.open(&signed), b.open(&signed));
	let (pa, pb) = (a.custody(true), b.custody(false));
	assert_ne!(
		pa.family_key_id(),
		pb.family_key_id(),
		"two boots, two minted keys"
	);

	let beacon = nb.beacon();
	assert_eq!(
		beacon.family_key,
		hex::encode(pb.family_key_id()),
		"a beacon says which key the box seals under"
	);
	let answer = inbound(&na, &b.name, &Wire::Beacon(beacon).encode().unwrap());
	let key = key_in(&answer).expect("the pen offers the household's key");
	assert_eq!(key.to, b.node_pk, "sealed to the box that beaconed");
	assert_eq!(key.from, a.name);

	let receipt = inbound(&nb, &a.name, &Wire::Key(key.clone()).encode().unwrap());
	assert!(
		matches!(receipt.as_slice(), [Wire::Beacon(v)] if v.family_key == hex::encode(pa.family_key_id())),
		"taken, and the receipt carries the new id: {receipt:?}"
	);
	assert_eq!(pb.family_key_id(), pa.family_key_id());
	assert_eq!(b.family_key(), a.family_key(), "byte for byte");
	assert!(
		b.dir.join("family.k.retired").is_file(),
		"the minted key is retired beside it, not deleted"
	);

	// The next beacon agrees, and the pen is quiet.
	let quiet = inbound(&na, &b.name, &Wire::Beacon(nb.beacon()).encode().unwrap());
	assert!(key_in(&quiet).is_none(), "agreed keys cost nothing");
	// The same key offered again is held, not refused.
	let again = inbound(&nb, &a.name, &Wire::Key(key).encode().unwrap());
	assert!(matches!(again.as_slice(), [Wire::Beacon(_)]));
	assert_eq!(b.family_key(), a.family_key());
}

/// A blind holder's beacon gets no key — the message is never built — and
/// a box without the pen offers none, whatever the beacons say.
#[test]
fn a_blind_holder_is_offered_nothing_and_only_the_pen_offers() {
	let (mut a, mut b) = (Box_::new("blind_a"), Box_::new("blind_b"));
	let signed = doc_with(&a, &[(&b, Tier::Blind)]);
	let (na, nb) = (a.open(&signed), b.open(&signed));
	let (pa, pb) = (a.custody(true), b.custody(false));

	let answer = inbound(&na, &b.name, &Wire::Beacon(nb.beacon()).encode().unwrap());
	assert!(
		key_in(&answer).is_none(),
		"a blind holder is offered no key"
	);
	assert_ne!(pb.family_key_id(), pa.family_key_id());
	assert_ne!(b.family_key(), a.family_key());

	// The other way: a's beacon shows a key b doesn't hold, and b — no
	// pen — has nothing to hand out.
	let answer = inbound(&nb, &a.name, &Wire::Beacon(na.beacon()).encode().unwrap());
	assert!(key_in(&answer).is_none(), "only the pen hands keys out");
}

/// Who a key is taken from: the box the doc records at root tier, signing
/// with the key the doc records, sealing to *this* box. And a box holding
/// `root.k` never takes one — it is the household's key.
#[test]
fn a_key_is_taken_only_from_the_pen_and_never_by_it() {
	let (mut a, mut b, mut c) =
		(Box_::new("who_a"), Box_::new("who_b"), Box_::new("who_c"));
	let signed = doc_with(&a, &[(&b, Tier::Member), (&c, Tier::Member)]);
	let (_na, nb, nc) = (a.open(&signed), b.open(&signed), c.open(&signed));
	// `b` holds a root.k of its own — a second kit, say — but the doc
	// makes it a member.
	let (pa, pb, pc) = (a.custody(true), b.custody(true), c.custody(false));

	// A member's own key, offered to c under its own name: the doc doesn't
	// make b root, so c takes nothing from it.
	let from_b = SealedKey::seal(&b.wire_key(), &b.name, 1, c.node_pk, pb).unwrap();
	assert!(inbound(&nc, &b.name, &Wire::Key(from_b).encode().unwrap()).is_empty());
	assert_ne!(pc.family_key_id(), pb.family_key_id());

	// The pen's key, but sealed to b, arriving at c: not c's to open.
	let for_b = SealedKey::seal(&a.wire_key(), &a.name, 1, b.node_pk, pa).unwrap();
	assert!(inbound(&nc, &a.name, &Wire::Key(for_b.clone()).encode().unwrap()).is_empty());
	assert_ne!(pc.family_key_id(), pa.family_key_id());

	// A key claiming to be from a, signed by b: the doc's key for `a` is
	// what verifies, not the name in the message.
	let lied = SealedKey::seal(&b.wire_key(), &a.name, 1, c.node_pk, pb).unwrap();
	assert!(inbound(&nc, &a.name, &Wire::Key(lied).encode().unwrap()).is_empty());
	assert_ne!(pc.family_key_id(), pa.family_key_id());

	// The real thing lands.
	let real = SealedKey::seal(&a.wire_key(), &a.name, 1, c.node_pk, pa).unwrap();
	let receipt = inbound(&nc, &a.name, &Wire::Key(real).encode().unwrap());
	assert!(matches!(receipt.as_slice(), [Wire::Beacon(_)]));
	assert_eq!(pc.family_key_id(), pa.family_key_id());
	assert_eq!(c.family_key(), a.family_key());

	// And b, holding a pen, never takes one — even the real thing, sealed
	// to it, from the doc's root.
	assert!(inbound(&nb, &a.name, &Wire::Key(for_b).encode().unwrap()).is_empty());
	assert_ne!(pb.family_key_id(), pa.family_key_id());
	assert_ne!(b.family_key(), a.family_key());
}

/// **A dropped wire reconnects with backoff and re-syncs by comparison.**
///
/// The address is dead when the dialer starts, so it fails, backs off, and
/// keeps trying; when the far side finally comes up the two converge from
/// the on-connect beacon alone — no replay, no catch-up protocol, just the
/// high-water diff.
#[tokio::test]
async fn a_dropped_wire_reconnects_and_resyncs() {
	let (mut a, mut b) = (Box_::new("recon_a"), Box_::new("recon_b"));
	// Take a port and give it straight back, so the first dials are refused
	// immediately rather than hanging in a backlog.
	let addr = {
		let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		l.local_addr().unwrap()
	};
	let signed = doc_of(&a, &b, 1, Some(format!("http://{addr}")));
	let (na, nb) = (a.open(&signed), b.open(&signed));
	let dataset = "chunk".to_string();
	na.heads.accept(&a.head(&dataset, 7)).unwrap();

	// b dials a, which isn't listening yet.
	tokio::spawn(dialer(nb.clone(), a.name.clone()));
	time::sleep(Duration::from_millis(300)).await;
	assert_eq!(
		nb.heads.high_water(&dataset).unwrap().seq,
		0,
		"nothing to learn from a box that isn't there"
	);

	// …and now it is.
	let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
	serve_at(na, listener).await;
	until("b to reconnect and catch up", || {
		nb.heads.high_water(&dataset).unwrap().seq == 7
	})
	.await;
}

// ── loss is survivable by design ───────────────────────────────────────

/// **Dropped, reordered and duplicated messages all land in the same
/// place.**
///
/// The wire runs over a domestic uplink and a broadcast queue that is
/// allowed to drop: none of the four messages may depend on arriving once,
/// in order. Heads carry a sequence and a high-water, docs carry an epoch
/// and a fence, and a ping is loss-tolerant because clients re-request
/// views. This drives `inbound` directly with an abused stream and asserts
/// the end state is the clean one.
///
/// Deliberately a *fixture*, not an instrument: it bypasses the wire on
/// purpose and stays as the reproducibility floor a weathered seed degrades
/// to when it stops reproducing (docs/net_testing.md). The instrument for
/// the same claim is [`a_storm_blown_wire_still_converges`] below.
#[tokio::test]
async fn dropped_reordered_and_duplicated_messages_converge() {
	let (mut a, mut b) = (Box_::new("loss_a"), Box_::new("loss_b"));
	let e1 = doc_of(&a, &b, 1, None);
	// Signed, and deliberately never delivered: the gap is the point.
	let _lost = doc_of(&a, &b, 2, None);
	let e3 = doc_of(&a, &b, 3, None);
	let p = plane();
	let na = a.open(&e1);
	b.open(&e1);
	let dataset = "chunk".to_string();
	let mut clients = p.chunk.subscribe();

	// A protocol-level loss fixture: drop, reorder, duplicate.

	// Out of order, twice over, with a gap in the middle. `e2` never
	// arrives at all — the epoch fence takes `e3` regardless, which is why
	// a missed doc is not a missed federation.
	let abused = vec![
		Wire::Head(b.head(&dataset, 5)),
		Wire::Head(b.head(&dataset, 2)),
		Wire::Head(b.head(&dataset, 5)),
		Wire::Doc(e3.clone()),
		Wire::Doc(e1.clone()),
		Wire::Doc(e3.clone()),
		Wire::Ping(Ping::of("chunk", &ResourceMessage::from("lossy"))),
		Wire::Head(b.head(&dataset, 4)),
	];
	for message in &abused {
		inbound(&na, &b.name, &message.encode().unwrap());
	}

	assert_eq!(
		na.heads.high_water(&dataset).unwrap().seq,
		5,
		"the highest head wins whatever order it arrived in, and a duplicate \
		 is a no-op"
	);
	assert_eq!(
		na.fed.seen_epoch(),
		3,
		"the fence takes the newest doc and refuses the replay of an old one, \
		 even with e2 lost entirely"
	);
	assert!(
		heard(&mut clients, "lossy", 2000).await,
		"and the ping still reached the clients"
	);

	// The clean run, for comparison: same end state, fewer messages.
	let (mut c, mut d) = (Box_::new("loss_c"), Box_::new("loss_d"));
	let clean1 = doc_of(&c, &d, 1, None);
	let clean3 = doc_of(&c, &d, 3, None);
	let nc = c.open(&clean1);
	d.open(&clean1);
	let clean_dataset = "chunk".to_string();
	for message in [Wire::Head(d.head(&clean_dataset, 5)), Wire::Doc(clean3)] {
		inbound(&nc, &d.name, &message.encode().unwrap());
	}
	assert_eq!(nc.heads.high_water(&clean_dataset).unwrap().seq, 5);
	assert_eq!(nc.fed.seen_epoch(), 3);
}

// ── weather ────────────────────────────────────────────────────────────────
//
// docs/net_testing.md's instrument 1: the protocol under weather. These run
// `spawn()`'s whole loop — supervisor, dialers, beacons, sessions — on two
// full nodes, with nothing mocked but the socket: the connector seam hands
// the dialer a weathered [`Link`] into the peer's accept path. Time is
// paused, so every 20 s cadence and 60 s backoff is free — assertions on
// virtual minutes cost real milliseconds. Wall-clock aging
// (`pool::now_secs`, `PEER_DOWN_SECS`) escapes the paused clock, so nothing
// here asserts on peer aging — that stays with the real-time tests until a
// `test_clock` seam is worth its weight.
//
// Every weathered test carries a seed and prints it in the panic message. A
// failing seed becomes a named test; one that stops reproducing (tokio's
// scheduler is not guaranteed-deterministic) is demoted to a `Vec<Wire>`
// fixture like the one above. The convention is written in docs/testing.md.

/// A connector answering every dial with a weathered link into `peer`'s
/// accept path — the far half of what [`routes`] + `accept` do over TCP,
/// with the interposer in the middle. The dialer holds the `a` end, so
/// `a_to_b` is dialer→acceptor weather. Counts dials so a backoff test can
/// assert on the cadence.
///
/// The closure takes the dial's number, **and the weather it builds must
/// fold it into the seed**: real weather doesn't rewind for a redial. The
/// first soak run taught this — a fixed seed replayed the identical frame
/// fate on every attempt, so a seed whose opening pattern killed the
/// handshake killed every handshake, forever.
fn weather_door(
	peer: Arc<Node>,
	weather: impl Fn(u64) -> Weather + Send + Sync + 'static,
	dials: Arc<AtomicU32>,
) -> Connector {
	Arc::new(move |_addr| {
		let dial = dials.fetch_add(1, Ordering::SeqCst) as u64;
		let peer = peer.clone();
		let weather = weather(dial);
		Box::pin(async move {
			let (ours, mut theirs) = Link::weathered(weather);
			tokio::spawn(async move {
				let Some(doc) = peer.doc() else { return };
				if let Ok(who) = handshake(&mut theirs, &peer.key, &doc).await {
					session(peer, who, theirs).await;
				}
			});
			Ok::<_, String>(ours)
		})
	})
}

/// [`until`], with the seed in the panic and the budget in virtual minutes:
/// under a paused clock the sleeps cost nothing, and a failing seed is the
/// whole reproduction recipe.
async fn until_seeded(seed: u64, what: &str, mut check: impl FnMut() -> bool) {
	for _ in 0..2400 {
		if check() {
			return;
		}
		time::sleep(Duration::from_millis(250)).await;
	}
	panic!("timed out waiting for: {what} (seed {seed})");
}

/// **The loss claim, on an instrument.** The same convergence the fixture
/// above pins by hand — drop, reorder, duplicate, a lost epoch — now dealt
/// by a seeded storm against the whole wire: real handshake, real sessions,
/// real beacon comparisons, real backoff. Named seeds call it; the soak
/// below buys it in bulk.
async fn storm_converges(seed: u64) {
	let (mut a, mut b) = (Box_::new("weather_storm_a"), Box_::new("weather_storm_b"));
	let addr = Some("http://north.weather.test".to_string());
	let e1 = doc_of(&a, &b, 1, addr.clone());
	// Signed and never delivered, exactly as in the fixture: the gap is
	// still the point, now with the whole wire in the way.
	let _lost = doc_of(&a, &b, 2, addr.clone());
	let e3 = doc_of(&a, &b, 3, addr);
	let (na, nb) = (a.open(&e1), b.open(&e1));
	nb.set_connector(weather_door(
		na.clone(),
		move |dial| Weather::seeded(seed.wrapping_add(dial)).both(Profile::STORM),
		Arc::new(AtomicU32::new(0)),
	));
	let _t = (spawn(Some(na.clone()), None), spawn(Some(nb.clone()), None));

	let dataset = "chunk".to_string();
	na.heads.accept(&a.head(&dataset, 5)).unwrap();
	until_seeded(seed, "south to learn the head through the storm", || {
		nb.heads.high_water(&dataset).unwrap().seq == 5
	})
	.await;

	// The doc moves two epochs at once, e2 lost entirely — the fence takes
	// e3 regardless, delivered by the next beacon comparison through the
	// same storm.
	na.fed.accept(&e3).unwrap();
	until_seeded(seed, "south to be fenced onto epoch 3", || {
		nb.fed.seen_epoch() == 3
	})
	.await;

	// …and life goes on: a head signed after the flip still crosses.
	na.heads.accept(&a.head(&dataset, 9)).unwrap();
	until_seeded(seed, "the post-flip head to cross", || {
		nb.heads.high_water(&dataset).unwrap().seq == 9
	})
	.await;
}

#[tokio::test(start_paused = true)]
async fn a_storm_blown_wire_still_converges() { storm_converges(20260829u64).await }

/// **A session under rain never wedges.** The app's "media stuck loading"
/// smell, one network state over: a domestic uplink's worth of latency and
/// loss, virtual minutes of it, and every head still lands over the one
/// session.
#[tokio::test(start_paused = true)]
async fn a_session_under_rain_never_wedges() {
	let seed = 40u64;
	let (mut a, mut b) = (Box_::new("weather_rain_a"), Box_::new("weather_rain_b"));
	let signed = doc_of(&a, &b, 1, Some("http://north.weather.test".into()));
	let (na, nb) = (a.open(&signed), b.open(&signed));
	nb.set_connector(weather_door(
		na.clone(),
		move |dial| Weather::seeded(seed.wrapping_add(dial)).both(Profile::RAIN),
		Arc::new(AtomicU32::new(0)),
	));
	let _t = (spawn(Some(na.clone()), None), spawn(Some(nb.clone()), None));

	let dataset = "chunk".to_string();
	// A fresh head every virtual minute, for six of them — a quiet afternoon
	// in a few real milliseconds.
	for seq in 1..=6u64 {
		na.heads.accept(&a.head(&dataset, seq)).unwrap();
		until_seeded(seed, &format!("head {seq} to cross under rain"), || {
			nb.heads.high_water(&dataset).unwrap().seq == seq
		})
		.await;
		time::sleep(Duration::from_secs(60)).await;
	}
	assert!(
		na.links.holds(&b.name) && nb.links.holds(&a.name),
		"rain is weather, not an outage: the one session is still the one \
		 session (seed {seed})"
	);
}

/// **Asymmetry is the point.** A router half-opens mid-session: south stops
/// hearing north while north hears south perfectly — the split a symmetric
/// instrument cannot express and *refused* never rehearses.
///
/// What the instrument taught on its first run: a head's body is *pushed by
/// its owner on seeing the receiver's beacon fall behind* — so one silent
/// direction starves head delivery **both** ways. North→south silent drops
/// north's pushes outright, and it also drops the beacon that would tell
/// south to push — the trigger rides the dead direction. What still flows
/// is south's *beacon* north-ward: north keeps a fresh view of a peer it
/// can no longer feed. Then the sky clears and the ordinary beacon
/// comparison heals both directions with no replay protocol at all.
#[tokio::test(start_paused = true)]
async fn an_asymmetric_silence_starves_both_head_directions() {
	let seed = 4747u64;
	let (mut a, mut b) = (Box_::new("weather_asym_a"), Box_::new("weather_asym_b"));
	let signed = doc_of(&a, &b, 1, Some("http://north.weather.test".into()));
	let (na, nb) = (a.open(&signed), b.open(&signed));
	// North→south weather on a hand-turned dial; south→north stays clear.
	let (north_to_south, sky) = Sky::dial(Profile::CLEAR);
	nb.set_connector(weather_door(
		na.clone(),
		move |dial| Weather::seeded(seed.wrapping_add(dial)).b_to_a(sky.clone()),
		Arc::new(AtomicU32::new(0)),
	));
	let _t = (spawn(Some(na.clone()), None), spawn(Some(nb.clone()), None));

	let (ours, theirs) = ("chunk".to_string(), "media".to_string());
	na.heads.accept(&a.head(&ours, 1)).unwrap();
	until_seeded(seed, "a clear sky to converge first", || {
		nb.heads.high_water(&ours).unwrap().seq == 1
	})
	.await;

	north_to_south.send(Profile::SILENT).unwrap();
	na.heads.accept(&a.head(&ours, 2)).unwrap();
	nb.heads.accept(&b.head(&theirs, 3)).unwrap();
	// North still hears south: the beacon metadata stays fresh over the one
	// live direction…
	until_seeded(seed, "south's beacon to keep reaching north", || {
		na.beacons()
			.get(&b.name)
			.is_some_and(|beacon| beacon.heads.get(&theirs).copied().unwrap_or(0) == 3)
	})
	.await;
	// …and after virtual minutes of it, neither head body has crossed: the
	// starvation is real in both directions, not a race this test got lucky
	// on.
	time::sleep(Duration::from_secs(120)).await;
	assert_eq!(
		nb.heads.high_water(&ours).unwrap().seq,
		1,
		"south must not hear a head through a silent sky (seed {seed})"
	);
	assert_eq!(
		na.heads.high_water(&theirs).unwrap().seq,
		0,
		"and north can't be fed either — south never hears the beacon that \
		 would tell it to push (seed {seed})"
	);

	north_to_south.send(Profile::CLEAR).unwrap();
	until_seeded(seed, "the split to heal on clear", || {
		nb.heads.high_water(&ours).unwrap().seq == 2
			&& na.heads.high_water(&theirs).unwrap().seq == 3
	})
	.await;
}

/// **A doc handover interleaved with a flap.** The wifi at the edge of the
/// yard: 45 s of signal, 45 s of nothing, both directions flipping together
/// — the worst case, because the silent windows line up. The epoch and the
/// head both cross in whatever clear window finally carries them.
#[tokio::test(start_paused = true)]
async fn a_doc_handover_survives_a_flap() {
	let seed = 20260830u64;
	let (mut a, mut b) = (Box_::new("weather_flap_a"), Box_::new("weather_flap_b"));
	let addr = Some("http://north.weather.test".to_string());
	let e1 = doc_of(&a, &b, 1, addr.clone());
	let e2 = doc_of(&a, &b, 2, addr);
	let (na, nb) = (a.open(&e1), b.open(&e1));
	nb.set_connector(weather_door(
		na.clone(),
		move |dial| {
			Weather::seeded(seed.wrapping_add(dial)).both(Sky::flap(
				Profile::CLEAR,
				Profile::SILENT,
				Duration::from_secs(45),
			))
		},
		Arc::new(AtomicU32::new(0)),
	));
	let _t = (spawn(Some(na.clone()), None), spawn(Some(nb.clone()), None));

	let dataset = "chunk".to_string();
	na.heads.accept(&a.head(&dataset, 1)).unwrap();
	until_seeded(seed, "some clear window to converge in", || {
		nb.heads.high_water(&dataset).unwrap().seq == 1
	})
	.await;

	na.fed.accept(&e2).unwrap();
	na.heads.accept(&a.head(&dataset, 4)).unwrap();
	until_seeded(seed, "the doc and the head to cross the flap", || {
		nb.fed.seen_epoch() == 2 && nb.heads.high_water(&dataset).unwrap().seq == 4
	})
	.await;
}

/// **The dialer's backoff, bounded against a half-open door.** Every dial
/// "succeeds" instantly and every handshake starves out its full
/// [`HANDSHAKE_SECS`] — the exact shape the backoff math never met while
/// *refused* was the only rehearsed failure. Ten virtual minutes, counted:
/// a steady knock, not a spin and not a sulk.
#[tokio::test(start_paused = true)]
async fn the_dialer_neither_spins_nor_stalls_against_a_silent_door() {
	let seed = 11u64;
	let (mut a, mut b) = (
		Box_::new("weather_backoff_a"),
		Box_::new("weather_backoff_b"),
	);
	let signed = doc_of(&a, &b, 1, Some("http://north.weather.test".into()));
	let (na, nb) = (a.open(&signed), b.open(&signed));
	let dials = Arc::new(AtomicU32::new(0));
	nb.set_connector(weather_door(
		na.clone(),
		move |dial| Weather::seeded(seed.wrapping_add(dial)).both(Profile::SILENT),
		dials.clone(),
	));
	let _t = spawn(Some(nb.clone()), None);

	time::sleep(Duration::from_secs(600)).await;
	let n = dials.load(Ordering::SeqCst);
	// Each cycle costs the 10 s handshake starve plus a wait in
	// [window/2, window], windows doubling from 1 s and capped at 60 — so
	// ten minutes holds at least ~13 cycles when every wait lands long and
	// at most ~19 when every wait lands short. The slack is for the
	// scheduler, not the math.
	assert!(
		(10..=25).contains(&n),
		"a half-open door earns a steady knock: {n} dials in 10 virtual \
		 minutes (seed {seed})"
	);
	assert!(
		!nb.links.holds(&a.name),
		"and no session was ever claimed through it (seed {seed})"
	);
}

/// The lottery — docs/net_testing.md's step 6, `#[ignore]`d because it buys
/// its confidence in bulk. Run it by hand before a release:
///
/// ```text
/// cargo test -p talebox --lib fed::tests::the_seed_soak -- --ignored
/// ```
///
/// A failing seed becomes a named test the way
/// [`dropped_reordered_and_duplicated_messages_converge`] is the pinned form
/// of one bad afternoon; one that stops reproducing is demoted to a
/// `Vec<Wire>` fixture. The convention lives in docs/testing.md.
#[tokio::test(start_paused = true)]
#[ignore = "the seed soak: many storms, run by hand before a release"]
async fn the_seed_soak() {
	for i in 0..24u64 {
		storm_converges(0x5eed_0000 + i).await;
	}
}

// ── three in a triangle ────────────────────────────────────────────────────
//
// Everything above is pairwise, and docs/testing.md names ">2 nodes" as the
// cheapest big hole now that the connector seam exists. What a third box
// makes visible, pinned below: the plane relays without ever meaning to. A
// beacon advertises every dataset a box *holds*, not just its own
// ([`Node::high_waters`]), and [`Node::heard`] answers with its stored copy
// of any head the peer is behind on, owner or not — the owner's signature
// riding along, re-verified on arrival against the same enrolled set. The
// doc is root-signed, so [`fence_by_delivery`] from a middleman is exactly
// as good as from the signer. No route table, no forwarding — the same
// beacon comparison, one more box. The weather section's rules still hold:
// seeds in every panic, dial counts folded into seeds, and nothing asserted
// on peer aging.

/// Where a dial lands. East carries no address at all, so by
/// [`should_dial`] it dials both of these and nobody dials it.
const A_ROAD: &str = "http://a.weather.test";
const B_ROAD: &str = "http://b.weather.test";

/// The weather on one road, rebuilt per dial — the same redial rule as
/// [`weather_door`]: the closure takes that road's own dial count and must
/// fold it into the seed, because real weather doesn't rewind for a redial.
/// `None` is a road that isn't there: the dial fails the way an unreachable
/// address does, and the dialer backs off.
type RoadWeather = Arc<dyn Fn(u64) -> Option<Weather> + Send + Sync>;

fn clear_road(seed: u64) -> RoadWeather {
	Arc::new(move |dial| Some(Weather::seeded(seed.wrapping_add(dial))))
}

fn storm_road(seed: u64) -> RoadWeather {
	Arc::new(move |dial| {
		Some(Weather::seeded(seed.wrapping_add(dial)).both(Profile::STORM))
	})
}

/// The gap itself.
fn no_road() -> RoadWeather { Arc::new(|_| None) }

/// One dialable peer behind an address.
struct Road {
	peer: Arc<Node>,
	weather: RoadWeather,
	dials: AtomicU32,
}

impl Road {
	fn to(peer: &Arc<Node>, weather: RoadWeather) -> Self {
		Self {
			peer: peer.clone(),
			weather,
			dials: AtomicU32::new(0),
		}
	}
}

/// [`weather_door`] with an atlas: the dialed address picks the door, so
/// one node's dialers reach two different peers through two different
/// skies. Each node holds its *own* atlas, which is what keeps the weather
/// a property of the link rather than of the destination.
fn weather_roads(roads: BTreeMap<String, Road>) -> Connector {
	let roads = Arc::new(roads);
	Arc::new(move |addr| {
		let roads = roads.clone();
		Box::pin(async move {
			let road = roads
				.get(&addr)
				.unwrap_or_else(|| panic!("no road to {addr} in this test's atlas"));
			let dial = road.dials.fetch_add(1, Ordering::SeqCst) as u64;
			let weather = (road.weather)(dial).ok_or(format!("{addr}: no route"))?;
			let peer = road.peer.clone();
			let (ours, mut theirs) = Link::weathered(weather);
			tokio::spawn(async move {
				let Some(doc) = peer.doc() else { return };
				if let Ok(who) = handshake(&mut theirs, &peer.key, &doc).await {
					session(peer, who, theirs).await;
				}
			});
			Ok::<_, String>(ours)
		})
	})
}

/// A doc naming three boxes at `epoch` — households north, south and east.
/// `a` and `b` are dialable at [`A_ROAD`] and [`B_ROAD`]; `c` lists no
/// address, exactly like a NAT'd household. Mirrors [`doc_of`]'s shape.
fn doc_trio(a: &Box_, b: &Box_, c: &Box_, epoch: u64) -> SignedDoc {
	let mut doc = Doc {
		epoch,
		..Doc::bootstrap(&a.name, a.node_pk, "north")
	};
	doc.boxes.insert(
		a.name.clone(),
		entry(a.node_pk, "north", &[A_ROAD.to_string()], true),
	);
	doc.boxes.insert(
		b.name.clone(),
		entry(b.node_pk, "south", &[B_ROAD.to_string()], false),
	);
	doc
		.boxes
		.insert(c.name.clone(), entry(c.node_pk, "east", &[], false));
	SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap()
}

/// Wires the triangle and starts all three nodes' whole loops. East dials
/// both roads; whichever of `a`/`b` has the lower name dials the other, so
/// both hold an atlas and exactly one uses it.
fn wire_trio(
	na: &Arc<Node>,
	nb: &Arc<Node>,
	nc: &Arc<Node>,
	c_to_a: RoadWeather,
	c_to_b: RoadWeather,
	a_to_b: RoadWeather,
) -> Vec<tokio::task::JoinHandle<()>> {
	nc.set_connector(weather_roads(BTreeMap::from([
		(A_ROAD.to_string(), Road::to(na, c_to_a)),
		(B_ROAD.to_string(), Road::to(nb, c_to_b)),
	])));
	na.set_connector(weather_roads(BTreeMap::from([(
		B_ROAD.to_string(),
		Road::to(nb, a_to_b.clone()),
	)])));
	nb.set_connector(weather_roads(BTreeMap::from([(
		A_ROAD.to_string(),
		Road::to(na, a_to_b),
	)])));
	let mut tasks = spawn(Some(na.clone()), None);
	tasks.extend(spawn(Some(nb.clone()), None));
	tasks.extend(spawn(Some(nc.clone()), None));
	tasks
}

/// **A doc crosses the triangle's gap.** North signs epoch 2 while east
/// can't reach it at all; south hears both. The fence relays without
/// meaning to: the doc is root-signed and [`Node::heard`] hands *its* copy
/// to any peer beaconing an older epoch ([`fence_by_delivery`]), so a
/// middleman's delivery is exactly as good as the signer's. East lands on
/// epoch 2 having never once spoken to the box that signed it.
#[tokio::test(start_paused = true)]
async fn a_doc_crosses_the_triangle_gap_through_the_middleman() {
	let seed = 30001u64;
	let (mut a, mut b, mut c) = (
		Box_::new("weather_tri_doc_a"),
		Box_::new("weather_tri_doc_b"),
		Box_::new("weather_tri_doc_c"),
	);
	let e1 = doc_trio(&a, &b, &c, 1);
	let e2 = doc_trio(&a, &b, &c, 2);
	let (na, nb, nc) = (a.open(&e1), b.open(&e1), c.open(&e1));
	let _t = wire_trio(
		&na,
		&nb,
		&nc,
		no_road(),               // east ↮ north: the gap
		clear_road(seed ^ 0xCB), // east ↔ south
		clear_road(seed ^ 0xAB), // north ↔ south
	);

	na.fed.accept(&e2).unwrap();
	until_seeded(seed, "east to be fenced onto epoch 2 via south", || {
		nc.fed.seen_epoch() == 2
	})
	.await;
	assert!(
		!nc.links.holds(&a.name) && !na.links.holds(&c.name),
		"the gap was real: east and north never wired (seed {seed})"
	);
}

/// **A head crosses the gap too, in both directions, because any holder
/// pushes.** [`an_asymmetric_silence_starves_both_head_directions`] reads
/// "a head's body is pushed by its owner", but that is only what a *pair*
/// makes visible: a beacon advertises every dataset a box holds
/// ([`Node::high_waters`]), and [`Node::heard`] pushes its stored copy of
/// whatever the peer is behind on — the owner's signature riding along,
/// verified on arrival against the same enrolled set. So a household
/// reachable only through a middleman still hears its family's writes, and
/// the family still hears its.
#[tokio::test(start_paused = true)]
async fn a_head_crosses_the_triangle_gap_because_any_holder_pushes() {
	let seed = 30002u64;
	let (mut a, mut b, mut c) = (
		Box_::new("weather_tri_head_a"),
		Box_::new("weather_tri_head_b"),
		Box_::new("weather_tri_head_c"),
	);
	let signed = doc_trio(&a, &b, &c, 1);
	let (na, nb, nc) = (a.open(&signed), b.open(&signed), c.open(&signed));
	let _t = wire_trio(
		&na,
		&nb,
		&nc,
		no_road(),               // east ↮ north: the gap
		clear_road(seed ^ 0xCB), // east ↔ south
		clear_road(seed ^ 0xAB), // north ↔ south
	);

	let (norths, easts) = ("chunk".to_string(), "media".to_string());
	na.heads.accept(&a.head(&norths, 2)).unwrap();
	nc.heads.accept(&c.head(&easts, 3)).unwrap();
	until_seeded(seed, "north's head to reach east through south", || {
		nc.heads.high_water(&norths).unwrap().seq == 2
	})
	.await;
	until_seeded(seed, "east's head to reach north through south", || {
		na.heads.high_water(&easts).unwrap().seq == 3
	})
	.await;
	assert!(
		!nc.links.holds(&a.name) && !na.links.holds(&c.name),
		"and never over a direct wire (seed {seed})"
	);
}

/// **The storm, with three boxes** — [`storm_converges`]'s big sibling and
/// the first N>2 convergence claim on the instrument. Every road weathered
/// with [`Profile::STORM`]; a head sealed at north and a doc bump both land
/// at south *and* east, by whichever routes the storm leaves standing.
#[tokio::test(start_paused = true)]
async fn a_triangle_under_storm_still_converges() {
	let seed = 30003u64;
	let (mut a, mut b, mut c) = (
		Box_::new("weather_tri_storm_a"),
		Box_::new("weather_tri_storm_b"),
		Box_::new("weather_tri_storm_c"),
	);
	let e1 = doc_trio(&a, &b, &c, 1);
	let e2 = doc_trio(&a, &b, &c, 2);
	let (na, nb, nc) = (a.open(&e1), b.open(&e1), c.open(&e1));
	// Three roads, three salts: one storm each, not one storm mirrored.
	let _t = wire_trio(
		&na,
		&nb,
		&nc,
		storm_road(seed ^ 0x1),
		storm_road(seed ^ 0x2),
		storm_road(seed ^ 0x3),
	);

	let dataset = "chunk".to_string();
	na.heads.accept(&a.head(&dataset, 5)).unwrap();
	until_seeded(
		seed,
		"the head to land on both peers through the storm",
		|| {
			nb.heads.high_water(&dataset).unwrap().seq == 5
				&& nc.heads.high_water(&dataset).unwrap().seq == 5
		},
	)
	.await;

	na.fed.accept(&e2).unwrap();
	until_seeded(seed, "both peers to be fenced onto epoch 2", || {
		nb.fed.seen_epoch() == 2 && nc.fed.seen_epoch() == 2
	})
	.await;
}

/// **An isolated box converges the moment any one road clears.** East
/// starts with no working road at all — north refuses outright, south is a
/// half-open silence — while north and south converge without it. Then the
/// road to *south* clears, and everything east missed arrives through the
/// middleman: the healed route doesn't have to be the signer's.
#[tokio::test(start_paused = true)]
async fn an_isolated_box_converges_when_any_one_road_clears() {
	let seed = 30004u64;
	let (mut a, mut b, mut c) = (
		Box_::new("weather_tri_heal_a"),
		Box_::new("weather_tri_heal_b"),
		Box_::new("weather_tri_heal_c"),
	);
	let e1 = doc_trio(&a, &b, &c, 1);
	let e2 = doc_trio(&a, &b, &c, 2);
	let (na, nb, nc) = (a.open(&e1), b.open(&e1), c.open(&e1));
	let (east_south, sky) = Sky::dial(Profile::SILENT);
	let c_to_b: RoadWeather = Arc::new(move |dial| {
		Some(Weather::seeded((seed ^ 0xB).wrapping_add(dial)).both(sky.clone()))
	});
	let _t = wire_trio(&na, &nb, &nc, no_road(), c_to_b, clear_road(seed ^ 0xA));

	let dataset = "chunk".to_string();
	na.heads.accept(&a.head(&dataset, 4)).unwrap();
	na.fed.accept(&e2).unwrap();
	until_seeded(seed, "south to converge while east is cut off", || {
		nb.heads.high_water(&dataset).unwrap().seq == 4 && nb.fed.seen_epoch() == 2
	})
	.await;
	// Virtual minutes more of it, and east has heard nothing: the isolation
	// is real, not a race this test got lucky on.
	time::sleep(Duration::from_secs(120)).await;
	assert_eq!(nc.fed.seen_epoch(), 1, "no road, no doc (seed {seed})");
	assert_eq!(
		nc.heads.high_water(&dataset).unwrap().seq,
		0,
		"no road, no head (seed {seed})"
	);

	east_south.send(Profile::CLEAR).unwrap();
	until_seeded(seed, "east to converge through the one healed road", || {
		nc.fed.seen_epoch() == 2 && nc.heads.high_water(&dataset).unwrap().seq == 4
	})
	.await;
	assert!(
		!nc.links.holds(&a.name),
		"north stayed unreachable the whole time (seed {seed})"
	);
}

// ── the ceiling ────────────────────────────────────────────────────────────

/// The 4 KiB ceiling does not bend, so the beacon does: a node with
/// hundreds of datasets still beacons, because a beacon that can't be sent
/// is a peer the screen calls dead.
#[test]
fn a_beacon_too_big_for_the_wire_is_trimmed_not_dropped() {
	let mut beacon = Beacon::now("babab", 1, 0);
	for i in 0..500u64 {
		beacon.heads.insert(format!("dataset_{i}"), i + 1);
	}
	assert!(Wire::Beacon(beacon.clone()).encode().is_err());
	let trimmed = fit(beacon);
	assert!(
		Wire::Beacon(trimmed.clone()).encode().is_ok(),
		"it fits now"
	);
	assert!(!trimmed.heads.is_empty(), "and it still says something");
	// The busiest datasets survive: a peer is likeliest to be behind on
	// those, and the rest ride the next comparison.
	assert!(
		trimmed.heads.values().min().unwrap() > &1,
		"the quietest datasets are the ones dropped"
	);
}

// ── the release wave ─────────────────────────────────────────────

/// A gate wanting `readers` holders on `0.8.0`, with the defaults a
/// publisher gets without typing anything: six hours of grace, owner last.
fn gate(readers: u32) -> Gate {
	Gate {
		beacon: "0.8.0".into(),
		readers,
		grace_secs: 6 * 60 * 60,
		owner_last: true,
	}
}

fn beacon(node: &str, build: &str) -> Beacon {
	Beacon {
		node: node.into(),
		build: build.into(),
		..Default::default()
	}
}

/// **Readers first, owner last.** The one ordering the wave exists for.
///
/// The rule itself is [`Gate::satisfied`] — root-signed, so no node can
/// talk itself into going first. What is pinned here is the half that is
/// this crate's: counting the holders reporting the gate's build, out of
/// the beacons the wire actually heard.
#[test]
fn the_wave_orders_reader_before_owner() {
	let gate = gate(1);
	let holders = vec!["dabab".to_string()];
	let mut beacons = BTreeMap::new();
	beacons.insert("dabab".to_string(), beacon("dabab", "0.7.0"));

	// The reader owns nothing, so it goes on sight of the head.
	let reader = wave_ready(Some(&gate), "0.8.0", false, &[], &beacons, 0);
	assert!(reader.ready, "{}", reader.why);

	// The owner waits, because its holder is still on the old build.
	let owner = wave_ready(Some(&gate), "0.8.0", true, &holders, &beacons, 0);
	assert!(!owner.ready, "the owner goes last");
	assert!(owner.why.contains("dabab"), "and says who it waits on");

	// …and moves once that holder beacons the new one.
	beacons.get_mut("dabab").unwrap().build = "0.8.0".into();
	let owner = wave_ready(Some(&gate), "0.8.0", true, &holders, &beacons, 0);
	assert!(owner.ready, "{}", owner.why);
}

/// **A dead peer must not pin the fleet.** The wave is an ordering
/// preference, not a safety property — the safety property is that format
/// versions ride heads, so an old build refusing a future snapshot is a
/// `FromTheFuture` and not a mystery.
#[test]
fn the_grace_window_releases_an_owner_from_a_corpse() {
	let gate = gate(1);
	let holders = vec!["dabab".to_string()];
	let beacons = BTreeMap::new();
	assert!(!wave_ready(Some(&gate), "0.8.0", true, &holders, &beacons, 0).ready);
	let past = wave_ready(
		Some(&gate),
		"0.8.0",
		true,
		&holders,
		&beacons,
		gate.grace_secs,
	);
	assert!(past.ready, "{}", past.why);
	assert!(
		past.why.contains("grace"),
		"and says why it stopped waiting: {}",
		past.why
	);
}

/// **An ungated release is not gated.** The publisher didn't sign an order,
/// so this node does not invent one — deciding its own release policy is
/// exactly what the signed field exists to prevent.
#[test]
fn a_release_with_no_gate_goes_straight_through() {
	let holders = vec!["dabab".to_string()];
	let beacons = BTreeMap::new();
	let owner = wave_ready(None, "0.8.0", true, &holders, &beacons, 0);
	assert!(owner.ready, "{}", owner.why);
	assert!(owner.why.contains("no release gate"), "{}", owner.why);
}

/// A gate counts healthy readers *from beacons* — the field
/// `pool::release::Gate` reserved and nothing could read until now.
///
/// It bars the owner, never a reader: a gate that could hold a reader is a
/// gate no reader could ever satisfy, which is a fleet that never updates.
#[test]
fn a_gate_counts_healthy_readers_from_beacons() {
	let gate = gate(2);
	let holders = vec!["dabab".to_string(), "fabab".to_string()];
	let mut beacons: BTreeMap<String, Beacon> = holders
		.iter()
		.map(|name| (name.clone(), beacon(name, "0.7.0")))
		.collect();

	assert!(
		wave_ready(Some(&gate), "0.8.0", false, &holders, &beacons, 0).ready,
		"a reader is never gated, or nobody could ever be the first one"
	);

	let owner = |beacons: &BTreeMap<String, Beacon>| {
		wave_ready(Some(&gate), "0.8.0", true, &holders, beacons, 0)
	};
	let held = owner(&beacons);
	assert!(!held.ready, "nobody is running it yet");
	assert!(held.why.contains("2 holder(s) on 0.8.0"), "{}", held.why);
	beacons.get_mut("dabab").unwrap().build = "0.8.0".into();
	assert!(!owner(&beacons).ready, "one holder is not two");
	beacons.get_mut("fabab").unwrap().build = "0.8.0".into();
	assert!(owner(&beacons).ready, "{}", owner(&beacons).why);

	// …and a corpse still can't pin it.
	beacons.get_mut("fabab").unwrap().build = "0.7.0".into();
	assert!(
		wave_ready(
			Some(&gate),
			"0.8.0",
			true,
			&holders,
			&beacons,
			gate.grace_secs
		)
		.ready
	);
}

/// `owner_last = false` is a publisher saying "no ordering on this one" —
/// a hotfix everyone should take at once. Honoured, because it is signed.
#[test]
fn a_gate_that_doesnt_want_the_owner_last_doesnt_get_it() {
	let gate = Gate {
		owner_last: false,
		..gate(3)
	};
	let holders = vec!["dabab".to_string()];
	let beacons = BTreeMap::new();
	assert!(wave_ready(Some(&gate), "0.8.0", true, &holders, &beacons, 0).ready);
}

/// The two halves the wave reads out of the doc: who holds our datasets,
/// and whether we hold a pen at all.
#[test]
fn the_wave_reads_its_holders_and_its_ownership_from_the_doc() {
	let (me, peer, pi) = (
		Doc::node_name(&[1u8; 32]),
		Doc::node_name(&[2u8; 32]),
		Doc::node_name(&[3u8; 32]),
	);
	let mut doc = Doc::bootstrap(&me, [1u8; 32], "north");
	doc
		.boxes
		.insert(peer.clone(), entry([2u8; 32], "south", &[], false));
	let mut mobile = entry([3u8; 32], "road", &[], false);
	mobile.mobile = true;
	doc.boxes.insert(pi.clone(), mobile);

	// **Pins hold, never count** — a Pi that drives away must not be able to
	// hold an owner on last month's build.
	assert_eq!(my_holders(&doc, &me), vec![peer]);

	// Ownership is the record's `write`, and a name no `write` gives one box
	// is nobody's in particular.
	doc.datasets.insert("chunk".into(), DatasetEntry {
		write: Some(Write::Boxes(vec![me.clone()])),
		..Default::default()
	});
	assert!(owns_anything(&doc, &me, &["chunk".to_string()]));
	assert!(!owns_anything(&doc, &me, &["media".to_string()]));
	// An unowned dataset makes nobody an owner and nobody wait.
	assert!(!owns_anything(&doc, &me, &["auth".to_string()]));
}

// ── moving a pen ─────────────────────────────────────────────────

/// **The diff that decides whose sessions get dropped**, in both
/// directions and with the negative case that gives the other two teeth.
///
/// A pen this box never held and never gains is not this box's business,
/// however loudly it moved: dropping every session on every doc receipt
/// would make an epoch bump feel like an outage, and a family that
/// experiences a ceremony as an outage stops running ceremonies.
#[test]
fn only_the_pens_that_moved_under_us_count() {
	let (me, peer, third) = (
		Doc::node_name(&[1u8; 32]),
		Doc::node_name(&[2u8; 32]),
		Doc::node_name(&[3u8; 32]),
	);
	let mut was = Doc::bootstrap(&me, [1u8; 32], "north");
	was
		.boxes
		.insert(peer.clone(), entry([2u8; 32], "south", &[], false));
	was
		.boxes
		.insert(third.clone(), entry([3u8; 32], "east", &[], false));
	let (mine, theirs) = ("chunk".to_string(), "media".to_string());
	// The record starts with one pen in each hand, so a flip below is a
	// change of owner and not a first appearance.
	was.datasets.insert(mine.clone(), DatasetEntry {
		write: Some(Write::Boxes(vec![me.clone()])),
		..Default::default()
	});
	was.datasets.insert(theirs.clone(), DatasetEntry {
		write: Some(Write::Boxes(vec![peer.clone()])),
		..Default::default()
	});

	// Nothing changed: an epoch that only fences is not a flip.
	let same = Doc {
		epoch: 2,
		..was.clone()
	};
	assert!(pens_moved(&was, &same, &me, std::slice::from_ref(&mine)).is_empty());

	// Losing one: ours goes to the peer, and only ours.
	let mut lost = was.clone();
	lost.datasets.insert(mine.clone(), DatasetEntry {
		write: Some(Write::Boxes(vec![peer.clone()])),
		..Default::default()
	});
	assert_eq!(
		pens_moved(&was, &lost, &me, &[mine.clone(), theirs.clone()]),
		[mine.clone()].into_iter().collect::<BTreeSet<_>>()
	);

	// Gaining one counts just as much: the sessions this box is already
	// holding were opened against a node that could only serve reads.
	let mut gained = was.clone();
	gained.datasets.insert(theirs.clone(), DatasetEntry {
		write: Some(Write::Boxes(vec![me.clone()])),
		..Default::default()
	});
	assert_eq!(
		pens_moved(&was, &gained, &me, &[]),
		[theirs.clone()].into_iter().collect::<BTreeSet<_>>()
	);

	// …and a pen moving between two other households is real, and none of
	// our clients' business.
	let mut elsewhere = was.clone();
	elsewhere.datasets.insert(theirs.clone(), DatasetEntry {
		write: Some(Write::Boxes(vec![third.clone()])),
		..Default::default()
	});
	assert!(pens_moved(&was, &elsewhere, &me, &[theirs]).is_empty());
}

/// **Doc receipt drops the moved dataset's sessions, and no others.**
///
/// Over the real [`Node::take_doc`] and the real [`Plane`], because the
/// thing under test is a broadcast landing on one carried service's fanout
/// — which is exactly the part that can be right in a pure function and
/// wrong in the process.
#[tokio::test]
async fn a_doc_that_moves_a_pen_closes_that_datasets_sessions() {
	let p = plane();
	// In turn with the other pen-move cells — see [`PEN_MOVES`], and the
	// dataset name below is the load-bearing bit.
	let _turn = PEN_MOVES.lock().await;
	let (mut a, mut b) = (Box_::new("close_a"), Box_::new("close_b"));
	let e1 = doc_owning(&a, &b, 1, None, "chunk", &a.name);
	let na = a.open(&e1);
	b.open(&e1);
	let mine = "chunk".to_string();
	let moved = format!("{PEN_MOVED}/{mine}");
	let mut clients = p.chunk.subscribe();

	// Epoch 2 hands a's chunk dataset to b. a is the node losing the pen.
	na.take_doc(&b.name, &doc_owning(&a, &b, 2, None, &mine, &b.name));
	assert_eq!(na.fed.seen_epoch(), 2);

	assert!(
		closed(&mut clients, &moved, 500).await,
		"the pen moved off this box and nobody's socket was dropped \u{2014} a nudge \
		 is not enough, an app holding a socket against a fenced owner has to \
		 reconnect, and only a close makes it"
	);

	// Epoch 3 says the same thing again. Fencing every peer is what an epoch
	// does; closing every session is not, and a doc that moves no pen must
	// cost nobody their connection.
	na.take_doc(&b.name, &doc_owning(&a, &b, 3, None, &mine, &b.name));
	assert_eq!(na.fed.seen_epoch(), 3);
	assert!(
		!closed(&mut clients, &moved, 300).await,
		"an epoch bump that changes no owner is not an outage"
	);
}

/// **A doc that reached the disk from another process is a delivery too.**
///
/// `talebox doc sign` — and a checkout on a box whose node wasn't up to be
/// nudged — writes the doc beside the pool, and the beacon loop re-reads
/// it. That re-read used to enroll and nothing else: a pen that moved on
/// disk left every session open against a fenced owner, and nothing was
/// demoted (FED-4a).
#[tokio::test]
async fn a_pen_that_moved_on_disk_closes_sessions_when_the_node_rereads_it() {
	let p = plane();
	// In turn with the other pen-move cells — see [`PEN_MOVES`].
	let _turn = PEN_MOVES.lock().await;
	let (mut a, mut b) = (Box_::new("reread_a"), Box_::new("reread_b"));
	let e1 = doc_owning(&a, &b, 1, None, "chunk", &a.name);
	let na = a.open(&e1);
	b.open(&e1);
	let mine = "chunk".to_string();
	let mut clients = p.chunk.subscribe();

	// Another process writes epoch 2 beside a's pool — a second `Fed` on
	// the same directory, which is exactly what the CLI is.
	let other = Fed::open(&a.pool_root(), RootKey::from_bytes(ROOT).public()).unwrap();
	other
		.accept(&doc_owning(&a, &b, 2, None, &mine, &b.name))
		.unwrap();
	assert_eq!(na.doc().unwrap().epoch, 1, "the node hasn't looked yet");

	na.reread_doc();
	assert_eq!(na.fed.seen_epoch(), 2, "and now it has");
	assert!(
		closed(&mut clients, &format!("{PEN_MOVED}/{mine}"), 500).await,
		"the pen moved on disk and nobody's socket was dropped \u{2014} a re-read \
		 that only enrolls leaves every app writing at a fenced owner"
	);
	assert_eq!(
		na.demotions().len(),
		1,
		"and the pen this box lost is on its ledger, as it would be off the wire"
	);
}

/// The other direction. A node *gaining* a pen has been serving reads of
/// that dataset as a fenced replica; its clients have to come back and find
/// out they may write now.
#[tokio::test]
async fn a_doc_that_hands_us_a_pen_closes_them_too() {
	let p = plane();
	// In turn with the other pen-move cells — see [`PEN_MOVES`].
	let _turn = PEN_MOVES.lock().await;
	let (mut a, mut b) = (Box_::new("gain_a"), Box_::new("gain_b"));
	let e1 = doc_owning(&a, &b, 1, None, "chunk", &a.name);
	a.open(&e1);
	let nb = b.open(&e1);
	let theirs = "chunk".to_string();
	let mut clients = p.chunk.subscribe();

	nb.take_doc(&a.name, &doc_owning(&a, &b, 2, None, &theirs, &b.name));
	assert!(
		closed(&mut clients, &format!("{PEN_MOVED}/{theirs}"), 500).await,
		"the pen landed here and the sockets held against the old owner \
		 were left open"
	);
}

/// **"Sent" is not "took it"**, over a real socket.
///
/// The whole checkout ceremony rests on this: a fence is only a fence if the
/// node losing the pen *read* the doc, so a peer answers a doc it accepted
/// with a beacon carrying the epoch it ended up on, and [`fence_owner`]
/// refuses to call anything else a delivery.
#[tokio::test]
async fn the_old_owner_confirms_the_epoch_it_ended_up_on() {
	let (mut a, mut b) = (Box_::new("fence_ok_a"), Box_::new("fence_ok_b"));
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = format!("http://{}", listener.local_addr().unwrap());
	let e1 = doc_of(&a, &b, 1, Some(addr.clone()));
	let na = a.open(&e1);
	b.open(&e1);
	serve_at(na.clone(), listener).await;

	// b hands a the doc that takes a's pen away, the way the CLI's ceremony
	// does: one short connection, and an answer or a refusal. The dataset is
	// not a service's name: this cell is about the confirmation, and a pen
	// move under `chunk` would put a close on the shared fanout for
	// [`PEN_MOVES`] to trip over.
	let signed = doc_owning(&a, &b, 2, Some(addr), "fence_probe", &b.name);
	let doc = signed.parse().unwrap();
	let key = WireKey::load(&b.node_key()).unwrap();
	let confirmed = fence_owner(&a.name, &doc, &signed, &key)
		.await
		.expect("the old owner to say where it ended up");

	assert!(confirmed.contains("confirmed epoch 2"), "{confirmed}");
	assert_eq!(na.fed.seen_epoch(), 2, "and to actually be fenced by it");
}

/// A peer that cannot be dialed at all is not a peer that took anything, and
/// [`deliver_to`] says so before a doc is ever handed over. This is the
/// partition the CLI refuses on — `doc.rs`'s tests pin the refusal it turns
/// into.
#[tokio::test]
async fn a_peer_that_cannot_be_dialed_never_confirms() {
	let (mut a, mut b) = (Box_::new("fence_no_a"), Box_::new("fence_no_b"));
	// A port taken and given straight back: refused now, not hanging.
	let addr = {
		let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		format!("http://{}", l.local_addr().unwrap())
	};
	let e1 = doc_of(&a, &b, 1, Some(addr.clone()));
	a.open(&e1);
	b.open(&e1);

	let signed = doc_owning(&a, &b, 2, Some(addr), "fence_probe", &b.name);
	let doc = signed.parse().unwrap();
	let key = WireKey::load(&b.node_key()).unwrap();
	assert!(fence_owner(&a.name, &doc, &signed, &key).await.is_err());

	// …and a node the doc gives no address to cannot be told at all: it
	// dials us, and it has no reason to.
	let why = fence_owner(&b.name, &doc, &signed, &key).await.unwrap_err();
	assert!(why.contains("no address"), "{why}");
}

// ── the pen, the stage, and coming home ────────────────────────────────

/// **What the doc leaves this box a pen for**, which is the allow-list a
/// stage signs heads under — and which is the fence's own predicate, so a
/// stage can never refuse to seal a write it just accepted.
#[test]
fn what_a_stage_may_sign_for_is_what_the_doc_leaves_it() {
	let (me, peer) = (Doc::node_name(&[1u8; 32]), Doc::node_name(&[2u8; 32]));
	let mut doc = Doc::bootstrap(&me, [1u8; 32], "north");
	doc
		.boxes
		.insert(peer.clone(), entry([2u8; 32], "south", &[], false));
	let theirs = "notes".to_string();
	doc.datasets.insert(theirs.clone(), DatasetEntry {
		write: Some(Write::Boxes(vec![peer.clone()])),
		..Default::default()
	});

	let held = pens_held(&doc, &me, std::slice::from_ref(&theirs));
	assert!(
		!held.contains(&theirs),
		"a dataset this box merely holds a replica of is not a pen it may sign"
	);
	assert!(
		held.contains("chunk") && held.contains("kurji") && held.contains("auth"),
		"the default config's own names have no owner at all, so everybody may \
		 write them and everybody may seal them — table entry or not, and with \
		 no head sealed yet: {held:?}"
	);

	// …and the exception table wins over all of it, in the direction that
	// matters: a pen checked out to south stops being ours when the doc says.
	doc.datasets.insert("chunk".into(), DatasetEntry {
		write: Some(Write::Boxes(vec![peer.clone()])),
		..Default::default()
	});
	assert!(!pens_held(&doc, &me, &[]).contains("chunk"));
}

/// **A box that is not a stage publishes heads exactly as it always did.**
///
/// The load-bearing negative. [`Heads::stage`] is set from the doc now, and
/// a wiring that set it on every box would leave every non-owner unable to
/// seal — which is not a fence, it is an outage, and it would look like one
/// only under partition. So this asserts today's behaviour verbatim,
/// *including* the part that surprises: an ordinary box signs a head for a
/// dataset it does not own, because a holder sealing its own snapshot of
/// somebody else's notes is what a replica has always done. The fence stops
/// writes; it was never the thing that stopped seals.
#[test]
fn a_box_that_is_not_a_stage_publishes_heads_exactly_as_before() {
	let (mut a, b) = (Box_::new("pen_held_a"), Box_::new("pen_held_b"));
	let (mine, theirs) = ("chunk".to_string(), "notes".to_string());
	let na = a.open(&doc_owning(&a, &b, 1, None, &theirs, &b.name));

	assert_eq!(na.heads.pen(), Pen::Held, "nobody elected this box a stage");
	na.heads
		.accept(&a.head(&mine, 1))
		.expect("its own dataset, obviously");
	na.heads.accept(&a.head(&theirs, 1)).expect(
		"and a dataset south owns: this box holds a replica of it and seals \
		 snapshots of what it holds, exactly as it did in chapter 2",
	);
}

/// **A stage signs heads for what it owns and refuses everything else.**
///
/// The pen comes off the doc, on the same delivery that enrolls the peers'
/// keys — so it needs no restart and cannot drift from the fence's idea of
/// who owns what. The last assertion is the one that keeps a stage useful:
/// refusing to *replicate* the owner's head would turn a stage into a box
/// that cannot hold what it was pinned to hold.
#[test]
fn a_stage_signs_heads_only_for_the_pens_the_doc_leaves_it() {
	let (mut a, b) = (Box_::new("pen_stage_a"), Box_::new("pen_stage_b"));
	let (mine, theirs) = ("chunk".to_string(), "notes".to_string());
	let signed = doc_owning(&a, &b, 1, None, &theirs, &b.name);
	let na = a.open(&signed);

	na.elect_stage(true);
	// A pen is a doc receipt like any other, so re-delivering the doc in
	// force is all it takes — no restart, which is the whole property.
	na.enroll(&signed.parse().unwrap());
	assert!(na.heads.pen().is_stage());

	na.heads
		.accept(&a.head(&mine, 1))
		.expect("a stage still holds its own pens");
	match na.heads.accept(&a.head(&theirs, 1)) {
		Err(PoolError::Refused(why)) => assert!(
			why.contains("shared stage") && why.contains(&theirs),
			"the refusal has to name what happened to the writes: {why}"
		),
		other => panic!("a stage that signs a foreign head is a second author: {other:?}"),
	}
	na.heads
		.accept(&b.head(&theirs, 1))
		.expect("the owner's own head is replication, and a stage replicates");
}

/// **"We have not looked yet" reads as reachable**, and the WAN coming back
/// changes the answer with no restart.
///
/// Three postures over one fence, in the order a campsite meets them. The
/// first is the one that only shows up at boot: [`Node::down`] is empty
/// until the first sweep, and reading that as "everyone is down" would have
/// a freshly rebooted stage journal writes on behalf of an owner sitting
/// there perfectly healthy — two writers on one dataset, arriving by way of
/// a boot sequence.
#[test]
fn a_stage_stages_only_once_the_sweep_has_seen_the_owner_go_quiet() {
	let (mut a, b) = (Box_::new("reach_a"), Box_::new("reach_b"));
	let theirs = "chunk".to_string();
	let na = a.open(&doc_owning(&a, &b, 1, None, &theirs, &b.name));

	let fence = Fence::of(na.fed.clone(), theirs.clone())
		.with_stage(stage::Stage::on().with_reach(na.clone()));
	let write = SocketMessage {
		resource: "chunks/lusab_babad/value".into(),
		value: Some("packing list".into()),
		op: Some("babab_dabab".into()),
		..Default::default()
	};

	// 1. Fresh box, no sweep yet.
	assert!(na.down().is_empty(), "no sweep has run");
	assert!(
		na.reachable(&b.name),
		"un-polled has to read as reachable, or a reboot invents a partition"
	);
	assert!(
		matches!(fence.verdict_socket(&write), stage::Verdict::Fenced(_)),
		"so a stage that has just come up fences and says where the pen went"
	);

	// 2. The peer beaconed once and then went silent past the down window.
	na.peers.wlock().insert(b.name.clone(), Seen {
		beacon: Beacon::now(b.name.clone(), 1, 0),
		at: pool::now_secs().saturating_sub(PEER_DOWN_SECS + 1),
		down_logged: false,
	});
	assert!(
		na.sweep_down().is_empty(),
		"nothing came back on this sweep"
	);
	assert!(!na.reachable(&b.name));
	assert_eq!(fence.verdict_socket(&write), stage::Verdict::Staged {
		owner: b.name.clone()
	});

	// 3. The WAN comes back. Asked per call, never cached, so the very next
	// write is fenced again — no restart, which is the point of `Reach`.
	na.peers.wlock().get_mut(&b.name).unwrap().at = pool::now_secs();
	assert!(
		na.sweep_down().contains(&b.name),
		"the sweep has to report the peer that came back \u{2014} it is the stage \
		 drain's only trigger"
	);
	assert!(matches!(
		fence.verdict_socket(&write),
		stage::Verdict::Fenced(_)
	));
}

/// **A doc that takes our pen triggers exactly one demotion replay; a doc
/// that moves no pen triggers none.**
///
/// The trigger, not the tail: see [`Node::demote`] for what is and is not
/// built behind it. What is pinned here is the condition — detected on the
/// same delivery that fences the box, once per pen actually lost, and never
/// on an epoch bump or on a pen this box *gained*.
#[test]
fn a_doc_that_takes_our_pen_is_what_triggers_a_demotion_replay() {
	let (mut a, b) = (Box_::new("demote_a"), Box_::new("demote_b"));
	// Names no service answers for: this cell takes docs on the real node and
	// those would otherwise announce a pen move on the shared fanout — see
	// [`PEN_MOVES`].
	let mine = "demote_pen".to_string();
	let na = a.open(&doc_owning(&a, &b, 1, None, &mine, &a.name));

	// An epoch that only fences everybody behind it moves no pen.
	na.take_doc(&b.name, &doc_owning(&a, &b, 2, None, &mine, &a.name));
	assert!(
		na.demotions().is_empty(),
		"an epoch bump that changes no owner is not a demotion"
	);

	na.take_doc(&b.name, &doc_owning(&a, &b, 3, None, &mine, &b.name));
	let lost = na.demotions();
	assert_eq!(lost.len(), 1, "exactly one pen left this box: {lost:?}");
	assert_eq!(lost[0].dataset, mine);
	assert_eq!(lost[0].to, b.name);

	// The doc says the same thing again: still one demotion, because the pen
	// moved once. A ceremony re-delivered is not a second ceremony.
	na.take_doc(&b.name, &doc_owning(&a, &b, 4, None, &mine, &b.name));
	assert_eq!(na.demotions().len(), 1);

	// …and *gaining* a pen is the other half of the same diff. It drops
	// sessions; it replays nothing, because nothing was owed to anybody.
	let theirs = "demote_pen_two".to_string();
	na.take_doc(&b.name, &doc_owning(&a, &b, 5, None, &theirs, &a.name));
	assert_eq!(
		na.demotions().len(),
		1,
		"a pen arriving owes nobody a replay"
	);
}

/// **A head that carries news is a head like any other on the wire.**
///
/// D3 put an applied set inside the most correctness-critical bytes in the
/// system, so this pins the boring half: the owner's head still decodes off
/// a 4 KiB control plane, still verifies, and still moves the high-water
/// and nothing else. What the news *does* to a journal is
/// [`crate::union::heard`]'s, and is asserted where the journal is.
#[test]
fn a_head_carrying_news_rides_the_wire_like_any_other() {
	plane();
	let (mut a, b) = (Box_::new("news_a"), Box_::new("news_b"));
	let dataset = "chunk".to_string();
	let na = a.open(&doc_owning(&a, &b, 1, None, &dataset, &b.name));

	let applied: Applied = [("nina".to_owned(), "babab_dabab".to_owned())]
		.into_iter()
		.collect();
	let head = b.head_saying(&dataset, 3, applied);
	inbound(&na, &b.name, &Wire::Head(head).encode().unwrap());
	assert_eq!(
		na.heads.high_water(&dataset).unwrap().seq,
		3,
		"the news is extra; the head is still what it always was"
	);
}

/// **A peer leaving the down set is what drains a stage** — and a box that
/// cannot read canon forecasts a visible copy rather than inventing one.
///
/// This is the *degradation* half of step 4, kept because it is the half
/// that must never rot. Since [`crate::canon`] the drain plans against the
/// newest head the dataset's owner signed; this box has no record on
/// its plane and no pool of its own, so canon comes back empty and the plan
/// is exactly what it was before there was one: a held write whose base is
/// *something* lands as a conflict copy. That is the safe direction, and the
/// unsafe direction (invent a version, forecast a fast-forward, overwrite
/// what the owner wrote while we were away) is the one this whole chapter
/// exists to refuse. What canon does when it *can* be read is asserted where
/// there are real heads to read it off — `crate::canon::tests`.
#[test]
fn a_peer_coming_back_drains_the_stage_and_an_unread_canon_makes_a_copy() {
	plane();
	let (mut a, b) = (Box_::new("drain_a"), Box_::new("drain_b"));
	let na = a.open(&doc_of(&a, &b, 1, None));

	let mut journal = Journal::open(a.dir.join("stage")).unwrap();
	journal
		.accept_write(
			"nina",
			"babab_dabab",
			"chunks/lusab_babad/value",
			"# Packing list",
			Some("1234"),
			None,
			None,
			None,
		)
		.unwrap();
	assert_eq!(journal.carried_count(), 1);
	Plane::current()
		.unwrap()
		.register_stage("chunk", Arc::new(std::sync::Mutex::new(journal)));

	let done = na.drain_stages(&b.name);
	assert_eq!(
		(done.fast_forwards, done.conflict_copies),
		(0, 1),
		"with no doc and no pool there is nothing to read canon off, so the only \
		 honest forecast is a visible copy"
	);
	assert!(
		done.duplicates == 0,
		"and nothing may be acked out of the queue on a canon that said nothing"
	);
}

// ── the plane's shape ──────────────────────────────────────────────────

#[test]
fn a_doc_address_parses_the_way_a_client_reads_one() {
	assert_eq!(
		address("https://south.example").unwrap(),
		(true, "south.example".into(), 443)
	);
	assert_eq!(
		address("http://127.0.0.1:4000/").unwrap(),
		(false, "127.0.0.1".into(), 4000)
	);
	// A scheme-less address is ambiguous about TLS, and guessing wrong is
	// either a failed dial or a plaintext one.
	assert!(address("south.example:4000").is_err());
}

// ── floor A: the matrix ──────────────────────────────────────────────────────
//
// docs/matrix.md's first floor — topology × roots × weather × operations —
// lives in `tests/matrix.rs`, a module of its own so the one entry point
// can name it: `test matrix` runs `fed::tests::matrix::` and nothing else,
// and `--soak` reaches floor C's lottery at the bottom of that file.
mod matrix;

// Floor A's blind cells — authored from the contract only (AGENTS.md's
// blind rule): docs + promises.toml + this file's helper signatures, with
// every implementation body fenced off from the author. Failures here are
// findings, not mistakes.
mod blind;

// The conn driver (build-order step 4): the real `client::conn` core
// against real chunk doors on loopback TCP — real upgrade, real brotli,
// real token auth, no test seam. Its cells are floor A's `roaming_journal`
// and `watcher_lag`'s socket half; `test matrix` runs this module beside
// `matrix::`.
mod conn_driver;

// The blind cells: the offline/honesty/revocation promises, authored
// against the docs alone (AGENTS.md's blind rule) and run over the same
// real client-core-to-chunk-door wire `conn_driver` builds. A red cell
// there is a finding, not a bug in the cell.
mod conn_blind;

// FED-6: the transport's own deadlines — a frame the peer never takes, a
// fresh dial beside a link that went quiet, and what a dialed socket wears
// so the kernel finds a black hole in seconds.
mod transport;
// Who said that: a checkout's confirmation comes from the owner it named, and
// a beacon is filed under the name the handshake proved (FED-3, FED-5).
mod identity;
// W4: cards ride beacons, peers cache them under the full 32-byte key, and a
// dead seed yields to the card's own address — the `/f/` directory's carrier
// in `directory.rs` (docs/family_directory.md).
mod reach;
