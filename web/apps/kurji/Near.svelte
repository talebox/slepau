<script>
	/**
	 * Ask later: render the slot only once this element is near the viewport.
	 *
	 * The room's pictures are one ask per tile, and a browse slice is up to
	 * `STEP` (240) tiles — so a first screen that paints 25 tiles used to ask
	 * the picture door ~142 times before the person could look around
	 * (`docs/ui/audit_feel.md` §3.2; the owner's own box: 356 thumb asks in one
	 * second, 5,433 over four days). `Near` is the room's answer: **a cell
	 * keeps its own box** — the flow's `--ar` and the field's measured tracks
	 * are the layout, and a cell's picture is not — while the picture itself
	 * (a `Media` tile, an attic `Thumb`) mounts only when the cell comes
	 * within `ASK_MARGIN` of the viewport (`lens.js`: one screen above and
	 * below, so at most three screens' worth of pictures are wanted at once).
	 *
	 * Latched on purpose: once a cell has asked, scrolling away and back does
	 * not ask again, and the elements keep their own `loading="lazy"` as the
	 * second, honest line of defence.
	 *
	 * The wrapper is also the cell's picture box, and it is the *only* box the
	 * picture states get (`docs/ui/interiors.md`: form carries the meaning;
	 * words are for what a person must read).
	 * Two hooks, zero extra nodes:
	 *
	 * - `class:ask` — the latch, for CSS. The browse cells paint their arrival
	 *   sweep and their terminal veils with this wrapper's `::before`/
	 *   `::after` (`Room.svelte`), so a cell outside the near window is a
	 *   *static* glyph: nothing animates that the observer has not opened.
	 * - `said` — the picture box's accessible name, handed by the host
	 *   (`Room`'s `picture_said`): with it the wrapper is the image
	 *   (`role="img"`), so assistive tech hears the state and the element
	 *   inside never falls back to a file's name. Empty means the box is not
	 *   an image (the field's counter cells ask for no such label).
	 *
	 * `root: null` — the viewport, with the scroller's own clip applied — so a
	 * cell deep in a scroll container (`.main`, `.gridwrap`) is measured
	 * against the screen the person is actually looking at, never against the
	 * box's scroll offset. The observer is only ever about the *ask*: nothing
	 * here paints, animates, or moves a box.
	 */
	import { onDestroy } from "svelte";
	import { ASK_MARGIN } from "./lens";

	export let margin = ASK_MARGIN;
	/** The picture box's accessible name — `""` when this box is not one. */
	export let said = "";

	let near = false;
	/** The wrapper, handed to the slot (`let:box`): the picture's own
	 * measurement is taken against the box the flow really paints. */
	let el;
	let io;

	function watch(node) {
		// No observer (a test harness, an old browser): ask now rather than
		// never — the honest degrade is the old behaviour, not an empty room.
		if (typeof IntersectionObserver === "undefined") {
			near = true;
			return;
		}
		io = new IntersectionObserver(
			(entries) => {
				for (const e of entries) {
					if (!e.isIntersecting) continue;
					near = true;
					io.disconnect();
					io = undefined;
					return;
				}
			},
			{ rootMargin: margin }
		);
		io.observe(node);
	}

	onDestroy(() => io?.disconnect());
</script>

<div
	class="near"
	class:ask={near}
	bind:this={el}
	role={said ? "img" : undefined}
	aria-label={said || undefined}
	use:watch
>
	{#if near}<slot box={el} />{/if}
</div>

<style>
	/* The wrapper is not a box of its own: it takes the cell's inner size, so
	   the flow's `--ar` cells and the field's measured cells keep the layout
	   they had, and only the ask is late. It is *stacked above* the cell's own
	   tile (`.own`/`.glyph`, absolutely positioned before it in the DOM) —
	   the member's tile is the ground the picture lands on, never a badge over
	   it. */
	.near {
		display: block;
		position: relative;
		z-index: 1;
		width: 100%;
		height: 100%;
	}
</style>
