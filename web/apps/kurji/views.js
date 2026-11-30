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
 *
 * **One read of a filter** (2026-09-23): `FILTER_KINDS` is the per-kind
 * table and `read_filter` is the one door — the grammar's own fields, how
 * a payload normalizes, which part of the snapshot judges it, whether a
 * `/kurji/members` ask is owed — and every key (`filter_key` for a chip,
 * `filter_sig` for the question) and every cache rides it. A kind or a
 * word this build can't read is unreadable, with the box's own sentence
 * (`UNREADABLE_LINE`), never false and never vacuously true.
 */
// The network layer, loaded only when a door is actually called: this
// module runs under plain `node --test` too (`albums.js`'s own precedent),
// where the `@utils` alias doesn't resolve.
const net = () => import("@utils/network")

export const VIEWS_PATH = "/views"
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

// ── the room's own view — the listing's `root` ────────────────────────────

/**
 * Every owner's list carries **exactly one** view with `root: true`
 * (`slepau/kurji/src/db/views.rs`'s `View::root`, minted on the next
 * views ask for every owner — `docs/room.md` §1). It is `library` at
 * birth (blank membership, flat, newest), the person may rename and
 * narrow it like any other, and the door refuses to delete it
 * (`HOME_VIEW_STAYS`). **The marker is the only identifier.**
 *
 * Not the name: names are not unique (`View::create_view` only trims), so
 * a person's own view may be called `library` too. Not `created` either:
 * a tie is possible. Anything that reads a listing into "the home view"
 * reads this.
 */
export const is_home = (view) => view?.root === true

/** The home view of a listing, or `undefined` — a listing that hasn't
 * arrived, and one that hasn't got a home view, both answer
 * `undefined`. The caller **re-asks** (`needs_home`); nothing promotes a
 * view and nothing invents one. */
export const home_of = (list) => (Array.isArray(list) ? list.find(is_home) : undefined)

/** A listing from a box that hasn't minted the home view yet. The
 * contract promises exactly one, so this is "ask again" — never "use the
 * first view", never "call it the home view". An absent listing (nothing
 * has answered) is *not* this: there is nothing yet to re-ask about. */
export const needs_home = (list) => Array.isArray(list) && !list.some(is_home)

/**
 * The tab row's own split: the home view first, every other view after it
 * in the server's own `created` order, and the home view **never in
 * both** — a row drawn as "home, then every view by name" would show it
 * twice, once where it is pinned and once wherever `created` put it (the
 * home view is the newest on a migrated box, so last). Same seam the
 * shelf uses to keep the home card's delete control off it.
 *
 * `{home, rest}` — `home` is `undefined` for a listing that hasn't got
 * one (`needs_home` is then the caller's business, not this one's). Pure,
 * so `views.test.js` holds the row's shape without a DOM.
 */
export const pin_home = (list) => {
	const rows = Array.isArray(list) ? list : []
	const home = rows.find(is_home)
	return { home, rest: home ? rows.filter((v) => v !== home) : rows }
}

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

/** The three floors, `Detent::floor`'s own numbers
 * (`slepau/kurji/src/db/views.rs:871`) — **one table**, because the sweep's
 * clauses (`engine.js`), the chips' hover (`rail.js`), and the section
 * header below all cut the same scores at the same place. The membership
 * parity corpus pins them by behaviour: `label_default_floor_is_likely`,
 * `label_floor_certain` and `label_floor_maybe` each put records exactly on
 * a floor and just under it (`config/view_membership_vectors.json`), and
 * `slepau/kurji/src/db/parity.rs` runs the same cases against
 * `Detent::floor` — so a change here is red in both languages. */
export const FLOORS = { certain: 0.8, likely: 0.6, maybe: 0.01 }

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

/** The four words a When strip owns. Everything else in a date range's
 * `value` belongs to whoever wrote it — a newer box's key, which an edit
 * here hands on rather than taking with it (`make_filter`'s rule). */
const DATE_KEYS = ["from", "to", "within", "clock"]

/** What a value carries that this build doesn't own — the keys a newer box
 * put in a filter, which no edit has any business dropping. */
const unowned = (value) => {
	if (!value || typeof value !== "object" || Array.isArray(value)) return {}
	return Object.fromEntries(
		Object.entries(value).filter(([k, v]) => !DATE_KEYS.includes(k) && v !== undefined),
	)
}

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
		// A key this build doesn't know rides through untouched: a newer
		// box's word inside a filter *this* one can read is theirs to keep
		// (`slepau/kurji/src/db/views.rs`'s forward-compat rule, one level
		// in), and an edit here — the When strip rebuilds the value through
		// this function — must not be what flattens it. The known keys are
		// then set the same way they always were: present when set, absent
		// when not, never an explicit `null` the server would never write.
		const v = unowned(value)
		for (const k of DATE_KEYS)
			if (value?.[k] != null) v[k] = value[k]
			else delete v[k]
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

/** The cosine a `near` clause cuts at, by seed kind, when the filter names
 * no threshold — lanli's own defaults, pinned here so the bar's handle and
 * the engine's local cut land where the door would (`near.rs:436`'s
 * `Near::cut`, `NEAR_WORD` 0.10 and `NEAR_LIKE` 0.55), and pinned to the
 * membership parity corpus's own `near_cuts` table by
 * `config/view_membership_vectors.json`'s near cases. */
export const NEAR_CUT = { word: 0.1, item: 0.55, place: 0.55 }

/** The cut a `near` filter actually answers at: the number the person
 * dragged, or the seed kind's own — never a detent, because a cosine is
 * a distance and the three detent words are confidences (`docs/kurji.md`,
 * item 10's second lesson). */
export const near_cut = (f) => {
	if (f?.type !== "near") return undefined
	const t = f?.value?.threshold
	if (t != null) return Number(t)
	return NEAR_CUT[f?.value?.seed?.type] ?? NEAR_CUT.word
}

/** A `near` clause for one typed word — the correlation bar's filter
 * (`docs/room.md` §4). Bare (no `threshold`) is the seed's own cut, which
 * is the field a dragged cut rides: `Filter::Near { threshold }` is
 * already on the view wire (`kurji/db/views.rs`), so a saved view
 * remembers the cut with no new field. */
export const near_word = (word) =>
	make_filter("near", { seed: { type: "word", value: String(word ?? "") } })

/** The same `near` clause at another cut. The seed kind's own default
 * writes the bare clause back, `with_min`'s habit — a filter at today's
 * default is the wire it always was. */
export const with_near_cut = (f, cut) => {
	if (f?.type !== "near") return f
	const seed = f.value?.seed ?? {}
	const bare = { seed }
	return make_filter(
		"near",
		Number(cut) === (NEAR_CUT[seed.type] ?? NEAR_CUT.word) ? bare : { ...bare, threshold: Number(cut) },
	)
}

/** Whether a filter is a word the question is *about* — the librarian's
 * own words (`text`) or the correlation bar (`near` with a word seed).
 * The Words strip's ask row holds both; `filter_key` keeps them apart. */
export const is_word_filter = (f) =>
	f?.type === "text" || (f?.type === "near" && f.value?.seed?.type === "word")

/** The word such a filter carries, whichever side it is on. `""` for
 * anything else — a `near` item seed is not a word. */
export const word_of = (f) =>
	f?.type === "text"
		? filter_name(f)
		: f?.type === "near" && f.value?.seed?.type === "word"
			? String(f.value.seed.value ?? "")
			: ""

// ── one read of a filter — the table every key, cache and judge rides ────
//
// A filter arrives in several spellings (`docs/kurji.md`'s wire: a bare
// word or `{name, min}`, absent keys or empty ones, a bool or the string
// it was typed as), and every consumer used to read it its own way: the
// chip key, the question key, the `/kurji/members` cache and the engine's
// judgement each decoded the payload by hand. Two spellings of one
// question got two keys, and — worse — two questions got one: a `near`
// word seed carrying `x:y` and a seed kind named `word:x` carrying `y`
// both keyed `near:word:x:y`.
//
// The read is therefore **one door** and **one table** (`read_filter`,
// `FILTER_KINDS`): one row per kind the wire carries
// (`slepau/kurji/src/db/views.rs`'s `Filter`), naming its fields, how the
// payload normalizes, which part of the snapshot judges it, whether it
// needs a `/kurji/members` ask, and whether it is a chip's *identity*
// (the detent aside) or the question's (the detent included). A kind or a
// word this build can't read is **unreadable, never false and never
// vacuously true** — the box's own refusal sentence, so the room can say
// the same thing the door would (`docs/room.md` §3).

/** The box's own sentence for a clause this build can't read — a newer
 * Talebox's kind, window, clock, seed, detent, or a payload in a shape the
 * wire never had. `slepau/kurji/src/db/views.rs`'s `Filter::unreadable`
 * says it verbatim when `resolve_membership` refuses the view, and the
 * room may never answer a question the box refused (`docs/room.md` §3). */
export const UNREADABLE_LINE =
	"Part of this view was written by a newer Talebox — I can't read it from here."

/** What one row of the table answers: the canonical payload, or the one
 * sentence of a clause nobody here can read. */
const known = (value) => ({ value })
const unknown = () => ({ unreadable: UNREADABLE_LINE })

/** One word field, read the way the box's own decode reads it: a word is
 * a JSON string and nothing else. A `5`, a `true` or an object is not the
 * word `"5"` — `Filter::Batch(String)`, `Filter::Machine(String)`, a
 * `KindFacet` or an `Arrived` all fail the whole clause into
 * `Filter::Unknown` — so it is unreadable here too, never a coerced word
 * (`slepau/kurji/src/db/views.rs`'s `FilterWire`). A missing word stays
 * missing, so an absent name can never key like the empty one it would
 * print as. */
const word_field = (v) => (typeof v === "string" ? v : null)

/** One date bound: the wire is a non-negative integer or absent. A `""`,
 * a float or a negative number is not `0` — it is a shape this build
 * can't read, and silently flooring it would answer a question nobody
 * asked. */
const bound = (v) => {
	if (v == null) return known(null)
	return typeof v === "number" && Number.isInteger(v) && v >= 0 ? known(v) : unknown()
}

/** A scored payload: the bare word (untuned) or `{name, min}` — the two
 * shapes `Scored`'s own reader takes, and nothing else. The word is a JSON
 * string: a `5` is not the word `"5"`, and a payload with no `name` at all
 * is not the empty word — the box fails both into `Filter::Unknown`, so
 * this side refuses them rather than inventing a word nobody named
 * (`slepau/kurji/src/db/views.rs`'s `ScoredWire`). Absent means `likely` —
 * what the index does when nobody has tuned anything — and a detent word
 * this build doesn't know is unreadable, never a quiet fall back to the
 * default (`Detent::Unknown`). */
const scored = (v) => {
	if (v == null) return unknown()
	if (typeof v === "string") return known({ name: v, min: "likely" })
	if (typeof v !== "object" || Array.isArray(v)) return unknown()
	const min = v.min ?? null
	if (min != null && !DETENTS.includes(min)) return unknown()
	if (typeof v.name !== "string") return unknown()
	return known({ name: v.name, min: min ?? "likely" })
}

/** [`scored`] whose word is one of a fixed set. A shelf is a facet this
 * build speaks (`ShelfFacet`) rather than a free word: a shelf a newer
 * box wrote is unreadable — the box refuses the whole view
 * (`Filter::unreadable`) and this side may not answer a number for it,
 * least of all in `none_of`, where "false" reads as "everything". */
const scored_facet = (v, words) => {
	const read = scored(v)
	if (read.unreadable) return read
	return words.includes(read.value.name) ? read : unknown()
}

/** A date range: `{from, to, within, clock}`, every key decided once —
 * `{}` is "any date at all" on the taken clock, an empty `to` or `clock`
 * is unreadable, and the two can never share a key again. A `null` value
 * (or the key absent) is not `{}`: the box's adjacent tag has no content
 * to read there, so it refuses the clause — never a silent everything. */
const date_range = (v) => {
	if (v == null) return unknown()
	if (typeof v !== "object" || Array.isArray(v)) return unknown()
	const from = bound(v.from)
	if (from.unreadable) return from
	const to = bound(v.to)
	if (to.unreadable) return to
	const within = v.within ?? null
	if (within != null && !WINDOWS.some(([, w]) => w === within)) return unknown()
	const clock = v.clock ?? null
	if (clock != null && !CLOCKS.some((c) => c.key === clock)) return unknown()
	return known({ from: from.value, to: to.value, within, clock: clock ?? "taken" })
}

/** The proquint alphabet (`proquint-rs`'s `UINT2CONSONANT`/`UINT2VOWEL`,
 * the crate `common/src/proquint.rs` wraps): four bits a consonant, two a
 * vowel, and `_`/`-` carrying nothing. */
const QUINT_CONSONANTS = "bdfghjklmnprstvz"
const QUINT_VOWELS = "aiou"

/** One 16-bit word in the crate's own `u16::to_quint` spelling —
 * consonant, vowel, consonant, vowel, consonant, high bits first. */
const quint16 = (n) =>
	QUINT_CONSONANTS[(n >> 12) & 0xf] +
	QUINT_VOWELS[(n >> 10) & 0x3] +
	QUINT_CONSONANTS[(n >> 6) & 0xf] +
	QUINT_VOWELS[(n >> 4) & 0x3] +
	QUINT_CONSONANTS[n & 0xf]

/** The id an item seed names, in the box's own spelling, or `null` for a
 * value the box's own decode cannot read.
 *
 * `SeedWire::Item` is a `MediaId` — `common/src/proquint.rs`'s
 * `Proquint<u64>` — and its `Deserialize` is `proquint-rs`'s
 * `u64::from_quint` (`impl_from_quint!(64, 23)`), **the rule and not a
 * regex**: exactly 23 characters, every one a consonant, a vowel or a
 * `_`/`-` separator, and the bits they carry summing to exactly 64 (four
 * bits a consonant, two a vowel; a separator carries none). The writer is
 * stricter than the reader — `u64::to_quint` always emits
 * `xxxxx_xxxxx_xxxxx_xxxxx` — so a spelling the parser *does* read
 * (hyphens, separators moved out of the writer's places) is still the same
 * record, and this returns the canonical spelling the box itself would
 * write back, never a second question about one id. A value the parser
 * refuses is `Seed::Unknown` on the box — unreadable, `Filter::unreadable`'s
 * sentence — never a string to carry to a door. */
export const proquint64 = (value) => {
	if (typeof value !== "string" || value.length !== 23) return null
	let bits = 0n
	let width = 0
	for (const ch of value) {
		const c = QUINT_CONSONANTS.indexOf(ch)
		if (c >= 0) {
			bits = (bits << 4n) | BigInt(c)
			width += 4
			continue
		}
		const v = QUINT_VOWELS.indexOf(ch)
		if (v >= 0) {
			bits = (bits << 2n) | BigInt(v)
			width += 2
			continue
		}
		if (ch !== "_" && ch !== "-") return null
	}
	if (width !== 64) return null
	return [48n, 32n, 16n, 0n].map((at) => quint16(Number((bits >> at) & 0xffffn))).join("_")
}

/** A `near` clause: a seed this build knows (`word`, `item`, `place` —
 * anything else is a newer box's) and the optional cut. The seed's own
 * value is a word, an id or a path, and the box's own decode wants it as
 * a JSON string (`SeedWire`); a `5` is not the word, id or path `"5"`, so
 * it is unreadable here too, never a coerced one. An item's string is
 * further a proquint the box's own decode parses: a value it can't read
 * never became `Seed::Item` on the box — it lands in `Seed::Unknown`, the
 * same unreadable seed kind a newer box's `type` lands in — so this side
 * may not carry it off to lanli, and the spellings the parser *does* read
 * read as the one id they name ([`proquint64`]). */
const near = (v) => {
	if (v == null || typeof v !== "object" || Array.isArray(v)) return unknown()
	const seed = v.seed
	if (seed == null || typeof seed !== "object" || Array.isArray(seed)) return unknown()
	if (!NEAR_SEEDS.includes(seed.type)) return unknown()
	if (typeof seed.value !== "string") return unknown()
	const threshold = v.threshold ?? null
	if (threshold != null && !(typeof threshold === "number" && Number.isFinite(threshold)))
		return unknown()
	const value = seed.type === "item" ? proquint64(seed.value) : seed.value
	if (value == null) return unknown()
	return known({ seed: { type: seed.type, value }, threshold })
}

/** The seed kinds a `near` clause can carry (`near.rs`'s `Seed`). */
export const NEAR_SEEDS = ["word", "item", "place"]

/** A path read the way the box's own walk reads it —
 * `resolve_tree_path` splits on `/` and drops the empty segments, so
 * `"/hosts/x"` and `"hosts//x"` are the path `hosts/x`: the same folder,
 * named once. One reader, so the union, the subtraction, the machine
 * clause and the walk all compare the same word; a path whose segments
 * are all empty names the tree's own root instead, which is *every*
 * record the tree names, and the caller refuses it rather than answering
 * that. */
export const canon_folder = (p) => String(p ?? "").split("/").filter(Boolean).join("/")

/**
 * The per-kind table — **one row per filter kind the wire carries**, in
 * the wire's own order, and the one place the membership parity corpus
 * (`config/view_membership_vectors.json`, run by
 * `slepau/kurji/src/db/parity.rs` and `parity.test.js`) is written
 * against — the one read of a filter, on this side.
 *
 * Each row:
 *
 * - `type` — the wire's `type` tag, verbatim;
 * - `fields` — the payload fields the *question* keys, in their own order
 *   (`filter_sig`); a filter's question is what the engine judges, detent
 *   and cut included;
 * - `key_fields` — the subset that names the *chip* (`filter_key`): a
 *   tuned chip is the chip that was tapped, never a second one;
 * - `normalize(value)` — the canonical payload, or `{unreadable}`;
 * - `judges` — which part of the snapshot answers it: `facts` (the
 *   record's own row), `marks` (the librarian's own scores), `ask` (the
 *   `/kurji/members` set), `tree` (`facts/places`);
 * - `needs_ask` — whether a `/kurji/members` ask has to land before it
 *   can be judged (the settling dimension `snapshot.js`'s `need_sets`
 *   feeds).
 */
export const FILTER_KINDS = [
	{
		type: "kind",
		fields: ["value"],
		key_fields: ["value"],
		normalize: (v) => {
			const w = word_field(v)
			return w != null && KIND_FACETS.includes(w) ? known(w) : unknown()
		},
		judges: "facts",
		needs_ask: false,
	},
	{
		type: "date_range",
		fields: ["from", "to", "within", "clock"],
		key_fields: ["from", "to", "within", "clock"],
		normalize: date_range,
		// The record's own row answers `taken` and `created`; only the
		// `mtime` clock reads the tree, and the engine settles it there.
		judges: "facts",
		needs_ask: false,
	},
	{
		type: "arrival",
		fields: ["value"],
		key_fields: ["value"],
		normalize: (v) => {
			const w = word_field(v)
			return w != null && ARRIVALS.includes(w) ? known(w) : unknown()
		},
		judges: "facts",
		needs_ask: false,
	},
	{
		type: "batch",
		fields: ["value"],
		key_fields: ["value"],
		normalize: (v) => {
			const w = word_field(v)
			return w == null ? unknown() : known(w)
		},
		judges: "facts",
		needs_ask: false,
	},
	{ type: "label", fields: ["name", "min"], key_fields: ["name"], normalize: scored, judges: "marks", needs_ask: false },
	{ type: "person", fields: ["name", "min"], key_fields: ["name"], normalize: scored, judges: "marks", needs_ask: false },
	{ type: "event", fields: ["name", "min"], key_fields: ["name"], normalize: scored, judges: "marks", needs_ask: false },
	{ type: "text", fields: ["name", "min"], key_fields: ["name"], normalize: scored, judges: "ask", needs_ask: true },
	{ type: "shelf", fields: ["name", "min"], key_fields: ["name"], normalize: (v) => scored_facet(v, SHELF_FACETS), judges: "marks", needs_ask: false },
	{
		type: "machine",
		fields: ["value"],
		key_fields: ["value"],
		// `hosts/<machine>/` names a machine, and the box builds exactly
		// that path and walks it through `resolve_tree_path` — which drops
		// the empty segments — so `"//anna"`, `"/anna"` and `"anna/"`
		// are the machine `anna`, while a value with a real segment after
		// it (`"anna//Pictures"`) names the folder under it. The value is
		// read the same way here ([`canon_folder`]) and the engine
		// compares the canonical path, never the spelling. A value whose
		// segments are *all* empty — `""`, `"//"` — names the whole
		// `hosts/` root (`folder_members("hosts/")`), which is *every*
		// machine, never none. Both sides refuse that clause rather than
		// answer everything or nothing.
		normalize: (v) => {
			const w = word_field(v)
			if (w == null) return unknown()
			const m = canon_folder(w)
			return m === "" ? unknown() : known(m)
		},
		judges: "tree",
		needs_ask: false,
	},
	{
		type: "counted",
		fields: ["value"],
		key_fields: ["value"],
		// One bool, two faces: the wire is `Filter::Counted(bool)`, and
		// nothing else. A `"false"` typed as a string — or a `0`/`1`, or a
		// missing face — is a shape the box's own decode refuses (it lands
		// whole in `Filter::Unknown`), so this side may not read it as the
		// on face `!!` would print, least of all in `none_of`, where a
		// confident clause excludes. It keys by the spelling it literally
		// has, so the `"false"` vs `false` collision stays fixed.
		normalize: (v) => (typeof v === "boolean" ? known(v) : unknown()),
		judges: "facts",
		needs_ask: false,
	},
	{ type: "near", fields: ["seed", "threshold"], key_fields: ["seed"], normalize: near, judges: "ask", needs_ask: true },
]

/** The table by its own type tag — how a type is decided. */
export const FILTER_KIND = Object.fromEntries(FILTER_KINDS.map((r) => [r.type, r]))

/** A filter's canonical JSON, keys sorted so two spellings of one object
 * are one key — the encoding under `filter_key`/`filter_sig`. */
const canon_json = (v) => {
	if (Array.isArray(v)) return `[${v.map(canon_json).join(",")}]`
	if (v && typeof v === "object")
		return `{${Object.keys(v)
			.sort()
			.map((k) => `${JSON.stringify(k)}:${canon_json(v[k])}`)
			.join(",")}}`
	return JSON.stringify(v ?? null)
}

/**
 * One filter, read once: `{type, value}` in canonical form, or
 * `{unreadable}` — the box's own sentence for a kind, a word, a window, a
 * clock, a seed or a detent this build doesn't speak. **Never a throw**: a
 * null filter, a string where an object belongs, a group that isn't a
 * list — all of it is a read, and this is where the shape is decided
 * (`docs/room.md` §3). Pure. */
export const read_filter = (f) => {
	const type = f?.type
	if (typeof type !== "string") return { type: null, unreadable: UNREADABLE_LINE }
	const row = FILTER_KIND[type]
	if (!row) return { type, unreadable: UNREADABLE_LINE }
	const value = row.normalize(f?.value)
	return value.unreadable ? { type, unreadable: value.unreadable } : { type: row.type, value: value.value }
}

/** The canonical filter, or `null` when it can't be read. */
export const normalize_filter = (f) => {
	const read = read_filter(f)
	return read.unreadable ? null : read
}

/** Why this filter can't be answered, or `null` when it can — the one
 * place a surface reaches for the box's sentence. */
export const filter_unreadable = (f) => read_filter(f).unreadable ?? null

/** The canonical JSON under one key — `fields` picked off the canonical
 * payload, in the row's own order. */
const encode = (read, fields) => {
	const v = read.value ?? null
	const value =
		fields.length === 1 && fields[0] === "value"
			? v
			: Object.fromEntries(fields.map((field) => [field, v?.[field] ?? null]))
	return `${read.type}\u0000${canon_json({ type: read.type, value })}`
}

/**
 * A stable key for one filter — chip identity, `{#each}` keying, the
 * `/kurji/members` cache key and the "is this one already in the
 * question" test. The detent is **not** part of it (tuning a chip must
 * not move it out from under the finger that tuned it), and neither is a
 * `near` cut — the ask is one per word, the cut slides locally. Two
 * filters key alike exactly when they are the same chip; an unreadable
 * one keys by what it literally says, so no two questions ever share an
 * answer. */
export const filter_key = (f) => {
	const read = read_filter(f)
	if (read.unreadable) return `unreadable\u0000${canon_json(f ?? null)}`
	const row = FILTER_KIND[read.type]
	return encode(read, row.key_fields)
}

/** The question's own identity for one filter — every field the engine
 * reads, the detent and the cut included (`engine.js`'s `question_key`).
 * Two filters are one question exactly when this agrees. */
export const filter_sig = (f) => {
	const read = read_filter(f)
	if (read.unreadable) return `unreadable\u0000${canon_json(f ?? null)}`
	return encode(read, FILTER_KIND[read.type].fields)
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
 * the object itself is where `Label "[object Object]"` came from.
 *
 * A clause this build can't read has no words to print: `filter_name`
 * would coerce a `5` into the word `"5"` — `Batch "5"` for a batch
 * nobody named, a confident answer to a question the box refused — so the
 * label is the box's own sentence, never the coerced word. */
export const filter_label = (f) => {
	if (filter_unreadable(f)) return UNREADABLE_LINE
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
			// The read above canonicalises the spelling the box's own walk
			// drops empty segments from, so `"//anna"` is the machine
			// `anna`: the label says the machine the clause reads as, never
			// the spelling no writer in the tree produces.
			return `On ${read_filter(f).value}`
		// The counter chip (`docs/room.md` §5): a custody fact as one
		// choice, so the words are the counter's own — it narrows a
		// question, and it is never a listing.
		// A value that is neither face is a spelling the box refuses, and
		// the label may not invent the face `!!` would print for it.
		case "counted":
			if (f.value === true) return "On the counter"
			if (f.value === false) return "Off the counter"
			return UNREADABLE_LINE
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

/** One group, always a list: the wire holds three lists of filters
 * (`Membership`), and a shape that isn't one — a string where a group
 * belongs, an object where a list does — is an **empty group**, never a
 * crash and never a filter quietly skipped into a different meaning
 * (`docs/room.md` §3's guards). */
export const group_list = (membership, group) =>
	Array.isArray(membership?.[group]) ? membership[group] : []

/** One folder list, read: the paths the wire holds, and whether it held
 * anything of another shape. `Membership`'s two lists are `Vec<String>`
 * (`slepau/kurji/src/db/views.rs`): a `5` among them, or a list that
 * isn't a list at all, is not a shape the box could have decoded — the
 * whole view is kept verbatim and never served — so it is reported here,
 * never coerced into the `"5"` nobody named, and never read as no list at
 * all (`docs/room.md` §5). A path is read the way the box's own walk
 * reads it ([`canon_folder`]), so the spelling never decides the folder. */
export const read_folder_list = (membership, key = "folders") => {
	const present = !!membership && typeof membership === "object" && key in membership
	const raw = present ? membership[key] : []
	if (present && !Array.isArray(raw)) return { paths: [], unreadable: true }
	const list = Array.isArray(raw) ? raw : []
	return {
		paths: list.filter((p) => typeof p === "string").map(canon_folder).filter(Boolean),
		// A path that names no folder is not a path: `""` (or `"///"`) is
		// the tree's own root, and the box's walk would hold *every* record
		// the tree names — `resolve_tree_path` drops the empty segments.
		// That is the same "everything" the machine name that names no
		// machine refuses, so a membership that names nothing is refused
		// rather than answered everything or nothing.
		unreadable: list.some((p) => typeof p !== "string" || canon_folder(p) === ""),
	}
}

/** One folder list, always a list of strings the box could have written:
 * the tree paths a question unions (`folders`) or subtracts
 * (`folders_out`). A list the box wouldn't decode reads as no paths, with
 * its refusal beside them ([`read_folder_list`]); a path is never nothing
 * but slashes (`canon_folder`), and a shape that is no path at all is that
 * refusal rather than a coerced one. */
export const folder_list = (membership, key = "folders") =>
	read_folder_list(membership, key).paths

/** The membership as the room reads it: three groups and two folder
 * lists, each always a list. Filters are left whole — `read_filter` is
 * what decides whether one can be read at all — and a folder list the box
 * itself couldn't decode carries its refusal beside its paths
 * ([`read_folder_list`]): the whole view is refused, so the room settles
 * instead of answering the half of it that could be coerced. */
export const normalize_membership = (m) => {
	const folders = read_folder_list(m, "folders")
	const folders_out = read_folder_list(m, "folders_out")
	return {
		all_of: group_list(m, "all_of"),
		any_of: group_list(m, "any_of"),
		none_of: group_list(m, "none_of"),
		folders: folders.paths,
		folders_out: folders_out.paths,
		// The refusals ride through a second read: a membership already
		// normalized (the sweep reads one either way) must not lose the
		// box's word on the way back in.
		folders_unreadable: folders.unreadable ? UNREADABLE_LINE : (m?.folders_unreadable ?? null),
		folders_out_unreadable: folders_out.unreadable
			? UNREADABLE_LINE
			: (m?.folders_out_unreadable ?? null),
	}
}

/** One side of a fence, always a list of ids: a fence's `out`/`in` the
 * wire has, whatever shape it arrived in (`apply_fence`, the sweep's own
 * exclusion). `[]` for anything that isn't a list — an id set is not a
 * string to iterate character by character. */
export const fence_ids = (fence, side = "out") => (Array.isArray(fence?.[side]) ? fence[side] : [])

export const empty_membership = () => ({ all_of: [], any_of: [], none_of: [], folders: [] })

/** The totally-empty shape means "everything" (`docs/kurji.md`'s settled
 * rule) — the same test the server uses to tell "nothing said yet" from
 * "folders only" apart, so the builder can show the same honest label.
 * `folders_out` counts as said too: a question that subtracts a folder
 * is not showing everything (`docs/room.md` §5's subtractive twin) — and
 * a folder list the box refused is **not** nothing said either: an
 * unreadable inclusion includes and an unreadable subtraction subtracts
 * nothing, so the question may not wear everything's label. */
export const is_blank_membership = (m) =>
	!m?.folders_unreadable &&
	!m?.folders_out_unreadable &&
	!read_folder_list(m, "folders").unreadable &&
	!read_folder_list(m, "folders_out").unreadable &&
	GROUPS.every((g) => !group_list(m, g).length) &&
	!folder_list(m, "folders").length &&
	!folder_list(m, "folders_out").length

export const add_filter = (membership, group, filter) => ({
	...membership,
	[group]: [...group_list(membership, group), filter],
})

export const remove_filter = (membership, group, index) => ({
	...membership,
	[group]: group_list(membership, group).filter((_, i) => i !== index),
})

/** Every filter in a membership, all three groups, with where it sits —
 * `filters_of`'s shape, plus the address an edit needs. */
export const filters_of = (membership) =>
	GROUPS.flatMap((group) =>
		group_list(membership, group).map((filter, index) => ({ group, index, filter })),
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
	const any = group_list(membership, "any_of")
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
	const any = group_list(membership, "any_of")
	return any.length ? "all_of" : "any_of"
}

/** Which way this dimension's chips compose **once another is tapped** —
 * `any of` widens, `all of` narrows — in the grammar's own words, for a
 * strip's legend. `any_of` is one group owned by one dimension
 * (`docs/room.md` §3), so a second dimension's words can only ever AND;
 * without this the panel reads `music 1 of these` and a person finds out
 * which from an empty grid. `""` when the dimension holds no chip: there
 * is nothing to compose yet. */
export const composition_word = (membership, dimension) =>
	["all_of", "any_of"].some((g) =>
		group_list(membership, g).some((f) => dimension_of(f) === dimension),
	)
		? GROUP_WORD[group_for(membership, { type: dimension })]
		: ""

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
		next = { ...next, any_of: [...group_list(next, "any_of"), ...moving.map((m) => m.filter)] }
		return add_filter(next, "any_of", filter)
	}
	return add_filter(membership, group, filter)
}

/** Tune a chip that's already in the question, in place — same group,
 * same index, so nothing moves under the finger that tuned it. */
export const set_filter_min = (membership, filter, min) => {
	const at = find_filter(membership, filter)
	if (!at) return membership
	return swap_filter(membership, at, with_min(at.filter, min))
}

/** Swap the filter at an address for another, in place: same group, same
 * index. A mode change (`words` ⇄ the bar) changes the filter's *type*
 * and so its `filter_key`, which `set_filter_min`'s find-by-key cannot
 * follow — the address is the only stable name for it. */
export const swap_filter = (membership, at, filter) => {
	const list = [...(membership[at.group] ?? [])]
	list[at.index] = filter
	return { ...membership, [at.group]: list }
}

/** The one date filter a strips-shaped question carries, if any — the
 * When strip edits this and nothing else. */
export const date_filter_of = (membership) =>
	filters_of(membership).find(({ filter }) => filter?.type === "date_range")

/** Which clock the question is asking on. A date filter's own clock wins;
 * then the caller's `fallback` — the record's own `clock` field when
 * `Room`'s `question_of` reads a saved view (`docs/room.md` §3's clock is
 * part of the question), `taken` otherwise, which is exactly what every
 * date range meant before the field existed. */
export const clock_of = (membership, fallback = "taken") =>
	date_filter_of(membership)?.filter?.value?.clock ?? fallback

/**
 * The When strip's one edit: replace the date filter with this one, or
 * drop it when `value` is absent. Kept in place (same group, same index)
 * when there already was one, so a window change never reshuffles the
 * question.
 *
 * The caller hands the four words it owns (`from`/`to`/`within`/`clock`)
 * and the edit replaces exactly those — a key a newer box wrote in this
 * filter is nobody's to drop, and the chips hand a fresh `{within, clock}`
 * rather than the value they read.
 */
export const set_date_filter = (membership, value) => {
	const at = date_filter_of(membership)
	if (!value) return at ? remove_filter(membership, at.group, at.index) : membership
	const filter = make_filter("date_range", { ...unowned(at?.filter?.value), ...value })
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
	!path || folder_list(membership, "folders").includes(path)
		? membership
		: { ...membership, folders: [...folder_list(membership, "folders"), path] }

export const remove_folder = (membership, path) => ({
	...membership,
	folders: folder_list(membership, "folders").filter((p) => p !== path),
})

/** `folders`' subtractive twin (`docs/room.md` §5): a real tree path
 * whose records leave the view whatever else says they're in — the
 * resolve readout's × writes this. Same shape, same manners. */
export const add_folder_out = (membership, path) =>
	!path || folder_list(membership, "folders_out").includes(path)
		? membership
		: { ...membership, folders_out: [...folder_list(membership, "folders_out"), path] }

export const remove_folder_out = (membership, path) => ({
	...membership,
	folders_out: folder_list(membership, "folders_out").filter((p) => p !== path),
})

// ── layout — a spec, not a place ──────────────────────────────────────────

/**
 * Every layout on offer — and **only** what some surface really draws
 * (`docs/kurji.md`, "Two renderers, one spec"): the list surface
 * sections five of them here (`sections_of`), and `tree` is the sixth
 * because the grid draws it — `Room.svelte` hands it to `Field.svelte`,
 * which lays it out off `tree.js` into `TreeBox` — **and the mount draws
 * it as real directories** (item 5's mount half, 2026-09-25;
 * `dacru/src/kurji.rs`), off the same `paths` and the same rules, minus
 * the grid's own caps. `note` is the word the picker wears as a title,
 * `ORDERS`' own idiom: a shape that draws somewhere in particular has
 * to say where, or picking it looks like nothing happened — and a note
 * promising a rendering that doesn't happen is the same lie the other
 * way round. `tree`'s note says where it draws because a *list* still
 * can't draw it; it no longer promises less than the mount does.
 */
export const SHAPES = [
	{ value: "flat", label: "Flat", note: "one long list" },
	{ value: "by-date", label: "By date", note: "months, newest first" },
	{ value: "by-person", label: "By person", note: "one section per person named" },
	{ value: "by-kind", label: "By kind", note: "pictures, video, notes — eight kinds" },
	{ value: "group-by", label: "Group by a label", note: "has it, hasn't" },
	// Where these things live (item 5): the grid draws the boxes, and the
	// mount draws them as real directories — one spec, `tree.js`, both
	// renderers. A list still can't (that is why the note says where).
	{ value: "tree", label: "Tree", note: "your folders, as boxes — grid and mount" },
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
 * /kurji/vocabulary` (`ViewBuilder.svelte`'s `load_inventory`) — same
 * `{filter, count}` shape, same rendering, one fewer round trip each.
 */
export const inventory_line = (filter, count) => {
	// `null` is "a settling sweep's number": the row keeps its shape and
	// says `…` rather than a count nothing answered (`docs/room.md` §6).
	const n = count == null ? "…" : count_word(count)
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
 * clause rather than saying "0 more".
 *
 * An absent answer says **why** when the door told us: `GET
 * /kurji/views/{id}/edge` carries a `reason` beside the nulls (the same
 * sentence the paged door has always answered with, and the one the
 * mount puts in `.status`), and "we couldn't ask" and "there's nothing
 * close" are two different facts. No reason on the wire — an older box,
 * or a door with nothing to explain — keeps the plain line. */
export const edge_line = (edge) => {
	if (!edge || edge.in == null)
		return edge?.reason
			? `Can't tell what's close yet — ${String(edge.reason).replace(/([^.!?])$/, "$1.")}`
			: "Can't tell what's close yet."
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
 * two whole-call rejections — the view is gone (`404`), or it moved while
 * we were asking (`409`, "The view moved while we were asking — try
 * again.", nothing written) — where the per-id refusal comes back inside a
 * `200`, see `fence_refusals` below.
 *
 * A door body is not always a sentence: a proxy's `502` is a whole HTML
 * page, and a page pasted at a person is noise, not honesty — those
 * answer `""`, so the caller's own line carries the meaning
 * (`refusal_line`, `load_line`) and no raw body ever reaches a screen. */
export const refusal_sentence = (err) => {
	const body = String(err ?? "")
		.replace(/^\d{3}\s*/, "")
		.trim()
	return body && !/^[<[{]/.test(body) ? body : ""
}

/** The status a refusal carries: `fetchE` attaches the answer's `status`
 * to the rejection (`web/common/utils/network.ts`'s `refused`), and a
 * rejection made anywhere else spells it as the leading code. `undefined`
 * when neither did — a transport failure is no HTTP answer at all.
 *
 * Exported for the write path (`save.js`'s `moved`: only a `409` is the
 * record moving under the question), which must not re-derive the rule. */
export const refusal_status = (err) => {
	if (err?.status != null) return Number(err.status)
	const m = /^\s*(\d{3})\b/.exec(String(err ?? ""))
	return m ? Number(m[1]) : undefined
}

/**
 * What a read that failed means, in the two words the screen needs — the
 * pure half of every `!view`/`!album` branch:
 *
 * - `"gone"` — the door answered **404**: the thing really isn't there (a
 *   view deleted in another tab, a link from before);
 * - `"refused"` — anything else: a paced door (429 — ordinary weather:
 *   the dev box's log holds 484 of them over six days), a bad answer
 *   (5xx), a transport failure. The thing is still the person's, and the
 *   screen has to say so rather than render the failure as a deletion.
 *
 * The distinction is K1 of `docs/ui/plan.md` §Owed: **a read that
 * failed is not a deletion.** Pure, so `views.test.js` holds it. */
export const load_state = (err) => (refusal_status(err) === 404 ? "gone" : "refused")

/** The whole line a refusal owes — the act it refused, then the door's own
 * words when the door gave words. A proxy's page is not words
 * (`refusal_sentence` above), so the line then stops at the claim instead
 * of pasting a page at a person — and it is never empty, so a notification
 * always says something. Pure. */
export const refusal_line = (what, err) => {
	const why = refusal_sentence(err)
	return why ? `${what}. ${why}` : what
}

/** The one sentence a read that failed owes, whichever room is asking: the
 * thing is still there, the box just didn't answer. `what` is the thing in
 * its room's own noun ("this view", "this album"). Pure. */
export const load_line = (what, err) =>
	refusal_line(`Couldn't load ${what} — it's still there`, err)

/**
 * `POST /kurji/views/{id}/fence` answers `{view, added, refused, out,
 * unin, unout}`, and **all four verbs refuse one id at a time**: a
 * drop-in, drag-out, `unin` or `unout` that can't be made true is one
 * `{id, why}` in `refused` — never a silent no-op, never a thrown error
 * (`slepau/kurji/src/views.rs`'s `views_fence`). Either side of the fence
 * is capped at `FENCE_CAP` (4096), and hitting it is refused the same
 * way. These are the door's words, one per refused id; the room folds them
 * into the **one** sentence a call owes (`common/utils/uploads.js`'s
 * `fence_line` — a partial refusal names itself against the whole, so a
 * landed majority is never buried under a pile of toasts). The whole call
 * only throws when the view is gone or moved (`refusal_sentence` above).
 */
export const fence_refusals = (result) => (result?.refused ?? []).map((r) => r.why)

/**
 * A view's fence laid over a swept id list (`docs/room.md` §1 — the
 * room's local answer must carry the fence the server's would): **a view
 * holds exactly what its question answers, minus `fence.out`**. A
 * `fence.in` id is no exemption — a dropped-in record is in the view
 * because the drop's told made the question true, so the room finds it
 * through the question's own evidence (fresh `snap.marks`,
 * `snapshot.js`'s `refresh_marks`), never by being unioned on here. The
 * subtraction is therefore the whole of this function, and `fence.in`
 * moving no id is the right answer, not a missing branch. No fence, no
 * `out`, or nothing to lay → `ids` unchanged — a `closest` order
 * survives untouched. Pure.
 */
export const apply_fence = (ids, fence) => {
	if (!ids || !fence) return ids
	const out = new Set(fence_ids(fence, "out"))
	return out.size ? ids.filter((id) => !out.has(id)) : ids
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

// One section list, two item kinds: a header is `{key, month}` — the
// timeline's own field name, kept so **one** renderer serves every shape
// — and a cell is `{key, media}`. Everything below builds that list; the
// branch is `sections_of`, and `layout_notice` is the line it owes a
// person when the sectioning isn't the real thing.

/** The name the ungrouped bucket wears, the mount's own word for the
 * same degrade (`dacru/src/kurji.rs`'s `group_key`: "everything lands in
 * one bucket... honest-degraded, never a silent misgroup") — so the two
 * surfaces bucket alike, and a person moving between them meets one
 * vocabulary. */
export const UNGROUPED = "ungrouped"

/** `likely` (`FLOORS.likely` — `Detent::floor`'s own default).
 * `GET /kurji/marks` ships every guess it has down to 0.01, so a section
 * header — which is a *claim* about what a thing is — reads at the
 * view's own default detent instead of at the widest one. */
const LIKELY_FLOOR = FLOORS.likely

const cap_first = (s) => String(s).charAt(0).toUpperCase() + String(s).slice(1)

/** Groups → the one flat keyed list a grid renders: a header, then its
 * cells, in the groups' own order. An empty group never gets a header —
 * a section with nothing under it is furniture. */
const section_items = (groups) => {
	const out = []
	for (const g of groups) {
		if (!g.medias.length) continue
		out.push({ key: g.key, month: g.label })
		for (const media of g.medias) out.push({ key: media.id, media })
	}
	return out
}

/** The librarian's words of one kind out of a snapshot's marks
 * (`snapshot.js`'s `fold_marks` keys them `"<kind>:<word>"`); empty when
 * it hasn't answered, which is a degrade and never a throw. */
const words_of = (marks, kind) => {
	if (typeof marks?.values !== "function") return []
	const out = []
	for (const w of marks.values()) if (w?.kind === kind && w.word) out.push(w)
	return out
}

/** One word's scores, `Map<id, {s}>` — `undefined` when the librarian
 * never said anything about it, which is not the same as nobody carrying
 * it and is why the callers below tell those two apart. */
const word_marks = (marks, kind, word) =>
	word && typeof marks?.get === "function" ? marks.get(`${kind}:${word}`)?.marks : undefined

/** `by-date`: one header per month off `taken.ts`, mirroring
 * `All.svelte`'s own timeline grouping (`make_t_items`) — a view can hold
 * undated members the timeline never shows, so those land in one
 * "Undated" tail instead of being dropped. */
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

/**
 * `by-kind`: the eight words the record carries itself (`KIND_FACETS`,
 * `KindFacet` server-side — the very field the wire puts on a facts row),
 * in that order, and a ninth word a newer box knows after them rather
 * than swept into "other". The mount buckets by the same eight
 * (`dacru/src/kurji.rs`'s `group_key`), which is the whole point: kind is
 * media's own answer, no librarian in it, so **this shape can't degrade**
 * — the two surfaces owe each other the same sections.
 */
export const by_kind_sections = (medias = []) => {
	const groups = new Map()
	for (const media of medias) {
		if (!media) continue
		const kind = media.kind || "other"
		if (!groups.has(kind)) groups.set(kind, [])
		groups.get(kind).push(media)
	}
	const order = [
		...KIND_FACETS.filter((k) => groups.has(k)),
		...[...groups.keys()].filter((k) => !KIND_FACETS.includes(k)),
	]
	return section_items(
		order.map((k) => ({
			key: `k:${k}`,
			label: cap_first(kind_word(k)),
			medias: groups.get(k),
		})),
	)
}

/**
 * `by-person`: one section per person the librarian named, in one stable
 * alphabetical order, the first name that claims a record winning it —
 * and everyone nobody named in the `UNGROUPED` tail, which is where
 * **all** of them land when lanli hasn't answered at all (the mount's own
 * degrade). `marks` is the snapshot's map (`snapshot.js`'s `fold_marks`):
 * `Map<"person:<word>", {kind, word, marks: Map<id, {s}>}>`; leave it out
 * and the whole view is honestly ungrouped.
 */
export const by_person_sections = (medias = [], marks) => {
	const people = words_of(marks, "person").sort((a, b) => a.word.localeCompare(b.word))
	const named = new Map(people.map((p) => [p.word, []]))
	const loose = []
	for (const media of medias) {
		if (!media) continue
		const who = people.find((p) => (p.marks?.get(media.id)?.s ?? 0) >= LIKELY_FLOOR)
		if (who) named.get(who.word).push(media)
		else loose.push(media)
	}
	return section_items([
		...people.map((p) => ({ key: `p:${p.word}`, label: p.word, medias: named.get(p.word) })),
		{
			key: UNGROUPED,
			label: people.length ? "No one named" : cap_first(UNGROUPED),
			medias: loose,
		},
	])
}

/**
 * `group-by <label>`: what the librarian marks with that word, then the
 * `UNGROUPED` tail for the rest — the same two-way split the room reads,
 * at the same floor. A word nobody carries (or a librarian that never
 * answered) leaves every record in the tail, and the tail says
 * *"Ungrouped"* rather than *Not “x”*, because "we couldn't ask" and "it
 * isn't x" are two different claims. `layout_notice` is the line that
 * says which.
 */
export const by_label_sections = (medias = [], marks, word) => {
	const scores = word_marks(marks, "label", word)
	const has = []
	const hasnt = []
	for (const media of medias) {
		if (!media) continue
		if ((scores?.get(media.id)?.s ?? 0) >= LIKELY_FLOOR) has.push(media)
		else hasnt.push(media)
	}
	return section_items([
		{ key: `g:${word ?? ""}`, label: `“${word ?? ""}”`, medias: has },
		{
			key: UNGROUPED,
			// Only a word the librarian actually answered for may claim a
			// negative; otherwise the tail is the mount's own bucket.
			label: scores?.size ? `Not “${word}”` : cap_first(UNGROUPED),
			medias: hasnt,
		},
	])
}

/**
 * Which sectioning a layout wants — the list surface's one branch, and
 * the web half of the parity the mount keeps (`docs/kurji.md`, "Two
 * renderers, one spec"). Five of `SHAPES`' six are this module's; `tree`
 * is no list's — it is the field's, `Field.svelte` off `tree.js` — and a
 * shape this build has never heard of falls through to flat the way the
 * record's own wire tolerates an unknown one.
 *
 * **Both of those fall-throughs owe a sentence** — `layout_notice`'s.
 * Sectioning `by-date` alone and letting the other four render flat with
 * nothing said was the bug this replaced: a layout that quietly does
 * nothing is a layout that lies.
 *
 * `Room.svelte` is the caller, and it hands the three *grouping* shapes
 * here — that is where the parity has to hold, because a section header
 * is a claim about what a thing is. It keeps `by-date` itself: the room
 * sections on the question's own clock and cuts a day header under each
 * month, and this list knows neither.
 */
export const sections_of = (layout, medias, marks) => {
	switch (shape_of(layout)) {
		case "by-date":
			return by_date_sections(medias)
		case "by-kind":
			return by_kind_sections(medias)
		case "by-person":
			return by_person_sections(medias, marks)
		case "group-by":
			return by_label_sections(medias, marks, group_of(layout))
		default:
			return flat_sections(medias)
	}
}

/**
 * The one line a layout owes a person when what's on screen isn't what
 * the shape promised — `""` when the sectioning is the real thing. Same
 * honesty this file already keeps for a count it couldn't get
 * (`count_label`, `counts_gap`): degrade **visibly**, never silently. A
 * renderer that drops this line is back to the silent flat render it
 * replaced.
 */
export const layout_notice = (layout, marks) => {
	const shape = shape_of(layout)
	switch (shape) {
		case "flat":
		case "by-date":
		case "by-kind":
			return ""
		case "tree":
			return "A list can't draw a tree — the grid can."
		case "by-person":
			return words_of(marks, "person").length
				? ""
				: "No one's been named yet, so it's all one pile."
		case "group-by": {
			const word = group_of(layout)
			if (!word) return "Pick a label to group by."
			return word_marks(marks, "label", word)?.size
				? ""
				: `Nothing's labelled “${word}” yet, so it's all one pile.`
		}
		default:
			return "This box doesn't know that layout yet — here it's a plain list."
	}
}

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

export const create_view = async ({ name, membership, layout, order, clock }) => {
	const { fetchJson } = await net()
	return fetchJson("/kurji/views", {
		body: {
			name,
			membership,
			layout,
			...(order ? { order } : {}),
			...(clock ? { clock } : {}),
		},
	}).then((v) => v.json())
}

/**
 * `PATCH /kurji/views/{id}` — the body rides as given, `at` included: the
 * version the question was written from (`docs/room.md` §1's autosave;
 * `save.js`'s `write_plan` builds it). `keepalive` is for the flush that
 * rides a `pagehide` — a close mid-debounce must still leave the write on
 * the wire (`fetch`'s own keepalive, passed through by `fetchJson`).
 */
export const patch_view = async (id, patch, { keepalive = false } = {}) => {
	const { fetchJson } = await net()
	return fetchJson(`/kurji/views/${id}`, { method: "PATCH", body: patch, keepalive }).then(
		(v) => v.json(),
	)
}

export const delete_view = async (id) => {
	const { fetchE } = await net()
	return fetchE(`/kurji/views/${id}`, { method: "DELETE" })
}

/** The fence's four verbs, the door's own words (`slepau/kurji/src/
 * views.rs`'s `FenceBody`): drop-in, drag-out, and the undo of each —
 * `unin` erases a drop-in's entry, `unout` puts a dragged-out record
 * back on the membership's own terms. */
export const FENCE_VERBS = ["in", "out", "unin", "unout"]

/** What [`fence_view`] puts on the wire, on its own so it can be read
 * without one: the four verbs, in the door's own order, and nothing
 * else. A word that isn't a verb never reaches the door — it would be
 * ignored there, which is the silent no-op again. */
export const fence_body = (verbs = {}) => {
	const body = {}
	for (const verb of FENCE_VERBS) if (verbs[verb]?.length) body[verb] = verbs[verb]
	return body
}

/**
 * `POST /kurji/views/{id}/fence` `{in?, out?, unin?, unout?}`, every one
 * a list of ids (`CONTRACT-views.md`, "The fence, precisely"). All four
 * ride, because a verb this helper doesn't carry is a body the door
 * receives empty — a POST that does nothing and says nothing, which is
 * the one thing a fence must never be. An empty list is left out
 * entirely rather than sent as `[]`. The answer is `fence_refusals`' —
 * every verb refuses one id at a time, inside a `200`.
 */
export const fence_view = async (id, verbs = {}) => {
	const { fetchJson } = await net()
	return fetchJson(`/kurji/views/${id}/fence`, { body: fence_body(verbs) }).then((v) =>
		v.json(),
	)
}

/**
 * `GET /kurji/views/{id}/edge` — the near-misses, for the builder alone
 * (`docs/kurji.md`: "there is no separate review room"). `{in, close,
 * near}`, and a `reason` beside them when the first two are `null` —
 * both of which `edge_line` says, because an absent answer with no why
 * attached is one nobody can act on.
 */
export const edge_of = async (id) => {
	const { fetchE } = await net()
	return fetchE(`/kurji/views/${id}/edge`).then((v) => v.json())
}

/**
 * `GET /kurji/vocabulary` — the corpus's own label/person/event words,
 * each with a whole-corpus count: `[{filter: {type, value}, count}]`.
 * The rail's *offer*; what each one is worth given the rest of the
 * question comes from the counts door. Absent or failing means today's
 * strips stand alone, never an error in a composer's face.
 */
export const vocabulary = async () => {
	const { fetchE } = await net()
	return fetchE("/kurji/vocabulary", { quiet: true })
		.then((v) => v.json())
		.then((rows) => (Array.isArray(rows) ? rows : []))
		.catch(() => [])
}

/**
 * `GET /kurji/devices` — every machine whose tree this person owns any
 * of. "All my downloads from every machine" needs the machines named,
 * and `hosts/<machine>/…` is what the tree already keys everything by
 * (item 3). Silence on a box with no librarian.
 */
export const machines = async () => {
	const { fetchE } = await net()
	return fetchE("/kurji/devices", { quiet: true })
		.then((v) => v.json())
		.then((rows) =>
			(Array.isArray(rows) ? rows : []).map((r) => r?.machine).filter(Boolean),
		)
		.catch(() => [])
}
