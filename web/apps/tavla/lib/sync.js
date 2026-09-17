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
 */
import { get, writable } from "svelte/store"

import { DOOR_PLAIN, DOOR_TURN } from "./rooms.js"

/** The wire's idea of a file: the record's id, and the name to show. The
 *  log's own shape is the box's view (`{id, name, url, image}`), which the
 *  ghost keeps — only the POST is narrowed to these two. */
const wire_file = (f) => ({ id: f.id, name: f.name })

/** The turn in flight, shaped for the log: message-shaped already (the
 *  contract's word) — its thinking is a `parts` entry, like a saved
 *  message's — plus a `pending` mark for the streaming affordances. */
export function as_message(pending) {
	if (!pending) return null
	return { ...pending, pending: true }
}

/**
 * One device's sync state: the view held and the ghost, per conversation.
 * `post(body, door)` is the one way out (store.js routes the door to its url;
 * tests pass a fake box).
 */
export function create_sync(post) {
	/** id → the transcript view held (rules 1 + 2). */
	const views$ = writable(new Map())
	/** id → `{ text, attachments, seq }`, `seq` null until the POST replies
	 *  (rule 4). */
	const ghosts$ = writable(new Map())

	const set_in = (store, id, value) =>
		store.update((m) => {
			const next = new Map(m)
			if (value === undefined) next.delete(id)
			else next.set(id, value)
			return next
		})

	/** A view arrived. Rule 2 drops it when it's older than held; rule 1
	 *  holds it wholesale otherwise — and the ghost's death is checked
	 *  (rule 4). Returns the view now held. */
	function view(id, v) {
		const held = get(views$).get(id)
		if (!v) return held
		if (held && v.seq < held.seq) return held
		set_in(views$, id, v)
		const g = get(ghosts$).get(id)
		if (g && g.seq != null && v.seq >= g.seq) set_in(ghosts$, id, undefined)
		return v
	}

	/**
	 * Rule 4. Echo `text` as the ghost, POST, remember the receipt's `seq`
	 * — the save that recorded the question, the seq the ghost dies at.
	 * `text` null is a turn with nothing new to say (a retry): no ghost.
	 * `extra.attachments` is the log's list of files (`{id, name, url,
	 * image}`); the wire takes the id and the name.
	 * `extra.door` is [`DOOR_TURN`] or [`DOOR_PLAIN`] (`lib/rooms.js`): the
	 * first is the OpenAI door and carries `messages`/`detach`, the second is
	 * a person's message and carries the words alone — and neither is this
	 * file's to choose. `extra.members`/`extra.assistant` are the room a chat
	 * is *born* with (`docs/tavla.md` §1): they ride the body that mints a
	 * conversation, whichever door it takes, and the box ignores them on one
	 * it already holds.
	 * Resolves `{ ok: true, id, seq }`, or `{ ok: false, id, error }` with
	 * the ghost gone — the text is the caller's to hand back.
	 */
	async function send(id, text, extra = {}) {
		const { attachments = [], door = DOOR_TURN, members, assistant, ...rest } = extra
		if (text != null) set_in(ghosts$, id, { text, attachments, seq: null })
		const files = attachments.length ? { attachments: attachments.map(wire_file) } : {}
		const room = {
			...(members ? { members } : {}),
			...(assistant === undefined ? {} : { assistant }),
		}
		const body =
			door === DOOR_PLAIN
				? { text: text ?? "", conversation: id, ...files, ...room }
				: {
					messages: text != null ? [{ role: "user", content: text, ...files }] : [],
					conversation: id,
					detach: true,
					...room,
					...rest,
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
			if (text != null) set_in(ghosts$, id, undefined)
			return { ok: false, id, error }
		}
	}

	/** A conversation deleted here: nothing left to hold. */
	function forget(id) {
		set_in(views$, id, undefined)
		set_in(ghosts$, id, undefined)
	}

	return { views$, ghosts$, view, send, forget }
}
