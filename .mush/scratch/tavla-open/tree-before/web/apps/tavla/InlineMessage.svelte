<script>
	/**
	 * **A message as a card**, inside another record's `/x/{key}` link
	 * (`@comps/Resolve.svelte`): the reply bar's own words and shape
	 * (`lib/reply.js::reply_said` over the box's `ReplyView`), so a message
	 * reads the same whether it is quoted under an answer or stands on its own
	 * in a note. The card *is* the link, so nothing inside it may be one.
	 *
	 * The words come from the box's own ask (`store/views.js::node_view`,
	 * `slepau/tavla`'s `messages/<key>`), which walks the caller's own
	 * conversations and nothing else — so a key in somebody else's chat finds
	 * nobody, and this says nothing rather than draw a card nobody owns
	 * (`fallback`: the resolution's plain link). That is the same shape
	 * `InlineChat.svelte` has, and for the same reason.
	 */
	import { createEventDispatcher } from "svelte"
	import UserImg from "@comps/UserImg.svelte"
	import LyraMark from "./LyraMark.svelte"
	import { face_of } from "./lib/rooms.js"
	import { reply_said } from "./lib/reply.js"
	import { assistant_name, node_view, people$ } from "./store.js"

	/** The node key the link names. */
	export let id
	const dispatch = createEventDispatcher();

	let view = null
	let done = false
	/** The card's own words — the reply bar's rule, read once for this shape. */
	$: said = view && !view.gone ? reply_said(view, { assistant_name: $assistant_name }) : null
	$: face = said && !said.box && said.author ? face_of(said.author, $people$.list) : null

	/**
	 * **The box's answer is the verdict, and it outlives the construction**: a
	 * store that answers synchronously would fire its callback inside this
	 * component's own init, before the parent is listening — one microtask is
	 * past that, and `done` keeps it to one verdict either way (the reason
	 * `InlineChat.svelte` reads its two views as one).
	 */
	node_view(id).then((v) => {
		if (done) return
		done = true
		// A gone key — or one with no words and no author — is nobody's card:
		// the plain link stands (the seam's existing rule).
		if (!v || v.gone || !v.author) return dispatch("fallback")
		view = v
		dispatch("ready")
	})
</script>

{#if said}
	<span class="inline-message">
		<span class="author">
			{#if said.box}
				<LyraMark size={13} />
			{:else if face?.user}
				<UserImg size={13} user={face.user} photo={face.photo} />
			{/if}
			<span>{said.author}</span>
		</span>
		{#if said.preview}<span class="preview">{said.preview}</span>{/if}
	</span>
{/if}

<style>
	/* The reply bar's own shape (`index.scss`, `.msg .reply-bar`), carried by
	   the component because this card stands outside the chat — inside
	   another island's record — where tavla's stylesheet need not be loaded.
	   The quote's own edge, the target's mark and name, and one clamped line
	   of it: a reference, never a copy. */
	.inline-message {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		max-width: 100%;
		min-width: 0;
		padding: 0.3em 0.7em;
		border-left: 2px solid color-mix(in oklab, currentColor 35%, transparent);
		border-radius: 0.3rem;
		background: var(--background-alt);
		color: var(--text-main);
		font-size: 0.85em;
		line-height: 1.2;
		text-align: left;
		vertical-align: middle;
	}
	.author {
		display: flex;
		align-items: center;
		gap: 0.25rem;
		white-space: nowrap;
		opacity: 0.85;
	}
	.author > span {
		color: var(--text-bright);
	}
	.preview {
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		opacity: 0.7;
	}
</style>
