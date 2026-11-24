//! **What's next — the first cut** (`docs/rilti.md` §3, slice 3).
//!
//! One pure function and one table of weights: a deterministic, explainable
//! arithmetic over the plays a member already made. No model, no randomness,
//! no dependency — the same history and the same hour answer the same pick,
//! which is why the Play screen's first pick survives a reload without being
//! stored anywhere: the screen asks again and the fold says the same thing.
//!
//! **The signals §3 names**, and where each one is read from:
//!
//! | term | read from | the sentence |
//! |---|---|---|
//! | a play, and how far it got | `ended: done` | *you finish this one* |
//! | a skip, and where on the bar | `ended: skip` + `heard_ms` | *you skip it after 12 s* / *at 2:10* |
//! | album/artist affinity | the same plays, summed across the artist's albums | *you've played her 12 times* |
//! | recency, repeat-within-a-day | each play's `at` against the ask's day | *you played it twice today* |
//! | an artist you've left alone | the artist's latest `at` | *nothing from her in a week* |
//! | time of day | each play's `at` against the ask's hour of day | *you play it around this hour* |
//! | playlist membership | the `playlist` facts, folded and handed in | *she's on your Sunday list* |
//! | what is playing, what just ended | the asker's [`Seed`] | *it's on now* / *it just played* |
//!
//! Playlist membership arrived with slice 4 (`docs/rilti.md` §1): a
//! [`Candidate`] carries the names of the family's lists its tracks are on,
//! folded from the `playlist` facts by the door, and one term says so. The
//! signature never moved — the lists are the pool's, not a new argument.
//!
//! **The clock is read in buckets**, never in seconds: a UTC day and a UTC
//! hour of day, both handed in by the device that asks. So "the same inputs"
//! means the same history *and the same hour*, and a reload a minute later
//! folds the same pick — the claim this slice's proof rests on. A member's
//! local hour would be a second field in the ask, and §3's signature carries
//! only `now`; the hour bucket is the one both the box and the phone compute
//! from the same number.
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
/// are added to the album's score, and the largest term is the sentence
/// [`Ranked::why`] prints, so every answer carries its arithmetic.
///
/// The numbers are the argument, not a fit: a skip before 20 s outweighs one
/// play that ran out, an album heard today gives way to one that was not, and
/// what is on the bar right now is not a suggestion. Slice 6's `smuni` would
/// add a signal beside these, never replace them.
struct Weights {
	/// A play that ran out.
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
	/// An album already heard on the day being asked about.
	repeat_today: i64,
	/// An artist whose latest play is a week old or more.
	returning: i64,
	/// A track on one of the family's playlists — the one term a list a hand
	/// made can add.
	listed: i64,
	/// The track on the bar right now.
	playing: i64,
	/// The track that just ended.
	ended: i64,
}

const W: Weights = Weights {
	done: 40,
	stop: 8,
	stop_cap: 40,
	skip_soon: -70,
	skip: -45,
	skip_far: -20,
	cap: 120,
	affinity: 6,
	affinity_cap: 30,
	habit: 4,
	habit_cap: 12,
	repeat_today: -20,
	returning: 20,
	listed: 25,
	playing: -1000,
	ended: -300,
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
/// prints — the largest term's own sentence.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Ranked {
	pub id: String,
	pub score: i64,
	pub why: String,
}

/// **The first cut.** Ranked candidates, best first, at most `limit` of them.
///
/// Deterministic to the last digit: the score is integer arithmetic over the
/// history and the clock's buckets, and a tie is broken by the candidate's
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
	for candidate in pool {
		by_artist
			.entry(candidate.artist.as_str())
			.or_default()
			.extend(index.plays(&candidate.tracks));
	}
	let mut scored: Vec<Ranked> = pool
		.iter()
		.map(|candidate| {
			let artist_plays = by_artist
				.get(candidate.artist.as_str())
				.map(Vec::as_slice)
				.unwrap_or(&[]);
			let (score, why) = score_of(now, &index, artist_plays, candidate, &seed);
			Ranked {
				id: candidate.id.clone(),
				score,
				why,
			}
		})
		.collect();
	scored.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
	scored.truncate(limit);
	scored
}

/// One candidate's score and the sentence its largest term earned.
fn score_of(
	now: u64,
	index: &Index<'_>,
	artist_plays: &[&Play],
	candidate: &Candidate,
	seed: &Seed,
) -> (i64, String) {
	let mine = index.plays(&candidate.tracks);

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
	// their sum; the sentence the screen prints is the largest one.
	let mut terms: Vec<(i64, String)> = Vec::new();

	if done > 0 {
		terms.push(((done * W.done).min(W.cap), "you finish this one".into()));
	}
	if stops > 0 {
		terms.push((
			(stops * W.stop).min(W.stop_cap),
			"you stop it partway".into(),
		));
	}
	if let Some(last) = skips.iter().max_by_key(|p| p.at) {
		let points = skips
			.iter()
			.map(|p| skip_points(p.heard_ms))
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
		terms.push((affinity, format!("you've played her {artist_done} times")));
	}

	// Time of day: plays at the hour being asked about, a small habit signal.
	let habit = mine.iter().filter(|p| near_hour(p.at, now)).count() as i64;
	let habit = (habit * W.habit).min(W.habit_cap);
	if habit > 0 {
		terms.push((habit, "you play it around this hour".into()));
	}

	// Recency, repeat-within-a-day: an album heard today gives way to one that
	// was not.
	let today = mine.iter().filter(|p| p.at / DAY == now / DAY).count();
	if today > 0 {
		let said = if today > 1 {
			"you played it twice today"
		} else {
			"you heard it today"
		};
		terms.push((W.repeat_today, said.into()));
	}

	// An artist left alone for a week is worth a nudge back.
	let artist_last = artist_plays.iter().map(|p| p.at).max();
	if artist_last.is_some_and(|at| now.saturating_sub(at) >= WEEK) {
		terms.push((W.returning, "nothing from her in a week".into()));
	}

	// A track on a list a hand made: the one signal that is not arithmetic
	// over plays. The first name is the newest list (the fold's order).
	if let Some(list) = candidate.playlists.first() {
		terms.push((W.listed, format!("she's on your {list} list")));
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

	if mine.is_empty() {
		terms.push((0, "you haven't played it yet".into()));
	}

	// Largest term first; ties keep their insertion order, which is fixed, so
	// the sentence is as deterministic as the score.
	terms.sort_by_key(|(points, _)| std::cmp::Reverse(points.abs()));
	let score = terms.iter().map(|(points, _)| points).sum();
	let why = terms
		.first()
		.map(|(_, sentence)| sentence.clone())
		.unwrap_or_else(|| "you haven't played it yet".into());
	(score, why)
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

const DAY: u64 = 24 * 60 * 60;
const WEEK: u64 = 7 * DAY;

/// The hour of the UTC day a second falls in.
fn hour_of(at: u64) -> u64 { (at / 3_600) % 24 }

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
			album("a", "Lady Gaga", "The Fame", &["a1", "a2", "a3"]),
			album("b", "Lady Gaga", "Born This Way", &["b1", "b2", "b3"]),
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
		assert_eq!(ranked[0].why, "she's on your Sunday list");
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
			album("a", "Lady Gaga", "The Fame", &["a1", "a1", "a2"]),
			album("b", "Lady Gaga", "Born This Way", &["b1"]),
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
				("b", 6, "you've played her 1 times"),
				("a", -36, "you skip it after 3 s"),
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
		// the position it was left at.
		let late = history(vec![
			play("a1", NOW - 200, 130_000, Ended::Skip),
			play("b1", NOW - 200, 210_000, Ended::Done),
		]);
		let ranked = rank(NOW, &late, &pool(), Seed::default(), 5);
		assert!(ranked.iter().any(|r| r.why == "you skip it at 2:10"));
	}

	/// An empty history answers something sane: every album in the library, in
	/// the shelf's own order, with the one honest sentence — not a panic and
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
