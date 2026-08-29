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
	sync::{Arc, RwLock},
};

use pool::{
	Node, Policy, PoolError, PoolResult, Spread,
	head::Heads,
	seal::{Address, read_key32},
};
use serde::{Deserialize, Serialize};

use crate::proquint::{Proquint, Quintable};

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
	/// lasna address, exactly like a client would.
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
	pub fn bootstrap(name: &str, node_pk: [u8; 32], household: &str) -> Self {
		let mut nodes = BTreeMap::new();
		nodes.insert(name.to_string(), NodeEntry {
			addrs: vec![],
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
	pub fn sign(root: &pool::release::RootKey, doc: &Doc) -> PoolResult<Self> {
		doc.check()?;
		let text = doc.to_toml()?;
		let sig = root.sign_bytes(&Self::signing_payload(&text));
		Ok(Self {
			doc: text,
			root: root.public(),
			sig,
		})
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
pub struct Fed {
	dir: PathBuf,
	root: [u8; 32],
	/// This box's own node key, so "who am I" has exactly one answer.
	me: Option<[u8; 32]>,
	current: RwLock<Option<Arc<Doc>>>,
	/// What every doc that takes force must be applied to — see
	/// [`Fed::on_accept`].
	apply: RwLock<Option<Box<dyn Fn(&Arc<Doc>) + Send + Sync>>>,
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
		};
		fed.reload()?;
		Ok(fed)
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
	pub fn signed(&self) -> PoolResult<Option<SignedDoc>> {
		let path = self.doc_path();
		let Ok(text) = fs::read_to_string(&path) else {
			return Ok(None);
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
	pub fn sign(&self, root: &pool::release::RootKey, doc: &Doc) -> PoolResult<SignedDoc> {
		if root.public() != self.root {
			return Err(PoolError::Signature(
				"That root key isn't this federation's root",
			));
		}
		let mut doc = doc.clone();
		doc.format = DOC_FORMAT;
		doc.doc_epoch = self.seen_epoch() + 1;
		let signed = SignedDoc::sign(root, &doc)?;
		self.accept(&signed)?;
		Ok(signed)
	}
}

/// `.part`-then-rename, the same as heads: these files are small, and a torn
/// one is the difference between a fenced node and a confused one.
fn write_json<T: Serialize>(path: &Path, value: &T) -> PoolResult<()> {
	let text = serde_json::to_string_pretty(value)
		.map_err(|e| PoolError::Format(format!("{path:?}: {e}")))?;
	let part = path.with_extension("part");
	fs::write(&part, text).map_err(|e| PoolError::Io(format!("{part:?}: {e}")))?;
	fs::rename(&part, path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))
}

#[cfg(test)]
mod tests;
