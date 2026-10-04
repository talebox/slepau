use axum::response::IntoResponse;
use governor::middleware::NoOpMiddleware;
use lazy_static::lazy_static;
use proquint::Quintable;
use rand::random;
use regex::Regex;
use serde::Serialize;
use tower_governor::governor::{GovernorConfig, GovernorConfigBuilder};

use crate::{client_ip::ClientIpKey, error::Kind};

pub type LockedAtomic<T> = Arc<RwLock<T>>;
pub type LockedWeak<T> = Weak<RwLock<T>>;

/// Guards that survive a poisoned lock — take every [`LockedAtomic`]
/// through these, never through `.read().unwrap()`.
///
/// `std`'s `RwLock` poisons itself forever the moment a thread panics
/// holding one of its guards, and every `.read().unwrap()` afterwards
/// panics too. So one panic inside one write block doesn't cost one
/// request: it bricks every door on the box until a human restarts it.
///
/// Stepping over the poison isn't free either. The spine is the truth on
/// disk and every in-memory index is derived and rebuilt at boot, so a
/// recovered guard can hand out one record's half-applied mutation until
/// the next boot. One stale record beats a dead box — and the two halves
/// belong together: recovery here, *plus* removing the known panic sites
/// under guards, is strictly better than either alone (R1,
/// `docs/kurji.md`, "Hardening (2026-09-09)").
pub trait LockRecover<T: ?Sized> {
	/// A read guard, poisoned or not.
	fn rlock(&self) -> RwLockReadGuard<'_, T>;
	/// A write guard, poisoned or not.
	fn wlock(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T: ?Sized> LockRecover<T> for RwLock<T> {
	fn rlock(&self) -> RwLockReadGuard<'_, T> {
		self.read().unwrap_or_else(PoisonError::into_inner)
	}
	fn wlock(&self) -> RwLockWriteGuard<'_, T> {
		self.write().unwrap_or_else(PoisonError::into_inner)
	}
}

/// [`LockRecover`] for a `Mutex`, and the same honest trade: a recovered
/// guard can hand out whatever the panicking thread left half-done,
/// which beats the alternative.
///
/// Here the alternative is worse than an outage. A `Mutex` is usually
/// taken by small bookkeeping — an in-flight set, a registry — and the
/// place that bookkeeping is *released* is a `Drop`. A `.lock().unwrap()`
/// there panics on a poisoned mutex, and a panic inside a `Drop` that is
/// already unwinding another panic aborts the process: not one door, not
/// every door, the whole box, instantly and with no chance to answer
/// anyone. A mutex taken in a `Drop` goes through here, never through
/// `.lock().unwrap()`.
pub trait MutexRecover<T: ?Sized> {
	/// The guard, poisoned or not.
	fn mlock(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> MutexRecover<T> for Mutex<T> {
	fn mlock(&self) -> MutexGuard<'_, T> {
		self.lock().unwrap_or_else(PoisonError::into_inner)
	}
}

use std::{
	collections::hash_map::DefaultHasher,
	env,
	hash::{Hash, Hasher},
	path::Path,
	sync::{
		Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard, Weak,
	},
	time::{SystemTime, UNIX_EPOCH},
};

/// The number of non-leap seconds since the start of 1970 UTC.
/// This is a POSIX `time_t` (as a u64), and is the same time
/// representation as used in many Internet protocols.
pub fn get_secs() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.expect("Before UNIX_EPOCH?")
		.as_secs()
}
pub const SECS_IN_HOUR: u64 = 60 * 60;
pub const SECS_IN_DAY: u64 = SECS_IN_HOUR * 24;
pub const SECS_START_OF_TALEBOX: u64 = 1660984278;

pub fn gen_proquint32() -> String { random::<u32>().to_quint() }
pub fn gen_proquint64() -> String { random::<u64>().to_quint() }
pub fn gen_64() -> u64 { random::<u64>() }

/// One error's own words — `e.to_string()`, as a named function.
///
/// Every redb and serde call in kurji's and lanli's row appliers had to
/// become a `Result<_, String>`, and each one wrote the same closure to
/// do it. The shape has one owner here; the spines import it under the
/// name their call sites already used (`err(&e)`), so no boundary moved
/// and no error's sentence changed.
///
/// `&dyn Display` because that is what those errors are at the site: the
/// question is what the error *says*, never what it is.
pub fn err_string(e: &dyn std::fmt::Display) -> String { e.to_string() }

/// The proquint grammar as a *pattern*, not a compiled regex: chunk and
/// tavla splice it into bigger shapes (`\(media/(…)\)`), and a `Regex`
/// can't be spliced. This is the one place it is baked — before
/// `common/build.rs` those crates each `env!`-ed it themselves, so four
/// crates needed `config/regex.toml` on the shell's env to type-check.
pub const REGEX_PROQUINT: &str = env!("REGEX_PROQUINT");

// Baked by `common/build.rs` from `config/regex.toml`, the one source the
// web side reads too — `env!` here means a changed pattern is a rebuild,
// not a re-source.
lazy_static! {
	pub static ref REGEX_TITLE: Regex = Regex::new(env!("REGEX_TITLE")).unwrap();
	pub static ref REGEX_ACCESS: Regex =
		Regex::new(format!("(?im){}", env!("REGEX_ACCESS")).as_str()).unwrap();
	pub static ref REGEX_PROPERTY: Regex =
		Regex::new(format!("(?m){}", env!("REGEX_PROPERTY")).as_str()).unwrap();
	pub static ref REGEX_USERNAME: Regex = Regex::new(env!("REGEX_USERNAME")).unwrap();
	pub static ref REGEX_USERNAME_HUMAN: Regex =
		Regex::new(env!("REGEX_USERNAME_HUMAN")).unwrap();
	pub static ref REGEX_PASSWORD: Regex = Regex::new(env!("REGEX_PASSWORD")).unwrap();
	pub static ref REGEX_PASSWORD_HUMAN: Regex =
		Regex::new(env!("REGEX_PASSWORD_HUMAN")).unwrap();
	pub static ref REGEX_ALIAS: Regex = Regex::new(env!("REGEX_ALIAS")).unwrap();
	pub static ref REGEX_EVENT: Regex = Regex::new(env!("REGEX_EVENT")).unwrap();
}

// Config that is a fact about the *box*, not about a service: one value is
// the right value even when five slepau share a process. Everything that
// differs per service moved to [`crate::conf::Conf`] — see its docs for
// why an ambient name couldn't work.
lazy_static! {
	pub static ref K_PUBLIC: String = env::var("K_PUBLIC").unwrap_or_else(|_| "keys/public.k".into());
	pub static ref K_SECRET: String = env::var("K_SECRET").unwrap_or_else(|_| "keys/secret.k".into());
	// `DB_INIT` was here, and it is deliberately gone — see
	// [`crate::init::init`]. One unprefixed URL that made *every* carried
	// service boot an empty DB is the one-binary hazard this module's
	// header is about, and the feature behind it was never mounted.
	//
	// `WEB_DIST`/`WEB_DIST_LOGIN` are gone too, and for the opposite
	// reason: no slepau serves static files any more. nginx does, from the
	// roots `scripts/nginx.nu` renders out of `config/routes.toml`, and the
	// one binary does from `TALEBOX_WEB_DIST` (`talebox::web`). The shipped
	// configs had been naming a Parcel target that never existed
	// (`web/dist/web`), which is what unread config looks like.
	/// Scales every per-ip rate limit, see [`rate_limit`]. Default 1.
	pub static ref RATE_LIMIT_FACTOR: u32 = env::var("RATE_LIMIT_FACTOR")
		.ok()
		.and_then(|v| v.parse().ok())
		.filter(|v| *v > 0)
		.unwrap_or(1);
}

// The pool this node seals into, see [`crate::init::backup`].
lazy_static! {
	/// Where sealed blobs and heads live.
	///
	/// **One pool per box**, not per service: the dataset names are already
	/// distinct ([`crate::conf::Conf::pool_dataset`]), so the one binary
	/// collapses five pools into this one folder with a config change and
	/// nothing else. `common::init::pool()` opens it once per process and
	/// every service seals through it.
	///
	/// Defaults *beside* the unscoped `DB_PATH` (`.tmp/chunk.db.json` →
	/// `.tmp/chunk_pool`) rather than to the pool crate's bare `pool`,
	/// which would land in whatever directory the binary was started from
	/// — the source tree, for every `run_*` script. A one-binary node has
	/// no unscoped `DB_PATH` to sit beside, and names this outright.
	pub static ref POOL_FOLDER: String = env::var("POOL_FOLDER")
		.unwrap_or_else(|_| default_pool_folder(
			&env::var("DB_PATH").unwrap_or_else(|_| "db.json".into())
		));
}

/// Deliberately *not* [`standardize`]: dataset names persist in pool
/// heads and on disk, so this normalization is pinned to the ASCII rule
/// they were minted under while `standardize` (refs, recomputed on every
/// load) is free to grow Unicode.
fn dataset_segment(v: &str) -> String {
	v.trim()
		.to_lowercase()
		.chars()
		.map(|v| match v {
			'-' => '_',
			' ' => '_',
			_ => v,
		})
		.filter(|v| matches!(v, 'a'..='z' | '0'..='9' | '_'))
		.collect()
}

/// The pool dataset a `DB_PATH` implies: the file name's first
/// dot-separated component, or the folder it sits in when that component
/// is the generic `db`.
///
/// `.tmp/chunk.db.json` → `chunk`, `.tmp/chunk/db.json` → `chunk`,
/// `db.json` → `db`. Normalized to `[a-z0-9_]` ([`dataset_segment`]) and
/// cut to 32 characters, which is exactly what `pool`'s
/// `Heads::check_name` accepts — a DB path can never invent a folder name
/// inside the pool.
///
/// **This is the fallback, not the answer.** `{SERVICE}_POOL_DATASET` is
/// what the shipped configs and `talebox::first_boot::default_config` set,
/// because identity for the most durable data a box holds should not hang
/// off the spelling of a file — least of all one that gets renamed
/// `.imported` at first boot and never opened again (docs/ram.md, D4). The
/// two agree byte for byte, pinned by
/// `conf::tests::the_dataset_default_is_exactly_the_filename_derivation`;
/// what the name buys is that `DB_PATH` may now move without a box
/// orphaning every head it ever sealed.
///
/// **Renaming the dataset itself is a different operation, and there is
/// deliberately no verb for it.** Three things would have to move together
/// and only the first is inside the pool:
///
/// - every head re-signed, because `Head::signing_payload` covers the
///   dataset — so only a box holding the pen, whose own key signed every
///   head under the old name, could do it at all. A replica's heads are a
///   peer's history and re-signing them is claiming authorship;
/// - the record, which names datasets in `[datasets.*]`, in every
///   `pin`, and as the `write` that binds their owner. A rename that
///   skipped it would leave pins pinning nothing and peers replicating a
///   name this box no longer writes. That is an epoch, i.e.
///   `talebox doc checkout`'s shape, not a pool operation;
/// - `{SERVICE}_POOL_DATASET`, on the box, before the service starts
///   again. Miss it and the service seals under the old name into a
///   directory the rename removed — a brand-new dataset at seq 1, losing
///   nothing on disk and losing the durability chain entirely.
///
/// A verb can do the first and refuse on the second; it can neither make
/// the third atomic with the other two nor tell whether the box is
/// stopped. A rename that is right only when a human also remembers two
/// things is worse than no rename at all.
pub fn pool_dataset(db_path: &str) -> String {
	let path = Path::new(db_path);
	let folder = || {
		path
			.parent()
			.and_then(|v| v.file_name())
			.and_then(|v| v.to_str())
			// `.tmp/` and friends are scaffolding, not a dataset
			.filter(|v| !v.starts_with('.'))
			.map(dataset_segment)
			.filter(|v| !v.is_empty())
	};
	let name = path
		.file_name()
		.and_then(|v| v.to_str())
		.and_then(|v| v.split('.').find(|v| !v.is_empty()))
		.map(dataset_segment)
		.filter(|v| !v.is_empty());
	let name = match name {
		// A generic file name says nothing; the folder usually does
		Some(v) if v == "db" => folder().unwrap_or(v),
		Some(v) => v,
		None => folder().unwrap_or_else(|| "db".into()),
	};
	name.chars().take(32).collect()
}

/// `<DB_PATH's folder>/<dataset>_pool`, a sibling of the `_back` folder
/// the plaintext dumps used to write.
fn default_pool_folder(db_path: &str) -> String {
	let name = format!("{}_pool", pool_dataset(db_path));
	match Path::new(db_path)
		.parent()
		.filter(|v| !v.as_os_str().is_empty())
	{
		Some(dir) => dir.join(name).to_string_lossy().into_owned(),
		None => name,
	}
}

/// A per-ip rate limit, as `(period in millis, burst)` for
/// `GovernorConfigBuilder::per_millisecond`/`burst_size`.
///
/// Arguments are the production numbers (one cell every `per_second`
/// seconds, `burst` of them saved up); `RATE_LIMIT_FACTOR` divides the
/// period and multiplies the burst. The e2e stack sets it high so the
/// suite measures behavior instead of a token bucket.
pub fn rate_limit(per_second: u64, burst: u32) -> (u64, u32) {
	let factor = *RATE_LIMIT_FACTOR;
	(
		(per_second * 1000 / factor as u64).max(1),
		burst.saturating_mul(factor),
	)
}

/// The per-ip governor every door mounts: [`rate_limit`]'s numbers, the
/// [`ClientIpKey`] rule, in the one chain ten call sites used to rebuild
/// by hand. Feed the `Arc` to a `GovernorLayer`.
///
/// `per_second` and `burst` mean exactly what [`rate_limit`] documents:
/// one token every `per_second` seconds, `burst` of them saved up, both
/// scaled by `RATE_LIMIT_FACTOR`.
pub fn governor(
	per_second: u64,
	burst: u32,
) -> Arc<GovernorConfig<ClientIpKey, NoOpMiddleware>> {
	let (period, burst) = rate_limit(per_second, burst);
	Arc::new(
		GovernorConfigBuilder::default()
			.key_extractor(ClientIpKey)
			.per_millisecond(period)
			.burst_size(burst)
			.finish()
			.unwrap(),
	)
}

/**
 * # Basic string normalizer
 * 1. NFC-normalizes — refs are pinned one way, whichever OS typed the title
 *    (macOS hands out NFD).
 * 1. Lowercases everything (Unicode-aware).
 * 1. Turns `[ -]` into `_`, collapsing runs.
 * 1. Keeps word chars only: Unicode letters and digits, plus `_`.
 *
 * The function is [`notci::note::standardize`] — the note's own crate, one
 * implementation for the mount's filename and chunk's `ref` both. This path
 * stays because the services and the web name it.
 */
pub use notci::note::standardize;

/**
 * Describes a handled error.
 */
#[derive(Debug, PartialEq, Serialize, Eq, Clone)]
pub enum DbError {
	UserTaken,
	AuthError,
	InvalidUsername(&'static str),
	InvalidPassword(&'static str),
	InvalidChunk(&'static str),
	Custom(String),
	/// **No, and here is what to do instead** — a refusal in the house's
	/// own voice (AGENTS.md, §"User-facing strings"), answered as a plain
	/// `403` whose whole body is the sentence. `Custom` is the other
	/// half of that pair and means the opposite: *we* broke, `500`, and
	/// the string is for a log. A refusal answered as a fault teaches a
	/// person nothing and reads as a bug; a refusal answered as a serde
	/// blob (`{"InvalidUsername":"…"}`, what every other variant here
	/// serializes to) reads as a machine word. `web`'s own `fetchE`
	/// renders `${status} ${body}`, so the bare sentence is what a person
	/// actually sees.
	Refused(String),
	NotFound,
}

impl DbError {
	/// **What this is, for code** — the boundary word, not the sentence.
	///
	/// Every branch on an error's identity goes through here now.
	/// `chunk::socket` and `talebox::first_boot` used to match the variants
	/// themselves to decide what to print, and `auth::fed` matched them to
	/// pick a status; the variants are a mix of a vocabulary and a
	/// grab-bag, so each of those copies drifted its own way. One mapping,
	/// in one place, and the callers say what they want done with it.
	pub fn kind(&self) -> Kind {
		match self {
			DbError::UserTaken => Kind::Conflict,
			// "You may not", and the shape the flow middlewares answer with —
			// `auth::serve`'s `gated` reads exactly `403 "AuthError"`.
			DbError::AuthError | DbError::Refused(_) => Kind::Refused,
			DbError::InvalidUsername(_)
			| DbError::InvalidPassword(_)
			| DbError::InvalidChunk(_) => Kind::Invalid,
			// The `From<&str>`/`From<String>` target, so every stringly `?`
			// in the tree lands here: *we* broke, and the sentence is a log
			// line. That is also why it is the one kind nobody should reach
			// for on purpose — see `crate::error::Error::Internal`.
			DbError::Custom(_) => Kind::Internal,
			DbError::NotFound => Kind::NotFound,
		}
	}

	/// **What a door sends** — the bytes, not the rendering for a person.
	///
	/// The sentence where a variant carries one; the serde blob otherwise,
	/// quotes and all (`"NotFound"`, `{"InvalidUsername":"…"}`), because
	/// that is what clients parse today. [`Display`](std::fmt::Display) is
	/// the other rendering, for a terminal or an editor, and the two are
	/// deliberately not the same function.
	///
	/// Here rather than inline in `into_response` because `auth::fed` sends
	/// the same bytes under a ceremony's own status, and two copies of "how
	/// does an error reach a client" is how the copies drift.
	pub fn body(self) -> String {
		match self {
			DbError::Custom(v) | DbError::Refused(v) => v,
			v => serde_json::to_string(&v).unwrap(),
		}
	}
}

/// **The house's sentence for a handled error**, written once.
///
/// Where a variant carries a sentence, that sentence *is* the `Display` —
/// verbatim, and never a debug print of it: `InvalidChunk("A note can't be
/// its own parent.")` on somebody's screen reads as a bug in the box
/// rather than an answer about their note.
///
/// Where it carries none, `Display` is the variant's own name, because for
/// two of them the name is the wire word a client matches on:
/// `web/apps/chunk/pages/autosave.test.js` classifies a rejected autosave
/// off `NotFound` / `AuthError`, and `client/src/conn.rs` reads `NotFound`
/// out of a 403 to tell "not here for you" from a real failure. Renaming
/// one of those is a protocol change, not a reword.
impl std::fmt::Display for DbError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			DbError::UserTaken => f.write_str("That name is taken."),
			DbError::AuthError => f.write_str("AuthError"),
			DbError::NotFound => f.write_str("NotFound"),
			DbError::InvalidUsername(v)
			| DbError::InvalidPassword(v)
			| DbError::InvalidChunk(v) => f.write_str(v),
			DbError::Custom(v) | DbError::Refused(v) => f.write_str(v),
		}
	}
}

impl IntoResponse for DbError {
	/// The kind picks the status; the body is unchanged.
	///
	/// **What moved**: `UserTaken` answers `409` and the five `Invalid*`
	/// answer `400`, where both used to be `403`. A name already held is
	/// the world's state saying no, and a malformed device key is the
	/// caller's bytes — neither is a permission answer, and reading one as
	/// a permission answer is what sends somebody to check their account
	/// instead of their input.
	///
	/// **What deliberately did not move**: `NotFound` still answers `403`.
	/// Whether an id exists here is its owner's business (`kurji`'s
	/// `ends.rs:66`, `attic.rs:556`), and two readers already depend on the
	/// exact shape — `client::conn`'s `get_json` (`403` + a body carrying
	/// `NotFound` is its second spelling of "not here for you") and
	/// `web/apps/auth/Account.svelte` (`String(e).startsWith("403")` is how
	/// a wiped box's Account page learns its cookie names nobody). A door
	/// that wants the honest `404` says so locally, as `auth::fed`'s
	/// `From<DbError> for Refused` does for the ceremonies, where "already
	/// redeemed" answering `403` reads as a permission problem.
	///
	/// **And the body is byte-for-byte what it was**: the sentence for
	/// `Custom`/`Refused`, the serde blob for everything else. `Display` is
	/// the human rendering and is *not* used here — `"NotFound"` with its
	/// quotes and `{"InvalidUsername":"…"}` are what clients parse today,
	/// and this refactor changes no wording anywhere.
	fn into_response(self) -> axum::response::Response {
		(self.kind().status(), self.body()).into_response()
	}
}
impl From<&str> for DbError {
	fn from(value: &str) -> Self { Self::Custom(value.into()) }
}
impl From<String> for DbError {
	fn from(value: String) -> Self { Self::Custom(value) }
}

use diff::Result::*;

/// FNV-1a 64-bit hash. Stable across platforms and languages
/// (mirrored in `web/common/utils/diff.js`), unlike `DefaultHasher`.
pub fn fnv1a(v: &str) -> u64 {
	let mut h: u64 = 0xcbf29ce484222325;
	for b in v.as_bytes() {
		h ^= *b as u64;
		h = h.wrapping_mul(0x100000001b3);
	}
	h
}

/// Encodes a line diff as ops for the client's `applyDiff`:
/// `K<n>` keeps n lines, `D<n>` deletes n lines, `A<text>` inserts a line.
pub fn diff_calc(left: &str, right: &str) -> Vec<String> {
	let mut out: Vec<String> = Vec::new();
	let mut kept = 0u32;
	let mut deleted = 0u32;
	fn flush(out: &mut Vec<String>, count: &mut u32, op: char) {
		if *count > 0 {
			out.push(format!("{op}{count}"));
			*count = 0;
		}
	}
	for d in diff::lines(left, right) {
		match d {
			Both(_, _) => {
				flush(&mut out, &mut deleted, 'D');
				kept += 1;
			},
			Left(_) => {
				flush(&mut out, &mut kept, 'K');
				deleted += 1;
			},
			Right(l) => {
				flush(&mut out, &mut kept, 'K');
				flush(&mut out, &mut deleted, 'D');
				out.push(format!("A{}", l));
			},
		}
	}
	flush(&mut out, &mut kept, 'K');
	flush(&mut out, &mut deleted, 'D');
	out
}

pub fn log_env() {
	// let j = env::vars().filter(|(k, _)| k.contains("REGEX_") || k.contains("DB_") || k == "HOST" || k == "WEB_DIST");
	// println!("Relevant environment variables:");
	// j.for_each(|(k, v)| println!("{k}: {v}"));
	// println!();
}
#[derive(Serialize)]
pub struct DataSlice<T> {
	pub items: Vec<T>,
	pub total: usize,
}

pub fn hostname_normalize(host: &str) -> &str {
	if ["127.", "10.", "192.168."]
		.iter()
		.any(|v| host.starts_with(v))
	{
		host
	} else {
		psl::domain_str(host).unwrap_or(host)
	}
}

pub fn get_hash<T: Hash>(v: &T) -> u64 {
	let mut hasher = DefaultHasher::new();
	v.hash(&mut hasher);
	hasher.finish()
}

/// The termination future, with the handlers **registered now** — at the
/// call, not at the first poll.
///
/// That distinction is the whole point: an `async fn` installs nothing
/// until awaited, so a process that serves anything before it reaches its
/// final `select!` spends that window on the default disposition — die on
/// the spot, every DB unsaved. The it-suite caught exactly that under
/// load: a SIGTERM between "the door answers" and "the select registered"
/// killed a box with an accepted note still in memory. Call this before
/// the first listener binds; await it whenever.
#[cfg(target_family = "windows")]
pub fn terminate_signal() -> impl std::future::Future<Output = ()> {
	async {
		tokio::signal::ctrl_c().await.ok();
		log::info!("Received ctrl_c");
	}
}
#[cfg(not(target_family = "windows"))]
pub fn terminate_signal() -> impl std::future::Future<Output = ()> {
	let mut s0 =
		tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()).unwrap();
	let mut s1 =
		tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
	async move {
		tokio::select! {
			_ = s0.recv() => {
				log::info!("Received interrupt");
			}
			_ = s1.recv() => {
				log::info!("Received terminate");
			}
		}
	}
}

/// [`terminate_signal`], awaited immediately — for a caller with no gap
/// between registration and wait. If anything serves in between, take the
/// future first.
pub async fn wait_terminate() { terminate_signal().await }

#[cfg(test)]
mod tests {
	use std::sync::{Arc, Mutex, RwLock};

	use serde_json::json;

	use super::{
		DbError, LockRecover, MutexRecover, default_pool_folder, diff_calc, err_string,
		fnv1a, pool_dataset, standardize,
	};

	/// **An error's words, not its debug.** The helper every row applier
	/// imports is `Display` all the way — a door's sentence must be the
	/// one the error itself wrote, never a struct dump.
	#[test]
	fn an_errors_words_are_what_it_says() {
		let e = std::io::Error::other("the disk said no");
		assert_eq!(err_string(&e), "the disk said no");
		assert!(!err_string(&e).contains("Custom"), "never the Debug form");
	}

	/// **What every door answers, variant by variant.** The bodies are
	/// parsed by clients (`web`'s `fetchE` renders `${status} ${body}`,
	/// `client::conn` reads `NotFound` out of one), so this table is a
	/// wire contract and not an implementation detail.
	///
	/// `NotFound` is `403` on purpose — see `IntoResponse`'s doc for the
	/// two readers and the privacy doctrine that hold it there. If this
	/// row goes red, read that before changing it.
	#[test]
	fn a_doors_answer_for_every_handled_error() {
		use axum::response::IntoResponse;
		use hyper::StatusCode;
		for (err, status, body) in [
			(DbError::UserTaken, StatusCode::CONFLICT, r#""UserTaken""#),
			(DbError::AuthError, StatusCode::FORBIDDEN, r#""AuthError""#),
			(DbError::NotFound, StatusCode::FORBIDDEN, r#""NotFound""#),
			(
				DbError::InvalidUsername("a-z, 0-9, _, 3 to 20 long"),
				StatusCode::BAD_REQUEST,
				r#"{"InvalidUsername":"a-z, 0-9, _, 3 to 20 long"}"#,
			),
			(
				DbError::InvalidChunk("A note can't be its own parent."),
				StatusCode::BAD_REQUEST,
				r#"{"InvalidChunk":"A note can't be its own parent."}"#,
			),
			(
				DbError::Refused("Nothing was changed.".into()),
				StatusCode::FORBIDDEN,
				"Nothing was changed.",
			),
			(
				DbError::Custom("the disk said no".into()),
				StatusCode::INTERNAL_SERVER_ERROR,
				"the disk said no",
			),
		] {
			assert_eq!(err.clone().body(), body, "{err:?}");
			assert_eq!(err.clone().into_response().status(), status, "{err:?}");
		}
	}

	/// The sentence half: what a terminal or an editor prints. `Display` is
	/// never a debug print — `chunk`'s socket and the first-boot ceremony
	/// both render straight through it now.
	#[test]
	fn display_is_the_house_sentence_and_never_a_debug_print() {
		assert_eq!(
			DbError::InvalidChunk("A note can't be its own parent.").to_string(),
			"A note can't be its own parent."
		);
		assert_eq!(DbError::UserTaken.to_string(), "That name is taken.");
		// The two clients match on, verbatim
		assert_eq!(DbError::NotFound.to_string(), "NotFound");
		assert_eq!(DbError::AuthError.to_string(), "AuthError");
	}

	/// One panic under a write guard poisons the lock forever: every
	/// plain `.read().unwrap()` after it panics too, which is how one bad
	/// record takes a whole box down. [`LockRecover`] steps over it.
	#[test]
	fn a_poisoned_lock_recovers_instead_of_cascading() {
		let lock = Arc::new(RwLock::new(vec!["landed".to_string()]));

		// A thread dies holding the write guard, halfway through its work
		let poisoner = lock.clone();
		std::thread::spawn(move || {
			// raw guard: poisoning the lock is the point of the test
			let mut guard = poisoner.write().unwrap();
			guard.push("half applied".into());
			panic!("a panic site under a guard");
		})
		.join()
		.expect_err("the thread panicked, as the test needs it to");

		// The plain shape is now a panic for everyone, reader or writer —
		// this is the cascade, proven rather than assumed
		assert!(lock.read().is_err(), "the lock is poisoned");
		assert!(lock.write().is_err(), "…for writers too");

		// The recovering shape keeps serving. The half-applied mutation is
		// visible: exactly the tradeoff the trait documents
		assert_eq!(lock.rlock().len(), 2, "a poisoned lock still reads");
		lock.wlock().push("after".into());
		assert_eq!(lock.rlock().len(), 3, "and still writes");
	}

	/// The same poison one step sharper: a `Mutex` is what small
	/// bookkeeping is taken under, and bookkeeping is released in a
	/// `Drop` — where a panic mid-unwind aborts the process instead of
	/// just failing the request. [`MutexRecover`] keeps the cleanup quiet.
	#[test]
	fn a_poisoned_mutex_recovers_instead_of_aborting_in_drop() {
		let lock = Arc::new(Mutex::new(vec!["landed".to_string()]));

		// A thread dies holding the guard, halfway through its work
		let poisoner = lock.clone();
		std::thread::spawn(move || {
			// raw guard: poisoning the lock is the point of the test
			let mut guard = poisoner.lock().unwrap();
			guard.push("half applied".into());
			panic!("a panic site under a guard");
		})
		.join()
		.expect_err("the thread panicked, as the test needs it to");

		// The plain shape is now a panic for everyone — the cascade,
		// proven rather than assumed
		assert!(lock.lock().is_err(), "the mutex is poisoned");
		assert_eq!(lock.mlock().len(), 2, "a poisoned mutex still locks");

		// And the shape that matters: a `Drop` that takes the lock to
		// clean up after itself still runs, and still cleans up
		struct InFlight(Arc<Mutex<Vec<String>>>);
		impl Drop for InFlight {
			fn drop(&mut self) { self.0.mlock().push("cleaned up".into()); }
		}
		drop(InFlight(lock.clone()));
		assert_eq!(lock.mlock().len(), 3, "the cleanup landed anyway");
	}

	#[test]
	fn a_db_path_names_its_dataset() {
		// What the per-service dev/prod configs actually set
		assert_eq!(pool_dataset(".tmp/chunk.db.json"), "chunk");
		assert_eq!(pool_dataset(".tmp/auth.db.json"), "auth");
		assert_eq!(pool_dataset(".tmp/samn.db.json"), "samn");
		// The bare default, and a per-service folder instead of a prefix
		assert_eq!(pool_dataset("db.json"), "db");
		assert_eq!(pool_dataset(".tmp/chunk/db.json"), "chunk");
		// Scaffolding folders don't get to name a dataset
		assert_eq!(pool_dataset(".tmp/db.json"), "db");
		// Whatever a path throws at it comes out as [a-z0-9_], 1..=32
		assert_eq!(pool_dataset("/srv/Talebox Notes.db.json"), "talebox_notes");
		assert_eq!(pool_dataset(""), "db");
		assert_eq!(pool_dataset(&"x".repeat(64)).len(), 32);
	}

	#[test]
	fn standardize_speaks_unicode() {
		// The ASCII shapes are untouched: `-`/space → `_`, lowercased
		assert_eq!(standardize("Groceries"), "groceries");
		assert_eq!(standardize(" Trip 2024 "), "trip_2024");
		assert_eq!(standardize("E-mail drafts"), "e_mail_drafts");
		assert_eq!(standardize("2024-08 log"), "2024_08_log");
		// Unicode word chars stay instead of vanishing
		assert_eq!(standardize("Café résumé"), "café_résumé");
		assert_eq!(standardize("日記"), "日記");
		// Unicode lowercase
		assert_eq!(standardize("É"), "é");
		// Runs collapse, including runs made by dropped punctuation
		assert_eq!(standardize("A  -  B"), "a_b");
		assert_eq!(standardize("a ! b"), "a_b");
		// macOS types NFD; refs are pinned NFC
		assert_eq!(standardize("Cafe\u{301}"), "café");
		// Genuinely unnameable degrades to empty (dacru's `<id>.md` case)
		assert_eq!(standardize("!!!"), "");
	}

	#[test]
	fn a_pool_lands_beside_the_db_it_seals() {
		assert_eq!(default_pool_folder(".tmp/chunk.db.json"), ".tmp/chunk_pool");
		// No folder to sit in: the pool crate's bare default would write
		// into the source tree, this at least says whose it is
		assert_eq!(default_pool_folder("db.json"), "db_pool");
		// **And the pool crate's own answer, pinned in the same test.** One
		// env name with two defaults is a name with two answers; they are
		// deliberate (`pool/src/lib.rs::default_pool_folder`) and they are
		// written down together so neither can move alone.
		assert_eq!(pool::default_pool_folder(), "pool");
	}

	#[test]
	fn fnv1a_known_vectors() {
		assert_eq!(fnv1a(""), 0xcbf29ce484222325);
		assert_eq!(fnv1a("a"), 0xaf63dc4c8601ec8c);
		assert_eq!(fnv1a("foobar"), 0x85944171f73967e8);
	}

	/// (left, right) pairs shared by the assertion test below and the
	/// JS fixture generator — keep them as one list so they can't drift.
	fn diff_cases() -> Vec<(&'static str, &'static str)> {
		vec![
			("a\nb", "a\nb"),                 // no change
			("a\nb", "a\nb\nc"),              // append a line
			("b", "a\nb"),                    // prepend a line
			("a\nb\nc", "a\nc"),              // delete a middle line
			("a\nb\nc", "a\nx\nc"),           // replace a line
			("", "a"),                        // from empty
			("a", ""),                        // to empty
			("", ""),                         // both empty
			("a", "a\n"),                     // trailing newline added
			("a\n", "a"),                     // trailing newline removed
			("a\nb\nc\nd", "d"),              // delete a run of lines
			("a", "a\nx\ny\nz"),              // insert a run of lines
			("a\nb", "a\nK12\nD4"),           // content that looks like ops
			("héllo\nwörld", "héllo\nwørld"), // unicode
		]
	}

	#[test]
	fn diff_calc_cases() {
		let expected: Vec<Vec<&str>> = vec![
			vec!["K2"],
			vec!["K2", "Ac"],
			vec!["Aa", "K1"],
			vec!["K1", "D1", "K1"],
			vec!["K1", "D1", "Ax", "K1"],
			vec!["Aa"],
			vec!["D1"],
			vec![],
			vec!["K1", "A"],
			vec!["K1", "D1"],
			vec!["D3", "K1"],
			vec!["K1", "Ax", "Ay", "Az"],
			vec!["K1", "D1", "AK12", "AD4"],
			vec!["K1", "D1", "Awørld"],
		];
		for ((left, right), expected) in diff_cases().into_iter().zip(expected) {
			assert_eq!(
				diff_calc(left, right),
				expected,
				"diff of {left:?} -> {right:?}"
			);
		}
	}

	/// Regenerates `web/tests/fixtures/diffs.json`, consumed by
	/// `web/common/utils/diff.test.js` to verify the JS `applyDiff`
	/// against this exact `diff_calc` output.
	#[test]
	fn generate_js_fixtures() {
		let cases: Vec<_> = diff_cases()
		.into_iter()
		.map(|(left, right)| {
			json!({ "left": left, "right": right, "diff": diff_calc(left, right) })
		})
		.collect();
		let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/tests/fixtures");
		std::fs::create_dir_all(dir).unwrap();
		std::fs::write(
			format!("{dir}/diffs.json"),
			serde_json::to_string_pretty(&cases).unwrap(),
		)
		.unwrap();
	}
}
