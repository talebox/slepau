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
	import { Link } from "routing";
	import { at } from "./base";
	import { actions, db, editing_id$, search$, kind$, sort$, view_list$, view_query, PAGE } from "./store";
	import { afterUpdate, onMount, onDestroy, tick } from "svelte";
	import { fade, slide } from "svelte/transition";
	import Media from "./Media.svelte";
	import Empty from "./Empty.svelte";
	import Loading from "@comps/Loading.svelte";
	import { debounce } from "@utils/timeout";
	import { bytes_to_pretty } from "@utils/utils";
	import { aspect_of } from "@utils/media";
	import { covering } from "@stores/cover";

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
		image: { title: "No images yet", emoji: "📷" },
		video: { title: "No video yet", emoji: "🎬" },
		audio: { title: "No audio yet", emoji: "🎵" },
		document: { title: "No docs yet", emoji: "📄" },
		other: { title: "Nothing else here", emoji: "📦" },
	};

	let medias = [],
		done_after = false,
		loaded_once = false;
	/** Does the next fresh slice belong at the top? (a new lens does) */
	let to_top = false;
	let incoming = db.subscribeTo("views/all/paged", {
		request_on: "subscription",
	});

	$: if ($incoming) on_answer($incoming);

	function on_answer(answer) {
		const {
			query: { cursor, limit },
		} = answer;
		// Reuse objects already on screen; fresh server clones would make
		// Media.svelte re-render and churn the grid for no visual gain
		const by_id = new Map(medias.map((v) => [v.id, v]));
		const merged = answer.data.map((v) => by_id.get(v.id) ?? v);
		if (cursor?.after) {
			let i = medias.findIndex((v) => v.id === cursor.after);
			if (i >= 0) {
				// Server data starts at the cursor, so it replaces the list from
				// there on. No transition: a page landing under your scroll isn't
				// a scene change, it's the floor extending. The one thing it does
				// get is a fade, so the next page doesn't appear out of thin air.
				appending = true;
				medias = [...medias.slice(0, i), ...merged];
				if (merged.length < limit) done_after = true;
				tick().then(() => (appending = false));
			}
		} else {
			// A whole-list answer is a scene change — one swap, one transition
			swap(() => {
				loaded_once = true;
				done_after = merged.length < limit;
				medias = merged;
				// What the rows on screen *actually* follow. The chips and the
				// Moments sections wait for this rather than the buttons: acting
				// on the click re-arranged the old list — a whole spurious layout
				// animating — with the real answer landing on top mid-flight.
				shown_sort = answer.query.sort ?? "created";
				shown_kind = answer.query.kind ?? "";
			});
		}
	}

	/**
	 * Every scene change walks through one door: a browser View Transition.
	 * The browser snapshots the old state, we mutate and settle, it snapshots
	 * the new one — then every *named* cell morphs from its old rect to its
	 * new one (position and size both), leavers fade out, arrivals fade in.
	 * Lens, sort, search, a delete's re-request: same door, same behavior.
	 * A transition started while one runs skips the old one to its end — the
	 * interruption handoff we used to hand-roll. The scroll jump happens
	 * *inside* the mutation, so a lens landing at its top is one continuous
	 * move. No browser support (or reduced motion) degrades to the swap alone.
	 */
	async function swap(mutate) {
		const settle = async () => {
			mutate();
			await tick();
			if (to_top && scroller) scroller.scrollTop = 0;
			to_top = false;
		};
		// The first answer isn't a scene *change* — there is no old scene, just
		// the loading hint. And it lands while the shell's arrival is still
		// playing (the dive's gear covering the screen), so a transition here
		// captures the machine mid-flight and stutters the very animation the
		// person is watching: a stray gear frame in the top layer. Cut straight
		// to the grid; transitions are for the swaps that follow.
		//
		// Same refusal while the shell's slab is up (`covering`) — a second
		// answer often lands during the crossing, and its snapshots paint in the
		// browser's top layer, above the slab's z: the grid flashed *over* the
		// cover for a frame. Nobody can see a scene change behind a cover anyway,
		// and the capture cost only prolongs the calm hold.
		if (
			!loaded_once ||
			covering() ||
			!document.startViewTransition ||
			matchMedia("(prefers-reduced-motion: reduce)").matches
		)
			return settle();
		name_cells();
		transitioning = true;
		const vt = document.startViewTransition(async () => {
			await settle();
			name_cells();
		});
		// A page landing mid-flight re-packs every row underneath the overlay,
		// and the whole re-pack pops into view the moment it lifts. The floor
		// can wait 300ms.
		vt_current = vt;
		const done = () => {
			// A swap that interrupted this one owns the flag now
			if (vt_current !== vt) return;
			transitioning = false;
			maybe_fetch_more();
		};
		vt.finished.then(done, done);
	}
	/**
	 * The only cells that fade in on their own are the ones a page appends —
	 * a swap's arrivals are already being faded in by the view transition,
	 * and two fades over the same pixels is the double-animation that reads
	 * as jank. It shows up exactly where nothing is shared between the two
	 * lenses (audio → docs: every cell is an arrival), and not at all where
	 * most cells survive the change (all → images).
	 */
	let appending = false;
	const cell_in = (node) => (appending ? fade(node, { duration: 180 }) : { duration: 0 });
	/**
	 * A name is capture cost and every named cell is animated whether anyone
	 * can see it or not — so only cells within reach of the viewport carry
	 * one into the snapshot. Named on both sides = a morph; named on one =
	 * an exit or an entrance; unnamed = part of the background crossfade.
	 */
	function name_cells() {
		if (!flow_el || !scroller) return;
		const h = scroller.clientHeight;
		const top = scroller.scrollTop;
		for (const el of flow_el.children) {
			const near =
				el.offsetTop + el.offsetHeight > top - h / 2 &&
				el.offsetTop < top + h * 1.5;
			el.style.viewTransitionName = near ? el.dataset.vt : "none";
		}
	}
	// Stable across swaps (the media id / header text) and a valid CSS
	// custom-ident — keys carry spaces and colons
	const vt_name = (key) => "vt-" + key.replace(/[^a-zA-Z0-9_-]/g, "_");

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
	// size sort is its own narration. Derived from what arrived, not from
	// the clicked button (see the incoming block).
	$: sectioned = shown_kind === "image" && shown_sort === "created";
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

	/** What the rows on screen actually follow (see `on_answer`) */
	let shown_sort = "created";
	let shown_kind = "";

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
	let transitioning = false;
	let vt_current;
	let scroller;
	let flow_el;
	/**
	 * The same condition covers both cases: near the bottom of a long list,
	 * and a list that never filled the scroller at all (scrollTop 0,
	 * clientHeight ≥ scrollHeight). The latter just never fires `scroll`, so
	 * call it after data lands and when the viewport resizes too.
	 */
	function maybe_fetch_more() {
		if (done_after || fetching_after || transitioning || !medias.length || !scroller)
			return;
		if (scroller.scrollTop + scroller.clientHeight + 30 > scroller.scrollHeight) {
			fetching_after = true;
			db.send(
				{
					resource: "views/all/paged",
					value: view_query({
						cursor: { after: medias[medias.length - 1].id },
						// One page at a time: the screenful-sized limit is for
						// whole-list swaps, not for every scroll notch
						limit: PAGE,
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

	// The lenses scroll horizontally when the facet row overflows; a soft
	// shadow cast from the tools' left edge says "there's more this way"
	// while it does. `can_right` is recomputed on scroll and on every resize
	// of the row — a search toggle repacks the nav-row's widths, the viewport
	// changes on rotate/resize, and the fonts settling late can flip it too.
	let lenses_el;
	let can_right = false;
	function measure_lenses() {
		const el = lenses_el;
		if (el) can_right = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
	}
	let ro_lens;
	onMount(() => {
		ro_lens = new ResizeObserver(measure_lenses);
		if (lenses_el) ro_lens.observe(lenses_el);
	});
	onDestroy(() => ro_lens?.disconnect());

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
	<div class="toolbar serration-pad">
		<div class="nav-row notch-clear">
			<nav
				class="lenses"
				bind:this={lenses_el}
				on:scroll={measure_lenses}
				class:more-right={can_right}
			>
				{#each LENSES as [kind, label] (kind)}
					<button
						class="lens"
						class:active={$kind$ === kind}
						on:click={() => set_facet(kind)}>{label}</button
					>
				{/each}
			</nav>
			<div class="tools">
				<!-- The attic — the island's second room (docs/anchor.md, M2b), not
				     another lens on the gallery: your machines' files, browsed as
				     the folders they came in. Same island, so a Link, not app_href. -->
				<Link class="tool" to={at("/attic")} title="Your machines' files">
					<svg viewBox="0 0 16 16" fill="currentColor">
						<path
							d="M0 2a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1v7.5A2.5 2.5 0 0 1 12.5 15h-9A2.5 2.5 0 0 1 1 12.5V5a1 1 0 0 1-1-1V2zm2 3v7.5A1.5 1.5 0 0 0 3.5 14h9a1.5 1.5 0 0 0 1.5-1.5V5H2zm13-3H1v2h14V2zM5 7.5a.5.5 0 0 1 .5-.5h5a.5.5 0 0 1 0 1h-5a.5.5 0 0 1-.5-.5z"
						/>
					</svg>
					<span>Attic</span>
				</Link>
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
	<div class="flow" bind:this={flow_el}>
		<!-- `data-vt` is the cell's identity across a swap — `name_cells` promotes
		     it to a real view-transition-name for cells near the viewport. -->
		{#each items as item (item.key)}
			<!-- The fade is for pages landing under your scroll only — during a
			     swap the entrance belongs to the view transition, and layering a
			     second one on top of it is what jank is made of (see `cell_in`). -->
			<div
				style={item.media ? `--ar: ${aspect_of(item.media)}` : ""}
				data-vt={vt_name(item.key)}
				in:cell_in
				class:head={!item.media}
				class:element={item.media}
				class:clickable={item.media && !selected}
				class:selected={item.media && selected?.includes(item.media.id)}
				class:selectable={item.media &&
					selected &&
					!selected.includes(item.media.id)}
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
					{#if shown_sort === "size"}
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
			<Empty
				title={EMPTY_BY_FACET[$kind$].title}
				emoji={EMPTY_BY_FACET[$kind$].emoji}
				drag={true}
				on_add={on_add}
			/>
		{:else}
			<Empty title="No media yet" emoji="🌱" drag={true} on_add={on_add} />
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
		/* This used to reserve a `scrollbar-gutter: stable`: a swap collapses
		   the list to its first page, and if that page didn't overfill the
		   scroller the classic scrollbar blinked out until the next page landed
		   — layout width, so every justified row re-packed twice in a blink.
		   The house hides scrollbars now (`@styles/water.css`), so no scroller
		   has a gutter to lose and the width can't move; the property would be
		   inert anyway, since `scrollbar-gutter` does nothing under
		   `scrollbar-width: none`. Put both back together, or neither. */
	}
	.toolbar {
		position: sticky;
		top: 0;
		z-index: 1;
		background: var(--background-body);
		/* The notch discipline (docs/ui/chrome.md): `.serration-pad` owns the
		   top — it says the same 4px this bar always kept — so only the bottom
		   is ours to set, or the shorthand would win and eat the clearance. */
		padding-bottom: 4px;
		border-bottom: 1px solid var(--border);
	}
	.nav-row {
		display: flex;
		align-items: stretch;
		gap: 8px;
		/* …and the corner belongs to the gear by decree, so the lenses start
		   past it — `.notch-clear` carries the indent and the follow. This bar
		   sits at the island's left edge, so it owes the whole width. */
	}
	.lenses {
		display: flex;
		align-items: stretch;
		gap: 2px;
		flex: 1;
		overflow-x: auto;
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
		position: relative;
		z-index: 1;
	}
	/* The right-edge scroll cue: a 0-width caster on the tools' left edge, cast
	   leftward over the lenses' tail while more facets live off-screen right.
	   It's a sibling (`::before` on `.tools`, which doesn't scroll) so the
	   lenses' `overflow-x: auto` can't clip it, and it's stretched out to the
	   toolbar's own top/bottom edges (the nav-row sits inside the toolbar's
	   padding: serration top, 4px + border bottom) so the shadow runs the bar's
	   full height instead of just the row. Gated by `can_right`. */
	.tools::before {
		content: "";
		position: absolute;
		top: calc(-1 * (var(--serration-h, 0px) + var(--serration-gap, 4px)));
		bottom: calc(-4px - 1px);
		left: 0;
		width: 0;
		box-shadow: -8px 0 6px -4px rgba(0, 0, 0, 0.16);
		pointer-events: none;
		opacity: 0;
		transition: opacity 0.15s ease;
	}
	.lenses.more-right + .tools::before {
		opacity: 1;
	}
	@media (prefers-color-scheme: dark) {
		.tools::before {
			box-shadow: -8px 0 6px -4px rgba(0, 0, 0, 0.4);
		}
	}
	/* No press-jump on the facet/tool row: the selected lens already carries the
	   signal (`border-bottom-color`), and the global `button:active` translate
	   reads as the whole bar shifting under a tap. */
	/* `:global` under `.tools`: the attic door is a `Link`, whose <a> is
	   rendered by the routing component and so misses the scope class — one
	   set of rules covers it and the buttons alike. */
	.lens:active,
	.tools :global(.tool:active) {
		transform: none;
	}
	.tools :global(.tool) {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 6px 10px;
		background: none;
		border: 1px solid transparent;
		border-radius: 999px;
		color: var(--text-muted);
		text-decoration: none;
		cursor: pointer;
	}
	.tools :global(.tool svg) {
		width: 16px;
		height: 16px;
	}
	.tools :global(.tool:hover) {
		color: var(--text-bright);
	}
	.tools :global(.tool.active) {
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
		/* Skip layout/paint/style for off-screen cells. Safe here because the
		   box size is fully determined by `aspect-ratio` + `flex-basis` —
		   flex layout never needs the contents to size a cell. The intrinsic
		   hint matches the basis so a skipped cell reserves the same space
		   the grown cell will claim when it scrolls in. View transitions
		   only name near-viewport cells, so nothing named is ever skipped. */
		content-visibility: auto;
		contain-intrinsic-size: calc(var(--ar, 1) * var(--row-h))
			var(--row-h);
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
	/* Only the named cells animate. The root is opted out entirely: letting
	   the browser snapshot the whole page had everything that *wasn't moving*
	   (toolbar included) re-rendered as a bitmap a hair off-scale for the
	   duration, snapping true at teardown. Opted out, the page underneath
	   stays live — pixel-identical — and only the cell groups fly over it. */
	:global(:root) {
		view-transition-name: none;
	}
	/* One beat for everything: the morph and both fades end together */
	:global(::view-transition-group(*)),
	:global(::view-transition-old(*)),
	:global(::view-transition-new(*)) {
		animation-duration: 300ms;
	}
	/* The overlay lives in the top layer, so the *only* way anything stays
	   visible through a swap is to be a group of its own — the fixed buttons
	   are (SelectedButtons names them). Which group paints over which is
	   otherwise left to capture order; say it instead. */
	:global(::view-transition-group(sb-add)),
	:global(::view-transition-group(sb-select)),
	:global(::view-transition-group(sb-del)) {
		z-index: 10;
	}
	/* The shell's machine is the other fixed thing a swap must not bury — the
	   save that triggered the swap is the save its gear rolls in to report, so
	   the two always play at once. Its layer carries the name
	   (`Machine.svelte`); here it stands above the flying cells, its old frame
	   is dropped and its new image left unanimated — the "new" image is a live
	   capture, so the gear keeps moving instead of crossfading against a frozen
	   frame of itself. Inert on the standalone door, where there is no machine. */
	:global(::view-transition-group(machine)) {
		z-index: 20;
		/* The layer is fixed, inset 0, in both scenes — there is no geometry to
		   tween, so don't: a group animation would move a live gear for reasons
		   of its own (any capture-rect difference between the two snapshots
		   reads as the gear twitching sideways mid-swap). */
		animation: none;
	}
	:global(::view-transition-old(machine)) {
		display: none;
	}
	:global(::view-transition-new(machine)) {
		animation: none;
	}
</style>
