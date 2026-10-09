<script>
	/**
	 * A grey check while a note's write waits in the journal, a filled one for a
	 * moment after the owner acks it.
	 *
	 * Renders nothing in a plain browser: no journal, so no promise to make.
	 */
	import { onDestroy } from "svelte";
	import { in_app, is_pending, pending$ } from "@stores/bridge";

	export let id = undefined;

	/** How long the filled check lingers after the journal lets go */
	const acked_ms = 5000;
	let pending = false,
		acked = false,
		clear;

	function update(p) {
		// pending -> not pending means the owner took it; say so, briefly
		if (pending && !p) {
			acked = true;
			clearTimeout(clear);
			clear = setTimeout(() => (acked = false), acked_ms);
		}
		pending = p;
	}
	$: update(in_app && !!id && is_pending($pending$, `chunks/${id}`));
	onDestroy(() => clearTimeout(clear));
</script>

{#if pending || acked}
	<div
		class="check"
		class:pending
		title={pending ? "Saved here, waiting to sync" : "Synced home"}
	>
		{#if pending}
			<svg fill="currentColor" viewBox="0 0 16 16">
				<path
					d="M13.854 3.646a.5.5 0 0 1 0 .708l-7 7a.5.5 0 0 1-.708 0l-3.5-3.5a.5.5 0 1 1 .708-.708L6.5 10.293l6.646-6.647a.5.5 0 0 1 .708 0z"
				/>
			</svg>
		{:else}
			<svg fill="currentColor" viewBox="0 0 16 16">
				<path
					d="M16 8A8 8 0 1 1 0 8a8 8 0 0 1 16 0zm-3.97-3.03a.75.75 0 0 0-1.08.022L7.477 9.417 5.384 7.323a.75.75 0 0 0-1.06 1.06L6.97 11.03a.75.75 0 0 0 1.079-.02l3.992-4.99a.75.75 0 0 0-.01-1.05z"
				/>
			</svg>
		{/if}
	</div>
{/if}

<style>
	.check {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 32px;
		height: 32px;
		padding: 6px;
		color: #27af49;
	}
	/* Grey until it's really home */
	.check.pending {
		color: #888;
	}
	.check svg {
		width: 100%;
		height: 100%;
	}
</style>
