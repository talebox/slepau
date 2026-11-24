/**
 * **Lately** — `lately.js`'s cells, with no box and no DOM
 * (`docs/ui/rilti.md` §3.1, §7 C9).
 *
 * The two halves are pure on purpose: the door's answer is the box's
 * (`slepau/rilti/src/ends.rs::history` — `{plays: [{id, at, heard_ms, ended}]}`
 * in the order they heard them) and the shelf is the page's, so the fold
 * between them and the *when* on every row are decided here where a test can
 * read them.
 *
 * **The red proof this file was built with**: before C9 the Play tab's lower
 * half was empty and there was no screen anywhere that said *Lately*. Every
 * cell here fails on that tree by import — and the *when* cells would fail
 * again on a second vocabulary: `rank.rs::when_of` is the box's one rule for
 * *last night* / *3 days ago* / *in March*, and the strip must say it the same
 * way the rail's reasons do.
 */
import test from "node:test";
import assert from "node:assert/strict";

import { LATELY, lately_of, when_of } from "./lately.js";

const HOUR = 3_600;
const DAY = 24 * HOUR;

/** The box's own buckets (`rank.rs::when_of`), said here so a drift is red. */
test("the when is the ranker's vocabulary, in the person's own clock", () => {
	// a fixed local day: 2026-11-29 12:00 local, tz 0
	const now = 1_795_953_600; // 2026-11-29T12:00:00Z
	assert.equal(when_of(now - HOUR, now), "this morning");
	assert.equal(when_of(now, now), "this afternoon");
	assert.equal(when_of(now - 6 * HOUR, now), "this morning");
	// …and the four parts of a day, from the play's own hour
	const at = (h) => now - 12 * HOUR + h * HOUR; // midnight-local + h
	assert.equal(when_of(at(2), now), "last night");
	assert.equal(when_of(at(6), now), "this morning");
	assert.equal(when_of(at(14), now), "this afternoon");
	assert.equal(when_of(at(20), now), "tonight");
	// the days
	assert.equal(when_of(now - DAY, now), "yesterday");
	assert.equal(when_of(now - 2 * DAY, now), "2 days ago");
	assert.equal(when_of(now - 6 * DAY, now), "6 days ago");
	assert.equal(when_of(now - 7 * DAY, now), "a week ago", "one is a word, never `1 weeks`");
	assert.equal(when_of(now - 14 * DAY, now), "2 weeks ago");
	// the month path, which a bucket table can quietly get wrong
	assert.equal(when_of(now - 40 * DAY, now), "in October");
	assert.equal(when_of(now - 400 * DAY, now), "in October 2025");
	// a clock in the future is skew, not a promise: it reads as now's part
	assert.equal(when_of(now + HOUR, now), "this afternoon");
});

test("the when is the person's day, not the box's UTC", () => {
	// 2026-11-29 01:00 at UTC+2 (`getTimezoneOffset()`'s sign: -120) while the
	// box's UTC still says 23:00 of the day before — *last night* where the
	// member is, and the bucket must follow the member.
	const at = Date.UTC(2026, 10, 28, 23, 0, 0) / 1000;
	const now = at + 2 * HOUR; // 01:00 local, the same local day
	assert.equal(when_of(at, now, 0), "yesterday", "UTC's reading: the day turned");
	assert.equal(when_of(at, now, -120), "last night", "the member's own reading");
});

const album = {
	key: '["Mira Vane","Night Ferry"]',
	artist: "Mira Vane",
	title: "Night Ferry",
	cover: "cover_one",
	tracks: [
		{ id: "t1", title: "Windward" },
		{ id: "t2", title: "Slack Tide" },
	],
};
const paper = {
	key: '["Mira Vane","Paper Sun"]',
	artist: "Mira Vane",
	title: "Paper Sun",
	cover: null,
	tracks: [{ id: "t3", title: "Tin Roof" }],
};
const albums = [album, paper];

/** the audio rows the page read — the pair a play is resolved by */
const rows = [
	{ id: "t1", meta: { probe: { title: "Windward", artist: "Mira Vane", album: "Night Ferry" } } },
	{ id: "t2", meta: { probe: { title: "Slack Tide", artist: "Mira Vane", album: "Night Ferry" } } },
	{ id: "t3", meta: { probe: { title: "Tin Roof", artist: "Mira Vane", album: "Paper Sun" } } },
	{ id: "gone", meta: { probe: { title: "Ghost", artist: "Nobody", album: "Nowhere" } } },
];

const play = (id, at) => ({ id, at, heard_ms: 1000, ended: "done" });

test("the last albums played, newest first, and one row per album", () => {
	const now = 1_795_953_600;
	const plays = [
		play("t1", now - 3 * DAY),
		play("t3", now - 2 * DAY),
		play("t2", now - 2 * HOUR), // the same album again, newer
	];
	const lately = lately_of(plays, albums, rows, now);
	assert.deepEqual(
		lately.map((row) => row.album.title),
		["Night Ferry", "Paper Sun"],
		"newest play first, and an album played twice is drawn once",
	);
	assert.equal(lately[0].when, "this morning", "the row's when is its newest play's");
	assert.equal(lately[1].when, "2 days ago");
});

test("a play resolves by its (artist, album) pair, and a gone record is skipped", () => {
	const now = 1_795_953_600;
	// a row whose pair names an album the shelf holds, and a record the library
	// no longer names (the pair points nowhere) — the strip draws only the first
	const lately = lately_of([play("t3", now), play("gone", now)], albums, rows, now);
	assert.deepEqual(
		lately.map((row) => row.album.key),
		[paper.key],
		"the pair finds the album; a record no album names draws nothing",
	);
	// an id with no row at all is the same silence, never a crash
	assert.deepEqual(lately_of([play("nowhere", now)], albums, rows, now), []);
	// …and a fact with no clock has no when to say
	assert.deepEqual(lately_of([play("t1", 0)], albums, rows, now), []);
	// the pair is the tags', not the key's spelling: an album whose key differs
	// from what a JSON parse would make of it is still found by its tags
	const rekeyed = [{ ...album, key: "the-shelf's-own-key" }];
	assert.equal(lately_of([play("t1", now)], rekeyed, rows, now)[0].album.key, "the-shelf's-own-key");
});

test("nothing played draws nothing at all, and the strip is eight at most", () => {
	const now = 1_795_953_600;
	assert.deepEqual(lately_of([], albums, rows, now), [], "an empty log is no strip");
	assert.deepEqual(lately_of(undefined, albums, rows, now), [], "a torn answer is no strip");
	assert.deepEqual(lately_of([play("t1", now)], [], rows, now), [], "no shelf, no album to draw");
	// eight albums: the design's `8 at most` (§3.1)
	const many = Array.from({ length: 12 }, (_, i) => ({
		key: `["Artist","Album ${i}"]`,
		artist: "Artist",
		title: `Album ${i}`,
		cover: null,
		tracks: [{ id: `m${i}`, title: `Track ${i}` }],
	}));
	const many_rows = many.map((one) => ({
		id: one.tracks[0].id,
		meta: { probe: { artist: "Artist", album: one.title } },
	}));
	const plays = many.map((one, i) => play(`m${i}`, now - i * 60));
	const lately = lately_of(plays, many, many_rows, now, 0);
	assert.equal(lately.length, LATELY);
	assert.equal(lately[0].album.title, "Album 11", "the newest play is the first row");
});
