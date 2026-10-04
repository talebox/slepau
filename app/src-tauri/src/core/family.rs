//! **The key, and the road to a box.** The app's half of `client::family`:
//! the store, the boot ladder, the invite blob, and the one cell every
//! connection is built over (`docs/family_client.md`, "Boot, key first").
//!
//! A family is a root public key and one signed record. The key arrives
//! typed (64 hex), as the invite blob `{root, secret?, at?}`
//! (`docs/family_directory.md`, W5), or baked into a per-family build —
//! never as an address. The record names the boxes; any box answers.
//!
//! This module owns the shell's *family* state: which cell is active, what
//! the chrome reads ([`FamilyInfo`]), the config every connection is built
//! from, and the switch that boots a key, swaps the leaves and restarts the
//! core. The per-family leaf paths themselves live in [`super::paths`].

use std::{
	path::{Path, PathBuf},
	sync::Arc,
};

use client::{
	MutexRecover,
	cache::Cache,
	conn::{Config, TlsFetch},
	family::{
		BootError, FamilyCell, Target,
		source::{AtBase, Directory, File, RecordSource, bases_from},
		store::Store,
	},
	record::family_name,
	secret::TokenStore,
};
use log::{info, warn};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::{Shell, paths, tavla_mirror::TavlaMirror};
use crate::blob_cache::BlobCache;

/// What the first-run screen and the chrome read: the family this shell
/// holds, where it dials, and whether there is a session for it.
#[derive(Clone, Debug, Serialize)]
pub struct FamilyInfo {
	/// The root public key in hex — the family's canonical ID. `None` is a
	/// fresh install, before any key was given.
	pub root: Option<String>,
	/// The spoken name (`losab_badub`) — a display string only.
	pub name: Option<String>,
	/// The base of the box the core is standing on (or will dial first).
	/// `None` with a `root` set is the key with no road yet.
	pub at: Option<String>,
	/// Do we hold a token? Not "is it still valid" — only a box can answer
	/// that, and it says so via [`super::Pending::state`].
	pub signed_in: bool,
}

/// One row of the identity card's family list: what a switch hands back (the
/// canonical root in hex), what a person reads (the spoken name), and which
/// one is running.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FamilyEntry {
	pub root: String,
	pub name: String,
	pub active: bool,
}

/// The invite blob's one spelling, `{root, secret?, at?}` — a mirror of the
/// CLI's `Invite` (`slepau/talebox/src/fed/join.rs`, the source of truth for
/// this shape). The app is its own cargo workspace, so the rule is mirrored
/// rather than shared: `deny_unknown_fields` is what refuses the old
/// five-field spelling by name, exactly as it does at a box's door.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Invite {
	/// Required in the blob; optional here only so a paste that lost it keeps
	/// the sentence that names the missing key.
	root: Option<String>,
	/// A joining *box's* one-time credential. A client logs in with its own
	/// account, so the app carries it no further — but it stays one of the
	/// blob's three names (G5's `secret?`).
	#[allow(dead_code)]
	secret: Option<String>,
	/// At most one road to knock on first.
	#[serde(default)]
	at: Option<String>,
}

/// What a human typed on the first-run screen: the family key in hex, or
/// the invite blob `{root, secret?, at?}`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Spec {
	pub(crate) root: [u8; 32],
	/// The invite's one road, when it carries one: where the record is
	/// fetched from and the box the first dial knocks on.
	pub(crate) at: Option<String>,
}

impl Spec {
	/// Parses what was pasted. The refusals read like sentences — they end
	/// up in front of a person verbatim.
	pub(crate) fn parse(text: &str) -> Result<Self, String> {
		let text = text.trim();
		if text.is_empty() {
			return Err("A family key (64 hex digits) or the invite an admin sent you.".into());
		}
		if text.starts_with('{') {
			let invite: Invite = serde_json::from_str(text)
				.map_err(|err| format!("That invite didn't read: {err}"))?;
			let root = invite.root.as_deref().ok_or_else(|| {
				"That invite carries no root key — copy the blob from the admin's screen."
					.to_owned()
			})?;
			let root = parse_root(root).ok_or_else(|| {
				"That invite's root isn't a 64-hex-digit family key.".to_owned()
			})?;
			let at = invite
				.at
				.as_deref()
				.map(str::trim)
				.filter(|v| !v.is_empty())
				.map(str::to_owned);
			return Ok(Self { root, at });
		}
		let root = parse_root(text)
			.ok_or_else(|| format!("'{text}' isn't a 64-hex-digit family key or an invite."))?;
		Ok(Self { root, at: None })
	}
}

/// 64 hex digits → 32 bytes. The typed key and the invite's `root` share
/// it, so a malformed key is refused once, by name.
pub(crate) fn parse_root(text: &str) -> Option<[u8; 32]> {
	let text = text.trim();
	if text.len() != 64 {
		return None;
	}
	let mut out = [0u8; 32];
	for (i, byte) in out.iter_mut().enumerate() {
		*byte = u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok()?;
	}
	Some(out)
}

/// The index in its display order, the running family marked. A free function
/// so a test can hand it a store; [`Shell::families`] supplies the live one.
pub(crate) fn family_entries(
	store: &Store,
	active: Option<[u8; 32]>,
) -> Vec<FamilyEntry> {
	store
		.families()
		.into_iter()
		.map(|entry| FamilyEntry {
			active: active == Some(entry.root),
			root: hex(&entry.root),
			name: entry.name,
		})
		.collect()
}

/// The root key in hex — `FamilyInfo.root`'s spelling.
pub(crate) fn hex(root: &[u8; 32]) -> String {
	const DIGITS: &[u8; 16] = b"0123456789abcdef";
	let mut out = String::with_capacity(64);
	for byte in root {
		out.push(DIGITS[(byte >> 4) as usize] as char);
		out.push(DIGITS[(byte & 0xf) as usize] as char);
	}
	out
}

/// The lane's road, read once at open: `TALEBOX_ROOT` (the key in hex) and
/// `TALEBOX_RECORD` (a record file handed around — `test app`, `app run`).
/// A runtime root wins over the family this install last chose, so a lane
/// can point the app somewhere without wiping its data dir.
#[derive(Clone, Debug, Default)]
pub(crate) struct Env {
	pub(crate) root: Option<[u8; 32]>,
	pub(crate) record: Option<PathBuf>,
}

impl Env {
	pub(crate) fn read() -> Self {
		let root = match std::env::var("TALEBOX_ROOT") {
			Ok(text) if !text.trim().is_empty() => match parse_root(&text) {
				Some(root) => Some(root),
				None => {
					warn!("TALEBOX_ROOT isn't 64 hex digits; ignoring it.");
					None
				},
			},
			_ => None,
		};
		let record = std::env::var("TALEBOX_RECORD")
			.ok()
			.map(|v| v.trim().to_owned())
			.filter(|v| !v.is_empty())
			.map(PathBuf::from);
		Self { root, record }
	}

	/// A test's open: no ambient lanes, no network.
	#[cfg(test)]
	pub(crate) fn none() -> Self { Self::default() }
}

/// A per-family build's key, baked at compile time
/// (`TALEBOX_EMBED_ROOT=<hex> cargo build`) — `docs/family.md`, "Finding a
/// family": the key is public, so embedding is harmless. A spelling of its
/// own, deliberately not the runtime `TALEBOX_ROOT`: the lanes export that
/// one around a dev build, and a throwaway stack's root must never be baked
/// into a binary. A runtime key, or the family this install last chose, wins
/// over this; a fresh install with neither boots here.
const EMBEDDED: Option<&str> = option_env!("TALEBOX_EMBED_ROOT");

pub(crate) fn embedded_root() -> Option<[u8; 32]> { EMBEDDED.and_then(parse_root) }

/// Boot from what is on disk and nothing that dials: a record file a lane
/// handed over, else the cache. The app must open offline — a stale record
/// heals through the first session's repair road (`RecordSource::AtBase`),
/// never by blocking the screen on a directory.
pub(crate) fn open_family(
	store: &Store,
	root: [u8; 32],
	record: Option<&Path>,
) -> Result<Arc<FamilyCell>, BootError> {
	let mut sources: Vec<Box<dyn RecordSource>> = Vec::new();
	if let Some(path) = record {
		sources.push(Box::new(File::new(path)));
	}
	FamilyCell::boot(store.clone(), &root, &sources)
}

/// The boot ladder's sources, in the order it tries them: the invite's `at`
/// first (it short-circuits rungs 1–2), then a record file a lane handed
/// over, then the directory list — `TALEBOX_DIRECTORY` replaces the
/// compiled default and an off value means ask nobody
/// (`docs/family_client.md`, "Boot, key first").
fn sources(at: Option<&str>) -> Vec<Box<dyn RecordSource>> {
	let mut sources: Vec<Box<dyn RecordSource>> = Vec::new();
	if let Some(at) = at {
		sources.push(Box::new(AtBase::with_fetch(at, Arc::new(TlsFetch))));
	}
	if let Ok(path) = std::env::var("TALEBOX_RECORD")
		&& !path.trim().is_empty()
	{
		sources.push(Box::new(File::new(path.trim())));
	}
	let configured = std::env::var("TALEBOX_DIRECTORY").ok();
	let bases = bases_from(configured.as_deref());
	if !bases.is_empty() {
		sources.push(Box::new(Directory::with_fetch(bases, Arc::new(TlsFetch))));
	}
	sources
}

/// The boot, on the blocking pool: the ladder's fetches are `std`-blocking
/// by design (TLS lives in `conn`'s fetcher), and this is called from a
/// Tauri command.
async fn boot_off_thread(
	store: Store,
	root: [u8; 32],
	sources: Vec<Box<dyn RecordSource>>,
) -> Result<Arc<FamilyCell>, String> {
	tokio::task::spawn_blocking(move || FamilyCell::boot(store, &root, &sources))
		.await
		.map_err(|err| format!("The boot didn't finish: {err}"))?
		.map_err(|err| err.to_string())
}

impl Shell {
	/// What the chrome reads: the active family, its first road, its token.
	pub fn family_info(&self) -> FamilyInfo {
		let root = self.active_root();
		FamilyInfo {
			root: root.map(|root| hex(&root)),
			name: root.map(|root| family_name(&root)),
			at: self.target().map(|target| target.base),
			signed_in: self.token().get().is_some(),
		}
	}

	/// What this install holds, display order — the switcher's list. The
	/// marked row is the shell's active family (the cell's root, or the key
	/// we hold with no road yet), not necessarily the index's newest stamp.
	pub fn families(&self) -> Vec<FamilyEntry> {
		family_entries(&self.store, self.active_root())
	}

	/// The active cell, when a family booted.
	pub(crate) fn family(&self) -> Option<Arc<FamilyCell>> { self.family.mlock().clone() }

	/// The family's root: the cell's, or the key we hold with no road yet.
	pub(crate) fn active_root(&self) -> Option<[u8; 32]> {
		if let Some(cell) = self.family.mlock().as_ref() {
			return Some(cell.root());
		}
		*self.pending.mlock()
	}

	/// The box the one-shot helpers try first: the one that answered most
	/// recently, else the first road the record offers.
	pub(crate) fn target(&self) -> Option<Target> {
		let cell = self.family.mlock().clone()?;
		cell.last_good().or_else(|| cell.first_target())
	}

	/// The whole dial plan, `last_good` first — what every one-shot walks
	/// (`docs/family_client.md`, "Dialing and failover").
	pub(crate) fn targets(&self) -> Vec<Target> {
		let Some(cell) = self.family() else {
			return Vec::new();
		};
		cell.plan(&[])
	}

	/// The core's own config, over the active family's plan.
	pub(crate) fn config(&self) -> Option<Config> {
		let stream = std::env::var("TALEBOX_STREAM").unwrap_or_else(|_| super::STREAM.into());
		// chunk speaks brotli-compressed binary replies
		let brotli = std::env::var("TALEBOX_BROTLI")
			.map(|v| v != "0")
			.unwrap_or(true);
		self.over(stream, brotli, true)
	}

	/// A secondary stream's config, on the same plan: plain text, read-only.
	pub(crate) fn secondary_config(&self, stream: &str) -> Option<Config> {
		self.over(stream, false, false)
	}

	/// One connection over the active family, standing on its first planned
	/// road. `None` is no family, or a record that names nowhere to dial —
	/// the caller shows the sentence instead of a URL prompt.
	fn over(
		&self,
		stream: impl Into<String>,
		brotli: bool,
		primary: bool,
	) -> Option<Config> {
		let cell = self.family()?;
		let root = cell.root();
		let mut cfg = Config::over(cell, stream, brotli, primary).ok()?;
		if primary {
			// The pocket rides beside the journal, per family: registers
			// and envelopes from one family never hand themselves to
			// another's door (D5–D7).
			cfg.pocket = Some(paths::pocket_dir(&self.store, Some(&root)));
		}
		Some(cfg)
	}

	/// **First run, or a move to another family.** Walks the boot ladder for
	/// the pasted key, catches the family's leaves up to it, retires the old
	/// cores, switches the index and starts the new ones. A failure leaves
	/// the shell exactly as it was.
	pub async fn set_family<R: Runtime>(
		&self,
		app: &AppHandle<R>,
		spec: &str,
	) -> Result<FamilyInfo, String> {
		let spec = Spec::parse(spec)?;
		let root = spec.root;
		let _held = self.start_lock.lock().await;
		let cell =
			boot_off_thread(self.store.clone(), root, sources(spec.at.as_deref())).await?;
		// The invite's `at` is the first road even when the record names
		// others — how a phone with no WAN joins a door on the tent LAN.
		if let Some(at) = spec.at.as_deref()
			&& let Ok(target) = Target::parse(at)
		{
			cell.answered(&target);
		}
		// The new family's leaves first: a cache that can't open leaves the
		// old family running as if we were never asked.
		let cache = Cache::open(paths::cache_path(&self.store, Some(&root)))
			.map_err(|err| format!("Couldn't open this family's cache: {err}"))?;
		let caches = paths::open_caches(&self.store, Some(&root))
			.map_err(|err| format!("Couldn't open this family's cache: {err}"))?;
		let tavla = TavlaMirror::open(paths::tavla_mirror_path(&self.store, Some(&root)))
			.map_err(|err| format!("Couldn't open this family's tavla mirror: {err}"))?;
		// Retire the old cores *before* the swap: a late pump event or a
		// pocket token landing after it would file the old family's values
		// under the new family's cache and token — one family reading
		// another's.
		self.retire();
		self.cache_flush();
		self.store.switch(&root).map_err(|err| err.to_string())?;
		*self.family.mlock() = Some(cell);
		*self.pending.mlock() = None;
		*self.cache.mlock() = cache;
		*self.caches.mlock() = caches;
		// tavla's mirror is per family too: another family's rooms never
		// answer here, and this one's never answer there.
		*self.tavla.mlock() = tavla;
		// Whose last word it was is part of the answer: another family's
		// values are not something to roll this one's writes back to
		self.confirmed.mlock().clear();
		// The delete queue and the media bytes are per family, like
		// everything else under `families/`
		*self.deletes.mlock() = paths::read_deletes(&self.store, Some(&root));
		*self.blobs.mlock() = BlobCache::new(paths::blobs_dir(&self.store, Some(&root)));
		info!("Family {} is this shell's.", hex(&root));
		self.start_inner(app).await;
		Ok(self.family_info())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const KEY: &str = "500f30ba1836c298af0dc2924aa5afee32b682160297d43a11f48131b7cdb68f";

	#[test]
	fn a_typed_key_is_the_whole_family() {
		let spec = Spec::parse(KEY).unwrap();
		assert_eq!(hex(&spec.root), KEY);
		assert_eq!(spec.at, None);
		// Whitespace is a paste artifact, never a wrong key
		assert_eq!(Spec::parse(&format!("  {KEY}\n")).unwrap(), spec);
	}

	#[test]
	fn an_invite_carries_the_key_the_secret_and_at_most_one_road() {
		let blob = format!(
			r#"{{"root":"{KEY}","secret":"VQVO8uVy","at":"http://north.example:4000"}}"#
		);
		let spec = Spec::parse(&blob).unwrap();
		assert_eq!(hex(&spec.root), KEY);
		assert_eq!(spec.at.as_deref(), Some("http://north.example:4000"));

		// The address-less invite parses too; it is refused where a door is
		// actually needed, never at the paste
		let spec = Spec::parse(&format!(r#"{{"root":"{KEY}","secret":"x"}}"#)).unwrap();
		assert_eq!(spec.at, None);
	}

	#[test]
	fn an_invite_with_a_stray_field_is_refused_by_name() {
		// One blob, one spelling: the old five-field invitation is not
		// half-read with its address dropped. The CLI refuses it by name
		// (`Invite`'s `deny_unknown_fields`, `slepau/talebox/src/fed/join.rs`),
		// and the app's parser is the same rule.
		let old = format!(
			r#"{{"addr":"http://north.example:4000","root":"{KEY}","id":"babab_dabab","secret":"x","tier":"member"}}"#
		);
		let err = Spec::parse(&old).expect_err("a stray field is not the invite");
		assert!(err.contains("addr"), "the stray field is named: {err}");
	}

	#[test]
	fn a_url_or_a_short_key_is_refused_by_name() {
		let err = Spec::parse("https://talebox.example").unwrap_err();
		assert!(err.contains("64-hex-digit"), "{err}");
		let err = Spec::parse(&KEY[..62]).unwrap_err();
		assert!(err.contains("64-hex-digit"), "{err}");
		// An invite missing its root says which part is missing
		let err = Spec::parse(r#"{"secret":"x"}"#).unwrap_err();
		assert!(err.contains("no root key"), "{err}");
		// A blob whose root is not a key is refused the same way
		let err = Spec::parse(r#"{"root":"nope"}"#).unwrap_err();
		assert!(err.contains("64-hex-digit"), "{err}");
		// And a torn blob is a torn blob
		assert!(Spec::parse(r#"{"root":"#).is_err());
	}

	#[test]
	fn the_list_is_the_index_in_display_order_with_the_running_family_marked() {
		let dir =
			std::env::temp_dir().join(format!("talebox_family_list_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		let store = Store::open(&dir).unwrap();
		let a = parse_root(KEY).unwrap();
		let b = parse_root(&"ab".repeat(32)).unwrap();
		store.switch(&a).unwrap();
		store.switch(&b).unwrap();

		let entries = family_entries(&store, Some(b));
		assert_eq!(entries.len(), 2, "one row per family held");
		assert_eq!(entries[0].root, KEY, "the root comes back in hex");
		assert_eq!(
			entries[0].name,
			family_name(&a),
			"the spoken name is the record's"
		);
		assert!(!entries[0].active, "the family not run is not marked");
		assert!(entries[1].active, "the shell's family is the marked one");

		// A fresh install holds nothing, and a key with no boot has no row yet.
		let empty = Store::open(dir.join("empty")).unwrap();
		assert!(family_entries(&empty, None).is_empty());
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn hex_is_lowercase_and_round_trips() {
		let root = parse_root(KEY).unwrap();
		assert_eq!(hex(&root), KEY);
		assert!(hex(&root).chars().all(|c| c.is_ascii_hexdigit()));
		assert!(
			parse_root(&KEY.to_uppercase()).is_some(),
			"case is a spelling"
		);
	}
}
