//! **The node's own state**: the doc in force, the peers it has heard
//! from, the heads it accepts, and every decision that is made *about* a
//! message rather than *on* a socket.
//!
//! The socket itself is [`super::transport`]; the release wave is
//! [`super::gate`]. The split is the one [`super`]'s module doc draws: this
//! file answers "what does this box now believe, and what did it record",
//! and it does so with no `await` on a peer anywhere in it — which is why
//! nearly every test in `fed/tests.rs` can drive it with two channels and
//! no network.

use std::{
	collections::{BTreeMap, BTreeSet},
	fs,
	path::{Path, PathBuf},
	sync::{
		Arc, OnceLock, RwLock,
		atomic::{AtomicBool, Ordering},
	},
};

use client::{demote::Replayed, journal::Journal};
use common::{
	error::Error,
	federation::{Doc, FED_DIR, Fed, SignedDoc, Tier},
	node::Delivered,
	reach::{ADDRS_MAX, CardKey, ReachCard, SignedReach},
	socket::{PEN_MOVED, ResourceMessage},
	stage,
	utils::LockRecover,
	wire::{
		Beacon, SealedKey, Wire, WireHandle, WireKey, datasets_behind, fence_by_delivery,
	},
};
use log::{debug, error, info, warn};
use pool::{
	Installed, Pool, PoolError, PoolResult,
	head::{Heads, SignedHead},
	store::part_of,
};
use tokio::sync::watch;
use vreji::fed::PEER_DOWN_SECS;

// The socket's registry of live connections. Owned by [`super::transport`]
// — it is a property of the wire, not of what this box believes — but held
// here because [`Node`] is what both halves share.
use super::transport::Links;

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
	pub(super) down_logged: bool,
}

/// Everything the node-level wire task shares: the doc, this box's key, the
/// heads it accepts into, and the two fanout channels.
pub struct Node {
	/// The record in force, and the fence beside it. An `Arc` because
	/// [`common::node::Plane`] holds it too: the front door's routing, every
	/// service's [`common::fenced::Fence`] and this wire must all read the
	/// same doc, or a flip is in force in one place and not another.
	pub fed: Arc<Fed>,
	/// The pool this box's heads and its demotion journals live under.
	pub(super) pool_root: PathBuf,
	/// This box's wire identity — the same Ed25519 secret that signs its
	/// heads, under a different domain string so a handshake signature can
	/// never be spent as a durability record.
	pub(super) key: WireKey,
	/// This box's reach-card pen. The same secret on disk as [`Node::key`],
	/// under its own domain string, because a card, a handshake and a head
	/// are three different promises about the same box.
	pub(super) card: CardKey,
	/// The cards heard from peers, keyed by the full 32-byte key and kept at
	/// `<pool>/fed/reach/` — see [`Cards`] for the shape and the bound.
	pub(super) reach: Cards,
	/// Head acceptance for peers' heads. Rooted at the pool's own directory,
	/// and [`Node::enroll`] widens the pool's trusted set in the same breath,
	/// so the two can never disagree about whose heads count.
	pub(super) heads: Heads,
	/// The wire, as a service sees it. **One handle for the whole node**:
	/// [`WireHandle::deliver_ping`] and
	/// [`WireHandle::broadcast_ping_from`] have to be the same one or the
	/// echo suppression never fires — which is why `serve.rs` hands *this*
	/// handle to [`common::node::Plane`] rather than letting anything build
	/// a second.
	pub wire: WireHandle,
	pub(super) peers: RwLock<BTreeMap<String, Seen>>,
	pub(super) links: Links,
	/// Peers silent past [`PEER_DOWN_SECS`], as an `Arc` the front door can
	/// clone per request instead of rebuilding under a lock.
	pub(super) down: RwLock<Arc<BTreeSet<String>>>,
	/// Whether a human elected shared-stage mode on this box
	/// ([`common::stage::STAGE_VAR`]), read once at boot.
	///
	/// An `AtomicBool` and not a `bool` only so a test can elect one without
	/// setting a process-wide environment variable underneath its neighbours.
	pub(super) stage_mode: AtomicBool,
	/// Every pen this box has lost since boot, and what replaying its tail
	/// did. Kept so `talebox status` and a test can both ask the same
	/// question: did a doc that took our pen actually trigger a replay?
	pub(super) demotions: RwLock<Vec<Demotion>>,
	/// The pool's family key and the pen, as key delivery sees them. Set
	/// once by [`Node::set_custody`], after [`Node::at`]: the process pool
	/// is a `&'static` that `serve.rs` has and a test leaks for itself.
	/// Unset is a box with no pool — it beacons no key id, offers no key and
	/// takes none.
	custody: OnceLock<Custody>,
	/// Latched after the first refused key, so a pen that re-offers on every
	/// beacon is one loud sentence and one record, not a flood.
	key_refused: AtomicBool,
	/// The dialer's way out of the process, swappable only in a test build:
	/// `None` is the real `transport::dial`, and a test hands in a connector
	/// that answers with a weathered [`super::transport::Link`] instead —
	/// docs/net_testing.md's instrument 1. Never compiled into a shipped
	/// binary, which keeps faith with `no_shipped_config_can_turn_a_test_knob_on`.
	#[cfg(test)]
	pub(super) connector: RwLock<Option<super::transport::Connector>>,
	/// Test-only: what this box says about itself on its card. `None` is the
	/// live config (`first_boot::my_addrs()` and `LASNA_RELAY_URL`); a test
	/// sets it so a *moved* address is a fact it chose, not one the shell
	/// handed the whole process. The `connector` seam's sibling.
	#[cfg(test)]
	pub(super) reach_override: RwLock<Option<(Vec<String>, String)>>,
	/// Bumped by [`Node::enroll`] on every doc application, so a live
	/// session can re-check its peer against the doc in force and close if
	/// the peer is no longer named — removal is honest on the wire the
	/// moment the doc lands, not at the peer's next handshake.
	pub(super) doc_applied: watch::Sender<u64>,
	pub(super) shutdown: watch::Receiver<()>,
	pub(super) started: u64,
}

/// `scheme://losab.host...` — the device's own label in front of the base's
/// host, which is where the relay looks for it. `None` when `base` is not a
/// URL with a host.
///
/// The rule is `lasna`'s (`device::public_relay_url`); a box's card is signed
/// in this crate and `lasna` is a daemon with no library to call, so it is
/// spelled here too. The two must say the same words, and lasna's own test
/// is the pin.
pub(super) fn public_relay_url(name: &str, base: &str) -> Option<String> {
	let (scheme, rest) = base.split_once("://")?;
	if scheme.is_empty() || rest.is_empty() || rest.starts_with('/') {
		return None;
	}
	Some(format!("{scheme}://{name}.{rest}"))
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
		let card = CardKey::load(node_key)?;
		let fed =
			Arc::new(Fed::open(pool_root, Fed::root_public(root_pub)?)?.as_node(key.public()));
		let heads = Heads::new(pool_root, key.public())?;
		let node = Arc::new(Self {
			fed,
			pool_root: pool_root.to_path_buf(),
			key,
			card,
			reach: Cards::open(pool_root),
			heads,
			wire,
			peers: Default::default(),
			links: Default::default(),
			down: RwLock::new(Default::default()),
			stage_mode: AtomicBool::new(stage::on_in_env()),
			demotions: Default::default(),
			custody: OnceLock::new(),
			key_refused: AtomicBool::new(false),
			#[cfg(test)]
			connector: RwLock::new(None),
			#[cfg(test)]
			reach_override: RwLock::new(None),
			doc_applied: watch::channel(0).0,
			shutdown,
			started: pool::now_secs(),
		});
		// A doc takes force through exactly one door (`Fed::accept`), so that
		// door applies it: whichever caller delivered the doc — the wire's
		// `take_doc`, a ceremony on this very handle, a test — the enrolled
		// set, the owner binding and the pen follow it in the same breath.
		node.fed.on_accept({
			let node = Arc::downgrade(&node);
			move |doc| {
				if let Some(node) = node.upgrade() {
					node.enroll(doc);
				}
			}
		});
		// The doc in force at boot is a doc delivery like any other: it enrolls
		// the peers' keys *and* sets this box's pen. Going through `enroll`
		// rather than calling `Heads::enroll` directly is what keeps "the pen
		// comes from the doc" true on the one delivery nothing sent us.
		//
		// This call is also what lifts `pool::Pool::gc`'s boot-order fence:
		// with a doc on disk, the pool refuses to sweep until somebody has
		// applied it (`Pool::enroll`) — so a boot that reorders past this
		// point, or a wire that fails to open, pauses deletions instead of
		// reaping what the peers' heads still reach.
		if let Some(doc) = node.fed.doc() {
			node.enroll(&doc);
		}
		Ok(node)
	}

	/// Hands the dialers a way out of the process that isn't TCP. See the
	/// `connector` field.
	#[cfg(test)]
	pub(super) fn set_connector(&self, connector: super::transport::Connector) {
		*self.connector.wlock() = Some(connector);
	}

	/// Tells this box what its own reach card says — the address pair
	/// (`at`, `relay`) a test's moved box is at. See the `reach_override`
	/// field for why this is a per-node fact and not an environment variable.
	#[cfg(test)]
	pub(super) fn set_reach(&self, at: Vec<String>, relay: String) {
		*self.reach_override.wlock() = Some((at, relay));
	}

	/// This box's name in the doc in force — one quint, and the prefix of
	/// every id it mints.
	pub fn me(&self) -> Option<String> { self.fed.me() }

	pub fn doc(&self) -> Option<Arc<Doc>> { self.fed.doc() }

	/// Peers that have missed [`PEER_DOWN_SECS`] of beacons. Blob
	/// placement and the union's fanout read this to skip a peer the wire
	/// calls down — a 307 never points at one, and no cargo is sent to one.
	pub fn down(&self) -> Arc<BTreeSet<String>> { self.down.rlock().clone() }

	/// **The doc on disk, re-read** — what the beacon loop does every tick,
	/// so a doc another process wrote beside the pool (`talebox doc sign`,
	/// a checkout on a box whose node was down for the nudge) takes effect
	/// without a restart.
	///
	/// **The whole delivery**, not just the enrollment: a pen that moved on
	/// disk closes the moved sessions and demotes exactly as one off the
	/// wire does ([`Node::take_doc`]). A re-read that only enrolled left a
	/// CLI-signed flip's ex-owner acking writes for a beacon interval with
	/// nobody's socket dropped and nothing on the demotion ledger (FED-4a).
	/// The aftermath runs only when the epoch actually moved, so the
	/// every-tick re-read of an unchanged doc costs what it always did.
	pub(super) fn reread_doc(&self) {
		let was = self.fed.doc();
		let doc = match self.fed.reload() {
			Ok(Some(doc)) => doc,
			Ok(None) => return,
			Err(err) => {
				error!("[fed] The record on disk no longer verifies: {err}");
				return;
			},
		};
		self.enroll(&doc);
		if was.as_ref().map(|was| was.epoch) != Some(doc.epoch) {
			info!(
				"[fed] The record on disk moved to epoch {} (we held {}); applying it \
				 as a delivery.",
				doc.epoch,
				was.as_ref().map(|w| w.epoch).unwrap_or(0)
			);
			self.close_moved_sessions(was.as_deref(), &doc);
			self.demote(was.as_deref(), &doc);
		}
	}

	/// Trusts exactly the doc's enrolled keys for head verification
	/// ([`Heads::enroll_exactly`] — the doc in force, not the union of
	/// every doc ever seen), binds datasets to their owners, and sets the
	/// pen this box signs under. Idempotent, so re-applying it on every
	/// doc delivery costs nothing.
	pub(super) fn enroll(&self, doc: &Doc) {
		let (keys, overrides) = doc.owner_maps();
		self.heads.enroll_exactly(doc.enrolled());
		self.heads.bind_owners(keys.clone(), overrides.clone());
		// …and the pool's own `Heads`, which the services read through. One
		// enrolled set with two owners is one of them refusing a head the
		// other just accepted.
		if let Some(pool) = common::init::pool() {
			pool.enroll(doc.enrolled());
			pool.bind_owners(keys, overrides);
		}
		self.set_pen(doc);
		// …and tell the live sessions, so one held by a peer this doc no
		// longer names closes now rather than at its next handshake.
		self.doc_applied.send_modify(|n| *n = n.wrapping_add(1));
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
		if let Some(pool) = common::init::pool()
			&& pool.root() == self.pool_root
		{
			pool.heads().stage(owns);
		}
	}

	/// Elects shared-stage mode on this node.
	///
	/// A test hook, because the real switch is a process-wide environment
	/// variable and `cargo test` runs this binary's tests at once: setting
	/// [`common::stage::STAGE_VAR`] in one of them would make every
	/// neighbouring node a stage mid-assertion.
	#[cfg(test)]
	pub(super) fn elect_stage(&self, on: bool) {
		self.stage_mode.store(on, Ordering::Relaxed);
	}

	/// This node's high-waters, dataset → sequence. What a peer compares
	/// against instead of asking for a replay.
	///
	/// A `release_*` channel is the one exception, because it keeps no
	/// high-water to read: `Heads::accept_locked`'s channel arm returns
	/// before the write — a channel's rollback protection is the root-signed
	/// document inside its head, not a monotonic mark any carrier head could
	/// shove ([`pool::release::CHANNEL_PREFIX`]) — so its number is the newest
	/// head this box can believe, [`Heads::latest`]'s, the same one
	/// [`Heads::accept_next`] walks to hand the next publish its sequence. A
	/// channel with no head at all is absent, the silence the `> 0` filter
	/// already keeps. Asking [`Heads::high_water`] instead dropped a fresh
	/// channel out of the beacon (no `high.json` reads as 0) and, on a box
	/// that had run an older build, advertised the stale number still on
	/// disk — and since [`Node::heard`] only answers for the datasets a
	/// peer's beacon names, that is a channel whose heads never cross the
	/// wire.
	fn high_waters(&self) -> BTreeMap<String, u64> {
		use pool::release::is_channel_dataset;
		let heads = &self.heads;
		heads
			.datasets()
			.unwrap_or_default()
			.into_iter()
			.filter_map(|d| {
				let seq = if is_channel_dataset(&d) {
					heads.latest(&d).ok().flatten()?.head.seq
				} else {
					heads.high_water(&d).ok()?.seq
				};
				Some((d, seq))
			})
			.filter(|(_, seq)| *seq > 0)
			.collect()
	}

	/// This node, as of now.
	pub fn beacon(&self) -> Beacon {
		let name = self
			.me()
			.unwrap_or_else(|| Doc::node_name(&self.key.public()));
		let mut beacon = Beacon::now(name, self.fed.seen_epoch(), self.started);
		beacon.doc_digest = self
			.fed
			.signed()
			.ok()
			.flatten()
			.map(|s| s.digest())
			.unwrap_or_default();
		beacon.heads = self.high_waters();
		beacon.family_key = self.custody.get().map(Custody::key_id).unwrap_or_default();
		beacon.reach = self.reach_card();
		fit(beacon)
	}

	/// This box's own card, signed fresh: where `my_addrs()` says it is, the
	/// relay word, and now.
	///
	/// A refusal here is a warning and no card, never a beacon that can't be
	/// sent — a card is an improvement on the record's seed, and
	/// [`ReachCard::check`] already refuses what would not ride a beacon.
	///
	/// `pub(crate)` because [`crate::directory`]'s card publisher PUTs the
	/// very same card at the configured directories — the NAT/dead-seed
	/// repair's other half, the road back for a peer that never heard a
	/// beacon.
	pub(crate) fn reach_card(&self) -> Option<SignedReach> {
		let card = ReachCard {
			// Stamped by the pen, which cannot sign a card that names
			// another box.
			key: [0u8; 32],
			at: self.card_addrs(),
			relay: self.relay_word(),
			secs: pool::now_secs(),
		};
		match self.card.sign(&card) {
			Ok(signed) => Some(signed),
			Err(err) => {
				warn!("[fed] This box can't sign its own reach card: {err}");
				None
			},
		}
	}

	/// The addresses this box's card carries: `TALEBOX_ADDR` / the bound
	/// door ([`crate::first_boot::my_addrs`]), capped at
	/// [`ADDRS_MAX`] — a card is the box's own word and says less than the
	/// record's seed does, because it rides every beacon.
	fn card_addrs(&self) -> Vec<String> {
		#[cfg(test)]
		if let Some((at, _)) = self.reach_override.rlock().clone() {
			return at;
		}
		crate::first_boot::my_addrs()
			.into_iter()
			.take(ADDRS_MAX)
			.collect()
	}

	/// The relay word this box's card carries: the public base
	/// (`LASNA_RELAY_URL`) with this box's own name in front of its host —
	/// `https://losab.relay.example` from `losab` and
	/// `https://relay.example` — because the relay reads the device from the
	/// Host subdomain (`lasna`'s `decode_device_id_from_subdomain`).
	///
	/// The device leg owns the rule and its test pins the shape; the crate
	/// boundary between that daemon and this node is why it is spelled twice
	/// (see [`public_relay_url`]). Empty on a box with no base, and on a base
	/// that isn't `scheme://host...` — a card carries a road, never a guess.
	fn relay_word(&self) -> String {
		#[cfg(test)]
		if let Some((_, relay)) = self.reach_override.rlock().clone() {
			return relay;
		}
		let base = std::env::var("LASNA_RELAY_URL").unwrap_or_default();
		let base = base.trim();
		if base.is_empty() {
			return String::new();
		}
		public_relay_url(&Doc::node_name(&self.key.public()), base).unwrap_or_default()
	}

	/// This box's relay, when it has one: a road a peer may dial, counted by
	/// [`super::transport::should_dial`] the same way a record address is.
	pub fn relay(&self) -> Option<String> {
		let relay = self.relay_word();
		(!relay.is_empty()).then_some(relay)
	}

	/// The last card this box heard *for that name* — and only while the
	/// record in force still names the key it belongs to. Nothing evicts a
	/// card when a record drops its box; this read is what makes the drop
	/// effective (`docs/family_directory.md`, "The cache").
	pub fn reach_of(&self, name: &str) -> Option<SignedReach> {
		let key = self.doc()?.node(name).map(|entry| entry.key)?;
		self.reach.get(&key)
	}

	/// Records a peer's beacon and returns what to answer it with.
	///
	/// `from` is the name the handshake proved; `beacon.node` is what the
	/// peer *says*. They have to agree, or the beacon is nobody's: filed
	/// under the name it carries, a blind holder beaconing as a dead node
	/// would keep it out of the down set, count as a live peer for a flip's
	/// deliverability and as a reader for the release wave.
	pub(super) fn heard(&self, from: &str, beacon: &Beacon) -> Vec<Wire> {
		if beacon.node != from {
			warn!(
				"[fed] {from} sent a beacon in {}'s name. Ignored.",
				beacon.node
			);
			return vec![];
		}
		vreji::fed::log_beacon(beacon);
		let name = from.to_owned();
		{
			let mut peers = self.peers.wlock();
			peers.insert(name.clone(), Seen {
				beacon: beacon.clone(),
				at: pool::now_secs(),
				down_logged: false,
			});
		}

		// The card rides the beacon, and the handshake is what lets it be
		// believed: `from` is the proved name, the record maps it to a key,
		// and the card must verify under that key.
		if let Some(card) = &beacon.reach {
			self.hear_reach(&name, card);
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
		// An equal epoch with a different digest is a fork, resolved the same
		// way: the winner of the tiebreak hands its doc over.
		let ours = self.fed.signed().ok().flatten();
		if let Some(message) =
			fence_by_delivery(beacon.epoch, beacon.doc_digest, ours.as_ref())
		{
			// Seen, and not taken: the row that makes a peer stuck on an old
			// doc visible before somebody notices its writes are refused.
			vreji::fed::log_epoch(&name, beacon.epoch, self.fed.seen_epoch(), false);
			if beacon.epoch == self.fed.seen_epoch() {
				warn!(
					"[fed] {name} holds a different doc at our epoch {} \u{2014} a fork. \
					 Sending ours; the tiebreak picks the same winner on both sides.",
					beacon.epoch
				);
			} else {
				info!(
					"[fed] {name} is on doc epoch {} and we hold {} \u{2014} sending it.",
					beacon.epoch,
					self.fed.seen_epoch()
				);
			}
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

	/// Files a peer's reach card. The accept rule, in one place: the record
	/// in force must name `from`, the card must verify under the key it names
	/// for that box, and [`Cards::offer`] keeps it only when it is strictly
	/// newer than what is held.
	///
	/// A card from a box the record does not name is ignored, however well it
	/// verifies under itself — the record is the CA on this plane too. Names
	/// collide across families by construction, so the cache keys by the full
	/// 32 bytes and never by `from`.
	fn hear_reach(&self, from: &str, signed: &SignedReach) {
		let Some(key) = self.doc().and_then(|doc| doc.node(from).map(|e| e.key)) else {
			warn!(
				"[fed] {from} sent a reach card and the record in force doesn't name \
				 it. Ignored."
			);
			return;
		};
		if let Err(err) = signed.verify(&key) {
			warn!(
				"[fed] {from} sent a reach card that doesn't verify under the record's \
				 key: {err}"
			);
			return;
		}
		if self.reach.offer(key, signed) {
			debug!(
				"[fed] {from}'s reach card landed: {} address(es), relay {}, secs {}.",
				signed.card.at.len(),
				if signed.card.relay.is_empty() {
					"none"
				} else {
					"yes"
				},
				signed.card.secs
			);
		}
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
	pub(super) fn take_doc(&self, from: &str, signed: &SignedDoc) -> bool {
		let previous = self.fed.seen_epoch();
		// The doc in force *before* the swap. `Fed::accept` replaces it, and
		// the only thing that can say whether a pen moved is the pair.
		let was = self.fed.doc();
		match self.fed.accept(signed) {
			Ok(doc) => {
				vreji::fed::log_epoch(from, doc.epoch, previous, true);
				// `Fed::accept` already applied it (the `on_accept` hook runs
				// `enroll`), so from here it is only the flip's aftermath.
				info!(
					"[fed] {from} delivered record epoch {} (we held {previous}); \
					 {} node(s) enrolled.",
					doc.epoch,
					doc.boxes.len()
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
				warn!("[fed] Refused {from}'s record (epoch {epoch}): {err}");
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
	///   moving off `media` leaves every chunk socket alone.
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
			// `send_to` is `false` for a slepau this binary doesn't carry —
			// normal, and nothing to say about it.
			let sent = plane.send_to(service, ResourceMessage {
				close_all: true,
				..ResourceMessage::from(format!("{PEN_MOVED}/{dataset}").as_str())
			});
			if sent {
				info!(
					"[fed] '{dataset}' now belongs to {}; dropping {service}'s sessions so \
					 apps reconnect there.",
					now.owner_of(&dataset).unwrap_or("nobody in particular")
				);
			}
		}
	}

	/// A head off the wire. The same [`Heads::accept`] a local seal calls,
	/// so the high-water refusals are identical by construction rather than
	/// by a second implementation that agrees for now.
	///
	/// **And a head is an ack.** A head the owner signed says which ops its
	/// pen applied and how far it has sealed, so accepting one empties this
	/// box's held writes for that dataset with no round trip and no socket
	/// — [`crate::union::heard`], D3. Here rather than inside `accept`
	/// because `pool` cannot name a stage journal, and should not learn to.
	///
	/// **A channel head is judged first.** `accept` carrier-verifies a
	/// `release_*` head — any key will do, by design — so the one check
	/// that means anything is the root-signed document inside, and that is
	/// asked here, before the head touches the shelf ([`junk_channel_head`],
	/// POOL-2's accept-time half). What resolves and is wrong never lands;
	/// what hasn't resolved yet lands as pending, because a head rides
	/// ahead of its blobs and the want follows.
	pub(super) fn take_head(&self, from: &str, signed: &SignedHead) {
		let dataset = signed.head.dataset.clone();
		let seq = signed.head.seq;
		if let Some(why) = junk_channel_head(signed) {
			warn!("[fed] Refused {from}'s head for {dataset} at {seq}: {why}");
			return;
		}
		match self.heads.accept(signed) {
			Ok(()) => {
				debug!("[fed] {from}: {dataset} at {seq}");
				if let Some(doc) = self.doc() {
					crate::union::heard(&doc, signed);
				}
			},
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
	pub(super) fn sweep_down(&self) -> BTreeSet<String> {
		let now = pool::now_secs();
		let mut down = BTreeSet::new();
		let mut live = BTreeSet::new();
		let mut peers = self.peers.wlock();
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
			let mut slot = self.down.wlock();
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
			.rlock()
			.iter()
			.map(|(name, seen)| (name.clone(), seen.beacon.clone()))
			.collect()
	}
}

// ── the family key, over the wire ──────────────────────────────────

/// The pool's family key and the pen, as key delivery sees them.
///
/// `pool` is the process pool — a `&'static` in `serve.rs`, one a test
/// leaks for itself — and `pen` is where `root.k` would be. The box that
/// holds it signs the doc, and it is the one box that hands the household's
/// key out ([`Node::offer_key`]) and never takes one ([`Node::take_key`]).
pub struct Custody {
	pool: &'static Pool,
	pen: PathBuf,
}

impl Custody {
	pub fn new(pool: &'static Pool, pen: impl Into<PathBuf>) -> Self {
		Self {
			pool,
			pen: pen.into(),
		}
	}

	/// Read fresh, the way auth's ceremonies read it: a root key that
	/// arrives on a USB stick starts handing out the family key without a
	/// restart, and one taken away stops.
	fn holds_pen(&self) -> bool { self.pen.is_file() }

	/// [`Pool::family_key_id`], hex — what [`Node::beacon`] carries.
	fn key_id(&self) -> String { hex::encode(self.pool.family_key_id()) }
}

impl Node {
	/// Hands the wire the pool's family key and the pen — see [`Custody`].
	/// Once; a second call is ignored and logged, like
	/// [`Pool::set_placer`].
	pub fn set_custody(&self, custody: Custody) {
		if self.custody.set(custody).is_err() {
			warn!("[fed] This node already has custody of a pool; keeping the first.");
		}
	}

	/// **The pen hands out the household's key.** Answers a peer's beacon
	/// with the family key sealed to that peer when all of these hold: this
	/// box holds `root.k`, the doc in force makes `from` member or root
	/// tier, and the beacon says it seals under a different key. Nothing
	/// else re-sends and nothing is queued: a joiner is never on the wire at
	/// approval (it has no doc to dial with), so its first beacon is where
	/// the key actually lands, and a member that was off for the approval
	/// gets it the same way. Bounded by the peer's own beacon cadence, and
	/// a blind holder never matches, so no message is built for it.
	///
	/// `from` is the session's authenticated name, never `beacon.node`: the
	/// tier, and the key the message is sealed to, come from the doc's
	/// entry for the box that actually proved itself.
	pub(super) fn offer_key(&self, from: &str, beacon: &Beacon) -> Option<Wire> {
		if beacon.node != from || beacon.family_key.is_empty() {
			// Not its own beacon — `heard` refused it, and so does this — or
			// it didn't say: an older build, or a box with no pool.
			return None;
		}
		let custody = self.custody.get()?;
		if !custody.holds_pen() || beacon.family_key == custody.key_id() {
			return None;
		}
		let doc = self.doc()?;
		let entry = doc.node(from)?;
		if entry.tier() == Tier::Blind {
			return None;
		}
		let me = self.me()?;
		match SealedKey::seal(&self.key, &me, doc.epoch, entry.key, custody.pool) {
			Ok(sealed) => {
				info!(
					"[fed] {from} seals under a key that isn't the household's; sending it \
					 ours, sealed to its node key."
				);
				Some(Wire::Key(sealed))
			},
			Err(err) => {
				warn!("[fed] Couldn't seal the family key for {from}: {err}");
				None
			},
		}
	}

	/// A family key off the wire: the doc says who may hand one out, the
	/// signature says who did, and the pool decides what to do with it.
	///
	/// Only a **root-tier** sender. The doc's pen is the one box vouching
	/// for a member's tier, so it is the one box a member takes the
	/// household's key from; a member handing keys around would let one
	/// compromised box re-key a fresh joiner's estate. And a box holding the
	/// pen never takes one — it *is* the household's key. `true` is "in
	/// force now", answered with a beacon so the sender sees the new id
	/// without waiting a cycle. A refusal is one loud sentence and one
	/// `fed_key` record; the pen will keep offering, and the answer will not
	/// change until a human acts on the sentence.
	pub(super) fn take_key(&self, from: &str, key: &SealedKey) -> bool {
		let Some(doc) = self.doc() else {
			return false;
		};
		let Some(entry) = doc.node(from) else {
			warn!("[fed] {from} offered a family key but isn't in the doc in force. Ignored.");
			return false;
		};
		if entry.tier() != Tier::Root {
			warn!(
				"[fed] {from} offered a family key, but the doc doesn't make it root tier \
				 \u{2014} only the pen hands out the household's key. Ignored."
			);
			return false;
		}
		if let Err(err) = key.verify(&entry.key, &self.key.public()) {
			warn!("[fed] Refused a family key from {from}: {err}");
			return false;
		}
		let Some(custody) = self.custody.get() else {
			warn!(
				"[fed] {from} sent the family key, but there is no pool open here to take it."
			);
			return false;
		};
		if custody.holds_pen() {
			debug!(
				"[fed] {from} offered a family key; this box holds the pen and keeps its own."
			);
			return false;
		}
		match key.open(custody.pool) {
			Ok(Installed::Replaced) => {
				info!(
					"[fed] The household's family key arrived from {from}; sealing under it \
					 from now on. The key minted at first boot is kept beside it as \
					 family.k.retired."
				);
				vreji::fed::log_key(from, key.epoch, vreji::fed::KEY_TAKEN);
				true
			},
			Ok(Installed::Held) => {
				debug!("[fed] {from} sent the family key this box already holds.");
				vreji::fed::log_key(from, key.epoch, vreji::fed::KEY_HELD);
				true
			},
			Err(err) => {
				if !self.key_refused.swap(true, Ordering::Relaxed) {
					error!("[fed] {from} sent a family key this box won't take: {err}");
					vreji::fed::log_key(from, key.epoch, vreji::fed::KEY_REFUSED);
				} else {
					debug!("[fed] {from} sent a family key this box won't take (still): {err}");
				}
				false
			},
		}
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

// ── registers off pockets, as the gossip plane asks them ───────────

impl common::gossip::Gossip for Node {
	/// **A doc off a pocket is a doc off the wire.** Same accept, same
	/// fencing, same session-closing, same demotion — which is what lets a
	/// fence complete across any *path* of connections instead of assuming a
	/// direct signer→target edge (D5).
	fn take_doc(&self, from: &str, signed: &SignedDoc) -> bool {
		Node::take_doc(self, from, signed)
	}

	/// **A head off a pocket is a head off the wire.** [`Heads::accept`]
	/// refuses anything at or below the high-water, so a stale carrier can
	/// delay this news and never rewind it — and `union::heard` clears the
	/// stage journals it always cleared.
	fn take_head(&self, from: &str, signed: &SignedHead) -> bool {
		Node::take_head(self, from, signed);
		true
	}

	/// **The old owner's word, for a flip signed on this box** — auth's
	/// ceremony asks through here (FED-4b). A peer is dialed and has to
	/// beacon the new epoch back ([`super::transport::fence_owner`]:
	/// "sent" is not "took it"). When the old owner is this box, the doc
	/// takes force right here through [`Node::take_doc`] — the accept, the
	/// session close and the demotion a doc off the wire gets — rather than
	/// at the beacon loop's next re-read, twenty seconds of acked writes
	/// later.
	fn fence_owner<'a>(
		&'a self,
		name: &'a str,
		doc: &'a Doc,
		signed: &'a SignedDoc,
	) -> std::pin::Pin<
		Box<dyn std::future::Future<Output = Result<String, String>> + Send + 'a>,
	> {
		Box::pin(async move {
			if self.me().as_deref() == Some(name) {
				return if Node::take_doc(self, "this box's own ceremony", signed) {
					Ok(format!(
						"'{name}' is this box \u{2014} it took the doc here and is on epoch {}",
						self.fed.seen_epoch()
					))
				} else {
					Err(format!(
						"'{name}' is this box, and its node refused the doc \u{2014} the log \
						 says why"
					))
				};
			}
			super::transport::fence_owner(name, doc, signed, &self.key).await
		})
	}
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
/// `local` widens the candidate set past the doc's exception table: a
/// dataset this box actually holds heads for is one it may be serving right
/// now, and it need not be named in any record yet.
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
/// signable here: a name no effective `write` gives one box has no owner at
/// all, which is what the default config's bare `chunk` and `auth` are.
///
/// The candidate set is [`pens_moved`]'s, widened by
/// [`common::conf::SERVICES`]. That widening matters for one case: this
/// box's own dataset may have no `[datasets.*]` line and no head on disk
/// yet, and an allow-list built from those two alone would refuse a stage
/// its **first** seal of its **own** notes — failing closed on the one case
/// it was never meant to catch.
///
/// An allow-list all the same: a dataset nobody thought about is refused
/// rather than waved through, which on a stage costs a seal that waits for
/// the owner and never a second author of one dataset's history.
pub fn pens_held(doc: &Doc, me: &str, local: &[String]) -> BTreeSet<String> {
	let ours: Vec<String> = common::conf::SERVICES
		.iter()
		.map(|name| name.to_string())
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
/// `<pool>/demote/<new owner>/`, one [`client::journal::Journal`] per
/// owner, one file per user inside it.
///
/// The same on-disk shape a stage uses, because a returning corpse and a
/// returning stage are the same problem seen twice — `client::demote` says
/// so, and one format is one set of bugs.
pub const DEMOTE_DIR: &str = "demote";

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
	pub fn demotions(&self) -> Vec<Demotion> { self.demotions.rlock().clone() }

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
	/// calls [`client::journal::Journal::drain`] — which is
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
	/// Canon is [`crate::canon`]: the newest head the *new* owner signed,
	/// reassembled out of this box's own pool. Where that can't be read, it
	/// degrades to "I don't know" and the plan is the conflict copy it always
	/// was.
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
			let replayed = self.replay_owed(&to, &dataset);
			let demotion = Demotion {
				dataset,
				to,
				replayed,
			};
			info!("[fed] {demotion}");
			self.demotions.wlock().push(demotion);
		}
	}

	/// The tail this box owes `owner`, replayed through the journal that
	/// holds it. See [`Node::demote`] for why it is usually empty.
	///
	/// `dataset` is the pen that just moved, and it is what canon is read for.
	/// The journal is keyed by *owner* rather than by dataset — one flip can
	/// hand one node several pens — so this plans a possibly-mixed tail against
	/// the dataset that triggered it. It is the same widening
	/// [`Node::drain_stages`] names for the same reason, and it costs nothing
	/// until the tail exists at all: a resource canon has never heard of is
	/// "I don't know", which is what every entry in that directory gets today.
	fn replay_owed(&self, owner: &str, dataset: &str) -> Replayed {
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
		match Journal::open(&dir) {
			Ok(mut journal) => {
				drain_every_user(&mut journal, &format!("the tail owed {owner}"), dataset)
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
	/// [`client::journal::Journal`] records *whose* write an entry is and
	/// deliberately not *which owner it was taken for* — widening
	/// [`client::demote::Op`] would change a format four other things read.
	/// Draining a journal whose owner is still away costs a re-plan and
	/// changes nothing: [`client::demote::plan`] is pure, and an entry the
	/// owner has not answered stays queued.
	///
	/// **What this does, and what delivers it.** `drain` plans and re-queues
	/// against the stage's own journal, and nothing more — the writes leave
	/// this box in [`crate::union::deliver_stages`], which the same down-sweep
	/// calls next: one node-authenticated HTTP hop to the owner, whose pen
	/// answers each entry, and every answer that is an outcome is acked off
	/// the journal here. Plan, then move; the two are separate because only
	/// the first of them is safe to run against an owner that is still away.
	///
	/// **And it plans against the truth now.** Canon is [`crate::canon`] — the
	/// newest head the dataset's owner signed, reassembled out of this box's
	/// own pool — so a run the owner will take cleanly is forecast as the
	/// fast-forward it is, rather than as the copy every run used to be. Where
	/// there is no doc, no head or no bytes, it degrades to "I don't know" and
	/// the forecast is the pessimistic one it always was. The owner still
	/// decides, on both paths.
	pub(super) fn drain_stages(&self, peer: &str) -> Replayed {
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
				journal.carried_count()
			);
			let done = drain_every_user(
				&mut journal,
				&format!("{service}'s stage"),
				&common::conf::Conf::of(service).pool_dataset,
			);
			total.fast_forwards += done.fast_forwards;
			total.conflict_copies += done.conflict_copies;
			total.duplicates += done.duplicates;
			total.queued.extend(done.queued);
			total.renamed.extend(done.renamed);
		}
		total
	}
}

/// Every user's tail in one journal, replayed against `dataset`'s canon.
///
/// All three callers share this body rather than agreeing for now: a
/// returning corpse, a returning stage, and [`crate::union::deliver_held`]
/// planning a journal it is about to put on the wire differ only in *which*
/// journal they hand over, which is `client::demote`'s whole point.
///
/// **Canon is read once per journal and viewed per camper.**
/// [`crate::canon::of`] reassembles the owner's newest snapshot, which is
/// real work; doing it inside the loop would redo it per user for one
/// answer. [`CanonSnapshot::of`](client::demote::CanonSnapshot::of) is the
/// per-user half, and it is per-user
/// because an op id is 32 bits minted on a phone and an absorbed op is an
/// entry acked out of a queue — two campers colliding on one id must not
/// make one of their writes disappear.
///
/// Still idempotent, which is what makes the third caller safe: running it
/// once a tick against a journal whose owner is still away costs a re-plan
/// and changes nothing.
pub(crate) fn drain_every_user(
	journal: &mut Journal,
	what: &str,
	dataset: &str,
) -> Replayed {
	let mut total = Replayed::default();
	let canon = crate::canon::of(dataset);
	let users: Vec<String> = journal.users().into_iter().map(str::to_owned).collect();
	for user in users {
		match journal.drain(&user, &canon.of(&user)) {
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

/// Which carried slepau a dataset belongs to — its clients' fanout, and
/// (since [`crate::union`]) the intake a relayed entry for it lands in.
///
/// The name *is* the service's ([`common::conf::SERVICES`]), and anything
/// [`common::conf::service_of_dataset`] doesn't recognise is not a channel
/// this box has — answered there rather than guessed at, because guessing
/// would wake the wrong app's clients, and on the union plane it would hand
/// somebody's writes to the wrong pen. (It knows one dataset whose name
/// isn't its service's: `media` is kurji's, and stayed that way through the
/// rename.)
pub(crate) fn service_of(dataset: &str) -> Option<&'static str> {
	common::conf::service_of_dataset(dataset)
}

/// Trims a beacon's head map until the message fits the wire's ceiling.
///
/// The ceiling is load-bearing and does not bend for us: a node with
/// hundreds of datasets must still beacon, because a beacon that can't be
/// sent is a peer that looks dead. The busiest datasets are kept — a peer
/// is likeliest to be behind on those, and a dataset dropped here is
/// re-offered the moment the map shrinks or its head moves.
///
/// **Precedence: heads go first, and the card never.** A card is bounded at
/// 1 KiB by [`ReachCard::check`], so a legal one always fits beside zero
/// heads — the sign-time refusal is what makes that true, exactly as
/// `SignedDoc::fits_the_wire` does for records. A beacon without its heads
/// is late; a beacon without its card is a box nobody can dial after it
/// moves.
pub(super) fn fit(mut beacon: Beacon) -> Beacon {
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

// ── the peer reach-card cache ──────────────────────────────────────────

/// Where the cards live under the pool's federation folder: one JSON file
/// per box, named by the full 64-hex node key. The pool's `fed/` sibling
/// (`doc.json`, `epoch.json`) is where this box keeps its wire state, so the
/// address book lives beside the record it can never outrank.
const REACH_DIR: &str = "reach";

/// How many peer cards are kept. A card is ≤1 KiB, and one is only ever
/// taken for a key the record in force names, so the live set is a family's
/// own size; the cap bounds the files left by boxes the record has since
/// dropped, which nothing evicts on the drop (`docs/family_directory.md`).
pub(super) const MAX_CARDS: usize = 256;

/// **The last card heard from each box**, keyed by the full 32-byte node
/// key — never by its two-byte name, which collides across families by
/// construction. Persisted at `<pool>/fed/reach/<hex key>.json` as the
/// [`SignedReach`] JSON, `.part`-then-rename, so an address learned before
/// a restart still repairs the first dial after it.
///
/// Only [`Node::hear_reach`] offers cards, and it verifies first; the
/// consult ([`Node::reach_of`]) re-reads the record in force, so a key the
/// record dropped stops matching with no eviction here.
pub(super) struct Cards {
	folder: PathBuf,
	held: RwLock<BTreeMap<[u8; 32], SignedReach>>,
}

impl Cards {
	/// Reads what a previous run heard. A file that doesn't parse, isn't
	/// named by a key, or doesn't verify under the key it is named by is
	/// warned about and skipped — the same answer a corrupt record gets.
	pub(super) fn open(pool_root: &Path) -> Self {
		let folder = pool_root.join(FED_DIR).join(REACH_DIR);
		let mut held = BTreeMap::new();
		if let Ok(entries) = fs::read_dir(&folder) {
			for entry in entries.flatten() {
				let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
					continue;
				};
				let Some(key) = card_file_key(&name) else {
					continue;
				};
				let path = entry.path();
				let card = match fs::read_to_string(&path)
					.ok()
					.and_then(|text| serde_json::from_str::<SignedReach>(&text).ok())
				{
					Some(card) => card,
					None => {
						warn!("[fed] {} isn't a reach card; ignoring it", path.display());
						continue;
					},
				};
				if let Err(err) = card.verify(&key) {
					warn!(
						"[fed] {} doesn't verify under the key it is filed by: {err}",
						path.display()
					);
					continue;
				}
				held.insert(key, card);
			}
		}
		if held.len() > MAX_CARDS {
			// Newest kept, so the cap never drops the card a peer needs next
			// — and the rest's files go with them, so the folder itself is
			// bounded rather than just what this boot happens to read.
			let mut cards: Vec<([u8; 32], SignedReach)> = held.into_iter().collect();
			cards.sort_by_key(|(_, card)| std::cmp::Reverse(card.card.secs));
			for (key, _) in &cards[MAX_CARDS..] {
				let _ = fs::remove_file(folder.join(format!("{}.json", hex::encode(key))));
			}
			cards.truncate(MAX_CARDS);
			held = cards.into_iter().collect();
		}
		Self {
			folder,
			held: RwLock::new(held),
		}
	}

	/// The card held for `key`, if any.
	pub(super) fn get(&self, key: &[u8; 32]) -> Option<SignedReach> {
		self.held.rlock().get(key).cloned()
	}

	/// Stores a card if it is **strictly newer** than the one held for that
	/// key — the whole freshness rule, since nothing expires a card and the
	/// consult is what bounds its damage. `true` means it landed in memory;
	/// a failed write is a warning, because a card that lives one boot is
	/// still a card.
	pub(super) fn offer(&self, key: [u8; 32], signed: &SignedReach) -> bool {
		let mut held = self.held.wlock();
		if held
			.get(&key)
			.is_some_and(|old| old.card.secs >= signed.card.secs)
		{
			return false;
		}
		if !held.contains_key(&key) && held.len() >= MAX_CARDS {
			// At the cap: the stalest card goes, so the newest always fit.
			if let Some(oldest) = held
				.iter()
				.min_by_key(|(_, card)| card.card.secs)
				.map(|(key, _)| *key)
			{
				held.remove(&oldest);
				let _ = fs::remove_file(self.path_of(&oldest));
			}
		}
		held.insert(key, signed.clone());
		if let Err(err) = self.persist(key, signed) {
			warn!(
				"[fed] Couldn't write {}'s reach card: {err}",
				hex::encode(key)
			);
		}
		true
	}

	/// `.part`-then-rename, the pattern every small file here uses: a torn
	/// card is an address half-written, which is worse than no address.
	fn persist(&self, key: [u8; 32], signed: &SignedReach) -> Result<(), Error> {
		let path = self.path_of(&key);
		let text = serde_json::to_string_pretty(signed)
			.map_err(|err| Error::internal(format!("a reach card didn't serialize: {err}")))?;
		fs::create_dir_all(&self.folder)
			.map_err(|err| Error::internal(format!("{:?}: {err}", self.folder)))?;
		let part = part_of(&path);
		if let Err(err) = fs::write(&part, text) {
			let _ = fs::remove_file(&part);
			return Err(Error::internal(format!("{part:?}: {err}")));
		}
		fs::rename(&part, &path).map_err(|err| {
			let _ = fs::remove_file(&part);
			Error::internal(format!("{path:?}: {err}"))
		})
	}

	fn path_of(&self, key: &[u8; 32]) -> PathBuf {
		self.folder.join(format!("{}.json", hex::encode(key)))
	}
}

/// A card file's name as the key it is filed under: 64 lowercase hex and
/// `.json`, and nothing else — the same shape [`crate::directory`] keeps a
/// family under.
fn card_file_key(name: &str) -> Option<[u8; 32]> {
	let text = name.strip_suffix(".json")?;
	if text.len() != 64
		|| !text
			.bytes()
			.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
	{
		return None;
	}
	let mut key = [0u8; 32];
	hex::decode_to_slice(text, &mut key).ok()?;
	Some(key)
}

/// Why a channel head off the wire must not land, or `None` for one that
/// may — the accept-time half of POOL-2, [`pool::release::Channel::vet`]
/// asked against this box's pool and its `release.pub`.
///
/// Only a `release_*` head is judged; an owner head is verified by
/// `accept` against the enrolled set, which is the real check for it. A
/// box with no pool or no `release.pub` has nothing to judge by and lets
/// the head through to what `accept` and GC make of it — GC skips and
/// eventually forgets a carrier head it can't follow, so nothing a
/// stranger carries can wedge anything here either way.
fn junk_channel_head(signed: &SignedHead) -> Option<PoolError> {
	use pool::{
		K_RELEASE_PUB,
		release::{CHANNEL_PREFIX, Carried, Channel, root_public},
	};
	let name = signed.head.dataset.strip_prefix(CHANNEL_PREFIX)?;
	let pool = common::init::pool()?;
	let root = root_public(Path::new(K_RELEASE_PUB.as_str())).ok()?;
	let channel = match Channel::open(pool, root, name) {
		Ok(channel) => channel,
		Err(err) => return Some(err),
	};
	match channel.vet(signed) {
		Carried::Release(_) | Carried::Pending(_) => None,
		Carried::Junk(err) => Some(err),
	}
}

/// The wire this box runs, read from its environment.
///
/// `Ok(None)` is the ordinary answer on most boxes and is never a fault: no
/// pool means no node key and no `fed/` to open, which is a box that hasn't
/// been through first boot. An `Err` is a box that *has* a pool but whose
/// keys or doc can't be read — worth saying out loud, and `serve.rs` still
/// boots, because refusing to serve a family over a peer plane would turn a
/// file permission into an outage. Solo only if no doc was ever in force
/// here, though (`Fed::held_a_doc`): a box that held one boots *fenced* —
/// writes refused with the reason, and sessions refused too, because the
/// record is the session CA (`auth::session`) — until the doc is readable
/// again.
pub fn open(shutdown: watch::Receiver<()>) -> PoolResult<Option<Arc<Node>>> {
	let Some(pool) = common::init::pool() else {
		return Ok(None);
	};
	let node = Node::at(
		pool.root(),
		Path::new(pool::K_ROOT_PUB.as_str()),
		Path::new(pool::K_NODE.as_str()),
		WireHandle::new(),
		shutdown,
	)?;
	node.set_custody(Custody::new(pool, Path::new(pool::K_ROOT.as_str())));
	Ok(Some(node))
}

/// Dispatch. Returns what to answer on this connection and nothing else —
/// there is deliberately no way from here to put a message on another peer's
/// link, which is what makes "terminal" a property of the code rather than a
/// rule somebody has to remember.
pub(super) fn inbound(node: &Node, from: &str, text: &str) -> Vec<Wire> {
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
		Wire::Beacon(beacon) => {
			// Keyed by the authenticated `from`, never by what the beacon
			// claims (FED-5) …
			let mut out = node.heard(from, &beacon);
			// …and, from the pen, the household's key for a member whose
			// beacon says it seals under something else. On this connection,
			// to this peer: the beacon is the retry.
			out.extend(node.offer_key(from, &beacon));
			out
		},
		Wire::Key(key) => {
			// The receipt is a beacon carrying the new key id, so the pen
			// sees it landed without waiting a cycle — and stops offering.
			match node.take_key(from, &key) {
				true => vec![Wire::Beacon(node.beacon())],
				false => vec![],
			}
		},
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
