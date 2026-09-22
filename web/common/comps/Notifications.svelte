<script>
	/**
	 * The bottom-left stack: every notification the island put in
	 * (`common/stores/notifications.ts`), newest keyed by its own id, each
	 * replacing its node in place when it is said again.
	 *
	 * A notification whose `value` is a **shape** rather than a sentence names
	 * its own renderer: `card` is the component and the notification's id is
	 * handed to it (the ingest run card, `apps/kurji/Ingest.svelte` —
	 * `docs/ingest_status.md` §4b). The card reads its own entry out of the
	 * store by that id, because the store updates one object in place and a
	 * prop the keyed `{#each}` never saw change would never re-render.
	 * Everything else keeps the plain sentence it always was.
	 */
	import { notifications } from "../stores/notifications";
	import { slide } from "svelte/transition";
</script>

<div class="container fc" role="status">
	{#each Object.values($notifications) as n (n.id)}
		<div class={`notification ${n.type}`} class:card={n.card} transition:slide>
			{#if n.card}
				<svelte:component this={n.card} id={n.id} />
			{:else}
				{n.value}
			{/if}
		</div>
	{/each}
</div>

<style>
	.container {
		position: fixed;
		z-index: 4;
		left: 0;
		bottom: calc(var(--button-icon-size) + 30px);
		width: 10rem;
		gap: 0.5em;
	}
	.notification {
		border-radius: 5px;
		background: var(--selection);
		padding: 5px;
	}
	/* a card brings its own width: the strip is 10rem, the ingest bar needs
	   the room for both of its ends */
	.notification.card {
		width: max-content;
	}
	.error {
		background: #f008;
	}
</style>
