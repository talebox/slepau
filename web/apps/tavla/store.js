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
 */
import { writable, derived, get } from "svelte/store"
import { globalHistory } from "routing"

import { SocketDB } from "../../common/stores/socket"
import { make_socket, in_app, pending$ } from "../../common/stores/bridge"
import { app_base } from "@utils/base"
import { fetchE, fetchJson, post_progress } from "@utils/network"
import { user_promise } from "@stores/user"
import { create_sync, as_message } from "./lib/sync.js"
import { STILL, refusal_of, refusal_text } from "./lib/acts.js"
import { create_tray } from "./lib/attach.js"
import { load_cache, save_cache } from "./lib/storage.js"
import { mint_id } from "./lib/ids.js"
import { DOOR_PLAIN, door, members_of, NEW_CHAT, others, room_title, row_title, row_unread, assistant_in, box_thread } from "./lib/rooms.js"
import { create_marks, in_front } from "./lib/read.js"
import { room_href, room_in } from "./lib/link.js"
import { create_chats } from "./lib/notices.js"
import { create_tab } from "./lib/tab.js"

const DEFAULT_EFFORT = "high"
const API = "/tavla"
/** Where this island lives — `/app/tavla` in the shell, and the same answer
 *  the shell routes by (`web/common/utils/base.js`). */
const BASE = app_base("tavla")

// ── The cache: last-known, saved a beat after anything changes ─────────
const cache = load_cache()
let cache_timer = null
function schedule_cache() {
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
const socket = new TavlaDB(`${API}/stream`, make_socket)

const conversations_view = socket.subscribeTo("conversations", {
	// `null` until the box answers, even when the cache holds nothing: `[]`
	// cannot say both "no view and no seed" and "answered, and it is empty",
	// and the drawer has to tell those apart (App.svelte's empty state). A
	// device with cached rows still paints them before the socket speaks.
	init_with: cache.conversations.length ? cache.conversations : null,
})
const user_view = socket.subscribeTo("user", { init_with: cache.user })

// ── The rules ──────────────────────────────────────────────────────────
// `post(body, door)` is the one way out, and the door is the room's rule
// (`lib/rooms.js`): a plain message in a room goes to the plain message door
// — no model at all — and an addressed one (a mention, or anything in the
// assistant's own chat) to the OpenAI door, which is what starts a turn. Both
// answer the same receipt, so rule 4 does not care which one it was.
const sync = create_sync((body, way) =>
	(way === DOOR_PLAIN
		? fetchJson(`${API}/conversations/${body.conversation}/messages`, { body })
		: fetchJson(`${API}/v1/chat/completions`, { body })
	).then((r) => r.json()),
)

/** A view arrived (socket or a PATCH reply — one door). Accepted views
 *  are cached whole: thinking is part of them, not something this device
 *  has to keep. */
function on_view(id, v) {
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
 * A notice clicked while this island is already open: the shell moves the URL
 * (the bridge clicks an `<a href>` — `app/src/bridge.js`), and the room in it
 * is the ask. A crossing *to* tavla reads the same query at boot, just above.
 */
globalHistory.listen(({ location: at }) => {
	if (!at || at.pathname !== BASE) return
	const id = room_in(at.search)
	if (id && id !== get(current_id)) switch_chat(id)
})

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
 */
const chats = in_app
	? null
	: create_chats({
			// What this device already held — the bubble budget's floor
			// (`docs/tavla.md` §5): a room with no cache entry is a dot, never a
			// bubble, so a fresh install shows dots and not a storm.
			knew: cache.conversations,
			speak: create_tab({ open: (id) => id && switch_chat(id) }),
			open: () => get(current_id),
			front: in_front,
		})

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

// ── The room (`docs/tavla.md` §1/§3) ───────────────────────────────────
/** Who you are: the picker's own row, and the name a room's list has to hold.
 *  Auth's claims — the same object every island's `UserImg` draws from. */
export const me$ = writable("")
user_promise.then((u) => me$.set(u?.claims?.user ?? "")).catch(() => {})

/** What the box last agreed to for a room, until its own row says the same:
 *  a picker's reply is a transcript, and a transcript carries no room. For a
 *  chat the box has not got yet it is the *only* word there is — the first
 *  send is the one that carries the room (`docs/tavla.md` §9 step 4). */
const armed$ = writable(null)

/** The box's own row for a room it holds is newer than any pickup: every
 *  pick is a `PATCH` the box answers and pings to every member, so once the
 *  row for `armed.id` is here the box's word has caught up — it stops
 *  standing in front of it. Without this a room another device changed
 *  never catches up: `members_of`/`assistant_in` return the pickup, which
 *  carries no room of its own, and the pick wins on this device forever. */
conversations.subscribe(($rows) => {
	const armed = get(armed$)
	if (armed?.id && $rows.some((c) => c.id === armed.id)) armed$.set(null)
})

/** The people in the conversation on screen, you among them — the box's own
 *  `members` off the sidebar's row wherever it has them, else what the picker
 *  just set, else nobody (`[]`: a fresh chat, which is the one-to-one). */
export const room = derived(
	[conversations, current_id, armed$, me$],
	([$rows, $id, $armed, $me]) => {
		const row = $rows.find((c) => c.id === $id)
		const members = members_of(row, $armed?.id === $id ? $armed.members : null)
		return {
			members,
			others: others(members, $me),
			assistant: assistant_in($armed, $id, row),
		}
	},
)

/** A room with people in it: there the box answers **only when named**
 *  (`docs/tavla.md` §0). A room of one is the assistant's own chat, where
 *  every message is addressed to it and nothing changes. */
export const in_room = derived(room, ($room) => $room.members.length > 1)

/** What the chat is called when the box has no name for it: the room's people
 *  (`lib/rooms.js`, `docs/tavla.md` §0). */
export const current_title = derived(
	[transcript, room],
	([$t, $room]) => room_title($t?.title, $room.others),
)

/** Sidebar rows, named by **who the chat is with** (`lib/rooms.js`,
 *  `row_title` — a one-to-one by the person, the box's thread by the box, a
 *  room by its people; the topic title is the header's and the export's),
 *  dotted only where the box says unread — never for the room you are
 *  reading, and never from a device's own cache (§5) — wearing the box's mark
 *  where the thread is the box's own, and carrying the newest message as the
 *  row's second line (§3: `Summary.last`, a notice's sentence and the
 *  drawer's own line). */
export function row_view(conv, $me, $current, front, $assistant = "") {
	return {
		title: row_title(conv, $me, $assistant) || conv.title || NEW_CHAT,
		dot: row_unread(conv.unread, conv.id, $current, front),
		preview: conv.last?.preview ?? "",
		at: conv.last?.at ?? 0,
		box: box_thread(conv.members, conv.assistant, $me),
	}
}

/** Does the composer have to wait? A one-to-one does: a second send while the
 *  box answers is the 409 the sync contract keeps (`docs/tavla_sync.md`),
 *  nothing saved. **A room does not** (`docs/tavla.md` §4): a plain message is
 *  saved at once even mid-turn and a mention is saved and queued, so there is
 *  nothing to wait for. */
export const composer_wait = derived([busy, in_room], ([$busy, $room]) => $busy && !$room)

/** Is something answering? A turn in flight says yes — and so does the
 *  assistant's own chat's just-sent ghost, which is a turn on its way. A
 *  room's ghost is not: a plain message starts no turn (`docs/tavla.md` §2/§4),
 *  so Stop has nothing to stop there. */
export const answering = derived(
	[transcript, sync.ghosts$, current_id, in_room],
	([$t, $ghosts, $id, $room]) => !!$t?.pending || (!$room && !!$id && $ghosts.has($id)),
)

/**
 * The household's people, with the faces auth holds for them (`GET /auth/fed`'s
 * `members` — **the roster is auth's, always has been**; nothing new is
 * stored). Asked once a session and kept: one request draws every face on the
 * screen, and a face per request is not a budget this island has (auth answers
 * 2/s per address).
 */
export const people$ = writable({ state: "idle", list: [] })
let people_request = null

export function load_people() {
	const held = get(people$)
	if (held.state === "here") return Promise.resolve(held.list)
	if (people_request) return people_request
	people$.set({ state: "loading", list: [] })
	people_request = fetchE("/auth/fed")
		// A box with no federation still answers the roster — the people are
		// the DB's, not the record's (auth's `get_doc`).
		.then((r) => r.json())
		.then((doc) => {
			const list = Array.isArray(doc?.members) ? doc.members : []
			people$.set({ state: "here", list })
			return list
		})
		.catch(() => {
			// Nothing to show, and the next open may ask again.
			people_request = null
			people$.set({ state: "failed", list: [] })
			return []
		})
	return people_request
}

// ── Marking read (`docs/tavla.md` §5) ─────────────────────────────────
/**
 * The watermark: this device says which node it has rendered, and the box
 * writes down the member's place. The scene — mounted, in front, debounced,
 * on open, on each new view while in front, and on the way out — is
 * `App.svelte`'s; `lib/read.js` is the rule, tested bare.
 *
 * A read is a position, not an action the person took, so this one write rides
 * `quiet` and never ticks the gear (`@utils/network`). A refusal keeps the
 * mark: a dot that stays is the honest direction of a failure.
 */
export const marks = create_marks({
	post: (id, node) =>
		fetchJson(`${API}/conversations/${id}/seen`, { body: { node }, quiet: true }),
})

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

// ── Errors (tavla's toast: a bubble at the log's end) ─────────────────
const errors = writable(new Map())

function set_in(store, id, value) {
	store.update((m) => {
		const next = new Map(m)
		if (value === undefined) next.delete(id)
		else next.set(id, value)
		return next
	})
}

export const error = derived([errors, current_id], ([$errors, $id]) => ($id ? $errors.get($id) ?? null : null))

function fail(id, e) {
	// `fetchE` rejects with "<status> <body>": the table is the box's business,
	// the sentence is the person's (docs/tavla.md §8 — no HTTP jargon on a
	// screen). One reading of that rule for the whole island (`lib/acts.js`).
	const text = refusal_text(e)
	if (id) set_in(errors, id, text)
	else console.error(text)
}

/** `fetchE` rejects with "<status> <body>": is this that status? */
const is_status = (e, code) => String(e).startsWith(`${code}`)

function send_failed(id, e) {
	if (is_status(e, 409)) fail(id, STILL)
	else fail(id, e)
}

// ── Effort ─────────────────────────────────────────────────────────────
/** Where the picker was moved for a chat the box doesn't have yet: its
 *  first POST carries it. Cleared on `new_chat`/`switch_chat`. */
const new_chat_effort = writable(null)

export const user_settings = derived(user_view, ($u) => {
	if ($u) {
		cache.user = $u
		schedule_cache()
	}
	return $u
})

/** The name the box answers to when named: the very string its mention parse
 *  reads (`assistant.name`, `socket::UserView::assistant`). Empty on a box
 *  with no name — which then cannot be named at all. */
export const assistant_name = derived(user_settings, ($u) => $u?.assistant ?? "")

/** What the picker shows: the conversation's effort, or the default. */
export const thinking = derived(
	[transcript, user_settings, current_id, new_chat_effort],
	([$t, $user, $id, $fresh]) => {
		const fallback = $user?.effort || DEFAULT_EFFORT
		if (!$id) return $fresh || fallback
		return $t?.effort || $fresh || fallback
	},
)

/** Effort the conversation's last turn ran with (null = none yet). */
export const thinking_sent = derived(transcript, ($t) => $t?.effort_used ?? null)

/** True when the next turn would switch effort mid-conversation. That changes
 *  how the whole prompt is rendered upstream, so nothing is reused from the
 *  KV cache and the first token takes as long as the very first turn did. */
export const thinking_changed = derived(
	[thinking, thinking_sent],
	([$thinking, $sent]) => $sent !== null && $sent !== $thinking,
)

/** Has the box saved this conversation yet? A chat exists once its first
 *  send saves; until then nothing can be PATCHed under its id, and the
 *  first POST carries the effort. */
function born(id) {
	return ((get(sync.views$).get(id) ?? cache.transcripts[id])?.seq ?? 0) > 0
}

/** The effort for a chat the box doesn't have yet, on its first POST. */
function effort_fields(body) {
	const effort = get(thinking)
	if (effort === "off") body.enable_thinking = false
	else {
		body.enable_thinking = true
		body.reasoning_effort = effort
	}
}

/** PATCH the conversation. The reply is the view — through the same door
 *  as the socket's (`on_view`), so it shows without waiting for the ping. */
async function patch_conversation(id, body) {
	try {
		const view = await fetchJson(`${API}/conversations/${id}`, { method: "PATCH", body }).then(
			(r) => r.json(),
		)
		on_view(id, view)
	} catch (e) {
		fail(id, e)
	}
}

/** Change the effort: the current conversation's, on the box — or, with no
 *  conversation open, the default new chats start at. */
export async function set_thinking(value) {
	const id = get(current_id)
	if (!id || !born(id)) {
		new_chat_effort.set(value)
		if (id) return
		try {
			await fetchJson(`${API}/user`, { method: "PATCH", body: { effort: value } })
		} catch (e) {
			fail(id, e)
		}
		return
	}
	await patch_conversation(id, { effort: value })
}

// ── The picker's acts (`docs/tavla.md` §1/§9 step 4) ───────────────────
/**
 * **The names a room list has to carry, and who we are.**
 *
 * The two doors want different things, and the difference is the box's own
 * (`slepau/tavla/src/ends.rs`): `PATCH /conversations/{id}` **refuses** a list
 * without its sender ("a room you are not in is one you cannot open"), while
 * the door that *mints* a chat puts the owner in itself (`born_room` — the
 * sender always in it). So an existing chat needs your name and a draft does
 * not, and a page that never learned the name (a session that ended under it,
 * a door that answered without one) can still put a room together for the
 * send that will carry it.
 *
 * Your name is `me$`'s, with the one ask behind it as a fallback — and `""`
 * when neither knows, which only `set_room` has to refuse.
 */
async function my_name() {
	return (
		get(me$) ||
		(await user_promise
			.then((u) => u?.claims?.user ?? "")
			.catch(() => ""))
	)
}

/** The people picked, canonical-ish: you first where we know you, no name
 *  twice (a roster row that is your own name must not be counted twice). */
const room_list = (me, names) => [
	...(me ? [me] : []),
	...new Set((names || []).filter((name) => name && name !== me)),
]

/**
 * Set a conversation's people, on the box, for everyone: the room's list is
 * whole — a name left out is out of the room — and **you are always in it**
 * (a room you are not in is one you cannot open, and the picker is not how you
 * leave your own; the box's door refuses a list without you). `assistant` is
 * the box's own place among them (§0): taken out, it does not answer here.
 *
 * A conversation the box already has takes this as a `PATCH`. One it has not
 * got yet holds the pickup on this device instead ([`start_room`]): the room is
 * born by the first send, which carries it.
 */
export async function set_room(id, names, assistant = true) {
	const me = await my_name()
	// This door signs the list as yours, and the box refuses one that does not
	// name you. Better a sentence here than a panel button that does nothing.
	if (!me) {
		fail(id, "Couldn't tell who you are just now — reload and try again.")
		return null
	}
	const members = room_list(me, names)
	try {
		const view = await fetchJson(`${API}/conversations/${id}`, {
			method: "PATCH",
			body: { members, assistant },
		}).then((r) => r.json())
		// What the box just agreed to stands until its own rows say the same.
		armed$.set({ id, members, assistant })
		on_view(id, view)
		return view
	} catch (e) {
		fail(get(current_id) ?? id, e)
		return null
	}
}

/**
 * **Start a room** (`docs/tavla.md` §9 step 4): the people a picker picked,
 * and whether the box is one of them. A chat the box already has is edited on
 * the spot ([`set_room`]); one it has not got yet is only held here — the very
 * next send carries the room in its body, and that send is what mints the
 * chat (`ChatRequest`'s `members`/`assistant`, read exactly where a door
 * creates a conversation). Nothing is saved before you say something, so an
 * abandoned pick leaves no empty room behind on every device.
 *
 * A draft needs no name of our own: what the box is handed is the people
 * picked, and it puts the sender in when it mints the chat.
 *
 * Resolves the box's view (a transcript) or the held pickup — truthy either
 * way, so the caller closes its panel; null when it was refused.
 */
export async function start_room(names, assistant = true) {
	const id = get(current_id)
	if (id && born(id)) return set_room(id, names, assistant)
	const members = room_list(await my_name(), names)
	armed$.set({ id, members, assistant })
	return { id, members, assistant }
}

// ── Sidebar toggle (open by default on wide screens) ──────────────────
export const sidebar_open = writable(typeof window !== "undefined" && window.innerWidth > 768)

// ── Navigation ────────────────────────────────────────────────────────
/** A pickup belongs to the chat it was made for: a draft's does not travel
 *  with the screen (a room the box already has keeps its word — its own rows
 *  cannot carry the box's place, `lib/rooms.js`). */
function drop_pickup() {
	if (get(armed$)?.id == null) armed$.set(null)
}

export function new_chat() {
	new_chat_effort.set(null)
	drop_pickup()
	current_id.set(null)
}

export function switch_chat(id) {
	new_chat_effort.set(null)
	drop_pickup()
	current_id.set(id)
}

/** Name a conversation, on the box: the sidebar shows it on every device.
 *  Empty clears the name, and the first question is the title again. */
export function rename_chat(id, title) {
	return patch_conversation(id, { title })
}

export async function delete_chat(id) {
	try {
		await fetchE(`${API}/conversations/${id}`, { method: "DELETE" })
	} catch (e) {
		fail(get(current_id), e)
		return
	}
	sync.forget(id)
	set_in(errors, id, undefined)
	delete cache.transcripts[id]
	schedule_cache()
	if (get(current_id) === id) {
		const remaining = get(conversations).filter((c) => c.id !== id)
		if (remaining.length > 0) switch_chat(remaining[0].id)
		else new_chat()
	}
}

// ── Turns ─────────────────────────────────────────────────────────────────
/** A turn on the box: sync's send, with the toast on failure. A send the
 *  transport dropped is not a failure to shout about — it is owed, and the
 *  log shows it queued (`docs/tavla.md` §9, P8). */
function run(id, text, extra) {
	set_in(errors, id, undefined)
	return sync.send(id, text, extra).then((r) => {
		if (!r.ok && !r.queued) send_failed(id, r.error)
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

// ── The composer's files ──────────────────────────────────────────────
// The bytes never ride the chat POST: a file goes to kurji as a media
// record (through the web tree's own uploader, so an upload inside the shell
// takes the bridge and ticks the gear like any other write), and the message
// carries the record's id. Until it lands there is nothing to send.
const tray = create_tray((file) => post_progress("/kurji/kurji", file))

/** What the composer is holding: `{key, name, image, state, id?, url?}`. */
export const attachments = tray.files$

/** A file still going up: the composer waits for it (its id has to exist). */
export const uploading = derived(attachments, ($files) =>
	$files.some((f) => f.state === "sending"),
)

/** Pick, paste or drop files in — each starts uploading right away. */
export function attach(files) {
	return tray.add(files)
}

/** Take one back out (an upload already on its way keeps going). */
export function unattach(key) {
	tray.remove(key)
}

/** Blank the tray — the composer leaving with the chat it was filled in (a
 *  draft does not ride into the next chat). */
export function clear_attachments() {
	tray.clear()
}

/**
 * Send a message (rule 4). A new chat's id is minted here first, and
 * setting it subscribes — the box answers the empty transcript — before
 * the POST goes; creation is idempotent under the minted id. Resolves
 * sync's `{ ok, ... }` so the caller can return the text to the input
 * box when the POST fails; the files come back the same way.
 */
export async function send(text) {
	text = text.trim()
	// A message may be files and no words: the box names the chat after the
	// first file (`conversation::view::title`).
	const files = tray.take()
	if (!text && !files.length) return null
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
	const fresh = !born(id)
	if (fresh) effort_fields(extra)
	// **A room is carried by the send that starts it** (`docs/tavla.md` §1): a
	// chat the box has not got yet is born with these people and this place for
	// the box — read only where the door mints the conversation, and ignored on
	// one the box already holds (membership is the picker's `PATCH` there).
	if (fresh && armed?.id === id) {
		extra.members = armed.members
		extra.assistant = armed.assistant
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
