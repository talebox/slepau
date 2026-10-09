//! **The ceremonies.** Five screens in auth's admin, and the one doc
//! signature behind each.
//!
//! ```text
//! join     a blank box becomes a box        → epoch+1, at the offered tier
//! flip     a dataset changes owner          → epoch+1, or a refusal
//! pin      a box keeps extra copies         → epoch+1, no pen moves
//! address  where peers dial this box        → epoch+1, this box's own `at`
//! handover another box may sign the record  → epoch+1, and a key you carry
//! ```
//!
//! The mechanism is entirely [`common::federation`]; this module is thin on
//! purpose, and the thing it adds is *refusals a family can read*. The same
//! ceremonies exist on the command line (`talebox doc sign`), and the two
//! faces sign the same bytes with the same key — a click here is not a
//! lighter-weight kind of signature, it is the signature.
//!
//! ## Nothing here moves a pen by itself
//!
//! Ownership flips are ceremonies, never reactions. There is no code path
//! in this module that a timer, a health check or a missed beacon can
//! reach: every function that reaches [`Fed::sign`] is called from an
//! endpoint a person clicked, and [`Ceremony::flip`] refuses outright when
//! it cannot fence the node losing the pen.
//!
//! ## What this module deliberately does not do
//!
//! - **Deliver the doc.** [`Ceremony::sign`] hands the signed envelope to
//!   [`WireHandle::push_doc`] and that is the whole seam: until the
//!   transport in the `talebox` bin subscribes, the call reports "nobody
//!   listening" and peers take the doc as a file. One call site.
//! - **Carry keys by hand.** The doc says which tier a node is, and the one
//!   key that tier needs beyond the doc — `family.k` — leaves this box the
//!   way the doc does: on the wire, sealed to the new node's key
//!   ([`Ceremony::offer_family_key`], gated on the tier the *signed* doc
//!   records), and re-sent by the `talebox` bin's wire task to any member
//!   whose beacon shows it hasn't landed. `root.pub` rode the invite;
//!   `root.k` never travels. [`Approved::keys`] says all three on the
//!   screen, so nobody has to remember which.
//! - **Drop client sessions.** A flip closes the moved dataset's client
//!   sockets so apps reconnect to the new owner, and that is deliberately
//!   not here: auth holds no client sockets for chunk's dataset and does not
//!   know which members were reading it. It happens at **doc receipt in the
//!   node carrying the dataset** — `talebox`'s `fed::Node::take_doc`, which
//!   diffs the old doc's ownership against the new one and broadcasts a
//!   session close on exactly the affected service's fanout. Every node
//!   works that diff out for itself from the doc it accepted, so the close
//!   never crosses the wire; putting it here would mean auth guessing at
//!   chunk's reader set, and guessing wrong quietly.

use std::{
	collections::BTreeSet,
	path::{Path, PathBuf},
	sync::Arc,
};

use axum::{Json, response::IntoResponse};
use common::{
	error::Kind,
	federation::{BoxEntry, DOC_FORMAT, Doc, Fed, SignedDoc, Tier, Write},
	gossip::Gossip,
	utils::DbError,
	wire::{SealedKey, Wire, WireHandle, WireKey},
};
use hyper::StatusCode;
use log::{debug, warn};
use pool::{
	Pool, PoolError, PoolResult, head::Heads, release::RootKey, seal::read_key32,
};
use serde::{Deserialize, Deserializer, Serialize};

use crate::db::node::Join;

// ── refusals ───────────────────────────────────────────────────────────

/// Why a ceremony didn't happen, in a sentence a family can act on.
///
/// A ceremony page that can't say what stopped it is a page that gets
/// clicked again, harder. Every refusal carries what was attempted, what is
/// true right now, and the next thing to do about it; the screens render
/// all three verbatim rather than inventing their own wording, which is how
/// the CLI's refusals and the admin's stay one story.
#[derive(Serialize, Clone, Debug)]
pub struct Refused {
	pub what: &'static str,
	pub why: String,
	pub hint: String,
	#[serde(skip)]
	pub status: StatusCode,
}

impl Refused {
	pub fn new(what: &'static str, why: impl Into<String>) -> Self {
		Self {
			what,
			why: why.into(),
			hint: String::new(),
			status: StatusCode::CONFLICT,
		}
	}
	pub fn hint(mut self, hint: impl Into<String>) -> Self {
		self.hint = hint.into();
		self
	}
	/// Override the status code. `new` defaults to 409 Conflict, which is
	/// right for most ceremony refusals; the one that isn't is "no doc yet"
	/// on the public `GET /fed/doc` door (`/auth/fed/doc` on the box's front
	/// door), where a joining box polling before its approval has landed
	/// should see 404, not 409.
	pub fn status(mut self, status: StatusCode) -> Self {
		self.status = status;
		self
	}
}

impl IntoResponse for Refused {
	/// **409 Conflict**, the same answer `common::fenced::Fenced` gives, and
	/// for the same reason: the request was well formed and the world's
	/// state is what says no. A 500 would send somebody reading logs for a
	/// bug that isn't there.
	fn into_response(self) -> axum::response::Response {
		(self.status, Json(self)).into_response()
	}
}

impl From<DbError> for Refused {
	/// On a ceremony door, **403 means "not you"** and nothing else.
	///
	/// `DbError`'s own response collapses everything that isn't a `Custom`
	/// into a 403, which is right for auth's CRUD and wrong here: an invite
	/// that has already been redeemed answering 403 reads as a permission
	/// problem, and sends somebody to check their account instead of the
	/// link. So the two states a human confuses — "you may not" and "it
	/// isn't there" — are kept apart.
	fn from(v: DbError) -> Self {
		let status = match v.kind() {
			Kind::Refused => StatusCode::FORBIDDEN,
			Kind::NotFound => StatusCode::NOT_FOUND,
			// Everything else a ceremony can hit is the world's state, not
			// the caller's: a name already held, an invite already redeemed,
			// a doc that moved. 409, as above.
			_ => StatusCode::CONFLICT,
		};
		Self {
			what: "ceremony",
			why: v.body(),
			hint: String::new(),
			status,
		}
	}
}

impl From<PoolError> for Refused {
	fn from(v: PoolError) -> Self { Self::new("the record", v.to_string()) }
}

// ── the handle ─────────────────────────────────────────────────────────

/// This box's end of the record: the record in force, the root key that can
/// sign the next one, and the wire that would carry it.
///
/// Always present as an axum extension, even on a box that has no
/// federation at all, so the screens get [`Ceremony::view`]'s explanation
/// instead of a blank page and a 404.
pub struct Ceremony {
	fed: Option<Arc<Fed>>,
	/// The family root's *secret*. Read at every signature rather than held,
	/// so a key that arrives on a USB stick starts working without a restart
	/// — and a key that is taken away stops.
	root_secret: PathBuf,
	/// Why there is no federation here, when there isn't.
	unfederated: String,
	wire: WireHandle,
	/// Peers whose beacon is current, pinned for a test. Production reads
	/// [`common::node::Plane::live_peers`] at every flip instead, because
	/// liveness is a fact about right now and a value carried here would be
	/// a fact about process start.
	live: Option<BTreeSet<String>>,
	/// The node that hands a doc to the box losing a pen and waits for its
	/// word, pinned for a test. Production asks the plane's
	/// ([`common::node::Plane::gossip`]) at every flip — the very node whose
	/// `take_doc` a doc off the wire goes through.
	fencer: Option<Arc<dyn Gossip>>,
	/// The process pool — where the family key lives — and this box's node
	/// key on disk, for [`Ceremony::offer_family_key`]. `None` and empty on
	/// a box with no pool (the standalone `auth` binary, most tests): a
	/// join still signs, and the wire task's beacon retry is what delivers.
	pool: Option<&'static Pool>,
	node_key: PathBuf,
}

impl Ceremony {
	/// This box's ceremony state, off the process pool and the box's own
	/// `<home>/root.pub`.
	///
	/// **One `Fed` per box.** In the `talebox` bin the node's own is on the
	/// plane, and a ceremony signs through it: `Fed::sign` accepts what it
	/// signed, and the node's `on_accept` hook enrolls the new box in the
	/// same breath. A second `Fed` over the same folder — what this opened
	/// before FED-11 — was correct on disk (the `flock` serializes the two)
	/// and twenty seconds stale in the node, which noticed the file had
	/// moved on its next re-read: a wire that formed a beacon interval late,
	/// and a first approval whose family key missed the joiner's first
	/// beacons. A box that booted fenced keeps its own explanation, and the
	/// standalone `auth` binary has no plane to share.
	pub fn open() -> Self {
		let Some(pool) = common::init::pool() else {
			return Self::unfederated();
		};
		let shared = common::node::Plane::current()
			.and_then(common::node::Plane::fed)
			.filter(|fed| fed.why_closed().is_none())
			.cloned();
		match shared {
			Some(fed) => Self::sharing(fed, &common::home::file("root.k")),
			None => Self::at(
				pool.root(),
				&common::home::file("root.pub"),
				&common::home::file("root.k"),
				pool.node_public(),
			),
		}
		.with_keys(pool, &common::home::file("node.k"))
	}

	/// A ceremony over a [`Fed`] somebody else holds too — the node's.
	fn sharing(fed: Arc<Fed>, root_secret: &Path) -> Self {
		Self {
			fed: Some(fed),
			root_secret: root_secret.to_path_buf(),
			unfederated: String::new(),
			wire: WireHandle::new(),
			live: None,
			fencer: None,
			pool: None,
			node_key: PathBuf::new(),
		}
	}

	/// [`Ceremony::open`] with its paths spelled out — what tests use, and
	/// what a box with a hand-placed pool would use.
	pub fn at(
		pool_root: &Path,
		root_public: &Path,
		root_secret: &Path,
		node_pk: [u8; 32],
	) -> Self {
		let root = match read_key32(root_public) {
			Ok(Some(v)) => v,
			_ => {
				return Self::none(
					"This box has no family root key yet, so it couldn't tell your \
					 family's doc from a stranger's. First boot writes one, and joining \
					 a family hands one over.",
				);
			},
		};
		match Fed::open(pool_root, root) {
			Ok(fed) => Self::sharing(Arc::new(fed.as_node(node_pk)), root_secret),
			Err(err) => Self::none(format!("The record here doesn't read: {err}")),
		}
	}

	/// **A ceremony with nothing behind it**: no pool, so nowhere for a
	/// family to live yet. [`Ceremony::open`] hands this back on a box that
	/// has no pool, and a test whose [`AppState`](crate::serve::AppState)
	/// only cares about the roster builds one — same handle, same
	/// explanation, one copy of the sentence.
	pub(crate) fn unfederated() -> Self {
		Self::none("This box has no pool open, so there's nowhere for a family to live yet.")
	}

	fn none(why: impl Into<String>) -> Self {
		Self {
			fed: None,
			root_secret: PathBuf::new(),
			unfederated: why.into(),
			wire: WireHandle::new(),
			live: None,
			fencer: None,
			pool: None,
			node_key: PathBuf::new(),
		}
	}

	/// **The seam.** Hands this box's ceremonies the wire the `talebox` bin
	/// drains, so a signed doc reaches the peers on the same click that
	/// signs it. Without it, [`Ceremony::sign`] reports "nobody listening"
	/// and every flip needs an explicit death attestation, which is the
	/// correct behaviour for a box that genuinely cannot reach anybody.
	pub fn with_wire(mut self, wire: WireHandle) -> Self {
		self.wire = wire;
		self
	}

	/// **The other seam.** The pool whose family key a join hands over, and
	/// the node key that signs the envelope — [`Ceremony::open`] passes the
	/// process pool and `<home>/node.k`; a test leaks a pool of its own.
	/// Without it an approval signs and sends the doc, and the key waits for
	/// the wire task's beacon retry, which is where it lands in practice
	/// anyway.
	pub fn with_keys(mut self, pool: &'static Pool, node_key: &Path) -> Self {
		self.pool = Some(pool);
		self.node_key = node_key.to_path_buf();
		self
	}

	/// Pins the answer to "who is up", for the tests that are about what a
	/// flip does with it rather than about where it comes from.
	pub fn with_live(mut self, live: BTreeSet<String>) -> Self {
		self.live = Some(live);
		self
	}

	/// Pins the node that fences a flip's old owner, for the tests that are
	/// about what a flip does with its word rather than about the dial.
	pub fn with_fencer(mut self, fencer: Arc<dyn Gossip>) -> Self {
		self.fencer = Some(fencer);
		self
	}

	pub fn doc(&self) -> Option<Arc<Doc>> { self.fed.as_ref().and_then(|f| f.doc()) }
	pub fn me(&self) -> Option<String> { self.fed.as_ref().and_then(|f| f.me()) }
	/// The signed envelope on disk — what the wire re-sends to a stale peer
	/// and what a joining box fetches over HTTP to get its first doc. `None`
	/// when this box has no doc (a federation of zero) or no federation at all.
	pub fn signed(&self) -> PoolResult<Option<SignedDoc>> {
		match &self.fed {
			Some(fed) => fed.signed(),
			None => Ok(None),
		}
	}
	/// Is the root secret on this box? The one thing that decides whether a
	/// ceremony button does anything at all.
	pub fn holds_root(&self) -> bool { self.root_secret.is_file() }

	/// **Will a signed doc leave this box?** Not "is a peer draining the wire
	/// this second": at the first approval of a fresh household nobody is —
	/// the box being approved has no doc to dial with until that signature
	/// reaches it — and answering *no* there told every new family to copy
	/// `doc.json` by hand (FED-11). A transport on this box, and a road in
	/// the doc between it and at least one peer ([`Doc::wire_between`]), is
	/// what makes a wire. Whether a given peer is up right now is
	/// [`Ceremony::live_peers`].
	pub fn wired(&self) -> bool {
		self.has_transport()
			&& match (self.doc(), self.me()) {
				(Some(doc), Some(me)) => doc.boxes.keys().any(|peer| doc.wire_between(&me, peer)),
				_ => false,
			}
	}

	/// Is there anything on this box that carries a doc to a peer at all? A
	/// session draining the wire now, or the node that dials — its
	/// [`Gossip`] on the plane, the very thing [`Ceremony::fence`] hands a
	/// doc through. `false` is the standalone `auth` binary, where peers take
	/// the doc as a file.
	fn has_transport(&self) -> bool {
		self.wire.is_wired()
			|| self.fencer.is_some()
			|| common::node::Plane::current()
				.and_then(common::node::Plane::gossip)
				.is_some()
	}

	/// **Which peers have said anything lately.**
	///
	/// `None` means nobody has counted, which is not the same as nobody
	/// being up — a box whose wire nobody drains has no beacons to go on,
	/// and answering "everyone is dead" there would refuse every flip on
	/// evidence that was never gathered.
	///
	/// The transport publishes this onto [`common::node::Plane`] on every
	/// sweep. It is read *fresh at every flip* rather than held, for the same
	/// reason the root secret is: a peer that dropped off two minutes ago has
	/// to change the answer without a restart.
	fn live_peers(&self) -> Option<BTreeSet<String>> {
		if let Some(pinned) = &self.live {
			return Some(pinned.clone());
		}
		common::node::Plane::current()
			.and_then(|plane| plane.live_peers())
			.map(|set| (*set).clone())
	}

	fn fed(&self) -> Result<&Arc<Fed>, Refused> {
		self.fed.as_ref().ok_or_else(|| {
			Refused::new("this box's federation", self.unfederated.clone()).hint(
				"Run `talebox doc init` on the box that holds the family root key, or \
				 finish the join ceremony that hands this one its doc.",
			)
		})
	}

	fn in_force(&self) -> Result<Arc<Doc>, Refused> {
		let fed = self.fed()?;
		fed.doc().ok_or_else(|| {
			Refused::new(
				"the record",
				"There is no record in force on this box, so there is nothing to amend.",
			)
			.hint(
				"`talebox doc init` writes the first one \u{2014} epoch 1, this box, root tier.",
			)
		})
	}

	/// The root secret, read fresh.
	///
	/// A missing one is not a misconfiguration, it is the federation
	/// working: exactly one box holds the pen, and the refusal says which,
	/// so nobody goes hunting for a bug instead of walking to the other
	/// machine.
	fn root_key(&self) -> Result<RootKey, Refused> {
		match RootKey::load(&self.root_secret) {
			Ok(Some(key)) => Ok(key),
			Ok(None) => Err(
				Refused::new(
					"signing the record",
					format!(
						"This box has no family root key at {:?}, so it cannot sign. That \
						 is the design: the record decides who is in the federation, so \
						 exactly one box holds the pen.",
						self.root_secret
					),
				)
				.hint(match self.root_nodes() {
					names if names.is_empty() => "This record names no root-tier box at all, \
					                              which means the key that signed it is off \
					                              this federation \u{2014} in a recovery kit, \
					                              most likely."
						.to_string(),
					names => format!("Do this on {}.", names.join(", ")),
				}),
			),
			Err(err) => Err(err.into()),
		}
	}

	/// **The boxes this doc says may sign**, by name.
	///
	/// The front desk's "signing happens on `lusab`" nuance: an admin who
	/// walks into a ceremony that refuses learned something the queue could
	/// have told them on the row.
	pub fn signers(&self) -> Vec<String> {
		let Some(doc) = self.doc() else { return vec![] };
		doc
			.boxes
			.iter()
			.filter(|(_, e)| e.tier() == Tier::Root)
			.map(|(name, _)| name.to_owned())
			.collect()
	}

	/// The same names, dressed with an address — who to walk to.
	fn root_nodes(&self) -> Vec<String> {
		let Some(doc) = self.doc() else { return vec![] };
		self
			.signers()
			.into_iter()
			.map(|name| match doc.node(&name).and_then(|e| e.at.first()) {
				Some(addr) => format!("{name} ({addr})"),
				None => name,
			})
			.collect()
	}

	/// Signs the next doc, accepts it here, hands it to the wire.
	///
	/// [`Fed::sign`] is the only thing in the tree that bumps an epoch, and
	/// it accepts what it signed before returning — so this box is fenced by
	/// its own signature before the request that caused it has finished.
	fn sign(&self, doc: &Doc) -> Result<u64, Refused> {
		let fed = self.fed()?;
		let key = self.root_key()?;
		let signed = fed.sign(&key, doc)?;
		let epoch = signed.parse()?.epoch;
		// The wire's one call site. `false` means nothing is draining it
		// yet, which is a fact about this box and not a failure of the
		// ceremony: the record is signed, on disk, and in force locally.
		self.wire.push_doc(signed);
		Ok(epoch)
	}

	// ── a. the join ceremony ─────────────────────────────────────────────

	/// Everything a pasteable invite needs beyond its secret.
	pub fn invite_facts(&self) -> Result<InviteFacts, Refused> {
		let doc = self.in_force()?;
		let me = self.me();
		let addrs = me
			.as_deref()
			.and_then(|me| doc.node(me))
			.map(|e| e.at.clone())
			.unwrap_or_default();
		Ok(InviteFacts {
			root: hex::encode(self.fed()?.root()),
			node: me.unwrap_or_default(),
			addrs,
			epoch: doc.epoch,
		})
	}

	/// **The click is the record signature.** Epoch+1, the new box at the tier
	/// its invite offered, its own household and address from the join, and
	/// nothing else moved.
	///
	/// The caps map straight onto the record: `Tier::Root` writes `root`,
	/// `Tier::Blind` writes `blind`, a member writes neither, and the grant's
	/// `mobile` rides as itself. The two booleans are one enum, so a blind box
	/// can never be written as root — and [`Doc::check`] would refuse the
	/// pair a fourth time if it somehow were.
	pub fn approve(&self, join: &Join) -> Result<Approved, Refused> {
		let doc = self.in_force()?;
		let mut next = (*doc).clone();

		if let Some((name, _)) = next.node_by_key(&join.node_pk) {
			return Err(Refused::new(
				"approving a join",
				format!(
					"That box key is already enrolled as '{name}'. Approving it twice \
					 would be two names for one box."
				),
			));
		}
		if next.boxes.contains_key(&join.name) {
			return Err(Refused::new(
				"approving a join",
				format!(
					"'{}' is already a box in this record with a different key. A box name \
					 is the first quint of every id it mints, so two boxes cannot share \
					 one.",
					join.name
				),
			));
		}

		// The box's own word, or the invite's suggestion when an older joiner
		// posted none. An empty answer here would be a record `check` refuses
		// *after* the click, so it is refused before the click has a signature
		// to fail on.
		let household = join.household();
		if household.is_empty() {
			return Err(Refused::new(
				"approving a join",
				format!(
					"'{}' didn't say which household it lives in, and the invite \
					 didn't suggest one. Ask the box to join again with \
					 `POOL_HOUSEHOLD` set, or mint a fresh invite that names one.",
					join.name
				),
			));
		}

		next.boxes.insert(join.name.clone(), BoxEntry {
			key: join.node_pk,
			household: household.to_owned(),
			share: join.grant.weight,
			at: join.addrs.clone(),
			root: join.grant.tier == Tier::Root,
			blind: join.grant.tier == Tier::Blind,
			mobile: join.grant.mobile,
			// Pins are a separate ceremony, and a separate screen. A join
			// that also placed data would be two decisions on one click.
			pin: vec![],
		});

		let epoch = self.sign(&next)?;
		// The key, by the tier the *signed* record records — never the grant the
		// screen showed. For a blind holder no message is built at all.
		self.offer_family_key(&join.name);
		let (delivered, why) = self.road_to(&join.name);
		Ok(Approved {
			node: join.name.clone(),
			tier: join.grant.tier,
			household: household.to_owned(),
			epoch,
			delivered,
			why,
			keys: keys_for(join.grant.tier),
		})
	}

	/// **How the record, and everything behind it, reaches a box just
	/// enrolled** — the sentence the approval screen prints, and the bool
	/// beside it.
	///
	/// The new box takes *this* doc at the door it is knocking on either way.
	/// What is at stake is everything after it — beacons, heads, the family
	/// key — all of which ride a wire, and a wire needs a transport here and
	/// an address on one side or the other. Said in one sentence, never
	/// silently: a household with no address anywhere used to look enrolled
	/// and stay dark until an operator signed one in by hand (FED-11).
	fn road_to(&self, name: &str) -> (bool, String) {
		if !self.has_transport() {
			return (
				false,
				format!(
					"No wire on this box, so the new record hasn't left it. '{name}' takes \
					 it at the door it's knocking on; the other boxes need \
					 <pool>/fed/doc.json copied over, or `talebox doc push` once a wire \
					 is up."
				),
			);
		}
		let listed = |who: Option<&str>| -> Option<String> {
			let doc = self.doc()?;
			doc.node(who?)?.at.first().cloned()
		};
		let mine = listed(self.me().as_deref());
		let theirs = listed(Some(name));
		match (mine, theirs) {
			(Some(addr), _) => (
				true,
				format!(
					"'{name}' takes this record at the door it's knocking on, then dials \
					 this box at {addr} \u{2014} the family key and everything after ride that \
					 wire."
				),
			),
			(None, Some(addr)) => (
				true,
				format!(
					"'{name}' takes this record at the door it's knocking on. This box has \
					 no address of its own, so it dials '{name}' at {addr} \u{2014} the family \
					 key and everything after ride that wire."
				),
			),
			(None, None) => (
				false,
				format!(
					"This box has no address yet, and neither does '{name}' \u{2014} the wire \
					 can't form until one is signed in. '{name}' still takes this record \
					 at the door it's knocking on, but nothing rides after it: no beacons, \
					 no heads, not the family key."
				),
			),
		}
	}

	/// **The family key leaves with the doc.** Right after a signature, the
	/// household's key is sealed to the new node's key and handed to the
	/// wire — if, and only if, the doc now in force records that node as
	/// member or root tier. The doc is the authority, never the grant a
	/// screen displayed: a blind holder is structurally unable to receive
	/// the key because no message is ever built for it.
	///
	/// `true` is "on the wire". A joiner is rarely there to take it — it
	/// has no doc to dial with until this very signature reaches it — so
	/// the send that lands in practice is the wire task's answer to its
	/// first beacon (`talebox`'s `fed::Node::offer_key`), which reads the
	/// same doc and seals the same key. This one is for the box that is
	/// already connected. The refusal cases are logged, never raised: the
	/// signature happened, and the beacon retry does not depend on this.
	fn offer_family_key(&self, name: &str) -> bool {
		let Ok(doc) = self.in_force() else {
			return false;
		};
		let Some(entry) = doc.node(name) else {
			return false;
		};
		if entry.tier() == Tier::Blind {
			return false;
		}
		let (Some(pool), Some(me)) = (self.pool, self.me()) else {
			debug!(
				"[fed] No pool or name on this box, so the family key waits for the wire task."
			);
			return false;
		};
		let key = match WireKey::load(&self.node_key) {
			Ok(key) => key,
			Err(err) => {
				warn!("[fed] Can't sign the family key for {name}: {err}");
				return false;
			},
		};
		match SealedKey::seal(&key, &me, doc.epoch, entry.key, pool) {
			Ok(sealed) => self.wire.send(Wire::Key(sealed)),
			Err(err) => {
				warn!("[fed] Couldn't seal the family key for {name}: {err}");
				false
			},
		}
	}

	// ── b. the flip ──────────────────────────────────────────────────────

	/// **Test-only: gives a dataset a pen to move.** After the clean strip a
	/// name says nothing — ownership is the record's `write` — and a fresh
	/// record owns no bare dataset, so a flip has nothing to move until one
	/// was written. Tests seed it here, through this box's own `Fed`, so the
	/// record in memory and the record on disk stay one record.
	#[cfg(test)]
	pub(crate) fn seed_owner(&self, dataset: &str, owner: &str) -> Result<(), Refused> {
		let doc = self.in_force()?;
		let mut next = (*doc).clone();
		next.datasets.entry(dataset.to_owned()).or_default().write =
			Some(Write::Boxes(vec![owner.to_owned()]));
		// `Fed::sign` and not `Ceremony::sign`: seeding is fixture setup, not
		// a ceremony, so it wakes no wire and reports no delivery.
		self.fed()?.sign(&self.root_key()?, &next)?;
		Ok(())
	}

	/// Moves a pen: writes a `[datasets.*]` `write` naming the new owner and
	/// signs epoch+1. A flip back is another write, not a deletion — a bare
	/// name has no default owner to fall back to.
	///
	/// `dry_run` answers "what would this do" without signing, which is what
	/// the screen shows before the button is live. Same code path, so the
	/// preview and the act cannot drift.
	///
	/// **The order is the ceremony**, and it reads backwards from every
	/// other click here on purpose. [`Fed::sign`] signs *and accepts*,
	/// which is right for a join or a pin — the box fences itself by its
	/// own signature — and wrong for a flip: a doc the old owner never read
	/// must leave no trace, or the next push hands the peers a pen move
	/// nobody confirmed. So epoch+1 is minted by hand, carried to the node
	/// losing the pen through [`Gossip::fence_owner`], and accepted here —
	/// **from the base it was planned on** ([`Fed::accept_from_base`]), so an
	/// approval that took the epoch meanwhile refuses this flip rather than
	/// meeting it at the tiebreak — and so pushed to everybody else, the new
	/// owner included, only once that node has said it read it. `dead` is
	/// the one path that dials nobody: a human attested there is nobody to
	/// ask. Before FED-4b the signed doc went out as a broadcast the wire is
	/// allowed to drop, and the new owner opened on it whether or not the
	/// old one ever saw it.
	pub async fn flip(
		&self,
		dataset: &str,
		to: &str,
		dead: bool,
		dry_run: bool,
	) -> Result<FlipPlan, Refused> {
		let doc = self.in_force()?;
		Heads::check_name(dataset).map_err(Refused::from)?;

		let Some(taking) = doc.node(to) else {
			return Err(
				Refused::new(
					"the flip",
					format!("'{to}' is not a node in this doc, so it cannot hold a pen."),
				)
				.hint("Enrol it first \u{2014} the join ceremony is the other screen."),
			);
		};
		// Serving means unsealing, and a blind holder has no key to unseal
		// with. An owner that cannot read its own dataset is a dataset nobody
		// can write and nobody can serve — said here, before the signature,
		// rather than discovered as a dead dataset at epoch+1.
		if !taking.serves() {
			return Err(
				Refused::new(
					"the flip",
					format!(
						"'{to}' is a {} \u{2014} it holds ciphertext and has no key to unseal \
						 it with, so it cannot be an owner. Owning means serving reads and \
						 taking writes in plaintext.",
						taking.tier().as_str()
					),
				)
				.hint(
					"Give it the member tier first, or pick a node that already has it. \
					 A blind holder is a place to keep copies, not a place to write.",
				),
			);
		}
		let Some(from) = doc.owner_of(dataset).map(|v| v.to_owned()) else {
			return Err(Refused::new(
				"the flip",
				format!(
					"'{dataset}' has no owner in this doc, so there is no pen to move. \
					 Only a dataset whose `write` names exactly one box has one; a `member` \
					 write names nobody in particular and is local everywhere."
				),
			));
		};
		if from == to {
			return Err(Refused::new(
				"the flip",
				format!("'{to}' already holds '{dataset}'. Nothing to do."),
			));
		}

		let deliverable = self.deliverable(&doc, &from);
		if !deliverable.ok && !dead && !dry_run {
			return Err(Refused::new("the flip", deliverable.why.clone()).hint(
				"A flip the old owner never reads is two pens on one page. Either make \
					 it deliverable, or attest that the box is dead \u{2014} flipping away \
					 from a corpse can't split a brain that isn't there, and flipping away \
					 from a box that was merely asleep is what ex-owner demotion replay \
					 exists to clean up afterwards.",
			));
		}

		// The pen moves by its one spelling: the dataset gains a `write`
		// naming the box that now holds it.
		let mut next = (*doc).clone();
		next.datasets.entry(dataset.to_owned()).or_default().write =
			Some(Write::Boxes(vec![to.to_owned()]));

		if dry_run {
			return Ok(FlipPlan {
				dataset: dataset.to_owned(),
				from,
				to: to.to_owned(),
				deliverable,
				dead,
				signed: false,
				epoch: doc.epoch,
				fenced: String::new(),
			});
		}

		// `Fed::sign`'s prelude, by hand, because this one must not accept
		// what it signs until the fence lands. Minted from the doc this flip
		// was planned on — and refused before a single dial if that has
		// already moved: fifteen seconds fencing a doc that is stale on
		// arrival is fifteen seconds for nothing.
		let fed = self.fed()?;
		let key = self.root_key()?;
		let base = doc.epoch;
		let seen = fed.seen_epoch();
		if seen != base {
			return Err(
				Refused::new(
					"the flip",
					format!(
						"The record moved to epoch {seen} while this flip was being \
						 planned (it started from epoch {base}). Nothing was signed."
					),
				)
				.hint("Start again from the doc in force."),
			);
		}
		next.format = DOC_FORMAT;
		next.epoch = base + 1;
		let signed = SignedDoc::sign(&key, &next)?;

		// A corpse has nobody to confirm: attested dead, the old owner is not
		// dialed at all — not dialed-and-ignored, which cost fifteen seconds
		// an address before the human's word was taken.
		let fenced = if dead {
			format!(
				"'{from}' is attested dead, so it was not dialed \u{2014} taken on a human's \
				 word"
			)
		} else {
			match self.fence(&from, &next, &signed).await {
				Ok(word) => word,
				Err(why) => {
					// Nothing was written and nothing is kept: `signed` goes out of
					// scope here, `fed` was never told about it, and the doc on disk
					// is the one that was in force when this request started.
					return Err(
						Refused::new(
							"the flip",
							format!(
								"'{from}' never confirmed the doc that takes its pen \u{2014} {why}. \
								 Nothing was signed into force."
							),
						)
						.hint(
							"A flip the old owner never reads is two pens on one page. Bring \
							 it back and try again, or attest that the box is dead \u{2014} flipping \
							 away from a corpse can't split a brain that isn't there.",
						),
					);
				},
			}
		};
		// The old owner has read it, or was attested dead: it takes force
		// here — **from the base this flip was planned on** (FED-9 × FED-4b).
		// An approval that landed while '{from}' was confirming signed this
		// same epoch; taken by epoch alone the two met at the tiebreak, which
		// either dropped that enrollment or refused this flip after the old
		// owner had already taken it. Refused here instead, the approval
		// stands, and the sentence says what the old owner is holding.
		if let Err(err) = fed.accept_from_base(&signed, base) {
			return Err(match err {
				PoolError::Refused(why) => Refused::new(
					"the flip",
					if dead {
						format!("{why} Nothing was signed into force.")
					} else {
						format!(
							"{why} '{from}' confirmed a doc that never took force here \u{2014} \
							 nothing was signed into force."
						)
					},
				)
				.hint(if dead {
					"Start again from the doc in force.".to_owned()
				} else {
					format!(
						"Sign the flip again from the doc in force: the next epoch replaces \
						 the one '{from}' took, everywhere."
					)
				}),
				other => other.into(),
			});
		}
		// Everybody else — the new owner included — hears it now.
		self.wire.push_doc(signed);
		Ok(FlipPlan {
			dataset: dataset.to_owned(),
			from,
			to: to.to_owned(),
			deliverable,
			dead,
			signed: true,
			epoch: next.epoch,
			fenced,
		})
	}

	/// **The fence, as the old owner's own word.** Through the node this
	/// box has — the plane's, or one pinned for a test — which dials a peer
	/// and waits for it to beacon the new epoch back, and takes the doc
	/// in-process when the old owner is this very box. Without a node at
	/// all (the standalone `auth` binary, a test with nothing pinned) this
	/// box's own doc is the one in force here, so accepting it fences this
	/// box; anybody else cannot be told, and the answer says so.
	async fn fence(
		&self,
		from: &str,
		doc: &Doc,
		signed: &SignedDoc,
	) -> Result<String, String> {
		let fencer = self
			.fencer
			.clone()
			.or_else(|| common::node::Plane::current().and_then(common::node::Plane::gossip));
		match fencer {
			Some(node) => node.fence_owner(from, doc, signed).await,
			None if self.me().as_deref() == Some(from) => Ok(format!(
				"'{from}' is this box \u{2014} accepting the doc here fences it"
			)),
			None => Err("this box has no node to hand the doc over with".into()),
		}
	}

	/// **Can the new doc reach the node losing the pen?**
	///
	/// This is the whole safety of a flip: an ex-owner stops writing the
	/// moment it reads the doc (`common::fenced`), so a flip it never reads
	/// is two pens on one page and a split brain nobody notices until the
	/// journals meet. Four questions, in order, and every one of them has to
	/// answer yes:
	///
	/// 1. Is the ex-owner *this* box? Then [`Fed::sign`] fences it before the
	///    request returns — no delivery required, and this is the common case
	///    (checking your own dataset out to another box before a trip).
	/// 2. Is there a transport on this box at all ([`Ceremony::has_transport`])?
	/// 3. Does the doc name an address to reach the ex-owner at?
	/// 4. **Has that box said anything lately?**
	///
	/// The fourth one is the difference between a screen that is honest and a
	/// screen that is merely cautious. A doc address for a box that has been
	/// off for a week satisfies the first three and is exactly the flip that
	/// manufactures two pens: the push goes out, nothing takes it, and the
	/// page says "delivered". Per-peer liveness comes off the beacons the
	/// transport already counts and publishes onto
	/// [`common::node::Plane`]; a box where nothing publishes it has no
	/// evidence either way, and "no evidence" must not become "dead" — see
	/// [`Ceremony::live_peers`].
	fn deliverable(&self, doc: &Doc, from: &str) -> Deliverable {
		let no = |why: String| Deliverable { ok: false, why };
		if self.me().as_deref() == Some(from) {
			return Deliverable {
				ok: true,
				why: format!(
					"'{from}' is this box. The node here takes the doc before this page \
					 reloads."
				),
			};
		}
		if !self.has_transport() {
			return no(format!(
				"This box has no wire to any peer, so it cannot deliver the new doc to \
				 '{from}'. Until it reads one, '{from}' keeps writing."
			));
		}
		if doc.node(from).map(|e| e.at.len()).unwrap_or(0) == 0 {
			return no(format!(
				"The doc lists no address for '{from}', so this box cannot hand it the \
				 doc that takes its pen away \u{2014} it would have to dial us, and it has \
				 no reason to."
			));
		}
		if let Some(live) = self.live_peers() {
			if !live.contains(from) {
				return no(format!(
					"'{from}' has an address in the doc but has not beaconed lately, so \
					 there is nobody there to hand it to. An address is where a box \
					 would answer, not evidence that it does."
				));
			}
			return Deliverable {
				ok: true,
				why: format!(
					"'{from}' is beaconing and the doc names an address for it, so the \
					 new doc reaches it and fences it."
				),
			};
		}
		Deliverable {
			ok: true,
			why: format!(
				"The wire is up and the doc names an address for '{from}'. Nothing on \
				 this box counts beacons, so this is not a claim that '{from}' answered \
				 one."
			),
		}
	}

	// ── c. the pins ──────────────────────────────────────────────────────

	/// Rewrites one box's pins and signs.
	///
	/// Pins are a placement line, not a ceremony — they move bytes and never
	/// a pen — but they live in the record, so writing one is still epoch+1 and
	/// still needs the root key. Which is exactly why this grew a `dry_run`
	/// like its siblings: a save that signs an epoch with no plan, no confirm
	/// and no map was the one click in the family that outran its own
	/// consequences (docs/ui/auth.md, "Pins — the laggard").
	pub fn set_pins(
		&self,
		node: &str,
		pins: Vec<String>,
		dry_run: bool,
	) -> Result<PinPlan, Refused> {
		let doc = self.in_force()?;
		let Some(entry) = doc.boxes.get(node) else {
			return Err(Refused::new(
				"pinning",
				format!("'{node}' is not a box in this record."),
			));
		};
		for pin in &pins {
			Heads::check_name(pin).map_err(Refused::from)?;
		}

		// The diff is by dataset: closure is implied now, so the same name is
		// the same pin.
		let before: BTreeSet<&str> = entry.pin.iter().map(String::as_str).collect();
		let after: BTreeSet<&str> = pins.iter().map(String::as_str).collect();
		let dropping: Vec<String> = entry
			.pin
			.iter()
			.filter(|p| !after.contains(p.as_str()))
			.cloned()
			.collect();
		let (adding, keeping): (Vec<String>, Vec<String>) = pins
			.iter()
			.cloned()
			.partition(|p| !before.contains(p.as_str()));
		let changed = !adding.is_empty() || !dropping.is_empty();

		let mut next = (*doc).clone();
		if let Some(entry) = next.boxes.get_mut(node) {
			entry.pin = pins;
		}
		let view =
			|pins: &[String]| -> Vec<PinView> { pins.iter().map(|p| PinView::of(p)).collect() };
		let plan = PinPlan {
			node: node.to_owned(),
			changed,
			adding: view(&adding),
			dropping: view(&dropping),
			keeping: view(&keeping),
			signed: false,
			epoch: doc.epoch,
		};
		if dry_run {
			return Ok(plan);
		}
		Ok(PinPlan {
			signed: true,
			epoch: self.sign(&next)?,
			..plan
		})
	}

	// ── e. this box's own address ────────────────────────────────────────

	/// **The click is the record signature.** Epoch+1, this box's own `at`
	/// rewritten to the addresses a keeper typed, and nothing else moved.
	///
	/// The record is where every peer learns where this box is — its entry is
	/// the invite's `addrs`, the `DocView`'s `nodes[].addrs`, the dial plan's
	/// seed. An address that changes in the world changes here or nowhere:
	/// `TALEBOX_ADDR` is what this box said about itself at boot, not a second
	/// truth. Nothing is re-sent by hand — [`Ceremony::sign`] accepts the new
	/// record here and every connected peer takes it off the wire.
	///
	/// **Idempotent on purpose.** The same `at` twice is `changed: false` and
	/// no signature, because an address that didn't move is not a new epoch
	/// for every peer to re-fetch. A `dry_run` answers exactly what a real
	/// call would do — the refusals and all — and signs nothing.
	pub fn set_address(&self, typed: &str, dry_run: bool) -> Result<AddressPlan, Refused> {
		let doc = self.in_force()?;
		// The pen, named, before anything else: a super on a box that holds no
		// root secret runs the people, not the record, and this says where the
		// pen is rather than signing nothing.
		self.root_key()?;
		let me = self.me().ok_or_else(|| {
			Refused::new(
				"signing this box's address",
				"This box holds the pen but the record doesn't name it as a box \u{2014} \
				 the recovery-kit shape, which signs for others and has no entry of \
				 its own to move.",
			)
			.hint(
				"Move the address from the box the record names \u{2014} the family page's \
				 node list says which one that is.",
			)
		})?;
		let before = doc
			.node(&me)
			.map(|entry| entry.at.clone())
			.unwrap_or_default();
		// The record's own `at` reader, in one place: a bare `host:port` gets
		// the scheme, an entry that still isn't a `Target` is refused by name
		// (`client::family::parse_at`).
		let after = client::family::parse_at(typed).map_err(|why| {
			Refused::new("signing this box's address", why).hint(
				"An address reads like https://north.example or 192.168.1.5:4000, and a \
				 comma-separated few is fine. The box adds the scheme when none is given.",
			)
		})?;
		let changed = after != before;
		let mut next = (*doc).clone();
		if let Some(entry) = next.boxes.get_mut(&me) {
			entry.at = after.clone();
		}
		// **Never sign a record the record's own reader would refuse.** The
		// one rule this can break is the one-dialable-box rule, and the
		// refusal is that rule's own sentence — this box is a box, so emptying
		// its entry when it is the last dialable one signs away the family's
		// only door.
		next.check().map_err(|err| {
			Refused::new("signing this box's address", err.to_string()).hint(
				"'No address' is refused when it would leave the family with no box \
				 anyone can dial: give this box one, or make another box dialable first.",
			)
		})?;
		let plan = AddressPlan {
			node: me,
			before,
			after,
			changed,
			signed: false,
			epoch: doc.epoch,
		};
		if dry_run || !changed {
			return Ok(plan);
		}
		Ok(AddressPlan {
			signed: true,
			epoch: self.sign(&next)?,
			..plan
		})
	}

	// ── d. the root hand-over ────────────────────────────────────────────

	/// **Writes "that box may sign", and sends nothing.**
	///
	/// The one ceremony whose *whole point* is the half it cannot do. A
	/// signature here amends the doc; `root.k` — the thing that actually
	/// lets a box sign — never travels, so the human carries it from the
	/// recovery kit, in person, and until they do the doc names a signer
	/// that cannot sign. [`HandoverPlan::owed`] is that gap, on the screen
	/// instead of in somebody's memory.
	///
	/// Ceremony-shaped rather than a generic cap editor, and for a reason: a
	/// `PATCH /fed/nodes/{name}/caps` lets a client write states nobody
	/// vetted — a blind holder straight to root, the last signer demoted to
	/// nothing. The four rules below are the vetting, and they only exist if
	/// the shape of the request cannot express their violation:
	///
	/// 1. **Only member-tier takers.** Root implies member ([`NodeEntry::tier`]),
	///    so promoting a blind holder writes a signer with no family key — a
	///    state nobody wants and no screen offers.
	/// 2. **Already a signer is nothing to do**, not a second signature.
	/// 3. **`keep_signing` is the dangerous path**, named as what it does.
	///    Two boxes that can both sign epoch+1 are two constitutions with
	///    valid signatures on them — the same shape as [`Ceremony::flip`]'s
	///    split brain, and it needs the same deliberate flag.
	/// 4. **The last signer cannot step down.** There is always at least
	///    one, the way there is always at least one super admin. The request
	///    shape enforces it: a taker is required, so a hand-over is one
	///    signer before and one after — there is no "step down" without
	///    somebody to step down *to*.
	///
	/// `dry_run` answers "what would this do" without signing, same as the
	/// flip, so the preview and the act cannot drift.
	pub fn handover(
		&self,
		to: &str,
		keep_signing: bool,
		dry_run: bool,
	) -> Result<HandoverPlan, Refused> {
		let doc = self.in_force()?;
		let signers: Vec<String> = doc
			.boxes
			.iter()
			.filter(|(_, e)| e.tier() == Tier::Root)
			.map(|(name, _)| name.clone())
			.collect();

		if to.trim().is_empty() {
			return Err(
				Refused::new(
					"handing over the root key",
					"No box was named to hand it to. A hand-over needs a taker — there \
					 is always at least one signer, so stepping down on its own is not \
					 a thing this doc can say.",
				)
				.hint("Pick a member-tier box to take it."),
			);
		}
		let Some(taker) = doc.node(to) else {
			return Err(
				Refused::new(
					"handing over the root key",
					format!("'{to}' is not a node in this doc, so it cannot sign it."),
				)
				.hint("Enrol it first — the join ceremony is the other screen."),
			);
		};
		if taker.tier() == Tier::Root {
			return Err(Refused::new(
				"handing over the root key",
				format!(
					"'{to}' is already a signer in this doc. Nothing to do here — if it \
					 has never been handed the secret, that is a walk, not a signature."
				),
			));
		}
		if !taker.serves() {
			return Err(
				Refused::new(
					"handing over the root key",
					format!(
						"'{to}' is a {} — it holds ciphertext and no key to open it. Signing \
						 for the family means holding the family key too, so this would \
						 write a signer that can't read what it signs about.",
						taker.tier().as_str()
					),
				)
				.hint(
					"Nobody hands the pen to a box that joined five minutes ago. A taker \
					 is a member that has been one for a while.",
				),
			);
		}

		// Who stops signing: the root-tier node this box *is*. A box holding
		// the secret out of a recovery kit is not named as a signer, so it has
		// nothing to step down from — said here rather than silently signing a
		// doc with two signers when the admin asked for one.
		let me = self.me().unwrap_or_default();
		let stepping_down = !keep_signing && signers.contains(&me);
		if !keep_signing && !stepping_down {
			return Err(
				Refused::new(
					"handing over the root key",
					format!(
						"This box isn't named as a signer in this doc — it holds the root \
						 key from a recovery kit. There is nothing here to step down from, \
						 so this would add '{to}' beside {}.",
						if signers.is_empty() {
							"nobody".to_owned()
						} else {
							signers.join(", ")
						}
					),
				)
				.hint(
					"Hand it over from the box that signs today, or say plainly that you \
					 are adding a second signer.",
				),
			);
		}

		let mut next = (*doc).clone();
		if let Some(entry) = next.boxes.get_mut(to) {
			// Root implies member; nothing else to say.
			entry.root = true;
		}
		if stepping_down && let Some(entry) = next.boxes.get_mut(&me) {
			// It stays a member: the family key does not come back either.
			entry.root = false;
		}
		let after: Vec<String> = next
			.boxes
			.iter()
			.filter(|(_, e)| e.tier() == Tier::Root)
			.map(|(name, _)| name.clone())
			.collect();
		// Rule 4, as an invariant rather than a comment. Unreachable by
		// construction — the taker always gains root — and cheap enough that a
		// future edit cannot quietly make it reachable.
		if after.is_empty() {
			return Err(Refused::new(
				"handing over the root key",
				"This would leave the family with nobody who can sign its document, \
				 which is the one state it cannot recover from on its own.",
			));
		}

		let epoch = if dry_run {
			doc.epoch
		} else {
			self.sign(&next)?
		};
		Ok(HandoverPlan {
			to: to.to_owned(),
			from: if stepping_down { me } else { String::new() },
			stepping_down,
			split: after.len() > 1,
			signers_before: signers,
			signers_after: after,
			owed: root_carry(),
			signed: !dry_run,
			epoch,
		})
	}

	// ── what the screens read ────────────────────────────────────────────

	/// The doc in force, shaped for a page rather than for a parser.
	/// Every dataset name a ceremony may name — see [`DocView::known`].
	///
	/// The heads first, because a pool holding something the doc never
	/// predicted (a dataset from a chapter that is gone) is still a dataset
	/// somebody may need to move a pen for; then the spine's own names,
	/// because a box that has not sealed its media yet still has media to
	/// place. Names are bare — which box holds a pen is the record's `write`,
	/// never something a name says — and [`NOT_A_PEN`] is filtered because a
	/// pen on a box's own choices means nothing. Deduplicated and sorted, so
	/// two answers to the same screen list the same options in the same
	/// order.
	fn known(&self) -> Vec<String> {
		let mut out: BTreeSet<String> = self
			.pool
			.and_then(|pool| pool.datasets().ok())
			.unwrap_or_default()
			.into_iter()
			.collect();
		out.extend(common::conf::SEALS.iter().map(|s| (*s).to_owned()));
		out.retain(|d| d != NOT_A_PEN);
		out.into_iter().collect()
	}

	pub fn view(&self) -> DocView {
		let Some(fed) = &self.fed else {
			return DocView {
				why: self.unfederated.clone(),
				..Default::default()
			};
		};
		let Some(doc) = fed.doc() else {
			return DocView {
				root: hex::encode(fed.root()),
				holds_root: self.holds_root(),
				why: "This box knows its family's root key, but no record has \
				      ever arrived. Everything lives here for now, and that works fine."
					.into(),
				..Default::default()
			};
		};
		let me = self.me().unwrap_or_default();
		DocView {
			federated: true,
			why: String::new(),
			epoch: doc.epoch,
			root: hex::encode(fed.root()),
			me: me.clone(),
			my_tier: fed
				.my_tier()
				.map(|t| t.as_str().to_owned())
				.unwrap_or_default(),
			holds_root: self.holds_root(),
			wired: self.wired(),
			copies: doc.dataset_defaults.blobs.wanted(&doc.placement_nodes()),
			// A count means households, always.
			spread: "households".to_owned(),
			// The DB's, not the doc's — `get_doc` fills them in.
			people: 0,
			waiting: 0,
			members: vec![],
			nodes: doc
				.boxes
				.iter()
				.map(|(name, entry)| NodeView {
					name: name.clone(),
					node_pk: hex::encode(entry.key),
					tier: entry.tier().as_str().to_owned(),
					household: entry.household.clone(),
					weight: entry.share,
					addrs: entry.at.clone(),
					mobile: entry.is_mobile(),
					serves: entry.serves(),
					is_me: *name == me,
					pins: entry.pin.iter().map(|p| PinView::of(p)).collect(),
				})
				.collect(),
			known: self.known(),
			datasets: doc
				.datasets
				.keys()
				.filter_map(|dataset| {
					// The old owner table showed exactly the datasets whose write
					// named a box; a member/root default names none.
					let owner = match doc.policy_for(dataset).write {
						Write::Boxes(names) if names.len() == 1 => names[0].clone(),
						_ => return None,
					};
					Some(DatasetView {
						dataset: dataset.clone(),
						owner,
					})
				})
				.collect(),
		}
	}
}

// ── views ──────────────────────────────────────────────────────────────

#[derive(Serialize, Default)]
pub struct DocView {
	/// Is there a doc in force at all? `false` is not an error — it is a
	/// box that hasn't joined a federation, which behaves exactly as it did
	/// before there were any.
	pub federated: bool,
	/// Why not, when not.
	pub why: String,
	pub epoch: u64,
	/// The federation's root public key, hex — the fingerprint an invite
	/// carries and a joining box pins.
	pub root: String,
	pub me: String,
	pub my_tier: String,
	pub holds_root: bool,
	/// [`Ceremony::wired`]: a transport here and a road in the doc to at
	/// least one peer — not whether anybody is connected this second.
	pub wired: bool,
	pub copies: usize,
	pub spread: String,
	/// How many people are in this family, and how many boxes are waiting on
	/// a human. Not the doc's — the DB's, so [`Ceremony::view`] leaves them at
	/// zero and the endpoint fills them in.
	///
	/// They live here so that "who is in this family" is **one** request. The
	/// home island's family line and the panel's own header both used to ask
	/// three doors for one sentence, which on a box rate-limiting 2/s per IP
	/// is a 429 waiting for a slow phone.
	pub people: usize,
	pub waiting: usize,
	/// …and who they are. The family strip draws faces and names, not a
	/// count, and a face per request is a budget the home island doesn't
	/// have (auth answers 2/s per IP). Filled by the endpoint, like the
	/// counts above; empty on a box whose caller never asked the DB.
	pub members: Vec<crate::db::stats::Person>,
	pub nodes: Vec<NodeView>,
	/// Ownership *exceptions* only. An empty list is the healthy case:
	/// nodes own what they mint.
	pub datasets: Vec<DatasetView>,
	/// **Every dataset name this federation could mean** — what the flip and
	/// pin screens offer to pick from, sorted.
	///
	/// [`Self::datasets`] is the wrong list for a picker and right for what
	/// it is: exceptions, the "pens moved" table. A screen built from it
	/// would offer nothing on a healthy box. So this one is the union of
	/// what the pool has actually sealed and what the spine makes possible —
	/// every dataset name in [`common::conf::SEALS`], bare — which is exactly
	/// the set a flip or a pin can name without `PinView::of` calling it
	/// incomplete.
	///
	/// The box's own choices (`knobs`) are left out: a pen on another box's
	/// settings means nothing, so offering to move one is offering a mistake.
	pub known: Vec<String>,
}

/// The one dataset the pickers never offer: a box's own turned settings.
const NOT_A_PEN: &str = "knobs";

#[derive(Serialize)]
pub struct NodeView {
	pub name: String,
	pub node_pk: String,
	pub tier: String,
	pub household: String,
	pub weight: u32,
	pub addrs: Vec<String>,
	pub mobile: bool,
	/// Can it hand a browser plaintext? A blind holder can't, by key
	/// possession and not by policy.
	pub serves: bool,
	pub is_me: bool,
	pub pins: Vec<PinView>,
}

#[derive(Serialize)]
pub struct DatasetView {
	pub dataset: String,
	pub owner: String,
}

/// One pin, and whether it is a whole campsite or half of one.
#[derive(Serialize)]
pub struct PinView {
	pub dataset: String,
	pub closure: bool,
	pub complete: bool,
	pub why: String,
}

impl PinView {
	/// Closure is implied in the record now, so a pin's plan is whole by
	/// construction. What this cannot answer — and never could — is whether
	/// the bytes actually landed; that is the scrub's count against the pinned
	/// closure, and it arrives with the wire's `fed/*` records.
	fn of(dataset: &str) -> Self {
		Self {
			dataset: dataset.to_owned(),
			closure: true,
			complete: true,
			why: "Heads plus everything they reach, across services.".into(),
		}
	}
}

/// **What saving a node's pins would do**, dataset by dataset.
///
/// Same shape of promise as [`FlipPlan`] and [`HandoverPlan`]: computed by
/// the server on a `dry_run`, so the sentence on the button and the thing
/// behind it are one code path and cannot drift.
#[derive(Serialize)]
pub struct PinPlan {
	pub node: String,
	/// Datasets that gain a copy on this box.
	pub adding: Vec<PinView>,
	/// …and lose one. The bytes don't vanish on the signature — the pool
	/// simply stops being told to keep them here, and a copy that was only
	/// ever a pin is a copy this box may drop.
	pub dropping: Vec<PinView>,
	/// Already pinned and staying, with whatever closure they now carry. Here
	/// so the page renders **one** list instead of the two a reader had to
	/// diff.
	pub keeping: Vec<PinView>,
	/// Does this save change anything at all? Saving an unchanged list still
	/// signs an epoch, and a ceremony that says so up front is one nobody
	/// clicks twice.
	pub changed: bool,
	pub signed: bool,
	/// The epoch in force on a dry run; the one just signed otherwise — same
	/// reading as [`FlipPlan::epoch`].
	pub epoch: u64,
}

/// What the pins screen posts: the whole list, and whether to sign it.
///
/// The whole list rather than a diff, because the record holds a list and a
/// screen that sent edits would be a second place for "what is pinned here"
/// to be decided.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct PinsSet {
	/// The screen still posts `{dataset, closure}`; the record stores bare
	/// names, because closure is implied. Both read.
	#[serde(deserialize_with = "pins_from_screen")]
	pub pins: Vec<String>,
	pub dry_run: bool,
}

/// The pins screen's `{dataset, closure}` entries, and bare names too —
/// closure is implied in the record now, so the flag is accepted and
/// dropped rather than refused.
fn pins_from_screen<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
	#[derive(Deserialize)]
	#[serde(untagged)]
	enum Entry {
		Name(String),
		Full { dataset: String },
	}
	Vec::<Entry>::deserialize(d).map(|pins| {
		pins
			.into_iter()
			.map(|entry| match entry {
				Entry::Name(name) => name,
				Entry::Full { dataset } => dataset,
			})
			.collect()
	})
}

/// **What signing a new address for this box would do, or did.**
///
/// Same shape of promise as [`PinPlan`]: the server computes it, so the
/// sentence on the button and the thing behind it cannot drift.
#[derive(Serialize, Debug)]
pub struct AddressPlan {
	/// This box's name in the record — the entry whose `at` moves.
	pub node: String,
	/// The addresses the record lists for it now.
	pub before: Vec<String>,
	/// …and the ones the signature would put there, as the record keeps them
	/// (the scheme added, blanks dropped).
	pub after: Vec<String>,
	/// Does this change anything at all? An address that didn't move signs no
	/// epoch — a second click is not a second record for every peer to fetch.
	pub changed: bool,
	pub signed: bool,
	/// The epoch in force on a dry run; the one just signed otherwise.
	pub epoch: u64,
}

/// What the address card posts: the line a person typed, and whether to sign.
///
/// One string rather than a list, because this is the box's own answer to
/// "where can you be reached" and the box reads it the way first boot reads
/// it — blanks dropped, the scheme added when missing, an address that still
/// isn't dialable refused by name ([`client::family::parse_at`]).
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct AddressSet {
	pub at: String,
	/// Ask what this would do without doing it.
	pub dry_run: bool,
}

/// Everything a pasteable node invite needs beyond its secret.
#[derive(Serialize)]
pub struct InviteFacts {
	/// The root public key, hex. The joining box pins exactly this and
	/// verifies every doc it will ever see against it.
	pub root: String,
	/// This box's name in the doc.
	pub node: String,
	/// Where the joining box can reach us.
	pub addrs: Vec<String>,
	pub epoch: u64,
}

/// What an approval did, and what it deliberately did not do.
#[derive(Serialize, Debug)]
pub struct Approved {
	pub node: String,
	pub tier: Tier,
	pub household: String,
	pub epoch: u64,
	/// Does anything after this doc reach the new box — is there a wire?
	///
	/// The new box takes *this* doc at the door it is knocking on either
	/// way. `true` is a transport here ([`crate::serve`] hands the ceremony
	/// the node's own [`WireHandle`]) and an address in the doc on one side
	/// or the other, so a wire forms the moment the doc lands and the family
	/// key rides it. `false` is a box with no wire at all (the standalone
	/// `auth` binary, a node whose plane failed to open) or a pair with no
	/// address between them, and [`Approved::why`] says which. The screen
	/// says it, because "signed" and "the others know" are different facts
	/// and only one of them is what the admin came for.
	pub delivered: bool,
	/// The road, in a sentence — [`Ceremony::road_to`]. The screen prints it
	/// verbatim beside [`Approved::delivered`], so the wording lives here
	/// with the thing it describes.
	pub why: String,
	/// Every key the new node's tier needs beyond the doc, and how each one
	/// reaches it — so the screen says it and nobody has to remember.
	pub keys: Vec<KeyDelivery>,
}

/// One key a tier needs beyond the doc, and the road it takes.
///
/// Named on the screen, never carried through it: `family.k` rides the wire
/// sealed to the new node's key ([`Ceremony::offer_family_key`], and the
/// wire task's beacon retry), `root.pub` rode the invite, and `root.k` is a
/// walk. A key that travelled through an admin page would be a key in a
/// log.
#[derive(Serialize, Clone, Debug)]
pub struct KeyDelivery {
	pub key: &'static str,
	pub what: &'static str,
	pub how: &'static str,
}

/// The keys each tier needs beyond the doc, and what actually moves them.
fn keys_for(tier: Tier) -> Vec<KeyDelivery> {
	let root_pub = KeyDelivery {
		key: "root.pub",
		what: "the family's root public key \u{2014} without it the new box can't tell \
		       this doc from a stranger's",
		how: "goes with the invite: it is the fingerprint printed on it",
	};
	let family = KeyDelivery {
		key: "family.k",
		what: "the family sealing key \u{2014} what turns held ciphertext into readable \
		       photos",
		how: "sealed to that box's own node key and sent over the wire \u{2014} now if \
		      it's connected, otherwise the moment it first beacons this box. Nothing \
		      to copy, and never through this page",
	};
	match tier {
		Tier::Blind => vec![root_pub],
		Tier::Member => vec![root_pub, family],
		Tier::Root => vec![root_pub, family, root_carry()],
	}
}

/// The root secret's delivery, which is a walk.
///
/// One string, two callers: the approve screen's keys list and the
/// hand-over ceremony, whose entire subject this is. Said twice in two
/// wordings, it would be two claims about the same key.
fn root_carry() -> KeyDelivery {
	KeyDelivery {
		key: "root.k",
		what: "the family root secret \u{2014} what signs this document",
		how: "never travels. A second root-tier box gets it from the recovery kit, in \
		      person, or it does not get it",
	}
}

/// Can the new doc reach the node losing the pen? See
/// [`Ceremony::deliverable`].
#[derive(Serialize, Clone, Debug)]
pub struct Deliverable {
	pub ok: bool,
	pub why: String,
}

/// What a flip would do, or did.
#[derive(Serialize, Clone, Debug)]
pub struct FlipPlan {
	pub dataset: String,
	/// Who holds the pen now.
	pub from: String,
	pub to: String,
	pub deliverable: Deliverable,
	/// A human attested that the old owner is dead.
	pub dead: bool,
	/// `false` for a dry run: nothing was signed.
	pub signed: bool,
	pub epoch: u64,
	/// What the node losing the pen said before this doc took force — its
	/// own sentence about the epoch it ended up on, or, under `dead`, why
	/// there was none. Empty on a dry run.
	pub fenced: String,
}

/// What a hand-over would do, or did — including the half it can't do.
#[derive(Serialize, Clone, Debug)]
pub struct HandoverPlan {
	/// The box that may sign from epoch+1 on.
	pub to: String,
	/// The box that stops. Empty when this is a second signer rather than a
	/// hand-over.
	pub from: String,
	pub stepping_down: bool,
	/// **Two boxes can sign epoch+1.** The dangerous shape, named: two
	/// constitutions with valid signatures on them.
	pub split: bool,
	pub signers_before: Vec<String>,
	pub signers_after: Vec<String>,
	/// The secret this signature does **not** send. See [`root_carry`].
	pub owed: KeyDelivery,
	/// `false` for a dry run: nothing was signed.
	pub signed: bool,
	pub epoch: u64,
}

/// What the hand-over screen posts.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct HandoverSet {
	/// The member-tier box taking the pen.
	pub to: String,
	/// Keep signing here too — the split-brain path, wearing a checkbox and
	/// an attestation. `false` is the safe shape: one signer before, one
	/// after.
	pub keep_signing: bool,
	/// Ask what this would do without doing it.
	pub dry_run: bool,
}

/// What the flip screen posts.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct FlipSet {
	pub dataset: String,
	pub to: String,
	/// The `--dead` override, wearing a checkbox. A human attesting that
	/// the box losing the pen is not coming back.
	pub dead: bool,
	/// Ask what this would do without doing it.
	pub dry_run: bool,
}

#[cfg(test)]
mod tests;
