<script>
	/**
	 * Who is in this chat (`docs/tavla.md` §0/§3): a person is their face —
	 * auth's photo, or the mark their name draws (`UserImg`, the same disc
	 * every other room shows them as) — and the box is not a person: she wears
	 * the lyre she is named for (`LyraMark`), her name beside it. The header is
	 * the room's home for it: the names say who is here, the faces say it at a
	 * glance, and the one small button beside them opens the picker that
	 * changes it.
	 *
	 * **A one-to-one carries no chips** — you and the box need no introduction,
	 * and `docs/tavla.md` §1's special case is every other chat. What stays
	 * there is the `+`: the assistant's own chat becomes a room the same way
	 * any other does.
	 */
	import UserImg from "@comps/UserImg.svelte"

	import LyraMark from "./LyraMark.svelte"

	/** `[{user, photo?}]` — the room's people besides you. */
	export let faces = []
	/** Who is in it, said out loud — empty when the header's own line already
	 *  is those people (`lib/rooms.js`, `named_room`). */
	export let names = ""
	/** The name the box answers to. Empty: no name, no face — an empty disc
	 *  is not a face, and a box nobody can name has nothing to draw. */
	export let assistant = ""
	/** Is the box in the room (§0): out, its face is not drawn and the room
	 *  does not promise it answers. */
	export let assistant_in = true
	export let disabled = false
	export let on_add = undefined

	/** Beyond this many, the row says how many more: a header is one line. */
	const MOST = 4
	$: shown = faces.slice(0, MOST)
	$: rest = faces.length - shown.length
	$: in_room = faces.length > 0
	$: box_in = assistant && assistant_in
</script>

<span class="chips">
	{#if in_room}
		<span
			class="faces"
			title={[...faces.map((f) => f.user), ...(box_in ? [assistant] : [])].join(", ")}
		>
			{#each shown as face (face.user)}
				<UserImg size={18} user={face.user} photo={face.photo} />
			{/each}
			{#if rest > 0}<span class="rest">+{rest}</span>{/if}
			{#if box_in}<LyraMark size={18} />{/if}
		</span>
		{#if names}<span class="who">{names}</span>{/if}
	{/if}
	<button class="add" title="Who's in this chat" aria-label="Who's in this chat" {disabled} on:click={on_add}>+</button>
</span>

<style>
	.chips {
		display: flex;
		flex: 0 1 auto;
		/* **The faces and the `+` are not what yields** — the title is (it
		   ellipsises: `App.svelte`'s own `h1` rule, `min-width: 0` + `text-overflow`).
		   `min-width: 0` let this row shrink below its own contents instead, and the
		   two non-shrinkable children ran out under the effort mark beside them: at
		   390 the `+` was visible and unclickable, its centre owned by the mark's
		   own `<i>`. `min-content` is exactly the row's cost — the faces, the `+`,
		   the gaps — so everything the header cannot give up stays, and the name
		   gives. */
		min-width: min-content;
		align-items: center;
		gap: 0.35rem;
	}

	.faces {
		display: flex;
		flex: 0 0 auto;
		align-items: center;
		gap: 0.1rem;
	}

	/* Overlapped a little: a row of faces reads as one room, not a list —
	   the lyre is a face here too, so it takes the same step and ring. */
	.faces :global(.photo),
	.faces :global(.lyra-mark) {
		margin-left: -0.35rem;
		box-shadow: 0 0 0 1px var(--background-alt, #1a242f);
	}

	.faces :global(.photo:first-child),
	.faces :global(.lyra-mark:first-child) {
		margin-left: 0;
	}

	.rest {
		margin-left: 0.15rem;
		font-size: 0.72rem;
		opacity: 0.6;
	}

	/* The names, quietly — the header's own line is the room's name, and this
	   is who is in it (the mark truncates before it crowds the title). */
	.who {
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		font-size: 0.72rem;
		opacity: 0.55;
	}

	.add {
		flex: 0 0 auto;
		margin: 0;
		padding: 0 0.3rem;
		font: inherit;
		font-size: 0.9rem;
		line-height: 1.1rem;
		color: inherit;
		background: transparent;
		border: 1px solid var(--border, #526980);
		border-radius: 0.3rem;
		cursor: pointer;
		opacity: 0.55;
	}

	.add:hover:not(:disabled) {
		opacity: 1;
	}
</style>
