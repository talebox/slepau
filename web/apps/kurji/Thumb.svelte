<script context="module">
	/**
	 * Answers that outlive the component — the page session, like `Media`'s
	 * own `upgraded$` pin. A tile that scrolls out and back (the flow's own
	 * window, `lens.js`'s `flow_step`) is a settled tile: a `204`/`404` must
	 * not be asked again for it, and a picture comes back from the browser's
	 * own HTTP cache — the element re-fetches and fades it in.
	 */
	const settled = new Map()
</script>

<script>
	/**
	 * One grid cell's picture, asked for the cell's own rung and *reported*,
	 * never worn.
	 *
	 * The door is a *grid's* own (`attic::thumb`, `Wait::Cell` in
	 * `slepau/kurji/src/db/wait.rs`): it never holds a connection for a
	 * build, so its cold answer is `202 + Retry-After` and the cell has to
	 * show a picture is coming rather than wear a hole. The ask is made from
	 * here rather than left to the browser for exactly that reason: an
	 * `<img>` can only say "error", and a browser paints what it likes on
	 * that — the torn-image glyph and the `alt` text over the cell's ground.
	 * So no request is ever made by an element that paints: [`thumb_probe`]
	 * asks, reads the status, honours the door's `Retry-After`, and only a
	 * `200` becomes an `<img>` — from an object URL, `alt=""`, so no failure
	 * can ever paint a message.
	 *
	 * **This component renders no box of its own**: the `{#if}` yields
	 * either nothing or the one `<img>` the picture is (as many or fewer
	 * nodes than the bare `<img>` the browse flow used to mount), and every
	 * placeholder state is painted by the cell's *existing* elements — its
	 * glyph (`Room`'s `.own`, from `lens.js`'s `KIND_GLYPH` and its hue)
	 * and the near wrapper's pseudo-elements (`Near`'s `::before`/`::after`,
	 * gated on the latch). Thousands of cells can be on screen at once; none
	 * of them buys a wrapper, a per-cell `<svg>` or a text node for its
	 * state.
	 *
	 * **Form carries the meaning; words are for what a person must read**
	 * (`docs/ui/interiors.md` — the doctrine this cell is the worked example
	 * of). So the component *dispatches* the state and the cell paints it:
	 *
	 * - **asking** — the door has not answered yet; the glyph and nothing
	 *   else. A wait shorter than `SLOW_MS` is not a claim (a cached thumb
	 *   lands in a frame or two and never shimmers).
	 * - **deriving** — the door said `202` (or the wait outlasted
	 *   `SLOW_MS`): `Room` marks the cell and the near wrapper's `::before`
	 *   runs the house's own arrival sweep (`Media`'s `.place.sweep`, same
	 *   1.6s, same reduced-motion refusal). Motion is the difference between
	 *   coming and settled.
	 * - **ready** — the picture, faded in over the glyph.
	 * - **none** — a real `204`: this kind has no thumb, ever. The glyph
	 *   *still* and quiet. Silence is the claim.
	 * - **gone** — a `404`: the bytes this record points at aren't there;
	 *   the cell's `::after` darkens it, the glyph barely there.
	 * - **failed** — the probe couldn't reach the door (a refusal, a
	 *   transport): shaded too, but shallower — no picture, and no claim
	 *   that the file is gone. The door's retry is a fresh mount (`Near`
	 *   latches nothing across a window move) or the page's own pull.
	 *
	 * No state paints a word. The file's name lives on the cell's `title`
	 * (`Room` passes `fact_title`), and assistive tech gets the state spelled
	 * deliberately (`Room`'s `picture_said` → `Near`'s `said`) — never the
	 * browser's fallback to the file name.
	 *
	 * The rung is the cell's own: the box is measured once, at mount, when
	 * `Near` has already decided it is worth asking for — `thumb_max` lands
	 * it on the planner's ladder (`attic.js`), so a 170px phone cell asks a
	 * 250 build where the door's default made every cell wait on 500².
	 */
	import { createEventDispatcher, onDestroy, onMount } from "svelte"
	import { thumb_href, thumb_max, thumb_probe } from "./attic"

	const dispatch = createEventDispatcher()

	/** The cell's content hash — the door's key. */
	export let b3
	/** The cell's picture box (`Near`'s wrapper, via its `let:box` slot prop):
	 * the rung is measured off the box the flow really paints. */
	export let box

	/** A skeleton is calm; the sweep is a claim. Only make it once it's true
	 * — a cached thumb landing in a frame or two never earns one. */
	const SLOW_MS = 400

	/** asking | deriving | ready | none | gone | failed | waiting */
	let state = "asking"
	/** The object URL of the bytes the door served, once they land. */
	let url
	let shown = false
	let slow_timer
	let ac
	let alive = true

	/** The session key: one look per box-size, per hash. */
	const key_of = (rung) => `${b3}|${rung}`

	/** Tell the cell what this look's state is (it paints it; we render
	 * nothing while there is no picture). */
	const say = (next) => {
		if (next === state) return
		state = next
		dispatch("state", { b3, said: next })
	}

	onMount(() => {
		// The box, as the flow really paints it — not the aspect-ratio guess.
		// `Near`'s wrapper takes the cell's own inner size.
		const rung = thumb_max(box?.clientWidth ?? 0, box?.clientHeight ?? 0, devicePixelRatio)
		const known = settled.get(key_of(rung))
		if (known) {
			say(known)
			return
		}
		ask(rung)
	})

	async function ask(rung) {
		say("asking")
		clearTimeout(slow_timer)
		slow_timer = setTimeout(() => {
			if (state === "asking") say("deriving")
		}, SLOW_MS)
		ac?.abort()
		ac = typeof AbortController === "undefined" ? null : new AbortController()
		let said
		try {
			said = await thumb_probe(thumb_href({ blake3: b3 }, rung), {
				signal: ac?.signal,
				stop: () => !alive,
				on_state: () => say("deriving"),
			})
		} catch {
			said = { said: "failed" }
		}
		clearTimeout(slow_timer)
		if (!alive) return
		say(said.said)
		if (said.said === "ready") {
			shown = false
			url = URL.createObjectURL(said.blob)
		} else if (said.said === "none" || said.said === "gone") {
			// Final for the session: the cell claims it, and a re-mount
			// (the flow's window) never asks a settled tile again.
			settled.set(key_of(rung), said.said)
		}
	}
	const landed = () => (shown = true)
	const broke = () => {
		// The bytes were reachable but couldn't be decoded: a refusal, not a
		// wait — the cell says it can't show this one.
		if (url) URL.revokeObjectURL(url)
		url = undefined
		say("failed")
	}

	onDestroy(() => {
		alive = false
		ac?.abort()
		clearTimeout(slow_timer)
		if (url) URL.revokeObjectURL(url)
	})
</script>

{#if url}
	<!-- `alt=""` on purpose: `Near`'s wrapper is the image (`role="img"` +
	     the state's own label), so this element can never fall back to the
	     file's name. -->
	<img class="look" class:shown src={url} alt="" on:load={landed} on:error={broke} />
{/if}

<style>
	/* The picture fades in over the member's own tile — a land, not a hole.
	   Absolutely placed against `Near`'s wrapper, which fills the cell. */
	.look {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		transition: opacity 0.25s ease;
	}
	.look:not(.shown) {
		opacity: 0;
	}
	@media (prefers-reduced-motion: reduce) {
		.look {
			transition: none;
		}
	}
</style>
