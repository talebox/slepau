/**
 * A conversation leaving the page: as a file, and as text on the clipboard.
 * Both take the same bytes — the markdown the box renders for the transcript
 * it already shows (`GET /tavla/conversations/<id>/export`, `docs/tavla.md`
 * §2) — so a copy and a download can never disagree.
 *
 * Pure, no imports: the page's own `<a>` carries [`href`] and [`file_name`],
 * and the fetching lives in `store.js`, where every other door does.
 */

/** The export door's url for a conversation. */
export const href = (id) => `/tavla/conversations/${id}/export`

/** How long an exported file's name may be before the `.md`. */
export const NAME_MAX = 60

/**
 * The name a transcript lands under: the conversation's title made fit to be a
 * file name — ASCII, no separators, at most [`NAME_MAX`] characters, `.md` —
 * and `chat.md` when nothing of the title is left (a title in another script,
 * or none at all). Never an id: a name a person can read back.
 *
 * The box names the same bytes in its own `Content-Disposition` by the same
 * rule (`slepau/tavla/src/ends.rs`, `export_name`), so a save sheet, a browser
 * download and a plain navigation agree.
 */
export function file_name(title) {
	const kept = String(title ?? "").replace(/[^A-Za-z0-9 ._-]+/g, "")
	const one_line = kept.split(/\s+/).filter(Boolean).join(" ")
	const trimmed = one_line.replace(/^[ ._-]+|[ ._-]+$/g, "")
	const name = trimmed.slice(0, NAME_MAX).replace(/^[ ._-]+|[ ._-]+$/g, "")
	return `${name || "chat"}.md`
}
