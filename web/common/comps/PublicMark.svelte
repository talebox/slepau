<script>
	/**
	 * **The public mark**: this note is shared with `public` — anyone with the
	 * link (`apps/chunk/home.html`, `docs/notes.md`) — drawn in the house's own
	 * stroke vocabulary (a 24-box, round caps, 1.7, `currentColor`), the same
	 * hand as `PeopleMark.svelte` and `LyraMark.svelte`.
	 *
	 * **A link, never a face.** A person's disc is a filled circle in the hue
	 * their name draws (`UserImg.svelte`), and the mark stands in that same row
	 * of discs (`FaceStack.svelte`) — so a *round* glyph (the globe this
	 * replaces) read as one more face, which is the wrong reading: `public` is
	 * not one of the people a note is shared with, it is *everyone*. A link
	 * says what the sharing actually is and looks like nothing else in the
	 * row: a public note is one anyone holding its link can open
	 * (`public.js::public_sentence`), a chain's two hooks through one bar, with
	 * no circle to be mistaken for a disc, legible at the ~22px a corner is.
	 * `aria-hidden` like every other mark; the sentence a screen reader (and a
	 * hover) gets is the stack's own `title` (`FaceStack.svelte`,
	 * `public.js::public_sentence`).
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
	<!-- the link: anyone who holds it can open the note, no circle in sight -->
	<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
	<path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
</svg>

<style>
	.public-mark {
		display: block;
		flex: 0 0 auto;
	}
</style>
