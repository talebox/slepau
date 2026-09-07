/**
 * What a note says of itself in one breath — the words a card shows under
 * the title when a `/x/{id}` link to it resolves inside another note
 * (`InlineNote.svelte`, mounted by `@comps/Resolve.svelte`). The title is
 * `pages/history.js`'s `title_of`; this is the rest.
 *
 * Plain text, never markup: the card sits *inside* the link that named
 * it, and a link with links inside is not a link — nor a picture, a
 * diagram, or another card resolving in turn.
 */

/** A fenced block is code, not words. */
const FENCE = /```[\s\S]*?```/g
/** The first `# ` line is the title — the card's own headline, not its excerpt. */
const TITLE = /^[ \t]*#[ \t]+.*$/m
/** The access line (`share: ann r`) is the renderer's to strip, and ours. */
const ACCESS = /^(?:share|access):.*$/gim
/** Links and pictures are their words; a bare embed `(image/…)` has none. */
const EMBED = /!?\[([^\]]*)\]\([^)]*\)/g
const REF = /\((?:media|image|video|chunks?)\/[^)]*\)/g
const TAG = /<[^>]+>/g
/** Headings, bullets, numbers and quote marks at a line's start. */
const MARK = /^[ \t]*(?:#+|[-*+]|\d+[.)]|>)[ \t]+/gm
const BOX = /\[(?: |x|check)\]/gi
const EMPH = /[*_~`]+/g

/**
 * The note's words after its title, whitespace folded, cut at a word with
 * an ellipsis past `cap` — or nothing, when a title is all there is.
 */
export function excerpt_of(value, cap = 160) {
	let text = String(value ?? "")
	text = text.replace(FENCE, " ").replace(TITLE, "").replace(ACCESS, "")
	text = text.replace(EMBED, "$1").replace(REF, " ").replace(TAG, " ")
	text = text.replace(MARK, "").replace(BOX, " ").replace(EMPH, "")
	text = text.replace(/\s+/g, " ").trim()
	if (!text) return undefined
	if (text.length <= cap) return text
	const cut = text.slice(0, cap).replace(/\s+\S*$/, "")
	return `${cut || text.slice(0, cap)}…`
}
