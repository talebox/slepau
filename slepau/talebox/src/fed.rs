//! **The wire, as a transport.** One authenticated connection per peer
//! pair, carrying [`Wire`]'s four messages and nothing else.
//!
//! [`common::wire`] is the message layer: the types, the handshake
//! arithmetic and every pure decision, all testable without a socket. This
//! module is the socket — the axum endpoint, the dial-out task, the
//! reconnect loop and the dispatch — and it lives in the `talebox` bin
//! because a solo dev service has no peers and must not grow a websocket
//! client to learn that.
//!
//! ```text
//!   north (talebox bin)                    south (talebox bin)
//!  ┌────────────────────┐   /fed/stream   ┌────────────────────┐
//!  │ WireHandle ── task ├═════════════════┤ task ── WireHandle │
//!  │  fed ─ heads ─ pool│  doc / beacon   │pool ─ heads ─ fed  │
//!  └────────────────────┘  head / ping    └────────────────────┘
//! ```
//!
//! ## This is a control plane
//!
//! [`common::wire::WIRE_MAX_BYTES`] is 4 KiB and [`Wire::encode`] refuses
//! anything larger, on the way out *and* on the way in. Blobs never ride
//! here: a holder pulls them over HTTP, by address, and verifies every byte
//! on arrival, so terabytes never flow through a middleman and the one
//! connection carrying every node's liveness never stalls behind a photo.
//! A message that wants to grow past a doc, a head, a beacon or a ping is a
//! message in the wrong plane — [`fit`] is the one place that bends, and it
//! drops head entries rather than the ceiling.
//!
//! ## Who dials whom
//!
//! Exactly one connection per *pair*, or two nodes spend their uptime
//! trading duplicate beacons and a ping arrives twice. Three rules, in
//! order, all of them in [`should_dial`] so they are a test and not a
//! comment:
//!
//! 1. A peer with **no `addrs`** in the doc cannot be dialed — a household
//!    behind NAT — so it dials us and we only ever accept.
//! 2. A node with **no `addrs` of its own** cannot be dialed either, so it
//!    dials everyone it can.
//! 3. Otherwise the **lexicographically lower node name dials**. Node names
//!    are one quint and the doc refuses duplicates, so this is a total
//!    order every node computes identically from the same file — no
//!    coordination, no coin flip, no race.
//!
//! [`Links`] is the belt to that pair of braces: a second connection for a
//! peer that already has one is closed at the end of the handshake, whoever
//! opened it. Rule 3 makes that rare; the registry makes it harmless.
//!
//! ## Reconnect, and what "re-sync" means
//!
//! A dropped wire is re-dialed on [`Backoff`] (jittered, so a household's
//! uplink coming back doesn't become a dial storm). On connect each side
//! sends its beacon immediately, and a beacon carries every dataset's
//! high-water. [`datasets_behind`] turns the pair of maps into "here are
//! the heads you're missing", and only those heads are sent. **Never a
//! replay**: a replay costs the whole history to learn that nothing
//! changed, and it is the reason a head carries a sequence at all.
//!
//! ## Two things are terminal
//!
//! A **ping** is applied to one carried service's fanout and never
//! re-forwarded ([`common::node::Plane::deliver_ping`], hop count 1). A
//! **doc** is accepted, persisted and fenced on, and also never
//! re-forwarded: propagation is [`fence_by_delivery`] — a peer that beacons
//! an older epoch is handed the newer doc on sight. Both rules exist for
//! the same reason. Fanout with no hop limit is how two nodes trade one
//! message until one of them falls over, and a converging comparison needs
//! no fanout at all.
//!
//! ## Observability ships with the first replica, not last
//!
//! Operating a replica blind is how families lose data silently. So every
//! sync, every epoch observed, every fence, every peer that went quiet and
//! every beacon heard is a `fed/*` vreji record ([`vreji::fed`]) as it
//! happens — not a log line somebody might have kept. `talebox status` and
//! the safety screen read those rows and nothing else, which is why a
//! record written late is a column that lies.
//!
//! ## How the ping crosses
//!
//! There is exactly **one** fanout channel per carried service, and it is
//! the one the service already built. [`common::node::Plane`] is where the
//! two planes meet: `serve.rs` installs it before the first service is
//! built, each service registers its own `ResourceSender` through
//! `Slepau::with_resource`, and from then on
//!
//! - a local broadcast reaches [`WireHandle::broadcast_ping_from`] once,
//!   tagged with the service it came from, and
//! - an inbound [`common::wire::Ping`] is handed to
//!   [`common::node::Plane::deliver_ping`], which puts it on *that*
//!   service's channel and nowhere else — [`Delivered::Unknown`] for a
//!   slepau this box doesn't carry, because guessing would wake the wrong
//!   app's clients and leave the right one's asking nothing.
//!
//! Both directions go through **one** [`WireHandle`] — the one in
//! [`Node::wire`], which `serve.rs` hands to the plane — and that is what
//! arms the echo suppression: delivery remembers the local id it minted and
//! the plane's fanout forgets it again when that broadcast comes back
//! around. [`Node::at`] takes the handle as an argument rather than making
//! one, so "the same handle" is a thing the type system asks about instead
//! of a sentence in a comment. There is no fanout channel of this module's
//! own; a second one would be the thing everybody wired against.
//!
//! `a_ping_never_travels_two_hops_over_the_wire` pins the whole seam over a
//! real socket, and its second assertion has teeth only because its third
//! one exists: a locally-born broadcast on the same channel still leaves.
//!
//! ## What is still missing, named rather than papered over
//!
//! Two writers [`vreji::fed`] doesn't have:
//!
//! - a **refused peer** — an unenrolled key knocking is recorded through
//!   [`vreji::fed::log_epoch`], which is the closest honest fit and reads
//!   as "saw this name claim this epoch, didn't take it";
//! - a **remote scrub** — a neighbour's [`common::wire::ScrubSummary`]
//!   reaches [`Node::heard`], where corruption is `warn!`ed and nothing
//!   else. [`vreji::fed::log_heal`]'s columns are a local pass's.

use std::{
	collections::{BTreeMap, BTreeSet},
	net::SocketAddr,
	path::{Path, PathBuf},
	sync::{
		atomic::{AtomicBool, Ordering},
		Arc, RwLock,
	},
	time::Duration,
};

use axum::{
	extract::{
		ws::{Message, WebSocket, WebSocketUpgrade},
		ConnectInfo,
	},
	routing::get,
	Router,
};
use client::demote::{Canon, Replayed};
use common::{
	federation::{Doc, Fed, SignedDoc},
	node::Delivered,
	socket::{ResourceMessage, PEN_MOVED},
	stage::{self, StageJournal},
	wire::{
		datasets_behind, fence_by_delivery, verify_proof, Backoff, Beacon, Hello, Peer,
		Proof, Wire, WireHandle, WireKey, WIRE_QUEUE,
	},
};
use futures_util::{SinkExt, StreamExt};
use log::{debug, error, info, warn};
use pool::{
	head::{Heads, SignedHead},
	release::Gate,
	PoolError, PoolResult,
};
use tokio::{
	net::TcpStream,
	sync::{broadcast, mpsc, watch},
	task::JoinHandle,
	time,
};
use tokio_rustls::{
	rustls::{pki_types::ServerName, ClientConfig, RootCertStore},
	TlsConnector,
};
use tokio_tungstenite::{
	client_async,
	tungstenite::{handshake::client::generate_key, http::Request, Message as Frame},
	WebSocketStream,
};
use vreji::fed::PEER_DOWN_SECS;

/// The beacon cadence — the same twenty seconds the socket layer already
/// pings on, so a proxy that would drop an idle connection sees traffic on
/// both planes at the same rate and there is one number to reason about.
pub const BEACON_SECS: u64 = 20;

/// How long a handshake may take before the connection is dropped.
///
/// Four small frames over an already-open socket. A peer that can't manage
/// them in ten seconds is a peer whose connection we should be re-dialing,
/// not holding open — a half-finished handshake occupies the one slot the
/// registry allows that pair.
const HANDSHAKE_SECS: u64 = 10;

/// TCP connect / websocket upgrade timeout, dialing out.
const CONNECT_SECS: u64 = 15;

/// How often the supervisor re-reads the doc for peers to dial.
///
/// A doc arrives by wire or by `talebox doc sign` in another process, and
/// either way a node that only noticed at restart would be a node whose
/// federation membership needs a reboot.
const SCAN_SECS: u64 = BEACON_SECS;

// ── the node's wire state ──────────────────────────────────────────────

/// What one peer has told us about itself, and when.
#[derive(Clone, Debug)]
pub struct Seen {
	pub beacon: Beacon,
	/// **Our** clock, never the peer's. A box with a fast clock must not be
	/// able to declare itself alive.
	pub at: u64,
	/// Whether we have already written the `fed_peer_down` record for this
	/// silence. Latched so a peer that is off for a week is one record and
	/// not thirty thousand.
	down_logged: bool,
}

/// The live connections, one per peer name.
///
/// A `BTreeSet` and not a map of handles on purpose: this answers exactly
/// one question — "is this pair already wired?" — and a registry that also
/// owned the sockets would be a second place a connection could be closed
/// from.
#[derive(Default)]
struct Links(RwLock<BTreeSet<String>>);

impl Links {
	/// Claims the slot for `peer`, or `false` if somebody already has it.
	fn claim(&self, peer: &str) -> bool { self.0.write().unwrap().insert(peer.to_owned()) }
	fn release(&self, peer: &str) { self.0.write().unwrap().remove(peer); }
	fn holds(&self, peer: &str) -> bool { self.0.read().unwrap().contains(peer) }
}

/// Everything the node-level wire task shares: the doc, this box's key, the
/// heads it accepts into, and the two fanout channels.
pub struct Node {
	/// The placement doc in force, and the fence beside it. An `Arc` because
	/// [`common::node::Plane`] holds it too: the front door's routing, every
	/// service's [`common::fenced::Fence`] and this wire must all read the
	/// same doc, or a flip is in force in one place and not another.
	pub fed: Arc<Fed>,
	/// The pool this box's heads and its demotion journals live under.
	pool_root: PathBuf,
	/// This box's wire identity — the same Ed25519 secret that signs its
	/// heads, under a different domain string so a handshake signature can
	/// never be spent as a durability record.
	key: WireKey,
	/// Head acceptance for peers' heads. Rooted at the pool's own directory,
	/// and [`Node::enroll`] widens the pool's trusted set in the same breath,
	/// so the two can never disagree about whose heads count.
	heads: Heads,
	/// The wire, as a service sees it. **One handle for the whole node**:
	/// [`WireHandle::deliver_ping`] and
	/// [`WireHandle::broadcast_ping_from`] have to be the same one or the
	/// echo suppression never fires — which is why `serve.rs` hands *this*
	/// handle to [`common::node::Plane`] rather than letting anything build
	/// a second.
	pub wire: WireHandle,
	peers: RwLock<BTreeMap<String, Seen>>,
	links: Links,
	/// Peers silent past [`PEER_DOWN_SECS`], as an `Arc` the front door can
	/// clone per request instead of rebuilding under a lock.
	down: RwLock<Arc<BTreeSet<String>>>,
	/// Whether a human elected shared-stage mode on this box
	/// ([`common::stage::STAGE_VAR`]), read once at boot.
	///
	/// An `AtomicBool` and not a `bool` only so a test can elect one without
	/// setting a process-wide environment variable underneath its neighbours.
	stage_mode: AtomicBool,
	/// Every pen this box has lost since boot, and what replaying its tail
	/// did. Kept so `talebox status` and a test can both ask the same
	/// question: did a doc that took our pen actually trigger a replay?
	demotions: RwLock<Vec<Demotion>>,
	shutdown: watch::Receiver<()>,
	started: u64,
}

impl Node {
	/// Opens the wire's state beside a pool.
	///
	/// A box with no doc is not an error and not a refusal: it is a
	/// federation of zero, it has no peers to dial, and everything below
	/// quietly does nothing — which is byte-for-byte chapter 2's behaviour.
	/// `wire` is passed in rather than built here because the very same
	/// handle goes to [`common::node::Plane`] (`serve.rs`), and "the same
	/// handle" is load-bearing: delivery remembers the local id it minted and
	/// the plane's fanout forgets it again. Two handles and two nodes trade
	/// one ping until one of them falls over. Taking it as an argument is how
	/// that stays impossible to get wrong rather than a comment.
	pub fn at(
		pool_root: &Path,
		root_pub: &Path,
		node_key: &Path,
		wire: WireHandle,
		shutdown: watch::Receiver<()>,
	) -> PoolResult<Arc<Self>> {
		let key = WireKey::load(node_key)?;
		let fed =
			Arc::new(Fed::open(pool_root, Fed::root_public(root_pub)?)?.as_node(key.public()));
		let heads = Heads::new(pool_root, key.public())?;
		let node = Arc::new(Self {
			fed,
			pool_root: pool_root.to_path_buf(),
			key,
			heads,
			wire,
			peers: Default::default(),
			links: Default::default(),
			down: RwLock::new(Default::default()),
			stage_mode: AtomicBool::new(stage::on_in_env()),
			demotions: Default::default(),
			shutdown,
			started: pool::now_secs(),
		});
		// The doc in force at boot is a doc delivery like any other: it enrolls
		// the peers' keys *and* sets this box's pen. Going through `enroll`
		// rather than calling `Heads::enroll` directly is what keeps "the pen
		// comes from the doc" true on the one delivery nothing sent us.
		if let Some(doc) = node.fed.doc() {
			node.enroll(&doc);
		}
		Ok(node)
	}

	/// This box's name in the doc in force — one quint, and the prefix of
	/// every id it mints.
	pub fn me(&self) -> Option<String> { self.fed.me() }

	pub fn doc(&self) -> Option<Arc<Doc>> { self.fed.doc() }

	/// Peers that have missed [`PEER_DOWN_SECS`] of beacons. The front door
	/// reads this to decide whether a foreign id is worth a 307 or whether
	/// it should serve what this box holds instead.
	pub fn down(&self) -> Arc<BTreeSet<String>> { self.down.read().unwrap().clone() }

	/// Trusts the doc's enrolled keys for head verification, and sets the pen
	/// this box signs under. Idempotent, so re-applying it on every doc
	/// delivery costs nothing.
	fn enroll(&self, doc: &Doc) {
		self.heads.enroll(doc.enrolled());
		// …and the pool's own `Heads`, which the services read through. One
		// enrolled set with two owners is one of them refusing a head the
		// other just accepted.
		if let Some(pool) = common::init::pool() {
			pool.enroll(doc.enrolled());
		}
		self.set_pen(doc);
	}

	/// **The stage's load-bearing refusal, wired to the doc.**
	///
	/// A shared stage may sign heads for the datasets it *owns* and for
	/// nothing else ([`pool::head::Pen`]) — a head is the durable record of a
	/// dataset's state, and a second signer of one is the split brain this
	/// whole design exists to prevent. What this box owns is a doc question,
	/// so the answer is refreshed on every doc delivery, exactly as the
	/// enrolled set is, and a pen coming back needs no restart.
	///
	/// **Only when a human elected shared-stage mode.** An ordinary box is
	/// [`pool::head::Pen::Held`] and publishes heads for whatever it holds,
	/// byte for byte chapter 2 — including for a dataset it does not own,
	/// which is what a holder replicating its own snapshot of somebody else's
	/// notes has always done. Setting a `Stage` pen unconditionally would
	/// make every non-owner box unable to seal, which is not a fence, it is
	/// an outage.
	fn set_pen(&self, doc: &Doc) {
		if !self.stage_mode.load(Ordering::Relaxed) {
			return;
		}
		let Some(me) = self.fed.me() else {
			// A stage that isn't in the doc is fenced by nothing and owns
			// everything by default, so `Held` is the honest pen. See
			// `common::fenced`: a federation of zero refuses nothing.
			return;
		};
		let local = self.heads.datasets().unwrap_or_default();
		let owns = pens_held(doc, &me, &local);
		self.heads.stage(owns.clone());
		// …and the pool's own `Heads`, which the services seal through — one pen
		// with two holders is one of them signing a head the other refused.
		// Only when it is the *same* pool: `owns` was computed from this
		// directory's datasets, and a pen is a fact about one pool's history.
		// In the one binary they are the same directory by construction
		// ([`open`] passes `pool.root()`), so this guard costs nothing and
		// refuses the one thing that would be wrong.
		if let Some(pool) = common::init::pool() {
			if pool.root() == self.pool_root {
				pool.heads().stage(owns);
			}
		}
	}

	/// Elects shared-stage mode on this node.
	///
	/// A test hook, because the real switch is a process-wide environment
	/// variable and `cargo test` runs this binary's tests at once: setting
	/// [`common::stage::STAGE_VAR`] in one of them would make every
	/// neighbouring node a stage mid-assertion.
	#[cfg(test)]
	fn elect_stage(&self, on: bool) { self.stage_mode.store(on, Ordering::Relaxed); }

	/// This node's high-waters, dataset → sequence. What a peer compares
	/// against instead of asking for a replay.
	fn high_waters(&self) -> BTreeMap<String, u64> {
		let heads = &self.heads;
		heads
			.datasets()
			.unwrap_or_default()
			.into_iter()
			.filter_map(|d| heads.high_water(&d).ok().map(|h| (d, h.seq)))
			.filter(|(_, seq)| *seq > 0)
			.collect()
	}

	/// This node, as of now.
	pub fn beacon(&self) -> Beacon {
		let name = self
			.me()
			.unwrap_or_else(|| Doc::node_name(&self.key.public()));
		let mut beacon = Beacon::now(name, self.fed.seen_epoch(), self.started);
		beacon.heads = self.high_waters();
		fit(beacon)
	}

	/// Records a peer's beacon and returns what to answer it with.
	fn heard(&self, beacon: &Beacon) -> Vec<Wire> {
		vreji::fed::log_beacon(beacon);
		let name = beacon.node.clone();
		{
			let mut peers = self.peers.write().unwrap();
			peers.insert(name.clone(), Seen {
				beacon: beacon.clone(),
				at: pool::now_secs(),
				down_logged: false,
			});
		}

		// A neighbour finding corruption is our problem too: its copy of a
		// blob we share is one of the K this pool is counting. Loud rather
		// than a column, because `vreji::fed` has no writer for a *remote*
		// scrub and inventing a key here would be a schema nobody documented.
		if beacon.scrub.corrupt > 0 {
			warn!(
				"[fed] {} found {} corrupt blob(s) of {} checked. Its copies of \
				 whatever those are do not count toward K.",
				beacon.node, beacon.scrub.corrupt, beacon.scrub.checked
			);
		}

		let mut out = vec![];
		// Fencing by delivery: a peer behind us is handed the doc on sight.
		// This *is* doc propagation — no gossip round, no anti-entropy pass.
		let ours = self.fed.signed().ok().flatten();
		if let Some(message) = fence_by_delivery(beacon.epoch, ours.as_ref()) {
			// Seen, and not taken: the row that makes a peer stuck on an old
			// doc visible before somebody notices its writes are refused.
			vreji::fed::log_epoch(&name, beacon.epoch, self.fed.seen_epoch(), false);
			info!(
				"[fed] {name} is on doc epoch {} and we hold {} \u{2014} sending it.",
				beacon.epoch,
				self.fed.seen_epoch()
			);
			out.push(message);
		}

		// …and the heads it is missing, by high-water comparison. `mine` and
		// `theirs` are swapped on purpose: `datasets_behind` answers "what is
		// the second argument ahead on", so this asks it about us.
		let mine = Beacon {
			heads: self.high_waters(),
			..Default::default()
		};
		for dataset in datasets_behind(&beacon.heads, &mine) {
			match self.heads.latest(&dataset) {
				Ok(Some(head)) => out.push(Wire::Head(head)),
				Ok(None) => {},
				Err(err) => warn!("[fed] Can't read {dataset}'s head for {name}: {err}"),
			}
		}
		out
	}

	/// A doc off the wire: verify, fence, persist, adopt, re-enroll, and drop
	/// the sessions whose owner just changed underneath them.
	///
	/// Deliberately returns nothing to forward. See the module docs — a doc
	/// converges by [`fence_by_delivery`] on the next beacon, and forwarding
	/// one would put two nodes in a loop trading an epoch they both already
	/// hold. `true` means it was accepted, which is what [`inbound`] answers
	/// with a beacon: **"sent" is not "took it"**, and the sender's whole
	/// checkout ceremony hangs on being told which of the two happened.
	fn take_doc(&self, from: &str, signed: &SignedDoc) -> bool {
		let previous = self.fed.seen_epoch();
		// The doc in force *before* the swap. `Fed::accept` replaces it, and
		// the only thing that can say whether a pen moved is the pair.
		let was = self.fed.doc();
		match self.fed.accept(signed) {
			Ok(doc) => {
				vreji::fed::log_epoch(from, doc.doc_epoch, previous, true);
				self.enroll(&doc);
				info!(
					"[fed] {from} delivered placement doc epoch {} (we held {previous}); \
					 {} node(s) enrolled.",
					doc.doc_epoch,
					doc.nodes.len()
				);
				self.close_moved_sessions(was.as_deref(), &doc);
				// …and, for a pen this box *lost*, walkthrough 4: it is a client of
				// the new owner now, and whatever it accepted past that owner's
				// last head replays rather than being discarded.
				self.demote(was.as_deref(), &doc);
				true
			},
			Err(err) => {
				let epoch = signed.epoch().unwrap_or(0);
				vreji::fed::log_epoch(from, epoch, previous, false);
				warn!("[fed] Refused {from}'s placement doc (epoch {epoch}): {err}");
				false
			},
		}
	}

	/// **The other half of a flip.** Drops the client sessions the moved
	/// dataset's service is holding, so apps reconnect and land on the node
	/// that now holds the pen.
	///
	/// Narrow on purpose, in three ways, because an epoch bump that felt like
	/// an outage would be a reason not to sign one:
	///
	/// - only datasets whose owner actually changed ([`pens_moved`]);
	/// - only the ones this box was or is the owner of — a flip between two
	///   other households changes nothing about who our clients should be
	///   talking to;
	/// - only the fanout of the service that dataset belongs to, so a pen
	///   moving off `<node>/media` leaves every chunk socket alone.
	fn close_moved_sessions(&self, was: Option<&Doc>, now: &Doc) {
		let (Some(was), Some(me)) = (was, self.fed.me()) else {
			// A box taking its first doc has nothing to compare against, and
			// closing every session on the strength of a comparison that never
			// happened is an outage dressed up as a ceremony.
			return;
		};
		let Some(plane) = common::node::Plane::current() else {
			return;
		};
		let local = self.heads.datasets().unwrap_or_default();
		for dataset in pens_moved(was, now, &me, &local) {
			let Some(service) = service_of(&dataset) else {
				continue;
			};
			let Some(tx) = plane.resource(service) else {
				// This box doesn't carry that slepau, so it is holding none of
				// its sockets. Normal, and nothing to do.
				continue;
			};
			info!(
				"[fed] '{dataset}' now belongs to {}; dropping {service}'s sessions so \
				 apps reconnect there.",
				now.owner_of(&dataset).unwrap_or("nobody in particular")
			);
			tx.send(ResourceMessage {
				close_all: true,
				..ResourceMessage::from(format!("{PEN_MOVED}/{dataset}").as_str())
			})
			.ok();
		}
	}

	/// A head off the wire. The same [`Heads::accept`] a local seal calls,
	/// so the high-water refusals are identical by construction rather than
	/// by a second implementation that agrees for now.
	fn take_head(&self, from: &str, signed: &SignedHead) {
		let dataset = signed.head.dataset.clone();
		let seq = signed.head.seq;
		match self.heads.accept(signed) {
			Ok(()) => debug!("[fed] {from}: {dataset} at {seq}"),
			// Not an error: a peer re-announcing a head we already hold is
			// what a reconnect looks like, and the high-water is what makes
			// it free.
			Err(PoolError::StaleSeq { have, got }) => {
				debug!("[fed] {from}: {dataset} at {got}, we hold {have} \u{2014} kept ours")
			},
			Err(err) => warn!("[fed] Refused {from}'s head for {dataset}: {err}"),
		}
	}

	/// Writes down every peer that has gone quiet, once each — and publishes
	/// the other half of the same count.
	///
	/// Returns the peers that were in the down set on the previous sweep and
	/// are not in this one: **a WAN coming back**, which is the event a
	/// shared stage's drain waits on. Returned rather than acted on here so
	/// the sweep stays a sweep and the drain stays in the beacon loop beside
	/// every other periodic duty.
	fn sweep_down(&self) -> BTreeSet<String> {
		let now = pool::now_secs();
		let mut down = BTreeSet::new();
		let mut live = BTreeSet::new();
		let mut peers = self.peers.write().unwrap();
		for (name, seen) in peers.iter_mut() {
			let silent = now.saturating_sub(seen.at);
			if silent < PEER_DOWN_SECS {
				live.insert(name.clone());
				continue;
			}
			down.insert(name.clone());
			if seen.down_logged {
				continue;
			}
			seen.down_logged = true;
			vreji::fed::log_peer_down(
				name,
				seen.at,
				silent,
				seen.beacon.epoch,
				&seen.beacon.build,
			);
			warn!("[fed] {name} has been silent for {silent}s.");
		}
		let returned: BTreeSet<String> = {
			let mut slot = self.down.write().unwrap();
			let back = slot.difference(&down).cloned().collect();
			*slot = Arc::new(down);
			back
		};
		// **A positive set, not the complement of the down one.** A peer this
		// node has never heard from is in neither, and auth's flip ceremony has
		// to be able to tell "quiet" from "never said anything" — both are a
		// refusal, and answering them with "not down" would be a yes.
		if let Some(plane) = common::node::Plane::current() {
			plane.set_live_peers(live);
		}
		returned
	}

	/// Every peer's last beacon — what [`Node::wave`] counts and what
	/// `talebox status` reads.
	pub fn beacons(&self) -> BTreeMap<String, Beacon> {
		self
			.peers
			.read()
			.unwrap()
			.iter()
			.map(|(name, seen)| (name.clone(), seen.beacon.clone()))
			.collect()
	}
}

// ── reachability, as the stage asks it ─────────────────────────────

impl stage::Reach for Node {
	/// **Is the owner of this dataset up?** — asked once per write by
	/// [`common::stage::decide`], through the [`common::node::Plane`]
	/// `serve.rs` hands this node to.
	///
	/// [`Node::down`] is a **positive set**: a peer goes into it only after
	/// [`Node::sweep_down`] has watched it miss [`PEER_DOWN_SECS`] of
	/// beacons. Everything else — a peer beaconing normally, a peer this box
	/// has never heard a word from, and *every peer at all* for the first
	/// sweep interval after boot, when the set is still the empty one
	/// [`Node::at`] built — reads as reachable.
	///
	/// That asymmetry is the point, and it is why this is not the complement
	/// of the live set. "We have not looked yet" must mean **reachable**, so
	/// a box that has just come up fences writes for a foreign owner and
	/// tells the client where the pen went. The other reading — un-polled as
	/// down — would have a freshly rebooted stage silently journaling writes
	/// on behalf of an owner that is sitting there perfectly healthy, which
	/// is two writers on one dataset arriving by way of a boot sequence. A
	/// campsite that really has no WAN gets its stage one sweep later, and
	/// twenty seconds of fencing at a campsite is a retry, not a loss.
	///
	/// Never cached, on either side: `down` is re-read per call because the
	/// WAN coming back is exactly the event that has to change the answer
	/// without a restart.
	fn reachable(&self, node: &str) -> bool { !self.down().contains(node) }
}

// ── which pens moved ───────────────────────────────────────────────

/// **The ownership diff between two docs, as `me` experiences it.**
///
/// Pure, because "whose sessions do we drop" is a decision that must be a
/// test rather than something discovered the first time an epoch bump felt
/// like an outage. Two rules and nothing else:
///
/// 1. the owner [`Doc::owner_of`] answers actually changed — an epoch that
///    only added a node, or moved a pin, moves nothing here;
/// 2. and `me` is on one side of that change. A pen moving between two other
///    nodes is real, and it is none of this box's sockets' business.
///
/// Both directions count. Losing the pen is obvious; *gaining* it matters
/// just as much, because the sessions this box was already holding were
/// opened against a node that could only serve reads, and they should come
/// back and find out otherwise.
///
/// `local` widens the candidate set past the doc's exception table: the
/// prefix rule can hand a pen over without any `[datasets.*]` line at all
/// (a node joining under a name that was nobody's), and a dataset this box
/// actually holds heads for is one it may be serving right now.
pub fn pens_moved(was: &Doc, now: &Doc, me: &str, local: &[String]) -> BTreeSet<String> {
	let candidates: BTreeSet<&String> = was
		.datasets
		.keys()
		.chain(now.datasets.keys())
		.chain(local.iter())
		.collect();
	candidates
		.into_iter()
		.filter(|dataset| {
			let (before, after) = (was.owner_of(dataset), now.owner_of(dataset));
			before != after && (before == Some(me) || after == Some(me))
		})
		.cloned()
		.collect()
}

/// **Which pens this box holds, as one doc says.** The allow-list a shared
/// stage signs heads under ([`pool::head::Pen::Stage`]).
///
/// The predicate is [`Doc::writable_by`] — *the same one*
/// [`common::fenced::check`] refuses writes by, deliberately and not
/// coincidentally. A stage that would not sign a head for a dataset it is
/// happily taking writes on is a box whose two answers disagree, and the
/// one they disagreed about would be the note nobody could seal. In
/// particular an **unowned** dataset is writable everywhere and therefore
/// signable here: the default config names datasets `chunk`, not
/// `<node>/chunk`, and nobody owns those by the prefix rule.
///
/// The candidate set is [`pens_moved`]'s, widened by
/// [`common::conf::SERVICES`] under both spellings. That last part matters
/// for one case: this box's own dataset may have no `[datasets.*]` line and
/// no head on disk yet, and an allow-list built from those two alone would
/// refuse a stage its **first** seal of its **own** notes — failing closed
/// on the one case it was never meant to catch.
///
/// An allow-list all the same: a dataset nobody thought about is refused
/// rather than waved through, which on a stage costs a seal that waits for
/// the owner and never a second author of one dataset's history.
pub fn pens_held(doc: &Doc, me: &str, local: &[String]) -> BTreeSet<String> {
	let ours: Vec<String> = common::conf::SERVICES
		.iter()
		.flat_map(|service| [service.to_string(), format!("{me}/{service}")])
		.collect();
	doc
		.datasets
		.keys()
		.chain(local.iter())
		.chain(ours.iter())
		.filter(|dataset| doc.writable_by(dataset, me))
		.cloned()
		.collect()
}

// ── coming home: the two drains ─────────────────────────────────

/// Where an ex-owner's divergent tail waits for the node that took its pen:
/// `<pool>/demote/<new owner>/`, one [`common::stage::StageJournal`] per
/// owner, one file per user inside it.
///
/// The same on-disk shape a stage uses, because a returning corpse and a
/// returning stage are the same problem seen twice — `client::demote` says
/// so, and one format is one set of bugs.
pub const DEMOTE_DIR: &str = "demote";

/// **Canon, unread.** What both drains plan against until a node can read
/// the new owner's current versions over HTTP.
///
/// This is deliberately an *honest gap*, not a stand-in. A real
/// [`Canon`] answers "what version does the owner hold for this resource"
/// per resource, which needs a node-key-authenticated read against the
/// owner — the auth scheme [`crate::blob`] already carries, over an
/// endpoint nothing exposes yet. The wire is four messages and must stay
/// four, so canon comes over HTTP or it does not come at all, and today it
/// does not.
///
/// So this says **"I do not know"** to every question, and
/// [`client::demote::plan`] does the safe thing with that answer: a run
/// that forked from a known base lands as a visible conflict copy rather
/// than a fast-forward, because a copy loses nothing and a wrong
/// fast-forward silently overwrites whatever the new owner wrote while we
/// were away. The one case it still forecasts as a fast-forward is a run
/// whose head op carries **no base at all** — a create — and that is not a
/// guess either: a create claims to overwrite nothing, and the owner
/// refuses or conflicts it by op-id and by id-taken, exactly as it does for
/// a phone. The planner forecasts; the owner decides.
///
/// **Nothing here guesses a version.** The day the read exists, this type
/// is replaced by a `CanonView` built from it and no call site moves.
pub struct Unread;

impl Canon for Unread {
	fn version(&self, _resource: &str) -> Option<&str> { None }
}

/// One pen this box lost, and what replaying its tail did about it.
#[derive(Clone, Debug)]
pub struct Demotion {
	pub dataset: String,
	/// The node that holds the pen now.
	pub to: String,
	/// Empty when there was no tail on disk to replay — see [`Node::demote`]
	/// for why that is the ordinary case today.
	pub replayed: Replayed,
}

impl std::fmt::Display for Demotion {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(
			f,
			"'{}' belongs to {} now; this node is a client of it. Replay: {} \
			 fast-forward(s), {} conflict copy(ies), {} already there.",
			self.dataset,
			self.to,
			self.replayed.fast_forwards,
			self.replayed.conflict_copies,
			self.replayed.duplicates
		)
	}
}

impl Node {
	/// Every pen this box has lost since boot, oldest first.
	pub fn demotions(&self) -> Vec<Demotion> { self.demotions.read().unwrap().clone() }

	/// **Failure walkthrough 4's trigger.** A doc just took a pen this box
	/// held; replay whatever tail it owes the node that took it.
	///
	/// Only the datasets [`pens_moved`] names *and* that `was` said were
	/// ours: gaining a pen is the other half of the same diff and wants no
	/// replay, and a flip between two other households is none of our
	/// business. The diff is reused rather than re-derived — two answers to
	/// "did the pen move" is one of them being wrong on the day it matters.
	///
	/// ## What is real here, and what is not
	///
	/// The **trigger** is real: the condition is detected at doc receipt, on
	/// the same delivery that fences the box, it is logged by name, and it
	/// calls [`common::stage::StageJournal::drain`] — which is
	/// [`client::demote::plan`] and [`client::demote::execute`], the tested
	/// mechanism, unchanged.
	///
	/// The **tail** mostly is not. A node's own accepted writes go straight
	/// into its service's DB; they are not journaled anywhere a demotion can
	/// read them, and reconstructing them from sealed snapshots past the new
	/// owner's last head is real work that is not built. So this replays
	/// `<pool>/demote/<owner>/` if something put a tail there and reports an
	/// empty replay if nothing did, which today is every time. That is said
	/// out loud in the log line rather than dressed up: a silent
	/// "0 conflict copies" would read as "nothing was lost", and the honest
	/// sentence is "nothing was replayed, because nothing was recorded".
	///
	/// Canon is [`Unread`]; see it for why that is safe and what replaces it.
	fn demote(&self, was: Option<&Doc>, now: &Doc) {
		let (Some(was), Some(me)) = (was, self.fed.me()) else {
			// A box taking its first doc has held no pen anybody could have
			// taken, and a box the doc doesn't name owns nothing to lose.
			return;
		};
		let local = self.heads.datasets().unwrap_or_default();
		for dataset in pens_moved(was, now, &me, &local) {
			if was.owner_of(&dataset) != Some(me.as_str()) {
				// We gained this one, not lost it.
				continue;
			}
			let Some(to) = now.owner_of(&dataset).map(str::to_owned) else {
				// Nobody owns it now, which means everybody may write it: there is
				// no new owner to be a client of and nothing to replay to.
				continue;
			};
			warn!(
				"[fed] This box has lost the pen for '{dataset}' to {to}. It is a \
				 client of {to} for that dataset from here on \u{2014} it serves reads \
				 and refuses writes. Whatever tail it owes {to} replays next, as \
				 conflict copies, never as a silent merge."
			);
			let replayed = self.replay_owed(&to);
			let demotion = Demotion {
				dataset,
				to,
				replayed,
			};
			info!("[fed] {demotion}");
			self.demotions.write().unwrap().push(demotion);
		}
	}

	/// The tail this box owes `owner`, replayed through the journal that
	/// holds it. See [`Node::demote`] for why it is usually empty.
	fn replay_owed(&self, owner: &str) -> Replayed {
		let dir = self.pool_root.join(DEMOTE_DIR).join(owner);
		if !dir.is_dir() {
			info!(
				"[fed] No divergent tail on disk for {owner} ('{}' doesn't exist), so \
				 there is nothing to replay. This box journals nothing of its own \
				 writes yet \u{2014} see fed::Node::demote.",
				dir.display()
			);
			return Replayed::default();
		}
		match StageJournal::open(&dir) {
			Ok(mut journal) => {
				drain_every_user(&mut journal, &format!("the tail owed {owner}"))
			},
			Err(err) => {
				error!("[fed] Can't open {:?} to replay it to {owner}: {err}", dir);
				Replayed::default()
			},
		}
	}

	/// **The stage's drain, triggered.** A peer this box had written off is
	/// beaconing again, so everything it took on somebody's behalf gets
	/// re-planned and re-queued.
	///
	/// Every registered journal, not just the returning peer's, because a
	/// [`common::stage::StageJournal`] records *whose* write an entry is and
	/// deliberately not *which owner it was taken for* — widening
	/// [`client::demote::Op`] would change a format four other things read.
	/// Draining a journal whose owner is still away costs a re-plan and
	/// changes nothing: [`client::demote::plan`] is pure, and an entry the
	/// owner has not answered stays queued.
	///
	/// **What this does not do yet: deliver.** `drain` plans and re-queues
	/// against the stage's own journal; putting those writes on a socket to
	/// the owner and acking them off is the connection's job, and a stage has
	/// no client connection home. With [`Unread`] canon nothing is acked out
	/// either, so today this is an honest forecast in the log and an unmoved
	/// queue on disk. The trigger is the part that was missing; the delivery
	/// is named here rather than implied.
	fn drain_stages(&self, peer: &str) -> Replayed {
		let mut total = Replayed::default();
		// A peer that is back *and* took a pen from us is walkthrough 4 seen
		// from the other side. Said together, because a human reading one line
		// wants both halves of what is about to happen to their notes.
		for lost in self.demotions().iter().filter(|d| d.to == peer) {
			info!("[fed] {peer} is back, and it holds a pen this box lost: {lost}");
		}
		let Some(plane) = common::node::Plane::current() else {
			return total;
		};
		for (service, journal) in plane.stages() {
			let Ok(mut journal) = journal.lock() else {
				error!(
					"[fed] {service}'s stage journal is poisoned; its held writes are \
					 still on disk and a restart will replay them."
				);
				continue;
			};
			if journal.is_empty() {
				continue;
			}
			info!(
				"[fed] {peer} is answering again after being counted down; replaying \
				 {service}'s stage journal ({} write(s) held).",
				journal.pending_count()
			);
			let done = drain_every_user(&mut journal, &format!("{service}'s stage"));
			total.fast_forwards += done.fast_forwards;
			total.conflict_copies += done.conflict_copies;
			total.duplicates += done.duplicates;
			total.queued.extend(done.queued);
			total.renamed.extend(done.renamed);
		}
		total
	}
}

/// Every user's tail in one journal, replayed against [`Unread`] canon.
///
/// Both triggers share this body rather than agreeing for now: a returning
/// corpse and a returning stage differ only in *which* journal they hand
/// over, which is `client::demote`'s whole point.
fn drain_every_user(journal: &mut StageJournal, what: &str) -> Replayed {
	let mut total = Replayed::default();
	let users: Vec<String> = journal.users().into_iter().map(str::to_owned).collect();
	for user in users {
		match journal.drain(&user, &Unread) {
			Ok(done) => {
				total.fast_forwards += done.fast_forwards;
				total.conflict_copies += done.conflict_copies;
				total.duplicates += done.duplicates;
				total.queued.extend(done.queued);
				total.renamed.extend(done.renamed);
			},
			Err(err) => error!("[fed] Replaying {what} for {user} failed: {err}"),
		}
	}
	total
}

/// Which carried slepau's fanout a dataset's clients are on.
///
/// `<node>/<service>` by construction ([`Heads::check_name`]), so the suffix
/// *is* the service. An unprefixed chapter-2 name (`auth`) is its own
/// service, and anything that isn't one of [`common::conf::SERVICES`] is not
/// a channel this box has — answered here rather than guessed at, because
/// guessing would wake the wrong app's clients.
fn service_of(dataset: &str) -> Option<&'static str> {
	let tail = dataset.rsplit('/').next()?;
	common::conf::SERVICES
		.iter()
		.find(|service| **service == tail)
		.copied()
}

/// Trims a beacon's head map until the message fits the wire's ceiling.
///
/// The ceiling is load-bearing and does not bend for us: a node with
/// hundreds of datasets must still beacon, because a beacon that can't be
/// sent is a peer that looks dead. The busiest datasets are kept — a peer
/// is likeliest to be behind on those, and a dataset dropped here is
/// re-offered the moment the map shrinks or its head moves.
fn fit(mut beacon: Beacon) -> Beacon {
	let wanted = beacon.heads.len();
	while !beacon.heads.is_empty() && Wire::Beacon(beacon.clone()).encode().is_err() {
		let Some(lowest) = beacon
			.heads
			.iter()
			.min_by_key(|(name, seq)| (**seq, (*name).clone()))
			.map(|(name, _)| name.clone())
		else {
			break;
		};
		beacon.heads.remove(&lowest);
	}
	if beacon.heads.len() < wanted {
		warn!(
			"[fed] Beacon carries {} of {wanted} datasets \u{2014} the rest don't fit \
			 the wire's 4 KiB ceiling. This is a control plane; the dropped ones ride \
			 the next comparison.",
			beacon.heads.len()
		);
	}
	beacon
}

/// The wire this box runs, read from its environment.
///
/// `Ok(None)` is the ordinary answer on most boxes and is never a fault: no
/// pool means no node key and no `fed/` to open, which is a box that hasn't
/// been through first boot. An `Err` is a box that *has* a pool but whose
/// keys can't be read — worth saying out loud, and `serve.rs` still boots,
/// because refusing to serve a family over a peer plane would turn a file
/// permission into an outage.
pub fn open(shutdown: watch::Receiver<()>) -> PoolResult<Option<Arc<Node>>> {
	let Some(pool) = common::init::pool() else {
		return Ok(None);
	};
	Node::at(
		pool.root(),
		Path::new(pool::K_ROOT_PUB.as_str()),
		Path::new(pool::K_NODE.as_str()),
		WireHandle::new(),
		shutdown,
	)
	.map(Some)
}

// ── who dials whom ──────────────────────────────────────────────

/// Which side of a pair opens the connection.
///
/// One connection per pair or two nodes trade duplicate beacons and every
/// ping arrives twice. See the module docs for the three rules; they are
/// here rather than inline so the answer is a test.
pub fn should_dial(
	me: &str,
	my_addrs: &[String],
	peer: &str,
	peer_addrs: &[String],
) -> bool {
	if peer_addrs.is_empty() {
		// Nothing to dial. A household behind NAT lists no address and
		// reaches out instead, exactly as a client does.
		return false;
	}
	if my_addrs.is_empty() {
		// We are the unreachable one, so the duty is ours whatever the names
		// say — otherwise a NAT'd node with the higher name waits forever for
		// a dial that cannot arrive.
		return true;
	}
	me < peer
}

// ── the transport, reduced to two channels ─────────────────────────────

/// A peer connection as text frames and nothing else.
///
/// Both directions collapse to this: axum's `WebSocket` on the way in,
/// tungstenite's on the way out. Reducing them here means [`session`] is
/// written once, and that a test can drive the very same code over a pair
/// of channels with no socket at all — which is how the loss tests inject a
/// drop, a reorder and a duplicate.
pub struct Link {
	out: mpsc::Sender<String>,
	inbox: mpsc::Receiver<String>,
}

impl Link {
	/// A pair of links wired to each other. The test seam, and the shape
	/// both pumps below produce.
	#[cfg(test)]
	pub fn pair() -> (Self, Self) {
		let (a_tx, a_rx) = mpsc::channel(WIRE_QUEUE);
		let (b_tx, b_rx) = mpsc::channel(WIRE_QUEUE);
		(
			Self {
				out: a_tx,
				inbox: b_rx,
			},
			Self {
				out: b_tx,
				inbox: a_rx,
			},
		)
	}

	/// `false` means the far side is gone.
	pub async fn send(&self, text: String) -> bool { self.out.send(text).await.is_ok() }

	/// `None` means the far side is gone.
	pub async fn recv(&mut self) -> Option<String> { self.inbox.recv().await }

	async fn recv_within(&mut self, secs: u64) -> Option<String> {
		time::timeout(Duration::from_secs(secs), self.recv())
			.await
			.ok()
			.flatten()
	}
}

/// Splits a websocket into the two pump tasks a [`Link`] is made of.
///
/// Binary frames are dropped rather than decoded: this plane is JSON text,
/// the same format [`common::socket::SocketMessage`] uses, so a human
/// tailing either plane reads one thing. Pings and closes are tungstenite's
/// and axum's business, not ours.
macro_rules! pump {
	($ws:expr, $frame:path, $text:expr) => {{
		let (mut sink, mut stream) = $ws.split();
		let (out_tx, mut out_rx) = mpsc::channel::<String>(WIRE_QUEUE);
		let (in_tx, in_rx) = mpsc::channel::<String>(WIRE_QUEUE);
		tokio::spawn(async move {
			while let Some(text) = out_rx.recv().await {
				if sink.send($frame(text.into())).await.is_err() {
					break;
				}
			}
			sink.close().await.ok();
		});
		tokio::spawn(async move {
			while let Some(Ok(message)) = stream.next().await {
				#[allow(clippy::redundant_closure_call)]
				let Some(text) = ($text)(message) else {
					continue;
				};
				if in_tx.send(text).await.is_err() {
					break;
				}
			}
		});
		Link {
			out: out_tx,
			inbox: in_rx,
		}
	}};
}

fn axum_link(socket: WebSocket) -> Link {
	pump!(socket, Message::Text, |m| match m {
		Message::Text(t) => Some(t.as_str().to_owned()),
		_ => None,
	})
}

fn dialed_link(ws: WebSocketStream<Stream>) -> Link {
	pump!(ws, Frame::Text, |m| match m {
		Frame::Text(t) => Some(t.as_str().to_owned()),
		_ => None,
	})
}

// ── the handshake ──────────────────────────────────────────────────────

/// Node-key mutual proof, identical on both sides.
///
/// Each side sends a [`Hello`] with a fresh challenge, then answers the
/// other's with a [`Proof`] signed by its node key. [`verify_proof`] checks
/// that signature **against the placement doc** — there is no WebPKI here,
/// the doc is the CA, and an Ed25519 signature that verifies perfectly is
/// still refused unless the key it verified under is enrolled. Enrollment
/// is the only way onto this plane, which is what makes signing a doc the
/// whole access story.
pub async fn handshake(link: &mut Link, key: &WireKey, doc: &Doc) -> PoolResult<Peer> {
	let ours = Hello::new(key.public(), doc.doc_epoch);
	let text = serde_json::to_string(&ours)
		.map_err(|e| PoolError::Format(format!("wire hello: {e}")))?;
	if !link.send(text).await {
		return Err(PoolError::Refused("The peer hung up before hello".into()));
	}
	let theirs: Hello = read(link, "hello").await?;
	let proof = key.prove(&theirs);
	let text = serde_json::to_string(&proof)
		.map_err(|e| PoolError::Format(format!("wire proof: {e}")))?;
	if !link.send(text).await {
		return Err(PoolError::Refused("The peer hung up before proving".into()));
	}
	let answer: Proof = read(link, "proof").await?;
	verify_proof(&ours, &answer, doc).inspect_err(|err| {
		// A stranger at the door is worth a record, not just a log line: an
		// unenrolled key knocking repeatedly is the shape of both a
		// misconfigured join and somebody trying one. The name is derived
		// from the key it offered, so a merged log can count the knocks.
		vreji::fed::log_epoch(
			&Doc::node_name(&answer.node_pk),
			theirs.doc_epoch,
			doc.doc_epoch,
			false,
		);
		warn!("[fed] Refusing a peer: {err}");
	})
}

async fn read<T: serde::de::DeserializeOwned>(
	link: &mut Link,
	what: &str,
) -> PoolResult<T> {
	let Some(text) = link.recv_within(HANDSHAKE_SECS).await else {
		return Err(PoolError::Refused(format!(
			"No {what} from the peer within {HANDSHAKE_SECS}s"
		)));
	};
	serde_json::from_str(&text).map_err(|e| PoolError::Format(format!("wire {what}: {e}")))
}

// ── the session ────────────────────────────────────────────────────────

/// One peer connection, from a finished handshake to a dead socket.
///
/// Written once and shared by both directions: after the handshake there is
/// no such thing as a client or a server here, only two nodes with the same
/// four messages and the same duties.
pub async fn session(node: Arc<Node>, peer: Peer, mut link: Link) {
	let name = peer.name.clone();
	if !node.links.claim(&name) {
		// The duplicate this pair's dial rule was meant to prevent. Closing
		// is the whole handling: the surviving connection is already
		// beaconing, and two would double every message.
		info!("[fed] Dropping a second connection to {name}; one per pair.");
		return;
	}
	info!("[fed] Wired to {name} ({}).", peer.tier.as_str());

	let opened = pool::now_secs();
	let mut msgs_in = 0u64;
	let mut msgs_out = 0u64;
	let mut wire_rx = node.wire.subscribe();
	let mut shutdown = node.shutdown.clone();

	// Ours first, unprompted: the peer can fence us and we can fence it
	// without either waiting out a beacon interval.
	send(&link, Wire::Beacon(node.beacon()), &mut msgs_out).await;

	loop {
		tokio::select! {
			_ = shutdown.changed() => break,
			frame = link.recv() => {
				let Some(text) = frame else { break };
				msgs_in += 1;
				for reply in inbound(&node, &name, &text) {
					if !send(&link, reply, &mut msgs_out).await {
						break;
					}
				}
			},
			message = wire_rx.recv() => match message {
				Ok(message) => {
					if !send(&link, message, &mut msgs_out).await {
						break;
					}
				},
				// The queue is a broadcast and not a bounded mpsc precisely so
				// one wedged peer can't block every other. A lost ping is
				// survivable by design; a lost doc or head is repaired by the
				// next beacon comparison.
				Err(broadcast::error::RecvError::Lagged(n)) => {
					warn!("[fed] {name} fell {n} message(s) behind; the next beacon repairs it.");
				},
				Err(broadcast::error::RecvError::Closed) => break,
			},
		}
	}

	node.links.release(&name);
	let up = pool::now_secs().saturating_sub(opened);
	let epoch = node
		.peers
		.read()
		.unwrap()
		.get(&name)
		.map(|s| s.beacon.epoch)
		.unwrap_or(0);
	// On a finished round rather than on connect: "last heard from kilim"
	// has to mean the wire carried something both ways, or a half-open
	// socket that never errors is a peer the screen calls healthy.
	vreji::fed::log_sync(&name, epoch, msgs_in, msgs_out, up);
	info!("[fed] {name} disconnected after {up}s ({msgs_in} in, {msgs_out} out).");
}

async fn send(link: &Link, message: Wire, count: &mut u64) -> bool {
	let kind = message.kind();
	let text = match message.encode() {
		Ok(v) => v,
		// The ceiling, refused where the thing that grew is still on the
		// stack. A peer discovering it for us would only report a dropped
		// connection.
		Err(err) => {
			error!("[fed] Not sending a {kind}: {err}");
			return true;
		},
	};
	*count += 1;
	link.send(text).await
}

/// Dispatch. Returns what to answer on this connection and nothing else —
/// there is deliberately no way from here to put a message on another peer's
/// link, which is what makes "terminal" a property of the code rather than a
/// rule somebody has to remember.
fn inbound(node: &Node, from: &str, text: &str) -> Vec<Wire> {
	let message = match Wire::decode(text) {
		Ok(v) => v,
		Err(err) => {
			warn!("[fed] {from} sent something this plane doesn't carry: {err}");
			return vec![];
		},
	};
	match message {
		Wire::Doc(signed) => {
			// **The receipt, not a forward.** A beacon carries this node's epoch
			// and nothing of the doc, so answering with one tells the sender it
			// took the doc without putting the doc back on the wire. The
			// checkout ceremony is the caller that needs it: a fence it cannot
			// confirm is a fence it must refuse, and waiting out a twenty-second
			// beacon interval for the answer would make that refusal a coin
			// flip. Converging, so no loop: the sender is already at this epoch.
			match node.take_doc(from, &signed) {
				true => vec![Wire::Beacon(node.beacon())],
				false => vec![],
			}
		},
		Wire::Head(signed) => {
			node.take_head(from, &signed);
			vec![]
		},
		Wire::Beacon(beacon) => node.heard(&beacon),
		Wire::Ping(ping) => {
			// Onto the carried service's *own* fanout channel, through the one
			// plane the whole process shares — the same handle
			// `broadcast_ping_from` reads, or the echo suppression never fires
			// and the two of us trade this ping forever.
			match common::node::Plane::current().map(|p| p.deliver_ping(ping)) {
				Some(Delivered::Applied) | None => {},
				Some(Delivered::Forwarded) => warn!(
					"[fed] {from} forwarded a ping that had already crossed a wire. A \
					 ping is terminal; whoever sent that is fanning out when it \
					 shouldn't."
				),
				Some(Delivered::Unknown) => debug!(
					"[fed] {from} pinged a resource for a service this box doesn't \
					 carry. Harmless — a federation may run different builds."
				),
			}
			vec![]
		},
	}
}

// ── the server side ────────────────────────────────────────────────────

/// `/fed/stream`, mounted on the node's own front door.
///
/// An empty router when this box has no wire, so an unfederated node's
/// `/fed/stream` is a 404 from the door's fallback — which is the truth,
/// rather than a websocket that accepts and then refuses everyone.
pub fn routes(node: Option<Arc<Node>>) -> Router {
	let Some(node) = node else {
		return Router::new();
	};
	Router::new().route(
		crate::web::routing::FED_STREAM,
		get(
			move |upgrade: WebSocketUpgrade, ConnectInfo(who): ConnectInfo<SocketAddr>| {
				let node = node.clone();
				async move { upgrade.on_upgrade(move |socket| accept(node, who, socket)) }
			},
		),
	)
}

async fn accept(node: Arc<Node>, who: SocketAddr, socket: WebSocket) {
	let Some(doc) = node.doc() else {
		info!("[fed] {who} knocked, but this box has no placement doc to check it against.");
		return;
	};
	let mut link = axum_link(socket);
	let peer = match handshake(&mut link, &node.key, &doc).await {
		Ok(v) => v,
		Err(err) => {
			warn!("[fed] Refused {who}: {err}");
			return;
		},
	};
	session(node, peer, link).await;
}

// ── the dial-out side ──────────────────────────────────────────────────

/// Either leg, so the websocket doesn't care which one it got. The same
/// shape `client/src/conn.rs` dials home with — one TLS stack for the tree,
/// not two.
enum Stream {
	Plain(TcpStream),
	Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
}

macro_rules! delegate {
	($self:ident, $inner:ident, $call:expr) => {
		match &mut *$self {
			Stream::Plain($inner) => $call,
			Stream::Tls($inner) => $call,
		}
	};
}

impl tokio::io::AsyncRead for Stream {
	fn poll_read(
		mut self: std::pin::Pin<&mut Self>,
		cx: &mut std::task::Context<'_>,
		buf: &mut tokio::io::ReadBuf<'_>,
	) -> std::task::Poll<std::io::Result<()>> {
		delegate!(self, s, std::pin::Pin::new(s).poll_read(cx, buf))
	}
}

impl tokio::io::AsyncWrite for Stream {
	fn poll_write(
		mut self: std::pin::Pin<&mut Self>,
		cx: &mut std::task::Context<'_>,
		buf: &[u8],
	) -> std::task::Poll<std::io::Result<usize>> {
		delegate!(self, s, std::pin::Pin::new(s).poll_write(cx, buf))
	}
	fn poll_flush(
		mut self: std::pin::Pin<&mut Self>,
		cx: &mut std::task::Context<'_>,
	) -> std::task::Poll<std::io::Result<()>> {
		delegate!(self, s, std::pin::Pin::new(s).poll_flush(cx))
	}
	fn poll_shutdown(
		mut self: std::pin::Pin<&mut Self>,
		cx: &mut std::task::Context<'_>,
	) -> std::task::Poll<std::io::Result<()>> {
		delegate!(self, s, std::pin::Pin::new(s).poll_shutdown(cx))
	}
}

/// `(tls, host, port)` from a doc address. The same parse
/// `client::conn::Config::address` does, and the same refusal for a bare
/// host: a scheme-less address is ambiguous about TLS, and guessing wrong
/// is either a failed dial or a plaintext one.
///
/// `pub(crate)` because the blob plane dials the very same `addrs` out of
/// the very same doc: two parsers over one column is one of them learning
/// about a scheme the other refuses, and the disagreement would show up as
/// a plaintext dial rather than as a compile error.
pub(crate) fn address(addr: &str) -> Result<(bool, String, u16), String> {
	let (tls, rest) = match addr.split_once("://") {
		Some(("https" | "wss", rest)) => (true, rest),
		Some(("http" | "ws", rest)) => (false, rest),
		_ => return Err(format!("'{addr}' needs an http:// or https:// scheme")),
	};
	let rest = rest.trim_end_matches('/');
	let default_port = if tls { 443 } else { 80 };
	// A bare ipv6 literal ends in ']': its colons aren't a port
	let (host, port) = match rest.rsplit_once(':') {
		Some((host, port)) if !rest.ends_with(']') => (
			host,
			port
				.parse::<u16>()
				.map_err(|_| format!("'{port}' is not a port"))?,
		),
		_ => (rest, default_port),
	};
	if host.is_empty() {
		return Err(format!("'{addr}' has no host"));
	}
	Ok((tls, host.to_owned(), port))
}

/// WebPKI roots, for a peer that happens to sit behind a public certificate.
///
/// This is **not** what authenticates the peer — the handshake is, against
/// the doc. TLS here buys confidentiality on a hop that may cross the open
/// internet; a self-signed or absent certificate changes nothing about who
/// is allowed on the plane.
fn tls_config() -> Arc<ClientConfig> {
	use std::sync::OnceLock;
	static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
	CONFIG
		.get_or_init(|| {
			let roots = RootCertStore {
				roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
			};
			Arc::new(
				ClientConfig::builder()
					.with_root_certificates(roots)
					.with_no_client_auth(),
			)
		})
		.clone()
}

async fn connect(addr: &str) -> Result<(Stream, bool, String, u16), String> {
	let (tls, host, port) = address(addr)?;
	// The address is not repeated in these: every caller already has it, and
	// `deliver`'s per-peer line prefixes the doc's own spelling of it. Saying
	// it twice is how a report stops being read.
	let tcp = time::timeout(
		Duration::from_secs(CONNECT_SECS),
		TcpStream::connect((host.as_str(), port)),
	)
	.await
	.map_err(|_| format!("didn't answer within {CONNECT_SECS}s"))?
	.map_err(|err| err.to_string())?;
	tcp.set_nodelay(true).ok();
	if !tls {
		return Ok((Stream::Plain(tcp), tls, host, port));
	}
	let name = ServerName::try_from(host.clone())
		.map_err(|_| format!("'{host}' is not a valid server name"))?;
	let stream = TlsConnector::from(tls_config())
		.connect(name, tcp)
		.await
		.map_err(|err| format!("TLS to {host}: {err}"))?;
	Ok((Stream::Tls(Box::new(stream)), tls, host, port))
}

/// Opens `/fed/stream` on one of the peer's addresses.
async fn dial(addr: &str) -> Result<Link, String> {
	let (stream, tls, host, port) = connect(addr).await?;
	let scheme = if tls { "wss" } else { "ws" };
	let path = crate::web::routing::FED_STREAM;
	// Hand-built so tungstenite takes it as-is, exactly as `client`'s does.
	let request = Request::builder()
		.uri(format!("{scheme}://{host}:{port}{path}"))
		.header("Host", format!("{host}:{port}"))
		.header("Connection", "Upgrade")
		.header("Upgrade", "websocket")
		.header("Sec-WebSocket-Version", "13")
		.header("Sec-WebSocket-Key", generate_key())
		.body(())
		.map_err(|err| format!("bad request for {addr}: {err}"))?;
	let (ws, _) = time::timeout(
		Duration::from_secs(CONNECT_SECS),
		client_async(request, stream),
	)
	.await
	.map_err(|_| format!("{addr} didn't finish the handshake"))?
	.map_err(|err| format!("{addr}: {err}"))?;
	Ok(dialed_link(ws))
}

/// One peer, kept connected.
///
/// Exits when the peer leaves the doc or the node shuts down. The backoff
/// resets only on a session that actually ran — a connection that came up
/// and immediately died is the same outage, and resetting on it turns
/// backoff into a tight loop.
async fn dialer(node: Arc<Node>, name: String) {
	let mut backoff = Backoff::default();
	let mut shutdown = node.shutdown.clone();
	loop {
		let addrs = match node.doc().and_then(|d| d.node(&name).cloned()) {
			Some(entry) => entry.addrs,
			None => {
				info!("[fed] {name} is no longer in the doc; not dialing it any more.");
				return;
			},
		};
		if !node.links.holds(&name) {
			for addr in &addrs {
				match dial(addr).await {
					Ok(link) => {
						if attempt(&node, &name, link).await {
							backoff.reset();
						}
						break;
					},
					Err(err) => debug!("[fed] {name} at {addr}: {err}"),
				}
			}
		}
		let wait = backoff.next_wait();
		tokio::select! {
			_ = shutdown.changed() => return,
			_ = time::sleep(wait) => {},
		}
	}
}

/// Handshakes and runs one session. `true` if it got as far as a session.
async fn attempt(node: &Arc<Node>, name: &str, mut link: Link) -> bool {
	let Some(doc) = node.doc() else {
		return false;
	};
	let peer = match handshake(&mut link, &node.key, &doc).await {
		Ok(v) => v,
		Err(err) => {
			warn!("[fed] {name} refused us, or we refused it: {err}");
			return false;
		},
	};
	if peer.name != name {
		// The address in the doc answered with a different node's key. Not a
		// failure to retry quietly: somebody's addrs are wrong, or somebody
		// is standing in the middle.
		error!(
			"[fed] Dialed {name} and {} answered. Check the doc's addrs.",
			peer.name
		);
		return false;
	}
	session(node.clone(), peer, link).await;
	true
}

// ── the tasks ──────────────────────────────────────────────────────────

/// Every node-level task the wire needs. Empty when this box has no wire.
pub fn spawn(node: Option<Arc<Node>>) -> Vec<JoinHandle<()>> {
	let Some(node) = node else {
		return vec![];
	};
	match node.me() {
		Some(me) => info!(
			"[fed] This box is '{me}' on doc epoch {}.",
			node.fed.seen_epoch()
		),
		None => info!(
			"[fed] No placement doc naming this box yet \u{2014} a federation of zero, \
			 which is exactly one node's worth of behaviour."
		),
	}
	// No `pings` task here: each carried service's fanout is drained by
	// `common::node::Plane`, one task per service, registered when the
	// service is built. Two producers on one loop guard would be one
	// producer too many.
	vec![
		tokio::spawn(beacons(node.clone())),
		tokio::spawn(supervisor(node)),
	]
}

/// The 20s cadence: re-read the doc, beacon, and notice who went quiet.
async fn beacons(node: Arc<Node>) {
	let mut shutdown = node.shutdown.clone();
	let mut tick = time::interval(Duration::from_secs(BEACON_SECS));
	tick.tick().await;
	loop {
		tokio::select! {
			_ = shutdown.changed() => return,
			_ = tick.tick() => {},
		}
		// A doc signed by `talebox doc sign` in another process lands on
		// disk, not in this one's cache. Re-reading here is what makes a
		// ceremony take effect without a restart.
		match node.fed.reload() {
			Ok(Some(doc)) => node.enroll(&doc),
			Ok(None) => {},
			Err(err) => error!("[fed] The placement doc on disk no longer verifies: {err}"),
		}
		node.wire.beacon(node.beacon());
		// The WAN coming back is the stage's whole event, and this sweep is the
		// only thing in the process that can see it happen: a peer leaving the
		// down set means its beacon arrived after a silence long enough to have
		// been journaled through.
		for peer in node.sweep_down() {
			node.drain_stages(&peer);
		}
	}
}

/// Keeps one dialer per peer this node is the one to dial.
async fn supervisor(node: Arc<Node>) {
	let mut shutdown = node.shutdown.clone();
	let mut dialing: BTreeSet<String> = BTreeSet::new();
	let mut tick = time::interval(Duration::from_secs(SCAN_SECS));
	loop {
		tokio::select! {
			_ = shutdown.changed() => return,
			_ = tick.tick() => {},
		}
		let (Some(doc), Some(me)) = (node.doc(), node.me()) else {
			continue;
		};
		let mine = doc.node(&me).map(|e| e.addrs.clone()).unwrap_or_default();
		for (name, entry) in &doc.nodes {
			if name == &me || dialing.contains(name) {
				continue;
			}
			if !should_dial(&me, &mine, name, &entry.addrs) {
				continue;
			}
			dialing.insert(name.clone());
			tokio::spawn(dialer(node.clone(), name.clone()));
		}
		// A peer that left the doc: its dialer exits on its own next round,
		// so this only forgets it here so a re-added peer is re-spawned.
		dialing.retain(|name| doc.nodes.contains_key(name));
	}
}

// ── `talebox doc push`'s delivery ──────────────────────────────────────

/// **The seam `src/doc.rs` lands on.** Hands the doc in force to every peer.
///
/// One short-lived connection per peer rather than the persistent one,
/// because `doc push` runs in its own process: a CLI invocation cannot
/// reach a running node's [`WireHandle`], and inventing an IPC channel so it
/// could would be a second delivery path to keep honest forever. The dial,
/// the handshake and the encoding are the identical code the persistent
/// task uses — only the lifetime differs, and a ceremony a human runs by
/// hand wants a per-peer report anyway.
///
/// Peers with no address dial *us*; there is nothing to push to them here,
/// and they take the new doc on their next beacon by
/// [`fence_by_delivery`] — which is reported rather than passed over,
/// because "delivered to 2 of 3" is the fact a human needs.
///
/// `src/doc.rs`'s `deliver` wraps this in a current-thread runtime and
/// prints the pairs; that is the only caller, and the only place in the CLI
/// that needs a runtime at all.
pub async fn deliver(
	me: Option<&str>,
	doc: &Doc,
	signed: &SignedDoc,
	key: &WireKey,
) -> Vec<(String, Result<String, String>)> {
	deliver_except(me, &[], doc, signed, key).await
}

/// [`deliver`], minus the peers the caller has already dealt with.
///
/// The checkout ceremony has its own, stricter answer for the node losing
/// the pen — it refuses the whole flip unless that one *confirmed* the epoch
/// — and dialing it a second time here would report it twice and, on a bad
/// day, say two different things about it.
pub async fn deliver_except(
	me: Option<&str>,
	done: &[&str],
	doc: &Doc,
	signed: &SignedDoc,
	key: &WireKey,
) -> Vec<(String, Result<String, String>)> {
	let mut out = vec![];
	for name in doc.nodes.keys() {
		if Some(name.as_str()) == me || done.contains(&name.as_str()) {
			continue;
		}
		out.push((
			name.clone(),
			deliver_to(name, doc, signed, key)
				.await
				.map(|took| took.to_string()),
		));
	}
	out
}

/// What one delivery actually achieved.
///
/// The distinction is the whole reason [`fence_owner`] can exist: a frame
/// that left this box is not a doc a peer read, and a ceremony that treats
/// the two the same is a ceremony that signs away a pen into a partition.
/// `doc push` prints both and is happy either way, because the beacon
/// comparison repairs it; a checkout is not.
#[derive(Clone, Debug)]
pub enum Took {
	/// The peer beaconed back an epoch at least as high as the doc we handed
	/// it. It read it, verified it, and is fenced by it.
	Epoch { addr: String, epoch: u64 },
	/// The frame went out and the peer never said where it landed.
	Sent { addr: String, peer: String },
}

impl std::fmt::Display for Took {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::Epoch { addr, epoch } => write!(f, "{addr} \u{2014} epoch {epoch}"),
			Self::Sent { addr, peer } => {
				write!(f, "{addr} \u{2014} sent to {peer}, no epoch confirmed yet")
			},
		}
	}
}

/// Hands the doc to one named peer, over whichever of its addresses answers.
pub async fn deliver_to(
	name: &str,
	doc: &Doc,
	signed: &SignedDoc,
	key: &WireKey,
) -> Result<Took, String> {
	let Some(entry) = doc.node(name) else {
		return Err(format!("'{name}' is not a node in this doc"));
	};
	if entry.addrs.is_empty() {
		return Err(
			"no address in the doc \u{2014} it takes the doc when it dials us".into(),
		);
	}
	let mut result = Err("no address answered".to_string());
	for addr in &entry.addrs {
		match push_to(addr, doc, signed, key).await {
			Ok(v) => return Ok(v),
			// Prefixed with the address **as the doc spells it**, not as the
			// resolver saw it: the thing a human is about to go and fix is
			// the line in the doc.
			Err(err) => result = Err(format!("{addr} \u{2014} {err}")),
		}
	}
	result
}

/// **The fence, as a yes or a no.** [`deliver_to`] with the one outcome a
/// checkout is allowed to count: the old owner said, in its own beacon, that
/// it is on the new epoch.
///
/// Everything else — no address, nobody answered, the frame went out into
/// silence — is an `Err` carrying the sentence the refusal prints. A flip
/// the old owner never read is two pens on one page, and the difference
/// between that and a working federation is exactly this return type.
pub async fn fence_owner(
	name: &str,
	doc: &Doc,
	signed: &SignedDoc,
	key: &WireKey,
) -> Result<String, String> {
	match deliver_to(name, doc, signed, key).await? {
		Took::Epoch { addr, epoch } => Ok(format!("{addr} \u{2014} confirmed epoch {epoch}")),
		Took::Sent { addr, peer } => Err(format!(
			"{addr} \u{2014} the doc went out to {peer} and it never beaconed the new \
			 epoch back, so there is no evidence it read it"
		)),
	}
}

/// **Is this peer answering right now?** A handshake and nothing else — no
/// doc, no epoch, nothing signed.
///
/// What `--dry-run` asks, because a dry run has no signed doc to deliver and
/// must not mint one to find out whether it could. A successful handshake
/// proves the peer is up, enrolled, and holding a key the doc names, which
/// is every part of deliverability except the delivery itself.
pub async fn reachable(name: &str, doc: &Doc, key: &WireKey) -> Result<String, String> {
	let Some(entry) = doc.node(name) else {
		return Err(format!("'{name}' is not a node in this doc"));
	};
	if entry.addrs.is_empty() {
		return Err(
			"no address in the doc \u{2014} it takes the doc when it dials us".into(),
		);
	}
	let mut result = Err("no address answered".to_string());
	for addr in &entry.addrs {
		match probe(addr, doc, key).await {
			Ok(v) => return Ok(v),
			Err(err) => result = Err(format!("{addr} \u{2014} {err}")),
		}
	}
	result
}

async fn probe(addr: &str, doc: &Doc, key: &WireKey) -> Result<String, String> {
	let mut link = dial(addr).await?;
	let peer = handshake(&mut link, key, doc)
		.await
		.map_err(|err| err.to_string())?;
	Ok(format!(
		"{addr} \u{2014} {} answered and proved its node key",
		peer.name
	))
}

async fn push_to(
	addr: &str,
	doc: &Doc,
	signed: &SignedDoc,
	key: &WireKey,
) -> Result<Took, String> {
	let mut link = dial(addr).await?;
	let peer = handshake(&mut link, key, doc)
		.await
		.map_err(|err| err.to_string())?;
	let text = Wire::Doc(signed.clone())
		.encode()
		.map_err(|err| err.to_string())?;
	if !link.send(text).await {
		return Err("the peer hung up before taking it".into());
	}
	// Its next beacon carries the epoch it ended up on, which is the only
	// confirmation worth printing: "sent" is not "took it". A peer that
	// accepted answers one immediately ([`inbound`]), so this deadline is
	// for the peer that didn't.
	let deadline = time::Instant::now() + Duration::from_secs(HANDSHAKE_SECS);
	while let Ok(Some(text)) = time::timeout_at(deadline, link.recv()).await {
		if let Ok(Wire::Beacon(beacon)) = Wire::decode(&text) {
			if beacon.epoch >= doc.doc_epoch {
				return Ok(Took::Epoch {
					addr: addr.to_owned(),
					epoch: beacon.epoch,
				});
			}
		}
	}
	Ok(Took::Sent {
		addr: addr.to_owned(),
		peer: peer.name,
	})
}

// ── the release wave ───────────────────────────────────────────────────

/// Whether this node may install the new build yet, and why.
///
/// The `why` is not decoration: a node that quietly declines to update for
/// six hours is indistinguishable from a node whose updater is broken, and
/// the difference is the one thing an operator needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wave {
	pub ready: bool,
	pub why: String,
}

impl Wave {
	fn go(why: impl Into<String>) -> Self {
		Self {
			ready: true,
			why: why.into(),
		}
	}
	fn hold(why: impl Into<String>) -> Self {
		Self {
			ready: false,
			why: why.into(),
		}
	}
}

/// **Readers first, owner last** — the wave, from beacons.
///
/// The split of labour is the point, and it is upstream's: **the wire
/// counts beacons, `pool` decides.** This function does the counting — how
/// many of the nodes holding our datasets are reporting [`Gate::beacon`] —
/// and hands the number to [`Gate::satisfied`], which is root-signed
/// arithmetic no node can talk itself out of. Reimplementing the rule here
/// would be a second copy of a decision the publisher signed.
///
/// A release with **no gate** is not gated. The publisher didn't ask for an
/// order, so inventing one here would be this node deciding its own release
/// policy — precisely what the signed field exists to prevent.
///
/// Pure over its inputs, because "does this box update now" is a decision
/// that should be a test rather than a six-hour wait.
pub fn wave_ready(
	gate: Option<&Gate>,
	version: &str,
	i_own: bool,
	holders: &[String],
	beacons: &BTreeMap<String, Beacon>,
	waited: u64,
) -> Wave {
	let Some(gate) = gate else {
		return Wave::go(format!(
			"{version} carries no release gate, so there is no wave to wait for."
		));
	};
	// Healthy readers are the *holders* running the build the gate names —
	// not every peer. A node that holds none of our datasets surviving the
	// new build says nothing about whether ours will.
	let (healthy, waiting): (Vec<&String>, Vec<&String>) = holders
		.iter()
		.partition(|name| beacons.get(*name).is_some_and(|b| b.build == gate.beacon));
	let count = healthy.len() as u32;

	if !gate.satisfied(count, waited, i_own) {
		return Wave::hold(format!(
			"{version} wants {} holder(s) on {} first and {count} has/have \
			 beaconed it; still waiting on {}. The owner goes last.",
			gate.readers,
			gate.beacon,
			join(&waiting)
		));
	}
	if !i_own {
		return Wave::go(format!(
			"This node owns nothing, so it takes {version} on sight of the head \u{2014} \
			 readers first."
		));
	}
	if gate.grace_secs > 0 && waited >= gate.grace_secs && count < gate.readers {
		return Wave::go(format!(
			"Waited {waited}s for {} \u{2014} past the {}s grace, so a dead peer \
			 doesn't pin the fleet. Taking {version}.",
			join(&waiting),
			gate.grace_secs
		));
	}
	Wave::go(format!(
		"{count} holder(s) are on {}; the owner goes last, so {version} it is.",
		gate.beacon
	))
}

fn join(names: &[&String]) -> String {
	if names.is_empty() {
		return "nobody".into();
	}
	names
		.iter()
		.map(|v| v.as_str())
		.collect::<Vec<_>>()
		.join(", ")
}

/// The nodes that hold a replica of anything this box owns — the set an
/// owner waits on. Derived from the doc, so it moves when placement does.
///
/// Mobile nodes are excluded for the same reason placement excludes them:
/// **pins hold, never count**, and an owner held on an old build by a Pi
/// that drove away is exactly the corpse the grace window exists for.
pub fn my_holders(doc: &Doc, me: &str) -> Vec<String> {
	let mut out: BTreeSet<String> = BTreeSet::new();
	for (name, entry) in &doc.nodes {
		if name == me || entry.is_mobile() {
			continue;
		}
		out.insert(name.clone());
	}
	out.into_iter().collect()
}

/// Does this node hold the pen for anything? The doc's default rule is
/// "nodes own what they mint", so a node with a name owns its own prefix
/// the moment anything under it exists. [`wave_ready`]'s `i_own`.
pub fn owns_anything(doc: &Doc, me: &str, datasets: &[String]) -> bool {
	datasets
		.iter()
		.any(|dataset| doc.owner_of(dataset) == Some(me))
}

/// The release this node's channel points at, or `None` for a node that
/// follows none, can't read one, or has never had one published to it.
///
/// Never an error: a node that cannot reach its channel keeps running the
/// build it has, and a *wave* that cannot read one must not hold the
/// updater it is standing in front of.
fn head_release() -> Option<pool::release::Release> {
	use pool::release::{root_public, Channel};
	let channel = crate::update::channel_from_env()?;
	let pool = common::init::pool()?;
	let root = root_public(Path::new(pool::K_RELEASE_PUB.as_str())).ok()?;
	Channel::open(pool, root, &channel)
		.ok()?
		.latest()
		.ok()
		.flatten()
		.map(|signed| signed.release)
}

impl Node {
	/// This node's turn, or not, as of now.
	///
	/// `waited` is how long this node has been holding — the caller's clock,
	/// because the grace window is measured from when *this* box first saw
	/// the release and not from when the publisher signed it.
	pub fn wave(&self, waited: u64) -> Wave {
		let Some(release) = head_release() else {
			return Wave::go("No release channel to read, so nothing to wait for.");
		};
		if release.version == crate::VERSION {
			return Wave::go(format!("Already on {}.", release.version));
		}
		let (Some(doc), Some(me)) = (self.doc(), self.me()) else {
			// A federation of zero has no readers to go first and no owner to
			// go last. Chapter 2's behaviour, which is "just update".
			return Wave::go(format!(
				"This box isn't in a placement doc, so there is no wave: taking {}.",
				release.version
			));
		};
		let datasets = self.heads.datasets().unwrap_or_default();
		wave_ready(
			release.gate.as_ref(),
			&release.version,
			owns_anything(&doc, &me, &datasets),
			&my_holders(&doc, &me),
			&self.beacons(),
			waited,
		)
	}
}

/// **The self-update loop, behind the wave.**
///
/// Replaces `serve.rs`'s bare [`crate::update::spawn`] with the same loop
/// under a predicate: the binary is pulled, verified and staged as eagerly
/// as ever, and only the *promote* waits for [`Node::wave`] to say it is
/// this node's turn. An owner therefore spends the wait one rename away
/// from the new build instead of one download away, and still does not go
/// in front of the readers whose survival the publisher asked to see.
///
/// Two behaviours from before the wave, kept: a node that follows no
/// channel grows no task at all, and a node with no wire goes straight
/// through.
pub fn wave_gate(
	node: Option<Arc<Node>>,
	shutdown_tx: watch::Sender<()>,
	shutdown_rx: watch::Receiver<()>,
) -> Vec<JoinHandle<()>> {
	// A node that follows no channel has no updater and must not grow a task
	// here either — `update::spawn` answers `None` for exactly this, and a
	// gate in front of nothing is still nothing.
	if crate::update::channel_from_env().is_none() {
		return vec![];
	}
	let Some(node) = node else {
		// No wire, so no beacons to count and no doc to read an owner out of.
		// Straight through, exactly as before the wave existed.
		return crate::update::spawn(shutdown_tx, shutdown_rx)
			.into_iter()
			.collect();
	};
	// The grace window is measured from when *this* box first saw the
	// release and not from when the publisher signed it: a box that spent a
	// week switched off must not wake up already past its own grace and skip
	// the wave it exists to take part in.
	let since = pool::now_secs();
	let said = RwLock::new(String::new());
	crate::update::spawn_gated(shutdown_tx, shutdown_rx, move |_release| {
		// The release is `Node::wave`'s to read: it asks the channel head
		// itself, and that head is the document being offered here.
		let wave = node.wave(pool::now_secs().saturating_sub(since));
		// Once per reason, not once a tick: a held node should be visible in
		// a log a human reads, and a held node repeating itself every minute
		// is how a log stops being read.
		if *said.read().unwrap() != wave.why {
			match wave.ready {
				true => info!("[fed] {}", wave.why),
				false => info!("[fed] Holding the self-update. {}", wave.why),
			}
			*said.write().unwrap() = wave.why.clone();
		}
		wave.ready
	})
	.into_iter()
	.collect()
}

#[cfg(test)]
mod tests;
