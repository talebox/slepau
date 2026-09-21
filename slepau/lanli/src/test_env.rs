//! The session path's fixture: a box key and the one-box record that names
//! it, for the tests that drive lanli's real doors with a member's cookie.
//!
//! Sessions are box-signed ([`auth::session`]; the shared-key path is gone —
//! `docs/replication.md`, "Identity under replication"): the token carries
//! `iss = <box>` and the record in force supplies the key. A test process
//! has neither, so this mints both the way `auth::test_env` does — auth's is
//! `pub(crate)`, so a neighbouring crate restates it here.
//!
//! One scratch dir per test process under the repo's `.tmp/` (gitignored),
//! keyed and swept by [`common::test_env::process_dir`]: the token keys, the
//! node key, the root key and the signed record at `<dir>/pool/fed/doc.json`.
//! [`crate::test_keys`] and this share the tag, so they share the folder.
//!
//! **The record rides the plane, not the disk reader.** `common::knobs`
//! latches `common::utils::POOL_FOLDER` to its default the moment a pass or
//! sweep test asks for a setting, and libtest runs modules in parallel — so
//! a fixture that pointed the disk reader's environment at its scratch dir
//! loses that race as often as not. [`auth::session::doc_in_force`] reads
//! `Plane::current()` first, and this is the only lanli test that installs
//! one; the one binary's conn tests make the same choice for the same
//! reason.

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
		crate::test_keys();
		let dir = crate::test_keys_dir();

		// The box's own half: the node key every session is signed with and
		// the record that names it. The `Fed` sign is the production write.
		let node = dir.join("node.k");
		std::fs::write(&node, NODE_SEED).unwrap();
		let root = pool::release::RootKey::mint();
		std::fs::write(dir.join("root.pub"), root.public()).unwrap();
		let pool_root = dir.join("pool");
		let node_pk = node_public();
		let fed = Fed::open(&pool_root, root.public()).unwrap();
		fed
			.sign(
				&root,
				&Doc::bootstrap_at(&Doc::node_name(&node_pk), node_pk, "test", vec![
					"http://test.local:4000".into(),
				]),
			)
			.unwrap();

		// The watermark `auth::session::resolve` checks (`revoke::accepts`):
		// without this it reads the dev box's real `keys/revoked.json`, where
		// a mark somebody left on `anna` would refuse the token just minted.
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("REVOKED_PATH", dir.join("revoked.json")) };
		// `common::knobs`' state cache, which otherwise lands as
		// `knobs.state.json` beside whatever directory the test binary runs in.
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("KNOBS_STATE_PATH", dir.join("knobs.state.json")) };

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
