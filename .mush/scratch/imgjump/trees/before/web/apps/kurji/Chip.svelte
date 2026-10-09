<script>
	/**
	 * One pill on the rail: a word, and what it is worth *given the rest
	 * of the question*.
	 *
	 * Four rules it exists to keep:
	 * - **A pill beside a chosen one shows what it would add, with a
	 *   `+`.** Same-dimension chips are a choice, so tapping one widens;
	 *   a bare number there would read as a narrowing and lie.
	 * - **A pill worth nothing goes quiet and keeps its slot.** One that
	 *   vanished would move its neighbours under a reaching finger.
	 * - **`…` is "still asking", `?` is "couldn't ask" — never a `0`.**
	 *   A settling dimension's numbers ride as `…` until the snapshot
	 *   can answer; a count the box refused says `?`.
	 * - **A chosen pill selects; its × removes** (play `:820–834`). The
	 *   word is the tap target and the × its own — so with two labels
	 *   chosen, either one can drive the detent row without being
	 *   thrown out of the question first.
	 *
	 * `finances/receipts` in eight characters: the shelf it hangs on
	 * truncates away, the word itself never does — `finances/rece…` told
	 * you the half you already knew. And when there is no shelf left to
	 * give (`added by hand` is all leaf), the leaf **ellipsizes** rather
	 * than being cut with no ellipsis at all: a pill that loses its last
	 * letters to a hard edge reads as broken, a `…` reads as a smaller box
	 * (FEEL-5).
	 */
	import { ns_of, tail_of } from "./rail";

	/** `strips_from`'s own chip:
	 * `{key, filter, label, chosen, n, plus, asked, settling, bare?, blank?}`. */
	export let chip;
	/** The strip's hue, as a bare CSS colour. */
	export let colour = "var(--text-muted)";
	export let title = undefined;
	/** The word's tap. On a chosen chip the caller *selects* (the detent
	 * row follows it); on an unchosen one it commits. */
	export let on_pick = () => {};
	/** The chosen chip's own × — absent, no × is drawn and the pick has
	 * to carry both meanings (the When presets toggle, play's way). */
	export let on_drop = undefined;
	/** `(chip) => void` — a pointer settling here. **A strip is a lens
	 * before it's a filter**, so this is how a chip paints the grid with
	 * what it would bring; the chip rides along, because the caller
	 * renders a rail of them. */
	export let on_hover = undefined;
	export let on_out = undefined;

	$: ns = ns_of(chip.label);
	$: tail = tail_of(chip.label);
	$: unknown = chip.asked && !chip.settling && chip.n == null;
	// Quiet only once the sweep has actually answered: before that every
	// number is `…`, which is "still asking" and not "nothing here".
	$: quiet = chip.asked && !chip.chosen && !unknown && !chip.settling && !chip.n;
</script>

<span
	class="chip"
	class:on={chip.chosen}
	class:none={quiet}
	class:blank={chip.blank}
	style="--c:{colour}"
	role="group"
	on:mouseenter={() => on_hover?.(chip)}
	on:mouseleave={() => on_out?.(chip)}
>
	<button
		class="cw"
		disabled={chip.blank}
		title={title ?? chip.label}
		on:focus={() => on_hover?.(chip)}
		on:blur={() => on_out?.(chip)}
		on:click={() => !chip.blank && on_pick(chip)}
	>
		<span class="lbl"><i class="ns">{ns}</i><span class="tail">{tail}</span></span>
		{#if !chip.bare}
			<b title={unknown ? "The librarian couldn't answer this one" : undefined}>
				{#if chip.settling}…{:else if unknown}?{:else if chip.n == null}&nbsp;{:else}{chip.plus ? "+" : ""}{chip.n.toLocaleString()}{/if}
			</b>
		{/if}
	</button>
	{#if chip.chosen && on_drop}
		<button class="cx" title="drop this one" on:click|stopPropagation={() => on_drop(chip)}
			>×</button
		>
	{/if}
</span>

<style>
	.chip {
		display: flex;
		align-items: stretch;
		width: 100%;
		box-sizing: border-box;
		margin: 0;
		border: 1px solid color-mix(in srgb, var(--c) 30%, transparent);
		background: color-mix(in srgb, var(--c) 8%, transparent);
		color: inherit;
		border-radius: 4px;
		font-size: 0.85em;
		line-height: 1.2;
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
		opacity: 0.35;
	}
	/* a slot the door hasn't filled yet — present, saying … */
	.chip.blank,
	.chip.blank:hover {
		background: color-mix(in srgb, var(--c) 8%, transparent);
		opacity: 0.5;
	}
	/* the word is the tap; a chosen chip's × rides beside it */
	.cw {
		flex: 1;
		min-width: 0;
		display: flex;
		justify-content: space-between;
		/* not `baseline`: `.lbl` clips its overflow, and an element that
		   does has no baseline — so every count sat on the pill's floor */
		align-items: center;
		gap: 0.4em;
		margin: 0;
		padding: 0.3em 0.45em;
		border: 0;
		background: transparent;
		color: inherit;
		font: inherit;
		cursor: pointer;
		text-align: left;
		white-space: nowrap;
		overflow: hidden;
	}
	.cw:disabled {
		cursor: default;
	}
	.cx {
		flex-shrink: 0;
		margin: 0;
		padding: 0 0.4em 0 0.1em;
		border: 0;
		background: transparent;
		color: var(--text-muted);
		font: inherit;
		font-size: 0.9em;
		cursor: pointer;
	}
	.cx:hover {
		color: var(--text-bright);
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
		/* the shelf gives way first — a hundred times the leaf's shrink, so
		   the quiet half is what shortens while the word stays whole */
		flex-shrink: 100;
		overflow: hidden;
		white-space: nowrap;
		/* the shelf gives way first, and takes the ellipsis with it */
		text-overflow: ellipsis;
	}
	.tail {
		/* …and the leaf only gives way once the shelf has nothing left, or
		   when it was the whole label (a bare `added by hand`): then it
		   ellipsizes rather than clipping at a hard edge (FEEL-5) */
		flex-shrink: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
