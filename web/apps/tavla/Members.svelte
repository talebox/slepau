<script>
	/**
	 * **The people a room can be made of, as ticks** — the household's roster
	 * with faces (auth's own list, `GET /auth/fed`'s `members`; nothing new is
	 * stored), and the box, which is a member like any other.
	 *
	 * One list serves the two surfaces that *pick* people: the chat's settings
	 * screen (`ChatSettings.svelte`, the room you are in, edited) and the
	 * drawer's `New group chat` picker (`NewGroup.svelte`, a group started by
	 * picking). Each owns what its confirm does; this file owns the rows, the
	 * ticks, and the one Svelte trap that lives here. A **pair** is neither
	 * surface: its people are not a list (`lib/rooms.js::pair`), so the chat's
	 * settings screen asks the box's place on its own and never comes here.
	 *
	 * **`chosen.includes(...)` is written out in the markup, never reached
	 * through a helper.** `has(person)` reads better and is a *bug*: Svelte's
	 * compiler tracks the variables an expression names, and a closure's body
	 * is not one of them — the row's ✓ and its shade were guarded on `people`
	 * alone, so clicking a name changed the state and repainted nothing at
	 * all. A call through a function is invisible reactivity; the list itself
	 * has to be said. (`Picker.svelte` kept this lesson before this file;
	 * `settings.test.js` still holds it.)
	 */
	import UserImg from "@comps/UserImg.svelte"

	import LyraMark from "./LyraMark.svelte"

	import { face_of, roster_of } from "./lib/rooms.js"

	/** `{state, list}` — auth's roster, with the photos it holds. */
	export let people = { state: "idle", list: [] }
	/** You: never a row here — you are in every room of yours, and neither
	 *  surface is how you leave one. */
	export let me = ""
	/** The room's own members, as they stand: the roster's people first, and
	 *  any name it does not know after its own (`roster_of`) — a roster that
	 *  has not answered must not hide the people you are with. */
	export let members = []
	/** The names ticked, as they stand (`bind:chosen`). */
	export let chosen = []
	/** Is the box in the room? (`bind:kept`.) In, it answers when named; out,
	 *  the room is people only (`docs/tavla.md` §0/§1). Irrelevant where
	 *  `box` is false: no row, nothing to keep. */
	export let kept = true
	/** **Is the box a row here at all?** (the owner's ruling, 2026-09-28: *Lyra
	 *  shouldn't appear on the group chat creation* — a group is started by
	 *  picking *people*, and her place is asked afterwards, on the room's own
	 *  settings screen, as the checkmark that says whether she answers there).
	 *  The drawer's `New group chat` picker passes `box={false}`; the group's
	 *  settings screen leaves it true and draws her row. A pair's screen draws
	 *  none of this at all — its people are not a list (`lib/rooms.js::pair`),
	 *  so `ChatSettings.svelte` asks her place itself. */
	export let box = true
	/** The name the box answers to. Empty: no name, no row — a box nobody can
	 *  name cannot be put in a room. */
	export let assistant = ""

	const toggle = (name) => {
		chosen = chosen.includes(name)
			? chosen.filter((other) => other !== name)
			: [...chosen, name]
	}
</script>

<div class="people">
	{#each roster_of(people.list, members, me) as user (user)}
		<button
			class="person"
			class:chosen={chosen.includes(user)}
			aria-pressed={chosen.includes(user)}
			on:click={() => toggle(user)}
		>
			<UserImg size={22} user={user} photo={face_of(user, people.list).photo} />
			<span class="name">{user}</span>
			{#if chosen.includes(user)}<span class="tick">✓</span>{/if}
		</button>
	{:else}
		<!-- An empty roster says nothing (`docs/ui/plan.md` §The chat's own
		     silence); a failed one never is silent. You are never a row
		     here. -->
		{#if people.state === "failed"}
			<p class="roster-said">Couldn't load people just now.</p>
		{/if}
	{/each}
	{#if assistant && box}
		<!-- The box is a member like any other (`docs/tavla.md` §1). One row,
		     no explanation — the room itself says how she is reached
		     (`Log.svelte`, its empty state's own sentence). -->
		<button
			class="person"
			class:chosen={kept}
			aria-pressed={kept}
			on:click={() => (kept = !kept)}
		>
			<LyraMark size={22} />
			<span class="name">{assistant}</span>
			{#if kept}<span class="tick">✓</span>{/if}
		</button>
	{/if}
</div>

<style>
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

	/* **A ticked row is lit** (`--selection` is the theme's own, so the mark is
	   the island's hue like every other lit thing; `color-mix` keeps it a shade
	   in either theme — the body/alt pair is near-white on a light page, where a
	   flat fill read as no shade at all). */
	.person.chosen {
		opacity: 1;
		background: color-mix(in oklab, var(--selection, #d0a34c) 14%, transparent);
	}

	.person .name {
		/* **The name takes its own width and the tick follows it**: a name's row
		   is read, not stretched — `flex: 1` pushed the ✓ to the row's outer edge,
		   a mile from the name on a wide screen and under the parked gear's
		   crescent on a phone's full-bleed row. */
		flex: 0 1 auto;
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.person .tick {
		margin-left: 0.05rem;
		color: #d0a34c;
	}

	.roster-said {
		margin: 0.3rem 0.5rem;
		font-size: 0.8rem;
		color: #e0605c;
	}
</style>
