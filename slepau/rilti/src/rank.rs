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
//! | a play, and how far it got | `ended: done` | *you finished it last night* |
//! | a skip, and where on the bar | `ended: skip` + `heard_ms` | *you skipped it after 12 s, last night* / *at 2:10, …* |
//! | **recency** — every play above, aged | each play's `at` against the ask's `now` | (it scales the points, not the sentence) |
//! | **repetition** — the album itself, lately | its latest `at` | *you heard this last night* / *you've played it twice this morning* |
//! | album/artist affinity | the same plays, summed across the artist's albums | *you've played Mira Vane 12 times since March* |
//! | **the run** — the artist on the deck in the last 90 minutes | each play's `at`, and the candidate's own | *you were playing Mira Vane an hour ago* |
//! | an artist you've left alone | the artist's latest `at` | *nothing from Mira Vane in 3 weeks* |
//! | time of day | each play's `at` against the ask's hour of day, in the member's own hour | *you play it around this hour, tonight* |
//! | playlist membership | the `playlist` facts, folded and handed in | *it's on your Sunday list* |
//! | **the collection's shape** — how deep the library is on the artist, for a record with no play of its own | the pool itself | *your library keeps 8 of Mira Vane's albums* |
//! | what is playing, what just ended | the asker's [`Seed`] | *it's on the bar* / *it just ended* |
//!
//! Every sentence that is about a play also says **when** it happened, because
//! `at` and `now` are already in the arithmetic ([`when_of`] decides it once for
//! every term). The list's, the shape's and the seed's sentences are about no
//! play, so they carry no when.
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
//! **The clock is read in buckets**, never in seconds: a day, an hour of day
//! and a few spans (six hours, ninety minutes, a day, a week, a month), all
//! compared against the `now` the device hands in. So "the same inputs" means
//! the same history *and the same hour*, and a reload a minute later folds the
//! same pick — the claim this slice's proof rests on. **The day and the hour
//! are the person's, not UTC's**: the ask carries the device's own
//! `tz_offset` in minutes (`Date.getTimezoneOffset()`'s sign) and both ends of
//! every comparison are shifted into local time first. Without it, *around
//! this hour* and *this morning* were habits of the meridian the box happens
//! to keep, not of the member.
//!
//! **Every sentence that is about a play carries its when** (`docs/ui/rilti.md`
//! §7 C8, §10 Q3 — *the reasons carry when*): `at` and `now` were already in
//! the arithmetic above, so the sentence spends them — *you finished it last
//! night*, *you skipped it after 12 s, last night*, *you've played Mira Vane 12
//! times since March*, *you were playing Mira Vane an hour ago*, *you heard
//! this last night*. [`when_of`] is the one place the when is decided, so every
//! term says it the same way; `a_reason_carries_when` pins its buckets.
//!
//! **A skip is only worth ranking because it carries its position**: a skip at
//! 12 s says the album never got a chance, and one at 2:10 says something
//! else. The rungs are read *relative to the album* when its length is known —
//! the shelf's tracks each carry kurji's own duration and `suggest::candidate`
//! sums them — so 30 s into a single is a different hand from 30 s into a
//! double album. The bar's half of the sentence stays absolute (*after 12 s*,
//! *at 2:10*), because a person's bar is in seconds; the when follows it
//! (*you skipped it at 2:10, last night*).
//!
//! **A stop counts for nothing** (the owner, 2026-11-28): `ended: "stop"` is
//! *I chose it and left it* — neither a like nor a skip, and only the skip
//! carries where the hand left the bar, which is the signal a rung reads. The
//! fact is still recorded (`play.rs::Ended::Stop`); the rank simply stopped
//! reading it as praise (`a_stop_is_not_a_like`).

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::play::{Ended, History, Play};

/// **The whole recommender**: one table of weights, in points. A term's points
/// are added to the album's score, and the largest term of the score's own sign
/// is the sentence [`Ranked::why`] prints, so every answer carries its
/// arithmetic.
///
/// The numbers are the argument, not a fit: a skip inside the album's first
/// twentieth outweighs one play that ran out, an album heard within six hours
/// gives way to one that was not, and what is on the bar right now is not a
/// suggestion. `spread` is not a term — it is the set's rule, subtracted only
/// while choosing the order ([`spread`]), never from a pick's own score. Slice
/// 6's `smuni` would add a signal beside these, never replace them.
struct Weights {
	/// A play that ran out, before recency.
	done: i64,
	/// A skip inside the album's first twentieth — a hand that never settled.
	skip_soon: i64,
	/// A skip past that, inside the album's first quarter.
	skip: i64,
	/// A skip past the first quarter — a hand that nearly stayed.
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

/// A skip's points by **where in the album** the hand left the bar (`heard_ms`,
/// against the album's summed length) — the one place the position enters the
/// arithmetic.
///
/// Three rungs by fraction when the length is known: inside the first
/// twentieth the hand never settled, inside the first quarter it gave the
/// record a try, and past that it nearly stayed. When the album's length is
/// unknown (`duration == 0`) the absolute `heard_ms` says the same three
/// things — 20 s and 2 min — exactly as it did before there was a ruler.
fn skip_points(heard_ms: u64, duration: u64) -> i64 {
	let soon = if duration == 0 {
		heard_ms < 20_000
	} else {
		heard_ms.saturating_mul(20) < duration
	};
	let far = if duration == 0 {
		heard_ms >= 120_000
	} else {
		heard_ms.saturating_mul(4) >= duration
	};
	if soon {
		W.skip_soon
	} else if far {
		W.skip_far
	} else {
		W.skip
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
	/// The album's length in milliseconds when the asker knows it — the sum of
	/// its tracks' lengths (`suggest::candidate`), which `skip_points` divides by
	/// to read *how far into the album* the hand got. 0 is an honest unknown,
	/// and the skip rungs fall back to the absolute `heard_ms`.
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
/// **Only a positive score is an offer** (the owner, 2026-11-28). A pool the
/// member skipped from top to bottom has nothing to recommend it — the
/// least-hated album wearing *you skipped it after 12 s, last night* as its
/// reason is the least-hated, not the next — so the rail is as long as there
/// are positive candidates: possibly shorter than `limit`, possibly empty.
/// `suggest::
/// Answer::quiet` is the screen's word for the empty one; nothing out here
/// fabricates a zero into a pick.
///
/// `tz_offset` is the device's own, in minutes (`Date.getTimezoneOffset()`'s
/// sign): the clock's day and hour are the person's, never UTC's.
///
/// Deterministic to the last digit: the score is integer arithmetic over the
/// history and the clock's buckets, and every tie is broken by the candidate's
/// `id` — never by the order the pool arrived in, because a fold that depends
/// on arrival order is the bug this design exists to refuse.
pub fn rank(
	now: u64,
	tz_offset: i32,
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
			let (score, why) = score_of(
				now,
				tz_offset,
				&index,
				artist_plays,
				artist_albums,
				candidate,
				&seed,
			);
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
/// **A pick must have a positive score** (the owner, 2026-11-28): a candidate
/// whose own arithmetic is a brake or a shrug is skipped here, never offered
/// with its brake as the reason. The set rule can still take an adjusted score
/// below zero — the discount is the order's — but only after the album earned
/// an offer of its own.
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
			if used[at] || *score <= 0 {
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
	tz_offset: i32,
	index: &Index<'_>,
	artist_plays: &[&Play],
	artist_albums: i64,
	candidate: &Candidate,
	seed: &Seed,
) -> (i64, String) {
	let mine = index.plays(&candidate.tracks);
	let age = |at: u64| now.saturating_sub(at);

	let done = mine.iter().filter(|p| p.ended == Ended::Done).count() as i64;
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
		// album you finished once, three winters ago. The sentence dates the
		// latest play that ran out, because `at` and `now` are already here
		// (the designer's C8; `a_reason_carries_when` pins the words).
		let finished: Vec<&Play> = mine
			.iter()
			.copied()
			.filter(|p| p.ended == Ended::Done)
			.collect();
		let points: i64 = finished
			.iter()
			.map(|p| aged(W.done, age(p.at)))
			.sum::<i64>()
			.min(W.cap);
		if points > 0 {
			if let Some(last) = finished.iter().max_by_key(|p| p.at) {
				terms.push((
					points,
					format!("you finished it {}", when_of(last.at, now, tz_offset)),
				));
			}
		}
	}
	if let Some(last) = skips.iter().max_by_key(|p| p.at) {
		let points = skips
			.iter()
			.map(|p| aged(skip_points(p.heard_ms, candidate.duration), age(p.at)))
			.sum::<i64>()
			.max(-W.cap);
		terms.push((points, skip_said(last.heard_ms, last.at, now, tz_offset)));
	}

	// Album/artist affinity: what the artist's albums have earned together.
	// **The sentence names the artist**: *them* is a pronoun with no antecedent
	// on the screen, and the candidate's artist is right here.
	let who = who_of(candidate);
	let whose = whose_of(candidate);
	let affinity = (artist_done * W.affinity).min(W.affinity_cap);
	if affinity > 0 {
		let times = if artist_done == 1 {
			"once".to_string()
		} else {
			format!("{artist_done} times")
		};
		// The count is **all-time** — every play the artist has, capped in
		// points rather than in days — so the sentence dates it from the
		// artist's first play, which is exactly true and checkable. The
		// designer's *this month* (`docs/ui/rilti.md` §10 Q3) would be a claim
		// this arithmetic does not make. And *since* takes a point in time, so
		// the when arrives bare: *since October*, not *since in October*
		// ([`since_of`], audit row 4).
		let first = artist_plays
			.iter()
			.filter(|p| p.ended == Ended::Done)
			.map(|p| p.at)
			.min();
		if let Some(first) = first {
			terms.push((
				affinity,
				format!(
					"you've played {who} {times} since {}",
					since_of(first, now, tz_offset)
				),
			));
		}
	}

	// **The run** (§3's session momentum): an artist on the deck in the last
	// ninety minutes is a session in progress, and the honest next offer is
	// another of their records — never the one already in the run, which the
	// repetition term below is about. The run is at most ninety minutes old,
	// so its sentence is relative — *a moment ago*, *n minutes ago*, *an hour
	// ago* — never a date (`a_session_in_progress_bends_what_comes_next`).
	let artist_last = artist_plays.iter().map(|p| p.at).max();
	let run = |p: &&Play| age(p.at) < RUN;
	let artist_in_run = artist_plays.iter().any(run);
	let album_in_run = mine.iter().any(run);
	if let Some(last) = artist_last.filter(|_| artist_in_run && !album_in_run) {
		let age = age(last);
		let ago = if age < 5 * 60 {
			"a moment ago".to_string()
		} else if age < HOUR {
			format!("{} minutes ago", age / 60)
		} else {
			"an hour ago".to_string()
		};
		terms.push((W.momentum, format!("you were playing {who} {ago}")));
	}

	// Time of day: plays at the hour being asked about, a small habit signal.
	// *Most days* (the designer, `docs/ui/rilti.md` §10 Q3) is not something
	// this term knows — it counts plays, not days — so the honest when is the
	// latest play the window holds.
	let hours: Vec<&Play> = mine
		.iter()
		.copied()
		.filter(|p| near_hour(p.at, now, tz_offset))
		.collect();
	let habit = (hours.len() as i64 * W.habit).min(W.habit_cap);
	if let Some(last) = hours.iter().max_by_key(|p| p.at) {
		terms.push((
			habit,
			format!(
				"you play it around this hour, {}",
				when_of(last.at, now, tz_offset)
			),
		));
	}

	// **Repetition suppression**: the album itself, lately. Two rungs, because
	// "the record that just ended" and "the record from this morning" are two
	// different reasons to leave something alone — and each rung says when its
	// latest play was (*you heard this last night* / *you've played it twice
	// this morning*), which `an_album_just_heard_steps_aside` pins in points.
	let today: Vec<&Play> = mine
		.iter()
		.copied()
		.filter(|p| day_of(p.at, tz_offset) == day_of(now, tz_offset))
		.collect();
	if let Some(last) = mine.iter().max_by_key(|p| p.at) {
		if age(last.at) < FRESH {
			terms.push((
				W.fresh,
				format!("you heard this {}", when_of(last.at, now, tz_offset)),
			));
		} else if let Some(latest) = today.iter().max_by_key(|p| p.at) {
			let when = when_of(latest.at, now, tz_offset);
			let said = match today.len() {
				1 => format!("you heard it {when}"),
				2 => format!("you've played it twice {when}"),
				n => format!("you've played it {n} times {when}"),
			};
			terms.push((W.repeat_today, said));
		}
	}

	// An artist left alone for a week is worth a nudge back; the span grows
	// with the age of their latest play, because *in a week* is a lie once it
	// is two months. The artist's name is in the sentence
	// (`the_reason_names_the_artist`).
	if let Some(last) = artist_last.filter(|at| age(*at) >= WEEK) {
		let weeks = age(last) / WEEK;
		let months = age(last) / MONTH;
		let span = if weeks < 2 {
			"a week".to_string()
		} else if weeks < 5 {
			format!("{weeks} weeks")
		} else if months < 2 {
			"a month".to_string()
		} else {
			format!("{months} months")
		};
		terms.push((W.returning, format!("nothing from {who} in {span}")));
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
			format!("your library keeps {artist_albums} of {whose} albums"),
		));
	}

	// What the device itself knows: the album on the bar is not a suggestion,
	// and the one that just left gives way.
	if seed
		.playing
		.as_deref()
		.is_some_and(|id| candidate.tracks.iter().any(|t| t == id))
	{
		terms.push((W.playing, "it's on the bar".into()));
	} else if seed
		.ended
		.as_deref()
		.is_some_and(|id| candidate.tracks.iter().any(|t| t == id))
	{
		terms.push((W.ended, "it just ended".into()));
	}

	let score = terms.iter().map(|(points, _)| points).sum();
	// Nothing says anything about an album nobody has played: the honest line
	// is the one that admits it. A zero score is never offered (`spread`), so
	// this is the arithmetic's fallback, not a rail reason.
	let why = why_of(score, &terms).unwrap_or_else(|| "you haven't played it yet".into());
	(score, why)
}

/// **The artist's name, for a sentence that is about the artist.** A blank
/// `artist` tag is the shelf's own bucket (`shelf.rs`), and it has no name to
/// give — *them* is the only honest word left.
fn who_of(candidate: &Candidate) -> &str {
	if candidate.artist.is_empty() {
		"them"
	} else {
		&candidate.artist
	}
}

/// `Mira Vane's`, or the old *their* for the blank artist above.
fn whose_of(candidate: &Candidate) -> String {
	if candidate.artist.is_empty() {
		"their".into()
	} else {
		format!("{}'s", candidate.artist)
	}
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
/// The month names [`when_of`] prints — English, the one language the box's
/// sentences are in.
const MONTHS: [&str; 12] = [
	"January",
	"February",
	"March",
	"April",
	"May",
	"June",
	"July",
	"August",
	"September",
	"October",
	"November",
	"December",
];
/// **The run**: how long a session's own momentum lasts. Ninety minutes is
/// about two albums long, which is the span a person really listens in.
const RUN: u64 = 90 * 60;
/// …and the span in which an album is "just heard" rather than "heard today".
const FRESH: u64 = 6 * HOUR;

/// **The second in the person's own day.** `tz_offset` is the device's own,
/// in minutes and with `Date.getTimezoneOffset()`'s sign — minutes to add to
/// local time to get UTC — so local = UTC − offset. The device's clock is the
/// only one that knows what time it is where the member is; the box's UTC is
/// an artefact of where the box sits.
fn local(at: u64, tz_offset: i32) -> i64 { at as i64 - i64::from(tz_offset) * 60 }

/// The hour of the person's day a second falls in.
fn hour_of(at: u64, tz_offset: i32) -> i64 {
	local(at, tz_offset).rem_euclid(HOUR as i64 * 24) / HOUR as i64
}

/// The person's day a second falls in — the bucket *today* means
/// (`Weights::repeat_today`), and the one a +2 member's evening crosses before
/// UTC's does.
fn day_of(at: u64, tz_offset: i32) -> i64 { local(at, tz_offset).div_euclid(DAY as i64) }

/// Is `at` within an hour of `now`, the long way round the day included? Both
/// ends are bucketed in the person's hour, never UTC's.
fn near_hour(at: u64, now: u64, tz_offset: i32) -> bool {
	let (a, b) = (hour_of(at, tz_offset), hour_of(now, tz_offset));
	let apart = a.abs_diff(b);
	apart <= 1 || apart >= 23
}

/// **When a play happened, in the person's own words** — the one place a
/// sentence's *when* is decided, so every reason says it the same way (the
/// designer's `docs/ui/rilti.md` §7 C8, §10 Q3: *the reasons carry when*).
/// `at` and `now` are already in the arithmetic; this spends them.
///
/// Read in the member's own day and hour (`local`, never UTC's): today by its
/// part — the small hours are still *last night* — *yesterday* while it is
/// under two days back, then whole days and whole weeks, and the month's name
/// beyond, with the year only when that month is not in the ask's own year
/// (*in March* is honest for this year, *in March 2022* for an older play).
/// Nothing here reads a clock but `at` and `now`, so a sentence stays as
/// deterministic as the score; `a_reason_carries_when` pins the buckets.
fn when_of(at: u64, now: u64, tz_offset: i32) -> String {
	let age = now.saturating_sub(at);
	let (at_day, now_day) = (day_of(at, tz_offset), day_of(now, tz_offset));
	if at_day == now_day {
		let hour = hour_of(at, tz_offset);
		let part = if hour < 5 {
			"last night"
		} else if hour < 12 {
			"this morning"
		} else if hour < 18 {
			"this afternoon"
		} else {
			"tonight"
		};
		return part.to_string();
	}
	if age < 2 * DAY {
		return "yesterday".to_string();
	}
	if age < WEEK {
		return format!("{} days ago", age / DAY);
	}
	if age < MONTH {
		// Floored at one, and *one* is a word: *a week ago*, never *1 weeks*.
		let weeks = (age / WEEK).max(1);
		return if weeks == 1 {
			"a week ago".to_string()
		} else {
			format!("{weeks} weeks ago")
		};
	}
	// The month, from the day number alone: Howard Hinnant's `civil_from_days`
	// (era/doe/yoe/doy arithmetic), exact for the proleptic Gregorian calendar
	// and integer throughout — a dependency (`chrono`) is not worth fifteen
	// lines.
	fn civil(day: i64) -> (i64, i64) {
		let z = day + 719_468;
		let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
		let doe = z - era * 146_097;
		let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
		let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
		let mp = (5 * doy + 2) / 153;
		let month = if mp < 10 { mp + 3 } else { mp - 9 };
		let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
		(year, month)
	}
	let (year, month) = civil(at_day);
	let (now_year, _) = civil(now_day);
	let name = MONTHS[(month - 1) as usize];
	if year == now_year {
		format!("in {name}")
	} else {
		format!("in {name} {year}")
	}
}

/// **The when said as a starting point** — the bucket [`when_of`] decides,
/// said so *since* can stand in front of it. *Since* takes a point in time, not
/// a phrase: *since October*, never *since in October*; every nearer bucket is
/// already a point (*last night*, *3 days ago*) and so is untouched.
///
/// **The composition is [`when_of`] with a leading *in* taken off**, one bucket
/// table and one clock, so the two sentences cannot drift apart. The year is
/// still named whenever the month is not the ask's own — *since October 2022* —
/// because the affinity count this serves is all-time, and a bare *October*
/// would be a claim about this one.
fn since_of(at: u64, now: u64, tz_offset: i32) -> String {
	let when = when_of(at, now, tz_offset);
	match when.strip_prefix("in ") {
		Some(month) => month.to_string(),
		None => when,
	}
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

/// **The skip's sentence keeps the bar's own words and then says when** —
/// *after 12 s*, *at 2:10* — because a person's bar is in seconds and the
/// shelf's `4:21` lengths are the only ones that divide; the when follows the
/// comma in [`when_of`]'s words (*you skipped it at 2:10, last night*).
/// `a_reason_carries_when` pins both halves.
fn skip_said(heard_ms: u64, at: u64, now: u64, tz_offset: i32) -> String {
	let when = when_of(at, now, tz_offset);
	if heard_ms < 20_000 {
		format!("you skipped it after {}, {when}", held(heard_ms))
	} else {
		format!("you skipped it at {}, {when}", held(heard_ms))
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
		let ranked = rank(NOW, 0, &History::default(), &listed, Seed::default(), 5);
		assert_eq!(
			ranked.len(),
			1,
			"only the listed album has a yardstick to be offered by"
		);
		assert_eq!(ranked[0].id, "a", "the listed album is the offer");
		assert_eq!(ranked[0].why, "it's on your Sunday list");
		assert_eq!(ranked[0].score, W.listed);

		// The list is the pool's, so a pool without it has nothing positive to
		// say about an album nobody has played — and a zero is not an offer
		// (`a_rail_never_opens_on_a_brake`).
		assert!(
			rank(NOW, 0, &History::default(), &pool(), Seed::default(), 5).is_empty(),
			"unlisted, unplayed, unshaped: nothing to offer"
		);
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
		let ranked = rank(NOW, 0, &heard, &pool, Seed::default(), 5);
		let said: Vec<(&str, i64, &str)> = ranked
			.iter()
			.map(|r| (r.id.as_str(), r.score, r.why.as_str()))
			.collect();
		assert_eq!(
			said,
			vec![
				// the album the artist's other record is playing: the run, and
				// a small affinity — never a play of its own
				("b", 41, "you were playing Mira Vane a moment ago"),
			],
			"the exact scores the whole-history scan gave"
		);
		// …and `a`'s own arithmetic — one play heard out (+40), one skip at
		// 3 s (-70), affinity (+6), the ask's own hour (+8) and the
		// repetition brake (-45), `-61` — is a brake, so the album is not
		// offered at all (`a_rail_never_opens_on_a_brake`).
		assert!(!ranked.iter().any(|r| r.id == "a"), "{ranked:?}");

		let mut shuffled = heard.clone();
		shuffled.plays.reverse();
		assert_eq!(
			ranked,
			rank(NOW, 0, &shuffled, &pool, Seed::default(), 5),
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

		let forward = rank(NOW, 0, &heard, &pool(), Seed::default(), 5);
		assert_eq!(forward[0].id, "a", "the album heard whole ranks first");
		assert_eq!(forward[0].why, "you finished it tonight");

		let mut reversed = pool();
		reversed.reverse();
		assert_eq!(
			forward,
			rank(NOW, 0, &heard, &reversed, Seed::default(), 5),
			"the pool's order is not an input"
		);
	}

	/// **The skip is only worth ranking because it carries its position.** An
	/// album abandoned before 20 s is a brake and earns no offer, while the one
	/// played to its end is the pick — and the sentence a skip earns stays
	/// absolute, because a person's bar is in seconds.
	#[test]
	fn a_skip_before_twenty_seconds_falls_below_a_play_heard_to_the_end() {
		let heard = history(vec![
			play("a1", NOW - 200, 5_000, Ended::Skip),
			play("b1", NOW - 200, 210_000, Ended::Done),
		]);
		let ranked = rank(NOW, 0, &heard, &pool(), Seed::default(), 5);
		assert_eq!(ranked[0].id, "b");
		assert_eq!(
			ranked.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
			["b"],
			"the skip's arithmetic is a brake, so it is no offer: {ranked:?}"
		);

		// The words are the hand's own bar, in seconds, and then when: the
		// skip's sentence can never dress a pick because it is a brake, not
		// because it moved (`a_rail_never_opens_on_a_brake`), but the words
		// themselves name the bar and the when (`a_reason_carries_when`).
		assert_eq!(
			skip_said(5_000, NOW - 200, NOW, 0),
			"you skipped it after 5 s, tonight"
		);
		assert_eq!(
			skip_said(30_000, NOW - 200, NOW, 0),
			"you skipped it at 30 s, tonight"
		);
		assert_eq!(
			skip_said(130_000, NOW - 200, NOW, 0),
			"you skipped it at 2:10, tonight"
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
		// The same album heard out and then left at 2:10: once yesterday, once a
		// month ago. The recent skip is the one that stays down, and the
		// month-old one has faded enough that its album is still offered.
		let heard = history(vec![
			play("a1", NOW - 3 * DAY, 210_000, Ended::Done),
			play("a1", NOW - DAY, 130_000, Ended::Skip),
			play("b1", NOW - 3 * DAY, 210_000, Ended::Done),
			play("b1", NOW - 40 * DAY, 130_000, Ended::Skip),
		]);
		let ranked = rank(NOW, 0, &heard, &pool, Seed::default(), 5);
		assert_eq!(ranked.len(), 2, "both albums still earn an offer");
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
		let ranked = rank(NOW, 0, &heard, &pool, Seed::default(), 5);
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
		let ranked = rank(NOW, 0, &heard, &pool, Seed::default(), 5);
		assert_eq!(ranked[0].id, "b", "the one heard longer ago is the offer");
		assert_eq!(
			ranked[0].score, 26,
			"the play, plus the artist's affinity, less the day's brake"
		);
		assert_eq!(
			ranked[1].score, 5,
			"…and the album an hour ago is that play less the fresh brake"
		);

		// With nothing else said about it, a stop earns nothing: the fact is
		// still recorded, the rank reads no praise in it, and the fresh brake
		// is all the arithmetic has — so the rail is empty rather than opening
		// on the brake (`a_stop_is_not_a_like`).
		let alone = rank(
			NOW,
			0,
			&history(vec![play("a1", NOW - 3_600, 8_000, Ended::Stop)]),
			&pool[..1],
			Seed::default(),
			5,
		);
		assert!(alone.is_empty(), "{alone:?}");

		// Six hours past the fresh rung and it is the day's brake, less than half
		// as hard: the play, less twenty.
		let morning = rank(
			NOW,
			0,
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
		let ranked = rank(NOW, 0, &heard, &pool, Seed::default(), 5);
		assert_eq!(
			ranked[0].id, "b",
			"the record in the run gives way to another of theirs: {ranked:?}"
		);
		assert_eq!(
			ranked[0].why, "you were playing Mira Vane 10 minutes ago",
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
		let ranked = rank(NOW, 0, &stale, &pool, Seed::default(), 5);
		assert!(
			!ranked
				.iter()
				.any(|r| r.why.starts_with("you were playing Mira Vane")),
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
		// Every album carries the same list, so every score is the same 25 and
		// the pool's order would be the ids' — a, b, c. The set puts a stranger
		// between the two.
		let mut pool = pool;
		for candidate in &mut pool {
			candidate.playlists = vec!["Sunday".into()];
		}
		let ranked = rank(NOW, 0, &History::default(), &pool, Seed::default(), 5);
		assert_eq!(
			ranked.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
			["a", "c", "b"],
			"one artist, a stranger, then the second album"
		);
		assert_eq!(
			ranked[2].score, W.listed,
			"the discount is the order's, not the pick's: {ranked:?}"
		);

		// A library with nothing but one artist's records is still answered —
		// there is no stranger to prefer, so the rail is that artist's albums.
		let alone = vec![pool[0].clone(), pool[1].clone()];
		let ranked = rank(NOW, 0, &History::default(), &alone, Seed::default(), 5);
		assert_eq!(ranked.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), [
			"a", "b"
		]);
	}

	/// **A cold start reads the shape of the collection**: with nothing played,
	/// the artist the library keeps most of is the one the rail opens on, and
	/// the sentence says so instead of pretending to know the member. A record
	/// the shape says nothing about is not offered at all — a zero is not an
	/// offer (`a_rail_never_opens_on_a_brake`).
	#[test]
	fn a_cold_start_reads_the_shape_of_the_library() {
		let pool = vec![
			album("a1", "Mira Vane", "Night Ferry", &["x1"]),
			album("a2", "Mira Vane", "Paper Sun", &["x2"]),
			album("a3", "Mira Vane", "Harbour", &["x3"]),
			album("a4", "Mira Vane", "Low Tide", &["x4"]),
			album("b1", "Otto Rell", "The Long Way", &["y1"]),
		];
		let ranked = rank(NOW, 0, &History::default(), &pool, Seed::default(), 5);
		assert_eq!(ranked[0].id, "a1", "the deep artist opens the rail");
		assert_eq!(
			ranked[0].why, "your library keeps 4 of Mira Vane's albums",
			"and the reason is the collection's own shape: {ranked:?}"
		);
		assert!(
			!ranked.iter().any(|r| r.id == "b1"),
			"a one-album artist's record has no shape to lean on: {ranked:?}"
		);

		// Two albums are not a centre of gravity: the shape term stays out of
		// it, and every score is zero — so nothing is offered, and the screen's
		// word is *nothing stands out* (`Answer::quiet`).
		let shallow = vec![pool[0].clone(), pool[1].clone()];
		assert!(
			rank(NOW, 0, &History::default(), &shallow, Seed::default(), 5).is_empty(),
			"two albums earn nothing and offer nothing"
		);

		// …and the pool's order is still not an input.
		let mut reversed = pool.clone();
		reversed.reverse();
		assert_eq!(
			rank(NOW, 0, &History::default(), &pool, Seed::default(), 5),
			rank(NOW, 0, &History::default(), &reversed, Seed::default(), 5)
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
		let ranked = rank(NOW, 0, &heard, &pool, Seed::default(), 5);
		let said = |id: &str| ranked.iter().find(|r| r.id == id).unwrap();
		assert_eq!(said("a1").why, "you finished it yesterday");
		assert_eq!(
			said("a2").why,
			"your library keeps 4 of Mira Vane's albums",
			"an unheard record leans on the shelf: {ranked:?}"
		);
		assert!(
			said("a1").score > said("a2").score,
			"but the one with a history of its own still leads"
		);
	}

	/// **An empty history with nothing to read is an empty rail** — not a zero
	/// dressed as a pick. Every album at rest scores exactly zero (no play to
	/// praise, no shape to lean on), and zero is not an offer
	/// (`a_rail_never_opens_on_a_brake`); where the collection has a shape, that
	/// shape is the first pick instead.
	#[test]
	fn an_empty_history_offers_nothing_rather_than_a_zero() {
		assert!(
			rank(NOW, 0, &History::default(), &pool(), Seed::default(), 5).is_empty(),
			"two albums at rest are two zeros, and a zero is not an offer"
		);
		assert!(
			rank(NOW, 0, &History::default(), &[], Seed::default(), 5).is_empty(),
			"an empty library is an empty answer"
		);

		// …but a library with a centre of gravity answers its first pick from
		// the shape, in a deterministic order.
		let deep = vec![
			album("a1", "Mira Vane", "Night Ferry", &["x1"]),
			album("a2", "Mira Vane", "Paper Sun", &["x2"]),
			album("a3", "Mira Vane", "Harbour", &["x3"]),
		];
		let ranked = rank(NOW, 0, &History::default(), &deep, Seed::default(), 5);
		assert_eq!(ranked[0].id, "a1", "a tie breaks on the id, never the pool");
		assert_eq!(
			ranked[0].why, "your library keeps 3 of Mira Vane's albums",
			"the shape is what a cold start has"
		);
		assert_eq!(ranked[0].score, W.core);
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
		let once = rank(NOW, 0, &heard, &pool(), Seed::default(), 5);
		assert_eq!(once, rank(NOW, 0, &heard, &pool(), Seed::default(), 5));
		assert_eq!(once, rank(NOW + 60, 0, &heard, &pool(), Seed::default(), 5));
		// …and the limit is a cut of that order, never a second order.
		let three = rank(NOW, 0, &heard, &pool(), Seed::default(), 1);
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

		let anna = rank(NOW, 0, &log.of("anna"), &pool(), Seed::default(), 5);
		let bob = rank(NOW, 0, &log.of("bob"), &pool(), Seed::default(), 5);
		assert_eq!(anna[0].id, "a", "anna's own listening");
		assert_eq!(bob[0].id, "b", "bob's own listening");

		// Bob's plays on the same box change nothing about Anna's answer.
		let anna_alone = Log::fold(&facts[..2]);
		assert_eq!(
			anna,
			rank(NOW, 0, &anna_alone.of("anna"), &pool(), Seed::default(), 5)
		);
	}

	/// What is on the bar is not a suggestion, and the album that just left
	/// gives way — the seed is the one thing the history cannot say, and it
	/// pushes an album past zero, so the rail does not offer it at all.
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
		let ranked = rank(NOW, 0, &heard, &pool(), seed, 5);
		assert_eq!(ranked[0].id, "b");
		assert!(
			!ranked.iter().any(|r| r.id == "a"),
			"the album on the bar is not offered at all: {ranked:?}"
		);

		// The one that just left is the seed's other half: its album gives way
		// the same way, and the room's only offer is the other record.
		let seed = Seed {
			ended: Some("b1".into()),
			..Seed::default()
		};
		let ranked = rank(NOW, 0, &heard, &pool(), seed, 5);
		assert_eq!(ranked[0].id, "a");
		assert!(
			!ranked.iter().any(|r| r.id == "b"),
			"the record that just played is a brake, not an offer: {ranked:?}"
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
		let ranked = rank(NOW, 0, &today, &pool, Seed::default(), 5);
		assert_eq!(ranked[0].id, "b", "the album heard today gives way");

		let older = history(vec![
			play("a1", NOW - 8 * DAY, 210_000, Ended::Done),
			play("b1", NOW - 3 * DAY, 210_000, Ended::Done),
		]);
		assert_eq!(
			rank(NOW, 0, &older, &pool, Seed::default(), 5)[0].id,
			"a",
			"the same listen, a week older, is the pick"
		);
	}

	/// **A stop is not a like** (the owner, 2026-11-28). `ended: "stop"` is *I
	/// chose it and left it* — neither a like nor a skip — and the rank reads no
	/// points in it; only the repetitions of the play itself, which every play
	/// earns. The fact is still recorded (`play.rs::Ended::Stop`); this is the
	/// ranking's silence about it.
	#[test]
	fn a_stop_is_not_a_like() {
		let pool = vec![album("a", "Mira Vane", "Night Ferry", &["a1"])];
		// Five days and three hours back: no fresh brake, no hour, no week. The
		// play is the only term, and a stop adds nothing to it — the old term
		// would have made this 8 points, aged to 4.
		let heard = history(vec![play(
			"a1",
			NOW - 5 * DAY - 3 * HOUR,
			130_000,
			Ended::Stop,
		)]);
		assert!(
			rank(NOW, 0, &heard, &pool, Seed::default(), 5).is_empty(),
			"a stop alone is a zero, and a zero is not an offer"
		);

		// The same stop, read through a positive term: the list's 25 and
		// nothing else. A stop that had earned its 8 (aged to 4) would show.
		let mut listed = pool;
		listed[0].playlists = vec!["Sunday".into()];
		let ranked = rank(NOW, 0, &heard, &listed, Seed::default(), 5);
		assert_eq!(
			ranked[0].score, W.listed,
			"the list alone: the stop added nothing"
		);
		assert_eq!(ranked[0].why, "it's on your Sunday list");
	}

	/// **A rail never opens on a brake** (the owner, 2026-11-28). A pool where
	/// everything was skipped would lead with the least-hated album and print
	/// *you skipped it after 12 s, last night* as if that were a
	/// recommendation. A pick must have a positive score, so the rail is as
	/// long as the positive candidates
	/// — possibly shorter than `limit`, possibly empty, and then the screen says
	/// *nothing stands out* (`suggest::Answer::quiet`).
	#[test]
	fn a_rail_never_opens_on_a_brake() {
		let pool = vec![
			album("a", "Mira Vane", "Night Ferry", &["a1"]),
			album("b", "Otto Rell", "Paper Sun", &["b1"]),
		];
		// Every album in the pool was skipped: each score is a brake.
		let heard = history(vec![
			play("a1", NOW - 12_000, 12_000, Ended::Skip),
			play("b1", NOW - 12_000, 30_000, Ended::Skip),
		]);
		let ranked = rank(NOW, 0, &heard, &pool, Seed::default(), 5);
		assert!(
			ranked.is_empty(),
			"a pool of brakes is an empty rail, not the least-hated album: {ranked:?}"
		);

		// One positive candidate among the brakes: the rail is that one, and a
		// one-row rail is shorter than the limit because nothing else earned a
		// row — never because the ranker stopped looking.
		let mut pool = pool;
		pool.push(album("c", "Ana Ruiz", "Marble", &["c1"]));
		pool[2].playlists = vec!["Sunday".into()];
		let ranked = rank(NOW, 0, &heard, &pool, Seed::default(), 5);
		assert_eq!(
			ranked.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
			["c"],
			"the rail is as long as the positive candidates: {ranked:?}"
		);
		assert!(ranked[0].score > 0, "the one pick earned its place");
	}

	/// **The hour and the day are the person's, not UTC's** (the owner,
	/// 2026-11-28). Two witnesses, because a whole-hour offset rotates both ends
	/// of a comparison together — the *distance* between two readings of the
	/// clock only changes in a zone that is not a whole number of hours from the
	/// meridian (India's +5:30 here). The +2 member's difference is the **day**:
	/// their evening's play and their morning's ask are the same local day while
	/// UTC has already turned the page.
	#[test]
	fn the_hour_is_the_persons_hour() {
		// The habit window: 20:10 and 21:50 are one hour apart in UTC and two
		// in +5:30, where the member's clock reads 01:40 and 03:20.
		let at = NOW - 140 * 60;
		let now = NOW - 40 * 60;
		assert!(
			near_hour(at, now, 0),
			"21:50 and 20:10 are an hour apart in UTC"
		);
		assert!(
			!near_hour(at, now, -330),
			"…and two in +5:30, where the person's clock reads 03:20 and 01:40"
		);

		// The day: 06:00 UTC is 08:00 for a member two hours east, and the
		// album they finished at 00:30 their time is *today's* — while the same
		// two readings under UTC are two different days.
		let t = NOW + 15 * HOUR / 2;
		let pool = vec![
			album("a", "Anna", "One", &["a1"]),
			album("b", "Bob", "Two", &["b1"]),
		];
		let heard = history(vec![
			play("a1", t - 15 * HOUR / 2, 210_000, Ended::Done),
			play("b1", t - 10 * HOUR, 210_000, Ended::Done),
		]);
		let utc = rank(t, 0, &heard, &pool, Seed::default(), 5);
		let east = rank(t, -120, &heard, &pool, Seed::default(), 5);
		assert_eq!(utc.len(), 2, "both albums are offered either way");
		assert_eq!(east.len(), 2, "both albums are offered either way");
		assert_eq!(
			utc[0].id, "a",
			"equal under UTC, the tie breaks on the id: {utc:?}"
		);
		assert_eq!(
			east[0].id, "b",
			"…and +2 gives the played-today album away: {east:?}"
		);
		assert_eq!(utc[0].score, utc[1].score, "equal under UTC");
		assert_eq!(
			east[0].score, utc[0].score,
			"the evening album keeps its score"
		);
		assert_eq!(
			east[1].score,
			utc[1].score + W.repeat_today,
			"…and the one played this morning, local, gives the day's 20 away"
		);
	}

	/// **A skip is relative to the album's length** (the owner, 2026-11-28):
	/// the shelf's tracks carry kurji's durations and `suggest::candidate` sums
	/// them, so the rung reads *how far into the album* the hand got — 30 s into
	/// a single is not 30 s into a double album. An album of unknown length
	/// answers exactly as it did before there was a ruler, and the printed
	/// sentence stays absolute, because a person's bar is in seconds.
	#[test]
	fn a_skip_is_relative_to_the_albums_length() {
		// 30 s of a three-minute single is a try; 30 s of a forty-minute album
		// is a hand that never settled.
		assert_eq!(skip_points(30_000, 3 * 60_000), W.skip);
		assert_eq!(skip_points(30_000, 40 * 60_000), W.skip_soon);
		assert_ne!(
			skip_points(30_000, 3 * 60_000),
			skip_points(30_000, 40 * 60_000),
			"the same 30 s, two albums, two rungs"
		);
		// Past a quarter of the album, the hand nearly stayed.
		assert_eq!(skip_points(60_000, 3 * 60_000), W.skip_far);

		// Unknown length (0) keeps the absolute rungs this ranker always used:
		// 20 s and 2 min.
		assert_eq!(skip_points(19_999, 0), W.skip_soon);
		assert_eq!(skip_points(20_000, 0), W.skip);
		assert_eq!(skip_points(120_000, 0), W.skip_far);

		// …and the sentence keeps the hand's own bar in seconds, whichever
		// rung the length earned, and then says when.
		assert_eq!(
			skip_said(30_000, NOW - 200, NOW, 0),
			"you skipped it at 30 s, tonight"
		);
		assert_eq!(
			skip_said(130_000, NOW - 200, NOW, 0),
			"you skipped it at 2:10, tonight"
		);
	}

	/// **The reason names its subject** (the owner, 2026-11-28): several of the
	/// sentences said *them* with no antecedent on the screen, and the
	/// candidate's artist is right there. Every sentence that is about an artist
	/// names the artist; the album's own terms keep *this* / *it*.
	#[test]
	fn the_reason_names_the_artist() {
		// **Affinity**: the artist's records have been finished, this one has
		// not — a small, positive, artist-shaped reason.
		let pool = vec![
			album("a", "Mira Vane", "Night Ferry", &["a1"]),
			album("b", "Mira Vane", "Paper Sun", &["b1"]),
		];
		let heard = history(vec![play("a1", NOW - 3 * DAY, 210_000, Ended::Done)]);
		let ranked = rank(NOW, 0, &heard, &pool, Seed::default(), 5);
		let b = ranked
			.iter()
			.find(|r| r.id == "b")
			.expect("an unheard album");
		assert_eq!(
			b.why, "you've played Mira Vane once since 3 days ago",
			"{ranked:?}"
		);

		// **The run**: an artist on the deck a few minutes ago, and this album
		// is another of their records.
		let mut pool = pool;
		pool.push(album("c", "Otto Rell", "Harbour", &["c1"]));
		let heard = history(vec![
			play("a1", NOW - 600, 210_000, Ended::Done),
			play("c1", NOW - 40 * DAY, 210_000, Ended::Done),
		]);
		let ranked = rank(NOW, 0, &heard, &pool, Seed::default(), 5);
		assert_eq!(
			ranked[0].why, "you were playing Mira Vane 10 minutes ago",
			"{ranked:?}"
		);

		// **An artist left alone**: nothing of theirs for a week.
		let heard = history(vec![play("a1", NOW - 8 * DAY, 210_000, Ended::Done)]);
		let ranked = rank(NOW, 0, &heard, &pool[..2], Seed::default(), 5);
		let b = ranked
			.iter()
			.find(|r| r.id == "b")
			.expect("an unheard album");
		assert_eq!(b.why, "nothing from Mira Vane in a week", "{ranked:?}");

		// …and **the collection's shape** names the artist too, in the cold
		// start's own sentence.
		let deep = vec![
			album("a1", "Mira Vane", "Night Ferry", &["x1"]),
			album("a2", "Mira Vane", "Paper Sun", &["x2"]),
			album("a3", "Mira Vane", "Harbour", &["x3"]),
		];
		let ranked = rank(NOW, 0, &History::default(), &deep, Seed::default(), 5);
		assert_eq!(
			ranked[0].why, "your library keeps 3 of Mira Vane's albums",
			"{ranked:?}"
		);
	}

	/// **The reasons carry their when** (the designer, `docs/ui/rilti.md` §7
	/// C8, §10 Q3): `at` and `now` are already in the arithmetic, so a sentence
	/// about a play says when it happened, in the member's own clock — and every
	/// term says it the same way, because [`when_of`] is the one place it is
	/// decided. The old sentences carried no when at all, so this witness fails
	/// on them: it pins the buckets, the play that ran out and the skip.
	#[test]
	fn a_reason_carries_when() {
		// NOW is 22:30 UTC. Twenty hours back is 02:30 the same person's day —
		// the small hours are still *last night*; twelve is *this morning*, six
		// *this afternoon*, one *tonight*.
		assert_eq!(when_of(NOW - 20 * HOUR, NOW, 0), "last night");
		// …and the clock the sentence speaks in is the person's: the same
		// instant is 07:30 for a member five hours east of UTC, so the same ask
		// reads *this morning* there where UTC reads *last night*.
		assert_eq!(when_of(NOW - 20 * HOUR, NOW - 10 * HOUR, 0), "last night");
		assert_eq!(
			when_of(NOW - 20 * HOUR, NOW - 10 * HOUR, -300),
			"this morning"
		);
		assert_eq!(when_of(NOW - 12 * HOUR, NOW, 0), "this morning");
		assert_eq!(when_of(NOW - 6 * HOUR, NOW, 0), "this afternoon");
		assert_eq!(when_of(NOW - HOUR, NOW, 0), "tonight");
		// Under two days back is yesterday, whatever the hour; then whole days,
		// whole weeks (floored at one), and the month's name.
		assert_eq!(when_of(NOW - 30 * HOUR, NOW, 0), "yesterday");
		assert_eq!(when_of(NOW - 3 * DAY, NOW, 0), "3 days ago");
		assert_eq!(when_of(NOW - 8 * DAY, NOW, 0), "a week ago");
		assert_eq!(when_of(NOW - 2 * WEEK, NOW, 0), "2 weeks ago");
		assert_eq!(when_of(NOW - 40 * DAY, NOW, 0), "in October");
		// …and the year only when the month is not the ask's own.
		assert_eq!(when_of(NOW - 400 * DAY, NOW, 0), "in October 2022");

		// **The month is the path a sentence breaks on**: *since* takes a point
		// in time, not a prepositional phrase, so the affinity term's when
		// arrives bare — *since October*, and *since October 2022* for a month
		// outside this year — while every nearer bucket is unchanged.
		assert_eq!(since_of(NOW - 20 * HOUR, NOW, 0), "last night");
		assert_eq!(since_of(NOW - 3 * DAY, NOW, 0), "3 days ago");
		assert_eq!(since_of(NOW - 2 * WEEK, NOW, 0), "2 weeks ago");
		assert_eq!(since_of(NOW - 40 * DAY, NOW, 0), "October");
		assert_eq!(since_of(NOW - 400 * DAY, NOW, 0), "October 2022");

		// The sentences themselves: a play that ran out twenty hours ago reads
		// *last night*, three days back the day count.
		let pool = vec![album("a", "Mira Vane", "Night Ferry", &["a1"])];
		let night = history(vec![play("a1", NOW - 20 * HOUR, 210_000, Ended::Done)]);
		let ranked = rank(NOW, 0, &night, &pool, Seed::default(), 5);
		assert_eq!(ranked[0].why, "you finished it last night", "{ranked:?}");
		let days = history(vec![play("a1", NOW - 3 * DAY, 210_000, Ended::Done)]);
		let ranked = rank(NOW, 0, &days, &pool, Seed::default(), 5);
		assert_eq!(ranked[0].why, "you finished it 3 days ago", "{ranked:?}");

		// **The composition, not only its halves** (audit row 4): five plays of
		// another of the artist's albums, forty days back, and nothing of this
		// one — the affinity (5 × 6, capped at 30) beats the returning nudge
		// (20), so the affinity's sentence is the one that wins, and it says
		// *since October*, never *since in October*.
		let pool = vec![
			album("a", "Mira Vane", "Night Ferry", &["a1"]),
			album("b", "Mira Vane", "Paper Sun", &["b1"]),
		];
		let five = vec![play("a1", NOW - 40 * DAY, 210_000, Ended::Done); 5];
		let heard = history(five);
		let ranked = rank(NOW, 0, &heard, &pool, Seed::default(), 5);
		let b = ranked
			.iter()
			.find(|r| r.id == "b")
			.expect("an unheard album");
		assert_eq!(
			b.why, "you've played Mira Vane 5 times since October",
			"{ranked:?}"
		);

		// A skip says the bar's own position and then the when.
		assert_eq!(
			skip_said(12_000, NOW - 20 * HOUR, NOW, 0),
			"you skipped it after 12 s, last night"
		);
		assert_eq!(
			skip_said(130_000, NOW - 3 * DAY, NOW, 0),
			"you skipped it at 2:10, 3 days ago"
		);
	}
}
