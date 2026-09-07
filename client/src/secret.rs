//! Where the token — and the device's own name — live.
//!
//! The core holds exactly **one** token: the one for the configured home
//! node. That's what makes chapter 2's switch to public verification a
//! 401 → login round-trip rather than a migration.
//!
//! The honest floor, and what ships here, is a file in the app's private
//! data dir with owner-only permissions, sitting behind whatever
//! full-disk encryption the device has. Platform keystores (Android
//! Keystore, Secret Service, Keychain) are strictly better where they
//! exist and vary wildly where they don't; the app layer swaps them in by
//! implementing [`TokenStore`], so nothing above this file has to care.
//!
//! Beside it lives the other thing this device holds: a [`DeviceKey`].
//! A token says *what you may read*; the key says *who wrote this*. They
//! are deliberately different questions — see [`DeviceKey`] for the line
//! this key never crosses.

use std::{
	fs,
	io::{self, ErrorKind, Write},
	path::{Path, PathBuf},
};

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use log::{info, warn};
use proquint::Quintable;

/// Read/write access to the one token, whoever ends up holding it
pub trait TokenStore {
	fn get(&self) -> Option<String>;
	fn set(&self, token: &str) -> io::Result<()>;
	fn clear(&self) -> io::Result<()>;
}

/// Owner-only file in the app data dir
pub struct FileToken {
	path: PathBuf,
}

impl FileToken {
	pub fn new(path: impl Into<PathBuf>) -> Self { Self { path: path.into() } }
}

impl TokenStore for FileToken {
	fn get(&self) -> Option<String> {
		match fs::read_to_string(&self.path) {
			Ok(v) => {
				let v = v.trim().to_owned();
				(!v.is_empty()).then_some(v)
			},
			Err(err) => {
				if err.kind() != ErrorKind::NotFound {
					warn!("Couldn't read token at '{}': {err}", self.path.display());
				}
				None
			},
		}
	}
	fn set(&self, token: &str) -> io::Result<()> {
		if let Some(dir) = self.path.parent() {
			fs::create_dir_all(dir)?;
		}
		write_restricted(&self.path, token.as_bytes())
	}
	fn clear(&self) -> io::Result<()> { remove_if_there(&self.path) }
}

/// `0600` from the first byte — never a window where a secret sits readable
/// under the process umask — and tmp+rename, the same dance as the journal
/// and the cache: a crash mid-write leaves the previous key whole, where a
/// torn one is an identity [`DeviceKey::open`] re-mints over and a device
/// that has to enrol again. The permission guarantee is
/// `pool::seal::write_key`'s, re-stated here because `pool` must never be a
/// client dependency.
fn write_restricted(path: &Path, bytes: &[u8]) -> io::Result<()> {
	write_restricted_with(path, |file| file.write_all(bytes))
}

/// [`write_restricted`] with the bytes supplied by `fill`, so a test can
/// make the write die halfway and look at what is left.
fn write_restricted_with(
	path: &Path,
	fill: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
	let tmp = tmp_path(path);
	let filled = create_restricted(&tmp).and_then(|mut file| {
		fill(&mut file)?;
		file.sync_all()
	});
	if let Err(err) = filled {
		// Nothing half-written stays beside the secret
		fs::remove_file(&tmp).ok();
		return Err(err);
	}
	fs::rename(&tmp, path)?;
	if let Some(dir) = path.parent() {
		if let Ok(dir) = fs::File::open(dir) {
			dir.sync_all().ok();
		}
	}
	Ok(())
}

/// A fresh, owner-only file at `path`. A leftover from a killed write keeps
/// its old permissions through `create`, so it is removed rather than
/// reused.
#[cfg(unix)]
fn create_restricted(path: &Path) -> io::Result<fs::File> {
	use std::os::unix::fs::OpenOptionsExt;
	remove_if_there(path)?;
	fs::File::options()
		.write(true)
		.create_new(true)
		.mode(0o600)
		.open(path)
}
#[cfg(not(unix))]
fn create_restricted(path: &Path) -> io::Result<fs::File> {
	remove_if_there(path)?;
	fs::File::create(path)
}

fn remove_if_there(path: &Path) -> io::Result<()> {
	match fs::remove_file(path) {
		Err(err) if err.kind() != ErrorKind::NotFound => Err(err),
		_ => Ok(()),
	}
}

/// `<name>.tmp`, a sibling so the rename stays inside one filesystem.
fn tmp_path(path: &Path) -> PathBuf {
	let mut name = path.file_name().unwrap_or_default().to_os_string();
	name.push(".tmp");
	path.with_file_name(name)
}

// ── what a token says about itself ─────────────────────────────────────

/// The claims a token carries, **read, not verified**: they ride in the
/// clear beside their signature, and the only questions this answers are
/// "whose is it" and "when does it run out" — for a status line and for
/// deciding when to ask for a fresh one. A forged answer could only make a
/// renewal needlessly eager; the node verifies, always.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claims {
	pub user: String,
	/// Issued at, seconds — absent on a token minted before it was written.
	pub iat: Option<u64>,
	/// Expires at, seconds.
	pub exp: u64,
}

impl Claims {
	/// How long this session was minted for, when the token says.
	pub fn life(&self) -> Option<u64> { self.iat.map(|iat| self.exp.saturating_sub(iat)) }

	pub fn expired_at(&self, now: u64) -> bool { now >= self.exp }
}

/// Reads a PASETO v4.public token's claims. `None` for anything that isn't
/// one, or one with no expiry.
pub fn claims(token: &str) -> Option<Claims> {
	let payload = token.strip_prefix("v4.public.")?.split('.').next()?;
	let bytes = BASE64_URL_SAFE_NO_PAD.decode(payload).ok()?;
	// The last 64 bytes are the signature; the rest is the claims JSON.
	let json = bytes.get(..bytes.len().checked_sub(64)?)?;
	let json: serde_json::Value = serde_json::from_slice(json).ok()?;
	Some(Claims {
		user: json
			.get("user")
			.and_then(|v| v.as_str())
			.unwrap_or_default()
			.to_owned(),
		iat: json.get("iat").and_then(|v| rfc3339_secs(v.as_str()?)),
		exp: rfc3339_secs(json.get("exp")?.as_str()?)?,
	})
}

/// RFC3339 → UNIX seconds, UTC. Tiny on purpose: this crate builds for
/// Android and doesn't carry a date library for one comparison a day.
/// Offsets other than `Z`/`+00:00` are read as UTC, which for a refresh
/// horizon of hours errs by at most a timezone.
pub(crate) fn rfc3339_secs(s: &str) -> Option<u64> {
	let (date, time) = s.split_once('T')?;
	let mut date = date.split('-');
	let (y, m, d) = (
		date.next()?.parse::<i64>().ok()?,
		date.next()?.parse::<u64>().ok()?,
		date.next()?.parse::<u64>().ok()?,
	);
	if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
		return None;
	}
	let (h, min, sec) = (
		time.get(0..2)?.parse::<u64>().ok()?,
		time.get(3..5)?.parse::<u64>().ok()?,
		time.get(6..8)?.parse::<u64>().ok()?,
	);
	// Days since the epoch, by the civil-from-days arithmetic everyone uses.
	let y = if m <= 2 { y - 1 } else { y };
	let era = if y >= 0 { y } else { y - 399 } / 400;
	let yoe = (y - era * 400) as u64;
	let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
	let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
	let days = era * 146_097 + doe as i64 - 719_468;
	u64::try_from(days * 86_400 + (h * 3_600 + min * 60 + sec) as i64).ok()
}

// ── the device's own name ──────────────────────────────────────────────

/// This device's identity key: an Ed25519 pair minted once and kept for
/// as long as the app data dir survives.
///
/// **It signs, and it never opens anything.** Authorship is implicit in an
/// authenticated socket only for as long as every write arrives on the
/// socket that made it; the moment one phone relays another's entry the
/// owner cannot take the carrier's word for it. So the entry carries its
/// own proof and the socket stops being the evidence.
///
/// Custody does not move a millimetre for this: this is an *identity* key,
/// never a read key. A device holding one can prove what it wrote and can
/// still unseal nothing — the family key and the pen stay where they were
/// (`docs/talebox_implementation.md`, "What this spends").
///
/// Raw 32 bytes at `0600`, the same on-disk convention as every other key
/// this repo writes (`pool::seal::write_key`); one `keys/` grammar, not
/// two.
pub struct DeviceKey {
	key: SigningKey,
	/// The public half, lowercase hex — what auth's registry is keyed by
	/// and what rides on every entry.
	public: String,
}

impl DeviceKey {
	/// A fresh identity, on nobody's disk yet.
	pub fn mint() -> Self { Self::from(SigningKey::from_bytes(&rand::random())) }

	/// Opens the key at `path`, minting and persisting one if there isn't a
	/// readable key there.
	///
	/// A file we can't read as a key is re-minted, loudly, rather than
	/// fatal: this device then enrols again at its next login and life goes
	/// on. Nothing a person can see is lost — a device key proves who wrote
	/// something, and losing it costs a re-enrolment, not data.
	pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
		let path = path.as_ref();
		match fs::read(path) {
			Ok(bytes) => match <[u8; 32]>::try_from(bytes.as_slice()) {
				Ok(bytes) => return Ok(Self::from(SigningKey::from_bytes(&bytes))),
				Err(_) => warn!(
					"Device key at '{}' isn't 32 bytes; minting a fresh one.",
					path.display()
				),
			},
			Err(err) if err.kind() != ErrorKind::NotFound => warn!(
				"Couldn't read the device key at '{}': {err}. Minting a fresh one.",
				path.display()
			),
			Err(_) => {},
		}
		let key = Self::mint();
		if let Some(dir) = path.parent() {
			if !dir.as_os_str().is_empty() {
				fs::create_dir_all(dir)?;
			}
		}
		write_restricted(path, &key.key.to_bytes())?;
		info!("Minted device {} at '{}'.", key.id(), path.display());
		Ok(key)
	}

	/// The public half, lowercase hex. This is the name auth records.
	pub fn public(&self) -> &str { &self.public }

	/// The short name a human (or a log line) reads: [`device_id`] of the
	/// public half.
	pub fn id(&self) -> String { device_id(&self.public).unwrap_or_default() }

	/// Signs `payload`, hex.
	pub fn sign(&self, payload: &[u8]) -> String {
		hex::encode(self.key.sign(payload).to_bytes())
	}

	/// X25519 agreement against another party's point — the receiving half
	/// of [`crate::envelope::Envelope::unseal`], kept here so the raw key
	/// never leaves this module. Identity keys double as sealing targets
	/// (same curve, one key on disk); what this device can now open is only
	/// what was addressed to it, so custody does not move for this either.
	pub(crate) fn agree(
		&self,
		theirs: &curve25519_dalek::MontgomeryPoint,
	) -> curve25519_dalek::MontgomeryPoint {
		theirs.mul_clamped(self.key.to_scalar_bytes())
	}
}

impl From<SigningKey> for DeviceKey {
	fn from(key: SigningKey) -> Self {
		let public = hex::encode(key.verifying_key().to_bytes());
		Self { key, public }
	}
}

impl std::fmt::Debug for DeviceKey {
	/// The public half only — a secret that prints itself ends up in a log.
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		write!(f, "DeviceKey({})", self.id())
	}
}

/// Does `sig` (hex) verify over `payload` under `public` (hex)?
///
/// Anything malformed — either string, either length — is a plain `false`.
/// A verifier's answer to garbage is "no", never a panic and never an
/// error a caller might log and continue past.
pub fn verify(public: &str, payload: &[u8], sig: &str) -> bool {
	let (Some(public), Some(sig)) = (key_bytes(public), sig_bytes(sig)) else {
		return false;
	};
	let Ok(key) = VerifyingKey::from_bytes(&public) else {
		return false;
	};
	key.verify(payload, &Signature::from_bytes(&sig)).is_ok()
}

/// The short, human-readable name of a device: the first four bytes of its
/// public key as a proquint (`babab-dabab`).
///
/// A public key is already 32 random-looking bytes, so no hash buys
/// anything here. It is a *label*, never a credential — verification
/// always uses the whole key — and it exists because vreji's provenance
/// records and the family's screens have to name a device in something a
/// person can read out loud. `None` if the key isn't one.
pub fn device_id(public: &str) -> Option<String> { Some(device_num(public)?.to_quint()) }

/// [`device_id`] as the number behind it, for the one consumer that needs
/// a number: vreji's records are columns, and its id column is a `u64`
/// that renders as a proquint on the way out.
pub fn device_num(public: &str) -> Option<u32> {
	let bytes = key_bytes(public)?;
	Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn key_bytes(public: &str) -> Option<[u8; 32]> {
	hex::decode(public).ok()?.try_into().ok()
}

fn sig_bytes(sig: &str) -> Option<[u8; 64]> { hex::decode(sig).ok()?.try_into().ok() }

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_env::TmpDir;

	fn tmp(name: &str) -> TmpDir { TmpDir::new("client_secret", name) }

	#[test]
	fn holds_exactly_one_token() {
		let dir = tmp("one");
		let path = dir.join("token");
		let store = FileToken::new(&path);
		assert_eq!(store.get(), None, "nothing stored yet");

		store.set("v4.local.first").unwrap();
		assert_eq!(store.get().as_deref(), Some("v4.local.first"));
		// A re-login replaces it; there is never a second one
		store.set("v4.local.second").unwrap();
		assert_eq!(store.get().as_deref(), Some("v4.local.second"));

		store.clear().unwrap();
		assert_eq!(store.get(), None);
		// Clearing what isn't there is not an error
		store.clear().unwrap();
	}

	#[cfg(unix)]
	#[test]
	fn the_file_is_owner_only() {
		use std::os::unix::fs::PermissionsExt;
		let dir = tmp("perms");
		let path = dir.join("token");
		FileToken::new(&path).set("v4.local.tok").unwrap();
		let mode = fs::metadata(&path).unwrap().permissions().mode();
		assert_eq!(mode & 0o777, 0o600);
	}

	#[test]
	fn an_empty_file_is_no_token() {
		let dir = tmp("empty");
		let store = FileToken::new(&dir.join("token"));
		store.set("   \n").unwrap();
		assert_eq!(store.get(), None);
	}

	#[test]
	fn a_tokens_claims_read_without_verifying() {
		let json =
			r#"{"user":"john","iat":"2026-08-09T12:00:00Z","exp":"2026-08-10T12:00:00Z"}"#;
		let mut bytes = json.as_bytes().to_vec();
		bytes.extend_from_slice(&[0u8; 64]);
		let token = format!("v4.public.{}", BASE64_URL_SAFE_NO_PAD.encode(bytes));
		let c = claims(&token).unwrap();
		assert_eq!(c.user, "john");
		assert_eq!(c.exp, 1_786_276_800 + 86_400);
		assert_eq!(c.life(), Some(86_400));
		assert!(!c.expired_at(1_786_276_800 + 86_399));
		assert!(c.expired_at(1_786_276_800 + 86_400));
		assert_eq!(claims("v4.local.nope"), None);
		assert_eq!(claims("v4.public.!!!"), None);
	}

	#[test]
	fn a_device_keeps_its_name_across_restarts() {
		let dir = tmp("device");
		let path = dir.join("device.key");
		let first = DeviceKey::open(&path).unwrap();
		// The app restarts; the device is the same device, or every entry it
		// ever signed stops being attributable to it
		let again = DeviceKey::open(&path).unwrap();
		assert_eq!(first.public(), again.public());
		assert_eq!(first.id(), again.id());
		assert_eq!(first.public().len(), 64, "32 bytes, hex");
		assert_ne!(first.public(), DeviceKey::mint().public());
	}

	#[cfg(unix)]
	#[test]
	fn the_device_key_is_owner_only() {
		use std::os::unix::fs::PermissionsExt;
		let dir = tmp("device_perms");
		let path = dir.join("device.key");
		DeviceKey::open(&path).unwrap();
		let mode = fs::metadata(&path).unwrap().permissions().mode();
		assert_eq!(mode & 0o777, 0o600);
		assert_eq!(fs::read(&path).unwrap().len(), 32, "raw bytes, like keys/");
	}

	/// **CLIENT-6.** A write that dies halfway — a crash, a full disk —
	/// leaves the *previous* key whole. A torn key is one `open` re-mints
	/// over, and a re-minted key is a device that has to enrol again.
	#[test]
	fn a_write_that_dies_halfway_leaves_the_old_key_whole() {
		let dir = tmp("device_torn_write");
		let path = dir.join("device.key");
		let first = DeviceKey::open(&path).unwrap();

		let died = write_restricted_with(&path, |file| {
			file.write_all(&[7u8; 16])?;
			Err(io::Error::other("the power went"))
		});
		assert!(died.is_err());

		assert_eq!(
			DeviceKey::open(&path).unwrap().public(),
			first.public(),
			"the key on disk is still the key; a torn one would have been re-minted"
		);
		assert_eq!(fs::read(&path).unwrap().len(), 32);
		assert_eq!(
			files(&dir),
			["device.key"],
			"nothing half-written stays beside it"
		);
	}

	#[test]
	fn a_leftover_from_a_killed_write_is_replaced_never_read() {
		let dir = tmp("leftover");
		let path = dir.join("token");
		let store = FileToken::new(&path);
		store.set("v4.local.first").unwrap();
		// A killed write left its half beside the token
		fs::write(tmp_path(&path), b"v4.local.hal").unwrap();
		assert_eq!(store.get().as_deref(), Some("v4.local.first"));
		// The next write replaces it rather than reading it
		store.set("v4.local.second").unwrap();
		assert_eq!(store.get().as_deref(), Some("v4.local.second"));
		assert_eq!(files(&dir), ["token"]);
	}

	/// What is on disk in `dir`, by name.
	fn files(dir: &Path) -> Vec<String> {
		let mut names: Vec<String> = fs::read_dir(dir)
			.unwrap()
			.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
			.collect();
		names.sort();
		names
	}

	#[test]
	fn a_key_file_we_cant_read_is_re_minted_not_fatal() {
		let dir = tmp("device_torn");
		let path = dir.join("device.key");
		fs::write(&path, b"half a key").unwrap();
		let key = DeviceKey::open(&path).unwrap();
		// And it persisted, so the *next* boot is stable again
		assert_eq!(DeviceKey::open(&path).unwrap().public(), key.public());
	}

	#[test]
	fn a_signature_verifies_only_over_what_was_signed() {
		let key = DeviceKey::mint();
		let sig = key.sign(b"the packing list");
		assert!(verify(key.public(), b"the packing list", &sig));
		// Different bytes, another device, a mangled signature: all "no"
		assert!(!verify(key.public(), b"the packing lisT", &sig));
		assert!(!verify(
			DeviceKey::mint().public(),
			b"the packing list",
			&sig
		));
		assert!(!verify(key.public(), b"the packing list", "ff"));
		assert!(!verify("not a key", b"the packing list", &sig));
		assert!(!verify("", b"", ""));
	}

	#[test]
	fn a_device_id_is_a_proquint_a_human_can_read() {
		let key = DeviceKey::mint();
		let id = device_id(key.public()).unwrap();
		assert_eq!(id.len(), 11, "u32 proquint is 2 quints + separator");
		assert_eq!(id, key.id());
		assert_eq!(device_id("nonsense"), None);
	}
}
