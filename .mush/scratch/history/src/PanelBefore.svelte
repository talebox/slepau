<script>
	// Today's shape: `Edit.svelte` at HEAD's own `div.history-c` around the same
	// listing (its CSS is in the entry). No Escape here — the fixture has no
	// editor keydown, and that is the whole difference the after arm adds.
	import History from "../pages/History.svelte"

	export let id
	export let on_close = () => {}

	let open = true
	const close = () => {
		open = false
		on_close()
	}
</script>

{#if open}
	<div class="history-c">
		<History {id} embedded on:close={close} />
	</div>
{/if}
