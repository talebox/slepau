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
 * (`conversations/<id>` = `{seq, messages, pending}` plus the page's edges —
 * `before`/`has_before`/`has_after` when the read was bounded, `docs/tavla.md`
 * §3 — `pending` message-shaped, thinking included). Every save pings, every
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
import { make_socket, in_app, on_resume } from "../../../common/stores/bridge"
import { user_promise } from "@stores/user"
import { app_base } from "@utils/base"
import { fetchE, fetchJson } from "@utils/network"
import { create_sync, as_message, set_in } from "../lib/sync.js"
import { PAGE, absorb as absorb_answer, around, create_copy, drawn_of, held_of, holds, holds_tail } from "../lib/messages.js"
import { cached } from "../lib/paging.js"
import { load_cache, save_cache, empty_cache, belongs_to, forget_cache } from "../lib/storage.js"
import { room_in, room_path } from "../lib/link.js"
import { DOOR_PLAIN } from "../lib/rooms.js"
import { create_chats } from "../lib/notices.js"
import { any_unread } from "../../../common/utils/news.js"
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
export const socket = new TavlaDB(`${API}/stream`, make_socket, {
	// In the shell the socket is the bridge's over Tauri IPC, and the core
	// never closes one it carries: a resume has no `on_open` to re-ask the
	// open reads, so `on_resume` below does it (`SocketDB.carried`).
	carried: in_app,
})

/**
 * Back from the shell's freeze — her answer's ping was dropped while the page
 * was away, and a carried socket can never hear its wire lapse, so the
 * transcript asks again (`SocketDB.wake` → `refresh`). The browser's own
 * edge (`visibilitychange`/`focus`) is the same call, inside the store.
 */
on_resume(() => socket.wake())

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
	const held =
		!!cache.user ||
		cache.conversations.length > 0 ||
		Object.keys(cache.transcripts).length > 0 ||
		Object.keys(cache.owed ?? {}).length > 0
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

/** A view arrived (socket or a PATCH reply — one door). An accepted view is
 *  cached as the read it arrived as: the box's own seams ride it
 *  (`before`/`has_before`/`has_after`), so a page is kept as the page it says
 *  it is — and `at`, this device's own stamp of when it arrived, is the
 *  cache's eviction order and nothing else (`lib/storage.js::trim_cache`). It
 *  is weighed into the conversation's copy too (`lib/messages.js`), which is
 *  the same answer read for the window it can draw; thinking is part of both.
 *
 * **A page is a read of history, never a view.** The socket hands every answer
 * for a conversation's resource to its subscription
 * (`common/stores/socket.ts`: `subs[resource].set(value)` — an ask's reply and
 * a subscription's own answer are one value there), so the page the log's
 * window asked for (`{"around", "limit"}`, `has_after` true) arrives down this
 * same door. Weighing it into the copy is right — that is where the window
 * draws from — but letting it *be* the transcript is not: the tail is the
 * newest page, and `close_window` promises the log that **the tail is a state,
 * not an address** (`Log.svelte::check_seams`). A device whose transcript had
 * become a page would draw old history the moment a reader reached the bottom
 * — the walk down that could never arrive (the owner's report, 2026-11-02: on
 * the way back to the newest, the very end snapped the scroll up and looped).
 * So an answer that does not hold the tail is kept where it belongs: in the
 * copy, for the window (`lib/messages.js::holds_tail`). */
export function on_view(id, v) {
	if (!holds_tail(v)) {
		absorb(id, v)
		return
	}
	if (sync.view(id, v) !== v) return
	absorb(id, v)
	cache.transcripts[id] = { ...v, at: Date.now() }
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
	// **What this device still owes the box survives a reload.** The blob is
	// known to be this person's now, so the queue comes back with their
	// conversations (`lib/sync.js`'s `restore`), and every later change is
	// written back a beat after it happens — a message typed with no box is
	// never a thing a restart can lose (docs/offline.md, docs/tavla.md §9).
	sync.restore(cache.owed)
	sync.owed$.subscribe(($owed) => {
		cache.owed = Object.fromEntries($owed)
		schedule_cache()
	})
	// Ask the box for the queue now: a boot that is already online should not
	// wait for the next turn to send what yesterday's radio dropped. A refusal
	// still shows on the message itself (`failed`), so nothing is swallowed.
	sync.drain()
})

/**
 * Where this island lives — `/app/tavla` in the shell, the same answer the
 * shell routes by and the rooms read (`web/common/utils/base.js`). The bar may
 * only be written when it shows *this* page (`keep_room`).
 */
const BASE = app_base("tavla")

/**
 * The address bar names the room on screen, and follows every switch: a
 * notice's link is this app's one deep link (`docs/tavla.md` §6), so what is
 * in the bar is what is in front of you — and "copy link address" links to
 * the room, not to whatever was open when it was copied.
 *
 * **Only while the bar is tavla's own page.** This subscription is the
 * module's, and the island is not: the shell destroys the Svelte root on a
 * crossing, never the module graph (`apps/talebox/shell.js`), so this runs
 * for as long as the page lives — with chunk on screen and its URL in the bar.
 * `lib/link.js::room_path` is the rule: off tavla's page it answers nothing,
 * and no `?c=` is stamped onto somebody else's address bar.
 *
 * `replaceState`, never `push`: the back button is the page's, and the drawer
 * is not the browser's history.
 */
function keep_room(id) {
	try {
		const want = room_path(location.pathname, id, BASE)
		if (!want || want === location.pathname + location.search) return
		history.replaceState(history.state, "", want)
	} catch (err) {
		// The bar says what is in front of you; a refusal that goes unseen is a
		// bar that lies about the room on screen (`app/src/bridge.js` logs its
		// own the same way).
		console.error("tavla: history.replaceState was refused — the bar does not name the room:", err)
	}
}

/**
 * **How much of a conversation's tail the log opens on** — the value every
 * transcript request carries (`transcript`, below), so the read is a **page**
 * rather than the whole path: the newest `TAIL` displayed messages,
 * `has_after: false`, the running turn's `pending` riding it, and its own
 * `before`/`has_before` saying whether the read holds more above
 * (`docs/tavla.md` §3).
 *
 * **One page**, the box's own screenful and the width a jump's window asks for
 * (`lib/messages.js::PAGE`), so "how much is drawn" has one number in the app:
 * the log opens on a page, and a window is a page around a key.
 *
 * What it buys is the wire, never the box's own work: the box still folds the
 * conversation to answer a page (`view::project_tail_window`), but what rides
 * each ping is that page instead of the whole path, where the heaviest chat in
 * the owner's store answered ≈149 KiB per device per ping — four a second while
 * a turn ran (the size is an estimate from the serde shape, not a served
 * response). What it costs is everything above
 * the page: the drawn list's top edge is cut mid-history, so the log says where
 * its edges stand (`store/views.js::edges`) and asks for the page above when a
 * reader wants it (`open_window`; `close_window` is the way back).
 */
export const TAIL = PAGE

/**
 * The transcript of the current conversation. Holding the socket
 * subscription is what requests the view, and re-requests it on every
 * ping and on reconnect (rule 3) — **with `TAIL` as the read's value**, so
 * the refetch asks for the newest page rather than the whole path for the
 * whole life of the subscription (`common/stores/socket.ts::subscribeTo`'s
 * `value`). What renders is what sync holds; the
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
		const raw = socket.subscribeTo(`conversations/${$id}`, {
			value: JSON.stringify({ limit: TAIL }),
		})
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
/** **The room on screen**, handed in the same way (`store/room.js`'s
 *  `shown_room`): the count's `open` is the room being *looked at*, and the
 *  rooms own what is drawn — the views must not import them back. */
let to_shown = null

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
		open: () => to_shown?.() ?? null,
		front: in_front,
		// **Who the room's people are to this page**: a notice's sentence reads
		// the room's others from `members` (`lib/notices.js::words`), and only
		// the signed-in name tells them from `me` — the title alone cannot
		// (`lib/rooms.js::named_room`). `open_notices` runs under `decided`,
		// which `verify` sets with `me` in the same breath.
		me: me ?? "",
	})
}

export function notices(open_room, room_shown) {
	if (in_app) return
	to_room = open_room
	to_shown = room_shown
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

/**
 * **Does the member have anything waiting anywhere?** — this island's one bit
 * of news, and the whole of the bold gear the shell hangs off it
 * (`@utils/news`, `docs/ui/chrome.md` "Home is the machine unfolded"). It is
 * read off `conversations` — the same view the drawer draws and the notice
 * counts — so home's gear, the drawer's dots and the tab's count are one
 * answer, and the box's own (`slepau/tavla/src/conversation/view.rs::unread`)
 * is the member's on every device at once.
 */
export const unread = derived(conversations, ($rows) => any_unread($rows))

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

// ── The copy, and the window over it ──────────────────────────────────
/**
 * **The device's copy of each conversation** (`lib/messages.js`): the messages
 * it has seen, keyed by node key, and the stretches of order the box has
 * vouched for. Every accepted answer is weighed in — the subscription's whole
 * view, a `PATCH` reply, a page — and nothing ever un-says a message: a node's
 * text is immutable (`docs/tavla.md` §3), so only the order, `head`, `pending`
 * and `seq` move.
 *
 * It is a second copy on purpose, and the app draws from it only the day a
 * window stands: **with no window, what is drawn is the tail's own list,
 * untouched** ([`drawn`]). A page is a read of history, never a view, so rule
 * 1's wholesale replace and rule 2's `seq` guard do not apply to it
 * (`docs/tavla_sync.md`).
 */
const copies$ = writable(new Map())

/**
 * **The anchor** — `null` while the reader is at the tail, a node key once a
 * window is opened around one ([`open_around`]): the key [`drawn`] takes its
 * slice around. Held per conversation, and a chat switch drops the window the
 * chat being left had open — entering a conversation lands at its tail,
 * exactly as the acts menu, an opened ledger and the selection do
 * (`App.svelte::close_transients`).
 */
const anchors$ = writable(new Map())
export const anchor = derived([anchors$, current_id], ([$anchors, $id]) =>
	$id ? $anchors.get($id) ?? null : null,
)
let anchored_in = null
current_id.subscribe(($id) => {
	if (anchored_in === $id) return
	if (anchored_in) set_in(anchors$, anchored_in, undefined)
	anchored_in = $id
})

/** Weigh one answer into a conversation's copy: the page [`open_around`] just
 *  read, and every view `on_view` accepted. **A window the answer no longer
 *  holds is gone with it**: a key the newest read dropped (a delete, a fork
 *  moves the read) is not an address any more, and the log falls back to the
 *  tail rather than standing on a key nothing holds. The ask itself is not a
 *  failure then — the box answered, and what it said is that the node is off
 *  the read — so nothing is said; a *refused* ask is said by [`open_around`]. */
function absorb(id, answer) {
	if (!id || !answer) return
	const copy = absorb_answer(get(copies$).get(id) ?? create_copy(), answer)
	set_in(copies$, id, copy)
	const anchored = get(anchors$).get(id)
	if (anchored && !holds(copy, anchored)) set_in(anchors$, id, undefined)
}

/** The copy of the conversation on screen, or null when none was ever read. */
const copy_of = (id) => (id ? get(copies$).get(id) ?? null : null)

/**
 * **The sentence for a window that did not open** is said where this app says
 * failures: `store/errors.js::fail` — the toast, one sentence per conversation.
 * That module imports this one, so the door is handed in as a callback rather
 * than imported back — the break `notices(open_room)` below makes for the
 * `store → room → store` cycle, made again for `store → errors → store`. The
 * default says it on the console, so a refusal is never swallowed however this
 * file is reached (a boot before the toast is wired).
 */
let say = (id, error) => console.error(`tavla: ${id}: ${error}`)
export function failures_said_by(fail) {
	say = fail
}

/**
 * **Ask the door for the page around a node key** — the read with a value
 * (`{"around", "limit"}`, `docs/tavla.md` §3), the shape the ask in
 * [`search_chats`] below is made in and for the same reason: it is an ask, never
 * the subscription. The subscription stays the tail (`transcript`); a page is
 * weighed into the copy and its key becomes the anchor, so the log draws a
 * window around it ([`drawn`]).
 *
 * Answers whether the key is now drawn. **A key the box does not draw fails
 * loudly, never silently to the tail**: the door's error names the key (*No
 * message <key> in this conversation*), and that sentence is said
 * ([`failures_said_by`]) — the reply bar that sent a tap here already reads the
 * target's own `gone` (`lib/reply.js`).
 */
export async function open_around(id, key, limit = PAGE) {
	if (!id || !key) return false
	let page = null
	try {
		const [answer] = await socket.send_promise({
			resource: `conversations/${id}`,
			value: JSON.stringify({ around: key, limit }),
		})
		page = answer
	} catch (error) {
		// `send_promise` rejects with `[value, …]` (`common/stores/socket.ts`): the
		// value is the box's own sentence. A failure with no sentence of its own
		// still gets one — the one thing this door may not do is be quiet.
		say(id, (Array.isArray(error) ? error[0] : error) || "Couldn't open that message.")
		return false
	}
	absorb(id, page)
	if (!holds(copy_of(id) ?? create_copy(), key)) {
		// An answer with none of the key in it. The door says this same sentence
		// for the same condition (`slepau/tavla`'s socket, `docs/tavla.md` §3).
		say(id, `No message ${key} in this conversation`)
		return false
	}
	set_in(anchors$, id, key)
	return true
}

/** The window opener the log's jump hands in (`lib/jump.js::to_node`): the
 *  conversation on screen's page around `key`. */
export const open_window = (key) => open_around(get(current_id), key)

/**
 * **Grow the drawn page one step toward a side** — the seam's one door
 * (`lib/paging.js::seam` says when, `Log.svelte::fill` lands it), and the place
 * the two tiers stand.
 *
 * **First the copy this device already holds** ([`cached`]): growing the page
 * around `key` onto rows the copy already has is an *address* changing, not a
 * read — so the anchor moves and nothing is asked of the box
 * (`lib/messages.js::around` re-slices the copy). That is what makes a second
 * walk over visited history instant, and it is the same reading
 * [`close_window`] makes: a page is a read of history, never a view.
 *
 * **Then the box** (only when the copy's own run ends at the edge): the page
 * around the edge key, merged into the copy as any page is. A refusal is said
 * by [`open_around`] (`store/errors.js`), and the log keeps its place either
 * way — the reader has not lost anything, the next approach asks again.
 *
 * Answers whether the page moved — a slide from the copy answers `true` as
 * surely as a page from the box — so a caller can tell a grown seam from one
 * the box refused.
 */
export async function grow_window(side, key, limit = PAGE) {
	const id = get(current_id)
	if (!id || !key) return false
	if (cached(copy_of(id) ?? create_copy(), key, side, limit)) {
		set_in(anchors$, id, key)
		return true
	}
	return open_around(id, key, limit)
}

/**
 * **Back to the newest** — [`open_window`]'s counterpart, and deliberately the
 * smallest thing that can answer for it: the window is an *address*, not a
 * read, so closing it is forgetting the address (`lib/messages.js`: a page is a
 * read of history, never a view).
 *
 * Nothing is asked of the box. The subscription is the tail and has been kept
 * whole while the reader was parked — every ping re-requested it and `on_view`
 * weighed each answer in — so what the log draws on the way out is the newest
 * page this device already holds; and the log's own autoscroll lands there
 * (`lib/autoscroll.js`'s parked state, left on `$anchor` falling back to null).
 */
export function close_window(id = get(current_id)) {
	if (id) set_in(anchors$, id, undefined)
}

/**
 * **What the log draws.** No window stands: the tail, verbatim — the very list
 * that answer carried (`store/views.js::messages`: the tail page's own messages,
 * with the live edge under them), same order, same objects, so a log with no
 * window is today's log. A window: the bounded slice around the anchor
 * (`lib/messages.js::drawn_of`), and under it the live edge's own rows **where
 * the window holds the tail** — the box's own rule for `pending`
 * (`docs/tavla.md` §3), and the only place those rows are really next to the
 * list they follow. Where the path continues past either edge is [`edges`].
 */
export const drawn = derived(
	[messages, copies$, anchor, current_id],
	([$tail, $copies, $anchor, $id]) =>
		drawn_of($tail, $id ? $copies.get($id) ?? null : null, $anchor),
)

/**
 * **Everything this device holds for the conversation on screen**
 * (`lib/messages.js::held_of`): the copy's messages and the tail's live edge,
 * in the box's order — never only what is drawn.
 *
 * It is the list selection reads (`lib/selection.js`): a pick is a node key and
 * it survives a page swap, so the count must not be taken over [`drawn`] — a
 * window moving is an address changing, not the conversation shrinking — while
 * *which* of the picks nobody can see is a question answered against [`drawn`]
 * (`lib/selection.js::off_screen`).
 */
export const held = derived([messages, copies$, current_id], ([$tail, $copies, $id]) =>
	held_of($tail, $id ? $copies.get($id) ?? null : null),
)

/**
 * **Where the drawn list's edges stand.** A window: `lib/messages.js::around`'s
 * own `before`/`has_before`/`has_after` for the slice on screen. No window: the
 * tail answer's own — the drawn list *is* that answer's `messages`
 * (`lib/messages.js::drawn_of`), so its edges are the answer's, and since the
 * tail is a page too ([`TAIL`]) they say the truth: `has_before` says the read
 * holds more above, and `before` is the **message** just above it, as the box sends
 * it (`view.rs::Window`) — the `{key, message}` shape
 * `lib/messages.js::predecessor` gives a window's own edge, and what
 * `lib/time.js::day_labels` and `lib/runs.js::time_marks` read so a boundary row
 * is never claimed for a message this device cannot see. An answer that named
 * only a key is `{key, message: null}`: the key is still the fact that something
 * stands above.
 *
 * A whole view — a read with no value, or any answer from a box that predates
 * the page — carries the edges of a read that *is* the whole history: nothing
 * above, nothing below (`docs/tavla.md` §3).
 */
export const edges = derived(
	[transcript, copies$, anchor, current_id],
	([$t, $copies, $anchor, $id]) => {
		const win = $anchor && $id ? around($copies.get($id) ?? null, $anchor) : null
		if (win) return { before: win.before, has_before: win.has_before, has_after: win.has_after }
		// The tail answer's own predecessor, as the box spells it: the **message**
		// just above the page (`view.rs::Window`, absent on a whole read), so the key
		// and the message come from the one fact.
		const above = $t?.before ?? null
		const message = above && typeof above === "object" ? above : null
		return {
			before: above
				? { key: message ? (message.node ?? null) : above, message }
				: null,
			has_before: !!$t?.has_before,
			has_after: !!$t?.has_after,
		}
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

// ── A message standing on its own (`view::ReplyView`) ─────────────────
/**
 * **The message a node key names**, in the shape a reply bar wears —
 * `{node, gone, author, preview}`, the box's own `view::ReplyView`. It is
 * the ask behind the card a `/x/{key}` link renders inside another record
 * (`InlineMessage.svelte`, through `store/views.js`'s socket).
 *
 * An **ask**, never a subscription, for the same reason [`search_chats`] is:
 * an answer belongs to the key that asked for it. The box walks only the
 * caller's own conversations (`view::node_view`), so a key in somebody
 * else's chat answers `gone` — the same shape a deleted target wears, and
 * never a word about whether it exists.
 *
 * A socket that refused or never answered resolves `null`: the card says
 * nothing and the resolution falls back to the plain link, rather than a
 * sentence this file would have to invent.
 */
export async function node_view(key) {
	if (!key) return null
	try {
		const [view] = await socket.send_promise({ resource: `messages/${key}` })
		return view ?? null
	} catch {
		return null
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
