<script>
	/**
	 * One folder in the tree layout: a square holding its own little cells
	 * **and** its subfolders as smaller squares of the same kind, all the
	 * way down until a box is too small to say anything (`tree.js` did the
	 * arithmetic; this only draws it).
	 *
	 * - **A folder is a texture, not a card.** No stats, no sentences —
	 *   the cells are the pictures, the lens paints them, and the shape of
	 *   the paint is what tells you the folder's spread.
	 * - **Size is what it holds.** A box's side is its share of the
	 *   parent, so `Pictures/` dwarfs `Code/` without a number being read.
	 * - **A name is shown whole or not at all.** `L 356` is not a folder
	 *   name, it's litter — `tree.js` measures each box in real pixels and
	 *   only sets `tag` where one fits, and the count is dropped first
	 *   when the two compete. The name owns a strip under the texture,
	 *   never an overlay: two nested names sharing a corner is what makes
	 *   this ugly.
	 * - **A folder wears its meaning** (item 14): `tone` is its dominant
	 *   anchor from the fixed basis, at the chroma of how dominant — so
	 *   `Music/` is one colour wherever it lives and a junk drawer is
	 *   grey. It rides the frame, never the fill, because the fill belongs
	 *   to whatever lens is being hovered. A folder the box said nothing
	 *   about wears the room's own border and claims nothing.
	 *
	 * The minis are **facts rows** now (`docs/room.md` §2 — the snapshot's
	 * own shape), so the kind is the box's own eight-word answer and the
	 * thumb ladder is honest: a record on the counter has the pre-warmed
	 *   poster; an attic image or video has the machines' thumb door by
	 * content hash; every other kind wears its kind's hue and asks the
	 * network for nothing.
	 */
	import { THUMB_SMALL, thumb_href, thumb_missed } from "./attic";
	import { KIND_HUE, fact_label, media_of, poster_cell } from "./lens";
	import { poster_url } from "@utils/media";
	// A mini is a bare `<img>`: its body is the element's ask, so it wears the
	// loopback origin (`@utils/origin::media_url`) — the counter's poster rung and
	// the attic's thumb door alike.
	import { media_url } from "@utils/origin";

	/** A laid-out node from `build_tree`: `{span, across, kids, minis, …}`. */
	export let node;
	/** `(fact) => style string` — the lens's paint for a little cell. */
	export let paint = undefined;
	/** `(node) => css colour | undefined` — the folder's own anchor. */
	export let tone_of = () => undefined;
	/** `(fact) => void` — tapping a little cell. There is no *remove*
	 * here on purpose: a control a finger can't land on is not a control,
	 * and taking a record out of a view is the flat field's job. */
	export let on_open = undefined;
	/** How deep we are; the chrome gets quieter the further down. */
	export let depth = 1;

	$: tone = tone_of(node);
	$: title =
		`${node.name}/ — ${node.total.toLocaleString()}` +
		(node.places.length > 1 ? `, ${node.places.length} folders in one` : "") +
		`\n${node.places.join("\n")}`;

	// What a mini may honestly ask for: the poster wing's pre-warmed key
	// (image/video/audio/document — waveforms and first pages are under it
	// too, and a recording is in that wing whatever its arrival,
	// `lens.js`'s `poster_cell`), the attic's thumb door for what its
	// converters render, and nothing at all for the rest — a request that
	// can only 204 is litter.
	// A mini is the smallest picture the room ever draws, so the attic's
	// half asks for the smallest rung the door makes (`THUMB_SMALL`); the
	// counter's half keeps the poster key — the ladder does have a small
	// rung now (`125_2`, what the field's counted cells ask through
	// `media.js`'s `poster_q_box`), but a mini's side is a `1fr` track in a
	// box of tracks and nothing here reads its real pixels, and this ask is
	// a bare `<img src>` with no srcset to climb: a blind rung would
	// under-sample every mini the tree draws big. Measuring a mini's own
	// box (`Thumb`'s pattern) is what would earn it the small rung too.
	const COUNTER_THUMBS = ["image", "video", "audio", "document"];
	const ATTIC_THUMBS = ["image", "video"];
	const thumb = (fact) => {
		if (poster_cell(fact))
			return COUNTER_THUMBS.includes(fact.kind)
				? poster_url(media_of(fact))
				: undefined;
		return ATTIC_THUMBS.includes(fact.kind) && fact.b3
			? thumb_href({ blake3: fact.b3 }, THUMB_SMALL)
			: undefined;
	};
	// A cell this size is smaller than a glyph, so a file with no picture
	// wears its kind's hue — a fact the record carries, never a guess. It
	// rides on `--kh` and not `--h`, because `--h` is the *theme's* hue:
	// shadowing it here would repaint every token that resolves inside
	// this cell.
	const hue = (fact) => KIND_HUE[fact.kind] ?? KIND_HUE.other;
</script>

<div
	class="box"
	class:deep={depth > 1}
	style="--span:{node.span};{tone ? ` --tone:${tone};` : ''}"
	{title}
>
	<div class="cells" style="--across:{node.across}">
		{#each node.kids as child (child.key)}
			<svelte:self node={child} {paint} {tone_of} {on_open} depth={depth + 1} />
		{/each}
		{#each node.minis as fact (fact.id)}
			<i
				class="mini"
				class:clickable={on_open}
				style="--kh:{hue(fact)};{paint?.(fact) ?? ''}"
				title={fact_label(fact)}
				on:click={() => on_open?.(fact)}
			>
				{#if thumb(fact)}
					<img
						src={media_url(thumb(fact))}
						alt=""
						loading="lazy"
						on:error={thumb_missed}
					/>
				{/if}
				<b class="wash" />
			</i>
		{/each}
	</div>
	{#if node.tag}
		<span class="tag">
			<b>{node.name}</b>
			{#if node.counted}<small>{node.total.toLocaleString()}</small>{/if}
		</span>
	{/if}
</div>

<style>
	.box {
		display: flex;
		flex-direction: column;
		grid-column: span var(--span);
		grid-row: span var(--span);
		padding: 1px;
		box-sizing: border-box;
		border: 1px solid color-mix(in srgb, var(--tone, var(--text-muted)) 42%, transparent);
		background: color-mix(in srgb, var(--tone, var(--text-muted)) 7%, transparent);
		border-radius: 3px;
		opacity: calc(1 - var(--dim, 0) * 0.7);
		overflow: hidden;
		transition: opacity 200ms ease;
	}
	/* a box inside a box inside a box: three frames in the same corner
	   read as noise, so each level draws itself quieter */
	.box.deep {
		border-color: color-mix(in srgb, var(--tone, var(--text-muted)) 24%, transparent);
		background: color-mix(in srgb, var(--tone, var(--text-muted)) 4%, transparent);
	}
	.cells {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-template-columns: repeat(var(--across), 1fr);
		grid-template-rows: repeat(var(--across), 1fr);
		grid-auto-flow: row dense;
		gap: 1px;
	}
	/* the leaves: a picture too small for a glyph, which is the point —
	   a folder read as a texture */
	.mini {
		position: relative;
		border-radius: 1px;
		overflow: hidden;
		background: hsl(var(--kh, 0) 30% 50% / 0.35);
		box-shadow: 0 0 0 1px var(--ring, transparent) inset;
		opacity: calc(1 - var(--dim, 0) * 0.72);
		transition: opacity 200ms ease;
	}
	.mini.clickable {
		cursor: pointer;
	}
	.mini img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}
	/* the lens's wash: over the picture, never instead of it — the same
	   mix the big cells use, so a box's texture and the loose cells
	   beside it read on one scale */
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
	/* the name owns a strip of its own, in fixed pixels so it stays
	   legible however big the box is */
	.tag {
		flex: 0 0 auto;
		display: flex;
		align-items: center;
		gap: 0.5em;
		height: 15px;
		padding: 0 2px;
		font-size: 11px;
		line-height: 15px;
		pointer-events: none;
	}
	.tag b {
		flex: 1;
		min-width: 0;
		color: color-mix(in srgb, var(--tone, var(--text-muted)) 65%, var(--text-bright));
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: 600;
	}
	.tag small {
		flex-shrink: 0;
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
</style>
