<script>
	/**
	 * The field — build mode's dense grid (`docs/room.md` §1, §6): the
	 * field of meaning you paint. 25+ measured cells across, real
	 * thumbnails, and every marker carrying honest information — the wash
	 * (`--lens`/`--lens-a`), the certainty ring (`--ring`), the person dot
	 * (`--dot`), the date caption. Everything repaints synchronously from
	 * the snapshot; **nothing here touches the network** except the
	 * thumbnails' own `<img>`/`Media` elements.
	 *
	 * The contract (Room and Rail are built against it):
	 * - `snap` — `snapshot.js`'s shape `{facts, marks, colours, places, sets}`
	 * - `ids` — ordered matched ids (Room applies fences); these render
	 * - `total` — the honest total (`ids.length` today; the prop stays)
	 * - `question` — `{membership, q, clock, order, layout}`; read-only
	 *   here (the clock for the date lens, the layout for which branch to
	 *   draw). The field **never** writes it, and it never *peeks* either:
	 *   what shape the grid is in is the question's own `layout`, chosen in
	 *   the rail's picker (docs/room.md §1/§6) — the grid's old local
	 *   `Flat | Tree` override looked like an edit and was reset by the
	 *   next question, which is why it's gone
	 * - `lens` — the rail's grammar (`lens.js`), or null
	 * - `paint` — `(id) => style|null`, the chip-hover override; wins
	 *   over the lens per cell
	 * - `strength` — the sweep's `Map<id, s>`, for the strength lens
	 * - `settling` — the sweep's list; a one-line quiet note, never a jump
	 * - `on_open(id)` / `on_remove(id)` (null = no ×) / `on_clear()`
	 *
	 * The grid is measured, never guessed (the play room's `:935–941`):
	 * 34/40/46 px cells by real width, square rows to the pixel, `row
	 * dense` flow — the flat field too, not just the tree (§1.3's fix).
	 * The tree branch lays out the **whole** membership (§4.1's fix); the
	 * DOM stays bounded by the render limit and the boxes' own sampling.
	 */
	import Media from "./Media.svelte";
	import Near from "./Near.svelte";
	import TreeBox from "./TreeBox.svelte";
	import { bytes_to_pretty } from "@utils/utils";
	import { person_hues } from "./anchors";
	import { THUMB_SMALL, thumb_href, thumb_missed } from "./attic";
	import {
		KIND_GLYPH,
		KIND_HUE,
		TINT_BUILD,
		cell_style,
		clock_ts,
		ext_word,
		fact_label,
		fact_title,
		fmt_when,
		media_of,
		on_counter,
		span_of,
	} from "./lens";
	import { build_tree, tree_line } from "./tree";

	export let snap;
	export let ids = [];
	export let total = 0;
	export let question = undefined;
	export let lens = null;
	export let paint = undefined;
	export let strength = null;
	export let settling = [];
	/** What the shape on the picker isn't doing, when nobody above us is
	 * saying it (`views.js`'s `layout_notice`). The browse split has head
	 * lines of its own and passes `""`; the build split has none, and the
	 * field only ever draws flat-or-tree — so without this a grouping
	 * shape renders flat there with nothing said, which is the one thing
	 * a degrade may not do. */
	export let layout_note = "";
	export let on_open = undefined;
	export let on_remove = undefined;
	export let on_clear = undefined;

	// ── density: measured, never guessed ────────────────────────────────
	let gw = 0;
	$: cell_px = gw < 480 ? 34 : gw < 900 ? 40 : 46;
	$: inner = Math.max(160, gw || 900);
	$: cols = Math.max(6, Math.floor(inner / (cell_px + 3)));
	// The row height is the column width, to the pixel — a grid that lets
	// rows size themselves puts a rectangle where a square was as soon as
	// a row holds only boxes.
	$: row_px = Math.max(16, (inner - (cols - 1) * 3) / cols);

	// ── flat ⇄ tree: the question's own layout, nothing else ────────────
	// There is no local override here. A shape is a question edit, and
	// every question edit goes through the rail (`docs/room.md` §1); the
	// old `picked` peek made the grid's own toggle mean something different
	// from the rail's `Flat ▾` select, in the one place the room can't
	// afford two answers. Browse (rail closed) reads; build writes.
	$: mode = question?.layout === "tree" ? "tree" : "flat";
	// Asked for the tree before `facts/places` landed: the flat field and
	// a quiet word, never an empty pretend-tree.
	$: treeless = mode === "tree" && !snap?.places;

	// ── the render window: 400, doubling on ask ─────────────────────────
	let limit = 400;
	$: shown = ids.slice(0, limit);

	// Reactive on purpose: a fresh snap page must reread the rows even
	// when the ids' identity survives it.
	$: facts_of = (list) => {
		const out = [];
		for (const id of list) {
			const f = snap?.facts?.get(id);
			if (f) out.push(f);
		}
		return out;
	};

	// The tree is laid out over the WHOLE membership — the boxes' own
	// sampling keeps their texture bounded; only the loose cells beside
	// them ride the render limit.
	$: tree =
		mode === "tree" && snap?.places
			? build_tree(facts_of(ids), snap.places, { cols, row_px })
			: undefined;
	$: line = tree ? tree_line(tree) : "";
	$: cells = tree ? tree.cells.slice(0, limit) : facts_of(shown);
	$: hidden = tree ? tree.cells.length - cells.length : total - shown.length;

	// ── the lens's context: everything local, repainted in-frame ────────
	$: clock = question?.clock ?? "taken";
	$: span = span_of(snap, shown, clock);
	$: hues = person_hues(
		snap ? [...snap.marks.values()].filter((e) => e.kind === "person").map((e) => e.word) : [],
	);
	$: ctx = { span, clock, strength, hues, tint: TINT_BUILD };
	// The chip-hover override wins per cell; the lens paints the rest.
	$: style_of = (id) => paint?.(id) ?? (lens ? cell_style(snap, id, lens, ctx) : "");
	$: tree_paint = (fact) => style_of(fact.id);
	$: cap_of = (fact) => fmt_when(clock_ts(fact, clock, snap?.places));
	const open_fact = (fact) => on_open?.(fact.id);

	const title_of = (fact) => fact_title(fact, bytes_to_pretty);

	// ── the thumbnails: real pixels, honestly asked for ─────────────────
	// On the counter, the four kinds the pre-warmed poster key serves ride
	// the Media component (waveforms and first pages included); an attic
	// image/video asks the machines' thumb door by content hash, at the
	// cells' own size (`THUMB_SMALL` — a 46px cell has no use for a 500²
	// raster, and 400 of them held decoded is what makes a field crawl);
	// every other kind wears its glyph and asks for nothing.
	const MEDIA_KINDS = ["image", "video", "audio", "document"];
	const ATTIC_THUMBS = ["image", "video"];
	// The thumb door's 204 lands as an error — remembered, so the glyph
	// holds and the ask never repeats (All.svelte's idiom). A "come back"
	// (`202`) is not that: the cell's probe waits it out and the element
	// paints the bytes when they land; if the queue outlasts the probe
	// budget the cell wears its glyph for now, claiming nothing about the
	// file (`no_thumb` stays for a real 204, and a fresh mount asks again).
	let no_thumb = new Set();
	let missed = new Set();
	const thumb_miss = async (event, fact) => {
		const said = await thumb_missed(event);
		if (said === "none") no_thumb = new Set(no_thumb).add(fact.b3);
		else if (said !== "ready") missed = new Set(missed).add(fact.b3);
	};

	// The settling word, in the strips' own vocabulary.
	const DIM_WORDS = { text: "words", near: "similar", machine: "machines", date_range: "touched" };
	$: settling_note = (settling ?? []).map((d) => DIM_WORDS[d] ?? d).join(" · ");

	const show_more = () => (limit = Math.min(total, limit * 2));
</script>

<div class="field" bind:clientWidth={gw}>
	<!-- one slim head: the quiet notes on the left. Fixed height — a note
	     appearing may not shove the grid. No layout toggle: the shape is
	     the question's, and it is picked in the rail (docs/room.md §1).
	     The band this line sits in is the shell's parked gear's, so the
	     whole head clears the corner as one `.notch-clear` block — the
	     same discipline Room's own head lines wear (docs/ui/chrome.md),
	     and the class is the no-op it is on a door with no machine. -->
	<div class="head notch-clear">
		{#if settling_note}
			<span class="note" title="A word-set hasn't landed yet — nothing is excluded meanwhile."
				>still settling: {settling_note}</span
			>
		{/if}
		{#if treeless}
			<span class="note">the tree hasn't answered yet</span>
		{/if}
		{#if layout_note}
			<span class="note">{layout_note}</span>
		{/if}
	</div>

	{#if snap}
		{#if !cells.length && !tree?.boxes.length}
			<div class="more">
				Nothing matches — loosen a strip, or
				<button class="quiet" on:click={() => on_clear?.()}>clear</button>
			</div>
		{:else}
			<div class="cells" style="--cols:{cols}; --row:{row_px}px">
				{#if tree}
					{#each tree.boxes as box (box.key)}
						<TreeBox node={box} paint={tree_paint} on_open={on_open ? open_fact : undefined} />
					{/each}
				{/if}
				{#each cells as fact (fact.id)}
					<div
						class="cell"
						class:clickable={on_open}
						style="--kh:{KIND_HUE[fact.kind] ?? KIND_HUE.other};{style_of(fact.id)}"
						title={title_of(fact)}
					>
						<div class="tap" on:click={() => on_open?.(fact.id)}>
							<!-- The member's own tile, always underneath: the kind's
							     glyph, or the name's extension when the kind has none.
							     A picture lands on top of it; a cell whose picture is
							     late wears `deriving…` over it (`Media`, FEEL-2) — and a
							     cell whose picture is not asked for yet (not near the
							     viewport, `Near`) is simply itself. -->
							{#if fact.kind !== "other"}
								<span class="glyph" aria-hidden="true">
									{KIND_GLYPH[fact.kind] ?? KIND_GLYPH.other}
								</span>
							{:else if ext_word(fact.name)}
								<!-- `other` never wears the `❔`: the extension when the
								     name has one, the kind's quiet hue when it doesn't -->
								<span class="ext" aria-hidden="true">{ext_word(fact.name)}</span>
							{/if}
							{#if on_counter(fact) && MEDIA_KINDS.includes(fact.kind)}
								<Near>
									<Media
										media={media_of(fact)}
										query="type=image/webp&max=500_2"
										sizes="{cell_px}px"
										grid
									/>
								</Near>
							{:else if !on_counter(fact) && ATTIC_THUMBS.includes(fact.kind) && fact.b3 && !no_thumb.has(fact.b3) && !missed.has(fact.b3)}
								<Near>
									<img
										class="thumb"
										src={thumb_href({ blake3: fact.b3 }, THUMB_SMALL)}
										alt={fact_label(fact)}
										loading="lazy"
										on:error={(event) => thumb_miss(event, fact)}
									/>
								</Near>
							{/if}
						</div>
						{#if lens || paint}<i class="wash" />{/if}
						{#if lens?.type === "person"}<i class="dot" />{/if}
						{#if lens?.type === "date"}<span class="when">{cap_of(fact)}</span>{/if}
						{#if on_remove}
							<button
								class="remove"
								title="Take this out of the view"
								on:click|stopPropagation={() => on_remove(fact.id)}
							>
								×
							</button>
						{/if}
					</div>
				{/each}
			</div>
			{#if hidden > 0}
				<div class="more">
					{hidden.toLocaleString()} more match — narrow it down, or
					<button class="quiet" on:click={show_more}>show more</button>
				</div>
			{/if}
			{#if line}<p class="tree-line">{line}</p>{/if}
		{/if}
	{/if}
</div>

<style>
	.field {
		min-width: 0;
	}
	/* the head is a fixed-height slot: a note appearing may not shove the
	   grid, and the head is empty (not absent) when nothing is being said */
	.head {
		display: flex;
		align-items: center;
		gap: 0.6em;
		min-height: 2em;
	}
	.note {
		color: var(--text-muted);
		font-size: 0.85em;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* the grid: measured tracks, square rows, dense flow — the tree's
	   boxes span whole tracks in the same grid the flat field uses */
	.cells {
		display: grid;
		grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
		grid-auto-rows: var(--row);
		gap: 3px;
		grid-auto-flow: row dense;
	}
	.cell {
		position: relative;
		border-radius: 3px;
		overflow: hidden;
		/* a cell with no picture wears its kind's hue, faintly — a fact
		   the row carries, and enough surface for the wash to read on */
		background: hsl(var(--kh, 220) 30% 45% / 0.25);
		box-shadow: 0 0 0 2px var(--ring, transparent);
		opacity: calc(1 - var(--dim, 0) * 0.7);
		/* 400 cells stay cheap: offscreen ones skip paint entirely */
		content-visibility: auto;
		transition:
			opacity 200ms ease,
			box-shadow 120ms ease;
	}
	.tap {
		width: 100%;
		height: 100%;
		display: grid;
		place-items: center;
	}
	.clickable .tap {
		cursor: pointer;
	}
	.thumb {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}
	.glyph {
		/* the member's own mark sits under the picture, not in the flow:
		   the cell's one in-flow child is the picture itself */
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		font-size: 0.9em;
		opacity: 0.8;
	}
	/* the extension — what a person calls the file — in the tile's own
	   quiet voice; it may clip, the tooltip carries the whole name */
	.ext {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		max-width: 100%;
		padding: 0 2px;
		overflow: hidden;
		white-space: nowrap;
		font-size: 9px;
		letter-spacing: 0.02em;
		color: var(--text-muted);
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
	.dot {
		position: absolute;
		top: 3px;
		right: 3px;
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--dot, transparent);
	}
	.when {
		position: absolute;
		bottom: 1px;
		left: 0;
		right: 0;
		text-align: center;
		font-size: 0.6em;
		color: #fff;
		text-shadow: 0 1px 2px #000;
		pointer-events: none;
	}
	.more {
		padding: 0.8em 0;
		text-align: center;
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.quiet {
		border: none;
		background: none;
		padding: 0;
		font-size: inherit;
		color: var(--links, #8ac);
		text-decoration: underline;
		cursor: pointer;
	}
	.tree-line {
		margin: 4px 2px 8px;
		color: var(--text-muted);
		font-size: 0.85em;
	}
	.remove {
		position: absolute;
		top: 2px;
		right: 2px;
		width: 18px;
		height: 18px;
		line-height: 16px;
		text-align: center;
		border-radius: 999px;
		border: none;
		background: rgba(0, 0, 0, 0.55);
		color: #fff;
		cursor: pointer;
		padding: 0;
		font-size: 12px;
	}
	.remove:hover {
		background: rgba(0, 0, 0, 0.8);
	}
</style>
