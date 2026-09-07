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
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::UserClaims;

#[derive(Default)]
struct Cache {
	/// Second we last stat'd the file. We do that at most once a second,
	/// which bounds how stale a verifying slepau can be at one second.
	checked: u64,
	/// The stat the last reload acted on — `None` for a file that isn't
	/// there — so an unchanged file isn't re-read, and one that can't be
	/// read is complained about once per change rather than once a second.
	mtime: Option<SystemTime>,
	/// Whether a table has ever been read off the file. What tells a box
	/// that never had one (nothing revoked, honestly and quietly) from a
	/// file that went missing under a table already in force.
	loaded: bool,
	table: HashMap<String, u64>,
}

lazy_static! {
	static ref CACHE: RwLock<Cache> = RwLock::new(Cache::default());
}

/// The half-sentence every keep-last line ends on: what stays in force
/// while the file can't be read — said plainly when that is nothing.
fn kept(table: &HashMap<String, u64>) -> String {
	match table.len() {
		0 => "nothing was in force yet, so nobody is revoked until it can be read".into(),
		n => format!("keeping the {n} revocation(s) already in force"),
	}
}

/// Re-reads the file if its stat moved (or `force`). Whatever goes wrong
/// on the way — gone, unreadable, unparsable — the table already in force
/// stays: a file this process can't read is not a file that says nobody
/// is revoked, and that direction of error must never widen who gets in.
/// Only a file that has never existed here means "nothing revoked".
fn reload(cache: &mut Cache, now: u64, force: bool) {
	cache.checked = now;
	let path = REVOKED_PATH.as_str();

	let mtime = fs::metadata(path).and_then(|m| m.modified()).ok();
	if !force && mtime == cache.mtime {
		return;
	}
	// Stamped before the read, whichever way it goes, so a file that can't
	// be read is complained about once per change and retried on the next.
	cache.mtime = mtime;

	match fs::read(path) {
		Ok(bytes) => match serde_json::from_slice::<HashMap<String, u64>>(&bytes) {
			Ok(table) => {
				cache.table = table;
				cache.loaded = true;
			},
			Err(err) => error!("Parsing {path}: {err}; {}.", kept(&cache.table)),
		},
		Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
			// A box that never had the file is a box with nobody revoked; a
			// file that went missing under a loaded table is not.
			if cache.loaded {
				error!(
					"{path} is gone; {}. A missing file un-revokes nobody.",
					kept(&cache.table)
				);
			}
		},
		Err(err) => error!("Reading {path}: {err}; {}.", kept(&cache.table)),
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
/// Replaces the file: what a revoke does, on the pen, where the DB is the
/// whole truth. Boot folds instead — [`merge`].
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

/// Folds the DB's watermarks into the file, max per user, and makes this
/// process see it. What boot does — never [`publish`], which replaces: on
/// the box that holds auth's pen the file is the DB's own projection, but
/// on every other box `common::gossip::absorb_watermark` max-merges the
/// pen's carried watermark into the same file, and this DB learns of a
/// revocation only when the head carrying it lands. Replacing the file at
/// boot un-revoked whoever gossip alone had refused, until the pen signed
/// a newer watermark. Max is the fold because a mark only ever advances:
/// the file's copy and the DB's can disagree only by one being behind.
pub fn merge(table: BTreeMap<String, u64>) {
	let path = REVOKED_PATH.as_str();
	let mut merged: BTreeMap<String, u64> = match fs::read(path) {
		Ok(bytes) => match serde_json::from_slice(&bytes) {
			Ok(held) => held,
			// Corrupt bytes are provably not a table — nothing in them is
			// kept by keeping them — and the DB's own marks are the repair.
			Err(err) => {
				error!("Parsing {path}: {err}. Writing it again from what the DB knows.");
				Default::default()
			},
		},
		// A box that never had one starts from the DB alone.
		Err(err) if err.kind() == std::io::ErrorKind::NotFound => Default::default(),
		Err(err) => {
			// Present and unreadable: the bytes may be perfect and merely not
			// ours to read, and a rename over them would drop the marks gossip
			// carried in — the loss this fold exists to end. The file stays
			// for a human; the DB's word holds at this door meanwhile.
			error!(
				"Reading {path}: {err}. Left as is — writing over it would drop what it \
				 holds. Refusing what the DB knows meanwhile; the file needs a look."
			);
			let mut cache = CACHE.write().unwrap();
			for (user, mark) in table {
				let held = cache.table.entry(user).or_insert(0);
				*held = (*held).max(mark);
			}
			// Said once: the next stat finds the same file and doesn't re-read.
			cache.mtime = fs::metadata(path).and_then(|m| m.modified()).ok();
			return;
		},
	};
	// FED-10: the same max-fold as `common::gossip::absorb_watermark`'s;
	// one helper in `common` once the counter rewrite lands.
	for (user, mark) in table {
		let held = merged.entry(user).or_insert(0);
		*held = (*held).max(mark);
	}
	publish(merged);
}
