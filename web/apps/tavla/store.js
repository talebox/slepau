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

import { SocketDB } from "../../common/stores/socket"
import { make_socket } from "../../common/stores/bridge"
import { fetchE, fetchJson, post_progress } from "@utils/network"
import { create_sync, as_message } from "./lib/sync.js"
import { create_tray } from "./lib/attach.js"
import { load_cache, save_cache } from "./lib/storage.js"
import { mint_id } from "./lib/ids.js"

const DEFAULT_EFFORT = "high"
const API = "/tavla"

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

const conversations_view = socket.subscribeTo("conversations", { init_with: cache.conversations })
const user_view = socket.subscribeTo("user", { init_with: cache.user })

// ── The rules ──────────────────────────────────────────────────────────
const sync = create_sync((body) =>
	fetchJson(`${API}/v1/chat/completions`, { body }).then((r) => r.json()),
)

/** A view arrived (socket or a PATCH reply — one door). Accepted views
 *  are cached whole: thinking is part of them, not something this device
 *  has to keep. */
function on_view(id, v) {
	if (sync.view(id, v) !== v) return
	cache.transcripts[id] = v
	schedule_cache()
}

/** The open conversation's id, or null for a new chat. */
export const current_id = writable(cache.current_id)
current_id.subscribe((id) => {
	cache.current_id = id
	schedule_cache()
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

// ── Reactive views for the components ──────────────────────────────────
/** Sidebar rows: `{ id, title, updated (ms), running }`, newest first. */
export const conversations = derived(conversations_view, ($rows) => {
	const rows = Array.isArray($rows) ? $rows : []
	cache.conversations = rows
	schedule_cache()
	return rows.map((c) => ({ ...c, updated: (c.updated || 0) * 1000 }))
})

/** A turn in flight for the current conversation: the view says so, or
 *  our own send hasn't settled yet. */
export const busy = derived(
	[transcript, sync.ghosts$, current_id],
	([$t, $ghosts, $id]) => !!$id && (!!$t?.pending || $ghosts.has($id)),
)

/** The log: the view's messages, then `pending` as a message, then the
 *  ghost. Every message is rendered as the box composed it. */
export const messages = derived(
	[transcript, sync.ghosts$, current_id],
	([$t, $ghosts, $id]) => {
		if (!$id) return []
		const out = [...($t?.messages || [])]
		if ($t?.pending) out.push(as_message($t.pending))
		const ghost = $ghosts.get($id)
		if (ghost)
			out.push({
				role: "user",
				content: ghost.text,
				attachments: ghost.attachments,
				ghost: true,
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
	// screen). A body that is already a sentence is left exactly as it is.
	const text = (e?.message || String(e)).replace(/^\d{3}\s+/, "")
	if (id) set_in(errors, id, text)
	else console.error(text)
}

/** `fetchE` rejects with "<status> <body>": is this that status? */
const is_status = (e, code) => String(e).startsWith(`${code}`)

function send_failed(id, e) {
	if (is_status(e, 409)) fail(id, "Still answering — give it a beat.")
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

// ── Sidebar toggle (open by default on wide screens) ──────────────────
export const sidebar_open = writable(typeof window !== "undefined" && window.innerWidth > 768)

// ── Navigation ────────────────────────────────────────────────────────
export function new_chat() {
	new_chat_effort.set(null)
	current_id.set(null)
}

export function switch_chat(id) {
	new_chat_effort.set(null)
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
/** A turn on the box: sync's send, with the toast on failure. */
function run(id, text, extra) {
	set_in(errors, id, undefined)
	return sync.send(id, text, extra).then((r) => {
		if (!r.ok) send_failed(id, r.error)
		return r
	})
}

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
	if (!id) {
		id = mint_id()
		current_id.set(id)
	}
	const extra = {}
	if (!born(id)) effort_fields(extra)
	if (files.length) extra.attachments = files
	const sent = await run(id, text, extra)
	if (!sent?.ok) tray.restore(files)
	return sent
}

/** Stop the turn — from any device; the box saves the partial answer. */
export function stop() {
	const id = get(current_id)
	if (!id) return
	fetchE(`${API}/conversations/${id}/turn`, { method: "DELETE" }).catch((e) => fail(id, e))
}

/** Re-generate an assistant message: fork at the question above it. */
export async function retry(msg) {
	const id = get(current_id)
	if (!id || get(busy) || !msg.node) return
	const msgs = get(transcript)?.messages || []
	const i = msgs.findIndex((m) => m.node === msg.node)
	if (i <= 0 || !msgs[i - 1]?.node) return
	await run(id, null, { anchor: { node: msgs[i - 1].node, branch: true } })
}

/**
 * Edit a user message: fork at the message above it and resend. The old
 * thread stays as a branch on the box. The files ride along — an edit that
 * dropped them would quietly change what was asked.
 */
export async function edit_user(msg, text) {
	text = text.trim()
	const files = msg.attachments || []
	const id = get(current_id)
	if ((!text && !files.length) || !id || get(busy) || !msg.node) return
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
 */
export function delete_message(msg) {
	const id = get(current_id)
	if (!id || !msg.node || get(busy)) return
	return patch_conversation(id, { drop: msg.node })
}
