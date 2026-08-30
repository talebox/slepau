//! The librarian's datasets — hash first, id second (`docs/lanli.md`).
//!
//! - **`facts`** — the deterministic tier's output, one row per unique
//!   content, keyed by the full blake3 (lowercase hex, the same address
//!   media's blob store uses). Dedup already matched the second machine's
//!   files to content the first machine judged, so a hash-keyed row
//!   transfers across machines, hosts trees and renames for free.
//!   `name`/`entry`/`media` are denormalized from media's tree at
//!   derivation time and healed on the next sweep.
//! - **`judgments`** — tier 2's model-output cache, keyed by the input's
//!   hash. The table exists so the schema doesn't churn; **v1 writes no
//!   row into it** — zero LLM calls anywhere.
//! - **the facet index** — derived, never persisted: dropping the savefile
//!   and re-sweeping rebuilds identical facets from views alone.
//!
//! Node-prefixed resource ids (the plan's second key, for content-less
//! things like chunks) wait for their first customer; the hash column is
//! the whole of v1.

use std::collections::{BTreeMap, BTreeSet};

use common::proquint::Proquint;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::rules::{DateSource, year_month};

/// A full blake3, lowercase hex.
pub type B3 = String;

/// One unique content, judged by tiers 0–1.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Facts {
	/// image, video, audio, document, text, archive, code, other.
	pub kind: String,
	/// Seconds since epoch; `source` says how much to trust it.
	pub date: u64,
	pub source: DateSource,
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub labels: BTreeSet<String>,
	/// The display name — one of the hash's many names, picked
	/// deterministically (smallest path wins).
	pub name: String,
	/// The tree entry behind `name`, when the content sits in a tree.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub entry: String,
	/// The media record — the route to the bytes (`/file/<id>`).
	pub media: String,
	pub size: u64,
	/// Nanoseconds since epoch, as the source machine reported it.
	pub mtime: u64,
	/// Who may see this content in a facet answer — media's owners,
	/// denormalized. The scoping invariant's join key.
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub owners: BTreeSet<String>,
	/// Provenance: the rule names that fired.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub rules: Vec<String>,
}

/// Tier 2's cache row — the doc's shape, parked until L5 spends a token.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Judgment {
	pub model: String,
	pub output: Value,
	pub tokens: u64,
	pub when: u64,
}

/// What one sweep did — the honesty row. `blob_bytes` is the cost promise
/// made countable: lanli has no fetch path for content, so a sweep that
/// judged everything with this at zero judged it from facts alone.
#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug)]
#[serde(default)]
pub struct SweepStats {
	/// Tree files seen this pass.
	pub files: u64,
	/// Facts rows after the pass — unique judged content.
	pub uniques: u64,
	/// Rows written (added, updated or dropped) this pass.
	pub changed: u64,
	/// Bytes of file *content* fetched to judge. Always 0 in tiers 0–1.
	pub blob_bytes: u64,
	pub ms: u64,
	/// Seconds since epoch.
	pub when: u64,
}

#[derive(Default, Debug)]
pub struct DB {
	facts: BTreeMap<B3, Facts>,
	judgments: BTreeMap<B3, Judgment>,
	/// Facet key (`date/2019/07`, `kind/image`) → members. Keys exist at
	/// full depth only; intermediate dirs are derived by range scan.
	index: BTreeMap<String, BTreeSet<B3>>,
	pub last_sweep: Option<SweepStats>,
}

impl DB {
	pub fn facts_len(&self) -> usize { self.facts.len() }

	pub fn get(&self, b3: &str) -> Option<&Facts> { self.facts.get(b3) }

	/// One sweep's whole answer, diffed in: rows that changed are written,
	/// rows the sweep no longer says are dropped, and the count of both is
	/// returned. Wholesale on purpose — regenerability by construction:
	/// the table always equals the last sweep's derivation, so a deleted
	/// savefile and a re-sweep can't disagree.
	pub fn replace_facts(&mut self, new: BTreeMap<B3, Facts>) -> u64 {
		let mut changed = 0;
		for (b3, facts) in &new {
			if self.facts.get(b3) != Some(facts) {
				changed += 1;
			}
		}
		changed += self
			.facts
			.keys()
			.filter(|b3| !new.contains_key(*b3))
			.count() as u64;
		if changed > 0 {
			self.facts = new;
			self.rebuild_index();
		}
		changed
	}

	/// The facet keys one row files under.
	fn keys_of(facts: &Facts) -> [String; 2] {
		let (year, month) = year_month(facts.date);
		[
			format!("date/{year}/{month:02}"),
			format!("kind/{}", facts.kind),
		]
	}

	/// Regenerates the index from `facts` — called after a load and after
	/// every accepted sweep. Idempotent, and cheap at facts' scale.
	pub fn rebuild_index(&mut self) {
		self.index.clear();
		for (b3, facts) in &self.facts {
			for key in Self::keys_of(facts) {
				self.index.entry(key).or_default().insert(b3.clone());
			}
		}
	}

	fn visible<'a>(&'a self, user: &str, key: &str) -> Vec<(&'a B3, &'a Facts)> {
		self
			.index
			.get(key)
			.into_iter()
			.flatten()
			.filter_map(|b3| self.facts.get(b3).map(|f| (b3, f)))
			.filter(|(_, f)| f.owners.contains(user))
			.collect()
	}

	/// `facets` — every facet and how much of it the asker may see.
	pub fn facets(&self, user: &str) -> Value {
		let mine = self
			.facts
			.values()
			.filter(|f| f.owners.contains(user))
			.count();
		json!([
			{ "facet": "date", "count": mine },
			{ "facet": "kind", "count": mine },
		])
	}

	/// `facets/<path>` — dirs at the prefix, files at full depth. Every
	/// answer is scoped at query time: the index is household-wide, the
	/// listing joins back to what the asker owns before anything leaves.
	pub fn facet(&self, user: &str, path: &str) -> Result<Value, String> {
		let facet = path.split('/').next().unwrap_or_default();
		if !matches!(facet, "date" | "kind") {
			return Err(format!("There's no '{facet}' facet."));
		}
		// Full-depth key: a file listing
		if self.index.contains_key(path) {
			return Ok(json!({ "dirs": [], "files": self.leaves(user, path) }));
		}
		// A prefix: derive the next level by range scan, counting only
		// what the asker may see
		let prefix = format!("{path}/");
		let mut dirs: BTreeMap<&str, usize> = BTreeMap::new();
		for key in self
			.index
			.range(prefix.clone()..)
			.take_while(|(k, _)| k.starts_with(&prefix))
			.map(|(k, _)| k)
		{
			let rest = &key[prefix.len()..];
			let name = rest.split('/').next().unwrap_or(rest);
			let count = self.visible(user, key).len();
			if count > 0 {
				*dirs.entry(name).or_default() += count;
			}
		}
		if dirs.is_empty() && facet != path {
			return Err("Nothing there.".into());
		}
		let dirs: Vec<Value> = dirs
			.into_iter()
			.map(|(name, count)| json!({ "name": name, "count": count }))
			.collect();
		Ok(json!({ "dirs": dirs, "files": [] }))
	}

	/// One key's members as facet leaves: contents, not entries — one
	/// photo on three old laptops is one row. Name clashes take the
	/// `_<quint>` suffix (dacru's convention) off the content hash; the
	/// hash-smallest member keeps the clean name, deterministically.
	fn leaves(&self, user: &str, key: &str) -> Vec<Value> {
		let members = self.visible(user, key);
		let mut by_name: BTreeMap<&str, Vec<(&B3, &Facts)>> = BTreeMap::new();
		for (b3, f) in members {
			by_name.entry(f.name.as_str()).or_default().push((b3, f));
		}
		let mut out = Vec::new();
		for (name, group) in by_name {
			for (i, (b3, f)) in group.iter().enumerate() {
				let name = if i == 0 {
					name.to_string()
				} else {
					quint_suffixed(name, b3)
				};
				out.push(json!({
					"name": name,
					"b3": b3,
					"media": f.media,
					"size": f.size,
					"mtime": f.mtime,
				}));
			}
		}
		out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
		out
	}
}

/// `photo.jpg` + `<hash>` → `photo_<quint>.jpg` — the u64 short-hash's one
/// honest job, again (`digest_to_quint`'s twin over the hex spelling).
pub fn quint_suffixed(name: &str, b3: &str) -> String {
	let quint = quint_of(b3);
	match name.rsplit_once('.') {
		Some((stem, ext)) if !stem.is_empty() => format!("{stem}_{quint}.{ext}"),
		_ => format!("{name}_{quint}"),
	}
}

/// The first 8 bytes of a blake3's hex, as one u64 quint.
pub fn quint_of(b3: &str) -> String {
	let mut bytes = [0u8; 8];
	for (i, byte) in bytes.iter_mut().enumerate() {
		*byte = b3
			.get(i * 2..i * 2 + 2)
			.and_then(|h| u8::from_str_radix(h, 16).ok())
			.unwrap_or_default();
	}
	Proquint::from(u64::from_le_bytes(bytes)).to_quint()
}

#[derive(Serialize)]
pub struct DBStats {
	facts: usize,
	judgments: usize,
	last_sweep: Option<SweepStats>,
}
impl From<&DB> for DBStats {
	fn from(db: &DB) -> Self {
		Self {
			facts: db.facts.len(),
			judgments: db.judgments.len(),
			last_sweep: db.last_sweep,
		}
	}
}

/// How the DB crosses the savefile: the two tables and a format mark,
/// nothing derived. The index never rides — it is rebuilt on load.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct DBData {
	format: u32,
	facts: BTreeMap<B3, Facts>,
	judgments: BTreeMap<B3, Judgment>,
}
impl From<DBData> for DB {
	fn from(data: DBData) -> Self {
		let mut db = Self {
			facts: data.facts,
			judgments: data.judgments,
			..Default::default()
		};
		db.rebuild_index();
		db
	}
}
impl From<&DB> for DBData {
	fn from(db: &DB) -> Self {
		Self {
			format: 1,
			facts: db.facts.clone(),
			judgments: db.judgments.clone(),
		}
	}
}
impl Serialize for DB {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		DBData::from(self).serialize(serializer)
	}
}
impl<'de> Deserialize<'de> for DB {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		DBData::deserialize(deserializer).map(Self::from)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn row(kind: &str, date: u64, name: &str, media: &str, owner: &str) -> Facts {
		Facts {
			kind: kind.into(),
			date,
			name: name.into(),
			media: media.into(),
			size: 10,
			mtime: date * 1_000_000_000,
			owners: [owner.to_string()].into(),
			..Default::default()
		}
	}

	const JULY4: u64 = 1_562_198_400; // 2019-07-04
	const JUNE13: u64 = 1_623_542_400; // 2021-06-13

	fn seeded() -> DB {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		new.insert(
			"aa".repeat(32),
			row("image", JULY4, "lake.jpg", "id_a", "anna"),
		);
		new.insert(
			"bb".repeat(32),
			row("image", JULY4, "lake.jpg", "id_b", "anna"),
		);
		new.insert(
			"cc".repeat(32),
			row("text", JUNE13, "notes.txt", "id_c", "anna"),
		);
		new.insert(
			"dd".repeat(32),
			row("image", JUNE13, "cat.png", "id_d", "bob"),
		);
		db.replace_facts(new);
		db
	}

	#[test]
	fn same_hash_in_twice_is_one_judgment() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		// The same content judged from two machines' sweeps is one row
		new.insert(
			"aa".repeat(32),
			row("image", JULY4, "lake.jpg", "id_a", "anna"),
		);
		assert_eq!(db.replace_facts(new.clone()), 1);
		assert_eq!(db.replace_facts(new.clone()), 0, "unchanged writes nothing");
		assert_eq!(db.facts_len(), 1);
		// A healed name is one changed row, not a second judgment
		new.get_mut(&"aa".repeat(32)).unwrap().name = "lake (1).jpg".into();
		assert_eq!(db.replace_facts(new), 1);
		assert_eq!(db.facts_len(), 1);
	}

	#[test]
	fn facets_serve_the_docs_shapes_scoped_to_the_asker() {
		let db = seeded();
		// The root: every facet, counted for the asker
		assert_eq!(
			db.facets("anna"),
			serde_json::json!([
				{ "facet": "date", "count": 3 },
				{ "facet": "kind", "count": 3 },
			])
		);
		// Years, then months, then leaves
		let years = db.facet("anna", "date").unwrap();
		assert_eq!(
			years["dirs"],
			serde_json::json!([
				{ "name": "2019", "count": 2 },
				{ "name": "2021", "count": 1 },
			])
		);
		let months = db.facet("anna", "date/2019").unwrap();
		assert_eq!(
			months["dirs"],
			serde_json::json!([{ "name": "07", "count": 2 }])
		);
		// Kind mirrors the same shape
		let kinds = db.facet("anna", "kind").unwrap();
		assert_eq!(
			kinds["dirs"],
			serde_json::json!([
				{ "name": "image", "count": 2 },
				{ "name": "text", "count": 1 },
			])
		);
		// Scoping is per-asker: bob sees his cat and nothing of anna's
		let bob = db.facet("bob", "date").unwrap();
		assert_eq!(
			bob["dirs"],
			serde_json::json!([{ "name": "2021", "count": 1 }])
		);
		let empty = db.facet("nadie", "date").unwrap();
		assert_eq!(empty["dirs"], serde_json::json!([]));
		// Nonsense is a refusal, not an empty answer
		assert!(db.facet("anna", "topic").is_err());
		assert!(db.facet("anna", "date/1999/01").is_err());
	}

	#[test]
	fn leaves_are_contents_and_clashes_wear_the_quint_suffix() {
		let db = seeded();
		let july = db.facet("anna", "date/2019/07").unwrap();
		let names: Vec<&str> = july["files"]
			.as_array()
			.unwrap()
			.iter()
			.map(|f| f["name"].as_str().unwrap())
			.collect();
		// Two different contents named lake.jpg: the hash-smallest keeps
		// the clean name, the other wears its quint before the extension
		assert_eq!(names.len(), 2);
		assert_eq!(names[0], "lake.jpg");
		let suffixed = quint_suffixed("lake.jpg", &"bb".repeat(32));
		assert_eq!(names[1], suffixed);
		assert!(suffixed.starts_with("lake_") && suffixed.ends_with(".jpg"));
		// Leaves carry the route to the bytes: b3 + media id
		let leaf = &july["files"][0];
		assert_eq!(leaf["b3"], serde_json::json!("aa".repeat(32)));
		assert_eq!(leaf["media"], "id_a");
	}

	#[test]
	fn regeneration_is_idempotent_savefile_or_not() {
		let db = seeded();
		// Through the savefile: identical facets
		let json = serde_json::to_string(&db).unwrap();
		let loaded: DB = serde_json::from_str(&json).unwrap();
		for path in ["date", "date/2019/07", "kind", "kind/image"] {
			assert_eq!(
				db.facet("anna", path).unwrap(),
				loaded.facet("anna", path).unwrap(),
				"{path}"
			);
		}
		// Dropping the savefile is a re-sweep: the same derivation into an
		// empty DB answers the same views (regenerability, L0's gate)
		let mut fresh = DB::default();
		let mut new = BTreeMap::new();
		new.insert(
			"aa".repeat(32),
			row("image", JULY4, "lake.jpg", "id_a", "anna"),
		);
		new.insert(
			"bb".repeat(32),
			row("image", JULY4, "lake.jpg", "id_b", "anna"),
		);
		new.insert(
			"cc".repeat(32),
			row("text", JUNE13, "notes.txt", "id_c", "anna"),
		);
		new.insert(
			"dd".repeat(32),
			row("image", JUNE13, "cat.png", "id_d", "bob"),
		);
		fresh.replace_facts(new);
		assert_eq!(
			db.facet("anna", "date/2019/07").unwrap(),
			fresh.facet("anna", "date/2019/07").unwrap()
		);
	}

	#[test]
	fn the_quint_suffix_is_stable_and_extension_aware() {
		let b3 = "aa".repeat(32);
		assert_eq!(quint_of(&b3), quint_of(&b3));
		assert_ne!(quint_of(&b3), quint_of(&"bb".repeat(32)));
		assert!(quint_suffixed("noext", &b3).starts_with("noext_"));
		let s = quint_suffixed(".hidden", &b3);
		assert!(s.starts_with(".hidden_"), "{s}: a dotfile has no extension");
	}
}
