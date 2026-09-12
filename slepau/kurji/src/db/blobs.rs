//! The blob store: originals, content-addressed by full blake3 in fanout
//! dirs (`blobs/ab/cd/<hex>` under `MEDIA_FOLDER`), write-once, verified on
//! land (docs/anchor.md, "The spine").
//!
//! Only originals live here — cache artifacts keep their quint filenames
//! ([`super::meta::digest_to_quint`]) in `CACHE_FOLDER`, because the
//! planner rebuilds those at will and their names hash the *request*, not
//! the content.

use std::path::{Path, PathBuf};

use common::init::backup;
use kurji::MEDIA_FOLDER;
use pool::{Budget, Pool, SealStats, seal::Address};

use super::{MediaId, meta::BlobHash};

/// Where the fanout lives, under `MEDIA_FOLDER`.
pub fn dir() -> PathBuf { Path::new(MEDIA_FOLDER.as_str()).join("blobs") }

/// `blobs/ab/cd/<hex>`: two fanout levels keep any one directory small
/// (65536 leaf dirs, a handful of files each at a million blobs).
pub fn path(b3: &BlobHash) -> PathBuf {
	let hex = b3.hex();
	dir().join(&hex[0..2]).join(&hex[2..4]).join(&hex)
}

/// Where a pre-fanout original lives: flat in `MEDIA_FOLDER`, named by
/// media id. Only the migration and its 404-preserving fallbacks look here.
pub fn legacy_path(id: MediaId) -> PathBuf {
	Path::new(MEDIA_FOLDER.as_str()).join(id.to_quint())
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

/// The pool dataset kurji's originals seal under — the name every shipped
/// config declares (`POOL_DATASET="kurji"`). Said here once, because
/// [`seal_spool`] and [`claim_sealed`] must agree with each other and with
/// what a placement doc's dataset entry names.
pub const POOL_DATASET: &str = "kurji";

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

/// The store's own answer about what it holds: every one of these known
/// blobs statted, the missing ones handed back.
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
/// (`ends::media_post`'s heal path). What this pass buys is knowing:
/// a line per hash, and a `media_missing` vreji row (blobs checked,
/// missing, seconds, —, —) so the count is visible over time.
///
/// One stat per known blob, so it belongs beside the boot sweeps and
/// nowhere near a request — `serve.rs` calls it there, right after
/// `orphan_sweep`, which walks the same ground in the other direction.
pub fn verify<'a>(hashes: impl Iterator<Item = &'a BlobHash>) -> Vec<BlobHash> {
	let started = std::time::Instant::now();
	let mut checked = 0u64;
	let mut missing = Vec::new();
	for b3 in hashes {
		checked += 1;
		if !path(b3).exists() {
			log::error!(
				"Blob {} is on record and not in the store — a re-upload of it heals the record.",
				b3.hex()
			);
			missing.push(*b3);
		}
	}
	common::vreji::log_node("media_missing", [
		checked,
		missing.len() as u64,
		started.elapsed().as_secs(),
		0,
		0,
	]);
	if !missing.is_empty() {
		log::error!(
			"{} of {checked} recorded blob(s) aren't in the store; \
			 their records are waiting for the bytes.",
			missing.len()
		);
	}
	missing
}

#[cfg(test)]
mod test {
	use kurji::test_env;

	use super::*;

	fn b3_of(data: &[u8]) -> BlobHash { blake3::hash(data).into() }

	/// A temp file inside `MEDIA_FOLDER`, like an upload's `.part`
	fn temp(name: &str, data: &[u8]) -> PathBuf {
		let path = Path::new(MEDIA_FOLDER.as_str()).join(format!("{name}.part"));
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
		crate::test_env::log_db();
		let since = common::test_env::log_db_since();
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
			verify([&here].into_iter()).is_empty(),
			"a blob that's there is nothing to say"
		);
		assert_eq!(
			verify([&here, &gone, &never].into_iter()),
			vec![gone, never],
			"the missing ones, in the order they were asked about"
		);

		let rows = common::test_env::node_logged_since("media_missing", since);
		assert!(
			rows.iter().any(|r| r[0] == 3 && r[1] == 2),
			"the pass says how many it checked and how many were gone: {rows:?}"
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
	/// door's own stat-and-refuse — `canon::undo`, "its bytes aren't here
	/// anymore".)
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
		let src = Path::new(MEDIA_FOLDER.as_str()).join("stage_src");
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
}
