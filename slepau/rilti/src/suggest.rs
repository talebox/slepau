//! **What's next, asked** (`docs/rilti.md` §3, slice 3).
//!
//! The door's shape and the one mapping it needs: the caller hands in the
//! shelf it already holds (the box grouped it — `crate::shelf`), plus its own
//! clock, what its device is playing and how many picks it wants. The rank
//! itself is [`crate::rank::rank`]; this file only says what an album looks
//! like to the ranker and gives the answer back as the shelf's own albums,
//! each with its score and the one line the screen prints.
//!
//! **The history is not in the body.** The handler folds the asker's own
//! listening ([`crate::spine::history`]) — one member's plays can never move
//! another's suggestions, and a caller cannot hand in a history at all. The
//! playlists *are* the family's and are handed in by the door, folded from
//! the same log: a candidate whose tracks are on a list carries its name into
//! [`Candidate::playlists`] (`docs/rilti.md` §3's membership term, slice 4).

use serde::{Deserialize, Serialize};

use crate::{
	play::History,
	playlist::Listed,
	rank::{self, Candidate, Ranked, Seed},
	shelf::Album,
};

/// How many picks the door answers when the asker does not say.
pub const PICKS: usize = 5;

/// The most one ask may return: a rail, not a history screen.
pub const MOST: usize = 50;

/// The most albums one ask may hand in — the ranker scores every candidate
/// against the whole pool, so an uncapped body is quadratic work in one poll.
/// A family library is tens to hundreds of albums; a thousand is already a
/// library nobody scrolls to the end of.
pub const MAX_ALBUMS: usize = 1_000;

/// The most tracks one album in an ask may name. An album's tracks are the ids
/// its plays are looked up by, so this sizes the index the ranker builds; the
/// same body limit that allowed a million albums would allow a million tracks
/// in one.
pub const MAX_TRACKS: usize = 256;

/// **The cap at the door**, as `paged_query` caps a paged ask at kurji's door:
/// a caller-authored body sizes the work directly, so a body past either
/// ceiling is refused in a sentence that names the number.
pub fn check(albums: &[Album]) -> Result<(), String> {
	if albums.len() > MAX_ALBUMS {
		return Err(format!(
			"At most {MAX_ALBUMS} albums per ask; this one carries {}.",
			albums.len()
		));
	}
	if let Some(album) = albums.iter().find(|album| album.tracks.len() > MAX_TRACKS) {
		return Err(format!(
			"At most {MAX_TRACKS} tracks per album; '{}' carries {}.",
			album.key,
			album.tracks.len()
		));
	}
	Ok(())
}

/// **The most plays a member may have and the library still be what is
/// talking.** Two records cannot fill a rail of five — and both may be the same
/// one — so at two the shelf's shape still says most of what the rail offers;
/// the third play is a history. `cold` is thinness, never emptiness: the first
/// play used to flip the honest lede off with the shape still doing the work
/// (the owner, 2026-11-28).
pub const COLD_PLAYS: usize = 2;

/// `POST /suggest`'s body: the shelf's albums, the device's clock, the device's
/// own seed, and how many picks it wants.
///
/// `now` is the asker's unix seconds — the device's clock, never the box's,
/// because "today" and "this hour" are the day and hour the person is in.
/// `tz_offset` is that clock's own offset in minutes, with
/// `Date.getTimezoneOffset()`'s sign (minutes to add to local time to get
/// UTC): the ranker buckets the day and the hour by the person's, never the
/// box's. It is optional on the wire — `#[serde(default)]` is a zero offset,
/// which is every caller that predates it.
#[derive(Deserialize, Debug, Clone)]
pub struct Ask {
	pub now: u64,
	/// The device's offset in minutes, `Date.getTimezoneOffset()`'s sign — see
	/// the doc above; a caller that never says is UTC.
	#[serde(default)]
	pub tz_offset: i32,
	#[serde(default)]
	pub seed: Seed,
	#[serde(default = "picks")]
	pub limit: usize,
	/// The shelf, handed back: `[Album]` as `POST /shelf` answered it.
	#[serde(default)]
	pub albums: Vec<Album>,
}

fn picks() -> usize { PICKS }

/// One album offered, with its arithmetic: the shelf's own album, its score,
/// and the sentence the screen prints.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Pick {
	#[serde(flatten)]
	pub album: Album,
	pub score: i64,
	pub why: String,
}

/// The door's answer: the picks, best first, whether the member's history is
/// thin, and whether the rail is empty because nothing stood out.
///
/// **`cold` is the one thing the rail cannot read off the picks.** With a thin
/// history ([`COLD_PLAYS`]) the ranker is mostly answering from the
/// collection's own shape (`crate::rank::Weights::core`), and the screen says
/// so in one line above the rail instead of pretending the offers are a
/// memory of the member's.
///
/// **`quiet` is the rail's other silence** (the owner, 2026-11-28): every
/// candidate's own score was zero or a brake, so no record earned an offer and
/// `picks` is empty. The screen says *nothing stands out* rather than drawing
/// an empty tab; `picks` alone cannot tell that from a refusal. Both fields
/// are additive on the wire — every reader that knew only `picks` is unchanged.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Answer {
	pub picks: Vec<Pick>,
	pub cold: bool,
	pub quiet: bool,
}

/// The album as the ranker sees it: an id, the two tags, the track ids its
/// plays are keyed by, the album's own length, and the family lists it is on.
/// The shelf's key is the identity — the same string the app already holds —
/// and its tracks are the only extra thing the ranker needs
/// (`crate::rank::Candidate`).
fn candidate(album: &Album, playlists: &[Listed]) -> Candidate {
	let tracks: Vec<String> = album.tracks.iter().map(|track| track.id.clone()).collect();
	// **The album's length is the sum of its tracks'** — kurji's probe measured
	// each one (the app's list prints `4:21`), and a skip's rung is *how far
	// into the album* the hand got (`rank::skip_points`). A track nobody
	// measured adds nothing, the same refusal `browse.js::length_of` makes on
	// the screen; an album with no measured track at all sums to 0, which the
	// ranker reads as an honest unknown and answers with the absolute
	// `heard_ms` instead. The printed sentence is absolute either way.
	let seconds: f64 = album
		.tracks
		.iter()
		.filter_map(|track| track.duration)
		.map(f64::from)
		.sum();
	Candidate {
		id: album.key.clone(),
		title: album.title.clone(),
		artist: album.artist.clone(),
		album: album.title.clone(),
		duration: (seconds * 1000.0).round() as u64,
		playlists: playlists
			.iter()
			.filter(|list| list.tracks.iter().any(|id| tracks.contains(id)))
			.map(|list| list.name.clone())
			.collect(),
		tracks,
	}
}

/// **The ask answered**: the albums ranked, the top `limit` of them, each with
/// its reason.
///
/// Pure — the history and the playlists are handed in — so the door's test and
/// the ranker's share one arithmetic, and a reload that asks again asks the
/// same question.
pub fn suggest(
	now: u64,
	tz_offset: i32,
	history: &History,
	playlists: &[Listed],
	albums: &[Album],
	seed: Seed,
	limit: usize,
) -> Answer {
	let pool: Vec<Candidate> = albums
		.iter()
		.map(|album| candidate(album, playlists))
		.collect();
	// **`quiet` is the pool's word, not the cut's**: a caller that asks for no
	// picks still learns whether anything stood out, so the rank runs one deep
	// even then and the limit is taken from it.
	let cap = limit.min(MOST);
	let ranked: Vec<Ranked> = rank::rank(now, tz_offset, history, &pool, seed, cap.max(1));
	let quiet = ranked.is_empty();
	// The shelf's albums, by the key the ranker answered with. A missing key
	// cannot happen — the pool was built from these albums — and dropping it
	// is the honest answer if it ever did.
	let mut by_key: std::collections::BTreeMap<&str, &Album> = albums
		.iter()
		.map(|album| (album.key.as_str(), album))
		.collect();
	let picks = ranked
		.into_iter()
		.take(cap)
		.filter_map(|ranked| {
			by_key.remove(ranked.id.as_str()).map(|album| Pick {
				album: album.clone(),
				score: ranked.score,
				why: ranked.why,
			})
		})
		.collect();
	Answer {
		picks,
		cold: history.len() <= COLD_PLAYS,
		quiet,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		play::{Ended, Play},
		shelf::Track,
	};

	const NOW: u64 = 1_700_001_000;

	fn album(key: &str, durations: &[Option<f32>]) -> Album {
		Album {
			key: key.into(),
			artist: "Mira Vane".into(),
			title: "Night Ferry".into(),
			cover: None,
			tracks: durations
				.iter()
				.enumerate()
				.map(|(at, duration)| Track {
					id: format!("{key}{at}"),
					title: format!("Track {at}"),
					duration: *duration,
				})
				.collect(),
		}
	}

	fn plays(n: usize) -> History {
		History {
			plays: (0..n)
				.map(|at| Play {
					id: format!("x{at}"),
					at: NOW - 60,
					heard_ms: 1_000,
					ended: Ended::Skip,
				})
				.collect(),
		}
	}

	/// **An album's length is the sum of its tracks'** — kurji measured each
	/// one (the app's list prints `4:21`), and the ranker's skip rungs divide by
	/// the sum (`rank::skip_points`). A track nobody measured adds nothing, the
	/// same refusal the screen's `browse.js::length_of` makes; 0 is an honest
	/// unknown, never a `0:00` album.
	#[test]
	fn a_candidates_length_is_the_sum_of_its_tracks() {
		let measured = album("a", &[Some(211.5), Some(180.0), None]);
		assert_eq!(
			candidate(&measured, &[]).duration,
			391_500,
			"211.5 s + 180 s, in milliseconds"
		);
		let unmeasured = album("b", &[None, None]);
		assert_eq!(
			candidate(&unmeasured, &[]).duration,
			0,
			"nothing measured is nothing claimed"
		);
	}

	/// **Cold means thin, not empty** (the owner, 2026-11-28): the shape is
	/// still what is talking for a member with [`COLD_PLAYS`] plays — the first
	/// play used to flip the honest lede off — and the next play is a history.
	#[test]
	fn cold_is_thinness_not_emptiness() {
		let shelf = vec![album("a", &[Some(200.0)])];
		let at = |n| suggest(NOW, 0, &plays(n), &[], &shelf, Seed::default(), 5);
		assert!(at(0).cold, "nothing played is cold");
		assert!(at(COLD_PLAYS).cold, "a thin history is still cold");
		assert!(
			!at(COLD_PLAYS + 1).cold,
			"one play past the threshold is a history"
		);
	}

	/// **`quiet` is the rail's other silence** (the owner, 2026-11-28): every
	/// candidate was a brake, so no record earned an offer and the screen says
	/// *nothing stands out* rather than drawing an empty tab. A positive term —
	/// a list a hand made — is enough to make the rail speak again.
	#[test]
	fn the_answer_says_when_nothing_stood_out() {
		let shelf = vec![album("a", &[Some(180.0)])];
		let skipped = History {
			plays: vec![Play {
				id: "a0".into(),
				at: NOW - 60,
				heard_ms: 30_000,
				ended: Ended::Skip,
			}],
		};
		let answer = suggest(NOW, 0, &skipped, &[], &shelf, Seed::default(), 5);
		assert!(answer.picks.is_empty(), "{answer:?}");
		assert!(
			answer.quiet,
			"a rail of brakes is *nothing stands out*, not an empty tab"
		);

		let listed = [Listed {
			id: "rubend/sunday".into(),
			name: "Sunday".into(),
			tracks: vec!["a0".into()],
			at: 0,
			rev: 0,
			author: "rubend".into(),
			creator: "rubend".into(),
		}];
		let answer = suggest(
			NOW,
			0,
			&History::default(),
			&listed,
			&shelf,
			Seed::default(),
			5,
		);
		assert_eq!(answer.picks.len(), 1, "{answer:?}");
		assert!(!answer.quiet, "a listed album stands out");

		// A caller that asks for no picks still learns the pool's answer: the
		// flag is about the candidates, never the cut.
		let none = suggest(
			NOW,
			0,
			&History::default(),
			&listed,
			&shelf,
			Seed::default(),
			0,
		);
		assert!(none.picks.is_empty());
		assert!(!none.quiet, "nothing was cut: the listed album stood out");
	}
}
