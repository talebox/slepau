/**
 * Chat state & turn orchestration against tavla.
 *
 * **The box owns the conversation.** Every conversation is a tree on the
 * box, one per user; this page reads it as views over `/tavla/stream`
 * (`SocketDB`, like every other island): `conversations` is the sidebar
 * (each row says whether it's `running`), `conversations/<id>` the
 * transcript the chat renders, `user` the defaults new chats start at.
 * Every save on the box bumps the transcript's `seq` and pings the views,
 * and every device re-requests — so the same chat on your phone and your
 * laptop is the same chat, and a message sent from one shows up on the
 * other before the first token does.
 *
 * **A turn is a log on the box, read over the same socket.** POSTing a
 * message registers the turn and saves the question; the box replies at
 * once with where it went (`{conversation, node, seq}`) and keeps answering
 * on its own. What this page holds while it runs is a *live copy* of the
 * answer, folded from the turn's event log (`turns/<id>`, lib/parts.js):
 * asking for it gets a snapshot of everything said so far, and each event
 * after is broadcast with its index — a gap means ask for the snapshot
 * again. Two devices watching one turn both see the tokens; a view that
 * says `running` with no live copy here is a turn started somewhere else,
 * and this page follows it the same way. Stop is a door (`DELETE …/turn`),
 * from any device.
 *
 * **Identity is ids, causality is seq — never text, never clocks.** A
 * message this page sent is shown from its own copy until the box names
 * its node (the POST's reply) and a view carries a message with that node
 * (lib/compose.js). The live copy is let go when a view arrives that no
 * longer says `running` and whose `seq` is past the save that started the
 * turn: `turn_end` says the answer is done, the view says it is saved, and
 * only the view settles. The reasoning this device watched is stashed
 * beside the view's answer (`local`), because the box never stores thinking
 * and the other devices never saw it. Messages typed while a turn runs wait
 * in a queue and go when the view says nothing is running.
 *
 * **New chats are named here.** The id is minted on this page (a proquint,
 * lib/ids.js) and the box creates the conversation under it on the first
 * POST — which carries the picker's effort, so the box records it. From
 * then on effort lives on the conversation (`effort`, and `effort_used` for
 * what the last turn ran with): changing it is a PATCH, and both devices'
 * pickers move. The default for new chats is the `user` view, also a PATCH.
 *
 * localStorage is a cache of the views (lib/storage.js), never the truth.
 */
import { writable, derived, get } from "svelte/store"

import { SocketDB } from "../../common/stores/socket"
import { make_socket } from "../../common/stores/bridge"
import { fetchE, fetchJson } from "@utils/network"
import { create_reveal } from "./lib/reveal.js"
import { all_tools, handle_event, remove_preparing } from "./lib/parts.js"
import { compose, settled } from "./lib/compose.js"
import { load_cache, save_cache, normalize_messages } from "./lib/storage.js"
import { mint_id } from "./lib/ids.js"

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
//
// A ping — a bare `{resource}`, no id, no value — is the box saying it
// saved something of ours. `SocketDB` only turns the gear for one; what a
// ping *means* is each island's to decide, and here every one means "ask
// again": the sidebar after a save, the transcript after every save of its
// conversation, `user` when the default moves. Without this the page holds
// each view as it was first fetched. A turn's events come *with* a value
// and need nothing from us here: `SocketDB` sets them on the `turns/<id>`
// store and `follow` folds them.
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

/** Ids minted here whose first POST hasn't come back: the box doesn't
 *  know them yet, so their first POST carries the effort and nothing is
 *  PATCHed or DELETEd under them. */
const unborn = new Set()

/** The open conversation's id, or null for a new chat. */
export const current_id = writable(cache.current_id)
current_id.subscribe((id) => {
	cache.current_id = id && !unborn.has(id) ? id : null
	schedule_cache()
})

/** The latest view of each conversation the socket has delivered. */
const views = new Map()

/**
 * The transcript view of the current conversation. Subscribing to the
 * derived store is what holds the socket subscription; switching chats
 * lets the old one go and takes the new one up.
 */
export const transcript = derived(
	current_id,
	($id, set) => {
		if (!$id) {
			set(null)
			return
		}
		// The cache's copy is shown, but it is last-known, not news: only a
		// view the socket delivers gets to attach, settle or drain.
		const cached = cache.transcripts[$id]
		const view = socket.subscribeTo(`conversations/${$id}`, { init_with: cached })
		return view.subscribe((v) => {
			if (!v) {
				set(null)
				return
			}
			if (v !== cached) {
				cache.transcripts[$id] = v
				schedule_cache()
				views.set($id, v)
				on_view($id, v)
			}
			set(v)
		})
	},
	null,
)

// ── What only this page knows yet ──────────────────────────────────────
/** conversation id → the answer being followed here:
 *  { asst, ended, stopped, start_seq, cursor, ready, unfollow,
 *    posting, posted, stop_requested } */
const live = writable(new Map())
/** conversation id → user messages sent here the view may not hold yet:
 *  the first in flight, the rest `queued` */
const pending = writable(new Map())
/** conversation id → the last error a turn here hit */
const errors = writable(new Map())

const touch = () => live.update((m) => m)
const touch_pending = () => pending.update((m) => m)
const { reveal, flush: flush_reveal } = create_reveal(touch)
/** A reveal that doesn't pace: the snapshot of a turn already underway. */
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

/** Is a turn in flight for this conversation — followed here, or running
 *  by the last the box told us? */
function answering(id) {
	return (
		get(live).has(id) ||
		!!views.get(id)?.running ||
		!!get(conversations).find((c) => c.id === id)?.running
	)
}

// ── Reactive views for the components ──────────────────────────────────
/** Sidebar rows: `{ id, title, updated (ms), running }`, newest first. */
export const conversations = derived(conversations_view, ($rows) => {
	const rows = Array.isArray($rows) ? $rows : []
	cache.conversations = rows
	schedule_cache()
	return rows.map((c) => ({ ...c, updated: (c.updated || 0) * 1000 }))
})

/** True when the *current* conversation has a turn in flight. */
export const busy = derived(
	[current_id, live, transcript],
	([$id, $live, $t]) => !!$id && ($live.has($id) || !!$t?.running),
)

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

/** Change the effort: the current conversation's, on the box — or, with no
 *  conversation open, the default new chats start at. */
export async function set_thinking(value) {
	const id = get(current_id)
	if (!id || unborn.has(id)) {
		new_chat_effort.set(value)
		if (id) return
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

/** `fetchE` rejects with "<status> <body>": is this that status? */
const is_status = (e, code) => String(e).startsWith(`${code}`)

// ── Navigation ────────────────────────────────────────────────────────
export function new_chat() {
	flush_reveal()
	new_chat_effort.set(null)
	current_id.set(null)
}

export function switch_chat(id) {
	flush_reveal()
	new_chat_effort.set(null)
	current_id.set(id)
}

/** Name a conversation, on the box: the sidebar shows it on every device.
 *  Empty clears the name, and the first question is the title again. */
export async function rename_chat(id, title) {
	if (unborn.has(id) || answering(id)) return
	try {
		const view = await fetchJson(`${API}/conversations/${id}`, {
			method: "PATCH",
			body: { title },
		}).then((r) => r.json())
		socket.subs[`conversations/${id}`]?.set(view)
	} catch (e) {
		fail(id, e)
	}
}

export async function delete_chat(id) {
	const entry = get(live).get(id)
	if (entry) {
		// Let the box register the turn before asking it to stop, so the
		// answer doesn't land in a conversation that's gone.
		if (entry.posting) await entry.posted
		if (!entry.ended && !unborn.has(id)) {
			await fetchE(`${API}/conversations/${id}/turn`, { method: "DELETE" }).catch(() => {})
		}
		entry.unfollow?.()
	}
	set_in(live, id, undefined)
	set_in(pending, id, undefined)
	set_in(errors, id, undefined)
	if (!unborn.has(id)) {
		try {
			await fetchE(`${API}/conversations/${id}`, { method: "DELETE" })
		} catch (e) {
			fail(get(current_id), e)
			return
		}
	}
	unborn.delete(id)
	delete cache.transcripts[id]
	views.delete(id)
	if (get(current_id) === id) {
		const remaining = get(conversations).filter((c) => c.id !== id)
		if (remaining.length > 0) switch_chat(remaining[0].id)
		else new_chat()
	}
}

// ── The view arriving: attach, settle, drain ──────────────────────────
function on_view(id, view) {
	let entry = get(live).get(id)
	if (entry && settled(view, entry)) {
		settle(id, entry)
		entry = null
	}
	if (entry) return
	// Answering somewhere — maybe this page, before a reload; maybe another
	// device, maybe the very next turn. Follow it. Otherwise the queue goes.
	if (view.running) attach(id, view.seq)
	else drain(id)
}

/** The turn is over and the view carries the answer: keep what this device
 *  saw the model think, and let the live copy go. The in-flight message is
 *  the view's now too. */
function settle(id, entry) {
	entry.unfollow?.()
	flush_reveal()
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
	const q = (get(pending).get(id) || []).filter((m) => m.queued)
	set_in(pending, id, q.length ? q : undefined)
}

/** Nothing is answering: the message queued behind the last turn goes. */
function drain(id) {
	if (get(live).has(id)) return
	const q = get(pending).get(id) || []
	const next = q.find((m) => m.queued)
	if (!next) return
	next.queued = false
	set_in(pending, id, q)
	run_turn(id, [next], null)
}

// ── Turns ─────────────────────────────────────────────────────────────
export function stop() {
	const id = get(current_id)
	if (!id) return
	const entry = get(live).get(id)
	if (entry?.posting) {
		// The box hasn't said where the turn lives yet; stop it once it has.
		entry.stop_requested = true
		return
	}
	stop_turn(id)
}

function stop_turn(id) {
	fetchE(`${API}/conversations/${id}/turn`, { method: "DELETE" }).catch((e) => fail(id, e))
}

/** A user message this page sent: `key` is its local identity for the
 *  log, `node` the key the box gives it when the POST comes back. */
const user_message = (content) => ({ role: "user", content, key: mint_id(), node: null })

export function send(text) {
	if (!text.trim()) return
	let id = get(current_id)
	if (!id) {
		id = mint_id()
		unborn.add(id)
		current_id.set(id)
	}
	const q = [...(get(pending).get(id) || [])]
	const msg = user_message(text)
	if (answering(id)) {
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
	if (!id || unborn.has(id) || answering(id) || !msg.node) return
	const msgs = get(transcript)?.messages || []
	const i = msgs.findIndex((m) => m.node === msg.node)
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
	if (unborn.has(id) || answering(id)) return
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
	if (!id || unborn.has(id) || answering(id) || !msg.node) return
	const msgs = get(transcript)?.messages || []
	const i = msgs.findIndex((m) => m.node === msg.node)
	if (i === -1) return
	const prev = msgs[i - 1]
	const user_msg = user_message(text)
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
 * it isn't simply the end of the conversation. The box replies as soon as
 * the turn is registered: `{conversation, node, seq, forked}`, `node` being
 * the message just recorded (or the anchor, for a retry) and `seq` the save
 * that recorded it.
 */
function run_turn(id, to_send, anchor) {
	if (get(live).has(id)) return
	set_in(errors, id, undefined)

	const body = {
		messages: to_send.map((m) => ({ role: m.role, content: m.content })),
		conversation: id,
		detach: true,
	}
	if (unborn.has(id)) effort_fields(body)
	if (anchor) body.anchor = anchor

	const entry = open_live(id)
	entry.posting = true
	entry.posted = fetchJson(`${API}/v1/chat/completions`, { body })
		.then((r) => r.json())
		.then(
			(reply) => on_posted(id, entry, to_send, reply),
			(e) => on_post_failed(id, entry, e),
		)
	return entry.posted
}

function on_posted(id, entry, to_send, reply) {
	entry.posting = false
	if (unborn.delete(id) && get(current_id) === id) {
		cache.current_id = id
		schedule_cache()
	}
	for (const m of to_send) m.node = reply.node
	touch_pending()
	// Deleted while the POST was out: nothing to follow.
	if (get(live).get(id) !== entry) return
	entry.start_seq = reply.seq
	// The answer may already be saved and viewed — a quick turn, or a slow
	// reply. Then there is nothing left to follow.
	const view = views.get(id)
	if (view && settled(view, entry)) {
		on_view(id, view)
		return
	}
	follow(id, entry)
	if (entry.stop_requested) stop_turn(id)
}

function on_post_failed(id, entry, e) {
	entry.posting = false
	if (get(live).get(id) === entry) set_in(live, id, undefined)
	const q = get(pending).get(id) || []
	if (is_status(e, 409)) {
		// Somebody else got there first: the message waits its turn.
		set_in(pending, id, q.map((m) => ({ ...m, queued: true })))
		return
	}
	const rest = q.filter((m) => m.queued)
	set_in(pending, id, rest.length ? rest : undefined)
	fail(id, e)
}

/** Follow a turn another device (or this page, before a reload) started:
 *  the view that says `running` is the save the turn began at. */
function attach(id, seq) {
	const entry = open_live(id)
	entry.start_seq = seq
	follow(id, entry)
}

function open_live(id) {
	const entry = {
		asst: { role: "assistant", content: "", parts: [], key: mint_id() },
		ended: false,
		stopped: false,
		start_seq: null,
		cursor: -1,
		ready: false,
		resyncing: false,
		unfollow: null,
		posting: false,
		posted: null,
		stop_requested: false,
	}
	set_in(live, id, entry)
	return entry
}

// ── Following a turn's log ────────────────────────────────────────────
/**
 * Read the turn's events off the socket. Requesting `turns/<id>` answers
 * with a snapshot `{events, next, done}` — the whole log so far — and each
 * event after arrives on its own as `{i, event, data}`, `i` its index in the
 * log. A snapshot rebuilds the copy from nothing; an event is folded onto it
 * when it is the next one, dropped when it's already in, and a gap means the
 * socket lagged: ask for the snapshot again.
 */
function follow(id, entry) {
	const resource = `turns/${id}`
	// The store keeps its last value; an earlier turn's last event must not
	// be mistaken for this one's.
	socket.subs[resource]?.reset()
	const events = socket.subscribeTo(resource)
	entry.unfollow = events.subscribe((value) => {
		if (!value || get(live).get(id) !== entry) return
		if (Array.isArray(value.events)) on_snapshot(id, entry, value)
		else if (typeof value.i === "number") on_turn_event(id, entry, value)
	})
}

function on_snapshot(id, entry, snapshot) {
	// The box has let the turn go (a reconnect after `turn_end`): ours is
	// the only copy left, and the view is about to settle it.
	if (snapshot.done && !snapshot.events.length && entry.ended) return
	entry.asst = { role: "assistant", content: "", parts: [], key: entry.asst.key }
	entry.ended = false
	entry.stopped = false
	for (const e of snapshot.events) fold(entry, e, snap)
	entry.cursor = snapshot.next - 1
	entry.ready = true
	entry.resyncing = false
	// Said its last word — or nothing was running at all.
	if (snapshot.done) end_live(entry)
	touch()
}

function on_turn_event(id, entry, ev) {
	if (!entry.ready || ev.i <= entry.cursor) return
	if (ev.i > entry.cursor + 1) {
		if (!entry.resyncing) {
			entry.resyncing = true
			socket.maybe_request_update(`turns/${id}`)
		}
		return
	}
	entry.cursor = ev.i
	fold(entry, ev, reveal)
	touch()
}

/** One event into the live copy. */
function fold(entry, { event, data }, pace) {
	const kind = event ?? "message"
	if (kind === "anchor") return // ids are ours already
	if (kind === "turn_end") {
		const t = typeof data === "string" ? JSON.parse(data) : data
		entry.asst.node = t?.node || undefined
		if (t?.stopped) {
			entry.asst.stopped = true
			entry.stopped = true
		}
		end_live(entry)
		return
	}
	handle_event(entry.asst, { event: kind, data }, pace)
}

/** The answer is done (the view will say when it's saved): show it all,
 *  and tidy what never finished. */
function end_live(entry) {
	if (entry.ended) return
	entry.ended = true
	flush_reveal()
	// Placeholder chips (from the "[Using tools: …]" announcement) that were
	// never claimed by a tool_start are UI artifacts, not cancelled calls
	remove_preparing(entry.asst)
	// Any tool still in flight when the turn ends was cancelled
	for (const t of all_tools(entry.asst)) if (!t.done) t.stopped = true
}
