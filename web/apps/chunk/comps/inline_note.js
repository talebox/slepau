/**
 * What a note says of itself in one breath — the words a card shows under
 * the title when a `/x/{id}` link to it resolves inside another note
 * (`InlineNote.svelte`, mounted by `@comps/Resolve.svelte`). The title is a
 * field the view carries (`props.title`); this is the *body*, folded to
 * plain text.
 *
 * **A body, and never a value**: line 1 is the title and the block is
 * metadata, so neither is here, and this file has no rule for either
 * (`docs/notes.md`, "Views carry the fields"). The access line and the
 * heading it used to hide went with them — the server's tidier dropped the
 * same two substitutions (`chunk/src/format.rs`, `tidy`).
 *
 * Plain text, never markup: the card sits *inside* the link that named
 * it, and a link with links inside is not a link — nor a picture, a
 * diagram, or another card resolving in turn.
 */

/** A fenced block is code, not words. */
const FENCE = /```[\s\S]*?```/g
/** Links and pictures are their words; a bare embed `(image/…)` has none. */
const EMBED = /!?\[([^\]]*)\]\([^)]*\)/g
const REF = /\((?:media|image|video|chunks?)\/[^)]*\)/g
const TAG = /<[^>]+>/g
/** Headings, bullets, numbers and quote marks at a line's start. */
const MARK = /^[ \t]*(?:#+|[-*+]|\d+[.)]|>)[ \t]+/gm
const BOX = /\[(?: |x|check)\]/gi
const EMPH = /[*_~`]+/g

/**
 * The note's words, whitespace folded, cut at a word with an ellipsis past
 * `cap` — or nothing, when the body is empty.
 */
export function excerpt_of(body, cap = 160) {
	let text = String(body ?? "")
	text = text.replace(FENCE, " ")
	text = text.replace(EMBED, "$1").replace(REF, " ").replace(TAG, " ")
	text = text.replace(MARK, "").replace(BOX, " ").replace(EMPH, "")
	text = text.replace(/\s+/g, " ").trim()
	if (!text) return undefined
	if (text.length <= cap) return text
	const cut = text.slice(0, cap).replace(/\s+\S*$/, "")
	return `${cut || text.slice(0, cap)}…`
}
