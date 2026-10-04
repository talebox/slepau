//! **The deterministic spine fixture** every progra test that holds facts
//! builds.
//!
//! [`adopt`] installs the key the box's home names (`node.k`) when there is
//! one, so a fixture that took it would sign under `agent test` and stand
//! keyless under a bare `cargo test` — and the hand-built unsigned facts the
//! second shape admits are refused by the first. These helpers give each
//! test a fixed key, install it over whatever [`adopt`] found, and sign
//! every hand-built fact with it, so a cell answers the same whatever the
//! shell exports.

use std::{collections::BTreeMap, path::Path};

use common::{
	spine::{Fact, FactKey, Proof},
	test_env::TmpDir,
};

use super::{
	DB, RepoId,
	spine::{Op, Spine, Stamped, adopt},
};

/// The seed behind every test spine's key — fixed, so a fact's proof is a
/// function of the fact and not of the shell. Nothing here needs secrecy.
const SEED: [u8; 32] = [7; 32];

/// The test key, fresh from [`SEED`] each call ([`FactKey`] is not `Clone`;
/// every call is the same key).
pub fn key() -> FactKey { FactKey::from_bytes(SEED) }

pub fn tmp(prefix: &str, test: &str) -> TmpDir { TmpDir::new(prefix, test) }

pub fn spine_at(dir: &Path) -> Spine {
	Spine::open(&dir.join("progra.spine.redb")).unwrap()
}

/// A fresh box: an empty savefile imported into its own spine, with the test
/// key installed over whatever [`adopt`] read from the environment.
pub fn adopted(dir: &Path) -> DB {
	let mut db = DB::default();
	adopt_signed(&mut db, spine_at(dir));
	db
}

/// [`adopt`], then the test key over the environment's: the fixture's own
/// facts are signed with it, so the shell's key must not stand.
pub fn adopt_signed(db: &mut DB, spine: Spine) {
	adopt(db, spine);
	db.spine()
		.expect("adopt attaches the spine")
		.sign_facts_with(key());
}

/// One push fact for an existing repo, unsigned — [`signed`] is the shape a
/// signing spine admits.
pub fn pushed(id: RepoId, author: &str, counter: u64, bundle: &str) -> Fact<Stamped> {
	Fact::new(
		author,
		Stamped::new(counter, Op::RepoPushed {
			id,
			refs: BTreeMap::new(),
			bundle: bundle.into(),
			media: format!("media-{bundle}"),
			base: None,
		}),
	)
}

/// The fact with `key`'s proof attached — the producing call a signing spine
/// makes, and the proof it checks on the way back in.
pub fn signed(fact: Fact<Stamped>, key: &FactKey) -> Fact<Stamped> {
	let proof = Proof::sign(key, &fact.author, &fact.op).unwrap();
	fact.with_proof(proof)
}
