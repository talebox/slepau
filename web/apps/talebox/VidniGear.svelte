<script>
	/**
	 * **The room's gear** (`docs/vidni.md` §3, §7.3) — the machine's own solver
	 * (`@utils/gears/core::gear`), drawn as an **outline** in white on black: a
	 * stroke, never a filled disc. The room's ink is a line, and a filled gear is
	 * a white plate on a television in a dark room. It is the room's "nothing":
	 * `Vidni.svelte` mounts it while no layer is live — and **only** then, plus the
	 * 2 s its own exit takes (`vidni.js::gear_of`): nothing here is in the document
	 * to be invisible.
	 *
	 * **What this file owns**: the path, its own weight, and the clock that turns
	 * it. **What it does not own**: whether the gear is up (the room's `up`
	 * prop), its 2 s cross-fade into the ring (`--vidni-fade`, the stylesheet's
	 * shared token), whether it exists at all (the room mounts it, and unmounts
	 * it), or whether motion is allowed (`still`, the room's media query answer)
	 * — it obeys them. Nothing in `gears/` owns a timeline
	 * (`Gears.svelte`, `gears/Rack.svelte` say why), so the clock is here, one
	 * property written on the node per frame: `--phi`, transform only.
	 */
	import { onMount } from "svelte";
	import { gear, turn } from "@utils/gears/core";

	/** The machine's own solver, at room size. `turn` is its speed convention —
	 *  teeth per cycle — so the idle gear turns the way every gear here does. */
	const TEETH = 17;
	const PATH = gear(TEETH, 0, [0, 0]);
	const SPIN = turn(TEETH, 1);
	/** the path's own reach, with breathing room for the viewBox */
	const REACH = TEETH / 2 + 2;
	/** **The gear's line, in the path's own units** — 0.3 of a module unit is
	 *  ~8 px on the 1600x1000 room's 560 px gear (a hair under 1% of the
	 *  room's height: ~5 mm on a 55-inch set, read from three metres) and ~3 px
	 *  on the phone's 218 px one. Proportional, so the shape is the same drawing
	 *  at every size; not `non-scaling-stroke`, which would be a thread on a
	 *  television. */
	const INK = 0.3;

	/** Is the gear the room's "nothing" right now? */
	export let up = false;
	/** `prefers-reduced-motion: reduce` — stand it still (a cut, not a fade). */
	export let still = false;

	let node;
	let phase = 0;

	onMount(() => {
		let last = performance.now();
		let raf = requestAnimationFrame(function tick(now) {
			const dt = now - last;
			last = now;
			if (!still) {
				phase = (phase + dt / 9000) % 1;
				// the machine's own idiom: one property, written on the node
				node?.style.setProperty("--phi", String(phase));
			}
			raf = requestAnimationFrame(tick);
		});
		return () => cancelAnimationFrame(raf);
	});
</script>

<!-- **Mounted only while it is the room's face** (`Vidni.svelte`'s
     `{#if gear.here}`, `vidni.js::gear_of`): nothing turns for a room that is
     showing something else, so there is no gear at `opacity: 0` waiting here.
     Its clock therefore starts from the first tooth on every return, which is
     invisible — 17 identical teeth are symmetric at any phase, and it arrives
     through the house's fade rather than landing at full ink. -->
<svg
	class="gear"
	class:up
	bind:this={node}
	viewBox={`${-REACH} ${-REACH} ${REACH * 2} ${REACH * 2}`}
	style={`--turn:${SPIN}deg; --ink:${INK}`}
	aria-hidden="true"
	data-vidni-gear={up ? "up" : "down"}
>
	<path d={PATH} />
</svg>

<style>
	/* **The gear is an outline** — a stroke on the solver's own silhouette, never
	   a fill: a filled white gear is a white plate on a dark-room television.
	   `--ink` is 0.3 of the path's units (the number and why, `INK` in the
	   script): ~8 px at 1600x1000, ~3 px on the phone, proportional because it is
	   the drawing's own weight. It turns on the page's `--phi` clock and fades
	   on the house's one duration like every other layer; `prefers-reduced-motion`
	   stands it still and makes the fade a cut. */
	.gear {
		width: var(--room-dial);
		height: var(--room-dial);
		fill: none;
		stroke: currentColor;
		stroke-width: var(--ink, 0.3);
		stroke-linejoin: round;
		stroke-linecap: round;
		opacity: 0;
		transition: opacity var(--vidni-fade, 2000ms) ease-in-out;
		transform: rotate(calc(var(--phi) * var(--turn)));
	}

	.gear.up {
		opacity: 1;
	}

	@media (prefers-reduced-motion: reduce) {
		.gear {
			transition: none;
		}
	}
</style>
