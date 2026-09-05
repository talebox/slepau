/**
 * The device's copy of what the box knows.
 *
 * Conversations live on the box (`slepau/tavla`, one markdown tree per
 * conversation per user) and reach the page as views over `/tavla/stream`.
 * localStorage is a cache of those views, so coming back lands you in the
 * chat you left before the socket has said a word — and shows last-known
 * when it can't. Nothing here is the truth; the box is.
 *
 * One JSON blob under `tavla:cache`:
 *   { conversations, transcripts: { id: view }, user, current_id, local }
 * `local` is the one thing the box never has: what the model *thought*
 * while this device watched (reasoning parts) and whether the turn was
 * stopped here, keyed by the answer's node key. Other devices see the
 * answer; this one keeps the thinking it saw.
 */

const KEY = "tavla:cache"
/** Keys from before the box owned the conversations — cleared once. */
const LEGACY_KEYS = ["tavla:conversations", "tavla:settings"]

/** How many transcripts and how many answers' local parts to keep. */
export const TRANSCRIPT_CAP = 30
export const LOCAL_CAP = 300

export const empty_cache = () => ({
	conversations: [],
	transcripts: {},
	user: null,
	current_id: null,
	local: {},
})

export function load_cache() {
	try {
		for (const k of LEGACY_KEYS) localStorage.removeItem(k)
		const raw = localStorage.getItem(KEY)
		if (!raw) return empty_cache()
		const c = JSON.parse(raw)
		return { ...empty_cache(), ...(c && typeof c === "object" ? c : {}) }
	} catch {
		return empty_cache()
	}
}

export function save_cache(cache) {
	try {
		localStorage.setItem(KEY, JSON.stringify(trim_cache(cache)))
	} catch {}
}

/** Keep the cache bounded: the transcripts of the newest conversations, and
 *  the most recently stashed local parts. */
export function trim_cache(cache) {
	const keep = new Set((cache.conversations || []).slice(0, TRANSCRIPT_CAP).map((c) => c.id))
	if (cache.current_id) keep.add(cache.current_id)
	const transcripts = {}
	for (const [id, v] of Object.entries(cache.transcripts || {})) if (keep.has(id)) transcripts[id] = v
	const entries = Object.entries(cache.local || {})
	const local = Object.fromEntries(entries.slice(Math.max(0, entries.length - LOCAL_CAP)))
	return { ...cache, transcripts, local }
}

/**
 * Normalize messages for display without a live reveal loop: snap text→full,
 * clear segs, and mark interrupted tools.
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
