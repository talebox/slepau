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

/// Where the watermarks live: `<home>/revoked.json`
/// ([`common::gossip::revoked_path`]), flat in the box's home between its
/// keys and its registries. Every slepau on the box resolves it identically
/// because the name is written down once, in one module, and not because
/// they all happen to spell a `keys/` folder the same way. A missing file
/// means "nothing revoked", so a box that never had one behaves exactly as
/// it did before.
///
/// Owned by `common::gossip` since D5, because the gossip plane max-merges
/// a carried watermark into the same file — one path, defined once. Every
/// write to it, here and there, is a [`common::gossip::RevokedEdit`]: one
/// lock, one read-modify-write, and the register's counter in the body.
pub use common::gossip::revoked_path;
use common::{
	gossip::{Found, Revoked, RevokedEdit},
	utils::{LockRecover, get_secs},
};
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
	stamp: Option<Stamp>,
	/// Whether a table has ever been read off the file. What tells a box
	/// that never had one (nothing revoked, honestly and quietly) from a
	/// file that went missing under a table already in force.
	loaded: bool,
	table: HashMap<String, u64>,
}

/// A file's stat, as far as "did it change" goes.
///
/// The mtime alone is not it: a `chmod`, or a restore that swaps the inode
/// and keeps the timestamp, moves only the *ctime* — and that is exactly
/// the change that turns a file this process couldn't read into one it
/// can. Keyed on the mtime alone, a failed read was retried only on the
/// next *content* change, which for a permissions problem is never
/// (FED-10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
	modified: SystemTime,
	#[cfg(unix)]
	changed: (i64, i64),
}

fn stamp(path: &Path) -> Option<Stamp> {
	let meta = fs::metadata(path).ok()?;
	Some(Stamp {
		modified: meta.modified().ok()?,
		#[cfg(unix)]
		changed: {
			use std::os::unix::fs::MetadataExt;
			(meta.ctime(), meta.ctime_nsec())
		},
	})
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
	let path = revoked_path();

	let stamp = stamp(&path);
	if !force && stamp == cache.stamp {
		return;
	}
	// Stamped before the read, whichever way it goes, so a file that can't
	// be read is complained about once per change and retried on the next
	// — where a change is anything the ctime notices, a `chmod` included.
	cache.stamp = stamp;

	match fs::read(&path) {
		// Today's shape — a counter and a table. The counter is the
		// writers' business, a reader wants the table.
		Ok(bytes) => match serde_json::from_slice::<Revoked>(&bytes) {
			Ok(revoked) => {
				cache.table = revoked.table.into_iter().collect();
				cache.loaded = true;
			},
			Err(err) => error!("Parsing {}: {err}; {}.", path.display(), kept(&cache.table)),
		},
		Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
			// A box that never had the file is a box with nobody revoked; a
			// file that went missing under a loaded table is not.
			if cache.loaded {
				error!(
					"{} is gone; {}. A missing file un-revokes nobody.",
					path.display(),
					kept(&cache.table)
				);
			}
		},
		Err(err) => error!("Reading {}: {err}; {}.", path.display(), kept(&cache.table)),
	}
}

/// The second at or before which this user's tokens are refused.
///
/// `0` means the user has never been revoked.
pub fn revoked_at(user: &str) -> u64 {
	let now = get_secs();
	{
		let cache = CACHE.rlock();
		if cache.checked == now {
			return cache.table.get(user).copied().unwrap_or(0);
		}
	}
	let mut cache = CACHE.wlock();
	reload(&mut cache, now, false);
	cache.table.get(user).copied().unwrap_or(0)
}

/// Re-reads the table now, ignoring the once-a-second throttle.
///
/// [`publish`] already does this for the writing process; tests use it to
/// pick up a file they wrote by hand.
pub fn refresh() {
	let mut cache = CACHE.wlock();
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

/// Writes the table out — one [`RevokedEdit`], under the lock every writer
/// of the file takes, with the register's counter moved on — and makes
/// this process see it immediately.
///
/// Replaces the table: what a revoke does, on the pen, where the DB is the
/// whole truth. Boot folds instead — [`merge`].
///
/// Best-effort: a watermark we failed to write is logged, never propagated,
/// because the caller has already revoked in the DB. A file that is there
/// and can't be read is one of those failures — see [`RevokedEdit`] for
/// why nothing is renamed over it.
pub fn publish(table: BTreeMap<String, u64>) {
	let path = revoked_path();
	if let Err(err) = RevokedEdit::open().and_then(|edit| edit.write(table)) {
		error!("Writing {}: {err}", path.display());
		return;
	}
	let mut cache = CACHE.wlock();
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
///
/// Read, fold and write happen under the file's lock, so an absorb landing
/// in between can no longer lose its mark until the next carry — and a
/// fold that moves nothing writes nothing, so a boot is not a new
/// register for every carrier to pick up.
pub fn merge(table: BTreeMap<String, u64>) {
	let path = revoked_path();
	let edit = match RevokedEdit::open() {
		Ok(edit) => edit,
		Err(err) => {
			// Present and unreadable: the bytes may be perfect and merely not
			// ours to read, and a rename over them would drop the marks gossip
			// carried in — the loss this fold exists to end. The file stays
			// for a human; the DB's word holds at this door meanwhile.
			error!(
				"Reading {}: {err}. Left as is — writing over it would drop what it \
				 holds. Refusing what the DB knows meanwhile; the file needs a look.",
				path.display()
			);
			let mut cache = CACHE.wlock();
			for (user, mark) in table {
				let held = cache.table.entry(user).or_insert(0);
				*held = (*held).max(mark);
			}
			// Said once: the next stat finds the same file and doesn't re-read
			// — until something about it changes, a `chmod` included.
			cache.stamp = stamp(&path);
			return;
		},
	};
	if let Found::Corrupt { why, .. } = &edit.found {
		// Corrupt bytes are provably not a table — nothing in them is kept
		// by keeping them — and the DB's own marks are the repair.
		error!(
			"Parsing {}: {why}. Writing it again from what the DB knows.",
			path.display()
		);
	}
	let mut merged = Revoked {
		counter: 0,
		table: edit.table(),
	};
	let moved = merged.fold(&table);
	if !(moved.is_empty() && edit.holds(&merged.table))
		&& let Err(err) = edit.write(merged.table)
	{
		error!("Writing {}: {err}", path.display());
		return;
	}
	let mut cache = CACHE.wlock();
	reload(&mut cache, get_secs(), true);
}
