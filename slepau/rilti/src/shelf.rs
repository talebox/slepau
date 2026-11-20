//! The shelf — an album is its tags, and a track's order is its filename.
//!
//! **Derived on read, never stored** (`docs/rilti.md` §1, §2): kurji owns the
//! files, the tags and the views; the app reads the audio rows from kurji's
//! one paged listing door and hands them here, and what comes back is the
//! grouping every client shares. That is the whole reason the fold lives on
//! the box and not in the app: two phones folding their own rows could group
//! the same library differently.
//!
//! Nothing here opens a file, probes a tag or asks the box for one. A [`Row`]
//! is what kurji already answered — `slepau/kurji/src/db/probe.rs` reads
//! `title`/`artist`/`album`/`duration` and `has_cover`, and no more — and the
//! fields the shelf does not group on are ignored on the way in, so kurji may
//! grow its row without moving this door.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One audio row, as kurji's `views/{id}/paged` answers it: the fields the
/// shelf reads and nothing else. Unknown keys are ignored on purpose —
/// kurji's row is kurji's shape.
#[derive(Deserialize, Clone)]
pub struct Row {
	/// The record's own proquint id — what a client asks kurji for the bytes
	/// (and, when this is the album's cover, the picture) by.
	pub id: String,
	/// The file's name. `Probe` reads no track number (`docs/rilti.md` §2:
	/// "v1's album order is the filename's order"), so this **is** the order.
	pub name: String,
	#[serde(default)]
	pub meta: Meta,
}

#[derive(Deserialize, Default, Clone)]
pub struct Meta {
	#[serde(default)]
	pub probe: Option<Probe>,
}

/// The three tags, the one length and the one flag, as kurji's probe carries
/// them.
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Probe {
	pub title: Option<String>,
	pub artist: Option<String>,
	pub album: Option<String>,
	/// How long the file runs, in seconds (`probe.rs`'s `Probe::duration`, the
	/// number the screen reads as `4:21`). `None` is an unmeasured track — a
	/// record whose probe never landed — and is said as nothing at all.
	pub duration: Option<f32>,
	/// Is there an attached picture? A cover is drawn from a record that has
	/// one (`slepau/kurji/src/db/task/convert.rs`, `audio_poster`).
	pub has_cover: bool,
}

/// An album: the pair its tracks' tags agree on, its tracks in filename
/// order, and the record a client draws as the cover.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Album {
	/// The identity of `(artist, title)`. JSON-escaped, so no separator a tag
	/// may carry can make two pairs one key.
	pub key: String,
	pub artist: String,
	pub title: String,
	/// The album's first track **by filename** that carries a picture; `null`
	/// when no track does. The app asks kurji to draw it rather than drawing
	/// anything itself.
	#[serde(default)]
	pub cover: Option<String>,
	pub tracks: Vec<Track>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Track {
	pub id: String,
	pub title: String,
	/// The track's own length, as kurji measured it — `None`, never `0`, for a
	/// track whose probe carried none (the same refusal the app's
	/// `@utils/media::duration_pretty` makes). Skipped when absent, so a row the
	/// box never measured answers the track it always did.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub duration: Option<f32>,
}

/// The shelf: the audio rows in, the albums out — one album per
/// `(artist, album)` tag pair, each with its tracks in filename order.
///
/// A row whose tags name no album is left off: slice 1 has albums and no
/// "all music" screen, and a track with no album has no album to join.
///
/// The rows' own arrival order is not an input. Two callers that hand over
/// the same rows differently get the same shelf, in the same album order —
/// which is the whole reason this is a function on the box.
pub fn shelf(rows: impl IntoIterator<Item = Row>) -> Vec<Album> {
	let mut found: BTreeMap<(String, String), Found> = BTreeMap::new();
	for row in rows {
		// A row with no probe has no tags at all (an unprobed record): there
		// is no album for it to be in.
		let Some(probe) = row.meta.probe else {
			continue;
		};
		let Some(title) = probe.album else { continue };
		// A missing artist is an honest empty one: the album tag still names
		// the album, and two tagless-artist albums stay two by their titles.
		let artist = probe.artist.unwrap_or_default();
		let track = Track {
			id: row.id,
			// A track with no `title` tag is called by its filename, extension
			// and all — the file is the only name it has, and inventing a
			// prettier one would be rilti reading a name kurji never gave it.
			title: probe.title.unwrap_or_else(|| row.name.clone()),
			duration: probe.duration,
		};
		let album = found
			.entry((artist.clone(), title.clone()))
			.or_insert_with(|| Found {
				album: Album {
					key: pair_key(&artist, &title),
					artist,
					title,
					cover: None,
					tracks: Vec::new(),
				},
				// (filename, track, has_cover) until the order is known
				rows: Vec::new(),
			});
		album.rows.push((row.name, track, probe.has_cover));
	}
	found
		.into_values()
		.map(|mut found| {
			// The filename is the order. `sort_by` keeps equal names in their
			// arrival order, which is the only tie-break a filename has.
			found.rows.sort_by(|a, b| a.0.cmp(&b.0));
			found.album.cover = found
				.rows
				.iter()
				.find(|(_, _, cover)| *cover)
				.map(|(_, track, _)| track.id.clone());
			found.album.tracks = found.rows.into_iter().map(|(_, track, _)| track).collect();
			found.album
		})
		.collect()
}

/// One album's tracks as they arrive, before the filename has ordered them.
struct Found {
	album: Album,
	rows: Vec<(String, Track, bool)>,
}

/// The pair's own spelling, JSON-escaped: an album's identity is its two tags
/// and nothing else, and no delimiter a tag could contain can make two pairs
/// one key.
fn pair_key(artist: &str, album: &str) -> String {
	serde_json::to_string(&[artist, album]).expect("two strings are always JSON")
}

#[cfg(test)]
mod tests {
	use super::*;

	fn row(
		id: &str,
		name: &str,
		title: Option<&str>,
		artist: Option<&str>,
		album: Option<&str>,
		has_cover: bool,
	) -> Row {
		Row {
			id: id.into(),
			name: name.into(),
			meta: Meta {
				probe: Some(Probe {
					title: title.map(Into::into),
					artist: artist.map(Into::into),
					album: album.map(Into::into),
					duration: Some(211.5),
					has_cover,
				}),
			},
		}
	}

	fn titles(album: &Album) -> Vec<&str> {
		album.tracks.iter().map(|t| t.title.as_str()).collect()
	}

	/// **The one rule the shelf has.** An album is the pair its tracks' tags
	/// agree on — not the folder they came from and not one album per track —
	/// and inside it the order is the filename's, whatever order the rows
	/// arrived in.
	#[test]
	fn an_album_is_its_tags_and_its_order_is_the_filename() {
		let albums = shelf(vec![
			row(
				"babab_dabab",
				"02. Second.flac",
				Some("Second"),
				Some("Lady Gaga"),
				Some("The Fame"),
				true,
			),
			row(
				"babab_dabad",
				"10. Tenth.flac",
				Some("Tenth"),
				Some("Lady Gaga"),
				Some("The Fame"),
				false,
			),
			row(
				"babab_dabaf",
				"01. First.flac",
				Some("First"),
				Some("Lady Gaga"),
				Some("The Fame"),
				false,
			),
		]);

		assert_eq!(albums.len(), 1, "three rows that agree are one album");
		let album = &albums[0];
		assert_eq!(album.artist, "Lady Gaga");
		assert_eq!(album.title, "The Fame");
		assert_eq!(titles(album), ["First", "Second", "Tenth"]);
		// The cover is the first track *by filename* that has a picture, not
		// the first row that arrived and not a track that has none.
		assert_eq!(album.cover.as_deref(), Some("babab_dabab"));

		// Two albums whose files share names (one folder, two albums; or two
		// folders, one album — the fold never reads a path) are two albums
		// because their album tags say so.
		let albums = shelf(vec![
			row(
				"babab_dabab",
				"01. First.flac",
				Some("First"),
				Some("Lady Gaga"),
				Some("The Fame"),
				false,
			),
			row(
				"losab_barub",
				"01. First.flac",
				Some("First"),
				Some("Lady Gaga"),
				Some("Born This Way"),
				false,
			),
		]);
		assert_eq!(albums.len(), 2, "the album tag decides, not the filename");
		assert_ne!(albums[0].key, albums[1].key);
		assert_eq!(albums[0].cover, None, "no picture, no cover");
	}

	/// **A track carries its own length** — the number the screen reads as
	/// `4:21` — and a track kurji never measured carries none, which is not the
	/// same thing as a length of zero.
	#[test]
	fn a_track_carries_the_length_kurji_measured() {
		let albums = shelf(vec![
			row(
				"babab_dabab",
				"01. First.flac",
				Some("First"),
				Some("Mira Vane"),
				Some("Night Ferry"),
				false,
			),
			// The same album, one file whose probe carries no duration.
			Row {
				id: "babab_dabad".into(),
				name: "02. Second.flac".into(),
				meta: Meta {
					probe: Some(Probe {
						title: Some("Second".into()),
						artist: Some("Mira Vane".into()),
						album: Some("Night Ferry".into()),
						..Default::default()
					}),
				},
			},
		]);

		assert_eq!(albums.len(), 1);
		assert_eq!(albums[0].tracks[0].duration, Some(211.5));
		assert_eq!(
			albums[0].tracks[1].duration, None,
			"an unmeasured track says nothing, never 0:00"
		);
	}

	/// The order is the shelf's own, not the rows': the same rows reversed are
	/// the same shelf, and a row whose tags name no album is left off rather
	/// than collected under a made-up one.
	#[test]
	fn the_shelf_does_not_depend_on_the_order_the_rows_arrived() {
		let rows = vec![
			row(
				"babab_dabad",
				"02. Second.flac",
				Some("Second"),
				Some("A"),
				Some("One"),
				false,
			),
			row(
				"babab_dabab",
				"01. First.flac",
				Some("First"),
				Some("A"),
				Some("One"),
				false,
			),
			row(
				"losab_barub",
				"01. First.flac",
				Some("First"),
				Some("B"),
				Some("Two"),
				false,
			),
			row(
				"todag_hasil",
				"loose.flac",
				Some("Loose"),
				Some("A"),
				None,
				false,
			),
		];
		let forward = shelf(rows.clone());
		let backward = shelf(rows.into_iter().rev());

		assert_eq!(forward, backward);
		assert_eq!(
			forward.len(),
			2,
			"a track with no album tag is not an album"
		);
	}
}
