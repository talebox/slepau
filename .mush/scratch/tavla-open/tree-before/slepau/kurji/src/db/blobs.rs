//! The blob store: originals, content-addressed by full blake3 in fanout
//! dirs (`blobs/ab/cd/<hex>` under [`crate::media_folder`]), write-once,
//! verified on land (docs/anchor.md, "The spine") — and held to their
//! names again on the way out, by the reads that already move them
//! ([`Checking`], [`rot`]).
//!
//! Only originals live here — cache artifacts keep their quint filenames
//! ([`super::meta::digest_to_quint`]) in [`crate::cache_folder`], because the
//! planner rebuilds those at will and their names hash the *request*, not
//! the content.

use std::{
	collections::BTreeSet,
	path::{Path, PathBuf},
};

use common::{federation::Doc, init::backup, proquint::Proquint};
use kurji::media_folder;
use pool::{Budget, Pool, SealStats, seal::Address};

use super::{MediaId, meta::BlobHash};

/// Where the fanout lives, under [`crate::media_folder`].
pub fn dir() -> PathBuf { media_folder().join("blobs") }

/// `blobs/ab/cd/<hex>`: two fanout levels keep any one directory small
/// (65536 leaf dirs, a handful of files each at a million blobs).
pub fn path(b3: &BlobHash) -> PathBuf {
	let hex = b3.hex();
	dir().join(&hex[0..2]).join(&hex[2..4]).join(&hex)
}

/// Where a pre-fanout original lives: flat in [`crate::media_folder`], named
/// by media id. One shape reaches it — a record a savefile carried in with no
/// `b3`, whose file the import could not land (missing at that boot, or a
/// failed [`stage`]). The import rehashes what it can into the store
/// (`super::spine`'s landing) and the record then names [`path`]; until
/// then the flat file *is* the original.
pub fn legacy_path(id: MediaId) -> PathBuf { media_folder().join(id.to_quint()) }

/// The store's blob whose name begins with `quint`'s hex — how a record
/// that carries only its legacy short hash (no `b3`) finds the original it
/// never learned the full name of.
///
/// The record's short hash *is* the full hash's first eight bytes
/// ([`super::meta::digest_to_quint`]), and the fanout's two levels are the
/// hash's first four hex digits — the quint's first four — so the search
/// is one directory. A name longer than a full hash, or one that isn't
/// hex, is skipped; a directory holding more than one match (a collision
/// past 64 bits) answers the first, and the bytes still answer to their
/// own name, so [`verify`] only checks them.
pub fn find_by_quint(quint: Proquint<u64>) -> Option<BlobHash> {
	let hex: String = quint
		.inner()
		.to_le_bytes()
		.iter()
		.map(|b| format!("{b:02x}"))
		.collect();
	let leaf = dir().join(&hex[0..2]).join(&hex[2..4]);
	for entry in std::fs::read_dir(leaf).ok()?.flatten() {
		let name = entry.file_name();
		let Some(name) = name.to_str() else { continue };
		if name.len() == 64 && name.starts_with(&hex) {
			return name.parse().ok();
		}
	}
	None
}

/// Full blake3 of a file, streamed — no full-file buffering.
pub fn hash_file(path: &Path) -> std::io::Result<BlobHash> {
	let mut file = std::fs::File::open(path)?;
	let mut hasher = blake3::Hasher::new();
	std::io::copy(&mut file, &mut hasher)?;
	Ok(hasher.finalize().into())
}

/// Makes a directory's own contents durable — call it after a rename that
/// creates a name that has to survive a power cut.
///
/// A rename is atomic against a *crash*, not against losing power: the
/// directory entry lives in the filesystem's own metadata, and until that
/// is flushed the new name may simply not be there — or, worse, be there
/// pointing at a file whose contents never landed. The record that names a
/// blob commits durably (the spine's `barrier`), so without this the index
/// could come back from a power cut pointing at a name the store never
/// persisted (the hardening plan's D3; the conversion artifacts' half is
/// R2, and `db::task::convert` calls through here too).
///
/// Errors are logged, not raised: the bytes are written and renamed either
/// way, and a filesystem that won't fsync a directory (some network
/// mounts) must not turn every upload into a failure.
pub fn fsync_dir(dir: &Path) {
	match std::fs::File::open(dir) {
		Ok(f) => {
			if let Err(e) = f.sync_all() {
				log::warn!("Couldn't sync '{}': {e}", dir.to_string_lossy());
			}
		},
		Err(e) => log::warn!("Couldn't open '{}' to sync it: {e}", dir.to_string_lossy()),
	}
}

/// [`fsync_dir`] for a file's own leaf: the name that was just made lives
/// in its parent, so that is what has to reach the disk.
fn fsync_parent(path: &Path) {
	if let Some(dir) = path.parent() {
		fsync_dir(dir);
	}
}

/// What a [`land`] answers: where the bytes sit, and whether the temp is
/// still this door's to settle.
#[derive(Debug)]
pub struct Landed {
	/// The blob's path in the store.
	pub dest: PathBuf,
	/// The temp, still on disk — only when the store already held the
	/// bytes. That copy is some other record's until this door's record is
	/// on the index, and a last-owner delete can take it in between
	/// (MEDIA-1b); [`settle`] closes that window.
	pub temp: Option<PathBuf>,
}
impl Landed {
	/// A copy nobody can unlink under this door: the temp while there is
	/// one, the blob otherwise (a fresh blob has no record yet, so no
	/// delete reaches it, and the orphan sweep leaves anything this young
	/// alone). Sniff and probe from here.
	pub fn own(&self) -> &Path { self.temp.as_deref().unwrap_or(&self.dest) }
}

/// Lands a finished temp file in the store as `b3` — the write-once door.
///
/// The temp is read back to hash it and a mismatch is refused (temp
/// removed): what's *stored* under a name must be what the name says. A
/// caller that hashed the bytes as it wrote them lands through
/// [`land_hashed`] and skips the read.
/// An already-present blob is never overwritten — identical content, first
/// writer wins — but the temp then *stays*, for [`settle`]: between this
/// and the door's record, the last owner of the copy in the store can
/// delete it (MEDIA-1b), and a record born after that needs its own bytes.
pub fn land(temp: &Path, b3: &BlobHash) -> Result<Landed, String> {
	let actual =
		hash_file(temp).map_err(|e| format!("Couldn't read back the upload: {e}"))?;
	land_hashed(temp, b3, &actual)
}

/// [`land`] for a caller that already measured the bytes: `actual` is what
/// it hashed them to, checked against the name here and refused the same
/// way ([`refuse_mismatch`]) — same write-once rename, same kept temp.
///
/// What this gives up is reading the file back off the disk. The batch
/// door ([`crate::ingest::blobs`]) streams every byte through a hasher on
/// its way to the temp, so the read-back was a second full pass over the
/// content — a whole extra 22 GB read on a real home ingest — and it came
/// out of the page cache microseconds after the write, so it never
/// vouched for the disk in the first place. The promise it was there for
/// is kept: bytes that don't answer to their name are refused, and
/// nothing lands under a lying name.
pub fn land_hashed(
	temp: &Path,
	b3: &BlobHash,
	actual: &BlobHash,
) -> Result<Landed, String> {
	if actual != b3 {
		return Err(refuse_mismatch(temp, b3, actual));
	}
	let dest = path(b3);
	if dest.exists() {
		return Ok(Landed {
			dest,
			temp: Some(temp.to_path_buf()),
		});
	}
	std::fs::create_dir_all(dest.parent().unwrap())
		.map_err(|e| format!("Couldn't make room in the store: {e}"))?;
	std::fs::rename(temp, &dest).map_err(|e| format!("Couldn't land the upload: {e}"))?;
	// The name reaches the disk too, not just the bytes ([`fsync_dir`]):
	// the record about to point here commits durably
	fsync_parent(&dest);
	Ok(Landed { dest, temp: None })
}

/// The one word for bytes that don't answer to their name — and the temp
/// goes with it. Every refusal comes through here: [`land_hashed`]'s when
/// the hash it's handed isn't the name's, and the batch door's the moment
/// its write loop's hasher disagrees — before a lying part is ever made
/// durable or handed a name.
pub fn refuse_mismatch(temp: &Path, b3: &BlobHash, actual: &BlobHash) -> String {
	std::fs::remove_file(temp).ok();
	format!(
		"The stored bytes hash to {} instead of {} — refusing them.",
		actual.hex(),
		b3.hex()
	)
}

/// The door's last step — under the DB guard, right before its record
/// goes on the index: the kept temp goes *into* the store when the blob
/// went missing meanwhile (its last tenant deleted between the land and
/// the add; the index is about to say these bytes are held, so they had
/// better be there), and *away* when the blob is where it should be.
/// Answers whether the temp had to step in.
///
/// **`Err` means the store hasn't got these bytes** — the rename couldn't
/// put them back, or (a fresh land, nothing to settle) they aren't where
/// this door just put them. The store is asked either way, which is the
/// point: a land that answered `Ok` seconds ago is not a stat, and a
/// record indexed against a name at nothing is the anomaly nothing here
/// detects (the hardening plan's D4, D2). The door refuses instead —
/// `ingest::LEFT_MEANWHILE`, and the caller sends the bytes again.
///
/// Under the guard because that is what makes the order total: a
/// last-owner delete unlinks under the same guard
/// ([`super::DB::release_blob`]), so it happened either before this —
/// and the temp steps in — or after, against a record this door now
/// co-owns, which is no last owner.
pub fn settle(landed: &Landed) -> std::io::Result<bool> {
	let here = landed.dest.exists();
	let Some(temp) = &landed.temp else {
		// A fresh land has nothing to settle, and is asked anyway
		if !here {
			return Err(gone(&landed.dest));
		}
		return Ok(false);
	};
	if here {
		std::fs::remove_file(temp).ok();
		return Ok(false);
	}
	std::fs::create_dir_all(landed.dest.parent().unwrap())?;
	std::fs::rename(temp, &landed.dest)?;
	fsync_parent(&landed.dest);
	Ok(true)
}

/// The one word for a blob the store should hold and doesn't.
fn gone(dest: &Path) -> std::io::Error {
	std::io::Error::new(
		std::io::ErrorKind::NotFound,
		format!("'{}' isn't in the store", dest.to_string_lossy()),
	)
}

/// Links (or copies) an existing original into the store *without removing
/// the source* — the migration's half of [`land`]: the record flips to the
/// blob path first and the flat file goes away after, so no request ever
/// sees neither file.
pub fn stage(src: &Path, b3: &BlobHash) -> std::io::Result<PathBuf> {
	let dest = path(b3);
	if dest.exists() {
		return Ok(dest);
	}
	std::fs::create_dir_all(dest.parent().unwrap())?;
	if std::fs::hard_link(src, &dest).is_err() {
		// Cross-filesystem fallback: copy to a .part first so a crash never
		// leaves half a blob under a final name (hex names have no dots)
		let part = dest.with_extension("part");
		std::fs::copy(src, &part)?;
		std::fs::rename(&part, &dest)?;
	}
	// The record flips to this name and commits durably — so does the name
	fsync_parent(&dest);
	Ok(dest)
}

/// The pool dataset kurji's originals seal under — the service's own name,
/// which is what [`common::conf::Conf::pool_dataset`] carries. Said here
/// once, because [`seal_spool`] and [`claim_sealed`] must agree with each
/// other and with what a record's dataset entry names.
pub const POOL_DATASET: &str = crate::serve::SERVICE;

/// Seals a finished spool into the pool and answers its manifest address.
///
/// The spool is only *read*: the caller still owns the temp, and its
/// `land_hashed`/`settle` is what moves it into the store. A re-delivery
/// of the same bytes seals to the same manifest address and writes no new
/// chunks ([`Pool::seal_file`]'s dedup), which is what lets ingest keep
/// its hash idempotence.
pub fn seal_spool(pool: &Pool, temp: &Path) -> Result<(Address, SealStats), String> {
	let file = std::fs::File::open(temp)
		.map_err(|e| format!("Couldn't open the spool to seal it: {e}"))?;
	pool
		.seal_file(POOL_DATASET, file, &Budget::unlimited())
		.map_err(|e| format!("Couldn't seal the spool ({e})"))
}

/// Claims a freshly sealed original's manifest against the placement
/// policy — [`backup::placement`]'s per-dataset rules, the same call a
/// snapshot's head makes ([`common::init::backup`]).
///
/// Amber on shortfall, never an error the door answers with: durability is
/// a state — a household that hasn't joined yet is not a failed upload —
/// and the heal pass keeps trying. The chunks are not claimed one by one:
/// the mark source keeps the manifest and its chunks reachable
/// ([`crate::serve::Originals`]), and heal carries them from there.
pub fn claim_sealed(pool: &Pool, manifest: Address) {
	let (policy, nodes) = backup::placement(pool, POOL_DATASET);
	match pool.ensure_durable(&manifest, &policy, &nodes) {
		Ok(durable) => {
			let Some(short) = durable.shortfall else {
				return;
			};
			log::info!(
				"Sealed original {manifest} has {} of {} copies across {} household(s) \
				 — the heal pass will keep trying.",
				short.have,
				short.wanted,
				durable.households
			);
		},
		Err(err) => log::error!("Couldn't claim {manifest}: {err}"),
	}
}

/// Reassembles a sealed original from the pool into the store, answering
/// the path it landed at.
///
/// The pool's own restore path does the reassembly and the checks that go
/// with it ([`Pool::restore_file_reader`]: the manifest's format, every
/// chunk's address as it arrives); what this adds is the landing. The bytes
/// stream to a `.part` beside their home, hashed on the way in — a pool
/// that answered with something other than the record's b3 is refused, not
/// named ([`land_hashed`]) — fsynced, then renamed write-once. A concurrent
/// materialize of the same bytes loses the rename and drops its temp: the
/// store's name is what matters, not who wrote it.
///
/// **A read of the pool, not a second seal.** Nothing here encrypts or
/// writes a chunk: the bytes were sealed under [`POOL_DATASET`] when the
/// record was born, and this is the other end of that one door.
pub fn materialize(
	pool: &Pool,
	b3: &BlobHash,
	manifest: Address,
) -> Result<PathBuf, String> {
	let dest = path(b3);
	if dest.exists() {
		return Ok(dest);
	}
	let mut reader = pool
		.restore_file_reader(POOL_DATASET, &manifest)
		.map_err(|e| format!("Couldn't read {manifest} from the pool: {e}"))?;
	if let Some(parent) = dest.parent() {
		std::fs::create_dir_all(parent)
			.map_err(|e| format!("Couldn't make room in the store: {e}"))?;
	}
	// Unique per process and call, so two reads of one missing original
	// never truncate each other's spool; `.part` and old, the boot sweep
	// collects a crash's leftovers.
	let temp = dest.with_extension(format!(
		"{}.{}.part",
		std::process::id(),
		NEXT_TEMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
	));
	let restore = (|| -> std::io::Result<BlobHash> {
		use std::io::{Read, Write};
		let mut file = std::fs::File::create(&temp)?;
		let mut hasher = blake3::Hasher::new();
		let mut buf = [0u8; 64 * 1024];
		loop {
			let read = reader.read(&mut buf)?;
			if read == 0 {
				break;
			}
			hasher.update(&buf[..read]);
			file.write_all(&buf[..read])?;
		}
		// The record points at the name this is about to take; the bytes
		// have to be on the disk before the rename is.
		file.sync_all()?;
		Ok(hasher.finalize().into())
	})();
	let actual = match restore {
		Ok(actual) => actual,
		Err(e) => {
			std::fs::remove_file(&temp).ok();
			return Err(format!("Couldn't restore {manifest} into the store: {e}"));
		},
	};
	if &actual != b3 {
		std::fs::remove_file(&temp).ok();
		return Err(format!(
			"The pool answered {manifest} with {} instead of {} — refusing it.",
			actual.hex(),
			b3.hex()
		));
	}
	match land_hashed(&temp, b3, &actual) {
		Ok(landed) => {
			// Somebody landed the same bytes between the stat and the
			// rename: ours is the extra, and the store is write-once.
			if let Some(temp) = landed.temp {
				std::fs::remove_file(temp).ok();
			}
			Ok(landed.dest)
		},
		Err(e) => Err(e),
	}
}

/// The call counter behind [`materialize`]'s temp names.
static NEXT_TEMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What one read of an original should do about its bytes, in the order the
/// read tries: this box's store, this box's pool, a holder the record names.
#[derive(Debug, PartialEq, Eq)]
pub enum Fare {
	/// The store has them — today's path, unchanged.
	Here(PathBuf),
	/// This box's pool can restore the sealed manifest **whole** —
	/// [`materialize`] these bytes into the store (the path), then serve
	/// them.
	Restore(PathBuf, Address),
	/// A member box the record names can serve them: a 307 to `to`.
	Elsewhere { node: String, to: String },
	/// Nobody this box can name has them: the honest absence.
	Missing,
}

/// The question [`fare`] answers: one original read's record facts, this
/// box's own pool, and the record in force — everything the bytes decision
/// needs, and nothing it doesn't.
pub struct Ask<'a> {
	/// Where the record says the original lives on this box.
	pub local: &'a Path,
	/// The content's full blake3, when the record knows it.
	pub b3: Option<&'a BlobHash>,
	/// The sealed original's manifest address, when the bytes half reached
	/// this record.
	pub address: Option<Address>,
	/// This box's own pool — `None` on a box that carries no bytes half.
	pub pool: Option<&'a Pool>,
	/// The record in force, this box's name in it, and the peers the wire
	/// last saw quiet.
	pub doc: Option<&'a Doc>,
	pub me: Option<&'a str>,
	pub down: Option<&'a BTreeSet<String>>,
	/// The record's id and the request's query — what a 307 names.
	pub id: MediaId,
	pub query: Option<&'a str>,
}

/// The bytes half's one decision, asked where a read can still act on it.
///
/// The order is the promise: **the store first** (a local copy always
/// answers, pool or no pool); then **this box's pool**, when the record
/// names a sealed manifest the pool can still restore whole — the manifest
/// opens and its chunks are here ([`Pool::can_restore`]), not just a stat
/// of the manifest — a placement target reassembling what it was placed;
/// then **a holder the record names**, through
/// [`Doc::first_serving_holder`] — never this box, never a blind holder,
/// never a peer the wire calls down, and never a box with no address to
/// dial. Nobody left is [`Fare::Missing`], and the read answers exactly
/// what it answered before there was a bytes half.
///
/// Sync: the store arm is one stat, the pool arm opens and parses the
/// manifest and stats its chunks — the same restorability question a delete
/// must answer before it takes the store's last copy, asked here so a torn
/// manifest falls through to a holder instead of promising a restore that
/// can't finish. The caller asks once per request, and `Restore` is the
/// only arm with work behind it.
pub fn fare(ask: &Ask) -> Fare {
	if ask.local.exists() {
		return Fare::Here(ask.local.to_path_buf());
	}
	if let (Some(b3), Some(address), Some(pool)) = (ask.b3, ask.address, ask.pool)
		&& pool.can_restore(POOL_DATASET, &address)
	{
		return Fare::Restore(path(b3), address);
	}
	match holder(ask) {
		Some((node, to)) => Fare::Elsewhere { node, to },
		None => Fare::Missing,
	}
}

/// The one cross-box redirect the family keeps, spelled for a media read:
/// the first serving holder of `address` in the record, and the URL a 307
/// names — this box's own `/kurji/{id}` path, the request's query intact,
/// so the answer at the holder is the answer that was asked for.
///
/// [`Doc::first_serving_holder`] is the whole rule (self, the down and the
/// blind are its skips); this function is only its spelling for kurji: the
/// dataset is [`POOL_DATASET`], and the path is the front door's.
pub fn holder(ask: &Ask) -> Option<(String, String)> {
	let (doc, address) = (ask.doc?, ask.address?);
	let (node, base) =
		doc.first_serving_holder(&address, POOL_DATASET, ask.me, ask.down)?;
	let id = ask.id.to_quint();
	let to = match ask.query.filter(|q| !q.is_empty()) {
		Some(query) => format!("{base}/kurji/{id}?{query}"),
		None => format!("{base}/kurji/{id}"),
	};
	Some((node, to))
}

/// The store's own answer about what it holds: every one of these known
/// blobs statted, the lost ones handed back — except the ones every holder
/// can re-materialize from the pool, which are deliberately absent, not
/// lost (S3's eviction makes the fanout a cache; [`super::DB::evictable`]
/// answers for them).
///
/// The direction nothing else looks in. The orphan sweep walks
/// store → index (bytes no record holds); this walks index → store — a
/// record whose blob is gone (a wiped folder, a half-run restore, a
/// rename that never reached the disk), which every door then answers 404
/// for, forever, with nothing saying why (the hardening plan's D2).
///
/// **The records stay.** A record is the person's; the bytes are what went
/// missing, and they come back through the ordinary door — a re-upload of
/// the same content heals the blob under the record it already has
/// (`ends::media_post`'s heal path), and a read re-materializes a sealed
/// original from the pool when this box's pool can restore its manifest
/// whole ([`materialize`]). What this pass buys is knowing:
/// a line per hash, and a `media_missing` vreji row (blobs checked,
/// missing, seconds, —, —) so the count is visible over time.
///
/// The pool question is asked **once, with the whole missing set**
/// (`pool_backed`), so a store that lost many blobs pays one walk over the
/// records rather than one per hash.
///
/// One stat per known blob, so it belongs beside the boot sweeps and
/// nowhere near a request — `serve.rs` calls it there, right after
/// `orphan_sweep`, which walks the same ground in the other direction.
///
/// A stat is all this can afford, so a copy that is *there and wrong* is
/// not this pass's to find: that one is caught by the reads that move the
/// bytes ([`Checking`], on the way out of this process for free) and
/// answered as missing by [`rot`]. What this pass buys that they don't is
/// the blob nobody ever fetches.
pub fn verify(
	hashes: impl Iterator<Item = BlobHash>,
	// Records the index cannot name by a full hash
	// ([`super::DB::unaddressed`]): there is no path to stat, so they are
	// never counted among the missing — they are a **state**, logged as
	// `media_unaddressed`.
	unaddressed: usize,
	// Answers which of the missing blobs every holder can re-materialize
	// (a subset of the slice; empty means none). Called at most once.
	pool_backed: impl FnOnce(&[BlobHash]) -> std::collections::HashSet<BlobHash>,
) -> Vec<BlobHash> {
	let started = std::time::Instant::now();
	let mut checked = 0u64;
	let mut missing = Vec::new();
	for b3 in hashes {
		checked += 1;
		if !path(&b3).exists() {
			missing.push(b3);
		}
	}
	let mut evicted = 0u64;
	if !missing.is_empty() {
		let backed = pool_backed(&missing);
		evicted = missing.iter().filter(|b3| backed.contains(b3)).count() as u64;
		missing.retain(|b3| !backed.contains(b3));
	}
	for b3 in &missing {
		log::error!(
			"Blob {} is on record and not in the store — a re-upload of it heals the record.",
			b3.hex()
		);
	}
	common::vreji::log_node("media_missing", [
		checked,
		missing.len() as u64,
		started.elapsed().as_secs(),
		0,
		0,
	]);
	// A record with no full hash is not a loss and not nothing: the count
	// is named every pass, so a `b3`-less corpus is seen rather than
	// treated as absent (Finding A).
	common::vreji::log_node("media_unaddressed", [unaddressed as u64, 0, 0, 0, 0]);
	if evicted > 0 {
		log::info!(
			"{evicted} of {checked} recorded blob(s) aren't in the store — the pool has \
			 them, and their records re-materialize on the next read."
		);
	}
	if unaddressed > 0 {
		log::warn!(
			"{unaddressed} record(s) carry no full hash — their originals can't be \
			 addressed in the store, and are never counted as missing."
		);
	}
	if !missing.is_empty() {
		log::error!(
			"{} of {checked} recorded blob(s) aren't in the store; \
			 their records are waiting for the bytes.",
			missing.len()
		);
	}
	missing
}

/// **Bytes that don't answer to their name — the answer a *missing* blob
/// already gets.** A read that is moving an original's bytes out of this
/// process is the one place the whole copy can be hashed for nothing
/// ([`Checking`]), and this is what a mismatch does: the lie is named
/// (an `error!` line and one `media_missing` vreji row, one blob checked
/// and one gone — the row [`verify`] writes), and the file goes.
///
/// **The file goes because the record has to be able to answer.**
/// [`materialize`] returns early on a path that exists, so bytes left
/// under a name they don't answer to would block their own repair, and
/// every read of them would serve the lie again. Removed, the record is
/// the ordinary absence the read door already knows: [`fare`] answers
/// `Restore` when this box's pool can produce the sealed manifest, a
/// holder's 307 when one is named, and the honest 404 otherwise — and the
/// boot pass counts it as missing if nothing asked again. A re-upload of
/// the same content heals it too.
///
/// Neither error is raised: the caller is mid-body and has no answer left
/// to give, so a store that won't unlink (or one where it is already
/// gone) is a logged line, never a silent one.
///
/// **The cost is not a read.** The hash rides bytes that were already on
/// their way to a client ([`Checking`]): zero extra bytes read per
/// request, zero at boot — one blake3 pass over the served copy, and
/// blake3 runs at gigabytes a second. What this is *not* is a sweep: a
/// blob nobody fetches is never looked at here.
pub fn rot(path: &Path, b3: &BlobHash) {
	log::error!(
		"Blob {} doesn't answer to its own name — '{}' isn't the bytes the store \
		 promised. It goes, and the record answers missing until the pool \
		 re-materializes it (a re-upload of the same content heals it too).",
		b3.hex(),
		path.to_string_lossy()
	);
	common::vreji::log_node("media_missing", [1, 1, 0, 0, 0]);
	match std::fs::remove_file(path) {
		Ok(()) => {},
		// The state this call exists to make: already absent is the answer
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
		Err(e) => log::error!(
			"Couldn't remove the rotted blob '{}': {e} — the record keeps \
			 serving bytes that aren't its own.",
			path.to_string_lossy()
		),
	}
}

/// A reader that holds a streamed copy to the name it was fetched under.
///
/// **The cheap half of the store's other direction.** A read that is
/// already moving an original's bytes to a client is the one place a full
/// blake3 pass costs nothing extra — no byte is read for this that wasn't
/// read anyway. Poll to EOF and the digest is compared with the name the
/// record holds: a mismatch is [`rot`]'s, exactly as if the file had never
/// been there.
///
/// **What it can't hold.** A read that doesn't reach the end: a range
/// slice, a prefix, a client that hangs up mid-body. A hash of part of a
/// file says nothing about the file, so those are unchecked rather than
/// checked wrongly — and the bytes already on the wire can't be recalled,
/// so it is this door's *next* read that answers missing (and, with a
/// pool that can restore the manifest, the real bytes). An artifact is
/// never handed here: its name hashes the request, not its content.
pub struct Checking<R> {
	inner: R,
	hasher: blake3::Hasher,
	expected: BlobHash,
	/// Where these bytes came from — what [`rot`] removes and names.
	path: PathBuf,
	/// The stream is over and the verdict is given; a reader polled again
	/// past EOF has nothing new to say.
	done: bool,
}

impl<R> Checking<R> {
	/// Wrap `inner`, whose bytes are supposed to be `expected` — the bytes
	/// at `path`, so [`rot`] can name and remove the copy that lied.
	pub fn new(inner: R, expected: BlobHash, path: PathBuf) -> Self {
		Self {
			inner,
			hasher: blake3::Hasher::new(),
			expected,
			path,
			done: false,
		}
	}
}

impl<R: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for Checking<R> {
	fn poll_read(
		self: std::pin::Pin<&mut Self>,
		cx: &mut std::task::Context<'_>,
		buf: &mut tokio::io::ReadBuf<'_>,
	) -> std::task::Poll<std::io::Result<()>> {
		let me = self.get_mut();
		let before = buf.filled().len();
		let poll = std::pin::Pin::new(&mut me.inner).poll_read(cx, buf);
		if let std::task::Poll::Ready(Ok(())) = &poll {
			let filled = buf.filled().len();
			me.hasher.update(&buf.filled()[before..filled]);
			// Ok with nothing filled is EOF (`AsyncRead`'s own contract),
			// and the only moment the whole copy can be spoken for
			if filled == before && !me.done {
				me.done = true;
				let actual: BlobHash = me.hasher.finalize().into();
				if actual != me.expected {
					rot(&me.path, &me.expected);
				}
			}
		}
		poll
	}
}

#[cfg(test)]
mod test {
	use kurji::test_env;

	use super::*;

	fn b3_of(data: &[u8]) -> BlobHash { blake3::hash(data).into() }

	/// A temp file inside [`crate::media_folder`], like an upload's `.part`
	fn temp(name: &str, data: &[u8]) -> PathBuf {
		let path = media_folder().join(format!("{name}.part"));
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, data).unwrap();
		path
	}

	#[test]
	fn landing_fans_out_and_is_write_once() {
		test_env::init();
		let data = b"fanout landing";
		let b3 = b3_of(data);
		let temp_path = temp("land", data);

		let landed = land(&temp_path, &b3).unwrap();
		let dest = landed.dest.clone();
		// The fanout shape: blobs/ab/cd/<hex>, all derived from the hash
		let hex = b3.hex();
		assert_eq!(dest, path(&b3));
		assert!(dest.ends_with(format!("blobs/{}/{}/{hex}", &hex[0..2], &hex[2..4])));
		assert_eq!(std::fs::read(&dest).unwrap(), data);
		assert!(!temp_path.exists(), "the temp moved, not copied");
		assert!(landed.temp.is_none(), "nothing left to settle");
		assert_eq!(landed.own(), dest, "a fresh blob is the door's own");

		// Write-once: a second land of the same content leaves the first
		// blob alone — and keeps its temp for `settle` (MEDIA-1b), which
		// drops it now that the blob is still there
		let temp_path = temp("land_again", data);
		let again = land(&temp_path, &b3).unwrap();
		assert_eq!(again.dest, dest);
		assert_eq!(again.temp.as_deref(), Some(temp_path.as_path()));
		assert_eq!(again.own(), temp_path, "the door reads its own copy");
		assert!(temp_path.exists(), "kept until the record is on the index");
		assert_eq!(std::fs::read(&dest).unwrap(), data);
		assert!(
			!settle(&again).unwrap(),
			"the blob was there; the temp goes"
		);
		assert!(!temp_path.exists());
		assert_eq!(std::fs::read(&dest).unwrap(), data);
		assert!(!settle(&landed).unwrap(), "a fresh land settles as a no-op");
	}

	/// **The bytes half's idempotence.** Sealing the same finished spool
	/// twice lands on the same manifest address and writes — and encrypts —
	/// no new chunk, which is what lets a re-delivery keep the promise that
	/// two ingests of one photo make one record, and the pool's dedup at
	/// once. The seal reads; the spool is still the door's to land.
	#[test]
	fn re_ingesting_the_same_bytes_seals_nothing_new() {
		test_env::init();
		let dir = test_env::TmpDir::new("kurji", "seal_reseal");
		let pool = Pool::open_at(
			dir.join("pool"),
			&dir.join("keys/family.k"),
			&dir.join("keys/node.k"),
		)
		.unwrap();
		// 300 kB is more than one CHUNK_MAX cut whatever the content does.
		let data = vec![7u8; 300_000];
		let spool = temp("reseal", &data);

		let (first, stats) = seal_spool(&pool, &spool).unwrap();
		assert!(stats.chunks > 1, "a chunked original");
		assert_eq!(
			stats.new_chunks, stats.chunks,
			"a first seal writes them all"
		);
		let encrypted = pool.chunks_encrypted();
		assert_eq!(encrypted, stats.chunks as u64);
		assert!(spool.exists(), "the seal must not consume the spool");

		let (again, second) = seal_spool(&pool, &spool).unwrap();
		assert_eq!(again, first, "the same bytes seal to the same manifest");
		assert_eq!(second.new_chunks, 0, "a re-seal writes no new chunks");
		assert_eq!(
			pool.chunks_encrypted(),
			encrypted,
			"…and encrypts nothing anew"
		);
	}

	/// MEDIA-1b's window, at the store: the bytes landed as known (the
	/// temp kept), their last tenant deleted them before this door's
	/// record existed — the settle puts the temp in as the blob.
	#[test]
	fn settling_relands_the_temp_when_the_blob_went_meanwhile() {
		test_env::init();
		let data = b"settle: bytes that left and came back";
		let b3 = b3_of(data);
		land(&temp("settle_first", data), &b3).unwrap();
		let temp_path = temp("settle_second", data);
		let known = land(&temp_path, &b3).unwrap();
		assert!(known.temp.is_some());

		// The last tenant's delete, between the land and the add
		std::fs::remove_file(&known.dest).unwrap();

		assert!(settle(&known).unwrap(), "the temp stepped in");
		assert_eq!(std::fs::read(&known.dest).unwrap(), data);
		assert!(!temp_path.exists());
	}

	/// A land is not a stat: bytes this door put in the store seconds ago
	/// can be gone by the time its record is written, and a `settle` that
	/// waved a fresh land through indexed a record against a name at
	/// nothing (the hardening plan's D4). The store is asked every time,
	/// and the door hears about it.
	#[test]
	fn a_fresh_land_whose_blob_left_answers_the_door() {
		test_env::init();
		let data = b"settle: a fresh land that lost its bytes";
		let b3 = b3_of(data);
		let landed = land(&temp("settle_fresh", data), &b3).unwrap();
		assert!(landed.temp.is_none(), "a fresh land, nothing to settle");
		assert!(!settle(&landed).unwrap(), "the bytes are where it put them");

		// The anomaly: they aren't there anymore
		std::fs::remove_file(&landed.dest).unwrap();
		let why = settle(&landed).unwrap_err();
		assert_eq!(why.kind(), std::io::ErrorKind::NotFound);
		assert!(
			why.to_string().contains(&b3.hex()),
			"the refusal names the blob: {why}"
		);
	}

	/// The direction nothing else looks in (the hardening plan's D2):
	/// records whose blobs the store has lost. Every known hash is
	/// statted, the missing ones come back in the order they were asked
	/// about, and the count rides a vreji row so the growth is seen.
	#[test]
	fn verify_names_the_blobs_the_store_has_lost() {
		test_env::init();
		crate::test_env::own_home();
		let since = common::test_env::own_home_since();
		let here_data = b"verify: still in the store";
		let here = b3_of(here_data);
		land(&temp("verify_here", here_data), &here).unwrap();
		let gone_data = b"verify: wiped from under its record";
		let gone = b3_of(gone_data);
		let landed = land(&temp("verify_gone", gone_data), &gone).unwrap();
		std::fs::remove_file(&landed.dest).unwrap();
		// A record can name bytes this box never landed at all
		let never = b3_of(b"verify: never landed here");

		assert!(
			verify([here].into_iter(), 0, |_| Default::default()).is_empty(),
			"a blob that's there is nothing to say"
		);
		assert_eq!(
			verify([here, gone, never].into_iter(), 0, |_| Default::default()),
			vec![gone, never],
			"the missing ones, in the order they were asked about"
		);

		let rows = common::test_env::node_logged_since("media_missing", since);
		assert!(
			rows.iter().any(|r| r[0] == 3 && r[1] == 2),
			"the pass says how many it checked and how many were gone: {rows:?}"
		);
	}

	/// S3's eviction, at the pass that must not call it a loss: a missing
	/// copy the pool can bring back is a deliberate absence — a cache miss
	/// on the fanout — and only the genuinely lost one is handed back.
	#[test]
	fn verify_spares_a_copy_the_pool_can_bring_back() {
		test_env::init();
		let gone_data = b"verify: deliberately evicted to the pool";
		let gone = b3_of(gone_data);
		let landed = land(&temp("verify_evicted", gone_data), &gone).unwrap();
		std::fs::remove_file(&landed.dest).unwrap();

		assert_eq!(
			verify([gone].into_iter(), 0, |_| Default::default()),
			vec![gone],
			"without a pool answer the absence is what it always was"
		);
		assert!(
			verify([gone].into_iter(), 0, |missing| missing
				.iter()
				.copied()
				.collect())
			.is_empty(),
			"the pool can re-materialize it: not lost"
		);
	}

	/// docs/anchor.md's invariant, pinned: the blob GC's grace window and
	/// the op-log's retention window are the **same knob**, so a
	/// within-window undo can never point at collected bytes. Two knobs
	/// that merely default to the same number would drift the first time
	/// somebody made one configurable — and drift silently, because the
	/// only observable difference is a restore, months later, of a name at
	/// nothing. So the pin reads the source: both sites must name
	/// [`kurji::MEDIA_HISTORY_WINDOW_SECS`] themselves.
	///
	/// (The window is the *floor*, not the guarantee: last-owner delete
	/// releases bytes immediately, and what keeps that honest is the undo
	/// door's own reachability check — `canon::undo` through `blobs::fare`,
	/// where only bytes nobody can answer for refuse.)
	#[test]
	fn the_gc_grace_covers_the_history_window() {
		const DEF: &str = include_str!("def.rs");
		const KNOB: &str = "MEDIA_HISTORY_WINDOW_SECS";

		/// One function's source, brace-matched from its signature.
		fn body_of<'a>(src: &'a str, sig: &str) -> &'a str {
			let at = src
				.find(sig)
				.unwrap_or_else(|| panic!("'{sig}' moved in def.rs — this pin follows it"));
			let open = at + src[at..].find('{').expect("a body");
			let mut depth = 0usize;
			for (i, c) in src[open..].char_indices() {
				match c {
					'{' => depth += 1,
					'}' => {
						depth -= 1;
						if depth == 0 {
							return &src[open..=open + i];
						}
					},
					_ => {},
				}
			}
			panic!("'{sig}' never closes");
		}

		let sweep = body_of(DEF, "pub fn orphan_sweep(");
		let trim = body_of(DEF, "pub fn trim_oplog(");
		assert!(
			sweep.contains(KNOB),
			"the blob GC's grace reads some other knob now:\n{sweep}"
		);
		assert!(
			trim.contains(KNOB),
			"the op-log's retention reads some other knob now:\n{trim}"
		);
	}

	#[test]
	fn landing_refuses_a_hash_mismatch() {
		test_env::init();
		let temp_path = temp("mismatch", b"what the disk holds");
		let promised = b3_of(b"what the caller promised");

		assert!(land(&temp_path, &promised).is_err());
		assert!(
			!path(&promised).exists(),
			"nothing lands under a lying name"
		);
		assert!(!temp_path.exists(), "the refused temp is cleaned up");
	}

	/// The same refusal, one word: a caller that hashed as it wrote is told
	/// exactly what [`land`]'s read-back would have said.
	#[test]
	fn land_hashed_refuses_a_hash_mismatch() {
		test_env::init();
		let data = b"hashed: what the disk holds";
		let promised = b3_of(b"hashed: what the caller promised");

		let temp_path = temp("hashed_mismatch", data);
		let why = land_hashed(&temp_path, &promised, &b3_of(data)).unwrap_err();
		assert!(
			!path(&promised).exists(),
			"nothing lands under a lying name"
		);
		assert!(!temp_path.exists(), "the refused temp is cleaned up");

		// One mismatch path, so both doors say the same thing
		let temp_path = temp("hashed_mismatch_again", data);
		assert_eq!(land(&temp_path, &promised).unwrap_err(), why);
	}

	/// The whole point of [`land_hashed`]: the file is never read back, so
	/// the caller's measurement is what the name is checked against — the
	/// batch door hashes every byte on its way to the temp, and a store
	/// that re-read here would pay twice for what it was handed.
	#[test]
	fn land_hashed_takes_the_writers_word_for_it() {
		test_env::init();
		let data = b"hashed: measured on the way through";
		let b3 = b3_of(data);
		let temp_path = temp("hashed_land", data);

		let landed = land_hashed(&temp_path, &b3, &b3).unwrap();
		assert_eq!(landed.dest, path(&b3));
		assert_eq!(std::fs::read(&landed.dest).unwrap(), data);
		assert!(!temp_path.exists(), "the temp moved, not copied");
		assert!(landed.temp.is_none(), "nothing left to settle");

		// And it really is the writer's word, not the file: a temp holding
		// something else lands under the hash it was told, because nothing
		// here looks at the bytes. Keeping that word is the door's job —
		// this is what says the read-back is gone.
		let name = b3_of(b"hashed: the name the caller gave");
		let temp_path = temp("hashed_no_read_back", b"hashed: bytes nobody measured");
		let landed = land_hashed(&temp_path, &name, &name).unwrap();
		assert_eq!(landed.dest, path(&name));
		assert!(!temp_path.exists(), "the temp moved, not copied");
		std::fs::remove_file(&landed.dest).unwrap();
	}

	#[test]
	fn staging_keeps_the_source() {
		test_env::init();
		let data = b"stage me";
		let b3 = b3_of(data);
		let src = media_folder().join("stage_src");
		std::fs::create_dir_all(src.parent().unwrap()).unwrap();
		std::fs::write(&src, data).unwrap();

		let dest = stage(&src, &b3).unwrap();
		assert_eq!(std::fs::read(&dest).unwrap(), data);
		assert!(
			src.exists(),
			"the caller removes the source, after the record flips"
		);
		std::fs::remove_file(&src).unwrap();
	}

	/// One decision, four answers: here, the pool, a holder, nobody. The
	/// fixture is a real pool (the manifest must actually be in the store
	/// for `Restore`), a real doc with one member peer, and nothing else
	/// pretending to be a source of bytes.
	#[test]
	fn the_bytes_decision_is_the_store_then_the_pool_then_a_holder() {
		use common::federation::BoxEntry;
		use pool::Width;

		test_env::init();
		let dir = test_env::TmpDir::new("kurji", "bytes_fare");
		let pool = Pool::open_at(
			dir.join("pool"),
			&dir.join("keys/family.k"),
			&dir.join("keys/node.k"),
		)
		.unwrap();
		let data = b"one original, and where it can be served from";
		let b3 = b3_of(data);
		let spool = temp("fare", data);
		let (sealed, _) = seal_spool(&pool, &spool).unwrap();
		let other = Address::of(b"an address this pool has never seen");

		let me_pk = [1u8; 32];
		let peer_pk = [2u8; 32];
		let me = Doc::node_name(&me_pk);
		let peer = Doc::node_name(&peer_pk);
		let mut doc = Doc::bootstrap(&me, me_pk, "north");
		// Both boxes are holders, so the answer can't dodge the question
		// by simply not ranking the peer.
		doc.dataset_defaults.blobs = Width::Count(2);
		doc.boxes.insert(peer.clone(), BoxEntry {
			key: peer_pk,
			household: "south".into(),
			share: 1,
			at: vec!["https://south.example".into()],
			root: false,
			blind: false,
			mobile: false,
			pin: vec![],
		});

		let id = MediaId::from(7u64);
		let local = path(&b3);
		let ask = |address: Option<Address>| Ask {
			local: &local,
			b3: Some(&b3),
			address,
			pool: Some(&pool),
			doc: Some(&doc),
			me: Some(&me),
			down: None,
			id,
			query: Some("raw=true"),
		};

		// 1. The store's copy: local wins, and the pool isn't even asked.
		std::fs::create_dir_all(local.parent().unwrap()).unwrap();
		std::fs::write(&local, data).unwrap();
		assert_eq!(
			fare(&ask(Some(other))),
			Fare::Here(local.clone()),
			"a local copy answers before any other question is asked"
		);

		// 2. Gone from the store, sealed in the pool: reassemble here.
		std::fs::remove_file(&local).unwrap();
		assert_eq!(
			fare(&ask(Some(sealed))),
			Fare::Restore(local.clone(), sealed)
		);
		assert_eq!(materialize(&pool, &b3, sealed).unwrap(), local);
		assert_eq!(std::fs::read(&local).unwrap(), data, "the pool's bytes");
		assert_eq!(fare(&ask(Some(sealed))), Fare::Here(local.clone()));

		// 3. Neither here nor in the pool, but the record names a serving
		//    holder: the 307 names the box and the family path.
		std::fs::remove_file(&local).unwrap();
		assert_eq!(fare(&ask(Some(other))), Fare::Elsewhere {
			node: peer.clone(),
			to: format!("https://south.example/kurji/{id}?raw=true"),
		});

		// 4. Nobody the record can point at: the honest absence.
		assert_eq!(fare(&ask(None)), Fare::Missing);
		let no_doc = Ask {
			doc: None,
			..ask(Some(other))
		};
		assert_eq!(
			fare(&no_doc),
			Fare::Missing,
			"no record, no 307 — an unfederated box answers as it always did"
		);
	}

	/// The name on the file must be what's inside it. A manifest that
	/// reassembles to something other than the record's b3 is refused, and
	/// nothing lands under the name.
	#[test]
	fn materialize_refuses_a_pool_answer_that_isnt_the_name() {
		test_env::init();
		let dir = test_env::TmpDir::new("kurji", "materialize_mismatch");
		let pool = Pool::open_at(
			dir.join("pool"),
			&dir.join("keys/family.k"),
			&dir.join("keys/node.k"),
		)
		.unwrap();
		let sealed_data = b"what the pool really sealed";
		let (sealed, _) = seal_spool(&pool, &temp("materialize_wrong", sealed_data)).unwrap();
		let promised = b3_of(b"what the record says it is");

		let why = materialize(&pool, &promised, sealed).unwrap_err();
		assert!(
			why.contains(&promised.hex()),
			"the refusal names the b3 it wanted: {why}"
		);
		assert!(
			!path(&promised).exists(),
			"a pool answer that isn't the name never lands under it"
		);
	}
}
