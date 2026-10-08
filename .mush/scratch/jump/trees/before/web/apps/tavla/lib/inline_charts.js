/**
 * Svelte action: swap chart <img>s for inline SVG, also after {@html}
 * re-renders (streaming re-injects blocks).
 *
 * Chart SVGs are inlined (instead of left as <img>) so they inherit the page
 * color scheme: the server emits them with a transparent background and
 * currentColor chrome, and the root carries a fallback ink for everywhere no
 * page is there to say (`CHROME_INK`, `slepau/tavla/src/tools/gen_chart.rs` —
 * kurji's grid, the stage, a download someone opens). `index.scss`'s `svg.chart`
 * overrides that ink here, which is exactly why the fallback is a presentation
 * attribute. The autoscroll action's MutationObserver notices the swap and
 * re-sticks the log to the bottom.
 *
 * **Which pictures are charts is the call's to say, not the record's.** A made
 * chart is a kurji record now (`gen_chart` → `tools/kurji.rs`), the same as a
 * made picture, and a record cannot be asked what it is: kurji's own read of an
 * untyped svg is `text/plain` (it sniffs magic bytes and an svg is text). What
 * *can* say it is the call that drew it — `lib/work.js::chart_ids_of` reads the
 * `gen_chart` results out of the message, the ones kurji kept, and the action is
 * handed that set. A conversation written before charts were records carries the
 * old `/tavla/charts/<file>.svg` route instead, where the name itself says it
 * (`lib/media.js::chart_svg_url`, the one rule, pure and pinned).
 *
 * A chart that is a record also carries the id it came from (`data-record`), so
 * the tap that opens every other picture opens this one too — kurji's stage,
 * which downloads the record's own SVG (`lib/open_pictures.js`). The bytes
 * fetched are the record's **original**, never the planner's raster of it.
 */
import DOMPurify from "dompurify"

import { chart_svg_url, record_id } from "./media.js"
import { re_run } from "./re_run.js"

async function inline_svg(img, src, url) {
	img.dataset.inlined = "1"
	const id = record_id(src)
	try {
		const res = await fetch(url)
		if (!res.ok) return
		const clean = DOMPurify.sanitize(await res.text(), { USE_PROFILES: { svg: true } })
		const tpl = document.createElement("template")
		tpl.innerHTML = clean
		const svg = tpl.content.querySelector("svg")
		if (!svg || !img.isConnected) return
		svg.classList.add("chart")
		svg.setAttribute("role", "img")
		if (img.alt) svg.setAttribute("aria-label", img.alt)
		if (id) svg.dataset.record = id
		img.replaceWith(svg)
	} catch {}
}

function process(node, charts) {
	node.querySelectorAll("img:not([data-inlined])").forEach((img) => {
		const src = img.getAttribute("src") ?? ""
		const url = chart_svg_url(src, charts)
		if (url) inline_svg(img, src, url)
	})
}

/** `charts` is the record ids this message's own calls drew
 *  (`lib/work.js::chart_ids_of`) — a set, or nothing for a message that drew
 *  none. */
export function inline_charts(node, charts = new Set()) {
	let ids = charts ?? new Set()
	const run = () => process(node, ids)
	// Two triggers beside the re-render: a call's result can land a frame or
	// more after the chart it drew does, and Svelte hands a changed set here.
	const stop = re_run(node, run)
	return {
		update: (next) => {
			ids = next ?? new Set()
			run()
		},
		destroy: () => stop.destroy(),
	}
}
