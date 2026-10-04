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
import { user_promise } from "@stores/user"
import { fetchE, fetchJson } from "@utils/network"
import { create_sync, as_message } from "../lib/sync.js"
import { load_cache, save_cache, empty_cache, belongs_to, forget_cache } from "../lib/storage.js"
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

/** The rows the blob carried into this boot, and the one value in the views
 *  no box has vouched for: the socket's `init_with` keeps this very array
 *  until its first answer, so the gate below can tell a painted seed from an
 *  answered list by identity. */
const boot_rows = cache.conversations.length ? cache.conversations : null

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

/**
 * **The corner gear's tick contract, tavla's own half**
 * (`common/stores/socket.ts`, `docs/ui/chrome.md`): a resource ping is a
 * *remote save* and turns the gear, which is right for a save and wrong for
 * **a turn in flight** — while she answers, the box pings
 * `conversations/<id>` to say *pending grew*, four times a second
 * (`turns.rs::ping`, `PING_EVERY`), and a gear that never stops turning says
 * nothing at all.
 *
 * So every per-conversation ping is the box doing its homework, not news, and
 * the two ticks that remain are exactly the two the owner asked for
 * (2026-09-28: *can we not have the gear running constantly while lyra is
 * answering, just 1 tick at message send, and 1 tick on lyra finished
 * replying* — *don't tick the gear for seen req/responses: the user didn't
 * actually do anything other than open the chat*):
 *
 *   • **the send** — a write, so `@utils/network` reports it already, whoever's
 *     door it went through;
 *   • **her answer landing** — the finishing save pings the *list* resource
 *     (`proxy.rs`, the pen's release), which this rule leaves alone.
 *
 * A ping for the bare `conversations` is still news and still turns the gear:
 * somebody's message, her answer, a room's change. Nothing is silenced but the
 * turn's own streaming — and the refetch is untouched (`TavlaDB.on_message`).
 */
socket.quiet_resources = ["conversations/"]

const conversations_view = socket.subscribeTo("conversations", {
	// `null` until the box answers, even when the cache holds nothing: `[]`
	// cannot say both "no view and no seed" and "answered, and it is empty",
	// and the drawer has to tell those apart (App.svelte's empty state). A
	// device with cached rows still paints them before the socket speaks —
	// once they are known to be the signed-in person's (below).
	init_with: boot_rows,
})
// The settings are not seeded from the blob, whoever it belonged to: the
// stamp that used to sit here was the view itself, and a view cannot say
// whose it is. The box answers for this session in a moment.
export const user_view = socket.subscribeTo("user", { init_with: null })

// ── Whose blob is it (bug 2026-09-28) ──────────────────────────────────
/**
 * **A cache belongs to one person** — the owner's ruling, verbatim: *a
 * user's data/fetch caches aren't automatically carried over to the next
 * signed in user*. The drawer painted `cache.conversations` before the socket
 * had said a word, for whoever had just signed in: on a shared browser
 * Rubend's first look was Milo's chats (report 2026-09-28).
 *
 * The blob carries the name of the person it was saved for (`lib/storage.js`
 * — `user` is that stamp, not the settings view it held before this fix),
 * and `trusted$` is the one gate every read of it waits on. `verify` is the
 * one place the stamp is read (with `recheck`, its later word for a session
 * that changed under the page):
 *
 *   - `/auth/user` — the ask the shell already makes — names the person
 *     signed in. A stamp equal to that name is this person's blob, and the
 *     seeded views paint at once: the instant paint the cache is for.
 *   - any other stamp — absent, a different name, a view an older build
 *     wrote — cannot prove the blob is ours, so it is forgotten: the key
 *     removed, the in-memory copy emptied and restamped as this person's, so
 *     a later boot on this device can prove it. The drop is said on the
 *     console (never silent) and the screen shows the box's own answer,
 *     never a stranger's rows.
 *   - the box's own `user` view answers for the live socket session; the
 *     view itself names nobody (`{effort, model, assistant}` —
 *     `slepau/tavla/src/socket.rs::user_view`), so the name checked there is
 *     `/auth/user`'s, asked again. That answer is the only place a session
 *     swapped under a live page (another tab signing in) shows — the box
 *     re-answers `user` on every reconnect — and a blob that belongs to the
 *     name before the swap must not keep being read or written after it.
 */
/** True once the signed-in person is known and the blob in memory is
 *  theirs: before it, nothing the blob holds is read. */
const trusted$ = writable(false)
/** Did the bytes this boot read *from disk* belong to the signed-in person?
 *  A blob that could not claim them never opens its `boot_rows`. */
let boot_owned = false
/** The name `/auth/user` last answered for this page. */
let me = null
/** The stamp has been judged once; a later name is `recheck`'s business. */
let decided = false

/** The blob is not ours: drop it on disk and in memory, and stamp the empty
 *  cache as `name`'s — the next boot on this device can prove it. A device
 *  with nothing to drop says nothing; a dropped blob is said on the console,
 *  never silently. */
function drop_blob(name) {
	const held = !!cache.user || cache.conversations.length > 0 || Object.keys(cache.transcripts).length > 0
	boot_owned = false
	forget_cache()
	Object.assign(cache, empty_cache(), { user: name })
	if (held) console.warn(`tavla: dropped a cache that was not ${name}'s`)
	schedule_cache()
}

/** The one judgement: the name `/auth/user` answered is compared with the
 *  blob's stamp. Nothing here reads a cached view. */
function verify(name) {
	if (decided || !name) return
	decided = true
	me = name
	if (belongs_to(cache, name)) boot_owned = true
	else drop_blob(name)
	open_notices()
	trusted$.set(true)
}

/** A later name for the same page: `/auth/user` is asked once per load, and
 *  the box's `user` view answers again on every reconnect — so ask home who
 *  the socket is speaking for *now*, and judge the blob against that name. A
 *  different session is a different person: the room that was open does not
 *  stay open. */
function recheck(name) {
	if (!name || !decided || name === me) return
	me = name
	if (belongs_to(cache, name)) return
	drop_blob(name)
	current_id.set(null)
}

user_promise
	.then(({ claims, logged_in }) => verify(logged_in ? claims.user : null))
	.catch(() => {})

/** The box's word, second: `user` answers the moment the socket speaks for a
 *  session, and once more on every reconnect. The first answer is the page's
 *  own session — `/auth/user` already named it — so only a later one can be
 *  somebody else's. */
let answered = false
user_view.subscribe(($u) => {
	if (!$u) return
	if (!answered) {
		answered = true
		return
	}
	fetchE("/auth/user", { cache: "no-store" })
		.then((r) => r.json())
		.then((claims) =>
			recheck(claims?.user && claims.user !== "public" ? claims.user : null),
		)
		.catch(() => {})
})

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
 *  where it meant to go (`lib/link.js`). The blob's own id waits for
 *  `trusted$` — another person's last room is not a room to open, and the
 *  box must not be asked about it under the wrong name. */
export const current_id = writable(room_in(location.search) ?? null)
/** The id the blob left open, held from module load: the subscriber below
 *  writes `cache.current_id` on its first run, so the blob's own value has to
 *  be read before that can clobber it. */
const boot_id = cache.current_id
/** The first run of the subscriber is the store's own boot, not a move: an
 *  address bar written *during* the island's mount would wake the shell's
 *  seam before there is an island to be on. Nothing is written before
 *  `trusted$` either, so the blob is only edited once it is known whose it
 *  is. */
let booted = false
current_id.subscribe((id) => {
	if (!get(trusted$)) return
	cache.current_id = id
	schedule_cache()
	if (booted) keep_room(id)
	booted = true
})

/** The blob's own room, restored the moment the blob is known to be its
 *  person's — the boot's move, so the address bar is left where it was (as
 *  it always was when the cache seeded the id). A room the address bar names
 *  is a link the person followed, and wins; a room the person moved to before
 *  this landed is theirs too, and is kept. */
trusted$.subscribe(($trusted) => {
	if (!$trusted) return
	const now = get(current_id)
	if (boot_owned && !room_in(location.search) && boot_id && now === null) current_id.set(boot_id)
	else {
		cache.current_id = now
		schedule_cache()
	}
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
	[current_id, trusted$],
	([$id, $trusted], set) => {
		if (!$trusted || !$id) {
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
/** The way to a room a bubble names — `switch_chat` (`store/room.js`),
 *  handed in by the rooms (`notices` below). */
let to_room = null

/** Built on the first of the two things it needs: the rooms' callback, and
 *  the judgement of whose blob this is — the floor is `cache.conversations`,
 *  and a stranger's rows are not a floor for this person's count. Called
 *  from both (`notices` below and `verify` above), so the boot's own view
 *  still reaches the budget before anything watches the rows. */
function open_notices() {
	if (chats || !to_room || !decided) return
	chats = create_chats({
		// What this device already held — the bubble budget's floor
		// (`docs/tavla.md` §5): a room with no cache entry is a dot, never a
		// bubble, so a fresh install shows dots and not a storm.
		knew: cache.conversations,
		speak: create_tab({ open: (id) => id && to_room(id) }),
		open: () => get(current_id),
		front: in_front,
	})
}

export function notices(open_room) {
	if (in_app) return
	to_room = open_room
	open_notices()
}

// ── Reactive views for the components ──────────────────────────────────
/** Has the box answered the list yet? `null` is the same "no view and no
 *  seed" the transcript's boot uses — the drawer reads it so a quiet moment
 *  says "Looking…" instead of "Nothing yet" (docs/ui/plan.md §Owed, T2).
 *  The blob's seeded rows are not an answer: they are another device's last
 *  look, and count only while they are this person's. */
export const conversations_arrived = derived(
	[conversations_view, trusted$],
	([$rows, $trusted]) => $trusted && $rows !== null && (boot_owned || $rows !== boot_rows),
)

/** Sidebar rows: `{ id, title, updated (ms), running }`, newest first. The
 *  blob's rows paint only while the blob is the signed-in person's; the box's
 *  own answer is drawn whoever it is for. */
export const conversations = derived([conversations_view, trusted$], ([$rows, $trusted]) => {
	if (!$trusted || ($rows === boot_rows && !boot_owned)) return []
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

/**
 * **The turns this device watched**, per conversation: the box's own start stamp
 * of the turn in flight (`pending.at`, `turns.rs` — when the answer began), and
 * how long each settled answer took, by node.
 *
 * The length is the box's own arithmetic — the saved message's `at` (the node's
 * own stamp) minus that start — so **no device's clock is ever in the number**.
 * A device that did not watch the turn (a chat opened later, a reload) has no
 * entry, and the strip honestly says less (`lib/work.js::line_of`): a fact on
 * top of the work, never a promise.
 *
 * What the last turn measured is dropped when the next one starts: only the
 * newest answer's length is ever asked for.
 */
const watched = new Map()
/** A turn longer than an hour is not a turn (`proxy.rs`'s three-minute wall,
 *  the reaper) — a number past it is two clocks disagreeing, and no number is
 *  better than a wrong one. */
const TURN_CAP = 3600
const watched_of = (id) => {
	let w = watched.get(id)
	if (!w) watched.set(id, (w = { start: 0, took: new Map() }))
	return w
}

/**
 * **The answer that just landed**, on this device: `{node, ms}`, set the instant
 * a turn this device watched settles.
 *
 * It is not a fact about the box — it is *how fresh* the landing is here, which
 * is what `Work.svelte` reads to play its one tick at the end of a turn and
 * nowhere else. A reload, a chat opened an hour later, a log re-rendered: no
 * entry, no tick. (The strip's `12s` is the box's own arithmetic, above; this is
 * the animation's own clock, and the only place device time is honest.)
 */
export const landed = writable(null)

/** The log: the view's messages, then `pending` as a message, then what this
 *  device still owes the box, then the send on the wire. Every message is
 *  rendered as the box composed it — the owed ones as the device holds them. */
export const messages = derived(
	[transcript, sync.ghosts$, sync.owed$, current_id],
	([$t, $ghosts, $owed, $id]) => {
		if (!$id) return []
		const out = [...($t?.messages || [])]
		const w = watched_of($id)
		if ($t?.pending) {
			// The turn in flight: the box's own start stamp, and the last turn's
			// lengths retired with it.
			if ($t.pending.at && $t.pending.at !== w.start) {
				if (w.start) w.took = new Map()
				w.start = $t.pending.at
			}
			out.push(as_message($t.pending))
		} else if (w.start) {
			// It settled: the newest answer that began after that start is the one
			// it belongs to, and its own stamp says when it landed.
			const answer = [...out]
				.reverse()
				.find((m) => m.role === "assistant" && m.at && m.at >= w.start)
			if (answer) {
				const took = answer.at - w.start
				if (took > 0 && took <= TURN_CAP) w.took.set(answer.node, took)
				// The one tick at the end of a turn (`lib/work.js`'s strip): this
				// device watched it land, and says so once.
				landed.set({ node: answer.node, ms: Date.now() })
			}
			w.start = 0
		}
		if (w.took.size) {
			out.forEach((m, i) => {
				if (m.node && w.took.has(m.node)) out[i] = { ...m, took: w.took.get(m.node) }
			})
		}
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
