/**
 * The rail — what the builder asks the counts door, and how the answer
 * comes back onto the strips. Pure, so `node --test` can hold it without
 * a DOM (`views.js`'s own precedent), and separate from the component
 * because the *feel* lives in these rules, not in the markup:
 *
 * - **Every chip is scoped to every other one, per dimension.** That's
 *   the counts door's job (`POST /kurji/views/counts`); this module's job
 *   is to ask it once, for the whole rail, and to read the answer back
 *   **by index** — the server writes absent fields out of a filter, so
 *   what it echoes is not byte-for-byte what was sent.
 * - **Pills never move.** A chosen chip that falls out of a strip's top-N
 *   is pinned back in; a chip worth nothing right now goes quiet and
 *   keeps its slot. Nothing may jump under a reaching finger.
 * - **A pill beside a chosen one shows what it would add, with a `+`.**
 *   Same-dimension chips are a choice, so tapping one widens — and the
 *   door's own `add` is the number that says by how much.
 * - **Three detents, named by outcome.** A chosen scored chip is priced
 *   three times, at `certain`/`likely`/`maybe`; the counts come back
 *   cumulative and `detent_row` differences them into `+N`. The number
 *   behind them never reaches a screen.
 *
 * Nothing here talks to the network. `plan_rail` says what to ask;
 * `read_rail` folds one answer back in.
 */
import {
	ARRIVALS,
	CLOCKS,
	DETENTS,
	KIND_FACETS,
	MAX_CANDIDATES,
	SHELF_FACETS,
	WINDOWS,
	chip_number,
	detent_row,
	filter_key,
	filter_name,
	filters_in,
	find_filter,
	is_scored_type,
	kind_word,
	make_filter,
	widens,
	with_min,
} from "./views.js"

/** How many chips each offered strip holds. Fixed, because the slot is
 * the thing that must not move — a strip that grew when a word was found
 * would shove every strip under it down the rail. */
export const SLOTS = { words: 6, people: 8, places: 12, machine: 6 }

/** How many slabs a folded strip's bar draws before the tail. */
export const SLABS = 8

/** The When strip's columns. The door clamps at 512; a rail is 48. */
export const BUCKETS = 48

// ── the offer: the corpus's own words, ordered and pinned ────────────────

/** `GET /lanli/vocabulary`'s rows, split by type and ordered by the
 * door's own whole-corpus count — **nothing live**, so a chosen word
 * keeps the slot it was tapped in and the strip holds still while a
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

// ── the plan: one request for a whole rail ───────────────────────────────

/**
 * Every chip on screen, and the three detents under every scored chip
 * already in the question — one flat candidate list, in the order the
 * answer comes back in.
 *
 * `strips` is what the component renders: each holds `chips` (each with
 * the candidate index `at` it reads its numbers from) and, where the
 * question has tuned something of that dimension, a `tuning` row with
 * the three indexes its detents read from.
 */
export function plan_rail({
	membership,
	vocabulary = [],
	machines = [],
	q = "",
	clock = "taken",
	tuned = {},
} = {}) {
	const candidates = []
	/** Puts one filter on the wire and hands back where its answer lands. */
	const ask = (filter) => {
		const at = candidates.length
		candidates.push(filter)
		return at
	}
	const chosen_here = (filter) => !!find_filter(membership, filter)
	const chip = (filter, label, extra = {}) => ({
		key: filter_key(filter),
		filter,
		label,
		chosen: chosen_here(filter),
		widens: widens(membership, filter),
		at: ask(filter),
		...extra,
	})

	/**
	 * The three detents under whichever chip of this dimension the person
	 * is tuning: the same filter priced at each floor, cumulative,
	 * differenced later. `tuned[dimension]` is the chip they last picked;
	 * absent, it's the one they last chose — a row that's always there and
	 * always the same height, because a control that appeared the moment
	 * something was chosen would shove every strip under it down the rail.
	 */
	const tuning = (dimension) => {
		const mine = filters_in(membership, dimension).filter(({ filter }) =>
			is_scored_type(filter.type),
		)
		if (!mine.length) return undefined
		const picked = mine.find(({ filter }) => filter_key(filter) === tuned[dimension])
		const filter = (picked ?? mine[mine.length - 1]).filter
		return {
			key: filter_key(filter),
			filter,
			word: filter_name(filter),
			at: DETENTS.map((d) => ask(with_min(filter, d))),
		}
	}

	const words = vocabulary_of(vocabulary, "event")
	const people = vocabulary_of(vocabulary, "person")
	const places = vocabulary_of(vocabulary, "label")
	const hits = q ? matching([...places, ...people, ...words], q) : words
	const typed = filters_in(membership, "text")

	const strips = [
		{
			key: "words",
			title: "Words",
			dimension: "text",
			// The ask field's own crystallized words, then the box's
			// vocabulary — what it already holds, never invented.
			terms: typed.map(({ filter }) =>
				chip(filter, filter_name(filter), { term: true }),
			),
			chips: pin(hits, (r) => chosen_here(r.filter), SLOTS.words).map((r) =>
				chip(r.filter, r.name, { corpus: r.corpus, type: r.filter.type }),
			),
			tuning: tuning("text"),
		},
		{
			key: "people",
			title: "People",
			dimension: "person",
			offer: people.length,
			chips: pin(people, (r) => chosen_here(r.filter), SLOTS.people).map((r) =>
				chip(r.filter, r.name, { corpus: r.corpus }),
			),
			tuning: tuning("person"),
		},
		{
			key: "places",
			title: "Places",
			dimension: "label",
			offer: places.length,
			chips: pin(places, (r) => chosen_here(r.filter), SLOTS.places).map((r) =>
				chip(r.filter, r.name, { corpus: r.corpus }),
			),
			tuning: tuning("label"),
		},
		{
			key: "shelf",
			title: "Shelf",
			dimension: "shelf",
			chips: SHELF_FACETS.map((s) => chip(make_filter("shelf", s), s)),
			tuning: tuning("shelf"),
		},
		{
			key: "when",
			title: "When",
			dimension: "date_range",
			chips: WINDOWS.map(([word, within]) =>
				chip(make_filter("date_range", { within, clock }), word),
			),
		},
		{
			key: "kind",
			title: "Kind",
			dimension: "kind",
			chips: KIND_FACETS.map((k) => chip(make_filter("kind", k), kind_word(k))),
		},
		{
			key: "arrival",
			title: "How it came",
			dimension: "arrival",
			chips: ARRIVALS.map((a) =>
				chip(make_filter("arrival", a), a === "drop" ? "added by hand" : "ingested"),
			),
		},
		{
			key: "machine",
			title: "Machines",
			dimension: "machine",
			offer: machines.length,
			chips: machines
				.slice(0, SLOTS.machine)
				.map((m) => chip(make_filter("machine", m), m)),
		},
	]
	return { strips, candidates: candidates.slice(0, MAX_CANDIDATES) }
}

/**
 * The answer, folded back onto the plan. `counts[i]` is candidate `i` —
 * index for index — and a `null` anywhere in it is **"I couldn't ask"**,
 * never "none": a chip whose count came back null says so instead of
 * drawing a zero.
 */
export function read_rail(plan, counts) {
	const rows = counts?.counts ?? []
	const read = (at) => (at == null ? undefined : rows[at])
	const number = (c, chip) =>
		c ? chip_number(c, { chosen: chip.chosen, widens: chip.widens }) : { n: null, plus: false }
	const paint = (chip) => {
		const c = read(chip.at)
		const { n, plus } = number(c, chip)
		return { ...chip, ...(c ? { count: c.count, add: c.add } : {}), n, plus, asked: !!c }
	}
	return {
		...plan,
		strips: plan.strips.map((s) => ({
			...s,
			terms: (s.terms ?? []).map(paint),
			chips: s.chips.map(paint),
			tuning: s.tuning && {
				...s.tuning,
				detents: detent_row(s.tuning.at.map((at) => read(at)?.count ?? null)),
			},
		})),
	}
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
 * The histogram's own span, drawn or not. The door answers `from`/`to`
 * of zero when nothing on this clock could be placed at all — an empty
 * strip, and it must read as empty rather than as "everything in 1970".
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
 * about. Dropped entirely when the span is under two years — repeating
 * the same year four times says nothing. */
export function axis_ticks(hist, n = 4) {
	if (!has_span(hist)) return []
	const span = hist.to - hist.from
	if (span < 2 * 365 * 24 * 3600) return []
	return Array.from({ length: n }, (_, i) => {
		const at = (i + 0.5) / n
		return { at, year: new Date((hist.from + at * span) * 1000).getUTCFullYear() }
	})
}

/** What the clock segment says beside each clock: how many of the
 * question's own members that clock can't place at all (item 2). */
export const clock_gaps = (undated) =>
	CLOCKS.map((c) => ({ ...c, blank: undated ? (undated[c.key] ?? 0) : null }))

// ── the sentence at the top ──────────────────────────────────────────────

/**
 * The question, in the person's own words — one line, and the thing
 * being built, so it is the last thing a narrow screen sheds.
 */
export function sentence_of(membership, filter_label) {
	const said = []
	for (const group of ["all_of", "any_of"]) {
		const words = (membership?.[group] ?? []).map(filter_label)
		if (!words.length) continue
		said.push(group === "any_of" ? words.join(" or ") : words.join(" · "))
	}
	const without = (membership?.none_of ?? []).map(filter_label)
	if (without.length) said.push(`not ${without.join(", ")}`)
	for (const path of membership?.folders ?? []) said.push(path)
	return said.length ? said.join(" · ") : "everything"
}
