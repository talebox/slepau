/**
 * **The drawing clock**, pinned where there is no browser to watch.
 *
 * `ink_at` is what turns a sound's sample (`{position, sampled_at, playing}`)
 * into the fraction of its face that is played, at the instant a frame asks —
 * the one arithmetic behind the strip's clip and the dial's arc
 * (`@comps/Waveform`). What a cell can hold and an eye cannot: that the ink
 * advances *linearly* between samples, that it never leaves `0..1`, that a
 * paused sound costs nothing, that a rate other than 1 is honoured, and — the
 * whole trick — that a sample arriving a little late **re-anchors without
 * making the ink go backwards**. Every cell runs on a fixed clock: no sleeps.
 */
import test from "node:test";
import assert from "node:assert/strict";

import { INK_SEEK_S, INK_TAU_MS, ink_at } from "./ink.js";

/** one sound: 100 s long, ten seconds in, sampled at t=1000 ms */
const sample = (over = {}) => ({ position: 10, secs: 100, playing: true, sampled_at: 1000, ...over });

const near = (a, b, eps = 1e-9) => Math.abs(a - b) <= eps;
const drawn = (frac, at, position = 10) => ({ frac, at, position, sampled_at: 1000, playing: true, secs: 100 });

test("linear advance: a frame is where the sample plus the time since it is", () => {
	// the first frame has nothing to carry: the sample's own line *is* the answer
	assert.equal(ink_at(sample(), 1000).frac, 0.1, "ten seconds into a hundred");
	assert.ok(near(ink_at(sample(), 1500).frac, 0.105), "half a second later");
	// …and every frame after it advances at the same rate, from its own answer
	let was = ink_at(sample(), 1000);
	assert.equal(was.frac, 0.1);
	was = ink_at(sample(), 1250, was);
	assert.ok(near(was.frac, 0.1025), `a quarter second (${was.frac})`);
	was = ink_at(sample(), 2000, was);
	assert.ok(near(was.frac, 0.11), "a whole second of playback, one whole second of ink");
	was = ink_at(sample(), 3250, was);
	assert.ok(near(was.frac, 0.1225), `two and a quarter seconds (${was.frac})`);
	// the clock is continuous: many small frames land where one big hop does
	let fine = ink_at(sample(), 1000);
	for (let at = 1016; at <= 3240; at += 16) fine = ink_at(sample(), at, fine);
	assert.ok(near(fine.frac, 0.1 + 2.24 / 100), `sixty frames, same second (${fine.frac})`);
});

test("clamp at both ends: the ink never leaves the face", () => {
	assert.equal(ink_at(sample({ position: 0 }), 1000).frac, 0, "the start is the start");
	assert.equal(ink_at(sample({ position: -5 }), 1000).frac, 0, "a negative second is not before the start");
	assert.equal(ink_at(sample({ position: 500 }), 5000).frac, 1, "past the end is the end");
	// a carried clock is clamped too: a long gap in frames cannot overshoot
	const was = drawn(0.995, 1000);
	assert.equal(ink_at(sample({ position: 99.4 }), 999_000, was).frac, 1);
});

test("no advance when paused: a paused sample is a number, not a clock", () => {
	const paused = sample({ playing: false, position: 42 });
	assert.equal(ink_at(paused, 1000).frac, 0.42);
	assert.equal(ink_at(paused, 60_000).frac, 0.42, "a minute later it is the same second");
	assert.equal(ink_at(paused, 9_000_000).frac, 0.42);
	// …and carrying a playing answer into a *jump* is still a cut: a position far
	// from the clock's line is a seek, and a seek shows where the hand put the head
	const running = ink_at(sample(), 2000);
	assert.equal(ink_at(paused, 2000, running).frac, 0.42, "a jump past the threshold is a cut, pause or not");
	// a pause is a hold, not a head start: the next playing frame does not leap
	// forward by the length of the pause
	const held = ink_at(paused, 2000, running);
	const resumed = ink_at(sample({ position: 42, sampled_at: 62_000 }), 62_000, held);
	assert.equal(resumed.frac, 0.42);
});

test("a pause from a screen holds the line it drew: the ink never falls back to a beat", () => {
	// **the owner's cast bug** (2026-11-25): *the cursor jumps back then forward
	// again*. A screen's row is a beat — while it plays, this page's ink runs past
	// the beat's number — so the beat that says *paused* is behind the drawing.
	const beat = sample({ position: 42, sampled_at: 1000 });
	let was = ink_at(beat, 1000);
	assert.ok(near(was.frac, 0.42));
	was = ink_at(beat, 1800, was);
	assert.ok(near(was.frac, 0.428), `0.8 s of playback drawn (${was.frac})`);
	// the pause lands with a position a beat old (42.0): the head must not move
	const paused = sample({ position: 42, playing: false, sampled_at: 1800 });
	const held = ink_at(paused, 1800, was);
	assert.ok(near(held.frac, 0.428), `held where it was drawn (${held.frac})`);
	// …and it stays held while the same paused number repeats: a stopped element
	// keeps saying one number, and the face must stop where the person pressed
	const later = ink_at(sample({ position: 42, playing: false, sampled_at: 2900 }), 2900, held);
	assert.ok(near(later.frac, 0.428), `still held (${later.frac})`);
	// the second beat of the pause lands *ahead of the number* it replaces and
	// still *behind* the drawn line: the ink keeps its own line, it does not step
	// down to the beat (this is the half the owner saw as *then forward again*)
	const echo = ink_at(sample({ position: 42.4, playing: false, sampled_at: 3000 }), 3000, later);
	assert.ok(near(echo.frac, 0.428), `held, not stepped to 0.424 (${echo.frac})`);
	// …a number that really moved ahead — a hand dragging — is taken at once, since
	// a paused face draws no frames to glide over
	const ahead = ink_at(sample({ position: 50, playing: false, sampled_at: 3100 }), 3100, echo);
	assert.equal(ahead.frac, 0.5, "a drag forwards moves the head at once");
	// …and a paused number that went *backwards* is a scrub too: shown as it is
	const scrub = ink_at(sample({ position: 30, playing: false, sampled_at: 3200 }), 3200, ahead);
	assert.equal(scrub.frac, 0.3, "a hand that drags the head back sees it go back");
});

test("the row that says *paused* is a word and a number of two ages — the flip holds", () => {
	// **the measured cast pause** (2026-11-25, the owner's bar, 297 frames at 40 ms):
	// the page had drawn 127.41 s of a 281 s record when he pressed pause, and the row
	// that said *paused* carried 122.07 s — the screen's **last written sample**, five
	// seconds older than the act the box merged onto it. The head fell the whole 5.35 s
	// for one publish, and the screen's own echo (127.25 s, fresh) brought it back 40 ms
	// later: the *back then forward again* he reported, from a number that was never a
	// hand on the head. A pause is a word; the clock beside it is older than the word.
	const secs = 281;
	let was = ink_at({ position: 122.07, secs, playing: true, sampled_at: 1000 }, 6340);
	assert.ok(near(was.frac, (122.07 + 5.34) / secs), `the line runs past the sample (${was.frac})`);
	// the flip lands carrying that same old number: the drawing keeps its line
	const flip = ink_at({ position: 122.07, secs, playing: false, sampled_at: 6340 }, 6340, was);
	assert.ok(near(flip.frac, was.frac), `held, not dropped to ${122.07 / secs} (${flip.frac})`);
	// …and the echo, a fresh number a fifth of a second behind the drawn line, leaves it
	// alone too: the line is the page's, and a paused face never steps down to a sample
	const echo = ink_at({ position: 127.25, secs, playing: false, sampled_at: 6380 }, 6380, flip);
	assert.ok(near(echo.frac, was.frac), `still the line it drew (${echo.frac})`);
	// but a hand that drags the head back *after* the flip is still a scrub: the pause
	// rule is about the one sample the word flipped on, never about paused samples
	const scrub = ink_at({ position: 100, secs, playing: false, sampled_at: 6440 }, 6440, echo);
	assert.equal(scrub.frac, 100 / secs, "a paused drag follows the finger");
});

test("no advance past secs: a sample at its own end is the end", () => {
	const done = sample({ position: 100 });
	assert.equal(ink_at(done, 1000).frac, 1);
	assert.equal(ink_at(done, 1000 + 60_000).frac, 1, "a finished face does not run off it");
	const was = drawn(0.99, 1000, 99);
	assert.equal(ink_at(done, 1000 + 60_000, was).frac, 1);
});

test("a rate other than 1: the ink runs at the speed the media does", () => {
	assert.equal(ink_at(sample({ rate: 2 }), 1000).frac, 0.1, "the sample's own second is the same");
	assert.ok(near(ink_at(sample({ rate: 2 }), 2000).frac, 0.12), "two seconds of media per second");
	assert.ok(near(ink_at(sample({ rate: 0.5 }), 2000).frac, 0.105), "and half of it at half speed");
	// a rate nobody could play at (0, negative, NaN) is 1, never a frozen face
	for (const rate of [0, -2, NaN, null, undefined]) {
		assert.ok(near(ink_at(sample({ rate }), 2000).frac, 0.11), `rate ${rate} plays at 1`);
	}
	// the carried clock honours it too
	const was = ink_at(sample({ rate: 2 }), 1000);
	assert.ok(near(ink_at(sample({ rate: 2 }), 1500, was).frac, 0.11), "half a second at 2× is a second of ink");
});

test("a late sample re-anchors without a jump or a jitter: the ink never goes backwards", () => {
	// the element's own event trails it: at t=2000 the clock is at 11.0 s and the
	// sample says 10.9 s (100 ms of event latency). Painted straight from the
	// sample the ink would step back a tenth of a second — once a second, the
	// jerk this clock exists to remove.
	const at_2000 = ink_at(sample(), 2000);
	assert.ok(near(at_2000.frac, 0.11));
	const late = sample({ position: 10.9, sampled_at: 2000 });
	const re_anchored = ink_at(late, 2000, at_2000);
	assert.ok(
		re_anchored.frac >= at_2000.frac - 1e-12,
		`the ink held its ground (${re_anchored.frac} ≥ ${at_2000.frac}) rather than stepping back to 0.109`,
	);
	// the clock keeps running at rate while the sample is behind: every frame is
	// further along, never back, and at the media's own pace
	let was = re_anchored;
	let last = was.frac;
	for (let at = 2000 + 16; at <= 2500; at += 16) {
		was = ink_at(late, at, was);
		assert.ok(was.frac >= last, `frame ${at} did not rewind (${was.frac} < ${last})`);
		last = was.frac;
	}
	assert.ok(near(last, 0.11 + 0.496 / 100), `it ran on from where it was (${last})`);
	// a sample that is *ahead* pulls the clock forwards, but by a nudge per frame
	// and not in one jump — and the gap closes in about INK_TAU_MS
	const ahead = sample({ position: 11.625, sampled_at: 2500 });
	const pulled = ink_at(ahead, 2500, was);
	assert.ok(pulled.frac > last, "an ahead sample brings the ink forwards");
	assert.ok(pulled.frac < 0.11625, `…without jumping to the sample (${pulled.frac})`);
	assert.ok(pulled.frac - last < 0.005, "…and by a frame's worth, not the whole gap");
	let settle = pulled;
	let frames = 0;
	while (settle.frac < 0.11625 - 1e-4 && frames < 200) {
		settle = ink_at(ahead, 2500 + 16 * ++frames, settle);
	}
	assert.ok(frames > 0 && frames * 16 < INK_TAU_MS * 4, `the gap closed in ${frames} frames`);
	// …and never past the sample's own line while closing it
	assert.ok(settle.frac <= 0.11625 + 1e-9);
});

test("a scrub is a cut, not a jitter: a press shows where it put the head", () => {
	const was = ink_at(sample(), 2000);
	assert.ok(near(was.frac, 0.11));
	// backwards, by far more than a sample's jitter
	const back = ink_at(sample({ position: 1, sampled_at: 2000 }), 2000, was);
	assert.equal(back.frac, 0.01, "the ink goes to the head the hand dragged");
	// forwards likewise
	const fwd = ink_at(sample({ position: 50, sampled_at: 2000 }), 2000, was);
	assert.equal(fwd.frac, 0.5);
	// the threshold is tens of milliseconds' league, not a second
	assert.ok(INK_SEEK_S > 0 && INK_SEEK_S < 1, `a threshold between a jitter and a scrub (${INK_SEEK_S})`);
	// a disagreement just inside it is absorbed, not cut: the ink keeps the
	// clock's line instead of stepping back to the sample's
	const nudge = ink_at(sample({ position: 10.6, sampled_at: 2000 }), 2000, was);
	assert.ok(near(nudge.frac, was.frac), `absorbed, not stepped back to 0.106 (${nudge.frac})`);
});

test("a track change is a new line, never a carried one", () => {
	// **the owner's second report** (2026-11-29, rilti's own player, on a phone):
	// *it had moved to a second, different song after pressing next and the scrubber
	// kept current position (at least the animation did)*. `@stores/sound::play`
	// writes a new record as **one state**: its item out of `EMPTY`, so `position: 0`
	// *and* `playing: false` (`stores/sound.js:777`, `:121`), with the length
	// `measured` already knows for it (`stores/sound.js:782`). The element's `play`
	// lands a beat later, so the sample at the change is a **paused 0:00 of another
	// span** — and "a pause is a hold, never a rewind" then held the previous
	// record's head across it, and went on holding it forever: the seek test asks
	// two samples of *one* run, and the next run's own samples agreed with each
	// other. The number reset (`Bar.svelte:229` reads `$sound.position`, the bar's
	// `data-position` read 0); the ink did not — exactly what he saw.
	const a = { position: 100, secs: 240, playing: true, sampled_at: 1000 };
	let was = ink_at(a, 1000);
	was = ink_at(a, 2000, was);
	assert.ok(near(was.frac, 101 / 240), `a second of the first record drawn (${was.frac})`);
	// the press: the second record's 0:00, one frame before its element says *play*
	const flip = ink_at({ position: 0, secs: 200, playing: false, sampled_at: 2000 }, 2000, was);
	assert.equal(flip.frac, 0, `the new record's head is its own 0:00, not 84 s in (${flip.frac})`);
	// …the body starts, and the ink is on the new record rather than the old head
	const going = ink_at({ position: 0.06, secs: 200, playing: true, sampled_at: 2040 }, 2040, flip);
	assert.ok(going.frac < 0.01, `the ink is on the new record (${going.frac})`);
	// …and it runs on from there, at the phone's own pace
	const later = ink_at({ position: 1.06, secs: 200, playing: true, sampled_at: 3000 }, 3000, going);
	assert.ok(Math.abs(later.frac * 200 - 1.06) < 0.05, `a second of the new record, not 85 of them (${later.frac * 200} s)`);
	// **a length refined for the *same* record is not a track change** — a peaks
	// payload landing mid-playback re-numbers `secs` (`apps/rilti/Bar.svelte:564`),
	// and the still-late sample that comes with it must not step the ink back to it
	const running = ink_at({ position: 10, secs: 200, playing: true, sampled_at: 1000 }, 3000);
	const refined = ink_at({ position: 11.6, secs: 199.5, playing: true, sampled_at: 3000 }, 3000, running);
	assert.ok(near(refined.frac, running.frac), `a refined length is not a seek (${refined.frac})`);
});

test("a sample nobody anchored does not tick, and a face with no length is empty", () => {
	// `sampled_at: 0` is an intent (a hand's seek), not a clock
	assert.equal(ink_at(sample({ position: 3, sampled_at: 0 }), 50_000).frac, 0.03);
	assert.equal(ink_at(sample({ secs: 0 }), 1000).frac, 0, "no length, no ink");
	assert.equal(ink_at(sample({ secs: NaN }), 1000).frac, 0);
	assert.equal(ink_at(null, 1000).frac, 0);
	assert.equal(ink_at(undefined, 1000).frac, 0);
});
