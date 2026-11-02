/**
 * The rail — the drawer's pure half, shaped off the engine's sweep
 * (`docs/room.md` §4). Pure, so `node --test` can hold it without a DOM
 * (`views.js`'s own precedent), and separate from the component because
 * the *feel* lives in these rules, not in the markup:
 *
 * - **Every chip is scoped to every other one, per dimension.** That's
 *   the sweep's job (`engine.js`); this module's job is to fold one
 *   sweep onto the strips the drawer renders — the counts door's
 *   `plan_rail`/`read_rail` retired with the round trip they existed
 *   to ration.
 * - **Pills never move.** A chosen chip that falls out of a strip's top-N
 *   is pinned back in; a chip worth nothing right now goes quiet and
 *   keeps its slot. Nothing may jump under a reaching finger.
 * - **A pill beside a chosen one shows what it would add, with a `+`.**
 *   Same-dimension chips are a choice, so tapping one widens — and the
 *   sweep's own `add` is the number that says by how much.
 * - **A word is its librarian's words, or the bar.** The Words strip's
 *   row is the two filters one word can be (`docs/room.md` §4): the
 *   librarian's own words (`text` — every token the box knows in words)
 *   or the correlation (`near` word seed) with the cut the person drags.
 *   `correlation_of` shapes it off the landed set — one ask's worth,
 *   never another ask — and in `words` mode the bar is greyed and inert
 *   (`Correlation.svelte`). The ask stays one: the bar's *shape* is the
 *   word's own membership over the whole box, and the rest of the
 *   question folds over it out of the question's **wordless** sweep
 *   (`field_of`/`wordless`) — out-of-field hits dimmed, the cut's own kept
 *   side tinted, and the line's second population (`kept_in`) saying what
 *   the question leaves.
 * - **Three detents, named by outcome** — for the *scored* strips (a
 *   label, a person, an event, the shelf). The sweep prices every chosen
 *   scored chip cumulatively at `certain`/`likely`/`maybe`; `detent_row`
 *   differences them into `+N`. The number behind them never reaches a
 *   screen.
 * - **Settling is `…`, never a guess.** A sweep that is settling at all —
 *   any dimension, or a read that failed — renders **every** strip's
 *   numbers as `…`, its own dimension's and every other's alike: a strip
 *   is scoped all-but-its-own-dimension, so a count read while a clause
 *   still settles is an upper bound, and a bound is not the answer. Every
 *   slot stays. Where the reason is not a wait the line says **the box's
 *   own sentence** (`sweep.why`, `settling_line`), and a read that failed
 *   (`sweep.sources`) silences the strips with the rest: a failure must
 *   never read as a wait, and never as a confident zero (`docs/room.md`
 *   §2/§6).
 *
 * Nothing here talks to the network, and nothing here owns state:
 * `strips_from` shapes one sweep, `chip_ids` and `resolve_rows` are the
 * joins the hover paints and the resolve readout are made of.
 */
import { q_key, question_key, sweep } from "./engine.js"
import { bar_of } from "./correlation.js"
import { month_year } from "./lens.js"
import { facts_state, marks_state, places_state } from "./snapshot.js"
import {
	CLOCKS,
	KIND_FACETS,
	NEAR_CUT,
	SHELF_FACETS,
	WINDOWS,
	chip_number,
	composition_word,
	count_word,
	date_filter_of,
	detent_row,
	dimension_of,
	filter_key,
	filter_label,
	filter_min,
	filter_name,
	filters_in,
	filters_of,
	find_filter,
	folder_list,
	group_list,
	inventory_line,
	is_blank_membership,
	is_scored_type,
	is_word_filter,
	kind_word,
	make_filter,
	near_cut,
	near_word,
	normalize_membership,
	toggle_filter,
	widens,
	word_of,
} from "./views.js"

/** How many chips each offered strip hands its row. Fixed, because the slot
 * is the thing that must not move — a strip that grew when a word was found
 * would shove every strip under it down the rail.
 *
 * **Every vocabulary row hands its box twice what the box shows**
 * (2026-09-23, FEEL-8). The box is a fixed height that scrolls inside
 * itself (`Rail.svelte`'s `.row.vocab` / `.row.people` / `.row.scroll`),
 * so the second boxful is *reachable* instead of gone: 6.4em shows three
 * rows of two (six chips, twelve held), 10.7em shows five (ten chips,
 * twenty held). A word a person expected is a scroll away, never absent.
 * `machine` stays six — it is one blank-slot row until the tree answers. */
export const SLOTS = { words: 12, people: 12, places: 20, machine: 6 }

/** How many slabs a folded strip's bar draws before the tail. */
export const SLABS = 8

/** The dimensions in a screen's own words, for the settling note. */
export const DIM_WORDS = {
	text: "words",
	near: "similar",
	machine: "machines",
	date_range: "touched",
	folders: "folders",
	facts: "the library",
	places: "places",
	marks: "the librarian",
}

/** The When strip's columns — the engine's own 48. */
export const BUCKETS = 48

// ── colour, the chip side (`docs/room.md` §4's table) ────────────────────
// The strips are a spectrum you navigate by colour; these are play's
// exact values (`play/Strips.svelte`, `play/corpus.js`), pinned here so
// the chips and the drawer agree forever. The *lens* side keeps its own
// tables in `lens.js` — the grid's ramp is one scale, the chips another.

/** The eight kinds' chip hues — and the glyph that rides each label. */
export const KIND_HUE = {
	image: 205,
	video: 282,
	audio: 152,
	document: 34,
	text: 58,
	archive: 18,
	code: 320,
	other: 220,
}
export const KIND_SAT = {
	image: 72,
	video: 62,
	audio: 58,
	document: 78,
	text: 52,
	archive: 48,
	code: 55,
	other: 8,
}
export const KIND_GLYPH = {
	image: "🖼️",
	video: "🎬",
	audio: "🎵",
	document: "📄",
	text: "📝",
	archive: "📦",
	code: "⌨️",
	other: "❔",
}

/** The shelf's traffic light: keep · tuck · system. */
export const SHELF_HUE = { keep: 150, tuck: 45, system: 0 }

/** A vocabulary chip's type, told at a glance: place-word, face, occasion. */
export const TYPE_HUE = { label: 265, person: 330, event: 190 }

/** The three floors, pinned to `Detent::floor` (`kurji/db/views.rs`) the
 * same way `engine.js` pins them — `likely` is the gate the index uses
 * when nobody tuned anything. */
const FLOORS = { certain: 0.8, likely: 0.6, maybe: 0.01 }

/** `DB::on_the_counter`'s local mirror — an arrival drop, or the flag. */
const on_counter = (rec) => rec?.arrival?.how === "drop" || !!rec?.counted

// ── the offer: the corpus's own words, ordered and pinned ────────────────

/** The snapshot's vocabulary rows (`engine.js`'s `offer`), split by type
 * and ordered by the whole-corpus count — **nothing live**, so a chosen
 * word keeps the slot it was tapped in and the strip holds still while a
 * finger is in it. Only typing reorders, and then you're looking. */
export const vocabulary_of = (rows = [], type) =>
	rows
		.filter((r) => r?.filter?.type === type && r.filter.value)
		.map((r) => ({ filter: r.filter, name: String(r.filter.value), corpus: r.count ?? 0 }))
		.sort((a, b) => b.corpus - a.corpus || a.name.localeCompare(b.name))

/**
 * One strip's slots. A chosen chip has to stay tappable — one that fell
 * out of the top-N and vanished would take its neighbours' positions
 * with it — so **only** a chosen chip that would otherwise be off the
 * strip is pinned back in, at the front. Everything already visible keeps
 * exactly the slot it was tapped in: reordering the whole strip on every
 * tap is the same bug wearing a different hat.
 */
export const pin = (rows, is_chosen, slots) => {
	const shown = rows.slice(0, slots)
	const missing = rows.slice(slots).filter((r) => is_chosen(r))
	if (!missing.length) return shown
	// Room is made out of the window's *unchosen* tail: a chip nobody
	// picked can leave, one that was picked never can. The strip's own
	// height is fixed either way, so a strip that has to hold more than
	// its slots scrolls inside itself rather than pushing anything down.
	let room = Math.max(0, slots - missing.length)
	const kept = shown.filter((r) => is_chosen(r) || room-- > 0)
	return [...missing, ...kept]
}

/** A typed word against the offer: substring, case-folded, because the
 * vocabulary is the box's own words and a person types a piece of one. */
export const matching = (rows, q) => {
	const needle = (q ?? "").trim().toLowerCase()
	if (!needle) return []
	return rows.filter((r) => r.name.toLowerCase().includes(needle))
}

// ── the joins the hovers are made of ─────────────────────────────────────

/**
 * The records one chip holds, read straight off the snapshot — what the
 * chip-hover paint lights (`docs/room.md` §4: the paint and the pill must
 * never disagree, and both now read the same snap). Marks for the scored
 * words, floored at the chip's own detent (`likely` untuned — exactly the
 * set the bare chip it mints would hold); the record's own facts for
 * kind, arrival and the counter. `null` is "no honest set here" — text
 * and `near` need the librarian's word-set, a machine needs the tree —
 * and the caller paints **nothing**, never an empty set that would read
 * as "none of these".
 */
export function chip_ids(snap, filter) {
	const type = filter?.type
	if (!snap || !type) return null
	const facts = snap.facts ?? new Map()
	if (is_scored_type(type) && type !== "text") {
		const entry = snap.marks?.get(`${type}:${filter_name(filter)}`)
		const floor = FLOORS[filter_min(filter) ?? "likely"]
		const ids = new Set()
		for (const [id, m] of entry?.marks ?? [])
			if (m.s >= floor && facts.has(id)) ids.add(id)
		return ids
	}
	if (type === "kind" || type === "arrival" || type === "counted") {
		const ids = new Set()
		if (type === "counted") {
			const v = !!filter.value
			for (const rec of facts.values()) if (on_counter(rec) === v) ids.add(rec.id)
		} else {
			const name = filter_name(filter)
			for (const rec of facts.values()) {
				if (type === "kind" ? rec.kind === name : rec.arrival?.how === name) ids.add(rec.id)
			}
		}
		return ids
	}
	return null
}

/**
 * The resolve readout's rows: which real folders a word resolved to,
 * biggest first — a pure join of the word's marks (at the likely floor,
 * the same set its chip holds) against the tree's paths. `null` when the
 * tree hasn't answered yet (`snap.places` still null), which the caller
 * says in one line rather than drawing an empty list that would read as
 * "nowhere".
 */
export function resolve_rows(snap, word) {
	// A partial walk is not a smaller tree: a row's folders are only
	// readable off a walk that landed, or the resolve readout would draw a
	// place count out of half the box (`docs/room.md` §2).
	if (places_state(snap) !== "landed") return null
	const entry = snap.marks?.get(`label:${word}`)
	const by_path = new Map()
	for (const [id, m] of entry?.marks ?? []) {
		if (m.s < FLOORS.likely) continue
		for (const path of snap.places.get(id)?.paths ?? [])
			by_path.set(path, (by_path.get(path) ?? 0) + 1)
	}
	return [...by_path]
		.map(([path, n]) => ({ path, n }))
		.sort((a, b) => b.n - a.n || (a.path < b.path ? -1 : a.path > b.path ? 1 : 0))
}

// ── the strips, shaped from one sweep ────────────────────────────────────

const WINDOW_WORD = Object.fromEntries(WINDOWS.map(([word, wire]) => [wire, word]))

/** A moment as the When legend says it: `Sep '26`. An open end is `…`.
 *  A range endpoint or a window edge is a **moment** — a position on the
 *  reader's own axis, not a day anybody wrote — so it reads on the reader's
 *  clock (`lens.js::month_year`); `zone` is the device's unless a test hands
 *  one in. */
export const month_word = (ts, zone) => (ts == null ? "…" : month_year(ts, zone))

/** The When strip's own legend: a rolling window, a dragged range, or
 * "any time" — each strip says its own sentence now. `zone` is the device's
 * unless a test hands one in, and it reads both ends of a range. */
export const when_line = (filter, zone) => {
	const v = filter?.value
	if (v?.within) return `last ${WINDOW_WORD[v.within] ?? v.within}`
	if (v?.from != null || v?.to != null) return `${month_word(v.from, zone)} – ${month_word(v.to, zone)}`
	return "any time"
}

/**
 * Everything the drawer renders, off one sweep — pure, so the whole
 * shape is testable without a DOM. `sw` may be `null` (the snapshot is
 * still loading): every strip still comes back with every slot, numbers
 * reading `…`, because an empty strip is a shape and not a hole.
 *
 * `sel` is the component's chip-to-select state, one key per dimension
 * (`sel.text`, `sel.person`, `sel.label`, `sel.shelf`): the tuning row
 * follows the chip the person picked and falls back to the last chosen
 * one — play `:820–834`, the regression this rebuild retires.
 *
 * `snap` is the snapshot itself, read for the two things a sweep cannot
 * carry: the landed `/kurji/members` sets (the Words strip's bar,
 * `correlation_of`) and the names the bar reads a lifted hit by. `null`
 * is "no snapshot yet" and draws the bar empty rather than guessing.
 *
 * Numbers speak `views.js`'s grammar exactly: a chosen chip shows its own
 * scoped count, an unchosen one whose tap would land in `any_of` shows
 * `+add` (`widens`/`chip_number` still say when), a word worth nothing
 * goes quiet in its slot, and **a settling sweep silences every one of
 * them** — a strip in another dimension included, because its scope holds
 * the settling clause and its count is then a bound (`strips_cold`).
 *
 * **Memoized on what it folds** (FEEL-3): the strips are a pure function
 * of the sweep, the offer, the question and the component's own `sel`, so
 * a re-render that changes none of them (a hover, a fence edit, the same
 * cut dragged back) answers from the memo instead of rebuilding eight
 * strips and a bar. The sweep's own identity moves with the question (the
 * engine memoizes one sweep per question), so a changed tail can never be
 * served an old strip: the key carries the question too, and the engine's
 * `question_key` is the one canonicalization.
 */
export function strips_from(sw, offer, question, sel = {}, snap = null) {
	const key = `${question_key(question)}\u0001${sel_sig(sel)}`
	const memo = memo3(STRIPS, sw ?? NO_SWEEP, offer ?? NO_OFFER, snap ?? NO_SNAP)
	const hit = memo.get(key)
	if (hit) {
		memo.delete(key)
		memo.set(key, hit)
		return hit
	}
	const out = strips_cold(sw, offer, question, sel, snap)
	memo.set(key, out)
	if (memo.size > STRIPS_MAX) memo.delete(memo.keys().next().value)
	return out
}

/** What `strips_from`'s memo holds: one working set per (sweep, offer,
 * snap) — the questions a gesture just asked. */
const STRIPS = new WeakMap()
const STRIPS_MAX = 6
const NO_SWEEP = {}
const NO_OFFER = {}
const NO_SNAP = {}
/** The selection's own identity: one key per dimension, any order. */
const sel_sig = (sel) =>
	Object.keys(sel ?? {})
		.filter((k) => sel[k] != null)
		.sort()
		.map((k) => `${k}=${sel[k]}`)
		.join("\u0001")
/** Three object levels and a string key — `WeakMap`s, so a released sweep,
 * offer or snapshot takes its entries with it. */
const memo3 = (root, a, b, c) => {
	let per_a = root.get(a)
	if (!per_a) root.set(a, (per_a = new WeakMap()))
	let per_b = per_a.get(b)
	if (!per_b) per_a.set(b, (per_b = new WeakMap()))
	let per_c = per_b.get(c)
	if (!per_c) per_b.set(c, (per_c = new Map()))
	return per_c
}

/** The names a bar reads its lifted hits by (`bar_of`'s `name_of`), one
 * stable reader per snapshot — the reader is part of the bar's memo key,
 * so a closure minted fresh each call would defeat the cache the drag
 * needs (`correlation.js`). The snapshot never mutates in place, so one
 * reader per snap reads one set of names. */
const NAME_READERS = new WeakMap()
const name_reader = (snap) => {
	if (!snap) return undefined
	let got = NAME_READERS.get(snap)
	if (!got) NAME_READERS.set(snap, (got = (id) => snap.facts?.get(id)?.name))
	return got
}
/** No landed set at all: one shared empty map, so the bar's caches are not
 * handed a new identity every render. */
const NO_SET = new Map()

/** The question's own field, as the ids it left — what the rest of the
 * question keeps, and the only thing the bar's fold reads (`correlation.js`
 * option (b)). One Set per sweep, and a sweep's identity is the question's
 * (the engine memoizes one sweep per question), so every frame of a drag
 * hands the bar's memos the *same* set and nothing re-buckets. `null` when
 * there is no sweep yet: no field is an invisible fold, never a guess. */
const FIELDS = new WeakMap()
const field_of = (sw) => {
	if (!sw?.ids) return null
	let got = FIELDS.get(sw)
	if (!got) FIELDS.set(sw, (got = new Set(sw.ids)))
	return got
}

/** The field the Words bar folds over: the question **without its words** —
 * every other dimension's own answer. It is swept here, not read off the
 * question's sweep, because the *word's own cut* is part of that question
 * (`engine.js`'s near membership floors at `near_cut`): folding it would
 * make the field move with the cut, so every hit would flicker in and out
 * as the finger passed it. Wordless, the sweep's key cannot move while a
 * cut is dragged — the engine's memo answers (a Map lookup), and the cut
 * changes no mark on the bar. `near_cut`'s own dimming is the tint's job
 * (`Correlation.svelte`), never the fold's. */
const WORDLESS = new WeakMap()
const wordless = (question) => {
	let got = WORDLESS.get(question)
	if (got) return got
	let m = question?.membership
	for (const { filter } of filters_of(question?.membership)) if (is_word_filter(filter)) m = toggle_filter(m, filter)
	WORDLESS.set(question, (got = { ...question, membership: m }))
	return got
}

/** The fold itself — pure, so a memo hit and a cold run are one answer. */
export function strips_cold(sw, offer, question, sel = {}, snap = null) {
	const { vocabulary = [], machines = [], people = [] } = offer ?? {}
	const membership = normalize_membership(question?.membership)
	const q = String(question?.q ?? "").trim()
	const clock = question?.clock ?? "taken"
	const asked = Array.isArray(sw?.settling)
	const settling = asked ? sw.settling : []
	// The marks' own state: a settled question can still have unknown
	// strips — a local filter on a box whose librarian never answered. The
	// four strips the marks feed read `…` rather than a confident zero, and
	// the Words row says the box's sentence when there is one. A sweep
	// that carries no `sources` (a hand-built one) reads as landed.
	const marks_in = sw ? (sw.sources?.marks ?? "landed") !== "landed" : false
	const why_of = (dim) => sw?.why?.[dim] ?? ""
	// **A settling sweep prints no derived number anywhere.** Every strip is
	// scoped all-but-its-own-dimension, so a number read while *any*
	// dimension still waits rides a clause that excludes nothing yet — the
	// count can only fall when the clause lands. That is an upper bound, and
	// an upper bound is not the answer, so every chip, every folded share
	// and every detent row reads `…` until the sweep has settled (each strip
	// keeps its slots and says its own reason). A failed or partial read is
	// a settling source too, which is why `marks_in` blanks with the rest
	// (`docs/room.md` §4/§6).
	const still = !asked || settling.length > 0 || marks_in

	const srow = (dim, word) => sw?.strips?.get(dim)?.get(word)
	// The bar's fold, over the question's other dimensions only (see
	// `wordless`) — cut-independent by construction, so dragging the cut
	// changes no mark on the bar.
	const field = snap && question ? field_of(sweep(snap, wordless(question))) : null
	const chosen_here = (f) => !!find_filter(membership, f)
	const chip = (filter, label, extra = {}) => {
		const dim = dimension_of(filter)
		const chosen = chosen_here(filter)
		// Every count here rides the sweep's own answer, so a settling sweep —
		// its own dimension's or any other's — blanks them all: the count
		// line says `… of …` and no chip beside it may print a number read
		// from a still-moving question (`docs/room.md` §6).
		const { n, plus } = still
			? { n: null, plus: false }
			: chip_number(srow(dim, filter_name(filter)) ?? { count: 0, add: 0 }, {
					chosen,
					widens: widens(membership, filter),
				})
		return {
			key: filter_key(filter),
			filter,
			label,
			chosen,
			n,
			plus,
			asked,
			settling: still,
			why: why_of(dim),
			...extra,
		}
	}
	// A When preset carries no number — play's had none, and the sweep
	// holds no date strip to price one from. `bare` skips the count slot.
	const preset = (filter, label) => ({
		key: filter_key(filter),
		filter,
		label,
		chosen: chosen_here(filter),
		n: null,
		plus: false,
		asked: false,
		settling: false,
		bare: true,
	})

	const row_of = (key, filter, word, live, dim) => ({
		key,
		filter,
		word,
		live,
		// The live tail gates literal-first the moment it's typed and is
		// never "settling" *by itself* — its numbers widen when the box's set
		// lands. But a number read while another dimension settles is an
		// upper bound like every other strip's, so a live row waits with the
		// sweep too; only its own ask is not a reason to blank it.
		// A detent row is a number like any other.
		settling: still,
		why: why_of(dim),
		detents: still ? detent_row() : detent_row(sw?.detents?.get(key) ?? [null, null, null]),
	})
	const tuning_of = (dim) => {
		const mine = filters_in(membership, dim).filter(({ filter }) =>
			is_scored_type(filter?.type),
		)
		if (!mine.length) return undefined
		const picked = mine.find(({ filter }) => filter_key(filter) === sel[dim])
		const filter = (picked ?? mine[mine.length - 1]).filter
		return row_of(filter_key(filter), filter, filter_name(filter), false, dim)
	}

	// The ask field's crystallized words, and the tail still being typed —
	// a condition the moment it exists, with its own row under the
	// engine's `q_key`. A word is either the librarian's own words (`text`)
	// or the bar (`near` word seed, `docs/room.md` §4); both are words, so
	// both are pills here. A tail that equals a pill is one condition, not
	// two (the engine already answers it under both keys).
	const terms = filters_of(membership)
		.map(({ filter }) => filter)
		.filter(is_word_filter)
		.map((filter) => ({
			key: filter_key(filter),
			filter,
			label: word_of(filter),
			live: false,
			mode: filter.type === "near" ? "bar" : "words",
		}))
	const fold_q = q.toLowerCase()
	const tail =
		q && !terms.some((t) => t.label.toLowerCase() === fold_q)
			? { key: q_key(q), filter: make_filter("text", q), label: q, live: true, mode: "words" }
			: null
	const tokens = tail ? [...terms, tail] : terms
	const sel_tok = tokens.find((t) => t.key === sel.text) ?? tokens[tokens.length - 1]

	/** The Words strip's one row (`docs/room.md` §4): the word's mode, the
	 * bar off the set already landed, and the line's two numbers. The bar
	 * never asks: `scores` is the landed `Map<id, score>` for the word's
	 * `near` clause, asked once when the bar was chosen and cut locally
	 * ever after (`near_cut`). In `words` mode it is drawn from the same
	 * map when one happens to be cached, and greyed (`Correlation.svelte`).
	 *
	 * The line says what the mode includes: the bar's own cut over the
	 * word's hits (`kept of hits`), or the librarian's words scoped to the
	 * rest of the question, of the corpus — every chip's grammar.
	 *
	 * The bar's shape is that map's own, over the *whole* box, so the rest
	 * of the question is folded over it here, from the sweep already in
	 * hand (`field_of`): out-of-field cells and ticks dim, and the line
	 * says a second population (`in_question`) when there is a rest to
	 * fold — never when the word is the whole question. */
	const correlation_of = (tok) => {
		const mode = tok.filter?.type === "near" ? "bar" : "words"
		const word = word_of(tok.filter)
		const row = row_of(tok.key, tok.filter, word, tok.live, dimension_of(tok.filter))
		const near = word ? snap?.sets?.get(filter_key(near_word(word))) : undefined
		const cut = mode === "bar" ? near_cut(tok.filter) : NEAR_CUT.word
		const bar = bar_of(near instanceof Map ? near : NO_SET, {
			cut,
			word,
			name_of: name_reader(snap),
			field,
		})
		const corpus = facts_state(snap) === "landed" ? snap?.facts?.size ?? null : null
		// The fold's second population, said only when the question holds
		// anything besides this word: alone, the field *is* the word, and the
		// number would be a tautology (`correlation.js`'s `line_of`).
		const others = filters_of(membership).some(({ filter }) => filter_key(filter) !== tok.key)
		return {
			...row,
			mode,
			cut,
			bar,
			corpus,
			in_question: mode === "bar" && others ? bar.kept_in : null,
			line: mode === "bar" ? { n: bar.kept, of: bar.hits } : { n: row.detents[0].n, of: corpus },
		}
	}

	const events = vocabulary_of(vocabulary, "event")
	const persons = vocabulary_of(vocabulary, "person")
	const labels = vocabulary_of(vocabulary, "label")
	// Idle, the vocab row offers what no other strip does (events);
	// typing searches the whole vocabulary — by the word being typed *now*
	// (the text is the question's words, so the needle is its last token,
	// never the whole string: `receipts iceland` matches nothing and the row
	// would sit on its empty-result sentence forever).
	const typed = q.split(/[,\s]+/).filter(Boolean).at(-1) ?? ""
	const hits = typed ? matching([...labels, ...persons, ...events], typed) : events

	// A folded strip's readout: every word of the dimension at its scoped
	// count — the *share* of what the rest of the question left standing.
	// A settling sweep leaves every share a bound (`null`): the words stay,
	// the numbers say `…` (`Bar.svelte`).
	const bar_rows = (rows, dim) =>
		rows.map((r) => ({
			key: filter_key(r.filter),
			filter: r.filter,
			label: r.name,
			n: still ? null : (srow(dim, r.name)?.count ?? 0),
		}))

	const df = date_filter_of(membership)?.filter
	// The machine strip keeps blank slots until the tree has answered —
	// `sources.places` is `landed` exactly that long; a partial walk is not
	// a partial list of machines, it is no list (`docs/room.md` §2).
	const machines_landed = asked && (sw.sources?.places ?? "landed") === "landed"

	return [
		{
			key: "words",
			title: "Words",
			dimension: "text",
			legend: sw?.strength ? "how close, not just whether" : "say it and the rest follows",
			terms,
			chips: pin(hits, (r) => chosen_here(r.filter), SLOTS.words).map((r) =>
				chip(r.filter, r.name, { type: r.filter.type, corpus: r.corpus }),
			),
			correlation: sel_tok ? correlation_of(sel_tok) : undefined,
		},
		{
			key: "people",
			title: "People",
			dimension: "person",
			legend: marks_in ? "… named" : `${people.length} named`,
			chips: pin(persons, (r) => chosen_here(r.filter), SLOTS.people).map((r) =>
				chip(r.filter, r.name, { corpus: r.corpus }),
			),
			bar: slab_bar(bar_rows(persons, "person")),
			tuning: tuning_of("person"),
		},
		{
			key: "places",
			title: "Places",
			dimension: "label",
			// The composition is the panel's word the moment it holds one: a
			// second place-word widens only when `any_of` is free
			// (`composition_word`), and the legend says which it got.
			legend:
				composition_word(membership, "label") ||
				(marks_in ? "… words" : `${labels.length} words`),
			chips: pin(labels, (r) => chosen_here(r.filter), SLOTS.places).map((r) =>
				chip(r.filter, r.name, { corpus: r.corpus }),
			),
			bar: slab_bar(bar_rows(labels, "label")),
			folders: membership.folders,
			folders_out: membership.folders_out,
			tuning: tuning_of("label"),
		},
		{
			key: "shelf",
			title: "Shelf",
			dimension: "shelf",
			legend: "where the box filed it",
			chips: SHELF_FACETS.map((s) => chip(make_filter("shelf", s), s)),
			tuning: tuning_of("shelf"),
		},
		{
			key: "when",
			title: "When",
			dimension: "date_range",
			legend: when_line(df),
			chips: WINDOWS.map(([word, within]) =>
				preset(make_filter("date_range", { within, clock }), word),
			),
		},
		{
			key: "kind",
			title: "Kind",
			dimension: "kind",
			legend: composition_word(membership, "kind") || "anything",
			chips: KIND_FACETS.map((k) =>
				chip(make_filter("kind", k), `${KIND_GLYPH[k]} ${kind_word(k)}`),
			),
		},
		{
			key: "arrival",
			title: "How it came",
			dimension: "arrival",
			legend: "",
			chips: [
				chip(make_filter("arrival", "drop"), "added by hand"),
				chip(make_filter("arrival", "ingest"), "ingested"),
				// The counter's two faces (`docs/room.md` §5's counted chip).
				chip(make_filter("counted", true), "on the counter"),
				chip(make_filter("counted", false), "in the attic"),
			],
		},
		{
			key: "machine",
			title: "Machines",
			dimension: "machine",
			legend: "off which machine",
			chips: machines_landed
				? machines.slice(0, SLOTS.machine).map((m) => chip(make_filter("machine", m), m))
				: Array.from({ length: SLOTS.machine }, (_, i) => ({
						key: `machine_slot_${i}`,
						filter: null,
						label: "…",
						chosen: false,
						n: null,
						plus: false,
						asked: false,
						settling: true,
						blank: true,
						bare: true,
					})),
		},
	]
}

// ── the folded strip: one bar of slabs ───────────────────────────────────

/**
 * A folded strip is a *readout* before it's a picker: slabs sized by
 * share of what the rest of the question left standing, which is also
 * the answer to "what do I even have" on an empty question. Widths move
 * with the question; hues never do.
 *
 * A chip whose count couldn't be asked has no width to draw and is left
 * out of the bar rather than drawn as nothing.
 */
export function slab_bar(chips = [], slots = SLABS) {
	const all = chips
		// `word` is the whole thing (`finances/receipts`) and `label` the
		// half that fits on a slab. A colour is asked for by the word, so
		// the shelf can't be dropped on the way to the door.
		.map((c) => ({
			key: c.key,
			filter: c.filter,
			word: c.label,
			label: tail_of(c.label),
			n: c.n ?? 0,
		}))
		.filter((c) => c.n > 0)
		.sort((a, b) => b.n - a.n)
	const total = all.reduce((s, c) => s + c.n, 0)
	const slabs = all.slice(0, slots)
	return {
		slabs,
		rest: total - slabs.reduce((s, c) => s + c.n, 0),
		total,
		words: all.length,
	}
}

/** lanli's labels are namespaced (`finances/receipts`). The tail is the
 * word; the shelf it hangs on rides in front of it, quieter, so a chip
 * eight characters wide still says the useful half. The slash rides on
 * the tail, which never truncates. */
export const ns_of = (w = "") => (w.includes("/") ? w.slice(0, w.lastIndexOf("/") + 1) : "")
export const tail_of = (w = "") => (w.includes("/") ? w.slice(w.lastIndexOf("/") + 1) : w)

// ── the When strip's shape ───────────────────────────────────────────────

/**
 * The histogram's own span, drawn or not. No sweep, or nothing on this
 * clock, is no span — the strip still draws its 48 flat bars at full
 * height, it just can't be dragged.
 */
export const has_span = (hist) => !!hist && hist.to > hist.from && hist.buckets?.length > 0

/** Where a fraction of the strip's width lands, in seconds. */
export const t_at = (hist, frac) =>
	!has_span(hist)
		? undefined
		: Math.round(hist.from + Math.min(1, Math.max(0, frac)) * (hist.to - hist.from))

/** Where a moment sits on the strip, 0..1 — the selection band's edges. */
export const frac_at = (hist, ts) =>
	!has_span(hist) || ts == null
		? undefined
		: Math.min(1, Math.max(0, (ts - hist.from) / (hist.to - hist.from)))

/** Year marks under the bars: a span of decades is a smear without them.
 * They follow the axis, so they are the years of whatever is being asked
 * about — **on the reader's clock**, since a tick is an instant, not a day
 * anybody wrote. Dropped entirely when the span is under two years —
 * repeating the same year four times says nothing. `zone` is the device's
 * unless a test hands one in. */
export function axis_ticks(hist, n = 4, zone) {
	if (!has_span(hist)) return []
	const span = hist.to - hist.from
	if (span < 2 * 365 * 24 * 3600) return []
	const year_of = new Intl.DateTimeFormat("en-US", { year: "numeric", timeZone: zone })
	return Array.from({ length: n }, (_, i) => {
		const at = (i + 0.5) / n
		return { at, year: Number(year_of.format(new Date((hist.from + at * span) * 1000))) }
	})
}

/** What the clock segment says beside each clock: how many of the
 * question's own members that clock can't place at all (item 2). `null`
 * — no sweep yet, or the mtime clock before the tree answers — renders
 * as `…`, never as a zero that would claim the clock read everything. */
export const clock_gaps = (undated) =>
	CLOCKS.map((c) => ({ ...c, blank: undated ? (undated[c.key] ?? null) : null }))

// ── the sentence at the top ──────────────────────────────────────────────

/**
 * The question, in the person's own words — one line, and the thing
 * being built, so it is the last thing a narrow screen sheds. A group
 * that isn't a list reads as an empty group here too: the label may not
 * be the one place a shape the wire never had takes a room down.
 */
export function sentence_of(membership, filter_label) {
	const said = []
	for (const group of ["all_of", "any_of"]) {
		const words = group_list(membership, group).map(filter_label)
		if (!words.length) continue
		said.push(group === "any_of" ? words.join(" or ") : words.join(" · "))
	}
	const without = group_list(membership, "none_of").map(filter_label)
	if (without.length) said.push(`not ${without.join(", ")}`)
	for (const path of folder_list(membership, "folders")) said.push(path)
	return said.length ? said.join(" · ") : "everything"
}

/**
 * How many of the person's records are still crossing, as the clause that
 * sits beside a count: ` · 247 of yours still crossing`, or nothing.
 *
 * It is the **box's own number** (`snap.arriving`, `facts/mine`'s first
 * page — `docs/room.md` §2), folded once by `snapshot.js`'s
 * `fold_arriving`, so it is not the sweep's and may print beside a settling
 * `…`. The box counts **every owned record still crossing** — a house fact,
 * not a subset of the view on screen — so the clause says whose they are
 * (`of yours`); a bare `247 still crossing` beside a narrowed count could
 * read as "of these". The box not saying (`undefined`) and nobody crossing
 * (`0`) both say nothing: no number is not zero, and a zero is no clause at
 * all.
 */
const crossing_clause = (arriving) =>
	Number(arriving) > 0 ? ` · ${count_word(arriving)} of yours still crossing` : ""

/**
 * The head line split into its parts, so a screen can render the count as
 * its own element: `Room.svelte`'s browse head puts `n` in a `<span>` that
 * pulses while the sweep settles — a pure wait owes no sentence
 * (`settling_line`), and the `…` *is* the wait's carrier. `said` is the
 * sentence half, `n` the count, `kept_out` the fence's clause, `crossing`
 * the box's own count of records still crossing; the blank `+` scratch is
 * blank in every part, so `head_text` of it is the silence it has always
 * been.
 *
 * `dirty` is the caller's own comparison of the question on screen against
 * the record it was loaded from — the same one the persistence loop makes
 * (`asked_shape(question) !== saved_shape(view)`, plus a typed tail, which
 * never persists) — so the line and the PATCH can never disagree about what
 * is saved. **This is the rule K1 of `docs/ui/plan.md` §Owed was about**
 * ("the Library could never say `narrowed — not saved`"): now the home view
 * is an ordinary view with a record to compare against, and every saved
 * view — the home view included — says it while its edit is still in the
 * air.
 *
 * `excluded` is the count the view's own `fence.out` kept back (the
 * sweep's own `excluded`): the count is the held set, so a subtractive
 * fence must be said beside it — `everything · 29 · 1 kept out` — never
 * left reading as the whole corpus over a short count.
 *
 * `arriving` is the box's own count of the person's records still crossing
 * (`snap.arriving`, `crossing_clause`): the held set is only what the box
 * can describe, so a box with records still crossing must say how many sit
 * beside the count — `everything · 1,111 · 247 of yours still crossing` —
 * rather than read as the whole corpus.
 *
 * - a **saved view**, dirty: `{name} · narrowed — not saved · {n}`;
 * - a **saved view**, settled: its own sentence · the count;
 * - the **`+` scratch** (`view` null, `docs/room.md` §1), blank: silent —
 *   nothing is being asked yet, and the rail's name field is the whole
 *   message (name it to keep it);
 * - the **`+` scratch**, narrowed: the sentence (and the typed tail) ·
 *   count. It never says "not saved": there is no record to save it to,
 *   and naming it is the mint.
 */
export function head_parts(view, question, count, dirty = false, excluded = 0, arriving = null) {
	const blank = !question?.q && is_blank_membership(question?.membership)
	if (!view && blank) return { said: "", n: "", kept_out: "", crossing: "" }
	// `count` is `null` while the sweep settles: the held set is a superset,
	// so it is a `…`, never a number that would move under the person's eyes
	// (`Room.svelte` hands `null`; the shelf's cards say the same).
	const n = count == null ? "…" : count_word(count)
	const kept_out = excluded ? ` · ${count_word(excluded)} kept out` : ""
	const crossing = crossing_clause(arriving)
	if (view && dirty) return { said: `${view.name} · narrowed — not saved`, n, kept_out, crossing }
	if (view) return { said: sentence_of(question.membership, filter_label), n, kept_out, crossing }
	const s = sentence_of(question.membership, filter_label)
	return { said: question.q ? `${s} · “${question.q}”` : s, n, kept_out, crossing }
}

/** The parts as the one line `head_of` has always been. */
export const head_text = ({ said, n, kept_out, crossing = "" }) =>
	said ? `${said} · ${n}${kept_out}${crossing}` : ""

/**
 * The room's one quiet head line — the browse split's `<p class="quiet-line">`
 * and the phone's field bar (`Room.svelte`): `head_text` of `head_parts`,
 * unchanged in what it spells.
 */
export function head_of(view, question, count, dirty = false, excluded = 0, arriving = null) {
	return head_text(head_parts(view, question, count, dirty, excluded, arriving))
}

/**
 * The head's count line, and the phone field bar's (`Room.svelte`'s
 * build pose) — one rule, two screens. The blank question says what the
 * corpus *is*, off the inventory's own words; a narrowed one says what it
 * kept, of what, and what that left out.
 *
 * **No number here comes from a settling sweep** (`docs/room.md` §6). The
 * sweep's count is a superset while any dimension settles, so it — and
 * every clause that counts off it: the places, `added by hand` and
 * `undated` numbers, and the inventory rows' own — reads `…`. The
 * denominator is the walk's own: the facts door states no total
 * (`facts.rs`'s `MinePage`), so a pull that stopped short is `…`, never
 * "of N" sold as the whole library. Where the librarian hasn't answered
 * the blank line says so instead of printing a row nobody counted.
 *
 * What the view itself kept out is said beside the count, the same clause
 * `head_of` wears — and so is the box's own count of records still crossing
 * (`snap.arriving`, `crossing_clause`): the head counts the held set, and a
 * box with records still crossing must not read as the whole corpus. That
 * one is **not** the sweep's number, so a settling `…` does not take it
 * away.
 */
export function count_line({ sweep, snap, offer, blank }) {
	// No sweep at all, and a sweep-shaped object that carries no settling
	// list, both answer the waiting line: a sweep that answered nothing may
	// not print a zero (`docs/room.md` §6).
	if (!sweep || !Array.isArray(sweep.settling)) return "…"
	const settling = sweep.settling
	const settled = !settling.length
	const n = settled ? count_word(sweep.total) : "…"
	const kept_out = sweep.excluded ? ` · ${count_word(sweep.excluded)} kept out` : ""
	const crossing = crossing_clause(snap?.arriving)
	if (blank) {
		const rows = offer?.vocabulary ?? []
		const inventory = rows.length
			? rows.slice(0, 3).map((r) => inventory_line(r.filter, settled ? r.count : null))
			: marks_state(snap) === "landed"
				? []
				: ["… about the librarian's words"]
		return [`${n} things${kept_out}${crossing}`, ...inventory].join(" · ")
	}
	const of = settled && facts_state(snap) === "landed" ? count_word(snap?.facts?.size ?? 0) : "…"
	const spread = sweep.spread ?? {}
	const places_n = spread.places
	const places = settled && places_n != null ? count_word(places_n) : "…"
	const loose = settled
		? spread.loose
			? `${count_word(spread.loose)} added by hand`
			: ""
		: "… added by hand"
	const undated = settled
		? spread.undated
			? `${count_word(spread.undated)} undated`
			: ""
		: "… undated"
	return [
		`${n} of ${of}${kept_out}${crossing}`,
		`${places} place${places_n === 1 ? "" : "s"}`,
		...(loose ? [loose] : []),
		...(undated ? [undated] : []),
	].join(" · ")
}

/**
 * The one line a settling sweep owes a screen — the browse split's second
 * head line (`Room.svelte`) and the build field's note (`Field.svelte`, in
 * the same words). **A wait and a failure must not read alike**: a pure
 * wait owes *no sentence* — the head's count is already a `…`, and
 * `Room.svelte` pulses that `…` (`.count.pulse`, the wait's carrier), so
 * this returns `""` while every reason is a wait. Where the box refused or
 * a clause can't be read it says **the box's own sentence**, verbatim —
 * never "still asking the librarian" over a thing nobody is asking about
 * any more (`docs/room.md` §6). Pure.
 */
export const settling_line = (settling = [], why = {}) => {
	if (!settling.length) return ""
	const said = [...new Set(settling.map((d) => why?.[d]).filter(Boolean))]
	return said.join(" ")
}

/** `settling_line`'s build-mode twin: the dimensions in the strips' own
 * words while they wait, the box's sentence when one of them isn't
 * waiting any more. */
export const settling_note = (settling = [], why = {}) => {
	if (!settling.length) return ""
	const said = [...new Set(settling.map((d) => why?.[d]).filter(Boolean))]
	if (said.length) return said.join(" ")
	return `still settling: ${settling.map((d) => DIM_WORDS[d] ?? d).join(" · ")}`
}
