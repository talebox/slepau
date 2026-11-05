/**
 * **A picture in a message opens kurji's stage** — one behaviour, wherever the
 * picture stands (the owner's ask, 2026-10-04: *shouldn't the images and media
 * she sends be opened in kurji's viewer like everyone else's?*).
 *
 * It did not, in two of the three places a message wears pictures: the band of
 * what was sent opened the lightbox (`MediaBand.svelte`), but a picture she
 * wrote into her own words — `![creepy duck](/kurji/kohuf_sohul_gazam_rasat)`,
 * which is what `gen_image` tells her to do, and what she does — was a bare
 * `<img>` a tap did nothing to, and a call's picture in the ledger was an
 * `<a target="_blank">`: the record in a browser tab, which is how a *file*
 * opens and not how a picture in a chat does.
 *
 * The rule is one line — `lib/media.js::record_id`, a picture's src as the
 * record behind it, `null` for anything kurji does not serve — and the seams are
 * these: one action reads the message and asks (`lib/open_pictures.js`), one
 * store holds the answer (`lib/gallery.js`), one host draws it (`Gallery.svelte`,
 * mounted by `App.svelte`), and no surface knows how a lightbox is mounted.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"
import { readFileSync } from "node:fs"

import { record_id } from "./lib/media.js"
import { after_refusal } from "./lib/media_band.js"
import { close_stage, open_stage, stage$, walk_stage } from "./lib/gallery.js"

const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8")
const scss = read("./index.scss")
const app = read("./App.svelte")
const gallery = read("./Gallery.svelte")
const gallery_store = read("./lib/gallery.js")
const band = read("./MediaBand.svelte")
const work = read("./Work.svelte")
const assistant = read("./AssistantMessage.svelte")
const user = read("./UserMessage.svelte")
const action = read("./lib/open_pictures.js")

/**
 * **A picture the box demonstrably has is never a file-name chip.** The
 * owner's report: three freshly-sent jpgs drew as `PXL_…jpg` cards while
 * `HEAD /kurji/<id>?raw=true` answered `200 image/jpeg` for every one of them —
 * so the uploads landed, the originals are readable, and only the *derived*
 * rung the tile drew (`?type=image/webp&max=…`, built by the box's planner)
 * was in the way. The tile must climb: its rung, then the record's own bytes
 * (`?raw=true`), then — and only then — the name.
 */
test("a picture's rung refused is asked for as the record's own bytes before its name", () => {
	// The rule, honestly: one ask, then one fallback, then the name.
	assert.equal(after_refusal(undefined, { fallback: true }), "raw")
	assert.equal(after_refusal("rung", { fallback: true }), "raw")
	assert.equal(after_refusal("raw", { fallback: true }), "name")
	assert.equal(after_refusal("name", { fallback: true }), "name", "one fallback per file, never a loop")
	// A video's still and a gif's own bytes have no second ask: a clip's bytes
	// are not a picture, and a gif's rung already *is* `?raw=true`.
	assert.equal(after_refusal(undefined, { fallback: false }), "name")

	// …and the band is wired to it: the raw step is in the one place a tile's
	// `src` comes from, the verdict is kept per file, and a card is the last word.
	assert.match(band, /if \(stages\[file\.id\] === "raw"\) return raw_url\(url\)/)
	assert.match(band, /fallback: has_raw\(file\)/)
	assert.match(
		band,
		/shape_of\(file, kind, sized\(file\)\) === "picture" && !animates\(kind\)/,
		"only a picture has a second ask",
	)
	assert.match(band, /band\.tiles\.filter\(\(file\) => named\(file\)\)/, "the name's turn")
})

/**
 * **A stale `error` is not a verdict.** The tile's `src` changes under the
 * element — the kind door's answer moves it a rung up, and a page fill re-slices
 * the window (`e2e/pixels/jank.mjs`) — so the load it was asked for is
 * *cancelled*, and a cancelled load fires `error` on the element. Remembering
 * that as "this picture is broken" is what turned a phone's
 * `NS_BINDING_ABORTED` (0 B, and the same url answering `200` with 93 kB a
 * moment later) into a name for the rest of the session.
 */
test("an abort from a re-slice is not a verdict about a picture that is fine", () => {
	// The rule: an event about a url the tile no longer asks for moves nothing.
	assert.equal(after_refusal("rung", { stale: true }), null)
	assert.equal(after_refusal("rung", { stale: true, fallback: true }), null)
	assert.equal(after_refusal(undefined, { stale: true, fallback: true }), null)

	// …and the band asks the two questions that make an event stale before it
	// believes it: is the element still on the page, and is it still asking what
	// this tile would ask for now?
	assert.match(band, /!el\.isConnected/)
	assert.match(
		band,
		/!\[src_of\(file, true\), src_of\(file, false\)\]\.includes\(el\.getAttribute\("src"\)\)/,
	)
	// The first of the two is a real test only because a re-pointed picture is a
	// *new* element: a tile keyed on the url it asks for leaves the abandoned
	// load crying on an img that is off the page.
	assert.equal(
		(band.match(/\{#key src_of\(\w/g) ?? []).length,
		3,
		"every picture the band draws: the one, a collage's top, its tiles",
	)
})

/**
 * **The record a picture names.** A picture is drawn with a *version* of the
 * bytes — the band's `?type=image/webp&max=500_2`, a gif's `?raw=true` — and
 * opened on the record itself, so every key answers the same id; and a picture
 * kurji does not serve answers `null`, because a stage that offered to walk a
 * chart or a foreign hotlink would be offering a black screen.
 */
test("a picture's src, and the record behind it", () => {
	const cases = [
		["/kurji/kohuf_sohul_gazam_rasat", "kohuf_sohul_gazam_rasat"],
		// The band's own two keys, and the tray's thumbnail (`lib/media.js`).
		["/kurji/abc?type=image/webp&max=500_2", "abc"],
		["/kurji/abc?raw=true", "abc"],
		// The browser hands `img.src` back absolutized: the host is not the id's.
		["http://127.0.0.1:8000/kurji/abc?type=image/webp&max=1000_2", "abc"],
		// A referenced library video's still — what `find_photos` hands a clip's
		// row (`slepau/tavla/src/tools/find_photos.rs::VIDEO_STILL`) — names the
		// record too, so the tap opens its player like the band's own tile.
		["/kurji/abc?type=image/webp&max=1000_2&ss=1", "abc"],
		// Not records: a chart the box rendered, a foreign picture, a blob still
		// on its way up (`store/tray.js`).
		["/tavla/charts/tapil_javad.svg", null],
		["https://example.com/cat.png", null],
		["blob:http://127.0.0.1:4000/9f2c", null],
		["", null],
	]
	for (const [src, want] of cases) {
		assert.equal(record_id(src), want, `${src || "(empty)"} → ${want}`)
	}
})

/** The stage is one store: `open` names the album and the record, a walk moves
 *  the record and leaves the album where it was (the album is what the tap came
 *  from, `Details.svelte`'s `list`), and the ✕ closes it. */
test("one stage: an album, a walk, and a close", () => {
	close_stage()
	assert.equal(get(stage$), null, "nothing is open to begin with")

	open_stage(["a", "b", "c"], "b")
	assert.deepEqual(get(stage$), { list: ["a", "b", "c"], id: "b" })

	const list = get(stage$).list
	walk_stage("c")
	assert.equal(get(stage$).id, "c", "the walk moves the record")
	assert.equal(get(stage$).list, list, "…and the album is the one the tap came from")

	// An id that is not a record (`record_id`'s `null`) opens nothing: the tap
	// leaves the message as it was rather than pretending something happened.
	open_stage(["a"], null)
	assert.equal(get(stage$).id, "c", "a tap that names no record changes nothing")

	close_stage()
	assert.equal(get(stage$), null, "and the ✕ leaves nothing open")
})

/**
 * **One host, and nobody else's stage.** Kurji's viewer is loaded lazily and
 * mounted once — a chat that never taps a picture never loads it — and the
 * three surfaces that draw pictures only *ask*. The seam is a text pin because
 * the alternative is a stage per surface, which is three drawers of one
 * lightbox.
 */
test("one stage is mounted, and it is nobody's but the chat's", () => {
	assert.match(app, /import Gallery from "\.\/Gallery\.svelte"/)
	assert.equal(
		(app.match(/<Gallery \/>/g) ?? []).length,
		1,
		"the chat mounts the one stage — once"
	)
	// The loader lives in the store now, not the host: `@utils/expand` has to
	// await it *before* it opens the stage (the incoming snapshot needs a mounted
	// stage element), so it is a door beside `open_stage`, not a `$:` in the host.
	assert.match(gallery_store, /import\("\.\.\/\.\.\/kurji\/stage\.js"\)/, "loaded on the first tap")
	assert.match(gallery, /list=\{\$stage\$\.list\}/, "the album the tap came from")
	assert.match(gallery, /on_walk=\{walk_stage\}/)

	assert.ok(
		!/kurji\/stage\.js/.test(band),
		"the band asks (`lib/open_pictures.js`); the stage is not its own anymore"
	)
	assert.ok(!/let Stage/.test(band), "and it holds no viewer state at all")
})

/**
 * **The tap is the message's**, so it catches every picture in it: the band's
 * tiles, the pictures in her words, and a call's pictures in the ledger — one
 * listener on the article, no observer, because the album is read off the DOM
 * at the tap (a band that arrives a frame later, a block the letter reveal
 * re-injects, a ledger unfolded by a tap are all just there when the hand
 * lands).
 */
test("every message is tappable, and a call's pictures are not links", () => {
	assert.match(assistant, /use:open_pictures/, "her answer")
	assert.match(user, /use:open_pictures/, "and mine, whose band is the same band")

	// The trays are not a message's media: a composer chip is a link to the
	// record, and nothing else in a message is a second verb over a picture.
	assert.match(action, /closest\("\.file"\)/)
	// The album is the message's own pictures, in the order it draws them — the
	// drawings among them, which say which record they are themselves, and a
	// band's own declaration (`.media[data-album]`) expanded in place, so the
	// pictures a `+N` hides are on the walk too (`open_pictures.test.js`).
	assert.match(action, /querySelectorAll\("img, svg\[data-record\], \.media\[data-album\]"\)/)
	assert.match(action, /record_id\(src_of\(el\)\)/)

	// A call's picture: a button the action catches, not a new tab (the owner's
	// report — *like everyone else's*).
	assert.ok(
		!/<a href=\{img\.url\} target="_blank"/.test(work),
		"a picture a call made is opened in the chat, not in a browser tab"
	)
	assert.match(work, /<div class="pictures"[^>]*>[\s\S]*?<button type="button">/)
	// …and drawn from the call's own answer (`gen_image` hands back the picture's
	// url, and only that: one spelling, so the model has no bare id to copy into
	// markdown — the owner's report, 2026-10-04, *twice now it's given milo a
	// broken image with just the id*). The alt is deliberately empty: the answer
	// carries nothing a reader could use, and her words beside it say what it is.
	//
	// The url is an element's ask, so it wears the media origin (`@utils/origin`)
	// — the core's loopback HTTP rather than the scheme door's buffered whole.
	assert.match(
		work,
		/<img src=\{media_url\(img\.url\)\} alt="" loading="lazy" decoding="async" \/>/
	)
	assert.match(
		scss,
		/\.pictures \{[\s\S]*?button \{\n\t\t\tdisplay: block;\n\t\t\tpadding: 0;/,
		"and it is drawn the way the link was (the house's own button reset)"
	)
})

/**
 * **A picture is opened, not downloaded** (the owner's follow-up, 2026-10-04:
 * *each media item doesn't have the cursor change — and they still show the
 * corner download icon; can they just behave like all the other media in a
 * chat?*). A band tile is a `<button>`: a pointer under the hand and no mark
 * over it. Her pictures are markdown `<img>`s, so the pointer is a rule — and
 * the corner mark was `lib/export_images.js` dressing every `<img>`.
 *
 * **That action is gone entirely** (the owner's word, 2026-10-04: *yes the
 * export should leave as well — a download button on the viewer is already
 * available*). It had been narrowed to charts — the one block kurji held no
 * record of — and a chart made since *is* a record: tapping it opens kurji's
 * stage, whose Inspector saves the record's own SVG (`charts.test.js`). So the
 * app carries no export action, no `.img-wrap`, no corner mark, and the only
 * way to keep anything is the viewer's own download.
 */
test("a picture is a thing you open, and nothing wears a corner mark", () => {
	// The action, its wrapper and its button: gone, with the rule that dressed
	// them (a *deleted* file is the honest pin — a leftover `use:` would fail the
	// svelte build, which is what this is here to catch early).
	assert.ok(!/export_images/.test(assistant), "no message dresses a download mark")
	assert.ok(!/\.img-export|\.img-wrap/.test(scss), "and no rule is left for one")
	assert.throws(() => read("./lib/export_images.js"))

	// The pointer, where a tap does something: the record's own reader
	// (`lib/media.js::record_id`), read off the src so a picture that arrives
	// mid-stream is dressed the frame it lands.
	assert.match(scss, /img \{[\s\S]{0,900}?\[src\*="\/kurji\/"\] \{\n\t\t\t\t\tcursor: pointer;/)
})

/**
 * **A tile's picture, a chip's face, a picker's poster and a call's picture are
 * all element asks** — so each wears the core's loopback origin
 * (`@utils/origin::media_url`), which serves the same node path with real HTTP
 * semantics. The webview's scheme door buffers a whole body and answers no
 * `content-length`; a picture survives that, a body a person means to scrub
 * does not.
 */
test("every picture a message draws asks the loopback origin", () => {
	// The band maps one place — the function every tile's `src` comes through —
	// and its own record-route builder keeps its name, so the import is aliased.
	assert.match(band, /import \{ media_url as media_at \} from "@utils\/origin"/)
	assert.match(band, /function src_of\(file, big\) \{\s*return media_at\(picture_of\(file, big\)\)/)
	// A tray chip's face: a thumbnail, or the blob the upload is showing while it
	// lands (`media_url` leaves a `blob:` alone, which is why one call does both)
	assert.match(read("./FileChips.svelte"), /src=\{media_at\(shown\[of\(file\)\] \?\? src\)\}/)
	// A picker's poster rung
	assert.match(read("./MediaPicker.svelte"), /src=\{media_url\(poster_url\(item\)\)\}/)
})

/**
 * **A message's pictures are fetched and decoded off the scroll's own frames.**
 *
 * A log draws a **window** of `PAGE` rows (`lib/messages.js::around`, fifty) and
 * a page fill re-slices it (the next page centred on the seam's key), so a hard
 * scroll mounts half a window of pictures in one frame. Eager, every one of
 * them is fetched and decoded inside that frame — which on an engine that
 * decodes an image on the main thread (Firefox's own) is the scroll stopping
 * under them, while Chromium hands the same work off. That is the owner's
 * report (2026-11-02: *on web firefox the jank is almost unusable … mostly hard
 * scrolls through the touchpad, where I give it a lot of speed*) — and the two
 * attributes are the whole fix: `lazy` asks only for what is near the eye,
 * `async` lets the decode leave the frame. Nothing moves for a picture that
 * lands a frame later: its box was reserved before its bytes
 * (`lib/sizes.js::reserve_style`), exactly as the collage's tiles were already
 * (`loading="lazy"`, the band's own older choice).
 */
test("every picture a message draws is fetched and decoded off the scroll's frames", () => {
	const tags = [...band.matchAll(/<img\b[^>]*\/>/g)].map((m) => m[0])
	assert.equal(tags.length, 3, "the band's three pictures: the one, a collage's top, its tiles")
	for (const tag of tags) {
		assert.match(tag, /loading="lazy"/)
		assert.match(tag, /decoding="async"/)
	}
	// A call's pictures are in the DOM whether or not their ledger was unfolded:
	// the same ask, and the same frame.
	assert.match(work, /<img src=\{media_url\(img\.url\)\} alt="" loading="lazy" decoding="async" \/>/)
})
