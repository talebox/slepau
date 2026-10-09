//! This install's machine identity — the device key every ingest presents
//! (`docs/anchor.md`, "The machine is a key, not a hostname").
//!
//! dacru mints one Ed25519 key per install, in its per-user data dir beside
//! the token, and the machine id is a proquint of the public half. The wire
//! shape and the door's rules are `docs/dacru.md`'s; this module is only the
//! client's half: open the key once, name the tree (`--as`, else the
//! hostname), and remember the tree to claim (`--adopt`).

use std::{path::Path, sync::Arc};

use client::{batch::Machine, secret::DeviceKey};

use crate::{paths, session};

/// This install's key, or `None` when the data dir refuses one. `DeviceKey::open`
/// mints a missing key, so `None` here means a real problem (a directory we
/// can't write) — and the caller then presents the pre-keying identity, which
/// files a legacy tree exactly as dacru did before the key existed.
pub fn key(data: &Path) -> Option<Arc<DeviceKey>> {
	DeviceKey::open(paths::device_key(data)).ok().map(Arc::new)
}

/// The identity one `ingest` presents: `--as` names the tree, `--adopt`
/// claims one, and the device key proves who is calling.
///
/// `--adopt` without a usable key is an `Err` — a sentence to say, never a
/// flag silently ignored: adopting a machine is the one verb that *needs*
/// the key.
pub fn identity(
	data: &Path,
	as_name: Option<&str>,
	adopt: Option<&str>,
) -> Result<Machine, String> {
	let host = as_name
		.map(str::to_string)
		.unwrap_or_else(session::hostname);
	match key(data) {
		Some(key) => {
			let machine = Machine::of(host, key);
			Ok(match adopt {
				Some(name) => machine.adopting(name),
				None => machine,
			})
		},
		None if adopt.is_some() => Err(format!(
			"Couldn't open your device key at {} — adopting a machine needs it.",
			paths::device_key(data).display()
		)),
		None => Ok(Machine::named(host)),
	}
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;

	/// The identity an ingest presents is this install's key — same id across
	/// calls, the hostname as the name, and `--as`/`--adopt` riding on top.
	#[test]
	fn the_identity_is_this_installs_key_and_the_name_it_was_given() {
		let dir = TmpDir::new("dacru_machine", "identity");
		let data = dir.path();
		let one = identity(data, None, None).unwrap();
		assert!(!one.id().is_empty(), "a fresh data dir mints a key");
		assert!(!one.host.is_empty(), "the hostname stands in");
		let two = identity(data, Some("laptop-2"), Some("laptop")).unwrap();
		assert_eq!(two.id(), one.id(), "one install, one machine id");
		assert_eq!(two.host, "laptop-2");
		assert_eq!(two.adopt.as_deref(), Some("laptop"));
		// The key on disk is the one the identity reports
		let key = key(data).expect("the key was just minted");
		assert_eq!(key.id(), one.id());
	}
}
