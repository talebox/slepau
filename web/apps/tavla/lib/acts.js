/**
 * **The message's own facts** — the acts model, as a rule.
 *
 * A message used to end in a strip of its own: `MsgLine.svelte` drew a row
 * inside every message — a state sentence, a time, a `⋯` that opened the acts
 * *in words*. It answered its own complaint well (the row was findable), but
 * it drew one line under every message in every conversation: 28px on a desk,
 * 44 on a finger, and what mostly stood there was a lone `⋯`.
 *
 * What replaced it is **WhatsApp's own shape** (the human's ruling, "lets do
 * ii"): a message carries its facts *beside itself* — the time is a numeral
 * placed outside the plate, on the side that faces the middle of the
 * conversation (the human's later ruling: left of a bubble on the right,
 * right of one on the left, in the lane an answer's column keeps at its inner
 * edge) — and the acts live **behind the hand**: a small `⋯` at the message's
 * own block's top corner on a desk (the side facing the middle of the
 * conversation, ~10px out — `GutterAct.svelte`, `index.scss`), a right-click
 * anywhere on it, and, on a finger, *selection mode* from the header's `⋯` (tap
 * messages to pick them; the header turns into the selection surface). There is
 * no per-message line.
 *
 * The states keep the time's slot, as marks: a queued message wears a clock,
 * a refused one a red `!`, and the sentences are a `title`/`aria-label` away
 * — **a failure is never silent, and its mark is the act's own door** (the
 * `!` opens Send again / Delete, the acts that fix it).
 *
 * This file is the rule, pure: whose side a message stands on, what state it
 * wears, which acts it carries, what a selection can carry, and how the box's
 * refusals read. The drawings are `MsgSlot.svelte`, `GutterAct.svelte`,
 * `MsgMenu.svelte` and `ActIcon.svelte`.
 *
 * **Reply** is the one act that leaves the message: it puts a reference in the
 * composer (`Composer.svelte::reply`), so the person answers *this* message —
 * and the reference's own words are `lib/reply.js`'s. Its mark is
 * `ActIcon.svelte`'s, like every other act's.
 */
import { REPLY_SAID, REPLY_WORD } from "./reply.js"

/** The sentence a 409 gets, wherever it is read: a turn holds the chat, so
 *  the act waits (`ends.rs`'s PATCH, `docs/tavla.md` §4). One sentence for
 *  one refusal — the composer's send says the same words. */
export const STILL = "Still answering — give it a beat."

/** The clipboard's refusal, wherever a copy is asked from — the acts menu, the
 *  selection bar, the header's own note. One sentence, three readers: a
 *  clipboard that says no is said, never swallowed. */
export const COPY_REFUSED = "Couldn't copy, select it by hand."

/** Whose message is it? A one-to-one is all yours, a ghost is yours by
 *  definition (it has not left this device yet), and nobody signs a message
 *  in a chat with no other people in it. The box's own words are not a
 *  person's, so they answer `false` here — `acts_of` never asks. */
export function mine_of(msg, { in_room = false, me = "" } = {}) {
	if (msg?.role === "assistant") return false
	return !in_room || !!msg?.ghost || !msg?.author || msg.author === me
}

/**
 * Which side a message stands on: a person's bubble follows its author (mine
 * right, somebody else's left — `docs/tavla.md` §0), and the box's own words
 * are the document column, so they answer `right` wherever they stand.
 *
 * **The drawing does not ask this any more.** The gutter `⋯` is placed by the
 * *row's own shape* in the sheet (`index.scss` — her 1:1 mark keeps the row's
 * corner while her words stand on the left), and the article's own alignment
 * (`.msg.user`'s `align-items`) is what stands a bubble on its side. This is
 * the model's answer to the question, and `acts.test.js` holds it to that: the
 * one caller it had was the mark's `side` prop (`GutterAct.svelte`), which the
 * owner's 2026-10-04 ruling took away — the mark hugs the block, so its corner
 * is the *block's* to say.
 */
export function side_of(msg, { in_room = false, mine = false } = {}) {
	if (!in_room || msg?.role === "assistant") return "right"
	return mine ? "right" : "left"
}

/**
 * What state a message wears, drawn in the time's slot — **a mark, never a
 * sentence** (`docs/ui/plan.md` §The chat's own silence). A ghost's own state
 * (`docs/tavla.md` §9, P8 — the device still owes the box this message): a
 * clock while it waits to be drained, a red `!` where the box refused it. On
 * the wire there is no mark at all: the bubble's own pulse is the state.
 *
 * The sentences are the mark's `said` — a `title`/`aria-label` a hover or a
 * tap brings, and the one refusal that is never swallowed.
 */
export function line_state(msg) {
	if (!msg?.ghost) return null
	if (msg.failed) return { id: "failed", mark: "!", said: "Didn't send.", bad: true }
	if (msg.queued) return { id: "queued", mark: "clock", said: "Waiting to send.", bad: false }
	return null
}

/**
 * The acts a message carries, in this order. **Marks, not words** — the mark
 * is `ActIcon`'s, the word lives in its `title`/`aria-label`, and the menu a
 * person deliberately opens shows both (`docs/ui/plan.md` §The chat's own
 * silence's boundary).
 *
 * Every act a message *can* be asked for is carried whenever the message is
 * one the box knows — a live ghost has no `node`, so there is nothing to ask
 * — and an act refused right now is drawn `off` rather than dropped, so the
 * menu's shape does not move under a hand between two states (`busy` is the
 * one that moves: the store refuses retry and edit mid-turn).
 *
 * **A message this device still owes the box is the device's to answer for**
 * (`docs/tavla.md` §9, P8): a send the transport dropped (`queued`) is its to
 * drop, and one the box *refused* (`failed`) is its to **send again** or
 * drop. That is the acts a failed send's own `!` opens (WhatsApp's own: tap
 * the `!` → send again / delete). A live ghost — one in flight — carries
 * Copy alone: nothing here can un-send what the box may already hold.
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
	// **Reply is offered wherever there is something to point at** — on the
	// box's own answers, in a room and out of one, whoever said it, and **on a
	// message whose only content is a file**: a target with no words previews its
	// first file's name (`lib/reply.js::ref_of`, the box's own rule,
	// `conversation/view.rs::preview_of`). A message of mine is no exception —
	// being mine is not a reason for its menu to offer Delete alone. A live ghost
	// has no `node`, so there is nothing to point at: replying is not an act a
	// message this device still owes can carry.
	if (msg?.node && (msg?.content || msg?.attachments?.length))
		acts.push({ id: "reply", word: REPLY_WORD, said: REPLY_SAID, off: false, why: "" })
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
	// What this device still owes (`store.js`'s `messages` marks a queued or
	// refused entry `owed`): the queue is the device's, so these acts are.
	if (msg?.ghost && msg?.owed) {
		if (msg.failed)
			acts.push({
				id: "again",
				word: "Send again",
				said: "Send this message again",
				off: false,
				why: "",
			})
		acts.push({
			id: "delete",
			word: "Delete",
			said: "Drop it from the queue",
			off: false,
			why: "",
		})
	}
	return acts
}

/**
 * The button's own name: which message these acts are about, said once. It is
 * the gutter `⋯`'s `aria-label` and the menu's, never drawn as a line of its
 * own — the name row names a speaker once per run, and a name under every
 * message is the redundant line that replaced (`docs/tavla.md` §0). A room's
 * box is named by the name it answers to, never a second name beside the one
 * on the screen.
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
