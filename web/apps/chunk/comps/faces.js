/**
 * **The people a note is shared with**, as a card's corner draws them — pure,
 * so the card's list has a cell without a browser.
 *
 * A note is not a room (`FaceStack.svelte` orders a room by whoever spoke
 * last); a card's people have **no speaker and no `last`**, so the order is
 * stable: by name, and a person the box has a photo of before one who wears
 * only the mark their name draws (`UserPhotos.svelte`'s own order, so a card
 * and the details page agree). The member whose device it is is never among
 * them, and neither is `public` — that is not a person but *everyone*, and it
 * wears the stack's own mark instead (`common/comps/public.js`).
 */

/** Every name a note is shared with or owned by, `public` and you out — a
 *  stable, name-sorted list. The owner is one of the people a note is with
 *  even when no `share:` line names them (`UserPhotos.svelte` adds them the
 *  same way). */
export function share_users(access, owner, me) {
	const seen = new Set()
	for (const entry of Array.isArray(access) ? access : []) {
		const user = entry?.user
		if (typeof user === "string" && user && user !== "public") seen.add(user)
	}
	if (owner) seen.add(owner)
	seen.delete(me)
	return [...seen].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0))
}

/** A face the box has a photo for stands before one it does not — the discs
 *  with a real face lead. Stable, so the name order `share_users` set stands
 *  within each group. */
export function photo_first(faces) {
	return [...faces].sort((a, b) => Number(!!b.photo) - Number(!!a.photo))
}
