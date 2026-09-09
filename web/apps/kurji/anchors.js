/**
 * Colour, on a basis that never moves (`docs/kurji.md`, item 10).
 *
 * The ten anchors are ten phrases in the binary
 * (`slepau/lanli/src/near.rs`'s `ANCHORS`), embedded by the model that
 * rides along — so `embed("music, songs, albums…")` is the same floats on
 * every box, forever, and a legend printed once stays true. A box that
 * has looked at your files answers `POST /lanli/colours` with
 * `[<id>, <anchor key>, <purity>]` per record; **that is the only source
 * of a tint here.** Nothing in this module embeds, clusters or projects
 * anything — a colour the box didn't say is not drawn.
 *
 * **Hue is the dominant anchor; chroma is how dominant.** Two anchor hues
 * are never blended: a blend lands on a third anchor's hue and lies, so a
 * mixed record comes out grey — which is real information about a junk
 * drawer.
 *
 * DOM-free, so `node --test` holds it.
 */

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
 * anchor basis: no door embeds a bare word for the web, so a slab that
 * wore an anchor hue would be claiming a meaning nobody computed.
 */
export const name_hue = (name = "") => {
	let h = 0
	for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0
	return h % 360
}

/**
 * `POST /lanli/colours {ids}` — where a page of records sits against the
 * fixed basis. Answers `{records: [[id, anchor, purity]], places: […]}`;
 * a record with no vector yet is simply absent, which is "not looked at",
 * never "no colour". Silence on a box with no librarian.
 */
export const colours_of = async (ids = []) => {
	if (!ids.length) return new Map()
	const { fetchJson } = await import("@utils/network")
	return fetchJson("/lanli/colours", { quiet: true, body: { ids } })
		.then((v) => v.json())
		.then(
			(a) =>
				new Map(
					(a?.records ?? []).map(([id, anchor, purity]) => [id, { anchor, purity }]),
				),
		)
		.catch(() => new Map())
}

/**
 * `GET /lanli/anchors` — the basis itself, `[{key, phrase}]`, for the
 * legend. Ten strings that are the same everywhere; asked once and never
 * again.
 */
export const anchors_list = async () => {
	const { fetchE } = await import("@utils/network")
	return fetchE("/lanli/anchors", { quiet: true })
		.then((v) => v.json())
		.then((rows) => (Array.isArray(rows) ? rows : []))
		.catch(() => [])
}
