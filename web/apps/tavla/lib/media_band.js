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
 * The name is only the *fallback*, and only where the box cannot be asked or
 * would not answer: a file with no record, and a box that refused (offline, a
 * record since deleted). That reading is the one the chips used — the
 * uploader's extension — and it survives nowhere else (`docs/timeline.md` §0:
 * no compatibility clause, no second reading).
 *
 * Dependency- and DOM-free on purpose (see docs/testing.md), so every rule
 * here is a `node --test` cell.
 */
import { kind_of } from "../../../common/utils/media.js"
import { record_id } from "./media.js"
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

/** **Where a tile's picture asks have got to** (`MediaBand.svelte`): the
 *  derived rung it drew, the record's own bytes (`?raw=true`), or the name. */
export const ASK_RUNG = "rung"
export const ASK_RAW = "raw"
export const ASK_NAME = "name"

/**
 * **Where one refusal leaves a tile's picture** — or `null` for an event that
 * is no refusal of *this* ask at all.
 *
 * `stale`: the element is off the page (a band torn down, a page fill that
 * re-sliced the window) or still pointed at a url the tile has since replaced
 * (the kind door's answer moving it a rung up). A cancelled load fires `error`
 * on the element it was asked for, so an abort must not become a permanent
 * verdict about a picture that is fine.
 *
 * `fallback`: is there a second ask behind this one? A picture's rung is a
 * *version* of the record (`thumb_url`/`band_url`), and the record's own bytes
 * are the one ask the box answers for any record it holds — so a picture
 * climbs `rung → raw → name`, once each. A video's still and a gif's own bytes
 * have no second ask (a clip's bytes are not a picture, and a gif's rung *is*
 * raw), so they go straight to the name.
 */
export function after_refusal(stage, { stale = false, fallback = false } = {}) {
	if (stale) return null
	// `rung` — and an id nothing has refused yet (`undefined`) — is the first ask.
	if (stage === ASK_RAW || stage === ASK_NAME) return ASK_NAME
	return fallback ? ASK_RAW : ASK_NAME
}

/**
 * The old reading — `types.rs::is_image`'s table, mirrored. It answers only
 * where the box cannot: a file with no record, or a box that refused
 * ([`draw_of`]'s two cases). It is deliberately *not* a second classification:
 * it cannot tell a video from a pdf either, and a record's name is never read
 * while the box may still contradict it.
 */
const PICTURE_EXT = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "avif", "heic"]

export function shape_of_name(name = "") {
	const ext = /\.([a-z0-9]{1,8})$/i.exec(name ?? "")?.[1]?.toLowerCase()
	return PICTURE_EXT.includes(ext) ? "picture" : "card"
}

/**
 * **What a file may be drawn as *now*** — `picture`, `video`, `audio` or
 * `card` — or `null` where a **tile** may not be drawn yet.
 *
 * The box's own answer is what a row is drawn from (`shape_of_type`). While it
 * is on its way, two fallbacks stand in, in this order:
 *
 * * a shape **this device measured itself** (`lib/sizes.js`): a size is only
 *   ever learned from an `<img>` that drew (`remember`), so a remembered shape
 *   *is* proof of a picture — the owner's own album knows it is an album
 *   before the box says so, and the first open after a page load stands still;
 * * the **name**, last and least (`shape_of_name`), and only where nothing
 *   can contradict it: a file with no `id` (nothing will ever answer —
 *   `lib/kinds.js::want` asks nothing for it) or a box that *answered* a
 *   refusal about the record. `song.mp3` is a card to the name and an `<audio>`
 *   strip to the box, so a name is no shape for a record at all.
 *
 * A **tile** is the one thing that cannot be guessed: its box is the picture's
 * own width and ratio, and a tile drawn before its shape is the 0 px box the
 * bytes then grow — the jump this rule exists to end. **A name cannot draw a
 * record either**, for the same reason: its reading can be contradicted one
 * `HEAD` later, and a card swapped for an `<audio>` strip is the same mover.
 * So a file with an `id` whose box has not answered, and which this device has
 * not measured, is `null` **whatever its name says**: the row waits, drawing
 * nothing and asking for no bytes until the shape is in hand. A box that has
 * *answered* — with a refusal about the record, say — is no longer a wait: the
 * name's reading is drawn where the box gave none. A box that cannot be
 * *reached* answers nothing at all, and that is still a wait: the id is on the
 * kind door's clock (`lib/kinds.js::final`) and comes back when the box does,
 * so what a fresh device has to reserve from is only this device's memory
 * (`lib/sizes.js`). The cost of the wait is a file's bytes starting one `HEAD`
 * round-trip later — paid only where neither the box has answered nor this
 * device remembers (a first open, a fresh device).
 */
export function draw_of(file, known, sized = false) {
	if (known && !known.failed) return shape_of_type(known.type)
	if (sized) return "picture"
	// The name draws only where nothing can contradict it: a file with no `id`
	// is no record (`lib/kinds.js::want` asks nothing for it), so its name is
	// all it will ever have — and a refusal (`known`, past the branch above) is
	// the box's own answer that it has none. Anything else is a shape the box
	// may still speak for, and a name drawn now is the swap this rule exists to
	// end.
	return !file?.id || known ? shape_of_name(file?.name) : null
}

/** What one file is: the box's answer when it came, a shape this device
 *  measured, the name's reading otherwise — the element a *drawn* row wears.
 *  [`draw_of`] is the stricter rule: what may be drawn at all, right now. */
export function shape_of(file, known, sized = false) {
	return draw_of(file, known, sized) ?? shape_of_name(file?.name)
}

/** The type whose record still carries motion — a gif's original. */
export const ANIMATED = "image/gif"

/** Does this record have to be shown as its own bytes, stills be damned? */
export const animates = (known) => !!known && !known.failed && known.type === ANIMATED

/**
 * A message's files split the way the band draws them: the pictures and
 * videos make one album (a message that is one picture is an album of one),
 * everything else keeps its own row in the order it was attached — and a file
 * whose **tile has no shape yet** is `held` ([`draw_of`]'s `null`).
 *
 * Held is not drawn, and its bytes are not asked for (`lib/kinds.js::want`
 * still asks the box what it is): the answer — or this device's own memory —
 * draws it a beat later, already inside the box its picture is about to fill,
 * so the paint moves nothing. `sized` is that memory, a record's shape this
 * device measured (`lib/sizes.js::size_of`), and the one fallback a tile takes
 * before the box has spoken.
 */
export function band_of(files = [], kinds = {}, sized = () => false) {
	const tiles = []
	const others = []
	const held = []
	for (const file of files) {
		const shape = draw_of(file, kinds[file?.id], sized(file))
		if (!shape) held.push(file)
		else if (shape === "picture" || shape === "video") tiles.push(file)
		else others.push(file)
	}
	return { tiles, others, held }
}

/** Four tiles is the most a collage shows; the fifth and beyond become `+N`. */
export const COLLAGE_MAX = 4

/**
 * **A band's own album**, as it declares it to the walk: **every record the
 * band draws, in the message's own order** — the pictures behind its tiles
 * first (*every* picture the message sent, not only the four the collage had
 * room to draw), then the rows it draws under them: an audio strip's record,
 * and any card that is one. A message's media is one album whatever the kinds,
 * so ←/→ walks from a picture onto a sound and back in the order the message
 * reads (the owner's report, 2026-11-03: *when attaching images and audio
 * together if I click on images the viewer comes up but doesn't let me scroll
 * through the rest of the audio attachments*).
 *
 * This is what `MediaBand.svelte` writes on the container it renders
 * (`data-album`), and `lib/open_pictures.js` reads back at a tap: the collage
 * is a *view* of an album, and the `+N` is how the view says so. The rule for
 * *which* tile is a record is the walk's own (`lib/media.js::record_id`), so a
 * foreign hotlink — a tile no stage could open — is no part of the album
 * either. (The owner's ask, 2026-10-09: *I should be able to scroll through
 * all of them, even if they're hidden behind a +6*.)
 *
 * The split is [`band_of`]'s own (`tiles` then `others`), so the album is *the
 * band* and not a second reading of the message: what the collage holds back
 * still comes before what the rows draw.
 */
export function album_ids({ tiles = [], others = [] } = {}) {
	return [...tiles, ...others]
		.map((file) => record_id(file?.url))
		.filter(Boolean)
		.join(" ")
}

/**
 * WhatsApp's own collapse: the first tile wide on top, the rest under it —
 * four at most, and what didn't fit rides the last tile as `+N`. The whole
 * point is that an album is *one* band however many pictures it holds, so
 * this never grows a row. `hidden` is the first of what didn't fit: the tile
 * the `+N` stands for, and where a tap on it opens the walk — the album past
 * the four that were drawn, not the fourth picture the overlay sits on.
 */
export function collage_of(tiles = []) {
	return {
		top: tiles[0],
		rest: tiles.slice(1, COLLAGE_MAX),
		hidden: tiles[COLLAGE_MAX],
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
