<script>
	/**
	 * **A tavla record, rendered in place** — the seam's one `Inline`
	 * (`island.js`, `@stores/registry`'s tavla `inline`): a chat's card
	 * (`InlineChat.svelte`) for a two-quint conversation id, a message's
	 * (`InlineMessage.svelte`) for a four-quint node key. The id's own shape
	 * settles which (`@utils/resolve`'s `CANDIDATES`), so the caller hands the
	 * id and this draws the one record it names — and `ready`/`fallback` are
	 * forwarded, so `@comps/Resolve.svelte` hears whichever view answered.
	 */
	import InlineChat from "./InlineChat.svelte"
	import InlineMessage from "./InlineMessage.svelte"

	export let id
	export let text = undefined
	export let caption = undefined

	// A node key is four words, a conversation two (`lib/ids.js`).
	$: message = (id ?? "").split("_").length === 4
</script>

{#if message}
	<InlineMessage {id} {caption} on:ready on:fallback />
{:else}
	<InlineChat {id} {text} {caption} on:ready on:fallback />
{/if}
