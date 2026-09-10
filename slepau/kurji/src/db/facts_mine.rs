//! The snapshot doors' data (`docs/room.md` §2): the box ships a person
//! their own facts, so the room's engine can answer every hover and tap
//! locally without a round trip.
//!
//! Two pages, both owner-scoped and cursored **by media id**, ascending —
//! [`DB::facts_mine_page`] is every owned record's local facts,
//! [`DB::facts_places_page`] is where those records sit in the trees and
//! when a machine last wrote them. The librarian's own feed
//! (`super::facts`) stays what it was: whole-box, by hash, behind the
//! librarian's gate — these two answer an ordinary login about nobody but
//! themselves.
//!
//! **A page costs its own size.** Both ride the cursor index
//! ([`DB::owner_ids_after`]) rather than materializing everything the
//! person owns, and the places door asks the tree's blob index
//! ([`super::tree::Tree::entries_of`]) per record rather than walking
//! every entry the box holds. A box with 263k records used to spend the
//! whole corpus on *each* of the fifty-three pages a snapshot pulls, and
//! stopped answering anything at all while it did.

use common::utils::LockRecover;
use serde::{Deserialize, Serialize};

use super::{
	Arrival, Arrived, DB, Media, MediaId, facts::MAX_PAGE, taken::Taken, view::KindFacet,
};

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
	/// Owned records still on their way in ([`still_arriving`]) — **the
	/// first page only**, and absent from every page after it. The room
	/// says one quiet line where it would otherwise draw tens of thousands
	/// of rows that can't answer for themselves; the count is a pass over
	/// everything the person owns, and paying it fifty-three times to
	/// re-state one number the client already folded is exactly the cost
	/// this door was hanging boxes over. The client keeps what page one
	/// said (`web/apps/kurji/snapshot.js`, `fold_arriving`).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub arriving: Option<u64>,
}

/// Bytes are here, the path isn't yet.
///
/// dacru sends a run's content first and its paths last (`docs/anchor.md`
/// §ingest) — one `tree` call at the end of a root's walk. Between the
/// two an ingested record has its bytes and nothing else: no place, and
/// no name, because the name comes off the tree leg
/// ([`crate::ingest::tree`]). There is nothing the room can say about
/// such a row, and on a real home ingest there are tens of thousands of
/// them at once, so it sits out — and joins the moment its leg names it.
///
/// A drop is never this: it carries its filename on the door. Only an
/// ingest names its content after the fact.
fn still_arriving(m: &Media) -> bool {
	m.name.is_empty() && m.arrival.as_ref().is_some_and(|a| a.how == Arrived::Ingest)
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
	/// Only the records some tree of the asker's names — so a page is
	/// **sparse**: it can carry fewer rows than `limit`, or none at all,
	/// and still have pages after it. Resume by [`PlacesPage::next`], never
	/// by the last row's id.
	pub rows: Vec<PlacesRow>,
	/// Ids remain past `next`.
	pub more: bool,
	/// The last id this page **examined** — the cursor, which runs ahead of
	/// the last row whenever the ids in between named nothing. Absent when
	/// the page examined nothing at all (the end of the range).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub next: Option<MediaId>,
}

impl DB {
	/// One page of `owner`'s own records' facts, ascending by id, resumed
	/// strictly past `after`. Records that don't know their full hash yet
	/// sit out until the boot migration fills them in, like the
	/// librarian's feed — and so do the ones still on their way in
	/// ([`still_arriving`]), counted into `arriving` instead.
	///
	/// One walk of the cursor index's range, `limit` rows deep and then
	/// one id further to know whether to say `more` — the ids are already
	/// ascending, so there is nothing to materialize and nothing to sort.
	/// `arriving` is the one whole-corpus question here, and it is asked
	/// on the first page only (see [`MinePage::arriving`]).
	pub fn facts_mine_page(
		&self,
		owner: &str,
		after: Option<MediaId>,
		limit: usize,
	) -> MinePage {
		let limit = limit.clamp(1, MAX_PAGE);
		let arriving = after.is_none().then(|| {
			self
				.owned(owner)
				.iter()
				.filter(|locked| still_arriving(&locked.rlock()))
				.count() as u64
		});
		let mut rows: Vec<MineRow> = Vec::new();
		let mut more = false;
		for id in self.owner_ids_after(owner, after) {
			let Some(locked) = self.get(id) else { continue };
			let m = locked.rlock();
			if still_arriving(&m) {
				continue;
			}
			let Some(b3) = m.meta.b3().map(|b3| b3.hex()) else {
				continue;
			};
			if rows.len() == limit {
				// One qualifying id past the page: that, and only that, is
				// what `more` promises
				more = true;
				break;
			}
			let probe = m.meta.probe.as_ref();
			rows.push(MineRow {
				id: m.id,
				b3,
				name: m.name.clone(),
				kind: KindFacet::word_of(&m).into(),
				size: m.meta.size,
				created: m.created,
				taken: m.taken,
				arrival: m.arrival.as_deref().cloned(),
				counted: m.counted,
				w: probe.and_then(|p| p.width),
				h: probe.and_then(|p| p.height),
				dur: probe.and_then(|p| p.duration),
			});
		}
		MinePage {
			rows,
			more,
			arriving,
		}
	}

	/// One page of where `owner`'s records live — only records at least one
	/// of their own tree entries names, so a loose upload is honestly
	/// absent rather than a row of nothing.
	///
	/// **A page is a range of ids, not a count of rows.** It examines the
	/// `limit` ids that follow `after` and answers whatever of them the
	/// tree names, which on a corpus where most records were dropped
	/// rather than ingested is far fewer than `limit` — sometimes none.
	/// That is what keeps the work per request bounded by the page
	/// instead of by the box: [`DB::place_facts_of`] is one blob-index
	/// lookup per id, and the id range is one scan on the cursor index.
	/// The cursor to resume from is [`PlacesPage::next`] — the last id
	/// *examined*, which runs ahead of the last row — and `more` says
	/// whether ids remain past it, so a client keeps asking through the
	/// empty stretches (`docs/room.md` §2).
	pub fn facts_places_page(
		&self,
		owner: &str,
		after: Option<MediaId>,
		limit: usize,
	) -> PlacesPage {
		let limit = limit.clamp(1, MAX_PAGE);
		let ids: Vec<MediaId> = self.owner_ids_after(owner, after).take(limit).collect();
		let next = ids.last().copied();
		let more =
			next.is_some_and(|next| self.owner_ids_after(owner, Some(next)).next().is_some());
		let mut facts = self.place_facts_of(owner, &ids);
		let rows: Vec<PlacesRow> = ids
			.iter()
			.filter_map(|id| {
				let (paths, mtime) = facts.remove(id)?;
				Some(PlacesRow {
					id: *id,
					paths,
					mtime,
				})
			})
			.collect();
		PlacesPage { rows, more, next }
	}
}

#[cfg(test)]
mod test {
	use super::*;
	use crate::db::{
		Arrival,
		meta::FileMeta,
		tree::{EntryKind, Stat, Tree},
	};

	/// One record with bytes of its own, so nothing dedups into anything
	/// else. An empty `name` plus an ingest arrival is the "still crossing"
	/// shape ([`still_arriving`]).
	fn seed(db: &mut DB, id: u64, name: &str, owner: &str) -> MediaId {
		let media = Media {
			id: id.into(),
			name: name.into(),
			meta: FileMeta::from(&id.to_le_bytes().to_vec()),
			arrival: Some(Box::new(Arrival::ingested("run"))),
			..Default::default()
		};
		db.add(media, owner.into());
		id.into()
	}

	/// A tree entry naming a record's bytes, at `hosts/<dirs…>/<name>`,
	/// journaled by `who` with `mtime` in **nanoseconds**.
	fn file_at(db: &mut DB, id: MediaId, dirs: &[&str], name: &str, who: &str, mtime: u64) {
		let b3 = db.get(id).unwrap().rlock().meta.b3().unwrap();
		let parent = db
			.tree_mut()
			.ensure_path(Tree::root(), dirs.iter().copied(), who)
			.unwrap();
		db.tree_mut()
			.upsert(
				parent,
				name,
				Stat {
					kind: EntryKind::File,
					blob: Some(b3),
					size: 1,
					mtime,
				},
				who,
			)
			.unwrap();
	}

	/// The door pages a **range of ids**, not the box: what page two
	/// answers can't depend on how much sits outside it. Fifty records,
	/// paged ten at a time, must reassemble into exactly the one answer the
	/// whole-corpus door gave — same rows, same order, nobody else's
	/// records anywhere near it — and the `arriving` count, the one
	/// whole-corpus question left, rides the first page only.
	#[test]
	fn facts_pages_are_cursored_without_touching_the_rest_of_the_box() {
		let mut db = DB::default();
		for id in 1..=50u64 {
			// Two sit out as still crossing (no name yet), one because it
			// doesn't know its own hash
			match id {
				7 | 19 => seed(&mut db, id, "", "anna"),
				23 => {
					db.add(
						Media {
							id: id.into(),
							name: "hashless.bin".into(),
							meta: FileMeta::default(),
							..Default::default()
						},
						"anna".into(),
					);
					id.into()
				},
				_ => seed(&mut db, id, &format!("{id}.bin"), "anna"),
			};
		}
		// Somebody else's fifty, on the same box
		for id in 100..=150u64 {
			seed(&mut db, id, &format!("{id}.bin"), "bob");
		}

		let expected: Vec<MediaId> = (1..=50u64)
			.filter(|id| ![7, 19, 23].contains(id))
			.map(MediaId::from)
			.collect();

		// The whole answer, in one page — the golden the pages must equal
		let whole = db.facts_mine_page("anna", None, MAX_PAGE);
		let whole_ids: Vec<MediaId> = whole.rows.iter().map(|r| r.id).collect();
		assert_eq!(whole_ids, expected, "ascending by id, nobody else's");
		assert!(!whole.more);
		assert_eq!(whole.arriving, Some(2), "the two still crossing, counted");

		// …and the same answer, ten at a time
		let mut paged: Vec<MediaId> = Vec::new();
		let mut after = None;
		let mut pages = 0;
		loop {
			let page = db.facts_mine_page("anna", after, 10);
			pages += 1;
			if pages == 1 {
				assert_eq!(page.arriving, Some(2), "page one counts");
			} else {
				assert_eq!(page.arriving, None, "and nobody after it does");
			}
			assert!(page.rows.len() <= 10);
			paged.extend(page.rows.iter().map(|r| r.id));
			after = page.rows.last().map(|r| r.id);
			if !page.more {
				break;
			}
			assert_eq!(page.rows.len(), 10, "`more` means the page was full");
		}
		assert_eq!(paged, expected, "the pages reassemble the whole answer");
		assert_eq!(pages, 5, "47 rows, ten a page");

		// A row is the record's own facts, unchanged by where in the paging
		// it landed
		let mid = db.facts_mine_page("anna", Some(30u64.into()), 1);
		assert_eq!(mid.rows[0].id, MediaId::from(31u64));
		assert_eq!(mid.rows[0].name, "31.bin");
		assert_eq!(mid.rows[0].b3.len(), 64, "lowercase hex");
		assert!(mid.more);

		// The end of the range is honest about being the end
		let end = db.facts_mine_page("anna", Some(50u64.into()), 10);
		assert!(end.rows.is_empty() && !end.more && end.arriving.is_none());

		// And somebody who owns nothing gets nothing, not everybody's
		let nobody = db.facts_mine_page("nina", None, 10);
		assert!(nobody.rows.is_empty() && !nobody.more);
		assert_eq!(nobody.arriving, Some(0));
	}

	/// Rows exist only for records a tree of the asker's names, so a page
	/// over an id range is **sparse** — it can answer fewer rows than
	/// `limit`, or none at all, and still have pages behind it. That is
	/// what `next` is for: the last id *examined*, which runs ahead of the
	/// last row. Walking it must land on exactly the named records, with
	/// the two scopings [`DB::places_of`] has always held — another
	/// person's journal of the same bytes is theirs, and an ingest's
	/// `.receipts` is machine matter rather than a place.
	#[test]
	fn a_places_page_is_sparse_and_carries_next() {
		let mut db = DB::default();
		for id in 1..=30u64 {
			seed(&mut db, id, &format!("{id}.bin"), "anna");
		}
		// Five of the thirty sit somewhere, spread so most pages are thin
		let named = [3u64, 4, 17, 22, 30];
		for id in named {
			file_at(
				&mut db,
				id.into(),
				&["hosts", "laptop", "Downloads"],
				&format!("{id}.bin"),
				"anna",
				id * 1_000_000_000,
			);
		}
		// The same bytes, twice more: nina's own journal of one of them, and
		// an ingest receipt of another. Neither is a place anna may see.
		file_at(
			&mut db,
			4u64.into(),
			&["hosts", "pc", "Secrets"],
			"hers.bin",
			"nina",
			9_000_000_000,
		);
		file_at(
			&mut db,
			17u64.into(),
			&["hosts", "laptop", ".receipts"],
			"run.json",
			"anna",
			18_000_000_000,
		);

		let mut seen: Vec<(MediaId, Vec<String>, Option<u64>)> = Vec::new();
		let mut after = None;
		let mut pages = 0;
		let mut thin = 0;
		loop {
			let page = db.facts_places_page("anna", after, 10);
			pages += 1;
			assert!(page.rows.len() <= 10);
			if page.rows.len() < 10 && page.more {
				thin += 1;
			}
			for row in &page.rows {
				seen.push((row.id, row.paths.clone(), row.mtime));
			}
			assert_eq!(
				page.next,
				Some(MediaId::from((pages * 10).min(30) as u64)),
				"the cursor is the last id examined, not the last row"
			);
			after = page.next;
			if !page.more {
				break;
			}
		}
		assert_eq!(pages, 3, "thirty ids, ten a page");
		assert!(thin > 0, "a page carried fewer rows than its limit");

		// The union over the pages is exactly the named five
		assert_eq!(
			seen.iter().map(|(id, ..)| *id).collect::<Vec<_>>(),
			named
				.iter()
				.map(|id| MediaId::from(*id))
				.collect::<Vec<_>>()
		);
		for (id, paths, mtime) in &seen {
			let n = id.inner();
			assert_eq!(
				paths,
				&[format!("hosts/laptop/Downloads/{n}.bin")],
				"{id:?}"
			);
			// Every machine's clock, newest wins, seconds on the wire — the
			// same reading the `mtime` filter answers by, so it reads the
			// entries a *place* never would: nina's journal of the same bytes
			// (9 s) and the ingest's own receipt (18 s) both count as a
			// machine having written them.
			let newest = match n {
				4 => 9,
				17 => 18,
				_ => n,
			};
			assert_eq!(*mtime, Some(newest), "{id:?}");
		}

		// Past the end: nothing examined, nothing to resume from
		let end = db.facts_places_page("anna", Some(30u64.into()), 10);
		assert!(end.rows.is_empty() && !end.more && end.next.is_none());

		// nina's own entry is hers alone — she owns none of these records,
		// so the door tells her nothing about them
		let hers = db.facts_places_page("nina", None, 10);
		assert!(hers.rows.is_empty() && !hers.more && hers.next.is_none());
	}

	/// The cliff, guarded. This is the shape that hung a real box: 263k
	/// records, and every page of `facts/places` paying for all of them —
	/// two whole-tree walks and a path string built for every entry, per
	/// page, fifty-three pages deep. At the honesty benchmark's scale
	/// (200k records, 500k entries) the old door took tens of seconds for
	/// one page and the request 408'd before it finished.
	///
	/// A second, not a benchmark: the assert is there to fail loudly if a
	/// whole-box pass ever creeps back into this door, not to measure it.
	/// `#[ignore]`d like the honesty benchmark — run it with
	/// `cargo test -p kurji facts_mine:: -- --ignored --nocapture`.
	#[test]
	#[ignore]
	fn one_places_page_stays_under_a_second_at_200k_records() {
		use std::time::Instant;

		let records = 200_000u64;
		let mut db = DB::default();
		let built = Instant::now();
		let mut blobs: Vec<crate::db::meta::BlobHash> = Vec::with_capacity(records as usize);
		for id in 1..=records {
			let meta = FileMeta::from(&id.to_le_bytes().to_vec());
			blobs.push(meta.b3().unwrap());
			db.add(
				Media {
					id: id.into(),
					name: format!("{id}.bin"),
					meta,
					..Default::default()
				},
				"anna".into(),
			);
		}

		// 500k entries over those 200k blobs — the same bytes named on
		// several machines, which is the whole point of a places list
		let dirs = 500usize;
		let files = 1000usize;
		let base = db
			.tree_mut()
			.ensure_path(Tree::root(), ["hosts", "bench"], "anna")
			.unwrap();
		for d in 0..dirs {
			let parent = db
				.tree_mut()
				.ensure_dir(base, &format!("dir_{d:03}"), "anna")
				.unwrap();
			for f in 0..files {
				let blob = blobs[(d * files + f) % blobs.len()];
				db.tree_mut()
					.upsert(
						parent,
						&format!("file_{f:04}"),
						Stat {
							kind: EntryKind::File,
							blob: Some(blob),
							size: 1,
							mtime: (f as u64 + 1) * 1_000_000_000,
						},
						"anna",
					)
					.unwrap();
			}
			// The journal's outbox is the write-through's, not this test's
			db.tree_mut().take_dirt();
		}
		println!("built in {:?}", built.elapsed());

		// One page, the client's own size (`snapshot.js`, PAGE = 5000)
		let asked = Instant::now();
		let page = db.facts_places_page("anna", None, 5_000);
		let took = asked.elapsed();
		println!("one places page: {took:?}, {} row(s)", page.rows.len());
		assert!(page.more, "200k records, 5k a page");
		assert!(
			took < std::time::Duration::from_secs(1),
			"a places page took {took:?} — something walks the whole box again"
		);

		// …and so does a page from deep in the range, where the old door
		// paid exactly the same price
		let asked = Instant::now();
		let deep = db.facts_places_page("anna", Some(150_000u64.into()), 5_000);
		let took = asked.elapsed();
		println!("a deep places page: {took:?}, {} row(s)", deep.rows.len());
		assert!(
			took < std::time::Duration::from_secs(1),
			"a deep places page took {took:?}"
		);
	}
}
