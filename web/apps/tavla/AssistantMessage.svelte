<script>
	import { onDestroy } from "svelte"
	import { in_room, assistant_name, room } from "./store.js"
	import { box_name_owed } from "./lib/rooms.js"
	import { render_md_blocks, tail_code } from "./lib/markdown.js"
	import { open_pictures } from "./lib/open_pictures.js"
	import { create_reveal } from "./lib/reveal.js"
	import { inline_charts } from "./lib/inline_charts.js"
	import { inline_sizes } from "./lib/inline_sizes.js"
	import { media_html } from "@utils/media_html"
	import Player from "@comps/Player.svelte"
	import { chart_ids_of } from "./lib/work.js"
	import { copy_code } from "./lib/copy_code.js"
	import MediaBand from "./MediaBand.svelte"
	import GutterAct from "./GutterAct.svelte"
	import MsgSlot from "./MsgSlot.svelte"
	import Work from "./Work.svelte"
	import Clamp from "./Clamp.svelte"
	import { acts_of, stamp_said } from "./lib/acts.js"
	import { press } from "./lib/press.js"
	/** **Her own hue** (`@utils/identity::box_hue_of($assistant_name)`): where she is
	 *  one of a room's voices her plate is the pane's plate with her hue mixed in
	 *  (`index.scss`), and it is the box's own band of the wheel (240–300,
	 *  `BOX_HUES`) — **the range her own 1:1 panes are painted from too**, and the
	 *  one range no person's or room's hue can land in. */
	import { box_hue_of } from "@utils/identity"
	export let msg
	/** Is this the head of the speaker's run — the one place in a room where the
	 *  name is owed? (`lib/runs.js`'s `is_run_head`.) */
	export let run_head = false
	/** **Does this message state its time?** Only a burst's head does
	 *  (`lib/runs.js::time_marks`) — the clock stands above the message, and a
	 *  message inside a burst draws none. */
	export let stated = true
	/** Is this message's menu open? `App.svelte` holds it, by the message's
	 *  place in the log — the one state that has to outlive a settle. */
	export let menu_open = false
	/** …and this is told the anchor it was asked from: `on_acts({x, y})`. */
	export let on_acts = () => {}
	/** **Is her work opened?** The same place-held state, for the same reason
	 *  (`Work.svelte`). */
	export let work_open = false
	export let on_work = () => {}
	/** Selection mode (`lib/selection.js`): the header's own surface — a tap
	 *  picks the box's answer, exactly as it picks a person's words. */
	export let picking = false
	export let picked = false
	export let on_pick = () => {}
	/** **How far her answer's body is opened** — a step count by node key, the fold
	 *  at 0 (`App.svelte::long_steps`, `lib/long.js`) — so a settle, a re-slice or a
	 *  window cannot fold a row the reader opened. */
	export let long_step = 0
	/** A tap on this answer's fold (`Clamp.svelte`'s `Show more`): the App steps this
	 *  row's key up one. */
	export let on_more = () => {}
	/** **Is this the row this device watched arrive?** — the node key the log's tail
	 *  became while it was still being written (`Log.svelte::arrived`,
	 *  `lib/long.js::arrival`): her answer, drawn whole as it streamed, **stays whole
	 *  once it settles**. The reader is on its end; capping it the moment it lands is
	 *  the snap the owner found. It folds once a newer row is at the tail. */
	export let arrived = null
	/** **Is this conversation hers alone?** — you and the box, nobody else, and the
	 *  same of a draft with nobody named yet (`lib/rooms.js::her_chat`): the log is the
	 *  conversation being read, not a room skimmed, so **the fold stands down and her
	 *  answer is drawn whole** (`lib/long.js::clampable`'s `hers`, `Clamp.svelte`). */
	export let hers = false
	/** **The jump's own expander**, handed on to the reply bar's target
	 *  (`MsgSlot.svelte` → `lib/jump.js::to_node`): a landing opens the row it lands
	 *  on, because a clamped stub is no landing. */
	export let on_expand = null

	/** What the box's own answer can be asked for (`lib/acts.js`): behind the
	 *  gutter `⋯` and the right-click — Copy, Retry, Delete. */
	$: items = acts_of(msg, { in_room: $in_room, mine: false })
	/** **The records her own calls drew as charts** (`lib/work.js::chart_ids_of`):
	 *  the chat inlines a chart's SVG so it follows the page's theme, and the call
	 *  that drew it is the one witness that can say which pictures are drawings —
	 *  a record cannot be asked what it is. */
	$: charts = chart_ids_of(msg)
	$: press_params = { picking, on_menu: on_acts, on_pick }

	// ── The letter reveal (lib/reveal.js) ────────────────────────────
	// The answer's own text is the one part that grows on screen: her thinking
	// and her calls ride the strip now (`Work.svelte`), drawn whole as they
	// arrive, so the sweep is the words' alone. Its states land ~4/s (the box's
	// throttle, docs/tavla_sync.md); between two of them the new tail is
	// revealed a few characters a frame, never past what came. Decoration only:
	// a new part starts its own sweep, and the saved message (no longer
	// pending) renders its parts as they are.
	const reveal = create_reveal()
	/** `${index}:${kind}` of the part being revealed, or null. */
	let live_key = null
	/** Its revealed prefix. */
	let shown = ""
	let raf = null
	/** **A frame that throws is a bad frame, not the end of the letter** —
	 *  `Machine.svelte:433`'s shape on a one-shot: the work in a `try`, the next
	 *  frame owed by the `finally` while the reveal is still moving, and the burn
	 *  said with its stack and then throttled. A dead sweep is her answer cut
	 *  mid-word; the next state retries it. */
	let burnt = 0
	let said = -Infinity
	const BURN_QUIET_MS = 5000

	function frame() {
		raf = null
		let more = false
		try {
			const now = performance.now()
			shown = reveal.shown(now)
			more = !reveal.settled(now)
			burnt = 0
		} catch (e) {
			const now = performance.now()
			if (now - said >= BURN_QUIET_MS) {
				said = now
				console.error(`the letter reveal's frame threw (${++burnt} in a row); the next state retries`, e)
			} else burnt++
		} finally {
			if (more) raf = requestAnimationFrame(frame)
		}
	}

	$: parts = msg.parts || []
	/** **Is her name owed here?** (`lib/rooms.js::box_name_owed`): a room's run
	 *  head, where more than one voice speaks — in her own chat nobody else does,
	 *  so its words need no name. The same gate the name always had; only *where*
	 *  it is drawn changed (`MsgSlot`, in the clock's row, under her lyre). */
	$: owes_name = run_head && box_name_owed($room.others) && !!($assistant_name || msg.name)
	$: live = msg.pending && parts.length ? parts[parts.length - 1] : null
	$: live_key_next = live && live.kind === "text" ? `${parts.length - 1}:${live.kind}` : null
	/** **The fence being written, if that is what is being written** (`tail_code`).
	 *  A code block is the one block the sweep must not hand back to the renderer
	 *  every frame, and the one it must not show whole per state either: so it is
	 *  **drawn** below — a `<pre><code>` whose text is the reveal's own — and this is
	 *  what it is drawn from. */
	$: fence = live_key_next ? tail_code(live.text || "") : null
	$: {
		if (live_key_next !== live_key) {
			live_key = live_key_next
			// A new part: its text arrived between two states, sweep it in.
			reveal.snap("")
		}
		if (live_key_next) {
			const now = performance.now()
			// **A fence is swept on its own text**, not on the message's: the drawn
			// block shows the code, so the code is what the reveal measures — and the
			// code's content is a prefix of itself between states (`tail_code`).
			reveal.feed(fence ? fence.text : live.text || "", now)
			shown = reveal.shown(now)
			if (!reveal.settled(now) && !raf) raf = requestAnimationFrame(frame)
		}
	}
	/** The part's text as the *renderer* is given it: the whole state while a fence
	 *  is being written (the drawn block takes `shown` instead, and the blocks above
	 *  it are unchanged from state to state — so a frame re-injects nothing). */
	$: shown_parts = live_key_next
		? [...parts.slice(0, -1), { ...live, text: fence ? live.text : shown, fence }]
		: parts
	/** The parts this component draws itself: her words. Her thinking and her
	 *  calls are one line at the head (`Work.svelte`) — a call is not a second
	 *  kind of event, it is her doing something before she answers.
	 *
	 *  **A part with no words draws nothing** (the send end's own rule,
	 *  `lib/attach.js::sendable`: *a box of spaces sends nothing*). The box
	 *  writes `"\n\n"` between a thought and a call, and the part for it claims a
	 *  `.bubble` whose only content is padding — the empty olive plate the owner
	 *  found under her name while she worked (2026-10-04). The trim is the same
	 *  one the view makes (`view::has_words`, `turns.rs::push_text`) said at the
	 *  frame: the letter reveal sweeps the *prefix* of the part, so `"\n\n"`
	 *  arrives on its own for a few frames even where the part has words after
	 *  it. */
	$: words = shown_parts.filter((p) => p.kind === "text" && p.text.trim())

	onDestroy(() => {
		if (raf) cancelAnimationFrame(raf)
	})
</script>

<!-- **She is a voice in a room, and her own document in her own chat.** A
     conversation with people in it (`store/room.js::in_room`, members > 1) is
     where more than one voice speaks, so her answer wears the same plate
     anybody's does (`index.scss`); her 1:1 keeps the full-width document, where
     her prose *is* the message. Her own hue rides the article for the same rule
     a person's does (`UserMessage.svelte`): the plate mixes in the hue her own
     disc would draw. -->
<article
	class="msg assistant"
	class:participant={$in_room}
	class:run-head={run_head}
	class:picking
	class:picked
	data-at={msg.at ?? ""}
	data-node={msg.node ?? ""}
	style={$assistant_name ? `--mark-h:${box_hue_of($assistant_name)}` : null}
	use:press={press_params}
	use:open_pictures
>
	<!-- **The answer's own facts, one row** (the owner's ask, 2026-09-28: *fold the
	     clock on the left side so it sits on the same row as the thinking and lyra's
	     icon*): who said it where a name is owed, when it was said, and her work's
	     strip — one line (`MsgSlot`), under which the opened ledger wraps onto a
	     line of its own (`index.scss`, `.msg .head`).

	     **Who said it — and when, in one row** (`docs/tavla.md` §0): the box's words
	     are attributed like anybody's — once per run, so two turns in a row do not
	     say it twice — but only where a name is the one thing that tells two
	     speakers apart (`lib/rooms.js::box_name_owed`): in the box's own chat
	     nobody else speaks, so its words need no name. The name is **the name the
	     box answers to** (`$assistant_name`, `assistant.name`): the view's own
	     `name` is the model's (the row the `thinking` binding asks,
	     "household-big"), and a room that
	     showed one name in the header, another on the settings screen and a third
	     in the mention hint would be three boxes, not one. Where the name is owed
	     it stands **in the clock's own row** (the owner's ask, 2026-09-28), under
	     her own dim lyre (`MsgSlot`'s `box`), so a room's run head pays one line
	     for two facts. -->
	<div class="head">
		<MsgSlot {msg} {stated} box={true} who={owes_name ? $assistant_name || msg.name : ""} expand={on_expand} />

		<!-- **Her work, as one line** (the owner's ask, 2026-09-28: *reasoning should
		     be shown only when asked/clicked/tapped*, and a call is *just the model
		     doing stuff before giving you a final answer*): the strip and, on a tap,
		     the ledger — her thinking and every call, in the order she made them.
		     Tapped open while she is still thinking, the newest thought follows her
		     (the owner's ask, 2026-10-04). Where the name row above already wears her
		     lyre, the strip's own mark is the state's alone, so one turn does not say
		     her name twice. -->
		<Work msg={msg} mark={!owes_name} open={work_open} on_toggle={on_work} />
	</div>

	{#if words.length}
		<!-- **One answer is one plate** (the owner's ruling, 2026-10-03): a turn
		     that says something, calls a tool and then answers is *one* message,
		     so its parts are wrapped rather than each plated — two plates for one
		     turn would read as two messages. The wrapped parts stay exactly as they
		     were: each one keeps its own `use:inline_charts`/`copy_code` divs and
		     re-injects only its own blocks. In her own chat
		     the plate paints nothing (`index.scss`: the document look, full
		     width, no cap) — it is a voice's plate only where she is a voice.

		     The wrapper is **not** a `.bubble`: the parts are the bubbles, and a
		     second one would make every reading of `.msg .bubble` count her answer
		     twice (the message's own words are `.msg .bubble`'s — the pixel lane
		     lists them so, `web/e2e/pixels/tavla.mjs`). -->
		<div class="plate">
			<!-- **The fold wraps her words and nothing else** (`Clamp.svelte`,
			     `lib/long.js`): her thinking and her calls are the strip above (a tap's
			     own ledger, capped and scrolled where it stands), and the pictures are
			     the band below — what folds is the prose, by the drawn height.

			     **The wrapper is not a `.bubble`** either, and it draws no plate: the
			     parts stay the plate's colour and the parts' own selectors stay true. -->
			<Clamp msg={msg} arrived={arrived} step={long_step} on_more={on_more} {hers}>
				{#each words as part}
					<!-- Her words — before a call, after it, or the answer itself — are the
					     answer's own prose and stand in the flow (`docs/tavla.md` §0): what she
					     says between two calls is not work, it is her talking to you.
					     Keyed by where the block starts: a finished block keeps its DOM
					     (an inlined chart, a copy button) while the text grows; only the
					     block whose html changed is re-injected. -->
					<div class="bubble md" use:inline_charts={charts} use:inline_sizes use:copy_code use:media_html={Player}>
						{#each render_md_blocks(part) as block (block.key)}
							{#if part.fence && block.key === part.fence.at}
								<!-- **The fence being written, drawn and not injected**: its text child is
								     the reveal's own prefix of the code, so a frame is a text node — the
								     `<pre>` is never thrown away, the code keeps its place and its own
								     horizontal scroll, and the copy button is not rebuilt with it. -->
								<pre><code class={part.fence.lang ? `language-${part.fence.lang}` : null}>{shown}</code></pre>
							{:else}
								{@html block.html}
							{/if}
						{/each}
					</div>
				{/each}
			</Clamp>
			<!-- **The mark hugs the plate** — the answer's own block (`index.scss`):
			     in a room the plate hugs the left and the mark goes outside its top
			     right, 10px out, on the side that faces the middle of the conversation;
			     in her own 1:1 the plate is the row's whole width, so the mark keeps
			     the row's own corner instead (nothing stands beside a full-width
			     column). -->
			<GutterAct
				{items}
				open={menu_open}
				say={stamp_said(msg, { in_room: $in_room, mine: false })}
				{on_acts}
			/>
		</div>
	{:else}
		<!-- **No plate at all** — her answer with no words is her ledger of calls
		     (`.head` alone, `Work.svelte`), and an answer carrying only files is the
		     band below, which runs the column's whole width as her prose does
		     (`MediaBand.svelte`): neither gives the mark a lane to stand in, so it
		     keeps the row's own corner (`index.scss`). Either way the mark is drawn:
		     an answer that can be acted on says so. -->
		<GutterAct
			{items}
			open={menu_open}
			say={stamp_said(msg, { in_room: $in_room, mine: false })}
			{on_acts}
		/>
	{/if}

	{#if msg.attachments?.length}
		<!-- The box attaches nothing to its own words, but a branch or another
		     writer can (`conversation/view.rs`): they are part of what it said,
		     drawn the transcript's way — a picture is a picture here too. -->
		<MediaBand files={msg.attachments} />
	{/if}

	{#if msg.stopped}
		<div class="stopped-note">■ stopped</div>
	{/if}

	{#if msg.detached}
		<!-- The messages above were moved to a new branch when something was
		     deleted; the tool results shown here stayed on the old one (they ride
		     this answer's own work now, `Work.svelte`). -->
		<div class="detached-note" title="These tool results live on the branch this conversation left behind.">
			⚠ the tool results above are no longer in the model's context
		</div>
	{/if}
</article>
