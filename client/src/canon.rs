//! The `tree/` write client (docs/anchor.md M3) — how a mount's journaled
//! ops drain into media's `tree/` write doors (`media/src/canon.rs`):
//! mkdir, mv, rm, link, each one small JSON body over the same hand-rolled
//! HTTP the rest of the core uses.
//!
//! Every entry-naming field takes an id (a quint) **or** a `/`-path under
//! `tree/` — the path spelling is what an offline journal records, since
//! server ids don't exist until the op lands.
//!
//! The one distinction a drain lives by is in the return shape: the outer
//! `Err` is *nobody answered* (the op stays queued and goes again);
//! [`Reply::Refused`] is an answer that won't change on a retry (a name
//! collision, the root contract) — surface it, drop the op, converge on
//! the node's truth.

use serde::Deserialize;

/// Where the doors are on a monolithic node, like `crate::batch`'s.
pub const MKDIR: &str = "/media/tree/mkdir";
pub const MV: &str = "/media/tree/mv";
pub const RM: &str = "/media/tree/rm";
pub const LINK: &str = "/media/tree/link";

/// What a door said, once it said anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
	/// The op landed; `id` is the entry it touched.
	Done { id: String },
	/// The op will never land as asked — the node's reason, verbatim.
	Refused(String),
}

/// One door body each — pure, so the shapes are pinned without a server.
pub fn mkdir_body(parent: &str, name: &str) -> String {
	serde_json::json!({ "parent": parent, "name": name }).to_string()
}
pub fn mv_body(id: &str, new_parent: &str, new_name: Option<&str>) -> String {
	match new_name {
		Some(n) => {
			serde_json::json!({ "id": id, "new_parent": new_parent, "new_name": n }).to_string()
		},
		None => serde_json::json!({ "id": id, "new_parent": new_parent }).to_string(),
	}
}
pub fn rm_body(id: &str) -> String { serde_json::json!({ "id": id }).to_string() }
pub fn link_body(parent: &str, name: &str, blake3: &str, mtime: u64) -> String {
	serde_json::json!({ "parent": parent, "name": name, "blake3": blake3, "mtime": mtime })
		.to_string()
}

#[derive(Deserialize)]
struct Done {
	id: String,
}

#[cfg(feature = "conn")]
mod wire {
	use super::*;
	use crate::conn::{self, Config};

	/// One door call: 2xx parses as [`Reply::Done`], a 4xx is the node's
	/// refusal (final), 5xx and network trouble are the outer `Err` — the
	/// caller keeps the op queued and asks again later.
	async fn post(
		cfg: &Config,
		endpoint: &str,
		token: Option<&str>,
		body: String,
	) -> Result<Reply, String> {
		let (status, text) =
			conn::post_raw(cfg, endpoint, token, "application/json", body.as_bytes()).await?;
		if (200..300).contains(&status) {
			let done: Done = serde_json::from_str(&text)
				.map_err(|_| "the node's answer didn't make sense".to_string())?;
			return Ok(Reply::Done { id: done.id });
		}
		if status < 500 {
			let reason = text.trim();
			return Ok(Reply::Refused(if reason.is_empty() {
				format!("the node answered {status}")
			} else {
				reason.to_string()
			}));
		}
		Err(format!("the node answered {status}"))
	}

	pub async fn mkdir(
		cfg: &Config,
		token: Option<&str>,
		parent: &str,
		name: &str,
	) -> Result<Reply, String> {
		post(cfg, MKDIR, token, mkdir_body(parent, name)).await
	}

	pub async fn mv(
		cfg: &Config,
		token: Option<&str>,
		id: &str,
		new_parent: &str,
		new_name: Option<&str>,
	) -> Result<Reply, String> {
		post(cfg, MV, token, mv_body(id, new_parent, new_name)).await
	}

	pub async fn rm(cfg: &Config, token: Option<&str>, id: &str) -> Result<Reply, String> {
		post(cfg, RM, token, rm_body(id)).await
	}

	pub async fn link(
		cfg: &Config,
		token: Option<&str>,
		parent: &str,
		name: &str,
		blake3: &str,
		mtime: u64,
	) -> Result<Reply, String> {
		post(cfg, LINK, token, link_body(parent, name, blake3, mtime)).await
	}
}

#[cfg(feature = "conn")]
pub use wire::{link, mkdir, mv, rm};

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_bodies_are_the_doors_shapes() {
		let v: serde_json::Value = serde_json::from_str(&mkdir_body("a/b", "c")).unwrap();
		assert_eq!(v, serde_json::json!({"parent": "a/b", "name": "c"}));

		let v: serde_json::Value =
			serde_json::from_str(&mv_body("a/b/c", "d", Some("e"))).unwrap();
		assert_eq!(
			v,
			serde_json::json!({"id": "a/b/c", "new_parent": "d", "new_name": "e"})
		);
		let v: serde_json::Value = serde_json::from_str(&mv_body("a", "", None)).unwrap();
		assert!(
			v.get("new_name").is_none(),
			"a pure move sends no name at all"
		);

		let v: serde_json::Value = serde_json::from_str(&rm_body("babab_dabab")).unwrap();
		assert_eq!(v, serde_json::json!({"id": "babab_dabab"}));

		let hex = "aa".repeat(32);
		let v: serde_json::Value =
			serde_json::from_str(&link_body("photos", "img.jpg", &hex, 7)).unwrap();
		assert_eq!(
			v,
			serde_json::json!({"parent": "photos", "name": "img.jpg", "blake3": hex, "mtime": 7})
		);
	}
}
