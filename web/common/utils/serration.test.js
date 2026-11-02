/**
 * **The serration's bend**, pinned where there is no SVG to look at.
 *
 * The look is `/play`'s (a knob turned by eye — docs/ui/plan.md's gate); what is
 * pinned here is the arithmetic behind it, because that is the part a person
 * cannot check by looking: that a bent rack is still a rack (same teeth, same
 * places, same height), that the smoothing width really is *teeth* and not
 * seconds or pixels, that the bend never rises out of the frame and is exactly
 * zero where the corner gear meshes, and that the meter eases in *time* rather
 * than in frames.
 */
import test from "node:test";
import assert from "node:assert";

import {
	BAND,
	PER_TOOTH,
	CURVES,
	SWELL,
	bend_at,
	bend_of,
	bent_rack,
	follow,
	frame_clock,
	normalized,
	peak_of,
	reader,
	shaped,
	slopes,
	struck,
	smoothed,
	taper_at,
	teeth_on_edge,
	tooth_levels,
	window_for,
} from "./serration.js";
import { ADD, DED, P, rack_h } from "./gears.js";

/** the points of a path, as `[along, height]` — for the serration `x` then `y` */
const points = (d) =>
	d
		.split(/[MLZ]/)
		.map((s) => s.trim())
		.filter(Boolean)
		.map((s) => s.split(/\s+/).map(Number));

/** a plausible record: one level per bucket, cheap to reason about */
const bump = (n) => {
	const p = new Uint8Array(n);
	for (let i = 0; i < n; i++) p[i] = Math.round(255 * Math.sin((Math.PI * i) / (n - 1)));
	return p;
};

/** the shipped knobs, with the tests' own numbers over them */
const K = (over) => ({ ...SWELL, ...(over || {}) });

/** one level per tooth across the edge, smoothed, from a reader — the component's
 *  own composition, so the cells test the shipped path and not a cousin of it */
const levels_of = (read, { from = 0, span = 300, knobs } = {}) => {
	const k = K(knobs);
	const teeth = teeth_on_edge(span);
	return smoothed(tooth_levels(read, from, k.per_tooth, teeth), k.smooth_teeth);
};

test("the resting rack is the rack every door already had", () => {
	const span = 300;
	// no levels ⇒ no bend at all, so the `d` is the one `parts()` solved before
	// the edge could bend — the same string, not merely the same shape
	assert.equal(bent_rack(span, null), rack_h(DED, 1, 0, 0, span));
	assert.equal(bent_rack(span, null), rack_h(DED, 1, 0, 0, span, null));
	assert.equal(rack_h(DED, 1, 0, 0, span), rack_h(DED, 1, 0, 0, span));
	// …and a bend that is zero everywhere is still that rack
	const flat = new Array(50).fill(0);
	assert.equal(bent_rack(span, normalized(flat), K(), 1), rack_h(DED, 1, 0, 0, span));
});

test("a bend moves every point by bend(s): same teeth, same places, same height", () => {
	const span = 300;
	const read = (t) => 0.5 + 0.5 * Math.sin(t * 0.9);
	const levels = levels_of(read, { span });
	const d = bent_rack(span, normalized(levels), K(), 1);
	const flat = rack_h(DED, 1, 0, 0, span);
	const bend = bend_of(span, normalized(levels), K(), 1);

	const [bent_pts, flat_pts] = [points(d), points(flat)];
	assert.equal(bent_pts.length, flat_pts.length, "the bend adds and removes nothing");
	for (let i = 0; i < flat_pts.length; i++) {
		const [x, y] = bent_pts[i];
		const [fx, fy] = flat_pts[i];
		// **the mesh invariant**: the tooth's own x never moves, so `seat_h`,
		// the phase and the gear's turn/travel are all still the shipped ones
		assert.equal(x, fx, `point ${i} moved along the rack`);
		// **the tooth's height is untouched**: every point is where the flat rack
		// put it, plus the bend at that very place — root, tip and backing alike
		assert.ok(Math.abs(y - (fy + bend(x))) < 1e-9, `point ${i} is not flat + bend`);
	}
	// …and the shape that leaves: still a root line, a tip and a backing, so the
	// tooth is a tooth (DED + ADD) and not a stretched one
	const heights = new Set(
		bent_pts.map(([x, y]) => (y - bend(x)).toFixed(6))
	);
	assert.deepEqual([...heights].map(Number).sort((a, b) => a - b), [-4, 0, +BAND]);
	assert.equal(BAND, DED + ADD);
});

test("a tooth is the same slice of the record on a phone and on a wide screen", () => {
	// The grain is the knob's (`per_tooth`), and the smoothing is in teeth — so
	// two edges of different widths, asked for the same *first* stretch of the
	// record, draw the same shape; the wide one simply holds more of it. That is
	// what "the window is the teeth's" buys, and it is the whole reason the knob
	// is not a window: stated as seconds, one tooth was 0.6s of a phone's edge
	// and 0.17s of a desk's, i.e. a different picture per device.
	const read = (t) => 0.5 + 0.5 * Math.sin((t / 10) * 4 * 2 * Math.PI);
	const pxmu = 15 / P;
	const phone = levels_of(read, { span: 400 / pxmu, knobs: { smooth_teeth: 3 } });
	const desk = levels_of(read, { span: 1400 / pxmu, knobs: { smooth_teeth: 3 } });
	const teeth = teeth_on_edge(400 / pxmu);
	assert.ok(teeth < teeth_on_edge(1400 / pxmu) / 2, "the wide edge really does hold more teeth");
	assert.ok(desk.length > phone.length * 2);
	// the same numbers over the same teeth — not merely the same count of lumps
	assert.deepEqual(desk.slice(0, teeth - 2), phone.slice(0, teeth - 2));
	// …and the window each edge asks for is its own teeth, at that grain
	assert.equal(window_for(teeth), teeth * SWELL.per_tooth);
	assert.ok(window_for(teeth_on_edge(1400 / pxmu)) > window_for(teeth), "a desk shows more of the clip");
});

test("the bend is zero at rest, never negative, and never deeper than `amp`", () => {
	const span = 300;
	const silent = new Array(60).fill(0);
	assert.equal(bend_at(span / 2, span, silent, K(), 1), 0, "silence is flat");
	// a loud record, every knob as shipped: a dip, never a rise (the root may not
	// come up out of the frame — that is the box the page hangs from)
	const loud = new Array(60).fill(1);
	for (let s = -40; s <= span + 40; s += 3) {
		const dy = bend_at(s, span, loud, K(), 1);
		assert.ok(dy >= 0, `${dy} at s=${s} rose above the edge`);
		assert.ok(dy <= SWELL.amp + 1e-12, `${dy} at s=${s} is deeper than the knob`);
	}
	// the meter's own depth, and a knob turned the wrong way, can only flatten it
	assert.equal(bend_at(span / 2, span, loud, K(), 0), 0, "a settled meter is flat");
	assert.equal(bend_at(span / 2, span, loud, K({ amp: -1 }), 1), 0, "amp is a depth, not a sign");
	// …and outside the edge it is flat, so the overscan rack (drawn past both ends
	// so the travel loop never shows an edge) does not bend where nothing is shown
	assert.equal(bend_at(-5, span, loud, K(), 1), 0);
	assert.equal(bend_at(span + 5, span, loud, K(), 1), 0);
});

test("the taper returns exactly zero at both ends — the corner gear keeps its mesh", () => {
	assert.equal(taper_at(0), 0);
	assert.equal(taper_at(1), 0);
	assert.equal(taper_at(0.5), 1);
	assert.equal(taper_at(-0.2), 0);
	assert.equal(taper_at(1.2), 0);
	// the shipped taper reaches full depth well before the middle and is smooth
	// (no kink where the taper meets the rack, which would read as a hard tooth)
	assert.equal(taper_at(SWELL.taper, SWELL.taper), 1);
	assert.ok(taper_at(SWELL.taper / 2, SWELL.taper) > 0.4);
	// taper 0 is the other end of the knob: no taper, and the corner rides the bend
	assert.equal(taper_at(0, 0), 1);
	// …and the bend itself is exactly 0 at both ends of the edge, which is what
	// the parked gear meshes: the resting rack, at the resting height
	const span = 300;
	const levels = new Array(60).fill(1);
	assert.equal(bend_at(0, span, levels, K(), 1), 0);
	assert.equal(bend_at(span, span, levels, K(), 1), 0);
	assert.ok(bend_at(span / 2, span, levels, K(), 1) > 0);
});

test("a level becomes depth through the named curve, and a typo is not a blank edge", () => {
	assert.equal(shaped(0.25, "linear"), 0.25);
	assert.equal(shaped(0.25, "soft"), 0.5, "sqrt: a quiet passage still moves the edge");
	assert.equal(shaped(0.5, "square"), 0.25, "only the peaks move");
	assert.equal(shaped(0.4, "sqiare"), 0.4, "the fallback is the plain curve");
	assert.equal(shaped(2, "linear"), 1);
	assert.equal(shaped(-3, "linear"), 0);
	assert.deepEqual(Object.keys(CURVES).sort(), ["linear", "soft", "square"], "shipped curves");
	// the edge still bends under a name nobody spells right
	const span = 300;
	const loud = new Array(60).fill(1);
	const dy = bend_at(span / 2, span, loud, K({ curve: "sqiare" }), 1);
	assert.ok(dy > 0 && dy <= SWELL.amp);
});

test("the envelope is read where the teeth are, one level per tooth", () => {
	// a record that is silent, then loud: the reader is the only way in
	const peaks = bump(101);
	const read = reader(peaks, 10);
	assert.ok(read(5) > 0.99);
	assert.ok(read(0) < 0.05);
	// nothing measured is *null*, not a level of zero: the caller draws the
	// resting rack rather than a straight line pretending to be a quiet sound
	assert.equal(reader(null, 10), null);
	assert.equal(reader(peaks, 0), null);
	assert.equal(reader(new Uint8Array(0), 10), null);

	// one sample per tooth, from `from` at one tooth per `secs_per_tooth`
	const teeth = 10;
	const per = 10 / teeth;
	const levels = tooth_levels((t) => t / 100, 0, per, teeth);
	assert.equal(levels.length, teeth + 1);
	levels.forEach((v, i) => assert.ok(Math.abs(v - i * per / 100) < 1e-12));
	// nothing to read is flat, never NaN — a missing record cannot blank the edge
	assert.deepEqual(tooth_levels(null, 0, per, teeth), new Array(teeth + 1).fill(0));
	// out-of-range levels are clamped: a curve may not push the root upwards
	assert.deepEqual(tooth_levels((t) => t, 0, 1, 2), [0, 1, 1]);
});

test("the depth and the shape are held apart and recombine exactly", () => {
	const levels = [0, 0.2, 0.5, 1, 0.3, 0];
	assert.equal(peak_of(levels), 1);
	assert.equal(peak_of([0, 0.4, 0.2]), 0.4);
	assert.equal(peak_of([]), 0);
	const nrm = normalized(levels);
	assert.equal(peak_of(nrm), 1);
	assert.deepEqual(normalized([0, 0, 0]), [0, 0, 0], "silence is flat, not undefined");
	assert.deepEqual(normalized([]), []);
	// every curve is a power law, so a meter at `shaped(peak)` and the record's own
	// shape put the picture back exactly where the plain mapping would have it
	for (const curve of Object.keys(CURVES))
		for (let i = 0; i < levels.length; i++)
			assert.ok(
				Math.abs(shaped(nrm[i], curve) * shaped(0.8, curve) - shaped((levels[i] / peak_of(levels)) * 0.8, curve)) < 1e-12,
				`${curve} at ${levels[i]}`
			);
});

test("the smoothing is a tent over the width, and it leaves the ends to the taper", () => {
	// a spike in the middle spreads sideways and not round the ends: an edge has
	// two ends, so nothing wraps
	const spike = new Array(21).fill(0);
	spike[10] = 1;
	const wide = smoothed(spike, 4);
	assert.ok(wide[10] < 1, "a width is a width: the spike is lower");
	assert.ok(wide[10] > wide[9] && wide[10] > wide[11]);
	assert.ok(wide[9] > 0 && wide[11] > 0, "it spreads sideways");
	assert.equal(wide[0], 0);
	// zero width is the levels themselves; fewer than three samples cannot smooth
	assert.deepEqual(smoothed(spike, 0), spike);
	assert.deepEqual(smoothed([0.5, 0.2], 9), [0.5, 0.2]);
	// a flat record stays flat whatever the width
	for (const v of smoothed(new Array(9).fill(0.4), 9))
		assert.ok(Math.abs(v - 0.4) < 1e-12, `a flat record smoothed to ${v}`);
});

test("the meter eases in *seconds*: a 30Hz screen and a 60Hz one land together", () => {
	// one second of settling time, on two frame rates: the same picture
	let a = 0;
	for (let i = 0; i < 60; i++) a = follow(a, 1, 1 / 60, 0.07, 0.2);
	let b = 0;
	for (let i = 0; i < 30; i++) b = follow(b, 1, 1 / 30, 0.07, 0.2);
	assert.ok(Math.abs(a - b) < 1e-9, `${a} vs ${b}`);
	assert.ok(a > 0.99 && a <= 1, "a second is long past a 70ms attack");
	// a dropped frame is not a jump, and never overshoots
	const one = follow(0, 1, 0.1, 0.07, 0.2);
	assert.ok(one > 0 && one < 1);
	// a slower fall than rise is what stops a bend dropping like a stone — the
	// glitch the easing exists for, and one the knobs may still ask for (the
	// shipped set gives both halves the same 0.5s: a meter, not a strike)
	assert.ok(follow(0, 1, 1 / 60, 0.07, 0.2) > 1 - follow(1, 0, 1 / 60, 0.07, 0.2));
	assert.equal(follow(0, 1, 1 / 60, SWELL.attack, SWELL.release), 1 - follow(1, 0, 1 / 60, SWELL.attack, SWELL.release));
	assert.equal(follow(0, 1, 1 / 60, 0, 0), 1, "no time constant, no waiting");
	// and it settles *to* the target, flat, rather than orbiting it — its own
	// `settle` gives the frame count, because the knob may be seconds long
	let v = 0.3;
	for (let i = 0; i < Math.ceil(60 * 20 * SWELL.settle); i++)
		v = follow(v, 0, 1 / 60, 0.07, SWELL.settle);
	assert.ok(v < 1e-6, `${v} never settled`);
});

test("the frame clock reports the work, over a rolling window", () => {
	const c = frame_clock(4);
	assert.equal(c.n, 0);
	assert.equal(c.mean, 0);
	assert.equal(c.max, 0);
	for (const ms of [1, 2, 3, 4]) c.push(ms);
	assert.equal(c.n, 4);
	assert.equal(c.mean, 2.5);
	assert.equal(c.max, 4);
	// a spike leaves the window: the readout is the last N frames, not the worst
	// since the page loaded
	c.push(99);
	assert.equal(c.max, 99);
	for (let i = 0; i < 4; i++) c.push(0.5);
	assert.equal(c.n, 4);
	assert.equal(c.max, 0.5);
	assert.equal(c.mean, 0.5);
	c.clear();
	assert.equal(c.n, 0);
});

test("the shipped knobs are inside their own ranges", () => {
	assert.ok(SWELL.amp > 0 && SWELL.amp <= 1);
	assert.ok(SWELL.per_tooth > 0, "a tooth shows some of the clip");
	assert.ok(SWELL.lead >= 0 && SWELL.lead < 1, "the head sits on the edge, not past it");
	assert.ok(SWELL.smooth_teeth >= 0);
	assert.ok(SWELL.taper > 0 && SWELL.taper <= 0.5, "a taper is what the corner gear meshes");
	assert.ok(SWELL.attack > 0 && SWELL.release > 0 && SWELL.settle >= 0);
	assert.ok(SWELL.curve in CURVES);
});

test("the window is the teeth's, so a wider edge shows more of the record", () => {
	// One tooth is a quarter second — the artifact's own bucket — however wide
	// the edge is: 26 teeth on a phone is a 6.5 s window, 93 on a desk one is
	// 23 s. Stated as a window instead (`window: 15.5`), the *density* would be
	// the screen's, and a phone's edge would fold three buckets into a tooth.
	assert.equal(window_for(26), 6.5);
	assert.equal(window_for(93), 23.25);
	assert.equal(window_for(93, { per_tooth: 1 }), 93, "the knob is seconds per tooth");
	assert.equal(window_for(0), PER_TOOTH, "an edge with no teeth still asks for a window");
	assert.equal(window_for(60, { per_tooth: 0 }), 0, "a tooth may show an instant");
	assert.equal(window_for(60, { per_tooth: "nonsense" }), 15, "a knob that is not a number is the default");
});

test("a derivative is what moves the edge where the level stands still", () => {
	// A steady loud passage: the level alone is one number over and over, so its
	// bend stands still. The strike term reads zero there too — which is the
	// honest answer (a constant is a constant) — and it is loudest at a step.
	const flat = new Array(40).fill(0.8);
	assert.deepEqual(slopes(flat, 0.25), new Array(40).fill(0), "a plateau has no rate");
	assert.deepEqual(struck(flat, 0.25, K({ rate: 1 })), flat, "…and the strike adds nothing");
	// a step in the middle: rate at the two teeth that straddle it, none elsewhere
	const step = [...new Array(20).fill(0.2), ...new Array(20).fill(0.9)];
	const d = slopes(step, 0.25);
	// the two teeth that straddle the step see it; a plateau sees none
	assert.ok(d[19] > 0 && d[20] > 0, "the step's own teeth see the change");
	assert.equal(d[19], d[20], "and both see the same one");
	assert.equal(d[5], 0, "a tooth on the plateau sees nothing");
	assert.equal(d[35], 0);
	// the strike is `|slope|/RATE_FULL` of the knob, clamped, and it only ever
	// deepens — the root may not rise out of the frame
	const slow = slopes(new Array(10).fill(0.1), 0.25);
	assert.deepEqual(slow, new Array(10).fill(0));
	const strucked = struck(step, 0.25, K({ rate: 0.5 }));
	for (let i = 0; i < step.length; i++) {
		assert.ok(strucked[i] >= step[i] - 1e-12, "a strike never lifts the root");
		assert.ok(strucked[i] <= 1, "and never past the scale");
	}
	assert.deepEqual([...strucked.slice(0, 19)], [...step.slice(0, 19)], "a plateau is untouched");
	// `rate: 0` — the shipped set — is the level's own shape, byte for byte
	assert.deepEqual(struck(step, 0.25, K()), step);
	// a fall strikes as hard as a rise: the sign is folded away
	const rise = [...new Array(9).fill(0.1), 0.9, ...new Array(10).fill(0.9)];
	const fall = [...new Array(9).fill(0.9), 0.1, ...new Array(10).fill(0.1)];
	assert.deepEqual(slopes(rise, 0.25), slopes(fall, 0.25));
	// and a tooth's rate is per *second*, so the grain is the knob's: the same
	// levels at twice the grain are half the rate
	const fine = slopes(step, 0.25).map((v) => +v.toFixed(6));
	const coarse = slopes(step, 0.5).map((v) => +v.toFixed(6));
	assert.ok(fine[20] > coarse[20], "a coarser tooth spans more time, so less rate");
});
