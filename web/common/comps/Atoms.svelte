<script>
	/**
	 * vreji's atom dialect — `docs/ui/interiors.md`, "The motion layer":
	 *
	 *   | vreji | stream past, each leaving a mark | time, recorded — the trace
	 *   |       |                                   | becomes the sparkline |
	 *
	 * Atoms live at thresholds (`docs/ui/plan.md`): the empty state and the
	 * loading moment. The empty state *is* the identity animation — "no records
	 * yet" is atoms not-yet-traced. So this one component covers both: a row of
	 * dots streaming left→right, each dropping a mark as it goes, and the marks
	 * accumulating into the sparkline the Alive band draws once there's data.
	 *
	 * The vocabulary is shared (`interiors.md`, "The grammar"): chunk's dot
	 * radius, its `0.1s × i` stagger, the easing family in
	 * `web/common/styles/home.scss` (`cubic-bezier(0, .9, .9, 1)`). vreji's hue
	 * offset (`--hue-offset: -30`, set in `island.scss`) colors the atoms; no
	 * new tokens invented here.
	 *
	 * One clock, like `Gears.svelte`: a rAF loop advances `--phi`, every motion
	 * is a function of it. Two CSS animations that disagree by a quarter-beat is
	 * a machine that grinds; one timeline makes desync unrepresentable.
	 */
	import { onMount, onDestroy } from "svelte";

	/** `loop` for the loading moment, `once` for the empty-state identity. */
	export let loop = true;
	/** Width of the viewBox; height is fixed at 24. */
	export let width = 240;
	/** How many dots stream. Matches chunk's seven by default. */
	export let count = 7;
	/** Per-dot stagger, seconds — `0.1s × i` is the shared family. */
	export let stagger = 0.1;
	/** Cycle length, seconds — the home.scss easing family lives at 2s. */
	export let duration = 2;
	/** Trace amplitude, as a fraction of the height. */
	export let amplitude = 1 / 3;

	const HEIGHT = 24;
	const DOT_R = 1.5;
	$: N = Math.max(1, Math.round(count));
	$: amp = Math.min(0.49, Math.max(0, amplitude));

	// Each dot streams across at a fixed y; the marks it leaves ride a gentle
	// curve so the trace reads as a sparkline, not a ruler. The y is a sine over
	// the dot's index, the mark's x is where the dot was when it dropped it.
	$: dots = Array.from({ length: N }, (_, i) => ({
		i,
		y: HEIGHT / 2 + Math.sin(i * 1.3) * (HEIGHT * amp),
	}));

	// The trace: marks left at evenly spaced x, y riding the same curve. Drawn
	// as a polyline so "the trace becomes the sparkline" is literal — the same
	// shape the story sparkline takes once data arrives.
	$: marks = Array.from({ length: N + 4 }, (_, i) => {
		const x = (i / (N + 3)) * width;
		const y = HEIGHT / 2 + Math.sin(i * 0.9) * (HEIGHT * amp * (3.5 / 3));
		return [x, y];
	});
	$: trace_path = marks
		.map(([x, y], i) => `${i === 0 ? "M" : "L"}${x.toFixed(1)} ${y.toFixed(1)}`)
		.join(" ");

	// One clock. `phi` cycles 0→1 over `duration` seconds; loop holds it there
	// for the once case. The dots' travel and the trace's reveal are both
	// functions of it, so they can't drift apart.
	let phi = 0;
	let raf;
	let start_ts;
	const tick = (ts) => {
		if (start_ts == null) start_ts = ts;
		const elapsed = (ts - start_ts) / 1000;
		phi = Math.min(1, elapsed / Math.max(0.1, duration));
		if (phi < 1) {
			raf = requestAnimationFrame(tick);
		} else if (loop) {
			// pause at the end, then restart — a breath, not a hard cut.
			setTimeout(() => {
				start_ts = null;
				raf = requestAnimationFrame(tick);
			}, 600);
		}
	};
	onMount(() => {
		raf = requestAnimationFrame(tick);
	});
	onDestroy(() => cancelAnimationFrame(raf));

	// A dot's travel: 0→1 across the width, staggered by index. Clamped so a
	// late-starter waits at the left edge before its turn.
	const travel = (i, phi) => {
		const local = phi * (1 + stagger * N) - stagger * i;
		return Math.max(0, Math.min(1, local));
	};
	const ease = (t) => t * (2 - t); // approximates cubic-bezier(0, .9, .9, 1)
</script>

<svg
	class="atoms"
	viewBox="0 0 {width} {HEIGHT}"
	preserveAspectRatio="none"
	style="--phi: {phi}"
	aria-hidden="true"
>
	<!-- The trace: revealed left→right with the clock, the marks the streaming
	     dots left behind. This is the sparkline-in-waiting. -->
	<path
		class="trace"
		d={trace_path}
		pathLength="100"
		stroke-dasharray="100"
		stroke-dashoffset="{100 * (1 - ease(phi))}"
	/>
	{#each dots as d (d.i)}
		<circle
			class="dot"
			cx="{ease(travel(d.i, phi)) * width}"
			cy={d.y}
			r={DOT_R}
			style:opacity={travel(d.i, phi) > 0 && travel(d.i, phi) < 1 ? 1 : 0.25}
		/>
		<!-- The mark a dot leaves where it was mid-stream. -->
		{#if travel(d.i, phi) > 0.15 && travel(d.i, phi) < 0.95}
			<circle
				class="mark"
				cx="{ease(travel(d.i, phi)) * width}"
				cy={d.y}
				r={DOT_R * 0.7}
			/>
		{/if}
	{/each}
</svg>

<style>
	.atoms {
		width: 100%;
		height: 24px;
		display: block;
		/* The island's tilt, composed here — not via --h: a descendant's
		   --hue-offset never rejoins :root's calc() (see Gears.svelte). */
		color: hsl(calc(var(--hue, 210) + var(--hue-offset, 0)) 50% 55%);
		opacity: 0.8;
	}
	.trace {
		fill: none;
		stroke: currentColor;
		stroke-width: 0.8;
		opacity: 0.5;
		transition: stroke-dashoffset 0.1s linear;
	}
	.dot {
		fill: currentColor;
		transition: opacity 0.2s ease;
	}
	.mark {
		fill: currentColor;
		opacity: 0.35;
	}
</style>
