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
 *   count of the records still crossing (`arriving`) and its own clock
 *   (`now`, unix seconds, what the run card measures the rows' ages
 *   against). Each is folded only when the page actually holds it, so an
 *   older box's page leaves the snap alone. The page **no longer carries
 *   the run view**: the runs have exactly one door of their own, and one
 *   number never has two sources (`docs/ingest_status.md` §6).
 * - `GET /kurji/ingest/runs` — the run view's own one-ask door
 *   (`docs/ingest_status.md` §6): one row per live run, newest first, and
 *   the box's clock beside them, one pass over the asker's own records —
 *   no facts pages, no places walk, no marks. An ingest pings; the card
 *   asks this and nothing else. A box too old to have the door 404s, and
 *   the room simply has no run card.
 * - `GET /kurji/marks` — the librarian's own scores, word-major, floored
 *   at 0.01. **Succeeding and failing are two different snapshots**
 *   (`docs/room.md` §2): a failed read is *unanswered*, never an empty
 *   vocabulary, so every reader of `snap.marks` (the engine's judge, the
 *   rail's strips, the shelf's cards) treats a failed state as settling
 *   and says the box's own sentence.
 * - `GET /kurji/facts/places` — the one tree walk, pulled lazily
 *   (`load_places`): machine strip, mtime clock, folders, the spread.
 *   Its pages are **sparse** — a row exists only where the tree names the
 *   record — so the walk pages off the box's own `next` (the last id it
 *   looked at), never off the last row. Until it lands wholly
 *   `snap.places` answers nothing: a failure or an early end is a *state*
 *   (`sources.places`), never a zero count and never a silent "0 places".
 * - `POST /kurji/members` — the settling path for semantic text and
 *   `near`. Asked at the widest floor (0.01) and cached by `filter_key`,
 *   which ignores the detent — one ask serves every floor, the engine
 *   cuts locally exactly as the server's `answered` does. `null` in
 *   `snap.sets` means asked and in flight: `need_sets` won't ask twice.
 *   A refusal past which the ask never landed leaves `{refused}` — the
 *   box's sentence, a state of its own — and **so does a wait that
 *   outlived its deadline** (`ASK_DEADLINE_MS`, `expire_asks`): the room
 *   turns the `…` into `ASK_TIMEOUT_LINE` and owes the key **one** re-ask
 *   (`owed_sets`, `ASK_TRIES`), which the settling loop fires on its own
 *   wake and only with the bucket open — never off a keystroke, never a
 *   loop (`ask_wake_ms`).
 *   It rides the island's one bucket (`lanli.js`): while the door is
 *   refusing the ask never leaves, and its refusal holds every lanli ask
 *   for the wait the server named — a typed word must not spend what a
 *   walk's `/kurji/about` needs (the dev log, 22/Sep: 9 typed asks in
 *   4 s, the 9th refused, then the walk's ask refused 8 s later).
 *
 * **One answer state per source** (`snap.sources`, `docs/room.md` §2):
 * `facts` (did the paging walk complete?), `places` (did the tree walk
 * end, and wholly?) and `marks` (did the librarian answer?) are each
 * `idle` · `loading` · `landed` · `partial` · `failed`, with the box's own
 * sentence when it refused. A surface may print what a landed walk says
 * and nothing else: `…` while one is out, the door's words when one
 * failed. The facts door states **no total** (`facts.rs`'s `MinePage`),
 * so a walk that stopped short is `partial` — never sold as the whole
 * library.
 *
 * **One source of truth for asks.** A set is asked against a *corpus*
 * (the snapshot's own `facts` and `marks` maps); it lands only while that
 * corpus is still the live one, and a fresh facts or marks read retires
 * every answer asked before it (`docs/room.md` §2 — no re-pull keeps a
 * stale set, no landing rewinds a fresh page).
 *
 * Debounces and ping wiring are the components' job; this module only
 * knows how to pull and fold. The folds are exported pure so `node
 * --test` can hold them without a network.
 */
import { lanli, paced } from "./lanli.js"
import { fold_runs } from "./ingest.js"
import { filter_key, group_list, make_filter, read_filter, refusal_line } from "./views.js"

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
	// Until the runs door answers (`GET /kurji/ingest/runs`); an old box has
	// no such door, and `null` is how the card tells "no run view" from a
	// door that answered an empty view.
	runs: null,
	sets: new Map(),
	// The `/kurji/members` bookkeeping (`docs/room.md` §2): key →
	// `{at, tries}`, the deadline a wait is bounded by (`expire_asks`) and
	// the ask count the one re-ask rides (`owed_sets`). Never a wire shape
	// — the client's own clock, kept beside the sets so identity stays the
	// snapshot's.
	asks: new Map(),
	// One answer state per source: `idle` (nobody asked), `loading` (a
	// read is out), `landed` (it answered, wholly), `partial` (some of it
	// landed and the rest never came) or `failed` (nothing did), with the
	// box's own sentence beside a partial or a failure.
	sources: {
		facts: { state: "idle", why: "" },
		places: { state: "idle", why: "" },
		marks: { state: "idle", why: "" },
	},
})

// ── the answer states, read and written ───────────────────────────────────

/** The state of one source, or the caller's own floor when the snap says
 * nothing (a hand-built snapshot, a test's): `places` with a Map on it
 * answered, everything else is as whole as its own fields claim. */
export const places_state = (snap) =>
	snap?.sources?.places?.state ?? (snap?.places != null ? "landed" : "idle")
export const facts_state = (snap) => snap?.sources?.facts?.state ?? "landed"
export const marks_state = (snap) => snap?.sources?.marks?.state ?? "landed"

/** The box's own sentence when a source came up short (`partial`) or
 * never answered (`failed`), `""` while it is whole or still out. */
export const source_refusal = (snap, name) => {
	const s = snap?.sources?.[name]
	return s?.state === "partial" || s?.state === "failed" ? (s.why ?? "") : ""
}

/** One source's state onto a snap — **a new snap object**, always
 * (`snapshot.js`'s own contract: identity is what reactivity and the
 * per-snap caches key off). Pure. */
export const mark_source = (snap, name, state, why = "") => ({
	...snap,
	sources: { ...(snap?.sources ?? {}), [name]: { state, why } },
})

/** The landed `/kurji/members` answer for one filter key, or `null` — a
 * refusal and an ask still in flight both answer `null`; `set_refusal`
 * is what tells them apart. */
export const set_answer = (snap, key) => {
	const got = snap?.sets?.get(key)
	return got instanceof Map ? got : null
}

/** The box's sentence for a word-set that never landed, `""` for a
 * landed answer and for an ask still out. */
export const set_refusal = (snap, key) => {
	const got = snap?.sets?.get(key)
	return got && typeof got.refused === "string" ? got.refused : ""
}

/** Whether one ask may land in another snapshot at all: a set answers
 * **a corpus** — the snapshot's own `facts` and `marks` maps — and any
 * fresh read of either is a different one (`docs/room.md` §2). Pure. */
export const same_corpus = (a, b) =>
	!!a && !!b && a.facts === b.facts && a.marks === b.marks

// ── the pure folds ─────────────────────────────────────────────────────────

/** One `facts/mine` page in: a new snap, rows keyed by id in the door's
 * own id-ascending order (what newest's tie-break leans on). A page whose
 * `rows` isn't a list folds nothing — a shape, never a crash. */
export const fold_facts_page = (snap, rows) => {
	const facts = new Map(snap.facts)
	for (const r of Array.isArray(rows) ? rows : []) if (r?.id != null) facts.set(r.id, r)
	return { ...snap, facts }
}

/** The `lanli/marks` body in: words keyed `${kind}:${word}` with their
 * marks as `Map<id, {s, told}>`, colours keyed by id. A body in the wrong
 * shape folds an empty vocabulary, never a throw. */
export const fold_marks = (snap, body) => {
	const marks = new Map()
	for (const w of Array.isArray(body?.words) ? body.words : []) {
		if (!w?.word || !w?.kind) continue
		const m = new Map()
		for (const row of Array.isArray(w.marks) ? w.marks : [])
			if (Array.isArray(row)) m.set(row[0], { s: row[1], told: !!row[2] })
		marks.set(`${w.kind}:${w.word}`, { kind: w.kind, word: w.word, marks: m })
	}
	const colours = new Map()
	for (const row of Array.isArray(body?.colours) ? body.colours : [])
		if (Array.isArray(row)) colours.set(row[0], { anchor: row[1], purity: row[2] })
	return { ...snap, marks, colours }
}

/** One `facts/places` page in: `places` becomes a Map on the first row
 * (the engine reads `null` as "the tree hasn't answered yet"). A page
 * whose `rows` isn't a list folds nothing. */
export const fold_places_page = (snap, rows) => {
	const places = new Map(snap.places ?? [])
	for (const r of Array.isArray(rows) ? rows : [])
		if (r?.id != null) places.set(r.id, { paths: Array.isArray(r.paths) ? r.paths : [], mtime: r.mtime })
	return { ...snap, places }
}

/** A `facts/mine` page's count of the records still crossing (`docs/room.md`
 * §2) onto the snap. The box counts once and sends it on the **first** page
 * only, so a page without one — every page after the first, and every page
 * of a box too old to count — leaves `snap.arriving` as it stands, same
 * snap object and all. Zero is a count like any other. */
export const fold_arriving = (snap, page) =>
	page?.arriving == null ? snap : { ...snap, arriving: page.arriving }

/** The **box's clock** off a door's answer (`docs/ingest_status.md` §5) —
 * unix seconds, beside `arriving` on `facts/mine`'s first page and beside
 * the rows in the runs door's own answer (`GET /kurji/ingest/runs`, §6).
 * The run card measures every age against it (`apps/kurji/ingest.js`'s
 * `runs_news` and `quiet_line`): the row's stamps are the box's, so the
 * browser's clock never enters the subtraction. A body without one leaves
 * the snap as it stands, same object and all — an explicit `null`
 * included — so nothing flickers and an old box's room keeps behaving as
 * it did. */
export const fold_now = (snap, page) =>
	page?.now == null ? snap : { ...snap, now: Number(page.now) }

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
 * later drop refused by it (`docs/ui/plan.md` §Owed, K2). Pure. */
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
 * Pull one whole snapshot: the facts pages, marks and the runs door in
 * parallel, `places` left for its own walk (`load_places`). `on_page(snap)`
 * fires per landed facts page for progressive first paint.
 *
 * Every answer carries its **source state** (`docs/room.md` §2): the walk
 * ends `facts: landed`; a page that failed after some landed is `partial`,
 * with the sentence, and the pull answers that partial library rather than
 * pretending the pages it has are the whole of it. Nothing landed at all
 * throws — the pull's own failure (`store.js`'s `pull_state`). The marks
 * leg is answered the same way, `failed` with the door's words instead of
 * a silently empty vocabulary. A runs failure is tolerated **silently**:
 * an old box has no such door, and the room then simply has no run card.
 * Neither narrow door may take the whole pull down with it.
 *
 * **No page primes the module cache** (`docs/room.md` §2's ask rules): a
 * mid-pull ask must not be handed a half-pulled snapshot. The caller
 * adopts the answer once — and only while its own pull is still the
 * current one (`store.js`'s token check).
 */
export async function load_snapshot(on_page) {
	// Both narrow doors run beside the facts pages and land as states of
	// their own: a refusal is an unanswered question, never an empty
	// vocabulary or a missing run view (`docs/room.md` §2). The failures
	// ride along rather than rejecting, so one dead leg can't take the
	// whole pull down with it.
	const marks_p = marks_door().then(
		(body) => ({ body }),
		(err) => ({ err }),
	)
	const runs_p = runs_door().then(
		(body) => ({ body }),
		() => ({ err: true }),
	)
	let snap = await walk_facts(mark_source(empty_snap(), "marks", "loading"), facts_door, on_page)
	const marks = await marks_p
	snap = marks.err
		? mark_source(
				snap,
				"marks",
				"failed",
				refusal_line("Couldn't read the librarian's words", marks.err),
			)
		: mark_source(fold_marks(snap, marks.body), "marks", "landed")
	// The run view's own answer, folded whole — its rows and the box's clock
	// beside them. A dead runs door leaves the snap exactly as it stands.
	const runs = await runs_p
	return runs.err ? snap : fold_now(fold_runs(snap, runs.body), runs.body)
}

/** `GET /kurji/facts/mine` — one page of the library, `after` the box's own
 * cursor (the id-ascending pages `fold_facts_page` folds). The same query
 * the pull has always built; `load_snapshot` and `refresh_facts` share it. */
const facts_door = async (after) => {
	const { fetchE } = await net()
	return fetchE("/kurji/facts/mine", {
		query: { limit: PAGE, ...(after != null ? { after } : {}) },
	}).then((v) => v.json())
}

/** `GET /kurji/ingest/runs` — the run view's own one-ask door
 * (`docs/ingest_status.md` §6): the asker's own runs, newest first, and the
 * box's clock beside them, one pass over the asker's records — no facts
 * pages, no places walk, no marks. Quiet: the run card is the room's extra,
 * never news for the corner gear. */
const runs_door = async () => {
	const { fetchE } = await net()
	return fetchE("/kurji/ingest/runs", { quiet: true }).then((v) => v.json())
}

/** `GET /kurji/marks` — the librarian's own scores, the one door
 * `load_snapshot` and the drop-in's freshness seam read. */
const marks_door = async () => {
	const { fetchE } = await net()
	return fetchE("/kurji/marks", { quiet: true }).then((v) => v.json())
}

/**
 * Reads `/kurji/marks` and folds it onto the cached snap — the drop-in's
 * freshness seam (`Room.svelte`'s `drop`/`land_drops` and `do_fence` called
 * it after a fence `in`). A drop-in is a told (`docs/kurji.md`, "the
 * fence"): the view holds the record through the question's own evidence,
 * so the moment the told is committed the room must re-read the marks or
 * the file lands server-side and stays invisible here — `load_snapshot`
 * reads the same door, but as one leg of a whole pull, which may be
 * refused by the latch or coalesced behind a ping (`store.js`'s
 * `pull_open`), and a pull already out read its marks before the fence
 * was even called. Nothing else is re-read: the new record's own facts
 * arrive with their pull, and this seam is the marks. **A read that fails
 * leaves the words it has — stale beats blank — and says so**: the marks
 * stay, and `sources.marks` reads `failed` with the door's sentence, the
 * same state `load_snapshot` puts there, so a surface printing the stale
 * words never pretends the read that produced them is whole (`docs/room.md`
 * §2).
 *
 * Takes its door as an argument (defaulting to the real one) so `node
 * --test` can hold the seam without a wire — `walk_places`' `get_page`
 * precedent. Answers the new snap, also adopted as the module cache.
 *
 * **A fresh marks read is a new corpus**: every `/kurji/members` answer
 * asked before it may be stale by exactly the told it now holds, so the
 * sets go and the settling loop re-asks what the question still asks
 * (`docs/room.md` §2, `same_corpus`). A failed read is **not** a new
 * corpus: the `facts` and `marks` maps are the ones the sets were asked
 * against, so the sets stay — and their ask stamps with them.
 */
export async function refresh_marks(get_marks = marks_door) {
	const old = cached()
	if (!old) return old
	let body = null
	let err = null
	try {
		body = await get_marks()
	} catch (e) {
		err = e
	}
	const cur = cached() ?? old
	if (!body)
		return prime(
			mark_source(
				cur,
				"marks",
				"failed",
				refusal_line("Couldn't read the librarian's words", err),
			),
		)
	const fresh = mark_source(fold_marks(cur, body), "marks", "landed")
	// A new corpus starts the ask bookkeeping over with its sets: a stamp
	// carried across would spend the one re-ask a *new* ask is owed
	// (`ASK_TRIES` counts per corpus, like the answers themselves).
	return prime({ ...fresh, sets: new Map(), asks: new Map() })
}

/**
 * The naming leg's refresh (`resource_ping.js`'s `facts`): reads the facts
 * pages and folds them onto the **live cached snapshot**, so places, marks,
 * sets, asks and runs all survive — the naming leg is the one ping that
 * makes records newly visible, and it must not cost the room a places walk
 * or a marks read (`docs/ingest_status.md` §6). Never asks marks, never
 * asks places, and pulls nothing when nothing is cached.
 *
 * A landed read **is a fresh facts map**, which is a new corpus for
 * `same_corpus`, exactly as a fresh facts read always is (`docs/room.md`
 * §2): every answer asked against the library that was replaced may be
 * stale by what the naming leg just landed, so the room re-asks.
 *
 * **The answer is primed only while the cache it started from is still
 * the live one**: the walk takes pages, and a newer snapshot adopted
 * meanwhile (a whole pull, another refresh) must not be overwritten by
 * this older read — the live cache is handed back instead. A failed walk
 * is a state, not a no-op: `partial`/`failed` with the box's sentence is
 * primed over the library it kept — stale beats blank, and says so
 * (`refresh_marks`' precedent).
 *
 * Takes its door as an argument (defaulting to the real one) so `node
 * --test` can hold it without a wire — `walk_places`' `get_page`
 * precedent.
 */
export async function refresh_facts(get_page = facts_door) {
	const old = cached()
	if (!old) return old
	let fresh
	try {
		fresh = await walk_facts(old, get_page)
	} catch (err) {
		// Nothing landed and the snapshot held no facts to keep either:
		// the walk's own failure, said in the room's sentence.
		fresh = mark_source(
			old,
			"facts",
			"failed",
			refusal_line("Couldn't finish loading the library", err),
		)
	}
	const cur = cached()
	return cur === old ? prime(fresh) : cur
}

/**
 * The run view's own one ask (`resource_ping.js`'s `runs`, `Index.svelte`'s
 * slow beat): reads `GET /kurji/ingest/runs` and folds its rows and the
 * box's clock onto the live snapshot (`fold_runs` + `fold_now`) — one
 * request, no facts pages, no places walk, no marks. The card's numbers
 * come from this door and nowhere else (`docs/ingest_status.md` §6).
 *
 * **A failed ask leaves the snapshot untouched and silent** — no source
 * state, no sentence: the run view is the room's extra, an old box has no
 * such door, and the card simply doesn't move — the box's own truth is
 * re-asked on the next ping or beat. The same cache-identity guard as
 * `refresh_facts`: an answer that lands after a newer snapshot was adopted
 * is discarded, and the live cache is handed back.
 *
 * Takes its door as an argument (defaulting to the real one) so `node
 * --test` can hold it without a wire — `refresh_marks`' precedent.
 */
export async function refresh_runs(get_runs = runs_door) {
	const old = cached()
	if (!old) return old
	let body = null
	try {
		body = await get_runs()
	} catch {
		return cached() ?? old
	}
	const fresh = fold_now(fold_runs(old, body), body)
	const cur = cached()
	return cur === old ? prime(fresh) : cur
}

/**
 * The facts walk itself, over any page source — `get_page(after)` answers
 * one page — so `node --test` can hold it without a network. The sibling
 * of `walk_places`, and the facts leg of `load_snapshot`.
 *
 * Folds each page onto the snap it was given: the first page's `arriving`
 * count and the box's `now` (`fold_arriving`/`fold_now`, both no-ops when
 * the page doesn't carry them), and the rows keyed by id
 * (`fold_facts_page`), which pages off the last row's own id. `on_page`
 * fires after a page with rows, for progressive first paint — the same
 * progressive walk `load_snapshot`'s caller has always driven. The walk
 * ends when a page says no more or hands back no rows to page from (no
 * box, however confused, gets to spin this forever) and the `facts` source
 * then reads `landed`.
 *
 * **The runs are not this walk's to fold** (`docs/ingest_status.md` §6):
 * the facts page no longer carries them, and a page that carries a `runs`
 * field anyway is another door's answer, left alone.
 *
 * A page that throws ends the walk as a state: `partial` with the box's
 * sentence when a page already landed (the rows that did stay), `failed`
 * the same way when the very first page died over a snap that already held
 * a library (`refresh_facts`'s stale-beats-blank — the library stays, the
 * source says the read failed). It **rethrows only when not one fact
 * landed and the accumulated snap has no facts at all**: the room's first
 * load, where that throw is what makes a dead first pull `pull_state`'s
 * `failed`. Nothing here primes the cache (`docs/room.md` §2's ask rules).
 */
export async function walk_facts(snap, get_page, on_page) {
	let cur = mark_source(snap, "facts", "loading")
	let after
	let pages = 0
	for (;;) {
		let page
		try {
			page = await get_page(after)
		} catch (err) {
			if (!cur.facts.size) throw err
			return mark_source(
				cur,
				"facts",
				pages ? "partial" : "failed",
				refusal_line("Couldn't finish loading the library", err),
			)
		}
		pages++
		const rows = Array.isArray(page?.rows) ? page.rows : []
		cur = fold_arriving(cur, page)
		cur = fold_now(cur, page)
		if (rows.length) {
			cur = fold_facts_page(cur, rows)
			after = rows[rows.length - 1]?.id
			on_page?.(cur)
		}
		if (!page?.more || !rows.length) break
	}
	return mark_source(cur, "facts", "landed")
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
 * **A walk is over or it isn't** (`docs/room.md` §2). Over, `places` is a
 * Map even when nothing was named — the engine reads a Map as answered.
 * Not over — a page failed — the rows that landed stay, `sources.places`
 * says `partial` (or `failed`, when the very first page died) with the
 * door's sentence, and a walk that named nothing leaves `places` `null`:
 * never a zero the room could print as "0 places". Never throws.
 */
export async function walk_places(snap, get_page) {
	let cur = mark_source(snap, "places", "loading")
	let after
	let pages = 0
	for (;;) {
		let page
		try {
			page = await get_page(after)
		} catch (err) {
			return mark_source(
				cur,
				"places",
				pages ? "partial" : "failed",
				refusal_line("Couldn't read where these live", err),
			)
		}
		pages++
		const rows = Array.isArray(page?.rows) ? page.rows : []
		if (rows.length) cur = fold_places_page(cur, rows)
		const next = page?.next ?? rows[rows.length - 1]?.id
		if (!page?.more || next == null || next === after)
			return mark_source({ ...cur, places: cur.places ?? new Map() }, "places", "landed")
		after = next
	}
}

/**
 * Pull the tree's word onto an existing snap: a new snap with `places`
 * set when the walk lands wholly, everything else shared. Machine chips,
 * the mtime clock, folders and the spread wake up when this lands. An
 * early end or a failure answers a `partial`/`failed` snap instead
 * (`walk_places`), which the caller publishes like any other — the
 * sentence rides the source, and nothing here throws.
 */
export async function load_places(snap) {
	const { fetchE } = await net()
	const get_page = (after) =>
		fetchE("/kurji/facts/places", {
			query: { limit: PAGE, ...(after != null ? { after } : {}) },
		}).then((v) => v.json())
	return walk_places(snap, get_page)
}

/**
 * Which filters want a `/kurji/members` ask right now: every chosen
 * semantic text and `near` the question holds, plus the live tail when
 * non-empty — minus everything already landed, already in flight
 * (`sets` holds `null` while an ask is out, inside its deadline), or
 * already answered at all: a `{refused}` set is the box's word, and a
 * timed-out one is the deadline's (`expire_asks`) — neither is a new ask,
 * and hammering a word is not what a keystroke should do. The one re-ask a
 * timed-out set is owed is `owed_sets`' own list, fired by the settling
 * loop's wake, never by a keystroke.
 *
 * **Read the sets as `expire_asks` left them**: an ask past
 * `ASK_DEADLINE_MS` must have been expired already (the loop does it before
 * this call), or a `null` still reads as a live wait. The answer is what a
 * component hands to `ask_sets`, on its own ~300 ms debounce.
 */
export function need_sets(snap, question) {
	const sets = snap?.sets ?? new Map()
	const membership = question?.membership ?? {}
	const out = []
	const seen = new Set()
	const want = (f) => {
		// A clause nobody here can read is never askable — the door would
		// be sent a shape it never had, and the question has already settled
		// with the box's own sentence (`views.js`'s `read_filter`).
		if (read_filter(f).unreadable) return
		const key = filter_key(f)
		// Only a key nobody has asked yet: `undefined` is un-asked, and every
		// entry — a landed Map, a live `null`, a refusal, a timeout — is an
		// answer the loop already has.
		if (sets.get(key) !== undefined || seen.has(key)) return
		seen.add(key)
		out.push(f)
	}
	for (const g of ["all_of", "any_of", "none_of"])
		for (const f of group_list(membership, g)) if (f?.type === "text" || f?.type === "near") want(f)
	const tail = String(question?.q ?? "").trim()
	if (tail) want(make_filter("text", tail))
	return out
}

/** The filters the question asks whose ask **outlived its deadline** and
 * that are still owed the one re-ask (`ASK_TRIES`): the entry
 * `expire_asks` wrote is a timeout (`again: true`) and its stamped tries
 * are below the ceiling. A door refusal is never here (the box said no),
 * and neither is an ask inside its deadline (a live wait) or one whose
 * re-ask is spent (a second timeout is final).
 *
 * This is deliberately a list of its own: `need_sets` is the keystroke's
 * road, and a re-ask may only leave when the bucket frees, on the settling
 * loop's own wake — so the caller asks these with `lanli.js`'s bucket
 * open, and nothing re-asks off a keystroke (`ask_wake_ms` says when). */
export function owed_sets(snap, question) {
	const sets = snap?.sets ?? new Map()
	const membership = question?.membership ?? {}
	const out = []
	const seen = new Set()
	const want = (f) => {
		if (read_filter(f).unreadable) return
		const key = filter_key(f)
		const got = sets.get(key)
		if (seen.has(key) || got?.again !== true) return
		if (ask_tries_left(snap, key) <= 0) return
		seen.add(key)
		out.push(f)
	}
	for (const g of ["all_of", "any_of", "none_of"])
		for (const f of group_list(membership, g)) if (f?.type === "text" || f?.type === "near") want(f)
	const tail = String(question?.q ?? "").trim()
	if (tail) want(make_filter("text", tail))
	return out
}

/**
 * How long one `/kurji/members` ask may stay in flight before the room
 * stops calling it a wait. The door answers out of kurji's own store,
 * in-process since `docs/lanli_plan.md` §5.2, a
 * handful of seconds on a full box; twenty seconds of silence is not slow,
 * it is gone — past it the answer is the deadline's sentence
 * (`ASK_TIMEOUT_LINE`) and one re-ask, never an endless `…`.
 */
export const ASK_DEADLINE_MS = 20_000

/** How many asks one filter key may ever cost this search: the first ask
 * and **one** re-ask. A second timeout is final, so nothing here can loop.
 */
export const ASK_TRIES = 2

/** What a `/kurji/members` ask past its deadline says — the deadline's own
 * sentence, in the room's voice, distinct from the door's refusal words. */
export const ASK_TIMEOUT_LINE = "The librarian didn't answer in time."

/** Whether one stamped ask outlived its deadline. Pure. */
export const ask_expired = (ask, now) =>
	ask != null && now - (ask.at ?? 0) >= ASK_DEADLINE_MS

/** Whether an ask may be stamped again (a fresh ask or the one owed
 * re-ask): `tries` counts every ask a key has cost, and the ceiling is
 * `ASK_TRIES`. Pure. */
export const ask_tries_left = (snap, key) =>
	ASK_TRIES - (snap?.asks?.get(key)?.tries ?? 0)

/**
 * The deadline's own pass: every in-flight ask (`sets` holds `null`) whose
 * stamp has outlived `ASK_DEADLINE_MS` becomes a **definite answer** —
 * `{refused: ASK_TIMEOUT_LINE, again: true}`, the room's own sentence for a
 * wait that will not end, so no surface prints `…` forever — while its
 * try count stays on `snap.asks` so `owed_sets` can still tell the one owed
 * re-ask from a spent one. A late answer that lands anyway is not undone
 * here (the entry is a Map by then); the snap this came from is untouched.
 * Pure, and answers the same snap when nothing expired — identity is what
 * a component re-renders on.
 */
export const expire_asks = (snap, now = Date.now()) => {
	const sets = snap?.sets
	const asks = snap?.asks
	if (!(sets instanceof Map) || !(asks instanceof Map) || !asks.size) return snap
	let out = null
	for (const [key, ask] of asks) {
		if (sets.get(key) !== null || !ask_expired(ask, now)) continue
		if (!out) out = new Map(sets)
		out.set(key, { refused: ASK_TIMEOUT_LINE, again: true })
	}
	return out ? { ...snap, sets: out } : snap
}

/** When the settling loop must wake next, in ms from `now`: the earliest
 * in-flight deadline, or the bucket's own wait when a re-ask is owed —
 * `null` when there is nothing to wake for. Pure: the bucket's wait comes
 * in (`lanli.js`'s `Bucket.wait_ms`), so `node --test` can hold the timing
 * without a clock or a socket. */
export const ask_wake_ms = (snap, question, wait_ms = 0, now = Date.now()) => {
	const due = next_ask_due(snap)
	const owed = owed_sets(snap, question).length > 0
	if (due == null && !owed) return null
	if (due == null) return Math.max(0, wait_ms)
	if (!owed) return Math.max(0, due - now)
	return Math.min(Math.max(0, due - now), Math.max(0, wait_ms))
}

/** When the earliest in-flight ask's deadline lands, as an absolute ms
 * stamp — `null` when nothing is out. Pure. */
export const next_ask_due = (snap) => {
	const sets = snap?.sets
	const asks = snap?.asks
	if (!(sets instanceof Map) || !(asks instanceof Map)) return null
	let due = null
	for (const [key, ask] of asks) {
		if (sets.get(key) !== null) continue
		const at = (ask?.at ?? 0) + ASK_DEADLINE_MS
		if (due == null || at < due) due = at
	}
	return due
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
const lanli_clause = (f) => {
	const read = read_filter(f)
	if (read.type === "near")
		return { near: { ...read.value, threshold: 0 } }
	return { [read.type]: read.value.name, min: 0.01 }
}

/**
 * `POST /kurji/members`, through the island's one bucket (`lanli.js`):
 * kurji's read doors carry no per-IP governor of their own
 * (`docs/lanli_plan.md` §5.2), so the bucket is this side's own
 * politeness — the settling asks a typed question makes still must not
 * outrun a walk's `/kurji/about`.
 * While the bucket is closed this door refuses on the spot — the
 * ask never leaves the client — and a 429 the model doors still name
 * holds the next ask for the wait the server named.
 *
 * `ask_sets` takes the ask as its third argument (defaulting to this
 * door), so `node --test` can count asks without a wire —
 * `walk_places`'s `get_page` precedent.
 */
export const ask_members = paced(lanli, async (body) => {
	const { fetchJson } = await net()
	return fetchJson("/kurji/members", { quiet: true, body }).then((v) => v.json())
})

/**
 * Ask the librarian for the sets and fold the answer in: a new snap per
 * step — first with each key marked `null` (in flight, visible to any
 * concurrent `need_sets` through the cache), then with the landed
 * `Map<id, score>`s. A refusal leaves `{refused: <the box's sentence>}`
 * on the keys that were still in flight — a state of its own, never a
 * pretend wait — and rethrows.
 *
 * **The answer is about the corpus it was asked against**
 * (`same_corpus`, `docs/room.md` §2): while that corpus is still the live
 * one the answer lands on the live snapshot (never on the stale `asking`
 * object — a slower `hor` used to un-land a `horse` that had already
 * arrived); once a fresh facts or marks read has replaced the corpus the
 * answer is discarded and the live snapshot (or the caller's own, when
 * there is no cache) is handed back, so a caller that publishes what it
 * got can never rewind the room. A key that already has a landed answer
 * when this one lands is superseded — a set is a pure function of the
 * filter, so the newer answer is the same set, and this one changes
 * **Every ask is stamped** (`snap.asks`: key → `{at, tries}`): that is
 * what gives the wait a bound (`expire_asks`) and the one re-ask its
 * identity (`owed_sets`), and a caller that hands its own clock in
 * (`now`) keeps the whole rule testable without a timer. An ask that
 * already has a landed answer when this one lands is superseded — a set is
 * a pure function of the filter, so the newer answer is the same set, and
 * this one changes nothing, not even the snap's identity. A late answer
 * that crosses its own deadline still lands: the box did answer.
 */
export async function ask_sets(snap, filters, ask = ask_members, now = Date.now()) {
	// Only what the wire can actually ask: an unreadable clause already
	// settled the question and has no clause to send (`views.js`'s
	// `read_filter`). Filtering first keeps each answer's index aligned with
	// the filter it belongs to.
	const want = (Array.isArray(filters) ? filters : []).filter((f) => !read_filter(f).unreadable)
	if (!want.length) return snap
	const keys = want.map((f) => filter_key(f))
	// The marks go on the snapshot the caller holds — and on the module
	// cache's own object while it is still the same corpus, so a concurrent
	// `need_sets` sees the asks already out. A cache that has moved to
	// another corpus is never reseated with this one.
	const cache = cached()
	const home = cache && same_corpus(cache, snap) ? cache : snap
	const marked = new Map(home.sets)
	// What this ask costs: one more try on each key, stamped when it leaves.
	// `home` is where a concurrent `need_sets` reads, so it is where the
	// stamps must be, the marks beside them.
	const asks = new Map(home.asks ?? [])
	for (const key of keys)
		asks.set(key, { at: now, tries: (asks.get(key)?.tries ?? 0) + 1 })
	for (const key of keys) marked.set(key, null)
	const asking = { ...home, sets: marked, asks }
	if (!cache || same_corpus(cache, home)) prime(asking)
	try {
		const answer = await ask({ filters: want.map(lanli_clause) })
		const cur = cached()
		if (!cur || !same_corpus(cur, home)) return cur ?? snap
		const sets = new Map(cur.sets)
		let landed = false
		want.forEach((f, i) => {
			const key = keys[i]
			const held = sets.get(key)
			if (held instanceof Map) return
			const set = new Map()
			for (const [id, score] of answer?.sets?.[i] ?? []) set.set(id, score)
			sets.set(key, set)
			landed = true
		})
		return landed ? prime({ ...cur, sets }) : cur
	} catch (err) {
		const cur = cached()
		if (cur && same_corpus(cur, home)) {
			const sets = new Map(cur.sets)
			let refused = false
			// Only keys still in flight: a key another ask has since landed is
			// not this refusal's to un-land.
			for (const key of keys)
				if (sets.get(key) === null) {
					sets.set(key, {
						refused: refusal_line("The librarian couldn't answer", err),
					})
					refused = true
				}
			if (refused) prime({ ...cur, sets })
		}
		throw err
	}
}
