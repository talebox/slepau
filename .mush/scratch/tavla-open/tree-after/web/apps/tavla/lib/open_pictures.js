/**
 * Svelte action: **every picture in a message opens kurji's stage** — one
 * behaviour, wherever the picture stands. A message wears them in three places
 * and all three mean the same tap: a tile of what was sent
 * (`MediaBand.svelte`), a picture she wrote into her words
 * (`![creepy duck](/kurji/kohuf_…)` — what `gen_image` tells her to do), and a
 * call's own pictures in the ledger (`Work.svelte`). Before this, only the band
 * opened the viewer: her words were a bare `<img>` that a tap did nothing to,
 * and the ledger's were an `<a target="_blank">` — the record in a browser tab,
 * which is how a *file* opens, not how a picture in a chat does (the owner's
 * ask, 2026-10-04: *shouldn't the images and media she sends be opened in
 * kurji's viewer like everyone else's?*).
 *
 * The album is **the message's own pictures, in the order it draws them** — read
 * off the DOM at the tap, so nothing needs wiring as the log changes under it: a
 * band that arrives a frame later, a block the letter reveal re-injects
 * (`AssistantMessage.svelte`), a ledger unfolded by a tap are all just there
 * when the hand lands. One listener on the message, no observer.
 *
 * `lib/media.js::record_id` is the rule for *which* pictures the walk holds: the
 * records kurji serves. A foreign hotlink is not one, and neither is a chart the
 * box rendered into `/tavla/charts/…` before charts were records, so a tap on
 * those leaves the message alone — the old chart's own affordance is the export
 * button beside it. A chart *since* is a record like a picture (`gen_chart`,
 * `tools/kurji.rs`) and opens the same stage; it is drawn as an inlined `<svg>`
 * rather than an `<img>`, so it says which record it is itself
 * (`data-record`, `lib/inline_charts.js`) and the walk reads that. **A chart
 * used to wear a hover export button** (`lib/export_images.js`, removed
 * 2026-10-04 on the owner's word — *yes the export should leave as well*): a
 * download is the viewer's own now (kurji's Inspector saves the record's SVG),
 * so nothing in a message needs a second verb beside a picture.
 */
import { open_stage } from "./gallery.js"
import { record_id } from "./media.js"

/** The picture a click asked for — an `img`, or the inlined chart that says
 *  which record it is — or the wrapper a hand can land on instead (a band
 *  tile's own box, a call's picture in the ledger). One thing a click on a
 *  picture is *not*: the composer's tray chips (`FileChips.svelte`, which ride a
 *  message's edit box and are links to the record, not the message's media). */
function picture_under(target) {
	if (target.closest(".file")) return null
	const own = target.closest("img, svg[data-record]")
	if (own) return own
	const wrap = target.closest(".tile, .pictures button")
	return wrap?.querySelector("img, svg[data-record]") ?? null
}

const src_of = (img) => img.getAttribute("src") || img.src

/** The record an element draws: the id a chart carries (`data-record`,
 *  `lib/inline_charts.js`), or the one its src names (`lib/media.js`). */
const record_of = (el) => el.dataset?.record ?? record_id(src_of(el))

/** Every record this message draws, in the order it draws them. */
const album_of = (node) =>
	[...node.querySelectorAll("img, svg[data-record]")].map(record_of).filter(Boolean)

export function open_pictures(node) {
	const on_click = (e) => {
		const el = picture_under(e.target)
		if (!el) return
		const id = record_of(el)
		if (!id) return
		const list = album_of(node)
		// The picture is not in its own message's walk: nothing to open.
		if (!list.includes(id)) return
		// **The stage is the whole answer to the tap.** A picture can stand inside
		// a link (a markdown `[![…](/kurji/a)](/kurji/a)`), and following that link
		// as well would leave the chat standing behind a record the stage is
		// already showing.
		e.preventDefault()
		open_stage(list, id)
	}
	node.addEventListener("click", on_click)
	return { destroy: () => node.removeEventListener("click", on_click) }
}
