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
	 *   holds  node → how many copies of the thing under discussion. The one
	 *          input that isn't the doc, because the doc doesn't know where
	 *          bytes landed.
	 *   tone   "ok" | "warn" | "bad" — colour carries state only, and the
	 *          three tones never rotate with the hue.
	 *
	 * Six marks, total: circle = box, fill = tier (hollow ring, solid, solid +
	 * pen notch), soft region = household, radius = weight (dashed = draining),
	 * outside its region on a tether = mobile, filled dots = copies. Anything a
	 * seventh mark would say is said in a sentence, by the caller.
	 *
	 * **Motion budget.** Nothing loops. Motion happens on a real transition —
	 * `next` arriving, or `showing` flipping — under a second, and it settles.
	 * `prefers-reduced-motion` gets a cross-fade instead of a morph, and every
	 * screen still says the same thing. With no JS at all this is a static
	 * picture of `doc`, which is the whole point of solving the layout server-
	 * of-truth-side rather than settling it in a simulation.
	 */
	import { solve, union_vb } from "@utils/fed_map";

	export let doc;
	/** The doc after the ceremony. `null` = standing still. */
	export let next = null;
	/** Which of the two is drawn. The caller flips it; the marks move. */
	export let showing = false;
	/** `{ nodes: [], households: [] }`, or null for "nothing dimmed". */
	export let focus = null;
	/** node name → copies held. */
	export let holds = null;
	export let tone = "";
	/**
	 * How wide it is allowed to get. A map is a diagram, not a hero: past a
	 * point more pixels only make the labels smaller relative to the page.
	 */
	export let max = "24rem";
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

		{#each shown.households as h (h.name)}
			<g class="house" class:dim={dim(h.name, lit_houses, any)}>
				<path d={h.path} fill-rule="evenodd" />
				<text
					x={h.label_at[0]}
					y={h.label_at[1]}
					font-size={shown.hfont}
					text-anchor="middle"
					dominant-baseline="central">{h.name}</text
				>
			</g>
		{/each}

		{#each shown.boxes as b (b.name)}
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
					{#each b.dots as d, i (i)}
						<circle class="copy" cx={d[0]} cy={d[1]} r={b.dot} />
					{/each}
				</g>
				<text
					x={b.label_at[0]}
					y={b.label_at[1]}
					font-size={shown.font}
					text-anchor={b.anchor}
					dominant-baseline="central">{b.name}</text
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

	/* Households are grouping, not colour: a soft region, and a small name. */
	.house > path {
		fill: color-mix(in oklch, var(--text-main) 9%, transparent);
	}
	text {
		fill: var(--text-main);
		font-family: inherit;
		user-select: none;
	}
	.house > text {
		opacity: 0.65;
	}

	/* Tier is fill, because a tier is which keys a box ends up holding —
	   hollow holds nothing that opens anything, solid opens what it holds. */
	.mark {
		fill: var(--text-main);
		stroke: var(--text-main);
		stroke-width: 1.1;
	}
	.blind .mark {
		fill: none;
	}
	.nib {
		fill: var(--text-main);
	}
	.mark.draining {
		fill: none;
		stroke-dasharray: 2.4 2;
	}
	/* This box. A ring outside the mark, so it says "you are here" without
	   touching the tier the fill is already saying. */
	.me .mark {
		paint-order: stroke;
		stroke: var(--links);
		stroke-width: 2.4;
	}
	.tether {
		stroke: var(--text-main);
		stroke-width: 0.7;
		stroke-dasharray: 1.8 1.6;
		opacity: 0.55;
	}
	/* Copies are the one mark the tone colours: they are the state. */
	.copy {
		fill: var(--tone);
		stroke: var(--background-body);
		stroke-width: 0.35;
	}
	.blind .copy {
		/* A blind holder's copy is a real copy — same dot, and it counts. It is
		   inside a hollow ring, which has no fill to separate it from. */
		stroke: none;
	}

	.dim {
		opacity: 0.22;
	}

	/* One transition at a time, under a second, and it settles. */
	.at,
	.house > path,
	.tether,
	text,
	.dim {
		transition:
			transform 0.55s ease,
			opacity 0.35s ease,
			d 0.55s ease;
	}
	@media (prefers-reduced-motion: reduce) {
		.at,
		.house > path,
		.tether,
		text,
		.dim {
			transition: opacity 0.2s linear;
		}
	}
</style>
