<script>
	/**
	 * Views (`docs/kurji.md`, "Views — membership, layout, fence") — a room
	 * beside Library/Albums/Attic, not a new island. Three things live under
	 * one splat, exactly like `Albums.svelte`'s shelf-and-one-album shape:
	 *
	 * - `views` (bare) — the shelf: every view you have, worked examples
	 *   (the starter set) treated exactly like anything you made yourself.
	 * - `views/new` — mints a view and walks straight into its builder;
	 *   nothing renders here, it's a redirect.
	 * - `views/{id}/edit` — the builder (`ViewBuilder.svelte`): membership,
	 *   layout, live count, and the near-misses — the only room reviewing
	 *   happens in (`docs/kurji.md`, "Honesty").
	 * - `views/{id}` — the built view (`ViewPage.svelte`): its members, its
	 *   one quiet honesty line, and nothing that asks or counts at you.
	 *
	 * The shelf's `views` socket resource re-renders on a ping (a fence
	 * told, a rename elsewhere) — the same idiom the grid already uses.
	 */
	import { Link, navigate } from "routing";
	import { at } from "./base";
	import LensBar from "./LensBar.svelte";
	import Empty from "./Empty.svelte";
	import Loading from "@comps/Loading.svelte";
	import ConfirmDelete from "./ConfirmDelete.svelte";
	import ViewBuilder from "./ViewBuilder.svelte";
	import ViewPage from "./ViewPage.svelte";
	import { db } from "./store";
	import {
		view_path,
		view_edit_path,
		create_view,
		delete_view,
		empty_membership,
		layout_wire,
		FRESH_NAME,
	} from "./views";

	/** The route's splat: empty = the shelf, `new` = mint-and-walk-in,
	 * `{id}/edit` = the builder, `{id}` = the built view. */
	export let rest = "";

	$: parts = (rest ?? "").split("/").filter(Boolean);
	$: mode = !parts.length ? "shelf" : parts[0] === "new" ? "new" : parts[1] === "edit" ? "edit" : "open";
	$: open_id = mode === "edit" || mode === "open" ? parts[0] : undefined;

	const list$ = db.subscribeTo("views", { request_on: "subscription" });
	$: shelf = Array.isArray($list$) ? $list$ : undefined;

	let minting = false;
	async function start_new() {
		if (minting) return;
		minting = true;
		try {
			const view = await create_view({
				name: FRESH_NAME,
				membership: empty_membership(),
				layout: layout_wire("flat"),
			});
			navigate(at(view_edit_path(view.id)));
		} catch {
			// A blank view refuses on nothing the contract defines — silence
			// here is honest: the builder is simply one tap away again.
		} finally {
			minting = false;
		}
	}
	$: if (mode === "new") start_new();

	let asking; // the view row a delete tapped
	async function confirm_delete() {
		const view = asking;
		asking = undefined;
		if (view) await delete_view(view.id).catch(() => {});
	}
</script>

{#if mode === "edit" || mode === "open"}
	{#if mode === "edit"}
		<ViewBuilder id={open_id} />
	{:else}
		<ViewPage id={open_id} />
	{/if}
{:else}
	<div class="main">
		<div class="toolbar serration-pad">
			<LensBar active="views">
				<button class="tool" on:click={start_new} title="Build a new view">
					<svg viewBox="0 0 16 16" fill="currentColor">
						<path
							fill-rule="evenodd"
							d="M8 2a.5.5 0 0 1 .5.5v5h5a.5.5 0 0 1 0 1h-5v5a.5.5 0 0 1-1 0v-5h-5a.5.5 0 0 1 0-1h5v-5A.5.5 0 0 1 8 2Z"
						/>
					</svg>
					<span>New view</span>
				</button>
			</LensBar>
		</div>

		{#if mode === "new" || !shelf}
			<div class="hint"><Loading size="48px" /></div>
		{:else if !shelf.length}
			<Empty
				title="No views yet — a view is a query you keep: 'wedding', 'recent', 'documents'."
				emoji="🗂️"
			/>
		{:else}
			<div class="cards">
				{#each shelf as view (view.id)}
					<div class="card">
						<Link class="open" to={at(view_path(view.id))}>
							<span class="title">{view.name}</span>
						</Link>
						<div class="row">
							<Link class="edit" to={at(view_edit_path(view.id))} title="Edit this view">
								Edit
							</Link>
							<button class="bad" on:click={() => (asking = view)} title="Delete this view">
								Delete
							</button>
						</div>
					</div>
				{/each}
			</div>
		{/if}
	</div>
{/if}

{#if asking}
	<!-- No special pleading for the starter set (`docs/kurji.md`: "deletable,
	     and the UI must not treat them as special"): the same dialog, the
	     same one line, whoever made the view. -->
	<ConfirmDelete count={1} on_delete={confirm_delete} on_keep={() => (asking = undefined)} />
{/if}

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
	.hint {
		display: flex;
		justify-content: center;
		padding: 3em 0;
	}
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(12rem, 1fr));
		gap: 12px;
		padding: 12px;
	}
	.card {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding: 12px;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--background-elevated, transparent);
	}
	/* `Link` renders the `<a>` itself, so it misses the scope class — the
	   parent gates the reach (`Albums.svelte`'s own precedent). */
	.card :global(a.open) {
		text-decoration: none;
		color: var(--text-bright);
	}
	.title {
		font-weight: bold;
		word-break: break-word;
	}
	.row {
		display: flex;
		gap: 8px;
		align-items: center;
	}
	.card :global(a.edit) {
		color: var(--text-muted);
		text-decoration: none;
	}
	.card :global(a.edit:hover) {
		color: var(--text-bright);
	}
	.bad {
		margin-left: auto;
		background: none;
		border: none;
		color: var(--text-muted);
		cursor: pointer;
		padding: 0;
	}
	.bad:hover {
		color: var(--danger, #c33);
	}
</style>
