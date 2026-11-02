<script>
	/**
	 * Ask later: render the slot only once this element is near the viewport.
	 *
	 * The room's pictures are one ask per tile, and a browse slice is up to
	 * `STEP` (240) tiles — so a first screen that paints 25 tiles used to ask
	 * the picture door ~142 times before the person could look around
	 * (`docs/ui/plan.md` §Owed; the owner's own box: 356 thumb asks in one
	 * second, 5,433 over four days). `Near` is the room's answer: **a cell
	 * keeps its own box** — the flow's `--ar` and the field's measured tracks
	 * are the layout, and a cell's picture is not — while the picture itself
	 * (a `Media` tile, an attic `Thumb`) mounts only when **the cell's own box
	 * comes into the viewport**.
	 *
	 * **One screen each way, asked early on purpose.** The band is
	 * `lens.js`'s `ASK_MARGIN` (`"100% 0px"`, "at most three screens' worth of
	 * pictures") — a picture the hand is about to reach is worth fetching now,
	 * so the cell it lands on has bytes instead of a placeholder (owner,
	 * 2026-11-02: *bring back the optimistic fetch for scrolling*). It is
	 * bounded because a browse slice is up to 240 tiles.
	 *
	 * **And it is optimism, not a promise**: with `root: null` over a pane that
	 * scrolls (`.main`, `.gridwrap`) the browser clips the expanded root to the
	 * scroller, so in that pose the margin asks nothing — measured on the `+`
	 * scratch's wall (1,441 records, 1400×933, cache disabled): 340 visible,
	 * 340 latched, none above or below, the same at `100%`, 144px and `0`
	 * (mush #63). The margin stays for the poses where the observer does get
	 * the window — and the host's own band is the road that works in a
	 * scrolling pane: `eager` below.
	 *
	 * **`eager` is the host's word, and it is the one that carries a scroller.**
	 * `Room.svelte`/`Field.svelte` know `scrollTop`, `clientHeight` and their
	 * cells' px, so they compute `lens.js`'s `eager_band` and hand the cells
	 * inside it `eager` — a screen above and below the visible box, which is
	 * exactly the distance the observer's clip eats. Either road opens the same
	 * latch: the observer for what it can see, the band for what it cannot.
	 *
	 * Latched on purpose: once a cell has asked, scrolling away and back does
	 * not ask again, and the elements keep their own `loading="lazy"` as the
	 * second, honest line of defence.
	 *
	 * The wrapper is also the cell's picture box, and it is the *only* box the
	 * picture states get (`docs/ui/plan.md`: form carries the meaning;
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
	 * `root: null` — the viewport — so a cell deep in a scroll container
	 * (`.main`, `.gridwrap`) is measured against the screen the person is
	 * actually looking at, never against the box's scroll offset, and the
	 * `rootMargin` band widens that by a screen each way. The observer is only
	 * ever about the *ask*: nothing here paints, animates, or moves a box.
	 */
	import { onDestroy } from "svelte";

	import { ASK_MARGIN } from "./lens.js";

	/** The picture box's accessible name — `""` when this box is not one. */
	export let said = "";

	/** The host says this cell is inside the ask's band (`lens.js`'s
	 * `eager_band`): it asks now, without waiting to be seen. */
	export let eager = false;

	let near = false;
	/** The wrapper, handed to the slot (`let:box`): the picture's own
	 * measurement is taken against the box the flow really paints. */
	let el;
	let io;

	function ask() {
		if (near) return;
		near = true;
		io?.disconnect();
		io = undefined;
	}

	// The host's band, and it wins the race with the observer (a cell the band
	// covers may never intersect the clipped root at all).
	$: eager && ask();

	function watch(node) {
		// Already asked (the band got there first, or there is no observer in
		// this harness): nothing to watch for.
		if (near) return;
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
					ask();
					return;
				}
			},
			// **One screen each way** (`lens.js`'s `ASK_MARGIN`): a picture the
			// hand is about to reach is worth asking for now, so the cell it lands
			// on has its bytes. The band is bounded — three screens' worth of
			// pictures at most — because a slice can hold 240 tiles.
			{ rootMargin: ASK_MARGIN }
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
