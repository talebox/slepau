<script>
	/**
	 * **The public mark**: this note is shared with `public` — anyone with the
	 * link (`apps/chunk/home.html`, `docs/notes.md`) — drawn in the house's own
	 * stroke vocabulary (a 24-box, round caps, 1.7, `currentColor`), the same
	 * hand as `PeopleMark.svelte` and `LyraMark.svelte`.
	 *
	 * **A globe, never a face.** A person's disc is a filled circle in the hue
	 * their name draws (`UserImg.svelte`), and drawing `public` as such a disc
	 * is exactly the wrong reading the owner saw: `public` is not one of the
	 * people a note is shared with, it is *everyone*, and the mark must say so
	 * at a glance. `aria-hidden` like every other mark; the sentence a screen
	 * reader (and a hover) gets is the stack's own `title`
	 * (`FaceStack.svelte`, `public.js::public_sentence`).
	 */
	export let size = 22
</script>

<svg
	class="public-mark"
	width={size}
	height={size}
	viewBox="0 0 24 24"
	aria-hidden="true"
	fill="none"
	stroke="currentColor"
	stroke-width="1.7"
	stroke-linecap="round"
	stroke-linejoin="round"
>
	<!-- the globe: the whole world is who can reach it -->
	<circle cx="12" cy="12" r="9.2" />
	<path d="M2.8 12h18.4" />
	<path
		d="M12 2.8c2.5 2.6 3.9 5.8 3.9 9.2s-1.4 6.6-3.9 9.2c-2.5-2.6-3.9-5.8-3.9-9.2S9.5 5.4 12 2.8z"
	/>
</svg>

<style>
	.public-mark {
		display: block;
		flex: 0 0 auto;
	}
</style>
