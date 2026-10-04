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

/** One line of a message's words — the box's own last-line preview, read here
 *  for the reference a *tap* builds (`ref_of`), since the wire hands a preview
 *  only for a message that already is a reply. Never trimmed to a width. */
export function preview_of(content) {
	const lines = String(content ?? "")
		.split("\n")
		.map((line) => line.trim())
		.filter(Boolean)
	return lines.length ? lines[lines.length - 1] : ""
}

/** The reference a tap builds from the message it tapped: the address, the
 *  author the box signs the message with, and one line of its words — the same
 *  shape the box hands back, so the chip and the bar read one rule. `null` for
 *  a message with no `node` (a live ghost has none to point at). */
export function ref_of(msg, { assistant_name = "" } = {}) {
	if (!msg?.node) return null
	const author =
		msg.role === "assistant" ? assistant_name || msg.name || "" : msg.name || msg.author || ""
	return { node: msg.node, gone: false, author, preview: preview_of(msg.content) }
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
