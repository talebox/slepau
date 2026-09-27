/**
 * **The message's own line** — the actions model, as a rule.
 *
 * A message used to carry a strip *hung* on its bottom corner and drawn only
 * under a hand (`index.scss`'s `.msg .meta`): three glyphs (⧉ ↻ ✕) and a
 * time. On a desk it lay over the last words of the box's answer or ran out
 * beside a short bubble; on a phone, where nothing hovers, it stood in the
 * flow as a row of tiny glyphs between two messages, too small for the thumb
 * that had to find it — and nobody who had not been told knew the actions
 * were there at all.
 *
 * What replaced it is **one line, in the message's own box**, at every
 * message's foot: what the message is (its state, and when it was said) and
 * **one stamp** that opens what can be done with it. The line is always
 * drawn, so a thumb reaches it without a hover and an eye finds it without
 * being told; it stands in the message's own flow, so no state of it can
 * cover a word or stand between two messages; and the only thing a component
 * holds is which line is open — held above the log, because a pending answer
 * settling into its saved node (`turns.rs` rekeys it; the `<article>` is
 * rebuilt) must change nothing a person sees.
 *
 * This file is the rule, pure: whose side a line stands on, what it says
 * while the stamp is shut, which acts the stamp opens, and how the box's
 * refusals read. `MsgLine.svelte` is its one drawing.
 */

/** The sentence a 409 gets, wherever it is read: a turn holds the chat, so
 *  the act waits (`ends.rs`'s PATCH, `docs/tavla.md` §4). One sentence for
 *  one refusal — the composer's send says the same words. */
export const STILL = "Still answering — give it a beat."

/**
 * Which side a message's line stands on: a person's line follows their
 * bubble's side (mine right, somebody else's left — `docs/tavla.md` §0), and
 * the box's own words are the document column, so its line keeps the
 * column's right edge wherever it stands.
 */
export function side_of(msg, { in_room = false, mine = false } = {}) {
	if (!in_room || msg?.role === "assistant") return "right"
	return mine ? "right" : "left"
}

/**
 * What a message's line says while the stamp is shut: a ghost's own state
 * (`docs/tavla.md` §9, P8 — the device still owes the box this message), or
 * nothing, where the line's only fact is the time. On the wire there is no
 * word: the bubble's own pulse is the state.
 */
export function line_state(msg) {
	if (!msg?.ghost) return null
	if (msg.failed) return "Didn't send."
	if (msg.queued) return "Waiting to send."
	return null
}

/**
 * The acts a message's stamp opens, in this order.
 *
 * Every act a message *can* be asked for is drawn whenever the message is
 * one the box knows — a ghost has no `node`, so there is nothing to ask — and
 * an act refused right now is drawn `off` rather than dropped, so the row's
 * shape does not move under a hand between two states (`busy` is the one that
 * moves: the store refuses retry and edit mid-turn).
 *
 * `in_room` is a fact about the conversation, not a state: retry and edit
 * fork the history, which is everybody's in a room (`docs/tavla.md` §2), so
 * they are not acts there at all. Delete is the person's own message — "a
 * person may take their own message out" (`docs/tavla.md` §2) — so in a room,
 * somebody else's words are not yours to drop.
 */
export function acts_of(msg, { in_room = false, mine = false, busy = false } = {}) {
	const acts = []
	if (msg?.content)
		acts.push({ id: "copy", word: "Copy", said: "Copy raw markdown", off: false, why: "" })
	if (!in_room && !msg?.ghost && msg?.node) {
		const off = busy ? STILL : ""
		if (msg.role === "assistant")
			acts.push({
				id: "retry",
				word: "Retry",
				said: "Answer again from the question above",
				off: busy,
				why: off,
			})
		else if (mine)
			acts.push({ id: "edit", word: "Edit", said: "Edit & resend", off: busy, why: off })
	}
	if (!msg?.ghost && msg?.node && (!in_room || mine))
		acts.push({
			id: "delete",
			word: "Delete",
			said: "Delete from this conversation",
			off: false,
			why: "",
		})
	return acts
}

/**
 * The stamp's own name: which message these acts are about, said once. It is
 * never drawn — the `.who` row names a speaker once per run, and a name under
 * every bubble is the redundant line that replaced (`docs/tavla.md` §0) — so
 * a room's box is named here by the name it answers to, never a second name
 * beside the one on the screen.
 */
export function stamp_said(msg, { in_room = false, mine = false, assistant_name = "" } = {}) {
	if (msg?.role === "assistant")
		return in_room ? `Actions for ${assistant_name || "the box"}'s answer` : "Actions for this answer"
	if (!in_room || mine) return "Actions for your message"
	const who = msg?.name || msg?.author || ""
	return `Actions for ${who ? `${who}'s` : "their"} message`
}

/**
 * What the box's refusal reads as. `fetchE` rejects with `"<status> <body>"`:
 * the table is the box's business, the sentence is the person's
 * (`docs/tavla.md` §8 — no HTTP jargon on a screen). A body that is already a
 * sentence is left exactly as it is — and **a page is not a sentence**: a
 * refusal whose body is markup came from whatever stood in front of the box
 * (the stack's nginx answering a proxy 502 with its error page), and pasting
 * that HTML into the room is not a thing this island does.
 */
export function refusal_text(e) {
	const said = (e?.message || String(e)).replace(/^\d{3}\s+/, "")
	return /^\s*</.test(said) ? "Couldn't reach the box just now." : said
}

/** …with the one status that has a sentence of its own. */
export function refusal_of(e) {
	return String(e).startsWith("409") ? STILL : refusal_text(e)
}
