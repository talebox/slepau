<script>
	/**
	 * **Lyra's own mark** (`docs/ui/plan.md` §The chat's own silence): the lyre she
	 * is named for, drawn in the house's own stroke vocabulary — a 24-box, round
	 * caps, 1.7, in `currentColor` — the same hand as `PeopleMark.svelte` beside her
	 * in the drawer's head, and as the composer's own marks.
	 *
	 * **Ink, not a plate** (the owner's ask, 2026-09-28: *can we make lyra's icon
	 * not be filled with a color*): her mark was a disc of the island's own hue
	 * with the lyre cut out of it, and a fill is a colour that stands still while
	 * everything around it moves — a row's hover, its lit state, its being dimmed
	 * all reach a mark drawn in `currentColor`, and none of them reached a plate
	 * that stayed the same teal on every surface.
	 *
	 * The mark is a drawing, never a name: `aria-hidden`, and whoever draws it
	 * keeps her name beside it (`Switcher.svelte`, `ConvRow.svelte`,
	 * `Sidebar.svelte`'s fresh-thread row).
	 */
	export let size = 18
</script>

<svg
	class="lyra-mark"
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
	<!-- the lyre, in the app's own 24-box — the same box `PeopleMark.svelte`
	     draws the household in, so the two read as one hand -->
	<path d="M8.6 17.4C6.4 15.8 5.2 13.4 5.2 10.8 5.2 8.6 6 6.6 7.4 5.2" />
	<path d="M15.4 17.4c2.2-1.6 3.4-4 3.4-6.6 0-2.2-.8-4.2-2.2-5.6" />
	<path d="M6.6 6.6h10.8" />
	<path d="M9.2 6.6l.9 10.6" />
	<path d="M14.8 6.6l-.9 10.6" />
	<path d="M8.6 17.4c.7 1.6 2 2.6 3.4 2.6s2.7-1 3.4-2.6" />
</svg>

<style>
	.lyra-mark {
		display: block;
		flex: 0 0 auto;
	}
</style>
