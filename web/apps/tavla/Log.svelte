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
	 * What is deliberately *not* here: the acts menu. One open message menu by
	 * its place in the log lives in `App.svelte`, because a pending→saved settle
	 * rebuilds the `<article>` (`turns.rs` rekeys it) and state kept in the
	 * message would close the menu under the hand that opened it.
	 */
	import { onDestroy } from "svelte"
	import { autoscroll } from "./lib/autoscroll.js"
	import { is_run_head, time_marks } from "./lib/runs.js"
	import { key_of } from "./lib/selection.js"
	import { and_names, mention_hint } from "./lib/rooms.js"
	import { STICKY_MS, edge_at } from "./lib/sticky.js"
	import { day_label, day_labels } from "./lib/time.js"
	import {
		assistant_name, busy, current_id, error, in_room, messages, room, transcript,
	} from "./store.js"
	import AssistantMessage from "./AssistantMessage.svelte"
	import UserMessage from "./UserMessage.svelte"
	import Wait from "./Wait.svelte"

	/** Which message's acts are open, by its place in the log (`App.svelte`). */
	export let menu_at = null
	/** Which answers have their work opened, by place in the log — the same
	 *  place-held state, for the same reason (`App.svelte`). */
	export let work_at = new Set()
	/** A tap on a strip: open that answer's ledger, or put it away. */
	export let on_work = () => {}
	/** The picked keys of selection mode, or null (`App.svelte`). */
	export let selecting = null
	/** The message whose own editor is open, by its key (`App.svelte`). */
	export let editing_key = null

	/** A hand asked for a message's acts, at a point (`App.svelte`). */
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
	 * each day's first message, keyed by the message's place in the log. A
	 * message the device still owes has no `at` of its own yet — it was said
	 * *now*, and 1970 would be a lie `day_labels` cannot tell from an old one.
	 */
	$: day_of = new Map(
		day_labels($messages.map((msg) => msg.at || Math.floor(Date.now() / 1000))).map(
			(d) => [d.i, d.text]
		)
	)

	/**
	 * **Which messages state a time** (`lib/runs.js::time_marks`): one clock
	 * describes a whole *burst* — one voice's stretch of messages under a minute
	 * apart — and only the burst's head states it, above its own plate. A message
	 * inside a burst says nothing; its hover still carries its instant and
	 * relative phrase (`MsgSlot.svelte`).
	 */
	$: marks = new Set(time_marks($messages).map((m) => m.i))

	/** The sticky's words while it stands, and whether it stands. Raised by a
	 *  scroll back, retired `STICKY_MS` after the last scroll (`on_scroll`). */
	let sticky_text = null
	let sticky_on = false
	let sticky_timer = null
	/** The log's scrollTop when the last scroll was read: a scroll *back* is one
	 *  that moves it up — the autoscroll's own drift to the tail is not a hand
	 *  scrolling back, and must not raise the label over a fresh log. */
	let last_top = -1
	/** Which chat the state above belongs to; a switch starts clean. */
	let held_id = null

	$: if ($current_id !== held_id) {
		held_id = $current_id
		sticky_on = false
		sticky_text = null
		last_top = -1
		clearTimeout(sticky_timer)
	}

	/**
	 * A scroll of the log: the sticky's words are the day of the message at the
	 * top edge (`edge_at` — the same rule the label rows stand by; each message
	 * carries its own `at` in its `<article>`'s `data-at`), and the timer
	 * restarts, so the label is retired `STICKY_MS` after the last scroll.
	 *
	 * Only a scroll **back** raises it: a fresh log autoscrolls to its tail, and
	 * a label nobody asked for would be the first thing on screen. And the day
	 * is said once, so the sticky stands down while its own row is on screen —
	 * it stands in for the label that scrolled off, never as a second copy.
	 */
	function on_scroll() {
		if (!log_el) return
		const top = log_el.scrollTop
		const edge = log_el.getBoundingClientRect().top
		const boxes = [...log_el.querySelectorAll(".msg")].map((el) => {
			const r = el.getBoundingClientRect()
			return { bottom: r.bottom, at: Number(el.dataset.at || 0) }
		})
		const at = edge_at(boxes, edge)
		sticky_text = at ? day_label(at) : null
		const stood = sticky_text !== null && [...log_el.querySelectorAll(".day-label")].some(
			(el) =>
				el.getBoundingClientRect().bottom > edge + 1 &&
				(el.textContent || "").trim() === sticky_text
		)
		if (stood) sticky_on = false
		else if (top < last_top) sticky_on = true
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
			use:autoscroll={{ busy: $busy, id: $current_id }}
		>
			<!-- **The sticky day label** (the owner's ruling): the day of the
			     message the top edge cuts, standing while a hand scrolls back and
			     retired five seconds after the last scroll. `aria-hidden`: the
			     label rows in the flow already say the day; this is the same words
			     read again while they are out of sight. -->
			<div class="day-sticky" class:on={sticky_on} aria-hidden="true">
				{#if sticky_text}<span>{sticky_text}</span>{/if}
			</div>

			{#if !$messages.length}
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
			     menu, an opened ledger) are the App's, by place in the log. A ghost has
			     no node yet, and there may be several owed at once (a room offline), so
			     each stands under the id it will be retried by (`lib/sync.js`). A drop
			     is the other edge of the same key: the box moves the tail onto a branch
			     keeping every node key it had (`conversation/tree.rs`), so a message
			     after the dropped one is never re-mounted — which is why `.msg` wears
			     no entry animation (index.scss). -->
			{#each $messages as msg, i (msg.node ?? msg.client_id ?? "ghost")}
				<!-- Where a day's first message is, the day stands above it — once
				     per day, before the first of its messages, cut at the calendar's
				     own midnights (`day_of`, `lib/time.js::day_labels`). -->
				{#if day_of.has(i)}
					<div class="day-label">{day_of.get(i)}</div>
				{/if}
				{#if msg.role === "user"}
					<UserMessage
						{msg}
						run_head={is_run_head($messages, i)}
						stated={marks.has(i)}
						menu_open={menu_at === i}
						on_acts={(at) => on_acts(i, at)}
						picking={selecting !== null}
						picked={selecting?.includes(key_of(msg)) ?? false}
						on_pick={() => on_pick(key_of(msg))}
						ask_edit={editing_key === key_of(msg)}
						on_edit_end={on_edit_end}
					/>
				{:else}
					<AssistantMessage
						{msg}
						run_head={is_run_head($messages, i)}
						stated={marks.has(i)}
						menu_open={menu_at === i}
						work_open={work_at.has(i)}
						on_work={() => on_work(i)}
						on_acts={(at) => on_acts(i, at)}
						picking={selecting !== null}
						picked={selecting?.includes(key_of(msg)) ?? false}
						on_pick={() => on_pick(key_of(msg))}
					/>
				{/if}
			{/each}

			{#if $error}
				<article class="msg"><div class="bubble error">{$error}</div></article>
			{/if}
		</section>
