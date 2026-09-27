<script>
	/**
	 * **The message's own line** — `lib/acts.js` is the rule, this is its one
	 * drawing: every message, in every state, ends with one quiet line inside
	 * its own box — its state or when it was said — and one stamp that opens
	 * the acts it carries.
	 *
	 * Nothing here holds state that has to outlive the message: a pending
	 * answer settling into its saved node re-mounts the `<article>`, and the
	 * one thing that must survive that is **which line is open**, which is
	 * `App.svelte`'s, keyed by the message's place in the log.
	 */
	import { tick } from "svelte"
	import PassedSince from "@comps/PassedSince.svelte"
	import { busy, in_room, assistant_name, delete_message, retry } from "./store.js"
	import { acts_of, line_state, side_of, stamp_said } from "./lib/acts.js"
	import { absolute, iso } from "./lib/time.js"

	export let msg
	/** Whose message it is: mine stands on the right, somebody else's on the
	 *  left. The box's own line is the document column's (`lib/acts.js`). */
	export let mine = false
	/** Is this message's line open? `App.svelte` holds it, by the message's
	 *  place in the log — not here, because the pending→saved swap rebuilds
	 *  this component and the line must not close under the hand. */
	export let acts = false
	/** …and it is told back the state it should be: `on_acts(true|false)`. */
	export let on_acts = () => {}
	/** The user message's own edit box, which lives with its words: the line
	 *  only asks for it (`UserMessage.svelte`). */
	export let on_edit = null

	let acts_el
	/** What just happened *here* — a copy taken, or the box's refusal — said
	 *  in the slot the time stands in, and gone again on its own. A copy
	 *  lasts a moment; a refusal is worth reading. */
	let said = null
	let said_timer = null

	$: items = acts_of(msg, { in_room: $in_room, mine, busy: $busy })
	$: state = line_state(msg)
	$: side = side_of(msg, { in_room: $in_room, mine })

	// What the line just said belongs to the *open* line: closing it puts the
	// line's voice away with it, so a refusal never lingers under a message
	// whose acts are shut.
	$: if (!acts && said) say(null)

	function say(text, bad = false) {
		clearTimeout(said_timer)
		said = text ? { text, bad } : null
		if (said) said_timer = setTimeout(() => (said = null), bad ? 5000 : 1200)
	}

	async function toggle(e) {
		const open = !acts
		on_acts(open)
		// A keyboard's click carries no detail: the words it opened are the
		// next thing that hand reaches, so the first of them takes the focus.
		if (open && !e?.detail) {
			await tick()
			acts_el?.querySelector("button")?.focus()
		}
	}

	async function copy() {
		try {
			await navigator.clipboard.writeText(msg.content)
			say("Copied")
		} catch {
			// A refused clipboard is said, never swallowed: the header's copy of
			// the whole transcript has said this sentence all along.
			say("Couldn't copy, select it by hand.", true)
		}
	}

	async function drop() {
		const refused = await delete_message(msg)
		if (refused) say(refused, true)
		else on_acts(false)
	}

	async function again() {
		on_acts(false)
		await retry(msg)
	}

	function run(act) {
		if (act.id === "copy") return copy()
		if (act.id === "retry") return again()
		if (act.id === "delete") return drop()
		if (act.id === "edit") {
			on_acts(false)
			on_edit?.()
		}
	}
</script>

<div class="msg-line" class:left={side === "left"} class:open={acts}>
	{#if said}
		<!-- The line's own voice: what just happened, in the time's slot, so
		     nothing the hand is aiming at moves. -->
		<span class="said" class:bad={said.bad} aria-live="polite">{said.text}</span>
	{:else if state}
		<span class="state">{state}</span>
	{:else if msg.at}
		<!-- When it was said (`at`): a thumb always has it, a pointer gets it
		     with the hand already on the message. -->
		<time class="at" datetime={iso(msg.at)} title={absolute(msg.at)}>
			<PassedSince epoch_seconds={msg.at} /> ago
		</time>
	{/if}

	{#if items.length}
		{#if acts}
			<!-- In words: a symbol nobody can read is noise in another costume
			     (`docs/ui/plan.md` §Show, don't tell) — which is what the three
			     glyphs this replaced were. -->
			<span class="acts" bind:this={acts_el}>
				{#each items as act (act.id)}
					<button
						class="act"
						disabled={act.off}
						title={act.off && act.why ? act.why : act.said}
						on:click={() => run(act)}
					>{act.word}</button>
				{/each}
			</span>
		{/if}
		<button
			class="stamp"
			title="Message actions"
			aria-label={stamp_said(msg, {
				in_room: $in_room,
				mine,
				assistant_name: $assistant_name,
			})}
			aria-expanded={acts}
			on:click={toggle}
		>⋯</button>
	{/if}
</div>
