<script>
	/**
	 * **The gutter's `⋯`** — the acts behind the hand, on a desk.
	 *
	 * It floats in the message's own outer gutter (the empty margin beside the
	 * log column): absolutely placed, so it costs the flow nothing, and at the
	 * same reach every time. Quiet until the hand comes to the message, which
	 * is what a desk's hover is for; a right-click anywhere on the message
	 * opens the same menu (`lib/press.js`), and on a finger the acts are the
	 * header's selection mode instead — there is no hover to find this with.
	 */
	import { anchor_below } from "./lib/press.js"

	/** `lib/acts.js::acts_of(msg, …)` — empty means no mark at all: a button
	 *  that opens nothing is a lie about what a message can do. */
	export let items = []
	/** `lib/acts.js::side_of(msg, …)`: mine in the right gutter, somebody
	 *  else's in the left. */
	export let side = "right"
	/** Is this message's menu open? (`App.svelte` holds it, by place in the
	 *  log — the pending→saved settle rebuilds the message, not the state.) */
	export let open = false
	/** The button's own name: which message these acts are about
	 *  (`lib/acts.js::stamp_said`). */
	export let say = "Message actions"
	/** Told an anchor `{x, y}` where the menu should stand. */
	export let on_acts = () => {}
</script>

{#if items.length}
	<button
		class="gutter-act"
		class:left={side === "left"}
		title={say}
		aria-label={say}
		aria-haspopup="menu"
		aria-expanded={open}
		on:click={(e) => on_acts(anchor_below(e.currentTarget))}
	>⋯</button>
{/if}
