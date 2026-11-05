<script>
	/**
	 * **The composer row's first slot: the attach clip, and the emoji door.**
	 *
	 * One slot, two verbs, and **width decides which emoji door there is**
	 * (`lib/emoji.js` says why width and not pointer). Tapped, the clip opens
	 * the attach surface (the media picker, whose own Upload is the
	 * **library's** door — a batch there becomes records to pick, never
	 * attachments); held on a screen too narrow for a fifth box, it opens the
	 * emoji surface — `@comps/Emojis.svelte`, already the family's phone-`full`
	 * share (`Modal`'s `full`). On a wide screen the emoji door is a mark of
	 * its own beside the clip, and the long-press does nothing.
	 *
	 * The hold is `lib/press.js`'s `long_press` — one `use:` action over the
	 * surface, the same idiom the message's own press rules use. It **owns the
	 * click**, so the click the browser lands after a hold cannot also fire
	 * the clip's ordinary door: a hold opens one surface, never two.
	 *
	 * The width is the row's own (`bind:clientWidth` on `.composer-row`), handed
	 * in as a prop — never a `<svelte:window>` hook (the app has exactly one of
	 * those, and it is the App's own, `acts.test.js`) — so this stays a
	 * prop-driven component a cell can mount.
	 *
	 * **Which surface is up is the store's, never this door's**
	 * (`store/panels.js`): the phone's back gesture is a `popstate` on the
	 * window, so a picker a door can open on its own is a picker the back
	 * gesture walks out from under instead of closing (the owner's report,
	 * 2026-11-10 — the media picker, and this one behind it).
	 */
	import Emojis from "@comps/Emojis.svelte"

	import { emoji_door } from "./lib/emoji.js"
	import { long_press } from "./lib/press.js"
	import { close_panel, open_panel, panel$ } from "./store/panels.js"

	/** The clip's ordinary verb — the composer opens its attach surface. */
	export let on_click = () => {}
	/** A picked emoji, for the composer to put in the body at the caret. */
	export let on_emoji = () => {}
	/** The row's width in px (`lib/emoji.js::emoji_door`): the space the
	 *  words have left. `0` until the row has been measured is the narrow one. */
	export let width = 0

	$: own_button = emoji_door(width) === "button"

	function pick(emoji) {
		close_panel()
		on_emoji(emoji)
	}
</script>

<button
	class="attach"
	title="Attach files"
	aria-label="Attach files"
	use:long_press={{ on_click, on_press: own_button ? undefined : () => open_panel("emoji") }}
>
	<!-- The clip that means Attach, drawn: the plane's own kin, in the 24-box
	     the house draws every mark in. The path is the wire in its own frame —
	     a run down, the wrap that makes it a clip, a turn, the inner run — and
	     the transform stands that frame's middle (12, 11.25) on the box's, on
	     the diagonal the plane leans along. -->
	<svg class="attach-mark" viewBox="0 0 24 24" aria-hidden="true">
		<g transform="translate(12 12) rotate(45) scale(1.09) translate(-12 -11.25)">
			<path d="M8.4 4V14.9a3.6 3.6 0 0 0 7.2 0V7.6a1.8 1.8 0 0 0-3.6 0v4.9" />
		</g>
	</svg>
</button>
{#if own_button}
	<!-- Room for it: the fifth mark stands beside the clip on a wide row. -->
	<button class="emoji-btn" title="Emoji" aria-label="Emoji" on:click={() => open_panel("emoji")}>
		<svg class="emoji-mark" viewBox="0 0 24 24" aria-hidden="true">
			<circle cx="12" cy="12" r="9" />
			<circle cx="9" cy="10" r="1.1" fill="currentColor" stroke="none" />
			<circle cx="15" cy="10" r="1.1" fill="currentColor" stroke="none" />
			<path d="M8.2 14.3a4.2 4.2 0 0 0 7.6 0" />
		</svg>
	</button>
{/if}
{#if $panel$ === "emoji"}
	<!-- **The one shared surface**, phone-`full` on its own (`Emojis.svelte`).
	     A pick is the composer's to place; this closes behind it — and back
	     closes it too, because the store is what draws it (`store/panels.js`). -->
	<Emojis on_emoji_selected={pick} on_close={close_panel} />
{/if}
