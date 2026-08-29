<script>
	/**
	 * The one federation picture (docs/ui/federation.md).
	 *
	 * The placement doc is the state and an epoch is a transition, so there is
	 * exactly one visualization — a map of the doc — and every ceremony is that
	 * same map morphing from epoch N to epoch N+1. Not a family of diagrams:
	 * one renderer plus a diff mode.
	 *
	 * Everything it draws comes from `@utils/fed_map`, which is pure geometry
	 * and tested as such. This file decides only what to show:
	 *
	 *   doc    a doc-shaped object — auth's `GET /auth/fed` verbatim, or one
	 *          of `fed_map.js`'s fictional docs wherever teaching happens. The
	 *          teaching picture cannot drift from the truth, because it is the
	 *          truth renderer with made-up input.
	 *   next   the doc after a ceremony. Given one, the map *morphs* into it —
	 *          the same marks moving, never a second picture.
	 *   focus  { nodes, households } — what the answer is about. Everything
	 *          else dims. "Exactly what they need at exactly the right time"
	 *          is subtractive emphasis, not more pictures.
	 *   holds  node → how many copies of the thing under discussion; `0` is
	 *          "should hold one and doesn't", drawn as an empty socket. The
	 *          one input that isn't the doc, because the doc doesn't know
	 *          where bytes landed.
	 *   tone   "ok" | "warn" | "bad" — the tones carry state only, and never
	 *          rotate with a hue.
	 *
	 * The marks: a box is a circle with a window — lit when the box holds the
	 * family key and can read what it keeps (member, root), dark when it
	 * can't (blind). Root's window has the pen nib beside it. Household =
	 * its plot on the street, tinted with the name's own hue (identity,
	 * never state — the same wheel `UserImg` spins). Weight = radius,
	 * dashed = draining, hovering on a tether = mobile, dots low in the box
	 * = copies, a dashed socket = a copy that should be there and isn't.
	 * Anything more is said in a sentence, by the caller.
	 *
	 * **Motion budget.** Nothing loops. Motion happens on a real transition —
	 * `next` arriving, or `showing` flipping — under a second, and it settles.
	 * `prefers-reduced-motion` gets a cross-fade instead of a morph, and every
	 * screen still says the same thing. With no JS at all this is a static
	 * picture of `doc`, which is the whole point of solving the layout server-
	 * of-truth-side rather than settling it in a simulation.
	 */
	import { fade } from "svelte/transition";
	import { solve, union_vb } from "@utils/fed_map";
	import { TEXT_DY } from "@utils/gears";

	export let doc;
	/** The doc after the ceremony. `null` = standing still. */
	export let next = null;
	/** Which of the two is drawn. The caller flips it; the marks move. */
	export let showing = false;
	/** `{ nodes: [], households: [] }`, or null for "nothing dimmed". */
	export let focus = null;
	/** node name → copies held; 0 = missing, drawn as a socket. */
	export let holds = null;
	export let tone = "";
	/**
	 * How wide it is allowed to get. A map is a diagram, not a hero: past a
	 * point more pixels only make the labels smaller relative to the page.
	 */
	export let max = "26rem";
	/** Read out to anyone who can't see it. Always say something. */
	export let title = "The boxes in this family, and the households they sit in.";

	$: now = solve(doc, holds);
	$: after = next ? solve(next, holds) : null;
	$: shown = after && showing ? after : now;
	// One frame for both epochs, so a morph moves the marks and never the
	// frame. A viewBox cannot be transitioned, and a picture that rescales
	// mid-change has reported a change that did not happen.
	$: vb = union_vb(now.vb, after?.vb).join(" ");

	/**
	 * Dimming is a claim about relevance, so an empty focus dims nothing — a
	 * map where everything is dim has answered no question at all.
	 *
	 * A household follows its boxes: naming a node lights the region it sits
	 * in, without the caller having to say so twice. "The box appearing, *and
	 * its household*" is one answer, not two.
	 */
	$: lit_nodes = focus ? new Set(focus.nodes ?? []) : null;
	$: lit_houses =
		focus &&
		new Set([
			...(focus.households ?? []),
			...shown.households
				.filter((h) => h.nodes.some((n) => lit_nodes.has(n)))
				.map((h) => h.name),
		]);
	$: any = focus && (lit_nodes.size || lit_houses.size);
	const dim = (name, lit, any) => !!any && !lit.has(name);

	/** The window: a small pane in the box's upper half, sized to its r. */
	const pane = (r) => ({
		x: -0.3 * r,
		y: -0.64 * r,
		w: 0.6 * r,
		h: 0.56 * r,
		rx: 0.12 * r,
	});
</script>

<figure
	class="fed-map"
	class:tone-ok={tone === "ok"}
	class:tone-warn={tone === "warn"}
	class:tone-bad={tone === "bad"}
	style="max-width:{max}"
>
	<svg viewBox={vb} role="img" aria-label={title}>
		<title>{title}</title>

		<!-- The street: one ground line, before anything stands on it. -->
		{#if shown.ground}
			<line
				class="ground"
				x1={shown.ground[0]}
				y1="0"
				x2={shown.ground[1]}
				y2="0"
			/>
		{/if}

		{#each shown.households as h (h.name)}
			<g
				class="house"
				class:dim={dim(h.name, lit_houses, any)}
				style="--h:{h.hue}"
			>
				<!-- Two fills, one plot: the soft edge is the same rect once
				     more, a little bigger and fainter. -->
				<rect
					class="glow"
					x={h.rect[0] - 1.2}
					y={h.rect[1] - 1.2}
					width={h.rect[2] + 2.4}
					height={h.rect[3] + 2.4}
					rx="4.2"
				/>
				<rect
					class="plot"
					x={h.rect[0]}
					y={h.rect[1]}
					width={h.rect[2]}
					height={h.rect[3]}
					rx="3"
				/>
				<text
					x={h.label_at[0]}
					y={h.label_at[1]}
					font-size={shown.hfont}
					text-anchor="middle"
					dy={TEXT_DY}>{h.name}</text
				>
			</g>
		{/each}

		{#each shown.boxes as b (b.name)}
			{@const w = pane(b.r)}
			<g
				class="box {b.tier}"
				class:dim={dim(b.name, lit_nodes, any)}
				class:me={b.is_me}
			>
				{#if b.tether}
					<line
						class="tether"
						x1={b.tether[0]}
						y1={b.tether[1]}
						x2={b.tether[2]}
						y2={b.tether[3]}
					/>
				{/if}
				<g class="at" style="transform:translate({b.at[0]}px,{b.at[1]}px)">
					<circle class="mark" class:draining={b.draining} r={b.r} />
					{#if b.notch}<path class="nib" d={b.notch} />{/if}
					<!-- The window: lit = holds the family key, can read what
					     it keeps. Dark = keeps everything, opens none of it. -->
					<rect
						class="window"
						x={w.x}
						y={w.y}
						width={w.w}
						height={w.h}
						rx={w.rx}
					/>
					<!-- Copies come and go on a fade — which is also the whole
					     of what reduced motion is promised, a cross-fade. -->
					{#each b.dots as d, i (i)}
						<g transition:fade={{ duration: 300 }}>
							<circle class="halo" cx={d[0]} cy={d[1]} r={b.dot * 1.5} />
							<circle class="copy" cx={d[0]} cy={d[1]} r={b.dot} />
						</g>
					{/each}
					{#if b.socket}
						<circle
							class="socket"
							transition:fade={{ duration: 300 }}
							cx={b.socket[0]}
							cy={b.socket[1]}
							r={b.dot}
						/>
					{/if}
				</g>
				<text
					x={b.label_at[0]}
					y={b.label_at[1]}
					font-size={shown.font}
					text-anchor={b.anchor}
					dy={TEXT_DY}>{b.name}</text
				>
			</g>
		{/each}
	</svg>
	{#if $$slots.default}
		<figcaption><slot /></figcaption>
	{/if}
</figure>

<style>
	.fed-map {
		margin: 0 auto;
		width: 100%;
		display: flex;
		flex-flow: column;
		gap: 0.4em;
		line-height: 1.4em;
		--tone: var(--text-muted);
		/* The light behind a window that can open what it holds. One warm
		   colour, said in oklch so both themes carry it. */
		--lit: oklch(0.85 0.13 90);
	}
	.fed-map.tone-ok {
		--tone: var(--tone-ok);
	}
	.fed-map.tone-warn {
		--tone: var(--tone-warn);
	}
	.fed-map.tone-bad {
		--tone: var(--tone-bad);
	}
	svg {
		width: 100%;
		height: auto;
		overflow: visible;
		display: block;
	}
	figcaption {
		font-size: 0.85em;
		opacity: 0.8;
		text-align: center;
	}

	.ground {
		stroke: color-mix(in oklch, var(--text-main) 35%, transparent);
		stroke-width: 0.6;
		stroke-linecap: round;
	}

	/* A household is a place: its plot takes the name's own hue — identity,
	   never state — at the house paint lightness, quietly. */
	.house .plot {
		fill: oklch(var(--paint-l, 0.55) 0.05 var(--h, 150) / 0.3);
	}
	.house .glow {
		fill: oklch(var(--paint-l, 0.55) 0.05 var(--h, 150) / 0.14);
	}
	text {
		fill: var(--text-main);
		font-family: inherit;
		user-select: none;
	}
	.house > text {
		opacity: 0.7;
		font-style: italic;
	}
	/* Box names in the ledger's voice — they are the same `code` chips. */
	.box > text {
		font-family: MonaspaceKrypton, monospace;
	}

	/* The box: one body for every tier — what differs is whether the light
	   is on. */
	.mark {
		fill: color-mix(in oklch, var(--text-main) 14%, var(--background-body));
		stroke: var(--text-main);
		stroke-width: 0.9;
	}
	.window {
		fill: var(--lit);
		stroke: color-mix(in oklch, var(--text-main) 55%, transparent);
		stroke-width: 0.45;
	}
	.blind .window {
		/* Keeps everything, opens none of it: the light is off. */
		fill: color-mix(in oklch, var(--text-main) 25%, var(--background-body));
	}
	.nib {
		fill: var(--text-main);
	}
	.mark.draining {
		fill: none;
		stroke-dasharray: 2.4 2;
	}
	/* This box. A ring outside the mark, so it says "you are here" without
	   touching what the window is already saying. */
	.me .mark {
		paint-order: stroke;
		stroke: var(--links);
		stroke-width: 2.2;
	}
	.tether {
		stroke: var(--text-main);
		stroke-width: 0.7;
		stroke-dasharray: 1.8 1.6;
		opacity: 0.55;
	}

	/* Copies are the star: the one mark the tone colours, with a soft halo
	   so a dot reads at phone width. A socket is the copy that isn't there. */
	.copy {
		fill: var(--tone);
		transition: fill 0.35s ease;
	}
	.halo {
		fill: var(--tone);
		opacity: 0.22;
		transition: fill 0.35s ease;
	}
	.socket {
		fill: none;
		stroke: var(--tone);
		stroke-width: 0.5;
		stroke-dasharray: 1.1 0.9;
		transition: stroke 0.35s ease;
	}

	.dim {
		opacity: 0.22;
	}

	/* One transition at a time, under a second, and it settles. */
	.at,
	.house rect,
	.tether,
	text,
	.dim {
		transition:
			transform 0.55s ease,
			opacity 0.35s ease,
			x 0.55s ease,
			y 0.55s ease,
			width 0.55s ease,
			height 0.55s ease;
	}
	@media (prefers-reduced-motion: reduce) {
		.at,
		.house rect,
		.tether,
		text,
		.dim {
			transition: opacity 0.2s linear;
		}
	}
</style>
