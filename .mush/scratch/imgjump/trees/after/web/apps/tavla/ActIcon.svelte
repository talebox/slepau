<script>
	/**
	 * **An act's mark, drawn** (`docs/ui/plan.md` §The chat's own silence): the
	 * house's own icon vocabulary, the composer's `send-mark`/`stop-mark`
	 * kin. Every act keeps its name in a `title`/`aria-label` on whatever
	 * button holds this; the mark itself is `aria-hidden`.
	 *
	 * `queued` is the clock a message waiting to be sent wears, in the time's
	 * own slot.
	 */
	export let id
	export let size = 16
</script>

<svg
	class="act-mark"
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
	{#if id === "copy"}
		<rect x="9" y="9" width="11" height="11" rx="2" />
		<path d="M5 15V6a2 2 0 0 1 2-2h9" />
	{:else if id === "retry" || id === "again"}
		<path d="M20.5 11.5a8.5 8.5 0 1 0-2.4 6.4" />
		<path d="M20.5 5.5v6h-6" />
	{:else if id === "edit"}
		<path d="M4.5 19.5h4l10-10a2.83 2.83 0 0 0-4-4l-10 10z" />
		<path d="M13.5 6.5l4 4" />
	{:else if id === "reply"}
		<path d="M9 15.5L4 10.5l5-5" />
		<path d="M4 10.5h9.5a5.5 5.5 0 0 1 5.5 5.5v1" />
	{:else if id === "delete"}
		<path d="M4 7h16" />
		<path d="M9.5 7V4.5h5V7" />
		<path d="M6.5 7l1 13h9l1-13" />
	{:else if id === "queued"}
		<circle cx="12" cy="12" r="8.5" />
		<path d="M12 7.5V12l3.2 2" />
	{/if}
</svg>

<style>
	.act-mark {
		display: block;
		flex: 0 0 auto;
	}
</style>
