<script>
	/**
	 * The shelf (`docs/room.md` §1) — where views are renamed and deleted.
	 * The room itself renders every saved question now, so the splat's old
	 * addresses redirect there:
	 *
	 * - `views` (bare) — the shelf: a card per view — name (rename in
	 *   place), a local count and a three-thumb strip swept off the
	 *   snapshot, Open, Delete. **The room's own view** (the listing's
	 *   `root`) sits first and wears no Delete control: the door refuses
	 *   that one with a sentence (`HOME_VIEW_STAYS`), and a control that
	 *   can only fail is a control that lies. Renaming it stays — it is
	 *   the person's name.
	 * - `views/new` → `BASE/new` — the `+` scratch's own address: a blank
	 *   question with the rail open. **Nothing is minted until it's
	 *   named** (the rail's name field is the save affordance) — the
	 *   mint-on-New dance is gone.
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
	import Offline from "@comps/Offline.svelte";
	import ConfirmDelete from "./ConfirmDelete.svelte";
	import notifications from "@stores/notifications";
	import { db, snap$, rail_open$, ensure_snapshot, pull$, pull_snapshot } from "./store";
	import { sweep } from "./engine";
	import { strip_tile } from "./lens";
	import {
		apply_fence,
		count_word,
		delete_view,
		is_home,
		patch_view,
		pin_home,
		refusal_line,
		view_room_path,
	} from "./views";
	import { moved } from "./save";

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
			// The `+` scratch has an address of its own now — the front door
			// is the home view's, so `/new` is where a new question lives.
			target = "/new";
		} else {
			if (parts[1] === "edit") rail_open$.set(true);
			target = view_room_path(parts[0]);
		}
		tick().then(() => navigate(at(target), { replace: true }));
	}

	const list$ = db.subscribeTo("views", { request_on: "subscription" });
	$: shelf = Array.isArray($list$) ? $list$ : undefined;
	// The room's own view is pinned first, by its marker and never by name
	// (`views.js`'s `pin_home`) — the same seam the tab row uses.
	$: pinned = pin_home(shelf ?? []);
	$: cards = pinned.home ? [pinned.home, ...pinned.rest] : pinned.rest;

	/**
	 * One local sweep per card — total and the first three facts — memoized
	 * per (views-list, snap) identity so a re-render never re-sweeps. A
	 * membership still settling (a semantic word with no set on hand, or a
	 * read the box didn't land — the sweep carries it in `settling`) says
	 * `…` rather than a number that would move.
	 *
	 * The **rows**, not ids: the strip hands Media a real record
	 * (`lens.js`'s `strip_tile`), so a member with no picture draws its own
	 * tile instead of asking the image door for a poster it can't serve
	 * (K4 of `docs/ui/plan.md` §Owed).
	 */
	let memo;
	$: previews = previews_of(shelf, $snap$);
	function previews_of(shelf, snap) {
		if (!shelf?.length || !snap) return new Map();
		if (memo && memo.shelf === shelf && memo.snap === snap) return memo.map;
		const map = new Map();
		for (const v of shelf) {
			const out = sweep(
				snap,
				{
					membership: v.membership,
					q: "",
					clock: "taken",
					order: "newest",
					layout: "flat",
				},
				v.fence?.out,
			);
			// `fence.in` is inert here — the card's count and its strip are the
			// held set the sweep just answered (`out.ids`, the view's `out`
			// already folded), the same set the room draws.
			const ids = apply_fence(out.ids, v.fence) ?? [];
			map.set(v.id, {
				total: out.settling.length ? null : ids.length,
				facts: ids.slice(0, 3).map((id) => snap.facts.get(id)).filter(Boolean),
			});
		}
		memo = { shelf, snap, map };
		return map;
	}
	const EMPTY_PREVIEW = { total: null, facts: [] };

	/** The library's own pull: a failed one is the reason a card's count is
	 * a dash, and it carries the retry (`store.js`'s `pull$`; K2). */
	$: pull_failed = $pull$.state === "failed";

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
			// The version the card was read at rides the rename: a rename
			// written from a record another tab has moved past is refused
			// (`409`), never laid over the newer question.
			await patch_view(view.id, { at: view.edits ?? 0, name });
			// The `views` ping refreshes the list; nothing else to do.
		} catch (e) {
			notifications.add({ value: refusal_line("Couldn't rename this view", e), timeout: 6000 });
			// The card on screen is the stale copy now — re-ask the listing
			// instead of leaving the old name editable forever.
			if (moved(e)) db.maybe_request_views();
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
		if (!view) return;
		try {
			await delete_view(view.id);
			// The `views` ping refreshes the list; nothing else to do.
		} catch (e) {
			// A refused delete keeps the card and says so — the rename path's
			// own rule, three lines up. Silence here read as "deleted"
			// (K1's silent variant, `docs/ui/plan.md` §Owed).
			notifications.add({
				value: refusal_line(`Couldn't delete “${view.name}”`, e),
				timeout: 6000,
			});
		}
	}
</script>

{#if !parts.length}
	<div class="main">
		<div class="toolbar serration-pad">
			<Tabs room="shelf" />
		</div>

		{#if pull_failed}
			<!-- K2: the shelf's counts are swept off the snapshot, so a pull
			     that ended with nothing to show is why they read a dash —
			     and the same line carries the retry. With no box there is no
			     retry worth offering: one sentence, the journal's own
			     count, and the spinner below does not stand under it. -->
			<div class="tip fc">
				{#if $pull$.offline}
					<Offline />
				{:else}
					<span>{$pull$.err}</span>
					<button on:click={() => pull_snapshot({ by: "person" })}>Try again</button>
				{/if}
			</div>
		{/if}

		{#if !shelf}
			{#if !pull_failed}<div class="hint"><Loading size="48px" /></div>{/if}
		{:else if !cards.length}
			<Empty
				title="No views yet — a view is a question you keep: narrow the room, then name it."
				emoji="🗂️"
			/>
		{:else}
			<div class="cards">
				{#each cards as view (view.id)}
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
							{#each preview.facts as fact (fact.id)}
								<Link
									class="thumb"
									to={at(view_room_path(view.id))}
									title={view.name}
								>
									<!-- The member's own row, the pre-warmed poster key and
									     `grid`: a record with no picture draws its own
									     tile instead of asking the image door for a poster
									     it can't serve (`strip_tile`, K4). -->
									<Media {...strip_tile(fact)} />
								</Link>
							{/each}
						</div>
						<div class="row">
							<span
								class="count"
								title={pull_failed ? "Couldn't count — the box didn't answer." : undefined}
							>
								{preview.total == null
									? pull_failed
										? "—"
										: "…"
									: `${count_word(preview.total)} ${preview.total === 1 ? "thing" : "things"}`}
							</span>
							<button
								class="quiet"
								on:click={() => start_rename(view)}
								title="Rename this view"
							>
								Rename
							</button>
							{#if !is_home(view)}
								<!-- The room's own view keeps its card and its Rename and
								     loses only this: the door refuses it by name, so the
								     control would only ever fail (`HOME_VIEW_STAYS`). -->
								<button
									class="bad"
									on:click={() => (asking = view)}
									title="Delete this view"
								>
									Delete
								</button>
							{/if}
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
	/* `Media`'s text tile, shrunk for a three-thumb strip: at ~59px the
	   family icon and its hue are the whole message, and the tile's own
	   40px icon + chip would clip inside the strip's `overflow: hidden`. */
	.card :global(a.thumb .binary) {
		padding: 6px;
		gap: 4px;
	}
	.card :global(a.thumb .binary .file-icon) {
		width: 22px;
		height: 22px;
	}
	.card :global(a.thumb .binary .name) {
		font-size: 0.7em;
		-webkit-line-clamp: 1;
		line-clamp: 1;
	}
	.card :global(a.thumb .binary .meta-line) {
		display: none;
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
