<script>
	/**
	 * **The time's slot** — what a message carries where it used to carry a
	 * line of its own: when it was said, or the state it is in (`lib/acts.js`
	 * is both rules). A person's bubble gets it at its bottom-right corner,
	 * inside the bubble; the box's answers carry it in their head row; a
	 * media-only message wears it over the band's own corner.
	 *
	 * The time is a numeral (`lib/time.js::stamp`): `09:59` / `Yesterday` /
	 * `Mon` / `12/08`, with the absolute instant and the relative reading in
	 * the `title`. A state is a **mark** — a clock, a red `!` — whose sentence
	 * is the `title`/`aria-label`, and whose click opens the acts that fix it
	 * (`docs/ui/plan.md` §The chat's own silence: a failure is never silent,
	 * and the acts are behind a deliberately opened surface).
	 */
	import { passed_since_pretty } from "@utils/utils"
	import ActIcon from "./ActIcon.svelte"
	import { anchor_below } from "./lib/press.js"
	import { absolute, iso, stamp } from "./lib/time.js"

	/** The message whose time this is. */
	export let msg
	/** `lib/acts.js::line_state(msg)`: the mark that takes the time's slot. */
	export let state = null
	/** The state mark is a button — `!` opens Send again / Delete, a clock
	 *  opens Delete. Told the button, so the menu knows where it came from. */
	export let on_acts = null

	/** The relative reading (`13 s ago`) a hover gets, beside the absolute
	 *  instant the drawer's rows already carry. The numeral stands on screen. */
	$: ago = msg?.at ? passed_since_pretty(msg.at)?.[0] : null
</script>

{#if state}
	<span class="msg-slot">
		<button
			class="state-mark"
			class:bad={state.bad}
			title={state.said}
			aria-label={state.said}
			on:click|stopPropagation={(e) => on_acts?.(anchor_below(e.currentTarget))}
		>
			{#if state.mark === "!"}<span class="bang" aria-hidden="true">!</span>{:else}<ActIcon id="queued" size={14} />{/if}
		</button>
	</span>
{:else if msg?.at}
	<span class="msg-slot">
		<time class="at" datetime={iso(msg.at)} title={ago ? `${ago} ago — ${absolute(msg.at)}` : absolute(msg.at)}>
			{stamp(msg.at)}
		</time>
	</span>
{/if}

<style>
	.msg-slot {
		display: inline-flex;
		align-items: center;
	}

	/* The time: data, not chrome — small and quiet, with the width it needs so
	   a bubble that ends in a numeral does not reflow when it changes. */
	.at {
		font-size: 0.72rem;
		line-height: 1.2;
		white-space: nowrap;
		opacity: 0.7;
		font-variant-numeric: tabular-nums;
	}

	/* The state mark, in the time's own slot and size. */
	.state-mark {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 1.1rem;
		height: 1.1rem;
		margin: 0;
		padding: 0;
		border: none;
		border-radius: 0.2rem;
		background: none;
		color: inherit;
		opacity: 0.75;
		cursor: pointer;
	}

	.state-mark:hover {
		opacity: 1;
	}

	.bang {
		font-size: 0.95rem;
		font-weight: 700;
		line-height: 1;
		color: #e0605c;
	}
</style>
