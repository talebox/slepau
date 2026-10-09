<script>
	/**
	 * **The household mark** — one figure and the second behind it, drawn in
	 * the house's own stroke vocabulary (a 24-box, round caps, 1.7) for the
	 * `People` destination in the drawer's head (`Switcher.svelte`) and for the
	 * `New group chat` door at that tab's foot (`Sidebar.svelte`), so the two
	 * say the same thing at a glance.
	 *
	 * **Drawn, never a dingbat**: a `+` typed into the words renders as
	 * whatever the platform's font feels like (the house's own lesson —
	 * `kurji/Tabs.svelte`'s pencil came out a paperclip in the owner's crop).
	 * `plus` adds the third stroke that turns the household into *one more of
	 * them* — the door that starts a group.
	 */
	export let size = 20
	export let plus = false
</script>

<svg
	class="people-mark"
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
	<circle cx="8.6" cy="8.6" r="3.3" />
	<path d="M3 19.9c0-3.1 2.6-5.7 5.7-5.7s5.7 2.6 5.7 5.7" />
	<path d="M14.8 15.2c1.9.6 3.2 2.4 3.2 4.3" />
	{#if plus}
		<!-- The new reading: one more of them, not a second head. -->
		<path d="M18.9 3.6v4.6M16.6 5.9H21.2" />
	{/if}
</svg>

<style>
	/* No `display` of its own: the mark stands in flex rows (the switcher's
	   buttons, a drawer row), which blockify it — and a `display` here would
	   fight `Switcher.svelte`'s rule that shows the marks on a touch screen
	   line and hides them on a desk. */
	.people-mark {
		flex: 0 0 auto;
	}
</style>
