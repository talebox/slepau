<script>
	/**
	 * One pill on the rail: a word, and what it is worth *given the rest
	 * of the question*.
	 *
	 * Three rules it exists to keep:
	 * - **A pill beside a chosen one shows what it would add, with a
	 *   `+`.** Same-dimension chips are a choice, so tapping one widens;
	 *   a bare number there would read as a narrowing and lie.
	 * - **A pill worth nothing goes quiet and keeps its slot.** One that
	 *   vanished would move its neighbours under a reaching finger.
	 * - **`null` is "couldn't ask", never "none".** A count the box
	 *   couldn't get says so with a `?`, and never a `0`.
	 *
	 * `finances/receipts` in eight characters: the shelf it hangs on
	 * truncates away, the word itself never does — `finances/rece…` told
	 * you the half you already knew.
	 */
	import { ns_of, tail_of } from "./rail";

	/** `{key, label, chosen, n, plus, asked}` — a read rail's own chip. */
	export let chip;
	/** The strip's hue, as a bare CSS colour. */
	export let colour = "var(--text-muted)";
	export let title = undefined;
	export let on_pick = () => {};
	/** `(chip) => void` — a pointer settling here. **A strip is a lens
	 * before it's a filter**, so this is how a chip paints the grid with
	 * what it would bring (`ViewBuilder.svelte`'s `paint_on`); the chip
	 * rides along, because the caller renders a rail of them. */
	export let on_hover = undefined;
	export let on_out = undefined;

	$: ns = ns_of(chip.label);
	$: tail = tail_of(chip.label);
	$: unknown = chip.asked && chip.n == null;
	// Quiet only once the rail has actually been read: before the first
	// answer every chip is simply blank, which is "not asked yet" and not
	// "nothing here".
	$: quiet = chip.asked && !chip.chosen && !unknown && !chip.n;
</script>

<button
	class="chip"
	class:on={chip.chosen}
	class:none={quiet}
	style="--c:{colour}"
	title={title ?? chip.label}
	on:mouseenter={() => on_hover?.(chip)}
	on:mouseleave={() => on_out?.(chip)}
	on:focus={() => on_hover?.(chip)}
	on:blur={() => on_out?.(chip)}
	on:click={() => on_pick(chip)}
>
	<span class="lbl"><i class="ns">{ns}</i><span class="tail">{tail}</span></span>
	<b title={unknown ? "The librarian couldn't answer this one" : undefined}>
		{#if unknown}?{:else if chip.n == null}&nbsp;{:else}{chip.plus ? "+" : ""}{chip.n.toLocaleString()}{/if}
	</b>
</button>

<style>
	.chip {
		display: flex;
		justify-content: space-between;
		/* not `baseline`: `.lbl` clips its overflow, and an element that
		   does has no baseline — so every count sat on the pill's floor */
		align-items: center;
		gap: 0.4em;
		width: 100%;
		box-sizing: border-box;
		margin: 0;
		border: 1px solid color-mix(in srgb, var(--c) 30%, transparent);
		background: color-mix(in srgb, var(--c) 8%, transparent);
		color: inherit;
		border-radius: 4px;
		padding: 0.3em 0.45em;
		cursor: pointer;
		font-size: 0.85em;
		line-height: 1.2;
		text-align: left;
		white-space: nowrap;
		overflow: hidden;
		transition:
			background 120ms ease,
			border-color 120ms ease,
			opacity 120ms ease;
	}
	.chip:hover {
		background: color-mix(in srgb, var(--c) 18%, transparent);
	}
	.chip.on {
		background: color-mix(in srgb, var(--c) 30%, transparent);
		border-color: color-mix(in srgb, var(--c) 75%, transparent);
	}
	/* nothing left here, given the rest of the question — it goes quiet
	   and keeps its slot, because a pill that vanished would move its
	   neighbours under a finger already reaching for one */
	.chip.none {
		opacity: 0.4;
	}
	.chip b {
		font-weight: normal;
		opacity: 0.65;
		font-size: 0.8em;
		font-variant-numeric: tabular-nums;
		flex-shrink: 0;
	}
	/* the word gives way before the count does — a pill with no number
	   on it can't be compared to the pill beside it */
	.lbl {
		display: flex;
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
	}
	.ns {
		font-style: normal;
		opacity: 0.45;
		min-width: 0;
		flex-shrink: 1;
		overflow: hidden;
		white-space: nowrap;
		/* the shelf gives way first, and takes the ellipsis with it */
		text-overflow: ellipsis;
	}
	.tail {
		flex-shrink: 0;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
