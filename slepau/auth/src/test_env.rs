//! One home per test process for everything this crate reads off disk: the
//! service-token keypair, the box's own node key and record, the revocation
//! watermark, the settings, and the two registries a device enrolment
//! publishes — who owns which key, and which endpoint wakes whom.
//!
//! Tests never touch the repo's `keys/`, never need a running stack, and
//! never revoke each other's users.
//!
//! The record is the session path's CA ([`crate::session`]): [`init`]
//! mints one root key, one node key ([`NODE_SEED`]) and a one-box doc
//! naming the node, signed and installed at `<home>/pool/fed/doc.json` —
//! where [`crate::session::Signer::open`], [`crate::ends::mint`] and
//! [`crate::validate::authenticate`] read it. One box, one key, one record,
//! for the whole process.

use std::sync::{
	Arc, Mutex, MutexGuard, Once, RwLock, RwLockReadGuard, RwLockWriteGuard,
};

use common::{
	federation::{Doc, Fed},
	utils::{LockRecover, MutexRecover},
};

/// The seed behind this process's test box key. Fixed rather than random so
/// a fixture can name the box's key without carrying it around; nothing here
/// needs an unpredictable key.
pub const NODE_SEED: [u8; 32] = [0x42; 32];

static ONCE: Once = Once::new();
static REVOKED: RwLock<()> = RwLock::new(());
static DEVICES: Mutex<()> = Mutex::new(());
static KNOBS: Mutex<()> = Mutex::new(());

/// Takes this process's own home ([`common::test_env::own_home`]) and fills
/// it: a freshly generated token keypair at `public.k`/`secret.k`, the node
/// key at `node.k`, the record at `pool/fed/doc.json`, and the activity log
/// under `vreji/`.
///
/// **The home is a test's filesystem, and one name is what makes it.** It
/// used to set `DB_PATH_LOG` alone, in a process that read a dozen per-path
/// names; now the home holds the log, the spines, the pool, the keys, the
/// registries and the settings, which is what a real box does and what a
/// test should be exercising. No other path name is set.
///
/// The log belongs *here*, in the bootstrap every test goes through,
/// rather than in the one test that reads records back: auth's handlers
/// log on every path, and whichever of them ran first decided where the
/// records went. When that was the dev database — a folder nothing
/// empties — a test asserting on a record passed on the *previous* run's
/// copy of it, which is exactly how a missing `auth_revoke` write stayed
/// green.
///
/// Must run before anything dereferences [`KP`](crate::validate::KP) or
/// [`revoked_path`](crate::revoke::revoked_path); every test that mints or
/// revokes does.
///
/// The home has to outlive every test in the process — those readers hold
/// their paths whenever they are first touched, and there is no scope to
/// hang a drop guard on — so [`common::test_env::own_home`] owns it: one
/// folder per binary and process under the repo's `.tmp/test_log/`, emptied
/// once per process and swept
/// ([`common::test_env::process_dir`]) after the process that owned it is
/// gone.
///
/// One home per *process*, not one fixed path, because `cargo nextest` gives
/// every test its own process (docs/testing.md): under a fixed
/// `.tmp/test_auth_keys` each process's `init` emptied the folder while the
/// others were mid-test — the suite was 184 tests of key-not-found until
/// this moved. A failed run's keys survive until the next run of this suite
/// sweeps them, which is after a human has had their look.
pub fn init() {
	ONCE.call_once(|| {
		use pasetors::{
			keys::{AsymmetricKeyPair, Generate},
			version4::V4,
		};

		// The home first, emptied: every name below is a file in it, and
		// `own_home` is the one call that makes it this process's own.
		common::test_env::own_home();

		let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
		std::fs::write(common::home::file("public.k"), kp.public.as_bytes()).unwrap();
		std::fs::write(common::home::file("secret.k"), kp.secret.as_bytes()).unwrap();

		// The box's own half: a node key and the record that names it. A
		// session is minted by `Signer::open` and verified against the record
		// in force, so both have to be on disk before the first login — the
		// `Fed` sign is the production write, one box of one household.
		std::fs::write(common::home::file("node.k"), NODE_SEED).unwrap();
		let root = pool::release::RootKey::mint();
		std::fs::write(common::home::file("root.pub"), root.public()).unwrap();
		let node_pk = node_public();
		Fed::open(&common::home::pool(), root.public())
			.unwrap()
			.sign(
				&root,
				&Doc::bootstrap_at(&Doc::node_name(&node_pk), node_pk, "test", vec![
					"http://test.local:4000".into(),
				]),
			)
			.unwrap();

		// Resolve the record here, before any test runs, so a home that
		// didn't take fails in the fixture instead of in whichever test
		// happens to read the record first. The reader is per-call, so this
		// asserts the paths above, not a cache someone else primed.
		assert!(
			crate::session::doc_in_force().is_some(),
			"the test record has to be the one `session::resolve` reads"
		);
		// Nothing else needs a name: the registries are `<home>/devices.json`
		// and `<home>/push.json`, the watermark `<home>/revoked.json`, the
		// settings `<home>/knobs.json`, and the log `<home>/vreji` — all
		// under the home just emptied, none of them an environment's to say.
	});
}

/// The public half of this process's test box key — what the record names.
fn node_public() -> [u8; 32] { common::wire::WireKey::from_bytes(NODE_SEED).public() }

/// The box's own signer: the same key [`Signer::open`](crate::session::Signer::open)
/// builds from `<home>/node.k` and the record [`init`] installed — the two
/// things a [`Record`](crate::session::Record) reads.
///
/// Fixtures that go through a door get it for free (`ends::mint`); the ones
/// that shape claims by hand sign with it directly, then [`doc`] is what
/// resolves them.
pub fn signer() -> crate::session::Signer {
	init();
	crate::session::Signer::from_seed(Doc::node_name(&node_public()), NODE_SEED)
		.expect("a fixed 32-byte seed is a valid Ed25519 secret")
}

/// The record in force for this process, read the way
/// [`crate::session::resolve`] reads it.
pub fn doc() -> Option<Arc<Doc>> {
	init();
	crate::session::doc_in_force()
}

/// The write half of the process-wide revocation watermark: exclusive, so
/// one publishing test can't wipe the watermark another is asserting on.
///
/// Hold it to *revoke anybody* — `revoke`, `reset`, `del_user`, a demotion
/// or deactivation — because each of those publishes the file every
/// [`authenticate`](crate::validate::authenticate) in this process reads.
/// Leave the file the way you found it (`revoke::publish(Default::default())`)
/// before dropping the guard.
pub fn revoked_guard() -> RwLockWriteGuard<'static, ()> {
	init();
	REVOKED.wlock()
}

/// The read half: hold it wherever a test mints a token and needs it
/// *accepted* — the fed/desk doors logging in as the household, the
/// validate round trips.
///
/// The watermark is keyed by username and compared in whole seconds
/// (`iat > revoked_at`), so a writer revoking its own `grandma` refuses a
/// reader's `grandma` cookie minted in the same second. Readers share the
/// lock with each other and exclude only the writers.
pub fn unrevoked_guard() -> RwLockReadGuard<'static, ()> {
	init();
	REVOKED.rlock()
}

/// The same, for the device registry — and for `push.json`, which the same
/// call publishes in the same breath: both are one file per process, and a
/// test asserting who owns a key (or whose phone is registered) can't have
/// another test republishing the tables underneath it.
pub fn devices_guard() -> MutexGuard<'static, ()> {
	init();
	DEVICES.mlock()
}

/// …and for the box's settings. One `knobs.json` per process, and the whole
/// point of it is that every reader on the box sees the same file — so a
/// test turning a knob holds this, and leaves the file empty behind it.
pub fn knobs_guard() -> MutexGuard<'static, ()> {
	init();
	let guard = KNOBS.mlock();
	common::knobs::write(&Default::default()).ok();
	guard
}
