//! The facts feed — kurji's record data, shaped for the librarian
//! (`docs/lanli.md`, "media states facts about bytes; lanli derives
//! meaning from facts").
//!
//! One row per record that knows its full hash, keyed and paged **by
//! blake3** — the same address the blob store and lanli's datasets use, so
//! the feed is stable across ids, renames and machines. `owners` rides
//! along because lanli's scoping invariant needs it: the index is built
//! with the read-everything account, and every facet answer is joined back
//! to what the asker's own token can read.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use super::{DB, MediaId, probe::Probe, taken::Taken};

/// Rows per page, and its cap — one bite, like the read doors'.
pub const MAX_PAGE: usize = 10_000;

/// One record's facts: everything the deterministic tiers read.
#[derive(Serialize, Deserialize, Debug)]
pub struct FactsRow {
	/// Full blake3 of the original, lowercase hex — the page cursor.
	pub b3: String,
	pub id: MediaId,
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub name: String,
	/// Mime type, as sniffed at upload/ingest.
	#[serde(rename = "type", default, skip_serializing_if = "String::is_empty")]
	pub _type: String,
	pub size: u64,
	/// Record creation (seconds since epoch) — not the shot's date; the
	/// probe's `taken` is that.
	pub created: u64,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub probe: Option<Probe>,
	#[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
	pub owners: BTreeSet<String>,
	/// The shot's date off the ladder (`super::taken`) — told, capture
	/// metadata, or the name — with its rung; absent is "undated".
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub taken: Option<Taken>,
	/// The probe's 64-bit dHash (`super::probe::Probe::phash`), pulled to
	/// the top so near-dups (`docs/lanli.md`, media ask #5) never unwrap
	/// `probe` for the one field they Hamming-compare. `None` for anything
	/// with no raster to hash, or probed before the field existed.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub phash: Option<u64>,
	/// How it arrived and with what (`super::Arrival`): a drop's batch id or
	/// an ingest; absent on records from before the stamp.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub arrival: Option<super::Arrival>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct FactsPage {
	pub rows: Vec<FactsRow>,
	/// Another page follows — ask again with `after` = the last `b3` here.
	pub more: bool,
}

impl DB {
	/// One page of every record's facts, sorted by hash, resumed past
	/// `after`. Records from before the blob store (no `b3` yet) sit out
	/// until the boot migration fills them in.
	pub fn facts_page(&self, after: &str, limit: usize) -> FactsPage {
		let limit = limit.clamp(1, MAX_PAGE);
		// Who owns what, one pass — the map is small (ids), the records big
		let mut owners: HashMap<MediaId, BTreeSet<String>> = HashMap::new();
		for (id, names) in self.owners_map() {
			owners.entry(id).or_default().extend(names);
		}
		// Sorted by hash, so there is no index to page off: every record
		// is looked at, and only the ones past `after` are built. lanli's
		// sweep is the caller and it is a background pass, which is what
		// makes an O(corpus) door acceptable here — see `for_each_record`.
		let mut rows: Vec<FactsRow> = Vec::new();
		self.for_each_record_lossy(|m| {
			let Some(b3) = m.meta.b3().map(|b3| b3.hex()) else {
				return;
			};
			if b3.as_str() <= after {
				return;
			}
			rows.push(FactsRow {
				b3,
				id: m.id,
				name: m.name.clone(),
				_type: m.meta._type.to_string(),
				size: m.meta.size,
				created: m.created,
				probe: m.meta.probe.as_deref().cloned(),
				owners: owners.remove(&m.id).unwrap_or_default(),
				taken: m.taken,
				phash: m.meta.probe.as_ref().and_then(|p| p.phash),
				arrival: m.arrival.as_deref().cloned(),
			});
		});
		rows.sort_by(|a, b| a.b3.cmp(&b.b3));
		let more = rows.len() > limit;
		rows.truncate(limit);
		FactsPage { rows, more }
	}
}

#[cfg(test)]
mod test {
	use common::utils::LockRecover;

	use super::*;
	use crate::db::{Media, meta::FileMeta};

	fn add(db: &mut DB, bytes: &[u8], name: &str, owner: &str, kept: bool) -> String {
		let meta = FileMeta::from(&bytes.to_vec());
		let hex = meta.b3().unwrap().hex();
		let media = Media {
			id: db.new_id().unwrap(),
			name: name.into(),
			counted: !kept,
			meta,
			..Default::default()
		};
		db.add(media, owner.into());
		hex
	}

	#[test]
	fn the_feed_pages_by_hash_and_carries_owners() {
		let mut db = DB::default();
		let a = add(&mut db, b"one", "one.txt", "anna", true);
		let b = add(&mut db, b"two", "two.txt", "anna", false);
		// The dup gains an owner, not a row
		let existing = db.get_by_hash(&b.parse::<crate::db::meta::BlobHash>().unwrap());
		db.add_owner(existing.unwrap().rlock().id, "bob".into());

		let mut hashes = vec![a.clone(), b.clone()];
		hashes.sort();

		let page = db.facts_page("", 1);
		assert_eq!(page.rows.len(), 1);
		assert!(page.more);
		assert_eq!(page.rows[0].b3, hashes[0]);

		let rest = db.facts_page(&page.rows[0].b3, 10);
		assert_eq!(rest.rows.len(), 1);
		assert!(!rest.more);
		assert_eq!(rest.rows[0].b3, hashes[1]);

		// The attic and the gallery both feed facts; owners ride along
		let all = db.facts_page("", 10);
		let two = all.rows.iter().find(|r| r.b3 == b).unwrap();
		assert_eq!(two.owners, ["anna".to_string(), "bob".to_string()].into());
		let one = all.rows.iter().find(|r| r.b3 == a).unwrap();
		assert_eq!(one.owners, ["anna".to_string()].into());

		// The feed carries what the ladder knows, off or on the counter alike
		assert_eq!(two.taken, None, "undated is an honest absence");
		let told = crate::db::taken::told(1_700_000_000).unwrap();
		let two_id = two.id;
		db.set_taken(two_id, Some(told));
		let row = db.facts_page("", 10);
		let two = row.rows.iter().find(|r| r.b3 == b).unwrap();
		assert_eq!(two.taken, Some(told));
		let json = serde_json::to_value(two).unwrap();
		assert_eq!(json["taken"]["confidence"], "told");
	}
}
