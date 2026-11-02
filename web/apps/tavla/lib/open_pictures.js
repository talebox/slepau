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
 * The album is **the message's own records, in the order it draws them** — read
 * off the DOM at the tap, so nothing needs wiring as the log changes under it: a
 * band that arrives a frame later, a block the letter reveal re-injects
 * (`AssistantMessage.svelte`), a ledger unfolded by a tap are all just there
 * when the hand lands. One listener on the message, no observer.
 *
 * **A band declares its own album**, and that album is *every* record it draws
 * — the collage's pictures and then its rows (a sound's strip, a card that is
 * a record) — so a message of pictures and sounds is one walk whatever the
 * kinds, in the order the message reads (the owner's report, 2026-11-03: *if I
 * click on images the viewer comes up but doesn't let me scroll through the
 * rest of the audio attachments*). A collage draws four tiles and hides the
 * rest behind a `+N`, so reading the album off the `<img>`s a band happens to
 * draw would make the `+N` a dead end as well (the owner's report, 2026-10-09:
 * *I should be able to scroll through all of them, even if they're hidden
 * behind a +6*). `MediaBand.svelte` instead names the message's records on the
 * container it renders (`.media[data-album]`, `lib/media_band.js::album_ids`) —
 * every record, in the message's order — and [`album_of`] expands that
 * declaration **in place**, between the band and whatever the message draws
 * after it. The tiles the band drew are that album's first few, not more
 * records.
 *
 * **A sound's strip and a card have their own doors** (`MediaBand.svelte`'s
 * `open_plain`/`open_media`, `@comps/SoundPill`'s `door`): this action catches
 * pictures, so a press on a transport — play, the wave, the clock's quiet —
 * never falls in here. Those doors open the *same* album (`data-album` once
 * more), at the record the hand pressed.
 *
 * `lib/media.js::record_id` is the rule for *which* records the walk holds: the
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
import { load_stage, open_stage } from "./gallery.js"
import { can, mark, run } from "../../../common/utils/expand.js"
import { record_id } from "./media.js"

/** The picture a click asked for — an `img`, or the inlined chart that says
 *  which record it is — or the wrapper a hand can land on instead (a band
 *  tile's own box, a call's picture in the ledger). One thing a click on a
 *  picture is *not*: the composer's tray chips (`FileChips.svelte`, which ride a
 *  message's edit box and are links to the record, not the message's media);
 *  and one thing this walk never holds: a sound's transport or a card, whose
 *  doors are the band's own. */
function picture_under(target) {
	if (target.closest(".file")) return null
	// The `+N` tile is the album past the four that were drawn: its own record
	// is the *first* hidden one, so a tap there opens the walk where the collage
	// stopped — not the fourth picture the overlay sits on.
	const more = target.closest(".more[data-record]")
	if (more) return more
	const own = target.closest("img, svg[data-record]")
	if (own) return own
	const wrap = target.closest(".tile, .pictures button")
	return wrap?.querySelector("img, svg[data-record]") ?? null
}

const src_of = (img) => img.getAttribute("src") || img.src

/** The record an element draws: the id a chart carries (`data-record`,
 *  `lib/inline_charts.js`), or the one its src names (`lib/media.js`). */
const record_of = (el) => el.dataset?.record ?? record_id(src_of(el))

/** Every record this message draws, in the order it draws them.
 *
 * A `.media[data-album]` is **expanded in place** to the band's declared list —
 * every record the band draws (its collage's pictures, hidden ones included,
 * then its sounds and cards) — and the tiles it drew are that list's first few,
 * not a second helping of it. Every other `img` or `svg[data-record]` (her
 * words, a call's pictures in the ledger) contributes exactly as before. Order
 * is the whole point: a declaration stands where the band stands, so the six
 * behind a `+6` come before whatever the message draws after it. */
const album_of = (node) => {
	const out = []
	const declared = new Set()
	for (const el of node.querySelectorAll("img, svg[data-record], .media[data-album]")) {
		const band = el.closest(".media[data-album]")
		if (band) {
			if (declared.has(band)) continue
			declared.add(band)
			const ids = band.getAttribute("data-album")
			if (ids) out.push(...ids.split(" ").filter(Boolean))
			continue
		}
		const id = record_of(el)
		if (id) out.push(id)
	}
	return out
}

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
		// A browser that cannot animate the expansion gets today's open, now —
		// not a dynamic import in front of it, and nothing marked.
		if (!can()) return open_stage(list, id)
		// **The picture becomes the stage**: name the element the hand touched,
		// make sure kurji's viewer is loaded (so its stage is a mounted element
		// inside the transition's update), then open it inside one view
		// transition.
		mark(el)
		run(async () => {
			await load_stage()
			open_stage(list, id)
		})
	}
	node.addEventListener("click", on_click)
	return { destroy: () => node.removeEventListener("click", on_click) }
}
