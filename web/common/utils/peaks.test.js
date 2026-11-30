/**
 * **The waveform's arithmetic** (`@utils/peaks`): the numbers an audio's face is
 * drawn from, pinned where there is no SVG to look at.
 *
 * The payload is the door's contract, so the cells below write it out by hand —
 * a base64 of bytes is the one input this module cannot invent. The bucket
 * count's own constants are the box's, though, and the last cell reads them out
 * of `slepau/kurji/src/derive/peaks.rs` rather than trusting a second copy.
 */
import test from "node:test";
import assert from "node:assert";
import { readFileSync } from "node:fs";

import { rust_const } from "./rust_source.js";

import {
	BUCKETS_PER_SEC,
	COLUMNS_MAX,
	COLUMNS_MIN,
	FLOOR,
	MAX_BUCKETS,
	MIN_BUCKETS,
	RING_MAX,
	RING_MIN,
	buckets_for,
	blend,
	columns_for,
	columns_used,
	fold,
	index_at,
	level_at,
	ring_n_for,
	ring_path,
	ring_points,
	ring_used,
	strip_columns,
	strip_path,
	turn_at,
	unpack,
} from "./peaks.js";

/** base64 of a byte list, the way the door writes one */
const b64 = (bytes) => btoa(String.fromCharCode(...bytes));

test("a payload is its bytes, and a payload the wrong length is refused", () => {
	const peaks = unpack(b64([0, 17, 255]), 3);
	assert.ok(peaks instanceof Uint8Array);
	assert.deepEqual([...peaks], [0, 17, 255]);

	// The length *is* the bucket count: placed at another length, the shape
	// would be stretched over the wrong number of seconds.
	assert.throws(() => unpack(b64([0, 17, 255]), 4), /3 buckets, expected 4/);
	assert.throws(() => unpack(b64([0, 1]), 0), /not a bucket count/);
	// Not a payload at all — a door that answered HTML, a body that is empty
	assert.throws(() => unpack(null), /no payload/);
	assert.throws(() => unpack("not base64!"), /.+/);
	// No bucket count asked: the bytes are the answer (`scale` was the promise)
	assert.deepEqual([...unpack(b64([1, 2]))], [1, 2]);
});

test("fold takes the loudest bucket down, and repeats the nearest up", () => {
	// Down: a transient must survive being squeezed — a mean would erase it
	// into the room tone beside it (10, 20, 30, 255 → two columns keeps 255)
	assert.deepEqual([...fold([10, 20, 30, 255], 2)], [20, 255]);
	// Down to one: the loudest of the whole track
	assert.deepEqual([...fold([0, 255, 3, 8], 1)], [255]);
	// Up: a stretch repeats, it never interpolates a shape nobody played
	assert.deepEqual([...fold([10, 200], 4)], [10, 10, 200, 200]);
	assert.deepEqual([...fold([7], 3)], [7, 7, 7]);
	// Nothing to draw is a flat face, not a throw
	assert.deepEqual([...fold(null, 3)], [0, 0, 0]);
	assert.deepEqual([...fold([1, 2], 0)], []);
});

test("a morph resamples both faces to the drawing's count, and lands on it", () => {
	// the two ends are exactly the shapes the drawing keeps — a morph that ended
	// anywhere else would pop on its own last frame
	assert.deepEqual([...blend([0, 255], [255, 0], 0, 2)], [0, 255]);
	assert.deepEqual([...blend([0, 255], [255, 0], 1, 2)], [255, 0]);
	// halfway is the lerp, column by column
	assert.deepEqual([...blend([0, 200], [100, 0], 0.5, 2)], [50, 100]);
	// **different payload lengths morph whole**: both are folded to the drawing's
	// count first (max down, nearest up — `fold`'s one rule), never cut at the
	// shorter one's proportion
	assert.deepEqual([...blend([10, 20, 30, 255], [0, 0], 0, 2)], [20, 255]);
	assert.deepEqual([...blend([10, 200], [10, 200], 0, 4)], [10, 10, 200, 200]);
	// t is clamped, and a face with no numbers is the flat hairline it draws
	assert.deepEqual([...blend([0], [255], 7, 1)], [255]);
	assert.deepEqual([...blend(null, [255], 1, 2)], [255, 255]);
	assert.deepEqual([...blend(null, null, 0.5, 2)], [0, 0]);
});

test("a strip is one point per column, on the height it is given", () => {
	const columns = strip_columns([0, 0, 255, 0], 4, 10);
	assert.equal(columns.length, 4, "the column count is the drawing's width");
	// Centred in its own unit of width: the line passes through [i, i+1)
	assert.equal(columns[0].x, 0.5);
	assert.equal(columns[3].x, 3.5);

	const [silent, , loud] = columns;
	// **The whole height is the range**: the loudest bucket reaches the top edge
	// and a quiet one sits on the floor — the line goes up and down in all of it
	assert.equal(loud.y, 0, "the loudest bucket reaches the top");
	assert.ok(Math.abs(silent.y - (10 - 10 * FLOOR)) < 1e-9, "silence is the floor's hairline");
	// A width the box asks for is the width drawn: the strip is stretched by CSS,
	// never re-folded per screen
	assert.equal(strip_columns(null, 240, 40).length, 240);
	const flat = strip_columns(null, 240, 40)[0];
	assert.ok(Math.abs(flat.y - (40 - 40 * FLOOR)) < 1e-9, "a silent strip is the floor's hairline");
});

test("the strip's path is one open line, column to column", () => {
	const d = strip_path(strip_columns([0], 2, 10));
	// one point per column, joined — never closed, never filled
	assert.match(d, /^M0\.5 9\.4L1\.5 9\.4$/, "two points, rounded to a hundredth");
	assert.equal(strip_path([]), "");
	// the loud column is high and the quiet one is by the floor: the same line
	assert.match(strip_path(strip_columns([255], 2, 10)), /^M0\.5 0L1\.5 0$/);
	assert.doesNotMatch(d, /[ZzVvHh]/, "one open line: move, line — no close, no fill");
});

test("the ring starts at 12 o'clock and turns clockwise, on a floor", () => {
	const R = 100;
	const IN = 60;
	// Four buckets, so each one is a quarter turn: top, 3 o'clock, 6, 9
	const points = ring_points([255, 255, 255, 255], R, IN);
	assert.equal(points.length, 4);
	assert.ok(Math.abs(points[0].x) < 1e-9, "12 o'clock is straight up…");
	assert.ok(Math.abs(points[0].y + R) < 1e-9, "…at the full radius");
	assert.equal(points[1].x, R, "3 o'clock next: clockwise, the way a dial turns");
	assert.ok(Math.abs(points[1].y) < 1e-9);
	assert.equal(points[2].y, R, "6 o'clock");
	assert.ok(Math.abs(points[3].x + R) < 1e-9, "9 o'clock");

	// Silence: the line sits on the floor and there is still a ring — a hole in
	// the middle of a face is indistinguishable from nothing having loaded
	const silent = ring_points([0, 0, 0, 0], R, IN);
	assert.equal(Math.hypot(silent[1].x, silent[1].y), IN + (R - IN) * FLOOR);
	// Half amplitude is half the climb above the floor, never half the radius
	const half = ring_points([127], R, IN)[0];
	assert.ok(Math.abs(Math.hypot(half.x, half.y) - (IN + (R - IN) * (127 / 255))) < 1e-9);
	assert.deepEqual(ring_points(null, R, IN), []);
});

test("the ring's path is one closed line round the dial", () => {
	const d = ring_path(ring_points([255, 0], 10, 6));
	assert.match(d, /^M.*Z$/, "one closed line");
	assert.equal(d.match(/L/g).length, 1, "two points, one line, closed");
	assert.equal(ring_path([]), "");
});

test("a point on the dial is a fraction of the way round from 12 o'clock", () => {
	assert.equal(turn_at(0, -1), 0, "12 o'clock");
	assert.equal(turn_at(1, 0), 0.25, "3 o'clock");
	assert.equal(turn_at(0, 1), 0.5, "6 o'clock");
	assert.equal(turn_at(-1, 0), 0.75, "9 o'clock");
	assert.ok(turn_at(-0, -1) < 1.01);
});

test("the head sits on a bucket, clamped at both ends of the clip", () => {
	assert.equal(index_at(0, 100, 1000), 0);
	assert.equal(index_at(50, 100, 1000), 500, "half way along is half way through");
	assert.equal(index_at(99.99, 100, 1000), 999, "the last bucket, not one past it");
	assert.equal(index_at(100, 100, 1000), 999, "the end is the last bucket");
	assert.equal(index_at(999, 100, 1000), 999, "past the end is still the last bucket");
	assert.equal(index_at(-5, 100, 1000), 0, "before the start is the first");
	// No length yet (the element has not measured, the payload carried none):
	// there is nowhere along the clip to be, so the head is at the start
	assert.equal(index_at(12, 0, 1000), 0);
	assert.equal(index_at(NaN, 100, 1000), 0);
	assert.equal(index_at(12, 100, 0), 0);
});

test("a level read between buckets moves instead of stepping", () => {
	// 200 buckets over 50 s: one every quarter second, a rising ramp so every
	// bucket's value is its own index. The head is exactly on a bucket at the
	// middle of its slice, and the seam between two is the two buckets' own line
	// — so a tooth of the serration slides instead of ticking over
	const ramp = Array.from({ length: 200 }, (_, i) => i)
	const secs = 50
	assert.equal(level_at(0.125, secs, ramp), 0, "the middle of the first slice is its bucket")
	assert.equal(level_at(0.375, secs, ramp), 1, "and the middle of the next is the next")
	assert.equal(level_at(0.25, secs, ramp), 0.5, "the seam is half way between two buckets")
	// a hundredth of a bucket past the seam: a hundredth of a step, not a whole one
	assert.ok(Math.abs(level_at(0.25 + 0.0025, secs, ramp) - 0.51) < 1e-9)
	// …where the head's own read jumps a whole bucket across that same seam
	assert.equal(index_at(0.25 - 1e-9, secs, 200), 0)
	assert.equal(index_at(0.25, secs, 200), 1)
	// and the ends are clamped, like the head's own
	assert.equal(level_at(-5, secs, ramp), 0)
	assert.equal(level_at(999, secs, ramp), 199)
	assert.equal(level_at(1, 0, ramp), 0, "no length, no level")
	assert.equal(level_at(1, secs, []), 0, "no payload, no level")
})

test("a recording's bucket count is its own length's answer", () => {	// One bucket per quarter second, floored at 200: a five-second voice note
	// is not twenty sticks
	assert.equal(buckets_for(5), MIN_BUCKETS);
	assert.equal(buckets_for(20), MIN_BUCKETS);
	assert.equal(buckets_for(50), 200, "the floor's edge: forty seconds' worth");
	assert.equal(buckets_for(60), 240, "one per quarter second above the floor");
	assert.equal(buckets_for(100), 400);
	// …and capped at 2000: twenty minutes stops paying for shape nobody sees
	assert.equal(buckets_for(20 * 60), MAX_BUCKETS);
	assert.equal(buckets_for(500), MAX_BUCKETS);
	assert.equal(buckets_for(4 * 3600), MAX_BUCKETS);
	// Deterministic: the same duration is always the same count — this is the
	// rule the server's `peaks::buckets` names, spelled once on each side
	for (const secs of [5, 60.04, 279.32, 1200]) assert.equal(buckets_for(secs), buckets_for(secs));
	assert.equal(buckets_for(279.32), 1117, "a 4m39s recording: 1117 quarter-seconds");
	// A duration nobody measured is the floor, never a throw
	assert.equal(buckets_for(0), MIN_BUCKETS);
	assert.equal(buckets_for(-9), MIN_BUCKETS);
	assert.equal(buckets_for(undefined), MIN_BUCKETS);
	assert.equal(buckets_for(NaN), MIN_BUCKETS);
	assert.equal(buckets_for(Infinity), MAX_BUCKETS);
});

/** **The count is the box's formula, not a second spelling** — `MIN_BUCKETS`,
 *  `MAX_BUCKETS` and the quarter-second rate are read out of
 *  `slepau/kurji/src/derive/peaks.rs` and compared with the page's copies. A
 *  drift on either side is the length check refusing a valid artifact
 *  (`sized_for` at the door) or `unpack` throwing on a good one. */
test("the bucket count is the box's own constants and rate", () => {
	const where = "slepau/kurji/src/derive/peaks.rs";
	const rust = readFileSync(new URL(`../../../${where}`, import.meta.url), "utf8");
	assert.equal(MIN_BUCKETS, rust_const(rust, "MIN_BUCKETS", where), "the floor a short clip keeps");
	assert.equal(MAX_BUCKETS, rust_const(rust, "MAX_BUCKETS", where), "the cap a long one stops at");
	const per_sec = rust_const(rust, "BUCKETS_PER_SEC", where);
	assert.equal(BUCKETS_PER_SEC, per_sec, "one bucket per quarter second, on both sides");
	// The floor and the cap, expressed through the rate rather than re-typed
	assert.equal(buckets_for(MIN_BUCKETS / per_sec - 1), MIN_BUCKETS);
	assert.equal(buckets_for(MAX_BUCKETS / per_sec + 1), MAX_BUCKETS);
	assert.equal(buckets_for(60), 60 * per_sec, "a minute is the rate's own count");
	// …and the ceiling `unpack` enforces is the box's, so a payload at the cap
	// is accepted and one bucket past it is refused before it can be drawn
	assert.equal(unpack(b64(new Array(MAX_BUCKETS).fill(1)), MAX_BUCKETS).length, MAX_BUCKETS);
	assert.throws(() => unpack(b64([1]), MAX_BUCKETS + 1), /not a bucket count/);
});

test("the drawing is as fine as the screen it is drawn on, and never finer than the data", () => {
	// one column per TWO device pixels: 240 was too coarse, one-per-pixel read
	// as a hairy line
	assert.equal(columns_for(390, 2), 390)
	assert.equal(columns_for(300, 1), 150)
	// …bounded both ways
	assert.equal(COLUMNS_MIN, 120)
	assert.equal(COLUMNS_MAX, 800)
	assert.equal(columns_for(40, 1), COLUMNS_MIN)
	assert.equal(columns_for(4000, 2), COLUMNS_MAX)
	assert.equal(columns_for(1600, 1), COLUMNS_MAX)
	// nothing measured yet is the floor, not a crash
	assert.equal(columns_for(0), COLUMNS_MIN)
	assert.equal(columns_for(undefined, 2), COLUMNS_MIN)
	// monotonic in width, and dpr only ever adds detail
	let last = 0
	for (const w of [200, 400, 700, 1000]) {
		const n = columns_for(w, 1)
		assert.ok(n > last, `${w}px should draw more than ${last}`)
		last = n
	}
	assert.ok(columns_for(500, 2) > columns_for(500, 1))

	// **Never upsample**: a staircase of repeated buckets is a lie about the
	// data's resolution, so the payload's own count is the ceiling
	const short = new Uint8Array(buckets_for(20)) // 200 buckets
	assert.equal(short.length, 200)
	assert.equal(columns_used(900, 2, short.length), 200, "no more columns than buckets")
	assert.equal(columns_used(390, 2, short.length), 200)
	assert.equal(columns_used(300, 1, short.length), 150, "the box may still ask for fewer")
	const long = new Uint8Array(buckets_for(20 * 60)) // 2000 buckets
	assert.equal(columns_used(390, 2, long.length), 390)
	assert.equal(columns_used(4000, 2, long.length), COLUMNS_MAX, "the box's own rail still wins")
	// A face with no numbers keeps the box's count — it is drawn as a hairline
	assert.equal(columns_used(900, 2, 0), columns_for(900, 2))
	assert.equal(columns_used(900, 2, null), columns_for(900, 2))

	// …and the strip keeps every peak a coarse fold would have lost
	const tall = new Uint8Array(2000)
	tall[1234] = 255
	const fine = strip_columns(tall, columns_used(390, 2, tall.length), 40)
	const coarse = strip_columns(tall, 240, 40)
	assert.ok(fine.length > coarse.length, `${fine.length} vs ${coarse.length}`)
	assert.equal(Math.max(...coarse.map((p) => 40 - p.y)) > 0, true)
})

test("the dial's rim gets the same treatment, from its circumference", () => {
	// a 700px face at 2x is a long rim, and 180 points read as a polygon on it
	assert.ok(ring_n_for(700, 2) > 180)
	assert.ok(ring_n_for(700, 2) <= RING_MAX)
	// a tiny dial keeps the floor rather than a handful of segments
	assert.equal(ring_n_for(62, 1), RING_MIN)
	assert.equal(ring_n_for(0), RING_MIN)
	// and it only ever grows with the face
	for (const [a, b] of [[200, 300], [300, 600]]) assert.ok(ring_n_for(b, 1) >= ring_n_for(a, 1))
	// **and never exceeds the payload**, exactly like the strip's columns
	assert.equal(ring_used(700, 2, buckets_for(20)), 200, "a short clip's dial is its own 200")
	assert.equal(ring_used(700, 2, buckets_for(20 * 60)), ring_n_for(700, 2))
	assert.equal(ring_used(0, 1, 0), RING_MIN, "no payload keeps the box's count")
})
