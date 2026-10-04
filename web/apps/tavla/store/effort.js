/**
 * The header's effort and the effort a chat is born with: the level the
 * picker shows, the level the last turn ran with, and whether a change would
 * cost the KV cache. `lib/effort.js` owns the ladder's words and what a first
 * POST asks for; this file owns the state they are read against.
 */
import { derived, get, writable } from "svelte/store"

import { fetchJson } from "@utils/network"
import { DEFAULT_EFFORT } from "../lib/effort.js"
import { API, cache, current_id, sync, transcript, user_view } from "./views.js"
import { fail, patch_conversation } from "./errors.js"

// ── Effort ─────────────────────────────────────────────────────────────
/** Where the picker was moved for a chat the box doesn't have yet: its
 *  first POST carries it. Cleared on `new_chat`/`switch_chat` (`store/room.js`). */
export const new_chat_effort = writable(null)

/** The box's settings view, as the header's picker reads it. Nothing here
 *  is written to the cache: the blob's `user` field is the *name* of the
 *  person the cache belongs to (`store/views.js`), and this view cannot say
 *  whose it is — the seed went with the carry-over fix (bug 2026-09-28). */
export const user_settings = derived(user_view, ($u) => $u)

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
export function born(id) {
	return ((get(sync.views$).get(id) ?? cache.transcripts[id])?.seq ?? 0) > 0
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
