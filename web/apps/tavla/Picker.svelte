<script>
	/**
	 * Who is in this chat (`docs/tavla.md` §0/§9 step 4): the household's
	 * roster with faces — auth's own list (`GET /auth/fed`'s `members`;
	 * **nothing new is stored**, the roster was always auth's) — and the box,
	 * which is a member like any other.
	 *
	 * **One list, one mode: the ticks**, and it edits **the room you are in**
	 * (the owner's ruling: the picker has no fresh mode — a chat with a person
	 * begins at their row in the drawer, and a group is a chat you are in that
	 * you add people to from its own header). A row picks a member and one
	 * button at the foot confirms it — "Save", which is the room on screen. It
	 * opens where the drawer's list is — the search's own place, one list and
	 * one answer — and every act on it names its items, a surface a person
	 * deliberately opened (`docs/ui/plan.md` §The chat's own silence).
	 */
	import UserImg from "@comps/UserImg.svelte"

	import LyraMark from "./LyraMark.svelte"

	import { PICKER_HEAD, same_names } from "./lib/rooms.js"

	/** `{state, list}` — auth's roster, with the photos it holds. */
	export let people = { state: "idle", list: [] }
	/** You: never a row here — you are in every room of yours, and the picker
	 *  is not how you leave one. */
	export let me = ""
	/** The others in the room, as they stand. */
	export let picked = []
	/** The name the box answers to, for the row and the one sentence. */
	export let assistant = ""
	/** Whether the box is in the room as it stands. */
	export let assistant_in = true
	export let busy = false
	/** A pick, as it is being made: the App's chat behind the panel is the room
	 *  being built (`Sidebar.svelte`'s `on_tick` → the pickup), so a tick shows
	 *  up where the room will be. */
	export let on_tick = undefined
	export let on_confirm = undefined
	export let on_close = undefined

	let chosen = [...picked]
	/** **The room on screen keeps the box as it stands** (`assistant_in`), and
	 *  the ticks choose from there: the panel edits the room you are in, and
	 *  the box is its member like any other (`docs/tavla.md` §1) — in, she
	 *  answers when named; out, the room is people only. */
	let kept = assistant_in

	const toggle = (user) => {
		chosen = chosen.includes(user)
			? chosen.filter((name) => name !== user)
			: [...chosen, user]
		on_tick?.(chosen, kept)
	}

	// **`chosen.includes(...)` is written out in the markup, never reached through
	// a helper.** `has(person.user)` reads better and is a *bug*: Svelte's
	// compiler tracks the variables an expression names, and a closure's body is
	// not one of them — the row's ✓ and its shade were guarded on `others` alone,
	// so clicking a name changed the state and repainted nothing at all. A call
	// through a function is invisible reactivity; the list itself has to be said.

	$: others = (people.list || []).filter((p) => p?.user && p.user !== me)
	/** Nothing to do: a room already exactly this one is the room you are in —
	 *  the same people, and the box in it as she stands. */
	$: idle = same_names(chosen, picked) && kept === assistant_in
	// **The panel says nothing of its own.** Whatever a room owes you in words
	// — its people, and whether the box answers when named — is the room's own
	// empty state, standing in the chat beside the panel (`Log.svelte`); a hint
	// here said it a second time, twice over, on one screen.
</script>

<div class="picker">
	<div class="head">
		<h2>{PICKER_HEAD}</h2>
		<button class="close" title="Close" aria-label="Close" on:click={on_close}>✕</button>
	</div>

	<div class="people">
		{#each others as person (person.user)}
			<button
				class="person"
				class:chosen={chosen.includes(person.user)}
				aria-pressed={chosen.includes(person.user)}
				on:click={() => toggle(person.user)}
			>
				<UserImg size={22} user={person.user} photo={person.photo} />
				<span class="name">{person.user}</span>
				{#if chosen.includes(person.user)}<span class="tick">✓</span>{/if}
			</button>
		{:else}
			<!-- An empty roster says nothing (`docs/ui/plan.md` §The chat's own
			     silence); a failed one never is silent. You are never a row
			     here — you are in every room of yours, and the picker is not how
			     you leave one. -->
			{#if people.state === "failed"}
				<p class="conv-empty">Couldn't load people just now.</p>
			{/if}
		{/each}
		{#if assistant}
			<!-- The box is a member like any other (`docs/tavla.md` §1): in, it
			     answers when named; out, the room is people only. One row, no
			     explanation — the room itself says how she is reached
			     (`Log.svelte`, its empty state's own sentence). -->
			<button
				class="person"
				class:chosen={kept}
				aria-pressed={kept}
				on:click={() => {
					kept = !kept
					on_tick?.(chosen, kept)
				}}
			>
				<LyraMark size={22} />
				<span class="name">{assistant}</span>
				{#if kept}<span class="tick">✓</span>{/if}
			</button>
		{/if}
	</div>

	<button class="confirm" disabled={busy || idle} on:click={() => on_confirm?.(chosen, kept)}>
		Save
	</button>
</div>

<style>
	.picker {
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

	.people {
		display: flex;
		flex-direction: column;
		gap: 0.1rem;
	}

	/* A row is a face and a name; a tap picks it, and the tick and the shade
	   say so. */
	.person {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		width: 100%;
		box-sizing: border-box;
		margin: 0;
		padding: 0.3rem 0.5rem;
		font: inherit;
		font-size: 0.85rem;
		text-align: left;
		color: inherit;
		background: transparent;
		border: none;
		border-radius: 0.3rem;
		cursor: pointer;
		opacity: 0.75;
	}

	.person:hover {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	.person.chosen {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	.person .name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.person .tick {
		color: #d0a34c;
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
