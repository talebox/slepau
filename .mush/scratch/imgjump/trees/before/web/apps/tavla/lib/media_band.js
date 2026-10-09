/**
 * What a message's files are, and how the transcript's band draws them.
 *
 * **The kind is kurji's word, not the name's.** The tree keeps no mime
 * (`slepau/tavla/src/types.rs`'s `Attachment`: "a name is the uploader's
 * word, so what a file *is* comes from the box that holds it"), so the record
 * itself answers — one `HEAD` per id, cached (`lib/kinds.js`) — and this file
 * reads that answer: which element a served type asks for, what a card says
 * about it, and how an album collapses into one collage.
 *
 * The name is only the *fallback*: the moment before the box answers, and a
 * box that wouldn't (offline, a record since deleted). That reading is the
 * one the chips used — the uploader's extension — and it survives nowhere
 * else (`docs/timeline.md` §0: no compatibility clause, no second reading).
 *
 * Dependency- and DOM-free on purpose (see docs/testing.md), so every rule
 * here is a `node --test` cell.
 */
import { kind_of } from "../../../common/utils/media.js"
import { FAMILIES, family_of, label_of } from "../../kurji/file_icons.js"

/**
 * Which element the record's own type asks for. One of the four the band
 * knows: `picture` (what a message can *be*), `video` (its poster and a
 * play mark), `audio` (a strip), `card` (everything else).
 *
 * Routed through `@utils/media`'s `kind_of`, so the mime→kind rule stays in
 * one place; a vector is a picture to a chat (kurji's default for one is a
 * raster render of it), and a document is a card — the browser is the pdf's
 * reader, not us (`docs/kurji_planner.md`: bare `/kurji/{id}` serving the
 * original *is* the right viewing experience).
 */
export function shape_of_type(type) {
	switch (kind_of({ meta: { type } })) {
		case "video":
			return "video"
		case "audio":
			return "audio"
		case "raster":
		case "vector":
			return "picture"
		default:
			return "card"
	}
}

/**
 * The old reading — `types.rs::is_image`'s table, mirrored. It answers only
 * where the box didn't, so it is deliberately *not* a second classification:
 * it cannot tell a video from a pdf either, and it is not asked to.
 */
const PICTURE_EXT = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "avif", "heic"]

export function shape_of_name(name = "") {
	const ext = /\.([a-z0-9]{1,8})$/i.exec(name ?? "")?.[1]?.toLowerCase()
	return PICTURE_EXT.includes(ext) ? "picture" : "card"
}

/** What one file is: kurji's answer when it came, the name's reading otherwise. */
export function shape_of(file, known) {
	return known && !known.failed ? shape_of_type(known.type) : shape_of_name(file?.name)
}

/** The type whose record still carries motion — a gif's original. */
export const ANIMATED = "image/gif"

/** Does this record have to be shown as its own bytes, stills be damned? */
export const animates = (known) => !!known && !known.failed && known.type === ANIMATED

/**
 * A message's files split the way the band draws them: the pictures and
 * videos make one album (a message that is one picture is an album of one),
 * everything else keeps its own row in the order it was attached.
 */
export function band_of(files = [], kinds = {}) {
	const tiles = []
	const others = []
	for (const file of files) {
		const shape = shape_of(file, kinds[file?.id])
		;(shape === "picture" || shape === "video" ? tiles : others).push(file)
	}
	return { tiles, others }
}

/** Four tiles is the most a collage shows; the fifth and beyond become `+N`. */
export const COLLAGE_MAX = 4

/**
 * WhatsApp's own collapse: the first tile wide on top, the rest under it —
 * four at most, and what didn't fit rides the last tile as `+N`. The whole
 * point is that an album is *one* band however many pictures it holds, so
 * this never grows a row.
 */
export function collage_of(tiles = []) {
	return {
		top: tiles[0],
		rest: tiles.slice(1, COLLAGE_MAX),
		more: Math.max(0, tiles.length - COLLAGE_MAX),
	}
}

/**
 * A card's facts, from the same two modules kurji's own binary tile draws
 * with: the family's icon and hue, the short word for what the file is, and
 * the numbers the record answered with — its length, and a document's pages
 * (that header rides every answer for one, `ends.rs`'s `x-doc-pages`).
 *
 * `bytes` is the caller's formatter (`@utils/utils`'s `bytes_to_pretty"),
 * handed in so this file stays importable by `node --test` — the shape of a
 * size is that module's business and not restated here. `size` is undefined
 * for a record nobody answered for: a card that cannot say how big a file is
 * says nothing, never "0 B".
 */
export function card_of(file, known, bytes = (n) => n) {
	const type = known && !known.failed ? (known.type ?? "") : ""
	return {
		icon: FAMILIES[family_of(type, file?.name)] ?? FAMILIES.file,
		label: label_of(type, file?.name),
		size: known?.size > 0 ? bytes(known.size) : undefined,
		pages: known?.pages > 0 ? known.pages : undefined,
	}
}

/** The card's one line: what the file is, how big, how long — only the facts
 *  that exist, and no placeholder where one doesn't. */
export const card_line = ({ label, size, pages } = {}) =>
	[label, size, pages ? `${pages} ${pages === 1 ? "page" : "pages"}` : undefined]
		.filter(Boolean)
		.join(" · ")
