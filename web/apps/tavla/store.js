/**
 * Chat state & turn orchestration against tavla.
 *
 * **The box owns the conversation.** Every conversation is a tree on the
 * box, one per user; this page reads it as views over `/tavla/stream`
 * (`SocketDB`, like every other island): `conversations` is the sidebar,
 * `conversations/<id>` the transcript the chat renders, `turns` what's
 * answering right now, `user` the defaults new chats start at. A save on
 * the box pings the views and every device re-requests — so the same chat
 * on your phone and your laptop is the same chat, and a message sent from
 * one shows up on the other before the first token does.
 *
 * **A turn belongs to the box, not to this page.** POSTing a message
 * starts a turn the box keeps running whether or not the response body
 * stays open. What this page holds while it runs is a *live copy* of the
 * answer, assembled from the SSE events (lib/parts.js, lib/sse.js): either
 * the response of the POST it made, or `GET /conversations/<id>/turn` when
 * it finds a view that says `running` — the box replays what was said so
 * far, marks `caught_up`, and streams the rest. Two devices watching one
 * turn both see the tokens. Stop is a door (`DELETE …/turn`), not a
 * dropped connection.
 *
 * **Composition** (lib/compose.js): the view's messages, then the user
 * message this page sent that the view doesn't carry yet, then the live
 * copy, then anything queued behind it. When the turn ends the box pings
 * the view; once a view arrives that no longer says `running`, the live
 * copy is let go and the view's answer stands in its place — with the
 * reasoning this device watched stashed beside it (`local`), because the
 * box never stores thinking and the other devices never saw it.
 *
 * **Effort lives on the conversation**, on the box (`effort`, and
 * `effort_used` for what the last turn ran with): changing it is a PATCH,
 * and both devices' pickers move. The default for new chats is the `user`
 * view, also a PATCH. The one exception is a chat that doesn't exist yet:
 * its first POST carries the picker's value, and the box records it.
 *
 * localStorage is a cache of the views (lib/storage.js), never the truth.
 */
import { writable, derived, get } from "svelte/store"

import { SocketDB } from "../../common/stores/socket"
import { make_socket } from "../../common/stores/bridge"
import { fetchE, fetchJson } from "@utils/network"
import { create_reveal } from "./lib/reveal.js"
import { all_tools, handle_event, remove_preparing } from "./lib/parts.js"
import { sse_events } from "./lib/sse.js"
import { compose, settled } from "./lib/compose.js"
import { load_cache, save_cache, normalize_messages } from "./lib/storage.js"

export { all_tools, has_running_tool } from "./lib/parts.js"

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
// tavla's stream, by path: the front door and every subdomain door route
// `/tavla/` to the service. Through the bridge inside the app, like media.
const socket = new SocketDB(`${API}/stream`, make_socket)

const conversations_view = socket.subscribeTo("conversations", { init_with: cache.conversations })
const turns_view = socket.subscribeTo("turns", { init_with: [] })
const user_view = socket.subscribeTo("user", { init_with: cache.user })

/** The open conversation's id, or null for a new chat. A chat that has
 *  been sent but not yet named by the box carries a `draft:` id. */
export const current_id = writable(cache.current_id)
current_id.subscribe((id) => {
	cache.current_id = is_draft(id) ? null : id
	schedule_cache()
})

const is_draft = (id) => typeof id === "string" && id.startsWith("draft:")

/** The latest view of each conversation this page has seen, and when. A
 *  live copy only settles against a view that arrived after its turn
 *  began — a stale "not running" from before must not let it go early. */
const views = new Map()
const view_at = new Map()

/**
 * The transcript view of the current conversation. Subscribing to the
 * derived store is what holds the socket subscription; switching chats
 * lets the old one go and takes the new one up.
 */
export const transcript = derived(
	current_id,
	($id, set) => {
		if (!$id || is_draft($id)) {
			set(null)
			return
		}
		const view = socket.subscribeTo(`conversations/${$id}`, { init_with: cache.transcripts[$id] })
		return view.subscribe((v) => {
			if (!v) {
				set(null)
				return
			}
			cache.transcripts[$id] = v
			schedule_cache()
			views.set($id, v)
			view_at.set($id, performance.now())
			set(v)
			on_view($id, v)
		})
	},
	null,
)

// ── What only this page knows yet ──────────────────────────────────────
/** conversation id → the assistant message being streamed here:
 *  { asst, ended, abort } */
const live = writable(new Map())
/** conversation id → user messages sent here the view may not hold yet:
 *  the first in flight, the rest `queued` */
const pending = writable(new Map())
/** conversation id → the last error a turn here hit */
const errors = writable(new Map())

const touch = () => live.update((m) => m)
const { reveal, flush: flush_reveal } = create_reveal(touch)
/** A reveal that doesn't pace: the replay of a turn already underway. */
const snap = (part) => {
	part.text = part.full
	part.segs = []
}

function set_in(store, id, value) {
	store.update((m) => {
		const next = new Map(m)
		if (value === undefined) next.delete(id)
		else next.set(id, value)
		return next
	})
}

// ── Reactive views for the components ──────────────────────────────────
/** Sidebar rows: `{ id, title, updated (ms), running }`, newest first. */
export const conversations = derived(conversations_view, ($rows) => {
	const rows = Array.isArray($rows) ? $rows : []
	cache.conversations = rows
	schedule_cache()
	return rows.map((c) => ({ ...c, updated: (c.updated || 0) * 1000 }))
})

/** Conversation ids with a turn in flight — on the box, or started here
 *  and not yet acknowledged. */
export const busy_ids = derived([turns_view, live], ([$turns, $live]) => {
	const ids = new Set((Array.isArray($turns) ? $turns : []).map((t) => t.conversation))
	for (const [id, entry] of $live) if (!entry.ended) ids.add(id)
	return ids
})

/** True when the *current* conversation has a turn in flight. */
export const busy = derived([current_id, busy_ids], ([$id, $ids]) => ($id ? $ids.has($id) : false))

/** The log: the view, then what this page knows on top of it. */
export const messages = derived(
	[transcript, live, pending, current_id],
	([$t, $live, $pending, $id]) => {
		if (!$id) return []
		return compose({
			view: $t?.messages ?? null,
			pending: $pending.get($id) || [],
			live: $live.get($id)?.asst ?? null,
			local: cache.local,
		})
	},
)

export const error = derived([errors, current_id], ([$errors, $id]) => ($id ? $errors.get($id) ?? null : null))

// ── Effort ─────────────────────────────────────────────────────────────
/** The picker's value for a chat that doesn't exist yet, when it was moved
 *  before the first message; the user's default otherwise. */
const draft_effort = writable(null)

export const user_settings = derived(user_view, ($u) => {
	if ($u) {
		cache.user = $u
		schedule_cache()
	}
	return $u
})

/** What the picker shows: the conversation's effort, or the default. */
export const thinking = derived(
	[transcript, user_settings, current_id, draft_effort],
	([$t, $user, $id, $draft]) => {
		const fallback = $user?.effort || DEFAULT_EFFORT
		if (!$id || is_draft($id)) return $draft || fallback
		return $t?.effort || fallback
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

/** Change the effort: the current conversation's, on the box — or, with no
 *  conversation open, the default new chats start at. */
export async function set_thinking(value) {
	const id = get(current_id)
	if (!id || is_draft(id)) {
		draft_effort.set(value)
		try {
			await fetchJson(`${API}/user`, { method: "PATCH", body: { effort: value } })
		} catch (e) {
			fail(id, e)
		}
		return
	}
	try {
		const view = await fetchJson(`${API}/conversations/${id}`, {
			method: "PATCH",
			body: { effort: value },
		}).then((r) => r.json())
		// The reply is the view: no need to wait for the ping to see it move.
		socket.subs[`conversations/${id}`]?.set(view)
	} catch (e) {
		fail(id, e)
	}
}

// ── Sidebar toggle (open by default on wide screens) ──────────────────
export const sidebar_open = writable(typeof window !== "undefined" && window.innerWidth > 768)

// ── Errors ─────────────────────────────────────────────────────────────
function fail(id, e) {
	const text = e?.message || String(e)
	if (id) set_in(errors, id, text)
	else console.error(text)
}

// ── Navigation ────────────────────────────────────────────────────────
export function new_chat() {
	flush_reveal()
	draft_effort.set(null)
	current_id.set(null)
}

export function switch_chat(id) {
	flush_reveal()
	current_id.set(id)
}

export async function delete_chat(id) {
	const entry = get(live).get(id)
	entry?.abort?.abort()
	set_in(live, id, undefined)
	set_in(pending, id, undefined)
	set_in(errors, id, undefined)
	if (!is_draft(id)) {
		try {
			await fetchE(`${API}/conversations/${id}`, { method: "DELETE" })
		} catch (e) {
			fail(get(current_id), e)
			return
		}
		delete cache.transcripts[id]
		views.delete(id)
	}
	if (get(current_id) === id) {
		const remaining = get(conversations).filter((c) => c.id !== id)
		if (remaining.length > 0) switch_chat(remaining[0].id)
		else new_chat()
	}
}

// ── The view arriving: attach, settle, drain ──────────────────────────
function on_view(id, view) {
	const entry = get(live).get(id)
	if (view.running && !entry) {
		// Answering somewhere — maybe this page, before a reload; maybe
		// another device. Follow it.
		attach(id)
		return
	}
	if (settled(view, entry)) settle(id, entry)
	if (!view.running) drain(id)
}

/** The turn is over and the view carries the answer: keep what this device
 *  saw the model think, and let the live copy go. */
function settle(id, entry) {
	const { asst } = entry
	if (asst.node) {
		normalize_messages([asst])
		const has_reasoning = (asst.parts || []).some((p) => p.kind === "reasoning")
		if (has_reasoning || asst.stopped) {
			cache.local[asst.node] = { parts: asst.parts, stopped: asst.stopped }
			schedule_cache()
		}
	}
	set_in(live, id, undefined)
}

/** Nothing is answering: the message queued behind the last turn goes. */
function drain(id) {
	if (get(live).has(id)) return
	const q = get(pending).get(id) || []
	const next = q.find((m) => m.queued)
	if (!next) return
	next.queued = false
	set_in(pending, id, q)
	run_turn(id, [{ role: "user", content: next.content }], null)
}

// ── Turns ─────────────────────────────────────────────────────────────
export function stop() {
	const id = get(current_id)
	if (!id) return
	const entry = get(live).get(id)
	if (is_draft(id)) {
		// Not named yet: the box hasn't told us where it lives, so the only
		// handle we have is our own request.
		entry?.abort?.abort()
		return
	}
	fetchE(`${API}/conversations/${id}/turn`, { method: "DELETE" }).catch((e) => fail(id, e))
}

export function send(text) {
	if (!text.trim()) return
	let id = get(current_id)
	if (!id) {
		id = `draft:${Date.now().toString(36)}`
		current_id.set(id)
	}
	const q = [...(get(pending).get(id) || [])]
	const msg = { role: "user", content: text }
	if (get(busy_ids).has(id)) {
		// Answering already: queued, sent when the turn ends (here, or
		// wherever it's being answered — the view's `running` flipping is
		// what drains).
		msg.queued = true
		q.push(msg)
		set_in(pending, id, q)
		return
	}
	q.push(msg)
	set_in(pending, id, q)
	return run_turn(id, [msg], null)
}

/** Remove a queued user message. */
export function delete_queued(msg) {
	const id = get(current_id)
	if (!id) return
	const q = (get(pending).get(id) || []).filter((m) => m !== msg)
	set_in(pending, id, q.length ? q : undefined)
}

/** Re-generate an assistant message: fork at the question above it. */
export async function retry(msg) {
	const id = get(current_id)
	if (!id || is_draft(id) || get(busy_ids).has(id)) return
	const msgs = get(transcript)?.messages || []
	const i = msgs.indexOf(msg)
	if (i <= 0) return
	const prev = msgs[i - 1]
	if (!prev?.node) return
	await run_turn(id, [], { node: prev.node, branch: true })
}

/**
 * Remove a single message from the conversation, on the box. A question
 * takes its answer with it; what came after moves onto a new branch.
 */
export async function delete_message(msg) {
	const id = get(current_id)
	if (!id) return
	if (!msg.node) {
		delete_queued(msg)
		return
	}
	if (is_draft(id) || get(busy_ids).has(id)) return
	try {
		const view = await fetchJson(`${API}/conversations/${id}`, {
			method: "PATCH",
			body: { drop: msg.node },
		}).then((r) => r.json())
		socket.subs[`conversations/${id}`]?.set(view)
	} catch (e) {
		fail(id, e)
	}
}

/**
 * Edit a user message: fork at the message above it and resend. The old
 * thread stays as a branch on the box.
 */
export async function edit_user(msg, text) {
	if (!text.trim()) return
	const id = get(current_id)
	if (!id || is_draft(id) || get(busy_ids).has(id)) return
	const msgs = get(transcript)?.messages || []
	const i = msgs.indexOf(msg)
	if (i === -1) return
	const prev = msgs[i - 1]
	const user_msg = { role: "user", content: text }
	set_in(pending, id, [user_msg])
	await run_turn(id, [user_msg], { node: prev?.node ?? "", branch: true })
}

/** Add the effort for a chat that doesn't exist yet: the box records it. */
function effort_fields(body) {
	const effort = get(thinking)
	if (effort === "off") body.enable_thinking = false
	else {
		body.enable_thinking = true
		body.reasoning_effort = effort
	}
}

/**
 * Start a turn on the box and follow it. `to_send` is what's new — the
 * user message, or nothing for a retry — and `anchor` where it goes when
 * it isn't simply the end of the conversation.
 */
async function run_turn(id, to_send, anchor) {
	if (get(live).has(id)) return
	set_in(errors, id, undefined)

	const body = { messages: to_send.map((m) => ({ role: m.role, content: m.content })), stream: true }
	if (is_draft(id)) effort_fields(body)
	else body.conversation = id
	if (anchor) body.anchor = anchor

	const entry = open_live(id)
	try {
		// Plain `fetch`, not `fetchE`: this is a streamed SSE body.
		const res = await fetch(`${API}/v1/chat/completions`, {
			method: "POST",
			headers: { "Content-Type": "application/json" },
			body: JSON.stringify(body),
			signal: entry.abort.signal,
		})
		if (res.status === 409) {
			// Somebody else got there first: the message waits its turn.
			set_in(live, id, undefined)
			const q = (get(pending).get(id) || []).map((m) => ({ ...m, queued: true }))
			set_in(pending, id, q)
			return
		}
		if (!res.ok) throw new Error(`HTTP ${res.status}: ${await res.text()}`)
		await consume(id, entry, res, false)
	} catch (e) {
		if (e.name === "AbortError") entry.asst.stopped = true
		else fail(current_of(id), e)
	} finally {
		close_live(current_of(id), entry)
	}
}

/** Follow a turn the box is already answering. */
async function attach(id) {
	const entry = open_live(id)
	try {
		const res = await fetch(`${API}/conversations/${id}/turn`, { signal: entry.abort.signal })
		if (res.status === 404) {
			// Over between the view and now; the next view has the answer.
			set_in(live, id, undefined)
			return
		}
		if (!res.ok) throw new Error(`HTTP ${res.status}: ${await res.text()}`)
		await consume(id, entry, res, true)
	} catch (e) {
		if (e.name !== "AbortError") fail(id, e)
	} finally {
		close_live(id, entry)
	}
}

function open_live(id) {
	const entry = {
		asst: { role: "assistant", content: "", parts: [] },
		ended: false,
		started: performance.now(),
		abort: new AbortController(),
	}
	set_in(live, id, entry)
	return entry
}

/** A draft's id becomes real when the box names it; the live copy and the
 *  pending message move with it. */
const renamed = new Map()
const current_of = (id) => renamed.get(id) || id

function rename(from, to) {
	if (from === to || !is_draft(from)) return
	renamed.set(from, to)
	const l = get(live).get(from)
	const p = get(pending).get(from)
	live.update((m) => {
		const next = new Map(m)
		next.delete(from)
		if (l) next.set(to, l)
		return next
	})
	pending.update((m) => {
		const next = new Map(m)
		next.delete(from)
		if (p) next.set(to, p)
		return next
	})
	if (get(current_id) === from) current_id.set(to)
	draft_effort.set(null)
}

/** Fold a turn's SSE into the live copy until the stream closes. */
async function consume(id, entry, res, replaying) {
	const { asst } = entry
	for await (const event of sse_events(res.body)) {
		if (event.event === "anchor") {
			try {
				const a = JSON.parse(event.data)
				if (a.conversation && a.conversation !== current_of(id)) rename(id, a.conversation)
			} catch {}
			continue
		}
		if (event.event === "caught_up") {
			replaying = false
			continue
		}
		if (event.event === "turn_end") {
			try {
				const t = JSON.parse(event.data)
				asst.node = t.node || undefined
				if (t.stopped) asst.stopped = true
			} catch {}
			entry.ended = true
			continue
		}
		handle_event(asst, event, replaying ? snap : reveal)
		touch()
	}
}

/** The stream closed: tidy the live copy, and let it go if the view has
 *  already caught up (otherwise `on_view` will, when it does). */
function close_live(id, entry) {
	flush_reveal()
	// Placeholder chips (from the "[Using tools: …]" announcement) that were
	// never claimed by a tool_start are UI artifacts, not cancelled calls
	remove_preparing(entry.asst)
	// Any tool still in flight when the stream ends was cancelled
	for (const t of all_tools(entry.asst)) if (!t.done) t.stopped = true
	entry.ended = true
	// The pending message is the view's now (or never made it): either way
	// it isn't in flight.
	const q = (get(pending).get(id) || []).filter((m) => m.queued)
	set_in(pending, id, q.length ? q : undefined)
	touch()
	const view = views.get(id)
	const fresh = (view_at.get(id) ?? 0) >= entry.started
	if (fresh && settled(view, entry)) settle(id, entry)
	if (fresh && view && !view.running) drain(id)
}
