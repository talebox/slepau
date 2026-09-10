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
/// What this build writes, and the highest it knows how to read.
///
/// Bump it when a field's *meaning* moves; a field simply added is
/// additive and needs no bump, which is why 7 has stood through
/// `leases`, `phash` and `ingest`.
pub const FORMAT: u32 = 7;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub(super) struct DBData {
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
/// [`DBData`] without the copy — the same fields, the same names, in the
/// same order, borrowed straight out of the DB under the read guard.
///
/// Writing the savefile used to clone the whole box first: facts,
/// judgments, vectors, leases and everything people said, all duplicated
/// before a byte was serialized. Three things do that on a schedule, and
/// **every told write does it too** — so a person making five
/// corrections in a row paid for five full copies of their library.
/// Serde only ever reads what it is handed; there was never anything for
/// it to own.
#[derive(Serialize)]
struct DBDataRef<'a> {
	format: u32,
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
			format: FORMAT,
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

/// The owned form, built the way it used to be — kept under `cfg(test)`
/// alone, as the thing [`DBDataRef`] has to be byte-identical to.
#[cfg(test)]
impl From<&DB> for DBData {
	fn from(db: &DB) -> Self {
		Self {
			format: FORMAT,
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
		let data = DBData::deserialize(deserializer)?;
		if data.format > FORMAT {
			refuse_the_future(data.format);
		}
		Ok(Self::from(data))
	}
}

/// A savefile from a newer Talebox than this one, refused out loud.
///
/// Serde drops a field it doesn't know, so loading it would look like it
/// worked and quietly leave `told`, `answers` and `profile` behind —
/// the three tables nothing on this box can ever re-derive — and then
/// save that over the file within the hour. The pool takes the same
/// posture for the same reason (`common::init`'s `refuse_the_future`):
/// refusing to start is the whole point, so it says why in one breath.
fn refuse_the_future(found: u32) -> ! {
	let message = format!(
		"Your librarian's savefile came from a newer Talebox than this one \
		(it says format {found}; this box reads {FORMAT}). Not starting: \
		opening it would quietly lose everything you've told the librarian, \
		and save over it within the hour. Update this box, or move that file \
		aside and let it start fresh."
	);
	log::error!("{message}");
	panic!("{message}");
}
