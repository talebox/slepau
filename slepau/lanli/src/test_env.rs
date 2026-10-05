//! The session path's fixture: a box key and the one-box record that names
//! it, for the tests that drive lanli's real doors with a member's cookie.
//!
//! Sessions are box-signed ([`auth::session`]; the shared-key path is gone —
//! `docs/replication.md`, "Identity under replication"): the token carries
//! `iss = <box>` and the record in force supplies the key. A test process
//! has neither, so this mints both the way `auth::test_env` does — auth's is
//! `pub(crate)`, so a neighbouring crate restates it here.
//!
//! One home per test process, and everything lands in it: the token keys
//! (`public.k`, `secret.k`), the node key (`node.k`), the root key
//! (`root.pub`) and the signed record at `<home>/pool/fed/doc.json`.
//! [`crate::test_keys`] and this share that home, so the two fixtures
//! cannot disagree about where the box lives.
//!
//! **The record rides the plane, not the disk reader.**
//! [`auth::session::doc_in_force`]'s disk fallback is a `OnceLock`, and
//! libtest runs a module's cells in parallel — so a fixture that only wrote
//! the record to disk could lose the race to a thread that cached "no
//! record" for the rest of the process.
//! [`auth::session::doc_in_force`] reads `Plane::current()` first, and this
//! is the only lanli test that installs one; the one binary's conn tests
//! make the same choice for the same reason.

use std::sync::{Arc, Once};

use auth::{
	ends,
	session::Signer,
	user::{Role, User},
};
use common::{
	federation::{Doc, Fed},
	node::Plane,
	wire::WireHandle,
};

/// The seed behind this process's test box key. Fixed rather than random so
/// a fixture can name the box without carrying it around; nothing here needs
/// an unpredictable key. The same value `auth::test_env` uses.
pub const NODE_SEED: [u8; 32] = [0x42; 32];

static ONCE: Once = Once::new();

/// Writes the node key, the root key and the signed one-box record, installs
/// the record on the process's plane, and pins
/// [`auth::session::doc_in_force`] to it.
///
/// Must run before the first cookie-bearing request: `doc_in_force`'s disk
/// fallback is a `OnceLock`, and a thread that got there first would cache
/// "no record" for the rest of the process (the plane is read first either
/// way).
pub fn init() {
	ONCE.call_once(|| {
		// The home first, emptied: every path below is that home plus a
		// name, and `test_keys` writes its pair into the same one.
		common::test_env::own_home();
		crate::test_keys();

		// The box's own half: the node key every session is signed with and
		// the record that names it. The `Fed` sign is the production write.
		std::fs::write(common::home::file("node.k"), NODE_SEED).unwrap();
		let root = pool::release::RootKey::mint();
		std::fs::write(common::home::file("root.pub"), root.public()).unwrap();
		let node_pk = node_public();
		// The record's pool is the home's own, which is where
		// `doc_in_force`'s disk fallback and the watermark read it from:
		// a fresh home holds no revocation, so no mark can refuse the
		// token this fixture mints.
		let fed = Fed::open(&common::home::pool(), root.public()).unwrap();
		fed
			.sign(
				&root,
				&Doc::bootstrap_at(&Doc::node_name(&node_pk), node_pk, "test", vec![
					"http://test.local:4000".into(),
				]),
			)
			.unwrap();

		// The reader's first stop (`auth::session::doc_in_force`'s plane
		// half), and the only install in this test binary.
		Plane::install(Plane::new(WireHandle::new(), Some(Arc::new(fed))));
		assert!(
			auth::session::doc_in_force().is_some(),
			"the test record has to be the one `session::resolve` reads"
		);
	});
}

/// The public half of this process's test box key — what the record names.
fn node_public() -> [u8; 32] { common::wire::WireKey::from_bytes(NODE_SEED).public() }

/// This box's signer: the same key [`auth::session::Signer::open`] builds
/// from a node key and the record [`init`] installed.
pub fn signer() -> Signer {
	init();
	Signer::from_seed(Doc::node_name(&node_public()), NODE_SEED)
		.expect("a fixed 32-byte seed is a valid Ed25519 secret")
}

/// A member's session token, exactly what a login mints: box-signed under
/// `talebox-session-v1` with `iss` this box's name in the record, `aud` the
/// literal `talebox`, and the usual `iat`/`exp` — [`ends::mint_with`] is the
/// public mint path for tests and the matrix cell.
pub fn token(user: &str) -> String {
	let signer = signer();
	let user = User::new(user, "lanli test pass")
		.expect("a fixture username and password the doors already use");
	ends::mint_with(
		&user,
		&Default::default(),
		Role::Member,
		3600,
		Some(&signer),
	)
	.expect("this process's record names its key")
	.token
}
