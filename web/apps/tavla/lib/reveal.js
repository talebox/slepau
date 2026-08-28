/**
 * Paced text reveal.
 *
 * SSE chunks land in bursts; text parts buffer the wire text in `full` and
 * reveal it into `text` word-by-word, one tick per rAF frame — each tick
 * re-lexes + re-injects the growing block (lib/markdown.js), so the display
 * trails generation by only a few tokens no matter how fast chunks arrive;
 * steps snap to word boundaries because growing a word char-by-char flips
 * line wrapping mid-word (visible jitter) — a whole token reflows once.
 *
 * Each tick's slice is recorded in `part.segs` ({start, end, t}) so the
 * markdown renderer can fade every token's entrance by age. Ticking every
 * frame (60 Hz) gives ~16ms granularity; combined with the FADE_MS CSS fade
 * the staircasing is imperceptible — each batch is tiny and the overlap
 * between successive fades creates a continuous wash.
 *
 * FADE_MS is imported from markdown.js (single source of truth). Segs are
 * kept a bit longer than the fade so the last fading span isn't cut off.
 */
import { FADE_MS } from "./markdown.js"

const SEG_KEEP_MS = FADE_MS + 200 // slightly longer than the fade

/** @param notify called after each tick so the UI re-renders revealed text */
export function create_reveal(notify) {
	let raf = null
	const revealing = new Set()

	function tick() {
		raf = null
		const now = performance.now()
		for (const p of revealing) {
			const backlog = p.full.length - p.text.length
			let end = p.text.length + Math.max(1, Math.ceil(backlog / 8))
			if (end < p.full.length) {
				const ws = p.full.slice(end).search(/\s/)
				end = ws === -1 ? p.full.length : end + ws
			}
			end = Math.min(end, p.full.length)
			p.segs.push({ start: p.text.length, end, t: now })
			while (p.segs.length && now - p.segs[0].t > SEG_KEEP_MS) p.segs.shift()
			p.text = p.full.slice(0, end)
			if (p.text.length >= p.full.length) revealing.delete(p)
		}
		notify()
		if (revealing.size) raf = requestAnimationFrame(tick)
	}

	/** Start (or keep) revealing a part whose `full` text just grew. */
	function reveal(part) {
		revealing.add(part)
		if (!raf) raf = requestAnimationFrame(tick)
	}

	/** Show all buffered text immediately (stream end, stop, clear). */
	function flush() {
		if (raf) cancelAnimationFrame(raf)
		raf = null
		for (const p of revealing) {
			p.text = p.full
			p.segs = []
		}
		revealing.clear()
	}

	return { reveal, flush }
}
