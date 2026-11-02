<script>
	/**
	 * **The serration** — the top edge's standing rent, and the one thing that
	 * says a sound is playing.
	 *
	 * Every door wears this: `Chrome.svelte` on a standalone app, `Machine.svelte`
	 * in the shell, the playground on `/play`. It is extracted for that reason
	 * (`docs/ui/chrome.md`, "The sound in the corner"): three hand-copies of a
	 * path are three different top edges the moment one of them is tuned, and the
	 * bend has to be the *same* bend in the room where its numbers are turned and
	 * in the lane where they ship.
	 *
	 * **The rack is this component's.** It owns the strip — `rack_h` at `span`
	 * module units, the pitch, tooth width and phase the gear meshes — because a
	 * path that changes every frame cannot be a prop. Flat, it is byte for byte
	 * the `d` `@utils/chrome::parts` solved before, so nothing about the gear's
	 * seat or the travel (`--slide`) moves.
	 *
	 * **The bend** (`@utils/serration`): while a sound plays, the root line
	 * follows that record's own envelope over a window of the clip, and the tips
	 * ride it — the tooth's height is untouched. One path, one `d` written a
	 * frame, so the stroke is a true 0.25 module units everywhere; the edge only
	 * ever dips down, in the tone it already wears (a crest of ink would be a
	 * second shape, and a hue would be safety, which a sound may not spend).
	 *
	 * The loop is per-frame **only while there is something to read** and while
	 * the bend is still settling: no peaks means the resting hairline and no
	 * animation at all, and under `prefers-reduced-motion` that audience gets the
	 * straight rack, not a slower bend (`docs/ui/chrome.md`).
	 */
	import { onDestroy } from "svelte";
	import { get } from "svelte/store";
	import { sound } from "@stores/sound";
	import { id_of, peaks_of } from "@stores/peaks";
	import {
		SWELL,
		bent_rack,
		follow,
		frame_clock,
		normalized,
		peak_of,
		reader,
		shaped,
		smoothed,
		struck,
		teeth_on_edge,
		tooth_levels,
		window_for,
	} from "@utils/serration";

	/** the edge's length, in module units — the rack is exactly this long, and
	 *  the clip's window is mapped across exactly it */
	export let span = 0;
	/** the bend's numbers — `SWELL`'s shipped set unless the room is turning it */
	export let knobs = SWELL;
	/** where the level comes from: `"sound"` (the shell's one element), `"idle"`
	 *  (nothing — the resting rack), `"envelope"` (the room's synthetic record,
	 *  so the bend can be watched with no sound at all) or `"peaks"` (a record
	 *  that exists, looped — the room's other fake level) */
	export let source = "sound";
	/** force the reduced-motion answer: `undefined` is the OS's, which is the
	 *  only honest default — the room toggles it to see that audience's edge */
	export let reduce = undefined;
	/** a face to read instead of the store's, when `source` is `"peaks"` */
	export let face = null;

	const clock = frame_clock();

	/** what the last frames cost, ms: the room prints these instead of claiming
	 *  a bent rack is cheap (`docs/ui/chrome.md`, "The playground") */
	export function cost() {
		return { mean: clock.mean, max: clock.max, n: clock.n, size: clock.size };
	}

	/** the one path — its `d` is written imperatively while the edge bends, so a
	 *  frame is a string and an attribute, not a component update */
	let strip = null;

	$: K = { ...SWELL, ...(knobs || {}) };
	/** the resting rack: the straight one, and the `d` every door has always had */
	$: rest = span > 0 ? bent_rack(span, null) : "";

	let os_reduce = false;
	$: still = reduce ?? os_reduce;
	if (typeof window !== "undefined" && window.matchMedia) {
		const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
		os_reduce = mq.matches;
		mq.addEventListener?.("change", (e) => (os_reduce = e.matches));
	}

	// ── the record ──

	/** the playing body's peaks, asked for once per record */
	let peaks = null;
	let peaks_for = null;
	$: rid = source === "sound" ? id_of($sound.src) : null;
	$: if (rid && rid !== peaks_for) {
		peaks_for = rid;
		peaks = null;
		peaks_of(rid).then((v) => {
			// a later record already replaced this ask
			if (peaks_for === rid) peaks = v;
		});
	}

	/** the room's synthetic record — two periods that never line up (~3.5s and
	 *  ~1.2s), so a ten-second window has a body to bend and not a sine wave */
	const envelope = (t) =>
		Math.max(
			0,
			Math.min(1, 0.5 + 0.3 * Math.sin(t / 0.55) + 0.2 * Math.sin(t / 0.19))
		);

	/** the room's play head over a record it is not playing, looping */
	let head = 0;

	/** The frame's window: a level reader, and the clip's second the edge starts
	 *  at — or `null` when there is nothing measured to bend, which is the
	 *  resting rack and no loop. The head sits `lead` in from the left, so the
	 *  edge leans on what is *coming*.
	 *
	 *  **The window is the teeth's** (`window_for`), so a wider edge shows more of
	 *  the record rather than the same stretch in finer pieces.
	 *
	 *  **And the head is a clock of this loop's own, not the element's.** The
	 *  shell writes `$sound.position` on the element's `timeupdate`, which lands
	 *  about four times a second — a quarter of a second per step is a whole
	 *  bucket of a real recording, so a window that jumped on it shifted the
	 *  entire edge sideways in steps while the synthetic record (read off the
	 *  frame clock) slid smoothly (owner's eye, 2026-11-02: *on a real record
	 *  there's jitter*). The store's number is the truth; this anchors to it
	 *  whenever it moves and counts the seconds in between, so the edge moves
	 *  the way the element actually plays. */
	let anchor = { pos: 0, at: 0 };
	function position_at(ms) {
		const s = get(sound);
		if (s.position !== anchor.pos) anchor = { pos: s.position, at: ms };
		const pos = anchor.pos + (s.playing ? (ms - anchor.at) / 1000 : 0);
		const secs = s.duration || 0;
		return secs > 0 ? Math.min(pos, secs) : pos;
	}

	function window_now(t, dt, ms) {
		const lead = Math.max(0, Math.min(1, Number(K.lead) || 0));
		const w = window_for(teeth_on_edge(span), K);
		if (source === "envelope") return { read: envelope, from: t - lead * w };
		if (source === "idle") return null;
		if (source === "peaks") {
			const secs = face?.secs || 0;
			head = secs > 0 ? (head + dt) % secs : 0;
			const read = reader(face?.peaks, secs);
			return read ? { read, from: head - lead * w } : null;
		}
		const s = get(sound);
		if (!s.playing || !s.src) return null;
		const secs = peaks?.secs || s.duration;
		const read = reader(peaks?.peaks, secs);
		return read ? { read, from: position_at(ms) - lead * w } : null;
	}

	/** the window as one level per tooth, then smoothed over a width **in teeth**
	 *  (`per_tooth` is the whole decision: how much of the clip a tooth shows),
	 *  and the strike blended in on top of it (`struck`: the level alone stands
	 *  still on a steady passage) */
	function levels_of(win) {
		const teeth = teeth_on_edge(span);
		const per = Math.max(0, Number(K.per_tooth) || 0);
		const levels = smoothed(tooth_levels(win.read, win.from, per, teeth), K.smooth_teeth);
		return struck(levels, per, K);
	}

	function draw(levels, depth) {
		if (!strip) return;
		strip.setAttribute(
			"d",
			levels ? bent_rack(span, normalized(levels), K, depth) : rest
		);
	}

	// ── the loop ──

	let raf = 0;
	let last = 0;
	/** is there a source to read (as opposed to a bend still settling) */
	let on = false;
	/** the meter's depth, `0..1` in the shaped curve's own units */
	let lvl = 0;
	let live = false;
	/** **the last shape a source gave**, held while the meter settles — a sound
	 *  that stops has not un-drawn the window, it has stopped feeding it: the
	 *  edge keeps the picture it had and flattens back over `settle` (owner's
	 *  report, 2026-11-02: *the serration doesn't settle over 2s after the sound
	 *  stops*) */
	let held = null;

	function frame(t) {
		raf = requestAnimationFrame(frame);
		const dt = last ? Math.min(0.1, (t - last) / 1000) : 1 / 60;
		last = t;
		const t0 = performance.now();
		const win = on && !still ? window_now(t / 1000, dt, t) : null;
		const levels = win ? levels_of(win) : null;
		if (levels) held = levels;
		// the depth is the window's loudest tooth, through the curve; the shape is
		// the record's, divided by its own peak (`normalized`) so the two recombine
		const want = levels ? shaped(peak_of(levels), K.curve) : 0;
		const rate = want > lvl ? K.attack : on ? K.release : K.settle;
		lvl = follow(lvl, want, dt, rate, rate);
		// a stopped sound keeps its last picture and flattens it (`settle`); a
		// reduced-motion audience gets the resting rack and nothing else
		const shape = levels ?? (still ? null : held);
		const show = !!shape && lvl > 0.004;
		draw(show ? shape : null, lvl);
		clock.push(performance.now() - t0);
		if (show !== live) live = show;
		// settled, and nothing asked for: stop paying for a frame nobody sees
		if (!on && !show) {
			lvl = 0;
			halt();
		}
	}

	$: want_run =
		!still &&
		(source === "envelope" ||
			(source === "peaks" && !!face) ||
			// a record's peaks that have not landed yet are a bend nobody can see:
			// one ask in flight is not a reason to spin a loop that draws nothing
			(source === "sound" && $sound.playing && !!$sound.src && !!peaks));
	$: control(want_run, still);

	/** One place decides whether a frame is owed. */
	function control(want, reduced) {
		on = want;
		if (reduced) {
			// the straight edge draws no frames at all, so the room must not read a
			// stale cost from the last sound it saw
			clock.clear();
			halt();
		} else if (on || lvl > 0.004) start();
	}

	function start() {
		if (!raf) {
			last = 0;
			raf = requestAnimationFrame(frame);
		}
	}

	/** back to the resting rack at once — reduced motion is the hairline, not a
	 *  bend that happens to be small, and a stopped source's tail is the meter's
	 *  own (it settles), not this */
	function halt() {
		if (raf) cancelAnimationFrame(raf);
		raf = 0;
		last = 0;
		lvl = 0;
		held = null;
		live = false;
		draw(null, 0);
	}

	onDestroy(() => {
		if (raf) cancelAnimationFrame(raf);
		raf = 0;
	});
</script>

<!-- One path, and the bend is inside its `d`: the teeth's travel carries it
     along, and a tooth is always the same tooth — the root moves, the tips ride
     with it. -->
<g class="serration" class:live>
	<path class="strip" d={rest} bind:this={strip} />
</g>

<style>
	/* The serration carries safety: warn/bad are the household's alarm colours,
	   and ok is themed to the app's own hue — so the colour along the top edge is
	   the colour you're in when all is well, and the one thing that overrides it
	   is trouble. A playing sound may not touch it (see the header). */
	.serration {
		fill: var(--tone);
		fill-opacity: 0.2;
		stroke: var(--tone);
		/* the parents scale this drawing, so the line's weight is stated here —
		   0.25 module units, the width every rack in the machine wears. The bend
		   is geometry, not a scale, so this stays true everywhere along it. */
		stroke-width: 0.25;
		transform: translateX(calc(var(--slide, 0) * 1px));
		will-change: transform;
	}
	@media (prefers-reduced-motion: reduce) {
		.serration {
			will-change: auto;
		}
	}
</style>
