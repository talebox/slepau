//! Where the token lives.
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

use std::{
	fs,
	io::{self, ErrorKind},
	path::{Path, PathBuf},
};

use log::warn;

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
		fs::write(&self.path, token)?;
		restrict(&self.path)
	}
	fn clear(&self) -> io::Result<()> {
		match fs::remove_file(&self.path) {
			Err(err) if err.kind() != ErrorKind::NotFound => Err(err),
			_ => Ok(()),
		}
	}
}

#[cfg(unix)]
fn restrict(path: &Path) -> io::Result<()> {
	use std::os::unix::fs::PermissionsExt;
	fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}
#[cfg(not(unix))]
fn restrict(_path: &Path) -> io::Result<()> { Ok(()) }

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
}
