<script>
	/**
	 * **The people of a room, as a row of faces** — **every one of them**, not
	 * just the first (the owner's ask, 2026-09-28: *how can we make the icon on
	 * the left panel show that it's a group chat — actually show all the
	 * participants icons … in a way that won't read as too small or busy*). The
	 * discs stand at their own size and overlap, the way a row of faces reads as
	 * one room rather than a list; beyond **`most`** of them the row says how many
	 * more (`+2` — a numeral, which is data, `docs/ui/plan.md`): eighteen discs one
	 * per person in a 240px column is exactly the "too small and busy" the ask
	 * ruled out, and a face nobody can make out is not a face.
	 *
	 * **Whoever spoke last leads it** (the owner's ask, 2026-09-28: *order
	 * top/bottom by whoever messaged last*): the stack is ordered
	 * `common/comps/face_order.js::spoken_last` — newest first, the rest as the
	 * box has them — **before** the count, so the face of whoever just said
	 * something is always one of the ones drawn, and the front disc is the
	 * freshest voice. Tavla reads the rule back through `lib/rooms.js`, which
	 * re-exports it; a caller with no speaker (a note, `ChunkCard.svelte`) passes
	 * no `last` and the stack draws the list as given. The order **moves**:
	 * `animate:flip` slides a face to its new place when a message changes the
	 * order, and a stack with one person in it has nowhere to move. The z-order
	 * runs with it (the leading disc paints over the ones behind it), so the
	 * newest speaker is the whole face and the rest are seen beside it.
	 *
	 * **One component, three placements**: the chat header's own line
	 * (`Header.svelte`, `size={18}`), a drawer row's leading slot
	 * (`ConvRow.svelte`, the row's own 22px discs), and a note card's corner
	 * (`apps/chunk/comps/ChunkCard.svelte`, the owner's one face) — so a group
	 * reads the same at the top of the pane, on the left, and on the note
	 * itself. A note shared with `public` wears **one mark of its own**
	 * (`PublicMark.svelte`)
	 * that stands **in the row's own rhythm** (the owner's ask, 2026-10-06:
	 * *don't separate the public icon from the faces, it should be intertwined
	 * with them*): the same size family, the same overlap step, first — one
	 * place in the stack rather than a glyph parked beside it. It is still not
	 * a person: `public` is everyone, not one of the discs, so it stays
	 * outside `most` and never costs a face.
	 *
	 * **A mark, never a door**: no tap, no button — the row it stands in is the
	 * door, and a room's people are edited on its own settings screen
	 * (`ChatSettings.svelte`). Her lyre is never among them: the faces are the
	 * room's *people*, and the box is not a person in the room (`docs/tavla.md`
	 * §0) — she keeps her own mark, dim, in the header's right cluster.
	 */
	import { flip } from "svelte/animate"

	import UserImg from "./UserImg.svelte"
	import PublicMark from "./PublicMark.svelte"

	import { spoken_last } from "./face_order.js"
	import { public_sentence } from "./public.js"

	/** `[{user, photo?}]` — the room's people besides you, in the box's own
	 *  order (`lib/rooms.js::faces_of`, `others`), or a note's own steady list
	 *  (`apps/chunk/comps/faces.js`). */
	export let faces = []
	/** The newest message's own author (`Summary.last.author`, §3), or `""` where
	 *  there is no such word: whoever it names leads the stack
	 *  (`common/comps/face_order.js::spoken_last`). */
	export let last = ""
	/** The discs' own size: a header line's are 18, a drawer row's 22 — the size
	 *  a person's own row wears. */
	export let size = 22
	/** How many discs before the rest is a count: a drawer row's leading slot
	 *  holds three, the header's longer line one more, and a note card's corner
	 *  is the owner's one face, which passes no `most`
	 *  (`apps/chunk/comps/ChunkCard.svelte`). */
	export let most = 3
	/** **`public` is not a person** (`public.js`): where a note is shared with
	 *  the special user `public`, this is the level it holds and the stack wears
	 *  one mark of its own, first — a mark, never a generated disc for the name.
	 *  `""` draws none, which is every room. */
	export let public_access = ""

	/** The people, newest speaker first (`spoken_last`), and the count taken off
	 *  that order — never off the box's, so the freshest voice is always drawn. */
	$: order = spoken_last(faces, last)
	$: shown = order.slice(0, most)
	$: rest = order.length - shown.length
</script>

{#if order.length || public_access}
	<span class="faces" title={order.map((f) => f.user).join(", ")}>
		{#if public_access}
			<!-- **One mark for `public`, in the row** (the owner's ask,
			     2026-10-06): the note is shared with everyone, so the mark takes
			     the row's first place and its own sentence says what that means
			     for this note. It pulls under its right neighbour exactly as a
			     disc does, and its `z-index` puts it over the disc beside it the
			     way the lead face paints over the rest — one stack, not a glyph
			     with a gap. The discs beside it never wear a face named
			     `public`. -->
			<span
				class="mark"
				title={public_sentence(public_access)}
				style={`z-index:${shown.length + 1}`}
			>
				<PublicMark size={size} />
			</span>
		{/if}
		{#each shown as face, i (face.user)}
			<!-- One wrapper a disc: the overlap is a margin on it, and **the
			     el's own place** is what `animate:flip` slides when the order
			     changes (a message from somebody else). `z-index` counts down, so
			     the leading face — the newest speaker — paints last and paints
			     whole. -->
			<span
				class="face"
				animate:flip={{ duration: 220 }}
				style={`z-index:${shown.length - i}`}
			>
				<UserImg {size} user={face.user} photo={face.photo} />
			</span>
		{/each}
		{#if rest > 0}<span class="rest">+{rest}</span>{/if}
	</span>
{/if}

<style>
	.faces {
		display: flex;
		flex: 0 1 auto;
		/* **The faces are not what yields** — the words are (a row's title
		   ellipsises, `index.scss`'s own rule for it). `min-width: 0` let this row
		   shrink below its own contents instead, and the discs ran out under
		   whatever stood beside them; `min-content` is exactly the row's cost —
		   the discs and the gaps — so the people a room has stay legible and the
		   name gives.
		   **No `gap` between the discs**: they are pulled together by their own
		   margin, and a gap fought that pull — a 0.35rem gap against a 0.4rem
		   margin left the discs barely touching, which is the *loose* stack the
		   owner asked to tighten (*stack them a bit more*, 2026-09-28). The
		   count pays its own gap below. */
		align-items: center;
		min-width: min-content;
		/* **The discs' ranking is the stack's own business** (the owner,
		   2026-10-06: *I literally saw the face from the Well BEHIND the editor
		   show up inside the editor*). Each disc's `z-index` is a flex item's, so
		   it counts wherever the stack sits — and a room's own `most` can rank
		   its faces up to four (the header), so a face can paint over a screen
		   (`Edit.svelte`'s container is `z-index: 2`, `FieldEditor.svelte` is
		   `5`). A stacking
		   context here scopes those numbers to the row: the discs still paint
		   over each other in their order, and no card can outrank a screen added
		   after them. `isolation` over `position: relative; z-index: 0` because
		   it says *why* — the numbers are local, not a rank in the page. */
		isolation: isolate;
	}

	/* A disc and the `public` mark are the row's own places: each pulls 0.5rem
	   under its left neighbour, so a stack three deep still shows a face each
	   and the mark reads as one of them, not a glyph outside the rhythm. */
	.face,
	.mark {
		display: flex;
		flex: 0 0 auto;
		margin-left: -0.5rem;
	}

	/* The row's first place — the mark where the note is public, the lead face
	   otherwise — is the row's own start. */
	.faces > :first-child {
		margin-left: 0;
	}

	/* The ring a disc wears over the one behind it (the drawer's own ground
	   colour), so overlapped faces stay told apart. */
	.face :global(.photo) {
		box-shadow: 0 0 0 1px var(--background-alt, #1a242f);
	}

	/* How many more there are: a numeral, which is data — the discs say the
	   rest. */
	.rest {
		margin-left: 0.4rem;
		font-size: 0.72rem;
		opacity: 0.6;
	}
</style>
