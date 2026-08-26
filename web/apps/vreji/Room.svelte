<script>
	/**
	 * The room itself, past the gate: the head, the canvas, the ledger.
	 *
	 * It starts the store's one loop here rather than at import, because an
	 * island's store is loaded before anyone has been asked who they are —
	 * and a room nobody may enter should not be asking the log anything.
	 *
	 * One error surface for the whole gather: a line above the paint, with the
	 * paint still under it. A failed poll is not an empty room.
	 */
	import Head from "./Head.svelte";
	import Canvas from "./Canvas.svelte";
	import Ledger from "./Ledger.svelte";
	import Error from "./Error.svelte";
	import { room$, start } from "./store";

	start();
</script>

<Head />

{#if $room$.err}
	<Error err={$room$.err}>The log isn't answering: </Error>
{/if}

{#if $room$.data}
	<!-- A repaint never blanks: while a new question is in flight the old
	     answer stays, dimmed, until the new one lands. -->
	<div class="body" class:stale={$room$.stale}>
		<!-- The ledger rides inside the canvas grid (its left column, under
		     the paint) — see Canvas.svelte for why. -->
		<Canvas>
			<Ledger />
		</Canvas>
	</div>
{/if}
