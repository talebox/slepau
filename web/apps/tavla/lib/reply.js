/**
 * **The reply** — a reference to the message you are answering, as a rule.
 *
 * The owner's ruling is the whole feature: *the whole point IS the tap to
 * jump*. A reply is a **reference, never a copy** — the message that was
 * answered stays where it is and the bar points at it, so a long quoted
 * message is never trimmed to fit a quote. The box hands a one-line `preview`
 * (`{ node, gone, author, preview }`, the same keys always) and the *drawing*
 * clamps that with CSS; nothing here trims.
 *
 * `node` is the address the bar's tap aims at (`lib/jump.js::to_node`) and the
 * key the composer sends back as `reply_to` (`store/turns.js::send`). `author`
 * and `preview` are `null` when the target is `gone` — deleted, or on a branch
 * this conversation is not on — and a gone bar is not a tap target: its words
 * are its `title`/`aria-label`, and **a failure is never silent**
 * (`docs/ui/plan.md` §The chat's own silence).
 *
 * This file is the words and the facts, pure: what the chip and the bar say,
 * whether a bar is a tap target, and the reference a tap builds. The drawings
 * are `MsgSlot.svelte` (the bar) and `Composer.svelte` (the chip); the act is
 * `lib/acts.js`'s, and the mark is `ActIcon.svelte`'s.
 */

/** The Reply act's own words — `lib/acts.js` carries them, the menu draws
 *  them, and the gutter mark's name is `REPLY_SAID`. */
export const REPLY_WORD = "Reply"
export const REPLY_SAID = "Reply to this message"

/** The live bar's name: a tap target's `title`/`aria-label`. */
export const REPLY_GOTO = "Go to the message this replies to."

/** A gone target's name — said where it would be tapped, and the reason there
 *  is nothing to tap. The visible bar is a **mark**, never a sentence in the
 *  flow (`docs/ui/plan.md` §The chat's own silence). */
export const REPLY_GONE = "The message this replied to is gone."

/** The chip's `×` — putting the reference back down. */
export const REPLY_DROP = "Give up the reply"

/** The reply a message carries, or null. A `reply` with no `node` points
 *  nowhere, so it is not drawn — the log renders messages by that key
 *  (`Log.svelte`). */
export function reply_of(msg) {
	return msg?.reply?.node ? msg.reply : null
}

/** A picture that wrote no alt text, in a preview (`readable_markdown`). */
export const PICTURE = "a picture"

/** **What a person reads in a line of markdown** — the words a preview is cut
 *  from, with every marker gone and every word kept: an image embed says its own
 *  alt words (`![a cat](url)` → `a cat`, and `PICTURE` when it wrote none), a
 *  link says its text (`[docs](url)` → `docs`), a heading, a list item or a
 *  blockquote loses its block marker (`# h`, `- h`, `> h` → `h`), emphasis and
 *  code lose their ticks (`**bold**` → `bold`, `` `code` `` → `code`), and runs
 *  of whitespace collapse to one space. Nothing is invented. The box's own rule
 *  (`slepau/tavla/src/conversation/view.rs::readable_markdown`), said again here
 *  so the reference a tap builds reads like the one the box hands back. */
export function readable_markdown(line) {
	// The link and image rule first, over the whole line (the box's own order).
	const s = String(line ?? "")
	let linked = ""
	let at = 0
	while (at < s.length) {
		const image = s[at] === "!" && s[at + 1] === "["
		const open = image ? at + 1 : at
		if (s[at] === "[" || image) {
			const close = s.indexOf("]", open + 1)
			const shut = close >= 0 && s[close + 1] === "(" ? s.indexOf(")", close + 2) : -1
			if (close >= 0 && shut >= 0) {
				const label = s.slice(open + 1, close).trim()
				if (label) linked += label
				else if (image) linked += PICTURE
				at = shut + 1
				continue
			}
		}
		linked += s[at]
		at += 1
	}
	return linked
		.split("\n")
		.map((raw) => strip_ticks(strip_block(raw)).split(/\s+/).filter(Boolean).join(" "))
		.filter(Boolean)
		.join(" ")
}

/** The block markers [`readable_markdown`] drops from the front of a line: a
 *  blockquote's `>`, a heading's `#`s, a list's bullet (`- `, `* `, `+ `) or
 *  number (`1. `, `1) `). A `#` or `-` with no word boundary behind it is
 *  nobody's marker — `#talebox` is a tag and `-5` a number, so they stay. */
function strip_block(line) {
	let s = line.trimStart()
	while (s.startsWith(">")) s = s.slice(1).trimStart()
	const hashes = /^#+/.exec(s)?.[0].length ?? 0
	if (hashes && /\s/.test(s[hashes] ?? "")) s = s.slice(hashes).trimStart()
	if (/^[-*+]\s/.test(s)) return s.slice(1).trimStart()
	const m = /^\d+[.)](\s|$)/.exec(s)
	if (m) return s.slice(m[0].length).trimStart()
	return s
}

/** The inline half of [`readable_markdown`]: code ticks, and the emphasis
 *  markers a word wears (`**bold**`, `_italic_`, `` `code` ``). A run of `*` or
 *  `_` is a marker only where it opens or closes a word — a `_` inside
 *  `snake_case` is a letter of it, and a `*` between spaces is nobody's. */
function strip_ticks(line) {
	const chars = [...line]
	const ws = (i) => i < 0 || i >= chars.length || /\s/.test(chars[i])
	let out = ""
	let at = 0
	while (at < chars.length) {
		const c = chars[at]
		if (c === "`") {
			while (at < chars.length && chars[at] === "`") at++
			continue
		}
		if (c === "*" || c === "_") {
			let end = at
			while (end < chars.length && chars[end] === c) end++
			const before = ws(at - 1)
			const after = ws(end)
			if (end - at <= 3 && before !== after) {
				at = end
				continue
			}
		}
		out += c
		at++
	}
	return out
}

/** One line of a message's words as a person reads them — the box's own
 *  last-line preview (`readable_markdown`), read here for the reference a
 *  *tap* builds (`ref_of`), since the wire hands a preview only for a message
 *  that already is a reply. Never trimmed to a width. */
export function preview_of(content) {
	const lines = String(content ?? "")
		.split("\n")
		.map((line) => line.trim())
		.filter(Boolean)
	return lines.length ? readable_markdown(lines[lines.length - 1]).trim() : ""
}

/** The reference a tap builds from the message it tapped: the address, the
 *  author the box signs the message with, and one line of its words — the same
 *  shape the box hands back, so the chip and the bar read one rule. **A message
 *  that said no words previews its first file's name** (the box's own fallback,
 *  `conversation/view.rs::preview_of`), which is why the act is offered on one
 *  (`lib/acts.js`). `null` for a message with no `node` (a live ghost has none
 *  to point at). */
export function ref_of(msg, { assistant_name = "" } = {}) {
	if (!msg?.node) return null
	const author =
		msg.role === "assistant" ? assistant_name || msg.name || "" : msg.name || msg.author || ""
	const preview = preview_of(msg.content) || (msg.attachments?.[0]?.name ?? "").trim()
	return { node: msg.node, gone: false, author, preview }
}

/**
 * What the chip and the bar say. `null` is nothing to point at (no reply, or
 * one with no address).
 *
 * `tap` is whether the bar is a tap target: a live one is, a `gone` one is
 * not. `box` is whose mark the author wears — the box's own answers are signed
 * with the name it answers to, so an author that name is the box, and anybody
 * else a person (`face_of`). `said` is the bar's name; `label` is the chip's.
 */
export function reply_said(reply, { assistant_name = "" } = {}) {
	if (!reply?.node) return null
	if (reply.gone)
		return {
			node: reply.node,
			author: "",
			preview: "",
			gone: true,
			tap: false,
			box: false,
			said: REPLY_GONE,
			label: REPLY_GONE,
		}
	const author = reply.author ?? ""
	return {
		node: reply.node,
		author,
		preview: reply.preview ?? "",
		gone: false,
		tap: true,
		box: !!author && author === assistant_name,
		said: REPLY_GOTO,
		label: author ? `Replying to ${author}` : "Replying to a message",
	}
}
