/**
 * Svelte action: reserve the box a picture in a message's own words is about
 * to fill, from the size this device learned when its bytes last landed
 * (`lib/sizes.js`), and teach that cache when they land now.
 *
 * The walk is `lib/inline_charts.js`'s — the same re-injected `{@html}`
 * blocks, the same `re_run` — because a picture she wrote into her words
 * (`![a duck](/kurji/kohuf_…)`, which is what `gen_image` tells her to do) is
 * drawn by the box's own markdown HTML, not by `MediaBand.svelte`. The band's
 * one picture and this one are two surfaces of one rule: [`reserve_style`]
 * gives a picture `width` from the learned size, capped by the sheet's own
 * `max-width: 100%` (`index.scss`, `.md img`), and `aspect-ratio: auto w / h`,
 * which yields to the real image's ratio the moment it lands.
 *
 * **The guess is dropped the moment the bytes are here**: a landed picture
 * wears its own size again (and a broken one is left to fall back), so
 * nothing this file reserved outlives the picture it reserved for. A picture
 * with no learned size is not touched at all.
 *
 * Only a *record's* picture is walked (`lib/media.js::record_id`): a chart
 * the box rendered and a foreign hotlink have a shape nobody measured, and
 * the charts that *are* records are swapped for `<svg>` by `inline_charts`
 * before a box could matter. A picture that already landed when the action
 * runs (a warm cache, a re-injected block) is only taught, never reserved.
 */
import { landed } from "@utils/media"

import { record_id } from "./media.js"
import { re_run } from "./re_run.js"
import { remember, reserve_style, size_of } from "./sizes.js"

function process(node) {
	node.querySelectorAll("img:not([data-sized])").forEach((img) => {
		const id = record_id(img.getAttribute("src") ?? "")
		if (!id) return
		img.dataset.sized = "1"
		if (landed(img.complete, img.naturalWidth)) {
			remember(id, img.naturalWidth, img.naturalHeight)
			return
		}
		const style = reserve_style(size_of(id))
		if (style) img.setAttribute("style", style)
		img.addEventListener(
			"load",
			() => {
				remember(id, img.naturalWidth, img.naturalHeight)
				img.removeAttribute("style")
			},
			{ once: true }
		)
		// A picture the box cannot serve falls back where it stands — and takes
		// the box reserved for another picture's bytes with it.
		img.addEventListener("error", () => img.removeAttribute("style"), { once: true })
	})
}

/** `re_run` is the `{@html}` shell: a pass now, and again when a streaming
 *  block is re-injected under the node (`lib/inline_charts.js`). */
export function inline_sizes(node) {
	const run = () => process(node)
	const stop = re_run(node, run)
	return {
		update: run,
		destroy: () => stop.destroy(),
	}
}
