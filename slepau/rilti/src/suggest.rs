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

/// `POST /suggest`'s body: the shelf's albums, the device's clock, the device's
/// own seed, and how many picks it wants.
///
/// `now` is the asker's unix seconds — the device's clock, never the box's,
/// because "today" and "this hour" are the day and hour the person is in.
#[derive(Deserialize, Debug, Clone)]
pub struct Ask {
	pub now: u64,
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

/// The door's answer: the picks, best first, and whether the member has
/// played anything at all.
///
/// **`cold` is the one thing the rail cannot read off the picks.** With no
/// plays the ranker can only answer from the collection's own shape
/// (`crate::rank::Weights::core`), and the screen says so in one line above
/// the rail instead of pretending the offers are a memory of the member's.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Answer {
	pub picks: Vec<Pick>,
	pub cold: bool,
}

/// The album as the ranker sees it: an id, the two tags, the track ids its
/// plays are keyed by, and the family lists it is on. The shelf's key is the
/// identity — the same string the app already holds — and its tracks are the
/// only extra thing the ranker needs (`crate::rank::Candidate`).
fn candidate(album: &Album, playlists: &[Listed]) -> Candidate {
	let tracks: Vec<String> = album.tracks.iter().map(|track| track.id.clone()).collect();
	Candidate {
		id: album.key.clone(),
		title: album.title.clone(),
		artist: album.artist.clone(),
		album: album.title.clone(),
		// A candidate is an *album*: the shelf's tracks carry their own lengths
		// now (the app's list prints `4:21`), but nothing here sums them, and no
		// v1 term divides by one. 0 is an honest unknown.
		duration: 0,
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
	let ranked: Vec<Ranked> = rank::rank(now, history, &pool, seed, limit.min(MOST));
	// The shelf's albums, by the key the ranker answered with. A missing key
	// cannot happen — the pool was built from these albums — and dropping it
	// is the honest answer if it ever did.
	let mut by_key: std::collections::BTreeMap<&str, &Album> = albums
		.iter()
		.map(|album| (album.key.as_str(), album))
		.collect();
	let picks = ranked
		.into_iter()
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
		cold: history.plays.is_empty(),
	}
}
