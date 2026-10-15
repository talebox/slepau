<script>
	/**
	 * **The composer row's first slot: the attach clip, and the emoji door.**
	 *
	 * One slot, two verbs, and **width decides which emoji door there is**
	 * (`lib/emoji.js` says why width and not pointer). Tapped, the clip opens
	 * the attach surface (the media picker, whose own Upload door is the file
	 * picker); held on a screen too narrow for a fifth box, it opens the emoji
	 * surface — `@comps/Emojis.svelte`, already the family's phone-`full`
	 * share (`Modal`'s `full`). On a wide screen the emoji door is a mark of
	 * its own beside the clip, and the long-press does nothing.
	 *
	 * The hold is `lib/press.js`'s `long_press` — one `use:` action over the
	 * surface, the same idiom the message's own press rules use. It **owns the
	 * click**, so the click the browser lands after a hold cannot also fire
	 * the clip's ordinary door: a hold opens one surface, never two.
	 *
	 * The width is measured here from the viewport (a `matchMedia` on the row's
	 * own line), never by a `<svelte:window>` hook: the app has exactly one of
	 * those, and it is the App's own (`acts.test.js`).
	 */
	import { onMount } from "svelte"

	import Emojis from "@comps/Emojis.svelte"

	import { EMOJI_BUTTON_AT, emoji_door } from "./lib/emoji.js"
	import { long_press } from "./lib/press.js"

	/** The clip's ordinary verb — the composer opens its attach surface. */
	export let on_click = () => {}
	/** A picked emoji, for the composer to put in the body at the caret. */
	export let on_emoji = () => {}

	/** The row's width in px (`lib/emoji.js::emoji_door`), read from the
	 *  viewport: `innerWidth` at init, and re-read when the row crosses its own
	 *  line — the only moment the door can change. */
	let width = typeof window === "undefined" ? 0 : window.innerWidth
	$: own_button = emoji_door(width) === "button"

	onMount(() => {
		if (typeof window === "undefined") return
		const mq = window.matchMedia?.(`(min-width: ${EMOJI_BUTTON_AT}px)`)
		if (!mq) return
		const on = () => (width = window.innerWidth)
		mq.addEventListener?.("change", on)
		return () => mq.removeEventListener?.("change", on)
	})

	/** The emoji surface is up (`@comps/Emojis.svelte`). */
	let open = false

	function pick(emoji) {
		open = false
		on_emoji(emoji)
	}
</script>

<button
	class="attach"
	title="Attach files"
	aria-label="Attach files"
	use:long_press={{ on_click, on_press: own_button ? undefined : () => (open = true) }}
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
	<button class="emoji-btn" title="Emoji" aria-label="Emoji" on:click={() => (open = true)}>
		<svg class="emoji-mark" viewBox="0 0 24 24" aria-hidden="true">
			<circle cx="12" cy="12" r="9" />
			<circle cx="9" cy="10" r="1.1" fill="currentColor" stroke="none" />
			<circle cx="15" cy="10" r="1.1" fill="currentColor" stroke="none" />
			<path d="M8.2 14.3a4.2 4.2 0 0 0 7.6 0" />
		</svg>
	</button>
{/if}
{#if open}
	<!-- **The one shared surface**, phone-`full` on its own (`Emojis.svelte`).
	     A pick is the composer's to place; this closes behind it. -->
	<Emojis on_emoji_selected={pick} on_close={() => (open = false)} />
{/if}
