//! The release channel, exercised the way a maintainer and a node do.

use std::{
	fs,
	path::{Path, PathBuf},
};

use crate::{
	escrow::{escrow_seal_with, Kdf, Secrets, DICEWARE_WORDS},
	exit::{export, import, verify, ExportOptions, ImportOptions},
	head::{Head, NodeKey, SignedHead, HEAD_FORMAT},
	now_secs,
	release::{
		host_target, is_channel_dataset, root_public, version_cmp, BootPolicy, Boots,
		Channel, Kind, NewArtifact, PublishOptions, Release, RootKey, SignedRelease, Updater,
		Verdict, Want, BOOT_GRACE_SECS, BOOT_TRIES, RELEASE_FORMAT, STABLE,
	},
	seal::write_key,
	tests::TmpDir,
	Budget, Pool, PoolError, PoolResult, SECS_IN_DAY,
};

/// A throwaway workspace, one per test. Removes itself unless the test
/// failed — see [`TmpDir`].
fn tmp(test: &str) -> TmpDir { TmpDir::new("release", test) }

fn pool(test: &str) -> (Pool, TmpDir) {
	let dir = tmp(test);
	(open(&dir), dir)
}

fn open(dir: &Path) -> Pool {
	Pool::open_at(
		dir.join("pool"),
		&dir.join("keys/family.k"),
		&dir.join("keys/node.k"),
	)
	.unwrap()
}

/// The publisher's key pair, at the paths the CLI defaults to.
fn root(dir: &Path) -> RootKey {
	RootKey::load_or_mint(&dir.join("keys/release.k"), &dir.join("keys/release.pub"))
		.unwrap()
}

/// A deterministic stand-in for a built binary: big enough to chunk, and
/// the same bytes on every machine.
fn program(tag: u64, len: usize) -> Vec<u8> {
	let mut x = tag | 1;
	let mut out = Vec::with_capacity(len);
	while out.len() < len {
		x ^= x << 13;
		x ^= x >> 7;
		x ^= x << 17;
		out.extend_from_slice(&x.to_le_bytes());
	}
	out.truncate(len);
	out
}

/// Writes a "built" file into `<dir>/build/<name>` and hands back the path.
fn built(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
	let path = dir.join("build").join(name);
	fs::create_dir_all(path.parent().unwrap()).unwrap();
	fs::write(&path, bytes).unwrap();
	path
}

/// One node binary for this machine, published to `stable`.
fn publish_one(
	channel: &Channel,
	key: &RootKey,
	dir: &Path,
	version: &str,
	bytes: &[u8],
) -> PoolResult<crate::release::Published> {
	let path = built(dir, &format!("talebox-{version}"), bytes);
	channel.publish(key, &PublishOptions {
		version: version.into(),
		artifacts: vec![NewArtifact {
			kind: Kind::Node,
			target: host_target(),
			path,
			name: Some("talebox".into()),
		}],
		notes: format!("release {version}"),
		..Default::default()
	})
}

/// A stand-in for a built node binary that actually runs: a shell script
/// which exits `code` and nothing else. `exit 0` is a build that comes up;
/// `exit 1` is the deliberately broken one acceptance item 2 asks for.
#[cfg(unix)]
fn stand_in(code: i32) -> Vec<u8> { format!("#!/bin/sh\nexit {code}\n").into_bytes() }

/// One supervised start, doing exactly what the `talebox` bin's seam does:
/// mark the attempt, run the binary that is in place, and mark healthy only
/// if it came up. Returns whether it did.
#[cfg(unix)]
fn supervise(updater: &Updater, version: &str) -> bool {
	updater.mark_started(version).unwrap();
	let ok = std::process::Command::new(updater.current())
		.status()
		.unwrap()
		.success();
	if ok {
		updater.boot_ok(version).unwrap();
	}
	ok
}

/// Argon2id with the shipped parameters costs a wall-clock second per call.
fn cheap() -> Kdf {
	Kdf {
		m_cost_kib: 8,
		t_cost: 1,
		..Kdf::hostile()
	}
}

#[test]
fn a_channel_head_is_root_signed_and_the_keys_are_not_interchangeable() {
	let (pool, dir) = pool("root_signed");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let published =
		publish_one(&channel, &key, &dir, "0.1.0", &program(3, 40_000)).unwrap();

	assert_eq!(published.seq, 1);
	assert_eq!(published.channel, STABLE);
	assert_eq!(channel.dataset(), "release_stable");
	assert!(is_channel_dataset(channel.dataset()));

	// It verifies against the root key, and the head it rode in on is an
	// ordinary node-signed head like every other dataset's.
	let signed = channel.latest().unwrap().expect("a head");
	assert_eq!(signed.verify(&key.public()), Ok(()));
	assert_eq!(signed.root, key.public());
	assert_eq!(signed.release.format, RELEASE_FORMAT);
	assert_eq!(signed.release.pool_format, HEAD_FORMAT);
	assert_eq!(
		signed.release.gate, None,
		"an ungated release is the default: one box updates on sight of the head"
	);
	let head = pool.latest_head(channel.dataset()).unwrap().unwrap();
	assert_eq!(head.node, pool.node_public());
	assert_eq!(head.head.seq, signed.release.seq);

	// A stranger's root key is refused, and so is the family's *node* key
	// wearing the root's hat: the node signs storage, never releases.
	assert_eq!(
		signed.verify(&RootKey::mint().public()),
		Err(PoolError::Signature(
			"Release signed by a key that is not the family's release root"
		))
	);
	let node_bytes: [u8; 32] = fs::read(dir.join("keys/node.k"))
		.unwrap()
		.try_into()
		.unwrap();
	let as_root = RootKey::from_bytes(node_bytes);
	assert_ne!(as_root.public(), key.public());
	let impostor = as_root.sign(signed.release.clone());
	assert_eq!(
		impostor.verify(&key.public()),
		Err(PoolError::Signature(
			"Release signed by a key that is not the family's release root"
		))
	);
	assert!(Channel::open(&pool, as_root.public(), STABLE)
		.unwrap()
		.latest()
		.is_err());

	// …and the other way: any key can *carry* a release head — the node
	// signature is a carrier there — but the document inside still says
	// seq 1, so the channel refuses to read it: the root signs the ordering.
	let root_bytes: [u8; 32] = fs::read(dir.join("keys/release.k"))
		.unwrap()
		.try_into()
		.unwrap();
	write_key(&dir.join("keys/impostor.k"), &root_bytes).unwrap();
	let as_node = NodeKey::load_or_mint(&dir.join("keys/impostor.k")).unwrap();
	let forged = as_node.sign(Head {
		seq: head.head.seq + 1,
		..head.head.clone()
	});
	pool.heads().accept(&forged).unwrap();
	assert!(
		channel.latest().is_err(),
		"a replayed document at a forged sequence is refused on read"
	);

	// One key wearing both hats still cannot swap its own signatures: the
	// payloads carry different domain strings, so neither covers the other.
	let both = [7u8; 32];
	write_key(&dir.join("keys/both.k"), &both).unwrap();
	let (as_root, as_node) = (
		RootKey::from_bytes(both),
		NodeKey::load_or_mint(&dir.join("keys/both.k")).unwrap(),
	);
	assert_eq!(as_root.public(), as_node.public(), "the same key");
	let release_sig = as_root.sign(signed.release.clone()).sig;
	let head_sig = as_node.sign(head.head.clone()).sig;
	assert_eq!(
		SignedRelease {
			release: signed.release.clone(),
			root: as_root.public(),
			sig: head_sig,
		}
		.verify(&as_root.public()),
		Err(PoolError::Signature("Release signature does not verify"))
	);
	assert_eq!(
		SignedHead {
			head: head.head.clone(),
			node: as_node.public(),
			sig: release_sig,
		}
		.verify(&as_node.public()),
		Err(PoolError::Signature("Head signature does not verify"))
	);
	assert!(signed
		.release
		.signing_payload()
		.starts_with(b"talebox-release-v1"));
	assert!(head.head.signing_payload().starts_with(b"talebox-head-v1"));
}

#[test]
fn a_node_with_only_the_public_half_verifies_and_stages() {
	let (pool, dir) = pool("public_half");
	let bytes = program(5, 60_000);
	{
		let key = root(&dir);
		let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
		publish_one(&channel, &key, &dir, "0.1.0", &bytes).unwrap();
	}

	// The publisher goes home with the secret. What is left on the node is
	// 32 public bytes, and that is enough for the whole update path.
	fs::remove_file(dir.join("keys/release.k")).unwrap();
	let public = root_public(&dir.join("keys/release.pub")).unwrap();
	let channel = Channel::open(&pool, public, STABLE).unwrap();

	let check = channel.check("0.0.9", None);
	assert_eq!(check.verdict, Verdict::Update {
		version: "0.1.0".into(),
		rollback: false
	});
	assert!(check.actionable());
	assert!(check.to_string().contains("release stage"), "{check}");

	let updater = Updater::at(dir.join("bin"), "talebox");
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	assert_eq!(staged.version, "0.1.0");
	assert_eq!(fs::read(&staged.path).unwrap(), bytes);
	assert_eq!(channel.check("0.1.0", None).verdict, Verdict::UpToDate);

	// A node that mints its own root key is not the family's publisher, and
	// its pool says so instead of running whatever it finds.
	let stranger = RootKey::load_or_mint(
		&dir.join("stranger/release.k"),
		&dir.join("stranger/release.pub"),
	)
	.unwrap();
	assert!(matches!(
		Channel::open(&pool, stranger.public(), STABLE)
			.unwrap()
			.latest(),
		Err(PoolError::Signature(_))
	));

	// And a node with no public half at all is told what to go and get
	let err = root_public(&dir.join("keys/nope.pub")).unwrap_err();
	assert!(err.to_string().contains("escrow open"), "{err}");
}

#[test]
fn a_flipped_artifact_byte_is_refused_by_its_address() {
	let (pool, dir) = pool("flipped_artifact");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &dir, "0.1.0", &program(7, 50_000)).unwrap();

	let signed = channel.latest().unwrap().unwrap();
	let artifact = signed.release.artifacts[0].clone();
	assert_eq!(channel.artifact_bytes(&artifact).unwrap().len(), 50_000);

	let path = pool.store().path_of(&artifact.address);
	let mut sealed = fs::read(&path).unwrap();
	sealed[64] ^= 0x01;
	fs::write(&path, &sealed).unwrap();

	// The address is blake3 of the ciphertext, so the store catches this on
	// the way out — with no key, no signature and nothing else consulted.
	assert_eq!(
		channel.artifact_bytes(&artifact),
		Err(PoolError::Corrupt(artifact.address.to_string()))
	);
	// The document still verifies perfectly; the blob it names does not.
	assert_eq!(signed.verify(&key.public()), Ok(()));

	let updater = Updater::at(dir.join("bin"), "talebox");
	assert_eq!(
		channel.stage(&updater, &Want::default()),
		Err(PoolError::Corrupt(artifact.address.to_string()))
	);
	assert!(!updater.next().exists(), "nothing staged out of a bad blob");
}

#[test]
fn a_release_from_the_future_is_refused_not_panicked() {
	let (pool, dir) = pool("future_release");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &dir, "0.1.0", &program(11, 20_000)).unwrap();
	let signed = channel.latest().unwrap().unwrap();

	// A publisher on a newer format points the channel forward
	let ahead = key.sign(Release {
		format: RELEASE_FORMAT + 1,
		seq: 2,
		version: "0.2.0".into(),
		..signed.release.clone()
	});
	pool
		.snapshot(
			channel.dataset(),
			&ahead.to_json().unwrap(),
			&Budget::unlimited(),
		)
		.unwrap();

	let err = channel.latest().unwrap_err();
	assert_eq!(err, PoolError::FromTheFuture {
		what: "release",
		found: RELEASE_FORMAT + 1,
		understood: RELEASE_FORMAT,
	});
	assert!(err.to_string().contains("upgrade first"), "{err}");

	// The node keeps running what it has and says why. This is the line
	// that must not be a panic: a box that bricks itself on an update it
	// cannot read is worse than a box that stays on 0.1.0.
	let check = channel.check("0.1.0", None);
	assert!(
		matches!(&check.verdict, Verdict::Refused(why) if why.contains("upgrade first")),
		"{check}"
	);
	assert!(!check.actionable());
	assert!(check.head.is_none());
	assert!(matches!(
		channel.stage(&Updater::at(dir.join("bin"), "talebox"), &Want::default()),
		Err(PoolError::FromTheFuture { .. })
	));

	// …even when the document is so far ahead it no longer parses at all
	assert_eq!(
		SignedRelease::from_json(br#"{"release":{"format":9,"who":"knows"}}"#),
		Err(PoolError::FromTheFuture {
			what: "release",
			found: 9,
			understood: RELEASE_FORMAT,
		})
	);

	// The gate is signed by the root and read by the node — the wave is the
	// publisher's decision, so a node cannot talk itself into going first.
	let gate = crate::release::Gate {
		beacon: "0.2.0".into(),
		readers: 2,
		grace_secs: 6 * 60 * 60,
		owner_last: true,
	};
	let gated = key.sign(Release {
		seq: 3,
		gate: Some(gate.clone()),
		..signed.release.clone()
	});
	assert_eq!(gated.verify(&key.public()), Ok(()));

	// …and the gate's own fields are covered by that signature: flipping
	// `owner_last` on the wire must not verify.
	let mut tampered = gated.clone();
	tampered.release.gate = Some(crate::release::Gate {
		owner_last: false,
		..gate.clone()
	});
	assert!(matches!(
		tampered.verify(&key.public()),
		Err(PoolError::Signature(_))
	));
}

#[test]
fn the_wave_moves_the_reader_first_and_the_owner_last() {
	let gate = crate::release::Gate {
		beacon: "0.2.0".into(),
		readers: 2,
		grace_secs: 6 * 60 * 60,
		owner_last: true,
	};

	// A node that owns nothing is the reader: it goes on sight of the head,
	// with nobody to wait for and nothing to take down but itself.
	assert!(gate.satisfied(0, 0, false));

	// An owner waits for the readers it was told to wait for.
	assert!(!gate.satisfied(0, 0, true));
	assert!(!gate.satisfied(1, 0, true));
	assert!(gate.satisfied(2, 0, true));

	// A dead peer must not pin the fleet: past the grace window the owner
	// proceeds unwitnessed, because one box under a bed keeping a security
	// fix off every other box is the worse failure.
	assert!(gate.satisfied(0, 6 * 60 * 60, true));
	assert!(!gate.satisfied(0, 6 * 60 * 60 - 1, true));

	// A publisher who types the grace out to zero gets no escape hatch,
	// which is exactly what typing it out should mean.
	let forever = crate::release::Gate {
		grace_secs: 0,
		..gate.clone()
	};
	assert!(!forever.satisfied(1, u64::MAX, true));

	// `owner_last: false` is a fleet that updates all at once — available,
	// and refused nowhere, because it is the publisher's call to make.
	let together = crate::release::Gate {
		owner_last: false,
		..gate
	};
	assert!(together.satisfied(0, 0, true));
}

#[test]
fn a_rewind_is_refused_and_a_rollback_is_not() {
	let (pool, dir) = pool("rewind");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let (old, new) = (program(13, 30_000), program(17, 31_000));
	publish_one(&channel, &key, &dir, "0.1.0", &old).unwrap();
	let second = publish_one(&channel, &key, &dir, "0.2.0", &new).unwrap();
	assert_eq!(second.seq, 2);
	assert_eq!(second.replaced.as_deref(), Some("0.1.0"));

	// An accidental rewind: the old head, replayed. The high-water refuses
	// it exactly as it refuses a stale snapshot.
	let heads = pool.heads().all(channel.dataset()).unwrap();
	assert_eq!(
		pool.heads().accept(&heads[0]),
		Err(PoolError::StaleSeq { have: 2, got: 1 })
	);
	// …and a fat-fingered --version is caught before it is signed
	let err = publish_one(&channel, &key, &dir, "0.1.0", &old).unwrap_err();
	assert!(err.to_string().contains("a rollback"), "{err}");
	assert_eq!(channel.latest().unwrap().unwrap().release.version, "0.2.0");

	// A deliberate rollback moves the sequence *forward* to a head naming
	// the build before it. That is what "point the head back" means.
	let rolled = channel.roll_the_head_back(&key).unwrap();
	assert_eq!(rolled.version, "0.1.0");
	assert_eq!(rolled.seq, 3);
	assert!(rolled.rollback);
	assert_eq!(rolled.replaced.as_deref(), Some("0.2.0"));
	assert_eq!(pool.high_water(channel.dataset()).unwrap().seq, 3);

	let now = channel.latest().unwrap().unwrap().release;
	assert_eq!(now.version, "0.1.0");
	assert!(now.rollback);
	assert_eq!(now.artifacts[0].bytes, old.len() as u64);
	assert_eq!(channel.check("0.2.0", None).verdict, Verdict::Update {
		version: "0.1.0".into(),
		rollback: true
	});
	// The node that takes it gets the older binary back, byte for byte
	let updater = Updater::at(dir.join("bin"), "talebox");
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	assert_eq!(fs::read(&staged.path).unwrap(), old);

	// A genuine release replayed at a sequence its publisher never signed
	// for is refused: the root signs the ordering, the node only carries it.
	let lying = key.sign(Release {
		seq: 99,
		..now.clone()
	});
	pool
		.snapshot(
			channel.dataset(),
			&lying.to_json().unwrap(),
			&Budget::unlimited(),
		)
		.unwrap();
	let err = channel.latest().unwrap_err();
	assert!(err.to_string().contains("rode in on head seq 4"), "{err}");

	assert_eq!(version_cmp("0.2.0", "0.10.0"), std::cmp::Ordering::Less);
	assert_eq!(version_cmp("1.2.10", "1.2.9"), std::cmp::Ordering::Greater);
	assert_eq!(version_cmp("0.4.2", "0.4.2"), std::cmp::Ordering::Equal);
}

#[test]
fn staging_writes_beside_the_current_binary_and_keeps_the_previous() {
	let (pool, dir) = pool("stage_promote");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let (first, second) = (program(19, 24_000), program(23, 26_000));
	publish_one(&channel, &key, &dir, "0.1.0", &first).unwrap();

	// A node already running something: the binary is at <dir>/talebox
	let updater = Updater::at(dir.join("bin"), "talebox");
	fs::create_dir_all(updater.dir()).unwrap();
	fs::write(updater.current(), &first).unwrap();
	updater.mark_healthy("0.1.0").unwrap();

	publish_one(&channel, &key, &dir, "0.2.0", &second).unwrap();
	let staged = channel.stage(&updater, &Want::default()).unwrap();

	// Beside the current one, not over it
	assert_eq!(staged.path, updater.next());
	assert_eq!(staged.path.parent(), updater.current().parent());
	assert_eq!(fs::read(updater.next()).unwrap(), second);
	assert_eq!(fs::read(updater.current()).unwrap(), first, "untouched");
	assert!(!updater.previous().exists());
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		let mode = fs::metadata(updater.next()).unwrap().permissions().mode();
		assert_eq!(mode & 0o777, 0o755, "staged executable");
		assert_eq!(staged.mode, 0o755);
	}

	let promotion = updater.promote(&staged.version).unwrap();
	assert_eq!(promotion.from.as_deref(), Some("0.1.0"));
	assert_eq!(promotion.to, "0.2.0");
	assert_eq!(fs::read(updater.current()).unwrap(), second);
	assert_eq!(fs::read(updater.previous()).unwrap(), first, "kept");
	assert!(!updater.next().exists());
	assert_eq!(updater.boots().previous.as_deref(), Some("0.1.0"));

	// A torn stage leaves nothing that looks complete. The artifact goes
	// bad mid-flight; what must not happen is a half-written `next`.
	let address = channel.latest().unwrap().unwrap().release.artifacts[0].address;
	let path = pool.store().path_of(&address);
	let mut sealed = fs::read(&path).unwrap();
	*sealed.last_mut().unwrap() ^= 1;
	fs::write(&path, &sealed).unwrap();
	fs::write(updater.dir().join("talebox.next.part"), b"junk").unwrap();

	assert!(channel.stage(&updater, &Want::default()).is_err());
	assert!(!updater.next().exists(), "no half-staged binary");
	assert!(
		!updater.dir().join("talebox.next.part").exists(),
		"and no leftovers pretending to be one"
	);
	assert_eq!(fs::read(updater.current()).unwrap(), second, "still 0.2.0");
	assert!(matches!(
		updater.promote("0.3.0"),
		Err(PoolError::NotFound(_))
	));
}

#[test]
fn a_crash_loop_inside_the_window_rolls_back_and_the_poison_holds() {
	let (pool, dir) = pool("crash_loop");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let (good, bad) = (program(29, 21_000), program(31, 22_000));
	publish_one(&channel, &key, &dir, "0.1.0", &good).unwrap();

	let updater = Updater::at(dir.join("bin"), "talebox");
	fs::create_dir_all(updater.dir()).unwrap();
	fs::write(updater.current(), &good).unwrap();
	updater.mark_healthy("0.1.0").unwrap();

	publish_one(&channel, &key, &dir, "0.2.0", &bad).unwrap();
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	updater.promote(&staged.version).unwrap();

	// It will not come up. Two starts are a bad day; three inside the
	// window is a crash-loop.
	for _ in 0..BOOT_TRIES - 1 {
		updater.mark_started("0.2.0").unwrap();
		assert!(updater.should_roll_back().is_none());
	}
	updater.mark_started("0.2.0").unwrap();
	let looping = updater.should_roll_back().expect("a crash-loop");
	assert_eq!(looping.version, "0.2.0");
	assert_eq!(looping.attempts, BOOT_TRIES as usize);
	assert_eq!(looping.to.as_deref(), Some("0.1.0"));
	assert!(looping.can_roll_back);
	assert!(looping.to_string().contains("rolling back"), "{looping}");

	// A start that reaches healthy clears the count — a node that boots
	// slowly three times in a row has not failed at anything.
	updater.mark_healthy("0.2.0").unwrap();
	assert!(updater.should_roll_back().is_none());
	assert!(updater.boots().attempts.is_empty());
	for _ in 0..BOOT_TRIES {
		updater.mark_started("0.2.0").unwrap();
	}
	assert!(updater.should_roll_back().is_some());

	// Roll back: the kept binary comes back and the bad version is poisoned
	let record = updater.roll_back().unwrap();
	assert_eq!(record.from, "0.2.0");
	assert_eq!(record.to.as_deref(), Some("0.1.0"));
	assert_eq!(record.attempts, BOOT_TRIES as usize);
	assert_eq!(record.grace_secs, BOOT_GRACE_SECS);
	assert!(record.to_string().contains("rolled back from 0.2.0"));
	assert_eq!(fs::read(updater.current()).unwrap(), good);
	assert!(updater.should_roll_back().is_none(), "the count is clean");

	let boots = updater.boots();
	assert_eq!(boots.poisoned, vec!["0.2.0"]);
	assert_eq!(boots.version, "0.1.0");
	assert_eq!(boots.last_rollback.as_ref().unwrap().from, "0.2.0");

	// The same head must not walk it straight back into the loop
	assert_eq!(
		channel.check("0.1.0", Some(&boots)).verdict,
		Verdict::Poisoned("0.2.0".into())
	);
	let err = channel.stage(&updater, &Want::default()).unwrap_err();
	assert!(err.to_string().contains("poisoned"), "{err}");
	assert!(!updater.next().exists());
	// …but a human who fixed the machine rather than the build can insist
	assert!(channel
		.stage(&updater, &Want {
			force: true,
			..Default::default()
		})
		.is_ok());

	// The window is a window: three failures a week apart are three bad
	// days, not a loop.
	let updater =
		Updater::at(dir.join("old"), "talebox").with_policy(BootPolicy::default());
	fs::create_dir_all(updater.dir()).unwrap();
	fs::write(updater.previous(), &good).unwrap();
	let now = crate::now_secs();
	Boots {
		version: "0.3.0".into(),
		attempts: vec![now - 3 * SECS_IN_DAY, now - 2 * SECS_IN_DAY, now - 60_000],
		..Boots::fresh()
	}
	.write(&updater.boots_path())
	.unwrap();
	assert!(updater.should_roll_back().is_none());
	// …and starting again prunes them rather than hoarding them forever
	let boots = updater.mark_started("0.3.0").unwrap();
	assert_eq!(boots.attempts.len(), 1);
	assert_eq!(boots.recent(BOOT_GRACE_SECS, now), 1);

	// Boot state that cannot be read is reset, never fatal: the file that
	// exists to stop a node wedging must not be the thing that wedges it.
	fs::write(updater.boots_path(), b"{not json").unwrap();
	assert_eq!(updater.boots(), Boots::fresh());
}

/// Acceptance item 2, end to end and for real: *"the stable head moves →
/// the node updates itself […] a deliberately broken build rolls back
/// without a human."* The binaries here are executed, not compared.
#[test]
#[cfg(unix)]
fn a_crash_looping_stand_in_rolls_itself_back_without_a_human() {
	let (pool, dir) = pool("crash_real");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &dir, "0.1.0", &stand_in(0)).unwrap();

	// The node as it was installed: staged from the head, promoted, running
	let updater = Updater::at(dir.join("bin"), "talebox");
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	updater.promote(&staged.version).unwrap();
	assert!(supervise(&updater, "0.1.0"), "0.1.0 comes up");
	assert_eq!(updater.boots().previous, None, "nothing to keep on a first");

	// The stable head moves to a build that will not run
	publish_one(&channel, &key, &dir, "0.2.0", &stand_in(1)).unwrap();
	let check = channel.check("0.1.0", Some(&updater.boots()));
	assert_eq!(check.verdict, Verdict::Update {
		version: "0.2.0".into(),
		rollback: false
	});
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	updater.promote(&staged.version).unwrap();
	assert_eq!(updater.boots().previous.as_deref(), Some("0.1.0"));

	// The supervisor loop, doing nothing clever: start, die, start, die…
	let mut rolled = None;
	for _ in 0..BOOT_TRIES + 2 {
		if let Some(looping) = updater.should_roll_back() {
			assert!(looping.can_roll_back, "{looping}");
			rolled = Some(updater.roll_back().unwrap());
			break;
		}
		assert!(!supervise(&updater, "0.2.0"), "0.2.0 never comes up");
	}
	let record = rolled.expect("the supervisor rolled it back, with no human");
	assert_eq!(record.from, "0.2.0");
	assert_eq!(record.to.as_deref(), Some("0.1.0"));
	assert_eq!(record.attempts, BOOT_TRIES as usize);

	// What is on disk is the build that runs, and it does
	assert_eq!(fs::read(updater.current()).unwrap(), stand_in(0));
	assert!(supervise(&updater, "0.1.0"), "the kept build is back");
	assert_eq!(record.vreji(), [
		2_000,
		1_000,
		BOOT_TRIES as u64,
		BOOT_GRACE_SECS,
		record.secs
	]);

	// The head still points at the bad build; the node will not take it
	// again on its own, which is what stops the loop from restarting.
	assert_eq!(
		channel.check("0.1.0", Some(&updater.boots())).verdict,
		Verdict::Poisoned("0.2.0".into())
	);

	// The fleet-wide remedy, from the publisher's side: point the head back.
	// Now every node agrees with the one that rolled itself.
	let rolled = channel.roll_the_head_back(&key).unwrap();
	assert_eq!(rolled.version, "0.1.0");
	assert_eq!(
		channel.check("0.1.0", Some(&updater.boots())).verdict,
		Verdict::UpToDate
	);
}

#[test]
fn a_healthy_update_stays_and_the_window_retires_the_kept_binary() {
	let (pool, dir) = pool("healthy");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let (first, second) = (program(43, 20_000), program(47, 21_000));
	publish_one(&channel, &key, &dir, "0.1.0", &first).unwrap();

	let updater = Updater::at(dir.join("bin"), "talebox");
	channel.stage(&updater, &Want::default()).unwrap();
	updater.promote("0.1.0").unwrap();
	updater.boot_ok("0.1.0").unwrap();

	// `check` moves for a newer head and for nothing else
	assert_eq!(channel.check("0.1.0", None).verdict, Verdict::UpToDate);
	let ahead = channel.check("0.9.0", None);
	assert_eq!(ahead.verdict, Verdict::Ahead("0.1.0".into()));
	assert!(!ahead.actionable(), "{ahead}");

	// A channel opened against a stranger's root stages nothing, and says
	// which of the two checks failed
	let theirs = Channel::open(&pool, RootKey::mint().public(), STABLE).unwrap();
	assert_eq!(
		theirs.stage(&updater, &Want::default()),
		Err(PoolError::Signature(
			"Release signed by a key that is not the family's release root"
		))
	);
	assert!(!updater.next().exists());

	publish_one(&channel, &key, &dir, "0.2.0", &second).unwrap();
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	updater.promote(&staged.version).unwrap();

	// It comes up, every time. Boots that reach healthy are not attempts.
	for _ in 0..BOOT_TRIES + 1 {
		updater.mark_started("0.2.0").unwrap();
		updater.boot_ok("0.2.0").unwrap();
		assert!(updater.should_roll_back().is_none());
	}
	assert!(updater.previous().is_file(), "still the rollback target");
	assert_eq!(updater.retire_previous().unwrap(), None, "not yet");

	// The window passes with the node still healthy: the kept build stops
	// being the answer to anything and the disk gets it back.
	let mut boots = updater.boots();
	boots.healthy_secs = Some(now_secs() - BOOT_GRACE_SECS - 1);
	boots.write(&updater.boots_path()).unwrap();
	assert_eq!(updater.retire_previous().unwrap().as_deref(), Some("0.1.0"));
	assert!(!updater.previous().exists());
	assert_eq!(updater.boots().previous, None);
	assert_eq!(
		updater.retire_previous().unwrap(),
		None,
		"and stays retired"
	);
	assert_eq!(fs::read(updater.current()).unwrap(), second);

	// A crash-loop after that has nothing to go back to, and says so rather
	// than pretending it does.
	for _ in 0..BOOT_TRIES {
		updater.mark_started("0.2.0").unwrap();
	}
	let looping = updater.should_roll_back().expect("still a crash-loop");
	assert!(!looping.can_roll_back);
	assert!(
		looping.to_string().contains("nothing was kept"),
		"{looping}"
	);
	assert!(matches!(updater.roll_back(), Err(PoolError::NotFound(_))));
}

#[test]
fn the_release_keys_ride_the_escrow_object() {
	let dir = tmp("escrow_release");
	let key = root(&dir);
	let keys = dir.join("keys");
	fs::write(keys.join("apk-release.jks"), b"a java keystore, pretend").unwrap();
	write_key(&keys.join("family.k"), &[2u8; 32]).unwrap();
	write_key(&keys.join("node.k"), &[3u8; 32]).unwrap();

	let mut secrets = Secrets::new();
	for name in [
		"family.k",
		"node.k",
		"release.k",
		"release.pub",
		"apk-release.jks",
	] {
		secrets.insert_file(&keys.join(name)).unwrap();
	}
	let (escrow, passphrase) =
		escrow_seal_with(&secrets, &cheap(), DICEWARE_WORDS).unwrap();
	assert_eq!(escrow.names, vec![
		"apk-release.jks",
		"family.k",
		"node.k",
		"release.k",
		"release.pub"
	]);

	// The worst day: blank hardware, the disc and the card. The release
	// lane has to come back with everything else, or the family can run
	// what they have and never ship themselves another build.
	let opened = escrow.open(passphrase.as_str()).unwrap();
	let out = dir.join("recovered");
	opened.write_into(&out).unwrap();
	assert_eq!(
		fs::read(out.join("apk-release.jks")).unwrap(),
		b"a java keystore, pretend"
	);
	let back =
		RootKey::load_or_mint(&out.join("release.k"), &out.join("release.pub")).unwrap();
	assert_eq!(back.public(), key.public(), "the same publisher");
	assert_eq!(root_public(&out.join("release.pub")).unwrap(), key.public());
}

#[test]
fn a_channel_head_survives_gc_and_lands_in_a_sealed_export() {
	let (pool, dir) = pool("gc_export");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	pool
		.snapshot("chunk", b"a graph", &Budget::unlimited())
		.unwrap();

	let (node, apk) = (program(37, 45_000), program(41, 33_000));
	channel
		.publish(&key, &PublishOptions {
			version: "0.1.0".into(),
			artifacts: vec![
				NewArtifact {
					kind: Kind::Node,
					target: host_target(),
					path: built(&dir, "talebox", &node),
					name: None,
				},
				NewArtifact {
					kind: Kind::Apk,
					target: "android".into(),
					path: built(&dir, "talebox.apk", &apk),
					name: None,
				},
			],
			notes: "the first one".into(),
			..Default::default()
		})
		.unwrap();

	let release = channel.latest().unwrap().unwrap().release;
	assert_eq!(release.artifacts.len(), 2);
	let addresses: Vec<_> = release.artifacts.iter().map(|a| a.address).collect();

	// The head hangs off a node-signed head like escrow object #0, so the
	// mark reaches it — and reaches the artifact blobs it names, which are
	// whole blobs rather than chunks of the document.
	let head = pool.latest_head(channel.dataset()).unwrap().unwrap();
	let marked = pool.blobs_of(&head).unwrap();
	for address in &addresses {
		assert!(marked.contains(address), "{address} is a release artifact");
	}
	assert_eq!(pool.release_artifacts(&head).unwrap(), addresses);
	assert_eq!(
		pool
			.release_artifacts(&pool.latest_head("chunk").unwrap().unwrap())
			.unwrap(),
		vec![],
		"every other dataset answers instantly"
	);

	let result = pool.gc(&crate::Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.skipped, None);
	assert_eq!(result.swept, 0);
	for address in &addresses {
		assert!(pool.store().has(address), "{address} survived the sweep");
	}
	assert!(channel.latest().unwrap().is_some());

	// And it rides an export like any other dataset — which is how a family
	// sneakernets a release to a node that has never been online.
	let kit = dir.join("family.tale");
	let exported = export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();
	assert!(exported
		.datasets
		.iter()
		.any(|d| d.dataset == "release_stable"));
	let report = verify(&kit).unwrap();
	assert!(report.ok, "{report}");

	let blank = tmp("gc_export_blank");
	fs::create_dir_all(blank.join("keys")).unwrap();
	for name in ["family.k", "node.k", "release.pub"] {
		fs::copy(dir.join("keys").join(name), blank.join("keys").join(name)).unwrap();
	}
	let fresh = open(&blank);
	import(&fresh, &ImportOptions {
		kit,
		release_pub: Some(blank.join("keys/release.pub")),
		..Default::default()
	})
	.unwrap();
	let there = Channel::open(
		&fresh,
		root_public(&blank.join("keys/release.pub")).unwrap(),
		STABLE,
	)
	.unwrap();
	assert_eq!(there.latest().unwrap().unwrap().release, release);
	let staged = there
		.stage(&Updater::at(blank.join("bin"), "talebox"), &Want::default())
		.unwrap();
	assert_eq!(fs::read(&staged.path).unwrap(), node);
	assert_eq!(
		there
			.artifact_bytes(release.pick(Kind::Apk, "android").unwrap())
			.unwrap(),
		apk,
		"a phone installs the family's own APK from the node"
	);
}

#[test]
fn an_artifact_spec_is_kind_target_path() {
	let parsed = NewArtifact::parse("apk:android:/build/talebox.apk").unwrap();
	assert_eq!(parsed.kind, Kind::Apk);
	assert_eq!(parsed.target, "android");
	assert_eq!(parsed.path, PathBuf::from("/build/talebox.apk"));
	assert_eq!(parsed.kind.mode(), 0o644, "an apk is installed, not run");
	assert_eq!(Kind::Node.mode(), 0o755);
	assert_eq!(
		NewArtifact::parse("node:x86_64-unknown-linux-gnu:target/release/talebox")
			.unwrap()
			.kind,
		Kind::Node
	);

	for bad in ["talebox", "node:talebox", "ios:iphone:/a", "node::/a"] {
		assert!(
			NewArtifact::parse(bad).is_err(),
			"'{bad}' should not parse as an artifact"
		);
	}
	assert!(crate::release::check_channel("stable").is_ok());
	assert!(crate::release::check_channel("canary").is_ok());
	for bad in ["", "Stable", "release/stable", "a".repeat(25).as_str()] {
		assert!(
			crate::release::check_channel(bad).is_err(),
			"'{bad}' should not be a channel"
		);
	}
	assert!(host_target().contains('-'), "{}", host_target());
}

/// The cross-box flow that broke in production: the publisher's kit lands
/// on a box with different family and node keys, holding nothing of the
/// publisher's but release.pub.
#[test]
fn a_release_lands_on_a_box_that_isnt_the_publisher() {
	let (pool, dir) = pool("cross_box");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let bytes = program(71, 300_000);
	publish_one(&channel, &key, &dir, "0.1.0", &bytes).unwrap();

	let kit = dir.join("release.tale");
	export(&pool, &ExportOptions {
		out: kit.clone(),
		datasets: vec!["release_stable".into()],
		..Default::default()
	})
	.unwrap();

	// A fresh box, its own keys minted at open — only release.pub is copied.
	let other_dir = tmp("cross_box_other");
	fs::create_dir_all(other_dir.join("keys")).unwrap();
	fs::copy(
		dir.join("keys/release.pub"),
		other_dir.join("keys/release.pub"),
	)
	.unwrap();
	let other = open(&other_dir);
	let report = import(&other, &ImportOptions {
		kit,
		release_pub: Some(other_dir.join("keys/release.pub")),
		..Default::default()
	})
	.unwrap();
	assert_eq!(report.heads_accepted.len(), 1, "{report:?}");
	assert!(
		report.heads_refused.is_empty(),
		"{:?}",
		report.heads_refused
	);

	let there = Channel::open(
		&other,
		root_public(&other_dir.join("keys/release.pub")).unwrap(),
		STABLE,
	)
	.unwrap();
	let release = there.latest().unwrap().unwrap().release;
	assert_eq!(release.version, "0.1.0");
	assert_eq!(
		there.artifact_bytes(&release.artifacts[0]).unwrap(),
		bytes,
		"the artifact unseals on a box with different family keys"
	);
}

/// The same kit on a box with no release.pub at all: the head is refused
/// with directions, and the blobs still land — the copy is never the
/// problem, the trust is.
#[test]
fn a_release_import_with_no_release_pub_refuses_with_directions() {
	let (pool, dir) = pool("cross_box_bare");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &dir, "0.1.0", &program(73, 100_000)).unwrap();

	let kit = dir.join("release.tale");
	export(&pool, &ExportOptions {
		out: kit.clone(),
		datasets: vec!["release_stable".into()],
		..Default::default()
	})
	.unwrap();

	let other_dir = tmp("cross_box_bare_other");
	let other = open(&other_dir);
	let report = import(&other, &ImportOptions {
		kit,
		release_pub: Some(other_dir.join("keys/release.pub")),
		..Default::default()
	})
	.unwrap();
	assert!(report.heads_accepted.is_empty());
	assert_eq!(report.heads_refused.len(), 1, "{report:?}");
	assert!(
		report.heads_refused[0].reason.contains("release.pub"),
		"the refusal says where to get the key: {}",
		report.heads_refused[0].reason
	);
	assert!(report.blobs_added > 0, "the blobs still landed");
}

/// A box that trusts a *different* release root refuses the stranger's
/// channel head outright.
#[test]
fn a_strangers_release_is_refused_at_import() {
	let (pool, dir) = pool("cross_box_stranger");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &dir, "0.1.0", &program(79, 100_000)).unwrap();

	let kit = dir.join("release.tale");
	export(&pool, &ExportOptions {
		out: kit.clone(),
		datasets: vec!["release_stable".into()],
		..Default::default()
	})
	.unwrap();

	// The fresh box holds another family's release root, not the publisher's.
	let other_dir = tmp("cross_box_stranger_other");
	root(&other_dir);
	let other = open(&other_dir);
	let report = import(&other, &ImportOptions {
		kit,
		release_pub: Some(other_dir.join("keys/release.pub")),
		..Default::default()
	})
	.unwrap();
	assert!(report.heads_accepted.is_empty());
	assert_eq!(report.heads_refused.len(), 1, "{report:?}");
	assert!(
		report.heads_refused[0]
			.reason
			.contains("not the family's release root"),
		"{}",
		report.heads_refused[0].reason
	);
}
