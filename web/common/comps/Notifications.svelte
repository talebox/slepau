<script context="module">
	/**
	 * The stack's own card, named at module scope so the name resolves before
	 * any instance renders it: `{card: "upload"}` is what `stores/media.ts`
	 * says, and the view it means is here, in the stack that draws it — never
	 * in a shared store (`./cards.js`).
	 */
	import Upload from "./Upload.svelte";
	import { register_card } from "./cards.js";

	register_card("upload", Upload);
</script>

<script>
	/**
	 * The bottom-left stack: every notification the island put in
	 * (`common/stores/notifications.ts`), newest keyed by its own id, each
	 * replacing its node in place when it is said again.
	 *
	 * A notification whose `value` is a **shape** rather than a sentence names
	 * its own renderer — but only by **name** (`card: "upload"`), resolved
	 * here at render time against `./cards.js`: a shared store that imported a
	 * component is what took lane 2 down (`beba0b6d`), and importing an
	 * island's card *here* would drag that island's whole closure into every
	 * island that mounts the stack. So the stack registers its own card (the
	 * module script above), and an island registers its own
	 * (`apps/kurji/Index.svelte`'s `"ingest"`). The notification's id is
	 * handed to the renderer, which reads its own entry out of the store by
	 * that id, because the store updates one object in place and a prop the
	 * keyed `{#each}` never saw change would never re-render. Everything else
	 * keeps the plain sentence it always was.
	 */
	import { notifications } from "../stores/notifications";
	import { card_of } from "./cards.js";
	import { slide } from "svelte/transition";
</script>

<div class="container fc" role="status">
	{#each Object.values($notifications) as n (n.id)}
		{@const card = card_of(n.card)}
		<div class={`notification ${n.type}`} class:card={!!card} transition:slide>
			{#if card}
				<svelte:component this={card} id={n.id} />
			{:else}
				{n.value}
			{/if}
		</div>
	{/each}
</div>

<style>
	.container {
		position: fixed;
		/* The ladder's toast level (`--z-toast`, `water.css`): above the furniture
		   it would otherwise hide behind, under the veil. */
		z-index: var(--z-toast);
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
