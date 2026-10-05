<script>
	/**
	 * Type — the bench where talebox's root font size is settled by eye, on
	 * the phone it reads wrong on.
	 *
	 * **One line governs the whole tree** — `web/common/optics/styles/index.css`:
	 * `html { font-size: min(15px + 0.25vw, 19px) }`. It resolves to ≈16px at
	 * a phone's 390 CSS px and 19px on a desk, and ~234 `em`/`rem` font-size
	 * declarations hang off it — the ones that matter being small fractions of
	 * it (`0.85em` ×80, `0.9em` ×39, `0.8em` ×37, `0.85rem` ×22). So tavla's
	 * drawer row (`index.scss`, `.conv-item { font-size: 0.85rem }`) reads
	 * `0.85 × 16 ≈ 13.6px` on the phone against `0.85 × 19 ≈ 16.2px` on the
	 * desk: **the phone inherits a desk ramp and gets the smaller end of it.**
	 * That is the tiny feeling, and it is a rule, not a mystery.
	 *
	 * **A second ramp already drifts**: `web/common/optics/styles/home.scss`
	 * is `html { font-size: min(calc(15px + 0.4vw), 24px) }` for the guest and
	 * home doors — steeper, higher ceiling, two ideas of one thing. Whatever
	 * wins here has to be able to govern both.
	 *
	 * **What the browser will and will not tell you.** It gives the viewport in
	 * CSS px, `devicePixelRatio` (dppx, and `@media (min-resolution: …dppx)`),
	 * and `(pointer: coarse)` / `(hover: none)` — and **no ppi, no physical
	 * size, no viewing distance**. Every "physical" scaling is therefore a
	 * heuristic over a proxy: the owner's "feels flaky" is a correct instinct,
	 * and the honest end of this bench is the eye. The proxies are not even
	 * equal — a retina desk reports dpr 2, a phone dpr 3, and the desk is the
	 * further one — which is what the winning candidate's pointer gate is
	 * about.
	 *
	 * **The px tokens do not ride the root.** `--button-icon-size: 64px`
	 * (`index.css`), the machine's `--serration-h` / `--gear-notch-w|h`
	 * (`@utils/chrome`'s KNOBS, in px, composed by `Machine.svelte`), and a
	 * handful of one-off px font sizes (`kurji/Bar.svelte`, `kurji/Field.svelte`).
	 * Whatever wins must reach those too, or the words grow into the gear —
	 * which is why the machine stands beside the type below, at its own scale.
	 *
	 * `type.js` holds the candidates (pure, `type.test.js` a cell per
	 * candidate) and the CSS they would paste; this file is the bench, and
	 * applies the chosen one to the live root so the *real* components resize
	 * as a slider moves. Same two rules as every room (`Pieces.svelte`'s
	 * header): the real component over the real seam, never a copy of either.
	 */
	import { onDestroy, onMount } from "svelte";
	import Gears from "@comps/Gears.svelte";
	import ConvRow from "../tavla/ConvRow.svelte";
	import { CANDIDATES, CANDIDATE, KNOBS, export_css, size } from "./type.js";

	// **The drawer row's own sheet is the seam it is styled by**: `.conv-item`'s
	// 0.85rem lives in `apps/tavla/index.scss` under `main.tavla .sidebar`, so a
	// row drawn without it would be a row at the wrong size — this room's one
	// subject. Mounting the island's sheet is what the island seam does
	// (`apps/tavla/island.js`), and it is *document-wide* while this page lives:
	// `:root`'s `--hue-offset: 45` (the playground takes tavla's tilt — the
	// sheet's own leak, not this room's reading of it), `time`'s and the fields'
	// focus rules. So the room puts its own ring back below: these controls
	// still want one.
	import "../tavla/index.scss";

	// ── the knobs, remembered like every room's ──────────────────────────
	const KEY = "type-playground";
	const saved = (() => {
		try {
			return JSON.parse(localStorage.getItem(KEY)) ?? {};
		} catch {
			return {};
		}
	})();
	/** The candidate I expect to win — and the one the report's numbers are
	 *  for. `saved.cand` only stands where `type.js` still knows it. */
	let cand = CANDIDATE[saved.cand] ? saved.cand : "both";
	let k = { ...KNOBS, ...(saved.k ?? {}) };
	let live = saved.live ?? true;
	$: localStorage.setItem(KEY, JSON.stringify({ cand, k, live }));
	$: room_knobs = CANDIDATE[cand].knobs;
	const reset = () => {
		localStorage.removeItem(KEY);
		cand = "both";
		k = { ...KNOBS };
		live = true;
	};

	// ── the facts, as the browser hands them over ────────────────────────
	const QUERIES = ["(pointer: coarse)", "(hover: hover)"];
	/** The four facts the candidates read (`type.js`'s header says what is
	 *  missing from the list: ppi, physical size, viewing distance). */
	const read = () => ({
		vw: window.innerWidth,
		vh: window.innerHeight,
		dpr: window.devicePixelRatio || 1,
		coarse: window.matchMedia(QUERIES[0]).matches,
		hover: window.matchMedia(QUERIES[1]).matches,
	});
	let facts =
		typeof window === "undefined"
			? { vw: 390, vh: 780, dpr: 1, coarse: false, hover: false }
			: read();
	const re = () => (facts = read());
	// A hybrid can change its pointer mid-session (a tablet's mouse), so the
	// media queries are listened to and not read once.
	const watched =
		typeof window === "undefined" ? [] : QUERIES.map((q) => matchMedia(q));

	onMount(() => {
		re();
		addEventListener("resize", re);
		for (const m of watched) m.addEventListener("change", re);
	});
	onDestroy(() => {
		removeEventListener("resize", re);
		for (const m of watched) m.removeEventListener("change", re);
		// The sheet's rule is the sheet's: this room borrowed the root and puts
		// it back — a page that kept a stray 24px would have a playground's
		// type (docs/ui/plan.md: the room is a gate, not a destination).
		document.documentElement.style.fontSize = "";
	});

	// ── the live root ───────────────────────────────────────────────────
	/** The chosen candidate's answer for *this* device, in px. */
	$: root = size(cand, facts, k);
	/** …and what the sheet says today, for the comparison the room exists for. */
	$: as_is = size("today", facts, k);
	// The one side effect this room has, and the whole point of it.
	$: {
		const px = live ? `${root}px` : "";
		if (typeof document !== "undefined") document.documentElement.style.fontSize = px;
	}
	$: css = export_css(cand, k);

	let copied = "";
	const copy = () => {
		if (!navigator.clipboard) return (copied = "select it by hand");
		navigator.clipboard.writeText(css).then(
			() => {
				copied = "copied";
				setTimeout(() => (copied = ""), 1500);
			},
			() => (copied = "select it by hand"),
		);
	};

	// ── the slices ──────────────────────────────────────────────────────
	/** The drawer's rows, as the drawer draws them: `ConvRow.svelte` with the
	 *  plain view it reads (`row`, `conv`) — `at` is Unix seconds
	 *  (`lib/time.js::when`). No faces: a face is auth's, and this bench is
	 *  about words. The sheet's own phone pose (`.sidebar`, `(pointer:
	 *  coarse)`) takes the whole box, so this reads as the phone's drawer on a
	 *  phone and as the desk's column on a desk. */
	const HOUR = 3600;
	const NOW = Math.floor(Date.now() / 1000);
	const ROWS = [
		{
			conv: {},
			active: true,
			row: {
				title: "🍜 dinner plans",
				preview: "see you at eight, bring the wine",
				at: NOW - 2 * HOUR,
				dot: true,
				box: true,
			},
		},
		{
			conv: {},
			active: false,
			row: {
				title: "Weekly sync",
				preview: "the notes are under the pot",
				at: NOW - 26 * HOUR,
				dot: false,
				box: true,
			},
		},
	];

	/** The small fractions that actually ship, each at its real one — drawn at
	 *  the live root, so the chain *is* the reading, not a table about it. */
	const CHAIN = [
		["0.9em", 0.9, "Pieces.svelte's .what", "a room's own note"],
		["0.85em", 0.85, "Pieces.svelte's .faces button", "80 of them in the tree"],
		["0.8em", 0.8, "auth/Knob.svelte's .outcome", "a guest door — the other ramp"],
		["0.85rem", 0.85, "tavla's .conv-item", "the drawer's row"],
		["0.75rem", 0.75, "ConvRow.svelte's .conv-preview", "what was last said"],
		["0.7rem", 0.7, "tavla's .conv-at", "the row's clock"],
	];

	/** The px tokens the root never reaches — the list the winner must take
	 *  with it, and the reason the machine stands beside the type. */
	const TOKENS = [
		["--button-icon-size", "64px", "index.css"],
		["--serration-h", "the machine's band", "Machine.svelte"],
		["--gear-notch-w|h", "the corner it owns", "Machine.svelte"],
		["KNOBS.pitch", "15px", "@utils/chrome"],
		["KNOBS.sliver", "40px", "@utils/chrome"],
		["KNOBS.depth", "30px", "@utils/chrome"],
	];
</script>

<div class="play-room">
	<header>
		<h1>Type</h1>
		<p>
			One line governs the whole tree:
			<code>html &#123; font-size: min(15px + 0.25vw, 19px) &#125;</code>. It reads
			<b>{as_is.toFixed(2)}px</b> on this device, and
			~234 font sizes hang off it as small fractions — so the drawer's row
			(<code>0.85rem</code>) reads <b>{(as_is * 0.85).toFixed(1)}px</b> here and
			<b>16.2px</b> where the root caps at 19. The phone inherits the desk's ramp
			and gets the smaller end of it.
		</p>
		<p class="note">
			A second ramp drifts at the guest doors: <code>home.scss</code> is
			<code>min(calc(15px + 0.4vw), 24px)</code> — steeper, higher ceiling,
			two ideas of one thing. And a browser has <i>no</i> ppi, no physical
			size and no viewing distance to offer: dpr and the pointer are proxies,
			so the eye is the judge here and the numbers below only record it.
		</p>
	</header>

	<!-- ── what the device says, and what each rule makes of it ────────── -->
	<div class="facts">
		<span>viewport <b>{facts.vw}×{facts.vh}</b> css px</span>
		<span>dpr <b>{facts.dpr}</b></span>
		<span>pointer <b>{facts.coarse ? "coarse" : "fine"}</b></span>
		<span>hover <b>{facts.hover ? "yes" : "none"}</b></span>
		<span>today <b>{as_is.toFixed(2)}px</b></span>
		<span class="now">root <b>{root.toFixed(2)}px</b></span>
		<span class="now">drawer row <b>{(root * 0.85).toFixed(1)}px</b></span>
	</div>

	<!-- ── the candidates ─────────────────────────────────────────────── -->
	<nav class="cands">
		{#each CANDIDATES as c}
			<button class:on={c.key === cand} on:click={() => (cand = c.key)}>
				{c.label}
			</button>
		{/each}
	</nav>
	<p class="what">{CANDIDATE[cand].what}</p>

	<!-- ── the knobs, and only the ones this candidate reads ──────────── -->
	<div class="knobs">
		{#if room_knobs.includes("floor")}
			<label>
				<span>touch floor <b>{k.floor.toFixed(2)}px</b></span>
				<input type="range" min="15" max="22" step="0.5" bind:value={k.floor} />
			</label>
		{/if}
		{#if room_knobs.includes("f")}
			<label>
				<span>density share f <b>{k.f.toFixed(2)}</b></span>
				<input type="range" min="0" max="1" step="0.05" bind:value={k.f} />
			</label>
			<label>
				<span>share ceiling <b>{k.ceil.toFixed(2)}×</b></span>
				<input type="range" min="1" max="2" step="0.05" bind:value={k.ceil} />
			</label>
		{/if}
		{#if !room_knobs.length}
			<p class="note">No knobs: this is the sheet's own rule, the control.</p>
		{/if}
		<label class="flat">
			<input type="checkbox" bind:checked={live} />
			<span>apply to the page</span>
		</label>
		<button class="reset" on:click={reset}>reset</button>
	</div>
	{#if room_knobs.includes("f")}
		<p class="note">
			On a dpr-3 phone <code>f</code> only bites below
			<code>(ceil − 1) / 2 = {((k.ceil - 1) / 2).toFixed(2)}</code>: above that the
			share clamps and <b>the ceiling is the dial</b>. <code>f</code> is what a
			dpr-1 or dpr-2 device reads.
		</p>
	{/if}

	<!-- ── the artifact ───────────────────────────────────────────────── -->
	<div class="paste">
		<div class="head">
			<span>the sheet, at these slider positions</span>
			<button on:click={copy}>{copied || "copy"}</button>
		</div>
		<pre>{css}</pre>
		<p class="note">
			The ladder is the price of dpr living in JS: CSS has no <code>dpr</code>
			unit, only <code>(min-resolution: …dppx)</code>, so one multiplication
			here is four rungs there. The guest door's <code>home.scss</code> is the
			second ramp to fold in when one of these wins.
		</p>
	</div>

	<!-- ── the slices: the real row, at the size being judged ─────────── -->
	<h2>the drawer, at this size</h2>
	<p class="note">
		tavla's real <code>ConvRow.svelte</code> inside its own sheet, so the eye
		reads <i>the rows in the drawer</i>, not a specimen. Every word in it rides
		the root; its mark is a 22px mark and does not — R8's finding, out here where
		it can be seen. That sheet is the island's whole one, so the playground
		takes tavla's own tint while this room stands: mounting the island in the
		shell costs the same.
	</p>
	<div class="screen">
		<main class="tavla">
			<aside class="sidebar">
				<div class="conv-list">
					{#each ROWS as r}
						<ConvRow conv={r.conv} row={r.row} active={r.active} assistant="Lyra" />
					{/each}
				</div>
			</aside>
		</main>
	</div>

	<h2>the fractions that ship</h2>
	<ul class="chain">
		{#each CHAIN as [decl, f, where, sample]}
			<li>
				<code>{decl}</code>
				<span class="where">{where}</span>
				<span class="px">{(root * f).toFixed(1)}px</span>
				<span class="sample" style="font-size:{f}em">{sample}</span>
			</li>
		{/each}
	</ul>

	<h2>the machine, beside it</h2>
	<p class="note">
		The real <code>@comps/Gears.svelte</code>, drawn on <b>px</b> — its pitch
		and sliver are <code>@utils/chrome</code>'s KNOBS, and the shell's own
		<code>--button-icon-size</code> is 64px. Turn the root up and the words
		grow into it: that is what the winner has to reach.
	</p>
	<div class="machine">
		<Gears variant="mark" stop={true} />
	</div>
	<ul class="tokens">
		{#each TOKENS as [name, val, where]}
			<li><code>{name}</code> <b>{val}</b> <span>{where}</span></li>
		{/each}
	</ul>
</div>

<style>
	/* **The bench's own chrome is fixed px, and that is deliberate**: a knob
	   that shrinks with the root until a thumb cannot find it is not a knob,
	   and the panel must not measure itself with the ruler it is judging. The
	   slices above and below carry the root; this block carries the hand. */
	.play-room {
		font-size: 15px;
		line-height: 1.45;
	}
	/* The room's own ring, put back: tavla's sheet takes the page's away. */
	.play-room :focus-visible {
		outline: 2px solid var(--focus, #d0a34c);
		outline-offset: 1px;
	}
	header h1 {
		font-size: 1.5em;
		margin: 0 0 0.3em;
	}
	header p {
		margin: 0 0 0.5em;
		max-width: 40em;
	}
	.note {
		opacity: 0.75;
		font-size: 0.85em;
		margin: 0.4em 0;
		max-width: 40em;
	}
	code {
		font-size: 0.95em;
	}
	.facts {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3em 0.9em;
		font-size: 0.85em;
		opacity: 0.85;
		margin: 0.8em 0;
	}
	.facts .now {
		color: var(--links, #888);
	}
	.cands {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4em;
	}
	.cands button {
		font-size: 0.95em;
		padding: 0.5em 0.7em;
	}
	.cands button.on {
		font-weight: bold;
		border-color: var(--links, #888);
	}
	.what {
		font-size: 0.85em;
		opacity: 0.8;
		margin: 0.5em 0 0;
		max-width: 40em;
	}
	.knobs {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		margin: 0.9em 0;
	}
	.knobs label {
		display: flex;
		flex-direction: column;
		gap: 0.1em;
		font-size: 0.9em;
	}
	.knobs label.flat {
		flex-direction: row;
		align-items: center;
		gap: 0.4em;
	}
	.knobs input[type="range"] {
		width: 100%;
		/* a thumb, not a hairline: this is driven on a phone */
		height: 2.2em;
	}
	.knobs .reset {
		align-self: start;
		font-size: 0.9em;
		padding: 0.4em 0.7em;
	}
	.paste {
		margin: 1em 0;
	}
	.paste .head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5em;
		font-size: 0.85em;
		margin-bottom: 0.3em;
	}
	.paste pre {
		margin: 0;
		padding: 0.6em;
		overflow-x: auto;
		border: 1px solid var(--border, #ccc);
		border-radius: 6px;
		font-size: 0.8em;
		line-height: 1.35;
	}
	h2 {
		font-size: 1.05em;
		margin: 1.6em 0 0.3em;
	}
	/* **The drawer's own box**: `15rem`, the width `.sidebar` has on a desk
	   (index.scss), so the column reads at its real width and the phone pose
	   (`(pointer: coarse)`, `inset: 0`) fills it. `isolation` keeps the
	   sheet's `z-index: 100` from painting over the room. */
	.screen {
		position: relative;
		isolation: isolate;
		overflow: hidden;
		width: min(15rem, 100%);
		height: 18rem;
		border: 1px solid var(--border, #ccc);
		border-radius: 8px;
	}
	.chain {
		list-style: none;
		padding: 0;
		margin: 0.5em 0;
		/* **`1rem`, so the chain's `em`s are the root's** — the bench's own
		   chrome is fixed px, and an `em` measured against that would be the one
		   number here that lies about the tree. */
		font-size: 1rem;
	}
	.chain li {
		display: grid;
		grid-template-columns: 5.5em 1fr auto;
		gap: 0.1em 0.6em;
		align-items: baseline;
		padding: 0.25em 0;
		border-bottom: 1px solid var(--border, #ccc);
	}
	.chain .where,
	.chain .px {
		font-size: 0.8em;
		opacity: 0.7;
	}
	.chain .px {
		text-align: right;
	}
	/* the sample rides the fraction, across both columns */
	.chain .sample {
		grid-column: 1 / -1;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	/* px, not em: the machine's scale is its own (KNOBS), and the point of
	   standing it here is that the root does not reach it */
	.machine {
		position: relative;
		height: 230px;
		border: 1px solid var(--border, #ccc);
		border-radius: 8px;
		overflow: hidden;
	}
	.tokens {
		list-style: none;
		padding: 0;
		margin: 0.5em 0;
		font-size: 0.85em;
	}
	.tokens li {
		display: flex;
		gap: 0.5em;
		padding: 0.15em 0;
	}
	.tokens span {
		opacity: 0.7;
	}
</style>
