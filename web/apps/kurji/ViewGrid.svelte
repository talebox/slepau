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
	 *
	 * **Built 2026-09-09 — the tree, and the order actually applied.**
	 * `tree` is a layout at last (item 5): the page can now say *where*
	 * each record lives (`places: true` in the query), so `tree.js`
	 * builds a box per folder — three machines' `Downloads` merged into
	 * one — and every folder wears its own anchor (item 14). And the
	 * reply says what it is **actually** sorted in: a `closest` that
	 * couldn't reach the librarian is newest, and now says so out loud
	 * rather than claiming an order it didn't apply.
	 */
	import { onDestroy } from "svelte";
	import { db, view_page_query, view_wants_places } from "./store";
	import Media from "./Media.svelte";
	import Empty from "./Empty.svelte";
	import Loading from "@comps/Loading.svelte";
	import TreeBox from "./TreeBox.svelte";
	import { debounce_trailing, sections_of, shape_of } from "./views";
	import { build_tree, tree_line } from "./tree";
	import { folder_tone, place_colours } from "./anchors";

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

	$: is_tree = shape_of(layout) === "tree";
	// Registered *before* the subscription is made, because the socket
	// builds its own first request out of `view_page_query` and would
	// otherwise ask for a page with no places in it. A later change of
	// layout re-asks; the first evaluation never does, since the
	// subscription is about to ask anyway.
	let placed;
	let asked_places;
	$: {
		if (placed && placed !== id) view_wants_places(placed, false);
		view_wants_places(id, is_tree);
		// Only this view's own change of mind is worth a re-ask: another
		// view's page is a new subscription and asks for itself.
		if (placed === id && asked_places !== is_tree) refresh();
		placed = id;
		asked_places = is_tree;
	}
	onDestroy(() => view_wants_places(id, false));

	$: resource = `views/${id}/paged`;
	$: page$ = db.subscribeTo(resource, { request_on: "subscription" });
	$: page = $page$;
	$: loaded = page !== undefined;
	$: medias = Array.isArray(page?.data) ? page.data : [];
	$: if (medias.length || loaded) on_page?.(medias);
	$: incomplete = page?.complete === false;
	$: reason = page?.reason;
	// The order the page is **actually** in, which is not always the one
	// the view asked for. `complete` stays true — the membership is whole
	// and only the render fell back — so this is a quiet line, never the
	// honesty box a `complete: false` gets.
	$: fell_back = !incomplete && page?.order === "newest" && !!page?.reason;
	$: items = sections_of(layout, medias);

	// ── the tree (item 5) ───────────────────────────────────────────────
	// The grid's column count is measured, not guessed: a box spans whole
	// tracks, so at a phone's width a five-track box would run off the
	// side. Everything in `build_tree` sizes itself against these.
	let gw = 0;
	// The grid's own padding is not track: counting it as one leaves every
	// row a little taller than it is wide, which is a rectangle where a
	// square was.
	$: inner = Math.max(160, (gw || 900) - 16);
	$: cell_px = inner < 480 ? 34 : inner < 900 ? 40 : 46;
	$: cols = Math.max(6, Math.floor(inner / (cell_px + 3)));
	// The row height is the column width, to the pixel — a grid that lets
	// rows size themselves puts a rectangle where a square was as soon as
	// a row holds only boxes.
	$: row_px = Math.max(16, (inner - (cols - 1) * 3) / cols);
	// **"You didn't ask" is not "nothing named it."** The key is absent
	// until a page answered *with* `places`, and a socket subscription can
	// hand over the last page it holds before the new question lands — so
	// until it does, this is the ordinary grid and claims nothing about
	// where anything lives.
	$: told_places = is_tree && page?.places !== undefined;
	$: tree = told_places ? build_tree(medias, page.places, { cols, row_px }) : undefined;
	$: line = tree ? tree_line(tree) : "";

	/** A folder's own colour (item 14), asked **once for the whole tree**
	 * and never one request per box. A folder the box said nothing about
	 * gets no colour at all — `folder_tone` answers `undefined` and the
	 * frame stays the room's own. */
	let tones = new Map();
	const ask_tones = debounce_trailing(async (paths) => {
		tones = await place_colours(paths);
	}, 250);
	// Keyed by the folders themselves, not by the tree: a resize rebuilds
	// the layout over the same places, and re-asking the door because a
	// window got wider is exactly the kind of spend the one-request rule
	// exists to stop.
	$: folder_key = (tree?.folders ?? []).join("\n");
	$: if (folder_key) ask_tones(folder_key.split("\n"));
	$: tone_of = (node) => folder_tone(node.places, tones);
	onDestroy(() => ask_tones.cancel());

	/** Called by a parent right after a write that changes membership
	 * (a patch, a fence tap) — the server doesn't ping this resource on a
	 * REST write, so the refresh is asked for, once, explicitly. */
	export function refresh() {
		// The same query the subscription itself is (re)requested with
		// (`store.js`'s `request_for`), so a save and a reconnect can never
		// hand the same view two different pages.
		db.send({ resource, value: view_page_query(id) });
	}
</script>

<!-- measured, not guessed: the tree's boxes span whole tracks, so the
     grid's real width decides how many there are -->
<div class="wrap" bind:clientWidth={gw}>
	{#if !loaded}
		<div class="hint"><Loading size="36px" /></div>
	{:else if incomplete}
		<div class="tip fc">
			<span>{reason || "This view can't say what's in it right now."}</span>
		</div>
	{:else if !medias.length}
		<Empty title={empty_title} emoji={empty_emoji} />
	{:else}
		<!-- a page that claims an order it didn't apply is a page that
		     lies; the membership is whole either way, so this is quiet -->
		{#if fell_back}
			<p class="fell-back">Newest first, not closest. {reason}</p>
		{/if}
		{#if tree}
			<!-- the tree: one grid. A folder is a bigger cell holding its own
			     little cells — the lens paints those too, so a folder reads
			     as a texture, not a paragraph. Whatever is in no folder sits
			     beside them at full size. -->
			<div class="cells tree" style="--cols:{cols}; --row:{row_px}px">
				{#each tree.boxes as box (box.key)}
					<TreeBox node={box} {paint} {tone_of} {on_open} />
				{/each}
				{#each tree.cells as media (media.id)}
					<div class="cell" class:clickable={on_open} style={paint?.(media) ?? ""}>
						<div class="tap" on:click={() => on_open?.(media)}>
							<Media {media} query="type=image/webp&max=500_2" grid />
						</div>
						{#if paint}<i class="wash" />{/if}
						{#if on_remove}
							<button
								class="remove"
								title="Take this out of the view"
								on:click|stopPropagation={() => on_remove(media.id)}
							>
								×
							</button>
						{/if}
					</div>
				{/each}
			</div>
			{#if line}<p class="tree-line">{line}</p>{/if}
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
	{/if}
</div>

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
	/* the tree's own grid: fixed tracks, square rows. A box spans whole
	   tracks, and a row that sized itself would put a rectangle where a
	   square was as soon as it held only boxes. */
	.cells.tree {
		grid-template-columns: repeat(var(--cols), 1fr);
		grid-auto-rows: var(--row);
		grid-auto-flow: row dense;
		gap: 3px;
	}
	.cells.tree .cell {
		aspect-ratio: auto;
	}
	.tree-line,
	.fell-back {
		margin: 4px 10px 8px;
		color: var(--text-muted);
		font-size: 0.85em;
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
