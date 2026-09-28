<script>
	/**
	 * **The People tab's floor: `New group chat`** (the owner's words) — the
	 * drawer's own small door, in the same slot as her new-thread row at the
	 * Lyra tab's foot (`lib/rooms.js`'s `NEW_GROUP` and `lyra_rows`).
	 *
	 * **A group is started by picking people**, which is not the same act as
	 * editing a room you are already in: this flow picks the people and the
	 * box's place, and its confirm *starts* the room — nothing is saved until
	 * the first send carries it (`store/room.js::start_room`, `hold_room`). The
	 * room you are in, and its settings, are elsewhere (`ChatSettings.svelte`).
	 *
	 * Small on purpose: the roster's ticks, her one tick, and `Start`. A group
	 * is two people besides you or more (`lib/rooms.js::group_ready`), so the
	 * confirm waits for the second name; her place starts **in** (the fold's
	 * own default for a room the box's rows do not know, `assistant_in`) and
	 * one tap says no.
	 */
	import { group_ready, NEW_GROUP } from "./lib/rooms.js"
	import Members from "./Members.svelte"

	/** `{state, list}` — auth's roster, with the photos it holds. */
	export let people = { state: "idle", list: [] }
	/** You: never a row here. */
	export let me = ""
	/** The name the box answers to, for the row and the tick. */
	export let assistant = ""
	/** The ticks, confirmed: the people, and whether the box is in. Nothing is
	 *  saved until the first send carries the room, so there is no request to
	 *  wait for — the only thing that can hold `Start` back is the second name. */
	export let on_start = undefined
	export let on_close = undefined

	let chosen = []
	let kept = true
</script>

<div class="new-group">
	<div class="head">
		<h2>{NEW_GROUP}</h2>
		<button class="close" title="Close" aria-label="Close" on:click={on_close}>✕</button>
	</div>

	<Members {people} {me} {assistant} bind:chosen bind:kept />

	<button class="confirm" disabled={!group_ready(chosen)} on:click={() => on_start?.(chosen, kept)}>
		Start
	</button>
</div>

<style>
	.new-group {
		display: flex;
		flex-direction: column;
		gap: 0.3rem;
		padding: 0.2rem 0.1rem;
	}

	.head {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		margin: 0 0.4rem;
	}

	.head h2 {
		flex: 1;
		margin: 0;
		font-size: 0.85rem;
		font-weight: 600;
		opacity: 0.85;
	}

	.close {
		margin: 0;
		padding: 0 0.35rem;
		font: inherit;
		font-size: 0.8rem;
		color: inherit;
		background: transparent;
		border: 1px solid var(--border, #526980);
		border-radius: 0.3rem;
		cursor: pointer;
		opacity: 0.6;
	}

	.close:hover {
		opacity: 1;
	}

	.confirm {
		margin: 0.3rem 0.4rem 0;
		padding: 0.4rem 0.8rem;
		font: inherit;
		font-size: 0.85rem;
		color: inherit;
		background: transparent;
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		cursor: pointer;
		opacity: 0.9;
	}

	.confirm:hover:not(:disabled) {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	.confirm:disabled {
		opacity: 0.4;
		cursor: default;
	}
</style>
