<script>
	/**
	 * **The time's slot** — what a message carries where it used to carry a
	 * line of its own: when it was said, or the state it is in (`lib/acts.js`
	 * is both rules). It stands **above the message**, a line of its own: the
	 * burst's clock, stated once per burst (`lib/runs.js::time_marks` — one
	 * voice's messages under a minute apart share their head's clock), on the
	 * message's own side (the log's alignment carries it — mine right, theirs
	 * left). Nothing stands *beside* a plate any more: no plate pays a lane or a
	 * row for a numeral (`index.scss`, `.msg .time-slot`).
	 *
	 * It draws **the reply bar** too (`lib/reply.js`), and **last**: the facts
	 * come first and the reference then stands *after* them, directly above the
	 * body — part of the message it answers, never a row of its own above it (the
	 * owner's ruling, 2026-10-07).
	 *
	 * The time is a numeral (`lib/time.js::time_of`): the clock time in the
	 * device's own hour cycle (`09:59` / `9:59 AM`) — never a day word, because
	 * **the day is said once**, above the day's first message (`Log.svelte`,
	 * the owner's ruling 2026-09-28). It is **always drawn** (one quiet number
	 * per burst is not noise, and a screen you hold has no hand to summon it
	 * with). The absolute instant and the relative
	 * reading stay in the `title`: a deliberate peek is where "when exactly"
	 * belongs. A state is a **mark** — a clock, a red `!` — whose sentence
	 * is the `title`/`aria-label`, and whose click opens the acts that fix it
	 * (`docs/ui/plan.md` §The chat's own silence: a failure is never silent,
	 * and the acts are behind a deliberately opened surface).
	 */
	import { passed_since_pretty } from "@utils/utils"
	import UserImg from "@comps/UserImg.svelte"

	import ActIcon from "./ActIcon.svelte"
	import LyraMark from "./LyraMark.svelte"
	import { face_of } from "./lib/rooms.js"
	import { reply_of, reply_said } from "./lib/reply.js"
	import { to_node } from "./lib/jump.js"
	import { anchor_below } from "./lib/press.js"
	import { time_of, when } from "./lib/time.js"
	import { assistant_name, open_window, people$ } from "./store.js"

	/** The message whose time this is. */
	export let msg
	/** `lib/acts.js::line_state(msg)`: the mark that takes the time's slot. */
	export let state = null
	/** **Does this message state its time?** (`lib/runs.js::time_marks`: one
	 *  clock describes a whole burst, and only the burst's head states it). A
	 *  message inside a burst draws nothing here — a hover still carries its own
	 *  instant and relative phrase, so no time is ever lost, only unspoken. */
	export let stated = true
	/** **Who said it, where a name is owed** (`lib/rooms.js::person_name_owed` /
	 *  `box_name_owed` — a room's run head, at most once per run, and never my own
	 *  line): the speaker's name, drawn **in the clock's own row** (the owner's
	 *  ask, 2026-09-28: *on a new message in a group chat can we have the person's
	 *  face/name show up in the same row as the clock*). `""` is nobody — a pair's
	 *  run needs no name, and a message whose head owes none. */
	export let who = ""
	/** The speaker's face — `{user, photo}`, the shape `lib/rooms.js::face_of`
	 *  already hands around. Left out, the name stands alone (a message whose
	 *  author the view does not name). */
	export let face = null
	/** **The words are the box's**: its disc is her lyre (`LyraMark`), never a
	 *  person's mark (`UserImg`), so `who` here is the name it answers to. */
	export let box = false
	/** The state mark is a button — `!` opens Send again / Delete, a clock
	 *  opens Delete. Told the button, so the menu knows where it came from. */
	export let on_acts = null
	/** **The jump's own expander** (`lib/jump.js::to_node`'s `expand`, the App's
	 *  set handed down by the row this bar stands in): a landing opens the body of
	 *  the message it lands on, because the whole point of the tap is landing on the
	 *  words it quoted — a clamped stub is no landing. `null` (a bar drawn by a
	 *  caller with no fold to open) is no expander, and the jump is the jump it
	 *  always was. */
	export let expand = null

	/** The relative reading (`13 s ago`) a hover gets, beside the absolute
	 *  instant the drawer's rows already carry. The clock time stands on screen. */
	$: ago = msg?.at ? passed_since_pretty(msg.at)?.[0] : null
	/** **Is this message a reply, and is its target still there?**
	 *  (`lib/reply.js::reply_of`): a reference, never a copy — the bar points at
	 *  the message it answered (`to_node`) and shows a line of it, and a gone
	 *  target says so in the bar's own name and taps nothing. The drawing's
	 *  words are the rule's (`reply_said`); this is where they meet a face. */
	$: bar = reply_said(reply_of(msg), { assistant_name: $assistant_name })
	$: bar_face = bar && !bar.box && bar.author ? face_of(bar.author, $people$.list) : null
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
{:else if who || (msg?.at && stated)}
	<!-- **The message's facts stand above it, one row of them** (the owner's
	     ruling, 2026-09-28: the burst's clock; and the ask that followed: the
	     speaker's face and name **in the same row as the clock**). So a room's
	     run head reads `[face] sara  14:32` — who, and when — where two facts
	     used to take two lines; a message the head owes no name for is the clock
	     alone. A line of its own, in the flow, on the message's own side (the
	     log's alignment carries it — mine right, theirs left) — never beside a
	     plate, so no plate pays a lane or a row for a numeral, and the clock is
	     **always drawn** (one quiet number per burst is not noise). -->
	<span class="msg-slot time-slot">
		{#if who}
			<!-- Who, in one row with when: the disc the speaker wears on every other
			     surface — her lyre for the box's own words, a person's mark otherwise
			     (`UserImg`, the same 16 the run head always drew). -->
			<span class="who">
				{#if box}
					<LyraMark size={16} />
				{:else if face?.user}
					<UserImg size={16} user={face.user} photo={face.photo} />
				{/if}
				<span>{who}</span>
			</span>
		{/if}
		{#if msg?.at && stated}
			<time class="at" datetime={at.datetime} title={at.title}>{said}</time>
		{/if}
	</span>
{/if}

<!-- **The reply bar** — **the first line of the message it answers**, never a
     row of its own above it: it stands *after* the message's own facts (the
     burst's clock, and the speaker's name where one is owed) and directly above
     the body, so a reply reads as part of what it precedes (the owner's ruling,
     2026-10-07: *as if it was a part of it, yes above but AFTER the clock if
     any clock is shown*). A message whose head owes nothing — a run's later
     message — draws no facts row, and the bar stands directly above the body.
     The words are `lib/reply.js`'s (`reply_of`/`reply_said`): a *reference,
     never a copy* (the owner's ruling: *the whole point IS the tap to jump*).
     The author's mark, the author's name and one line of the target, clamped by
     CSS (`.msg .reply-bar`, `index.scss`) — a long message is never trimmed to
     fit, the bar ellipsizes. A live bar is the tap target
     (`lib/jump.js::to_node`: a node key is a first-class address, and a key
     that is not drawn has its page asked for — the one caller that opens a
     window). A `gone` one says so in its own name (title/aria-label) and goes
     nowhere — **a failure is never silent**, and its mark is never a sentence
     in the flow. -->
{#if bar}
	{#if bar.tap}
		<button
			class="reply-bar"
			title={bar.said}
			aria-label={bar.said}
			on:click={() => to_node(bar.node, { open: open_window, expand })}
		>
			<span class="reply-author">
				{#if bar.box}
					<LyraMark size={13} />
				{:else if bar_face?.user}
					<UserImg size={13} user={bar_face.user} photo={bar_face.photo} />
				{/if}
				<span>{bar.author}</span>
			</span>
			<span class="preview">{bar.preview}</span>
		</button>
	{:else}
		<span class="reply-bar gone" title={bar.said} aria-label={bar.said} role="img">
			<span class="gone-mark" aria-hidden="true"><ActIcon id="reply" size={13} /></span>
		</span>
	{/if}
{/if}

<style>
	.msg-slot {
		display: inline-flex;
		align-items: center;
		/* **The who and the when, one row** (the owner's ask, 2026-09-28): the
		   speaker's face and name stand beside the burst's clock, so a room's run
		   head pays one line for two facts — which is also the gap between them. */
		gap: 0.35rem;
	}

	/* **Who said it** (`lib/rooms.js::person_name_owed`): quiet, the same size as
	   the clock beside it — a name is a fact about the message, not a title.
	   **The clock's own 0.7**, not the 0.55 it wore: on the white theme a name
	   and a face at 0.55 read thinner than the numeral standing a hair away,
	   which made the pair look like two weights of one fact (the owner's eye,
	   2026-10-03). One row, one quiet — the ink is what says the difference. */
	.who {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		font-size: 0.72rem;
		opacity: 0.7;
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
