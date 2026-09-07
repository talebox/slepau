//! **The placement doc.** One signed file that decides who is in the
//! federation, who owns what, and where blobs go.
//!
//! ```text
//! <pool>/fed/doc.json    {doc: "<toml>", root: <hex>, sig: <hex>}
//! <pool>/fed/epoch.json  {epoch: N}   the fence: no doc older than this
//! ```
//!
//! The body is TOML, because a human signs it and a human should be able to
//! read what they signed. The envelope is JSON, because that is what every
//! other small signed thing in the pool already is ([`pool::head::SignedHead`],
//! `SignedRelease`). The signature covers the **TOML text**, not a re-encoding
//! of the parsed struct: serde field order is not a wire format, and a
//! signature that depends on one breaks the day somebody adds a field.
//!
//! ```toml
//! epoch = 48
//!
//! [nodes.tuvok]
//! addrs     = ["https://north.example:4000"]
//! node_pk   = "3d9f…"          # 32 hex bytes, the key that signs its heads
//! household = "north"
//! caps      = ["member", "root"]
//! weight    = 2
//! pin       = [{ dataset = "tuvok/chunk", closure = true }]
//!
//! [datasets."tuvok/chunk"]     # exceptions only
//! owner = "kilim"
//!
//! [policy.default]
//! copies = 2
//! spread = "households"
//! ```
//!
//! ## Two epochs, two jobs
//!
//! [`Doc::doc_epoch`] is a `u64` **fence**: a node persists the highest doc
//! epoch it has ever seen and refuses anything lower, because without that
//! counter the control plane has a replay attack. [`pool::head::Head::key_epoch`]
//! is a `u8` **re-keying reserve**, always 0 today. They are named apart on
//! purpose and are never compared.
//!
//! ## The default ownership rule
//!
//! **Nodes own what they mint.** A dataset named `<prefix>/<service>` is
//! owned by the node whose name is `<prefix>`; `[datasets.*]` records only
//! the exceptions, which is what a checkout ceremony writes. A dataset with
//! no prefix (chapter 2's `chunk`, or the deliberately global `auth`) is
//! owned by nobody in particular and stays local — an unknown prefix means
//! "not federated", never "refuse".
//!
//! ## Key tiers are key possession
//!
//! | Tier | Holds | Can |
//! |---|---|---|
//! | [`Tier::Blind`] | doc + root pubkey | hold and verify ciphertext, serve nothing plaintext |
//! | [`Tier::Member`] | + the family key | materialize, serve reads, stand by |
//! | [`Tier::Root`] | + `K_ROOT` | mint, sign the doc |
//!
//! The doc records the tier; the keys arrive over the enrolled channel. That
//! split is what makes a semi-trusted relative's box useful without handing
//! them the family albums — and it is why [`Doc::serving_holders`] is a
//! different set from [`Doc::holders_of`]: durability counts every holder,
//! serving counts keys.

use std::{
	collections::{BTreeMap, BTreeSet},
	fs,
	path::{Path, PathBuf},
	sync::{Arc, Mutex, MutexGuard, RwLock},
};

use pool::{
	Node, Policy, PoolError, PoolResult, Spread,
	head::Heads,
	seal::{Address, read_key32},
	store::{DirLock, part_of},
};
use serde::{Deserialize, Serialize};

use crate::{
	proquint::{Proquint, Quintable},
	wire::{WIRE_MAX_BYTES, Wire},
};

pub mod doc_source;

/// Doc layout version. A doc from a newer federation is refused, never
/// guessed at — the same contract every other format in the tree keeps.
pub const DOC_FORMAT: u32 = 1;

/// What the root key actually signs, prefixed to the TOML bytes so these
/// bytes can never verify as a head, a release, or anything else.
pub const DOC_DOMAIN: &[u8] = b"talebox-doc-v1";

/// `<pool>/fed/`
pub const FED_DIR: &str = "fed";
/// The signed doc, `.part`-then-rename like everything else here.
pub const DOC_FILE: &str = "doc.json";
/// The fence. Written *after* the doc, so a crash between them leaves a
/// stale fence and a good doc — recoverable — rather than a fence with no
/// doc behind it, which would refuse the very doc that set it.
pub const EPOCH_FILE: &str = "epoch.json";

/// Holds and verifies ciphertext.
pub const CAP_BLIND: &str = "blind";
/// Holds the family key: materializes, serves reads.
pub const CAP_MEMBER: &str = "member";
/// Holds `K_ROOT`: mints and signs the doc.
pub const CAP_ROOT: &str = "root";
/// Drives away. **Pins hold, never count** — a mobile node is excluded from
/// placement entirely, because a pool that believes a blob is safe and then
/// watches it leave in a rucksack is worse than one that admits a shortfall.
pub const CAP_MOBILE: &str = "mobile";

// ── the document ───────────────────────────────────────────────────────

/// The federation, as one file.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Doc {
	pub format: u32,
	/// The fence. Serialized as `epoch` (that is what a human writes);
	/// named `doc_epoch` in Rust so it can never be read as the head's
	/// key epoch at a glance.
	#[serde(rename = "epoch")]
	pub doc_epoch: u64,
	/// Node name (a proquint) → what that node is.
	pub nodes: BTreeMap<String, NodeEntry>,
	/// Exceptions to "nodes own what they mint". Empty is the healthy case.
	pub datasets: BTreeMap<String, DatasetEntry>,
	pub policy: PolicyTable,
}

/// One enrolled node.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct NodeEntry {
	/// Where to dial it. Tried in order; a household behind NAT lists its
	/// lasna address, exactly like a client would. The founder's is written
	/// at epoch 1 ([`Doc::bootstrap_at`]) and a joiner posts its own with the
	/// join, so a product join leaves a road between the two (FED-11).
	pub addrs: Vec<String>,
	/// The Ed25519 key that signs this node's heads and proves it on the
	/// wire. The doc is the CA — there is no WebPKI on this plane.
	#[serde(with = "hex::serde")]
	pub node_pk: [u8; 32],
	/// The unit `Spread::Households` counts. Two copies in one house are
	/// one fire.
	pub household: String,
	pub caps: BTreeSet<String>,
	/// Relative share of the address space. `0` drains a box without
	/// removing it from the federation.
	pub weight: u32,
	/// Extra copies this node keeps regardless of placement.
	pub pin: Vec<Pin>,
}

impl NodeEntry {
	pub fn has(&self, cap: &str) -> bool { self.caps.contains(cap) }
	pub fn is_mobile(&self) -> bool { self.has(CAP_MOBILE) }

	/// Root implies member implies blind: a tier is what you can do, and
	/// everything that can mint can also serve.
	pub fn tier(&self) -> Tier {
		if self.has(CAP_ROOT) {
			Tier::Root
		} else if self.has(CAP_MEMBER) {
			Tier::Member
		} else {
			Tier::Blind
		}
	}

	/// Can this node hand a browser plaintext? A blind holder must refuse
	/// even if asked — it holds only ciphertext anyway, so this is defense
	/// in depth rather than the only guard.
	pub fn serves(&self) -> bool { self.tier() >= Tier::Member }

	/// This node as a placement candidate.
	pub fn as_node(&self) -> Node {
		Node {
			key: self.node_pk,
			household: self.household.clone(),
			weight: self.weight,
		}
	}
}

/// Key possession, ordered by what it unlocks.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
	Blind,
	Member,
	Root,
}

impl Tier {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Blind => CAP_BLIND,
			Self::Member => CAP_MEMBER,
			Self::Root => CAP_ROOT,
		}
	}
}

/// A reachability closure a node keeps extra copies of. Always extra copies,
/// never trusted for K.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Pin {
	pub dataset: String,
	/// Follow references out of the dataset (chunks → the media they
	/// embed), so a pin is a closure rather than a file list.
	pub closure: bool,
}

/// An exception to the default ownership rule, and optionally to the
/// default policy.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct DatasetEntry {
	/// The node name that holds the pen. Empty means "no exception,
	/// only a policy override".
	pub owner: String,
	pub policy: Option<Policy>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct PolicyTable {
	pub default: Policy,
}

impl Doc {
	/// "A federation of one," in fact rather than in spirit: epoch 1, this
	/// node, root tier. First boot writes this so that every mechanism
	/// downstream — routing, placement, fencing — has a doc to read from
	/// the very first second, and joining a second node is a diff.
	///
	/// This one is for a box that knows no address of its own. A box that
	/// does — first boot, from `TALEBOX_ADDR` or the door it is bound to —
	/// writes it in with [`Doc::bootstrap_at`], so the second node has a
	/// road to dial the day it joins.
	pub fn bootstrap(name: &str, node_pk: [u8; 32], household: &str) -> Self {
		Self::bootstrap_at(name, node_pk, household, vec![])
	}

	/// [`Doc::bootstrap`], with the founder's own address written in.
	///
	/// A doc whose entries all list no address is a doc nobody dials from
	/// (`talebox`'s `fed::should_dial`). The join ceremony used to leave both
	/// entries that way — this wrote none, the joiner posted `addrs: []` —
	/// so no wire, nor anything that rides one, the family key included,
	/// formed until an operator signed an address in by hand (FED-11). The
	/// founder's address is known at first boot, so it goes in at epoch 1.
	pub fn bootstrap_at(
		name: &str,
		node_pk: [u8; 32],
		household: &str,
		addrs: Vec<String>,
	) -> Self {
		let mut nodes = BTreeMap::new();
		nodes.insert(name.to_string(), NodeEntry {
			addrs,
			node_pk,
			household: household.to_string(),
			caps: [CAP_MEMBER, CAP_ROOT]
				.iter()
				.map(|s| s.to_string())
				.collect(),
			weight: 1,
			pin: vec![],
		});
		Self {
			format: DOC_FORMAT,
			doc_epoch: 1,
			nodes,
			datasets: BTreeMap::new(),
			policy: PolicyTable::default(),
		}
	}

	/// The name a node key answers to: **one quint**, derived from its public
	/// key.
	///
	/// One quint and not two, because this name becomes the first quint of
	/// every ID that node mints (`tuvok-babab`) and the front door's routing
	/// rule is "read the first quint". Deterministic, so a box names itself
	/// with no ceremony; a collision between two nodes is refused at signing
	/// time ([`Doc::check`]) rather than tolerated.
	pub fn node_name(node_pk: &[u8; 32]) -> String {
		let mut head = [0u8; 2];
		head.copy_from_slice(&node_pk[..2]);
		Proquint::from(u16::from_be_bytes(head)).to_quint()
	}

	pub fn node(&self, name: &str) -> Option<&NodeEntry> { self.nodes.get(name) }

	/// Who is this key? The wire's handshake question, and the one that
	/// makes an unenrolled peer a refusal rather than a stranger.
	pub fn node_by_key(&self, node_pk: &[u8; 32]) -> Option<(&str, &NodeEntry)> {
		self
			.nodes
			.iter()
			.find(|(_, e)| &e.node_pk == node_pk)
			.map(|(n, e)| (n.as_str(), e))
	}

	/// **Can a wire form between these two?** One of them has to list an
	/// address for the other to dial. Which side dials is `talebox`'s
	/// `fed::should_dial`; this is the half of its answer that says whether
	/// anybody does. Two address-less entries are a pair nobody connects,
	/// however healthy both boxes are — the state every product join left a
	/// fresh household in before FED-11.
	pub fn wire_between(&self, a: &str, b: &str) -> bool {
		let listed = |name: &str| self.node(name).is_some_and(|e| !e.addrs.is_empty());
		a != b && (listed(a) || listed(b))
	}

	/// Every enrolled node key — what [`pool::head::Heads`] verifies against
	/// once a doc exists.
	pub fn enrolled(&self) -> Vec<[u8; 32]> {
		self.nodes.values().map(|e| e.node_pk).collect()
	}

	/// Ownership as plain data, for [`pool::head::Heads::bind_owners`]:
	/// node-name → key, plus the dataset → owner-name exceptions. `pool`
	/// cannot see a `Doc` — the dependency points the other way — so this
	/// is the shape the doc's [`Doc::owner_of`] rule travels down in.
	pub fn owner_maps(&self) -> (BTreeMap<String, [u8; 32]>, BTreeMap<String, String>) {
		let keys = self
			.nodes
			.iter()
			.map(|(name, e)| (name.clone(), e.node_pk))
			.collect();
		let overrides = self
			.datasets
			.iter()
			.filter(|(_, e)| !e.owner.is_empty())
			.map(|(dataset, e)| (dataset.clone(), e.owner.clone()))
			.collect();
		(keys, overrides)
	}

	/// **Nodes own what they mint.** The exception table wins; then the
	/// prefix rule; then nobody, which means local.
	pub fn owner_of(&self, dataset: &str) -> Option<&str> {
		if let Some(entry) = self.datasets.get(dataset) {
			if !entry.owner.is_empty() {
				return self
					.nodes
					.get_key_value(&entry.owner)
					.map(|(n, _)| n.as_str());
			}
		}
		self.owner_of_prefix(Heads::prefix_of(dataset)?)
	}

	/// The routing question, asked of an ID rather than a dataset: the first
	/// quint of `babab-dabab` names a node, or it doesn't and the resource
	/// is ours.
	pub fn owner_of_prefix(&self, prefix: &str) -> Option<&str> {
		self.nodes.get_key_value(prefix).map(|(n, _)| n.as_str())
	}

	/// Is `me` allowed to write this dataset? The one question
	/// `common::fenced` asks. An unowned dataset is writable — a federation
	/// of one owns nothing by prefix and must keep working.
	pub fn writable_by(&self, dataset: &str, me: &str) -> bool {
		match self.owner_of(dataset) {
			Some(owner) => owner == me,
			None => true,
		}
	}

	pub fn policy_for(&self, dataset: &str) -> &Policy {
		self
			.datasets
			.get(dataset)
			.and_then(|d| d.policy.as_ref())
			.unwrap_or(&self.policy.default)
	}

	/// Everyone eligible to be *counted* toward K: enrolled, weighted, and
	/// not driving away.
	pub fn placement_nodes(&self) -> Vec<Node> {
		self
			.nodes
			.values()
			.filter(|e| !e.is_mobile() && e.weight > 0)
			.map(NodeEntry::as_node)
			.collect()
	}

	/// The top-K holders for one blob under one dataset's policy — the one
	/// implementation of "where does this go", which [`pool::Pool::ensure_durable`]
	/// reaches through [`pool::rendezvous`]. Every node computes the same
	/// answer from the same doc, which is what makes this coordinator-free.
	pub fn holders_of(&self, address: &Address, dataset: &str) -> Vec<(&str, &NodeEntry)> {
		let policy = self.policy_for(dataset);
		let candidates = self.placement_nodes();
		let mut out = vec![];
		let mut used: BTreeSet<&str> = BTreeSet::new();
		for node in pool::rendezvous(address, &candidates) {
			if out.len() >= policy.copies {
				break;
			}
			let Some((name, entry)) = self.node_by_key(&node.key) else {
				continue;
			};
			if policy.spread == Spread::Households && !used.insert(&entry.household) {
				continue;
			}
			out.push((name, entry));
		}
		out
	}

	/// The client-facing 307 set: the member-tier subset of a blob's
	/// holders. Serving means unsealing, so a blind holder is never in it —
	/// durability placement counts every holder, serving placement counts
	/// keys.
	pub fn serving_holders(
		&self,
		address: &Address,
		dataset: &str,
	) -> Vec<(&str, &NodeEntry)> {
		self
			.holders_of(address, dataset)
			.into_iter()
			.filter(|(_, e)| e.serves())
			.collect()
	}

	pub fn members(&self) -> Vec<(&str, &NodeEntry)> { self.with_tier(Tier::Member) }

	/// Nodes that hold ciphertext and nothing else. Named for the ceremony
	/// that creates them: if you wouldn't hand them the family albums,
	/// invite their node as a blind holder.
	pub fn blind_holders(&self) -> Vec<(&str, &NodeEntry)> {
		self
			.nodes
			.iter()
			.filter(|(_, e)| e.tier() == Tier::Blind)
			.map(|(n, e)| (n.as_str(), e))
			.collect()
	}

	fn with_tier(&self, least: Tier) -> Vec<(&str, &NodeEntry)> {
		self
			.nodes
			.iter()
			.filter(|(_, e)| e.tier() >= least)
			.map(|(n, e)| (n.as_str(), e))
			.collect()
	}

	/// Everything that must be true before a signature is worth putting on
	/// this. Checked at sign time *and* at verify time: a doc is only as
	/// good as its weakest reader.
	pub fn check(&self) -> PoolResult<()> {
		if self.format > DOC_FORMAT {
			return Err(PoolError::FromTheFuture {
				what: "placement doc",
				found: self.format,
				understood: DOC_FORMAT,
			});
		}
		if self.doc_epoch == 0 {
			return Err(PoolError::Format(
				"A placement doc's epoch starts at 1; 0 is the absence of one".into(),
			));
		}
		if self.nodes.is_empty() {
			return Err(PoolError::Format(
				"A placement doc with no nodes decides nothing".into(),
			));
		}
		let mut keys: BTreeSet<[u8; 32]> = BTreeSet::new();
		for (name, entry) in &self.nodes {
			// Node names are the prefix half of every ID they mint, so the
			// grammar is closed on both ends: quints here, `[a-z0-9_]` there.
			if u16::from_quint(name).is_err() {
				return Err(PoolError::Format(format!(
					"Node name '{name}' is not one proquint \u{2014} a node name is the \
					 first quint of every ID it mints"
				)));
			}
			// …and not just any quint: the one its key derives. A doc that
			// names a key off its key would route another node's IDs to it.
			let derived = Self::node_name(&entry.node_pk);
			if *name != derived {
				return Err(PoolError::Format(format!(
					"Node '{name}' doesn't match its key, which derives '{derived}' \
					 \u{2014} a node's name is derived from its node key"
				)));
			}
			if entry.household.is_empty() {
				return Err(PoolError::Format(format!(
					"Node '{name}' has no household, so `spread` can't count it"
				)));
			}
			if !keys.insert(entry.node_pk) {
				return Err(PoolError::Format(format!(
					"Node '{name}' shares a node key with another node"
				)));
			}
			for cap in &entry.caps {
				if ![CAP_BLIND, CAP_MEMBER, CAP_ROOT, CAP_MOBILE].contains(&cap.as_str()) {
					return Err(PoolError::Format(format!(
						"Node '{name}' has an unknown cap '{cap}'"
					)));
				}
			}
			for pin in &entry.pin {
				Heads::check_name(&pin.dataset)?;
			}
		}
		for (dataset, entry) in &self.datasets {
			Heads::check_name(dataset)?;
			if !entry.owner.is_empty() && !self.nodes.contains_key(&entry.owner) {
				return Err(PoolError::Format(format!(
					"Dataset '{dataset}' is owned by '{}', which is not a node in \
					 this doc",
					entry.owner
				)));
			}
		}
		Ok(())
	}

	pub fn to_toml(&self) -> PoolResult<String> {
		toml::to_string_pretty(self).map_err(|e| PoolError::Format(format!("doc: {e}")))
	}

	pub fn from_toml(text: &str) -> PoolResult<Self> {
		let doc: Self =
			toml::from_str(text).map_err(|e| PoolError::Format(format!("doc: {e}")))?;
		doc.check()?;
		Ok(doc)
	}
}

// ── the envelope ───────────────────────────────────────────────────────

/// The doc as it travels and as it rests: the exact TOML text, the root key
/// that vouches for it, and the signature over both the domain and the text.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SignedDoc {
	/// The TOML body, byte for byte. Signing the text rather than a
	/// re-encoding means what a human read is what a node verified —
	/// comments, ordering and all.
	pub doc: String,
	#[serde(with = "hex::serde")]
	pub root: [u8; 32],
	#[serde(with = "hex::serde")]
	pub sig: [u8; 64],
}

impl SignedDoc {
	/// `talebox-doc-v1 ‖ len(text) ‖ text`. The length is in there so no
	/// two different texts can ever produce the same bytes by concatenation.
	pub fn signing_payload(text: &str) -> Vec<u8> {
		let mut out = Vec::with_capacity(DOC_DOMAIN.len() + 4 + text.len());
		out.extend_from_slice(DOC_DOMAIN);
		out.extend_from_slice(&(text.len() as u32).to_le_bytes());
		out.extend_from_slice(text.as_bytes());
		out
	}

	/// Signs `doc` as it stands. The epoch is the caller's to set — see
	/// [`Fed::sign`], which is the only thing that should bump it.
	///
	/// Refuses a doc the wire can't carry ([`SignedDoc::fits_the_wire`]),
	/// so the ceiling is met at the click, the `doc sign` or the ceremony —
	/// never in a peer's log after the signature is already in force here.
	pub fn sign(root: &pool::release::RootKey, doc: &Doc) -> PoolResult<Self> {
		doc.check()?;
		let text = doc.to_toml()?;
		let sig = root.sign_bytes(&Self::signing_payload(&text));
		let signed = Self {
			doc: text,
			root: root.public(),
			sig,
		};
		signed.fits_the_wire()?;
		Ok(signed)
	}

	/// This envelope as the wire carries it, in bytes.
	pub fn wire_bytes(&self) -> PoolResult<usize> {
		serde_json::to_string(&Wire::Doc(self.clone()))
			.map(|text| text.len())
			.map_err(|e| PoolError::Format(format!("wire doc: {e}")))
	}

	/// What `Wire::encode` would refuse at send, refused at signing time.
	///
	/// [`WIRE_MAX_BYTES`] used to be enforced only at encode: `send` logged
	/// "not sending a doc" and carried on, so a family that grew past the
	/// ceiling looked healthy — beacons flow — and quietly stopped
	/// converging on epochs. The count is in the sentence because the fix
	/// is a human's: one node fewer, or shorter addrs.
	fn fits_the_wire(&self) -> PoolResult<()> {
		let bytes = self.wire_bytes()?;
		if bytes > WIRE_MAX_BYTES {
			let nodes = self.parse().map(|d| d.nodes.len()).unwrap_or(0);
			return Err(PoolError::Refused(format!(
				"This doc is {bytes} bytes signed and a peer takes at most \
				 {WIRE_MAX_BYTES} \u{2014} {nodes} nodes is too many for one doc. Drop a \
				 node or shorten some addrs, then sign again."
			)));
		}
		Ok(())
	}

	/// Checks the signature against the root key the *caller* trusts, not
	/// the one the envelope carries, then parses. A doc is only ever as
	/// good as the key you already had a reason to believe.
	pub fn verify(&self, root: &[u8; 32]) -> PoolResult<Doc> {
		use ed25519_dalek::{Signature, Verifier, VerifyingKey};
		if self.root != *root {
			return Err(PoolError::Signature(
				"Placement doc signed by a key that isn't this federation's root",
			));
		}
		let key = VerifyingKey::from_bytes(root)
			.map_err(|_| PoolError::Signature("Root key is not a valid Ed25519 key"))?;
		key
			.verify(
				&Self::signing_payload(&self.doc),
				&Signature::from_bytes(&self.sig),
			)
			.map_err(|_| PoolError::Signature("Placement doc signature does not verify"))?;
		Doc::from_toml(&self.doc)
	}

	/// Parses without verifying — for `doc show` on a box that has no root
	/// public key yet, and for error messages. Never for a decision.
	pub fn parse(&self) -> PoolResult<Doc> { Doc::from_toml(&self.doc) }

	/// A fingerprint of the signed body — blake3 over the signing payload,
	/// so the same text is the same digest everywhere.
	///
	/// What a beacon carries so two nodes at the *same* epoch can notice
	/// they don't hold the same doc — and the tiebreak that resolves it:
	/// the lexicographically lower digest wins, on every box, with no human
	/// in the loop ([`crate::wire::fence_by_delivery`], [`Fed::accept`]).
	pub fn digest(&self) -> [u8; 32] {
		blake3::hash(&Self::signing_payload(&self.doc)).into()
	}

	/// The epoch of *these bytes*, without a full parse.
	///
	/// The wire compares epochs on every beacon, and a TOML parse plus
	/// [`Doc::check`] per comparison is a lot of work to read one integer.
	/// This reads the epoch off the body it is about to send — which is the
	/// only epoch worth comparing — and refuses to guess if the line isn't
	/// there, because a doc whose epoch can't be found must never be treated
	/// as epoch 0 and quietly accepted.
	pub fn epoch(&self) -> PoolResult<u64> {
		self
			.doc
			.lines()
			.filter_map(|line| line.split_once('='))
			.find(|(key, _)| key.trim() == "epoch")
			.and_then(|(_, value)| value.trim().parse().ok())
			.ok_or(PoolError::Format(
				"Signed doc carries no top-level `epoch`".into(),
			))
	}
}

// ── the store, and the fence ───────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(default)]
struct EpochFile {
	epoch: u64,
}

/// `<pool>/fed/` — the doc on disk, the fence beside it, and one cached
/// parse so routing doesn't read a file per request.
///
/// One signer at a time: [`Fed::accept`] and [`Fed::sign`] run under a
/// [`Hold`] — this process's mutex, then `fed/`'s `flock` — so "read the
/// fence, write the files, adopt the doc" is one step, whether the other
/// signer is the wire's `take_doc` on another thread or `talebox doc sign`
/// in another process.
pub struct Fed {
	dir: PathBuf,
	root: [u8; 32],
	/// This box's own node key, so "who am I" has exactly one answer.
	me: Option<[u8; 32]>,
	current: RwLock<Option<Arc<Doc>>>,
	/// What every doc that takes force must be applied to — see
	/// [`Fed::on_accept`].
	apply: RwLock<Option<Box<dyn Fn(&Arc<Doc>) + Send + Sync>>>,
	/// The signer's critical section, this process's half — see [`Fed::hold`].
	write: Mutex<()>,
	/// Why this box booted fenced, when it did — see [`Fed::closed`].
	closed: Option<String>,
}

/// The signer's critical section: this process's mutex, then the `fed/`
/// folder's `flock`. Both, in that order, always — the shape
/// `pool::head::Heads` takes for the same reason: the CLI signs beside the
/// daemon, and a mutex can't see it.
struct Hold<'a> {
	_thread: MutexGuard<'a, ()>,
	_process: DirLock,
}

impl Fed {
	/// Opens the federation state beside a pool, verifying against `root`.
	///
	/// A box with no doc yet is not an error: it is a federation of zero,
	/// and everything downstream treats "no doc" as "everything is local",
	/// which is exactly chapter 2's behaviour.
	pub fn open(pool_root: &Path, root: [u8; 32]) -> PoolResult<Self> {
		let dir = pool_root.join(FED_DIR);
		fs::create_dir_all(&dir).map_err(|e| PoolError::Io(format!("{dir:?}: {e}")))?;
		let fed = Self {
			dir,
			root,
			me: None,
			current: RwLock::new(None),
			apply: RwLock::new(None),
			write: Mutex::new(()),
			closed: None,
		};
		fed.reload()?;
		Ok(fed)
	}

	/// A box that held a doc and can't verify what is on disk now.
	///
	/// The boot-time twin of [`doc_source::DocSource`]'s rule that bad bytes
	/// never widen who may write. There is no doc in force to keep, so this
	/// keeps *nothing* in force: [`Fed::doc`] is `None`, which routes every
	/// id locally and serves every read, and [`crate::fenced::Fence`] reads
	/// [`Fed::why_closed`] and refuses every write with `why`. Solo would be
	/// the other answer — a federation of zero that owns everything, which
	/// on an ex-owner is a box acking writes into datasets it signed away.
	/// The way out is a readable doc and a restart; nothing here accepts
	/// one, because a wire needs a verified doc to prove a peer against.
	pub fn closed(pool_root: &Path, why: impl Into<String>) -> Self {
		Self {
			dir: pool_root.join(FED_DIR),
			root: [0u8; 32],
			me: None,
			current: RwLock::new(None),
			apply: RwLock::new(None),
			write: Mutex::new(()),
			closed: Some(why.into()),
		}
	}

	/// The sentence every write is refused with on a box that booted
	/// fenced ([`Fed::closed`]); `None` on every box that didn't.
	pub fn why_closed(&self) -> Option<&str> { self.closed.as_deref() }

	/// Whether a doc has ever been in force here — what boot asks before it
	/// decides what an unreadable one means.
	///
	/// A box that never held one is a federation of zero and boots solo. A
	/// box that did and can't read it now boots fenced ([`Fed::closed`]).
	/// The fence file counts: it outlives a wiped doc on purpose. Any
	/// answer but "not there" from the filesystem is *held*, since an
	/// unreadable file is the very case this exists to catch.
	pub fn held_a_doc(pool_root: &Path) -> bool {
		let dir = pool_root.join(FED_DIR);
		let present = |name: &str| match fs::metadata(dir.join(name)) {
			Ok(_) => true,
			Err(e) => e.kind() != std::io::ErrorKind::NotFound,
		};
		present(DOC_FILE) || present(EPOCH_FILE)
	}

	/// …and tells it which node key is this box's, so [`Fed::me`] can
	/// answer. Without this, the fence, the front door's routing and the
	/// beacon each derive "who am I" separately, and three derivations are
	/// two chances to disagree.
	pub fn as_node(mut self, node_pk: [u8; 32]) -> Self {
		self.me = Some(node_pk);
		self
	}

	/// This box's name in the doc in force. `None` means either no doc, or a
	/// doc this box isn't enrolled in — both of which mean "nothing here is
	/// federated", and both of which every caller already handles.
	pub fn me(&self) -> Option<String> {
		let me = self.me?;
		let doc = self.doc()?;
		doc.node_by_key(&me).map(|(name, _)| name.to_string())
	}

	/// This box's tier in the doc in force, which is what decides whether it
	/// may serve plaintext at all.
	pub fn my_tier(&self) -> Option<Tier> {
		let me = self.me?;
		let doc = self.doc()?;
		doc.node_by_key(&me).map(|(_, entry)| entry.tier())
	}

	/// The root public half a node verifies docs with. Absent means this box
	/// hasn't been enrolled — say so plainly rather than failing later at a
	/// signature check.
	pub fn root_public(path: &Path) -> PoolResult<[u8; 32]> {
		read_key32(path)?.ok_or_else(|| {
			PoolError::NotFound(format!(
				"{path:?} \u{2014} this box has no federation root key, so it can't tell \
				 its family's placement doc from a stranger's. It is written at first \
				 boot, carried in the recovery kit, and handed over by the join ceremony."
			))
		})
	}

	/// Registers the one thing applying a doc means on this box.
	///
	/// [`Fed::accept`] is the one door a doc comes in through — the wire,
	/// the CLI, a ceremony on this very handle, a test — so this is where
	/// "the doc in force" becomes "the doc applied": the wire's node hooks
	/// its enrollment here, and whichever caller delivered the doc, the
	/// enrolled set, the owner binding and the pen follow it in the same
	/// breath rather than at the next beacon.
	pub fn on_accept(&self, apply: impl Fn(&Arc<Doc>) + Send + Sync + 'static) {
		if let Ok(mut slot) = self.apply.write() {
			*slot = Some(Box::new(apply));
		}
	}

	pub fn dir(&self) -> &Path { &self.dir }
	pub fn root(&self) -> &[u8; 32] { &self.root }

	fn doc_path(&self) -> PathBuf { self.dir.join(DOC_FILE) }
	fn epoch_path(&self) -> PathBuf { self.dir.join(EPOCH_FILE) }

	/// The doc in force, if there is one. Cheap: this is on the routing path.
	pub fn doc(&self) -> Option<Arc<Doc>> {
		self.current.read().ok().and_then(|d| d.clone())
	}

	/// The signed envelope on disk, unverified — what `doc show` prints and
	/// what the wire re-sends to a stale peer.
	///
	/// `None` is the file not being there, and nothing else. "No doc" is the
	/// one answer that lets [`Fed::sign`] take any base — a wiped doc coming
	/// back above its fence — so a doc that is there and can't be read is
	/// held as the error it is (P1), the way boot holds it ([`Fed::held_a_doc`]);
	/// answered as an absence, a permission blip was a base-less signature.
	pub fn signed(&self) -> PoolResult<Option<SignedDoc>> {
		let path = self.doc_path();
		let text = match fs::read_to_string(&path) {
			Ok(text) => text,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
			Err(e) => return Err(PoolError::Io(format!("{path:?}: {e}"))),
		};
		serde_json::from_str(&text)
			.map(Some)
			.map_err(|e| PoolError::Format(format!("{path:?}: {e}")))
	}

	/// Re-reads from disk and re-verifies. A doc that no longer verifies is
	/// a loud warning and a `None`, never a silently trusted parse.
	pub fn reload(&self) -> PoolResult<Option<Arc<Doc>>> {
		let doc = match self.signed()? {
			Some(signed) => Some(Arc::new(signed.verify(&self.root)?)),
			None => None,
		};
		if let Ok(mut slot) = self.current.write() {
			*slot = doc.clone();
		}
		Ok(doc)
	}

	/// The highest doc epoch this node has ever seen.
	///
	/// `max(fence file, doc on disk)`: the doc lands before the fence, so a
	/// crash between the two writes leaves a fence that is merely behind —
	/// and reading the doc's own epoch here closes that window without a
	/// second fsync. The other ordering would leave a fence with no doc
	/// behind it, which refuses the very doc that set it.
	pub fn seen_epoch(&self) -> u64 {
		let filed = fs::read_to_string(self.epoch_path())
			.ok()
			.and_then(|t| serde_json::from_str::<EpochFile>(&t).ok())
			.map(|e| e.epoch)
			.unwrap_or(0);
		filed.max(self.doc().map(|d| d.doc_epoch).unwrap_or(0))
	}

	/// Verify, fence, persist, adopt. The one door a doc comes in through,
	/// whether from the wire, the CLI, or first boot.
	///
	/// A doc at the epoch we already hold is accepted only if it is byte-
	/// identical (redelivery is normal and must be free) — or if it *wins
	/// the fork tiebreak*: two validly signed docs at one epoch resolve to
	/// the lower [`SignedDoc::digest`], the same on every box, so the family
	/// lands on one body with no human in the loop and the loser's doc dies.
	/// The losing side of the tiebreak is still refused, which is what makes
	/// the resolution converge instead of flap.
	pub fn accept(&self, signed: &SignedDoc) -> PoolResult<Arc<Doc>> {
		let _hold = self.hold()?;
		self.accept_held(signed)
	}

	/// [`Fed::accept`] for a doc minted by hand from a known base — the
	/// flip, which signs epoch+1, fences the old owner for up to fifteen
	/// seconds, and only then accepts. Under the [`Hold`] the fence is
	/// compared to `base` first: a signature that landed meanwhile — an
	/// approval, a `doc sign` in another process — took the epoch this doc
	/// claims, and accepting by epoch alone met the two at the tiebreak,
	/// which either dropped that doc's enrollment or refused this one after
	/// a peer had already taken it. Refused instead, with the sentence
	/// [`Fed::sign`] gives the same race. The one exception is bytes already
	/// in force: an old owner that is this very box took the doc through the
	/// node during the fence, and a redelivery is free.
	pub fn accept_from_base(&self, signed: &SignedDoc, base: u64) -> PoolResult<Arc<Doc>> {
		let _hold = self.hold()?;
		let seen = self.seen_epoch();
		if seen != base && self.signed()?.as_ref() != Some(signed) {
			return Err(PoolError::Refused(format!(
				"The placement doc moved to epoch {seen} while this change was being \
				 made (it started from epoch {base}). Start again from the doc in force."
			)));
		}
		self.accept_held(signed)
	}

	/// Takes the signer's lock, waiting for whoever has it — the wire's
	/// `take_doc` on another thread, a click in auth, `doc sign` in another
	/// process.
	fn hold(&self) -> PoolResult<Hold<'_>> {
		let thread = self.write.lock().unwrap_or_else(|p| p.into_inner());
		let process = DirLock::take(&self.dir)?;
		Ok(Hold {
			_thread: thread,
			_process: process,
		})
	}

	/// [`Fed::accept`] inside a [`Hold`]: the fence is read, the files are
	/// written and the doc adopted with nobody signing in between.
	fn accept_held(&self, signed: &SignedDoc) -> PoolResult<Arc<Doc>> {
		let doc = signed.verify(&self.root)?;
		let seen = self.seen_epoch();
		if doc.doc_epoch < seen {
			return Err(PoolError::StaleSeq {
				have: seen,
				got: doc.doc_epoch,
			});
		}
		if doc.doc_epoch == seen && seen > 0 {
			match self.signed()? {
				Some(mine) if mine == *signed => return Ok(Arc::new(doc)),
				Some(mine) => {
					if signed.digest() >= mine.digest() {
						return Err(PoolError::Refused(format!(
							"Two different placement docs at epoch {seen}, and the one in \
							 force wins the tiebreak — kept ours."
						)));
					}
					log::warn!(
						"Two different placement docs at epoch {seen} — a fork. Taking \
						 the one that wins the tiebreak and dropping ours."
					);
				},
				None => {},
			}
		}
		write_json(&self.doc_path(), signed)?;
		write_json(&self.epoch_path(), &EpochFile {
			epoch: doc.doc_epoch,
		})?;
		let doc = Arc::new(doc);
		if let Ok(mut slot) = self.current.write() {
			*slot = Some(doc.clone());
		}
		if let Ok(apply) = self.apply.read() {
			if let Some(apply) = apply.as_ref() {
				apply(&doc);
			}
		}
		Ok(doc)
	}

	/// Signs a new doc at `seen + 1` and accepts it. The only thing that
	/// bumps an epoch — the click in auth's admin, the `doc sign` on the
	/// command line, and the join ceremony all land here.
	///
	/// `doc.doc_epoch` is read as the **base** the edit was made from, and
	/// an edit whose base has since moved is refused rather than signed
	/// over the change it never saw: two approvals that both read epoch N
	/// would otherwise both land, and the second would quietly drop the
	/// first's enrollment. Compared against the bytes on disk, not the
	/// cached parse, because the other signer may be another process. `0`
	/// claims no base, and a box with no doc on disk (a wiped one, fence
	/// intact) takes anything — that is how a re-bootstrap comes back above
	/// its fence rather than at 1.
	pub fn sign(&self, root: &pool::release::RootKey, doc: &Doc) -> PoolResult<SignedDoc> {
		if root.public() != self.root {
			return Err(PoolError::Signature(
				"That root key isn't this federation's root",
			));
		}
		let _hold = self.hold()?;
		if let Some(in_force) = self.signed()?.map(|s| s.epoch()).transpose()? {
			if doc.doc_epoch != 0 && doc.doc_epoch < in_force {
				return Err(PoolError::Refused(format!(
					"The placement doc moved to epoch {in_force} while this change was \
					 being made (it started from epoch {}). Start again from the doc \
					 in force.",
					doc.doc_epoch
				)));
			}
		}
		let mut doc = doc.clone();
		doc.format = DOC_FORMAT;
		doc.doc_epoch = self.seen_epoch() + 1;
		let signed = SignedDoc::sign(root, &doc)?;
		self.accept_held(&signed)?;
		Ok(signed)
	}
}

/// `.part`-then-rename, the same as heads: these files are small, and a torn
/// one is the difference between a fenced node and a confused one. The part
/// is named for this writer ([`part_of`]) — the CLI signs beside the daemon,
/// and one shared `doc.part` was two writers truncating each other.
fn write_json<T: Serialize>(path: &Path, value: &T) -> PoolResult<()> {
	let text = serde_json::to_string_pretty(value)
		.map_err(|e| PoolError::Format(format!("{path:?}: {e}")))?;
	let part = part_of(path);
	if let Err(e) = fs::write(&part, text) {
		fs::remove_file(&part).ok();
		return Err(PoolError::Io(format!("{part:?}: {e}")));
	}
	fs::rename(&part, path).map_err(|e| {
		fs::remove_file(&part).ok();
		PoolError::Io(format!("{path:?}: {e}"))
	})
}

#[cfg(test)]
mod tests;
