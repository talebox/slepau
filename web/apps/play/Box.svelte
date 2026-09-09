<script>
	/**
	 * One directory in the tree room's grid: a square that holds its own
	 * little cells **and** its subfolders as smaller squares of the same
	 * kind, all the way down until a box is too small to say anything.
	 *
	 * Three rules it exists to prove:
	 * - **A folder is a texture, not a card.** No stats, no sentences —
	 *   the lens paints the little cells, and the shape of the paint is
	 *   what tells you the folder's spread.
	 * - **Size is what it holds.** A box's side is its share of the
	 *   parent, so `Pictures/` dwarfs `Code/` without a number being
	 *   read.
	 * - **A name is shown whole or not at all.** `L 356` is not a
	 *   folder name, it's litter. The builder measures each box in real
	 *   pixels and only sets `tag` where a name fits; the name gets the
	 *   room and the count is dropped first when they compete. The bar
	 *   is a strip of its own under the texture, never an overlay —
	 *   two nested names sharing a corner is what made this ugly.
	 *
	 * - **A folder wears its meaning.** `tone` is the box's dominant
	 *   anchor from the fixed basis, at the chroma of how dominant it
	 *   is — so `Music/` is one colour wherever it lives and a junk
	 *   drawer is grey. It rides on the frame, never the fill, because
	 *   the fill belongs to whatever lens is being hovered.
	 *
	 * `node` comes from the room's builder and is already laid out:
	 * `span` (grid tracks, in the parent's own grid), `across` (its
	 * inner grid's tracks per side), `tone`, `kids` and `minis`. Read
	 * `kids`, never `children` — `children` is the builder's raw Map,
	 * before the small folders are dissolved into their parent.
	 */
	export let node;
	/** `(item) => style string` — the lens's paint for a little cell. */
	export let paint;
	/** `(node) => style string` — ring/dim for the box itself. */
	export let mark = () => "";
	/** How deep we are; the chrome gets quieter the further down. */
	export let depth = 1;
</script>

<div
	class="box"
	class:deep={depth > 1}
	style="--span:{node.span}; --tone:{node.tone}; {mark(node)}"
	title={`${node.name}/ — ${node.total.toLocaleString()}${node.places.length > 1 ? `, ${node.places.length} folders in one` : ""}\n${node.places.join("\n")}`}
>
	<div class="cells" style="--across:{node.across}">
		{#each node.kids as child (child.key)}
			<svelte:self node={child} {paint} {mark} depth={depth + 1} />
		{/each}
		{#each node.minis as it (it.id)}
			<i style={paint(it)} />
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
		border: 1px solid color-mix(in srgb, var(--tone, hsl(265 55% 62%)) 42%, transparent);
		background: color-mix(in srgb, var(--tone, hsl(265 55% 62%)) 7%, transparent);
		border-radius: 3px;
		box-shadow: 0 0 0 2px var(--ring, transparent);
		opacity: calc(1 - var(--dim, 0) * 0.7);
		overflow: hidden;
		transition:
			opacity var(--speed) ease,
			box-shadow 120ms ease;
	}
	/* a box inside a box inside a box: three purple frames in the same
	   corner read as noise, so each level draws itself quieter */
	.box.deep {
		border-color: color-mix(in srgb, var(--tone, hsl(265 55% 62%)) 24%, transparent);
		background: color-mix(in srgb, var(--tone, hsl(265 55% 62%)) 4%, transparent);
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
	/* the leaves: too small for a glyph, so lens paint is all they
	   carry — which is the point, a folder read as a texture */
	.cells > i {
		border-radius: 1px;
		background: #29403c;
		transition: background var(--speed) ease;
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
		color: color-mix(in srgb, var(--tone, #cde) 70%, #fff);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: 600;
	}
	.tag small {
		flex-shrink: 0;
		color: var(--text-muted, #8aa);
		font-variant-numeric: tabular-nums;
	}
</style>
