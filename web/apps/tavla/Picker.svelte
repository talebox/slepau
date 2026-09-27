<script>
	/**
	 * Who you can talk to, and who is in this chat (`docs/tavla.md` §0/§9 step
	 * 4): the household's roster with faces — auth's own list (`GET /auth/fed`'s
	 * `members`; **nothing new is stored**, the roster was always auth's) — and
	 * the box, which is a member like any other.
	 *
	 * **One list, two modes, and the head says which** (`picker_head`). `doors`
	 * is the drawer's compose: every row is a conversation to *open* — the box
	 * first (a fresh thread with it, which is what the old `+ New chat` button
	 * did), then the roster (a person's one-to-one where one exists, a fresh
	 * draft where it does not), and `New group` last, which turns this same
	 * list into the ticks. `ticks` is the list that builds a room: rows tick
	 * and one button at the foot confirms it — "Start" for a chat the box has
	 * not got yet, "Save" for the room on screen.
	 *
	 * It opens where the drawer's list is — the search's own place, one list
	 * and one answer — whether a chat is being started or a room is edited, so
	 * the drawer itself stays a search box, one button and a list.
	 */
	import UserImg from "@comps/UserImg.svelte"

	import { mention_hint, picker_head, same_names } from "./lib/rooms.js"

	/** `"doors"` (a tap opens) or `"ticks"` (a tap picks) — the head says
	 *  which, so the two are never guessed at. */
	export let mode = "ticks"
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
	/** A chat the box has not got yet: this starts a room rather than adds to
	 *  one. */
	export let fresh = false
	export let busy = false
	export let on_confirm = undefined
	export let on_close = undefined
	/** Doors: a person's row was tapped — their name. */
	export let on_pick = undefined
	/** Doors: the box's own row was tapped. */
	export let on_pick_box = undefined
	/** Doors: `New group` was tapped — the ticks, for a room being started. */
	export let on_group = undefined

	let chosen = [...picked]
	let kept = assistant_in

	const toggle = (user) => {
		chosen = chosen.includes(user)
			? chosen.filter((name) => name !== user)
			: [...chosen, user]
	}

	// **`chosen.includes(...)` is written out in the markup, never reached through
	// a helper.** `has(person.user)` reads better and is a *bug*: Svelte's
	// compiler tracks the variables an expression names, and a closure's body is
	// not one of them — the row's ✓ and its shade were guarded on `others` alone,
	// so clicking a name changed the state and repainted nothing at all. A call
	// through a function is invisible reactivity; the list itself has to be said.

	$: others = (people.list || []).filter((p) => p?.user && p.user !== me)
	/** Nothing to do: a fresh chat with nobody picked and the box out is no room
	 *  at all, and a room already exactly this one is the room you are in. */
	$: idle = fresh
		? !chosen.length && kept
		: same_names(chosen, picked) && kept === assistant_in
	$: hint = kept ? mention_hint(assistant) : ""
</script>

<div class="picker">
	<div class="head">
		<h2>{picker_head(mode, fresh)}</h2>
		<button class="close" title="Close" aria-label="Close" on:click={on_close}>✕</button>
	</div>

	{#if mode === "doors"}
		<div class="people">
			{#if assistant}
				<!-- The box is a row like any other, and it stands first: a chat with
				     the box is the commonest door here, and not a different kind of
				     thing (`docs/tavla.md` §0). **The box is a place to work, many
				     threads** — this row starts a fresh one (App's `pick_box`); in a
				     room with people she is the member the ticks keep. -->
				<button class="door box" on:click={() => on_pick_box?.()}>
					<UserImg size={22} user={assistant} />
					<span class="name">{assistant}</span>
				</button>
			{/if}
			{#each others as person (person.user)}
				<button class="door" on:click={() => on_pick?.(person.user)}>
					<UserImg size={22} user={person.user} photo={person.photo} />
					<span class="name">{person.user}</span>
				</button>
			{:else}
				<!-- A roster that is empty says nothing — the panel is a list,
				     and an empty list is the shape of the answer. A roster that
				     *failed* is never silent (`docs/ui/plan.md` §The chat's own
				     silence): the sentence is the one thing a person needs.
				     (You are never a row here: you are in every room of yours.) -->
				{#if people.state === "failed"}
					<p class="conv-empty">Couldn't load people just now.</p>
				{/if}
			{/each}
			<!-- The one row that is not a conversation: it turns this list into
			     the ticks, where a room is put together. -->
			<button class="door group" on:click={() => on_group?.()}>
				<span class="mark" aria-hidden="true">+</span>
				<span class="name">New group</span>
			</button>
		</div>
	{:else}
		{#if hint}
			<p class="hint">{hint}</p>
		{/if}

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
				     explanation — the sentence above already says how to reach it. -->
				<button class="person" class:chosen={kept} aria-pressed={kept} on:click={() => (kept = !kept)}>
					<UserImg size={22} user={assistant} />
					<span class="name">{assistant}</span>
					{#if kept}<span class="tick">✓</span>{/if}
				</button>
			{/if}
		</div>

		<button class="confirm" disabled={busy || idle} on:click={() => on_confirm?.(chosen, kept)}>
			{fresh ? "Start" : "Save"}
		</button>
	{/if}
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

	.hint {
		margin: 0 0.4rem 0.2rem;
		font-size: 0.75rem;
		line-height: 1.35;
		opacity: 0.6;
	}

	.people {
		display: flex;
		flex-direction: column;
		gap: 0.1rem;
	}

	/* A row is a row in both modes — a face and a name; only what a tap does
	   with it differs, and the head is where that is said. */
	.person,
	.door {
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

	.person:hover,
	.door:hover {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	.person.chosen {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	.person .name,
	.door .name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.person .tick {
		color: #d0a34c;
	}

	/* `New group` is not a person: a plus in a disc where the faces are, so the
	   row reads as the one act on this list that makes a new list. */
	.door .mark {
		flex: 0 0 auto;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 22px;
		height: 22px;
		box-sizing: border-box;
		border: 1px solid var(--border, #526980);
		border-radius: 999px;
		font-size: 0.8rem;
		line-height: 1;
		opacity: 0.8;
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
