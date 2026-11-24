//! **What's next — the arithmetic, and the set it is played in** (`docs/rilti.md`
//! §3, slice 3).
//!
//! One pure function and one table of weights: a deterministic, explainable
//! arithmetic over the plays a member already made. No model, no randomness,
//! no dependency — the same history and the same hour answer the same pick,
//! which is why the Play screen's first pick survives a reload without being
//! stored anywhere: the screen asks again and the fold says the same thing.
//!
//! **Two halves.** A score is *what one album has earned*; the set is *how a
//! few of them are put in order*, which is a different question — a DJ with a
//! favourite record does not play it four times running. So a candidate's
//! terms are summed into one score (§[`Weights`]), and then [`spread`] walks
//! the pool picking the best album each time, discounting the ones whose artist
//! is already on the rail. Both are integer arithmetic and both break ties on
//! the candidate's id, never on the order the pool arrived in.
//!
//! **The terms, and where each one is read from:**
//!
//! | term | read from | the sentence |
//! |---|---|---|
//! | a play, and how far it got | `ended: done` | *you finish this one* |
//! | a skip, and where on the bar | `ended: skip` + `heard_ms` | *you skip it after 12 s* / *at 2:10* |
//! | **recency** — every play above, aged | each play's `at` against the ask's `now` | (it scales the points, not the sentence) |
//! | **repetition** — the album itself, lately | its latest `at` | *you just heard this* / *you've played it twice today* |
//! | album/artist affinity | the same plays, summed across the artist's albums | *you've played them 12 times* |
//! | **the run** — the artist on the deck in the last 90 minutes | each play's `at`, and the candidate's own | *you were just playing them* |
//! | an artist you've left alone | the artist's latest `at` | *nothing from them in a week* |
//! | time of day | each play's `at` against the ask's hour of day | *you play it around this hour* |
//! | playlist membership | the `playlist` facts, folded and handed in | *it's on your Sunday list* |
//! | **the collection's shape** — how deep the library is on the artist, for a record with no play of its own | the pool itself | *your library keeps 8 of their albums* |
//! | what is playing, what just ended | the asker's [`Seed`] | *it's on now* / *it just played* |
//!
//! **Why the four bold ones are the upgrade.** v1 counted a play once and
//! forever: an album heard to its end three years ago outranked one heard to
//! its end last night, and the pool's own size had nothing to say. Recency
//! makes a play's worth fade by buckets (a day, a week, a month, beyond) so
//! *what you are listening to now* is what the rail is about. Repetition is
//! the same fact from the other side, read as a brake rather than a boost: the
//! album you heard an hour ago steps aside. The run is the session's own
//! momentum — a member three tracks into an artist gets offered *more of that
//! artist*, never the same record again. And the collection's shape is all a
//! cold start has: with no plays of its own, the artist the library keeps most of
//! is the one the rail can honestly open on.
//!
//! **The clock is read in buckets**, never in seconds: a UTC day, a UTC hour of
//! day and a few spans (six hours, ninety minutes, a day, a week, a month), all
//! compared against the `now` the device hands in. So "the same inputs" means
//! the same history *and the same hour*, and a reload a minute later folds the
//! same pick — the claim this slice's proof rests on. A member's local hour
//! would be a second field in the ask, and §3's signature carries only `now`;
//! the hour bucket is the one both the box and the phone compute from the same
//! number.
//!
//! **A skip is only worth ranking because it carries its position**: a skip at
//! 12 s says the album never got a chance, and one at 2:10 says something
//! else. Slice 2's `heard_ms` answers *skipped at 2:10* exactly; what v1
//! cannot say is *skipped at 2:10 of 3:20* — the shelf carries each track's
//! own duration (the app's track list prints `4:21`), but a [`Candidate`] is an
//! album and nothing sums its tracks, so its `duration` is 0 and unused and no
//! signal here divides by it.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::play::{Ended, History, Play};

/// **The whole recommender**: one table of weights, in points. A term's points
/// are added to the album's score, and the largest term of the score's own sign
/// is the sentence [`Ranked::why`] prints, so every answer carries its
/// arithmetic.
///
/// The numbers are the argument, not a fit: a skip before 20 s outweighs one
/// play that ran out, an album heard within six hours gives way to one that was
/// not, and what is on the bar right now is not a suggestion. `spread` is not a
/// term — it is the set's rule, subtracted only while choosing the order
/// ([`spread`]), never from a pick's own score. Slice 6's `smuni` would add a
/// signal beside these, never replace them.
struct Weights {
	/// A play that ran out, before recency.
	done: i64,
	/// A play the album's own stop cut short.
	stop: i64,
	/// How many stop points one album may collect.
	stop_cap: i64,
	/// A skip before 20 s — a hand that never settled.
	skip_soon: i64,
	/// A skip with 20 s to 2 minutes behind it.
	skip: i64,
	/// A skip after 2 minutes — a hand that nearly stayed.
	skip_far: i64,
	/// How far the history term reaches, up and down: an album heard twenty
	/// times is a favourite, not twenty times more of one.
	cap: i64,
	/// Per play that ran out, across the artist's albums in the pool.
	affinity: i64,
	affinity_cap: i64,
	/// Per play at the hour being asked about.
	habit: i64,
	habit_cap: i64,
	/// **The run**: the artist is on the deck in the last ninety minutes and
	/// this album is not — *more of them*, never the same record again.
	momentum: i64,
	/// An artist whose latest play is a week old or more.
	returning: i64,
	/// **Repetition**: this album itself, heard within the last six hours.
	fresh: i64,
	/// …or earlier today, one push back rather than two.
	repeat_today: i64,
	/// A track on one of the family's playlists — the one term a list a hand
	/// made can add.
	listed: i64,
	/// **The collection's shape**: per album the artist has in the pool beyond
	/// the second, for a record with no play of its own — so an artist the
	/// library keeps two of earns nothing (*two* is not a centre of gravity,
	/// *eight* is), and a record a member has already chosen between is ranked
	/// on that history rather than on its neighbours' weight.
	core: i64,
	core_cap: i64,
	/// The track on the bar right now.
	playing: i64,
	/// The track that just ended.
	ended: i64,
	/// **The set's rule**: what it costs to offer a second (then third) album
	/// by an artist already on the rail. Not a term — see [`spread`].
	spread: i64,
}

const W: Weights = Weights {
	done: 40,
	stop: 8,
	stop_cap: 40,
	skip_soon: -70,
	skip: -45,
	skip_far: -20,
	cap: 160,
	affinity: 6,
	affinity_cap: 30,
	habit: 4,
	habit_cap: 12,
	momentum: 35,
	returning: 20,
	fresh: -45,
	repeat_today: -20,
	listed: 25,
	core: 6,
	core_cap: 24,
	playing: -1000,
	ended: -300,
	spread: 60,
};

/// A skip's points by where the hand left the bar (`heard_ms`) — the one
/// place the position enters the arithmetic.
fn skip_points(heard_ms: u64) -> i64 {
	if heard_ms < 20_000 {
		W.skip_soon
	} else if heard_ms < 120_000 {
		W.skip
	} else {
		W.skip_far
	}
}

/// **How much a play is still worth, by its age** — the recency rung. Within a
/// day it is worth what it says; then a half, then a quarter, and a floor of an
/// eighth beyond a month, because a play three years old is a fact about the
/// library and not about tonight. Integer division throughout, so the same
/// history answers to the last point.
///
/// The floor is deliberate: a member who has heard nothing for a season still
/// gets a rail, and one they finished a year ago is a better offer than one
/// they never touched.
fn aged(points: i64, age: u64) -> i64 {
	if age < DAY {
		points
	} else if age < WEEK {
		points / 2
	} else if age < MONTH {
		points / 4
	} else {
		points / 8
	}
}

/// **One thing the asker could play next**: an album, as the ranker sees it —
/// cursory ids and names, never a stored row.
///
/// §3's field list is `id, title, artist, album, duration`; read at album
/// grain `id` is the shelf's key and `title` is the album's name (`album`
/// repeats it, because a track candidate would need them apart and §3's pool
/// was spelled for one). The one field added is [`Candidate::tracks`]: a play
/// is keyed by the *track* it is about, and without the album's track ids a
/// candidate could not read its own history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
	/// The album's identity — the shelf's `key`.
	pub id: String,
	pub title: String,
	pub artist: String,
	/// The album tag this candidate belongs to (the same string as `title`
	/// for an album candidate).
	pub album: String,
	/// The album's length in milliseconds when the asker knows it — unused by
	/// v1's terms, which read the absolute `heard_ms`, so 0 is an honest
	/// unknown.
	pub duration: u64,
	/// The ids its plays are keyed by.
	pub tracks: Vec<String>,
	/// The names of the family's playlists its tracks are on, newest first —
	/// `slepau/rilti/src/suggest.rs` folds them in from the `playlist` facts.
	/// Empty is "on no list", the ordinary case.
	pub playlists: Vec<String>,
}

/// **What the device is doing right now** — the one part of the ask the
/// history cannot say: the track on the bar and the track that just left it.
/// Both are track ids; the ranker maps them to their album through the pool.
#[derive(serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Seed {
	pub playing: Option<String>,
	pub ended: Option<String>,
}

/// One answer: the candidate's id, its score, and the one line the screen
/// prints — the largest term of the score's own sign.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Ranked {
	pub id: String,
	pub score: i64,
	pub why: String,
}

/// **What's next.** Ranked candidates, best first, at most `limit` of them —
/// best first *as a set*: the order [`spread`] chose, and each pick's `score`
/// the arithmetic its own album earned.
///
/// Deterministic to the last digit: the score is integer arithmetic over the
/// history and the clock's buckets, and every tie is broken by the candidate's
/// `id` — never by the order the pool arrived in, because a fold that depends
/// on arrival order is the bug this design exists to refuse.
pub fn rank(
	now: u64,
	history: &History,
	pool: &[Candidate],
	seed: Seed,
	limit: usize,
) -> Vec<Ranked> {
	// The history is indexed **once**, by the track a play is about: a play is
	// read per candidate and per pair, and scanning the member's whole log for
	// each of them is what made one ask quadratic in the pool and the history.
	let index = Index::of(history);
	// …and an artist's albums earn their affinity together, so each artist's
	// plays are folded once rather than once per candidate that names it.
	let mut by_artist: HashMap<&str, Vec<&Play>> = HashMap::new();
	// …and the collection's own shape is one count per artist, read off the
	// pool the asker handed in (`Weights::core`).
	let mut depth: HashMap<&str, i64> = HashMap::new();
	for candidate in pool {
		by_artist
			.entry(candidate.artist.as_str())
			.or_default()
			.extend(index.plays(&candidate.tracks));
		*depth.entry(candidate.artist.as_str()).or_default() += 1;
	}
	let scored: Vec<(&Candidate, i64, String)> = pool
		.iter()
		.map(|candidate| {
			let artist_plays = by_artist
				.get(candidate.artist.as_str())
				.map(Vec::as_slice)
				.unwrap_or(&[]);
			let artist_albums = depth.get(candidate.artist.as_str()).copied().unwrap_or(1);
			let (score, why) =
				score_of(now, &index, artist_plays, artist_albums, candidate, &seed);
			(candidate, score, why)
		})
		.collect();
	spread(&scored, limit)
}

/// **The set's rule** — the pool's scores in, the rail's order out.
///
/// A greedy pick, `limit` times: the best album left, where *best* means its
/// own score minus `W.spread` for every pick already taken from the same
/// artist. So a second album by an artist on the rail must beat the rest of the
/// library by sixty points to be offered, and a third by a hundred and twenty —
/// which is what makes a rail read as a DJ's few records rather than as the
/// shelf's first three. Nothing about a pick's own `score` moves: the discount
/// is the order's, and a picture of the arithmetic stays true.
///
/// Complexity is `limit × pool`, and `limit` is capped at the door (`suggest::
/// MOST`), so this is the same order of work as scoring the pool once.
fn spread(scored: &[(&Candidate, i64, String)], limit: usize) -> Vec<Ranked> {
	let mut taken: Vec<usize> = Vec::new();
	let mut used: Vec<bool> = vec![false; scored.len()];
	let mut same_artist: HashMap<&str, i64> = HashMap::new();
	while taken.len() < limit.min(scored.len()) {
		let mut best: Option<(i64, &str, usize)> = None;
		for (at, (candidate, score, _)) in scored.iter().enumerate() {
			if used[at] {
				continue;
			}
			let repeats = same_artist
				.get(candidate.artist.as_str())
				.copied()
				.unwrap_or(0);
			let adjusted = score - W.spread * repeats;
			let better = match best {
				None => true,
				// the id breaks the tie, never the pool's order
				Some((points, id, _)) => {
					adjusted > points || (adjusted == points && candidate.id.as_str() < id)
				},
			};
			if better {
				best = Some((adjusted, candidate.id.as_str(), at));
			}
		}
		let Some((_, _, at)) = best else { break };
		used[at] = true;
		*same_artist.entry(scored[at].0.artist.as_str()).or_default() += 1;
		taken.push(at);
	}
	taken
		.into_iter()
		.map(|at| {
			let (candidate, score, why) = &scored[at];
			Ranked {
				id: candidate.id.clone(),
				score: *score,
				why: why.clone(),
			}
		})
		.collect()
}

/// One candidate's score and the sentence the term that won earned it.
fn score_of(
	now: u64,
	index: &Index<'_>,
	artist_plays: &[&Play],
	artist_albums: i64,
	candidate: &Candidate,
	seed: &Seed,
) -> (i64, String) {
	let mine = index.plays(&candidate.tracks);
	let age = |at: u64| now.saturating_sub(at);

	let done = mine.iter().filter(|p| p.ended == Ended::Done).count() as i64;
	let stops = mine.iter().filter(|p| p.ended == Ended::Stop).count() as i64;
	let skips: Vec<&Play> = mine
		.iter()
		.copied()
		.filter(|p| p.ended == Ended::Skip)
		.collect();
	let artist_done = artist_plays
		.iter()
		.filter(|p| p.ended == Ended::Done)
		.count() as i64;

	// Every term is a number and the sentence that names it. The score is
	// their sum; the sentence the screen prints is the largest one of the
	// score's own sign (`why_of`).
	let mut terms: Vec<(i64, String)> = Vec::new();

	if done > 0 {
		// **Recency**: a play is worth what it says, halved, quartered, and
		// floored by its age — an album you finish every week is not the same
		// album you finished once, three winters ago.
		let points: i64 = mine
			.iter()
			.filter(|p| p.ended == Ended::Done)
			.map(|p| aged(W.done, age(p.at)))
			.sum::<i64>()
			.min(W.cap);
		if points > 0 {
			terms.push((points, "you finish this one".into()));
		}
	}
	if stops > 0 {
		let points: i64 = mine
			.iter()
			.filter(|p| p.ended == Ended::Stop)
			.map(|p| aged(W.stop, age(p.at)))
			.sum::<i64>()
			.min(W.stop_cap);
		if points > 0 {
			terms.push((points, "you stop it partway".into()));
		}
	}
	if let Some(last) = skips.iter().max_by_key(|p| p.at) {
		let points = skips
			.iter()
			.map(|p| aged(skip_points(p.heard_ms), age(p.at)))
			.sum::<i64>()
			.max(-W.cap);
		let sentence = if last.heard_ms < 20_000 {
			format!("you skip it after {}", held(last.heard_ms))
		} else {
			format!("you skip it at {}", held(last.heard_ms))
		};
		terms.push((points, sentence));
	}

	// Album/artist affinity: what the artist's albums have earned together.
	let affinity = (artist_done * W.affinity).min(W.affinity_cap);
	if affinity > 0 {
		let times = if artist_done == 1 {
			"once".to_string()
		} else {
			format!("{artist_done} times")
		};
		terms.push((affinity, format!("you've played them {times}")));
	}

	// **The run** (§3's session momentum): an artist on the deck in the last
	// ninety minutes is a session in progress, and the honest next offer is
	// another of their records — never the one already in the run, which the
	// repetition term below is about.
	let run = |p: &&Play| age(p.at) < RUN;
	let artist_in_run = artist_plays.iter().any(run);
	let album_in_run = mine.iter().any(run);
	if artist_in_run && !album_in_run {
		terms.push((W.momentum, "you were just playing them".into()));
	}

	// Time of day: plays at the hour being asked about, a small habit signal.
	let habit = mine.iter().filter(|p| near_hour(p.at, now)).count() as i64;
	let habit = (habit * W.habit).min(W.habit_cap);
	if habit > 0 {
		terms.push((habit, "you play it around this hour".into()));
	}

	// **Repetition suppression**: the album itself, lately. Two rungs, because
	// "the record that just ended" and "the record from this morning" are two
	// different reasons to leave something alone.
	if let Some(last) = mine.iter().map(|p| p.at).max() {
		if age(last) < FRESH {
			terms.push((W.fresh, "you just heard this".into()));
		} else if mine.iter().filter(|p| p.at / DAY == now / DAY).count() > 0 {
			let today = mine.iter().filter(|p| p.at / DAY == now / DAY).count();
			let said = match today {
				1 => "you heard it today".to_string(),
				2 => "you've played it twice today".to_string(),
				n => format!("you've played it {n} times today"),
			};
			terms.push((W.repeat_today, said));
		}
	}

	// An artist left alone for a week is worth a nudge back.
	let artist_last = artist_plays.iter().map(|p| p.at).max();
	if artist_last.is_some_and(|at| age(at) >= WEEK) {
		terms.push((W.returning, "nothing from them in a week".into()));
	}

	// A track on a list a hand made: the one signal that is not arithmetic
	// over plays. The first name is the newest list (the fold's order).
	if let Some(list) = candidate.playlists.first() {
		terms.push((W.listed, format!("it's on your {list} list")));
	}

	// **The collection's shape**, for a record nothing is known about: with no
	// play of its own, the most honest thing the ranker knows is the library the
	// asker handed it — the artist it keeps eight albums of is a better guess
	// than one it keeps a single record of. Two albums earn nothing (*two* is not
	// a centre of gravity), and an album with a history of its own is ranked on
	// that instead: the shelf's depth is what you fall back on, never a thumb on
	// the scale against what a member already chose.
	let deep = if mine.is_empty() {
		(artist_albums - 2).max(0)
	} else {
		0
	};
	if deep > 0 {
		terms.push((
			(deep * W.core).min(W.core_cap),
			format!("your library keeps {artist_albums} of their albums"),
		));
	}

	// What the device itself knows: the album on the bar is not a suggestion,
	// and the one that just left gives way.
	if seed
		.playing
		.as_deref()
		.is_some_and(|id| candidate.tracks.iter().any(|t| t == id))
	{
		terms.push((W.playing, "it's on now".into()));
	} else if seed
		.ended
		.as_deref()
		.is_some_and(|id| candidate.tracks.iter().any(|t| t == id))
	{
		terms.push((W.ended, "it just played".into()));
	}

	let score = terms.iter().map(|(points, _)| points).sum();
	// Nothing says anything about an album nobody has played: the honest line
	// is the one that admits it, printed only when no term has points at all.
	let why = why_of(score, &terms).unwrap_or_else(|| "you haven't played it yet".into());
	(score, why)
}

/// **The sentence that won** — the largest term *of the score's own sign*, so
/// an album offered above the rest says what earned it and an album held down
/// says what is holding it. Ties keep their insertion order, which is fixed, so
/// the sentence is as deterministic as the score.
fn why_of(score: i64, terms: &[(i64, String)]) -> Option<String> {
	let sign = score >= 0;
	let mut best: Option<&(i64, String)> = None;
	for term in terms
		.iter()
		.filter(|(points, _)| *points != 0 && (*points > 0) == sign)
	{
		if best.is_none_or(|(points, _)| term.0.abs() > points.abs()) {
			best = Some(term);
		}
	}
	// A score of zero has no sign to match: say the loudest thing either way.
	let best = best.or_else(|| {
		let mut best: Option<&(i64, String)> = None;
		for term in terms.iter().filter(|(points, _)| *points != 0) {
			if best.is_none_or(|(points, _)| term.0.abs() > points.abs()) {
				best = Some(term);
			}
		}
		best
	});
	best.map(|(_, sentence)| sentence.clone())
}

/// **One member's history, indexed by the track it is about** — built once
/// per rank (`crate::rank::rank`), so a candidate's plays are a lookup rather
/// than a scan. Each track's plays keep the history's own order; the terms
/// that read this list are counts, filters and a maximum, none of which
/// depends on how two tracks interleave.
struct Index<'a> {
	by_track: HashMap<&'a str, Vec<&'a Play>>,
}

impl<'a> Index<'a> {
	fn of(history: &'a History) -> Self {
		let mut by_track: HashMap<&'a str, Vec<&'a Play>> = HashMap::new();
		for play in &history.plays {
			by_track.entry(play.id.as_str()).or_default().push(play);
		}
		Self { by_track }
	}

	/// The plays of these tracks — the same set `plays_of` used to scan out:
	/// a play whose track a candidate names twice is still one play.
	fn plays(&self, tracks: &[String]) -> Vec<&'a Play> {
		let mut out = Vec::new();
		let mut seen: HashSet<&str> = HashSet::new();
		for track in tracks {
			if !seen.insert(track.as_str()) {
				continue;
			}
			if let Some(plays) = self.by_track.get(track.as_str()) {
				out.extend(plays.iter().copied());
			}
		}
		out
	}
}

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;
const WEEK: u64 = 7 * DAY;
const MONTH: u64 = 30 * DAY;
/// **The run**: how long a session's own momentum lasts. Ninety minutes is
/// about two albums long, which is the span a person really listens in.
const RUN: u64 = 90 * 60;
/// …and the span in which an album is "just heard" rather than "heard today".
const FRESH: u64 = 6 * HOUR;

/// The hour of the UTC day a second falls in.
fn hour_of(at: u64) -> u64 { (at / HOUR) % 24 }

/// Is `at` within an hour of `now`, the long way round the day included?
fn near_hour(at: u64, now: u64) -> bool {
	let (a, b) = (hour_of(at), hour_of(now));
	let apart = a.abs_diff(b);
	apart <= 1 || apart >= 23
}

/// `20 s`, `2:10` — how long a hand stayed, in the words the screen prints.
fn held(heard_ms: u64) -> String {
	let seconds = heard_ms / 1000;
	if seconds < 60 {
		format!("{seconds} s")
	} else {
		format!("{}:{:02}", seconds / 60, seconds % 60)
	}
}

#[cfg(test)]
mod tests {
	use common::spine::Fact;

	use super::*;
	use crate::play::{Log, Stamped};

	/// A fixed clock: 2023-11-14 22:30 UTC — an hour with room either side, so
	/// "a minute later" stays inside the same bucket.
	const NOW: u64 = 1_700_001_000;

	fn album(key: &str, artist: &str, title: &str, tracks: &[&str]) -> Candidate {
		Candidate {
			id: key.into(),
			title: title.into(),
			artist: artist.into(),
			album: title.into(),
			duration: 0,
			tracks: tracks.iter().map(|t| (*t).to_string()).collect(),
			playlists: Vec::new(),
		}
	}

	fn play(id: &str, at: u64, heard_ms: u64, ended: Ended) -> Play {
		Play {
			id: id.into(),
			at,
			heard_ms,
			ended,
		}
	}

	/// The pool the §3 test and its neighbours use: two albums by one artist,
	/// the same size, differing only in what was heard.
	fn pool() -> Vec<Candidate> {
		vec![
			album("a", "Mira Vane", "Night Ferry", &["a1", "a2", "a3"]),
			album("b", "Mira Vane", "Paper Sun", &["b1", "b2", "b3"]),
		]
	}

	fn history(plays: Vec<Play>) -> History { History { plays } }

	/// **A list a hand made is a reason**: the album whose tracks are on one
	/// is offered ahead of the other when the arithmetic is otherwise equal,
	/// and the sentence names the list — the one signal in §3 that is not a
	/// computation over plays.
	#[test]
	fn a_playlist_membership_is_a_reason() {
		let mut listed = pool();
		listed[0].playlists = vec!["Sunday".into()];
		let ranked = rank(NOW, &History::default(), &listed, Seed::default(), 5);
		assert_eq!(ranked[0].id, "a", "the listed album comes first");
		assert_eq!(ranked[0].why, "it's on your Sunday list");
		assert_eq!(
			ranked[1].why, "you haven't played it yet",
			"an unlisted album keeps the honest line"
		);
		assert!(
			ranked[0].score > ranked[1].score,
			"membership moves the score, not only the sentence"
		);

		// The list is the pool's, so a pool without it answers as before.
		let plain = rank(NOW, &History::default(), &pool(), Seed::default(), 5);
		assert_eq!(plain[0].why, "you haven't played it yet");
	}

	/// **The track index answers exactly what the scan did.** The history is
	/// read once, by the track each play is about; this pins the arithmetic it
	/// gives — a done play, a skip on the same album, a play no candidate names
	/// — and that the order the plays arrived in is not an input. One album
	/// names a track twice (kurji would have to answer one record under two
	/// rows for that): the scan counted its play once, and so must the index.
	#[test]
	fn the_track_index_answers_exactly_what_the_scan_did() {
		let pool = vec![
			album("a", "Mira Vane", "Night Ferry", &["a1", "a1", "a2"]),
			album("b", "Mira Vane", "Paper Sun", &["b1"]),
		];
		let heard = history(vec![
			play("a1", NOW - 200, 210_000, Ended::Done),
			play("a2", NOW - 100, 3_000, Ended::Skip),
			play("z9", NOW - 100, 210_000, Ended::Done),
		]);
		let ranked = rank(NOW, &heard, &pool, Seed::default(), 5);
		let said: Vec<(&str, i64, &str)> = ranked
			.iter()
			.map(|r| (r.id.as_str(), r.score, r.why.as_str()))
			.collect();
		assert_eq!(
			said,
			vec![
				// the album the artist's other record is playing: the run, and
				// a small affinity — never a play of its own
				("b", 41, "you were just playing them"),
				// one play heard out (+40), one skip at 3 s (-70), affinity
				// (+6), the ask's own hour (+8) and the repetition brake (-45)
				("a", -61, "you skip it after 3 s"),
			],
			"the exact scores the whole-history scan gave"
		);

		let mut shuffled = heard.clone();
		shuffled.plays.reverse();
		assert_eq!(
			ranked,
			rank(NOW, &shuffled, &pool, Seed::default(), 5),
			"the plays' arrival order is not an input"
		);
	}

	/// **The test §3 names.** Two albums identical but for one track skipped at
	/// 20 s; the album heard whole ranks first — and the pool reversed answers
	/// the same, because a fold that depends on arrival order is the bug this
	/// design exists to refuse.
	#[test]
	fn a_skipped_album_falls_below_one_heard_whole_at_the_same_hour() {
		let heard = history(vec![
			play("a1", NOW - 600, 210_000, Ended::Done),
			play("a2", NOW - 400, 180_000, Ended::Done),
			play("a3", NOW - 200, 200_000, Ended::Done),
			play("b1", NOW - 300, 220_000, Ended::Done),
			play("b2", NOW - 100, 190_000, Ended::Done),
			play("b3", NOW - 50, 20_000, Ended::Skip),
		]);

		let forward = rank(NOW, &heard, &pool(), Seed::default(), 5);
		assert_eq!(forward[0].id, "a", "the album heard whole ranks first");
		assert_eq!(forward[0].why, "you finish this one");

		let mut reversed = pool();
		reversed.reverse();
		assert_eq!(
			forward,
			rank(NOW, &heard, &reversed, Seed::default(), 5),
			"the pool's order is not an input"
		);
	}

	/// **The skip is only worth ranking because it carries its position.** An
	/// album abandoned before 20 s ranks below one played to its end, and the
	/// reason says where the hand landed — `heard_ms` alone answers "at 2:10".
	#[test]
	fn a_skip_before_twenty_seconds_falls_below_a_play_heard_to_the_end() {
		let heard = history(vec![
			play("a1", NOW - 200, 5_000, Ended::Skip),
			play("b1", NOW - 200, 210_000, Ended::Done),
		]);
		let ranked = rank(NOW, &heard, &pool(), Seed::default(), 5);
		assert_eq!(ranked[0].id, "b");
		assert!(
			ranked.iter().any(|r| r.why == "you skip it after 5 s"),
			"the skip's place on the bar is the sentence: {ranked:?}"
		);

		// The same album skipped later is a milder miss, and the sentence says
		// the position it was left at — read off a skip old enough that the
		// repetition brake is not the louder of the two.
		let late = history(vec![
			play("a1", NOW - 3 * DAY, 130_000, Ended::Skip),
			play("b1", NOW - 3 * DAY, 210_000, Ended::Done),
		]);
		let two = vec![
			album("a", "Mira Vane", "Night Ferry", &["a1"]),
			album("b", "Otto Rell", "Paper Sun", &["b1"]),
		];
		let ranked = rank(NOW, &late, &two, Seed::default(), 5);
		assert!(
			ranked.iter().any(|r| r.why == "you skip it at 2:10"),
			"{ranked:?}"
		);
	}

	/// **Recency**: the same skip, a month apart, is a different fact. An album
	/// abandoned last night is a miss the rail should remember; one abandoned a
	/// month ago has had its say and gives the album back.
	#[test]
	fn a_skip_last_night_outweighs_the_same_skip_a_month_old() {
		let pool = vec![
			album("a", "Mira Vane", "Night Ferry", &["a1"]),
			album("b", "Otto Rell", "Paper Sun", &["b1"]),
		];
		// Both albums were skipped at 5 s; one last night, one a month ago. The
		// recent one is the one that stays down.
		let heard = history(vec![
			play("a1", NOW - DAY, 5_000, Ended::Skip),
			play("b1", NOW - 40 * DAY, 5_000, Ended::Skip),
		]);
		let ranked = rank(NOW, &heard, &pool, Seed::default(), 5);
		assert_eq!(ranked[0].id, "b", "the month-old skip has faded");
		assert!(ranked[0].score > ranked[1].score);

		// A play heard out decays the same way: the same two listens, a month
		// older, are worth a fifth of what they were.
		let heard = history(vec![
			play("a1", NOW - 40 * DAY, 210_000, Ended::Done),
			play("a2", NOW - 40 * DAY, 210_000, Ended::Done),
			play("b1", NOW - 2 * DAY, 210_000, Ended::Done),
			play("b2", NOW - 2 * DAY, 210_000, Ended::Done),
		]);
		let mut pool = pool.clone();
		pool[0].tracks = vec!["a1".into(), "a2".into()];
		pool[1].tracks = vec!["b1".into(), "b2".into()];
		let ranked = rank(NOW, &heard, &pool, Seed::default(), 5);
		assert_eq!(
			ranked[0].id, "b",
			"the same two listens, two days old, beat a month old: {ranked:?}"
		);
	}

	/// **Repetition suppression**: the album that just ended steps aside, and
	/// the two rungs are counted in the numbers rather than only in the words —
	/// six hours off, and it is the day's brake instead.
	#[test]
	fn an_album_just_heard_steps_aside() {
		let pool = vec![
			album("a", "Mira Vane", "Night Ferry", &["a1"]),
			album("b", "Otto Rell", "Paper Sun", &["b1"]),
		];
		// Both finished this morning; one an hour ago, one seven hours back.
		let heard = history(vec![
			play("a1", NOW - 3_600, 210_000, Ended::Done),
			play("b1", NOW - 7 * HOUR, 210_000, Ended::Done),
		]);
		let ranked = rank(NOW, &heard, &pool, Seed::default(), 5);
		assert_eq!(ranked[0].id, "b", "the one heard longer ago is the offer");
		assert_eq!(
			ranked[0].score, 26,
			"the play, plus the artist's affinity, less the day's brake"
		);
		assert_eq!(
			ranked[1].score, 5,
			"…and the album an hour ago is that play less the fresh brake"
		);

		// With nothing else said about it, the brake is the sentence too — an
		// album started and stopped an hour ago is not an offer, it is the one
		// that just went by.
		let alone = rank(
			NOW,
			&history(vec![play("a1", NOW - 3_600, 8_000, Ended::Stop)]),
			&pool[..1],
			Seed::default(),
			5,
		);
		assert_eq!(alone[0].why, "you just heard this");

		// Six hours past the fresh rung and it is the day's brake, less than half
		// as hard: the play, less twenty.
		let morning = rank(
			NOW,
			&history(vec![play("a1", NOW - 8 * HOUR, 210_000, Ended::Done)]),
			&pool[..1],
			Seed::default(),
			5,
		);
		assert_eq!(morning[0].score, 26, "40 for the play, 20 for the day");
	}

	/// **The run** (§3's session momentum): three tracks into an artist, the
	/// rail offers *more of them* — another album, never the one in the run.
	#[test]
	fn a_session_in_progress_bends_what_comes_next() {
		let pool = vec![
			album("a", "Mira Vane", "Night Ferry", &["a1"]),
			album("b", "Mira Vane", "Paper Sun", &["b1"]),
			album("c", "Otto Rell", "Harbour", &["c1"]),
		];
		let heard = history(vec![
			play("a1", NOW - 600, 210_000, Ended::Done),
			play("c1", NOW - 40 * DAY, 210_000, Ended::Done),
		]);
		let ranked = rank(NOW, &heard, &pool, Seed::default(), 5);
		assert_eq!(
			ranked[0].id, "b",
			"the record in the run gives way to another of theirs: {ranked:?}"
		);
		assert_eq!(
			ranked[0].why, "you were just playing them",
			"and the reason names the run: {ranked:?}"
		);
		assert_eq!(
			ranked.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
			["b", "c", "a"],
			"the album that was on is last, not offered back: {ranked:?}"
		);

		// The run is the session's, not the library's: the same plays a day old
		// leave only the ordinary arithmetic.
		let stale = history(vec![
			play("a1", NOW - DAY - 600, 210_000, Ended::Done),
			play("c1", NOW - 40 * DAY, 210_000, Ended::Done),
		]);
		let ranked = rank(NOW, &stale, &pool, Seed::default(), 5);
		assert!(
			!ranked.iter().any(|r| r.why == "you were just playing them"),
			"no run, no sentence: {ranked:?}"
		);
	}

	/// **The set's rule**: a rail never offers one artist twice in a row while
	/// the library has somebody else to offer — and the pick's own `score` is
	/// its own arithmetic, never the discount the order took.
	#[test]
	fn a_rail_never_offers_one_artist_twice_in_a_row() {
		let pool = vec![
			album("a", "Mira Vane", "Night Ferry", &["a1"]),
			album("b", "Mira Vane", "Paper Sun", &["b1"]),
			album("c", "Otto Rell", "Harbour", &["c1"]),
		];
		// Every album at rest: all scores are 0, so the pool's order would be
		// the ids' — a, b, c. The set puts a stranger between the two.
		let ranked = rank(NOW, &History::default(), &pool, Seed::default(), 5);
		assert_eq!(
			ranked.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
			["a", "c", "b"],
			"one artist, a stranger, then the second album"
		);
		assert_eq!(
			ranked[2].score, 0,
			"the discount is the order's, not the pick's: {ranked:?}"
		);

		// A library with nothing but one artist's records is still answered —
		// there is no stranger to prefer, so the rail is that artist's albums.
		let alone = vec![pool[0].clone(), pool[1].clone()];
		let ranked = rank(NOW, &History::default(), &alone, Seed::default(), 5);
		assert_eq!(ranked.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), [
			"a", "b"
		]);
	}

	/// **A cold start reads the shape of the collection**: with nothing played,
	/// the artist the library keeps most of is the one the rail opens on, and
	/// the sentence says so instead of pretending to know the member.
	#[test]
	fn a_cold_start_reads_the_shape_of_the_library() {
		let pool = vec![
			album("a1", "Mira Vane", "Night Ferry", &["x1"]),
			album("a2", "Mira Vane", "Paper Sun", &["x2"]),
			album("a3", "Mira Vane", "Harbour", &["x3"]),
			album("a4", "Mira Vane", "Low Tide", &["x4"]),
			album("b1", "Otto Rell", "The Long Way", &["y1"]),
		];
		let ranked = rank(NOW, &History::default(), &pool, Seed::default(), 5);
		assert_eq!(ranked[0].id, "a1", "the deep artist opens the rail");
		assert_eq!(
			ranked[0].why, "your library keeps 4 of their albums",
			"and the reason is the collection's own shape: {ranked:?}"
		);
		assert_eq!(
			ranked[1].id, "b1",
			"the stranger is offered before the deep artist's second record: {ranked:?}"
		);

		// Two albums are not a centre of gravity: the shape term stays out of
		// it, and the honest cold line stands.
		let shallow = vec![pool[0].clone(), pool[1].clone()];
		let ranked = rank(NOW, &History::default(), &shallow, Seed::default(), 5);
		assert_eq!(ranked[0].why, "you haven't played it yet");

		// …and the pool's order is still not an input.
		let mut reversed = pool.clone();
		reversed.reverse();
		assert_eq!(
			rank(NOW, &History::default(), &pool, Seed::default(), 5),
			rank(NOW, &History::default(), &reversed, Seed::default(), 5)
		);
	}

	/// **The shelf's depth is a fallback, never a thumb on the scale.** A record
	/// with a play of its own is ranked on that play; the collection's shape is
	/// what an *unheard* record has instead.
	#[test]
	fn the_shelfs_shape_is_for_a_record_nothing_is_known_about() {
		let pool = vec![
			album("a1", "Mira Vane", "Night Ferry", &["x1"]),
			album("a2", "Mira Vane", "Paper Sun", &["x2"]),
			album("a3", "Mira Vane", "Harbour", &["x3"]),
			album("a4", "Mira Vane", "Low Tide", &["x4"]),
			album("b1", "Otto Rell", "The Long Way", &["y1"]),
		];
		// One album heard out, a day and a half ago: the run is over, so the
		// only things in play are the play and the shelf.
		let heard = history(vec![play("x1", NOW - 30 * HOUR, 210_000, Ended::Done)]);
		let ranked = rank(NOW, &heard, &pool, Seed::default(), 5);
		let said = |id: &str| ranked.iter().find(|r| r.id == id).unwrap();
		assert_eq!(said("a1").why, "you finish this one");
		assert_eq!(
			said("a2").why,
			"your library keeps 4 of their albums",
			"an unheard record leans on the shelf: {ranked:?}"
		);
		assert!(
			said("a1").score > said("a2").score,
			"but the one with a history of its own still leads"
		);
	}

	/// An empty history answers something sane: every album in the library, in
	/// a deterministic order, with the one honest sentence — not a panic and
	/// not an empty list.
	#[test]
	fn an_empty_history_answers_a_sane_first_pick() {
		let ranked = rank(NOW, &History::default(), &pool(), Seed::default(), 5);
		assert_eq!(
			ranked.len(),
			2,
			"the library has albums; the answer has them"
		);
		assert_eq!(ranked[0].id, "a", "a tie breaks on the id, never the pool");
		assert_eq!(ranked[0].why, "you haven't played it yet");
		assert_eq!(ranked[0].score, 0);
		assert!(
			rank(NOW, &History::default(), &[], Seed::default(), 5).is_empty(),
			"an empty library is an empty answer"
		);
	}

	/// **Determinism**, and the claim the reload rests on: the same history
	/// answered at the same hour folds to the same pick a minute later, because
	/// the clock is read in buckets and the tie-break is the id.
	#[test]
	fn the_same_inputs_answer_the_same_pick() {
		let heard = history(vec![
			play("a1", NOW - 200, 210_000, Ended::Done),
			play("b1", NOW - 200, 4_000, Ended::Skip),
		]);
		let once = rank(NOW, &heard, &pool(), Seed::default(), 5);
		assert_eq!(once, rank(NOW, &heard, &pool(), Seed::default(), 5));
		assert_eq!(once, rank(NOW + 60, &heard, &pool(), Seed::default(), 5));
		// …and the limit is a cut of that order, never a second order.
		let three = rank(NOW, &heard, &pool(), Seed::default(), 1);
		assert_eq!(three, once[..1].to_vec());
	}

	/// One member's plays never move another's pick: the fold keys every read
	/// by the author, and the ranker only ever sees the history it is handed.
	#[test]
	fn one_members_history_never_moves_anothers_pick() {
		let fact = |author: &str, counter: u64, id: &str, ended: Ended| {
			Fact::new(
				author,
				Stamped::new(counter, crate::play::Op::Played {
					id: id.into(),
					at: NOW - 200,
					heard_ms: if ended == Ended::Done { 210_000 } else { 4_000 },
					ended,
				}),
			)
		};
		// Anna finishes The Fame and skips Born This Way; Bob does the reverse.
		let facts = vec![
			fact("anna", 1, "a1", Ended::Done),
			fact("anna", 2, "b1", Ended::Skip),
			fact("bob", 1, "a1", Ended::Skip),
			fact("bob", 2, "b1", Ended::Done),
		];
		let log = Log::fold(&facts);

		let anna = rank(NOW, &log.of("anna"), &pool(), Seed::default(), 5);
		let bob = rank(NOW, &log.of("bob"), &pool(), Seed::default(), 5);
		assert_eq!(anna[0].id, "a", "anna's own listening");
		assert_eq!(bob[0].id, "b", "bob's own listening");

		// Bob's plays on the same box change nothing about Anna's answer.
		let anna_alone = Log::fold(&facts[..2]);
		assert_eq!(
			anna,
			rank(NOW, &anna_alone.of("anna"), &pool(), Seed::default(), 5)
		);
	}

	/// What is on the bar is not a suggestion, and the album that just left
	/// gives way — the seed is the one thing the history cannot say.
	#[test]
	fn the_playing_album_is_not_the_pick() {
		let heard = history(vec![
			play("a1", NOW - 900, 200_000, Ended::Done),
			play("b1", NOW - 900, 200_000, Ended::Done),
		]);
		let seed = Seed {
			playing: Some("a2".into()),
			..Seed::default()
		};
		let ranked = rank(NOW, &heard, &pool(), seed, 5);
		assert_eq!(ranked[0].id, "b");
		assert!(
			ranked.iter().any(|r| r.id == "a" && r.why == "it's on now"),
			"the playing album says why it is last: {ranked:?}"
		);

		// The one that just left is the seed's other half, and it gives way
		// without disappearing from the rail.
		let seed = Seed {
			ended: Some("b1".into()),
			..Seed::default()
		};
		let ranked = rank(NOW, &heard, &pool(), seed, 5);
		assert_eq!(ranked[0].id, "a");
		assert!(
			ranked
				.iter()
				.any(|r| r.id == "b" && r.why == "it just played"),
			"{ranked:?}"
		);
	}

	/// The album you played today gives way to the one you did not, and the
	/// same two plays a week older answer the other way — recency is the only
	/// thing between them.
	#[test]
	fn an_album_heard_today_gives_way_to_one_that_was_not() {
		// Two artists, so affinity and "a week away" cannot carry the answer.
		let pool = vec![
			album("a", "Anna", "One", &["a1"]),
			album("b", "Bob", "Two", &["b1"]),
		];
		let today = history(vec![
			play("a1", NOW - 3_600, 210_000, Ended::Done),
			play("b1", NOW - 3 * DAY, 210_000, Ended::Done),
		]);
		let ranked = rank(NOW, &today, &pool, Seed::default(), 5);
		assert_eq!(ranked[0].id, "b", "the album heard today gives way");

		let older = history(vec![
			play("a1", NOW - 8 * DAY, 210_000, Ended::Done),
			play("b1", NOW - 3 * DAY, 210_000, Ended::Done),
		]);
		assert_eq!(
			rank(NOW, &older, &pool, Seed::default(), 5)[0].id,
			"a",
			"the same listen, a week older, is the pick"
		);
	}
}
