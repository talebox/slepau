/**
 * Colour, on a basis that never moves (`docs/kurji.md`, item 10).
 *
 * The ten anchors are ten phrases in the binary
 * (`slepau/lanli/src/near.rs`'s `ANCHORS`), embedded by the model that
 * rides along — so `embed("music, songs, albums…")` is the same floats on
 * every box, forever, and a legend printed once stays true. A box that
 * has looked at your files answers `POST /kurji/colours` with
 * `[<value>, <anchor key>, <purity>]` for a **record**, a **folder** or a
 * bare **word**; **that is the only source of a tint here.** Nothing in
 * this module embeds, clusters or projects anything — a colour the box
 * didn't say is not drawn.
 *
 * **Hue is the dominant anchor; chroma is how dominant.** Two anchor hues
 * are never blended: a blend lands on a third anchor's hue and lies, so a
 * mixed record comes out grey — which is real information about a junk
 * drawer.
 *
 * DOM-free, so `node --test` holds it.
 */
import { lanli, paced } from "./lanli.js"

/** The legend: an anchor key and the hue it wears, for good. The keys are
 * lanli's own (`near::ANCHORS`); a key this build doesn't know draws grey
 * rather than borrowing someone else's hue. */
export const ANCHOR_HUE = {
	finances: 20,
	document: 56,
	code: 92,
	music: 128,
	backups: 164,
	whatsapp: 200,
	screenshots: 236,
	trips: 272,
	camera: 308,
	family: 344,
}

/** The ten, in the order the legend prints them. */
export const ANCHOR_KEYS = Object.keys(ANCHOR_HUE)

/**
 * One record's paint: the anchor's hue at the chroma of how dominant it
 * is. `undefined` — no placement, an unknown key, or a box that hasn't
 * looked — draws **nothing at all**, never a plausible grey-that-means-
 * something-else. The caller renders no tint in that case.
 */
export const anchor_css = (anchor, purity = 0, l = 55) => {
	const hue = ANCHOR_HUE[anchor]
	if (hue == null) return undefined
	const chroma = Math.round(8 + Math.min(1, Math.max(0, purity)) * 62)
	return `hsl(${hue} ${chroma}% ${l}%)`
}

/** A mixed thing, said out loud: grey, and grey is the truth. */
export const MIXED_CSS = "hsl(0 0% 55%)"

/**
 * A name's own hue — for the People bar's slabs, where the job is to
 * tell one person from another and nothing more. Stable everywhere (the
 * same name is the same hue on every box), and deliberately **not** the
 * anchor basis, even though `POST /kurji/colours` would now place a bare
 * word: **a person is not a topic.** Every name in a household lands on
 * or near `family`, so the basis would paint the People bar one colour
 * and lose the only thing it is for — telling Mum from Rosa at a glance.
 * The basis dresses the words that *are* topics (`word_colours` below).
 */
export const name_hue = (name = "") => {
	let h = 0
	for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0
	return h % 360
}

/**
 * The household's own hue table (`docs/room.md` §4): evenly spaced,
 * `i·360/N` over the snapshot's people — dot, chip, slab and ring all
 * read the same map. The list is sorted (and deduped) first so the same
 * names in any order land on the same hues; a new name respaces the
 * wheel, which is fine — the table lives exactly as long as the snapshot
 * that named it. `name_hue` above stays for the places a *stable-forever*
 * hue matters more than even spacing.
 */
export const person_hues = (names = []) => {
	const sorted = [...new Set(names)].sort((a, b) => a.localeCompare(b))
	return new Map(
		sorted.map((n, i) => [n, Math.round((i * 360) / Math.max(sorted.length, 1))]),
	)
}

/** One person's colour off that table — 60% sat tells Mum from Rosa;
 * the ring asks for 75/60 itself. */
export const person_css = (h, s = 60, l = 55) => `hsl(${h} ${s}% ${l}%)`

/**
 * `POST /kurji/colours {ids?, places?, words?}` — where records, folders
 * and bare words sit against the fixed basis. Answers three arrays of
 * `[<value>, <anchor key>, <purity>]`, in request order; a thing the box
 * has nothing for is **absent from its array** rather than tinted, which
 * is "not looked at" and never "no colour". Silence on a box whose
 * librarian isn't answering.
 *
 * The web calls kurji directly here, the way `/kurji/vocabulary` and
 * `/kurji/devices` already do — `config/routes.toml` front-routes
 * `/kurji/*` for this island on purpose — and through the island's one
 * bucket (`lanli.js`, a name kept from when these reads were lanli's):
 * kurji's read doors carry no per-IP governor of their own
 * (`docs/lanli_plan.md` §5.2), so the bucket is this side's own
 * politeness — a strip's word tones still must not outrun a walk's
 * `/kurji/about`, and the asks that remain lanli's (`/lanli/stats`)
 * still carry the 429's own wait, which is what the bucket holds for.
 */
export const ask_colours = paced(lanli, async (body) => {
	const { fetchJson } = await import("@utils/network")
	return fetchJson("/kurji/colours", { quiet: true, body }).then((v) => v.json())
})

/** A door knocked on quietly: silence (no librarian) or its "not now" is
 * `undefined`, never a rejection — the caller keeps its own colour. */
const quiet = (door, body) => Promise.resolve().then(() => door(body)).catch(() => undefined)

const rows_to_map = (rows) =>
	new Map((rows ?? []).map(([key, anchor, purity]) => [key, { anchor, purity }]))

/** One page of records: `{<id>: {anchor, purity}}`, and nothing for the
 * ones this box hasn't looked at yet. */
export const colours_of = async (ids = []) => {
	if (!ids.length) return new Map()
	return rows_to_map((await quiet(ask_colours, { ids }))?.records)
}

/** One request for **a whole tree's** folders, never one per box — the
 * same rule the `ids` half follows. A folder the box said nothing about
 * is absent, and draws no colour at all rather than a guessed one. */
export const place_colours = async (paths = []) => {
	if (!paths.length) return new Map()
	return rows_to_map((await quiet(ask_colours, { places: paths }))?.places)
}

/** How many words one ask may colour — the door's own cap
 * (`MAX_COLOUR_WORDS`, `slepau/lanli/src/ends.rs`). */
export const MAX_COLOUR_WORDS = 128

/** Every word this page has ever asked about, and what came back —
 * `null` for one the model has nothing for. An anchor is a pure function
 * of the word and a basis that never moves, so an answer is true for the
 * life of the page and asking twice would only spend the model. */
const WORDS = new Map()

/**
 * A rail's words, placed. Only the ones nobody has asked about yet go on
 * the wire, in slices of [`MAX_COLOUR_WORDS`], and the answer is
 * remembered — **hues never move**, so a word placed once stays where it
 * was put. A word the model has nothing for is remembered as `null` and
 * never asked about again.
 *
 * The door is the third argument (defaulting to the paced one) so a test
 * can count asks — `walk_places`'s `get_page` precedent. While the bucket
 * is closed every ask is refused on the spot, so a held door costs no
 * wire and remembers nothing: the same words are asked again once the
 * wait the server named is out.
 */
export const word_colours = async (words = [], door = ask_colours) => {
	const want = [...new Set(words.map((w) => String(w ?? "").trim()).filter(Boolean))]
	const fresh = want.filter((w) => !WORDS.has(w))
	for (let i = 0; i < fresh.length; i += MAX_COLOUR_WORDS) {
		const slice = fresh.slice(i, i + MAX_COLOUR_WORDS)
		const answer = await quiet(door, { words: slice })
		// A failed or refused ask is not an answer: nothing is remembered, so
		// the next hover asks again rather than painting a permanent blank.
		if (!answer) continue
		const placed = rows_to_map(answer.words)
		for (const w of slice) WORDS.set(w, placed.get(w) ?? null)
	}
	return new Map(want.filter((w) => WORDS.get(w)).map((w) => [w, WORDS.get(w)]))
}

/** One placed word, as a colour — the hue is its anchor and the chroma
 * how dominant. `undefined` for a word the box said nothing about, which
 * is the caller's cue to keep the strip's own colour rather than invent
 * one. */
export const word_css = (placement) =>
	placement ? (anchor_css(placement.anchor, placement.purity) ?? MIXED_CSS) : undefined

/**
 * A folder's frame: its dominant anchor, at the chroma of how dominant.
 *
 * A box is often several real folders — three machines' `Downloads` are
 * one box — so this reads all of them and **never blends two anchor
 * hues**: a blend lands on a third anchor's hue and lies. Folders that
 * disagree come out grey, which is real information about a junk drawer;
 * folders the box said nothing about get **no colour at all**, which is
 * the caller's cue to draw its own neutral frame.
 */
export const folder_tone = (paths = [], colours) => {
	const rows = paths.map((p) => colours?.get(p)).filter((p) => p && p.anchor)
	if (!rows.length) return undefined
	const anchor = rows[0].anchor
	if (!rows.every((r) => r.anchor === anchor)) return MIXED_CSS
	const purity = rows.reduce((s, r) => s + (r.purity ?? 0), 0) / rows.length
	return anchor_css(anchor, purity) ?? MIXED_CSS
}

/**
 * `GET /kurji/anchors` — the basis itself, `[{key, phrase}]`, for the
 * legend. Ten strings that are the same everywhere; asked once and never
 * again.
 */
export const anchors_list = async () => {
	const { fetchE } = await import("@utils/network")
	return fetchE("/kurji/anchors", { quiet: true })
		.then((v) => v.json())
		.then((rows) => (Array.isArray(rows) ? rows : []))
		.catch(() => [])
}
