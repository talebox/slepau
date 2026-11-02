/**
 * The device's copy of what the box knows.
 *
 * Conversations live on the box (`slepau/tavla`, one markdown tree per
 * conversation per user) and reach the page as views over `/tavla/stream`.
 * localStorage is a cache of those views, so coming back lands you in the
 * chat you left before the socket has said a word — and shows last-known
 * when it can't. Nothing here is the truth; the box is.
 *
 * One JSON blob under `tavla:cache`, stamped with the shape that wrote it:
 *
 *   { v: SHAPE, conversations, transcripts: { id: read }, owed: { id: [entry] }, user, current_id }
 *
 * **`owed` is the device's outbox** (`lib/sync.js`'s queue, docs/tavla.md §9):
 * a message the transport dropped is the person's words, so it is written here
 * the moment it is owed and read back the moment the blob is known to be the
 * signed-in person's — a reload with no box must not lose what was typed. It
 * is *not* evicted by `trim_cache`: a queued message is a write the device
 * promised to deliver, and dropping bytes of cache is cheaper than dropping a
 * person's sentence.
 *
 * **A `read` is a transcript answer as it arrived**, plus `at` — the box's own
 * seams ride it (`view.rs::Window`: `before`/`has_before`/`has_after`), so the
 * blob never claims more than the read that wrote it said. The read a boot
 * draws is the tail page the log opens on (`store/views.js::TAIL`); a whole
 * read — a read with no page bound, a `PATCH` reply
 * (`ends.rs::patch_conversation` answers `view::transcript`) — declares its own
 * ends (`has_before` and `has_after` both false) and is kept as the whole read
 * it is. The device's **node-keyed copy is not what is kept**
 * (`lib/messages.js`): a copy grows across a session (each newer tail page
 * drags the older run's keys above it along, `merge`), and a boot never draws
 * it — an anchor does not survive a reload (`store/views.js`'s `anchors$` is a
 * session fact), so the window a copy would serve is not there to draw. What
 * the log boots on is one page, and that is what is worth the bytes.
 *
 * **The blob is bounded by bytes, not by a count of conversations** — the same
 * reading the box's own cache holds to
 * (`app/src-tauri/src/core/mod.rs::cache_set_from_node_for`: *a page is a read,
 * not the view*). `CACHE_BYTES` is the whole blob's budget; near it, whole
 * conversations are evicted least-recently-used first, and `current_id` — the
 * chat a boot opens — is never evicted, whatever its age.
 *
 * **A write that cannot be made is said** ([`save_cache`]): a quota-exceeded or
 * refused store is a line on the console, never a silent drop, and the app runs
 * on without a cache — a browser with no storage is a device with no cache, and
 * [`load_cache`] degrades to the empty one for it.
 *
 * `user` is the *name* of the person the blob belongs to — the stamp that
 * says whose boot may read it (`store/views.js`) — not the settings view it
 * held until 2026-09-28: a view cannot say whose it is, and a boot on a
 * shared browser painted one person's chats for the next (the owner's
 * ruling: *a user's data/fetch caches aren't automatically carried over to
 * the next signed in user*).
 *
 * **IndexedDB would buy** a quota counted in bytes in the hundreds of
 * megabytes, a store written one conversation at a time instead of one blob
 * rewritten whole, and an `estimate()` to check before writing; it would cost
 * an async boot (the seed is read at module load, synchronously, before the
 * socket is built) and a second shape to keep (records, indexes, a version).
 * Neither is earned by a boot seed of a few kilobytes, so this stays one
 * synchronous read — and, where it cannot be written, one said line.
 */

const KEY = "tavla:cache"

/** The shape this build reads and writes. The blob carries it, and a blob that
 *  does not — an older build's, or anything else that happens to sit under the
 *  key — is not read as this one: a cache miss, never a misreading. */
export const SHAPE = 1

/**
 * How many bytes of blob this cache may hold — the whole thing: the rows, the
 * reads and the stamps.
 *
 * localStorage is one quota per origin, shared with every other island of the
 * shell; the mainstream browsers give an origin about 5 MB, and this cache is a
 * convenience, not the truth, so it may have a fifth of it. Counted in UTF-8
 * bytes of the string about to be written, and the platforms count a stored
 * string in UTF-16 code units against that same quota — a code unit never
 * costs more than its bytes, so a budget in bytes is the conservative one, and
 * the origin's quota is never the thing that fails first.
 */
export const CACHE_BYTES = 1_000_000

const encoder = new TextEncoder()
const byte_len = (s) => encoder.encode(s).length

/** The five fields and the shape stamp, and nothing beside them. */
export const empty_cache = () => ({
	v: SHAPE,
	conversations: [],
	transcripts: {},
	owed: {},
	user: null,
	current_id: null,
})

/** Is this entry a read this build can draw? A transcript answer always carries
 *  its messages and a `seq`; anything else is not one, and is not read. */
const is_read = (r) =>
	!!r && typeof r === "object" && Array.isArray(r.messages) && typeof r.seq === "number"

/**
 * Is this a queue entry this build can send (`lib/sync.js`'s `owed$`)? One
 * that cannot say what it is — its words, the id it is retried under, the
 * door and the body — is not read: a half-entry would send a broken message,
 * and a cache miss is honest where that is not.
 */
const is_owed = (e) =>
	!!e &&
	typeof e === "object" &&
	typeof e.client_id === "string" &&
	typeof e.text === "string" &&
	typeof e.door === "string" &&
	!!e.body &&
	typeof e.body === "object" &&
	["queued", "sent", "refused"].includes(e.state)

/** The queue, as the blob keeps it: `{ id: [entry] }`, empty rooms dropped. */
const owed_of = (owed) => {
	const out = {}
	for (const [id, list] of Object.entries(owed ?? {})) {
		const entries = (Array.isArray(list) ? list : []).filter(is_owed)
		if (entries.length) out[id] = entries
	}
	return out
}

/** The blob's own fields, and a read under `transcripts` only where one was
 *  written: a blob of another shape is the empty cache, and an entry that is
 *  not a read is dropped rather than handed on to be drawn. */
export function load_cache() {
	try {
		const raw = localStorage.getItem(KEY)
		if (!raw) return empty_cache()
		const c = JSON.parse(raw)
		if (!c || typeof c !== "object" || c.v !== SHAPE) return empty_cache()
		const transcripts = {}
		for (const [id, read] of Object.entries(c.transcripts ?? {})) if (is_read(read)) transcripts[id] = read
		return {
			v: SHAPE,
			conversations: Array.isArray(c.conversations) ? c.conversations : [],
			transcripts,
			owed: owed_of(c.owed),
			user: typeof c.user === "string" ? c.user : null,
			current_id: typeof c.current_id === "string" ? c.current_id : null,
		}
	} catch {
		return empty_cache()
	}
}

/**
 * Write the blob, trimmed to the budget. A store that refuses it — the quota,
 * a private window, a browser told to keep nothing — is a cache this device
 * will not have, not a failure to swallow: the line names it, and the app
 * carries on (the next boot reads the empty cache, or whatever smaller blob
 * still fits on disk, since a `setItem` that throws writes nothing).
 */
export function save_cache(cache) {
	try {
		localStorage.setItem(KEY, JSON.stringify(trim_cache(cache)))
	} catch (e) {
		console.warn("tavla: couldn't save the cache:", e)
	}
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

/**
 * Keep the blob inside `CACHE_BYTES`: whole conversations go, the least
 * recently used first, and the two things a boot draws — `current_id`'s read
 * and its row — stay whatever the arithmetic says (they are why the cache is
 * here at all; a blob of nothing is a cache miss and honest, a boot that has
 * lost the chat it left open is not).
 *
 * Eviction is whole: a kept conversation keeps every message its read carried,
 * an evicted one keeps nothing. `at` is the device's own recency stamp, the
 * moment the read arrived here (`store/views.js::on_view`) — used for this
 * order, never shown, and never a fact about the box; a read without one (a
 * blob stamped as this shape but written without it) is the oldest thing in
 * the blob, which is where a read the box can answer again belongs.
 *
 * What a piece costs is arithmetic, not a weigh per candidate: a JSON object
 * is its entries in order with one comma between them, so the blob costs the
 * shell plus its parts (`size` below, and every part counts the comma it
 * brings). The rows are parts like any other — the drawer's seed, newest
 * first — so a device with more conversations than the budget holds loses the
 * oldest rows too, and the drawer says "Looking…" until the box answers.
 */
export function trim_cache(cache, budget = CACHE_BYTES) {
	const rows = Array.isArray(cache.conversations) ? [...cache.conversations] : []
	const reads = { ...(cache.transcripts ?? {}) }
	const bytes = (v) => byte_len(JSON.stringify(v))
	// The blob with both containers empty; a non-empty container's parts carry
	// one comma too many between them, which `size` takes back.
	const shell = bytes({ ...cache, conversations: [], transcripts: {} })
	const row_cost = rows.map((row) => bytes(row) + 1)
	const read_cost = new Map(
		Object.entries(reads).map(([id, read]) => [id, bytes(id) + bytes(read) + 2]),
	)
	const kept_rows = new Set()
	const kept_reads = new Set()
	let rows_bytes = 0
	let reads_bytes = 0
	// What the next boot draws, whatever the budget says.
	const pin = rows.findIndex((row) => row?.id === cache.current_id)
	if (pin >= 0) {
		kept_rows.add(pin)
		rows_bytes += row_cost[pin]
	}
	if (reads[cache.current_id]) {
		kept_reads.add(cache.current_id)
		reads_bytes += read_cost.get(cache.current_id)
	}
	const size = () =>
		shell + (kept_rows.size ? rows_bytes - 1 : 0) + (kept_reads.size ? reads_bytes - 1 : 0)
	// The rows, newest first, then the reads in the order they were last used:
	// what fits is kept whole, what does not is left out whole.
	for (const [i, cost] of row_cost.entries()) {
		if (kept_rows.has(i) || size() + cost > budget) continue
		kept_rows.add(i)
		rows_bytes += cost
	}
	const by_use = Object.keys(reads).sort((a, b) => (reads[b]?.at ?? 0) - (reads[a]?.at ?? 0))
	for (const id of by_use) {
		if (kept_reads.has(id) || size() + read_cost.get(id) > budget) continue
		kept_reads.add(id)
		reads_bytes += read_cost.get(id)
	}
	return {
		...cache,
		conversations: rows.filter((_, i) => kept_rows.has(i)),
		transcripts: Object.fromEntries([...kept_reads].map((id) => [id, reads[id]])),
	}
}
