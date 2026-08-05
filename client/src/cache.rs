//! Last-known values per subscribed resource, so opening the app shows
//! something instantly instead of a spinner, plus the **optimistic
//! overlay**: canonical-as-of-last-sync with the journal on top.
//!
//! This is a *cache*: whole-file JSON map, rewritten atomically on
//! [`Cache::flush`], no fsync per [`Cache::set`]. Losing it costs a round
//! trip, not data — the [`Journal`](crate::journal::Journal) is where
//! durability lives.

use std::{
	collections::HashMap,
	fs::{self, File},
	io::{self, Write},
	path::{Path, PathBuf},
};

use log::{debug, warn};

use crate::journal::Journal;

/// A value as the UI should see it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cached<'a> {
	pub value: &'a str,
	/// A journal entry still covers this resource
	pub pending: bool,
}

pub struct Cache {
	path: PathBuf,
	values: HashMap<String, String>,
	/// Nothing changed since the last flush, so flushing is a no-op
	dirty: bool,
}

impl Cache {
	pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
		let path = path.into();
		if let Some(dir) = path.parent() {
			if !dir.as_os_str().is_empty() {
				fs::create_dir_all(dir)?;
			}
		}
		let values = read(&path);
		debug!("Cache '{}': {} resources.", path.display(), values.len());
		Ok(Self {
			path,
			values,
			dirty: false,
		})
	}

	/// Canonical value as of the last sync (no overlay)
	pub fn get(&self, resource: &str) -> Option<&str> {
		self.values.get(resource).map(String::as_str)
	}

	/// Records what the owner said
	pub fn set(&mut self, resource: &str, value: &str) {
		if self.get(resource) == Some(value) {
			return;
		}
		self.values.insert(resource.into(), value.into());
		self.dirty = true;
	}

	/// Canonical + journal overlay: a pending write's value wins, and is
	/// flagged so the UI can grey the check instead of lying.
	pub fn overlay<'a>(
		&'a self,
		resource: &str,
		journal: &'a Journal,
	) -> Option<Cached<'a>> {
		// The *last* pending entry for the resource: with one write in
		// flight and one accumulating, the newest is the user's latest
		// intent, which is what the editor must show.
		let pending = journal.iter().filter(|e| e.resource == resource).last();
		match pending {
			Some(entry) => Some(Cached {
				value: &entry.value,
				pending: true,
			}),
			None => self.get(resource).map(|value| Cached {
				value,
				pending: false,
			}),
		}
	}

	pub fn remove(&mut self, resource: &str) {
		if self.values.remove(resource).is_some() {
			self.dirty = true;
		}
	}

	pub fn len(&self) -> usize { self.values.len() }

	pub fn is_empty(&self) -> bool { self.values.is_empty() }

	/// Persists. Cheap enough to call on a timer or on shutdown.
	pub fn flush(&mut self) -> io::Result<()> {
		if !self.dirty {
			return Ok(());
		}
		let json = serde_json::to_string(&self.values).expect("cache serializes");
		// Temp file in the same directory, fsync, rename over the
		// original: a torn write costs a round trip, never a wrong value.
		let tmp = tmp_path(&self.path);
		{
			let mut file = File::create(&tmp)?;
			file.write_all(json.as_bytes())?;
			file.sync_all()?;
		}
		fs::rename(&tmp, &self.path)?;
		if let Some(dir) = self.path.parent() {
			if let Ok(dir) = File::open(dir) {
				dir.sync_all().ok();
			}
		}
		self.dirty = false;
		Ok(())
	}
}

/// `<name>.tmp`, a sibling so the rename stays inside one filesystem.
fn tmp_path(path: &Path) -> PathBuf {
	let mut name = path.file_name().unwrap_or_default().to_os_string();
	name.push(".tmp");
	path.with_file_name(name)
}

/// A missing or corrupt file degrades to an empty cache with a warning:
/// it's a cache, refilling it is one round trip.
fn read(path: &Path) -> HashMap<String, String> {
	let raw = match fs::read_to_string(path) {
		Ok(raw) => raw,
		Err(err) => {
			if err.kind() != io::ErrorKind::NotFound {
				warn!(
					"Cache '{}' unreadable ({err}), starting empty.",
					path.display()
				);
			}
			return HashMap::new();
		},
	};
	serde_json::from_str(&raw).unwrap_or_else(|err| {
		warn!(
			"Cache '{}' corrupt ({err}), starting empty.",
			path.display()
		);
		HashMap::new()
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn tmp_dir(test: &str) -> PathBuf {
		let dir =
			std::env::temp_dir().join(format!("client_cache_{}_{}", std::process::id(), test));
		fs::remove_dir_all(&dir).ok();
		fs::create_dir_all(&dir).unwrap();
		dir
	}

	#[test]
	fn roundtrips_through_the_file() {
		let dir = tmp_dir("roundtrip");
		let path = dir.join("nested/cache.json");
		let mut c = Cache::open(&path).unwrap();
		assert!(c.is_empty() && c.len() == 0);
		assert_eq!(c.get("chunks/a/value"), None);
		c.set("chunks/a/value", "1");
		c.set("chunks/b/value", "2");
		assert_eq!(c.get("chunks/a/value"), Some("1"));
		assert_eq!(c.len(), 2);
		c.flush().unwrap();
		c.flush().unwrap(); // clean: a no-op, not a rewrite
		drop(c);

		let mut c = Cache::open(&path).unwrap();
		assert_eq!(c.get("chunks/a/value"), Some("1"));
		assert_eq!(c.get("chunks/b/value"), Some("2"));
		c.remove("chunks/b/value");
		c.flush().unwrap();
		drop(c);
		let c = Cache::open(&path).unwrap();
		assert_eq!(c.len(), 1);
		assert_eq!(c.get("chunks/b/value"), None);
		fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn a_corrupt_file_degrades_to_empty() {
		let dir = tmp_dir("corrupt");
		let path = dir.join("cache.json");
		fs::write(&path, b"{\"chunks/a/value\": \"1\", tru").unwrap();
		let mut c = Cache::open(&path).unwrap();
		assert!(c.is_empty(), "corrupt costs a round trip, not an error");
		// And it heals: the next flush writes a good file
		c.set("chunks/a/value", "1");
		c.flush().unwrap();
		drop(c);
		assert_eq!(Cache::open(&path).unwrap().get("chunks/a/value"), Some("1"));
		fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn overlay_shows_pending_writes() {
		let dir = tmp_dir("overlay");
		let mut c = Cache::open(dir.join("cache.json")).unwrap();
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		c.set("chunks/a/value", "canonical");
		c.set("chunks/b/value", "untouched");

		// Nothing pending: canonical, unflagged
		let v = c.overlay("chunks/a/value", &j).unwrap();
		assert_eq!((v.value, v.pending), ("canonical", false));
		assert_eq!(c.overlay("chunks/none", &j), None);

		// A pending write wins, and says so
		let first = j
			.push("chunks/a/value", "offline edit", Some("h1"))
			.unwrap();
		let v = c.overlay("chunks/a/value", &j).unwrap();
		assert_eq!((v.value, v.pending), ("offline edit", true));
		let v = c.overlay("chunks/b/value", &j).unwrap();
		assert_eq!((v.value, v.pending), ("untouched", false));

		// In flight + accumulating: the newest is the user's latest intent
		j.mark_sent(&first);
		j.push("chunks/a/value", "newer edit", Some("h1")).unwrap();
		assert_eq!(j.pending_count(), 2);
		let v = c.overlay("chunks/a/value", &j).unwrap();
		assert_eq!((v.value, v.pending), ("newer edit", true));

		// A resource with no canonical value at all is still visible
		j.push("chunks/new/value", "a create", None).unwrap();
		let v = c.overlay("chunks/new/value", &j).unwrap();
		assert_eq!((v.value, v.pending), ("a create", true));

		// Acked: back to canonical, unflagged
		j.reset_sent();
		for op in j.iter().map(|e| e.op.clone()).collect::<Vec<_>>() {
			j.ack(&op, crate::journal::Outcome::Applied).unwrap();
		}
		c.set("chunks/a/value", "newer edit");
		let v = c.overlay("chunks/a/value", &j).unwrap();
		assert_eq!((v.value, v.pending), ("newer edit", false));
		fs::remove_dir_all(&dir).ok();
	}
}
