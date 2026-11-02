<script>
	/**
	 * The room itself, past the gate: the head, the canvas, the ledger.
	 *
	 * It starts the store's one loop here rather than at import, because an
	 * island's store is loaded before anyone has been asked who they are —
	 * and a room nobody may enter should not be asking the log anything. It
	 * releases that loop in `onDestroy`, which is the other half of the same
	 * fact: an unmounted room is asking nothing.
	 *
	 * One error surface for the whole gather: a line above the paint, with the
	 * paint still under it. A failed poll is not an empty room.
	 */
	import Head from "./Head.svelte";
	import Canvas from "./Canvas.svelte";
	import Ledger from "./Ledger.svelte";
	import Error from "./Error.svelte";
	import Offline from "@comps/Offline.svelte";
	import { onDestroy } from "svelte";
	import { room$, start, stop } from "./store";

	start();
	// The island's half of the destroy contract: without this the module's
	// loop keeps asking the log from a room nobody is in (docs/ui/plan.md §Owed,
	// V1 — 9 requests every 30 s, forever). `stop` is the store's, so leaving is
	// the same fact as arriving, and crossing back re-holds the loop.
	onDestroy(stop);
</script>

<Head />

{#if $room$.offline}
	<!-- The box isn't there: one sentence, and the paint (last-known) if
	     there is one under it. Not the log's refusal line — this isn't the
	     log saying no (`Offline.svelte`, `@utils/offline`). -->
	<Offline />
{:else if $room$.err}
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
