/**
 * Markdown rendering for streamed chat text.
 *
 * Renders per top-level markdown block: Svelte's {@html} only re-injects when
 * the string changes, so while streaming only the growing last block
 * re-renders — earlier blocks (e.g. a loaded chart <img>) keep their DOM
 * instead of collapsing to 0-height and snapping the scroll position.
 * Memoized per part: the paced reveal (lib/reveal.js) updates the store every
 * tick, and without the cache every message in the log would re-lex +
 * re-sanitize per tick; with it only the actively growing part pays.
 *
 * Trailing token fade: tokens revealed within the last FADE_MS (recorded in
 * `part.segs` by the reveal) are wrapped in `.fade-tok` spans running a
 * one-shot CSS opacity animation, resumed at the token's age via a negative
 * animation-delay. Crucially the wrapping happens HERE, in the HTML string
 * (offline <template>, never the live DOM): each tick re-injects the block
 * with fresh delays, Svelte owns every node it renders, and the animation is
 * compositor-driven between ticks — it keeps finishing during reveal pauses.
 * (A previous version wrapped the *live* DOM from a MutationObserver and
 * kept corrupting Svelte's text-node block anchors — never do that.)
 * 
 * FADE_MS is the single source of truth for the fade duration — reveal.js
 * imports it, and the CSS --fade-ms variable is set on :root below so the
 * SCSS stays in sync automatically. Change this one number to tune.
 */
import { marked } from "marked"
import DOMPurify from "dompurify"

export const FADE_MS = 2000

// Sync the CSS custom property so .fade-tok (index.scss) uses the same value.
document.documentElement.style.setProperty("--fade-ms", `${FADE_MS}ms`)

const cache = new WeakMap()

export function render_md_blocks(part) {
	let blocks
	const hit = cache.get(part)
	if (hit && hit.text === part.text) {
		blocks = hit.blocks
	} else {
		const tokens = marked.lexer(part.text || "")
		blocks = tokens.map((t) => {
			const block = [t]
			block.links = tokens.links
			return DOMPurify.sanitize(marked.parser(block), { ADD_ATTR: ["target"] })
		})
		cache.set(part, { text: part.text, blocks })
	}

	// Fade only touches the last block (fresh segs live at the text's end);
	// wrapped output is derived, never cached — once segs age out the clean
	// cached HTML is returned again and the spans disappear.
	const now = performance.now()
	const segs = part.segs?.filter((s) => now - s.t < FADE_MS)
	if (!segs?.length || !blocks.length) return blocks
	const out = blocks.slice()
	out[out.length - 1] = wrap_fade(out[out.length - 1], part.text.length, segs, now)
	return out
}

/** Wrap seg ranges of `html`'s text in .fade-tok spans (string in, string out). */
function wrap_fade(html, source_len, segs, now) {
	const tpl = document.createElement("template")
	tpl.innerHTML = html
	// Collect rendered text nodes — inline markdown (bold, links, code)
	// fragments a block into several nodes, and fading tokens can land in or
	// straddle any of them. Top-level whitespace between tags is skipped so
	// the end-anchored offset mapping below stays exact.
	const walker = document.createTreeWalker(tpl.content, NodeFilter.SHOW_TEXT, {
		acceptNode: (n) =>
			n.parentNode === tpl.content ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
	})
	const nodes = []
	let total = 0
	for (let n; (n = walker.nextNode()); ) {
		nodes.push(n)
		total += n.textContent.length
	}
	if (!total) return html
	// Map source offsets to rendered offsets by distance from the end
	// (markdown consumes syntax chars, shifting absolute positions; the
	// freshly streamed tail itself renders 1:1).
	const shift = source_len - total
	let off = 0
	for (const tn of nodes) {
		const text = tn.textContent
		const start = off
		off += text.length
		const frag = document.createDocumentFragment()
		let pos = 0
		for (const seg of segs) {
			const a = Math.max(seg.start - shift - start, pos)
			const b = Math.min(seg.end - shift - start, text.length)
			if (b <= a) continue
			if (a > pos) frag.append(text.slice(pos, a))
			const s = document.createElement("span")
			s.className = "fade-tok"
			s.style.animationDelay = `-${(now - seg.t).toFixed(1)}ms`
			s.textContent = text.slice(a, b)
			frag.append(s)
			pos = b
		}
		if (!frag.childNodes.length) continue
		if (pos < text.length) frag.append(text.slice(pos))
		tn.replaceWith(frag)
	}
	return tpl.innerHTML
}
