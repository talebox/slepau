<script>
	/**
	 * Who is in this chat (`docs/tavla.md` §0/§3): a person is their face —
	 * auth's photo, or the mark their name draws (`UserImg`, the same disc
	 * every other room shows them as) — and the box is not a person: she wears
	 * the lyre she is named for (`LyraMark`), her name beside it. The header is
	 * the room's home for it: the names say who is here, the faces say it at a
	 * glance.
	 *
	 * **The chips are a mark, not a door** (the owner's ruling, 2026-09-28): the
	 * small `+` that used to stand beside them is gone from every chat — in the
	 * box's own chat it never made sense, and in any chat the room's own
	 * settings screen is where its people are changed (`Settings` in the
	 * header's `⋯` menu, `ChatSettings.svelte`). A one-to-one still carries no
	 * chips: you and another person need no introduction.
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
</span>

<style>
	.chips {
		display: flex;
		flex: 0 1 auto;
		/* **The faces are not what yields** — the title is (it ellipsises:
		   `App.svelte`'s own `h1` rule, `min-width: 0` + `text-overflow`).
		   `min-width: 0` let this row shrink below its own contents instead, and
		   the non-shrinkable children ran out under the effort mark beside them:
		   at 390 the faces were visible and unreadable, their centre owned by the
		   mark's own `<i>`. `min-content` is exactly the row's cost — the faces,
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
	   is who is in it. It stands on a **desk**; a phone keeps the marks alone,
	   the way the drawer's own switcher does. */
	.who {
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		font-size: 0.72rem;
		opacity: 0.55;
	}

	/* **On a phone the chips are marks alone** (the same bargain as
	   `Switcher.svelte`'s: a thumb gets shapes, a desk gets the words): the
	   names line is what crowded the title out of a 390px header — the chips'
	   `min-width: min-content` counts a nowrap line whole, so no shrink factor
	   could reach it, and the title (the name a person reads) was left with
	   36px at 390 and 7px at 360, beside a full `bob and milo` the faces
	   already say at a glance. The marks still never yield.

	   A **narrow desk** keeps them: width decides nothing here, and there the
	   title yields to the marks, as it always has. */
	@media (pointer: coarse) {
		.who {
			display: none;
		}
	}
</style>
