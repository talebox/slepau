<script>
	/**
	 * The Words strip's row (`docs/room.md` §4): **`words` | bar** — the
	 * two filters one word can be — and the bar of bucketed density with
	 * the draggable cut.
	 *
	 * - **`words` is the librarian's own words, not an exact match.** A
	 *   `text` filter is lanli's search: a case-insensitive token match
	 *   over everything the box knows in words — the name, the look's
	 *   caption, tags and readable text, what people told it, and the
	 *   labels (`slepau/lanli/src/search.rs:1`), weighted so a told word
	 *   or a caption outranks the file name. Some of those words are the
	 *   librarian's own prose, so the button says `words`, never `exact`.
	 * - **`bar` is the correlation** — a `near` word clause, whose scores
	 *   are the model's own cosines (`near.rs`'s `near_scored`). Its cut
	 *   is a cosine, not a confidence, and it rides `threshold`, the
	 *   float the view wire already carries; dragging it asks the door
	 *   nothing (`snapshot.js`'s `lanli_clause` asked at the widest cut).
	 * - **The two buttons are peers; only the bar is ever inert.** `words`
	 *   and `bar` are both a live choice wherever a word is in hand: the
	 *   selected one is *marked* — the strip's hue on its edge and its
	 *   ground, bright text — and the unselected one keeps the row's live
	 *   grammar (a `--border` edge, the row's own colour, a pointer), so
	 *   the pair reads *selected / not selected*, never *on / broken*
	 *   (`docs/room.md` §4). A button is dimmed only when there is no word
	 *   to choose a mode for.
	 * - **Greyed means inert, not hidden.** Under `words` the bar keeps
	 *   its slot (`docs/room.md` §4, stillness), keeps whatever picture
	 *   the word's near set already landed, and does not move under a
	 *   finger: `pointer-events: none`, one flat colour. The correlation
	 *   means nothing for a literal word search, so this — not a mode —
	 *   is the row's one untouched control.
	 * - **The shape is the word's own; the rest of the question folds over
	 *   it.** A word's scores were asked per filter, independent of every
	 *   other chip (`snapshot.js`), so the bar draws the word's membership
	 *   over the whole box — and the question's own field (`rail.js`'s
	 *   `field_of`/`wordless`, off the question's *wordless* sweep) quiets
	 *   what it does not keep — a mark's dimness is a function of the other
	 *   chips alone, never of the cut, so a drag lights nothing up and puts
	 *   nothing out — the kept side is the cut's own rule and the count
	 *   line, nothing else. The line says both populations
	 *   (`correlation.js`'s fold, option (b)).
	 * - **The number behind the bar is allowed on screen *while a person
	 *   is dragging it*.** A cut with no readout is a guess on an axis
	 *   whose numbers are the whole point; at rest the count is the only
	 *   number, the room's rule (`views.js`'s detent doctrine).
	 * - **The axis keeps a floor, and every count says what it counts.**
	 *   Idle, the correlation has nothing to draw and used to be a 2 px
	 *   sliver (`flex: 1 1 auto` under a `nowrap` line); it holds `3em`
	 *   (`min-width`), so the eye finds the same slot whether a word is in
	 *   hand or not (FEEL-7). And the two modes' numbers are different
	 *   populations — the bar's `kept` of the word's landed near set, the
	 *   librarian's own words of the box — so the line says which
	 *   (`correlation.js`'s `line_of`), and the row's height never moves.
	 * - **A wait is said, never just shown.** While the box is answering
	 *   (`row.settling`) the line reads `… asking` — the `…` stays, and the
	 *   word beside it is what the wait is (FEEL-4). Where the sweep carries
	 *   the box's own sentence (`row.why` — a refused set, an unreadable
	 *   clause) the line says that instead: a failure must not read as a
	 *   wait (`docs/room.md` §6).
	 * - **A sparse bucket shows its hits one by one; a dense one is its
	 *   colour.** `correlation.js`'s `TICK_MAX` decides — past eight hits
	 *   in a bucket, dashes would smear into a texture that lies about
	 *   being individual hits.
	 *
	 * It owns no state but the drag: the question is the truth, and every
	 * move is one `on_cut` (`docs/room.md` §1 — no round trip inside the
	 * feel loop).
	 */
	import { onDestroy } from "svelte";
	import { count_word } from "./views";
	import { line_of } from "./correlation";

	/** `rail.js`'s `correlation_of`: `{key, word, mode, cut, settling,
	 * bar: {cells, hits, kept, max}, line: {n, of}}`, or `undefined` when
	 * no word is in hand. */
	export let row = undefined;
	/** The line to hold when no word is in hand — a fixed height, so the
	 * row neither appears nor grows under a finger. */
	export let idle = "";
	/** A mode tap: `(word, "words" | "bar")`. */
	export let on_mode = () => {};
	/** A dragged cut, in cosines: `(word, number)`. */
	export let on_cut = () => {};

	let axis;
	let dragging = false;
	let raf = 0;

	$: mode = row?.mode ?? "words";
	$: off = mode !== "bar";
	$: cut = row?.cut ?? 0;
	$: bar = row?.bar ?? { cells: [], hits: 0, kept: 0, max: 0, cut: 0 };

	/** Where a pointer sits on the axis, 0…1. */
	const frac_of = (e) => {
		const r = axis.getBoundingClientRect();
		return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
	};
	function down(e) {
		if (off || !row?.word) return;
		dragging = true;
		axis.setPointerCapture(e.pointerId);
		on_cut(row.word, frac_of(e));
	}
	function move(e) {
		if (!dragging) return;
		const f = frac_of(e);
		if (raf) return;
		// One cut per frame is plenty; local sweeps are free, but the
		// question is a new object each time it moves.
		raf = requestAnimationFrame(() => {
			raf = 0;
			if (dragging) on_cut(row.word, f);
		});
	}
	function up() {
		dragging = false;
		if (raf) cancelAnimationFrame(raf);
		raf = 0;
	}
	// **A drag's coalesced frame dies with the panel** (`:111`): the frame answers a
	// pointer that is no longer moving, and `on_cut` is the room's own write — it
	// must not land after the row that asked for it is gone.
	onDestroy(up);

	// What the line says — `correlation.js`'s `line_of`, so the mode's own
	// count, the words that say what it counts, and the wait's own words
	// are a rule with a test rather than a template in a component.
	$: line = line_of(row, { idle, drag: dragging ? cut : null });

	$: cut_title = `the cut: ${cut.toFixed(2)} · ${count_word(bar.kept)} of ${count_word(bar.hits)} kept`;
</script>

<div class="corr" class:idle={!row}>
	<span class="modes">
		<button
			class="m"
			class:on={mode === "words"}
			disabled={!row}
			title="the librarian's own words: a token match over the name, the caption, tags, readable text, what people told it, and the labels — some of those words are the librarian's"
			on:click={() => row && on_mode(row.word, "words")}>words</button
		>
		<button
			class="m"
			class:on={mode === "bar"}
			disabled={!row}
			title="how close — the model's own cosine for this word; drag the cut to decide"
			on:click={() => row && on_mode(row.word, "bar")}>bar</button
		>
	</span>
	<div
		class="axis"
		class:off
		bind:this={axis}
		title={row?.word ? `${row.word} — ${cut_title}` : idle}
		on:pointerdown={down}
		on:pointermove={move}
		on:pointerup={up}
		on:pointercancel={up}
	>
		<span class="cells">
			{#each bar.cells as c (c.i)}
				<i
					class="cell"
					class:out={bar.fielded && c.n > 0 && c.inn === 0}
					style={`--d:${bar.max ? c.n / bar.max : 0}`}
				/>
			{/each}
		</span>
		<span class="ticks">
			{#each bar.cells as c (c.i)}
				{#each c.ticks ?? [] as h (h.id)}
					<i
						class="tick"
						class:lifted={h.lifted}
						class:out={h.in === false}
						style={`left:${h.score * 100}%`}
						title={h.lifted ? `${h.id} — the name carries the word (${h.score.toFixed(2)})` : `${h.id} — ${h.score.toFixed(2)}`}
					/>
				{/each}
			{/each}
		</span>
		{#if mode === "bar" && row?.word}
			<i class="cut" style={`left:${cut * 100}%`} />
		{/if}
	</div>
	<em class="line">{line}</em>
</div>

<style>
	/* Three rows, one height, always — idle or live (`docs/room.md` §4):
	   the words/bar pair as two full-width halves, the axis across the whole
	   section below them, and the count under the axis it counts. The bar
	   *is* the strip; sharing their row left it a 2 px sliver between the
	   mode pair and the prose. */
	.corr {
		display: grid;
		grid-template-columns: 1fr 1fr;
		grid-template-areas:
			"modes modes"
			"axis axis"
			"line line";
		align-items: center;
		gap: 0.35em;
		margin-top: 0.4em;
		font-size: 0.72em;
	}
	.modes {
		grid-area: modes;
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0;
	}
	.m {
		height: 2.2em;
		margin: 0;
		padding: 0 0.45em;
		border: 0;
		border-radius: 3px;
		background: transparent;
		color: var(--text-muted);
		font: inherit;
		font-size: 1em;
		cursor: pointer;
	}
	.m:not(:disabled):hover {
		color: var(--text-bright);
	}
	/* no word yet: there is no mode to choose, and the pair says so */
	.m:disabled {
		cursor: default;
		opacity: 0.5;
	}
	/* selected: brighter, and nothing else — no outline, no ground */
	.m.on {
		background: transparent;
		color: var(--text-bright);
	}
	.axis {
		grid-area: axis;
		position: relative;
		/* its own row, so nothing competes for the width: the whole rail
		   column is the bar's (`docs/ui/plan.md` §Owed, FEEL-7 — whose
		   3em floor this supersedes) */
		height: 2.6em;
		border: 1px solid var(--border);
		border-radius: 3px;
		background: var(--background);
		cursor: ew-resize;
		touch-action: none;
		overflow: hidden;
	}
	/* the greyed state: the slot stays, the picture stays, the hand does
	   not — nothing here is a lie, it is simply not what the word is */
	.axis.off {
		cursor: default;
		filter: grayscale(1);
		opacity: 0.42;
		pointer-events: none;
	}
	.cells {
		position: absolute;
		inset: 0;
		display: flex;
	}
	/* density as colour: an empty cell is the axis' own faint tint, a full
	   one (the busiest bucket) is the strip's hue at full strength */
	.cell {
		flex: 1 1 0;
		background: color-mix(in srgb, var(--sc, var(--links)) calc(7% + var(--d) * 78%), transparent);
	}
	/* a bucket the question's other dimensions drop entirely: the shape
	   stays the word's (option (b)), so the cell fades rather than empties
	   — and never as a function of the cut */
	.cell.out {
		opacity: 0.3;
	}
	.ticks {
		position: absolute;
		inset: 0;
	}
	/* per-hit dashes, only while a bucket is sparse enough to read
	   (`correlation.js`'s TICK_MAX). A cosine tick is a muted dash; a
	   name-literal lift is the colour table's gold (room.md §4), taller,
	   because it is a different kind of claim. **One brightness always**:
	   the cut is shown by the tint and the cut's own rule, never by
	   re-lighting the dashes as it passes over them — a drag must not
	   change a single mark it sweeps. */
	.tick {
		position: absolute;
		bottom: 0;
		width: 1px;
		height: 45%;
		background: hsl(50 40% 62%);
		opacity: 0.45;
	}
	.tick.lifted {
		width: 2px;
		height: 80%;
		background: hsl(50 90% 60%);
	}
	/* a hit the question's *other* dimensions drop: dimmed, never gone — and
	   the word's own cut is not one of those dimensions (`rail.js`'s
	   `wordless`), so this is the same picture before and after a drag */
	.tick.out {
		opacity: 0.15;
	}
	/* the cut: the one bright vertical rule, dragging across the axis */
	.cut {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 2px;
		margin-left: -1px;
		background: var(--text-bright);
		box-shadow: 0 0 0 1px color-mix(in srgb, var(--background) 70%, transparent);
	}
	/* The strip's one text slot, at the modes' row end: the mode's count at
	   rest, the hint that there is nothing to count yet when no word is in
	   hand. The ellipsis is the guard at the rail's floor, never a spill
	   past the strip. */
	.line {
		grid-area: line;
		min-width: 0;
		text-align: center;
		font-style: normal;
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.corr.idle .line {
		opacity: 0.7;
	}
</style>
