/**
 * **The waveform's arithmetic** (`@utils/peaks`): the numbers an audio's face is
 * drawn from, pinned where there is no SVG to look at.
 *
 * The payload is the door's contract, so the cells below write it out by hand —
 * a base64 of bytes is the one input this module cannot invent.
 */
import test from "node:test";
import assert from "node:assert";

import {
	FLOOR,
	fold,
	index_at,
	ring_path,
	ring_points,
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
