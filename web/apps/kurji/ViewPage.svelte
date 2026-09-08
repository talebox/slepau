<script>
	/**
	 * A built view (`docs/kurji.md`, "Where views are born, and live"): its
	 * members, rendered with the layout it declares, plus **one quiet
	 * honesty line** — and nothing else. Reviewing lives in the builder and
	 * nowhere else (`docs/kurji.md`, "Honesty"): this page never shows a
	 * near-miss, never asks, never interrupts. The edge (`GET
	 * /kurji/views/{id}/edge`) is a line you can read, not a count that
	 * comes looking for you.
	 *
	 * Drop-in / drag-out (`CONTRACT-views.md`, "The fence, precisely"):
	 * dropping a file here uploads it, then fences it in; a refusal comes
	 * back as one sentence, shown as given (never a translated dialog). A
	 * cell's own remove control is the web's drag-out — a real HTML5 "drag
	 * out of the browser" has no target to land on, so the tap does the
	 * fence's `out` verb the file-system mount does with `mv`.
	 */
	import { Link, navigate } from "routing";
	import { at } from "./base";
	import LensBar from "./LensBar.svelte";
	import ViewGrid from "./ViewGrid.svelte";
	import Loading from "@comps/Loading.svelte";
	import { post_progress } from "@utils/network";
	import notifications from "@stores/notifications";
	import { editing_id$, view_list$ } from "./store";
	import { drops_from_data_transfer, path_headers } from "./drop_paths";
	import {
		VIEWS_PATH,
		view_edit_path,
		get_view,
		edge_of,
		fence_view,
		fence_refusals,
		edge_line,
		refusal_sentence,
	} from "./views";

	export let id;

	let view;
	let gone = false;
	let edge;
	/** Answers landing after another walk started are dropped — same
	 * guard `Albums.svelte` uses for its own id-keyed loads. */
	let stamp = 0;
	let grid;

	$: load(id);

	async function load(view_id) {
		const s = ++stamp;
		view = undefined;
		gone = false;
		edge = undefined;
		const v = await get_view(view_id).catch(() => null);
		if (s !== stamp) return;
		if (!v) {
			gone = true;
			return;
		}
		view = v;
		// The honesty line is read-only here — never re-asked on a timer,
		// never a badge: it's what the page says once, quietly.
		edge = await edge_of(view_id).catch(() => undefined);
		if (s !== stamp) edge = undefined;
	}

	function open(media) {
		$view_list$ = []; // the built view has its own order; nothing to walk yet
		$editing_id$ = media.id;
	}

	async function take_out(media_id) {
		// A drag-out always works, for every filter kind (`docs/kurji.md`,
		// "The fence, precisely") — the only rejection left is the view
		// itself being gone, which `refusal_sentence` still covers.
		try {
			await fence_view(id, { out: [media_id] });
			grid?.refresh();
		} catch (e) {
			notifications.add({ value: refusal_sentence(e), timeout: 6000 });
		}
	}

	let dragging = 0;
	function dragenter(ev) {
		if (ev.dataTransfer?.types?.includes("Files")) dragging++;
	}
	function dragleave() {
		if (dragging > 0) dragging--;
	}
	function dragover(ev) {
		ev.preventDefault();
	}
	/**
	 * A dropped file or folder uploads into the corpus, then fences into
	 * this view. A folder is walked the same way the library-wide drop
	 * walks one (`drop_paths.js`'s `drops_from_data_transfer`) — dropping
	 * a folder into a view is an ordinary thing to do, and losing its
	 * structure silently would be a quiet lie (`docs/kurji.md`) — each
	 * file's path rides as `X-Path` so media can file the folder as one
	 * group, same as the library-wide drop.
	 *
	 * The upload and the fence are two separate honesties: a file that
	 * can't be fenced here (a PDF into a photo-kind view, an undated file
	 * into a date range) still lands in the corpus — it just isn't a
	 * member of *this* view, and says so in one sentence.
	 */
	async function drop(ev) {
		ev.preventDefault();
		ev.stopPropagation(); // this view's dropzone, not the library's
		dragging = 0;
		let drops;
		try {
			drops = await drops_from_data_transfer(ev.dataTransfer);
		} catch {
			notifications.add({ value: "Couldn't read that folder.", timeout: 5000 });
			return;
		}
		if (!drops.length) return;
		for (const { file, path } of drops) {
			try {
				const media = await post_progress("/kurji/kurji", file, undefined, path_headers(path));
				// The fence door answers 200 even on a refusal — one sentence
				// per id that couldn't be made true, never a thrown error
				// (`slepau/kurji/src/views.rs`'s `views_fence`).
				const result = await fence_view(id, { in: [media.id] });
				for (const why of fence_refusals(result))
					notifications.add({ value: why, timeout: 6000 });
			} catch (e) {
				notifications.add({ value: refusal_sentence(e), timeout: 6000 });
			}
		}
		grid?.refresh();
	}
</script>

<div
	class="main"
	on:drop={drop}
	on:dragover={dragover}
	on:dragenter={dragenter}
	on:dragleave={dragleave}
>
	<div class="toolbar serration-pad">
		<LensBar active="views" on_home={() => navigate(at(VIEWS_PATH))}>
			{#if view}
				<Link class="tool" to={at(view_edit_path(id))} title="Edit this view">Edit</Link>
			{/if}
		</LensBar>
	</div>

	{#if gone}
		<div class="tip fc">
			<span>This view is gone — it may have been deleted.</span>
		</div>
	{:else if !view}
		<div class="hint"><Loading size="48px" /></div>
	{:else}
		<div class="head-line">
			<h2>{view.name}</h2>
			<span class="edge">{edge_line(edge)}</span>
		</div>
		<ViewGrid
			bind:this={grid}
			{id}
			layout={view.layout}
			on_open={open}
			on_remove={take_out}
			empty_title="Nothing in this view yet — drop a file here, or add filters in Edit."
			empty_emoji="🗂️"
		/>
	{/if}

	{#if dragging}
		<div class="drop-overlay">Drop to add to “{view?.name}” 📥</div>
	{/if}
</div>

<style>
	.main {
		position: absolute;
		inset: 0;
		overflow: auto;
	}
	.toolbar {
		position: sticky;
		top: 0;
		z-index: 1;
		background: var(--background-body);
		padding-bottom: 4px;
		border-bottom: 1px solid var(--border);
	}
	.toolbar :global(.tool) {
		text-decoration: none;
	}
	.hint {
		display: flex;
		justify-content: center;
		padding: 3em 0;
	}
	.head-line {
		display: flex;
		align-items: baseline;
		gap: 10px;
		padding: 10px 12px 0;
	}
	.head-line h2 {
		margin: 0;
	}
	.edge {
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.drop-overlay {
		position: fixed;
		inset: 0;
		z-index: 10;
		display: flex;
		align-items: center;
		justify-content: center;
		font-size: 2em;
		font-weight: bold;
		background: #0008;
		outline: 4px dashed var(--selection);
		outline-offset: -12px;
		pointer-events: none;
		color: #fff;
	}
</style>
