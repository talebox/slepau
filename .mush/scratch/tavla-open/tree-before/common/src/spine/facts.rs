//! **Facts** — the op-log as a set, and the fold as a pure function of it
//! (`docs/replication.md`, "The engine").
//!
//! Under replication the spine's log stops being a private delta stream and
//! becomes the truth a family shares: every member box holds the whole log,
//! every box folds it the same way, and the rows on disk are that fold's
//! cache. This module is the seam that makes the sentence true in code:
//!
//! - [`Fact`] is one immutable write — the author and the op they minted —
//!   with the local bookkeeping (the seq it landed at, this box's clock)
//!   deliberately left out. Facts travel by the union verb
//!   (`client::union`'s `Offer`/`Want`/`Cargo`/`Landings`), whose cargo is
//!   generic over its payload since Wave 2; a spine's cargo is
//!   `Cargo<S::Op>` and no endpoint moved.
//! - [`Fold`] is what a schema teaches this module: the op's own name under
//!   its author ([`Fold::op_id`] — what idempotence keys on), and the fold
//!   itself ([`Fold::fold`] — a *set* of facts to state).
//! - [`Proof`] is the committing box's signature over the fact — the node
//!   key the HTTP hop already authenticates with, under [`FACT_DOMAIN`] —
//!   and the entry keeps it ([`OpEntry::proof`]), so a reboot hands the
//!   same bytes back.
//!
//! ## The contract
//!
//! **A fact is immutable and idempotent by `(author, op)`.** Applying the
//! same set twice appends nothing the second time and folds to the same
//! state. [`Fact`] carries the op itself and the identity is the pair, so a
//! schema whose ops are not self-identifying (two different facts comparing
//! equal) has broken the contract, not found a shortcut.
//!
//! **The fold is pure**: no arrival order, no wall clock, no local history.
//! [`Spine::facts`] returns the log in local order — what a carrier offers —
//! and [`Spine::fold`] hands the schema a **canonical** view of the same
//! set, sorted by `(author, op_id)`, so two replicas that hold the same
//! facts call `fold` with the same slice in the same order. A schema that
//! needs another order (chunk's `(base, op)`) re-sorts its own copy; what it
//! may not do is read the clock or the rows.
//!
//! **Wall time is for humans and logs only.** [`Spine::apply_facts`] stamps
//! each adopted entry with the local clock in [`OpEntry::time`] — that is
//! the log's own bookkeeping, and no [`Fold`] implementation sees it.
//!
//! **An append's known set and the entries it writes are one transaction.**
//! Both adopters ([`Spine::apply_facts`] and [`Spine::union_facts_with`])
//! read what the log holds from the write transaction itself, so two appends
//! racing on the same fact cannot both see it missing and both land it — one
//! fact, one entry, one mark.
//!
//! **The committing box signs, and the receiving node verifies.** A proof
//! says *which node committed this fact*, not that the node was allowed
//! to: enrollment is the receiving face's check against the record in
//! force (`doc.node_by_key`), one layer up, and device attribution stays
//! at the door where the relay or session that handed the write in is
//! known. A spine with no key (tests) mints facts with no proof and takes
//! them; once [`Spine::sign_facts_with`] installs one, commits mint proofs
//! and unsigned arrivals are refused.
//!
//! ## What this deliberately does not do (yet)
//!
//! The *rows* are not rebuilt here. The log is the truth and the fold is
//! how a replica gets state back; writing that state back into the state
//! tables is the schema's own row shape, through [`Spine::apply_facts`]
//! (repair) or [`Spine::union_facts_with`] (the union receiver's one
//! transaction). Nor does this module trim: [`Spine::oplog_trim_marks`]
//! does, and it is the one gate — an author's facts go only below the
//! checkpoint and below the floor live seals advertise (`docs/replication.md`,
//! "Author marks"). The counts a trim drops are recorded, so [`Spine::marks`]
//! never falls when the front of the log goes.

use std::path::Path;

use client::union::Held;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use log::{error, warn};
use pool::{PoolError, PoolResult, seal::read_key32};
use redb::{ReadTransaction, ReadableDatabase, WriteTransaction};
use serde::{Deserialize, Serialize};

use super::{CONFIG, K_NEXT_SEQ, OPLOG, OpEntry, Schema, Spine, config_get_txn, json};
use crate::{
	error::Error,
	federation::Doc,
	utils::{MutexRecover, get_secs},
};

/// What a fact's signature covers, prefixed to every payload so these
/// bytes can never verify as a head, a doc, a release, a blob request or a
/// wire handshake — and no second string spells it.
pub const FACT_DOMAIN: &[u8] = b"talebox-fact-v1";

/// The one producer of a fact's signed bytes:
/// `FACT_DOMAIN ‖ len(author) ‖ author ‖ len(op-json) ‖ op-json`, lengths
/// as `u32` little-endian, with `op-json = serde_json::to_vec(op)`.
///
/// The framing is [`crate::wire::challenge_payload`]'s and
/// [`crate::blob::blob_payload`]'s — length prefixes rather than
/// separators, because a separator is a character somebody can put inside
/// a field. The op's JSON is its canonical spelling (serde writes fields
/// in declaration order), which is what makes the bytes a function of the
/// fact itself and not of the box that happened to commit it: the signing
/// box and the verifying box rebuild the same bytes from the same fact.
pub fn fact_payload(author: &str, op: &impl Serialize) -> Result<Vec<u8>, String> {
	let body = serde_json::to_vec(op).map_err(|e| e.to_string())?;
	let mut out = Vec::with_capacity(FACT_DOMAIN.len() + 8 + author.len() + body.len());
	out.extend_from_slice(FACT_DOMAIN);
	out.extend_from_slice(&(author.len() as u32).to_le_bytes());
	out.extend_from_slice(author.as_bytes());
	out.extend_from_slice(&(body.len() as u32).to_le_bytes());
	out.extend_from_slice(&body);
	Ok(out)
}

/// **One fact's proof**: the committing box's node key, and its signature
/// over [`fact_payload`].
///
/// The fields are [`pool::head::SignedHead`]'s (hex in JSON), and the
/// domain string is what keeps these bytes from ever verifying as anything
/// else. What the proof binds is the pair `(author, op)` — not the seq the
/// local log gave the entry, not the wall clock it landed at, and not a
/// device: those never ride a fact.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Proof {
	/// The signing node's Ed25519 public key — the key the HTTP hop
	/// authenticates the same box with.
	#[serde(with = "hex::serde")]
	pub node: [u8; 32],
	#[serde(with = "hex::serde")]
	pub sig: [u8; 64],
}

impl Proof {
	/// Signs one fact with the box key. The payload is rebuilt from the
	/// author and the op exactly as [`Proof::verify`] rebuilds it, so a
	/// signature can never cover bytes the receiving side won't.
	pub fn sign(key: &FactKey, author: &str, op: &impl Serialize) -> Result<Self, String> {
		let node = key.public();
		Ok(Self {
			node,
			sig: key.sign_bytes(&fact_payload(author, op)?),
		})
	}

	/// Checks the signature against the fact's own author and op.
	///
	/// What it deliberately does **not** check is whether `node` may write
	/// this dataset: that is enrollment, and it belongs to the face that
	/// holds the record in force (`doc.node_by_key`), not to the spine.
	pub fn verify(&self, author: &str, op: &impl Serialize) -> Result<(), String> {
		let key = VerifyingKey::from_bytes(&self.node)
			.map_err(|_| "A fact's proof names a key that isn't an Ed25519 key.".to_string())?;
		key
			.verify(
				&fact_payload(author, op)?,
				&Signature::from_bytes(&self.sig),
			)
			.map_err(|_| {
				format!(
					"The fact from '{author}' doesn't verify under the node key its proof \
				 names."
				)
			})
	}
}

/// This box's fact-plane identity — the same Ed25519 secret in
/// `<home>/node.k` that signs its heads, proves it on the wire and
/// authorizes a blob pull, under a fourth domain string.
///
/// `docs/replication.md`, "Idempotence" named [`pool::head::NodeKey`] for this, but
/// that type signs heads and only heads (its secret is private to `pool`,
/// and `pool` has no business learning the fact lane); the wire and blob
/// planes each grew their own newtype over the same bytes for exactly this
/// reason (`common/src/wire.rs`, `common/src/blob.rs`), so the fact lane
/// does the same. Same secret on disk, four types, four domains, no shared
/// signing method.
pub struct FactKey(SigningKey);

impl FactKey {
	pub fn from_bytes(secret: [u8; 32]) -> Self { Self(SigningKey::from_bytes(&secret)) }

	/// Reads `<home>/node.k` (`common::home::file`), the file it is given.
	/// Absent is an error rather than a mint: the fact lane is not the thing
	/// that should be inventing this box's identity.
	pub fn load(path: &Path) -> PoolResult<Self> {
		let bytes = read_key32(path)?.ok_or_else(|| {
			PoolError::NotFound(format!(
				"{path:?} — no node key, so this box can't sign a fact. It is minted \
				 at pool open."
			))
		})?;
		Ok(Self::from_bytes(bytes))
	}

	pub fn public(&self) -> [u8; 32] { self.0.verifying_key().to_bytes() }

	/// One payload, signed. Private on purpose: [`Proof::sign`] is this
	/// lane's one producer, so [`FACT_DOMAIN`] and the framing have one
	/// home.
	fn sign_bytes(&self, payload: &[u8]) -> [u8; 64] { self.0.sign(payload).to_bytes() }
}

/// **One immutable fact**: an author and the op they minted.
///
/// The seq it landed at on this box and the wall time it arrived are not
/// part of it — those are the local log's court, and a fold that could see
/// them could depend on them. The proof is not part of the identity either
/// (`(author, op_id)` is), but it travels with the fact the way an
/// envelope travels with a letter: what the committing box put its name
/// on.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Fact<O> {
	/// The user or service that moved — the op-log's `actor`, and the
	/// union verb's `user`.
	pub author: String,
	/// The write itself. Its [`Fold::op_id`] under its author is the fact's
	/// whole identity.
	pub op: O,
	/// `None` only on a fact minted by a spine with no key — tests. A
	/// production fact is minted by a box that signed it, and its
	/// [`OpEntry`] keeps the proof so a reboot hands it back.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub proof: Option<Proof>,
}

impl<O> Fact<O> {
	pub fn new(author: impl Into<String>, op: O) -> Self {
		Self {
			author: author.into(),
			op,
			proof: None,
		}
	}

	/// The same fact with its committing box's proof attached — the shape
	/// a spine with a key mints.
	pub fn with_proof(mut self, proof: Proof) -> Self {
		self.proof = Some(proof);
		self
	}
}

/// **The admission question every fact lane asks, in one place**: may this
/// fact enter the log?
///
/// Two checks, and both need the record: the proof must verify over the
/// fact's own `(author, op)` — a carrier that relabelled either one is
/// refused before the spine hears of it — and the node that signed must be
/// enrolled in the record in force. An unsigned fact is left to the spine's
/// own admission (`Spine::admit`): a keyless test spine takes one, a
/// signing spine refuses it, because whether this log signs is a property
/// of the log.
///
/// `doc` is the record in force, **passed rather than found** — the face
/// that holds it (`Intake::adopt_facts`) is the one that knows which record
/// the write will land under. `None` — no record, or no plane to ask —
/// refuses every proof: guessing yes is the one answer that would take a
/// stranger's fact.
///
/// The refusal is [`Error::invalid`] for a proof that doesn't verify (the
/// bytes are wrong, and no round changes that) and [`Error::refused`] for
/// an unenrolled signer (the record could name it next epoch). That split
/// is the one `common/src/node.rs` says a carrier may branch on; it is
/// decided here, once, so eight relays cannot each decide it differently.
pub fn admit_fact<O: Serialize>(fact: &Fact<O>, doc: Option<&Doc>) -> Result<(), Error> {
	let Some(proof) = &fact.proof else {
		return Ok(());
	};
	proof
		.verify(&fact.author, &fact.op)
		.map_err(Error::invalid)?;
	if !doc.is_some_and(|doc| doc.node_by_key(&proof.node).is_some()) {
		return Err(Error::refused(format!(
			"The fact from '{}' is signed by a node this box's record doesn't name, \
			 so this box won't write it down.",
			fact.author
		)));
	}
	Ok(())
}

/// **The carriage half's one JSON shape**: a whole cargo as the wire's
/// values, or none of it.
///
/// One fact that doesn't serialize drops the whole answer — the caller
/// keeps every fact it already holds and asks again on the next tick —
/// because half a cargo would land half a log. It is a drop with a line in
/// the log, never an `expect`: a fact is ordinary JSON by construction, but
/// a door that unwinds on one odd op would take down the union ride this
/// box carries, and a panic buys nothing `None` does not.
pub fn cargo_json<O: Serialize>(
	facts: impl IntoIterator<Item = Fact<O>>,
) -> Option<Vec<serde_json::Value>> {
	let mut cargo = Vec::new();
	for fact in facts {
		match serde_json::to_value(&fact) {
			Ok(value) => cargo.push(value),
			Err(err) => {
				warn!(
					"Dropping a whole cargo: a fact from '{}' doesn't serialize as \
					 JSON: {err}",
					fact.author
				);
				return None;
			},
		}
	}
	Some(cargo)
}

/// **What a schema teaches the fact lane.**
///
/// Separate from [`Schema`] on purpose: a `Schema` method with a default
/// that lies would be worse than a missing bound. Every sealing service's
/// schema in this tree implements it; [`Fold::fold_over`] is the separate,
/// optional step from *a* fold to *a fold that can start from a checkpoint's
/// base* — the one a trim behind that base needs.
pub trait Fold: Schema {
	/// The op's stable name under its author. `(author, op_id)` is what
	/// idempotence keys on, so two facts a schema considers different must
	/// never carry the same id for one author.
	///
	/// It need not be an author-minted proquint: a schema whose ops don't
	/// carry one yet can name the op by its canonical bytes, as long as the
	/// name is stable across the replicas that must agree.
	///
	/// **The default is that canonical spelling**: blake3 over the op's own
	/// serialized bytes, counter and all. It is a function of the op alone,
	/// so two replicas name one fact the same way with no shared clock and
	/// no shared table; a schema with an author-minted id overrides it with
	/// that id.
	fn op_id(op: &Self::Op) -> String {
		blake3::hash(&serde_json::to_vec(op).expect("a folded op is JSON"))
			.to_hex()
			.to_string()
	}

	/// **The fold**: a set of facts to state, with no dependence on arrival
	/// order, wall time, or local history.
	///
	/// The spine calls this with facts sorted by `(author, op_id)`. A fold
	/// that needs another order (chunk orders concurrent edits by
	/// `(base, op)`) re-sorts its own copy; the result must be a function of
	/// the *set*, and nothing else.
	fn fold(facts: &[Fact<Self::Op>]) -> Self::Data;

	/// **The fold from a base**: `base` is the fold of a log prefix, `tail`
	/// the facts after it — any order, but the spine hands the canonical
	/// `(author, op_id)` one — and the answer is the fold of the whole log.
	///
	/// `None` — the default — is a refusal, never a lie: this schema cannot
	/// fold a tail over a base summary, so the engine must keep every fact
	/// ([`Spine::oplog_trim_marks`] drops nothing without a base). A schema
	/// that answers `Some` owes the property: for every split,
	/// `fold(p ∪ t) == fold_over(fold(p), t)`. The schema's own property test
	/// is the gate; a summary too thin to fold over will show up as a red
	/// cell, not as a quietly wrong replica.
	fn fold_over(_base: &Self::Data, _tail: &[Fact<Self::Op>]) -> Option<Self::Data> {
		None
	}
}

impl<S: Fold> Spine<S> {
	/// Every fact this spine holds, in the log's own order, deduped by
	/// `(author, op_id)` — the form a union `Offer` is built from.
	///
	/// Local order is *not* canonical: two replicas may hold the same set in
	/// different orders, which is why [`Spine::fold`] re-sorts. What local
	/// order is for is the offer itself: an author's facts go over in the
	/// order their author minted them, and a receiver that wants a missed
	/// prefix can ask for it by name.
	pub fn facts(&self) -> Vec<Fact<S::Op>> {
		Self::facts_of(self.oplog_since(0, usize::MAX))
	}

	/// One entry as the fact shape — the one place the shape is built, so a
	/// proof can't be dropped on one path and kept on another.
	fn fact_of(entry: OpEntry<S::Op>) -> Fact<S::Op> {
		Fact {
			author: entry.actor,
			op: entry.op,
			proof: entry.proof,
		}
	}

	/// [`Spine::facts`] from entries already in hand, deduped by
	/// `(author, op_id)` — the first entry in log order wins.
	fn facts_of(entries: Vec<OpEntry<S::Op>>) -> Vec<Fact<S::Op>> {
		let mut seen = std::collections::BTreeSet::new();
		entries
			.into_iter()
			.filter_map(|entry| {
				let id = (entry.actor.clone(), S::op_id(&entry.op));
				seen.insert(id).then(|| Self::fact_of(entry))
			})
			.collect()
	}

	/// [`Spine::facts`] as the union verb names them: `(author, op id)`.
	pub fn held(&self) -> Vec<Held> {
		self
			.facts()
			.into_iter()
			.map(|fact| Held::new(fact.author, S::op_id(&fact.op)))
			.collect()
	}

	/// Whether `(author, op_id)` is already in this spine's log.
	pub fn has_fact(&self, author: &str, op_id: &str) -> bool {
		self.fact(author, op_id).is_some()
	}

	/// One fact by its union name, if this log holds it — [`Spine::cargo`]
	/// with one want. The bulk form walks the log once for its whole list.
	pub fn fact(&self, author: &str, op_id: &str) -> Option<Fact<S::Op>> {
		self.cargo(&[Held::new(author, op_id)]).pop()
	}

	/// The facts `want` names, in `want`'s order — the `Cargo` half, built
	/// the way [`client::journal::Journal::cargo`] builds the client's.
	///
	/// **The log is walked once, whatever the want count.** Every entry is
	/// named once up front, and the entries a want names are keyed by
	/// `(author, op_id)`, so a `Cargo` of up to
	/// [`UNION_MAX`](client::union::UNION_MAX) wants pays one pass, not one
	/// per want. A name this log doesn't hold is dropped; a name it holds
	/// twice answers with the first entry — the one [`Spine::facts`] keeps.
	pub fn cargo(&self, want: &[Held]) -> Vec<Fact<S::Op>> {
		if want.is_empty() {
			return Vec::new();
		}
		let named: std::collections::HashSet<(&str, &str)> = want
			.iter()
			.map(|held| (held.user.as_str(), held.op.as_str()))
			.collect();
		let mut by_name: std::collections::HashMap<Held, Fact<S::Op>> =
			std::collections::HashMap::new();
		for entry in self.oplog_since(0, usize::MAX) {
			let op_id = S::op_id(&entry.op);
			if named.contains(&(entry.actor.as_str(), op_id.as_str())) {
				by_name
					.entry(Held::new(entry.actor.clone(), op_id))
					.or_insert_with(|| Self::fact_of(entry));
			}
		}
		want
			.iter()
			.filter_map(|held| by_name.get(held).cloned())
			.collect()
	}

	/// **The state this spine's facts fold to** — the fold, pure, over the
	/// canonical order `(author, op_id)`.
	///
	/// **The base is the fold's prefix.** When a checkpoint installed one
	/// ([`Spine::install_base`]), this folds the base with the ops since its
	/// cut, so a trimmed front is still the whole state; without one it
	/// folds the whole (untrimmed) log. The two agree wherever a trim has
	/// happened, because a trim only ever drops inside a base.
	pub fn fold(&self) -> S::Data {
		let read = || -> Result<S::Data, String> {
			let txn = self.db.begin_read().map_err(|e| e.to_string())?;
			if let Some(data) = self.fold_txn(&txn) {
				return Ok(data);
			}
			Ok(S::fold(&Self::canonical_of(Self::oplog_since_read(
				&txn,
				0,
				usize::MAX,
			)?)))
		};
		read().unwrap_or_else(|e| {
			error!("The spine couldn't fold its log: {e}");
			S::fold(&self.canonical())
		})
	}

	/// **The fold off one caller read snapshot**: the newest base at its
	/// cut, plus the ops since — through [`Fold::fold_over`]. `None` is no
	/// base, or a schema that refuses one; a caller then folds the whole log
	/// (which no trim has touched, because a trim without a base drops
	/// nothing).
	pub fn fold_txn(&self, txn: &ReadTransaction) -> Option<S::Data> {
		let (seq, base) = self.base_of_read(txn)?;
		let tail = Self::oplog_since_read(txn, seq.saturating_sub(1), usize::MAX).ok()?;
		S::fold_over(&base, &Self::canonical_of(tail))
	}

	/// [`Spine::fold`] plus the seq it was taken at, off one read snapshot —
	/// what a checkpoint needs so the base it installs is the fold of
	/// exactly the prefix below that seq, and the ops at or after it ride as
	/// the delta ([`Sealer`](super::seal::Sealer)).
	pub fn fold_with_seq(&self) -> Result<(S::Data, u64), String> {
		let txn = self.db.begin_read().map_err(|e| e.to_string())?;
		let data = match self.fold_txn(&txn) {
			Some(data) => data,
			None => S::fold(&Self::canonical_of(Self::oplog_since_read(
				&txn,
				0,
				usize::MAX,
			)?)),
		};
		Ok((data, config_get_txn(&txn, K_NEXT_SEQ).unwrap_or(1)))
	}

	/// [`Spine::fold_txn`] against a caller's write transaction, so a union
	/// folds the base with the facts its own transaction just appended.
	fn fold_write_txn(&self, txn: &WriteTransaction) -> Option<S::Data> {
		let (seq, base) = Self::base_of_write(txn)?;
		let tail = Self::oplog_since_txn(txn, seq.saturating_sub(1), usize::MAX).ok()?;
		S::fold_over(&base, &Self::canonical_of(tail))
	}

	/// **Whether this fact may enter the log.** A proof must verify against
	/// the fact's own author and op; a spine with a signer installed
	/// (`docs/replication.md`, "Idempotence"'s production shape) refuses an unsigned
	/// fact outright, while a keyless spine — tests — takes one, which is
	/// why [`Fact::new`] still works there.
	///
	/// Enrollment is not checked here: whether the proving node may write
	/// this dataset is the receiving face's question (`doc.node_by_key`),
	/// one layer up.
	///
	/// Checked over the whole cargo before anything is written, so a cargo
	/// with one bad fact lands nothing — not even the good ones.
	fn admit(&self, fact: &Fact<S::Op>) -> Result<(), String> {
		match &fact.proof {
			Some(proof) => proof.verify(&fact.author, &fact.op),
			None if self.signs() => Err(format!(
				"The fact from '{}' carries no proof, and this box signs its facts — \
				 refusing it.",
				fact.author
			)),
			None => Ok(()),
		}
	}

	/// Whether this spine signs what it commits — i.e. a key was installed
	/// with [`Spine::sign_facts_with`].
	fn signs(&self) -> bool { self.facts_key.mlock().is_some() }

	/// **The append half [`Spine::apply_facts`] and
	/// [`Spine::union_facts_with`] share**: the known set is read from `txn`
	/// itself — never from a snapshot taken before it — every fact the log
	/// doesn't already hold is appended as its author's entry, at the next
	/// seqs and in the order given, and the next seq lands in `CONFIG` in the
	/// same transaction. Answers the fresh facts and the seq after the last
	/// of them, or `None` when nothing is new.
	///
	/// **Nothing is committed here.** A caller that got `Some` adds its own
	/// half (the rows) and commits; a caller that got `None` drops the
	/// transaction and aborts it, so the log stands exactly where it was.
	/// The in-memory [`Spine::oplog_end`] is the caller's to raise too, and
	/// only after the commit lands.
	// The appended facts and the log's new end, spelled where they are built.
	#[allow(
		clippy::type_complexity,
		reason = "the fold's own pair (facts, tail), spelled where it is built and handed back"
	)]
	fn append_facts_txn(
		&self,
		txn: &WriteTransaction,
		facts: &[Fact<S::Op>],
	) -> Result<Option<(Vec<Fact<S::Op>>, u64)>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		// The known set read from the writing transaction itself, so a
		// concurrent append cannot slip between the check and the insert.
		let known: std::collections::BTreeSet<(String, String)> =
			Self::oplog_since_txn(txn, 0, usize::MAX)?
				.into_iter()
				.map(|entry| (entry.actor, S::op_id(&entry.op)))
				.collect();
		let mut fresh: Vec<Fact<S::Op>> = Vec::new();
		let mut seen = std::collections::BTreeSet::new();
		for fact in facts {
			let id = (fact.author.clone(), S::op_id(&fact.op));
			if known.contains(&id) || !seen.insert(id) {
				continue;
			}
			fresh.push(fact.clone());
		}
		if fresh.is_empty() {
			return Ok(None);
		}
		let mut seq = self.next_seq.load(std::sync::atomic::Ordering::Relaxed);
		{
			let mut oplog = txn.open_table(OPLOG).map_err(|e| err(&e))?;
			// The local clock and the local seq: bookkeeping, never fold
			// input. One time per batch, as every commit has.
			let time = get_secs();
			for fact in &fresh {
				let entry = OpEntry {
					seq,
					time,
					actor: fact.author.clone(),
					op: fact.op.clone(),
					proof: fact.proof.clone(),
				};
				oplog
					.insert(seq, json(&entry)?.as_slice())
					.map_err(|e| err(&e))?;
				seq += 1;
			}
			drop(oplog);
			let mut config = txn.open_table(CONFIG).map_err(|e| err(&e))?;
			config
				.insert(K_NEXT_SEQ, json(&seq)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		Ok(Some((fresh, seq)))
	}

	/// **Adopts foreign facts.** Every `(author, op_id)` this log does not
	/// already hold is appended as its author's entry, in the order given —
	/// FIFO, so an author's run is not torn — in one durable transaction.
	/// Answers how many were new; a set already held appends nothing and is
	/// a no-op.
	///
	/// **The check and the insert are one transaction**
	/// ([`Spine::append_facts_txn`]): the known set is read from the write
	/// transaction itself, so an append that lands concurrently cannot slip
	/// between them and put the same fact in the log twice.
	///
	/// Every incoming fact is admitted first ([`Spine::admit`]), so a
	/// forged or unsigned cargo (the latter only on a signing spine)
	/// appends nothing. The rows are not touched: this is the repair-free
	/// append, and [`Spine::union_facts_with`] is the union receiver's
	/// one-transaction twin.
	pub fn apply_facts(&self, facts: &[Fact<S::Op>]) -> Result<usize, String> {
		if facts.is_empty() {
			return Ok(0);
		}
		for fact in facts {
			self.admit(fact)?;
		}
		let err = |e: &dyn std::fmt::Display| e.to_string();
		#[cfg(test)]
		at_the_write_edge();
		let txn = self.db.begin_write().map_err(|e| err(&e))?;
		let (fresh, seq) = match self.append_facts_txn(&txn, facts)? {
			Some(landed) => landed,
			None => {
				// Dropping an uncommitted redb transaction aborts it: the
				// log stands exactly where it was.
				drop(txn);
				return Ok(0);
			},
		};
		// The cached counters move with the log: the lock is taken *before*
		// the commit lands and held through the raise, so a seed (which
		// walks under the same lock) can never sit between the two — see
		// [`Spine::counters`].
		let mut counters = self.counters.mlock();
		txn.commit().map_err(|e| err(&e))?;
		Spine::<S>::raise_counters_for(&mut counters, &fresh);
		drop(counters);
		// Only now, when the seqs are on disk, does the in-memory counter
		// admit they exist.
		self
			.next_seq
			.store(seq, std::sync::atomic::Ordering::Relaxed);
		Ok(fresh.len())
	}

	/// **Append, fold, and write the fold's row diff — one durable
	/// transaction.** The union receiver's one call when the schema knows
	/// how to turn a fold into rows.
	///
	/// Where [`Spine::apply_facts`] stops at the log, this does the whole
	/// adoption at once: the append half ([`Spine::append_facts_txn`])
	/// lands the fresh facts, the canonical set is read from the *same* write
	/// transaction (so it includes what just landed), `rows_for` builds the
	/// row diff against the pre-write state, and `S::apply_rows` writes it —
	/// all before the commit. A crash can no longer leave rows behind the
	/// log, which boot trusts.
	///
	/// `rows_for` gets the transaction (so it can read the pre-write rows
	/// and, through [`Spine::oplog_since_txn`], the log as this transaction
	/// made it), the fresh facts in the order they arrived, and the fold.
	/// A refusal from `rows_for` aborts the transaction: nothing lands.
	///
	/// A cargo with nothing new is a no-op that still answers the fold —
	/// the rows already say what the log folds to, and `materialize` is the
	/// repair entry point for the day that is not true.
	pub fn union_facts_with<F>(
		&self,
		facts: &[Fact<S::Op>],
		rows_for: F,
	) -> Result<(usize, S::Data), String>
	where
		F: FnOnce(
			&redb::WriteTransaction,
			&[Fact<S::Op>],
			&S::Data,
		) -> Result<S::Rows, String>,
	{
		let err = |e: &dyn std::fmt::Display| e.to_string();
		if facts.is_empty() {
			return Ok((0, self.fold()));
		}
		// A refused cargo lands nothing, so every proof is checked before
		// the write transaction even opens.
		for fact in facts {
			self.admit(fact)?;
		}
		#[cfg(test)]
		at_the_write_edge();
		let txn = self.db.begin_write().map_err(|e| err(&e))?;
		let (fresh, seq) = match self.append_facts_txn(&txn, facts)? {
			Some(landed) => landed,
			None => {
				// Dropping an uncommitted redb transaction aborts it: the
				// log stands exactly where it was.
				drop(txn);
				return Ok((0, self.fold()));
			},
		};
		// The canonical set, read from this transaction: it is the state
		// the rows are about to be made to match.
		let data = match self.fold_write_txn(&txn) {
			Some(data) => data,
			None => S::fold(&Self::canonical_of(Self::oplog_since_txn(
				&txn,
				0,
				usize::MAX,
			)?)),
		};
		let rows = rows_for(&txn, &fresh, &data)?;
		S::apply_rows(&txn, &rows)?;
		// The cached counters move with the log: the lock is taken *before*
		// the commit lands and held through the raise, so a seed (which
		// walks under the same lock) can never sit between the two — see
		// [`Spine::counters`].
		let mut counters = self.counters.mlock();
		txn.commit().map_err(|e| err(&e))?;
		Spine::<S>::raise_counters_for(&mut counters, &fresh);
		drop(counters);
		// Only now, when the seqs are on disk, does the in-memory counter
		// admit they exist.
		self
			.next_seq
			.store(seq, std::sync::atomic::Ordering::Relaxed);
		Ok((fresh.len(), data))
	}

	/// [`Spine::apply_facts`], then the state the whole log folds to — the
	/// one call a union receiver makes per cargo when the schema has no row
	/// half yet.
	pub fn union_facts(&self, facts: &[Fact<S::Op>]) -> Result<(usize, S::Data), String> {
		let landed = self.apply_facts(facts)?;
		Ok((landed, self.fold()))
	}

	/// **The author's next local counter**: one past the highest of their
	/// facts this log holds — auth's `Stamped.counter` pattern
	/// (`docs/replication.md`, "Idempotence"), raised to the spine because a
	/// write-after-seeing must sort after what it saw, on any box.
	///
	/// The generic spine cannot read a counter out of `S::Op`; it does not
	/// have to. Under the fold contract an author's counters are the
	/// ordinals of their run — dense from 1, no gaps, no reuse — so the
	/// highest counter is the count of their facts, which is the mark
	/// [`Spine::marks`] computes. A schema that ever mints gappy counters
	/// would have to teach the spine how to read one.
	///
	/// **This reads the cached counters, never the log** (see `Spine`'s
	/// `counters`): the first call here seeds them with one `marks()` walk,
	/// and every append, absorb and trim after that keeps them exactly
	/// equal — so numbering a commit is one map lookup, where a walk per
	/// commit was O(n) per write, O(n²) per ingest, and a full parse every
	/// five seconds through the rows-only commits.
	pub fn next_counter(&self, author: &str) -> u64 {
		let mut counters = self.counters.mlock();
		let marks = counters.get_or_insert_with(|| self.marks());
		marks.get(author) + 1
	}

	/// **Numbers a batch of ops from one author's run**: one
	/// [`Spine::next_counter`] read, then one past each op minted after it — the
	/// stamp every service's write-through commit does before it hands the ops
	/// to [`Spine::commit`]/[`Spine::try_commit`].
	///
	/// `with` is the service's own constructor — `Stamped::new(counter, op)` in
	/// every slepau today — so the ops (and the counter [`Fold::op_id`] hashes
	/// inside them) are exactly what each service's spelled-out loop made; this
	/// only moves the loop to one home. An empty batch mints nothing and reads
	/// no counter: no op, no numbering, no walk.
	pub fn stamp<O>(
		&self,
		actor: &str,
		ops: Vec<O>,
		mut with: impl FnMut(u64, O) -> S::Op,
	) -> Vec<S::Op> {
		if ops.is_empty() {
			return Vec::new();
		}
		let mut counter = self.next_counter(actor);
		ops
			.into_iter()
			.map(|op| {
				let stamped = with(counter, op);
				counter += 1;
				stamped
			})
			.collect()
	}

	/// [`Spine::facts`] in the canonical order the fold is handed:
	/// sorted by `(author, op_id)`, deduped by the same pair.
	fn canonical(&self) -> Vec<Fact<S::Op>> {
		Self::canonical_of(self.oplog_since(0, usize::MAX))
	}

	/// [`Spine::facts_of`] in the canonical order the fold is handed.
	fn canonical_of(entries: Vec<OpEntry<S::Op>>) -> Vec<Fact<S::Op>> {
		// Keyed by (author, op id) while it sorts: the fold's own shape.
		#[allow(
			clippy::type_complexity,
			reason = "the sort key is (author, op id) — spelled at its one use"
		)]
		let mut keyed: Vec<((String, String), Fact<S::Op>)> = Self::facts_of(entries)
			.into_iter()
			.map(|fact| ((fact.author.clone(), S::op_id(&fact.op)), fact))
			.collect();
		keyed.sort_by(|a, b| a.0.cmp(&b.0));
		keyed.into_iter().map(|(_, fact)| fact).collect()
	}
}

// **The test-only view of the append's write edge**: `apply_facts` and
// `union_facts_with` run it after every proof is admitted and just before
// `begin_write` — the seam where a concurrent append lands, between the
// known-set check and the insert.
//
// A test arms it with a one-shot closure: the append it wants in that
// window. Both the call and the closure live under `#[cfg(test)]`, so
// production has no seam and pays nothing.
#[cfg(test)]
thread_local! {
	static WRITE_EDGE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
		std::cell::RefCell::new(None);
}

/// Runs the closure a test armed at [`WRITE_EDGE`], if any. The closure is
/// taken before it runs, so the append it performs cannot re-enter this.
#[cfg(test)]
fn at_the_write_edge() {
	let landing = WRITE_EDGE.with(|edge| edge.borrow_mut().take());
	if let Some(landing) = landing {
		landing();
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		error::Kind,
		spine::{
			tally::{Tally, TallyData, TallyOp},
			toy::{Toy, ToyData, ToyOp, ToyRows},
		},
		test_env::TmpDir,
	};

	type ToySpine = Spine<Toy>;

	fn tmp(test: &str) -> TmpDir { TmpDir::new("common_spine_facts", test) }

	fn spine_at(dir: &std::path::Path) -> ToySpine {
		let spine = Spine::open(&dir.join("spine.redb")).unwrap();
		spine.import(&Default::default()).unwrap();
		spine
	}

	fn key(byte: u8) -> FactKey { FactKey::from_bytes([byte; 32]) }

	fn put(author: &str, id: u64, text: &str) -> Fact<ToyOp> {
		Fact::new(author, ToyOp::Put {
			id,
			text: text.into(),
		})
	}

	fn rows_for(data: &ToyData) -> ToyRows {
		ToyRows {
			put: data.notes.clone(),
			del: Vec::new(),
		}
	}

	thread_local! {
		/// How many times [`CountingToy::op_id`] ran on this thread — the
		/// log walk, made countable (Q3's cost witness).
		static OP_IDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
	}

	/// [`Toy`] with `op_id` counted, so a cell can tell one walk of the log
	/// from one walk per want. Test-only: a production schema is uncounted.
	struct CountingToy;

	impl Fold for CountingToy {
		fn op_id(op: &ToyOp) -> String {
			OP_IDS.with(|calls| calls.set(calls.get() + 1));
			Toy::op_id(op)
		}

		fn fold(facts: &[Fact<ToyOp>]) -> ToyData { Toy::fold(facts) }
	}

	impl Schema for CountingToy {
		const SERVICE: &'static str = "counting_toy";
		type Data = ToyData;
		type Op = ToyOp;
		type Rows = ToyRows;

		fn rows_empty(rows: &ToyRows) -> bool { Toy::rows_empty(rows) }

		fn apply_rows(txn: &WriteTransaction, rows: &ToyRows) -> Result<(), String> {
			Toy::apply_rows(txn, rows)
		}

		fn import(txn: &WriteTransaction, data: &ToyData) -> Result<(), String> {
			Toy::import(txn, data)
		}

		fn export(txn: &ReadTransaction) -> Result<ToyData, String> { Toy::export(txn) }

		fn tables() -> &'static [&'static str] { Toy::tables() }

		fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
			Toy::table_len(txn, name)
		}

		fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
			Toy::cat(txn, id)
		}
	}

	#[test]
	fn facts_come_back_as_the_union_names_them() {
		let dir = tmp("names");
		let spine = spine_at(&dir);
		let seqs = spine.commit(
			Default::default(),
			vec![
				ToyOp::Put {
					id: 1,
					text: "a".into(),
				},
				ToyOp::Del { id: 9 },
			],
			"anna",
			true,
		);
		assert_eq!(seqs.len(), 2);

		let facts = spine.facts();
		assert_eq!(facts.len(), 2);
		assert_eq!(facts[0].author, "anna");
		assert_eq!(facts[1].op, ToyOp::Del { id: 9 });
		assert_eq!(spine.held(), vec![
			Held::new("anna", Toy::op_id(&facts[0].op)),
			Held::new("anna", Toy::op_id(&facts[1].op)),
		]);
		// The names are what a union want is answered by.
		assert!(spine.has_fact("anna", &Toy::op_id(&facts[0].op)));
		assert!(!spine.has_fact("john", &Toy::op_id(&facts[0].op)));
	}

	/// **The cargo contract** (Q3): `want` order, unknown names dropped,
	/// `(author, op_id)` the identity. The one-pass shape must answer exactly
	/// as the per-want lookup did.
	#[test]
	fn a_cargo_answers_in_want_order_and_drops_names_the_log_does_not_hold() {
		let dir = tmp("cargo_contract");
		let spine = spine_at(&dir);
		let ops = [
			("anna", ToyOp::Put {
				id: 1,
				text: "one".into(),
			}),
			("john", ToyOp::Put {
				id: 2,
				text: "two".into(),
			}),
			("anna", ToyOp::Put {
				id: 3,
				text: "three".into(),
			}),
		];
		for (author, op) in &ops {
			spine.commit(Default::default(), vec![op.clone()], author, true);
		}
		// John holds an op with anna's id too: the name is the pair, so the
		// same op under two authors is two facts.
		spine.commit(Default::default(), vec![ops[0].1.clone()], "john", true);

		let name = |i: usize| Held::new(ops[i].0, Toy::op_id(&ops[i].1));
		let asked = vec![
			name(2),
			Held::new("nobody", "babab_dabab"),
			name(0),
			name(1),
			name(0),
		];
		let cargo = spine.cargo(&asked);
		let got: Vec<(String, ToyOp)> = cargo
			.iter()
			.map(|fact| (fact.author.clone(), fact.op.clone()))
			.collect();
		assert_eq!(got, vec![
			("anna".into(), ops[2].1.clone()),
			("anna".into(), ops[0].1.clone()),
			("john".into(), ops[1].1.clone()),
			("anna".into(), ops[0].1.clone()),
		]);

		// `(author, op_id)` is the identity: john's copy is john's fact,
		// never anna's, and `fact`/`has_fact` agree with the bulk answer.
		let johns = Held::new("john", Toy::op_id(&ops[0].1));
		assert_eq!(spine.fact(&johns.user, &johns.op).unwrap().author, "john");
		let annas = Held::new("anna", Toy::op_id(&ops[0].1));
		assert_eq!(spine.fact(&annas.user, &annas.op).unwrap().author, "anna");
		assert!(spine.fact("nobody", "babab_dabab").is_none());
		assert!(!spine.has_fact("nobody", "babab_dabab"));
	}

	/// **One walk, not one per want** (Q3). `op_id` runs once per log entry
	/// per walk, so its count is a witness for the walk itself: the old
	/// `cargo` called `fact` per want and each `fact` walked the whole log
	/// (here `rows × wants` calls), where one pass stays under two walks.
	#[test]
	fn a_cargo_walks_the_log_once_however_many_names_it_wants() {
		let dir = tmp("one_walk");
		let spine = Spine::<CountingToy>::open(&dir.join("spine.redb")).unwrap();
		spine.import(&Default::default()).unwrap();
		let ops: Vec<ToyOp> = (0..16)
			.map(|i| ToyOp::Put {
				id: i,
				text: format!("note {i}"),
			})
			.collect();
		for op in &ops {
			spine.commit(Default::default(), vec![op.clone()], "anna", true);
		}

		// The last three, so a per-want walk is at its longest: each `fact`
		// would rescan almost the whole log.
		let want: Vec<Held> = [13usize, 14, 15]
			.iter()
			.map(|i| Held::new("anna", Toy::op_id(&ops[*i])))
			.collect();
		OP_IDS.with(|calls| calls.set(0));
		let cargo = spine.cargo(&want);
		let calls = OP_IDS.with(|calls| calls.get());
		assert_eq!(cargo.len(), want.len(), "every want is answered");
		assert!(
			calls <= 2 * ops.len(),
			"cargo named entries {calls} times for {} entries and {} wants; one \
			 walk may not multiply by the want count (the per-want shape cost {})",
			ops.len(),
			want.len(),
			ops.len() * want.len()
		);
	}

	#[test]
	fn applying_the_same_set_twice_changes_nothing() {
		let (dir_a, dir_b) = (tmp("union_a"), tmp("union_b"));
		let (a, b) = (spine_at(&dir_a), spine_at(&dir_b));
		a.commit(
			Default::default(),
			vec![ToyOp::Put {
				id: 1,
				text: "one".into(),
			}],
			"anna",
			true,
		);
		a.commit(
			Default::default(),
			vec![ToyOp::Put {
				id: 2,
				text: "two".into(),
			}],
			"john",
			true,
		);

		let facts = a.facts();
		let (landed, folded) = b.union_facts(&facts).unwrap();
		assert_eq!(landed, 2, "everything was new");
		assert_eq!(b.facts(), facts, "the logs agree");
		assert_eq!(folded, a.fold(), "and so do the folds");

		let end = b.oplog_end();
		let (again, refolded) = b.union_facts(&facts).unwrap();
		assert_eq!(again, 0, "a fact already held is not appended twice");
		assert_eq!(b.oplog_end(), end, "the log did not move");
		assert_eq!(refolded, folded, "and nothing changed");
	}

	/// Arms [`WRITE_EDGE`] with the append a second caller would commit at
	/// the write edge: one `apply_facts` of `fact`, through a shared handle.
	fn arm_write_edge(spine: &std::rc::Rc<ToySpine>, fact: Fact<ToyOp>) {
		let other = std::rc::Rc::clone(spine);
		WRITE_EDGE.with(|edge| {
			*edge.borrow_mut() = Some(Box::new(move || {
				assert_eq!(
					other.apply_facts(&[fact]).unwrap(),
					1,
					"the edge append is the one that lands"
				);
			}));
		});
	}

	/// **The known set is read inside the append's own write transaction.**
	/// The probe is the append a concurrent writer would commit at the write
	/// edge — after a check taken before the transaction would have read the
	/// log, before the transaction opens — and the fact must still land once:
	/// one entry, one mark. With the check outside the transaction this cell
	/// is red: the edge append is invisible to it, and the same fact is
	/// appended a second time.
	#[test]
	fn the_known_set_is_read_inside_the_write_transaction() {
		let dir = tmp("write_edge_apply");
		let spine = std::rc::Rc::new(spine_at(&dir));
		let fact = put("anna", 1, "once");
		arm_write_edge(&spine, fact.clone());

		assert_eq!(
			spine.apply_facts(std::slice::from_ref(&fact)).unwrap(),
			0,
			"the fact landed at the edge; this append has nothing new"
		);
		assert_eq!(spine.marks().get("anna"), 1, "one fact, one mark");
		assert_eq!(spine.oplog_end(), 2, "the log took exactly one entry");
		// Not the witness: `facts()` dedupes by `(author, op_id)`, so two
		// entries for one fact would still answer one fact.
		assert_eq!(spine.facts().len(), 1);
	}

	/// The same edge, through [`Spine::union_facts_with`]: its check already
	/// ran inside its write transaction, and it stays that way under the
	/// shared append half — the edge append lands, the union's own copy of
	/// the fact does not.
	#[test]
	fn the_union_appenders_known_set_is_read_at_the_same_edge() {
		let dir = tmp("write_edge_union");
		let spine = std::rc::Rc::new(spine_at(&dir));
		let fact = put("anna", 1, "once");
		arm_write_edge(&spine, fact.clone());

		let (landed, _) = spine
			.union_facts_with(
				std::slice::from_ref(&fact),
				|_, _, _| Ok(ToyRows::default()),
			)
			.unwrap();
		assert_eq!(
			landed, 0,
			"the fact landed at the edge; the union adds none"
		);
		assert_eq!(spine.marks().get("anna"), 1, "one fact, one mark");
		assert_eq!(spine.oplog_end(), 2, "the log took exactly one entry");
	}

	#[test]
	fn the_fold_does_not_depend_on_arrival_order() {
		let (dir_a, dir_b) = (tmp("order_a"), tmp("order_b"));
		let (a, b) = (spine_at(&dir_a), spine_at(&dir_b));
		let f1 = put("anna", 1, "anna's");
		let f2 = put("john", 1, "john's");
		let f3 = put("anna", 2, "anna's later");

		a.apply_facts(&[f1.clone(), f2.clone(), f3.clone()])
			.unwrap();
		b.apply_facts(&[f3, f1, f2]).unwrap();
		assert_eq!(a.fold(), b.fold(), "order is not part of the state");
		assert_eq!(
			b.fold(),
			Toy::fold(&[
				put("anna", 1, "anna's"),
				put("anna", 2, "anna's later"),
				put("john", 1, "john's"),
			]),
			"and the canonical order is `(author, op id)`, the same on every box"
		);
	}

	/// **The signed bytes are pinned** (best_practices §6.5): the domain,
	/// the lengths, and the op's canonical JSON, byte for byte. Two boxes
	/// agree on a proof only if both rebuild exactly these bytes from the
	/// same fact, so a change here is a wire change, not a formatting one.
	#[test]
	fn the_signed_bytes_are_pinned() {
		let op = ToyOp::Put {
			id: 7,
			text: "hi".into(),
		};
		let got = fact_payload("anna", &op).unwrap();
		let want: &[u8] = concat!(
			"talebox-fact-v1",
			"\x04\x00\x00\x00", // "anna", u32 little-endian
			"anna",
			"\x1f\x00\x00\x00", // the op JSON below, u32 little-endian
			r#"{"op":"put","id":7,"text":"hi"}"#,
		)
		.as_bytes();
		assert_eq!(got, want, "the signature covers these exact bytes");
	}

	#[test]
	fn a_proof_verifies_under_its_own_nodes_key_and_nothing_else() {
		let signing = key(7);
		let op = ToyOp::Put {
			id: 1,
			text: "a".into(),
		};
		let proof = Proof::sign(&signing, "anna", &op).unwrap();
		assert_eq!(proof.node, signing.public());
		proof.verify("anna", &op).unwrap();

		// The author is inside the signed bytes: the same op under another
		// name is not the fact that was signed.
		assert!(proof.verify("john", &op).is_err());
		// Neither is another op.
		let other = ToyOp::Put {
			id: 1,
			text: "b".into(),
		};
		assert!(proof.verify("anna", &other).is_err());
		// Nor a doctored signature.
		let mut bad = proof;
		bad.sig[0] ^= 1;
		assert!(bad.verify("anna", &op).is_err());
	}

	/// **The admission helper is the one home for the proof question**: a
	/// forged proof is `Invalid` whatever record is in force; a good proof
	/// with no record — or with a record that names another key — is
	/// `Refused`, because the next epoch could name the signer; and a record
	/// that does name the signer admits the fact.
	#[test]
	fn forged_and_mis_enrolled_proofs_refuse_with_the_kind_they_earn() {
		let op = ToyOp::Put {
			id: 1,
			text: "a".into(),
		};
		let signing = key(7);
		let signed = Fact::new("anna", op.clone())
			.with_proof(Proof::sign(&signing, "anna", &op).unwrap());

		// No record at all: nobody can say the signer may write, so refuse.
		let err = admit_fact(&signed, None).unwrap_err();
		assert_eq!(err.kind(), Kind::Refused, "{err}");
		// A record in force that names a different key: same answer.
		let stranger = Doc::bootstrap("north", key(9).public(), "camp");
		let err = admit_fact(&signed, Some(&stranger)).unwrap_err();
		assert_eq!(err.kind(), Kind::Refused, "{err}");
		// The record that names the signer admits the fact.
		let doc = Doc::bootstrap("north", signing.public(), "camp");
		admit_fact(&signed, Some(&doc)).unwrap();

		// A proof that covers another author is malformed bytes: `Invalid`,
		// and no record could change that.
		let forged = Fact::new("anna", op.clone())
			.with_proof(Proof::sign(&signing, "john", &op).unwrap());
		let err = admit_fact(&forged, Some(&doc)).unwrap_err();
		assert_eq!(err.kind(), Kind::Invalid, "{err}");

		// An unsigned fact is the spine's admission to make, not this one's.
		admit_fact(&Fact::new("anna", op), None).unwrap();
	}

	/// **The log carries the proof across a reboot.** A signed commit's
	/// entry holds it, `facts()` hands it back out of the file, and it is
	/// the same proof the op was signed with.
	#[test]
	fn a_signed_fact_rides_the_log_through_a_reboot() {
		let dir = tmp("proof_log");
		let signing = key(3);
		let spine = spine_at(&dir);
		spine.sign_facts_with(signing);
		let seqs = spine.commit(
			Default::default(),
			vec![ToyOp::Put {
				id: 1,
				text: "a".into(),
			}],
			"anna",
			true,
		);
		assert_eq!(seqs.len(), 1);

		let facts = spine.facts();
		let proof = facts[0].proof.clone().expect("the commit signed the fact");
		proof.verify("anna", &facts[0].op).unwrap();
		assert_eq!(
			spine.oplog_tail(1)[0].proof.as_ref(),
			Some(&proof),
			"the entry itself carries it"
		);

		drop(spine);
		let reopened = Spine::<Toy>::open(&dir.join("spine.redb")).unwrap();
		let after = reopened.facts();
		assert_eq!(
			after[0].proof.as_ref(),
			Some(&proof),
			"a reopen hands back the same bytes"
		);
	}

	/// **A signing spine refuses an unsigned fact, and a refused cargo
	/// lands nothing** — not the forged fact, and not the good one beside
	/// it.
	#[test]
	fn a_signing_spine_refuses_unsigned_facts_and_lands_nothing() {
		let (dir_a, dir_b) = (tmp("refuse_a"), tmp("refuse_b"));
		let (a, b) = (spine_at(&dir_a), spine_at(&dir_b));
		a.sign_facts_with(key(1));
		b.sign_facts_with(key(2));
		assert_eq!(
			a.commit(
				Default::default(),
				vec![ToyOp::Put {
					id: 1,
					text: "a".into(),
				}],
				"anna",
				true,
			)
			.len(),
			1
		);

		let signed = a.facts().remove(0);
		let unsigned = put("john", 2, "j");
		let end = b.oplog_end();
		let why = b
			.apply_facts(&[signed.clone(), unsigned])
			.expect_err("an unsigned fact is refused");
		assert!(why.contains("no proof"), "the refusal says why: {why}");
		assert_eq!(b.oplog_end(), end, "the refused cargo moved nothing");
		assert!(b.facts().is_empty());

		// The same cargo without the unsigned fact is taken whole.
		assert_eq!(b.apply_facts(&[signed]).unwrap(), 1);
		assert_eq!(b.facts().len(), 1);
	}

	/// A forged proof is refused the same way, and a keyless spine — the
	/// test shape — still takes unsigned facts, which is what lets every
	/// other test in this tree build facts with [`Fact::new`].
	#[test]
	fn a_forged_proof_lands_nothing_and_a_keyless_spine_still_takes_plain_facts() {
		let (dir_a, dir_b) = (tmp("forge_a"), tmp("forge_b"));
		let (a, b) = (spine_at(&dir_a), spine_at(&dir_b));
		a.sign_facts_with(key(1));
		a.commit(
			Default::default(),
			vec![ToyOp::Put {
				id: 1,
				text: "a".into(),
			}],
			"anna",
			true,
		);

		let mut forged = a.facts().remove(0);
		forged.op = ToyOp::Put {
			id: 1,
			text: "tampered".into(),
		};
		let end = b.oplog_end();
		let why = b
			.apply_facts(&[forged])
			.expect_err("the proof doesn't cover it");
		assert!(
			why.contains("doesn't verify"),
			"the refusal says why: {why}"
		);
		assert_eq!(b.oplog_end(), end, "a forged fact moved nothing");
		assert!(b.facts().is_empty());

		assert_eq!(
			b.apply_facts(&[put("john", 2, "plain")]).unwrap(),
			1,
			"a keyless spine takes an unsigned fact"
		);
	}

	/// **A proofless entry opens.** `proof` defaults to `None`, which is the
	/// shape a keyless spine's own `commit_txn` writes — the bool is whether
	/// there is a key, not which build wrote the row.
	#[test]
	fn a_proofless_entry_opens() {
		// A keyless spine's row: the op's tag and fields flattened beside the
		// entry's own, and no `proof` key at all.
		let json = r#"{"seq":7,"time":1,"actor":"anna","op":"put","id":1,"text":"a"}"#;
		let entry: OpEntry<ToyOp> = serde_json::from_str(json).unwrap();
		assert_eq!(entry.seq, 7);
		assert!(entry.proof.is_none(), "the keyless writer wrote no proof");
	}

	/// The author's next counter is one past their run, and one author's
	/// run never moves another's.
	#[test]
	fn the_next_counter_is_one_past_the_authors_run() {
		let dir = tmp("counter");
		let spine = spine_at(&dir);
		assert_eq!(spine.next_counter("anna"), 1, "nothing minted yet");
		spine.commit(
			Default::default(),
			vec![
				ToyOp::Put {
					id: 1,
					text: "a".into(),
				},
				ToyOp::Put {
					id: 2,
					text: "b".into(),
				},
			],
			"anna",
			true,
		);
		spine.commit(
			Default::default(),
			vec![ToyOp::Put {
				id: 3,
				text: "c".into(),
			}],
			"john",
			true,
		);
		assert_eq!(spine.next_counter("anna"), 3);
		assert_eq!(spine.next_counter("john"), 2);
		assert_eq!(spine.next_counter("nobody"), 1);
	}

	/// **The stamp loop's one home numbers a batch exactly as the copies
	/// did**: one [`Spine::next_counter`] read, then one past the last fact
	/// minted, and the next batch picks up where this one left off. This is
	/// the proof the shared stamp cannot move a signed counter — [`Fold::op_id`]
	/// hashes the counter inside the fact, and replicas compare that identity.
	#[test]
	fn stamp_numbers_a_batch_from_the_authors_run() {
		let dir = tmp("stamp");
		let spine = spine_at(&dir);
		// Pack the minted counter into the op so the test can read it back.
		let stamped = spine.stamp("anna", vec!["a", "b"], |counter, text| ToyOp::Put {
			id: counter,
			text: text.into(),
		});
		assert_eq!(stamped, vec![
			ToyOp::Put {
				id: 1,
				text: "a".into(),
			},
			ToyOp::Put {
				id: 2,
				text: "b".into(),
			},
		]);
		spine.commit(Default::default(), stamped, "anna", true);
		assert_eq!(spine.next_counter("anna"), 3, "the batch advanced the run");

		let again = spine.stamp("anna", vec!["c"], |counter, text| ToyOp::Put {
			id: counter,
			text: text.into(),
		});
		assert_eq!(again, vec![ToyOp::Put {
			id: 3,
			text: "c".into(),
		}]);

		// An empty batch mints nothing — and reads no counter to say so.
		let none = spine.stamp("anna", Vec::<&str>::new(), |counter, _| ToyOp::Del {
			id: counter,
		});
		assert!(none.is_empty());
	}

	/// **The counter cache answers what the walk would, and stops walking.**
	/// A commit numbers its ops from [`Spine::next_counter`]; after the one
	/// seeding walk every answer must equal a from-scratch [`Spine::marks`]
	/// — author for author — and must not touch the op-log at all.
	#[test]
	fn the_counter_cache_matches_marks_and_stops_walking() {
		let dir = tmp("counter_cache");
		let spine = spine_at(&dir);
		assert_eq!(spine.next_counter("anna"), 1, "the seed's own answer");

		let walks = crate::spine::oplog_walks();
		spine.commit(
			Default::default(),
			vec![
				ToyOp::Put {
					id: 1,
					text: "a".into(),
				},
				ToyOp::Put {
					id: 2,
					text: "b".into(),
				},
			],
			"anna",
			true,
		);
		spine.commit(
			Default::default(),
			vec![ToyOp::Put {
				id: 3,
				text: "c".into(),
			}],
			"john",
			true,
		);
		// A rows-only commit mints no counter and moves nothing
		spine.commit(ToyRows::default(), Vec::new(), "anna", true);
		assert_eq!(spine.next_counter("anna"), 3);
		assert_eq!(spine.next_counter("john"), 2);
		assert_eq!(spine.next_counter("nobody"), 1, "an author with no facts");
		assert_eq!(
			crate::spine::oplog_walks(),
			walks,
			"every answer came from the cache"
		);

		// …and each answer is exactly the walk's
		let marks = spine.marks();
		for author in ["anna", "john", "nobody"] {
			assert_eq!(
				spine.next_counter(author),
				marks.get(author) + 1,
				"{author}"
			);
		}
	}

	/// The cache rides the union lanes too: a cargo absorbed through
	/// [`Spine::apply_facts`] (the repair half) and one landed through
	/// [`Spine::union_facts_with`] (the receiver's one transaction) both
	/// raise each carrying author's counter.
	#[test]
	fn absorbed_and_adopted_facts_raise_the_counter_cache() {
		let (dir_a, dir_b) = (tmp("counter_absorb_a"), tmp("counter_absorb_b"));
		let (a, b) = (spine_at(&dir_a), spine_at(&dir_b));
		a.commit(
			Default::default(),
			vec![ToyOp::Put {
				id: 1,
				text: "a".into(),
			}],
			"anna",
			true,
		);
		let cargo = a.facts();

		// An absorb, on a box seeded before the cargo lands
		assert_eq!(b.next_counter("anna"), 1);
		assert_eq!(b.apply_facts(&cargo).unwrap(), 1);
		assert_eq!(b.next_counter("anna"), 2, "the absorbed author moved");
		assert_eq!(b.marks().get("anna") + 1, 2, "…exactly as the walk says");

		// An adopt, on a fresh box
		let (dir_c, dir_d) = (tmp("counter_adopt_c"), tmp("counter_adopt_d"));
		let (c, d) = (spine_at(&dir_c), spine_at(&dir_d));
		c.commit(
			Default::default(),
			vec![ToyOp::Put {
				id: 2,
				text: "b".into(),
			}],
			"zoe",
			true,
		);
		let cargo = c.facts();
		assert_eq!(d.next_counter("zoe"), 1);
		let (landed, _) = d
			.union_facts_with(&cargo, |_, fresh, data| {
				assert_eq!(fresh.len(), 1, "the fresh fact rides to `rows_for`");
				Ok(rows_for(data))
			})
			.unwrap();
		assert_eq!(landed, 1);
		assert_eq!(d.next_counter("zoe"), 2, "the adopted author moved");
		assert_eq!(d.marks().get("zoe") + 1, 2);
	}

	/// **One transaction**: after `union_facts_with`, the rows already say
	/// what the log folds to — no materialize, no second write. A reopen
	/// (which trusts rows) proves it; a replay is a no-op.
	#[test]
	fn the_rows_land_with_the_facts_in_one_transaction() {
		let (dir_a, dir_b) = (tmp("one_txn_a"), tmp("one_txn_b"));
		let (a, b) = (spine_at(&dir_a), spine_at(&dir_b));
		a.commit(
			Default::default(),
			vec![
				ToyOp::Put {
					id: 1,
					text: "one".into(),
				},
				ToyOp::Put {
					id: 2,
					text: "two".into(),
				},
			],
			"anna",
			true,
		);

		let facts = a.facts();
		let (landed, data) = b
			.union_facts_with(&facts, |_txn, fresh, data| {
				assert_eq!(fresh.len(), 2, "the fresh facts ride to `rows_for`");
				Ok(rows_for(data))
			})
			.unwrap();
		assert_eq!(landed, 2);
		assert_eq!(data, a.fold());

		// No materialize call anywhere: reopen the file and ask the rows.
		drop(b);
		let reopened = Spine::<Toy>::open(&dir_b.join("spine.redb")).unwrap();
		assert_eq!(
			reopened.export().unwrap(),
			a.fold(),
			"the rows already fold the log"
		);

		// A replay appends nothing, writes no rows, and still answers the
		// fold.
		let (again, refolded) = reopened
			.union_facts_with(&facts, |_, _, _| Ok(ToyRows::default()))
			.unwrap();
		assert_eq!(again, 0, "a fact already held is not appended twice");
		assert_eq!(refolded, data, "and the fold didn't move");
	}

	fn tally(author: &str, key: &str, by: i64) -> Fact<TallyOp> {
		Fact::new(author, TallyOp::Add {
			key: key.into(),
			by,
		})
	}

	/// **The fold does not end at the trim.** A checkpoint's base is the
	/// fold's prefix, kept durably; after the front of the log goes,
	/// [`Spine::fold`] folds the base with the ops since and answers what the
	/// whole log would have. Before the base existed, the same trim left a
	/// fold of the tail alone — the founder's roster gone from every reader.
	#[test]
	fn the_fold_after_a_trim_is_the_fold_of_the_whole() {
		let dir = tmp("base_fold");
		let spine = Spine::<Tally>::open(&dir.join("spine.redb")).unwrap();
		spine.import(&TallyData::default()).unwrap();
		let prefix = vec![
			tally("anna", "a", 2),
			tally("john", "b", 1),
			tally("anna", "b", 3),
		];
		let tail = vec![tally("john", "a", 5), tally("anna", "a", -1)];
		for fact in &prefix {
			spine.apply_facts(std::slice::from_ref(fact)).unwrap();
		}
		// A capable seal lane's order: the fold at the cut, installed, then the
		// trim behind it.
		let base = spine.fold();
		spine.install_base(spine.oplog_end(), &base).unwrap();
		let trimmed = spine.oplog_trim_marks(spine.oplog_end(), None);
		assert_eq!(trimmed.dropped, 3, "the fixture must actually trim");
		assert!(spine.facts().is_empty(), "the prefix is gone from the log");

		for fact in &tail {
			spine.apply_facts(std::slice::from_ref(fact)).unwrap();
		}
		let mut all: Vec<Fact<TallyOp>> = prefix.into_iter().chain(tail).collect();
		all.sort_by_key(|fact| (fact.author.clone(), Tally::op_id(&fact.op)));
		assert_eq!(
			spine.fold(),
			Tally::fold(&all),
			"base + tail is the fold of the whole"
		);
	}
}
