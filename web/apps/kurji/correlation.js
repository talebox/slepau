/**
 * The correlation bar — the scored half of the word strip
 * (`docs/room.md` §4), pure so `node --test` can hold it without a DOM.
 *
 * The ground it stands on: a landed `/lanli/members` set is already a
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
 * - **The buckets span 0 … 1, nineteen [i·0.05, (i+1)·0.05) and a last
 *   cell that has to hold 1.0** — a cosine of exactly 1 and a bucket
 *   boundary of exactly 0.05 each land in the cell above, so no hit is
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

/** The bucket width the owner named: 0.05, tune later. Twenty cells
 * over the cosine axis 0 … 1. */
export const BUCKET = 0.05

/** How many cells one whole bar holds — `round(1 / BUCKET)`, pinned so
 * the last cell can hold a score of exactly 1. */
export const CELLS = 20

/** A bucket at or under this many hits draws them as individual ticks;
 * past it the bucket is density alone (`docs/room.md` §4). */
export const TICK_MAX = 8

/** `near.rs`'s `LITERAL_FLOOR`: what a name-literal hit is worth before
 * closeness is added to it — the same number a likely label answers at
 * (`tier2::LABEL_FLOOR`). */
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
export function cut_of(scores, cut) {
	const ids = []
	for (const [id, s] of scores ?? []) if (s >= cut) ids.push(id)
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
 */
export function bar_of(scores, { cut = 0, width = BUCKET, word = "", name_of } = {}) {
	const cells = distribution(scores, width)
	// The arithmetic cut first (`cut_of`, the `>=` in one place), then the
	// family the door keeps whatever the cosine: a detected name-literal
	// is a member at any cut, exactly as lanli answers it.
	const at_cut = new Set(cut_of(scores, cut).ids)
	let hits = 0
	let kept = 0
	let max = 0
	for (const cell of cells) {
		cell.n = cell.hits.length
		hits += cell.n
		if (cell.n > max) max = cell.n
		cell.kept = 0
		for (const h of cell.hits) {
			h.lifted = is_lifted(h.score, word, name_of ? name_of(h.id) : "")
			h.kept = at_cut.has(h.id) || h.lifted
			if (h.kept) {
				kept++
				cell.kept++
			}
		}
		// The per-hit ticks, or none — the rule lives here, not in the
		// component, so `node --test` can hold it.
		if (cell.n === 0 || cell.n > TICK_MAX) cell.ticks = null
		else cell.ticks = cell.hits
		delete cell.hits
	}
	return { cells, hits, kept, max, cut }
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
 * `drag` is the cut to show while a finger is on the axis (a cut with no
 * readout is a guess about which way is tighter) — `null` at rest.
 */
export const line_of = (
	row,
	{ idle = "", drag = null, count = count_word } = {},
) => {
	if (!row) return idle
	if (row.settling) return ASKING
	const bar = row.bar ?? { kept: 0, hits: 0 }
	const bar_line = `${count(bar.kept)} of ${count(bar.hits)} kept`
	if (row.mode === "bar") return drag == null ? bar_line : `${drag.toFixed(2)} · ${bar_line}`
	if (row.line?.n == null || row.line?.of == null) return ASKING
	return `${count(row.line.n)} of ${count(row.line.of)} in the words`
}
