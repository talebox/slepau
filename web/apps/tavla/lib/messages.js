/**
 * **The device's copy of one conversation** — the messages it has seen, keyed
 * by node key, and the stretches of order the box vouched for.
 *
 * Two facts carry the whole file.
 *
 * **A node's text is immutable** (`docs/tavla.md` §3: an edit forks, a delete
 * keeps the node and moves the read). A message is a *resource with a key*,
 * never a version to reconcile — so a re-read is **set-if-absent**: what is
 * held under a key stays, and only the order, `head`, `pending` and `seq` move.
 * A window drawn over this copy therefore draws text no later answer can have
 * changed.
 *
 * **Order is the box's word, and the box says it per answer.** A
 * `conversations/<id>` answer — the subscription's tail page, a `PATCH`
 * reply, or a page (`{"around", "limit"}`, `docs/tavla.md` §3) — is one
 * **contiguous stretch of keys**: a *run*, with that answer's `before` — the
 * displayed message just above its first key, which the box sends as a whole
 * message (`view.rs::Window`) — and its `has_before`/`has_after`. Two runs are
 * joined **only when the box's own facts say they touch**: they share a key, or
 * one's `before` names the other's last key. Nothing is guessed — the whole
 * point is never to draw a row that is not really next to its neighbour, and a
 * key no run holds answers **"not here"** (the caller asks the box, which fails
 * loudly) rather than being dressed up as a neighbouring page.
 *
 * Where a newer answer and an older run disagree about the order — a delete, a
 * fork — the newer answer's own order is the base, and the older run is kept
 * only outside it: above its head where the newer answer names the boundary
 * key, below its last key where the newer answer says more follows. A key the
 * newer read dropped stops being held by any run while its **text stays in
 * `messages`**: nothing here forgets a message, and nothing draws one that is
 * not on a stretch the box vouched for.
 *
 * `head`/`pending`/`seq` are the newest answer's own (the same reading of
 * `seq` the device rules use, `docs/tavla_sync.md`), with one amendment a page
 * needs: **a page that does not hold the tail carries no `pending`**, so it
 * never clears the turn a reader parked in old history is not looking at.
 *
 * Pure — no DOM, no store, no socket — and the lean model over the box's Rust
 * half: `store/views.js` holds one copy per conversation, draws its window
 * (`drawn_of`) and says what a pick can still name (`held_of`, the list
 * `lib/selection.js` counts over), and `messages.test.js` holds these rules
 * bare.
 */

/** How many keys a window holds when nobody names a number: the box's own
 *  screenful (`docs/tavla.md` §3 — a read with no `limit` answers 50), so the
 *  page this device asks for and the window it draws are one width. */
export const PAGE = 50

/** The empty copy: no message, no order known, no turn, no fact count. */
export function create_copy() {
	return { messages: new Map(), runs: [], head: null, pending: null, seq: 0 }
}

/**
 * Weigh one answer — a whole view or a page — into the copy. Answers a new
 * copy; `copy` itself is never written.
 *
 * A message is absorbed only under a key: the box's views always carry a node
 * (`docs/tavla_sync.md`), and one without has no address to be keyed by, so it
 * is left out (the device's own ghost and the turn in flight are not this
 * module's — `store/views.js` draws those at the tail).
 *
 * The answer's own predecessor is absorbed too, under its key and set-if-absent
 * like any other message: the box sends **the message** above the page
 * (`before`, a whole `ViewMessage` — `view.rs::Window`), because it is what the
 * day-label, burst-clock and run-head rules read, and a message this device
 * does not hold is a boundary row it cannot decide. It is held as a **message,
 * never as order**: no run draws it, so `holds` stays false for it and a key
 * nobody draws is still "not here".
 */
export function absorb(copy, answer) {
	const held = copy ?? create_copy()
	const keys = []
	const fresh = new Map()
	for (const msg of Array.isArray(answer?.messages) ? answer.messages : []) {
		const key = msg?.node
		if (!key) continue
		keys.push(key)
		if (!held.messages.has(key) && !fresh.has(key)) fresh.set(key, msg)
	}
	// **The predecessor, as the box spells it**: the message above the page. Its
	// **key** is what the runs are joined by (`touching`, `merge`); the message
	// itself is kept so `predecessor` can answer with it. A bare key — an answer
	// that named one, a copy an older build read — is read as the key it is: the
	// join still holds and there is simply no message to keep.
	const above_msg =
		answer?.before && typeof answer.before === "object" ? answer.before : null
	const above = above_msg ? above_msg.node ?? null : (answer?.before ?? null)
	if (above_msg?.node && !held.messages.has(above_msg.node) && !fresh.has(above_msg.node))
		fresh.set(above_msg.node, above_msg)
	const run = {
		keys,
		before: above,
		has_before: !!answer?.has_before,
		has_after: !!answer?.has_after,
	}
	// **The newest answer's facts win** (the same `seq` reading rule 2 uses):
	// `head`, `pending` and `seq` come from it — and a page that does not hold
	// the tail (its `has_after` says the path continues below it) carries no
	// `pending` at all, so it never clears the turn in flight
	// (`docs/tavla.md` §3: an old page carries `pending: null` while a turn runs).
	const newer = (answer?.seq ?? 0) >= (held.seq ?? 0)
	return {
		messages: fresh.size ? new Map([...held.messages, ...fresh]) : held.messages,
		runs: keys.length ? join(held.runs, run) : held.runs,
		head: newer ? (answer?.head ?? held.head) : held.head,
		seq: Math.max(held.seq ?? 0, answer?.seq ?? 0),
		pending: newer && run.has_after === false ? answer?.pending ?? null : held.pending,
	}
}

/**
 * **Does an answer hold the tail?** — the one fact that tells the conversation
 * from a page of it. A whole read (`transcript`) and a tail window both say
 * `has_after: false`: nothing displayed lies below their last message. A page
 * says `true`, because the path goes on below what it drew.
 *
 * It matters because **the log's tail is a state, not an address**
 * (`Log.svelte::check_seams`): `close_window` draws the conversation again the
 * moment a reader reaches the bottom, so what is *held* as the conversation
 * must be the newest page. A page read for the window is history — weighed
 * into the copy where the window draws it (`store/views.js::on_view`), never
 * the view. A device that swapped its tail for a page drew old history at the
 * very end of every walk down, which is the loop the owner reported
 * (2026-11-02).
 */
export const holds_tail = (answer) => !answer?.has_after

/** Does a run of this copy hold `key`? */
export const holds = (copy, key) => !!run_of(copy, key)

/**
 * **The window around `key`** — the bounded slice of the run that holds it, in
 * order, and where its edges stand: `before` is the message above the slice
 * (the same reading [`predecessor`] gives any key), and `has_before`/`has_after`
 * say whether the path continues past each edge.
 *
 * Null when no run holds `key`: **"not here"** — the caller asks the box, which
 * answers a sentence naming the key (`docs/tavla.md` §3), and never a
 * neighbouring page passed off as the answer.
 *
 * The slice is centred on the key where the run is long enough, and `limit`
 * reads as the box reads it: a number below one is one.
 */
export function around(copy, key, limit = PAGE) {
	const run = run_of(copy, key)
	if (!run) return null
	const n = bound(limit)
	const at = run.keys.indexOf(key)
	const start = Math.max(0, Math.min(at - Math.floor((n - 1) / 2), run.keys.length - n))
	const end = Math.min(run.keys.length, start + n)
	const keys = run.keys.slice(start, end)
	return {
		keys,
		before: predecessor(copy, keys[0]),
		has_before: start > 0 || run.has_before,
		has_after: end < run.keys.length || run.has_after,
	}
}

/**
 * **The message above `key`** — what the drawn window's first row needs to know
 * whether its run really starts there: the name a run head owes
 * (`lib/runs.js::is_run_head`), and the day label and burst clock the same
 * question (`docs/tavla.md` §3: `before` is *the neighbour a client's day
 * label, burst clock and run-head test need*).
 *
 * `{key, message}` — the key is the fact the runs are joined by, and the
 * message is the one the box sent above the page (`absorb` keeps it, so a run's
 * own `before` usually has its message too). It is null only where the answer
 * named a key without naming the message — the key is still the fact that
 * something stands above, and the rule is told it cannot read the row. Null when
 * nothing is known above: the run starts the read (`has_before` false), or no run
 * holds `key`.
 */
export function predecessor(copy, key) {
	const run = run_of(copy, key)
	if (!run) return null
	const at = run.keys.indexOf(key)
	const above = at > 0 ? run.keys[at - 1] : run.before
	if (!above) return null
	return { key: above, message: copy.messages.get(above) ?? null }
}

/**
 * **What the log draws.** No window stands: the tail, verbatim — the very array
 * the app has always rendered (`store/views.js::messages`), same order, same
 * objects, so a log with no window is today's log. A window: the bounded slice
 * around the anchor, in the box's order; an anchor no run holds draws
 * **nothing**, which is the honest reading of "not here".
 *
 * **A key with no message kept under it is not drawn.** Nothing here forgets a
 * message, so a run's key always has one; but a stub in the drawn list would be a
 * row a person could hit that names nothing, and the log's rule is that **every
 * row drawn is a real message** (`Log.svelte`: a row on screen is a click target,
 * never a placeholder). One missing message is one row missing from the page, not
 * a lie about its neighbours.
 *
 * Under a window that holds the tail, the tail's **live edge** stands too — the
 * turn in flight, what this device still owes the box, the send on the wire
 * (`store/views.js::messages`' last rows). Those are exactly the rows of the
 * tail no run holds (a saved message is keyed and held; a pending answer's node
 * is a placeholder, a ghost has none, an owed message carries its minted id),
 * and they belong at the tail alone: under a window cut short of it, drawing
 * them would claim a neighbour the box did not vouch for.
 */
export function drawn_of(tail, copy, anchor, limit = PAGE) {
	if (!anchor) return tail
	const win = around(copy, anchor, limit)
	if (!win) return []
	const list = win.keys.map((k) => copy.messages.get(k)).filter(Boolean)
	if (!win.has_after) list.push(...tail.filter((m) => !holds(copy, m.node)))
	return list
}

/**
 * **Everything this device holds for a conversation** — the messages a pick can
 * still name, whatever the log is drawing (`lib/selection.js`'s count and acts
 * read this, never the drawn list: a window moving is an address changing, not
 * the conversation shrinking).
 *
 * The copy first, in the box's order *as far as the box's own facts reach*: a
 * run's keys are the order one answer vouched for, and the runs themselves are
 * strung top-to-bottom by the two ends the box names — the run that starts the
 * read (`has_before` false) above every other, the one that holds the tail
 * (`has_after` false) below every other, the rest in the order their answers
 * arrived, because the copy keeps order per answer and never across two answers
 * (`absorb`).
 *
 * Under them the tail's **live edge** — the turn in flight, what this device
 * still owes the box, the send on the wire: the rows of the tail no run holds,
 * which [`drawn_of`] draws under a window only where that window holds the tail
 * — so a pick of a ghost or of the pending answer survives the window moving,
 * exactly as a pick of a saved message does.
 *
 * An unpublished key is in no run and no row is drawn for it: it stays held in
 * `messages` (nothing here forgets a message) but it is not in this list, which
 * is the list of what a person could still be shown.
 */
export function held_of(tail, copy) {
	const list = []
	for (const run of in_order(copy?.runs ?? [])) {
		for (const key of run.keys) list.push(copy.messages.get(key))
	}
	list.push(...(tail ?? []).filter((m) => !holds(copy, m.node)))
	return list
}

/** The run holding a key, or null — a key nobody holds is "not here". */
function run_of(copy, key) {
	if (!key) return null
	return (copy?.runs ?? []).find((r) => r.keys.includes(key)) ?? null
}

/** The runs top-to-bottom, as far as the box's own facts reach: the read's own
 *  first run above every other, the one holding the tail below every other, and
 *  the rest — runs the box never joined — in the order their answers arrived
 *  (`join` keeps the newest answer's run first). A stable sort, so two runs the
 *  facts do not order keep the order they came in. */
function in_order(runs) {
	const rank = (run) => (run.has_before ? 0 : -1) + (run.has_after ? 0 : 1)
	return [...runs].sort((a, b) => rank(a) - rank(b))
}

/** The window's width: a whole number of keys, at least one. */
const bound = (limit) => Math.max(1, Math.floor(Number(limit)) || 1)

/** Do two runs touch, by the box's own facts? They share a key, or one's
 *  `before` names the other's last key — an answer's `before` is the message
 *  above *its own* first key, so the run it names is the one that ends there.
 *  (A `before` naming the other's *first* key is the same case, one where the
 *  runs share the keys between: both answers would hold them.) */
function touching(a, b) {
	if (a.before != null && a.before === b.keys[b.keys.length - 1]) return true
	if (b.before != null && b.before === a.keys[a.keys.length - 1]) return true
	return a.keys.some((k) => b.keys.includes(k))
}

/** The run list with `run` merged into everything it touches. The new answer is
 *  the base (its own order wins where two answers disagree); each touching run
 *  is merged into it, and the walk repeats because a merge can bring the
 *  growing run against one that stood apart. */
function join(runs, run) {
	let acc = run
	let rest = runs
	for (let again = true; again; ) {
		again = false
		const kept = []
		for (const other of rest) {
			if (touching(acc, other)) {
				acc = merge(other, acc)
				again = true
			} else kept.push(other)
		}
		rest = kept
	}
	return [acc, ...rest]
}

/**
 * Two touching runs as one, with the newer answer's own order the base: the keys
 * it drew, extended by what only the older run still knows — **above** its head
 * where the newer answer names the boundary key (`before`, which the older run
 * holds), and **below** its last key where the newer answer says more follows
 * (`has_after`: a page's cut, never a read's end). A key the newer answer no
 * longer holds is not glued across; it stops being held by any run, and its text
 * stays in the copy.
 */
function merge(older, newer) {
	const above = newer.before != null ? up_to(older.keys, newer.before) : []
	const at = older.keys.indexOf(newer.keys[newer.keys.length - 1])
	const below = newer.has_after && at >= 0 ? older.keys.slice(at + 1) : []
	return {
		keys: [...above, ...newer.keys, ...below],
		before: above.length ? older.before : newer.before,
		has_before: above.length ? older.has_before : newer.has_before,
		has_after: below.length ? older.has_after : newer.has_after,
	}
}

/** The keys up to and including `key`, or none when the run does not hold it. */
function up_to(keys, key) {
	const at = keys.indexOf(key)
	return at < 0 ? [] : keys.slice(0, at + 1)
}
