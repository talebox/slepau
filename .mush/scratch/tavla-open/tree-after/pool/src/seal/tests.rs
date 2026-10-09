//! The family key on the road: sealed to one node, opened by that node and
//! nobody else, and taken into a pool exactly once.

use std::{fs, path::Path};

use super::*;
use crate::{Installed, Pool, PoolError, head::NodeKey, retired_key_path, tests::TmpDir};

fn tmp(test: &str) -> TmpDir { TmpDir::new("pool_seal", test) }

/// A pool of its own under `dir/<name>`, keys beside it — one box.
fn pool(dir: &Path, name: &str) -> Pool {
	let keys = dir.join(name);
	Pool::open_at(
		keys.join("pool"),
		&keys.join("family.k"),
		&keys.join("node.k"),
	)
	.unwrap()
}

fn node(dir: &Path, name: &str) -> NodeKey {
	NodeKey::load(&dir.join(name).join("node.k"))
		.unwrap()
		.expect("the pool minted it")
}

#[test]
fn a_key_sealed_to_a_node_opens_only_there_and_only_as_bound() {
	let dir = tmp("only_there");
	let (north, south) = (pool(&dir, "north"), pool(&dir, "south"));
	// Minted only for the key the next check unseals with.
	let _east = pool(&dir, "east");
	let aad = b"north -> south @ 2";
	let sealed = north.family_key_for(&south.node_public(), aad).unwrap();

	// The right box, the right binding.
	let opened = FamilyKey::unseal_for(&node(&dir, "south"), &sealed, aad).unwrap();
	assert_eq!(
		opened.id(),
		north.family_key_id(),
		"the key that arrived is north's"
	);

	// Another box's node key does not open it.
	assert!(matches!(
		FamilyKey::unseal_for(&node(&dir, "east"), &sealed, aad),
		Err(PoolError::Seal(_))
	));
	// The right box under another binding does not either — re-addressed
	// or re-attributed in flight, the tag refuses.
	assert!(matches!(
		FamilyKey::unseal_for(&node(&dir, "south"), &sealed, b"east -> south @ 2"),
		Err(PoolError::Seal(_))
	));
	// Nor any single bent byte, anywhere in the envelope.
	for i in 0..sealed.len() {
		let mut bent = sealed.clone();
		bent[i] ^= 0x40;
		assert!(
			FamilyKey::unseal_for(&node(&dir, "south"), &bent, aad).is_err(),
			"byte {i} bent and it still opened"
		);
	}
	// A layout from the future is named as such, not guessed at.
	let mut future = sealed.clone();
	future[0] = KEY_SEAL_FORMAT + 1;
	assert!(matches!(
		FamilyKey::unseal_for(&node(&dir, "south"), &future, aad),
		Err(PoolError::FromTheFuture { .. })
	));
}

/// The pool side of delivery: a joiner boots on a key it minted and seals
/// its first empty snapshots under it, then the household's arrives. It
/// goes in force — on disk and in memory — and the minted one is retired
/// beside it, never deleted, so the earlier blobs still read.
#[test]
fn a_pool_takes_the_households_key_once_and_retires_its_own() {
	let dir = tmp("takes");
	let (north, south) = (pool(&dir, "north"), pool(&dir, "south"));
	let minted = fs::read(dir.join("south/family.k")).unwrap();
	let aad = b"north -> south @ 2";
	let before = south.put_sealed(b"sealed before the key landed").unwrap();

	let sealed = north.family_key_for(&south.node_public(), aad).unwrap();
	assert_eq!(
		south.take_family_key(&sealed, aad).unwrap(),
		Installed::Replaced
	);

	// In force on disk: north's, byte for byte, and a secret's mode.
	let now = fs::read(dir.join("south/family.k")).unwrap();
	assert_eq!(now, fs::read(dir.join("north/family.k")).unwrap());
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		let mode = fs::metadata(dir.join("south/family.k"))
			.unwrap()
			.permissions()
			.mode();
		assert_eq!(mode & 0o777, 0o600, "{mode:o}");
	}
	// In force in memory: what south seals now, north reads.
	assert_eq!(south.family_key_id(), north.family_key_id());
	let after = south
		.put_sealed(b"sealed under the household's key")
		.unwrap();
	let bytes = south.store().get(&after).unwrap();
	assert_eq!(
		north.store().put(&bytes).unwrap(),
		after,
		"same key, same address"
	);
	assert_eq!(
		north.get_sealed(&after).unwrap(),
		b"sealed under the household's key"
	);

	// Retired, not deleted — and still unsealing, here and after a reopen.
	let retired = retired_key_path(&dir.join("south/family.k"));
	assert_eq!(fs::read(&retired).unwrap(), minted);
	assert_eq!(
		south.get_sealed(&before).unwrap(),
		b"sealed before the key landed"
	);
	drop(south);
	let south = pool(&dir, "south");
	assert_eq!(
		south.family_key_id(),
		north.family_key_id(),
		"the household's key survives a reopen"
	);
	assert_eq!(
		south.get_sealed(&before).unwrap(),
		b"sealed before the key landed"
	);

	// The same key again is nothing…
	let again = north.family_key_for(&south.node_public(), aad).unwrap();
	assert_eq!(south.take_family_key(&again, aad).unwrap(), Installed::Held);
	// …and a *different* one is refused, out loud, with the files untouched.
	let east = pool(&dir, "east");
	let other = east.family_key_for(&south.node_public(), aad).unwrap();
	let err = south.take_family_key(&other, aad).unwrap_err();
	assert!(matches!(err, PoolError::Refused(_)), "{err}");
	assert!(
		err.to_string().contains("start it fresh"),
		"the refusal says what to do: {err}"
	);
	assert_eq!(fs::read(dir.join("south/family.k")).unwrap(), now);
	assert_eq!(fs::read(&retired).unwrap(), minted);
	assert_eq!(south.family_key_id(), north.family_key_id());
}

#[test]
fn a_key_id_names_the_key_without_saying_it() {
	let a = FamilyKey::from_bytes([1u8; 32]);
	let b = FamilyKey::from_bytes([2u8; 32]);
	assert_eq!(a.id(), FamilyKey::from_bytes([1u8; 32]).id(), "stable");
	assert_ne!(a.id(), b.id(), "distinct");
	assert_ne!(a.id(), [1u8; 32], "not the key");
	assert_ne!(
		&a.id()[..],
		blake3::hash(&[1u8; 32]).as_bytes(),
		"not a plain hash of it either"
	);
}

/// The swap is two writes, the retired key first. A crash between them
/// leaves the retired file holding the very key still in force — a swap
/// that never finished, not one that did — and the household's key has to
/// land at the next offer instead of being refused as a re-key for good.
#[test]
fn a_swap_that_died_between_its_two_writes_still_takes_the_households_key() {
	let dir = tmp("torn_swap");
	let (north, south) = (pool(&dir, "north"), pool(&dir, "south"));
	let minted = fs::read(dir.join("south/family.k")).unwrap();
	let retired = retired_key_path(&dir.join("south/family.k"));
	// The first write landed; the process died before the second.
	fs::write(&retired, &minted).unwrap();
	drop(south);
	let south = pool(&dir, "south");
	assert_ne!(south.family_key_id(), north.family_key_id());

	let aad = b"north -> south @ 2";
	let sealed = north.family_key_for(&south.node_public(), aad).unwrap();
	assert_eq!(
		south.take_family_key(&sealed, aad).unwrap(),
		Installed::Replaced,
		"a swap that never finished is finished, not refused"
	);
	assert_eq!(
		fs::read(dir.join("south/family.k")).unwrap(),
		fs::read(dir.join("north/family.k")).unwrap()
	);
	assert_eq!(
		fs::read(&retired).unwrap(),
		minted,
		"the minted key is still the one retired"
	);
	assert_eq!(south.family_key_id(), north.family_key_id());

	// …and now that it did finish, a different key is refused as before.
	let east = pool(&dir, "east");
	let other = east.family_key_for(&south.node_public(), aad).unwrap();
	assert!(matches!(
		south.take_family_key(&other, aad),
		Err(PoolError::Refused(_))
	));
	assert_eq!(south.family_key_id(), north.family_key_id());
}
