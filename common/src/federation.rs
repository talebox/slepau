//! **The record.** One signed file that names the family's boxes, says who
//! may write what, and how widely everything is kept.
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
//! format = 1
//! epoch  = 48
//! root   = "ed25519:…"        # the public key that signs, and names, the family
//!
//! [dataset_defaults]          # facts / blobs / write / history
//! facts   = "everywhere"
//! blobs   = 2
//! write   = "member"
//! history = "90d,12m"
//!
//! [boxes.tuvok]
//! key       = "ed25519:…"     # the key that signs its heads and proves it
//! household = "north"         # the fire a number on facts/blobs counts
//! share     = 2               # relative disk it offers the pool
//! at        = ["https://north.example:4000"]
//! root      = true
//! pin       = ["chunk"]       # kept whole, beyond placement
//!
//! [datasets.samn]             # only what differs from the defaults
//! facts = "writer"
//! write = "ridif"
//! ```
//!
//! ## Two epochs, two jobs
//!
//! [`Doc::epoch`] is a `u64` **fence**: a box persists the highest record
//! epoch it has ever seen and refuses anything lower, because without that
//! counter the control plane has a replay attack. [`pool::head::Head::key_epoch`]
//! is a `u8` **re-keying reserve**, always 0 today. They are named apart on
//! purpose and are never compared.
//!
//! ## Boxes, households and the tiers
//!
//! A box's table key is derived from its key, so no box can answer for
//! another's identity. A **household** is the fire: a number on `facts` or
//! `blobs` counts households, never machines, and a box that says nothing is
//! its own. `mobile` boxes are never counted, `pin` is always extra and a
//! blind box holds ciphertext only.
//!
//! | Tier | Holds | Can |
//! |---|---|---|
//! | [`Tier::Blind`] | record + root pubkey | hold and verify ciphertext, serve nothing plaintext |
//! | [`Tier::Member`] | + the family key | materialize, serve reads, stand by |
//! | [`Tier::Root`] | + `K_ROOT` | mint, sign the record |
//!
//! The record says the tier; the keys arrive over the enrolled channel. That
//! split is what makes a semi-trusted relative's box useful without handing
//! them the family albums — and it is why [`Doc::serving_holders`] is a
//! different set from [`Doc::holders_of`]: durability counts every holder,
//! serving counts keys.

use std::{
	cmp::Ordering,
	collections::{BTreeMap, BTreeSet},
	fmt, fs,
	path::{Path, PathBuf},
	sync::{Arc, Mutex, MutexGuard, RwLock},
};

use pool::{
	Node, Policy, PoolError, PoolResult, Width,
	head::Heads,
	scrub::Retention,
	seal::{Address, read_key32},
	store::{DirLock, part_of},
};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::{
	proquint::{Proquint, Quintable},
	utils::MutexRecover,
	wire::{WIRE_MAX_BYTES, Wire},
};

pub mod doc_source;

/// Doc layout version. A doc from a newer federation is refused, never
/// guessed at — the same contract every other format in the tree keeps.
pub const DOC_FORMAT: u32 = 1;

/// What the root key actually signs, prefixed to the TOML bytes so these
/// bytes can never verify as a head, a release, or anything else.
pub const DOC_DOMAIN: &[u8] = b"talebox-doc-v1";

/// What a key is, in one sentence — the record's own words for every
/// refusal that has to say why a string is not a family key. The root public
/// key is the family's name; a spoken name is display-only, because two
/// quints cannot verify a signature. One owner, so the directory's lookup
/// key and the pair page's `r` refuse in the same sentence rather than two
/// that drift.
pub const KEY_SENTENCE: &str = "A family is looked up by its full root public key — 64 lowercase \
	hex digits. The spoken name is display-only: two quints cannot verify a \
	signature, so a directory keyed by one could lie.";

/// `<pool>/fed/`
pub const FED_DIR: &str = "fed";
/// The signed doc, `.part`-then-rename like everything else here.
pub const DOC_FILE: &str = "doc.json";
/// The fence. Written *after* the doc, so a crash between them leaves a
/// stale fence and a good doc — recoverable — rather than a fence with no
/// doc behind it, which would refuse the very doc that set it.
pub const EPOCH_FILE: &str = "epoch.json";

// ── the record ─────────────────────────────────────────────────────────

/// The family, as one file.
#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Doc {
	pub format: u32,
	/// The fence. Monotone: a lower one is refused by name.
	pub epoch: u64,
	/// The root public key, in the body as well as on the envelope, so a
	/// record can travel as a file, a paste or a QR and still say which
	/// family it is. Zero when a body omits it, and on a record first boot
	/// has built but not yet signed.
	#[serde(default, with = "ed25519_hex", skip_serializing_if = "is_zero")]
	pub root: [u8; 32],
	/// Whether directories may list this family. Off by default and skipped
	/// when off, so a record that says nothing keeps the bytes this format
	/// wrote before the field existed (`format` stays 1) and is simply not
	/// indexed. Root-signed like everything else here; listing adds only
	/// discoverability — `GET /f/<key>` answers whoever has the key either
	/// way.
	#[serde(default, skip_serializing_if = "is_false")]
	pub listing: bool,
	/// What every dataset gets unless its own [`DatasetEntry`] says otherwise.
	pub dataset_defaults: DatasetPolicy,
	/// Box name (a proquint) → what that box is.
	pub boxes: BTreeMap<String, BoxEntry>,
	/// Per-dataset overrides: only what differs from the defaults.
	pub datasets: BTreeMap<String, DatasetEntry>,
}

fn is_zero(key: &[u8; 32]) -> bool { key.iter().all(|b| *b == 0) }

fn is_false(value: &bool) -> bool { !*value }

/// A key in the body: `"ed25519:"` and 64 hex digits, the spelling the spec
/// writes. The envelope's `root` is bare hex; this is the body's.
mod ed25519_hex {
	use serde::{Deserialize, Deserializer, Serializer, de};

	pub fn serialize<S: Serializer>(key: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
		s.serialize_str(&format!("ed25519:{}", hex::encode(key)))
	}

	pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
		let text = String::deserialize(d)?;
		let hex = text
			.strip_prefix("ed25519:")
			.ok_or_else(|| de::Error::custom("a key is 'ed25519:' and 64 hex digits"))?;
		let bytes = hex::decode(hex).map_err(de::Error::custom)?;
		bytes
			.try_into()
			.map_err(|_| de::Error::custom("a key is 32 bytes of hex"))
	}
}

/// One enrolled box. Not named `Box` — that would shadow the prelude type in
/// every signature in this module.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct BoxEntry {
	/// The Ed25519 key that signs this box's heads and proves it on the wire.
	/// The record is the CA — there is no WebPKI on this plane.
	#[serde(with = "ed25519_hex")]
	pub key: [u8; 32],
	/// The unit a number on `facts` or `blobs` counts. Two copies in one
	/// house are one fire; a box that says nothing is its own household.
	pub household: String,
	/// Relative share of the address space. `0` drains a box without
	/// removing it from the family.
	#[serde(default = "one")]
	pub share: u32,
	/// Where to dial it. Tried in order; a household behind NAT lists its
	/// lasna address, exactly like a client would. The founder's is written
	/// at epoch 1 ([`Doc::bootstrap_at`]) and a joiner posts its own with the
	/// join, so a product join leaves a road between the two (FED-11).
	pub at: Vec<String>,
	/// Holds `K_ROOT` and may sign a new record.
	pub root: bool,
	/// Holds ciphertext only: never folds, serves, writes or signs.
	pub blind: bool,
	/// Drives away. **Pins hold, never count** — a mobile box is excluded
	/// from placement entirely, because a pool that believes a blob is safe
	/// and then watches it leave in a rucksack is worse than one that admits
	/// a shortfall.
	pub mobile: bool,
	/// Datasets this box keeps whole, beyond placement. The closure is
	/// implied: a pin covers the dataset's facts, seals and the bytes they
	/// reach.
	pub pin: Vec<String>,
}

fn one() -> u32 { 1 }

impl BoxEntry {
	pub fn is_mobile(&self) -> bool { self.mobile }

	/// Root implies member; a member is simply not blind.
	pub fn tier(&self) -> Tier {
		if self.root {
			Tier::Root
		} else if self.blind {
			Tier::Blind
		} else {
			Tier::Member
		}
	}

	/// Can this box hand a browser plaintext? A blind holder must refuse
	/// even if asked — it holds only ciphertext anyway, so this is defense
	/// in depth rather than the only guard.
	pub fn serves(&self) -> bool { !self.blind }

	/// This box as a placement candidate.
	pub fn as_node(&self) -> Node {
		Node {
			key: self.key,
			household: self.household.clone(),
			share: self.share,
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
			Self::Blind => "blind",
			Self::Member => "member",
			Self::Root => "root",
		}
	}
}

/// The record's per-dataset policy, four fields.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct DatasetPolicy {
	/// How widely the dataset's facts replicate, counted in households.
	///
	/// **Parsed, checked and printed; not yet obeyed at the offers.** A
	/// record's `facts` width passes [`Doc::check`] (a `writer` width needs
	/// exactly one named writer) and `doc show` spells it back, but the live
	/// receiver offers facts among every live member whatever
	/// it says — more copies than promised, never fewer. Narrowing the
	/// offer set to the count is G3 (`docs/timeline.md` §2).
	pub facts: Width,
	/// How widely the dataset's bytes are placed, counted in households.
	pub blobs: Width,
	/// Who may write the dataset.
	pub write: Write,
	/// How long seals are kept.
	pub history: Retention,
}

impl Default for DatasetPolicy {
	/// The seamless defaults: facts everywhere, bytes on two households, any
	/// member may write, ninety daily seals then twelve monthly ones.
	fn default() -> Self {
		Self {
			facts: Width::Everywhere,
			blobs: Width::default(),
			write: Write::Member,
			history: Retention::default(),
		}
	}
}

impl DatasetPolicy {
	/// The pool's half of this policy — placement and retention know the
	/// bytes, not the log.
	pub fn pool(&self) -> Policy {
		Policy {
			blobs: self.blobs,
			history: self.history,
		}
	}
}

/// Who may write a dataset.
///
/// TOML: `"member"` | `"root"` | `"name"` | `["a", "b"]`. Several writers
/// merge; one writer is one history, that box's own.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Write {
	/// Any box that holds the family key — root implies member, and a blind
	/// box never writes.
	#[default]
	Member,
	/// Only boxes that hold the root key.
	Root,
	/// Exactly these boxes.
	Boxes(Vec<String>),
}

impl Serialize for Write {
	fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
		match self {
			Self::Member => s.serialize_str("member"),
			Self::Root => s.serialize_str("root"),
			Self::Boxes(names) if names.len() == 1 => s.serialize_str(&names[0]),
			Self::Boxes(names) => names.serialize(s),
		}
	}
}

impl<'de> Deserialize<'de> for Write {
	fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		struct V;
		impl<'de> de::Visitor<'de> for V {
			type Value = Write;
			fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
				f.write_str("\"member\", \"root\", a box name or a list of names")
			}
			fn visit_str<E: de::Error>(self, v: &str) -> Result<Write, E> {
				match v {
					"member" => Ok(Write::Member),
					"root" => Ok(Write::Root),
					name => Ok(Write::Boxes(vec![name.to_string()])),
				}
			}
			fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Write, A::Error> {
				let mut names = Vec::with_capacity(seq.size_hint().unwrap_or(0));
				while let Some(name) = seq.next_element::<String>()? {
					names.push(name);
				}
				Ok(Write::Boxes(names))
			}
		}
		d.deserialize_any(V)
	}
}

/// Per-dataset overrides: a dataset names only what differs from
/// [`Doc::dataset_defaults`], so every field is optional.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct DatasetEntry {
	pub facts: Option<Width>,
	pub blobs: Option<Width>,
	pub write: Option<Write>,
	pub history: Option<Retention>,
}

impl Doc {
	/// A family of one, in fact rather than in spirit: epoch 1, this box,
	/// root. First boot writes this so that every mechanism downstream —
	/// routing, placement, fencing — has a record to read from the very first
	/// second, and joining a second box is a diff.
	///
	/// This one is for a box that knows no address of its own. A box that
	/// does — first boot, from `TALEBOX_ADDR` or the door it is bound to —
	/// writes it in with [`Doc::bootstrap_at`], so the second box has a road
	/// to dial the day it joins.
	pub fn bootstrap(name: &str, key: [u8; 32], household: &str) -> Self {
		Self::bootstrap_at(name, key, household, vec![])
	}

	/// [`Doc::bootstrap`], with the founder's own address written in.
	///
	/// A record whose boxes all list no address is a record nobody dials from
	/// (`talebox`'s `fed::should_dial`). The join ceremony used to leave both
	/// entries that way — this wrote none, the joiner posted `addrs: []` —
	/// so no wire, nor anything that rides one, the family key included,
	/// formed until an operator signed an address in by hand (FED-11). The
	/// founder's address is known at first boot, so it goes in at epoch 1.
	pub fn bootstrap_at(
		name: &str,
		key: [u8; 32],
		household: &str,
		at: Vec<String>,
	) -> Self {
		let mut boxes = BTreeMap::new();
		boxes.insert(name.to_string(), BoxEntry {
			key,
			household: household.to_string(),
			share: 1,
			at,
			root: true,
			blind: false,
			mobile: false,
			pin: vec![],
		});
		Self {
			format: DOC_FORMAT,
			epoch: 1,
			root: [0u8; 32],
			listing: false,
			dataset_defaults: DatasetPolicy::default(),
			boxes,
			datasets: BTreeMap::new(),
		}
	}

	/// The name a box key answers to: **one quint**, derived from its public
	/// key.
	///
	/// One quint and not two, because this name becomes the first quint of
	/// every ID that box mints (`tuvok-babab`) and the front door's routing
	/// rule is "read the first quint". Deterministic, so a box names itself
	/// with no ceremony; a collision between two boxes is refused at signing
	/// time ([`Doc::check`]) rather than tolerated.
	pub fn node_name(key: &[u8; 32]) -> String {
		let mut head = [0u8; 2];
		head.copy_from_slice(&key[..2]);
		Proquint::from(u16::from_be_bytes(head)).to_quint()
	}

	pub fn node(&self, name: &str) -> Option<&BoxEntry> { self.boxes.get(name) }

	/// Who is this key? The wire's handshake question, and the one that
	/// makes an unenrolled peer a refusal rather than a stranger.
	pub fn node_by_key(&self, key: &[u8; 32]) -> Option<(&str, &BoxEntry)> {
		self
			.boxes
			.iter()
			.find(|(_, e)| &e.key == key)
			.map(|(n, e)| (n.as_str(), e))
	}

	/// **Can a wire form between these two?** One of them has to list an
	/// address for the other to dial. Which side dials is `talebox`'s
	/// `fed::should_dial`; this is the half of its answer that says whether
	/// anybody does. Two address-less entries are a pair nobody connects,
	/// however healthy both boxes are — the state every product join left a
	/// fresh household in before FED-11.
	pub fn wire_between(&self, a: &str, b: &str) -> bool {
		let listed = |name: &str| self.node(name).is_some_and(|e| !e.at.is_empty());
		a != b && (listed(a) || listed(b))
	}

	/// Every enrolled key — what [`pool::head::Heads`] verifies against once
	/// a record exists.
	pub fn enrolled(&self) -> Vec<[u8; 32]> { self.boxes.values().map(|e| e.key).collect() }

	/// Ownership as plain data, for [`pool::head::Heads::bind_owners`]:
	/// box-name → key, plus the dataset → writer-name overrides. `pool`
	/// cannot see a `Doc` — the dependency points the other way — so this
	/// is the shape the record's [`Doc::owner_of`] rule travels down in.
	pub fn owner_maps(&self) -> (BTreeMap<String, [u8; 32]>, BTreeMap<String, String>) {
		let keys = self
			.boxes
			.iter()
			.map(|(name, e)| (name.clone(), e.key))
			.collect();
		let overrides = self
			.datasets
			.keys()
			.filter_map(|dataset| {
				self
					.owner_of(dataset)
					.map(|writer| (dataset.clone(), writer.to_string()))
			})
			.collect();
		(keys, overrides)
	}

	/// **Who holds the pen, as a routing answer.** A dataset whose effective
	/// `write` names exactly one box is that box's; a `member` or `root`
	/// write names nobody in particular, and such a dataset is local
	/// everywhere.
	pub fn owner_of(&self, dataset: &str) -> Option<&str> {
		match self.write_for(dataset) {
			Write::Boxes(names) if names.len() == 1 => Some(names[0].as_str()),
			_ => None,
		}
	}

	/// Is `me` allowed to write this dataset? The one question
	/// `common::fenced` asks, and the effective `write` is the whole answer:
	/// a member is enrolled and not blind, a root is enrolled, root and not
	/// blind, and a named writer is exactly the box named.
	pub fn writable_by(&self, dataset: &str, me: &str) -> bool {
		match self.policy_for(dataset).write {
			Write::Member => self.boxes.get(me).is_some_and(|e| !e.blind),
			Write::Root => self.boxes.get(me).is_some_and(|e| e.root && !e.blind),
			Write::Boxes(names) => names.iter().any(|name| name == me),
		}
	}

	/// The dataset's effective policy: its own overrides on top of
	/// [`Doc::dataset_defaults`].
	pub fn policy_for(&self, dataset: &str) -> DatasetPolicy {
		let entry = self.datasets.get(dataset);
		DatasetPolicy {
			facts: entry
				.and_then(|e| e.facts)
				.unwrap_or(self.dataset_defaults.facts),
			blobs: entry
				.and_then(|e| e.blobs)
				.unwrap_or(self.dataset_defaults.blobs),
			write: self.write_for(dataset).clone(),
			history: entry
				.and_then(|e| e.history)
				.unwrap_or(self.dataset_defaults.history),
		}
	}

	/// The dataset's effective `write`, by reference.
	fn write_for(&self, dataset: &str) -> &Write {
		self
			.datasets
			.get(dataset)
			.and_then(|e| e.write.as_ref())
			.unwrap_or(&self.dataset_defaults.write)
	}

	/// Everyone eligible to be *counted* toward K: enrolled, sharing, and
	/// not driving away.
	pub fn placement_nodes(&self) -> Vec<Node> {
		self
			.boxes
			.values()
			.filter(|e| !e.is_mobile() && e.share > 0)
			.map(BoxEntry::as_node)
			.collect()
	}

	/// The holders for one blob under one dataset's effective `blobs` width —
	/// the one implementation of "where does this go", which
	/// [`pool::Pool::ensure_durable`] reaches through [`pool::rendezvous`].
	/// Every box computes the same answer from the same record, which is what
	/// makes this coordinator-free.
	pub fn holders_of(&self, address: &Address, dataset: &str) -> Vec<(&str, &BoxEntry)> {
		let policy = self.policy_for(dataset);
		let candidates = self.placement_nodes();
		let mut out = vec![];
		match policy.blobs {
			Width::Writer => {
				let Some(writer) = self.owner_of(dataset) else {
					return out;
				};
				if let Some((name, entry)) = self
					.boxes
					.get_key_value(writer)
					.filter(|(_, e)| !e.is_mobile() && e.share > 0)
				{
					out.push((name.as_str(), entry));
				}
			},
			width => {
				let wanted = width.wanted(&candidates);
				let mut used: BTreeSet<&str> = BTreeSet::new();
				for node in pool::rendezvous(address, &candidates) {
					if out.len() >= wanted {
						break;
					}
					let Some((name, entry)) = self.node_by_key(&node.key) else {
						continue;
					};
					if !used.insert(&entry.household) {
						continue;
					}
					out.push((name, entry));
				}
			},
		}
		out
	}

	/// The client-facing 307 set: the holders that can hand a browser
	/// plaintext. Serving means unsealing, so a blind holder is never in it —
	/// durability placement counts every holder, serving placement counts
	/// keys.
	pub fn serving_holders(
		&self,
		address: &Address,
		dataset: &str,
	) -> Vec<(&str, &BoxEntry)> {
		self
			.holders_of(address, dataset)
			.into_iter()
			.filter(|(_, e)| e.serves())
			.collect()
	}

	/// The first member-tier holder of `address` that isn't `me`, isn't in
	/// `down`, and lists somewhere to dial — the one 307 target, the
	/// [`Doc`]'s spelling of it. The candidates are [`Self::serving_holders`]
	/// and never [`Self::holders_of`]: durability counts every holder,
	/// serving counts keys. A holder with no address is no more a door than
	/// a stopped one, and it is skipped rather than fatal — one NAT'd member
	/// must not hide every road behind it.
	///
	/// Answers `(node, base_url)`, the URL's trailing slash trimmed so a
	/// caller can append a path without doubling it.
	pub fn first_serving_holder(
		&self,
		address: &Address,
		dataset: &str,
		me: Option<&str>,
		down: Option<&BTreeSet<String>>,
	) -> Option<(String, String)> {
		for (node, entry) in self.serving_holders(address, dataset) {
			// Ourselves: we already know we haven't got it, and a 307 to this
			// very box is a loop the browser follows twenty times before
			// giving up.
			if Some(node) == me {
				continue;
			}
			// A redirect into a hole is worse than an honest 404, and a box
			// that stopped beaconing is a hole until it says otherwise.
			if down.is_some_and(|down| down.contains(node)) {
				continue;
			}
			let Some(addr) = entry.at.first() else {
				continue;
			};
			return Some((node.to_owned(), addr.trim_end_matches('/').to_owned()));
		}
		None
	}

	/// Every box that holds the family key: root implies member, and a
	/// member is simply not blind.
	pub fn members(&self) -> Vec<(&str, &BoxEntry)> {
		self
			.boxes
			.iter()
			.filter(|(_, e)| !e.blind)
			.map(|(n, e)| (n.as_str(), e))
			.collect()
	}

	/// Boxes that hold ciphertext and nothing else. Named for the ceremony
	/// that creates them: if you wouldn't hand them the family albums,
	/// invite their box as a blind holder.
	pub fn blind_holders(&self) -> Vec<(&str, &BoxEntry)> {
		self
			.boxes
			.iter()
			.filter(|(_, e)| e.blind)
			.map(|(n, e)| (n.as_str(), e))
			.collect()
	}

	/// Everything that must be true before a signature is worth putting on
	/// this. Checked at sign time *and* at verify time: a record is only as
	/// good as its weakest reader.
	pub fn check(&self) -> PoolResult<()> {
		if self.format > DOC_FORMAT {
			return Err(PoolError::FromTheFuture {
				what: "record",
				found: self.format,
				understood: DOC_FORMAT,
			});
		}
		if self.epoch == 0 {
			return Err(PoolError::Format(
				"A record's epoch starts at 1; 0 is the absence of one".into(),
			));
		}
		if self.boxes.is_empty() {
			return Err(PoolError::Format(
				"A record with no boxes decides nothing".into(),
			));
		}
		let mut keys: BTreeSet<[u8; 32]> = BTreeSet::new();
		let mut live_root = false;
		let mut dialable = false;
		for (name, entry) in &self.boxes {
			// Box names are the prefix half of every ID they mint, so the
			// grammar is closed on both ends: quints here, `[a-z0-9_]` there.
			if u16::from_quint(name).is_err() {
				return Err(PoolError::Format(format!(
					"Box name '{name}' is not one proquint \u{2014} a box name is the \
					 first quint of every ID it mints"
				)));
			}
			// …and not just any quint: the one its key derives. A record that
			// names a key off its key would route another box's IDs to it.
			let derived = Self::node_name(&entry.key);
			if *name != derived {
				return Err(PoolError::Format(format!(
					"Box '{name}' doesn't match its key, which derives '{derived}' \
					 \u{2014} a box's name is derived from its key"
				)));
			}
			if entry.household.is_empty() {
				return Err(PoolError::Format(format!(
					"Box '{name}' has no household, so a count can't count it"
				)));
			}
			if !keys.insert(entry.key) {
				return Err(PoolError::Format(format!(
					"Box '{name}' shares a key with another box"
				)));
			}
			if entry.root && entry.blind {
				return Err(PoolError::Format(format!(
					"Box '{name}' is blind and root \u{2014} the root key never lives on a \
					 blind box"
				)));
			}
			live_root |= entry.root;
			// A box anyone can dial: the record can point at it, and it can
			// serve what it is pointed at.
			dialable |= !entry.blind && !entry.at.is_empty();
			for pin in &entry.pin {
				Heads::check_name(pin)?;
			}
		}
		if !live_root {
			return Err(PoolError::Format(
				"A record with no root box can never be signed again".into(),
			));
		}
		if !dialable {
			return Err(PoolError::Format(
				"A record needs one box anyone can dial \u{2014} with an address and not \
				 blind \u{2014} or nothing reaches the family"
					.into(),
			));
		}
		// The defaults apply to every dataset that says nothing, so they have
		// to be sane on their own.
		self.check_dataset("the defaults", &self.dataset_defaults)?;
		for dataset in self.datasets.keys() {
			Heads::check_name(dataset)?;
			self.check_dataset(dataset, &self.policy_for(dataset))?;
		}
		Ok(())
	}

	/// The two rules a dataset's effective policy must pass: every named
	/// writer is a box, and none of them is blind; a `writer` width names
	/// exactly one.
	fn check_dataset(&self, what: &str, policy: &DatasetPolicy) -> PoolResult<()> {
		if let Write::Boxes(names) = &policy.write {
			for name in names {
				let Some(writer) = self.boxes.get(name) else {
					return Err(PoolError::Format(format!(
						"{what} is written by '{name}', which is not a box in this record"
					)));
				};
				if writer.blind {
					return Err(PoolError::Format(format!(
						"{what} names blind box '{name}' as a writer \u{2014} a blind box never \
						 writes"
					)));
				}
			}
		}
		if !matches!(policy.facts, Width::Writer) && !matches!(policy.blobs, Width::Writer) {
			return Ok(());
		}
		if matches!(&policy.write, Write::Boxes(names) if names.len() == 1) {
			return Ok(());
		}
		Err(PoolError::Format(format!(
			"{what} asks for `writer` replication without naming exactly one writer"
		)))
	}

	pub fn to_toml(&self) -> PoolResult<String> {
		toml::to_string_pretty(self).map_err(|e| PoolError::Format(format!("doc: {e}")))
	}

	/// Parses a record. `check` runs on the way in, and `to_toml` writes the
	/// one spelling, so a box is never asked to re-sign merely to boot.
	pub fn from_toml(text: &str) -> PoolResult<Self> {
		let value: toml::Value =
			toml::from_str(text).map_err(|e| PoolError::Format(format!("doc: {e}")))?;
		let doc = NewDoc::deserialize(value)
			.map_err(|e| PoolError::Format(format!("doc: {e}")))?
			.normalize();
		doc.check()?;
		Ok(doc)
	}
}

impl<'de> Deserialize<'de> for Doc {
	fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		Ok(NewDoc::deserialize(d)?.normalize())
	}
}

// ── the record reader ──────────────────────────────────────────────────

/// The record one step away from [`Doc`]: `household` is optional here so a
/// box that says nothing can be given its own name, which needs the table
/// key — something a field deserializer never sees.
#[derive(Deserialize, Default)]
#[serde(default)]
struct NewDoc {
	format: u32,
	epoch: u64,
	#[serde(with = "ed25519_hex")]
	root: [u8; 32],
	listing: bool,
	dataset_defaults: DatasetPolicy,
	boxes: BTreeMap<String, NewBox>,
	datasets: BTreeMap<String, DatasetEntry>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct NewBox {
	#[serde(with = "ed25519_hex")]
	key: [u8; 32],
	household: Option<String>,
	#[serde(default = "one")]
	share: u32,
	at: Vec<String>,
	root: bool,
	blind: bool,
	mobile: bool,
	pin: Vec<String>,
}

impl NewDoc {
	fn normalize(self) -> Doc {
		let boxes = self
			.boxes
			.into_iter()
			.map(|(name, b)| {
				// A box that says nothing is its own household; an explicitly
				// empty word stays empty, and `check` refuses it.
				let household = b.household.unwrap_or_else(|| name.clone());
				(name, BoxEntry {
					key: b.key,
					household,
					share: b.share,
					at: b.at,
					root: b.root,
					blind: b.blind,
					mobile: b.mobile,
					pin: b.pin,
				})
			})
			.collect();
		Doc {
			format: self.format,
			epoch: self.epoch,
			root: self.root,
			listing: self.listing,
			dataset_defaults: self.dataset_defaults,
			boxes,
			datasets: self.datasets,
		}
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

	/// Signs `doc` as it stands, stamping the body with the root key first.
	/// The epoch is the caller's to set — see [`Fed::sign`], which is the only
	/// thing that should bump it.
	///
	/// Refuses a doc the wire can't carry ([`SignedDoc::fits_the_wire`]),
	/// so the ceiling is met at the click, the `doc sign` or the ceremony —
	/// never in a peer's log after the signature is already in force here.
	pub fn sign(root: &pool::release::RootKey, doc: &Doc) -> PoolResult<Self> {
		// Stamped before the check and the signature, never after: a body
		// signed with a zero or stale `root` would name a family it isn't.
		let mut doc = doc.clone();
		doc.root = root.public();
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
			let boxes = self.parse().map(|d| d.boxes.len()).unwrap_or(0);
			return Err(PoolError::Refused(format!(
				"This record is {bytes} bytes signed and a peer takes at most \
				 {WIRE_MAX_BYTES} \u{2014} {boxes} boxes is too many for one record. Drop a \
				 box or shorten some addresses, then sign again."
			)));
		}
		Ok(())
	}

	/// Checks the signature against the root key the *caller* trusts, not
	/// the one the envelope carries, then parses. A record is only ever as
	/// good as the key you already had a reason to believe — and a body that
	/// names a root of its own must name the same one.
	pub fn verify(&self, root: &[u8; 32]) -> PoolResult<Doc> {
		use ed25519_dalek::{Signature, Verifier, VerifyingKey};
		if self.root != *root {
			return Err(PoolError::Signature(
				"Record signed by a key that isn't this family's root",
			));
		}
		let key = VerifyingKey::from_bytes(root)
			.map_err(|_| PoolError::Signature("Root key is not a valid Ed25519 key"))?;
		key
			.verify(
				&Self::signing_payload(&self.doc),
				&Signature::from_bytes(&self.sig),
			)
			.map_err(|_| PoolError::Signature("Record signature does not verify"))?;
		let doc = Doc::from_toml(&self.doc)?;
		// A body that omits `root` reads as zeros and keeps verifying; a
		// body that names one has to name this one.
		if !is_zero(&doc.root) && doc.root != *root {
			return Err(PoolError::Signature(
				"Record carries a root key that isn't the one that signed it",
			));
		}
		Ok(doc)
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

	/// What this record means beside the one already held — see
	/// [`Succession`]. **The fence, spelled once**: [`Fed::accept_held`]
	/// enforces it on every doc that arrives over the wire or from the CLI,
	/// and the directory's `PUT` (`slepau/talebox/src/directory.rs`) enforces
	/// the very same rule at its public door. Two fences that disagree are a
	/// family that diverges on which record is newest.
	///
	/// `Ok(Succession::Newer)` is also the answer to "held nothing": a
	/// record with no rival is the newest here by definition, and every
	/// caller has already verified what it is deciding about.
	///
	/// The epochs are read off the bodies ([`SignedDoc::epoch`]), not from a
	/// cached parse: what travels is the bytes, and a decision about the
	/// bytes has to read them.
	pub fn succession(&self, held: Option<&SignedDoc>) -> PoolResult<Succession> {
		let Some(held) = held else {
			return Ok(Succession::Newer);
		};
		match self.epoch()?.cmp(&held.epoch()?) {
			Ordering::Greater => Ok(Succession::Newer),
			Ordering::Less => Ok(Succession::Stale),
			// Byte-identical, so this is a redelivery and not a fork at all.
			Ordering::Equal if self == held => Ok(Succession::Same),
			// Two bodies at one epoch: the lower digest wins, on every box.
			Ordering::Equal if self.digest() < held.digest() => Ok(Succession::Fork),
			Ordering::Equal => Ok(Succession::Loses),
		}
	}
}

/// What one record means beside the one already held — **the fence, spelled
/// once**.
///
/// The rule, in one breath: a strictly higher epoch takes; at the held epoch
/// byte-identical is a redelivery and free; at the held epoch the lower
/// [`SignedDoc::digest`] wins the fork tiebreak; anything else is refused.
///
/// One enum because two callers speak it — [`Fed::accept_held`], which is
/// the wire's and the CLI's door, and the directory's `PUT`, which is a
/// phone book's. A second spelling would be a second opinion about which
/// record is in force, which is exactly what
/// [`crate::wire::fence_by_delivery`] exists to prevent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Succession {
	/// Nothing is held, or this record's epoch is strictly higher: it takes.
	Newer,
	/// Byte-identical to the held record: a redelivery, and free.
	Same,
	/// At the held epoch and the lower digest: it wins the tiebreak, and the
	/// held record dies.
	Fork,
	/// At the held epoch and the higher digest: the held record stands.
	Loses,
	/// Behind the held epoch: a rollback, refused.
	Stale,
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
	// The applied-doc callback: a boxed `dyn Fn`, spelled on the field it is.
	#[allow(
		clippy::type_complexity,
		reason = "the applied-doc callback is a boxed `dyn Fn`; the field is where it is read"
	)]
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
				 its family's record from a stranger's. It is written at first \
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
		filed.max(self.doc().map(|d| d.epoch).unwrap_or(0))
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
				"The record moved to epoch {seen} while this change was being \
				 made (it started from epoch {base}). Start again from the doc in force."
			)));
		}
		self.accept_held(signed)
	}

	/// Takes the signer's lock, waiting for whoever has it — the wire's
	/// `take_doc` on another thread, a click in auth, `doc sign` in another
	/// process.
	fn hold(&self) -> PoolResult<Hold<'_>> {
		let thread = self.write.mlock();
		let process = DirLock::take(&self.dir)?;
		Ok(Hold {
			_thread: thread,
			_process: process,
		})
	}

	/// [`Fed::accept`] inside a [`Hold`]: the fence is read, the files are
	/// written and the doc adopted with nobody signing in between.
	///
	/// The fence itself is [`SignedDoc::succession`] — one spelling, shared
	/// with the directory's `PUT` — and this method is only the store's side
	/// of it: refuse with the wire's own sentences, or write and adopt.
	fn accept_held(&self, signed: &SignedDoc) -> PoolResult<Arc<Doc>> {
		let doc = signed.verify(&self.root)?;
		let seen = self.seen_epoch();
		if doc.epoch < seen {
			return Err(PoolError::StaleSeq {
				have: seen,
				got: doc.epoch,
			});
		}
		match signed.succession(self.signed()?.as_ref())? {
			Succession::Stale => {
				return Err(PoolError::StaleSeq {
					have: seen,
					got: doc.epoch,
				});
			},
			Succession::Loses => {
				return Err(PoolError::Refused(format!(
					"Two different records at epoch {seen}, and the one in force \
					 wins the tiebreak \u{2014} kept ours."
				)));
			},
			Succession::Same => return Ok(Arc::new(doc)),
			Succession::Fork => log::warn!(
				"Two different records at epoch {seen} \u{2014} a fork. Taking the \
				 one that wins the tiebreak and dropping ours."
			),
			Succession::Newer => {},
		}
		write_json(&self.doc_path(), signed)?;
		write_json(&self.epoch_path(), &EpochFile { epoch: doc.epoch })?;
		let doc = Arc::new(doc);
		if let Ok(mut slot) = self.current.write() {
			*slot = Some(doc.clone());
		}
		if let Ok(apply) = self.apply.read()
			&& let Some(apply) = apply.as_ref()
		{
			apply(&doc);
		}
		Ok(doc)
	}

	/// Signs a new doc at `seen + 1` and accepts it. The only thing that
	/// bumps an epoch — the click in auth's admin, the `doc sign` on the
	/// command line, and the join ceremony all land here.
	///
	/// `doc.epoch` is read as the **base** the edit was made from, and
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
		if let Some(in_force) = self.signed()?.map(|s| s.epoch()).transpose()?
			&& doc.epoch != 0
			&& doc.epoch < in_force
		{
			return Err(PoolError::Refused(format!(
				"The record moved to epoch {in_force} while this change was being \
					 made (it started from epoch {}). Start again from the record in \
					 force.",
				doc.epoch
			)));
		}
		let mut doc = doc.clone();
		doc.format = DOC_FORMAT;
		doc.epoch = self.seen_epoch() + 1;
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
