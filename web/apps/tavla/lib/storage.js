/**
 * localStorage persistence for conversations and settings.
 *
 * Conversations are stored as a single JSON array under `tavla:conversations`.
 * Each entry:
 *   { id, title, messages, created, updated, thinking, thinking_sent,
 *     server_id, branch_next }.
 * `thinking` is the conversation's reasoning effort and `thinking_sent` the one
 * its last request actually used (see store.js). `server_id` is the proxy-side
 * conversation id; together with the per-message `node` keys it anchors the
 * next request in the server's conversation tree. `branch_next` marks a pending
 * edit/retry/delete, which forks at the anchor instead of continuing from it.
 * Settings (the default thinking mode for new chats) live under `tavla:settings`.
 */

const CONV_KEY = "tavla:conversations"
const SETTINGS_KEY = "tavla:settings"

export const default_settings = {
	thinking: "high", // "off" | "high" | "max"
}

export function load_conversations() {
	try {
		const raw = localStorage.getItem(CONV_KEY)
		if (!raw) return []
		const convs = JSON.parse(raw)
		return Array.isArray(convs) ? convs : []
	} catch {
		return []
	}
}

export function save_conversations(convs) {
	try {
		localStorage.setItem(CONV_KEY, JSON.stringify(convs))
	} catch {}
}

export function load_settings() {
	try {
		const raw = localStorage.getItem(SETTINGS_KEY)
		if (!raw) return { ...default_settings }
		return { ...default_settings, ...JSON.parse(raw) }
	} catch {
		return { ...default_settings }
	}
}

export function save_settings(s) {
	try {
		localStorage.setItem(SETTINGS_KEY, JSON.stringify(s))
	} catch {}
}

/**
 * Normalize restored messages so they display correctly without a live
 * reveal loop: snap text→full, clear segs, and mark interrupted tools.
 */
export function normalize_messages(msgs) {
	for (const msg of msgs) {
		if (!msg.parts) continue
		for (const part of msg.parts) {
			if (part.full !== undefined) {
				part.text = part.full
				part.segs = []
			}
			if (part.kind === "tools") {
				for (const tool of part.tools || []) {
					if (!tool.done && !tool.stopped) tool.stopped = true
				}
				part.tools = (part.tools || []).filter((t) => !t.preparing)
			}
		}
		msg.parts = msg.parts.filter(
			(p) => p.kind !== "tools" || (p.tools && p.tools.length > 0),
		)
	}
	return msgs
}

/** Generate a unique conversation ID. */
export function gen_id() {
	return crypto.randomUUID?.() || Date.now().toString(36) + Math.random().toString(36).slice(2)
}
