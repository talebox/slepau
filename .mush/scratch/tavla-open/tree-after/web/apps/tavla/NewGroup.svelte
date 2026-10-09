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
	 * Small on purpose: the roster's ticks, the head's question (`Select
	 * members`), the room's own name where you have one, and the confirm that
	 * wears the door's own name (`New group chat`) — the act, said where it is
	 * done. **The name is the box's to read** (the owner's ruling, 2026-09-28:
	 * typed here, minted there): it rides the first send with the people
	 * (`store/room.js::hold_room` → `store/turns.js`), so a name is set once, at
	 * the birth, and never needs a second request after it. **She is not picked
	 * here** (the owner's ruling, 2026-09-28: *Lyra shouldn't appear on the group
	 * chat creation* — her place is asked on the room's own settings screen, as
	 * the checkmark that says whether she answers there), and **a group is born
	 * without her** (the owner's ruling: a group started here is the people's —
	 * `docs/tavla.md` §0's place for her is the settings screen's checkmark, and
	 * a chat that opens with her already answering is one she was never asked
	 * into). The same is true of a pair, which `start_room` also starts with her
	 * out. A group is two people besides you or more
	 * (`lib/rooms.js::group_ready`), so the confirm waits for the second name.
	 *
	 * **The way out is not here** (the same ruling): the ✕ at this panel's top
	 * was a reach up the screen on a phone, so the drawer's own floor row — the
	 * one that opened this picker — keeps standing there, reading
	 * `lib/rooms.js::EXIT_GROUP` (`Sidebar.svelte` draws it, in the slot and the
	 * shape the door wore). */
	import { group_ready, NEW_GROUP, SELECT_MEMBERS } from "./lib/rooms.js"
	import Members from "./Members.svelte"

	/** `{state, list}` — auth's roster, with the photos it holds. */
	export let people = { state: "idle", list: [] }
	/** You: never a row here. */
	export let me = ""
	/** The name the box answers to, for the row and the tick. */
	export let assistant = ""
	/** The ticks, confirmed: the people. Nothing is saved until the first send
	 *  carries the room, so there is no request to wait for — the only thing
	 *  that can hold the confirm back is the second name. */
	export let on_start = undefined

	/** The room's own name, as typed. Optional, and nothing here reads it but
	 *  the confirm: empty is a room named after its first words, exactly as
	 *  every group was before this field (`docs/tavla.md` §1). */
	let name_text = ""

	let chosen = []
	/** **She is not in a group this flow starts** (the owner's ruling): the
	 *  room is the people's, and whether she answers in it is the checkmark on
	 *  the room's own settings screen (`ChatSettings.svelte`) — a tick that
	 *  stands where the room's other facts stand, not one this picker makes on
	 *  the way in. `false` is sent, never left out: the box's birth default is
	 *  *in* (`ends::born_room`'s `assistant.unwrap_or(true)`). */
	const kept = false
</script>

<div class="new-group">
	<div class="head">
		<h2>{SELECT_MEMBERS}</h2>
	</div>

	<!-- No `box`: her row is not this flow's business (`Members.svelte`). -->
	<Members {people} {me} {assistant} box={false} bind:chosen />

	<!-- **The room's own name, if you have one for it** — last, just above the
	     act it belongs to, and optional: the box reads it where it mints the
	     room (`slepau/tavla/src/ends.rs::born_title`), with the people the
	     first send carries, through the same `clean_title` a rename goes
	     through. Left alone, the group is named after the first thing said in
	     it, which is how every group was named before this field. -->
	<input
		class="name"
		type="text"
		maxlength="80"
		autocomplete="off"
		placeholder="Group name"
		bind:value={name_text}
	/>

	<button
		class="confirm"
		disabled={!group_ready(chosen)}
		on:click={() => on_start?.(chosen, kept, name_text)}
	>
		{NEW_GROUP}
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
		margin: 0 0.4rem;
	}

	.head h2 {
		flex: 1;
		margin: 0;
		font-size: 0.85rem;
		font-weight: 600;
		opacity: 0.85;
	}

	/* **The name field** (`ChatSettings.svelte`'s own field, one size down):
	   the house's quiet plate — a fill carries the shape, the border stays
	   quiet until the cursor is in it — so the picker's one field reads as the
	   room's, not as something to press. Focus is the island's own hue
	   (`--focus-edge`, `index.scss`), the same edge the settings screen's field
	   and the drawer's search turn. */
	.name {
		box-sizing: border-box;
		margin: 0.2rem 0.4rem 0;
		padding: 0.35rem 0.55rem;
		font: inherit;
		font-size: 0.85rem;
		color: inherit;
		background: var(--background-body, #202b38);
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		outline: none;
	}

	.name:focus {
		border-color: var(--focus-edge);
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
