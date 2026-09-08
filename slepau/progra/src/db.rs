//! The repo dataset — tiny, deliberately: refs are heads, the bytes live
//! in kurji's anchor. One savefile in the `common::init` shape, like every
//! slepau's.

use std::collections::BTreeMap;

use common::{proquint::Proquint, utils::get_secs};
use serde::{Deserialize, Serialize};

pub type RepoId = Proquint<u64>;

/// One repo: a name, its heads, and where its current bundle is anchored.
/// The bundle *is* the object store for now — pool-native objects are a
/// later chapter.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Repo {
	pub name: String,
	pub owner: String,
	/// The upstream this clone tracks, when it has one — the ingest's
	/// create-or-match key.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub remote: Option<String>,
	/// ref name → commit, straight off the bundle's header
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub refs: BTreeMap<String, String>,
	/// blake3 (64 hex) of the current bundle, anchored in kurji
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub bundle: Option<String>,
	/// The media record holding those bytes — what the claim points at.
	/// `None` until kurji has named it (see `ends`' healing on re-push).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub media: Option<String>,
	#[serde(default)]
	pub updated: u64,
}

/// What a bundle push did to the dataset
#[derive(Debug, PartialEq, Eq)]
pub enum Push {
	/// Same bytes, same refs — nothing moved
	Unchanged,
	/// New bundle pointer; the old media record's claim is now stale and
	/// the caller should restate (the registry's release mechanic)
	Updated,
}

#[derive(Serialize, Deserialize, Default)]
pub struct DB {
	/// `BTreeMap` so the savefile is stable across runs
	pub repos: BTreeMap<RepoId, Repo>,
}

impl DB {
	fn new_id(&self) -> RepoId {
		loop {
			let id = RepoId::default();
			if !self.repos.contains_key(&id) {
				return id;
			}
		}
	}

	/// Create-or-match, the ingest's verb: `owner` + `remote` first (the
	/// clone's upstream names it), `owner` + `name` second (a clone with no
	/// remote has only its folder's name). Returns `(id, created)`.
	pub fn create_or_match(
		&mut self,
		owner: &str,
		name: &str,
		remote: Option<&str>,
	) -> (RepoId, bool) {
		let found = self.repos.iter().find_map(|(id, r)| {
			(r.owner == owner
				&& match remote {
					Some(remote) => r.remote.as_deref() == Some(remote),
					None => r.remote.is_none() && r.name == name,
				})
			.then_some(*id)
		});
		if let Some(id) = found {
			return (id, false);
		}
		let id = self.new_id();
		self.repos.insert(id, Repo {
			name: name.to_string(),
			owner: owner.to_string(),
			remote: remote.map(str::to_string),
			updated: get_secs(),
			..Default::default()
		});
		(id, true)
	}

	pub fn get(&self, id: RepoId) -> Option<&Repo> { self.repos.get(&id) }

	/// `owner`'s repos, newest first
	pub fn list(&self, owner: &str) -> Vec<(RepoId, Repo)> {
		let mut out: Vec<(RepoId, Repo)> = self
			.repos
			.iter()
			.filter(|(_, r)| r.owner == owner)
			.map(|(id, r)| (*id, r.clone()))
			.collect();
		out.sort_by(|a, b| b.1.updated.cmp(&a.1.updated));
		out
	}

	/// Points a repo at a new bundle: refs and pointer move together.
	/// Idempotent — the same bundle (same b3, kurji already named) is
	/// [`Push::Unchanged`], never an error.
	pub fn set_bundle(
		&mut self,
		id: RepoId,
		refs: BTreeMap<String, String>,
		b3_hex: &str,
		media: &str,
	) -> Option<Push> {
		let repo = self.repos.get_mut(&id)?;
		if repo.bundle.as_deref() == Some(b3_hex) && repo.media.as_deref() == Some(media) {
			return Some(Push::Unchanged);
		}
		repo.refs = refs;
		repo.bundle = Some(b3_hex.to_string());
		repo.media = Some(media.to_string());
		repo.updated = get_secs();
		Some(Push::Updated)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn refs(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
		pairs
			.iter()
			.map(|(k, v)| (k.to_string(), v.to_string()))
			.collect()
	}

	#[test]
	fn create_matches_by_remote_then_by_name() {
		let mut db = DB::default();
		let (a, created) = db.create_or_match("anna", "repo", Some("https://x/repo.git"));
		assert!(created);
		// Same remote, different folder name: the same repo
		let (a2, created) =
			db.create_or_match("anna", "repo-copy", Some("https://x/repo.git"));
		assert!(!created);
		assert_eq!(a, a2);
		// No remote: the folder's name is the key
		let (b, created) = db.create_or_match("anna", "local", None);
		assert!(created);
		let (b2, created) = db.create_or_match("anna", "local", None);
		assert!(!created);
		assert_eq!(b, b2);
		// A remote-less "repo" is not the remote-keyed "repo"
		let (c, created) = db.create_or_match("anna", "repo", None);
		assert!(created);
		assert_ne!(a, c);
		// Another owner never matches
		let (d, created) = db.create_or_match("bob", "repo", Some("https://x/repo.git"));
		assert!(created);
		assert_ne!(a, d);
	}

	#[test]
	fn listing_is_the_owners_only() {
		let mut db = DB::default();
		db.create_or_match("anna", "one", None);
		db.create_or_match("anna", "two", None);
		db.create_or_match("bob", "his", None);
		assert_eq!(db.list("anna").len(), 2);
		assert_eq!(db.list("bob").len(), 1);
		assert!(db.list("nina").is_empty());
	}

	#[test]
	fn a_repush_is_a_noop_and_a_new_bundle_updates() {
		let mut db = DB::default();
		let (id, _) = db.create_or_match("anna", "repo", None);
		let r1 = refs(&[("refs/heads/main", "aa")]);
		assert_eq!(
			db.set_bundle(id, r1.clone(), "b3-one", "media_one"),
			Some(Push::Updated)
		);
		assert_eq!(
			db.set_bundle(id, r1, "b3-one", "media_one"),
			Some(Push::Unchanged),
			"same bytes, nothing moves"
		);
		let r2 = refs(&[("refs/heads/main", "bb")]);
		assert_eq!(
			db.set_bundle(id, r2.clone(), "b3-two", "media_two"),
			Some(Push::Updated)
		);
		let repo = db.get(id).unwrap();
		assert_eq!(repo.refs, r2);
		assert_eq!(repo.bundle.as_deref(), Some("b3-two"));
		assert_eq!(repo.media.as_deref(), Some("media_two"));
		assert_eq!(db.set_bundle(999u64.into(), refs(&[]), "x", "y"), None);
	}

	#[test]
	fn the_dataset_rides_the_savefile() {
		let mut db = DB::default();
		let (id, _) = db.create_or_match("anna", "repo", Some("https://x/repo.git"));
		db.set_bundle(id, refs(&[("HEAD", "cc")]), "b3", "med");
		let json = serde_json::to_string(&db).unwrap();
		let back: DB = serde_json::from_str(&json).unwrap();
		let repo = back.get(id).unwrap();
		assert_eq!(repo.name, "repo");
		assert_eq!(repo.refs["HEAD"], "cc");
		assert_eq!(repo.bundle.as_deref(), Some("b3"));
	}
}
