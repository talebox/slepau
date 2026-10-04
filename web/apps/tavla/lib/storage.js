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
 *   { conversations, transcripts: { id: view }, user, current_id }
 * The views are whole — thinking included, because the tree keeps it
 * (`docs/tavla_sync.md`) — so there is nothing to stash beside them.
 *
 * `user` is the *name* of the person the blob belongs to — the stamp that
 * says whose boot may read it (`store/views.js`) — not the settings view it
 * held until 2026-09-28: a view cannot say whose it is, and a boot on a
 * shared browser painted one person's chats for the next (the owner's
 * ruling: *a user's data/fetch caches aren't automatically carried over to
 * the next signed in user*).
 */

const KEY = "tavla:cache"

/** How many transcripts to keep. */
export const TRANSCRIPT_CAP = 30

export const empty_cache = () => ({
	conversations: [],
	transcripts: {},
	user: null,
	current_id: null,
})

export function load_cache() {
	try {
		const raw = localStorage.getItem(KEY)
		if (!raw) return empty_cache()
		const c = JSON.parse(raw)
		if (!c || typeof c !== "object") return empty_cache()
		// Today's four fields, and nothing beside them: a blob holding anything
		// else was not written by this cache, so nothing here reads it.
		return {
			conversations: c.conversations ?? [],
			transcripts: c.transcripts ?? {},
			user: c.user ?? null,
			current_id: c.current_id ?? null,
		}
	} catch {
		return empty_cache()
	}
}

export function save_cache(cache) {
	try {
		localStorage.setItem(KEY, JSON.stringify(trim_cache(cache)))
	} catch {}
}

/**
 * Is this blob that person's? The stamp is the whole answer: a blob with no
 * name on it (a fresh device, or one written before the stamp existed) is
 * nobody's, and a name that is not the one asked about cannot be trusted
 * with the other's bytes.
 */
export function belongs_to(cache, user) {
	return !!user && cache?.user === user
}

/**
 * Drop the blob. The key is named once, above, like every other reader here.
 * A browser with no storage is a device with no cache, not a failure — the
 * in-memory copy is the caller's to empty (`store/views.js`).
 */
export function forget_cache() {
	try {
		localStorage.removeItem(KEY)
	} catch {}
}

/** Keep the cache bounded: the transcripts of the newest conversations. */
export function trim_cache(cache) {
	const keep = new Set((cache.conversations || []).slice(0, TRANSCRIPT_CAP).map((c) => c.id))
	if (cache.current_id) keep.add(cache.current_id)
	const transcripts = {}
	for (const [id, v] of Object.entries(cache.transcripts || {})) if (keep.has(id)) transcripts[id] = v
	return { ...cache, transcripts }
}

