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
import { readFileSync } from "node:fs";

import {
	BAND,
	PER_TOOTH,
	CURVES,
	HIT_FLOOR,
	HEAR_R,
	HEAR_Y,
	SOUND_INK,
	SWELL,
	bend_at,
	bend_of,
	bent_rack,
	follow,
	frame_clock,
	hear_bead,
	heard_bell,
	ink_hue,
	ink_of,
	normalized,
	peak_of,
	reader,
	shaped,
	slopes,
	stops_for,
	struck,
	smoothed,
	taper_at,
	teeth_on_edge,
	tint_field,
	tint_stops,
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
	// …and a bend that is zero everywhere is still that rack — with the bell's own
	// knob at zero (a flat *window* under the shipped numbers carries the hear
	// point's swell and nothing else: `heard_bell`)
	const flat = new Array(50).fill(0);
	assert.equal(bent_rack(span, normalized(flat), K({ bell: 0 }), 1), rack_h(DED, 1, 0, 0, span));
	assert.notEqual(bent_rack(span, normalized(flat), K(), 1), rack_h(DED, 1, 0, 0, span));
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
	// silence is flat — the bell's own place aside, and exactly flat with the bell's
	// knob at zero (`heard_bell` stands at `lead`, a fifth of the way in)
	assert.ok(bend_at(span / 2, span, silent, K(), 1) < 1e-9, "silence is flat");
	assert.equal(bend_at(span / 2, span, silent, K({ bell: 0 }), 1), 0, "…and exactly so without it");
	// a loud record, every knob as shipped: a dip, never a rise (the root may not
	// come up out of the frame — that is the box the page hangs from), and the
	// deepest point is the record's own depth **plus** the hear point's bell
	const loud = new Array(60).fill(1);
	for (let s = -40; s <= span + 40; s += 3) {
		const dy = bend_at(s, span, loud, K(), 1);
		assert.ok(dy >= 0, `${dy} at s=${s} rose above the edge`);
		assert.ok(dy <= SWELL.amp + SWELL.bell + 1e-12, `${dy} at s=${s} is deeper than the knobs`);
	}
	// the meter's own depth, and a knob turned the wrong way, can only flatten it
	assert.equal(bend_at(span / 2, span, loud, K(), 0), 0, "a settled meter is flat");
	assert.equal(bend_at(span / 2, span, loud, K({ amp: -1, bell: 0 }), 1), 0, "amp is a depth, not a sign");
	// …and outside the edge it is flat, so the overscan rack (drawn past both ends
	// so the travel loop never shows an edge) does not bend where nothing is shown
	assert.equal(bend_at(-5, span, loud, K(), 1), 0);
	assert.equal(bend_at(span + 5, span, loud, K(), 1), 0);
});

test("the bead stands where the sound is heard: a half disc on the rail", () => {
	// Owner, 2026-11-02: "a semicircle, radius 4px at that edge, white on dark
	// theme and dark on white theme". The bend says *how loud* at every tooth and
	// cannot say *where*: a quiet passage and a loud one are the same ear.
	const span = 300;
	const d = hear_bead(span, SWELL.lead);
	const x = SWELL.lead * span;
	const r = Math.round(HEAR_R * 1000) / 1000;
	// one move, one arc, one close — a half disc and nothing else
	assert.match(d, /^M[\d.-]+ [\d.-]+A[\d.-]+ [\d.-]+ 0 0 0 [\d.-]+ [\d.-]+Z$/);
	assert.equal(d, `M${Math.round((x - r) * 1000) / 1000} ${Math.round(HEAR_Y * 1000) / 1000}A${r} ${r} 0 0 0 ${Math.round((x + r) * 1000) / 1000} ${Math.round(HEAR_Y * 1000) / 1000}Z`);
	assert.ok(d.includes(" 0 0 0 "), "sweep 0 is down: the dome hangs from the edge, not above it");
	// **the size is module units, and they land at 4px** at the settled pitch
	// (`KNOBS.pitch` 15) — the same number the owner looked at, on the rack's own
	// scale, so a different pitch is a different edge and not a different bead
	assert.ok(Math.abs((HEAR_R * 15) / P - 4) < 0.1, `${(HEAR_R * 15) / P}px is not 4px`);
	// the flat side is the rack's **root line** — the screen's top edge, module
	// y 0 — with the dome hanging down over the teeth's roots (`sweep 0` is down
	// in this y-down drawing; measured on the lane as viewport y 0..4)
	assert.equal(HEAR_Y, 0, "the root line of `rack_h(DED, 1, …)`, i.e. the screen's top edge");
	assert.ok(HEAR_Y + HEAR_R <= DED + ADD, "the dome stays inside the hairline");
	// it follows `lead` (one place by construction) and it is nothing without span
	assert.equal(hear_bead(span, 0.3).slice(1).split("A")[0], `${Math.round((0.3 * span - r) * 1000) / 1000} ${Math.round(HEAR_Y * 1000) / 1000}`);
	assert.equal(hear_bead(0, SWELL.lead), "");
	assert.equal(hear_bead(span, SWELL.lead, 0), "");
	// a narrower span puts the bead proportionally in, never at a pixel's place
	assert.notEqual(hear_bead(span, SWELL.lead), hear_bead(span / 2, SWELL.lead));
});

test("the bead is the theme's own ink, and it is not part of the bend", () => {
	const src = readFileSync(new URL("../comps/Serration.svelte", import.meta.url), "utf8");
	// white on dark, dark on paper: the palette's strongest ink already flips
	// (`water.css` --text-bright: 0.13 on paper, 0.98 on the dark doors)
	assert.match(src, /\.hear \{\s*fill: var\(--text-bright\)/, "the bead wears the theme's ink");
	assert.match(src, /class="hear" class:on=\{ear\}/, "and only while the record is playing");
	// **the gate is the player's, not the bend's** (`live`): the bend flattens over
	// `settle` (2s), the ear leaves at once (owner, 2026-11-02) — and since #150 the
	// gate reads the bar (`@stores/bar`), which is the screen's echo while the hand
	// is attached and its own sound otherwise, so the ear can never say a song the
	// bar does not
	assert.match(src, /\$: ear = source === "sound" \? !!\$bar\.playing && !!\$bar\.src : live/);
	// …and it slides up out of the edge rather than fading in mid-air, with no delay —
	// **and is gone**: the drawing's overflow is the host svg's, and the room's stage
	// is not the window's edge (owner: *not enough… i still see it when hidden*)
	assert.match(src, /transform: translateY\(calc\(var\(--hear-r[^)]*\) \* -2\.4px\)\)/);
	assert.match(src, /\.hear\.on \{\s*transform: translateY\(0\)/);
	assert.match(src, /opacity: 0;|visibility: hidden;/, "the off state is invisible, not merely moved");
	assert.match(src, /\.hear\.on \{[^}]*visibility: visible/);
	assert.match(src, /transition:\s*transform 1s/);
	// **a slide, never a fade** (owner, 2026-11-02: *don't make it fade, just
	// make it slide in/out*): no opacity in either state of the bead
	const bead_css = src.slice(src.indexOf(".hear {"), src.indexOf("@media", src.indexOf(".hear {")));
	assert.doesNotMatch(bead_css, /opacity:/, "the bead does not fade");
	// **outside** the travelling group: the teeth slide under the ear (the bead's
	// place is the window's, not the teeth's)
	const travel = src.indexOf('class="serration"');
	const bead = src.indexOf('class="hear"');
	assert.ok(travel > -1 && bead > travel, "the bead is drawn after the rack");
	assert.ok(src.indexOf("</g>", bead) > bead, "…as a group of its own");
	const group = src.slice(travel, src.indexOf("</g>", travel));
	assert.doesNotMatch(group, /hear_bead|class="hear"/, "and not inside the sliding one");
});

test("the bell swells where the sound is heard, and it is measured in teeth", () => {
	// Owner, 2026-11-02: the mark is **both** — "a small bell curve height increase
	// to the point where the sound is heard" *and* the semicircle bead. This is the
	// depth half: the bend already says *how loud* at every tooth, and the bell says
	// **where**; the bead (`hear_bead`) is the same place in ink.
	assert.equal(heard_bell(SWELL.lead, 90), SWELL.bell, "the peak is the head's place");
	assert.ok(SWELL.bell > 0 && SWELL.bell <= 1, "a fraction of the band, and the band is the ceiling");
	// steep (owner: *it has to be steeper*), symmetric, and nothing far from the head
	const sigma = SWELL.bell_teeth / 89;
	assert.ok(heard_bell(SWELL.lead + sigma, 90) < SWELL.bell * 0.7, "it falls away from the peak");
	assert.ok(heard_bell(SWELL.lead + sigma, 90) > SWELL.bell * 0.5, "…a sigma is a shoulder, not an edge");
	assert.equal(heard_bell(SWELL.lead - sigma, 90), heard_bell(SWELL.lead + sigma, 90), "symmetric");
	assert.ok(heard_bell(SWELL.lead + 6 * sigma, 90) < 1e-6, "and gone a few widths out");
	// **the width is the teeth's**: the same offset in teeth is the same height on a
	// phone's edge and on a desk's
	const narrow = heard_bell(SWELL.lead + SWELL.bell_teeth / 29, 30);
	const wide = heard_bell(SWELL.lead + SWELL.bell_teeth / 89, 90);
	assert.ok(Math.abs(narrow - wide) < 1e-12, "the same record gives the same bell at any width");
	assert.equal(heard_bell(SWELL.lead, 90, K({ bell: 0 })), 0, "the knob at zero is no marker");

	// in the bend it is depth on top of the record's — held by the meter and the
	// taper, and not scaled by the level: a quiet passage is heard at the head too
	const span = 300;
	const silent = new Array(60).fill(0);
	const head = SWELL.lead * span;
	assert.ok(bend_at(head, span, silent, K(), 1) > 0, "the head stands over a quiet passage");
	assert.ok(bend_at(span / 2, span, silent, K(), 1) < 1e-9, "…and nowhere else does it");
	assert.equal(bend_at(head, span, silent, K(), 0), 0, "a settled meter takes it with it");
	assert.equal(bend_at(0, span, silent, K(), 1), 0, "the taper still owns the ends");
	// **and the bead is the same place**: one `lead`, two marks
	assert.equal(hear_bead(span).slice(1).split(" ")[0], String(Math.round((head - HEAR_R) * 1000) / 1000));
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
	// the strike shipped on (owner's set, 2026-11-02): the geometry is the level
	// *plus* the hit or fade, so a steady passage is still its own shape
	assert.equal(SWELL.rate, 1);
	// …and the hue is a *turn* of the tone, not a colour: the hardest change of
	// the window takes a good share of it, never the whole edge — the tone is
	// where safety speaks
	assert.ok(SWELL.hue > 0 && SWELL.hue <= 1, `${SWELL.hue} is not a lean`);
	// a quarter turn or more: below that the ink is the tone's neighbour on some
	// door's wheel, which is the bug this number exists to avoid
	assert.ok(SWELL.turn >= 90 && SWELL.turn < 360, `${SWELL.turn}° is not distant`);
});

test("a change of level buys hue — at that point of the curve, not along all of it", () => {
	// The derivative's own channel, as a **field**: a plateau is exactly nothing
	// (which keeps a quiet passage quiet — the level can be full and the ink
	// untouched), and the teeth that straddle a change take the ink while their
	// flat neighbours take none. This is the owner's correction, pinned: *not the
	// colour of the entire serration, but of points along the curve*.
	const flat = new Array(40).fill(0.8);
	assert.deepEqual(tint_field(flat, 0.25, K()), new Array(40).fill(0), "a plateau takes none");
	const step = [...new Array(20).fill(0.3), ...new Array(20).fill(0.65)];
	const t = tint_field(step, 0.25, K());
	assert.ok(t[20] > 0, "the tooth that straddles a hit tints");
	assert.equal(t[5], 0, "a tooth on the plateau before it does not");
	assert.equal(t[35], 0, "and neither does one after it");
	// so one edge shows two inks at once, which is the whole point of a gradient
	assert.ok(t[20] > 0 && t[35] === 0, "the field is not one number for the edge");
	// the knob is the ceiling, and a change bigger than the rest of the window is
	// a full one
	assert.ok(Math.max(...t) <= SWELL.hue + 1e-12, "the knob is the most it may take");
	// …up to the ceiling: the window's own hardest change takes the knob's whole
	// amount, and nothing past it (the shape is what carries how big it was)
	assert.equal(Math.max(...t), SWELL.hue);
	// a coarser tooth is a slower rate, and the field compensates — the ink says
	// *where*, so it is normalised against its own window and the grain cancels
	assert.deepEqual(tint_field(step, 0.5, K()), t, "the grain buys no ink");
	// …and the whole channel is one knob away from gone
	assert.deepEqual(tint_field(step, 0.25, K({ hue: 0 })), new Array(40).fill(0), "hue: 0 is the tone alone");
	// the ink is the *movement's* — both directions, never two hues: a fall is
	// the same channel as a rise (the geometry already spells the sign)
	const fall = [...new Array(20).fill(0.65), ...new Array(20).fill(0.3)];
	assert.deepEqual(tint_field(fall, 0.25, K()), t, "a fade tints exactly as a hit does");
});

test("the window's own peak is the gain, so the edge shows *where* it moved", () => {
	// #71 divided by one absolute rate, and real material peaks near half of it:
	// at `hue: 1` most stops sat at the ceiling and the edge flushed as one tint.
	// Normalised against the window's own hardest change, some points are fully
	// inked and the steady ones are not, on any material.
	const step = (from, to) => [...new Array(20).fill(from), ...new Array(20).fill(to)];
	// a change at half the old `HIT_FULL` still reaches the ceiling at its own peak
	const gentle = tint_field(step(0.2, 0.5), 0.25, K());
	assert.equal(Math.max(...gentle), SWELL.hue, "the window's own hardest change is full ink");
	assert.ok(gentle.filter((v) => v === 0).length >= 38, "and the rest of the edge is at zero");
	// …while a louder step is the same field: the ink is contrast, not loudness
	assert.deepEqual(tint_field(step(0, 1), 0.25, K()), gentle);
	// a window with nothing in it is not amplified into a flush by its own silence:
	// below the floor the divider stays the floor, so quiet material stays quiet
	const quiet = tint_field(step(0.8, 0.82), 0.25, K());
	assert.ok(Math.max(...quiet) < SWELL.hue / 3, `${Math.max(...quiet)} is not quiet`);
	assert.ok(Math.max(...quiet) > 0, "but a real change is not nothing either");
	// the floor is the divider of last resort, and it is a soft passage's own rate
	assert.ok(HIT_FLOOR > 0 && HIT_FLOOR < 1);
});

test("the field is drawn at the teeth's resolution, never the screen's", () => {
	// A stop per tooth (owner, 2026-11-02: 2× the stops it drew before, which was
	// one per two teeth): the gradient interpolates between them, so a hit is the
	// curve's own point and not a band, and the same record gives the same field
	// at any width. The bounds are the frame's — a desk edge's 93 teeth ask for 93
	// and get 64.
	assert.equal(stops_for(93), 64, "bounded above: a frame is style writes too");
	assert.equal(stops_for(26), 26, "a stop per tooth");
	assert.equal(stops_for(47), 47, "a stop per tooth, at a phone's count too");
	assert.equal(stops_for(1000), 64);
	assert.equal(stops_for(0), 4, "and bounded below, so a wash cannot happen");
	// a stop speaks for the tooth it sits on, so a one-tooth hit cannot fall
	// between two stops and vanish
	const field = new Array(40).fill(0);
	field[21] = 0.2;
	const stops = tint_stops(field, 7);
	assert.equal(stops.length, 7, "exactly the count the brush has");
	assert.ok(Math.max(...stops) === 0.2, "the hit survived the coarser sampling");
	assert.deepEqual(tint_stops(new Array(40).fill(0), 7), new Array(7).fill(0), "a plateau is still nothing");
	assert.deepEqual(tint_stops([], 7), new Array(7).fill(0), "no field, no ink");
	assert.deepEqual(tint_stops([0.5], 4), new Array(4).fill(0.5), "one tooth is the whole field");
});

test("a stop speaks only for its own cell: no dilation", () => {
	// #71 took the maximum over `ceil(spacing/2)` teeth *either side* of a stop —
	// a window `spacing + 2` teeth wide, overlapping its neighbours' — so one
	// tooth's strike inked a fifth of the edge and a hard window inked all of it:
	// a uniform tint, not a travelling wash. A stop now speaks only for the teeth
	// it is the nearest stop to (its own cell, one `spacing` wide). This test
	// re-derives that cell from the stop and tooth counts and swears to it tooth
	// by tooth, at the brush sizes the room and a desk edge ask for.
	for (const count of [7, 18, 32]) {
		const spacing = 39 / (count - 1);
		for (let hit = 0; hit < 40; hit++) {
			const field = new Array(40).fill(0);
			field[hit] = 0.5;
			const stops = tint_stops(field, count);
			const inked = stops.map((v, i) => (v > 0 ? i : -1)).filter((i) => i >= 0);
			assert.ok(inked.length >= 1, `a hit at ${hit} vanished between ${count} stops`);
			assert.ok(inked.length <= 2, `${inked.length} stops for one tooth is a wash`);
			for (const k of inked) {
				assert.ok(
					Math.abs(hit - k * spacing) <= spacing / 2 + 1e-9,
					`tooth ${hit} inked stop ${k}, which it is not the nearest to`
				);
				// …and the flare keeps its height: no averaging into the neighbour
				assert.equal(stops[k], 0.5, "the ink is the field's, not a fraction of it");
			}
		}
	}
	// the brush is still the teeth's, not the edge's: a plateau is exactly the
	// tone on every stop, so a quiet edge costs no writes after the first frame
	assert.deepEqual(tint_stops(new Array(40).fill(0), 32), new Array(32).fill(0));
});

test("the room's knobs are the shipped ones: the paste-back cannot drop them", () => {
	// A new number needs all three or the room lies about what it tuned: the
	// object its readout prints (the paste-back's shape), the slider that turns it,
	// and the "Shipped:" note a person reads to know what lands.
	const room = readFileSync(new URL("../../apps/play/Gears.svelte", import.meta.url), "utf8");
	for (const name of ["hue", "turn", "bell", "bell_teeth"]) {
		assert.match(room, new RegExp(`\\b${name}: \\+s\\.${name},`), `${name} is not pasted back`);
		assert.match(room, new RegExp(`bind:value=\\{s\\.${name}\\}`), `${name} has no slider`);
		assert.match(room, new RegExp(`<code>${name}</code>`), `${name} is not in the readout`);
	}
	// the gate that was #71's third fault: the slider must reach the whole turn, or
	// a person cannot see what the ink does at its full amount
	assert.match(room, /input type="range" min="0" max="1" step="0.01" bind:value=\{s\.hue\}/);
});

test("the ink is a turn of the tone's own hue — a distant colour on every door", () => {
	// #71 shipped a fixed ink, `oklch(0.55 0.16 265)` (the audio family's hue). On
	// a green door (150) that is a different colour and it read; on **tavla's**
	// blue-teal edge (195) it is another blue, so the lean was invisible and full
	// ink went one uniform blue — the owner's "same shit blue". A colour cannot be
	// distant from a hue it has not met; a rotation is, on every door, by the same
	// number.
	const turn = SWELL.turn;
	assert.ok(turn >= 90 && turn < 360, `${turn}° is not a distant turn`);
	// two doors, two inks — and neither lands on its own hue
	assert.notEqual(ink_hue(150), ink_hue(195));
	assert.notEqual(ink_hue(150), 150);
	assert.notEqual(ink_hue(195), 195);
	// the distance is the knob, uniformly, and the wheel wraps instead of running
	// off past 360°
	for (const h of [0, 25, 85, 150, 195, 265, 330])
		assert.equal(ink_hue(h), (((h + turn) % 360) + 360) % 360, `${h} did not turn by ${turn}`);
	assert.equal(ink_hue(300), 60, "300 + 120 is a hue, not a 420");
	assert.equal(ink_hue("nonsense"), turn, "a tone that is not a number is still a turn");
	// the palette's own ladder kept: same lightness, same chroma as `--serration`,
	// so only the colour turns and the line keeps its weight
	const css = readFileSync(
		new URL("../optics/styles/water.css", import.meta.url),
		"utf8"
	);
	const tone = /--serration:\s*oklch\(([\d.]+) ([\d.]+) var\(--h\)\)/.exec(css);
	assert.ok(tone, "water.css no longer states the serration's ladder");
	assert.match(SOUND_INK, new RegExp(`^oklch\\(${tone[1]} ${tone[2]} `), `${SOUND_INK} is not the palette's ladder`);
	// the turn is a *number*: `--h` is one (water.css), and `calc(150 + 120deg)`
	// is a type error — an invalid colour function paints black
	assert.match(SOUND_INK, /calc\(var\(--h\) \+ 120\)/, "the ink is the tone's own hue turned");
	assert.doesNotMatch(SOUND_INK, /deg/, "an angle added to `--h` is an invalid colour");
	// …and the turn is a knob: a different turn is a different colour
	assert.notEqual(ink_of(90), SOUND_INK);
	assert.match(ink_of(90), /\+ 90\)/);
});

test("the ink is mixed under the tone, and inert at rest", () => {
	const comp = readFileSync(new URL("../comps/Serration.svelte", import.meta.url), "utf8");
	// oklch, so a stop is a colour on the arc between the tone and its turn at the
	// palette's chroma (oklab blends along the chord and loses it) — and the hazard
	// oklch used to have (`warn`'s amber leaning on a fixed ink through green) is
	// gone at its root, because warn/bad take no ink at all
	assert.match(comp, /color-mix\(in oklch, var\(--tone\)/);
	assert.match(comp, /ink_of\(K\.turn\)/);
	assert.doesNotMatch(comp, /SOUND_INK/);
	assert.match(comp, /<linearGradient/);
	assert.match(comp, /style="stop-color: var\(--tone\)"/, "every stop starts as the tone");
	assert.match(comp, /tint_field\(/);
	assert.match(comp, /tint_stops\(/);
	assert.match(comp, /washed = show;/, "the wash is worn only while there is a picture");
	assert.match(comp, /strip\.style\.stroke = brush;/, "and written imperatively, both ways");
	// **at rest: no ink and no gradient referenced** — the path wears the plain
	// stylesheet tone, so a door with no sound in it draws the pixels it always drew
	assert.match(comp, /const brush = show \? `url\(#\$\{uid\}\)` : "";/, "no brush at rest");
	assert.match(comp, /stroke: var\(--tone\);/);
});

test("the ink is exempt in trouble: warn and bad keep their own colour", () => {
	// An amber hairline that leaned violet (or green) at full ink is the one
	// reading the top edge may not make in trouble, so the ink is a *prop* the
	// parents already hold — not a test of what colour `--tone` happens to be,
	// which would be a style read in the frame loop.
	const comp = readFileSync(new URL("../comps/Serration.svelte", import.meta.url), "utf8");
	assert.match(comp, /export let safety = "ok"/);
	assert.match(
		comp,
		/safety === "ok" \? tint_stops\(tint_field/,
		"only the ok tone takes ink; warn/bad take none"
	);
	// both doors hand down the answer they already hold…
	for (const [file, edge] of [
		["../comps/Chrome.svelte", "w_mu"],
		["../comps/Machine.svelte", "edge_mu"],
	]) {
		const src = readFileSync(new URL(file, import.meta.url), "utf8");
		assert.match(
			src,
			new RegExp(`<Serration span=\\{${edge}\\} \\{safety\\} />`),
			`${file} does not pass its safety to the serration`
		);
	}
	// …and the room's tone switch is the component's safety, so the gate shows the
	// exemption instead of claiming it
	const room = readFileSync(new URL("../../apps/play/Gears.svelte", import.meta.url), "utf8");
	assert.match(room, /safety=\{s_tone\}/);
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
	// honest answer (a constant is a constant) — and it is loudest on a change.
	const flat = new Array(40).fill(0.8);
	assert.deepEqual(slopes(flat, 0.25), new Array(40).fill(0), "a plateau has no rate");
	assert.deepEqual(struck(flat, 0.25, K({ rate: 1 })), flat, "…and the strike adds nothing");
	// a step in the middle: the two teeth that straddle it see it; a plateau none
	const step = [...new Array(20).fill(0.2), ...new Array(20).fill(0.9)];
	const d = slopes(step, 0.25);
	assert.ok(d[19] > 0 && d[20] > 0, "the step's own teeth see the change");
	assert.equal(d[19], d[20], "and both see the same one");
	assert.equal(d[5], 0, "a tooth on the plateau sees nothing");
	assert.equal(d[35], 0);
	// **the sign is kept**: the strike swings both ways round the level's depth,
	// so a hit dips and a fade lifts — and a passage that changes nothing keeps
	// exactly the depth the level gave it
	const fall = [...new Array(20).fill(0.9), ...new Array(20).fill(0.2)];
	const up = struck(step, 0.25, K({ rate: 0.5 }));
	const down = struck(fall, 0.25, K({ rate: 0.5 }));
	assert.ok(up[20] > step[20], "a rise dips deeper than its level");
	assert.ok(down[20] < fall[20], "and a fall lifts toward the edge");
	assert.equal(up[35], step[35], "the plateau after a hit is untouched");
	// up is the resting line, never past it: the root may not leave the frame
	for (let i = 0; i < down.length; i++) assert.ok(down[i] >= 0, "never above the edge");
	for (let i = 0; i < up.length; i++) assert.ok(up[i] <= 1, "and never past the scale");
	// `rate: 0` is the level's own shape, byte for byte
	assert.deepEqual(struck(step, 0.25, K({ rate: 0 })), step);
	// a tooth's rate is per *second*, so the grain is the knob's: the same levels
	// at twice the grain are half the rate
	assert.ok(slopes(step, 0.25)[20] > slopes(step, 0.5)[20], "a coarser tooth spans more time");
});

test("the store is named the way this file imported it", () => {
	// **`bar$` is imported *as* `bar`**, so `$bar` and `get(bar)` are the two
	// ways this component may read it — a bare `get(bar$)` is a ReferenceError
	// at the first frame of the bend, in the play room, where it reads as
	// "bar$ is not defined in play" and nothing draws (owner, 2026-11-25).
	// The script is plain JS to Svelte's compiler, so nothing else catches it.
	const src = readFileSync(new URL("../comps/Serration.svelte", import.meta.url), "utf8");
	const rx = /\bbar\$/;
	const offenders = src
		.split("\n")
		.filter((line) => rx.test(line) && !/^\s*import\s/.test(line))
		.map((line) => line.trim());
	assert.deepEqual(offenders, [], "only the import names `bar$`; the script says `bar`");
	// …and it is read, not merely imported: both readers go through the alias
	assert.match(src, /get\(bar\)/, "the frame's clock reads the bar");
	assert.doesNotMatch(src, /get\(bar\$\)/);
});
