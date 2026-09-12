//! The shape the DB crosses in — redb's tables, and the JSON the spine
//! exports.
//!
//! Only the tables ride: facts, the judgment cache, the vector offsets,
//! the leases, and everything people said. The index, the dirs, the
//! labels and the clusters are rebuilt on load, because regenerability is
//! the whole design — a dropped spine plus a re-sweep must answer the
//! same views.
//!
//! **The format-7 savefile is not read.** It was a pre-`family.md`
//! spelling (docs/family_services.md, lanli): the spine is the truth now,
//! and boot deletes the old file rather than importing it
//! ([`super::spine::boot`]). What that costs — `told`, `answers` and
//! `profile` are gone with the old world — is named there, where the
//! deletion happens.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
	B3, DB, Facts, GroupAnswer, Judged, Judgment, Lease, PassStats, SweepStats, Told,
	VecIndex,
};

#[derive(Serialize)]
pub struct DBStats {
	facts: usize,
	judgments: usize,
	vectors: usize,
	clusters: usize,
	labels: usize,
	/// Things people told the librarian, household-wide.
	told: usize,
	last_sweep: Option<SweepStats>,
	/// The budget and the meter — the semantic pass's honesty row.
	last_pass: Option<PassStats>,
}
impl From<&DB> for DBStats {
	fn from(db: &DB) -> Self {
		Self {
			facts: db.facts.len(),
			judgments: db.judgments.len(),
			vectors: db.vectors_len(),
			clusters: db.clusters.len(),
			labels: db.labels.len(),
			told: db.told.len(),
			last_sweep: db.last_sweep,
			last_pass: db.last_pass,
		}
	}
}

/// [`DB`] as the spine hands it back: the tables, nothing derived. The
/// index, dirs, labels and clusters never ride — they are rebuilt by
/// [`DB::from`] and the next sweep + pass. Of the vectors, only the offset
/// maps ride; the floats stay in the flat sidecars. `answers` and
/// everything people told it are non-derivable, so they ride whole.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DBData {
	pub(super) facts: BTreeMap<B3, Facts>,
	pub(super) judgments: BTreeMap<B3, Judgment>,
	pub(super) vectors: BTreeMap<String, VecIndex>,
	pub(super) leases: BTreeMap<B3, Lease>,
	pub(super) told: BTreeMap<String, Told>,
	pub(super) judged: BTreeMap<String, Judged>,
	pub(super) answers: BTreeMap<String, GroupAnswer>,
	pub(super) profile: BTreeMap<String, crate::profile::ProfileNote>,
}
impl From<DBData> for DB {
	fn from(data: DBData) -> Self {
		let mut db = Self {
			facts: data.facts,
			judgments: data.judgments,
			vectors: data.vectors,
			leases: data.leases,
			told: data.told,
			judged: data.judged,
			answers: data.answers,
			profile: data.profile,
			..Default::default()
		};
		db.rebuild_index();
		// Drop and chain groups are derivable from `facts` alone — no
		// walk needed — so a group-targeted told (seam 3) covers its
		// members again the instant the tables load, not only after the
		// next sweep populates `dirs` and re-groups anyway. Ingested
		// directories still wait for that walk, same as before.
		db.regroup();
		db
	}
}
/// [`DBData`] without the copy — the same fields, the same names, in the
/// same order, borrowed straight out of the DB under the read guard.
///
/// Writing the shape used to clone the whole box first: facts, judgments,
/// vectors, leases and everything people said, all duplicated before a
/// byte was serialized. Serde only ever reads what it is handed; there was
/// never anything for it to own.
#[derive(Serialize)]
struct DBDataRef<'a> {
	facts: &'a BTreeMap<B3, Facts>,
	judgments: &'a BTreeMap<B3, Judgment>,
	vectors: &'a BTreeMap<String, VecIndex>,
	leases: &'a BTreeMap<B3, Lease>,
	told: &'a BTreeMap<String, Told>,
	judged: &'a BTreeMap<String, Judged>,
	answers: &'a BTreeMap<String, GroupAnswer>,
	profile: &'a BTreeMap<String, crate::profile::ProfileNote>,
}
impl<'a> From<&'a DB> for DBDataRef<'a> {
	fn from(db: &'a DB) -> Self {
		Self {
			facts: &db.facts,
			judgments: &db.judgments,
			vectors: &db.vectors,
			leases: &db.leases,
			told: &db.told,
			judged: &db.judged,
			answers: &db.answers,
			profile: &db.profile,
		}
	}
}

/// The owned form, built the way it used to be — the thing [`DBDataRef`]
/// has to be byte-identical to, and what the spine imports.
impl From<&DB> for DBData {
	fn from(db: &DB) -> Self {
		Self {
			facts: db.facts.clone(),
			judgments: db.judgments.clone(),
			vectors: db.vectors.clone(),
			leases: db.leases.clone(),
			told: db.told.clone(),
			judged: db.judged.clone(),
			answers: db.answers.clone(),
			profile: db.profile.clone(),
		}
	}
}
impl Serialize for DB {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		DBDataRef::from(self).serialize(serializer)
	}
}
impl<'de> Deserialize<'de> for DB {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		Ok(Self::from(DBData::deserialize(deserializer)?))
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use smuni::rules::DateSource;

	use super::*;
	use crate::{db::b3, profile::ProfileNote};

	/// A few table shapes — empty, facts alone, every table populated — so the
	/// identity is held over contents, not just over the field list. An empty
	/// map never exercises a `skip_serializing_if`; an entry in each table
	/// does.
	fn shapes() -> Vec<DBData> {
		let mut facts = BTreeMap::new();
		facts.insert(b3("aa"), Facts {
			kind: "image".into(),
			date: 1_700_000_000,
			source: DateSource::Exif,
			labels: ["home", "trip"].into_iter().map(str::to_string).collect(),
			name: "lake.jpg".into(),
			entry: "photos/lake.jpg".into(),
			media: "babab_dabab".into(),
			size: 4096,
			pixels: 12_000_000,
			mtime: 1_700_000_000_000_000_000,
			owners: ["anna"].into_iter().map(str::to_string).collect(),
			rules: vec!["exif".into()],
			..Default::default()
		});
		// The sparse other half: every optional field left off the wire.
		facts.insert(b3("bb"), Facts {
			kind: "text".into(),
			name: "notes.txt".into(),
			..Default::default()
		});

		let mut judgments = BTreeMap::new();
		judgments.insert(b3("aa"), Judgment {
			model: "clip".into(),
			output: serde_json::json!({"labels": ["home"]}),
			tokens: 3,
			when: 5,
		});
		let mut vectors = BTreeMap::new();
		vectors.insert("clip-v1".into(), VecIndex {
			dim: 512,
			..Default::default()
		});
		let mut leases = BTreeMap::new();
		leases.insert(b3("aa"), Lease {
			max: 4096,
			head: "for a".into(),
			..Default::default()
		});
		let mut told = BTreeMap::new();
		told.insert("t1".into(), Told {
			id: "t1".into(),
			b3s: vec![b3("aa")],
			text: "that's the lake".into(),
			by: "anna".into(),
			when: 7,
			..Default::default()
		});
		let mut judged = BTreeMap::new();
		judged.insert("j1".into(), Judged {
			key: "k".into(),
			members: 2,
			when: 9,
			..Default::default()
		});
		let mut answers = BTreeMap::new();
		answers.insert("g1".into(), GroupAnswer {
			text: "these are ours".into(),
			by: "anna".into(),
			when: 9,
			..Default::default()
		});
		let mut profile = BTreeMap::new();
		profile.insert("p1".into(), ProfileNote {
			id: "p1".into(),
			text: "call me Anna".into(),
			by: "anna".into(),
			when: 11,
		});

		vec![
			DBData::default(),
			DBData {
				facts: facts.clone(),
				..Default::default()
			},
			DBData {
				facts,
				judgments,
				vectors,
				leases,
				told,
				judged,
				answers,
				profile,
			},
		]
	}

	/// **The claim on [`DBDataRef`], held as bytes**: whatever the tables
	/// hold, serializing the DB through the borrowed view writes exactly what
	/// serializing the owned [`DBData`] writes. A field added to one and
	/// forgotten in the other is a red cell here, not a silently missing key
	/// in a savefile.
	#[test]
	fn the_ref_writes_the_same_bytes_as_the_owned_copy() {
		for (nth, shape) in shapes().into_iter().enumerate() {
			let db = DB::from(shape);
			let through_ref = serde_json::to_vec(&db).expect("a DB serializes");
			let owned = serde_json::to_vec(&DBData::from(&db)).expect("its twin serializes");
			assert_eq!(
				through_ref, owned,
				"shape {nth}: DBDataRef and DBData must write the same bytes"
			);
		}
	}
}
