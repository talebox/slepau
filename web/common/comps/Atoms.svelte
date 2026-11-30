<script>
	/**
	 * The islands' atoms — one renderer, one dialect per island (`@utils/atoms`;
	 * docs/ui/plan.md, "The motion layer").
	 *
	 * Atoms live at thresholds only: the guest-door hero, the empty state,
	 * a loading moment. The empty state *is* the identity animation —
	 * vreji's "no records yet" is atoms not-yet-traced, kurji's "No media
	 * yet" is atoms not-yet-settled. `loop` is that split: loop for the
	 * loading moment, once for the identity.
	 *
	 * This component owns nothing but the clock and the paint. The
	 * choreography is `@utils/atoms`' — pure functions of one progress
	 * number, `Gears.svelte`'s split — so what this draws is exactly what
	 * the tests hold and the playground tunes (`/play/atoms`). One rAF
	 * advances `phi`; every motion is a function of it. Two CSS animations
	 * that disagree by a quarter-beat is a machine that grinds; one
	 * timeline makes desync unrepresentable.
	 *
	 * The island's hue offset colors its atoms — no tokens invented here,
	 * the stage inherits `--hue-offset` from wherever it stands.
	 */
	import { onMount, onDestroy } from "svelte";
	import { DIALECTS, KNOBS } from "@utils/atoms";

	/** "chunk" | "kurji" | "vreji" | "auth" | "tavla" — vreji shipped first
	 *  and keeps the bare-mount contract its thresholds already use. */
	export let dialect = "vreji";
	/** `loop` for the loading moment, `once` for the empty-state identity. */
	export let loop = true;
	/** vreji's timeline width (its viewBox is width × 32); others ignore it. */
	export let width = 240;
	/** vreji's threshold pin: the strip stands 32px tall whatever its container
	 *  (the island's loading line, the story's inline spark). A stage that wants
	 *  the strip to scale with its width like every other dialect — the shell's
	 *  crossing slab, the dive's cover — turns this off. Other dialects always
	 *  scale and ignore it. */
	export let strip = true;
	/** Dialect knob overrides — the playground's door. Defaults are KNOBS'. */
	export let knobs = {};

	$: k = { ...KNOBS[dialect], ...knobs, width };

	// One clock. `phi` cycles 0→1 over the dialect's duration; `loop` holds
	// it at the end for the once case, or breathes and restarts.
	/** the breath between one loop's end and the next's start, ms */
	const BREATH_MS = 600;
	let phi = 0;
	let raf;
	/** the breath's timer — kept, because it outlives the frame that armed it */
	let timer;
	let start_ts;
	const tick = (ts) => {
		if (start_ts == null) start_ts = ts;
		const elapsed = (ts - start_ts) / 1000;
		phi = Math.min(1, elapsed / Math.max(0.1, k.duration));
		if (phi < 1) {
			raf = requestAnimationFrame(tick);
		} else if (loop) {
			// pause at the end, then restart — a breath, not a hard cut. **The
			// timer is the clock's one owner that a frame cannot hold**: 600 ms
			// after this frame the rAF is gone and this `setTimeout` is all that
			// is left, so an island destroyed mid-breath used to wake a
			// permanent loop nobody draws (`onDestroy` below).
			timer = setTimeout(() => {
				timer = null;
				start_ts = null;
				raf = requestAnimationFrame(tick);
			}, BREATH_MS);
		}
	};
	onMount(() => {
		raf = requestAnimationFrame(tick);
	});
	// a `loop` turned off mid-breath must not start the next one either
	$: if (!loop) clearTimeout(timer);
	onDestroy(() => {
		cancelAnimationFrame(raf);
		clearTimeout(timer);
	});

	$: scene = (DIALECTS[dialect] ?? DIALECTS.vreji)(phi, k);
</script>

<!-- Every dialect keeps its shape — stretching a strip turns dots into
     ellipses. vreji is still a strip, but by its viewBox's own ratio;
     its `width` knob is the way to make it wider, not the box. -->
<svg
	class="atoms {dialect}"
	class:strip
	viewBox="0 0 {scene.w} {scene.h}"
	preserveAspectRatio="xMidYMid meet"
	aria-hidden="true"
>
	{#each scene.paths as p}
		<path
			d={p.d}
			opacity={p.o ?? 1}
			stroke-width={p.sw ?? 0.8}
			pathLength={p.dash != null ? 100 : null}
			stroke-dasharray={p.dash ?? null}
			stroke-dashoffset={p.dashoff ?? null}
		/>
	{/each}
	{#each scene.dots as d}
		<circle cx={d.x} cy={d.y} r={d.r} opacity={d.o ?? 1} />
	{/each}
</svg>

<style>
	.atoms {
		width: 100%;
		height: auto;
		display: block;
		/* The island's tilt, composed here — not via --h: a descendant's
		   --hue-offset never rejoins :root's calc() (see Gears.svelte). */
		color: hsl(calc(var(--hue, 210) + var(--hue-offset, 0)) 50% 55%);
		opacity: 0.8;
		/* vreji's blips overshoot its strip's top and bottom now that its ink is
		   in grammar units — let them breathe instead of clipping at the box */
		overflow: visible;
	}
	.atoms.vreji.strip {
		height: 32px;
	}
	path {
		fill: none;
		stroke: currentColor;
		transition: stroke-dashoffset 0.1s linear;
	}
	circle {
		fill: currentColor;
		transition: opacity 0.2s ease;
	}
</style>
