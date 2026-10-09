//! The checkpoint + delta seal lane (docs/persistence.md, "Checkpoints,
//! deltas, trim").
//!
//! The pool lane seals **checkpoint + ops-since**, never a whole snapshot
//! per seal. The pool's CDC dedup makes the unchanged `data` prefix free
//! across seals, so bytes-in-pool are proportional to change — while each
//! head stays self-contained: fold `data`, replay `ops`, no multi-head
//! reassembly.
//!
//! One heuristic, one trim rule derived from it, no independent timers:
//! checkpoint when [`CHECKPOINT_OPS`] ops accumulated — or a
//! [`CHECKPOINT_ROW_SHARE`]th of the corpus, once that is the larger
//! number — or a day passed with at least one op, plus one free
//! checkpoint on clean shutdown, so every clean restart is a fresh base.
//! The trim is the lane's one gate: after [`Spine::checkpoint_at`] records
//! the base, [`Sealer::checkpoint`] drops behind it only what the live
//! floor proves — [`Sealer::set_floor`], read off the peers' heads by the
//! backup loop — one trim, one gate (`docs/persistence.md`, "Checkpoints, deltas, trim").
//!
//! ## What the addresses depend on (docs/ram.md, D6)
//!
//! The whole lane rests on one assumption: **the same state seals to the
//! same addresses**. Break it and nothing fails — every head still verifies,
//! every restore still works — while each seal stores a fresh copy of a
//! corpus the pool already held, until the disk goes.
//!
//! Five things decide those addresses, and only two of them are ours:
//!
//! | | what it decides | version |
//! |---|---|---|
//! | `serde_json` (+ `ryu`, `itoa`) | the plaintext's own bytes: float rendering, escapes, key order | `1.0.151` / `1.0.23` / `1.0.18` |
//! | `fastcdc` + `pool::chunker::CHUNKER_VERSION` | where the plaintext is cut | `5.0.0` / `1` |
//! | `zstd` (really `zstd-sys`'s bundled libzstd) | the compressed bytes at level 3 | `0.14.0` / `2.1.0+zstd.1.5.7` |
//! | `blake3` | the address of the sealed bytes, and the nonce derived from the plaintext | `1.8.7` |
//! | this envelope's field order | which bytes CDC sees, and therefore what dedups across seals | [`SPINE_SEAL_FORMAT`] |
//!
//! `[workspace.dependencies]` cannot pin most of that: `ryu`, `itoa` and
//! `zstd-sys` are transitive, and `zstd-sys` — the one that actually emits
//! the compressed bytes — is two levels down. **`Cargo.lock` is the pin**,
//! and it is committed for exactly this reason.
//!
//! When one of them moves anyway, the honest answer is not "revert": a
//! re-seal is fine and safe. What you owe is *knowing you did it* — after
//! the bump, this box's next seal shares no chunk with anything it or any
//! peer wrote before, so the pool grows by a full copy of every dataset and
//! the family's boxes stop deduping against each other until they are all on
//! the new build. Plan the disk for it, and say so in the release notes.
//!
//! `pool::canon` is what tells you: one fixture, one fixed key, four
//! constants, and a failure message naming which of the five moved. It is
//! the only comparison in the tree that reaches across builds — every other
//! byte-identity test in this repo (this module's
//! `a_streamed_envelope_is_the_buffered_one`, kurji's
//! `two_serializations_of_one_state_are_the_same_bytes`) compares two runs
//! of the *same* build, so a dependency bump moves both sides together and
//! they stay green.

use std::{
	fmt, fs, io,
	path::{Path, PathBuf},
	sync::Arc,
};

use log::info;
use pool::head::Marks;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::{Checkpoint, Fold, OpEntry, Schema, Spine};
use crate::utils::SECS_IN_DAY;

/// The envelope's format marker — every head this build reads carries one,
/// and its value is the fence: [`fold_pool_head`] refuses a number above
/// this one by name ([`HeadError::FromTheFuture`]), before it folds a
/// single field.
pub const SPINE_SEAL_FORMAT: u32 = 1;
/// Checkpoint when this many ops accumulated since the last one — the
/// **floor**, for a corpus small enough that a quarter of it is fewer.
pub const CHECKPOINT_OPS: u64 = 10_000;
/// …scaled by the corpus above that floor: one op per this many rows
/// (docs/ram.md, S4).
///
/// A fold costs the *whole* corpus — every op folded into `data` scatters
/// across the id space, so nearly every CDC chunk re-cuts and the next
/// seal re-encrypts and re-stores all of it. What triggers one therefore
/// has to grow with the corpus, or a mass ingest into a big spine spends
/// its life re-sealing: at 274k records a quarter is ~68k ops, four times
/// fewer full re-seals than the flat 10k. A quarter and not the whole
/// thing because the ops tail rides every head until the next fold, and a
/// bounded fraction of the corpus is what keeps a boot's replay bounded
/// too.
pub const CHECKPOINT_ROW_SHARE: u64 = 4;
/// …or when this long passed *and* at least one op landed.
pub const CHECKPOINT_SECS: u64 = SECS_IN_DAY;

/// What a seal writes: the checkpoint's Data spliced in verbatim (already
/// serialized — the CDC-stable prefix), the ops since it serialized fresh.
#[derive(Serialize)]
struct EnvelopeOut<'a, O> {
	spine_seal: u32,
	checkpoint_seq: u64,
	data: &'a RawValue,
	ops: &'a [OpEntry<O>],
}

/// What a boot reads back — `checkpoint_seq` rides along for
/// [`from_pool_head_with_end`]'s cursor; the fold itself never needs it.
/// `spine_seal` is not a field here on purpose: [`fold_pool_head`] has
/// already read it off the raw value and refused the future before this
/// shape is ever asked to parse.
#[derive(Deserialize)]
struct EnvelopeIn<D, O> {
	checkpoint_seq: u64,
	data: D,
	ops: Vec<OpEntry<O>>,
}

/// The one field a head is *probed* for, before anything corpus-sized is
/// built from it (docs/ram.md, S5).
///
/// This used to be `serde_json::Value`: the whole head parsed into a tree
/// of boxed nodes — 5–10× the head's size in heap — only to read one
/// number off the top and throw the tree away. At 274k records that is
/// ~2 GB at boot, and at 1M it is an OOM loop on the one day recovery
/// matters. Serde skips every other field without allocating, and the
/// number itself is borrowed straight out of the input as raw text, so
/// "`spine_seal` is 'banana', not a format" still says what it found.
#[derive(Deserialize)]
struct Probe<'a> {
	#[serde(borrow, default)]
	spine_seal: Option<&'a RawValue>,
}

/// A pool head's bytes back into `(Data, ops)` — the boot ladder's half.
/// An envelope folds (Data, then the service replays the ops via its own
/// apply).
// The seal's own pair — an alias would name it in two places.
#[allow(
	clippy::type_complexity,
	reason = "the fold's own pair (data, ops), spelled where the seal hands it over"
)]
pub fn from_pool_head<S: Schema>(
	bytes: &[u8],
) -> Result<(S::Data, Vec<OpEntry<S::Op>>), String> {
	from_pool_head_with_end::<S>(bytes).map(|(data, ops, _)| (data, ops))
}

/// [`from_pool_head`] plus where the writer's op-log ended when it sealed:
/// the last riding op's seq + 1, or the checkpoint's cut when none rode.
/// The CLI's `verify` compares this against a stopped spine's `oplog_end`.
#[allow(
	clippy::type_complexity,
	reason = "the fold's own triple (data, ops, end), spelled where the seal hands it over"
)]
pub fn from_pool_head_with_end<S: Schema>(
	bytes: &[u8],
) -> Result<(S::Data, Vec<OpEntry<S::Op>>, Option<u64>), String> {
	fold_pool_head::<S>(bytes).map_err(|e| e.to_string())
}

/// Why a pool head's bytes didn't fold — the two refusals a boot has to
/// tell apart from "no head at all", because neither may become an empty
/// default (`boot::ladder`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadError {
	/// The envelope's format is newer than this build reads. Promise 10's
	/// "old code never reads data from the future", one layer inside the
	/// pool head: the head's own format fence (`pool::PoolError::
	/// FromTheFuture`) guards the sealed bytes, this one guards what the
	/// spine put in them.
	FromTheFuture { format: u32, reads: u32 },
	/// Bytes that verified and still don't fold as the envelope this build
	/// reads — torn bytes, or a pre-`family.md` head with no `spine_seal`.
	Parse(String),
}

impl fmt::Display for HeadError {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::FromTheFuture { format, reads } => write!(
				f,
				"this spine seal is format {format}, this build reads {reads} — a newer \
				 build sealed it; upgrade first"
			),
			Self::Parse(why) => write!(f, "{why}"),
		}
	}
}

/// [`from_pool_head_with_end`] with the refusal typed, so a boot can
/// refuse by name. The format number is read **before** the envelope is
/// folded: a newer build's envelope may well parse under today's field
/// names, and folding it anyway is exactly reading data from the future.
///
/// A head with no `spine_seal` at all is the pre-`family.md` plain-Data
/// spelling — this build reads envelopes only, so it refuses
/// ([`HeadError::Parse`]) rather than folding it as an empty world.
///
/// Two scans, not a tree: [`Probe`] for the format, then the real shape
/// straight off the same bytes. Nothing between the head on disk and the
/// `Data` a boot keeps is ever resident (docs/ram.md, S5).
#[allow(
	clippy::type_complexity,
	reason = "the fold's own triple (data, ops, end), spelled where the seal hands it over"
)]
pub fn fold_pool_head<S: Schema>(
	bytes: &[u8],
) -> Result<(S::Data, Vec<OpEntry<S::Op>>, Option<u64>), HeadError> {
	let err = |e: &dyn fmt::Display| HeadError::Parse(e.to_string());
	let probe: Probe = serde_json::from_slice(bytes).map_err(|e| err(&e))?;
	let Some(format) = probe.spine_seal else {
		return Err(HeadError::Parse(
			"no `spine_seal`: a pre-`family.md` head, which this build doesn't \
			 read"
				.into(),
		));
	};
	let format = serde_json::from_str::<u64>(format.get())
		.ok()
		.and_then(|v| u32::try_from(v).ok())
		.ok_or_else(|| {
			HeadError::Parse(format!("`spine_seal` is {}, not a format", format.get()))
		})?;
	if format > SPINE_SEAL_FORMAT {
		return Err(HeadError::FromTheFuture {
			format,
			reads: SPINE_SEAL_FORMAT,
		});
	}
	let env: EnvelopeIn<S::Data, S::Op> =
		serde_json::from_slice(bytes).map_err(|e| err(&e))?;
	let end = env
		.ops
		.last()
		.map(|entry| entry.seq + 1)
		.unwrap_or(env.checkpoint_seq);
	Ok((env.data, env.ops, Some(end)))
}

/// How many op-log entries [`EnvelopeReader`] serializes per read of the
/// log. Big enough that a 277k-entry log is ~140 range walks and not
/// 277k, small enough that the page is a few hundred KB of buffer —
/// `CHUNK_MAX` is 256 KiB, so a page is about one chunk's worth of work.
const OPS_PAGE: usize = 2_000;

/// The seal lane's stateful half: the newest checkpoint's Data, spooled
/// once and reused by every seal until the next checkpoint replaces it —
/// a seal between checkpoints serializes only the ops.
///
/// **The schema must fold over a base** ([`Fold`], audited by the
/// compiler) and be able to name an empty one (`S::Data: Default`), which
/// is the cheap capability probe: a schema that refuses
/// `fold_over(&default, &[])` keeps the streaming, fact-keeping path
/// ([`Sealer::checkpoint`]) rather than install a base it cannot fold.
pub struct Sealer<S: Fold>
where
	S::Data: Default,
{
	spine: Arc<Spine<S>>,
	/// The newest checkpoint and the **file** holding its serialized Data
	/// (docs/ram.md, S2).
	///
	/// This was a `Vec<u8>` resident for the life of the process: 180 MB
	/// on the dev box, re-parsed and re-copied by every seal. It is a
	/// spool beside the spine's redb now — same directory, same disk,
	/// same plaintext as the truth already living there — and a seal
	/// streams it rather than holding it. The trade is one corpus-sized
	/// file on disk instead of one corpus-sized allocation in RAM, on a
	/// box whose whole problem is the second one.
	///
	/// **Never read across a boot.** `Sealer::new` starts at `None`, so a
	/// spool left by a previous run is ignored and re-cut: the tables are
	/// the only thing that says which checkpoint a file holds, and a
	/// stale one would seal a head labelled with a seq its `data` doesn't
	/// match. For the same reason **one `Sealer` per spine** is the
	/// invariant (the loop makes exactly one): two would rename over each
	/// other's name and each would go on believing its own `Checkpoint`.
	base: Option<(Checkpoint, PathBuf)>,
	/// `(checkpoint_seq, oplog_end)` as of the last seal that *landed* —
	/// [`Sealer::nothing_to_seal`]'s whole state. `None` until one has, so
	/// the first seal after a boot always runs.
	sealed: Option<(u64, u64)>,
	/// The live floor the next checkpoint's trim may drop to
	/// ([`Sealer::set_floor`]) — `None` is no wire and no peers, where the
	/// checkpoint gate alone applies.
	floor: Option<Marks>,
}

/// The spool is process state, not history: a clean exit takes it away
/// so a stopped box isn't holding a corpus-sized plaintext export it
/// will never read again. A crash leaves one behind, which costs disk
/// until the next boot's first seal overwrites it and nothing else.
impl<S: Fold> Drop for Sealer<S>
where
	S::Data: Default,
{
	fn drop(&mut self) {
		if let Some((_, path)) = &self.base {
			fs::remove_file(path).ok();
		}
	}
}

impl<S: Fold> Sealer<S>
where
	S::Data: Default,
{
	pub fn new(spine: Arc<Spine<S>>) -> Self {
		Self {
			spine,
			base: None,
			sealed: None,
			floor: None,
		}
	}

	/// **The floor the next checkpoint's trim may drop to** — the live marks
	/// the seal lane read off its peers ([`pool::head::Heads::live_marks`]).
	/// `None` is no wire and no peers: the checkpoint gate alone applies.
	/// Sticky until the next call, so a shutdown checkpoint uses the same
	/// floor as the seal before it.
	pub fn set_floor(&mut self, floor: Option<Marks>) { self.floor = floor; }

	/// This spine's per-author marks — the coverage every sealed head this
	/// lane mints carries ([`Spine::marks`], `pool::head::Applied`).
	pub fn marks(&self) -> Marks { self.spine.marks() }

	/// **A seal with nothing to say costs nothing** (docs/ram.md, S1).
	///
	/// True when neither the newest checkpoint nor the op-log's end has
	/// moved since the last landed seal, and no checkpoint is due. The
	/// envelope those three facts produce is the one already in the pool,
	/// byte for byte — so building it would be a full CDC scan, a
	/// zstd+AEAD pass over the whole checkpoint and ~1900 filesystem
	/// touches to write nothing. That was kurji's pegged core at idle.
	///
	/// Safe against GC by reachability: GC marks from the heads, and the
	/// head this seal would have re-minted references nothing the standing
	/// one doesn't. (The dedup-hit clock touch in [`pool::store::Store::
	/// put`] exists for the seal-races-GC window, which a seal that never
	/// starts cannot be in.)
	pub fn nothing_to_seal(&self, now: u64) -> bool {
		let Some((seq, end)) = self.sealed else {
			return false;
		};
		!self.checkpoint_due(now) && self.newest().0 == seq && self.spine.oplog_end() == end
	}

	/// Records that a seal landed — what [`Sealer::nothing_to_seal`] reads.
	/// Called only for a seal that finished: a budget-paused one covered
	/// part of the bytes, and skipping the resume would leave the pool
	/// holding half an envelope with no head.
	pub fn note_sealed(&mut self) {
		self.sealed = Some((self.newest().0, self.spine.oplog_end()));
	}

	/// The policy: `ops_since_checkpoint > `[`Sealer::op_budget`] OR
	/// `24 h elapsed && at least 1 op`.
	pub fn checkpoint_due(&self, now: u64) -> bool {
		let (seq, time) = self.newest();
		let ops = self.spine.oplog_end().saturating_sub(seq);
		ops > self.op_budget() || (ops >= 1 && now >= time.saturating_add(CHECKPOINT_SECS))
	}

	/// How many ops may pile up before folding them pays for itself:
	/// [`CHECKPOINT_OPS`] on a small spine, a
	/// [`CHECKPOINT_ROW_SHARE`]th of the corpus once that is more.
	///
	/// Read fresh every time rather than cached, because the number this
	/// scales against is exactly what a mass ingest is changing while it
	/// runs — and it is one `len()` per state table, which redb answers
	/// off the table header.
	fn op_budget(&self) -> u64 {
		CHECKPOINT_OPS.max(self.spine.core_rows() / CHECKPOINT_ROW_SHARE)
	}

	/// Cuts a checkpoint now: the fold at this seq becomes the **base**, both
	/// spooled beside the spine and installed durably, the bookkeeping is
	/// recorded, and the log behind the cut is trimmed through the one gate
	/// ([`Spine::oplog_trim_marks`]) with the floor the lane set. A withheld
	/// trim is logged, never an error.
	///
	/// **The base goes down before the trim**, so a crash between the two
	/// leaves untrimmed facts — a visible disk cost — never a log that has
	/// lost the prefix of its own fold.
	///
	/// **A schema that does not fold over a base keeps the streaming path**:
	/// the spool is the rows export, no base is installed, and the gate
	/// behind it drops nothing (the cap is zero). Capability is probed on the
	/// empty Data first — an O(1) question — so an incapable schema never
	/// pays for a corpus-sized fold it cannot use; the real Data is probed
	/// again before a base is installed.
	pub fn checkpoint(&mut self, now: u64) -> Result<Checkpoint, String> {
		let path = self.spool_path();
		if S::fold_over(&S::Data::default(), &[]).is_some() {
			return self.checkpoint_folded(now, path);
		}
		let seq = self.write_spool(&path)?;
		let cp = self.spine.checkpoint_at(seq, now)?;
		self.base = Some((cp, path));
		Ok(cp)
	}

	/// The capable path: the base-aware fold is the checkpoint's Data — the
	/// only shape that carries whatever ordering keys the fold over it needs
	/// — and [`Spine::install_base`] lands it before the trim.
	///
	/// **It asks the honest base reader before it folds**
	/// (the 2026-09-11 review, Q6): a base row that is there and won't
	/// read is not "no base", and `fold_with_seq` cannot refuse — it would fold
	/// the log without the prefix a trim already dropped, and this checkpoint
	/// would install that fold as the next base. [`Spine::base`]'s `Err` is
	/// this path's `Err`, at the price of one extra parse of the base row on a
	/// due checkpoint.
	///
	/// **This path holds one `S::Data` resident and then its JSON row**
	/// ([`Spine::install_base`]'s serialization): a fold over a base is a
	/// `Data` in and a `Data` out ([`Fold::fold_over`]), and the base format
	/// is one row on purpose. That runs when a checkpoint is **due**, not on
	/// every seal. **The capable set in this tree is auth and kurji** — both
	/// override `fold_over`, and the model `Tally` does too. Auth's Data is
	/// the roster, the knobs and the fold's ordering witness, an
	/// accounts-sized set, not the corpus this lane's RAM rule is about
	/// (docs/ram.md, S4; the 2026-09-11 review, Q4). **Kurji's Data is the
	/// records corpus**, so a kurji checkpoint does hold one corpus and then
	/// its JSON row — and a schema whose Data *is* a corpus that grew a
	/// `fold_over` owes a streaming base install. Kurji's trim landed
	/// 2026-09-22 (`docs/family_services.md`'s kurji section) and that
	/// install is named still owed in `docs/timeline.md`.
	fn checkpoint_folded(&mut self, now: u64, path: PathBuf) -> Result<Checkpoint, String> {
		self.spine.base()?;
		let (data, seq) = self.spine.fold_with_seq()?;
		if S::fold_over(&data, &[]).is_none() {
			// The schema's answer depends on the data: it refuses the real
			// base, so it keeps the rows path rather than a base it can't fold.
			let seq = self.write_spool(&path)?;
			let cp = self.spine.checkpoint_at(seq, now)?;
			self.base = Some((cp, path));
			return Ok(cp);
		}
		self.write_spool_data(&path, &data)?;
		self.spine.install_base(seq, &data)?;
		let cp = self.spine.checkpoint_at(seq, now)?;
		self.trim(cp.seq);
		self.base = Some((cp, path));
		Ok(cp)
	}

	/// The lane's one trim: everything the checkpoint covers that the live
	/// floor proves. One `info!` per withheld author — nothing errors, a
	/// withheld trim is the system working (`docs/persistence.md`,
	/// "Checkpoints, deltas, trim").
	fn trim(&self, keep_from: u64) {
		let trimmed = self.spine.oplog_trim_marks(keep_from, self.floor.as_ref());
		if trimmed.dropped > 0 {
			info!(
				"Checkpoint at seq {keep_from} trimmed {} op-log entrie(s) behind it.",
				trimmed.dropped
			);
		}
		for (author, mark) in &trimmed.withheld {
			info!(
				"Keeping '{author}'s facts below the checkpoint: no live seal \
				 covers mark {mark} yet."
			);
		}
	}

	/// `<spine>.checkpoint.json` — one name, overwritten in place, so the
	/// spool is bounded at one corpus and never a directory of them.
	fn spool_path(&self) -> PathBuf {
		let mut path = self.spine.path().as_os_str().to_owned();
		path.push(".checkpoint.json");
		PathBuf::from(path)
	}

	/// The checkpoint's Data into the spool, answering the seq it was cut
	/// at — [`Spine::export_writer_with_seq`] straight into the file, so
	/// neither a corpus-sized `Data` nor a corpus-sized `Vec<u8>` ever
	/// exists.
	///
	/// Through [`crate::init::write_atomic_with`] and not a plain create:
	/// the spool being overwritten is the one the *standing* base points
	/// at, so a serialization that dies half way would otherwise leave the
	/// current base torn under a `Sealer` that still believes in it. The
	/// temp-then-rename means a failure leaves the old base exactly where
	/// it was, and an in-flight seal reading the old inode never notices
	/// the swap.
	fn write_spool(&self, path: &Path) -> Result<u64, String> {
		let mut seq = 0u64;
		crate::init::write_atomic_with(path, |out| {
			seq = self
				.spine
				.export_writer_with_seq(out)
				.map_err(std::io::Error::other)?;
			Ok(())
		})
		.map_err(|e| format!("Spooling the checkpoint to {path:?}: {e}"))?;
		Ok(seq)
	}

	/// The checkpoint's Data into the spool, atomically — the capable path's
	/// twin of [`Sealer::write_spool`], where the Data is the base-aware fold
	/// the caller already holds and cannot be re-derived from the rows.
	fn write_spool_data(&self, path: &Path, data: &S::Data) -> Result<(), String> {
		crate::init::write_atomic_with(path, |out| {
			serde_json::to_writer(out, data).map_err(std::io::Error::other)
		})
		.map_err(|e| format!("Spooling the checkpoint to {path:?}: {e}"))
	}

	/// The clean-shutdown checkpoint: only when something happened since
	/// the newest one — a restart cycle with nothing to say records
	/// nothing.
	pub fn checkpoint_if_dirty(&mut self, now: u64) -> Result<Option<Checkpoint>, String> {
		if self.spine.oplog_end() > self.newest().0 {
			return self.checkpoint(now).map(Some);
		}
		Ok(None)
	}

	/// One seal's bytes, as a stream — **what production seals**
	/// (docs/ram.md, S2). Takes the checkpoint first when the policy says
	/// one is due.
	///
	/// The reader owns everything it needs (an `Arc` on the spine, an open
	/// handle on the spool), so it crosses onto a blocking thread without
	/// borrowing the `Sealer` that made it, and the checkpoint it streams
	/// is the inode that was open when it was made even if a later
	/// checkpoint renames a new spool over the name.
	pub fn envelope_reader(&mut self, now: u64) -> Result<EnvelopeReader<S>, String> {
		self.ensure_base(now)?;
		if self.checkpoint_due(now) {
			self.checkpoint(now)?;
		}
		let (cp, path) = self.base.as_ref().expect("ensure_base filled it");
		EnvelopeReader::open(self.spine.clone(), cp.seq, path)
	}

	/// [`Sealer::envelope_reader`]'s buffered twin: the whole envelope in
	/// one `Vec`, the way this lane built it before it streamed.
	///
	/// Kept because it is the **reference** the streamed bytes are
	/// asserted against (`a_streamed_envelope_is_the_buffered_one`). Those
	/// bytes are a pool address: two producers that drift are silent dedup
	/// loss, and the only defence is one of them being simple enough to
	/// read in a breath and compared against the other on every run.
	pub fn envelope(&mut self, now: u64) -> Result<Vec<u8>, String> {
		self.ensure_base(now)?;
		if self.checkpoint_due(now) {
			self.checkpoint(now)?;
		}
		let (cp, path) = self.base.as_ref().expect("ensure_base filled it");
		let bytes = fs::read(path).map_err(|e| format!("Reading {path:?}: {e}"))?;
		let ops = self.spine.oplog_since(cp.seq.saturating_sub(1), usize::MAX);
		let data: &RawValue = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
		serde_json::to_vec(&EnvelopeOut {
			spine_seal: SPINE_SEAL_FORMAT,
			checkpoint_seq: cp.seq,
			data,
			ops: &ops,
		})
		.map_err(|e| e.to_string())
	}

	/// The first seal after a boot has no spool it may believe in.
	///
	/// **A capable schema re-spools its durable base when the newest
	/// checkpoint names its cut** — the base is where the fold's ordering
	/// keys live, and the rows never carry them, so re-exporting would seal a
	/// base that cannot fold. Anything else (no base, a base whose cut the
	/// checkpoint list doesn't name, a crash's stray ops) cuts a fresh one.
	///
	/// **An incapable schema** re-exports the rows when a clean shutdown
	/// left the log exactly at the newest checkpoint, and otherwise cuts a
	/// fresh one; both are the path this lane always had.
	fn ensure_base(&mut self, now: u64) -> Result<(), String> {
		if self.base.is_some() {
			return Ok(());
		}
		let newest = self.spine.checkpoints().last().copied();
		if S::fold_over(&S::Data::default(), &[]).is_some() {
			// The base row is asked, not assumed: an unreadable one is not
			// "no base" (Q6), and re-spooling a fold past it would seal a head
			// whose base cannot be folded. `?` refuses this seal.
			let base = self.spine.base()?;
			if let (Some((seq, data)), Some(cp)) = (base, newest)
				&& seq == cp.seq
			{
				let path = self.spool_path();
				self.write_spool_data(&path, &data)?;
				self.base = Some((cp, path));
				return Ok(());
			}
			return self.checkpoint(now).map(|_| ());
		}
		if let Some(cp) = newest {
			// The cheap gate first: seqs only grow, so a log already past
			// the newest checkpoint cannot re-export into it — that is a
			// crash's stray ops and it needs a fresh cut, not a corpus-sized
			// export thrown away. The seq is checked again *after* the
			// export because that one comes off the same read snapshot as
			// the bytes, and a commit racing in has to land in the
			// ops-since rather than silently inside the base.
			if self.spine.oplog_end() == cp.seq {
				let path = self.spool_path();
				let seq = self.write_spool(&path)?;
				if seq == cp.seq {
					self.base = Some((cp, path));
					return Ok(());
				}
			}
		}
		self.checkpoint(now).map(|_| ())
	}

	/// The newest checkpoint's `(seq, time)` — the cached one while the
	/// process runs, the stored list's tail right after a boot, and the
	/// "nothing yet" floor (seq 1, the dawn of time) on a fresh spine.
	fn newest(&self) -> (u64, u64) {
		self
			.base
			.as_ref()
			.map(|(cp, _)| (cp.seq, cp.time))
			.or_else(|| self.spine.checkpoints().last().map(|cp| (cp.seq, cp.time)))
			.unwrap_or((1, 0))
	}
}

/// One envelope, byte by byte on demand — [`Sealer::envelope_reader`]'s
/// half of S2.
///
/// The stages are exactly what `EnvelopeOut` serializes, in exactly that
/// order: the object's head, the checkpoint spool verbatim, the op-log in
/// [`OPS_PAGE`]-sized pages, the tail. Nothing corpus-sized is resident
/// at any point — the spool is a file handle and the ops are one page —
/// and the bytes are the buffered path's byte for byte, which is the only
/// reason old heads and new heads dedup against each other
/// (`a_streamed_envelope_is_the_buffered_one`).
pub struct EnvelopeReader<S: Schema> {
	spine: Arc<Spine<S>>,
	/// The spool, opened when the reader was made: a checkpoint cut later
	/// renames a new file over the name, and this handle goes on reading
	/// the one whose seq the head claims.
	data: io::BufReader<fs::File>,
	/// Bytes waiting to go out — the head, one page of ops, the tail. The
	/// spool never passes through here; it is copied straight to the
	/// caller's buffer.
	buf: Vec<u8>,
	pos: usize,
	stage: Stage,
	/// The op-log cursor: the last seq written out. The next page is
	/// everything after it.
	cursor: u64,
	/// Whether an op has been written, i.e. whether the next one needs the
	/// comma that `serde_json` would have put between array elements.
	wrote_op: bool,
}

/// Where an [`EnvelopeReader`] is in the envelope.
enum Stage {
	/// Copying the spool through — the `"data"` value.
	Data,
	/// Paging the op-log into the `"ops"` array.
	Ops,
	/// The tail is out (or on its way out); there is nothing after it.
	Done,
}

impl<S: Schema> EnvelopeReader<S> {
	fn open(spine: Arc<Spine<S>>, seq: u64, spool: &Path) -> Result<Self, String> {
		let file = fs::File::open(spool)
			.map_err(|e| format!("Opening the checkpoint spool {spool:?}: {e}"))?;
		Ok(Self {
			spine,
			data: io::BufReader::new(file),
			// The head, exactly as `serde_json` writes the first two fields
			buf: format!(
				"{{\"spine_seal\":{SPINE_SEAL_FORMAT},\"checkpoint_seq\":{seq},\"data\":"
			)
			.into_bytes(),
			pos: 0,
			stage: Stage::Data,
			// `oplog_since` is exclusive, and the ops that ride a
			// checkpoint's envelope are the ones at or after its cut
			cursor: seq.saturating_sub(1),
			wrote_op: false,
		})
	}

	/// The next page of ops into the buffer; `false` when the log is
	/// spent. Bounded on purpose: `oplog_since(cursor, usize::MAX)` is
	/// what collected 277,091 entries into one `Vec` when seals fell
	/// behind, and a head with that many ops is exactly the head nobody
	/// can afford to build twice.
	///
	/// **Each page is its own read snapshot**, which is where this differs
	/// from the buffered twin's single collect. Ops landing *while* the
	/// stream runs are welcome — they only make the head cover more than
	/// it promised. A **trim** would not be: the lane's checkpoint drops
	/// entries behind the floor-proven cut, so a checkpoint cut mid-stream
	/// could take ops out of the middle of this array and leave a fold that
	/// replays a gap. Nothing can: one `Sealer` per spine, and it holds
	/// `&mut self` from the first byte of the envelope to the last. A future
	/// caller that gives a second writer the power to checkpoint owes this
	/// reader a read transaction of its own.
	fn page(&mut self) -> io::Result<bool> {
		let ops = self.spine.oplog_since(self.cursor, OPS_PAGE);
		let Some(last) = ops.last() else {
			return Ok(false);
		};
		self.cursor = last.seq;
		self.buf.clear();
		self.pos = 0;
		for entry in &ops {
			if self.wrote_op {
				self.buf.push(b',');
			}
			self.wrote_op = true;
			serde_json::to_writer(&mut self.buf, entry).map_err(io::Error::other)?;
		}
		Ok(true)
	}

	/// Queues literal bytes — the separators the stages are glued with.
	fn queue(&mut self, bytes: &[u8]) {
		self.buf.clear();
		self.buf.extend_from_slice(bytes);
		self.pos = 0;
	}
}

impl<S: Schema> io::Read for EnvelopeReader<S> {
	fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
		if out.is_empty() {
			return Ok(0);
		}
		loop {
			// Whatever is buffered goes first, in every stage — that is
			// what keeps the order of the object's fields honest.
			if self.pos < self.buf.len() {
				let n = out.len().min(self.buf.len() - self.pos);
				out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
				self.pos += n;
				return Ok(n);
			}
			match self.stage {
				Stage::Data => {
					let n = self.data.read(out)?;
					if n > 0 {
						return Ok(n);
					}
					self.stage = Stage::Ops;
					self.queue(br#","ops":["#);
				},
				Stage::Ops => {
					if !self.page()? {
						self.stage = Stage::Done;
						self.queue(b"]}");
					}
				},
				Stage::Done => return Ok(0),
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use std::io::Read;

	use pool::{Budget, Pool};

	use super::{
		super::{BASE, K_BASE, tally::*, toy::*},
		*,
	};
	use crate::{spine::facts::FactKey, test_env::TmpDir, utils::get_secs};

	fn setup(test: &str) -> (TmpDir, Arc<Spine<Toy>>) {
		let dir = TmpDir::new("common_spine_seal", test);
		let spine = Arc::new(Spine::open(&dir.join("spine.redb")).unwrap());
		spine.import(&ToyData::default()).unwrap();
		(dir, spine)
	}

	fn put(spine: &Spine<Toy>, id: u64, text: &str) {
		let mut rows = ToyRows::default();
		rows.put.push((id, text.into()));
		let seqs = spine.commit(
			rows,
			vec![ToyOp::Put {
				id,
				text: text.into(),
			}],
			"",
			true,
		);
		assert_eq!(seqs.len(), 1);
	}

	/// A corpus in one transaction: `ids` notes and the ops that made
	/// them. Big enough to span several CDC chunks without `ids.len()`
	/// fsyncs.
	fn fill(spine: &Spine<Toy>, ids: std::ops::Range<u64>, text: &str) {
		let mut rows = ToyRows::default();
		let mut ops = Vec::new();
		for id in ids {
			// The id rides in the text so the corpus varies the way a real
			// one does — a chunker fed the same sentence 10,000 times finds
			// boundaries where a real DB wouldn't.
			let text = format!("{text} {id}");
			rows.put.push((id, text.clone()));
			ops.push(ToyOp::Put { id, text });
		}
		spine.commit(rows, ops, "", true);
	}

	/// Everything an [`EnvelopeReader`] has to say, in one `Vec`.
	fn drain(mut reader: EnvelopeReader<Toy>) -> Vec<u8> {
		let mut out = Vec::new();
		reader.read_to_end(&mut out).unwrap();
		out
	}

	/// `n` ops in one commit — a burst, without `n` transactions.
	fn burst(n: u64) -> Vec<ToyOp> {
		(0..n)
			.map(|id| ToyOp::Put {
				id,
				text: String::new(),
			})
			.collect()
	}

	/// One `Tally` op in its own commit — the base-capable schema's [`put`].
	fn add(spine: &Spine<Tally>, key: &str, by: i64) {
		let seqs = spine.commit(
			TallyRows::default(),
			vec![TallyOp::Add {
				key: key.into(),
				by,
			}],
			"",
			true,
		);
		assert_eq!(seqs.len(), 1);
	}

	fn tally_seqs(spine: &Spine<Tally>) -> Vec<u64> {
		spine
			.oplog_since(0, usize::MAX)
			.iter()
			.map(|e| e.seq)
			.collect()
	}

	/// The envelope is checkpoint + ops-since; folding it reproduces the
	/// writer's state.
	#[test]
	fn the_envelope_folds_back_to_the_writers_state() {
		let (_dir, spine) = setup("envelope");
		let now = get_secs();
		put(&spine, 1, "a");
		let mut sealer = Sealer::new(spine.clone());

		// First seal: a fresh base — the checkpoint covers the op, no delta
		let bytes = sealer.envelope(now).unwrap();
		let (data, ops) = from_pool_head::<Toy>(&bytes).unwrap();
		assert_eq!(data.notes, vec![(1, "a".into())]);
		assert!(ops.is_empty(), "the checkpoint just covered everything");

		// Later ops ride the same base as deltas
		put(&spine, 2, "b");
		put(&spine, 1, "a2");
		let bytes = sealer.envelope(now).unwrap();
		let (mut data, ops) = from_pool_head::<Toy>(&bytes).unwrap();
		assert_eq!(data.notes, vec![(1, "a".into())], "the base didn't move");
		assert_eq!(ops.len(), 2, "the change rides as ops");
		for entry in &ops {
			data.apply(&entry.op);
		}
		assert_eq!(
			data,
			spine.export().unwrap(),
			"base + ops = the writer's state"
		);
	}

	/// **A signed spine's ops ride the envelope with their proofs** — the
	/// entry shape this lane serializes is the fact lane's, and the two
	/// envelope producers still agree byte for byte over it.
	#[test]
	fn a_signed_envelope_carries_each_facts_proof() {
		let (_dir, spine) = setup("signed");
		let now = get_secs();
		let signing = FactKey::from_bytes([9; 32]);
		let node = signing.public();
		spine.sign_facts_with(signing);
		put(&spine, 1, "a");
		let mut sealer = Sealer::new(spine.clone());
		sealer.checkpoint(now).unwrap(); // the base holds note 1
		put(&spine, 2, "b");

		let streamed = drain(sealer.envelope_reader(now).unwrap());
		let buffered = sealer.envelope(now).unwrap();
		assert_eq!(
			streamed, buffered,
			"proofs don't split the two producers' bytes"
		);
		let (data, ops) = from_pool_head::<Toy>(&buffered).unwrap();
		assert_eq!(data.notes, vec![(1, "a".into())], "the base holds note 1");
		assert_eq!(ops.len(), 1, "note 2 rides as a delta");
		let proof = ops[0]
			.proof
			.clone()
			.expect("the entry kept its proof through the envelope");
		proof.verify(&ops[0].actor, &ops[0].op).unwrap();
		assert_eq!(proof.node, node);
	}

	/// One heuristic: over the op budget, or a day with at least one op.
	/// And the shutdown checkpoint is free only when something happened.
	#[test]
	fn the_checkpoint_policy_counts_ops_and_days() {
		let (_dir, spine) = setup("policy");
		let day_one = 1_700_000_000u64;
		let mut sealer = Sealer::new(spine.clone());
		put(&spine, 1, "a");
		sealer.envelope(day_one).unwrap(); // the base, cut at day one

		// Nothing new: never due, not even a day later
		assert!(!sealer.checkpoint_due(day_one + CHECKPOINT_SECS + 1));

		// One op: due only once the day has passed
		put(&spine, 2, "b");
		assert!(!sealer.checkpoint_due(day_one + CHECKPOINT_SECS - 1));
		assert!(sealer.checkpoint_due(day_one + CHECKPOINT_SECS));

		// A burst: due immediately once past the op budget
		assert_eq!(
			sealer.op_budget(),
			CHECKPOINT_OPS,
			"two notes: the flat floor"
		);
		spine.commit(ToyRows::default(), burst(CHECKPOINT_OPS), "", true);
		assert!(
			sealer.checkpoint_due(day_one),
			"over the op budget, no day needed"
		);

		// The clean-shutdown checkpoint
		assert!(sealer.checkpoint_if_dirty(day_one).unwrap().is_some());
		assert_eq!(
			sealer.checkpoint_if_dirty(day_one).unwrap(),
			None,
			"nothing new, nothing recorded"
		);

		// **And the budget scales with the corpus** (docs/ram.md, S4). The
		// spine above held two notes, so the flat floor decided everything
		// asserted so far. Give it 80k rows and folding them costs 80k
		// rows: 10k ops no longer buys that, 20k does.
		let mut rows = ToyRows::default();
		for id in 0..80_000u64 {
			rows.put.push((id, String::new()));
		}
		spine.commit(rows, vec![], "", true);
		assert_eq!(sealer.op_budget(), 20_000, "a quarter of 80k rows");
		spine.commit(ToyRows::default(), burst(CHECKPOINT_OPS + 1), "", true);
		assert!(
			!sealer.checkpoint_due(day_one),
			"10k ops doesn't fold an 80k-row spine any more"
		);
		spine.commit(ToyRows::default(), burst(CHECKPOINT_OPS), "", true);
		assert!(sealer.checkpoint_due(day_one), "…and 20k does");
		// The day rule is untouched by any of it: one op and a day is
		// still a fold, however big the corpus got.
		sealer.checkpoint(day_one).unwrap();
		spine.commit(ToyRows::default(), burst(1), "", true);
		assert!(!sealer.checkpoint_due(day_one));
		assert!(sealer.checkpoint_due(day_one + CHECKPOINT_SECS));
	}

	/// **The checkpoint's trim is the base it just cut** (C3). With no floor
	/// — no wire, no peers — the lane's one gate drops every op the
	/// checkpoint's base covers; the seq counter and the marks ledger never
	/// rewind. [`Tally`] is the base-capable model: an incapable schema
	/// (like [`Toy`]) installs no base and keeps every fact instead.
	#[test]
	fn a_checkpoint_trims_to_the_base_it_just_cut() {
		let dir = TmpDir::new("common_spine_seal", "trim");
		let spine = Arc::new(Spine::<Tally>::open(&dir.join("spine.redb")).unwrap());
		spine.import(&TallyData::default()).unwrap();
		let now = get_secs();
		let mut sealer = Sealer::new(spine.clone());
		for key in ["a", "b", "c"] {
			add(&spine, key, 1);
		}
		sealer.checkpoint(now).unwrap(); // cut at seq 4
		assert!(
			tally_seqs(&spine).is_empty(),
			"the base covers every op behind it"
		);

		for key in ["d", "e"] {
			add(&spine, key, 1);
		}
		sealer.checkpoint(now).unwrap(); // cut at seq 6
		assert!(
			tally_seqs(&spine).is_empty(),
			"and the next cut takes the run behind it too"
		);

		add(&spine, "f", 1);
		sealer.checkpoint(now).unwrap(); // cut at seq 7
		assert!(tally_seqs(&spine).is_empty());
		assert_eq!(spine.checkpoints().len(), 3);
		assert_eq!(spine.oplog_end(), 7, "the seq counter never rewinds");
		assert_eq!(
			spine.marks().get(""),
			6,
			"the dropped counts are remembered: six ops landed"
		);
		assert_eq!(
			spine.fold().counts.values().sum::<i64>(),
			6,
			"and the base still folds the whole tally"
		);
	}

	/// **A checkpoint refuses over a base row that won't read**
	/// (the 2026-09-11 review, Q6). `fold_with_seq` cannot tell
	/// "no base" from "an unreadable one" — it would fold the trimmed log
	/// without its prefix — and `install_base` would then make that fold the
	/// next base. The lane asks [`Spine::base`] first and refuses.
	#[test]
	fn a_checkpoint_refuses_over_an_unreadable_base() {
		let dir = TmpDir::new("common_spine_seal", "base_unreadable");
		let spine = Arc::new(Spine::<Tally>::open(&dir.join("spine.redb")).unwrap());
		spine.import(&TallyData::default()).unwrap();
		let now = get_secs();
		for key in ["a", "b"] {
			add(&spine, key, 1);
		}
		let mut sealer = Sealer::new(spine.clone());
		sealer.checkpoint(now).unwrap();
		assert_eq!(spine.checkpoints().len(), 1);
		assert!(matches!(spine.base(), Ok(Some(_))), "the base is readable");

		// The row is there and won't parse.
		let txn = spine.db.begin_write().unwrap();
		{
			let mut table = txn.open_table(BASE).unwrap();
			table.insert(K_BASE, b"not a base row".as_slice()).unwrap();
		}
		txn.commit().unwrap();

		// A fresh Sealer — no cached base — asks before it folds…
		let mut sealer = Sealer::new(spine.clone());
		let err = sealer
			.envelope_reader(now)
			.err()
			.expect("an unreadable base refuses the seal");
		assert!(err.contains("base row"), "the refusal says why: {err}");

		// …and the shutdown path goes straight to `checkpoint`, which asks
		// too before `fold_with_seq` can lose the prefix.
		add(&spine, "c", 1);
		let err = sealer.checkpoint_if_dirty(now).unwrap_err();
		assert!(err.contains("base row"), "the refusal says why: {err}");
		assert_eq!(spine.checkpoints().len(), 1, "no checkpoint was recorded");
	}

	/// A clean shutdown's checkpoint is the next boot's base — no new
	/// checkpoint recorded when nothing moved since; a crash's stray ops
	/// force a fresh one (the old base's bytes died with the process).
	#[test]
	fn a_restart_reuses_the_clean_shutdown_checkpoint() {
		let (_dir, spine) = setup("restart");
		let now = get_secs();
		put(&spine, 1, "a");
		let mut sealer = Sealer::new(spine.clone());
		sealer.checkpoint(now).unwrap();
		let before = spine.checkpoints();

		// A new process: a fresh Sealer with no cached bytes
		let mut sealer = Sealer::new(spine.clone());
		let bytes = sealer.envelope(now).unwrap();
		let (data, ops) = from_pool_head::<Toy>(&bytes).unwrap();
		assert_eq!(spine.checkpoints(), before, "no checkpoint was added");
		assert_eq!(data, spine.export().unwrap());
		assert!(ops.is_empty());

		// But ops that landed before a *crash* force a fresh base
		put(&spine, 2, "b");
		let mut sealer = Sealer::new(spine.clone());
		sealer.envelope(now).unwrap();
		assert_eq!(
			spine.checkpoints().len(),
			before.len() + 1,
			"a fresh base was cut"
		);
	}

	/// **A seal with nothing to say costs nothing** (docs/ram.md, S1).
	/// Two seals with no writes between them: the second has the same
	/// checkpoint and the same op-log end, so it would re-mint the head
	/// already in the pool — a full CDC scan and a zstd+AEAD pass to write
	/// nothing. It is skipped, and any real change un-skips it.
	#[test]
	fn a_seal_with_nothing_to_say_is_skipped() {
		let (_dir, spine) = setup("noop");
		let now = get_secs();
		let mut sealer = Sealer::new(spine.clone());

		// Before the first seal there is nothing to compare against
		put(&spine, 1, "a");
		assert!(!sealer.nothing_to_seal(now), "the first seal always runs");

		let first = sealer.envelope(now).unwrap();
		sealer.note_sealed();
		assert!(
			sealer.nothing_to_seal(now),
			"nothing moved: the second seal has the same bytes to say"
		);
		// …and they really are the same bytes — the skip loses nothing
		assert_eq!(first, sealer.envelope(now).unwrap());

		// One op is enough to un-skip it
		put(&spine, 2, "b");
		assert!(!sealer.nothing_to_seal(now), "an op is news");
		sealer.envelope(now).unwrap();
		sealer.note_sealed();

		// A due checkpoint un-skips it too, even with no new op: the fold
		// changes what the envelope says about the same state.
		assert!(
			!sealer.nothing_to_seal(now + CHECKPOINT_SECS),
			"a due checkpoint is news"
		);
	}

	/// The envelope carries its own format number, and a reader refuses one
	/// from a newer build **by name** rather than folding whatever fields
	/// it happens to recognise (FED-8). Today's shape with a bumped number
	/// is the sharpest case: every field parses, and it must still refuse.
	#[test]
	fn an_envelope_from_a_newer_build_is_refused_by_name() {
		let (_dir, spine) = setup("future");
		put(&spine, 1, "a");
		let mut sealer = Sealer::new(spine.clone());
		let bytes = sealer.envelope(get_secs()).unwrap();
		let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
		value["spine_seal"] = serde_json::json!(SPINE_SEAL_FORMAT + 1);
		let future = serde_json::to_vec(&value).unwrap();

		let err = from_pool_head::<Toy>(&future).expect_err("a newer format is refused");
		assert!(
			err.contains("newer") || err.contains("upgrade"),
			"the refusal says what to do: {err}"
		);
		assert_eq!(
			fold_pool_head::<Toy>(&future).unwrap_err(),
			HeadError::FromTheFuture {
				format: SPINE_SEAL_FORMAT + 1,
				reads: SPINE_SEAL_FORMAT,
			}
		);

		// …and torn bytes are the other refusal, told apart from the future
		// so a boot can say which it hit.
		let torn = br#"{"spine_seal":1,"checkpoint_seq":1,"data":{"notes":"no"},"ops":[]}"#;
		assert!(matches!(
			fold_pool_head::<Toy>(torn).unwrap_err(),
			HeadError::Parse(_)
		));
	}

	/// **The streamed envelope is the buffered envelope** (docs/ram.md,
	/// S2) — byte for byte, and therefore cut for cut, address for
	/// address.
	///
	/// This is the assertion the whole lane rests on. The envelope's bytes
	/// *are* the pool's addresses: a streamed producer that drifts one
	/// separator from the buffered one re-cuts every chunk after the drift
	/// and the box stops deduping against everything it ever sealed — a
	/// failure that writes no error, raises no alarm and only shows up as
	/// a pool that grew by a corpus overnight. So the two paths are run
	/// against each other on a populated fixture, and the head the pool
	/// signs over each is compared too.
	#[test]
	fn a_streamed_envelope_is_the_buffered_one() {
		let (dir, spine) = setup("stream");
		let now = get_secs();
		// A base worth several chunks, and ops riding on top of it: the
		// two halves the reader chains, plus the seam between them.
		fill(
			&spine,
			0..12_000,
			"a note long enough to be worth chunking, x9",
		);
		let mut sealer = Sealer::new(spine.clone());
		sealer.checkpoint(now).unwrap();
		fill(&spine, 0..50, "edited");

		let streamed = drain(sealer.envelope_reader(now).unwrap());
		let buffered = sealer.envelope(now).unwrap();
		assert_eq!(
			streamed, buffered,
			"the stream is the buffered envelope, byte for byte"
		);
		// …and it is a real envelope, not two empty halves agreeing
		let (data, ops) = from_pool_head::<Toy>(&streamed).unwrap();
		assert_eq!(data.notes.len(), 12_000);
		assert_eq!(ops.len(), 50, "the ops-since rode along");

		// The bytes are addresses: same cuts, same chunks, same manifest,
		// so a box that upgrades mid-history dedups its new seals against
		// every seal the old build wrote.
		let pool =
			Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k"))
				.unwrap();
		let (head, first) = pool
			.snapshot("buffered", &buffered, &Budget::unlimited())
			.unwrap();
		assert!(first.chunks > 1, "the fixture must span several chunks");
		let reader = sealer.envelope_reader(now).unwrap();
		let (streamed_head, stats) = pool
			.snapshot_reader("streamed", reader, &Budget::unlimited())
			.unwrap();
		assert_eq!(
			streamed_head.head.manifest, head.head.manifest,
			"same manifest address"
		);
		assert_eq!(
			stats.new_chunks, 0,
			"every streamed chunk deduped against the buffered seal"
		);
		assert_eq!(pool.restore("streamed").unwrap(), buffered);
	}

	/// The spool is the checkpoint's Data on disk, and it is **process
	/// state**: a `Sealer` that boots never believes a file it didn't
	/// write, and a clean exit takes it away.
	#[test]
	fn the_checkpoint_spools_beside_the_spine() {
		let (_dir, spine) = setup("spool");
		let now = get_secs();
		let spool = {
			let mut sealer = Sealer::new(spine.clone());
			put(&spine, 1, "a");
			sealer.checkpoint(now).unwrap();
			let spool = sealer.spool_path();
			assert_eq!(
				fs::read(&spool).unwrap(),
				serde_json::to_vec(&spine.export().unwrap()).unwrap(),
				"the spool is exactly what `export` would have serialized"
			);
			spool
		};
		assert!(!spool.exists(), "a clean exit takes the spool with it");

		// A stale spool from some other run is never the base: the tables
		// say which checkpoint the state is at, a leftover file doesn't.
		fs::write(&spool, br#"{"notes":[[9,"a lie"]]}"#).unwrap();
		let mut sealer = Sealer::new(spine.clone());
		let (data, _) = from_pool_head::<Toy>(&sealer.envelope(now).unwrap()).unwrap();
		assert_eq!(data, spine.export().unwrap(), "re-cut, not re-read");
	}

	/// **A head is probed, not parsed into a tree** (docs/ram.md, S5).
	/// [`Probe`] replaced a `serde_json::Value` that cost 5–10× the head's
	/// size in heap before a single field was folded, so what this pins is
	/// the handful of inputs where a probe could differ from that tree —
	/// and, since the clean cut, that a head with no `spine_seal` refuses.
	#[test]
	fn a_head_is_probed_before_it_is_folded() {
		let refusal = |bytes: &[u8]| match fold_pool_head::<Toy>(bytes) {
			Err(HeadError::Parse(why)) => why,
			other => panic!("expected a Parse refusal, got {:?}", other.map(|_| ())),
		};

		// A format that is not a number says so, and says what it found —
		// the same sentence the tree walk produced.
		assert!(
			refusal(br#"{"spine_seal":"banana","checkpoint_seq":1,"data":{},"ops":[]}"#)
				.contains(r#"`spine_seal` is "banana", not a format"#)
		);
		// …including one too big to be a format at all, which must never
		// wrap into a number this build thinks it reads.
		assert!(
			refusal(br#"{"spine_seal":4294967296,"checkpoint_seq":1,"data":{},"ops":[]}"#)
				.contains("not a format")
		);

		// Bytes that are not JSON are torn, and the refusal is about the
		// bytes rather than a second parse's complaint about a field.
		assert!(!refusal(b"{ this isn't json").is_empty());
		// JSON that is not an object at all can't be probed, and it is not
		// the envelope either — it refuses instead of quietly folding to an
		// empty world, which the seal loop would then write back over the
		// head it came from.
		assert!(!refusal(b"[1,2,3]").is_empty());

		// And a head with no `spine_seal` at all is the pre-`family.md`
		// plain-Data spelling, refused by name rather than folded.
		let (_dir, spine) = setup("probe");
		put(&spine, 1, "a");
		let plain = serde_json::to_vec(&spine.export().unwrap()).unwrap();
		assert!(
			refusal(&plain).contains("spine_seal"),
			"the refusal names the marker that is missing"
		);
	}
}
