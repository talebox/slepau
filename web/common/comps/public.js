/**
 * **`public` is not a person.** The two things the card's corner needs to
 * know about a note shared with the special user `public` (`share: public r`,
 * `apps/chunk/home.html`), held pure so the mark's sentence has a cell
 * without a browser and `FaceStack.svelte` can draw it wherever it stands.
 */

const RANK = { Read: 1, Write: 2, Admin: 3, Owner: 4 }

/**
 * The level `public` holds on a note, or `""` where it is not shared
 * publicly — and therefore `FaceStack.svelte` draws no public mark. A note's
 * `props.access` is the box's **expanded** list (`share: public w` reads as
 * `w` and `r`, `slepau`'s `extract_access`), so the highest entry for the one
 * user wins — the same collapse the editor makes
 * (`apps/chunk/pages/fields.js::access_of`).
 */
export function public_level(access) {
	let best = ""
	for (const entry of Array.isArray(access) ? access : []) {
		if (entry?.user !== "public") continue
		if ((RANK[entry.access] ?? 0) > (RANK[best] ?? 0)) best = entry.access
	}
	return best
}

/**
 * What a public share means for *this* note, in words — the mark's own
 * sentence (`PublicMark.svelte`, worn first in `FaceStack.svelte`). The card
 * prints no level; this sentence is where it is said instead.
 */
export function public_sentence(access) {
	if (!access) return ""
	return access === "Read"
		? "Anyone with the link can read this note."
		: "Anyone with the link can edit this note."
}
