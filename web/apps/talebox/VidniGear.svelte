<script>
	/**
	 * **The room's gear** (`docs/vidni.md` §3, §7.3, §7.5) — the machine's own
	 * solver (`@utils/gears/core::gear`), drawn as an **outline** in white on
	 * black: a stroke, never a filled disc. The room's ink is a line, and a filled
	 * gear is a white plate on a television in a dark room. It is the **idle
	 * channel's empty value** — what the floor draws when nothing is pinned — and
	 * `VidniStage.svelte` draws it inside the floor layer, behind everything.
	 *
	 * **`up` is whether it is *seen*** (`vidni.js::top_of` through the stage): the
	 * floor is always painted, so the gear's layer is always there, and what
	 * stands still behind a cover is its **own clock** — `up` off stops the rAF
	 * and fades the ink out (the owner, 2026-11-27: *shouldn't the screen hide the
	 * gear so its not eating DOM and rendering when it doesn't have to?*). The
	 * 2 s fade is the one `--vidni-fade`, so idle → playing is a cross-fade in
	 * place.
	 *
	 * **What this file owns**: the path, its own weight, and the clock that turns
	 * it. **What it does not own**: whether the gear is up (the room's `up`
	 * prop), its 2 s cross-fade into the ring (`--vidni-fade`, the stylesheet's
	 * shared token), where it is mounted (the stage's floor layer), or whether
	 * motion is allowed (`still`, the room's media query answer) — it obeys them.
	 * Nothing in `gears/` owns a timeline (`Gears.svelte`, `gears/Rack.svelte` say
	 * why), so the clock is here, one property written on the node per frame:
	 * `--phi`, transform only.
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

	/** Is the gear *seen* — the floor's empty value with nothing live over it? */
	export let up = false;
	/** `prefers-reduced-motion: reduce` — stand it still (a cut, not a fade). */
	export let still = false;

	let node;
	let phase = 0;

	onMount(() => {
		/** **A frame that throws is a bad frame, not the end of the clock** —
		 *  `Machine.svelte:433`'s shape, the one this file's clock was missing: the
		 *  work in a `try`, the next frame owed by the `finally`, and the burn said
		 *  with its stack and then throttled. A dead gear is a floor that never turns
		 *  again; a silent one is a room that cannot say why. */
		let burnt = 0;
		const BURN_QUIET_MS = 5000;
		let said = -Infinity;
		let last = performance.now();
		let raf = 0;
		const tick = (now) => {
			try {
				const dt = now - last;
				last = now;
				// **a floor behind a cover is not looked at**: the clock stands still
				// while the gear is not the face — the same rule the ink's fade obeys
				if (!still && up) {
					phase = (phase + dt / 9000) % 1;
					// the machine's own idiom: one property, written on the node
					node?.style.setProperty("--phi", String(phase));
				}
				burnt = 0;
			} catch (e) {
				if (now - said >= BURN_QUIET_MS) {
					said = now;
					console.error(`the idle gear's frame threw (${++burnt} in a row); still turning`, e);
				} else burnt++;
			} finally {
				raf = requestAnimationFrame(tick);
			}
		};
		raf = requestAnimationFrame(tick);
		return () => cancelAnimationFrame(raf);
	});
</script>

<!-- **Drawn by the stage's floor layer** (`VidniStage.svelte`, §7.5): the idle
     channel's empty value, painted first like every other floor layer and seen
     while it is the top (`vidni.js::top_of`). The floor is always in the room —
     a pin has the standing of a cast — so what `up` switches is the ink and the
     clock: a gear behind a cover is the floor, not a face, and it does not turn
     for a room nobody is looking at. Its clock therefore starts from the first
     tooth on every return, which is invisible — 17 identical teeth are symmetric
     at any phase, and it arrives through the house's fade rather than landing at
     full ink. -->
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
