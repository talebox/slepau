/**
 * Svelte action: reserve the box a picture in a message's own words is about
 * to fill, from the **box's own answer** for the record (`lib/kinds.js`'s one
 * `HEAD`, `x-media-width`/`-height`, cached by id) and — where it answered
 * nothing — from the size this device learned when those bytes last landed
 * (`lib/sizes.js`). It teaches that memory when they land now.
 *
 * The walk is `lib/inline_charts.js`'s — the same re-injected `{@html}`
 * blocks, the same `re_run` — because a picture she wrote into her words
 * (`![a duck](/kurji/kohuf_…)`, which is what `gen_image` tells her to do) is
 * drawn by the box's own markdown HTML, not by `MediaBand.svelte`. The band's
 * one picture, the ledger's tiles (`Work.svelte`) and this one are three
 * surfaces of one rule: a record's own shape first, the device's memory as the
 * fallback. [`reserve_style`] gives a picture `width` from that shape, capped
 * by the sheet's own `max-width: 100%` (`index.scss`, `.md img`), and
 * `aspect-ratio: auto w / h`, which yields to the real image's ratio the
 * moment it lands; [`ratio_style`] holds the ratio alone where the sheet
 * already gives the box a width (a ledger tile's grid cell).
 *
 * **The guess is dropped the moment the bytes are here**: a landed picture
 * wears its own size again (and a broken one is left to fall back), so nothing
 * this file reserved outlives the picture it reserved for.
 *
 * A **chart** is left to `lib/inline_charts.js` (`img.chart`): the plate is
 * not a picture's box and that action owns the drawing's own ratio. Only a
 * *record's* picture is walked (`lib/media.js::record_id`): a foreign hotlink
 * has a shape nobody measured. A picture that already landed when the action
 * runs (a warm cache, a re-injected block) is only taught, never reserved.
 */
import { get } from "svelte/store"
import { landed } from "@utils/media"

import { kinds, dims_of } from "./kinds.js"
import { record_id } from "./media.js"
import { re_run } from "./re_run.js"
import { ratio_style, remember, reserve_style, size_of } from "./sizes.js"

/** The style a picture wears before its bytes: the record's own width, or —
 *  where the sheet already gives the box a width (a ledger tile) — the ratio
 *  alone. No shape is no style, exactly as the two rules are. */
const style_for = (shape, width) => (width ? reserve_style(shape) : ratio_style(shape))

function process(node, width) {
	node.querySelectorAll("img:not([data-sized]):not([data-chart])").forEach((img) => {
		const id = record_id(img.getAttribute("src") ?? "")
		if (!id) return
		img.dataset.sized = "1"
		if (landed(img.complete, img.naturalWidth)) {
			remember(id, img.naturalWidth, img.naturalHeight)
			return
		}
		const style = style_for(dims_of(get(kinds.kinds$)[id]) ?? size_of(id), width)
		if (style) img.setAttribute("style", style)
		// The box's own answer can land a beat after this pass — the ask is one
		// `HEAD`, cached by id — so reserve then too, unless the picture has
		// drawn a box for itself by then.
		kinds.want(id)
		// The store calls back once on subscribe with the value just read above —
		// so only a *later* answer is news.
		let first = true
		const stop = kinds.kinds$.subscribe((all) => {
			if (first) {
				first = false
				return
			}
			if (!all[id]) return
			const late = style_for(dims_of(all[id]), width)
			if (late && !img.hasAttribute("style")) img.setAttribute("style", late)
			stop()
		})
		img.addEventListener(
			"load",
			() => {
				stop()
				remember(id, img.naturalWidth, img.naturalHeight)
				img.removeAttribute("style")
			},
			{ once: true }
		)
		// A picture the box cannot serve falls back where it stands — and takes
		// the box reserved for another picture's bytes with it.
		img.addEventListener(
			"error",
			() => {
				stop()
				img.removeAttribute("style")
			},
			{ once: true }
		)
	})
}

/** `width: false` says the sheet owns the box's width and only the ratio is
 *  this action's (`Work.svelte`'s ledger tiles); the default is the whole box
 *  (`reserve_style`). */
export function inline_sizes(node, params = {}) {
	let width = params.width !== false
	const run = () => process(node, width)
	const stop = re_run(node, run)
	return {
		update: (next = {}) => {
			width = next.width !== false
			run()
		},
		destroy: () => stop.destroy(),
	}
}
