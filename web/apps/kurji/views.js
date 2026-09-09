/**
 * Views (`docs/kurji.md`, "Views — membership, layout, fence"; the ratified
 * contract at the phase 7 brief's `CONTRACT-views.md`): the pure shapes and
 * the doors, kept out of the components so `node --test` can hold them
 * without a DOM — the repo's own precedent (`filing.js`, `drop_paths.js`,
 * `albums.js`).
 *
 * **Reviewing lives in the builder and nowhere else** (`docs/kurji.md`,
 * "Honesty"): this module is what both the builder and the built view's
 * page share — membership editing, the wire shapes, the honesty-line
 * wording, and the debounce that keeps a keystroke from becoming a
 * request. Nothing here decides *when* to show a near-miss; that's the
 * component's job (the builder asks `/edge`, the view page never does).
 */
// The network layer, loaded only when a door is actually called: this
// module runs under plain `node --test` too (`albums.js`'s own precedent),
// where the `@utils` alias doesn't resolve.
const net = () => import("@utils/network")

export const VIEWS_PATH = "/views"
export const view_path = (id) => `${VIEWS_PATH}/${id}`
export const view_edit_path = (id) => `${VIEWS_PATH}/${id}/edit`
/** The room with a saved question loaded (`docs/room.md` §1) — the old
 * `views/{id}` and `views/{id}/edit` redirect here. */
export const view_room_path = (id) => `/v/${id}`

/** What "+ New view" mints before the person has said a word (`Views.svelte`).
 * Composing is editing a freshly-minted view — there's no separate draft
 * state server-side — so a person who opens the builder and immediately
 * leaves without changing anything should not find an "Untitled view" on
 * their shelf next time (`docs/kurji.md`: the starter set is a worked
 * example, not furniture — the same courtesy applies to an accidental one). */
export const FRESH_NAME = "Untitled view"
export const is_fresh_untouched = (view) =>
	view?.name === FRESH_NAME &&
	is_blank_membership(view.membership) &&
	shape_of(view.layout) === "flat"

// ── the record's shapes, in the corpus's own vocabulary ──────────────────

/** The filter groups, one level of nesting, three words each
 * (`docs/kurji.md`: "small enough to render as three words in a UI"). */
export const GROUPS = ["all_of", "any_of", "none_of"]
export const GROUP_WORD = { all_of: "all of", any_of: "any of", none_of: "none of" }

/** The eight the record actually knows (`KindFacet`, item 4) — text,
 * archive and code stopped being "other files" on 2026-09-08. */
export const KIND_FACETS = [
	"image",
	"video",
	"audio",
	"document",
	"text",
	"archive",
	"code",
	"other",
]
export const ARRIVALS = ["drop", "ingest"]

/** The judgment that keeps a view from filling with build output and app
 * data (item 3). lanli's, so it resolves like the meaning quartet. */
export const SHELF_FACETS = ["keep", "tuck", "system"]
export const SHELF_WHY = {
	keep: "worth keeping",
	tuck: "out of the way",
	system: "the machine's own",
}

/** The three clocks on the record, in the order a person meets them
 * (item 2). They answer different questions and a real corpus disagrees
 * with itself about half the time, so the filter carries the one it
 * asked — and the builder shows what each one costs before it's picked. */
export const CLOCKS = [
	{ key: "taken", label: "Taken", note: "when the picture was taken" },
	{ key: "created", label: "Added", note: "when this box first saw it" },
	{ key: "mtime", label: "Changed", note: "what the machine said" },
]
export const CLOCK_WORD = { taken: "taken", created: "added", mtime: "changed" }

/** The rolling windows (item 1): a view is a standing question, so
 * "the last 30 days" re-evaluates forever instead of freezing the day it
 * was made. The wire words are `Window`'s own. */
export const WINDOWS = [
	["7 days", "7d"],
	["30 days", "30d"],
	["3 months", "90d"],
	["a year", "365d"],
]

/** How sure the box has to be (item 8), named by outcome. **Never the
 * number** — 0.62 means one thing for a name and another for a guess, so
 * the three words do the talking and the counts say the rest. Absent
 * means `likely`, which is today's behaviour. */
export const DETENTS = ["certain", "likely", "maybe"]
export const DETENT_WHY = {
	certain: "a rule fired, or somebody said so",
	likely: "the box is fairly sure",
	maybe: "everything it wondered about",
}

/** What comes first (item 9) — part of the question, not the layout. */
export const ORDERS = [
	{ value: "newest", label: "Recent", note: "newest first" },
	{ value: "closest", label: "Closest", note: "the strongest answers first" },
]

/** Meaning filters are lanli's (`docs/kurji.md`: "the division that keeps
 * lanli a placard-writer") — media can't judge these alone, and a builder
 * asking for one needs the same honesty a `count: null` already carries. */
export const MEANING_TYPES = ["label", "person", "event", "text"]
export const is_meaning_type = (type) => MEANING_TYPES.includes(type)

/** The filters that carry a floor (`Scored`, item 8). Every one of them
 * is lanli's, which is why a detent is a claim about *how sure*, never
 * about what the bytes are. */
export const SCORED_TYPES = ["label", "person", "event", "text", "shelf"]
export const is_scored_type = (type) => SCORED_TYPES.includes(type)

/** Which dimension a filter asks about — mirrors `Filter::dimension`
 * (`slepau/kurji/src/db/views.rs`). Two filters share a dimension exactly
 * when tapping one should not shrink the other's count, which is what the
 * counts door scopes by. */
export const dimension_of = (f) => (f?.type ? String(f.type) : "unknown")

/** Every filter kind the builder offers, in the order it offers them. */
export const FILTER_TYPES = [
	{ type: "kind", label: "Kind", input: "choice", options: KIND_FACETS },
	{ type: "date_range", label: "Date range", input: "range" },
	{ type: "arrival", label: "How it arrived", input: "choice", options: ARRIVALS },
	{ type: "batch", label: "Batch", input: "text" },
	{ type: "label", label: "Label", input: "text" },
	{ type: "person", label: "Person", input: "text" },
	{ type: "event", label: "Event", input: "text" },
	{ type: "text", label: "Words", input: "text" },
]

/**
 * The wire shape kurji/lanli read: `{type, value}`
 * (`slepau/kurji/src/db/views.rs`'s `Filter`, `#[serde(tag = "type",
 * content = "value")]`).
 *
 * `date_range`'s value is `{from, to, within, clock}` — `within` a
 * rolling window that wins over `from`/`to` (item 1) and `clock` the one
 * it means (item 2); absent keys are left off the wire entirely, which is
 * exactly what the server writes back. A scored filter's value is **the
 * bare word until someone tunes it** and grows to `{name, min}` only
 * then (`Scored`'s own backward compatibility, item 8); everything else
 * is a bare value.
 */
export const make_filter = (type, value) => {
	if (type === "date_range") {
		const v = {}
		for (const k of ["from", "to", "within", "clock"])
			if (value?.[k] != null) v[k] = value[k]
		return { type, value: v }
	}
	if (is_scored_type(type) && value && typeof value === "object")
		return { type, value: scored_value(value.name, value.min) }
	return { type, value }
}

/** A scored filter's payload: the bare word, or `{name, min}` once a
 * detent has been set. Never `{name, min: undefined}` — that is a
 * different wire for the same question. */
export const scored_value = (name, min) =>
	min && min !== "likely" ? { name: String(name ?? ""), min } : String(name ?? "")

/** The word inside a filter's value, whatever shape it came in. This is
 * the fix for `Label "[object Object]"`: a tuned filter's value is an
 * object, and the label has to reach through it. */
export const filter_name = (f) => {
	const v = f?.value
	if (v == null) return ""
	if (typeof v === "object") return String(v.name ?? "")
	return String(v)
}

/** The detent under a scored filter, or `undefined` for "whatever the
 * index does by default" — which is `likely`. */
export const filter_min = (f) =>
	f?.value && typeof f.value === "object" && !Array.isArray(f.value)
		? (f.value.min ?? undefined)
		: undefined

/** The same filter, at another detent. `likely` writes the bare word back
 * out, so a filter tuned to today's default is the wire it always was. */
export const with_min = (f, min) =>
	is_scored_type(f?.type) ? make_filter(f.type, { name: filter_name(f), min }) : f

/** A stable key for one filter — chip identity, `{#each}` keying, and
 * the "is this one already in the question" test. The detent is *not*
 * part of it: tuning a chip must not make it a different chip, or it
 * would move out from under the finger that tuned it. */
export const filter_key = (f) => {
	if (!f?.type) return "filter"
	if (f.type === "date_range") {
		const v = f.value ?? {}
		return `date_range:${v.within ?? ""}:${v.from ?? ""}:${v.to ?? ""}:${v.clock ?? ""}`
	}
	if (f.type === "near") {
		const seed = f.value?.seed ?? {}
		return `near:${seed.type ?? ""}:${seed.value ?? ""}`
	}
	return `${f.type}:${filter_name(f)}`
}

/** Two filters are the same question when they ask the same thing of the
 * same dimension — the detent aside. */
export const same_filter = (a, b) => filter_key(a) === filter_key(b)

const date_label = (ts) =>
	ts == null
		? undefined
		: new Date(ts * 1000).toLocaleDateString(undefined, {
				day: "numeric",
				month: "short",
				year: "numeric",
			})

const ARRIVAL_WORD = { drop: "Added by hand", ingest: "Ingested" }
const WINDOW_WORD = Object.fromEntries(WINDOWS.map(([word, wire]) => [wire, word]))

/** A filter, in the person's own words — the builder's chip label.
 * Reaches through a tuned filter's `{name, min}` for the word: rendering
 * the object itself is where `Label "[object Object]"` came from. */
export const filter_label = (f) => {
	const name = filter_name(f)
	switch (f?.type) {
		case "kind":
			return `Kind: ${name}`
		case "arrival":
			return ARRIVAL_WORD[name] ?? `Arrival: ${name}`
		case "batch":
			return `Batch "${name}"`
		case "label":
			return `Label "${name}"`
		case "person":
			return `Person "${name}"`
		case "event":
			return `Event "${name}"`
		case "text":
			return `Says "${name}"`
		case "shelf":
			return `Shelf: ${name}`
		case "machine":
			return `On ${name}`
		// The counter chip (`docs/room.md` §5): the old counter-only gallery
		// as one choice — a custody fact, so the words are the counter's own.
		case "counted":
			return f.value === false ? "Off the counter" : "On the counter"
		case "near": {
			const seed = f.value?.seed
			if (seed?.type === "word") return `Like "${seed.value}"`
			if (seed?.type === "place") return `Like what's in ${seed.value}`
			if (seed?.type === "item") return "Like that one"
			return "Like this"
		}
		case "date_range": {
			const clock = CLOCK_WORD[f.value?.clock] ?? CLOCK_WORD.taken
			if (f.value?.within)
				return `${clock} in the last ${WINDOW_WORD[f.value.within] ?? f.value.within}`
			const from = date_label(f.value?.from)
			const to = date_label(f.value?.to)
			if (from && to) return `${clock} between ${from} and ${to}`
			if (from) return `${clock} since ${from}`
			if (to) return `${clock} before ${to}`
			return "Any date"
		}
		default:
			return "Filter"
	}
}

/** The detent's own line under a chip, in the same three words the
 * grammar uses. `undefined` reads as `likely`, which is what the index
 * does when nobody has tuned anything. */
export const detent_word = (f) => filter_min(f) ?? "likely"

// ── membership editing — the builder's one job ────────────────────────────

export const empty_membership = () => ({ all_of: [], any_of: [], none_of: [], folders: [] })

/** The totally-empty shape means "everything" (`docs/kurji.md`'s settled
 * rule) — the same test the server uses to tell "nothing said yet" from
 * "folders only" apart, so the builder can show the same honest label.
 * `folders_out` counts as said too: a question that subtracts a folder
 * is not showing everything (`docs/room.md` §5's subtractive twin). */
export const is_blank_membership = (m) =>
	GROUPS.every((g) => !(m?.[g]?.length)) && !m?.folders?.length && !m?.folders_out?.length

export const add_filter = (membership, group, filter) => ({
	...membership,
	[group]: [...(membership[group] || []), filter],
})

export const remove_filter = (membership, group, index) => ({
	...membership,
	[group]: (membership[group] || []).filter((_, i) => i !== index),
})

/** Every filter in a membership, all three groups, with where it sits —
 * `filters_of`'s shape, plus the address an edit needs. */
export const filters_of = (membership) =>
	GROUPS.flatMap((group) =>
		(membership?.[group] ?? []).map((filter, index) => ({ group, index, filter })),
	)

/** Where a filter already sits, or `undefined`. Matches on the question,
 * not the detent, so a tuned chip is still the chip that was tapped. */
export const find_filter = (membership, filter) =>
	filters_of(membership).find((f) => same_filter(f.filter, filter))

/** Every chip of one dimension that's already in the question. */
export const filters_in = (membership, dimension) =>
	filters_of(membership).filter(({ filter }) => dimension_of(filter) === dimension)

/**
 * Chips of most dimensions are a **choice** — dog or cat, image or
 * video — so tapping another one widens. Three are not:
 *
 * - **typed words** are several *conditions* (item 9), so `mum` can be
 *   loosened without retyping `family`, and a second one narrows;
 * - **`near`** is one direction at a time;
 * - **a date range** is one span at a time — the When strip replaces it
 *   rather than stacking, so a second window never lets anything in and
 *   a `+N` beside one would lie.
 */
export const CONDITION_DIMENSIONS = ["text", "near", "date_range"]
export const is_choice_dimension = (d) => !CONDITION_DIMENSIONS.includes(d)

/**
 * Whether a dimension is a *choice* right now — chips of it read as
 * "any of", so tapping another one **widens**.
 *
 * The grammar is three flat groups with one level of nesting, so exactly
 * one dimension can be a choice at a time: `any_of` is a single OR across
 * everything in it, and two dimensions sharing it would say "dog or
 * image" where the person meant "dog, and an image". So `any_of` belongs
 * to whichever dimension got there first, and a second one that wants a
 * choice has to settle for `all of` — an AND, said plainly on the strip
 * rather than pretended away.
 */
export const or_mode = (membership, dimension) => {
	if (!is_choice_dimension(dimension)) return false
	const any = membership?.any_of ?? []
	return any.length > 0 && any.every((f) => dimension_of(f) === dimension)
}

/** Where the next chip of a dimension lands, given what's already said.
 * The first one is a plain condition (`all of`); a second turns the
 * dimension into a choice if `any_of` is free, and otherwise ANDs. */
export const group_for = (membership, filter) => {
	const dim = dimension_of(filter)
	if (!is_choice_dimension(dim)) return "all_of"
	const mine = filters_in(membership, dim)
	if (!mine.length) return "all_of"
	if (or_mode(membership, dim)) return "any_of"
	const any = membership?.any_of ?? []
	return any.length ? "all_of" : "any_of"
}

/** Whether tapping this chip would **widen** the answer — which is when
 * the counts door's `add` is the honest number to show, with a `+`. It
 * widens exactly when the tap lands in `any_of`; an AND never lets
 * anything in, and a `+N` beside one would lie. */
export const widens = (membership, filter) =>
	!find_filter(membership, filter) && group_for(membership, filter) === "any_of"

/**
 * Tap a chip: in if it's out, out if it's in — and, on the way in, the
 * dimension's first companion drags the pair into `any_of` so the two
 * read as a choice (which is what makes the counts door's `add` honest:
 * `add` is what tapping would *let in*, and an AND never lets anything
 * in). Taking the last one back out leaves the group empty, never a
 * `none_of` full of ghosts.
 */
export const toggle_filter = (membership, filter) => {
	const at = find_filter(membership, filter)
	if (at) return remove_filter(membership, at.group, at.index)
	const group = group_for(membership, filter)
	const dim = dimension_of(filter)
	// Moving to a choice takes the lone chip already said with it.
	if (group === "any_of" && !or_mode(membership, dim)) {
		const moving = filters_in(membership, dim).filter((f) => f.group === "all_of")
		let next = membership
		for (const m of moving.slice().reverse())
			next = remove_filter(next, m.group, m.index)
		next = { ...next, any_of: [...(next.any_of ?? []), ...moving.map((m) => m.filter)] }
		return add_filter(next, "any_of", filter)
	}
	return add_filter(membership, group, filter)
}

/** Tune a chip that's already in the question, in place — same group,
 * same index, so nothing moves under the finger that tuned it. */
export const set_filter_min = (membership, filter, min) => {
	const at = find_filter(membership, filter)
	if (!at) return membership
	const list = [...(membership[at.group] ?? [])]
	list[at.index] = with_min(at.filter, min)
	return { ...membership, [at.group]: list }
}

/** The one date filter a strips-shaped question carries, if any — the
 * When strip edits this and nothing else. */
export const date_filter_of = (membership) =>
	filters_of(membership).find(({ filter }) => filter.type === "date_range")

/** Which clock the question is asking on. Absent is `taken`, which is
 * exactly what every date range meant before the field existed. */
export const clock_of = (membership) =>
	date_filter_of(membership)?.filter?.value?.clock ?? "taken"

/**
 * The When strip's one edit: replace the date filter with this one, or
 * drop it when `value` is absent. Kept in place (same group, same index)
 * when there already was one, so a window change never reshuffles the
 * question.
 */
export const set_date_filter = (membership, value) => {
	const at = date_filter_of(membership)
	if (!value) return at ? remove_filter(membership, at.group, at.index) : membership
	const filter = make_filter("date_range", value)
	if (!at) return add_filter(membership, "all_of", filter)
	const list = [...(membership[at.group] ?? [])]
	list[at.index] = filter
	return { ...membership, [at.group]: list }
}

/**
 * Whether *closest* is even on offer (`View::can_order_closest`):
 * closeness needs something to be close **to**, which is at least one
 * scored filter or a `near`. With none it is disabled, not silently equal
 * to newest — a mode that quietly does nothing is a mode that lies.
 */
export const can_order_closest = (membership) =>
	filters_of(membership).some(
		({ filter }) => filter?.type === "near" || is_scored_type(filter?.type),
	)

export const add_folder = (membership, path) =>
	!path || membership.folders?.includes(path)
		? membership
		: { ...membership, folders: [...(membership.folders || []), path] }

export const remove_folder = (membership, path) => ({
	...membership,
	folders: (membership.folders || []).filter((p) => p !== path),
})

/** `folders`' subtractive twin (`docs/room.md` §5): a real tree path
 * whose records leave the view whatever else says they're in — the
 * resolve readout's × writes this. Same shape, same manners. */
export const add_folder_out = (membership, path) =>
	!path || membership.folders_out?.includes(path)
		? membership
		: { ...membership, folders_out: [...(membership.folders_out || []), path] }

export const remove_folder_out = (membership, path) => ({
	...membership,
	folders_out: (membership.folders_out || []).filter((p) => p !== path),
})

// ── layout — a spec, not a place ──────────────────────────────────────────

export const SHAPES = [
	{ value: "flat", label: "Flat" },
	{ value: "by-date", label: "By date" },
	{ value: "by-person", label: "By person" },
	{ value: "by-kind", label: "By kind" },
	{ value: "group-by", label: "Group by a label" },
	// Where these things live (item 5). Offered only now that the page
	// can answer `places` — a layout with nothing to build itself from
	// had no business being in this list (`tree.js`).
	{ value: "tree", label: "Tree" },
]

/** `shape` is `"flat" | "by-date" | "by-person" | "by-kind" | "group-by"
 * | "tree"` off `SHAPES` above; `group` only matters for `"group-by"`.
 * Mirrors `Shape`'s externally-tagged wire: unit variants are a bare
 * kebab word, `GroupBy(String)` is `{"group-by": "<label>"}`. */
export const layout_wire = (shape, group, name = "given") => ({
	shape: shape === "group-by" ? { "group-by": group || "" } : shape,
	name,
})

export const shape_of = (layout) =>
	typeof layout?.shape === "string" ? layout.shape : "group-by"
export const group_of = (layout) =>
	typeof layout?.shape === "object" ? (layout.shape["group-by"] ?? "") : ""

// ── honesty — a view that can't lie about its edges ───────────────────────

export const count_word = (n) => Number(n ?? 0).toLocaleString()

const KIND_PLURAL = {
	image: "images",
	video: "videos",
	audio: "audio files",
	document: "documents",
	text: "notes",
	archive: "archives",
	code: "code",
	other: "other files",
}
const ARRIVAL_PLURAL = { drop: "added by hand", ingest: "ingested" }

/** The word a kind chip wears — the plural, because a chip is a count. */
export const kind_word = (k) => KIND_PLURAL[k] ?? k

/**
 * One inventory row, in the corpus's own words — the builder's
 * "before any filter is chosen" line (`docs/kurji.md`'s worked example:
 * "3 people named, 14 events guessed, 61 things that look like
 * invoices"). `kind`/`arrival` rows are probed one at a time against the
 * record under edit (media resolves both alone, no lanli round trip);
 * `label`/`person`/`event` rows ride in pre-counted off `GET
 * /lanli/vocabulary` (`ViewBuilder.svelte`'s `load_inventory`) — same
 * `{filter, count}` shape, same rendering, one fewer round trip each.
 */
export const inventory_line = (filter, count) => {
	const n = count_word(count)
	const name = filter_name(filter)
	switch (filter?.type) {
		case "kind":
			return `${n} ${KIND_PLURAL[filter.value] ?? filter.value}`
		case "arrival":
			return `${n} ${ARRIVAL_PLURAL[filter.value] ?? filter.value}`
		// The vocabulary rows speak like a person, not a wire dump —
		// `1,030 — Label "home/screens"` on the head line read as debug
		// output. A label says what things are *about*, a person is *with*
		// you, an event is where they're *from*.
		case "label":
			return `${n} about “${name}”`
		case "person":
			return `${n} with ${name}`
		case "event":
			return `${n} from “${name}”`
		default:
			return `${n} — ${filter_label(filter)}`
	}
}

/** `GET /kurji/views/{id}`'s `count`: `null`, not `0`, when a meaning
 * filter couldn't be resolved — never rendered as a zero
 * (`docs/kurji.md`, "What must not happen"). */
export const count_label = (count) =>
	count == null
		? "Can't count this one yet — it needs the librarian, and it isn't answering."
		: `${count_word(count)} ${count === 1 ? "thing" : "things"}`

/** The one quiet line a built view carries: `{in, close}` →
 * "212 in, 9 more look close." (`docs/kurji.md`, "Honesty"). `in: null`
 * is the same honest-absent as a null count; `close` of 0 drops its own
 * clause rather than saying "0 more". */
export const edge_line = (edge) => {
	if (!edge || edge.in == null) return "Can't tell what's close yet."
	const close = edge.close ?? 0
	return close > 0
		? `${count_word(edge.in)} in, ${count_word(close)} more look close.`
		: `${count_word(edge.in)} in.`
}

/**
 * What a clock costs, over the question as it stands — item 2's cost
 * line, and it has to be readable **before** a person picks one, because
 * "I don't know when this is from" used to become a silent "no".
 * `undated` is the counts door's own `{taken, created, mtime}`; `null`
 * (nothing could be resolved) says so rather than showing a zero.
 */
export const undated_line = (undated, clock = "taken") => {
	if (!undated) return ""
	const n = undated[clock] ?? 0
	if (!n) return ""
	return `${count_word(n)} with no ${CLOCK_WORD[clock] ?? clock} date`
}

/**
 * The counts door's own honesty: `complete: false` means something in
 * the answer is a `null` — "I couldn't ask", never "nothing" — and
 * `reason` is the sentence to say. Empty when the whole rail is real.
 */
export const counts_gap = (counts) =>
	counts && counts.complete === false
		? (counts.reason ?? "Some of this needs the librarian, and it isn't answering.")
		: ""

/**
 * What one chip's number says, given the rest of the question. A chosen
 * chip shows its own share of the answer; an unchosen one in a dimension
 * that is a *choice* shows what tapping it would **add**, with a `+` —
 * same-dimension chips widen, and a bare number there would read as a
 * narrowing and lie (`CandidateCount.add`, item 6).
 *
 * `null` is "couldn't ask" and never `0`: `n: null` is the caller's cue
 * to say so instead of drawing a number.
 */
export const chip_number = ({ count, add }, { chosen = false, widens = false } = {}) => {
	if (chosen) return { n: count ?? null, plus: false }
	if (!widens) return { n: count ?? null, plus: false }
	return { n: add ?? null, plus: true }
}

/**
 * The three detents differenced into what each one *adds*, off three
 * candidates of the same filter priced at `certain`/`likely`/`maybe`.
 * The counts come back cumulative (a lower floor can only ever hold
 * more), so `likely` and `maybe` read as `+N` — the same grammar the
 * pills speak. **Never the number behind them.**
 */
export const detent_row = (cumulative = []) => {
	const at = (i) => (cumulative[i] == null ? null : Number(cumulative[i]))
	const [certain, likely, maybe] = [at(0), at(1), at(2)]
	const diff = (a, b) => (a == null || b == null ? null : Math.max(0, a - b))
	return [
		{ name: "certain", n: certain, plus: false },
		{ name: "likely", n: diff(likely, certain), plus: true },
		{ name: "maybe", n: diff(maybe, likely), plus: true },
	]
}

/** A fence refusal's own sentence, as given — never translated into a
 * dialog (`docs/kurji.md`'s brief: "show that sentence as it is given").
 * `fetchE` rejects with `"<status> <body>"`; this drops the leading code,
 * the one thing about the wire that isn't the sentence itself. Covers the
 * rare "the view itself is gone" rejection — the ordinary per-id refusal
 * comes back as a 200, see `fence_refusals` below. */
export const refusal_sentence = (err) => String(err ?? "").replace(/^\d{3}\s*/, "")

/**
 * `POST /kurji/views/{id}/fence`'s answer is always 200 for a live view —
 * a drop-in that can't be made true is one entry in `refused`, never a
 * thrown error (`slepau/kurji/src/views.rs`'s `views_fence`: "refuses one
 * sentence at a time, never a silent no-op"). This is that sentence,
 * ready for a notification, one per refused id.
 */
export const fence_refusals = (result) => (result?.refused ?? []).map((r) => r.why)

/**
 * A view's fence laid over a swept id list (`docs/room.md` §1 — the
 * room's local answer must carry the fence the server's would):
 * `fence.in` unions — only ids the snap actually owns; a fence can name
 * a record that's gone — and a union that really added something
 * re-sorts the merged list by the engine's own newest key (`created`
 * desc, id-asc tie), so a fenced-in record lands where its date says,
 * not at the end. `fence.out` subtracts last, so out beats in. No
 * fence, no snap, or nothing to lay → `ids` unchanged — a `closest`
 * order survives an out-only fence untouched. Pure.
 */
export const apply_fence = (ids, fence, snap) => {
	if (!ids || !snap?.facts || !fence) return ids
	let merged = ids
	const owned = (fence.in ?? []).filter((id) => snap.facts.has(id))
	if (owned.length) {
		const seen = new Set(ids)
		const added = owned.filter((id) => !seen.has(id))
		if (added.length) {
			const key = (id) => snap.facts.get(id)?.created ?? 0
			merged = [...ids, ...added].sort(
				(a, b) => key(b) - key(a) || (a < b ? -1 : a > b ? 1 : 0),
			)
		}
	}
	const out = new Set(fence.out ?? [])
	return out.size ? merged.filter((id) => !out.has(id)) : merged
}

// ── the debounce every stacking filter needs ──────────────────────────────

/**
 * The `store.js` coalescing idiom (`VIEWS_COALESCE_MS`/`maybe_request_views`),
 * generalized: lead with the first call, fold a burst into one trailing
 * call. A keystroke must not become a request (the brief's own words) —
 * every filter edit runs through one of these before it reaches the wire.
 */
export const debounce_trailing = (fn, ms) => {
	let timer
	let pending
	const wrapped = (...args) => {
		if (timer) {
			pending = args
			return
		}
		fn(...args)
		timer = setTimeout(() => {
			timer = undefined
			if (pending) {
				const next = pending
				pending = undefined
				wrapped(...next)
			}
		}, ms)
	}
	wrapped.cancel = () => {
		clearTimeout(timer)
		timer = undefined
		pending = undefined
	}
	return wrapped
}

// ── rendering a built view — the grid's grouping ──────────────────────────

/** `layout.shape` groups its members for section headers; `flat` (and any
 * shape this module doesn't otherwise section) just lists them. Mirrors
 * `All.svelte`'s own timeline grouping (`make_t_items`), off `taken.ts` —
 * a view can hold undated members the timeline never shows, so those land
 * in one "Undated" tail instead of being dropped. */
export const by_date_sections = (medias = []) => {
	const out = []
	let last_month
	const dated = medias.filter((m) => m?.taken?.ts)
	const undated = medias.filter((m) => !m?.taken?.ts)
	for (const media of dated) {
		const month = new Date(media.taken.ts * 1000).toLocaleDateString(undefined, {
			month: "long",
			year: "numeric",
		})
		if (month !== last_month) {
			out.push({ key: `m:${month}`, month })
			last_month = month
		}
		out.push({ key: media.id, media })
	}
	if (undated.length) {
		out.push({ key: "m:undated", month: "Undated" })
		for (const media of undated) out.push({ key: media.id, media })
	}
	return out
}

export const flat_sections = (medias = []) => medias.map((media) => ({ key: media.id, media }))

/** Which sectioning a layout wants — the view page's one branch. */
export const sections_of = (layout, medias) =>
	shape_of(layout) === "by-date" ? by_date_sections(medias) : flat_sections(medias)

// ── the doors (`CONTRACT-views.md`) ───────────────────────────────────────

export const list_views = async () => {
	const { fetchE } = await net()
	return fetchE("/kurji/views").then((v) => v.json())
}
/**
 * `GET /kurji/views/{id}[?count=0]` — the record, and by default its
 * resolved count and first page of members. `{ count: false }` is the
 * escape for a caller that only wants the record back: resolving means
 * walking the corpus and, for a meaning membership, a lanli round trip,
 * and the builder reads its numbers off the counts door instead.
 */
export const get_view = async (id, { count = true } = {}) => {
	const { fetchE } = await net()
	return fetchE(`/kurji/views/${id}`, { query: count ? {} : { count: "0" } }).then((v) =>
		v.json(),
	)
}

export const create_view = async ({ name, membership, layout, order }) => {
	const { fetchJson } = await net()
	return fetchJson("/kurji/views", {
		body: { name, membership, layout, ...(order ? { order } : {}) },
	}).then((v) => v.json())
}

export const patch_view = async (id, patch) => {
	const { fetchJson } = await net()
	return fetchJson(`/kurji/views/${id}`, { method: "PATCH", body: patch }).then((v) => v.json())
}

export const delete_view = async (id) => {
	const { fetchE } = await net()
	return fetchE(`/kurji/views/${id}`, { method: "DELETE" })
}

/**
 * `POST /kurji/views/{id}/fence` `{in?: [id], out?: [id]}` — the two
 * verbs, always available (`CONTRACT-views.md`, "The fence, precisely").
 * Landing from agent C1 the same wave this was built; the shape here is
 * the ratified contract's, not yet read off the running door.
 */
export const fence_view = async (id, { in: in_ids, out: out_ids } = {}) => {
	const { fetchJson } = await net()
	return fetchJson(`/kurji/views/${id}/fence`, {
		body: { ...(in_ids?.length ? { in: in_ids } : {}), ...(out_ids?.length ? { out: out_ids } : {}) },
	}).then((v) => v.json())
}

/**
 * `GET /kurji/views/{id}/edge` — the near-misses, for the builder alone
 * (`docs/kurji.md`: "there is no separate review room"). Same shape as
 * `fence_view` above: ratified, not yet confirmed against a running door.
 */
export const edge_of = async (id) => {
	const { fetchE } = await net()
	return fetchE(`/kurji/views/${id}/edge`).then((v) => v.json())
}

/** At most this many chips one counts request may price — the door's own
 * `MAX_CANDIDATES` (`slepau/kurji/src/views.rs`). A rail is sixty. */
export const MAX_CANDIDATES = 256

/** At most this many records one `ids_for` may name — the door's own
 * `MAX_CANDIDATE_IDS` (`slepau/kurji/src/db/views.rs`), past which it is
 * a `400`. A page is ninety-six. */
export const MAX_IDS_FOR = 1000

/**
 * `POST /kurji/views/counts` — **the door the whole feel depends on**
 * (item 6). One request, one pass: every candidate filter's count *given
 * the rest of the question*, the `add` it would bring, what each clock
 * costs, and the When strip's shape.
 *
 * It reads and never writes — the builder it replaced PATCHed the real
 * view once per candidate, eight spine writes to read seven counts, which
 * is why a rail of sixty chips was never going to work. `quiet` because
 * a POST that is really a read must not put a notification in anyone's
 * face when it can't be answered; the rail says so itself.
 *
 * `counts` comes back **in request order, index for index** — that, and
 * not a match on the echoed filter, is how a caller reads it back: the
 * server writes absent fields out of a filter, so what it echoes is not
 * byte-for-byte what was sent.
 */
export const view_counts = async ({ membership, candidates, buckets, ids_for }) => {
	const { fetchJson } = await net()
	return fetchJson("/kurji/views/counts", {
		quiet: true,
		body: {
			membership,
			candidates: (candidates ?? []).slice(0, MAX_CANDIDATES),
			...(buckets ? { buckets } : {}),
			...(ids_for
				? { ids_for: { filter: ids_for.filter, of: (ids_for.of ?? []).slice(0, MAX_IDS_FOR) } }
				: {}),
		},
	}).then((v) => v.json())
}

/**
 * **What a chip would paint** (item 7's first half). `ids_for` names one
 * candidate and the records the grid is holding; the answer's `ids` is
 * exactly what that chip's `count` counts, collected in the same pass as
 * the number, so a paint can never disagree with its own pill.
 *
 * Three rules, all of them the difference between a lens and a lie:
 *
 * - **`null` is "couldn't ask"**, and the caller paints *nothing* — an
 *   empty set drawn as a paint reads as "none of these", which is a
 *   different claim.
 * - **Paint from `ids`, never `add`.** With `of` set to the page, `add`
 *   is empty by construction: what a chip would *add* is off that page,
 *   always.
 * - **Match the row by its filter, never by index.** A candidate that
 *   wasn't in `candidates` is priced anyway and its row is *appended*,
 *   so `counts` can be one longer than the rail.
 */
export const ids_painted = (counts, filter) => {
	const row = counts?.ids
	if (!row || !same_filter(row.filter, filter)) return undefined
	return Array.isArray(row.ids) ? new Set(row.ids) : undefined
}

/**
 * `GET /lanli/vocabulary` — the corpus's own label/person/event words,
 * each with a whole-corpus count: `[{filter: {type, value}, count}]`.
 * The rail's *offer*; what each one is worth given the rest of the
 * question comes from the counts door. Absent or failing means today's
 * strips stand alone, never an error in a composer's face.
 */
export const vocabulary = async () => {
	const { fetchE } = await net()
	return fetchE("/lanli/vocabulary", { quiet: true })
		.then((v) => v.json())
		.then((rows) => (Array.isArray(rows) ? rows : []))
		.catch(() => [])
}

/**
 * `GET /lanli/devices` — every machine whose tree this person owns any
 * of. "All my downloads from every machine" needs the machines named,
 * and `hosts/<machine>/…` is what the tree already keys everything by
 * (item 3). Silence on a box with no librarian.
 */
export const machines = async () => {
	const { fetchE } = await net()
	return fetchE("/lanli/devices", { quiet: true })
		.then((v) => v.json())
		.then((rows) =>
			(Array.isArray(rows) ? rows : []).map((r) => r?.machine).filter(Boolean),
		)
		.catch(() => [])
}
