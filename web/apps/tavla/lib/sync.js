/**
 * The four device rules (docs/tavla_sync.md), pure — no socket, no DOM —
 * so they can be tested bare (sync.test.js), the way compose.js used to
 * be. store.js wires this to the socket, the cache and the components.
 *
 *   1. Render the last view received. Replace wholesale.
 *   2. Drop a view whose `seq` is lower than held; accept equal.
 *   3. Reconnect refetch is `SocketDB`'s job — nothing here.
 *   4. The ghost: on send, echo the text; it dies the moment a view with
 *      `seq >= reply.seq` arrives — no text or node matching. A failed
 *      POST hands the text back. At most one per conversation.
 *
 * There is no rule five.
 *
 * Nothing here decorates a message: thinking is a part the box composes
 * (`docs/tavla_sync.md`), so a view is rendered exactly as it arrives.
 *
 * A message's files ride the same rules: a file is a *reference* to a media
 * record (`{id, name}`, `slepau/tavla/src/types.rs`), never bytes — the
 * upload is the composer's business (`attach.js`), and what reaches here is
 * already landed. The ghost echoes them too, so the message you just sent
 * looks the same before and after the box's word.
 *
 * **Two doors, one discipline.** Which door a message takes is the room's
 * rule (`lib/rooms.js`, `store.js`), never this file's: a plain message in a
 * room takes the plain message door (`POST /conversations/{id}/messages`,
 * `{text, attachments}`, no model) and a mention — or anything at all in the
 * assistant's own chat — takes the OpenAI door. Both answer the same receipt
 * (`202 {conversation, seq}`), so the ghost dies by the same rule whichever
 * door it went through, and `seq` is the only thing either of them means to a
 * device.
 *
 * **Offline sends** (`docs/tavla.md` §9, P8's device half). A send that gets
 * no answer at all — offline, a sleeping radio, a socket that dropped the
 * reply — is not a failure the person should see twice: the message stays,
 * *queued*, with the words, the file references and the `client_id` this
 * device minted for it, and it drains when there is somewhere to drain to.
 * The retry sends **the same `client_id`**, so a first attempt that did land
 * (a lost reply, not a lost message) is a no-op at the box
 * (`slepau/tavla/src/once.rs`): the box remembers recent ids in memory, so a
 * box that restarted in between has forgotten — the retry appends a second
 * copy, and the room sees one duplicate it can delete. That residue is named
 * where it lives, not hidden here.
 *
 * **A refusal is not a queue entry.** The box answering — 409 "still
 * answering", 413 the wall, 404, a sentence — is the contract rule 4 keeps:
 * the text is the caller's again and the sentence shows. Only the transport
 * failing silently makes a message owed.
 */
import { get, writable } from "svelte/store"

import { DOOR_PLAIN, DOOR_TURN } from "./rooms.js"
import { mint_id } from "./ids.js"

/** The wire's idea of a file: the record's id, and the name to show. The
 *  log's own shape is the box's view (`{id, name, url}`), which the ghost
 *  keeps — only the POST is narrowed to these two. */
const wire_file = (f) => ({ id: f.id, name: f.name })

/**
 * Did the box answer at all? A refusal carries its status — `fetchE` rejects
 * with `"<status> <body>"` — and a silent transport failure carries
 * `"Couldn't reach …"` (`@utils/network`). Everything that is not a status is
 * the transport: the one failure a queue can help with.
 *
 * **The core's own offline `503` is the transport, not the box.** Inside the
 * shell every request goes through the core, and with no box it answers a
 * fabricated `503 Offline` (`@utils/network`'s `is_offline` marks it) — the
 * same "nobody to answer" a browser's failed `fetch` is. Read as a refusal it
 * would hand the words back to the composer and drop the message; read as
 * what it is, the message is owed and drains when a box comes back
 * (`docs/tavla.md` §9, P8; docs/offline.md).
 */
export function refused(error) {
	if (error?.offline === true) return false
	return /^\d{3}\b/.test(String(error))
}

/**
 * Is this "not now" rather than "never"? The box is answering, or it is
 * coming up: the message may still land, so the queue holds it. Everything
 * else the box says about a message is final for that message.
 */
function later(error) {
	const status = Number(String(error).slice(0, 3))
	return status === 409 || status === 408 || status >= 500
}

/** The turn in flight, shaped for the log: message-shaped already (the
 *  contract's word) — its thinking is a `parts` entry, like a saved
 *  message's — plus a `pending` mark for the streaming affordances. */
export function as_message(pending) {
	if (!pending) return null
	return { ...pending, pending: true }
}

/**
 * One entry of a Map store, written or deleted: `set_in(store, id, value)`
 * with `undefined` meaning delete. The one spelling of the rule — the four
 * device rules use it for their own maps, and the island's error map is the
 * same shape (`store.js`).
 */
export function set_in(store, id, value) {
	store.update((m) => {
		const next = new Map(m)
		if (value === undefined) next.delete(id)
		else next.set(id, value)
		return next
	})
}

/**
 * One device's sync state: the view held and the ghost, per conversation.
 * `post(body, door)` is the one way out (store.js routes the door to its url;
 * tests pass a fake box), and `mint()` is how a message gets the id this
 * device will retry under (the tests hand in a counter).
 */
export function create_sync(post, { mint = mint_id } = {}) {
	/** id → the transcript view held (rules 1 + 2). */
	const views$ = writable(new Map())
	/** id → `{ text, attachments, seq }`, `seq` null until the POST replies
	 *  (rule 4). */
	const ghosts$ = writable(new Map())
	/**
	 * id → the messages this device still owes the box, oldest first
	 * (`docs/tavla.md` §9): `{client_id, text, attachments, door, body,
	 * state, seq}`. `state` is `"queued"` (the box has not heard it),
	 * `"sent"` (it has — the ghost stays until a view at or past the receipt
	 * arrives, exactly like rule 4's), or `"refused"` (it answered no, with a
	 * sentence: shown once, never retried).
	 */
	const owed$ = writable(new Map())
	/** One drain at a time: a reconnect and an `online` land together often
	 *  enough, and two walkers over one queue would send a message twice. */
	let draining = false

	/** Drop one entry, and the whole room when it was the last. */
	function drop(id, entry) {
		owed$.update((m) => {
			const next = new Map(m)
			const list = (next.get(id) || []).filter((e) => e !== entry)
			if (list.length) next.set(id, list)
			else next.delete(id)
			return next
		})
	}

	function owe(id, entry) {
		owed$.update((m) => {
			const next = new Map(m)
			next.set(id, [...(next.get(id) || []), entry])
			return next
		})
	}

	/** A view arrived. Rule 2 drops it when it's older than held; rule 1
	 *  holds it wholesale otherwise — and the ghost's death is checked
	 *  (rule 4), the queued message's too. Returns the view now held. */
	function view(id, v) {
		const held = get(views$).get(id)
		if (!v) return held
		if (held && v.seq < held.seq) return held
		set_in(views$, id, v)
		const g = get(ghosts$).get(id)
		if (g && g.seq != null && v.seq >= g.seq) set_in(ghosts$, id, undefined)
		// A drained message the box had already saved: the view carries it, so
		// the echo has nothing left to say (the same death, one message older).
		for (const entry of get(owed$).get(id) || []) {
			if (entry.seq != null && v.seq >= entry.seq) drop(id, entry)
		}
		return v
	}

	/**
	 * Rule 4. Echo `text` as the ghost, POST, remember the receipt's `seq`
	 * — the save that recorded the question, the seq the ghost dies at.
	 * `text` null is a turn with nothing new to say (a retry): no ghost, and
	 * nothing a queue could carry.
	 * `extra.attachments` is the log's list of files (`{id, name, url}`);
	 * the wire takes the id and the name.
	 * `extra.door` is [`DOOR_TURN`] or [`DOOR_PLAIN`] (`lib/rooms.js`): the
	 * first is the OpenAI door and carries `messages`/`detach`, the second is
	 * a person's message and carries the words alone — and neither is this
	 * file's to choose. `extra.reply_to` is the node key of the message these
	 * words answer (`lib/reply.js`), and it rides **the message** the POST
	 * carries — the `messages` entry for the OpenAI door, the body itself for
	 * the plain one — so the box reads `reply_to` beside the words.
	 * `extra.members`/`extra.assistant` are the room a chat
	 * is *born* with (`docs/tavla.md` §1): they ride the body that mints a
	 * conversation, whichever door it takes, and the box ignores them on one
	 * it already holds.
	 * Resolves `{ ok: true, id, seq }`; or `{ ok: false, id, error }` with
	 * the text the caller's again (a refusal), or `{ ok: false, queued: true }`
	 * when the transport never answered and the message is owed instead.
	 */
	async function send(id, text, extra = {}) {
		const { attachments = [], door = DOOR_TURN, members, assistant, title, reply_to, ...rest } = extra
		// **The id this message will be retried under** (`docs/tavla.md` §9,
		// P8). Minted here, once, and carried by every attempt at this message
		// — the box's dedupe is keyed by `(conversation, client_id)`, so the
		// retry that follows a lost reply lands as nothing. It is also the
		// ghost's own key on screen: at most one message per id, ever.
		const client_id = rest.client_id ?? mint()
		if (text != null) set_in(ghosts$, id, { text, attachments, seq: null, client_id })
		const { client_id: _minted, ...carried } = rest
		const files = attachments.length ? { attachments: attachments.map(wire_file) } : {}
		// The reference the words answer, beside them (`lib/reply.js`): on the
		// message for the OpenAI door, on the body for the plain one.
		const answers = reply_to ? { reply_to } : {}
		const room = {
			...(members ? { members } : {}),
			...(assistant === undefined ? {} : { assistant }),
			...(title ? { title } : {}),
		}
		const body =
			door === DOOR_PLAIN
				? { text: text ?? "", conversation: id, client_id, ...files, ...answers, ...room }
				: {
						messages:
							text != null
								? [{ role: "user", content: text, ...files, ...answers }]
								: [],
						conversation: id,
						detach: true,
						client_id,
						...room,
						...carried,
					}
		try {
			const reply = await post(body, door)
			const g = get(ghosts$).get(id)
			if (text != null && g && g.seq == null) {
				// The view may have raced the receipt: the death check runs now.
				if (get(views$).get(id)?.seq >= reply.seq) set_in(ghosts$, id, undefined)
				else set_in(ghosts$, id, { ...g, seq: reply.seq })
			}
			return { ok: true, id, seq: reply.seq }
		} catch (error) {
			if (text == null) return { ok: false, id, error }
			set_in(ghosts$, id, undefined)
			// The box answered: rule 4, unchanged — the text goes back to the
			// caller and the sentence shows.
			if (refused(error)) return { ok: false, id, error, refused: true }
			// Nobody answered: the message is owed, not lost. It keeps the
			// words, the files and the `client_id` it was minted with.
			owe(id, {
				client_id,
				text,
				attachments,
				door,
				body,
				state: "queued",
				seq: null,
			})
			return { ok: false, id, error, queued: true }
		}
	}

	/** One room's owed messages, oldest first — what the log echoes back. */
	const owed = (id) => get(owed$)?.get(id) ?? []

	/**
	 * **Adopt the outbox a previous boot left behind** (`lib/storage.js`'s
	 * `owed`). Called once, the moment the cache blob is known to be the
	 * signed-in person's — a queue is somebody's words, so it is read no
	 * earlier than their conversations are (`store/views.js`'s `trusted$`).
	 *
	 * Only entries this build can send are kept: a half-entry would send a
	 * broken message, and the blob is device state, never the truth. A
	 * restored `queued` entry drains by the same rules as a live one; a
	 * `sent` one dies on its view's `seq`; a `refused` one stays shown as
	 * refused. Nothing is re-minted — the `client_id` is the id the box
	 * dedupes on, and it rides the blob for exactly that reason.
	 */
	function restore(held) {
		const next = new Map()
		for (const [id, list] of Object.entries(held ?? {})) {
			const entries = (Array.isArray(list) ? list : []).filter(
				(e) =>
					e &&
					typeof e === "object" &&
					typeof e.client_id === "string" &&
					typeof e.text === "string" &&
					typeof e.door === "string" &&
					!!e.body &&
					typeof e.body === "object" &&
					["queued", "sent", "refused"].includes(e.state),
			)
			if (entries.length) next.set(id, entries)
		}
		owed$.set(next)
	}

	/**
	 * Send everything the transport dropped, oldest first, room by room. Called
	 * when there is somewhere to send it: the socket's own reconnect, the
	 * browser's `online`, and the moment a room stops answering (a queued
	 * message behind a one-to-one's turn waits for the turn).
	 *
	 * One drain at a time — a reconnect and an `online` land together often
	 * enough. Resolves with the refusals, for the caller to say
	 * (`{id, error, text}`); everything else is either sent (the view brings
	 * it) or still owed.
	 *
	 * A "not now" (`later`) leaves the room's queue where it is and stops
	 * there: the box is answering, or coming up, and the next drain asks
	 * again. A final no marks the entry refused — shown, never retried.
	 */
	async function drain() {
		if (draining) return []
		draining = true
		const refused_here = []
		try {
			for (const [id, list] of [...get(owed$)]) {
				for (const entry of [...list]) {
					if (entry.state !== "queued") continue
					try {
						const reply = await post(entry.body, entry.door)
						// The receipt is `202 {conversation, seq}`; anything else is a
						// reply this device cannot use, and an unusable reply is no
						// answer at all. Back to the queue: the next drain asks again
						// (the box's dedupe makes it harmless if it did land).
						if (!Number.isFinite(reply?.seq)) break
						entry.seq = reply.seq
						entry.state = "sent"
						// The view may have raced the receipt, exactly as it can
						// against a live send.
						if (get(views$).get(id)?.seq >= entry.seq) drop(id, entry)
					} catch (error) {
						if (!refused(error)) break
						if (later(error)) break
						entry.state = "refused"
						refused_here.push({ id, entry, error })
					}
				}
			}
		} finally {
			draining = false
		}
		return refused_here
	}

	/** A conversation deleted here: nothing left to hold. */
	function forget(id) {
		set_in(views$, id, undefined)
		set_in(ghosts$, id, undefined)
		set_in(owed$, id, undefined)
	}

	/** Find the entry a message is owed under: the id this device minted for
	 *  it (`client_id` is the ghost's own key on screen too). */
	const entry_of = (id, client_id) =>
		(get(owed$).get(id) || []).find((e) => e.client_id === client_id) ?? null

	/** Drop one message this device owes the box — the Delete act a queued or
	 *  refused ghost carries: what never left the device is the device's. */
	function drop_owed(id, client_id) {
		const entry = entry_of(id, client_id)
		if (entry) drop(id, entry)
	}

	/**
	 * Put a refused message back in the line and ask again — the act a failed
	 * send's own `!` opens (WhatsApp's own: send again / delete). The entry
	 * keeps the `client_id` it was minted with, so a first attempt the box did
	 * save (a lost reply, not a lost message) is a no-op there.
	 *
	 * Answers the refusal's error where the box says no once more, and null
	 * where the message went (or was never owed).
	 */
	async function again(id, client_id) {
		const entry = entry_of(id, client_id)
		if (!entry) return null
		entry.state = "queued"
		const refused_here = await drain()
		return refused_here.find((r) => r.entry === entry)?.error ?? null
	}

	return { views$, ghosts$, owed$, owed, restore, view, send, drain, forget, drop_owed, again }
}
