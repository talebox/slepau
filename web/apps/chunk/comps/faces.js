/**
 * **Whose note a card's corner names** — the owner's own face, and none when
 * the owner is you. Pure, so the card's one glance has a cell without a
 * browser.
 *
 * A note card's corner says exactly one thing (the owner's ruling,
 * 2026-10-06): *whose note is this*. It is the **owner's face** — the person
 * who wrote the note — and **nothing when that person is you**, because a
 * face equal to your own on every card in your own well names nobody. It is a
 * **glance**, not the list: everyone a note is shared with, with their rings
 * and levels, is `ChunkDetails.svelte`'s own panel (`UserPhotos.svelte`), one
 * tap away, and that is where a list belongs. `public` is not a person and is
 * none of this: a note shared with everyone wears the stack's own mark beside
 * the one face (`common/comps/public.js`).
 */

/** The owner's face alone, in the shape the card hands `FaceStack.svelte`
 *  (`[{user, photo?}]`), and none when the owner is you or the row names no
 *  owner — a row without an `owner` names nobody. The `photo` is the box's
 *  (`user_data.get_photos`, `store.js`), filled in by the card. */
export function owner_face(owner, me) {
	return owner && owner !== me ? [{ user: owner }] : []
}
