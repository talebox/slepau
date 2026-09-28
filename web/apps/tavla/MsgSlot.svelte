<script>
	/**
	 * **The time's slot** — what a message carries where it used to carry a
	 * line of its own: when it was said, or the state it is in (`lib/acts.js`
	 * is both rules). The time stands **beside the message's plate, on the side
	 * that faces the middle of the conversation** (the human's ruling) — to the
	 * left of a bubble on the right, to the right of one on the left, in the
	 * lane the answer's own column keeps for it (`index.scss`,
	 * `.msg .time-slot`) — and a media-only message wears it over the band's own
	 * corner.
	 *
	 * The time is a numeral (`lib/time.js::time_of`): the clock time in the
	 * device's own hour cycle (`09:59` / `9:59 AM`) — never a day word, because
	 * **the day is said once**, above the day's first message (`Log.svelte`,
	 * the owner's ruling 2026-09-28). The absolute instant and the relative
	 * reading stay in the `title`: a deliberate peek is where "when exactly"
	 * belongs. A state is a **mark** — a clock, a red `!` — whose sentence
	 * is the `title`/`aria-label`, and whose click opens the acts that fix it
	 * (`docs/ui/plan.md` §The chat's own silence: a failure is never silent,
	 * and the acts are behind a deliberately opened surface).
	 */
	import { passed_since_pretty } from "@utils/utils"
	import ActIcon from "./ActIcon.svelte"
	import { anchor_below } from "./lib/press.js"
	import { time_of, when } from "./lib/time.js"

	/** The message whose time this is. */
	export let msg
	/** `lib/acts.js::line_state(msg)`: the mark that takes the time's slot. */
	export let state = null
	/** The state mark is a button — `!` opens Send again / Delete, a clock
	 *  opens Delete. Told the button, so the menu knows where it came from. */
	export let on_acts = null

	/** The relative reading (`13 s ago`) a hover gets, beside the absolute
	 *  instant the drawer's rows already carry. The clock time stands on screen. */
	$: ago = msg?.at ? passed_since_pretty(msg.at)?.[0] : null
	/** The `<time>` triple, one rule (`lib/time.js::when`): what a machine
	 *  reads, and what a hover adds — the message's own line is the only place
	 *  the relative phrase is handed in. The drawn word is `time_of`'s clock
	 *  reading (the day is said once, between the days). */
	$: at = when(msg?.at, { ago })
	$: said = msg?.at ? time_of(msg.at) : null
</script>

{#if state}
	<!-- The **state** keeps its place in the flow: a clock or a `!` is a fact a
	     message carries, drawn where a thumb can reach it, and the bubble's
	     padding is the air it stands in. Only the time is placed (below). -->
	<span class="msg-slot state-slot">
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
	<!-- **The time is placed, not flowed** (the human's ruling): absolutely
	     beside the message's plate, on the side that faces the middle of the
	     conversation, so it costs the flow nothing anywhere — and drawn only
	     under the hand. A screen you hold has no room beside a plate, so there
	     it keeps the plate's own corner (`index.scss`, the `(hover: none)`
	     pass). -->
	<span class="msg-slot time-slot">
		<time class="at" datetime={at.datetime} title={at.title}>{said}</time>
	</span>
{/if}

<style>
	.msg-slot {
		display: inline-flex;
		align-items: center;
	}

	/* The time: data, not chrome — small and quiet. **Not a chip**: the shell's
	   own base sheet (`common/optics/styles/water.css`) dresses every `<time>`
	   as one (a plate, a code colour, its own padding), and that plate is taken
	   back for the whole island in one rule (`index.scss`, `main.tavla time`).
	   What is this surface's own is the size and the quiet. */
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
