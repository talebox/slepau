//! The per-user revocation watermark.
//!
//! Tokens are stateless signed PASETO with a TTL of at most
//! [`TOKEN_MAX_AGE_CAP`](crate::TOKEN_MAX_AGE_CAP), so there is no session
//! table to delete a row from. What there *is* is one number per user: the
//! second at or before which every token bearing that name is refused.
//! Auth writes it, [`authenticate`](crate::validate::authenticate) reads it,
//! and since every slepau links that middleware, a revocation is honoured
//! fleet-wide rather than only at auth's own door.
//!
//! The watermark is keyed by *username*, because that is all a token
//! carries: revoking `nina` refuses `nina`'s tokens on every site and on
//! the admin door too. Downstream services can't tell those apart either,
//! so anything finer would be a lie.

use std::{
	collections::{BTreeMap, HashMap},
	fs,
	path::Path,
	sync::RwLock,
	time::SystemTime,
};

/// Where the watermarks live.
///
/// Beside the keys, because `keys/` is the one folder every slepau
/// already resolves identically (see `K_PUBLIC`) and every slepau needs
/// to read this. A missing file means "nothing revoked", so a box that
/// never had one behaves exactly as it did before.
///
/// Owned by `common::gossip` since D5, because the gossip plane max-merges
/// a carried watermark into the same file — one path, defined once.
pub use common::gossip::REVOKED_PATH;
use common::utils::get_secs;
use lazy_static::lazy_static;
use log::error;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use crate::UserClaims;

#[derive(Default)]
struct Cache {
	/// Second we last stat'd the file. We do that at most once a second,
	/// which bounds how stale a verifying slepau can be at one second.
	checked: u64,
	mtime: Option<SystemTime>,
	table: HashMap<String, u64>,
}

lazy_static! {
	static ref CACHE: RwLock<Cache> = RwLock::new(Cache::default());
}

fn reload(cache: &mut Cache, now: u64, force: bool) {
	cache.checked = now;

	let mtime = fs::metadata(REVOKED_PATH.as_str())
		.and_then(|m| m.modified())
		.ok();
	if !force && mtime == cache.mtime {
		return;
	}

	match fs::read(REVOKED_PATH.as_str()) {
		Ok(bytes) => match serde_json::from_slice::<HashMap<String, u64>>(&bytes) {
			Ok(table) => {
				cache.mtime = mtime;
				cache.table = table;
			},
			// Keep refusing whatever we already knew about, and retry on the
			// next change: a corrupt file must not silently un-revoke anyone.
			Err(err) => error!("Parsing {}: {err}", REVOKED_PATH.as_str()),
		},
		Err(_) => {
			cache.mtime = mtime;
			cache.table.clear();
		},
	}
}

/// The second at or before which this user's tokens are refused.
///
/// `0` means the user has never been revoked.
pub fn revoked_at(user: &str) -> u64 {
	let now = get_secs();
	{
		let cache = CACHE.read().unwrap();
		if cache.checked == now {
			return cache.table.get(user).copied().unwrap_or(0);
		}
	}
	let mut cache = CACHE.write().unwrap();
	reload(&mut cache, now, false);
	cache.table.get(user).copied().unwrap_or(0)
}

/// Re-reads the table now, ignoring the once-a-second throttle.
///
/// [`publish`] already does this for the writing process; tests use it to
/// pick up a file they wrote by hand.
pub fn refresh() {
	let mut cache = CACHE.write().unwrap();
	reload(&mut cache, get_secs(), true);
}

/// Would a token issued at `iat` (RFC3339) still be accepted for `user`?
pub fn accepts(user: &str, iat: &str) -> bool {
	let watermark = revoked_at(user);
	if watermark == 0 {
		return true;
	}
	match OffsetDateTime::parse(iat, &Rfc3339) {
		Ok(iat) => iat.unix_timestamp().max(0) as u64 > watermark,
		// A revoked user holding a token we can't date is refused, not
		// trusted. Every token we mint carries an `iat`.
		Err(_) => false,
	}
}

/// The same question a live websocket has to keep asking about itself.
///
/// A socket authenticates once, at upgrade; [`accepts`] is what
/// [`authenticate`](crate::validate::authenticate) asks per request, and
/// this hands the identical check to [`common::socket::SocketOpts::valid`]
/// so a connection that outlives its credential closes instead of streaming
/// on. Cheap by construction: [`revoked_at`] stats the file at most once a
/// second, and the ping tick is every twenty.
pub fn still_valid(claims: &UserClaims) -> Box<dyn Fn() -> bool + Send + Sync> {
	let (user, iat) = (claims.user.clone(), claims.iat.clone());
	Box::new(move || accepts(&user, &iat))
}

/// Writes the table out, tmp-then-rename like `common::init::save_db`, and
/// makes this process see it immediately.
///
/// Best-effort: a watermark we failed to write is logged, never propagated,
/// because the caller has already revoked in the DB.
pub fn publish(table: BTreeMap<String, u64>) {
	let path = REVOKED_PATH.as_str();
	if let Some(parent) = Path::new(path).parent() {
		fs::create_dir_all(parent).ok();
	}
	let tmp = format!("{path}.tmp");
	let data = serde_json::to_string(&table).unwrap();
	if let Err(err) = fs::write(&tmp, &data).and_then(|()| fs::rename(&tmp, path)) {
		error!("Writing {path}: {err}");
		return;
	}
	let mut cache = CACHE.write().unwrap();
	reload(&mut cache, get_secs(), true);
}
