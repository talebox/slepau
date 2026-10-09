//! Escrow object #0 — the ceremony, without the paper.

use std::fs;

use crate::{
	Budget, Pool, PoolError,
	escrow::{
		ARGON2_M_COST_KIB, ARGON2_P_COST, ARGON2_T_COST, DICEWARE_WORDS, ENTROPY_FLOOR_BITS,
		ESCROW_DATASET, ESCROW_FILE, ESCROW_FORMAT, Escrow, Kdf, Secrets, argon2_light,
		entropy_bits, escrow_open, escrow_seal_with, generate_passphrase,
		generate_passphrase_words, wordlist_len,
	},
	exit::{ExportOptions, export, verify},
	tests::TmpDir,
};

/// Argon2id with the shipped parameters costs about a second *per call*, so
/// the tests use the cheapest legal ones. The real numbers are pinned by
/// `hostile_parameters_are_pinned` and exercised by the CLI walkthrough,
/// which is where a wall-clock second is a feature rather than a tax.
fn cheap() -> Kdf {
	Kdf {
		m_cost_kib: 8,
		t_cost: 1,
		..Kdf::hostile()
	}
}

/// A throwaway workspace, one per test. Removes itself unless the test
/// failed — see [`TmpDir`].
fn tmp(test: &str) -> TmpDir { TmpDir::new("escrow", test) }

/// The keyring a chapter-2 family actually has, plus the two secrets
/// workstream E adds — the escrow object has to carry more than two.
fn keyring() -> Secrets {
	let mut secrets = Secrets::new();
	secrets.insert("secret.k", vec![1u8; 64]).unwrap();
	secrets.insert("family.k", vec![2u8; 32]).unwrap();
	secrets.insert("node.k", vec![3u8; 32]).unwrap();
	secrets
}

#[test]
fn escrow_round_trips_with_the_generated_passphrase() {
	let secrets = keyring();
	let (escrow, passphrase) =
		escrow_seal_with(&secrets, &cheap(), DICEWARE_WORDS).unwrap();

	assert_eq!(escrow.format, ESCROW_FORMAT);
	assert_eq!(escrow.names, vec!["family.k", "node.k", "secret.k"]);
	assert!(!escrow.body.is_empty());

	// The envelope is public by design; the contents are not in it
	let json = String::from_utf8(escrow.to_json().unwrap()).unwrap();
	assert!(json.contains("argon2id"), "{json}");
	assert!(
		json.contains("family.k"),
		"the envelope names what it holds"
	);
	assert!(!json.contains(&"01".repeat(64)), "…and never the bytes");
	assert!(!json.contains(passphrase.as_str()));

	assert_eq!(escrow_open(&escrow, passphrase.as_str()).unwrap(), secrets);
	// Retyped off a card: extra spaces, a stray capital
	let sloppy = format!("  {}  ", passphrase.as_str().to_uppercase());
	assert_eq!(escrow.open(&sloppy).unwrap(), secrets);

	// …and it survives the trip through JSON that an archive puts it on
	let reread = Escrow::from_json(&escrow.to_json().unwrap()).unwrap();
	assert_eq!(reread, escrow);
	assert_eq!(reread.open(passphrase.as_str()).unwrap(), secrets);
}

#[test]
fn a_wrong_passphrase_fails_cleanly() {
	let (escrow, passphrase) =
		escrow_seal_with(&keyring(), &cheap(), DICEWARE_WORDS).unwrap();

	for wrong in [
		"hunter2",
		"",
		&format!("{} extra", passphrase.as_str()),
		&passphrase.as_str().replace(' ', "-"),
	] {
		assert_eq!(
			escrow.open(wrong),
			Err(PoolError::Seal(
				"Wrong recovery passphrase (or a tampered object)"
			)),
			"'{wrong}' should be refused, not panic"
		);
	}

	// Rewriting the KDF to make guessing cheap gets nowhere: the parameters
	// feed the key *and* are the AEAD's associated data.
	let mut weakened = escrow.clone();
	weakened.kdf.m_cost_kib = 16;
	weakened.kdf.t_cost = 2;
	assert!(weakened.open(passphrase.as_str()).is_err());

	// And so is the ciphertext itself
	let mut torn = escrow.clone();
	*torn.body.last_mut().unwrap() ^= 1;
	assert!(torn.open(passphrase.as_str()).is_err());
}

#[test]
fn the_generated_passphrase_carries_at_least_128_bits() {
	assert_eq!(wordlist_len(), 7776, "the EFF long list");
	assert!(
		(entropy_bits(1) - 12.9248).abs() < 0.001,
		"{} bits per word",
		entropy_bits(1)
	);

	let passphrase = generate_passphrase().unwrap();
	assert_eq!(passphrase.words(), DICEWARE_WORDS);
	assert!(
		passphrase.entropy_bits() >= ENTROPY_FLOOR_BITS,
		"{} bits is under the floor",
		passphrase.entropy_bits()
	);
	assert!(passphrase.entropy_bits() >= 129.0);

	// It reads like words, off a card, with spaces
	let words: Vec<&str> = passphrase.as_str().split(' ').collect();
	assert_eq!(words.len(), DICEWARE_WORDS);
	assert!(words.iter().all(|w| !w.is_empty()));
	assert!(
		passphrase
			.as_str()
			.chars()
			.all(|c| c.is_ascii_lowercase() || c == ' ' || c == '-')
	);

	// Generated, not invented — two of them are never the same
	assert_ne!(
		generate_passphrase().unwrap().as_str(),
		generate_passphrase().unwrap().as_str()
	);

	// The floor is enforced in the API, not left to the caller
	assert!(generate_passphrase_words(9).is_err(), "9 words is 116 bits");
	assert!(generate_passphrase_words(0).is_err());
	assert!(generate_passphrase_words(10).is_ok());
	assert!(escrow_seal_with(&keyring(), &cheap(), 9).is_err());

	// A secret never prints itself
	assert_eq!(
		format!("{passphrase:?}"),
		"<passphrase, 10 words, redacted>"
	);
	assert_eq!(
		format!("{:?}", keyring().get("family.k").unwrap()),
		"<32 secret bytes>"
	);
}

#[test]
fn hostile_parameters_are_pinned() {
	// Moving these is a deliberate edit here. They ride *inside* every
	// object, so raising them never orphans an old kit.
	assert_eq!(
		(ARGON2_M_COST_KIB, ARGON2_T_COST, ARGON2_P_COST),
		(256 * 1024, 8, 1)
	);
	let kdf = Kdf::hostile();
	assert_eq!(kdf.algorithm, "argon2id");
	assert_eq!(kdf.version, 0x13);
	assert_eq!(kdf.to_string(), "argon2id v0x13, m=262144 KiB, t=8, p=1");

	// And what a *new* kit is actually sealed with, which is the number that
	// matters: `ARGON2_LIGHT` is a test knob, so an environment that hasn't
	// set it — every environment that ships — must still get these.
	assert!(!argon2_light(), "nothing shipped may set ARGON2_LIGHT");
	assert_eq!(Kdf::sealing(), Kdf::hostile());
}

#[test]
fn argon2_parameters_round_trip_through_the_object() {
	let odd = Kdf {
		m_cost_kib: 32,
		t_cost: 2,
		p_cost: 1,
		..Kdf::hostile()
	};
	let (escrow, passphrase) = escrow_seal_with(&keyring(), &odd, DICEWARE_WORDS).unwrap();
	assert_eq!(escrow.kdf, odd);

	// A future binary reads the parameters out of the object it is opening,
	// so an old kit still opens after the defaults are raised.
	let reread = Escrow::from_json(&escrow.to_json().unwrap()).unwrap();
	assert_eq!(reread.kdf, odd);
	assert_ne!(reread.kdf, Kdf::hostile());
	assert!(reread.open(passphrase.as_str()).is_ok());

	// An algorithm or a version this build doesn't know is refused, never
	// guessed at
	let mut alien = escrow.clone();
	alien.kdf.algorithm = "scrypt".into();
	assert!(matches!(
		alien.open(passphrase.as_str()),
		Err(PoolError::Format(_))
	));
	let mut future = escrow.clone();
	future.kdf.version = 0x99;
	assert!(matches!(
		future.open(passphrase.as_str()),
		Err(PoolError::FromTheFuture { .. })
	));
	let mut ahead = escrow;
	ahead.format = ESCROW_FORMAT + 1;
	assert!(matches!(
		ahead.open(passphrase.as_str()),
		Err(PoolError::FromTheFuture { .. })
	));
}

#[test]
fn a_named_secret_map_carries_more_than_two() {
	// Workstream E's release lane joins the kit by name, not by a new field
	let mut secrets = keyring();
	secrets.insert("release.k", vec![4u8; 64]).unwrap();
	secrets
		.insert("apk-release.jks", b"a java keystore, pretend".to_vec())
		.unwrap();
	assert_eq!(secrets.len(), 5);

	let (escrow, passphrase) =
		escrow_seal_with(&secrets, &cheap(), DICEWARE_WORDS).unwrap();
	assert_eq!(escrow.names, vec![
		"apk-release.jks",
		"family.k",
		"node.k",
		"release.k",
		"secret.k"
	]);

	let opened = escrow.open(passphrase.as_str()).unwrap();
	assert_eq!(opened, secrets);
	assert_eq!(
		opened.get("apk-release.jks").unwrap().as_slice(),
		b"a java keystore, pretend"
	);
	assert_eq!(opened.get("secret.k").unwrap().len(), 64);

	// Names are filenames, so opening the kit reconstitutes `keys/`
	let dir = tmp("named");
	let written = opened.write_into(&dir.join("keys")).unwrap();
	assert_eq!(written.len(), 5);
	assert_eq!(fs::read(dir.join("keys/family.k")).unwrap(), vec![2u8; 32]);
	assert_eq!(
		fs::read(dir.join("keys/apk-release.jks")).unwrap(),
		b"a java keystore, pretend"
	);
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		let mode = fs::metadata(dir.join("keys/secret.k"))
			.unwrap()
			.permissions()
			.mode();
		assert_eq!(mode & 0o777, 0o600, "owner-only, like every other key");
	}

	// A name that is a path is not a name
	for hostile in ["../secret.k", "keys/family.k", "", "..", "a\\b"] {
		assert!(
			Secrets::new().insert(hostile, vec![0]).is_err(),
			"'{hostile}' should not be a secret name"
		);
	}
	assert!(escrow_seal_with(&Secrets::new(), &cheap(), DICEWARE_WORDS).is_err());
}

#[test]
fn opening_a_kit_never_clobbers_live_keys() {
	let dir = tmp("clobber");
	let keys = dir.join("keys");
	let secrets = keyring();
	secrets.write_into(&keys).unwrap();

	// Identical bytes: a quiet no-op, not a refusal and not a rewrite
	let written = secrets.write_into(&keys).unwrap();
	assert_eq!(written.len(), 3);
	assert_eq!(fs::read(keys.join("family.k")).unwrap(), vec![2u8; 32]);

	// A live key with different bytes: refused, named, and nothing written —
	// opening an old household's kit over `keys/` must not eat `family.k`,
	// because every blob sealed under the live key dies with it.
	fs::write(keys.join("family.k"), vec![9u8; 32]).unwrap();
	let err = secrets.write_into(&keys).unwrap_err();
	assert!(matches!(err, PoolError::Refused(_)), "{err}");
	assert!(
		err.to_string().contains("family.k"),
		"names the file: {err}"
	);
	assert!(
		err.to_string().contains("--force"),
		"says the override: {err}"
	);
	assert_eq!(
		fs::read(keys.join("family.k")).unwrap(),
		vec![9u8; 32],
		"a refusal writes nothing at all"
	);

	// `--force` is the deliberate override
	secrets.overwrite_into(&keys).unwrap();
	assert_eq!(fs::read(keys.join("family.k")).unwrap(), vec![2u8; 32]);
}

/// **The guard survives an unreadable live key.** A `family.k` that errors
/// on read (permissions after a sudo'd restore) is a live key it can't
/// compare against, not an absent one — refusing is the only answer that
/// can't eat the estate.
#[cfg(unix)]
#[test]
fn an_unreadable_live_key_is_still_guarded() {
	use std::os::unix::fs::PermissionsExt;
	let dir = tmp("unreadable_live");
	let keys = dir.join("keys");
	let secrets = keyring();
	secrets.write_into(&keys).unwrap();
	let live = keys.join("family.k");
	fs::write(&live, vec![9u8; 32]).unwrap();
	fs::set_permissions(&live, fs::Permissions::from_mode(0o000)).unwrap();
	if fs::read(&live).is_ok() {
		return; // root reads through permission bits; nothing to pin here
	}
	let err = secrets.write_into(&keys).unwrap_err();
	assert!(matches!(err, PoolError::Io(_)), "{err}");
	fs::set_permissions(&live, fs::Permissions::from_mode(0o600)).unwrap();
	assert_eq!(
		fs::read(&live).unwrap(),
		vec![9u8; 32],
		"nothing was written over it"
	);
}

#[test]
fn a_tampered_label_is_caught_on_open() {
	// The name list is the envelope's public label, outside the AEAD — the
	// one thing a tamperer can rewrite without tripping the tag.
	let (mut escrow, passphrase) =
		escrow_seal_with(&keyring(), &cheap(), DICEWARE_WORDS).unwrap();
	escrow.names = vec!["nothing-useful.txt".into()];
	let err = escrow.open(passphrase.as_str()).unwrap_err();
	assert!(matches!(err, PoolError::Refused(_)), "{err}");
	assert!(err.to_string().contains("label"), "{err}");

	// An emptied label — "nothing useful in here" — is the same lie
	let (mut escrow, passphrase) =
		escrow_seal_with(&keyring(), &cheap(), DICEWARE_WORDS).unwrap();
	escrow.names.clear();
	assert!(matches!(
		escrow.open(passphrase.as_str()),
		Err(PoolError::Refused(_))
	));
}

#[test]
fn an_inflated_kdf_is_refused_before_any_memory_is_spent() {
	// ~256 GiB of declared m_cost would OOM or stall the recovery box before
	// any authenticity check could run. Refused on sight instead.
	let (mut inflated, passphrase) =
		escrow_seal_with(&keyring(), &cheap(), DICEWARE_WORDS).unwrap();
	inflated.kdf.m_cost_kib = 256 * 1024 * 1024;
	let start = std::time::Instant::now();
	let err = inflated.open(passphrase.as_str()).unwrap_err();
	assert!(matches!(err, PoolError::Refused(_)), "{err}");
	assert!(err.to_string().contains("tampered"), "{err}");
	assert!(
		start.elapsed() < std::time::Duration::from_secs(1),
		"the refusal must come before deriving anything"
	);

	let mut stalled = escrow_seal_with(&keyring(), &cheap(), DICEWARE_WORDS)
		.unwrap()
		.0;
	stalled.kdf.t_cost = u32::MAX;
	assert!(matches!(
		stalled.open("whatever"),
		Err(PoolError::Refused(_))
	));

	// The headroom is generous on purpose: a real future raise fits under it
	Kdf::hostile().check_cost().unwrap();
	Kdf {
		m_cost_kib: ARGON2_M_COST_KIB * 8,
		..Kdf::hostile()
	}
	.check_cost()
	.unwrap();
}

#[test]
fn an_unreadable_escrow_object_is_reported_never_denied() {
	let dir = tmp("unreadable");
	let pool = Pool::open_at(
		dir.join("pool"),
		&dir.join("keys/family.k"),
		&dir.join("keys/node.k"),
	)
	.unwrap();
	pool
		.snapshot("chunk", b"a graph", &Budget::unlimited())
		.unwrap();
	// Something landed in the escrow dataset that isn't an envelope
	pool
		.snapshot(ESCROW_DATASET, b"not an envelope", &Budget::unlimited())
		.unwrap();

	let report = export(&pool, &ExportOptions {
		out: dir.join("family.tale"),
		..Default::default()
	})
	.unwrap();
	assert!(!report.escrow);
	assert!(report.escrow_problem.is_some(), "{report}");

	// "none — run `escrow seal`" here would send somebody off to mint a new
	// kit and invalidate the card in their safe. Say what is true instead.
	let text = report.to_string();
	assert!(text.contains("can't be read"), "{text}");
	assert!(!text.contains("run `escrow seal`"), "{text}");
}

#[test]
fn the_escrow_object_hangs_from_a_head_and_lands_in_exports() {
	let dir = tmp("in_pool");
	let pool = Pool::open_at(
		dir.join("pool"),
		&dir.join("keys/family.k"),
		&dir.join("keys/node.k"),
	)
	.unwrap();
	pool
		.snapshot("chunk", b"a graph", &Budget::unlimited())
		.unwrap();

	let (escrow, passphrase) =
		escrow_seal_with(&keyring(), &cheap(), DICEWARE_WORDS).unwrap();
	let head = pool.escrow_put(&escrow).unwrap();
	assert_eq!(head.head.dataset, ESCROW_DATASET);
	assert_eq!(pool.escrow_get().unwrap(), Some(escrow.clone()));

	// It is reachable from a head, so the sweep marks it and never takes it
	let marked = pool.blobs_of(&head).unwrap();
	let result = pool
		.gc(&crate::Policy::default(), crate::SECS_IN_DAY)
		.unwrap();
	assert_eq!(result.skipped, None);
	assert_eq!(result.swept, 0);
	for address in &marked {
		assert!(pool.store().has(address), "{address} is object #0");
	}
	assert_eq!(pool.escrow_get().unwrap(), Some(escrow.clone()));

	// And it rides every export — twice: as a dataset like any other, and
	// in the clear at the root, because the family key is *inside* it.
	let kit = dir.join("family.tale");
	let report = export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();
	assert!(report.escrow);
	assert!(report.datasets.iter().any(|d| d.dataset == ESCROW_DATASET));
	assert!(report.to_string().contains("escrow object #0: packed"));

	// The copy a recovery opens needs no key of any kind — only the paper
	let from_kit = Escrow::read(&kit.join(ESCROW_FILE)).unwrap();
	assert_eq!(from_kit, escrow);
	assert_eq!(from_kit.open(passphrase.as_str()).unwrap(), keyring());

	// …and a keyless verify says what it is holding for you
	let verified = verify(&kit).unwrap();
	assert!(verified.ok, "{verified}");
	let summary = verified.escrow.clone().expect("the kit carries object #0");
	assert_eq!(summary.names, vec!["family.k", "node.k", "secret.k"]);
	assert!(verified.to_string().contains("escrow object #0"));
	assert!(verified.to_string().contains("family.k"));
}
