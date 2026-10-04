/**
 * Markdown rendering for chat text — per block, incremental.
 *
 * A message renders as its top-level markdown blocks, each keyed by
 * where it starts in the text. Start offsets don't move while a text
 * grows, so a keyed `{#each}` keeps every finished block's DOM (a
 * loaded chart <img>, an inlined svg, a copy button) and Svelte
 * re-injects only a block whose html changed.
 *
 * While a turn streams the same text comes back a few times a second
 * (docs/tavla_sync.md) and, under the letter reveal (lib/reveal.js), a
 * few characters longer every frame; re-lexing the whole of a long
 * answer each time is what made it crawl. So the lex is incremental: for
 * a text that extends the last one lexed, the tokens before its tail are
 * kept and only the tail is lexed again — `TAIL` tokens back, because the
 * block before a growing one can still change with it (a list swallows
 * the blank line before its next item; a table splits off the paragraph
 * above it). Link definitions reach across blocks, so a text with any
 * `[ref]: url` is lexed whole. Both paths yield the same blocks —
 * markdown.test.js grows documents of every block kind and checks.
 *
 * Caches are by text, never by object: every refetch is new objects,
 * the same text is the same blocks. An open ``` fence renders as a code
 * block already (marked closes it at the end of input), so nothing jumps
 * from paragraph to <pre> when the closing fence lands.
 */
import { marked } from "marked"
import DOMPurify from "dompurify"

/** Tokens lexed again at the tail of a grown text: the growing last one
 *  and the one before it. */
const TAIL = 2
/** Texts remembered — a transcript's worth, plus the one growing. */
const CAPACITY = 256

// Under node (the tests) DOMPurify has no DOM to work with — and no DOM
// the html could reach, so it passes through.
const sanitize = DOMPurify.isSupported
	? (html) => DOMPurify.sanitize(html, { ADD_ATTR: ["target"] })
	: (html) => html

/** marked folds CR into LF before lexing; do it first so token `raw`s
 *  add up to the text and offsets are honest. */
const normalize = (text) => (text || "").replace(/\r\n?/g, "\n")

const any_links = (links) => Object.keys(links || {}).length > 0

function render(token, links) {
	const block = [token]
	block.links = links
	return sanitize(marked.parser(block))
}

/**
 * Lex `text` into `{ text, tokens, links, blocks }` — `blocks` one per
 * non-blank token as `{ key, raw, html }`, `key` the start offset. With
 * `prev` (a result whose text this one extends) only the tail is lexed,
 * and a block that didn't change is `prev`'s very object.
 */
export function lex_blocks(text, prev) {
	text = normalize(text)
	let tokens
	let links
	let offset = 0
	const grown =
		prev && !any_links(prev.links) && text.length > prev.text.length && text.startsWith(prev.text)
	if (grown) {
		const kept = Math.max(0, prev.tokens.length - TAIL)
		for (let i = 0; i < kept; i++) offset += prev.tokens[i].raw.length
		const tail = marked.lexer(text.slice(offset))
		if (any_links(tail.links)) {
			offset = 0
			tokens = marked.lexer(text)
			links = tokens.links
		} else {
			tokens = prev.tokens.slice(0, kept).concat(tail)
			links = prev.links
		}
	} else {
		tokens = marked.lexer(text)
		links = tokens.links
	}

	// A block is reused when its raw didn't change — unless link definitions
	// are in play, since one further down changes what `[ref]` renders as.
	const reuse = prev && !any_links(prev.links) && !any_links(links)
	const before = new Map(reuse ? prev.blocks.map((b) => [b.key, b]) : [])
	const blocks = []
	let at = 0
	for (const token of tokens) {
		const key = at
		at += token.raw.length
		if (token.type === "space") continue
		const old = before.get(key)
		blocks.push(old && old.raw === token.raw ? old : { key, raw: token.raw, html: render(token, links) })
	}
	return { text, tokens, links, blocks }
}

/** text → result, insertion-ordered so the oldest is first to go. */
const exact = new Map()
/** The last result that wasn't a plain hit — the text that is growing. */
let live = null

/** The blocks of a text part, `[{ key, html }]`, cached by its text. */
export function render_md_blocks(part) {
	const text = normalize(part?.text)
	let hit = exact.get(text)
	if (hit) {
		// Touched: last to go.
		exact.delete(text)
		exact.set(text, hit)
		return hit.blocks
	}
	hit = lex_blocks(text, live)
	// A grown text takes its parent's slot — the growing part is one entry
	// that moves, not a frame's worth of prefixes crowding the rest out.
	if (live && text.startsWith(live.text)) exact.delete(live.text)
	live = hit
	exact.set(text, hit)
	if (exact.size > CAPACITY) exact.delete(exact.keys().next().value)
	return hit.blocks
}

/** **A fence's own line**: up to three spaces of indent (marked's rule, and
 *  CommonMark's — four is an indented code block instead), then the marker, then
 *  whatever follows it, which is nothing on the line that closes a fence and the
 *  info string (`js`, `sh`) on the one that opens it. */
const FENCE = /^( {0,3})(`{3,}|~{3,})(.*)$/

/**
 * **The fence a text ends with, and the code inside it** — `{ at, lang, text }`
 * while the last thing a message says is a fenced code block, `null` otherwise.
 *
 * A code block is the one block a **sweep** must not hand back to the renderer:
 * the letter reveal (`lib/reveal.js`) asks for a new prefix sixty times a second,
 * [`render_md_blocks`] re-renders the block that grew, and the template `{@html}`s
 * it — so a fence of kilobytes, its copy button (`lib/copy_code.js`, which wraps
 * what the swap threw away) and the page's height under it are built again every
 * frame, which is the stutter the owner reported (2026-10-03: *when Lyra is
 * responding while on a code block, the whole thing just stutters*). Showing a
 * fence whole per state instead is the other fault, the one they saw next (*it
 * still jumps on every update to the codeblock*).
 *
 * So the view **draws** the block that is being written (`AssistantMessage.svelte`:
 * a `<pre><code>` whose text child is the revealed code) and this is what it draws
 * from — the block itself is never re-injected, only its text node grows.
 *
 * The pieces are marked's own, not a second reading of markdown:
 *
 *   - `at` is where the fence begins, which is also the `key` of the block it
 *     lexes to (offsets count from the start of the normalized text);
 *   - `lang` is the class word marked's renderer takes from the info string
 *     (its first word — `rs title=x` is `rs`);
 *   - `text` is the code as marked would put it inside `<code>`: the lines between
 *     the fences, each stripped of up to the fence's own indent, the closing fence
 *     line left out, and no trailing newline.
 *
 * `markdown.test.js` checks all three against marked on the same texts, so a block
 * drawn here and a block rendered there are the same block.
 *
 * A *fence*, not "a code token": four-space-indented code is a code block to marked
 * too, and is not seen here — a box writes fences, and calling an indented line
 * code would be wrong about every nested list in every message.
 *
 * Pure and cheap on purpose: it walks the text's lines, and only a text whose last
 * non-blank line **is** the last fence's does it answer about — anything written
 * after a fence is prose again, and prose is swept.
 */
export function tail_code(text) {
	const lines = normalize(text).split("\n")
	let open = null // the marker of the fence we are inside of, if any
	let at = 0
	let indent = 0
	let lang = ""
	let from = 0
	let closed_at = -1 // the line the last fence closed on, `-1` while it is open
	/** The last non-blank line that is *not* code: anything said after this, and the
	 *  fence is not the text's last block at all. */
	let after = -1
	for (let i = 0, offset = 0; i < lines.length; offset += lines[i].length + 1, i++) {
		const line = lines[i]
		const m = FENCE.exec(line)
		if (!open && m) {
			open = m[2]
			indent = m[1].length
			lang = m[3].trim().split(/\s+/)[0] || ""
			at = offset
			from = i + 1
			closed_at = -1
		} else if (open && m && m[2][0] === open[0] && m[2].length >= open.length && !m[3].trim()) {
			closed_at = i
			open = null
		} else if (!open && line.trim()) after = i
	}
	if (!open && closed_at < 0) return null
	if (!open && closed_at < after) return null
	const end = open ? lines.length : closed_at
	const body = lines.slice(from, end).map((line) => line.slice(Math.min(indent, /^ */.exec(line)[0].length)))
	return { at, lang, text: body.join("\n").replace(/\n$/, "") }
}
