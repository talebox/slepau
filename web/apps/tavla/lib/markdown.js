/**
 * Markdown rendering for chat text.
 *
 * Renders per top-level markdown block: Svelte's {@html} only re-injects
 * when the string changes, so while a turn streams (the transcript view
 * refetched a few times a second, docs/tavla_sync.md) only the growing
 * last block re-renders — earlier blocks (e.g. a loaded chart <img>) keep
 * their DOM instead of collapsing to 0-height and snapping the scroll
 * position. Memoized per part object, so a part that didn't change
 * between renders doesn't re-lex + re-sanitize.
 */
import { marked } from "marked"
import DOMPurify from "dompurify"

const cache = new WeakMap()

export function render_md_blocks(part) {
	const hit = cache.get(part)
	if (hit && hit.text === part.text) return hit.blocks
	const tokens = marked.lexer(part.text || "")
	const blocks = tokens.map((t) => {
		const block = [t]
		block.links = tokens.links
		return DOMPurify.sanitize(marked.parser(block), { ADD_ATTR: ["target"] })
	})
	cache.set(part, { text: part.text, blocks })
	return blocks
}
