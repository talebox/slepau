<script>
	/**
	 * The shelf (`docs/room.md` §1) — where views are renamed and deleted,
	 * behind the tab row's `⋯`. The room itself renders every saved
	 * question now, so the splat's old addresses redirect there:
	 *
	 * - `views` (bare) — the shelf: a card per view — name (rename in
	 *   place), a local count and a three-thumb strip swept off the
	 *   snapshot, Open, Delete.
	 * - `views/new` — a blank question with the rail open, at `BASE`.
	 *   **Nothing is minted until it's named** (the rail's name field is
	 *   the save affordance) — the mint-on-New dance is gone.
	 * - `views/{id}` → `BASE/v/{id}` — the room, question loaded.
	 * - `views/{id}/edit` → `BASE/v/{id}` with the rail open.
	 *
	 * The `views` socket resource re-renders the shelf on a ping (a fence
	 * told, a rename elsewhere) — the same idiom the grid already uses.
	 */
	import { tick } from "svelte";
	import { Link, navigate } from "routing";
	import { at } from "./base";
	import Tabs from "./Tabs.svelte";
	import Media from "./Media.svelte";
	import Empty from "./Empty.svelte";
	import Loading from "@comps/Loading.svelte";
	import ConfirmDelete from "./ConfirmDelete.svelte";
	import notifications from "@stores/notifications";
	import { db, snap$, question$, view_id$, rail_open$, blank_question, ensure_snapshot } from "./store";
	import { sweep } from "./engine";
	import {
		apply_fence,
		count_word,
		delete_view,
		patch_view,
		refusal_sentence,
		view_room_path,
	} from "./views";

	/** The route's splat: empty = the shelf; anything else redirects. */
	export let rest = "";

	// The cards' counts and thumbs are swept locally — the shelf wants
	// the snapshot like the room does (cached: one pull per session).
	ensure_snapshot();

	$: parts = (rest ?? "").split("/").filter(Boolean);
	$: route(parts);
	/** The old addresses walk into the room (`docs/room.md` §1). The stores
	 * are set now; the navigate waits a tick so it never lands mid-render. */
	function route(parts) {
		if (!parts.length) return;
		let target;
		if (parts[0] === "new") {
			question$.set(blank_question());
			view_id$.set(null);
			rail_open$.set(true);
			target = "";
		} else {
			if (parts[1] === "edit") rail_open$.set(true);
			target = view_room_path(parts[0]);
		}
		tick().then(() => navigate(at(target), { replace: true }));
	}

	const list$ = db.subscribeTo("views", { request_on: "subscription" });
	$: shelf = Array.isArray($list$) ? $list$ : undefined;

	/** The pre-warmed poster key (see Media.svelte) — no thumb ever costs
	 * a fresh build. */
	const POSTER_Q = "type=image/webp&max=500_2";

	/**
	 * One local sweep per card — total and the first three ids — memoized
	 * per (views-list, snap) identity so a re-render never re-sweeps. A
	 * membership still settling (a semantic word with no set on hand)
	 * says `…` rather than a number that would move.
	 */
	let memo;
	$: previews = previews_of(shelf, $snap$);
	function previews_of(shelf, snap) {
		if (!shelf?.length || !snap) return new Map();
		if (memo && memo.shelf === shelf && memo.snap === snap) return memo.map;
		const map = new Map();
		for (const v of shelf) {
			const out = sweep(snap, {
				membership: v.membership,
				q: "",
				clock: "taken",
				order: "newest",
				layout: "flat",
			});
			const ids = apply_fence(out.ids, v.fence, snap) ?? [];
			map.set(v.id, {
				total: out.settling.length ? null : ids.length,
				ids: ids.slice(0, 3),
			});
		}
		memo = { shelf, snap, map };
		return map;
	}
	const EMPTY_PREVIEW = { total: null, ids: [] };

	// ── rename in place ──────────────────────────────────────────────────
	let renaming; // the view id under edit
	let new_name = "";
	const focus = (node) => node.focus();
	function start_rename(view) {
		renaming = view.id;
		new_name = view.name;
	}
	async function commit_rename(view) {
		const name = new_name.trim();
		renaming = undefined;
		if (!name || name === view.name) return;
		try {
			await patch_view(view.id, { name });
			// The `views` ping refreshes the list; nothing else to do.
		} catch (e) {
			notifications.add({ value: refusal_sentence(e), timeout: 6000 });
		}
	}
	function rename_key(ev, view) {
		if (ev.key === "Enter") commit_rename(view);
		else if (ev.key === "Escape") renaming = undefined;
	}

	let asking; // the view row a delete tapped
	async function confirm_delete() {
		const view = asking;
		asking = undefined;
		if (view) await delete_view(view.id).catch(() => {});
	}
</script>

{#if !parts.length}
	<div class="main">
		<div class="toolbar serration-pad">
			<Tabs room="shelf" />
		</div>

		{#if !shelf}
			<div class="hint"><Loading size="48px" /></div>
		{:else if !shelf.length}
			<Empty
				title="No views yet — a view is a question you keep: narrow the room, then name it."
				emoji="🗂️"
			/>
		{:else}
			<div class="cards">
				{#each shelf as view (view.id)}
					{@const preview = previews.get(view.id) ?? EMPTY_PREVIEW}
					<div class="card">
						{#if renaming === view.id}
							<input
								class="rename"
								bind:value={new_name}
								use:focus
								on:keydown={(ev) => rename_key(ev, view)}
								on:blur={() => commit_rename(view)}
							/>
						{:else}
							<Link class="open" to={at(view_room_path(view.id))}>
								<span class="title">{view.name}</span>
							</Link>
						{/if}
						<div class="strip">
							{#each preview.ids as mid (mid)}
								<Link
									class="thumb"
									to={at(view_room_path(view.id))}
									title={view.name}
								>
									<Media media={{ id: mid }} query={POSTER_Q} />
								</Link>
							{/each}
						</div>
						<div class="row">
							<span class="count">
								{preview.total == null
									? "…"
									: `${count_word(preview.total)} ${preview.total === 1 ? "thing" : "things"}`}
							</span>
							<button
								class="quiet"
								on:click={() => start_rename(view)}
								title="Rename this view"
							>
								Rename
							</button>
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
		/* 0: the active tab's underline is a segment of this border
		   (`Tabs.svelte`'s one grammar) */
		padding-bottom: 0;
		border-bottom: 1px solid var(--border);
	}
	.hint {
		display: flex;
		justify-content: center;
		padding: 3em 0;
	}
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(14rem, 1fr));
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
	.rename {
		width: 100%;
	}
	/* The three-thumb strip: what the question holds, at a glance. */
	.strip {
		display: flex;
		gap: 4px;
		min-height: 4.5rem;
	}
	.card :global(a.thumb) {
		position: relative;
		overflow: hidden;
		flex: 1;
		aspect-ratio: 1;
		border-radius: 4px;
		background: var(--background-alt);
	}
	.card :global(a.thumb img) {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.row {
		display: flex;
		gap: 8px;
		align-items: center;
	}
	.count {
		color: var(--text-muted);
		font-size: 0.85em;
	}
	.quiet {
		margin-left: auto;
		background: none;
		border: none;
		color: var(--text-muted);
		cursor: pointer;
		padding: 0;
	}
	.quiet:hover {
		color: var(--text-bright);
	}
	.bad {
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
