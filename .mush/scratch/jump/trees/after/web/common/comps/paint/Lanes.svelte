<script>
	/**
	 * **Lanes** — the kit's presence paint (`docs/ui/vreji.md`, "the
	 * uptime-lane trick"). One lane per thing, lit where it was there, dark
	 * where it wasn't.
	 *
	 * The trick this exists for: the same count buckets `Bars` would draw as
	 * *height* draw here as *whether*. That is the whole of vreji's peer
	 * up/down history — no uptime feature, no state machine, no stored spans.
	 * One query grammar, two paints.
	 *
	 * **It updates in place**: slots are keyed by index, so a repoll flips
	 * classes on the nodes that are already there and CSS carries the change.
	 *
	 * Data-shaped props, no options bag: `lanes`, `labels`. A `null` slot is a
	 * gap and paints as neither — unknown is not the same as absent.
	 */

	/** `[{name, values: [n|null, …]}]` — a value above zero is presence. */
	export let lanes = [];
	/** One label per slot, for the hover. `[]` draws no titles. */
	export let labels = [];
	/** How the hover names the two states. */
	export let up = "up";
	export let down = "quiet";

	$: title_of = (v, i) =>
		[labels[i], v == null ? "" : v > 0 ? up : down].filter(Boolean).join(" — ");
</script>

{#each lanes as lane (lane.name)}
	<div class="lane-row">
		<code class="lane-name">{lane.name}</code>
		<div class="lane">
			{#each lane.values as v, i (i)}
				<i class:up={v > 0} class:gap={v == null} title={title_of(v, i)} />
			{/each}
		</div>
	</div>
{/each}

<style>
	.lane-row {
		display: flex;
		align-items: center;
		gap: 0.6em;
		margin-block: 3px;
	}
	.lane-name {
		font-size: 0.85em;
		min-width: 6em;
	}
	.lane {
		display: flex;
		gap: 1px;
		flex: 1;
	}
	.lane i {
		flex: 1;
		height: 10px;
		border-radius: 1px;
		background: var(--border);
		transition: background 0.35s ease;
	}
	.lane i.up {
		background: var(--tone-ok);
	}
	/* Unknown is not absent: no sample paints as nothing at all. */
	.lane i.gap {
		background: none;
	}
</style>
