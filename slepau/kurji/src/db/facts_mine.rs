//! The snapshot doors' data (`docs/room.md` §2): the box ships a person
//! their own facts, so the room's engine can answer every hover and tap
//! locally without a round trip.
//!
//! Two pages, both owner-scoped through [`DB::owned`] and cursored **by
//! media id**, ascending — [`DB::facts_mine_page`] is every owned
//! record's local facts, [`DB::facts_places_page`] is where those records
//! sit in the trees and when a machine last wrote them. The librarian's
//! own feed (`super::facts`) stays what it was: whole-box, by hash,
//! behind the librarian's gate — these two answer an ordinary login about
//! nobody but themselves.

use serde::{Deserialize, Serialize};

use super::{Arrival, DB, MediaId, facts::MAX_PAGE, taken::Taken, view::KindFacet};

/// One owned record's local facts — everything the room's engine judges
/// a local filter by (`docs/room.md` §2's `facts/mine` row).
#[derive(Serialize, Deserialize, Debug)]
pub struct MineRow {
	pub id: MediaId,
	/// Full blake3 of the original, lowercase hex — what the tolds and
	/// the librarian's answers key by.
	pub b3: String,
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub name: String,
	/// The record's own kind, in [`KindFacet::word_of`]'s eight words —
	/// the same call the `kind` filter matches by, so the engine and the
	/// server can never disagree about what a file is.
	pub kind: String,
	pub size: u64,
	/// Record creation (seconds since epoch) — the `created` clock.
	pub created: u64,
	/// The shot's date off the ladder, with its rung; absent is
	/// "undated", exactly as on [`super::Media`].
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub taken: Option<Taken>,
	/// How it arrived and with what; absent on records from before the
	/// stamp.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub arrival: Option<Arrival>,
	/// [`super::Media::counted`], the raw fact — the engine derives the
	/// counter the way [`DB::on_the_counter`] does, off this and
	/// `arrival.how`.
	pub counted: bool,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub w: Option<u32>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub h: Option<u32>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub dur: Option<f32>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct MinePage {
	pub rows: Vec<MineRow>,
	/// Another page follows — ask again with `after` = the last `id` here.
	pub more: bool,
}

/// Where one record lives (`docs/room.md` §2's `facts/places` row): the
/// tree layout, the machine strip, the mtime clock and the resolve
/// readout all read off this.
#[derive(Serialize, Deserialize, Debug)]
pub struct PlacesRow {
	pub id: MediaId,
	/// The tree's own words — `hosts/<machine>/<dirs…>/<name>`, the
	/// asker's own entries only, capped like [`DB::places_of`] caps.
	pub paths: Vec<String>,
	/// The newest tree-file mtime for the record, **seconds** since epoch
	/// — the same reading the `mtime` clock answers by
	/// ([`DB::mtimes_by_record`]); absent when no machine ever said.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub mtime: Option<u64>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct PlacesPage {
	pub rows: Vec<PlacesRow>,
	pub more: bool,
}

impl DB {
	/// One page of `owner`'s own records' facts, ascending by id, resumed
	/// strictly past `after`. Records that don't know their full hash yet
	/// sit out until the boot migration fills them in, like the
	/// librarian's feed.
	pub fn facts_mine_page(
		&self,
		owner: &str,
		after: Option<MediaId>,
		limit: usize,
	) -> MinePage {
		let limit = limit.clamp(1, MAX_PAGE);
		let mut rows: Vec<MineRow> = self
			.owned(owner)
			.iter()
			.filter_map(|locked| {
				let m = locked.read().unwrap();
				if after.is_some_and(|after| m.id <= after) {
					return None;
				}
				let b3 = m.meta.b3()?.hex();
				let probe = m.meta.probe.as_ref();
				Some(MineRow {
					id: m.id,
					b3,
					name: m.name.clone(),
					kind: KindFacet::word_of(&m).into(),
					size: m.meta.size,
					created: m.created,
					taken: m.taken,
					arrival: m.arrival.clone(),
					counted: m.counted,
					w: probe.and_then(|p| p.width),
					h: probe.and_then(|p| p.height),
					dur: probe.and_then(|p| p.duration),
				})
			})
			.collect();
		rows.sort_by_key(|r| r.id);
		let more = rows.len() > limit;
		rows.truncate(limit);
		MinePage { rows, more }
	}

	/// One page of where `owner`'s records live, ascending by id past
	/// `after` — only records at least one of their own tree entries
	/// names, so a loose upload is honestly absent rather than a row of
	/// nothing.
	///
	/// **The maps are built once per request, never per record**: one
	/// pass over the tree's files for the paths ([`DB::places_of`]) and
	/// one for the mtimes ([`DB::mtimes_by_record`]) — the client pulls
	/// this lazily and rarely (`docs/room.md` §2), so the walk is paid on
	/// ask, not kept warm.
	pub fn facts_places_page(
		&self,
		owner: &str,
		after: Option<MediaId>,
		limit: usize,
	) -> PlacesPage {
		let limit = limit.clamp(1, MAX_PAGE);
		let mut ids: Vec<MediaId> = self
			.owned(owner)
			.iter()
			.map(|m| m.read().unwrap().id)
			.filter(|id| after.is_none_or(|after| *id > after))
			.collect();
		ids.sort();
		let mut places = self.places_of(owner, &ids);
		let mtimes = self.mtimes_by_record();
		let mut rows: Vec<PlacesRow> = ids
			.iter()
			.filter_map(|id| {
				Some(PlacesRow {
					id: *id,
					paths: places.remove(id)?,
					mtime: mtimes.get(id).copied(),
				})
			})
			.collect();
		let more = rows.len() > limit;
		rows.truncate(limit);
		PlacesPage { rows, more }
	}
}
