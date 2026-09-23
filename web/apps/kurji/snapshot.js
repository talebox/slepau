/**
 * The snapshot — the box ships you your own facts (`docs/room.md` §2),
 * and this module is the whole network half of the room: three doors in,
 * one module-scope cache out, every update a **new** snap object so a
 * component can key reactivity off identity (and `engine.js`'s per-snap
 * caches never go stale).
 *
 * - `GET /kurji/facts/mine` — every owned record's local facts, paged
 *   id-ascending; `on_page` fires per landed page so first paint doesn't
 *   wait for the last one. The **first page** also carries the box's own
 *   counts — the records still crossing (`arriving`) and one row per live
 *   run (`runs`, `docs/ingest_status.md` §5) — and each is folded only
 *   when the page actually holds it, so an older box's page leaves the
 *   snap alone.
 * - `GET /lanli/marks` — the librarian's own scores, word-major, floored
 *   at 0.01. Silence (no lanli) is an empty vocabulary, never an error.
 * - `GET /kurji/facts/places` — the one tree walk, pulled lazily
 *   (`load_places`): machine strip, mtime clock, folders, the spread.
 *   Its pages are **sparse** — a row exists only where the tree names the
 *   record — so the walk pages off the box's own `next` (the last id it
 *   looked at), never off the last row. Until it lands `snap.places` is
 *   `null` and the engine says settling.
 * - `POST /lanli/members` — the settling path for semantic text and
 *   `near`. Asked at the widest floor (0.01) and cached by `filter_key`,
 *   which ignores the detent — one ask serves every floor, the engine
 *   cuts locally exactly as the server's `answered` does. `null` in
 *   `snap.sets` means asked and in flight: `need_sets` won't ask twice.
 *   It rides the island's one bucket (`lanli.js`): while the door is
 *   refusing the ask never leaves, and its refusal holds every lanli ask
 *   for the wait the server named — a typed word must not spend what a
 *   walk's `/lanli/about` needs (the dev log, 22/Sep: 9 typed asks in
 *   4 s, the 9th refused, then the walk's ask refused 8 s later).
 *
 * Debounces and ping wiring are the components' job; this module only
 * knows how to pull and fold. The folds are exported pure so `node
 * --test` can hold them without a network.
 */
import { lanli, paced } from "./lanli.js"
import { fold_runs } from "./ingest.js"
import { filter_key, filter_name, make_filter } from "./views.js"

// The network layer, loaded only when a door is actually called —
// `views.js`'s own precedent, so plain `node --test` never resolves
// the `@utils` alias.
const net = () => import("@utils/network")

/** How many rows one facts page asks for — ~10 k records is two pages. */
const PAGE = 5000

const empty_snap = () => ({
	facts: new Map(),
	marks: new Map(),
	colours: new Map(),
	places: null,
	sets: new Map(),
})

// ── the pure folds ─────────────────────────────────────────────────────────

/** One `facts/mine` page in: a new snap, rows keyed by id in the door's
 * own id-ascending order (what newest's tie-break leans on). */
export const fold_facts_page = (snap, rows) => {
	const facts = new Map(snap.facts)
	for (const r of rows ?? []) if (r?.id != null) facts.set(r.id, r)
	return { ...snap, facts }
}

/** The `lanli/marks` body in: words keyed `${kind}:${word}` with their
 * marks as `Map<id, {s, told}>`, colours keyed by id. */
export const fold_marks = (snap, body) => {
	const marks = new Map()
	for (const w of body?.words ?? []) {
		if (!w?.word || !w?.kind) continue
		const m = new Map()
		for (const [id, s, told] of w.marks ?? []) m.set(id, { s, told: !!told })
		marks.set(`${w.kind}:${w.word}`, { kind: w.kind, word: w.word, marks: m })
	}
	const colours = new Map()
	for (const [id, anchor, purity] of body?.colours ?? []) colours.set(id, { anchor, purity })
	return { ...snap, marks, colours }
}

/** One `facts/places` page in: `places` becomes a Map on the first page
 * (the engine reads `null` as "the tree hasn't answered yet"). */
export const fold_places_page = (snap, rows) => {
	const places = new Map(snap.places ?? [])
	for (const r of rows ?? [])
		if (r?.id != null) places.set(r.id, { paths: r.paths ?? [], mtime: r.mtime })
	return { ...snap, places }
}

/** A `facts/mine` page's count of the records still crossing (`docs/room.md`
 * §2) onto the snap. The box counts once and sends it on the **first** page
 * only, so a page without one — every page after the first, and every page
 * of a box too old to count — leaves `snap.arriving` as it stands, same
 * snap object and all. Zero is a count like any other. */
export const fold_arriving = (snap, page) =>
	page?.arriving == null ? snap : { ...snap, arriving: page.arriving }

// ── the pull's own state (K2) ─────────────────────────────────────────────

/** How long one pull may go unanswered before the room stops believing a
 * request will answer: the latch opens again (a later ping, or a Try
 * again, may pull) and the screen says the box hasn't answered. The dev
 * box's whole snapshot is a handful of pages over a LAN; half a minute of
 * silence is not slow, it is gone. */
export const PULL_DEADLINE_MS = 30_000

/** What a pull that outlived its deadline says (`PULL_DEADLINE_MS`) — the
 * one failure with no door behind it. */
export const PULL_TIMEOUT_LINE =
	"Couldn't load the library. The box hasn't answered — it may still be working."

/** Whether a pull's wait is over. The only place the deadline is compared
 * — pure, so `node --test` can hold both halves of the rule without a
 * clock. */
export const pull_expired = (started, now, deadline = PULL_DEADLINE_MS) =>
	started != null && now - started >= deadline

/** Whether another pull may leave now: nothing is out, or what is out has
 * outlived its deadline. **A failed pull never latches** — its flight is
 * over — and neither does one that never settles: the latch is what turned
 * a single hung `GET /kurji/facts/mine` into a session-long silence, every
 * later drop refused by it (`docs/ui/audit_kurji.md` §3, K2). Pure. */
export const pull_open = (started, now, deadline = PULL_DEADLINE_MS) =>
	started == null || pull_expired(started, now, deadline)

/**
 * The room's one ask as one of four words — the whole vocabulary its
 * `!snap` screens are allowed, so a wordless spinner can never be the last
 * word:
 *
 *   "idle"    nobody has looked yet (an island that never opens the room)
 *   "loading" a pull is out and nothing has landed
 *   "ready"   a snap is on screen, whole or partial
 *   "failed"  nothing to show, and the sentence beside it says why
 *
 * A landed snap **beats an error**: page one may land and page three fail,
 * and the honest screen then is the partial library, never a failure notice
 * over it (`load_snapshot`'s progressive first paint). Pure. */
export const pull_state = ({ snap, started, err } = {}) =>
	snap ? "ready" : started != null ? "loading" : err ? "failed" : "idle"

// ── the cache ──────────────────────────────────────────────────────────────

let CACHE = null

/** The snap the module holds, or `null` — a component boots off this
 * before deciding to pull. */
export const cached = () => CACHE

/** Drop the cache — the `media` ping's move; the next reader pulls fresh. */
export const invalidate = () => {
	CACHE = null
}

/** Adopt a snap as the module's cache and hand it back — every door
 * lands through here, and a test can prime without a network. */
export const prime = (snap) => {
	CACHE = snap
	return snap
}

// ── the doors ──────────────────────────────────────────────────────────────

/**
 * Pull one whole snapshot: facts pages and marks in parallel, `places`
 * left `null` (that walk is `load_places`, pulled when a layout or strip
 * first wants it). `on_page(snap)` fires per landed facts page for
 * progressive first paint; the resolved snap is also the module cache.
 */
export async function load_snapshot(on_page) {
	const { fetchE } = await net()
	// No lanli is an empty vocabulary, not an error in the room's face.
	const marks_p = marks_door().catch(() => null)
	let snap = empty_snap()
	let after
	for (;;) {
		const page = await fetchE("/kurji/facts/mine", {
			query: { limit: PAGE, ...(after != null ? { after } : {}) },
		}).then((v) => v.json())
		const rows = page?.rows ?? []
		snap = fold_arriving(snap, page)
		snap = fold_runs(snap, page)
		if (rows.length) {
			snap = prime(fold_facts_page(snap, rows))
			after = rows[rows.length - 1].id
			on_page?.(snap)
		}
		if (!page?.more || !rows.length) break
	}
	const body = await marks_p
	if (body) snap = fold_marks(snap, body)
	return prime(snap)
}

/** `GET /lanli/marks` — the librarian's own scores, the one door
 * `load_snapshot` and the drop-in's freshness seam read. */
const marks_door = async () => {
	const { fetchE } = await net()
	return fetchE("/lanli/marks", { quiet: true }).then((v) => v.json())
}

/**
 * Re-read `/lanli/marks` and fold it onto the cached snap — the drop-in's
 * freshness seam (`Room.svelte`'s `drop` and `do_fence` called it after a
 * fence `in`). A drop-in is a told (`docs/kurji.md`, "the fence"): the
 * view holds the record through the question's own evidence, so the
 * moment the told is committed the room must re-read the marks or the
 * file lands server-side and stays invisible here — `load_snapshot`
 * reads the same door, but as one leg of a whole pull, which may be
 * refused by the latch or coalesced behind a ping (`store.js`'s
 * `pull_open`), and a pull already out read its marks before the fence
 * was even called. Nothing else is re-read: the new record's own facts
 * arrive with their pull, and this seam is the marks. A read that fails
 * leaves the snap exactly as it stands — stale beats blank.
 *
 * Takes its door as an argument (defaulting to the real one) so `node
 * --test` can hold the seam without a wire — `walk_places`' `get_page`
 * precedent. Answers the new snap, also adopted as the module cache.
 */
export async function refresh_marks(get_marks = marks_door) {
	const old = cached()
	if (!old) return old
	const body = await get_marks().catch(() => null)
	if (!body) return cached() ?? old
	return prime(fold_marks(cached() ?? old, body))
}

/**
 * The places walk itself, over any page source — `get_page(after)` answers
 * one page — so `node --test` can hold it without a network.
 *
 * Places pages are **sparse**: a row exists only where the tree names the
 * record, so a page can land empty with the whole rest of the box still
 * ahead of it. The cursor is therefore the box's `next`, the last id it
 * looked at (past the last row, and there even when there is no row at
 * all), falling back to the last row's id for a box too old to send one.
 * A page that claims `more` but hands back nothing new to page from ends
 * the walk: no box, however confused, gets to spin this forever.
 *
 * Answers a snap whose `places` is a Map even when nothing was named —
 * the walk is over, and the engine reads a Map as answered.
 */
export async function walk_places(snap, get_page) {
	let cur = { ...snap, places: new Map(snap.places ?? []) }
	let after
	for (;;) {
		const page = await get_page(after)
		const rows = page?.rows ?? []
		if (rows.length) cur = fold_places_page(cur, rows)
		const next = page?.next ?? rows[rows.length - 1]?.id
		if (!page?.more || next == null || next === after) return cur
		after = next
	}
}

/**
 * Pull the tree's word onto an existing snap: a new snap with `places`
 * set (and cached), everything else shared. Machine chips, the mtime
 * clock, folders and the spread wake up when this lands.
 */
export async function load_places(snap) {
	const { fetchE } = await net()
	const get_page = (after) =>
		fetchE("/kurji/facts/places", {
			query: { limit: PAGE, ...(after != null ? { after } : {}) },
		}).then((v) => v.json())
	return prime(await walk_places(snap, get_page))
}

/**
 * Which filters want a `/lanli/members` ask right now: every chosen
 * semantic text and `near` the question holds, plus the live tail when
 * non-empty — minus everything already landed or already in flight
 * (`sets` holds `null` while an ask is out). The answer is what a
 * component hands to `ask_sets`, on its own ~300 ms debounce.
 */
export function need_sets(snap, question) {
	const sets = snap?.sets ?? new Map()
	const membership = question?.membership ?? {}
	const out = []
	const seen = new Set()
	const want = (f) => {
		const key = filter_key(f)
		if (sets.has(key) || seen.has(key)) return
		seen.add(key)
		out.push(f)
	}
	for (const g of ["all_of", "any_of", "none_of"])
		for (const f of membership[g] ?? [])
			if (f?.type === "text" || f?.type === "near") want(f)
	const tail = String(question?.q ?? "").trim()
	if (tail) want(make_filter("text", tail))
	return out
}

/** kurji's `{type, value}` wire as lanli's own clause shape
 * (`lanli/resolve.rs` `Filter`): one key each, `min` a float. Asked at
 * the widest floor the door has, so the one cached set serves every
 * floor the person sets afterwards — the engine floors locally, like the
 * server's `answered` (`snapshot.js`'s own contract).
 *
 * A `near` clause is asked the same way: `threshold: 0` is the widest
 * cut on the cosine axis (a cosine of zero is not a hit — `near.rs:660`'s
 * `score > 0.0` — so nothing that could ever answer is left out), and
 * the bar's cut then slides against the landed map with no second ask.
 * The engine keeps the name-literal family whatever the cut, exactly as
 * the door does (`near.rs:652`), so the local answer is the door's. */
const lanli_clause = (f) =>
	f.type === "near"
		? { near: { ...f.value, threshold: 0 } }
		: { [f.type]: filter_name(f), min: 0.01 }

/**
 * `POST /lanli/members`, through the island's one bucket (`lanli.js`):
 * every view of the service draws on one per-IP bucket in the server too
 * (`slepau/lanli/src/serve.rs`, the relaxed tier), so the settling asks a
 * typed question makes must not spend what a walk's `/lanli/about`
 * needs. While the bucket is closed this door refuses on the spot — the
 * ask never leaves the client — and a 429 holds every lanli ask for the
 * wait the server named.
 *
 * `ask_sets` takes the ask as its third argument (defaulting to this
 * door), so `node --test` can count asks without a wire —
 * `walk_places`'s `get_page` precedent.
 */
export const ask_members = paced(lanli, async (body) => {
	const { fetchJson } = await net()
	return fetchJson("/lanli/members", { quiet: true, body }).then((v) => v.json())
})

/**
 * Ask the librarian for the sets and fold the answer in: a new snap per
 * step — first with each key marked `null` (in flight, visible to any
 * concurrent `need_sets` through the cache), then with the landed
 * `Map<id, score>`s. A failed ask un-marks the keys so the next
 * keystroke can ask again, and rethrows.
 *
 * The mark and the landing each work from the module cache at their own
 * moment, never from the `snap` the caller read (`cached() ?? snap`): a
 * members ask takes hundreds of ms, and a re-pull, another word's answer
 * or a reverted refusal can land in between. Spreading the stale `asking`
 * snap back would rewind all of them — the running dev log shows the
 * shape: a landed `horse` un-landed by a slower `hor`'s answer, so the
 * room asked `horse` a second time.
 *
 * A key that already has an answer when this one lands is a superseded
 * ask — a set is a pure function of the filter, so the newer answer is
 * the same set, and this one changes nothing, not even the snap's
 * identity.
 */
export async function ask_sets(snap, filters, ask = ask_members) {
	if (!filters?.length) return snap
	const keys = filters.map((f) => filter_key(f))
	const base = cached() ?? snap
	const marked = new Map(base.sets)
	for (const key of keys) marked.set(key, null)
	const asking = prime({ ...base, sets: marked })
	try {
		const answer = await ask({ filters: filters.map(lanli_clause) })
		const cur = cached() ?? asking
		const sets = new Map(cur.sets)
		let landed = false
		filters.forEach((f, i) => {
			const key = keys[i]
			if (sets.get(key) != null) return
			const set = new Map()
			for (const [id, score] of answer?.sets?.[i] ?? []) set.set(id, score)
			sets.set(key, set)
			landed = true
		})
		return landed ? prime({ ...cur, sets }) : cur
	} catch (err) {
		const cur = cached() ?? asking
		const sets = new Map(cur.sets)
		let reverted = false
		// Only keys still in flight: a key another ask has since landed is
		// not this refusal's to un-land.
		for (const key of keys)
			if (sets.get(key) === null) {
				sets.delete(key)
				reverted = true
			}
		if (reverted) prime({ ...cur, sets })
		throw err
	}
}
