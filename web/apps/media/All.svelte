<script>
	/**
	 * The warehouse's front counter (docs/ui/interiors.md, "media — the
	 * warehouse"). A counter has exactly three jobs, and they are this
	 * whole screen: find (search + kind facets), drop (drag anywhere, the
	 * + button), take stock ("Biggest first"). Moments — the album — is
	 * not another room: it's the Images facet growing time sections.
	 *
	 * What it refuses: file-manager features. No folders, no move-into —
	 * hierarchy is chunk's job; the counter stays flat with facets.
	 */
	import SelectedButtons from "@comps/SelectedButtons.svelte";
	import { actions, db, editing_id$, search$, kind$, sort$, view_list$, view_query } from "./store";
	import { beforeUpdate, afterUpdate, onMount, onDestroy } from "svelte";
	import { flip } from "svelte/animate";
	import { fade, slide } from "svelte/transition";
	import Media from "./Media.svelte";
	import Loading from "@comps/Loading.svelte";
	import { debounce } from "@utils/timeout";
	import { bytes_to_pretty } from "@utils/utils";
	import { aspect_of } from "@utils/media";

	// The facet taxonomy the backend speaks (`view::KindFacet`). These lenses
	// ARE the navigation — media has no other pages, so they get the weight
	// a nav deserves, not chip-sized buttons.
	const LENSES = [
		["", "All"],
		["image", "Images"],
		["video", "Video"],
		["audio", "Audio"],
		["document", "Docs"],
		["other", "Other"],
	];
	const EMPTY_BY_FACET = {
		image: "No images yet.",
		video: "No video yet.",
		audio: "No audio yet.",
		document: "No docs yet.",
		other: "Nothing else here.",
	};

	let medias = [],
		done_after = false,
		loaded_once = false;
	// Deliberately outside the reactive graph, all three: anything the block
	// below *reads* becomes a dependency of it, and `refresh()` setting a flag
	// would then re-run it against the very slice we're replacing. The block
	// only ever assigns `fresh` a new token — never reads it — so it stays out
	// of the dirty mask, and `beforeUpdate` does the reading.
	/** Does the next fresh slice belong at the top? (a new lens does) */
	let to_top = false;
	/** A new token per whole-list answer, so an update can tell one landed */
	let fresh = {};
	let seen = fresh;
	let incoming = db.subscribeTo("views/all/paged", {
		request_on: "subscription",
	});

	$: {
		if ($incoming) {
			const {
				query: { cursor, limit },
			} = $incoming;
			// Reuse objects already on screen; fresh server clones would make
			// Media.svelte re-render and churn the grid for no visual gain
			const by_id = new Map(medias.map((v) => [v.id, v]));
			const merged = $incoming.data.map((v) => by_id.get(v.id) ?? v);
			if (cursor?.after) {
				let i = medias.findIndex((v) => v.id === cursor.after);
				if (i >= 0) {
					// Server data starts at the cursor, so it replaces the list from there on
					medias = [...medias.slice(0, i), ...merged];
					if (merged.length < limit) done_after = true;
				}
			} else {
				loaded_once = true;
				done_after = merged.length < limit;
				fresh = {};
				medias = merged;
			}
		}
	}

	// What the lightbox walks with ←/→
	$: view_list$.set(medias.map((v) => v.id));

	/**
	 * Any facet/sort/search change asks the server for the fresh slice. A new
	 * lens is a new list, so it starts at its top — but the jump waits for the
	 * data (see `beforeUpdate`); a delete or an upload refreshing the same
	 * lens leaves you where you are.
	 */
	function refresh() {
		to_top = true;
		db.send({ resource: "views/all/paged", value: view_query() });
	}
	function set_facet(kind) {
		if ($kind$ === kind) return;
		$kind$ = kind;
		refresh();
	}
	function toggle_size_sort() {
		$sort$ = $sort$ === "size" ? "created" : "size";
		refresh();
	}

	// Moments: the Images facet is time-narrated — day sections under
	// month headers. Only there: the mixed grid keeps its flow, and a
	// size sort is its own narration.
	$: sectioned = $kind$ === "image" && $sort$ === "created";
	$: items = make_items(medias, sectioned);

	/**
	 * One flat, keyed list — headers included — into one grid. That's what
	 * lets a lens change *move* the cells it shares with the last one
	 * instead of tearing them down: same key, same element, so `flip`
	 * animates it there and its thumb never reloads. Section headers are
	 * grid items that span the row, not containers around a sub-grid.
	 */
	function make_items(medias, sectioned) {
		if (!sectioned) return medias.map((media) => ({ key: media.id, media }));
		const out = [];
		let last_day, last_month;
		for (const media of medias) {
			const d = new Date((media.created ?? 0) * 1000);
			const day = media.created ? d.toDateString() : "unknown";
			if (day !== last_day) {
				const month = media.created
					? d.toLocaleDateString(undefined, { month: "long", year: "numeric" })
					: "Sometime";
				if (month !== last_month) {
					out.push({ key: `m:${month}`, month });
					last_month = month;
				}
				out.push({
					key: `d:${day}`,
					day: media.created
						? d.toLocaleDateString(undefined, {
								weekday: "short",
								month: "short",
								day: "numeric",
							})
						: "Sometime",
				});
				last_day = day;
			}
			out.push({ key: media.id, media });
		}
		return out;
	}

	// Distance-proportional, so a cell nudging one column over doesn't take
	// as long as one crossing the screen
	const travel = (d) => Math.min(450, 40 + 22 * Math.sqrt(d));

	/**
	 * The gap between the list changing and the DOM changing — `beforeUpdate`
	 * runs after the statements above, before a thing is measured or moved.
	 * Both of the grid's scroll problems live in it.
	 */
	let scroll_before = 0;
	beforeUpdate(() => {
		// A new lens starts at its top, and jumping *here* is what puts the
		// scroll and the new cells in one frame. On the click instead, the old
		// list's top rows get painted for a frame — items you were never looking
		// at, showing up only to be swept away. After, it lands mid-animation.
		if (fresh !== seen) {
			seen = fresh;
			if (to_top && scroller) scroller.scrollTop = 0;
			to_top = false;
		}
		// And this is the offset `flip` is about to measure against (see `move`)
		scroll_before = scroller?.scrollTop ?? 0;
	});
	/**
	 * `flip` measures in *viewport* coordinates, which is a lie the moment an
	 * update also moves the scroll. A lens change while scrolled deep does
	 * exactly that: the grid shrinks, the browser clamps scrollTop to fit, and
	 * every cell's "before" is off by the clamp — so a cell slides from a place
	 * it never was and then snaps when the animation ends (the double jump).
	 *
	 * Svelte hands us `from` (taken before the DOM changed) and `to` (taken
	 * after — that `getBoundingClientRect` is what applies the clamp). The
	 * difference between the two scroll offsets is known above, so subtract it
	 * and `from` means the same place it meant when it was taken.
	 */
	function move(node, { from, to }, params) {
		const shift = (scroller?.scrollTop ?? 0) - scroll_before;
		if (shift)
			from = { ...from, top: from.top - shift, bottom: from.bottom - shift };
		const box = scroller?.getBoundingClientRect();
		// A cell arriving from off-screen has no journey anyone watched. Sliding
		// it hundreds of pixels from a place nobody was looking at is noise; it
		// simply appears, like the cells that are genuinely new.
		if (box && (from.bottom < box.top || from.top > box.bottom))
			return { duration: 180, css: (t) => `opacity: ${t}` };
		// Justified rows re-pack on any change, so cells resize as well as move —
		// and `flip` animates a size change with a scale that distorts the
		// picture. Worse, an interrupted scale-flip re-measures mid-flight and
		// ends on a stale transform: the double jump, again. Only a cell that
		// kept its size gets a slide; a resized one crossfades in place.
		if (
			Math.abs(from.width - to.width) > 1.5 ||
			Math.abs(from.height - to.height) > 1.5
		)
			return { duration: 180, css: (t) => `opacity: ${t}` };
		return flip(node, { from, to }, params);
	}

	let selected;

	function add_media() {
		const files = Array.from(this.files);
		// Reset so picking the same file(s) again re-fires `change`
		this.value = "";
		if (!files.length) return;
		actions.media.post_many(files);
	}

	let file_input;
	function on_add() {
		file_input?.click();
	}
	function on_remove() {
		if (!selected?.length) return;
		if (!confirm(`Remove ${selected.length} item(s)? This cannot be undone.`))
			return;
		actions.media.remove_many(selected);
		selected = undefined;
	}

	function on_click(media) {
		if (selected) {
			if (selected.includes(media.id)) {
				selected = selected.filter((id) => id !== media.id);
			} else {
				selected = [...selected, media.id];
			}
		} else {
			$editing_id$ = media.id;
		}
	}

	let fetching_after;
	let scroller;
	/**
	 * The same condition covers both cases: near the bottom of a long list,
	 * and a list that never filled the scroller at all (scrollTop 0,
	 * clientHeight ≥ scrollHeight). The latter just never fires `scroll`, so
	 * call it after data lands and when the viewport resizes too.
	 */
	function maybe_fetch_more() {
		if (done_after || fetching_after || !medias.length || !scroller) return;
		if (scroller.scrollTop + scroller.clientHeight + 30 > scroller.scrollHeight) {
			fetching_after = true;
			db.send(
				{
					resource: "views/all/paged",
					value: view_query({
						cursor: { after: medias[medias.length - 1].id },
					}),
				},
				() => (fetching_after = false),
				() => (fetching_after = false),
			);
		}
	}
	function on_scroll() {
		maybe_fetch_more();
	}
	// A page that didn't fill the scroller won't scroll, so it won't ask for
	// the next one on its own — try again once the cells it added are laid out.
	afterUpdate(maybe_fetch_more);
	let ro;
	onMount(() => {
		ro = new ResizeObserver(maybe_fetch_more);
		if (scroller) ro.observe(scroller);
	});
	onDestroy(() => ro?.disconnect());

	// Search folds away: find-by-scanning is the common case at a counter,
	// find-by-name is the occasional one — it costs one tap, not a bar of
	// permanent screen.
	let search = "";
	let search_open = false;
	const focus = (node) => node.focus();
	function toggle_search() {
		search_open = !search_open;
		if (!search_open && $search$) {
			search = "";
			$search$ = "";
			refresh();
		}
	}
	function on_search() {
		debounce(
			() => {
				$search$ = search;
				refresh();
			},
			400,
			"search",
		);
	}
</script>

<input
	bind:this={file_input}
	on:change={add_media}
	type="file"
	style="display:none;"
	multiple
/>

<div class="main" bind:this={scroller} on:scroll={on_scroll}>
	<div class="toolbar">
		<div class="nav-row">
			<nav class="lenses">
				{#each LENSES as [kind, label] (kind)}
					<button
						class="lens"
						class:active={$kind$ === kind}
						on:click={() => set_facet(kind)}>{label}</button
					>
				{/each}
			</nav>
			<div class="tools">
				<button
					class="tool"
					class:active={$sort$ === "size"}
					title="What's big?"
					on:click={toggle_size_sort}
				>
					<svg viewBox="0 0 16 16" fill="currentColor">
						<path
							d="M1 13h4v2H1v-2zm0-4h7v2H1V9zm0-4h10v2H1V5zm0-4h14v2H1V1z"
						/>
					</svg>
					<span>Biggest</span>
				</button>
				<button
					class="tool"
					class:active={search_open}
					title="Search by name or id"
					on:click={toggle_search}
				>
					<svg viewBox="0 0 16 16" fill="currentColor">
						<path
							d="M11.742 10.344a6.5 6.5 0 1 0-1.397 1.398h-.001c.03.04.062.078.098.115l3.85 3.85a1 1 0 0 0 1.415-1.414l-3.85-3.85a1.007 1.007 0 0 0-.115-.1zM12 6.5a5.5 5.5 0 1 1-11 0 5.5 5.5 0 0 1 11 0z"
						/>
					</svg>
				</button>
			</div>
		</div>
		{#if search_open}
			<input
				class="search"
				type="search"
				placeholder="Name or id…"
				bind:value={search}
				on:input={on_search}
				use:focus
				transition:slide={{ duration: 150 }}
			/>
		{/if}
	</div>

	<!-- Justified rows: each cell's width is its aspect ratio × the row height
	     (flex-basis), and rows fill the container because every cell grows in
	     proportion to that same ratio — one scale factor per row, so the row
	     stays one height. The probe knows every shape up front, which is what
	     makes this deterministic: no reflow when thumbs land. -->
	<div class="flow">
		<!-- `animate:` has to sit on the each block's immediate child, so every
		     slot — header or cell — is one element that knows which it is. -->
		{#each items as item (item.key)}
			<div
				style={item.media ? `--ar: ${aspect_of(item.media)}` : ""}
				class:head={!item.media}
				class:element={item.media}
				class:clickable={item.media && !selected}
				class:selected={item.media && selected?.includes(item.media.id)}
				class:selectable={item.media &&
					selected &&
					!selected.includes(item.media.id)}
				animate:move={{ duration: travel }}
				in:fade={{ duration: 180 }}
				on:click={() => item.media && on_click(item.media)}
			>
				{#if item.month}
					<h2 class="month-h">{item.month}</h2>
				{:else if item.day}
					<h3 class="day-h">{item.day}</h3>
				{:else}
					<!-- `sizes` is what makes the probe-derived srcset mean anything: without
					     it the browser assumes 100vw and always picks the largest. An estimate
					     of the cell's real width (shape × tallest row, plus typical row growth);
					     both candidates are pre-warmed keys, so a retina cell costs no extra build. -->
					<Media
						media={item.media}
						query="type=image/webp&max=500_2"
						sizes="{Math.round(aspect_of(item.media) * 320)}px"
						grid
					/>
					{#if $sort$ === "size"}
						<span class="size-chip">
							{bytes_to_pretty(item.media.meta?.size)}
						</span>
					{/if}
				{/if}
			</div>
		{/each}
	</div>

	{#if !medias.length}
		{#if !loaded_once}
			<div class="scroll-hint">
				<Loading size="48px" />
			</div>
		{:else if $search$}
			<div class="scroll-hint">No results for "{$search$}".</div>
		{:else if $kind$}
			<div class="scroll-hint">{EMPTY_BY_FACET[$kind$]}</div>
		{:else}
			<div class="scroll-hint">
				No media yet 🌱<br />
				Drag &amp; drop files anywhere, or click + to upload.
			</div>
		{/if}
	{:else if !done_after}
		{#if fetching_after}
			<div class="scroll-hint">
				<Loading size="48px" />
			</div>
		{:else}
			<div class="scroll-hint">
				---------------------- <br />
				Scroll for more 👇
			</div>
		{/if}
	{/if}
</div>

<SelectedButtons bind:selected {on_add} {on_remove} />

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
		padding-block: 4px;
		border-bottom: 1px solid var(--border);
	}
	.nav-row {
		display: flex;
		align-items: stretch;
		gap: 8px;
	}
	.lenses {
		display: flex;
		align-items: stretch;
		gap: 2px;
		flex: 1;
		overflow-x: auto;
		scrollbar-width: none;
	}
	.lens {
		padding: 10px 14px;
		font-size: 1.05em;
		background: none;
		border: none;
		border-radius: 0;
		border-bottom: 3px solid transparent;
		color: var(--text-muted);
		white-space: nowrap;
		cursor: pointer;
	}
	.lens:hover {
		color: var(--text-bright);
	}
	.lens.active {
		color: var(--text-bright);
		font-weight: bold;
		border-bottom-color: var(--selection);
	}
	.tools {
		display: flex;
		align-items: center;
		gap: 4px;
	}
	.tool {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 6px 10px;
		background: none;
		border: 1px solid transparent;
		border-radius: 999px;
		color: var(--text-muted);
		cursor: pointer;
	}
	.tool svg {
		width: 16px;
		height: 16px;
	}
	.tool:hover {
		color: var(--text-bright);
	}
	.tool.active {
		color: var(--text-bright);
		background: var(--selection);
		border-color: var(--selection);
	}
	.search {
		width: 100%;
		margin-block: 4px;
	}
	.flow {
		--row-h: 170px;
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
	}
	@media (min-width: 56rem) {
		.flow {
			--row-h: 230px;
		}
	}
	@media (min-width: 92em) {
		.flow {
			--row-h: 270px;
		}
	}
	/* The last row keeps its natural size instead of ballooning to fill:
	   a giant spacer takes the leftover space. */
	.flow::after {
		content: "";
		flex-grow: 1e4;
	}
	/* Headers live *in* the flow, spanning it — one container keeps every
	   cell's identity across a lens change (see `make_items`) */
	.head {
		width: 100%;
	}
	.month-h {
		margin: 0.8em 0 0.2em;
	}
	.day-h {
		margin: 0.4em 0 0.2em;
		font-size: 0.9em;
		color: var(--text-muted);
	}
	.scroll-hint {
		margin-block: 1em;
		padding-block: 20vh;
		padding-top: 1em;
		margin: auto;
		text-align: center;
		font-size: 1.4em;
		font-weight: bold;
		/* height: 30vh; */
	}
	.clickable {
		cursor: pointer;
	}
	.clickable:hover {
		outline: 1px solid var(--selection);
	}
	.element {
		position: relative;
		overflow: hidden;
		aspect-ratio: var(--ar, 1);
		flex-basis: calc(var(--ar, 1) * var(--row-h));
		flex-grow: var(--ar, 1);
		/* A sparse line must not justify into a monster — one portrait wrapping
		   alone on a phone would fill the whole row. Growth stops at 1.3× the
		   target height; every cap in a line corresponds to that same height, so
		   the row stays uniform and just goes ragged instead of giant. Kept
		   close to 1× on purpose: capped (sparse) rows and justified (dense)
		   rows should land in the same height band, or the sparse ones read
		   as inexplicably bigger. */
		max-width: calc(var(--ar, 1) * var(--row-h) * 1.3);
	}
	.size-chip {
		position: absolute;
		left: 4px;
		top: 4px;
		padding: 0 4px;
		font-size: 0.8em;
		font-weight: bold;
		color: #fff;
		background: #000a;
		border-radius: 3px;
		pointer-events: none;
	}
</style>
