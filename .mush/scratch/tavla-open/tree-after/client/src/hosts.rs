//! The tree read client (docs/anchor.md M2) — how a mount walks the
//! `hosts/` provenance trees and faults bytes in. Speaks the doors
//! kurji's `attic` module serves, under the logged-in token, over the
//! same hand-rolled HTTP the rest of the core uses:
//!
//! - [`stat`] — one entry by id (`root` is the fixed top).
//! - [`list_page`] — one page of a directory: names + kinds + sizes +
//!   mtimes + ids + hashes in one call, so a 100k-file dir is ten
//!   requests, not 100k. The caller loops pages (and gets to count them).
//! - [`lookup`] — one child by name.
//! - [`blob`] — the bytes behind a full blake3; the caller verifies by
//!   landing them in [`crate::blobs::BlobCache`].
//! - [`versions`] / [`restore`] — the rewind (docs/dacru.md §History): one
//!   entry's prior versions, and the write that puts one back. A restore is
//!   a one-shot verb's door, not a journaled mount op (the mount can't
//!   restore what it never held), so it lives here beside the tree's reads.

use serde::Deserialize;

/// Where the doors are on a monolithic node, like `crate::batch`'s.
pub const TREE: &str = "/kurji/tree";
pub const BLOB: &str = "/kurji/blob";
/// The restore door, beside the tree's own (docs/dacru.md §History).
pub const RESTORE: &str = "/kurji/tree/restore";
/// The fixed top of every walk — the doors take it in place of an id.
pub const ROOT: &str = "root";

/// Rows to ask for per page — the doors' own cap.
pub const PAGE: usize = 10_000;

/// One entry as the doors answer it. `name` is the edge's — empty on a
/// stat by id. `label` is the *display* name the node puts on a machine
/// root (docs/anchor.md, "The machine is a key"): the tree is keyed by the
/// device id, the hostname is only the nice name, and this is where the
/// mount reads it.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Row {
	#[serde(default)]
	pub name: String,
	pub id: String,
	pub kind: String,
	#[serde(default)]
	pub size: u64,
	/// Nanoseconds since epoch, as the source machine reported it.
	#[serde(default)]
	pub mtime: u64,
	#[serde(default)]
	pub blake3: Option<String>,
	/// The nice name of a machine root — absent on everything else.
	#[serde(default)]
	pub label: Option<String>,
}
impl Row {
	pub fn is_dir(&self) -> bool { self.kind == "dir" }

	/// What a person should see for this row: the machine's nice name when
	/// the node gave one, the edge's name otherwise.
	pub fn present_name(&self) -> String {
		self
			.label
			.clone()
			.filter(|l| !l.is_empty())
			.unwrap_or_else(|| self.name.clone())
	}
}

/// One page of a directory.
#[derive(Debug, Default, Deserialize)]
pub struct Page {
	#[serde(default)]
	pub entries: Vec<Row>,
	/// Another page follows — ask again with `after` = the last name here.
	#[serde(default)]
	pub more: bool,
}

/// One prior version of an entry's bytes, as the rewind door answers it
/// (docs/dacru.md §History) — newest first, `n` counted back from now.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Version {
	/// Steps back from now: `0` is the newest.
	pub n: usize,
	/// When the write that displaced it landed, seconds since epoch.
	#[serde(default)]
	pub at: u64,
	/// Who held that state when it was displaced.
	#[serde(default)]
	pub by: String,
	#[serde(default)]
	pub size: u64,
	/// Nanoseconds since epoch, as the source machine reported it.
	#[serde(default)]
	pub mtime: u64,
	/// The bytes' address — absent to an asker the door doesn't tell
	/// (`docs/dacru.md`, the tree's own scoping).
	#[serde(default)]
	pub blake3: Option<String>,
}

/// The versions door's whole answer.
#[derive(Debug, Default, Deserialize)]
pub struct Versions {
	#[serde(default)]
	pub versions: Vec<Version>,
}

/// Which version a restore names — the pin `dacru versions` prints, in the
/// door's own vocabulary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pin {
	/// Counted back from now: `0` is the newest.
	Back(usize),
	/// The bytes' address, or the front of it.
	B3(String),
	/// The newest version displaced at or before this time (seconds).
	At(u64),
}

/// One door body — pure, so the shape is pinned without a server.
pub fn restore_body(id: &str, pin: &Pin) -> String {
	match pin {
		Pin::Back(n) => serde_json::json!({ "id": id, "to": n }).to_string(),
		Pin::B3(prefix) => serde_json::json!({ "id": id, "b3": prefix }).to_string(),
		Pin::At(at) => serde_json::json!({ "id": id, "at": at }).to_string(),
	}
}

/// Percent-encodes one query value: names carry spaces, `&`, `%` and
/// worse, and the request line may carry none of them raw.
pub fn query_escape(v: &str) -> String {
	let mut out = String::with_capacity(v.len());
	for b in v.bytes() {
		match b {
			b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
				out.push(b as char)
			},
			_ => out.push_str(&format!("%{b:02X}")),
		}
	}
	out
}

#[cfg(feature = "conn")]
mod wire {
	use super::*;
	use crate::conn::{self, Config};

	fn garbled<E>(_: E) -> String { "the node's answer didn't make sense".into() }

	/// One GET: 2xx parses as `T`, 404 is `None`, everything else is the
	/// node's reason.
	async fn get_json<T: for<'de> Deserialize<'de>>(
		cfg: &Config,
		endpoint: &str,
		token: Option<&str>,
	) -> Result<Option<T>, String> {
		let (status, body) = conn::get_raw(cfg, endpoint, token).await?;
		if status == 404 {
			return Ok(None);
		}
		if !(200..300).contains(&status) {
			let reason = String::from_utf8_lossy(&body);
			let reason = reason.trim();
			return Err(if reason.is_empty() {
				format!("the node answered {status}")
			} else {
				format!("{status}: {reason}")
			});
		}
		serde_json::from_slice(&body).map(Some).map_err(garbled)
	}

	/// One entry by id (`root` for the top). `None` when it isn't there.
	pub async fn stat(
		cfg: &Config,
		token: Option<&str>,
		id: &str,
	) -> Result<Option<Row>, String> {
		get_json(cfg, &format!("{TREE}/{id}"), token).await
	}

	/// One child of `parent` by name. `None` when it isn't there.
	pub async fn lookup(
		cfg: &Config,
		token: Option<&str>,
		parent: &str,
		name: &str,
	) -> Result<Option<Row>, String> {
		get_json(
			cfg,
			&format!("{TREE}/{parent}/lookup?name={}", query_escape(name)),
			token,
		)
		.await
	}

	/// One page of `dir`, resumed past `after`. `None` when the dir isn't
	/// there.
	pub async fn list_page(
		cfg: &Config,
		token: Option<&str>,
		dir: &str,
		after: &str,
		limit: usize,
	) -> Result<Option<Page>, String> {
		get_json(
			cfg,
			&format!(
				"{TREE}/{dir}/list?limit={limit}&after={}",
				query_escape(after)
			),
			token,
		)
		.await
	}

	/// The bytes behind a full blake3. `None` when the node doesn't hold
	/// them (or won't say — an address is not a credential). The caller
	/// verifies by landing them in the blob cache.
	pub async fn blob(
		cfg: &Config,
		token: Option<&str>,
		hex: &str,
	) -> Result<Option<Vec<u8>>, String> {
		let (status, body) = conn::get_raw(cfg, &format!("{BLOB}/{hex}"), token).await?;
		if status == 404 {
			return Ok(None);
		}
		if !(200..300).contains(&status) {
			return Err(format!("the node answered {status}"));
		}
		Ok(Some(body))
	}

	/// One entry's prior versions, newest first. `None` when there is no
	/// such entry (or it isn't this asker's to see).
	pub async fn versions(
		cfg: &Config,
		token: Option<&str>,
		id: &str,
	) -> Result<Option<Vec<Version>>, String> {
		let out: Option<Versions> =
			get_json(cfg, &format!("{TREE}/{id}/versions"), token).await?;
		Ok(out.map(|v| v.versions))
	}

	/// Put one version back — a normal write through the tree's restore
	/// door. Answers the node's own sentence on a refusal.
	pub async fn restore(
		cfg: &Config,
		token: Option<&str>,
		id: &str,
		pin: &Pin,
	) -> Result<(), String> {
		let body = restore_body(id, pin);
		let (status, text) =
			conn::post_raw(cfg, RESTORE, token, "application/json", body.as_bytes()).await?;
		if (200..300).contains(&status) {
			return Ok(());
		}
		let reason = text.trim();
		Err(if reason.is_empty() {
			format!("the node answered {status}")
		} else {
			reason.to_string()
		})
	}
}

#[cfg(feature = "conn")]
pub use wire::{blob, list_page, lookup, restore, stat, versions};

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names_ride_the_query_escaped() {
		assert_eq!(query_escape("plain-name_1.txt~"), "plain-name_1.txt~");
		assert_eq!(
			query_escape("with space&percent%?#"),
			"with%20space%26percent%25%3F%23"
		);
		assert_eq!(query_escape("naïve"), "na%C3%AFve", "utf-8, byte by byte");
	}

	#[test]
	fn a_row_reads_the_doors_shape() {
		let row: Row = serde_json::from_str(
			r#"{"name":"a.txt","id":"babab_dabab","kind":"file","size":7,"mtime":9,"blake3":"aa"}"#,
		)
		.unwrap();
		assert_eq!((row.name.as_str(), row.size, row.mtime), ("a.txt", 7, 9));
		assert!(!row.is_dir());
		// A stat answer has no name and maybe no hash; both default
		let row: Row =
			serde_json::from_str(r#"{"id":"babab_dabab","kind":"dir","size":0,"mtime":0}"#)
				.unwrap();
		assert!(row.is_dir() && row.name.is_empty() && row.blake3.is_none());
	}

	/// The rewind (docs/dacru.md §History): the versions door's rows and the
	/// restore body's three pin spellings, spelled once each.
	#[test]
	fn versions_parse_and_each_pin_has_its_body() {
		let out: Versions = serde_json::from_str(
			r#"{"id":"babab_dabab","versions":[{"n":0,"at":7,"by":"anna","size":17,"mtime":9,"blake3":"aa"}]}"#,
		)
		.unwrap();
		let row = &out.versions[0];
		assert_eq!((row.n, row.at, row.size, row.mtime), (0, 7, 17, 9));
		assert_eq!(row.by, "anna");
		assert_eq!(row.blake3.as_deref(), Some("aa"));
		// An empty list is an empty array, and a withheld address a gap
		let out: Versions = serde_json::from_str(r#"{"id":"x","versions":[]}"#).unwrap();
		assert!(out.versions.is_empty());
		let out: Versions = serde_json::from_str(
			r#"{"id":"x","versions":[{"n":1,"at":7,"by":"bob","size":2,"mtime":3}]}"#,
		)
		.unwrap();
		assert_eq!(out.versions[0].blake3, None, "the address is left off");

		fn body(pin: &Pin) -> serde_json::Value {
			serde_json::from_str(&restore_body("babab_dabab", pin)).unwrap()
		}
		assert_eq!(
			body(&Pin::Back(2)),
			serde_json::json!({ "id": "babab_dabab", "to": 2 })
		);
		assert_eq!(
			body(&Pin::B3("aabb".into())),
			serde_json::json!({ "id": "babab_dabab", "b3": "aabb" })
		);
		assert_eq!(
			body(&Pin::At(1_700)),
			serde_json::json!({ "id": "babab_dabab", "at": 1700 })
		);
	}

	/// The machine root: the node keys it by the device id and hands the
	/// nice name beside it (`docs/anchor.md`), and the mount shows the name.
	/// Everything else presents the edge's name.
	#[test]
	fn a_machine_root_presents_its_label_and_everything_else_its_name() {
		let row: Row = serde_json::from_str(
			r#"{"name":"babab_dabab","label":"laptop","id":"babab_dabab","kind":"dir","size":0,"mtime":0}"#,
		)
		.unwrap();
		assert_eq!(row.present_name(), "laptop");
		assert_eq!(row.id, "babab_dabab", "the entry stays keyed by the id");
		let row: Row = serde_json::from_str(
			r#"{"name":"a.txt","id":"babab_dabab","kind":"file","size":1,"mtime":0}"#,
		)
		.unwrap();
		assert_eq!(row.present_name(), "a.txt");
	}
}
