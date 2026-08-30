/**
 * Chat state & turn orchestration against the tavla proxy.
 *
 * The proxy speaks the OpenAI chat completions protocol, extended with named
 * SSE events for tool execution progress:
 *   event: tool_start  data: {"calls":[{id,name,arguments}]}
 *   event: tool_result data: {id,name,result}
 *
 * A message: { role, content, parts?, node? } — see lib/parts.js for the
 * assistant part structure, lib/sse.js for the wire format, lib/reveal.js for
 * the paced display of streamed text.
 *
 * `node` is the key of the server-side conversation node holding that message,
 * reported by the `anchor` and `turn_end` events. It makes the client's place
 * in the server's conversation tree explicit: a turn names the node it
 * continues from and sends only what comes after it, instead of replaying the
 * transcript and hoping the server can match it back (which silently fails
 * whenever the two disagree — an interrupted answer, a deleted message, a turn
 * that produced only tool calls). `conv.branch_next` marks an edit/retry/delete
 * so the server forks at the anchor instead of continuing below it.
 *
 * Conversations are persisted to localStorage (lib/storage.js) so they
 * survive page reloads. Reasoning effort is stored *per conversation*
 * (`conv.thinking`), with the global setting acting as the default for new
 * chats; `conv.thinking_sent` records what the last request actually used, so
 * the UI can warn that switching mid-conversation costs a full re-process
 * upstream (the rendered prompt prefix changes, so no KV cache is reused).
 *
 * Per-conversation runtime state (busy, abort, pending, error) lives in a
 * Map so that turns can run in the background while the user switches to
 * another conversation and sends messages there. The global `busy` store is
 * derived from the current conversation's runtime state.
 */
import { writable, derived, get } from "svelte/store"

import { create_reveal } from "./lib/reveal.js"
import { all_tools, handle_event, remove_preparing } from "./lib/parts.js"
import { sse_events } from "./lib/sse.js"
import {
	load_conversations,
	save_conversations,
	load_settings,
	save_settings,
	normalize_messages,
	gen_id,
} from "./lib/storage.js"

export { all_tools, has_running_tool } from "./lib/parts.js"

// ── Settings (persisted) ──────────────────────────────────────────────
// `settings.thinking` is only the default for *new* conversations; the active
// value lives on the conversation (see the `thinking` store below).
export const settings = writable(load_settings())
settings.subscribe((s) => save_settings(s))

// ── Conversations ─────────────────────────────────────────────────────
export const conversations = writable(load_conversations())
export const current_id = writable(null)

// ── Active conversation messages ──────────────────────────────────────
export const messages = writable([])
export const error = writable(null)

// ── Per-conversation runtime state ────────────────────────────────────
/** @type {Map<string, {busy: boolean, abort: AbortController|null, pending: boolean, error: string|null}>} */
const runtimes = new Map()

function get_runtime(id) {
	if (!id) return null
	let rt = runtimes.get(id)
	if (!rt) {
		rt = { busy: false, abort: null, pending: false, error: null }
		runtimes.set(id, rt)
	}
	return rt
}

// ── Reactive busy state ───────────────────────────────────────────────
/** Set of conversation IDs with an active turn (reactive for sidebar). */
export const busy_ids = writable(new Set())

function set_busy(id, is_busy) {
	busy_ids.update((s) => {
		const next = new Set(s)
		if (is_busy) next.add(id)
		else next.delete(id)
		return next
	})
}

/** True when the *current* conversation has a turn in flight. */
export const busy = derived(
	[current_id, busy_ids],
	([$id, $ids]) => ($id ? $ids.has($id) : false),
)

// ── Reasoning effort (per conversation) ───────────────────────────────
/** What the picker shows: the current conversation's effort, or the default. */
export const thinking = writable(get(settings).thinking)

/** Effort the current conversation's last request used (null = none sent yet). */
export const thinking_sent = writable(null)

/** True when the next turn would switch effort mid-conversation. That changes
 *  how the whole prompt is rendered upstream, so nothing is reused from the
 *  KV cache and the first token takes as long as the very first turn did. */
export const thinking_changed = derived(
	[thinking, thinking_sent],
	([$thinking, $sent]) => $sent !== null && $sent !== $thinking,
)

/** Point the picker at a conversation's stored effort (null = new chat). */
function sync_thinking(conv) {
	thinking.set(conv?.thinking || get(settings).thinking)
	thinking_sent.set(conv?.thinking_sent || null)
}

/** Change the effort for the current conversation, and remember it as the
 *  default for future chats. */
export function set_thinking(value) {
	thinking.set(value)
	settings.update((s) => ({ ...s, thinking: value }))

	const id = get(current_id)
	if (!id) return
	conversations.update((convs) => {
		const conv = convs.find((c) => c.id === id)
		if (conv) conv.thinking = value
		save_conversations(convs)
		return convs
	})
}

// ── Sidebar toggle (open by default on wide screens) ──────────────────
export const sidebar_open = writable(
	typeof window !== "undefined" && window.innerWidth > 768,
)

// Restore last conversation on init
{
	const convs = get(conversations)
	if (convs.length > 0) {
		const last = convs[0]
		current_id.set(last.id)
		messages.set(normalize_messages(last.messages || []))
		sync_thinking(last)
	}
}

const touch = () => messages.update((m) => m)
const { reveal, flush: flush_reveal } = create_reveal(touch)

let save_timer = null

/** Save a specific conversation, bump its `updated` timestamp, and re-sort.
 *  Called when a message is sent or a turn finishes — the conversation
 *  deserves to move to the top of the sidebar. */
function save_conversation(id) {
	const convs = get(conversations)
	const idx = convs.findIndex((c) => c.id === id)
	if (idx < 0) return
	const msgs = convs[idx].messages
	const title =
		msgs.find((m) => m.role === "user")?.content?.slice(0, 50)?.trim() ||
		"New chat"
	convs[idx].title = title
	convs[idx].updated = Date.now()
	convs.sort((a, b) => (b.updated || 0) - (a.updated || 0))
	save_conversations(convs)
	conversations.set(convs)
}

/** Save the current conversation's messages + title in-place — no `updated`
 *  bump, no re-sort.  Used by auto-save, switch_chat, and new_chat so that
 *  merely viewing a conversation doesn't jump it to the top. */
function save_current_in_place() {
	const id = get(current_id)
	if (!id) return
	const msgs = get(messages)
	const title =
		msgs.find((m) => m.role === "user")?.content?.slice(0, 50)?.trim() ||
		"New chat"
	conversations.update((convs) => {
		const idx = convs.findIndex((c) => c.id === id)
		if (idx >= 0) {
			convs[idx].title = title
			convs[idx].messages = msgs
		}
		save_conversations(convs)
		return convs
	})
}

function schedule_save() {
	clearTimeout(save_timer)
	save_timer = setTimeout(save_current_in_place, 500)
}

// Auto-save on message changes (debounced) — only for the current conversation
messages.subscribe(() => schedule_save())

/** Sync a conversation's messages to the display store if it's current. */
function sync_display(conv_id) {
	if (conv_id !== get(current_id)) return
	const convs = get(conversations)
	const conv = convs.find((c) => c.id === conv_id)
	if (conv) messages.set(conv.messages)
}

/** Tool results and calls of a message live on the server's branch, not in the
 *  message itself, so a message replayed onto a new branch loses them. */
function has_tools(msg) {
	return all_tools(msg).length > 0
}

/** Everything from `from` on is no longer where the server thinks it is: it has
 *  to be replayed onto a new branch, leaving its tool traffic behind. */
function detach_from(conv, from) {
	for (let i = from; i < conv.messages.length; i++) {
		const m = conv.messages[i]
		delete m.node
		if (m.role === "assistant" && has_tools(m)) m.detached = true
	}
	conv.branch_next = true
}

export function stop() {
	const id = get(current_id)
	if (!id) return
	const rt = get_runtime(id)
	if (rt.abort) rt.abort.abort()
}

export function new_chat() {
	flush_reveal()
	save_current_in_place()
	messages.set([])
	error.set(null)
	current_id.set(null)
	sync_thinking(null)
}

export function switch_chat(id) {
	save_current_in_place()
	const convs = get(conversations)
	const conv = convs.find((c) => c.id === id)
	if (!conv) return
	current_id.set(id)
	const rt = get_runtime(id)
	// Don't normalize if still streaming — preserve reveal state
	const msgs = rt.busy
		? conv.messages || []
		: normalize_messages(conv.messages || [])
	messages.set(msgs)
	error.set(rt.error)
	sync_thinking(conv)
}

export function delete_chat(id) {
	// Stop any running turn for this conversation
	const rt = get_runtime(id)
	if (rt?.abort) rt.abort.abort()
	rt.pending = false
	set_busy(id, false)

	conversations.update((convs) => {
		const filtered = convs.filter((c) => c.id !== id)
		save_conversations(filtered)
		return filtered
	})
	runtimes.delete(id)

	if (get(current_id) === id) {
		const remaining = get(conversations)
		if (remaining.length > 0) {
			switch_chat(remaining[0].id)
		} else {
			new_chat()
		}
	}
}

/** Remove a queued user message and clear pending if no queued messages remain. */
export function delete_queued(msg) {
	const id = get(current_id)
	if (!id) return
	const convs = get(conversations)
	const conv = convs.find((c) => c.id === id)
	if (!conv) return
	const i = conv.messages.indexOf(msg)
	if (i === -1) return
	conv.messages.splice(i, 1)
	if (!conv.messages.some((m) => m.queued)) {
		const rt = get_runtime(id)
		rt.pending = false
	}
	sync_display(id)
}

export async function send(text) {
	if (!text.trim()) return
	let id = get(current_id)
	if (!id) {
		id = gen_id()
		current_id.set(id)
		const effort = get(thinking)
		conversations.update((convs) => {
			convs.unshift({
				id,
				title: "New chat",
				messages: [],
				updated: Date.now(),
				thinking: effort,
			})
			save_conversations(convs)
			return convs
		})
	}

	// Add user message to the conversation
	const convs = get(conversations)
	const conv = convs.find((c) => c.id === id)
	if (!conv) return
	const user_msg = { role: "user", content: text }
	conv.messages.push(user_msg)
	save_conversation(id)

	const rt = get_runtime(id)
	if (rt.busy) {
		// Queue: will be sent when the current turn finishes
		rt.pending = true
		user_msg.queued = true
		sync_display(id)
	} else {
		sync_display(id)
		await run_turn(id)
	}
}

/** Re-generate an assistant message: drop it (and everything after) and re-ask. */
export async function retry(msg) {
	const id = get(current_id)
	if (!id) return
	const rt = get_runtime(id)
	if (rt.busy) return

	const convs = get(conversations)
	const conv = convs.find((c) => c.id === id)
	if (!conv) return

	const i = conv.messages.indexOf(msg)
	if (i === -1) return
	conv.messages = conv.messages.slice(0, i)
	conv.branch_next = true
	sync_display(id)
	await run_turn(id)
}

/**
 * Remove a single message. Everything below it moves to a new branch on the
 * next turn; the old thread stays intact server-side.
 */
export function delete_message(msg) {
	const id = get(current_id)
	if (!id) return
	const rt = get_runtime(id)
	if (rt.busy) return

	const convs = get(conversations)
	const conv = convs.find((c) => c.id === id)
	if (!conv) return

	const i = conv.messages.indexOf(msg)
	if (i === -1) return
	conv.messages.splice(i, 1)
	detach_from(conv, i)
	save_conversations(convs)
	sync_display(id)
}

/**
 * Edit a user message: truncates the conversation at that point and resends.
 * The server's conversation tree records the old thread as a branch.
 */
export async function edit_user(msg, text) {
	if (!text.trim()) return
	const id = get(current_id)
	if (!id) return
	const rt = get_runtime(id)
	if (rt.busy) return

	const convs = get(conversations)
	const conv = convs.find((c) => c.id === id)
	if (!conv) return

	const i = conv.messages.indexOf(msg)
	if (i === -1) return
	conv.messages = [...conv.messages.slice(0, i), { role: "user", content: text }]
	conv.branch_next = true
	sync_display(id)
	await run_turn(id)
}

async function run_turn(conv_id) {
	const rt = get_runtime(conv_id)
	if (!rt || rt.busy) return

	const convs = get(conversations)
	const conv = convs.find((c) => c.id === conv_id)
	if (!conv) return
	const msgs = conv.messages

	// Clear queued flags — these messages will be processed now
	for (const m of msgs) if (m.queued) m.queued = false

	rt.error = null
	if (conv_id === get(current_id)) error.set(null)

	// Where the server should continue from: the deepest message it has
	// confirmed a node key for. Everything after it is what the turn adds.
	let anchor_idx = -1
	for (let i = msgs.length - 1; i >= 0; i--) {
		if (msgs[i].node) {
			anchor_idx = i
			break
		}
	}
	const branch = !!conv.branch_next
	const anchored = !!conv.server_id && anchor_idx >= 0

	// A fork starts empty at the anchor, so it needs the whole tail replayed.
	// Continuing instead means the server already holds everything below the
	// anchor — tool calls, their results, the partial answer of a turn we
	// stopped — and only new user messages are news to it. Unanchored (a fresh
	// chat, or a conversation from before node keys) falls back to replaying
	// the visible transcript, which the server matches by content.
	const tail = msgs.slice(anchor_idx + 1)
	const to_send = anchored
		? (branch ? tail : tail.filter((m) => m.role === "user")).filter((m) => m.content)
		: msgs.filter((m) => (m.role === "user" || m.role === "assistant") && m.content)

	// Assistant placeholder that we mutate as chunks arrive
	const asst = { role: "assistant", content: "", parts: [] }
	msgs.push(asst)

	rt.busy = true
	rt.abort = new AbortController()
	set_busy(conv_id, true)
	sync_display(conv_id)

	// Reasoning effort is per conversation, so a turn running in the background
	// keeps its own setting even if the user switches chats and changes it there.
	const effort = conv.thinking || get(settings).thinking
	const body = {
		messages: to_send.map((m) => ({ role: m.role, content: m.content })),
		stream: true,
	}
	if (anchored) {
		body.conversation = conv.server_id
		body.anchor = { node: msgs[anchor_idx].node, branch }
	}
	// The key the server reports back names the last message we sent.
	const anchor_target = to_send[to_send.length - 1]
	if (effort === "off") {
		body.enable_thinking = false
	} else {
		body.enable_thinking = true
		body.reasoning_effort = effort // "high" or "max"
	}
	// Record what was actually sent: the "changing this re-processes the prompt"
	// warning compares the picker against this.
	conv.thinking = effort
	conv.thinking_sent = effort
	if (conv_id === get(current_id)) {
		thinking.set(effort)
		thinking_sent.set(effort)
	}

	try {
		// tavla's api, by path: the front door and every subdomain door route
		// `/tavla/` to the service with the prefix stripped. Plain `fetch`, not
		// `fetchE`: this is a streamed SSE body and an abort is the Stop
		// button, not an error to shape into a sentence.
		const res = await fetch("/tavla/v1/chat/completions", {
			method: "POST",
			headers: { "Content-Type": "application/json" },
			body: JSON.stringify(body),
			signal: rt.abort.signal,
		})
		if (!res.ok) throw new Error(`HTTP ${res.status}: ${await res.text()}`)

		for await (const event of sse_events(res.body)) {
			if (event.event === "anchor") {
				try {
					const a = JSON.parse(event.data)
					conv.server_id = a.conversation
					conv.branch_next = false
					if (anchor_target) anchor_target.node = a.node
				} catch {}
				continue
			}
			if (event.event === "turn_end") {
				try {
					asst.node = JSON.parse(event.data).node
				} catch {}
				continue
			}
			handle_event(asst, event, reveal)
			sync_display(conv_id)
		}
	} catch (e) {
		if (e.name === "AbortError") asst.stopped = true
		else {
			rt.error = e.message || String(e)
			if (conv_id === get(current_id)) error.set(rt.error)
		}
	} finally {
		flush_reveal()
		// Placeholder chips (from the "[Using tools: …]" announcement) that were
		// never claimed by a tool_start are UI artifacts, not cancelled calls
		remove_preparing(asst)
		// Any tool still in flight when the stream ends was cancelled
		for (const t of all_tools(asst)) if (!t.done) t.stopped = true
		rt.busy = false
		rt.abort = null
		set_busy(conv_id, false)
		sync_display(conv_id)
		save_conversation(conv_id)

		// Drain pending queued message
		if (rt.pending) {
			rt.pending = false
			run_turn(conv_id)
		}
	}
}
