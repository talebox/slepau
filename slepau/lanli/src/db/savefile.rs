//! How the DB crosses the savefile — and the honesty row `status` reads.
//!
//! Only the tables ride: facts, the judgment cache, the vector offsets,
//! the leases, and everything people said. The index, the dirs, the
//! labels and the clusters are rebuilt on load, because regenerability is
//! the whole design — a dropped savefile plus a re-sweep must answer the
//! same views.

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

/// How the DB crosses the savefile: the tables and a format mark, nothing
/// derived. The index, dirs, labels and clusters never ride — they are
/// rebuilt on load and by the next sweep + pass. Of the vectors, only the
/// offset maps ride; the floats stay in the flat sidecars. `answers` and
/// everything people told it are non-derivable, so they ride whole.
/// Format 6 drops `proposals` (the inbox retired, seam 4): an older
/// savefile's `proposals` key is simply unread — serde ignores an unknown
/// field by default — and nothing re-derives it, because nothing renders
/// cards any more. Format 7 adds `profile` — the person profile
/// (`crate::profile`), told data like `told`: additive, so an older
/// savefile with no such key simply has nobody's profile yet, and
/// `leases` — what kurji's byte lease answered — the same way: an older
/// savefile simply re-leases what it needs on the next pass.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct DBData {
	format: u32,
	facts: BTreeMap<B3, Facts>,
	judgments: BTreeMap<B3, Judgment>,
	vectors: BTreeMap<String, VecIndex>,
	leases: BTreeMap<B3, Lease>,
	told: BTreeMap<String, Told>,
	judged: BTreeMap<String, Judged>,
	answers: BTreeMap<String, GroupAnswer>,
	profile: BTreeMap<String, crate::profile::ProfileNote>,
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
		// members again the instant the savefile loads, not only after
		// the next sweep populates `dirs` and re-groups anyway. Ingested
		// directories still wait for that walk, same as before.
		db.regroup();
		db
	}
}
impl From<&DB> for DBData {
	fn from(db: &DB) -> Self {
		Self {
			format: 7,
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
		DBData::from(self).serialize(serializer)
	}
}
impl<'de> Deserialize<'de> for DB {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		DBData::deserialize(deserializer).map(Self::from)
	}
}
