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
	 * What is deliberately *not* here: the acts menu. One open message menu by
	 * its place in the log lives in `App.svelte`, because a pending→saved settle
	 * rebuilds the `<article>` (`turns.rs` rekeys it) and state kept in the
	 * message would close the menu under the hand that opened it.
	 */
	import { autoscroll } from "./lib/autoscroll.js"
	import { is_run_head } from "./lib/runs.js"
	import { key_of } from "./lib/selection.js"
	import { and_names, mention_hint } from "./lib/rooms.js"
	import {
		assistant_name, busy, current_id, error, in_room, messages, room, transcript,
	} from "./store.js"
	import AssistantMessage from "./AssistantMessage.svelte"
	import UserMessage from "./UserMessage.svelte"
	import Wait from "./Wait.svelte"

	/** Which message's acts are open, by its place in the log (`App.svelte`). */
	export let menu_at = null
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
</script>

		<section class="log" use:autoscroll={{ busy: $busy, id: $current_id }}>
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

			<!-- Keyed by the box's node — pending carries the node its save will
			     have, so the DOM survives the pending→saved swap. A ghost has no node
			     yet, and there may be several owed at once (a room offline), so each
			     stands under the id it will be retried by (`lib/sync.js`). A drop is
			     the other edge of the same key: the box moves the tail onto a branch
			     keeping every node key it had (`conversation/tree.rs`), so a message
			     after the dropped one is never re-mounted — which is why `.msg` wears
			     no entry animation (index.scss). -->
			{#each $messages as msg, i (msg.node ?? msg.client_id ?? "ghost")}
				{#if msg.role === "user"}
					<UserMessage
						{msg}
						run_head={is_run_head($messages, i)}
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
						menu_open={menu_at === i}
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
