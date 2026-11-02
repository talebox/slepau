<script context="module">
	// SVG ids (`clipPath`) are document-global, so every instance of this
	// component needs its own: two strips on one page must not share a clip.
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
	again. The played portion is **one attribute per frame**: a clip rect's width
	over the strip, a wedge path over the ring — a two-line path, not the band.
	Nothing here animates on its own: `position` is the shell's clock
	(`@stores/sound`), the component follows it, and a sound that is not playing
	costs no frames at all.

	**A face with no numbers is still a face.** `peaks = null` — a cold build, a
	`404`, a store that has not answered — folds to zeroes and draws a flat
	hairline on the midline. A sound whose peaks are missing is a transport, and
	taking the one control it still has (play) because a picture was not ready
	would be a worse bug than the silence. And the floor is not optional: a
	*quiet* recording draws a hairline too, never a void — a blank strip must
	mean "the face has not landed", not "this sound is silent".
-->
<script>
	import { createEventDispatcher } from "svelte";
	import { onDestroy, onMount } from "svelte";
	import {
		columns_used,
		fold,
		index_at,
		ring_path,
		ring_points,
		ring_used,
		strip_columns,
		strip_path,
		turn_at,
	} from "@utils/peaks";

	/** The buckets (`Uint8Array`, sqrt-scaled peaks) — or `null` for none yet. */
	export let peaks = null;
	/** The length the buckets were built at, in seconds (the payload's own). */
	export let secs = 0;
	/** The shell's head, in seconds. */
	export let position = 0;
	/** Playing. The head owes it no motion (the strip's head is a hairline and the
	 *  dial's is the same mark, radial — both move only because `position`
	 *  moves), so this is the caller's state, not a switch this component throws:
	 *  the ring's own answer to "is it going" is the played arc growing. Kept in
	 *  the props because the callers name it. */
	export let playing = false;
	/** `"strip"` (the wave) or `"ring"` (the dial). */
	export let pose = "strip";
	/** An optional ink; `null` is `currentColor`, which follows the theme. */
	export let ink = null;

	/** The strip's user units. The SVG is stretched to its box
	 *  (`preserveAspectRatio="none"`), so these are the *drawing's* units — and
	 *  `W` is the column count, which is why it is measured rather than fixed:
	 *  one column per two **device pixels** (`@utils/peaks::columns_for`), and
	 *  never more columns than the payload has buckets
	 *  (`@utils/peaks::columns_used`) — a staircase of repeated buckets is not
	 *  detail, it is a lie about the data's resolution. A phone therefore draws
	 *  the recording's own 200..2000 buckets instead of folding them into 240
	 *  sticks, and a 4K desk stops at 800. `H` stays a constant: the strip is a
	 *  band, not a picture, and its height is the line's range. */
	let box_w = 0;
	let box_dpr = 1;
	/** the strip's column count — the box's ask, capped by the payload */
	let W = 120;
	const H = 40;	/** The ring's loudest radius, its silent (floor) radius, and its bucket
	 *  count. The floor is most of the radius on purpose: a dial is a *rim* —
	 *  the owner's sketch is a serrated circle with a wide hollow, not a
	 *  doughnut — so the sound has about a quarter of the radius to move in and
	 *  the middle is left to the transport. */
	const R = 90;
	const IN = 64;
	const BAND = (R + IN) / 2;
	/** the dial's point count, measured the same way (per rim, not per width),
	 *  and capped by the payload the same way */
	let RING_N = 180;
	/** Room outside `R` for the head's tick and a hair of breathing space. */
	const PAD = 8;

	const id = ++n;
	const clip = `wf-clip-${id}`;
	const wedge = `wf-wedge-${id}`;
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
		const w = box_el?.getBoundingClientRect?.().width ?? 0;
		if (!(w > 0)) return;
		box_w = w;
		box_dpr = globalThis.devicePixelRatio ?? 1;
	}

	// Recomputed when the box or the payload changes: a face that arrives after
	// the first paint is drawn at the resolution its own numbers allow
	$: W = columns_used(box_w, box_dpr, peaks?.length ?? 0);
	$: RING_N = ring_used(box_w, box_dpr, peaks?.length ?? 0);

	let watcher = null;
	onMount(() => {
		measure();
		if (typeof ResizeObserver === "undefined") return;
		watcher = new ResizeObserver(measure);
		if (box_el) watcher.observe(box_el);
	});
	onDestroy(() => watcher?.disconnect());

	// The shape: from the buckets only, so it is built once per payload and
	// never on a clock tick.
	$: columns = strip_columns(peaks, W, H);
	$: strip_d = strip_path(columns);
	$: band_d = ring_path(ring_points(fold(peaks, RING_N), R, IN));

	// The head: a fraction of the clip, and the bucket it has reached.
	$: frac = secs > 0 ? Math.min(1, Math.max(0, (Number(position) || 0) / secs)) : 0;
	$: played_w = frac * W;
	$: head_x = index_at(position, secs, W) + 0.5;
	$: turn = frac * Math.PI * 2;
	/** the head's direction on the dial: 12 o'clock is `-y`, and `turn` runs
	 *  clockwise from there (the same reading `turn_at` takes back) */
	$: way_x = Math.sin(turn);
	$: way_y = -Math.cos(turn);
	// The played wedge over the ring: centre, out, and one arc back. Two lines
	// and a curve — which is the point: the 360-point band path is untouched
	// while a sound plays.
	$: wedge_d =
		frac <= 0
			? ""
			: frac >= 1
				? null
				: `M0 0L0 ${-(R + PAD)}A${R + PAD} ${R + PAD} 0 ${frac > 0.5 ? 1 : 0} 1 ${(
						Math.sin(turn) * (R + PAD)
					).toFixed(2)} ${(-Math.cos(turn) * (R + PAD)).toFixed(2)}Z`;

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

<div class="face" style={ink ? `color: ${ink}` : null}>
	{#if pose === "ring"}
		<svg
			bind:this={box_el}
			class="dial"
			viewBox="{-R - PAD} {-R - PAD} {2 * (R + PAD)} {2 * (R + PAD)}"
			role="slider"
			tabindex="0"
			aria-label="seek"
			aria-valuemin="0"
			aria-valuemax={Math.round(secs) || 0}
			aria-valuenow={Math.round(position) || 0}
			on:keydown={key}
		>
			<defs>
				<clipPath id={wedge}><path d={wedge_d} /></clipPath>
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
				class="grip"
				on:pointerdown={down}
				on:pointermove={move}
				on:pointerup={up}
				on:pointercancel={up}
				on:lostpointercapture={up}
			>
				<circle class="hit" r={BAND} stroke-width={R - IN + 26} />
				<path class="quiet" d={band_d} stroke={ink ? "currentColor" : `url(#${tint})`} />
				<!-- the played arc: the same line, clipped by the wedge — the stroke
				     alone, so reduced motion has nothing to switch off. A finished
				     clip has no wedge at all (`null`), which is *not* an empty one:
				     an empty clip would erase the line it is marking. -->
				<path
					class="loud"
					d={band_d}
					stroke={ink ? "currentColor" : `url(#${tint})`}
					clip-path={wedge_d === null ? undefined : `url(#${wedge})`}
				/>
				<!-- **The head is the strip's head, bent** (owner, 2026-11-01: no
				     dot on the dial, and nothing blinking). The strip marks the head
				     with a hairline through the band; the dial does the same thing with
				     the same mark, radial instead of vertical — a cursor laid across the
				     rim, from inside the floor to a hair past the crest, so it reads as
				     where the hand would put it and not as a bead riding the wave. It
				     does not move by itself: `position` moves it, and a pause holds it
				     where the ear is. -->
				{#if frac > 0}
					<line
						class="head"
						x1={way_x * (IN - 4)}
						y1={way_y * (IN - 4)}
						x2={way_x * (R + 4)}
						y2={way_y * (R + 4)}
					/>
				{/if}
			</g>
		</svg>
		<div class="centre"><slot name="centre" /></div>
	{:else}
		<svg
			bind:this={box_el}
			class="bar"
			viewBox="0 0 {W} {H}"
			preserveAspectRatio="none"
			role="slider"
			tabindex="0"
			aria-label="seek"
			aria-valuemin="0"
			aria-valuemax={Math.round(secs) || 0}
			aria-valuenow={Math.round(position) || 0}
			on:keydown={key}
			data-scrub
			on:pointerdown={down}
			on:pointermove={move}
			on:pointerup={up}
			on:pointercancel={up}
			on:lostpointercapture={up}
		>
			<defs>
				<clipPath id={clip}><rect x="0" y="0" width={played_w} height={H} /></clipPath>
				<!-- the level as colour, down the band: the line's quiet end is the
				     middle of the box, its loudest the top -->
				<linearGradient id={tint} gradientUnits="userSpaceOnUse" x1="0" y1={H} x2="0" y2="0">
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
				class:risen={!!peaks}
				d={strip_d}
				vector-effect="non-scaling-stroke"
				stroke={ink ? "currentColor" : `url(#${tint})`}
			/>
			<!-- the played portion: the same line under a clip whose width is the
			     only thing a tick changes -->
			<path
				class="loud"
				class:risen={!!peaks}
				d={strip_d}
				vector-effect="non-scaling-stroke"
				stroke={ink ? "currentColor" : `url(#${tint})`}
				clip-path="url(#{clip})"
			/>
			{#if secs > 0}
				<!-- the head is a *cursor*: a hairline of the caller's pixels, not of
				     the drawing's stretched units (`vector-effect`), or a wide strip
				     would wear a wide bar and a narrow one a thread -->
				<line
					class="head"
					x1={head_x}
					x2={head_x}
					y1="0"
					y2={H}
					vector-effect="non-scaling-stroke"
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
	   `vector-effect: non-scaling-stroke` is on the elements — the box is
	   stretched (`preserveAspectRatio="none"`), and the line's weight has to be
	   a pixel rather than a width nobody chose. The *colour* is an attribute
	   (the level gradient, or `ink` when the caller names one), never a rule
	   here: a CSS `stroke` would beat the presentation attribute and the line
	   would be one flat ink again. */
	.bar path,
	.dial path {
		fill: none;
		stroke-width: 1.5;
		stroke-linejoin: round;
		stroke-linecap: round;
	}
	/* The head is a cursor, not a decoration: it does not move of its own
	   accord, so there is nothing here for `prefers-reduced-motion` to take
	   away. `vector-effect` on the element keeps it a hairline in *pixels*
	   whatever the stretch (`Waveform`'s own note) — and on the dial the same
	   mark is radial: one spelling of "the head" in both poses. */
	.head {
		fill: none;
		stroke: currentColor;
		stroke-width: 1.5;
		stroke-linecap: round;
		opacity: 0.9;
	}
	/* **The strip stands up from its floor** (owner, 2026-11-02): a sound's face
	   arrives growing out of the line it rests on, rather than appearing whole —
	   the one gesture that says "this is a reading of something", and the same
	   shape the eye already reads the head moving along.

	   It is a one-shot on a *class the data adds* (`risen`), never on mount: the
	   peaks land after the component does, and a rise over an empty path would
	   pop the wave in at the end of it. `transform-box: fill-box` with the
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
	/* The strip: `preserveAspectRatio="none"` stretches the units; the stroke is
	   exempt (`vector-effect`), so the shape is stretched and the line is not. */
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
	/* A dial's head needs no motion of its own: `position` is the only thing that
	   moves it, and reduced motion has nothing to take away. There is no spin
	   anywhere on this ring — a rotating face would be decoration on top of a
	   shape that is the point. */
</style>
