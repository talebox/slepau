<script context="module">
	// SVG ids (`clipPath`, `mask`) are document-global, so every instance of
	// this component needs its own: two strips on one page must not share a clip.
	let n = 0;
</script>

<!--
	**Waveform** — a sound's face, drawn from its numbers.

	Kurji hands out the buckets and this draws them (`@utils/peaks` has every
	number; this file has the pixels), which is the whole point of the change:
	one artifact — the recording's own shape — for every width, every screen and
	both themes. It is SVG in `currentColor`, so a note's strip on a light page
	and the viewer's ring on the black stage are the same drawing in the ink
	around them, and there is no PNG to go stale, be re-decoded per width, or be
	the wrong colour after a palette change.

	**Two poses, one shape.** `strip` is the chat/note/tile face: the sound as
	**one line going up and down** about the middle of whatever box the layout
	gives it — a single stroked polyline, so there is no fill and no comb of
	column strokes. `ring` is the viewer's: the same buckets as the same line
	round a circle, from 12 o'clock clockwise, the way a hand reads a dial —
	with the play button in the hollow (`slot="centre"`; a transport is the
	caller's, not this drawing's).

	**What is cheap.** The path is derived from `peaks` alone, so it is built
	once per payload — a five-second voice note is its own 200 buckets, folded to
	the box's columns (or the box's points, for the ring) and then never touched
	again, **except across the short morph between two payloads**
	(`@utils/peaks::blend`, one path rebuild per frame for `MORPH_MS`): that is the
	one place a face may change shape without being a new face. **The played
	portion is never a path and never a layout:** both poses are **one dash on a
	mask** — the strip's window is a dash across its band, the dial's arc a dash
	round its rim, and the dash's offset is the fraction — the strip's head is two
	x numbers and the dial's one rotation, and nothing is laid out per frame.

	**Why a mask and not a clip** (measured, 2026-11-25): a `clipPath`'s edge is
	rounded to whole device pixels, so a clipped window can only move a column at
	a time — on the bar's strip the bright/dim boundary stood still for seven
	frames and then jumped a pixel, while the dial's sweep moved every frame. A
	mask is *painted*: its cut is antialiased and lands wherever the fraction
	says (`docs/ui/rilti.md` §12.19).

	**A face follows a drawing clock.** `position` is the shell's fact
	(`@stores/sound`, or a room row's sample) and arrives about once a second;
	`@utils/ink` turns it into the fraction to draw **at the frame's own
	instant**, so the played ink runs continuously while the sound plays instead
	of jumping a second at a time. The clock is derived and disposable: it never
	writes a position back, and the sample's instant is always this page's clock
	(`apps/talebox/cue.js::seen_at` turns a room row's age into one before a
	screen's row is ever drawn — `docs/vidni.md` §6). A sound that is not
	playing costs **no frames at all**.

	**A change of record is a morph, not a blink.** The old series is still in
	hand when the new one lands (`@stores/peaks` keeps every answer for the page
	session, and a queue warms the next record before the swap), so the `null`
	between two payloads is **held** for `HOLD_MS` — the face on the glass — and the
	next payload is drawn from it to itself over `MORPH_MS`: the owner's *"peaks
	animate between one value and another"*. A record that really has no numbers is
	still the flat hairline, once the hold has run out.

	**It arrives and leaves as ink, not as a pop** (`@utils/dip`): the drawing
	fades up where it is created, and the box a caller gave it fades out where
	the caller takes it away — Svelte 4 cannot play an outro for a destroyed
	component, so the out lives at the host (`SoundPill`, `Player`,
	`VidniTransport`, `Screens`) and the in lives here. `prefers-reduced-motion`
	cuts both, and **never the played ink**: the advance is the sound's data, not
	an entrance.

	**A face with no numbers is still a face.** `peaks = null` — a cold build, a
	`404`, a store that has not answered — folds to zeroes and draws a flat
	hairline on the midline. A sound whose peaks are missing is a transport, and
	taking the one control it still has (play) because a picture was not ready
	would be a worse bug than the silence. And the floor is not optional: a
	*quiet* recording draws a hairline too, never a void — a blank strip must
	mean "the face has not landed", not "this sound is silent".

	**The hook the pixel lane reads**: `data-played` rides the scrub region
	(`data-scrub`) in both poses — the fraction the ink is drawn at, six
	decimals. On the strip it is on the `<svg>`; on the ring the scrub region is
	the grip `<g>`, so it is there. Two reads 300 ms apart while playing differ
	without `@stores/sound` having moved.
-->
<script>
	import { createEventDispatcher } from "svelte";
	import { onDestroy, onMount } from "svelte";
	import {
		blend,
		columns_used,
		fold,
		ring_path,
		ring_points,
		ring_used,
		strip_columns,
		strip_path,
		turn_at,
	} from "@utils/peaks";
	import { dip, still } from "@utils/dip";
	import { ink_at } from "@utils/ink";

	/** The buckets (`Uint8Array`, sqrt-scaled peaks) — or `null` for none yet. */
	export let peaks = null;
	/** The length the buckets were built at, in seconds (the payload's own). */
	export let secs = 0;
	/** The shell's head, in seconds — a *sample*, `@utils/ink`'s fact. */
	export let position = 0;
	/** Playing — the caller's fact (`@stores/sound`'s element, or a room row's
	 *  own state). It is what the drawing clock reads to know whether the ink
	 *  may advance at all: a paused sample is a number, so a paused face costs
	 *  no frames. */
	export let playing = false;
	/** `"strip"` (the wave) or `"ring"` (the dial). */
	export let pose = "strip";
	/** An optional ink; `null` is `currentColor`, which follows the theme. */
	export let ink = null;
	/** **Can this face be pressed?** — `false` draws the peaks, the head and the
	 *  playing clock and takes no press at all: a row this hand cannot act on owes a
	 *  person a picture of the second, never a control that would ask for nothing
	 *  (the owner: *"you can remove the inert scrubber on detached rows but keep the
	 *  peaks and position of current track on that detached row"*). The affordances
	 *  go with the handler — no pointer cursor, no refused touch, and no focus stop
	 *  for a slider a keyboard cannot move. */
	export let seekable = true;

	/** **The strip draws in the caller's pixels.** The box is measured — width
	 *  and height — and the strip's `viewBox` *is* that box, so one unit is one
	 *  CSS pixel: `stroke-width: 1.5` is a hairline, a translation is a
	 *  translation, and nothing in this pose needs `vector-effect`. It used to be
	 *  a stretched 40-unit band (`preserveAspectRatio="none"`), and every
	 *  geometry bug this drawing has had came out of that one convenience: a
	 *  stroke exempted from the stretch, a head whose weight depended on the
	 *  box, an x-scale that moved with the device ratio, a band height that was
	 *  nobody's box. The *dial* keeps its own fixed units (a dial is a shape, not
	 *  a band — `R`/`IN` are the drawing).
	 *
	 *  `W` is the column count, which is why it is measured rather than fixed:
	 *  one column per two **device pixels** (`@utils/peaks::columns_for`), and
	 *  never more columns than the payload has buckets
	 *  (`@utils/peaks::columns_used`) — a staircase of repeated buckets is not
	 *  detail, it is a lie about the data's resolution. A phone therefore draws
	 *  the recording's own 200..2000 buckets instead of folding them into 240
	 *  sticks, and a 4K desk stops at 800. The columns are spread across the box,
	 *  so their pitch is two device pixels and their coordinates are pixels. */
	let box_w = 0;
	let box_h = 0;
	let box_dpr = 1;
	/** the strip's column count — the box's ask, capped by the payload */
	let W = 120;
	/** the strip's own box, in pixels: the drawing's units. Unmeasured is the
	 *  floor (a small strip), which is a drawing, not a wait. */
	let view_w = 120;
	let view_h = 40;
	$: view_w = box_w > 0 ? box_w : 120;
	$: view_h = box_h > 0 ? box_h : 40;
	/** one column's width, in those units */
	let step = 1;
	$: step = W > 0 ? view_w / W : 1;	/** The ring's loudest radius, its silent (floor) radius, and its bucket
	 *  count. The floor is most of the radius on purpose: a dial is a *rim* —
	 *  the owner's sketch is a serrated circle with a wide hollow, not a
	 *  doughnut — so the sound has about a quarter of the radius to move in and
	 *  the middle is left to the transport. */
	const R = 90;
	const IN = 64;
	const BAND = (R + IN) / 2;
	/** The dial's sweep: the band's circle, as a length. One dash of this is
	 *  the whole rim, so the played arc is its offset — no path, ever. */
	const SPAN = 2 * Math.PI * BAND;
	/** the dial's point count, measured the same way (per rim, not per width),
	 *  and capped by the payload the same way */
	let RING_N = 180;
	/** Room outside `R` for the head's tick and a hair of breathing space. */
	const PAD = 8;

	const id = ++n;
	/** the strip's window: one dash on a mask (see the markup's own note) */
	const window = `wf-window-${id}`;
	const sweep = `wf-sweep-${id}`;
	const tint = `wf-tint-${id}`;

	/** **The line's colour is its level** (the owner, 2026-11-01): the highest
	 *  peaks a slight yellow-red, the calm a blue. Height *is* amplitude in both
	 *  poses, so this is one gradient per drawing and no per-bucket work: down
	 *  the strip's band for the wave, out along the dial's radius for the ring.
	 *
	 *  **Where the ramp starts is the whole design.** A mastered track lives at
	 *  0.6–0.9 of its own range, so a ramp from the floor paints the shape red
	 *  (*too much red*), and a ramp squeezed into the top 20% leaves it blue
	 *  (*barely any red*) — the owner read both back, 2026-11-01. The blue
	 *  therefore holds the bottom of the range and gives way *across the middle*
	 *  where the sound actually lives: the body arrives between the two hues and
	 *  only the peaks go warm. */
	const LOUD = "oklch(0.70 0.16 62)";
	const QUIET = "oklch(0.60 0.13 252)";
	/** the level where the blue lets go, as a fraction of the range */
	const RAMP = 0.45;

	const dispatch = createEventDispatcher();

	/** the svg: every gesture is measured in its box */
	let box_el;
	/** the pointer that is scrubbing, if any */
	let grip = null;

	/**
	 * **How fine this drawing is, taken from the box it is drawn in.** One column
	 * per two device pixels for the strip, one point per two of the dial's rim —
	 * the numbers the screen can actually show — and never more than the payload
	 * has buckets (`columns_used` / `ring_used`): the same recording in a 300px
	 * pill and on a 900px card looks equally dense, because neither draws more
	 * columns than the data knows. Measured, not guessed: the count belongs to
	 * the box and to the payload, not to the component. A box nobody has
	 * measured yet is the floor, which is a drawing, not a wait.
	 */
	function measure() {
		const box = box_el?.getBoundingClientRect?.();
		if (!(box?.width > 0)) return;
		box_w = box.width;
		box_h = box.height;
		box_dpr = globalThis.devicePixelRatio ?? 1;
	}

	// Recomputed when the box or the payload changes: a face that arrives after
	// the first paint is drawn at the resolution its own numbers allow
	$: W = columns_used(box_w, box_dpr, peaks?.length ?? 0);
	$: RING_N = ring_used(box_w, box_dpr, peaks?.length ?? 0);

	let watcher = null;
	onMount(() => {
		measure();
		paint(Date.now());
		if (typeof ResizeObserver === "undefined") return;
		watcher = new ResizeObserver(measure);
		if (box_el) watcher.observe(box_el);
	});
	onDestroy(() => {
		halt();
		morph_stop();
		if (hold_timer) clearTimeout(hold_timer);
		watcher?.disconnect();
	});

	// ── one record's face becomes the next ─────────────────────────────────
	//
	// **A new payload is drawn, not swapped** (the owner, 2026-12-06: *"example
	// peaks animate between one value and another"*): an item change hands this
	// face the next record's buckets while the last ones are still in hand —
	// `@stores/peaks` keeps every answer for the page session, and a queue warms
	// the record it is about to play (`@stores/queue`'s warm: bytes through a
	// detached `Audio`, plus `peaks_of`), so the shape lerps from one series to
	// the other instead of clearing to a hairline and growing again. Both are
	// resampled to the incoming drawing's column count, so two payloads of
	// different lengths morph whole, never a truncated head
	// (`common/utils/peaks.js:113` — the rule is `blend`'s own doc).
	//
	// **This is not the drawing clock** (`@utils/ink`): that moves the head and
	// rebuilds no path, and it has no reduced-motion gate — the advance *is* the
	// sound. This is a one-shot on the payload, over inside `MORPH_MS` before a
	// track's first second is up, and `prefers-reduced-motion` cuts it like every
	// other entrance (`@utils/dip::still`). A *first* face is still the rise's
	// (`class:risen` below): the morph is a change, not an arrival.
	const MORPH_MS = 380;
	/** **how long a face without a record keeps its last shape**, ms. An item change
	 *  reaches this drawing as a `null` between two payloads (every caller clears its
	 *  face while `@stores/peaks` answers the next record), and the morph needs the
	 *  old shape when the new one lands — so the shape is **held** across the gap,
	 *  not dropped and re-grown. Long enough for the cache's own answer (a queue
	 *  warms the next record before the swap); short enough that a record that really
	 *  has no face is the honest hairline before a person reads the silence as a
	 *  shape. */
	const HOLD_MS = 1200;
	/** the payload the prop last carried — an identity change is a new face */
	let seen_peaks = null;
	/** the face still on the glass while the prop is empty (`null` once the hold ends) */
	let held = null;
	let hold_timer = 0;
	/** the series the morph is leaving; `null` when none is running */
	let morph_from = null;
	/** its progress, eased — 1 is the resting face */
	let morph_t = 1;
	let morphing = false;
	let morph_start = 0;
	let morph_raf = 0;
	/** the house's ease (`@utils/dip`'s own curve), so the morph and every dip
	 *  land on the same deceleration */
	const ease = (t) => 1 - (1 - t) ** 3;

	function morph_tick() {
		try {
			morph_t = ease(Math.min(1, (Date.now() - morph_start) / MORPH_MS));
			if (morph_t >= 1) {
				// **the last frame is the resting face itself**: `drew`/`rang` below
				// read `peaks` from here on, which is exactly the blend's `t = 1`
				morphing = false;
				morph_from = null;
			}
		} catch (e) {
			// **a one-shot that throws has one resting state**: cut to the face it was
			// morphing to, never leave `morphing` true and the loop running. The ink
			// frame below (`:411`) is the continuous half of this rule; the re-arm is
			// the `finally`'s, `Machine.svelte:433`'s shape.
			morph_t = 1;
			morphing = false;
			morph_from = null;
			console.error("the waveform's morph threw; cut to the resting face", e);
		} finally {
			morph_raf = morphing ? requestAnimationFrame(morph_tick) : 0;
		}
	}
	function morph_stop() {
		if (morph_raf) cancelAnimationFrame(morph_raf);
		morph_raf = 0;
		morphing = false;
		morph_from = null;
		morph_t = 1;
	}
	/** a new face, drawn from whatever is on the glass — never a cut, and never a
	 *  morph under `prefers-reduced-motion` (that audience gets the swap) */
	function morph_begin(from) {
		morph_stop();
		// no frame loop, no morph: the swap is the answer where a clock cannot run
		if (!from || still() || typeof requestAnimationFrame !== "function") return;
		morph_from = from;
		morph_t = 0;
		morphing = true;
		morph_start = Date.now();
		morph_raf = requestAnimationFrame(morph_tick);
	}
	// **a payload's identity is the change**: the store answers the same object
	// for the same record for the page session, so one item rendered twice is not
	// a morph, and the next record is
	$: if (peaks !== seen_peaks) {
		const was = seen_peaks;
		seen_peaks = peaks;
		if (hold_timer) clearTimeout(hold_timer);
		hold_timer = 0;
		if (peaks) {
			// the new face: from the shape held across the gap, else the one just left
			const from = held ?? was;
			held = null;
			if (from && from !== peaks) morph_begin(from);
			else morph_stop();
		} else if (was) {
			// **the face was taken away**: hold it while the next record's ask is out,
			// then fall back to the hairline — `null` is still an answer, and a record
			// with no numbers is still a face, just a flat one
			held = was;
			morph_stop();
			hold_timer = setTimeout(() => {
				hold_timer = 0;
				if (!seen_peaks) held = null;
			}, HOLD_MS);
		} else morph_stop();
	}

	// **The shape: from the buckets only** — built once per payload and once per
	// frame of the short morph between two of them, never on the drawing clock.
	// **the columns are the box's**, so the drawing's units and the caller's pixels
	// are the same thing: one column per two device pixels, spread across the width.
	// `drew`/`rang` are the payload itself at rest, the held face while the next one
	// is asked for, and `blend`'s answer while a morph runs (the strip and the dial
	// ask at their own resolutions).
	$: drew = morphing ? blend(morph_from, peaks, morph_t, W) : (peaks ?? held);
	$: rang = morphing ? blend(morph_from, peaks, morph_t, RING_N) : (peaks ?? held);
	$: columns = strip_columns(drew, W, view_h).map(({ x, y }) => ({ x: x * step, y }));
	$: strip_d = strip_path(columns);
	$: band_d = ring_path(ring_points(fold(rang, RING_N), R, IN));

	// ── the drawing clock ─────────────────────────────────────────────────
	//
	// **Where the ink is, at the frame's instant** (`@utils/ink`): the fact is
	// `position` (a sample, about once a second) and the motion is this clock,
	// derived and never written back. Every pose reads the one fraction: the
	// strip's clip, the dial's sweep and both heads. Nothing here rebuilds a
	// path — `strip_d`/`band_d` belong to `peaks` and the box (and to the one-shot
	// morph above), never to this clock.

	/** the page instant this face last saw the fact move, ms */
	let sampled_at = 0;
	/** the sample as `@utils/ink` reads it */
	let sample = { position: 0, secs: 0, playing: false, sampled_at: 0 };
	/** the drawing clock's last answer — what the next frame carries */
	let clock = null;
	/** the fraction the ink is drawn at: `data-played`, and every pose's transform */
	let played = 0;

	let seen_position = null;
	let seen_secs = null;
	let seen_playing = null;
	// **The sample's instant is this page's own clock** (`docs/vidni.md` §6) —
	// the moment this face saw `position` change. It is never a writer's stamp
	// and never a subtraction of two machines' clocks: the shell's element
	// reports its own `currentTime`, and a room's row reaches a caller through
	// `cue.js::seen_at` (an age turned into a page instant) before it is drawn.
	// A sample is therefore late by zero by construction.
	$: if (position !== seen_position || secs !== seen_secs) {
		seen_position = position;
		seen_secs = secs;
		sampled_at = Date.now();
	}
	// a play/pause is a sample too: the element's second is *now*, not when it
	// last moved — a sound resumed an hour after its pause must not leap forward
	$: if (playing !== seen_playing) {
		seen_playing = playing;
		sampled_at = Date.now();
	}
	$: sample = {
		position: Number(position) || 0,
		secs: Number(secs) || 0,
		playing: !!playing,
		sampled_at,
	};

	/** one frame: the fraction to draw, and the state the next frame needs */
	function paint(now) {
		clock = ink_at(sample, now, clock);
		played = clock.frac;
	}

	let raf = 0;
	function frame() {
		raf = requestAnimationFrame(frame);
		// **one clock**: `sampled_at` is `Date.now()`, so the frame asks the
		// same clock — never `performance.now()`, which is a second clock
		paint(Date.now());
	}
	function start() {
		if (raf || typeof requestAnimationFrame !== "function") return;
		raf = requestAnimationFrame(frame);
	}
	function halt() {
		if (!raf) return;
		cancelAnimationFrame(raf);
		raf = 0;
	}

	/** **one place decides whether a frame is owed**: a playing face runs the
	 *  drawing clock at the screen's rate; a paused one is a number and costs no
	 *  frames at all. `prefers-reduced-motion` does not stop it — the played ink
	 *  is the sound's data, not an entrance (`@utils/dip` is the entrance). */
	$: run = !!playing && Number(secs) > 0;
	$: if (run) start();
	$: if (!run) halt();
	// a paused face still owes a frame per sample: a seek while paused (the
	// keyboard, a scrub) shows the second it was put at, and nothing after it
	$: if (!run && sampled_at) paint(Date.now());

	const box = () =>
		box_el?.getBoundingClientRect?.() ?? { left: 0, top: 0, width: 0, height: 0 };

	/** Where a press landed, as a fraction of the clip: across the strip, or
	 *  round the dial from 12 o'clock for the ring (`turn_at`, pure). */
	function fraction_at(e) {
		if (!(secs > 0)) return null;
		const b = box();
		if (pose === "ring")
			return turn_at(e.clientX - (b.left + b.width / 2), e.clientY - (b.top + b.height / 2));
		const x = b.width > 0 ? (e.clientX - b.left) / b.width : 0;
		return Math.min(1, Math.max(0, x));
	}

	const send = (f) => {
		if (f == null) return;
		dispatch("seek", Math.min(secs, Math.max(0, f * secs)));
	};

	function down(e) {
		if (!seekable) return;
		if (e.pointerType === "mouse" && e.button !== 0) return;
		if (!(secs > 0)) return;
		e.preventDefault();
		grip = e.pointerId;
		try {
			e.currentTarget.setPointerCapture(e.pointerId);
		} catch {}
		dispatch("scrub", true);
		send(fraction_at(e));
	}

	function move(e) {
		if (grip !== e.pointerId) return;
		e.preventDefault();
		send(fraction_at(e));
	}

	function up(e) {
		if (grip !== e.pointerId) return;
		grip = null;
		try {
			e.currentTarget.releasePointerCapture(e.pointerId);
		} catch {}
		dispatch("scrub", false);
	}

	/** A keyboard is a hand too: the strip used to be an `input[type=range]`
	 *  and this is the same bargain — arrows step, Home/End are the ends — with
	 *  the event stopped so the stage's ←/→ walk does not also turn the page. */
	function key(e) {
		if (!seekable) return;
		if (!(secs > 0)) return;
		const step = e.shiftKey ? 30 : 5;
		let at;
		if (e.key === "Home") at = 0;
		else if (e.key === "End") at = secs;
		else if (e.key === "ArrowLeft" || e.key === "ArrowDown") at = position - step;
		else if (e.key === "ArrowRight" || e.key === "ArrowUp") at = position + step;
		else return;
		e.preventDefault();
		e.stopPropagation();
		dispatch("seek", Math.min(secs, Math.max(0, at)));
	}
</script>

<div class="face" class:inert={!seekable} style={ink ? `color: ${ink}` : null} in:dip>
	{#if pose === "ring"}
		<svg
			bind:this={box_el}
			class="dial"
			viewBox="{-R - PAD} {-R - PAD} {2 * (R + PAD)} {2 * (R + PAD)}"
			role="slider"
			tabindex="0"
			aria-disabled={!seekable}
			aria-label="seek"
			aria-valuemin="0"
			aria-valuemax={Math.round(secs) || 0}
			aria-valuenow={Math.round(position) || 0}
			on:keydown={key}
		>
			<defs>
				<!-- **The played arc is a sweep on a mask, not a wedge path.** One
				     thick circle at the band's radius, dashed to a length of the
				     whole rim; the offset is the fraction, so a frame is one number
				     and no `d` is rebuilt. Its white is a stencil (1 = show), never
				     an ink — that is why it is not `currentColor`: a light theme's
				     near-black would mask the sound out. -->
				<mask
					id={sweep}
					maskUnits="userSpaceOnUse"
					x={-R - PAD}
					y={-R - PAD}
					width={2 * (R + PAD)}
					height={2 * (R + PAD)}
				>
					<circle
						class="swept"
						r={BAND}
						stroke-width={R - IN + 2}
						stroke-dasharray={SPAN}
						stroke-dashoffset={SPAN * (1 - played)}
						transform="rotate(-90)"
					/>
				</mask>
				<!-- the level as colour: the floor radius is the quiet hue and the
				     loudest radius the warm one -->
				<radialGradient id={tint} gradientUnits="userSpaceOnUse" cx="0" cy="0" r={R}>
					<stop offset={IN / R} stop-color={QUIET} />
					<stop offset={(IN + (R - IN) * RAMP) / R} stop-color={QUIET} />
					<stop offset="1" stop-color={LOUD} />
				</radialGradient>
			</defs>
			<!-- One group is the scrub surface (`data-scrub`): the ring's line and a
			     margin of quiet either side of it. The svg itself takes no pointer
			     (`pointer-events: none`), so the stage's black around the dial stays
			     the frame that closes the viewer. -->
			<g
				data-scrub
				data-played={played.toFixed(6)}
				class="grip"
				on:pointerdown={down}
				on:pointermove={move}
				on:pointerup={up}
				on:pointercancel={up}
				on:lostpointercapture={up}
			>
				<circle class="hit" r={BAND} stroke-width={R - IN + 26} />
				<path class="quiet" d={band_d} stroke={ink ? "currentColor" : `url(#${tint})`} />
				<!-- the played arc: the same band, masked by the sweep — never a
				     second path, and no `d` touched while a sound plays. The mask
				     is always on: at `0` its dash is all gap (nothing shown) and at
				     `1` all dash (the whole rim), so the ends need no branch. -->
				<path
					class="loud"
					d={band_d}
					mask="url(#{sweep})"
					stroke={ink ? "currentColor" : `url(#${tint})`}
				/>
				<!-- **The head is the strip's head, bent** (owner, 2026-11-01: no
				     dot on the dial, and nothing blinking). The strip marks the head
				     with a hairline through the band; the dial does the same thing with
				     the same mark, radial instead of vertical — a cursor laid across the
				     rim, from inside the floor to a hair past the crest, so it reads as
				     where the hand would put it and not as a bead riding the wave. It
				     is one fixed mark *turned* by a transform, never two recomputed
				     coordinates. -->
				{#if played > 0}
					<line
						class="head"
						x1="0"
						y1={-(IN - 4)}
						x2="0"
						y2={-(R + 4)}
						style="transform: rotate({played * 360}deg)"
					/>
				{/if}
			</g>
		</svg>
		<div class="centre"><slot name="centre" /></div>
	{:else}
		<svg
			bind:this={box_el}
			class="bar"
			viewBox="0 0 {view_w} {view_h}"
			preserveAspectRatio="none"
			role="slider"
			tabindex="0"
			aria-disabled={!seekable}
			aria-label="seek"
			aria-valuemin="0"
			aria-valuemax={Math.round(secs) || 0}
			aria-valuenow={Math.round(position) || 0}
			on:keydown={key}
			data-scrub
			data-played={played.toFixed(6)}
			on:pointerdown={down}
			on:pointermove={move}
			on:pointerup={up}
			on:pointercancel={up}
			on:lostpointercapture={up}
		>
			<defs>
				<!-- **The played stretch is a window, and the window is one dash**
				     — the dial's own mechanism, laid flat. A `clipPath` would cut
				     this at whole device pixels, so the bright/dim boundary could
				     only move a column at a time (`docs/ui/rilti.md` §12.19); a
				     mask is painted, so its edge is antialiased. One dash of the
				     band's whole width, and only the offset moves: no `d` is
				     rebuilt and nothing is scaled, in either pose. -->
				<mask id={window} maskUnits="userSpaceOnUse" x="0" y="0" width={view_w} height={view_h}>
					<line
						class="window"
						x1="0"
						x2={view_w}
						y1={view_h / 2}
						y2={view_h / 2}
						stroke-width={view_h}
						stroke-dasharray={view_w}
						stroke-dashoffset={view_w * (1 - played)}
					/>
				</mask>
				<!-- the level as colour, down the band: the line's quiet end is the
				     middle of the box, its loudest the top -->
				<linearGradient id={tint} gradientUnits="userSpaceOnUse" x1="0" y1={view_h} x2="0" y2="0">
					<stop offset="0" stop-color={QUIET} />
					<stop offset={RAMP} stop-color={QUIET} />
					<stop offset="1" stop-color={LOUD} />
				</linearGradient>
			</defs>
			<!-- **The whole box is the scrub surface**, and the handlers are the
			     `svg`'s own rather than a transparent rect's: the sound is one line,
			     so a press anywhere over it lands on the drawing a hand was aiming
			     at and bubbles here; the quiet around it is covered too, because the
			     box *is* the shape's box.

			     **The line rises from the floor** (owner, 2026-11-02): the class is
			     added when the numbers land, not when the component mounts — a sound
			     arrives after its peaks do, so an animation started at mount would
			     grow an empty path and then pop the wave in. Once, on a real drawing. -->
			<path
				class="quiet"
				class:risen={!!(peaks ?? held)}
				d={strip_d}
				stroke={ink ? "currentColor" : `url(#${tint})`}
			/>
			<!-- the same wave again, brighter, shown only where the mask's dash is:
			     the played stretch *is* the window, and the quiet copy underneath is
			     what the window has not reached yet -->
			<path
				class="loud"
				class:risen={!!(peaks ?? held)}
				d={strip_d}
				stroke={ink ? "currentColor" : `url(#${tint})`}
				mask="url(#{window})"
			/>
			{#if secs > 0}
				<!-- the head is a *cursor*: a hairline of the caller's own pixels —
				     the strip draws in pixels, so the weight is the weight chosen.
				     It is the same mark at every instant, and **it moves by its own
				     two x numbers,
				     never by a transform** (measured, 2026-11-25): a transform is slid
				     as a layer, and gecko rounds a layer's place to whole device
				     pixels — the bar stood still for six frames and then jumped one,
				     while the dial's head, turned by a rotation no rounding can undo,
				     glided. Two numbers a frame is a paint, and a paint lands between
				     pixels in every engine (`docs/ui/rilti.md` §12.19). -->
				<line
					class="head"
					x1={played * view_w}
					x2={played * view_w}
					y1="0"
					y2={view_h}
				/>
			{/if}
		</svg>
	{/if}
</div>

<style>
	.face {
		position: relative;
		display: block;
		width: 100%;
		height: 100%;
		min-width: 0;
		min-height: 0;
	}
	svg {
		display: block;
		width: 100%;
		height: 100%;
	}
	/* A keyboard is a hand too: the scrub region takes focus (it is the range
	   input this replaced, and it owes the same ring). */
	svg:focus-visible {
		outline: 2px solid currentColor;
		outline-offset: 2px;
		border-radius: 4px;
	}
	/* **One ink, two weights.** The unplayed line is a dimmed copy of the played
	   one, so a face says "this much is behind me" without a second palette —
	   and both halves are the same level gradient. The unplayed half is the
	   quieter of the two by a good margin (owner, 2026-11-01: it was reading as
	   though it were played too): what a person is here for is where the head
	   is, and the rest is the shape of the whole sound, not the portion of it
	   they have heard. */
	.quiet {
		opacity: 0.45;
	}
	/* the strip and the dial are the same drawing: a stroked line, never a fill.
	   One weight, in each pose's own units — and for the strip those units *are*
	   pixels (its viewBox is its box), so 1.5 is a hairline on every screen with
	   no `vector-effect` anywhere. The *colour* is an attribute (the level
	   gradient, or `ink` when the caller names one), never a rule here: a CSS
	   `stroke` would beat the presentation attribute and the line would be one
	   flat ink again. */
	.bar path,
	.dial path {
		fill: none;
		stroke-width: 1.5;
		stroke-linejoin: round;
		stroke-linecap: round;
	}
	/* **The strip's window is a stencil, never an ink** — the ring's white, laid
	   flat. One dash of the band's whole width, and only its offset moves; the
	   white says "show" (1), so it must not follow `currentColor`: a light
	   theme's near-black would mask the sound out. */
	.bar .window {
		stroke: white;
	}
	/* The head is a cursor, not a decoration: it does not move of its own
	   accord, so there is nothing here for `prefers-reduced-motion` to take
	   away. Its weight is the drawing's own (a hairline, because the strip's
	   units are pixels) — and on the dial the same mark is radial: one spelling
	   of "the head" in both poses.

	   **Nought that makes it a layer** (measured, 2026-11-25): no transform and no
	   `will-change` — the strip's head is moved by its own `x1`/`x2`, because a
	   transformed element is slid as a layer and gecko rounds a layer's place to
	   whole device pixels. The dial's head is exempt: it is *turned*, and no
	   rounding survives a rotation. */
	.head {
		fill: none;
		stroke: currentColor;
		stroke-width: 1.5;
		stroke-linecap: round;
		opacity: 0.9;
	}
	/* The heads turn about the user space's `0 0` (an SVG element's default
	   origin): the strip's is its left edge (a translate needs none) and the
	   dial's viewBox is symmetric about (0, 0), so the mark pivots on the dial's
	   own centre without a reference box to disagree about it. */
	/* **The played arc is a sweep.** The mask's circle is one thick stroke at the
	   band's radius; only its dash offset changes while a sound plays — a paint,
	   never a layout and never a `d`. The white is a stencil (1 = show), so it is
	   not an ink and must not follow `currentColor`. */
	.dial .swept {
		fill: none;
		stroke: white;
		stroke-linecap: butt;
	}
	/* **The strip stands up from its floor** (owner, 2026-11-02): a sound's face
	   arrives growing out of the line it rests on, rather than appearing whole —
	   the one gesture that says "this is a reading of something", and the same
	   shape the eye already reads the head moving along.

	   It is a one-shot on a *class the data adds* (`risen`), never on mount: the
	   peaks land after the component does, and a rise over an empty path would
	   pop the wave in at the end of it. **A change of record is not an arrival**,
	   so the held face keeps the class while the next payload is asked for — the
	   morph above plays alone, never over a second rise. `transform-box: fill-box` with the
	   origin at the bottom measures from the drawing's own box — its lowest
	   point is the sound's floor. The stroke stays a pixel: `non-scaling-stroke`
	   is on the elements, and this is a transform in their own user space. */
	@keyframes rise {
		from {
			transform: scaleY(0.04);
			opacity: 0.4;
		}
	}
	.bar path.risen {
		transform-box: fill-box;
		transform-origin: 50% 100%;
		animation: rise 420ms cubic-bezier(0.2, 0.7, 0.2, 1) both;
	}
	@media (prefers-reduced-motion: reduce) {
		.bar path.risen {
			animation: none;
		}
	}
	/* The strip draws in its box's own pixels, so the only thing this asks of the
	   layout is the box. `overflow: visible` is the head's: at the very end of a
	   sound it stands on the edge, and half its weight is past it. */
	.bar {
		overflow: visible;
		touch-action: none;
	}
	/* The strip takes the pointer itself (its own handlers), so the cursor and
	   the touch refusal are the svg's; the dial's group is the target there. */
	.bar,
	.dial .hit {
		cursor: pointer;
		touch-action: none;
	}
	/* A face nobody can press is a picture: no pointer cursor and no refused
	   touch, so a detached row's peaks reads as the second it is. */
	.face.inert .bar,
	.face.inert .dial .hit {
		cursor: default;
		touch-action: auto;
	}
	/* The dial takes no pointer of its own — the stage's black is the frame —
	   but its group does, in a margin around the band rather than the whole
	   disc: the hollow belongs to the transport in the middle. */
	.dial {
		pointer-events: none;
	}
	.dial .grip {
		pointer-events: auto;
	}
	.dial .hit {
		fill: none;
		stroke: transparent;
		/* paint does not matter to `stroke`: the stroke's own area is the target */
		pointer-events: stroke;
	}
	.centre {
		position: absolute;
		left: 50%;
		top: 50%;
		transform: translate(-50%, -50%);
		display: grid;
		justify-items: center;
		gap: 0.3em;
		text-align: center;
	}
	/* A dial's head needs no motion of its own: the drawing clock is the only
	   thing that moves it, and reduced motion has nothing to take away. There is
	   no spin anywhere on this ring — a rotating face would be decoration on top
	   of a shape that is the point. */
</style>
