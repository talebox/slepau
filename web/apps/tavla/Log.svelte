<script>
	/**
	 * **The log** — the transcript, and its threshold.
	 *
	 * One `<section class="log">`: the not-yet-arrived pulse, or the room's own
	 * greeting, or the drawn answer shapes while there is nothing to show; then
	 * the messages themselves, keyed by the box's node, and the error line. Who
	 * spoke and where a run owes a name is `lib/runs.js`; the pulse is
	 * `Wait.svelte`; the messages are the two drawings the App hands props to.
	 *
	 * **The day is said once** (the owner's ruling, 2026-09-28): a label row
	 * stands before each day's first message (`lib/time.js::day_labels`), and the
	 * same words stick to the log's top edge while a hand scrolls back — the same
	 * rule read for the message at the edge (`lib/sticky.js::edge_at`), retired
	 * five seconds after the last scroll. The messages under a label carry their
	 * clock time alone (`MsgSlot.svelte`).
	 *
	 * What is deliberately *not* here: the acts menu. One open message menu, held
	 * by the **node key** it was asked of, lives in `App.svelte` (`menu_key`),
	 * because a pending→saved settle rebuilds the `<article>` (`turns.rs` rekeys
	 * it) and state kept in the message would close the menu under the hand that
	 * opened it. The key, never the place: a window re-numbers the rows, and a
	 * place would then open the menu over a message nobody asked about.
	 *
	 * **What is drawn is `$drawn`** (`store/views.js`): the tail's own list while
	 * no window stands — the newest page the subscription asked for
	 * (`store/views.js::TAIL`), the same order and the same objects that answer
	 * carried — and the bounded slice around the anchor once one does
	 * (`docs/tavla.md` §3). This device may not hold the message above the drawn
	 * list (`$edges.before`), and that predecessor is handed to all three boundary
	 * rules — the run head, the day label and the burst clock — so a row the window
	 * did not earn wears no name, no day and no clock it did not earn
	 * (`lib/time.js::day_labels`, `lib/runs.js::time_marks`).
	 *
	 * **The window's own edges are drawn.** `$edges.has_before` stands a row above
	 * the first message, asking the box for the page above it; `$edges.has_after` —
	 * the drawn list does not hold the tail — stands a pill at the bottom that goes
	 * back to the newest (`store/views.js::close_window`), and that pill is also
	 * where the turn in flight is announced while the reader is parked: `$busy` is
	 * read off the view, never off the DOM (`store/views.js::busy`), so Stop answers
	 * with the pending message off-page.
	 */
	import { onDestroy } from "svelte"
	import { autoscroll, hold_place, resume_place } from "./lib/autoscroll.js"
	import { is_run_head, time_marks } from "./lib/runs.js"
	import { arrival, step_of } from "./lib/long.js"
	import { key_of } from "./lib/selection.js"
	import { jumping } from "./lib/jump.js"
	import { and_names, mention_hint } from "./lib/rooms.js"
	import { STICKY_MS, dated, edge_at } from "./lib/sticky.js"
	import { day_label, day_labels } from "./lib/time.js"
	import {
		anchor, assistant_name, busy, close_window, current_id, drawn, edges, error, in_room,
		open_window, room, stop, transcript,
	} from "./store.js"
	import AssistantMessage from "./AssistantMessage.svelte"
	import UserMessage from "./UserMessage.svelte"
	import Wait from "./Wait.svelte"

	/** Which message's acts are open, by the **node key** it was asked of
	 *  (`App.svelte`). A key, never a place in the log: a windowed log re-numbers
	 *  its rows. */
	export let menu_key = null
	/** Which answers have their work opened, by node key — the same key-held
	 *  state, for the same reason (`App.svelte`). */
	export let work_keys = new Set()
	/** A tap on a strip: open that answer's ledger, or put it away. Named by the
	 *  answer's node key. */
	export let on_work = () => {}
	/** **How far each message's body is opened**, by node key — the same key-held
	 *  state the menu and the ledger have, for the same reason
	 *  (`App.svelte::long_steps`, `lib/long.js`). A step count, and the rule that
	 *  reads it is the module's own (`lib/long.js::step_of`): a row asks about its
	 *  own key, and 0 is the fold. */
	export let long_steps = new Map()
	/** **Is the conversation on screen hers alone?** — you and the box, nobody else,
	 *  and the same of a draft with nobody named yet (`lib/rooms.js::her_chat`, the
	 *  App's own fact). Handed straight down to every row: **in such a conversation the
	 *  fold stands down** (`lib/long.js::clampable`'s `hers`, `Clamp.svelte`), because
	 *  the log is the conversation being read and not a many-voiced room skimmed. A
	 *  room of people and a 1:1 with a person are not it, and fold as they always did. */
	export let hers = false
	/** A tap on a row's fold (`Clamp.svelte`'s `Show more`): the App steps that row's
	 *  key up one, and the log lands the act (below). Named by the node key. */
	export let on_more = () => {}
	/** **The jump's own expander** (`lib/jump.js::to_node`), handed straight down to
	 *  the rows and on to the reply bar (`App.svelte::expand_node`): a landing opens
	 *  the body of the message it lands on. */
	export let on_expand = null
	/** The picked keys of selection mode, or null (`App.svelte`). */
	export let selecting = null
	/** The message whose own editor is open, by its key (`App.svelte`). */
	export let editing_key = null

	/** A hand asked for a message's acts, at a point (`App.svelte`): the key of
	 *  the message it was asked of, and where the menu should stand. */
	export let on_acts = () => {}
	/** A tap in selection mode picked this key (`App.svelte`). */
	export let on_pick = () => {}
	/** The editor closed (`App.svelte`). */
	export let on_edit_end = () => {}

	/** The log's own scroll container: the sticky reads its scroll and its
	 *  top edge off this element (`bind:this`, below). */
	let log_el = null

	/**
	 * **Where the day labels stand** (`lib/time.js::day_labels`): one before
	 * each day's first message, keyed by the node key the log draws that message
	 * under. A message the device still owes has no `at` of its own yet — it was
	 * said *now*, and 1970 would be a lie `day_labels` cannot tell from an old one.
	 *
	 * The drawn list is a window (`store/views.js::edges`), so `day_labels` is told
	 * what stands above it: a first row whose day the message above already said
	 * wears no second label, and a boundary nobody can read (`$edges.before` names a
	 * key this device does not hold) states nothing at all.
	 */
	$: day_of = new Map(
		day_labels(
			$drawn.map((msg) => msg.at || Math.floor(Date.now() / 1000)),
			new Date(),
			undefined,
			$edges.before
		).map((d) => [key_of($drawn[d.i]), d.text])
	)

	/**
	 * **Which messages state a time** (`lib/runs.js::time_marks`): one clock
	 * describes a whole *burst* — one voice's stretch of messages under a minute
	 * apart — and only the burst's head states it, above its own plate. A message
	 * inside a burst says nothing; its hover still carries its instant and
	 * relative phrase (`MsgSlot.svelte`). The marks are the drawn messages' node
	 * keys, the one address a row has through a re-slice. The predecessor is handed
	 * in for the same reason `day_labels` gets it: a window's first row states a
	 * clock only where its own burst really opens there.
	 */
	$: marks = new Set(
		time_marks($drawn, new Date(), $edges.before).map((m) => key_of($drawn[m.i]))
	)

	/** **The message above the drawn list** (`store/views.js::edges`,
	 *  `lib/messages.js::predecessor`): what the drawer of the first row needs to know
	 *  whether its run really starts there. The tail is a page too, so this is often
	 *  the box's own neighbour — a message this device holds, never one it guessed —
	 *  and `null` is what stands above when nothing readable does: the run head is
	 *  drawn then, because **a name over a run that continues is redundant, a run
	 *  with no name at all is missing one.** */
	$: before_msg = $edges.before?.message ?? null

	/** How many frames a re-sliced log is given to draw before the reader's place
	 *  is given up on: the slice is merged before the store answers, so what is
	 *  waited for is Svelte's own flush and layout — a frame or two, never a
	 *  second (`lib/jump.js::DRAW_FRAMES`, the jump's own number for the same
	 *  waiting). */
	const PLACE_FRAMES = 8

	/** One drawn frame later — the browser has laid out by then, so what a rule
	 *  reads is the new drawing. */
	const next_frame = () => new Promise((go) => requestAnimationFrame(() => go()))

	/**
	 * **The page above** — the log's own "earlier" (`$edges.has_before`): the drawn
	 * list does not start the read, so the message above its first row stands outside
	 * it — the box sends that neighbour with the answer (`view.rs::Window`), and the
	 * boundary rules read it, never draw it. The ask is an **`around` on that first
	 * key** (`store/views.js::open_window` → `open_around`, the same door a reply's
	 * jump uses), because the box centres the page it answers — so the answer reaches
	 * *above* the window, and merging it is what makes the drawn slice slide up.
	 *
	 * **The reader's place is kept by hand.** The slice re-centres on the row that
	 * was at its top, so that row must not move under the eye: it is held before the
	 * ask and put back once the new slice has drawn (`lib/autoscroll.js::hold_place`
	 * / `resume_place` — `overflow-anchor: none` in `index.scss` is deliberate, so
	 * nothing else will). A refused ask says so where this app says failures
	 * (`store/errors.js::fail`) and the log stays where it was.
	 */
	async function earlier() {
		// The anchor must be a **keyed** row: the live edge (a pending answer's
		// placeholder, a ghost) stands at the end of the list, but the ask is a node
		// key and the box answers a sentence for anything it does not draw.
		const key = $drawn.find((m) => m.node)?.node
		if (!key || !log_el) return
		const held = hold_place(log_el, key)
		if (await open_window(key)) await place_held(held)
	}

	/** Put the held row back where the eye left it, over a frame or a few while the
	 *  new slice is still being drawn; and reset the sticky's own baseline, so the
	 *  next scroll a hand makes is measured from where the log now stands. */
	async function place_held(held) {
		if (!held || !log_el) return
		for (let i = 0; i <= PLACE_FRAMES; i++) {
			if (resume_place(log_el, held)) {
				last_top = log_el.scrollTop
				return
			}
			await next_frame()
		}
	}

	/**
	 * **A tap on a row's fold** (`Clamp.svelte`'s `Show more`) — the clamp's own act,
	 * and the log's own to land: the App sets the key to **the step the clamp asked
	 * for** (`App.svelte::more_long` — one up, or one further where that would leave
	 * only a sliver, `lib/long.js::next_step`), and **the row the eye is on stands
	 * where it stood**.
	 *
	 * A fold is a layout change under the eye exactly as a prepend is — the body a
	 * row opens moves every row below it — so it is held by the machinery the page
	 * above the eye already uses (`lib/autoscroll.js::hold_place` / `resume_place`,
	 * the same two calls `earlier` makes): the row is read before the fold, the fold
	 * is given **one frame** to be drawn, and the log's scroll is put back where that
	 * row stands. Where the fold grew the row from its own top edge down — which is
	 * where a body grows — the held row's place in the log's content did not move,
	 * and the write is the scroll the log is already on: the same statement, and the
	 * same arithmetic (`lib/autoscroll.js::park_shift`: the scroll grows by exactly
	 * the height that landed above a held row, and by nothing where the growth landed
	 * below it). **Every step lands this way** — the hold only asks that the row the
	 * eye is on stayed put, whether the body doubled by a screenful or by a page.
	 *
	 * What only a browser can confirm: the frame the growth really lands in (one
	 * frame is the flush Svelte draws on, and the layout a read forces after it), and
	 * that a reader who was near the tail is not carried off by the ease the growth
	 * arms (`lib/autoscroll.js::kick`) — that one is the log's own following, and a
	 * fold does not end it by itself.
	 */
	async function more_long(key, step) {
		const held = log_el ? hold_place(log_el, key) : null
		on_more(key, step)
		await next_frame()
		await place_held(held)
	}

	/**
	 * **Back to the newest** — the way out of a window (`store/views.js::close_window`):
	 * forget the address, and the log is the tail answer again, which the
	 * subscription has kept whole all along. The log lands at its bottom on its
	 * own (`lib/autoscroll.js`'s parked state, left the moment `$anchor` falls back
	 * to null), so the next look is the live edge — the pending answer and all.
	 */
	function newest() {
		close_window()
		next_frame().then(() => {
			if (log_el) last_top = log_el.scrollTop
		})
	}

	/** The sticky's words while it stands, and whether it stands. Raised by a
	 *  scroll back, retired `STICKY_MS` after the last scroll (`on_scroll`). */
	let sticky_text = null
	let sticky_on = false
	let sticky_timer = null
	/** The log's scrollTop when the last scroll was read: a scroll *back* is one
	 *  that moves it up — the autoscroll's own drift to the tail is not a hand
	 *  scrolling back, and must not raise the label over a fresh log. */
	let last_top = -1
	/** Which chat the state here belongs to; a switch starts clean. */
	let held_id = null

	/** **The row this device watched arrive** (`lib/long.js::arrival`) — the node key
	 *  of the log's newest row, while it is the row that was drawn as it landed: the
	 *  answer that streamed in front of the eye, the long message just sent coming
	 *  back saved. **A row the reader watched land is never cut under the eye that
	 *  watched it** (`lib/long.js::clampable`, `Clamp.svelte`); it folds like any
	 *  other the moment a newer row is at the tail.
	 *
	 * It is held here, and not in the App with `long_steps` and the open menus, on
	 * purpose: those are key-held so a settle and a re-slice **cannot** drop them,
	 * and this mark must drop on both — it is a fact about the drawing, read off
	 * `$drawn` on every draw (`watch_tail`). */
	let arrived = null
	/** The row the drawn list's tail was a moment ago — the one fact
	 *  (`lib/long.js::arrival`) needs to see a row that was still being written
	 *  become itself. `null` for a log this component has not drawn yet. */
	let tail_seen = null
	$: watch_tail($drawn)

	/** One draw of the log, and the arrival mark's own rule: the tail now against the
	 *  tail a moment ago (`lib/long.js::arrival`).
	 *
	 *  **A reactive statement, never a lifecycle hook**: Svelte answers every `$:` of
	 *  a component before it updates that component's markup, so the mark and the rows
	 *  are one drawing — a row is never let go for a frame and capped the next, nor
	 *  capped for a frame and let go (the flicker `Clamp.svelte` must not have). */
	function watch_tail(list) {
		const tail = list.length ? list[list.length - 1] : null
		arrived = arrival(tail_seen, tail, arrived)
		tail_seen = tail
	}

	$: if ($current_id !== held_id) {
		held_id = $current_id
		sticky_on = false
		sticky_text = null
		last_top = -1
		clearTimeout(sticky_timer)
		// Another chat's log is not the row this one watched land: the mark is the
		// drawing's, and a switch starts it clean (`lib/long.js::arrival`).
		arrived = null
		tail_seen = null
	}

	/**
	 * A scroll of the log: the sticky's words are the day of the message at the
	 * top edge (`edge_at` — the same rule the label rows stand by; each message
	 * carries its own `at` in its `<article>`'s `data-at`), and the timer
	 * restarts, so the label is retired `STICKY_MS` after the last scroll.
	 *
	 * **Only a hand raises it.** A fresh log autoscrolls to its tail, and a label
	 * nobody asked for would be the first thing on screen; and a scroll the app
	 * made itself is no hand either — a jump scrolls the log onto its target and a
	 * window opening can clamp `scrollTop` under the reader the same way, both
	 * within the beat `lib/jump.js::to_node` marks on the log (`jumping`). Inside
	 * that beat the words are still read and `last_top` still follows, so the next
	 * scroll a hand really makes is measured from where the log landed.
	 *
	 * And the day is said once, so the sticky stands down while its own row is on
	 * screen — it stands in for the label that scrolled off, never as a second
	 * copy. **Only dated rows are the edge** (`lib/sticky.js::dated`): the error
	 * line below is `.msg` and no message at all, and a message the device still
	 * owes is one said *now* — neither can stand for a day the reader is looking at.
	 */
	function on_scroll() {
		if (!log_el) return
		const top = log_el.scrollTop
		const jumped = jumping(log_el)
		const edge = log_el.getBoundingClientRect().top
		const boxes = dated(
			[...log_el.querySelectorAll(".msg")].map((el) => {
				const r = el.getBoundingClientRect()
				return { bottom: r.bottom, at: Number(el.dataset.at || 0) }
			})
		)
		const at = edge_at(boxes, edge)
		sticky_text = at ? day_label(at) : null
		const stood = sticky_text !== null && [...log_el.querySelectorAll(".day-label")].some(
			(el) =>
				el.getBoundingClientRect().bottom > edge + 1 &&
				(el.textContent || "").trim() === sticky_text
		)
		if (stood) sticky_on = false
		else if (!jumped && top < last_top) sticky_on = true
		last_top = top
		clearTimeout(sticky_timer)
		sticky_timer = setTimeout(() => (sticky_on = false), STICKY_MS)
	}

	/** The one timer the sticky owns: a chat switch clears it (above) and an
	 *  unmount takes it with it. */
	onDestroy(() => clearTimeout(sticky_timer))
</script>

		<section
			class="log"
			bind:this={log_el}
			on:scroll={on_scroll}
			use:autoscroll={{ busy: $busy, id: $current_id, parked: $anchor !== null }}
		>
			<!-- **The sticky day label** (the owner's ruling): the day of the
			     message the top edge cuts, standing while a hand scrolls back and
			     retired five seconds after the last scroll. `aria-hidden`: the
			     label rows in the flow already say the day; this is the same words
			     read again while they are out of sight. -->
			<div class="day-sticky" class:on={sticky_on} aria-hidden="true">
				{#if sticky_text}<span>{sticky_text}</span>{/if}
			</div>

			<!-- **The read starts above this window** (`$edges.has_before`): the
			     drawn list is bounded, so the message over its first row stands outside
			     it — the box sends that neighbour with the answer (`view.rs::Window`),
			     and a day label, a clock or a name there would be a boundary row the
			     window did not earn. The ask is the box's own page around the first
			     drawn key (`earlier`), and the row the eye was on is put back where it
			     stood (`lib/autoscroll.js::resume_place`) because the slice re-centres on
			     it. -->
			{#if $edges.has_before}
				<button class="earlier" on:click={earlier}>Earlier messages</button>
			{/if}

			{#if !$drawn.length}
				{#if $current_id && !$transcript}
					<!-- A chat is open and its view has not arrived: the ask is out
					     (or the box can't be reached) — the same pulse the drawer
					     shows, not a sentence (`docs/ui/plan.md` §The chat's own
					     silence). A new chat has no view to wait for — `$current_id`
					     null falls through to the empty state below. -->
					<div class="empty">
						<Wait />
					</div>
				{:else}
					<div class="empty">
						<!-- **The only words are the conversation's** (`docs/ui/plan.md`
						     §The chat's own silence): a brand-new chat is what the box
						     can answer, drawn — a picture, a chart, a weather tile — and
						     not a sentence saying so. A room is people first; it keeps
						     its greeting, and it is a room's own sentence, not a
						     standing explanation of machinery. -->
						{#if $in_room}
							<h2>Say something to {and_names($room.others)}</h2>
							{#if $room.assistant && mention_hint($assistant_name)}
								<p>{mention_hint($assistant_name)}</p>
							{/if}
						{:else}
							<div class="answer-shapes" aria-hidden="true">
								<svg viewBox="0 0 24 24">
									<rect x="2.5" y="4.5" width="19" height="15" rx="2" />
									<circle cx="8.2" cy="9.6" r="1.7" />
									<path d="M4.5 17.5l4-5 3 3.2 4-5.4 4.5 7.2" />
								</svg>
								<svg viewBox="0 0 24 24">
									<path d="M3.5 19.5h17" />
									<rect x="5.5" y="13.5" width="3" height="6" rx="1" />
									<rect x="10.5" y="10" width="3" height="9.5" rx="1" />
									<rect x="15.5" y="6" width="3" height="13.5" rx="1" />
								</svg>
								<svg viewBox="0 0 24 24">
									<circle cx="8" cy="8" r="2.7" />
									<path
										d="M8 2.5v1.4M8 12.1v1.4M2.5 8h1.4M12.1 8h1.4M4.1 4.1l1 1M10.9 10.9l1 1M11.9 4.1l-1 1M5.1 10.9l-1 1"
									/>
									<path
										d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"
										stroke-width="2.1"
										transform="translate(7.6 8.2) scale(0.66)"
									/>
								</svg>
							</div>
						{/if}
					</div>
				{/if}
			{/if}

			<!-- Keyed by the box's node — and the **pending's key is a placeholder,
			     not a promise** (`turns.rs`): a save through a writer rekeys the
			     answer to its content-derived spelling, so a settle *does* rebuild the
			     `<article>` — which is why the states that must outlive it (the acts
			     menu, an opened ledger) are the App's, **by node key**. A ghost has
			     no node yet, and there may be several owed at once (a room offline), so
			     each stands under the id it will be retried by (`lib/sync.js`). A drop
			     is the other edge of the same key: the box moves the tail onto a branch
			     keeping every node key it had (`conversation/tree.rs`), so a message
			     after the dropped one is never re-mounted — which is why `.msg` wears
			     no entry animation (index.scss).

			     **The node is the message's durable address, and the address is in
			     the DOM**: the element this `{#each}` renders for a message (its own
			     `<article>`, `UserMessage.svelte` / `AssistantMessage.svelte`) carries
			     the key as `data-node`, and `lib/jump.js::to_node` queries *that* — a
			     key, never `data-at` or the loop's `i`, because a key survives a
			     re-slice of the list (a settle, a drop, a window) and an index does not.
			     It is `lib/selection.js::key_of` — the log's one spelling of a row's
			     address — that names it here and in every prop below. -->
			{#each $drawn as msg, i (key_of(msg))}
				{@const key = key_of(msg)}
				<!-- Where a day's first message is, the day stands above it — once
				     per day, before the first of its messages, cut at the calendar's
				     own midnights (`day_of`, `lib/time.js::day_labels`). -->
				{#if day_of.has(key)}
					<div class="day-label">{day_of.get(key)}</div>
				{/if}
				{#if msg.role === "user"}
					<UserMessage
						{msg}
						run_head={is_run_head($drawn, i, before_msg)}
						stated={marks.has(key)}
						menu_open={menu_key === key}
						on_acts={(at) => on_acts(key, at)}
						picking={selecting !== null}
						picked={selecting?.includes(key) ?? false}
						on_pick={() => on_pick(key)}
						ask_edit={editing_key === key}
						on_edit_end={on_edit_end}
						long_step={step_of(long_steps, key)}
						on_more={(step) => more_long(key, step)}
						arrived={arrived}
						{hers}
						on_expand={on_expand}
					/>
				{:else}
					<AssistantMessage
						{msg}
						run_head={is_run_head($drawn, i, before_msg)}
						stated={marks.has(key)}
						menu_open={menu_key === key}
						work_open={work_keys.has(key)}
						on_work={() => on_work(key)}
						on_acts={(at) => on_acts(key, at)}
						picking={selecting !== null}
						picked={selecting?.includes(key) ?? false}
						on_pick={() => on_pick(key)}
						long_step={step_of(long_steps, key)}
						on_more={(step) => more_long(key, step)}
						arrived={arrived}
						{hers}
						on_expand={on_expand}
					/>
				{/if}
			{/each}

			{#if $error}
				<article class="msg"><div class="bubble error">{$error}</div></article>
			{/if}

			<!-- **Back to the newest** (`$edges.has_after`): the drawn list does not hold
			     the tail — a window stands around an address, and the newest messages are
			     below it. The pill is the way out (`newest` → `close_window`), and while a
			     turn is running it is also where the answer being written is announced:
			     `$busy` is read off the view, not off the DOM, so the words and **Stop**
			     both answer with the pending message off-page. The pill is last in the
			     flow and sticks to the pane's own bottom edge (index.scss), so it costs
			     the log no room and no row moves for it. -->
			{#if $edges.has_after}
				<div class="edge">
					<button class="newest" on:click={newest}>
						{$busy ? $assistant_name + " is answering…" : "Newest messages"}
					</button>
					{#if $busy}
						<button class="stop" on:click={stop}>Stop</button>
					{/if}
				</div>
			{/if}
		</section>
