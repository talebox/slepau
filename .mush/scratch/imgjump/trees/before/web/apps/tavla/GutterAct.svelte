<script>
	/**
	 * **The mark in the message's own corner** — the acts behind the hand, on a
	 * desk.
	 *
	 * It stands just outside the block it belongs to — **inside** that block, as
	 * its last child (`UserMessage.svelte`'s `.band` and `.edit-box`,
	 * `AssistantMessage.svelte`'s `.plate`), because from the row it can see only
	 * the row's edges — ~10px from that block's own **top corner**, on the side
	 * that faces the middle of the conversation (the owner's ruling, 2026-10-04:
	 * *shouldn't it show Next to the user's message so if message is on left side
	 * it shows on top right corner + 10 x px and vice versa*): a left-hand block
	 * wears it on its right, a right-hand block on its left, and never over the
	 * words. Absolutely placed, so it costs the block's flow nothing. **Which**
	 * corner, and how high the mark stands, is the sheet's (`index.scss`) — keyed
	 * on the **row's shape**, never on `lib/acts.js::side_of`, whose right gutter
	 * her 1:1 mark shared while her words stood on the left.
	 *
	 * Quiet until the hand comes to the message, which is what a desk's hover is
	 * for; a right-click anywhere on the message opens the same menu
	 * (`lib/press.js`), and on a finger the acts are the header's selection mode
	 * instead — there is no hover to find this with (`index.scss`'s `any-hover`
	 * block is where the mark goes for that).
	 */
	import { anchor_below } from "./lib/press.js"

	/** `lib/acts.js::acts_of(msg, …)` — empty means no mark at all: a button
	 *  that opens nothing is a lie about what a message can do. */
	export let items = []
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
		title={say}
		aria-label={say}
		aria-haspopup="menu"
		aria-expanded={open}
		on:click={(e) => on_acts(anchor_below(e.currentTarget))}
	>⋯</button>
{/if}
