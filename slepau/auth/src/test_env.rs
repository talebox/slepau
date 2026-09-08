//! One scratch dir per test process for the things this crate reads off
//! disk: the signing keypair, the revocation watermarks, and the two
//! registries a device enrolment publishes — who owns which key, and which
//! endpoint wakes whom.
//!
//! Tests never touch the repo's `keys/`, never need a running stack, and
//! never revoke each other's users.

use std::sync::{Mutex, MutexGuard, Once, RwLock, RwLockReadGuard, RwLockWriteGuard};

static ONCE: Once = Once::new();
static REVOKED: RwLock<()> = RwLock::new(());
static DEVICES: Mutex<()> = Mutex::new(());
static KNOBS: Mutex<()> = Mutex::new(());

/// Points `K_PUBLIC`/`K_SECRET`/`REVOKED_PATH`/`DEVICES_PATH`/`PUSH_PATH`
/// at a freshly generated keypair in a temp dir, and the activity log at
/// the workspace's one test log ([`common::test_env::log_db`]).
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
/// [`REVOKED_PATH`](crate::revoke::REVOKED_PATH); every test that mints or
/// revokes does.
///
/// The folder has to outlive every test in the process — the `lazy_static`s
/// above read it whenever they are first touched — so there is no scope to
/// hang a drop guard on. Instead it sits at a *fixed* path in the repo's
/// `.tmp/` (the documented scratch area, gitignored) and is emptied here:
/// one folder reused by every run, on disk rather than in tmpfs, instead of
/// a `/tmp/auth-test-keys-<pid>` per run that nothing ever reclaimed. A
/// failed run's keys are still there afterwards to be looked at.
pub fn init() {
	ONCE.call_once(|| {
		use pasetors::{
			keys::{AsymmetricKeyPair, Generate},
			version4::V4,
		};

		let dir = std::path::Path::new(concat!(
			env!("CARGO_MANIFEST_DIR"),
			"/../../.tmp/test_auth_keys"
		));
		std::fs::remove_dir_all(dir).ok();
		std::fs::create_dir_all(dir).unwrap();

		let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
		let public = dir.join("public.k");
		let secret = dir.join("secret.k");
		std::fs::write(&public, kp.public.as_bytes()).unwrap();
		std::fs::write(&secret, kp.secret.as_bytes()).unwrap();

		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("K_PUBLIC", public) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("K_SECRET", secret) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("REVOKED_PATH", dir.join("revoked.json")) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("DEVICES_PATH", dir.join("devices.json")) };
		// The push registry rides with the device one — same writer, same
		// breath — so it needs the same scratch path, or a test enrolment
		// would publish capability URLs into the repo's real `keys/`.
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("PUSH_PATH", dir.join("push.json")) };
		// The box's own settings, for the same reason: auth is the only
		// writer of `knobs.json`, and a test that saved one must not write
		// into the dev box's real store.
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("KNOBS_PATH", dir.join("knobs.json")) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("KNOBS_STATE_PATH", dir.join("knobs.state.json")) };

		common::test_env::log_db();
	});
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
	REVOKED.write().unwrap_or_else(|err| err.into_inner())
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
	REVOKED.read().unwrap_or_else(|err| err.into_inner())
}

/// The same, for the device registry — and for `push.json`, which the same
/// call publishes in the same breath: both are one file per process, and a
/// test asserting who owns a key (or whose phone is registered) can't have
/// another test republishing the tables underneath it.
pub fn devices_guard() -> MutexGuard<'static, ()> {
	init();
	DEVICES.lock().unwrap_or_else(|err| err.into_inner())
}

/// …and for the box's settings. One `knobs.json` per process, and the whole
/// point of it is that every reader on the box sees the same file — so a
/// test turning a knob holds this, and leaves the file empty behind it.
pub fn knobs_guard() -> MutexGuard<'static, ()> {
	init();
	let guard = KNOBS.lock().unwrap_or_else(|err| err.into_inner());
	common::knobs::write(&Default::default()).ok();
	guard
}
