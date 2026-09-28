<script>
	/**
	 * **Lyra's own mark** (`docs/ui/plan.md` §The chat's own silence): the box
	 * is a member like any other and every member wears a face — hers is the
	 * lyre she is named for, inked into a disc the way `UserImg` inks a
	 * person's own mark into theirs.
	 *
	 * **One hue, not a hash.** `UserImg` picks a person's disc out of their
	 * name; the box is not a name and needs none: her plate is the house's own
	 * hue at the paint kit's lightness (`--h` / `--paint-l`, the profile a
	 * face wears in either theme), so the same disc stands in the drawer, on
	 * her door, in the header's faces, among a screen's ticks and beside her words.
	 *
	 * `UserImg` draws a *person* — the disc their name hashes to, the same one
	 * every other island shows them by — and this is not that: those rows draw
	 * people, these draw the box. The mark is `aria-hidden` (a drawing, never
	 * a name) and whoever draws it keeps her name beside it.
	 */
	export let size = 18
</script>

<svg
	class="lyra-mark"
	width={size}
	height={size}
	viewBox="0 0 48 48"
	aria-hidden="true"
	fill="none"
	stroke="var(--background, #fff)"
	stroke-width="1.6"
	stroke-linecap="round"
	stroke-linejoin="round"
>
	<circle class="disc" cx="24" cy="24" r="24" />
	<!-- the lyre, the 24-box the app's own marks are drawn in, centred in the
	     plate: 1.6 of that box's units is the 2.4 the plate wants at 1.5 -->
	<g transform="translate(24 24) scale(1.5) translate(-12 -12)">
		<path d="M8.6 17.4C6.4 15.8 5.2 13.4 5.2 10.8 5.2 8.6 6 6.6 7.4 5.2" />
		<path d="M15.4 17.4c2.2-1.6 3.4-4 3.4-6.6 0-2.2-.8-4.2-2.2-5.6" />
		<path d="M6.6 6.6h10.8" />
		<path d="M9.2 6.6l.9 10.6" />
		<path d="M14.8 6.6l-.9 10.6" />
		<path d="M8.6 17.4c.7 1.6 2 2.6 3.4 2.6s2.7-1 3.4-2.6" />
	</g>
</svg>

<style>
	.lyra-mark {
		display: block;
		flex: 0 0 auto;
		/* The plate's own edge, so a row of faces (`RoomChips.svelte`) gives
		   her the same 1px ring and overlap it gives every disc — and never a
		   rectangle around the glyph's box. */
		border-radius: 999px;
	}

	.disc {
		fill: oklch(var(--paint-l, 0.55) 0.16 var(--h, 150));
	}
</style>
