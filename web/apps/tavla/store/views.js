/**
 * Chat state against tavla — the four device rules (docs/tavla_sync.md):
 *
 *   1. Render the last view received. Replace wholesale — no merging, no
 *      composing, no settlement.
 *   2. Drop a transcript view whose `seq` is lower than held; accept
 *      equal (`pending` grows without a save).
 *   3. On reconnect, refetch every subscription — already `SocketDB`'s
 *      job, nothing added here.
 *   4. The ghost: on send, echo the text locally; it dies the moment a
 *      view with `seq >= reply.seq` arrives — unconditionally, no text
 *      or node matching. A failed POST returns the text to the input
 *      box. One turn per conversation means at most one ghost.
 *
 * There is no rule five.
 *
 * The box owns the conversation and composes the transcript view
 * (`conversations/<id>` = `{seq, messages, pending}`, `pending`
 * message-shaped, thinking included). Every save pings, every
 * ping means "ask again", and a well-formed id the box doesn't know yet
 * answers the empty transcript — an empty chat, never an error. The
 * rules live in lib/sync.js, pure, so they can be tested bare;
 * localStorage (lib/storage.js) is a boot seed, never the truth.
 *
 * **The wire and the views it holds.** This file is the half of the old
 * `store.js` that talks and holds: the socket, the boot cache, `sync`'s four
 * rules applied to it, the conversation list, the transcript, search, the
 * export and the tab's own voice. The room's screen is `store/room.js`, the
 * header's effort `store/effort.js`, the composer's files `store/tray.js`, a
 * turn and its queue `store/turns.js`, a refusal `store/errors.js`; the
 * facade every caller imports is `store.js`.
 *
 * **The notices are wired in, not built here.** A bubble's click opens a
 * room, and `switch_chat` lives with the rooms (`store/room.js`), so the door
 * is handed in as a callback ([`notices`]) rather than imported back — the
 * store → room → store cycle, broken by a parameter.
 */
import { writable, derived, get } from "svelte/store"

import { SocketDB } from "../../../common/stores/socket"
import { make_socket, in_app } from "../../../common/stores/bridge"
import { fetchE, fetchJson } from "@utils/network"
import { create_sync, as_message } from "../lib/sync.js"
import { load_cache, save_cache } from "../lib/storage.js"
import { room_href, room_in } from "../lib/link.js"
import { DOOR_PLAIN } from "../lib/rooms.js"
import { create_chats } from "../lib/notices.js"
import { create_tab } from "../lib/tab.js"
import { in_front } from "../lib/read.js"

/** The island's one endpoint prefix: the socket, the doors and the notice's
 *  own link all start here. */
export const API = "/tavla"

// ── The cache: last-known, saved a beat after anything changes ─────────
export const cache = load_cache()
let cache_timer = null
export function schedule_cache() {
	clearTimeout(cache_timer)
	cache_timer = setTimeout(() => save_cache(cache), 500)
}

// ── The socket and its views ───────────────────────────────────────────
// A ping — a bare `{resource}`, no id, no value — is the box saying it
// saved (or grew) something of ours, and every one means "ask again".
class TavlaDB extends SocketDB {
	on_message(text) {
		const m = super.on_message(text)
		if (m.resource && !m.id && !m.type && typeof m.value === "undefined") {
			this.maybe_request_update(m.resource)
		}
		return m
	}
}
export const socket = new TavlaDB(`${API}/stream`, make_socket)

const conversations_view = socket.subscribeTo("conversations", {
	// `null` until the box answers, even when the cache holds nothing: `[]`
	// cannot say both "no view and no seed" and "answered, and it is empty",
	// and the drawer has to tell those apart (App.svelte's empty state). A
	// device with cached rows still paints them before the socket speaks.
	init_with: cache.conversations.length ? cache.conversations : null,
})
export const user_view = socket.subscribeTo("user", { init_with: cache.user })

// ── The rules ──────────────────────────────────────────────────────────
// `post(body, door)` is the one way out, and the door is the room's rule
// (`lib/rooms.js`): a plain message in a room goes to the plain message door
// — no model at all — and an addressed one (a mention, or anything in the
// assistant's own chat) to the OpenAI door, which is what starts a turn. Both
// answer the same receipt, so rule 4 does not care which one it was.
export const sync = create_sync((body, way) =>
	(way === DOOR_PLAIN
		? fetchJson(`${API}/conversations/${body.conversation}/messages`, { body })
		: fetchJson(`${API}/v1/chat/completions`, { body })
	).then((r) => r.json()),
)

/** A view arrived (socket or a PATCH reply — one door). Accepted views
 *  are cached whole: thinking is part of them, not something this device
 *  has to keep. */
export function on_view(id, v) {
	if (sync.view(id, v) !== v) return
	cache.transcripts[id] = v
	schedule_cache()
}

/** The open conversation's id, or null for a new chat. A room in the address
 *  bar wins over the cache: a notice's click is a link, and the link says
 *  where it meant to go (`lib/link.js`). */
export const current_id = writable(room_in(location.search) ?? cache.current_id)
/** The first run of the subscriber is the store's own boot, not a move: an
 *  address bar written *during* the island's mount would wake the shell's
 *  seam before there is an island to be on. */
let booted = false
current_id.subscribe((id) => {
	cache.current_id = id
	schedule_cache()
	if (booted) keep_room(id)
	booted = true
})

/**
 * The address bar names the room on screen, and follows every switch: a
 * notice's link is this app's one deep link (`docs/tavla.md` §6), so what is
 * in the bar is what is in front of you — and "copy link address" links to
 * the room, not to whatever was open when it was copied.
 *
 * `replaceState`, never `push`: the back button is the page's, and the drawer
 * is not the browser's history. The island is mounted whenever this runs (a
 * switch is a click in it), so the shell's seam no-ops on `cross`.
 */
function keep_room(id) {
	try {
		const want = room_href(location.pathname, id)
		if (want === location.pathname + location.search) return
		history.replaceState(history.state, "", want)
	} catch {}
}

/**
 * The transcript of the current conversation. Holding the socket
 * subscription is what requests the view, and re-requests it on every
 * ping and on reconnect (rule 3). What renders is what sync holds; the
 * cached copy is a boot seed only, superseded wholesale by the first
 * real view.
 */
export const transcript = derived(
	current_id,
	($id, set) => {
		if (!$id) {
			set(null)
			return
		}
		const seed = cache.transcripts[$id]
		const raw = socket.subscribeTo(`conversations/${$id}`)
		const un_raw = raw.subscribe((v) => v && on_view($id, v))
		const un_held = sync.views$.subscribe((m) => set(m.get($id) ?? seed ?? null))
		return () => {
			un_raw()
			un_held()
		}
	},
	null,
)

// ── Notifications (`docs/tavla.md` §6) ─────────────────────────────────
/**
 * The tab's own voice: the count, the favicon dot, and — where the browser
 * allows one and nobody is looking — a bubble. The budget (which room is worth
 * one, in whose words, coalesced how) is `lib/notices.js` and is tested bare.
 *
 * **Not in the app.** Inside the shell there is no tab, and `notify.rs` is the
 * voice there: it reads the same `conversations` view over the core's own
 * tavla wire, so a second bubble raised here would be the same sentence twice.
 *
 * `open_room` is `switch_chat` (`store/room.js`): a click on a bubble opens
 * the room it names. It is handed in — the rooms import these views, not the
 * other way round — and the rooms call this before anything watches the rows,
 * so the boot's own view reaches the budget too.
 */
let chats = null

export function notices(open_room) {
	if (in_app) return
	chats = create_chats({
		// What this device already held — the bubble budget's floor
		// (`docs/tavla.md` §5): a room with no cache entry is a dot, never a
		// bubble, so a fresh install shows dots and not a storm.
		knew: cache.conversations,
		speak: create_tab({ open: (id) => id && open_room(id) }),
		open: () => get(current_id),
		front: in_front,
	})
}

// ── Reactive views for the components ──────────────────────────────────
/** Has the box answered the list yet? `null` is the same "no view and no
 *  seed" the transcript's boot uses — the drawer reads it so a quiet moment
 *  says "Looking…" instead of "Nothing yet" (docs/ui/plan.md §Owed, T2). */
export const conversations_arrived = derived(conversations_view, ($rows) => $rows !== null)

/** Sidebar rows: `{ id, title, updated (ms), running }`, newest first. */
export const conversations = derived(conversations_view, ($rows) => {
	const rows = Array.isArray($rows) ? $rows : []
	cache.conversations = rows
	schedule_cache()
	// The same view the drawer draws is the one the notice reads: the count,
	// the bubble and the dot can never disagree (docs/tavla.md §5/§6).
	chats?.view(rows)
	return rows.map((c) => ({ ...c, updated: (c.updated || 0) * 1000 }))
})

/** A turn in flight for the current conversation: the view says so, or
 *  our own send hasn't settled yet. */
export const busy = derived(
	[transcript, sync.ghosts$, current_id],
	([$t, $ghosts, $id]) => !!$id && (!!$t?.pending || $ghosts.has($id)),
)

/** The log: the view's messages, then `pending` as a message, then what this
 *  device still owes the box, then the send on the wire. Every message is
 *  rendered as the box composed it — the owed ones as the device holds them. */
export const messages = derived(
	[transcript, sync.ghosts$, sync.owed$, current_id],
	([$t, $ghosts, $owed, $id]) => {
		if (!$id) return []
		const out = [...($t?.messages || [])]
		if ($t?.pending) out.push(as_message($t.pending))
		// Offline sends (`docs/tavla.md` §9, P8): the message the transport never
		// answered, in its own words, marked queued — quiet, never an error. A
		// refused one stays too (the box said no; the words are still the
		// person's), marked as not sent.
		for (const entry of $owed.get($id) || []) {
			out.push({
				role: "user",
				content: entry.text,
				attachments: entry.attachments,
				ghost: true,
				// Its own key on screen: several messages may be owed at once, and
				// the box's dedupe id is already the one name each will be retried
				// under (`lib/sync.js`). `owed` is the fact the acts read: this
				// message is the device's to drop or send again (`lib/acts.js`).
				client_id: entry.client_id,
				owed: true,
				queued: entry.state === "queued",
				failed: entry.state === "refused",
			})
		}
		const ghost = $ghosts.get($id)
		if (ghost)
			out.push({
				role: "user",
				content: ghost.text,
				attachments: ghost.attachments,
				ghost: true,
				client_id: ghost.client_id,
			})
		return out
	},
)

// ── Search ────────────────────────────────────────────────────────────
/**
 * The member's own chats holding `query` (`docs/tavla.md` §3): an **ask** on
 * the socket — a value in, at most twenty rows back — and not a subscription.
 * Nothing is held: an answer belongs to the query that asked for it, and the
 * drawer drops a stale one by ticket (`lib/search.js`).
 *
 * Resolves `{ ok, hits }`; a box that refused or a socket that never answered
 * is `{ ok: false }` with nothing to show, never a rejection the caller has to
 * catch around every keystroke.
 */
export async function search_chats(query) {
	try {
		const [rows] = await socket.send_promise({
			resource: "search",
			value: JSON.stringify({ q: query }),
		})
		return { ok: true, hits: Array.isArray(rows) ? rows : [] }
	} catch (error) {
		return { ok: false, error, hits: [] }
	}
}

// ── Export (the transcript, as markdown) ───────────────────────────────
/** The markdown the box renders for this conversation — the same bytes the
 *  file holds (`GET /conversations/<id>/export`, `docs/tavla.md` §2). */
export async function export_md(id) {
	const answer = await fetchE(`/tavla/conversations/${id}/export`)
	return answer.text()
}

/**
 * The same bytes on the clipboard. Resolves whether they got there: a browser
 * that refuses the clipboard (no permission, no gesture) is a false, not an
 * exception every caller has to catch.
 */
export async function copy_export(id) {
	try {
		await navigator.clipboard.writeText(await export_md(id))
		return true
	} catch (e) {
		console.error("couldn't copy the transcript:", e)
		return false
	}
}
