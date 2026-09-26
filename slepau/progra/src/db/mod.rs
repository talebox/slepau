//! The repo dataset — tiny, deliberately: refs are heads, the bytes live
//! in kurji's anchor. One register per repo, LWW by `(counter, author,
//! op_id)` on the fact lane (`docs/family_services.md`, progra), and a
//! derived [`RepoId`], so a repo asked for at two boxes is one repo.
//!
//! The savefile is the pre-spine shape: [`DB`] is what the spine imports
//! once ([`spine::boot`]) and exports, and what a stopped box could still
//! read. Once the marker is in, redb is the truth (`docs/persistence.md`,
//! step 2).

pub mod fold;
pub mod spine;
pub mod union;

#[cfg(test)]
pub(crate) mod fixture;

use std::{collections::BTreeMap, sync::Arc};

use common::proquint::Proquint;
use serde::{Deserialize, Serialize};

use self::spine::{Op, Rows, Stamped};

pub type RepoId = Proquint<u64>;

/// **The repo's derived id** — `(owner, remote-or-name)` hashed and spelled
/// as a proquint. Deriving it is what makes the same repo the same repo at
/// two boxes (`docs/family_services.md`, progra): a random id in a fact is
/// a fork by another name.
///
/// A remote-keyed repo and a name-keyed one live in different spaces — a
/// folder named exactly like somebody's upstream URL is not that upstream —
/// so the key's kind is part of the hash.
pub fn repo_id(owner: &str, name: &str, remote: Option<&str>) -> RepoId {
	let (tag, key) = match remote {
		Some(remote) => ("remote", remote),
		None => ("name", name),
	};
	let mut h = blake3::Hasher::new();
	h.update(b"talebox-repo-v1\0");
	h.update(owner.as_bytes());
	h.update(b"\0");
	h.update(tag.as_bytes());
	h.update(b"\0");
	h.update(key.as_bytes());
	let hash = h.finalize();
	RepoId::from(u64::from_le_bytes(
		hash.as_bytes()[..8].try_into().expect("8 of 32"),
	))
}

/// One repo: a name, its heads, and where its current bundle is anchored.
/// The register's body — `refs` and the bundle pointer move together, last
/// writer wins (`docs/family_services.md`, progra).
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
	/// The winning fact's counter — a *logical* recency, never a wall
	/// clock (no clock decides a merge, `docs/replication.md`). [`DB::list`]
	/// sorts on it.
	#[serde(default)]
	pub updated: u64,
	/// Pushes whose `base` did not match the standing bundle, named rather
	/// than dropped. The loser's bytes are anchored under their own hash,
	/// so the person pulls and re-pushes; nothing is lost but the main
	/// line.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub lost: Vec<LostPush>,
}

/// One push the fold kept out of the main line: its author's own name for
/// the write (`op_id` — the other half of `(author, op_id)`, the fact's
/// whole identity), the bundle it pushed, and the bundle it stood on.
/// What a person needs to pull the loser back and push it again on top of
/// the standing bundle.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct LostPush {
	pub author: String,
	pub op_id: String,
	pub bundle: String,
	pub media: String,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub base: Option<String>,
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

/// The savefile-shaped dataset: the repo index, and (never serialized —
/// redb holds it) the spine once [`spine::boot`] attached it.
#[derive(Serialize, Deserialize, Default)]
pub struct DB {
	/// `BTreeMap` so the savefile is stable across runs
	pub repos: BTreeMap<RepoId, Repo>,
	#[serde(skip)]
	pub(crate) spine: Option<Arc<spine::Spine>>,
}

impl DB {
	/// The spine, once [`spine::boot`] attached it — what the seal lane
	/// rides and what the facts face reads.
	pub fn spine(&self) -> Option<Arc<spine::Spine>> { self.spine.clone() }

	/// Create-or-match, the ingest's verb: `owner` + `remote` first (the
	/// clone's upstream names it), `owner` + `name` second (a clone with no
	/// remote has only its folder's name). The id *is* that natural key,
	/// derived ([`repo_id`]), so matching is one lookup. Returns
	/// `(id, created)`.
	///
	/// A creation is a `RepoOpened` fact, committed before the door answers
	/// — a spine that won't commit rolls the memory back and the caller
	/// refuses, rather than reporting a repo the log doesn't hold.
	pub fn create_or_match(
		&mut self,
		owner: &str,
		name: &str,
		remote: Option<&str>,
	) -> Result<(RepoId, bool), String> {
		let id = repo_id(owner, name, remote);
		if self.repos.contains_key(&id) {
			return Ok((id, false));
		}
		// The counter the commit below mints, read once here so `updated`
		// and the fact agree: nothing can commit between the two calls.
		let counter = self.next_counter(owner);
		let repo = Repo {
			name: name.to_string(),
			owner: owner.to_string(),
			remote: remote.map(str::to_string),
			updated: counter,
			..Default::default()
		};
		self.repos.insert(id, repo.clone());
		let op = Op::RepoOpened {
			id,
			owner: owner.to_string(),
			name: name.to_string(),
			remote: remote.map(str::to_string),
		};
		if let Err(why) = self.commit(repo_rows(id, repo), vec![op], owner) {
			self.repos.remove(&id);
			return Err(why);
		}
		Ok((id, true))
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
		out.sort_by_key(|a| std::cmp::Reverse(a.1.updated));
		out
	}

	/// Points a repo at a new bundle: refs and pointer move together, and
	/// the move is one `RepoPushed` fact whose `base` is the bundle that
	/// stood here. Idempotent — the same bundle (same b3, kurji already
	/// named) is [`Push::Unchanged`], never a new fact.
	///
	/// A commit the spine refuses rolls the memory back, so a door never
	/// answers 200 over a push the log doesn't hold. `None` is a repo this
	/// DB doesn't have.
	pub fn set_bundle(
		&mut self,
		id: RepoId,
		refs: BTreeMap<String, String>,
		b3_hex: &str,
		media: &str,
		actor: &str,
	) -> Result<Option<Push>, String> {
		// The counter the commit below mints — see `create_or_match`.
		let counter = self.next_counter(actor);
		let Some(repo) = self.repos.get_mut(&id) else {
			return Ok(None);
		};
		if repo.bundle.as_deref() == Some(b3_hex) && repo.media.as_deref() == Some(media) {
			return Ok(Some(Push::Unchanged));
		}
		let before = repo.clone();
		let base = repo.bundle.clone();
		repo.refs = refs.clone();
		repo.bundle = Some(b3_hex.to_string());
		repo.media = Some(media.to_string());
		repo.updated = counter;
		let after = repo.clone();
		let op = Op::RepoPushed {
			id,
			refs,
			bundle: b3_hex.to_string(),
			media: media.to_string(),
			base,
		};
		if let Err(why) = self.commit(repo_rows(id, after), vec![op], actor) {
			self.repos.insert(id, before);
			return Err(why);
		}
		Ok(Some(Push::Updated))
	}

	/// The write-through: one durable transaction of row changes plus the
	/// op. A no-op without a spine — the unit tests' DB, and exactly what a
	/// savefile-era DB was.
	fn commit(&self, rows: Rows, ops: Vec<Op>, actor: &str) -> Result<(), String> {
		let Some(spine) = &self.spine else {
			return Ok(());
		};
		let mut counter = spine.next_counter(actor);
		let stamped: Vec<Stamped> = ops
			.into_iter()
			.map(|op| {
				let stamped = Stamped::new(counter, op);
				counter += 1;
				stamped
			})
			.collect();
		spine.try_commit(rows, stamped, actor, true)?;
		Ok(())
	}

	/// The op-log's next counter for `actor`, or 0 with no spine — the
	/// savefile-era in-memory DB the unit tests build.
	fn next_counter(&self, actor: &str) -> u64 {
		self
			.spine
			.as_ref()
			.map_or(0, |spine| spine.next_counter(actor))
	}
}

/// One repo as a one-row [`Rows`] batch — the shape every local write
/// commits.
fn repo_rows(id: RepoId, repo: Repo) -> Rows {
	Rows {
		repos_put: vec![(id, repo)],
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
	fn the_id_is_the_natural_key_derived_not_random() {
		// The same owner and key are the same repo, whoever asks
		assert_eq!(
			repo_id("anna", "repo", Some("https://x/repo.git")),
			repo_id("anna", "repo-copy", Some("https://x/repo.git")),
			"the remote is the key, the folder name is not"
		);
		// A remote-less "repo" is not the remote-keyed "repo"
		assert_ne!(
			repo_id("anna", "repo", None),
			repo_id("anna", "repo", Some("https://x/repo.git"))
		);
		// …and not another owner's either
		assert_ne!(repo_id("anna", "repo", None), repo_id("bob", "repo", None));
	}

	#[test]
	fn create_matches_by_remote_then_by_name() {
		let mut db = DB::default();
		let (a, created) = db
			.create_or_match("anna", "repo", Some("https://x/repo.git"))
			.unwrap();
		assert!(created);
		// Same remote, different folder name: the same repo
		let (a2, created) = db
			.create_or_match("anna", "repo-copy", Some("https://x/repo.git"))
			.unwrap();
		assert!(!created);
		assert_eq!(a, a2);
		// No remote: the folder's name is the key
		let (b, created) = db.create_or_match("anna", "local", None).unwrap();
		assert!(created);
		let (b2, created) = db.create_or_match("anna", "local", None).unwrap();
		assert!(!created);
		assert_eq!(b, b2);
		// A remote-less "repo" is not the remote-keyed "repo"
		let (c, created) = db.create_or_match("anna", "repo", None).unwrap();
		assert!(created);
		assert_ne!(a, c);
		// Another owner never matches
		let (d, created) = db
			.create_or_match("bob", "repo", Some("https://x/repo.git"))
			.unwrap();
		assert!(created);
		assert_ne!(a, d);
	}

	#[test]
	fn listing_is_the_owners_only() {
		let mut db = DB::default();
		db.create_or_match("anna", "one", None).unwrap();
		db.create_or_match("anna", "two", None).unwrap();
		db.create_or_match("bob", "his", None).unwrap();
		assert_eq!(db.list("anna").len(), 2);
		assert_eq!(db.list("bob").len(), 1);
		assert!(db.list("nina").is_empty());
	}

	#[test]
	fn a_repush_is_a_noop_and_a_new_bundle_updates() {
		let mut db = DB::default();
		let (id, _) = db.create_or_match("anna", "repo", None).unwrap();
		let r1 = refs(&[("refs/heads/main", "aa")]);
		assert_eq!(
			db.set_bundle(id, r1.clone(), "b3-one", "media_one", "anna")
				.unwrap(),
			Some(Push::Updated)
		);
		assert_eq!(
			db.set_bundle(id, r1, "b3-one", "media_one", "anna")
				.unwrap(),
			Some(Push::Unchanged),
			"same bytes, nothing moves"
		);
		let r2 = refs(&[("refs/heads/main", "bb")]);
		assert_eq!(
			db.set_bundle(id, r2.clone(), "b3-two", "media_two", "anna")
				.unwrap(),
			Some(Push::Updated)
		);
		let repo = db.get(id).unwrap();
		assert_eq!(repo.refs, r2);
		assert_eq!(repo.bundle.as_deref(), Some("b3-two"));
		assert_eq!(repo.media.as_deref(), Some("media_two"));
		assert_eq!(
			db.set_bundle(999u64.into(), refs(&[]), "x", "y", "anna")
				.unwrap(),
			None
		);
	}

	#[test]
	fn the_dataset_rides_the_savefile() {
		let mut db = DB::default();
		let (id, _) = db
			.create_or_match("anna", "repo", Some("https://x/repo.git"))
			.unwrap();
		db.set_bundle(id, refs(&[("HEAD", "cc")]), "b3", "med", "anna")
			.unwrap();
		let json = serde_json::to_string(&db).unwrap();
		let back: DB = serde_json::from_str(&json).unwrap();
		let repo = back.get(id).unwrap();
		assert_eq!(repo.name, "repo");
		assert_eq!(repo.refs["HEAD"], "cc");
		assert_eq!(repo.bundle.as_deref(), Some("b3"));
	}
}
