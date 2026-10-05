//! The release channel, exercised the way a maintainer and a node do.

use std::{
	fs,
	path::{Path, PathBuf},
	str::FromStr,
};

use crate::{
	Budget, Policy, Pool, PoolError, PoolResult, SECS_IN_DAY,
	cli::{self, Cmd, KeyArgs, PoolArgs, ReleaseCmd, ReleaseSeedArgs, RootArgs},
	escrow::{DICEWARE_WORDS, Kdf, Secrets, escrow_seal_with},
	exit::{ExportOptions, ImportOptions, export, import, verify},
	head::{HEAD_FORMAT, Head, NodeKey, SignedHead},
	now_secs,
	release::{
		BOOT_GRACE_SECS, BOOT_TRIES, BootPolicy, Boots, CANARY, Carried, Channel, Kind,
		NewArtifact, Provenance, PublishOptions, RELEASE_FORMAT, Release, RootKey, STABLE,
		SignedRelease, Updater, Verdict, Want, host_target, is_channel_dataset, root_public,
		seed, version_cmp,
	},
	seal::{Address, write_key},
	tests::{TmpDir, age_out},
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
	channel.publish(key, &publish_options(dir, version, bytes))
}

/// The options every publish in this file uses: one node row, this machine's.
fn publish_options(dir: &Path, version: &str, bytes: &[u8]) -> PublishOptions {
	let path = built(dir, &format!("talebox-{version}"), bytes);
	PublishOptions {
		version: version.into(),
		artifacts: vec![NewArtifact {
			kind: Kind::Node,
			target: host_target(),
			path,
			name: Some("talebox".into()),
		}],
		notes: format!("release {version}"),
		..Default::default()
	}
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
	assert!(
		Channel::open(&pool, as_root.public(), STABLE)
			.unwrap()
			.latest()
			.is_err()
	);

	// …and the other way: any key can *carry* a release head — the node
	// signature is a carrier there — so a forged head lands at a free seq.
	// But the document inside still says seq 1, so `read` skips it and the
	// channel keeps serving the real release: the root signs the ordering.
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
	let served = channel.latest().unwrap().expect("still served");
	assert_eq!(
		served.release.seq, 1,
		"the forged carrier head is invisible"
	);
	assert_eq!(served.release.version, "0.1.0");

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
	assert!(
		signed
			.release
			.signing_payload()
			.starts_with(b"talebox-release-v1")
	);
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

	// A document this build can't parse can't be authenticated either, so
	// the walk skips it — with a warning — and keeps serving the release
	// below. This is the line that must not be a panic: a box that bricks
	// itself on an update it cannot read is worse than a box on 0.1.0.
	let served = channel.latest().unwrap().unwrap();
	assert_eq!(served.release.version, "0.1.0");
	assert_eq!(channel.check("0.1.0", None).verdict, Verdict::UpToDate);

	// A channel that has *only* ever spoken from the future still says why
	// there is nothing to run, instead of "never published".
	let empty = Channel::open(&pool, key.public(), CANARY).unwrap();
	let future = key.sign(Release {
		format: RELEASE_FORMAT + 1,
		channel: CANARY.into(),
		seq: 1,
		..signed.release.clone()
	});
	pool
		.snapshot(
			empty.dataset(),
			&future.to_json().unwrap(),
			&Budget::unlimited(),
		)
		.unwrap();
	let err = empty.latest().unwrap_err();
	assert_eq!(err, PoolError::FromTheFuture {
		what: "release",
		found: RELEASE_FORMAT + 1,
		understood: RELEASE_FORMAT,
	});
	assert!(err.to_string().contains("upgrade first"), "{err}");
	let check = empty.check("0.1.0", None);
	assert!(
		matches!(&check.verdict, Verdict::Refused(why) if why.contains("upgrade first")),
		"{check}"
	);
	assert!(!check.actionable());
	assert!(check.head.is_none());
	assert!(matches!(
		empty.stage(&Updater::at(dir.join("bin"), "talebox"), &Want::default()),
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

/// **The version already at the head is not a rollback, whatever the flag
/// says.** The refusal used to invite `--rollback` for it — and `--rollback`
/// *works*, which is the bug: a head at the next sequence carrying the same
/// artifacts, labelled a rollback (`release show` prints it) and read as an
/// update by every node behind the head. A lower version with the flag is
/// still the thing the flag is for, and still lands.
#[test]
fn the_version_at_the_head_is_refused_even_with_a_rollback() {
	let (pool, dir) = pool("same_version");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let build = program(23, 32_000);
	publish_one(&channel, &key, &dir, "0.8.0", &build).unwrap();

	// The same version, no flag: refused, and told what to do about it rather
	// than offered a rollback that would not be one.
	let err = publish_one(&channel, &key, &dir, "0.8.0", &build).unwrap_err();
	assert!(err.to_string().contains("version at the head"), "{err}");
	assert!(!err.to_string().contains("--rollback"), "{err}");

	// Same version with `--rollback`: refused as well, and nothing is signed —
	// not even labelled, so `release show` never prints a rollback that rolled
	// nothing back.
	let mut same = publish_options(&dir, "0.8.0", &build);
	same.rollback = true;
	let err = channel.publish(&key, &same).unwrap_err();
	assert!(err.to_string().contains("version at the head"), "{err}");
	assert!(
		channel.latest().unwrap().unwrap().release.seq == 1,
		"the head did not move"
	);

	// A *lower* version, on purpose: the one thing `--rollback` is for.
	let mut lower = publish_options(&dir, "0.7.0", &build);
	lower.rollback = true;
	let rolled = channel.publish(&key, &lower).unwrap();
	assert!(rolled.rollback);
	assert_eq!(rolled.version, "0.7.0");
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

	// An accidental rewind: the old head, replayed byte for byte. A taken
	// sequence is taken — the replay is a no-op and the channel is where
	// it was.
	let heads = pool.heads().all(channel.dataset()).unwrap();
	pool.heads().accept(&heads[0]).unwrap();
	assert_eq!(channel.latest().unwrap().unwrap().release.version, "0.2.0");
	// …a *different* head at a taken sequence is refused: first writer wins
	let squatter = NodeKey::load_or_mint(&dir.join("keys/squatter.k")).unwrap();
	let squat = squatter.sign(Head {
		seq: 1,
		..heads[1].head.clone()
	});
	assert_eq!(
		pool.heads().accept(&squat),
		Err(PoolError::StaleSeq { have: 1, got: 1 })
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
	// Channels keep no high-water *floor* to refuse a rewind — anyone can
	// carry a head, so a monotonic mark would be a stranger's to move; the
	// taken sequence is the record. What the pool answers for a channel is
	// its position: the newest believable head on disk.
	assert_eq!(pool.high_water(channel.dataset()).unwrap().seq, 3);
	assert_eq!(
		pool
			.latest_head(channel.dataset())
			.unwrap()
			.unwrap()
			.head
			.seq,
		3
	);

	let now = channel.latest().unwrap().unwrap().release;
	assert_eq!(now.version, "0.1.0");
	assert!(now.rollback);
	assert_eq!(now.artifacts[0].bytes, old.len() as u64);
	let check = channel.check("0.2.0", None);
	assert_eq!(check.verdict, Verdict::Update {
		version: "0.1.0".into(),
		rollback: true
	});
	assert!(check.to_string().contains("roll back to 0.1.0"), "{check}");
	// …while a node that never ran the bad build sees the same rollback
	// release as what it is for *it*: an update, said truthfully.
	let check = channel.check("0.0.5", None);
	assert!(check.to_string().contains("update to 0.1.0"), "{check}");
	// The node that takes it gets the older binary back, byte for byte
	let updater = Updater::at(dir.join("bin"), "talebox");
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	assert_eq!(fs::read(&staged.path).unwrap(), old);

	// A genuine release replayed at a sequence its publisher never signed
	// for is skipped on read: the root signs the ordering, the node only
	// carries it — and junk at the top must not hide the channel under it.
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
	let head = pool.latest_head(channel.dataset()).unwrap().unwrap();
	assert_eq!(head.head.seq, 4);
	let err = channel.read(&head).unwrap_err();
	assert!(err.to_string().contains("rode in on head seq 4"), "{err}");
	assert_eq!(
		channel.latest().unwrap().unwrap().release.version,
		"0.1.0",
		"the walk skips the junk and serves the rollback below"
	);

	assert_eq!(version_cmp("0.2.0", "0.10.0"), std::cmp::Ordering::Less);
	assert_eq!(version_cmp("1.2.10", "1.2.9"), std::cmp::Ordering::Greater);
	assert_eq!(version_cmp("0.4.2", "0.4.2"), std::cmp::Ordering::Equal);
}

/// **A channel's high-water is its position, never a stale file.** A box
/// that ran a build from before the channel arm keeps a `high.json` that no
/// accept ever writes, and reading it dropped the channel out of the beacon
/// or advertised a number nothing advances. [`Pool::high_water`] answers the
/// newest believable head instead — the same number the beacon and every
/// status row gets — while an owner dataset's answer is still the floor a
/// snapshot may not land below.
#[test]
fn a_channel_answers_with_its_newest_head_and_an_owner_with_its_floor() {
	let (pool, dir) = pool("channel_high_water");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let bin = program(29, 20_000);
	publish_one(&channel, &key, &dir, "0.1.0", &bin).unwrap();
	publish_one(&channel, &key, &dir, "0.2.0", &bin).unwrap();
	let dataset = channel.dataset();
	assert_eq!(
		pool.high_water(dataset).unwrap().seq,
		2,
		"a channel with no high.json answers with its newest head"
	);

	// The stale file a build from yesteryear left: nothing on disk backs it,
	// and a channel's answer does not come out of a file at all.
	let high = dir.join("pool/heads").join(dataset).join("high.json");
	fs::write(&high, br#"{"seq":1}"#).unwrap();
	assert_eq!(
		pool.high_water(dataset).unwrap().seq,
		2,
		"the heads are the answer, not the file"
	);

	// …and an owner dataset has not moved: the same file *is* its floor.
	pool
		.snapshot("chunk", b"an owner's document", &Budget::unlimited())
		.unwrap();
	pool
		.snapshot("chunk", b"and its successor", &Budget::unlimited())
		.unwrap();
	let chunk_high = dir.join("pool/heads/chunk/high.json");
	fs::write(&chunk_high, br#"{"seq":5}"#).unwrap();
	assert_eq!(
		pool.high_water("chunk").unwrap().seq,
		5,
		"an owner's high-water is the floor a snapshot may not land below"
	);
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
	assert_eq!(
		updater.read_boots().unwrap().previous.as_deref(),
		Some("0.1.0")
	);

	// A torn stage leaves nothing that looks complete. The artifact goes
	// bad mid-flight; what must not happen is a half-written `next`.
	let third = program(27, 28_000);
	publish_one(&channel, &key, &dir, "0.3.0", &third).unwrap();
	let address = channel.latest().unwrap().unwrap().release.artifacts[0].address;
	let path = pool.store().path_of(&address);
	let sealed = fs::read(&path).unwrap();
	let mut torn = sealed.clone();
	*torn.last_mut().unwrap() ^= 1;
	fs::write(&path, &torn).unwrap();
	fs::write(updater.dir().join("talebox.next.part"), b"junk").unwrap();

	assert!(channel.stage(&updater, &Want::default()).is_err());
	assert!(!updater.next().exists(), "no half-staged binary");
	assert_eq!(fs::read(updater.current()).unwrap(), second, "still 0.2.0");
	assert!(matches!(
		updater.promote("0.3.0"),
		Err(PoolError::NotFound(_))
	));

	// The blob comes back (a heal, a re-import) and the stage lands —
	// eating the junk part on the way, because a `.part` is never trusted.
	fs::write(&path, &sealed).unwrap();
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	assert_eq!(fs::read(&staged.path).unwrap(), third);
	assert!(
		!updater.dir().join("talebox.next.part").exists(),
		"no leftovers pretending to be a binary"
	);

	// A *failed* stage must not cost the binary a previous one verified:
	// 0.4.0's artifact goes bad, and 0.3.0 stays staged and promotable.
	publish_one(&channel, &key, &dir, "0.4.0", &program(33, 29_000)).unwrap();
	let address = channel.latest().unwrap().unwrap().release.artifacts[0].address;
	let path = pool.store().path_of(&address);
	let mut torn = fs::read(&path).unwrap();
	*torn.last_mut().unwrap() ^= 1;
	fs::write(&path, &torn).unwrap();
	assert!(channel.stage(&updater, &Want::default()).is_err());
	assert_eq!(fs::read(updater.next()).unwrap(), third, "0.3.0 kept");
	updater.promote("0.3.0").unwrap();
	assert_eq!(fs::read(updater.current()).unwrap(), third);

	// Staging is for the binary the supervisor execs; an APK beside it
	// pretending to be one is a caller bug, said out loud.
	let err = channel
		.stage(&updater, &Want {
			kind: Kind::Apk,
			..Default::default()
		})
		.unwrap_err();
	assert!(err.to_string().contains("not staged"), "{err}");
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
	assert!(updater.read_boots().unwrap().attempts.is_empty());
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

	let boots = updater.read_boots().unwrap();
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
	assert!(
		channel
			.stage(&updater, &Want {
				force: true,
				..Default::default()
			})
			.is_ok()
	);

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

	// Boot state that cannot be read is an error, never a fresh start: this
	// file is what remembers a poisoned build (POOL-7).
	fs::write(updater.boots_path(), b"{not json").unwrap();
	assert!(updater.read_boots().is_err());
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
	assert_eq!(
		updater.read_boots().unwrap().previous,
		None,
		"nothing to keep on a first"
	);

	// The stable head moves to a build that will not run
	publish_one(&channel, &key, &dir, "0.2.0", &stand_in(1)).unwrap();
	let check = channel.check("0.1.0", Some(&updater.read_boots().unwrap()));
	assert_eq!(check.verdict, Verdict::Update {
		version: "0.2.0".into(),
		rollback: false
	});
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	updater.promote(&staged.version).unwrap();
	assert_eq!(
		updater.read_boots().unwrap().previous.as_deref(),
		Some("0.1.0")
	);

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
		channel
			.check("0.1.0", Some(&updater.read_boots().unwrap()))
			.verdict,
		Verdict::Poisoned("0.2.0".into())
	);

	// The fleet-wide remedy, from the publisher's side: point the head back.
	// Now every node agrees with the one that rolled itself.
	let rolled = channel.roll_the_head_back(&key).unwrap();
	assert_eq!(rolled.version, "0.1.0");
	assert_eq!(
		channel
			.check("0.1.0", Some(&updater.read_boots().unwrap()))
			.verdict,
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
	let mut boots = updater.read_boots().unwrap();
	boots.healthy_secs = Some(now_secs() - BOOT_GRACE_SECS - 1);
	boots.write(&updater.boots_path()).unwrap();
	assert_eq!(updater.retire_previous().unwrap().as_deref(), Some("0.1.0"));
	assert!(!updater.previous().exists());
	assert_eq!(updater.read_boots().unwrap().previous, None);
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
	assert!(
		exported
			.datasets
			.iter()
			.any(|d| d.dataset == "release_stable")
	);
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
			.artifact_bytes(release.pick(&Kind::Apk, "android").unwrap())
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

/// **A follower's own export of a channel verifies, and imports.** The heads
/// in it are carrier-signed by the publisher, not by the box that wrote the
/// archive: `verify` used to check every head against `index.node` — the
/// follower's own key — and refuse the whole kit as "signed by an unenrolled
/// node", and `import`, which verifies first, refused it with it. A
/// `release_*` head is now checked the way the read path checks it: carrier
/// signature, plus the root-signed document inside.
#[test]
fn a_followers_channel_export_verifies_and_imports() {
	let (publisher, pdir) = pool("follower_export");
	let key = root(&pdir);
	let channel = Channel::open(&publisher, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &pdir, "0.2.0", &program(83, 200_000)).unwrap();

	let kit = pdir.join("publisher.tale");
	export(&publisher, &ExportOptions {
		out: kit.clone(),
		datasets: vec!["release_stable".into()],
		..Default::default()
	})
	.unwrap();
	assert!(verify(&kit).unwrap().ok, "the publisher's own kit verifies");

	// The follower: its own family and node keys, holding only release.pub.
	let fdir = tmp("follower_export_box");
	fs::create_dir_all(fdir.join("keys")).unwrap();
	fs::copy(pdir.join("keys/release.pub"), fdir.join("keys/release.pub")).unwrap();
	let follower = open(&fdir);
	let imported = import(&follower, &ImportOptions {
		kit,
		release_pub: Some(fdir.join("keys/release.pub")),
		..Default::default()
	})
	.unwrap();
	assert_eq!(imported.heads_accepted.len(), 1, "{imported:?}");
	assert!(
		imported.heads_refused.is_empty(),
		"{:?}",
		imported.heads_refused
	);

	// The follower's own export — heads it did not sign — and its own verify.
	let own = fdir.join("follower.tale");
	export(&follower, &ExportOptions {
		out: own.clone(),
		datasets: vec!["release_stable".into()],
		..Default::default()
	})
	.unwrap();
	let report = verify(&own).unwrap();
	assert!(report.ok, "a follower's export must verify: {report}");
	assert_eq!(report.heads.len(), 1, "{report}");

	// And it lands on a third box that holds nothing but release.pub.
	let tdir = tmp("follower_export_third");
	fs::create_dir_all(tdir.join("keys")).unwrap();
	fs::copy(pdir.join("keys/release.pub"), tdir.join("keys/release.pub")).unwrap();
	let third = open(&tdir);
	let landed = import(&third, &ImportOptions {
		kit: own,
		release_pub: Some(tdir.join("keys/release.pub")),
		..Default::default()
	})
	.unwrap();
	assert_eq!(landed.heads_accepted.len(), 1, "{landed:?}");
	assert!(
		landed.heads_refused.is_empty(),
		"{:?}",
		landed.heads_refused
	);
}

/// **The follower fix did not weaken the check.** A `release_*` head with a
/// forged carrier signature still fails `verify`; a document root-signed by a
/// stranger is still refused by `import`, where the box's own `release.pub`
/// is the judge — offline `verify` has no keyring to name a root with, and
/// says so in its report.
#[test]
fn a_forged_channel_carrier_or_root_is_still_refused() {
	let (publisher, pdir) = pool("forged_carrier");
	let key = root(&pdir);
	let channel = Channel::open(&publisher, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &pdir, "0.3.0", &program(89, 120_000)).unwrap();

	let kit = pdir.join("publisher.tale");
	export(&publisher, &ExportOptions {
		out: kit.clone(),
		datasets: vec!["release_stable".into()],
		..Default::default()
	})
	.unwrap();

	// Forge the carrier: flip one bit of the head's signature. The head still
	// parses; the signature stops covering it.
	let head_path = kit.join("heads/release_stable/00000000000000000001.json");
	let text = fs::read_to_string(&head_path).unwrap();
	let mut signed: SignedHead = serde_json::from_str(&text).unwrap();
	signed.sig[0] ^= 0x01;
	fs::write(&head_path, serde_json::to_vec(&signed).unwrap()).unwrap();
	let report = verify(&kit).unwrap();
	assert!(!report.ok, "a forged carrier must not verify: {report}");
	assert!(
		report.heads[0]
			.problem
			.as_deref()
			.is_some_and(|p| p.contains("signature")),
		"{report}"
	);

	// Forge the root instead: put the honest head back, and land the kit on a
	// box that trusts a different release root.
	fs::write(&head_path, &text).unwrap();
	let sdir = tmp("forged_carrier_stranger");
	root(&sdir);
	let stranger = open(&sdir);
	let landed = import(&stranger, &ImportOptions {
		kit,
		release_pub: Some(sdir.join("keys/release.pub")),
		..Default::default()
	})
	.unwrap();
	assert!(landed.heads_accepted.is_empty(), "{landed:?}");
	assert_eq!(landed.heads_refused.len(), 1, "{landed:?}");
	assert!(
		landed.heads_refused[0]
			.reason
			.contains("not the family's release root"),
		"{}",
		landed.heads_refused[0].reason
	);
}

/// The audit's wedge: anyone can carrier-sign a channel head, so a
/// stranger's head at a huge sequence must be spam the channel walks past,
/// never a mark it obeys — reads keep serving the real release, the
/// publisher publishes right over it, and GC sweeps past it.
///
/// The spam names a manifest nobody has, because that is what spam looks
/// like: a stranger's head that reuses the real manifest exercises the
/// walk and nothing else (robustness 2026-09-06, §6 item 2).
#[test]
fn a_strangers_carrier_head_cannot_wedge_the_channel() {
	let (pool, dir) = pool("wedge");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &dir, "0.1.0", &program(83, 30_000)).unwrap();
	let real = pool.latest_head(channel.dataset()).unwrap().unwrap();
	let orphan = pool.put_sealed(b"referenced by nobody").unwrap();
	age_out(&pool, &orphan, 2 * SECS_IN_DAY);

	// A stranger carrier-signs a head far above the channel, pointing at a
	// manifest that exists nowhere. It is accepted — anyone can carry — and
	// changes nothing a node acts on.
	let stranger = NodeKey::load_or_mint(&dir.join("keys/stranger.k")).unwrap();
	let spam = stranger.sign(Head {
		seq: 1 << 40,
		manifest: Address::of(b"a manifest nobody has"),
		..real.head.clone()
	});
	pool.heads().accept(&spam).unwrap();

	let check = channel.check("0.0.9", None);
	assert_eq!(check.verdict, Verdict::Update {
		version: "0.1.0".into(),
		rollback: false
	});
	let updater = Updater::at(dir.join("bin"), "talebox");
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	assert_eq!(staged.version, "0.1.0");

	// GC walks past it too: the mark skips what it can't follow instead of
	// failing the whole pass, so the sweep still happens (POOL-2).
	let result = pool
		.gc(&Policy::default(), SECS_IN_DAY)
		.expect("one junk head must not fail gc");
	assert_eq!(result.skipped, None);
	assert_eq!(result.unresolvable, 1);
	assert!(!pool.store().has(&orphan), "the sweep ran");
	for address in pool.blobs_of(&real).unwrap() {
		assert!(
			pool.store().has(&address),
			"{address} is the real release's"
		);
	}

	// …and the publisher publishes right past it: the squatted sequence is
	// taken, so the release re-signs at the next free one, above the spam.
	let published =
		publish_one(&channel, &key, &dir, "0.2.0", &program(89, 31_000)).unwrap();
	assert_eq!(published.seq, (1 << 40) + 1);
	assert_eq!(channel.latest().unwrap().unwrap().release.version, "0.2.0");

	// The very top of the sequence space is the one seat nothing can
	// publish above. Reads still work; publish says exactly what happened.
	let top = stranger.sign(Head {
		seq: u64::MAX,
		manifest: Address::of(b"another manifest nobody has"),
		..real.head.clone()
	});
	pool.heads().accept(&top).unwrap();
	assert_eq!(channel.latest().unwrap().unwrap().release.version, "0.2.0");
	assert_eq!(channel.check("0.2.0", None).verdict, Verdict::UpToDate);
	let err = publish_one(&channel, &key, &dir, "0.3.0", &program(97, 32_000)).unwrap_err();
	assert!(err.to_string().contains("last one there is"), "{err}");
	assert!(pool.gc(&Policy::default(), SECS_IN_DAY).is_ok());
}

/// `promote` trusts nothing it didn't verify itself: the staged binary is
/// re-hashed against what `stage` recorded, and the wrong version — or no
/// record at all — is a refusal, not a rename.
#[test]
fn promote_renames_nothing_it_cannot_verify() {
	let (pool, dir) = pool("promote_verify");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let bytes = program(101, 28_000);
	publish_one(&channel, &key, &dir, "0.1.0", &bytes).unwrap();
	let updater = Updater::at(dir.join("bin"), "talebox");

	// A torn `next` — truncated after staging — must never reach the front.
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	fs::write(&staged.path, &bytes[..bytes.len() / 2]).unwrap();
	let err = updater.promote("0.1.0").unwrap_err();
	assert!(err.to_string().contains("stage it again"), "{err}");
	assert!(!updater.current().exists(), "nothing half-promoted");

	// The wrong version is a refusal too: promoting says a name out loud,
	// and the name has to match what was staged.
	channel.stage(&updater, &Want::default()).unwrap();
	let err = updater.promote("9.9.9").unwrap_err();
	assert!(err.to_string().contains("0.1.0"), "{err}");

	// No record at all (an old stage, a hand-copied file): refused with
	// directions rather than exec'd on faith.
	fs::remove_file(dir.join("bin/talebox.next.json")).unwrap();
	let err = updater.promote("0.1.0").unwrap_err();
	assert!(err.to_string().contains("stage a release"), "{err}");

	// Staged properly, it promotes.
	channel.stage(&updater, &Want::default()).unwrap();
	updater.promote("0.1.0").unwrap();
	assert_eq!(fs::read(updater.current()).unwrap(), bytes);

	// A promote that died between its two renames leaves no binary in
	// front at all; the next one puts the kept build back before it starts.
	publish_one(&channel, &key, &dir, "0.2.0", &program(103, 29_000)).unwrap();
	channel.stage(&updater, &Want::default()).unwrap();
	updater.promote("0.2.0").unwrap();
	fs::remove_file(updater.current()).unwrap();
	assert!(updater.previous().is_file(), "the half-swap under test");
	channel.stage(&updater, &Want::default()).unwrap();
	updater.promote("0.2.0").unwrap();
	assert_eq!(
		fs::read(updater.current()).unwrap(),
		program(103, 29_000),
		"healed, then promoted"
	);
	assert_eq!(
		fs::read(updater.previous()).unwrap(),
		bytes,
		"the heal kept a rollback target"
	);
}

/// A genuine release replayed from one channel into another — even at a
/// sequence that matches — is refused by the channel check on read.
#[test]
fn a_canary_release_cannot_be_replayed_into_stable() {
	let (pool, dir) = pool("cross_channel");
	let key = root(&dir);
	let canary = Channel::open(&pool, key.public(), CANARY).unwrap();
	publish_one(&canary, &key, &dir, "0.1.0", &program(107, 26_000)).unwrap();

	// The canary document, re-sealed under stable's dataset key at the same
	// sequence: the root signature holds, the seq even matches the head —
	// but the document names canary, and that is the refusal.
	let doc = canary.latest().unwrap().unwrap();
	assert_eq!(doc.release.seq, 1);
	pool
		.snapshot(
			"release_stable",
			&doc.to_json().unwrap(),
			&Budget::unlimited(),
		)
		.unwrap();
	let stable = Channel::open(&pool, key.public(), STABLE).unwrap();
	let head = pool.latest_head(stable.dataset()).unwrap().unwrap();
	assert_eq!(head.head.seq, 1, "the seq matches; the channel doesn't");
	let err = stable.read(&head).unwrap_err();
	assert!(err.to_string().contains("says channel 'canary'"), "{err}");
	let check = stable.check("0.0.9", None);
	assert!(
		matches!(&check.verdict, Verdict::Refused(why) if why.contains("canary")),
		"{check}"
	);
	assert!(!check.actionable());
}

/// A box holding only `release.pub` is a verifier. "Minting" a root there
/// would silently replace the family's release.pub and detach every node
/// that trusts it.
#[test]
fn a_verifier_with_only_the_public_half_never_mints() {
	let dir = tmp("verifier_no_mint");
	let key = root(&dir);
	fs::remove_file(dir.join("keys/release.k")).unwrap();
	let Err(err) =
		RootKey::load_or_mint(&dir.join("keys/release.k"), &dir.join("keys/release.pub"))
	else {
		panic!("a verifier minted itself a root key");
	};
	assert!(err.to_string().contains("verifies releases"), "{err}");
	assert!(!dir.join("keys/release.k").exists(), "nothing was minted");
	assert_eq!(
		root_public(&dir.join("keys/release.pub")).unwrap(),
		key.public(),
		"release.pub untouched"
	);
}

/// The wave is the publisher's to set: a gate rides the options into the
/// signed document and comes back out on every node that reads it.
#[test]
fn a_gated_publish_round_trips() {
	let (pool, dir) = pool("gated_publish");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let gate = crate::release::Gate {
		beacon: "0.1.0".into(),
		readers: 2,
		grace_secs: 60,
		owner_last: true,
	};
	let path = built(&dir, "talebox", &program(109, 27_000));
	channel
		.publish(&key, &PublishOptions {
			version: "0.1.0".into(),
			artifacts: vec![NewArtifact {
				kind: Kind::Node,
				target: host_target(),
				path,
				name: None,
			}],
			gate: Some(gate.clone()),
			..Default::default()
		})
		.unwrap();

	let signed = channel.latest().unwrap().unwrap();
	assert_eq!(signed.verify(&key.public()), Ok(()));
	assert_eq!(signed.release.gate, Some(gate.clone()));
	// …and a node's check hands the gate to whoever counts the beacons
	let check = channel.check("0.0.9", None);
	assert_eq!(
		check.head.as_ref().and_then(|r| r.gate.as_ref()),
		Some(&gate)
	);
	assert!(pool.heads().all(channel.dataset()).unwrap().len() == 1);
}

/// gc's mark peek must never read "artifact list absent" as "no artifacts"
/// — an unknown layout is a head the mark can't follow. A channel head is
/// carrier-signed, so it can't freeze deletion either (POOL-2): the mark
/// skips it, out loud, and the pass goes on.
#[test]
fn a_release_head_hiding_its_artifacts_is_skipped_never_read_as_empty() {
	let (pool, _dir) = pool("mark_peek");

	// A future layout that renamed the list: the peek errors rather than
	// answering "nothing to keep"…
	pool
		.snapshot(
			"release_stable",
			br#"{"release":{"format":1,"binaries":[]}}"#,
			&Budget::unlimited(),
		)
		.unwrap();
	let head = pool.latest_head("release_stable").unwrap().unwrap();
	let err = pool.release_artifacts(&head).unwrap_err();
	assert!(err.to_string().contains("refusing to mark"), "{err}");
	// …and gc counts the head as one it couldn't follow, and still runs.
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.unresolvable, 1);
	assert_eq!(result.skipped, None);

	// A genuinely empty list is not an error — it is an answer.
	pool
		.snapshot(
			"release_stable",
			br#"{"release":{"artifacts":[]}}"#,
			&Budget::unlimited(),
		)
		.unwrap();
	let head = pool.latest_head("release_stable").unwrap().unwrap();
	assert_eq!(pool.release_artifacts(&head).unwrap(), vec![]);
}

// ── POOL-2: a carrier head can never freeze GC ─────────────────────────

/// **POOL-2's death.** Anyone can carrier-sign a channel head, and a
/// head's manifest address is whatever the signer wrote — so a stranger
/// can name a manifest nobody has. The mark must skip that head, not
/// error: one junk head that makes every `gc()` fail before sweeping is
/// a disk that fills for months, unrecoverable without hands.
#[test]
fn a_junk_carrier_head_never_freezes_gc() {
	let (pool, dir) = pool("junk_gc");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &dir, "0.1.0", &program(101, 30_000)).unwrap();
	let real = pool.latest_head(channel.dataset()).unwrap().unwrap();
	let orphan = pool.put_sealed(b"referenced by nobody").unwrap();
	age_out(&pool, &orphan, 2 * SECS_IN_DAY);

	let stranger = NodeKey::load_or_mint(&dir.join("keys/stranger.k")).unwrap();
	let junk = stranger.sign(Head {
		seq: real.head.seq + 1,
		manifest: Address::of(b"a manifest nobody has"),
		..real.head.clone()
	});
	pool.heads().accept(&junk).unwrap();

	let result = pool
		.gc(&Policy::default(), SECS_IN_DAY)
		.expect("gc runs past the junk");
	assert_eq!(result.skipped, None);
	assert_eq!(
		result.unresolvable, 1,
		"the junk head was skipped, out loud"
	);
	assert_eq!(result.swept, 1);
	assert!(!pool.store().has(&orphan), "the sweep still happened");
	for address in pool.blobs_of(&real).unwrap() {
		assert!(
			pool.store().has(&address),
			"{address} is the real release's"
		);
	}
	assert_eq!(channel.latest().unwrap().unwrap().release.version, "0.1.0");
	// And the same pass tomorrow, and every day after: the junk is a file,
	// not a wedge.
	assert!(pool.gc(&Policy::default(), SECS_IN_DAY).is_ok());
}

/// A carrier head's `secs` is anyone's word. It must move neither the
/// reference clock (a far-future one made every owner look stale — every
/// deletion off, forever) nor the freshness gate (a release nobody has
/// published to in a year is not an owner that has gone quiet). The gate
/// reads owner heads only.
#[test]
fn a_carrier_heads_clock_never_moves_the_freshness_gate() {
	let (pool, dir) = pool("carrier_clock");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	pool
		.snapshot("chunk", b"a graph", &Budget::unlimited())
		.unwrap();
	publish_one(&channel, &key, &dir, "0.1.0", &program(103, 30_000)).unwrap();
	let real = pool.latest_head(channel.dataset()).unwrap().unwrap();
	let stranger = NodeKey::load_or_mint(&dir.join("keys/stranger.k")).unwrap();
	let ten_years = 10 * 365 * SECS_IN_DAY;

	// Ten years ahead, on the real manifest — perfectly resolvable, and a
	// reference clock ten years out ages every owner past any grace.
	let orphan = pool.put_sealed(b"referenced by nobody").unwrap();
	age_out(&pool, &orphan, 2 * SECS_IN_DAY);
	let ahead = stranger.sign(Head {
		seq: real.head.seq + 1,
		secs: now_secs() + ten_years,
		..real.head.clone()
	});
	pool.heads().accept(&ahead).unwrap();
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.skipped, None, "a stranger's clock gated the sweep");
	assert!(!pool.store().has(&orphan));

	// …and ten years behind, as the channel's newest head: a channel is not
	// an owner, and its silence gates nothing.
	let orphan = pool.put_sealed(b"referenced by nobody either").unwrap();
	age_out(&pool, &orphan, 2 * SECS_IN_DAY);
	let behind = stranger.sign(Head {
		seq: real.head.seq + 2,
		secs: now_secs() - ten_years,
		..real.head.clone()
	});
	pool.heads().accept(&behind).unwrap();
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.skipped, None, "a stale channel gated the sweep");
	assert!(!pool.store().has(&orphan));
	assert_eq!(channel.latest().unwrap().unwrap().release.version, "0.1.0");
}

/// Junk with nothing behind it is skipped today and forgotten once it has
/// sat unresolvable for a whole grace window — measured on the file, which
/// the signer can't forge, so a made-up `secs` buys nothing. A release
/// whose blobs are on their way (a head rides a pocket ahead of its want)
/// has that long, and comes back with the next carrier if it was forgotten
/// first: a replayed channel head is a fresh accept.
#[test]
fn an_unresolvable_carrier_head_is_forgotten_after_the_grace_window() {
	let (pool, dir) = pool("junk_ages_out");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &dir, "0.1.0", &program(107, 30_000)).unwrap();
	let real = pool.latest_head(channel.dataset()).unwrap().unwrap();
	let stranger = NodeKey::load_or_mint(&dir.join("keys/stranger.k")).unwrap();
	let junk = stranger.sign(Head {
		seq: real.head.seq + 1,
		manifest: Address::of(b"a manifest nobody has"),
		secs: now_secs() + 10 * 365 * SECS_IN_DAY,
		..real.head.clone()
	});
	pool.heads().accept(&junk).unwrap();
	let on_shelf = |seq: u64| {
		pool
			.heads()
			.all(channel.dataset())
			.unwrap()
			.iter()
			.any(|h| h.head.seq == seq)
	};

	// Young: skipped, kept, counted.
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!((result.unresolvable, result.heads_dropped), (1, 0));
	assert!(on_shelf(junk.head.seq));

	// Two days on the shelf with nothing behind it: gone.
	let path = pool.heads().path_of(channel.dataset(), junk.head.seq);
	fs::File::options()
		.write(true)
		.open(&path)
		.unwrap()
		.set_modified(
			std::time::SystemTime::now() - std::time::Duration::from_secs(2 * SECS_IN_DAY),
		)
		.unwrap();
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!((result.unresolvable, result.heads_dropped), (1, 1));
	assert!(!on_shelf(junk.head.seq));
	assert!(on_shelf(real.head.seq), "the real release is untouched");
	assert_eq!(channel.latest().unwrap().unwrap().release.version, "0.1.0");

	// The next carrier brings it again, and it lands again — fresh.
	pool.heads().accept(&junk).unwrap();
	assert!(on_shelf(junk.head.seq));
}

/// **The accept-time half.** A channel head off the wire or a pocket is
/// judged before it lands. What resolves and root-verifies is a release;
/// what resolves and doesn't is junk, refused at the door; what doesn't
/// resolve yet is neither — heads travel ahead of their blobs — and lands
/// as pending, for GC to keep or forget.
#[test]
fn a_carried_channel_head_is_vetted_before_it_lands() {
	let (pool, dir) = pool("vet");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &dir, "0.1.0", &program(109, 30_000)).unwrap();
	let real = pool.latest_head(channel.dataset()).unwrap().unwrap();
	let stranger = NodeKey::load_or_mint(&dir.join("keys/stranger.k")).unwrap();

	assert!(matches!(channel.vet(&real), Carried::Release(_)));
	// A carrier's copy of the real thing, at the sequence the root signed,
	// is the real thing.
	let carried = stranger.sign(real.head.clone());
	assert!(matches!(channel.vet(&carried), Carried::Release(_)));

	// Nothing behind it yet: a want, not a verdict.
	let pending = stranger.sign(Head {
		seq: real.head.seq + 1,
		manifest: Address::of(b"not here yet"),
		..real.head.clone()
	});
	assert!(matches!(channel.vet(&pending), Carried::Pending(_)));

	// Resolvable and wrong, three ways: the real document at a sequence
	// the root never signed for; a blob under the channel's key that is no
	// manifest; and the real release under another family's root.
	let moved = stranger.sign(Head {
		seq: real.head.seq + 1,
		..real.head.clone()
	});
	assert!(matches!(
		channel.vet(&moved),
		Carried::Junk(PoolError::Refused(_))
	));
	let (address, _) = pool
		.put_artifact(channel.dataset(), b"not a manifest")
		.unwrap();
	let garbage = stranger.sign(Head {
		seq: real.head.seq + 2,
		manifest: address,
		..real.head.clone()
	});
	assert!(matches!(channel.vet(&garbage), Carried::Junk(_)));
	let other =
		RootKey::load_or_mint(&dir.join("keys/other.k"), &dir.join("keys/other.pub"))
			.unwrap();
	let theirs = Channel::open(&pool, other.public(), STABLE).unwrap();
	assert!(matches!(
		theirs.vet(&real),
		Carried::Junk(PoolError::Signature(_))
	));
}

// ── POOL-4: a flip cut short converges at the next start ───────────────

/// The window the earlier machinery had: `promote` renamed the running
/// binary away and *then* the staged one into place, and a crash between
/// the two left nothing in front — healed only by the next `promote`,
/// which nothing issues on a box that can't boot. The next start puts the
/// kept build back, before anything reads the boot state.
#[test]
fn a_promote_that_died_between_its_renames_is_put_right_at_the_next_start() {
	let dir = tmp("flip_legacy");
	let updater = Updater::at(dir.join("bin"), "talebox");
	fs::create_dir_all(updater.dir()).unwrap();
	let (old, new) = (program(111, 20_000), program(113, 21_000));
	fs::write(updater.previous(), &old).unwrap();
	fs::write(updater.next(), &new).unwrap();
	Boots {
		version: "0.1.0".into(),
		..Boots::fresh()
	}
	.write(&updater.boots_path())
	.unwrap();
	assert!(
		!updater.current().is_file(),
		"the state under test: nothing in front"
	);

	updater.mark_started("0.1.0").unwrap();
	assert_eq!(
		fs::read(updater.current()).unwrap(),
		old,
		"the kept build is back in front"
	);
	assert!(!updater.previous().exists());
	assert_eq!(updater.read_boots().unwrap().version, "0.1.0");
}

/// **Promise 10's crash windows.** A promote is four steps — intent, keep,
/// rename, confirm — and the process dies right after each one in turn.
/// Whatever is in front then starts, marks its boot, and the flip is
/// finished before anything reads the boot state: the promoted build in
/// front, the old one kept beside it, rollback armed, nothing half-done.
#[test]
fn a_promote_cut_short_after_any_step_converges_at_the_next_start() {
	for step in ["intent", "keep", "rename", "confirm"] {
		let (pool, dir) = pool(&format!("flip_promote_{step}"));
		let key = root(&dir);
		let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
		let (old, new) = (program(121, 20_000), program(123, 21_000));
		publish_one(&channel, &key, &dir, "0.1.0", &old).unwrap();
		let updater = Updater::at(dir.join("bin"), "talebox");
		fs::create_dir_all(updater.dir()).unwrap();
		fs::write(updater.current(), &old).unwrap();
		updater.mark_healthy("0.1.0").unwrap();
		publish_one(&channel, &key, &dir, "0.2.0", &new).unwrap();
		channel.stage(&updater, &Want::default()).unwrap();

		let err = Updater::at(dir.join("bin"), "talebox")
			.interrupted_after(step)
			.promote("0.2.0")
			.unwrap_err();
		assert!(err.to_string().contains(step), "{step}: {err}");
		// What a power cut leaves: a binary in front, always, and a whole one
		assert!(
			updater.current().is_file(),
			"after `{step}`: nothing in front"
		);
		let in_front = fs::read(updater.current()).unwrap();
		assert!(
			in_front == old || in_front == new,
			"after `{step}`: a torn binary in front"
		);

		// The next start — of whichever build is in front, which is what the
		// supervisor execs
		let running = if in_front == new { "0.2.0" } else { "0.1.0" };
		let fresh = Updater::at(dir.join("bin"), "talebox");
		fresh.mark_started(running).unwrap();
		assert_eq!(
			fs::read(fresh.current()).unwrap(),
			new,
			"after `{step}`: 0.2.0 is in front"
		);
		assert_eq!(
			fs::read(fresh.previous()).unwrap(),
			old,
			"after `{step}`: 0.1.0 is kept"
		);
		assert!(
			!fresh.next().exists(),
			"after `{step}`: nothing staged is left over"
		);
		assert!(!fresh.dir().join("talebox.next.json").exists());
		assert!(
			!fresh.dir().join("talebox.flip.json").exists(),
			"after `{step}`: the flip is confirmed"
		);
		let boots = fresh.read_boots().unwrap();
		assert_eq!(boots.version, "0.2.0", "after `{step}`");
		assert_eq!(
			boots.previous.as_deref(),
			Some("0.1.0"),
			"after `{step}`: rollback armed"
		);
		assert!(fresh.should_roll_back().is_none());
		assert_eq!(
			fresh.heal().unwrap(),
			None,
			"after `{step}`: nothing left to finish"
		);

		// …and "armed" means a crash-loop from here really rolls back
		for _ in 0..BOOT_TRIES {
			fresh.mark_started("0.2.0").unwrap();
		}
		assert!(fresh.should_roll_back().unwrap().can_roll_back);
		let record = fresh.roll_back().unwrap();
		assert_eq!(record.to.as_deref(), Some("0.1.0"));
		assert_eq!(fs::read(fresh.current()).unwrap(), old);
	}
}

/// The same for a rollback — intent, rename, confirm — which is the flip
/// the machinery exists for: a crash-looping build at 3 a.m., a power cut
/// mid-rollback, and nobody there. The next start finishes it: the kept
/// build in front, the bad one poisoned, the record on disk. This is the
/// window the earlier code called self-correcting and wasn't — the boot
/// state went first, `previous` was already `None`, and the retry was
/// refused.
#[test]
fn a_rollback_cut_short_after_any_step_converges_at_the_next_start() {
	for step in ["intent", "rename", "confirm"] {
		let dir = tmp(&format!("flip_rollback_{step}"));
		let updater = Updater::at(dir.join("bin"), "talebox");
		fs::create_dir_all(updater.dir()).unwrap();
		let (good, bad) = (program(131, 20_000), program(133, 21_000));
		fs::write(updater.current(), &bad).unwrap();
		fs::write(updater.previous(), &good).unwrap();
		let now = now_secs();
		Boots {
			version: "0.2.0".into(),
			previous: Some("0.1.0".into()),
			attempts: vec![now - 20, now - 10],
			..Boots::fresh()
		}
		.write(&updater.boots_path())
		.unwrap();

		// The third start inside the window: the supervisor acts, and dies
		let dying = Updater::at(dir.join("bin"), "talebox").interrupted_after(step);
		dying.mark_started("0.2.0").unwrap();
		let looping = dying.should_roll_back().expect("a crash-loop");
		assert!(looping.can_roll_back);
		let err = dying.roll_back().unwrap_err();
		assert!(err.to_string().contains(step), "{step}: {err}");
		assert!(
			updater.current().is_file(),
			"after `{step}`: nothing in front"
		);

		// The next start, of whichever build is in front
		let in_front = fs::read(updater.current()).unwrap();
		let running = if in_front == good { "0.1.0" } else { "0.2.0" };
		let fresh = Updater::at(dir.join("bin"), "talebox");
		fresh.mark_started(running).unwrap();
		assert_eq!(
			fs::read(fresh.current()).unwrap(),
			good,
			"after `{step}`: the kept build is in front"
		);
		assert!(
			!fresh.previous().exists(),
			"after `{step}`: and no longer kept"
		);
		assert!(
			!fresh.dir().join("talebox.flip.json").exists(),
			"after `{step}`: the flip is confirmed"
		);
		let boots = fresh.read_boots().unwrap();
		assert_eq!(boots.version, "0.1.0", "after `{step}`");
		assert_eq!(boots.previous, None);
		assert!(
			boots.is_poisoned("0.2.0"),
			"after `{step}`: the build that wouldn't run is poisoned"
		);
		let rolled = boots.last_rollback.expect("the rollback is on record");
		assert_eq!(
			(rolled.from.as_str(), rolled.to.as_deref(), rolled.attempts),
			("0.2.0", Some("0.1.0"), 3)
		);
		assert!(
			fresh.should_roll_back().is_none(),
			"after `{step}`: the count is clean"
		);
		assert_eq!(fresh.heal().unwrap(), None);
	}
}

/// Two refusals around the flip. Promoting what is already in front would
/// keep it beside itself and call *that* the rollback target — refused,
/// and the caller (a process that finished somebody else's flip at boot
/// and kept running) is told to restart. And a flip journal that is there
/// but can't be read is a disk saying something, not "nothing in
/// progress": guessing which build is in front is not an answer.
#[test]
fn a_flip_refuses_what_it_cannot_make_true() {
	let (pool, dir) = pool("flip_refusals");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let build = program(141, 20_000);
	publish_one(&channel, &key, &dir, "0.1.0", &build).unwrap();
	let updater = Updater::at(dir.join("bin"), "talebox");
	channel.stage(&updater, &Want::default()).unwrap();
	updater.promote("0.1.0").unwrap();
	assert_eq!(updater.read_boots().unwrap().version, "0.1.0");

	channel.stage(&updater, &Want::default()).unwrap();
	let err = updater.promote("0.1.0").unwrap_err();
	assert!(err.to_string().contains("already in front"), "{err}");
	assert!(
		!updater.previous().exists(),
		"nothing was kept beside itself"
	);
	assert_eq!(updater.read_boots().unwrap().previous, None);

	let flip = updater.dir().join("talebox.flip.json");
	fs::write(&flip, b"{not json").unwrap();
	assert!(matches!(updater.heal(), Err(PoolError::Format(_))));
	assert!(updater.mark_started("0.1.0").is_err());
	assert!(updater.promote("0.1.0").is_err());
	fs::remove_file(&flip).unwrap();
	assert_eq!(updater.heal().unwrap(), None);
}

/// **A torn boot state is an error, never a fresh start.** This file is
/// what remembers a build that crash-looped here; reading a torn one as
/// fresh forgot the poison, and the same build was stageable again without
/// `--force` (POOL-7). Now nothing reads past it and nothing resets it —
/// a human decides, with the bytes still there to decide from.
#[test]
fn a_torn_boot_state_never_makes_a_poisoned_build_stageable() {
	let (pool, dir) = pool("torn_boots");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	publish_one(&channel, &key, &dir, "0.2.0", &program(41, 20_000)).unwrap();
	let updater = Updater::at(dir.join("bin"), "talebox");
	fs::create_dir_all(updater.dir()).unwrap();
	let poisoned = Boots {
		version: "0.1.0".into(),
		poisoned: vec!["0.2.0".into()],
		..Boots::fresh()
	};
	poisoned.write(&updater.boots_path()).unwrap();
	let err = channel.stage(&updater, &Want::default()).unwrap_err();
	assert!(err.to_string().contains("poisoned"), "{err}");

	for torn in [
		&b"{\"version\": \"0.1.0\", \"poisoned\": [\"0.2"[..],
		b"",
		b"not json at all",
	] {
		fs::write(updater.boots_path(), torn).unwrap();
		assert!(
			updater.read_boots().is_err(),
			"torn boot state is an error, not a fresh start"
		);
		let err = channel.stage(&updater, &Want::default()).unwrap_err();
		assert!(matches!(err, PoolError::Format(_)), "{err}");
		assert!(
			!updater.next().exists(),
			"nothing is staged over a boot state nobody can read"
		);
		assert!(updater.mark_started("0.1.0").is_err());
		assert!(updater.should_roll_back().is_none());
		assert_eq!(
			fs::read(updater.boots_path()).unwrap(),
			torn,
			"and nothing reset it: the bytes are still there to decide from"
		);
	}

	// Readable again, the poison is exactly where it was
	poisoned.write(&updater.boots_path()).unwrap();
	let err = channel.stage(&updater, &Want::default()).unwrap_err();
	assert!(err.to_string().contains("poisoned"), "{err}");
}

/// **Two hands on one flip.** The CLI beside the running node, or a
/// supervisor and its update tick: a flip is one process's at a time, so
/// the other finds it done and is told — never a journal it "finishes"
/// while the first is still writing it (POOL-7).
#[test]
fn two_updaters_over_one_folder_never_both_flip() {
	let (pool, dir) = pool("two_flips");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let (old, new) = (program(43, 20_000), program(47, 21_000));
	publish_one(&channel, &key, &dir, "0.2.0", &new).unwrap();
	let updater = Updater::at(dir.join("bin"), "talebox");
	fs::create_dir_all(updater.dir()).unwrap();

	for round in 0..8 {
		fs::write(updater.current(), &old).unwrap();
		fs::remove_file(updater.previous()).ok();
		Boots {
			version: "0.1.0".into(),
			..Boots::fresh()
		}
		.write(&updater.boots_path())
		.unwrap();
		channel.stage(&updater, &Want::default()).unwrap();

		let (a, b) = std::thread::scope(|s| {
			let a = s.spawn(|| Updater::at(dir.join("bin"), "talebox").promote("0.2.0"));
			let b = s.spawn(|| Updater::at(dir.join("bin"), "talebox").promote("0.2.0"));
			(a.join().unwrap(), b.join().unwrap())
		});
		assert_eq!(
			a.is_ok() as u8 + b.is_ok() as u8,
			1,
			"round {round}: exactly one flip — {a:?} / {b:?}"
		);
		assert_eq!(fs::read(updater.current()).unwrap(), new);
		assert_eq!(fs::read(updater.previous()).unwrap(), old);
		let boots = updater.read_boots().unwrap();
		assert_eq!(
			(boots.version.as_str(), boots.previous.as_deref()),
			("0.2.0", Some("0.1.0"))
		);
		assert!(!updater.next().exists());
		assert!(!updater.dir().join("talebox.flip.json").exists());
	}
}

/// The shape of the bug this type is built around. A publisher on a newer
/// build adds an artifact kind; every node already in the field reads that
/// same signed document. Closed, the unknown name fails the parse of the
/// *whole* release, and the node stops seeing updates at all — over a file
/// it was never going to install. Not hypothetical: adding `dacru` and
/// `arch` did exactly this to every node still on 0.7.8.
#[test]
fn a_kind_this_build_has_no_name_for_is_carried_not_refused() {
	let (pool, dir) = pool("unknown_kind");
	let node = program(7, 40_000);
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();

	// Standing in for a newer publisher: two files, one of which this build
	// would have no name for if it were reading rather than writing.
	channel
		.publish(&key, &PublishOptions {
			version: "0.2.0".into(),
			artifacts: vec![
				NewArtifact {
					kind: Kind::Node,
					target: host_target(),
					path: built(&dir, "talebox-0.2.0", &node),
					name: Some("talebox".into()),
				},
				NewArtifact {
					kind: Kind::Other("flatpak".into()),
					target: "x86_64".into(),
					path: built(&dir, "talebox.flatpak", &program(8, 2_000)),
					name: None,
				},
			],
			notes: "two kinds, one of them from the future".into(),
			..Default::default()
		})
		.unwrap();

	// It parses, and the root signature still verifies over it — which is
	// the whole trick. The preimage spells the kind out, so an unknown one
	// has to come back byte for byte or nothing downstream verifies.
	let release = channel.latest().unwrap().unwrap().release;
	let odd = release
		.artifacts
		.iter()
		.find(|a| a.kind.is_unknown())
		.expect("the unknown kind survived the round trip");
	assert_eq!(odd.kind, Kind::Other("flatpak".into()));
	assert_eq!(odd.kind.as_str(), "flatpak");

	// Never handed the executable bit: this build cannot know what the file
	// is for, and nothing here is going to run it.
	assert_eq!(odd.kind.mode(), 0o644);

	// And the release it rode in on is still an ordinary release — the node
	// finds its own binary and stages it, which is the part that broke.
	assert_eq!(channel.check("0.1.0", None).verdict, Verdict::Update {
		version: "0.2.0".into(),
		rollback: false,
	});
	let updater = Updater::at(dir.join("bin"), "talebox");
	let staged = channel.stage(&updater, &Want::default()).unwrap();
	assert_eq!(fs::read(&staged.path).unwrap(), node);

	// A maintainer typing that same word by hand is still refused. Leniency
	// is for a signed document from a build that knows more than this one,
	// never for `--artifact` and never for a `{kind}` URL segment.
	let typo = Kind::from_str("flatpak").unwrap_err();
	assert!(
		typo.to_string().contains("is not an artifact kind"),
		"{typo}"
	);
}

/// A node on the head, then promoted onto a build that cannot be executed
/// at all — not a program that exits non-zero, one the loader refuses, so
/// nothing of ours runs and nothing of ours can mark the attempt.
#[cfg(unix)]
fn promoted_onto_a_build_that_cannot_run(test: &str) -> (Pool, RootKey, Updater, TmpDir) {
	let (pool, dir) = pool(test);
	let key = root(&dir);
	let updater = Updater::at(dir.join("bin"), "talebox");
	{
		// Scoped: a `Channel` borrows the pool, and the caller wants both.
		let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
		publish_one(&channel, &key, &dir, "0.1.0", &stand_in(0)).unwrap();
		let staged = channel.stage(&updater, &Want::default()).unwrap();
		updater.promote(&staged.version).unwrap();
		assert!(supervise(&updater, "0.1.0"), "0.1.0 comes up");

		publish_one(
			&channel,
			&key,
			&dir,
			"0.2.0",
			b"\x7fELF and then nonsense\n",
		)
		.unwrap();
		let staged = channel.stage(&updater, &Want::default()).unwrap();
		updater.promote(&staged.version).unwrap();
	}
	assert!(
		std::process::Command::new(updater.current())
			.status()
			.is_err(),
		"the promoted build cannot be run at all"
	);
	assert_eq!(
		updater.read_boots().unwrap().attempts.len(),
		0,
		"a build that never reaches main marks nothing itself"
	);
	(pool, key, updater, dir)
}

/// The hole `pkg/boot-contract.conf` closes. Every other start in this file
/// is marked by the binary itself, from inside `main` — which can only
/// happen for a binary that *reaches* `main`. One that dies in the dynamic
/// linker marks nothing, so the attempt list stays empty, the crash-loop
/// never trips, and the rollback built for exactly this never fires. A node
/// did this on 2026-09-07 and sat in `activating` until a human noticed.
#[test]
#[cfg(unix)]
fn a_binary_that_never_reaches_main_is_rolled_back_by_the_supervisor() {
	let (pool, key, updater, _dir) = promoted_onto_a_build_that_cannot_run("never_starts");
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();

	// What the ledger knows, and all the supervisor needs it to know: which
	// build is in front. This is what `release boot` resolves `--version`
	// to when the hook leaves it out, because the hook cannot know it.
	assert_eq!(updater.read_boots().unwrap().version, "0.2.0");

	// The drop-in's whole job, in three lines: mark the build in front,
	// ask, act.
	let mut rolled = None;
	for _ in 0..BOOT_TRIES + 2 {
		let in_front = updater.read_boots().unwrap().version;
		updater.mark_started(&in_front).unwrap();
		if let Some(looping) = updater.should_roll_back() {
			assert!(looping.can_roll_back, "{looping}");
			rolled = Some(updater.roll_back().unwrap());
			break;
		}
	}
	let record = rolled.expect("the supervisor rolled it back, with no human");
	assert_eq!(record.from, "0.2.0");
	assert_eq!(record.to.as_deref(), Some("0.1.0"));
	assert_eq!(record.attempts, BOOT_TRIES as usize);

	// The box runs again, on the build that works — and it will not
	// re-stage the one that broke it, which is what ends the loop rather
	// than merely surviving one turn of it.
	assert_eq!(fs::read(updater.current()).unwrap(), stand_in(0));
	assert!(supervise(&updater, "0.1.0"), "the kept build is back");
	assert_eq!(
		channel
			.check("0.1.0", Some(&updater.read_boots().unwrap()))
			.verdict,
		Verdict::Poisoned("0.2.0".into())
	);
}

/// Why `release boot` defaults `--version` to the ledger rather than to the
/// caller's own. The hook runs from `.prev` — the last binary that worked
/// here — so naming *itself* is the obvious thing to write, and it does not
/// fail loudly. `mark_started` reads an unfamiliar version as a clean slate,
/// which relabels the ledger on the first mark; after that the count climbs
/// perfectly well under the wrong name. So the rollback still fires. It
/// just blames the wrong build — and poisons it, which is the lasting part:
/// the node ends up refusing the only build that runs here while the one
/// that cannot run is never named at all.
#[test]
#[cfg(unix)]
fn a_supervisor_that_names_itself_poisons_the_build_that_works() {
	let (_pool, _key, updater, _dir) =
		promoted_onto_a_build_that_cannot_run("names_itself");

	let mut rolled = None;
	for _ in 0..BOOT_TRIES + 2 {
		updater.mark_started("0.1.0").unwrap();
		if updater.should_roll_back().is_some() {
			rolled = Some(updater.roll_back().unwrap());
			break;
		}
	}
	let record = rolled.expect("it still trips — just not on the build that failed");

	// The damage, and why the default is not a convenience.
	assert_eq!(
		record.from, "0.1.0",
		"the build that works is the one blamed"
	);
	let boots = updater.read_boots().unwrap();
	assert!(
		boots.is_poisoned("0.1.0"),
		"and poisoned: this node will now refuse the only build that runs on it"
	);
	assert!(
		!boots.is_poisoned("0.2.0"),
		"while the build that cannot run is never named at all"
	);
}

// ── the seed ───────────────────────────────────────────────────────────

/// One dacru artifact for this machine, sealed into the pool and signed
/// into a seed. The tests below only need a seed to take apart.
fn seeded_dacru(pool: &Pool, key: &RootKey, dir: &Path) -> Vec<u8> {
	let path = built(dir, "dacru", &program(101, 40_000));
	seed::build(
		pool,
		key,
		STABLE,
		"0.9.0",
		&[NewArtifact {
			kind: Kind::Dacru,
			target: host_target(),
			path,
			name: None,
		}],
		"a seeded build",
	)
	.unwrap()
}

/// A seed is the release document with its node rows removed, the files
/// themselves, and nothing else — and the publish that follows names the
/// same sequence and the same addresses, junk in the channel or not.
#[test]
fn a_seed_round_trips_and_the_document_is_the_publishs_minus_nodes() {
	let (pool, dir) = pool("seed_round_trip");
	let key = root(&dir);
	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();

	// A real release, then a stranger's carrier head far above it: junk a
	// publish has to climb over, and a seed has to agree with.
	publish_one(&channel, &key, &dir, "0.1.0", &program(99, 20_000)).unwrap();
	let real = pool.latest_head(channel.dataset()).unwrap().unwrap();
	let stranger = NodeKey::load_or_mint(&dir.join("keys/stranger.k")).unwrap();
	pool
		.heads()
		.accept(&stranger.sign(Head {
			seq: 1 << 40,
			manifest: Address::of(b"a manifest nobody has"),
			..real.head.clone()
		}))
		.unwrap();

	let files = vec![
		NewArtifact {
			kind: Kind::Dacru,
			target: host_target(),
			path: built(&dir, "dacru", &program(101, 40_000)),
			name: None,
		},
		NewArtifact {
			kind: Kind::Apk,
			target: "android".into(),
			path: built(&dir, "talebox.apk", &program(103, 25_000)),
			name: None,
		},
		NewArtifact {
			kind: Kind::Arch,
			target: "any".into(),
			path: built(&dir, "talebox.db", &program(105, 3_000)),
			name: Some("talebox.db".into()),
		},
	];

	let bytes =
		seed::build(&pool, &key, STABLE, "0.9.0", &files, "a seeded build").unwrap();
	let seed = seed::parse(&bytes).unwrap();
	seed.verify_files().unwrap();
	assert_eq!(seed.root(), key.public());
	assert_eq!(seed.signed().verify(&key.public()), Ok(()));
	assert_eq!(seed.release().version, "0.9.0");
	assert_eq!(seed.release().seq, (1 << 40) + 1);
	assert_eq!(seed.release().pool_format, HEAD_FORMAT);
	assert_eq!(seed.release().notes, "a seeded build");
	assert_eq!(
		seed.release().provenance,
		crate::release::Provenance::Seed,
		"a seed's document says it is a seed, and says so in the signed payload"
	);
	assert!(
		seed
			.release()
			.artifacts
			.iter()
			.all(|a| a.kind != Kind::Node)
	);
	assert!(seed.file(&Kind::Node, &host_target()).is_none());
	assert_eq!(seed.files().len(), 3);
	let carried = seed.file(&Kind::Dacru, &host_target()).unwrap();
	assert_eq!(seed.bytes_of(carried), program(101, 40_000));
	assert_eq!(seed.arch("talebox.db").map(|f| f.len), Some(3_000));

	// The publish that follows: same sequence, same notes, the seed's
	// addresses (only the freshly built node is a new blob) plus the node.
	let mut all = files.clone();
	all.push(NewArtifact {
		kind: Kind::Node,
		target: host_target(),
		path: built(&dir, "talebox", &program(107, 60_000)),
		name: Some("talebox".into()),
	});
	let published = channel
		.publish(&key, &PublishOptions {
			version: "0.9.0".into(),
			artifacts: all,
			notes: "a seeded build".into(),
			..Default::default()
		})
		.unwrap();
	assert_eq!(
		published.seq,
		seed.release().seq,
		"the seed names the publish's sequence"
	);
	assert_eq!(
		published.new_blobs, 1,
		"the seed's blobs are the publish's blobs"
	);

	let head = channel.latest().unwrap().unwrap();
	assert_eq!(head.release.version, seed.release().version);
	assert_eq!(head.release.notes, seed.release().notes);
	assert_eq!(
		head.release.artifacts.len(),
		seed.release().artifacts.len() + 1
	);
	assert!(head.release.artifacts.iter().any(|a| a.kind == Kind::Node));
	for carried in seed.files() {
		let same = head
			.release
			.pick(&carried.artifact.kind, &carried.artifact.target)
			.expect("the publish carries the seed's file");
		assert_eq!(same.address, carried.artifact.address);
		assert_eq!(same.digest, carried.artifact.digest);
		assert_eq!(same.bytes, carried.artifact.bytes);
		assert_eq!(same.name, carried.artifact.name);
	}
}

/// The household's pacman repo is two `arch/x86_64` files — `talebox.db`
/// and `talebox.files` — and a seed carries both. Only the *name* tells them
/// apart, which is exactly what `Release::pick` cannot do.
#[test]
fn a_seed_carries_both_files_of_the_repo() {
	let (pool, dir) = pool("seed_repo");
	let key = root(&dir);
	let bytes = seed::build(
		&pool,
		&key,
		STABLE,
		"0.9.0",
		&[
			NewArtifact {
				kind: Kind::Arch,
				target: "x86_64".into(),
				path: built(&dir, "talebox.db", &program(119, 3_000)),
				name: Some("talebox.db".into()),
			},
			NewArtifact {
				kind: Kind::Arch,
				target: "x86_64".into(),
				path: built(&dir, "talebox.files", &program(121, 4_000)),
				name: Some("talebox.files".into()),
			},
		],
		"the repo",
	)
	.unwrap();
	let seed = seed::parse(&bytes).unwrap();
	seed.verify_files().unwrap();
	assert_eq!(seed.arch("talebox.db").map(|f| f.len), Some(3_000));
	assert_eq!(seed.arch("talebox.files").map(|f| f.len), Some(4_000));
	let db = seed.arch("talebox.db").unwrap().artifact.clone();
	let files = seed.arch("talebox.files").unwrap().artifact.clone();
	assert_eq!(seed.find(&db).unwrap().len, 3_000);
	assert_eq!(seed.find(&files).unwrap().len, 4_000);
	assert_eq!(
		seed.bytes_of(seed.find(&files).unwrap()),
		program(121, 4_000)
	);
}

#[test]
fn a_seed_refuses_a_flipped_payload_byte() {
	let (pool, dir) = pool("seed_flip_payload");
	let key = root(&dir);
	let bytes = seeded_dacru(&pool, &key, &dir);

	// Flip the version string inside the payload: the JSON still parses, so
	// the refusal is the payload signature's and not serde's.
	let at = bytes.windows(5).position(|w| w == &b"0.9.0"[..]).unwrap();
	let mut flipped = bytes.clone();
	flipped[at] = b'1';
	let err = seed::parse(&flipped).unwrap_err();
	assert!(matches!(err, PoolError::Signature(_)), "{err}");
	assert!(err.to_string().contains("payload"), "{err}");

	// A byte of the signature itself is the same refusal.
	let mut flipped = bytes.clone();
	flipped[40] ^= 1;
	assert!(matches!(
		seed::parse(&flipped).unwrap_err(),
		PoolError::Signature(_)
	));
}

#[test]
fn a_seed_refuses_a_flipped_file_byte() {
	let (pool, dir) = pool("seed_flip_file");
	let key = root(&dir);
	let bytes = seeded_dacru(&pool, &key, &dir);
	let seed = seed::parse(&bytes).unwrap();
	seed.verify_files().unwrap();

	// The container and both signatures are untouched; it is the carried
	// bytes that no longer hash to the digest the document names.
	let at = seed.file(&Kind::Dacru, &host_target()).unwrap().offset as usize;
	let mut flipped = bytes.clone();
	flipped[at] ^= 1;
	let parsed = seed::parse(&flipped).unwrap();
	let err = parsed.verify_files().unwrap_err();
	assert!(err.to_string().contains("dacru"), "names the file: {err}");
}

#[test]
fn a_seed_refuses_a_node_artifact() {
	let (pool, dir) = pool("seed_node");
	let key = root(&dir);
	let node = built(&dir, "talebox", &program(109, 30_000));
	let err = seed::build(
		&pool,
		&key,
		STABLE,
		"0.9.0",
		&[NewArtifact {
			kind: Kind::Node,
			target: host_target(),
			path: node.clone(),
			name: Some("talebox".into()),
		}],
		"",
	)
	.unwrap_err();
	assert!(err.to_string().contains("own final digest"), "{err}");

	// The command line says the same sentence, before it opens a pool or
	// mints a key: there is no seed file after the refusal.
	let cli = cli::run(Cmd::Release(ReleaseCmd::Seed(ReleaseSeedArgs {
		pool: PoolArgs {
			pool: Some(dir.join("pool")),
			keys: KeyArgs::default(),
		},
		root: RootArgs::default(),
		channel: STABLE.into(),
		version: "0.9.0".into(),
		artifacts: vec![format!("node:{}:{}", host_target(), node.display())],
		notes: String::new(),
		out: Some(dir.join("seed.bin")),
		append_to: None,
	})));
	assert_eq!(cli.unwrap_err().to_string(), err.to_string());
	assert!(!dir.join("seed.bin").exists());
}

#[test]
fn a_trailer_is_how_a_seed_is_found_and_a_cut_one_is_refused() {
	let (pool, dir) = pool("seed_tail");
	let key = root(&dir);
	let bytes = seeded_dacru(&pool, &key, &dir);

	// A bare binary simply has no trailer.
	let bare = built(&dir, "bare", &program(111, 30_000));
	assert!(seed::from_tail(&bare).unwrap().is_none());

	// Appended after the linker's output, the seed is found from the tail
	// and the bytes in front of it are untouched.
	let node = built(&dir, "node", &program(113, 50_000));
	seed::append_to(&node, &bytes).unwrap();
	let whole = fs::read(&node).unwrap();
	assert_eq!(whole[..50_000], program(113, 50_000)[..]);
	let found = seed::from_tail(&node).unwrap().expect("a seed");
	assert_eq!(found.release().version, "0.9.0");
	found.verify_files().unwrap();

	// A cut container is refused, not read as a smaller seed…
	let cut = &bytes[..bytes.len() - 100];
	assert!(seed::parse(cut).is_err());
	// …and so is a trailer claiming more than the file holds.
	let mut liar = vec![0u8; 16];
	liar[..8].copy_from_slice(&1_000_000u64.to_le_bytes());
	liar[8..].copy_from_slice(seed::TRAILER_MAGIC);
	let truncated = dir.join("truncated");
	fs::write(&truncated, &liar).unwrap();
	assert!(seed::from_tail(&truncated).is_err());
}

/// The trailer is a claim, not a lie: a seed is found from the tail, and a
/// build that already carries one is truncated back to bare before the next
/// is appended — never two stacked.
///
/// The lane's half of that promise is the *sibling* cell below: no verb in
/// `scripts/` appends to the build, so this truncation is the safety net for
/// a hand and not the mechanism a publish relies on.
#[test]
fn a_seed_is_replaced_not_stacked_when_a_build_is_appended_twice() {
	let (pool, dir) = pool("seed_replace");
	let key = root(&dir);
	let first = seeded_dacru(&pool, &key, &dir);
	let bare = built(&dir, "node", &program(115, 50_000));
	seed::append_to(&bare, &first).unwrap();
	let once = fs::read(&bare).unwrap();

	// A second append of a different seed: the file grows by the second
	// seed only, and the bytes in front are still the linker's output.
	let second = seed::build(
		&pool,
		&key,
		STABLE,
		"0.9.1",
		&[NewArtifact {
			kind: Kind::Dacru,
			target: host_target(),
			path: built(&dir, "dacru2", &program(117, 41_000)),
			name: None,
		}],
		"a second seeded build",
	)
	.unwrap();
	seed::append_to(&bare, &second).unwrap();
	let twice = fs::read(&bare).unwrap();
	assert_eq!(twice[..50_000], once[..50_000]);
	assert_eq!(twice.len(), 50_000 + second.len());
	let found = seed::from_tail(&bare).unwrap().expect("a seed");
	assert_eq!(found.release().version, "0.9.1");
}

/// **The lane's shape, pinned: the seed lands on a sibling and the build is
/// an input.** `build node --seed` (`scripts/build.nu`) and `release publish`
/// (`scripts/release.nu`) copy the bare binary to `<binary>.seeded` and
/// append there — so the same bare bytes give the same seeded bytes every
/// time (a publish is idempotent), a rebuild under an existing sibling
/// replaces it rather than stacking on it, and the file `build node` left is
/// never the one that grew. A stale sibling cannot be published silently
/// either: it is overwritten from this build's bare file first.
#[test]
fn the_seed_lands_on_a_sibling_and_the_build_is_untouched() {
	let (pool, dir) = pool("seed_sibling");
	let key = root(&dir);
	let seed = seeded_dacru(&pool, &key, &dir);
	// `out/bin_node/talebox.seeded`, as the lane spells it.
	let sibling = dir.join("build/talebox.seeded");

	// Two publishes, the build rebuilt underneath the sibling each time.
	for tag in [121u64, 123] {
		let build = built(&dir, "talebox", &program(tag, 50_000));
		fs::copy(&build, &sibling).unwrap();
		seed::append_to(&sibling, &seed).unwrap();
		let whole = fs::read(&sibling).unwrap();
		assert_eq!(
			whole[..50_000],
			program(tag, 50_000)[..],
			"this build's bytes, not the one before it"
		);
		assert_eq!(whole.len(), 50_000 + seed.len(), "one seed, not two");
		assert_eq!(
			fs::read(&build).unwrap(),
			program(tag, 50_000),
			"the build is an input: seeding copied it and left it alone"
		);
		assert_eq!(
			seed::from_tail(&sibling)
				.unwrap()
				.expect("a seed")
				.release()
				.version,
			"0.9.0"
		);
	}
}

/// The one hole a root-signed, node-less release would otherwise open: its
/// bytes are public (they ride in the dist binary), so anyone could lift the
/// document out and carrier-sign a head at the sequence the next publish
/// means to take. `Provenance::Seed` is signed into the payload and refused
/// as a head, so a seed cannot land in a channel.
#[test]
fn a_seed_document_cannot_land_as_a_channel_head() {
	let (pool, dir) = pool("seed_not_a_head");
	let key = root(&dir);
	let bytes = seeded_dacru(&pool, &key, &dir);
	let seed = seed::parse(&bytes).unwrap();
	assert_eq!(seed.release().provenance, Provenance::Seed);

	// The document is genuine — root signature and all — and a stranger's
	// hand puts it where the publish would land its head.
	assert_eq!(seed.signed().verify(&key.public()), Ok(()));
	let json = seed.signed().to_json().unwrap();
	pool
		.snapshot(
			Channel::open(&pool, key.public(), STABLE)
				.unwrap()
				.dataset(),
			&json,
			&Budget::unlimited(),
		)
		.unwrap();

	let channel = Channel::open(&pool, key.public(), STABLE).unwrap();
	let err = channel.latest().unwrap_err();
	assert!(
		matches!(err, PoolError::Refused(_)) && err.to_string().contains("seed"),
		"a seed is refused as a head: {err}"
	);
	// And the same document with its provenance relabelled does not verify:
	// the label is in the bytes the root signed.
	let mut relabelled = seed.signed().clone();
	relabelled.release.provenance = Provenance::Published;
	assert!(matches!(
		relabelled.verify(&key.public()),
		Err(PoolError::Signature(_))
	));
}
