use std::{
	collections::BTreeSet,
	fs,
	io::Read,
	path::{Path, PathBuf},
	sync::Arc,
	time::{Duration, SystemTime},
};

use crate::{
	Budget, FED_DOC_FILE, Node, Policy, Pool, PoolError, PoolResult, SECS_IN_DAY, Width,
	canon, chunker,
	head::{
		APPLIED_MAX_BYTES, Applied, HEAD_FORMAT, Head, HighWater, Marks, NodeKey, Pen,
		SignedHead,
	},
	scrub::{GcSkipped, Retention},
	seal::{Address, FamilyKey},
};

/// A scratch folder that takes itself away again — `/tmp` here is tmpfs,
/// so anything left behind is RAM held for the rest of the boot.
///
/// A *failing* test keeps its folder: `Drop` bails out while the thread is
/// panicking, because the pool on disk at the moment of the assertion is
/// exactly what a human needs for the post-mortem. That is the whole reason
/// this is a guard and not an `fs::remove_dir_all` at the end of each test.
///
/// docs/dedup_2026-08-30.md 2.16: the workspace's guard is
/// `common::test_env::TmpDir`, but `common` depends on `pool`, so using it
/// here would be a cycle — this stays as the crate's one copy, same shape,
/// same keep-on-panic rule.
pub struct TmpDir(PathBuf);

impl TmpDir {
	/// `<temp>/<prefix>_<pid>_<test>`, emptied first so a leftover from a
	/// previous *failed* run can't be mistaken for this one's output.
	pub fn new(prefix: &str, test: &str) -> Self {
		let dir =
			std::env::temp_dir().join(format!("{prefix}_{}_{test}", std::process::id()));
		fs::remove_dir_all(&dir).ok();
		fs::create_dir_all(&dir).unwrap();
		Self(dir)
	}
}

impl std::ops::Deref for TmpDir {
	type Target = Path;
	fn deref(&self) -> &Path { &self.0 }
}

impl AsRef<Path> for TmpDir {
	fn as_ref(&self) -> &Path { &self.0 }
}

impl Drop for TmpDir {
	fn drop(&mut self) {
		if std::thread::panicking() {
			eprintln!(
				"test failed, keeping {} for the post-mortem",
				self.0.display()
			);
			return;
		}
		fs::remove_dir_all(&self.0).ok();
	}
}

/// A throwaway pool folder + keyring, one per test.
fn tmp(test: &str) -> TmpDir { TmpDir::new("pool", test) }

pub fn pool(test: &str) -> (Pool, TmpDir) {
	let dir = tmp(test);
	let pool = Pool::open_at(
		dir.join("pool"),
		&dir.join("keys/family.k"),
		&dir.join("keys/node.k"),
	)
	.unwrap();
	(pool, dir)
}

/// The node key a pool minted, re-opened so a test can sign heads by hand.
pub fn node_key(dir: &Path) -> NodeKey {
	NodeKey::load_or_mint(&dir.join("keys/node.k")).unwrap()
}

/// Backdates a blob's mtime — standing in for the passage of `secs`, so the
/// sweep's "leave young blobs alone" rule can be tested without sleeping.
pub fn age_out(pool: &Pool, address: &Address, secs: u64) {
	let path = pool.store().path_of(address);
	fs::File::options()
		.write(true)
		.open(path)
		.unwrap()
		.set_modified(SystemTime::now() - Duration::from_secs(secs))
		.unwrap();
}

/// A deterministic DB-graph-ish blob: JSON-shaped records with pseudo-random
/// payloads. Hand-rolled xorshift rather than `rand`, because a fixture has
/// to mean the same thing on every machine and across dependency bumps.
pub fn dbish(records: usize, seed: u64) -> Vec<u8> {
	let mut x = seed | 1;
	let mut out = String::from("[\n");
	for i in 0..records {
		x ^= x << 13;
		x ^= x >> 7;
		x ^= x << 17;
		out.push_str(&format!(
			"\t{{\"id\":{i},\"v\":\"{x:016x}{:016x}\"}},\n",
			x.rotate_left(19)
		));
	}
	out.push_str("]\n");
	out.into_bytes()
}

#[test]
fn seal_round_trips() {
	let key = FamilyKey::mint();
	for plain in [b"".to_vec(), b"hello".to_vec(), dbish(500, 3)] {
		let sealed = key.seal(&plain).unwrap();
		assert_ne!(sealed, plain, "the blob at rest is not the plaintext");
		assert_eq!(key.unseal(&sealed).unwrap(), plain);
	}
	// A different family key is a different world
	let stranger = FamilyKey::mint();
	let sealed = key.seal(b"secret").unwrap();
	assert!(matches!(
		stranger.unseal(&sealed),
		Err(PoolError::Seal("Decrypt failed (wrong key or tampering)"))
	));
	// And the tag covers the bytes
	let mut torn = sealed.clone();
	*torn.last_mut().unwrap() ^= 1;
	assert!(key.unseal(&torn).is_err());
}

#[test]
fn dedup_is_deterministic() {
	let key = FamilyKey::mint();
	let plain = dbish(2_000, 5);
	let a = key.seal(&plain).unwrap();
	let b = key.seal(&plain).unwrap();
	assert_eq!(a, b, "identical plaintext seals to identical bytes");
	assert_eq!(
		Address::of(&a),
		Address::of(&b),
		"…and so to one address: this is the whole dedup story"
	);
	// The nonce is keyed, so a second family sealing the same plaintext
	// produces a different address — no confirmation attack for outsiders.
	let other = FamilyKey::mint().seal(&plain).unwrap();
	assert_ne!(Address::of(&a), Address::of(&other));
}

/// **The substrate pin** (docs/ram.md, D6) — the one test that goes red
/// when a dependency bump moves the bytes under every dataset in the world.
///
/// Everything else in this file mints a fresh [`FamilyKey`] and compares two
/// seals from *this* build, so a `zstd` or `serde_json` upgrade moves both
/// sides together and they stay green. This one seals a fixed fixture under
/// a fixed key through the production path and compares the result against
/// constants written down in [`canon`] — the only comparison in the tree
/// that reaches across builds. The four rungs each name a different
/// suspect; [`canon`]'s module doc is the map.
#[test]
fn canonical_bytes_have_one_owner() {
	let plain = canon::fixture();
	canon::assert_plaintext(&plain);

	// Rung 4 runs `Pool::snapshot` rather than re-deriving the address here:
	// a second chunk → seal → manifest implementation would be a second
	// opinion about the very thing being pinned.
	let dir = tmp("canon");
	canon::install_key(&dir.join("keys/family.k")).unwrap();
	let pool = Pool::open_at(
		dir.join("pool"),
		&dir.join("keys/family.k"),
		&dir.join("keys/node.k"),
	)
	.unwrap();
	let (head, stats) = pool
		.snapshot(canon::DATASET, &plain, &Budget::unlimited())
		.unwrap();
	canon::assert_manifest(&head.head.manifest, stats.chunks);

	// …and the head folds back to the fixture, so a green pin is a pin on
	// bytes that are actually recoverable rather than on a number.
	assert_eq!(pool.restore(canon::DATASET).unwrap(), plain);
}

#[test]
fn chunker_parameters_are_pinned() {
	// A parameter change re-splits every address in the world, so it has to
	// be a deliberate edit here plus a CHUNKER_VERSION bump.
	assert_eq!(
		(
			chunker::CHUNK_MIN,
			chunker::CHUNK_AVG,
			chunker::CHUNK_MAX,
			chunker::CHUNKER_VERSION
		),
		(16 * 1024, 64 * 1024, 256 * 1024, 1)
	);

	let data = dbish(20_000, 7);
	let cuts = chunker::cut(&data);
	assert_eq!(cuts.first().map(|r| r.start), Some(0));
	assert_eq!(cuts.last().map(|r| r.end), Some(data.len()));
	for pair in cuts.windows(2) {
		assert_eq!(pair[0].end, pair[1].start, "the cut is gapless");
	}
	for r in cuts.iter().take(cuts.len() - 1) {
		assert!((chunker::CHUNK_MIN..=chunker::CHUNK_MAX).contains(&r.len()));
	}

	// The fixture: every boundary, in one hash
	let boundaries: Vec<u8> = cuts
		.iter()
		.flat_map(|r| (r.end as u64).to_le_bytes())
		.collect();
	assert_eq!(
		(cuts.len(), blake3::hash(&boundaries).to_hex().as_str()),
		(
			12,
			"56b41b7874ccdfc612cd7efc9560c978e33684b5db2df5dc3f041b6d7ec1f846"
		)
	);

	assert!(chunker::cut(&[]).is_empty());
}

#[test]
fn a_snapshot_round_trips() {
	let (pool, _dir) = pool("snapshot");
	let data = dbish(5_000, 13);
	let (head, stats) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();

	assert_eq!(head.head.seq, 1);
	assert_eq!(
		head.head.format, HEAD_FORMAT,
		"a head is always the one layout this build signs, news or none"
	);
	assert!(head.head.applied.is_empty());
	assert_eq!(
		head.head.key_epoch, 0,
		"the key-epoch byte exists and is 0 today"
	);
	assert_eq!(stats.plain_bytes, data.len() as u64);
	assert_eq!(stats.new_chunks, stats.chunks, "a first seal is all new");
	assert_eq!(pool.restore("chunk").unwrap(), data);
	assert_eq!(pool.high_water("chunk").unwrap().seq, 1);
	assert_eq!(pool.datasets().unwrap(), vec!["chunk".to_string()]);

	// Re-sealing the identical graph writes nothing new
	let (_, stats) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	assert_eq!(stats.new_chunks, 0);
	assert_eq!(pool.high_water("chunk").unwrap().seq, 2);

	assert!(
		pool
			.snapshot("Not A Dataset", &data, &Budget::unlimited())
			.is_err(),
		"dataset names are directory names, so they stay boring"
	);
}

#[test]
fn an_empty_snapshot_round_trips() {
	let (pool, _dir) = pool("empty");
	let (head, stats) = pool.snapshot("x", b"", &Budget::unlimited()).unwrap();
	assert_eq!(head.head.seq, 1);
	assert_eq!(stats.plain_bytes, 0);
	assert_eq!(
		pool.restore("x").unwrap(),
		b"",
		"a dataset that is empty today restores to empty, not to an error"
	);
	assert_eq!(pool.high_water("x").unwrap().seq, 1);
}

#[test]
fn an_insertion_moves_only_a_chunk_or_two() {
	let (pool, _dir) = pool("insertion");
	let before = dbish(70_000, 11);
	let mut after = before.clone();
	after.splice(
		before.len() / 2..before.len() / 2,
		br#"	{"id":999999,"v":"an edit in the middle of the graph"},"#
			.iter()
			.copied(),
	);

	let (h0, _) = pool
		.snapshot("chunk", &before, &Budget::unlimited())
		.unwrap();
	let (h1, stats) = pool
		.snapshot("chunk", &after, &Budget::unlimited())
		.unwrap();

	let a = pool.manifest_of(&h0).unwrap().chunks;
	let b = pool.manifest_of(&h1).unwrap().chunks;
	let shared = b.iter().filter(|c| a.contains(c)).count();
	let ratio = shared as f64 / b.len() as f64;
	assert!(
		b.len() > 50,
		"the fixture has to be big enough to mean something, got {} chunks",
		b.len()
	);
	assert!(
		ratio >= 0.95,
		"an insertion re-cut {} of {} chunks ({ratio:.3} shared)",
		b.len() - shared,
		b.len()
	);
	assert!(
		stats.new_chunks <= 3,
		"only O(1) chunks should be new, got {}",
		stats.new_chunks
	);
	assert_eq!(pool.restore("chunk").unwrap(), after);
}

#[test]
fn scrub_flags_exactly_the_flipped_blob() {
	let (pool, _dir) = pool("scrub");
	let data = dbish(5_000, 17);
	let (head, _) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();

	let clean = pool.scrub().unwrap();
	assert!(clean.is_clean());
	assert!(clean.checked > 1 && clean.bytes > 0);

	let victim = pool.manifest_of(&head).unwrap().chunks[1];
	let path = pool.store().path_of(&victim);
	let mut bytes = fs::read(&path).unwrap();
	bytes[42] ^= 0x01;
	fs::write(&path, &bytes).unwrap();

	let dirty = pool.scrub().unwrap();
	assert_eq!(dirty.corrupt, vec![victim]);
	assert_eq!(dirty.checked, clean.checked);
	assert!(matches!(pool.restore("chunk"), Err(PoolError::Corrupt(_))));
}

/// A *lost* blob re-hashes as nothing, so scrub checks the other direction
/// too: reachable-from-heads but not on disk lands in `missing`, and
/// `is_clean()` means restorable, not merely intact.
#[test]
fn scrub_sees_a_blob_that_is_simply_gone() {
	let (pool, _dir) = pool("scrub_missing");
	let (head, _) = pool
		.snapshot("chunk", &dbish(5_000, 61), &Budget::unlimited())
		.unwrap();
	assert!(pool.scrub().unwrap().is_clean());

	let victim = pool.manifest_of(&head).unwrap().chunks[1];
	pool.store().delete(&victim).unwrap();

	let dirty = pool.scrub().unwrap();
	assert_eq!(dirty.missing, vec![victim], "gone, and named");
	assert!(dirty.corrupt.is_empty(), "gone is not the same as corrupt");
	assert_eq!(dirty.unreadable_heads, 0);
	assert!(!dirty.is_clean());
	assert!(matches!(pool.restore("chunk"), Err(PoolError::NotFound(_))));
}

#[test]
fn heads_only_move_forward() {
	let (pool, dir) = pool("high_water");
	let node = node_key(&dir);
	let data = dbish(1_000, 19);
	let (first, _) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	assert_eq!(pool.high_water("chunk").unwrap().seq, 1);

	let at = |seq: u64, secs: u64| {
		node.sign(Head {
			format: HEAD_FORMAT,
			dataset: "chunk".into(),
			manifest: first.head.manifest,
			seq,
			secs,
			key_epoch: 0,
			applied: Applied::default(),
		})
	};
	let now = crate::now_secs();

	assert_eq!(
		pool.heads().accept(&at(1, now)),
		Err(PoolError::StaleSeq { have: 1, got: 1 }),
		"an equal seq is a rewind attempt"
	);
	assert_eq!(
		pool.heads().accept(&at(0, now)),
		Err(PoolError::StaleSeq { have: 1, got: 0 })
	);
	pool.heads().accept(&at(5, now)).unwrap();
	assert_eq!(pool.high_water("chunk").unwrap().seq, 5);
	assert_eq!(pool.high_water("chunk").unwrap().key_epoch, 0);

	// Recovery takes the highest *verified* seq: a stranger's head at 9 sits
	// in the folder and is simply not believed.
	let stranger = NodeKey::mint().sign(at(9, now).head);
	fs::write(
		pool.root().join("heads/chunk/00000000000000000009.json"),
		serde_json::to_string(&stranger).unwrap(),
	)
	.unwrap();
	assert_eq!(pool.latest_head("chunk").unwrap().unwrap().head.seq, 5);
	assert_eq!(pool.restore("chunk").unwrap(), data);

	// Two writers racing on one dataset: the sequence is taken, signed and
	// accepted in one critical section, so both heads land at distinct
	// sequences — the old race let one silently overwrite the other.
	let (a, b) = std::thread::scope(|s| {
		let a = s.spawn(|| {
			pool
				.snapshot("chunk", &data, &Budget::unlimited())
				.unwrap()
				.0
		});
		let b = s.spawn(|| {
			pool
				.snapshot("chunk", &data, &Budget::unlimited())
				.unwrap()
				.0
		});
		(a.join().unwrap(), b.join().unwrap())
	});
	let mut seqs = [a.head.seq, b.head.seq];
	seqs.sort();
	assert_eq!(seqs, [6, 7], "two writers, two sequences");
	for seq in seqs {
		assert!(
			pool
				.root()
				.join(format!("heads/chunk/{seq:020}.json"))
				.is_file(),
			"both heads are on disk, neither overwrote the other"
		);
	}
	assert_eq!(pool.high_water("chunk").unwrap().seq, 7);
}

/// **Two processes over one pool.** The CLI beside the running service is
/// a supported workflow, and an in-process lock protects nothing across
/// it: both read the same high-water, both sign seq n+1, and the second
/// rename silently replaces a head the first caller believes was durably
/// accepted — its unique blobs go unreachable and are swept after grace.
/// Every `Pool` over one folder is a process as far as any lock is
/// concerned; the promise is that exactly one wins and the rest are *told*.
#[test]
fn pools_over_one_folder_never_both_accept_the_same_seq() {
	let dir = tmp("two_pools");
	let (family, node_path) = (dir.join("keys/family.k"), dir.join("keys/node.k"));
	let pools: Vec<Pool> = (0..8)
		.map(|_| Pool::open_at(dir.join("pool"), &family, &node_path).unwrap())
		.collect();
	let node = node_key(&dir);
	pools[0]
		.snapshot("chunk", &dbish(200, 23), &Budget::unlimited())
		.unwrap();

	let at = |seq: u64, who: usize| {
		node.sign(Head {
			format: HEAD_FORMAT,
			dataset: "chunk".into(),
			manifest: Address::of(&who.to_le_bytes()),
			seq,
			secs: crate::now_secs(),
			key_epoch: 0,
			applied: Applied::default(),
		})
	};
	// Eight rounds, not the thirty-two it was: the promise is statistical
	// (one winner per seq, the rest told) and every round pays a barrier of
	// eight threads and eight renames. The other twenty-four were margin,
	// not coverage — and most of this test.
	for round in 0..8 {
		let have = pools[0].high_water("chunk").unwrap().seq;
		let next = have + 1;
		let heads: Vec<SignedHead> = (0..pools.len()).map(|who| at(next, who)).collect();
		let gate = std::sync::Barrier::new(pools.len());
		let results: Vec<_> = std::thread::scope(|s| {
			let workers: Vec<_> = pools
				.iter()
				.zip(&heads)
				.map(|(pool, head)| {
					let gate = &gate;
					s.spawn(move || {
						gate.wait();
						pool.heads().accept(head)
					})
				})
				.collect();
			workers.into_iter().map(|w| w.join().unwrap()).collect()
		});
		let winners: Vec<usize> = results
			.iter()
			.enumerate()
			.filter_map(|(who, r)| r.is_ok().then_some(who))
			.collect();
		assert!(
			winners.len() == 1
				&& results
					.iter()
					.all(|r| matches!(r, Ok(()) | Err(PoolError::StaleSeq { .. }))),
			"round {round}: exactly one writer wins and the rest are told: {results:?}"
		);
		assert_eq!(
			pools[0].latest_head("chunk").unwrap().as_ref(),
			Some(&heads[winners[0]]),
			"the head on disk is the winner's, byte for byte"
		);
		for pool in &pools {
			assert_eq!(pool.high_water("chunk").unwrap().seq, next);
		}
	}
}

/// **A torn `high.json` heals, it doesn't wedge.** Nothing legitimate
/// writes one (the write is atomic), so bytes that don't parse are
/// corruption, and the answer is the reserved band's: rebuild from the
/// newest head this box can believe. Erroring instead wedged every future
/// accept for the dataset, and the "obvious" human fix — delete the file —
/// reset to seq 0 and let new snapshots land *below* retained heads.
#[test]
fn a_torn_high_water_heals_from_the_newest_believable_head() {
	let (pool, _dir) = pool("torn_high");
	let data = dbish(300, 29);
	for _ in 0..3 {
		pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	}
	assert_eq!(pool.high_water("chunk").unwrap().seq, 3);
	let high = pool.root().join("heads/chunk/high.json");
	let third = pool.latest_head("chunk").unwrap().unwrap();

	// A stranger's head at 9 sits in the folder: not believed, so not the
	// floor either
	let stranger = NodeKey::mint().sign(Head {
		format: HEAD_FORMAT,
		dataset: "chunk".into(),
		manifest: third.head.manifest,
		seq: 9,
		secs: crate::now_secs(),
		key_epoch: 0,
		applied: Applied::default(),
	});
	fs::write(
		pool.root().join("heads/chunk/00000000000000000009.json"),
		serde_json::to_string(&stranger).unwrap(),
	)
	.unwrap();

	for torn in [&b"{\"seq\":"[..], b"", b"not json at all"] {
		fs::write(&high, torn).unwrap();
		assert_eq!(
			pool.high_water("chunk").unwrap().seq,
			3,
			"rebuilt from the newest believable head"
		);
		let on_disk: HighWater =
			serde_json::from_str(&fs::read_to_string(&high).unwrap()).unwrap();
		assert_eq!(on_disk.seq, 3, "and the repair is persisted");
		// The anti-rollback is intact: a replay of history is still refused
		assert_eq!(
			pool.heads().accept(&third),
			Err(PoolError::StaleSeq { have: 3, got: 3 })
		);
	}
	// And the dataset moves on from where it was, never from zero
	fs::write(&high, b"").unwrap();
	let (fourth, _) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	assert_eq!(fourth.head.seq, 4);
	assert_eq!(pool.high_water("chunk").unwrap().seq, 4);
}

/// **Two writers, one file, no shared temp name.** A `.part` named after
/// its target is one temp file for every process writing it: two `talebox`
/// processes over one pool both truncate `high.part`, and one renames the
/// other's half-written bytes into place. Every writer gets its own part,
/// so the file on disk is always exactly one writer's bytes.
#[test]
fn an_atomic_write_is_never_torn_by_a_second_writer() {
	let dir = tmp("atomic_writers");
	let path = dir.join("ledger.json");
	let payloads: Vec<Vec<u8>> = (0..4u8).map(|i| vec![b'0' + i; 256 * 1024]).collect();
	for _ in 0..50 {
		std::thread::scope(|s| {
			for bytes in &payloads {
				let path = &path;
				s.spawn(move || crate::store::write_atomic(path, bytes).unwrap());
			}
		});
		let got = fs::read(&path).unwrap();
		assert!(
			payloads.contains(&got),
			"the file is one writer's bytes, whole ({} bytes)",
			got.len()
		);
	}
}

#[test]
fn a_head_signed_by_a_stranger_is_refused() {
	let (pool, _dir) = pool("stranger");
	let data = dbish(500, 23);
	let (mine, _) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();

	let mut head = mine.head.clone();
	head.seq = 2;
	let stranger = NodeKey::mint().sign(head);
	assert_eq!(
		pool.heads().accept(&stranger),
		Err(PoolError::Signature("Head signed by an unenrolled node"))
	);
	assert!(pool.restore_head(&stranger).is_err());

	// Right key, tampered payload: the signature stops covering it
	let mut forged = mine.clone();
	forged.head.seq = 7;
	assert_eq!(
		pool.heads().accept(&forged),
		Err(PoolError::Signature("Head signature does not verify"))
	);
	assert_eq!(pool.high_water("chunk").unwrap().seq, 1);
}

#[test]
fn a_head_from_the_future_is_refused_clearly() {
	let (pool, dir) = pool("future");
	let node = node_key(&dir);
	let data = dbish(500, 29);
	let (mine, _) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();

	let future = node.sign(Head {
		format: HEAD_FORMAT + 1,
		seq: 2,
		..mine.head.clone()
	});
	let err = pool.heads().accept(&future).unwrap_err();
	assert_eq!(err, PoolError::FromTheFuture {
		what: "head",
		found: HEAD_FORMAT + 1,
		understood: HEAD_FORMAT,
	});
	assert!(
		err.to_string().contains("upgrade first"),
		"a refusal, with a remedy: {err}"
	);
	assert!(pool.restore_head(&future).is_err());
	assert_eq!(pool.high_water("chunk").unwrap().seq, 1);

	// Same for the epoch byte: it exists, it is 0, and a non-zero one is
	// refused until chapter 3 gives it a meaning.
	let epoch = node.sign(Head {
		seq: 2,
		key_epoch: 1,
		..mine.head
	});
	assert!(matches!(
		pool.heads().accept(&epoch),
		Err(PoolError::FromTheFuture { .. })
	));
}

// ── unreadable is not absent ───────────────────────────────────────

/// **The mark set never silently shrinks.** A head file this box can't
/// *read* is not a head that doesn't exist: enumeration errors instead of
/// skipping, and gc — whose mark set authorizes deletion — errors with it.
#[cfg(unix)]
#[test]
fn an_unreadable_head_is_an_error_not_an_absence() {
	use std::os::unix::fs::PermissionsExt;
	let (pool, _dir) = pool("unreadable_head");
	let data = dbish(1_000, 53);
	pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();

	let path = pool.root().join("heads/chunk/00000000000000000001.json");
	fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
	if fs::read(&path).is_ok() {
		return; // root reads through permission bits; nothing to pin here
	}
	assert!(
		matches!(pool.heads().all("chunk"), Err(PoolError::Io(_))),
		"unreadable must not read as an empty history"
	);
	assert!(matches!(pool.latest_head("chunk"), Err(PoolError::Io(_))));
	assert!(
		pool.gc(&Policy::default(), SECS_IN_DAY).is_err(),
		"an incomplete mark set must never authorize a sweep"
	);

	fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
	assert_eq!(pool.restore("chunk").unwrap(), data);
}

/// **Anti-rollback survives I/O errors.** An unreadable `high.json` must
/// not read as seq 0 — that would quietly accept a replay of history the
/// pool has already moved past.
#[cfg(unix)]
#[test]
fn an_unreadable_high_water_never_reads_as_seq_zero() {
	use std::os::unix::fs::PermissionsExt;
	let (pool, _dir) = pool("unreadable_high");
	let (first, _) = pool
		.snapshot("chunk", &dbish(500, 59), &Budget::unlimited())
		.unwrap();

	let high = pool.root().join("heads/chunk/high.json");
	fs::set_permissions(&high, fs::Permissions::from_mode(0o000)).unwrap();
	if fs::read(&high).is_ok() {
		return; // root reads through permission bits; nothing to pin here
	}
	assert!(matches!(pool.high_water("chunk"), Err(PoolError::Io(_))));
	assert!(
		matches!(pool.heads().accept(&first), Err(PoolError::Io(_))),
		"a stale head is refused as an error, never accepted as fresh"
	);

	fs::set_permissions(&high, fs::Permissions::from_mode(0o644)).unwrap();
	assert_eq!(
		pool.heads().accept(&first),
		Err(PoolError::StaleSeq { have: 1, got: 1 }),
		"readable again, the same replay is the ordinary refusal"
	);
}

/// **A channel can't be wedged.** Anyone can carrier-sign a `release_*`
/// head, so a head at a huge sequence must not move anything the channel's
/// own accept path consults: `Heads::accept_locked`'s channel arm never
/// reads a high-water, and `Heads::accept_next` hands out
/// `max_seq_on_disk + 1`. What `high_water` answers for a channel is its
/// *position* — the newest believable head — so the stranger's head is
/// what it reports, and no accept anywhere acts on it. A taken sequence is
/// simply taken: first writer wins, and an identical replay is a no-op.
#[test]
fn a_channel_head_at_a_huge_seq_wedges_nothing() {
	let (pool, _dir) = pool("channel_wedge");
	let carrier = NodeKey::mint();
	let at = |seq: u64, manifest: &[u8]| {
		carrier.sign(Head {
			format: HEAD_FORMAT,
			dataset: "release_stable".into(),
			manifest: Address::of(manifest),
			seq,
			secs: crate::now_secs(),
			key_epoch: 0,
			applied: Applied::default(),
		})
	};

	let wedge = at(u64::MAX, b"a stranger's head at the top of the range");
	pool.heads().accept(&wedge).unwrap();
	assert_eq!(
		pool.high_water("release_stable").unwrap().seq,
		u64::MAX,
		"a channel's high-water is its newest believable head, and this is it"
	);

	// A later legitimate head at a small free sequence still lands — the
	// wedge took one seat, not the channel.
	pool.heads().accept(&at(1, b"the real release")).unwrap();
	assert_eq!(
		pool.high_water("release_stable").unwrap().seq,
		u64::MAX,
		"highest head wins, not the last one written"
	);

	// A taken sequence is taken…
	assert_eq!(
		pool
			.heads()
			.accept(&at(u64::MAX, b"a different story at the same seq")),
		Err(PoolError::StaleSeq {
			have: u64::MAX,
			got: u64::MAX,
		})
	);
	// …and replaying the identical head is a no-op, not a conflict
	pool.heads().accept(&wedge).unwrap();

	// Sequences are 1-based here like everywhere else
	assert_eq!(
		pool.heads().accept(&at(0, b"zero")),
		Err(PoolError::StaleSeq { have: 0, got: 0 })
	);
}

// ── the applied set (D3) ───────────────────────────────────────────

/// **The ack a journal can believe.** The pen's news rides the head it was
/// already signing, so an entry clears on a signature and never on a
/// pocket's say-so.
#[test]
fn a_head_carries_what_the_pen_applied_and_the_signature_covers_it() {
	let (pool, _dir) = pool("applied");
	let applied: Applied = [
		("anna".to_owned(), "lusab_babad".to_owned()),
		("john".to_owned(), "babab_dabab".to_owned()),
	]
	.into_iter()
	.collect();
	let (head, _) = pool
		.snapshot_reader_with("chunk", &dbish(500, 41)[..], &Budget::unlimited(), applied)
		.unwrap();

	assert_eq!(head.head.format, HEAD_FORMAT);
	assert!(head.head.applied.has("anna", "lusab_babad"));
	assert!(head.head.applied.has("john", "babab_dabab"));
	assert!(
		!head.head.applied.has("john", "lusab_babad"),
		"one camper's op is not another's, here as in the ring it came from"
	);
	assert!(head.verify(&pool.node_public()).is_ok());

	// The whole reason it is *inside* the head: an ack empties a queue, so an
	// ack a carrier could add one line to is a write nobody applied
	// disappearing off somebody's phone.
	let mut forged = head.clone();
	forged.head.applied.push("nina", "gutuk_lusab");
	assert_eq!(
		pool.heads().accept(&forged),
		Err(PoolError::Signature("Head signature does not verify"))
	);

	// And it survives the round trip through the folder it lives in
	let back = pool.latest_head("chunk").unwrap().unwrap();
	assert_eq!(back, head);
}

/// **The one property the whole thing rests on**: no two applied sets sign
/// the same bytes. Every level is length-prefixed for exactly this — a
/// concatenation that could be read two ways is a signature that covers a
/// set nobody wrote.
#[test]
fn no_two_applied_sets_sign_the_same_payload() {
	let payload = |pairs: &[(&str, &str)]| {
		let applied: Applied = pairs
			.iter()
			.map(|(u, o)| ((*u).to_owned(), (*o).to_owned()))
			.collect();
		Head {
			format: HEAD_FORMAT,
			dataset: "chunk".into(),
			manifest: Address::of(b"whatever"),
			seq: 1,
			secs: 0,
			key_epoch: 0,
			applied,
		}
		.signing_payload()
	};
	let mut seen = std::collections::BTreeSet::new();
	for pairs in [
		&[][..],
		&[("ab", "c")],
		&[("a", "bc")],
		&[("a", "b"), ("a", "c")],
		&[("a", "b"), ("c", "")],
		&[("a", "bc"), ("", "")],
	] {
		assert!(
			seen.insert(payload(pairs)),
			"two payloads collided: {pairs:?}"
		);
	}
}

/// **The head's canonical bytes are pinned** (docs/best_practices.md §6.5).
/// Every signature in the family is over this concatenation, and the strip
/// that made `Applied` a plain `{ ops, marks }` pair must not have moved a
/// byte of it. The hex is what the build before the strip wrote for this
/// fixture: domain, format, dataset, manifest, seq, secs, epoch, then the ops
/// window and the marks.
#[test]
fn the_signing_payload_is_pinned_byte_for_byte() {
	let head = |applied: Applied| Head {
		format: HEAD_FORMAT,
		dataset: "chunk".into(),
		manifest: Address::of(b"whatever"),
		seq: 1,
		secs: 0,
		key_epoch: 0,
		applied,
	};
	let ops: Applied = [("anna".to_owned(), "lusab_babad".to_owned())]
		.into_iter()
		.collect();

	assert_eq!(
		hex::encode(head(ops.clone()).signing_payload()),
		"74616c65626f782d686561642d763103000000050000006368756e6b8daf62ac66ff7ad7223be66228813ff6426538d25e336644bc99e396ee7481c901000000000000000000000000000000000100000004000000616e6e61010000000b0000006c757361625f6261626164",
		"the ops window alone moved"
	);

	let mut marks = Marks::default();
	marks.raise("anna", 3);
	marks.raise("john", 1);
	assert_eq!(
		hex::encode(head(ops.with_marks(marks)).signing_payload()),
		"74616c65626f782d686561642d763103000000050000006368756e6b8daf62ac66ff7ad7223be66228813ff6426538d25e336644bc99e396ee7481c901000000000000000000000000000000000100000004000000616e6e61010000000b0000006c757361625f62616261640200000004000000616e6e610300000000000000040000006a6f686e0100000000000000",
		"the marks appended to the payload moved"
	);
}

/// The size estimate is what refuses a stranger's head, so it may be
/// generous and may never be short.
#[test]
fn the_size_estimate_is_never_under_what_serde_writes() {
	for pairs in [
		&[("anna", "lusab_babad")][..],
		&[("anna", "lusab_babad"), ("anna", "babab_dabab")],
		&[("a", "x"), ("b", "y"), ("c", "z")],
		&[("a_user_with_a_long_enough_name__", "gutuk_lusab")],
	] {
		let applied: Applied = pairs
			.iter()
			.map(|(u, o)| ((*u).to_owned(), (*o).to_owned()))
			.collect();
		let written = serde_json::to_string(&applied).unwrap();
		assert!(
			applied.size() >= written.len(),
			"{} estimated for {written}",
			applied.size()
		);
	}
	// The marks half is its own map, and a marks-only window still writes
	// `"ops":{}` — the estimate has to cover both shapes.
	let ops: Applied = [("anna".to_owned(), "lusab_babad".to_owned())]
		.into_iter()
		.collect();
	for marks in [
		Marks::default(),
		[("a".to_owned(), 1u64)].into_iter().collect(),
		[
			("a".to_owned(), 1u64),
			("a_very_long_author_name".to_owned(), u64::MAX),
		]
		.into_iter()
		.collect(),
	] {
		for applied in [
			Applied::default().with_marks(marks.clone()),
			ops.clone().with_marks(marks),
		] {
			let written = serde_json::to_string(&applied).unwrap();
			assert!(
				applied.size() >= written.len(),
				"{} estimated for {written}",
				applied.size()
			);
		}
	}
}

/// A head with nothing to say says nothing: no `applied` key at all. That is
/// the one head layout's empty case, and a head JSON written without the
/// field reads and verifies like any other.
#[test]
fn a_head_with_no_news_carries_no_applied_field() {
	let (pool, dir) = pool("applied_empty");
	let node = node_key(&dir);
	let (plain, _) = pool
		.snapshot("chunk", &dbish(500, 43), &Budget::unlimited())
		.unwrap();
	let json = serde_json::to_string(&plain).unwrap();
	assert!(!json.contains("applied"), "{json}");

	// A head JSON with no `applied` field — what every no-news head is —
	// reads and verifies, because an empty set signs nothing at all.
	let bare = format!(
		r#"{{"format":{HEAD_FORMAT},"dataset":"chunk","manifest":"{}","seq":9,"secs":{},"epoch":0}}"#,
		plain.head.manifest,
		crate::now_secs()
	);
	let bare: Head = serde_json::from_str(&bare).unwrap();
	assert!(bare.applied.is_empty());
	pool.heads().accept(&node.sign(bare)).unwrap();
	assert_eq!(pool.high_water("chunk").unwrap().seq, 9);
}

/// One head layout is written now, and an older one is refused by **version**
/// — never by signature — so a family mid-upgrade reads a release to finish
/// rather than a key bug at midnight.
#[test]
fn an_old_format_is_refused_as_a_format() {
	let (pool, dir) = pool("applied_format");
	let node = node_key(&dir);
	let (plain, _) = pool
		.snapshot("chunk", &dbish(500, 47), &Budget::unlimited())
		.unwrap();

	let mut head = plain.head.clone();
	head.seq = 2;
	head.format = HEAD_FORMAT - 1;
	let err = pool.heads().accept(&node.sign(head)).unwrap_err();
	assert!(
		matches!(&err, PoolError::Format(why) if why.contains("older")),
		"{err}"
	);
	assert_eq!(pool.high_water("chunk").unwrap().seq, 1);
}

/// **An older head on disk is a format question, not corruption.** A
/// format-1/2 head's JSON has no `ops` (the pre-`Applied` shape), so the
/// full parse failed with `missing field \`ops\`` *before* any version
/// check — and gc, scrub and `verify` read that as "not a head" when the
/// truth is "older format, refused". [`crate::head::format_verdict`] peeks
/// the format first, the same move `release::FormatPeek` already made.
#[test]
fn an_older_head_on_disk_is_refused_by_version_not_called_corruption() {
	let (pool, _dir) = pool("older_head_on_disk");
	let (signed, _) = pool
		.snapshot("chunk", &dbish(500, 67), &Budget::unlimited())
		.unwrap();

	// What a format-2 head looked like: `applied` is there, and it is not
	// this build's `{ ops, marks }` pair.
	let old = format!(
		r#"{{"head":{{"format":{},"dataset":"chunk","manifest":"{}","seq":2,"secs":{},"epoch":0,"applied":{{"marks":{{}}}}}},"node":"{}","sig":"{}"}}"#,
		HEAD_FORMAT - 1,
		Address::of(b"an older snapshot"),
		crate::now_secs(),
		hex::encode([0u8; 32]),
		hex::encode([0u8; 64]),
	);
	// The fixture is the shape serde misnames: the pre-parse exists because
	// of exactly this error, so pin that it is still this error.
	let full = serde_json::from_str::<SignedHead>(&old).unwrap_err();
	assert!(full.to_string().contains("ops"), "{full}");
	fs::write(
		pool.root().join("heads/chunk/00000000000000000002.json"),
		&old,
	)
	.unwrap();

	let files = pool.heads().all_checked("chunk").unwrap();
	assert_eq!(files.believed.len(), 1, "the real head still reads");
	assert_eq!(files.unbelievable.len(), 1);
	let (seq, why) = &files.unbelievable[0];
	assert_eq!(*seq, 2);
	assert!(
		why.contains("older") && why.contains("format"),
		"a version question, said as one: {why}"
	);
	assert!(
		!why.contains("not a head") && !why.contains("ops"),
		"never read as corruption: {why}"
	);
	assert_eq!(
		pool.heads().all("chunk").unwrap().len(),
		1,
		"the lenient reader still drops what it can't believe"
	);
	assert_eq!(pool.high_water("chunk").unwrap().seq, signed.head.seq);

	// gc reads the same reason — "older format", never "not a head" — and
	// freezes deletion rather than pretending there is no head (POOL-5).
	let gc = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(gc.unbelievable, 1, "counted, out loud");
	assert!(
		matches!(
			&gc.skipped,
			Some(GcSkipped::UnbelievableHead { seq: 2, why, .. })
				if why.contains("older") && !why.contains("ops")
		),
		"{:?}",
		gc.skipped
	);
}

/// **Per-author marks ride the head and only rise, for their own author.**
/// `docs/replication.md`, "Author marks, not high-waters": a replica refuses
/// a mark lower than one it has already seen, for that author only; the
/// union of the marks live seals advertise is the oldest thing anyone still
/// needs.
#[test]
fn a_mark_rides_the_head_and_only_rises_for_its_own_author() {
	let (pool, dir) = pool("marks");
	let node = node_key(&dir);
	let manifest = Address::of(b"marks");
	let head = |seq: u64, marks: Marks| {
		let applied = Applied::default().with_marks(marks);
		node.sign(Head {
			format: HEAD_FORMAT,
			dataset: "chunk".into(),
			manifest,
			seq,
			secs: crate::now_secs(),
			key_epoch: 0,
			applied,
		})
	};

	let first: Marks = [("anna".to_owned(), 3u64), ("john".to_owned(), 1)]
		.into_iter()
		.collect();
	let signed = head(1, first.clone());
	assert_eq!(
		signed.head.format, HEAD_FORMAT,
		"one layout carries the ops window and the marks alike"
	);
	pool.heads().accept(&signed).unwrap();
	assert_eq!(pool.high_water("chunk").unwrap().marks, first);
	// The marks ride the signed bytes: a hand-edited set doesn't verify.
	let mut forged = signed.clone();
	let mut lie = Marks::default();
	lie.raise("anna", 99);
	forged.head.applied = Applied::default().with_marks(lie);
	assert_eq!(
		pool.heads().accept(&forged),
		Err(PoolError::Signature("Head signature does not verify"))
	);

	// A later seal that names only anna carries john's mark forward: what the
	// high-water holds is per-author maxima, not the newest head's word.
	let mut second = Marks::default();
	second.raise("anna", 5);
	pool.heads().accept(&head(2, second)).unwrap();
	let high = pool.high_water("chunk").unwrap();
	assert_eq!(high.marks.get("anna"), 5);
	assert_eq!(
		high.marks.get("john"),
		1,
		"john was not re-marked, and stands"
	);

	// A head claiming anna at 4 after 5 is a rewind of her coverage …
	let mut lower = Marks::default();
	lower.raise("anna", 4);
	let err = pool.heads().accept(&head(3, lower)).unwrap_err();
	assert!(
		matches!(&err, PoolError::Refused(why) if why.contains("anna")),
		"{err}"
	);
	assert_eq!(
		pool.high_water("chunk").unwrap().seq,
		2,
		"and it never landed"
	);
	// … while an author no seal has named before starts wherever it likes.
	let mut fresh = Marks::default();
	fresh.raise("nina", 1);
	pool.heads().accept(&head(3, fresh)).unwrap();
	assert_eq!(pool.high_water("chunk").unwrap().marks.get("nina"), 1);
}

/// **Silence is not a claim of zero.** A sealer that hasn't seen an
/// author's latest refuses nothing — reading an absent author as mark 0
/// would refuse every lagging replica, which is the opposite of the
/// migration rule ("both are accepted"). The stored mark still only rises.
#[test]
fn a_head_that_names_no_marks_refuses_nothing_and_lowers_nothing() {
	let (pool, dir) = pool("marks_silence");
	let node = node_key(&dir);
	let manifest = Address::of(b"silence");

	let mut five = Marks::default();
	five.raise("anna", 5);
	let marks = |seq: u64, marks: Marks| {
		node.sign(Head {
			format: HEAD_FORMAT,
			dataset: "chunk".into(),
			manifest,
			seq,
			secs: crate::now_secs(),
			key_epoch: 0,
			applied: Applied::default().with_marks(marks),
		})
	};
	pool.heads().accept(&marks(1, five)).unwrap();

	// A head with no marks at all: accepted, and anna's mark stands.
	pool
		.heads()
		.accept(&node.sign(Head {
			format: HEAD_FORMAT,
			dataset: "chunk".into(),
			manifest,
			seq: 2,
			secs: crate::now_secs(),
			key_epoch: 0,
			applied: Applied::default(),
		}))
		.unwrap();
	let high = pool.high_water("chunk").unwrap();
	assert_eq!(high.seq, 2);
	assert_eq!(high.marks.get("anna"), 5, "silence never lowered her mark");

	// And a head that *does* claim less of her is still refused after it.
	let mut lower = Marks::default();
	lower.raise("anna", 4);
	assert!(matches!(
		pool.heads().accept(&marks(3, lower)),
		Err(PoolError::Refused(_))
	));
	assert_eq!(pool.high_water("chunk").unwrap().seq, 2);
}

/// **The live floor is per author, and only what every live head names.**
/// `docs/replication.md`, "Author marks": the oldest fact every live peer
/// already holds is the only fact a trim may drop. The floor is the
/// *minimum* mark among the keys' believable heads, an author one of them
/// stays silent about is not in the floor at all (silence is not a claim),
/// and a key with no believable head makes the whole answer incomplete.
#[test]
fn the_live_floor_is_the_minimum_every_head_names() {
	let (pool, dir) = pool("live_marks");
	let mine = node_key(&dir);
	let peer = NodeKey::load_or_mint(&dir.join("keys/peer.k")).unwrap();
	let stranger = NodeKey::load_or_mint(&dir.join("keys/stranger.k")).unwrap();
	pool.heads().enroll([peer.public()]);

	let manifest = Address::of(b"live_marks");
	let head = |key: &NodeKey, seq: u64, marks: Marks| {
		key.sign(Head {
			format: HEAD_FORMAT,
			dataset: "chunk".into(),
			manifest,
			seq,
			secs: crate::now_secs(),
			key_epoch: 0,
			applied: Applied::default().with_marks(marks),
		})
	};
	let mut three = Marks::default();
	three.raise("anna", 3);
	three.raise("john", 2);
	pool.heads().accept(&head(&peer, 1, three)).unwrap();
	let mut five = Marks::default();
	five.raise("anna", 5);
	five.raise("john", 2);
	pool.heads().accept(&head(&mine, 2, five)).unwrap();

	let live = pool
		.heads()
		.live_marks("chunk", &[peer.public(), mine.public()])
		.unwrap();
	assert!(live.complete, "every key sealed a believable head");
	assert_eq!(live.floor.get("anna"), 3, "the minimum, not the newest");
	assert_eq!(live.floor.get("john"), 2);

	// A later head that stays silent about anna takes her out of the floor
	// entirely: this box may still be owed her facts, so no trim may name
	// her. John, both heads name, keeps the minimum.
	let mut silence = Marks::default();
	silence.raise("john", 3);
	pool.heads().accept(&head(&mine, 3, silence)).unwrap();
	let live = pool
		.heads()
		.live_marks("chunk", &[peer.public(), mine.public()])
		.unwrap();
	assert!(live.complete);
	assert_eq!(live.floor.get("anna"), 0, "silence is not a claim of zero");
	assert_eq!(live.floor.get("john"), 2);

	// A key with no believable head proves nothing: incomplete, and the
	// caller withholds the whole trim rather than trusting the rest.
	let missing = pool
		.heads()
		.live_marks("chunk", &[peer.public(), stranger.public()])
		.unwrap();
	assert!(!missing.complete);
}

/// **No two mark sets sign the same bytes**, for the same reason no two
/// applied sets do: the payload is a concatenation, and every level is
/// length-prefixed so it can only be read one way.
#[test]
fn no_two_mark_sets_sign_the_same_payload() {
	let payload = |pairs: &[(&str, u64)], push_op: bool| {
		let marks: Marks = pairs.iter().map(|(a, n)| ((*a).to_owned(), *n)).collect();
		let mut applied = Applied::default().with_marks(marks);
		if push_op {
			applied.push("anna", "lusab_babad");
		}
		let head = Head {
			format: HEAD_FORMAT,
			dataset: "chunk".into(),
			manifest: Address::of(b"whatever"),
			seq: 1,
			secs: 0,
			key_epoch: 0,
			applied,
		};
		(head.format, head.signing_payload())
	};
	let mut seen = std::collections::BTreeSet::new();
	for (pairs, push) in [
		(&[][..], false),
		(&[], true),
		(&[("a", 1)], false),
		(&[("a", 2)], false),
		(&[("a", 1), ("b", 1)], false),
		(&[("ab", 1)], false),
		(&[("a", 1)], true),
	] {
		assert!(
			seen.insert(payload(pairs, push)),
			"two payloads collided: {pairs:?} op={push}"
		);
	}
}

/// Marks do not buy an older format in: a marks-bearing head below the one
/// layout is refused by **version**, not by signature — the same courtesy
/// the applied set gets.
#[test]
fn marks_in_an_old_format_are_refused_as_a_format() {
	let (pool, dir) = pool("marks_format");
	let node = node_key(&dir);
	let (plain, _) = pool
		.snapshot("chunk", &dbish(500, 59), &Budget::unlimited())
		.unwrap();

	let mut head = plain.head.clone();
	head.seq = 2;
	let mut marks = Marks::default();
	marks.raise("anna", 1);
	head.applied = Applied::default().with_marks(marks);
	head.format = HEAD_FORMAT - 1;
	let err = pool.heads().accept(&node.sign(head)).unwrap_err();
	assert!(
		matches!(&err, PoolError::Format(why) if why.contains("older")),
		"{err}"
	);
	assert_eq!(pool.high_water("chunk").unwrap().seq, 1);
}

/// **A window, not a ledger.** A head rides a 4 KiB control plane, so the
/// news stops where the room does and the rest rides the next one.
#[test]
fn the_applied_set_stops_at_the_ceiling_and_the_head_still_fits_the_wire() {
	let (pool, dir) = pool("applied_ceiling");
	// Newest first, which is the order a pen hands them over in: what falls
	// off the end is the oldest news, and the least missed.
	let applied: Applied = (0..500)
		.map(|i| ("anna".to_owned(), format!("op_{i:06}")))
		.collect();
	assert!(applied.size() <= APPLIED_MAX_BYTES);
	assert!(applied.has("anna", "op_000000"), "the newest made it");
	assert!(!applied.has("anna", "op_000499"), "the oldest waits");

	let (head, _) = pool
		.snapshot_reader_with("chunk", &dbish(500, 53)[..], &Budget::unlimited(), applied)
		.unwrap();
	// `common::wire::WIRE_MAX_BYTES`, spelled out because `pool` can't name
	// it: a head that doesn't fit the wire is a dataset that stops
	// replicating, which is a much worse failure than news arriving late.
	assert!(
		serde_json::to_string(&head).unwrap().len() < 4096,
		"a head has to stay a control-plane message"
	);

	// And a stranger's oversized one is refused. Built the way one would
	// actually arrive — off a wire, as JSON — because the ceiling exists for
	// the head this box did *not* write.
	let ops: Vec<String> = (0..500).map(|i| format!("\"fat_{i:06}\"")).collect();
	let mut fat = head.head.clone();
	fat.seq += 1;
	fat.applied =
		serde_json::from_str(&format!("{{\"ops\":{{\"anna\":[{}]}}}}", ops.join(",")))
			.unwrap();
	assert!(fat.applied.size() > APPLIED_MAX_BYTES);
	assert!(matches!(
		pool.heads().accept(&node_key(&dir).sign(fat)),
		Err(PoolError::Refused(_))
	));
}

#[test]
fn a_stale_head_stops_the_sweep() {
	let (pool, dir) = pool("stale_sweep");
	let node = node_key(&dir);
	let data = dbish(1_000, 31);
	let (first, _) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	let orphan = pool.put_sealed(b"referenced by nobody").unwrap();

	// The newest head is ten days old; the pool has no business reaping a
	// history whose owner can't currently speak for itself.
	pool
		.heads()
		.accept(&node.sign(Head {
			seq: 2,
			secs: crate::now_secs() - 10 * SECS_IN_DAY,
			..first.head
		}))
		.unwrap();

	let before = pool.store().addresses().unwrap().len();
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	let skipped = result.skipped.expect("the gate should have tripped");
	let GcSkipped::StaleHead {
		dataset,
		head_age_secs,
		..
	} = &skipped
	else {
		panic!("the freshness gate, not another one: {skipped:?}");
	};
	assert_eq!(dataset, "chunk");
	assert!(head_age_secs.unwrap() > SECS_IN_DAY);
	assert!(skipped.to_string().starts_with("skipped, stale head"));
	assert_eq!((result.swept, result.heads_dropped), (0, 0));
	assert_eq!(pool.store().addresses().unwrap().len(), before);
	assert!(pool.store().has(&orphan), "nothing was deleted");
}

#[test]
fn a_fresh_head_lets_the_sweep_run() {
	let (pool, _dir) = pool("fresh_sweep");
	let data = dbish(1_000, 37);
	let (head, _) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	let orphan = pool.put_sealed(b"referenced by nobody").unwrap();
	// Blobs younger than the grace window survive too, so a snapshot in flight
	// can't be swept out from under itself — age this one past it.
	age_out(&pool, &orphan, 2 * SECS_IN_DAY);

	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.skipped, None);
	assert_eq!(result.heads_kept, 1);
	assert_eq!(result.swept, 1);
	assert!(result.bytes_freed > 0);
	assert!(!pool.store().has(&orphan));
	for address in pool.blobs_of(&head).unwrap() {
		assert!(pool.store().has(&address), "{address} was reachable");
	}
	assert_eq!(pool.restore("chunk").unwrap(), data);
}

/// **The boot-order fence (TO_FIX #6).** gc marks only from heads that
/// verify against the currently-enrolled set, which resets to `[own key]`
/// at boot — so "apply the record before the first gc" used to be an
/// ordering `talebox` boot upheld and nothing enforced. Now the pool does:
/// a doc on disk that nobody applied gates every deletion.
#[test]
fn gc_will_not_sweep_under_an_unapplied_placement_doc() {
	let (pool, _dir) = pool("gc_fence");
	let (head, _) = pool
		.snapshot("chunk", &dbish(1_000, 71), &Budget::unlimited())
		.unwrap();
	let orphan = pool.put_sealed(b"referenced by nobody").unwrap();
	age_out(&pool, &orphan, 2 * SECS_IN_DAY);

	// A record lands on disk. Writing and parsing it is
	// `common::federation`'s business; the fence only cares that it exists
	// and that nobody has applied it to this handle yet.
	fs::create_dir_all(pool.fed_dir()).unwrap();
	fs::write(pool.fed_dir().join(FED_DOC_FILE), b"{}").unwrap();

	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.skipped, Some(GcSkipped::DocUnapplied));
	assert_eq!(
		(result.swept, result.heads_dropped),
		(0, 0),
		"an unapplied doc gates every deletion"
	);
	assert!(result.marked > 0, "…but never the marking");
	assert!(pool.store().has(&orphan));

	// Applying the doc — any `enroll`, which is exactly what a doc delivery
	// does — lifts the fence for this handle.
	pool.enroll([pool.node_public()]);
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.skipped, None);
	assert_eq!(result.swept, 1);
	assert!(!pool.store().has(&orphan));
	for address in pool.blobs_of(&head).unwrap() {
		assert!(pool.store().has(&address), "{address} was reachable");
	}
}

/// A [`crate::MarkSource`] that answers whatever a test hands it.
pub struct FakeMarks(pub Vec<Address>);

impl crate::MarkSource for FakeMarks {
	fn marks(&self) -> PoolResult<Vec<Address>> { Ok(self.0.clone()) }
}

/// …and one whose walk fails, the way a spine that won't read does.
struct BrokenMarks;

impl crate::MarkSource for BrokenMarks {
	fn marks(&self) -> PoolResult<Vec<Address>> {
		Err(PoolError::Io("the records won't read".into()))
	}
}

/// **A registered mark keeps a live original no head reaches.** Kurji
/// seals uploads with [`Pool::seal_file`] and names the manifest on its
/// record, never on a head; without the source, gc sees an old orphan.
#[test]
fn a_registered_mark_keeps_a_blob_no_head_reaches() {
	let (pool, _dir) = pool("marks_keep");
	// A fresh head, so the freshness gate lets the sweep run at all
	pool
		.snapshot("chunk", &dbish(1_000, 91), &Budget::unlimited())
		.unwrap();

	let plain = dbish(30_000, 92);
	let (manifest, stats) = pool
		.seal_file("kurji", plain.as_slice(), &Budget::unlimited())
		.unwrap();
	assert!(stats.new_chunks > 0);
	let marked = pool.expand_marks(vec![manifest]).unwrap();
	assert!(marked.len() > 1, "a chunked original, not one blob");
	// Old enough that only the mark can save them
	for address in &marked {
		age_out(&pool, address, 2 * SECS_IN_DAY);
	}

	pool.set_mark_source(Arc::new(FakeMarks(vec![manifest])));
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.skipped, None);
	assert_eq!(result.swept, 0);
	for address in &marked {
		assert!(pool.store().has(address), "{address} was marked");
	}
	assert!(result.marked >= marked.len());
}

/// **F9's pool half.** `can_restore` asks for the manifest *and* its
/// chunks, not the manifest's file: a torn import leaves one without the
/// other, and a caller that takes the stat for a restore deletes the last
/// copy of the bytes (kurji's eviction is that caller).
#[test]
fn can_restore_needs_the_chunks_not_just_the_manifest() {
	let (pool, _dir) = pool("can_restore");
	// Past `CHUNK_MAX`, so the cut is two chunks at the very least.
	let data = dbish(8_000, 41);
	assert!(data.len() > chunker::CHUNK_MAX, "a two-chunk fixture");
	let (manifest, _) = pool
		.seal_file("kurji", data.as_slice(), &Budget::unlimited())
		.unwrap();
	assert!(pool.can_restore("kurji", &manifest), "sealed whole");

	// A torn import: the manifest landed, one chunk didn't.
	let chunk = pool
		.store()
		.addresses()
		.unwrap()
		.into_iter()
		.find(|a| a != &manifest)
		.expect("a chunk");
	fs::remove_file(pool.store().path_of(&chunk)).unwrap();
	assert!(
		pool.store().has(&manifest),
		"the manifest is still a green stat"
	);
	assert!(!pool.can_restore("kurji", &manifest), "…and not a restore");
}

/// **A mark source that won't read freezes the sweep** — a partial mark
/// set must never authorize a deletion, exactly like an owner manifest
/// that won't read.
#[test]
fn a_mark_source_that_errs_freezes_the_sweep() {
	let (pool, _dir) = pool("marks_err");
	pool
		.snapshot("chunk", &dbish(1_000, 93), &Budget::unlimited())
		.unwrap();
	let orphan = pool.put_sealed(b"referenced by nobody").unwrap();
	age_out(&pool, &orphan, 2 * SECS_IN_DAY);
	pool.set_mark_source(Arc::new(BrokenMarks));

	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	let skipped = result.skipped.expect("a partial mark set gates the sweep");
	assert!(matches!(skipped, GcSkipped::Marks { .. }), "{skipped:?}");
	assert!(skipped.to_string().contains("mark source"), "{skipped}");
	assert_eq!(result.swept, 0);
	assert!(result.marked > 0, "the heads' marks still ran");
	assert!(pool.store().has(&orphan), "nothing was deleted");
}

/// **A mark is a manifest, and keeping it keeps its chunks.** The gc that
/// expands the mark must leave the manifest *and* every chunk it names.
#[test]
fn a_marked_manifest_keeps_its_chunks() {
	let (pool, _dir) = pool("marks_chunks");
	pool
		.snapshot("chunk", &dbish(500, 94), &Budget::unlimited())
		.unwrap();
	let plain = dbish(50_000, 95);
	let (manifest, _) = pool
		.seal_file("kurji", plain.as_slice(), &Budget::unlimited())
		.unwrap();
	let chunks = pool.manifest_at("kurji", &manifest).unwrap().chunks;
	assert!(chunks.len() > 1, "the fixture has to cut more than once");
	for address in chunks.iter().chain(std::iter::once(&manifest)) {
		age_out(&pool, address, 2 * SECS_IN_DAY);
	}
	pool.set_mark_source(Arc::new(FakeMarks(vec![manifest])));

	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.skipped, None);
	assert_eq!(result.swept, 0, "a mark expands to its chunks");
	for chunk in &chunks {
		assert!(pool.store().has(chunk), "chunk {chunk} survived the sweep");
	}
	assert!(pool.store().has(&manifest));
}

/// **`seal_file` is the snapshot seal without a head.** A file streams in
/// and back out; a re-seal of the same bytes lands on the same manifest
/// and writes — and encrypts — nothing new (the same ask-before-encrypting
/// guarantee a snapshot re-seal gets, docs/ram.md S3).
#[test]
fn seal_file_streams_a_file_and_a_reseal_writes_no_new_chunks() {
	let (pool, dir) = pool("seal_file");
	let plain = dbish(30_000, 96);
	let path = dir.join("original.bin");
	fs::write(&path, &plain).unwrap();

	let (manifest, first) = pool
		.seal_file(
			"kurji",
			fs::File::open(&path).unwrap(),
			&Budget::unlimited(),
		)
		.unwrap();
	assert!(first.chunks > 1, "a chunked original");
	assert_eq!(
		first.new_chunks, first.chunks,
		"a first seal writes them all"
	);
	assert_eq!(first.plain_bytes, plain.len() as u64);
	let encrypted = pool.chunks_encrypted();

	// The stream reassembles to the same bytes — no head required.
	let mut reader = pool.restore_file_reader("kurji", &manifest).unwrap();
	assert_eq!(reader.len(), plain.len() as u64);
	let mut back = Vec::new();
	reader.read_to_end(&mut back).unwrap();
	assert_eq!(back, plain);

	// A re-delivery: same address, nothing new written, nothing new sealed.
	let (again, second) = pool
		.seal_file(
			"kurji",
			fs::File::open(&path).unwrap(),
			&Budget::unlimited(),
		)
		.unwrap();
	assert_eq!(again, manifest, "the same bytes seal to the same address");
	assert_eq!(second.chunks, first.chunks);
	assert_eq!(second.new_chunks, 0, "a re-seal writes no new chunks");
	assert_eq!(
		pool.chunks_encrypted(),
		encrypted,
		"…and encrypts nothing anew"
	);
}

/// The barrier count a blob became durable at, from the store's test-only
/// seam (`store::barriers`).
fn durable_at(pool: &Pool, address: &Address) -> u64 {
	crate::store::barriers::durable_at(&pool.store().path_of(address))
		.unwrap_or_else(|| panic!("{address} was never made durable"))
}

/// **One barrier per seal, not two per chunk.** A seal of a couple of
/// chunks and a seal of dozens pay the same handful of barriers: the
/// chunks share one (`syncfs`), and only the manifest after them pays its
/// own two. Before this, a seal paid a `fsync` per chunk *and* a directory
/// `fsync` — 1328 chunks and 21 s of barrier for a 100 MB upload
/// (docs/kurji.md, P18).
///
/// Linux only: elsewhere there is no `syncfs`, and a chunk pays
/// [`crate::store::Store::put`]'s two barriers on its way down.
#[cfg(target_os = "linux")]
#[test]
fn a_seal_pays_one_barrier_however_many_chunks_it_has() {
	use crate::store::barriers;
	let (pool, _dir) = pool("seal_barriers");

	let before = barriers::count();
	let (_manifest, one) = pool
		.seal_file("kurji", dbish(2_000, 97).as_slice(), &Budget::unlimited())
		.unwrap();
	let small = barriers::count() - before;

	let at = barriers::count();
	let (manifest, many) = pool
		.seal_file("kurji", dbish(60_000, 98).as_slice(), &Budget::unlimited())
		.unwrap();
	let big = barriers::count() - at;

	assert!(many.chunks >= 20, "the fixture has to cut many times");
	assert!(one.chunks * 4 < many.chunks);
	assert_eq!(
		big, small,
		"{} chunks paid {big} barriers where {} paid {small}",
		many.chunks, one.chunks
	);
	assert!(big <= 3, "one barrier for the chunks, two for the manifest");

	// The same answer from the other end: every chunk of that seal became
	// durable at one count — the seal's own barrier, the one before the
	// manifest was written.
	let chunks = pool.manifest_at("kurji", &manifest).unwrap().chunks;
	let epochs: BTreeSet<u64> = chunks.iter().map(|c| durable_at(&pool, c)).collect();
	assert_eq!(
		epochs.len(),
		1,
		"{} chunks became durable at {} barriers",
		chunks.len(),
		epochs.len()
	);
	assert_eq!(epochs.iter().next(), Some(&(at + 1)));
}

/// **The manifest is written after the chunks it names are durable.**
/// D3's hazard: a crash between the chunk writes and the manifest — or the
/// signed head [`Pool::snapshot_chunks`] hangs over one — must not leave a
/// manifest naming a chunk whose bytes or name never reached the disk. The
/// seam stamps each blob with the barrier count it was durable at, so
/// "strictly after" is a comparison this test can make.
#[test]
fn a_seals_manifest_is_durable_after_every_chunk_it_names() {
	let (pool, _dir) = pool("seal_order");
	let (manifest, _stats) = pool
		.seal_file("kurji", dbish(60_000, 99).as_slice(), &Budget::unlimited())
		.unwrap();
	let chunks = pool.manifest_at("kurji", &manifest).unwrap().chunks;
	assert!(chunks.len() > 1, "the fixture has to cut more than once");

	let named_at = durable_at(&pool, &manifest);
	for chunk in &chunks {
		let chunk_at = durable_at(&pool, chunk);
		assert!(
			chunk_at < named_at,
			"chunk {chunk} is durable at {chunk_at}, its manifest at {named_at}"
		);
	}
}

/// **A dedup hit is a touch.** `Store::put` on content already held
/// refreshes the blob's mtime, so a blob a snapshot just re-referenced
/// reads as young to the sweep — a gc racing that snapshot can't reap it.
#[test]
fn a_blob_a_put_just_re_referenced_is_not_sweepable() {
	let (pool, _dir) = pool("dedup_sweep");
	// A fresh head, so the freshness gate lets the sweep run at all
	pool
		.snapshot("chunk", &dbish(1_000, 67), &Budget::unlimited())
		.unwrap();

	let album = pool.put_sealed(b"the family album").unwrap();
	age_out(&pool, &album, 10 * SECS_IN_DAY);

	// Ten days orphaned, then re-put: same bytes, same address, fresh clock
	assert_eq!(pool.put_sealed(b"the family album").unwrap(), album);
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.swept, 0);
	assert!(
		pool.store().has(&album),
		"the re-referenced blob is young again"
	);

	// …and with nobody re-referencing it, it is exactly what the sweep is for
	age_out(&pool, &album, 10 * SECS_IN_DAY);
	assert_eq!(pool.gc(&Policy::default(), SECS_IN_DAY).unwrap().swept, 1);
	assert!(!pool.store().has(&album));
}

#[test]
fn retention_parses() {
	assert_eq!("90d,12m".parse::<Retention>().unwrap(), Retention {
		daily: 90,
		monthly: 12
	});
	assert_eq!(Retention::default(), "90d,12m".parse().unwrap());
	assert_eq!(" 7d , 3m ".parse::<Retention>().unwrap(), Retention {
		daily: 7,
		monthly: 3
	});
	assert_eq!("7d".parse::<Retention>().unwrap(), Retention {
		daily: 7,
		monthly: 0
	});
	assert_eq!(Retention::default().to_string(), "90d,12m");
	// Multi-byte last characters included: this parses a config field and a
	// record, so "12µ" is a refusal, never a char-boundary panic.
	for bad in ["", "90", "90x", "d", "0d,0m", "-1d", "12µ", "90д"] {
		assert!(
			matches!(bad.parse::<Retention>(), Err(PoolError::Format(_))),
			"'{bad}' should not parse"
		);
	}
	// …and rides a Policy through serde as the string a record writes
	let policy: Policy = serde_json::from_str(r#"{"blobs":1,"history":"30d,6m"}"#).unwrap();
	assert_eq!(policy.blobs, Width::Count(1));
	assert_eq!(policy.history.daily, 30);
	assert!(
		serde_json::to_string(&policy)
			.unwrap()
			.contains(r#""30d,6m""#)
	);
	// …and the width out of the record, both spellings
	let wide: Policy =
		serde_json::from_str(r#"{"blobs":"everywhere","history":"90d,12m"}"#).unwrap();
	assert_eq!(wide.blobs, Width::Everywhere);
	assert_eq!(wide.blobs.wanted(&[]), 0);
	assert!(
		serde_json::to_string(&wide)
			.unwrap()
			.contains(r#""everywhere""#),
		"an every-member width keeps its name"
	);
	assert_eq!(Width::Writer.wanted(&[]), 1);
}

#[test]
fn retention_drops_heads_without_moving_the_high_water() {
	let (pool, dir) = pool("retention");
	let node = node_key(&dir);
	let data = dbish(1_000, 41);
	let (first, _) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	let now = crate::now_secs();

	for (seq, secs) in [
		(2, now - 3 * SECS_IN_DAY),
		(3, now - 2 * SECS_IN_DAY),
		(4, now),
	] {
		pool
			.heads()
			.accept(&node.sign(Head {
				seq,
				secs,
				..first.head.clone()
			}))
			.unwrap();
	}

	let policy = Policy {
		history: "1d".parse().unwrap(),
		..Default::default()
	};
	let result = pool.gc(&policy, SECS_IN_DAY).unwrap();
	assert_eq!((result.heads_kept, result.heads_dropped), (1, 3));
	assert_eq!(pool.latest_head("chunk").unwrap().unwrap().head.seq, 4);
	assert_eq!(
		pool.high_water("chunk").unwrap().seq,
		4,
		"forgetting a head never rewinds the high-water"
	);
	assert_eq!(pool.restore("chunk").unwrap(), data);
}

#[test]
fn a_shortfall_is_a_state_not_an_error() {
	let (pool, _dir) = pool("durable");
	let address = pool.put_sealed(b"the family album").unwrap();
	let me = pool.self_node();

	// The default policy is deliberately unsatisfiable on one box
	let d = pool
		.ensure_durable(&address, &Policy::default(), std::slice::from_ref(&me))
		.unwrap();
	assert_eq!((d.copies, d.households, d.wanted), (1, 1, 2));
	let shortfall = d.shortfall.expect("one household is the amber");
	assert_eq!((shortfall.wanted, shortfall.have), (2, 1));

	// A pool of one satisfies a policy of one
	let one = Policy {
		blobs: Width::Count(1),
		..Default::default()
	};
	assert_eq!(
		pool
			.ensure_durable(&address, &one, std::slice::from_ref(&me))
			.unwrap()
			.shortfall,
		None
	);

	// A second household on paper doesn't hold anything yet: there is no
	// wire until chapter 3, so it reports short rather than lying.
	let cousin = Node::new(NodeKey::mint().public(), "cousins");
	let d = pool
		.ensure_durable(&address, &Policy::default(), &[me, cousin])
		.unwrap();
	assert_eq!(d.copies, 1);
	assert!(d.shortfall.is_some());

	// A dedup hit is a claim, not a shortcut: the same content put twice is
	// the same address, and still comes through ensure_durable.
	assert_eq!(pool.put_sealed(b"the family album").unwrap(), address);
	assert!(
		pool
			.ensure_durable(&address, &one, &[pool.self_node()])
			.is_ok()
	);

	// Claiming something the pool doesn't hold is a real error
	let missing = Address::of(b"never sealed");
	assert!(matches!(
		pool.ensure_durable(&missing, &one, &[pool.self_node()]),
		Err(PoolError::NotFound(_))
	));
}

#[test]
fn a_spent_budget_pauses_and_the_next_call_resumes() {
	let (pool, _dir) = pool("budget");
	let data = dbish(20_000, 43);
	let budget = Budget {
		max_new_blobs: Some(2),
		pace: Some(Duration::from_millis(1)),
		..Budget::unlimited()
	};

	let Err(PoolError::BudgetExhausted(stats)) = pool.snapshot("chunk", &data, &budget)
	else {
		panic!("the budget should have run out");
	};
	assert_eq!(stats.new_chunks, 2);
	assert!(stats.sealed_bytes > 0);
	assert_eq!(
		pool.high_water("chunk").unwrap().seq,
		0,
		"a paused seal writes no head"
	);

	// The chunks it did write are in the store, so the retry only pays for
	// the rest — this is what keeps a first seal off a Pi's critical path.
	let (head, stats) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	assert_eq!(stats.new_chunks, stats.chunks - 2);
	assert_eq!(head.head.seq, 1);
	assert_eq!(pool.restore("chunk").unwrap(), data);
}

/// **Streaming seal is the buffered seal (TO_FIX #1).** Same cuts, same
/// chunks, same sealed manifest — so the two paths dedup against each other
/// and a caller may pick by memory bill alone.
#[test]
fn a_streamed_snapshot_is_the_buffered_one() {
	let (pool, _dir) = pool("stream_seal");
	let data = dbish(20_000, 91);
	let (buffered, first) = pool.snapshot("a", &data, &Budget::unlimited()).unwrap();
	assert!(first.chunks > 1, "the fixture must span several chunks");

	let (streamed, stats) = pool
		.snapshot_reader("b", data.as_slice(), &Budget::unlimited())
		.unwrap();
	assert_eq!(
		streamed.head.manifest, buffered.head.manifest,
		"same cuts, same chunks, same manifest address"
	);
	assert_eq!(
		pool.manifest_of(&streamed).unwrap().chunks,
		pool.manifest_of(&buffered).unwrap().chunks
	);
	assert_eq!(
		stats.new_chunks, 0,
		"every streamed chunk was a dedup hit against the buffered seal"
	);
	assert_eq!(stats.plain_bytes, data.len() as u64);
	assert_eq!(pool.restore("b").unwrap(), data);

	// …and the empty stream is the empty slice.
	let (empty, stats) = pool
		.snapshot_reader("c", [].as_slice(), &Budget::unlimited())
		.unwrap();
	assert_eq!(stats.chunks, 0);
	assert_eq!(pool.restore_head(&empty).unwrap(), b"");
}

/// **Ask before encrypting** (docs/ram.md, S3). A seal used to run
/// zstd+AEAD over every chunk before the store was asked whether it
/// already held the blob — 12 s of CPU to write 0 bytes on a re-seal
/// that changed nothing. What this pins is that skipping the crypto
/// changes nothing else: the same manifest address, the same
/// [`SealStats`], the same blobs on disk.
#[test]
fn a_re_seal_only_encrypts_what_changed() {
	let (pool, dir) = pool("seal_cache");
	let data = dbish(20_000, 71);
	let (first, first_stats) = pool.snapshot("a", &data, &Budget::unlimited()).unwrap();
	assert!(
		first_stats.chunks > 1,
		"the fixture must span several chunks"
	);
	assert_eq!(
		pool.chunks_encrypted(),
		first_stats.chunks as u64,
		"a cold pool pays for every chunk"
	);

	// The same bytes again: every chunk is a hit, and the crypto path does
	// not run once — while the stats and the head say exactly what they
	// said when it did.
	let cold = pool.chunks_encrypted();
	let (again, stats) = pool.snapshot("b", &data, &Budget::unlimited()).unwrap();
	assert_eq!(
		pool.chunks_encrypted(),
		cold,
		"not one chunk was compressed or encrypted twice"
	);
	assert_eq!(stats.chunks, first_stats.chunks);
	assert_eq!(stats.new_chunks, 0, "a cache hit is a dedup hit");
	assert_eq!(stats.sealed_bytes, 0);
	assert_eq!(stats.plain_bytes, data.len() as u64);
	assert_eq!(
		again.head.manifest, first.head.manifest,
		"the same plaintext is the same manifest address"
	);

	// …and it is the *uncached* path's address too. A second handle on the
	// same pool and the same keys has an empty cache, so this seals the
	// long way round — which is what a box that restarted does.
	let cold_handle = Pool::open_at(
		dir.join("pool"),
		&dir.join("keys/family.k"),
		&dir.join("keys/node.k"),
	)
	.unwrap();
	let (uncached, stats) = cold_handle
		.snapshot("c", &data, &Budget::unlimited())
		.unwrap();
	assert_eq!(
		uncached.head.manifest, first.head.manifest,
		"the cache predicts what the crypto produces, it doesn't decide it"
	);
	assert_eq!(stats.new_chunks, 0);
	assert_eq!(cold_handle.chunks_encrypted(), stats.chunks as u64);

	// An appended tail: content-defined chunking re-cuts the end only, so
	// exactly the chunks that are new pay, and nothing before them does.
	let mut grown = data.clone();
	grown.extend_from_slice(&dbish(400, 72));
	let before = pool.chunks_encrypted();
	let (_, stats) = pool.snapshot("a", &grown, &Budget::unlimited()).unwrap();
	assert!(stats.new_chunks > 0, "the tail really is new");
	assert_eq!(
		pool.chunks_encrypted() - before,
		stats.new_chunks as u64,
		"only the new chunks paid for zstd+AEAD"
	);

	// **A hit whose blob gc already took is not a hit.** `freshen` says
	// the bytes are gone and the seal falls through and writes them again,
	// because an address in a manifest with nothing behind it is a head
	// that can never be restored.
	let victim = pool.manifest_of(&first).unwrap().chunks[1];
	fs::remove_file(pool.store().path_of(&victim)).unwrap();
	let (_, stats) = pool.snapshot("d", &data, &Budget::unlimited()).unwrap();
	assert_eq!(stats.new_chunks, 1, "the swept blob was written again");
	assert!(pool.store().has(&victim));
	assert_eq!(pool.restore("d").unwrap(), data);
}

/// A family key arriving over the wire is a different world of addresses,
/// and the S3 cache must not carry the old one into it.
///
/// It can't, structurally: the cache is keyed on
/// `keyed-blake3(family_key, plaintext)`, so a lookup under the new key
/// simply doesn't find rows written under the old one — the wholesale
/// clear in `take_family_key` is hygiene on top of that. What is asserted
/// here is the fact a keeper would notice either way: the same bytes seal
/// afresh, to new addresses, under the key their family actually holds.
#[test]
fn a_key_swap_is_a_new_world_of_addresses() {
	let dir = tmp("seal_cache_swap");
	let open = |name: &str| {
		Pool::open_at(
			dir.join(name),
			&dir.join(format!("{name}.family.k")),
			&dir.join(format!("{name}.node.k")),
		)
		.unwrap()
	};
	let (north, south) = (open("north"), open("south"));
	let data = dbish(2_000, 5);
	let (before, _) = south.snapshot("a", &data, &Budget::unlimited()).unwrap();
	let warm = south.chunks_encrypted();

	let aad = b"north -> south @ 2";
	let sealed = north.family_key_for(&south.node_public(), aad).unwrap();
	south.take_family_key(&sealed, aad).unwrap();

	let (after, stats) = south.snapshot("a", &data, &Budget::unlimited()).unwrap();
	assert_ne!(
		after.head.manifest, before.head.manifest,
		"a new key seals the same bytes to new addresses"
	);
	assert_eq!(
		south.chunks_encrypted() - warm,
		stats.chunks as u64,
		"every chunk was sealed afresh, not answered from the old key's rows"
	);
	assert_eq!(
		stats.new_chunks, stats.chunks,
		"and every one is a new blob"
	);
	assert_eq!(south.restore("a").unwrap(), data);
}

/// …and streaming restore is the buffered restore: same checks, one chunk
/// in memory at a time, and a missing chunk still refuses by name.
#[test]
fn a_streamed_restore_is_the_buffered_one() {
	use std::io::Read;
	let (pool, _dir) = pool("stream_restore");
	let data = dbish(20_000, 97);
	let (head, _) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();

	let mut reader = pool.restore_head_reader(&head).unwrap();
	assert_eq!(reader.len(), data.len() as u64);
	let mut out = Vec::new();
	reader.read_to_end(&mut out).unwrap();
	assert_eq!(out, data);
	assert_eq!(out, pool.restore_head(&head).unwrap());

	// A chunk that is gone errors mid-stream, and the error crosses the
	// `io::Read` boundary without flattening into a string.
	let victim = pool.manifest_of(&head).unwrap().chunks[1];
	fs::remove_file(pool.store().path_of(&victim)).unwrap();
	let mut reader = pool.restore_head_reader(&head).unwrap();
	let err = reader.read_to_end(&mut Vec::new()).unwrap_err();
	let err = PoolError::from_io(err);
	assert!(
		matches!(&err, PoolError::NotFound(name) if name.contains(&victim.to_string())),
		"a refusal by name, round-tripped: {err}"
	);
}

/// The budget pauses a streamed seal exactly as it pauses a buffered one,
/// and the retry resumes for the price of what's left.
#[test]
fn a_streamed_seal_pauses_on_its_budget_and_resumes() {
	let (pool, _dir) = pool("stream_budget");
	let data = dbish(20_000, 43);
	let budget = Budget {
		max_new_blobs: Some(2),
		..Budget::unlimited()
	};

	let Err(PoolError::BudgetExhausted(stats)) =
		pool.snapshot_reader("chunk", data.as_slice(), &budget)
	else {
		panic!("the budget should have run out");
	};
	assert_eq!(stats.new_chunks, 2);
	assert_eq!(
		pool.high_water("chunk").unwrap().seq,
		0,
		"a paused seal writes no head"
	);

	let (head, stats) = pool
		.snapshot_reader("chunk", data.as_slice(), &Budget::unlimited())
		.unwrap();
	assert_eq!(stats.new_chunks, stats.chunks - 2);
	assert_eq!(head.head.seq, 1);
	assert_eq!(pool.restore("chunk").unwrap(), data);
}

#[test]
fn a_crash_leaves_no_blob_that_looks_complete() {
	let (pool, dir) = pool("partials");
	let address = pool.put_sealed(b"whole").unwrap();
	let leaf = pool
		.store()
		.path_of(&address)
		.parent()
		.unwrap()
		.to_path_buf();

	// A crash's leftover is a part nobody has touched in a long time…
	let stale = leaf.join("deadbeef.1234-0.part");
	fs::write(&stale, b"half a blob").unwrap();
	fs::File::options()
		.write(true)
		.open(&stale)
		.unwrap()
		.set_modified(SystemTime::now() - Duration::from_secs(2 * 3600))
		.unwrap();
	// …while a seal in flight in a second process looks just like it, fresh
	let fresh = leaf.join("cafef00d.5678-0.part");
	fs::write(&fresh, b"a seal in flight").unwrap();

	assert_eq!(
		pool.store().addresses().unwrap(),
		vec![address],
		"a .part is never mistaken for a blob"
	);
	// Re-opening reaps the crash and leaves the live writer alone
	Pool::open_at(
		dir.join("pool"),
		&dir.join("keys/family.k"),
		&dir.join("keys/node.k"),
	)
	.unwrap();
	assert!(!stale.exists(), "the stale part is reaped");
	assert!(fresh.exists(), "a fresh part may still have a live writer");
}

#[test]
fn keys_are_minted_once_and_then_reused() {
	let dir = tmp("keys");
	let (family, node) = (dir.join("keys/family.k"), dir.join("keys/node.k"));
	let first = Pool::open_at(dir.join("pool"), &family, &node).unwrap();
	assert_eq!(fs::read(&family).unwrap().len(), 32);
	assert_eq!(fs::read(&node).unwrap().len(), 32);

	let (head, _) = first
		.snapshot("chunk", b"a graph", &Budget::unlimited())
		.unwrap();
	let again = Pool::open_at(dir.join("pool"), &family, &node).unwrap();
	assert_eq!(again.node_public(), first.node_public());
	assert_eq!(again.restore("chunk").unwrap(), b"a graph");
	assert_eq!(again.latest_head("chunk").unwrap(), Some(head));
}

/// **An unreadable key is never minted over.** A permissions error after a
/// sudo'd restore, or a dying disk, must not read as "no key yet": the mint
/// lands over the real key by rename (a directory permission), the box
/// boots green, and every blob already sealed answers "Decrypt failed" at
/// restore time, months later. Same rule for every key reader.
#[cfg(unix)]
#[test]
fn an_unreadable_key_is_never_minted_over() {
	use std::os::unix::fs::PermissionsExt;

	use crate::{
		release::RootKey,
		seal::{read_key32, write_key32},
	};
	let dir = tmp("unreadable_key");
	let (family, node) = (dir.join("keys/family.k"), dir.join("keys/node.k"));
	let root = dir.join("pool");
	let data = dbish(300, 61);
	Pool::open_at(&root, &family, &node)
		.unwrap()
		.snapshot("chunk", &data, &Budget::unlimited())
		.unwrap();
	let before = (fs::read(&family).unwrap(), fs::read(&node).unwrap());

	for key in [&family, &node] {
		fs::set_permissions(key, fs::Permissions::from_mode(0o000)).unwrap();
		if fs::read(key).is_ok() {
			return; // root reads through permission bits; nothing to pin here
		}
		let err = Pool::open_at(&root, &family, &node)
			.err()
			.expect("opened over a bad key");
		assert!(matches!(err, PoolError::Io(_)), "{err}");
		assert!(matches!(read_key32(key), Err(PoolError::Io(_))));
		fs::set_permissions(key, fs::Permissions::from_mode(0o600)).unwrap();
	}
	assert_eq!(
		(fs::read(&family).unwrap(), fs::read(&node).unwrap()),
		before,
		"the key files are untouched"
	);
	assert_eq!(
		Pool::open_at(&root, &family, &node)
			.unwrap()
			.restore("chunk")
			.unwrap(),
		data
	);

	// The release root reads its secret the same way
	let (secret, public) = (dir.join("keys/release.k"), dir.join("keys/release.pub"));
	write_key32(&secret, &[7u8; 32]).unwrap();
	fs::set_permissions(&secret, fs::Permissions::from_mode(0o000)).unwrap();
	let err = RootKey::load_or_mint(&secret, &public)
		.err()
		.expect("minted over a bad key");
	assert!(matches!(err, PoolError::Io(_)), "{err}");
	assert!(
		!public.exists(),
		"no public half for a key that wasn't read"
	);
	fs::set_permissions(&secret, fs::Permissions::from_mode(0o600)).unwrap();
	assert_eq!(fs::read(&secret).unwrap(), [7u8; 32]);
}

/// **A pool with history and no key is a restore that forgot its keyring,
/// not a first boot.** Minting would seal new blobs under a key nothing
/// else has, beside blobs nothing can read any more; a fresh node key can't
/// believe the heads the old one signed, and gc sweeps what it can't
/// believe. Either way the estate is gone and the box said nothing.
#[test]
fn a_pool_with_history_never_mints_a_key() {
	let dir = tmp("no_mint_over_history");
	let (family, node) = (dir.join("keys/family.k"), dir.join("keys/node.k"));
	let root = dir.join("pool");
	let data = dbish(300, 67);
	Pool::open_at(&root, &family, &node)
		.unwrap()
		.snapshot("chunk", &data, &Budget::unlimited())
		.unwrap();
	let before = (fs::read(&family).unwrap(), fs::read(&node).unwrap());

	for (key, bytes) in [(&family, &before.0), (&node, &before.1)] {
		fs::remove_file(key).unwrap();
		let err = Pool::open_at(&root, &family, &node)
			.err()
			.expect("opened over a bad key");
		assert!(matches!(err, PoolError::Refused(_)), "{err}");
		assert!(!key.exists(), "a refusal mints nothing");
		fs::write(key, bytes).unwrap();
	}
	assert_eq!(
		Pool::open_at(&root, &family, &node)
			.unwrap()
			.restore("chunk")
			.unwrap(),
		data
	);

	// An empty folder is still a first boot, and needs no human
	let fresh = dir.join("fresh");
	Pool::open_at(
		&fresh,
		&dir.join("fresh_keys/family.k"),
		&dir.join("fresh_keys/node.k"),
	)
	.unwrap();
	assert!(dir.join("fresh_keys/family.k").is_file());
}

/// The doc's test-of-absence: the pool must never leak into `client`. The app
/// holds no family key and never seals — if it did, "the phone was stolen"
/// would become "the estate was stolen".
#[test]
fn the_pool_never_reaches_the_app() {
	let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
	let mut checked = 0;
	for manifest in [
		"client/Cargo.toml",
		"app/src-tauri/Cargo.toml",
		"app/Cargo.toml",
	] {
		let path = PathBuf::from(root).join(manifest);
		let Ok(text) = fs::read_to_string(&path) else {
			continue;
		};
		checked += 1;
		for line in text.lines().map(str::trim) {
			assert!(
				!line.starts_with("pool") && !line.contains("\"pool\""),
				"{manifest} must not depend on the pool: '{line}'"
			);
		}
	}
	assert!(checked > 0, "no downstream manifest found to check");

	// …and the pool stays a library: no axum, no services, nothing of ours
	let mine = include_str!("../Cargo.toml");
	for forbidden in ["axum", "client", "common", "tokio"] {
		assert!(
			!mine.lines().any(|l| l.trim().starts_with(forbidden)),
			"pool must not depend on {forbidden}"
		);
	}
}

// ── a stage never publishes a head ───────────────────────────────────
//
// Pinned, because it is the reason shared-stage mode cannot split a
// brain. Everything else about a stage is recoverable — a staged note
// replays, or at worst becomes a visible conflict copy. A head signed by
// a node that doesn't own the dataset is a second author of a
// single-writer history, signed and verifying, that no later
// reconciliation can undo.

/// **The load-bearing refusal.** A stage cannot seal a dataset it does
/// not own — not by calling the high-level path, not by signing by hand.
#[test]
fn a_stage_refuses_to_publish_a_head() {
	let (pool, dir) = pool("stage_head");

	// Before: an ordinary box, sealing an ordinary dataset.
	pool
		.snapshot("chunk", b"before the trip", &Budget::unlimited())
		.expect("a box that holds the pen publishes heads");

	// The Pi goes in the glovebox.
	pool.heads().stage(Vec::new());
	assert!(pool.heads().pen().is_stage());

	let refused = pool
		.snapshot("chunk", b"at the campsite", &Budget::unlimited())
		.expect_err("a stage never publishes heads");
	let PoolError::Refused(why) = &refused else {
		panic!("the stage's refusal is a decision, not a corruption: {refused:?}");
	};
	assert!(
		why.contains("chunk") && why.contains("shared stage"),
		"a refusal a human reads in a log with no signal has to say what \
		 happened to their writes: {why}"
	);

	// By hand, past the pool: the same answer, and no signature to misuse.
	let key = node_key(&dir);
	assert!(matches!(
		key.sign_as(&pool.heads().pen(), Head {
			format: HEAD_FORMAT,
			dataset: "chunk".into(),
			manifest: Address::of(b"whatever"),
			seq: 99,
			secs: crate::now_secs(),
			key_epoch: 0,
			applied: Applied::default(),
		}),
		Err(PoolError::Refused(_))
	));

	// And signing anyway doesn't help: nothing accepts it, so nothing
	// publishes it. The refusal is on the path, not on the politeness.
	let forged = key.sign(Head {
		format: HEAD_FORMAT,
		dataset: "chunk".into(),
		manifest: Address::of(b"whatever"),
		seq: 99,
		secs: crate::now_secs(),
		key_epoch: 0,
		applied: Applied::default(),
	});
	assert!(matches!(
		pool.heads().accept(&forged),
		Err(PoolError::Refused(_))
	));
	assert_eq!(
		pool.heads().high_water("chunk").unwrap().seq,
		1,
		"the dataset's history is exactly where the owner left it"
	);
}

/// A stage is still a holder: the owner's heads land here like anywhere
/// else. Refusing them would make a stage a box that can't hold what it
/// was pinned to hold, which is the opposite of the point.
#[test]
fn a_stage_still_accepts_the_owners_heads() {
	let (pool, _dir) = pool("stage_replicates");
	pool.heads().stage(Vec::new());

	let owner = NodeKey::mint();
	pool.heads().enroll([owner.public()]);
	let theirs = owner.sign(Head {
		format: HEAD_FORMAT,
		dataset: "chunk".into(),
		manifest: Address::of(b"home's bytes"),
		seq: 4,
		secs: crate::now_secs(),
		key_epoch: 0,
		applied: Applied::default(),
	});
	pool
		.heads()
		.accept(&theirs)
		.expect("a head the owner signed is replication, not publication");
	assert_eq!(pool.heads().high_water("chunk").unwrap().seq, 4);
}

/// A stage that still holds pens of its own keeps using them. Staging is
/// per dataset, because ownership is.
#[test]
fn a_stage_still_publishes_what_it_does_own() {
	let (pool, _dir) = pool("stage_own");
	pool.heads().stage(["chunk".to_string()]);

	pool
		.snapshot("chunk", b"mine", &Budget::unlimited())
		.expect("the stage owns this one");
	assert!(
		pool
			.snapshot("tank", b"not mine", &Budget::unlimited())
			.is_err()
	);
}

/// **A stage never claims ownership.** There is no code path from "I
/// accepted a staged write" to "I am the owner", and none from "I hold
/// the owner's head" to it either. `owns` only ever changes when a human
/// or a record says so, through [`crate::head::Heads::stage`].
#[test]
fn a_stage_never_claims_ownership() {
	let (pool, _dir) = pool("stage_ownership");
	pool.heads().stage(Vec::new());

	let owner = NodeKey::mint();
	pool.heads().enroll([owner.public()]);
	for seq in 1..=5 {
		pool
			.heads()
			.accept(&owner.sign(Head {
				format: HEAD_FORMAT,
				dataset: "chunk".into(),
				manifest: Address::of(format!("seq {seq}").as_bytes()),
				seq,
				secs: crate::now_secs(),
				key_epoch: 0,
				applied: Applied::default(),
			}))
			.unwrap();
	}
	assert_eq!(
		pool.heads().pen(),
		Pen::stage(),
		"holding five of the owner's heads is holding bytes, never a pen"
	);
	assert!(
		pool
			.snapshot("chunk", b"still not mine", &Budget::unlimited())
			.is_err()
	);
}

/// The refusal is a value, not a signature check: it says the same thing
/// with no pool, no disk and no keys behind it.
#[test]
fn the_pens_decision_is_pure() {
	let held = Pen::Held;
	let stage = Pen::staging(["chunk".to_string()]);
	for dataset in ["tank", "chunk", "auth", ""] {
		held
			.may_publish(dataset)
			.expect("a box that never elected stage mode is chapter 2");
	}
	stage.may_publish("chunk").unwrap();
	for dataset in ["tank", "auth", "", "media"] {
		assert!(
			stage.may_publish(dataset).is_err(),
			"an allow-list fails closed: '{dataset}' was never granted"
		);
	}
}

#[test]
fn an_address_is_lowercase_hex_and_round_trips() {
	let address = Address::of(b"blob");
	let hex = address.to_hex();
	assert_eq!(hex.len(), 64);
	assert!(
		hex
			.chars()
			.all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
	);
	assert_eq!(hex.parse::<Address>().unwrap(), address);
	assert!("nope".parse::<Address>().is_err());
	let json = serde_json::to_string(&address).unwrap();
	assert_eq!(json, format!("\"{hex}\""));
	assert_eq!(serde_json::from_str::<Address>(&json).unwrap(), address);
	// A head serializes to something a human can read in a folder
	assert!(
		serde_json::to_string(&SignedHead {
			head: Head {
				format: HEAD_FORMAT,
				dataset: "chunk".into(),
				manifest: address,
				seq: 1,
				secs: 0,
				key_epoch: 0,
				applied: Applied::default(),
			},
			node: [0; 32],
			sig: [0; 64],
		})
		.unwrap()
		.contains(&hex)
	);
}

/// **A head this box can't believe holds every deletion, out loud.** One
/// flipped byte in a mid-history head used to forfeit that snapshot
/// quietly: the lenient loader read it as "no head here", the mark never
/// reached its blobs, and the sweep took them — while the head file stayed
/// on disk, pointing at nothing (POOL-5). An owner head that is there and
/// isn't believed is corruption or a stranger's hand, and either way an
/// incomplete mark set never authorizes a sweep.
#[test]
fn a_flipped_byte_in_a_mid_history_head_freezes_the_sweep() {
	let (pool, _dir) = pool("unbelievable_head");
	let heads: Vec<SignedHead> = (0..3u64)
		.map(|i| {
			pool
				.snapshot("chunk", &dbish(1_000, 101 + 2 * i), &Budget::unlimited())
				.unwrap()
				.0
		})
		.collect();
	for address in pool.store().addresses().unwrap() {
		age_out(&pool, &address, 2 * SECS_IN_DAY);
	}
	let path = pool.root().join("heads/chunk/00000000000000000002.json");
	let good = fs::read(&path).unwrap();
	let mut flipped = good.clone();
	let at = String::from_utf8_lossy(&good).find("\"sig\":\"").unwrap() + 12;
	flipped[at] = if flipped[at] == b'0' { b'1' } else { b'0' };

	for (what, torn) in [
		("a flipped signature byte", flipped.as_slice()),
		("a truncated file", &good[..good.len() / 2]),
	] {
		fs::write(&path, torn).unwrap();
		let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
		assert_eq!(
			(result.swept, result.heads_dropped),
			(0, 0),
			"{what}: nothing is deleted"
		);
		assert_eq!(result.unbelievable, 1, "{what}: counted, out loud");
		assert!(
			matches!(
				&result.skipped,
				Some(GcSkipped::UnbelievableHead { dataset, seq: 2, .. }) if dataset == "chunk"
			),
			"{what}: the pass names the file: {:?}",
			result.skipped
		);
		assert!(result.marked > 0, "{what}: the marking still ran");
		for address in pool.blobs_of(&heads[1]).unwrap() {
			assert!(
				pool.store().has(&address),
				"{what}: {address} is the unbelievable head's, and stays"
			);
		}
	}

	// Put right, the same pass runs: retention keeps the newest of the day
	// and the sweep takes what only the retired heads reached.
	fs::write(&path, &good).unwrap();
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.skipped, None);
	assert_eq!(result.unbelievable, 0);
	assert!(result.swept > 0);
	assert_eq!(pool.restore("chunk").unwrap(), dbish(1_000, 105));
}

/// **What a node published while enrolled stands.** A doc that drops a
/// node takes its say from that moment — its fresh heads bounce — and
/// nothing else: the heads it signed while enrolled are history this box
/// accepted, and history is read, restored and kept by the sweep
/// (POOL-5). Across a restart too, where the enrolled set comes back from
/// a doc that never names the node again.
#[test]
fn an_unenrolled_nodes_history_still_stands() {
	let dir = tmp("unenrolled_history");
	let (family, node_path) = (dir.join("keys/family.k"), dir.join("keys/node.k"));
	let open = || Pool::open_at(dir.join("pool"), &family, &node_path).unwrap();
	let pool = open();
	let owner = NodeKey::mint();
	pool.enroll([owner.public()]);

	// The owner's bytes, sealed here like any dataset's; the head is the
	// owner's word over them, accepted while the doc named it.
	let theirs = dbish(1_000, 131);
	let (scratch, _) = pool
		.snapshot("scratch", &theirs, &Budget::unlimited())
		.unwrap();
	fs::remove_dir_all(pool.root().join("heads/scratch")).unwrap();
	let head = owner.sign(Head {
		format: HEAD_FORMAT,
		dataset: "tank".into(),
		manifest: scratch.head.manifest,
		seq: 1,
		secs: crate::now_secs(),
		key_epoch: 0,
		applied: Applied::default(),
	});
	pool.heads().accept(&head).unwrap();
	// Our own dataset keeps the freshness gate open
	pool
		.snapshot("chunk", &dbish(500, 137), &Budget::unlimited())
		.unwrap();
	for address in pool.store().addresses().unwrap() {
		age_out(&pool, &address, 2 * SECS_IN_DAY);
	}

	// The next doc drops the owner: its fresh heads bounce…
	pool.enroll([]);
	let fresh = owner.sign(Head {
		seq: 2,
		..head.head.clone()
	});
	assert!(
		matches!(pool.heads().accept(&fresh), Err(PoolError::Signature(_))),
		"a node the doc no longer names has no say from now on"
	);
	// …and everything it published while enrolled stands.
	let check = |pool: &Pool| {
		assert_eq!(
			pool.latest_head("tank").unwrap().as_ref(),
			Some(&head),
			"its history is still read"
		);
		let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
		assert_eq!(result.skipped, None, "history is not a freeze either");
		assert_eq!((result.swept, result.unbelievable), (0, 0));
		for address in pool.blobs_of(&head).unwrap() {
			assert!(pool.store().has(&address), "{address} stays");
		}
		assert_eq!(
			pool.restore_head_by(&head, &owner.public()).unwrap(),
			theirs
		);
	};
	check(&pool);

	// A restart applies the doc in force — which never names the owner
	drop(pool);
	let pool = open();
	pool.enroll([]);
	check(&pool);
	assert!(matches!(
		pool.heads().accept(&fresh),
		Err(PoolError::Signature(_))
	));
}

/// **The sweep looks twice.** Between the sweep's look at a blob's clock
/// and its delete, a `put` in the other process can touch that clock — a
/// snapshot re-referencing content the pool already held — and the head
/// it then signs points at bytes the sweep took (POOL-8). The second look
/// happens under the lock the touch takes, so a blob re-referenced in the
/// gap is young when it matters.
#[test]
fn a_touch_between_the_sweeps_look_and_its_delete_keeps_the_blob() {
	let dir = tmp("sweep_toctou");
	let (family, node_path) = (dir.join("keys/family.k"), dir.join("keys/node.k"));
	let open = || Pool::open_at(dir.join("pool"), &family, &node_path).unwrap();
	let pool = open();
	// A fresh head, so the freshness gate lets the sweep run at all
	pool
		.snapshot("chunk", &dbish(1_000, 67), &Budget::unlimited())
		.unwrap();
	let album = pool.put_sealed(b"the family album").unwrap();
	age_out(&pool, &album, 10 * SECS_IN_DAY);

	// The other process: a seal that re-references the album exactly
	// between the sweep's look and its delete
	let sealer = std::sync::Arc::new(open());
	let other = sealer.clone();
	let pool = pool.with_sweep_seam(move |address| {
		if *address == album {
			assert_eq!(other.put_sealed(b"the family album").unwrap(), album);
		}
	});
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.skipped, None);
	assert_eq!(result.swept, 0);
	assert!(
		pool.store().has(&album),
		"a blob re-referenced between the look and the delete stays"
	);
	assert_eq!(sealer.get_sealed(&album).unwrap(), b"the family album");
}
