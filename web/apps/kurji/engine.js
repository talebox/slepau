/**
 * The engine — the room's one synchronous sweep (`docs/room.md` §3): a
 * question answered locally, from the snapshot the box shipped
 * (`snapshot.js`), so every tap, hover and keystroke lands in the same
 * frame. The server stays what it is — persistence, and the two things a
 * snapshot can't hold (semantic text, `near`).
 *
 * **The parity contract.** The local answer and `views/{id}/paged` must
 * agree, so this mirrors the server line for line — and the whole of it is
 * pinned by one corpus both languages answer to,
 * `config/view_membership_vectors.json` (`parity.test.js` here and
 * `slepau/kurji/src/db/parity.rs` on the server's side):
 *
 * - grammar (`kurji/db/views.rs` `resolve_membership`, ~2368): `all_of`
 *   AND · `any_of` OR, vacuously true when empty · `none_of` NOT-any ·
 *   `folders` union **on top**. A membership with nothing at all is
 *   everything owned; folders-only is just the folders. `folders_out`
 *   subtracts last (the subtractive twin, `docs/room.md` §5 — coded to
 *   contract, the server half lands in the same wave).
 * - the fence (`views.rs`'s `views_fence`/`fence_plan`): a view holds
 *   exactly what its question answers, minus `fence.out` — the exclusion
 *   is the sweep's third argument (`Room.svelte`), subtracted in the
 *   same pass, so the local answer is the server's held set. `fence.in`
 *   is no exemption from a filter: a drop-in is a told that makes the
 *   question true, and the local sweep reads it through the marks
 *   (`snapshot.js`'s `refresh_marks`), never by unioning an id on.
 * - floors (`Detent::floor`, ~687; `answered`, ~1105): certain 0.80 ·
 *   likely 0.60 · maybe 0.01, inclusive `>=`; `min` absent = likely.
 *   `near` carries no detent and never did — a cosine is a distance
 *   (`docs/kurji.md`, item 10's second lesson) — so its floor is
 *   `near_cut`: the number the person dragged onto the bar, or the seed
 *   kind's own 0.10/0.55 (`near.rs:436`), inclusive `>=`. Applied
 *   locally, because the ask goes out at the widest cut.
 * - local filters (`matches_local`, ~403): kind by facet; date_range
 *   with `within` winning over from/to, inclusive bounds, the filter's
 *   own clock, an absent date in no range ever; arrival/batch off the
 *   arrival stamp; machine off the tree; `counted` is
 *   `DB::on_the_counter` — arrival drop OR the counted flag.
 * - counts (`view_counts`, ~3151): a candidate is priced against the
 *   membership with every filter of its own dimension removed, AND
 *   itself; `add` is what it would let in that isn't already a member.
 * - histogram (`Histogram::of`, ~1984): `idx = (ts−from)·n/(to−from+1)`,
 *   axis from the all-but-date scope's own min/max — a drag on the date
 *   can't move its own axis, because the scope leaves the date out.
 * - newest (`MediaVec::sort`, view.rs ~250): stable by `created`
 *   descending over id-ascending input — ties keep id order.
 * - closest: lanli's rank — the MEAN of per-clause bests at the widest
 *   floor 0.01, a record no clause claims simply unranked
 *   (`lanli/resolve.rs` `rank_scores` ~130, `closest` ~258) — applied as
 *   a stable re-sort of the newest order by `trunc(score·1e6)`, unranked
 *   sorting as 0 (`rank_by_closest`, views.rs ~1478). Clauses are every
 *   non-local filter of the question, all three groups, exactly as
 *   `meaning_of` (~1052) gathers them.
 *
 * What the snapshot can't answer is **settling, never guessed**
 * (`docs/room.md` §2): a chosen text/near before its `/lanli/members`
 * set lands, machine/mtime/folders before `facts/places`, a marks-judged
 * clause before the librarian's own read, and any clause nobody here can
 * read at all. A settling dimension **excludes nothing and says so** —
 * the engine's shape of the server's `complete: false`, never a silent
 * subset — and `why` carries the box's own sentence where the reason is
 * not a wait (`sources` carries each read's state). The one exception
 * is the live tail: §3 ratifies that it *gates the grid* on the literal
 * claim the moment it's typed, and the box's set widens it when it
 * lands. And one deliberate widening rides on top of parity: **literal
 * beats near** — a text filter scores 1.0 on a case-folded substring of
 * the name or the record's own mark-words (§2's rule; lanli's `Text` is
 * meaning-only and never sees names).
 *
 * **A clause this build can't read settles the whole question**
 * (`docs/room.md` §3): the server refuses a view carrying one
 * (`Filter::unreadable` → `count: null`), so the room may not judge a
 * member false — not in `all_of`, and least of all in `none_of`, where
 * "false" used to mean the whole library. `views.js`'s `read_filter`
 * decides; this file never decodes a payload by hand.
 *
 * `question.now` (seconds) pins the clock a rolling window rolls
 * against — read once per sweep, like the server's `Local.now`; absent
 * means the wall clock. It is part of the question's identity only when
 * some chosen filter rolls a window (`question_key`): `taken`, `created`
 * and `mtime` are stored stamps, so a question that names no `within`
 * answers the same thing in every second.
 */
import {
	ARRIVALS,
	KIND_FACETS,
	SHELF_FACETS,
	dimension_of,
	filter_key,
	filter_name,
	filter_sig,
	is_scored_type,
	is_word_filter,
	make_filter,
	near_cut,
	normalize_membership,
	read_filter,
	word_of,
} from "./views.js"
import { facts_state, marks_state, places_state, set_answer, set_refusal, source_refusal } from "./snapshot.js"

/** The three floors, pinned to `Detent::floor` and nowhere else. */
const FLOORS = { certain: 0.8, likely: 0.6, maybe: 0.01 }
const WINDOW_SECS = {
	"7d": 7 * 86400,
	"30d": 30 * 86400,
	"90d": 90 * 86400,
	"365d": 365 * 86400,
}
const DIM_DATE = "date_range"
/** The rail's strips, always all present — an empty strip is a shape,
 * not a hole (`docs/room.md` §4, stillness). */
const STRIP_DIMS = ["kind", "arrival", "counted", "shelf", "label", "person", "event", "machine"]
const N_BUCKETS = 48
const EMPTY_PATHS = []

/** The live tail's detent-row key — stable across keystroke case. */
export const q_key = (q) => `q:${String(q ?? "").trim().toLowerCase()}`

const fold = (s) => String(s ?? "").toLowerCase()
const on_counter = (rec) => rec?.arrival?.how === "drop" || !!rec?.counted

// ── the question's own identity — the memo's key ────────────────────────
//
// `sweep` is a pure function of (snap, question), and a keystroke or a cut
// drag makes a *new* question for the same snap: every frame re-derived the
// whole room (`docs/ui/plan.md` §Owed, FEEL-3). So the sweep is memoized per
// snap, and the key is the question's own parts — nothing more, nothing
// less than what the sweep below reads (`docs/room.md` §3).
//
// - the membership's three groups and its two folder lists. A filter is
//   read by its type, its word, its detent and its own payload (a near
//   seed's threshold, a date window's clock/from/to/within), so the
//   signature carries all of them; the groups' and folders' *order* is not
//   read by any judgement (AND/OR/NOT over a set, `under_any` over a list),
//   so it is sorted out of the key — a chip swapped in place still hits.
// - the typed tail, case-folded the way the engine folds it before it
//   matches. Two tails that differ only in case are one answer.
// - the clock and the order (`newest` vs `closest`).
// - the pinned `now` **only when the question rolls a window**: a
//   `date_range` carrying `within` is the one reading in the sweep that
//   depends on the wall clock (`sweep_cold`'s `now - WINDOW_SECS[within]`).
//   The record clocks — `taken`, `created` — are stored stamps and `mtime`
//   is the tree's own; none of them rolls, so a question that names none of
//   them is the same question in the next second, and its settled answer
//   must not turn over with the clock.
// - the view's own exclusion (`fence.out`, handed in by `Room.svelte` and
//   `Views.svelte`), sorted: the sweep reads it as a set, and a record
//   the view keeps out is not a member, so the answer moves with it. A
//   reordered fence is not a new question.
//
// It deliberately does **not** carry `layout` or `group`: `sweep` never
// reads either. They are the field's and the rail's, and a key that grew to
// name them would miss for a change that cannot move an answer.

/** One filter's identity in the *question's* own key (`filter_sig`,
 * `views.js`'s canonical read — the detent and the cut included), and the
 * folder lists as trimmed word sets. The signature carries every field the
 * sweep reads, so a changed tail, cut, clock or word is always a new
 * question; nothing more (`docs/room.md` §3). */
const group_sig = (list) => list.map(filter_sig).sort().join("\n")
const folder_sig = (list) => list.slice().sort().join("\n")
/** The view's subtraction as one key part: ids as a set, in a stable
 * order — `fence.out` is a set of ids, not a list. */
const exclude_sig = (ids) => [...new Set(ids.map(String))].sort().join("\n")

/** Whether one group holds a filter that reads the wall clock. Exactly one
 * kind does: a `date_range` with a rolling `within` bound, whose edge is
 * `now - WINDOW_SECS[within]` (`sweep_cold`). A clause nobody here can
 * read settles whatever it says, so it reads no clock; `mtime` reads the
 * tree's stamp, not the wall's. */
const rolls = (list) =>
	list.some((f) => {
		const read = read_filter(f)
		return !read.unreadable && read.type === "date_range" && read.value?.within != null
	})
/** Whether a question reads `now` at all — the one condition under which
 * the wall clock is part of its identity. */
const reads_now = (m) => rolls(m.all_of) || rolls(m.any_of) || rolls(m.none_of)

/**
 * The canonical key behind the sweep's memo — one string, one answer
 * (`docs/room.md` §3). Exported so `rail.js`'s strips can memoize on the
 * same rule instead of inventing a second one.
 *
 * `now` is a part of the key **only when the question rolls a window**
 * (`reads_now`): every other reading is a stored stamp, so pinning the
 * wall clock into every question would give the memo an eight-question
 * working set that turns over every second — a settled question re-walked
 * for no new answer (`docs/room.md` §3). The pinned `now`, or the wall
 * clock's own second when the question names none, is what an unpinned
 * sweep would read; both are the same *question* here.
 */
export const question_key = (question) => {
	const m = normalize_membership(question?.membership)
	const parts = [
		group_sig(m.all_of),
		group_sig(m.any_of),
		group_sig(m.none_of),
		folder_sig(m.folders),
		folder_sig(m.folders_out),
		// A folder list the box refused reads as no paths here, so its own
		// refusal is what tells it apart from an empty list.
		String(m.folders_unreadable ?? ""),
		String(m.folders_out_unreadable ?? ""),
		exclude_sig(Array.isArray(question?.exclude) ? question.exclude : []),
		fold(String(question?.q ?? "").trim()),
		String(question?.clock ?? "taken"),
		String(question?.order ?? "newest"),
	]
	if (reads_now(m)) parts.push(String(question?.now ?? Math.floor(Date.now() / 1000)))
	return parts.join("\u0001")
}

/** How many questions one snap remembers. A drag makes one question per
 * frame, so this is a working set, not a history: the last few gestures
 * (the tail being typed, the cut under the finger, the question a fence
 * edit came back to) are the ones worth keeping. */
const SWEEP_MEMO_MAX = 8
const SWEEPS = new WeakMap()

/** One clock's reading, in seconds, or `null` for the honest "I don't
 * know when this is from" (`Clock::of`, views.rs ~631). `mtime` is the
 * tree's word and reads nothing until the whole walk has landed (a
 * partial walk is not a partial clock — `docs/room.md` §2). */
const clock_ts = (snap, rec, clock) => {
	if (clock === "created") return rec?.created ?? null
	if (clock === "mtime")
		return places_state(snap) === "landed" ? (snap.places.get(rec?.id)?.mtime ?? null) : null
	const t = rec?.taken
	return t != null && t.ts >= 0 ? t.ts : null
}

/** A `/lanli/members` answer read either way: a `Map<id, score>` (what
 * `snapshot.js` folds) answers its score, a plain `Set<id>` answers 1 —
 * and an in-flight `null` or a refused `{refused}` answers nothing. */
const set_score = (set, id) =>
	typeof set.get === "function" ? set.get(id) : set.has(id) ? 1 : undefined
const set_of = (snap, key) => set_answer(snap, key)

// Literal claims, computed once per (snap, word): substring over the
// name and the record's own mark-words. Keyed by the snap's identity —
// `snapshot.js` never mutates one in place, so the cache can't go stale.
const LITERALS = new WeakMap()
const literal_set = (snap, name) => {
	const q = fold(name).trim()
	let per = LITERALS.get(snap)
	if (!per) LITERALS.set(snap, (per = new Map()))
	let got = per.get(q)
	if (got) return got
	got = new Set()
	if (q) {
		for (const [id, rec] of snap.facts) if (fold(rec?.name).includes(q)) got.add(id)
		for (const entry of (snap.marks ?? new Map()).values())
			if (fold(entry?.word).includes(q))
				for (const id of entry.marks.keys()) if (snap.facts.has(id)) got.add(id)
	}
	per.set(q, got)
	return got
}

const machine_of = (path) => {
	if (typeof path !== "string" || !path.startsWith("hosts/")) return undefined
	const rest = path.slice(6)
	const cut = rest.indexOf("/")
	return (cut === -1 ? rest : rest.slice(0, cut)) || undefined
}
const MACHINES = new WeakMap()
const machines_in = (snap) => {
	if (places_state(snap) !== "landed") return []
	let got = MACHINES.get(snap)
	if (!got) {
		const seen = new Set()
		for (const p of snap.places.values())
			for (const path of Array.isArray(p?.paths) ? p.paths : []) {
				const m = machine_of(path)
				if (m) seen.add(m)
			}
		got = [...seen].sort()
		MACHINES.set(snap, got)
	}
	return got
}

/** One record's tree paths, always a list — a row whose `paths` isn't one
 * was never named anywhere (`docs/room.md` §3's guards). */
const paths_of = (places, id) => {
	const paths = places?.get?.(id)?.paths
	return Array.isArray(paths) ? paths : EMPTY_PATHS
}
const under_any = (paths, dirs) =>
	paths.some((p) => dirs.some((d) => p === d || p.startsWith(d + "/")))

/**
 * The best score of one record for one scored filter — what the word
 * lens and the certainty ring read. `undefined` is "no claim", never 0:
 * marks for label/person/event/shelf; a text filter answers the literal
 * claim first (1.0) and the `/members` set after it lands; `near` only
 * ever the set, cut at the filter's own cosine (`near_cut` — the
 * threshold the person dragged, or the seed kind's own) with the
 * name-literal family kept whatever the cut, exactly as the door keeps
 * it (`near.rs:652`).
 */
export function conf_of(snap, id, filter) {
	const type = filter?.type
	if (type === "near") {
		const set = set_of(snap, filter_key(filter))
		if (!set) return undefined
		const s = set_score(set, id)
		if (s == null) return undefined
		const word = word_of(filter)
		if (s >= near_cut(filter) || (word && literal_set(snap, word).has(id))) return s
		return undefined
	}
	if (type === "text") {
		if (literal_set(snap, filter_name(filter)).has(id)) return 1
		const set = set_of(snap, filter_key(filter))
		return set ? set_score(set, id) : undefined
	}
	if (is_scored_type(type))
		return snap.marks?.get(`${type}:${filter_name(filter)}`)?.marks.get(id)?.s
	return undefined
}

/**
 * The rail's offer, read straight off the snapshot: the corpus's own
 * words as `GET /lanli/vocabulary`-shaped rows (`{filter, count}`,
 * biggest first — `rail.js`'s `vocabulary_of` sorts the same way), the
 * machines the tree names (empty until `facts/places` lands — the strip
 * keeps its slots blank rather than vanishing), and the people, in one
 * stable alphabetical order so the hue table doesn't reshuffle under a
 * re-sweep.
 *
 * Memoized per snap like the sweep: the snapshot never mutates in place
 * (`snapshot.js`'s own contract), so one snap has one offer. The caller
 * must treat what it hands back as read-only — the memo shares it.
 */
const OFFERS = new WeakMap()
export function offer(snap) {
	if (!snap || typeof snap !== "object") return offer_cold(snap)
	const got = OFFERS.get(snap)
	if (got) return got
	const out = offer_cold(snap)
	OFFERS.set(snap, out)
	return out
}

/** `offer`'s own body — pure, so a memo hit and a cold read are the same
 * rows and a test can hold them against each other. */
export function offer_cold(snap) {
	const vocabulary = []
	const people = []
	for (const e of (snap?.marks ?? new Map()).values()) {
		if (e.kind === "label" || e.kind === "person" || e.kind === "event")
			vocabulary.push({ filter: make_filter(e.kind, e.word), count: e.marks.size })
		if (e.kind === "person") people.push(e.word)
	}
	vocabulary.sort(
		(a, b) => b.count - a.count || String(a.filter.value).localeCompare(String(b.filter.value)),
	)
	people.sort((a, b) => a.localeCompare(b))
	return { vocabulary, machines: machines_in(snap), people }
}

/**
 * One pass over everything owned. `question = {membership, q, clock,
 * order, layout}`, plus the view's own `exclude` (`fence.out`, the ids
 * the view keeps out) — `q` is the live tail, a text filter the moment
 * it's typed: it gates the grid literal-first, carries its own detent row
 * under `q_key(q)`, prices every strip, and joins the rank; Enter
 * (component-side) only buys it a durable pill.
 *
 * `exclude` is the view's own subtraction (`fence.out`, the record the
 * local answer must carry): the view holds exactly what its question
 * answers, minus that set, so the exclusion is folded into the sweep
 * itself — one pass over the held set, `total`/`spread`/`strength`/`ids`
 * alike. `fence.in` is not an exemption and adds nothing here: a
 * dropped-in record is held because the question's own evidence (a told,
 * fresh `snap.marks`) makes it true.
 *
 * **Memoized per snap, keyed by the question's own parts**
 * (`question_key`, the exclusion included): the parity contract is
 * untouched — a changed tail, a changed exclusion, a new snap page or a
 * different question all miss the memo and derive again — but a settled
 * question is derived once, and a gesture that comes back to one (a
 * re-render, a cut dragged back to where it was) reuses the answer
 * instead of re-walking the corpus (FEEL-3). The returned object is
 * shared: read it, never write it.
 */
export function sweep(snap, question, exclude) {
	// The key and the sweep must read the clock once, together: an unpinned
	// question is pinned to the wall clock's second here, and the memo's key
	// carries that same second.
	const base =
		question?.now == null ? { ...question, now: Math.floor(Date.now() / 1000) } : question
	const q = exclude == null ? base : { ...base, exclude }
	// A snapshot that isn't an object can't key a WeakMap; it still answers
	// an empty room rather than a crash (`docs/room.md` §3's guards).
	if (!snap || typeof snap !== "object") return sweep_cold(snap, q)
	const key = question_key(q)
	let memo = SWEEPS.get(snap)
	if (!memo) SWEEPS.set(snap, (memo = new Map()))
	const hit = memo.get(key)
	if (hit) {
		// A hit is a use: keep the working set in most-recent order.
		memo.delete(key)
		memo.set(key, hit)
		return hit
	}
	const out = sweep_cold(snap, q)
	memo.set(key, out)
	if (memo.size > SWEEP_MEMO_MAX) memo.delete(memo.keys().next().value)
	return out
}

/**
 * The sweep itself — pure, no memo, exported so a test can hold the memo's
 * answer against a cold one (`engine.test.js`: the same question, the same
 * snap, the same rows, whichever road it came down).
 */
export function sweep_cold(snap, question) {
	const facts = snap?.facts ?? new Map()
	const marks = snap?.marks ?? new Map()
	const places = snap?.places ?? null
	const membership = normalize_membership(question?.membership)
	const clock = question?.clock ?? "taken"
	const now = question?.now ?? Math.floor(Date.now() / 1000)
	// The view's own subtraction (`fence.out`, `sweep`'s third argument):
	// the answer is the held set — the question's membership minus these
	// ids — while the strips keep pricing the question itself, since no
	// tap can undo the fence.
	const exclude = new Set(Array.isArray(question?.exclude) ? question.exclude : [])
	// Which of the three reads the box owes us have landed **wholly** — a
	// partial walk or a refused door is not a smaller answer, it is no
	// answer (`docs/room.md` §2). A snap with no `sources` (a hand-built
	// one, a test's) reads as landed, which is what its own fields say.
	const facts_in = facts_state(snap)
	const places_in = places_state(snap)
	const marks_in = marks_state(snap)

	const settling = []
	/** A dimension nothing here can answer yet, and — when the box said
	 * why, or a clause is in a language this build doesn't speak — the
	 * sentence a screen owes the person instead of "still asking". */
	const why = {}
	const say = (dim, line = "") => {
		if (!settling.includes(dim)) settling.push(dim)
		if (line && !why[dim]) why[dim] = line
	}

	// The facts walk itself: a page short is a question answered over the
	// wrong corpus — every number in this sweep is a partial one.
	if (facts_in !== "landed") say("facts", source_refusal(snap, "facts"))

	// A folder list holding anything but a path is a question the box itself
	// refused to decode (`Membership`'s `Vec<String>`): the room settles and
	// says what the box said, never answers over the paths it *could* have
	// coerced (`docs/room.md` §3's guards).
	if (membership.folders_unreadable) say("folders", membership.folders_unreadable)
	if (membership.folders_out_unreadable) say("folders", membership.folders_out_unreadable)

	// ── compile: each filter judged once, read back per dimension ─────────
	// A settling condition is vacuous for its group's polarity — true
	// where it must hold, false where it must not — which is exactly
	// "excludes nothing" in all three groups. A clause nobody here can
	// read (`views.js`'s `read_filter`) settles the same way: the server
	// refuses the whole view rather than answer, and the room must show
	// the honest superset while it says the box's own sentence — never a
	// confident zero, and never `none_of` read as "everything".
	const cond_of = (f, live = false) => {
		const read = read_filter(f)
		const type = read.type
		const c = { f, dim: dimension_of(f), live, settling: false, match: () => false, score: null }
		if (read.unreadable) {
			c.settling = true
			say(c.dim, read.unreadable)
			return c
		}
		const v = read.value
		switch (type) {
			case "kind": {
				c.match = (r) => r.kind === v
				break
			}
			case "arrival": {
				c.match = (r) => r.arrival?.how === v
				break
			}
			case "batch": {
				// `Media::arrival.batch` verbatim, and an arrival always carries
				// a batch — empty when nobody sent one. The box's row omits the
				// empty one (`skip_serializing_if`), so the two spellings of
				// "no batch" must read alike or the empty clause means two
				// different things on the two sides.
				c.match = (r) => r.arrival != null && (r.arrival.batch ?? "") === v
				break
			}
			case "counted": {
				c.match = (r) => on_counter(r) === v
				break
			}
			case "date_range": {
				const fclock = v.clock
				if (fclock === "mtime" && places_in !== "landed") {
					c.settling = true
					say(DIM_DATE, source_refusal(snap, "places"))
					break
				}
				// `within` wins over from/to — same field, asked two ways,
				// and the rolling one is the one last chosen (`Window::bounds`).
				const from = v.within != null ? now - WINDOW_SECS[v.within] : v.from
				const to = v.within != null ? undefined : v.to
				c.match = (r) => {
					const ts = clock_ts(snap, r, fclock)
					return ts != null && (from == null || ts >= from) && (to == null || ts <= to)
				}
				break
			}
			case "machine": {
				if (places_in !== "landed") {
					c.settling = true
					say("machine", source_refusal(snap, "places"))
					break
				}
				const head = `hosts/${v}`
				const pre = head + "/"
				c.match = (r) => paths_of(places, r.id).some((p) => p === head || p.startsWith(pre))
				break
			}
			case "label":
			case "person":
			case "event":
			case "shelf": {
				const entry = marks.get(`${type}:${v.name}`)
				const flo = FLOORS[v.min]
				if (marks_in !== "landed") {
					c.settling = true
					say(type, source_refusal(snap, "marks"))
				}
				c.score = (r) => entry?.marks.get(r.id)?.s
				c.match = (r) => {
					const s = entry?.marks.get(r.id)?.s
					return s != null && s >= flo
				}
				break
			}
			case "text": {
				const lit = literal_set(snap, v.name)
				const key = filter_key(f)
				const set = set_of(snap, key)
				const refusal = set_refusal(snap, key)
				const flo = FLOORS[v.min]
				// A chosen pill excludes nothing while its set settles; the
				// live tail gates literal-first the moment it's typed and
				// widens when the set lands (`docs/room.md` §3's two bullets).
				// A set the box *refused* is not a wait: the sentence says so.
				if (!set && !live) {
					c.settling = true
					say("text", refusal)
				}
				c.score = (r) => (lit.has(r.id) ? 1 : set ? set_score(set, r.id) : undefined)
				c.match = (r) => lit.has(r.id) || (set != null && (set_score(set, r.id) ?? 0) >= flo)
				break
			}
			case "near": {
				// The set is asked at the widest cut (`snapshot.js`'s
				// `lanli_clause` sends threshold 0), so the floor slides locally
				// with no new ask — `near_cut` is the number the person
				// dragged, or the seed kind's own 0.10/0.55.
				const key = filter_key(f)
				const set = set_of(snap, key)
				const refusal = set_refusal(snap, key)
				const cut = near_cut(f)
				const word = word_of(f)
				if (!set) {
					c.settling = true
					say("near", refusal)
				}
				c.score = (r) => (set ? set_score(set, r.id) : undefined)
				// A name-literal hit is a member whatever its cosine — the
				// door's own `literal ||` (`near.rs:652`), read through the
				// room's literal claim (name + the record's own mark-words,
				// §2's deliberate widening). A row the set does not hold is
				// absent, not zero: no vector, no answer.
				c.match = (r) => {
					if (set == null) return false
					const s = set_score(set, r.id)
					if (s == null) return false
					return s >= cut || (!!word && literal_set(snap, word).has(r.id))
				}
				break
			}
			// Every kind the wire carries has a row in `FILTER_KINDS`; this
			// is belt to `read_filter`'s braces.
			default: {
				c.settling = true
				say(c.dim, read.unreadable ?? undefined)
			}
		}
		return c
	}

	const tail = String(question?.q ?? "").trim()
	const tail_fold = tail.toLowerCase()
	const chosen = (g) => membership[g] ?? []
	let q_cond = null
	if (tail) {
		// A tail already crystallized into a pill isn't a second condition —
		// **on either side of the `words | bar` choice**, the rail's own rule:
		// a `near` pill still carries its word in the box, and folding the
		// tail beside it made the room `near ∧ literal` (the intersection of
		// two very different populations), a condition the rail showed
		// nowhere.
		const dup = ["all_of", "any_of", "none_of"].some((g) =>
			chosen(g).some((f) => is_word_filter(f) && fold(word_of(f)) === tail_fold),
		)
		if (!dup) q_cond = cond_of(make_filter("text", tail), true)
	}
	const alls = chosen("all_of").map((f) => cond_of(f))
	const anys = chosen("any_of").map((f) => cond_of(f))
	const nones = chosen("none_of").map((f) => cond_of(f))
	if (q_cond) alls.push(q_cond)

	const folders = membership.folders
	const folders_out = membership.folders_out
	if ((folders.length || folders_out.length) && places_in !== "landed")
		say("folders", source_refusal(snap, "places"))
	if (clock === "mtime" && places_in !== "landed") say(DIM_DATE, source_refusal(snap, "places"))

	// ── the strips' words, seeded so an empty row still has its slot ──────
	const strips = new Map()
	const seed = (dim, words) => {
		const m = new Map()
		for (const w of words) m.set(w, { count: 0, add: 0 })
		strips.set(dim, m)
	}
	seed("kind", KIND_FACETS)
	seed("arrival", ARRIVALS)
	// The counter chip's two faces, keyed by the wire's own bool.
	seed("counted", ["true", "false"])
	seed("shelf", SHELF_FACETS)
	seed("label", [])
	seed("person", [])
	seed("event", [])
	for (const e of marks.values()) {
		const m = strips.get(e.kind)
		if (m && !m.has(e.word)) m.set(e.word, { count: 0, add: 0 })
	}
	seed("machine", machines_in(snap))

	// ── detent rows: every chosen scored pill, plus the live tail ─────────
	const detents = new Map()
	const priced = []
	for (const c of [...alls, ...anys, ...nones]) {
		if (c.live || !c.score || !is_scored_type(c.f?.type)) continue
		const key = filter_key(c.f)
		if (detents.has(key)) continue
		detents.set(key, [0, 0, 0])
		priced.push({ key, dim: c.dim, score: c.score })
	}
	if (q_cond) {
		const key = q_key(tail)
		detents.set(key, [0, 0, 0])
		priced.push({ key, dim: "text", score: q_cond.score })
	}

	// ── the rank's clauses — `meaning_of`'s gather, deduped like it ───────
	const clauses = []
	const seen_cl = new Set()
	for (const c of [...alls, ...anys, ...nones]) {
		const t = c.f?.type
		if (!(t === "near" || is_scored_type(t))) continue
		// An unreadable clause has no score to rank by — it already settled
		// the question; a `score` that isn't a function would be a crash.
		if (typeof c.score !== "function") continue
		const k = c.live ? q_key(tail) : `${filter_key(c.f)}|${read_filter(c.f).value?.min ?? ""}`
		if (seen_cl.has(k)) continue
		seen_cl.add(k)
		clauses.push(c.score)
	}
	const rankable = clauses.length > 0

	// Which "everything but me" scopes this sweep actually reads.
	const scoped_dims = new Set([DIM_DATE])
	for (const [dim, m] of strips) if (m.size) scoped_dims.add(dim)
	for (const p of priced) scoped_dims.add(p.dim)
	const dims = [...scoped_dims]

	// ── one pass ──────────────────────────────────────────────────────────
	const hitsAll = new Array(alls.length)
	const hitsAny = new Array(anys.length)
	const hitsNone = new Array(nones.length)
	let in_f = false
	let in_out = false
	// The membership with one dimension lifted out — `skip: null` is the
	// membership itself. Mirrors `view_counts`'s `scoped` (~3151): when
	// nothing is left to say, blank means everything and folders-only
	// means the folders; folders union on top, `folders_out` off the end.
	const groups_ok = (skip) => {
		let n = 0
		let ok_all = true
		let n_any = 0
		let hit_any = false
		let hit_none = false
		for (let i = 0; i < alls.length; i++) {
			if (alls[i].dim === skip) continue
			n++
			if (!hitsAll[i]) ok_all = false
		}
		for (let i = 0; i < anys.length; i++) {
			if (anys[i].dim === skip) continue
			n_any++
			if (hitsAny[i]) hit_any = true
		}
		for (let i = 0; i < nones.length; i++) {
			if (nones[i].dim === skip) continue
			n++
			if (hitsNone[i]) hit_none = true
		}
		if (n + n_any === 0) return folders.length === 0 || in_f
		return (ok_all && (n_any === 0 || hit_any) && !hit_none) || in_f
	}
	const judge = (skip) => groups_ok(skip) && !in_out

	const matched = []
	const member_ids = new Set()
	const scoped_ids = { shelf: new Set(), label: new Set(), person: new Set(), event: new Set() }
	const strength = new Map()
	const stamps = []
	let hist_from = Infinity
	let hist_to = -Infinity
	const und = { taken: 0, created: 0, mtime: 0 }
	let loose = 0
	let sp_undated = 0
	let excluded_n = 0
	const place_set = new Set()
	const sc = {}

	for (const rec of facts.values()) {
		for (let i = 0; i < alls.length; i++) hitsAll[i] = alls[i].settling || alls[i].match(rec)
		for (let i = 0; i < anys.length; i++) hitsAny[i] = anys[i].settling || anys[i].match(rec)
		for (let i = 0; i < nones.length; i++)
			hitsNone[i] = nones[i].settling ? false : nones[i].match(rec)
		const paths = places_in === "landed" ? paths_of(places, rec.id) : null
		// Folders the tree hasn't shipped yet exclude nothing, and neither
		// does a list the box refused: unreadable inclusion includes,
		// unreadable subtraction subtracts nothing.
		in_f = membership.folders_unreadable
			? true
			: folders.length
				? paths
					? under_any(paths, folders)
					: true
				: false
		in_out = membership.folders_out_unreadable
			? false
			: folders_out.length
				? paths
					? under_any(paths, folders_out)
					: false
				: false
		const is_member = judge(null)
		// The view holds exactly what its question answers, minus
		// `fence.out`; `member_ids` stays the question's own set because
		// its only reader is the strips' `add` (what a tap would bring).
		const held = is_member && !exclude.has(rec.id)
		if (is_member && !held) excluded_n++
		for (const d of dims) sc[d] = judge(d)

		if (held) {
			matched.push(rec)
			member_ids.add(rec.id)
			if (rec.arrival?.how === "drop") loose++
			if (clock_ts(snap, rec, clock) == null) sp_undated++
			if (paths && paths.length) place_set.add(paths[0])
			if (rankable) {
				// The mean of per-clause bests at the widest floor; a clause
				// with no claim contributes nothing and still divides.
				let sum = 0
				let any = false
				for (const score of clauses) {
					const s = score(rec)
					if (s != null && s >= FLOORS.maybe) {
						sum += s
						any = true
					}
				}
				if (any) strength.set(rec.id, sum / clauses.length)
			}
		}

		if (sc.kind) {
			const row = strips.get("kind").get(rec.kind)
			if (row) {
				row.count++
				if (!is_member) row.add++
			}
		}
		if (sc.arrival && rec.arrival) {
			const row = strips.get("arrival").get(rec.arrival.how)
			if (row) {
				row.count++
				if (!is_member) row.add++
			}
		}
		if (sc.counted) {
			const row = strips.get("counted").get(on_counter(rec) ? "true" : "false")
			row.count++
			if (!is_member) row.add++
		}
		if (sc.machine && paths && paths.length) {
			const seen = new Set()
			for (const p of paths) {
				const m = machine_of(p)
				if (!m || seen.has(m)) continue
				seen.add(m)
				const row = strips.get("machine").get(m)
				if (row) {
					row.count++
					if (!is_member) row.add++
				}
			}
		}
		if (sc.shelf) scoped_ids.shelf.add(rec.id)
		if (sc.label) scoped_ids.label.add(rec.id)
		if (sc.person) scoped_ids.person.add(rec.id)
		if (sc.event) scoped_ids.event.add(rec.id)

		for (const p of priced) {
			if (!sc[p.dim]) continue
			const s = p.score(rec)
			if (s == null) continue
			const row = detents.get(p.key)
			if (s >= FLOORS.certain) row[0]++
			if (s >= FLOORS.likely) row[1]++
			if (s >= FLOORS.maybe) row[2]++
		}

		if (sc[DIM_DATE]) {
			const ts = clock_ts(snap, rec, clock)
			if (ts != null) {
				stamps.push(ts)
				if (ts < hist_from) hist_from = ts
				if (ts > hist_to) hist_to = ts
			}
			if (clock_ts(snap, rec, "taken") == null) und.taken++
			if (clock_ts(snap, rec, "created") == null) und.created++
			if (clock_ts(snap, rec, "mtime") == null) und.mtime++
		}
	}

	// The scored strips, inverted: one walk of the marks instead of one
	// vocabulary probe per record. A candidate word prices at the default
	// floor, exactly what the bare chip it mints would hold.
	for (const e of marks.values()) {
		const strip = strips.get(e.kind)
		const base = scoped_ids[e.kind]
		if (!strip || !base) continue
		const row = strip.get(e.word)
		if (!row) continue
		for (const [id, m] of e.marks) {
			if (m.s < FLOORS.likely || !base.has(id)) continue
			row.count++
			if (!member_ids.has(id)) row.add++
		}
	}

	// A tail Enter crystallized keeps answering under its own key, off
	// the pill's row — the row under the box must not blink out.
	if (tail && !q_cond) {
		const pill = [...chosen("all_of"), ...chosen("any_of"), ...chosen("none_of")].find(
			(f) => f?.type === "text" && fold(filter_name(f)) === tail_fold,
		)
		const row = pill && detents.get(filter_key(pill))
		if (row) detents.set(q_key(tail), row)
	}

	let hist = null
	if (stamps.length) {
		const buckets = new Array(N_BUCKETS).fill(0)
		const span = hist_to - hist_from + 1
		for (const ts of stamps)
			buckets[Math.min(N_BUCKETS - 1, Math.floor(((ts - hist_from) * N_BUCKETS) / span))]++
		hist = { clock, from: hist_from, to: hist_to, buckets }
	}

	// Newest, then — when asked and there is anything ranked — the stable
	// re-sort by strength. An empty rank moves no record (`ordered_page`).
	matched.sort(
		(a, b) => (b.created ?? 0) - (a.created ?? 0) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0),
	)
	if (question?.order === "closest" && rankable && strength.size) {
		const key = (id) => Math.trunc(Math.max(0, strength.get(id) ?? 0) * 1e6)
		matched.sort((a, b) => key(b.id) - key(a.id))
	}

	return {
		ids: matched.map((r) => r.id),
		total: matched.length,
		excluded: excluded_n,
		settling,
		// Why each settling dimension is settling — the box's own sentence
		// when it refused or a clause can't be read, absent while it is a
		// plain wait. What a screen says instead of "still asking the
		// librarian" (`docs/room.md` §6).
		why,
		// The three reads' own states, carried so a strip can say its
		// numbers are unknown without a second look at the snapshot (a
		// settled *question* can still have unknown strips — a local filter
		// on a box whose librarian never answered).
		sources: { facts: facts_in, places: places_in, marks: marks_in },
		strips,
		detents,
		hist,
		undated: { taken: und.taken, created: und.created, mtime: places_in === "landed" ? und.mtime : null },
		strength: rankable ? strength : null,
		spread: { places: places_in === "landed" ? place_set.size : null, loose, undated: sp_undated },
	}
}
