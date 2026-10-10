/**
 * The correlation bar — the scored half of the word strip
 * (`docs/room.md` §4), pure so `node --test` can hold it without a DOM.
 *
 * The ground it stands on: a landed `/kurji/members` set is already a
 * `Map<id, score>` (`snapshot.js`'s `ask_sets`), asked at the widest
 * floor so one ask serves every cut ("the engine floors locally, like
 * the server's `answered`" — `snapshot.js:22`, `engine.js`). So the
 * distribution is free: no ask, no round trip, nothing to invent. This
 * module is the whole of the axis — bucket the scores, apply the cut,
 * name the two families the scores mix.
 *
 * **The cut is inclusive at its own value** (`score >= cut`), exactly
 * `Detent::floor`'s `>=` and lanli's `near.cut()` (`near.rs:436`): a
 * record whose score is the cut is in, on both sides of the wire. And a
 * name-literal hit is kept at **any** cut, because the door keeps it
 * (`near.rs:652`'s `literal ||`) — the client can only recognise the
 * family it can see (`is_lifted`), and says so below.
 *
 * Three rules it keeps, all of them honesty rules:
 *
 * - **The buckets span 0 … 1, thirty-nine [i·0.025, (i+1)·0.025) and a
 *   last cell that has to hold 1.0** — a cosine of exactly 1 and a bucket
 *   boundary of exactly 0.025 each land in the cell above, so no hit is
 *   ever dropped by rounding.
 * - **A hit the door never answered is not a hit.** lanli returns a row
 *   only when it has a vector and a positive score (`near.rs:660`); a
 *   record with no vector or a zero cosine is absent, and the bar draws
 *   no dash for it — an absent row is not a zero.
 * - **The two families are told apart, not blended.** A name-literal
 *   hit is lifted to `LITERAL_FLOOR + (1−LITERAL_FLOOR)·cos`
 *   (`near.rs:652`, `LITERAL_FLOOR` 0.6, `lift` at `near.rs:516`) — a
 *   record whose name carries the word is that word whatever its
 *   cosine. The server does not flag it, so the client can only
 *   recognise it (score ≥ 0.6 **and** the word in the name,
 *   `is_lifted`) and says it is *probable*, not certain; the raw flag
 *   is the next wave's ask on the door.
 *
 * **The cut moves; the analysis does not.** A drag asks for a new bar
 * every frame (FEEL-3), and every one of those frames bucketed the same
 * hits and folded the same names again. `bar_of` now pays that part once
 * per `(scores, word, name-reader, field)` and the cut is the only thing a
 * frame re-reads — the count, the kept flags and the memo's own key.
 *
 * **The shape is the word's own; the field folds over it** (option (b),
 * 2026-09-23). The ask behind the scores is per filter and independent of
 * the rest of the question (`snapshot.js` asked the widest floor,
 * `lanli_clause`), so the distribution is the word's membership over the
 * *whole box* — never re-cut by a filter the person did not touch. The
 * rest of the question is already in hand: the sweep's own `ids`
 * (`engine.js`), passed as `field`, a `Set`. Every hit carries `in`, every
 * cell `inn`, and the bar `fielded`, `hits_in` and `kept_in` — what the
 * question leaves of the word. No field is an **invisible fold** (`in` is
 * true everywhere, `kept_in === kept`), and a field that excludes
 * everything leaves the shape standing and only dims it: the bar a person
 * is dragging must not change under the finger. The field joins both memo
 * keys by identity (`set_id`), so a drag frame re-reads no bucket and no
 * name for it.
 *
 * **Ticks stop at scale on purpose.** A bucket of two hits is two
 * facts; a bucket of forty is a shape, and forty dashes at six pixels
 * apart is a smear that reads as density while pretending to be
 * individual hits. Past `TICK_MAX` a cell is its colour alone.
 *
 * **The row's own line is a rule too** (`line_of`, 2026-09-23). Two
 * numbers of the same shape can count two different populations — `9 of
 * 11` (the bar: not kept yet) beside `6 of 12` (words: the word's own
 * members of the box) read as the same kind of number (FEEL-7) — so each
 * mode's count carries the word that says what it counts, and the wait
 * while the box answers is *said* (`… asking`, FEEL-4) rather than a bare
 * `…`. The component renders what this returns; nothing in it may change
 * the row's height.
 */
import { count_word } from "./views.js"

/** The bucket width: 0.025 — forty cells over the cosine axis 0 … 1.
 * The bar is a full rail row now, so the finer the bucket the more of the
 * distribution it can show; `TICK_MAX` still caps the hits a cell draws as
 * individual ticks. */
export const BUCKET = 0.025

/** How many cells one whole bar holds — `round(1 / BUCKET)`, pinned so
 * the last cell can hold a score of exactly 1. */
export const CELLS = 40

/** A bucket at or under this many hits draws them as individual ticks;
 * past it the bucket is density alone (`docs/room.md` §4). */
export const TICK_MAX = 8

/** `near.rs`'s `LITERAL_FLOOR`: what a name-literal hit is worth before
 * closeness is added to it — the same number a likely label answers at
 * (`LABEL_FLOOR`, `slepau/lanli/src/judge.rs`). */
export const LIFT_FLOOR = 0.6

/**
 * Which cell a score lands in. Boundaries belong to the **upper** cell
 * (`0.05` is cell 1, not cell 0), which is what makes the cut inclusive
 * in one place: a cut at 0.05 keeps cell 1 whole and leaves cell 0 out.
 *
 * The division is done in millionths, rounded first: `0.95 / 0.05` is
 * `18.999999999999996` in binary floating point, so the naive floor
 * would file a score of exactly 0.95 — a real cosine, on a real
 * boundary — in cell 18 while the cut at 0.95 kept it. A millionth is
 * far below anything a cosine means, so rounding there changes no real
 * answer and makes every boundary land where the axis says it does.
 * The last cell swallows 1.0 (and anything above it) rather than index
 * out of the bar.
 */
const MICRO = 1e6
export const cell_of = (score, width = BUCKET) =>
	Math.min(
		CELLS - 1,
		Math.max(0, Math.floor(Math.round(Number(score) * MICRO) / Math.round(width * MICRO)))
	)

/**
 * The distribution of a scored set: `CELLS` cells, each with the hits
 * that landed in it, in the map's own order (lanli answers strongest
 * first, so a cell's hits read strongest first too).
 */
export function distribution(scores, width = BUCKET) {
	const cells = Array.from({ length: CELLS }, (_, i) => ({
		i,
		lo: i * width,
		hi: i === CELLS - 1 ? 1 : (i + 1) * width,
		hits: [],
	}))
	for (const [id, s] of scores ?? []) cells[cell_of(s, width)].hits.push({ id, score: s })
	return cells
}

/** What a cut includes, arithmetically: the ids at or above it,
 * inclusive — the one place the `>=` lives. The name-literal family is
 * the door's own exception to this (`near.rs:652` keeps it whatever the
 * cosine) and `bar_of` folds it back in. */
export const at_cut = (score, cut) => score >= cut

export function cut_of(scores, cut) {
	const ids = []
	for (const [id, s] of scores ?? []) if (at_cut(s, cut)) ids.push(id)
	return { kept: ids.length, ids }
}

/**
 * Whether a hit is a name-literal lift rather than a pure cosine
 * (`near.rs:652`): the score sits at or above `LITERAL_FLOOR` **and**
 * the word it was asked for is in the record's name. The name test is
 * the room's own fold — case-folded substring — so it can differ from
 * lanli's token-prefix match at the edges (`search.rs:44`), which is
 * the same deliberate widening the literal claim has always had
 * (`engine.js`'s `literal_set`, `docs/room.md` §2).
 *
 * A lift whose cosine is deeply negative can sit *below* 0.6
 * (`lift(0.6, cos)`, `near.rs:516`) and this test will call it a pure
 * cosine — the honest answer for a rule the door does not yet tell us.
 */
export const is_lifted = (score, word, name) =>
	score >= LIFT_FLOOR && String(name ?? "").toLowerCase().includes(String(word ?? "").toLowerCase())

/**
 * The whole bar, one walk: the cells, the cut's own count, and which
 * hits get their own tick.
 *
 * `name_of(id)` answers the record's name — the word strip passes
 * `snap.facts.get(id)?.name`; a caller pricing a dimension whose scores
 * are not the near lift (a label's marks, a person's) passes nothing
 * and every hit is drawn as one kind.
 *
 * **Memoized by what it actually reads** (FEEL-3): the bucketing and the
 * per-hit name fold are per `(scores map, width, word, name_of)`, and the
 * cut — the one number a drag moves — only re-reads them. So a drag frame
 * is one pass over the hits with no string work and no set built, and a
 * cut that comes back to where it was answers from the memo. The scores
 * map's identity is the set's identity too: `snapshot.js` folds every
 * `/kurji/members` answer into a **new** `Map`, so a landed set can never
 * be served from the one it replaced. The returned bar is shared — read
 * it, never write it. The memo holds the last few cuts per map, which is
 * a drag's working set, not its history.
 */
const EMPTY_SCORES = new Map()
/** Per `Map<id, score>`: the cut-independent analysis (cells, the hits in
 * them, each hit's own `lifted`), keyed by width/word/name-reader. */
const ANALYSES = new WeakMap()
const ANALYSIS_MAX = 8
/** Per `Map<id, score>`: the last cuts' whole bars. */
const BARS = new WeakMap()
const BAR_MAX = 32
/** A stable id per `name_of` function — the reader is part of what the
 * analysis read (a snapshot's own names), so a new reader is a new key. */
const NAME_IDS = new WeakMap()
let name_seq = 0
const name_id = (fn) => {
	if (typeof fn !== "function") return 0
	let id = NAME_IDS.get(fn)
	if (!id) NAME_IDS.set(fn, (id = ++name_seq))
	return id
}
/** The same for the field set: it is part of what the analysis and the bar
 * read, so its identity is part of their keys — `rail.js` hands one Set per
 * sweep, so a drag's frames are one key and never a re-bucket. */
const SET_IDS = new WeakMap()
let set_seq = 0
const set_id = (set) => {
	if (!set) return 0
	let id = SET_IDS.get(set)
	if (!id) SET_IDS.set(set, (id = ++set_seq))
	return id
}
const analysis_of = (scores, width, word, name_of, field) => {
	let per = ANALYSES.get(scores)
	if (!per) ANALYSES.set(scores, (per = new Map()))
	const sig = `${width}\u0000${word}\u0000${name_id(name_of)}\u0000${set_id(field)}`
	const got = per.get(sig)
	if (got) return got
	const cells = distribution(scores, width)
	let hits_in = 0
	for (const cell of cells) {
		cell.inn = 0
		for (const h of cell.hits) {
			h.lifted = is_lifted(h.score, word, name_of ? name_of(h.id) : "")
			// The field's own fold: no field at all keeps every hit.
			h.in = field ? field.has(h.id) : true
			if (h.in) {
				hits_in++
				cell.inn++
			}
		}
	}
	const out = {
		cells,
		hits: [...scores].length,
		hits_in,
		max: cells.reduce((m, c) => Math.max(m, c.hits.length), 0),
	}
	per.set(sig, out)
	if (per.size > ANALYSIS_MAX) per.delete(per.keys().next().value)
	return out
}

export function bar_of(scores, { cut = 0, width = BUCKET, word = "", name_of, field } = {}) {
	const map = scores ?? EMPTY_SCORES
	let memo = BARS.get(map)
	if (!memo) BARS.set(map, (memo = new Map()))
	const sig = `${cut}\u0000${width}\u0000${word}\u0000${name_id(name_of)}\u0000${set_id(field)}`
	const hit = memo.get(sig)
	if (hit) {
		memo.delete(sig)
		memo.set(sig, hit)
		return hit
	}
	const analysis = analysis_of(map, width, word, name_of, field)
	const cells = []
	let kept_total = 0
	let kept_in = 0
	for (const c of analysis.cells) {
		const cell = { i: c.i, lo: c.lo, hi: c.hi, n: c.hits.length, inn: c.inn, kept: 0, ticks: null }
		if (cell.n && cell.n <= TICK_MAX) cell.ticks = []
		for (const h of c.hits) {
			// The arithmetic cut (`at_cut`, the `>=` in one place), then the
			// family the door keeps whatever the cosine.
			const kept = at_cut(h.score, cut) || h.lifted
			if (kept) {
				kept_total++
				cell.kept++
				if (h.in) kept_in++
			}
			if (cell.ticks)
				cell.ticks.push({ id: h.id, score: h.score, lifted: h.lifted, in: h.in, kept })
		}
		cells.push(cell)
	}
	const out = {
		cells,
		hits: analysis.hits,
		hits_in: analysis.hits_in,
		kept: kept_total,
		kept_in,
		fielded: !!field,
		max: analysis.max,
		cut,
	}
	memo.set(sig, out)
	if (memo.size > BAR_MAX) memo.delete(memo.keys().next().value)
	return out
}

/** What the row says while the box is still answering — the wait said in
 * words beside the `…` (`docs/room.md` §4, FEEL-4: a wait the screen never
 * names is a wait a person reads as broken). */
export const ASKING = "… asking"

/**
 * The row's one line, as a rule (`docs/room.md` §4): the idle hint when no
 * word is in hand, the wait in words while the box answers, and otherwise
 * the mode's own count *with what it counts* — `kept` for the bar (of the
 * word's landed near set), `in the words` for the librarian's own words
 * (of the box). The numbers stay numbers (`count_word`); the words are the
 * mode's, so the two readouts can never be mistaken for each other.
 *
 * And when the question holds anything besides the word, the bar's line
 * carries the fold's **second population**: `row.in_question` is how many
 * of the kept the rest of the question leaves, so the line reads
 * `9 of 11 kept, 7 in the question` — the word's own number, then what the
 * question does to it (`rail.js`'s `correlation_of`).
 *
 * `drag` is the cut to show while a finger is on the axis (a cut with no
 * readout is a guess about which way is tighter) — `null` at rest.
 */
export const line_of = (
	row,
	{ idle = "", drag = null, count = count_word } = {},
) => {
	if (!row) return idle
	// A settling row is a wait, or — when the sweep carries the box's own
	// sentence — the refusal itself: a failure must not read as "… asking".
	if (row.settling) return row.why || ASKING
	const bar = row.bar ?? { kept: 0, hits: 0 }
	const bar_line = `${count(bar.kept)} of ${count(bar.hits)} kept`
	// what the rest of the question leaves of the kept — a second
	// population, said beside the word's own (never instead of it)
	const rest = row.in_question == null ? "" : `, ${count(row.in_question)} in the question`
	if (row.mode === "bar")
		return drag == null ? `${bar_line}${rest}` : `${drag.toFixed(2)} · ${bar_line}${rest}`
	if (row.line?.n == null || row.line?.of == null) return ASKING
	return `${count(row.line.n)} of ${count(row.line.of)} in the words`
}
