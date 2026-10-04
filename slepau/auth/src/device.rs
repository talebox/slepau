//! The device registry: whose signing key is this?
//!
//! A token says what you may *read*; a device key says who *wrote* this.
//! Authorship used to be implicit in the authenticated socket a write
//! arrived on, which is true exactly as long as every write arrives on the
//! socket that made it — and stops being true the first time one phone
//! carries another's entry home (`docs/talebox_implementation.md`, D1).
//!
//! So each device mints an Ed25519 pair once ([`client::secret::DeviceKey`]),
//! signs every entry it journals, and enrols the public half here. The
//! table is the *other* half of the answer: a signature proves a key wrote
//! something, and this says which member that key belongs to.
//!
//! Shaped exactly like [`crate::revoke`], deliberately: a file beside the
//! keys, written by auth, read by every slepau on the box, cached against
//! its mtime and re-read at most once a second. A missing file means "no
//! devices are known", and a box that never had one behaves exactly as it
//! did before there were any.
//!
//! What this is **not**: authority. An unknown key is not a refusal — the
//! token is still what says who you are, and a member writing at a box
//! that has never seen their device is a Saturday at the campsite, not an
//! intrusion. A key that is known and belongs to *somebody else* is
//! another matter, and that one is a refusal.

use std::{
	collections::{BTreeMap, HashMap},
	fs,
	path::PathBuf,
	sync::RwLock,
	time::SystemTime,
};

use common::utils::{LockRecover, get_secs};
use lazy_static::lazy_static;
use log::error;

/// Where the registry lives: `<home>/devices.json` ([`common::home::file`]),
/// flat in the box's home beside `revoked.json` — every slepau on the box
/// resolves it identically, and that is now one rule in one place rather
/// than a folder each of them agreed about by spelling.
fn path() -> PathBuf { common::home::file("devices.json") }

/// Most devices we keep per member.
///
/// A phone, a laptop, a tablet, and room for the ones that came before
/// them. Older keys fall off the front, and a device whose key was dropped
/// enrols again the next time it logs in — losing one costs a
/// re-enrolment, never a write.
pub const DEVICES_MAX: usize = 8;

#[derive(Default)]
struct Cache {
	/// Second we last stat'd the file. We do that at most once a second,
	/// which bounds how stale a verifying slepau can be at one second.
	checked: u64,
	mtime: Option<SystemTime>,
	/// Device public key (hex) -> user name
	table: HashMap<String, String>,
}

lazy_static! {
	static ref CACHE: RwLock<Cache> = RwLock::new(Cache::default());
}

fn reload(cache: &mut Cache, now: u64, force: bool) {
	cache.checked = now;

	let mtime = fs::metadata(path()).and_then(|m| m.modified()).ok();
	if !force && mtime == cache.mtime {
		return;
	}

	match fs::read(path()) {
		Ok(bytes) => match serde_json::from_slice::<HashMap<String, String>>(&bytes) {
			Ok(table) => {
				cache.mtime = mtime;
				cache.table = table;
			},
			// Keep whatever we already knew and retry on the next change: a
			// corrupt file must not silently un-name everybody's devices.
			Err(err) => error!("Parsing {}: {err}", path().display()),
		},
		Err(_) => {
			cache.mtime = mtime;
			cache.table.clear();
		},
	}
}

/// **Whose device is this?** `None` means nobody here has ever seen it.
pub fn user_of(device: &str) -> Option<String> {
	let now = get_secs();
	{
		let cache = CACHE.rlock();
		if cache.checked == now {
			return cache.table.get(device).cloned();
		}
	}
	let mut cache = CACHE.wlock();
	reload(&mut cache, now, false);
	cache.table.get(device).cloned()
}

/// What a door does with a signed write, in one call.
///
/// - `Ok(None)` — nothing was signed, or the device is a stranger here.
///   The socket's token is the only thing that says who this is, exactly
///   as it was before D1.
/// - `Ok(Some(device))` — `user` wrote it and proved it. Provenance.
/// - `Err(reason)` — the proof is *wrong*: a signature that doesn't cover
///   what it rode with, or a key this box knows belongs to somebody else.
///   A door refuses these; they are the two things a carrier could try.
pub fn attribute(
	entry: &client::journal::Entry,
	user: &str,
) -> Result<Option<String>, String> {
	let Some(claimed) = entry.device.as_deref() else {
		return Ok(None);
	};
	let Some(device) = entry.signed_by() else {
		return Err(format!(
			"This write claims device {} and doesn't prove it. Nothing was changed.",
			client::secret::device_id(claimed).unwrap_or_else(|| "?".into())
		));
	};
	match user_of(device) {
		Some(owner) if owner == user => Ok(Some(device.to_owned())),
		Some(owner) => Err(format!(
			"Device {} is {owner}'s, and this arrived as {user}'s. Nothing was changed.",
			client::secret::device_id(device).unwrap_or_else(|| "?".into())
		)),
		// A device this box has never met. Everything else about the write
		// still holds, and the family is not told their own phone is a
		// forgery because they drove somewhere new.
		None => Ok(None),
	}
}

/// Re-reads the table now, ignoring the once-a-second throttle.
///
/// [`publish`] already does this for the writing process; tests use it to
/// pick up a file they wrote by hand.
pub fn refresh() {
	let mut cache = CACHE.wlock();
	reload(&mut cache, get_secs(), true);
}

/// Writes the table out, tmp-then-rename like [`crate::revoke::publish`],
/// and makes this process see it immediately.
///
/// Best-effort: a table we failed to write is logged, never propagated —
/// the caller has already recorded the device in the DB, which is the
/// source of truth this file is only a projection of.
pub fn publish(table: BTreeMap<String, String>) {
	let file = path();
	if let Some(parent) = file.parent().filter(|p| !p.as_os_str().is_empty()) {
		fs::create_dir_all(parent).ok();
	}
	let tmp = file.with_extension("json.tmp");
	let data = serde_json::to_string(&table).unwrap();
	if let Err(err) = fs::write(&tmp, &data).and_then(|()| fs::rename(&tmp, &file)) {
		error!("Writing {}: {err}", file.display());
		return;
	}
	let mut cache = CACHE.wlock();
	reload(&mut cache, get_secs(), true);
}

/// Names one device without a DB row to project.
///
/// [`publish`] is the production path: auth holds the source of truth and
/// writes the whole table. This is the seam for everything else that has
/// to say "this key is nina's" — chiefly tests, which are several stories
/// sharing one file, so this **merges** instead of replacing.
pub fn enroll(device: &str, user: &str) {
	let mut cache = CACHE.wlock();
	reload(&mut cache, get_secs(), true);
	cache.table.insert(device.to_owned(), user.to_owned());
	let table: BTreeMap<&String, &String> = cache.table.iter().collect();
	let file = path();
	if let Some(parent) = file.parent().filter(|p| !p.as_os_str().is_empty()) {
		fs::create_dir_all(parent).ok();
	}
	let tmp = file.with_extension("json.tmp");
	let data = serde_json::to_string(&table).unwrap();
	if let Err(err) = fs::write(&tmp, &data).and_then(|()| fs::rename(&tmp, &file)) {
		error!("Writing {}: {err}", file.display());
		return;
	}
	// Ours now, so the next read doesn't have to go to disk to agree
	cache.mtime = fs::metadata(path()).and_then(|m| m.modified()).ok();
}

/// Is this a device key at all? 32 bytes, hex — the shape
/// [`client::secret::DeviceKey::public`] mints.
pub fn is_key(v: &str) -> bool { client::secret::device_id(v).is_some() }
