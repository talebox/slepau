<script>
	/**
	 * The grid a view needs — shared by the builder's live preview and the
	 * built view's page, off the same socket door the gallery already uses
	 * (`views/{id}/paged`, the ratified view contract's `CursorQuery`
	 * shape). Section headers are `sections_of` (`views.js`), computed
	 * client-side off whatever page has landed — a layout change never
	 * needs a new request, only a re-render.
	 *
	 * `complete: false` (`slepau/kurji/src/socket.rs`'s `get_view_paged`)
	 * is the honest-absent line at the member level: a meaning filter
	 * needed lanli and it couldn't answer, so the reply's `data` is
	 * empty on purpose. Never rendered as "no members" — the `reason`
	 * lands here instead.
	 */
	import { db, view_page_query } from "./store";
	import Media from "./Media.svelte";
	import Empty from "./Empty.svelte";
	import Loading from "@comps/Loading.svelte";
	import { sections_of } from "./views";

	export let id;
	export let layout;
	/** `(media_id) => void` — the per-cell drag-out; omitted = no control
	 * (`docs/kurji.md`: reviewing lives in the builder, but taking a
	 * member back out is ordinary use, offered on the built page too). */
	export let on_remove = undefined;
	/** `(media) => void` — tapping a cell (the built page opens the
	 * lightbox; the builder's preview doesn't need to). */
	export let on_open = undefined;
	export let empty_title = "Nothing here yet.";
	export let empty_emoji = "🗂️";
	/** `(media) => style string` — the lens's paint (`lens.js`). Hovering
	 * a strip paints its dimension onto the grid; nothing here decides
	 * *what* a lens says, only where the wash lands. Omitted = no paint,
	 * which is what the built view's page wants. */
	export let paint = undefined;
	/** `(medias) => void` — called with each page as it lands, so a parent
	 * can ask for what only the server knows about these ids (the anchor
	 * colours) in one request per page rather than one per cell. */
	export let on_page = undefined;

	$: resource = `views/${id}/paged`;
	$: page$ = db.subscribeTo(resource, { request_on: "subscription" });
	$: page = $page$;
	$: loaded = page !== undefined;
	$: medias = Array.isArray(page?.data) ? page.data : [];
	$: if (medias.length || loaded) on_page?.(medias);
	$: incomplete = page?.complete === false;
	$: reason = page?.reason;
	$: items = sections_of(layout, medias);

	/** Called by a parent right after a write that changes membership
	 * (a patch, a fence tap) — the server doesn't ping this resource on a
	 * REST write, so the refresh is asked for, once, explicitly. */
	export function refresh() {
		// The same query the subscription itself is (re)requested with
		// (`store.js`'s `request_for`), so a save and a reconnect can never
		// hand the same view two different pages.
		db.send({ resource, value: view_page_query() });
	}
</script>

{#if !loaded}
	<div class="hint"><Loading size="36px" /></div>
{:else if incomplete}
	<div class="tip fc">
		<span>{reason || "This view can't say what's in it right now."}</span>
	</div>
{:else if !medias.length}
	<Empty title={empty_title} emoji={empty_emoji} />
{:else}
	<div class="cells">
		{#each items as item (item.key)}
			{#if item.month}
				<h2 class="month-h">{item.month}</h2>
			{:else}
				<div class="cell" class:clickable={on_open} style={paint?.(item.media) ?? ""}>
					<div class="tap" on:click={() => on_open?.(item.media)}>
						<Media media={item.media} query="type=image/webp&max=500_2" grid />
					</div>
					{#if paint}<i class="wash" />{/if}
					{#if on_remove}
						<button
							class="remove"
							title="Take this out of the view"
							on:click|stopPropagation={() => on_remove(item.media.id)}
						>
							×
						</button>
					{/if}
				</div>
			{/if}
		{/each}
	</div>
{/if}

<style>
	.hint {
		display: flex;
		justify-content: center;
		padding: 2em 0;
	}
	.cells {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));
		gap: 4px;
		padding: 8px;
	}
	.month-h {
		grid-column: 1 / -1;
		margin: 10px 2px 2px;
		font-size: 1em;
	}
	.cell {
		position: relative;
		aspect-ratio: 1;
		border-radius: 3px;
		overflow: hidden;
		opacity: calc(1 - var(--dim, 0) * 0.72);
		transition:
			opacity 200ms ease,
			box-shadow 200ms ease;
	}
	/* the lens's wash: over the picture, never instead of it — a photo
	   you can't see is not a lens, it's a swatch */
	.wash {
		position: absolute;
		inset: 0;
		pointer-events: none;
		background: var(--lens, transparent);
		opacity: var(--lens-a, 0);
		mix-blend-mode: color;
		transition:
			background 200ms ease,
			opacity 200ms ease;
	}
	.tap {
		width: 100%;
		height: 100%;
	}
	.clickable .tap {
		cursor: pointer;
	}
	.remove {
		position: absolute;
		top: 4px;
		right: 4px;
		width: 22px;
		height: 22px;
		line-height: 20px;
		text-align: center;
		border-radius: 999px;
		border: none;
		background: rgba(0, 0, 0, 0.55);
		color: #fff;
		cursor: pointer;
		padding: 0;
	}
	.remove:hover {
		background: rgba(0, 0, 0, 0.8);
	}
</style>
