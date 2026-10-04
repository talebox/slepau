/**
 * A turn, and the queue that carries what the transport dropped
 * (`docs/tavla.md` §9, P8): the send itself (rule 4), the moments that drain
 * a dropped message, and the acts a message carries — stop, retry, edit,
 * delete, and a refused send's own Send again / Delete.
 */
import { get } from "svelte/store"

import { fetchE, fetchJson } from "@utils/network"
import { pending$ } from "../../../common/stores/bridge"
import { refusal_of } from "../lib/acts.js"
import { sendable } from "../lib/attach.js"
import { effort_fields } from "../lib/effort.js"
import { mint_id } from "../lib/ids.js"
import { door, pickup_for } from "../lib/rooms.js"
import { API, busy, current_id, on_view, socket, sync, transcript } from "./views.js"
import { clear, fail } from "./errors.js"
import { assistant_name, born, thinking } from "./effort.js"
import { armed$, in_room, room } from "./room.js"
import { attachments, tray } from "./tray.js"

// ── Turns ─────────────────────────────────────────────────────────────────
/** A turn on the box: sync's send, with the toast on failure. A send the
 *  transport dropped is not a failure to shout about — it is owed, and the
 *  log shows it queued (`docs/tavla.md` §9, P8). */
function run(id, text, extra) {
	clear(id)
	return sync.send(id, text, extra).then((r) => {
		// A refusal is a sentence, and one status has one of its own
		// (`lib/acts.js::refusal_of` — 409 is "still answering"): the one
		// reading, shown where the act was.
		if (!r.ok && !r.queued) fail(id, refusal_of(r.error))
		return r
	})
}

// ── The queue (`docs/tavla.md` §9, P8) ────────────────────────────────────
/**
 * Drain what the transport dropped. Four moments ask: the socket's own
 * reconnect (`SocketDB` heals the connection; this heals the messages that
 * were riding it), the browser's `online`, the core saying the family is
 * reachable again (the app's own "you're back" — its bridge socket never
 * closes), and a turn ending — a queued message behind a one-to-one's "still
 * answering" waits exactly that long.
 *
 * A refusal lands in the room it belongs to (`fail`, the same slot a live
 * failure uses); the entry itself stays in the log, marked not sent, so the
 * words never vanish.
 */
async function drain() {
	for (const { id, error } of await sync.drain()) fail(id, error)
}

socket.status$.subscribe((why) => {
	if (!why) drain()
})
if (typeof window !== "undefined") window.addEventListener("online", () => drain())
// **In the app the browser's `online` never fires and the bridge's socket never
// closes** — it reports *open* as soon as it exists, because "offline" there is
// the core's business (`bridge.js`). So the queue also drains when the core says
// the family is reachable again, which is the only "you're back" the app has.
pending$.subscribe((p) => {
	if (p.state === "ok") drain()
})
let was_busy = false
busy.subscribe((b) => {
	if (was_busy && !b) drain()
	was_busy = b
})

/**
 * Send a message (rule 4). A new chat's id is minted here first, and
 * setting it subscribes — the box answers the empty transcript — before
 * the POST goes; creation is idempotent under the minted id. Resolves
 * sync's `{ ok, ... }` so the caller can return the text to the input
 * box when the POST fails; the files come back the same way.
 *
 * `reply_to` is the node key of the message this one answers (`lib/reply.js`
 * — a reference, never a copy): the composer's chip reads it off the target
 * and hands it here, and `lib/sync.js` puts it on the message the POST
 * carries. `null` is a message that answers nothing new.
 */
export async function send(text, reply_to = null) {
	text = text.trim()
	// What a send must have is one rule, and it is `lib/attach.js`'s: words or
	// a file that landed (`sendable`). Read off the tray, never taken — `take`
	// is the send's own hand, and a rule that took before asking would empty
	// the tray for a message that does not go.
	if (!sendable({ text, files: get(attachments) })) return null
	// A message may be files and no words: the box names the chat after the
	// first file (`conversation::view::title`).
	const files = tray.take()
	let id = get(current_id)
	let armed = get(armed$)
	if (!id) {
		id = mint_id()
		current_id.set(id)
		// The pickup follows the chat into the id just minted: this send is the
		// one that carries it (`docs/tavla.md` §9 step 4).
		if (armed && !armed.id) {
			armed = { ...armed, id }
			armed$.set(armed)
		}
	}
	const extra = {}
	// The reply reference rides the message itself (`lib/reply.js`): the box
	// reads it as `reply_to` on the user message the POST carries.
	if (reply_to) extra.reply_to = reply_to
	const fresh = !born(id)
	// The first POST carries the effort (`lib/effort.js` owns what each rung
	// asks for).
	if (fresh) Object.assign(extra, effort_fields(get(thinking)))
	// **A room is carried by the send that starts it** (`docs/tavla.md` §1): a
	// chat the box has not got yet is born with these people and this place for
	// the box — read only where the door mints the conversation, and ignored on
	// one the box already holds (membership is the settings screen's `PATCH` there).
	const pickup = pickup_for(armed, id)
	if (fresh && pickup) {
		extra.members = pickup.members
		extra.assistant = pickup.assistant
		// **The name the picker gave the room rides the same send**
		// (`docs/tavla.md` §1/§9 step 4): a name, like the people, is read where
		// the door mints the conversation — a chat the box already holds takes
		// one through the settings screen's `rename_chat` (`PATCH`). Empty (the
		// picker's field left alone) is nothing to carry.
		if (pickup.title) extra.title = pickup.title
	}
	if (files.length) extra.attachments = files
	// Which door this goes through is the room's rule (`lib/rooms.js`): in a
	// room with people a plain message takes the plain message door, which
	// starts no turn — the box answers there only when it is named.
	const who = get(room)
	extra.door = door(text, {
		name: get(assistant_name),
		people: who.members,
		assistant: who.assistant,
	})
	const sent = await run(id, text, extra)
	// A queued message keeps its files: they ride the message the device still
	// owes, and handing them back to the tray would attach them twice.
	if (!sent?.ok && !sent?.queued) tray.restore(files)
	return sent
}

/** Stop the turn — from any device; the box saves the partial answer. */
export function stop() {
	const id = get(current_id)
	if (!id) return
	fetchE(`${API}/conversations/${id}/turn`, { method: "DELETE" }).catch((e) => fail(id, e))
}

/**
 * Re-generate an assistant message: fork at the question above it.
 *
 * **An assistant-room affordance** (`docs/tavla.md` §2): forking a room for
 * everyone is a shared history rewrite, not a message, so it stays out of a
 * room — the ↻ is not drawn there, and this refuses even if a stale button
 * somehow asked.
 */
export async function retry(msg) {
	const id = get(current_id)
	if (!id || get(busy) || get(in_room) || !msg.node) return
	const msgs = get(transcript)?.messages || []
	const i = msgs.findIndex((m) => m.node === msg.node)
	if (i <= 0 || !msgs[i - 1]?.node) return
	await run(id, null, { anchor: { node: msgs[i - 1].node, branch: true } })
}

/**
 * Edit a user message: fork at the message above it and resend. The old
 * thread stays as a branch on the box. The files ride along — an edit that
 * dropped them would quietly change what was asked.
 *
 * The other assistant-room affordance (`docs/tavla.md` §2), refused for the
 * same reason as [`retry`].
 */
export async function edit_user(msg, text) {
	text = text.trim()
	const files = msg.attachments || []
	const id = get(current_id)
	if ((!text && !files.length) || !id || get(busy) || get(in_room) || !msg.node) return
	const msgs = get(transcript)?.messages || []
	const i = msgs.findIndex((m) => m.node === msg.node)
	if (i === -1) return
	await run(id, text, {
		anchor: { node: msgs[i - 1]?.node ?? "", branch: true },
		attachments: files,
	})
}

/**
 * Remove a single message from the conversation, on the box. A question
 * takes its answer with it; what came after moves onto a new branch.
 *
 * Answers with the refusal's sentence where the box refused, and with null
 * where the drop landed (or there was nothing to ask). **A drop mid-turn is
 * a 409** — the running turn holds the tree (`ends.rs`) — and that refusal is
 * the person's to see, where the act was (the message's opened menu), not the
 * store's to swallow: so this does *not* go through `patch_conversation`'s
 * `fail`, and busy is not a reason to refuse here. The box is the one that
 * knows; ask it.
 */
export async function delete_message(msg) {
	const id = get(current_id)
	if (!id || !msg.node || msg.ghost) return null
	try {
		const view = await fetchJson(`${API}/conversations/${id}`, {
			method: "PATCH",
			body: { drop: msg.node },
		}).then((r) => r.json())
		on_view(id, view)
		return null
	} catch (e) {
		return refusal_of(e)
	}
}

/**
 * Drop a message **this device still owes the box** (`lib/sync.js`'s queue,
 * `docs/tavla.md` §9, P8) — the Delete act a queued or refused ghost carries.
 * What never left the device is the device's: the host, not the box, is the
 * one that can un-say it. Answers null, the way `delete_message` does where
 * the drop landed.
 */
export function drop_owed(msg) {
	const id = get(current_id)
	if (!id || !msg?.ghost || !msg.client_id) return null
	sync.drop_owed(id, msg.client_id)
	return null
}

/**
 * **Send a refused message again** — the act a failed send's own `!` opens
 * (`lib/acts.js`). Puts the entry back in the queue and drains it: the box's
 * `client_id` dedupe makes a first attempt that did land a no-op, and a fresh
 * refusal comes back as the sentence to say where the act was.
 */
export async function send_again(msg) {
	const id = get(current_id)
	if (!id || !msg?.ghost || !msg.client_id) return null
	const error = await sync.again(id, msg.client_id)
	return error ? refusal_of(error) : null
}
