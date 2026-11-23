<script>
	/**
	 * The field — build mode's dense grid (`docs/room.md` §1, §6): the
	 * field of meaning you paint. 25+ measured cells across, real
	 * thumbnails, and every marker carrying honest information — the wash
	 * (`--lens`/`--lens-a`), the certainty ring (`--ring`), the person dot
	 * (`--dot`), the date caption. Everything repaints synchronously from
	 * the snapshot; **nothing here touches the network** except the two
	 * picture components a cell mounts — `Thumb` for an attic cell, `Media`
	 * for a counted one.
	 *
	 * The contract (Room and Rail are built against it):
	 * - `snap` — `snapshot.js`'s shape `{facts, marks, colours, places, sets}`
	 * - `ids` — ordered matched ids (Room applies fences); these render
	 * - `total` — the honest total (`ids.length` today); the tree's window
	 *   reads it as the ceiling `show more` may grow to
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
	 * - `why` — the box's own sentence per settling dimension, for the
	 *   reasons that are not a wait (`rail.js`'s `settling_note`)
	 * - `on_open(id)` / `on_clear()`
	 *
	 * The grid is measured, never guessed (the play room's `:935–941`):
	 * 34/40/46 px cells by real width, square rows to the pixel, `row
	 * dense` flow — the flat field too, not just the tree (§1.3's fix).
	 * The tree branch lays out the **whole** membership (§4.1's fix); the
	 * DOM stays bounded by the render limit and the boxes' own sampling.
	 *
	 * **The flat field renders a band around the screen** (`docs/room.md` §6,
	 * FEEL-3): a question can hold the whole library, and it used to mount a
	 * fixed 400 cells of it — every one of them re-derived on every
	 * keystroke and every cut drag. Now the rows within a band of the
	 * viewport are the DOM, with two full-row spacers carrying the rest as
	 * tracks: the grid's columns, its row height, its scroll height and the
	 * row each visible cell lands on are exactly what an unwindowed field
	 * would have shown, so nothing about the field's own layout is
	 * approximated. The band is ±`WINDOW_GRACE` screens and **held**
	 * (`lens.js`'s `window_step`, pure and pinned there): it only moves when
	 * the viewport comes near its edge, a half-screen step at a time, so a
	 * scroll re-slices the grid twice a screen at most instead of once a row
	 * — and the cells the hand is about to reach are already mounted, `Near`
	 * has already asked for their pictures, so a scroll is not a page of
	 * blanks. The whole list is reachable by scrolling, so the flat field has
	 * no `show more` left to offer (the tree keeps its own — its boxes span
	 * tracks and its cells are the boxes' sampling). Taking a record out of
	 * the view is not the field's verb: the per-cell × sat under every
	 * picture (`.near`'s z-index) and made every cell a trap; removal lives
	 * where it is asked for on purpose (the rail's fence and the browse
	 * selection's own `SelectedButtons`).
	 */
	import { afterUpdate, onMount } from "svelte";
	import Media from "./Media.svelte";
	import Near from "./Near.svelte";
	import Thumb from "./Thumb.svelte";
	import TreeBox from "./TreeBox.svelte";
	import { bytes_to_pretty } from "@utils/utils";
	import { poster_q_box } from "@utils/media";
	import { person_hues } from "./anchors";
	import {
		KIND_GLYPH,
		KIND_HUE,
		TINT_BUILD,
		band_range,
		cell_style,
		clock_ts,
		eager_band,
		ext_word,
		fact_title,
		fmt_when,
		media_of,
		poster_cell,
		span_of,
		tree_of,
		window_step,
	} from "./lens";
	import { settling_note } from "./rail";
	import { places_state, source_refusal } from "./snapshot";
	import { build_tree, tree_line } from "./tree";

	export let snap;
	export let ids = [];
	export let total = 0;
	export let question = undefined;
	export let lens = null;
	export let paint = undefined;
	export let strength = null;
	export let settling = [];
	/** Why each settling dimension is settling — the box's own sentence
	 * when it refused or a clause can't be read (`engine.js`'s `sweep.why`),
	 * so the head note never calls a failure a wait (`docs/room.md` §6). */
	export let why = {};
	/** What the shape on the picker isn't doing, when nobody above us is
	 * saying it (`views.js`'s `layout_notice`). The browse split has head
	 * lines of its own and passes `""`; the build split has none, and the
	 * field only ever draws flat-or-tree — so without this a grouping
	 * shape renders flat there with nothing said, which is the one thing
	 * a degrade may not do. */
	export let layout_note = "";
	export let on_open = undefined;
	export let on_clear = undefined;

	// ── density: measured, never guessed ────────────────────────────────
	let gw = 0;
	let field_el;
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
	// Asked for the tree before `facts/places` landed, **wholly** — a
	// partial walk is not a smaller tree, it is no tree (`docs/room.md`
	// §2): the flat field and a quiet word, never a pretend-tree drawn from
	// half the box. The word is the door's own sentence when the walk
	// failed or stopped short.
	$: treeless = mode === "tree" && places_state(snap) !== "landed";
	$: treeless_note = source_refusal(snap, "places") || "the tree hasn't answered yet";

	// ── the render window: what is on screen, not what the question holds ─
	// Flat, the field is one row of `cols` cells at a time, so only the rows
	// within a screen of the viewport are in the DOM — with a full-row spacer
	// above and below, the grid's tracks and its scroll height stay exactly
	// what they were: the field is *windowed*, not shortened (FEEL-3). The
	// tree keeps its own render limit (its boxes span tracks up and down the
	// grid, and its cells are the boxes' own sampling), and doubles on ask.
	const FLAT_HEAD = 400;
	let limit = FLAT_HEAD;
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
		mode === "tree" && !treeless ? build_tree(facts_of(ids), snap.places, { cols, row_px }) : undefined;
	$: line = tree ? tree_line(tree) : "";
	$: all_cells = tree ? tree.cells.slice(0, limit) : facts_of(ids);

	// How many rows the whole list makes, and **which of them the field
	// mounts**: a band of the viewport plus two screens each way, laid and
	// held by `lens.js`'s `window_step` (pure, pinned there) — the band only
	// moves when the viewport comes near its edge, so a scroll does not
	// re-slice the grid row by row.
	let measured = false;
	let scroller = null;
	let top = 0;
	let vh = 0;
	const ROW_GAP = 3;
	$: row_h = row_px + ROW_GAP;
	$: view_h = vh || (typeof innerHeight === "number" ? innerHeight : 900);
	// `win` is the band itself: `window_step` hands back the same object
	// while the rule holds it, so a plain scroll runs the rule and changes
	// nothing — and Svelte's each-block leaves every mounted cell alone.
	let win = null;
	function move_win(len, per, h, t, v, ready) {
		const next = window_step(win, {
			len,
			cols: per,
			row_h: h,
			top: t,
			view: v,
			ready,
			head: FLAT_HEAD,
		});
		if (next !== win) win = next;
	}
	// The arguments are the scene's own: a keystroke, a resize, a scroll.
	$: move_win(all_cells.length, cols, row_h, top, view_h, measured);
	$: start = tree ? 0 : win ? win.start : 0;
	$: end = tree ? all_cells.length : win ? win.end : 0;
	$: cells = all_cells.slice(start, end);
	$: hidden = tree ? tree.cells.length - all_cells.length : 0;

	/** The box the pane scrolls in: the nearest ancestor that really
	 * scrolls (the build split's `.gridwrap`, the room's `.main` for a tree
	 * in browse), the document itself as the floor. */
	const scroll_parent = (el) => {
		for (let p = el?.parentElement; p; p = p.parentElement) {
			const oy = getComputedStyle(p).overflowY;
			if (oy === "auto" || oy === "scroll" || oy === "overlay") return p;
		}
		return document.scrollingElement ?? document.documentElement;
	};
	let ro;
	let cells_el;
	/** Which of the mounted `cells` are inside the ask's band (`lens.js`'s
	 * `eager_band`), as `[lo, hi)` indices: the rows a screen above and below
	 * the box. The window mounts two screens each way, but a mounted cell does
	 * not *ask* until an observer sees it — and the pane clips that observer's
	 * margin, so without this the cells above and below are mounted-and-silent
	 * until they scroll in. */
	let eager = { lo: 0, hi: 0 };
	/** The ask's band, over the flow's own children — two binary searches
	 * (`band_range`), so a frame costs O(log cells) box reads however long the
	 * list is. The leading spacer (a window that does not start at the first
	 * row) is a child but not a cell, so the indices shift by it. */
	function move_eager() {
		if (tree || !cells_el || !scroller) return;
		const band = eager_band(scroller.scrollTop, scroller.clientHeight, scroller.scrollHeight);
		const base = scroller.getBoundingClientRect().top - scroller.scrollTop;
		const [lo, hi] = band_range(cells_el.children, band, base);
		const lead = start > 0 ? 1 : 0;
		const next = { lo: Math.max(0, lo - lead), hi: Math.max(0, hi - lead) };
		if (next.lo === eager.lo && next.hi === eager.hi) return;
		eager = next;
	}
	// One reader for the scene's own events: a scroll frame, a re-slice, a
	// resize — each lands here after the DOM is the one that moved, so the band
	// is laid once per frame and never twice for the same positions.
	afterUpdate(move_eager);
	onMount(() => {
		scroller = scroll_parent(field_el);
		const read = () => {
			top = scroller.scrollTop;
			vh = scroller.clientHeight;
			measured = true;
		};
		read();
		ro = new ResizeObserver(read);
		ro.observe(scroller);
		scroller.addEventListener("scroll", read, { passive: true });
		return () => {
			scroller.removeEventListener("scroll", read);
			ro?.disconnect();
		};
	});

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
	$: cap_of = (fact) =>
		fmt_when(clock_ts(fact, clock, tree_of(snap)), clock === "taken" ? fact.taken : null);
	const open_fact = (fact) => on_open?.(fact.id);

	const title_of = (fact) => fact_title(fact, bytes_to_pretty);

	// ── the thumbnails: real pixels, honestly asked for ─────────────────
	// A cell whose picture is its own poster—the four kinds on the counter,
	// and a **recording** whatever its arrival (`lens.js`'s `poster_cell`: an
	// ingested sound has no attic thumb, and the policy pre-warms its
	// waveform-or-cover for every audio row anyway)—rides the Media
	// component (waveforms and first pages included), and the key
	// is the *box's*: `utils/media.js`'s `poster_q_box` scales the rung to
	// the cell's own size the way `Thumb` scales the thumb door's
	// (`poster_rung`, the poster path's mirror of `attic.js`'s `thumb_max`)
	// — at these 34–46px cells that is the policy's bottom rung, `125_2`,
	// where a tile used to ask the gallery's `500_2`: 30–50× the pixels its
	// box can paint, and the flat field holds 400 of them decoded. A
	// recording keeps `500_2`, its only policy rung (a waveform is a
	// whole-track decode; a second small rung is a second one). An attic
	// image/video asks the machines' thumb door by content hash
	// through `Thumb`, which measures the cell's own box the same way
	// (`THUMB_SMALL` — `attic.test.js` pins it); every other kind wears its
	// glyph and asks for nothing.
	const MEDIA_KINDS = ["image", "video", "audio", "document"];
	const ATTIC_THUMBS = ["image", "video"];
	// The door is a *grid's* own (`Wait::Cell`): a cold look queues
	// (`202 + Retry-After`), and a bare `<img>` can only answer that with
	// the browser's torn-image glyph — the "X" over a cell whose picture is
	// simply not built yet. So no element here is ever pointed at the door:
	// `Thumb` probes it, honours its `Retry-After`, and only a `200` becomes
	// an `<img>` of its own (`alt=""`, an object URL). The cell's glyph is
	// the placeholder while the probe waits, a real `204`/`404` resolves to
	// that same still glyph, and a settled answer is the page session's
	// (`Thumb`'s own module map) — the field keeps no set of its own, asks
	// nothing twice, and buys no node or word for any state.

	// The settling note, in the rail's own rule (`rail.js`'s `settling_note`):
	// the dimensions while they wait, the box's sentence when one can't be
	// answered at all.
	$: settling_note_r = settling_note(settling, why);

	const show_more = () => (limit = Math.min(total, limit * 2));
</script>

<div class="field" bind:clientWidth={gw} bind:this={field_el}>
	<!-- one slim head: the quiet notes on the left. Fixed height — a note
	     appearing may not shove the grid. No layout toggle: the shape is
	     the question's, and it is picked in the rail (docs/room.md §1).
	     The band this line sits in is the shell's parked gear's, so the
	     whole head clears the corner as one `.notch-clear` block — the
	     same discipline Room's own head lines wear (docs/ui/chrome.md),
	     and the class is the no-op it is on a door with no machine. -->
	<div class="head notch-clear">
		{#if settling_note_r}
			<span class="note" title="Nothing is excluded meanwhile."
				>{settling_note_r}</span
			>
		{/if}
		{#if treeless}
			<span class="note">{treeless_note}</span>
		{/if}
		{#if layout_note}
			<span class="note">{layout_note}</span>
		{/if}
	</div>

	{#if snap}
		{#if !all_cells.length && !tree?.boxes.length}
			<div class="more">
				Nothing matches — loosen a strip, or
				<button class="quiet" on:click={() => on_clear?.()}>clear</button>
			</div>
		{:else}
			<div class="cells" bind:this={cells_el} style="--cols:{cols}; --row:{row_px}px">
				{#if tree}
					{#each tree.boxes as box (box.key)}
						<TreeBox node={box} paint={tree_paint} on_open={on_open ? open_fact : undefined} />
					{/each}
				{:else if start > 0}
					<!-- the rows above the window, as tracks: the grid keeps its
					     height and its scroll position, and the cells below land on
					     the rows they would have had unwindowed -->
					<div class="gap" style="grid-row: span {win.first}" aria-hidden="true" />
				{/if}
				{#each cells as fact, i (fact.id)}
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
							     late wears `Media`'s own wait over it — silent at the
							     field's 34–46px density (`Media`'s `.field` rule; the
							     state is said in the head line, FEEL-2) — and a cell
							     whose picture is not asked for yet (not near the
							     viewport, `Near`) is simply itself. An attic cell's
							     picture is `Thumb`'s: the door's queued `202` is a
							     wait the glyph already covers, and nothing paints on it. -->
							{#if fact.kind !== "other"}
								<span class="glyph" aria-hidden="true">
									{KIND_GLYPH[fact.kind] ?? KIND_GLYPH.other}
								</span>
							{:else if ext_word(fact.name)}
								<!-- `other` never wears the `❔`: the extension when the
								     name has one, the kind's quiet hue when it doesn't -->
								<span class="ext" aria-hidden="true">{ext_word(fact.name)}</span>
							{/if}
							{#if poster_cell(fact) && MEDIA_KINDS.includes(fact.kind)}
								<Near eager={i >= eager.lo && i < eager.hi}>
									<!-- The counted tile's ask is its own box's rung
									     (`poster_q_box`: `cell_px` wide, the measured
									     `row_px` track tall), with the same `sizes`
									     the browser lays it out by — so the srcset
									     climbs from the ask, not from the gallery's. -->
									<Media
										media={media_of(fact)}
										query={poster_q_box(media_of(fact), cell_px, row_px)}
										sizes="{cell_px}px"
										grid
									/>
								</Near>
							{:else if !poster_cell(fact) && ATTIC_THUMBS.includes(fact.kind) && fact.b3}
								<!-- The attic wing: the machines' thumb door by content
								     hash, asked *by `Thumb`* from the cell's own box — a
								     cold look queues (`202`) and the cell keeps its
								     glyph, never the browser's torn-image mark. A real
								     `204` is the glyph still; so is a `404`. -->
								<Near eager={i >= eager.lo && i < eager.hi} let:box>
									<Thumb {box} b3={fact.b3} />
								</Near>
							{/if}
						</div>
						{#if lens || paint}<i class="wash" />{/if}
						{#if lens?.type === "person"}<i class="dot" />{/if}
						{#if lens?.type === "date"}<span class="when">{cap_of(fact)}</span>{/if}
					</div>
				{/each}
				{#if !tree && end < all_cells.length}
					<!-- the rows below the window, as tracks: everything reachable by
					     scrolling is really there, so the flat field no longer needs
					     `show more` — the window is the whole list, seen a screen at
					     a time -->
					<div class="gap" style="grid-row: span {win.rows - win.last}" aria-hidden="true" />
				{/if}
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
	/* A windowed field's spacers: the rows above and below the screen,
	   carried as tracks so the grid's height, its scroll position and the
	   rows the visible cells land on are exactly an unwindowed field's.
	   They hold no pixels of their own. */
	.gap {
		grid-column: 1 / -1;
		pointer-events: none;
	}
	.cell {
		position: relative;
		border-radius: 3px;
		overflow: hidden;
		/* a cell with no picture wears its kind's hue, faintly — a fact
		   the row carries, and enough surface for the wash to read on */
		background: hsl(var(--kh, 220) 30% 45% / 0.25);
		/* the cell is the box a tile's own chrome is measured against
		   (`Media.svelte`'s `@container`: at 34–46px the duration, pages
		   and filename have no room, so they are dropped, not clipped) */
		container-type: inline-size;
		box-shadow: 0 0 0 2px var(--ring, transparent);
		opacity: calc(1 - var(--dim, 0) * 0.7);
		transition:
			opacity 200ms ease,
			box-shadow 120ms ease;
	}
	/* **A picture that landed is the cell** — the kind's plate and glyph are
	   the placeholder, not a frame. A transparent drawing (a logo, a chart, a
	   phone mock) would otherwise sit on its kind's hue and read as a grey box
	   with art floating on it. The browse flow fixed exactly this
	   (`Room.svelte`'s `.element:has(img.shown) .own`); `img.shown` is the
	   latch both roads keep (`Media`'s grid `<img>` and `Thumb`'s `.look`), so
	   nothing new has to be told to the cell. `:global` has to reach through,
	   or Svelte's hash would never match their element. */
	:global(.field .cell:has(img.shown)) {
		background: transparent;
	}
	:global(.field .cell:has(img.shown)) .glyph,
	:global(.field .cell:has(img.shown)) .ext {
		visibility: hidden;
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
	/* The lens's marks — the wash, the person dot, the date caption — ride
	   **over** the picture, never under it: a photo you can't see is not a
	   lens, it's a swatch, and a mark you can't see says even less. The
	   picture arrives inside `Near`'s wrapper, which is a positioned layer
	   of its own (`z-index: 1` — the member's own tile is the ground the
	   picture lands on); a mark left at `z-index: auto` paints *under* that
	   layer. That is how a cell whose picture had landed wore the photo
	   bare — the tree's loose rows, beside the boxes' wrapper-less minis,
	   which lit. The wrapper's number is `Near.svelte`'s and these are
	   `Field.svelte`'s, so `lens.test.js` reads both files back and fails
	   if the two drift. */
	.wash {
		position: absolute;
		inset: 0;
		z-index: 2;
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
		z-index: 2;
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
		z-index: 2;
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
</style>
