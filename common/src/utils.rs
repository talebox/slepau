use axum::response::IntoResponse;
use hyper::StatusCode;
use lazy_static::lazy_static;
use proquint::Quintable;
use rand::random;
use regex::Regex;
use serde::Serialize;

pub type LockedAtomic<T> = Arc<RwLock<T>>;
pub type LockedWeak<T> = Weak<RwLock<T>>;

use std::{
	collections::hash_map::DefaultHasher,
	env,
	hash::{Hash, Hasher},
	net::SocketAddr,
	str::FromStr,
	sync::{Arc, RwLock, Weak},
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

lazy_static! {
	pub static ref K_PRIVATE: String = env::var("K_PRIVATE").unwrap_or_else(|_| "keys/private.k".into());
	pub static ref K_PUBLIC: String = env::var("K_PUBLIC").unwrap_or_else(|_| "keys/public.k".into());
	pub static ref K_SECRET: String = env::var("K_SECRET").unwrap_or_else(|_| "keys/secret.k".into());
	/// Use this file as your db storage
	pub static ref DB_PATH: String = env::var("DB_PATH").unwrap_or_else(|_| "db.json".into());
	/// Fetches magic bean if set
	pub static ref DB_INIT: Option<String> = env::var("DB_INIT").ok();
	pub static ref DB_BACKUP_FOLDER: String = env::var("DB_BACKUP_FOLDER").unwrap_or_else(|_| "backups".into());
	pub static ref CACHE_PATH: String = env::var("CACHE_PATH").unwrap_or_else(|_| "cache.json".into());
	pub static ref CACHE_FOLDER: String = env::var("CACHE_FOLDER").unwrap_or_else(|_| "cache".into());
	// pub static ref WEB_DIST: String = env::var("WEB_DIST").unwrap_or_else(|_| "web".into());
	// pub static ref WEB_DIST_LOGIN: String = env::var("WEB_DIST_LOGIN").unwrap_or_else(|_| "web/login".into());
	/// The socket is we listen to requests from.
	pub static ref SOCKET: SocketAddr = SocketAddr::from_str(env::var("SOCKET").unwrap_or_else(|_| "0.0.0.0:4000".into()).as_str()).expect("Socket address to be valid");
	/// The URL is where users go to access this slepau.
	pub static ref URL: String = env::var("URL").unwrap_or_else(|_| "http://localhost:4000".into());
	pub static ref SECURE: bool = URL.starts_with("https");
	/// Scales every per-ip rate limit, see [`rate_limit`]. Default 1.
	pub static ref RATE_LIMIT_FACTOR: u32 = env::var("RATE_LIMIT_FACTOR")
		.ok()
		.and_then(|v| v.parse().ok())
		.filter(|v| *v > 0)
		.unwrap_or(1);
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

/**
 * # Basic string normalizer
 * 1. Lowercases everything.
 * 1. Turns `[ -]` to spaces ` `.
 * 1. Only allows `[a-z0-9_]` through.
 */
pub fn standardize(v: &str) -> String {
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

/**
 * Describes a handled error.
 */
#[derive(Debug, PartialEq, Serialize, Eq, Clone)]
pub enum DbError {
	UserTaken,
	AuthError,
	InvalidHost,
	InvalidSite(&'static str),
	InvalidUsername(&'static str),
	InvalidPassword(&'static str),
	InvalidChunk(&'static str),
	Custom(String),
	NotFound,
}
impl IntoResponse for DbError {
	fn into_response(self) -> axum::response::Response {
		(
			match self {
				DbError::Custom(_) => StatusCode::INTERNAL_SERVER_ERROR,
				_ => StatusCode::FORBIDDEN,
			},
			(match self {
				DbError::Custom(v) => v,
				v => serde_json::to_string(&v).unwrap(),
			})
			.to_string(),
		)
			.into_response()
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
	macro_rules! flush {
		($count:ident, $op:literal) => {
			if $count > 0 {
				out.push(format!(concat!($op, "{}"), $count));
				$count = 0;
			}
		};
	}
	for d in diff::lines(left, right) {
		match d {
			Both(_, _) => {
				flush!(deleted, "D");
				kept += 1;
			},
			Left(_) => {
				flush!(kept, "K");
				deleted += 1;
			},
			Right(l) => {
				flush!(kept, "K");
				flush!(deleted, "D");
				out.push(format!("A{}", l));
			},
		}
	}
	flush!(kept, "K");
	flush!(deleted, "D");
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

#[cfg(target_family = "windows")]
pub async fn wait_terminate() {
	tokio::signal::ctrl_c().await.ok();
	log::info!("Received ctrl_c");
}
#[cfg(not(target_family = "windows"))]
pub async fn wait_terminate() {
	let mut s0 =
		tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()).unwrap();
	let mut s1 =
		tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
	tokio::select! {
		_ = s0.recv() => {
			log::info!("Received interrupt");
		}
		_ = s1.recv() => {
			log::info!("Received terminate");
		}
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::{diff_calc, fnv1a};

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
